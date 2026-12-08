//! H81 (A, 8. 12. 2026): **zmiešanie na stereo po blokoch** (`PrevodnikZvuku::pcm_do`, ITU-R BS.775) proti
//! doterajšiemu výpočtu po vzorke (vzor nižšie – pôvodný kód ORCHIDEY do H81):
//! - vzorky `f32` (stratové kodeky – film 7. 12. na 02: 5.1 → stereo, 32 bitov) a celé nad 24 bitov: **bit po bite**
//!   rovnako,
//! - celé vzorky do 24 bitov (fixný bod): rozdiel **najviac 1 najnižší bit** (len tesne pri hranici zaokrúhlenia),
//! - pri vrátenom buffri (`pcm_do` do buffra s miestom) **žiadna alokácia** – počítadlo alokácií vlákna.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use orchidea_media::cas::zakladna_z_frekvencie;
use orchidea_media::hdmi::{CestaZvuku, PrevodnikZvuku, VolbyZvuku, zmiesanie_stereo};
use orchidea_media::r5::{FormatVzoriekHdmi, SchopnostiHdmi};
use orchidea_media::stopa::{CisloPcm, Kodek, ParametreZvuku, PopisPcm, PoradieBajtov, Stopa};
use orchidea_media::zvuk::{BlokZvuku, RozlozenieKanalov, VzorkyZvuku};

type R = RozlozenieKanalov;

/// Počíta alokácie vlákna (skúšky bežia vo vláknach súbežne – každé vlákno má svoje počítadlo).
struct PocitajuciAlokator;

thread_local! {
    static ALOKACII: Cell<u64> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for PocitajuciAlokator {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALOKACII.with(|a| a.set(a.get() + 1));
        // SAFETY: rovnaké rozloženie ide systémovému alokátoru
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        // SAFETY: ukazovateľ pochádza zo `System.alloc` s tým istým rozložením
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, nova: usize) -> *mut u8 {
        ALOKACII.with(|a| a.set(a.get() + 1));
        // SAFETY: ako pri `alloc` a `dealloc`
        unsafe { System.realloc(p, l, nova) }
    }
}

#[global_allocator]
static ALOKATOR: PocitajuciAlokator = PocitajuciAlokator;

fn alokacii() -> u64 {
    ALOKACII.with(|a| a.get())
}

struct Nahoda(u64);
impl Nahoda {
    fn dalsie(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// Rovnomerne v [−a, a).
    fn f(&mut self, a: f64) -> f64 {
        ((self.dalsie() >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0) * a
    }
}

/// Doterajší výpočet (do H81): po rámci a strane súčet `k · x` cez všetky kanály (aj nulové koeficienty), celé
/// vzorky delené 2^(b−1), potom zaokrúhlenie polovicou nahor. H118: súčet sa oreže až na 4× plný rozsah a potom
/// ide obmedzovač špičiek po bloku (od zisku 1 – skúšky volajú `prerusenie` pred každým blokom): potrebný zisk
/// rámca, odzadu držanie 10 ms a nábeh (najviac 1/48 na rámec pri 48 kHz), odpredu návrat s časovou konštantou 0,2 s.
fn povodne(blok: &BlokZvuku, na: u32) -> Vec<i64> {
    let k = zmiesanie_stereo(blok.rozlozenie);
    let n = blok.ramcov;
    let vzorka = |c: usize, i: usize| -> f64 {
        match &blok.vzorky {
            VzorkyZvuku::Cele { bitov, data } => data[c * n + i] as f64 / (1u64 << (*bitov - 1)) as f64,
            VzorkyZvuku::F32(d) => d[c * n + i] as f64,
        }
    };
    let mierka = (1u64 << (na - 1)) as f64;
    let siroke = 4.0 * mierka;
    let f_na_cele = |x: f64| -> i64 {
        let y = x * mierka;
        if y.is_nan() {
            return 0;
        }
        let y = y.clamp(-siroke, siroke) + 0.5;
        let t = y as i64;
        let t = if (t as f64) > y { t - 1 } else { t };
        t.clamp(-(siroke as i64), siroke as i64 - 1)
    };
    let (dole, hore) = (-(mierka as i64), mierka as i64 - 1);
    let zaokruhli = |y: f64| ((y + 0.5).floor() as i64).clamp(dole, hore);
    let f = blok.frekvencia as f64;
    let navrat = (-1.0f64 / (0.2 * f)).exp();
    let krok = 1.0 / (0.001 * f).max(1.0);
    let surove: Vec<[i64; 2]> = (0..n)
        .map(|i| {
            let mut lr = [0i64; 2];
            for (strana, x) in lr.iter_mut().enumerate() {
                let y: f64 = k.iter().enumerate().map(|(c, k)| k[strana] * vzorka(c, i)).sum();
                *x = f_na_cele(y);
            }
            lr
        })
        .collect();
    // potrebný zisk, odzadu nábeh, odpredu návrat
    let mut zisky: Vec<f64> = surove
        .iter()
        .map(|lr| {
            let spicka = lr[0].unsigned_abs().max(lr[1].unsigned_abs()) as f64;
            if spicka > hore as f64 { hore as f64 / spicka } else { 1.0 }
        })
        .collect();
    let drzanie = (0.01 * f) as usize;
    let mut drz = (1.0f64, 0usize);
    let mut a = 1.0f64;
    for z in zisky.iter_mut().rev() {
        if *z <= drz.0 || drz.1 == 0 {
            drz = (*z, drzanie);
        } else {
            drz.1 -= 1;
        }
        a = drz.0.min(a + krok);
        *z = a;
    }
    let mut zisk = 1.0f64;
    let mut v = Vec::new();
    for (lr, z) in surove.iter().zip(&zisky) {
        let g = z.min(zisk);
        if g >= 1.0 {
            v.extend(lr.map(|x| x.clamp(dole, hore)));
            continue;
        }
        v.extend(lr.map(|x| zaokruhli(x as f64 * g)));
        zisk = 1.0 - (1.0 - g) * navrat;
        if zisk > 1.0 - 1e-9 {
            zisk = 1.0;
        }
    }
    v
}

/// Vzorky z bajtov výstupu (S16 alebo S32 s `na` bitmi hore).
fn vzorky(data: &[u8], bajtov: usize, na: u32) -> Vec<i64> {
    data.chunks(bajtov)
        .map(|c| match bajtov {
            2 => i16::from_le_bytes([c[0], c[1]]) as i64,
            _ => (i32::from_le_bytes([c[0], c[1], c[2], c[3]]) >> (32 - na)) as i64,
        })
        .collect()
}

fn tv(formaty: &[FormatVzoriekHdmi], max_bitov: u8) -> SchopnostiHdmi {
    SchopnostiHdmi {
        formaty: formaty.to_vec(),
        max_kanalov: 2,
        frekvencie: vec![44_100, 48_000],
        max_bitov,
        priechod_ac3: false,
        priechod_eac3: false,
        oneskorenie_tv_ns: None,
    }
}

fn prevodnik(kodek: Kodek, r: RozlozenieKanalov, bitov: Option<u8>, t: &SchopnostiHdmi) -> PrevodnikZvuku {
    let mut s = Stopa::nova(1, kodek, zakladna_z_frekvencie(48_000).unwrap());
    s.zvuk = Some(ParametreZvuku { frekvencia: 48_000, kanalov: r.kanalov() as u8, rozlozenie: r, bitov });
    let p = PrevodnikZvuku::novy(&s, t, VolbyZvuku::default()).unwrap();
    assert_eq!(p.cesta(), CestaZvuku::ZmiesanieNaStereo);
    p
}

/// Blok s pseudonáhodnými vzorkami, plným rozsahom a hranicami (`ramcov` nie je násobok kúska výpočtu).
fn blok_f32(r: RozlozenieKanalov, ramcov: usize, nahoda: &mut Nahoda) -> BlokZvuku {
    let mut b = BlokZvuku::f32(48_000, r);
    b.ramcov = ramcov;
    let mut d: Vec<f32> = (0..ramcov * r.kanalov() as usize).map(|_| nahoda.f(1.2) as f32).collect();
    let krajne = [1.0f32, -1.0, 0.0, -0.0, 0.5, -0.5, 1e-9, -1e-9, 1.5, -1.5];
    let dlzka = d.len();
    for (i, x) in krajne.iter().enumerate() {
        d[i * 7 % dlzka] = *x;
    }
    b.vzorky = VzorkyZvuku::F32(d);
    b
}

fn blok_cele(r: RozlozenieKanalov, ramcov: usize, bitov: u8, nahoda: &mut Nahoda) -> BlokZvuku {
    let mut b = BlokZvuku::cele(48_000, r, bitov);
    b.ramcov = ramcov;
    let max = (1i64 << (bitov - 1)) - 1;
    let mut d: Vec<i32> =
        (0..ramcov * r.kanalov() as usize).map(|_| (nahoda.dalsie() as i64 % (max + 1)) as i32).collect();
    let krajne = [max as i32, (-max - 1) as i32, 0, 1, -1];
    let dlzka = d.len();
    for (i, x) in krajne.iter().enumerate() {
        d[i * 11 % dlzka] = *x;
    }
    // plný rozsah na všetkých kanáloch v jednom rámci (normovanie – bez orezania)
    for c in 0..r.kanalov() as usize {
        d[c * ramcov + ramcov - 1] = max as i32;
    }
    b.vzorky = VzorkyZvuku::Cele { bitov, data: d };
    b
}

#[test]
fn f32_bit_po_bite_ako_povodne() {
    let mut nahoda = Nahoda(0x9E37_79B9_7F4A_7C15);
    let s32 = tv(&[FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le], 24);
    let s16 = tv(&[FormatVzoriekHdmi::S16Le], 16);
    let rozlozenia = [
        R::S5_1,
        R::S5_1_ZADNE,
        R::S7_1,
        RozlozenieKanalov(R::STEREO.0 | R::HORNY_STRED | R::BASY),
        RozlozenieKanalov(R::S5_1.0 | R::HORNY_PREDNY_LAVY | R::HORNY_PREDNY_PRAVY),
    ];
    for r in rozlozenia {
        for (t, na, bajtov) in [(&s32, 24u32, 4usize), (&s16, 16, 2)] {
            let mut p = prevodnik(Kodek::Opus, r, None, t);
            for ramcov in [1usize, 255, 256, 257, 1536] {
                let b = blok_f32(r, ramcov, &mut nahoda);
                p.prerusenie();
                let z = p.pcm(&b).unwrap();
                assert_eq!((z.ramcov, z.data.len()), (ramcov, ramcov * 2 * bajtov));
                assert_eq!(
                    vzorky(&z.data, bajtov, na),
                    povodne(&b, na),
                    "rozloženie {:#x} {ramcov} rámcov",
                    r.0
                );
            }
        }
    }
}

#[test]
fn cele_do_24_bitov_najviac_1_lsb_nad_24_rovnako() {
    let mut nahoda = Nahoda(0x2545_F491_4F6C_DD1D);
    let s32 = tv(&[FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le], 24);
    let s16 = tv(&[FormatVzoriekHdmi::S16Le], 16);
    let mut rozdielnych = 0usize;
    let mut vsetkych = 0usize;
    for r in [R::S5_1, R::S5_1_ZADNE, R::S7_1] {
        // (bitov zdroja, schopnosti, bitov výstupu, bajtov) – FLAC 16 → 16, 16 → 24 (S32), 24 → 24, 24 → 16
        for (b, t, na, bajtov) in
            [(16u8, &s16, 16u32, 2usize), (16, &s32, 16, 2), (24, &s32, 24, 4), (24, &s16, 16, 2)]
        {
            let mut p = prevodnik(Kodek::Flac, r, Some(b), t);
            for ramcov in [1usize, 300, 4096] {
                let blok = blok_cele(r, ramcov, b, &mut nahoda);
                p.prerusenie();
                let z = p.pcm(&blok).unwrap();
                let nove = vzorky(&z.data, bajtov, na);
                let stare = povodne(&blok, na);
                assert_eq!(nove.len(), stare.len());
                for (i, (a, s)) in nove.iter().zip(&stare).enumerate() {
                    assert!((a - s).abs() <= 1, "{b}→{na} bitov, rámec {}: {a} proti {s}", i / 2);
                    rozdielnych += usize::from(a != s);
                }
                vsetkych += nove.len();
            }
        }
    }
    // rozdiel len výnimočne (hodnota tesne pri polovici najnižšieho bitu)
    assert!(rozdielnych * 1000 < vsetkych, "rozdielnych {rozdielnych} z {vsetkych}");
    // 32-bitové PCM (S32, 32 bitov výstupu) ide v f64 – bit po bite
    let pcm32 =
        PopisPcm { bitov: 32, bajtov: 4, poradie: PoradieBajtov::MaloKoncove, cislo: CisloPcm::SoZnamienkom };
    let t = tv(&[FormatVzoriekHdmi::S32Le], 24);
    let mut p = prevodnik(Kodek::Pcm(pcm32), R::S5_1, Some(32), &t);
    let blok = blok_cele(R::S5_1, 1000, 32, &mut nahoda);
    let z = p.pcm(&blok).unwrap();
    assert_eq!(vzorky(&z.data, 4, 32), povodne(&blok, 32));
}

#[test]
fn cele_mimo_rozsahu_bez_pretecenia() {
    // dekodér by nemal dať vzorku mimo rozsahu – ak áno, oreže sa (žiadne pretečenie i64, výstup v rozsahu)
    let t = tv(&[FormatVzoriekHdmi::S16Le], 16);
    let mut p = prevodnik(Kodek::Flac, R::S5_1, Some(16), &t);
    let mut b = BlokZvuku::cele(48_000, R::S5_1, 16);
    b.ramcov = 2;
    b.vzorky = VzorkyZvuku::Cele {
        bitov: 16,
        data: vec![i32::MAX, i32::MIN, 5, 6, 7, 8, 9, 10, 11, 12, i32::MAX, i32::MAX],
    };
    let z = p.pcm(&b).unwrap();
    assert_eq!(z.data.len(), 2 * 2 * 2);
}

#[test]
fn vrateny_buffer_bez_alokacie() {
    let mut nahoda = Nahoda(0xDEAD_BEEF_1234_5678);
    let t = tv(&[FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le], 24);
    for (kodek, b) in [(Kodek::Opus, None), (Kodek::Flac, Some(16u8)), (Kodek::Flac, Some(24))] {
        let mut p = prevodnik(kodek.clone(), R::S5_1, b, &t);
        let blok = match b {
            None => blok_f32(R::S5_1, 1536, &mut nahoda),
            Some(b) => blok_cele(R::S5_1, 1536, b, &mut nahoda),
        };
        let mut ciel = Vec::new();
        p.pcm_do(&blok, &mut ciel).unwrap();
        let prvy = ciel.clone();
        // druhý a ďalšie bloky do toho istého buffra: ani jedna alokácia (H118: obmedzovač od zisku 1 – rovnaký blok)
        let pred = alokacii();
        for _ in 0..10 {
            p.prerusenie();
            p.pcm_do(&blok, &mut ciel).unwrap();
        }
        assert_eq!(alokacii() - pred, 0, "{kodek:?} {b:?}");
        assert_eq!(ciel, prvy);
    }
}

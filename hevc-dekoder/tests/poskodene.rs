//! **H319 (posudok H314, nálezy D3 a D8): poškodené toky** – softvérový dekodér HEVC nesmie spadnúť, zamrznúť ani
//! si vyžiadať pamäť bez stropu, nech je tok akokoľvek pokazený. Chyba dekódovania je v poriadku, pád nie.
//!
//! Skúša sa verejné rozhranie tak, ako ho používa prehrávač: jednotky NAL do [`Dekoder::nal`], koniec toku a zápis
//! každého vydaného obrazu ([`Vystup::zapis_yuv`], [`Vystup::zapis_nv12`]) – prvý zo zmeraných pádov H314 bol práve
//! v zápise orezaného obrazu.
//!
//! * vždy: malý vlastný tok 16 × 16 (IDR, EOB, CRA, RASL, TRAIL) s náhodnými zmenami a so zámerne zlým SPS,
//! * v CI (`hevc.yml`): toky x265 z priečinka `ORCHIDEA_HEVC_TOKY` (B-obrazy, váhy, WPP, rezy, matice, Main 10) –
//!   prevrátené bity, náhodné bajty, skrátenie, vložené kusy a zmeny v sadách parametrov; počet zmien na tok
//!   v `ORCHIDEA_HEVC_POSKODENYCH` (predvolene 150).

use orchidea_hevc::{jednotky_annex_b, rbsp};
use orchidea_hevc_dekoder::{Dekoder, Vystup};

/// Najmenší vlastný tok 16 × 16: IDR, koniec toku (EOB), CRA, RASL a TRAIL (ten istý ako v skúškach dekodéra).
const TOK: [u8; 139] = [
    0x00, 0x00, 0x00, 0x01, 0x40, 0x01, 0x0C, 0x01, 0xFF, 0xFF, 0x01, 0x60, 0x00, 0x00, 0x03, 0x00, 0x90,
    0x00, 0x00, 0x03, 0x00, 0x00, 0x03, 0x00, 0x99, 0x89, 0x50, 0x24, 0x00, 0x00, 0x00, 0x01, 0x42, 0x01,
    0x01, 0x01, 0x60, 0x00, 0x00, 0x03, 0x00, 0x90, 0x00, 0x00, 0x03, 0x00, 0x00, 0x03, 0x00, 0x99, 0xA0,
    0x88, 0x45, 0x96, 0x25, 0x56, 0xF0, 0x92, 0x00, 0x00, 0x00, 0x01, 0x44, 0x01, 0xD0, 0xA4, 0x3C, 0x08,
    0x15, 0x04, 0xB2, 0x00, 0x00, 0x00, 0x01, 0x26, 0x01, 0xEE, 0xC3, 0x21, 0x7C, 0xE6, 0xB7, 0x8C, 0xC0,
    0x00, 0x00, 0x00, 0x01, 0x4A, 0x01, 0x00, 0x00, 0x00, 0x01, 0x2A, 0x01, 0xEE, 0x10, 0x52, 0x2B, 0x80,
    0xDA, 0xDF, 0xF0, 0x00, 0x00, 0x00, 0x01, 0x12, 0x01, 0xD4, 0x18, 0x92, 0xAE, 0x14, 0xC2, 0xC3, 0x38,
    0xC7, 0x6C, 0x76, 0x40, 0x00, 0x00, 0x00, 0x01, 0x02, 0x01, 0xD4, 0x30, 0xA4, 0xF2, 0x0B, 0x14, 0x19,
    0xC0, 0xF6, 0xF0,
];

/// Výsledok jedného dekódovania: vydané obrazy, chyby dekódovania a text prvej chyby.
struct Beh {
    obrazov: usize,
    chyb: usize,
    prva_chyba: String,
}

/// Dekóduje tok ako prehrávač a každý vydaný obraz zapíše oboma spôsobmi (YUV aj NV12).
fn dekoduj(tok: &[u8], vlakien: usize) -> Beh {
    fn zapis(obrazy: &[Vystup], pocet: &mut usize) {
        for o in obrazy {
            *pocet += 1;
            let mut yuv = Vec::new();
            o.zapis_yuv(&mut yuv);
            let (w, h) = (o.sirka(), o.vyska());
            let mut y = vec![0u8; w * h];
            let mut uv = vec![0u8; w * h.div_ceil(2) + w];
            // chyba (napr. iná farba ako 4:2:0) je v poriadku – nesmie to spadnúť
            let _ = o.zapis_nv12(&mut y, w, &mut uv, w + (w & 1));
            let _ = (o.poc(), o.okno(), o.bitova_hlbka(), o.popis());
        }
    }
    let mut d = Dekoder::novy().s_vlaknami(vlakien);
    let mut obrazov = 0;
    for j in jednotky_annex_b(tok) {
        zapis(&d.nal(j), &mut obrazov);
    }
    zapis(&d.koniec(), &mut obrazov);
    Beh {
        obrazov,
        chyb: d.statistika.chyby.len(),
        prva_chyba: d.statistika.chyby.first().cloned().unwrap_or_default(),
    }
}

/// Jednoduchý generátor náhodných čísel (xorshift) – rovnaké toky v každom behu.
struct Nahoda(u64);

impl Nahoda {
    fn dalsie(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// číslo z 0..n
    fn pod(&mut self, n: usize) -> usize {
        (self.dalsie() % n.max(1) as u64) as usize
    }
}

/// Jedna náhodná zmena toku (druh podľa `druh` – striedajú sa všetky).
fn poskod(tok: &[u8], n: &mut Nahoda, druh: usize) -> Vec<u8> {
    let mut t = tok.to_vec();
    match druh % 6 {
        // prevrátené bity kdekoľvek
        0 | 1 => {
            for _ in 0..1 + n.pod(4) {
                let i = n.pod(t.len());
                t[i] ^= 1 << n.pod(8);
            }
        }
        // náhodné bajty
        2 => {
            for _ in 0..1 + n.pod(30) {
                let i = n.pod(t.len());
                t[i] = n.dalsie() as u8;
            }
        }
        // skrátenie
        3 => t.truncate(1 + n.pod(t.len() - 1)),
        // vložený kus toho istého toku na iné miesto
        4 => {
            let (kam, odkial, kolko) = (n.pod(t.len()), n.pod(t.len()), 1 + n.pod(2000));
            let kus = t[odkial..(odkial + kolko).min(t.len())].to_vec();
            t.splice(kam..kam, kus);
        }
        // zmena v prvých 200 bajtoch (VPS, SPS, PPS)
        _ => {
            for _ in 0..1 + n.pod(3) {
                let i = n.pod(t.len().min(200));
                t[i] ^= 1 << n.pod(8);
            }
        }
    }
    t
}

/// Zapisovač bitov s kódom Exp-Golomb.
#[derive(Default)]
struct Bity(Vec<bool>);

impl Bity {
    fn ue(&mut self, v: u32) {
        let x = u64::from(v) + 1;
        let n = 64 - x.leading_zeros();
        self.0.extend((0..n - 1).map(|_| false));
        self.0.extend((0..n).rev().map(|i| (x >> i) & 1 == 1));
    }
}

/// Čítanie ue(v) z bitov od `p`; `None` pri konci dát.
fn citaj_ue(b: &[bool], p: &mut usize) -> Option<u32> {
    let mut nuly = 0;
    while !*b.get(*p)? {
        nuly += 1;
        *p += 1;
        if nuly > 31 {
            return None;
        }
    }
    let mut x = 0u64;
    for _ in 0..=nuly {
        x = (x << 1) | u64::from(*b.get(*p)?);
        *p += 1;
    }
    u32::try_from(x - 1).ok()
}

/// Prepíše v každom SPS toku rozmery obrazu a okno orezania (H.265 7.3.2.2.1); ostatné bity SPS ostávajú. SPS
/// s viac podvrstvami (iná dĺžka profile_tier_level) ostane bez zmeny. Vráti nový tok a počet zmenených SPS.
fn prepis_sps(tok: &[u8], zmena: impl Fn(&mut u32, &mut u32, &mut [u32; 4])) -> (Vec<u8>, usize) {
    let mut von = Vec::with_capacity(tok.len() + 32);
    let mut zmenenych = 0;
    for j in jednotky_annex_b(tok) {
        von.extend_from_slice(&[0, 0, 0, 1]);
        let nove = (|| {
            if j.len() < 3 || (j[0] >> 1) & 0x3F != 33 {
                return None;
            }
            let b: Vec<bool> =
                rbsp(&j[2..]).iter().flat_map(|x| (0..8).rev().map(move |i| (x >> i) & 1 == 1)).collect();
            // sps_max_sub_layers_minus1 = 0 → profile_tier_level má 96 bitov
            if b.len() < 110 || b[4] || b[5] || b[6] {
                return None;
            }
            let mut p = 4 + 3 + 1 + 96;
            let id = citaj_ue(&b, &mut p)?;
            let farba = citaj_ue(&b, &mut p)?;
            if farba == 3 {
                return None;
            }
            let mut w = citaj_ue(&b, &mut p)?;
            let mut h = citaj_ue(&b, &mut p)?;
            let mut okno = [0u32; 4];
            let ma_okno = *b.get(p)?;
            p += 1;
            if ma_okno {
                for o in &mut okno {
                    *o = citaj_ue(&b, &mut p)?;
                }
            }
            zmena(&mut w, &mut h, &mut okno);
            let mut z = Bity(b[..4 + 3 + 1 + 96].to_vec());
            for v in [id, farba, w, h] {
                z.ue(v);
            }
            z.0.push(true);
            for o in okno {
                z.ue(o);
            }
            z.0.extend_from_slice(&b[p..]);
            while !z.0.len().is_multiple_of(8) {
                z.0.push(false);
            }
            // späť na bajty s ochranou proti štartovaciemu kódu (emulation_prevention_three_byte)
            let mut nal = j[..2].to_vec();
            let mut nuly = 0;
            for bajt in z.0.chunks(8).map(|c| c.iter().fold(0u8, |a, &x| (a << 1) | u8::from(x))) {
                if nuly >= 2 && bajt <= 3 {
                    nal.push(3);
                    nuly = 0;
                }
                nuly = if bajt == 0 { nuly + 1 } else { 0 };
                nal.push(bajt);
            }
            Some(nal)
        })();
        match nove {
            Some(n) => {
                zmenenych += 1;
                von.extend_from_slice(&n);
            }
            None => von.extend_from_slice(j),
        }
    }
    (von, zmenenych)
}

/// Zlé SPS zo skúšky H314 (`okno`, `okno2`, `velke`, `velke2`) a ďalšie hraničné hodnoty.
type ZmenaSps = (&'static str, fn(&mut u32, &mut u32, &mut [u32; 4]));
const ZLE_SPS: [ZmenaSps; 7] = [
    ("okno väčšie ako obraz", |_, _, o| *o = [0, 100_000, 0, 100_000]),
    ("okno 2^31 (pretečenie v 32 bitoch)", |_, _, o| *o = [1 << 31, 1 << 31, 0, 0]),
    ("ľavý okraj za obrazom", |w, _, o| *o = [*w, 0, 0, 0]),
    ("horný okraj za obrazom", |_, h, o| *o = [0, 0, *h, 0]),
    ("obraz 16384 × 16384", |w, h, _| (*w, *h) = (16384, 16384)),
    ("obraz 8192 × 4320", |w, h, _| (*w, *h) = (8192, 4320)),
    ("obraz 16888 × 8", |w, h, _| (*w, *h) = (16888, 8)),
];

/// Bez zmeny sa tok dekóduje celý – skúška nižšie tak naozaj mení platný tok.
#[test]
fn vlastny_tok_je_platny() {
    let b = dekoduj(&TOK, 1);
    assert_eq!((b.obrazov, b.chyb), (3, 0), "{}", b.prva_chyba);
    // prepis SPS bez zmeny hodnôt dá ten istý výsledok (zapisovač bitov a ochrana sú správne)
    let (t, n) = prepis_sps(&TOK, |_, _, _| {});
    assert_eq!(n, 1);
    let b = dekoduj(&t, 1);
    assert_eq!((b.obrazov, b.chyb), (3, 0), "{}", b.prva_chyba);
}

/// H314 D3, pád 1 a súvisiace: okno orezania väčšie ako obraz (aj s pretečením 32 bitov) – predtým pád v zápise
/// orezaného obrazu („range end index … out of range“). Teraz SPS neprejde rozborom a obraz sa nevydá.
#[test]
fn okno_orezania_vacsie_ako_obraz_bez_padu() {
    for (meno, zmena) in &ZLE_SPS[..4] {
        let (t, n) = prepis_sps(&TOK, zmena);
        assert_eq!(n, 1, "{meno}");
        for vlakien in [1, 2] {
            let b = dekoduj(&t, vlakien);
            assert_eq!(b.obrazov, 0, "{meno}: s neplatným SPS sa nesmie vydať žiadny obraz");
        }
    }
}

/// H314 D3, pád 2: SPS s obrazom 16384 × 16384 – predtým „memory allocation failed“ a koniec procesu (na RPi
/// s 1 GB by to zhodilo prehrávač). Teraz chyba „väčší ako úroveň 5.2“ bez vyhradenia pamäte.
#[test]
fn obrovsky_obraz_sa_odmietne_bez_pamate() {
    for (meno, zmena) in &ZLE_SPS[4..] {
        let (t, n) = prepis_sps(&TOK, zmena);
        assert_eq!(n, 1, "{meno}");
        let b = dekoduj(&t, 1);
        assert_eq!(b.obrazov, 0, "{meno}");
        if !meno.contains("16888") {
            assert!(b.prva_chyba.contains("väčší ako úroveň 5.2"), "{meno}: {}", b.prva_chyba);
        }
    }
}

/// D8: náhodne poškodený vlastný tok – 3 000 behov, žiadny pád.
#[test]
fn poskodeny_vlastny_tok_bez_padu() {
    let mut n = Nahoda(0x2545_F491_4F6C_DD1D);
    let (mut obrazov, mut chyb) = (0, 0);
    for k in 0..3000 {
        let t = poskod(&TOK, &mut n, k);
        let b = dekoduj(&t, 1 + k % 2);
        obrazov += b.obrazov;
        chyb += b.chyb;
    }
    println!("HEVC_POSKODENE vlastny_tok behov=3000 obrazov={obrazov} chyb_dekodovania={chyb} padov=0");
}

/// D8 (CI, `hevc.yml`): toky x265 z `ORCHIDEA_HEVC_TOKY` – každý so zlým SPS a s náhodnými zmenami; žiadny pád.
/// Bez premennej (bežný `cargo test`) sa nič neskúša.
#[test]
fn poskodene_toky_x265_bez_padu() {
    let Ok(priecinok) = std::env::var("ORCHIDEA_HEVC_TOKY") else {
        println!("HEVC_POSKODENE x265: ORCHIDEA_HEVC_TOKY nie je nastavené – vynechané");
        return;
    };
    let zmien: usize =
        std::env::var("ORCHIDEA_HEVC_POSKODENYCH").ok().and_then(|t| t.parse().ok()).unwrap_or(150);
    let mut toky: Vec<_> = std::fs::read_dir(&priecinok)
        .unwrap_or_else(|e| panic!("{priecinok}: {e}"))
        .flatten()
        .map(|z| z.path())
        .filter(|p| p.extension().is_some_and(|e| e == "hevc"))
        .collect();
    toky.sort();
    assert!(!toky.is_empty(), "žiadny tok .hevc v {priecinok}");
    let mut n = Nahoda(0x9E37_79B9_7F4A_7C15);
    let (mut behov, mut obrazov, mut chyb) = (0usize, 0usize, 0usize);
    for cesta in &toky {
        let tok = std::fs::read(cesta).unwrap();
        let meno = cesta.file_name().unwrap().to_string_lossy().into_owned();
        // veľké toky (720p) menej ráz – čas CI
        let pocet = if tok.len() > 150_000 { zmien / 5 } else { zmien };
        let cisty = dekoduj(&tok, 2);
        assert!(
            cisty.obrazov > 0 && cisty.chyb == 0,
            "{meno}: nepoškodený tok má ísť celý ({})",
            cisty.prva_chyba
        );
        for (popis, zmena) in &ZLE_SPS {
            let (t, zmenenych) = prepis_sps(&tok, zmena);
            assert!(zmenenych > 0, "{meno}: SPS sa nepodarilo prepísať");
            let b = dekoduj(&t, 1);
            assert_eq!(b.obrazov, 0, "{meno}: {popis} – neplatný obraz sa nesmie vydať");
            behov += 1;
        }
        for k in 0..pocet {
            let t = poskod(&tok, &mut n, k);
            let b = dekoduj(&t, 1 + k % 2);
            behov += 1;
            obrazov += b.obrazov;
            chyb += b.chyb;
        }
    }
    println!(
        "HEVC_POSKODENE x265 tokov={} behov={behov} obrazov={obrazov} chyb_dekodovania={chyb} padov=0",
        toky.len()
    );
}

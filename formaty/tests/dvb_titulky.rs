//! Obrazové titulky DVB: vlastný kodér skúšobných segmentov podľa normy EN 300 743 (všetky tvary behov) → dekodér:
//! body, polia, palety, mapy, epocha, výber strany, okno obrazovky, poškodené dáta bez pádu.

use orchidea_formaty::dvb_titulky::{
    DekoderDvb, KONIEC, OBJEKT, OBLAST, OBRAZOVKA, PALETA, STRANA, StranaTitulkov,
};
use orchidea_formaty::pgs::ycbcr_na_argb;

const MODRA: u32 = 0xff00_00ff;
const CERVENA: u32 = 0xffff_0000;

#[derive(Default)]
struct Zapis {
    v: Vec<u8>,
    bitov: usize,
}

impl Zapis {
    fn daj(&mut self, hodnota: usize, n: usize) {
        for i in (0..n).rev() {
            if self.bitov.is_multiple_of(8) {
                self.v.push(0);
            }
            let kam = self.v.len() - 1;
            self.v[kam] |= ((hodnota >> i & 1) as u8) << (7 - self.bitov % 8);
            self.bitov += 1;
        }
    }

    /// Beh `n` bodov s kódom `k`; vráti, koľko bodov sa zapísalo.
    fn beh(&mut self, hlbka: usize, k: usize, n: usize) -> usize {
        // (najmenej bodov, najviac, úvod a jeho bity, bity dĺžky, posun dĺžky)
        let tvary: &[(usize, usize, usize, usize, usize, usize)] = match (hlbka, k) {
            (2, _) => {
                &[(29, 284, 0b00_0011, 6, 8, 29), (12, 27, 0b00_0010, 6, 4, 12), (3, 10, 0b001, 3, 3, 3)]
            }
            (4, _) => {
                &[(25, 280, 0b0000_1111, 8, 8, 25), (9, 24, 0b0000_1110, 8, 4, 9), (4, 7, 0b00_0010, 6, 2, 4)]
            }
            _ => &[(3, 127, 0b1, 9, 7, 0)],
        };
        // beh 3 až 9 bodov s kódom 0 má pri 16 farbách vlastný krátky tvar
        if hlbka == 4 && k == 0 && (3..=9).contains(&n) {
            self.daj(n - 2, 8);
            return n;
        }
        for &(od, najviac, uvod, bitov, dlzka, posun) in tvary {
            if n >= od {
                let n = n.min(najviac);
                self.daj(uvod, bitov);
                self.daj(n - posun, dlzka);
                self.daj(k, hlbka);
                return n;
            }
        }
        match (hlbka, k, n) {
            (_, 1.., _) => self.daj(k, hlbka),
            (2, _, 2) => {
                self.daj(0b00_0001, 6);
                return 2;
            }
            (2, ..) => self.daj(0b0001, 4),
            (4, _, 2) => {
                self.daj(0b0000_1101, 8);
                return 2;
            }
            (4, ..) => self.daj(0b0000_1100, 8),
            _ => {
                self.daj(n, 16);
                return n;
            }
        }
        1
    }

    fn zarovnaj(&mut self) {
        self.bitov = self.v.len() * 8;
    }
}

/// Riadky jedného poľa ako bloky kódov.
fn pole(body: &[u8], sirka: usize, hlbka: usize, parita: usize) -> Vec<u8> {
    let mut z = Zapis::default();
    for r in body.chunks(sirka).skip(parita).step_by(2) {
        z.daj(
            match hlbka {
                2 => 0x10,
                4 => 0x11,
                _ => 0x12,
            },
            8,
        );
        let mut i = 0;
        while i < sirka {
            let n = r[i..].iter().take_while(|&&k| k == r[i]).count();
            i += z.beh(hlbka, usize::from(r[i]), n);
        }
        // koniec reťazca
        match hlbka {
            2 => z.daj(0, 6),
            4 => z.daj(0, 8),
            _ => z.daj(0, 16),
        }
        z.zarovnaj();
        z.daj(0xF0, 8);
    }
    z.v
}

fn segment(druh: u8, strana: u16, telo: &[u8]) -> Vec<u8> {
    let mut v = vec![0x0F, druh];
    v.extend(strana.to_be_bytes());
    v.extend((telo.len() as u16).to_be_bytes());
    v.extend(telo);
    v
}

fn strana(cislo: u16, trva: u8, stav: u8, oblasti: &[(u8, u16, u16)]) -> Vec<u8> {
    let mut t = vec![trva, stav << 2];
    for (o, x, y) in oblasti {
        t.extend([*o, 0]);
        t.extend(x.to_be_bytes());
        t.extend(y.to_be_bytes());
    }
    segment(STRANA, cislo, &t)
}

/// Oblasť; `vyplnit` = kód pozadia, objekty = číslo a miesto.
fn oblast(
    cislo: u16,
    id: u8,
    (s, v): (u16, u16),
    hlbka: u8,
    vyplnit: Option<u8>,
    objekty: &[(u16, u16, u16)],
) -> Vec<u8> {
    let kod = vyplnit.unwrap_or(0);
    let mut t = vec![id, if vyplnit.is_some() { 8 } else { 0 }];
    t.extend(s.to_be_bytes());
    t.extend(v.to_be_bytes());
    t.push(
        match hlbka {
            2 => 1,
            4 => 2,
            _ => 3,
        } << 2,
    );
    t.extend([id, kod, (kod << 4) | ((kod & 3) << 2)]);
    for (o, x, y) in objekty {
        t.extend([o.to_be_bytes(), x.to_be_bytes(), y.to_be_bytes()].concat());
    }
    segment(OBLAST, cislo, &t)
}

fn objekt(cislo: u16, id: u16, priznaky: u8, horne: &[u8], dolne: &[u8]) -> Vec<u8> {
    let mut t = id.to_be_bytes().to_vec();
    t.push(priznaky);
    t.extend((horne.len() as u16).to_be_bytes());
    t.extend((dolne.len() as u16).to_be_bytes());
    t.extend([horne, dolne].concat());
    segment(OBJEKT, cislo, &t)
}

fn cely_objekt(cislo: u16, id: u16, body: &[u8], sirka: usize, hlbka: usize) -> Vec<u8> {
    objekt(cislo, id, 0, &pole(body, sirka, hlbka, 0), &pole(body, sirka, hlbka, 1))
}

fn jedna(mut v: Vec<StranaTitulkov>) -> StranaTitulkov {
    assert_eq!(v.len(), 1);
    v.remove(0)
}

/// Náhodný obrázok s dlhými aj krátkymi behmi.
fn obrazok(s: usize, v: usize, farieb: u32, semeno: &mut u32) -> Vec<u8> {
    let mut nahoda = |n: u32| {
        *semeno = semeno.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (*semeno >> 8) % n
    };
    let mut body = Vec::new();
    while body.len() < s * v {
        let n = match nahoda(3) {
            0 => 1 + nahoda(3),
            1 => 1 + nahoda(30),
            _ => 1 + nahoda(400),
        };
        let k = nahoda(farieb) as u8;
        body.extend(std::iter::repeat_n(k, n as usize));
    }
    body.truncate(s * v);
    body
}

#[test]
fn body_vsetkych_hlbok_a_behov() {
    let mut semeno = 7;
    for (hlbka, farieb) in [(2u8, 4), (4, 16), (8, 256)] {
        // vlastná paleta: každý kód iný jas
        let mut paleta = vec![1, 0];
        for k in 0..farieb {
            let bit = match hlbka {
                2 => 0x80,
                4 => 0x40,
                _ => 0x20,
            };
            paleta.extend([k as u8, bit | 1, 16 + (k * 200 / farieb) as u8, 128, 128, k as u8]);
        }
        let farba = |k: u8| ycbcr_na_argb(16 + (u32::from(k) * 200 / farieb) as u8, 128, 128, 255 - k, false);
        for v in [1usize, 2, 37] {
            let body = obrazok(700, v, farieb, &mut semeno);
            let p = [
                strana(5, 9, 2, &[(1, 10, 400)]),
                oblast(5, 1, (700, v as u16), hlbka, None, &[(3, 0, 0)]),
                segment(PALETA, 5, &paleta),
                cely_objekt(5, 3, &body, 700, usize::from(hlbka)),
                segment(KONIEC, 5, &[]),
            ];
            let s = jedna(DekoderDvb::novy(&[]).paket(&p.concat()));
            assert_eq!((s.trva_s, s.zobrazenie.video), (9, (720, 576)));
            let o = &s.zobrazenie.obrazky[0];
            assert_eq!((o.x, o.y, o.sirka, usize::from(o.vyska)), (10, 400, 700, v));
            let ma: Vec<u32> = body.iter().map(|&k| farba(k)).collect();
            assert!(o.argb == ma, "hĺbka {hlbka}, výška {v}");
        }
    }
}

#[test]
fn hlavicka_vysielania_koniec_paketu_a_prazdna_strana() {
    let mut d = DekoderDvb::novy(&[0, 5, 0, 5]);
    // paket z vysielania: 0x20 0x00, segmenty, 0xFF; bez segmentu KONIEC sa strana ukáže na konci paketu
    let mut p = vec![0x20, 0];
    p.extend(strana(5, 3, 2, &[(1, 0, 0)]));
    p.extend(oblast(5, 1, (8, 2), 4, Some(4), &[]));
    p.push(0xFF);
    let s = jedna(d.paket(&p));
    assert_eq!(s.zobrazenie.obrazky[0].argb, vec![MODRA; 16], "vyplnenie farbou z predvolenej palety");
    // strana bez oblastí titulky zmaže
    let s = jedna(d.paket(&[strana(5, 3, 0, &[]), segment(KONIEC, 5, &[])].concat()));
    assert!(s.zobrazenie.obrazky.is_empty());
    // oblasť z epochy ostáva a dá sa ukázať na inom mieste
    let s = jedna(d.paket(&strana(5, 3, 0, &[(1, 100, 50)])));
    assert_eq!((s.zobrazenie.obrazky[0].x, s.zobrazenie.obrazky[0].argb[0]), (100, MODRA));
    // nová epocha ju zabudne
    assert!(jedna(d.paket(&strana(5, 3, 2, &[(1, 0, 0)]))).zobrazenie.obrazky.is_empty());
    assert!(d.paket(&[]).is_empty() && d.paket(&segment(KONIEC, 5, &[])).is_empty(), "bez zmeny nič");
}

#[test]
fn polia_nemenna_farba_a_mapy() {
    let riadok = |k: u8| pole(&[k; 4], 4, 2, 0);
    let ukaz = |hlbka, pozadie, priznaky, horne: &[u8], dolne: &[u8]| {
        let p = [
            strana(1, 3, 2, &[(1, 0, 0)]),
            oblast(1, 1, (4, 4), hlbka, Some(pozadie), &[(7, 0, 0)]),
            objekt(1, 7, priznaky, horne, dolne),
        ];
        let s = jedna(DekoderDvb::novy(&[]).paket(&p.concat()));
        s.zobrazenie.obrazky[0].argb.chunks(4).map(|r| r[0]).collect::<Vec<_>>()
    };
    let (biela, cierna, siva) = (0xffff_ffff, 0xff00_0000, 0xff80_8080);
    assert_eq!(ukaz(2, 1, 0, &riadok(2), &riadok(3)), [cierna, siva, biela, biela], "polia sa striedajú");
    assert_eq!(
        ukaz(2, 1, 0, &riadok(2), &[]),
        [cierna, cierna, biela, biela],
        "bez dolného poľa sa zopakuje horné"
    );
    // predvolená mapa: kód 2 v oblasti so 16 farbami je 8 (čierna), 1 je 7 (biela)
    assert_eq!(ukaz(4, 1, 0, &riadok(2), &riadok(1)), [cierna, biela, CERVENA, CERVENA]);
    // vlastná mapa: kód 2 je 1 (červená), kód 3 je 4 (modrá); mapa z horného poľa platí aj pre dolné
    let s_mapou = [vec![0x20, 0x00, 0x14], riadok(2)].concat();
    assert_eq!(ukaz(4, 2, 0, &s_mapou, &riadok(3))[..2], [CERVENA, MODRA]);
    // nemenná farba 1 nechá, čo je pod ňou (kód 2 = zelená)
    assert_eq!(ukaz(4, 2, 2, &s_mapou, &riadok(3))[..2], [0xff00_ff00, MODRA]);
}

#[test]
fn skratena_paleta_a_priehladnost() {
    // Y = 0b101010, Cr = 0b1001, Cb = 0b0110, T = 0b01; potom jas 0 = priehľadná
    let zapis = [0b1010_1010, 0b0101_1001];
    let paleta = [vec![1, 0, 1, 0x40], zapis.to_vec(), vec![2, 0x40, 0, 0]].concat();
    let p = [
        strana(1, 3, 2, &[(1, 0, 0), (2, 0, 9)]),
        oblast(1, 1, (1, 1), 4, Some(1), &[]),
        oblast(1, 2, (1, 1), 4, Some(2), &[]),
        segment(PALETA, 1, &paleta),
        segment(PALETA, 1, &[&[2u8, 0], &paleta[2..]].concat()),
    ];
    let s = jedna(DekoderDvb::novy(&[]).paket(&p.concat()));
    assert_eq!(s.zobrazenie.obrazky.len(), 1, "priehľadná oblasť sa neposiela");
    assert_eq!(s.zobrazenie.obrazky[0].argb, [ycbcr_na_argb(168, 96, 144, 191, false)]);
}

#[test]
fn vyber_strany_v_spolocnom_toku() {
    let titulok = |cislo, kod| {
        [
            strana(cislo, 3, 2, &[(1, 0, 0)]),
            oblast(cislo, 1, (4, 2), 4, None, &[(7, 0, 0)]),
            cely_objekt(cislo, 7, &[kod; 8], 4, 4),
            segment(KONIEC, cislo, &[]),
        ]
        .concat()
    };
    let spolu = [titulok(10, 1), titulok(20, 4)].concat();
    let farba = |d: &mut DekoderDvb| jedna(d.paket(&spolu)).zobrazenie.obrazky[0].argb[0];
    assert_eq!(farba(&mut DekoderDvb::novy(&[0, 10, 0, 10])), CERVENA);
    assert_eq!(farba(&mut DekoderDvb::novy(&[0, 20, 0, 20])), MODRA);
    assert_eq!(farba(&mut DekoderDvb::novy(&[])), CERVENA, "bez údajov prvá strana");
    // spoločný objekt z doplnkovej strany
    for udaje in [&[0, 10, 0, 99][..], &[]] {
        let p = [
            strana(10, 3, 2, &[(1, 0, 0)]),
            oblast(10, 1, (4, 2), 4, None, &[(7, 0, 0)]),
            cely_objekt(99, 7, &[4; 8], 4, 4),
        ];
        assert_eq!(jedna(DekoderDvb::novy(udaje).paket(&p.concat())).zobrazenie.obrazky[0].argb[0], MODRA);
    }
}

#[test]
fn obrazovka_okno_a_orezanie() {
    let hd = |okno: bool| {
        let mut t = vec![if okno { 8 } else { 0 }, 7, 127, 4, 55];
        if okno {
            t.extend([100u16, 1819, 50, 1000].map(u16::to_be_bytes).concat());
        }
        segment(OBRAZOVKA, 1, &t)
    };
    for (okno, miesto, sirka) in [(false, (1900, 20), 20), (true, (2000, 70), 0)] {
        let p = [hd(okno), strana(1, 3, 2, &[(1, 1900, 20)]), oblast(1, 1, (30, 2), 8, Some(4), &[])];
        let z = jedna(DekoderDvb::novy(&[]).paket(&p.concat())).zobrazenie;
        assert_eq!(z.video, (1920, 1080));
        match z.obrazky.first() {
            Some(o) => assert_eq!(((o.x, o.y), o.sirka, o.argb.len()), (miesto, sirka, 40)),
            None => assert_eq!(sirka, 0, "celá mimo obrazovky"),
        }
    }
}

#[test]
fn poskodene_data_bez_padu() {
    let mut semeno = 3;
    let body = obrazok(300, 20, 16, &mut semeno);
    let dobre = [
        strana(1, 3, 2, &[(1, 5, 5), (2, 9, 300)]),
        oblast(1, 1, (300, 20), 4, None, &[(7, 0, 0), (7, 250, 15)]),
        oblast(1, 2, (64, 64), 8, Some(3), &[(7, 4000, 4000)]),
        cely_objekt(1, 7, &body, 300, 4),
        segment(PALETA, 1, &[1, 0, 1, 0xE1, 5, 5, 5, 5, 2, 0xE0, 7]),
        segment(KONIEC, 1, &[]),
    ]
    .concat();
    for n in 0..dobre.len() {
        DekoderDvb::novy(&[]).paket(&dobre[..n]);
    }
    let mut d = DekoderDvb::novy(&[]);
    for _ in 0..4000 {
        let mut zle = dobre.clone();
        for _ in 0..4 {
            semeno = semeno.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let kde = (semeno >> 8) as usize % zle.len();
            zle[kde] = semeno as u8;
        }
        d.paket(&zle);
    }
    // priveľké oblasti sa odmietnu
    let p = [strana(1, 3, 2, &[(1, 0, 0)]), oblast(1, 1, (65535, 65535), 8, Some(1), &[])];
    assert!(jedna(DekoderDvb::novy(&[]).paket(&p.concat())).zobrazenie.obrazky.is_empty());
}

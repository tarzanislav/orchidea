//! H84: rovina OSD a titulkov nad videom – prekreslenie len zmeneného výrezu do trvalej roviny ([`RovinaArgb`]) je
//! bod po bode rovnaké ako kreslenie celej roviny ([`argb_roviny`]): hodiny (riadok času), posuvník (os a bublina
//! posunu), pauza, titulky (nové, zmiznuté, posun nad panel OSD) – pri mierke 1 (1080p), 2/3 (720p) a 2 (4K).
//! Ručná skúška `h84_meranie_x86` zmeria čas prekreslenia pred a po (na x86, `--ignored --nocapture`).

use orchidea_media::titulky::rozober;
use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::navigacia::Obdlznik;
use orchidea_tv::s3::{OsdS3, RovinaArgb, TitulkyS3, UdajeOsd, UdalostOsd, UdalostTitulkov, argb_roviny};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

const SUBOR: &str = "WEBVTT

1
00:00:01.000 --> 00:00:03.000
Prvý riadok titulkov

2
00:00:02.500 --> 00:00:04.000
<c.yellow>Súbežný</c> a <b>tučný</b> text

3
00:00:05.000 --> 00:00:06.000 line:0
Hore

4
00:00:07.000 --> 00:00:08.000 line:-1 position:10% align:start size:40%
Vľavo dole v užšej oblasti, ktorá sa zalomí do viacerých riadkov <i>v kurzíve</i>
";

/// Mierky: 1080p, 720p, 4K.
const MIERKY: [f32; 3] = [1.0, 2.0 / 3.0, 2.0];

fn v() -> Vzhlad<'static> {
    Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }
}

/// OSD a titulky filmu (ako v prehrávači: najprv OSD, potom titulky).
struct Scena {
    osd: OsdS3,
    tit: TitulkyS3,
}

impl Scena {
    fn nova() -> Scena {
        let st = StupnicaTv::REFERENCNA;
        let osd = OsdS3::z_udajov(
            st,
            UdajeOsd {
                nazov: "Film s dlhším názvom".into(),
                podnazov: Some("Podnázov".into()),
                dlzka_ms: 5_400_000,
                ..Default::default()
            },
        );
        let mut tit = TitulkyS3::nove(st);
        tit.udalost(UdalostTitulkov::Nove(Some(Box::new(rozober(SUBOR.as_bytes()).expect("titulky")))));
        Scena { osd, tit }
    }

    fn kresli(&self, k: &mut Kreslic) {
        let v = v();
        if self.osd.viditelne() {
            self.osd.kresli_do(k, &v);
        }
        self.tit.kresli_do(k, &v);
    }

    /// Prekreslí výrez roviny ako prehrávač: odložené pozadie OSD a popredie s titulkami.
    fn prekresli(&self, r: &mut RovinaArgb, z: (usize, usize, usize, usize)) {
        let v = v();
        let pozadie = |k: &mut Kreslic| self.osd.kresli_pozadie(k, &v);
        let oblast = self.osd.oblast_pozadia().map(|o| (o, &pozadie as &dyn Fn(&mut Kreslic)));
        r.prekresli_s_pozadim(z, oblast, |k| {
            self.osd.kresli_popredie(k, &v);
            self.tit.kresli_do(k, &v);
        });
    }

    /// Udalosť OSD → oblasti na prekreslenie (a titulky nad OSD, ako robí prehrávač každé kolo).
    fn osd(&mut self, u: UdalostOsd) -> Vec<Obdlznik> {
        let mut v: Vec<Obdlznik> = self.osd.udalost(u).prekresli.into_iter().collect();
        v.extend(self.tit.udalost(UdalostTitulkov::Osd(self.osd.horny_okraj())));
        v
    }

    fn stav(&mut self, poloha_ms: u64, pauza: bool) -> Vec<Obdlznik> {
        self.osd(UdalostOsd::Stav { poloha_ms, dlzka_ms: 5_400_000, pauza })
    }

    fn cas_titulkov(&mut self, ms: u64) -> Vec<Obdlznik> {
        self.tit.udalost(UdalostTitulkov::Cas(ms)).into_iter().collect()
    }
}

/// Zjednotenie oblastí (ako `zjednot` v prehrávači).
fn spolu(o: &[Obdlznik]) -> Option<Obdlznik> {
    let x0 = o.iter().map(|r| r.x).reduce(f32::min)?;
    let y0 = o.iter().map(|r| r.y).reduce(f32::min)?;
    let x1 = o.iter().map(|r| r.x + r.w).reduce(f32::max)?;
    let y1 = o.iter().map(|r| r.y + r.h).reduce(f32::max)?;
    Some(Obdlznik::novy(x0, y0, x1 - x0, y1 - y0))
}

/// Nakreslí scénu celú, zmení ju (`zmen` vráti oblasti), prekreslí len výrez a porovná s celým kreslením novej
/// scény bod po bode. Vráti podiel výrezu z roviny.
fn over(m: f32, co: &str, priprav: impl Fn(&mut Scena), zmen: impl Fn(&mut Scena) -> Vec<Obdlznik>) -> f32 {
    let mut s = Scena::nova();
    priprav(&mut s);
    let mut r = RovinaArgb::nova(m);
    let (w, h) = r.rozmer();
    s.prekresli(&mut r, (0, 0, w, h));
    let oblasti = zmen(&mut s);
    let o = spolu(&oblasti).unwrap_or_else(|| panic!("{co} (mierka {m}): zmena bez oblasti"));
    let z = r.vyrez(o);
    s.prekresli(&mut r, z);
    let cela = argb_roviny(m, |k| s.kresli(k));
    assert_eq!(cela.len(), w * h);
    let mut zle = 0usize;
    let mut prvy = None;
    for y in 0..h {
        for x in 0..w {
            if r.bod(x, y) != cela[y * w + x] {
                zle += 1;
                prvy.get_or_insert((x, y, r.bod(x, y), cela[y * w + x]));
            }
        }
    }
    assert_eq!(zle, 0, "{co} (mierka {m}): {zle} bodov iných, prvý {prvy:x?}, výrez {z:?}");
    (z.2 * z.3) as f32 / (w * h) as f32
}

/// OSD zobrazené (prvý kláves), film beží.
fn s_osd(s: &mut Scena) {
    s.stav(61_000, false);
    s.osd(UdalostOsd::Kluc(Kluc::Dole));
}

#[test]
fn h84_hodiny_a_posuvnik() {
    for m in MIERKY {
        // hodiny: ďalšia sekunda – len riadok času, malý výrez
        let podiel = over(m, "hodiny", s_osd, |s| s.stav(62_000, false));
        assert!(podiel < 0.15, "hodiny: výrez {podiel} roviny");
        // posuvník: veľký skok polohy (os, bod polohy, oba časy)
        over(m, "posuvník skok", s_osd, |s| s.stav(3_700_000, false));
        // posun ovládačom na osi: bublina s časom namiesto názvu
        over(
            m,
            "posuvník bublina",
            |s| {
                s_osd(s);
                s.osd(UdalostOsd::Kluc(Kluc::Hore));
            },
            |s| s.osd(UdalostOsd::Kluc(Kluc::Vpravo)),
        );
        // pauza: panel (ikona tlačidla)
        over(m, "pauza", s_osd, |s| s.stav(61_000, true));
        // zameranie tlačidla
        over(m, "zameranie", s_osd, |s| s.osd(UdalostOsd::Kluc(Kluc::Vpravo)));
    }
}

#[test]
fn h84_titulky() {
    for m in MIERKY {
        // nové titulky (bez OSD), súbežná druhá udalosť, zmiznutie, hore, vľavo s kurzívou
        over(m, "titulky prvé", |_| {}, |s| s.cas_titulkov(1_000));
        over(m, "titulky súbežné", |s| drop(s.cas_titulkov(1_000)), |s| s.cas_titulkov(2_600));
        over(m, "titulky zmiznú", |s| drop(s.cas_titulkov(2_600)), |s| s.cas_titulkov(4_500));
        over(m, "titulky hore", |s| drop(s.cas_titulkov(4_500)), |s| s.cas_titulkov(5_200));
        over(m, "titulky vľavo", |s| drop(s.cas_titulkov(5_200)), |s| s.cas_titulkov(7_100));
        // titulky a hodiny v tom istom kole (zjednotený výrez)
        over(
            m,
            "titulky s hodinami",
            |s| {
                s_osd(s);
                s.cas_titulkov(1_000);
            },
            |s| {
                let mut v = s.stav(62_000, false);
                v.extend(s.cas_titulkov(2_600));
                v
            },
        );
        // OSD sa zobrazí a skryje: len oblasť pozadia (clona a panel), nie celá rovina
        let podiel =
            over(m, "zobrazenie OSD", |s| drop(s.stav(61_000, false)), |s| s.osd(UdalostOsd::Kluc(Kluc::Ok)));
        assert!(podiel < 0.6, "zobrazenie OSD: výrez {podiel} roviny");
        let podiel = over(m, "skrytie OSD", s_osd, |s| s.osd(UdalostOsd::Kluc(Kluc::Spat)));
        assert!(podiel < 0.6, "skrytie OSD: výrez {podiel} roviny");
        // OSD sa skryje → titulky klesnú dole
        over(
            m,
            "titulky po skrytí OSD",
            |s| {
                s_osd(s);
                s.cas_titulkov(1_000);
            },
            |s| s.osd(UdalostOsd::Kluc(Kluc::Spat)),
        );
    }
}

/// Celý priebeh na jednej rovine (ako v prehrávači): po každom kroku sa prekreslí len zjednotený výrez a rovina je
/// bod po bode rovnaká ako celé kreslenie – aj s pozadím OSD odloženým pri prvom zobrazení a použitým znova.
#[test]
fn h84_priebeh_s_odlozenym_pozadim() {
    type Krok = fn(&mut Scena) -> Vec<Obdlznik>;
    let kroky: [(&str, Krok); 12] = [
        ("titulky", |s| s.cas_titulkov(1_000)),
        ("zobraz OSD", |s| s.osd(UdalostOsd::Kluc(Kluc::Dole))),
        ("sekunda", |s| s.stav(62_000, false)),
        ("titulky a sekunda", |s| {
            let mut v = s.stav(63_000, false);
            v.extend(s.cas_titulkov(2_600));
            v
        }),
        ("skry OSD", |s| s.osd(UdalostOsd::Kluc(Kluc::Spat))),
        ("titulky preč", |s| s.cas_titulkov(4_500)),
        ("zobraz znova", |s| s.osd(UdalostOsd::Kluc(Kluc::Ok))),
        ("pauza", |s| s.stav(63_000, true)),
        // H421: ▲ na časovej osi otvorí okno Zvuk a titulky – na os ▼ a ▲ z pása tlačidiel
        ("os", |s| {
            let mut v = s.osd(UdalostOsd::Kluc(Kluc::Dole));
            v.extend(s.osd(UdalostOsd::Kluc(Kluc::Hore)));
            v
        }),
        ("bublina", |s| s.osd(UdalostOsd::Kluc(Kluc::Vlavo))),
        ("okno Zvuk a titulky", |s| s.osd(UdalostOsd::Kluc(Kluc::Hore))),
        ("okno zavrieť", |s| s.osd(UdalostOsd::Kluc(Kluc::Spat))),
    ];
    for m in MIERKY {
        let mut s = Scena::nova();
        s.stav(61_000, false);
        // nová rovina je celá priehľadná – ako kreslenie bez OSD a titulkov (prehrávač ju preto celú nekreslí)
        let mut r = RovinaArgb::nova(m);
        let (w, h) = r.rozmer();
        let prazdna = argb_roviny(m, |k| s.kresli(k));
        assert!((0..w * h).all(|i| r.bod(i % w, i / w) == prazdna[i]), "nová rovina (mierka {m})");
        for (co, krok) in kroky {
            let oblasti = krok(&mut s);
            let Some(o) = spolu(&oblasti) else { continue };
            let z = r.vyrez(o);
            s.prekresli(&mut r, z);
            let cela = argb_roviny(m, |k| s.kresli(k));
            let zle = (0..w * h).filter(|&i| r.bod(i % w, i / w) != cela[i]).count();
            assert_eq!(zle, 0, "{co} (mierka {m}): {zle} bodov iných");
        }
    }
}

/// Ručná skúška (x86): `cargo test -p orchidea-tv --test s3_rovina_vyrez -- --ignored --nocapture` – najkratší čas
/// jedného prekreslenia z `H84_OPAKOVANI` (20) pokusov: doteraz (celá rovina dvakrát + bajty v novej pamäti) a po H84
/// (trvalá rovina, odložené pozadie, len výrez). Každý úsek je samostatná funkcia `h84_usek_*` – počet inštrukcií
/// zmeria aj `valgrind --tool=callgrind` (nezávisle od záťaže stroja).
#[test]
#[ignore]
fn h84_meranie_x86() {
    let opakovani: usize = std::env::var("H84_OPAKOVANI").ok().and_then(|v| v.parse().ok()).unwrap_or(20);
    let mut s = Scena::nova();
    s_osd(&mut s);
    s.cas_titulkov(1_000);
    let mut r = RovinaArgb::nova(1.0);
    let (w, h) = r.rozmer();
    s.prekresli(&mut r, (0, 0, w, h));
    let najmenej = |f: &mut dyn FnMut()| {
        (0..opakovani)
            .map(|_| {
                let t = std::time::Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1000.0
            })
            .fold(f64::MAX, f64::min)
    };
    let pred = najmenej(&mut || h84_usek_pred(&s));
    let mut poloha = 61_000;
    let hodiny = najmenej(&mut || {
        poloha += 1000;
        h84_usek_hodiny(&mut s, &mut r, poloha)
    });
    let mut i = 0;
    let titulky = najmenej(&mut || {
        i += 1;
        h84_usek_titulky(&mut s, &mut r, if i % 2 == 1 { 2_600 } else { 1_000 })
    });
    let panel = najmenej(&mut || {
        i += 1;
        h84_usek_panel(&mut s, &mut r, if i % 2 == 0 { Kluc::Vpravo } else { Kluc::Vlavo })
    });
    let zobrazenie = najmenej(&mut || h84_usek_zobraz_skry(&mut s, &mut r));
    let cela = najmenej(&mut || h84_usek_cela(&s, &mut r));
    println!(
        "H84_MERANIE pred_ms={pred:.2} po_hodiny_ms={hodiny:.3} po_titulky_ms={titulky:.3} po_panel_ms={panel:.3} \
         po_zobraz_a_skry_ms={zobrazenie:.3} po_cela_ms={cela:.2}"
    );
}

/// Doteraz: celá rovina dvakrát (nové kresliče) a bajty v novej pamäti.
#[inline(never)]
fn h84_usek_pred(s: &Scena) {
    let body = argb_roviny(1.0, |k| s.kresli(k));
    let bajty: Vec<u8> = body.iter().flat_map(|b| b.to_le_bytes()).collect();
    std::hint::black_box(&bajty);
}

/// Hodiny: ďalšia sekunda – riadok času.
#[inline(never)]
fn h84_usek_hodiny(s: &mut Scena, r: &mut RovinaArgb, poloha: u64) {
    let o = spolu(&s.stav(poloha, false)).expect("riadok času");
    let z = r.vyrez(o);
    s.prekresli(r, z);
}

/// Titulky: ďalšia zmena udalostí.
#[inline(never)]
fn h84_usek_titulky(s: &mut Scena, r: &mut RovinaArgb, cas: u64) {
    let o = spolu(&s.cas_titulkov(cas)).expect("titulky");
    let z = r.vyrez(o);
    s.prekresli(r, z);
}

/// Panel: zameranie ďalšieho tlačidla.
#[inline(never)]
fn h84_usek_panel(s: &mut Scena, r: &mut RovinaArgb, k: Kluc) {
    let o = spolu(&s.osd(UdalostOsd::Kluc(k))).expect("panel");
    let z = r.vyrez(o);
    s.prekresli(r, z);
}

/// Skrytie a znova zobrazenie OSD (dve prekreslenia oblasti pozadia, pozadie odložené).
#[inline(never)]
fn h84_usek_zobraz_skry(s: &mut Scena, r: &mut RovinaArgb) {
    for k in [Kluc::Spat, Kluc::Dole] {
        let o = spolu(&s.osd(UdalostOsd::Kluc(k))).expect("OSD");
        let z = r.vyrez(o);
        s.prekresli(r, z);
    }
}

/// Celá rovina (odložené pozadie).
#[inline(never)]
fn h84_usek_cela(s: &Scena, r: &mut RovinaArgb) {
    let (w, h) = r.rozmer();
    s.prekresli(r, (0, 0, w, h));
}

//! H87: zoznam stôp v OSD S3 (Zvuk, Titulky, Kapitoly) – otvorenie a zatvorenie prekreslí len oblasť dolného panela
//! a panela zoznamu (nie celú rovinu), pohyb v zozname len dva zmenené riadky (pri posune zoznamu všetky riadky),
//! zmena kapitoly počas otvoreného zoznamu len riadky. Výrez je bod po bode rovnaký ako kreslenie celej roviny
//! ([`argb_roviny`]) pri mierke 1 (1080p), 2/3 (720p) a 2 (4K) – rovnaký štýl ako `s3_rovina_vyrez.rs` (H84).
//!
//! Kreslenie po pásoch ([`RovinaArgb::prekresli_cast`]): veľká zmena sa rozloží do viacerých kôl slučky (aj prvé
//! zobrazenie OSD s pozadím kresleným po pásoch); po dokreslení všetkých pásov je rovina rovnaká ako celé kreslenie.
//! Ručná skúška `h87_meranie_x86` zmeria otvorenie a zatvorenie zoznamu pred a po (`--ignored --nocapture`).

use orchidea_media::titulky::rozober;
use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::navigacia::Obdlznik;
use orchidea_tv::s3::{
    KapitolaOsd, OsdS3, RovinaArgb, StopaTitulkovOsd, StopaZvukuOsd, TitulkyS3, UdajeOsd, UdalostOsd,
    UdalostTitulkov, ZonaOsd, argb_roviny,
};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

const SUBOR: &str = "WEBVTT

1
00:00:01.000 --> 00:00:30.000
Titulky nad panelom OSD
";

/// Mierky: 1080p, 720p, 4K.
const MIERKY: [f32; 3] = [1.0, 2.0 / 3.0, 2.0];
/// Dĺžka filmu (s hodinami – kapitoly s časom h:mm:ss).
const DLZKA: u64 = 5_400_000;
/// Výrez (x, y, šírka, výška) v obrazových bodoch.
type Vyrez = (usize, usize, usize, usize);

fn v() -> Vzhlad<'static> {
    Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }
}

/// OSD so zvukom (3 stopy), titulkami (14 stôp – zoznam siaha po vrch a posúva sa) a kapitolami (6) a titulky filmu.
struct Scena {
    osd: OsdS3,
    tit: TitulkyS3,
}

impl Scena {
    fn nova() -> Scena {
        let st = StupnicaTv::REFERENCNA;
        let zvuk = (0..3)
            .map(|i| StopaZvukuOsd {
                prud: Some(i + 1),
                jazyk: Some(["slk", "ces", "eng"][i as usize].into()),
                kodek: Some("ac3".into()),
                kanaly: Some(6),
                komentar: i == 2,
                ..Default::default()
            })
            .collect();
        let titulky = (0..14)
            .map(|i| StopaTitulkovOsd {
                id: format!("ext_{i}"),
                nazov: (i % 3 == 0).then(|| format!("Titulky číslo {i} s dlhším menom, ktoré sa skráti")),
                jazyk: Some(["slk", "ces", "eng", "deu"][i % 4].into()),
                sdh: i % 5 == 1,
                vynutene: i % 7 == 2,
            })
            .collect();
        let kapitoly = (0..6)
            .map(|i| KapitolaOsd {
                od_ms: i * 600_000,
                nazov: (i % 2 == 0).then(|| format!("Kapitola s menom {i}")),
            })
            .collect();
        let osd = OsdS3::z_udajov(
            st,
            UdajeOsd {
                nazov: "Film so zoznamom stôp".into(),
                podnazov: Some("S1 · D2".into()),
                dlzka_ms: DLZKA,
                zvuk,
                zvuk_vybrany: Some(1),
                titulky,
                titulky_vybrane: Some(4),
                kapitoly,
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

    /// Prekreslí výrez roviny ako prehrávač: odložené pozadie OSD a popredie s titulkami; `riadkov` = najviac
    /// riadkov jedného pásu (vráti zvyšok).
    fn prekresli_cast(&self, r: &mut RovinaArgb, z: Vyrez, riadkov: usize) -> Option<Vyrez> {
        let v = v();
        let pozadie = |k: &mut Kreslic| self.osd.kresli_pozadie(k, &v);
        let oblast = self.osd.oblast_pozadia().map(|o| (o, &pozadie as &dyn Fn(&mut Kreslic)));
        r.prekresli_cast(z, riadkov, oblast, |k| {
            self.osd.kresli_popredie(k, &v);
            self.tit.kresli_do(k, &v);
        })
        .zvysok
    }

    fn prekresli(&self, r: &mut RovinaArgb, z: Vyrez) {
        assert_eq!(self.prekresli_cast(r, z, usize::MAX), None);
    }

    /// Udalosť OSD → oblasti na prekreslenie (a titulky nad OSD, ako robí prehrávač každé kolo).
    fn osd(&mut self, u: UdalostOsd) -> Vec<Obdlznik> {
        let mut v: Vec<Obdlznik> = self.osd.udalost(u).prekresli.into_iter().collect();
        v.extend(self.tit.udalost(UdalostTitulkov::Osd(self.osd.horny_okraj())));
        v
    }

    fn kluce(&mut self, k: &[Kluc]) -> Vec<Obdlznik> {
        k.iter().flat_map(|&k| self.osd(UdalostOsd::Kluc(k))).collect()
    }

    fn stav(&mut self, poloha_ms: u64) -> Vec<Obdlznik> {
        self.osd(UdalostOsd::Stav { poloha_ms, dlzka_ms: DLZKA, pauza: false })
    }
}

/// Zjednotenie oblastí (ako `zjednot` v prehrávači).
fn spolu(o: &[Obdlznik]) -> Option<Obdlznik> {
    o.iter().copied().reduce(|a, b| a.spoj(&b))
}

/// Zjednotenie výrezov v obrazových bodoch (ako `zjednot_px` v prehrávači).
fn spolu_px(a: Option<Vyrez>, b: Option<Vyrez>) -> Option<Vyrez> {
    match (a, b) {
        (Some(a), Some(b)) => {
            let (x0, y0) = (a.0.min(b.0), a.1.min(b.1));
            let (x1, y1) = ((a.0 + a.2).max(b.0 + b.2), (a.1 + a.3).max(b.1 + b.3));
            Some((x0, y0, x1 - x0, y1 - y0))
        }
        (a, b) => a.or(b),
    }
}

/// Počet bodov roviny iných ako pri kreslení celej scény a prvý z nich.
fn rozdiel(r: &RovinaArgb, s: &Scena, m: f32) -> (usize, Option<(usize, usize, u32, u32)>) {
    let (w, h) = r.rozmer();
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
    (zle, prvy)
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
    let (zle, prvy) = rozdiel(&r, &s, m);
    assert_eq!(zle, 0, "{co} (mierka {m}): {zle} bodov iných, prvý {prvy:x?}, výrez {z:?}");
    (z.2 * z.3) as f32 / (w * h) as f32
}

/// OSD zobrazené (film beží v 2. kapitole, titulky na obrazovke).
fn s_osd(s: &mut Scena) {
    s.stav(700_000);
    s.tit.udalost(UdalostTitulkov::Cas(2_000));
    s.kluce(&[Kluc::Dole]);
}

/// Otvorený zoznam: zameranie na tlačidlo (Kapitoly 2×, Zvuk 3×, Titulky 4× vpravo od Prehrať) a OK.
fn otvor(s: &mut Scena, vpravo: usize) {
    s_osd(s);
    s.kluce(&vec![Kluc::Vpravo; vpravo]);
    s.kluce(&[Kluc::Ok]);
}

fn otvor_zvuk(s: &mut Scena) {
    otvor(s, 3);
    assert_eq!(s.osd.zameranie().0, ZonaOsd::Zvuk);
}

fn otvor_titulky(s: &mut Scena) {
    otvor(s, 4);
    assert_eq!(s.osd.zameranie().0, ZonaOsd::Titulky);
}

fn otvor_kapitoly(s: &mut Scena) {
    otvor(s, 2);
    assert_eq!(s.osd.zameranie().0, ZonaOsd::Kapitoly);
}

#[test]
fn h87_otvorenie_a_zatvorenie_zoznamu() {
    for m in MIERKY {
        let podiel = over(
            m,
            "otvorenie zvuku",
            |s| {
                s_osd(s);
                s.kluce(&[Kluc::Vpravo; 3]);
            },
            |s| s.kluce(&[Kluc::Ok]),
        );
        assert!(podiel < 0.6, "otvorenie zvuku: výrez {podiel} roviny");
        let podiel = over(m, "zatvorenie zvuku Späť", otvor_zvuk, |s| s.kluce(&[Kluc::Spat]));
        assert!(podiel < 0.6, "zatvorenie zvuku: výrez {podiel} roviny");
        over(m, "zatvorenie zvuku Vľavo", otvor_zvuk, |s| s.kluce(&[Kluc::Vlavo]));
        over(
            m,
            "výber zvuku OK",
            |s| {
                otvor_zvuk(s);
                s.kluce(&[Kluc::Dole]);
            },
            |s| s.kluce(&[Kluc::Ok]),
        );
        // titulky: 15 riadkov – panel siaha po vrch bezpečnej plochy
        over(
            m,
            "otvorenie titulkov",
            |s| {
                s_osd(s);
                s.kluce(&[Kluc::Vpravo; 4]);
            },
            |s| s.kluce(&[Kluc::Ok]),
        );
        over(m, "zatvorenie titulkov", otvor_titulky, |s| s.kluce(&[Kluc::Spat]));
        let podiel = over(
            m,
            "otvorenie kapitol",
            |s| {
                s_osd(s);
                s.kluce(&[Kluc::Vpravo; 2]);
            },
            |s| s.kluce(&[Kluc::Ok]),
        );
        assert!(podiel < 0.7, "otvorenie kapitol: výrez {podiel} roviny");
        over(m, "výber kapitoly OK", otvor_kapitoly, |s| s.kluce(&[Kluc::Ok]));
    }
}

#[test]
fn h87_pohyb_v_zozname() {
    for m in MIERKY {
        // dva riadky – malý výrez
        let podiel = over(m, "zvuk dole", otvor_zvuk, |s| s.kluce(&[Kluc::Dole]));
        assert!(podiel < 0.06, "zvuk dole: výrez {podiel} roviny");
        over(m, "zvuk hore", otvor_zvuk, |s| s.kluce(&[Kluc::Hore]));
        over(m, "kapitoly dole", otvor_kapitoly, |s| s.kluce(&[Kluc::Dole]));
        // titulky: vybrané sú 5. (riadok 5 s „Vypnuté“), pohyb bez posunu zoznamu a s posunom (dole po koniec, hore
        // po začiatok)
        let podiel = over(m, "titulky dole", otvor_titulky, |s| s.kluce(&[Kluc::Dole]));
        assert!(podiel < 0.06, "titulky dole: výrez {podiel} roviny");
        // zameraný riadok je dole vo viditeľnej časti – dole aj hore od posledného riadku sa zoznam posunie
        over(
            m,
            "titulky posun dole",
            |s| {
                otvor_titulky(s);
                s.kluce(&[Kluc::Dole; 8]);
            },
            |s| s.kluce(&[Kluc::Dole]),
        );
        over(
            m,
            "titulky posun hore",
            |s| {
                otvor_titulky(s);
                s.kluce(&[Kluc::Dole; 10]);
            },
            |s| s.kluce(&[Kluc::Hore]),
        );
        over(
            m,
            "titulky hore bez posunu",
            |s| {
                otvor_titulky(s);
                s.kluce(&[Kluc::Dole; 10]);
                s.kluce(&[Kluc::Hore; 13]);
            },
            |s| s.kluce(&[Kluc::Hore]),
        );
        // kapitola sa zmení počas otvoreného zoznamu (plný kruh ide s polohou) – len riadky
        let podiel = over(m, "kapitola počas zoznamu", otvor_kapitoly, |s| s.stav(1_250_000));
        assert!(podiel < 0.3, "kapitola počas zoznamu: výrez {podiel} roviny");
        over(m, "dĺžka a kapitola počas zoznamu", otvor_kapitoly, |s| {
            s.osd(UdalostOsd::Stav { poloha_ms: 1_250_000, dlzka_ms: 3_000_000, pauza: false })
        });
    }
}

/// Celý priebeh na jednej rovine s kreslením po pásoch (ako prehrávač): zmena každého kroku sa pridá k zvyšku,
/// v každom kole sa nakreslí jeden pás (`riadkov`), niekedy príde ďalší krok skôr, ako sa zvyšok dokreslí. Po
/// dokreslení je rovina bod po bode rovnaká ako celé kreslenie – aj s pozadím OSD kresleným po pásoch, skrytím OSD
/// uprostred kreslenia pozadia a znova zobrazením (pozadie len čiastočne odložené).
#[test]
fn h87_po_pasoch() {
    type Krok = fn(&mut Scena) -> Vec<Obdlznik>;
    // (popis, krok, koľko kôl po kroku – 0 = dokresliť celé a porovnať)
    let kroky: [(&str, Krok, usize); 14] = [
        ("titulky", |s| s.tit.udalost(UdalostTitulkov::Cas(2_000)).into_iter().collect(), 1),
        ("zobraz OSD", |s| s.kluce(&[Kluc::Dole]), 2),
        ("skry OSD uprostred pozadia", |s| s.kluce(&[Kluc::Spat]), 1),
        // H119: OK ukáže OSD so zameraním na osi – na pás tlačidiel (zvuk, titulky) ide ▼
        ("zobraz znova", |s| s.kluce(&[Kluc::Dole]), 0),
        ("sekunda", |s| s.stav(701_000), 1),
        ("na zvuk", |s| s.kluce(&[Kluc::Vpravo; 3]), 0),
        ("otvor zvuk", |s| s.kluce(&[Kluc::Ok]), 1),
        ("dole hneď", |s| s.kluce(&[Kluc::Dole]), 0),
        ("zatvor", |s| s.kluce(&[Kluc::Spat]), 2),
        ("na titulky", |s| s.kluce(&[Kluc::Vpravo]), 0),
        ("otvor titulky", |s| s.kluce(&[Kluc::Ok]), 3),
        ("posun dole", |s| s.kluce(&[Kluc::Dole; 10]), 0),
        ("vyber", |s| s.kluce(&[Kluc::Ok]), 1),
        ("sekunda po výbere", |s| s.stav(702_000), 0),
    ];
    for m in MIERKY {
        let mut s = Scena::nova();
        s.stav(700_000);
        let mut r = RovinaArgb::nova(m);
        // pás: nepárny počet riadkov (pásy nesadnú na hranice prvkov), pri 4K väčší
        let riadkov = (97.0 * m).round() as usize;
        let mut zvysok: Option<Vyrez> = None;
        let mut pasov = 0usize;
        for (co, krok, kol) in kroky {
            let nove = spolu(&krok(&mut s)).map(|o| r.vyrez(o));
            zvysok = spolu_px(zvysok, nove);
            let mut kolo = 0;
            while let Some(z) = zvysok {
                if kol > 0 && kolo == kol {
                    break;
                }
                zvysok = s.prekresli_cast(&mut r, z, riadkov);
                kolo += 1;
                pasov += 1;
            }
            if kol == 0 {
                let (zle, prvy) = rozdiel(&r, &s, m);
                assert_eq!(zle, 0, "{co} (mierka {m}): {zle} bodov iných, prvý {prvy:x?}");
            }
        }
        while let Some(z) = zvysok {
            zvysok = s.prekresli_cast(&mut r, z, riadkov);
        }
        let (zle, prvy) = rozdiel(&r, &s, m);
        assert_eq!(zle, 0, "koniec (mierka {m}): {zle} bodov iných, prvý {prvy:x?}");
        assert!(pasov > kroky.len(), "zmeny sa kreslili po pásoch ({pasov})");
    }
}

/// Jeden pás nakreslí najviac `riadkov` riadkov a zvyšok nadväzuje (bez medzery a prekrytia).
#[test]
fn h87_pas_a_zvysok() {
    let mut s = Scena::nova();
    s_osd(&mut s);
    let mut r = RovinaArgb::nova(1.0);
    let o = s.osd.oblast_pozadia().expect("pozadie OSD");
    let z = r.vyrez(o);
    let v = v();
    let pozadie = |k: &mut Kreslic| s.osd.kresli_pozadie(k, &v);
    let c = r.prekresli_cast(z, 100, Some((o, &pozadie)), |k| s.osd.kresli_popredie(k, &v));
    assert_eq!(c.nakreslene, Some((z.0, z.1, z.2, 100)));
    assert_eq!(c.zvysok, Some((z.0, z.1 + 100, z.2, z.3 - 100)));
    let c = r.prekresli_cast((0, 0, 0, 5), 100, None, |_| {});
    assert_eq!((c.nakreslene, c.zvysok), (None, None), "prázdny výrez");
}

/// Ručná skúška (x86): `cargo test -p orchidea-tv --test s3_zoznam_vyrez -- --ignored --nocapture` – najkratší čas
/// z `H87_OPAKOVANI` (20) pokusov: otvorenie a zatvorenie zoznamu zvuku doteraz (celá rovina, H84) a po H87 (len
/// oblasť panelov), pohyb v zozname doteraz (celý stĺpec zoznamu) a po H87 (dva riadky), najdlhší pás otvorenia
/// pri páse `H87_PAS` riadkov (64 ako `RIADKOV_PASU` v prehrávači) a prvé zobrazenie OSD (nové pozadie) naraz,
/// najdlhší pás a pásy spolu.
#[test]
#[ignore]
fn h87_meranie_x86() {
    let opakovani: usize = std::env::var("H87_OPAKOVANI").ok().and_then(|v| v.parse().ok()).unwrap_or(20);
    // výška pásu (riadky) – ako `RIADKOV_PASU` v prehrávači
    let pas_riadkov: usize = std::env::var("H87_PAS").ok().and_then(|v| v.parse().ok()).unwrap_or(64);
    let mut s = Scena::nova();
    s_osd(&mut s);
    s.kluce(&[Kluc::Vpravo; 3]);
    let mut r = RovinaArgb::nova(1.0);
    let (w, h) = r.rozmer();
    s.prekresli(&mut r, (0, 0, w, h));
    let najmenej = |f: &mut dyn FnMut() -> f64| (0..opakovani).map(|_| f()).fold(f64::MAX, f64::min);
    let cas = |f: &mut dyn FnMut()| {
        let t = std::time::Instant::now();
        f();
        t.elapsed().as_secs_f64() * 1000.0
    };
    let cela = (0, 0, w, h);
    // otvorenie + zatvorenie: doteraz celá rovina dvakrát
    let pred = najmenej(&mut || {
        cas(&mut || {
            for k in [Kluc::Ok, Kluc::Spat] {
                s.kluce(&[k]);
                s.prekresli(&mut r, cela);
            }
        })
    });
    let po = najmenej(&mut || {
        cas(&mut || {
            for k in [Kluc::Ok, Kluc::Spat] {
                let z = r.vyrez(spolu(&s.kluce(&[k])).expect("oblasť"));
                s.prekresli(&mut r, z);
            }
        })
    });
    // najdlhší pás pri otvorení (pás 120 riadkov) a počet pásov
    let mut pasov = 0;
    let pas = najmenej(&mut || {
        let mut z = Some(r.vyrez(spolu(&s.kluce(&[Kluc::Ok])).expect("oblasť")));
        let mut najviac: f64 = 0.0;
        pasov = 0;
        while let Some(v) = z {
            najviac = najviac.max(cas(&mut || z = s.prekresli_cast(&mut r, v, pas_riadkov)));
            pasov += 1;
        }
        let z = r.vyrez(spolu(&s.kluce(&[Kluc::Spat])).expect("oblasť"));
        s.prekresli(&mut r, z);
        najviac
    });
    // pohyb v zozname: doteraz celý stĺpec zoznamu (oblasť pravého stĺpca cez celú výšku)
    s.kluce(&[Kluc::Ok]);
    s.prekresli(&mut r, cela);
    let sz = StupnicaTv::REFERENCNA.rozmer(720.0).min(1920.0 - 2.0 * TV_OKRAJ_BEZ_OREZANIA_X);
    let stlpec = r.vyrez(Obdlznik::novy(
        1920.0 - TV_OKRAJ_BEZ_OREZANIA_X - sz - 8.0,
        TV_OKRAJ_BEZ_OREZANIA_Y - 8.0,
        sz + 16.0,
        1080.0 - 2.0 * TV_OKRAJ_BEZ_OREZANIA_Y + 16.0,
    ));
    let mut i = 0;
    let pohyb_pred = najmenej(&mut || {
        i += 1;
        let k = if i % 2 == 1 { Kluc::Dole } else { Kluc::Hore };
        cas(&mut || {
            s.kluce(&[k]);
            s.prekresli(&mut r, stlpec);
        })
    });
    let pohyb_po = najmenej(&mut || {
        i += 1;
        let k = if i % 2 == 1 { Kluc::Dole } else { Kluc::Hore };
        cas(&mut || {
            let z = r.vyrez(spolu(&s.kluce(&[k])).expect("oblasť"));
            s.prekresli(&mut r, z);
        })
    });
    // prvé zobrazenie OSD (nové pozadie – clona a panel): naraz a najdlhší pás 120 riadkov (pozadie po pásoch)
    let prve = |po_pasoch: bool| {
        let mut s = Scena::nova();
        s.stav(700_000);
        let mut r = RovinaArgb::nova(1.0);
        let z = r.vyrez(spolu(&s.kluce(&[Kluc::Dole])).expect("oblasť"));
        let mut zvysok = Some(z);
        let (mut najviac, mut spolu): (f64, f64) = (0.0, 0.0);
        while let Some(v) = zvysok {
            let t = cas(&mut || {
                zvysok = s.prekresli_cast(&mut r, v, if po_pasoch { pas_riadkov } else { usize::MAX })
            });
            najviac = najviac.max(t);
            spolu += t;
        }
        (najviac, spolu)
    };
    let prve_naraz = najmenej(&mut || prve(false).0);
    let prve_pas = najmenej(&mut || prve(true).0);
    let prve_pasy_spolu = najmenej(&mut || prve(true).1);
    println!(
        "H87_MERANIE otvor_zatvor_pred_ms={pred:.2} otvor_zatvor_po_ms={po:.2} pas_najviac_ms={pas:.2} \
         pasov={pasov} pohyb_pred_ms={pohyb_pred:.3} pohyb_po_ms={pohyb_po:.3} \
         prve_zobrazenie_ms={prve_naraz:.2} prve_zobrazenie_pas_najviac_ms={prve_pas:.2} \
         prve_zobrazenie_pasy_spolu_ms={prve_pasy_spolu:.2} pas_riadkov={pas_riadkov}"
    );
}

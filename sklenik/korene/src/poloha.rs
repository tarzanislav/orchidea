//! **H337 (20. 12. 2026) – miesto domácnosti pre počasie Domova zo zberača** (vlastník 20. 12. 09:25: na každej
//! krabičke preklikávať v Domove kraj → obec je zbytočné – počasie sa má nastaviť samo z miesta domácnosti, ktoré
//! zberač už pozná; aj na krabičkách, kde je dnes „Bez počasia“ – tam len raz).
//!
//! Súbor `_poloha.txt` v koreni priečinka meraní (súbor zberača `_…` – synchronizuje sa medzi PC a serverom
//! zberača; server z neho sťahuje počasie pre okno zberača, R276) ide krabičkám **samostatnou cestou** vzorom H206:
//! vlastná žiadosť, odtlačok a priečinok v `/run`. Balík `_domov` ([`crate::domov`]) ostáva bajt po bajte ako pred
//! H337.
//!
//! ```text
//! PC aj server zberača   MERANIA\_poloha.txt       (zapisuje vlastník; platí posledný úplný riadok)
//!      │ TV krabička (proces 1): ziadost=poloha, odtlacok_polohy=<čo má>
//!      ▼ rovnaký odtlačok → prázdna odpoveď, inak celý zápis (aj „nič“ – súbor nie je alebo je chybný)
//! krabička: /run/sklenik/domov/poloha → Domov → karta DOMOV/pocasie-1|2 a značka DOMOV/pocasie-domacnost-1|2
//! ```
//!
//! - **Rozbor** ([`z_textu`]) – jedno pravidlo pre zberač aj krabičku: posledný úplný riadok
//!   `obec=… sirka=… dlzka=…` (meno obce môže mať medzery – končí pred ` sirka=`), riadky `#` sú poznámky, BOM na
//!   začiatku nevadí; obec najviac [`NAJDLHSIA_OBEC`] znakov bez riadiacich znakov, súradnice na Zemi, zaokrúhlené
//!   na 0,1° (~10 km – [`crate::pocasie::zaokruhli`]). Zo súboru sa číta najviac posledných [`NAJVIAC_CITANIE`]
//!   bajtov ([`zo_priecinka`]) – súbor môže rásť pripisovaním riadkov.
//! - **Zápis** ([`MiestoDomacnosti::do_bajtov`]): značka `OPL1`, bajt 0 („nič“) alebo 1 a `šírka\ndĺžka\nobec`
//!   (čísla s bodkou a jedným desatinným miestom, obec v UTF-8) – kanonický; odtlačok BLAKE3
//!   ([`crate::domov::odtlacok`]).
//! - **Spätná kompatibilita:** starý zberač žiadosť nepozná (odpoveď bez značky) → krabička sa znova opýta o 10 min,
//!   počasie Domova ostáva ako doteraz (voľba v okne). Stará krabička sa nepýta.
//! - **Súkromie:** obec ani súradnice nikdy do denníka, zberaču (okrem tejto odpovede kľúčom domácnosti) ani do
//!   `Debug` – len „miesto domácnosti áno/nič“ ([`MiestoDomacnosti::popis`]) a odtlačok 8 znakov.

use std::path::Path;

/// Súbor s miestom domácnosti v koreni priečinka meraní (zapisuje vlastník; synchronizuje sa).
pub const SUBOR: &str = "_poloha.txt";
/// Najdlhšie meno obce (znakov).
pub const NAJDLHSIA_OBEC: usize = 100;
/// Zo súboru sa číta najviac posledných 64 KiB (súbor môže rásť – platí posledný riadok).
pub const NAJVIAC_CITANIE: u64 = 64 << 10;
/// Krabička → zberač: aké miesto domácnosti mám (pole [`POLE_ODTLACKU`]); odpoveď bajtmi – prázdna = bez zmeny.
pub const ZIADOST: &str = "poloha";
/// Pole žiadosti s odtlačkom miesta, ktoré krabička má.
pub const POLE_ODTLACKU: &str = "odtlacok_polohy";
/// Najväčší zápis: značka, bajt, dve čísla (najviac „-180.0“), dva oddeľovače a obec (najviac 4 bajty na znak).
pub const NAJVIAC_ZAPIS: usize = 4 + 1 + 2 * 6 + 2 + NAJDLHSIA_OBEC * 4;

const ZNACKA: &[u8; 4] = b"OPL1";

/// Obec domácnosti a súradnice zaokrúhlené na 0,1°. `Debug` obsah skryje.
#[derive(Clone, PartialEq)]
pub struct Poloha {
    pub obec: String,
    pub sirka: f64,
    pub dlzka: f64,
}

impl std::fmt::Debug for Poloha {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Poloha(skryté)")
    }
}

impl Poloha {
    /// Nová poloha – súradnice sa zaokrúhlia na 0,1°. Prázdna alebo priveľká obec, riadiaci znak v nej alebo
    /// súradnice mimo Zeme (aj NaN) → `None`.
    pub fn nova(obec: &str, sirka: f64, dlzka: f64) -> Option<Poloha> {
        let obec = obec.trim();
        (!obec.is_empty()
            && obec.chars().count() <= NAJDLHSIA_OBEC
            && !obec.chars().any(char::is_control)
            && (-90.0..=90.0).contains(&sirka)
            && (-180.0..=180.0).contains(&dlzka))
        .then(|| Poloha {
            obec: obec.to_string(),
            sirka: crate::pocasie::zaokruhli(sirka),
            dlzka: crate::pocasie::zaokruhli(dlzka),
        })
    }
}

/// **Rozbor `_poloha.txt`:** posledný úplný riadok `obec=… sirka=… dlzka=…` (meno obce môže mať medzery – končí
/// pred ` sirka=`); riadky `#` sú poznámky, neplatné riadky sa preskočia.
pub fn z_textu(text: &str) -> Option<Poloha> {
    text.lines()
        .rev()
        .map(|r| r.trim_start_matches('\u{feff}'))
        .filter(|r| !r.trim_start().starts_with('#'))
        .find_map(|r| {
            let obec = r.trim().strip_prefix("obec=")?;
            let (obec, zvysok) = obec.split_once(" sirka=")?;
            let (sirka, dlzka) = zvysok.split_once(" dlzka=")?;
            Poloha::nova(obec, sirka.trim().parse().ok()?, dlzka.trim().parse().ok()?)
        })
}

/// Miesto domácnosti zo zberača: `None` = „nič“ (súbor nie je alebo nemá platný riadok). `Debug` bez obsahu.
#[derive(Clone, PartialEq, Default)]
pub struct MiestoDomacnosti {
    pub poloha: Option<Poloha>,
}

impl std::fmt::Debug for MiestoDomacnosti {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "MiestoDomacnosti({})", self.popis())
    }
}

impl MiestoDomacnosti {
    /// Kanonický zápis: značka, 0 („nič“) alebo 1 a `šírka\ndĺžka\nobec`.
    pub fn do_bajtov(&self) -> Vec<u8> {
        let mut v = ZNACKA.to_vec();
        match &self.poloha {
            None => v.push(0),
            Some(p) => {
                v.push(1);
                v.extend_from_slice(format!("{:.1}\n{:.1}\n{}", p.sirka, p.dlzka, p.obec).as_bytes());
            }
        }
        v
    }

    /// Zápis → miesto s overením (značka, limit, UTF-8, obec a súradnice ako [`Poloha::nova`]). Chyba je pevný text
    /// bez obsahu.
    pub fn z_bajtov(d: &[u8]) -> Result<MiestoDomacnosti, &'static str> {
        if d.len() > NAJVIAC_ZAPIS {
            return Err("miesto domácnosti je priveľké");
        }
        let z = d.strip_prefix(ZNACKA.as_slice()).ok_or("miesto domácnosti bez značky")?;
        match z.split_first() {
            Some((&0, [])) => Ok(MiestoDomacnosti { poloha: None }),
            Some((&1, t)) => {
                let t = std::str::from_utf8(t).map_err(|_| "miesto domácnosti nie je UTF-8")?;
                let mut c = t.splitn(3, '\n');
                let cislo = |x: Option<&str>| x.and_then(|x| x.parse::<f64>().ok());
                let (sirka, dlzka, obec) = (cislo(c.next()), cislo(c.next()), c.next());
                let (Some(sirka), Some(dlzka), Some(obec)) = (sirka, dlzka, obec) else {
                    return Err("miesto domácnosti je neúplné");
                };
                Poloha::nova(obec, sirka, dlzka)
                    .map(|p| MiestoDomacnosti { poloha: Some(p) })
                    .ok_or("miesto domácnosti je neplatné")
            }
            _ => Err("miesto domácnosti je neúplné"),
        }
    }

    /// Odtlačok BLAKE3 zápisu (64 šestnástkových znakov).
    pub fn odtlacok(&self) -> String {
        crate::domov::odtlacok(&self.do_bajtov())
    }

    /// Riadok bez obsahu: „miesto domácnosti áno“, „bez miesta domácnosti“.
    pub fn popis(&self) -> &'static str {
        if self.poloha.is_some() { "miesto domácnosti áno" } else { "bez miesta domácnosti" }
    }
}

/// **Zberač (PC aj server):** miesto domácnosti z `koren/_poloha.txt` – najviac posledných [`NAJVIAC_CITANIE`]
/// bajtov (prvý, neúplný riadok výrezu sa vynechá). Súbor nie je, nie je v UTF-8 alebo nemá platný riadok → „nič“.
pub fn zo_priecinka(koren: &Path) -> MiestoDomacnosti {
    use std::io::{Read, Seek, SeekFrom};
    let citaj = || -> std::io::Result<Vec<u8>> {
        let mut f = std::fs::File::open(koren.join(SUBOR))?;
        let od = f.metadata()?.len().saturating_sub(NAJVIAC_CITANIE);
        f.seek(SeekFrom::Start(od))?;
        let mut d = Vec::new();
        f.take(NAJVIAC_CITANIE).read_to_end(&mut d)?;
        if od > 0 {
            let zaciatok = d.iter().position(|&b| b == b'\n').map_or(d.len(), |i| i + 1);
            d.drain(..zaciatok);
        }
        Ok(d)
    };
    let poloha = citaj().ok().and_then(|d| String::from_utf8(d).ok()).and_then(|t| z_textu(&t));
    MiestoDomacnosti { poloha }
}

/// Odpoveď zberača rozobratá krabičkou.
#[derive(Debug, Clone, PartialEq)]
pub enum Odpoved {
    BezZmeny,
    /// nové miesto (overené) a jeho zápis
    Nove(MiestoDomacnosti, Vec<u8>),
}

/// Rozbor odpovede na [`ZIADOST`] (bajty za značkou `+`): prázdna = bez zmeny.
pub fn rozober_odpoved(d: &[u8]) -> Result<Odpoved, &'static str> {
    if d.is_empty() {
        return Ok(Odpoved::BezZmeny);
    }
    Ok(Odpoved::Nove(MiestoDomacnosti::z_bajtov(d)?, d.to_vec()))
}

/// **Zberač:** odpoveď krabičke, ktorá má miesto s odtlačkom `ma` – prázdna pri rovnakom odtlačku, inak zápis
/// `miesto` (aj „nič“); druhá hodnota = odtlačok poslaného zápisu (do okna len skrátený).
pub fn odpoved_krabicke(miesto: &MiestoDomacnosti, ma: &str) -> (Vec<u8>, Option<String>) {
    let zapis = miesto.do_bajtov();
    let o = crate::domov::odtlacok(&zapis);
    if o == ma.trim() { (Vec::new(), None) } else { (zapis, Some(o)) }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::fs;

    fn docasny(meno: &str) -> std::path::PathBuf {
        let zaklad =
            if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() };
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = zaklad.join(format!("orchidea-poloha-{meno}-{n}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Rozbor `_poloha.txt`: posledný úplný riadok, poznámky, BOM, medzery v mene, zaokrúhlenie a limity.
    #[test]
    fn h337_rozbor_a_limity() {
        let t = "# miesto\nobec=Iná sirka=48.1 dlzka=17.1\nobec=Nové Mesto nad Váhom sirka=48.76 dlzka=17.83\nzlé\n";
        let p = z_textu(t).unwrap();
        assert_eq!((p.obec.as_str(), p.sirka, p.dlzka), ("Nové Mesto nad Váhom", 48.8, 17.8));
        // BOM (Poznámkový blok) a CRLF; poznámka za platným riadkom nevadí
        let p =
            z_textu("\u{feff}obec=Trnava sirka=48.37 dlzka=17.58\r\n# obec=Iná sirka=1 dlzka=1\r\n").unwrap();
        assert_eq!((p.obec.as_str(), p.sirka, p.dlzka), ("Trnava", 48.4, 17.6));
        // neúplný posledný riadok → platí predošlý úplný
        let p = z_textu("obec=Trnava sirka=48.4 dlzka=17.6\nobec=Iná sirka=48.1").unwrap();
        assert_eq!(p.obec, "Trnava");
        for zly in [
            "",
            "# obec=Trnava sirka=48.4 dlzka=17.6",
            "obec= sirka=1 dlzka=2",
            "obec=X sirka=91 dlzka=2",
            "obec=X sirka=1 dlzka=-180.5",
            "obec=X sirka=NaN dlzka=2",
            "obec=X sirka=a dlzka=2",
            "obec=X\u{7}Y sirka=1 dlzka=2",
            "obec=X sirka=1",
        ] {
            assert_eq!(z_textu(zly), None, "{zly:?}");
        }
        assert!(z_textu(&format!("obec={} sirka=1 dlzka=2", "ô".repeat(100))).is_some());
        assert!(z_textu(&format!("obec={} sirka=1 dlzka=2", "ô".repeat(101))).is_none());
        // súkromie: Debug bez obce a súradníc
        assert_eq!(format!("{p:?}"), "Poloha(skryté)");
        let m = MiestoDomacnosti { poloha: Some(p) };
        assert_eq!(format!("{m:?}"), "MiestoDomacnosti(miesto domácnosti áno)");
        assert!(!format!("{:?}", rozober_odpoved(&m.do_bajtov())).contains("Trnava"));
    }

    /// Zápis tam a späť, odtlačok, „nič“, poškodené zápisy a odpoveď krabičke pri rovnakom a inom odtlačku.
    #[test]
    fn h337_zapis_odtlacok_a_odpoved() {
        let nic = MiestoDomacnosti::default();
        assert_eq!(nic.do_bajtov(), b"OPL1\0");
        let m = MiestoDomacnosti { poloha: Poloha::nova("Trnava", 48.37, 17.58) };
        assert_eq!(m.do_bajtov(), b"OPL1\x0148.4\n17.6\nTrnava");
        assert_eq!(MiestoDomacnosti::z_bajtov(&m.do_bajtov()).unwrap(), m);
        assert_eq!(MiestoDomacnosti::z_bajtov(&nic.do_bajtov()).unwrap(), nic);
        let juh = MiestoDomacnosti { poloha: Poloha::nova("Á".repeat(100).as_str(), -89.96, -179.96) };
        assert!(juh.do_bajtov().len() <= NAJVIAC_ZAPIS);
        assert_eq!(MiestoDomacnosti::z_bajtov(&juh.do_bajtov()).unwrap(), juh);
        assert_ne!(m.odtlacok(), nic.odtlacok());
        assert_eq!(m.odtlacok().len(), 64);
        assert_eq!((m.popis(), nic.popis()), ("miesto domácnosti áno", "bez miesta domácnosti"));
        for zle in [
            &b"XXXX\x01"[..],
            b"OPL1",
            b"OPL1\x00a",
            b"OPL1\x02",
            b"OPL1\x0148.4\n17.6",
            b"OPL1\x0191\n17.6\nX",
            b"OPL1\x0148.4\n17.6\n",
            b"OPL1\x0148.4\n17.6\nX\nY",
            b"OPL1\x0148.4\n17.6\n\xff\xfe",
        ] {
            assert!(MiestoDomacnosti::z_bajtov(zle).is_err(), "{zle:?}");
        }
        let mut velke = b"OPL1\x011\n1\n".to_vec();
        velke.resize(NAJVIAC_ZAPIS + 1, b'a');
        assert_eq!(MiestoDomacnosti::z_bajtov(&velke), Err("miesto domácnosti je priveľké"));
        assert_eq!(rozober_odpoved(&[]), Ok(Odpoved::BezZmeny));
        assert_eq!(rozober_odpoved(&m.do_bajtov()), Ok(Odpoved::Nove(m.clone(), m.do_bajtov())));
        // odpoveď krabičke: bez miesta celý zápis, s rovnakým odtlačkom nič, s iným (aj „nič“) celý
        let (d, o) = odpoved_krabicke(&m, "");
        assert_eq!((d, o.as_deref()), (m.do_bajtov(), Some(m.odtlacok().as_str())));
        assert_eq!(odpoved_krabicke(&m, &m.odtlacok()), (Vec::new(), None));
        assert_eq!(odpoved_krabicke(&nic, &m.odtlacok()).0, nic.do_bajtov());
    }

    /// Súbor v priečinku: chýba → „nič“; posledný riadok; nie UTF-8 → „nič“; veľký súbor – číta sa len koniec.
    #[test]
    fn h337_zo_priecinka() {
        let k = docasny("pc");
        assert_eq!(zo_priecinka(&k), MiestoDomacnosti::default());
        fs::write(k.join(SUBOR), "obec=Iná sirka=48.1 dlzka=17.1\nobec=Trnava sirka=48.37 dlzka=17.58\n")
            .unwrap();
        assert_eq!(zo_priecinka(&k).poloha.unwrap().obec, "Trnava");
        fs::write(
            k.join(SUBOR),
            b"obec=Trnava sirka=48.4 dlzka=17.6\nobec=Pie\xa9\xe5any sirka=48.6 dlzka=17.8\n",
        )
        .unwrap();
        assert_eq!(zo_priecinka(&k), MiestoDomacnosti::default(), "nie UTF-8 – ako read_to_string");
        // súbor nad 64 KiB: platí posledný riadok, prvý neúplný riadok výrezu (aj rozseknutý znak) sa vynechá
        let mut velky = "obec=Žilina sirka=49.2 dlzka=18.7\n".repeat(3000);
        velky.push_str("obec=Trnava sirka=48.4 dlzka=17.6\n");
        assert!(velky.len() as u64 > NAJVIAC_CITANIE);
        fs::write(k.join(SUBOR), &velky).unwrap();
        assert_eq!(zo_priecinka(&k).poloha.unwrap().obec, "Trnava");
        let _ = fs::remove_dir_all(&k);
    }
}

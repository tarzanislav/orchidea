//! **H206 (11. 12. 2026) – pravidlá tematických zoznamov S3 zo zdieľaného priečinka meraní** – súbor vlastníka
//! `MERANIA\_domov\TEMATICKE-ZOZNAMY.TXT` (meno zoznamu → nadpis → obdobie, rozbor `orchidea_tv::s3::tematicke`)
//! ide z PC na krabičky **samostatnou cestou** – vlastný odtlačok, žiadosti a sloty (vzor H162 a H17, rozhodnutie A
//! po kontrole H210 D1). Balík `_domov` ([`crate::domov`]) ostáva bajt po bajte ako pred H206.
//!
//! ```text
//! PC  MERANIA\_domov\TEMATICKE-ZOZNAMY.TXT                     (zdroj pravdy – vlastník; ≤ 16 KiB, UTF-8)
//!      │ zberač na PC: tematicke-odtlacok, pri inom odtlačku tematicke-nastav (len server prijme)
//!      ▼
//! server zberača: posledné pravidlá v slotoch `tematicke-1|2` v `.domov-od-pc/` (mimo zrkadleného stromu)
//!      │ krabička (proces 1): ziadost=tematicke, odtlacok_tematickych=<čo má>
//!      ▼ rovnaký odtlačok → prázdna odpoveď, inak celý zápis
//! krabička: /run/sklenik/tematicke → Domov → karta DOMOV/tematicke-1|2 → relácia S3
//! ```
//!
//! - **Spätná kompatibilita:** starý server ani starý zberač na PC žiadosti nepoznajú („chyba neznáma žiadosť“) – PC
//!   to ohlási raz a ďalší pokus urobí až o hodinu (H167 K1: žiadne opakované nahrávanie ani riadok každú minútu).
//!   Stará krabička sa na pravidlá nepýta a sloty `tematicke-*` na karte ju nezaujímajú (číta len `zberac-1|2`).
//!   Nová krabička so starým zberačom dostane chybu bez značky → ďalšia otázka o 10 min, zabudované pravidlá.
//! - **Zápis** ([`Pravidla::do_bajtov`]): značka `OTZ1`, bajt 0 (súbor nie je) alebo 1 a text UTF-8. Aj „súbor nie
//!   je“ je zápis – krabičky sa potom vrátia k zabudovaným pravidlám.
//! - **Súkromie:** mená zoznamov vlastníka nikdy do denníka – `Debug` a [`Pravidla::popis`] len veľkosť.

use std::path::Path;

/// Súbor pravidiel v koreni `_domov` (meno bez ohľadu na veľkosť písmen – Windows).
pub const SUBOR: &str = "TEMATICKE-ZOZNAMY.TXT";
/// Najväčší súbor pravidiel.
pub const NAJVIAC: usize = 16 << 10;
/// Krabička → zberač: aké pravidlá mám (pole [`POLE_ODTLACKU`]); odpoveď bajtmi – prázdna = bez zmeny.
pub const ZIADOST: &str = "tematicke";
/// Pole žiadosti s odtlačkom pravidiel, ktoré krabička má.
pub const POLE_ODTLACKU: &str = "odtlacok_tematickych";
/// PC → server: odtlačok pravidiel na serveri (odpoveď `ok odtlacok=<hex>`, prázdny = server nemá nič).
pub const ZIADOST_ODTLACOK: &str = "tematicke-odtlacok";
/// PC → server: nové pravidlá v obsahu správy (odpoveď `ok odtlacok=<hex>`).
pub const ZIADOST_NASTAV: &str = "tematicke-nastav";
/// Sloty servera (v priečinku balíka `_domov` mimo zrkadleného stromu) aj pamäte na karte krabičky
/// (`DOMOV/tematicke-1|2` – vedľa `zberac-1|2`, ktoré ostávajú nezmenené).
pub const SLOT: &str = "tematicke";

const ZNACKA: &[u8; 4] = b"OTZ1";

/// Pravidlá zo zberača: text súboru (`None` = súbor v `_domov` nie je). `Debug` bez obsahu.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Pravidla {
    pub text: Option<String>,
}

impl std::fmt::Debug for Pravidla {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pravidla({})", self.popis())
    }
}

impl Pravidla {
    /// Kanonický zápis: značka, 0 (súbor nie je) alebo 1 a text.
    pub fn do_bajtov(&self) -> Vec<u8> {
        let mut v = ZNACKA.to_vec();
        match &self.text {
            None => v.push(0),
            Some(t) => {
                v.push(1);
                v.extend_from_slice(t.as_bytes());
            }
        }
        v
    }

    /// Zápis → pravidlá s overením (značka, limit, UTF-8). Chyba je pevný text bez obsahu.
    pub fn z_bajtov(d: &[u8]) -> Result<Pravidla, &'static str> {
        let z = d.strip_prefix(ZNACKA.as_slice()).ok_or("pravidlá bez značky")?;
        match z.split_first() {
            Some((&0, [])) => Ok(Pravidla { text: None }),
            Some((&1, t)) => Ok(Pravidla { text: Some(over_text(t)?) }),
            _ => Err("pravidlá sú neúplné"),
        }
    }

    /// Odtlačok BLAKE3 zápisu (64 šestnástkových znakov).
    pub fn odtlacok(&self) -> String {
        crate::domov::odtlacok(&self.do_bajtov())
    }

    /// Riadok bez obsahu: „súbor 812 B“, „súbor nie je (zabudované pravidlá)“.
    pub fn popis(&self) -> String {
        match &self.text {
            Some(t) => format!("súbor {} B", t.len()),
            None => "súbor nie je (zabudované pravidlá)".into(),
        }
    }
}

fn over_text(d: &[u8]) -> Result<String, &'static str> {
    if d.len() > NAJVIAC {
        return Err("súbor je väčší ako 16 KiB");
    }
    String::from_utf8(d.to_vec()).map_err(|_| "súbor nie je v kódovaní UTF-8 (uložte ho ako UTF-8)")
}

/// Pravidlá z priečinka a dôvod odmietnutia súboru (bez obsahu; odmietnutý súbor = „súbor nie je“).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZPriecinka {
    pub pravidla: Pravidla,
    pub odmietnute: Option<&'static str>,
}

/// **PC:** pravidlá z `koren/_domov/TEMATICKE-ZOZNAMY.TXT` (meno bez ohľadu na veľkosť písmen; skryté súbory nie).
/// Súbor nad 16 KiB alebo nie v UTF-8 sa vynechá a dôvod ide do [`ZPriecinka::odmietnute`].
pub fn zo_priecinka(koren: &Path) -> ZPriecinka {
    let Some(c) = crate::domov::priecinok_domova(koren).and_then(|d| crate::domov::najdi_subor(&d, SUBOR))
    else {
        return ZPriecinka::default();
    };
    match crate::domov::citaj_subor_najviac(&c, NAJVIAC)
        .map_err(|_| "súbor sa nedá prečítať")
        .and_then(|b| over_text(&b))
    {
        Ok(t) => ZPriecinka { pravidla: Pravidla { text: Some(t) }, odmietnute: None },
        Err(e) => ZPriecinka { pravidla: Pravidla::default(), odmietnute: Some(e) },
    }
}

/// **PC:** podpis súboru pravidiel (cesta, veľkosť, čas zmeny v ns) – rovnaký = rovnaké pravidlá bez čítania.
pub fn podpis(koren: &Path) -> Option<(String, u64, u128)> {
    let c = crate::domov::priecinok_domova(koren).and_then(|d| crate::domov::najdi_subor(&d, SUBOR))?;
    let md = std::fs::metadata(&c).ok()?;
    let cas = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |t| t.as_nanos());
    Some((c.to_string_lossy().to_string(), md.len(), cas))
}

/// Odpoveď zberača rozobratá krabičkou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Odpoved {
    BezZmeny,
    /// nové pravidlá (overené) a ich zápis
    Nove(Pravidla, Vec<u8>),
}

/// Rozbor odpovede na [`ZIADOST`] (bajty za značkou `+`): prázdna = bez zmeny.
pub fn rozober_odpoved(d: &[u8]) -> Result<Odpoved, &'static str> {
    if d.is_empty() {
        return Ok(Odpoved::BezZmeny);
    }
    Ok(Odpoved::Nove(Pravidla::z_bajtov(d)?, d.to_vec()))
}

/// Posledné platné pravidlá zo slotov [`SLOT`] v priečinku `d` (server: priečinok balíka `_domov`, krabička: priečinok
/// nastavení Domova) a ich zápis; nič alebo poškodené → `None`.
pub fn citaj_slot(d: &Path) -> Option<(Pravidla, Vec<u8>)> {
    let z = crate::domov::citaj_slot_zapisu(d, SLOT)?;
    Pravidla::z_bajtov(&z).ok().map(|p| (p, z))
}

/// Uloží pravidlá do staršieho slotu [`SLOT`] v priečinku `d` (`fsync` – výpadok nechá predošlé celé).
pub fn uloz_slot(d: &Path, p: &Pravidla) -> std::io::Result<()> {
    crate::domov::uloz_slot_zapisu(d, SLOT, &p.do_bajtov())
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
        let d = zaklad.join(format!("orchidea-tematicke-{meno}-{n}"));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn zapis_rozbor_odtlacok_a_popis_bez_obsahu() {
        let nic = Pravidla::default();
        assert_eq!(nic.do_bajtov(), b"OTZ1\0");
        let p = Pravidla { text: Some("VIANOCE | Vianoce | advent–8.1.\r\n".into()) };
        let z = p.do_bajtov();
        assert_eq!(Pravidla::z_bajtov(&z).unwrap(), p);
        assert_eq!(Pravidla::z_bajtov(&nic.do_bajtov()).unwrap(), nic);
        assert_ne!(p.odtlacok(), nic.odtlacok());
        assert_eq!(p.odtlacok().len(), 64);
        assert_eq!(p.popis(), "súbor 35 B");
        assert!(!format!("{p:?}").contains("VIANOCE"));
        // značka, neúplné, „nič“ s obsahom, nie UTF-8, priveľké
        for zle in [&b"XXXX\x01a"[..], b"OTZ1", b"OTZ1\x00a", b"OTZ1\x02", b"OTZ1\x01\xff\xfe"] {
            assert!(Pravidla::z_bajtov(zle).is_err(), "{zle:?}");
        }
        let mut velke = b"OTZ1\x01".to_vec();
        velke.resize(5 + NAJVIAC + 1, b'a');
        assert_eq!(Pravidla::z_bajtov(&velke), Err("súbor je väčší ako 16 KiB"));
        assert_eq!(rozober_odpoved(&[]), Ok(Odpoved::BezZmeny));
        assert_eq!(rozober_odpoved(&z), Ok(Odpoved::Nove(p, z.clone())));
    }

    /// Súbor v koreni `_domov` (meno bez ohľadu na veľkosť písmen), podpis sa mení so súborom; odmietnutý súbor =
    /// „súbor nie je“ s dôvodom; sloty `tematicke-1|2` vedľa `zberac-1|2` balík `_domov` nemenia.
    #[test]
    fn z_priecinka_odmietnutie_a_sloty() {
        let k = docasny("pc");
        assert_eq!(zo_priecinka(&k), ZPriecinka::default());
        assert_eq!(podpis(&k), None);
        let d = k.join("_domov");
        fs::create_dir_all(d.join("S3")).unwrap();
        fs::write(d.join("S3").join("APLIKACIA.TXT"), "meno=Kino\r\n").unwrap();
        let balik = crate::domov::zo_priecinka(&k).balik;
        fs::write(d.join("Tematicke-Zoznamy.txt"), "ZIMA | Zima | 1.12.–jar-1\r\n").unwrap();
        let z = zo_priecinka(&k);
        assert_eq!(z.pravidla.text.as_deref(), Some("ZIMA | Zima | 1.12.–jar-1\r\n"));
        assert_eq!(z.odmietnute, None);
        let p1 = podpis(&k).unwrap();
        // balík `_domov` sa súborom pravidiel nezmení (bajt po bajte)
        assert_eq!(crate::domov::zo_priecinka(&k).balik.do_bajtov(), balik.do_bajtov());
        fs::write(d.join("Tematicke-Zoznamy.txt"), [0xffu8, 0xfe, b'Z', 0]).unwrap();
        let z = zo_priecinka(&k);
        assert_eq!(z.pravidla, Pravidla::default());
        assert_eq!(z.odmietnute, Some("súbor nie je v kódovaní UTF-8 (uložte ho ako UTF-8)"));
        assert_ne!(podpis(&k).unwrap(), p1);
        // sloty
        let s = k.join("sloty");
        assert_eq!(citaj_slot(&s), None);
        let p = Pravidla { text: Some("A | B | 1.1.–2.1.".into()) };
        uloz_slot(&s, &p).unwrap();
        uloz_slot(&s, &Pravidla::default()).unwrap();
        assert_eq!(citaj_slot(&s).unwrap().0, Pravidla::default(), "novší slot");
        uloz_slot(&s, &p).unwrap();
        assert_eq!(citaj_slot(&s).unwrap(), (p.clone(), p.do_bajtov()));
        assert_eq!(crate::domov::citaj_pamat(&s), None, "zberac-1|2 nevznikli");
        let _ = fs::remove_dir_all(&k);
    }
}

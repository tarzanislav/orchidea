//! **H476b – výbery z Večernice** (priečinok `Videá\ORCHIDEA\Na stiahnutie`). Večernica (od verzie 0.0.14) má
//! prepínač „na stiahnutie / na zhliadnutie“ a každý výber na stiahnutie uloží ako **nový súbor**
//! `vyber-relacii-RRRRMMDDTHHMMSSZ.json` (formát `vyber-relacii` v1 – `orchidea_tvprogram::Oznacene`, čas UTC,
//! pole `idStanice`, keď stanicu pozná).
//!
//! - ORCHIDEA priečinok vytvorí pri prvom spustení; je nastaviteľný a nemení sa so zmenou priečinka sťahovania,
//! - číta **iba `*.json`**; súbor vyššej verzie sa odmietne, neznáme polia sa preskočia,
//! - súbory **nikdy nemení ani nemaže** (Večernica tiež nie) – spracované si pamätá v pamäti aplikácie
//!   (`pamat/na-stiahnutie.txt`: meno, veľkosť a čas zmeny súboru; a kľúče relácií, ktoré už prevzala),
//! - tá istá relácia môže byť vo viacerých súboroch – prevezme sa **raz** (kľúč: `idStanice`, inak stanica,
//!   a začiatok a koniec); opakovaná v novom súbore je v [`NoveVybery::znova`],
//! - `stav-relacii.json` ([`crate::stav_relacii`]), `moje-stanice-*.json` ([`crate::moje_stanice`]),
//!   `stav-titulov-*.json` ([`crate::tituly`]), `odporucania-*.json` ([`crate::odporucane`]) a
//!   `program-vecernica.json` ([`crate::program_vecernice`]) v tom istom priečinku výbery nie sú.

use crate::pamat::{riadok_textom, riadok_z_textu};
use orchidea_tvprogram::Oznacene;
use orchidea_tvprogram::oznacene::OznacenaRelacia;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Meno priečinka v priečinku Videá\ORCHIDEA.
pub const MENO_PRIECINKA: &str = "Na stiahnutie";
/// Súbor spracovaných v pamäti aplikácie.
pub const SUBOR_SPRACOVANYCH: &str = "na-stiahnutie.txt";

/// Predvolený priečinok: `Videá\ORCHIDEA\Na stiahnutie`.
pub fn predvoleny_priecinok() -> PathBuf {
    crate::system::predvoleny_priecinok_stahovania().join(MENO_PRIECINKA)
}

/// Kľúč relácie naprieč súbormi (H476b): trvalé označenie stanice, inak kľúč stanice; začiatok a koniec.
pub fn kluc_relacie(r: &OznacenaRelacia) -> String {
    let st = r.id_stanice.as_deref().map_or_else(|| format!("k:{}", r.stanica), |i| format!("t:{i}"));
    format!("{st}|{}|{}", r.od, r.do_)
}

/// Odtlačok súboru: meno, veľkosť a čas zmeny (súbor sa číta znova len po zmene).
fn odtlacok(cesta: &Path) -> Option<(String, u64, u64)> {
    let m = std::fs::metadata(cesta).ok()?;
    let cas = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64);
    Some((cesta.file_name()?.to_string_lossy().into_owned(), m.len(), cas))
}

/// Výsledok kontroly priečinka.
#[derive(Debug, Default)]
pub struct NoveVybery {
    /// nové relácie (každá raz)
    pub relacie: Vec<OznacenaRelacia>,
    /// už raz prevzaté, ktoré prišli znova v novom súbore (tá, čo sa nedala stiahnuť, sa skúsi ešte raz)
    pub znova: Vec<OznacenaRelacia>,
    /// nových súborov prečítaných
    pub suborov: usize,
    /// odmietnuté súbory (meno, dôvod) – vyššia verzia alebo chybný JSON
    pub odmietnute: Vec<(String, String)>,
}

/// Pamäť spracovaných súborov a prevzatých relácií.
#[derive(Debug, Default, Clone)]
pub struct Spracovane {
    subory: HashSet<(String, u64, u64)>,
    relacie: HashSet<String>,
}

impl Spracovane {
    pub fn nacitaj(pamat: &Path) -> Spracovane {
        let mut s = Spracovane::default();
        let Ok(t) = std::fs::read_to_string(pamat.join(SUBOR_SPRACOVANYCH)) else { return s };
        for r in t.lines() {
            let p = riadok_z_textu(r);
            match (p.first().map(String::as_str), p.get(1)) {
                (Some("subor"), Some(m)) => {
                    let c = |i: usize| p.get(i).and_then(|x| x.parse().ok()).unwrap_or(0);
                    s.subory.insert((m.clone(), c(2), c(3)));
                }
                (Some("relacia"), Some(k)) => {
                    s.relacie.insert(k.clone());
                }
                _ => {}
            }
        }
        s
    }

    pub fn uloz(&self, pamat: &Path) -> std::io::Result<()> {
        let mut t =
            String::from("# ORCHIDEA: spracované výbery z Večernice (súbory sa nemenia ani nemažú)\n");
        let mut subory: Vec<_> = self.subory.iter().collect();
        subory.sort();
        for (m, v, c) in subory {
            t.push_str(&riadok_textom(&["subor".into(), m.clone(), v.to_string(), c.to_string()]));
            t.push('\n');
        }
        let mut relacie: Vec<_> = self.relacie.iter().collect();
        relacie.sort();
        for k in relacie {
            t.push_str(&riadok_textom(&["relacia".into(), k.clone()]));
            t.push('\n');
        }
        std::fs::create_dir_all(pamat)?;
        let c = pamat.join(SUBOR_SPRACOVANYCH);
        let d = c.with_extension("txt.novy");
        std::fs::write(&d, t)?;
        std::fs::rename(&d, &c)
    }

    /// Prečíta nové alebo zmenené `*.json` v priečinku (abecedne – mená nesú čas) a vráti relácie, ktoré ešte
    /// neboli prevzaté. Prečítané súbory si zapamätá; odmietnuté nie (novšia ORCHIDEA ich prečíta).
    pub fn skontroluj(&mut self, priecinok: &Path) -> NoveVybery {
        let mut v = NoveVybery::default();
        let Ok(d) = std::fs::read_dir(priecinok) else { return v };
        let mut cesty: Vec<PathBuf> = d
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")))
            .filter(|p| {
                let m = p.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default();
                m != crate::stav_relacii::MENO_SUBORU
                    && m != crate::program_vecernice::SUBOR
                    && !m.starts_with("moje-stanice-")
                    && !m.starts_with("stav-titulov-")
                    && !m.starts_with(crate::odporucane::PREDPONA)
            })
            .collect();
        cesty.sort();
        for c in cesty {
            let Some(o) = odtlacok(&c) else { continue };
            if self.subory.contains(&o) {
                continue;
            }
            let Ok(t) = std::fs::read_to_string(&c) else { continue };
            match Oznacene::citaj(&t) {
                Ok((oz, _chybne)) => {
                    v.suborov += 1;
                    for r in oz.relacie() {
                        if self.relacie.insert(kluc_relacie(r)) {
                            v.relacie.push(r.clone());
                        } else {
                            v.znova.push(r.clone());
                        }
                    }
                    self.subory.insert(o);
                }
                Err(e) => v.odmietnute.push((o.0, e.to_string())),
            }
        }
        v
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn vyber(verzia: u32, relacie: &[(&str, Option<&str>, i64, i64, &str)]) -> String {
        let r: Vec<String> = relacie
            .iter()
            .map(|(st, id, od, d, n)| {
                let id = id.map(|i| format!(r#","idStanice":"{i}""#)).unwrap_or_default();
                format!(r#"{{"stanica":"{st}"{id},"od":{od},"do":{d},"nazov":"{n}","novePole":1}}"#)
            })
            .collect();
        format!(r#"{{"format":"vyber-relacii","verzia":{verzia},"relacie":[{}]}}"#, r.join(","))
    }

    #[test]
    fn dva_subory_jedna_relacia_v2_odmietnuty_subory_nezmenene() {
        let d = std::env::temp_dir().join(format!("orchidea-na-stiahnutie-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (vst, pamat) = (d.join("Na stiahnutie"), d.join("pamat"));
        std::fs::create_dir_all(&vst).unwrap();
        let a = vyber(1, &[("v1", Some("sk.javor"), 100, 200, "Javorová"), ("v2", None, 300, 400, "Lipová")]);
        let b =
            vyber(1, &[("iny", Some("sk.javor"), 100, 200, "Javorová"), ("v3", None, 500, 600, "Brestová")]);
        let c = vyber(2, &[("v9", None, 700, 800, "Budúca")]);
        std::fs::write(vst.join("vyber-relacii-20261227T113000Z.json"), &a).unwrap();
        std::fs::write(vst.join("vyber-relacii-20261227T114500Z.json"), &b).unwrap();
        std::fs::write(vst.join("vyber-relacii-20261227T120000Z.json"), &c).unwrap();
        std::fs::write(vst.join("poznamka.txt"), "nie json").unwrap();
        // program staníc od Večernice je v tom istom priečinku a výber to nie je
        std::fs::write(
            vst.join(crate::program_vecernice::SUBOR),
            r#"{"format":"program-stanic","verzia":1}"#,
        )
        .unwrap();
        for (meno, format) in [
            ("odporucania-plagaty-vecernica.json", "odporucania"),
            ("stav-titulov-vecernica.json", "stav-titulov"),
        ] {
            let t = a.replace("vyber-relacii", format).replace("Javorová", "Odporúčaná");
            std::fs::write(vst.join(meno), t).unwrap();
        }
        let mut s = Spracovane::nacitaj(&pamat);
        let v = s.skontroluj(&vst);
        assert_eq!(v.suborov, 2);
        let mena: Vec<&str> = v.relacie.iter().map(|r| r.nazov.as_str()).collect();
        assert_eq!(mena, ["Javorová", "Lipová", "Brestová"], "rovnaká relácia z dvoch súborov raz");
        assert_eq!(v.odmietnute.len(), 1, "verzia 2 odmietnutá");
        s.uloz(&pamat).unwrap();
        // znova (aj po novom spustení) nič nové; súbory sú nezmenené a na mieste
        let mut s2 = Spracovane::nacitaj(&pamat);
        assert!(s2.skontroluj(&vst).relacie.is_empty());
        assert_eq!(std::fs::read_to_string(vst.join("vyber-relacii-20261227T113000Z.json")).unwrap(), a);
        assert_eq!(std::fs::read_to_string(vst.join("vyber-relacii-20261227T114500Z.json")).unwrap(), b);
        assert_eq!(std::fs::read_to_string(vst.join("vyber-relacii-20261227T120000Z.json")).unwrap(), c);
        assert_eq!(std::fs::read_dir(&vst).unwrap().count(), 7);
        // nový súbor s už prevzatou reláciou a jednou novou
        let e = vyber(1, &[("v2", None, 300, 400, "Lipová"), ("v4", None, 900, 1000, "Nová")]);
        std::fs::write(vst.join("vyber-relacii-20261227T130000Z.json"), &e).unwrap();
        let v = s2.skontroluj(&vst);
        assert_eq!((v.relacie.len(), v.znova.len()), (1, 1));
        assert_eq!(v.znova[0].nazov, "Lipová");
        assert_eq!(v.relacie[0].nazov, "Nová");
        let _ = std::fs::remove_dir_all(&d);
    }
}

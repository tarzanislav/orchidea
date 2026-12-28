//! **Odporúčania z Večernice** ([`orchidea_tvprogram::odporucania`]): súbory `odporucania-<zostava>-<program>.json`
//! v spoločnom priečinku. ORCHIDEA ich len číta a ukáže pri TV programe; sťahovať z nich nikdy nič nezačne.
//!
//! Pri tej istej zostave platí novší súbor. Keď je súbor z novšej verzie alebo poškodený, platia doterajšie
//! odporúčania do svojho konca.

use crate::tituly::odtlacok;
use orchidea_tvprogram::ChybaSuboru;
use orchidea_tvprogram::odporucania::{Odporucania, Zostava};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::SystemTime;

/// Začiatok mena súborov s odporúčaniami.
pub const PREDPONA: &str = "odporucania-";
/// Koniec mena súborov, ktoré by písala ORCHIDEA.
const NASE: &str = "-orchidea.json";
const NAJVIAC_BAJTOV: u64 = 1 << 20;

#[derive(Debug, Default)]
struct Jeden {
    precitany: Option<(u64, SystemTime)>,
    odporucania: Option<Odporucania>,
}

#[derive(Debug, Default)]
pub struct Odporucane {
    subory: BTreeMap<String, Jeden>,
    /// z iného počítača (výmena cez web)
    web: Vec<Odporucania>,
}

impl Odporucane {
    /// Prečíta nové a zmenené súbory. Vráti, či sa niečo zmenilo, a vetu pre človeka.
    pub fn skontroluj(&mut self, priecinok: &Path, teraz: i64) -> (bool, Option<String>) {
        let mena: Vec<String> = std::fs::read_dir(priecinok)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|m| m.starts_with(PREDPONA) && m.ends_with(".json") && !m.ends_with(NASE))
            .collect();
        let pred = self.subory.len();
        self.subory.retain(|m, _| mena.contains(m));
        let mut zmena = self.subory.len() != pred;
        let mut sprava = None;
        for m in mena {
            let c = priecinok.join(&m);
            let Some(o) = odtlacok(&c).filter(|o| o.0 <= NAJVIAC_BAJTOV) else { continue };
            let j = self.subory.entry(m).or_default();
            if j.precitany == Some(o) {
                continue;
            }
            let Ok(t) = std::fs::read_to_string(&c) else { continue };
            j.precitany = Some(o);
            match Odporucania::citaj(&t, teraz) {
                Ok(x) => {
                    zmena = true;
                    j.odporucania = Some(x);
                }
                Err(ChybaSuboru::NovsiaVerzia { .. }) => {
                    sprava = Some("Odporúčania z Večernice sú z novšej verzie. Aktualizuj ORCHIDEU.".into());
                }
                Err(_) => {}
            }
        }
        (zmena, sprava)
    }

    pub fn nastav_web(&mut self, web: Vec<Odporucania>) -> bool {
        let zmena = web != self.web;
        self.web = web;
        zmena
    }

    /// Platné odporúčania podľa zostavy, pri každej najnovšie.
    pub fn platne(&self, teraz: i64) -> Vec<&Odporucania> {
        let mut v: BTreeMap<Zostava, &Odporucania> = BTreeMap::new();
        for o in self.subory.values().filter_map(|j| j.odporucania.as_ref()).chain(&self.web) {
            let Some(z) = o.zostava else { continue };
            if v.get(&z).is_none_or(|x| x.vytvorene < o.vytvorene) {
                v.insert(z, o);
            }
        }
        v.into_values().filter(|o| o.platia(teraz)).collect()
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn plati_najnovsi_subor_zostavy() {
        let d = std::env::temp_dir().join(format!("orchidea-odporucane-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let zapis = |meno: &str, verzia: u32, vytvorene: i64, relacie: &str| {
            let t = format!(
                r#"{{"format":"odporucania","verzia":{verzia},"vytvorene":{vytvorene},"zostava":"plagaty","relacie":[{relacie}]}}"#
            );
            std::fs::write(d.join(meno), t).unwrap();
        };
        let r = |n: &str| format!(r#"{{"stanica":"a","od":100,"do":200,"nazov":"{n}"}}"#);
        let mena = |o: &Odporucane, teraz| -> Vec<String> {
            o.platne(teraz).iter().flat_map(|o| &o.relacie).map(|r| r.relacia.nazov.clone()).collect()
        };
        let mut o = Odporucane::default();
        assert_eq!(o.skontroluj(&d, 0), (false, None));
        zapis("odporucania-plagaty-vecernica.json", 1, 10, &r("Prvá"));
        zapis("odporucania-plagaty-orchidea.json", 1, 99, &r("Naša"));
        assert_eq!(o.skontroluj(&d, 0), (true, None));
        assert_eq!(o.skontroluj(&d, 0), (false, None));
        assert_eq!(mena(&o, 150), ["Prvá"]);
        assert!(mena(&o, 200).is_empty(), "po konci poslednej relácie neplatia");
        // novšia verzia: doterajšie platia ďalej
        zapis("odporucania-plagaty-vecernica.json", 2, 20, &r("Druhá verzia"));
        assert!(matches!(o.skontroluj(&d, 0), (false, Some(_))));
        assert_eq!(mena(&o, 150), ["Prvá"]);
        // novší súbor iného programu a potom prázdny zoznam, ktorý odporúčania zruší
        zapis("odporucania-plagaty-iny.json", 1, 30, &r("Novšia"));
        o.skontroluj(&d, 0);
        assert_eq!(mena(&o, 150), ["Novšia"]);
        zapis("odporucania-plagaty-vecernica.json", 1, 40, "");
        assert!(o.skontroluj(&d, 0).0);
        assert!(mena(&o, 150).is_empty());
        std::fs::remove_file(d.join("odporucania-plagaty-vecernica.json")).unwrap();
        assert!(o.skontroluj(&d, 0).0);
        assert_eq!(mena(&o, 150), ["Novšia"]);
        let _ = std::fs::remove_dir_all(&d);
    }
}

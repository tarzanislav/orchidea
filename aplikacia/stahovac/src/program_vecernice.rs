//! **Program z Večernice** ako doplnok: keď poskytovateľ IPTV program stanice nedá alebo je v ňom medzera, doplní sa
//! z toho, čo Večernica na tom istom počítači už má. Cudzích serverov sa kvôli tomu nikto nepýta druhý raz a človek
//! nič nepriraďuje – stanica sa nájde podľa trvalého označenia, inak podľa názvu.
//!
//! Súbor [`SUBOR`] (`program-stanic`, verzia 1) píše len Večernica do spoločného priečinka. Číta sa v samostatnom
//! vlákne, býva veľký.

use crate::prevod::normalizuj;
use orchidea_tvprogram::{Program, Relacia, Stanica, citaj_json_programu, spoj_programy};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

pub const SUBOR: &str = "program-vecernica.json";
const NAJVIAC_BAJTOV: u64 = 64 << 20;
const CERSTVY: Duration = Duration::from_secs(36 * 3600);

type Znak = (u64, SystemTime);

/// Program po staniciach.
#[derive(Debug, Default)]
pub struct Obsah {
    stanice: Vec<Stanica>,
    relacie: HashMap<String, Vec<Relacia>>,
    /// trvalé označenie (`idStanice`) → stanica súboru
    trvale: HashMap<String, usize>,
    /// názov bez prípon kvality → stanica; rovnaké názvy dvoch staníc sa nepoužijú
    mena: HashMap<String, Option<usize>>,
}

impl Obsah {
    fn z_textu(t: &str) -> Option<Obsah> {
        let n = citaj_json_programu(t).ok()?;
        let mut o = Obsah { stanice: n.program.stanice, ..Obsah::default() };
        for (id, trvale) in n.trvale {
            if let Some(i) = o.stanice.iter().position(|s| s.id == id) {
                o.trvale.insert(trvale, i);
            }
        }
        for (i, s) in o.stanice.iter().enumerate() {
            o.mena.entry(normalizuj(&s.nazov).0).and_modify(|x| *x = None).or_insert(Some(i));
        }
        for r in n.program.relacie {
            o.relacie.entry(r.stanica.clone()).or_default().push(r);
        }
        Some(o)
    }

    pub fn stanic(&self) -> usize {
        self.relacie.len()
    }

    /// Stanice s programom v poradí súboru.
    pub fn stanice(&self) -> impl Iterator<Item = &Stanica> {
        self.stanice.iter().filter(|s| self.relacie.contains_key(&s.id))
    }

    pub fn relacie(&self, stanica: &str) -> Option<&[Relacia]> {
        self.relacie.get(stanica).map(Vec::as_slice)
    }

    /// Stanica súboru podľa trvalého označenia, inak názvu.
    pub fn najdi(&self, trvale: Option<&str>, meno: Option<&str>) -> Option<&Stanica> {
        trvale
            .and_then(|t| self.trvale.get(t).copied())
            .or_else(|| self.mena.get(&normalizuj(meno?).0).copied().flatten())
            .map(|i| &self.stanice[i])
    }

    /// Relácie stanice poskytovateľa podľa trvalého označenia, inak názvu.
    pub fn stanica(&self, trvale: Option<&str>, meno: &str) -> Option<&[Relacia]> {
        self.relacie(&self.najdi(trvale, Some(meno))?.id)
    }

    /// K programu poskytovateľa doplní chýbajúce relácie a údaje; čo má poskytovateľ, platí.
    pub fn dopln(&self, kluc: &str, trvale: Option<&str>, meno: &str, v: Vec<Relacia>) -> Vec<Relacia> {
        let Some(nase) = self.stanica(trvale, meno) else { return v };
        let program = |relacie: Vec<Relacia>| Program { stanice: vec![Stanica::nova(kluc, meno)], relacie };
        let nase = nase.iter().map(|r| Relacia { stanica: kluc.into(), ..r.clone() }).collect();
        spoj_programy(&[program(v), program(nase)]).relacie
    }
}

#[derive(Default)]
struct Stav {
    znak: Option<Znak>,
    novy: Option<Arc<Obsah>>,
}

/// Súbor a jeho posledný prečítaný obsah.
#[derive(Default)]
pub struct ProgramVecernice {
    stav: Arc<Mutex<Stav>>,
    obsah: Option<Arc<Obsah>>,
}

impl std::fmt::Debug for ProgramVecernice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ProgramVecernice(staníc {})", self.obsah.as_ref().map_or(0, |o| o.stanic()))
    }
}

impl ProgramVecernice {
    pub fn obsah(&self) -> Option<&Obsah> {
        self.obsah.as_deref()
    }

    /// Súbor je z posledného dňa a pol (Večernica ho obnovuje denne).
    pub fn cerstvy(&self) -> bool {
        let s = self.stav.lock().unwrap_or_else(PoisonError::into_inner);
        s.znak.and_then(|(_, t)| t.elapsed().ok()).is_some_and(|v| v < CERSTVY)
    }

    /// Zmenený súbor začne čítať na pozadí; po dočítaní zobudí riadenie.
    pub fn skontroluj(&self, c: &Path, zobud: &Arc<dyn Fn() + Send + Sync>) {
        let c = c.to_path_buf();
        let Some(m) = std::fs::metadata(&c).ok().filter(|m| m.len() <= NAJVIAC_BAJTOV) else { return };
        let Ok(cas) = m.modified() else { return };
        let znak = (m.len(), cas);
        {
            let mut s = self.stav.lock().unwrap_or_else(PoisonError::into_inner);
            if s.znak == Some(znak) {
                return;
            }
            s.znak = Some(znak);
        }
        let (stav, zobud) = (self.stav.clone(), zobud.clone());
        let _ = std::thread::Builder::new().name("program-vecernice".into()).spawn(move || {
            // poškodený súbor sa preskočí, platí posledný dobrý
            let Some(o) = std::fs::read_to_string(&c).ok().and_then(|t| Obsah::z_textu(&t)) else { return };
            stav.lock().unwrap_or_else(PoisonError::into_inner).novy = Some(Arc::new(o));
            zobud();
        });
    }

    /// Prevezme dočítaný program; `true` = je nový.
    pub fn prevezmi(&mut self) -> bool {
        let novy = self.stav.lock().unwrap_or_else(PoisonError::into_inner).novy.take();
        let je = novy.is_some();
        self.obsah = novy.or(self.obsah.take());
        je
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_tvprogram::Druh;

    #[test]
    fn doplni_medzeru_a_stanicu_bez_programu() {
        let t = r#"{"format":"program-stanic","verzia":1,
            "stanice":[{"id":"a","idStanice":"sk.javor","nazov":"Javor"},{"id":"b","nazov":"Dolina"},
                       {"id":"c","nazov":"Lipka HD"},{"id":"d","nazov":"Lipka"}],
            "relacie":[
              {"stanica":"a","od":0,"do":3600,"nazov":"Ráno","rok":2001},
              {"stanica":"a","od":3600,"do":7200,"nazov":"Poludnie"},
              {"stanica":"b","od":0,"do":3600,"nazov":"Hory"},
              {"stanica":"c","od":0,"do":3600,"nazov":"Kvet"}]}"#;
        let o = Obsah::z_textu(t).unwrap();
        assert_eq!(o.stanic(), 3);
        let r = |od, nazov: &str| Relacia::nova("1", "x7", od, od + 3600, nazov, Druh::Zabava);
        let v = o.dopln("x7", Some("sk.javor"), "Iné meno", vec![r(0, "Ráno")]);
        let v: Vec<_> = v.iter().map(|r| (r.stanica.as_str(), r.od, r.nazov.as_str(), r.rok)).collect();
        assert_eq!(v, [("x7", 0, "Ráno", Some(2001)), ("x7", 3600, "Poludnie", None)]);
        // poskytovateľ má prednosť
        let v = o.dopln("x7", Some("sk.javor"), "Javor", vec![r(1800, "Iné")]);
        assert_eq!(v.iter().map(|r| r.nazov.as_str()).collect::<Vec<_>>(), ["Iné"]);
        // bez trvalého označenia podľa názvu; dve rovnaké mená nie
        assert_eq!(o.dopln("x8", None, "SK: Dolina FHD", vec![]).len(), 1);
        assert!(o.dopln("x9", None, "Lipka", vec![]).is_empty());
        assert!(Obsah::z_textu(&t[..200]).is_none());
    }
}

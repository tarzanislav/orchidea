//! **Spojenie programov** – viac zdrojov do jedného ([`spoj_programy`]), mesiac dozadu ([`pripoj_starsie`]) a delenie
//! na televízne dni od piatej do piatej ([`rozdel_na_dni`], [`crate::cas::kluc_dna`]).
//!
//! Prvý zdroj má prednosť: platia jeho časy aj názvy. Ďalšie zdroje doplnia chýbajúce údaje tej istej relácie,
//! vyplnia medzery a pridajú stanice, ktoré ešte nie sú. Stanice sa párujú podľa označenia alebo názvu (bez
//! prívlastkov HD, SD, 4K…) a krajiny. Pri archíve platí pre každú stanicu nový program v celom svojom rozsahu,
//! takže zrušené relácie sa nevrátia; zdroje mávajú minulosť len niekoľko dní, archív sa preto plní postupne.

use std::collections::{BTreeMap, HashMap};

use crate::cas::{Pasmo, kluc_dna};
use crate::model::{Program, Relacia, Stanica};
use crate::text::{je_pismeno_cislo, kluc_nazvu, kluc_nazvu_opt};

/// Koľko dní dozadu sa program uchováva.
pub const DNI_ARCHIVU: u32 = 31;

/// Kľúč stanice podľa označenia: malé písmená, len písmená a číslice.
pub fn kluc_stanice(s: &Stanica) -> String {
    s.id.to_lowercase().chars().filter(|&c| je_pismeno_cislo(c)).collect()
}

/// Kľúč stanice podľa názvu (bez HD, FHD, UHD, 4K, SD, HEVC) a krajiny.
pub fn kluc_mena(s: &Stanica) -> String {
    let n = kluc_nazvu(&s.nazov);
    let slova: Vec<&str> = n
        .split(' ')
        .filter(|w| !w.is_empty() && !matches!(*w, "hd" | "fhd" | "uhd" | "4k" | "sd" | "hevc"))
        .collect();
    format!("{}|{}", slova.join(" "), s.krajina.as_deref().unwrap_or(""))
}

fn kluce(s: &Stanica) -> [String; 2] {
    [format!("id:{}", kluc_stanice(s)), format!("meno:{}", kluc_mena(s))]
}

/// Doplní do `v` údaje z `r`, ktoré `v` nemá.
fn dopln(v: &mut Relacia, r: &Relacia) {
    fn o<T: Clone>(a: &mut Option<T>, b: &Option<T>) {
        if a.is_none() {
            a.clone_from(b);
        }
    }
    o(&mut v.krajiny, &r.krajiny);
    o(&mut v.povodny, &r.povodny);
    o(&mut v.podnazov, &r.podnazov);
    o(&mut v.rok, &r.rok);
    o(&mut v.opis, &r.opis);
    o(&mut v.ludia, &r.ludia);
    o(&mut v.hodnotenie, &r.hodnotenie);
    o(&mut v.dlzka_filmu, &r.dlzka_filmu);
    o(&mut v.seria, &r.seria);
    o(&mut v.cast, &r.cast);
    o(&mut v.tmdb, &r.tmdb);
    o(&mut v.imdb, &r.imdb);
    v.premiera |= r.premiera;
    v.nazivo |= r.nazivo;
    v.titulky |= r.titulky;
    v.audiokomentar |= r.audiokomentar;
    if v.zanre.is_empty() {
        v.zanre.clone_from(&r.zanre);
    }
}

/// Spojí programy z viacerých zdrojov do jedného (prvý má prednosť).
pub fn spoj_programy(programy: &[Program]) -> Program {
    let mut stanice: Vec<Stanica> = Vec::new();
    let mut poznane: HashMap<String, String> = HashMap::new();
    let mut rozvrh: HashMap<String, Vec<Relacia>> = HashMap::new();
    for p in programy {
        let mut preloz: HashMap<&str, String> = HashMap::new();
        for s in &p.stanice {
            let k = kluce(s);
            let znama = k.iter().find_map(|x| poznane.get(x).cloned());
            let id = znama.clone().unwrap_or_else(|| s.id.clone());
            if znama.is_none() {
                stanice.push(s.clone());
                rozvrh.insert(id.clone(), Vec::new());
            }
            for x in k {
                poznane.entry(x).or_insert_with(|| id.clone());
            }
            preloz.insert(&s.id, id);
        }
        let mut nove: HashMap<String, Vec<Relacia>> = HashMap::new();
        for r in &p.relacie {
            let Some(id) = preloz.get(r.stanica.as_str()) else { continue };
            if r.do_ <= r.od {
                continue;
            }
            let mame = rozvrh.get_mut(id).expect("stanica je v rozvrhu");
            // prvá relácia, ktorá končí po začiatku tejto
            let a = mame.partition_point(|m| m.do_ <= r.od);
            if mame.get(a).is_none_or(|s| s.od >= r.do_) {
                let mut x = r.clone();
                x.stanica.clone_from(id);
                nove.entry(id.clone()).or_default().push(x);
                continue;
            }
            let (kn, kp) = (kluc_nazvu(&r.nazov), kluc_nazvu_opt(r.povodny.as_deref()));
            for m in mame[a..].iter_mut().take_while(|m| m.od < r.do_) {
                let rovnaka = kluc_nazvu(&m.nazov) == kn
                    || m.povodny.as_deref().is_some_and(|x| !x.is_empty() && kluc_nazvu(x) == kp);
                if !rovnaka || (m.od - r.od).abs() > 30 * 60 {
                    continue;
                }
                dopln(m, r);
                break;
            }
        }
        for (id, z) in nove {
            let mame = rozvrh.get_mut(&id).expect("stanica je v rozvrhu");
            mame.extend(z);
            mame.sort_by_key(|r| r.od);
        }
    }
    let relacie = stanice.iter().flat_map(|s| rozvrh.remove(&s.id).unwrap_or_default()).collect();
    Program { stanice, relacie }
}

/// K novému programu pridá zo staršieho to, čo nový nepokrýva a skončilo po `odkedy` (sekundy). Relácia staršieho
/// programu na inak označenej stanici dostane identifikátor `stanica@začiatok`.
pub fn pripoj_starsie(novy: &Program, stary: &Program, odkedy: i64) -> Program {
    let mut podla: HashMap<String, &Stanica> = HashMap::new();
    for s in &novy.stanice {
        for k in kluce(s) {
            podla.entry(k).or_insert(s);
        }
    }
    let mut preloz: HashMap<&str, &str> = HashMap::new();
    for s in &stary.stanice {
        let [ki, km] = kluce(s);
        if let Some(n) = podla.get(&ki).or_else(|| podla.get(&km)) {
            preloz.insert(&s.id, &n.id);
        }
    }
    let mut rozsah: HashMap<&str, (i64, i64)> = HashMap::new();
    for r in &novy.relacie {
        let x = rozsah.entry(&r.stanica).or_insert((r.od, r.do_));
        x.0 = x.0.min(r.od);
        x.1 = x.1.max(r.do_);
    }
    let mut relacie: Vec<Relacia> = Vec::new();
    for r in &stary.relacie {
        let Some(&id) = preloz.get(r.stanica.as_str()) else { continue };
        if r.do_ <= odkedy || rozsah.get(id).is_some_and(|x| r.do_ > x.0 && r.od < x.1) {
            continue;
        }
        let mut x = r.clone();
        if id != r.stanica {
            x.id = format!("{id}@{}", r.od);
            x.stanica = id.to_string();
        }
        relacie.push(x);
    }
    relacie.extend(novy.relacie.iter().cloned());
    Program { stanice: novy.stanice.clone(), relacie }
}

/// Rozdelí relácie na televízne dni (kľúč `RRRR-MM-DD`, deň od 5:00 do 5:00 podľa začiatku relácie).
pub fn rozdel_na_dni(relacie: &[Relacia], pasmo: Pasmo) -> BTreeMap<String, Vec<&Relacia>> {
    let mut v: BTreeMap<String, Vec<&Relacia>> = BTreeMap::new();
    for r in relacie {
        v.entry(kluc_dna(r.od, pasmo)).or_default().push(r);
    }
    v
}

//! **Párovanie titulov** – spojí vysielanú reláciu s titulom zo zoznamu diváka alebo z databázy titulov (zoznamy
//! služby sledovania, TMDB). Vysielací program býva stručný, preto sa z nájdeného titulu doplní rok, hodnotenie,
//! dĺžka a čísla v databázach ([`dopln_relaciu`]). Neistá zhoda sa radšej vynechá. Overuje vzor `parovanie.json`.

use std::collections::HashMap;

use crate::model::{Druh, DruhTitulu, Relacia, Titul};
use crate::text::kluc_nazvu;

/// Kód TMDB titulu: `movie/N` alebo `tv/N`.
pub fn kod_tmdb(t: &Titul) -> Option<String> {
    t.tmdb.map(|n| format!("{}/{n}", if t.druh == DruhTitulu::Film { "movie" } else { "tv" }))
}

fn totozne(a: &Titul, b: &Titul) -> bool {
    a.druh == b.druh && ((a.cislo > 0 && a.cislo == b.cislo) || (a.tmdb.is_some() && a.tmdb == b.tmdb))
}

/// Index titulov na rýchle párovanie (s pamäťou výsledkov).
#[derive(Debug, Clone, Default)]
pub struct Index {
    tituly: Vec<Titul>,
    tmdb: HashMap<String, usize>,
    imdb: HashMap<String, usize>,
    mena: HashMap<String, Vec<usize>>,
    pamat: HashMap<String, Option<usize>>,
}

/// „Dr. House IV (12)“ → „Dr. House“ (len pri seriáloch): bez zátvorky na konci a bez čísla série.
fn bez_casti(nazov: &str) -> String {
    let mut s = nazov;
    let t = s.trim_end();
    if t.ends_with(')')
        && let Some(z) = t[..t.len() - 1].rfind('(')
        && !t[z + 1..t.len() - 1].contains(')')
    {
        s = &t[..z];
    }
    let mut t = s.trim_end();
    for p in ["série", "séri"] {
        if let Some(x) = t.strip_suffix(p) {
            t = x.trim_end();
            break;
        }
    }
    let t2 = t.strip_suffix('.').unwrap_or(t);
    let zac = t2.rfind(char::is_whitespace).map_or(0, |i| i + 1);
    let cislo = &t2[zac..];
    let rimske = !cislo.is_empty() && cislo.chars().all(|c| matches!(c, 'I' | 'V' | 'X' | 'L'));
    let arabske = matches!(cislo.len(), 1 | 2) && cislo.bytes().all(|b| b.is_ascii_digit());
    if zac > 0 && (rimske || arabske) {
        return t2[..zac].trim().to_string();
    }
    s.trim().to_string()
}

impl Index {
    /// Index z titulov.
    pub fn novy(tituly: impl IntoIterator<Item = Titul>) -> Index {
        let mut x = Index::default();
        for t in tituly {
            let i = x.tituly.len();
            if let Some(k) = kod_tmdb(&t) {
                x.tmdb.entry(k).or_insert(i);
            }
            if let Some(k) = &t.imdb {
                x.imdb.entry(k.clone()).or_insert(i);
            }
            let a = kluc_nazvu(&t.nazov);
            let b = kluc_nazvu(&t.povodny);
            let mut mena = vec![a];
            if !mena.contains(&b) {
                mena.push(b);
            }
            for meno in mena.into_iter().filter(|m| !m.is_empty()) {
                let z = x.mena.entry(meno).or_default();
                if !z.iter().any(|&y| totozne(&x.tituly[y], &t)) {
                    z.push(i);
                }
            }
            x.tituly.push(t);
        }
        x
    }

    /// Tituly v indexe.
    pub fn tituly(&self) -> &[Titul] {
        &self.tituly
    }

    fn podla_mena(&self, r: &Relacia, mena: &[String], serial: bool) -> Option<usize> {
        let minuty = r.minuty();
        let mut vhodne: Vec<(usize, i32)> = Vec::new();
        for (poradie, meno) in mena.iter().enumerate() {
            for &i in self.mena.get(meno).map_or(&[][..], Vec::as_slice) {
                let t = &self.tituly[i];
                let zly_druh = if r.druh == Druh::Film {
                    t.druh != DruhTitulu::Film
                } else {
                    serial && t.druh != DruhTitulu::Serial
                };
                if zly_druh {
                    continue;
                }
                let mut rozdiel = 0;
                if let (Some(rr), Some(tr)) = (r.rok, t.rok) {
                    // pri seriáli býva v programe rok série, nie rok začiatku
                    rozdiel = if t.druh == DruhTitulu::Serial && rr >= tr { 0 } else { (rr - tr).abs() };
                    if rozdiel > 1 {
                        continue;
                    }
                } else if serial {
                    if meno.chars().count() < 4 {
                        continue;
                    }
                } else {
                    // bez roku musí sedieť aspoň dĺžka filmu a času vo vysielaní
                    let Some(d) = t.dlzka.filter(|&d| d != 0.0) else { continue };
                    if r.druh != Druh::Film || minuty < d * 0.93 - 3.0 || minuty > d * 1.6 + 15.0 {
                        continue;
                    }
                }
                if !vhodne.iter().any(|&(j, _)| totozne(&self.tituly[j], t)) {
                    vhodne.push((i, poradie as i32 * 2 + rozdiel));
                }
            }
        }
        vhodne.sort_by_key(|v| v.1);
        match vhodne.as_slice() {
            [] => None,
            [a, b, ..] if a.1 == b.1 => None,
            [a, ..] => Some(a.0),
        }
    }

    /// Titul relácie: podľa TMDB, IMDb, inak podľa názvu (pôvodný má prednosť), roku a dĺžky.
    pub fn najdi(&mut self, r: &Relacia) -> Option<&Titul> {
        if let Some(k) = &r.tmdb {
            return self.tmdb.get(k).map(|&i| &self.tituly[i]);
        }
        if let Some(&i) = r.imdb.as_ref().and_then(|k| self.imdb.get(k)) {
            return Some(&self.tituly[i]);
        }
        let bez_roku = if r.rok.is_none() && r.druh == Druh::Film {
            ((r.minuty() + 0.5).floor() as i64).to_string()
        } else {
            String::new()
        };
        let kluc = format!(
            "{}|{}|{}|{}|{bez_roku}",
            r.druh.id(),
            r.povodny.as_deref().unwrap_or(""),
            r.nazov,
            r.rok.map(|x| x.to_string()).unwrap_or_default()
        );
        if let Some(&v) = self.pamat.get(&kluc) {
            return v.map(|i| &self.tituly[i]);
        }
        let serial = r.druh == Druh::Serial || r.cast.is_some() || r.seria.is_some();
        let mena = |uprav: fn(&str) -> String| -> Vec<String> {
            [r.povodny.as_deref(), Some(r.nazov.as_str())]
                .into_iter()
                .flatten()
                .map(|n| kluc_nazvu(&uprav(n)))
                .filter(|m| !m.is_empty())
                .collect()
        };
        let mut v = self.podla_mena(r, &mena(str::to_string), serial);
        if v.is_none() && serial {
            v = self.podla_mena(r, &mena(bez_casti), true);
        }
        self.pamat.insert(kluc, v);
        v.map(|i| &self.tituly[i])
    }
}

/// Doplní do relácie len to, čo v programe chýba; údaje stanice majú prednosť.
pub fn dopln_relaciu(r: &Relacia, t: &Titul) -> Relacia {
    let mut v = r.clone();
    if v.tmdb.is_none() {
        v.tmdb = kod_tmdb(t);
    }
    if v.imdb.is_none() {
        v.imdb.clone_from(&t.imdb);
    }
    v.rok = v.rok.or(t.rok);
    if v.povodny.is_none() {
        v.povodny = Some(t.povodny.clone());
    }
    v.hodnotenie = v.hodnotenie.or(t.hodnotenie);
    if v.opis.as_deref().is_none_or(str::is_empty) {
        v.opis.clone_from(&t.opis);
    }
    if t.druh == DruhTitulu::Film {
        v.dlzka_filmu = v.dlzka_filmu.or(t.dlzka);
    }
    v
}

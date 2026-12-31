//! **Hľadanie relácií v uloženom TV programe** (`program_hladaj`). Hľadá sa len v tom, čo program už má: v programe
//! staníc, ktorý prišiel zo služby, a v súbore Večernice alebo verejného programu. Servera sa kvôli hľadaniu nikto
//! nepýta.
//!
//! Tá istá relácia na tej istej stanici v dvoch kvalitách je vo výsledkoch raz.

use super::Riadenie;
use super::most::{obj, slovo_kinovny};
use crate::prevod::normalizuj;
use lyra_iptv::bez_diakritiky;
use orchidea_media::json::Json;
use orchidea_tvprogram::Relacia;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

const PREDVOLENE: usize = 60;
const NAJVIAC: usize = 200;

/// Všetky slová sú v názve, pôvodnom názve alebo názve dielu.
fn sedi(r: &Relacia, slova: &[String]) -> bool {
    let mut m = bez_diakritiky(&r.nazov);
    for t in [&r.povodny, &r.podnazov].into_iter().flatten() {
        m.push(' ');
        m.push_str(&bez_diakritiky(t));
    }
    slova.iter().all(|s| m.contains(s.as_str()))
}

/// Najprv to, čo beží a čo bude, od najbližšieho; potom odvysielané od najnovšieho.
fn poradie(r: &Relacia, teraz: i64) -> (bool, i64) {
    if r.do_ > teraz { (false, r.od) } else { (true, -r.od) }
}

impl Riadenie {
    /// Program stanice zo súboru Večernice alebo verejného programu.
    fn program_zo_suboru(&self, st: usize, trvale: &HashMap<&str, &str>) -> Option<&[Relacia]> {
        let s = self.stanice.get(st)?;
        let t = trvale.get(format!("x{}", s.id).as_str()).copied();
        [&self.program_vecernice, &self.program_verejny]
            .into_iter()
            .find_map(|p| p.obsah()?.stanica(t, &s.meno).filter(|v| !v.is_empty()))
    }

    fn trvale_oznacenia(&self) -> HashMap<&str, &str> {
        self.trvale.iter().map(|(k, t)| (k.as_str(), t.as_str())).collect()
    }

    /// Relácia nájdená v súbore, keď program jej stanice zo služby ešte neprišiel.
    pub(super) fn relacia_zo_suboru(&self, st: usize, od: i64) -> Option<Relacia> {
        let r = self.program_zo_suboru(st, &self.trvale_oznacenia())?.iter().find(|r| r.od == od)?;
        Some(Relacia { stanica: format!("x{}", self.stanice[st].id), ..r.clone() })
    }

    /// Nájdené relácie s kľúčom stanice. Odvysielané len vtedy, keď ich stanica má v archíve.
    fn najdene_relacie(&self, slova: &[String], teraz: i64) -> Vec<(String, Option<usize>, Relacia)> {
        if self.ucet.is_none() {
            let Some(o) = self.program_bez_iptv() else { return Vec::new() };
            let v = o.stanice().filter_map(|s| Some((format!("v{}", s.id), o.relacie(&s.id)?)));
            let najdi = |(k, v): (String, &[Relacia])| -> Vec<_> {
                let v = v.iter().filter(|r| r.do_ > teraz && sedi(r, slova));
                v.map(|r| (k.clone(), None, r.clone())).collect()
            };
            return v.flat_map(najdi).collect();
        }
        let trvale = self.trvale_oznacenia();
        // z rovnakých staníc platí obľúbená, potom tá s dlhším archívom
        let mut stanice: Vec<usize> = (0..self.stanice.len()).collect();
        stanice.sort_by_key(|i| {
            let s = &self.stanice[*i];
            (Reverse(self.oblubene.stanice.contains(&s.id)), Reverse(s.archiv_dni))
        });
        let (mut najdene, mut boli) = (Vec::new(), HashSet::new());
        for st in stanice {
            let s = &self.stanice[st];
            let kluc = format!("x{}", s.id);
            let v = self.program_tv.get(&kluc).map(Vec::as_slice).filter(|v| !v.is_empty());
            let Some(v) = v.or_else(|| self.program_zo_suboru(st, &trvale)) else { continue };
            let archiv = teraz - i64::from(s.archiv_dni) * 86_400;
            let mut meno = None;
            for r in v.iter().filter(|r| (r.do_ > teraz || r.od > archiv) && sedi(r, slova)) {
                let meno = meno.get_or_insert_with(|| match trvale.get(kluc.as_str()) {
                    Some(t) => (*t).to_string(),
                    None => normalizuj(&s.meno).0,
                });
                if boli.insert((meno.clone(), r.od)) {
                    najdene.push((kluc.clone(), Some(st), Relacia { stanica: kluc.clone(), ..r.clone() }));
                }
            }
        }
        najdene
    }

    pub(super) fn most_program_hladaj(&mut self, hladat: &str, pocet: Option<i64>) -> Json {
        let teraz = self.teraz();
        let slova: Vec<String> = bez_diakritiky(hladat).split_whitespace().map(String::from).collect();
        // jedno písmeno by našlo skoro všetko
        let staci = slova.iter().map(|s| s.chars().count()).sum::<usize>() >= 2;
        let mut v = if staci { self.najdene_relacie(&slova, teraz) } else { Vec::new() };
        v.sort_by_cached_key(|(_, _, r)| poradie(r, teraz));
        let celkom = v.len() as u64;
        v.truncate(pocet.and_then(|p| usize::try_from(p).ok()).unwrap_or(PREDVOLENE).min(NAJVIAC));

        let zapnute = self.nastavenia.kinovna();
        let mut hladac = std::mem::take(&mut self.v_kinovni);
        hladac.obnov(&self.kinovna.stav());
        let ulohy = self.stavy_stahovania();
        let oznacene: HashSet<(&str, i64)> =
            self.oznacene.relacie().iter().map(|r| (r.stanica.as_str(), r.od)).collect();
        let polozky = v
            .iter()
            .map(|(k, st, r)| {
                let stav = st.map(|st| (st, self.stav_bunky(st, r, teraz, &ulohy, &oznacene)));
                let kinovna = hladac.najdi(r, zapnute).map(slovo_kinovny);
                obj(vec![
                    ("stanica", k.as_str().into()),
                    ("bezi", (r.od <= teraz && teraz < r.do_).into()),
                    ("relacia", self.relacia_json(k, r, stav, kinovna)),
                ])
            })
            .collect();
        self.v_kinovni = hladac;
        obj(vec![("teraz", teraz.into()), ("celkom", celkom.into()), ("polozky", Json::Pole(polozky))])
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_tvprogram::Druh;

    fn r(od: i64, nazov: &str) -> Relacia {
        Relacia::nova("1", "x1", od, od + 10, nazov, Druh::Film)
    }

    #[test]
    fn hlada_v_nazve_povodnom_a_v_diele() {
        let s = |t: &str| t.split_whitespace().map(String::from).collect::<Vec<_>>();
        let x = Relacia {
            povodny: Some("Linden Tree".into()),
            podnazov: Some("Návrat".into()),
            ..r(0, "Zlatá lipa")
        };
        assert!(sedi(&x, &s("lipa zlata")) && sedi(&x, &s("linden")) && sedi(&x, &s("lipa navrat")));
        assert!(!sedi(&x, &s("lipa javor")));
    }

    #[test]
    fn najprv_co_bude() {
        let mut v = [r(10, "a"), r(80, "b"), r(50, "c"), r(30, "d"), r(95, "e")];
        v.sort_by_key(|x| poradie(x, 55));
        assert_eq!(v.map(|x| x.nazov), ["c", "b", "e", "d", "a"]);
    }
}

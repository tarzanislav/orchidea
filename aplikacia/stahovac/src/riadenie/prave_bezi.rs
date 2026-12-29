//! **Čo práve beží** na staniciach v Živej TV. Rozhranie sa pýta len na viditeľné stanice.
//!
//! Šetrne k serveru: keď je program stanice už načítaný (TV program), berie sa z neho. Inak stačí krátky program
//! (štyri relácie), stanice idú po jednej a znova sa pýtajú, až keď sa relácie minú. Na stanicu, ktorá program nemá,
//! sa program spýta najviac raz za pol hodiny.

use super::Riadenie;
use super::most::obj;
use orchidea_media::json::Json;
use std::collections::HashMap;

/// Najkratší odstup dvoch otázok na tú istú stanicu (sekundy).
const ODSTUP_S: i64 = 1800;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Usek {
    od: i64,
    do_: i64,
    nazov: String,
}

/// Krátky program staníc (`stream_id`) a kedy prišiel.
#[derive(Debug, Default)]
pub(super) struct PraveBezi(HashMap<u64, (i64, Vec<Usek>)>);

impl PraveBezi {
    pub fn prisiel(&mut self, id: u64, v: &[lyra_iptv::Relacia], teraz: i64) {
        let v = v.iter().enumerate().filter_map(|(i, r)| {
            let do_ = r.koniec.or_else(|| v.get(i + 1).map(|d| d.zaciatok))?;
            (do_ > r.zaciatok).then(|| Usek { od: r.zaciatok, do_, nazov: r.nazov.clone() })
        });
        self.0.insert(id, (teraz, v.collect()));
    }

    pub fn zabudni(&mut self) {
        self.0.clear();
    }

    /// Treba sa spýtať servera?
    fn chyba(&self, id: u64, teraz: i64) -> bool {
        self.0.get(&id).is_none_or(|(kedy, v)| {
            let ma = v.iter().any(|r| r.do_ > teraz);
            !ma && (teraz - kedy >= ODSTUP_S || teraz < *kedy)
        })
    }
}

fn usek_json(r: Option<&Usek>) -> Json {
    r.map_or(Json::Null, |r| {
        obj(vec![("od", r.od.into()), ("do", r.do_.into()), ("nazov", r.nazov.as_str().into())])
    })
}

/// Relácia, ktorá beží, a najbližšia po nej (alebo po terajšom čase, keď nebeží nič).
fn teraz_a_potom(v: &[Usek], teraz: i64) -> (Option<&Usek>, Option<&Usek>) {
    let bezi = v.iter().rev().find(|r| r.od <= teraz && teraz < r.do_);
    let dalej = v.iter().filter(|r| r.od > teraz).min_by_key(|r| r.od);
    (bezi, dalej)
}

impl Riadenie {
    pub(super) fn most_prave_bezi(&mut self, kluce: &[String]) -> Json {
        let teraz = self.teraz();
        let mut chybaju = Vec::new();
        let mut stanice = Vec::new();
        for k in kluce {
            let z_programu = |v: &[orchidea_tvprogram::Relacia]| -> Vec<Usek> {
                let v = v.iter().filter(|r| r.do_ > teraz).take(4);
                v.map(|r| Usek { od: r.od, do_: r.do_, nazov: r.nazov.clone() }).collect()
            };
            let id = self.most_stanica(k).ok().map(|i| self.stanice[i].id);
            let (v, nacitava) = if self.ucet.is_none() {
                let r = self.program_bez_iptv().and_then(|o| o.relacie(k.strip_prefix('v')?));
                (r.map(|v| z_programu(&v)).unwrap_or_default(), false)
            } else if let Some(v) = self.program_tv.get(k).map(|v| z_programu(v)).filter(|v| !v.is_empty()) {
                (v, false)
            } else if let Some(id) = id {
                let nacitava = self.prave_bezi.chyba(id, teraz);
                if nacitava {
                    chybaju.push(id);
                }
                (self.prave_bezi.0.get(&id).map(|x| x.1.clone()).unwrap_or_default(), nacitava)
            } else {
                continue;
            };
            let (bezi, dalej) = teraz_a_potom(&v, teraz);
            stanice.push(obj(vec![
                ("kluc", k.as_str().into()),
                ("nacitava", nacitava.into()),
                ("teraz", usek_json(bezi)),
                ("dalej", usek_json(dalej)),
            ]));
        }
        self.pracovnik.nastav_prave_bezi(chybaju);
        obj(vec![("teraz", teraz.into()), ("stanice", Json::Pole(stanice))])
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn kedy_sa_pytat_znova() {
        let mut p = PraveBezi::default();
        assert!(p.chyba(1, 0));
        p.0.insert(1, (0, vec![Usek { od: 0, do_: 9000, nazov: "a".into() }]));
        p.0.insert(2, (0, Vec::new()));
        // kým je čo ukázať, server sa nepýta; bez programu najviac raz za pol hodiny
        assert!(!p.chyba(1, 8999) && p.chyba(1, 9000));
        assert!(!p.chyba(2, 1799) && p.chyba(2, 1800));
    }

    #[test]
    fn teraz_a_najblizsia() {
        let u = |od, do_| Usek { od, do_, nazov: od.to_string() };
        let v = [u(0, 10), u(10, 20), u(30, 40)];
        let t = |c| {
            let (a, b) = teraz_a_potom(&v, c);
            (a.map(|r| r.od), b.map(|r| r.od))
        };
        assert_eq!(t(5), (Some(0), Some(10)));
        assert_eq!(t(10), (Some(10), Some(30)));
        assert_eq!(t(25), (None, Some(30)));
        assert_eq!(t(40), (None, None));
    }
}

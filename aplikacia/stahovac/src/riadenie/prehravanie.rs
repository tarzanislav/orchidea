//! **Prehrať**: z odkazu stránky dielo pre prehrávač ([`crate::prehravanie`]) a zapamätanie miesta, kde človek skončil.
//!
//! Čo je stiahnuté, sa hrá z disku a server sa naň nepýta. Miesto filmu a časti seriálu ide aj do stavu spoločného
//! s Večernicou a inými počítačmi; platí novšie z oboch.

use super::Riadenie;
use super::filmy::{Kluc, nazov_titulu, plan_dielu, plan_titulu, relacia_dielu};
use super::most::obj;
use crate::Ucet;
use crate::miesta::Miesto;
use crate::prehravanie::{
    Archiv, Chvila, Dielo, Hlas, KdeSom, Otvarac, Polozka, Pozeranie, Sused, Zdroj, film, podnazov_dielu,
    relacia, stanica,
};
use crate::rad::{StavUlohy, Uloha};
use crate::rozpracovane;
use crate::tituly::{Oznacenie, ako_relacia};
use lyra_iptv::TajnaAdresa;
use lyra_iptv::xtream::{DielXtream, adresa_dielu, adresa_filmu, adresa_zivej};
use lyra_stiahnutie::DruhTitulu;
use orchidea_media::json::{self, Json};
use orchidea_tv::iptv::DruhVod;
use orchidea_tvprogram::{Druh, Relacia};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Od takéhoto podielu je titul pozretý.
const POZRETE: f64 = 0.9;
/// Kratšie pozretie sa nepamätá, ani neprepíše predošlé miesto.
const NAJMENEJ_MS: u64 = 60_000;
/// História sa počas prehrávania prepisuje najviac tak často.
const HISTORIA_KAZDYCH_S: i64 = 10 * 60;
/// Počas prehrávania sa spoločný stav mení najviac tak často (dohoda o výmene cez web).
const STAV_KAZDYCH_S: i64 = 15 * 60;

type Vysledok = Result<Dielo, String>;

/// Čo sa bude hrať, kým sa z toho stane [`Dielo`].
pub(super) struct Popis {
    pub nazov: String,
    pub podnazov: Option<String>,
    pub co: Polozka,
}

/// Diel hneď pred `tento` a po ňom v poradí sérií; dvojica je séria a číslo. Špeciály (séria 0) sú samostatný rad, zo
/// seriálu sa do nich neprechádza. Ten istý diel uvedený dvakrát (iné znenie) sa preskočí.
fn vedla<T>(diely: &[((u32, u32), T)], tento: (u32, u32)) -> [Option<&T>; 2] {
    let rad = || diely.iter().filter(|(p, _)| (p.0 == 0) == (tento.0 == 0));
    // pri rovnakom čísle prvý v zozname
    let predosly = rad().filter(|(p, _)| *p < tento).rev().max_by_key(|(p, _)| *p);
    let dalsi = rad().filter(|(p, _)| *p > tento).min_by_key(|(p, _)| *p);
    [predosly.map(|(_, t)| t), dalsi.map(|(_, t)| t)]
}

/// Susedné diely dielu `id` z IPTV; diel bez čísla sa zaradiť nedá.
fn susedia(serial: u64, diely: &[DielXtream], id: &str) -> [Option<Sused>; 2] {
    let v: Vec<_> = diely.iter().filter_map(|d| Some(((d.sezona, d.cislo?), d))).collect();
    let Some((tento, _)) = v.iter().find(|(_, d)| d.id == id) else { return [None, None] };
    let sused = |d: &&DielXtream| Sused {
        nazov: podnazov_dielu(d.sezona, d.cislo, &d.meno).unwrap_or_default(),
        co: obj(vec![("druh", "diel".into()), ("kluc", format!("d{serial}.{}", d.id).into())]).zapis(),
    };
    vedla(&v, *tento).map(|d| d.map(sused))
}

/// Susedné diely stiahnutého dielu, len zo stiahnutých súborov: fungujú aj bez internetu.
fn stiahnuti_susedia(ulohy: &[Uloha], u: &Uloha) -> [Option<Sused>; 2] {
    let diel = |u: &Uloha| match &u.zaznam.zdroj {
        rozpracovane::Zdroj::Diel { serial, sezona, cislo: Some(c), .. } => {
            Some((serial.clone(), (*sezona, *c)))
        }
        _ => None,
    };
    let Some((serial, tento)) = diel(u) else { return [None, None] };
    let hotove = ulohy.iter().filter(|x| x.stav == StavUlohy::Hotova);
    let v: Vec<_> = hotove.filter_map(|x| diel(x).filter(|d| d.0 == serial).map(|d| (d.1, x))).collect();
    let sused = |x: &&Uloha| {
        let rozpracovane::Zdroj::Diel { sezona, cislo, meno, .. } = &x.zaznam.zdroj else { return None };
        x.subor().is_file().then(|| Sused {
            nazov: podnazov_dielu(*sezona, *cislo, meno).unwrap_or_default(),
            co: obj(vec![("druh", "stiahnute".into()), ("id", x.id.into())]).zapis(),
        })
    };
    vedla(&v, tento).map(|x| x.and_then(sused))
}

impl Riadenie {
    pub(crate) fn otvor_dielo(&mut self, co: &str, hlas: &Hlas) -> Vysledok {
        if self.testovaci {
            return Err("V testovacom režime sa neprehráva, stanice a filmy sú vymyslené.".into());
        }
        let j = json::rozober(co.as_bytes()).map_err(|_| "neplatný odkaz")?;
        let text = |k: &str| j.kluc(k).and_then(Json::text).unwrap_or_default();
        let cas = |k: &str| j.kluc(k).and_then(Json::cele_so_znamienkom);
        let druh = text("druh");
        if matches!(druh.as_str(), "skladba" | "rad" | "radio") {
            return self.lyra_na_prehratie(&druh, &j);
        }
        self.lyra_nehra();
        // mohlo sa stiahnuť pred chvíľou
        self.obnov_tituly();
        match druh.as_str() {
            "film" | "diel" => self.film_na_prehratie(&text("kluc"), hlas),
            "stanica" => self.stanica_na_prehratie(&text("kluc"), hlas),
            "relacia" => {
                let od = cas("od").ok_or("chýba začiatok relácie")?;
                self.relacia_na_prehratie(&text("stanica"), od, cas("do"), hlas)
            }
            "stiahnute" => {
                let id = j.kluc("id").and_then(Json::cele).ok_or("chýba číslo položky")?;
                self.stiahnute_na_prehratie(id, hlas)
            }
            "subor" => {
                let id = j.kluc("id").and_then(Json::cele).ok_or("chýba číslo súboru")?;
                let ano = |k: &str| j.kluc(k).and_then(Json::logicka) == Some(true);
                self.subor_na_prehratie(id, ano("novy"), ano("strih"), hlas)
            }
            "kn_film" | "kn_diel" => self.kinovna_na_prehratie(&j),
            _ => Err("Toto zatiaľ program prehrať nevie.".into()),
        }
    }

    fn ucet_na_prehratie(&self) -> Result<Ucet, String> {
        self.ucet.clone().ok_or_else(|| "Najprv pridaj IPTV.".into())
    }

    /// Otváranie z účtu; sťahovanie z neho od tejto chvíle čaká.
    fn otvarac(&self, ucet: &Ucet, zrus: &Arc<AtomicBool>) -> Otvarac {
        Otvarac::novy(self.rad.vyhrad(ucet), zrus.clone(), self.nastavenia.jazyky.clone())
    }

    /// Čísla titulov platia len v rámci jedného účtu.
    fn predpona_uctu(&self) -> String {
        format!("{:016x}:", self.ucet.as_ref().map_or(0, Ucet::odtlacok))
    }

    /// `historia` = film, seriál alebo stanica, ktorú treba ukázať v Histórii.
    pub(super) fn polozka(&self, kluc: &str, historia: Option<String>, titul: Option<Relacia>) -> Polozka {
        let ucet = self.predpona_uctu();
        // bez roka aj čísla TMDB sa titul nedá spoľahlivo priradiť
        let titul = titul.filter(|r| r.rok.is_some() || r.tmdb.is_some());
        let historia = historia.map(|h| ucet.clone() + &h);
        Polozka { kluc: ucet + kluc, titul, cast_ms: None, historia, zive_od: None }
    }

    fn film_na_prehratie(&mut self, kluc: &str, hlas: &Hlas) -> Vysledok {
        let ucet = self.ucet_na_prehratie()?;
        let mut vedla = [None, None];
        let (plan, popis, adresa) = match Kluc::citaj(kluc).ok_or("neznámy titul")? {
            Kluc::Titul(DruhVod::Filmy, id) => {
                let f = self.film_vod(id)?;
                let titul = self.relacia_vod(DruhVod::Filmy, id);
                let plan = plan_titulu(DruhVod::Filmy, id);
                let p = Popis {
                    nazov: nazov_titulu(&f.meno, f.rok).0,
                    podnazov: titul.as_ref().and_then(|t| t.rok).map(|r| r.to_string()),
                    co: self.polozka(&plan, Some(kluc.into()), titul),
                };
                (plan, p, adresa_filmu(&ucet.prihlasenie(), &f))
            }
            k @ Kluc::Diel(..) => {
                let (nazov, diely) = self.diely_vod(&k)?;
                let d = diely.first().ok_or("diel v zozname už nie je")?;
                let Kluc::Diel(serial, _) = k else { return Err("neznámy titul".into()) };
                vedla = susedia(serial, &self.diely_vod(&Kluc::Titul(DruhVod::Serialy, serial))?.1, &d.id);
                let titul = self.relacia_vod(DruhVod::Serialy, serial).and_then(|r| relacia_dielu(&r, d));
                let plan = plan_dielu(d);
                let p = Popis {
                    nazov: nazov_titulu(&nazov, None).0,
                    podnazov: podnazov_dielu(d.sezona, d.cislo, &d.meno),
                    co: self.polozka(&plan, Some(format!("s{serial}")), titul),
                };
                (plan, p, adresa_dielu(&ucet.prihlasenie(), d))
            }
            _ => return Err("Vyber jeden diel seriálu.".into()),
        };
        let zrus = Arc::default();
        let zdroj = match self.tituly_stav.subor(&plan) {
            Some(c) => Zdroj::Subor(c),
            None => Zdroj::Siet(film(self.otvarac(&ucet, &zrus), adresa)),
        };
        let [predosly, dalsi] = vedla;
        Ok(Dielo { predosly, dalsi, ..self.dielo(popis, zdroj, zrus, hlas) })
    }

    fn stanica_na_prehratie(&mut self, kluc: &str, hlas: &Hlas) -> Vysledok {
        let ucet = self.ucet_na_prehratie()?;
        let s = &self.stanice[self.most_stanica(kluc)?];
        let teraz = self.teraz();
        let bezi = self.program_tv.get(kluc).and_then(|v| v.iter().find(|r| r.od <= teraz && r.do_ > teraz));
        let p = ucet.prihlasenie();
        let adresy: [TajnaAdresa; 2] = ["ts", "m3u8"].map(|x| adresa_zivej(&p, s.id, x));
        let zrus = Arc::default();
        let co = Polozka { zive_od: Some(teraz), ..self.polozka("", Some(kluc.into()), None) };
        Ok(Dielo {
            co: None,
            nazov: s.meno.clone(),
            podnazov: bezi.map(|r| r.nazov.clone()),
            od_ms: 0,
            zdroj: Zdroj::Zive(stanica(self.otvarac(&ucet, &zrus), adresy, self.adresa_stanic.clone())),
            jazyky: self.nastavenia.jazyky.clone(),
            titulky: self.nastavenia.titulky_kedy,
            na_hdr: self.nastavenia.hdr_obrazovka,
            predosly: None,
            dalsi: None,
            uvod: None,
            zaver: None,
            po_konci: None,
            po_chybe: None,
            hudba: None,
            pozeranie: Pozeranie { co, hlas: hlas.clone(), zrus, titulky: None },
            priprav: None,
        })
    }

    /// Relácia z archívu aj s kúskom vysielania okolo nej, lebo program nebýva presný. Relácia, ktorá ešte beží, sa dá
    /// pustiť od začiatku po túto chvíľu.
    fn relacia_na_prehratie(&mut self, kluc: &str, od: i64, do_: Option<i64>, hlas: &Hlas) -> Vysledok {
        let ucet = self.ucet_na_prehratie()?;
        let i = self.most_stanica(kluc)?;
        let r = self.pc_relacia_tv(i, od);
        let s = &self.stanice[i];
        let teraz = self.teraz();
        let konci =
            r.as_ref().map(|r| r.do_).or(do_).filter(|k| *k > od).ok_or("Relácia už v programe nie je.")?;
        let najskor = teraz - i64::from(s.archiv_dni) * 86_400;
        if s.archiv_dni == 0 {
            return Err(format!("{} nemá archív.", s.meno));
        }
        if od >= teraz {
            return Err("Relácia sa ešte nezačala.".into());
        }
        let plan = format!("archiv:{}:{od}", s.id);
        let mut popis = Popis {
            nazov: r.as_ref().map_or_else(|| s.meno.clone(), |r| r.nazov.clone()),
            podnazov: r.as_ref().map(|_| s.meno.clone()),
            co: self.polozka(
                &plan,
                Some(kluc.into()),
                r.filter(|r| matches!(r.druh, Druh::Film | Druh::Serial)),
            ),
        };
        if let Some(c) = self.tituly_stav.subor(&plan) {
            // súbor má inú časovú os ako archív
            popis.co.kluc += ":subor";
            return Ok(self.dielo(popis, Zdroj::Subor(c), Arc::default(), hlas));
        }
        if od < najskor {
            return Err(format!("Už nie je v archíve stanice (uchováva {} dní).", s.archiv_dni));
        }
        let v = self.volby_archivu();
        // server berie celé minúty
        let zaciatok = (od - v.predstih_s.max(0)).max(najskor + 60).min(od).div_euclid(60) * 60;
        let koniec = (konci + v.presah_s.max(0)).min(teraz);
        let ms = |t: i64| u64::try_from((t - zaciatok) * 1000).unwrap_or(0);
        popis.co.cast_ms = Some((ms(od), ms(konci)));
        let zrus = Arc::default();
        let (priecinok, odtlacok) = (self.priecinok.clone(), ucet.odtlacok());
        let a = Archiv {
            prihlasenie: ucet.prihlasenie(),
            stanica: s.id,
            zaciatok,
            dlzka_min: ((koniec - zaciatok) / 60).max(1),
            posun_min: v.posun_servera_min,
            len_hls: self.adresa_stanic.load(Ordering::SeqCst) == 1,
            uloz_posun: Box::new(move |m| drop(crate::cas_servera::uloz(&priecinok, odtlacok, m))),
        };
        let zdroj = Zdroj::Siet(relacia(self.otvarac(&ucet, &zrus), a));
        Ok(self.dielo(popis, zdroj, zrus, hlas))
    }

    fn stiahnute_na_prehratie(&mut self, id: u64, hlas: &Hlas) -> Vysledok {
        let ulohy = self.rad.snimka();
        let u = ulohy.iter().find(|u| u.id == id && u.stav == StavUlohy::Hotova);
        let u = u.ok_or("Táto položka ešte nie je stiahnutá.")?;
        let subor = u.subor();
        if !subor.is_file() {
            return Err("Súbor sa nenašiel. Bol presunutý alebo zmazaný.".into());
        }
        let titul = u.hotovy.as_ref().map(|h| h.titul.clone()).unwrap_or_default();
        // pri dieli úloha seriál nepozná
        let film = u.kluc().strip_prefix("vod:film:").map(|id| format!("f{id}"));
        let mut co = self.polozka(u.kluc(), film, ako_relacia(&titul));
        if u.kluc().starts_with("archiv:") {
            co.kluc += ":subor";
        }
        let popis = Popis {
            nazov: if titul.nazov.is_empty() { u.nazov.clone() } else { nazov_titulu(&titul.nazov, None).0 },
            podnazov: match titul.druh {
                DruhTitulu::Diel { seria, diel } => podnazov_dielu(seria, diel, ""),
                DruhTitulu::Film | DruhTitulu::Relacia => titul.rok.map(|r| r.to_string()),
            },
            co,
        };
        let [predosly, dalsi] = stiahnuti_susedia(&ulohy, u);
        Ok(Dielo { predosly, dalsi, ..self.dielo(popis, Zdroj::Subor(subor), Arc::default(), hlas) })
    }

    pub(super) fn dielo(&self, p: Popis, zdroj: Zdroj, zrus: Arc<AtomicBool>, hlas: &Hlas) -> Dielo {
        Dielo {
            co: None,
            nazov: p.nazov,
            podnazov: p.podnazov,
            od_ms: self.odkial(&p.co),
            zdroj,
            jazyky: self.nastavenia.jazyky.clone(),
            titulky: self.nastavenia.titulky_kedy,
            na_hdr: self.nastavenia.hdr_obrazovka,
            predosly: None,
            dalsi: None,
            uvod: None,
            zaver: None,
            po_konci: None,
            po_chybe: None,
            hudba: None,
            pozeranie: Pozeranie { co: p.co, hlas: hlas.clone(), zrus, titulky: None },
            priprav: None,
        }
    }

    /// Kde pokračovať: novšie z presného miesta na tomto počítači a zo spoločného stavu titulu.
    fn odkial(&self, co: &Polozka) -> u64 {
        let od_zaciatku = co.cast_ms.map_or(0, |c| c.0);
        let nase = self.miesta.miesto(&co.kluc);
        let Some(r) = &co.titul else { return nase.map_or(od_zaciatku, |m| m.poloha_ms) };
        match (nase, self.tituly_stav.rozpozerane(r)) {
            (Some(m), Some(s)) if m.kedy >= s.zmenene => m.poloha_ms,
            (_, Some(s)) => od_zaciatku + (s.podiel * f64::from(s.dlzka.unwrap_or(0)) * 1000.0) as u64,
            // medzitým pozreté alebo zrušené
            (_, None) => od_zaciatku,
        }
    }

    /// Kľúče z Histórie od naposledy pozeraného: `f…` filmy, `s…` seriály, `x…` stanice.
    pub(super) fn historia(&self, druh: char) -> Vec<String> {
        let v = self.historia.najnovsie(&self.predpona_uctu()).into_iter();
        v.filter(|k| k.starts_with(druh)).map(String::from).collect()
    }

    /// Miesta ani označenie Pozreté sa tým nemenia.
    pub(super) fn vymaz_historiu(&mut self) {
        self.historia.zabudni(&self.predpona_uctu());
    }

    pub(crate) fn zapis_miesto(&mut self, k: &KdeSom) {
        // prehrávanie v editore strihu
        if k.co.kluc.is_empty() {
            return;
        }
        let mut teraz = self.teraz();
        let (od, po) = k.co.cast_ms.unwrap_or((0, k.trvanie_ms.unwrap_or(0)));
        let pozrel = match k.co.zive_od {
            Some(od) => u64::try_from((teraz - od) * 1000).unwrap_or(0),
            None => k.poloha_ms.saturating_sub(od),
        };
        if let Some(h) = k.co.historia.as_ref().filter(|_| pozrel >= NAJMENEJ_MS) {
            let nedavno = self.historia.miesto(h).is_some_and(|m| teraz - m.kedy < HISTORIA_KAZDYCH_S);
            if k.chvila == Chvila::Stoji || !nedavno {
                self.historia.zmen(h, Some(Miesto { poloha_ms: 0, kedy: teraz }));
                self.zmena = true;
            }
        }
        if k.co.zive_od.is_some() {
            return;
        }
        let dlzka = po.saturating_sub(od);
        let podiel = (dlzka > 0).then(|| (pozrel as f64 / dlzka as f64).min(1.0));
        if let (Some(r), Some(podiel)) = (&k.co.titul, podiel) {
            let s = self.tituly_stav.stav(r);
            if podiel >= POZRETE {
                if !s.pozrete || s.rozpozerane.is_some() {
                    self.tituly_stav.oznac(r, Oznacenie::Pozrete, true, teraz);
                    self.obnov_tituly();
                    self.zmena = true;
                }
            } else if pozrel >= NAJMENEJ_MS {
                let nedavno = self
                    .stav_miesta
                    .as_ref()
                    .is_some_and(|(kluc, kedy)| *kluc == k.co.kluc && teraz - kedy < STAV_KAZDYCH_S);
                if k.chvila == Chvila::Stoji || !nedavno {
                    let dlzka_s = u32::try_from(dlzka / 1000).unwrap_or(u32::MAX);
                    self.tituly_stav.rozpozeraj(r, podiel, dlzka_s, teraz);
                    self.stav_miesta = Some((k.co.kluc.clone(), teraz));
                    self.obnov_tituly();
                    self.zmena = true;
                    // presné miesto nesmie byť staršie než stav, ktorý z neho vznikol
                    teraz = self.tituly_stav.rozpozerane(r).map_or(teraz, |x| x.zmenene);
                }
            }
        }
        if podiel.is_some_and(|p| p >= POZRETE) {
            self.miesta.zmen(&k.co.kluc, None);
        } else if pozrel >= NAJMENEJ_MS {
            self.miesta.zmen(&k.co.kluc, Some(Miesto { poloha_ms: k.poloha_ms, kedy: teraz }));
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn diel(id: &str, sezona: u32, cislo: Option<u32>) -> DielXtream {
        DielXtream {
            id: id.into(),
            sezona,
            cislo,
            meno: format!("Názov {id}"),
            pripona: None,
            popis: None,
            obrazok: None,
            datum: None,
            trvanie_s: None,
            hodnotenie: None,
            pridane: None,
        }
    }

    #[test]
    fn susedny_diel_v_poradi_serii() {
        // služba dáva série aj diely v ľubovoľnom poradí
        let v = [
            diel("s1", 0, Some(1)),
            diel("b1", 2, Some(1)),
            diel("a2", 1, Some(2)),
            diel("a2x", 1, Some(2)),
            diel("a1", 1, Some(1)),
            diel("bez", 1, None),
            diel("s2", 0, Some(2)),
        ];
        let id = |id: &str| {
            susedia(7, &v, id)
                .map(|s| s.and_then(|s| Some(s.co.split_once("d7.")?.1.trim_end_matches("\"}").to_string())))
        };
        let ma = |a: Option<&str>, b: Option<&str>| [a.map(String::from), b.map(String::from)];
        assert_eq!(id("a1"), ma(None, Some("a2")));
        assert_eq!(id("a2"), ma(Some("a1"), Some("b1")), "druhé znenie sa preskočí");
        assert_eq!(id("b1"), ma(Some("a2"), None), "za poslednou sériou nejdú špeciály");
        assert_eq!(id("s1"), ma(None, Some("s2")));
        assert_eq!((id("bez"), id("nič")), (ma(None, None), ma(None, None)));
        let [_, dalsi] = susedia(7, &v, "a2");
        let ma = Sused {
            nazov: "2. séria, 1. diel · Názov b1".into(),
            co: r#"{"druh":"diel","kluc":"d7.b1"}"#.into(),
        };
        assert_eq!(dalsi, Some(ma));
    }
}

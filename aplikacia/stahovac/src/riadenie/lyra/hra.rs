//! Skladba alebo rádio pre prehrávač.
//!
//! Skladba je súbor na disku a hrá vždy od začiatku. Susedia a pokračovanie po konci sú odkazy `{"druh":"rad"}`: čo má
//! hrať, sa rozhodne až vtedy, keď si ich prehrávač vypýta, lebo rad sa medzitým mohol zmeniť.

use super::radia::Radio;
use super::tvar::{citaj_kluc, kluc};
use crate::hudba::rad::{Krok, Opakovat, Polozka};
use crate::hudba::radio;
use crate::prehravanie::{Dielo, Sused, Zdroj};
use crate::riadenie::Riadenie;
use crate::riadenie::most::obj;
use orchidea_media::json::Json;
use std::sync::PoisonError;

type Vysledok = Result<Dielo, String>;

/// Odkaz na krok v rade.
fn krok(co: &str) -> String {
    obj(vec![("druh", "rad".into()), ("krok", co.into())]).zapis()
}

fn odkaz(druh: &str, kluc: &str) -> String {
    obj(vec![("druh", druh.into()), ("kluc", kluc.into())]).zapis()
}

impl Riadenie {
    /// `skladba` (na ktorú človek klikol), `rad` (ďalšia, predošlá, po konci, po chybe) alebo `radio`. Prázdna chyba
    /// znamená, že rad sa skončil a niet čo hrať.
    pub(in crate::riadenie) fn lyra_na_prehratie(&mut self, druh: &str, j: &Json) -> Vysledok {
        let text = |k: &str| j.kluc(k).and_then(Json::text).unwrap_or_default();
        if druh == "radio" {
            return self.radio_na_prehratie(&text("kluc"));
        }
        let rad = &mut self.karta_lyry.rad;
        let hra = if druh == "skladba" {
            let id = citaj_kluc(&text("kluc"), 's').ok_or("neznáma skladba")?;
            match rad.hrajuca().filter(|p| p.skladba == id) {
                Some(p) => p,
                // odkaz mimo radu: skladba v ňom je, alebo sa začne nový len s ňou
                None => match rad.polozky().iter().find(|p| p.skladba == id).map(|p| p.k) {
                    Some(k) => rad.pusti(k).ok_or("neznáma skladba")?,
                    None => rad.hraj(&[id], None, None).ok_or("neznáma skladba")?,
                },
            }
        } else {
            let poloha = j.kluc("poloha_ms").and_then(Json::cele_so_znamienkom).unwrap_or(0);
            let k = match text("krok").as_str() {
                "dalsia" => rad.dalsia(),
                "predosla" => rad.predosla(poloha),
                "dohrala" => rad.dohrala(),
                "nejde" => rad.nejde(),
                _ => return Err("neznámy odkaz".into()),
            };
            match (k, rad.hrajuca()) {
                (Krok::Hraj(p), _) | (Krok::OdZaciatku, Some(p)) => p,
                _ => return Err(String::new()),
            }
        };
        self.skladba_na_prehratie(hra)
    }

    /// V prehrávači je odteraz niečo iné ako LÝRA; rad ostáva.
    pub(in crate::riadenie) fn lyra_nehra(&mut self) {
        (self.karta_lyry.hra_radio, self.karta_lyry.hra_skladba) = (None, false);
    }

    fn skladba_na_prehratie(&mut self, mut p: Polozka) -> Vysledok {
        let k = self.hudba.kniznica().0;
        // súbor, ktorý už nie je, sa preskočí hneď; rad si ho označí, preto sa to raz skončí
        let subor = loop {
            match k.skladba(p.skladba).and_then(|i| Some((i, k.subor(i)?))).filter(|s| s.1.is_file()) {
                Some(s) => break s,
                None => match self.karta_lyry.rad.nejde() {
                    Krok::Hraj(d) => p = d,
                    _ => return Err("Súbor sa nenašiel. Bol presunutý alebo zmazaný.".into()),
                },
            }
        };
        let (i, cesta) = subor;
        let s = &k.skladby[i];
        let karta = &mut self.karta_lyry;
        (karta.hra_radio, karta.hra_skladba) = (None, true);
        karta.moje.hrala(p.skladba);
        let mut d = Dielo::zo_suboru(cesta);
        d.nazov.clone_from(&s.udaje().nazov);
        d.podnazov = Some(format!("{} · {}", k.interpret_textom(s), k.albumy[s.album].nazov));
        d.co = Some(odkaz("skladba", &kluc('s', p.skladba)));
        let nazov = |p: Option<Polozka>| {
            let i = p.and_then(|p| k.skladba(p.skladba));
            i.map(|i| k.skladby[i].udaje().nazov.clone()).unwrap_or_default()
        };
        // tlačidlo Predošlá je vždy: aspoň vráti skladbu na začiatok
        let pred = karta.rad.teraz().and_then(|t| t.checked_sub(1)).map(|t| karta.rad.polozky()[t]);
        d.predosly = Some(Sused { nazov: nazov(pred.or(Some(p))), co: krok("predosla") });
        let potom = karta.rad.potom();
        let este = potom.is_some() || karta.rad.opakovat == Opakovat::Vsetko;
        d.dalsi = este.then(|| Sused { nazov: nazov(potom), co: krok("dalsia") });
        d.po_konci = Some(krok("dohrala"));
        d.po_chybe = Some(krok("nejde"));
        // Naposledy hrané za hlásenie o plnom disku pri každej skladbe nestoja
        let _ = self.karta_lyry.moje.uloz();
        self.zmena = true;
        Ok(d)
    }

    fn radio_na_prehratie(&mut self, kluc: &str) -> Vysledok {
        let karta = &mut self.karta_lyry;
        let id = kluc.strip_prefix('r').unwrap_or_default();
        let r = karta.radio(id).ok_or("Rádio už v zozname nie je.")?;
        let (nazov, adresa) = match &r {
            Radio::ZoZoznamu(s) => (s.meno.clone(), s.adresa.clone()),
            Radio::Vlastne(x) => (x.nazov.clone(), x.adresa.clone()),
        };
        // susedia v poradí, v akom sú rádiá na karte; za posledným je prvé
        let radia = karta.radia();
        let i = radia.iter().position(|x| x.id() == id).unwrap_or(0);
        let sused = |i: usize| {
            let x = &radia[i % radia.len()];
            Sused { nazov: x.nazov().into(), co: odkaz("radio", &format!("r{}", x.id())) }
        };
        let (predosly, dalsi) = (sused(i + radia.len() - 1), sused(i + 1));
        drop(radia);
        let mut d = Dielo::zo_suboru(std::path::PathBuf::new());
        (d.nazov, d.predosly, d.dalsi) = (nazov, Some(predosly), Some(dalsi));
        let (sem, zobud) = (karta.nazov_radia.clone(), self.zobud.clone());
        *sem.lock().unwrap_or_else(PoisonError::into_inner) = None;
        let hlas = move |t: Option<&str>| {
            *sem.lock().unwrap_or_else(PoisonError::into_inner) = t.map(String::from);
            zobud();
        };
        d.zdroj = Zdroj::Zive(radio::otvor(adresa, d.pozeranie.zrus.clone(), std::sync::Arc::new(hlas)));
        (karta.hra_radio, karta.hra_skladba) = (Some((id.to_string(), None)), false);
        self.zmena = true;
        Ok(d)
    }
}

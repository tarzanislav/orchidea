//! **Akcie okna PC** (H486): čo urobí klik, dvojklik, ponuka a Enter – zoznamy sekcií (kategórie, stanice, tituly)
//! a volania tej istej logiky riadenia ako na TV (návrh k stiahnutiu, archív, rad sťahovaní, nastavenia, účty,
//! TV program). Formuláre (prihlásenie, voľba nastavení, účet na sťahovanie, meno účtu, potvrdenie) sú obrazovky
//! riadenia (`Obrazovka::Pridanie`, `Zadanie` …) – okno PC ich len inak kreslí a obsluhuje myšou.

use super::{
    Akcia, Fokus, Formular, Historia, KAT_HISTORIA, KAT_OBLUBENE, KAT_VSETKO, KAT_VYSLEDKY, Pohlad,
    PoleTextu, PrikazPonuky, Rol, SekciaPc,
};
use crate::pracovnik::Poziadavka as P;
use crate::pracovnik::{DetailTitulu, Poziadavka, TitulVod};
use crate::riadenie::{Obrazovka, Riadenie, pridanie};
use orchidea_tv::iptv::{AkciaStahovania, DruhVod, StavRelacieArchivu, ZadanyZdroj};
use orchidea_tv::tvprogram::PrikazVolieb;

/// Druh formulára nad oknom podľa obrazovky riadenia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DruhFormulara {
    /// prihlásenie účtu IPTV (`true` = zmena účtu – dá sa zrušiť)
    Prihlasenie(bool),
    /// účet na sťahovanie
    UcetStahovania,
    /// jedna hodnota (voľba nastavení, meno účtu)
    Hodnota,
    /// zoznam volieb (nastavenia TV programu, účty na sťahovanie)
    Zoznam,
    /// potvrdenie odstránenia účtu
    Potvrdenie,
}

impl Riadenie {
    // ------------------------------------------------------------------------- zoznamy sekcií

    /// Kategórie sekcie: (popis, kľúč).
    pub(in crate::riadenie) fn pc_kategorie(&self, s: SekciaPc) -> Vec<(String, String)> {
        let mut v = Vec::new();
        match s {
            SekciaPc::ZivaTv | SekciaPc::Archiv | SekciaPc::TvProgram => {
                let archiv = s == SekciaPc::Archiv;
                v.push((
                    if archiv { "Všetky s archívom" } else { "Všetky stanice" }.into(),
                    KAT_VSETKO.into(),
                ));
                v.push(("Obľúbené".into(), KAT_OBLUBENE.into()));
                if s == SekciaPc::ZivaTv {
                    v.push(("Naposledy pozreté".into(), KAT_HISTORIA.into()));
                }
                // kategórie, ktoré majú aspoň jednu stanicu (jeden prechod staníc – zoznamy majú tisíce položiek)
                let pouzite: std::collections::HashSet<&str> = self
                    .stanice
                    .iter()
                    .filter(|st| !archiv || st.archiv_dni > 0)
                    .filter_map(|st| st.kategorie.first().map(String::as_str))
                    .collect();
                for k in &self.pr().kategorie_stanic {
                    if pouzite.contains(k.id.as_str()) {
                        v.push((k.meno.clone(), k.id.clone()));
                    }
                }
            }
            SekciaPc::Filmy | SekciaPc::Serialy => {
                let filmy = s == SekciaPc::Filmy;
                v.push((if filmy { "Všetky filmy" } else { "Všetky seriály" }.into(), KAT_VSETKO.into()));
                v.push(("Obľúbené".into(), KAT_OBLUBENE.into()));
                v.push(("Naposledy otvorené".into(), KAT_HISTORIA.into()));
                if let Some((q, _)) = s.druh().and_then(|d| self.pr().vysledky.get(&d)) {
                    v.push((format!("Hľadanie: „{q}“"), KAT_VYSLEDKY.into()));
                }
                if let Some(u) = &self.vod_udaje {
                    let k = if filmy { &u.kategorie_filmov } else { &u.kategorie_serialov };
                    v.extend(k.iter().map(|k| (k.meno.clone(), k.id.clone())));
                }
            }
            _ => {}
        }
        v
    }

    fn pc_slova_hladania(&self) -> Vec<String> {
        lyra_iptv::bez_diakritiky(&self.pr().hladat.text()).split_whitespace().map(str::to_string).collect()
    }

    /// Stanice v zozname sekcie (indexy v zozname služby) – hľadanie prehľadá všetky.
    pub(super) fn pc_stanice(&self) -> Vec<usize> {
        let p = self.pr();
        let archiv = p.sekcia == SekciaPc::Archiv;
        let slova = self.pc_slova_hladania();
        let ok = |i: usize| !archiv || self.stanice[i].archiv_dni > 0;
        if !slova.is_empty() {
            return (0..self.stanice.len())
                .filter(|&i| ok(i))
                .filter(|&i| {
                    let m = lyra_iptv::bez_diakritiky(&self.stanice[i].meno);
                    slova.iter().all(|w| m.contains(w.as_str()))
                })
                .collect();
        }
        let poloha = |id: u64| self.stanice.iter().position(|s| s.id == id);
        match p.kategoria() {
            KAT_VSETKO => (0..self.stanice.len()).filter(|&i| ok(i)).collect(),
            KAT_OBLUBENE => {
                self.oblubene.stanice.iter().filter_map(|&id| poloha(id)).filter(|&i| ok(i)).collect()
            }
            KAT_HISTORIA => p
                .historia
                .iter()
                .filter_map(|h| match h {
                    Historia::Stanica(id) => poloha(*id),
                    Historia::Titul(..) => None,
                })
                .collect(),
            k => (0..self.stanice.len())
                .filter(|&i| ok(i) && self.stanice[i].kategorie.first().map(String::as_str) == Some(k))
                .collect(),
        }
    }

    /// Tituly v mriežke sekcie Filmy/Seriály a či sa ešte načítavajú.
    pub(super) fn pc_tituly(&self) -> (Vec<u64>, bool) {
        let p = self.pr();
        let Some(druh) = p.sekcia.druh() else { return (Vec::new(), false) };
        let k = p.kategoria();
        let (ids, nacitava): (Vec<u64>, bool) = match k {
            KAT_HISTORIA => (
                p.historia
                    .iter()
                    .filter_map(|h| match h {
                        Historia::Titul(d, id) if *d == druh && self.tituly.contains_key(&(druh, *id)) => {
                            Some(*id)
                        }
                        _ => None,
                    })
                    .collect(),
                false,
            ),
            KAT_VYSLEDKY => match p.vysledky.get(&druh) {
                Some((_, Some(v))) => (v.clone(), false),
                Some((_, None)) => (Vec::new(), true),
                None => (Vec::new(), false),
            },
            _ => match p.polozky.get(&(druh, k.to_string())) {
                Some(v) => (v.clone(), false),
                None => (Vec::new(), true),
            },
        };
        let slova = if k == KAT_VYSLEDKY { Vec::new() } else { self.pc_slova_hladania() };
        if slova.is_empty() {
            return (ids, nacitava);
        }
        let ids = ids
            .into_iter()
            .filter(|id| {
                self.tituly.get(&(druh, *id)).is_some_and(|t| {
                    let m = lyra_iptv::bez_diakritiky(t.meno());
                    slova.iter().all(|w| m.contains(w.as_str()))
                })
            })
            .collect();
        (ids, nacitava)
    }

    /// Počet položiek zoznamu sekcie (šípky).
    pub(super) fn pc_pocet(&self) -> usize {
        let p = self.pr();
        match (p.sekcia, p.pohlad) {
            (SekciaPc::ZivaTv | SekciaPc::Archiv, Pohlad::Zoznam) => self.pc_stanice().len(),
            (SekciaPc::Filmy | SekciaPc::Serialy, Pohlad::Zoznam) => self.pc_tituly().0.len(),
            (SekciaPc::Navrh, _) => self.navrh.len(),
            (SekciaPc::Stahovanie, _) => self.rad.snimka().len(),
            _ => 0,
        }
    }

    /// Relácie dňa archívu stanice `i` (deň podľa výberu).
    pub(super) fn pc_archiv_dna(&self, i: usize) -> (orchidea_tv::iptv::UdajeArchivu, usize) {
        let s = &self.stanice[i];
        let program = self.archiv.as_ref().filter(|x| x.0 == i).map(|x| x.1.as_slice());
        let v_rade = |k: &str| self.v_navrhu_alebo_rade(k);
        let u = super::super::udaje::udaje_archivu(s, program, self.teraz(), self.pasmo_min, &v_rade);
        let den = self.pr().archiv_den.min(u.dni.len().saturating_sub(1));
        (u, den)
    }

    /// Film je už v návrhu alebo v rade (detail – tlačidlo „V návrhu“).
    pub(super) fn pc_film_v_navrhu(&self, f: &lyra_iptv::FilmXtream) -> bool {
        let Some(u) = &self.ucet else { return false };
        self.v_navrhu_alebo_rade(&lyra_stiahnutie::plan_filmu(&u.prihlasenie(), f).kluc)
    }

    /// Diel je už v návrhu alebo v rade.
    pub(super) fn pc_diel_v_navrhu(&self, serial: &str, d: &lyra_iptv::DielXtream) -> bool {
        let Some(u) = &self.ucet else { return false };
        self.v_navrhu_alebo_rade(&lyra_stiahnutie::plan_dielu(&u.prihlasenie(), serial, d).kluc)
    }

    /// Diely zobrazenej sezóny detailu seriálu.
    pub(super) fn pc_diely(&self) -> Vec<lyra_iptv::DielXtream> {
        let Some((_, _, DetailTitulu::Serial(s))) = &self.detail else { return Vec::new() };
        let sezona = self.pr().sezona.or_else(|| s.serie().first().copied());
        s.diely.iter().filter(|d| Some(d.sezona) == sezona).cloned().collect()
    }

    // ------------------------------------------------------------------------- formuláre

    /// Formulár nad oknom podľa obrazovky riadenia.
    pub(super) fn pc_formular(&self) -> Option<DruhFormulara> {
        match &self.obrazovka {
            Obrazovka::Pridanie(_, zmena) => Some(DruhFormulara::Prihlasenie(*zmena)),
            Obrazovka::PridanieStahovania(..) => Some(DruhFormulara::UcetStahovania),
            Obrazovka::Zadanie(..) => Some(DruhFormulara::Hodnota),
            Obrazovka::VolbyTv(_) | Obrazovka::Ucty(..) => Some(DruhFormulara::Zoznam),
            Obrazovka::Odstranit(..) => Some(DruhFormulara::Potvrdenie),
            _ => None,
        }
    }

    pub(super) fn pc_formular_otvoreny(&self) -> bool {
        self.pc_formular().is_some()
    }

    /// Pred kreslením: polia formulára pre novú obrazovku riadenia; obrazovky TV, ktoré okno PC nepoužíva, preč.
    pub(super) fn pc_priprav(&mut self) {
        while matches!(
            self.obrazovka,
            Obrazovka::Ziva(_)
                | Obrazovka::Detail(_)
                | Obrazovka::Archiv(..)
                | Obrazovka::Stahovanie(_)
                | Obrazovka::TvProgram(_)
                | Obrazovka::Stopy(..)
        ) && !self.spat.is_empty()
        {
            self.spat_obrazovka();
        }
        let meno = self.meno_obrazovky();
        if self.pr().formular.pre == meno {
            return;
        }
        let polia = match &self.obrazovka {
            Obrazovka::Pridanie(..) | Obrazovka::PridanieStahovania(..) => vec![
                PoleTextu::nove("", false).s_najviac(300),
                PoleTextu::nove("", false).s_najviac(120),
                PoleTextu::nove("", true).s_najviac(120),
            ],
            Obrazovka::Zadanie(z, _) => {
                let skryte = z.pole().skryte;
                let text = if skryte { String::new() } else { z.zobrazeny_text() };
                let mut pole = PoleTextu::nove(&text, skryte).s_najviac(260);
                pole.vyber_vsetko();
                vec![pole]
            }
            _ => Vec::new(),
        };
        let fokus = if polia.is_empty() { Fokus::Nic } else { Fokus::Formular(0) };
        let p = self.p();
        p.formular = Formular { pre: meno, polia };
        if fokus != Fokus::Nic || matches!(p.fokus, Fokus::Formular(_)) {
            p.fokus = fokus;
        }
        p.rol.insert(Rol::Formular, 0.0);
    }

    fn pc_tlacidlo_formulara(&mut self, i: usize) {
        if matches!(self.obrazovka, Obrazovka::Chyba(_)) {
            // chyba zoznamu: Skúsiť znova / Zmeniť účet
            match (i, self.ucet.clone()) {
                (0, Some(u)) => {
                    self.obrazovka = Obrazovka::Uvod;
                    self.pracovnik.poziadaj(P::Over(u));
                }
                (0, None) => self.obrazovka = Obrazovka::Pridanie(Box::new(pridanie(self.st)), false),
                _ => self.zmen_ucet(),
            }
            return;
        }
        let Some(f) = self.pc_formular() else { return };
        let polia = self.pr().formular.polia.iter().map(PoleTextu::text).collect::<Vec<_>>();
        let pole = |n: usize| polia.get(n).cloned().unwrap_or_default();
        match (f, i) {
            (DruhFormulara::Prihlasenie(_), 0) => {
                if self.overovany {
                    return;
                }
                // dlhá adresa zoznamu (…/get.php?username=…&password=…) – server, meno a heslo sa vezmú z nej
                if pole(0).contains("username=") && pole(0).contains("password=") {
                    return self.uloz_zdroj(ZadanyZdroj::M3u {
                        adresa: pole(0).trim().to_string(),
                        nazov: String::new(),
                    });
                }
                let z = ZadanyZdroj::Xtream {
                    server: pole(0).trim().to_string(),
                    meno: pole(1).trim().to_string(),
                    heslo: pole(2),
                    nazov: String::new(),
                };
                if pole(0).trim().is_empty() || pole(1).trim().is_empty() || pole(2).is_empty() {
                    return self.hlas("Zadaj adresu servera, meno aj heslo.");
                }
                self.uloz_zdroj(z);
            }
            (DruhFormulara::Prihlasenie(true), _) => {
                self.overovany = false;
                self.spat_obrazovka();
            }
            (DruhFormulara::UcetStahovania, 0) => {
                if self.overovany_stahovania.is_some() {
                    return;
                }
                let Obrazovka::PridanieStahovania(_, kam) = &self.obrazovka else { return };
                let kam = *kam;
                let z = ZadanyZdroj::Xtream {
                    server: pole(0).trim().to_string(),
                    meno: pole(1).trim().to_string(),
                    heslo: pole(2),
                    nazov: String::new(),
                };
                self.uloz_zdroj_stahovania(z, kam);
            }
            (DruhFormulara::UcetStahovania, _) => {
                self.overovany_stahovania = None;
                self.spat_obrazovka();
            }
            (DruhFormulara::Hodnota, 0) => {
                let Obrazovka::Zadanie(_, v) = &self.obrazovka else { return };
                let v = *v;
                let pred = self.meno_obrazovky();
                self.uloz_volbu(v, &pole(0));
                if self.meno_obrazovky() == pred && matches!(self.obrazovka, Obrazovka::Zadanie(..)) {
                    self.hlas("Hodnota sa nedá uložiť – skontroluj ju (návod je pod poľom).");
                }
            }
            (DruhFormulara::Zoznam, _) => match &self.obrazovka {
                Obrazovka::VolbyTv(_) => self.prikaz_volieb_tv(PrikazVolieb::Zavriet),
                Obrazovka::Ucty(_, vyber) => {
                    let v = *vyber;
                    self.prikaz_uctov(PrikazVolieb::Zavriet, v)
                }
                _ => {}
            },
            (DruhFormulara::Potvrdenie, 0) => {
                if let Obrazovka::Odstranit(_, u) = &self.obrazovka {
                    let u = *u;
                    self.odstran_ucet(u);
                }
            }
            (DruhFormulara::Hodnota | DruhFormulara::Potvrdenie, _) => self.spat_obrazovka(),
            (DruhFormulara::Prihlasenie(false), _) => {}
        }
    }

    fn pc_riadok_formulara(&mut self, i: usize) {
        match &self.obrazovka {
            Obrazovka::VolbyTv(_) => self.prikaz_volieb_tv(PrikazVolieb::Zmen(i)),
            Obrazovka::Ucty(_, vyber) => {
                let v = *vyber;
                self.prikaz_uctov(PrikazVolieb::Zmen(i), v);
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------------- akcie

    /// Vykoná akciu prvku (klik, Enter na zameranom).
    pub(super) fn pc_aktivuj(&mut self, a: Akcia) {
        self.zmena = true;
        match a {
            Akcia::Sekcia(s) => self.pc_sekcia(s),
            Akcia::Hladat => self.p().fokus = Fokus::Hladat,
            Akcia::VymazHladanie => {
                let p = self.p();
                p.hladat = PoleTextu::default().s_najviac(80);
                p.fokus = Fokus::Hladat;
                self.pc_hladanie_zmenene();
            }
            Akcia::Obnovit => {
                if self.ucet.is_none() {
                    return;
                }
                self.pracovnik.poziadaj(Poziadavka::ObnovVsetko);
                self.pracovnik.poziadaj(Poziadavka::Stanice);
                self.vod_udaje = None;
                self.vod_caka = false;
                let p = self.p();
                p.polozky.clear();
                p.vyziadane.clear();
                p.program.clear();
                p.program_vyziadany.clear();
                p.tv_poslane.clear();
                self.program_tv.clear();
                self.program_sluzby.clear();
                self.program_tv_znova.clear();
                self.hlas("Zoznamy sa stiahnu zo servera znova.");
            }
            Akcia::Ucet => self.pc_sekcia(SekciaPc::Nastavenia),
            Akcia::Vzhlad => self.dalsi_vzhlad(),
            Akcia::Kategoria(i) => {
                let s = self.pr().sekcia;
                let Some((_, k)) = self.pc_kategorie(s).into_iter().nth(i) else { return };
                if let (Some(d), true) = (s.druh(), k == KAT_OBLUBENE) {
                    // obľúbené sa mohli zmeniť – načítať znova
                    let p = self.p();
                    p.polozky.remove(&(d, k.clone()));
                    p.vyziadane.remove(&(d, k.clone()));
                }
                let p = self.p();
                p.kat.insert(s, k);
                // kategória platí pre celý zoznam – hľadanie sa vymaže
                p.hladat = PoleTextu::default().s_najviac(80);
                p.vyber.remove(&s);
                p.rol.insert(Rol::Obsah, 0.0);
                p.rol.insert(Rol::TvStanice, 0.0);
                p.pohlad = Pohlad::Zoznam;
            }
            Akcia::Polozka(i) => {
                let s = self.pr().sekcia;
                if s == SekciaPc::Stahovanie {
                    let id = self.rad.snimka().get(i).map(|u| u.id);
                    self.p().uloha = id;
                }
                self.p().vyber.insert(s, i);
            }
            Akcia::Spat => {
                self.detail = None;
                self.cakajuci_detail = None;
                let p = self.p();
                p.pohlad = Pohlad::Zoznam;
                p.detail_plagat = None;
                p.detail_ziadost = None;
                p.rol.insert(Rol::Detail, 0.0);
            }
            Akcia::StiahnutTitul => {
                if let Some((_, _, DetailTitulu::Film(f))) = self.detail.clone() {
                    self.zarad_film(&f.film);
                }
            }
            Akcia::Oblubeny => {
                if let Pohlad::Detail(d, id) = self.pr().pohlad {
                    self.pc_prepni_oblubeny_titul(d, id);
                }
            }
            Akcia::Sezona(n) => self.p().sezona = Some(n),
            Akcia::Diel(i) => {
                if let Some(x) = self.pc_diely().get(i) {
                    let id = x.id.clone();
                    let p = self.p();
                    if !p.diely.remove(&id) {
                        p.diely.insert(id);
                    }
                }
            }
            Akcia::StiahnutDiel(i) => {
                let serial = match &self.detail {
                    Some((_, _, DetailTitulu::Serial(s))) => s.serial.clone(),
                    _ => return,
                };
                if let Some(x) = self.pc_diely().get(i).cloned() {
                    self.zarad_diel(&serial, &x);
                }
            }
            Akcia::VybratVsetkyDiely => {
                let ids: Vec<String> = self.pc_diely().into_iter().map(|d| d.id).collect();
                let p = self.p();
                if ids.iter().all(|i| p.diely.contains(i)) {
                    for i in &ids {
                        p.diely.remove(i);
                    }
                } else {
                    p.diely.extend(ids);
                }
            }
            Akcia::StiahnutVybrane => self.pc_stiahni_vybrane(),
            Akcia::Prehrat => {}
            Akcia::OblubenaStanica(i) => {
                if let Some(s) = self.stanice.get(i) {
                    let id = s.id;
                    let ano = !self.oblubene.stanice.contains(&id);
                    self.oblubene.stanica(id, ano);
                    let _ = self.oblubene.uloz(&self.priecinok);
                }
            }
            Akcia::OtvoritArchiv(i) => self.pc_otvor_archiv(i),
            Akcia::Den(d) => {
                let p = self.p();
                p.archiv_den = d;
                p.archiv_vyber = None;
                p.rol.insert(Rol::Detail, 0.0);
            }
            Akcia::StiahnutRelaciu(r) => {
                let Pohlad::Archiv(i) = self.pr().pohlad else { return };
                if i >= self.stanice.len() {
                    return;
                }
                let (u, den) = self.pc_archiv_dna(i);
                let Some(ra) = u.dni.get(den).and_then(|d| d.relacie.get(r)) else { return };
                if ra.stav != StavRelacieArchivu::Dostupna {
                    return;
                }
                let rel = self
                    .archiv
                    .as_ref()
                    .and_then(|a| a.1.iter().find(|x| x.zaciatok == ra.od && x.nazov == ra.nazov).cloned());
                if let Some(rel) = rel {
                    self.stiahni_relaciu(i, &rel);
                }
            }
            Akcia::NavrhVsetko => self.akcia_navrhu(0, AkciaStahovania::StiahnutVsetko),
            Akcia::NavrhStiahnut(i) => self.akcia_navrhu(i + 1, AkciaStahovania::Stiahnut),
            Akcia::NavrhOdobrat(i) => self.akcia_navrhu(i + 1, AkciaStahovania::Odobrat),
            Akcia::NavrhStopy(i) => self.pc_prepni_stopy(i),
            Akcia::Stopa(i, id) => {
                if let Some(s) = self
                    .navrh
                    .get_mut(i)
                    .and_then(|p| p.stopy.as_mut())
                    .and_then(|v| v.iter_mut().find(|x| x.id == id))
                {
                    s.oznacena = !s.oznacena;
                }
                self.uloz_stopy();
            }
            Akcia::CakajucaOdobrat(j) => {
                let n = self.navrh.len();
                self.akcia_navrhu(n + 1 + j, AkciaStahovania::Odobrat);
            }
            Akcia::Uloha(a) => {
                let Some(id) = self.pr().uloha else { return };
                if let Some(i) = self.rad.snimka().iter().position(|u| u.id == id) {
                    self.akcia_stahovania(i, a);
                }
            }
            Akcia::Nastavenie(i) => {
                // výber priečinka, prepínače a obnova hneď; ostatné otvoria formulár (obrazovka riadenia)
                self.nastavenie(i);
            }
            Akcia::Ponuka(j) => {
                let Some(ponuka) = self.p().ponuka.take() else { return };
                if let Some((_, pr)) = ponuka.polozky.into_iter().nth(j) {
                    self.pc_prikaz_ponuky(pr);
                }
            }
            Akcia::Pole(i) => self.p().fokus = Fokus::Formular(i),
            Akcia::Tlacidlo(i) => self.pc_tlacidlo_formulara(i),
            Akcia::Riadok(i) => self.pc_riadok_formulara(i),
            Akcia::ZavrietHlasenie => self.hlasenie = None,
            Akcia::Clona => {}
            Akcia::Relacia(j) => self.p().archiv_vyber = Some(j),
            Akcia::TvDen(d) => {
                self.p().tv_den = d;
                self.pc_tv_na_zaciatok();
            }
            Akcia::TvPas(p) => self.p().tv_skok = Some(p),
            Akcia::TvBunka(st, od) => {
                if let Some(r) = self.pc_relacia_tv(st, od) {
                    self.pc_klik_relacie(st, &r);
                }
            }
            Akcia::Posuvnik(_) | Akcia::StopaPosuvnika(_) => {}
        }
    }

    /// Relácia TV programu na stanici `st` so začiatkom `od`.
    pub(in crate::riadenie) fn pc_relacia_tv(
        &self,
        st: usize,
        od: i64,
    ) -> Option<orchidea_tvprogram::Relacia> {
        let s = self.stanice.get(st)?;
        self.program_tv.get(&format!("x{}", s.id))?.iter().find(|r| r.od == od).cloned()
    }

    /// Prečo sa odvysielaná relácia stiahnuť nedá (`None` = dá sa).
    pub(super) fn pc_dovod_nedostupnosti(
        &self,
        st: usize,
        r: &orchidea_tvprogram::Relacia,
        teraz: i64,
    ) -> Option<String> {
        let s = self.stanice.get(st)?;
        if s.archiv_dni == 0 {
            return Some("Stanica nemá archív, relácia sa stiahnuť nedá".into());
        }
        (r.od < teraz - i64::from(s.archiv_dni) * 86_400)
            .then(|| format!("Už nie je v archíve stanice (uchováva {} dní)", s.archiv_dni))
    }

    /// Klik na reláciu: odvysielaná ide do frontu „Na stiahnutie“ (sťahuje sa, až keď to používateľ povie), budúca
    /// alebo bežiaca sa označí; druhý klik ju odoberie.
    pub(in crate::riadenie) fn pc_klik_relacie(&mut self, st: usize, r: &orchidea_tvprogram::Relacia) {
        let teraz = self.teraz();
        if r.do_ <= teraz {
            let kluc = self.stanice.get(st).map(|s| format!("archiv:{}:{}", s.id, r.od));
            if let Some(i) = self.navrh.iter().position(|p| Some(p.zaznam.kluc()) == kluc) {
                self.akcia_navrhu(i + 1, AkciaStahovania::Odobrat);
                self.hlas(format!("{} – odobraté z Na stiahnutie.", r.nazov));
            } else if self.pc_relacia_do_navrhu(st, r).is_some() {
                self.obnov_stahovanie();
                self.dopln_sondy();
                self.hlas(format!("{} – pridané do Na stiahnutie.", r.nazov));
            }
            return;
        }
        let Some(s) = self.stanice.get(st) else { return };
        if s.archiv_dni == 0 {
            return self.hlas(format!("{} nemá archív, reláciu sa nedá stiahnuť.", s.meno));
        }
        let meno = s.meno.clone();
        let pred = self.oznacene.clone();
        if self.oznacene.prepni(r, Some(&meno)) {
            self.hlas(format!("{} – označené. Po odvysielaní ju nájdeš v časti Na stiahnutie.", r.nazov));
        }
        self.po_zmene_oznacenych(&pred);
    }

    /// Odvysielaná relácia do návrhu (s názvom, sériou a TMDB z programu); vráti jej poradie v návrhu.
    fn pc_relacia_do_navrhu(&mut self, st: usize, r: &orchidea_tvprogram::Relacia) -> Option<usize> {
        let teraz = self.teraz();
        if let Some(d) = self.pc_dovod_nedostupnosti(st, r, teraz) {
            self.hlas(format!("{}: {d}.", r.nazov));
            return None;
        }
        let s = self.stanice.get(st)?;
        let (kluc, meno) = (format!("archiv:{}:{}", s.id, r.od), s.meno.clone());
        if self.rad.obsahuje(&kluc) {
            self.hlas(format!("{} už je v časti Sťahovanie.", r.nazov));
            return None;
        }
        let kde = |x: &Riadenie| x.navrh.iter().position(|p| p.zaznam.kluc() == kluc);
        if kde(self).is_none() {
            let pred = self.oznacene.clone();
            if !self.oznacene.je_oznacena(&r.stanica, r.od) {
                self.oznacene.prepni(r, Some(&meno));
            }
            self.po_zmene_oznacenych(&pred);
        }
        let i = kde(self);
        if i.is_none() {
            // plán sa nepodaril (dôvod už je v hlásení) – označenie by inak ostalo visieť
            self.odznac_kluc(&kluc);
        }
        i
    }

    /// Stiahne odvysielanú reláciu hneď (všetky stopy).
    pub(in crate::riadenie) fn pc_stiahni_relaciu_tv(&mut self, st: usize, r: &orchidea_tvprogram::Relacia) {
        let Some(i) = self.pc_relacia_do_navrhu(st, r) else { return };
        self.stiahni_z_navrhu(&[i]);
        self.obnov_stahovanie();
        let s = &self.stanice[st];
        if self.rad.obsahuje(&format!("archiv:{}:{}", s.id, r.od)) {
            self.hlas(format!("Sťahujem: {} – priebeh je v časti Sťahovanie.", r.nazov));
        }
    }

    /// Kontextová ponuka relácie TV programu.
    pub(super) fn pc_ponuka_relacie(&self, st: usize, od: i64) -> Vec<(String, PrikazPonuky)> {
        let (Some(r), Some(s)) = (self.pc_relacia_tv(st, od), self.stanice.get(st)) else {
            return Vec::new();
        };
        let mut v = Vec::new();
        let teraz = self.teraz();
        let v_rade = self.rad.obsahuje(&format!("archiv:{}:{od}", s.id));
        if r.do_ <= teraz && !v_rade && self.pc_dovod_nedostupnosti(st, &r, teraz).is_none() {
            v.push(("Stiahnuť".into(), PrikazPonuky::TvStiahnut(st, od)));
            v.push(("Vybrať stopy a stiahnuť …".into(), PrikazPonuky::TvStopy(st, od)));
        }
        if s.archiv_dni > 0 {
            v.push(("Otvoriť archív stanice".into(), PrikazPonuky::Archiv(st)));
        }
        v.push(("Kopírovať názov".into(), PrikazPonuky::Kopirovat(r.nazov)));
        v
    }

    /// TV program: dnes na „práve beží“, iný deň na večer.
    pub(super) fn pc_tv_na_zaciatok(&mut self) {
        use super::kreslenie::program::{PAS_TERAZ, PAS_VECER};
        let p = self.p();
        p.tv_skok = Some(if p.tv_den == 0 { PAS_TERAZ } else { PAS_VECER });
    }

    fn pc_sekcia(&mut self, s: SekciaPc) {
        let p = self.p();
        let ista = p.sekcia == s;
        p.sekcia = s;
        p.pohlad = Pohlad::Zoznam;
        p.ponuka = None;
        if !ista {
            p.hladat = PoleTextu::default().s_najviac(80);
            p.rol.insert(Rol::Obsah, 0.0);
            p.fokus = Fokus::Nic;
        }
        self.detail = None;
        self.cakajuci_detail = None;
        let p = self.p();
        p.detail_ziadost = None;
        if s == SekciaPc::Navrh {
            // H476b: nové výbery z Večernice
            self.skontroluj_vecernicu();
        }
        if s == SekciaPc::TvProgram && !ista {
            if !self.oblubene.stanice.is_empty() {
                // tisíce staníc služby človek nepozerá – TV program sa otvorí na obľúbených
                self.p().kat.entry(s).or_insert_with(|| KAT_OBLUBENE.to_string());
            }
            self.pc_tv_na_zaciatok();
        }
    }

    /// Hľadanie sa zmenilo (písanie): zoznam sa filtruje hneď, výber a posun od začiatku.
    pub(super) fn pc_hladanie_zmenene(&mut self) {
        let p = self.p();
        let s = p.sekcia;
        p.vyber.remove(&s);
        p.rol.insert(Rol::Obsah, 0.0);
        p.pohlad = Pohlad::Zoznam;
        p.rol.insert(Rol::TvStanice, 0.0);
        if !s.ma_kategorie() {
            // hľadanie mimo zoznamov (Sťahovanie, Nastavenia) – prejde do Živej TV
            if !p.hladat.je_prazdne() {
                p.sekcia = SekciaPc::ZivaTv;
            }
        }
        self.zmena = true;
    }

    /// Enter v poli Hľadať: filmy a seriály sa hľadajú aj na serveri (výsledky ako kategória).
    pub(super) fn pc_hladaj_na_serveri(&mut self) {
        let p = self.p();
        let t = p.hladat.text().trim().to_string();
        p.fokus = Fokus::Nic;
        let Some(d) = p.sekcia.druh() else {
            // stanice: prvý výsledok sa vyberie
            if self.pc_pocet() > 0 {
                let p = self.p();
                p.vyber.insert(p.sekcia, 0);
            }
            return;
        };
        if t.is_empty() {
            return;
        }
        let p = self.p();
        p.vysledky.insert(d, (t.clone(), None));
        p.kat.insert(p.sekcia, KAT_VYSLEDKY.into());
        p.hladat = PoleTextu::default().s_najviac(80);
        p.rol.insert(Rol::Obsah, 0.0);
        self.pracovnik.poziadaj(Poziadavka::Hladaj(d, t));
    }

    /// Dvojklik alebo Enter na položke: stanica → archív, titul → detail, návrh → stopy, hotové → priečinok.
    pub(super) fn pc_otvor(&mut self, i: usize) {
        self.zmena = true;
        let s = self.pr().sekcia;
        self.p().vyber.insert(s, i);
        match s {
            SekciaPc::ZivaTv | SekciaPc::Archiv => {
                let Some(&st) = self.pc_stanice().get(i) else { return };
                let s = &self.stanice[st];
                if s.archiv_dni > 0 {
                    self.pc_otvor_archiv(st);
                } else {
                    let t = format!(
                        "{} – živé vysielanie prehrá až komplexný prehrávač (príde neskôr); stanica nemá archív.",
                        s.meno
                    );
                    let id = s.id;
                    self.p().pridaj_historiu(Historia::Stanica(id));
                    self.hlas(t);
                }
            }
            SekciaPc::Filmy | SekciaPc::Serialy => {
                let Some(d) = s.druh() else { return };
                if let Some(&id) = self.pc_tituly().0.get(i) {
                    self.pc_otvor_detail(d, id);
                }
            }
            SekciaPc::Navrh => self.pc_prepni_stopy(i),
            SekciaPc::Stahovanie => {
                if let Some(u) = self.rad.snimka().get(i) {
                    self.p().uloha = Some(u.id);
                    if u.stav == crate::rad::StavUlohy::Hotova {
                        self.akcia_stahovania(i, AkciaStahovania::OtvoritPriecinok);
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn pc_otvor_detail(&mut self, d: DruhVod, id: u64) {
        self.detail = None;
        self.cakajuci_detail = Some((d, id));
        self.pracovnik.poziadaj(Poziadavka::Detail(d, id));
        let p = self.p();
        p.pohlad = Pohlad::Detail(d, id);
        p.detail_plagat = None;
        p.detail_ziadost = None;
        p.sezona = None;
        p.diely.clear();
        p.rol.insert(Rol::Detail, 0.0);
        p.ponuka = None;
        p.pridaj_historiu(Historia::Titul(d, id));
    }

    pub(super) fn pc_otvor_archiv(&mut self, i: usize) {
        let Some(s) = self.stanice.get(i) else { return };
        let id = s.id;
        if s.archiv_dni == 0 {
            return self.hlas(format!("{} nemá archív.", s.meno));
        }
        if self.archiv.as_ref().is_none_or(|a| a.0 != i) {
            self.archiv = None;
            self.pracovnik.poziadaj(Poziadavka::CelyProgram(i, id));
        }
        let p = self.p();
        p.pohlad = Pohlad::Archiv(i);
        p.archiv_den = 0;
        p.archiv_vyber = None;
        p.rol.insert(Rol::Detail, 0.0);
        p.ponuka = None;
        p.pridaj_historiu(Historia::Stanica(id));
    }

    fn pc_prepni_oblubeny_titul(&mut self, d: DruhVod, id: u64) {
        let ano = !self.oblubene.tituly.contains(&(d, id));
        self.oblubene.titul(d, id, ano);
        let _ = self.oblubene.uloz(&self.priecinok);
        let p = self.p();
        p.polozky.remove(&(d, KAT_OBLUBENE.to_string()));
        p.vyziadane.remove(&(d, KAT_OBLUBENE.to_string()));
    }

    fn pc_prepni_stopy(&mut self, i: usize) {
        let Some(k) = self.navrh.get(i).map(|p| p.zaznam.kluc()) else { return };
        if self.pr().stopy_otvorene.as_deref() == Some(k.as_str()) {
            self.p().stopy_otvorene = None;
        } else {
            self.p().stopy_otvorene = Some(k);
            self.spusti_sondu(i);
        }
    }

    fn pc_stiahni_vybrane(&mut self) {
        let Some((_, _, DetailTitulu::Serial(s))) = self.detail.clone() else { return };
        let vybrane: Vec<_> = s.diely.iter().filter(|d| self.pr().diely.contains(&d.id)).cloned().collect();
        if vybrane.is_empty() {
            return;
        }
        let mut pridane = 0;
        for x in &vybrane {
            pridane += usize::from(self.zarad_diel_ticho(&s.serial, x));
        }
        self.p().diely.clear();
        self.hlas(format!(
            "Do návrhu k stiahnutiu pridaných {pridane} z {} dielov – stiahneš ich v časti Na stiahnutie.",
            vybrane.len()
        ));
    }

    /// Položky kontextovej ponuky položky `i` zoznamu sekcie.
    pub(super) fn pc_ponuka_pre(&self, i: usize) -> Vec<(String, PrikazPonuky)> {
        let mut v = Vec::new();
        match self.pr().sekcia {
            SekciaPc::ZivaTv | SekciaPc::Archiv => {
                let Some(&st) = self.pc_stanice().get(i) else { return v };
                let s = &self.stanice[st];
                if s.archiv_dni > 0 {
                    v.push(("Otvoriť archív".into(), PrikazPonuky::Archiv(st)));
                }
                let ob = self.oblubene.stanice.contains(&s.id);
                v.push((
                    if ob { "Odobrať z obľúbených" } else { "Pridať do obľúbených" }.into(),
                    PrikazPonuky::Oblubene(st),
                ));
                v.push(("Kopírovať názov".into(), PrikazPonuky::Kopirovat(s.meno.clone())));
            }
            SekciaPc::Filmy | SekciaPc::Serialy => {
                let Some(d) = self.pr().sekcia.druh() else { return v };
                let Some(&id) = self.pc_tituly().0.get(i) else { return v };
                v.push(("Otvoriť detail".into(), PrikazPonuky::Detail(i)));
                v.push((
                    if d == DruhVod::Filmy { "Stiahnuť" } else { "Stiahnuť diely …" }.into(),
                    PrikazPonuky::Stiahnut(i),
                ));
                let ob = self.oblubene.tituly.contains(&(d, id));
                v.push((
                    if ob { "Odobrať z obľúbených" } else { "Pridať do obľúbených" }.into(),
                    PrikazPonuky::Oblubene(i),
                ));
                if let Some(t) = self.tituly.get(&(d, id)) {
                    v.push(("Kopírovať názov".into(), PrikazPonuky::Kopirovat(t.meno().to_string())));
                }
            }
            SekciaPc::Navrh => {
                let Some(p) = self.navrh.get(i) else { return v };
                v.push(("Stiahnuť teraz".into(), PrikazPonuky::NavrhStiahnut(i)));
                v.push(("Odobrať z návrhu".into(), PrikazPonuky::NavrhOdobrat(i)));
                v.push(("Kopírovať názov".into(), PrikazPonuky::Kopirovat(p.nazov.clone())));
            }
            SekciaPc::Stahovanie => {
                let Some(u) = self.rad.snimka().get(i).cloned() else { return v };
                for a in super::super::udaje::polozka_stahovania(&u).akcie {
                    v.push((nazov_akcie(a).into(), PrikazPonuky::Uloha(i, a)));
                }
                v.push(("Kopírovať názov".into(), PrikazPonuky::Kopirovat(u.nazov.clone())));
            }
            _ => {}
        }
        v
    }

    fn pc_prikaz_ponuky(&mut self, p: PrikazPonuky) {
        match p {
            PrikazPonuky::Detail(i) => self.pc_otvor(i),
            PrikazPonuky::Stiahnut(i) => {
                let Some(d) = self.pr().sekcia.druh() else { return };
                let Some(&id) = self.pc_tituly().0.get(i) else { return };
                match self.tituly.get(&(d, id)).cloned() {
                    Some(TitulVod::Film(f)) => {
                        self.zarad_film(&f);
                    }
                    _ => self.pc_otvor_detail(d, id),
                }
            }
            PrikazPonuky::Kopirovat(t) => self.ziadost = Some(crate::riadenie::ZiadostOkna::Kopiruj(t)),
            PrikazPonuky::Oblubene(i) => match self.pr().sekcia.druh() {
                Some(d) => {
                    if let Some(&id) = self.pc_tituly().0.get(i) {
                        self.pc_prepni_oblubeny_titul(d, id);
                    }
                }
                None => self.pc_aktivuj(Akcia::OblubenaStanica(i)),
            },
            PrikazPonuky::Archiv(i) => self.pc_otvor_archiv(i),
            PrikazPonuky::TvStiahnut(st, od) => {
                if let Some(r) = self.pc_relacia_tv(st, od) {
                    self.pc_stiahni_relaciu_tv(st, &r);
                }
            }
            PrikazPonuky::TvStopy(st, od) => {
                if let Some(r) = self.pc_relacia_tv(st, od)
                    && let Some(i) = self.pc_relacia_do_navrhu(st, &r)
                {
                    self.obnov_stahovanie();
                    self.pc_sekcia(SekciaPc::Navrh);
                    self.pc_aktivuj(Akcia::NavrhStopy(i));
                }
            }
            PrikazPonuky::Uloha(i, a) => self.akcia_stahovania(i, a),
            PrikazPonuky::NavrhStiahnut(i) => self.pc_aktivuj(Akcia::NavrhStiahnut(i)),
            PrikazPonuky::NavrhOdobrat(i) => self.pc_aktivuj(Akcia::NavrhOdobrat(i)),
        }
    }
}

/// Názov akcie sťahovania (tlačidlá a ponuka).
pub(super) fn nazov_akcie(a: AkciaStahovania) -> &'static str {
    match a {
        AkciaStahovania::Pozastavit => "Pozastaviť",
        AkciaStahovania::Pokracovat => "Pokračovať",
        AkciaStahovania::Zrusit => "Zrušiť",
        AkciaStahovania::Odobrat => "Odobrať zo zoznamu",
        AkciaStahovania::OtvoritPriecinok => "Otvoriť priečinok",
        AkciaStahovania::Stiahnut => "Stiahnuť",
        AkciaStahovania::StiahnutVsetko => "Stiahnuť všetko",
        AkciaStahovania::Stopy => "Stopy",
    }
}

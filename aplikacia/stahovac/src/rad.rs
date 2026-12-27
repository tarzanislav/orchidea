//! **Rad sťahovaní** (H469) – vlákno na pozadí, ktoré sťahuje **po jednom** (jedno spojenie prúdu na účet,
//! nikdy dva prúdy naraz): film, diel, celá séria diel po dieli, relácia z archívu. Okno pridáva úlohy, pozastavuje,
//! pokračuje, ruší a číta snímku radu ([`Rad::snimka`]) na obrazovku Sťahovanie.
//!
//! - **Pozastaviť** zastaví sťahovanie (stav pokračovania ostane vedľa súboru) a pustí na rad ďalšiu úlohu;
//!   **Pokračovať** ju vráti na začiatok radu – `lyra_stiahnutie::stiahni` nadviaže, kde prestalo.
//! - Každá úloha je medzi rozpracovanými ([`crate::rozpracovane`] – bez adries a hesiel), kým nie je hotová alebo
//!   zrušená; po novom spustení sa rozpracované ukážu ako pozastavené (na pokračovanie).
//! - **Chladné:** vlákno spí na `Condvar`, kým nemá úlohu; pokrok zobudí okno najviac 2× za sekundu.
//! - Riadok denníka po každom behu je len štruktúra (`dennik` – bez názvu a adresy).

use crate::rozpracovane::{self, Rozpracovane};
use crate::siet::SietOrchidea;
use lyra_stiahnutie::{
    ChybaStiahnutia, DruhChyby, Hotove, PlanStiahnutia, StavStopy, Udalost, VolbyKapitol, VolbyPrebalenia,
    VolbyStahovania, VyberStop,
};
use orchidea_media::DruhStopy;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Najkratší odstup zobudení okna pri pokroku (2× za sekundu).
pub const ODSTUP_POKROKU: Duration = Duration::from_millis(500);

/// Funkcia, ktorá stiahne plán (skutočná ide cez [`SietOrchidea`]; skúšky môžu dať vlastnú).
pub type Stahovac = Box<
    dyn FnMut(
            &PlanStiahnutia,
            &Path,
            &VolbyStahovania,
            &AtomicBool,
            &mut dyn FnMut(&Udalost),
        ) -> Result<Hotove, ChybaStiahnutia>
        + Send,
>;

/// Sťahovač cez sieť aplikácie.
pub fn stahovac_siete() -> Stahovac {
    let mut siet = SietOrchidea::nova();
    Box::new(move |plan, priecinok, volby, zrus, udalost| {
        let pauza = AtomicBool::new(false);
        lyra_stiahnutie::stiahni(&mut siet, plan, priecinok, volby, zrus, &pauza, udalost)
    })
}

/// Stav úlohy.
#[derive(Debug, Clone, PartialEq)]
pub enum StavUlohy {
    Caka,
    Bezi,
    Pozastavena,
    Hotova,
    /// chyba (text pre človeka)
    Chyba(String),
}

/// Pokrok bežiacej úlohy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pokrok {
    pub bajtov: u64,
    pub celkom: Option<u64>,
    pub segment: u64,
    pub segmentov: Option<u64>,
    pub rychlost_bps: u64,
}

impl Pokrok {
    /// Podiel 0–1 (veľkosť, inak segmenty HLS).
    pub fn podiel(&self) -> Option<f32> {
        match (self.celkom, self.segmentov) {
            (Some(c), _) if c > 0 => Some((self.bajtov.min(c) as f64 / c as f64) as f32),
            (_, Some(n)) if n > 0 => Some((self.segment.min(n) as f64 / n as f64) as f32),
            _ => None,
        }
    }
}

/// Hotový súbor: cesta, dĺžka a jazyky zapísaných stôp.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HotovySubor {
    pub subor: PathBuf,
    pub trvanie_s: u64,
    pub zvuk: Vec<String>,
    pub titulky: Vec<String>,
    /// stopy, ktoré sa nedali zapísať (počet)
    pub preskocenych: usize,
}

/// **H473:** voľby jednej úlohy – výber stôp z návrhu k stiahnutiu a kapitoly (diely seriálov bez automatických
/// kapitol – pravidlo Universum).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VolbyUlohy {
    pub vyber: VyberStop,
    /// `Some(false)` = bez automatických kapitol, `None` = podľa nastavení
    pub kapitoly: Option<bool>,
}

/// Úloha v rade.
#[derive(Debug, Clone)]
pub struct Uloha {
    pub id: u64,
    pub nazov: String,
    pub plan: PlanStiahnutia,
    pub zaznam: Rozpracovane,
    pub stav: StavUlohy,
    pub pokrok: Pokrok,
    pub hotovy: Option<HotovySubor>,
    /// H473: výber stôp a kapitoly
    pub volby: VolbyUlohy,
}

impl Uloha {
    /// Stály kľúč (rovnaký ako plán a rozpracované).
    pub fn kluc(&self) -> &str {
        &self.plan.kluc
    }

    /// Cesta k výslednému súboru.
    pub fn subor(&self) -> PathBuf {
        match &self.hotovy {
            Some(h) => h.subor.clone(),
            None => self.zaznam.priecinok.join(&self.plan.meno_suboru),
        }
    }
}

#[derive(Default)]
struct Spolocne {
    ulohy: Vec<Uloha>,
    dalsie_id: u64,
    /// id bežiacej úlohy a čo s ňou po zastavení (`true` = pozastaviť, `false` = zrušiť)
    bezi: Option<u64>,
    po_zastaveni: Option<bool>,
    volby: VolbyStahovania,
    koniec: bool,
}

/// Rad sťahovaní.
pub struct Rad {
    spolocne: Arc<(Mutex<Spolocne>, Condvar)>,
    zrus: Arc<AtomicBool>,
    priecinok_aplikacie: PathBuf,
}

impl std::fmt::Debug for Rad {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Rad")
    }
}

fn hotovy_subor(h: &Hotove) -> HotovySubor {
    let jazyky = |d: DruhStopy| -> Vec<String> {
        h.stopy
            .iter()
            .filter(|s| s.druh == d && matches!(s.stav, StavStopy::Zapisana { .. }))
            .map(|s| s.jazyk.clone().unwrap_or_else(|| "?".into()))
            .collect()
    };
    HotovySubor {
        subor: h.subor.clone(),
        trvanie_s: (h.trvanie_ms.max(0) / 1000) as u64,
        zvuk: jazyky(DruhStopy::Zvuk),
        titulky: jazyky(DruhStopy::Titulky),
        preskocenych: h.stopy.iter().filter(|s| matches!(s.stav, StavStopy::Preskocena(_))).count(),
    }
}

impl Rad {
    /// Spustí vlákno radu. `priecinok_aplikacie` – rozpracované a denník; `pasmo_min` – čas v denníku.
    pub fn spusti(
        priecinok_aplikacie: &Path,
        mut stahovac: Stahovac,
        hodiny: fn() -> i64,
        pasmo_min: i32,
        zobud: crate::pracovnik::Zobud,
    ) -> Rad {
        let spolocne: Arc<(Mutex<Spolocne>, Condvar)> = Arc::default();
        let zrus = Arc::new(AtomicBool::new(false));
        let (s, z, app) = (spolocne.clone(), zrus.clone(), priecinok_aplikacie.to_path_buf());
        std::thread::Builder::new()
            .name("stahovanie".into())
            .spawn(move || {
                loop {
                    // ďalšia čakajúca úloha
                    let (uloha, volby) = {
                        let (m, cv) = &*s;
                        let mut q = m.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            if q.koniec {
                                return;
                            }
                            if let Some(i) = q.ulohy.iter().position(|u| u.stav == StavUlohy::Caka) {
                                q.ulohy[i].stav = StavUlohy::Bezi;
                                q.ulohy[i].pokrok = Pokrok::default();
                                q.bezi = Some(q.ulohy[i].id);
                                q.po_zastaveni = None;
                                let mut v = q.volby.clone();
                                // H473: výber stôp a kapitoly úlohy
                                v.prebalenie.vyber = q.ulohy[i].volby.vyber.clone();
                                if let Some(k) = q.ulohy[i].volby.kapitoly {
                                    v.prebalenie.kapitoly.automaticke &= k;
                                }
                                break (q.ulohy[i].clone(), v);
                            }
                            q = cv.wait(q).unwrap_or_else(|e| e.into_inner());
                        }
                    };
                    z.store(false, Ordering::SeqCst);
                    zobud();
                    let priecinok = uloha.zaznam.priecinok.clone();
                    let vysledok = match std::fs::create_dir_all(&priecinok) {
                        Err(e) => Err(format!("Priečinok sa nedá vytvoriť ({e}). Zmeň ho v Nastaveniach.")),
                        Ok(()) => {
                            let mut posledne = Instant::now() - ODSTUP_POKROKU;
                            let r = stahovac(&uloha.plan, &priecinok, &volby, &z, &mut |u| {
                                let Udalost::Pokrok { bajtov, celkom, segment, segmentov, rychlost_bps } = *u
                                else {
                                    return;
                                };
                                let p = Pokrok { bajtov, celkom, segment, segmentov, rychlost_bps };
                                {
                                    let mut q = s.0.lock().unwrap_or_else(|e| e.into_inner());
                                    if let Some(x) = q.ulohy.iter_mut().find(|x| x.id == uloha.id) {
                                        x.pokrok = p;
                                    }
                                }
                                if posledne.elapsed() >= ODSTUP_POKROKU {
                                    posledne = Instant::now();
                                    zobud();
                                }
                            });
                            let zhrnutie = match &r {
                                Ok(h) => &h.zhrnutie,
                                Err(e) => &e.zhrnutie,
                            };
                            let _ = crate::dennik::zapis(&app, zhrnutie, hodiny(), pasmo_min);
                            Ok(r)
                        }
                    };
                    let mut q = s.0.lock().unwrap_or_else(|e| e.into_inner());
                    let po = q.po_zastaveni.take();
                    q.bezi = None;
                    let Some(i) = q.ulohy.iter().position(|x| x.id == uloha.id) else { continue };
                    match vysledok {
                        Ok(Ok(h)) => {
                            let _ = rozpracovane::odober(&app, uloha.kluc());
                            q.ulohy[i].stav = StavUlohy::Hotova;
                            q.ulohy[i].hotovy = Some(hotovy_subor(&h));
                        }
                        Ok(Err(e)) if e.druh == DruhChyby::Zrusene => match po {
                            Some(false) => {
                                let _ = rozpracovane::odober(&app, uloha.kluc());
                                q.ulohy.remove(i);
                            }
                            _ => q.ulohy[i].stav = StavUlohy::Pozastavena,
                        },
                        Ok(Err(e)) if e.druh == DruhChyby::Existuje => {
                            let _ = rozpracovane::odober(&app, uloha.kluc());
                            q.ulohy[i].stav = StavUlohy::Chyba(
                                "Súbor s týmto menom už existuje – nič sa nesťahovalo. Presuň ho alebo zmaž a skús znova."
                                    .into(),
                            );
                        }
                        Ok(Err(e)) => {
                            q.ulohy[i].stav = StavUlohy::Chyba(format!(
                                "{} Stiahnutá časť ostala – Pokračovať skúsi znova.",
                                crate::rozhranie::text_chyby_stiahnutia(&e)
                            ))
                        }
                        Err(t) => q.ulohy[i].stav = StavUlohy::Chyba(t),
                    }
                    drop(q);
                    zobud();
                }
            })
            .ok();
        Rad { spolocne, zrus, priecinok_aplikacie: priecinok_aplikacie.to_path_buf() }
    }

    fn zamok(&self) -> std::sync::MutexGuard<'_, Spolocne> {
        self.spolocne.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Voľby sťahovania (preferované jazyky) pre ďalšie úlohy.
    pub fn nastav_jazyky(&self, jazyky: &[String]) {
        self.nastav_prebalenie(jazyky, true, 5);
    }

    /// **H473:** preferované jazyky dabingu a automatické kapitoly (každých `kazdych_min` minút).
    pub fn nastav_prebalenie(&self, jazyky: &[String], kapitoly: bool, kazdych_min: u32) {
        self.zamok().volby = VolbyStahovania {
            prebalenie: VolbyPrebalenia {
                preferovane_jazyky: jazyky.to_vec(),
                kapitoly: VolbyKapitol {
                    automaticke: kapitoly,
                    kazdych_min: kazdych_min.clamp(1, 240),
                    ..VolbyKapitol::default()
                },
                ..VolbyPrebalenia::default()
            },
            ..VolbyStahovania::default()
        };
    }

    /// Skúšky: voľby sťahovania celé (napr. kratšie pauzy).
    pub fn nastav_volby(&self, v: VolbyStahovania) {
        self.zamok().volby = v;
    }

    /// Je úloha s týmto kľúčom v rade (nie chybná)?
    pub fn obsahuje(&self, kluc: &str) -> bool {
        self.zamok().ulohy.iter().any(|u| u.kluc() == kluc && !matches!(u.stav, StavUlohy::Chyba(_)))
    }

    /// Pridá úlohu (na koniec radu); `pozastavena` = rozpracovaná z minula (čaká na Pokračovať). Zapíše ju medzi
    /// rozpracované. `None` = taká úloha už je v rade.
    pub fn pridaj(
        &self,
        nazov: &str,
        plan: PlanStiahnutia,
        zaznam: Rozpracovane,
        pozastavena: bool,
    ) -> Option<u64> {
        self.pridaj_s(nazov, plan, zaznam, pozastavena, VolbyUlohy::default())
    }

    /// **H473:** pridá úlohu s výberom stôp a kapitolami.
    pub fn pridaj_s(
        &self,
        nazov: &str,
        plan: PlanStiahnutia,
        zaznam: Rozpracovane,
        pozastavena: bool,
        volby: VolbyUlohy,
    ) -> Option<u64> {
        let mut q = self.zamok();
        if let Some(i) = q.ulohy.iter().position(|u| u.plan.kluc == plan.kluc) {
            // chybnú úlohu nahradí nová (znova), inak nič
            if !matches!(q.ulohy[i].stav, StavUlohy::Chyba(_)) {
                return None;
            }
            q.ulohy.remove(i);
        }
        if !pozastavena {
            let _ = rozpracovane::pridaj(&self.priecinok_aplikacie, &zaznam);
        }
        q.dalsie_id += 1;
        let id = q.dalsie_id;
        q.ulohy.push(Uloha {
            id,
            nazov: nazov.to_string(),
            plan,
            zaznam,
            stav: if pozastavena { StavUlohy::Pozastavena } else { StavUlohy::Caka },
            pokrok: Pokrok::default(),
            hotovy: None,
            volby,
        });
        drop(q);
        self.spolocne.1.notify_all();
        Some(id)
    }

    /// Pozastaví úlohu (bežiacu zastaví, čakajúcu odloží).
    pub fn pozastav(&self, id: u64) {
        let mut q = self.zamok();
        if q.bezi == Some(id) {
            q.po_zastaveni = Some(true);
            self.zrus.store(true, Ordering::SeqCst);
        } else if let Some(u) = q.ulohy.iter_mut().find(|u| u.id == id && u.stav == StavUlohy::Caka) {
            u.stav = StavUlohy::Pozastavena;
        }
    }

    /// Pokračuje v pozastavenej alebo chybnej úlohe – na začiatok radu.
    pub fn pokracuj(&self, id: u64) {
        let mut q = self.zamok();
        if let Some(i) = q
            .ulohy
            .iter()
            .position(|u| u.id == id && matches!(u.stav, StavUlohy::Pozastavena | StavUlohy::Chyba(_)))
        {
            let mut u = q.ulohy.remove(i);
            u.stav = StavUlohy::Caka;
            let _ = rozpracovane::pridaj(&self.priecinok_aplikacie, &u.zaznam);
            // pred ostatné čakajúce
            let kam = q.ulohy.iter().position(|x| x.stav == StavUlohy::Caka).unwrap_or(q.ulohy.len());
            q.ulohy.insert(kam, u);
        }
        drop(q);
        self.spolocne.1.notify_all();
    }

    /// Zruší úlohu: bežiacu zastaví a odoberie, ostatné odoberie hneď (stiahnutá časť ostane na disku).
    pub fn zrus(&self, id: u64) {
        let mut q = self.zamok();
        if q.bezi == Some(id) {
            q.po_zastaveni = Some(false);
            self.zrus.store(true, Ordering::SeqCst);
            return;
        }
        if let Some(i) = q.ulohy.iter().position(|u| u.id == id) {
            let u = q.ulohy.remove(i);
            if u.stav != StavUlohy::Hotova {
                let _ = rozpracovane::odober(&self.priecinok_aplikacie, u.kluc());
            }
        }
    }

    /// Odoberie zo zoznamu hotovú alebo chybnú úlohu (súbor ostane).
    pub fn odober(&self, id: u64) {
        let mut q = self.zamok();
        if q.bezi != Some(id)
            && let Some(i) = q.ulohy.iter().position(|u| u.id == id)
        {
            let u = q.ulohy.remove(i);
            if u.stav != StavUlohy::Hotova {
                let _ = rozpracovane::odober(&self.priecinok_aplikacie, u.kluc());
            }
        }
    }

    /// Snímka radu (na obrazovku).
    pub fn snimka(&self) -> Vec<Uloha> {
        self.zamok().ulohy.clone()
    }

    /// Beží niečo (alebo čaká)? – okno podľa toho ukazuje pokrok.
    pub fn pracuje(&self) -> bool {
        self.zamok().ulohy.iter().any(|u| matches!(u.stav, StavUlohy::Caka | StavUlohy::Bezi))
    }

    /// Zastaví bežiace sťahovanie (zatvorenie okna) – stav ostane, úloha je medzi rozpracovanými.
    pub fn zastav(&self) {
        let mut q = self.zamok();
        q.koniec = true;
        if q.bezi.is_some() {
            q.po_zastaveni = Some(true);
            self.zrus.store(true, Ordering::SeqCst);
        }
        drop(q);
        self.spolocne.1.notify_all();
    }
}

impl Rad {
    /// Zatvorenie okna: zastaví sťahovanie a chvíľu počká, kým vlákno zapíše stav pokračovania (najviac `najviac`).
    pub fn zastav_a_cakaj(&self, najviac: Duration) {
        self.zastav();
        let od = Instant::now();
        while self.zamok().bezi.is_some() && od.elapsed() < najviac {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Rad {
    fn drop(&mut self) {
        self.zastav();
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn podiel_pokroku() {
        let p = Pokrok { bajtov: 50, celkom: Some(200), ..Pokrok::default() };
        assert_eq!(p.podiel(), Some(0.25));
        let p = Pokrok { segment: 3, segmentov: Some(4), ..Pokrok::default() };
        assert_eq!(p.podiel(), Some(0.75));
        assert_eq!(Pokrok::default().podiel(), None);
    }
}

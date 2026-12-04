//! Súbežné riadky CTB v jednom obraze (vlnový postup, WPP – 7.3.8.1, 9.3.1; claude/hevc-riadky.md, krok 2c).
//!
//! Pri entropy_coding_sync_enabled_flag = 1 má každý riadok CTB vlastný podprúd CABAC (vstupný bod) a kontexty
//! dedí od riadka nad po jeho 2. CTB. Riadok r preto môže dekódovať CTB x, keď je riadok r − 1 hotový po CTB
//! x + 1 (horný pravý sused). Každé vlákno dekóduje svoj riadok do vlastného pásu ([`Pas`]); okraj pásu (spodné
//! riadky vzoriek a mapy riadka nad) dostáva po stĺpcoch CTB **kópiou** cez [`Hranica`] – žiadne zdieľanie
//! rozpracovanej pamäte medzi vláknami, žiadny `unsafe`. Hotové pásy filtruje a zverejňuje [`StavObrazu`] pod
//! zámkom – to vlákno, ktoré pás práve odovzdalo a zámok dostane (ostatné medzitým dekódujú ďalej).
//!
//! Podmienky (inak sekvenčne): WPP, bez dlaždíc, jeden nezávislý segment rezu na celý obraz a vstupný bod pre
//! každý riadok CTB.

use super::syntax::{DekoderRezu, Koordinator, Pas, ReferencieRezu, StavObrazu, StavRezu};
use super::transformacia::FaktorySkalovania;
use crate::cabac::Kontexty;
use crate::etapy::{self, Etapa};
use crate::geometria::Geometria;
use crate::pohyb::PoleKolPasov;
use orchidea_hevc::{HlavickaRezu, Pps, Sps};
use orchidea_jadro::{Chyba, Vysledok};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError, TryLockError};

fn zamkni<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Čo dekódovanie riadka číta (zdieľané, len na čítanie).
#[derive(Debug, Clone, Copy)]
pub struct Parametre<'a> {
    pub data: &'a [u8],
    pub g: &'a Geometria,
    pub sps: &'a Sps,
    pub pps: &'a Pps,
    pub h: &'a HlavickaRezu,
    pub refs: &'a ReferencieRezu,
    pub kol: Option<&'a PoleKolPasov>,
    pub faktory: Option<&'a FaktorySkalovania>,
    /// začiatky podprúdov 1, 2, … (riadkov CTB 1, 2, …)
    pub podprudy: &'a [usize],
    pub poc: i32,
    pub hlbky: (u32, u32),
}

/// Dá sa obraz dekódovať po súbežných riadkoch? (WPP, bez dlaždíc, jeden nezávislý segment rezu `h` od CTB 0
/// na celý obraz a vstupný bod pre každý ďalší riadok – `podprudov` začiatkov podprúdov 1, 2, ….)
pub fn vhodny(g: &Geometria, pps: &Pps, segmentov: usize, h: &HlavickaRezu, podprudov: usize) -> bool {
    pps.wpp
        && pps.dlazdice.is_none()
        && g.vyska_ctb > 1
        && segmentov == 1
        && h.adresa == 0
        && !h.zavisly
        && podprudov + 1 == g.vyska_ctb
}

/// Odovzdávanie medzi riadkami CTB r − 1 a r: spodok riadka r − 1 (okraj pásu riadka r, pás len s okrajom) po
/// stĺpcoch CTB a kontexty WPP po jeho 2. CTB.
struct Okraj {
    /// stĺpce CTB 0 … hotovo − 1 sú v okraji
    hotovo: usize,
    kontexty: Option<Kontexty>,
    pas: Pas,
}

struct Hranica {
    okraj: Mutex<Okraj>,
    zmena: Condvar,
}

/// Spoločné pre vlákna riadkov jedného obrazu.
struct Spolocne<'a> {
    /// hranica `r` je medzi riadkami r − 1 a r (index 0 nepoužitý)
    hranice: Vec<Hranica>,
    /// ďalší riadok CTB na dekódovanie
    dalsi: AtomicUsize,
    /// chyba alebo panika v niektorom riadku – ostatné prestanú (nikto nesmie čakať naveky)
    zastav: AtomicBool,
    /// voľné pásy
    zasoba: Mutex<Vec<Pas>>,
    /// hotové pásy čakajúce na filtre
    prichadzajuce: Mutex<Vec<(usize, Pas)>>,
    stav: Mutex<&'a mut StavObrazu>,
}

impl Spolocne<'_> {
    fn zastav_vsetko(&self) {
        self.zastav.store(true, Ordering::Release);
        for h in &self.hranice {
            let _z = zamkni(&h.okraj);
            h.zmena.notify_all();
        }
    }

    fn odovzdaj(&self, r: usize, pas: Pas) {
        zamkni(&self.prichadzajuce).push((r, pas));
        self.spracuj();
    }

    /// Filtre a zverejnenie odovzdaných pásov – kto dostane zámok stavu, spracuje všetky čakajúce (aj tie, ktoré
    /// medzitým odovzdali iní); ostatní hneď dekódujú ďalej.
    fn spracuj(&self) {
        loop {
            let mut st = match self.stav.try_lock() {
                Ok(st) => st,
                Err(TryLockError::Poisoned(e)) => e.into_inner(),
                Err(TryLockError::WouldBlock) => return,
            };
            let davka = std::mem::take(&mut *zamkni(&self.prichadzajuce));
            for (r, pas) in davka {
                st.pas_hotovy(r, pas);
            }
            let uvolnene = std::mem::take(st.zasoba());
            drop(st);
            if !uvolnene.is_empty() {
                zamkni(&self.zasoba).extend(uvolnene);
            }
            // pás odovzdaný počas spracovania (jeho vlákno zámok nedostalo) spracuje toto vlákno
            if zamkni(&self.prichadzajuce).is_empty() {
                return;
            }
        }
    }

    fn novy_pas(&self, g: &Geometria) -> Pas {
        zamkni(&self.zasoba).pop().unwrap_or_else(|| Pas::prazdny(g))
    }
}

/// Pri panike vlákna riadka zastaví ostatné (inak by čakali na jeho riadok naveky).
struct ZastavPriPanike<'s, 'a>(&'s Spolocne<'a>);

impl Drop for ZastavPriPanike<'_, '_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.zastav_vsetko();
        }
    }
}

/// Koordinátor riadka v jednom vlákne: pás riadka, čakanie na riadok nad a kopírovanie okraja, odovzdanie spodku
/// riadka pod a hotového pásu na filtre.
struct KoordinatorRiadka<'s, 'a> {
    p: &'s Parametre<'s>,
    sp: &'s Spolocne<'a>,
    riadok: usize,
    /// stĺpce CTB okraja už skopírované z hranice nad
    skopirovane: usize,
    prerusene: &'s Cell<bool>,
}

impl Koordinator for KoordinatorRiadka<'_, '_> {
    fn pred_ctb(&mut self, s: &mut StavRezu, cx: usize, cy: usize) -> Vysledok<()> {
        if cy != self.riadok {
            (self.riadok, self.skopirovane) = (cy, 0);
            s.pas.priprav(self.p.g, cy, cy + 1, self.p.hlbky);
            s.pas.kol.poc = self.p.poc;
            s.ulozene_wpp = None;
        }
        let w = self.p.g.sirka_ctb;
        let treba = (cx + 2).min(w);
        if cy == 0 || self.skopirovane >= treba {
            return Ok(());
        }
        let h = &self.sp.hranice[cy];
        let mut o = zamkni(&h.okraj);
        if o.hotovo < treba {
            let _m = etapy::meraj(Etapa::CakanieRef);
            while o.hotovo < treba {
                if self.sp.zastav.load(Ordering::Acquire) {
                    self.prerusene.set(true);
                    return Err(Chyba::PoskodeneData(
                        "HEVC dekodér: riadok CTB prerušený (chyba v inom riadku)".into(),
                    ));
                }
                o = h.zmena.wait(o).unwrap_or_else(PoisonError::into_inner);
            }
        }
        s.pas.okraj_z(&o.pas, self.skopirovane..o.hotovo);
        if self.skopirovane == 0 {
            s.ulozene_wpp = o.kontexty;
        }
        self.skopirovane = o.hotovo;
        Ok(())
    }

    fn po_ctb(&mut self, s: &mut StavRezu, cx: usize, cy: usize) {
        let Some(h) = self.sp.hranice.get(cy + 1) else { return };
        let w = self.p.g.sirka_ctb;
        let mut o = zamkni(&h.okraj);
        o.pas.okraj_z(&s.pas, cx..cx + 1);
        if cx == 1 || w == 1 {
            o.kontexty = s.ulozene_wpp;
        }
        o.hotovo = cx + 1;
        drop(o);
        h.zmena.notify_all();
    }

    fn koniec_riadka(&mut self, s: &mut StavRezu, cy: usize) {
        let pas = std::mem::replace(&mut s.pas, self.sp.novy_pas(self.p.g));
        self.riadok = usize::MAX;
        self.sp.odovzdaj(cy, pas);
    }
}

/// Jedno vlákno: berie riadky CTB v poradí, kým sú. Vráti chyby (bez prerušení spôsobených chybou iného riadka).
fn pracuj(p: &Parametre<'_>, sp: &Spolocne<'_>) -> Vec<String> {
    let _straz = ZastavPriPanike(sp);
    let prerusene = Cell::new(false);
    let mut s = StavRezu::novy(sp.novy_pas(p.g), p.poc);
    let mut k = KoordinatorRiadka { p, sp, riadok: usize::MAX, skopirovane: 0, prerusene: &prerusene };
    let mut chyby = Vec::new();
    let mut chybny = None;
    {
        let mut d = DekoderRezu::novy(
            p.data, &mut s, &mut k, p.g, p.sps, p.pps, p.h, p.refs, p.kol, p.faktory, 0, p.podprudy,
        );
        while !sp.zastav.load(Ordering::Acquire) {
            let r = sp.dalsi.fetch_add(1, Ordering::Relaxed);
            if r >= p.g.vyska_ctb {
                break;
            }
            if let Err(e) = d.dekoduj_riadok(r) {
                if !prerusene.get() {
                    chyby.push(e.to_string());
                    chybny = Some(r);
                }
                sp.zastav_vsetko();
                break;
            }
        }
        chyby.extend(d.upozornenia());
    }
    // rozpracovaný pás chybného riadka sa tiež zverejní (ako pri sekvenčnom dekódovaní)
    if let Some(r) = chybny {
        let pas = std::mem::replace(&mut s.pas, Pas::prazdny(p.g));
        sp.odovzdaj(r, pas);
    }
    zamkni(&sp.zasoba).push(s.pas);
    chyby
}

/// Dekóduje obraz po riadkoch CTB vo `vlakien` vláknach (toto + `vlakien` − 1 nových); filtre a zverejnenie robí
/// `stav` priebežne. Stav musí byť pripravený ako pri sekvenčnom dekódovaní ([`StavObrazu::zacni`] po riadkoch,
/// info, cieľ, rez filtra).
pub fn dekoduj(p: Parametre<'_>, stav: &mut StavObrazu, vlakien: usize) -> Vec<String> {
    let g = p.g;
    let mut zasoba = std::mem::take(stav.zasoba());
    let mut okraje = std::mem::take(&mut stav.okraje);
    okraje.resize_with(g.vyska_ctb, || Pas::prazdny(g));
    let hranice: Vec<Hranica> = okraje
        .drain(..)
        .enumerate()
        .map(|(r, mut pas)| {
            if r > 0 {
                pas.priprav(g, r, r, p.hlbky);
            }
            Hranica { okraj: Mutex::new(Okraj { hotovo: 0, kontexty: None, pas }), zmena: Condvar::new() }
        })
        .collect();
    zasoba.reserve(vlakien + 2);
    let sp = Spolocne {
        hranice,
        dalsi: AtomicUsize::new(0),
        zastav: AtomicBool::new(false),
        zasoba: Mutex::new(zasoba),
        prichadzajuce: Mutex::new(Vec::new()),
        stav: Mutex::new(stav),
    };
    let mut chyby = std::thread::scope(|rozsah| {
        let ostatne: Vec<_> = (1..vlakien)
            .filter_map(|i| {
                std::thread::Builder::new()
                    .name(format!("hevc-riadok-{i}"))
                    .spawn_scoped(rozsah, || {
                        // čas pomocného vlákna do etáp (ako `vykonaj` pri vlákne obrazu)
                        let c = {
                            let _m = etapy::meraj(Etapa::Ostatne);
                            pracuj(&p, &sp)
                        };
                        etapy::vyprazdni();
                        c
                    })
                    .ok()
            })
            .collect();
        let mut chyby = pracuj(&p, &sp);
        for v in ostatne {
            match v.join() {
                Ok(c) => chyby.extend(c),
                Err(e) => std::panic::resume_unwind(e),
            }
        }
        chyby
    });
    let Spolocne { hranice, zasoba, prichadzajuce, stav, .. } = sp;
    let stav = stav.into_inner().unwrap_or_else(PoisonError::into_inner);
    for (r, pas) in prichadzajuce.into_inner().unwrap_or_else(PoisonError::into_inner) {
        stav.pas_hotovy(r, pas);
    }
    stav.dokonci_po_riadkoch();
    stav.zasoba().extend(zasoba.into_inner().unwrap_or_else(PoisonError::into_inner));
    stav.okraje.extend(
        hranice.into_iter().map(|h| h.okraj.into_inner().unwrap_or_else(PoisonError::into_inner).pas),
    );
    chyby.dedup();
    chyby
}

//! Prednosť starších obrazov, keď je vlákien viac ako jadier (súbežnosť po obrazoch).
//!
//! Naraz dekóduje najviac toľko obrazov, koľko je jadier (**povolenia**); voľné povolenie dostane vždy najstarší
//! čakajúci obraz (poradie dekódovania). Vlákno, ktoré čaká na riadky referencie, povolenie vráti a po čakaní sa
//! postaví do radu znova; po každom riadku CTB ho vráti aj vtedy, keď na povolenie čaká starší obraz. Bez toho
//! delí systém čas rovnako medzi všetky vlákna a mladšie obrazy brzdia staršie, na ktoré samy čakajú
//! (RPi 3 B+, film1080_tazky, 28. 11. 2026: pri 4 vláknach 18–23 % času vlákien čakanie na referencie).
//!
//! **Zaseknutie je vylúčené:** najstarší rozpracovaný obraz má všetky referencie hotové – na riadky nikdy nečaká
//! a voľné povolenie dostane ako prvý. Vlákna nečakajú aktívne (Condvar). Výsledok dekódovania sa nemení ani
//! o bit – plánovač určuje len poradie práce.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

/// Povolenia na dekódovanie a rad čakajúcich obrazov.
pub(crate) struct Planovac {
    stav: Mutex<Stav>,
    zmena: Condvar,
    /// poradie najstaršieho čakajúceho obrazu (`usize::MAX` = nikto nečaká) – rýchla kontrola bez zámku
    najstarsi: AtomicUsize,
}

struct Stav {
    volne: usize,
    cakajuci: BTreeSet<usize>,
}

impl Planovac {
    /// Plánovač s `povoleni` povoleniami (počet jadier).
    pub(crate) fn novy(povoleni: usize) -> Planovac {
        Planovac {
            stav: Mutex::new(Stav { volne: povoleni.max(1), cakajuci: BTreeSet::new() }),
            zmena: Condvar::new(),
            najstarsi: AtomicUsize::new(usize::MAX),
        }
    }

    fn zamkni(&self) -> MutexGuard<'_, Stav> {
        self.stav.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn nastav_najstarsi(&self, s: &Stav) {
        self.najstarsi.store(s.cakajuci.first().copied().unwrap_or(usize::MAX), Ordering::Relaxed);
    }

    /// Počká na povolenie: dostane ho najstarší čakajúci, keď je nejaké voľné.
    fn ziskaj(&self, poradie: usize) {
        let mut s = self.zamkni();
        s.cakajuci.insert(poradie);
        self.nastav_najstarsi(&s);
        while !(s.volne > 0 && s.cakajuci.first() == Some(&poradie)) {
            s = self.zmena.wait(s).unwrap_or_else(PoisonError::into_inner);
        }
        s.cakajuci.remove(&poradie);
        s.volne -= 1;
        self.nastav_najstarsi(&s);
        if s.volne > 0 && !s.cakajuci.is_empty() {
            // ďalší najstarší môže dostať ďalšie voľné povolenie
            self.zmena.notify_all();
        }
    }

    fn vrat(&self) {
        self.zamkni().volne += 1;
        self.zmena.notify_all();
    }
}

thread_local! {
    /// Plánovač a poradie obrazu, ktorý toto vlákno práve dekóduje (len pracovné vlákna pri viac vláknach ako jadier).
    static UCAST: RefCell<Option<(Arc<Planovac>, usize)>> = const { RefCell::new(None) };
}

/// Účasť vlákna na plánovaní počas dekódovania jedného obrazu: na začiatku počká na povolenie, na konci (aj pri
/// panike) ho vráti.
pub(crate) struct Ucast(());

impl Ucast {
    pub(crate) fn zacni(planovac: &Arc<Planovac>, poradie: usize) -> Ucast {
        planovac.ziskaj(poradie);
        UCAST.with(|u| *u.borrow_mut() = Some((planovac.clone(), poradie)));
        Ucast(())
    }
}

impl Drop for Ucast {
    fn drop(&mut self) {
        if let Some((p, _)) = UCAST.with(|u| u.borrow_mut().take()) {
            p.vrat();
        }
    }
}

/// Pred čakaním na riadky referencie: vráti povolenie, ak ho vlákno má. Vráti `true`, ak ho treba po čakaní
/// získať späť ([`po_cakani`]).
pub(crate) fn pred_cakanim() -> bool {
    UCAST.with(|u| u.borrow().as_ref().map(|(p, _)| p.vrat()).is_some())
}

/// Po čakaní na riadky referencie: znova do radu na povolenie.
pub(crate) fn po_cakani() {
    UCAST.with(|u| {
        if let Some((p, poradie)) = u.borrow().as_ref() {
            p.ziskaj(*poradie);
        }
    });
}

/// Bod prepnutia (koniec riadka CTB): ak na povolenie čaká starší obraz, prenechá mu ho a postaví sa do radu.
pub(crate) fn bod_prepnutia() {
    UCAST.with(|u| {
        if let Some((p, poradie)) = u.borrow().as_ref()
            && p.najstarsi.load(Ordering::Relaxed) < *poradie
        {
            p.vrat();
            p.ziskaj(*poradie);
        }
    });
}

#[cfg(test)]
mod testy {
    use super::*;
    use std::sync::atomic::AtomicBool;

    /// Najviac `povoleni` obrazov naraz; po skončení sú všetky povolenia voľné a nikto nečaká.
    #[test]
    fn najviac_povoleni_naraz() {
        let p = Arc::new(Planovac::novy(2));
        let naraz = Arc::new(AtomicUsize::new(0));
        let najviac = Arc::new(AtomicUsize::new(0));
        let zle = Arc::new(AtomicBool::new(false));
        let vlakna: Vec<_> = (0..8)
            .map(|i| {
                let (p, naraz, najviac, zle) = (p.clone(), naraz.clone(), najviac.clone(), zle.clone());
                std::thread::spawn(move || {
                    for k in 0..50 {
                        let poradie = k * 8 + i;
                        let _u = Ucast::zacni(&p, poradie);
                        let n = naraz.fetch_add(1, Ordering::SeqCst) + 1;
                        najviac.fetch_max(n, Ordering::SeqCst);
                        if n > 2 {
                            zle.store(true, Ordering::SeqCst);
                        }
                        // čakanie na „referenciu“ a bod prepnutia (počítadlo sa zníži skôr, než sa povolenie vráti)
                        naraz.fetch_sub(1, Ordering::SeqCst);
                        assert!(pred_cakanim());
                        std::thread::yield_now();
                        po_cakani();
                        bod_prepnutia();
                    }
                })
            })
            .collect();
        for v in vlakna {
            v.join().unwrap();
        }
        assert!(!zle.load(Ordering::SeqCst), "naraz viac ako 2 povolenia");
        assert!(najviac.load(Ordering::SeqCst) >= 1);
        let s = p.zamkni();
        assert_eq!((s.volne, s.cakajuci.len()), (2, 0), "po skončení všetky povolenia voľné");
    }

    /// Bez účasti (hlavné vlákno, jedno vlákno) sa nič nedeje.
    #[test]
    fn bez_ucasti_nic() {
        assert!(!pred_cakanim());
        po_cakani();
        bod_prepnutia();
    }
}

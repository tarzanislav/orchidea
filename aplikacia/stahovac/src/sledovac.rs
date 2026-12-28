//! **Sledovač priečinka** spoločného s Večernicou: keď v ňom pribudne alebo sa vymení súbor, zobudí riadenie hneď,
//! nie až pri ďalšej pravidelnej kontrole. Pozerá len čas zmeny priečinka (jedno volanie za [`ODSTUP`], žiadne
//! čítanie súborov), funguje rovnako na každom systéme a skončí sám so zánikom programu.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

const ODSTUP: Duration = Duration::from_secs(1);

#[derive(Debug)]
struct Stav {
    cesta: Mutex<PathBuf>,
    zmena: AtomicBool,
}

/// Bežiaci sledovač; vlákno skončí, keď zanikne.
#[derive(Debug)]
pub struct Sledovac(Arc<Stav>);

fn cas(c: &Path) -> Option<SystemTime> {
    std::fs::metadata(c).ok()?.modified().ok()
}

impl Sledovac {
    pub fn spusti(cesta: &Path, zobud: Arc<dyn Fn() + Send + Sync>) -> Sledovac {
        let stav = Arc::new(Stav { cesta: Mutex::new(cesta.to_path_buf()), zmena: AtomicBool::new(false) });
        let slaby = Arc::downgrade(&stav);
        let mut posledny = cas(cesta);
        // bez vlákna (systém ho odmietol) ostane pravidelná kontrola riadenia
        let _ = std::thread::Builder::new().name("sledovac".into()).spawn(move || {
            loop {
                std::thread::sleep(ODSTUP);
                let Some(s) = slaby.upgrade() else { return };
                let teraz = cas(&s.cesta.lock().unwrap_or_else(PoisonError::into_inner));
                if teraz != posledny {
                    posledny = teraz;
                    s.zmena.store(true, Ordering::SeqCst);
                    zobud();
                }
            }
        });
        Sledovac(stav)
    }

    /// Zmenilo sa niečo od posledného opýtania?
    pub fn vezmi_zmenu(&self) -> bool {
        self.0.zmena.swap(false, Ordering::SeqCst)
    }

    /// Iný priečinok (Nastavenia).
    pub fn nastav(&self, cesta: &Path) {
        *self.0.cesta.lock().unwrap_or_else(PoisonError::into_inner) = cesta.to_path_buf();
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn novy_subor_zobudi_hned() {
        let d = std::env::temp_dir().join(format!("orchidea-sledovac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        let s = Sledovac::spusti(&d, Arc::new(move || tx.lock().unwrap().send(()).unwrap()));
        assert!(!s.vezmi_zmenu());
        // čas zmeny priečinka má na niektorých systémoch hrubý krok
        std::thread::sleep(Duration::from_millis(50));
        std::fs::write(d.join("a.nove"), "x").unwrap();
        std::fs::rename(d.join("a.nove"), d.join("a.json")).unwrap();
        rx.recv_timeout(Duration::from_secs(10)).expect("zobudenie");
        assert!(s.vezmi_zmenu() && !s.vezmi_zmenu());
        let _ = std::fs::remove_dir_all(&d);
    }
}

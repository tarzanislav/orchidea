// SPDX-License-Identifier: Apache-2.0
//! Obraz a zvuk vo Windows: plocha pod stránkou, grafická karta a skutočný prehrávač.

use super::prikazy::Kde;
use super::riadic::{Hlas, Hra, System, Vystup, Zadanie};
use orchidea_media::prehravanie::VolbyPrehravania;
use orchidea_prehravanie::karta_vie::{KartaVie, Skuska};
use orchidea_prehravanie::prehravac::Prikaz;
use orchidea_prehravanie::umiestnenie::{Obdlznik, Tvar};
use orchidea_prehravanie::windows::grafika::Grafika;
use orchidea_prehravanie::windows::obrazovka::NaHdr;
use orchidea_prehravanie::windows::plocha::{Plocha, Sposob};
use orchidea_prehravanie::windows::prehravac::{Nastavenie, Prehravac};
use orchidea_prehravanie::windows::zvuk::{Rezim, zariadenia};
use orchidea_prehravanie::windows::{HWND, kontrola, skuska_karty};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;
use tauri::{WebviewWindow, WindowEvent};

/// Tak dlho počká prvý film na výsledok skúšky karty; potom ho dekóduje procesor.
const SKUSKA_KARTY: Duration = Duration::from_secs(4);

fn zamok<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Čo smie dekódovať grafická karta.
struct Karta {
    dopadla: Mutex<Option<Skuska>>,
    zistene: Condvar,
    zapis: PathBuf,
    /// práve sa prehráva; skúška by obraz trhala
    hra: AtomicBool,
}

impl Karta {
    /// Skúša sa na pozadí, a to len prvýkrát a po výmene karty alebo ovládača.
    fn zisti(zapis: PathBuf) -> Arc<Self> {
        let k =
            Arc::new(Self { dopadla: Mutex::new(None), zistene: Condvar::new(), zapis, hra: false.into() });
        let v = k.clone();
        thread::spawn(move || v.vyskusaj());
        k
    }

    fn vyskusaj(&self) {
        let s = skuska_karty::zisti(&self.zapis);
        *zamok(&self.dopadla) = Some(s);
        self.zistene.notify_all();
    }

    /// Skúška na požiadanie človeka; zapamätaný výsledok sa zahodí.
    fn znova(&self) {
        if !self.hra.load(Ordering::Relaxed) {
            let _ = std::fs::remove_file(&self.zapis);
            self.vyskusaj();
        }
    }

    /// Počká, kým sa prvá skúška skončí.
    fn dopadla(&self) -> Skuska {
        let v = zamok(&self.dopadla);
        let v = self.zistene.wait_while(v, |v| v.is_none());
        v.unwrap_or_else(PoisonError::into_inner).unwrap_or_default()
    }

    fn vie(&self) -> KartaVie {
        let v = zamok(&self.dopadla);
        let v = self.zistene.wait_timeout_while(v, SKUSKA_KARTY, |v| v.is_none());
        v.unwrap_or_else(PoisonError::into_inner).0.unwrap_or_default().vie()
    }
}

struct Miesto {
    kde: Kde,
    okno: (u32, u32),
    /// vznikne s prvým dielom a ostane do konca programu
    plocha: Option<Arc<Plocha>>,
}

impl Miesto {
    fn oblast(&self) -> Option<Obdlznik> {
        let (sirka, vyska) = self.okno;
        match self.kde {
            Kde::Okno if sirka > 0 && vyska > 0 => Some(Obdlznik { x: 0, y: 0, sirka, vyska }),
            Kde::Miesto(o) => Some(o),
            // okno na lište: obraz ostane, kde bol
            Kde::Okno | Kde::Skryty => None,
        }
    }
}

pub struct Obraz {
    okno: WebviewWindow,
    karta: Arc<Karta>,
    miesto: Arc<Mutex<Miesto>>,
}

impl Obraz {
    /// `priecinok` je priečinok nastavení programu.
    pub fn novy(okno: &WebviewWindow, priecinok: &Path) -> Self {
        let rozmer = okno.inner_size().map_or((0, 0), |v| (v.width, v.height));
        let miesto = Arc::new(Mutex::new(Miesto { kde: Kde::Okno, okno: rozmer, plocha: None }));
        let m = miesto.clone();
        okno.on_window_event(move |u| {
            if let WindowEvent::Resized(v) = u {
                let mut m = zamok(&m);
                m.okno = (v.width, v.height);
                if m.kde == Kde::Okno
                    && let (Some(p), Some(o)) = (&m.plocha, m.oblast())
                {
                    let _ = p.nastav_oblast(Some(o));
                }
            }
        });
        Self { okno: okno.clone(), karta: Karta::zisti(priecinok.join("karta.txt")), miesto }
    }

    /// Čo zistí kontrola počítača; na počítači nič nemení.
    pub fn zistovac(&self) -> crate::kontrola::Zisti {
        // číslo okna sa smie použiť na každom vlákne; bez neho sa pozerá na hlavnú obrazovku
        let (karta, okno) = (self.karta.clone(), self.okno.hwnd().map_or(0, |h| h.0 as isize));
        Box::new(move |znova| {
            if znova {
                karta.znova();
            }
            kontrola::zisti(HWND(okno as _), karta.dopadla())
        })
    }

    fn plocha(&self) -> Option<Arc<Plocha>> {
        zamok(&self.miesto).plocha.clone()
    }

    /// Plocha na novej karte: po konci diela sa karta uvoľňuje celá.
    fn priprav(&self, g: &Grafika) -> Result<Arc<Plocha>, Box<dyn std::error::Error>> {
        let p = match self.plocha() {
            Some(p) => {
                p.obnov(g)?;
                p
            }
            None => Arc::new(Plocha::nova(g, HWND(self.okno.hwnd()?.0), Sposob::Kompozicia, (1280, 720))?),
        };
        let mut m = zamok(&self.miesto);
        p.nastav_oblast(m.oblast())?;
        p.ukaz(m.kde != Kde::Skryty)?;
        m.plocha = Some(p.clone());
        Ok(p)
    }
}

impl Hra for Prehravac {
    fn prikaz(&self, p: Prikaz) {
        Self::prikaz(self, p);
    }

    fn poloha_ns(&self) -> i64 {
        Self::poloha_ns(self)
    }
}

impl System for Obraz {
    fn pusti(&self, z: Zadanie, hlas: Hlas) -> Result<Box<dyn Hra>, String> {
        self.karta.hra.store(true, Ordering::Relaxed);
        let skus = || -> Result<Prehravac, Box<dyn std::error::Error>> {
            let grafika = Grafika::nova()?;
            let plocha = self.priprav(&grafika)?;
            let karta = self.karta.clone();
            let n = Nastavenie {
                zdroj: z.zdroj,
                od_ns: z.od_ns,
                povod: z.povod,
                hlasitost: z.hlasitost,
                vystup: z.vystup,
                orezat: z.orezat,
                rezim: Rezim::Zdielany,
                volby: VolbyPrehravania::default(),
                titulky: Some(z.titulky),
                grafika,
                plocha,
                karta: karta.vie(),
                na_hdr: if z.na_hdr { NaHdr::PodlaObrazovky } else { NaHdr::Nikdy },
                hudba: z.hudba,
            };
            Ok(Prehravac::spusti(n, move |s| {
                if s.karta_zlyhala.is_some() {
                    // pri ďalšom spustení programu sa karta vyskúša znova
                    let _ = std::fs::remove_file(&karta.zapis);
                }
                hlas(s);
            })?)
        };
        match skus() {
            Ok(p) => Ok(Box::new(p)),
            Err(e) => Err(format!("Obraz sa nepodarilo pripraviť ({e}).")),
        }
    }

    fn zhasni(&self) {
        self.karta.hra.store(false, Ordering::Relaxed);
        if let Some(p) = self.plocha() {
            let _ = p.ukaz(false);
            p.zahod();
        }
    }

    fn umiestni(&self, kde: Kde, za_ms: u32) {
        let mut m = zamok(&self.miesto);
        let predtym = std::mem::replace(&mut m.kde, kde);
        let Some(p) = &m.plocha else { return };
        let _ = match m.oblast() {
            Some(o) if za_ms > 0 && predtym != Kde::Skryty => p.presun_do(o, za_ms),
            Some(o) => p.nastav_oblast(Some(o)),
            None => Ok(()),
        };
        if (kde == Kde::Skryty) != (predtym == Kde::Skryty) {
            let _ = p.ukaz(kde != Kde::Skryty);
        }
    }

    fn tvar(&self, t: Tvar) {
        if let Some(p) = self.plocha() {
            let _ = p.nastav_tvar(t);
        }
    }

    fn cela_obrazovka(&self, ano: bool) -> bool {
        match self.okno.set_fullscreen(ano) {
            Ok(()) => ano,
            Err(_) => self.okno.is_fullscreen().unwrap_or(false),
        }
    }

    fn vystupy_zvuku(&self) -> Result<Vec<Vystup>, String> {
        let v = zariadenia().map_err(|e| format!("Zoznam výstupov zvuku sa nedá zistiť ({e})."))?;
        Ok(v.into_iter().map(|z| Vystup { id: z.id, meno: z.meno, predvoleny: z.predvolene }).collect())
    }
}

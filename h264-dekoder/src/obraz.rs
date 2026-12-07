//! Zdieľaný dekódovaný obraz pre súbežné dekódovanie obrazov (krok H5b): vzorky a pohybové údaje sa zverejňujú
//! po pásoch (jeden riadok makroblokov), keď sú konečné (po odblokovaní). Iné obrazy, ktoré sa naň odkazujú, čakajú
//! len na pásy, ktoré potrebujú. Pás sa zapíše raz (`OnceLock`) a potom sa už nemení – bez `unsafe`.

use crate::makroblok::{InfoMb, Snimka};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

/// Konečný pás obrazu: 16 riadkov jasu, 8 riadkov Cb a Cr, pohybové údaje riadku makroblokov.
#[derive(Debug)]
struct Pas {
    y: Box<[u8]>,
    cb: Box<[u8]>,
    cr: Box<[u8]>,
    mapa: Box<[InfoMb]>,
}

/// Obraz zverejňovaný po pásoch.
#[derive(Debug)]
pub struct ZdielanyObraz {
    pub sirka: usize,
    pub vyska: usize,
    sirka_mb: usize,
    pasy: Vec<OnceLock<Pas>>,
    zamok: Mutex<()>,
    signal: Condvar,
    hotovy: AtomicBool,
    /// snímka kódovaná ako dva obrazy polí (PicCodingStruct FLD – kolokovaný obraz, tab. 8-6, 8-8)
    pub kodovany_polami: bool,
}

/// Rovina vzoriek s prístupom po riadkoch (vlastná snímka alebo zdieľaný obraz).
pub trait Rovina {
    fn sirka(&self) -> usize;
    fn vyska(&self) -> usize;
    /// Riadok `y` (0 ≤ y < výška) – pri zdieľanom obraze počká na zverejnenie pásu.
    fn riadok(&self, y: usize) -> &[u8];
    /// Úsek riadkov obsahujúci riadok `y`: (vzorky, prvý riadok, počet riadkov, krok riadkov vo vzorkách) – riadok
    /// `prvý + i` začína na `i · krok` a má `sirka()` vzoriek; načítanie okna tak hľadá pás raz, nie pri každom
    /// riadku. Predvolene jeden riadok.
    fn usek(&self, y: usize) -> (&[u8], usize, usize, usize) {
        (self.riadok(y), y, 1, self.sirka())
    }
}

/// Pole roviny snímky (párne riadky = horné pole, nepárne = dolné) – referencia makrobloku poľa v MBAFF (8.4.2.1).
#[derive(Debug, Clone, Copy)]
pub struct PoleRoviny<P> {
    pub r: P,
    /// 0 horné pole, 1 dolné pole
    pub parita: usize,
}

impl<P: Rovina> Rovina for PoleRoviny<P> {
    fn sirka(&self) -> usize {
        self.r.sirka()
    }
    fn vyska(&self) -> usize {
        self.r.vyska() / 2
    }
    fn riadok(&self, y: usize) -> &[u8] {
        self.r.riadok(2 * y + self.parita)
    }

    /// Riadky tejto parity z úseku snímky (s dvojnásobným krokom).
    #[inline]
    fn usek(&self, y: usize) -> (&[u8], usize, usize, usize) {
        let (d, y0, n, k) = self.r.usek(2 * y + self.parita);
        // prvý riadok úseku s paritou poľa (úsek obsahuje riadok 2y + parita, teda aspoň jeden)
        let j0 = (y0 + self.parita) % 2;
        (&d[j0 * k..], (y0 + j0) / 2, (n - j0).div_ceil(2), 2 * k)
    }
}

/// Rovina zdieľaného obrazu: 0 jas, 1 Cb, 2 Cr.
#[derive(Debug, Clone, Copy)]
pub struct RovinaObrazu<'a> {
    pub obraz: &'a ZdielanyObraz,
    pub k: usize,
}

impl Rovina for RovinaObrazu<'_> {
    fn sirka(&self) -> usize {
        if self.k == 0 { self.obraz.sirka } else { self.obraz.sirka / 2 }
    }

    fn vyska(&self) -> usize {
        if self.k == 0 { self.obraz.vyska } else { self.obraz.vyska / 2 }
    }

    #[inline]
    fn riadok(&self, y: usize) -> &[u8] {
        let (r, w) = if self.k == 0 { (16, self.obraz.sirka) } else { (8, self.obraz.sirka / 2) };
        let p = self.obraz.pas(y / r);
        let d = match self.k {
            0 => &p.y,
            1 => &p.cb,
            _ => &p.cr,
        };
        &d[(y % r) * w..(y % r + 1) * w]
    }

    /// Celý pás (16 riadkov jasu alebo 8 riadkov farby).
    #[inline]
    fn usek(&self, y: usize) -> (&[u8], usize, usize, usize) {
        let r = if self.k == 0 { 16 } else { 8 };
        let p = self.obraz.pas(y / r);
        let d = match self.k {
            0 => &p.y,
            1 => &p.cb,
            _ => &p.cr,
        };
        (d, y / r * r, r, self.sirka())
    }
}

/// Rovina vlastnej snímky (bez čakania).
#[derive(Debug, Clone, Copy)]
pub struct RovinaSnimky<'a> {
    pub snimka: &'a Snimka,
    pub k: usize,
}

impl Rovina for RovinaSnimky<'_> {
    fn sirka(&self) -> usize {
        if self.k == 0 { self.snimka.sirka } else { self.snimka.sirka / 2 }
    }

    fn vyska(&self) -> usize {
        if self.k == 0 { self.snimka.vyska } else { self.snimka.vyska / 2 }
    }

    #[inline]
    fn riadok(&self, y: usize) -> &[u8] {
        let w = self.sirka();
        let d = match self.k {
            0 => &self.snimka.y,
            1 => &self.snimka.cb,
            _ => &self.snimka.cr,
        };
        &d[y * w..(y + 1) * w]
    }

    /// Celá rovina je jeden súvislý úsek.
    #[inline]
    fn usek(&self, _y: usize) -> (&[u8], usize, usize, usize) {
        let d = match self.k {
            0 => &self.snimka.y,
            1 => &self.snimka.cb,
            _ => &self.snimka.cr,
        };
        (d, 0, self.vyska(), self.sirka())
    }
}

impl ZdielanyObraz {
    pub fn novy(sirka: usize, vyska: usize) -> ZdielanyObraz {
        let pasov = vyska / 16;
        ZdielanyObraz {
            sirka,
            vyska,
            sirka_mb: sirka / 16,
            pasy: (0..pasov).map(|_| OnceLock::new()).collect(),
            zamok: Mutex::new(()),
            signal: Condvar::new(),
            hotovy: AtomicBool::new(false),
            kodovany_polami: false,
        }
    }

    /// Celý obraz naraz (náhradná snímka pri medzere vo frame_num, skúšky).
    pub fn zo_snimky(s: &Snimka, mapa: &[InfoMb]) -> ZdielanyObraz {
        let o = ZdielanyObraz::novy(s.sirka, s.vyska);
        for r in 0..o.pasy.len() {
            o.zverejni(r, s, mapa);
        }
        o.dokonci();
        o
    }

    pub fn pasov(&self) -> usize {
        self.pasy.len()
    }

    fn pas(&self, i: usize) -> &Pas {
        if let Some(p) = self.pasy[i].get() {
            return p;
        }
        let mut z = self.zamok.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(p) = self.pasy[i].get() {
                return p;
            }
            z = self.signal.wait(z).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Zverejní pás `r` zo snímky a mapy makroblokov (raz; ďalšie volanie sa ignoruje).
    pub fn zverejni(&self, r: usize, s: &Snimka, mapa: &[InfoMb]) {
        if r >= self.pasy.len() || self.pasy[r].get().is_some() {
            return;
        }
        let (w, wc) = (self.sirka, self.sirka / 2);
        let pas = Pas {
            y: s.y[r * 16 * w..(r + 1) * 16 * w].into(),
            cb: s.cb[r * 8 * wc..(r + 1) * 8 * wc].into(),
            cr: s.cr[r * 8 * wc..(r + 1) * 8 * wc].into(),
            mapa: mapa[r * self.sirka_mb..(r + 1) * self.sirka_mb].into(),
        };
        let _ = self.pasy[r].set(pas);
        let _z = self.zamok.lock().unwrap_or_else(|e| e.into_inner());
        self.signal.notify_all();
    }

    /// Núdzové dokončenie (pád vlákna obrazu): nezverejnené pásy sa zverejnia sivé, aby nikto nečakal navždy.
    pub fn dokonci_nudzovo(&self) {
        if self.je_hotovy() {
            return;
        }
        let s = Snimka::nova(self.sirka, self.vyska);
        let mapa = vec![InfoMb::default(); self.pocet_mb()];
        for r in 0..self.pasy.len() {
            self.zverejni(r, &s, &mapa);
        }
        self.dokonci();
    }

    /// Všetky pásy sú zverejnené.
    pub fn dokonci(&self) {
        self.hotovy.store(true, Ordering::Release);
    }

    pub fn je_hotovy(&self) -> bool {
        self.hotovy.load(Ordering::Acquire)
    }

    /// Pohybové údaje makrobloku `a` (počká na pás).
    pub fn mb(&self, a: usize) -> &InfoMb {
        &self.pas(a / self.sirka_mb).mapa[a % self.sirka_mb]
    }

    pub fn pocet_mb(&self) -> usize {
        self.sirka_mb * self.pasy.len()
    }

    /// Rovina `k` (0 jas, 1 Cb, 2 Cr).
    pub fn rovina(&self, k: usize) -> RovinaObrazu<'_> {
        RovinaObrazu { obraz: self, k }
    }

    /// Kópia celého obrazu ako snímka (počká na všetky pásy).
    pub fn snimka(&self) -> Snimka {
        let mut s = Snimka::nova(self.sirka, self.vyska);
        for k in 0..3 {
            let r = self.rovina(k);
            let w = r.sirka();
            let ciel = match k {
                0 => &mut s.y,
                1 => &mut s.cb,
                _ => &mut s.cr,
            };
            for y in 0..r.vyska() {
                ciel[y * w..(y + 1) * w].copy_from_slice(r.riadok(y));
            }
        }
        s
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::sync::Arc;

    /// Čitateľ v inom vlákne počká na pás, ktorý sa zverejní neskôr.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn cakanie_na_pas() {
        let mut s = Snimka::nova(32, 32);
        s.y[20 * 32 + 5] = 77;
        let mapa = vec![InfoMb::default(); 4];
        let o = Arc::new(ZdielanyObraz::novy(32, 32));
        o.zverejni(0, &s, &mapa);
        let o2 = o.clone();
        let citatel = std::thread::spawn(move || o2.rovina(0).riadok(20)[5]);
        std::thread::sleep(std::time::Duration::from_millis(20));
        o.zverejni(1, &s, &mapa);
        assert_eq!(citatel.join().unwrap(), 77);
        assert_eq!(o.snimka(), s);
    }
}

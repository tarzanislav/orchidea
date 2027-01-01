//! H489 – skúšobné pripájanie oddielov (len skúšky): oddiel `skuska:<priečinok>` sa „pripojí“ ako odkaz bodu na
//! priečinok a drží tie isté pravidlá ako jadro Linuxu pre blokové zariadenie (overené na 6.18 s ext4 cez loop):
//!
//! - ten istý súborový systém na **to isté miesto** druhýkrát → `EBUSY` (`do_add_mount`);
//! - zariadenie otvorené výlučne (`O_EXCL` – kontrola karty) alebo pripojené inde len na čítanie → `EBUSY`;
//! - iný súborový systém na to isté miesto prekryje predošlý, odpojenie ho odkryje.
//!
//! Skutočná cesta kódu ([`crate::s3::OddielKarty`], nastavenia, hlasitosť …) sa tak dá skúšať bez roota.

use crate::s3::OddielKarty;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

const PREDPONA: &str = "skuska:";
const EBUSY: i32 = 16;
const EINVAL: i32 = 22;

#[derive(Default)]
struct Stav {
    /// (bod, oddiel) v poradí pripojenia
    pripojenia: Vec<(String, String)>,
    /// koľko ďalších pokusov o pripojenie oddielu skončí `EBUSY`
    zaneprazdnene: HashMap<String, u32>,
    /// počet pokusov o pripojenie oddielu
    pokusy: HashMap<String, u32>,
}

static STAV: Mutex<Option<Stav>> = Mutex::new(None);

fn stav() -> MutexGuard<'static, Option<Stav>> {
    let mut g = STAV.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(Stav::default);
    g
}

pub fn je_skusobny(oddiel: &str) -> bool {
    oddiel.starts_with(PREDPONA)
}

/// Bod ukazuje na posledný pripojený oddiel, bez pripojenia je to prázdny priečinok.
fn prepoj(s: &Stav, bod: &str) -> io::Result<()> {
    let b = Path::new(bod);
    if b.is_symlink() {
        std::fs::remove_file(b)?;
    } else if b.is_dir() {
        std::fs::remove_dir(b)?;
    }
    match s.pripojenia.iter().rev().find(|(x, _)| x == bod) {
        Some((_, o)) => std::os::unix::fs::symlink(&o[PREDPONA.len()..], b),
        None => std::fs::create_dir_all(b),
    }
}

pub fn pripoj(oddiel: &str, bod: &str) -> io::Result<()> {
    let mut g = stav();
    let s = g.as_mut().expect("stav");
    *s.pokusy.entry(oddiel.into()).or_default() += 1;
    if let Some(n) = s.zaneprazdnene.get_mut(oddiel).filter(|n| **n > 0) {
        *n = n.saturating_sub(u32::from(*n != u32::MAX));
        return Err(io::Error::from_raw_os_error(EBUSY));
    }
    if s.pripojenia.iter().rev().find(|(b, _)| b == bod).is_some_and(|(_, o)| o == oddiel) {
        return Err(io::Error::from_raw_os_error(EBUSY));
    }
    s.pripojenia.push((bod.into(), oddiel.into()));
    prepoj(s, bod)
}

pub fn odpoj(bod: &str) -> io::Result<()> {
    let mut g = stav();
    let s = g.as_mut().expect("stav");
    let Some(i) = s.pripojenia.iter().rposition(|(b, _)| b == bod) else {
        return Err(io::Error::from_raw_os_error(EINVAL));
    };
    s.pripojenia.remove(i);
    prepoj(s, bod)
}

/// Body, na ktorých je niečo pripojené.
pub fn body() -> Vec<String> {
    stav().as_ref().map(|s| s.pripojenia.iter().map(|(b, _)| b.clone()).collect()).unwrap_or_default()
}

/// Skúšobná karta s dvoma oddielmi (priečinky); po skúške zmizne.
pub struct Karta {
    pub koren: PathBuf,
}

impl Karta {
    pub fn nova(meno: &str) -> Karta {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let koren = std::env::temp_dir().join(format!("klic-h489-{meno}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&koren);
        for p in ["p1", "p2"] {
            std::fs::create_dir_all(koren.join(p)).unwrap();
        }
        Karta { koren }
    }

    fn meno_oddielu(&self, p: &str) -> String {
        format!("{PREDPONA}{}", self.koren.join(p).display())
    }

    /// Oddiely v poradí R420 (dátový, potom prvý).
    pub fn oddiely(&self) -> OddielKarty {
        OddielKarty { oddiely: vec![self.meno_oddielu("p2"), self.meno_oddielu("p1")] }
    }

    /// Ďalších `n` pripojení dátového oddielu skončí `EBUSY` (`u32::MAX` = kým sa neuvoľní).
    pub fn zaneprazdni(&self, n: u32) {
        stav().as_mut().unwrap().zaneprazdnene.insert(self.meno_oddielu("p2"), n);
    }

    pub fn uvolni(&self) {
        self.zaneprazdni(0);
    }

    /// Počet pokusov o pripojenie dátového oddielu.
    pub fn pokusy(&self) -> u32 {
        stav().as_ref().unwrap().pokusy.get(&self.meno_oddielu("p2")).copied().unwrap_or(0)
    }

    /// Dátový oddiel ostane pripojený na `bod` (zvyšok po procese, ktorý skončil s otvorenou kartou).
    pub fn nechaj_zvysok(&self, bod: &str) {
        std::fs::create_dir_all(bod).unwrap();
        pripoj(&self.meno_oddielu("p2"), bod).unwrap();
    }
}

impl Drop for Karta {
    fn drop(&mut self) {
        let moje = [self.meno_oddielu("p1"), self.meno_oddielu("p2")];
        let zvysky: Vec<String> = stav()
            .as_ref()
            .map(|s| s.pripojenia.iter().filter(|(_, o)| moje.contains(o)).map(|(b, _)| b.clone()).collect())
            .unwrap_or_default();
        for b in zvysky {
            let _ = odpoj(&b);
        }
        let _ = std::fs::remove_dir_all(&self.koren);
    }
}

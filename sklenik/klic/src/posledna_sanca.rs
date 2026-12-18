//! **H302 (N0 H292a = K2 krok 1 H292b): posledná šanca** – zachytenie paniky vlákien procesu 1 (KLÍČ).
//!
//! Predtým išla panika vlákna procesu 1 (zberač, strážca siete, aktualizácia, zvuk …) len na stderr = sériová
//! linka; vlákno ticho zmizlo a v denníku nebolo nič. Teraz hook paniky zapíše jeden riadok
//! `PANIKA_VLAKNA n=… vlákno=… miesto=súbor:riadok` do denníka jadra (`/dev/kmsg`, úroveň chyba) a do záznamníka
//! pádov (`/dev/pmsg0` – prežije reštart), potom zavolá pôvodný hook (text ďalej na sériovú linku).
//!
//! Pravidlá pre proces 1 (pozor – keď spanikári hlavné vlákno, jadro hlási „Attempted to kill init“):
//! - **bez alokácie** – riadok sa skladá v pevnom poli 256 B (aj keď panika prišla pri nedostatku pamäte);
//! - **bez zámku, ktorý by mohol držať spanikárené vlákno** – zberaču ide riadok až z hlavnej slučky
//!   ([`vyber_pre_zberaca`]); tu len `try_lock`;
//! - **bez textu paniky** (súkromie ako H156 – v texte môže byť adresa či odpoveď servera), len meno vlákna a miesto;
//! - hook nesmie sám spanikáriť (žiadne indexovanie mimo poľa, `unwrap`).

use std::fmt::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

/// Dĺžka jedného riadku paniky (pevné pole, bez alokácie).
const DLZKA: usize = 256;

/// Denník jadra a záznamník pádov (v skúškach nikam – skúška nesmie písať do denníka počítača CI).
const KMSG: &str = if cfg!(test) { "/neexistuje/kmsg" } else { "/dev/kmsg" };
const PMSG: &str = if cfg!(test) { "/neexistuje/pmsg0" } else { "/dev/pmsg0" };

/// Paník od štartu procesu (číslo `n=` v riadku).
static POCET: AtomicU32 = AtomicU32::new(0);

/// **H328:** paník vlákien od štartu procesu (údaj posudku zdravia skúšanej verzie).
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
pub fn pocet() -> u32 {
    POCET.load(Ordering::Relaxed)
}

/// Posledný riadok paniky pre zberača – vyberie ho hlavná slučka ([`vyber_pre_zberaca`]).
static PRE_ZBERACA: Mutex<Option<([u8; DLZKA], usize)>> = Mutex::new(None);

/// Riadok v pevnom poli; čo sa nezmestí, sa odreže (na hranici znaku UTF-8).
pub(crate) struct PevnyRiadok {
    buf: [u8; DLZKA],
    dlzka: usize,
}

impl PevnyRiadok {
    pub(crate) const fn novy() -> PevnyRiadok {
        PevnyRiadok { buf: [0; DLZKA], dlzka: 0 }
    }

    pub(crate) fn bajty(&self) -> &[u8] {
        self.buf.get(..self.dlzka).unwrap_or(&[])
    }

    /// Koniec riadku do miesta, ktoré `write_str` nechal voľné.
    fn koniec(&mut self) {
        if let Some(b) = self.buf.get_mut(self.dlzka) {
            *b = b'\n';
            self.dlzka += 1;
        }
    }

    fn text(&self) -> &str {
        std::str::from_utf8(self.bajty()).unwrap_or("")
    }
}

impl std::fmt::Write for PevnyRiadok {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        // posledný bajt nechať pre `\n`
        let volne = DLZKA.saturating_sub(1).saturating_sub(self.dlzka);
        let mut n = s.len().min(volne);
        while n > 0 && !s.is_char_boundary(n) {
            n -= 1;
        }
        if let (Some(ciel), Some(zdroj)) =
            (self.buf.get_mut(self.dlzka..self.dlzka + n), s.as_bytes().get(..n))
        {
            ciel.copy_from_slice(zdroj);
            self.dlzka += n;
        }
        Ok(())
    }
}

/// Text riadku paniky (bez predpony a konca riadku) – rovnaký do denníka, záznamníka pádov aj zberaču.
pub(crate) fn zloz(r: &mut PevnyRiadok, n: u32, vlakno: &str, subor: &str, riadok: u32) {
    let _ = write!(r, "PANIKA_VLAKNA n={n} vlákno={vlakno} miesto={subor}:{riadok} (H302)");
}

/// Riadok pre `/dev/kmsg`: úroveň 3 (chyba) – samomeranie a R115 berú varovania a chyby.
pub(crate) fn riadok_kmsg(n: u32, vlakno: &str, subor: &str, riadok: u32) -> PevnyRiadok {
    let mut r = PevnyRiadok::novy();
    let _ = r.write_str("<3>KLÍČ: ");
    zloz(&mut r, n, vlakno, subor, riadok);
    r.koniec();
    r
}

/// Riadok pre `/dev/pmsg0` – čas od štartu ako `hlas` (`[h:mm:ss] …`).
pub(crate) fn riadok_pmsg(uptime_s: u64, n: u32, vlakno: &str, subor: &str, riadok: u32) -> PevnyRiadok {
    let mut r = PevnyRiadok::novy();
    let _ = write!(r, "[{}:{:02}:{:02}] ", uptime_s / 3600, uptime_s / 60 % 60, uptime_s % 60);
    zloz(&mut r, n, vlakno, subor, riadok);
    r.koniec();
    r
}

/// Sekundy od štartu z `/proc/uptime` bez alokácie (pole na zásobníku).
fn uptime_s() -> u64 {
    use std::io::Read;
    let mut b = [0u8; 64];
    let Ok(mut f) = std::fs::File::open("/proc/uptime") else {
        return 0;
    };
    let n = f.read(&mut b).unwrap_or(0);
    b.get(..n)
        .unwrap_or(&[])
        .iter()
        .take_while(|c| c.is_ascii_digit())
        .fold(0u64, |a, c| a.saturating_mul(10).saturating_add(u64::from(c - b'0')))
}

fn zapis(cesta: &str, bajty: &[u8]) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(cesta) {
        // jeden zápis = jeden záznam
        let _ = f.write_all(bajty);
    }
}

/// Zapne hook paniky v procese 1 (volá `linux::spusti` hneď na začiatku). Pôvodný hook ostáva (sériová linka).
pub fn zapni() {
    let povodny = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let n = POCET.fetch_add(1, Ordering::Relaxed).saturating_add(1);
        let vlakno = std::thread::current();
        let meno = vlakno.name().unwrap_or("?");
        let (subor, riadok) = info.location().map_or(("?", 0), |m| (m.file(), m.line()));
        zapis(KMSG, riadok_kmsg(n, meno, subor, riadok).bajty());
        zapis(PMSG, riadok_pmsg(uptime_s(), n, meno, subor, riadok).bajty());
        // zberaču až z hlavnej slučky – tu len bez čakania (vlákno mohlo spanikáriť pri zámku)
        if let Ok(mut z) = PRE_ZBERACA.try_lock() {
            let mut r = PevnyRiadok::novy();
            zloz(&mut r, n, meno, subor, riadok);
            *z = Some((r.buf, r.dlzka));
        }
        povodny(info);
    }));
}

/// **H302 (K5 H292b):** zámok po panike („otrávený“) – jedna obnova a jeden riadok denníka
/// `ZAMOK_OTRAVENY miesto=súbor:riadok` (denník jadra, úroveň varovanie, a záznamník pádov). Predtým sa na 26
/// miestach funkcia ticho a natrvalo vypla (napr. zberač po panike pri držaní stavu už nič neposlal).
/// Po obnove sa príznak otrávenia zmaže – ďalšie zamknutia sú bežné, riadok ide len raz za jednu paniku.
#[track_caller]
pub(crate) fn zamkni<T: ?Sized>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(e) => {
            let miesto = std::panic::Location::caller();
            let mut k = PevnyRiadok::novy();
            let _ = k.write_str("<4>KLÍČ: ");
            zloz_zamok(&mut k, miesto.file(), miesto.line());
            k.koniec();
            zapis(KMSG, k.bajty());
            let mut p = PevnyRiadok::novy();
            let s = uptime_s();
            let _ = write!(p, "[{}:{:02}:{:02}] ", s / 3600, s / 60 % 60, s % 60);
            zloz_zamok(&mut p, miesto.file(), miesto.line());
            p.koniec();
            zapis(PMSG, p.bajty());
            m.clear_poison();
            e.into_inner()
        }
    }
}

fn zloz_zamok(r: &mut PevnyRiadok, subor: &str, riadok: u32) {
    let _ = write!(r, "ZAMOK_OTRAVENY miesto={subor}:{riadok} – obnovený (H302)");
}

/// Posledný riadok paniky, ktorý ešte nešiel zberaču (hlavná slučka, raz za minútu).
pub fn vyber_pre_zberaca() -> Option<String> {
    let (buf, dlzka) = PRE_ZBERACA.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    let r = PevnyRiadok { buf, dlzka };
    Some(r.text().to_string())
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn h302_riadky_paniky() {
        let k = riadok_kmsg(1, "zberac", "sklenik/klic/src/zber.rs", 172);
        assert_eq!(
            k.text(),
            "<3>KLÍČ: PANIKA_VLAKNA n=1 vlákno=zberac miesto=sklenik/klic/src/zber.rs:172 (H302)\n"
        );
        let p = riadok_pmsg(3725, 2, "strazca-siete", "a.rs", 9);
        assert_eq!(p.text(), "[1:02:05] PANIKA_VLAKNA n=2 vlákno=strazca-siete miesto=a.rs:9 (H302)\n");
    }

    #[test]
    fn h302_dlhy_riadok_sa_odreze_na_hranici_znaku() {
        let dlhe = "č".repeat(300);
        let r = riadok_kmsg(1, &dlhe, &dlhe, 1);
        assert_eq!(r.bajty().len(), DLZKA, "255 B + koniec riadku");
        assert!(r.text().ends_with("č\n"), "celé znaky a koniec riadku");
    }

    /// Otrávený zámok: obnova raz (príznak zmazaný), stav ostane, ďalšie zamknutie bežné.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn h302_otraveny_zamok_sa_obnovi() {
        let m = std::sync::Arc::new(Mutex::new(5u32));
        let m2 = m.clone();
        let _ = std::thread::spawn(move || {
            let mut g = m2.lock().unwrap_or_else(|e| e.into_inner());
            *g = 6;
            panic!("skúška zámku H302");
        })
        .join();
        assert!(m.is_poisoned());
        assert_eq!(*zamkni(&m), 6, "stav pred panikou ostáva");
        assert!(!m.is_poisoned(), "jedna obnova – príznak zmazaný");
        *zamkni(&m) += 1;
        assert_eq!(*zamkni(&m), 7);
        let mut r = PevnyRiadok::novy();
        zloz_zamok(&mut r, "sklenik/klic/src/zber.rs", 172);
        assert_eq!(r.text(), "ZAMOK_OTRAVENY miesto=sklenik/klic/src/zber.rs:172 – obnovený (H302)");
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn h302_hook_zapise_a_vyda_riadok_zberacu() {
        // hook je pre celý proces skúšok – len over, že panika v pomenovanom vlákne prejde a riadok ostane
        zapni();
        // iná skúška môže medzitým spanikáriť tiež (súbežné skúšky) – najviac 5 pokusov
        let r = (0..5)
            .map(|_| {
                let _ = std::thread::Builder::new()
                    .name("skuska-paniky".into())
                    .spawn(|| panic!("skúška H302"))
                    .map(|h| h.join());
                vyber_pre_zberaca().unwrap_or_default()
            })
            .find(|r| r.contains("vlákno=skuska-paniky"))
            .unwrap_or_default();
        assert!(r.starts_with("PANIKA_VLAKNA n=") && r.contains("vlákno=skuska-paniky"), "{r}");
        assert!(!r.contains("skúška H302"), "bez textu paniky");
    }
}

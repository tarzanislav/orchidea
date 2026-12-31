//! **H497 (V1 kontroly H496): Domov zobudí správcu systému.** Správca číta výstup Domova raz za prebudenie hlavnej
//! slučky; tá čakala v `poll` len na jadro, vstupy a CEC – odpoveď na otázku (OK na „Vypnúť“), žiadosť o ponuku
//! vypnutia, začiatok filmu či časovač ležali 0 až 1 s. Vlákno, ktoré riadky Domova číta, teraz po takom riadku
//! zazvoní ([`Zvonec::zazvon`]): jeden bajt do rúry, ktorej čítací koniec je v `poll` slučky ([`Budik::fd`]). Riadky,
//! ktoré len idú do denníka, nezvonia – v pokoji žiadne prebudenie navyše.

use std::io::{PipeReader, PipeWriter, Read, Write};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
struct Stav {
    /// v rúre je (alebo hneď bude) jeden bajt
    zvoni: AtomicBool,
    /// druhý koniec skončil – rúra sa už nesleduje (zavretý koniec by `poll` budil stále)
    koniec: AtomicBool,
    /// prvé nevybavené zazvonenie (meranie odpovede správcu)
    od: Mutex<Option<Instant>>,
}

/// Koniec vlákna, ktoré číta výstup Domova.
#[derive(Debug)]
pub struct Zvonec {
    rura: PipeWriter,
    stav: Arc<Stav>,
}

/// Koniec hlavnej slučky správcu systému.
#[derive(Debug)]
pub struct Budik {
    rura: PipeReader,
    stav: Arc<Stav>,
}

/// Dvojica zvonec a budík.
pub fn novy() -> std::io::Result<(Zvonec, Budik)> {
    let (citac, pisac) = std::io::pipe()?;
    let stav = Arc::new(Stav::default());
    Ok((Zvonec { rura: pisac, stav: stav.clone() }, Budik { rura: citac, stav }))
}

impl Zvonec {
    /// Zobudí slučku (volať až po odoslaní riadku do kanála – slučka po prebudení číta kanál).
    pub fn zazvon(&mut self) {
        self.stav.od.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Instant::now);
        if !self.stav.zvoni.swap(true, Ordering::AcqRel) {
            let _ = self.rura.write_all(&[1]);
        }
    }
}

impl Drop for Zvonec {
    fn drop(&mut self) {
        // Domov skončil – slučka sa zobudí (zavretý koniec rúry) a potom ju už nesleduje
        self.stav.koniec.store(true, Ordering::Release);
    }
}

impl Budik {
    /// Popisovač do `poll`; `None` = Domov skončil.
    pub fn fd(&self) -> Option<i32> {
        (!self.stav.koniec.load(Ordering::Acquire)).then(|| self.rura.as_raw_fd())
    }

    /// Vyberie zazvonenie (volať pred čítaním kanála) a povie, ako dlho čakalo. Bez zazvonenia žiadne volanie jadra.
    pub fn vyber(&mut self) -> Option<Duration> {
        if !self.stav.zvoni.load(Ordering::Acquire) {
            return None;
        }
        // bajt už je v rúre alebo ho zvonec práve píše – čítanie nečaká na človeka
        let _ = self.rura.read(&mut [0u8; 1]);
        self.stav.zvoni.store(false, Ordering::Release);
        self.stav.od.lock().unwrap_or_else(|e| e.into_inner()).take().map(|t| t.elapsed())
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::sync::mpsc;

    /// Falošný Domov: riadok príde, slučka spí v `poll` najviac 1 s – odpoveď do 50 ms (predtým 0 až 1 s); dve
    /// zazvonenia pred prebudením sú jedno; po konci Domova sa rúra nesleduje.
    #[test]
    fn h497_odpoved_domova_zobudi_slucku() {
        let (mut zvonec, mut budik) = novy().unwrap();
        let (tx, rx) = mpsc::channel::<&str>();
        let udalosti = crate::sys::Udalosti::skusobne();
        assert_eq!(budik.vyber(), None, "bez zazvonenia nič");
        let vlakno = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            let t = Instant::now();
            tx.send("ODPOVED id=1 volba=vypnut").unwrap();
            zvonec.zazvon();
            tx.send("PREHRAVANIE 0").unwrap();
            zvonec.zazvon();
            t
        });
        let (_, pripravene, _) = udalosti.cakaj_so_vstupmi(1_000, &mut [], &[budik.fd().unwrap()]);
        let zobudene = Instant::now();
        let odoslane = vlakno.join().unwrap();
        assert!(pripravene);
        assert!(zobudene.saturating_duration_since(odoslane) < Duration::from_millis(50));
        assert!(budik.vyber().is_some());
        assert_eq!(rx.try_iter().count(), 2);
        assert_eq!(budik.vyber(), None, "dve zazvonenia = jedno prebudenie");
        assert_eq!(budik.fd(), None, "Domov skončil – rúra by budila stále");
    }
}

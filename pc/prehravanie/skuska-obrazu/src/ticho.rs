// SPDX-License-Identifier: Apache-2.0
//! Prehráva ticho a meria, ako presne ide zvuková karta: podľa jej hodín sa bude riadiť obraz.

use orchidea_media::r5::{FormatVzoriekHdmi, NastavenieHdmi};
use orchidea_prehravanie::meranie::ChodHodin;
use orchidea_prehravanie::windows::zvuk::{ChybaZvuku, Com, PrudZvuku, Rezim, najdi_vystup};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

const HZ: u32 = 48_000;

pub struct Ticho {
    stoj: Arc<AtomicBool>,
    vlakno: JoinHandle<Result<String, ChybaZvuku>>,
}

impl Ticho {
    pub fn spusti() -> Self {
        let stoj = Arc::new(AtomicBool::new(false));
        let s = stoj.clone();
        Self { stoj, vlakno: thread::spawn(move || hraj(&s)) }
    }

    /// Zastaví a vráti riadok do výsledku.
    pub fn skonci(self) -> String {
        self.stoj.store(true, Ordering::Relaxed);
        match self.vlakno.join() {
            Ok(Ok(t)) => t,
            Ok(Err(e)) => format!("hodiny zvuku: {e}"),
            Err(_) => "hodiny zvuku: meranie zlyhalo".into(),
        }
    }
}

fn hraj(stoj: &AtomicBool) -> Result<String, ChybaZvuku> {
    let _com = Com::zapni()?;
    let vystup = najdi_vystup(Rezim::Zdielany, None)?;
    let mut p = PrudZvuku::otvor(
        &vystup,
        &NastavenieHdmi {
            format: FormatVzoriekHdmi::S16Le,
            frekvencia: HZ,
            kanalov: 2,
            pridelenie_cta: 0,
            stav_kanala: [0; 24],
            priechod: None,
        },
    )?;
    let ticho = vec![0u8; HZ as usize * p.bajtov_na_ramec()];
    let mut merania = Vec::new();
    let mut budeni = 0u32;
    while !stoj.load(Ordering::Relaxed) {
        while p.zapis(&ticho)? > 0 {}
        p.rozbehni()?;
        let m = p.meranie()?;
        let zaznelo = m.odovzdanych_ramcov.saturating_sub(m.oneskorenie_ramcov);
        budeni += 1;
        // prvá sekunda je rozbeh
        if zaznelo > u64::from(HZ) {
            merania.push((m.monotonny_ns as f64 / 1e9, zaznelo as f64 / f64::from(HZ)));
        }
        thread::sleep(p.cakanie()?);
    }
    let Some(c) = ChodHodin::z(&merania) else { return Ok("hodiny zvuku: málo meraní".into()) };
    Ok(format!(
        "hodiny zvuku: {:+.0} milióntin oproti počítaču, odchýlka merania najviac {:.2} ms, meraní {}, prebudení {}, \
         vynechaní {}",
        c.ppm,
        c.odchylka_ms,
        merania.len(),
        budeni,
        p.podteceni()
    ))
}

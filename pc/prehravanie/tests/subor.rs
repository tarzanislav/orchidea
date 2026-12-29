// SPDX-License-Identifier: Apache-2.0
//! Skutočný súbor cez celú cestu okrem okna: kontajner, dekodér na vlastnom vlákne, zvuková karta, hodiny. Spúšťa sa
//! ručne so súborom v `ORCHIDEA_SUBOR`:
//! `cargo test --test subor -- --ignored --nocapture`.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::panic)]

use orchidea_media::limity::Limity;
use orchidea_media::prehravanie::VolbyPrehravania;
use orchidea_media::r5::Obnova;
use orchidea_prehravanie::dekodovanie::{Pozicana, VlaknoDekodera};
use orchidea_prehravanie::prehravac::{Faza, Slucka};
use orchidea_prehravanie::softver::{SnimkaPamate, SoftverH264};
use orchidea_prehravanie::vystup::{Platno, Ukazane};
use orchidea_prehravanie::windows::cas;
use orchidea_prehravanie::windows::zvuk::{Com, Rezim, ZvukovkaWindows};
use std::time::Duration;

const MS: i64 = 1_000_000;
const OBNOVA: i64 = 16_666_667;

#[derive(Default)]
struct Pocita(u64);

impl Platno<Pozicana<SnimkaPamate>> for Pocita {
    fn ukaz(&mut self, s: &Pozicana<SnimkaPamate>) -> Result<Ukazane, String> {
        assert!(s.snimka().is_some_and(|s| s.sirka > 0 && !s.jas().is_empty()));
        self.0 += 1;
        Ok(Ukazane::Cela)
    }
}

#[test]
#[ignore = "potrebuje súbor a zvukový výstup"]
fn prehra_subor() {
    let cesta = std::env::var("ORCHIDEA_SUBOR").unwrap();
    let _com = Com::zapni().unwrap();
    let mut s: Slucka<VlaknoDekodera<SnimkaPamate>, Pocita> = Slucka::nova(
        Box::new(move || {
            let z = orchidea_media::zdroj::SuborovyZdroj::otvor(&cesta).map_err(|e| e.to_string())?;
            orchidea_media::kontajner::otvor(z, Limity::default()).map_err(|e| e.to_string())
        }),
        Box::new(ZvukovkaWindows::nova(Rezim::Zdielany)),
        Box::new(|_, _| Ok(VlaknoDekodera::spusti(|| Ok(SoftverH264::default()), || ()))),
        Pocita::default(),
        VolbyPrehravania::default(),
    );
    let zaciatok = cas::teraz_ns();
    s.zacni(0, zaciatok);
    println!("otvorené po {} ms", (cas::teraz_ns() - zaciatok) / MS);
    let (mut krokov, mut posunute, mut hlasenie) = (0u32, false, 0);
    // poloha a čas, od ktorých sa meria chod
    let mut od: Option<(i64, i64)> = None;
    loop {
        let t = cas::teraz_ns();
        let c = s.krok(
            t,
            od.is_some().then_some(Obnova { monotonny_ns: (t / OBNOVA + 2) * OBNOVA, perioda_ns: OBNOVA }),
        );
        krokov += 1;
        let stav = s.stav(t);
        if t - hlasenie > 1_000 * MS {
            hlasenie = t;
            println!("{:?} {} ms, snímok {}, {:?}", stav.faza, stav.poloha_ns / MS, s.platno().0, stav.pocty);
        }
        match stav.faza {
            Faza::Hra if od.is_none() => {
                println!("hrá po {} ms, {:?}", (t - zaciatok) / MS, stav.upozornenie);
                od = Some((t, stav.poloha_ns));
            }
            Faza::Hra => {
                let (t0, p0) = od.unwrap();
                if t - t0 > 3_000 * MS && !posunute {
                    let chyba = (stav.poloha_ns - p0) - (t - t0);
                    println!("po 3 s je poloha oproti hodinám {} ms", chyba / MS);
                    assert!(chyba.abs() < 60 * MS);
                    posunute = true;
                    let trvanie = stav.trvanie_ns.unwrap();
                    s.posun(trvanie - 2_000 * MS, t);
                    println!("posun trval {} ms", (cas::teraz_ns() - t) / MS);
                }
            }
            Faza::Skoncene => break,
            Faza::Chyba(e) => panic!("{e}"),
            _ => {}
        }
        let spat = if c.obnovy.is_some() {
            Duration::from_nanos((OBNOVA - t % OBNOVA) as u64)
        } else {
            Duration::from_millis(2)
        };
        std::thread::sleep(c.najviac.map_or(spat, |n| n.min(spat)));
    }
    let trvalo = (cas::teraz_ns() - zaciatok) / MS;
    let stav = s.stav(cas::teraz_ns());
    println!("koniec po {trvalo} ms, krokov {krokov}, snímok {}, {:?}", s.platno().0, stav.pocty);
    assert!((5_000..6_500).contains(&trvalo), "{trvalo}");
    assert_eq!(stav.pocty.skokov_hodin, 0);
}

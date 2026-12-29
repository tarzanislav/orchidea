// SPDX-License-Identifier: Apache-2.0
//! Prvé obrázkové titulky (vysielanie DVB alebo DVD) zo súboru nakreslené na čierny podklad – pre nezávislého rozhodcu
//! FFmpeg (`nastroje/dvb_rozhodca.py`, `nastroje/dvd_rozhodca.py`).
//!
//! `dvb_vzorka <film.ts alebo .mkv> <výstup.rgb>`: zapíše obraz RGB 8 bitov a vypíše jeho rozmer.

use orchidea_formaty::dvb_titulky::DekoderDvb;
use orchidea_formaty::pgs::Zobrazenie;
use orchidea_formaty::vobsub::DekoderVobSub;
use orchidea_media::kontajner;
use orchidea_media::limity::Limity;
use orchidea_media::stopa::Kodek;
use orchidea_media::zdroj::SuborovyZdroj;
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let a: Vec<String> = std::env::args().collect();
    let [_, film, vystup] = &a[..] else { return Err("dvb_vzorka <film> <výstup.rgb>".into()) };
    let mut k = kontajner::otvor(SuborovyZdroj::otvor(film)?, Limity::default())?;
    let i = k.stopy().iter().position(|s| matches!(s.kodek, Kodek::DvbTitulky | Kodek::VobSub));
    let i = i.ok_or("film nemá obrázkové titulky")?;
    let s = &k.stopy()[i];
    let dvd = (s.kodek == Kodek::VobSub).then(|| DekoderVobSub::novy(&s.konfiguracia));
    let mut dvb = DekoderDvb::novy(&s.konfiguracia);
    while let Some(p) = k.dalsi_paket()? {
        if p.stopa != i {
            continue;
        }
        let strany: Vec<Zobrazenie> = match &dvd {
            Some(d) => d.paket(&p.data).into_iter().map(|z| z.zobrazenie).collect(),
            None => dvb.paket(&p.data).into_iter().map(|s| s.zobrazenie).collect(),
        };
        if let Some(z) = strany.iter().find(|z| !z.obrazky.is_empty()) {
            std::fs::write(vystup, nakresli(z))?;
            println!("{} {} {}", z.video.0, z.video.1, z.obrazky.len());
            return Ok(());
        }
    }
    Err("film nemá žiadnu stranu titulkov".into())
}

fn nakresli(z: &Zobrazenie) -> Vec<u8> {
    let (sirka, vyska) = (usize::from(z.video.0), usize::from(z.video.1));
    let mut rgb = vec![0u8; sirka * vyska * 3];
    for o in &z.obrazky {
        for (n, b) in o.argb.iter().enumerate() {
            let s = usize::from(o.sirka);
            let kde = ((usize::from(o.y) + n / s) * sirka + usize::from(o.x) + n % s) * 3;
            for (j, posun) in [16, 8, 0].into_iter().enumerate() {
                rgb[kde + j] = ((((b >> posun) & 255) * (b >> 24) + 127) / 255) as u8;
            }
        }
    }
    rgb
}

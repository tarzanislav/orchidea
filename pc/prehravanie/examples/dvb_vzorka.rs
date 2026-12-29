// SPDX-License-Identifier: Apache-2.0
//! Prvá strana titulkov DVB zo súboru nakreslená na čierny podklad – pre nezávislého rozhodcu FFmpeg
//! (`nastroje/dvb_rozhodca.py`).
//!
//! `dvb_vzorka <film.ts alebo .mkv> <výstup.rgb>`: zapíše obraz RGB 8 bitov a vypíše jeho rozmer.

use orchidea_formaty::dvb_titulky::DekoderDvb;
use orchidea_media::kontajner;
use orchidea_media::limity::Limity;
use orchidea_media::stopa::Kodek;
use orchidea_media::zdroj::SuborovyZdroj;
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let a: Vec<String> = std::env::args().collect();
    let [_, film, vystup] = &a[..] else { return Err("dvb_vzorka <film> <výstup.rgb>".into()) };
    let mut k = kontajner::otvor(SuborovyZdroj::otvor(film)?, Limity::default())?;
    let i = k.stopy().iter().position(|s| s.kodek == Kodek::DvbTitulky).ok_or("film nemá titulky DVB")?;
    let mut d = DekoderDvb::novy(&k.stopy()[i].konfiguracia);
    while let Some(p) = k.dalsi_paket()? {
        if p.stopa != i {
            continue;
        }
        for s in d.paket(&p.data) {
            let z = s.zobrazenie;
            if z.obrazky.is_empty() {
                continue;
            }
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
            std::fs::write(vystup, rgb)?;
            println!("{sirka} {vyska} {} {}", z.obrazky.len(), s.trva_s);
            return Ok(());
        }
    }
    Err("film nemá žiadnu stranu titulkov".into())
}

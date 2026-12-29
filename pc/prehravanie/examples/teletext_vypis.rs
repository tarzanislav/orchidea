// SPDX-License-Identifier: Apache-2.0
//! Teletextové titulky zo súboru ako text – pre nezávislého rozhodcu (`nastroje/teletext_rozhodca.py`).
//!
//! `teletext_vypis <film.ts>`: každá strana, ktorej text sa zmenil, je blok riadkov; za blokom je riadok `--`.

use orchidea_formaty::teletext::DekoderTeletextu;
use orchidea_media::kontajner;
use orchidea_media::limity::Limity;
use orchidea_media::stopa::Stopa;
use orchidea_media::zdroj::SuborovyZdroj;
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let film = std::env::args().nth(1).ok_or("teletext_vypis <film.ts>")?;
    let mut k = kontajner::otvor(SuborovyZdroj::otvor(&film)?, Limity::default())?;
    let i = k.stopy().iter().position(Stopa::je_teletext).ok_or("film nemá teletext")?;
    let mut d = DekoderTeletextu::novy(&k.stopy()[i].konfiguracia);
    let mut naposledy = None;
    while let Some(p) = k.dalsi_paket()? {
        if p.stopa != i {
            continue;
        }
        for s in d.paket(&p.data) {
            if naposledy.as_ref() == Some(&s) {
                continue;
            }
            for r in &s.riadky {
                println!("{}", r.useky.iter().map(|u| u.1.as_str()).collect::<String>());
            }
            println!("--");
            naposledy = Some(s);
        }
    }
    Ok(())
}

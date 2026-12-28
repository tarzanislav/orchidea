// SPDX-License-Identifier: Apache-2.0
//! **Skúška dekódovania grafickou kartou:** ukážky dekóduje karta, snímky sa prečítajú späť a porovnajú s odtlačkami.
//! Výsledok neobsahuje názov karty ani počítača.

use super::grafika::Grafika;
use super::h264::DekoderH264;
use super::hevc::DekoderHevc;
use super::karta::SnimkaKarty;
use crate::dekodovanie::Dekodovac;
use crate::ukazky::{Odtlacok, Rovina, UKAZKY, Ukazka, Vysledok, porovnaj};
use std::time::Instant;
use windows::core::{Error, Result};

/// Vyskúša jednu ukážku. Každá má vlastné zariadenie: keby ju karta nezvládla, ďalšie to neovplyvní. Vráti aj trvanie
/// jednej snímky v milisekundách (spolu s čítaním späť, prehrávanie je rýchlejšie).
pub fn vyskusaj(u: &Ukazka) -> (Vysledok, f64) {
    let g = match Grafika::nova() {
        Ok(g) if g.softverova => {
            return (Vysledok::Nevie("počítač nemá grafickú kartu alebo jej ovládač".into()), 0.0);
        }
        Ok(g) => g,
        Err(e) => return (Vysledok::Chyba(e.to_string()), 0.0),
    };
    let od = Instant::now();
    let v = prejdi(&g, u);
    // SAFETY: platné zariadenie
    let v = match unsafe { g.zariadenie.GetDeviceRemovedReason() } {
        Ok(()) => v,
        Err(e) => Vysledok::Chyba(format!("karta pri skúške prestala pracovať: {e}")),
    };
    (v, od.elapsed().as_secs_f64() * 1000.0 / u.pakety().len() as f64)
}

/// Všetky ukážky za sebou; `po` dostane poradie a výsledok hneď po každej.
pub fn vsetky(mut po: impl FnMut(usize, &Ukazka, &Vysledok, f64)) {
    for (i, u) in UKAZKY.iter().enumerate() {
        let (v, ms) = vyskusaj(u);
        po(i, u, &v, ms);
    }
}

fn prejdi(g: &Grafika, u: &Ukazka) -> Vysledok {
    let mut d: Box<dyn Dekodovac<Snimka = SnimkaKarty>> =
        if u.hevc { Box::new(DekoderHevc::novy(g)) } else { Box::new(DekoderH264::novy(g)) };
    let mut prislo = Vec::new();
    let mut von = Vec::new();
    let pakety = u.pakety();
    for i in 0..=pakety.len() {
        let v = match pakety.get(i) {
            Some(p) => d.paket(p, i as u64, false, &mut von),
            None => d.koniec(&mut von),
        };
        if let Err(e) = v {
            // odmietnutie hneď na začiatku = karta tento druh obrazu neponúka
            return if i == 0 {
                Vysledok::Nevie(e)
            } else {
                Vysledok::Chyba(format!("{}. obraz: {e}", i + 1))
            };
        }
        for (_, s) in von.drain(..) {
            match precitaj(&s, u.desat) {
                Ok(o) => prislo.push(o),
                Err(e) => return Vysledok::Chyba(format!("snímka sa nedá prečítať: {e}")),
            }
        }
    }
    porovnaj(&prislo, &u.odtlacky())
}

fn precitaj(s: &SnimkaKarty, desat: bool) -> Result<Odtlacok> {
    let z = *s.karta.zadanie();
    let mut data = s.karta.precitaj(s.miesto)?;
    let b = if desat { 2 } else { 1 };
    if desat {
        // dolných šesť bitov vzorky P010 nič neznamená
        data.chunks_exact_mut(2).for_each(|x| x[0] &= 0xC0);
    }
    let krok = z.sirka as usize * b;
    let [x, y, sirka, vyska] = s.vlastnosti.okno.map(|v| v as usize);
    let (jas, farba) = data.split_at(krok * z.vyska as usize);
    let jas = jas.get(y * krok + x * b..).unwrap_or_default();
    let farba = farba.get(y / 2 * krok + x * b..).unwrap_or_default();
    let r = |data| Rovina { data, krok };
    Odtlacok::novy(r(jas), r(farba), (sirka, vyska), desat).ok_or_else(Error::empty)
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Na počítači bez karty sa skúša, že program slušne odpovie; so skutočnou kartou musí každá ukážka sedieť alebo
    /// ju karta musí odmietnuť.
    #[test]
    fn karta_sedi_alebo_nevie() {
        vsetky(|_, u, v, ms| {
            println!("{}: {v} ({ms:.1} ms)", u.meno);
            assert!(matches!(v, Vysledok::Zhodne { .. } | Vysledok::Nevie(_)), "{}: {v}", u.meno);
        });
    }
}

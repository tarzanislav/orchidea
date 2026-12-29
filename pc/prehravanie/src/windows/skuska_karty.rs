// SPDX-License-Identifier: Apache-2.0
//! **Skúška dekódovania grafickou kartou:** ukážky dekóduje karta, snímky sa prečítajú späť a porovnajú s odtlačkami.
//! Z každého druhu obrazu sa jedna snímka aj nakreslí, pri 10 bitoch ako HDR10.
//! Výsledok neobsahuje názov karty ani počítača.

use super::grafika::Grafika;
use super::h264::DekoderH264;
use super::hevc::DekoderHevc;
use super::karta::SnimkaKarty;
use super::obraz::spat::rozdiel_kreslenia;
use crate::dekodovanie::Ktorykolvek;
use crate::karta_vie::{KartaVie, Skuska, Zapis};
use crate::ukazky::{Odtlacok, Rovina, UKAZKY, Ukazka, Vysledok, porovnaj, zhrn};
use std::path::Path;
use std::time::Instant;
use windows::Win32::Graphics::Direct3D11::ID3D11VideoDevice;
use windows::Win32::Graphics::Dxgi::IDXGIAdapter1;
use windows::core::{Error, Interface, Result};

/// Výsledok jednej ukážky na jednej karte.
#[derive(Debug, Clone)]
pub struct Riadok {
    /// poradie karty od 1; prvá je tá, na ktorej sa kreslí
    pub karta: usize,
    pub kariet: usize,
    pub meno: &'static str,
    pub vysledok: Vysledok,
    /// trvanie jednej snímky spolu s čítaním späť; prehrávanie je rýchlejšie
    pub ms: f64,
}

/// Rozdiel z 255, ktorý môže vzniknúť zaokrúhlením. Zámena rovín alebo zlý krok riadkov dá desiatky.
const ROZDIEL_KRESLENIA: u8 = 3;

/// Po toľkých nedokončených skúškach sa karta považuje za nespoľahlivú a dekóduje procesor.
const NEDOKONCENYCH: u32 = 2;

/// Všetky ukážky na všetkých kartách počítača (notebook máva dve); `po` dostane riadok hneď po každej. Vráti, ako
/// dopadla prvá karta, a zapamätá si to v súbore `zapis`. Bez grafickej karty nepríde nič.
pub fn vsetky(zapis: &Path, mut po: impl FnMut(Riadok)) -> Skuska {
    let karty = Grafika::karty();
    let mut prva = Skuska::default();
    for (i, k) in karty.iter().enumerate() {
        let v = na_karte(k, |u, vysledok, ms| {
            po(Riadok { karta: i + 1, kariet: karty.len(), meno: u.meno, vysledok: vysledok.clone(), ms });
        });
        if i == 0 {
            uloz(zapis, k, Zapis::Hotova(v));
            prva = v;
        }
    }
    prva
}

/// Zistí, čo má dekódovať karta, na ktorej sa kreslí. Skúša (asi sekundu) len prvýkrát a po výmene karty alebo
/// ovládača; výsledok je v súbore `zapis`. Volať mimo vlákna okna.
pub fn zisti(zapis: &Path) -> Skuska {
    let Some(k) = Grafika::karty().into_iter().next() else { return Skuska::default() };
    let stare = std::fs::read_to_string(zapis).unwrap_or_default();
    let nedokoncenych = match Zapis::precitaj(&stare, &podpis(&k)) {
        Zapis::Hotova(v) => return v,
        Zapis::Nedokoncena(n) => n,
        Zapis::Ziadny => 0,
    };
    // keby ovládač pri skúške zhadzoval celý program, nesmie sa to opakovať donekonečna; bez zápisu sa preto neskúša
    if nedokoncenych >= NEDOKONCENYCH || !uloz(zapis, &k, Zapis::Nedokoncena(nedokoncenych + 1)) {
        return if nedokoncenych >= NEDOKONCENYCH { Skuska::ZLYHALA } else { Skuska::default() };
    }
    let v = na_karte(&k, |_, _, _| ());
    uloz(zapis, &k, Zapis::Hotova(v));
    v
}

fn podpis(k: &IDXGIAdapter1) -> String {
    Grafika::podpis(k).unwrap_or_default()
}

fn uloz(zapis: &Path, k: &IDXGIAdapter1, z: Zapis) -> bool {
    std::fs::write(zapis, z.text(&podpis(k))).is_ok()
}

fn na_karte(k: &IDXGIAdapter1, mut po: impl FnMut(&Ukazka, &Vysledok, f64)) -> Skuska {
    let v: Vec<Vysledok> = UKAZKY
        .iter()
        .map(|u| {
            let (v, ms) = vyskusaj(k, u);
            po(u, &v, ms);
            v
        })
        .collect();
    zhrn(&v)
}

/// Každá ukážka má vlastné zariadenie: keby ju karta nezvládla, ďalšie to neovplyvní.
fn vyskusaj(k: &IDXGIAdapter1, u: &Ukazka) -> (Vysledok, f64) {
    let g = match Grafika::na_karte(k) {
        Ok(g) if g.zariadenie.cast::<ID3D11VideoDevice>().is_err() => {
            return (Vysledok::Nevie("ovládač karty nevie dekódovať video".into()), 0.0);
        }
        Ok(g) => g,
        // zariadenie s podporou videa ovládač nevytvorí
        Err(e) => return (Vysledok::Nevie(format!("ovládač karty nepodporuje video, {}", e.code())), 0.0),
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

fn prejdi(g: &Grafika, u: &Ukazka) -> Vysledok {
    let mut d: Ktorykolvek<SnimkaKarty> = if u.hevc {
        Box::new(DekoderHevc::novy(g, KartaVie::VSETKO))
    } else {
        Box::new(DekoderH264::novy(g))
    };
    let mut prislo = Vec::new();
    let mut von = Vec::new();
    let mut kreslenie = Vysledok::Zhodne { snimok: 0 };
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
            if prislo.is_empty() && u.prva_svojho_druhu() {
                kreslenie = nakresli(g, &s);
            }
            match precitaj(&s, u.desat) {
                Ok(o) => prislo.push(o),
                Err(e) => return Vysledok::Chyba(format!("snímka sa nedá prečítať: {e}")),
            }
        }
    }
    match porovnaj(&prislo, &u.odtlacky()) {
        Vysledok::Zhodne { snimok } if matches!(kreslenie, Vysledok::Zhodne { .. }) => {
            Vysledok::Zhodne { snimok }
        }
        // dekódovanie sedí, zlyhalo kreslenie
        Vysledok::Zhodne { .. } => kreslenie,
        zle => zle,
    }
}

fn nakresli(g: &Grafika, s: &SnimkaKarty) -> Vysledok {
    match rozdiel_kreslenia(g, s) {
        Ok(None | Some(0..=ROZDIEL_KRESLENIA)) => Vysledok::Zhodne { snimok: 1 },
        Ok(Some(r)) => Vysledok::Chyba(format!("snímka sa z karty kreslí inak, rozdiel {r} z 255")),
        Err(e) => Vysledok::Chyba(format!("snímka sa z karty nedá nakresliť: {e}")),
    }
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
        let zapis = std::env::temp_dir().join(format!("orchidea-karta-{}.txt", std::process::id()));
        println!("skutočných kariet: {}", Grafika::karty().len());
        // nezapamätaný výsledok, prečítaný výsledok a skúška na požiadanie musia hovoriť to isté
        let vie = (zisti(&zapis), zisti(&zapis));
        let v = vsetky(&zapis, |r| {
            println!("karta {} z {}, {}: {} ({:.1} ms)", r.karta, r.kariet, r.meno, r.vysledok, r.ms);
            assert!(matches!(r.vysledok, Vysledok::Zhodne { .. } | Vysledok::Nevie(_)), "{}", r.meno);
        });
        assert_eq!(vie, (v, v));
        if let Some(k) = Grafika::karty().first() {
            uloz(&zapis, k, Zapis::Nedokoncena(NEDOKONCENYCH));
            assert_eq!(zisti(&zapis), Skuska::ZLYHALA, "opakovane nedokončená skúška");
        }
        let _ = std::fs::remove_file(&zapis);
    }
}

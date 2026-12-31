// SPDX-License-Identifier: Apache-2.0
//! **Hudba v prehrávači:** ďalšia skladba pripravená vopred, voľby zvuku a stĺpce vizualizéra.
//!
//! 1. Slučka si kúsok pred koncom skladby vypýta ďalšiu ([`Uloha::TrebaDalsiu`]).
//! 2. Motor povie, čo v rade nasleduje; rad sa tým nepohne. Súbor sa na pozadí raz otvorí, aby sa disk roztočil a
//!    odhadla sa hlasitosť, a až potom ho dostane slučka.
//! 3. Keď ďalšia naozaj zaznie, stránka v tej istej udalosti vidí jej názov, dĺžku aj polohu a motor posunie rad
//!    ([`Uloha::Zaznela`]).
//!
//! Keď sa rad medzitým zmení, pripravené prestane platiť hneď v motore ([`orchidea_stahovac::prehravanie::Platnost`]);
//! správa [`Uloha::ZmenaRadu`] slučku len zobudí, aby si vypýtala inú.

use super::{Film, Ohlasene, Spolocne, Uloha, Vlakno, rozober, zamok, zdroj};
use lyra_ladenie::hudba::ZvukHudby;
use orchidea_media::json::Json;
pub use orchidea_prehravanie::odhad::PRED_ZACIATKOM;
use orchidea_prehravanie::odhad::{VOPRED, s_odhadom};
use orchidea_prehravanie::prehravac::nadvazanie::{Hudba, Nasledujuca};
use orchidea_prehravanie::prehravac::{Faza, Prikaz as Povel, Zdroj as ZdrojSlucky};
use orchidea_stahovac::prehravanie::{Dielo, HudbaDiela, Zdroj};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use super::super::stav::Vypnut;

/// Stĺpce sa posielajú najviac tridsaťkrát za sekundu.
const SNIMKA: Duration = Duration::from_millis(33);

/// Skladba otvorená vopred.
pub struct Vopred {
    cislo: u64,
    dielo: Dielo,
    zdroj: Arc<Mutex<ZdrojSlucky>>,
}

/// Čo o pripravenej skladbe uvidí stránka, keď zaznie.
#[derive(Debug, Clone)]
pub struct Pripravena {
    cislo: u64,
    co: Option<Json>,
    nazov: String,
    podnazov: Option<String>,
}

impl Ohlasene {
    /// Zaznela skladba pripravená pod týmto číslom. Susedov doplní motor, keď posunie rad.
    pub(super) fn zaznela(&mut self, cislo: u64) {
        let i = self.pripravene.iter().position(|p| p.cislo == cislo);
        if let Some(p) = i.map(|i| self.pripravene.swap_remove(i)) {
            (self.co, self.nazov, self.podnazov) = (p.co, p.nazov, p.podnazov);
        }
        self.pripravene.retain(|p| p.cislo > cislo);
    }
}

pub(super) fn zvuk(h: &HudbaDiela) -> ZvukHudby {
    ZvukHudby { vyrovnat: h.vyrovnat, ladenie: h.ladenie }
}

impl Vlakno {
    /// Slučke povie, že dielo je hudba, a zdroju pridá odhad hlasitosti (skladba zo súboru; druhý údaj hovorí, ako dlho
    /// smie trvať).
    pub(super) fn hudba(
        &mut self,
        h: &HudbaDiela,
        z: ZdrojSlucky,
        subor: Option<(PathBuf, Duration)>,
    ) -> (Hudba, ZdrojSlucky) {
        self.cislo += 1;
        let ovladanie = self.spolocne.ovladanie.clone();
        let hudba = Hudba {
            ovladanie: ovladanie.clone(),
            zvuk: zvuk(h),
            cislo: self.cislo,
            album: h.album,
            nadvazuje: h.potom.is_some(),
        };
        let z = match subor {
            Some((cesta, najdlhsie)) => s_odhadom(z, cesta, (ovladanie, self.cislo), najdlhsie),
            None => z,
        };
        (hudba, z)
    }

    /// Slučka chce vedieť, čo má hrať po tejto skladbe.
    pub(super) fn priprav_dalsiu(&mut self, poradie: u64) {
        let Some(f) = self.film.as_ref().filter(|f| f.poradie == poradie) else { return };
        let potom = f.potom.clone().filter(|_| !self.po_dieli());
        let otvorene = potom.and_then(|co| (self.otvor)(co, &|| self.spolocne.plati(poradie)).ok());
        let nasla_sa = otvorene.and_then(|d| match (&d.zdroj, d.hudba.clone()) {
            (Zdroj::Subor(cesta), Some(h)) => Some((cesta.clone(), h, d)),
            _ => None,
        });
        let Some((cesta, h, dielo)) = nasla_sa else { return self.povel(Povel::Dalsia(None)) };
        let (z, _) = zdroj(Zdroj::Subor(cesta.clone()), dielo.jazyky.clone());
        let (hudba, z) = self.hudba(&h, z, Some((cesta, VOPRED)));
        let vopred = Vopred { cislo: hudba.cislo, dielo, zdroj: Arc::new(Mutex::new(z)) };
        let posli = self.posli.clone();
        thread::spawn(move || {
            // prvé otvorenie môže čakať na disk; slučka by dovtedy nestíhala dopĺňať zvuk
            let ide = (vopred.zdroj.lock().unwrap_or_else(PoisonError::into_inner))(None).is_ok();
            let _ = posli.send(Uloha::Pripravena(poradie, ide.then(|| Box::new(vopred))));
        });
    }

    /// Súbor ďalšej skladby je otvorený, môže ho dostať slučka.
    pub(super) fn odovzdaj_dalsiu(&mut self, poradie: u64, v: Option<Box<Vopred>>) {
        let po_dieli = self.po_dieli();
        let Some(f) = self.film.as_mut().filter(|f| f.poradie == poradie) else { return };
        let nasledujuca = v.filter(|_| !po_dieli).and_then(|v| {
            let h = v.dielo.hudba.as_ref()?;
            let platnost = h.platnost.clone();
            let n = Nasledujuca {
                cislo: v.cislo,
                zdroj: v.zdroj.clone(),
                plati: Arc::new(move || platnost.plati()),
                album: h.album,
            };
            let p = Pripravena {
                cislo: v.cislo,
                co: v.dielo.co.as_deref().and_then(rozober),
                nazov: v.dielo.nazov.clone(),
                podnazov: v.dielo.podnazov.clone(),
            };
            // skôr než ju dostane slučka: zaznieť môže hneď
            zamok(&self.spolocne.ohlasene).pripravene.push(p);
            f.pripravene.push(*v);
            Some(n)
        });
        self.povel(Povel::Dalsia(nasledujuca));
    }

    /// Ďalšia skladba už znie. Motor posunie rad; čo hrá, sa tým zmeniť nemá, iba ak ju človek práve vtedy vyhodil.
    pub(super) fn zaznela(&mut self, poradie: u64, cislo: u64) {
        let Some(f) = self.film.as_mut().filter(|f| f.poradie == poradie) else { return };
        let Some(i) = f.pripravene.iter().position(|v| v.cislo == cislo) else { return };
        let v = f.pripravene.swap_remove(i);
        f.pripravene.retain(|v| v.cislo > cislo);
        f.prevezmi(v.dielo, &self.spolocne);
        let Some(krok) = f.po_konci.clone() else { return };
        let Ok(d) = (self.otvor)(krok, &|| self.spolocne.plati(poradie)) else { return };
        let co = d.co.as_deref().and_then(rozober);
        if co != zamok(&self.spolocne.ohlasene).co {
            return self.pokracuj(poradie, co);
        }
        self.spolocne.zmen(|o| (o.predosly, o.dalsi) = (d.predosly.clone(), d.dalsi.clone()));
        if let Some(f) = &mut self.film {
            f.prevezmi(d, &self.spolocne);
        }
    }

    fn po_dieli(&self) -> bool {
        zamok(&self.spolocne.ohlasene).vypnut == Some(Vypnut::PoDieli)
    }

    /// Časovač „po tejto skladbe“ platí aj pre skladbu, ktorá je už pripravená.
    pub(super) fn casovac_hudby(&self) {
        let hudba = self.film.as_ref().is_some_and(|f| f.potom.is_some());
        if hudba {
            self.povel(if self.po_dieli() { Povel::BezDalsej } else { Povel::DalsiaZnova });
        }
    }
}

impl Film {
    fn prevezmi(&mut self, d: Dielo, s: &Spolocne) {
        self.po_konci = d.po_konci;
        self.po_chybe = d.po_chybe.or(self.po_chybe.take());
        self.potom = d.hudba.and_then(|h| h.potom);
        self.pozeranie = Arc::new(d.pozeranie);
        *zamok(&s.pozeranie) = Some(self.pozeranie.clone());
        self.hralo = true;
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct Beh {
    /// stránka vizualizér ukazuje
    chce: bool,
    /// hudba práve hrá
    hra: bool,
    spustene: bool,
    koniec: bool,
}

/// Stĺpce pre stránku. Vlákno vznikne, až keď ich stránka prvý raz chce, a keď ich nechce alebo hudba nehrá, spí.
#[derive(Debug, Default)]
pub struct Vizualizer {
    beh: Mutex<Beh>,
    zmena: Condvar,
}

impl Vizualizer {
    fn zmen(&self, f: impl FnOnce(&mut Beh)) {
        let mut b = zamok(&self.beh);
        let predtym = b.chce && b.hra;
        f(&mut b);
        if (b.chce && b.hra) != predtym || b.koniec {
            self.zmena.notify_all();
        }
    }

    pub fn hra(&self, ano: bool) {
        self.zmen(|b| b.hra = ano);
    }

    pub fn ukonci(&self) {
        self.zmen(|b| b.koniec = true);
    }

    /// Stránka stĺpce ukazuje, alebo už nie.
    pub(super) fn chce(s: &Arc<Spolocne>, ano: bool) {
        s.ovladanie.vizualizer(ano);
        let mut spustit = false;
        s.vizualizer.zmen(|b| {
            spustit = ano && !b.spustene;
            b.spustene |= ano;
            b.chce = ano;
        });
        if spustit {
            let s = s.clone();
            thread::spawn(move || s.vizualizer.bez(&s));
        }
    }

    fn bez(&self, s: &Spolocne) {
        loop {
            let b = zamok(&self.beh);
            let b = self.zmena.wait_while(b, |b| !b.koniec && !(b.chce && b.hra));
            if b.unwrap_or_else(PoisonError::into_inner).koniec {
                return;
            }
            let (dielo, poloha) = {
                let o = zamok(&s.ohlasene);
                (o.stav.dielo, o.poloha_ns())
            };
            if let Some(v) = s.ovladanie.stlpce(dielo, poloha) {
                (s.udalost)(udalost(&v));
            }
            thread::sleep(SNIMKA);
        }
    }
}

fn udalost(v: &[u8]) -> String {
    let cisla: Vec<String> = v.iter().map(u8::to_string).collect();
    format!("{{\"vizualizer\":[{}]}}", cisla.join(","))
}

impl Spolocne {
    /// Hrá hudba? Podľa toho vizualizér beží alebo spí.
    pub(super) fn hra_hudba(&self, o: &Ohlasene) {
        self.vizualizer.hra(o.stav.faza == Faza::Hra && o.stav.dielo > 0);
    }
}

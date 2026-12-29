// SPDX-License-Identifier: Apache-2.0
//! **Vlákno dekodéra videa.** Slučka prehrávača mu dáva pakety a berie hotové snímky; ani jedno ju nezdrží.
//!
//! Vlákno pracuje, len keď má paket a voľné miesto na snímku. Miesto sa uvoľní, keď slučka snímku zahodí, takže
//! dekodér nikdy nebeží ďalej dopredu, než treba.

use crate::vystup::Dekoder;
use orchidea_media::r5::PaketVidea;
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Instant;

/// Najviac paketov, ktoré čakajú na dekódovanie; ostatné počkajú v súbore.
const PAKETOV_V_RADE: usize = 6;

/// Samotný dekodér; celý žije na svojom vlákne.
pub trait Dekodovac {
    type Snimka: Send + 'static;
    /// Je voľné miesto na ďalšiu snímku?
    fn volno(&self) -> bool;
    /// Jeden paket (Annex B). Chybný tok nie je chyba; chyba znamená, že sa ďalej nedá.
    fn paket(
        &mut self,
        data: &[u8],
        id: u64,
        len_prechod: bool,
        von: &mut Vec<(u64, Self::Snimka)>,
    ) -> Result<(), String>;
    fn koniec(&mut self, von: &mut Vec<(u64, Self::Snimka)>) -> Result<(), String>;
    fn posun(&mut self);
}

struct Front<S> {
    pakety: VecDeque<(PaketVidea, bool)>,
    snimky: VecDeque<(u64, S)>,
    /// mení sa posunom; čo vzniklo pred ním, sa zahodí
    generacia: u64,
    koniec: bool,
    dokoncil: bool,
    ponahla: bool,
    zrusit: bool,
    /// trvanie práce dekodéra v nanosekundách a počet paketov
    praca: (u64, u64),
    chyba: Option<String>,
}

struct Zdielane<S> {
    front: Mutex<Front<S>>,
    zmena: Condvar,
    zobud: Box<dyn Fn() + Send + Sync>,
}

impl<S> Zdielane<S> {
    fn front(&self) -> MutexGuard<'_, Front<S>> {
        self.front.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Snímka požičaná z dekodéra. Po zahodení sa jej miesto vráti a dekodér pokračuje.
pub struct Pozicana<S> {
    // miesto sa musí vrátiť skôr, ako sa dekodér zobudí; preto Option
    snimka: Option<S>,
    z: Arc<Zdielane<S>>,
}

impl<S> Pozicana<S> {
    pub fn snimka(&self) -> Option<&S> {
        self.snimka.as_ref()
    }
}

impl<S> Drop for Pozicana<S> {
    fn drop(&mut self) {
        self.snimka = None;
        // zámok medzi vrátením a zobudením: vlákno buď miesto už vidí, alebo ešte len ide čakať
        drop(self.z.front());
        self.z.zmena.notify_all();
    }
}

pub struct VlaknoDekodera<S> {
    z: Arc<Zdielane<S>>,
    vlakno: Option<JoinHandle<()>>,
    kartou: bool,
}

impl<S: Send + 'static> VlaknoDekodera<S> {
    /// `vyrob` sa zavolá na novom vlákne; `zobud` zobudí slučku prehrávača.
    pub fn spusti<D: Dekodovac<Snimka = S>>(
        vyrob: impl FnOnce() -> Result<D, String> + Send + 'static,
        zobud: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let z = Arc::new(Zdielane {
            front: Mutex::new(Front {
                pakety: VecDeque::new(),
                snimky: VecDeque::new(),
                generacia: 0,
                koniec: false,
                dokoncil: false,
                ponahla: true,
                zrusit: false,
                praca: (0, 0),
                chyba: None,
            }),
            zmena: Condvar::new(),
            zobud: Box::new(zobud),
        });
        let zv = z.clone();
        let vlakno = thread::spawn(move || {
            if let Err(e) = vyrob().and_then(|d| dekoduj(&zv, d)) {
                zv.front().chyba = Some(e);
                (zv.zobud)();
            }
        });
        Self { z, vlakno: Some(vlakno), kartou: false }
    }

    /// Poznačí, že na vlákne pracuje dekodér grafickej karty.
    pub fn s_kartou(mut self, ano: bool) -> Self {
        self.kartou = ano;
        self
    }
}

enum Praca {
    Paket(PaketVidea, bool),
    Koniec,
    Posun,
}

fn dekoduj<D: Dekodovac>(z: &Zdielane<D::Snimka>, mut d: D) -> Result<(), String> {
    let mut generacia = 0;
    let mut von = Vec::new();
    loop {
        let praca = {
            let mut f = z.front();
            loop {
                if f.zrusit {
                    return Ok(());
                }
                if f.generacia != generacia {
                    generacia = f.generacia;
                    break Praca::Posun;
                }
                if d.volno() {
                    if let Some((p, len_prechod)) = f.pakety.pop_front() {
                        break Praca::Paket(p, len_prechod);
                    }
                    if f.koniec && !f.dokoncil {
                        break Praca::Koniec;
                    }
                }
                f = z.zmena.wait(f).unwrap_or_else(PoisonError::into_inner);
            }
        };
        let koniec = matches!(praca, Praca::Koniec);
        let od = Instant::now();
        match praca {
            Praca::Posun => {
                d.posun();
                continue;
            }
            Praca::Koniec => d.koniec(&mut von)?,
            Praca::Paket(p, len_prechod) => {
                if p.prerusenie {
                    d.posun();
                }
                d.paket(&p.data, p.id, len_prechod, &mut von)?;
            }
        }
        let trvalo = od.elapsed().as_nanos() as u64;
        let mut f = z.front();
        f.praca = (f.praca.0 + trvalo, f.praca.1 + 1);
        if f.generacia == generacia {
            f.snimky.extend(von.drain(..));
            f.dokoncil |= koniec;
            if f.ponahla || f.dokoncil {
                drop(f);
                (z.zobud)();
            }
        } else {
            drop(f);
            von.clear();
        }
    }
}

impl<S: Send + 'static> Dekoder for VlaknoDekodera<S> {
    type Snimka = Pozicana<S>;

    fn volno(&self) -> bool {
        self.z.front().pakety.len() < PAKETOV_V_RADE
    }

    fn posli(&mut self, p: PaketVidea, len_prechod: bool) {
        self.z.front().pakety.push_back((p, len_prechod));
        self.z.zmena.notify_all();
    }

    fn vezmi(&mut self) -> Option<(u64, Pozicana<S>)> {
        let (id, s) = self.z.front().snimky.pop_front()?;
        Some((id, Pozicana { snimka: Some(s), z: self.z.clone() }))
    }

    fn koniec(&mut self) {
        self.z.front().koniec = true;
        self.z.zmena.notify_all();
    }

    fn dokoncil(&self) -> bool {
        let f = self.z.front();
        f.dokoncil && f.snimky.is_empty()
    }

    fn posun(&mut self) {
        let zahodene = {
            let mut f = self.z.front();
            f.generacia += 1;
            f.pakety.clear();
            f.koniec = false;
            f.dokoncil = false;
            std::mem::take(&mut f.snimky)
        };
        drop(zahodene);
        self.z.zmena.notify_all();
    }

    fn ponahla(&mut self, ano: bool) {
        self.z.front().ponahla = ano;
    }

    fn praca(&self) -> (u64, u64) {
        self.z.front().praca
    }

    fn kartou(&self) -> bool {
        self.kartou
    }

    fn zlyhal(&self) -> Option<String> {
        self.z.front().chyba.clone()
    }
}

impl<S> Drop for VlaknoDekodera<S> {
    fn drop(&mut self) {
        self.z.front().zrusit = true;
        self.z.zmena.notify_all();
        if let Some(v) = self.vlakno.take() {
            let _ = v.join();
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod skusky {
    use super::*;
    use orchidea_media::r5::TokVidea;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    /// Snímka = číslo; naraz smú žiť tri.
    struct Umely(Arc<AtomicUsize>);
    struct Cislo(u8, Arc<AtomicUsize>);
    impl Drop for Cislo {
        fn drop(&mut self) {
            self.1.fetch_sub(1, Ordering::SeqCst);
        }
    }

    impl Dekodovac for Umely {
        type Snimka = Cislo;
        fn volno(&self) -> bool {
            self.0.load(Ordering::SeqCst) < 3
        }
        fn paket(&mut self, d: &[u8], id: u64, _: bool, von: &mut Vec<(u64, Cislo)>) -> Result<(), String> {
            if d[0] == 255 {
                return Err("nedá sa".into());
            }
            self.0.fetch_add(1, Ordering::SeqCst);
            von.push((id, Cislo(d[0], self.0.clone())));
            Ok(())
        }
        fn koniec(&mut self, _: &mut Vec<(u64, Cislo)>) -> Result<(), String> {
            Ok(())
        }
        fn posun(&mut self) {}
    }

    fn paket(n: u8) -> PaketVidea {
        PaketVidea {
            tok: TokVidea::H264,
            data: vec![n],
            id: u64::from(n) + 1,
            pts_ns: None,
            trvanie_ns: None,
            klucovy: true,
            parametre: false,
            prerusenie: false,
        }
    }

    fn pockaj(co: impl Fn() -> bool) {
        let od = Instant::now();
        while !co() {
            assert!(od.elapsed() < Duration::from_secs(5), "vlákno nereaguje");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn caka_na_volne_miesto_a_dokonci() {
        let zive = Arc::new(AtomicUsize::new(0));
        let zobudeni = Arc::new(AtomicUsize::new(0));
        let (zv, zb) = (zive.clone(), zobudeni.clone());
        let mut d = VlaknoDekodera::spusti(
            move || Ok(Umely(zv)),
            move || {
                zb.fetch_add(1, Ordering::SeqCst);
            },
        );
        for n in 0..5 {
            d.posli(paket(n), false);
        }
        d.koniec();
        pockaj(|| zive.load(Ordering::SeqCst) == 3);
        thread::sleep(Duration::from_millis(20));
        assert_eq!(zive.load(Ordering::SeqCst), 3, "štvrtá snímka nemá miesto");
        assert!(!d.dokoncil());
        for n in 0..5 {
            pockaj(|| !d.z.front().snimky.is_empty());
            let (id, s) = d.vezmi().unwrap();
            assert_eq!((id, s.snimka().map(|c| c.0)), (u64::from(n) + 1, Some(n)));
        }
        pockaj(|| d.dokoncil());
        assert!(zobudeni.load(Ordering::SeqCst) >= 5, "kým sa ponáhľa, budí po každom pakete");
    }

    #[test]
    fn posun_zahodi_stare() {
        let zive = Arc::new(AtomicUsize::new(0));
        let zv = zive.clone();
        let mut d = VlaknoDekodera::spusti(move || Ok(Umely(zv)), || ());
        for n in 0..3 {
            d.posli(paket(n), false);
        }
        pockaj(|| zive.load(Ordering::SeqCst) == 3);
        d.posun();
        d.posli(paket(9), false);
        pockaj(|| !d.z.front().snimky.is_empty());
        assert_eq!(d.vezmi().map(|(id, _)| id), Some(10));
        pockaj(|| zive.load(Ordering::SeqCst) == 0);
    }

    #[test]
    fn chyba_sa_ohlasi() {
        let mut d = VlaknoDekodera::spusti(|| Ok(Umely(Arc::default())), || ());
        d.posli(paket(255), false);
        pockaj(|| d.zlyhal().is_some());
        let d = VlaknoDekodera::<Cislo>::spusti(|| Err::<Umely, _>("bez karty".into()), || ());
        pockaj(|| d.zlyhal().as_deref() == Some("bez karty"));
    }
}

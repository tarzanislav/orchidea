// SPDX-License-Identifier: Apache-2.0
//! **Vlákno dekodéra videa.** Slučka prehrávača mu dáva pakety a berie hotové snímky; ani jedno ju nezdrží.
//!
//! Vlákno pracuje, len keď má paket a voľné miesto na snímku. Miesto sa uvoľní, keď slučka snímku zahodí, takže
//! dekodér nikdy nebeží ďalej dopredu, než treba.

mod zaloha;

use crate::vystup::Dekoder;
use orchidea_media::r5::PaketVidea;
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Instant;
use zaloha::Zaloha;

/// Najviac paketov, ktoré čakajú na dekódovanie; ostatné počkajú v súbore.
const PAKETOV_V_RADE: usize = 6;

/// Snímky dekodéra: číslo paketu a obraz.
pub type Snimky<S> = Vec<(u64, S)>;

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
    /// Pakety, ktorých obraz sa podľa toku nemá ukázať, od posledného zavolania.
    fn skryte(&mut self) -> Vec<u64> {
        Vec::new()
    }
    fn posun(&mut self);
}

/// Dekodér, ktorého druh sa rozhodne až za behu.
pub type Ktorykolvek<S> = Box<dyn Dekodovac<Snimka = S>>;
/// Vyrobí dekodér na jeho vlákne.
pub type Vyroba<S> = Box<dyn FnOnce() -> Result<Ktorykolvek<S>, String> + Send>;

/// Grafická karta a za ňou procesor.
pub struct Dvojica<S> {
    pub karta: Vyroba<S>,
    /// prevezme film, keď karta zlyhá; `None` = tento obraz procesor nevie
    pub procesor: Option<Vyroba<S>>,
}

struct Front<S> {
    pakety: VecDeque<(PaketVidea, bool)>,
    snimky: VecDeque<(u64, S)>,
    skryte: Vec<u64>,
    /// mení sa posunom; čo vzniklo pred ním, sa zahodí
    generacia: u64,
    koniec: bool,
    dokoncil: bool,
    ponahla: bool,
    zrusit: bool,
    /// trvanie práce dekodéra v nanosekundách a počet paketov
    praca: (u64, u64),
    /// dekóduje grafická karta
    kartou: bool,
    /// prečo dekódovanie prešlo z karty na procesor
    karta_zlyhala: Option<String>,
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
}

impl<S: Send + 'static> VlaknoDekodera<S> {
    /// `vyrob` sa zavolá na novom vlákne; `zobud` zobudí slučku prehrávača.
    pub fn spusti<D: Dekodovac<Snimka = S> + 'static>(
        vyrob: impl FnOnce() -> Result<D, String> + Send + 'static,
        zobud: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self::vlakno(Box::new(|| Ok(Box::new(vyrob()?) as Ktorykolvek<S>)), None, false, zobud)
    }

    /// Dekóduje karta; keď zlyhá, na tom istom mieste pokračuje procesor.
    pub fn kartou(d: Dvojica<S>, zobud: impl Fn() + Send + Sync + 'static) -> Self {
        Self::vlakno(d.karta, d.procesor, true, zobud)
    }

    fn vlakno(
        prvy: Vyroba<S>,
        nahradny: Option<Vyroba<S>>,
        kartou: bool,
        zobud: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let z = Arc::new(Zdielane {
            front: Mutex::new(Front {
                pakety: VecDeque::new(),
                snimky: VecDeque::new(),
                skryte: Vec::new(),
                generacia: 0,
                koniec: false,
                dokoncil: false,
                ponahla: true,
                zrusit: false,
                praca: (0, 0),
                kartou,
                karta_zlyhala: None,
                chyba: None,
            }),
            zmena: Condvar::new(),
            zobud: Box::new(zobud),
        });
        let zv = z.clone();
        let vlakno = thread::spawn(move || {
            if let Err(e) = pracuj(&zv, prvy, nahradny) {
                zv.front().chyba = Some(e);
                (zv.zobud)();
            }
        });
        Self { z, vlakno: Some(vlakno) }
    }
}

enum Praca {
    Paket(PaketVidea, bool),
    Koniec,
    Posun,
}

/// Čo robí vlákno dekodéra.
struct Pracovnik<'a, S> {
    z: &'a Zdielane<S>,
    d: Ktorykolvek<S>,
    nahradny: Option<Vyroba<S>>,
    zaloha: Zaloha,
    generacia: u64,
}

/// Vyrobí náhradný dekodér; `e` = prečo predošlý skončil.
fn nahrad<S>(z: &Zdielane<S>, nahradny: &mut Option<Vyroba<S>>, e: String) -> Result<Ktorykolvek<S>, String> {
    let Some(vyrob) = nahradny.take() else { return Err(e) };
    let d = vyrob()?;
    let mut f = z.front();
    f.kartou = false;
    f.karta_zlyhala = Some(e);
    Ok(d)
}

fn pracuj<S: Send + 'static>(
    z: &Zdielane<S>,
    prvy: Vyroba<S>,
    mut nahradny: Option<Vyroba<S>>,
) -> Result<(), String> {
    let d = prvy().or_else(|e| nahrad(z, &mut nahradny, e))?;
    Pracovnik { z, d, nahradny, zaloha: Zaloha::default(), generacia: 0 }.dekoduj()
}

impl<S: Send + 'static> Pracovnik<'_, S> {
    /// Náhradný dekodér zopakuje, čo už bolo; vydá len snímky, ktoré predošlý vydať nestihol.
    fn zopakuj(&mut self, e: String, von: &mut Snimky<S>) -> Result<(), String> {
        let Some(zaloha) = self.zaloha.vezmi() else { return Err(e) };
        // snímky predošlého dekodéra z tohto paketu ešte platia
        let mut vydane: Vec<u64> = von.iter().map(|s| s.0).collect();
        self.d = nahrad(self.z, &mut self.nahradny, e)?;
        for (p, len_prechod, vydana) in zaloha {
            let f = self.z.front();
            if f.zrusit || f.generacia != self.generacia {
                break;
            }
            drop(f);
            if vydana {
                vydane.push(p.id);
            }
            let mut nove = Vec::new();
            self.d.paket(&p.data, p.id, len_prechod, &mut nove)?;
            von.extend(nove.into_iter().filter(|s| !vydane.contains(&s.0)));
        }
        Ok(())
    }

    fn paket(&mut self, p: PaketVidea, len_prechod: bool, von: &mut Snimky<S>) -> Result<(), String> {
        if p.prerusenie {
            self.d.posun();
        }
        if self.nahradny.is_none() {
            return self.d.paket(&p.data, p.id, len_prechod, von);
        }
        let p = self.zaloha.pridaj(p, len_prechod);
        if let Err(e) = self.d.paket(&p.data, p.id, len_prechod, von) {
            return self.zopakuj(e, von);
        }
        von.iter().for_each(|s| self.zaloha.vydana(s.0));
        Ok(())
    }

    fn koniec(&mut self, von: &mut Snimky<S>) -> Result<(), String> {
        let Err(e) = self.d.koniec(von) else { return Ok(()) };
        self.zopakuj(e, von)?;
        self.d.koniec(von)
    }

    fn dekoduj(mut self) -> Result<(), String> {
        let mut von = Vec::new();
        loop {
            let praca = {
                let mut f = self.z.front();
                loop {
                    if f.zrusit {
                        return Ok(());
                    }
                    if f.generacia != self.generacia {
                        self.generacia = f.generacia;
                        break Praca::Posun;
                    }
                    if self.d.volno() {
                        if let Some((p, len_prechod)) = f.pakety.pop_front() {
                            break Praca::Paket(p, len_prechod);
                        }
                        if f.koniec && !f.dokoncil {
                            break Praca::Koniec;
                        }
                    }
                    f = self.z.zmena.wait(f).unwrap_or_else(PoisonError::into_inner);
                }
            };
            let koniec = matches!(praca, Praca::Koniec);
            let od = Instant::now();
            match praca {
                Praca::Posun => {
                    self.zaloha.zabudni();
                    self.d.posun();
                    continue;
                }
                Praca::Koniec => self.koniec(&mut von)?,
                Praca::Paket(p, len_prechod) => self.paket(p, len_prechod, &mut von)?,
            }
            let trvalo = od.elapsed().as_nanos() as u64;
            let skryte = self.d.skryte();
            let mut f = self.z.front();
            f.praca = (f.praca.0 + trvalo, f.praca.1 + 1);
            if f.generacia == self.generacia {
                f.snimky.extend(von.drain(..));
                f.skryte.extend(skryte);
                f.dokoncil |= koniec;
                if f.ponahla || f.dokoncil {
                    drop(f);
                    (self.z.zobud)();
                }
            } else {
                drop(f);
                von.clear();
            }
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

    fn skryte(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.z.front().skryte)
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
            f.skryte.clear();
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
        self.z.front().kartou
    }

    fn karta_zlyhala(&self) -> Option<String> {
        self.z.front().karta_zlyhala.clone()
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
    use crate::softver::{SnimkaPamate, SoftverH264};
    use crate::ukazky::UKAZKY;
    use orchidea_hevc::nal::jednotky_annex_b;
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

    /// Karta zlyhá pri ktoromkoľvek pakete: procesor musí nadviazať tak, že nechýba, nezopakuje sa ani sa nezmení
    /// žiadna snímka. Tok má snímky odkazujúce sa cez kľúčovú, najťažší prípad.
    #[test]
    fn procesor_nadviaze_na_kartu() {
        struct Zla(SoftverH264, u64);
        impl Dekodovac for Zla {
            type Snimka = SnimkaPamate;
            fn volno(&self) -> bool {
                true
            }
            fn paket(
                &mut self,
                d: &[u8],
                id: u64,
                l: bool,
                von: &mut Snimky<SnimkaPamate>,
            ) -> Result<(), String> {
                if id == self.1 { Err("karta zlyhala".into()) } else { self.0.paket(d, id, l, von) }
            }
            fn koniec(&mut self, von: &mut Snimky<SnimkaPamate>) -> Result<(), String> {
                if self.1 == 31 { Err("karta zlyhala".into()) } else { self.0.koniec(von) }
            }
            fn posun(&mut self) {
                self.0.posun();
            }
        }
        let pakety: Vec<PaketVidea> = UKAZKY[0]
            .pakety()
            .iter()
            .enumerate()
            .map(|(i, d)| PaketVidea {
                data: d.to_vec(),
                id: i as u64 + 1,
                // sada parametrov je v ukážke pri každej kľúčovej snímke
                klucovy: jednotky_annex_b(d).iter().any(|n| n[0] & 31 == 7),
                ..paket(0)
            })
            .collect();
        assert!(pakety.iter().filter(|p| p.klucovy).count() > 2);
        let prehraj = |zla: u64| {
            let mut d = VlaknoDekodera::kartou(
                Dvojica {
                    karta: Box::new(move || {
                        if zla == 0 {
                            Err("bez karty".into())
                        } else {
                            Ok(Box::new(Zla(SoftverH264::default(), zla)))
                        }
                    }),
                    procesor: Some(Box::new(|| Ok(Box::new(SoftverH264::default())))),
                },
                || (),
            );
            pakety.iter().for_each(|p| d.posli(p.clone(), false));
            d.koniec();
            let mut von = Vec::new();
            while !d.dokoncil() {
                assert_eq!(d.zlyhal(), None);
                let Some((id, s)) = d.vezmi() else {
                    thread::sleep(Duration::from_millis(1));
                    continue;
                };
                von.push((id, s.snimka().map(|s| [s.jas(), s.farba()].concat())));
            }
            assert_eq!(
                (d.kartou(), d.karta_zlyhala().is_some()),
                (zla > 31, zla <= 31),
                "zlyhanie pri {zla}"
            );
            von
        };
        let ma = prehraj(99);
        assert_eq!(ma.len(), 30);
        for zla in 0..=31 {
            assert!(prehraj(zla) == ma, "karta zlyhala pri pakete {zla}");
        }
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

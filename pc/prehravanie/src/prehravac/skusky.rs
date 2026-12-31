// SPDX-License-Identifier: Apache-2.0
//! Slučka prehrávača s vlastným časom: umelý súbor, zvuková karta s vlastným kryštálom a obrazovka 60 Hz.
// const tam je; kontrola ho pri preklade pre Windows na Linuxe nevidí
#![allow(clippy::unwrap_used, clippy::missing_const_for_thread_local)]

use super::zdrzania::Dovod;
use super::*;
use crate::vystup::Ukazane;
use orchidea_jadro::{Vysledok, Zlomok};
use orchidea_media::kontajner::{FormatKontajnera, PolohaPaketu};
use orchidea_media::paket::Paket;
use orchidea_media::r5::{FormatVzoriekHdmi, MeranieZvuku, NastavenieHdmi, PaketVidea};
use orchidea_media::stopa::{CisloPcm, Kodek, ParametreZvuku, PopisPcm, PoradieBajtov};
use orchidea_media::zvuk::RozlozenieKanalov;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

mod krok;
mod nadvazanie;
mod strih;
mod zive;

const S: i64 = 1_000_000_000;
const HZ: i64 = 48_000;
const RAMCOV: i64 = 1024;
const OBNOVA: i64 = 16_666_667;
const TRVANIE: i64 = 10 * S;

fn cas_snimky(n: i64) -> i64 {
    n * 1_001 * S / 24_000
}

/// Film 23,976 snímok za sekundu, kľúčová snímka každé 2 s, a zvuk PCM.
#[derive(Debug)]
struct Subor {
    stopy: Vec<Stopa>,
    snimka: Option<i64>,
    zvuk: Option<i64>,
    /// stopa zvuku je, ale prázdna
    nemy: bool,
    /// ďalší titulok, ak ich súbor má: každé 2 s jeden, trvá 1 s
    titulok: Option<i64>,
    trvanie: i64,
    /// súbor má zoznam miest titulkov
    zoznam: bool,
    /// výška tónu 1 kHz v oboch kanáloch (0 = ticho)
    ton: f64,
}

const KLUC: i64 = 48;

impl Subor {
    fn novy(video: bool, zvuk: bool, nemy: bool) -> Self {
        let ns = Zlomok::novy(1, S as u64).unwrap();
        let mut stopy = Vec::new();
        if video {
            stopy.push(Stopa::nova(1, Kodek::H264, ns));
        }
        if zvuk {
            let pcm = PopisPcm {
                bitov: 16,
                bajtov: 2,
                poradie: PoradieBajtov::MaloKoncove,
                cislo: CisloPcm::SoZnamienkom,
            };
            let mut z = Stopa::nova(2, Kodek::Pcm(pcm), ns);
            z.zvuk = Some(ParametreZvuku {
                frekvencia: HZ as u32,
                kanalov: 2,
                rozlozenie: RozlozenieKanalov::STEREO,
                bitov: Some(16),
            });
            stopy.push(z);
        }
        Self {
            stopy,
            snimka: video.then_some(0),
            zvuk: (zvuk && !nemy).then_some(0),
            nemy,
            titulok: None,
            trvanie: TRVANIE,
            zoznam: false,
            ton: 0.0,
        }
    }
}

impl Subor {
    fn veta(&self, n: i64) -> Paket {
        let data = format!("<i>veta</i> {n}").into_bytes();
        let (stopa, pts, trvanie) = (self.stopy.len() - 1, Some(n * 2 * S), Some(S));
        Paket { stopa, data, pts, trvanie, klucovy: true, ..Paket::default() }
    }
}

impl Kontajner for Subor {
    fn polohy_stopy(&self, _: usize) -> Option<Vec<PolohaPaketu>> {
        let poloha = |n: i64| PolohaPaketu { cas_ns: n * 2 * S, pozicia: n as u64, vnutri: 0, velkost: None };
        self.zoznam.then(|| (0..TRVANIE / (2 * S)).map(poloha).collect())
    }
    fn paket_na(&mut self, _: usize, p: &PolohaPaketu) -> Vysledok<Option<Paket>> {
        Ok(Some(self.veta(p.pozicia as i64)))
    }
    fn format(&self) -> FormatKontajnera {
        FormatKontajnera::Matroska
    }
    fn stopy(&self) -> &[Stopa] {
        &self.stopy
    }
    fn trvanie_ns(&self) -> Option<i64> {
        Some(TRVANIE)
    }
    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        if let Some(n) = self.titulok.filter(|n| n * 2 * S <= cas_snimky(self.snimka.unwrap_or(0)) + S / 2) {
            self.titulok = Some(n + 1);
            return Ok(Some(self.veta(n)));
        }
        let v = self.snimka.map(cas_snimky).filter(|&t| t < self.trvanie);
        let z = self.zvuk.map(|n| n * RAMCOV * S / HZ).filter(|&t| t < self.trvanie);
        let paket = |stopa, data, pts| Paket { stopa, data, pts: Some(pts), ..Paket::default() };
        Ok(match (v, z) {
            (Some(v), z) if z.is_none_or(|z| v <= z) => {
                let n = self.snimka.unwrap();
                self.snimka = Some(n + 1);
                let mut p = paket(0, vec![0, 0, 0, 1, 0x65], v);
                p.data.extend(n.to_le_bytes());
                p.klucovy = n % KLUC == 0;
                Some(p)
            }
            (_, Some(z)) => {
                let n = self.zvuk.unwrap();
                self.zvuk = Some(n + 1);
                let vzorka = |i: i64| {
                    let f = std::f64::consts::TAU * ((n * RAMCOV + i / 2) % 48) as f64 / 48.0;
                    (self.ton * f.sin()).round() as i16
                };
                let data = (0..RAMCOV * 2).flat_map(|i| vzorka(i).to_le_bytes()).collect();
                let mut p = paket(usize::from(self.snimka.is_some()), data, z);
                p.klucovy = true;
                Some(p)
            }
            _ => None,
        })
    }
    fn posun(&mut self, ciel: i64, _: Posun) -> Vysledok<i64> {
        let mut n = 0;
        while cas_snimky(n + KLUC) <= ciel {
            n += KLUC;
        }
        let t = cas_snimky(n);
        self.snimka = self.snimka.map(|_| n);
        self.zvuk = (self.zvuk.is_some() && !self.nemy).then_some(t * HZ / S / RAMCOV);
        self.titulok = self.titulok.map(|_| t / (2 * S));
        Ok(t)
    }
}

/// Zvuková karta: beží o 80 milióntin rýchlejšie než hodiny počítača a zvuk pustí 12 ms po spustení.
#[derive(Default)]
struct Karta {
    teraz: Rc<Cell<i64>>,
    zapisanych: i64,
    zahranych: f64,
    naposledy: i64,
    bezi: bool,
    /// najvyššia vzorka v poslednom zápise
    spicka: u16,
    podteceni: u32,
    /// kedy sa má výstup odpojiť
    odpoji_sa: Option<i64>,
    /// (čas, rámec) pre každé spustenie – kde v čase zaznel ktorý rámec
    prvy_pts: Rc<Cell<Option<i64>>>,
}

impl Karta {
    fn obnov(&mut self) {
        let t = self.teraz.get();
        if self.bezi && t > self.naposledy {
            let pribudlo = (t - self.naposledy) as f64 * HZ as f64 / S as f64 * 1.000_08;
            self.zahranych = (self.zahranych + pribudlo).min(self.zapisanych as f64);
        }
        self.naposledy = self.naposledy.max(t);
    }
    fn zije(&self) -> Result<(), ChybaZvuku> {
        let mrtva = self.odpoji_sa.is_some_and(|o| self.teraz.get() >= o);
        if mrtva { Err(ChybaZvuku::ZmenaVystupu) } else { Ok(()) }
    }
}

struct Zariadenie(Rc<RefCell<Karta>>);

impl Prud for Zariadenie {
    fn zapis_hdmi(&mut self, z: &ZvukHdmi, od: usize) -> Result<usize, ChybaZvuku> {
        let mut k = self.0.borrow_mut();
        k.zije()?;
        k.obnov();
        if k.zapisanych == 0 {
            k.prvy_pts.set(z.pts_ns);
        }
        let volne = HZ / 2 - (k.zapisanych - k.zahranych as i64);
        let n = ((z.ramcov - od) as i64).min(volne).max(0);
        k.podteceni += u32::from(k.bezi && k.zapisanych == k.zahranych as i64);
        k.zapisanych += n;
        let vzorky = z.data.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b).unsigned_abs());
        k.spicka = vzorky.max().unwrap_or(0);
        Ok(n as usize)
    }
    fn rozbehni(&mut self) -> Result<(), ChybaZvuku> {
        let mut k = self.0.borrow_mut();
        if !k.bezi {
            k.bezi = true;
            k.naposledy = k.teraz.get() + 12 * MS;
        }
        Ok(())
    }
    fn cakanie(&self) -> Result<Duration, ChybaZvuku> {
        let mut k = self.0.borrow_mut();
        k.obnov();
        let navyse = k.zapisanych - k.zahranych as i64 - HZ / 4;
        Ok(za(navyse * S / HZ))
    }
    fn meranie(&self) -> Result<MeranieZvuku, ChybaZvuku> {
        let mut k = self.0.borrow_mut();
        k.zije()?;
        k.obnov();
        Ok(MeranieZvuku {
            odovzdanych_ramcov: k.zapisanych as u64,
            oneskorenie_ramcov: (k.zapisanych - k.zahranych as i64) as u64,
            monotonny_ns: k.teraz.get(),
        })
    }
    fn pauza(&mut self, ano: bool) -> Result<(), ChybaZvuku> {
        let mut k = self.0.borrow_mut();
        k.obnov();
        k.bezi = !ano && k.zapisanych > 0;
        Ok(())
    }
    fn zahod(&mut self) -> Result<(), ChybaZvuku> {
        let mut k = self.0.borrow_mut();
        (k.zapisanych, k.zahranych, k.bezi) = (0, 0.0, false);
        Ok(())
    }
    fn podteceni(&self) -> u32 {
        self.0.borrow().podteceni
    }
    fn hlasitost(&mut self, _: f32) -> Result<(), ChybaZvuku> {
        Ok(())
    }
}

/// Výstupy, ktoré má počítač postupne k dispozícii; `None` = žiadny.
struct Vystupy {
    karty: VecDeque<Option<Rc<RefCell<Karta>>>>,
    teraz: Option<Rc<RefCell<Karta>>>,
    /// človek vybral iný výstup
    vybrany: bool,
}

impl Zvukovka for Vystupy {
    fn najdi(&mut self) -> Result<SchopnostiHdmi, ChybaZvuku> {
        self.teraz = self.karty.pop_front().flatten();
        self.vybrany = false;
        self.teraz.as_ref().ok_or(ChybaZvuku::ZiadnyVystup)?;
        Ok(SchopnostiHdmi {
            formaty: vec![FormatVzoriekHdmi::S16Le],
            max_kanalov: 2,
            frekvencie: vec![HZ as u32],
            max_bitov: 16,
            ..SchopnostiHdmi::default()
        })
    }
    fn otvor(&mut self, _: &NastavenieHdmi) -> Result<Box<dyn Prud>, ChybaZvuku> {
        Ok(Box::new(Zariadenie(self.teraz.clone().ok_or(ChybaZvuku::ZiadnyVystup)?)))
    }
    fn zmenila_sa(&self) -> bool {
        // počítač bez výstupu, ku ktorému sa medzitým nejaký pripojil
        self.vybrany || self.teraz.is_none() && self.karty.front().is_some_and(Option::is_some)
    }
    fn vyber(&mut self, _: Option<String>) {
        self.vybrany = true;
    }
}

/// Dekodér, ktorý má snímky hneď; naraz ich drží najviac osem.
#[derive(Default)]
struct Hned {
    ponahla: Rc<Cell<bool>>,
    hotove: VecDeque<(u64, (i64, Rc<()>))>,
    zive: Rc<()>,
    koniec: bool,
    /// po stej snímke už nepôjde
    pokazi_sa: bool,
    pokazeny: bool,
    /// koľko trvá dekódovanie snímky; nepárne snímky nie sú predlohou pre iné
    trvanie: i64,
    teraz: Rc<Cell<i64>>,
    volny_o: i64,
    /// jedna ťažká snímka: ktorá a o koľko dlhšie trvá
    zasekne_sa: Option<(i64, i64)>,
    dekoduju_sa: VecDeque<(i64, u64, i64)>,
}

impl Dekoder for Hned {
    type Snimka = (i64, Rc<()>);
    fn volno(&self) -> bool {
        Rc::strong_count(&self.zive) + self.dekoduju_sa.len() < 9
    }
    fn posli(&mut self, p: PaketVidea, len_prechod: bool) {
        let n = i64::from_le_bytes(p.data[p.data.len() - 8..].try_into().unwrap());
        self.pokazeny |= self.pokazi_sa && n == 100;
        if !self.pokazeny && !(len_prechod && n % 2 == 1) {
            let navyse = self.zasekne_sa.filter(|z| z.0 == n).map_or(0, |z| z.1);
            self.volny_o = self.volny_o.max(self.teraz.get()) + self.trvanie + navyse;
            self.dekoduju_sa.push_back((self.volny_o, p.id, n));
        }
    }
    fn vezmi(&mut self) -> Option<(u64, Self::Snimka)> {
        while let Some((_, id, n)) = self.dekoduju_sa.pop_front_if(|s| s.0 <= self.teraz.get()) {
            self.hotove.push_back((id, (n, self.zive.clone())));
        }
        self.hotove.pop_front()
    }
    fn koniec(&mut self) {
        self.koniec = true;
    }
    fn dokoncil(&self) -> bool {
        self.koniec && self.hotove.is_empty() && self.dekoduju_sa.is_empty()
    }
    fn posun(&mut self) {
        self.hotove.clear();
        self.dekoduju_sa.clear();
        self.koniec = false;
    }
    fn praca(&self) -> (u64, u64) {
        (0, 0)
    }
    fn ponahla(&mut self, ano: bool) {
        self.ponahla.set(ano);
    }
    fn zlyhal(&self) -> Option<String> {
        self.pokazeny.then(|| "karta prestala odpovedať".into())
    }
}

/// Grafická karta, ktorá v daných časoch zmizne a po danom čase sa vráti.
#[derive(Default)]
struct Mizne {
    kedy: VecDeque<i64>,
    vrati_sa_o: i64,
    zmizla_ns: Option<i64>,
    teraz: i64,
}

/// Obrazovka, ktorá každú snímku prijme až na niekoľký pokus (pomalé kreslenie).
#[derive(Default)]
struct Nestiha {
    odmietne: u32,
    odmietla: u32,
    /// o koľko neskôr než zvyčajne sa odovzdaná snímka ukáže (obrazovka s pomalou obnovou)
    neskor: i64,
}

/// Zapisuje, ktorá snímka sa kedy ukázala; pri prekladanom obraze aj druhé polia.
#[derive(Default)]
struct Zapis(Vec<(i64, i64)>, i64, Option<Vec<i64>>, Mizne, Nestiha);

impl Platno<(i64, Rc<()>)> for Zapis {
    fn ukaz(&mut self, s: &(i64, Rc<()>)) -> Result<Ukazane, String> {
        assert!(self.3.zmizla_ns.is_none(), "bez karty sa nekreslí");
        let n = &mut self.4;
        if n.odmietla < n.odmietne {
            n.odmietla += 1;
            return Ok(Ukazane::Nie);
        }
        n.odmietla = 0;
        self.0.push((self.1, s.0));
        Ok(if self.2.is_some() { Ukazane::PrvePole } else { Ukazane::Cela })
    }
    fn ukaz_druhe_pole(&mut self) -> Result<bool, String> {
        if let Some(d) = &mut self.2 {
            d.push(self.1);
        }
        Ok(true)
    }
    fn zmizla(&mut self, t: i64) -> bool {
        let m = &mut self.3;
        m.teraz = t;
        m.zmizla_ns = m.zmizla_ns.or(m.kedy.pop_front_if(|k| *k <= t).map(|_| t));
        m.zmizla_ns.is_some()
    }
    fn obnov(&mut self) -> Result<(), String> {
        let m = &mut self.3;
        // slučka sa pri čakaní na kartu nepýta, či zmizla
        m.teraz = m.teraz.max(self.1);
        if m.zmizla_ns.is_some_and(|z| m.teraz - z < m.vrati_sa_o) {
            return Err("karta chýba".into());
        }
        m.zmizla_ns = None;
        Ok(())
    }
}

struct Pokus<D: Dekoder<Snimka = (i64, Rc<()>)> = Hned> {
    s: Slucka<D, Zapis>,
    teraz: Rc<Cell<i64>>,
    karta: Rc<RefCell<Karta>>,
    /// dekodér zobudí slučku po každom pakete
    ponahla: Rc<Cell<bool>>,
    krokov: u32,
}

impl Pokus {
    fn novy(subor: fn() -> Subor, karty: Vec<bool>, odpoji_sa: Option<i64>) -> Self {
        Self::s_dekoderom(subor, karty, odpoji_sa, (false, 0))
    }

    /// `dekoder` = pokazí sa po stej snímke, trvanie dekódovania jednej snímky
    fn s_dekoderom(
        subor: fn() -> Subor,
        karty: Vec<bool>,
        odpoji_sa: Option<i64>,
        (pokazi_sa, trvanie): (bool, i64),
    ) -> Self {
        Self::s_vyrobou(
            Box::new(move || Box::new(subor())),
            karty,
            odpoji_sa,
            move |ponahla, teraz, zlyhalo| {
                let pokazi_sa = pokazi_sa && zlyhalo == 0;
                Hned { ponahla, teraz, trvanie, pokazi_sa, ..Hned::default() }
            },
        )
    }
}

impl<D: Dekoder<Snimka = (i64, Rc<()>)> + 'static> Pokus<D> {
    /// `vyrob` dostane značku, či slučka čaká na prvú snímku, čas skúšky a počet zlyhaní.
    fn s_vyrobou(
        subor: Box<dyn Fn() -> Box<dyn Kontajner> + Send>,
        karty: Vec<bool>,
        odpoji_sa: Option<i64>,
        vyrob: impl Fn(Rc<Cell<bool>>, Rc<Cell<i64>>, u32) -> D + 'static,
    ) -> Self {
        let teraz = Rc::new(Cell::new(100 * S));
        let mut zoznam = VecDeque::new();
        for (i, je) in karty.iter().enumerate() {
            let k =
                Karta { teraz: teraz.clone(), odpoji_sa: odpoji_sa.filter(|_| i == 0), ..Karta::default() };
            zoznam.push_back(je.then(|| Rc::new(RefCell::new(k))));
        }
        let karta = zoznam.iter().flatten().next_back().cloned().unwrap_or_default();
        let ponahla = Rc::new(Cell::new(false));
        let (pd, td) = (ponahla.clone(), teraz.clone());
        let mut s = Slucka::nova(
            Box::new(move |_| Ok(subor())),
            Box::new(Vystupy { karty: zoznam, teraz: None, vybrany: false }),
            Box::new(move |_, zlyhalo| {
                pd.set(true);
                Ok(vyrob(pd.clone(), td.clone(), zlyhalo))
            }),
            Zapis::default(),
            VolbyPrehravania::default(),
        );
        s.zacni(0, teraz.get());
        Self { s, teraz, karta, ponahla, krokov: 0 }
    }

    /// Beží, kým neprejde `ns` alebo slučka nezaspí až do udalosti.
    fn bez(&mut self, ns: i64) -> Cakanie {
        let koniec = self.teraz.get() + ns;
        let mut c = Cakanie { najviac: Some(Duration::ZERO), obnovy: None };
        loop {
            let t = self.teraz.get();
            // po ktorej obnove sa má zobudiť, aby stihol tú ďalšiu
            let na_obnovu = c.obnovy.map(|o| (t.max(o.saturating_sub(OBNOVA + 1)) / OBNOVA + 1) * OBNOVA - t);
            let paket = self.ponahla.get().then_some(2 * MS);
            let spanok = [c.najviac.map(|d| d.as_nanos() as i64), paket].into_iter().flatten().min();
            let Some(cakaj) = [na_obnovu, spanok].into_iter().flatten().min() else {
                self.teraz.set(koniec);
                return c;
            };
            if t + cakaj > koniec {
                self.teraz.set(koniec);
                return c;
            }
            // zobudí sa tesne po obnove a stihne ďalšiu
            let t = t + cakaj;
            self.teraz.set(t);
            let o = (Some(cakaj) == na_obnovu)
                .then(|| Obnova { monotonny_ns: t + OBNOVA + self.s.platno.4.neskor, perioda_ns: OBNOVA });
            self.s.platno.1 = o.map_or(t, |o| o.monotonny_ns);
            zive::TERAZ.set(t);
            c = self.s.krok(t, o);
            self.krokov += 1;
        }
    }

    fn poloha_ms(&self) -> i64 {
        self.s.poloha_ns(self.teraz.get()) / MS
    }

    /// O koľko bola naposledy ukázaná snímka za zvukom.
    fn meskanie_ms(&self) -> i64 {
        let Some(&(kedy, n)) = self.s.platno.0.last() else { return 0 };
        (self.s.poloha_ns(self.teraz.get()) - (self.teraz.get() - kedy) - cas_snimky(n)) / MS
    }

    fn snimky(&mut self) -> Vec<(i64, i64)> {
        std::mem::take(&mut self.s.platno.0)
    }
}

fn film() -> Subor {
    Subor::novy(true, true, false)
}

#[test]
fn film_zahra_vsetko_a_obraz_sedi_so_zvukom() {
    let mut x = Pokus::novy(film, vec![true], None);
    x.bez(5 * S);
    assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Hra);
    // čo práve znie podľa karty a čo je vidno
    let znie = {
        let mut k = x.karta.borrow_mut();
        k.obnov();
        k.zahranych * 1e9 / HZ as f64
    };
    let (kedy, n) = *x.s.platno.0.last().unwrap();
    let zvuk_pri_snimke = znie - (x.teraz.get() - kedy) as f64;
    let rozdiel = cas_snimky(n) as f64 - zvuk_pri_snimke;
    assert!(rozdiel.abs() < 0.625 * OBNOVA as f64 + 2e6, "obraz oproti zvuku {rozdiel} ns");
    x.bez(6 * S);
    let stav = x.s.stav(x.teraz.get());
    assert_eq!(stav.faza, Faza::Skoncene);
    let p = stav.pocty;
    assert_eq!((stav.poloha_ns, p.vynechanych, p.skokov_hodin, p.podteceni), (TRVANIE, 0, 0, 0));
    let videne: Vec<i64> = x.snimky().iter().map(|s| s.1).collect();
    assert_eq!(videne, (0..240).collect::<Vec<_>>());
}

#[test]
fn film_bez_zvuku_nevynecha_ani_prvu_snimku() {
    let mut x = Pokus::novy(|| Subor::novy(true, false, false), vec![], None);
    x.bez(11 * S);
    let stav = x.s.stav(x.teraz.get());
    assert_eq!((stav.faza, stav.pocty.vynechanych, stav.pocty.zobrazenych), (Faza::Skoncene, 0, 240));
}

#[test]
fn pozastavene_nic_neberie() {
    let mut x = Pokus::novy(film, vec![true], None);
    x.bez(3 * S);
    x.s.pozastav(true, x.teraz.get());
    let (poloha, videl) = (x.poloha_ms(), x.snimky().len());
    assert!(videl > 60);
    x.krokov = 0;
    let c = x.bez(20 * S);
    assert_eq!((c, x.krokov), (Cakanie::default(), 1), "po jednom kroku spí až do príkazu");
    assert_eq!((x.poloha_ms(), x.snimky().len()), (poloha, 0));
    x.s.pozastav(false, x.teraz.get());
    x.bez(S);
    assert!((x.poloha_ms() - poloha - 1000).abs() < 40, "{} → {}", poloha, x.poloha_ms());
    let s = x.snimky();
    assert!((23..=25).contains(&s.len()) && s.windows(2).all(|w| w[1].1 == w[0].1 + 1));
}

#[test]
fn posun_na_presne_miesto() {
    let mut x = Pokus::novy(film, vec![true], None);
    x.bez(S);
    x.snimky();
    x.s.posun(7 * S + 300 * MS, x.teraz.get());
    x.bez(S);
    let s = x.snimky();
    let prva = cas_snimky(s[0].1);
    assert!((7_300 * MS..7_342 * MS).contains(&prva), "prvá snímka {prva}");
    assert_eq!(x.karta.borrow().prvy_pts.get(), Some(7_300 * MS), "zvuk od tej istej chvíle");
    assert!((x.poloha_ms() - 8_290).abs() < 40, "{}", x.poloha_ms());
    // za koniec sa posunúť nedá
    x.s.posun(99 * S, x.teraz.get());
    x.bez(S);
    assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Skoncene);
    // pustiť po konci = od začiatku
    x.snimky();
    x.s.pozastav(false, x.teraz.get());
    x.bez(S);
    let s = x.snimky();
    assert!(s[0].1 == 0 && s.len() > 20, "{} snímok", s.len());
}

#[test]
fn posun_v_pauze_ukaze_snimku_a_mlci() {
    for zvuk in [true, false] {
        let subor = if zvuk { film } else { || Subor::novy(true, false, false) };
        let mut x = Pokus::novy(subor, vec![true], None);
        x.bez(S);
        x.s.pozastav(true, x.teraz.get());
        x.snimky();
        x.s.posun(4 * S, x.teraz.get());
        x.bez(S);
        assert_eq!(x.s.krok(x.teraz.get(), None), Cakanie::default(), "zvuk {zvuk}: ďalej spí");
        let s = x.snimky();
        assert_eq!(s.len(), 1, "zvuk {zvuk}");
        assert_eq!(cas_snimky(s[0].1) / S, 4);
        let stav = x.s.stav(x.teraz.get());
        assert_eq!(stav.faza, Faza::Pozastavene);
        assert!((stav.poloha_ns - 4 * S).abs() < 42 * MS, "zvuk {zvuk}: {}", stav.poloha_ns);
        assert_eq!(x.karta.borrow().zapisanych, 0);
        x.s.pozastav(false, x.teraz.get());
        x.bez(S);
        assert!((x.poloha_ms() - 5_000).abs() < 50, "zvuk {zvuk}: {}", x.poloha_ms());
    }
}

#[test]
fn odpojene_sluchadla() {
    // výstup zmizne po 3 s, ďalší je pripravený
    let mut x = Pokus::novy(film, vec![true, true], Some(103 * S));
    x.bez(6 * S);
    assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Hra);
    assert!((x.poloha_ms() - 5_980).abs() < 150, "{}", x.poloha_ms());
    assert!(x.karta.borrow().zapisanych > 2 * HZ);
    // žiadny ďalší nie je: film ide bez zvuku a povie to
    let mut x = Pokus::novy(film, vec![true, false], Some(103 * S));
    x.bez(6 * S);
    let stav = x.s.stav(x.teraz.get());
    assert_eq!((stav.faza, stav.upozornenie), (Faza::Hra, Some(ChybaZvuku::ZiadnyVystup.to_string())));
    assert!((x.poloha_ms() - 5_980).abs() < 150, "{}", x.poloha_ms());
    x.bez(6 * S);
    assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Skoncene);
}

#[test]
fn sluchadla_pripojene_az_pocas_filmu() {
    let mut x = Pokus::novy(film, vec![false, true], None);
    x.bez(S);
    assert!(x.s.stav(x.teraz.get()).upozornenie.is_some());
    x.bez(5 * S);
    let stav = x.s.stav(x.teraz.get());
    assert_eq!((stav.faza, stav.upozornenie), (Faza::Hra, None));
    assert!((x.poloha_ms() - 5_950).abs() < 150, "{}", x.poloha_ms());
    assert!(x.karta.borrow().zapisanych > 3 * HZ);
}

#[test]
fn iny_vystup_z_rovnakeho_miesta() {
    let mut x = Pokus::novy(film, vec![true, true], None);
    x.bez(3 * S);
    assert_eq!(x.karta.borrow().zapisanych, 0);
    x.s.vyber_vystup(Some("{slúchadlá}".into()));
    x.bez(S / 2);
    assert!(x.karta.borrow().zapisanych > 0, "prejde sa hneď, nie až pri ďalšej kontrole");
    x.bez(2 * S);
    assert!((x.poloha_ms() - 5_450).abs() < 150, "{}", x.poloha_ms());
}

#[test]
fn vyrovnanie_a_zosilnenie() {
    fn tichy(video: bool) -> Subor {
        Subor { ton: 1_000.0, trvanie: 60 * S, ..Subor::novy(video, true, false) }
    }
    let hlas = |zosilnit_db, vyrovnat| Hlasitost { zisk: 1.0, zosilnit_db, vyrovnat };
    let po = |x: &mut Pokus<Hned>, h| {
        x.s.nastav_hlasitost(h);
        x.bez(9 * S);
        let k = x.karta.borrow();
        assert_eq!(k.podteceni, 0);
        20.0 * (f64::from(k.spicka) / 1_000.0).log10()
    };
    let mut x = Pokus::novy(|| tichy(true), vec![true], None);
    x.bez(2 * S);
    assert!(!x.s.beh.as_ref().unwrap().p.ma_upravu_zvuku(), "kým netreba, zvuk nejde cez úpravu");
    let f = po(&mut x, hlas(0.0, true));
    assert!((f - 12.0).abs() < 0.3, "tichý film je hlasnejší: {f}");
    let f = po(&mut x, hlas(6.0, true));
    assert!((f - 18.0).abs() < 0.3, "{f}");
    assert!(po(&mut x, hlas(0.0, false)).abs() < 0.01, "vypnuté = pôvodný zvuk");
    // hudba si dynamiku nechá, zosilniť sa dá aj ona
    let mut x = Pokus::novy(|| tichy(false), vec![true], None);
    assert_eq!(po(&mut x, hlas(0.0, true)), 0.0);
    let f = po(&mut x, hlas(12.0, true));
    assert!((f - 12.0).abs() < 0.3, "{f}");
}

#[test]
fn samotny_zvuk_budi_malokedy() {
    let mut x = Pokus::novy(|| Subor::novy(false, true, false), vec![true], None);
    x.bez(S);
    x.krokov = 0;
    let c = x.bez(4 * S);
    assert!(c.obnovy.is_none() && x.krokov <= 20, "{} budení za 4 s", x.krokov);
    x.bez(6 * S);
    assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Skoncene);
    // bez výstupu sa zvuk prehrať nedá
    let x = Pokus::novy(|| Subor::novy(false, true, false), vec![], None);
    assert_eq!(x.s.stav(0).faza, Faza::Chyba(ChybaZvuku::ZiadnyVystup.to_string()));
}

#[test]
fn prazdna_stopa_zvuku_obraz_nezastavi() {
    let mut x = Pokus::novy(|| Subor::novy(true, true, true), vec![true], None);
    x.bez(12 * S);
    assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Skoncene);
    assert!(x.snimky().len() >= 240);
}

#[test]
fn karta_zlyha_a_film_pokracuje_procesorom() {
    let mut x = Pokus::s_dekoderom(film, vec![true, true], None, (true, 0));
    x.bez(12 * S);
    let stav = x.s.stav(x.teraz.get());
    assert_eq!((stav.faza, stav.upozornenie), (Faza::Skoncene, None));
    let videne: Vec<i64> = x.snimky().iter().map(|s| s.1).collect();
    assert!(videne.windows(2).all(|w| (0..=1).contains(&(w[1] - w[0]))), "nič nechýba: {videne:?}");
    assert_eq!(videne.last(), Some(&239));
}

#[test]
fn prekladany_obraz_ukaze_obe_polia() {
    let mut x = Pokus::novy(film, vec![true], None);
    x.s.platno.2 = Some(Vec::new());
    x.bez(4 * S);
    let prve = x.snimky();
    let druhe = x.s.platno.2.replace(Vec::new()).unwrap();
    assert!(prve.len() > 90 && prve.len() - druhe.len() <= 2, "{} a {}", prve.len(), druhe.len());
    // každé druhé pole je medzi svojou a ďalšou snímkou; v priemere v strede (20,9 ms) s chybou do štvrtiny obnovy,
    // lebo pri 60 Hz sa opakujú len dve fázy
    let mut odstupy = Vec::new();
    for d in &druhe {
        let pred = prve.iter().rev().find(|p| p.0 < *d).unwrap().0;
        odstupy.push(d - pred);
    }
    assert!(odstupy.iter().all(|o| (OBNOVA..=2 * OBNOVA).contains(o)));
    let priemer = odstupy.iter().sum::<i64>() / odstupy.len() as i64;
    assert!((priemer - cas_snimky(1) / 2).abs() < OBNOVA / 4 + MS, "{priemer}");
    // pozastavené: druhé pole sa neukáže
    x.s.pozastav(true, x.teraz.get());
    x.s.platno.2 = Some(Vec::new());
    x.bez(S);
    assert_eq!(x.s.platno.2, Some(Vec::new()));
}

fn s_titulkami() -> Subor {
    let mut s = film();
    s.stopy.push(Stopa::nova(3, Kodek::TextUtf8, Zlomok::novy(1, S as u64).unwrap()));
    s.titulok = Some(0);
    s
}

#[test]
fn textove_titulky() {
    let mut x = Pokus::novy(s_titulkami, vec![true], None);
    x.bez(4 * S + 500 * MS);
    assert!(x.s.stav(x.teraz.get()).texty.is_empty(), "bez voľby žiadne");
    // titulok, ktorý práve beží, sa ukáže hneď po zapnutí
    x.s.vyber_titulky(Some(2), x.teraz.get());
    x.bez(100 * MS);
    let stav = x.s.stav(x.teraz.get());
    assert_eq!(stav.titulky, Some(2));
    let t = &stav.texty[0];
    assert_eq!((t.od_ns, t.do_ns, t.text().as_str()), (4 * S, 5 * S, "veta 2"));
    assert!(t.riadky[0][0].format.kurziva);
    x.bez(1_250 * MS);
    let stav = x.s.stav(x.teraz.get());
    assert_eq!(stav.texty[0].text(), "veta 3", "ďalší je pripravený vopred");
    assert!(stav.texty[0].od_ns > stav.poloha_ns);
    // po posune staré zmiznú
    x.s.posun(8 * S + 100 * MS, x.teraz.get());
    x.bez(200 * MS);
    let stav = x.s.stav(x.teraz.get());
    assert_eq!(stav.texty.iter().map(Titulok::text).collect::<Vec<_>>(), ["veta 4"]);
    // zvuk nie sú titulky
    x.s.vyber_titulky(Some(1), x.teraz.get());
    assert_eq!(x.s.stav(x.teraz.get()).titulky, None);
}

/// Titulky podľa zvuku: na začiatku a po zmene zvuku. Výber človeka medzitým platí aj po novom otvorení zdroja.
#[test]
fn titulky_same() {
    let mut x = Pokus::novy(s_titulkami, vec![true; 5], None);
    let zvuky = Arc::new(std::sync::Mutex::new(Vec::new()));
    let z = zvuky.clone();
    x.s.nastav_titulky_same(Box::new(move |stopy, zvuk| {
        assert_eq!(stopy.len(), 3);
        z.lock().unwrap().push(zvuk);
        Some(Some(2))
    }));
    x.s.vybrat_titulky = true;
    x.s.zacni(0, x.teraz.get());
    let zapnute = |x: &Pokus| x.s.stav(x.teraz.get()).titulky;
    x.bez(4 * S + 500 * MS);
    assert_eq!(zapnute(&x), Some(2));
    assert_eq!(x.s.stav(x.teraz.get()).texty[0].text(), "veta 2");
    x.s.vyber_titulky(None, x.teraz.get());
    x.s.znova(x.teraz.get(), true);
    x.bez(S);
    assert_eq!(zapnute(&x), None, "človek ich vypol");
    x.s.vyber_zvuk(1, x.teraz.get());
    x.bez(S);
    assert_eq!(zapnute(&x), Some(2));
    assert_eq!(*zvuky.lock().unwrap(), [Some(1), Some(1)]);
    // `None` = nechať, ako sú
    x.s.nastav_titulky_same(Box::new(|_, _| None));
    x.s.vyber_zvuk(1, x.teraz.get());
    x.bez(S);
    assert_eq!(zapnute(&x), Some(2));
}

#[test]
fn medzi_snimkami_spi() {
    let mut x = Pokus::novy(film, vec![true], None);
    x.bez(2 * S);
    x.krokov = 0;
    x.bez(5 * S);
    // 24 snímok a dve doplnenia zvuku za sekundu, nie 60 obnov obrazovky
    assert!(x.krokov <= 5 * 35, "{} budení za 5 s", x.krokov);
    assert_eq!(x.s.stav(x.teraz.get()).pocty.vynechanych, 0);
}

#[test]
fn po_zavahani_pocitaca_nic_nechyba() {
    for zavaha in [30, 45, 70, 120, 220] {
        let mut x = Pokus::novy(film, vec![true], None);
        for _ in 0..6 {
            x.bez(S + 13 * MS);
            // vlákno sa celý ten čas nedostane k slovu
            x.teraz.set(x.teraz.get() + zavaha * MS);
        }
        x.bez(300 * MS);
        assert!(x.meskanie_ms().abs() < 45, "{zavaha} ms: obraz mešká {} ms", x.meskanie_ms());
        x.bez(5 * S);
        let stav = x.s.stav(x.teraz.get());
        assert_eq!((stav.faza, stav.pocty.vynechanych), (Faza::Skoncene, 0), "{zavaha} ms");
        let videne: Vec<i64> = x.snimky().iter().map(|s| s.1).collect();
        assert_eq!(videne, (0..240).collect::<Vec<_>>(), "{zavaha} ms");
    }
    // dlhšie zaváhanie sa dobehnúť nedá: preskočí sa naraz a zapíše sa kde a prečo
    let mut x = Pokus::novy(film, vec![true], None);
    x.bez(3 * S);
    x.teraz.set(x.teraz.get() + 400 * MS);
    x.bez(7 * S);
    let stav = x.s.stav(x.teraz.get());
    let v = stav.vynechania[0];
    assert_eq!(
        (stav.vynechania.len(), v.dovod, u64::from(v.snimok)),
        (1, Dovod::Pocitac, stav.pocty.vynechanych)
    );
    assert!((7..=10).contains(&v.snimok) && (400..460).contains(&v.medzera_ms), "{v:?}");
    assert!((v.poloha_ns - 3 * S).abs() < 60 * MS, "{v:?}");
    assert_eq!(stav.pocty.zobrazenych + stav.pocty.vynechanych, 240);
}

#[test]
fn pomala_snimka_nic_nevynecha() {
    // stá snímka sa dekóduje asi o 0,2 s dlhšie, než vydrží zásoba hotových snímok
    let mut x = Pokus::novy(film, vec![true], None);
    x.s.beh.as_mut().unwrap().dekoder.as_mut().unwrap().zasekne_sa = Some((100, 500 * MS));
    x.bez(11 * S);
    let stav = x.s.stav(x.teraz.get());
    let videne: Vec<i64> = x.snimky().iter().map(|s| s.1).collect();
    assert_eq!((stav.pocty.vynechanych, videne), (0, (0..240).collect::<Vec<_>>()));
}

#[test]
fn pomaly_procesor_sa_drzi_zvuku() {
    // snímka trvá 41,7 ms, dekódovanie 60 ms: stačí vynechať snímky, na ktoré sa nič neodkazuje
    let mut x = Pokus::s_dekoderom(film, vec![true], None, (false, 60 * MS));
    x.bez(6 * S);
    x.snimky();
    x.bez(2 * S);
    let meska = x.meskanie_ms();
    let s = x.snimky();
    assert!((22..=26).contains(&s.len()) && s.windows(2).all(|w| w[1].1 == w[0].1 + 2), "{s:?}");
    assert!(meska.abs() < 34, "{meska} ms");

    // dekódovanie 150 ms: obraz preskakuje po kľúčové snímky, ale nikdy nezaostane o viac než pár sekúnd
    let mut x = Pokus::s_dekoderom(film, vec![true], None, (false, 150 * MS));
    let mut najviac = 0;
    for _ in 0..18 {
        x.bez(500 * MS);
        najviac = najviac.max(x.meskanie_ms());
    }
    assert!(najviac < 2_500, "{najviac} ms");
    let s = x.snimky();
    assert!(s.windows(2).all(|w| w[1].1 > w[0].1), "{s:?}");
    assert!(s.iter().filter(|s| s.1 % KLUC == 0).count() >= 2, "{s:?}");
    x.bez(5 * S);
    assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Skoncene);
}

/// Film, pri ktorom karta zmizne v časoch `kedy` (od začiatku) a vráti sa po `za`.
fn mizne(kedy: &[i64], za: i64) -> Pokus {
    let mut x = Pokus::novy(film, vec![true], None);
    let t = x.teraz.get();
    x.s.platno.3 = Mizne { kedy: kedy.iter().map(|k| t + k).collect(), vrati_sa_o: za, ..Mizne::default() };
    x
}

#[test]
fn karta_zmizne_a_obraz_pokracuje_so_zvukom() {
    let mut x = mizne(&[3 * S], 2_200 * MS);
    x.bez(2_900 * MS);
    x.snimky();
    x.bez(4 * S);
    let stav = x.s.stav(x.teraz.get());
    assert_eq!((stav.faza, stav.pocty.obnov_obrazu), (Faza::Hra, 1));
    // zvuk celý čas hral, obraz chýbal len kým nebola karta
    let s = x.snimky();
    let medzera = s.windows(2).map(|w| w[1].0 - w[0].0).max().unwrap() / MS;
    assert!((2_200..3_000).contains(&medzera), "bez obrazu {medzera} ms");
    assert!(x.meskanie_ms().abs() < 60, "obraz oproti zvuku {} ms", x.meskanie_ms());
    x.bez(5 * S);
    assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Skoncene);
}

#[test]
fn karta_zmizne_pri_pauze_a_obraz_sa_vrati() {
    let mut x = mizne(&[4 * S], 0);
    x.bez(3 * S);
    x.s.pozastav(true, x.teraz.get());
    x.bez(5 * S);
    let (poloha, videl) = (x.poloha_ms(), x.snimky().last().copied().unwrap().1);
    // stratu ohlási systém zazvonením
    x.s.krok(x.teraz.get(), None);
    x.bez(S);
    let s = x.snimky();
    assert_eq!((s.len(), x.s.stav(x.teraz.get()).faza), (1, Faza::Pozastavene), "{s:?}");
    assert!((s[0].1 - videl).abs() <= 1, "tá istá snímka {videl} → {}", s[0].1);
    assert!((x.poloha_ms() - poloha).abs() < 45, "{poloha} → {}", x.poloha_ms());
    x.krokov = 0;
    x.bez(20 * S);
    assert!(x.krokov <= 1, "potom zase spí");
}

#[test]
fn karta_sa_nevrati_alebo_mizne_stale() {
    let mut x = mizne(&[2 * S], i64::MAX);
    x.bez(9 * S);
    assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Hra, "zvuk hrá, kým sa na kartu čaká");
    let mut x = mizne(&[S, 2 * S, 3 * S, 4 * S, 5 * S, 6 * S, 7 * S], 0);
    x.bez(6_500 * MS);
    assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Hra);
    x.bez(S);
    assert!(matches!(x.s.stav(x.teraz.get()).faza, Faza::Chyba(_)));
}

#[test]
fn obraz_ktory_nevieme_necha_hrat_zvuk() {
    let teraz = Rc::new(Cell::new(100 * S));
    let karta = Rc::new(RefCell::new(Karta { teraz: teraz.clone(), ..Karta::default() }));
    let vystup = Some(karta.clone());
    let mut s: Slucka<Hned, Zapis> = Slucka::nova(
        Box::new(|_| Ok(Box::new(film()) as Box<dyn Kontajner>)),
        Box::new(Vystupy { karty: VecDeque::from([vystup.clone(), vystup]), teraz: None, vybrany: false }),
        Box::new(|_, _| Err("tento obraz nevieme".into())),
        Zapis::default(),
        VolbyPrehravania::default(),
    );
    s.zacni(0, teraz.get());
    let mut x = Pokus { s, teraz, karta, ponahla: Rc::default(), krokov: 0 };
    x.bez(5 * S);
    let stav = x.s.stav(x.teraz.get());
    assert_eq!((stav.faza, stav.video), (Faza::Hra, None));
    assert_eq!(stav.upozornenie.as_deref(), Some("tento obraz nevieme"));
    assert!((stav.poloha_ns - 5 * S).abs() < 40 * MS, "{}", stav.poloha_ns);
    x.bez(6 * S);
    assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Skoncene);
}

#[test]
fn posun_zvuku_pocas_filmu() {
    let mut x = Pokus::novy(film, vec![true], None);
    x.bez(2 * S);
    for (posun, ma) in [(300, 300), (-400, -400), (-9_000, -2_000), (0, 0)] {
        x.s.posun_zvuku(posun * MS, x.teraz.get());
        x.bez(200 * MS);
        x.snimky();
        x.bez(S + 100 * MS + (ma - posun).abs() / 4 * MS);
        assert_eq!(x.s.stav(x.teraz.get()).posun_zvuku_ns, ma * MS);
        // zvuk neskôr = obraz je pred ním
        let pred = -x.meskanie_ms();
        assert!((pred - ma).abs() < 45, "posun {posun}: obraz je {pred} ms pred zvukom");
    }
    let p = x.s.stav(x.teraz.get()).pocty;
    assert_eq!((p.podteceni, p.skokov_hodin), (0, 0), "zvuk to nepreruší");
    x.s.posun_zvuku(-500 * MS, x.teraz.get());
    x.bez(12 * S);
    let stav = x.s.stav(x.teraz.get());
    assert_eq!(stav.faza, Faza::Skoncene);
    let s = x.snimky();
    assert_eq!(s.last().unwrap().1, 239, "obraz sa dohrá aj po konci zvuku");
    assert!(s[s.len() - 40..].windows(2).all(|w| w[1].1 == w[0].1 + 1), "plynulo");
}

#[test]
fn posun_titulkov() {
    let vety = |x: &Pokus| {
        let stav = x.s.stav(x.teraz.get());
        let t = stav.poloha_ns;
        stav.texty.iter().filter(|u| u.od_ns <= t && t < u.do_ns).map(Titulok::text).collect::<Vec<_>>()
    };
    let so_zoznamom = || Subor { zoznam: true, ..s_titulkami() };
    for (subor, vie_dopredu) in [(so_zoznamom as fn() -> Subor, true), (s_titulkami as fn() -> Subor, false)]
    {
        let mut x = Pokus::novy(subor, vec![true], None);
        x.s.vyber_titulky(Some(2), x.teraz.get());
        x.bez(4 * S + 500 * MS);
        assert_eq!(vety(&x), ["veta 2"]);
        // o sekundu neskôr: v čase 4,5 s ešte nič, v 5,5 s veta 2
        x.s.posun_titulkov(S, x.teraz.get());
        x.bez(100 * MS);
        assert!(vety(&x).is_empty());
        x.bez(900 * MS);
        assert_eq!(vety(&x), ["veta 2"]);
        assert_eq!(x.s.stav(x.teraz.get()).posun_titulkov_ns, S);
        // o tri sekundy skôr: v čase 5,6 s je to miesto 8,6 s, teda veta 4
        x.s.posun_titulkov(-3 * S, x.teraz.get());
        x.bez(100 * MS);
        assert_eq!(vety(&x), if vie_dopredu { vec!["veta 4"] } else { vec![] });
        // po posune vo filme platí ďalej
        x.s.posun(2_500 * MS, x.teraz.get());
        x.bez(S);
        if vie_dopredu {
            assert_eq!(vety(&x), ["veta 3"]);
        }
        x.s.posun_titulkov(0, x.teraz.get());
        x.bez(700 * MS);
        assert_eq!(vety(&x), ["veta 2"]);
    }
}

#[test]
fn film_zo_siete_sa_neotvara_dvakrat() {
    let otvoreni = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let mut x = Pokus::novy(s_titulkami, vec![true], None);
    let o = otvoreni.clone();
    x.s.zdroj = Box::new(move |_| {
        o.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(Box::new(Subor { zoznam: true, ..s_titulkami() }))
    });
    for (povod, kolko) in [(Povod::Siet, 0), (Povod::Subor, 1)] {
        x.s.nastav_povod(povod);
        x.s.vyber_titulky(Some(2), x.teraz.get());
        x.s.posun_titulkov(-S, x.teraz.get());
        x.s.posun_titulkov(-2 * S, x.teraz.get());
        assert_eq!(otvoreni.load(std::sync::atomic::Ordering::Relaxed), kolko, "{povod:?}");
    }
}

thread_local! {
    /// Hodiny skúšky pre súbor, ktorého čítanie trvá.
    static POMALE_CITANIE: RefCell<Option<Rc<Cell<i64>>>> = const { RefCell::new(None) };
}

/// Zvuk je v súbore až o pol sekundy za obrazom a prvé pakety po otvorení sa čítajú pomalšie, než hrajú (disk sa
/// roztáča, sieť sa rozbieha).
#[derive(Debug)]
struct Pomaly {
    s: Subor,
    precitanych: u32,
    zvuk: VecDeque<Paket>,
    obraz_ns: i64,
}

impl Pomaly {
    fn novy() -> Self {
        Self { s: film(), precitanych: 0, zvuk: VecDeque::new(), obraz_ns: 0 }
    }
}

impl Kontajner for Pomaly {
    fn format(&self) -> FormatKontajnera {
        self.s.format()
    }
    fn stopy(&self) -> &[Stopa] {
        self.s.stopy()
    }
    fn trvanie_ns(&self) -> Option<i64> {
        self.s.trvanie_ns()
    }
    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        self.precitanych += 1;
        if self.precitanych <= 130 {
            POMALE_CITANIE.with_borrow(|h| h.iter().for_each(|h| h.set(h.get() + 25 * MS)));
        }
        loop {
            if let Some(z) = self.zvuk.pop_front_if(|z| z.pts.unwrap() + S / 2 <= self.obraz_ns) {
                return Ok(Some(z));
            }
            match self.s.dalsi_paket()? {
                Some(p) if p.stopa == 1 => self.zvuk.push_back(p),
                Some(p) => {
                    self.obraz_ns = p.pts.unwrap();
                    return Ok(Some(p));
                }
                None => return Ok(self.zvuk.pop_front()),
            }
        }
    }
    fn posun(&mut self, ciel: i64, s: Posun) -> Vysledok<i64> {
        (self.precitanych, self.obraz_ns) = (0, 0);
        self.zvuk.clear();
        self.s.posun(ciel, s)
    }
}

/// Po zmene jazyka alebo posune sa zvuk nesmie rozbehnúť s jediným blokom v zásobníku: kým by prišiel druhý, stíchol by.
#[test]
fn zvuk_zacne_az_so_zasobou() {
    let mut x = Pokus::novy(film, vec![true, true, true], None);
    POMALE_CITANIE.set(Some(x.teraz.clone()));
    x.s.zdroj = Box::new(|_| Ok(Box::new(Pomaly::novy())));
    x.bez(S);
    x.s.vyber_zvuk(1, x.teraz.get());
    x.bez(2 * S);
    x.s.posun(5 * S, x.teraz.get());
    // samotné čítanie trvá vyše troch sekúnd
    x.bez(6 * S);
    let s = x.s.stav(x.teraz.get());
    assert_eq!((s.faza, s.pocty.podteceni, s.pocty.skokov_hodin), (Faza::Hra, 0, 0), "{:?}", s.prerusenia);
    assert!(x.meskanie_ms().abs() < 60, "{}", x.meskanie_ms());
}

/// Prerušenie zvuku sa započíta aj po zmene stopy a je pri ňom miesto a dôvod.
#[test]
fn prerusenie_zvuku_ma_miesto_a_dovod() {
    let mut x = Pokus::novy(film, vec![true, true, true], None);
    x.bez(5 * S);
    // čítanie súboru zastane na 700 ms, zásoba je na pol sekundy
    x.teraz.set(x.teraz.get() + 700 * MS);
    x.bez(S);
    x.s.vyber_zvuk(1, x.teraz.get());
    x.bez(S);
    let s = x.s.stav(x.teraz.get());
    let v: Vec<_> = s.prerusenia.iter().map(|p| (p.poloha_ns / S, p.dovod)).collect();
    assert_eq!((s.pocty.podteceni, v), (1, vec![(5, Dovod::Pocitac)]));
}

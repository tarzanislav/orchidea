//! **H284 (A, 16. 12. 2026):** zásahy nočného tepelného pokusu ([`crate::nocny_pokus`]) do hardvéru.
//!
//! Len **pevný zoznam**: rýchlosť linky Ethernet (ethtool – `sys::ethernet_rychlost`, ako sieť podľa potreby R159),
//! strop taktu a počet jadier (úroveň strážcu – zapíše ju strážca sám), vlákna riadenej záťaže s nízkou prioritou
//! a jeden súbor ovládača `sklenik_vpu` ([`PAMAT_VPU`], H281 bed98731). **Nikdy** napätie (VDDEE, VDDCPU), nikdy
//! vnútorná pamäť eMMC, žiadne cesty zvonka. Každá zmena sa vráti – na konci pokusu, pri prerušení, pri poruche
//! zásahu aj pri zahodení zásahu (`Drop`).

use crate::nocny_pokus::{Opatrenie, Stav};
use crate::strazca::Uroven;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Pamäte SRAM nepoužitých blokov VPU (relatívne ku koreňu `/`) – jediný súbor, do ktorého pokus zapisuje.
pub const PAMAT_VPU: &str = "sys/bus/platform/devices/sklenik-vpu/pamat_vypnuta";
/// `takt_cpu`: strop v stave A (energeticky najúčinnejší takt S905X3, H281 ab83a8e4) a v stave B (najvyšší).
pub const TAKT_A_KHZ: u32 = 1_608_000;
pub const TAKT_B_KHZ: u32 = 1_908_000;
/// `takt_cpu`: jadrá zapnuté počas pokusu (2 vlákna záťaže).
pub const JADRA_TAKT: u32 = 2;
/// `ddr`: kopírovanie bajtov za sekundu (číta sa aj zapisuje – tok DDR v stave B je asi dvojnásobný).
pub const DDR_B_S: u64 = 300_000_000;
/// `siet`: ako dlho smie byť linka bez spojenia (zobudenie čipu siete, dohodnutie rýchlosti) – potom porucha.
pub const CAKANIE_NA_KABEL: Duration = Duration::from_secs(120);
/// `siet`: po zmene ponuky sa toľko čaká, kým sa overí dohodnutá rýchlosť.
pub const CAKANIE_NA_RYCHLOST: Duration = Duration::from_secs(90);
/// `takt_cpu`: dávka práce trvá pri strope A asi toľko sekúnd (raz za sekundu – nárazová práca ako plagáty Domova).
const DAVKA_S: f64 = 0.3;
/// `ddr`: veľké vyrovnávacie pamäte (mimo medzipamätí procesora) a malé (v L1 – stav A bez toku DDR).
const VELKY: usize = 8 << 20;
const MALY: usize = 16 << 10;
const KUS: usize = 1 << 20;

/// Stav siete pre zásah (zisťuje ho hlavná slučka).
#[derive(Debug, Clone, Copy, Default)]
pub struct Kontext<'a> {
    /// Drôtové rozhranie a či má spojenie (`carrier`).
    pub rozhranie: Option<(&'a str, bool)>,
    /// Kábel je zapojený (spojenie teraz alebo pri poslednom overení spiaceho čipu siete – R191).
    pub kabel_znamy: bool,
    /// Rýchlosť siete podľa potreby (ALR) pred pokusom – vráti sa po ňom.
    pub alr_mbs: u32,
    /// H300: čip siete bez EEE má natrvalo 100 Mb/s – pokus 100 vs. 1000 Mb/s sa nerobí (17. 12. na 02 zrušený pre
    /// teplotu: 57,7 °C za 17 min a stúpala).
    pub bez_gigabitu: bool,
    /// **H347:** smie pokus meniť rýchlosť linky (`siet_uspora=ano`)? Inak sa pokus siete nerobí – linka sa za behu
    /// nemení.
    pub linka_smie_menit: bool,
}

/// Čo zásah v kroku urobil.
#[derive(Debug, Default)]
pub struct Zmena {
    /// Riadky do denníka.
    pub riadky: Vec<String>,
    /// Zásah zmenil rýchlosť linky – minútu potom zmeny spojenia nie sú výpadky (R224).
    pub zmena_siete: bool,
}

/// Zásah jedného opatrenia.
#[derive(Debug)]
pub struct Zasah {
    pub opatrenie: Opatrenie,
    koren: PathBuf,
    takty: Vec<u32>,
    nastaveny: Option<Stav>,
    porucha: Option<&'static str>,
    rozhranie: Option<String>,
    povodna_mbs: Option<u32>,
    linka_mbs: Option<u32>,
    overit_od: Option<Instant>,
    bez_spojenia_od: Option<Instant>,
    pamat_zapisana: bool,
    zataz: Option<Zataz>,
}

fn citaj(p: &Path) -> Option<String> {
    fs::read_to_string(p).ok().map(|t| t.trim().to_string())
}

/// Dohodnutá rýchlosť linky (Mb/s) – len pri spojení.
pub fn rychlost_linky(koren: &Path, meno: &str) -> Option<u32> {
    let r = koren.join("sys/class/net").join(meno);
    (citaj(&r.join("carrier")).as_deref() == Some("1"))
        .then(|| citaj(&r.join("speed"))?.parse().ok())
        .flatten()
}

impl Zasah {
    /// `koren` = `/` (v skúškach vymyslený strom), `takty` = dostupné takty procesora (kHz).
    pub fn novy(opatrenie: Opatrenie, koren: &Path, takty: Vec<u32>) -> Zasah {
        Zasah {
            opatrenie,
            koren: koren.to_path_buf(),
            takty,
            nastaveny: None,
            porucha: None,
            rozhranie: None,
            povodna_mbs: None,
            linka_mbs: None,
            overit_od: None,
            bez_spojenia_od: None,
            pamat_zapisana: false,
            zataz: None,
        }
    }

    /// Pokus práve niečo drží (stav A alebo B).
    pub fn aktivny(&self) -> bool {
        self.nastaveny.is_some()
    }

    /// Počas pokusu (každé opatrenie) stojí sieť podľa potreby a spánok čipu siete – pozadie A aj B je rovnaké
    /// a minútové riadky zberaču čip siete nebudia.
    pub fn drzi_siet(&self) -> bool {
        self.aktivny()
    }

    /// Smie pokus začať (zariadenie má, čo opatrenie potrebuje)? Inak dôvod do riadku `NOCNY_POKUS_NEZACATY`.
    pub fn pred_zaciatkom(&self, k: &Kontext) -> Result<(), &'static str> {
        match self.opatrenie {
            Opatrenie::Siet => match k.rozhranie {
                None => Err("bez_siete"),
                Some(_) if !k.linka_smie_menit => Err("linka_pevna_h347"),
                Some(_) if !k.kabel_znamy => Err("bez_kabla"),
                Some(_) if k.bez_gigabitu => Err("bez_gigabitu_teplo"),
                Some(_) => Ok(()),
            },
            Opatrenie::TaktCpu if self.takty.contains(&TAKT_A_KHZ) && self.takty.contains(&TAKT_B_KHZ) => {
                Ok(())
            }
            Opatrenie::Ddr if !self.takty.is_empty() => Ok(()),
            Opatrenie::TaktCpu | Opatrenie::Ddr => Err("takty"),
            Opatrenie::PamatVpu => match citaj(&self.koren.join(PAMAT_VPU)).as_deref() {
                None => Err("bez_suboru_pamat_vypnuta"),
                Some("0") => Ok(()),
                Some(_) => Err("pamat_vpu_uz_vypnuta"),
            },
        }
    }

    /// Porucha zásahu počas pokusu (pokus sa preruší a všetko vráti).
    pub fn porucha(&self) -> Option<&'static str> {
        self.porucha
    }

    /// Nastaví žiadaný stav; `None` = pokus nebeží – vráti pôvodný stav (ak niečo držal).
    pub fn uplatni(&mut self, ziadany: Option<Stav>, k: &Kontext) -> Zmena {
        let mut z = Zmena::default();
        let Some(stav) = ziadany else {
            if self.aktivny() {
                self.obnov(&mut z);
            }
            return z;
        };
        if self.nastaveny.is_none() {
            self.porucha = None;
        }
        let kod = self.opatrenie.kod();
        match self.opatrenie {
            Opatrenie::Siet => self.siet(stav, k, &mut z),
            Opatrenie::TaktCpu | Opatrenie::Ddr => {
                let zataz = self.zataz.get_or_insert_with(|| {
                    z.riadky.push(format!(
                        "nočný pokus (H284): záťaž {} spustená (nízka priorita)",
                        if self.opatrenie == Opatrenie::Ddr {
                            "kopírovania 300 MB/s (1 vlákno)"
                        } else {
                            "2 vlákien – dávka raz za sekundu"
                        }
                    ));
                    Zataz::spusti(self.opatrenie)
                });
                zataz.cez_ddr.store(stav == Stav::B, Ordering::Relaxed);
            }
            Opatrenie::PamatVpu if self.nastaveny != Some(stav) => {
                let p = self.koren.join(PAMAT_VPU);
                let hodnota = if stav == Stav::B { "1" } else { "0" };
                self.pamat_zapisana |= stav == Stav::B;
                if fs::write(&p, hodnota).is_err() || citaj(&p).as_deref() != Some(hodnota) {
                    self.porucha = Some("zapis_pamat_vpu");
                    z.riadky
                        .push(format!("nočný pokus (H284): pamat_vypnuta={hodnota} sa nepodarilo zapísať"));
                }
            }
            Opatrenie::PamatVpu => {}
        }
        if self.nastaveny != Some(stav) {
            z.riadky.push(format!("nočný pokus (H284): {kod} – stav {}", stav.pismeno()));
        }
        self.nastaveny = Some(stav);
        z
    }

    fn siet(&mut self, stav: Stav, k: &Kontext, z: &mut Zmena) {
        let Some((meno, spojenie)) =
            k.rozhranie.filter(|r| self.rozhranie.as_deref().is_none_or(|m| m == r.0))
        else {
            self.porucha = Some("bez_siete");
            return;
        };
        if self.rozhranie.is_none() {
            self.rozhranie = Some(meno.to_string());
            self.povodna_mbs = Some(k.alr_mbs);
        }
        // čip siete sa po zobudení (R191) a po zmene ponuky dohodne za pár sekúnd – dlhšie bez spojenia je porucha
        if !spojenie {
            if self.bez_spojenia_od.get_or_insert_with(Instant::now).elapsed() >= CAKANIE_NA_KABEL {
                self.porucha = Some("bez_kabla");
            }
            return;
        }
        self.bez_spojenia_od = None;
        let chce = if stav == Stav::B { 1000 } else { 100 };
        if self.linka_mbs != Some(chce) {
            match crate::sys::ethernet_rychlost(meno, chce) {
                Ok(_) => {
                    self.linka_mbs = Some(chce);
                    self.overit_od = Some(Instant::now());
                    z.zmena_siete = true;
                    z.riadky.push(format!("nočný pokus (H284): sieť {meno} – ponuka najviac {chce} Mb/s"));
                }
                Err(e) => {
                    self.porucha = Some("zapis_siete");
                    z.riadky.push(format!(
                        "nočný pokus (H284): sieť {meno} – rýchlosť sa nepodarilo nastaviť ({e})"
                    ));
                }
            }
        } else if self.overit_od.is_some_and(|t| t.elapsed() >= CAKANIE_NA_RYCHLOST) {
            self.overit_od = None;
            let r = rychlost_linky(&self.koren, meno);
            if r != Some(chce) {
                // router bez gigabitu – B by sa nelíšilo od A; pokus nemá zmysel
                self.porucha = Some(if chce == 1000 { "bez_gigabitu" } else { "rychlost_linky" });
                z.riadky.push(format!(
                    "nočný pokus (H284): sieť {meno} – dohodnuté {} Mb/s namiesto {chce}",
                    r.map_or_else(|| "?".to_string(), |x| x.to_string())
                ));
            }
        }
    }

    /// Vráti všetko, čo zásah zmenil (záťaž, pamäte VPU, rýchlosť linky ako pred pokusom).
    fn obnov(&mut self, z: &mut Zmena) {
        if let Some(t) = self.zataz.take() {
            t.zastav();
            z.riadky.push("nočný pokus (H284): záťaž zastavená".into());
        }
        if std::mem::take(&mut self.pamat_zapisana) {
            let p = self.koren.join(PAMAT_VPU);
            let ok = fs::write(&p, "0").is_ok() && citaj(&p).as_deref() == Some("0");
            z.riadky.push(format!(
                "nočný pokus (H284): pamäte VPU {}",
                if ok {
                    "znova zapnuté (pamat_vypnuta=0)"
                } else {
                    "sa nepodarilo vrátiť – pamat_vypnuta≠0"
                }
            ));
        }
        if let (Some(meno), Some(p), Some(_)) =
            (self.rozhranie.take(), self.povodna_mbs.take(), self.linka_mbs.take())
        {
            let r = crate::sys::ethernet_rychlost(&meno, p);
            z.zmena_siete = true;
            z.riadky.push(format!(
                "nočný pokus (H284): sieť {meno} – ponuka znova najviac {p} Mb/s (sieť podľa potreby){}",
                r.err().map_or_else(String::new, |e| format!(" – chyba: {e}"))
            ));
        }
        self.rozhranie = None;
        self.povodna_mbs = None;
        self.overit_od = None;
        self.bez_spojenia_od = None;
        self.nastaveny = None;
        z.riadky.push(format!("nočný pokus (H284): {} – pôvodný stav obnovený", self.opatrenie.kod()));
    }

    /// Úroveň strážcu počas pokusu: `takt_cpu` – 2 jadrá a strop A/B, `ddr` – 1 jadro na najnižšom takte (A aj B
    /// rovnako); inak bez zmeny. Teplotu stráži pokus sám (cieľ + 3 °C → koniec), núdza strážcu pokus ukončí.
    pub fn uroven(&self, u: Uroven, jadier: u32) -> Uroven {
        let Some(stav) = self.nastaveny else { return u };
        match self.opatrenie {
            Opatrenie::TaktCpu => Uroven {
                jadra: JADRA_TAKT.min(jadier.max(1)),
                takt_khz: if stav == Stav::B { TAKT_B_KHZ } else { TAKT_A_KHZ },
                ..u
            },
            Opatrenie::Ddr => {
                Uroven { jadra: 1, takt_khz: self.takty.iter().copied().min().unwrap_or(u.takt_khz), ..u }
            }
            Opatrenie::Siet | Opatrenie::PamatVpu => u,
        }
    }

    /// Veličina zásahu od posledného volania – overenie, že stav naozaj platí ([`Opatrenie::metrika`]).
    pub fn metrika(&mut self) -> Option<f64> {
        self.nastaveny?;
        match self.opatrenie {
            Opatrenie::Siet => {
                self.rozhranie.as_deref().and_then(|m| rychlost_linky(&self.koren, m)).map(f64::from)
            }
            Opatrenie::TaktCpu => self.zataz.as_mut()?.priemer_davky_ms(),
            Opatrenie::Ddr => self.zataz.as_mut()?.mb_s(),
            Opatrenie::PamatVpu => citaj(&self.koren.join(PAMAT_VPU))?.parse().ok(),
        }
    }
}

impl Drop for Zasah {
    fn drop(&mut self) {
        if self.aktivny() {
            let mut z = Zmena::default();
            self.obnov(&mut z);
            for r in z.riadky {
                crate::linux::hlas(&r);
            }
        }
    }
}

/// Vlákna riadenej záťaže (`takt_cpu`, `ddr`).
#[derive(Debug)]
struct Zataz {
    stop: Arc<AtomicBool>,
    /// `ddr`: kopírovať cez DDR (B), inak v medzipamäti (A).
    cez_ddr: Arc<AtomicBool>,
    prace_ns: Arc<AtomicU64>,
    davok: Arc<AtomicU64>,
    bajtov: Arc<AtomicU64>,
    vlakna: Vec<std::thread::JoinHandle<()>>,
    posledne_prace: (u64, u64),
    posledne_bajty: (Instant, u64),
}

impl Zataz {
    fn spusti(o: Opatrenie) -> Zataz {
        let mut z = Zataz {
            stop: Arc::new(AtomicBool::new(false)),
            cez_ddr: Arc::new(AtomicBool::new(false)),
            prace_ns: Arc::new(AtomicU64::new(0)),
            davok: Arc::new(AtomicU64::new(0)),
            bajtov: Arc::new(AtomicU64::new(0)),
            vlakna: Vec::new(),
            posledne_prace: (0, 0),
            posledne_bajty: (Instant::now(), 0),
        };
        if o == Opatrenie::Ddr {
            let (stop, ddr, bajtov) = (z.stop.clone(), z.cez_ddr.clone(), z.bajtov.clone());
            z.vlakna.push(std::thread::spawn(move || vlakno_kopirovania(&stop, &ddr, &bajtov)));
        } else {
            let davka = Arc::new(AtomicU64::new(0));
            for i in 0..JADRA_TAKT {
                let (stop, davka, ns, davok) =
                    (z.stop.clone(), davka.clone(), z.prace_ns.clone(), z.davok.clone());
                z.vlakna.push(std::thread::spawn(move || vlakno_prace(&stop, &davka, i == 0, &ns, &davok)));
            }
        }
        z
    }

    fn zastav(self) {
        self.stop.store(true, Ordering::Relaxed);
        for v in self.vlakna {
            let _ = v.join();
        }
    }

    /// Priemerné trvanie dávky (ms) od posledného volania.
    fn priemer_davky_ms(&mut self) -> Option<f64> {
        let (ns, d) = (self.prace_ns.load(Ordering::Relaxed), self.davok.load(Ordering::Relaxed));
        let (ns0, d0) = std::mem::replace(&mut self.posledne_prace, (ns, d));
        (d > d0).then(|| (ns - ns0) as f64 / (d - d0) as f64 / 1e6)
    }

    /// Skopírované MB/s od posledného volania.
    fn mb_s(&mut self) -> Option<f64> {
        let (teraz, b) = (Instant::now(), self.bajtov.load(Ordering::Relaxed));
        let (t0, b0) = std::mem::replace(&mut self.posledne_bajty, (teraz, b));
        let s = teraz.duration_since(t0).as_secs_f64();
        (s > 0.1).then(|| (b - b0) as f64 / s / 1e6)
    }
}

/// Čaká (po 100 ms, aby koniec pokusu nečakal); `false` = treba skončiť.
fn cakaj(stop: &AtomicBool, d: Duration) -> bool {
    let koniec = Instant::now() + d;
    while !stop.load(Ordering::Relaxed) {
        let teraz = Instant::now();
        if teraz >= koniec {
            return true;
        }
        std::thread::sleep((koniec - teraz).min(Duration::from_millis(100)));
    }
    false
}

/// Jeden prechod bloku 8×8 – celočíselný motýlik ako pri IDCT dekodéra JPEG (plagáty Domova), všetko v L1.
fn prechod(b: &mut [u32; 64]) {
    for r in b.chunks_exact_mut(8) {
        for i in 0..4 {
            let (p, q) = (r[i], r[7 - i]);
            r[i] = p.wrapping_add(q).rotate_left(3);
            r[7 - i] = p.wrapping_sub(q).wrapping_mul(0x9E37_79B9);
        }
    }
    std::hint::black_box(b);
}

/// `takt_cpu`: raz za sekundu dávka pevnej práce (rovnaká v A aj B), čas dávky sa meria. Prvé vlákno najprv odmeria
/// veľkosť dávky (asi 0,3 s pri strope A) – až keď strážca uplatní strop pokusu.
fn vlakno_prace(
    stop: &AtomicBool,
    davka: &AtomicU64,
    kalibruje: bool,
    prace_ns: &AtomicU64,
    davok: &AtomicU64,
) {
    let _ = crate::sys::nizka_priorita();
    let mut blok = [0u32; 64];
    for (i, x) in blok.iter_mut().enumerate() {
        *x = (i as u32).wrapping_mul(2_654_435_761);
    }
    if !cakaj(stop, Duration::from_secs(6)) {
        return;
    }
    if kalibruje {
        // 1 s zahriatie (regulátor taktu schedutil vystúpi na strop), potom 1 s počítania
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(1) && !stop.load(Ordering::Relaxed) {
            prechod(&mut blok);
        }
        let (t, mut n) = (Instant::now(), 0u64);
        while t.elapsed() < Duration::from_secs(1) && !stop.load(Ordering::Relaxed) {
            prechod(&mut blok);
            n += 1;
        }
        davka.store(((n as f64 * DAVKA_S) as u64).max(1), Ordering::Relaxed);
    }
    let n = loop {
        match davka.load(Ordering::Relaxed) {
            0 if !cakaj(stop, Duration::from_millis(100)) => return,
            0 => {}
            n => break n,
        }
    };
    let (mut zaciatok, mut k) = (Instant::now(), 0u64);
    while !stop.load(Ordering::Relaxed) {
        let t0 = Instant::now();
        for i in 0..n {
            if i % 4096 == 0 && stop.load(Ordering::Relaxed) {
                return;
            }
            prechod(&mut blok);
        }
        prace_ns.fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
        davok.fetch_add(1, Ordering::Relaxed);
        k += 1;
        let ciel = zaciatok + Duration::from_secs(k);
        let teraz = Instant::now();
        if ciel > teraz {
            if !cakaj(stop, ciel - teraz) {
                return;
            }
        } else {
            // nestíha – tempo sa nedobieha (pevná práca za sekundu, nie viac)
            (zaciatok, k) = (teraz, 0);
        }
    }
}

/// `ddr`: kopírovanie [`DDR_B_S`] po 100 ms – v stave B medzi dvoma 8 MiB poľami (cez DDR), v stave A rovnaký počet
/// bajtov v 16 KiB poliach (v medzipamäti L1) – práca procesora je v oboch stavoch rovnaká, líši sa len tok DDR.
fn vlakno_kopirovania(stop: &AtomicBool, cez_ddr: &AtomicBool, bajtov: &AtomicU64) {
    let _ = crate::sys::nizka_priorita();
    let (vz, mut vd) = (vec![0x5Au8; VELKY], vec![0u8; VELKY]);
    let (mz, mut md) = (vec![0xA5u8; MALY], vec![0u8; MALY]);
    let na_krok = (DDR_B_S / 10) as usize;
    let (mut zaciatok, mut k, mut poz) = (Instant::now(), 0u32, 0usize);
    while !stop.load(Ordering::Relaxed) {
        let ddr = cez_ddr.load(Ordering::Relaxed);
        let mut zostava = na_krok;
        while zostava > 0 {
            let n = if ddr {
                let n = zostava.min(KUS).min(VELKY - poz);
                vd[poz..poz + n].copy_from_slice(&vz[poz..poz + n]);
                std::hint::black_box(&mut vd);
                poz = (poz + n) % VELKY;
                n
            } else {
                let n = zostava.min(MALY);
                md[..n].copy_from_slice(&mz[..n]);
                std::hint::black_box(&mut md);
                n
            };
            zostava -= n;
        }
        bajtov.fetch_add(na_krok as u64, Ordering::Relaxed);
        k += 1;
        let ciel = zaciatok + Duration::from_millis(100) * k;
        let teraz = Instant::now();
        if ciel > teraz {
            if !cakaj(stop, ciel - teraz) {
                return;
            }
        } else if teraz - ciel > Duration::from_secs(1) {
            (zaciatok, k) = (teraz, 0);
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn strom(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("h284-{meno}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join(PAMAT_VPU).parent().expect("priečinok")).expect("strom");
        d
    }

    /// Prerušenie (stav `None`) vráti pamäte VPU; zásah píše len do svojho súboru.
    #[test]
    fn h284_pamat_vpu_navrat_pri_preruseni() {
        let d = strom("pamat");
        let p = d.join(PAMAT_VPU);
        let k = Kontext::default();
        let mut z = Zasah::novy(Opatrenie::PamatVpu, &d, Vec::new());
        assert_eq!(z.pred_zaciatkom(&k), Err("bez_suboru_pamat_vypnuta"));
        fs::write(&p, "0\n").expect("zápis");
        assert_eq!(z.pred_zaciatkom(&k), Ok(()));
        z.uplatni(Some(Stav::A), &k);
        assert_eq!(fs::read_to_string(&p).expect("čítanie"), "0");
        let r = z.uplatni(Some(Stav::B), &k);
        assert_eq!(fs::read_to_string(&p).expect("čítanie"), "1");
        assert!(r.riadky.iter().any(|r| r.contains("pamat_vpu – stav B")), "{r:?}");
        assert_eq!(z.metrika(), Some(1.0));
        // prerušenie uprostred B – hneď späť 0
        let r = z.uplatni(None, &k);
        assert_eq!(fs::read_to_string(&p).expect("čítanie"), "0");
        assert!(!z.aktivny() && r.riadky.iter().any(|r| r.contains("pôvodný stav obnovený")));
        assert_eq!(z.porucha(), None);
        // zahodenie zásahu v stave B tiež vráti
        z.uplatni(Some(Stav::B), &k);
        drop(z);
        assert_eq!(fs::read_to_string(&p).expect("čítanie"), "0");
        // už vypnuté niekým iným – pokus nezačne
        fs::write(&p, "1").expect("zápis");
        assert_eq!(
            Zasah::novy(Opatrenie::PamatVpu, &d, Vec::new()).pred_zaciatkom(&k),
            Err("pamat_vpu_uz_vypnuta")
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn h284_uroven_a_podmienky() {
        let u = Uroven { jadra: 1, takt_khz: 1_000_000, prikon: 0.2, vykon: 0.1 };
        let takty = vec![1_000_000, 1_200_000, 1_608_000, 1_908_000];
        let mut z = Zasah::novy(Opatrenie::TaktCpu, Path::new("/neexistuje"), takty.clone());
        assert_eq!(z.uroven(u, 4), u, "pokus nebeží – strážca bez zmeny");
        assert_eq!(z.pred_zaciatkom(&Kontext::default()), Ok(()));
        z.nastaveny = Some(Stav::B);
        assert_eq!((z.uroven(u, 4).jadra, z.uroven(u, 4).takt_khz), (2, TAKT_B_KHZ));
        z.nastaveny = Some(Stav::A);
        assert_eq!(z.uroven(u, 4).takt_khz, TAKT_A_KHZ);
        z.nastaveny = None;
        let z = Zasah::novy(Opatrenie::TaktCpu, Path::new("/"), vec![600_000, 1_200_000]);
        assert_eq!(z.pred_zaciatkom(&Kontext::default()), Err("takty"));
        let mut z = Zasah::novy(Opatrenie::Ddr, Path::new("/"), takty);
        z.nastaveny = Some(Stav::B);
        assert_eq!((z.uroven(u, 4).jadra, z.uroven(u, 4).takt_khz), (1, 1_000_000));
        z.nastaveny = None;
        // sieť: bez rozhrania, bez kábla, s káblom
        let z = Zasah::novy(Opatrenie::Siet, Path::new("/"), Vec::new());
        assert_eq!(z.pred_zaciatkom(&Kontext::default()), Err("bez_siete"));
        let k = Kontext {
            rozhranie: Some(("eth0", false)),
            kabel_znamy: false,
            alr_mbs: 10,
            bez_gigabitu: false,
            linka_smie_menit: true,
        };
        assert_eq!(z.pred_zaciatkom(&k), Err("bez_kabla"));
        // H347: bez `siet_uspora=ano` sa linka za behu nemení – pokus siete sa nezačne
        assert_eq!(
            z.pred_zaciatkom(&Kontext { kabel_znamy: true, linka_smie_menit: false, ..k }),
            Err("linka_pevna_h347")
        );
        assert_eq!(z.pred_zaciatkom(&Kontext { kabel_znamy: true, ..k }), Ok(()));
        // H300: čip siete bez EEE – pokus o gigabit sa nezačne
        assert_eq!(
            z.pred_zaciatkom(&Kontext { kabel_znamy: true, bez_gigabitu: true, ..k }),
            Err("bez_gigabitu_teplo")
        );
    }

    /// Sieť bez spojenia: zásah na rozhranie nesiahne (čaká na zobudenie čipu siete), pri návrate nemení nič.
    #[test]
    fn h284_siet_bez_spojenia_nemeni_nic() {
        let mut z = Zasah::novy(Opatrenie::Siet, Path::new("/neexistuje"), Vec::new());
        let k = Kontext {
            rozhranie: Some(("eth9", false)),
            kabel_znamy: true,
            alr_mbs: 10,
            bez_gigabitu: false,
            linka_smie_menit: true,
        };
        let r = z.uplatni(Some(Stav::A), &k);
        assert!(!r.zmena_siete && z.porucha().is_none() && z.drzi_siet());
        let r = z.uplatni(None, &k);
        assert!(!r.zmena_siete && !z.drzi_siet(), "linka sa nemenila – netreba ju vracať");
        assert_eq!(rychlost_linky(Path::new("/neexistuje"), "eth9"), None);
    }

    /// Záťaž `ddr` beží s tempom a zastaví sa hneď; `takt_cpu` zastaví aj počas čakania na strop.
    #[test]
    fn h284_zataz_tempo_a_zastavenie() {
        let mut z = Zataz::spusti(Opatrenie::Ddr);
        std::thread::sleep(Duration::from_millis(350));
        let mb = z.mb_s().expect("MB/s");
        assert!(mb > 100.0 && mb < 700.0, "tempo ~300 MB/s: {mb}");
        let t = Instant::now();
        z.zastav();
        assert!(t.elapsed() < Duration::from_secs(2));
        let z = Zataz::spusti(Opatrenie::TaktCpu);
        let t = Instant::now();
        z.zastav();
        assert!(t.elapsed() < Duration::from_secs(1), "vlákna práce skončia počas čakania");
        let mut b = [1u32; 64];
        prechod(&mut b);
        assert_ne!(b, [1u32; 64]);
    }
}

//! **H511 – plagáty zo servera zberača v domácej sieti (strana krabičky)** – protokol
//! v [`sklenik_korene::plagaty_doma`]. Vlastník 1. 1. 2027: čo je doma raz stiahnuté, sa nesmie sťahovať znova;
//! plagáty zbiera centrálne server.
//!
//! - **Pred internetom** sa služba plagátov opýta domova ([`Doma::daj`]) – kľúč domácnosti má len proces 1, proces TV
//!   sa ho pýta cez soket [`SOKET`] (len root, v pamäti), proces 1 zberača.
//! - **Bez zdržania:** jedna otázka najviac [`CAKAJ`]; keď domov neodpovie, [`PAUZA`] až [`NAJDLHSIA_PAUZA`] sa naň
//!   nečaká (starý zberač [`STARY_ZBERAC`]). Mimo domácej siete je všetko ako doteraz.
//! - **Odovzdanie serveru** ([`zapni`]): v pokoji a v chlade krabička povie serveru mená plagátov na svojej karte a
//!   pošle len tie, ktoré mu chýbajú – po malých dávkach. Adresy ani názvy nikdy, do denníka len počty.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sklenik_korene::plagaty_doma::{self as pd, Odpoved, Ziadost};

/// Soket procesu 1 (RAM, len root).
pub const SOKET: &str = "/run/sklenik/plagaty.sock";
/// Najdlhšie čakanie na zberač pri jednej otázke.
const CAKAJ: Duration = Duration::from_secs(2);
/// Nahratie dávky (pár MB).
const CAKAJ_NAHRATIE: Duration = Duration::from_secs(20);
const PAUZA: Duration = Duration::from_secs(60);
const NAJDLHSIA_PAUZA: Duration = Duration::from_secs(300);
const STARY_ZBERAC: Duration = Duration::from_secs(3600);
/// Najväčšia správa cez soket.
const NAJVIAC_SPRAVA: usize = pd::NAJVIAC_DAVKA_B + pd::NAJVIAC_B + (64 << 10);
/// Jedna dávka odovzdania serveru.
const DAVKA_SUBOROV: usize = 40;
const DAVKA_B: usize = 3 << 19;
/// Odovzdanie: krok vlákna, prvé zisťovanie po štarte a ďalšie.
const KROK_KAZDYCH: Duration = Duration::from_secs(30);
const PRVE_PO: Duration = Duration::from_secs(5 * 60);
const ZISTIT_KAZDYCH: Duration = Duration::from_secs(6 * 3600);
const PO_CHYBE: Duration = Duration::from_secs(3600);

/// Prečo domov neodpovedal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chyba {
    /// zberač túto žiadosť ešte nepozná
    Stary,
    Nedostupny,
}

// ------------------------------------------------------------------------------------------------ soket

fn posli(s: &mut UnixStream, stav: u8, d: &[u8]) -> io::Result<()> {
    let mut v = Vec::with_capacity(d.len() + 5);
    v.push(stav);
    v.extend_from_slice(&(d.len() as u32).to_le_bytes());
    v.extend_from_slice(d);
    s.write_all(&v)
}

fn prijmi(s: &mut UnixStream) -> io::Result<(u8, Vec<u8>)> {
    let mut h = [0u8; 5];
    s.read_exact(&mut h)?;
    let n = u32::from_le_bytes([h[1], h[2], h[3], h[4]]) as usize;
    if n > NAJVIAC_SPRAVA {
        return Err(io::Error::other("priveľká správa"));
    }
    let mut d = vec![0u8; n];
    s.read_exact(&mut d)?;
    Ok((h[0], d))
}

/// Otázka zberaču (proces 1).
type Zberac<'a> = &'a dyn Fn(Vec<u8>, Duration) -> Result<Vec<u8>, String>;

/// Jedno spojenie procesu TV: otázka zberaču a odpoveď späť.
fn vybav(s: &mut UnixStream, zberac: Zberac<'_>) -> io::Result<()> {
    s.set_read_timeout(Some(CAKAJ))?;
    s.set_write_timeout(Some(CAKAJ))?;
    let (_, d) = prijmi(s)?;
    let cakaj = match Ziadost::z_bajtov(&d) {
        Ok(Ziadost::Uloz(_)) => CAKAJ_NAHRATIE,
        Ok(_) => CAKAJ,
        Err(_) => return posli(s, 1, b""),
    };
    match zberac(d, cakaj) {
        Ok(o) => posli(s, 0, &o),
        Err(e) if e.contains(sklenik_korene::zber::BEZ_ZNACKY) || e.contains("neznáma žiadosť") => {
            posli(s, 2, b"")
        }
        Err(_) => posli(s, 1, b""),
    }
}

/// **Proces 1 TV krabičky so zberačom:** počúva otázky procesu TV (raz).
pub fn pocuvaj() {
    static SPUSTENE: AtomicBool = AtomicBool::new(false);
    if SPUSTENE.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new().name("plagaty-doma".into()).spawn(|| {
        let _ = crate::sys::nizka_priorita();
        if let Err(e) = pocuvaj_na(Path::new(SOKET), &|d, cakaj| {
            let s = crate::zber::identita_spravy().s("ziadost", pd::ZIADOST).s_obsahom(d);
            crate::zber::poziadaj_hned(s, cakaj)
        }) {
            println!("plagáty doma: soket ({:?}) – plagáty ako doteraz z internetu", e.kind());
        }
    });
}

fn pocuvaj_na(soket: &Path, zberac: Zberac<'_>) -> io::Result<()> {
    if let Some(p) = soket.parent() {
        std::fs::create_dir_all(p)?;
    }
    let _ = std::fs::remove_file(soket);
    let l = UnixListener::bind(soket)?;
    std::fs::set_permissions(soket, std::fs::Permissions::from_mode(0o600))?;
    for s in l.incoming() {
        match s {
            Ok(mut s) => drop(vybav(&mut s, zberac)),
            Err(_) => std::thread::sleep(Duration::from_secs(1)),
        }
    }
    Ok(())
}

fn cez_soket(soket: &Path, d: &[u8], cakaj: Duration) -> Result<Vec<u8>, Chyba> {
    let io = || -> io::Result<(u8, Vec<u8>)> {
        let mut s = UnixStream::connect(soket)?;
        s.set_read_timeout(Some(cakaj))?;
        s.set_write_timeout(Some(cakaj))?;
        posli(&mut s, 0, d)?;
        prijmi(&mut s)
    };
    match io() {
        Ok((0, d)) => Ok(d),
        Ok((2, _)) => Err(Chyba::Stary),
        _ => Err(Chyba::Nedostupny),
    }
}

// ------------------------------------------------------------------------------------------------ proces TV

type Otazka = Box<dyn Fn(&[u8], Duration) -> Result<Vec<u8>, Chyba> + Send + Sync>;

/// Domov z pohľadu procesu TV.
pub struct Doma {
    otazka: Otazka,
    /// dokedy sa nepýtať a posledná pauza
    pauza: Mutex<(Option<Instant>, Duration)>,
}

impl Doma {
    pub fn krabicky() -> Doma {
        // vybavenie viacerých vlákien služby ide procesom 1 po jednom – čakanie o niečo dlhšie ako jeho
        Doma::s_otazkou(Box::new(|d, cakaj| cez_soket(Path::new(SOKET), d, cakaj + CAKAJ * 2)))
    }

    pub fn s_otazkou(otazka: Otazka) -> Doma {
        Doma { otazka, pauza: Mutex::new((None, Duration::ZERO)) }
    }

    fn poziadaj(&self, z: &Ziadost, cakaj: Duration) -> Option<Odpoved> {
        let zamok = || self.pauza.lock().unwrap_or_else(|e| e.into_inner());
        if zamok().0.is_some_and(|t| t > Instant::now()) {
            return None;
        }
        let r = (self.otazka)(&z.do_bajtov(), cakaj)
            .and_then(|b| Odpoved::z_bajtov(&b).map_err(|_| Chyba::Nedostupny));
        let mut p = zamok();
        match r {
            Ok(o) => {
                *p = (None, Duration::ZERO);
                Some(o)
            }
            Err(ch) => {
                let d = match ch {
                    Chyba::Stary => STARY_ZBERAC,
                    Chyba::Nedostupny => (p.1 * 2).clamp(PAUZA, NAJDLHSIA_PAUZA),
                };
                *p = (Some(Instant::now() + d), d);
                None
            }
        }
    }

    /// Prvý z `mena`, ktorý je doma.
    pub fn daj(&self, mut mena: Vec<String>) -> Option<pd::Subor> {
        mena.truncate(pd::NAJVIAC_KANDIDATOV);
        match self.poziadaj(&Ziadost::Daj(mena.clone()), CAKAJ)? {
            Odpoved::Mam((m, d)) if mena.contains(&m) => Some((m, d)),
            _ => None,
        }
    }
}

// ------------------------------------------------------------------------------------------------ odovzdanie

/// Karta pri odovzdávaní: mená plagátov a obsah (len čítanie).
pub trait Karta {
    fn mena(&mut self) -> Option<Vec<String>>;
    /// Obrázky podľa mien – po celkovú veľkosť `najviac_b`; vráti aj počet spracovaných mien.
    fn citaj(&mut self, mena: &[String], najviac_b: usize) -> Option<(Vec<pd::Subor>, usize)>;
}

fn mena_v(dir: &Path) -> Vec<String> {
    (0..16)
        .flat_map(|i| std::fs::read_dir(dir.join(format!("{i:x}"))).into_iter().flatten().flatten())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|m| pd::platne_meno(m))
        .collect()
}

fn citaj_v(dir: &Path, mena: &[String], najviac_b: usize) -> (Vec<pd::Subor>, usize) {
    let mut v = Vec::new();
    let mut b = 0;
    for (i, m) in mena.iter().enumerate() {
        let c = dir.join(&m[..1]).join(m);
        let maly = std::fs::metadata(&c).is_ok_and(|x| x.len() <= pd::NAJVIAC_B as u64);
        if let Some(d) = maly.then(|| std::fs::read(&c).ok()).flatten().filter(|d| pd::platny_obrazok(m, d)) {
            b += d.len();
            v.push((m.clone(), d));
        }
        if b >= najviac_b {
            return (v, i + 1);
        }
    }
    (v, mena.len())
}

/// 2. oddiel karty – pripojený len na čas volania.
struct KartaKrabicky;

impl KartaKrabicky {
    fn s_priecinkom<T>(f: impl FnOnce(&Path) -> T) -> Option<T> {
        let k = crate::pocasie_domova::karta()?;
        let o = k.0.otvor_na_datovom_citanie("ORCHIDEA/PAMAT/PLAGATY").ok()?;
        Some(f(o.priecinok()))
    }
}

impl Karta for KartaKrabicky {
    fn mena(&mut self) -> Option<Vec<String>> {
        Self::s_priecinkom(mena_v)
    }
    fn citaj(&mut self, mena: &[String], najviac_b: usize) -> Option<(Vec<pd::Subor>, usize)> {
        Self::s_priecinkom(|d| citaj_v(d, mena, najviac_b))
    }
}

/// Stav odovzdávania: čo serveru ešte chýba.
#[derive(Default)]
struct Odovzdanie {
    poslat: VecDeque<String>,
    zistit: Option<Instant>,
    poslane: usize,
}

impl Odovzdanie {
    /// Jeden krok (zistenie alebo jedna dávka); riadok do denníka, keď je všetko odovzdané.
    fn krok(&mut self, doma: &Doma, karta: &mut dyn Karta, teraz: Instant) -> Option<String> {
        if self.poslat.is_empty() {
            if self.zistit.is_some_and(|t| t > teraz) {
                return None;
            }
            self.zistit = Some(teraz + PO_CHYBE);
            let mena = karta.mena()?;
            for c in mena.chunks(pd::NAJVIAC_MIEN) {
                match doma.poziadaj(&Ziadost::Chyba(c.to_vec()), CAKAJ)? {
                    Odpoved::Chcem(m) => self.poslat.extend(m),
                    _ => return None,
                }
            }
            self.zistit = Some(teraz + ZISTIT_KAZDYCH);
            return None;
        }
        let davka: Vec<String> = self.poslat.iter().take(DAVKA_SUBOROV).cloned().collect();
        let (subory, n) = karta.citaj(&davka, DAVKA_B)?;
        if !subory.is_empty() {
            let k = subory.len();
            match doma.poziadaj(&Ziadost::Uloz(subory), CAKAJ_NAHRATIE) {
                Some(Odpoved::Prijate(_)) => self.poslane += k,
                // server práve neukladá alebo mlčí – celé znova neskôr
                _ => {
                    self.poslat.clear();
                    self.zistit = Some(teraz + PO_CHYBE);
                    return None;
                }
            }
        }
        self.poslat.drain(..n.clamp(1, self.poslat.len()));
        (self.poslat.is_empty() && self.poslane > 0)
            .then(|| format!("PLAGATY_DOMA odovzdane_serveru={}", std::mem::take(&mut self.poslane)))
    }
}

/// **Proces TV:** vlákno odovzdávania (raz; `smie` = nič nehrá, pokoj, chlad).
pub fn zapni(smie: fn() -> bool) {
    static SPUSTENE: AtomicBool = AtomicBool::new(false);
    if SPUSTENE.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new().name("plagaty-serveru".into()).spawn(move || {
        let _ = crate::sys::nizka_priorita();
        let doma = Doma::krabicky();
        let mut o = Odovzdanie { zistit: Some(Instant::now() + PRVE_PO), ..Default::default() };
        loop {
            std::thread::sleep(KROK_KAZDYCH);
            if smie()
                && !crate::predchladenie::drzi()
                && let Some(r) = o.krok(&doma, &mut KartaKrabicky, Instant::now())
            {
                println!("{r}");
            }
        }
    });
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::sync::Arc;

    fn meno(i: usize) -> String {
        format!("{i:024x}.jpg")
    }
    fn jpg(n: usize) -> Vec<u8> {
        let mut v = vec![0xFF, 0xD8, 0xFF];
        v.resize(n, 7);
        v
    }
    fn docasny(m: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("h511-klic-{m}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn h511_cez_soket() {
        let d = docasny("soket");
        let soket = d.join("x/p.sock");
        let s2 = soket.clone();
        std::thread::spawn(move || {
            let _ = pocuvaj_na(&s2, &|b, cakaj| match Ziadost::z_bajtov(&b)? {
                Ziadost::Daj(m) if m[0] == meno(1) => Ok(Odpoved::Mam((meno(1), jpg(50))).do_bajtov()),
                Ziadost::Daj(_) => Ok(Odpoved::Nic.do_bajtov()),
                Ziadost::Chyba(_) => Err("zberač: neznáma žiadosť".into()),
                Ziadost::Uloz(_) => {
                    assert_eq!(cakaj, CAKAJ_NAHRATIE);
                    Err("spojenie".into())
                }
            });
        });
        let od = Instant::now();
        while !soket.exists() && od.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(std::fs::metadata(&soket).unwrap().permissions().mode() & 0o777, 0o600);
        let p = |z: Ziadost| cez_soket(&soket, &z.do_bajtov(), Duration::from_secs(10));
        let o = p(Ziadost::Daj(vec![meno(1)])).unwrap();
        assert_eq!(Odpoved::z_bajtov(&o), Ok(Odpoved::Mam((meno(1), jpg(50)))));
        assert_eq!(p(Ziadost::Chyba(vec![meno(2)])), Err(Chyba::Stary));
        assert_eq!(p(Ziadost::Uloz(vec![(meno(2), jpg(9))])), Err(Chyba::Nedostupny));
        assert_eq!(cez_soket(&soket, b"zle", Duration::from_secs(10)), Err(Chyba::Nedostupny));
        assert_eq!(cez_soket(&d.join("nie"), b"", CAKAJ), Err(Chyba::Nedostupny));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn h511_pauza_po_chybe() {
        let n = Arc::new(Mutex::new(0));
        let n2 = Arc::clone(&n);
        let d = Doma::s_otazkou(Box::new(move |_, _| {
            *n2.lock().unwrap() += 1;
            Err(Chyba::Nedostupny)
        }));
        assert!(d.daj(vec![meno(1)]).is_none() && d.daj(vec![meno(1)]).is_none());
        assert_eq!(*n.lock().unwrap(), 1, "druhýkrát sa nečaká");
        assert_eq!(d.pauza.lock().unwrap().1, PAUZA);
        d.pauza.lock().unwrap().0 = None;
        assert!(d.daj(vec![meno(1)]).is_none());
        assert_eq!(d.pauza.lock().unwrap().1, PAUZA * 2);
    }

    struct Priecinok(std::path::PathBuf);
    impl Karta for Priecinok {
        fn mena(&mut self) -> Option<Vec<String>> {
            Some(mena_v(&self.0))
        }
        fn citaj(&mut self, m: &[String], b: usize) -> Option<(Vec<pd::Subor>, usize)> {
            Some(citaj_v(&self.0, m, b))
        }
    }

    #[test]
    fn h511_odovzdanie_len_chybajuce() {
        let d = docasny("odovzdanie");
        for i in 0..100 {
            let m = format!("{:x}{i:023x}.jpg", i % 16);
            std::fs::create_dir_all(d.join(&m[..1])).unwrap();
            std::fs::write(d.join(&m[..1]).join(&m), jpg(100 + i)).unwrap();
        }
        std::fs::write(d.join("0/STAV.TXT"), "x").unwrap();
        std::fs::write(d.join("0").join(format!("0{:023x}.jpg", 999)), "nie obrázok").unwrap();
        // server už prvých 10 má
        let ma: Arc<Mutex<std::collections::HashSet<String>>> =
            Arc::new(Mutex::new((0..10).map(|i| format!("{:x}{i:023x}.jpg", i % 16)).collect()));
        let davky = Arc::new(Mutex::new(Vec::new()));
        let (ma2, d2) = (Arc::clone(&ma), Arc::clone(&davky));
        let doma = Doma::s_otazkou(Box::new(move |b, _| {
            let mut ma = ma2.lock().unwrap();
            Ok(match Ziadost::z_bajtov(b).unwrap() {
                Ziadost::Chyba(m) => Odpoved::Chcem(m.into_iter().filter(|m| !ma.contains(m)).collect()),
                Ziadost::Uloz(s) => {
                    d2.lock().unwrap().push(s.len());
                    ma.extend(s.iter().map(|s| s.0.clone()));
                    Odpoved::Prijate(s.len())
                }
                Ziadost::Daj(_) => Odpoved::Nic,
            }
            .do_bajtov())
        }));
        let (mut o, mut k) = (Odovzdanie::default(), Priecinok(d.clone()));
        let t = Instant::now();
        let riadok = (0..10).find_map(|_| o.krok(&doma, &mut k, t));
        assert_eq!(riadok.as_deref(), Some("PLAGATY_DOMA odovzdane_serveru=90"));
        assert_eq!(ma.lock().unwrap().len(), 100);
        assert!(davky.lock().unwrap().iter().all(|n| *n <= DAVKA_SUBOROV));
        // ďalšie zisťovanie až o 6 h
        let n = davky.lock().unwrap().len();
        assert!(o.krok(&doma, &mut k, t + Duration::from_secs(3600)).is_none() && o.poslat.is_empty());
        assert_eq!(davky.lock().unwrap().len(), n);
        let _ = std::fs::remove_dir_all(&d);
    }
}

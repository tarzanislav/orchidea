//! **Nové súbory hneď:** kým je karta LÝRA otvorená, Windows sám povie, že sa v priečinku s hudbou niečo zmenilo. Vlákno
//! dovtedy spí a disk nebudí. Mimo Windows ostáva občasná kontrola pri otvorenej karte.
//!
//! - Systém hovorí len to, že sa niečo zmenilo. Čo presne, zistí bežná kontrola priečinkov ([`super::vlakno`]).
//! - Kopírovanie albumu je veľa zmien za sebou. Čaká sa, kým chvíľu nič nepríde ([`POKOJ`]), pri dlhom kopírovaní sa
//!   priebežne ukazuje, čo už pribudlo ([`NAJDLHSIE`]). Medzi dvoma kontrolami je vždy odstup ([`ODSTUP`]), ktorý sa
//!   pri neustálych zmenách predlžuje: program, čo si do priečinka s hudbou stále zapisuje, nesmie zamestnať tento.
//! - Sledovanie drží priečinok otvorený, takže vymeniteľný disk by sa dovtedy nedal bezpečne odpojiť. Preto sa sledujú
//!   len pevné disky, a aj tie len [`DRZAT`] od posledného pohľadu na kartu.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

const POKOJ: Duration = Duration::from_secs(2);
const NAJDLHSIE: Duration = Duration::from_secs(15);
const ODSTUP: [Duration; 2] = [Duration::from_secs(5), Duration::from_secs(60)];
/// Kto na kartu dlhšie nepozrel, tomu sa priečinky skontrolujú, až keď sa vráti.
const DRZAT: Duration = Duration::from_secs(30 * 60);

/// Čo zobudilo čakajúce vlákno.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
enum Stalo {
    Zmena,
    /// program má pre vlákno novú prácu
    Zobudene,
    Cas,
}

/// Systém, ktorý vie čakať na zmenu v priečinkoch.
trait Strazca: Send {
    /// Odteraz sleduje tieto priečinky aj s podpriečinkami; prázdny zoznam všetko pustí.
    fn sleduj(&mut self, korene: &[PathBuf]);
    /// Spí, kým sa niečo nestane; `None` = bez obmedzenia.
    fn cakaj(&mut self, najviac: Option<Duration>) -> Stalo;
}

type Zobud = Arc<dyn Fn() + Send + Sync>;

/// Kedy sa po zmenách oplatí pozrieť do priečinkov.
#[derive(Debug, Default, Clone, Copy)]
struct Ustalenie {
    prva: Option<Instant>,
    posledna: Option<Instant>,
    kontrola: Option<Instant>,
    /// najmenší odstup ďalšej kontroly od poslednej
    odstup: Duration,
}

impl Ustalenie {
    fn zmena(&mut self, t: Instant) {
        self.prva.get_or_insert(t);
        self.posledna = Some(t);
    }

    /// Čas kontroly; `None` = od poslednej sa nič nezmenilo.
    fn kedy(&self) -> Option<Instant> {
        let k = (self.posledna? + POKOJ).min(self.prva? + NAJDLHSIE);
        Some(self.kontrola.map_or(k, |p| k.max(p + self.odstup)))
    }

    fn hotovo(&mut self, t: Instant) {
        // zmena prišla hneď po minulej kontrole = v priečinku sa stále niečo mení
        let stale = self.kontrola.zip(self.prva).is_some_and(|(k, p)| p - k < ODSTUP[0]);
        let odstup = if stale { (self.odstup * 2).min(ODSTUP[1]) } else { ODSTUP[0] };
        *self = Ustalenie { kontrola: Some(t), odstup, ..Ustalenie::default() };
    }
}

#[derive(Debug, Default)]
struct Zelanie {
    korene: Vec<PathBuf>,
    /// dokedy sledovať; `None` = vôbec
    dokedy: Option<Instant>,
    koniec: bool,
}

/// Sleduje priečinky s hudbou; keď zanikne, vlákno skončí.
pub struct Sledovac {
    zelanie: Arc<Mutex<Zelanie>>,
    zobud: Zobud,
}

impl std::fmt::Debug for Sledovac {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Sledovac")
    }
}

impl Sledovac {
    /// `hlas` sa zavolá, keď treba priečinky skontrolovať. `None` = systém sledovať nevie.
    pub fn novy(hlas: impl Fn() + Send + 'static) -> Option<Sledovac> {
        let (strazca, zobud) = system::strazca()?;
        Some(Sledovac::so_strazcom(strazca, zobud, hlas))
    }

    fn so_strazcom(s: Box<dyn Strazca>, zobud: Zobud, hlas: impl Fn() + Send + 'static) -> Sledovac {
        let zelanie = Arc::<Mutex<Zelanie>>::default();
        let z = zelanie.clone();
        let _ = std::thread::Builder::new().name("sledovanie".into()).spawn(move || bez(s, &z, &hlas));
        Sledovac { zelanie, zobud }
    }

    /// Karta je práve otvorená. Volá sa pri každom pohľade, vlákno zobudí, len keď sa niečo mení.
    pub fn drz(&self, korene: &[PathBuf]) {
        self.zmen(|z| {
            let nove = z.dokedy.is_none() || z.korene != korene;
            z.dokedy = Some(Instant::now() + DRZAT);
            if nove {
                z.korene = korene.to_vec();
            }
            nove
        });
    }

    fn zmen(&self, f: impl FnOnce(&mut Zelanie) -> bool) {
        let mut z = self.zelanie.lock().unwrap_or_else(PoisonError::into_inner);
        let budit = f(&mut z);
        drop(z);
        if budit {
            (self.zobud)();
        }
    }
}

impl Drop for Sledovac {
    fn drop(&mut self) {
        self.zmen(|z| {
            z.koniec = true;
            true
        });
    }
}

fn bez(mut s: Box<dyn Strazca>, zelanie: &Mutex<Zelanie>, hlas: &dyn Fn()) {
    let mut u = Ustalenie::default();
    let mut sleduje: Vec<PathBuf> = Vec::new();
    loop {
        let teraz = Instant::now();
        let dokedy = {
            let mut z = zelanie.lock().unwrap_or_else(PoisonError::into_inner);
            if z.koniec {
                return;
            }
            z.dokedy = z.dokedy.filter(|d| *d > teraz);
            let chce = if z.dokedy.is_some() { z.korene.clone() } else { Vec::new() };
            if chce != sleduje {
                s.sleduj(&chce);
                sleduje = chce;
            }
            z.dokedy
        };
        if u.kedy().is_some_and(|k| k <= teraz) {
            u.hotovo(teraz);
            hlas();
        }
        // keď sa už nesleduje, posledné zmeny sa ešte skontrolujú a potom sa spí bez obmedzenia
        let najviac = u.kedy().into_iter().chain(dokedy).min();
        if s.cakaj(najviac.map(|k| k.saturating_duration_since(teraz))) == Stalo::Zmena {
            u.zmena(Instant::now());
        }
    }
}

#[cfg(not(windows))]
mod system {
    use super::{Strazca, Zobud};

    pub(super) fn strazca() -> Option<(Box<dyn Strazca>, Zobud)> {
        None
    }
}

#[cfg(windows)]
mod system {
    //! `FindFirstChangeNotificationW` a čakanie na viac predmetov naraz (fileapi.h, synchapi.h).
    use super::{Duration, PathBuf, Stalo, Strazca, Zobud};
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::sync::Arc;

    type Predmet = *mut c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn FindFirstChangeNotificationW(cesta: *const u16, podpriecinky: i32, co: u32) -> Predmet;
        fn FindNextChangeNotification(p: Predmet) -> i32;
        fn FindCloseChangeNotification(p: Predmet) -> i32;
        fn CreateEventW(prava: *const c_void, rucne: i32, zapnuta: i32, meno: *const u16) -> Predmet;
        fn SetEvent(p: Predmet) -> i32;
        fn CloseHandle(p: Predmet) -> i32;
        fn WaitForMultipleObjects(pocet: u32, p: *const Predmet, vsetky: i32, ms: u32) -> u32;
        fn GetDriveTypeW(koren: *const u16) -> u32;
        fn GetVolumePathNameW(cesta: *const u16, von: *mut u16, znakov: u32) -> i32;
    }

    /// Mená súborov a priečinkov, veľkosť, čas zápisu (winnt.h).
    const CO: u32 = 0x1 | 0x2 | 0x8 | 0x10;
    const NEPLATNY: isize = -1;
    const BEZ_OBMEDZENIA: u32 = u32::MAX;
    const CAS: u32 = 0x102;
    const PEVNY_DISK: u32 = 3;
    /// Systém čaká najviac na 64 predmetov, jeden je naše zobudenie.
    const NAJVIAC: usize = 63;

    fn text(c: &Path) -> Vec<u16> {
        c.as_os_str().encode_wide().chain([0]).collect()
    }

    fn na_pevnom_disku(c: &[u16]) -> bool {
        let mut koren = [0u16; 261];
        // SAFETY: vstup končí nulou, výstup má ohlásenú dĺžku a systém ho nulou ukončí
        unsafe {
            GetVolumePathNameW(c.as_ptr(), koren.as_mut_ptr(), koren.len() as u32) != 0
                && GetDriveTypeW(koren.as_ptr()) == PEVNY_DISK
        }
    }

    /// Udalosť, ktorou program vlákno zobudí.
    struct Udalost(Predmet);

    // SAFETY: predmety jadra sa smú používať z ktoréhokoľvek vlákna; zavrie sa raz, v Drop posledného držiteľa
    unsafe impl Send for Udalost {}
    // SAFETY: to isté, SetEvent aj čakanie sú bezpečné súbežne
    unsafe impl Sync for Udalost {}

    impl Drop for Udalost {
        fn drop(&mut self) {
            // SAFETY: platný predmet, zatvára sa raz
            unsafe { CloseHandle(self.0) };
        }
    }

    struct Windows {
        /// drží udalosť nažive, kým sa na ňu čaká
        _udalost: Arc<Udalost>,
        /// čo môže vlákno zobudiť: prvá je vždy udalosť, ďalej sledované priečinky
        predmety: Vec<Predmet>,
    }

    // SAFETY: predmety patria len tomuto typu a používa ich jedno vlákno
    unsafe impl Send for Windows {}

    impl Windows {
        fn pusti(&mut self) {
            for p in self.predmety.drain(1..) {
                // SAFETY: platný predmet zo zoznamu, zo zoznamu tým mizne
                unsafe { FindCloseChangeNotification(p) };
            }
        }
    }

    impl Drop for Windows {
        fn drop(&mut self) {
            self.pusti();
        }
    }

    impl Strazca for Windows {
        fn sleduj(&mut self, korene: &[PathBuf]) {
            self.pusti();
            for c in korene.iter().map(|c| text(c)).filter(|c| na_pevnom_disku(c)).take(NAJVIAC) {
                // SAFETY: cesta končí nulou a žije počas volania
                let p = unsafe { FindFirstChangeNotificationW(c.as_ptr(), 1, CO) };
                // priečinok, ktorý sa sledovať nedá, ostáva na občasnú kontrolu
                if p as isize != NEPLATNY && !p.is_null() {
                    self.predmety.push(p);
                }
            }
        }

        fn cakaj(&mut self, najviac: Option<Duration>) -> Stalo {
            // o milisekundu dlhšie, aby po zobudení čas naozaj uplynul
            let ms = |d: Duration| u32::try_from(d.as_millis() + 1).unwrap_or(BEZ_OBMEDZENIA - 1);
            let ms = najviac.map_or(BEZ_OBMEDZENIA, ms);
            // SAFETY: pole má ohlásenú dĺžku (1 až 64) a predmety sú platné
            let v =
                unsafe { WaitForMultipleObjects(self.predmety.len() as u32, self.predmety.as_ptr(), 0, ms) };
            match v as usize {
                0 => Stalo::Zobudene,
                i if i < self.predmety.len() => {
                    // SAFETY: platný predmet zo zoznamu
                    if unsafe { FindNextChangeNotification(self.predmety[i]) } == 0 {
                        // priečinok zmizol; ďalšie čakanie naň by sa hneď vracalo
                        let p = self.predmety.remove(i);
                        // SAFETY: zo zoznamu je preč, zatvára sa raz
                        unsafe { FindCloseChangeNotification(p) };
                    }
                    Stalo::Zmena
                }
                _ if v == CAS => Stalo::Cas,
                _ => {
                    // čakanie zlyhalo: bez priečinkov, aby sa vlákno neotáčalo naprázdno
                    self.pusti();
                    std::thread::sleep(Duration::from_secs(1));
                    Stalo::Cas
                }
            }
        }
    }

    pub(super) fn strazca() -> Option<(Box<dyn Strazca>, Zobud)> {
        // SAFETY: bez práv a mena, sama sa po zobudení vypne
        let p = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
        if p.is_null() {
            return None;
        }
        let udalost = Arc::new(Udalost(p));
        let u = udalost.clone();
        let zobud: Zobud = Arc::new(move || {
            // SAFETY: udalosť žije, kým ju drží táto funkcia
            unsafe { SetEvent(u.0) };
        });
        Some((Box::new(Windows { predmety: vec![udalost.0], _udalost: udalost }), zobud))
    }

    #[cfg(test)]
    mod skusky {
        use super::*;
        use std::time::Instant;

        #[test]
        fn subor_v_podpriecinku_zobudi() {
            let d = std::env::temp_dir().join(format!("orchidea-sledovanie-{}", std::process::id()));
            std::fs::create_dir_all(d.join("Album")).unwrap();
            let (mut s, zobud) = strazca().unwrap();
            s.sleduj(&[d.clone(), d.join("nie je")]);
            let od = Instant::now();
            assert_eq!(s.cakaj(Some(Duration::from_millis(150))), Stalo::Cas, "v pokoji nič");
            assert!(od.elapsed() >= Duration::from_millis(150));
            std::fs::write(d.join("Album/1.flac"), b"fLaC").unwrap();
            assert_eq!(s.cakaj(Some(Duration::from_secs(5))), Stalo::Zmena);
            zobud();
            while s.cakaj(Some(Duration::from_secs(5))) != Stalo::Zobudene {}
            s.sleduj(&[]);
            std::fs::write(d.join("Album/2.flac"), b"fLaC").unwrap();
            assert_eq!(s.cakaj(Some(Duration::from_millis(100))), Stalo::Cas);
            std::fs::remove_dir_all(&d).unwrap();
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};

    #[test]
    fn kedy_skontrolovat() {
        let t = Instant::now();
        let s = |x: f64| t + Duration::from_secs_f64(x);
        let mut u = Ustalenie::default();
        assert_eq!(u.kedy(), None);
        u.zmena(s(0.0));
        assert_eq!(u.kedy(), Some(s(2.0)));
        u.zmena(s(1.5));
        assert_eq!(u.kedy(), Some(s(3.5)), "ešte sa kopíruje");
        (2..30).for_each(|i| u.zmena(s(f64::from(i))));
        assert_eq!(u.kedy(), Some(s(15.0)), "dlhé kopírovanie sa ukazuje priebežne");
        u.hotovo(s(15.0));
        assert_eq!(u.kedy(), None);
        u.zmena(s(15.1));
        assert_eq!(u.kedy(), Some(s(20.0)), "dve kontroly nejdú tesne po sebe");
        u.hotovo(s(20.0));
        u.zmena(s(100.0));
        assert_eq!(u.kedy(), Some(s(102.0)));
        // neustále zmeny: kontroluje sa čoraz zriedkavejšie, najviac raz za minútu; po pokoji zase hneď
        let (mut teraz, mut kontrol) = (102.0, 0);
        u.hotovo(s(teraz));
        while teraz < 702.0 {
            teraz += 0.5;
            u.zmena(s(teraz));
            if u.kedy().unwrap() <= s(teraz) {
                u.hotovo(s(teraz));
                kontrol += 1;
            }
        }
        assert!((10..=15).contains(&kontrol), "za desať minút {kontrol}");
        u.hotovo(s(1_000.0));
        u.zmena(s(1_200.0));
        assert_eq!(u.kedy(), Some(s(1_202.0)));
        u.hotovo(s(1_202.0));
        u.zmena(s(1_203.0));
        assert_eq!(u.kedy(), Some(s(1_207.0)));
    }

    /// Strážca, ktorému zmeny hovorí skúška.
    struct Umely {
        prijmi: Receiver<Stalo>,
        sleduje: Sender<Vec<PathBuf>>,
        cakani: Arc<AtomicU32>,
    }

    impl Strazca for Umely {
        fn sleduj(&mut self, korene: &[PathBuf]) {
            let _ = self.sleduje.send(korene.to_vec());
        }
        fn cakaj(&mut self, najviac: Option<Duration>) -> Stalo {
            self.cakani.fetch_add(1, Ordering::SeqCst);
            match najviac {
                Some(d) => match self.prijmi.recv_timeout(d) {
                    Ok(s) => s,
                    Err(RecvTimeoutError::Timeout) => Stalo::Cas,
                    Err(RecvTimeoutError::Disconnected) => Stalo::Zobudene,
                },
                None => self.prijmi.recv().unwrap_or(Stalo::Zobudene),
            }
        }
    }

    #[test]
    fn zmena_ohlasi_kontrolu_a_v_pokoji_sa_spi() {
        let (posli, prijmi) = channel();
        let (sleduje, sledovane) = channel();
        let (cakani, hlaseni) = (Arc::<AtomicU32>::default(), Arc::<AtomicU32>::default());
        let (z, h) = (posli.clone(), hlaseni.clone());
        let s = Sledovac::so_strazcom(
            Box::new(Umely { prijmi, sleduje, cakani: cakani.clone() }),
            Arc::new(move || {
                let _ = z.send(Stalo::Zobudene);
            }),
            move || {
                h.fetch_add(1, Ordering::SeqCst);
            },
        );
        let v = vec![PathBuf::from("Hudba")];
        s.drz(&v);
        assert_eq!(sledovane.recv_timeout(Duration::from_secs(5)).unwrap(), v);
        (0..50).for_each(|_| s.drz(&v));
        std::thread::sleep(Duration::from_millis(300));
        let predtym = cakani.load(Ordering::SeqCst);
        assert!(predtym <= 3, "ďalšie pohľady vlákno nebudia: {predtym}");
        (0..5).for_each(|_| posli.send(Stalo::Zmena).unwrap());
        std::thread::sleep(Duration::from_millis(1_500));
        assert_eq!(hlaseni.load(Ordering::SeqCst), 0, "ešte môže niečo pribudnúť");
        std::thread::sleep(Duration::from_millis(1_000));
        assert_eq!(hlaseni.load(Ordering::SeqCst), 1);
        std::thread::sleep(Duration::from_millis(500));
        assert!(cakani.load(Ordering::SeqCst) <= predtym + 7, "potom sa zase spí");
        // iný priečinok
        s.drz(&[]);
        assert!(sledovane.recv_timeout(Duration::from_secs(5)).unwrap().is_empty());
        drop(s);
        let od = Instant::now();
        while sledovane.recv_timeout(Duration::from_millis(50)) != Err(RecvTimeoutError::Disconnected) {
            assert!(od.elapsed() < Duration::from_secs(5), "vlákno skončí");
        }
    }
}

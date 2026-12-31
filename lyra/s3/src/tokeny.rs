//! Uloženie tokenov zariadenia – **atomicky**, lebo obnovovací token sa mení pri každom použití a opätovné
//! použitie starého odhlási celé zariadenie. Klient preto novú dvojicu najprv uloží a až potom ju použije;
//! uloženie musí po návrate prežiť aj výpadok napájania (krabička sa vypína vytiahnutím zo zásuvky).
//!
//! Tokeny patria **len do dátového oddielu krabičky** (súbor s právami 0600) – nikdy do zberača meraní ani do
//! záznamov.
//!
//! **H153 (nález H151):** tie isté tokeny môže mať v rukách viac klientov ([`crate::Klient`]) – dve vlákna v jednom
//! procese aj viac procesov (Domov, prehrávač, KLÍČ). Obnova preto ide pod **výhradným zámkom úložiska**
//! ([`UlozenieTokenov::zamkni`]): klient pod ním úložisko znova prečíta – dvojicu, ktorú medzitým obnovil iný klient,
//! prevezme bez požiadavky na server – inak obnoví a novú dvojicu uloží, až potom zámok pustí.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::typy::{Tokeny, rozober_json, tokeny_json, tokeny_z_json};

/// Kam sa ukladajú tokeny.
pub trait UlozenieTokenov {
    /// Uložené tokeny; `None` = zariadenie ešte nie je spárované.
    fn nacitaj(&mut self) -> io::Result<Option<Tokeny>>;
    /// Uloží tokeny **atomicky a trvalo**: po návrate `Ok` prežijú pád programu aj výpadok napájania a nikdy
    /// neostane polovica zápisu (buď stará, alebo nová dvojica). Chyba = klient nové tokeny nepoužije.
    fn uloz(&mut self, t: &Tokeny) -> io::Result<()>;
    /// Zabudne tokeny (odhlásenie, odmietnutý obnovovací token); neexistujúce nie je chyba.
    fn zmaz(&mut self) -> io::Result<()>;
    /// **H153:** výhradný zámok úložiska na čas obnovy tokenov – medzi klientmi v jednom procese aj medzi procesmi;
    /// drží sa, kým žije vrátený [`ZamokTokenov`]. Predvolene bez zámku (úložisko jediného klienta).
    fn zamkni(&mut self) -> io::Result<ZamokTokenov> {
        Ok(ZamokTokenov::ziadny())
    }
}

/// **H153:** najdlhšie čakanie na zámok tokenov; potom chyba [`io::ErrorKind::TimedOut`] a obnova sa nepošle (radšej
/// ako ten istý obnovovací token dvakrát) – tokeny ostanú, ďalší pokus neskôr. **H156 (nález H155 d1):** 20 s (bolo
/// 60 s). Iný klient drží zámok počas jednej obnovy: bežne zlomok sekundy (karta 3× a jedna požiadavka), v najhoršom
/// prípade aj dlhšie ako minútu – prenos s opakovaním (3 pokusy, kým nič neodišlo), každý pokus spojenie 10 s na
/// každú adresu (A aj AAAA), TLS a odpoveď do 30 s. Čakať na taký prípad nemá zmysel: volajúci (vlákno S3) by bolo
/// celý čas nemé; po lehote ide požiadavka so starým tokenom (a pri 401 už bez ďalšieho čakania –
/// [`crate::Klient`]).
pub const CAKANIE_NA_ZAMOK: Duration = Duration::from_secs(20);

/// **H153:** výhradný zámok úložiska tokenov ([`UlozenieTokenov::zamkni`]); uvoľní sa zánikom – zámok súboru aj
/// pri páde programu (jadro ho pustí so zatvorením deskriptora).
#[must_use = "zámok platí, kým žije"]
pub struct ZamokTokenov(Option<Box<dyn std::any::Any + Send>>);

impl std::fmt::Debug for ZamokTokenov {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ZamokTokenov({})", if self.0.is_some() { "zamknuté" } else { "bez zámku" })
    }
}

impl ZamokTokenov {
    /// Bez zámku (úložisko jediného klienta, systém bez zámkov súborov).
    pub fn ziadny() -> ZamokTokenov {
        ZamokTokenov(None)
    }

    /// Zámok naozaj drží (nie [`ZamokTokenov::ziadny`]).
    pub fn drzi(&self) -> bool {
        self.0.is_some()
    }
}

/// **H153:** výhradný zámok súboru `cesta` (vytvorí sa s právami 0600 a nikdy sa nemaže – zmazanie zámku by
/// pustilo druhého na nový súbor): `flock(LOCK_EX)` cez [`std::fs::File::try_lock`] – zámok patrí otvorenému
/// súboru, takže vylučuje procesy aj dve otvorenia v jednom procese. Čaká s odstupom 20 → 200 ms (nič netočí
/// naprázdno) najviac `najdlhsie`, potom [`io::ErrorKind::TimedOut`]. Systém bez zámkov súborov (`Unsupported`)
/// → bez zámku.
pub fn zamkni_subor(cesta: &Path, najdlhsie: Duration) -> io::Result<ZamokTokenov> {
    let mut o = std::fs::OpenOptions::new();
    o.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let f = o.open(cesta)?;
    let od = Instant::now();
    let mut odstup = Duration::from_millis(20);
    loop {
        match f.try_lock() {
            Ok(()) => return Ok(ZamokTokenov(Some(Box::new(f)))),
            Err(std::fs::TryLockError::WouldBlock) => {}
            Err(std::fs::TryLockError::Error(e)) if e.kind() == io::ErrorKind::Unsupported => {
                return Ok(ZamokTokenov::ziadny());
            }
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
        }
        let zostava = najdlhsie.saturating_sub(od.elapsed());
        if zostava.is_zero() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "zámok tokenov drží iný klient"));
        }
        std::thread::sleep(odstup.min(zostava));
        odstup = (odstup * 2).min(Duration::from_millis(200));
    }
}

/// **H156 (CI Android):** zámky súborov na tejto platforme naozaj fungujú – skúsi [`zamkni_subor`] na dočasnom súbore
/// v `priecinok` (potom ho zmaže). Na systéme bez zámkov (`File::try_lock` → `Unsupported`, napr. Android) je
/// zámok [`ZamokTokenov::ziadny`] → `false`; skúšky, ktoré od zámku súboru závisia, sa tam preskočia.
pub fn zamky_suborov_funguju(priecinok: &Path) -> bool {
    let p = priecinok.join(format!(".skuska-zamku-{}-{}", id_procesu(), dalsie_cislo()));
    let funguje = zamkni_subor(&p, Duration::ZERO).is_ok_and(|z| z.drzi());
    let _ = std::fs::remove_file(&p);
    funguje
}

/// **H163 (nález H159 d3):** číslo procesu do mena dočasného súboru. WebAssembly procesy nemá (`std::process::id`
/// tam vyvolá paniku) – 0; jedinečnosť v rámci behu dá poradové číslo ([`dalsie_cislo`]).
fn id_procesu() -> u32 {
    #[cfg(not(target_family = "wasm"))]
    {
        std::process::id()
    }
    #[cfg(target_family = "wasm")]
    {
        0
    }
}

/// **H163 (nález H159 d2):** zvyšok dočasného súboru iného zápisu staršieho ako toto sa zmaže vždy (zápis s `fsync`
/// a premenovaním trvá milisekundy – taký súbor už nikto nepíše).
pub const ZVYSOK_PO: Duration = Duration::from_secs(60);

/// H156: poradové číslo dočasného súboru v procese (jedinečné meno pri súbežnom zápise).
fn dalsie_cislo() -> u64 {
    static CISLO: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    CISLO.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Tokeny v súbore: zápis do nového súboru vedľa (práva 0600), `fsync`, premenovanie na pôvodné meno
/// (atomická výmena v tom istom priečinku – POSIX `rename`) a `fsync` priečinka, aby zmena mena prežila výpadok.
/// **H156 (CI Android):** dočasný súbor má jedinečné meno (`.novy-<pid>-<číslo>`) – dvaja pisatelia naraz (systém
/// bez zámkov súborov) si ho navzájom nepremenujú ani nezmažú (predtým druhé premenovanie `NotFound`); vyhrá
/// posledné premenovanie, súbor je vždy celý.
///
/// **H163 (nález H159 d2):** pri prvom čítaní alebo zápise sa zmažú zvyšky `.novy-<pid>-<číslo>` po páde procesu
/// uprostred zápisu ([`SuborTokenov::uprac_zvysky`]).
#[derive(Debug, Clone)]
pub struct SuborTokenov {
    cesta: PathBuf,
    /// H163: zvyšky po páde už upratané (raz za život úložiska)
    upratane: bool,
}

impl SuborTokenov {
    pub fn novy(cesta: impl Into<PathBuf>) -> SuborTokenov {
        SuborTokenov { cesta: cesta.into(), upratane: false }
    }

    pub fn cesta(&self) -> &Path {
        &self.cesta
    }

    /// Dočasný súbor verzií spred H156 (pevné meno) – zvyšok po páde sa pri zápise zmaže.
    fn docasny(&self) -> PathBuf {
        let mut meno = self.cesta.file_name().map(|m| m.to_os_string()).unwrap_or_default();
        meno.push(".novy");
        self.cesta.with_file_name(meno)
    }

    /// H156: jedinečný dočasný súbor tohto zápisu (proces a poradové číslo).
    fn docasny_jedinecny(&self) -> PathBuf {
        let mut meno = self.docasny().into_os_string();
        meno.push(format!("-{}-{}", id_procesu(), dalsie_cislo()));
        PathBuf::from(meno)
    }

    /// **H163 (nález H159 d2):** zmaže zvyšky dočasných súborov tohto úložiska po páde procesu medzi `create_new`
    /// a `rename` (súbor s tokenmi by inak ostal natrvalo). Opatrne – len v tom istom priečinku a len mená presne
    /// `<meno>.novy-<pid>-<číslo>`; zvyšok sa zmaže, keď je starší ako [`ZVYSOK_PO`], alebo (Linux) proces `<pid>`
    /// už nežije (`/proc/<pid>`) a nie je to tento proces – rozpísaný súbor živého procesu ani súbežného zápisu
    /// v tomto procese sa nikdy nezmaže. WebAssembly: nič (bez procesov a hodín). Chyby sa ignorujú.
    pub fn uprac_zvysky(&mut self) {
        self.upratane = true;
        #[cfg(not(target_family = "wasm"))]
        {
            let Some(meno) = self.cesta.file_name().and_then(|m| m.to_str()) else { return };
            let predpona = format!("{meno}.novy-");
            let priecinok =
                self.cesta.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
            let Ok(rd) = std::fs::read_dir(priecinok) else { return };
            let proc_je = cfg!(target_os = "linux") && Path::new("/proc/self").exists();
            for e in rd.flatten() {
                let m = e.file_name();
                let Some(pid) = m.to_str().and_then(|m| pid_zvysku(m, &predpona)) else { continue };
                let Ok(md) = e.metadata() else { continue };
                if !md.is_file() {
                    continue;
                }
                let stary = md.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|v| v >= ZVYSOK_PO);
                let mrtvy = proc_je && pid != id_procesu() && !Path::new(&format!("/proc/{pid}")).exists();
                if stary || mrtvy {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }

    /// H153: vedľajší súbor zámku obnovy (`tokeny.json.zamok`) – samotný súbor tokenov sa pri zápise nahrádza
    /// premenovaním, zámok na ňom by držal starý súbor.
    pub fn subor_zamku(&self) -> PathBuf {
        let mut meno = self.cesta.file_name().map(|m| m.to_os_string()).unwrap_or_default();
        meno.push(".zamok");
        self.cesta.with_file_name(meno)
    }
}

/// H163: číslo procesu zo mena zvyšku `<predpona><pid>-<číslo>` (obe časti len číslice); iné meno → `None`.
#[cfg_attr(target_family = "wasm", allow(dead_code))]
fn pid_zvysku(meno: &str, predpona: &str) -> Option<u32> {
    let (pid, cislo) = meno.strip_prefix(predpona)?.split_once('-')?;
    let cisla = |t: &str| !t.is_empty() && t.len() <= 20 && t.bytes().all(|b| b.is_ascii_digit());
    (cisla(pid) && cisla(cislo)).then(|| pid.parse().ok()).flatten()
}

/// `fsync` priečinka po premenovaní (POSIX); inde to systém nepotrebuje alebo nevie – vynechá sa.
fn zapis_priecinok(p: Option<&Path>) {
    #[cfg(unix)]
    if let Some(p) = p.filter(|p| !p.as_os_str().is_empty())
        && let Ok(d) = std::fs::File::open(p)
    {
        let _ = d.sync_all();
    }
    #[cfg(not(unix))]
    let _ = p;
}

impl UlozenieTokenov for SuborTokenov {
    fn nacitaj(&mut self) -> io::Result<Option<Tokeny>> {
        if !self.upratane {
            self.uprac_zvysky();
        }
        let b = match std::fs::read(&self.cesta) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let j = rozober_json(&b).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
        tokeny_z_json(&j)
            .map(Some)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "súbor tokenov bez tokenov"))
    }

    fn uloz(&mut self, t: &Tokeny) -> io::Result<()> {
        if let Some(p) = self.cesta.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(p)?;
        }
        if !self.upratane {
            self.uprac_zvysky();
        }
        // zvyšok po páde verzie spred H156 (pevné meno) preč; nový súbor vzniká vždy nový (`create_new`, 0600)
        let _ = std::fs::remove_file(self.docasny());
        let docasny = self.docasny_jedinecny();
        let _ = std::fs::remove_file(&docasny);
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
        let mut f = o.open(&docasny)?;
        let mut text = tokeny_json(t).zapis();
        text.push('\n');
        let zapis = f.write_all(text.as_bytes()).and_then(|_| f.sync_all());
        drop(f);
        if let Err(e) = zapis.and_then(|_| std::fs::rename(&docasny, &self.cesta)) {
            let _ = std::fs::remove_file(&docasny);
            return Err(e);
        }
        zapis_priecinok(self.cesta.parent());
        Ok(())
    }

    fn zmaz(&mut self) -> io::Result<()> {
        match std::fs::remove_file(&self.cesta) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => {
                zapis_priecinok(self.cesta.parent());
                Ok(())
            }
        }
    }

    /// H153: `flock` na vedľajšom súbore [`SuborTokenov::subor_zamku`].
    fn zamkni(&mut self) -> io::Result<ZamokTokenov> {
        if let Some(p) = self.cesta.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(p)?;
        }
        zamkni_subor(&self.subor_zamku(), CAKANIE_NA_ZAMOK)
    }
}

/// Tokeny len v pamäti (skúšky, počítač bez trvalého úložiska). Kópie zdieľajú ten istý obsah – skúška si
/// nechá kópiu a vidí, čo klient uložil; `zapisov` počíta uloženia.
/// H153: kópie zdieľajú aj zámok obnovy ([`UlozenieTokenov::zamkni`]) – dvaja klienti nad jednou pamäťou sa vylúčia.
#[derive(Debug, Clone, Default)]
pub struct PametTokenov {
    obsah: Arc<Mutex<(Option<Tokeny>, usize)>>,
    zamok: Arc<(Mutex<bool>, Condvar)>,
}

/// H153: zámok [`PametTokenov`] – pri zániku sa pustí a zobudí čakajúceho.
struct ZamokPamate(Arc<(Mutex<bool>, Condvar)>);

impl Drop for ZamokPamate {
    fn drop(&mut self) {
        let (m, c) = &*self.0;
        *m.lock().unwrap_or_else(|e| e.into_inner()) = false;
        c.notify_one();
    }
}

impl PametTokenov {
    /// Pamäť s tokenmi (napr. zariadenie už spárované).
    pub fn s_tokenmi(t: Tokeny) -> PametTokenov {
        PametTokenov { obsah: Arc::new(Mutex::new((Some(t), 0))), ..Default::default() }
    }

    /// Aktuálne uložené tokeny.
    pub fn tokeny(&self) -> Option<Tokeny> {
        self.obsah.lock().map(|o| o.0.clone()).unwrap_or(None)
    }

    /// Počet uložení od vzniku.
    pub fn zapisov(&self) -> usize {
        self.obsah.lock().map(|o| o.1).unwrap_or(0)
    }
}

impl UlozenieTokenov for PametTokenov {
    fn nacitaj(&mut self) -> io::Result<Option<Tokeny>> {
        Ok(self.tokeny())
    }

    fn uloz(&mut self, t: &Tokeny) -> io::Result<()> {
        let mut o = self.obsah.lock().map_err(|_| io::Error::other("pamäť tokenov je otrávená"))?;
        o.0 = Some(t.clone());
        o.1 += 1;
        Ok(())
    }

    fn zmaz(&mut self) -> io::Result<()> {
        let mut o = self.obsah.lock().map_err(|_| io::Error::other("pamäť tokenov je otrávená"))?;
        o.0 = None;
        Ok(())
    }

    fn zamkni(&mut self) -> io::Result<ZamokTokenov> {
        let (m, c) = &*self.zamok;
        let g = m.lock().unwrap_or_else(|e| e.into_inner());
        let (mut g, cas) = c
            .wait_timeout_while(g, CAKANIE_NA_ZAMOK, |zamknute| *zamknute)
            .unwrap_or_else(|e| e.into_inner());
        if cas.timed_out() && *g {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "zámok tokenov drží iný klient"));
        }
        *g = true;
        Ok(ZamokTokenov(Some(Box::new(ZamokPamate(Arc::clone(&self.zamok))))))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn t(n: u32) -> Tokeny {
        Tokeny {
            pristupovy: format!("A{n}"),
            obnovovaci: format!("R{n}"),
            plati_s: Some(900),
            zariadenie: Some("17".into()),
            druh: Some("Bearer".into()),
            obnova_odoslana: false,
            generacia: 0,
        }
    }

    #[test]
    fn pamat() {
        let p = PametTokenov::default();
        let mut u: Box<dyn UlozenieTokenov> = Box::new(p.clone());
        assert_eq!(u.nacitaj().unwrap(), None);
        u.uloz(&t(1)).unwrap();
        u.uloz(&t(2)).unwrap();
        assert_eq!((p.tokeny(), p.zapisov()), (Some(t(2)), 2));
        u.zmaz().unwrap();
        assert_eq!(p.tokeny(), None);
    }

    /// **H153:** zámok súboru vylúčí aj dve otvorenia v jednom procese (`flock` patrí otvorenému súboru), pustí sa
    /// zánikom (zatvorením deskriptora – aj pri páde) a čakanie skončí `TimedOut`, nie uviaznutím. Súbor zámku 0600.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WebAssembly – bez dočasného priečinka")]
    fn h153_zamok_suboru() {
        let dir = std::env::temp_dir().join(format!("lyra-s3-zamok-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // H156 (CI Android): systém bez zámkov súborov – zámok je `ziadny`, skúška vylúčenia nemá čo overiť
        if !zamky_suborov_funguju(&dir) {
            assert!(!SuborTokenov::novy(dir.join("tokeny.json")).zamkni().unwrap().drzi());
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let mut s = SuborTokenov::novy(dir.join("s3").join("tokeny.json"));
        let z = s.zamkni().unwrap();
        assert!(z.drzi());
        let mut s2 = s.clone();
        let od = Instant::now();
        let e = zamkni_subor(&s2.subor_zamku(), Duration::from_millis(150)).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::TimedOut, "drží ho prvé otvorenie");
        assert!(od.elapsed() >= Duration::from_millis(150) && od.elapsed() < Duration::from_secs(5));
        // druhý čaká a dostane zámok hneď po zániku prvého
        let cakajuci = std::thread::spawn(move || {
            let od = Instant::now();
            let z = s2.zamkni().unwrap();
            (z.drzi(), od.elapsed())
        });
        std::thread::sleep(Duration::from_millis(200));
        drop(z);
        let (drzi, cakal) = cakajuci.join().unwrap();
        assert!(drzi && cakal >= Duration::from_millis(150) && cakal < Duration::from_secs(5), "{cakal:?}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(s.subor_zamku()).unwrap().permissions().mode() & 0o777;
            assert_eq!(m, 0o600);
        }
        assert!(!s.cesta().exists(), "zámok nevytvorí súbor tokenov");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **H156 (CI Android – bez zámkov súborov):** dvaja pisatelia toho istého súboru naraz bez zámku – nikdy
    /// `NotFound` (predtým rovnaké meno dočasného súboru: jeden ho premenoval druhému pod rukami); súbor je vždy celá
    /// dvojica jedného z nich.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WebAssembly – bez vlákien a dočasného priečinka")]
    fn h156_subezny_zapis_bez_zamku() {
        let dir = std::env::temp_dir().join(format!("lyra-s3-subezne-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cesta = dir.join("tokeny.json");
        let vlakna: Vec<_> = (0..4u32)
            .map(|i| {
                let mut s = SuborTokenov::novy(&cesta);
                std::thread::spawn(move || {
                    for _ in 0..50 {
                        s.uloz(&t(i)).unwrap();
                    }
                })
            })
            .collect();
        for v in vlakna {
            v.join().unwrap();
        }
        let n = SuborTokenov::novy(&cesta).nacitaj().unwrap().unwrap();
        assert!((0..4).any(|i| n == t(i)));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "žiadne dočasné súbory");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **H163 (nález H159 d2):** zvyšky `.novy-<pid>-<n>` po páde iného procesu sa pri prvom zápise zmažú; rozpísaný
    /// súbor tohto procesu (súbežný zápis), iné mená ani iný priečinok nie.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WebAssembly – bez dočasného priečinka a procesov")]
    fn h163_zvysky_po_pade_sa_upracu() {
        let dir = std::env::temp_dir().join(format!("lyra-s3-zvysky-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("ine")).unwrap();
        let cesta = dir.join("tokeny.json");
        let stary = dir.join("tokeny.json.novy-999999999-0");
        // číslo, na ktoré počítadlo zápisov v skúškach nedôjde (so 77 si ho občas vzal samotný zápis a premenoval)
        let vlastny = dir.join(format!("tokeny.json.novy-{}-999999999", std::process::id()));
        let cudzie = ["tokeny.json.novy-abc-1", "tokeny.json.novy-999999999-1x", "ine.json.novy-999999999-0"];
        let vedla = dir.join("ine").join("tokeny.json.novy-999999999-0");
        for p in [&stary, &vlastny, &vedla] {
            std::fs::write(p, b"{\"refresh_token\":\"STARY\"}").unwrap();
        }
        for m in cudzie {
            std::fs::write(dir.join(m), b"x").unwrap();
        }
        let mut s = SuborTokenov::novy(&cesta);
        s.uloz(&t(1)).unwrap();
        // pid 999999999 na Linuxe nežije (najviac 2^22); inde len podľa veku – čerstvý zvyšok ostane
        if cfg!(target_os = "linux") {
            assert!(!stary.exists(), "zvyšok po páde iného procesu zmazaný");
        }
        assert!(vlastny.exists(), "súbor tohto procesu (súbežný zápis) ostáva");
        assert!(vedla.exists(), "iný priečinok sa nemení");
        for m in cudzie {
            assert!(dir.join(m).exists(), "{m}: iné meno ostáva");
        }
        assert_eq!(pid_zvysku("t.novy-12-3", "t.novy-"), Some(12));
        assert_eq!(pid_zvysku("t.novy-12-", "t.novy-"), None);
        assert_eq!(pid_zvysku("t.novy--3", "t.novy-"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// H153: zámok pamäte – kópie sa vylúčia, zánik ho pustí.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WebAssembly – bez vlákien")]
    fn h153_zamok_pamate() {
        let mut p = PametTokenov::default();
        let mut p2 = p.clone();
        let z = p.zamkni().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let v = std::thread::spawn(move || {
            let z2 = p2.zamkni().unwrap();
            tx.send(()).unwrap();
            drop(z2);
        });
        assert!(rx.recv_timeout(Duration::from_millis(150)).is_err(), "kópia čaká");
        drop(z);
        rx.recv_timeout(Duration::from_secs(5)).expect("po uvoľnení zámok dostane");
        v.join().unwrap();
        assert!(p.zamkni().unwrap().drzi());
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WebAssembly – bez dočasného priečinka")]
    fn subor_atomicky_a_sukromny() {
        let dir = std::env::temp_dir().join(format!("lyra-s3-tokeny-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = SuborTokenov::novy(dir.join("s3").join("tokeny.json"));
        assert_eq!(s.nacitaj().unwrap(), None, "nespárované");
        s.uloz(&t(1)).unwrap();
        // zvyšok po páde uprostred zápisu nesmie prekážať ani sa načítať
        std::fs::write(s.docasny(), b"{polovica").unwrap();
        let mut d = t(2);
        d.obnova_odoslana = true;
        s.uloz(&d).unwrap();
        assert_eq!(s.nacitaj().unwrap(), Some(d));
        assert!(!s.docasny().exists());
        // H156: po zápise žiadne dočasné súbory (ani jedinečné)
        let docasne: Vec<_> = std::fs::read_dir(dir.join("s3"))
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|m| m.contains(".novy"))
            .collect();
        assert!(docasne.is_empty(), "{docasne:?}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(s.cesta()).unwrap().permissions().mode() & 0o777;
            assert_eq!(m, 0o600, "tokeny číta len vlastník");
        }
        std::fs::write(s.cesta(), b"{}").unwrap();
        assert_eq!(s.nacitaj().unwrap_err().kind(), io::ErrorKind::InvalidData);
        s.zmaz().unwrap();
        s.zmaz().unwrap();
        assert_eq!(s.nacitaj().unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

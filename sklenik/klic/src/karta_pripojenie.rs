//! **H489 – oddiel karty pripojený na čas práce** ([`crate::s3::OddielKarty`]): vlastný bod pripojenia každého
//! procesu, upratanie po skončených procesoch a zaneprázdnená karta (`EBUSY`).
//!
//! **Nález (05 RPi 400, 30. 12. 2026 19:05):** po meraní pri nečinnosti sa Domov spustil znova a karta mu do konca
//! behu vracala `Resource busy (os error 16)`. Všetky procesy KLÍČA pripájali oddiel na ten istý bod
//! `/run/sklenik/s3`. Keď proces Domova skončil, kým jeho vlákno malo kartu otvorenú (šetrič pri konci zapisoval
//! ukazovateľ poradia obrázkov), jadro vlákno zabilo a oddiel ostal pripojený – pripojenie patrí mennému priestoru,
//! nie procesu. Ten istý súborový systém na to isté miesto druhýkrát jadro odmietne (`do_add_mount` → `EBUSY`),
//! takže nový Domov sa ku karte nedostal až do reštartu krabičky.
//!
//! - **Bod procesu** [`bod`] = `/run/sklenik/karta-<pid>`: zvyšok iného procesu novému neprekáža a dva procesy si
//!   navzájom neprekryjú pripojený oddiel (zámok `kontrola_karty::ZAPIS` platí len v jednom procese).
//! - **Zvyšky** po procesoch, ktoré už nežijú, odpojí prvé otvorenie karty v každom procese a proces 1 po konci
//!   Domova ([`uprac_po_mrtvych`], [`uprac_po_domove`]) – karta neostane pripojená (kontrola karty, čistý koniec).
//! - **Koniec procesu** ([`zamkni_pri_konci`]) počká, kým vlákno rozpracovanú prácu s kartou dokončí.
//! - **`EBUSY` nie je „nič uložené“:** oddiel môže mať chvíľu iný proces (kontrola karty ho otvára výlučne, iné
//!   pripojenie je len na čítanie). Vlákna na pozadí skúsia otvorenie znova ([`skus`], spolu najviac 2,5 s), dôležité
//!   čítania čakajú ďalej s riedkymi pokusmi ([`trpezlivo`]). **Hlavné vlákno (obrazovka, slučka procesu 1) nečaká
//!   nikdy** – prečíta neskôr, keď ho pomocné vlákno zavolá. Kým sa karta neprečítala, nikto do nej nepíše
//!   predvolené hodnoty.
//! - **Chladne:** bez chyby žiadny časovač ani vlákno navyše; po neúspešnom čakaní sa [`PRESTAVKA`] nečaká znova.

use std::cell::Cell;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use crate::s3::OddielKarty;
use crate::sys;

#[cfg(test)]
#[path = "karta_pripojenie/skusobne_jadro.rs"]
pub mod skusobne_jadro;

/// Voľby FAT: len root číta a píše (súbory 0600, priečinky 0700), zápis bez odkladu (`flush`).
const VOLBY_FAT_S3: &str = "flush,utf8,uid=0,gid=0,fmask=0177,dmask=0077";
/// Bod pripojenia procesu: `karta-<pid>`.
const PREDPONA_BODU: &str = "karta-";
/// Odstupy krátkeho čakania na zaneprázdnenú kartu (ms) – spolu 2,5 s.
const ODSTUPY_MS: [u64; 5] = if cfg!(test) { [1, 1, 2, 2, 4] } else { [50, 150, 300, 700, 1300] };
/// Odstupy ďalších pokusov po neúspešnom krátkom čakaní (posledný sa opakuje).
const ZNOVA_S: [u64; 5] = [5, 15, 30, 60, 300];
/// [`trpezlivo`]: najviac pokusov (≈ 1 h).
const NAJVIAC_POKUSOV: usize = 15;
/// Po neúspešnom krátkom čakaní sa v procese toľko nečaká znova (každé čítanie karty by inak stálo 2,5 s).
const PRESTAVKA: Duration = Duration::from_secs(20);
/// Najviac riadkov `KARTA_ZANEPRAZDNENA` za beh procesu.
const NAJVIAC_RIADKOV: u32 = 6;

/// `EBUSY` – oddiel má práve niekto iný (nie „karta nejde“ ani „nič uložené“).
pub fn je_zaneprazdnena(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::ResourceBusy
}

/// O koľko skúsiť kartu znova po `n` neúspešných pokusoch (0 = po prvom).
pub fn dalsi_pokus(n: usize) -> Duration {
    let s = ZNOVA_S[n.min(ZNOVA_S.len() - 1)];
    if cfg!(test) { Duration::from_millis(s) } else { Duration::from_secs(s) }
}

// ---------------------------------------------------------------------------------------------------------------
// bod pripojenia
// ---------------------------------------------------------------------------------------------------------------

fn zaklad() -> PathBuf {
    if cfg!(test) { std::env::temp_dir().join("orchidea-karta-skusky") } else { "/run/sklenik".into() }
}

fn bod_procesu(pid: u32) -> String {
    zaklad().join(format!("{PREDPONA_BODU}{pid}")).to_string_lossy().into_owned()
}

/// Kam tento proces oddiel karty na chvíľu pripojí.
pub fn bod() -> &'static str {
    static B: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    B.get_or_init(|| bod_procesu(std::process::id()))
}

fn pripoj_na(oddiel: &str, bod: &str) -> io::Result<()> {
    #[cfg(test)]
    if skusobne_jadro::je_skusobny(oddiel) {
        return skusobne_jadro::pripoj(oddiel, bod);
    }
    let zariadenie = zariadenie(oddiel);
    let (typ, volby) = match std::env::var("KLIC_SKUSKA_FS") {
        Ok(t) if cfg!(test) => (t, ""),
        _ => ("vfat".to_string(), VOLBY_FAT_S3),
    };
    let priznaky = sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME;
    sys::pripoj_s_volbami(&zariadenie, bod, &typ, priznaky, volby)
}

fn zariadenie(oddiel: &str) -> String {
    if oddiel.starts_with('/') { oddiel.to_string() } else { format!("/dev/{oddiel}") }
}

/// Odpojí posledné pripojenie na `bod`. Otvorený súbor na oddiele odpojenie nesmie zablokovať (bod by ostal
/// obsadený a každé ďalšie pripojenie by skončilo `EBUSY`) – vtedy lenivo.
fn odpoj_z(bod: &str) -> io::Result<()> {
    #[cfg(test)]
    if skusobne_jadro::odpoj(bod).is_ok() {
        return Ok(());
    }
    sys::odpoj(bod).or_else(|_| sys::odpoj_s(bod, true))
}

/// Body pripojenia kariet procesov, na ktorých je teraz niečo pripojené (`/proc/self/mounts`), v poradí pripojenia.
fn obsadene_body() -> Vec<String> {
    let predpona = zaklad().join(PREDPONA_BODU).to_string_lossy().into_owned();
    let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let mut v: Vec<String> = mounts
        .lines()
        .filter_map(|r| r.split(' ').nth(1).filter(|b| b.starts_with(&predpona)).map(String::from))
        .collect();
    #[cfg(test)]
    v.extend(skusobne_jadro::body().into_iter().filter(|b| b.starts_with(&predpona)));
    v.dedup();
    v
}

/// Odpojí všetko, čo je na `bod` pripojené; `true` = niečo tam bolo.
fn uvolni(bod: &str) -> bool {
    let mut bolo = false;
    // viac vrstiev na jednom bode: každé odpojenie odkryje predošlú
    for _ in 0..8 {
        if !obsadene_body().iter().any(|b| b == bod) || odpoj_z(bod).is_err() {
            break;
        }
        bolo = true;
    }
    bolo
}

/// Proces žije? Skončený, ktorý čaká na prevzatie (`Z`, `X`), nie – jeho vlákna už nič nedržia.
fn zije(pid: u32) -> bool {
    let Ok(s) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { return false };
    s.rsplit_once(") ").is_some_and(|(_, z)| !z.starts_with(['Z', 'X']))
}

/// Body procesov, ktoré už nežijú (priečinky `karta-<pid>`).
fn body_mrtvych() -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(zaklad()) else { return Vec::new() };
    rd.flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_prefix(PREDPONA_BODU)?.parse::<u32>().ok())
        .filter(|&pid| pid != std::process::id() && !zije(pid))
        .map(bod_procesu)
        .collect()
}

/// Odpojí karty, ktoré ostali pripojené po skončených procesoch, a zmaže ich body. Vráti počet odpojených.
pub fn uprac_po_mrtvych() -> usize {
    let mut n = 0;
    for b in body_mrtvych() {
        n += usize::from(uvolni(&b));
        let _ = std::fs::remove_dir(&b);
    }
    n
}

/// Proces 1 po konci Domova: ak ostali body skončených procesov, uprace ich krátke vlákno (odpojenie zapisuje na
/// kartu – slučka nečaká).
pub fn uprac_po_domove() {
    if body_mrtvych().is_empty() {
        return;
    }
    let _ = std::thread::Builder::new().name("karta-upratanie".into()).spawn(|| {
        let _ = sys::nizka_priorita();
        let n = uprac_po_mrtvych();
        if n > 0 {
            let t = format!("KARTA_ZVYSOK odpojenych={n} dovod=proces_skoncil_s_otvorenou_kartou (H489)");
            crate::linux::hlas(&t);
            crate::zber::hlasenie(&t);
        }
    });
}

/// Pripojí oddiel karty na [`bod`] tohto procesu – volať pod zámkom karty ([`crate::s3::zamkni_kartu`]). Prvé volanie
/// v procese uprace po skončených procesoch. Pod zámkom nesmie byť bod obsadený: ak je (proces s tým istým číslom
/// skončil s otvorenou kartou), zvyšok sa odpojí a pripojenie sa zopakuje hneď.
pub fn pripoj(oddiel: &str) -> io::Result<()> {
    static UPRATANE: std::sync::Once = std::sync::Once::new();
    UPRATANE.call_once(|| {
        uprac_po_mrtvych();
    });
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(bod())?;
    match pripoj_na(oddiel, bod()) {
        Err(e) if je_zaneprazdnena(&e) => {
            if uvolni(bod()) {
                return pripoj_na(oddiel, bod());
            }
            *DRZI.lock().unwrap_or_else(|e| e.into_inner()) = kto_drzi(&zariadenie(oddiel));
            Err(e)
        }
        r => r,
    }
}

/// Odpojí oddiel z [`bod`] tohto procesu.
pub fn odpoj() {
    let _ = odpoj_z(bod());
}

/// Kde je zariadenie pripojené (bod a `ro`/`rw`) – do riadka `KARTA_ZANEPRAZDNENA`; `nikde` = otvorené výlučne.
fn kto_drzi(zariadenie: &str) -> String {
    let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let v: Vec<String> = mounts
        .lines()
        .filter_map(|r| {
            let mut p = r.split(' ');
            let (z, b, _, volby) = (p.next()?, p.next()?, p.next()?, p.next()?);
            (z == zariadenie).then(|| format!("{b}:{}", volby.split(',').next().unwrap_or("?")))
        })
        .collect();
    if v.is_empty() { "nikde".into() } else { v.join(",") }
}

/// Kto držal kartu pri poslednom `EBUSY` ([`kto_drzi`]).
static DRZI: Mutex<String> = Mutex::new(String::new());

// ---------------------------------------------------------------------------------------------------------------
// zaneprázdnená karta – ďalšie pokusy
// ---------------------------------------------------------------------------------------------------------------

thread_local! {
    /// vlákno už je v [`skus`] – vnorené otvorenie (nastavenia → oddiel) nečaká zvlášť
    static SKUSA: Cell<bool> = const { Cell::new(false) };
    /// koľkokrát sa tomuto vláknu nepodarilo zaneprázdnenú kartu otvoriť ani po čakaní
    static NEUSPECHOV: Cell<u32> = const { Cell::new(0) };
}

/// Počítadlo neúspešných otvorení zaneprázdnenej karty vo volajúcom vlákne – volajúci tak spozná, že práca, ktorá sa
/// nepodarila, sa oplatí zopakovať (`API-TOKENY.TXT`).
pub fn neuspechov() -> u32 {
    NEUSPECHOV.with(Cell::get)
}

/// Tento proces už zaneprázdnenú kartu stretol – inak [`pockaj_na_kartu`] nič nerobí (štart bez pripájania navyše).
static STRETNUTA: AtomicBool = AtomicBool::new(false);

/// Dokedy sa po neúspešnom čakaní nečaká znova ([`PRESTAVKA`]).
static NECAKAT_DO: Mutex<Option<Instant>> = Mutex::new(None);

/// Smie toto vlákno na kartu čakať? Hlavné vlákno procesu (obrazovka Domova, prehrávač, slučka procesu 1) nikdy.
fn smie_cakat() -> bool {
    let prestavka =
        || NECAKAT_DO.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| Instant::now() < t);
    std::thread::current().name() != Some("main") && (cfg!(test) || !prestavka())
}

/// **Otvorenie karty, ktorá môže byť chvíľu zaneprázdnená:** pri `EBUSY` ďalšie pokusy po [`ODSTUPY_MS`] (zámok karty
/// sa medzi nimi pustí – `f` si ho berie sama). Iná chyba, hlavné vlákno a vnorené volanie: jeden pokus.
pub fn skus<T>(mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    struct Koniec;
    impl Drop for Koniec {
        fn drop(&mut self) {
            SKUSA.with(|s| s.set(false));
        }
    }
    let zaneprazdnena = |r: &io::Result<T>| r.as_ref().err().is_some_and(je_zaneprazdnena);
    if SKUSA.with(|s| s.replace(true)) {
        return f();
    }
    let _koniec = Koniec;
    let mut r = f();
    if !zaneprazdnena(&r) {
        return r;
    }
    STRETNUTA.store(true, Ordering::Relaxed);
    let od = Instant::now();
    let mut pokusov = 1;
    if smie_cakat() {
        for ms in ODSTUPY_MS {
            std::thread::sleep(Duration::from_millis(ms));
            r = f();
            pokusov += 1;
            if !zaneprazdnena(&r) {
                break;
            }
        }
        if zaneprazdnena(&r) {
            *NECAKAT_DO.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now() + PRESTAVKA);
        }
    }
    let ok = !zaneprazdnena(&r);
    if !ok {
        NEUSPECHOV.with(|n| n.set(n.get().wrapping_add(1)));
    }
    zapis_riadok(pokusov, od.elapsed(), ok);
    r
}

/// Riadok do denníka – najviac [`NAJVIAC_RIADKOV`] za beh procesu (len technické údaje, nič z obsahu karty).
fn zapis_riadok(pokusov: u32, cakanie: Duration, ok: bool) {
    static RIADKOV: AtomicU32 = AtomicU32::new(0);
    if RIADKOV.fetch_add(1, Ordering::Relaxed) >= NAJVIAC_RIADKOV {
        return;
    }
    println!(
        "KARTA_ZANEPRAZDNENA vlakno={} pokusov={pokusov} cakanie_ms={} vysledok={} drzi={} (H489)",
        std::thread::current().name().unwrap_or("?"),
        cakanie.as_millis(),
        if ok { "ok" } else { "zaneprazdnena" },
        DRZI.lock().unwrap_or_else(|e| e.into_inner())
    );
}

/// **Vlákno na pozadí, ktoré bez karty nesmie pokračovať** (inak by uložené bral ako „nič“): [`skus`] a potom ďalšie
/// pokusy po [`dalsi_pokus`], najviac [`NAJVIAC_POKUSOV`]. Iná chyba ako `EBUSY` sa vráti hneď.
pub fn trpezlivo<T>(mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut n = 0;
    loop {
        match skus(&mut f) {
            Err(e) if je_zaneprazdnena(&e) && n < NAJVIAC_POKUSOV => std::thread::sleep(dalsi_pokus(n)),
            r => return r,
        }
        n += 1;
    }
}

/// Vlákno na pozadí: počká, kým sa dátový oddiel karty (bez neho prvý) dá otvoriť. `false` = ani po všetkých pokusoch.
/// Kým proces zaneprázdnenú kartu nestretol, nepripája nič.
pub fn pockaj_na_kartu(karta: &OddielKarty) -> bool {
    use crate::s3::MiestoS3;
    if !STRETNUTA.load(Ordering::Relaxed) {
        return true;
    }
    let otvor = || if karta.ma_datovy() { karta.otvor_na_datovom_citanie("") } else { karta.otvor_koren() };
    !trpezlivo(otvor).is_err_and(|e| je_zaneprazdnena(&e))
}

// ---------------------------------------------------------------------------------------------------------------
// koniec procesu
// ---------------------------------------------------------------------------------------------------------------

/// **Posledný krok pred koncom procesu:** počká (najviac `lehota`), kým iné vlákno dokončí prácu s kartou, a kartu do
/// konca procesu zamkne – jadro potom nezabije vlákno uprostred zápisu a nič neostane pripojené. `false` = vlákno
/// kartu nepustilo (zvyšok uprace ďalší proces).
pub fn zamkni_pri_konci(lehota: Duration) -> bool {
    use std::sync::TryLockError;
    let od = Instant::now();
    loop {
        match crate::kontrola_karty::ZAPIS.try_lock() {
            Ok(z) => std::mem::forget(z),
            Err(TryLockError::Poisoned(e)) => std::mem::forget(e.into_inner()),
            Err(TryLockError::WouldBlock) if od.elapsed() < lehota => {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            Err(TryLockError::WouldBlock) => return false,
        }
        return true;
    }
}

#[cfg(test)]
#[path = "karta_pripojenie/skusky.rs"]
mod skusky;

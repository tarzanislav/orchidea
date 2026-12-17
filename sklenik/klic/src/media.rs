//! A18 (4. 12. 2026): skúšobné médiá (toky HEVC a H.264, zvuk, film A6) na 2. oddiele karty – strana KLÍČA.
//!
//! Balík aktualizácie (R264) nesie od A18 len programy, knižnice a zoznam médií `usr/share/orchidea/media.txt`;
//! médiá si krabička raz stiahne od zberača na 2. oddiel karty (`ORCHIDEA-MEDIA/<blake3>`) a ďalšie verzie ich
//! použijú znova. Spoločný kód (zoznam, sklad podľa odtlačku, sťahovanie, hľadanie) je v KORENIACH
//! ([`sklenik_korene::media`]); tu je:
//!
//! - **hľadanie pre merania** ([`priecinok`], `priprav`): médiá v systéme v pamäti (`/usr/share/orchidea` – staršie
//!   balíky a systém z karty ich majú tam), inak overené kópie zo skladu na 2. oddiele v `/run/orchidea-media`
//!   (pamäť). Priečinky meraní: keď bežiaca verzia má zoznam médií, médiá z karty v pamäti (initramfs ostáva aj pod
//!   novou verziou) sa použijú len keď sedia so zoznamom, inak až keď sklad nie je úplný. 2. oddiel je pripojený len počas kopírovania – meranie trvá desiatky minút a pripojený oddiel FAT by mal
//!   celý čas značku nečistého odpojenia (výpadok napájania, kontrola karty). Kópie sa po meraní uvoľnia
//!   ([`uvolni`]). Médium, ktoré nie je, sa vynechá s riadkom „… médiá ešte nie sú stiahnuté (A18)“.
//! - **sťahovanie** (`po_odpovedi_zberaca`): až keď meranie dobehlo (HOTOVÉ + 3 min – kontrola karty, archív meraní
//!   A17 a skúška filmu majú prednosť), verzia je potvrdená, zberač nič neponúka a nesťahuje sa ani nečaká
//!   aktualizácia (`aktualizacia::smu_media`). Pred každým kusom sa to overí znova – médiá nikdy nezdržia
//!   aktualizáciu, jej potvrdenie ani meranie. Raz za štart, jeden riadok do záznamu a zberaču.
//!
//! Na 2. oddiel sa píše len na spúšťacom disku (na X96 USB kľúč, nikdy vstavaná pamäť) a len do oddielu FAT32
//! s menovkou ORCHIDEA alebo MERANIA. Pripája sa na zápis s rovnakými príznakmi ako archív meraní (A17) a hybrid –
//! jadro tak tie isté oddiely pripojí aj súčasne (rovnaký zväzok), bez sporu čítanie/zápis.

use sklenik_korene::aktualizacia::{Subor, bezpecna_cesta};
use sklenik_korene::media::{self as km, Zoznam};
use std::fs;
use std::path::{Path, PathBuf};

/// Médiá v systéme v pamäti (balíky pred A18, systém z karty).
pub const V_PAMATI: &str = "/usr/share/orchidea";
/// Overené kópie médií zo skladu na karte (tmpfs) – len počas merania.
const KOPIE: &str = "/run/orchidea-media";
/// Text pre merania, keď médium chýba.
pub const NESTIAHNUTE: &str = "médiá ešte nie sú stiahnuté (A18)";

/// Zoznam médií bežiacej verzie (`/usr/share/orchidea/media.txt`); `None` – balík pred A18 alebo systém z karty.
fn nacitaj_zoznam() -> Option<Zoznam> {
    let t = fs::read_to_string(Path::new("/").join(km::ZOZNAM)).ok()?;
    Zoznam::z_textu(&t).ok()
}

/// Pripravený priečinok médií pre meranie.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Priecinok {
    /// Priečinok v pamäti (starší balík) alebo s overenými kópiami; `None` – nie je nič.
    pub cesta: Option<PathBuf>,
    /// Médiá zoznamu, ktoré nie sú na karte (ešte nestiahnuté) – meranie ich vynechá.
    pub vynechanych: usize,
}

impl Priecinok {
    /// Riadok do záznamu, keď niečo chýba („2 súbory vynechané – médiá ešte nie sú stiahnuté (A18)“).
    pub fn popis_vynechanych(&self) -> Option<String> {
        let n = self.vynechanych;
        (n > 0).then(|| {
            let s = match n {
                1 => "1 súbor vynechaný".to_string(),
                2..=4 => format!("{n} súbory vynechané"),
                _ => format!("{n} súborov vynechaných"),
            };
            format!("{s} – {NESTIAHNUTE}")
        })
    }
}

/// Prístup ku skladu na karte len na čítanie kópií: zavolá úlohu so skladom, ak sa 2. oddiel dá pripojiť.
type KartaKopii<'a> = dyn FnMut(&mut dyn FnMut(&Path)) + 'a;

/// Je v `ciel` kópia média `s` z tohto štartu (overená pri kopírovaní, v pamäti)?
fn kopia(ciel: &Path, s: &Subor) -> Option<PathBuf> {
    let p = ciel.join(s.cesta.rsplit('/').next()?);
    fs::metadata(&p).is_ok_and(|m| m.is_file() && m.len() == s.velkost).then_some(p)
}

/// Overená kópia média zo skladu do `ciel` (cez `.novy`). Médium, ktoré v sklade nesedí s odtlačkom (karta ho
/// pokazila), sa zo skladu zmaže – pri ďalšej synchronizácii sa stiahne znova.
fn kopiruj(sklad: &Path, s: &Subor, ciel: &Path) {
    let Some(meno) = s.cesta.rsplit('/').next() else { return };
    match km::citaj_overene(sklad, s) {
        Ok(d) => {
            let novy = ciel.join(format!("{meno}.novy"));
            let r = fs::create_dir_all(ciel)
                .and_then(|_| fs::write(&novy, &d))
                .and_then(|_| fs::rename(&novy, ciel.join(meno)));
            if r.is_err() {
                let _ = fs::remove_file(&novy);
            }
        }
        Err(_) if km::v_sklade(sklad, s) => {
            let _ = fs::remove_file(km::cesta_v_sklade(sklad, &s.odtlacok));
        }
        Err(_) => {}
    }
}

/// Sedí médium `s` v priečinku `p` systému v pamäti so zoznamom (veľkosť aj BLAKE3)?
fn sedi_v_pamati(p: &Path, s: &Subor) -> bool {
    let c = p.join(s.cesta.rsplit('/').next().unwrap_or_default());
    fs::metadata(&c).is_ok_and(|m| m.is_file() && m.len() == s.velkost)
        && fs::read(&c).is_ok_and(|d| sklenik_korene::aktualizacia::odtlacok(&d) == s.odtlacok)
}

/// Jadro [`priecinok`] bez pripájania (skúšky): bez zoznamu médií (starší balík, systém z karty) priečinok `meno`
/// v pamäti ako doteraz; so zoznamom overené kópie médií zoznamu v `meno/` zo skladu (cez `karta`) do `kopie/<meno>`.
/// Priečinok v pamäti je pod novou verziou zo systému z karty (štartér spúšťa novú verziu v tom istom systéme
/// v pamäti) – použije sa hneď, len keď sedí so zoznamom, a ako náhrada, kým sklad nie je úplný.
fn priecinok_v(
    meno: &str,
    v_pamati: &Path,
    zoznam: Option<&Zoznam>,
    kopie: &Path,
    karta: &mut KartaKopii<'_>,
) -> Priecinok {
    let p = v_pamati.join(meno);
    let v_pamati_je = p.is_dir();
    let subory: Vec<&Subor> = zoznam.map(|z| z.v_priecinku(meno).collect()).unwrap_or_default();
    if subory.is_empty() || !bezpecna_cesta(meno) {
        return if v_pamati_je { Priecinok { cesta: Some(p), vynechanych: 0 } } else { Priecinok::default() };
    }
    if v_pamati_je && subory.iter().all(|s| sedi_v_pamati(&p, s)) {
        return Priecinok { cesta: Some(p), vynechanych: 0 };
    }
    let ciel = kopie.join(meno);
    let chybaju: Vec<&Subor> = subory.iter().copied().filter(|s| kopia(&ciel, s).is_none()).collect();
    if !chybaju.is_empty() {
        karta(&mut |sklad| {
            for s in &chybaju {
                kopiruj(sklad, s, &ciel);
            }
        });
    }
    let vynechanych = subory.iter().filter(|s| kopia(&ciel, s).is_none()).count();
    // sklad ešte nie je úplný – radšej médiá zo systému z karty ako nič (ako pred A18)
    if vynechanych > 0 && v_pamati_je {
        uvolni_v(kopie, meno);
        return Priecinok { cesta: Some(p), vynechanych: 0 };
    }
    Priecinok { cesta: (vynechanych < subory.len()).then_some(ciel), vynechanych }
}

/// Jadro [`cesta`] bez pripájania (skúšky): médium `rel` v pamäti, inak jeho overená kópia zo skladu.
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
fn cesta_v(
    rel: &str,
    v_pamati: &Path,
    zoznam: Option<&Zoznam>,
    kopie: &Path,
    karta: &mut KartaKopii<'_>,
) -> Option<PathBuf> {
    if let km::Najdene::VPamati(p) = km::najdi(rel, v_pamati, zoznam, None) {
        return Some(p);
    }
    let s = zoznam?.subor(rel)?;
    let ciel = rel.rsplit_once('/').map_or(kopie.to_path_buf(), |(d, _)| kopie.join(d));
    if let Some(p) = kopia(&ciel, s) {
        return Some(p);
    }
    karta(&mut |sklad| kopiruj(sklad, s, &ciel));
    kopia(&ciel, s)
}

/// Odstráni kópie médií `rel` (priečinok alebo súbor) z pamäte – nikdy nič v systéme v pamäti ani na karte.
fn uvolni_v(kopie: &Path, rel: &str) {
    if !bezpecna_cesta(rel) {
        return;
    }
    let p = rel.split('/').fold(kopie.to_path_buf(), |p, k| p.join(k));
    if p.is_dir() {
        let _ = fs::remove_dir_all(&p);
    } else {
        let _ = fs::remove_file(&p);
    }
}

/// Karta pre kópie: na Linuxe 2. oddiel spúšťacieho disku (pripojený len na čas kopírovania), inde nič.
fn karta_kopii(f: &mut dyn FnMut(&Path)) {
    #[cfg(target_os = "linux")]
    {
        let _ = na_linuxe::s_kartou(|sklad| f(sklad));
    }
    #[cfg(not(target_os = "linux"))]
    let _ = f;
}

/// **Priečinok médií pre meranie** (`hevc`, `h264`, `zvuk`) – len vo vlákne merania (môže čítať kartu, R215).
pub fn priecinok(meno: &str) -> Priecinok {
    let z = nacitaj_zoznam();
    priecinok_v(meno, Path::new(V_PAMATI), z.as_ref(), Path::new(KOPIE), &mut karta_kopii)
}

/// **Médium pre meranie** (napr. `film/film_a6.mkv`) – len mimo hlavnej slučky (môže čítať kartu, R215).
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
pub fn cesta(rel: &str) -> Option<PathBuf> {
    let z = nacitaj_zoznam();
    cesta_v(rel, Path::new(V_PAMATI), z.as_ref(), Path::new(KOPIE), &mut karta_kopii)
}

/// Po meraní: kópie médií `rel` (priečinok alebo súbor) z pamäte preč.
pub fn uvolni(rel: &str) {
    uvolni_v(Path::new(KOPIE), rel);
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    {
        let mut p = crate::posledna_sanca::zamkni(&PRIPRAVY);
        p.retain(|(r, _)| r != rel && !r.starts_with(&format!("{rel}/")));
    }
}

/// Príprava média pre hlavnú slučku.
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Priprava {
    Hotove(PathBuf),
    /// Kópia z karty sa práve robí vo vlákne – hlavná slučka sa opýta znova.
    Pripravuje,
    /// Médium nie je – dôvod pre záznam.
    Nie(String),
}

/// Médiá, ktoré sa pripravujú alebo sú pripravené pre hlavnú slučku: (cesta, `None` = ešte sa robí).
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
type Pripravy = Vec<(String, Option<Option<PathBuf>>)>;
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
static PRIPRAVY: std::sync::Mutex<Pripravy> = std::sync::Mutex::new(Vec::new());

/// **Médium pre hlavnú slučku** (skúška filmu A6): hlavná slučka nikdy nečaká na kartu (R215) – kópia z karty sa
/// urobí vo vlákne a medzitým [`Priprava::Pripravuje`].
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
pub fn priprav(rel: &str) -> Priprava {
    let v_pamati = rel.split('/').fold(PathBuf::from(V_PAMATI), |p, k| p.join(k));
    if bezpecna_cesta(rel) && v_pamati.is_file() {
        return Priprava::Hotove(v_pamati);
    }
    let mut p = crate::posledna_sanca::zamkni(&PRIPRAVY);
    match p.iter().find(|(r, _)| r == rel) {
        Some((_, Some(Some(c)))) => Priprava::Hotove(c.clone()),
        Some((_, Some(None))) => Priprava::Nie(dovod(rel)),
        Some((_, None)) => Priprava::Pripravuje,
        None => {
            p.push((rel.to_string(), None));
            let r = rel.to_string();
            let vlakno = std::thread::Builder::new().name("media-priprava".into()).spawn(move || {
                let _ = crate::sys::nizka_priorita();
                let c = cesta(&r);
                if let Ok(mut p) = PRIPRAVY.lock()
                    && let Some(x) = p.iter_mut().find(|(x, _)| *x == r)
                {
                    x.1 = Some(c);
                }
            });
            if vlakno.is_err() {
                p.retain(|(x, _)| x != rel);
                return Priprava::Nie("vlákno sa nespustilo".into());
            }
            Priprava::Pripravuje
        }
    }
}

/// Prečo médium `rel` nie je: v zozname bežiacej verzie (ešte nestiahnuté), alebo vôbec (starší systém bez neho).
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
fn dovod(rel: &str) -> String {
    if nacitaj_zoznam().is_some_and(|z| z.subor(rel).is_some()) {
        format!("{rel} vynechaný – {NESTIAHNUTE}")
    } else {
        format!("chýba {V_PAMATI}/{rel}")
    }
}

#[cfg(target_os = "linux")]
pub use na_linuxe::{meranie_hotove, po_odpovedi_zberaca, pred_restartom};

/// Linux: 2. oddiel karty a sťahovanie médií od zberača.
#[cfg(target_os = "linux")]
mod na_linuxe {
    use super::*;
    use crate::linux::hlas;
    use crate::sys;
    use std::sync::{Mutex, TryLockError};
    use std::time::{Duration, Instant};

    /// Kam sa pripája 2. oddiel karty.
    const BOD: &str = "/run/karta-media";
    /// Po HOTOVÉ: kontrola karty, archív meraní (A17, o 90 s) a skúška filmu majú kartu pre seba.
    const ODKLAD: Duration = Duration::from_secs(180);
    /// Po chybe (zberač médium ešte nemá, sieť, 2. oddiel ešte nie je) znova o 10 min.
    const ZNOVA_PO_CHYBE: Duration = Duration::from_secs(10 * 60);
    /// Zberač pred A18 (alebo plný oddiel) – znova o hodinu (zberač sa medzitým aktualizuje).
    const ZNOVA_NESKOR: Duration = Duration::from_secs(60 * 60);
    /// Reštart do novej verzie čaká najviac toľko na dokončenie zápisu média a odpojenie oddielu.
    const CAKANIE_PRED_RESTARTOM: Duration = Duration::from_secs(10);

    /// Naraz len jedna práca s 2. oddielom v tomto module (kópie pre merania, sťahovanie); reštart naň počká.
    static ZAMOK: Mutex<()> = Mutex::new(());

    /// Stav sťahovania médií v tomto štarte.
    struct Stav {
        hotove_od: Option<Instant>,
        bezi: bool,
        hotovo: bool,
        dalsi_pokus: Option<Instant>,
        posledne: Option<String>,
    }

    static STAV: Mutex<Stav> =
        Mutex::new(Stav { hotove_od: None, bezi: false, hotovo: false, dalsi_pokus: None, posledne: None });

    /// Druhý oddiel spúšťacieho disku, ak je to náš oddiel FAT32 (menovka ORCHIDEA alebo MERANIA) – nikdy vstavaná
    /// pamäť (X96: do eMMC sa nezapisuje nič okrem poradia zavádzania).
    fn druhy_oddiel() -> Result<String, String> {
        let disk = crate::aktualizacia::spustaci_disk().ok_or("spúšťací disk nie je známy")?;
        if crate::zaznam::druh_disku(&disk).1 == "eMMC" {
            return Err("spúšťací disk je vstavaná pamäť – médiá sa naň nedávajú".into());
        }
        let o = crate::oddiel_merani::meno_oddielu(&disk, 2);
        if !Path::new("/sys/class/block").join(&o).exists() {
            return Err(format!("2. oddiel karty ({o}) ešte nie je"));
        }
        let s = fs::File::open(format!("/dev/{o}"))
            .and_then(|mut f| crate::oddiel_merani::citaj_sektor(&mut f, 0))
            .map_err(|e| format!("2. oddiel ({o}): {e}"))?;
        if !crate::oddiel_merani::je_nas_zvazok(&s) {
            return Err(format!("{o} nie je oddiel ORCHIDEA – médiá sa naň nedávajú"));
        }
        Ok(o)
    }

    /// Pripojí 2. oddiel (zápis, príznaky ako A17 a hybrid), zavolá `f` so skladom a hneď odpojí.
    pub(super) fn s_kartou<T>(f: impl FnOnce(&Path) -> T) -> Result<T, String> {
        let _z = ZAMOK.lock().unwrap_or_else(|e| e.into_inner());
        let o = druhy_oddiel()?;
        let _ = fs::create_dir_all(BOD);
        crate::kontrola_karty::pripoj_fat(
            &format!("/dev/{o}"),
            BOD,
            sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME,
        )
        .map_err(|e| format!("2. oddiel ({o}) sa nedá pripojiť – {e}"))?;
        let r = f(&Path::new(BOD).join(km::PRIECINOK_KARTY));
        if sys::odpoj(BOD).is_err() {
            let _ = sys::odpoj_s(BOD, true);
        }
        Ok(r)
    }

    /// Meranie dobehlo (HOTOVÉ) – o [`ODKLAD`] smie krabička sťahovať médiá.
    pub fn meranie_hotove() {
        {
            let mut s = crate::posledna_sanca::zamkni(&STAV);
            s.hotove_od.get_or_insert_with(Instant::now);
        }
    }

    /// Reštart do novej verzie (R264): počká najviac [`CAKANIE_PRED_RESTARTOM`], kým sa dopíše médium a 2. oddiel
    /// sa odpojí (sťahovanie sa pred každým kusom zastaví samo – aktualizácia má prednosť).
    pub fn pred_restartom() {
        let od = Instant::now();
        while od.elapsed() < CAKANIE_PRED_RESTARTOM {
            match ZAMOK.try_lock() {
                Ok(_) | Err(TryLockError::Poisoned(_)) => return,
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    }

    /// Zberač odpovedal „ok“ (krabička sa pýta každú minútu, keď je nečinná) – ak smie, stiahne chýbajúce médiá vo
    /// vlastnom vlákne s najnižšou prioritou. Volá vlákno zberača (nikdy hlavná slučka).
    pub fn po_odpovedi_zberaca() {
        if !Path::new("/").join(km::ZOZNAM).is_file() {
            return;
        }
        {
            let mut s = crate::posledna_sanca::zamkni(&STAV);
            let teraz = Instant::now();
            if s.hotovo
                || s.bezi
                || !s.hotove_od.is_some_and(|t| t.elapsed() >= ODKLAD)
                || s.dalsi_pokus.is_some_and(|t| teraz < t)
                || !crate::aktualizacia::smu_media()
            {
                return;
            }
            s.bezi = true;
        }
        crate::zber::prenos_medii(true);
        let vlakno = std::thread::Builder::new().name("media".into()).spawn(|| {
            let _ = sys::nizka_priorita();
            let r = synchronizuj();
            crate::zber::prenos_medii(false);
            dokonci(r);
        });
        if vlakno.is_err() {
            crate::zber::prenos_medii(false);
            {
                let mut s = crate::posledna_sanca::zamkni(&STAV);
                s.bezi = false;
            }
        }
    }

    fn synchronizuj() -> Result<km::Vysledok, km::Chyba> {
        let zoznam =
            nacitaj_zoznam().ok_or_else(|| km::Chyba::Ina("zoznam médií sa nedá prečítať".into()))?;
        km::synchronizuj(
            &mut crate::zber::poziadaj,
            &crate::zber::identita_spravy(),
            &zoznam,
            &mut |f| s_kartou(|sklad| f(sklad)).map_err(km::Chyba::Ina).and_then(|r| r),
            &|sklad| sys::volne_bajty(&sklad.to_string_lossy()).ok(),
            &sys::zabudni_v_pamati,
            &mut || !crate::aktualizacia::smu_media(),
        )
    }

    /// Výsledok do záznamu a zberaču (rovnaká chyba len raz) a čas ďalšieho pokusu.
    fn dokonci(r: Result<km::Vysledok, km::Chyba>) {
        let (text, znova) = match &r {
            Ok(v) if v.chyby.is_empty() => (Some(v.popis()), None),
            Ok(v) => (Some(v.popis()), Some(ZNOVA_PO_CHYBE)),
            // aktualizácia, hybrid alebo reštart má prednosť – pri ďalšej nečinnosti znova
            Err(km::Chyba::Prerusene) => (None, Some(Duration::ZERO)),
            Err(e @ (km::Chyba::ZberacNepozna | km::Chyba::Miesto { .. })) => (
                Some(format!(
                    "médiá (A18): {e} – merania s médiami sa zatiaľ vynechajú, skúsi sa znova o hodinu"
                )),
                Some(ZNOVA_NESKOR),
            ),
            Err(e) => (Some(format!("médiá (A18): {e} – skúsi sa znova o 10 min")), Some(ZNOVA_PO_CHYBE)),
        };
        let mut s = crate::posledna_sanca::zamkni(&STAV);
        s.bezi = false;
        s.hotovo = znova.is_none();
        s.dalsi_pokus = znova.map(|d| Instant::now() + d);
        if let Some(t) = text
            && s.posledne.as_deref() != Some(t.as_str())
        {
            s.posledne = Some(t.clone());
            drop(s);
            hlas(&t);
            crate::zber::hlasenie(&t);
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use sklenik_korene::aktualizacia::odtlacok;

    fn docasny(meno: &str) -> PathBuf {
        let zaklad = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = zaklad.join(format!("orchidea-klic-a18-{meno}-{n}"));
        let _ = fs::remove_dir_all(&d);
        d
    }

    fn subor(cesta: &str, data: &[u8]) -> Subor {
        Subor { cesta: cesta.into(), velkost: data.len() as u64, odtlacok: odtlacok(data) }
    }

    /// Priečinok pre meranie: v pamäti (starší balík) má prednosť; inak overené kópie zo skladu; chýbajúce médium sa
    /// vynechá; poškodené médium v sklade sa nepoužije a zo skladu zmaže (stiahne sa znova); kópie sa uvoľnia.
    #[test]
    fn a18_priecinok_pre_meranie() {
        let d = docasny("priecinok");
        let (pamat, kopie, sklad) = (d.join("pamat"), d.join("kopie"), d.join("sklad"));
        let (a, b, c) =
            (subor("hevc/a.hevc", b"AAAA"), subor("hevc/b.hevc", b"BB"), subor("zvuk/c.zvuk", b"C"));
        let z = Zoznam { subory: vec![a.clone(), b.clone(), c.clone()] };
        km::uloz(&sklad, &a, b"AAAA", &|_| {}).unwrap();
        let pripojeni = std::cell::Cell::new(0);
        let mut karta = |f: &mut dyn FnMut(&Path)| {
            pripojeni.set(pripojeni.get() + 1);
            f(&sklad)
        };
        // b ešte nie je stiahnutý
        let p = priecinok_v("hevc", &pamat, Some(&z), &kopie, &mut karta);
        assert_eq!(p, Priecinok { cesta: Some(kopie.join("hevc")), vynechanych: 1 });
        assert_eq!(fs::read(kopie.join("hevc").join("a.hevc")).unwrap(), b"AAAA");
        assert_eq!(p.popis_vynechanych().unwrap(), "1 súbor vynechaný – médiá ešte nie sú stiahnuté (A18)");
        // b stiahnutý; a je už v pamäti z predošlého volania – karta sa pripojí len pre b
        km::uloz(&sklad, &b, b"BB", &|_| {}).unwrap();
        let p = priecinok_v("hevc", &pamat, Some(&z), &kopie, &mut karta);
        assert_eq!(p, Priecinok { cesta: Some(kopie.join("hevc")), vynechanych: 0 });
        assert_eq!(p.popis_vynechanych(), None);
        // všetko v pamäti → karta sa nepripojí
        let pred = pripojeni.get();
        priecinok_v("hevc", &pamat, Some(&z), &kopie, &mut karta);
        assert_eq!(pripojeni.get(), pred);
        // poškodené médium v sklade (rovnaká veľkosť) sa nepoužije a zmaže
        fs::write(km::cesta_v_sklade(&sklad, &c.odtlacok), b"X").unwrap();
        let p = priecinok_v("zvuk", &pamat, Some(&z), &kopie, &mut karta);
        assert_eq!(p, Priecinok { cesta: None, vynechanych: 1 });
        assert!(!km::cesta_v_sklade(&sklad, &c.odtlacok).exists(), "stiahne sa znova");
        // starší balík: priečinok v pamäti má prednosť (bez zoznamu, bez karty)
        fs::create_dir_all(pamat.join("zvuk")).unwrap();
        let pred = pripojeni.get();
        let p = priecinok_v("zvuk", &pamat, None, &kopie, &mut karta);
        assert_eq!(p, Priecinok { cesta: Some(pamat.join("zvuk")), vynechanych: 0 });
        assert_eq!(pripojeni.get(), pred);
        // bez zoznamu a bez priečinka v pamäti: nič (ako doteraz „chýbajú“), karta sa nepripája
        assert_eq!(priecinok_v("h264", &pamat, None, &kopie, &mut karta), Priecinok::default());
        assert_eq!(pripojeni.get(), pred);
        // uvolnenie kópií – len v priečinku kópií
        uvolni_v(&kopie, "hevc");
        assert!(!kopie.join("hevc").exists());
        uvolni_v(&kopie, "../pamat");
        assert!(pamat.join("zvuk").exists());
        let _ = fs::remove_dir_all(&d);
    }

    /// Nová verzia (so zoznamom médií) beží v tom istom systéme v pamäti ako štartér z karty – `/usr/share/orchidea`
    /// má médiá z karty (initramfs). Tie sa použijú len keď sedia so zoznamom; inak overené kópie zo skladu, a keď
    /// sklad ešte nie je úplný, médiá z karty ako pred A18 (radšej staršie ako nič).
    #[test]
    fn a18_media_z_karty_v_pamati_nezatienia_zoznam() {
        let d = docasny("karta-v-pamati");
        let (pamat, kopie, sklad) = (d.join("pamat"), d.join("kopie"), d.join("sklad"));
        let (a, b) = (subor("zvuk/a.zvuk", b"NOVE"), subor("zvuk/ODTLACKY.TXT", b"a.zvuk 22"));
        let z = Zoznam { subory: vec![a.clone(), b.clone()] };
        // systém z karty: rovnaké mená a veľkosti, iný obsah (napr. odtlačky z binárky v čase zápisu karty)
        fs::create_dir_all(pamat.join("zvuk")).unwrap();
        fs::write(pamat.join("zvuk").join("a.zvuk"), b"STAR").unwrap();
        fs::write(pamat.join("zvuk").join("ODTLACKY.TXT"), b"a.zvuk 11").unwrap();
        let pripojeni = std::cell::Cell::new(0);
        let mut karta = |f: &mut dyn FnMut(&Path)| {
            pripojeni.set(pripojeni.get() + 1);
            f(&sklad)
        };
        // sklad prázdny → médiá z karty ako doteraz, kópie po sebe nenechá
        let p = priecinok_v("zvuk", &pamat, Some(&z), &kopie, &mut karta);
        assert_eq!(p, Priecinok { cesta: Some(pamat.join("zvuk")), vynechanych: 0 });
        assert!(!kopie.join("zvuk").exists());
        // sklad úplný → médiá bežiacej verzie, nie z karty
        km::uloz(&sklad, &a, b"NOVE", &|_| {}).unwrap();
        km::uloz(&sklad, &b, b"a.zvuk 22", &|_| {}).unwrap();
        let p = priecinok_v("zvuk", &pamat, Some(&z), &kopie, &mut karta);
        assert_eq!(p, Priecinok { cesta: Some(kopie.join("zvuk")), vynechanych: 0 });
        assert_eq!(fs::read(kopie.join("zvuk").join("ODTLACKY.TXT")).unwrap(), b"a.zvuk 22");
        uvolni_v(&kopie, "zvuk");
        // médiá z karty sedia so zoznamom → bez karty
        fs::write(pamat.join("zvuk").join("a.zvuk"), b"NOVE").unwrap();
        fs::write(pamat.join("zvuk").join("ODTLACKY.TXT"), b"a.zvuk 22").unwrap();
        let pred = pripojeni.get();
        let p = priecinok_v("zvuk", &pamat, Some(&z), &kopie, &mut karta);
        assert_eq!(p, Priecinok { cesta: Some(pamat.join("zvuk")), vynechanych: 0 });
        assert_eq!(pripojeni.get(), pred);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a18_jedno_medium_pre_film() {
        let d = docasny("film");
        let (pamat, kopie, sklad) = (d.join("pamat"), d.join("kopie"), d.join("sklad"));
        let f = subor("film/film_a6.mkv", b"MKV");
        let z = Zoznam { subory: vec![f.clone()] };
        let mut karta = |g: &mut dyn FnMut(&Path)| g(&sklad);
        assert_eq!(cesta_v("film/film_a6.mkv", &pamat, Some(&z), &kopie, &mut karta), None);
        km::uloz(&sklad, &f, b"MKV", &|_| {}).unwrap();
        let c = cesta_v("film/film_a6.mkv", &pamat, Some(&z), &kopie, &mut karta).unwrap();
        assert_eq!(c, kopie.join("film").join("film_a6.mkv"));
        assert_eq!(fs::read(&c).unwrap(), b"MKV");
        fs::create_dir_all(pamat.join("film")).unwrap();
        fs::write(pamat.join("film").join("film_a6.mkv"), b"STARY").unwrap();
        assert_eq!(
            cesta_v("film/film_a6.mkv", &pamat, Some(&z), &kopie, &mut karta),
            Some(pamat.join("film").join("film_a6.mkv")),
            "starší balík – film v pamäti"
        );
        uvolni_v(&kopie, "film/film_a6.mkv");
        assert!(!c.exists());
        let _ = fs::remove_dir_all(&d);
    }
}

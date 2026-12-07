//! **H76 – nastavenia aplikácií na 2. oddiele karty** (rozhodnutie vlastníka 7. 12. 2026).
//!
//! ```text
//! 1. oddiel (FAT, malý)                         2. oddiel (FAT32, dátový)
//!   SKLENIK.TXT, HYBRID.TXT, API-TOKENY.TXT       ORCHIDEA/PAMAT/PLAGATY/, ORCHIDEA/PAMAT/REGISTER/  (H60, H63)
//!   sieť, zavádzanie – ostávajú tu                ORCHIDEA/NASTAVENIA/S3/, DOMOV/, IPTV/, DOPLNKY/, SLEDOVANIE/
//!   S3/, DOMOV/, … (pred H76) ─── prechod ─────▶    (H76: nastavenia aplikácií)
//! ```
//!
//! - **Základné nastavenia ostávajú na 1. oddiele** (`SKLENIK.TXT`, `HYBRID.TXT`, `API-TOKENY.TXT`, sieť,
//!   zavádzanie). **Nastavenia aplikácií** (S3, IPTV, doplnky, služba sledovania, Domov – počasie, jazyky,
//!   hlasitosť, ľavé menu) sú v `ORCHIDEA/NASTAVENIA/<APLIKÁCIA>/` na 2. oddiele – rovnaké zisťovanie oddielu ako
//!   pamäť plagátov ([`OddielKarty::otvor_na_datovom`]: oddiel, na ktorom už je `ORCHIDEA/`, inak prvý pripojiteľný).
//! - **Prechod** ([`presun`]) raz za beh procesu pri prvom otvorení nastavení: starý priečinok `<APLIKÁCIA>/` (na
//!   prvom oddiele v poradí výberu, kde je – ten istý, ktorý doteraz vybral [`OddielKarty::otvor_priecinok`]) sa
//!   prečíta, súbory sa **atomicky** zapíšu na nové miesto ([`zapis_atomicky`]: dočasný súbor, `fsync`,
//!   premenovanie, `fsync` priečinka) a **až potom** sa staré premenujú na `<meno>.presunute` – nič sa nemaže.
//!   Skupina (oba sloty `meno-1`, `meno-2` – R429) sa prenesie len vtedy, keď na novom mieste ešte nie je: novšie
//!   na 2. oddiele sa nikdy neprepíše. Zlyhá zápis jedného súboru → kópie tejto aplikácie sa z nového miesta
//!   odstránia a starý priečinok ostane celý (nič polovičaté).
//! - **Záložná cesta** ([`otvor`]): karta bez 2. oddielu, alebo 2. oddiel len na čítanie či nepripojiteľný →
//!   `<APLIKÁCIA>/` na 1. oddiele ako doteraz a riadok denníka (raz za beh).
//! - **Tajomstvá** (tokeny S3 a služby sledovania, kľúč TMDB, heslo IPTV) ostávajú v slotoch aplikácií; nové súbory
//!   majú práva 0600, priečinky 0700 (na FAT ich aj tak určujú voľby pripojenia `fmask=0177,dmask=0077`). Do
//!   denníka idú len mená aplikácií, počty a druh chyby – nikdy obsah ani mená súborov.
//! - **Chladne:** prechod je jedno prečítanie priečinkov (každý oddiel pripojený raz) za beh procesu; nič na pozadí.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::s3::{OddielKarty, Otvorene};

/// Spoločný priečinok nastavení aplikácií na 2. oddiele (vedľa `ORCHIDEA/PAMAT/`).
pub const PRIECINOK_NASTAVENI: &str = "ORCHIDEA/NASTAVENIA";
/// Prípona starého súboru po prenesení (nemaže sa – vlastník: nič sa nesmie stratiť).
pub const PRIPONA_PRESUNUTE: &str = ".presunute";
/// Aplikácie, ktorých nastavenia sú na 2. oddiele (mená priečinkov – rovnaké ako staré na 1. oddiele).
pub const APLIKACIE: [&str; 5] = [
    crate::s3::PRIECINOK_NA_NOSICI,
    crate::pocasie_domova::PRIECINOK,
    crate::iptv::PRIECINOK_IPTV,
    crate::doplnky::PRIECINOK_DOPLNKOV,
    crate::pozrete::PRIECINOK,
];
/// Najväčší prenášaný súbor (sloty doplnkov najviac 4 MiB, ikona dlaždice 4 MiB); väčší ostane na starom mieste.
const NAJVIAC_SUBOR: u64 = 16 << 20;

// ---------------------------------------------------------------------------------------------------------------
// Karta: nové miesto, záložné miesto, staré priečinky
// ---------------------------------------------------------------------------------------------------------------

/// Kde sú nastavenia: na krabičke oddiely karty ([`OddielKarty`]), v skúškach obyčajné priečinky.
pub trait KartaNastaveni {
    /// Karta má 2. (dátový) oddiel.
    fn ma_datovy(&self) -> bool;
    /// `ORCHIDEA/NASTAVENIA/<aplikacia>/` na 2. oddiele (vytvorí ho).
    fn otvor_nove(&self, aplikacia: &str) -> io::Result<Otvorene>;
    /// Záložná cesta: `<aplikacia>/` na 1. oddiele (vytvorí ho) – ako pred H76.
    fn otvor_zalozne(&self, aplikacia: &str) -> io::Result<Otvorene>;
    /// Každý oddiel v poradí výberu na chvíľu pripojený: `f(číslo oddielu, koreň)`; nepripojiteľný sa preskočí.
    fn pre_kazdy_oddiel(&self, f: &mut dyn FnMut(usize, &Path)) -> io::Result<()>;
}

impl KartaNastaveni for OddielKarty {
    fn ma_datovy(&self) -> bool {
        OddielKarty::ma_datovy(self)
    }

    fn otvor_nove(&self, aplikacia: &str) -> io::Result<Otvorene> {
        self.otvor_na_datovom(&format!("{PRIECINOK_NASTAVENI}/{aplikacia}"))
    }

    fn otvor_zalozne(&self, aplikacia: &str) -> io::Result<Otvorene> {
        // 1. oddiel je posledný v zozname R420 (druhý FAT32, …, prvý)
        let prvy = self
            .oddiely
            .last()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "karta bez oddielov"))?;
        OddielKarty { oddiely: vec![prvy.clone()] }.otvor_priecinok(aplikacia)
    }

    fn pre_kazdy_oddiel(&self, f: &mut dyn FnMut(usize, &Path)) -> io::Result<()> {
        OddielKarty::pre_kazdy_oddiel(self, f)
    }
}

/// Prechod už bežal v tomto procese.
static PRESUN: Once = Once::new();
/// Riadok o záložnej ceste už je v denníku (raz za beh).
static ZALOZNA_OHLASENA: AtomicBool = AtomicBool::new(false);

/// **Priečinok nastavení aplikácie** (`aplikacia` z [`APLIKACIE`]) – volá ho `otvor()` miest aplikácií (S3, Domov,
/// IPTV, doplnky, služba sledovania). Prvé volanie v procese najprv prenesie staré nastavenia ([`presun`], riadky
/// do denníka); bez 2. oddielu alebo s 2. oddielom len na čítanie záložná cesta na 1. oddiele.
pub fn otvor(karta: &OddielKarty, aplikacia: &str) -> io::Result<Otvorene> {
    PRESUN.call_once(|| {
        for r in riadky(&presun(karta, &APLIKACIE)) {
            println!("{r}");
        }
    });
    otvor_s(karta, aplikacia, &mut |r| {
        if !ZALOZNA_OHLASENA.swap(true, Ordering::Relaxed) {
            println!("{r}");
        }
    })
}

/// [`otvor`] bez prechodu; `ohlas` dostane riadok denníka pri záložnej ceste.
pub fn otvor_s<K: KartaNastaveni + ?Sized>(
    k: &K,
    aplikacia: &str,
    ohlas: &mut dyn FnMut(String),
) -> io::Result<Otvorene> {
    if !k.ma_datovy() {
        ohlas("nastavenia: karta nemá 2. oddiel – nastavenia aplikácií ostávajú na 1. oddiele".into());
        return k.otvor_zalozne(aplikacia);
    }
    match k.otvor_nove(aplikacia) {
        Ok(o) => Ok(o),
        Err(e) => match dovod_zaloznej(&e) {
            Some(d) => {
                ohlas(format!(
                    "nastavenia: 2. oddiel {d} ({e}) – nastavenia aplikácií na 1. oddiele (záložná cesta)"
                ));
                k.otvor_zalozne(aplikacia)
            }
            None => Err(e),
        },
    }
}

/// Chyba 2. oddielu, pri ktorej sa nastavenia čítajú a píšu na 1. oddiele: len na čítanie (EROFS, EACCES pri
/// pripojení karty chránenej proti zápisu) alebo oddiel chýba či sa nedá pripojiť. Iná chyba (EIO, plný oddiel …)
/// ide ďalej – aplikácia ju ohlási ako doteraz.
fn dovod_zaloznej(e: &io::Error) -> Option<&'static str> {
    const EPERM: i32 = 1;
    const ENOENT: i32 = 2;
    const ENXIO: i32 = 6;
    const EACCES: i32 = 13;
    const ENODEV: i32 = 19;
    const EINVAL: i32 = 22;
    const EROFS: i32 = 30;
    match (e.kind(), e.raw_os_error()) {
        (io::ErrorKind::ReadOnlyFilesystem, _) | (_, Some(EROFS | EACCES | EPERM)) => {
            Some("je len na čítanie")
        }
        (io::ErrorKind::NotFound, _) | (_, Some(ENOENT | ENXIO | ENODEV | EINVAL)) => {
            Some("sa nedá pripojiť")
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Atomický zápis
// ---------------------------------------------------------------------------------------------------------------

/// **Atomický zápis** súboru `meno` v priečinku: dočasný súbor `.<meno>.<pid>.novy` (práva 0600), `fsync`,
/// premenovanie na `meno`, `fsync` priečinka (nové meno prežije výpadok – FAT/vfat to vie). Pri chybe sa dočasný
/// súbor zmaže a pôvodný `meno` ostane nezmenený.
pub fn zapis_atomicky(priecinok: &Path, meno: &str, udaje: &[u8]) -> io::Result<()> {
    let docasny = priecinok.join(format!(".{meno}.{}.novy", std::process::id()));
    let r = zapis_a_premenuj(&docasny, &priecinok.join(meno), udaje);
    if r.is_err() {
        let _ = fs::remove_file(&docasny);
    }
    // priečinok: niektoré súborové systémy fsync priečinka nevedia – zápis súboru vtedy aj tak platí
    if r.is_ok()
        && let Ok(d) = File::open(priecinok)
    {
        let _ = d.sync_all();
    }
    r
}

fn zapis_a_premenuj(docasny: &Path, ciel: &Path, udaje: &[u8]) -> io::Result<()> {
    let mut f = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(docasny)?;
    f.write_all(udaje)?;
    f.sync_all()?;
    drop(f);
    fs::rename(docasny, ciel)
}

// ---------------------------------------------------------------------------------------------------------------
// Prechod starý → nový
// ---------------------------------------------------------------------------------------------------------------

/// Súbor nastavení na prenos – `Debug` vypíše len dĺžku (obsah môže mať tokeny a heslá).
struct Subor {
    meno: String,
    obsah: Vec<u8>,
}

impl std::fmt::Debug for Subor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Subor({} B)", self.obsah.len())
    }
}

/// Platný súbor nastavení: nie skrytý ani dočasný (`.…`, aj `._…` z macOS), nie už presunutý.
fn je_aktivny(meno: &str) -> bool {
    !meno.is_empty() && !meno.starts_with('.') && !meno.ends_with(PRIPONA_PRESUNUTE)
}

/// Skupina súboru – oba sloty R429 (`meno-1`, `meno-2`) sa prenášajú spolu (inak by sa zmiešali poradové čísla);
/// iný súbor (`APLIKACIA.TXT`, `IKONA.PNG`) je skupina sám. Malé písmená – FAT nerozlišuje veľkosť.
fn skupina(meno: &str) -> String {
    meno.strip_suffix("-1").or_else(|| meno.strip_suffix("-2")).unwrap_or(meno).to_lowercase()
}

/// Mená aktívnych bežných súborov priečinka (bez priečinka → prázdne).
fn mena_aktivnych(p: &Path) -> io::Result<Vec<String>> {
    let rd = match fs::read_dir(p) {
        Ok(rd) => rd,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut v = Vec::new();
    for e in rd {
        let e = e?;
        let m = e.file_name().to_string_lossy().into_owned();
        if je_aktivny(&m) && e.file_type()?.is_file() {
            v.push(m);
        }
    }
    v.sort();
    Ok(v)
}

/// Aktívne súbory starého priečinka (najviac [`NAJVIAC_SUBOR`] bajtov); počet vynechaných (priveľké, podpriečinky –
/// ostávajú na starom mieste).
fn nacitaj_aktivne(p: &Path) -> io::Result<(Vec<Subor>, usize)> {
    let mut vynechane = 0;
    for e in fs::read_dir(p)? {
        let e = e?;
        let m = e.file_name().to_string_lossy().into_owned();
        if je_aktivny(&m) && e.file_type()?.is_dir() {
            vynechane += 1;
        }
    }
    let mut v = Vec::new();
    for m in mena_aktivnych(p)? {
        let mut obsah = Vec::new();
        File::open(p.join(&m))?.take(NAJVIAC_SUBOR + 1).read_to_end(&mut obsah)?;
        if obsah.len() as u64 > NAJVIAC_SUBOR {
            vynechane += 1;
            continue;
        }
        v.push(Subor { meno: m, obsah });
    }
    Ok((v, vynechane))
}

/// Výsledok prechodu – podklad riadkov denníka ([`riadky`]); bez mien súborov a obsahu.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Presun {
    /// prenesené súbory
    pub subory: usize,
    /// aplikácie s prenesenými súbormi (v poradí [`APLIKACIE`])
    pub aplikacie: Vec<String>,
    /// staré súbory, ktorých skupina na 2. oddiele už je – ostali bez zmeny
    pub ostali: usize,
    /// priveľké súbory a podpriečinky – ostali na starom mieste
    pub vynechane: usize,
    /// staré súbory, ktoré sa po prenesení nepodarilo premenovať (ostali aktívne; nové miesto platí)
    pub nepremenovane: usize,
    /// „aplikácia: druh chyby“ – starý priečinok tejto aplikácie ostal celý
    pub chyby: Vec<String>,
}

/// Zapíše na nové miesto skupiny, ktoré tam ešte nie sú. Vráti (mená zapísaných, počet ponechaných). Pri chybe
/// zápisu odstráni kópie zapísané v tomto volaní (starý priečinok ostáva celý a platný).
fn prenes<K: KartaNastaveni + ?Sized>(
    k: &K,
    aplikacia: &str,
    subory: &[Subor],
) -> io::Result<(Vec<String>, usize)> {
    let o = k.otvor_nove(aplikacia)?;
    let p = o.priecinok();
    let na_novom: HashSet<String> = mena_aktivnych(p)?.iter().map(|m| skupina(m)).collect();
    let (mut zapisane, mut ostali) = (Vec::new(), 0);
    for s in subory {
        if na_novom.contains(&skupina(&s.meno)) {
            ostali += 1;
            continue;
        }
        if let Err(e) = zapis_atomicky(p, &s.meno, &s.obsah) {
            for m in &zapisane {
                let _ = fs::remove_file(p.join(m));
            }
            return Err(e);
        }
        zapisane.push(s.meno.clone());
    }
    Ok((zapisane, ostali))
}

/// **Prechod** starých nastavení aplikácií na 2. oddiel (pozri opis modulu). Bez 2. oddielu nič. Bezpečné
/// opakovať: presunuté staré súbory majú príponu [`PRIPONA_PRESUNUTE`], druhý beh nenájde nič.
pub fn presun<K: KartaNastaveni + ?Sized>(k: &K, aplikacie: &[&str]) -> Presun {
    let mut v = Presun::default();
    if !k.ma_datovy() {
        return v;
    }
    // 1. staré priečinky: prvý oddiel v poradí výberu, na ktorom priečinok je (ako `otvor_priecinok`)
    let mut najdene: HashSet<&str> = HashSet::new();
    let mut stare: Vec<(&str, usize, Vec<Subor>)> = Vec::new();
    let r = k.pre_kazdy_oddiel(&mut |i, koren| {
        for a in aplikacie {
            let p = koren.join(a);
            if najdene.contains(a) || !p.is_dir() {
                continue;
            }
            najdene.insert(*a);
            match nacitaj_aktivne(&p) {
                Ok((s, vyn)) => {
                    v.vynechane += vyn;
                    if !s.is_empty() {
                        stare.push((*a, i, s));
                    }
                }
                Err(e) => v.chyby.push(format!("{a}: {e}")),
            }
        }
    });
    if let Err(e) = r {
        v.chyby.push(format!("karta: {e}"));
        return v;
    }
    stare.sort_by_key(|(a, ..)| aplikacie.iter().position(|x| x == a));
    // 2. nové miesto (každá aplikácia zvlášť – chyba jednej nezastaví ostatné)
    let mut premenuj: Vec<(&str, usize, Vec<String>)> = Vec::new();
    for (a, i, subory) in &stare {
        match prenes(k, a, subory) {
            Ok((mena, ostali)) => {
                v.ostali += ostali;
                if !mena.is_empty() {
                    v.subory += mena.len();
                    v.aplikacie.push(a.to_string());
                    premenuj.push((*a, *i, mena));
                }
            }
            Err(e) => v.chyby.push(format!("{a}: {e}")),
        }
    }
    // 3. až po zápise na nové miesto: staré na `.presunute` (nemaže sa)
    if !premenuj.is_empty() {
        let mut hotove = 0;
        let r = k.pre_kazdy_oddiel(&mut |i, koren| {
            for (a, j, mena) in &premenuj {
                if *j != i {
                    continue;
                }
                let p = koren.join(a);
                for m in mena {
                    if fs::rename(p.join(m), p.join(format!("{m}{PRIPONA_PRESUNUTE}"))).is_ok() {
                        hotove += 1;
                    }
                }
                if let Ok(d) = File::open(&p) {
                    let _ = d.sync_all();
                }
            }
        });
        v.nepremenovane = v.subory - hotove;
        if let Err(e) = r {
            v.chyby.push(format!("premenovanie starých: {e}"));
        }
    }
    v
}

/// Slovenský tvar počtu súborov.
fn subory(n: usize) -> String {
    match n {
        1 => "1 súbor".into(),
        2..=4 => format!("{n} súbory"),
        _ => format!("{n} súborov"),
    }
}

/// Riadky denníka po prechode (nič nepresunuté a bez chýb → žiadny riadok). Len mená aplikácií, počty a druh chyby.
pub fn riadky(v: &Presun) -> Vec<String> {
    let mut r = Vec::new();
    if v.subory > 0 {
        r.push(format!(
            "nastavenia: presunuté na 2. oddiel {} ({})",
            subory(v.subory),
            v.aplikacie.join(", ")
        ));
    }
    if v.ostali > 0 {
        r.push(format!(
            "nastavenia: ponechané bez zmeny v starom priečinku (na 2. oddiele už sú – platia tie) – {}",
            subory(v.ostali)
        ));
    }
    if v.vynechane > 0 {
        r.push(format!(
            "nastavenia: neprenesené (priveľké alebo podpriečinky), ostávajú v starom priečinku – {}",
            subory(v.vynechane)
        ));
    }
    if v.nepremenovane > 0 {
        r.push(format!(
            "nastavenia: po prenesení nepremenované na {PRIPONA_PRESUNUTE} (platí 2. oddiel) – {}",
            subory(v.nepremenovane)
        ));
    }
    for c in &v.chyby {
        r.push(format!("nastavenia: presun sa nepodaril – {c}; staré nastavenia ostávajú"));
    }
    r
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::s3::{MiestoS3, Priecinok, citaj_slot, zapis_slot};
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    const TOKEN: &str = "tajny-token-123";
    const ADRESA: &str = "http://server.test:8096";
    const HESLO_IPTV: &str = "tajne-heslo-iptv";

    /// Skúšobná karta: priečinky oddielov v poradí R420 (druhý FAT32 …, prvý posledný).
    struct Karta {
        oddiely: Vec<PathBuf>,
        /// chyba OS pri otvorení nového miesta (2. oddiel len na čítanie …)
        chyba_noveho: Option<i32>,
    }

    impl Karta {
        fn nova(d: &Path, datovy: bool) -> Karta {
            let mut oddiely = Vec::new();
            if datovy {
                oddiely.push(d.join("oddiel2"));
            }
            oddiely.push(d.join("oddiel1"));
            for o in &oddiely {
                fs::create_dir_all(o).unwrap();
            }
            Karta { oddiely, chyba_noveho: None }
        }
        fn prvy(&self) -> &Path {
            self.oddiely.last().unwrap()
        }
        fn nove(&self, a: &str) -> PathBuf {
            self.oddiely[0].join(PRIECINOK_NASTAVENI).join(a)
        }
    }

    impl KartaNastaveni for Karta {
        fn ma_datovy(&self) -> bool {
            self.oddiely.len() > 1
        }
        fn otvor_nove(&self, a: &str) -> io::Result<Otvorene> {
            if let Some(c) = self.chyba_noveho {
                return Err(io::Error::from_raw_os_error(c));
            }
            Priecinok(self.nove(a)).otvor()
        }
        fn otvor_zalozne(&self, a: &str) -> io::Result<Otvorene> {
            Priecinok(self.prvy().join(a)).otvor()
        }
        fn pre_kazdy_oddiel(&self, f: &mut dyn FnMut(usize, &Path)) -> io::Result<()> {
            for (i, o) in self.oddiely.iter().enumerate() {
                f(i, o);
            }
            Ok(())
        }
    }

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("h76-{meno}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn aktivne(p: &Path) -> Vec<String> {
        mena_aktivnych(p).unwrap()
    }

    fn vsetky(p: &Path) -> Vec<String> {
        let mut v: Vec<String> =
            fs::read_dir(p).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    }

    #[test]
    fn skupina_slotov() {
        assert_eq!(skupina("tokeny-1"), "tokeny");
        assert_eq!(skupina("tokeny-2"), "tokeny");
        assert_eq!(skupina("server-neovereny-1"), "server-neovereny");
        assert_eq!(skupina("APLIKACIA.TXT"), "aplikacia.txt");
        assert_eq!(skupina("MENU-1"), skupina("menu-2"));
        assert!(je_aktivny("tokeny-1") && je_aktivny("IKONA.PNG"));
        assert!(
            !je_aktivny("tokeny-1.presunute")
                && !je_aktivny(".tokeny-1.7.novy")
                && !je_aktivny("._IKONA.PNG")
        );
    }

    #[test]
    fn prechod_stary_na_novy() {
        let d = docasny("prechod");
        let k = Karta::nova(&d, true);
        // S3 a DOMOV na 1. oddiele (pred 2. oddielom), IPTV v koreni 2. oddielu (výber pred H76)
        let s3 = k.prvy().join("S3");
        fs::create_dir_all(&s3).unwrap();
        zapis_slot(&s3, "tokeny", format!("{{\"access\":\"{TOKEN}\"}}").as_bytes()).unwrap();
        zapis_slot(&s3, "tokeny", format!("{{\"access\":\"{TOKEN}-novsi\"}}").as_bytes()).unwrap();
        zapis_slot(&s3, "server", ADRESA.as_bytes()).unwrap();
        fs::write(s3.join("APLIKACIA.TXT"), "meno=Kino\r\n").unwrap();
        fs::write(s3.join("._APLIKACIA.TXT"), "macOS").unwrap();
        let domov = k.prvy().join("DOMOV");
        fs::create_dir_all(&domov).unwrap();
        zapis_slot(&domov, "nastavenia", b"jazyk=sk").unwrap();
        let iptv = k.oddiely[0].join("IPTV");
        fs::create_dir_all(&iptv).unwrap();
        zapis_slot(&iptv, "zdroje", format!("heslo={HESLO_IPTV}").as_bytes()).unwrap();
        let povodne_s3: Vec<(String, Vec<u8>)> =
            aktivne(&s3).into_iter().map(|m| (m.clone(), fs::read(s3.join(&m)).unwrap())).collect();

        let v = presun(&k, &APLIKACIE);
        assert_eq!(v.subory, 6, "{v:?}");
        assert_eq!(v.aplikacie, ["S3", "DOMOV", "IPTV"]);
        assert_eq!((v.ostali, v.vynechane, v.nepremenovane), (0, 0, 0));
        assert!(v.chyby.is_empty(), "{:?}", v.chyby);
        assert_eq!(riadky(&v), ["nastavenia: presunuté na 2. oddiel 6 súborov (S3, DOMOV, IPTV)"]);

        // nové miesto: tie isté bajty, sloty čitateľné (najnovší token)
        for (m, b) in &povodne_s3 {
            assert_eq!(&fs::read(k.nove("S3").join(m)).unwrap(), b, "{m}");
        }
        let t = citaj_slot(&k.nove("S3"), "tokeny").unwrap().unwrap();
        assert!(String::from_utf8(t).unwrap().contains("-novsi"));
        assert_eq!(citaj_slot(&k.nove("DOMOV"), "nastavenia").unwrap().unwrap(), b"jazyk=sk");
        assert!(citaj_slot(&k.nove("IPTV"), "zdroje").unwrap().is_some());
        assert!(!k.nove("S3").join("._APLIKACIA.TXT").exists(), "skryté súbory sa neprenášajú");
        // práva nových súborov 0600
        let prava = fs::metadata(k.nove("S3").join("tokeny-1")).unwrap().permissions().mode() & 0o777;
        assert_eq!(prava, 0o600);
        // staré: nič zmazané, len premenované
        assert!(aktivne(&s3).is_empty() && aktivne(&domov).is_empty() && aktivne(&iptv).is_empty());
        for (m, b) in &povodne_s3 {
            assert_eq!(&fs::read(s3.join(format!("{m}.presunute"))).unwrap(), b);
        }
        assert!(s3.join("._APLIKACIA.TXT").exists());
        // žiadne dočasné súbory
        assert!(vsetky(&k.nove("S3")).iter().all(|m| !m.ends_with(".novy")));

        // druhý beh: nič nové, žiadny riadok; otvorenie ide na nové miesto
        let v2 = presun(&k, &APLIKACIE);
        assert_eq!(v2, Presun::default());
        assert!(riadky(&v2).is_empty());
        let mut log = Vec::new();
        let o = otvor_s(&k, "S3", &mut |r| log.push(r)).unwrap();
        assert_eq!(o.priecinok(), k.nove("S3"));
        assert!(log.is_empty());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn novsie_na_2_oddiele_sa_neprepise() {
        let d = docasny("novsie");
        let k = Karta::nova(&d, true);
        let stary = k.prvy().join("S3");
        fs::create_dir_all(&stary).unwrap();
        zapis_slot(&stary, "tokeny", b"stary-1").unwrap();
        zapis_slot(&stary, "tokeny", b"stary-2").unwrap();
        zapis_slot(&stary, "server", ADRESA.as_bytes()).unwrap();
        // na novom mieste už je len slot 2 tokenov (novší) – slot 1 starého sa k nemu nesmie primiešať
        let nove = k.nove("S3");
        fs::create_dir_all(&nove).unwrap();
        zapis_slot(&nove, "tokeny", b"novy").unwrap();
        fs::rename(nove.join("tokeny-1"), nove.join("tokeny-2")).unwrap();

        let v = presun(&k, &["S3"]);
        assert_eq!((v.subory, v.ostali), (1, 2), "{v:?}");
        assert_eq!(citaj_slot(&nove, "tokeny").unwrap().unwrap(), b"novy");
        assert!(!nove.join("tokeny-1").exists());
        assert_eq!(citaj_slot(&nove, "server").unwrap().unwrap(), ADRESA.as_bytes());
        // ponechané staré ostali aktívne a nezmenené; prenesené premenované
        assert_eq!(aktivne(&stary), ["tokeny-1", "tokeny-2"]);
        assert!(stary.join("server-1.presunute").exists());
        assert_eq!(riadky(&v).len(), 2);
        assert!(riadky(&v)[1].ends_with("– 2 súbory"), "{:?}", riadky(&v));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn zalozna_cesta_bez_2_oddielu() {
        let d = docasny("bez2");
        let k = Karta::nova(&d, false);
        let s3 = k.prvy().join("S3");
        fs::create_dir_all(&s3).unwrap();
        zapis_slot(&s3, "tokeny", TOKEN.as_bytes()).unwrap();

        let v = presun(&k, &APLIKACIE);
        assert_eq!(v, Presun::default(), "bez 2. oddielu sa nič nepresúva");
        assert_eq!(aktivne(&s3), ["tokeny-1"]);
        let mut log = Vec::new();
        let o = otvor_s(&k, "S3", &mut |r| log.push(r)).unwrap();
        assert_eq!(o.priecinok(), s3);
        assert_eq!(citaj_slot(o.priecinok(), "tokeny").unwrap().unwrap(), TOKEN.as_bytes());
        assert_eq!(log, ["nastavenia: karta nemá 2. oddiel – nastavenia aplikácií ostávajú na 1. oddiele"]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn zalozna_cesta_2_oddiel_len_na_citanie() {
        let d = docasny("ro");
        let mut k = Karta::nova(&d, true);
        k.chyba_noveho = Some(30); // EROFS
        let s3 = k.prvy().join("S3");
        fs::create_dir_all(&s3).unwrap();
        zapis_slot(&s3, "tokeny", TOKEN.as_bytes()).unwrap();

        let v = presun(&k, &APLIKACIE);
        assert_eq!(v.subory, 0);
        assert_eq!(v.chyby.len(), 1, "{v:?}");
        assert!(v.chyby[0].starts_with("S3: "));
        assert_eq!(aktivne(&s3), ["tokeny-1"], "starý priečinok ostáva celý");
        let r = riadky(&v);
        assert!(
            r[0].starts_with("nastavenia: presun sa nepodaril – S3: ")
                && r[0].ends_with("staré nastavenia ostávajú")
        );

        let mut log = Vec::new();
        let o = otvor_s(&k, "S3", &mut |r| log.push(r)).unwrap();
        assert_eq!(o.priecinok(), s3);
        assert_eq!(log.len(), 1);
        assert!(log[0].starts_with("nastavenia: 2. oddiel je len na čítanie ("), "{}", log[0]);
        assert!(log[0].ends_with("na 1. oddiele (záložná cesta)"));
        // EACCES (karta chránená proti zápisu) tiež, nepripojiteľný oddiel tiež; iná chyba ide ďalej
        k.chyba_noveho = Some(13);
        assert_eq!(otvor_s(&k, "S3", &mut |_| ()).unwrap().priecinok(), s3);
        k.chyba_noveho = Some(19);
        let mut log = Vec::new();
        assert_eq!(otvor_s(&k, "S3", &mut |r| log.push(r)).unwrap().priecinok(), s3);
        assert!(log[0].contains("sa nedá pripojiť"));
        k.chyba_noveho = Some(5); // EIO
        assert_eq!(otvor_s(&k, "S3", &mut |_| ()).unwrap_err().raw_os_error(), Some(5));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn chyba_zapisu_nenecha_polovicu() {
        let d = docasny("polovica");
        let k = Karta::nova(&d, true);
        let stary = k.prvy().join("IPTV");
        fs::create_dir_all(&stary).unwrap();
        zapis_slot(&stary, "stav", b"oblubene").unwrap();
        zapis_slot(&stary, "zdroje", HESLO_IPTV.as_bytes()).unwrap();
        // na novom mieste priečinok s menom druhého súboru – premenovanie naň zlyhá
        fs::create_dir_all(k.nove("IPTV").join("zdroje-1")).unwrap();

        let v = presun(&k, &["IPTV"]);
        assert_eq!(v.subory, 0, "{v:?}");
        assert_eq!(v.chyby.len(), 1);
        assert!(!k.nove("IPTV").join("stav-1").exists(), "kópia prvého súboru sa odstránila");
        assert_eq!(aktivne(&stary), ["stav-1", "zdroje-1"], "starý priečinok celý");
        assert!(vsetky(&k.nove("IPTV")).iter().all(|m| !m.ends_with(".novy")));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn atomicky_zapis() {
        let d = docasny("atom");
        zapis_atomicky(&d, "nastavenia-1", b"prvy").unwrap();
        assert_eq!(fs::read(d.join("nastavenia-1")).unwrap(), b"prvy");
        assert_eq!(fs::metadata(d.join("nastavenia-1")).unwrap().permissions().mode() & 0o777, 0o600);
        zapis_atomicky(&d, "nastavenia-1", b"druhy, dlhsi obsah").unwrap();
        assert_eq!(fs::read(d.join("nastavenia-1")).unwrap(), b"druhy, dlhsi obsah");
        assert_eq!(vsetky(&d), ["nastavenia-1"], "žiadny dočasný súbor");
        // zlyhaný zápis (cieľ je priečinok): pôvodné ostane, dočasný sa zmaže
        fs::create_dir(d.join("cielovy")).unwrap();
        assert!(zapis_atomicky(&d, "cielovy", b"x").is_err());
        assert!(d.join("cielovy").is_dir());
        assert_eq!(vsetky(&d), ["cielovy", "nastavenia-1"]);
        // priečinok neexistuje → chyba, nič nevznikne
        assert!(zapis_atomicky(&d.join("nie"), "a", b"x").is_err());
        assert!(!d.join("nie").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn ziadne_tokeny_v_denniku() {
        let d = docasny("dennik");
        let mut k = Karta::nova(&d, true);
        for (a, slot, obsah) in [
            ("S3", "tokeny", TOKEN),
            ("S3", "server", ADRESA),
            ("SLEDOVANIE", "nastavenie", TOKEN),
            ("IPTV", "zdroje", HESLO_IPTV),
        ] {
            let p = k.prvy().join(a);
            fs::create_dir_all(&p).unwrap();
            zapis_slot(&p, slot, obsah.as_bytes()).unwrap();
        }
        // podpriečinok ostane (riadok o vynechaných – bez mena)
        fs::create_dir_all(k.prvy().join("S3").join(TOKEN)).unwrap();
        let mut riadky_dennika = riadky(&presun(&k, &APLIKACIE));
        // aj s chybou: SLEDOVANIE ešte raz (už presunuté) – a záložná cesta
        k.chyba_noveho = Some(30);
        let p = k.prvy().join("DOPLNKY");
        fs::create_dir_all(&p).unwrap();
        zapis_slot(&p, "zbierka", format!("https://doplnok.test/{TOKEN}/manifest.json").as_bytes()).unwrap();
        riadky_dennika.extend(riadky(&presun(&k, &APLIKACIE)));
        let _ = otvor_s(&k, "DOPLNKY", &mut |r| riadky_dennika.push(r));
        assert!(riadky_dennika.len() >= 4, "{riadky_dennika:?}");
        for r in &riadky_dennika {
            for tajne in
                [TOKEN, "tajny", ADRESA, "server.test", HESLO_IPTV, "doplnok.test", "tokeny", "zdroje"]
            {
                assert!(!r.contains(tajne), "v denníku je „{tajne}“: {r}");
            }
            assert!(r.starts_with("nastavenia: "));
        }
        let _ = fs::remove_dir_all(&d);
    }
}

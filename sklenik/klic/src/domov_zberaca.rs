//! **H162 (9. 12. 2026) – meno a ikona dlaždíc S3 a S2 na Domove zo zberača** (vlastník 9. 12. 14:42–14:43: „raz
//! pre všetky krabičky“ v priečinku meraní na PC – `MERANIA\_domov\S3|S2\APLIKACIA.TXT`, `IKONA.PNG|JPG|JPEG`).
//! Balík, limity a odtlačok BLAKE3 sú v KORENIACH ([`sklenik_korene::domov`]); zberač ho dáva krabičkám
//! (server, alebo PC, keď server nebeží).
//!
//! ```text
//! zberač ──(domov, odtlacok_domova=<čo mám>)── proces 1 ──▶ /run/sklenik/domov/balik, odtlacok (pamäť, 0600)
//!                                                   │ riadok DOMOV_ZBERAC na štandardný vstup Domova (existujúca rúra)
//!                                                   ▼
//!                      Domov (`klic --tv`): /run → karta DOMOV/zberac-1|2 (dva sloty) → dlaždice sa prekreslia
//! ```
//!
//! - **Proces 1** ([`po_odpovedi_zberaca`]): **žiadne nové prebúdzanie** – po odpovedi zberača na existujúcu otázku
//!   (krabička sa ho pýta každú minútu, keď je nečinná – ponuka aktualizácie, R264) sa najviac raz za
//!   [`OTAZKA_KAZDYCH`] (2 min) spýta jednou krátkou správou so svojím odtlačkom. Zberač odpovie prázdnou správou
//!   (bez zmeny) alebo celým balíkom (overeným kľúčom domácnosti ako ostatná komunikácia); krabička overí limity
//!   ([`kd::Balik::z_bajtov`]) a zapíše ho do `/run` (na kartu nepíše – kartu pripája proces TV, rovnaký bod ako `S3/`,
//!   `DOMOV/`, `SLEDOVANIE/`). Hlavná slučka potom pošle Domovu riadok [`RIADOK_DOMOVU`]. Starší zberač žiadosť
//!   nepozná (odpoveď bez značky) → nič sa nemení, ďalšia otázka o [`OTAZKA_STARY_ZBERAC`].
//! - **Domov** ([`pri_starte`], [`prevezmi`]): pri štarte prečíta balík z karty (`DOMOV/zberac-1`, `-2` – dva sloty
//!   s poradovým číslom a odtlačkom BLAKE3, [`kd::zapis_pamat`] / [`kd::citaj_pamat`] spoločné so Zapisovačom:
//!   výpadok napájania počas zápisu nechá predošlý balík celý; H76: `ORCHIDEA/NASTAVENIA/DOMOV/` na 2. oddiele karty,
//!   inak `DOMOV/` na 1.; X96 = USB kľúč, vnútorná pamäť nikdy). Novší v `/run` uloží
//!   na kartu. Po riadku [`RIADOK_DOMOVU`] (bez nového časovača) to isté počas behu – dlaždice sa prekreslia bez
//!   reštartu. Odtlačok karty dá do `/run`, aby sa proces 1 po štarte pýtal s ním (balík sa nesťahuje znova).
//! - **Prednosť po poliach** ([`zluc`]) – meno a ikona zvlášť: zdieľaný priečinok `_domov` (zberač) > karta `S3/…`
//!   (len S3) > automaticky z balíka .deb (len S2) > meno a ikona z katalógu („Server médií“, „Doplnok“). Prázdny
//!   balík („nič“) = platí karta a balík .deb. Dlaždica S2 je ako doteraz len s hybridom a balíkom na karte.
//! - **Súkromie:** meno ani ikona nikdy do záznamu ani zberaču – riadky len „domov zo zberača: S3 meno áno, ikona
//!   256×256 · S2 nič · odtlačok 1a2b3c4d“, „odmietnuté – ikona > 1 MiB“; `Debug` typov bez obsahu.
//! - **Chladný systém:** jedna krátka správa najviac raz za 2 min pri spojení, ktoré už beží; ikona sa dekóduje raz
//!   pri zmene (`Domov::nastav_dlazdicu`), Domov nemá časovač navyše.

use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sklenik_korene::domov as kd;
use sklenik_korene::zber::Sprava;

use crate::s3::MiestoS3;

/// Riadok správcu systému pre Domov: v `/run` je nový balík od zberača.
pub const RIADOK_DOMOVU: &str = "DOMOV_ZBERAC";
/// Balík prijatý od zberača – proces 1 ho zapíše, Domov prečíta (v pamäti, len root).
pub const PRIJATE: &str = "/run/sklenik/domov";
const SUBOR_BALIKA: &str = "balik";
const SUBOR_ODTLACKU: &str = "odtlacok";
/// Ako často sa proces 1 pýta zberača (zmena na PC sa na Domove ukáže najneskôr približne za tento čas + minúta).
pub const OTAZKA_KAZDYCH: Duration = Duration::from_secs(120);
/// Po chybe siete, zberača alebo odmietnutom balíku.
const OTAZKA_PO_CHYBE: Duration = Duration::from_secs(5 * 60);
/// Starší zberač žiadosť nepozná.
pub const OTAZKA_STARY_ZBERAC: Duration = Duration::from_secs(10 * 60);

// ---------------------------------------------------------------------------------------------------------------
// Dlaždice pre Domov a prednosť polí
// ---------------------------------------------------------------------------------------------------------------

/// Meno a ikona jednej dlaždice zo zberača. `Debug` bez obsahu.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Pole {
    pub meno: Option<String>,
    /// bajty PNG alebo JPEG (dekóduje ich Domov)
    pub ikona: Option<Vec<u8>>,
}

impl std::fmt::Debug for Pole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pole(meno {}, ikona {})", self.meno.is_some(), self.ikona.is_some())
    }
}

/// Dlaždice S2 a S3 zo zberača.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DlazdiceZberaca {
    pub s2: Pole,
    pub s3: Pole,
}

impl DlazdiceZberaca {
    pub fn z_baliku(b: &kd::Balik) -> DlazdiceZberaca {
        let pole = |p: &kd::Polozka| Pole { meno: p.meno(), ikona: p.ikona().map(<[u8]>::to_vec) };
        DlazdiceZberaca { s2: pole(&b.s2), s3: pole(&b.s3) }
    }
}

/// **Prednosť po poliach:** meno a ikona zo zberača, inak nižší zdroj (karta `S3/…` alebo balík .deb); `None` = meno
/// a ikona z katalógu Domova.
pub fn zluc(
    zberac: Option<&Pole>,
    meno: Option<&str>,
    ikona: Option<&[u8]>,
) -> (Option<String>, Option<Vec<u8>>) {
    (
        zberac.and_then(|z| z.meno.clone()).or_else(|| meno.map(str::to_string)),
        zberac.and_then(|z| z.ikona.clone()).or_else(|| ikona.map(<[u8]>::to_vec)),
    )
}

// ---------------------------------------------------------------------------------------------------------------
// Proces 1: otázka zberača
// ---------------------------------------------------------------------------------------------------------------

fn zapis_atomicky(p: &Path, d: &[u8]) -> io::Result<()> {
    let novy = p.with_extension("novy");
    let _ = std::fs::remove_file(&novy);
    let r =
        std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&novy).and_then(|mut f| {
            f.write_all(d)?;
            f.sync_all()
        });
    if let Err(e) = r.and_then(|_| std::fs::rename(&novy, p)) {
        let _ = std::fs::remove_file(&novy);
        return Err(e);
    }
    Ok(())
}

/// Zapíše prijatý balík do `prijate` (priečinok 0700, súbory 0600, premenovanie – v pamäti atomické): najprv balík,
/// potom odtlačok.
pub fn zapis_prijate(prijate: &Path, zapis: &[u8]) -> io::Result<()> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(prijate)?;
    zapis_atomicky(&prijate.join(SUBOR_BALIKA), zapis)?;
    zapis_atomicky(&prijate.join(SUBOR_ODTLACKU), kd::odtlacok(zapis).as_bytes())
}

/// Odtlačok balíka, ktorý krabička má (`prijate/odtlacok`); nič = prázdny.
pub fn mam(prijate: &Path) -> String {
    std::fs::read_to_string(prijate.join(SUBOR_ODTLACKU))
        .map(|t| t.trim().to_string())
        .ok()
        .filter(|t| t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit()))
        .unwrap_or_default()
}

/// Výsledok jednej otázky: čas do ďalšej, riadok záznamu (bez mena a ikony), nový balík v `/run`.
#[derive(Debug, PartialEq, Eq)]
pub struct Otazka {
    pub dalej: Duration,
    pub riadok: Option<String>,
    pub novy: bool,
}

/// Jedna otázka zberača (čistá logika – v prevádzke `poziadaj` = [`crate::zber::poziadaj`]).
pub fn opytaj_sa_zberaca(
    poziadaj: &mut dyn FnMut(Sprava) -> Result<Vec<u8>, String>,
    identita: Sprava,
    prijate: &Path,
) -> Otazka {
    let ma = mam(prijate);
    let r = poziadaj(identita.s("ziadost", kd::ZIADOST).s(kd::POLE_ODTLACKU, &ma));
    let (dalej, riadok, novy) = match r {
        Ok(b) => match kd::rozober_odpoved(&b) {
            Ok(kd::Odpoved::BezZmeny) => (OTAZKA_KAZDYCH, None, false),
            Ok(kd::Odpoved::Novy(b, zapis)) => {
                let o = kd::odtlacok(&zapis);
                if o == ma {
                    (OTAZKA_KAZDYCH, None, false)
                } else {
                    match zapis_prijate(prijate, &zapis) {
                        Ok(()) => (
                            OTAZKA_KAZDYCH,
                            Some(format!("domov zo zberača: {} · odtlačok {}", b.popis(), kd::kratky(&o))),
                            true,
                        ),
                        Err(e) => (
                            OTAZKA_PO_CHYBE,
                            Some(format!("domov zo zberača: balík sa nedá odovzdať Domovu ({:?})", e.kind())),
                            false,
                        ),
                    }
                }
            }
            Err(e) => (OTAZKA_PO_CHYBE, Some(format!("domov zo zberača: odmietnuté – {e}")), false),
        },
        // starší zberač žiadosť nepozná (odpovie textom bez značky) – nič sa nemení
        Err(e) if e.contains(sklenik_korene::zber::BEZ_ZNACKY) => (OTAZKA_STARY_ZBERAC, None, false),
        Err(_) => (OTAZKA_PO_CHYBE, None, false),
    };
    Otazka { dalej, riadok, novy }
}

/// Čas ďalšej otázky procesu 1, či otázka práve beží, nový balík pre Domov a posledný riadok záznamu (rovnaký
/// riadok – napr. odmietnutý balík – sa neopakuje).
static DALSIA_OTAZKA: Mutex<Option<Instant>> = Mutex::new(None);
static OTAZKA_BEZI: AtomicBool = AtomicBool::new(false);
static NOVY_BALIK: AtomicBool = AtomicBool::new(false);
static POSLEDNY_RIADOK: Mutex<String> = Mutex::new(String::new());

/// Proces 1: zberač odpovedal „ok“ (volá vlákno zberača) – ak je čas, spýta sa na balík vo vlastnom vlákne
/// s najnižšou prioritou (sieť je práve zobudená, nič navyše sa nebudí).
pub fn po_odpovedi_zberaca() {
    if DALSIA_OTAZKA.lock().is_ok_and(|d| d.is_some_and(|t| Instant::now() < t))
        || OTAZKA_BEZI.swap(true, Ordering::SeqCst)
    {
        return;
    }
    let vlakno = std::thread::Builder::new().name("domov-zberac".into()).spawn(|| {
        let _ = crate::sys::nizka_priorita();
        let o =
            opytaj_sa_zberaca(&mut crate::zber::poziadaj, crate::zber::identita_spravy(), Path::new(PRIJATE));
        if let Ok(mut d) = DALSIA_OTAZKA.lock() {
            *d = Some(Instant::now() + o.dalej);
        }
        if o.novy {
            NOVY_BALIK.store(true, Ordering::SeqCst);
        }
        if let Some(t) = o.riadok {
            let opakuje =
                POSLEDNY_RIADOK.lock().is_ok_and(|mut p| std::mem::replace(&mut *p, t.clone()) == t);
            if o.novy || !opakuje {
                crate::linux::hlas(&t);
                crate::zber::hlasenie(&t);
            }
        }
        OTAZKA_BEZI.store(false, Ordering::SeqCst);
    });
    if vlakno.is_err() {
        OTAZKA_BEZI.store(false, Ordering::SeqCst);
    }
}

/// Hlavná slučka procesu 1: prišiel nový balík (raz) – pošle Domovu [`RIADOK_DOMOVU`]; Domov, ktorý nebeží, si ho
/// prečíta pri štarte.
pub fn vezmi_novy() -> bool {
    NOVY_BALIK.swap(false, Ordering::SeqCst)
}

// ---------------------------------------------------------------------------------------------------------------
// Domov: karta a /run
// ---------------------------------------------------------------------------------------------------------------

/// Balík z `/run` (overený); nič alebo neplatný → `None`.
fn z_pamate(prijate: &Path) -> Option<(kd::Balik, Vec<u8>)> {
    let mut d = Vec::new();
    use std::io::Read;
    std::fs::File::open(prijate.join(SUBOR_BALIKA))
        .ok()?
        .take(kd::NAJVIAC_BALIK as u64 + 1)
        .read_to_end(&mut d)
        .ok()?;
    kd::Balik::z_bajtov(&d).ok().map(|b| (b, d))
}

/// Balík na karte (`DOMOV/zberac-1|2` – [`kd::citaj_pamat`], spoločné so Zapisovačom); nič alebo oba sloty
/// poškodené → `Ok(None)`.
pub fn z_karty(m: &impl MiestoS3) -> io::Result<Option<(kd::Balik, Vec<u8>)>> {
    let o = m.otvor()?;
    Ok(kd::citaj_pamat(o.priecinok()))
}

/// Uloží balík na kartu ([`kd::zapis_pamat`] – starší slot, `fsync`: výpadok nechá predošlý celý).
pub fn na_kartu(m: &impl MiestoS3, b: &kd::Balik) -> io::Result<()> {
    let o = m.otvor()?;
    kd::zapis_pamat(o.priecinok(), b)
}

/// **H206:** text pravidiel tematických zoznamov S3 zo zberača – `Debug` bez obsahu (mená zoznamov vlastníka).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct TextTematickych(pub String);

impl std::fmt::Debug for TextTematickych {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TextTematickych({} B)", self.0.len())
    }
}

/// Čo Domov ukáže: dlaždice zo zberača (`None` = nič, platí karta a balík .deb), odtlačok a riadky záznamu.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Nacitane {
    pub dlazdice: Option<DlazdiceZberaca>,
    /// **H206:** pravidlá tematických zoznamov S3 (`_domov\TEMATICKE-ZOZNAMY.TXT`); `None` = súbor nie je
    pub tematicke: Option<TextTematickych>,
    pub odtlacok: String,
    pub riadky: Vec<String>,
}

/// **Štart Domova:** balík z karty; novší v `/run` (proces 1 ho prijal, kým Domov nebežal) sa uloží na kartu a platí.
/// Keď v `/run` nič nie je, odtlačok karty ide do `/run` – proces 1 sa potom pýta s ním.
pub fn pri_starte(karta: Option<&impl MiestoS3>, prijate: &Path) -> Nacitane {
    let mut n = Nacitane::default();
    let na_karte = match karta.map(z_karty) {
        Some(Ok(k)) => k,
        Some(Err(e)) => {
            n.riadky.push(format!("domov zo zberača: karta sa nedá prečítať ({:?})", e.kind()));
            None
        }
        None => None,
    };
    let odtlacok_karty = na_karte.as_ref().map(|(_, z)| kd::odtlacok(z));
    // balík v `/run` s iným odtlačkom než na karte (alebo karta bez balíka) – novší od zberača
    let v_pamati = z_pamate(prijate).filter(|(_, z)| Some(kd::odtlacok(z)) != odtlacok_karty);
    if let Some((b, z)) = v_pamati {
        uloz_a_pouzi(&mut n, karta, b, &z);
    } else if let Some((b, z)) = na_karte {
        n.odtlacok = kd::odtlacok(&z);
        if mam(prijate).is_empty() {
            let _ = std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(prijate)
                .and_then(|_| zapis_atomicky(&prijate.join(SUBOR_ODTLACKU), n.odtlacok.as_bytes()));
        }
        n.riadky.push(format!(
            "domov zo zberača (karta): {} · odtlačok {}",
            b.popis(),
            kd::kratky(&n.odtlacok)
        ));
        n.dlazdice = (!b.prazdny()).then(|| DlazdiceZberaca::z_baliku(&b));
        n.tematicke = b.tematicke.map(TextTematickych);
    }
    n
}

fn uloz_a_pouzi(n: &mut Nacitane, karta: Option<&impl MiestoS3>, b: kd::Balik, zapis: &[u8]) {
    n.odtlacok = kd::odtlacok(zapis);
    let kde = match karta.map(|k| na_kartu(k, &b)) {
        Some(Ok(())) => "uložené na kartu".to_string(),
        Some(Err(e)) => format!("karta sa nedá zapísať ({:?}) – len do vypnutia", e.kind()),
        None => "karta nie je – len do vypnutia".into(),
    };
    n.riadky.push(format!("domov zo zberača: {} · odtlačok {} · {kde}", b.popis(), kd::kratky(&n.odtlacok)));
    n.dlazdice = (!b.prazdny()).then(|| DlazdiceZberaca::z_baliku(&b));
    n.tematicke = b.tematicke.map(TextTematickych);
}

/// **Počas behu Domova** (riadok [`RIADOK_DOMOVU`]): balík z `/run`, ak sa líši od `posledny` (odtlačok, ktorý Domov
/// ukazuje), sa uloží na kartu a vráti; inak `None` (bez zmeny).
pub fn prevezmi(karta: Option<&impl MiestoS3>, prijate: &Path, posledny: &str) -> Option<Nacitane> {
    let (b, z) = z_pamate(prijate)?;
    if kd::odtlacok(&z) == posledny {
        return None;
    }
    let mut n = Nacitane::default();
    uloz_a_pouzi(&mut n, karta, b, &z);
    Some(n)
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::s3::Priecinok;

    fn docasny(meno: &str) -> std::path::PathBuf {
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = std::env::temp_dir().join(format!("orchidea-domov-zberaca-{meno}-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn png(s: u32, v: u32) -> Vec<u8> {
        let mut d = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
        d.extend_from_slice(b"IHDR");
        d.extend_from_slice(&s.to_be_bytes());
        d.extend_from_slice(&v.to_be_bytes());
        d.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        d
    }

    fn balik(meno: &str) -> kd::Balik {
        let mut b = kd::Balik::default();
        b.s3.text = Some(format!("\u{feff}# poznámka\r\nmeno={meno}\r\n"));
        b.s3.ikona = Some((kd::DruhIkony::Png, png(96, 64)));
        b
    }

    #[test]
    fn prednost_po_poliach() {
        let z = Pole { meno: Some("Kino".into()), ikona: None };
        // meno zo zberača, ikona z karty
        assert_eq!(zluc(Some(&z), Some("Karta"), Some(b"ik")), (Some("Kino".into()), Some(b"ik".to_vec())));
        let z = Pole { meno: None, ikona: Some(b"zb".to_vec()) };
        assert_eq!(zluc(Some(&z), Some("Karta"), None), (Some("Karta".into()), Some(b"zb".to_vec())));
        // nič zo zberača → nižší zdroj, potom katalóg
        assert_eq!(zluc(None, Some("Balík"), None), (Some("Balík".into()), None));
        assert_eq!(zluc(Some(&Pole::default()), None, None), (None, None));
        assert!(!format!("{:?}", Pole { meno: Some("Kino".into()), ikona: None }).contains("Kino"));
    }

    /// Otázka zberača: nový balík do `/run`, rovnaký odtlačok bez zmeny, starý zberač (odpoveď bez značky) nič
    /// nemení, poškodený balík sa odmietne a `/run` ostane.
    #[test]
    fn otazka_zberaca_novy_bez_zmeny_stary_odmietnuty() {
        let run = docasny("run");
        let b = balik("Kino");
        let zapis = b.do_bajtov();
        let mut posledna = Sprava::nova();
        let mut zberac = |s: Sprava| {
            let ma = s.pole(kd::POLE_ODTLACKU).unwrap_or("").to_string();
            posledna = s;
            Ok(if ma == kd::odtlacok(&zapis) { Vec::new() } else { zapis.clone() })
        };
        let o = opytaj_sa_zberaca(&mut zberac, Sprava::nova().s("meno", "x96"), &run);
        assert!(o.novy && o.dalej == OTAZKA_KAZDYCH);
        let r = o.riadok.unwrap();
        assert!(r.starts_with("domov zo zberača: S2 nič · S3 meno áno, ikona 96×64 · odtlačok "), "{r}");
        assert!(!r.contains("Kino"));
        assert_eq!(mam(&run), b.odtlacok());
        let o = opytaj_sa_zberaca(&mut zberac, Sprava::nova(), &run);
        assert_eq!(o, Otazka { dalej: OTAZKA_KAZDYCH, riadok: None, novy: false });
        assert_eq!(posledna.pole("ziadost"), Some(kd::ZIADOST));
        // starý zberač
        let mut stary = |_: Sprava| -> Result<Vec<u8>, String> {
            Err(format!("zberač: {}", sklenik_korene::zber::BEZ_ZNACKY))
        };
        let o = opytaj_sa_zberaca(&mut stary, Sprava::nova(), &run);
        assert_eq!(o, Otazka { dalej: OTAZKA_STARY_ZBERAC, riadok: None, novy: false });
        // priveľká ikona – odmietnuté, /run ostáva
        let mut velka = png(1, 1);
        velka.resize(kd::NAJVIAC_IKONA + 1, 0);
        let mut zly = kd::Balik::default();
        zly.s3.ikona = Some((kd::DruhIkony::Png, velka));
        let zly = zly.do_bajtov();
        let o = opytaj_sa_zberaca(&mut |_| Ok(zly.clone()), Sprava::nova(), &run);
        assert_eq!(o.riadok.as_deref(), Some("domov zo zberača: odmietnuté – ikona > 1 MiB"));
        assert!(!o.novy);
        assert_eq!(mam(&run), b.odtlacok());
        let _ = std::fs::remove_dir_all(&run);
    }

    /// Domov: štart bez ničoho; nový balík z `/run` na kartu; výpadok uprostred zápisu nechá predošlý celý; ďalší
    /// štart z karty; prázdny balík („nič“) = žiadne dlaždice zo zberača.
    #[test]
    fn domov_karta_run_a_vypadok() {
        let (k, run) = (docasny("karta"), docasny("run2"));
        let karta = Priecinok(k.clone());
        assert_eq!(pri_starte(Some(&karta), &run), Nacitane::default());
        // proces 1 prijal balík, Domov ho prevezme počas behu
        let b1 = balik("Kino");
        zapis_prijate(&run, &b1.do_bajtov()).unwrap();
        let n = prevezmi(Some(&karta), &run, "").unwrap();
        assert_eq!(n.dlazdice.as_ref().unwrap().s3.meno.as_deref(), Some("Kino"));
        assert!(n.riadky[0].ends_with("uložené na kartu"), "{:?}", n.riadky);
        assert!(prevezmi(Some(&karta), &run, &n.odtlacok).is_none(), "bez zmeny");
        // druhý balík; výpadok uprostred zápisu tretieho (starší slot polovičatý) → druhý celý
        let b2 = balik("Moja aplikácia");
        zapis_prijate(&run, &b2.do_bajtov()).unwrap();
        prevezmi(Some(&karta), &run, &n.odtlacok).unwrap();
        let s1 = std::fs::read(k.join("zberac-1")).unwrap();
        std::fs::write(k.join("zberac-1"), &s1[..s1.len() / 3]).unwrap();
        let _ = std::fs::remove_dir_all(&run);
        let n = pri_starte(Some(&karta), &run);
        assert_eq!(n.dlazdice.unwrap().s3.meno.as_deref(), Some("Moja aplikácia"));
        assert_eq!(mam(&run), b2.odtlacok(), "odtlačok karty pre proces 1");
        // vlastník vyprázdnil _domov → „nič“
        zapis_prijate(&run, &kd::Balik::default().do_bajtov()).unwrap();
        let n = pri_starte(Some(&karta), &run);
        assert!(n.dlazdice.is_none());
        assert!(n.riadky[0].contains("nič"), "{:?}", n.riadky);
        let _ = std::fs::remove_dir_all(&k);
        let _ = std::fs::remove_dir_all(&run);
    }
}

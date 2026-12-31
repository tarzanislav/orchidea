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
//!   balík („nič“) = platí karta a balík .deb. **H242:** dlaždica S2 je na Domove s hybridom a balíkom na karte, ale aj
//!   keď je S2 len nastavené v `_domov/S2` (meno alebo ikona) – bez aplikácie na karte OK ukáže oznam, čo treba
//!   urobiť (`tv_obrazovka/dlazdica_s2.rs`).
//! - **Súkromie:** meno ani ikona nikdy do záznamu ani zberaču – riadky len „domov zo zberača: S3 meno áno, ikona
//!   256×256 · S2 nič · odtlačok 1a2b3c4d“, „odmietnuté – ikona > 1 MiB“; `Debug` typov bez obsahu.
//! - **Chladný systém:** jedna krátka správa najviac raz za 2 min pri spojení, ktoré už beží; ikona sa dekóduje raz
//!   pri zmene (`Domov::nastav_dlazdicu`), Domov nemá časovač navyše.
//! - **H206 – pravidlá tematických zoznamov S3** (`_domov\TEMATICKE-ZOZNAMY.TXT`) idú **samostatnou cestou** vedľa
//!   balíka (rozhodnutie A po kontrole H210 D1 – balík `_domov` ostáva bajt po bajte ako pred H206): proces 1 sa
//!   v tom istom vlákne a rovnakom rytme pýta aj na ne ([`opytaj_sa_na_tematicke`], `ziadost=tematicke`, vlastný
//!   odtlačok), prijaté dá do [`PRIJATE_TEMATICKE`]; Domov ich uloží na kartu do vlastných slotov `DOMOV/tematicke-1|2`
//!   ([`tematicke_pri_starte`], [`prevezmi_tematicke`]) a odovzdá relácii S3. Starý zberač žiadosť nepozná → ďalšia
//!   otázka o 10 min, zabudované pravidlá. Do záznamu len veľkosť a odtlačok.
//! - **H337 – miesto domácnosti pre počasie Domova** (`MERANIA\_poloha.txt`, [`sklenik_korene::poloha`]) tiež
//!   samostatnou cestou: proces 1 TV krabičky sa v tom istom vlákne a rytme pýta ([`opytaj_sa_na_polohu`],
//!   `ziadost=poloha`, vlastný odtlačok), prijaté dá do [`PRIJATE_POLOHA`] a Domovu pošle ten istý riadok
//!   [`RIADOK_DOMOVU`]. Domov ho uloží ako voľbu počasia podľa pravidla [`crate::pocasie_domova::pouzit_domacnost`]
//!   (na kartu zapisuje len proces TV). Obec ani súradnice nikdy do záznamu – len „miesto domácnosti áno/bez“
//!   a odtlačok.

use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sklenik_korene::domov as kd;
use sklenik_korene::poloha as kp;
use sklenik_korene::tematicke as kt;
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

/// **Ikona Kinovne priamo v programe** (vlastník 22. 12. povolil názov aj ikonu, 31. 12. 9:18 „napevno“): dlaždica ju má
/// aj vtedy, keď sa karta pri štarte neprečíta. Zdroj a licencia MIT: `cudzie/kinovna/ZDROJE.txt`.
pub const IKONA_KINOVNA: &[u8] = include_bytes!("../../../cudzie/kinovna/icon-256.png");
/// Text licencie ikony (MIT ho žiada priložiť ku každej kópii).
pub const LICENCIA_IKONY_KINOVNA: &str = include_str!("../../../cudzie/kinovna/LICENSE");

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
/// H206: čas ďalšej otázky na pravidlá tematických zoznamov a posledný riadok záznamu.
static DALSIA_TEMATICKYCH: Mutex<Option<Instant>> = Mutex::new(None);
static POSLEDNY_RIADOK_TEMATICKYCH: Mutex<String> = Mutex::new(String::new());
/// **H337:** čas ďalšej otázky na miesto domácnosti (počasie Domova) a posledný riadok záznamu.
static DALSIA_POLOHA: Mutex<Option<Instant>> = Mutex::new(None);
static POSLEDNY_RIADOK_POLOHY: Mutex<String> = Mutex::new(String::new());
/// H212: čas ďalšieho odoslania balíka verejných zoznamov a posledný riadok záznamu.
static DALSIE_VEREJNE: Mutex<Option<Instant>> = Mutex::new(None);
static POSLEDNY_RIADOK_VEREJNYCH: Mutex<String> = Mutex::new(String::new());
/// H217: čas ďalšej žiadosti o krajiny pôvodu a posledný riadok záznamu.
static DALSIE_KRAJINY: Mutex<Option<Instant>> = Mutex::new(None);
static POSLEDNY_RIADOK_KRAJIN: Mutex<String> = Mutex::new(String::new());
/// **H252:** čas ďalšej výmeny spoločnej pamäte označení S3 a posledný riadok záznamu.
static DALSIE_OZNACENIA: Mutex<Option<Instant>> = Mutex::new(None);
static POSLEDNY_RIADOK_OZNACENI: Mutex<String> = Mutex::new(String::new());
/// **H252:** čas ďalšej žiadosti o obrázok šetriča zo servera zberača a posledný riadok záznamu.
static DALSI_OBRAZOK: Mutex<Option<Instant>> = Mutex::new(None);
static POSLEDNY_RIADOK_OBRAZKA: Mutex<String> = Mutex::new(String::new());
/// **H254:** súhrn výmen označení od posledného riadku (čas riadku, poslané, prijaté).
static SUHRN_OZNACENI: Mutex<(Option<Instant>, usize, usize)> = Mutex::new((None, 0, 0));
/// **H306:** čas ďalšej otázky na pokyn pre Hýfu (HYFA.TXT, koordinácia filmov, merania internetu) a posledný riadok.
static DALSIA_HYFA: Mutex<Option<Instant>> = Mutex::new(None);
static POSLEDNY_RIADOK_HYFY: Mutex<String> = Mutex::new(String::new());
static OTAZKA_BEZI: AtomicBool = AtomicBool::new(false);
static NOVY_BALIK: AtomicBool = AtomicBool::new(false);
static POSLEDNY_RIADOK: Mutex<String> = Mutex::new(String::new());

/// **H334:** zmena režimu Hýfy – pokyn zberača pri najbližšej odpovedi (nie až o 2 min): plná Hýfa sa tak hneď
/// zaradí do koordinácie filmov (dovtedy má od zberača `smie_film=nie`).
pub fn pytaj_sa_hned_na_hyfu() {
    *crate::posledna_sanca::zamkni(&DALSIA_HYFA) = None;
}

/// Proces 1: zberač odpovedal „ok“ (volá vlákno zberača) – ak je čas, spýta sa na balík vo vlastnom vlákne
/// s najnižšou prioritou (sieť je práve zobudená, nič navyše sa nebudí).
pub fn po_odpovedi_zberaca() {
    let teraz = Instant::now();
    let je_cas = |m: &Mutex<Option<Instant>>| !crate::posledna_sanca::zamkni(m).is_some_and(|t| teraz < t);
    // H206: pravidlá tematických zoznamov vlastným rytmom (starý zberač – o 10 min), ten istý vlákno a spojenie
    let (domov, tematicke) = (je_cas(&DALSIA_OTAZKA), je_cas(&DALSIA_TEMATICKYCH));
    // H212: balík verejných zoznamov od Domova (len krabička vlastníka) – jeden `stat` v pamäti
    let verejne = je_cas(&DALSIE_VEREJNE)
        && Path::new(crate::s3_verejne::PRIECINOK_BALIKA).join(crate::s3_verejne::SUBOR_BALIKA).exists();
    // H217: žiadosť o krajiny pôvodu od vlákna S3 (len čísla titulov) – jeden `stat` v pamäti
    let krajiny = je_cas(&DALSIE_KRAJINY)
        && Path::new(crate::s3_krajiny::PRIECINOK_RUN).join(crate::s3_krajiny::SUBOR_ZIADOSTI).exists();
    // H252: výmena spoločnej pamäte označení S3 (výsledky detailov krabičiek s tým istým serverom S3)
    let oznacenia = je_cas(&DALSIE_OZNACENIA)
        && Path::new(crate::s3_krajiny::PRIECINOK_RUN).join(crate::s3_krajiny::SUBOR_OZNACENI).exists();
    // H252: obrázok šetriča zo servera zberača pre službu fotiek procesu TV
    let obrazok = je_cas(&DALSI_OBRAZOK)
        && Path::new(crate::setric_fotky_commons::PRIECINOK_RUN)
            .join(crate::setric_fotky_commons::SUBOR_ZIADOSTI)
            .exists();
    // H306: pokyn pre Hýfu – rovnaký rytmus 2 min (vlastník: „do 10 min“). H334: pýta sa každá TV krabička, aj bez
    // Hýfy – pokyn nesie režim Hýfy na diaľku (`hyfa_krabicky=`) a zberač tak pozná aj filmy človeka na nej
    let hyfa = je_cas(&DALSIA_HYFA) && crate::hyfa::KRABICKA_TV.load(Ordering::Relaxed);
    // H337: miesto domácnosti pre počasie Domova – rytmus tematických zoznamov, len TV krabička (Domov)
    let poloha = je_cas(&DALSIA_POLOHA) && crate::hyfa::KRABICKA_TV.load(Ordering::Relaxed);
    // H430 (D): týždenný zoznam rádií LÝRY – raz za 6 h, len TV krabička
    let radia = je_cas(&crate::radia_zberaca::DALSIA) && crate::hyfa::KRABICKA_TV.load(Ordering::Relaxed);
    // H460: uložená knižnica S3 – vlákno S3 chce stiahnuť alebo nahrať (jeden `stat` v pamäti)
    let kniznica = je_cas(&crate::kniznica_zberaca::DALSIA)
        && crate::kniznica_zberaca::treba(Path::new(crate::kniznica_zberaca::PRIECINOK_RUN));
    // H485: pozadia šetriča Filmy – žiadosť procesu TV (index alebo jeden obrázok) – jeden `stat` v pamäti
    let pozadia = je_cas(&crate::pozadia_zo_zberaca::DALSIA)
        && crate::pozadia_zo_zberaca::treba(Path::new(crate::pozadia_zo_zberaca::PRIECINOK_RUN));
    if !(domov
        || tematicke
        || verejne
        || krajiny
        || oznacenia
        || obrazok
        || hyfa
        || poloha
        || radia
        || kniznica
        || pozadia)
        || OTAZKA_BEZI.swap(true, Ordering::SeqCst)
    {
        return;
    }
    let vlakno = std::thread::Builder::new().name("domov-zberac".into()).spawn(move || {
        let _ = crate::sys::nizka_priorita();
        let vybav = |o: Otazka, dalsia: &Mutex<Option<Instant>>, posledny: &Mutex<String>| {
            {
                let mut d = crate::posledna_sanca::zamkni(dalsia);
                *d = Some(Instant::now() + o.dalej);
            }
            if o.novy {
                NOVY_BALIK.store(true, Ordering::SeqCst);
            }
            if let Some(t) = o.riadok {
                let opakuje =
                    std::mem::replace(&mut *crate::posledna_sanca::zamkni(posledny), t.clone()) == t;
                if o.novy || !opakuje {
                    crate::linux::hlas(&t);
                    crate::zber::hlasenie(&t);
                }
            }
        };
        if domov {
            let o = opytaj_sa_zberaca(
                &mut crate::zber::poziadaj,
                crate::zber::identita_spravy(),
                Path::new(PRIJATE),
            );
            vybav(o, &DALSIA_OTAZKA, &POSLEDNY_RIADOK);
        }
        if tematicke {
            let o = opytaj_sa_na_tematicke(
                &mut crate::zber::poziadaj,
                crate::zber::identita_spravy(),
                Path::new(PRIJATE_TEMATICKE),
            );
            vybav(o, &DALSIA_TEMATICKYCH, &POSLEDNY_RIADOK_TEMATICKYCH);
        }
        if poloha {
            let o = opytaj_sa_na_polohu(
                &mut crate::zber::poziadaj,
                crate::zber::identita_spravy(),
                Path::new(PRIJATE_POLOHA),
            );
            vybav(o, &DALSIA_POLOHA, &POSLEDNY_RIADOK_POLOHY);
        }
        if radia {
            let o = crate::radia_zberaca::opytaj_sa(
                &mut crate::zber::poziadaj,
                crate::zber::identita_spravy(),
                Path::new(crate::radia_zberaca::PRIJATE),
            );
            vybav(o, &crate::radia_zberaca::DALSIA, &crate::radia_zberaca::POSLEDNY_RIADOK);
        }
        if kniznica {
            let o = crate::kniznica_zberaca::vybav(
                &mut crate::zber::poziadaj,
                crate::zber::identita_spravy(),
                crate::zber::kluc_domacnosti(),
                Path::new(crate::kniznica_zberaca::PRIECINOK_RUN),
            );
            let o = Otazka { dalej: o.dalej, riadok: o.riadok, novy: false };
            vybav(o, &crate::kniznica_zberaca::DALSIA, &crate::kniznica_zberaca::POSLEDNY_RIADOK);
        }
        if pozadia {
            let (dalej, riadok) = crate::pozadia_zo_zberaca::vybav(
                &mut crate::zber::poziadaj,
                crate::zber::identita_spravy(),
                Path::new(crate::pozadia_zo_zberaca::PRIECINOK_RUN),
            );
            let o = Otazka { dalej, riadok, novy: false };
            vybav(o, &crate::pozadia_zo_zberaca::DALSIA, &crate::pozadia_zo_zberaca::POSLEDNY_RIADOK);
        }
        if verejne {
            let o = posli_verejne(
                &mut crate::zber::poziadaj,
                crate::zber::identita_spravy(),
                Path::new(crate::s3_verejne::PRIECINOK_BALIKA),
            );
            vybav(o, &DALSIE_VEREJNE, &POSLEDNY_RIADOK_VEREJNYCH);
        }
        if krajiny {
            let o = posli_krajiny(
                &mut crate::zber::poziadaj,
                crate::zber::identita_spravy(),
                Path::new(crate::s3_krajiny::PRIECINOK_RUN),
            );
            vybav(o, &DALSIE_KRAJINY, &POSLEDNY_RIADOK_KRAJIN);
        }
        if oznacenia {
            let o = posli_oznacenia(
                &mut crate::zber::poziadaj,
                crate::zber::identita_spravy(),
                crate::zber::kluc_domacnosti(),
                Path::new(crate::s3_krajiny::PRIECINOK_RUN),
            );
            vybav(o, &DALSIE_OZNACENIA, &POSLEDNY_RIADOK_OZNACENI);
        }
        if hyfa {
            let o = opytaj_sa_na_hyfu(
                &mut crate::zber::poziadaj,
                crate::zber::identita_spravy(),
                Path::new(crate::hyfa::POKYN_PRIECINOK),
                HlasenieHyfy {
                    rezim: crate::hyfa::rezim_z_cisla(crate::hyfa::REZIM.load(Ordering::Relaxed)),
                    film: crate::hyfa::FILM_BEZI.load(Ordering::Relaxed),
                    film_clovek: crate::hyfa::FILM_CLOVEK.load(Ordering::Relaxed),
                },
            );
            vybav(o, &DALSIA_HYFA, &POSLEDNY_RIADOK_HYFY);
        }
        if obrazok {
            let o = posli_setric(
                &mut crate::zber::poziadaj,
                crate::zber::identita_spravy(),
                Path::new(crate::setric_fotky_commons::PRIECINOK_RUN),
            );
            vybav(o, &DALSI_OBRAZOK, &POSLEDNY_RIADOK_OBRAZKA);
        }
        OTAZKA_BEZI.store(false, Ordering::SeqCst);
    });
    if vlakno.is_err() {
        OTAZKA_BEZI.store(false, Ordering::SeqCst);
    }
}

/// **H334:** čo krabička hlási zberaču v otázke na pokyn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HlasenieHyfy {
    /// účinný režim Hýfy (`hyfa=1` len pri plnom – len taká krabička je v poradí koordinácie filmov)
    pub rezim: sklenik_korene::hyfa::RezimHyfy,
    pub film: bool,
    /// film pustil človek (nie Hýfa) – zaberá miesto v koordinácii
    pub film_clovek: bool,
}

/// **H306:** otázka zberača na pokyn pre Hýfu (`ziadost=hyfa`, `hyfa=0|1`, `film=0|1`, H334: `film_clovek=0|1`,
/// `rezim=`): pokyn (text) do `prijate/pokyn.txt` (pamäť, 0600) – Hýfa ho číta cez [`crate::hyfa::nastavenie`],
/// KLÍČ z neho berie režim Hýfy na diaľku. Riadok záznamu len pri zmene (okno, koordinácia, kvalita, režim – bez
/// výpočtu, ten sa mení stále). Starý zberač žiadosť nepozná → o 10 min.
pub fn opytaj_sa_na_hyfu(
    poziadaj: &mut dyn FnMut(Sprava) -> Result<Vec<u8>, String>,
    identita: Sprava,
    prijate: &Path,
    h: HlasenieHyfy,
) -> Otazka {
    use sklenik_korene::hyfa as kh;
    let jedna = |b: bool| if b { "1" } else { "0" };
    let r = poziadaj(
        identita
            .s("ziadost", kh::ZIADOST)
            .s("hyfa", jedna(h.rezim == kh::RezimHyfy::Plna))
            .s("film", jedna(h.film))
            .s("film_clovek", jedna(h.film && h.film_clovek))
            .s("rezim", h.rezim.meno()),
    );
    let (dalej, riadok) = match r {
        Ok(b) => match std::str::from_utf8(&b).ok().and_then(kh::Pokyn::z_textu) {
            Some(p) => {
                let zapis = std::fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(prijate)
                    .and_then(|_| zapis_atomicky(&prijate.join(crate::hyfa::POKYN_SUBOR), &b));
                match zapis {
                    Ok(()) => {
                        let an = |x: bool| if x { "ano" } else { "nie" };
                        (
                            OTAZKA_KAZDYCH,
                            Some(format!(
                                "HYFA pokyn_zberaca zdroj={} okno_domacnosti={}-{} smie_film={} vecer_smie_film={} \
                                 filmy_naraz={} kvalita_najviac={} bez_4k={} merani={} obdobie={} chyby_hyfa_txt={} \
                                 rezim_dialka={} rezim={} (H306, H334)",
                                p.zdroj,
                                kh::do_hhmm(p.prednost.0),
                                kh::do_hhmm(p.prednost.1),
                                an(p.smie_film),
                                an(p.vecer_smie_film),
                                p.filmy_naraz.map_or("-".into(), |n| n.to_string()),
                                p.kvalita_najviac,
                                an(p.bez_4k),
                                p.merania.len(),
                                p.obdobie.meno(),
                                p.chyby,
                                p.hyfa_rezim.map_or("-", kh::RezimHyfy::meno),
                                h.rezim.meno()
                            )),
                        )
                    }
                    Err(e) => {
                        (OTAZKA_PO_CHYBE, Some(format!("HYFA pokyn_zberaca sa nedá uložiť ({:?})", e.kind())))
                    }
                }
            }
            None => {
                (OTAZKA_PO_CHYBE, Some("HYFA pokyn_zberaca odmietnutý – odpoveď nie je pokyn (H306)".into()))
            }
        },
        Err(e) if e.contains(sklenik_korene::zber::BEZ_ZNACKY) => (OTAZKA_STARY_ZBERAC, None),
        Err(_) => (OTAZKA_PO_CHYBE, None),
    };
    Otazka { dalej, riadok, novy: false }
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

/// Čo Domov ukáže: dlaždice zo zberača (`None` = nič, platí karta a balík .deb), odtlačok a riadky záznamu.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Nacitane {
    pub dlazdice: Option<DlazdiceZberaca>,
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

// ---------------------------------------------------------------------------------------------------------------
// H206: pravidlá tematických zoznamov S3 – samostatne od balíka `_domov`
// ---------------------------------------------------------------------------------------------------------------

/// Pravidlá prijaté od zberača – proces 1 ich zapíše (`balik`, `odtlacok`), Domov prečíta (v pamäti, len root).
pub const PRIJATE_TEMATICKE: &str = "/run/sklenik/tematicke";

/// **Proces 1:** jedna otázka zberača na pravidlá tematických zoznamov (vlastný odtlačok); nové pravidlá do
/// `prijate`. Starý zberač (odpoveď bez značky) → ďalšia otázka o [`OTAZKA_STARY_ZBERAC`], bez riadku.
pub fn opytaj_sa_na_tematicke(
    poziadaj: &mut dyn FnMut(Sprava) -> Result<Vec<u8>, String>,
    identita: Sprava,
    prijate: &Path,
) -> Otazka {
    let ma = mam(prijate);
    let r = poziadaj(identita.s("ziadost", kt::ZIADOST).s(kt::POLE_ODTLACKU, &ma));
    let (dalej, riadok, novy) = match r {
        Ok(b) => match kt::rozober_odpoved(&b) {
            Ok(kt::Odpoved::BezZmeny) => (OTAZKA_KAZDYCH, None, false),
            Ok(kt::Odpoved::Nove(p, zapis)) => {
                let o = kd::odtlacok(&zapis);
                if o == ma {
                    (OTAZKA_KAZDYCH, None, false)
                } else {
                    match zapis_prijate(prijate, &zapis) {
                        Ok(()) => (
                            OTAZKA_KAZDYCH,
                            Some(format!(
                                "tematické zoznamy zo zberača: {} · odtlačok {}",
                                p.popis(),
                                kd::kratky(&o)
                            )),
                            true,
                        ),
                        Err(e) => (
                            OTAZKA_PO_CHYBE,
                            Some(format!(
                                "tematické zoznamy zo zberača: nedajú sa odovzdať ({:?})",
                                e.kind()
                            )),
                            false,
                        ),
                    }
                }
            }
            Err(e) => {
                (OTAZKA_PO_CHYBE, Some(format!("tematické zoznamy zo zberača: odmietnuté – {e}")), false)
            }
        },
        Err(e) if e.contains(sklenik_korene::zber::BEZ_ZNACKY) => (OTAZKA_STARY_ZBERAC, None, false),
        Err(_) => (OTAZKA_PO_CHYBE, None, false),
    };
    Otazka { dalej, riadok, novy }
}

// ---------------------------------------------------------------------------------------------------------------
// H337: miesto domácnosti pre počasie Domova – samostatne od balíka `_domov`
// ---------------------------------------------------------------------------------------------------------------

/// Miesto domácnosti prijaté od zberača – proces 1 ho zapíše (`balik`, `odtlacok`; priečinok 0700, súbory 0600),
/// Domov prečíta ([`poloha_z_pamate`]). Podpriečinok `/run/sklenik/domov` – súbory balíka `_domov` sa nemenia.
pub const PRIJATE_POLOHA: &str = "/run/sklenik/domov/poloha";

/// **Proces 1 (H337):** jedna otázka zberača na miesto domácnosti (`ziadost=poloha`, vlastný odtlačok); nové miesto
/// (aj „nič“) do `prijate`. Starý zberač (odpoveď bez značky) → ďalšia otázka o [`OTAZKA_STARY_ZBERAC`], bez riadku.
/// Riadok záznamu (ide aj zberaču) len „miesto domácnosti áno / bez miesta domácnosti“ a odtlačok 8 znakov.
pub fn opytaj_sa_na_polohu(
    poziadaj: &mut dyn FnMut(Sprava) -> Result<Vec<u8>, String>,
    identita: Sprava,
    prijate: &Path,
) -> Otazka {
    let ma = mam(prijate);
    let r = poziadaj(identita.s("ziadost", kp::ZIADOST).s(kp::POLE_ODTLACKU, &ma));
    let (dalej, riadok, novy) = match r {
        Ok(b) => match kp::rozober_odpoved(&b) {
            Ok(kp::Odpoved::BezZmeny) => (OTAZKA_KAZDYCH, None, false),
            Ok(kp::Odpoved::Nove(m, zapis)) => {
                let o = kd::odtlacok(&zapis);
                if o == ma {
                    (OTAZKA_KAZDYCH, None, false)
                } else {
                    match zapis_prijate(prijate, &zapis) {
                        Ok(()) => (
                            OTAZKA_KAZDYCH,
                            Some(format!("počasie zo zberača: {} · odtlačok {}", m.popis(), kd::kratky(&o))),
                            true,
                        ),
                        Err(e) => (
                            OTAZKA_PO_CHYBE,
                            Some(format!(
                                "počasie zo zberača: miesto domácnosti sa nedá odovzdať Domovu ({:?})",
                                e.kind()
                            )),
                            false,
                        ),
                    }
                }
            }
            Err(e) => (OTAZKA_PO_CHYBE, Some(format!("počasie zo zberača: odmietnuté – {e}")), false),
        },
        Err(e) if e.contains(sklenik_korene::zber::BEZ_ZNACKY) => (OTAZKA_STARY_ZBERAC, None, false),
        Err(_) => (OTAZKA_PO_CHYBE, None, false),
    };
    Otazka { dalej, riadok, novy }
}

/// **Domov (H337):** miesto domácnosti z `/run` (overené) a odtlačok zápisu; nič alebo neplatné → `None`.
pub fn poloha_z_pamate(prijate: &Path) -> Option<(kp::MiestoDomacnosti, String)> {
    let mut d = Vec::new();
    use std::io::Read;
    std::fs::File::open(prijate.join(SUBOR_BALIKA))
        .ok()?
        .take(kp::NAJVIAC_ZAPIS as u64 + 1)
        .read_to_end(&mut d)
        .ok()?;
    let m = kp::MiestoDomacnosti::z_bajtov(&d).ok()?;
    Some((m, kd::odtlacok(&d)))
}

// ---------------------------------------------------------------------------------------------------------------
// H212: výťah verejných tematických zoznamov – balík od Domova zberaču
// ---------------------------------------------------------------------------------------------------------------

/// H212: starý zberač žiadosť `verejne-zoznamy` nepozná – ďalší pokus až o hodinu, riadok raz (H167 K1).
pub const VEREJNE_STARY_ZBERAC: Duration = Duration::from_secs(3600);

/// **Proces 1 (H212):** balík verejných zoznamov z `priecinok/balik` (zapísal ho Domov – [`crate::s3_verejne`])
/// pošle zberaču (`ziadost=verejne-zoznamy`). Prijatý → súbor preč (ak ho Domov medzitým neprepísal novším);
/// neplatný → preč s riadkom; starý zberač (odpoveď bez značky) → riadok a ďalší pokus o hodinu; iná chyba → o 5 min.
/// Do záznamu len počty.
pub fn posli_verejne(
    poziadaj: &mut dyn FnMut(Sprava) -> Result<Vec<u8>, String>,
    identita: Sprava,
    priecinok: &Path,
) -> Otazka {
    use sklenik_korene::verejne as kv;
    let subor = priecinok.join(crate::s3_verejne::SUBOR_BALIKA);
    let citaj = || {
        let mut d = Vec::new();
        use std::io::Read;
        std::fs::File::open(&subor)?.take(kv::NAJVIAC_BALIK as u64 + 1).read_to_end(&mut d)?;
        io::Result::Ok(d)
    };
    let otazka = |dalej, riadok: Option<String>| Otazka { dalej, riadok, novy: false };
    let Ok(d) = citaj() else { return otazka(OTAZKA_KAZDYCH, None) };
    if let Err(e) = kv::Balik::z_bajtov(&d) {
        let _ = std::fs::remove_file(&subor);
        return otazka(OTAZKA_KAZDYCH, Some(format!("verejné zoznamy: balík od Domova odmietnutý – {e}")));
    }
    match poziadaj(identita.s("ziadost", kv::ZIADOST).s_obsahom(d.clone())) {
        Ok(b) => {
            if citaj().is_ok_and(|x| x == d) {
                let _ = std::fs::remove_file(&subor);
            }
            let t: String = String::from_utf8_lossy(&b)
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || " =_".contains(*c))
                .take(120)
                .collect();
            otazka(OTAZKA_KAZDYCH, Some(format!("verejné zoznamy odovzdané zberaču: {}", t.trim())))
        }
        Err(e) if e.contains(sklenik_korene::zber::BEZ_ZNACKY) => otazka(
            VEREJNE_STARY_ZBERAC,
            Some("verejné zoznamy: zberač žiadosť nepozná (starší zberač) – ďalší pokus o hodinu".into()),
        ),
        Err(e) => {
            let e: String = e.chars().take(80).collect();
            otazka(OTAZKA_PO_CHYBE, Some(format!("verejné zoznamy: zberaču sa neodovzdali ({e})")))
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// H217: krajina pôvodu titulov – žiadosť vlákna S3 zberaču, odpoveď späť
// ---------------------------------------------------------------------------------------------------------------

/// H217: ďalšia žiadosť o krajiny najskôr o (server medzitým hľadá; vlákno S3 pošle ďalšiu dávku po odpovedi).
pub const KRAJINY_KAZDYCH: Duration = Duration::from_secs(30);
/// H217: starý zberač žiadosť `krajiny` nepozná – ďalší pokus o hodinu, riadok raz (H167 K1).
pub const KRAJINY_STARY_ZBERAC: Duration = Duration::from_secs(3600);

/// **Proces 1 (H217):** žiadosť o krajiny pôvodu z `priecinok/ziadost` (zapísalo ju vlákno S3 – [`crate::s3_krajiny`])
/// pošle zberaču (`ziadost=krajiny`, len druh a čísla IMDb a TMDB) a odpoveď zapíše do `priecinok/odpoved`. Prijatá
/// → žiadosť preč (ak ju vlákno S3 medzitým neprepísalo); neplatná → preč s riadkom; starý zberač → riadok a pokus
/// o hodinu; iná chyba → o 5 min. Do záznamu len počty.
pub fn posli_krajiny(
    poziadaj: &mut dyn FnMut(Sprava) -> Result<Vec<u8>, String>,
    identita: Sprava,
    priecinok: &Path,
) -> Otazka {
    use sklenik_korene::krajiny as kk;
    let subor = priecinok.join(crate::s3_krajiny::SUBOR_ZIADOSTI);
    let citaj = || {
        let mut d = Vec::new();
        use std::io::Read;
        std::fs::File::open(&subor)?.take(kk::NAJVIAC_BAJTOV as u64 + 1).read_to_end(&mut d)?;
        io::Result::Ok(d)
    };
    let otazka = |dalej, riadok: Option<String>| Otazka { dalej, riadok, novy: false };
    let Ok(d) = citaj() else { return otazka(KRAJINY_KAZDYCH, None) };
    let tituly = match kk::ziadost_z_bajtov(&d) {
        Ok(t) if !t.is_empty() => t,
        Ok(_) => {
            let _ = std::fs::remove_file(&subor);
            return otazka(KRAJINY_KAZDYCH, None);
        }
        Err(e) => {
            let _ = std::fs::remove_file(&subor);
            return otazka(
                KRAJINY_KAZDYCH,
                Some(format!("krajiny pôvodu: žiadosť vlákna S3 odmietnutá – {e}")),
            );
        }
    };
    // H220: zberaču len overené riadky titulov (druh, IMDb, TMDB) zostavené znova – nie surový súbor, v ktorom by
    // neplatné riadky (vynechané pri rozbore) išli ďalej
    // H428: pole `jazyky=1` – novší zberač odpovie aj jazykom originálu a anglickým názvom (starší ho prehliadne)
    let sprava = identita
        .s("ziadost", kk::ZIADOST)
        .s(sklenik_korene::jazyky::POLE_ZIADOSTI, "1")
        .s_obsahom(kk::ziadost_do_bajtov(&tituly));
    match poziadaj(sprava) {
        Ok(b) => {
            if let Err(e) = crate::s3_krajiny::zapis_run(priecinok, crate::s3_krajiny::SUBOR_ODPOVEDE, &b) {
                return otazka(
                    OTAZKA_PO_CHYBE,
                    Some(format!("krajiny pôvodu: odpoveď sa nedá odovzdať vláknu S3 ({:?})", e.kind())),
                );
            }
            if citaj().is_ok_and(|x| x == d) {
                let _ = std::fs::remove_file(&subor);
            }
            let v = sklenik_korene::jazyky::odpoved_z_bajtov(&b);
            let pocet = |f: fn(&kk::Vysledok) -> bool| v.iter().filter(|(_, r, _)| f(r)).count();
            // H428: počty jazykov len pri odpovedi s jazykmi
            let jazyky = if v.iter().any(|(_, _, j)| j.is_some()) {
                use sklenik_korene::jazyky::VysledokJazyka as J;
                let n = |f: fn(&J) -> bool| v.iter().filter(|(_, _, j)| j.as_ref().is_some_and(f)).count();
                format!(
                    "; jazyk originálu: s jazykom {}, nenájdených {}, zatiaľ nezistených {}",
                    n(|j| matches!(j, J::Zistene { jazyky, .. } if !jazyky.is_empty())),
                    n(|j| matches!(j, J::Zistene { jazyky, .. } if jazyky.is_empty())),
                    n(|j| *j == J::Nezistene)
                )
            } else {
                String::new()
            };
            otazka(
                KRAJINY_KAZDYCH,
                Some(format!(
                    "krajiny pôvodu od zberača: titulov {}, s krajinou {}, nenájdených {}, zatiaľ nezistených {}{jazyky}",
                    v.len(),
                    pocet(|r| matches!(r, kk::Vysledok::Kody(_))),
                    pocet(|r| *r == kk::Vysledok::Nenajdene),
                    pocet(|r| *r == kk::Vysledok::Nezistene)
                )),
            )
        }
        Err(e) if e.contains(sklenik_korene::zber::BEZ_ZNACKY) || e.contains("neznáma žiadosť") => otazka(
            KRAJINY_STARY_ZBERAC,
            Some("krajiny pôvodu: zberač žiadosť nepozná (starší zberač) – ďalší pokus o hodinu".into()),
        ),
        Err(e) => {
            let e: String = e.chars().take(80).collect();
            otazka(OTAZKA_PO_CHYBE, Some(format!("krajiny pôvodu: zberač neodpovedal ({e})")))
        }
    }
}

/// **Proces 1 (H252):** žiadosť služby fotiek (proces TV) o ďalší obrázok šetriča zo servera zberača – odpoveď
/// (riadok zoznamu a JPEG, alebo len počty) do `priecinok/odpoved`; žiadosť preč. Starý zberač → odpoveď „-“ (služba
/// potom sťahuje zo zdroja sama) a pokus o hodinu; chyba → o 5 min. Do záznamu len chyby.
pub fn posli_setric(
    poziadaj: &mut dyn FnMut(Sprava) -> Result<Vec<u8>, String>,
    identita: Sprava,
    priecinok: &Path,
) -> Otazka {
    use crate::setric_fotky_commons as sf;
    let subor = priecinok.join(sf::SUBOR_ZIADOSTI);
    let otazka = |dalej, riadok: Option<String>| Otazka { dalej, riadok, novy: false };
    let d = match std::fs::read(&subor) {
        Ok(d) if d.len() <= 1 << 20 => d,
        Ok(_) => {
            let _ = std::fs::remove_file(&subor);
            return otazka(KRAJINY_KAZDYCH, None);
        }
        Err(_) => return otazka(KRAJINY_KAZDYCH, None),
    };
    let _ = std::fs::remove_file(&subor);
    match poziadaj(identita.s("ziadost", sklenik_korene::setrice::ZIADOST_OBRAZOK).s_obsahom(d)) {
        Ok(b) => {
            if let Err(e) = crate::s3_krajiny::zapis_run(priecinok, sf::SUBOR_ODPOVEDE, &b) {
                return otazka(
                    OTAZKA_PO_CHYBE,
                    Some(format!("šetrič: odpoveď zberača sa nedá odovzdať službe fotiek ({:?})", e.kind())),
                );
            }
            otazka(sf::ZO_ZBERACA_KAZDYCH, None)
        }
        Err(e) if e.contains(sklenik_korene::zber::BEZ_ZNACKY) || e.contains("neznáma žiadosť") => {
            let _ = crate::s3_krajiny::zapis_run(priecinok, sf::SUBOR_ODPOVEDE, b"-");
            otazka(
                KRAJINY_STARY_ZBERAC,
                Some("šetrič: zberač obrázky nedáva (starší zberač) – sťahovanie zo zdroja".into()),
            )
        }
        Err(e) => {
            let e: String = e.chars().take(80).collect();
            otazka(OTAZKA_PO_CHYBE, Some(format!("šetrič: zberač obrázok nedal ({e})")))
        }
    }
}

/// **Proces 1 (H252):** výmena spoločnej pamäte označení S3 – žiadosť vlákna S3 (`priecinok/oznacenia`: kľúč servera
/// bez adresy, posun a nové výsledky detailov) zberaču, odpoveď do `priecinok/oznacenia-odpoved`. Prijatá → žiadosť
/// preč (ak ju vlákno medzitým neprepísalo); neplatná → preč; starý zberač → o hodinu; iná chyba → o 5 min.
/// **H254:** `sol` = kľúč domácnosti – kľúč servera S3 sa pred odoslaním osolí ([`ko::osolene`]); bez neho sa
/// nič neposiela (o chvíľu znova).
pub fn posli_oznacenia(
    poziadaj: &mut dyn FnMut(Sprava) -> Result<Vec<u8>, String>,
    identita: Sprava,
    sol: Option<[u8; 32]>,
    priecinok: &Path,
) -> Otazka {
    use sklenik_korene::oznacenia_s3 as ko;
    let subor = priecinok.join(crate::s3_krajiny::SUBOR_OZNACENI);
    let citaj = || {
        let mut d = Vec::new();
        use std::io::Read;
        std::fs::File::open(&subor)?.take(ko::NAJVIAC_BAJTOV as u64 + 1).read_to_end(&mut d)?;
        io::Result::Ok(d)
    };
    let otazka = |dalej, riadok: Option<String>| Otazka { dalej, riadok, novy: false };
    let Ok(d) = citaj() else { return otazka(KRAJINY_KAZDYCH, None) };
    let Some(sol) = sol else { return otazka(KRAJINY_KAZDYCH, None) };
    let z = match ko::ziadost_z_bajtov(&d) {
        Ok(mut z) => {
            z.kluc = ko::osolene(&sol, &z.kluc);
            z
        }
        Err(e) => {
            let _ = std::fs::remove_file(&subor);
            return otazka(
                KRAJINY_KAZDYCH,
                Some(format!("označenia S3: žiadosť vlákna S3 odmietnutá – {e}")),
            );
        }
    };
    match poziadaj(identita.s("ziadost", ko::ZIADOST).s_obsahom(ko::ziadost_do_bajtov(&z))) {
        Ok(b) => {
            if let Err(e) =
                crate::s3_krajiny::zapis_run(priecinok, crate::s3_krajiny::SUBOR_ODPOVEDE_OZNACENI, &b)
            {
                return otazka(
                    OTAZKA_PO_CHYBE,
                    Some(format!("označenia S3: odpoveď sa nedá odovzdať vláknu S3 ({:?})", e.kind())),
                );
            }
            if citaj().is_ok_and(|x| x == d) {
                let _ = std::fs::remove_file(&subor);
            }
            let prijate = ko::odpoved_z_bajtov(&b).map_or(0, |(_, v)| v.len());
            // H254: do denníka (aj zberaču – budí sieť) len keď prišli výsledky iných krabičiek, inak súhrn raz za hodinu
            let riadok = {
                let mut g = crate::posledna_sanca::zamkni(&SUHRN_OZNACENI);
                g.1 += z.nove.len();
                g.2 += prijate;
                let hodina = g.0.is_none_or(|t| t.elapsed() >= Duration::from_secs(3600));
                (prijate > 0 || hodina).then(|| {
                    let r = format!("označenia S3 so zberačom: poslané {}, prijaté {}", g.1, g.2);
                    *g = (Some(Instant::now()), 0, 0);
                    r
                })
            };
            otazka(KRAJINY_KAZDYCH, riadok)
        }
        Err(e) if e.contains(sklenik_korene::zber::BEZ_ZNACKY) || e.contains("neznáma žiadosť") => otazka(
            KRAJINY_STARY_ZBERAC,
            Some("označenia S3: zberač žiadosť nepozná (starší zberač) – ďalší pokus o hodinu".into()),
        ),
        Err(e) => {
            let e: String = e.chars().take(80).collect();
            otazka(OTAZKA_PO_CHYBE, Some(format!("označenia S3: zberač neodpovedal ({e})")))
        }
    }
}

/// **H206:** pravidlá pre reláciu S3: text súboru (`None` = súbor nie je – zabudované), odtlačok a riadky záznamu.
/// `Debug` bez obsahu.
#[derive(Default, PartialEq, Eq)]
pub struct NacitaneTematicke {
    pub text: Option<String>,
    pub odtlacok: String,
    pub riadky: Vec<String>,
}

impl std::fmt::Debug for NacitaneTematicke {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "NacitaneTematicke(text {:?} B, {:?})", self.text.as_ref().map(String::len), self.riadky)
    }
}

fn tematicke_z_pamate(prijate: &Path) -> Option<(kt::Pravidla, Vec<u8>)> {
    let mut d = Vec::new();
    use std::io::Read;
    std::fs::File::open(prijate.join(SUBOR_BALIKA))
        .ok()?
        .take(kt::NAJVIAC as u64 + 16)
        .read_to_end(&mut d)
        .ok()?;
    kt::Pravidla::z_bajtov(&d).ok().map(|p| (p, d))
}

fn tematicke_uloz_a_pouzi(karta: Option<&impl MiestoS3>, p: kt::Pravidla, zapis: &[u8]) -> NacitaneTematicke {
    let odtlacok = kd::odtlacok(zapis);
    let kde = match karta.map(|k| k.otvor().and_then(|o| kt::uloz_slot(o.priecinok(), &p))) {
        Some(Ok(())) => "uložené na kartu".to_string(),
        Some(Err(e)) => format!("karta sa nedá zapísať ({:?}) – len do vypnutia", e.kind()),
        None => "karta nie je – len do vypnutia".into(),
    };
    let riadky = vec![format!(
        "tematické zoznamy zo zberača: {} · odtlačok {} · {kde}",
        p.popis(),
        kd::kratky(&odtlacok)
    )];
    NacitaneTematicke { text: p.text, odtlacok, riadky }
}

/// **Štart Domova:** pravidlá z karty (`DOMOV/tematicke-1|2`); novšie v `/run` sa uložia na kartu a platia. Keď v `/run`
/// nič nie je, odtlačok karty ide do `/run` (proces 1 sa pýta s ním). Nič nikde → `None` (zabudované pravidlá).
pub fn tematicke_pri_starte(karta: Option<&impl MiestoS3>, prijate: &Path) -> Option<NacitaneTematicke> {
    let na_karte = karta.and_then(|k| k.otvor().ok()).and_then(|o| kt::citaj_slot(o.priecinok()));
    let odtlacok_karty = na_karte.as_ref().map(|(_, z)| kd::odtlacok(z));
    if let Some((p, z)) = tematicke_z_pamate(prijate).filter(|(_, z)| Some(kd::odtlacok(z)) != odtlacok_karty)
    {
        return Some(tematicke_uloz_a_pouzi(karta, p, &z));
    }
    let (p, z) = na_karte?;
    let odtlacok = kd::odtlacok(&z);
    if mam(prijate).is_empty() {
        let _ = std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(prijate)
            .and_then(|_| zapis_atomicky(&prijate.join(SUBOR_ODTLACKU), odtlacok.as_bytes()));
    }
    let riadky = vec![format!(
        "tematické zoznamy zo zberača (karta): {} · odtlačok {}",
        p.popis(),
        kd::kratky(&odtlacok)
    )];
    Some(NacitaneTematicke { text: p.text, odtlacok, riadky })
}

/// **Počas behu Domova** (riadok [`RIADOK_DOMOVU`]): pravidlá z `/run`, ak sa líšia od `posledny`, sa uložia na kartu
/// a vrátia; inak `None`.
pub fn prevezmi_tematicke(
    karta: Option<&impl MiestoS3>,
    prijate: &Path,
    posledny: &str,
) -> Option<NacitaneTematicke> {
    let (p, z) = tematicke_z_pamate(prijate)?;
    if kd::odtlacok(&z) == posledny {
        return None;
    }
    Some(tematicke_uloz_a_pouzi(karta, p, &z))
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

    /// **H306:** pokyn pre Hýfu – zberač odpovie textom pokynu, proces 1 ho zapíše do `/run` (tu dočasný priečinok);
    /// riadok `HYFA pokyn_zberaca …`; starý zberač → o 10 min, nič sa nezapíše; Hýfa z pokynu vyčíta koordináciu.
    #[test]
    fn h306_pokyn_pre_hyfu() {
        use sklenik_korene::hyfa as kh;
        let d = docasny("hyfa");
        let mut poslane = Vec::new();
        let p = kh::Pokyn {
            zdroj: "HYFA.TXT".into(),
            smie_film: false,
            vecer_smie_film: true,
            filmy_naraz: Some(1),
            kvalita_najviac: "1080p".into(),
            ..kh::Pokyn::default()
        };
        let h = |rezim, film, film_clovek| HlasenieHyfy { rezim, film, film_clovek };
        let pole = |s: &Sprava, k: &str| s.pole(k).unwrap_or("?").to_string();
        let o = opytaj_sa_na_hyfu(
            &mut |s: Sprava| {
                poslane
                    .push(["ziadost", "hyfa", "film", "film_clovek", "rezim"].map(|k| pole(&s, k)).join(" "));
                Ok(p.do_textu().into_bytes())
            },
            Sprava::nova(),
            &d,
            h(kh::RezimHyfy::Plna, true, false),
        );
        assert_eq!(poslane, vec!["hyfa 1 1 0 plna".to_string()]);
        assert_eq!(o.dalej, OTAZKA_KAZDYCH);
        let r = o.riadok.unwrap();
        assert!(r.starts_with("HYFA pokyn_zberaca zdroj=HYFA.TXT okno_domacnosti=17:00-23:00 smie_film=nie vecer_smie_film=ano filmy_naraz=1 kvalita_najviac=1080p"), "{r}");
        assert!(r.contains(" rezim_dialka=- rezim=plna "), "{r}");
        let n = crate::hyfa::nastavenie_z(crate::hyfa::pokyn_zo_suboru(&d.join(crate::hyfa::POKYN_SUBOR)));
        assert!(n.zo_zberaca && !n.smie_film && n.vecer_smie_film && n.dialka.is_none());
        // H334: krabička bez Hýfy sa pýta tiež (hyfa=0, film človeka), pokyn nesie režim na diaľku
        let q = kh::Pokyn { hyfa_rezim: Some(kh::RezimHyfy::Sledovanie), ..p.clone() };
        let mut poslane = Vec::new();
        let o = opytaj_sa_na_hyfu(
            &mut |s: Sprava| {
                poslane.push(["hyfa", "film", "film_clovek", "rezim"].map(|k| pole(&s, k)).join(" "));
                Ok(q.do_textu().into_bytes())
            },
            Sprava::nova(),
            &d,
            h(kh::RezimHyfy::Vypnuta, true, true),
        );
        assert_eq!(poslane, vec!["0 1 1 vypnuta".to_string()]);
        assert!(o.riadok.unwrap().contains(" rezim_dialka=sledovanie rezim=vypnuta "));
        let n = crate::hyfa::nastavenie_z(crate::hyfa::pokyn_zo_suboru(&d.join(crate::hyfa::POKYN_SUBOR)));
        assert_eq!(n.dialka, Some(kh::RezimHyfy::Sledovanie));
        let o = opytaj_sa_na_hyfu(
            &mut |_| Err(format!("zberač: {}", sklenik_korene::zber::BEZ_ZNACKY)),
            Sprava::nova(),
            &docasny("hyfa-stary"),
            h(kh::RezimHyfy::Vypnuta, false, false),
        );
        assert_eq!((o.dalej, o.riadok), (OTAZKA_STARY_ZBERAC, None));
        let o = opytaj_sa_na_hyfu(
            &mut |_| Ok(b"nieco".to_vec()),
            Sprava::nova(),
            &docasny("hyfa-zle"),
            h(kh::RezimHyfy::Plna, false, false),
        );
        assert_eq!(o.dalej, OTAZKA_PO_CHYBE);
        let _ = std::fs::remove_dir_all(&d);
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

    /// **H206:** otázka na pravidlá tematických zoznamov (samostatne od balíka): nové do `/run`, rovnaké bez zmeny,
    /// starý zberač o 10 min bez riadku, poškodené odmietnuté; riadky bez obsahu; žiadosť `tematicke`.
    #[test]
    fn h206_otazka_na_tematicke() {
        let run = docasny("run-tem");
        let p = kt::Pravidla { text: Some("ZIMA | Zima | 1.12.–jar-1\r\n".into()) };
        let zapis = p.do_bajtov();
        let mut posledna = Sprava::nova();
        let mut zberac = |s: Sprava| {
            let ma = s.pole(kt::POLE_ODTLACKU).unwrap_or("").to_string();
            posledna = s;
            Ok(if ma == kd::odtlacok(&zapis) { Vec::new() } else { zapis.clone() })
        };
        let o = opytaj_sa_na_tematicke(&mut zberac, Sprava::nova().s("meno", "x96"), &run);
        assert!(o.novy && o.dalej == OTAZKA_KAZDYCH);
        let r = o.riadok.unwrap();
        assert!(r.starts_with("tematické zoznamy zo zberača: súbor 29 B · odtlačok "), "{r}");
        assert!(!r.contains("ZIMA"));
        assert_eq!(mam(&run), p.odtlacok());
        let o = opytaj_sa_na_tematicke(&mut zberac, Sprava::nova(), &run);
        assert_eq!(o, Otazka { dalej: OTAZKA_KAZDYCH, riadok: None, novy: false });
        assert_eq!(posledna.pole("ziadost"), Some(kt::ZIADOST));
        let mut stary = |_: Sprava| -> Result<Vec<u8>, String> {
            Err(format!("zberač: {}", sklenik_korene::zber::BEZ_ZNACKY))
        };
        let o = opytaj_sa_na_tematicke(&mut stary, Sprava::nova(), &run);
        assert_eq!(o, Otazka { dalej: OTAZKA_STARY_ZBERAC, riadok: None, novy: false });
        let o = opytaj_sa_na_tematicke(&mut |_| Ok(b"OTZ1\x01\xff".to_vec()), Sprava::nova(), &run);
        assert!(o.riadok.unwrap().contains("odmietnuté") && !o.novy);
        assert_eq!(mam(&run), p.odtlacok(), "/run ostáva");
        // balík _domov v /run sa nedotkol (iný priečinok)
        assert!(!run.join("..").join("domov-nic").exists());
        let _ = std::fs::remove_dir_all(&run);
    }

    /// **H337:** otázka procesu 1 na miesto domácnosti: nové do `/run` (Domov ho prečíta), rovnaké bez zmeny, zmena
    /// na PC → nové, starý zberač o 10 min bez riadku, poškodené odmietnuté (`/run` ostáva); žiadosť `poloha`;
    /// riadky (idú aj zberaču) bez obce a súradníc; balík `_domov` v nadradenom priečinku sa nedotkne.
    #[test]
    fn h337_otazka_na_polohu() {
        let domov = docasny("run-domov-h337");
        zapis_prijate(&domov, &balik("Kino").do_bajtov()).unwrap();
        let balik_pred = std::fs::read(domov.join(SUBOR_BALIKA)).unwrap();
        let run = domov.join("poloha");
        let miesto = |obec: &str, s, d| kp::MiestoDomacnosti { poloha: kp::Poloha::nova(obec, s, d) };
        let m1 = miesto("Trnava", 48.37, 17.58);
        let na_pc = std::cell::RefCell::new(m1.clone());
        let mut posledna = Sprava::nova();
        let mut zberac = |s: Sprava| {
            let ma = s.pole(kp::POLE_ODTLACKU).unwrap_or("").to_string();
            posledna = s;
            Ok(kp::odpoved_krabicke(&na_pc.borrow(), &ma).0)
        };
        assert_eq!(poloha_z_pamate(&run), None, "nič v /run");
        let o = opytaj_sa_na_polohu(&mut zberac, Sprava::nova().s("meno", "x96"), &run);
        assert!(o.novy && o.dalej == OTAZKA_KAZDYCH);
        let r = o.riadok.unwrap();
        assert_eq!(
            r,
            format!("počasie zo zberača: miesto domácnosti áno · odtlačok {}", &m1.odtlacok()[..8])
        );
        assert!(!r.contains("Trnava") && !r.contains("48.4") && !r.contains("17.6"));
        assert_eq!(poloha_z_pamate(&run), Some((m1.clone(), m1.odtlacok())));
        let o = opytaj_sa_na_polohu(&mut zberac, Sprava::nova(), &run);
        assert_eq!(o, Otazka { dalej: OTAZKA_KAZDYCH, riadok: None, novy: false });
        // vlastník zmaže `_poloha.txt` na PC → „nič“ tiež príde (Domov nechá voľbu tak)
        *na_pc.borrow_mut() = kp::MiestoDomacnosti::default();
        let o = opytaj_sa_na_polohu(&mut zberac, Sprava::nova(), &run);
        assert!(
            o.novy && o.riadok.unwrap().starts_with("počasie zo zberača: bez miesta domácnosti · odtlačok ")
        );
        assert_eq!(posledna.pole("ziadost"), Some(kp::ZIADOST));
        assert_eq!(posledna.pole(kp::POLE_ODTLACKU), Some(m1.odtlacok().as_str()));
        assert_eq!(poloha_z_pamate(&run).unwrap().0, kp::MiestoDomacnosti::default());
        let mut stary = |_: Sprava| -> Result<Vec<u8>, String> {
            Err(format!("zberač: {}", sklenik_korene::zber::BEZ_ZNACKY))
        };
        let o = opytaj_sa_na_polohu(&mut stary, Sprava::nova(), &run);
        assert_eq!(o, Otazka { dalej: OTAZKA_STARY_ZBERAC, riadok: None, novy: false });
        let o = opytaj_sa_na_polohu(&mut |_| Ok(b"OPL1\x0191\n17.6\nX".to_vec()), Sprava::nova(), &run);
        assert!(o.riadok.unwrap().contains("odmietnuté") && !o.novy);
        assert_eq!(poloha_z_pamate(&run).unwrap().0, kp::MiestoDomacnosti::default(), "/run ostáva");
        // balík `_domov` v /run sa nezmenil (vlastné súbory v podpriečinku)
        assert_eq!(std::fs::read(domov.join(SUBOR_BALIKA)).unwrap(), balik_pred);
        assert_eq!(mam(&domov), kd::odtlacok(&balik_pred));
        let _ = std::fs::remove_dir_all(&domov);
    }

    /// **H212:** proces 1 pošle balík verejných zoznamov z `/run` zberaču: prijatý → súbor preč a riadok s počtami;
    /// starý zberač → riadok a pokus o hodinu (balík ostáva); chyba → o 5 min; neplatný balík preč; bez balíka nič.
    #[test]
    fn h212_posli_verejne_zberacu() {
        use sklenik_korene::verejne as kv;
        let run = docasny("run-verejne");
        let b = kv::Balik {
            subory: vec![kv::Subor {
                meno: "ZIMA".into(),
                text: "# Zima – odporúčania ORCHIDEA (výťah 11. 12. 2026, titulov 1, bez id 0)\r\n\
                       film | tmdb:771 | imdb:tt0099785 | Sám doma | 1990\r\n"
                    .into(),
            }],
        };
        let bez = posli_verejne(&mut |_| panic!("bez balíka sa nič neposiela"), Sprava::nova(), &run);
        assert_eq!(bez, Otazka { dalej: OTAZKA_KAZDYCH, riadok: None, novy: false });
        crate::s3_verejne::zapis_balik(&run, &b).unwrap();
        let subor = run.join(crate::s3_verejne::SUBOR_BALIKA);
        // starý zberač
        let mut stary = |_: Sprava| -> Result<Vec<u8>, String> {
            Err(format!("zberač: {}", sklenik_korene::zber::BEZ_ZNACKY))
        };
        let o = posli_verejne(&mut stary, Sprava::nova(), &run);
        assert_eq!(o.dalej, VEREJNE_STARY_ZBERAC);
        assert!(o.riadok.unwrap().contains("nepozná") && subor.exists());
        // chyba siete
        let o = posli_verejne(&mut |_| Err("spojenie: odmietnuté".into()), Sprava::nova(), &run);
        assert_eq!(o.dalej, OTAZKA_PO_CHYBE);
        assert!(subor.exists());
        // prijatý
        let mut poslane = Sprava::nova();
        let mut zberac = |s: Sprava| {
            poslane = s;
            Ok(b"ok suborov=1 zmenenych=1 titulov=1 bez_id=0".to_vec())
        };
        let o = posli_verejne(&mut zberac, Sprava::nova().s("meno", "x96"), &run);
        let r = o.riadok.unwrap();
        assert_eq!(r, "verejné zoznamy odovzdané zberaču: ok suborov=1 zmenenych=1 titulov=1 bez_id=0");
        assert_eq!((poslane.pole("ziadost"), poslane.pole("meno")), (Some(kv::ZIADOST), Some("x96")));
        assert_eq!(kv::Balik::z_bajtov(&poslane.obsah), Ok(b));
        assert!(!subor.exists() && !r.contains("ZIMA"));
        // neplatný balík
        std::fs::write(&subor, b"XXXX").unwrap();
        let o = posli_verejne(&mut |_| panic!("neplatný sa neposiela"), Sprava::nova(), &run);
        assert!(o.riadok.unwrap().contains("odmietnutý") && !subor.exists());
        let _ = std::fs::remove_dir_all(&run);
    }

    /// **H217:** proces 1 pošle žiadosť o krajiny zberaču (len druh a čísla) a odpoveď odovzdá vláknu S3; starý
    /// zberač → pokus o hodinu (žiadosť ostáva); chyba → o 5 min; neplatná žiadosť preč; bez žiadosti nič.
    /// **H254:** výmena označení – bez kľúča domácnosti nič; kľúč servera ide zberaču osolený; riadok do denníka
    /// len pri prijatých výsledkoch (inak raz za hodinu).
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h254_posli_oznacenia_osoleny_kluc() {
        use sklenik_korene::oznacenia_s3 as ko;
        let run = docasny("run-oznacenia");
        let k = ko::kluc_servera("http://192.168.1.10:8080");
        let z = ko::Ziadost { kluc: k.clone(), od: 0, nove: vec![] };
        crate::s3_krajiny::zapis_run(&run, crate::s3_krajiny::SUBOR_OZNACENI, &ko::ziadost_do_bajtov(&z))
            .unwrap();
        let o = posli_oznacenia(&mut |_| panic!("bez kľúča domácnosti nič"), Sprava::nova(), None, &run);
        assert_eq!(o.dalej, KRAJINY_KAZDYCH);
        let mut poslane = Vec::new();
        let mut zberac = |s: Sprava| {
            poslane = s.obsah.clone();
            Ok(ko::odpoved_do_bajtov(10, &[]))
        };
        let _ = posli_oznacenia(&mut zberac, Sprava::nova(), Some([7; 32]), &run);
        let p = ko::ziadost_z_bajtov(&poslane).unwrap();
        assert_eq!(p.kluc, ko::osolene(&[7; 32], &k));
        assert_ne!(p.kluc, k, "adresa sa nedá preskúšať bez kľúča domácnosti");
        // druhá výmena bez prijatých – bez riadku (súhrn raz za hodinu)
        crate::s3_krajiny::zapis_run(&run, crate::s3_krajiny::SUBOR_OZNACENI, &ko::ziadost_do_bajtov(&z))
            .unwrap();
        let o =
            posli_oznacenia(&mut |_| Ok(ko::odpoved_do_bajtov(10, &[])), Sprava::nova(), Some([7; 32]), &run);
        assert_eq!(o.riadok, None);
        let _ = std::fs::remove_dir_all(&run);
    }

    #[test]
    fn h217_posli_krajiny_zberacu() {
        use sklenik_korene::krajiny as kk;
        let run = docasny("run-krajiny");
        let bez = posli_krajiny(&mut |_| panic!("bez žiadosti sa nič neposiela"), Sprava::nova(), &run);
        assert_eq!(bez, Otazka { dalej: KRAJINY_KAZDYCH, riadok: None, novy: false });
        let z = b"film|tt0099785|771\nserial|-|1399\n".to_vec();
        crate::s3_krajiny::zapis_run(&run, crate::s3_krajiny::SUBOR_ZIADOSTI, &z).unwrap();
        let subor = run.join(crate::s3_krajiny::SUBOR_ZIADOSTI);
        let mut stary = |_: Sprava| -> Result<Vec<u8>, String> {
            Err(format!("zberač: {}", sklenik_korene::zber::BEZ_ZNACKY))
        };
        let o = posli_krajiny(&mut stary, Sprava::nova(), &run);
        assert_eq!(o.dalej, KRAJINY_STARY_ZBERAC);
        assert!(subor.exists());
        let o = posli_krajiny(&mut |_| Err("spojenie: odmietnuté".into()), Sprava::nova(), &run);
        assert_eq!(o.dalej, OTAZKA_PO_CHYBE);
        let mut poslane = Sprava::nova();
        let mut zberac = |s: Sprava| {
            poslane = s;
            Ok(b"film|tt0099785|771|US\nserial|-|1399|?\n".to_vec())
        };
        let o = posli_krajiny(&mut zberac, Sprava::nova().s("meno", "x96"), &run);
        assert_eq!(
            o.riadok.unwrap(),
            "krajiny pôvodu od zberača: titulov 2, s krajinou 1, nenájdených 0, zatiaľ nezistených 1"
        );
        assert_eq!((poslane.pole("ziadost"), poslane.pole("meno")), (Some(kk::ZIADOST), Some("x96")));
        assert_eq!(poslane.pole(sklenik_korene::jazyky::POLE_ZIADOSTI), Some("1"), "H428: aj jazyky");
        assert_eq!(poslane.obsah, z);
        assert!(!subor.exists());
        assert_eq!(
            crate::s3_krajiny::vezmi_odpoved(&run).unwrap(),
            b"film|tt0099785|771|US\nserial|-|1399|?\n"
        );
        // H428: novší zberač odpovie aj jazykmi – riadok s ich počtami, odpoveď vláknu S3 nezmenená
        crate::s3_krajiny::zapis_run(&run, crate::s3_krajiny::SUBOR_ZIADOSTI, &z).unwrap();
        let s_jazykmi = b"film|tt0099785|771|US|en|Invented%20Title\nserial|-|1399|?|?|-\n".to_vec();
        let o = posli_krajiny(&mut |_| Ok(s_jazykmi.clone()), Sprava::nova(), &run);
        assert_eq!(
            o.riadok.unwrap(),
            "krajiny pôvodu od zberača: titulov 2, s krajinou 1, nenájdených 0, zatiaľ nezistených 1; jazyk \
             originálu: s jazykom 1, nenájdených 0, zatiaľ nezistených 1"
        );
        assert_eq!(crate::s3_krajiny::vezmi_odpoved(&run).unwrap(), s_jazykmi);
        // H220: neplatné riadky (napr. meno titulu a cesta) zberaču nejdú – len overené riadky titulov
        std::fs::write(&subor, "film|tt0099785|771\nTitul X|/media/titul x.mkv\n").unwrap();
        let mut obsah = Vec::new();
        let mut zberac = |s: Sprava| -> Result<Vec<u8>, String> {
            obsah = s.obsah;
            Ok(Vec::new())
        };
        let _ = posli_krajiny(&mut zberac, Sprava::nova(), &run);
        assert_eq!(obsah, b"film|tt0099785|771\n");
        let _ = crate::s3_krajiny::vezmi_odpoved(&run);
        std::fs::write(&subor, [0xff, 0xfe]).unwrap();
        let o = posli_krajiny(&mut |_| panic!("neplatná sa neposiela"), Sprava::nova(), &run);
        assert!(o.riadok.unwrap().contains("odmietnutá") && !subor.exists());
        let _ = std::fs::remove_dir_all(&run);
    }

    /// **H206:** Domov – pravidlá z `/run` na kartu do `tematicke-1|2` (sloty balíka `zberac-1|2` nevzniknú), ďalší štart
    /// z karty, „súbor nie je“ = zabudované; `Debug` bez obsahu.
    #[test]
    fn h206_tematicke_karta_a_run() {
        let (k, run) = (docasny("karta-tem"), docasny("run-tem2"));
        let karta = Priecinok(k.clone());
        assert_eq!(tematicke_pri_starte(Some(&karta), &run), None, "nič nikde");
        let p = kt::Pravidla { text: Some("ZIMA | Zima | 1.12.–jar-1\r\n".into()) };
        zapis_prijate(&run, &p.do_bajtov()).unwrap();
        let n = prevezmi_tematicke(Some(&karta), &run, "").unwrap();
        assert_eq!(n.text, p.text);
        assert!(n.riadky[0].ends_with("uložené na kartu"), "{:?}", n.riadky);
        assert!(!format!("{n:?}").contains("ZIMA"));
        assert!(prevezmi_tematicke(Some(&karta), &run, &n.odtlacok).is_none(), "bez zmeny");
        assert!(k.join("tematicke-1").exists() && !k.join("zberac-1").exists());
        assert_eq!(kd::citaj_pamat(&k), None, "balík _domov na karte nevznikol");
        let _ = std::fs::remove_dir_all(&run);
        let n = tematicke_pri_starte(Some(&karta), &run).unwrap();
        assert_eq!(n.text, p.text);
        assert_eq!(mam(&run), p.odtlacok(), "odtlačok karty pre proces 1");
        zapis_prijate(&run, &kt::Pravidla::default().do_bajtov()).unwrap();
        let n = tematicke_pri_starte(Some(&karta), &run).unwrap();
        assert_eq!(n.text, None);
        let _ = std::fs::remove_dir_all(&k);
        let _ = std::fs::remove_dir_all(&run);
    }
}

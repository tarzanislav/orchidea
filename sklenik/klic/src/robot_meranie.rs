//! **H462 – robot „typický deň“ na meranie požiadaviek na server S3** (autor servera Kinovne sa 26. 12. 2026
//! sťažoval na počet požiadaviek; vlastník chce poslať objektívne denné štatistiky – 1 krabička aj všetky – a sám
//! krabičky nevie používať opakovateľne). Robot je časť Hýfy: ten istý proces `hyfa` (argument `--meranie=`),
//! klávesy idú tou istou cestou ako ovládač televízora (`KLUC …` → KLÍČ → Domov ako `CEC <kód>`), Domov ani
//! prehrávač nepoznajú rozdiel. **Televízor neovláda** (kým krabičku riadi robot, KLÍČ televízoru nepošle žiadne CEC
//! – [`bez_cec_tv`]) a **nepotrebuje obraz** (beží aj s vypnutým televízorom a na umelom monitore HDMI).
//!
//! **Zapína sa jednou voľbou** `robot_meranie=ano` v SKLENIK.TXT (predvolene vypnutý; pri `rezim=pouzivatel` – kľúč
//! kamaráta – nikdy, okrem skúšobného kanála `kanal_pouzivatel=skuska`, H474). Voliteľne `robot_rozvrh=7:30,10:00,15:00,18:30,4:00` (ráno, dopoludnie, popoludnie, večer,
//! reštart; `-` blok vynechá) alebo `robot_rozvrh=skuska` – krátka skúška po štarte ([`BLOK_SKUSKA`], H488). Kým je zapnutý, nahrádza bežnú Hýfu (skúšobné filmy H308 nebežia).
//!
//! **Rozvrh dňa (vlastník 26. 12. 21:10–22:06)** – každý blok raz denne, ľudské tempo (1–3 s medzi klávesmi, pár
//! sekúnd „rozmýšľania“), **medzi blokmi pohotovosť** (Vypnúť z ponuky napájania ako človek; robot krabičku na
//! začiatku ďalšieho bloku sám prebudí – [`kluc_klica`]):
//! - **ráno** – rad Pokračovať v sledovaní (podľa id radu) → 10 min;
//! - **dopoludnie** – epizóda seriálu do konca → Ďalší diel 3 min; ZLATÝ FOND (menom) prechádzanie; rad Novo pridané;
//! - **popoludnie („deti“)** – zoznam ROZPRÁVKY (menom) → 3 detaily bez prehrania → jedna rozprávka celá;
//! - **večer** – (1) Filmy → druhá obrazovka → 3 filmy, prvé dva po 2 min, tretí celý (pauza 10 min, posuny);
//!   (2) Hľadať → pojem podľa dátumu → film do **štvrtiny jeho dĺžky z detailu**; (3) Filtre náhodného výberu → žáner
//!   podľa dátumu → návrhy 3× → tretí celý → filtre späť „Všetky“ (samostatný úkon); (4) rad Novo pridané → prvá
//!   karta za viditeľnými → 2 min;
//! - **4:00 reštart** z ponuky (bezpečný reštart H396, len po aspoň hodine behu), **4:10 pohotovosť** na noc.
//!
//! **Cesty bez hádania:** robot číta stav obrazovky Kinovne ([`obrazovka`], zapisuje proces TV) – položku menu a rad
//! vyberie menom, overí obrazovku, zameranie, panel; keď stav nesedí, krok vynechá. **Žiadne opakovanie pri chybe**
//! (`HYFA scenar=typicky_den … vysledok=vynechane dovod=…`). Na konci bloku a dňa riadok `ROBOT_MERANIE den=… blok=…
//! uspesnych= vynechanych= dovody=…`. **Človek má prednosť** (30 min po stlačení), **teplo má prednosť** (núdza
//! strážcu tepla film zastaví), novú verziu robot nezdržiava.
//!
//! **Meranie:** požiadavky robota sa rátajú **ako človek** (strop človeka); v `S3_POZIADAVKY` (pri robotovi aj
//! s nulami) a `S3_POZIADAVKY_DEN` ich ukazuje pole `robot=`.

use crate::hyfa::{Kluc, StavKlica};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub mod obrazovka;
mod scenar;
#[cfg(test)]
mod skusky;
#[cfg(test)]
mod skusky_obrazoviek;
mod stroj;

pub use stroj::Stroj;

/// Bloky dňa (meno do denníka): štyri bloky domácnosti, reštart krabičky a po ňom pohotovosť na noc; mimo rozvrhu
/// krátka skúška ([`BLOK_SKUSKA`]).
pub const BLOKY: [&str; 7] = ["rano", "dopoludnie", "popoludnie", "vecer", "restart", "noc", "skuska"];
/// Index bloku reštartu a nočnej pohotovosti (10 min po reštarte).
pub const BLOK_RESTART: usize = 4;
pub const BLOK_NOC: usize = 5;
/// **H488 – krátka skúška robota** (`robot_rozvrh=skuska`): raz po štarte krabičky všetky úkony dňa za sebou, filmy
/// najviac 2 min, potom pohotovosť a nič viac. Do hodiny ukáže, či robot na tejto krabičke Kinovňu naozaj ovláda.
pub const BLOK_SKUSKA: usize = 6;
pub const DLZKA_SKUSKY_MIN: u32 = 120;
/// Hodnota `robot_rozvrh=` pre krátku skúšku.
pub const SKUSKA: &str = "skuska";
/// Predvolené začiatky blokov (minúty dňa): 7:30, 10:00, 15:00, 18:30, reštart 4:00, noc 4:10.
pub const PREDVOLENY_ROZVRH: [Option<u32>; 6] =
    [Some(450), Some(600), Some(900), Some(1110), Some(240), Some(250)];
/// Najdlhšie trvanie bloku (min) – po ňom robot nový úkon nezačne (najneskôr začiatok ďalšieho bloku).
pub const DLZKA_BLOKU_MIN: [u32; 6] = [30, 75, 180, 300, 10, 15];
/// Reštart len keď krabička beží aspoň toľko (po reštarte sa nezopakuje – `/run` sa reštartom vymaže).
pub const RESTART_PO_BEHU_S: u64 = 3600;
/// Blok začne najneskôr toľko minút po svojom čase (reštart krabičky neskôr blok v ten deň už nespustí).
pub const OKNO_ZACIATKU_MIN: u32 = 45;

static ZAPNUTE: AtomicBool = AtomicBool::new(false);
static ROZVRH: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Je robot na meranie zapnutý (posledný krok KLÍČA)? Proces 1 – značka robota pre strážcu S3.
pub fn zapnute() -> bool {
    ZAPNUTE.load(Ordering::Relaxed)
}

/// Rozvrh z `robot_rozvrh=` (minúty dňa – ráno, dopoludnie, popoludnie, večer, reštart; `-` alebo chyba = blok bez
/// času; chýbajúci reštart = 4:00; prázdne = predvolený). Noc (pohotovosť po reštarte) = reštart + 10 min.
pub fn rozvrh(t: &str) -> [Option<u32>; 6] {
    let t = t.trim();
    if t.is_empty() || t == "predvolene" {
        return PREDVOLENY_ROZVRH;
    }
    if t == SKUSKA {
        return [None; 6];
    }
    let mut r = [None; 6];
    let casti: Vec<&str> = t.split(',').collect();
    if casti.len() < 5 {
        r[BLOK_RESTART] = PREDVOLENY_ROZVRH[BLOK_RESTART];
    }
    for (i, c) in casti.into_iter().take(5).enumerate() {
        r[i] = c.trim().split_once(':').and_then(|(h, m)| {
            let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
            (h < 24 && m < 60).then_some(h * 60 + m)
        });
    }
    r[BLOK_NOC] = r[BLOK_RESTART].map(|m| (m + 10) % 1440);
    r
}

/// **KLÍČ:** účinný režim Hýfy – `robot_meranie=ano` (TV krabička, nie obraz u používateľa) = plná Hýfa so
/// scenárom merania aj bez obrazu a bez pokynu zberača; **H488:** to isté na diaľku (`hyfa_krabicky=05:robot` alebo
/// `05:robot-skuska` v HYFA.TXT), karta sa nemení – `robot_meranie=nie` alebo `hyfa=nie` na karte je veto; inak ako doteraz ([`crate::hyfa::ucinny_rezim`],
/// [`crate::hyfa::ucinny_rezim_pouzivatela`]).
pub fn rezim(
    n: Option<&sklenik_karta::NastavenieZariadenia>,
    dialka: Option<sklenik_korene::hyfa::RezimHyfy>,
    tv: bool,
    obraz: bool,
) -> (sklenik_korene::hyfa::RezimHyfy, &'static str) {
    let karta = n.and_then(|n| n.robot);
    let pouzivatel = n.is_some_and(|n| n.pouzivatel);
    // H474: obraz u používateľa na skúšobnom kanáli (kľúč vlastníka 02, `kanal_pouzivatel=skuska`) robota smie –
    // vlastník meria práve túto krabičku; kľúč kamaráta (stabilný kanál) nikdy
    let skuska = n.is_some_and(|n| n.kanal_pouzivatel_skuska == Some(true));
    let na_karte = n.and_then(|n| n.robot_meranie);
    use sklenik_korene::hyfa::RezimHyfy as R;
    // obraz u používateľa zberač nemá, na diaľku sa robot nezapne nikdy
    let na_dialku = !pouzivatel
        && matches!(dialka, Some(R::Robot | R::RobotSkuska))
        && na_karte.is_none()
        && karta != Some(false);
    let meranie = tv && ((!pouzivatel || skuska) && na_karte == Some(true) || na_dialku);
    ZAPNUTE.store(meranie, Ordering::Relaxed);
    znacka_zapnute(meranie);
    if meranie {
        let r = match dialka {
            Some(R::RobotSkuska) if na_dialku => SKUSKA.to_string(),
            _ => n.and_then(|n| n.robot_rozvrh.clone()).unwrap_or_default(),
        };
        *crate::posledna_sanca::zamkni(&ROZVRH) = r;
        return (sklenik_korene::hyfa::RezimHyfy::Plna, "robot_meranie");
    }
    if pouzivatel {
        crate::hyfa::ucinny_rezim_pouzivatela(karta, tv)
    } else {
        crate::hyfa::ucinny_rezim(karta, dialka, tv, obraz)
    }
}

/// Argument procesu `hyfa` pre robota na meranie (`None` = bežná Hýfa).
pub fn argument() -> Option<String> {
    zapnute().then(|| {
        let r = crate::posledna_sanca::zamkni(&ROZVRH).clone();
        format!("--meranie={}", if r.is_empty() { "predvolene" } else { r.as_str() })
    })
}

/// **Brána klávesov robota na meranie:** ako človek – bez okna domácnosti, koordinácie a pokynu zberača (robot je
/// „domácnosť“); prednosť má Domov, človek (30 min), teplo, nová verzia a prvé párovanie zoznamov S3.
pub fn brana(s: &StavKlica, od_cloveka: Option<Duration>) -> (bool, &'static str, bool) {
    if !s.domov_bezi {
        return (false, "domov", false);
    }
    if od_cloveka.is_some_and(|d| d < crate::hyfa::PAUZA_PO_CLOVEKU) {
        return (false, "clovek", false);
    }
    if s.nudza {
        return (false, "nudza", true);
    }
    if s.aktualizacia {
        return (false, "aktualizacia", true);
    }
    if s.s3_priprava {
        return (false, "s3_priprava", true);
    }
    (true, "-", true)
}

/// **H462:** značka „robot na meranie zapnutý“ v RAM (proces 1 → proces TV: hodinový riadok aj pri nulách).
pub const ZNACKA_ZAPNUTE: &str = "/run/sklenik/robot-meranie-zapnute";

/// Zapíše alebo zmaže značku pri zmene voľby (proces 1; v skúškach nie).
fn znacka_zapnute(zapnute: bool) {
    static BOLO: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);
    let mut b = crate::posledna_sanca::zamkni(&BOLO);
    if *b == Some(zapnute) || cfg!(test) {
        return;
    }
    *b = Some(zapnute);
    let _ =
        if zapnute { std::fs::write(ZNACKA_ZAPNUTE, b"1\n") } else { std::fs::remove_file(ZNACKA_ZAPNUTE) };
}

/// Proces TV: je robot na meranie zapnutý (značka v RAM)?
pub fn zapnute_v_tv() -> bool {
    !cfg!(test) && std::fs::metadata(ZNACKA_ZAPNUTE).is_ok()
}

// ------------------------------------------------------------------ proces 1: napájanie, prebudenie, CEC

static POSLEDNY_ROBOT: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
static POSLEDNY_CLOVEK: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
static NAPAJANIE: AtomicBool = AtomicBool::new(false);
static PREBUD: AtomicBool = AtomicBool::new(false);
/// Odpoveď ponuky vypnutia platí od robota toľko po jeho poslednom klávese.
const ODPOVED_ROBOTA: Duration = Duration::from_secs(120);

/// KLÍČ pustil kláves robota na meranie.
pub fn robot_klaves() {
    *crate::posledna_sanca::zamkni(&POSLEDNY_ROBOT) = Some(std::time::Instant::now());
}

/// Človek stlačil ovládač (KLÍČ – `RiadenieHyfy::clovek`).
pub fn clovek() {
    *crate::posledna_sanca::zamkni(&POSLEDNY_CLOVEK) = Some(std::time::Instant::now());
}

/// Posledná činnosť je robota (nie človeka) a robot je zapnutý.
fn riadi_robot() -> Option<std::time::Instant> {
    let r = (*crate::posledna_sanca::zamkni(&POSLEDNY_ROBOT))?;
    let c = *crate::posledna_sanca::zamkni(&POSLEDNY_CLOVEK);
    (zapnute() && c.is_none_or(|c| c < r)).then_some(r)
}

/// **KLÍČ:** kláves robota, ktorý vybaví sám (napájanie, prebudenie) – `true` = nejde Domovu.
pub fn kluc_klica(k: Kluc, meranie: bool, smie: bool) -> bool {
    match k {
        Kluc::Napajanie => {
            if meranie && smie {
                robot_klaves();
                NAPAJANIE.store(true, Ordering::Relaxed);
            }
            true
        }
        Kluc::Prebud => {
            if meranie {
                robot_klaves();
                PREBUD.store(true, Ordering::Relaxed);
            }
            true
        }
        _ => false,
    }
}

/// Robot „stlačil napájanie“ (jednorazovo) – Domov ukáže ponuku vypnutia.
pub fn vezmi_napajanie() -> bool {
    NAPAJANIE.swap(false, Ordering::Relaxed)
}

/// Robot žiada prebudenie z pohotovosti (jednorazovo).
pub fn vezmi_prebudenie() -> bool {
    PREBUD.swap(false, Ordering::Relaxed)
}

/// Odpoveď ponuky vypnutia (Vypnúť, Reštartovať) je od robota na meranie – platí ako od človeka.
pub fn robot_vypina() -> bool {
    riadi_robot().is_some_and(|r| r.elapsed() < ODPOVED_ROBOTA)
}

/// Krabičku riadi robot na meranie – televízoru žiadne CEC (zapnutie, pohotovosť), kým nestlačí človek.
pub fn bez_cec_tv() -> bool {
    riadi_robot().is_some()
}

/// Súbor hotových blokov (deň a blok) – reštart procesu Hýfy blok v ten deň nezopakuje.
const SUBOR_HOTOVE: &str = "/run/sklenik/robot-meranie.txt";

/// Proces `hyfa --hyfa --meranie=<rozvrh>`: riadky od KLÍČA na vstupe, klávesy a riadky `HYFA` na výstupe.
pub fn prikaz(rozvrh_text: &str) -> i32 {
    use std::io::{BufRead, Write};
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let _ = std::thread::Builder::new().name("robot-vstup".into()).spawn(move || {
        for r in std::io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(r).is_err() {
                return;
            }
        }
    });
    let start = std::time::Instant::now();
    let mut s = Stroj::novy(rozvrh(rozvrh_text));
    s.nastav_skusku(rozvrh_text.trim() == SKUSKA);
    s.nacitaj_hotove(&std::fs::read_to_string(SUBOR_HOTOVE).unwrap_or_default());
    let mut hotove = s.hotove_text();
    let mut out = std::io::stdout().lock();
    let mut stav_cas = None;
    loop {
        let teraz = start.elapsed().as_millis() as u64;
        let den = crate::aktualizacia_pouzivatel::miestny_cas().map(|m| m.div_euclid(86_400));
        // stav obrazovky Kinovne od procesu TV (len pri zmene súboru)
        let cas = std::fs::metadata(obrazovka::SUBOR).and_then(|m| m.modified()).ok();
        if cas.is_some() && cas != stav_cas {
            stav_cas = cas;
            if let Ok(t) = std::fs::read_to_string(obrazovka::SUBOR) {
                s.obrazovka(&t, teraz);
            }
        }
        let beh = std::fs::read_to_string("/proc/uptime")
            .ok()
            .and_then(|t| t.split('.').next().and_then(|x| x.parse::<u64>().ok()));
        s.nastav_beh_s(beh);
        s.tik(teraz, den);
        if s.hotove_text() != hotove {
            hotove = s.hotove_text();
            let _ = std::fs::write(SUBOR_HOTOVE, &hotove);
        }
        for v in s.vezmi() {
            let r = match v {
                crate::hyfa::Vystup::Kluc(k) => format!("KLUC {}", k.meno()),
                crate::hyfa::Vystup::Riadok(r) => r,
            };
            if writeln!(out, "{r}").and_then(|()| out.flush()).is_err() {
                return 0;
            }
        }
        let teraz = start.elapsed().as_millis() as u64;
        let cakat = s.termin(teraz).saturating_sub(teraz).clamp(50, 30_000);
        match rx.recv_timeout(Duration::from_millis(cakat)) {
            Ok(r) => {
                s.vstup(&r, start.elapsed().as_millis() as u64);
                while let Ok(r) = rx.try_recv() {
                    s.vstup(&r, start.elapsed().as_millis() as u64);
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return 0,
        }
    }
}

/// Písmeno → číslica ovládača a počet stlačení (ITU-T E.161 – prvé znaky skupín sú rovnaké vo všetkých rozloženiach).
pub fn t9(c: char) -> Option<(u8, usize)> {
    const SKUPINY: [&str; 8] = ["abc", "def", "ghi", "jkl", "mno", "pqrs", "tuv", "wxyz"];
    SKUPINY.iter().enumerate().find_map(|(i, s)| s.find(c).map(|p| (i as u8 + 2, p + 1)))
}

/// Klávesy jedného písmena (`None` – znak mimo a–z).
pub fn klavesy_pismena(c: char) -> Option<Vec<Kluc>> {
    t9(c).map(|(d, n)| vec![Kluc::Cislica(d); n])
}

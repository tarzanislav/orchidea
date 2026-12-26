//! **H462 – robot „typický deň“ na meranie požiadaviek na server S3** (autor servera Kinovne sa 26. 12. 2026
//! sťažoval na počet požiadaviek; vlastník chce poslať objektívne denné štatistiky – 1 krabička aj všetky – a sám
//! krabičky nevie používať opakovateľne). Robot je časť Hýfy: ten istý proces `hyfa` (argument `--meranie=`),
//! klávesy idú tou istou cestou ako ovládač televízora (`KLUC …` → KLÍČ → Domov ako `CEC <kód>`), Domov ani
//! prehrávač nepoznajú rozdiel. **Televízor neovláda** (žiadny príkaz CEC do televízora – kláves ide len Domovu
//! krabičky) a **nepotrebuje obraz** (beží aj s vypnutým televízorom a na umelom monitore HDMI).
//!
//! **Zapína sa jednou voľbou** `robot_meranie=ano` v SKLENIK.TXT (predvolene vypnutý; pri `rezim=pouzivatel` – kľúč
//! kamaráta – nikdy). Voliteľne `robot_rozvrh=7:30,10:00,15:00,18:30` (ráno, dopoludnie, popoludnie, večer; `-`
//! blok vynechá). Kým je zapnutý, nahrádza bežnú Hýfu (skúšobné filmy H308 nebežia).
//!
//! **Rozvrh dňa (vlastník 26. 12. 21:10–21:15, prázdninový test)** – každý blok raz denne, ľudské tempo (1–3 s
//! medzi klávesmi, pár sekúnd „rozmýšľania“ na obrazovkách), medzi blokmi nečinnosť (obraz zhasne sám):
//! - **ráno** – Kinovňa → Pokračovať v sledovaní (prvý rad domova) → 10 min → Domov;
//! - **dopoludnie** – epizóda seriálu do konca → Ďalší diel 3 min; ZLATÝ FOND (tematický zoznam) len prechádzanie;
//!   prechádzanie radu Novo pridané;
//! - **popoludnie („deti“)** – zoznam ROZPRÁVKY → 3 detaily bez prehrania → jedna rozprávka celá;
//! - **večer** – (1) Filmy → druhá obrazovka → 3 filmy, prvé dva po 2 min, tretí celý (s pauzou 10 min a posunmi);
//!   (2) Hľadať → pojem (5 písmen, podľa dátumu) → film do štvrtiny (~25 min **\[H\]** – dĺžku filmu robot nevidí);
//!   (3) Filtre náhodného výberu → žáner (podľa dátumu) → Náhodný výber 3× → tretí návrh celý → filtre späť
//!   „Všetky“ (samostatný úkon – aj po chybe); (4) Domov Kinovne → rad Novo pridané → 10× ▶ (za plagáty viditeľné po otvorení) → film 2 min.
//!
//! **Žiadne opakovanie pri chybe:** keď niečo nevyjde (Domov neodpovie, detail sa neotvorí, film nezačne), úkon sa
//! vynechá, zapíše sa (`HYFA scenar=typicky_den … vysledok=vynechane dovod=…`) a robot ide na ďalší. **Človek má
//! prednosť** (30 min po stlačení – brána KLÍČA), **teplo má prednosť** (núdza strážcu tepla film zastaví), novú
//! verziu robot nezdržiava.
//!
//! **Meranie:** požiadavky robota sa rátajú **ako človek** (strop človeka – nie robotí strop 30/deň, inak by meranie
//! skreslil strop); v `S3_POZIADAVKY` a `S3_POZIADAVKY_DEN` ich ukazuje pole `robot=` (značka
//! [`crate::s3_strazca::ZNACKA_MERANIA`]).

use crate::hyfa::{Kluc, StavKlica};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

mod scenar;
#[cfg(test)]
mod skusky;
mod stroj;

pub use stroj::Stroj;

/// Bloky dňa (meno do denníka).
pub const BLOKY: [&str; 4] = ["rano", "dopoludnie", "popoludnie", "vecer"];
/// Predvolené začiatky blokov (minúty dňa): 7:30, 10:00, 15:00, 18:30.
pub const PREDVOLENY_ROZVRH: [Option<u32>; 4] = [Some(450), Some(600), Some(900), Some(1110)];
/// Najdlhšie trvanie bloku (min) – po ňom robot nový úkon nezačne (najneskôr začiatok ďalšieho bloku).
pub const DLZKA_BLOKU_MIN: [u32; 4] = [30, 75, 180, 300];
/// Blok začne najneskôr toľko minút po svojom čase (reštart krabičky neskôr blok v ten deň už nespustí).
pub const OKNO_ZACIATKU_MIN: u32 = 45;

static ZAPNUTE: AtomicBool = AtomicBool::new(false);
static ROZVRH: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Je robot na meranie zapnutý (posledný krok KLÍČA)? Proces 1 – značka robota pre strážcu S3.
pub fn zapnute() -> bool {
    ZAPNUTE.load(Ordering::Relaxed)
}

/// Rozvrh z `robot_rozvrh=` (minúty dňa; `-` alebo chyba = blok bez času; prázdne = predvolený).
pub fn rozvrh(t: &str) -> [Option<u32>; 4] {
    let t = t.trim();
    if t.is_empty() || t == "predvolene" {
        return PREDVOLENY_ROZVRH;
    }
    let mut r = [None; 4];
    for (i, c) in t.split(',').take(4).enumerate() {
        r[i] = c.trim().split_once(':').and_then(|(h, m)| {
            let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
            (h < 24 && m < 60).then_some(h * 60 + m)
        });
    }
    r
}

/// **KLÍČ:** účinný režim Hýfy – `robot_meranie=ano` (TV krabička, nie obraz u používateľa) = plná Hýfa so
/// scenárom merania aj bez obrazu a bez pokynu zberača; inak ako doteraz ([`crate::hyfa::ucinny_rezim`],
/// [`crate::hyfa::ucinny_rezim_pouzivatela`]).
pub fn rezim(
    n: Option<&sklenik_karta::NastavenieZariadenia>,
    dialka: Option<sklenik_korene::hyfa::RezimHyfy>,
    tv: bool,
    obraz: bool,
) -> (sklenik_korene::hyfa::RezimHyfy, &'static str) {
    let karta = n.and_then(|n| n.robot);
    let pouzivatel = n.is_some_and(|n| n.pouzivatel);
    let meranie = tv && !pouzivatel && n.and_then(|n| n.robot_meranie) == Some(true);
    ZAPNUTE.store(meranie, Ordering::Relaxed);
    if meranie {
        let r = n.and_then(|n| n.robot_rozvrh.clone()).unwrap_or_default();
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
    s.nacitaj_hotove(&std::fs::read_to_string(SUBOR_HOTOVE).unwrap_or_default());
    let mut hotove = s.hotove_text();
    let mut out = std::io::stdout().lock();
    loop {
        let teraz = start.elapsed().as_millis() as u64;
        let den = crate::aktualizacia_pouzivatel::miestny_cas().map(|m| m.div_euclid(86_400));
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

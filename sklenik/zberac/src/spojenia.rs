//! A3: správy o spojení – zberač meraní ohlási krabičku, ktorá sa dlho neozvala, a jej návrat.
//!
//! Nečinná krabička sa pýta zberača na novú verziu raz za 10 min (R264; H302 vývojový režim – `kontrola_ponuky`,
//! v bežnom režime `aktualizacie=bezne` len raz za 12 h) a počas merania posiela záznamy – ticho dlhšie ako [`TICHO`] preto znamená vypnutú krabičku, výpadok siete alebo zamrznutie. Sleduje sa
//! len krabička, ktorá sa od štartu zberača aspoň raz ozvala (vypnutá pred štartom nevyvolá poplach). Hlásenie ide
//! do okna (denníka) a do `_prehlad.txt`, každé raz; návrat sa ohlási tiež raz.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Ticho, po ktorom zberač krabičku ohlási (3 vynechané otázky na novú verziu vo vývojovom režime, H302).
pub const TICHO: Duration = Duration::from_secs(30 * 60);

/// Stav spojení pre okno na PC (karta Prehľad, 1. 12. 2026): server pri každej zmene a aspoň každých
/// [`OBNOVA`] pripíše riadok `RRRR-MM-DD HH:MM · spojenie: …`. Súbor sa len predlžuje – synchronizácia (A11)
/// prenáša prírastky. Dôvod: súhrn vlákna E z 19:35 ukazoval o 23:47 ešte „03 sa neozýva“ – okno potrebuje živý stav.
pub const SUBOR: &str = "_spojenia.txt";
/// Najdlhšia pauza medzi riadkami stavu spojení (aj bez zmeny).
pub const OBNOVA: Duration = Duration::from_secs(10 * 60);

/// A3b: hlásenie KLÍČA, ktoré krabička pošle raz za každý štart (stav jadra pre hybrid, `hybrid.rs`
/// `jadro_ohlasene` – vlákno F). Zberač podľa neho pozná, že sa krabička práve spustila.
pub const ZNAK_STARTU: &str = "hybrid – jadro:";
/// A3b: hlásenia KLÍČA pred plánovaným reštartom do novej verzie (`aktualizacia.rs`, R264) – takýto štart je ohlásený.
pub const ZNAKY_RESTARTU: [&str; 2] = ["pripravená na karte – reštart", "reštart do verzie"];
/// Najkratšie ticho, ktoré môže byť reštartom (krabička sa spúšťa dlhšie) – kratšie medzery medzi správami po štarte
/// nie sú ticho pred štartom (3. 12. 2026: „znova sa spustila 0 s po predošlej správe“ pri každej aktualizácii).
pub const NAJKRATSIE_TICHO: Duration = Duration::from_secs(15);
/// Ako dlho po ohlásení platí reštart za ohlásený (reštart „po meraní“ príde až po skončení merania).
pub const OHLASENY_RESTART: Duration = Duration::from_secs(60 * 60);
/// Štart do tohto času od predošlej správy = krabička sa reštartovala hneď (pád, strážny časovač, kolísanie napájania).
pub const RYCHLY_RESTART: Duration = Duration::from_secs(3 * 60);

#[derive(Debug, Clone)]
struct Stav {
    posledne: Instant,
    cas: String,
    hlasena: bool,
    /// Najdlhšie ticho (≥ [`NAJKRATSIE_TICHO`]) od predošlého štartu – ako dlho krabička mlčala pred štartom (A3b).
    ticho: Option<Duration>,
    /// Kedy krabička ohlásila reštart do novej verzie (A3b).
    restart: Option<Instant>,
}

/// Posledné spojenie každej krabičky (podľa mena priečinka – číslo a názov zo `_zariadenia.txt`).
#[derive(Debug, Default)]
pub struct Spojenia {
    mapa: Mutex<HashMap<String, Stav>>,
}

fn minuty(d: Duration) -> u64 {
    d.as_secs() / 60
}

impl Spojenia {
    /// Krabička `kto` sa ozvala v čase `cas` (text pre ľudí). Vráti text návratu, ak bola ohlásená ako chýbajúca.
    pub fn ozvala_sa(&self, kto: &str, teraz: Instant, cas: &str) -> Option<String> {
        let mut m = self.mapa.lock().ok()?;
        let predosly = m.get(kto).cloned();
        let medzera = predosly.as_ref().map(|p| teraz.saturating_duration_since(p.posledne));
        let ticho = predosly.as_ref().and_then(|p| p.ticho);
        let novy = Stav {
            posledne: teraz,
            cas: cas.to_string(),
            hlasena: false,
            ticho: match (ticho, medzera) {
                (t, Some(m)) if m >= NAJKRATSIE_TICHO && t.is_none_or(|t| m > t) => Some(m),
                (t, _) => t,
            },
            restart: predosly.as_ref().and_then(|p| p.restart),
        };
        m.insert(kto.to_string(), novy);
        let stary = predosly?;
        stary.hlasena.then(|| {
            format!(
                "{kto}: znova sa ozvala po {} min ticha (A3)",
                minuty(teraz.saturating_duration_since(stary.posledne))
            )
        })
    }

    /// Krabička známa zo skladu sa sleduje aj bez správy od štartu zberača (2. 12. 2026: 04 RPi 3 B+ plastová
    /// krabička mlčala od 3:48, server sa o 9:24 vymenil a stav spojení ju potom vôbec nezahŕňal). `pred` = koľko
    /// pred `teraz` sa ozvala naposledy (z denníka), `cas` = ten čas pre ľudí. Ak sa už ozvala, nič nezmení.
    /// `hlasena` = ticho už ohlásil predošlý zberač (druhé hlásenie po výmene servera netreba).
    pub fn ocakavaj(&self, kto: &str, teraz: Instant, pred: Duration, cas: &str, hlasena: bool) {
        if let Ok(mut m) = self.mapa.lock() {
            m.entry(kto.to_string()).or_insert(Stav {
                posledne: teraz.checked_sub(pred).unwrap_or(teraz),
                cas: cas.to_string(),
                hlasena,
                ticho: None,
                restart: None,
            });
        }
    }

    /// A3b: krabička ohlásila reštart do novej verzie ([`ZNAKY_RESTARTU`]); `teraz` môže byť aj čas z denníka (server
    /// sa medzitým sám vymenil a stav by inak stratil).
    pub fn ohlaseny_restart(&self, kto: &str, teraz: Instant) {
        if let Ok(mut m) = self.mapa.lock()
            && let Some(s) = m.get_mut(kto)
        {
            s.restart = Some(teraz);
        }
    }

    /// A3b: krabička sa spustila ([`ZNAK_STARTU`], volať po [`Spojenia::ozvala_sa`] pre tú istú správu). Vráti
    /// hlásenie, ak štart nebol ohlásený reštartom do novej verzie (2. 12. 2026: 04 RPi 3 B+ plastová krabička sa o
    /// 3:48 spustila dvakrát za 27 s a potom zhasla – povytiahnutá zástrčka; videli sme to až po hodinách ticha).
    /// Ticho pred štartom = najdlhšia medzera medzi správami od predošlého štartu (po štarte krabička pošle viac správ
    /// tesne za sebou); bez ticha aspoň [`NAJKRATSIE_TICHO`] nič.
    pub fn start(&self, kto: &str, teraz: Instant) -> Option<String> {
        let mut m = self.mapa.lock().ok()?;
        let s = m.get_mut(kto)?;
        let ticho = s.ticho.take();
        if let Some(r) = s.restart.take()
            && teraz.saturating_duration_since(r) <= OHLASENY_RESTART
        {
            return None;
        }
        let ticho = ticho?;
        Some(if ticho <= RYCHLY_RESTART {
            format!(
                "{kto}: znova sa spustila {} s po predošlej správe bez ohláseného reštartu – pád, strážny časovač \
                 alebo kolísanie napájania? (A3b)",
                ticho.as_secs()
            )
        } else {
            format!(
                "{kto}: spustila sa bez ohláseného reštartu, predošlá správa pred {} min – vypnutá, výpadok napájania \
                 alebo pád? (A3b)",
                minuty(ticho)
            )
        })
    }

    /// Krabičky ticho dlhšie ako `ticho` – každá sa ohlási raz (texty pre okno a prehľad, zoradené).
    pub fn chybajuce(&self, teraz: Instant, ticho: Duration) -> Vec<String> {
        let Ok(mut m) = self.mapa.lock() else { return Vec::new() };
        let mut v: Vec<String> = m
            .iter_mut()
            .filter(|(_, s)| !s.hlasena && teraz.saturating_duration_since(s.posledne) >= ticho)
            .map(|(kto, s)| {
                s.hlasena = true;
                format!(
                    "{kto}: neozvala sa {} min (naposledy {}) – je vypnutá, bez siete alebo zamrznutá? (A3)",
                    minuty(teraz.saturating_duration_since(s.posledne)),
                    s.cas
                )
            })
            .collect();
        v.sort();
        v
    }

    /// Krabičky ticho aspoň `ticho` (kto, naposledy – zoradené) a počet sledovaných krabičiek.
    pub fn ticho(&self, teraz: Instant, ticho: Duration) -> (Vec<(String, String)>, usize) {
        let Ok(m) = self.mapa.lock() else { return (Vec::new(), 0) };
        let mut v: Vec<(String, String)> = m
            .iter()
            .filter(|(_, s)| teraz.saturating_duration_since(s.posledne) >= ticho)
            .map(|(kto, s)| (kto.clone(), s.cas.clone()))
            .collect();
        v.sort();
        (v, m.len())
    }

    /// Záložný zberač na PC, kým beží server: krabičkám odpovedá server, čakanie sa nepočíta (inak by PC po
    /// 30 min ohlásilo všetky krabičky).
    pub fn posun_vsetky(&self, teraz: Instant) {
        if let Ok(mut m) = self.mapa.lock() {
            for s in m.values_mut() {
                s.posledne = teraz;
                s.hlasena = false;
            }
        }
    }
}

/// Riadok stavu spojení (bez času): všetky v poriadku, alebo zoznam krabičiek bez spojenia aj s časom.
pub fn popis(ticho: &[(String, String)], sledovanych: usize) -> String {
    if ticho.is_empty() {
        return format!("spojenie: všetky sledované krabičky ({sledovanych}) sa ozvali do 30 min");
    }
    let v: Vec<String> = ticho.iter().map(|(kto, cas)| format!("{kto} od {}", ludsky(cas))).collect();
    format!("spojenie: bez spojenia {}", v.join(" · "))
}

/// „2026-11-30 17:31“ → „30. 11. 17:31“ (iný text ostane).
fn ludsky(cas: &str) -> String {
    let d: Vec<&str> = cas.get(..10).unwrap_or("").split('-').collect();
    match (d.as_slice(), cas.get(11..16)) {
        ([_, m, den], Some(hm)) => match (m.parse::<u32>(), den.parse::<u32>()) {
            (Ok(m), Ok(den)) => format!("{den}. {m}. {hm}"),
            _ => cas.to_string(),
        },
        _ => cas.to_string(),
    }
}

/// Minúty od času `RRRR-MM-DD HH:MM` (aj `RRRR-MM-DD HH-MM` z mena súboru) po `teraz` (rok, mesiac, deň, hodina,
/// minúta – miestny čas); `None`, ak sa čas nedá prečítať.
pub fn minut_od(cas: &str, teraz: (i32, u32, u32, u32, u32)) -> Option<i64> {
    let r: i32 = cas.get(0..4)?.parse().ok()?;
    let m: u32 = cas.get(5..7)?.parse().ok()?;
    let d: u32 = cas.get(8..10)?.parse().ok()?;
    let h: i64 = cas.get(11..13)?.parse().ok()?;
    let mi: i64 = cas.get(14..16)?.parse().ok()?;
    let tam = sklenik_korene::cas::dni_z_datumu(r, m, d) * 1440 + h * 60 + mi;
    let tu = sklenik_korene::cas::dni_z_datumu(teraz.0, teraz.1, teraz.2) * 1440
        + i64::from(teraz.3) * 60
        + i64::from(teraz.4);
    Some(tu - tam)
}

/// Čas `RRRR-MM-DD HH:MM` posledného riadku denníka (`RRRR-MM-DD HH:MM:SS  kto …`), ktorý spomína `kto` a je
/// skutočným spojením krabičky, a či je ticho už ohlásené. Vlastné hlásenia A3 („kto: neozvala sa …“) nie sú
/// spojenie (2. 12. 2026: server po výmene bral hlásenie z 12:22 ako posledné spojenie 04 RPi 3 B+ plastová
/// krabička, hoci mlčala od 3:48) – ak je hlásenie posledným riadkom krabičky, ticho je už ohlásené a druhé
/// hlásenie po výmene servera netreba. Bez skutočného spojenia v denníku (starší denník odložený) sa vezme čas
/// „naposledy …“ z posledného hlásenia.
pub fn posledny_cas_v_denniku(dennik: &str, kto: &str) -> Option<(String, bool)> {
    let cas = |r: &str| {
        let c = r.get(..16)?;
        (c.as_bytes().get(4) == Some(&b'-') && c.as_bytes().get(13) == Some(&b':')).then(|| c.to_string())
    };
    let mut hlasenie: Option<&str> = None;
    for r in dennik.lines().rev() {
        let Some(zvysok) = r.get(21..).and_then(|z| z.strip_prefix(kto)) else { continue };
        if zvysok.starts_with(": neozvala sa ") {
            hlasenie.get_or_insert(r);
            continue;
        }
        return cas(r).map(|c| (c, hlasenie.is_some()));
    }
    let r = hlasenie?;
    let za = r.split_once("(naposledy ")?.1;
    cas(za).map(|c| (c, true))
}

/// A3b: čas `RRRR-MM-DD HH:MM` posledného plánovaného reštartu krabičky `kto` v denníku ([`ZNAKY_RESTARTU`]), ak ho
/// krabička odvtedy nepotvrdila spustením ([`ZNAK_STARTU`]) – server vymenený v tej istej aktualizácii by inak ohlásil
/// plánovaný reštart ako neočakávaný (3. 12. 2026 11:06 a 11:18).
pub fn neukonceny_restart_v_denniku(dennik: &str, kto: &str) -> Option<String> {
    for r in dennik.lines().rev() {
        let Some(zvysok) = r.get(21..).and_then(|z| z.strip_prefix(kto)) else { continue };
        let Some(text) = zvysok.strip_prefix(": ") else { continue };
        if text.starts_with(ZNAK_STARTU) {
            return None;
        }
        if ZNAKY_RESTARTU.iter().any(|z| text.contains(z)) {
            return r.get(..16).map(str::to_string);
        }
    }
    None
}

/// „pred 4 h 12 min“, „pred 7 min“, „práve teraz“.
#[cfg_attr(not(windows), allow(dead_code))] // okno Prehľad (len Windows)
pub fn pred(minut: i64) -> String {
    match minut {
        ..=0 => "práve teraz".into(),
        1..=59 => format!("pred {minut} min"),
        _ if minut % 60 == 0 => format!("pred {} h", minut / 60),
        _ => format!("pred {} h {} min", minut / 60, minut % 60),
    }
}

/// Posledný stav spojení zo súboru [`SUBOR`]: (čas `RRRR-MM-DD HH:MM`, text za „spojenie: “).
#[cfg_attr(not(windows), allow(dead_code))] // okno Prehľad (len Windows)
pub fn posledny(text: &str) -> Option<(&str, &str)> {
    text.lines().rev().find_map(|r| {
        let (cas, zvysok) = r.split_once(" · ")?;
        let t = zvysok.strip_prefix("spojenie: ")?;
        (cas.len() == 16).then_some((cas, t.trim_end()))
    })
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn neohlaseny_start_a3b() {
        let s = Spojenia::default();
        let t0 = Instant::now();
        let sek = |x: u64| t0 + Duration::from_secs(x);
        let k = "04 RPi 3 B+ (b8)";
        // prvá správa od štartu zberača – bez ticha nič
        s.ozvala_sa(k, t0, "00:13");
        assert_eq!(s.start(k, t0), None);
        // ohlásený reštart do novej verzie – štart po 90 s ticha je v poriadku
        s.ozvala_sa(k, sek(600), "00:23");
        s.ohlaseny_restart(k, sek(600));
        s.ozvala_sa(k, sek(690), "00:24");
        assert_eq!(s.start(k, sek(690)), None);
        // po štarte pošle krabička viac správ tesne za sebou – „0 s po predošlej správe“ už nie (3. 12. 11:06)
        s.ozvala_sa(k, sek(691), "00:24");
        assert_eq!(s.start(k, sek(691)), None);
        // 2. 12. 3:48: štart bez ohlásenia po 3,5 h (dve správy tesne za sebou), potom znova o 27 s
        s.ozvala_sa(k, sek(691 + 12_600), "03:48");
        s.ozvala_sa(k, sek(691 + 12_600), "03:48");
        let t = s.start(k, sek(691 + 12_600)).unwrap();
        assert!(t.contains("bez ohláseného reštartu, predošlá správa pred 210 min"), "{t}");
        s.ozvala_sa(k, sek(691 + 12_627), "03:48");
        let t = s.start(k, sek(691 + 12_627)).unwrap();
        assert!(t.contains("znova sa spustila 27 s po predošlej správe"), "{t}");
        // ohlásenie staršie ako hodina už neplatí
        s.ohlaseny_restart(k, sek(20_000));
        s.ozvala_sa(k, sek(20_000 + 3_700), "05:00");
        assert!(s.start(k, sek(20_000 + 3_700)).is_some());
        // neznáma krabička
        assert_eq!(s.start("06 RPi 5", t0), None);
    }

    #[test]
    fn neukonceny_restart_z_dennika() {
        let k = "03 RPi 3 B+ (a6)";
        let d = "2026-12-03 11:04:43  03 RPi 3 B+ (a6): sťahuje aktualizáciu e3de39c\n\
                 2026-12-03 11:05:05  03 RPi 3 B+ (a6): aktualizácia e3de39c pripravená na karte – reštart hneď\n\
                 2026-12-03 11:05:09  07 Server (ac): aktualizácia e3de39c pripravená na karte – reštart hneď\n";
        assert_eq!(neukonceny_restart_v_denniku(d, k).as_deref(), Some("2026-12-03 11:05"));
        let d2 = format!("{d}2026-12-03 11:06:33  03 RPi 3 B+ (a6): hybrid – jadro: squashfs ✓\n");
        assert_eq!(neukonceny_restart_v_denniku(&d2, k), None);
        assert_eq!(neukonceny_restart_v_denniku(d, "06 RPi 5"), None);
    }

    #[test]
    fn ticho_navrat_a_zalozny_zberac() {
        let s = Spojenia::default();
        let t0 = Instant::now();
        let min = |m: u64| t0 + Duration::from_secs(m * 60);
        assert_eq!(s.ozvala_sa("03 RPi 3 B+ kovový chladič", t0, "2026-11-28 18:00"), None);
        assert_eq!(s.ozvala_sa("05 RPi 400", t0, "2026-11-28 18:00"), None);
        assert_eq!(s.ozvala_sa("05 RPi 400", min(25), "2026-11-28 18:25"), None);
        assert!(s.chybajuce(min(29), TICHO).is_empty());
        assert_eq!(
            s.chybajuce(min(31), TICHO),
            [
                "03 RPi 3 B+ kovový chladič: neozvala sa 31 min (naposledy 2026-11-28 18:00) – je vypnutá, bez siete \
              alebo zamrznutá? (A3)"
            ]
        );
        assert!(s.chybajuce(min(40), TICHO).is_empty(), "každá krabička len raz");
        assert_eq!(
            s.ozvala_sa("03 RPi 3 B+ kovový chladič", min(47), "2026-11-28 18:47").as_deref(),
            Some("03 RPi 3 B+ kovový chladič: znova sa ozvala po 47 min ticha (A3)")
        );
        assert_eq!(s.ozvala_sa("03 RPi 3 B+ kovový chladič", min(52), "2026-11-28 18:52"), None);
        // záložný zberač: server beží – nič sa nehlási
        s.posun_vsetky(min(100));
        assert!(s.chybajuce(min(120), TICHO).is_empty());
        assert_eq!(s.chybajuce(min(131), TICHO).len(), 2);
    }

    #[test]
    fn stav_spojeni_pre_okno() {
        let s = Spojenia::default();
        let t0 = Instant::now();
        let min = |m: u64| t0 + Duration::from_secs(m * 60);
        s.ozvala_sa("03 RPi 3 B+ kovový chladič", t0, "2026-11-30 17:31");
        s.ozvala_sa("05 RPi 400", min(20), "2026-11-30 17:51");
        let (t, n) = s.ticho(min(25), TICHO);
        assert_eq!(popis(&t, n), "spojenie: všetky sledované krabičky (2) sa ozvali do 30 min");
        let (t, n) = s.ticho(min(31), TICHO);
        assert_eq!(popis(&t, n), "spojenie: bez spojenia 03 RPi 3 B+ kovový chladič od 30. 11. 17:31");
        let text = format!("2026-11-30 17:55 · {}\r\n2026-11-30 18:02 · {}\r\n", popis(&[], 2), popis(&t, n));
        assert_eq!(
            posledny(&text),
            Some(("2026-11-30 18:02", "bez spojenia 03 RPi 3 B+ kovový chladič od 30. 11. 17:31"))
        );
        assert_eq!(posledny("nič\n"), None);
        assert_eq!(minut_od("2026-11-30 19:35", (2026, 11, 30, 23, 47)), Some(252));
        assert_eq!(minut_od("2026-11-30 19-35", (2026, 12, 1, 7, 35)), Some(720));
        assert_eq!(minut_od("zlé", (2026, 12, 1, 7, 35)), None);
        let d = "2026-12-02 03:48:36  04 RPi 3 B+ (b8) · 16 kB\n2026-12-02 09:24:42  05 RPi 400 (e4): x\n";
        assert_eq!(posledny_cas_v_denniku(d, "04 RPi 3 B+ (b8)"), Some(("2026-12-02 03:48".into(), false)));
        assert_eq!(posledny_cas_v_denniku(d, "06 RPi 5"), None);
        // vlastné hlásenia A3 nie sú spojenie (server 2. 12.: „od 12:22“, „od 13:09“ namiesto „od 3:48“)
        let h = |c: &str, n: &str| {
            format!("{c}:00  04 RPi 3 B+ (b8): neozvala sa 61 min (naposledy {n}) – je … (A3)\n")
        };
        let d2 = format!(
            "{d}{}{}{}",
            h("2026-12-02 04:18", "2026-12-02 03:48"),
            h("2026-12-02 12:22", "2026-12-02 04:18"),
            h("2026-12-02 13:09", "2026-12-02 12:22")
        );
        assert_eq!(posledny_cas_v_denniku(&d2, "04 RPi 3 B+ (b8)"), Some(("2026-12-02 03:48".into(), true)));
        let d3 = format!("{d2}2026-12-02 14:50:01  04 RPi 3 B+ (b8) · 16 kB\n");
        assert_eq!(posledny_cas_v_denniku(&d3, "04 RPi 3 B+ (b8)"), Some(("2026-12-02 14:50".into(), false)));
        // starší denník odložený – len hlásenie: čas „naposledy“ z neho
        assert_eq!(
            posledny_cas_v_denniku(&h("2026-12-02 04:18", "2026-12-02 03:48"), "04 RPi 3 B+ (b8)"),
            Some(("2026-12-02 03:48".into(), true))
        );
        let s = Spojenia::default();
        let t = Instant::now() + Duration::from_secs(7200);
        s.ocakavaj("04 RPi 3 B+ (b8)", t, Duration::from_secs(5 * 3600), "2026-12-02 03:48", false);
        let (ticho, n) = s.ticho(t, TICHO);
        assert_eq!((ticho.len(), n), (1, 1));
        s.ozvala_sa("04 RPi 3 B+ (b8)", t, "2026-12-02 09:30");
        s.ocakavaj("04 RPi 3 B+ (b8)", t, Duration::from_secs(5 * 3600), "2026-12-02 03:48", false);
        assert_eq!(s.ticho(t, TICHO).0.len(), 0);
        assert_eq!(pred(252), "pred 4 h 12 min");
        assert_eq!(pred(120), "pred 2 h");
        assert_eq!(pred(7), "pred 7 min");
        assert_eq!(pred(0), "práve teraz");
    }
}

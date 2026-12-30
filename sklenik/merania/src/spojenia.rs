//! A3: stav spojení krabičiek zo súboru servera [`SUBOR`] a z denníka (čítanie). Sledovanie samotné je v zberači
//! (`sklenik/zberac/src/spojenia.rs`).

use std::time::Duration;

/// Ticho, po ktorom zberač krabičku ohlási (3 vynechané otázky na novú verziu vo vývojovom režime, H302).
pub const TICHO: Duration = Duration::from_secs(30 * 60);
/// Stav spojení pre okno na PC (karta Prehľad, 1. 12. 2026): server pri každej zmene a aspoň každých
/// 10 min pripíše riadok `RRRR-MM-DD HH:MM · spojenie: …`. Súbor sa len predlžuje – synchronizácia (A11)
/// prenáša prírastky. Dôvod: súhrn vlákna E z 19:35 ukazoval o 23:47 ešte „03 sa neozýva“ – okno potrebuje živý stav.
pub const SUBOR: &str = "_spojenia.txt";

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

/// „pred 4 h 12 min“, „pred 7 min“, „práve teraz“.
pub fn pred(minut: i64) -> String {
    match minut {
        ..=0 => "práve teraz".into(),
        1..=59 => format!("pred {minut} min"),
        _ if minut % 60 == 0 => format!("pred {} h", minut / 60),
        _ => format!("pred {} h {} min", minut / 60, minut % 60),
    }
}

/// Posledný stav spojení zo súboru [`SUBOR`]: (čas `RRRR-MM-DD HH:MM`, text za „spojenie: “).
pub fn posledny(text: &str) -> Option<(&str, &str)> {
    text.lines().rev().find_map(|r| {
        let (cas, zvysok) = r.split_once(" · ")?;
        let t = zvysok.strip_prefix("spojenie: ")?;
        (cas.len() == 16).then_some((cas, t.trim_end()))
    })
}

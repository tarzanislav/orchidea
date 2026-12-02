//! Súhrnný záznam sledovania (bez `unsafe`): **len mená** – funkcie, vlastnosti, voľby, príkazy (prvé slovo),
//! udalosti, kódy chýb, formáty, kľúče vybraných uzlov a najdlhšie trvanie volania. **Nikdy hodnoty** (adresy médií,
//! heslá, texty záznamov mpv, mená súborov) – podmienka A (#23 7339478667): záznam ostáva na krabičke, do GitHubu
//! idú len súhrnné mená.
//!
//! Riadky: `t=12.345 PRVÉ <kľúč>` pri prvom výskyte a `t=… SÚHRN <počet>× <kľúč> [najdlhšie N µs]` každých 30 s
//! a pri zrušení klienta. Súbor sa obmedzí na 4 MiB (chladný systém – žiadne zapisovanie bez konca).

use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::sync::{Mutex, MutexGuard};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

/// Najviac bajtov záznamu.
const NAJVIAC_BAJTOV: u64 = 4 << 20;
/// Súhrn najviac raz za tento čas (a pri zrušení klienta).
const SUHRN_KAZDYCH: Duration = Duration::from_secs(30);
/// Najviac rôznych kľúčov (ochrana pamäte pri nečakaných menách).
const NAJVIAC_KLUCOV: usize = 4096;

/// Meno vlastnosti, voľby, príkazu alebo kľúča uzla pre záznam: len `a–z 0–9 - _ / .`, najviac 48 znakov;
/// čokoľvek iné (adresa, cesta, text) → `<iné>`. `user-data/…` a `options/…` len s prvou časťou mena.
pub fn ocisti(m: &str) -> String {
    let dobre = !m.is_empty()
        && m.len() <= 48
        && !m.contains("//")
        && !m.starts_with('/')
        && m.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'/' | b'.'));
    if !dobre {
        return "<iné>".into();
    }
    match m.split_once('/') {
        Some((p @ "user-data", _)) => format!("{p}/…"),
        _ => m.to_string(),
    }
}

/// Meno formátu `mpv_format`.
pub fn format(f: i32) -> &'static str {
    match f {
        0 => "NONE",
        1 => "STRING",
        2 => "OSD_STRING",
        3 => "FLAG",
        4 => "INT64",
        5 => "DOUBLE",
        6 => "NODE",
        7 => "NODE_ARRAY",
        8 => "NODE_MAP",
        9 => "BYTE_ARRAY",
        _ => "?",
    }
}

/// Meno udalosti `mpv_event_id`.
pub fn udalost(id: i32) -> &'static str {
    match id {
        0 => "NONE",
        1 => "SHUTDOWN",
        2 => "LOG_MESSAGE",
        3 => "GET_PROPERTY_REPLY",
        4 => "SET_PROPERTY_REPLY",
        5 => "COMMAND_REPLY",
        6 => "START_FILE",
        7 => "END_FILE",
        8 => "FILE_LOADED",
        11 => "IDLE",
        14 => "TICK",
        16 => "CLIENT_MESSAGE",
        17 => "VIDEO_RECONFIG",
        18 => "AUDIO_RECONFIG",
        20 => "SEEK",
        21 => "PLAYBACK_RESTART",
        22 => "PROPERTY_CHANGE",
        24 => "QUEUE_OVERFLOW",
        25 => "HOOK",
        _ => "?",
    }
}

/// Vlastnosti, pri ktorých sa zapíšu aj kľúče uzla (pevné mená z mpv, nie hodnoty).
pub fn kluce_uzla_zapisat(meno: &str) -> bool {
    matches!(
        meno,
        "video-params"
            | "video-out-params"
            | "audio-params"
            | "track-list"
            | "playlist"
            | "decoder-list"
            | "demuxer-cache-state"
            | "audio-device-list"
    )
}

#[derive(Debug, Default)]
struct Pocet {
    pocet: u64,
    najdlhsie_us: u64,
}

#[derive(Debug)]
struct Stav {
    zaciatok: Instant,
    subor: Option<std::fs::File>,
    zapisane: u64,
    pocty: BTreeMap<String, Pocet>,
    posledny_suhrn: Instant,
    vlakna: HashMap<ThreadId, usize>,
    plne: bool,
}

static STAV: Mutex<Option<Stav>> = Mutex::new(None);

fn stav() -> MutexGuard<'static, Option<Stav>> {
    STAV.lock().unwrap_or_else(|e| e.into_inner())
}

fn otvor() -> Stav {
    let cesta =
        std::env::var_os("LYRA_SLEDOVANIE_ZAZNAM").unwrap_or_else(|| "/tmp/lyra-sledovanie.txt".into());
    let subor = std::fs::OpenOptions::new().create(true).append(true).open(cesta).ok();
    let teraz = Instant::now();
    Stav {
        zaciatok: teraz,
        subor,
        zapisane: 0,
        pocty: BTreeMap::new(),
        posledny_suhrn: teraz,
        vlakna: HashMap::new(),
        plne: false,
    }
}

impl Stav {
    fn riadok(&mut self, text: &str) {
        let t = self.zaciatok.elapsed().as_secs_f64();
        let r = format!("t={t:.3} {text}\n");
        if self.zapisane + r.len() as u64 > NAJVIAC_BAJTOV {
            return;
        }
        if let Some(s) = &mut self.subor
            && s.write_all(r.as_bytes()).is_ok()
        {
            self.zapisane += r.len() as u64;
        }
    }

    fn suhrn(&mut self) {
        self.posledny_suhrn = Instant::now();
        let riadky: Vec<String> = self
            .pocty
            .iter()
            .map(|(k, p)| match p.najdlhsie_us {
                0 => format!("SÚHRN {}× {k}", p.pocet),
                us => format!("SÚHRN {}× {k} [najdlhšie {us} µs]", p.pocet),
            })
            .collect();
        self.riadok(&format!("SÚHRN začiatok ({} kľúčov)", riadky.len()));
        for r in riadky {
            self.riadok(&r);
        }
    }
}

/// Riadok mimo súhrnu (zavedenie knižnice, chyba zavedenia).
pub fn oznam(text: &str) {
    let mut g = stav();
    g.get_or_insert_with(otvor).riadok(text);
}

/// Jeden výskyt kľúča; `trvanie` = čas volania (najdlhšie sa zapíše do súhrnu).
pub fn vyskyt(kluc: String, trvanie: Option<Duration>) {
    let mut g = stav();
    let s = g.get_or_insert_with(otvor);
    let us = trvanie.map_or(0, |d| d.as_micros().min(u64::MAX as u128) as u64);
    let pocet_klucov = s.pocty.len();
    if let Some(p) = s.pocty.get_mut(&kluc) {
        p.pocet += 1;
        p.najdlhsie_us = p.najdlhsie_us.max(us);
    } else if pocet_klucov < NAJVIAC_KLUCOV {
        s.riadok(&format!("PRVÉ {kluc}"));
        s.pocty.insert(kluc, Pocet { pocet: 1, najdlhsie_us: us });
    } else if !s.plne {
        s.plne = true;
        s.riadok("POZOR: priveľa rôznych kľúčov – ďalšie sa nezapíšu");
    }
    if s.posledny_suhrn.elapsed() >= SUHRN_KAZDYCH {
        s.suhrn();
    }
}

/// Poradové číslo vlákna (0 = prvé vlákno, ktoré volalo knižnicu – spravidla hlavné vlákno aplikácie).
pub fn vlakno() -> usize {
    let mut g = stav();
    let s = g.get_or_insert_with(otvor);
    let n = s.vlakna.len();
    *s.vlakna.entry(std::thread::current().id()).or_insert(n)
}

/// Súhrn hneď (zrušenie klienta, koniec).
pub fn suhrn() {
    let mut g = stav();
    g.get_or_insert_with(otvor).suhrn();
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn cistenie_mien() {
        assert_eq!(ocisti("video-out-params"), "video-out-params");
        assert_eq!(ocisti("audio-params/samplerate"), "audio-params/samplerate");
        assert_eq!(ocisti("user-data/aplikacia/nieco"), "user-data/…");
        for zle in ["http://x.sk/a.m3u8", "/home/x/film.mkv", "Pause", "a b", "", "heslo=123", "rtsp:x"] {
            assert_eq!(ocisti(zle), "<iné>", "{zle}");
        }
        assert_eq!(ocisti(&"a".repeat(49)), "<iné>");
        assert_eq!(format(6), "NODE");
        assert_eq!(udalost(22), "PROPERTY_CHANGE");
        assert_eq!(udalost(9), "?");
    }
}

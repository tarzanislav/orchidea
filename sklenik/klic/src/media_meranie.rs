//! A13, rozhranie R6 (prúd D, `lyra-media.md` časť 10): samomeranie ceny dekódovania zvuku priamo na zariadení.
//!
//! Program `media_meranie` je v systéme v pamäti; skúšobné súbory (FLAC, Opus, MP3, MP2, AC-3 5.1 – zapisuje ich CI
//! skriptom prúdu D `media/nastroje/meranie_subory.py`) od A18 na 2. oddiele karty ([`crate::media`]). Po meraní HEVC
//! (v tom istom vlákne, za sebou – teplo a súbeh by meranie skreslili) KLÍČ pre každý súbor počká, kým doska vychladne,
//! a spustí
//! `media_meranie --tempo 20 <súbor>`: tri behy dekódovania naplno a 20 s ako pri prehrávaní. Takt sa neupravuje –
//! cena prehrávania sa meria pri bežnej regulácii.
//!
//! Riadky programu idú do záznamu bez zmeny (rozoberá ich prúd D), navyše jeden riadok súhrnu pre ľudí s porovnaním
//! odtlačku dekódovaného zvuku s CI (`ODTLACKY.TXT` – ten istý súbor, tá istá binárka; R307).
//!
//! Na konci jeden beh syntetického HE-AAC v2 (`--syntetika he2`: jadro AAC 24 kHz, SBR na 48 kHz, PS na stereo –
//! najdrahší zvuk z vysielania IPTV; podmienka A pre `SBR_OVERENE`, 5. 12.): rýchlosť, záťaž jadra a teplota.
//! Netreba preň súbor, beží aj bez skúšobných médií; odtlačok z CI je v `ODTLACKY.TXT` pod menom [`SYNTETIKA`].

use crate::hevc_meranie::{Beh, ochlad, spusti_beh, teplota};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Program merania v systéme v pamäti.
pub const PROGRAM: &str = "/usr/bin/media_meranie";
/// Priečinok so skúšobnými súbormi medzi skúšobnými médiami (A18: v pamäti alebo kópie z 2. oddielu karty,
/// [`crate::media::priecinok`]).
pub const SUBORY: &str = "zvuk";
/// Odtlačky dekódovaného zvuku z CI: riadky `<súbor> <blake3>`.
pub const ODTLACKY: &str = "ODTLACKY.TXT";
/// Meno syntetického HE-AAC v2 v `ODTLACKY.TXT` (riadok zapisuje CI z `media_meranie --syntetika he2`).
pub const SYNTETIKA: &str = "syntetika_he2";
/// Simulácia prehrávania v sekundách (`--tempo`).
const TEMPO_S: &str = "20";

/// Skúšobné súbory (zoradené podľa mena, bez súboru odtlačkov).
pub fn subory(priecinok: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(priecinok)
        .into_iter()
        .flatten()
        .flatten()
        .map(|z| z.path())
        .filter(|p| p.is_file() && p.file_name().is_some_and(|m| m != ODTLACKY))
        .collect();
    v.sort();
    v
}

/// Neutrálna prípona skúšobných súborov v balíku (prenos k zberaču menil súbory `.mp3` a `.flac` – E 28. 11.);
/// formát rozpozná `media_meranie` podľa obsahu.
pub const PRIPONA: &str = ".zvuk";

/// Meno pre ľudí: `hudba.flac.zvuk` → `hudba.flac`.
pub fn meno(subor: &str) -> &str {
    subor.strip_suffix(PRIPONA).unwrap_or(subor)
}

/// Odtlačky z CI: meno súboru → BLAKE3 (64 hex).
pub fn odtlacky_ci(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|r| {
            let mut c = r.split_whitespace();
            let (m, o) = (c.next()?, c.next()?);
            (o.len() == 64 && o.bytes().all(|b| b.is_ascii_hexdigit()))
                .then(|| (m.to_string(), o.to_string()))
        })
        .collect()
}

/// Hodnota poľa `kluc=` v riadku, ktorý začína kľúčovým slovom `slovo`.
fn pole<'a>(b: &'a Beh, slovo: &str, kluc: &str) -> Option<&'a str> {
    let r = b.vystup.iter().find(|r| r.split_whitespace().next() == Some(slovo))?;
    r.split_whitespace()
        .find_map(|p| p.strip_prefix(kluc).and_then(|v| v.strip_prefix('=')))
        .filter(|v| *v != "-")
}

fn cislo(v: &str) -> String {
    v.replace('.', ",")
}

fn frekvencia(hz: &str) -> String {
    match hz.parse::<u32>() {
        Ok(f) if f % 1000 == 0 => format!("{} kHz", f / 1000),
        Ok(f) => format!("{} kHz", cislo(&format!("{:.1}", f as f64 / 1000.0))),
        Err(_) => format!("{hz} Hz"),
    }
}

/// Súhrn jedného súboru pre ľudí, napr. „hudba.flac – flac 2 k. 44,1 kHz: 38,2× reálny čas (2,62 % jadra) ·
/// prehrávanie 3,1 % jadra, podtečenia 0, takt 1200 MHz · odtlačok = CI ✓“.
pub fn popis(meno: &str, b: &Beh, ci: Option<&str>) -> String {
    if let Some(p) = &b.prerusene {
        return format!("{meno}: {p}");
    }
    if b.pole("stav") != Some("ok") {
        let e = b.chyba.as_deref().unwrap_or("bez výsledku");
        return format!("{meno}: CHYBA – {e}");
    }
    let mut t = format!(
        "{meno} – {} {} k. {}",
        pole(b, "MEDIA_MERANIE", "kodek").unwrap_or("?"),
        pole(b, "MEDIA_MERANIE", "kanalov").unwrap_or("?"),
        pole(b, "MEDIA_MERANIE", "frekvencia").map(frekvencia).unwrap_or_else(|| "?".into())
    );
    if let (Some(x), Some(j)) = (pole(b, "RYCHLOST", "x_rt"), pole(b, "RYCHLOST", "jadro_pct")) {
        t += &format!(": {}× reálny čas ({} % jadra)", cislo(x), cislo(j));
    }
    if let Some(j) = pole(b, "TEMPO", "jadro_pct") {
        t += &format!(
            " · prehrávanie {} % jadra, podtečenia {}{}",
            cislo(j),
            pole(b, "TEMPO", "podtecenia").unwrap_or("?"),
            pole(b, "TEMPO", "takt_mhz").map(|f| format!(", takt {f} MHz")).unwrap_or_default()
        );
    }
    t += match (pole(b, "ODTLACOK", "blake3"), ci) {
        (Some(o), Some(c)) if o == c => " · odtlačok = CI ✓",
        (Some(_), Some(_)) => " · odtlačok ≠ CI ✗",
        (Some(_), None) => " · odtlačok bez porovnania (CI ho nedalo)",
        (None, _) => " · bez odtlačku",
    };
    t
}

/// Meranie všetkých súborov (volá sa vo vlákne merania po HEVC).
pub fn meraj(strop_behu: f64, riadky: &Arc<Mutex<Vec<String>>>, hlas: fn(&str)) {
    let pridaj = |r: String| {
        hlas(&format!("ZVUK (R6): {r}"));
        {
            let mut v = crate::posledna_sanca::zamkni(riadky);
            v.push(r);
        }
    };
    let program = Path::new(PROGRAM);
    if !program.exists() {
        pridaj("program media_meranie nie je v systéme".into());
        return;
    }
    if teplota().is_none() {
        pridaj("bez snímača teploty – meranie sa nerobí (chladný systém)".into());
        return;
    }
    // A18: súbory z pamäti (starší balík) alebo overené kópie z 2. oddielu karty; chýbajúce sa vynechajú
    let pripravene = crate::media::priecinok(SUBORY);
    let subory = pripravene.cesta.as_deref().map(subory).unwrap_or_default();
    let ci = pripravene
        .cesta
        .as_deref()
        .map(|p| odtlacky_ci(&std::fs::read_to_string(p.join(ODTLACKY)).unwrap_or_default()))
        .unwrap_or_default();
    if subory.is_empty() {
        pridaj(match pripravene.vynechanych {
            0 => "skúšobné súbory chýbajú".into(),
            _ => format!("skúšobné súbory vynechané – {}", crate::media::NESTIAHNUTE),
        });
    } else if let Some(t) = pripravene.popis_vynechanych() {
        pridaj(format!("skúšobné súbory: {t}"));
    }
    pridaj(format!(
        "samomeranie dekódovania zvuku (prúd D) – {} súborov a syntetický HE-AAC v2; každý 3 behy naplno a \
         {TEMPO_S} s ako pri prehrávaní; pred behom chlad pod 60 °C, strop behu {strop_behu:.0} °C; takt podľa \
         bežnej regulácie",
        subory.len()
    ));
    for s in subory {
        // H67: kláves počas merania pri nečinnosti – zvyšok až pri ďalšej nečinnosti
        if crate::odklad_merania::prerusene() {
            pridaj(format!("meranie zvuku {}", crate::hevc_meranie::PRERUSENE_KLAVESOM));
            return;
        }
        let subor = s.file_name().map(|m| m.to_string_lossy().to_string()).unwrap_or_default();
        ochlad();
        let b = spusti_beh(
            program,
            &["--tempo".into(), TEMPO_S.into(), s.to_string_lossy().to_string()],
            strop_behu,
        );
        pridaj(popis(meno(&subor), &b, ci.get(&subor).map(String::as_str)));
        for r in &b.vystup {
            pridaj(format!("    {r}"));
        }
    }
    if crate::odklad_merania::prerusene() {
        pridaj(format!("meranie zvuku {}", crate::hevc_meranie::PRERUSENE_KLAVESOM));
        return;
    }
    ochlad();
    let b = spusti_beh(
        program,
        &["--tempo".into(), TEMPO_S.into(), "--syntetika".into(), "he2".into()],
        strop_behu,
    );
    pridaj(popis("syntetický HE-AAC v2 (SBR + PS)", &b, ci.get(SYNTETIKA).map(String::as_str)));
    for r in &b.vystup {
        pridaj(format!("    {r}"));
    }
    pridaj("meranie zvuku hotové".into());
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::hevc_meranie::rozober;

    const VYSTUP: &str =
        "MEDIA_MERANIE verzia=1 subor=hudba.flac kontajner=flac kodek=flac kanalov=2 frekvencia=44100 \
paketov=323 trvanie_ms=30000
RYCHLOST opakovani=3 stena_ms=790.1 cpu_ms=785.0 x_rt=38.2 jadro_pct=2.62 cpu_zdroj=schedstat
ODTLACOK vzoriek=2646000 blake3=aa00000000000000000000000000000000000000000000000000000000000001
TEMPO sekund=20.0 davka_ms=250 cpu_ms=620.3 jadro_pct=3.10 budenia_s=4.0 vynutene_s=0.1 meskanie_max_ms=1.2 \
podtecenia=0 teplota_zac_mc=48000 teplota_kon_mc=49000 takt_mhz=1200
VYSLEDOK stav=ok chyby=0
";

    fn beh(text: &str) -> Beh {
        let mut b = rozober(text);
        b.vystup = text.lines().map(str::trim).filter(|r| !r.is_empty()).map(str::to_string).collect();
        b
    }

    #[test]
    fn suhrn_a_porovnanie_s_ci() {
        let b = beh(VYSTUP);
        let ci = "aa00000000000000000000000000000000000000000000000000000000000001";
        assert_eq!(
            popis("hudba.flac", &b, Some(ci)),
            "hudba.flac – flac 2 k. 44,1 kHz: 38,2× reálny čas (2,62 % jadra) · prehrávanie 3,10 % jadra, \
             podtečenia 0, takt 1200 MHz · odtlačok = CI ✓"
        );
        assert!(popis("hudba.flac", &b, Some(&ci.replace("01", "02"))).ends_with("odtlačok ≠ CI ✗"));
        assert!(popis("hudba.flac", &b, None).ends_with("bez porovnania (CI ho nedalo)"));
        let zly =
            beh("MEDIA_MERANIE verzia=1 subor=x\nVYSLEDOK stav=chyba chyby=1\nCHYBA paket 3: zlý rámec\n");
        assert_eq!(popis("x", &zly, None), "x: CHYBA – paket 3: zlý rámec");
        assert_eq!(frekvencia("48000"), "48 kHz");
        assert_eq!((meno("hudba.flac.zvuk"), meno("film51.mkv")), ("hudba.flac", "film51.mkv"));
    }

    #[test]
    fn odtlacky_a_subory() {
        let m = odtlacky_ci(&format!(
            "hudba.flac {}\nzly riadok\nfilm51.mkv {}\n",
            "a".repeat(64),
            "b".repeat(63)
        ));
        assert_eq!(m.len(), 1);
        assert_eq!(m["hudba.flac"], "a".repeat(64));
        let zaklad = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = zaklad.join(format!("orchidea-media-meranie-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for f in ["hudba.opus", ODTLACKY, "hudba.flac"] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        let v: Vec<String> =
            subory(&d).iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert_eq!(v, ["hudba.flac", "hudba.opus"]);
        let _ = std::fs::remove_dir_all(&d);
    }
}

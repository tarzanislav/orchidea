//! Rozbor súboru titulkov (WebVTT, SRT, ASS/SSA) – pre nezávislého rozhodcu v CI (`media/nastroje/over_titulky.py`,
//! S3-2d).
//!
//! Použitie: `media_titulky <súbor>` – na stdout:
//! ```text
//! FORMAT meno=<WebVtt|Srt|Ass|Ssa> udalosti=<n> odchylky=<n>
//! UDALOST od_ms=<n> do_ms=<n> poloha=<pred|vtt|ass:<1–9>> tucne=<0|1> kurziva=<0|1> text=<reťazec JSON>
//! ```
//! Návratový kód 0 ok, 1 chyba, 2 zlé argumenty.

use orchidea_media::titulky::{self, Poloha};

/// Reťazec JSON (RFC 8259 §7).
fn json(t: &str) -> String {
    let mut v = String::from("\"");
    for c in t.chars() {
        match c {
            '"' => v.push_str("\\\""),
            '\\' => v.push_str("\\\\"),
            '\n' => v.push_str("\\n"),
            c if (c as u32) < 0x20 => v.push_str(&format!("\\u{:04x}", c as u32)),
            c => v.push(c),
        }
    }
    v.push('"');
    v
}

fn main() {
    let Some(cesta) = std::env::args().nth(1) else {
        eprintln!("použitie: media_titulky <súbor>");
        std::process::exit(2);
    };
    let d = std::fs::read(&cesta).unwrap_or_else(|e| {
        println!("CHYBA {e}");
        std::process::exit(1)
    });
    let t = titulky::rozober(&d).unwrap_or_else(|e| {
        println!("CHYBA {e}");
        std::process::exit(1)
    });
    println!("FORMAT meno={:?} udalosti={} odchylky={}", t.format, t.udalosti.len(), t.odchylky.len());
    for u in &t.udalosti {
        let poloha = match &u.poloha {
            Poloha::Predvolena => "pred".to_string(),
            Poloha::Vtt(_) => "vtt".to_string(),
            Poloha::Ass(p) => format!("ass:{}", p.zarovnanie),
        };
        let usek = |f: fn(&titulky::Format) -> bool| {
            u8::from(u.riadky.iter().flatten().any(|x| f(&x.format) && !x.text.trim().is_empty()))
        };
        println!(
            "UDALOST od_ms={} do_ms={} poloha={poloha} tucne={} kurziva={} text={}",
            u.od_ns / 1_000_000,
            u.do_ns / 1_000_000,
            usek(|f| f.tucne),
            usek(|f| f.kurziva),
            json(&u.text())
        );
    }
}

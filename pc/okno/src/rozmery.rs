// SPDX-License-Identifier: Apache-2.0
//! Kde a aké veľké bolo okno naposledy: riadok `x y šírka výška celé` v `okno.txt`.

use std::path::Path;
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rozmery {
    x: i32,
    y: i32,
    sirka: u32,
    vyska: u32,
    cele: bool,
}

fn citaj(t: &str) -> Option<Rozmery> {
    let mut v = t.split_whitespace();
    let r = Rozmery {
        x: v.next()?.parse().ok()?,
        y: v.next()?.parse().ok()?,
        sirka: v.next()?.parse().ok()?,
        vyska: v.next()?.parse().ok()?,
        cele: v.next()? == "1",
    };
    (r.sirka >= 300 && r.vyska >= 300).then_some(r)
}

pub fn obnov(okno: &WebviewWindow, pamat: &Path) {
    let Some(r) = std::fs::read_to_string(pamat).ok().and_then(|t| citaj(&t)) else { return };
    // odpojený monitor: okno sa otvorí tam, kde ho vidno
    let vidno = okno.available_monitors().is_ok_and(|m| {
        m.iter().any(|m| {
            let (p, v) = (m.position(), m.size());
            let dnu = |bod: i64, od: i32, dlzka: u32| {
                bod >= i64::from(od) && bod < i64::from(od) + i64::from(dlzka)
            };
            dnu(i64::from(r.x) + 60, p.x, v.width) && dnu(i64::from(r.y) + 10, p.y, v.height)
        })
    });
    if vidno {
        let _ = okno.set_size(PhysicalSize::new(r.sirka, r.vyska));
        let _ = okno.set_position(PhysicalPosition::new(r.x, r.y));
    }
    if r.cele {
        let _ = okno.maximize();
    }
}

pub fn uloz(okno: &WebviewWindow, pamat: &Path) {
    let cele = okno.is_maximized().unwrap_or(false);
    let stare = std::fs::read_to_string(pamat).ok().and_then(|t| citaj(&t));
    // pri okne na celú obrazovku alebo na lište ostanú posledné bežné rozmery
    let r = match stare {
        _ if okno.is_fullscreen().unwrap_or(false) => return,
        Some(s) if cele || okno.is_minimized().unwrap_or(false) => Rozmery { cele, ..s },
        _ => {
            let (Ok(p), Ok(v)) = (okno.outer_position(), okno.inner_size()) else { return };
            Rozmery { x: p.x, y: p.y, sirka: v.width, vyska: v.height, cele }
        }
    };
    let _ = std::fs::write(pamat, format!("{} {} {} {} {}\n", r.x, r.y, r.sirka, r.vyska, u8::from(r.cele)));
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn citanie() {
        let r = Rozmery { x: -5, y: 10, sirka: 1400, vyska: 900, cele: true };
        assert_eq!(citaj("-5 10 1400 900 1\n"), Some(r));
        assert_eq!(citaj("0 0 10 10 0"), None, "malé okno sa neobnoví");
        assert_eq!(citaj("nič"), None);
    }
}

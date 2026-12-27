//! Spoločné pomôcky skúšok podľa vzorov Večernice (vzory sa načítajú cez `include_str!` – bez súborového systému,
//! aby skúšky bežali aj pod WASI).
#![allow(dead_code)]

use orchidea_media::json::{self, Json};
use orchidea_tvprogram::json::{relacia_z_json, stanica_z_json};
use orchidea_tvprogram::{Relacia, Stanica};

pub fn rozober(t: &str) -> Json {
    json::rozober(t.as_bytes()).expect("vzor je platný JSON")
}

pub fn texty(j: &Json) -> Vec<String> {
    j.prvky().iter().map(|x| x.text().expect("text")).collect()
}

pub fn cele(j: &Json) -> i64 {
    j.cele_so_znamienkom().expect("celé číslo")
}

pub fn stanice(j: &Json) -> Vec<Stanica> {
    j.prvky().into_iter().map(|s| stanica_z_json(s).expect("stanica")).collect()
}

/// Relácie vzoru; bez `id` dostane relácia poradové číslo (od nuly).
pub fn relacie(j: &Json) -> Vec<Relacia> {
    j.prvky()
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let mut x = relacia_z_json(r, |_| true).expect("relácia");
            if r.kluc("id").is_none() {
                x.id = i.to_string();
            }
            x
        })
        .collect()
}

/// Zaokrúhlenie na 4 desatinné miesta (polovica nahor).
pub fn na4(n: f64) -> f64 {
    (n * 1e4 + 0.5).floor() / 1e4
}

pub fn rovne4(a: f64, b: f64) -> bool {
    (na4(a) - b).abs() < 1e-9
}

/// FNV-1a (32 bitov) z poradových čísel, každé 4 bajty, najnižší prvý.
pub fn odtlacok(cisla: impl IntoIterator<Item = u32>) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for c in cisla {
        for k in 0..4 {
            h ^= (c >> (8 * k)) & 255;
            h = h.wrapping_mul(0x0100_0193);
        }
    }
    format!("{h:08x}")
}

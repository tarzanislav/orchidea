//! Meranie dekodéra stratového WebP (VP8): `meranie_webp [--vypis <priečinok>] <súbor.webp>…`
//!
//! Pre každý súbor vypíše najlepší čas z 5 behov – dekódovanie rovín Y, U, V (`vp8::dekoduj`), prevod do
//! RGB (`vp8::na_rgb`), celé čítanie (`webp::citaj`) a čítanie zmenšené na šírku aspoň 240 bodov
//! (`webp::citaj_zmensene`, mierka 1 : 2 až 1 : 8 priamo z rovín). S `--vypis` uloží roviny a RGB ako
//! `<meno>.yuv` a `<meno>.rgb` na bitové porovnanie dvoch verzií dekodéra.
use orchidea_formaty::obraz::Limity;
use orchidea_formaty::webp::{self, vp8};
use std::time::Instant;

fn meraj<T>(f: impl Fn() -> T) -> (T, f64) {
    let mut najlepsi = f64::MAX;
    let mut r = f();
    for _ in 0..5 {
        let t = Instant::now();
        r = f();
        najlepsi = najlepsi.min(t.elapsed().as_secs_f64());
    }
    (r, najlepsi * 1e3)
}

/// Kus `VP8 ` zo súboru RIFF.
fn kus_vp8(d: &[u8]) -> Option<&[u8]> {
    let mut p = 12;
    while p + 8 <= d.len() {
        let n = u32::from_le_bytes([d[p + 4], d[p + 5], d[p + 6], d[p + 7]]) as usize;
        if &d[p..p + 4] == b"VP8 " {
            return d.get(p + 8..p + 8 + n);
        }
        p += 8 + n + (n & 1);
    }
    None
}

fn main() {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let vypis = match a.iter().position(|s| s == "--vypis") {
        Some(i) if i + 1 < a.len() => {
            let p = a.remove(i + 1);
            a.remove(i);
            Some(p)
        }
        _ => None,
    };
    let l = Limity::default();
    println!("| súbor | rozmer | roviny (ms) | RGB (ms) | celé čítanie (ms) | zmenšené na ≥ 240 (ms) |");
    println!("|---|---|---|---|---|---|");
    for cesta in &a {
        let d = std::fs::read(cesta).unwrap_or_else(|e| panic!("{cesta}: {e}"));
        let Some(v) = kus_vp8(&d) else {
            println!("| {cesta} | bez VP8 | | | | |");
            continue;
        };
        let (s, t_dek) = meraj(|| vp8::dekoduj(v, &l).unwrap());
        let (rgb, t_rgb) = meraj(|| vp8::na_rgb(&s));
        let (_, t_cele) = meraj(|| webp::citaj(&d, &l).unwrap());
        // najväčšia mierka, pri ktorej je obraz ešte aspoň 240 bodov široký (ako pri plagátoch)
        let m = [8, 4, 2, 1].into_iter().find(|&m| s.sirka / m >= 240.min(s.sirka)).unwrap_or(1);
        let (_, t_zm) = meraj(|| webp::citaj_zmensene(&d, &l, m).unwrap());
        println!("| {cesta} | {}×{} | {t_dek:.2} | {t_rgb:.2} | {t_cele:.2} | {t_zm:.2} |", s.sirka, s.vyska);
        if let Some(p) = &vypis {
            let meno = std::path::Path::new(cesta).file_stem().unwrap().to_string_lossy().into_owned();
            let mut yuv = Vec::new();
            for y in 0..s.vyska {
                yuv.extend_from_slice(&s.y[y * s.y_krok..y * s.y_krok + s.sirka]);
            }
            for c in [&s.u, &s.v] {
                for y in 0..s.vyska.div_ceil(2) {
                    yuv.extend_from_slice(&c[y * s.uv_krok..y * s.uv_krok + s.sirka.div_ceil(2)]);
                }
            }
            std::fs::write(format!("{p}/{meno}.yuv"), yuv).unwrap();
            std::fs::write(format!("{p}/{meno}.rgb"), rgb).unwrap();
        }
    }
}

//! Meranie času prevodu HDR10 → SDR na snímke 1920 × 1080 (4:2:0, 10 b → 8 b): `cargo run --release -p
//! orchidea-farba --example hdr_meranie`.

use orchidea_farba::hdr::{Parametre, PrevodHdr};
use std::time::Instant;

fn main() {
    let t0 = Instant::now();
    let p = PrevodHdr::novy(&Parametre::default());
    let tabulky = t0.elapsed();
    let (w, h) = (1920usize, 1080usize);
    let (cw, ch) = (w / 2, h / 2);
    // vzorka: prechody jasu a farby v obmedzenom rozsahu
    let y: Vec<u16> = (0..w * h).map(|i| (64 + (i % w) * 876 / w) as u16).collect();
    let cb: Vec<u16> = (0..cw * ch).map(|i| (300 + (i / cw) * 400 / ch) as u16).collect();
    let cr: Vec<u16> = (0..cw * ch).map(|i| (300 + (i % cw) * 400 / cw) as u16).collect();
    let (mut y8, mut cb8, mut cr8) = (vec![0u8; w * h], vec![0u8; cw * ch], vec![0u8; cw * ch]);
    let mut najlepsi = f64::MAX;
    for _ in 0..10 {
        let t = Instant::now();
        p.rovina_420(w, h, &y, &cb, &cr, &mut y8, &mut cb8, &mut cr8);
        najlepsi = najlepsi.min(t.elapsed().as_secs_f64() * 1000.0);
    }
    let kontrola: u64 =
        y8.iter().map(|&b| b as u64).sum::<u64>() + cb8.iter().map(|&b| b as u64).sum::<u64>();
    println!(
        "tabuľky {:.1} ms · snímka 1920 × 1080 {najlepsi:.1} ms (1 vlákno) · kontrolný súčet {kontrola}",
        tabulky.as_secs_f64() * 1000.0
    );
}

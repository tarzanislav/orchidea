// SPDX-License-Identifier: Apache-2.0
//! Koľko práce dá procesoru jedna snímka H.264 v našom dekodéri: `zataz_dekodera tok.264`.
//!
//! Dekóduje, ako najrýchlejšie vie, a vypíše čas na hodinách a čas procesora na jednu snímku. Odtlačok snímok ukáže, či
//! úprava rýchlosti nezmenila obraz.

use orchidea_prehravanie::dekodovanie::Dekodovac;
use orchidea_prehravanie::softver::SoftverH264;
use std::time::Instant;

/// Čas procesora tohto programu v sekundách (len Linux; inde 0).
fn procesor_s() -> f64 {
    let s = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let mut v = s.rsplit(')').next().unwrap_or_default().split_whitespace().skip(11);
    let mut tik = || v.next().and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0) / 100.0;
    tik() + tik()
}

/// Hranice paketov: každý rez s prvým makroblokom a každá sada parametrov pred ním začína nový.
fn pakety(tok: &[u8]) -> Vec<&[u8]> {
    let mut zaciatky = Vec::new();
    let mut mal_rez = true;
    let mut i = 0;
    while i + 4 < tok.len() {
        if tok[i..].starts_with(&[0, 0, 1]) {
            let rez = matches!(tok[i + 3] & 31, 1 | 5);
            if mal_rez && (!rez || tok[i + 4] & 0x80 != 0) {
                zaciatky.push(i.saturating_sub(1));
                mal_rez = false;
            }
            mal_rez |= rez;
            i += 3;
        }
        i += 1;
    }
    let konce = zaciatky.iter().skip(1).copied().chain([tok.len()]);
    zaciatky.iter().zip(konce).map(|(&a, b)| &tok[a..b]).collect()
}

fn main() {
    let Some(tok) = std::env::args().nth(1).and_then(|c| std::fs::read(c).ok()) else {
        eprintln!("použitie: zataz_dekodera tok.264");
        std::process::exit(2);
    };
    let (mut d, mut von) = (SoftverH264::default(), Vec::new());
    let (mut snimok, mut odtlacok) = (0u32, 0xcbf2_9ce4_8422_2325_u64);
    let mut spocitaj = |von: &mut Vec<(u64, orchidea_prehravanie::softver::SnimkaPamate)>| {
        for (_, s) in von.drain(..) {
            snimok += 1;
            for r in [s.jas(), s.farba()] {
                for k in r.chunks_exact(8).step_by(5) {
                    let x = k.iter().fold(0, |a, &b| a << 8 | u64::from(b));
                    odtlacok = (odtlacok ^ x).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(17);
                }
            }
        }
    };
    let (od, od_p) = (Instant::now(), procesor_s());
    for (i, p) in pakety(&tok).into_iter().enumerate() {
        if d.paket(p, i as u64, false, &mut von).is_err() {
            eprintln!("dekodér skončil pri pakete {i}");
        }
        spocitaj(&mut von);
    }
    let _ = d.koniec(&mut von);
    spocitaj(&mut von);
    let n = f64::from(snimok.max(1));
    println!(
        "{snimok} snímok, na snímku: {:.2} ms na hodinách, {:.2} ms procesora, odtlačok {odtlacok:016x}",
        od.elapsed().as_secs_f64() * 1e3 / n,
        (procesor_s() - od_p) * 1e3 / n,
    );
}

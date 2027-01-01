//! Koľko času procesora stojí vyrovnanie hlasitosti filmu (tisíciny času zvuku na jednom jadre):
//! `cargo run --release -p lyra-ladenie --example zataz_filmu`.

use lyra_ladenie::vyrovnanie_filmu::{Rezim, VyrovnanieFilmu};
use orchidea_media::zvuk::{BlokZvuku, RozlozenieKanalov, UpravaZvuku, VzorkyZvuku};
use std::time::Instant;

const FS: u32 = 48_000;
const BLOK: usize = 1536;
const SEKUND: usize = 120;

fn main() {
    println!("rozloženie  činnosť                      ‰ jadra");
    for (meno, rozlozenie) in [("2.0", RozlozenieKanalov::STEREO), ("5.1", RozlozenieKanalov::S5_1)] {
        let meranie = |rezim, amplituda: f32| {
            let mut u = VyrovnanieFilmu::nove(rezim, false);
            let mut b = BlokZvuku::f32(FS, rozlozenie);
            b.ramcov = BLOK;
            let mut x = 1u32;
            let sum: Vec<f32> = (0..BLOK * rozlozenie.kanalov() as usize)
                .map(|_| {
                    x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    amplituda * (x as f32 / u32::MAX as f32 * 2.0 - 1.0)
                })
                .collect();
            let blokov = SEKUND * FS as usize / BLOK;
            let mut ns = 0;
            for _ in 0..blokov {
                b.vzorky = VzorkyZvuku::F32(sum.clone());
                let od = Instant::now();
                if u.treba() {
                    u.uprav(&mut b);
                }
                ns += od.elapsed().as_nanos();
            }
            ns as f64 / (SEKUND as f64 * 1e6)
        };
        for (cinnost, rezim, amplituda) in [
            ("vypnuté", Rezim::Vypnute, 0.05),
            ("automaticky, len meria", Rezim::Automaticky, 0.05),
            ("vyrovnáva pokojný zvuk", Rezim::Vzdy, 0.02),
            ("vyrovnáva hlasný zvuk", Rezim::Vzdy, 0.9),
        ] {
            println!("{meno:<11} {cinnost:<28} {:>7.2}", meranie(rezim, amplituda));
        }
    }
}

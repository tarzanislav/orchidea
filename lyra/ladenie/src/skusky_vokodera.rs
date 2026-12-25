//! Skúšky vokodéra a reťaze preladenia na umelých signáloch so známou pravdou (H433, časť 2.11).

use crate::retaz::Preladenie;
use crate::vokoder::{self, Vokoder};
use orchidea_jadro::matematika;

const FS: f64 = 48_000.0;
const PI2: f64 = 2.0 * std::f64::consts::PI;

fn sinusy(zlozky: &[(f64, f64, f64)], n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| {
            zlozky.iter().map(|(f, a, faza)| a * matematika::sin(PI2 * f * i as f64 / FS + faza)).sum::<f64>()
                as f32
        })
        .collect()
}

/// Najmenšie štvorce: y ≈ Σ a_i cos + b_i sin pri známych frekvenciách; vráti (amplitúdy, fázy, zvyšok v dB).
fn prelozenie(y: &[f32], frekvencie: &[f64]) -> (Vec<f64>, Vec<f64>, f64) {
    let k = 2 * frekvencie.len();
    let baza = |i: usize, j: usize| {
        let u = PI2 * frekvencie[j / 2] * i as f64 / FS;
        if j.is_multiple_of(2) { matematika::cos(u) } else { matematika::sin(u) }
    };
    let mut ata = vec![vec![0.0f64; k + 1]; k];
    for (i, v) in y.iter().enumerate() {
        let b: Vec<f64> = (0..k).map(|j| baza(i, j)).collect();
        for r in 0..k {
            for c in 0..k {
                ata[r][c] += b[r] * b[c];
            }
            ata[r][k] += b[r] * *v as f64;
        }
    }
    // Gaussova eliminácia
    for c in 0..k {
        let p = (c..k).max_by(|a, b| ata[*a][c].abs().total_cmp(&ata[*b][c].abs())).unwrap();
        ata.swap(c, p);
        let pivot = ata[c].clone();
        for (r, riadok) in ata.iter_mut().enumerate() {
            if r != c {
                let f = riadok[c] / pivot[c];
                for (x, p) in riadok.iter_mut().zip(&pivot).skip(c) {
                    *x -= f * p;
                }
            }
        }
    }
    let x: Vec<f64> = (0..k).map(|r| ata[r][k] / ata[r][r]).collect();
    let (mut chyba, mut signal) = (0.0, 0.0);
    for (i, v) in y.iter().enumerate() {
        let m: f64 = (0..k).map(|j| x[j] * baza(i, j)).sum();
        chyba += (*v as f64 - m).powi(2);
        signal += m * m;
    }
    let amp = (0..k / 2).map(|j| (x[2 * j].powi(2) + x[2 * j + 1].powi(2)).sqrt()).collect();
    let faz = (0..k / 2).map(|j| vokoder::atan2(x[2 * j], x[2 * j + 1])).collect();
    (amp, faz, 10.0 * (chyba / signal).log10())
}

fn cele_preladenie(x: &[f32], kanaly: usize, pomer: f64) -> Vec<f32> {
    let mut p = Preladenie::nove(kanaly, pomer, true);
    let mut v = Vec::new();
    for kus in x.chunks(4096 * kanaly) {
        p.spracuj(kus, &mut v);
    }
    p.dokonci(&mut v);
    v
}

/// ustálená časť (bez nábehu a dobehu okna)
fn stred(v: &[f32]) -> &[f32] {
    &v[2 * vokoder::N..v.len() - 2 * vokoder::N]
}

#[test]
fn alfa_1_vystup_je_vstup() {
    let x = sinusy(&[(440.0, 0.3, 0.0), (1234.0, 0.2, 1.0), (5000.0, 0.1, 2.0)], 30_000);
    let mut v = Vokoder::novy(1, 1.0);
    let mut y = Vec::new();
    v.spracuj(&x, &mut y);
    v.dokonci(&mut y);
    assert_eq!(y.len(), x.len());
    let od = vokoder::N;
    let chyba: f64 = x[od..x.len() - od].iter().zip(&y[od..]).map(|(a, b)| ((a - b) as f64).powi(2)).sum();
    let signal: f64 = x[od..x.len() - od].iter().map(|a| (*a as f64).powi(2)).sum();
    let db = 10.0 * (chyba / signal).log10();
    assert!(db < -100.0, "α = 1: zvyšok {db:.1} dB");
}

#[test]
fn sinus_440_na_432_so_zachovanym_tempom() {
    let x = sinusy(&[(440.0, 0.5, 0.0)], 96_000);
    let y = cele_preladenie(&x, 1, crate::POMER_432);
    // dĺžka ostáva (± zaokrúhlenie reťaze)
    assert!(y.len().abs_diff(x.len()) <= 2, "dĺžka {} vs {}", y.len(), x.len());
    let (amp, _, zvysok) = prelozenie(stred(&y), &[432.0]);
    assert!(zvysok <= -90.0, "432 Hz: zvyšok {zvysok:.1} dB");
    assert!((amp[0] - 0.5).abs() < 0.5 * 0.006, "amplitúda {}", amp[0]);
}

/// Akord 16 zložiek po kvartách od 220 Hz (najbližšie zložky 74 Hz). Od 110 Hz (najbližšie 37 Hz – na hranici
/// rozlíšenia okna 4096) namerané −49,7 dB: hlboké súzvuky rieši až dlhšie okno pre basy (krok L3b).
#[test]
fn akord_16_zloziek() {
    let zlozky: Vec<(f64, f64, f64)> =
        (0..16).map(|i| (220.0 * 2f64.powf(i as f64 * 5.0 / 12.0) * 1.003, 0.05, i as f64 * 0.7)).collect();
    let x = sinusy(&zlozky, 96_000);
    let y = cele_preladenie(&x, 1, crate::POMER_432);
    let ciel: Vec<f64> = zlozky.iter().map(|z| z.0 * crate::POMER_432).collect();
    let (amp, _, zvysok) = prelozenie(stred(&y), &ciel);
    assert!(zvysok <= -50.0, "akord: zvyšok {zvysok:.1} dB");
    for a in amp {
        let db = 20.0 * (a / 0.05).log10();
        assert!(db.abs() <= 0.05, "amplitúda zložky {db:.3} dB");
    }
}

/// Dva blízke tóny 40 Hz od seba (rozlíšené oknom 4096); 30 Hz okno nerozlíši – posunú sa spolu (časť 2.3).
#[test]
fn blizke_tony_40_hz() {
    let x = sinusy(&[(1000.0, 0.3, 0.0), (1040.0, 0.3, 0.0)], 96_000);
    let y = cele_preladenie(&x, 1, crate::POMER_432);
    let (_, _, zvysok) = prelozenie(stred(&y), &[1000.0 * crate::POMER_432, 1040.0 * crate::POMER_432]);
    assert!(zvysok <= -50.0, "blízke tóny: zvyšok {zvysok:.1} dB");
}

#[test]
fn stereo_fazovy_rozdiel_ostava() {
    let l = sinusy(&[(440.0, 0.4, 0.0), (660.0, 0.2, 0.0)], 96_000);
    let r = sinusy(&[(440.0, 0.3, 0.5), (660.0, 0.2, -1.0)], 96_000);
    let x: Vec<f32> = l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]).collect();
    let y = cele_preladenie(&x, 2, crate::POMER_432);
    let yl: Vec<f32> = y.iter().step_by(2).copied().collect();
    let yr: Vec<f32> = y.iter().skip(1).step_by(2).copied().collect();
    let ciel = [440.0 * crate::POMER_432, 660.0 * crate::POMER_432];
    let (al, fl, _) = prelozenie(stred(&yl), &ciel);
    let (ar, fr, _) = prelozenie(stred(&yr), &ciel);
    for (j, (cakany, pomer)) in [(0.5f64, 0.3 / 0.4), (-1.0, 1.0)].iter().enumerate() {
        let rozdiel = (fr[j] - fl[j] - cakany + std::f64::consts::PI).rem_euclid(PI2) - std::f64::consts::PI;
        assert!(rozdiel.abs().to_degrees() <= 3.0, "zložka {j}: fáza {:.2}°", rozdiel.to_degrees());
        assert!((ar[j] / al[j] - pomer).abs() < 0.01, "zložka {j}: pomer hladín {}", ar[j] / al[j]);
    }
}

#[test]
fn uder_v_tichu_bez_predozveny() {
    // jeden krátky úder (5 ms šum s obálkou) uprostred ticha
    let mut x = vec![0.0f32; 96_000];
    let mut s = 12345u64;
    for i in 0..240 {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
        let obalka = matematika::exp(-(i as f64) / 40.0) as f32;
        x[48_000 + i] = (((s >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0) * 0.8 * obalka;
    }
    let y = cele_preladenie(&x, 1, crate::POMER_432);
    let energia = |v: &[f32]| v.iter().map(|a| (*a as f64).powi(2)).sum::<f64>();
    let uder = energia(&y[47_800..48_800]);
    // predozvena: energia v 85 ms pred úderom (okrem posledných 2 ms – oneskorenie prevzorkovača a filtra)
    let pred = energia(&y[48_000 - 4096..47_900]);
    let db = 10.0 * (pred / uder).log10();
    assert!(db <= -90.0, "predozvena {db:.1} dB");
}

/// Výpis nameraných hodnôt (`cargo test -p lyra-ladenie --release -- --ignored --nocapture`).
#[test]
#[ignore]
fn vypis_merani_vokodera() {
    let x = sinusy(&[(440.0, 0.5, 0.0)], 96_000);
    let y = cele_preladenie(&x, 1, crate::POMER_432);
    println!("vokodér 440 → 432 Hz: zvyšok {:.1} dB", prelozenie(stred(&y), &[432.0]).2);
    let x = sinusy(&[(1000.0, 0.5, 0.0)], 96_000);
    let y = cele_preladenie(&x, 1, crate::POMER_432);
    println!("vokodér 1 kHz: zvyšok {:.1} dB", prelozenie(stred(&y), &[1000.0 * crate::POMER_432]).2);
    // úder v tichu: predozvena
    let mut x = vec![0.0f32; 96_000];
    let mut s = 12345u64;
    for i in 0..240 {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
        let obalka = matematika::exp(-(i as f64) / 40.0) as f32;
        x[48_000 + i] = (((s >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0) * 0.8 * obalka;
    }
    let y = cele_preladenie(&x, 1, crate::POMER_432);
    let energia = |v: &[f32]| v.iter().map(|a| (*a as f64).powi(2)).sum::<f64>();
    println!(
        "vokodér úder v tichu: predozvena {:.1} dB",
        10.0 * (energia(&y[48_000 - 4096..47_900]) / energia(&y[47_800..48_800])).log10()
    );
    // stereo
    let l = sinusy(&[(440.0, 0.4, 0.0)], 96_000);
    let r = sinusy(&[(440.0, 0.3, 0.5)], 96_000);
    let st: Vec<f32> = l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]).collect();
    let y = cele_preladenie(&st, 2, crate::POMER_432);
    let yl: Vec<f32> = y.iter().step_by(2).copied().collect();
    let yr: Vec<f32> = y.iter().skip(1).step_by(2).copied().collect();
    let (_, fl, _) = prelozenie(stred(&yl), &[432.0]);
    let (_, fr, _) = prelozenie(stred(&yr), &[432.0]);
    println!("vokodér stereo: odchýlka fázy medzi kanálmi {:.3}°", (fr[0] - fl[0] - 0.5).to_degrees());
    for d in [30.0, 40.0, 60.0, 100.0] {
        let x = sinusy(&[(1000.0, 0.3, 0.0), (1000.0 + d, 0.3, 0.0)], 96_000);
        let y = cele_preladenie(&x, 1, crate::POMER_432);
        let ciel = [1000.0 * crate::POMER_432, (1000.0 + d) * crate::POMER_432];
        println!("vokodér 1000 + {d} Hz (blízke tóny): zvyšok {:.1} dB", prelozenie(stred(&y), &ciel).2);
    }
    for zaklad in [110.0, 220.0] {
        let zlozky: Vec<(f64, f64, f64)> = (0..16)
            .map(|i| (zaklad * 2f64.powf(i as f64 * 5.0 / 12.0) * 1.003, 0.05, i as f64 * 0.7))
            .collect();
        let x = sinusy(&zlozky, 96_000);
        let y = cele_preladenie(&x, 1, crate::POMER_432);
        let ciel: Vec<f64> = zlozky.iter().map(|z| z.0 * crate::POMER_432).collect();
        println!("vokodér akord 16 zložiek od {zaklad} Hz: zvyšok {:.1} dB", prelozenie(stred(&y), &ciel).2);
    }
    let zlozky: Vec<(f64, f64, f64)> =
        (0..16).map(|i| (110.0 * 2f64.powf(i as f64 * 5.0 / 12.0) * 1.003, 0.05, i as f64 * 0.7)).collect();
    let x = sinusy(&zlozky, 96_000);
    let y = cele_preladenie(&x, 1, crate::POMER_432);
    let ciel: Vec<f64> = zlozky.iter().map(|z| z.0 * crate::POMER_432).collect();
    println!("vokodér akord 16 zložiek: zvyšok {:.1} dB", prelozenie(stred(&y), &ciel).2);
}

/// Čas výpočtu: 60 s sterea 48 kHz cez vokodér a prevzorkovač (len orientačne – na tomto stroji, nie na krabičke).
#[test]
#[ignore]
fn vypis_casu() {
    let l = sinusy(&[(440.0, 0.3, 0.0), (660.0, 0.2, 1.0), (3000.0, 0.05, 2.0)], 48_000 * 60);
    let x: Vec<f32> = l.iter().flat_map(|a| [*a, *a * 0.8]).collect();
    let od = std::time::Instant::now();
    let y = cele_preladenie(&x, 2, crate::POMER_432);
    let t = od.elapsed();
    println!(
        "60 s sterea: {:.0} ms ({:.2} % jedného jadra tohto stroja), výstup {} vzoriek",
        t.as_secs_f64() * 1000.0,
        t.as_secs_f64() / 60.0 * 100.0,
        y.len() / 2
    );
}

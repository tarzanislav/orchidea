//! **Priepustnosť pamäte dosky** (`hevc_meranie --pamat`): čítanie, zápis a kópia veľkých polí (16 MiB na vlákno –
//! viac ako vyrovnávacie pamäte) v 1 a v N vláknach naraz. Spolu s hardvérovými počítadlami (`--citace`,
//! udalosť `zbernica`) ukáže, akú časť priepustnosti dekódovanie využíva – či ho brzdí pamäť.
//!
//! Čisto vlastný kód bez `unsafe`: súčet `u64` (čítanie), `fill` (zápis), `copy_from_slice` (kópia; počíta sa
//! čítanie aj zápis). Každý test beží 3-krát, berie sa najlepší čas (najmenej rušený). Chladný systém: spolu ≈ 1 až 2 s
//! práce na vlákno.

use std::time::Instant;

/// Veľkosť poľa na vlákno (MiB).
const MIB: usize = 16;
/// Opakovaní každého testu (najlepší čas).
const OPAKOVANI: usize = 3;

/// Výsledok pre jeden počet vlákien (MB/s, spolu za všetky vlákna; MB = 10⁶ B).
#[derive(Debug, Clone, Copy)]
pub struct Priepustnost {
    pub vlakna: usize,
    pub citanie: f64,
    pub zapis: f64,
    /// prenesené bajty kópie (čítanie + zápis) za sekundu
    pub kopia: f64,
}

/// Odmeria čítanie, zápis a kópiu v `vlakna` vláknach naraz.
pub fn zmeraj(vlakna: usize) -> Priepustnost {
    let n = MIB * 1024 * 1024 / 8;
    let bajty = (n * 8 * vlakna) as f64;
    let najlepsi = |f: &(dyn Fn(&mut [u64], &mut [u64]) + Sync)| -> f64 {
        // nenulové hodnoty: vec![0; n] by dostal od systému nulové stránky (všetky na jednu fyzickú stránku) a čítanie
        // by išlo z vyrovnávacej pamäte – meranie 4. 12. na 03 tým nadsadilo čítanie a kópiu
        let mut polia: Vec<(Vec<u64>, Vec<u64>)> =
            (0..vlakna).map(|i| (vec![i as u64 + 1; n], vec![1; n])).collect();
        let mut naj = f64::MAX;
        for _ in 0..OPAKOVANI {
            let t = Instant::now();
            std::thread::scope(|s| {
                for (a, b) in polia.iter_mut() {
                    s.spawn(move || f(a, b));
                }
            });
            naj = naj.min(t.elapsed().as_secs_f64());
        }
        naj.max(1e-9)
    };
    let citanie = najlepsi(&|a, _| {
        let s: u64 = a.iter().fold(0u64, |s, &x| s.wrapping_add(x));
        std::hint::black_box(s);
    });
    let zapis = najlepsi(&|a, _| {
        a.fill(std::hint::black_box(7));
        std::hint::black_box(&a[n / 2]);
    });
    let kopia = najlepsi(&|a, b| {
        b.copy_from_slice(a);
        std::hint::black_box(&b[n / 2]);
    });
    Priepustnost {
        vlakna,
        citanie: bajty / citanie / 1e6,
        zapis: bajty / zapis / 1e6,
        kopia: 2.0 * bajty / kopia / 1e6,
    }
}

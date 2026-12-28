//! Dlhá skúška odolnosti H.264 na skutočných tokoch: náhodne poškodené jednotky NAL (prevrátené bity, skrátenie,
//! vynechanie, zdvojenie) cez prehrávacie rozhranie (`nal`, `koniec`) s vláknami a s prepínaním stupňov chladu
//! (`len_klucove`, `preskakuj_nereferencne`) a posunmi (`reset`). Hľadá pády (panika) a zaseknutie.
//!
//! `h264_nahodne_chyby <sekúnd> <tok.264>...` – vypíše počet behov a pri panike tok, semienko a správu (koniec 1).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

use orchidea_h264_dekoder::Dekoder;
use orchidea_hevc::nal::jednotky_annex_b;

/// xorshift64* – deterministické semienko pre zopakovanie
struct Nahoda(u64);

impl Nahoda {
    fn dalsie(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn pod(&mut self, n: usize) -> usize {
        (self.dalsie() % n.max(1) as u64) as usize
    }
}

/// Jeden beh: poškodenie podľa semienka, dekódovanie cez prehrávacie rozhranie.
fn beh(jednotky: &[&[u8]], semienko: u64) -> usize {
    let mut r = Nahoda(semienko | 1);
    let mut d = Dekoder::novy().s_vlaknami(1 + r.pod(4));
    let mut vydane = 0;
    let hustota = 1 + r.pod(40); // priemerne jedna chyba na `hustota` jednotiek
    let mut i = 0;
    while i < jednotky.len() {
        let mut j = jednotky[i].to_vec();
        if r.pod(hustota) == 0 {
            match r.pod(6) {
                0 | 1 => {
                    for _ in 0..1 + r.pod(8) {
                        let k = r.pod(j.len());
                        j[k] ^= 1 << r.pod(8);
                    }
                }
                2 => j.truncate(r.pod(j.len()) + 1),
                3 => {
                    i += 1;
                    continue;
                }
                4 => vydane += d.nal(&j).len(),
                _ => {
                    // úsek náhodných bajtov za hlavičkou NAL
                    let k = r.pod(j.len());
                    for b in j.iter_mut().skip(k).take(1 + r.pod(64)) {
                        *b = r.dalsie() as u8;
                    }
                }
            }
        }
        match r.pod(200) {
            0 => d.len_klucove(r.pod(2) == 0),
            1 => d.preskakuj_nereferencne(r.pod(2) == 0),
            2 => vydane += d.koniec().len(),
            3 => d.reset(),
            _ => {}
        }
        vydane += d.nal(&j).len();
        i += 1;
    }
    vydane += d.koniec().len();
    let _ = d.statistika_teraz();
    vydane
}

fn main() {
    let arg: Vec<String> = std::env::args().collect();
    let sekund: u64 = arg.get(1).and_then(|s| s.parse().ok()).unwrap_or(60);
    let toky: Vec<(String, Vec<u8>)> =
        arg[2..].iter().map(|c| (c.clone(), std::fs::read(c).expect("tok sa nedá prečítať"))).collect();
    assert!(!toky.is_empty(), "použitie: h264_nahodne_chyby <sekúnd> <tok.264>...");
    std::panic::set_hook(Box::new(|_| {}));
    let koniec = Instant::now() + Duration::from_secs(sekund);
    let (mut behov, mut obrazov, mut najdlhsi) = (0u64, 0usize, Duration::ZERO);
    let mut semienko = 0x9e37_79b9_7f4a_7c15u64;
    while Instant::now() < koniec {
        for (meno, tok) in &toky {
            semienko = semienko.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let jednotky = jednotky_annex_b(tok);
            let t = Instant::now();
            match catch_unwind(AssertUnwindSafe(|| beh(&jednotky, semienko))) {
                Ok(n) => obrazov += n,
                Err(e) => {
                    let sprava = e
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_default();
                    println!("PANIKA {meno} semienko {semienko:#x}: {sprava}");
                    std::process::exit(1);
                }
            }
            najdlhsi = najdlhsi.max(t.elapsed());
            behov += 1;
            if Instant::now() >= koniec {
                break;
            }
        }
    }
    println!("behov {behov}, vydaných obrazov {obrazov}, najdlhší beh {najdlhsi:?}, bez pádu");
}

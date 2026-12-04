//! Vypíše maticu kódu QR pre nezávislého rozhodcu (`nastroje/qr_rozhodca.py`): na vstupe riadky
//! `úroveň maska hex-dáta` (maska `-` = vyber podľa penalizácie), na výstupe `verzia maska strana` a riadky 0/1.

use orchidea_formaty::qr::{Uroven, zakoduj_s_maskou};
use std::io::{BufRead, Write};

fn main() {
    let vstup = std::io::stdin();
    let mut von = std::io::BufWriter::new(std::io::stdout());
    for riadok in vstup.lock().lines() {
        let riadok = riadok.expect("vstup");
        let casti: Vec<&str> = riadok.split_whitespace().collect();
        let [u, m, hex] = casti[..] else { continue };
        let u = match u {
            "L" => Uroven::L,
            "M" => Uroven::M,
            "Q" => Uroven::Q,
            _ => Uroven::H,
        };
        let maska = m.parse::<u8>().ok();
        let data: Vec<u8> =
            (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex")).collect();
        match zakoduj_s_maskou(&data, u, maska) {
            Ok(k) => {
                writeln!(von, "{} {} {}", k.verzia, k.maska, k.strana).unwrap();
                for y in 0..k.strana {
                    let r: String = (0..k.strana).map(|x| if k.tmavy(x, y) { '1' } else { '0' }).collect();
                    writeln!(von, "{r}").unwrap();
                }
            }
            Err(e) => writeln!(von, "chyba {e}").unwrap(),
        }
    }
}

// SPDX-License-Identifier: Apache-2.0
//! Skúšobné vydanie pre CI (`nastroje/skuska_aktualizacie.ps1`): podpíše inštalátor **verejnými skúšobnými kľúčmi** a na
//! tomto počítači ho podáva ako GitHub. Ostrý program také vydanie nikdy neprijme.
//!
//! `skusobne_vydanie <port> <inštalátor> <verzia> <čas> <výpis>` – výpis má na každú požiadavku riadok.
//! Inštalátor bez znaku skúšobnej zostavy odmietne: dokazuje to, že nástroj vydania by ho spoznal.

use orchidea_kryptografia::dvojpodpis::{SKUSOBNE_SEMENO, TajneKluce};
use sklenik_korene::vydanie_windows::{SUBOR, Vydanie, ZNAK_SKUSOBNEJ_ZOSTAVY, instalator, podpis};
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [port, subor, verzia, cas, vypis] = &a[..] else {
        return Err("použitie: skusobne_vydanie <port> <inštalátor> <verzia> <čas> <výpis>".into());
    };
    let data = std::fs::read(subor).map_err(|e| format!("{subor}: {e}"))?;
    let znak = ZNAK_SKUSOBNEJ_ZOSTAVY.as_bytes();
    if !data.windows(znak.len()).any(|w| w == znak) {
        return Err("inštalátor nie je zo skúšobnej zostavy".into());
    }
    let v = Vydanie::nove(false, verzia, cas.parse().map_err(|_| "zlý čas")?, 0, &data)?;
    let stav = podpis(&TajneKluce::z_nahody(&SKUSOBNE_SEMENO), &v, &[7; 16]).ok_or("podpis zlyhal")?;
    let mena = [(instalator(verzia), data), (SUBOR.to_string(), stav.into_bytes())];
    let l =
        TcpListener::bind(("127.0.0.1", port.parse().map_err(|_| "zlý port")?)).map_err(|e| e.to_string())?;
    let mut von = OpenOptions::new().create(true).append(true).open(vypis).map_err(|e| e.to_string())?;
    println!("podávam {verzia}");
    for s in l.incoming().flatten() {
        // klient smie spojenie kedykoľvek zavrieť
        let _ = obsluz(&s, &mena, &mut von);
    }
    Ok(())
}

fn obsluz(s: &TcpStream, mena: &[(String, Vec<u8>)], von: &mut impl Write) -> std::io::Result<()> {
    let mut hlava = Vec::new();
    for r in BufReader::new(s).lines() {
        let r = r?;
        if r.is_empty() {
            break;
        }
        hlava.push(r);
    }
    writeln!(von, "{}", hlava.join(" | "))?;
    von.flush()?;
    let ziadost = hlava.first().map(String::as_str).unwrap_or_default();
    let cesta = ziadost.strip_prefix("GET ").and_then(|t| t.split(' ').next()).unwrap_or_default();
    let od: usize = hlava
        .iter()
        .find_map(|r| r.to_ascii_lowercase().strip_prefix("range: bytes=")?.strip_suffix('-')?.parse().ok())
        .unwrap_or(0);
    let mut s = s;
    match mena.iter().find(|m| cesta.ends_with(&format!("/{}", m.0))) {
        Some((_, d)) if od < d.len() => {
            let n = d.len();
            let (stav, rozsah) = match od {
                0 => ("200 OK", String::new()),
                _ => ("206 Partial Content", format!("Content-Range: bytes {od}-{}/{n}\r\n", n - 1)),
            };
            write!(s, "HTTP/1.1 {stav}\r\nContent-Length: {}\r\n{rozsah}Connection: close\r\n\r\n", n - od)?;
            s.write_all(&d[od..])
        }
        _ => write!(s, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
    }
}

//! Dvojitý podpis z príkazového riadka (H500) – pre krížovú skúšku s OpenSSL (`nastroje/dvojpodpis_rozhodca.py`) a na
//! vyskúšanie vzorov v iných projektoch. Podpisuje **len verejným skúšobným kľúčom**, ostré podpisy robí
//! `orchidea-zberac`.
//!
//! ```text
//! cargo run --release -p orchidea-kryptografia --example dvojpodpis -- podpis <kontext> <správa> <súbor podpisu>
//! cargo run --release -p orchidea-kryptografia --example dvojpodpis -- over <p384> <slhdsa> <kontext> <správa> <podpis>
//! ```

use orchidea_kryptografia::dvojpodpis::{self, SKUSOBNE_KLUCE, SKUSOBNE_SEMENO, TajneKluce, VerejneKluce};
use std::process::ExitCode;

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    let vysledok = match a[..] {
        ["podpis", kontext, sprava, podpis] => podpis_skusobny(kontext, sprava, podpis),
        ["over", p384, slhdsa, kontext, sprava, podpis] => {
            over(&VerejneKluce { p384, slhdsa }, kontext, sprava, podpis)
        }
        _ => Err(
            "použitie: podpis <kontext> <správa> <podpis> | over <p384> <slhdsa> <kontext> <správa> <podpis>"
                .to_string(),
        ),
    };
    match vysledok {
        Ok(t) => {
            println!("{t}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn citaj(subor: &str) -> Result<Vec<u8>, String> {
    std::fs::read(subor).map_err(|e| format!("{subor}: {e}"))
}

fn podpis_skusobny(kontext: &str, sprava: &str, podpis: &str) -> Result<String, String> {
    let t = TajneKluce::z_nahody(&SKUSOBNE_SEMENO).podpis(kontext, &citaj(sprava)?, &[0; 16]);
    std::fs::write(podpis, t.ok_or("podpis sa nepodaril (kontext?)")?)
        .map_err(|e| format!("{podpis}: {e}"))?;
    Ok(format!("p384={}\nslhdsa={}", SKUSOBNE_KLUCE.p384, SKUSOBNE_KLUCE.slhdsa))
}

fn over(kluce: &VerejneKluce<'_>, kontext: &str, sprava: &str, podpis: &str) -> Result<String, String> {
    let text = String::from_utf8(citaj(podpis)?).map_err(|_| "súbor podpisu nie je text".to_string())?;
    dvojpodpis::over(kluce, kontext, &citaj(sprava)?, &text).map_err(|e| format!("NEPLATÍ: {e}"))?;
    Ok("platí: sedia oba podpisy".into())
}

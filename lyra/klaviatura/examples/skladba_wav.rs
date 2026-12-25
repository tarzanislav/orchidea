//! Zahrá vstavanú skladbu (alebo súbor ABC) syntézou klavíra do súboru WAV – na vypočutie a pre CI.
//!
//! `cargo run --release -p lyra-klaviatura --example skladba_wav -- <meno|subor.abc> <vystup.wav> [432] [sprievod]`

use lyra_klaviatura::abc::citaj;
use lyra_klaviatura::hra::{Prehravac, Udalost, ms_na_tik};
use lyra_klaviatura::klavir::Klavir;
use lyra_klaviatura::ladenie::Ladenie;
use lyra_klaviatura::sprievod::sprievod;
use lyra_klaviatura::{FS, SKLADBY};

fn main() {
    let arg: Vec<String> = std::env::args().collect();
    if arg.len() < 3 {
        eprintln!("použitie: skladba_wav <meno|subor.abc> <vystup.wav> [432] [sprievod]");
        std::process::exit(2);
    }
    let text = match SKLADBY.iter().find(|(m, _)| *m == arg[1]) {
        Some((_, t)) => t.to_string(),
        None => std::fs::read_to_string(&arg[1]).unwrap_or_else(|e| panic!("{}: {e}", arg[1])),
    };
    let skladba = citaj(&text).unwrap_or_else(|e| panic!("riadok {}: {}", e.riadok, e.dovod));
    let ladenie = if arg[3..].iter().any(|a| a == "432") { Ladenie::A432 } else { Ladenie::A440 };
    let s_sprievodom = arg[3..].iter().any(|a| a == "sprievod");
    let mt = ms_na_tik(skladba.tempo, 1.0);
    // melódia silnejšie, sprievod tichšie
    let mut stopy = vec![(Prehravac::novy(&skladba.noty, mt), 90u8)];
    if s_sprievodom {
        stopy.push((Prehravac::novy(&sprievod(&skladba), mt), 55));
    }
    let mut k = Klavir::novy(FS, ladenie);
    let mut zvuk: Vec<f32> = Vec::new();
    // krok 1 ms = 48 vzoriek
    while stopy.iter().any(|(p, _)| !p.hotovo()) {
        for (p, sila) in &mut stopy {
            for u in p.posun(1.0) {
                match u {
                    Udalost::Stlac(n) => k.stlac(n, *sila),
                    Udalost::Pusti(n) => k.pusti(n),
                }
            }
        }
        k.generuj((FS / 1000.0) as usize, &mut zvuk);
    }
    k.generuj((2.0 * FS) as usize, &mut zvuk); // doznenie
    zapis_wav(&arg[2], &zvuk);
    println!(
        "{}: {} nôt{}, {:.1} s, takt {}/{}, tempo {:.0}, ladenie a¹ = {} Hz",
        skladba.nazov,
        skladba.noty.len(),
        if s_sprievodom { " so sprievodom" } else { "" },
        zvuk.len() as f64 / 2.0 / FS,
        skladba.takt.0,
        skladba.takt.1,
        skladba.tempo,
        ladenie.a_hz()
    );
}

/// WAV PCM 16 bit stereo 48 kHz (RIFF, Microsoft/IBM 1991).
fn zapis_wav(cesta: &str, zvuk: &[f32]) {
    let data = (zvuk.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&48_000u32.to_le_bytes());
    b.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for &v in zvuk {
        b.extend_from_slice(&((v.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
    }
    std::fs::write(cesta, b).unwrap_or_else(|e| panic!("{cesta}: {e}"));
}

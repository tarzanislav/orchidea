//! **Skúšobný nástroj ladenia** (krok L11 z H433) – pre nezávislého rozhodcu v CI (`nastroje/ladenie_rozhodca.py`).
//! Nie je súčasťou krabičky.
//!
//! ```text
//! cargo run --release -p lyra-ladenie --example ladenie_wav -- verne|tempo <vstup.wav> <vystup.wav>
//! cargo run --release -p lyra-ladenie --example ladenie_wav -- meraj <vstup.wav>
//! ```
//!
//! - `verne` – len prevzorkovanie 55 : 54 (tón × 54/55, dĺžka × 55/54); `tempo` – vokodér + prevzorkovač;
//! - `meraj` – vypíše `I=<LUFS> TP=<dBTP> LADENIE=<Hz|-> ISTOTA=<…>`.
//!
//! WAV: PCM 16 bitov alebo plávajúca čiarka 32 bitov, ľubovoľný počet kanálov; výstup vždy 32-bit float.

use std::io::{Read, Write};

use lyra_ladenie::hlasitost::{MeracHlasitosti, MeracSpicky, db};
use lyra_ladenie::merac_ladenia::MeracLadenia;
use lyra_ladenie::retaz::Preladenie;

struct Wav {
    kanaly: usize,
    fs: u32,
    vzorky: Vec<f32>,
}

fn citaj(cesta: &str) -> Result<Wav, String> {
    let mut d = Vec::new();
    std::fs::File::open(cesta)
        .and_then(|mut f| f.read_to_end(&mut d))
        .map_err(|e| format!("{cesta}: {e}"))?;
    if d.len() < 12 || &d[..4] != b"RIFF" || &d[8..12] != b"WAVE" {
        return Err("nie je WAV".into());
    }
    let u16_ = |i: usize| u16::from_le_bytes([d[i], d[i + 1]]);
    let u32_ = |i: usize| u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]);
    let (mut i, mut fmt, mut data) = (12usize, None, None);
    while i + 8 <= d.len() {
        let dlzka = u32_(i + 4) as usize;
        let telo = (i + 8, (i + 8 + dlzka).min(d.len()));
        match &d[i..i + 4] {
            b"fmt " => fmt = Some(telo),
            b"data" => data = Some(telo),
            _ => {}
        }
        i += 8 + dlzka + (dlzka & 1);
    }
    let (f, (od, po)) = (fmt.ok_or("chýba fmt")?, data.ok_or("chýba data")?);
    let (format, kanaly, fs, bity) = (u16_(f.0), u16_(f.0 + 2) as usize, u32_(f.0 + 4), u16_(f.0 + 14));
    let format = if format == 0xFFFE { u16_(f.0 + 24) } else { format };
    let vzorky = match (format, bity) {
        (1, 16) => {
            d[od..po].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect()
        }
        (3, 32) => d[od..po].chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect(),
        _ => return Err(format!("nepodporovaný WAV (formát {format}, {bity} bitov)")),
    };
    Ok(Wav { kanaly, fs, vzorky })
}

fn zapis(cesta: &str, w: &Wav) -> Result<(), String> {
    let data = w.vzorky.len() * 4;
    let mut v = Vec::with_capacity(44 + data);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&((36 + data) as u32).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&3u16.to_le_bytes());
    v.extend_from_slice(&(w.kanaly as u16).to_le_bytes());
    v.extend_from_slice(&w.fs.to_le_bytes());
    v.extend_from_slice(&(w.fs * 4 * w.kanaly as u32).to_le_bytes());
    v.extend_from_slice(&(4 * w.kanaly as u16).to_le_bytes());
    v.extend_from_slice(&32u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&(data as u32).to_le_bytes());
    for x in &w.vzorky {
        v.extend_from_slice(&x.to_le_bytes());
    }
    std::fs::File::create(cesta).and_then(|mut f| f.write_all(&v)).map_err(|e| format!("{cesta}: {e}"))
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r = (|| -> Result<(), String> {
        match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            [rezim @ ("verne" | "tempo"), vstup, vystup] => {
                let w = citaj(vstup)?;
                let mut p = Preladenie::nove(w.kanaly, lyra_ladenie::POMER_432, rezim == "tempo");
                let mut v = Vec::new();
                for kus in w.vzorky.chunks(4096 * w.kanaly) {
                    p.spracuj(kus, &mut v);
                }
                p.dokonci(&mut v);
                zapis(vystup, &Wav { kanaly: w.kanaly, fs: w.fs, vzorky: v })
            }
            ["meraj", vstup] => {
                let w = citaj(vstup)?;
                let mut h = MeracHlasitosti::novy(w.kanaly, w.fs as f64);
                let mut s = MeracSpicky::novy(w.kanaly);
                let mut l = MeracLadenia::novy(w.kanaly, w.fs as f64);
                h.pridaj(&w.vzorky);
                s.pridaj(&w.vzorky);
                l.pridaj(&w.vzorky);
                let i = h.integrovana().map_or("-".to_string(), |x| format!("{x:.2}"));
                let ladenie = l.ladenie();
                println!(
                    "I={i} TP={:.2} LADENIE={} ISTOTA={}",
                    db(s.najvacsia()),
                    ladenie.map_or("-".into(), |x| format!("{:.2}", x.a_hz)),
                    ladenie.map_or("-".into(), |x| format!("{:?}", x.istota))
                );
                Ok(())
            }
            _ => Err("použitie: ladenie_wav verne|tempo <vstup.wav> <vystup.wav> | meraj <vstup.wav>".into()),
        }
    })();
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(2);
    }
}

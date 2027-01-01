// SPDX-License-Identifier: Apache-2.0
//! Dekóduje film VP8 (súbor IVF) na snímky I420 – pre porovnanie s nezávislým dekodérom
//! (`nastroje/vp8_rozhodca.py`) a meranie rýchlosti: `vp8_yuv <film.ivf> [<výstup>]`.

use orchidea_formaty::obraz::Limity;
use orchidea_formaty::webp::vp8::film::Dekoder;
use std::io::{self, Write};
use std::time::Instant;

fn main() -> io::Result<()> {
    let mut a = std::env::args_os().skip(1);
    let ivf = std::fs::read(a.next().ok_or(io::ErrorKind::InvalidInput)?)?;
    let mut von = a.next().map(std::fs::File::create).transpose()?.map(io::BufWriter::new);
    let mut d = Dekoder::novy(Limity::default());
    let (mut snimok, mut chyb, mut cas) = (0u32, 0u32, 0.0);
    // hlavička súboru má 32 bajtov, hlavička snímky 12 (dĺžka a čas)
    let mut zvysok = ivf.get(32..).unwrap_or_default();
    while let Some((h, po)) = zvysok.split_first_chunk::<12>() {
        let n = u32::from_le_bytes([h[0], h[1], h[2], h[3]]) as usize;
        let paket = po.get(..n).unwrap_or(po);
        zvysok = &po[paket.len()..];
        let od = Instant::now();
        let vysledok = d.dekoduj(paket);
        cas += od.elapsed().as_secs_f64();
        match vysledok {
            Ok((s, true)) => {
                snimok += 1;
                if let Some(v) = &mut von {
                    let (fs, fv) = (s.sirka.div_ceil(2), s.vyska.div_ceil(2));
                    let roviny = [
                        (&s.y, s.y_krok, s.sirka, s.vyska),
                        (&s.u, s.uv_krok, fs, fv),
                        (&s.v, s.uv_krok, fs, fv),
                    ];
                    for (r, krok, sirka, vyska) in roviny {
                        for riadok in r.chunks_exact(krok).take(vyska) {
                            v.write_all(&riadok[..sirka])?;
                        }
                    }
                }
            }
            Ok(_) => {}
            Err(e) => {
                chyb += 1;
                eprintln!("{e}");
            }
        }
    }
    eprintln!("snímok {snimok}, chýb {chyb}, {:.2} ms na snímku", cas * 1e3 / f64::from(snimok.max(1)));
    Ok(())
}

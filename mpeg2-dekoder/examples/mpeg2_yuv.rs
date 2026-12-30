// SPDX-License-Identifier: Apache-2.0
//! Dekóduje holý tok MPEG-2 alebo MPEG-1 na snímky I420 – pre porovnanie s nezávislým dekodérom
//! (`nastroje/mpeg2_rozhodca.py`) a meranie rýchlosti: `mpeg2_yuv <tok> [<výstup>]`.

use orchidea_mpeg2_dekoder::Dekoder;
use std::io::{self, Write};
use std::time::Instant;

fn main() -> io::Result<()> {
    let mut a = std::env::args_os().skip(1);
    let tok = std::fs::read(a.next().ok_or(io::ErrorKind::InvalidInput)?)?;
    let mut von = a.next().map(std::fs::File::create).transpose()?.map(io::BufWriter::new);
    // paket = všetko po ďalšiu hlavičku obrazu
    let mut zaciatky: Vec<usize> =
        (0..tok.len().saturating_sub(3)).filter(|i| tok[*i..].starts_with(&[0, 0, 1, 0])).collect();
    zaciatky.push(tok.len());
    zaciatky[0] = 0;
    let (mut d, mut snimok, mut cas) = (Dekoder::novy(), 0u32, 0.0);
    let mut yuv = Vec::new();
    for (i, z) in zaciatky.windows(2).enumerate() {
        let od = Instant::now();
        let mut obrazy = d.paket(&tok[z[0]..z[1]], i as u64).map_err(io::Error::other)?;
        if i + 2 == zaciatky.len() {
            obrazy.extend(d.koniec());
        }
        cas += od.elapsed().as_secs_f64();
        for o in obrazy {
            snimok += 1;
            if let Some(v) = &mut von {
                yuv.clear();
                o.zapis_yuv(&mut yuv);
                v.write_all(&yuv)?;
            }
        }
    }
    eprintln!("snímok {snimok}, chýb {}, {:.2} ms na snímku", d.chyb(), cas * 1e3 / f64::from(snimok.max(1)));
    Ok(())
}

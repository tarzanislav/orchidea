//! Holý tok Motion JPEG na snímky 4:2:0 (I420) – porovnanie s nezávislým dekodérom a meranie rýchlosti:
//! `mjpeg_yuv <tok> [<výstup>]`.

use orchidea_formaty::jpeg::film;
use orchidea_formaty::obraz::Limity;
use std::io::{self, Write};
use std::time::Instant;

fn main() -> io::Result<()> {
    let mut a = std::env::args_os().skip(1);
    let tok = std::fs::read(a.next().ok_or(io::ErrorKind::InvalidInput)?)?;
    let mut von = a.next().map(std::fs::File::create).transpose()?.map(io::BufWriter::new);
    let zaciatok = |i: &usize| tok[*i..].starts_with(&[0xFF, 0xD8, 0xFF]);
    let mut z: Vec<usize> = (0..tok.len().saturating_sub(2)).filter(zaciatok).collect();
    z.push(tok.len());
    let mut cas = 0.0;
    for w in z.windows(2) {
        let od = Instant::now();
        let s = film::citaj(&tok[w[0]..w[1]], &Limity::default()).map_err(io::Error::other)?;
        cas += od.elapsed().as_secs_f64();
        if let Some(v) = &mut von {
            s.roviny.iter().try_for_each(|r| v.write_all(r))?;
        }
    }
    let snimok = z.len() - 1;
    eprintln!("snímok {snimok}, {:.2} ms na snímku", cas * 1e3 / snimok.max(1) as f64);
    Ok(())
}

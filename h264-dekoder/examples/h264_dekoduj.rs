//! Dekóduje tok H.264 (Annex B) do surového YUV 4:2:0: `h264_dekoduj vstup.264 vystup.yuv`.
//! Premenná prostredia `ORCHIDEA_H264_VLAKNA` = počet súbežne dekódovaných obrazov (predvolene 1),
//! `ORCHIDEA_H264_CELY` = výstup bez orezania (celé makrobloky), `ORCHIDEA_H264_LEN_KLUCOVE` = len kľúčové obrazy
//! (`Dekoder::len_klucove`).

use orchidea_h264_dekoder::Dekoder;
use orchidea_hevc::nal::jednotky_annex_b;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 3 {
        eprintln!("použitie: h264_dekoduj vstup.264 vystup.yuv");
        std::process::exit(2);
    }
    let tok = std::fs::read(&a[1]).expect("vstup");
    let vlakna = std::env::var("ORCHIDEA_H264_VLAKNA").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let mut d = Dekoder::novy().s_vlaknami(vlakna);
    d.len_klucove(std::env::var_os("ORCHIDEA_H264_LEN_KLUCOVE").is_some());
    let cely = std::env::var_os("ORCHIDEA_H264_CELY").is_some();
    let mut out = Vec::new();
    let mut obrazov = 0;
    let mut rozmer = (0, 0);
    for (i, n) in jednotky_annex_b(&tok).into_iter().enumerate() {
        if let Err(e) = d.spracuj(n) {
            eprintln!("NAL {i}: {e}");
            std::process::exit(1);
        }
        while let Some(o) = d.obraz() {
            if cely {
                o.zapis_yuv_cely(&mut out);
            } else {
                o.zapis_yuv(&mut out);
            }
            rozmer = if cely { (o.sirka(), o.vyska()) } else { (o.sirka_okna(), o.vyska_okna()) };
            obrazov += 1;
        }
    }
    d.dokonci_tok().expect("koniec");
    while let Some(o) = d.obraz() {
        if cely {
            o.zapis_yuv_cely(&mut out);
        } else {
            o.zapis_yuv(&mut out);
        }
        rozmer = if cely { (o.sirka(), o.vyska()) } else { (o.sirka_okna(), o.vyska_okna()) };
        obrazov += 1;
    }
    std::fs::write(&a[2], &out).expect("výstup");
    eprintln!("{obrazov} obrazov {}x{}", rozmer.0, rozmer.1);
}

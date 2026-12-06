//! Dekóduje tok H.264 (Annex B) do surového YUV 4:2:0: `h264_dekoduj vstup.264 vystup.yuv`.

use orchidea_h264_dekoder::Dekoder;
use orchidea_hevc::nal::jednotky_annex_b;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 3 {
        eprintln!("použitie: h264_dekoduj vstup.264 vystup.yuv");
        std::process::exit(2);
    }
    let tok = std::fs::read(&a[1]).expect("vstup");
    let mut d = Dekoder::novy();
    let mut out = Vec::new();
    let mut obrazov = 0;
    for (i, n) in jednotky_annex_b(&tok).into_iter().enumerate() {
        if let Err(e) = d.spracuj(n) {
            eprintln!("NAL {i}: {e}");
            std::process::exit(1);
        }
        while let Some(o) = d.obraz() {
            o.zapis_yuv(&mut out);
            obrazov += 1;
        }
    }
    d.dokonci_tok().expect("koniec");
    while let Some(o) = d.obraz() {
        o.zapis_yuv(&mut out);
        obrazov += 1;
    }
    std::fs::write(&a[2], &out).expect("výstup");
    eprintln!("{obrazov} obrazov");
}

//! Zvuk AAC cez FFmpeg z obrazu (dočasne – rozhodnutie vlastníka 2. 12.): súbor `LYRA_AAC_SUBOR` (v CI tón
//! 1 kHz z FFmpeg, M4A) cez kontajner LÝRY a [`mpv::aac::PrevodAac`] – dĺžka dekódovaného zvuku a frekvencia tónu
//! (prechody nulou). Bez premennej alebo bez libavcodec v systéme sa preskočí.

use mpv::aac::{PrevodAac, dekoder_aac};
use orchidea_media::kontajner::{self, Kontajner};
use orchidea_media::limity::Limity;
use orchidea_media::stopa::Kodek;
use orchidea_media::zdroj::SuborovyZdroj;

#[test]
fn aac_cez_ffmpeg_ton_1_khz() {
    let Ok(cesta) = std::env::var("LYRA_AAC_SUBOR") else {
        println!("LYRA_AAC preskočené: bez LYRA_AAC_SUBOR");
        return;
    };
    let k = kontajner::otvor(SuborovyZdroj::otvor(&cesta).unwrap(), Limity::default()).unwrap();
    let i = k.stopy().iter().position(|s| matches!(s.kodek, Kodek::Aac | Kodek::AacLatm)).expect("stopa AAC");
    let d = match dekoder_aac(&k.stopy()[i]) {
        Ok(d) => d,
        Err(e) => {
            println!("LYRA_AAC preskočené: {e}");
            return;
        }
    };
    let mut a = PrevodAac::novy(k, i, d).unwrap();
    let z = a.stopy()[i].zvuk.unwrap();
    let (f, kanalov) = (z.frekvencia as usize, z.kanalov as usize);
    let mut vzorky = Vec::new();
    while let Some(p) = a.dalsi_paket().unwrap() {
        if p.stopa == i {
            for b in p.data.chunks_exact(4 * kanalov) {
                vzorky.push(f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            }
        }
    }
    let sekund = vzorky.len() as f64 / f as f64;
    // prechody nulou zdola nahor v strede (bez nábehu kodéra) = frekvencia tónu
    let stred = &vzorky[f / 2..vzorky.len() - f / 2];
    let prechodov = stred.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
    let hz = prechodov as f64 / (stred.len() as f64 / f as f64);
    let spicka = stred.iter().fold(0f32, |m, x| m.max(x.abs()));
    println!(
        "LYRA_AAC {} sekund={sekund:.3} ton_hz={hz:.1} spicka={spicka:.3} chybnych={}",
        a.popis(),
        a.chybnych()
    );
    assert!((2.95..3.1).contains(&sekund), "dĺžka {sekund}");
    assert!((hz - 1000.0).abs() < 5.0, "tón {hz} Hz");
    assert!(spicka > 0.05, "ticho");
    assert_eq!(a.chybnych(), 0);
}

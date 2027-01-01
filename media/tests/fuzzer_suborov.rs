//! Dlhý fuzzer čítačiek súborov z 30. a 31. 12. 2026 (R211): AVI, FLV, MPG a VOB, WAV, RF64, AIFF, Vorbis v Oggu
//! a v MKV, staré MKV prevedené z AVI. Základ sú malé súbory z cudzích programov (`media/nastroje/fuzzer_subory.sh`),
//! ktoré sa náhodne poškodia. Čítanie, zvuk aj posun smú skončiť chybou, nie pádom, zacyklením ani veľkou pamäťou.
//! Semienko je pevné – chyba sa dá zopakovať; dlhý beh cez ORCHIDEA_FUZZER a ORCHIDEA_FUZZER_SEMIENKO (ako `fuzzer.rs`).

use orchidea_jadro::nahoda::Nahoda;
use orchidea_media::zvuk::dekoder_zvuku;
use orchidea_media::{BlokZvuku, Kontajner, Limity, PametovyZdroj, Posun, RozlozenieKanalov};

/// Meno a obsah nepoškodeného súboru.
const SUBORY: [(&str, &[u8]); 15] = [
    ("xvid.avi", include_bytes!("data/fuzzer/xvid.avi")),
    ("h264.avi", include_bytes!("data/fuzzer/h264.avi")),
    ("mjpeg.avi", include_bytes!("data/fuzzer/mjpeg.avi")),
    ("h264.flv", include_bytes!("data/fuzzer/h264.flv")),
    ("hevc.flv", include_bytes!("data/fuzzer/hevc.flv")),
    ("dvd.vob", include_bytes!("data/fuzzer/dvd.vob")),
    ("mpeg1.mpg", include_bytes!("data/fuzzer/mpeg1.mpg")),
    ("pcm.wav", include_bytes!("data/fuzzer/pcm.wav")),
    ("pcm24.rf64.wav", include_bytes!("data/fuzzer/pcm24.rf64.wav")),
    ("alaw.wav", include_bytes!("data/fuzzer/alaw.wav")),
    ("pcm24.aiff", include_bytes!("data/fuzzer/pcm24.aiff")),
    ("ulaw.aifc", include_bytes!("data/fuzzer/ulaw.aifc")),
    ("vorbis.ogg", include_bytes!("data/fuzzer/vorbis.ogg")),
    ("vorbis.mkv", include_bytes!("data/fuzzer/vorbis.mkv")),
    ("xvid-z-avi.mkv", include_bytes!("data/fuzzer/xvid-z-avi.mkv")),
];

/// Prísne limity ako vo `fuzzer.rs`: ani „platná“ obrovská veľkosť v hlavičke nesmie zabrať veľa pamäte.
const LIMITY: Limity = Limity { prvok: 1 << 20, paket: 1 << 20, index: 1 << 20, stop: 16, hlbka: 8 };

/// Viac paketov než bajtov súboru znamená zacyklenie.
const NAJVIAC_PAKETOV: usize = 40_000;

fn premenna(meno: &str) -> Option<u64> {
    std::env::var(meno).ok().and_then(|v| v.parse().ok())
}

/// Náhodné miesto: polovica zásahov ide do prvého a posledného kilobajtu, kde bývajú hlavičky a index.
fn miesto(dlzka: usize, n: &mut Nahoda) -> usize {
    let kus = dlzka.min(1024) as u64;
    match n.mensie_ako(4) {
        0 => n.mensie_ako(kus) as usize,
        1 => dlzka - 1 - n.mensie_ako(kus) as usize,
        _ => n.mensie_ako(dlzka as u64) as usize,
    }
}

fn poskod(dobry: &[u8], n: &mut Nahoda) -> Vec<u8> {
    let mut d = dobry.to_vec();
    for _ in 0..1 + n.mensie_ako(5) {
        if d.len() < 16 {
            break;
        }
        let kde = miesto(d.len(), n);
        match n.mensie_ako(12) {
            0..=3 => d[kde] = n.dalsie() as u8,
            4 | 5 => d[kde] ^= 1 << n.mensie_ako(8),
            // dĺžky a polohy na hranici rozsahu
            6 | 7 => {
                let cislo =
                    [0, 1, 0x7FFF_FFFF, 0x8000_0000, u32::MAX, d.len() as u32][n.mensie_ako(6) as usize];
                let bajty = if n.mensie_ako(2) == 0 { cislo.to_le_bytes() } else { cislo.to_be_bytes() };
                let kde = kde.min(d.len() - 4);
                d[kde..kde + 4].copy_from_slice(&bajty);
            }
            8 => d.insert(kde, n.dalsie() as u8),
            9 => drop(d.drain(kde..(kde + n.mensie_ako(300) as usize).min(d.len()))),
            // kus súboru na inom mieste: značky a hlavičky tam, kde ich čítačka nečaká
            10 => {
                let od = miesto(d.len(), n);
                let kus = d[od..(od + 1 + n.mensie_ako(300) as usize).min(d.len())].to_vec();
                d.splice(kde..kde, kus);
            }
            _ => d.truncate(kde),
        }
    }
    d
}

/// Prečíta pakety a dekóduje zvuk, vráti počet paketov.
fn precitaj(k: &mut dyn Kontajner, najviac: usize, meno: &str) -> usize {
    let mut zvuk: Vec<_> = k.stopy().iter().map(|s| dekoder_zvuku(s).ok()).collect();
    let mut blok = BlokZvuku::f32(48_000, RozlozenieKanalov::STEREO);
    for i in 0..najviac {
        let Ok(Some(p)) = k.dalsi_paket() else { return i };
        assert!(p.stopa < zvuk.len() && p.data.len() as u64 <= LIMITY.paket, "{meno}");
        if let Some(d) = &mut zvuk[p.stopa]
            && d.dekoduj(&p, &mut blok).is_ok()
        {
            blok.over().unwrap();
        }
    }
    najviac
}

#[test]
fn poskodene_subory() {
    let semienko = premenna("ORCHIDEA_FUZZER_SEMIENKO").unwrap_or(0).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut n = Nahoda::zo_semienka(31 ^ semienko);
    let pokusov = premenna("ORCHIDEA_FUZZER").unwrap_or(if cfg!(debug_assertions) { 2_000 } else { 10_000 });
    let mut otvorenych = [0u64; SUBORY.len()];
    for i in 0..pokusov as usize / 4 {
        let ktory = i % SUBORY.len();
        let (meno, dobry) = SUBORY[ktory];
        let d = poskod(dobry, &mut n);
        let Ok(mut k) = orchidea_media::kontajner::otvor(PametovyZdroj::novy(d), LIMITY) else { continue };
        otvorenych[ktory] += 1;
        let _ = (k.trvanie_ns(), k.zaciatok_ns(), k.znacky().map(|z| z.replaygain()));
        assert!(precitaj(&mut *k, NAJVIAC_PAKETOV, meno) < NAJVIAC_PAKETOV, "{meno}: zacyklené čítanie");
        for _ in 0..2 {
            let ciel = match n.mensie_ako(8) {
                0 => i64::MAX,
                1 => i64::MIN,
                _ => n.mensie_ako(1_500_000_000) as i64 - 100_000_000,
            };
            let sposob = if n.mensie_ako(2) == 0 { Posun::KlucovyPred } else { Posun::Presny };
            if k.posun(ciel, sposob).is_ok() {
                precitaj(&mut *k, 20, meno);
            }
        }
    }
    println!("otvorených: {otvorenych:?} z {}", pokusov / 4 / SUBORY.len() as u64);
    for ((meno, _), pocet) in SUBORY.iter().zip(otvorenych) {
        assert!(
            pocet > pokusov / 4 / SUBORY.len() as u64 / 5,
            "{meno}: poškodený sa otvorí málokedy ({pocet})"
        );
    }
}

/// Základ musí byť v poriadku, inak by fuzzer skúšal len odmietnutie.
#[test]
fn neposkodene_subory() {
    for (meno, d) in SUBORY {
        let mut k = orchidea_media::kontajner::otvor(PametovyZdroj::novy(d.to_vec()), LIMITY).expect(meno);
        assert!(k.stopy().iter().filter(|s| s.zvuk.is_some()).all(|s| dekoder_zvuku(s).is_ok()), "{meno}");
        let paketov = precitaj(&mut *k, NAJVIAC_PAKETOV, meno);
        println!("{meno}: {paketov}");
        assert!((3..200).contains(&paketov), "{meno}: {paketov}");
    }
}

//! Film VP8: malé súbory, ktorých dekódovanie súhlasí bajt po bajte s libvpx (`nastroje/vp8_rozhodca.py`), a to isté
//! dekódovanie s poškodenými údajmi.

use orchidea_formaty::kontrola::crc32;
use orchidea_formaty::obraz::Limity;
use orchidea_formaty::webp::vp8::{Snimka, film::Dekoder};

macro_rules! film {
    ($m:literal, $snimok:expr, $crc:expr) => {
        ($m, include_bytes!(concat!("data/vp8/", $m, ".ivf")).as_slice(), $snimok, $crc)
    };
}

/// Súbor, údaje, počet ukázaných snímok a CRC-32 všetkých rovín z libvpx. `film` je od kodéra libvpx, `nahodny` má
/// náhodné hlavičky a údaje so skrytými snímkami; číslo je verzia VP8.
const FILMY: [(&str, &[u8], usize, u32); 5] = [
    film!("film_0", 20, 0x23B4_4C66),
    film!("film_3", 20, 0xD79B_6E56),
    film!("nahodny_0", 7, 0xE35C_F007),
    film!("nahodny_1", 6, 0xE0BD_CC92),
    film!("nahodny_2", 7, 0x0F28_58F2),
];

fn pakety(ivf: &[u8]) -> Vec<&[u8]> {
    let mut von = Vec::new();
    let mut zvysok = &ivf[32..];
    while let Some((h, po)) = zvysok.split_first_chunk::<12>() {
        let (p, dalej) = po.split_at(u32::from_le_bytes([h[0], h[1], h[2], h[3]]) as usize);
        von.push(p);
        zvysok = dalej;
    }
    von
}

fn pridaj(von: &mut Vec<u8>, s: &Snimka) {
    let (fs, fv) = (s.sirka.div_ceil(2), s.vyska.div_ceil(2));
    for (r, krok, sirka, vyska) in
        [(&s.y, s.y_krok, s.sirka, s.vyska), (&s.u, s.uv_krok, fs, fv), (&s.v, s.uv_krok, fs, fv)]
    {
        von.extend(r.chunks_exact(krok).take(vyska).flat_map(|r| &r[..sirka]));
    }
}

#[test]
fn film_ako_libvpx() {
    for (meno, ivf, snimok, crc) in FILMY {
        let mut d = Dekoder::novy(Limity::default());
        let (mut yuv, mut ukazanych) = (Vec::new(), 0);
        for p in pakety(ivf) {
            let (s, ukazat) = d.dekoduj(p).unwrap();
            if ukazat {
                ukazanych += 1;
                pridaj(&mut yuv, &s);
            }
        }
        assert_eq!((ukazanych, crc32(&yuv)), (snimok, crc), "{meno}");
    }
}

/// Bez kľúčovej snímky sa nezačne; chybný paket uprostred nič nepokazí, ak sa potom pošle správny.
#[test]
fn zaciatok_a_chybny_paket() {
    let p = pakety(FILMY[0].1);
    let mut d = Dekoder::novy(Limity::default());
    assert!(d.dekoduj(p[1]).is_err());
    assert!(d.dekoduj(&[]).is_err());
    let mut ciste = Dekoder::novy(Limity::default());
    for (i, p) in p.iter().enumerate() {
        // oddiel dlhší než paket: chyba sa zistí až po prečítaní hlavičky
        let mut zly = p.to_vec();
        zly[2] = 0xFF;
        assert!(d.dekoduj(&zly).is_err() && d.dekoduj(&p[..2]).is_err());
        let (a, b) = (d.dekoduj(p).unwrap().0, ciste.dekoduj(p).unwrap().0);
        assert!(a.y == b.y && a.u == b.u && a.v == b.v, "snímka {i}");
    }
    d.reset();
    assert!(d.dekoduj(p[1]).is_err());
    assert!(d.dekoduj(p[0]).is_ok());
}

/// Poškodené filmy: nič nespadne a rozmery snímky vždy sedia s rovinami.
#[test]
fn poskodene_filmy() {
    // dlhý beh v CI: ORCHIDEA_FUZZER a ORCHIDEA_FUZZER_SEMIENKO
    let cislo = |meno: &str| std::env::var(meno).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let mut s = 9 ^ (cislo("ORCHIDEA_FUZZER_SEMIENKO") as u32).wrapping_mul(0x9E37_79B9);
    let mut nahodne = |n: usize| {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (s >> 8) as usize % n.max(1)
    };
    let limity = Limity { pixelov: 1 << 16, ..Limity::default() };
    let mut dobrych = 0;
    for kolo in 0..(cislo("ORCHIDEA_FUZZER") / 10).max(300) {
        let mut d = Dekoder::novy(limity);
        for p in pakety(FILMY[kolo % FILMY.len()].1) {
            let mut p = p.to_vec();
            for _ in 0..nahodne(4) {
                // častejšie hlavička, v nej sa rozhoduje o všetkom ostatnom
                let rozsah = if nahodne(2) == 0 { 40.min(p.len()) } else { p.len() };
                let i = nahodne(rozsah);
                p[i] = nahodne(256) as u8;
            }
            if nahodne(20) == 0 {
                p.truncate(nahodne(p.len()));
            }
            if let Ok((s, _)) = d.dekoduj(&p) {
                let (mbw, mbh) = (s.sirka.div_ceil(16), s.vyska.div_ceil(16));
                assert_eq!(
                    (s.y.len(), s.u.len(), s.v.len()),
                    (mbw * mbh * 256, mbw * mbh * 64, mbw * mbh * 64)
                );
                dobrych += 1;
            }
        }
    }
    assert!(dobrych > 300, "{dobrych}");
}

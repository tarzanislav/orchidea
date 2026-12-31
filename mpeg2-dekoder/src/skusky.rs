//! Malé náhodné toky z `nastroje/mpeg2_rozhodca.py`: ich snímky sa zhodujú s FFmpeg (rozdiel najviac 1 z 255).
#![allow(clippy::unwrap_used)]

use super::*;

/// Dve predlohy, polia, obrazy B; dual prime a polia; MPEG-1.
const TOKY: [&[u8]; 3] = [
    include_bytes!("../skusky/nahodny_0.m2v"),
    include_bytes!("../skusky/nahodny_12.m2v"),
    include_bytes!("../skusky/nahodny_3.m1v"),
];

/// Paket na každú hlavičku obrazu, teda aj na každé pole.
fn pakety(d: &[u8]) -> Vec<&[u8]> {
    let mut z: Vec<usize> = (4..d.len()).filter(|i| d[*i..].starts_with(&[0, 0, 1, 0])).collect();
    z[0] = 0;
    z.push(d.len());
    z.windows(2).map(|w| &d[w[0]..w[1]]).collect()
}

fn odtlacok(o: &Obraz) -> u32 {
    let mut v = Vec::new();
    o.zapis_yuv(&mut v);
    v.iter().fold(0x811c_9dc5, |a, b| (a ^ u32::from(*b)).wrapping_mul(0x0100_0193))
}

fn vsetky(dekoder: &mut Dekoder, d: &[u8]) -> Vec<Obraz> {
    let v = pakety(d);
    let mut von: Vec<Obraz> =
        v.iter().enumerate().flat_map(|(i, p)| dekoder.paket(p, i as u64).unwrap()).collect();
    von.extend(dekoder.koniec());
    von
}

#[test]
fn snimky_ako_u_rozhodcu() {
    for (tok, ma) in TOKY.iter().zip([
        &[0x8e7b_91db, 0xe4d8_7b0f, 0x0511_18ff, 0x21fe_b2d9, 0x7185_1323, 0x1b71_46f9][..],
        &[0xe684_5679, 0xadd8_300d, 0x5255_9108, 0x6fb3_5c9b],
        &[0x949d_0ef9, 0x0743_e28a, 0xef92_6ea7, 0x1d12_c9d6, 0xaece_0853, 0xad34_0945],
    ]) {
        let mut d = Dekoder::novy();
        let o = vsetky(&mut d, tok);
        assert_eq!((o.iter().map(odtlacok).collect::<Vec<_>>(), d.chyb()), (ma.to_vec(), 0));
        // každý paket má svoj obraz alebo sa ohlási ako skrytý
        let mut id: Vec<u64> = o.iter().map(|o| o.id).chain(d.skryte()).collect();
        id.sort_unstable();
        assert_eq!(id, (0..pakety(tok).len() as u64).collect::<Vec<_>>());
        // po posune to isté, s použitou pamäťou
        drop(o);
        d.reset();
        assert_eq!(vsetky(&mut d, tok).iter().map(odtlacok).collect::<Vec<_>>(), ma);
    }
}

/// Obrazy B sa pri rýchlom prechode vynechajú, predlohy nie.
#[test]
fn prechod_bez_b() {
    let mut d = Dekoder::novy();
    let cele: Vec<u32> = vsetky(&mut d, TOKY[0]).iter().map(odtlacok).collect();
    let mut d = Dekoder::novy();
    d.preskakuj_b(true);
    let bez: Vec<u32> = vsetky(&mut d, TOKY[0]).iter().map(odtlacok).collect();
    assert_eq!((cele.len(), bez.len()), (6, 3));
    assert!(bez.iter().all(|o| cele.contains(o)));
}

/// Po posune doprostred: obrazy bez predlohy sa neukážu, začne sa od prvého I.
#[test]
fn zaciatok_uprostred() {
    let v = pakety(TOKY[0]);
    let hlavicka = v[0];
    let mut d = Dekoder::novy();
    d.paket(hlavicka, 0).unwrap();
    d.reset();
    let i = v.iter().position(|p| p[5] >> 3 & 7 != 1 && p.starts_with(&[0, 0, 1, 0])).unwrap();
    assert!(d.paket(v[i], 7).unwrap().is_empty() && d.koniec().is_empty());
    assert_eq!(d.skryte(), [7]);
}

/// Počet pokusov a začiatok náhody; v dlhom behu CI podľa ORCHIDEA_FUZZER a ORCHIDEA_FUZZER_SEMIENKO.
fn pokusy(bezne: usize, delitel: usize) -> (usize, u32) {
    let cislo = |meno: &str| std::env::var(meno).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let zaciatok = (cislo("ORCHIDEA_FUZZER_SEMIENKO") as u32).wrapping_mul(0x9E37_79B9) ^ 1;
    ((cislo("ORCHIDEA_FUZZER") / delitel).max(bezne), zaciatok)
}

/// Poškodený tok nesmie program zhodiť a chýbajúce časti sa doplnia.
#[test]
fn poskodeny_tok() {
    let (pokusov, mut s) = pokusy(900, 40);
    let mut nahodne = |n: usize| {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (s >> 7) as usize % n
    };
    let mut chyb = 0;
    for i in 0..pokusov {
        let mut tok = TOKY[i % 3].to_vec();
        for _ in 0..=nahodne(6) {
            let kde = nahodne(tok.len());
            match nahodne(3) {
                0 => tok[kde] = nahodne(256) as u8,
                1 => tok[kde] ^= 1 << nahodne(8),
                _ => drop(tok.drain(kde..(kde + nahodne(200)).min(tok.len()))),
            }
        }
        let mut d = Dekoder::novy();
        // pokazená hlavička smie povedať, že taký obraz nevieme, alebo mať nezmyselne veľký rozmer
        if tok.len() < 12
            || tok[4..7] != TOKY[i % 3][4..7]
            || tok.windows(4).filter(|w| *w == [0, 0, 1, 0xb3]).count() > 1
        {
            continue;
        }
        if let Ok(o) = d.paket(&tok, 0) {
            assert!(o.len() <= 8);
        }
        d.koniec();
        chyb += d.chyb();
    }
    assert!(chyb > 300, "{chyb}");
}

/// Poškodená hlavička toku: iný rozmer, iné nástroje alebo odmietnutie, nikdy pád.
#[test]
fn poskodena_hlavicka() {
    let (pokusov, mut s) = pokusy(150, 200);
    let mut nahodne = |n: usize| {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (s >> 7) as usize % n
    };
    for i in 0..pokusov {
        let v = pakety(TOKY[i % 3]);
        let mut tok = v[..3].concat();
        let hlavicka = tok.windows(4).position(|w| w == [0, 0, 1, 0]).unwrap();
        for _ in 0..=nahodne(3) {
            tok[4 + nahodne(hlavicka + 8)] ^= 1 << nahodne(8);
        }
        let mut d = Dekoder::novy();
        for p in [&tok[..], v[3]] {
            let _ = d.paket(p, 0);
        }
        d.koniec();
    }
}

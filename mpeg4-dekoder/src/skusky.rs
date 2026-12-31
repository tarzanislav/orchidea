// SPDX-License-Identifier: Apache-2.0
//! Malé náhodné toky z `nastroje/mpeg4_rozhodca.py`: ich snímky sa zhodujú s FFmpeg (rozdiel najviac 3 z 255).
#![allow(clippy::unwrap_used)]

use super::*;

/// Prekladaný s obrazmi B; deliace značky a pohyb celého obrazu; štvrťbody, tri body pohybu a obrazy B.
const TOKY: [&[u8]; 3] = [
    include_bytes!("../skusky/nahodny_20.m4v"),
    include_bytes!("../skusky/nahodny_48.m4v"),
    include_bytes!("../skusky/nahodny_84.m4v"),
];

/// Hlavička toku a za ňou paket na každý obraz.
fn pakety(d: &[u8]) -> Vec<&[u8]> {
    let mut z: Vec<usize> = (0..d.len()).filter(|i| d[*i..].starts_with(&[0, 0, 1, 0xB6])).collect();
    z.insert(0, 0);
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
        &[
            0x678a_3d28,
            0xa6df_d32a,
            0x01b0_616e,
            0xf60c_76ff,
            0x535a_7761,
            0x28d7_4d82,
            0x42e0_8d89,
            0xe012_832a,
            0x033f_14f5,
        ][..],
        &[0xc458_81bd, 0x4f0a_a65b, 0xccb7_9557, 0x8131_ebd6],
        &[
            0x4544_d28c,
            0xf307_546a,
            0x6b57_7d10,
            0x2997_0d33,
            0x9366_944f,
            0xe3e6_08b5,
            0x93ff_3475,
            0x750b_6449,
            0x6394_b39e,
        ],
    ]) {
        let mut d = Dekoder::novy();
        let o = vsetky(&mut d, tok);
        assert_eq!((o.iter().map(odtlacok).collect::<Vec<_>>(), d.chyb()), (ma.to_vec(), 0));
        // každý obraz sa vráti raz a s číslom svojho paketu
        let mut id: Vec<u64> = o.iter().map(|o| o.id).chain(d.skryte()).collect();
        id.sort_unstable();
        assert_eq!(id, (1..pakety(tok).len() as u64).collect::<Vec<_>>());
        // po posune to isté, s použitou pamäťou
        drop(o);
        d.reset();
        assert_eq!(vsetky(&mut d, tok).iter().map(odtlacok).collect::<Vec<_>>(), ma);
    }
}

/// Obrazy B sa pri rýchlom prechode vynechajú, predlohy nie. Dva obrazy v jednom pakete (starý DivX) vyjdú rovnako.
#[test]
fn prechod_bez_b_a_spolu_v_pakete() {
    let mut d = Dekoder::novy();
    let cele: Vec<u32> = vsetky(&mut d, TOKY[0]).iter().map(odtlacok).collect();
    let mut d = Dekoder::novy();
    d.preskakuj_b(true);
    let bez: Vec<u32> = vsetky(&mut d, TOKY[0]).iter().map(odtlacok).collect();
    assert_eq!((cele.len(), bez.len()), (9, 4));
    assert!(bez.iter().all(|o| cele.contains(o)));
    let mut d = Dekoder::novy();
    let mut o: Vec<Obraz> =
        pakety(TOKY[0]).chunks(3).flat_map(|p| d.paket(&p.concat(), 0).unwrap()).collect();
    o.extend(d.koniec());
    assert_eq!(o.iter().map(odtlacok).collect::<Vec<_>>(), cele);
}

/// Po posune doprostred: obrazy bez predlohy sa neukážu.
#[test]
fn zaciatok_uprostred_a_prazdny_obraz() {
    let v = pakety(TOKY[2]);
    let mut d = Dekoder::novy();
    d.paket(v[0], 0).unwrap();
    assert!(d.paket(v[2], 7).unwrap().is_empty() && d.koniec().is_empty());
    assert_eq!(d.skryte(), [7]);
    // obraz P bez údajov (vop_coded = 0): čas 2 z 30 dielov sekundy
    let v = pakety(TOKY[0]);
    let mut d = Dekoder::novy();
    d.paket(&[v[0], v[1]].concat(), 1).unwrap();
    assert!(d.paket(&[0, 0, 1, 0xB6, 0b0101_0001, 0b0100_1111], 2).unwrap().is_empty());
    assert_eq!((d.skryte(), d.koniec().len(), d.chyb()), (vec![2], 1, 0));
}

/// Čo dekodér nerobí, povie zrozumiteľne.
#[test]
fn nepodporovany_tok() {
    let mut d = Dekoder::novy();
    // tvar objektu 1 (binárny) namiesto obdĺžnika
    let chyba = d.paket(&[0, 0, 1, 0x20, 0, 0x80, 0x8A, 0, 0], 0).unwrap_err();
    assert!(chyba.contains("tvarované objekty"), "{chyba}");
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
    let (pokusov, mut s) = pokusy(1_200, 40);
    let mut nahodne = |n: usize| {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (s >> 7) as usize % n
    };
    let (mut chyb, mut obrazov) = (0, 0);
    for i in 0..pokusov {
        let mut tok = TOKY[i % 3].to_vec();
        for _ in 0..=nahodne(6) {
            // hlavičku toku nechaj: pokazená smie mať nezmyselne veľký rozmer
            let kde = 200 + nahodne(tok.len() - 200);
            match nahodne(3) {
                0 => tok[kde] = nahodne(256) as u8,
                1 => tok[kde] ^= 1 << nahodne(8),
                _ => drop(tok.drain(kde..(kde + nahodne(200)).min(tok.len()))),
            }
        }
        let mut d = Dekoder::novy();
        obrazov += d.paket(&tok, 0).map_or(0, |o| o.len()) + d.koniec().len();
        chyb += d.chyb();
    }
    assert!(chyb > 1_000 && obrazov > 7_000, "{chyb} {obrazov}");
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
        let hlavicka = tok.windows(4).position(|w| w == [0, 0, 1, 0xB6]).unwrap();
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

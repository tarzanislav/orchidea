//! **Motion JPEG** – film, v ktorom je každá snímka samostatný obrázok JPEG: staré digitálne fotoaparáty, webkamery
//! a karty na záznam z televízora (súbory AVI a MOV). Snímka ostane v troch rovinách ako pri inom videu, farba sa
//! zriedi na 4:2:0. Prekladaný záznam má v pakete dva obrázky, každý s jedným poľom.

use super::dekoder::{Roviny, citaj_roviny};
use crate::obraz::Limity;
use orchidea_jadro::{Chyba, Vysledok};

/// Snímka v plnom rozsahu 0 až 255 podľa BT.601 (ako JFIF): jas a dve farby, 4:2:0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnimkaFilmu {
    pub sirka: usize,
    pub vyska: usize,
    /// riadky bez medzier: jas `sirka`, farby polovica zaokrúhlená nahor
    pub roviny: [Vec<u8>; 3],
    /// prekladaný obraz: `Some(true)` = horné pole je skôr
    pub polia: Option<bool>,
}

/// Koniec prvého obrázka a začiatok druhého v tom istom pakete, ak tam je.
fn druhy_obrazok(d: &[u8]) -> Option<usize> {
    // segmenty pred údajmi sa preskočia celé, môže v nich byť náhľad so svojimi značkami
    let mut i = 2;
    loop {
        while d.get(i..i + 2)? == [0xFF, 0xFF] {
            i += 1;
        }
        if d[i] != 0xFF {
            return None;
        }
        let dlzka = usize::from(u16::from_be_bytes([*d.get(i + 2)?, *d.get(i + 3)?]));
        if d[i + 1] == 0xDA {
            i += 2 + dlzka;
            break;
        }
        i += 2 + dlzka;
    }
    // za koncom prvého obrázka smie byť výplň
    let koniec = i + d.get(i..)?.windows(2).position(|w| w == [0xFF, 0xD9])? + 2;
    let vypln = d[koniec..].windows(3).take(4_096).position(|w| w == [0xFF, 0xD8, 0xFF])?;
    d[koniec..koniec + vypln].iter().all(|b| *b == 0 || *b == 0xFF).then_some(koniec + vypln)
}

/// Farba 4:2:0 z roviny zložky; `vyska` a `sirka` sú rozmery výslednej roviny.
fn farba(r: &Roviny, i: usize, (sirka, vyska): (usize, usize)) -> Vysledok<Vec<u8>> {
    let Some(z) = r.zlozky.get(i) else { return Ok(vec![128; sirka * vyska]) };
    // koľko vzoriek zložky pripadne na jednu výslednú, alebo naopak
    let (nx, ny) = match z.delenie {
        (x @ (1 | 2), y @ (1 | 2)) => (2 / x, 2 / y),
        (4, y @ (1 | 2)) => (0, 2 / y),
        _ => return Err(Chyba::MimoRozsahu("JPEG: neobvyklé podvzorkovanie filmu".into())),
    };
    let mut von = Vec::with_capacity(sirka * vyska);
    let riadkov = z.vzorky.len() / z.sirka.max(1);
    for y in 0..vyska {
        let riadok = |k: usize| &z.vzorky[(y * ny + k).min(riadkov - 1) * z.sirka..][..z.sirka];
        let (a, b) = (riadok(0), riadok(ny - 1));
        von.extend((0..sirka).map(|x| {
            // 4:1:1 má farbu redšiu, než treba: vzorka sa zopakuje
            let (p, q) = if nx == 0 { (x / 2, x / 2) } else { (x * nx, x * nx + nx - 1) };
            let q = q.min(z.sirka - 1);
            ((a[p] + a[q] + b[p] + b[q] + 2) >> 2) as u8
        }));
    }
    Ok(von)
}

/// Kto je prvý, hovorí značka AVI1 v prvom obrázku: 1 = horné pole, 2 = dolné.
fn horne_prve(r: &Roviny) -> bool {
    !r.segmenty.iter().any(|(z, s)| *z == 0xE0 && s.starts_with(b"AVI1") && s.get(4) == Some(&2))
}

fn jeden(d: &[u8], limity: &Limity) -> Vysledok<(SnimkaFilmu, bool)> {
    let r = citaj_roviny(d, limity)?;
    if !matches!(r.zlozky.len(), 1 | 3) || r.zlozky[0].delenie != (1, 1) {
        return Err(Chyba::MimoRozsahu("JPEG: film s neobvyklými farbami".into()));
    }
    let (sirka, vyska) = (r.sirka, r.vyska);
    let z = &r.zlozky[0];
    let jas = z.vzorky.chunks_exact(z.sirka).take(vyska).flat_map(|v| v[..sirka].iter().map(|x| *x as u8));
    let rozmer = (sirka.div_ceil(2), vyska.div_ceil(2));
    let roviny = [jas.collect(), farba(&r, 1, rozmer)?, farba(&r, 2, rozmer)?];
    Ok((SnimkaFilmu { sirka, vyska, roviny, polia: None }, horne_prve(&r)))
}

/// Jeden paket filmu: snímka, alebo dve polia, ktoré sa preložia do jednej snímky.
pub fn citaj(paket: &[u8], limity: &Limity) -> Vysledok<SnimkaFilmu> {
    let druhy = druhy_obrazok(paket);
    let (prva, horne) = jeden(&paket[..druhy.unwrap_or(paket.len())], limity)?;
    let Some(druha) = druhy.and_then(|i| jeden(&paket[i..], limity).ok()).map(|d| d.0) else {
        return Ok(prva);
    };
    if (druha.sirka, druha.vyska) != (prva.sirka, prva.vyska) {
        return Ok(prva);
    }
    let (a, b) = if horne { (&prva, &druha) } else { (&druha, &prva) };
    let prelozene = |i: usize, sirka: usize| -> Vec<u8> {
        let dvojice = a.roviny[i].chunks_exact(sirka).zip(b.roviny[i].chunks_exact(sirka));
        dvojice.flat_map(|(h, d)| h.iter().chain(d).copied()).collect()
    };
    let farby = prva.sirka.div_ceil(2);
    // nepárna výška poľa by dala farbe o riadok viac, než treba; prehrávač číta len potrebné
    let roviny = [prelozene(0, prva.sirka), prelozene(1, farby), prelozene(2, farby)];
    Ok(SnimkaFilmu { sirka: prva.sirka, vyska: 2 * prva.vyska, roviny, polia: Some(horne) })
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::jpeg::{NastavenieJpeg, Podvzorkovanie, zapis};
    use crate::obraz::{Model, Obraz, Vzorky};

    /// Obrázok RGB s vodorovným prechodom a danou farbou riadkov.
    fn obrazok(
        sirka: usize,
        vyska: usize,
        bod: impl Fn(usize, usize) -> [u8; 3],
        p: Podvzorkovanie,
    ) -> Vec<u8> {
        let v =
            (0..vyska).flat_map(|y| (0..sirka).map(move |x| (x, y))).flat_map(|(x, y)| bod(x, y)).collect();
        let o = Obraz::novy(sirka, vyska, Model::Rgb, false, Vzorky::U8(v)).unwrap();
        zapis(&o, &NastavenieJpeg { kvalita: 95, podvzorkovanie: p, progresivny: false }).unwrap()
    }

    #[test]
    fn farba_z_kazdeho_podvzorkovania() {
        // ľavá polovica modrá, pravá červená (BT.601, plný rozsah)
        let bod = |x: usize, _: usize| if x < 32 { [0, 0, 255] } else { [255, 0, 0] };
        for p in [Podvzorkovanie::S444, Podvzorkovanie::S422, Podvzorkovanie::S420] {
            let s = citaj(&obrazok(64, 33, bod, p), &Limity::default()).unwrap();
            assert_eq!((s.sirka, s.vyska, s.polia), (64, 33, None));
            assert_eq!(s.roviny.each_ref().map(Vec::len), [64 * 33, 32 * 17, 32 * 17]);
            for (rovina, sirka, ma) in [(0, 64, (29, 76)), (1, 32, (255, 85)), (2, 32, (107, 255))] {
                let r = &s.roviny[rovina][sirka * 16..][..sirka];
                let blizko = |v: u8, m: i32| (i32::from(v) - m).abs() <= 3;
                assert!(blizko(r[4], ma.0) && blizko(r[sirka - 4], ma.1), "{p:?} rovina {rovina}: {r:?}");
            }
        }
    }

    #[test]
    fn dve_polia_v_pakete() {
        let pole = |jas: u8| obrazok(48, 16, move |_, _| [jas; 3], Podvzorkovanie::S420);
        let (horne, dolne) = (pole(200), pole(40));
        // bez značky: horné prvé; medzi obrázkami výplň
        let s = citaj(&[&horne[..], &[0, 0, 0], &dolne].concat(), &Limity::default()).unwrap();
        assert_eq!((s.sirka, s.vyska, s.polia), (48, 32, Some(true)));
        assert_eq!([s.roviny[0][0], s.roviny[0][48], s.roviny[0][96]], [200, 40, 200]);
        // AVI1 s dolným poľom na začiatku
        let znacka = [&[0xFF, 0xD8, 0xFF, 0xE0, 0, 8][..], b"AVI1", &[2, 0]].concat();
        let s = citaj(&[&znacka, &dolne[2..], &horne].concat(), &Limity::default()).unwrap();
        assert_eq!((s.polia, s.roviny[0][0], s.roviny[0][48]), (Some(false), 200, 40));
        // druhý obrázok iného rozmeru (náhľad) sa neprekladá
        let iny = obrazok(16, 16, |_, _| [9; 3], Podvzorkovanie::S420);
        let s = citaj(&[&horne[..], &iny].concat(), &Limity::default()).unwrap();
        assert_eq!((s.vyska, s.polia), (16, None));
    }

    #[test]
    fn poskodene_pakety() {
        let dobry = [
            obrazok(48, 16, |x, y| [x as u8, y as u8, 7], Podvzorkovanie::S422),
            obrazok(48, 16, |x, y| [y as u8, x as u8, 9], Podvzorkovanie::S422),
        ]
        .concat();
        // dlhý beh v CI: ORCHIDEA_FUZZER a ORCHIDEA_FUZZER_SEMIENKO
        let cislo = |meno: &str| std::env::var(meno).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
        let mut s = 5 ^ (cislo("ORCHIDEA_FUZZER_SEMIENKO") as u32).wrapping_mul(0x9E37_79B9);
        for _ in 0..(cislo("ORCHIDEA_FUZZER") / 10).max(3_000) {
            let mut d = dobry.clone();
            for _ in 0..3 {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let kde = (s >> 7) as usize % d.len();
                d[kde] = (s >> 24) as u8;
            }
            d.truncate((s >> 5) as usize % (2 * dobry.len()));
            let _ = citaj(&d, &Limity { pixelov: 1 << 20, bajtov: 1 << 26, metadat: 1 << 16 });
        }
    }
}

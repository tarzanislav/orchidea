//! **Frekvenčné tabuľky SBR, záplaty a obmedzovač** – výťah kap. 3 a 4 (ES 201 980 kap. 5.6.2.3, 5.6.2.6,
//! 5.6.2.6.1, obr. 15–18). Všetky hranice sú v kanáloch syntézy QMF (64 kanálov, šírka `Fs/128`, `Fs` = výstupná
//! frekvencia SBR). Čisté funkcie – volajú sa pri resete hlavičky SBR.
//!
//! [!] Opravy chýb zdroja (výťah kap. 14): obr. 15 rozpúšťa rozdiel `k2Diff` po jednom krokom `incr` (nie vždy −1).
//! Posun štartu je parametrom [`k0`]: DRM má jednu tabuľku (`POSUN_STARTU`), MPEG podľa výstupnej frekvencie
//! (`posun_startu_mpeg`, N5203 kap. 5.3.2.1).

use crate::tabulky::sbr::{
    CITATEL_CIELA_ZAPLAT, HRANICA_DVOCH_OBLASTI, MAX_SUMOVYCH_PASIEM, PASIEM_NA_OKTAVU,
    PASIEM_OBMEDZOVACA_NA_OKTAVU, PRAH_ZLUCENIA_OBMEDZOVACA, ROZTIAHNUTIE,
};
use orchidea_jadro::matematika as mat;

/// Chyba hlavičky SBR (tabuľky sa z nej nedajú zostaviť).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChybaTabuliek(pub &'static str);

impl std::fmt::Display for ChybaTabuliek {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SBR: {}", self.0)
    }
}

type Vysledok<T> = Result<T, ChybaTabuliek>;

/// `NINT` – zaokrúhlenie na najbližšie celé číslo (polovica nahor).
fn nint(x: f64) -> i32 {
    (x + 0.5).floor() as i32
}

/// Spodná hranica štartu `startMin` v kanáloch (3, 4, 5 kHz podľa frekvencie).
pub fn start_min(fs: u32) -> i32 {
    let hz = if fs < 32_000 {
        3000.0
    } else if fs < 64_000 {
        4000.0
    } else {
        5000.0
    };
    nint(hz * 128.0 / f64::from(fs))
}

/// Spodná hranica konca `stopMin` v kanáloch (6, 8, 10 kHz podľa frekvencie).
pub fn stop_min(fs: u32) -> i32 {
    let hz = if fs < 32_000 {
        6000.0
    } else if fs < 64_000 {
        8000.0
    } else {
        10_000.0
    };
    nint(hz * 128.0 / f64::from(fs))
}

/// Štart `k0 = startMin + posun` (posun podľa `start_freq` z tabuľky posunov).
pub fn k0(fs: u32, posun: i32) -> i32 {
    start_min(fs) + posun
}

/// Hranice konca pre `stop_freq` 0–13: `stopMin` a kumulatívne zoradené prírastky `stopDk` (posledná je 64).
pub fn stop_vektor(fs: u32) -> [i32; 14] {
    let m = f64::from(stop_min(fs));
    let mut dk = [0i32; 13];
    for (p, d) in dk.iter_mut().enumerate() {
        let a = nint(m * mat::mocnina(64.0 / m, (p as f64 + 1.0) / 13.0));
        let b = nint(m * mat::mocnina(64.0 / m, p as f64 / 13.0));
        *d = a - b;
    }
    dk.sort_unstable();
    let mut v = [0i32; 14];
    v[0] = stop_min(fs);
    for k in 1..14 {
        v[k] = v[k - 1] + dk[k - 1];
    }
    v
}

/// Koniec `k2`: `stop_freq` < 14 z [`stop_vektor`], 14 → `2·k0`, 15 → `3·k0`; najviac 64.
pub fn k2(fs: u32, stop_freq: u8, k0: i32) -> i32 {
    let k = match stop_freq {
        0..=13 => stop_vektor(fs)[stop_freq as usize],
        14 => 2 * k0,
        _ => 3 * k0,
    };
    k.min(64)
}

/// Hlavná tabuľka `fMaster` (hranice pásiem od `k0` po `k2`, dĺžka `NMaster + 1`). `freq_scale` 0 = lineárne
/// (obr. 15; N5203 obr. 2), 1–3 = 12/10/8 pásiem na oktávu (obr. 16; N5203 obr. 3 so stropom posunu `change`);
/// `alter_scale` mení šírku (lineárne 2 kanály) alebo roztiahnutie hornej oblasti.
pub fn f_master(k0: i32, k2: i32, freq_scale: u8, alter_scale: bool) -> Vysledok<Vec<i32>> {
    if !(1..k2).contains(&k0) || k2 > 64 {
        return Err(ChybaTabuliek("k0 a k2 mimo rozsah"));
    }
    if freq_scale == 0 {
        let dk = if alter_scale { 2 } else { 1 };
        let pasiem = if alter_scale {
            2 * nint(f64::from(k2 - k0) / (2.0 * f64::from(dk)))
        } else {
            2 * ((k2 - k0) / (2 * dk))
        };
        if pasiem <= 0 {
            return Err(ChybaTabuliek("prázdna hlavná tabuľka"));
        }
        let mut v_dk = vec![dk; pasiem as usize];
        let mut rozdiel = k2 - (k0 + pasiem * dk);
        // rozdiel po jednom: pri zápornom zužuje od najnižšieho pásma nahor, pri kladnom rozširuje od najvyššieho
        let (krok, mut k) = if rozdiel < 0 { (1i32, 0i32) } else { (-1, pasiem - 1) };
        while rozdiel != 0 {
            if !(0..pasiem).contains(&k) {
                return Err(ChybaTabuliek("hlavná tabuľka sa nedá vyrovnať"));
            }
            v_dk[k as usize] -= krok;
            k += krok;
            rozdiel += krok;
        }
        if v_dk.iter().any(|&d| d <= 0) {
            return Err(ChybaTabuliek("nulová šírka pásma"));
        }
        let mut f = Vec::with_capacity(v_dk.len() + 1);
        f.push(k0);
        for d in v_dk {
            f.push(f.last().unwrap() + d);
        }
        return Ok(f);
    }
    let pasiem_na_oktavu =
        f64::from(*PASIEM_NA_OKTAVU.get(freq_scale as usize - 1).ok_or(ChybaTabuliek("freq_scale"))?);
    let roztiahnutie = ROZTIAHNUTIE[alter_scale as usize];
    let dve_oblasti = f64::from(k2) / f64::from(k0) > HRANICA_DVOCH_OBLASTI;
    let k1 = if dve_oblasti { 2 * k0 } else { k2 };
    let prirastky = |od: i32, po: i32, pasiem: i32| -> Vec<i32> {
        let pomer = f64::from(po) / f64::from(od);
        let mut d: Vec<i32> = (0..pasiem)
            .map(|k| {
                nint(f64::from(od) * mat::mocnina(pomer, f64::from(k + 1) / f64::from(pasiem)))
                    - nint(f64::from(od) * mat::mocnina(pomer, f64::from(k) / f64::from(pasiem)))
            })
            .collect();
        d.sort_unstable();
        d
    };
    let pasiem0 = 2 * nint(pasiem_na_oktavu * mat::log2(f64::from(k1) / f64::from(k0)) / 2.0);
    if pasiem0 <= 0 {
        return Err(ChybaTabuliek("prázdna dolná oblasť"));
    }
    let v_dk0 = prirastky(k0, k1, pasiem0);
    let mut f = vec![k0];
    for d in &v_dk0 {
        f.push(f.last().unwrap() + d);
    }
    if dve_oblasti {
        let pasiem1 =
            2 * nint(pasiem_na_oktavu * mat::log2(f64::from(k2) / f64::from(k1)) / (2.0 * roztiahnutie));
        if pasiem1 <= 0 {
            return Err(ChybaTabuliek("prázdna horná oblasť"));
        }
        let mut v_dk1 = prirastky(k1, k2, pasiem1);
        let max0 = *v_dk0.iter().max().unwrap();
        if v_dk1[0] < max0 {
            // MPEG (N5203 obr. 3): posun najviac o polovicu rozpätia šírok hornej oblasti (DRM bez stropu)
            let strop = (v_dk1[v_dk1.len() - 1] - v_dk1[0]) / 2;
            let zmena = (max0 - v_dk1[0]).min(strop);
            v_dk1[0] += zmena;
            *v_dk1.last_mut().unwrap() -= zmena;
            v_dk1.sort_unstable();
        }
        for d in v_dk1 {
            f.push(f.last().unwrap() + d);
        }
    }
    // [H] Nulová šírka vznikne pri malom k0 a veľa pásmach na oktávu (napr. k0 = 10, 12 pásiem na oktávu); zdroj to
    // nerieši – berie sa ako chybná hlavička (SBR sa vypne, hrá jadro AAC), kým nerozhodne text MPEG alebo rozhodca.
    if f.windows(2).any(|w| w[1] <= w[0]) || *f.last().unwrap() > 64 {
        return Err(ChybaTabuliek("hlavná tabuľka nerastie"));
    }
    Ok(f)
}

/// Odvodené tabuľky pre jednu hlavičku.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tabulky {
    pub f_master: Vec<i32>,
    /// `fTableHigh` (vysoké rozlíšenie), dĺžka `NHigh + 1`
    pub vysoke: Vec<i32>,
    /// `fTableLow` (nízke rozlíšenie), dĺžka `NLow + 1`
    pub nizke: Vec<i32>,
    /// `fTableNoise`, dĺžka `NQ + 1`
    pub sumove: Vec<i32>,
    /// prvý kanál SBR (`kx`, ES `lsb`)
    pub kx: i32,
    /// počet kanálov SBR (`M`)
    pub m: i32,
}

impl Tabulky {
    /// Tabuľka podľa rozlíšenia obálky: `false` = nízke, `true` = vysoké (výťah kap. 3.3 – 0 = nízke).
    pub fn podla_rozlisenia(&self, vysoke: bool) -> &[i32] {
        if vysoke { &self.vysoke } else { &self.nizke }
    }
}

/// Vysoká, nízka a šumová tabuľka z `fMaster` (kap. 5.6.2.3.2): `xover_band` odreže dolné pásma, `noise_bands`
/// 0–3 pásiem šumu na oktávu.
pub fn odvodene(f_master: Vec<i32>, xover_band: u8, noise_bands: u8, k2: i32) -> Vysledok<Tabulky> {
    let n_master = f_master.len() as i32 - 1;
    let n_high = n_master - i32::from(xover_band);
    if n_high <= 0 {
        return Err(ChybaTabuliek("xover_band za koncom hlavnej tabuľky"));
    }
    let vysoke = f_master[xover_band as usize..].to_vec();
    let n_low = n_high / 2 + n_high % 2;
    let neparne = n_high % 2;
    let mut nizke = Vec::with_capacity(n_low as usize + 1);
    nizke.push(vysoke[0]);
    for k in 1..=n_low {
        nizke.push(vysoke[(2 * k - neparne) as usize]);
    }
    let kx = vysoke[0];
    let m = vysoke[n_high as usize] - kx;
    if kx > 32 {
        return Err(ChybaTabuliek("kx nad pásmom analýzy (32)"));
    }
    let nq = nint(f64::from(noise_bands) * mat::log2(f64::from(k2) / f64::from(kx))).max(1);
    if nq as usize > MAX_SUMOVYCH_PASIEM {
        return Err(ChybaTabuliek("priveľa pásiem šumu"));
    }
    let mut i = 0i32;
    let mut sumove = vec![nizke[0]];
    for k in 1..=nq {
        i += (n_low - i) / (nq + 1 - k);
        sumove.push(nizke[i as usize]);
    }
    if sumove.windows(2).any(|w| w[1] <= w[0]) {
        return Err(ChybaTabuliek("šumová tabuľka nerastie"));
    }
    Ok(Tabulky { f_master, vysoke, nizke, sumove, kx, m })
}

/// Záplaty: z ktorých nízkych pásiem (`zaciatok`) sa kopíruje koľko kanálov (`pocet`) do pásma SBR od `kx` nahor.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Zaplaty {
    pub pocet: Vec<i32>,
    pub zaciatok: Vec<i32>,
}

impl Zaplaty {
    /// Hranice záplat v kanáloch syntézy: `kx` a kumulatívne počty (dĺžka = záplat + 1).
    pub fn hranice(&self, kx: i32) -> Vec<i32> {
        let mut h = vec![kx];
        for p in &self.pocet {
            h.push(h.last().unwrap() + p);
        }
        h
    }
}

/// Najviac záplat (bezpečnostná hranica cyklu) **[H]**.
const MAX_ZAPLAT: usize = 6;

/// Záplaty (obr. 17): cieľ `goalSb = NINT(2,048·10⁶/Fs)`; zachová sa parita kanálov (súčet počtu a posunu je
/// párny). [H] Krok „ak `sb = fMaster[k]`, `k = NMaster`“ je podľa ES; ak by MPEG mal iný tvar (napr. „menej ako
/// 3 kanály“), rozhodne rozhodca.
pub fn zaplaty(t: &Tabulky, k0: i32, fs: u32) -> Vysledok<Zaplaty> {
    let f = &t.f_master;
    let n_master = f.len() - 1;
    let (kx, m) = (t.kx, t.m);
    let ciel = nint(CITATEL_CIELA_ZAPLAT / f64::from(fs));
    let mut k =
        if ciel < kx + m { f.iter().take_while(|&&x| x < ciel).count().min(n_master) } else { n_master };
    let (mut msb, mut usb) = (k0, kx);
    let mut z = Zaplaty::default();
    for _ in 0..64 {
        let mut j = k;
        let (mut sb, mut neparne);
        loop {
            sb = f[j];
            neparne = (sb - 2 + k0).rem_euclid(2);
            if sb <= k0 - 1 + msb - neparne || j == 0 {
                break;
            }
            j -= 1;
        }
        let pocet = (sb - usb).max(0);
        if pocet > 0 {
            z.pocet.push(pocet);
            z.zaciatok.push(k0 - neparne - pocet);
            usb = sb;
            msb = sb;
            if z.pocet.len() > MAX_ZAPLAT {
                return Err(ChybaTabuliek("priveľa záplat"));
            }
        } else {
            msb = kx;
        }
        // [H] variant: skok na koniec už pri hranici bližšie ako 3 kanály (super::varianty)
        if sb == f[k] || (super::varianty::zaplaty_blizko_ciela() && f[k] - sb < 3) {
            k = n_master;
        }
        if sb == kx + m {
            if z.pocet.len() > 1 && *z.pocet.last().unwrap() < 3 {
                z.pocet.pop();
                z.zaciatok.pop();
            }
            if z.zaciatok.iter().any(|&s| s < 1) {
                return Err(ChybaTabuliek("záplata pod pásmom 1"));
            }
            return Ok(z);
        }
    }
    Err(ChybaTabuliek("záplaty sa nedajú zostaviť"))
}

/// Tabuľka obmedzovača `fTableLim` (kap. 5.6.2.6.1, obr. 18): `limiter_bands` 0 = jedno pásmo, 1–3 = 1,2 / 2 / 3
/// pásma na oktávu; hranice záplat ostávajú, blízke hranice sa zlúčia.
pub fn obmedzovac(t: &Tabulky, z: &Zaplaty, limiter_bands: u8) -> Vec<i32> {
    let n_low = t.nizke.len() - 1;
    if limiter_bands == 0 {
        return vec![t.nizke[0], t.nizke[n_low]];
    }
    let na_oktavu = PASIEM_OBMEDZOVACA_NA_OKTAVU[(limiter_bands as usize - 1).min(2)];
    let hranice = z.hranice(t.kx);
    let mut tab: Vec<i32> = t.nizke.clone();
    if hranice.len() > 2 {
        tab.extend_from_slice(&hranice[1..hranice.len() - 1]);
    }
    tab.sort_unstable();
    let je_hranica = |x: i32| hranice.contains(&x);
    let mut k = 1;
    while k < tab.len() {
        let oktav = mat::log2(f64::from(tab[k]) / f64::from(tab[k - 1]));
        if oktav * na_oktavu < PRAH_ZLUCENIA_OBMEDZOVACA {
            if tab[k] == tab[k - 1] || !je_hranica(tab[k]) {
                tab.remove(k);
                continue;
            }
            if !je_hranica(tab[k - 1]) {
                tab.remove(k - 1);
                continue;
            }
        }
        k += 1;
    }
    tab
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::tabulky::sbr::{POSUN_STARTU, posun_startu_mpeg};

    /// Štart a koniec pri 48 kHz: tab. 44 a 45 ES (Hz = kanál · 375).
    #[test]
    fn start_a_koniec_48khz() {
        let hz = |k: i32| k * 48_000 / 128;
        assert_eq!(hz(k0(48_000, i32::from(POSUN_STARTU[0]))), 4125);
        assert_eq!(hz(k0(48_000, i32::from(POSUN_STARTU[12]))), 11_625);
        let v = stop_vektor(48_000);
        assert_eq!((hz(v[0]), hz(v[13])), (7875, 24_000));
        assert!(v.windows(2).all(|w| w[1] >= w[0]));
        assert_eq!(k2(48_000, 14, 20), 40);
        assert_eq!(k2(48_000, 15, 30), 64, "najviac 64");
    }

    fn over_master(f: &[i32], k0: i32, k2: i32) {
        assert_eq!((f[0], *f.last().unwrap()), (k0, k2));
        assert!(f.windows(2).all(|w| w[1] > w[0]), "{f:?}");
    }

    #[test]
    fn k0_mpeg_v_dolnom_pasme() {
        for fs in [32_000, 44_100, 48_000, 64_000, 88_200, 96_000] {
            let posuny = posun_startu_mpeg(fs).unwrap();
            for &p in posuny {
                let k = k0(fs, i32::from(p));
                assert!((1..=32).contains(&k), "Fs {fs}: k0 {k}");
            }
        }
    }

    #[test]
    fn hlavna_tabulka() {
        // lineárna: párny počet pásiem, rozdiel rozpustený (k2 − k0 nepárne)
        for alter in [false, true] {
            let f = f_master(12, 47, 0, alter).unwrap();
            over_master(&f, 12, 47);
            assert_eq!((f.len() - 1) % 2, 0);
        }
        // logaritmická: jedna aj dve oblasti (12 pásiem na oktávu potrebuje k0 ≥ 18, inak nulové šírky)
        for (k0, k2, od) in [(16, 32, 1), (12, 64, 2), (10, 40, 3), (20, 64, 1), (18, 50, 1)] {
            for scale in od..=3 {
                for alter in [false, true] {
                    let f = f_master(k0, k2, scale, alter).unwrap();
                    over_master(&f, k0, k2);
                    // šírky rastú (zoradené prírastky v každej oblasti)
                    let d: Vec<i32> = f.windows(2).map(|w| w[1] - w[0]).collect();
                    assert!(d.iter().all(|&x| x > 0));
                }
            }
        }
        assert!(f_master(10, 40, 1, false).is_err(), "nulová šírka pásma");
        assert!(f_master(20, 20, 2, false).is_err());
        assert!(f_master(10, 70, 2, false).is_err());
    }

    #[test]
    fn odvodene_tabulky_zaplaty_obmedzovac() {
        let fs = 44_100;
        let k0 = k0(fs, 5);
        let k2 = k2(fs, 9, k0);
        let f = f_master(k0, k2, 2, true).unwrap();
        let n_master = f.len() - 1;
        let t = odvodene(f, 1, 2, k2).unwrap();
        let n_high = t.vysoke.len() - 1;
        assert_eq!(n_high, n_master - 1);
        assert_eq!(t.nizke.len() - 1, n_high.div_ceil(2));
        assert_eq!((t.nizke[0], *t.nizke.last().unwrap()), (t.vysoke[0], *t.vysoke.last().unwrap()));
        assert_eq!((t.kx, t.kx + t.m), (t.vysoke[0], k2));
        assert!(t.sumove.len() >= 2 && t.sumove.len() - 1 <= MAX_SUMOVYCH_PASIEM);
        assert_eq!((t.sumove[0], *t.sumove.last().unwrap()), (t.nizke[0], *t.nizke.last().unwrap()));
        // záplaty pokryjú celé pásmo SBR, kopírujú z nízkeho pásma pod k0 a zachovajú paritu
        let z = zaplaty(&t, k0, fs).unwrap();
        assert_eq!(z.pocet.iter().sum::<i32>(), t.m, "{z:?}");
        for (p, s) in z.pocet.iter().zip(&z.zaciatok) {
            assert!(*s >= 1 && s + p <= k0, "{z:?}");
        }
        let h = z.hranice(t.kx);
        for (i, s) in z.zaciatok.iter().enumerate() {
            assert_eq!((h[i] - s) % 2, 0, "parita záplaty {i}: {z:?}");
        }
        // obmedzovač: rastie, od kx po koniec, obsahuje vnútorné hranice záplat
        for lb in 0..=3 {
            let l = obmedzovac(&t, &z, lb);
            assert_eq!((l[0], *l.last().unwrap()), (t.kx, t.kx + t.m), "{lb}: {l:?}");
            assert!(l.windows(2).all(|w| w[1] > w[0]), "{lb}: {l:?}");
            if lb > 0 {
                for x in &h[1..h.len() - 1] {
                    assert!(l.contains(x), "{lb}: hranica záplaty {x} chýba v {l:?}");
                }
            }
        }
        assert_eq!(obmedzovac(&t, &z, 0).len(), 2);
    }
}

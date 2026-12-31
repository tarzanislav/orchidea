//! Podlaha (Vorbis I, časti 6 a 7): hrubý tvar spektra jedného kanála. Druh 1 sú úsečky na logaritmickej mierke,
//! druh 0 (len najstaršie súbory) krivka z koeficientov LSP.

use super::bity::{Bity, ilog};
use super::kniha::Kniha;
use super::zle;
use orchidea_jadro::{Vysledok, matematika as mat};

#[derive(Debug, Clone)]
struct Trieda {
    rozmer: usize,
    bitov: u32,
    hlavna: usize,
    /// kniha každej podtriedy; `None` = hodnota je 0
    knihy: Vec<Option<usize>>,
}

#[derive(Debug, Clone)]
pub(super) struct Podlaha1 {
    /// trieda každého úseku
    useky: Vec<usize>,
    triedy: Vec<Trieda>,
    nasobok: usize,
    /// vodorovné súradnice v poradí toku
    x: Vec<usize>,
    /// najbližší nižší a vyšší predošlý bod každého bodu od tretieho
    susedia: Vec<(usize, usize)>,
    /// poradie bodov podľa súradnice
    poradie: Vec<usize>,
}

#[derive(Debug, Clone)]
pub(super) struct Podlaha0 {
    rad: usize,
    bitov: u32,
    posun: f64,
    knihy: Vec<usize>,
    /// cos ω pre každý koeficient, pre krátky a dlhý blok
    kosinusy: [Vec<f64>; 2],
}

#[derive(Debug, Clone)]
pub(super) enum Podlaha {
    Nula(Podlaha0),
    Jeden(Podlaha1),
}

/// 256 stupňov po 140/256 dB, posledný je 1 (10.1).
pub(super) fn stupne() -> Vec<f32> {
    let na_ln = std::f64::consts::LN_10 / 20.0 * 140.0 / 256.0;
    (0..256).map(|i| mat::exp(f64::from(i - 255) * na_ln) as f32).collect()
}

impl Podlaha {
    pub fn citaj(b: &mut Bity, knihy: &[Kniha], frekvencia: u32, bloky: [usize; 2]) -> Vysledok<Podlaha> {
        let p = match b.citaj(16) {
            Some(0) => Podlaha0::citaj(b, knihy, frekvencia, bloky).map(Podlaha::Nula),
            Some(1) => Podlaha1::citaj(b, knihy.len()).map(Podlaha::Jeden),
            _ => None,
        };
        p.ok_or_else(|| zle("nastavenie podlahy"))
    }

    /// Prečíta podlahu jedného kanála a jej krivku napíše do `von` (polovica bloku). `false` = kanál v tomto bloku
    /// mlčí; aj keď paket skončí skôr.
    pub fn dekoduj(
        &self,
        b: &mut Bity,
        knihy: &[Kniha],
        stupne: &[f32],
        dlhy: bool,
        von: &mut [f32],
    ) -> bool {
        match self {
            Podlaha::Nula(p) => p.dekoduj(b, knihy, dlhy, von),
            Podlaha::Jeden(p) => p.hodnoty(b, knihy).map(|y| p.krivka(y, stupne, von)),
        }
        .is_some()
    }
}

/// Bod úsečky v celých číslach (9.2.6).
fn bod((x0, y0): (usize, i32), (x1, y1): (usize, i32), x: usize) -> i32 {
    let (dy, sirka) = (y1 - y0, (x1 - x0) as i32);
    let posun = dy.abs() * (x - x0) as i32 / sirka;
    if dy < 0 { y0 - posun } else { y0 + posun }
}

impl Podlaha1 {
    fn citaj(b: &mut Bity, knih: usize) -> Option<Self> {
        let useky = (0..b.cislo(5)?).map(|_| b.cislo(4)).collect::<Option<Vec<_>>>()?;
        let tried = useky.iter().max().map_or(0, |m| m + 1);
        let mut triedy = Vec::new();
        for _ in 0..tried {
            let (rozmer, bitov) = (b.cislo(3)? + 1, b.citaj(2)?);
            let hlavna = if bitov > 0 { b.cislo(8)? } else { 0 };
            let podtriedy = (0..1 << bitov).map(|_| Some(b.cislo(8)?.checked_sub(1)));
            let podtriedy = podtriedy.collect::<Option<Vec<_>>>()?;
            if hlavna >= knih || podtriedy.iter().flatten().any(|k| *k >= knih) {
                return None;
            }
            triedy.push(Trieda { rozmer, bitov, hlavna, knihy: podtriedy });
        }
        let nasobok = b.cislo(2)? + 1;
        let bitov = b.citaj(4)?;
        let mut x = vec![0, 1 << bitov];
        for &t in &useky {
            for _ in 0..triedy[t].rozmer {
                x.push(b.cislo(bitov)?);
            }
        }
        let mut poradie: Vec<usize> = (0..x.len()).collect();
        poradie.sort_by_key(|&i| x[i]);
        if x.len() > 65 || poradie.windows(2).any(|w| x[w[0]] == x[w[1]]) {
            return None;
        }
        // nula a horný okraj sú prvé dva, takže sused na oboch stranách vždy je
        let sused = |i: usize| -> Option<(usize, usize)> {
            let nizsi = (0..i).filter(|&j| x[j] < x[i]).max_by_key(|&j| x[j])?;
            Some((nizsi, (0..i).filter(|&j| x[j] > x[i]).min_by_key(|&j| x[j])?))
        };
        let susedia = (2..x.len()).map(sused).collect::<Option<Vec<_>>>()?;
        Some(Self { useky, triedy, nasobok, x, susedia, poradie })
    }

    fn rozsah(&self) -> i32 {
        [256, 128, 86, 64][self.nasobok - 1]
    }

    fn hodnoty(&self, b: &mut Bity, knihy: &[Kniha]) -> Option<Vec<i32>> {
        if !b.bit()? {
            return None;
        }
        let bitov = ilog(self.rozsah() as usize - 1);
        let mut y = vec![b.citaj(bitov)? as i32, b.citaj(bitov)? as i32];
        for &t in &self.useky {
            let t = &self.triedy[t];
            let mut c = if t.bitov > 0 { knihy[t.hlavna].polozka(b)? } else { 0 };
            for _ in 0..t.rozmer {
                let kniha = t.knihy[c & ((1 << t.bitov) - 1)];
                c >>= t.bitov;
                y.push(match kniha {
                    Some(k) => i32::try_from(knihy[k].polozka(b)?).ok()?,
                    None => 0,
                });
            }
        }
        Some(y)
    }

    fn krivka(&self, mut y: Vec<i32>, stupne: &[f32], von: &mut [f32]) {
        let rozsah = self.rozsah();
        let mut pouzity = vec![false; y.len()];
        [pouzity[0], pouzity[1]] = [true; 2];
        for (i, &(nizsi, vyssi)) in (2..).zip(&self.susedia) {
            let (v, x) = (y[i], &self.x);
            let odhad = bod((x[nizsi], y[nizsi]), (x[vyssi], y[vyssi]), x[i]);
            let (hore, dole) = (rozsah - odhad, odhad);
            if v != 0 {
                [pouzity[nizsi], pouzity[vyssi], pouzity[i]] = [true; 3];
            }
            // malé odchýlky striedajú znamienko, väčšie idú už len na tú stranu, kde je miesto
            y[i] = match v {
                0 => odhad,
                _ if v >= 2 * hore.min(dole) && hore > dole => v,
                _ if v >= 2 * hore.min(dole) => odhad - v + hore - 1,
                _ if v & 1 == 1 => odhad - (v + 1) / 2,
                _ => odhad + v / 2,
            }
            .clamp(0, rozsah - 1);
        }
        let nasobok = self.nasobok as i32;
        let (mut lx, mut ly) = (0, y[0] * nasobok);
        for &i in self.poradie[1..].iter().filter(|i| pouzity[**i]) {
            let (hx, hy) = (self.x[i], y[i] * nasobok);
            usecka((lx, ly), (hx, hy), stupne, von);
            (lx, ly) = (hx, hy);
        }
        von.get_mut(lx..).unwrap_or_default().fill(stupen(stupne, ly));
    }
}

fn stupen(stupne: &[f32], y: i32) -> f32 {
    stupne[y.clamp(0, 255) as usize]
}

/// Úsečka v celých číslach (9.2.7) bez posledného bodu.
fn usecka((x0, y0): (usize, i32), (x1, y1): (usize, i32), stupne: &[f32], von: &mut [f32]) {
    let (dy, sirka) = (y1 - y0, (x1 - x0) as i32);
    let zaklad = dy / sirka;
    let zvysok = dy.abs() - zaklad.abs() * sirka;
    let (mut y, mut chyba) = (y0, 0);
    let koniec = x1.min(von.len());
    for z in von.get_mut(x0..koniec).unwrap_or_default() {
        *z = stupen(stupne, y);
        chyba += zvysok;
        y += zaklad;
        if chyba >= sirka {
            chyba -= sirka;
            y += dy.signum();
        }
    }
}

/// Arkustangens: trikrát polovičný uhol, potom rad.
fn atan(x: f64) -> f64 {
    let mut x = x;
    for _ in 0..3 {
        x /= 1.0 + mat::odmocnina(1.0 + x * x);
    }
    let x2 = x * x;
    let rad = (0..12).rev().fold(0.0, |s, i| 1.0 / f64::from(2 * i + 1) - x2 * s);
    8.0 * x * rad
}

fn bark(f: f64) -> f64 {
    13.1 * atan(0.000_74 * f) + 2.24 * atan(0.000_000_018_5 * f * f) + 0.000_1 * f
}

impl Podlaha0 {
    fn citaj(b: &mut Bity, knihy: &[Kniha], frekvencia: u32, bloky: [usize; 2]) -> Option<Self> {
        let (rad, rychlost, mapa) = (b.cislo(8)?, b.citaj(16)?, b.citaj(16)?);
        let (bitov, posun) = (b.citaj(6)?, f64::from(b.citaj(8)?));
        let zoznam = (0..b.cislo(4)? + 1).map(|_| b.cislo(8)).collect::<Option<Vec<_>>>()?;
        let dobre = |k: &usize| knihy.get(*k).is_some_and(Kniha::ma_vektory);
        if rad == 0
            || rychlost == 0
            || mapa == 0
            || bitov > 32
            || frekvencia == 0
            || !zoznam.iter().all(dobre)
        {
            return None;
        }
        let (rychlost, mapa) = (f64::from(rychlost), f64::from(mapa));
        let kosinusy = bloky.map(|blok| {
            let n = blok / 2;
            let kde =
                |i: usize| (bark(rychlost * i as f64 / blok as f64) * mapa / bark(0.5 * rychlost)).floor();
            (0..n).map(|i| mat::cos(std::f64::consts::PI * kde(i).min(mapa - 1.0) / mapa)).collect()
        });
        Some(Self { rad, bitov, posun, knihy: zoznam, kosinusy })
    }

    fn dekoduj(&self, b: &mut Bity, knihy: &[Kniha], dlhy: bool, von: &mut [f32]) -> Option<()> {
        let vyska = b.citaj(self.bitov).filter(|v| *v > 0)?;
        let kniha = &knihy[*self.knihy.get(b.cislo(ilog(self.knihy.len()))?)?];
        let mut kos = Vec::with_capacity(self.rad + kniha.rozmer);
        let mut posledna = 0.0;
        while kos.len() < self.rad {
            let v = kniha.vektor(b)?;
            kos.extend(v.iter().map(|x| f64::from(*x) + posledna));
            posledna = *kos.last()?;
        }
        kos.truncate(self.rad);
        kos.iter_mut().for_each(|k| *k = 2.0 * mat::cos(*k));
        let najviac = ((1u64 << self.bitov) - 1) as f64;
        let mut predosly = (f64::NAN, 0.0);
        for (z, &w) in von.iter_mut().zip(&self.kosinusy[usize::from(dlhy)]) {
            // susedné koeficienty majú často ten istý uhol
            if w != predosly.0 {
                let sucin = |od: usize| {
                    kos[od.min(self.rad)..]
                        .iter()
                        .step_by(2)
                        .fold(1.0, |s, k| s * (k - 2.0 * w) * (k - 2.0 * w))
                };
                let (p, q) = if self.rad % 2 == 1 {
                    ((1.0 - w * w) * sucin(1), 0.25 * sucin(0))
                } else {
                    (0.5 * (1.0 - w) * sucin(1), 0.5 * (1.0 + w) * sucin(0))
                };
                let db = f64::from(vyska) * self.posun / (najviac * mat::odmocnina(p + q)) - self.posun;
                predosly = (w, mat::exp(0.115_129_25 * db.min(700.0)));
            }
            *z = predosly.1 as f32;
        }
        Some(())
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn pomocne_vypocty() {
        for x in [0.0, 1e-6, 0.3, 1.0, 7.5, 4e4] {
            assert!((atan(x) - x.atan()).abs() < 1e-13, "{x}");
        }
        let s = stupne();
        assert_eq!(s[255], 1.0);
        assert!((f64::from(s[0]) / 1.064_986_3e-7 - 1.0).abs() < 1e-6);
        assert_eq!([(0, 10, 5), (10, 0, 5), (0, 10, 3)].map(|(a, b, x)| bod((0, a), (10, b), x)), [5, 5, 3]);
        let mut v = [0.0; 12];
        usecka((0, 255), (10, 252), &s, &mut v);
        let y: Vec<usize> = v[..10].iter().map(|x| s.iter().position(|s| s == x).unwrap()).collect();
        assert_eq!(y, [255, 255, 255, 255, 254, 254, 254, 253, 253, 253]);
        assert_eq!(v[10..], [0.0; 2]);
        usecka((8, 0), (100, 9), &s, &mut v);
        usecka((50, 0), (100, 9), &s, &mut v);
    }
}

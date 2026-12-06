//! Geometria obrazu: poradie CTB v dlaždiciach (6.5.1), adresy najmenších transformačných blokov v poradí z
//! (6.5.2) a dostupnosť susedov (6.4.1).

use orchidea_hevc::{Pps, Sps};

/// Prevody adries CTB a mapa MinTbAddrZs pre jednu dvojicu SPS a PPS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Geometria {
    pub sirka: usize,
    pub vyska: usize,
    pub log2_ctb: u32,
    pub sirka_ctb: usize,
    pub vyska_ctb: usize,
    pub log2_min_tb: u32,
    /// CtbAddrRsToTs a CtbAddrTsToRs
    pub rs_na_ts: Vec<u32>,
    pub ts_na_rs: Vec<u32>,
    /// TileId podľa adresy v rastri
    pub dlazdica_rs: Vec<u16>,
    /// hranice stĺpcov a riadkov dlaždíc v CTB (colBd, rowBd) – posledná hodnota je šírka/výška v CTB
    pub stlpce: Vec<usize>,
    pub riadky: Vec<usize>,
}

impl Geometria {
    pub fn nova(sps: &Sps, pps: &Pps) -> Geometria {
        let (sc, sr) = sps.ctb_mriezka();
        let (sc, sr) = (sc as usize, sr as usize);
        let (sirky, vysky) = match &pps.dlazdice {
            Some(d) => d.rozdelenie(sps),
            None => (vec![sc as u32], vec![sr as u32]),
        };
        let mut stlpce = vec![0usize];
        for w in &sirky {
            stlpce.push(stlpce.last().unwrap() + *w as usize);
        }
        let mut riadky = vec![0usize];
        for h in &vysky {
            riadky.push(riadky.last().unwrap() + *h as usize);
        }
        let n = sc * sr;
        let mut rs_na_ts = vec![0u32; n];
        let mut dlazdica_rs = vec![0u16; n];
        for rs in 0..n {
            let (x, y) = (rs % sc, rs / sc);
            let tx = (0..sirky.len()).rfind(|&i| stlpce[i] <= x).unwrap_or(0);
            let ty = (0..vysky.len()).rfind(|&j| riadky[j] <= y).unwrap_or(0);
            let mut ts: usize = sirky[..tx].iter().map(|&w| vysky[ty] as usize * w as usize).sum();
            ts += vysky[..ty].iter().map(|&h| sc * h as usize).sum::<usize>();
            ts += (y - riadky[ty]) * sirky[tx] as usize + x - stlpce[tx];
            rs_na_ts[rs] = ts as u32;
            dlazdica_rs[rs] = (ty * sirky.len() + tx) as u16;
        }
        let mut ts_na_rs = vec![0u32; n];
        for (rs, &ts) in rs_na_ts.iter().enumerate() {
            ts_na_rs[ts as usize] = rs as u32;
        }
        let log2_ctb = sps.log2_ctb;
        let log2_min_tb = sps.log2_min_tb;
        Geometria {
            sirka: sps.sirka as usize,
            vyska: sps.vyska as usize,
            log2_ctb,
            sirka_ctb: sc,
            vyska_ctb: sr,
            log2_min_tb,
            rs_na_ts,
            ts_na_rs,
            dlazdica_rs,
            stlpce,
            riadky,
        }
    }

    /// MinTbAddrZs vzorky jasu (x, y).
    #[inline]
    pub fn z(&self, x: usize, y: usize) -> u32 {
        // (6-10): CtbAddrRsToTs CTB << 2d a bity polohy najmenšieho TB v CTB striedavo (x párne, y nepárne bity)
        // – Mortonovo poradie; počíta sa namiesto tabuľky (pri 1080p 0,5 MB, čítaná pri každej dostupnosti suseda)
        let d = self.log2_ctb - self.log2_min_tb;
        let maska = (1usize << self.log2_ctb) - 1;
        let (xm, ym) = ((x & maska) >> self.log2_min_tb, (y & maska) >> self.log2_min_tb);
        (self.rs_na_ts[self.ctb(x, y)] << (2 * d)) | rozprestri(xm as u32) | (rozprestri(ym as u32) << 1)
    }

    /// Adresa CTB (raster), ktorý obsahuje vzorku jasu (x, y).
    #[inline]
    pub fn ctb(&self, x: usize, y: usize) -> usize {
        (y >> self.log2_ctb) * self.sirka_ctb + (x >> self.log2_ctb)
    }

    /// Prvý stĺpec CTB dlaždice, ktorá obsahuje stĺpec CTB `x`.
    pub fn zaciatok_stlpca(&self, x: usize) -> usize {
        *self.stlpce.iter().rev().find(|&&s| s <= x).unwrap_or(&0)
    }

    /// Šírka dlaždice v CTB pre stĺpec CTB `x`.
    pub fn sirka_dlazdice(&self, x: usize) -> usize {
        let i = self.stlpce.iter().rposition(|&s| s <= x).unwrap_or(0);
        self.stlpce.get(i + 1).copied().unwrap_or(self.sirka_ctb) - self.stlpce[i]
    }

    /// Je CTB (raster) prvý v svojej dlaždici?
    pub fn prvy_v_dlazdici(&self, rs: usize) -> bool {
        let (x, y) = (rs % self.sirka_ctb, rs / self.sirka_ctb);
        self.stlpce.contains(&x) && self.riadky.contains(&y)
    }

    /// Dostupnosť v poradí z (6.4.1): sused (xn, yn) voči aktuálnemu bloku (xc, yc); `adresa_rezu` je SliceAddrRs
    /// každého CTB (u32::MAX = ešte nedekódovaný).
    #[inline]
    /// `adresa_rezu[i − posun]` je SliceAddrRs CTB s indexom (raster) i – pás obrazu ukladá len svoje riadky CTB.
    pub fn dostupny(
        &self,
        (adresa_rezu, posun): (&[u32], usize),
        xc: i32,
        yc: i32,
        xn: i32,
        yn: i32,
    ) -> bool {
        if xn < 0 || yn < 0 || xn as usize >= self.sirka || yn as usize >= self.vyska {
            return false;
        }
        let (xn, yn, xc, yc) = (xn as usize, yn as usize, xc as usize, yc as usize);
        let (cn, cc) = (self.ctb(xn, yn), self.ctb(xc, yc));
        if cn == cc {
            // ten istý CTB (najčastejšie): rez aj dlaždica rovnaké, MinTbAddrZs sa líši len Mortonovým poradím
            let maska = (1usize << self.log2_ctb) - 1;
            let m = |x: usize, y: usize| {
                let (xm, ym) = ((x & maska) >> self.log2_min_tb, (y & maska) >> self.log2_min_tb);
                rozprestri(xm as u32) | (rozprestri(ym as u32) << 1)
            };
            return m(xn, yn) <= m(xc, yc);
        }
        // iný CTB: MinTbAddrZs porovná CtbAddrRsToTs (Mortonova časť je menšia ako krok CTB)
        self.rs_na_ts[cn] <= self.rs_na_ts[cc]
            && adresa_rezu[cn - posun] == adresa_rezu[cc - posun]
            && self.dlazdica_rs[cn] == self.dlazdica_rs[cc]
    }
}

/// Bity 0 … 3 čísla na párne bity 0, 2, 4, 6 (Mortonovo poradie; d = CtbLog2SizeY − Log2MinTrafoSize ≤ 4).
#[inline]
fn rozprestri(v: u32) -> u32 {
    let v = (v | (v << 2)) & 0x33;
    (v | (v << 1)) & 0x55
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// MinTbAddrZs podľa (6-10) doslovne: súčet m² za bit x a 2m² za bit y.
    fn zs_podla_normy(g: &Geometria, x: usize, y: usize) -> u32 {
        let d = g.log2_ctb - g.log2_min_tb;
        let (xt, yt) = (x >> g.log2_min_tb, y >> g.log2_min_tb);
        let rs = (yt >> d) * g.sirka_ctb + (xt >> d);
        let mut p = g.rs_na_ts[rs] << (2 * d);
        for i in 0..d {
            let m = 1usize << i;
            if xt & m != 0 {
                p += (m * m) as u32;
            }
            if yt & m != 0 {
                p += (2 * m * m) as u32;
            }
        }
        p
    }

    /// Vypočítané MinTbAddrZs sa rovná vzorcu normy pre CTB 16 … 64, najmenší TB 4 … 32 a poradie CTB
    /// v dlaždiciach (2 × 2 dlaždice).
    #[test]
    fn z_ako_norma() {
        for log2_ctb in 4..=6u32 {
            for log2_min_tb in 2..=log2_ctb.min(5) {
                let (sc, sr) = (5usize, 3usize);
                // dlaždice: stĺpce [0, 2) a [2, 5), riadky [0, 1) a [1, 3)
                let (stlpce, riadky) = (vec![0, 2, 5], vec![0, 1, 3]);
                let mut rs_na_ts = vec![0u32; sc * sr];
                let mut ts = 0;
                for ty in 0..2 {
                    for tx in 0..2 {
                        for y in riadky[ty]..riadky[ty + 1] {
                            for x in stlpce[tx]..stlpce[tx + 1] {
                                rs_na_ts[y * sc + x] = ts;
                                ts += 1;
                            }
                        }
                    }
                }
                let ctb = 1usize << log2_ctb;
                let g = Geometria {
                    sirka: sc * ctb,
                    vyska: sr * ctb,
                    log2_ctb,
                    sirka_ctb: sc,
                    vyska_ctb: sr,
                    log2_min_tb,
                    ts_na_rs: vec![0; sc * sr],
                    rs_na_ts,
                    dlazdica_rs: vec![0; sc * sr],
                    stlpce,
                    riadky,
                };
                for y in (0..g.vyska).step_by(4) {
                    for x in (0..g.sirka).step_by(4) {
                        assert_eq!(
                            g.z(x, y),
                            zs_podla_normy(&g, x, y),
                            "CTB {ctb}, TB {log2_min_tb}, ({x}, {y})"
                        );
                    }
                }
                // dostupnosť (6.4.1) = MinTbAddrZs podľa normy a tá istá dlaždica (jeden rez, dlaždice 2 × 2)
                let adresy = vec![0u32; sc * sr];
                let dlazdica: Vec<u16> =
                    (0..sc * sr).map(|i| u16::from(i % sc >= 2) + 2 * u16::from(i / sc >= 1)).collect();
                let g = Geometria { dlazdica_rs: dlazdica.clone(), ..g };
                let body: Vec<(usize, usize)> = (0..g.vyska)
                    .step_by(4)
                    .flat_map(|y| (0..g.sirka).step_by(4).map(move |x| (x, y)))
                    .collect();
                for &(xc, yc) in body.iter().step_by(7) {
                    for &(xn, yn) in body.iter().step_by(3) {
                        let (cn, cc) = (g.ctb(xn, yn), g.ctb(xc, yc));
                        let norma = zs_podla_normy(&g, xn, yn) <= zs_podla_normy(&g, xc, yc)
                            && dlazdica[cn] == dlazdica[cc];
                        let d = g.dostupny((&adresy, 0), xc as i32, yc as i32, xn as i32, yn as i32);
                        assert_eq!(d, norma, "CTB {ctb}, TB {log2_min_tb}: ({xc}, {yc}) ← ({xn}, {yn})");
                    }
                }
            }
        }
    }
}

//! Dekódovanie makroblokov (7.3.5) – zatiaľ rezy I s CAVLC a transformáciou 4 × 4, 8 bitov, 4:2:0:
//! I_NxN (Intra_4x4), I_16x16, I_PCM, rekonštrukcia do snímky. Krok H2a.

use crate::cavlc;
use crate::intra::{self, Susedia};
use crate::transformacia::{CIK_CAK_4X4, dc_farby, dc_jasu, qp_farby, skaluj_4x4, transformuj_4x4};
use orchidea_h264::rez::{HlavickaRezu, TypRezu};
use orchidea_h264::{Pps, Sps};
use orchidea_hevc::bity::Citac;
use orchidea_jadro::{Chyba, Vysledok};

fn chyba(t: impl Into<String>) -> Chyba {
    Chyba::PoskodeneData(format!("H.264: {}", t.into()))
}

/// Dekódovaná snímka 8 bitov 4:2:0 (pred orezaním).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snimka {
    pub sirka: usize,
    pub vyska: usize,
    pub y: Vec<u8>,
    pub cb: Vec<u8>,
    pub cr: Vec<u8>,
}

impl Snimka {
    pub fn nova(sirka: usize, vyska: usize) -> Snimka {
        Snimka {
            sirka,
            vyska,
            y: vec![128; sirka * vyska],
            cb: vec![128; sirka * vyska / 4],
            cr: vec![128; sirka * vyska / 4],
        }
    }
}

/// Druh makrobloku pre susedov.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhMb {
    I4x4,
    I16x16,
    Pcm,
}

/// Údaje dekódovaného makrobloku pre susedov.
#[derive(Debug, Clone, Copy)]
pub struct InfoMb {
    /// index rezu (u32::MAX = ešte nedekódovaný)
    pub rez: u32,
    pub druh: DruhMb,
    /// Intra4x4PredMode v rastri blokov 4 × 4
    pub rezimy: [u8; 16],
    /// TotalCoeff blokov jasu 4 × 4 v rastri
    pub pocty: [u8; 16],
    /// TotalCoeff blokov AC farby (Cb, Cr) v rastri 2 × 2
    pub pocty_farby: [[u8; 4]; 2],
    pub qp: i32,
}

impl Default for InfoMb {
    fn default() -> InfoMb {
        InfoMb {
            rez: u32::MAX,
            druh: DruhMb::I4x4,
            rezimy: [2; 16],
            pocty: [0; 16],
            pocty_farby: [[0; 4]; 2],
            qp: 0,
        }
    }
}

/// coded_block_pattern pre vnútrosnímkové makrobloky z codeNum me(v) (tab. 9-4, ChromaArrayType 1 a 2).
const CBP_INTRA: [u8; 48] = [
    47, 31, 15, 0, 23, 27, 29, 30, 7, 11, 13, 14, 39, 43, 45, 46, 16, 3, 5, 10, 12, 19, 21, 26, 28, 35, 37,
    42, 44, 1, 2, 4, 8, 17, 18, 20, 24, 6, 9, 22, 25, 32, 33, 34, 36, 40, 38, 41,
];

/// luma4x4BlkIdx → poloha bloku 4 × 4 v makrobloku (bx, by) v jednotkách 4 vzoriek (6.4.3).
fn blok_xy(blk: usize) -> (usize, usize) {
    (((blk / 4) % 2) * 2 + (blk % 4) % 2, ((blk / 4) / 2) * 2 + (blk % 4) / 2)
}

/// Rez I: dekóduje makrobloky od first_mb_in_slice po koniec dát.
#[derive(Debug)]
pub struct DekoderRezu<'a> {
    pub sps: &'a Sps,
    pub pps: &'a Pps,
    pub rez: &'a HlavickaRezu,
    pub index_rezu: u32,
    pub mapa: &'a mut [InfoMb],
    pub snimka: &'a mut Snimka,
}

impl DekoderRezu<'_> {
    fn sirka_mb(&self) -> usize {
        self.sps.sirka_mb as usize
    }

    /// Makroblok `adresa` je dostupný (dekódovaný v tomto reze).
    fn dostupny(&self, adresa: Option<usize>) -> Option<usize> {
        adresa.filter(|&a| self.mapa[a].rez == self.index_rezu)
    }

    /// Susedné makrobloky A (vľavo), B (hore), C (hore vpravo), D (hore vľavo) – 6.4.9.
    fn susedia_mb(&self, a: usize) -> [Option<usize>; 4] {
        let w = self.sirka_mb();
        let (x, y) = (a % w, a / w);
        let mb = |dx: isize, dy: isize| {
            let (nx, ny) = (x as isize + dx, y as isize + dy);
            (nx >= 0 && ny >= 0 && (nx as usize) < w).then(|| ny as usize * w + nx as usize)
        };
        [mb(-1, 0), mb(0, -1), mb(1, -1), mb(-1, -1)].map(|m| self.dostupny(m))
    }

    pub fn dekoduj(&mut self, data: &[u8]) -> Vysledok<()> {
        if self.rez.typ != TypRezu::I {
            return Err(chyba("zatiaľ len rezy I"));
        }
        if self.pps.cabac
            || self.pps.transformacia_8x8
            || self.sps.bity_jasu != 8
            || self.sps.typ_farby() != 1
        {
            return Err(chyba("zatiaľ len CAVLC, transformácia 4 × 4, 8 bitov, 4:2:0"));
        }
        if self.pps.skupiny_rezov.is_some() {
            return Err(chyba("skupiny rezov (FMO) zatiaľ nie sú podporované"));
        }
        let mut c = Citac::novy(data);
        c.preskoc(self.rez.bit_dat)?;
        let pocet = self.mapa.len();
        let mut adresa = self.rez.prvy_mb as usize;
        let mut qp = self.rez.qp;
        loop {
            if adresa >= pocet {
                return Err(chyba("makroblok mimo obrazu"));
            }
            self.makroblok(&mut c, adresa, &mut qp)?;
            if !c.dalsie_data() {
                return Ok(());
            }
            adresa += 1;
        }
    }

    fn makroblok(&mut self, c: &mut Citac, a: usize, qp: &mut i32) -> Vysledok<()> {
        let mb_type = c.ue_najviac(25, "mb_type")?;
        let [ma, mb, mc, md] = self.susedia_mb(a);
        let mut info = InfoMb { rez: self.index_rezu, qp: *qp, ..InfoMb::default() };
        let (px, py) = ((a % self.sirka_mb()) * 16, (a / self.sirka_mb()) * 16);
        if mb_type == 25 {
            // I_PCM (7.3.5): zarovnanie a surové vzorky
            while !c.je_zarovnany() {
                c.bit()?;
            }
            for y in 0..16 {
                for x in 0..16 {
                    self.snimka.y[(py + y) * self.snimka.sirka + px + x] = c.u(8)? as u8;
                }
            }
            for k in 0..2 {
                for y in 0..8 {
                    for x in 0..8 {
                        let v = c.u(8)? as u8;
                        let i = (py / 2 + y) * (self.snimka.sirka / 2) + px / 2 + x;
                        if k == 0 { self.snimka.cb[i] = v } else { self.snimka.cr[i] = v }
                    }
                }
            }
            info.druh = DruhMb::Pcm;
            info.pocty = [16; 16];
            info.pocty_farby = [[16; 4]; 2];
            info.qp = 0;
            self.mapa[a] = info;
            return Ok(());
        }
        let i16 = mb_type != 0;
        let (mut rezim16, mut cbp_luma, mut cbp_farby) = (0u8, 0u8, 0u8);
        if i16 {
            let t = (mb_type - 1) as u8;
            rezim16 = t % 4;
            cbp_farby = (t / 4) % 3;
            cbp_luma = if t >= 12 { 15 } else { 0 };
            info.druh = DruhMb::I16x16;
        } else {
            // mb_pred: Intra4x4PredMode
            for blk in 0..16 {
                let (bx, by) = blok_xy(blk);
                let mod_a = if bx > 0 {
                    Some(info.rezimy[by * 4 + bx - 1])
                } else {
                    ma.map(|m| {
                        if self.mapa[m].druh == DruhMb::I4x4 { self.mapa[m].rezimy[by * 4 + 3] } else { 2 }
                    })
                };
                let mod_b = if by > 0 {
                    Some(info.rezimy[(by - 1) * 4 + bx])
                } else {
                    mb.map(
                        |m| if self.mapa[m].druh == DruhMb::I4x4 { self.mapa[m].rezimy[12 + bx] } else { 2 },
                    )
                };
                let pred = match (mod_a, mod_b) {
                    (Some(x), Some(y)) => x.min(y),
                    _ => 2,
                };
                info.rezimy[by * 4 + bx] = if c.bit()? {
                    pred
                } else {
                    let rem = c.u(3)? as u8;
                    if rem < pred { rem } else { rem + 1 }
                };
            }
        }
        let rezim_farby = c.ue_najviac(3, "intra_chroma_pred_mode")? as u8;
        if !i16 {
            let cbp = CBP_INTRA[c.ue_najviac(47, "coded_block_pattern")? as usize];
            cbp_luma = cbp & 15;
            cbp_farby = cbp >> 4;
        }
        if i16 || cbp_luma != 0 || cbp_farby != 0 {
            let d = c.se_rozsah(-26, 25, "mb_qp_delta")?;
            *qp = (*qp + d + 52) % 52;
        }
        info.qp = *qp;
        // zvyšky (7.3.5.3) – CAVLC
        let nc = |info: &InfoMb, bx: usize, by: usize, mapa: &[InfoMb]| -> i32 {
            let na = if bx > 0 {
                Some(info.pocty[by * 4 + bx - 1])
            } else {
                ma.map(|m| mapa[m].pocty[by * 4 + 3])
            };
            let nb =
                if by > 0 { Some(info.pocty[(by - 1) * 4 + bx]) } else { mb.map(|m| mapa[m].pocty[12 + bx]) };
            match (na, nb) {
                (Some(x), Some(y)) => (i32::from(x) + i32::from(y) + 1) >> 1,
                (Some(x), None) | (None, Some(x)) => i32::from(x),
                _ => 0,
            }
        };
        let mut dc16 = [0i32; 16];
        if i16 {
            let mut k = [0i32; 16];
            cavlc::blok(c, &mut k, 0, 15, 16, nc(&info, 0, 0, self.mapa))?;
            for (i, &v) in k.iter().enumerate() {
                dc16[CIK_CAK_4X4[i]] = v;
            }
            dc_jasu(&mut dc16, *qp);
        }
        let mut zvysky = [[0i32; 16]; 16]; // v rastri blokov (by·4 + bx), koeficienty v rastri 4 × 4
        for blk in 0..16 {
            let (bx, by) = blok_xy(blk);
            let mut k = [0i32; 16];
            if cbp_luma & (1 << (blk / 4)) != 0 {
                let n = nc(&info, bx, by, self.mapa);
                let pocet = if i16 {
                    cavlc::blok(c, &mut k, 1, 15, 15, n)?
                } else {
                    cavlc::blok(c, &mut k, 0, 15, 16, n)?
                };
                info.pocty[by * 4 + bx] = pocet as u8;
            }
            let z = &mut zvysky[by * 4 + bx];
            for (i, &v) in k.iter().enumerate() {
                z[CIK_CAK_4X4[i]] = v;
            }
        }
        let mut dc_f = [[0i32; 4]; 2];
        let mut ac_f = [[[0i32; 16]; 4]; 2];
        if cbp_farby & 3 != 0 {
            for d in &mut dc_f {
                cavlc::blok(c, d, 0, 3, 4, -1)?;
            }
        }
        if cbp_farby & 2 != 0 {
            for (k, ac) in ac_f.iter_mut().enumerate() {
                for (b, blok) in ac.iter_mut().enumerate() {
                    let (bx, by) = (b % 2, b / 2);
                    let na = if bx > 0 {
                        Some(info.pocty_farby[k][b - 1])
                    } else {
                        ma.map(|m| self.mapa[m].pocty_farby[k][by * 2 + 1])
                    };
                    let nb = if by > 0 {
                        Some(info.pocty_farby[k][b - 2])
                    } else {
                        mb.map(|m| self.mapa[m].pocty_farby[k][2 + bx])
                    };
                    let n = match (na, nb) {
                        (Some(x), Some(y)) => (i32::from(x) + i32::from(y) + 1) >> 1,
                        (Some(x), None) | (None, Some(x)) => i32::from(x),
                        _ => 0,
                    };
                    let mut kk = [0i32; 16];
                    info.pocty_farby[k][b] = cavlc::blok(c, &mut kk, 1, 15, 15, n)? as u8;
                    for (i, &v) in kk.iter().enumerate() {
                        blok[CIK_CAK_4X4[i]] = v;
                    }
                }
            }
        }
        // rekonštrukcia jasu
        let w = self.snimka.sirka;
        let dostupne = [ma.is_some(), mb.is_some(), mc.is_some(), md.is_some()];
        if i16 {
            let (hore, vlavo, roh) = self.susedia_jasu(px, py, 16, 16, dostupne);
            let mut p = [0i32; 256];
            let s = Susedia { hore: hore.as_deref(), vlavo: vlavo.as_deref(), roh };
            intra::predikcia_16x16(rezim16, s, 8, &mut p).ok_or_else(|| chyba("Intra_16x16 bez suseda"))?;
            for by in 0..4 {
                for bx in 0..4 {
                    let mut z = zvysky[by * 4 + bx];
                    skaluj_4x4(&mut z, *qp, Some(dc16[by * 4 + bx]));
                    transformuj_4x4(&mut z);
                    for y in 0..4 {
                        for x in 0..4 {
                            let v = p[(by * 4 + y) * 16 + bx * 4 + x] + z[y * 4 + x];
                            self.snimka.y[(py + by * 4 + y) * w + px + bx * 4 + x] = v.clamp(0, 255) as u8;
                        }
                    }
                }
            }
        } else {
            for blk in 0..16 {
                let (bx, by) = blok_xy(blk);
                let (x0, y0) = (px + bx * 4, py + by * 4);
                // hore vpravo: vnútri makrobloku len už dekódovaný blok, na pravom okraji riadka blokov nie
                let hv = if by > 0 {
                    bx < 3 && {
                        let (nbx, nby) = (bx + 1, by - 1);
                        (0..16).position(|b| blok_xy(b) == (nbx, nby)).is_some_and(|b| b < blk)
                    }
                } else if bx < 3 {
                    dostupne[1]
                } else {
                    dostupne[2]
                };
                let h = by > 0 || dostupne[1];
                let l = bx > 0 || dostupne[0];
                let r = match (bx > 0, by > 0) {
                    (true, true) => true,
                    (false, true) => dostupne[0],
                    (true, false) => dostupne[1],
                    (false, false) => dostupne[3],
                };
                let hore: Option<Vec<i32>> = h.then(|| {
                    (0..8)
                        .map(|i| {
                            let x = if i < 4 || hv { x0 + i } else { x0 + 3 };
                            i32::from(self.snimka.y[(y0 - 1) * w + x])
                        })
                        .collect()
                });
                let vlavo: Option<Vec<i32>> =
                    l.then(|| (0..4).map(|i| i32::from(self.snimka.y[(y0 + i) * w + x0 - 1])).collect());
                let roh = r.then(|| i32::from(self.snimka.y[(y0 - 1) * w + x0 - 1]));
                let s = Susedia { hore: hore.as_deref(), vlavo: vlavo.as_deref(), roh };
                let p = intra::predikcia_4x4(info.rezimy[by * 4 + bx], s, 8)
                    .ok_or_else(|| chyba("Intra_4x4 bez suseda"))?;
                let mut z = zvysky[by * 4 + bx];
                skaluj_4x4(&mut z, *qp, None);
                transformuj_4x4(&mut z);
                for y in 0..4 {
                    for x in 0..4 {
                        self.snimka.y[(y0 + y) * w + x0 + x] =
                            (p[y * 4 + x] + z[y * 4 + x]).clamp(0, 255) as u8;
                    }
                }
            }
        }
        // farba
        for k in 0..2 {
            let qpc = qp_farby((*qp + self.pps.posun_qp_farby[k]).clamp(0, 51));
            let mut dc = dc_f[k];
            dc_farby(&mut dc, qpc);
            let (hore, vlavo, roh) = self.susedia_farby(k, px / 2, py / 2, dostupne);
            let s = Susedia { hore: hore.as_deref(), vlavo: vlavo.as_deref(), roh };
            let mut p = [0i32; 64];
            intra::predikcia_farby(rezim_farby, s, 8, &mut p)
                .ok_or_else(|| chyba("predikcia farby bez suseda"))?;
            let wc = w / 2;
            for b in 0..4 {
                let (bx, by) = (b % 2, b / 2);
                let mut z = ac_f[k][b];
                skaluj_4x4(&mut z, qpc, Some(dc[b]));
                transformuj_4x4(&mut z);
                for y in 0..4 {
                    for x in 0..4 {
                        let v = (p[(by * 4 + y) * 8 + bx * 4 + x] + z[y * 4 + x]).clamp(0, 255) as u8;
                        let i = (py / 2 + by * 4 + y) * wc + px / 2 + bx * 4 + x;
                        if k == 0 { self.snimka.cb[i] = v } else { self.snimka.cr[i] = v }
                    }
                }
            }
        }
        self.mapa[a] = info;
        Ok(())
    }

    /// Susedné vzorky jasu bloku `w × h` na (x, y): horný riadok, ľavý stĺpec, roh.
    #[allow(clippy::type_complexity)]
    fn susedia_jasu(
        &self,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        [a, b, _c, d]: [bool; 4],
    ) -> (Option<Vec<i32>>, Option<Vec<i32>>, Option<i32>) {
        let s = &self.snimka;
        let hore = b.then(|| (0..w).map(|i| i32::from(s.y[(y - 1) * s.sirka + x + i])).collect());
        let vlavo = a.then(|| (0..h).map(|i| i32::from(s.y[(y + i) * s.sirka + x - 1])).collect());
        let roh = d.then(|| i32::from(s.y[(y - 1) * s.sirka + x - 1]));
        (hore, vlavo, roh)
    }

    #[allow(clippy::type_complexity)]
    fn susedia_farby(
        &self,
        k: usize,
        x: usize,
        y: usize,
        [a, b, _c, d]: [bool; 4],
    ) -> (Option<Vec<i32>>, Option<Vec<i32>>, Option<i32>) {
        let s = &self.snimka;
        let (p, w) = (if k == 0 { &s.cb } else { &s.cr }, s.sirka / 2);
        let hore = b.then(|| (0..8).map(|i| i32::from(p[(y - 1) * w + x + i])).collect());
        let vlavo = a.then(|| (0..8).map(|i| i32::from(p[(y + i) * w + x - 1])).collect());
        let roh = d.then(|| i32::from(p[(y - 1) * w + x - 1]));
        (hore, vlavo, roh)
    }
}

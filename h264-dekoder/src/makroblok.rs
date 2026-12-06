//! Dekódovanie makroblokov (7.3.4, 7.3.5) – zatiaľ CAVLC s transformáciou 4 × 4, 8 bitov, 4:2:0, bez
//! odblokovania: rezy I (I_NxN, I_16x16, I_PCM – krok H2a) a rezy P (P_Skip, P_L0_16x16 … P_8x8 s
//! podoblasťami, predikcia vektorov 8.4.1, interpolácia 8.4.2 – krok H2b).

use crate::cavlc;
use crate::inter;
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
    Inter,
}

/// Údaje dekódovaného makrobloku pre susedov (a neskôr odblokovanie).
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
    /// refIdxL0/L1 po blokoch 8 × 8 (−1 = zoznam sa nepoužíva)
    pub ref_idx: [[i8; 4]; 2],
    /// id referenčného obrazu po blokoch 8 × 8 (u32::MAX = žiadny) – pre odblokovanie
    pub ref_id: [[u32; 4]; 2],
    /// mvL0/L1 po blokoch 4 × 4 v rastri
    pub mv: [[[i16; 2]; 16]; 2],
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
            ref_idx: [[-1; 4]; 2],
            ref_id: [[u32::MAX; 4]; 2],
            mv: [[[0; 2]; 16]; 2],
        }
    }
}

impl InfoMb {
    pub fn je_intra(&self) -> bool {
        self.druh != DruhMb::Inter
    }
}

/// Referenčný obraz v zozname rezu.
#[derive(Debug, Clone, Copy)]
pub struct Referencia<'a> {
    pub id: u32,
    pub snimka: &'a Snimka,
}

/// coded_block_pattern z codeNum me(v) pre ChromaArrayType 1 a 2 (tab. 9-4): vnútrosnímkové makrobloky.
const CBP_INTRA: [u8; 48] = [
    47, 31, 15, 0, 23, 27, 29, 30, 7, 11, 13, 14, 39, 43, 45, 46, 16, 3, 5, 10, 12, 19, 21, 26, 28, 35, 37,
    42, 44, 1, 2, 4, 8, 17, 18, 20, 24, 6, 9, 22, 25, 32, 33, 34, 36, 40, 38, 41,
];

/// coded_block_pattern z codeNum me(v) pre ChromaArrayType 1 a 2 (tab. 9-4): medzisnímkové makrobloky.
const CBP_INTER: [u8; 48] = [
    0, 16, 1, 2, 4, 8, 32, 3, 5, 10, 12, 15, 47, 7, 11, 13, 14, 6, 9, 31, 35, 37, 42, 44, 33, 34, 36, 40, 39,
    43, 45, 46, 17, 18, 20, 24, 19, 21, 26, 28, 23, 27, 29, 30, 22, 25, 38, 41,
];

/// luma4x4BlkIdx → poloha bloku 4 × 4 v makrobloku (bx, by) v jednotkách 4 vzoriek (6.4.3).
fn blok_xy(blk: usize) -> (usize, usize) {
    (((blk / 4) % 2) * 2 + (blk % 4) % 2, ((blk / 4) / 2) * 2 + (blk % 4) / 2)
}

/// Blok 4 × 4 v rastri → index bloku 8 × 8.
fn blok8(b: usize) -> usize {
    (b / 8) * 2 + (b % 4) / 2
}

/// Medián zložiek (8-214).
fn median(a: [i16; 2], b: [i16; 2], c: [i16; 2]) -> [i16; 2] {
    let m = |x: i16, y: i16, z: i16| x.max(y).min(x.min(y).max(z));
    [m(a[0], b[0], c[0]), m(a[1], b[1], c[1])]
}

/// Prečítané zvyšky makrobloku (koeficienty v rastri 4 × 4).
struct Zvysky {
    /// DC jasu Intra_16x16 v rastri blokov – už po Hadamardovej transformácii a škálovaní
    dc16: [i32; 16],
    /// bloky jasu v rastri blokov (by · 4 + bx)
    jas: [[i32; 16]; 16],
    dc_farby: [[i32; 4]; 2],
    ac_farby: [[[i32; 16]; 4]; 2],
}

/// Dekodér jedného rezu.
#[derive(Debug)]
pub struct DekoderRezu<'a> {
    pub sps: &'a Sps,
    pub pps: &'a Pps,
    pub rez: &'a HlavickaRezu,
    pub index_rezu: u32,
    pub mapa: &'a mut [InfoMb],
    pub snimka: &'a mut Snimka,
    /// RefPicList0 a RefPicList1 (`None` = chýbajúci obraz)
    pub zoznamy: [Vec<Option<Referencia<'a>>>; 2],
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
        if !matches!(self.rez.typ, TypRezu::I | TypRezu::P) {
            return Err(chyba("zatiaľ len rezy I a P"));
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
        if self.rez.typ == TypRezu::P && self.pps.vazena_predikcia {
            return Err(chyba("vážená predikcia zatiaľ nie je podporovaná"));
        }
        let mut c = Citac::novy(data);
        c.preskoc(self.rez.bit_dat)?;
        let pocet = self.mapa.len();
        let mut adresa = self.rez.prvy_mb as usize;
        let mut qp = self.rez.qp;
        let p = self.rez.typ == TypRezu::P;
        loop {
            if p {
                // mb_skip_run (7.3.4)
                let beh = c.ue_najviac(pocet as u32, "mb_skip_run")? as usize;
                for _ in 0..beh {
                    if adresa >= pocet {
                        return Err(chyba("preskočený makroblok mimo obrazu"));
                    }
                    self.preskoceny(adresa, qp)?;
                    adresa += 1;
                }
                if beh > 0 && !c.dalsie_data() {
                    return Ok(());
                }
            }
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
        if self.rez.typ == TypRezu::P {
            let t = c.ue_najviac(30, "mb_type")?;
            if t < 5 { self.inter(c, a, qp, t) } else { self.intra(c, a, qp, t - 5) }
        } else {
            let t = c.ue_najviac(25, "mb_type")?;
            self.intra(c, a, qp, t)
        }
    }

    /// Dostupnosť susedných makroblokov pre vnútrosnímkovú predikciu (constrained_intra_pred_flag, 8.3.1.2).
    fn dostupne_intra(&self, s: [Option<usize>; 4]) -> [bool; 4] {
        s.map(|m| m.is_some_and(|m| !self.pps.obmedzena_intra || self.mapa[m].je_intra()))
    }

    fn intra(&mut self, c: &mut Citac, a: usize, qp: &mut i32, mb_type: u32) -> Vysledok<()> {
        let s = self.susedia_mb(a);
        let [ma, mb, _, _] = s;
        let mut info = InfoMb { rez: self.index_rezu, qp: *qp, ..InfoMb::default() };
        let (px, py) = ((a % self.sirka_mb()) * 16, (a / self.sirka_mb()) * 16);
        if mb_type == 25 {
            // I_PCM (7.3.5): zarovnanie a surové vzorky
            while !c.je_zarovnany() {
                c.bit()?;
            }
            let w = self.snimka.sirka;
            for y in 0..16 {
                for x in 0..16 {
                    self.snimka.y[(py + y) * w + px + x] = c.u(8)? as u8;
                }
            }
            for k in 0..2 {
                for y in 0..8 {
                    for x in 0..8 {
                        let v = c.u(8)? as u8;
                        let i = (py / 2 + y) * (w / 2) + px / 2 + x;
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
            // mb_pred: Intra4x4PredMode (8.3.1.1); sused, ktorý nie je I_NxN, má režim 2 (DC)
            for blk in 0..16 {
                let (bx, by) = blok_xy(blk);
                let rezim_suseda = |m: usize, b: usize| {
                    let n = &self.mapa[m];
                    if n.druh == DruhMb::I4x4 { n.rezimy[b] } else { 2 }
                };
                let mod_a = if bx > 0 {
                    Some(info.rezimy[by * 4 + bx - 1])
                } else {
                    ma.map(|m| rezim_suseda(m, by * 4 + 3))
                };
                let mod_b = if by > 0 {
                    Some(info.rezimy[(by - 1) * 4 + bx])
                } else {
                    mb.map(|m| rezim_suseda(m, 12 + bx))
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
        let z = self.citaj_zvysky(c, &mut info, ma, mb, i16, cbp_luma, cbp_farby, *qp)?;
        // rekonštrukcia jasu
        let w = self.snimka.sirka;
        let dostupne = self.dostupne_intra(s);
        if i16 {
            let (hore, vlavo, roh) = self.susedia_jasu(px, py, dostupne);
            let mut p = [0i32; 256];
            let su = Susedia { hore: hore.as_deref(), vlavo: vlavo.as_deref(), roh };
            intra::predikcia_16x16(rezim16, su, 8, &mut p).ok_or_else(|| chyba("Intra_16x16 bez suseda"))?;
            for by in 0..4 {
                for bx in 0..4 {
                    let mut r = z.jas[by * 4 + bx];
                    skaluj_4x4(&mut r, *qp, Some(z.dc16[by * 4 + bx]));
                    transformuj_4x4(&mut r);
                    for y in 0..4 {
                        for x in 0..4 {
                            let v = p[(by * 4 + y) * 16 + bx * 4 + x] + r[y * 4 + x];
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
                let su = Susedia { hore: hore.as_deref(), vlavo: vlavo.as_deref(), roh };
                let p = intra::predikcia_4x4(info.rezimy[by * 4 + bx], su, 8)
                    .ok_or_else(|| chyba("Intra_4x4 bez suseda"))?;
                let mut r = z.jas[by * 4 + bx];
                skaluj_4x4(&mut r, *qp, None);
                transformuj_4x4(&mut r);
                for y in 0..4 {
                    for x in 0..4 {
                        self.snimka.y[(y0 + y) * w + x0 + x] =
                            (p[y * 4 + x] + r[y * 4 + x]).clamp(0, 255) as u8;
                    }
                }
            }
        }
        // farba
        let mut pf = [[0i32; 64]; 2];
        for (k, p) in pf.iter_mut().enumerate() {
            let (hore, vlavo, roh) = self.susedia_farby(k, px / 2, py / 2, dostupne);
            let su = Susedia { hore: hore.as_deref(), vlavo: vlavo.as_deref(), roh };
            intra::predikcia_farby(rezim_farby, su, 8, p)
                .ok_or_else(|| chyba("predikcia farby bez suseda"))?;
        }
        self.rekonstrukcia_farby(&z, &pf, px, py, *qp);
        self.mapa[a] = info;
        Ok(())
    }

    /// Kontext nC bloku jasu (9.2.1).
    fn nc_jasu(&self, info: &InfoMb, ma: Option<usize>, mb: Option<usize>, bx: usize, by: usize) -> i32 {
        let na = if bx > 0 {
            Some(info.pocty[by * 4 + bx - 1])
        } else {
            ma.map(|m| self.mapa[m].pocty[by * 4 + 3])
        };
        let nb = if by > 0 {
            Some(info.pocty[(by - 1) * 4 + bx])
        } else {
            mb.map(|m| self.mapa[m].pocty[12 + bx])
        };
        match (na, nb) {
            (Some(x), Some(y)) => (i32::from(x) + i32::from(y) + 1) >> 1,
            (Some(x), None) | (None, Some(x)) => i32::from(x),
            _ => 0,
        }
    }

    /// Kontext nC bloku AC farby 4:2:0 (9.2.1).
    fn nc_farby(&self, info: &InfoMb, ma: Option<usize>, mb: Option<usize>, k: usize, b: usize) -> i32 {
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
        match (na, nb) {
            (Some(x), Some(y)) => (i32::from(x) + i32::from(y) + 1) >> 1,
            (Some(x), None) | (None, Some(x)) => i32::from(x),
            _ => 0,
        }
    }

    /// residual() pre CAVLC (7.3.5.3): jas (DC Intra_16x16 a bloky 4 × 4), DC a AC farby.
    #[allow(clippy::too_many_arguments)]
    fn citaj_zvysky(
        &self,
        c: &mut Citac,
        info: &mut InfoMb,
        ma: Option<usize>,
        mb: Option<usize>,
        i16: bool,
        cbp_luma: u8,
        cbp_farby: u8,
        qp: i32,
    ) -> Vysledok<Zvysky> {
        let mut z =
            Zvysky { dc16: [0; 16], jas: [[0; 16]; 16], dc_farby: [[0; 4]; 2], ac_farby: [[[0; 16]; 4]; 2] };
        if i16 {
            let mut k = [0i32; 16];
            cavlc::blok(c, &mut k, 0, 15, 16, self.nc_jasu(info, ma, mb, 0, 0))?;
            for (i, &v) in k.iter().enumerate() {
                z.dc16[CIK_CAK_4X4[i]] = v;
            }
            dc_jasu(&mut z.dc16, qp);
        }
        for blk in 0..16 {
            let (bx, by) = blok_xy(blk);
            if cbp_luma & (1 << (blk / 4)) == 0 {
                continue;
            }
            let mut k = [0i32; 16];
            let n = self.nc_jasu(info, ma, mb, bx, by);
            let pocet = if i16 {
                cavlc::blok(c, &mut k, 1, 15, 15, n)?
            } else {
                cavlc::blok(c, &mut k, 0, 15, 16, n)?
            };
            info.pocty[by * 4 + bx] = pocet as u8;
            let r = &mut z.jas[by * 4 + bx];
            for (i, &v) in k.iter().enumerate() {
                r[CIK_CAK_4X4[i]] = v;
            }
        }
        if cbp_farby & 3 != 0 {
            for d in &mut z.dc_farby {
                cavlc::blok(c, d, 0, 3, 4, -1)?;
            }
        }
        if cbp_farby & 2 != 0 {
            for k in 0..2 {
                for b in 0..4 {
                    let n = self.nc_farby(info, ma, mb, k, b);
                    let mut kk = [0i32; 16];
                    info.pocty_farby[k][b] = cavlc::blok(c, &mut kk, 1, 15, 15, n)? as u8;
                    for (i, &v) in kk.iter().enumerate() {
                        z.ac_farby[k][b][CIK_CAK_4X4[i]] = v;
                    }
                }
            }
        }
        Ok(z)
    }

    /// Farba: DC 2 × 2, škálovanie, transformácia a pripočítanie k predikcii `pf`.
    fn rekonstrukcia_farby(&mut self, z: &Zvysky, pf: &[[i32; 64]; 2], px: usize, py: usize, qp: i32) {
        let wc = self.snimka.sirka / 2;
        for (k, pk) in pf.iter().enumerate() {
            let qpc = qp_farby((qp + self.pps.posun_qp_farby[k]).clamp(0, 51));
            let mut dc = z.dc_farby[k];
            dc_farby(&mut dc, qpc);
            for (b, &dcb) in dc.iter().enumerate() {
                let (bx, by) = (b % 2, b / 2);
                let mut r = z.ac_farby[k][b];
                skaluj_4x4(&mut r, qpc, Some(dcb));
                transformuj_4x4(&mut r);
                for y in 0..4 {
                    for x in 0..4 {
                        let v = (pk[(by * 4 + y) * 8 + bx * 4 + x] + r[y * 4 + x]).clamp(0, 255) as u8;
                        let i = (py / 2 + by * 4 + y) * wc + px / 2 + bx * 4 + x;
                        if k == 0 { self.snimka.cb[i] = v } else { self.snimka.cr[i] = v }
                    }
                }
            }
        }
    }

    /// Pohybové údaje suseda na polohe (xn, yn) vzhľadom na makroblok `a` (6.4.11.7, 8.4.1.3.2):
    /// `None` = nedostupný; vnútrosnímkový sused = (−1, 0).
    fn pohyb_suseda(
        &self,
        a: usize,
        info: &InfoMb,
        hotove: &[bool; 16],
        xn: i32,
        yn: i32,
    ) -> Option<(i8, [i16; 2])> {
        if xn >= 0 && yn >= 0 {
            if xn > 15 {
                return None;
            }
            let b = (yn / 4 * 4 + xn / 4) as usize;
            return hotove[b].then(|| (info.ref_idx[0][blok8(b)], info.mv[0][b]));
        }
        let [ma, mb, mc, md] = self.susedia_mb(a);
        let m = match (xn < 0, yn < 0) {
            (true, true) => md,
            (true, false) => ma,
            _ => {
                if xn > 15 {
                    mc
                } else {
                    mb
                }
            }
        }?;
        let n = &self.mapa[m];
        if n.je_intra() {
            return Some((-1, [0, 0]));
        }
        let (xw, yw) = ((xn + 16) % 16, (yn + 16) % 16);
        let b = (yw / 4 * 4 + xw / 4) as usize;
        Some((n.ref_idx[0][blok8(b)], n.mv[0][b]))
    }

    /// Predikcia vektora oblasti (x, y, w, h) s refIdx `r` (8.4.1.3).
    #[allow(clippy::too_many_arguments)]
    fn mvp(
        &self,
        a: usize,
        info: &InfoMb,
        hotove: &[bool; 16],
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        r: i8,
    ) -> [i16; 2] {
        let na = self.pohyb_suseda(a, info, hotove, x - 1, y);
        let nb = self.pohyb_suseda(a, info, hotove, x, y - 1);
        let nc = self
            .pohyb_suseda(a, info, hotove, x + w, y - 1)
            .or_else(|| self.pohyb_suseda(a, info, hotove, x - 1, y - 1));
        let z = |n: Option<(i8, [i16; 2])>| n.unwrap_or((-1, [0, 0]));
        let ((ra, va), (rb, vb), (rc, vc)) = (z(na), z(nb), z(nc));
        if w == 16 && h == 8 {
            if y == 0 && rb == r {
                return vb;
            }
            if y == 8 && ra == r {
                return va;
            }
        }
        if w == 8 && h == 16 {
            if x == 0 && ra == r {
                return va;
            }
            if x == 8 && rc == r {
                return vc;
            }
        }
        // 8.4.1.3.1: B aj C nedostupné a A dostupné → B = C = A
        let (rb, vb, rc, vc) =
            if nb.is_none() && nc.is_none() && na.is_some() { (ra, va, ra, va) } else { (rb, vb, rc, vc) };
        match (ra == r, rb == r, rc == r) {
            (true, false, false) => va,
            (false, true, false) => vb,
            (false, false, true) => vc,
            _ => median(va, vb, vc),
        }
    }

    /// P_Skip (8.4.1.1): refIdx 0, vektor 0 alebo predikcia 16 × 16, bez zvyškov.
    fn preskoceny(&mut self, a: usize, qp: i32) -> Vysledok<()> {
        let mut info = InfoMb { rez: self.index_rezu, qp, druh: DruhMb::Inter, ..InfoMb::default() };
        let hotove = [false; 16];
        let na = self.pohyb_suseda(a, &info, &hotove, -1, 0);
        let nb = self.pohyb_suseda(a, &info, &hotove, 0, -1);
        let nula = Some((0i8, [0i16, 0]));
        let mv = if na.is_none() || nb.is_none() || na == nula || nb == nula {
            [0, 0]
        } else {
            self.mvp(a, &info, &hotove, 0, 0, 16, 16, 0)
        };
        info.ref_idx[0] = [0; 4];
        info.mv[0] = [mv; 16];
        let id = self.referencia(0)?.id;
        info.ref_id[0] = [id; 4];
        let (pj, pf) = self.predikcia_inter(a, &info)?;
        let (px, py) = ((a % self.sirka_mb()) * 16, (a / self.sirka_mb()) * 16);
        let w = self.snimka.sirka;
        for y in 0..16 {
            for x in 0..16 {
                self.snimka.y[(py + y) * w + px + x] = pj[y * 16 + x] as u8;
            }
        }
        for y in 0..8 {
            for x in 0..8 {
                let i = (py / 2 + y) * (w / 2) + px / 2 + x;
                self.snimka.cb[i] = pf[0][y * 8 + x] as u8;
                self.snimka.cr[i] = pf[1][y * 8 + x] as u8;
            }
        }
        self.mapa[a] = info;
        Ok(())
    }

    fn referencia(&self, r: i8) -> Vysledok<Referencia<'_>> {
        usize::try_from(r)
            .ok()
            .and_then(|r| self.zoznamy[0].get(r).copied().flatten())
            .filter(|r| r.snimka.sirka == self.snimka.sirka && r.snimka.vyska == self.snimka.vyska)
            .ok_or_else(|| chyba(format!("chýba referenčný obraz {r} v zozname 0")))
    }

    /// Predikcia vzoriek medzisnímkového makrobloku po blokoch 4 × 4 (jas) a 2 × 2 (farba).
    fn predikcia_inter(&self, a: usize, info: &InfoMb) -> Vysledok<([i32; 256], [[i32; 64]; 2])> {
        let (px, py) = (((a % self.sirka_mb()) * 16) as i32, ((a / self.sirka_mb()) * 16) as i32);
        let (mut pj, mut pf) = ([0i32; 256], [[0i32; 64]; 2]);
        let (mut bj, mut bf) = ([0i32; 16], [0i32; 4]);
        for b in 0..16 {
            let r = self.referencia(info.ref_idx[0][blok8(b)])?;
            let mv = info.mv[0][b];
            let (bx, by) = ((b % 4) as i32, (b / 4) as i32);
            inter::predikcia_jasu(r.snimka, px + bx * 4, py + by * 4, mv, 4, 4, &mut bj);
            for y in 0..4 {
                let o = ((by * 4 + y) * 16 + bx * 4) as usize;
                pj[o..o + 4].copy_from_slice(&bj[y as usize * 4..y as usize * 4 + 4]);
            }
            for (k, p) in pf.iter_mut().enumerate() {
                inter::predikcia_farby(r.snimka, k, px / 2 + bx * 2, py / 2 + by * 2, mv, 2, 2, &mut bf);
                for y in 0..2 {
                    let o = ((by * 2 + y) * 8 + bx * 2) as usize;
                    p[o..o + 2].copy_from_slice(&bf[y as usize * 2..y as usize * 2 + 2]);
                }
            }
        }
        Ok((pj, pf))
    }

    /// Medzisnímkový makroblok v reze P (mb_type 0–4, tab. 7-13).
    fn inter(&mut self, c: &mut Citac, a: usize, qp: &mut i32, mb_type: u32) -> Vysledok<()> {
        let [ma, mb, _, _] = self.susedia_mb(a);
        let mut info = InfoMb { rez: self.index_rezu, qp: *qp, druh: DruhMb::Inter, ..InfoMb::default() };
        let n_ref = self.rez.referencii[0];
        // ref_idx_l0 te(v): pri dvoch referenciách jeden obrátený bit (9.1.2)
        let citaj_ref = |c: &mut Citac| -> Vysledok<i8> {
            if n_ref <= 1 {
                Ok(0)
            } else if n_ref == 2 {
                Ok(i8::from(!c.bit()?))
            } else {
                Ok(c.ue_najviac(n_ref - 1, "ref_idx_l0")? as i8)
            }
        };
        // oblasti (x, y, w, h, refIdx, mvd)
        let mut oblasti: Vec<(i32, i32, i32, i32, i8, [i32; 2])> = Vec::with_capacity(16);
        if mb_type < 3 {
            let geo: &[(i32, i32, i32, i32)] = match mb_type {
                0 => &[(0, 0, 16, 16)],
                1 => &[(0, 0, 16, 8), (0, 8, 16, 8)],
                _ => &[(0, 0, 8, 16), (8, 0, 8, 16)],
            };
            let mut refs = [0i8; 2];
            for r in refs.iter_mut().take(geo.len()) {
                *r = citaj_ref(c)?;
            }
            for (i, &(x, y, w, h)) in geo.iter().enumerate() {
                let mvd = [c.se()?, c.se()?];
                oblasti.push((x, y, w, h, refs[i], mvd));
            }
        } else {
            let mut sub = [0u32; 4];
            for s in &mut sub {
                *s = c.ue_najviac(3, "sub_mb_type")?;
            }
            let mut refs = [0i8; 4];
            if mb_type == 3 {
                for r in &mut refs {
                    *r = citaj_ref(c)?;
                }
            }
            for (i, &s) in sub.iter().enumerate() {
                let (x8, y8) = ((i as i32 % 2) * 8, (i as i32 / 2) * 8);
                let geo: &[(i32, i32, i32, i32)] = match s {
                    0 => &[(0, 0, 8, 8)],
                    1 => &[(0, 0, 8, 4), (0, 4, 8, 4)],
                    2 => &[(0, 0, 4, 8), (4, 0, 4, 8)],
                    _ => &[(0, 0, 4, 4), (4, 0, 4, 4), (0, 4, 4, 4), (4, 4, 4, 4)],
                };
                for &(x, y, w, h) in geo {
                    let mvd = [c.se()?, c.se()?];
                    oblasti.push((x8 + x, y8 + y, w, h, refs[i], mvd));
                }
            }
        }
        // vektory v poradí oblastí (8.4.1)
        let mut hotove = [false; 16];
        for &(x, y, w, h, r, mvd) in &oblasti {
            let p = self.mvp(a, &info, &hotove, x, y, w, h, r);
            let mv = [
                (i32::from(p[0]) + mvd[0]).clamp(i16::MIN.into(), i16::MAX.into()) as i16,
                (i32::from(p[1]) + mvd[1]).clamp(i16::MIN.into(), i16::MAX.into()) as i16,
            ];
            let id = self.referencia(r)?.id;
            for by in y / 4..(y + h) / 4 {
                for bx in x / 4..(x + w) / 4 {
                    let b = (by * 4 + bx) as usize;
                    info.mv[0][b] = mv;
                    info.ref_idx[0][blok8(b)] = r;
                    info.ref_id[0][blok8(b)] = id;
                    hotove[b] = true;
                }
            }
        }
        let cbp = CBP_INTER[c.ue_najviac(47, "coded_block_pattern")? as usize];
        let (cbp_luma, cbp_farby) = (cbp & 15, cbp >> 4);
        if cbp != 0 {
            let d = c.se_rozsah(-26, 25, "mb_qp_delta")?;
            *qp = (*qp + d + 52) % 52;
        }
        info.qp = *qp;
        let z = self.citaj_zvysky(c, &mut info, ma, mb, false, cbp_luma, cbp_farby, *qp)?;
        let (pj, pf) = self.predikcia_inter(a, &info)?;
        let (px, py) = ((a % self.sirka_mb()) * 16, (a / self.sirka_mb()) * 16);
        let w = self.snimka.sirka;
        for b in 0..16 {
            let (bx, by) = (b % 4, b / 4);
            let mut r = z.jas[b];
            if info.pocty[b] != 0 {
                skaluj_4x4(&mut r, *qp, None);
                transformuj_4x4(&mut r);
            }
            for y in 0..4 {
                for x in 0..4 {
                    let v = pj[(by * 4 + y) * 16 + bx * 4 + x] + r[y * 4 + x];
                    self.snimka.y[(py + by * 4 + y) * w + px + bx * 4 + x] = v.clamp(0, 255) as u8;
                }
            }
        }
        self.rekonstrukcia_farby(&z, &pf, px, py, *qp);
        self.mapa[a] = info;
        Ok(())
    }

    /// Susedné vzorky jasu makrobloku na (x, y): horný riadok (16), ľavý stĺpec (16), roh.
    #[allow(clippy::type_complexity)]
    fn susedia_jasu(
        &self,
        x: usize,
        y: usize,
        [a, b, _c, d]: [bool; 4],
    ) -> (Option<Vec<i32>>, Option<Vec<i32>>, Option<i32>) {
        let s = &self.snimka;
        let hore = b.then(|| (0..16).map(|i| i32::from(s.y[(y - 1) * s.sirka + x + i])).collect());
        let vlavo = a.then(|| (0..16).map(|i| i32::from(s.y[(y + i) * s.sirka + x - 1])).collect());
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

#[cfg(test)]
mod skusky {
    use super::*;

    /// Obe tabuľky coded_block_pattern sú permutácie 0 … 47.
    #[test]
    fn tabulky_cbp() {
        for t in [CBP_INTRA, CBP_INTER] {
            let mut v = t.to_vec();
            v.sort_unstable();
            assert_eq!(v, (0..48).collect::<Vec<u8>>());
        }
    }

    #[test]
    fn median_zloziek() {
        assert_eq!(median([1, -5], [3, 7], [2, 0]), [2, 0]);
    }
}

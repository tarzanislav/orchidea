//! Dekódovanie makroblokov (7.3.4, 7.3.5) – zatiaľ CAVLC s transformáciou 4 × 4, 8 bitov, 4:2:0: dáta rezu,
//! vnútrosnímkové makrobloky (I_NxN, I_16x16, I_PCM – krok H2a), zvyšky a rekonštrukcia. Medzisnímkové
//! makrobloky rezov P a B sú v module [`crate::pohyb`].

use crate::entropia::Entropia;
use crate::intra::{self, Susedia};
use crate::obraz::ZdielanyObraz;
use crate::transformacia::{
    CIK_CAK_4X4, CIK_CAK_8X8, Kvantovanie, dc_farby, dc_jasu, qp_farby, skaluj_4x4, skaluj_8x8,
    transformuj_4x4, transformuj_8x8,
};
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
    I8x8,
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
    /// transform_size_8x8_flag
    pub t8x8: bool,
    /// refIdxL0/L1 po blokoch 8 × 8 (−1 = zoznam sa nepoužíva)
    pub ref_idx: [[i8; 4]; 2],
    /// id referenčného obrazu po blokoch 8 × 8 (u32::MAX = žiadny) – pre odblokovanie
    pub ref_id: [[u32; 4]; 2],
    /// mvL0/L1 po blokoch 4 × 4 v rastri
    pub mv: [[[i16; 2]; 16]; 2],
    // --- stav pre kontexty CABAC (9.3.3.1.1) ---
    /// P_Skip alebo B_Skip
    pub preskoceny: bool,
    /// B_Skip alebo B_Direct_16x16
    pub priamy16: bool,
    /// bloky 8 × 8 s priamou predikciou (bit = blok 8 × 8)
    pub priame: u8,
    /// coded_block_pattern (jas bity 0–3, farba << 4)
    pub cbp: u8,
    pub rezim_farby: u8,
    /// |mvd| po blokoch 4 × 4 (L0/L1, zložky; orezané na 255)
    pub mvd: [[[u8; 2]; 16]; 2],
    /// coded_block_flag: bity 0–15 jas 4 × 4 v rastri, 16 DC Intra_16x16, 17–18 DC Cb/Cr, 19–22 AC Cb, 23–26 AC Cr
    pub cbf: u32,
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
            t8x8: false,
            ref_idx: [[-1; 4]; 2],
            ref_id: [[u32::MAX; 4]; 2],
            mv: [[[0; 2]; 16]; 2],
            preskoceny: false,
            priamy16: false,
            priame: 0,
            cbp: 0,
            rezim_farby: 0,
            mvd: [[[0; 2]; 16]; 2],
            cbf: 0,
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
    /// PicOrderCnt obrazu
    pub poc: i32,
    pub dlhodoby: bool,
    /// vzorky a pohybové údaje (kolokovaný obraz pri priamej predikcii) – zverejňované po pásoch
    pub obraz: &'a ZdielanyObraz,
}

/// coded_block_pattern z codeNum me(v) pre ChromaArrayType 1 a 2 (tab. 9-4): vnútrosnímkové makrobloky.
pub(crate) const CBP_INTRA: [u8; 48] = [
    47, 31, 15, 0, 23, 27, 29, 30, 7, 11, 13, 14, 39, 43, 45, 46, 16, 3, 5, 10, 12, 19, 21, 26, 28, 35, 37,
    42, 44, 1, 2, 4, 8, 17, 18, 20, 24, 6, 9, 22, 25, 32, 33, 34, 36, 40, 38, 41,
];

/// coded_block_pattern z codeNum me(v) pre ChromaArrayType 1 a 2 (tab. 9-4): medzisnímkové makrobloky.
pub(crate) const CBP_INTER: [u8; 48] = [
    0, 16, 1, 2, 4, 8, 32, 3, 5, 10, 12, 15, 47, 7, 11, 13, 14, 6, 9, 31, 35, 37, 42, 44, 33, 34, 36, 40, 39,
    43, 45, 46, 17, 18, 20, 24, 19, 21, 26, 28, 23, 27, 29, 30, 22, 25, 38, 41,
];

/// luma4x4BlkIdx → poloha bloku 4 × 4 v makrobloku (bx, by) v jednotkách 4 vzoriek (6.4.3).
fn blok_xy(blk: usize) -> (usize, usize) {
    (((blk / 4) % 2) * 2 + (blk % 4) % 2, ((blk / 4) / 2) * 2 + (blk % 4) / 2)
}

/// Blok 4 × 4 v rastri → index bloku 8 × 8.
pub(crate) fn blok8(b: usize) -> usize {
    (b / 8) * 2 + (b % 4) / 2
}

/// Medián zložiek (8-214).
pub(crate) fn median(a: [i16; 2], b: [i16; 2], c: [i16; 2]) -> [i16; 2] {
    let m = |x: i16, y: i16, z: i16| x.max(y).min(x.min(y).max(z));
    [m(a[0], b[0], c[0]), m(a[1], b[1], c[1])]
}

/// Prečítané zvyšky makrobloku (koeficienty v rastri 4 × 4).
pub(crate) struct Zvysky {
    /// DC jasu Intra_16x16 v rastri blokov – už po Hadamardovej transformácii a škálovaní
    pub(crate) dc16: [i32; 16],
    /// bloky jasu v rastri blokov (by · 4 + bx)
    pub(crate) jas: [[i32; 16]; 16],
    /// bloky jasu 8 × 8 pri transform_size_8x8_flag (v rastri 8 × 8)
    pub(crate) jas8: [[i32; 64]; 4],
    pub(crate) dc_farby: [[i32; 4]; 2],
    pub(crate) ac_farby: [[[i32; 16]; 4]; 2],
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
    /// PicOrderCnt dekódovaného obrazu
    pub poc: i32,
    /// LevelScale z matíc kvantovania rezu
    pub kvant: &'a Kvantovanie,
    /// (m, n) kontextov CABAC (tab. 9-12 až 9-33), ak sú k dispozícii
    pub cabac_mn: Option<&'a [[(i8, i8); 4]]>,
    /// prírastok kontextu mb_qp_delta z predošlého makrobloku (9.3.3.1.1.5)
    pub(crate) prir_qp: usize,
    /// zverejňovanie hotových pásov počas dekódovania (súbežné dekódovanie obrazov)
    pub zverejnenie: Option<Zverejnenie<'a>>,
}

/// Stav zverejňovania pásov rozpracovaného obrazu.
#[derive(Debug, Clone, Copy)]
pub struct StavZverejnenia {
    /// počet odblokovaných riadkov makroblokov
    pub odblokovane: usize,
    /// počet zverejnených pásov
    pub zverejnene: usize,
    /// všetky doterajšie riadky sú úplné – po prvom neúplnom sa zverejňuje až na konci obrazu
    pub suvisle: bool,
}

impl Default for StavZverejnenia {
    fn default() -> StavZverejnenia {
        StavZverejnenia { odblokovane: 0, zverejnene: 0, suvisle: true }
    }
}

/// Kam a s akými parametrami odblokovania sa zverejňujú hotové pásy.
#[derive(Debug)]
pub struct Zverejnenie<'a> {
    pub obraz: &'a ZdielanyObraz,
    pub rezy: &'a [crate::odblokovanie::ParametreRezu],
    pub stav: &'a mut StavZverejnenia,
}

impl DekoderRezu<'_> {
    pub(crate) fn sirka_mb(&self) -> usize {
        self.sps.sirka_mb as usize
    }

    /// Makroblok `adresa` je dostupný (dekódovaný v tomto reze).
    fn dostupny(&self, adresa: Option<usize>) -> Option<usize> {
        adresa.filter(|&a| self.mapa[a].rez == self.index_rezu)
    }

    /// Susedné makrobloky A (vľavo), B (hore), C (hore vpravo), D (hore vľavo) – 6.4.9.
    pub(crate) fn susedia_mb(&self, a: usize) -> [Option<usize>; 4] {
        let w = self.sirka_mb();
        let (x, y) = (a % w, a / w);
        let mb = |dx: isize, dy: isize| {
            let (nx, ny) = (x as isize + dx, y as isize + dy);
            (nx >= 0 && ny >= 0 && (nx as usize) < w).then(|| ny as usize * w + nx as usize)
        };
        [mb(-1, 0), mb(0, -1), mb(1, -1), mb(-1, -1)].map(|m| self.dostupny(m))
    }

    pub fn dekoduj(&mut self, data: &[u8]) -> Vysledok<()> {
        if !matches!(self.rez.typ, TypRezu::I | TypRezu::P | TypRezu::B) {
            return Err(chyba("zatiaľ len rezy I, P a B"));
        }
        if self.sps.bity_jasu != 8 || self.sps.bity_farby != 8 || self.sps.typ_farby() != 1 {
            return Err(chyba("zatiaľ len 8 bitov, 4:2:0"));
        }
        if self.rez.pole {
            return Err(chyba("obrazy polí (field_pic_flag, PAFF) zatiaľ nie sú podporované"));
        }
        if self.sps.mbaff {
            return Err(chyba("MBAFF (prekladané makrobloky) zatiaľ nie je podporované"));
        }
        if self.sps.bezstratovy_qp0 {
            return Err(chyba(
                "bezstratové kódovanie (qpprime_y_zero_transform_bypass) zatiaľ nie je podporované",
            ));
        }
        if self.pps.skupiny_rezov.is_some() {
            return Err(chyba("skupiny rezov (FMO) zatiaľ nie sú podporované"));
        }
        let mut e = if self.pps.cabac {
            let mn = self
                .cabac_mn
                .ok_or_else(|| chyba("CABAC zatiaľ nie je podporované (chýbajú tabuľky m, n)"))?;
            // cabac_alignment_one_bit, inicializácia kontextov podľa typu rezu a cabac_init_idc
            let stlpec = if self.rez.typ == TypRezu::I { 0 } else { 1 + self.rez.cabac_init as usize };
            Entropia::cabac(data, self.rez.bit_dat.div_ceil(8) * 8, mn, stlpec, self.rez.qp)?
        } else {
            let mut c = Citac::novy(data);
            c.preskoc(self.rez.bit_dat)?;
            Entropia::Cavlc(c)
        };
        let pocet = self.mapa.len();
        let mut adresa = self.rez.prvy_mb as usize;
        let mut qp = self.rez.qp;
        let p = self.rez.typ != TypRezu::I;
        self.prir_qp = 0;
        loop {
            if p && !e.je_cabac() {
                // mb_skip_run (7.3.4): P_Skip alebo B_Skip
                let Entropia::Cavlc(c) = &mut e else { unreachable!() };
                let beh = c.ue_najviac(pocet as u32, "mb_skip_run")? as usize;
                for _ in 0..beh {
                    if adresa >= pocet {
                        return Err(chyba("preskočený makroblok mimo obrazu"));
                    }
                    self.preskoceny(adresa, qp)?;
                    self.po_mb(adresa);
                    adresa += 1;
                }
                if beh > 0 && !c.dalsie_data() {
                    return Ok(());
                }
            }
            if adresa >= pocet {
                return Err(chyba("makroblok mimo obrazu"));
            }
            if p && e.je_cabac() && {
                let inc = self.susedia_mb(adresa)[..2]
                    .iter()
                    .filter(|m| m.is_some_and(|m| !self.mapa[m].preskoceny))
                    .count();
                e.preskocenie(self.rez.typ == TypRezu::B, inc)
            } {
                self.preskoceny(adresa, qp)?;
                self.prir_qp = 0;
            } else {
                self.makroblok(&mut e, adresa, &mut qp)?;
            }
            self.po_mb(adresa);
            e.skontroluj()?;
            if e.koniec_rezu() {
                return Ok(());
            }
            adresa += 1;
        }
    }

    /// Po makrobloku: pri konci riadku `r` sa odblokujú riadky pred ním (riadok `r − 1` až teraz – vnútrosnímková
    /// predikcia riadku `r` potrebovala neodblokované vzorky) a zverejní sa pás `r − 2`, ktorý je už konečný.
    fn po_mb(&mut self, a: usize) {
        let w = self.sirka_mb();
        if !(a + 1).is_multiple_of(w) {
            return;
        }
        let DekoderRezu { snimka, mapa, zverejnenie, .. } = self;
        let Some(z) = zverejnenie.as_mut() else { return };
        if !z.stav.suvisle {
            return;
        }
        let r = a / w;
        if mapa[r * w..(r + 1) * w].iter().any(|m| m.rez == u32::MAX) {
            z.stav.suvisle = false;
            return;
        }
        while z.stav.odblokovane < r {
            let k = z.stav.odblokovane;
            crate::odblokovanie::odblokuj_riadok(snimka, mapa, z.rezy, w, k);
            z.stav.odblokovane += 1;
            if k >= 1 {
                z.obraz.zverejni(k - 1, snimka, mapa);
                z.stav.zverejnene = k;
            }
        }
    }

    fn makroblok(&mut self, e: &mut Entropia, a: usize, qp: &mut i32) -> Vysledok<()> {
        // prírastok kontextu mb_type (9.3.3.1.1.3): sused dostupný a nie je I_NxN (rez I) / B_Skip, B_Direct_16x16
        let inc = |f: &dyn Fn(&InfoMb) -> bool| {
            self.susedia_mb(a)[..2].iter().filter(|m| m.is_some_and(|m| f(&self.mapa[m]))).count()
        };
        match self.rez.typ {
            TypRezu::P => {
                let t = e.mb_type_p()?;
                if t < 5 { self.inter(e, a, qp, t) } else { self.intra(e, a, qp, t - 5) }
            }
            TypRezu::B => {
                let i = if e.je_cabac() { inc(&|n| !n.priamy16) } else { 0 };
                let t = e.mb_type_b(i)?;
                if t < 23 { self.inter(e, a, qp, t) } else { self.intra(e, a, qp, t - 23) }
            }
            _ => {
                let i =
                    if e.je_cabac() { inc(&|n| !matches!(n.druh, DruhMb::I4x4 | DruhMb::I8x8)) } else { 0 };
                let t = e.mb_type_i(i)?;
                self.intra(e, a, qp, t)
            }
        }
    }

    /// Prírastok kontextu podľa susedov A a B makrobloku: `f` = condTermFlagN pre dostupného suseda,
    /// nedostupný = `nedostupny`; výsledok A + `vaha_b` · B.
    pub(crate) fn prir_susedia(
        &self,
        a: usize,
        vaha_b: usize,
        nedostupny: bool,
        f: impl Fn(&InfoMb) -> bool,
    ) -> usize {
        let [ma, mb, _, _] = self.susedia_mb(a);
        let c = |m: Option<usize>| usize::from(m.map_or(nedostupny, |m| f(&self.mapa[m])));
        c(ma) + vaha_b * c(mb)
    }

    /// Prírastky kontextov coded_block_pattern pre jas (bin bloku 8 × 8 `b8`, doteraz dekódované bity `doteraz`)
    /// a farbu (9.3.3.1.1.4).
    pub(crate) fn prir_cbp(&self, a: usize) -> (impl Fn(usize, u8) -> usize + '_, [usize; 2]) {
        let [ma, mb, _, _] = self.susedia_mb(a);
        let jas = move |b8: usize, doteraz: u8| {
            // condTermFlagN = 0: nedostupný, I_PCM, alebo blok 8 × 8 suseda má kódovaný jas
            let cond = |m: Option<usize>, b: usize, vnutri: bool| -> usize {
                if vnutri {
                    return usize::from(doteraz & (1 << b) == 0);
                }
                match m.map(|m| &self.mapa[m]) {
                    None => 0,
                    Some(n) if n.druh == DruhMb::Pcm => 0,
                    Some(n) if !n.preskoceny && n.cbp & (1 << b) != 0 => 0,
                    _ => 1,
                }
            };
            let (x, y) = (b8 % 2, b8 / 2);
            let ca = if x == 1 { cond(None, b8 - 1, true) } else { cond(ma, b8 + 1, false) };
            let cb = if y == 1 { cond(None, b8 - 2, true) } else { cond(mb, b8 + 2, false) };
            ca + 2 * cb
        };
        let farba = |dva: bool| {
            let cond = |m: Option<usize>| -> usize {
                match m.map(|m| &self.mapa[m]) {
                    None => 0,
                    Some(n) if n.preskoceny => 0,
                    Some(n) if n.druh == DruhMb::Pcm => 1,
                    Some(n) => usize::from(if dva { n.cbp >> 4 == 2 } else { n.cbp >> 4 != 0 }),
                }
            };
            cond(ma) + 2 * cond(mb)
        };
        (jas, [farba(false), farba(true)])
    }

    /// Prírastok kontextu mb_qp_delta a jeho aktualizácia po makrobloku.
    pub(crate) fn qp_delta(&mut self, e: &mut Entropia, qp: &mut i32) -> Vysledok<()> {
        let d = e.qp_delta(self.prir_qp)?;
        self.prir_qp = usize::from(d != 0);
        *qp = (*qp + d + 52) % 52;
        Ok(())
    }

    /// Dostupnosť susedných makroblokov pre vnútrosnímkovú predikciu (constrained_intra_pred_flag, 8.3.1.2).
    fn dostupne_intra(&self, s: [Option<usize>; 4]) -> [bool; 4] {
        s.map(|m| m.is_some_and(|m| !self.pps.obmedzena_intra || self.mapa[m].je_intra()))
    }

    /// Režim vnútrosnímkovej predikcie suseda pre predikciu režimu (8.3.1.1, 8.3.2.1): `None` = nedostupný
    /// alebo medzisnímkový pri constrained_intra_pred (dcPredModePredictedFlag); sused bez režimov NxN má 2.
    fn rezim_suseda(&self, m: Option<usize>, b: usize) -> Option<u8> {
        let n = &self.mapa[m?];
        if self.pps.obmedzena_intra && !n.je_intra() {
            return None;
        }
        Some(if matches!(n.druh, DruhMb::I4x4 | DruhMb::I8x8) { n.rezimy[b] } else { 2 })
    }

    pub(crate) fn intra(&mut self, e: &mut Entropia, a: usize, qp: &mut i32, mb_type: u32) -> Vysledok<()> {
        let s = self.susedia_mb(a);
        let [ma, mb, _, _] = s;
        let mut info = InfoMb { rez: self.index_rezu, qp: *qp, ..InfoMb::default() };
        let (px, py) = ((a % self.sirka_mb()) * 16, (a / self.sirka_mb()) * 16);
        if mb_type == 25 {
            // I_PCM (7.3.5): zarovnanie a surové vzorky
            let v = e.pcm()?;
            let w = self.snimka.sirka;
            for y in 0..16 {
                self.snimka.y[(py + y) * w + px..][..16].copy_from_slice(&v[y * 16..y * 16 + 16]);
            }
            for y in 0..8 {
                let i = (py / 2 + y) * (w / 2) + px / 2;
                self.snimka.cb[i..i + 8].copy_from_slice(&v[256 + y * 8..256 + y * 8 + 8]);
                self.snimka.cr[i..i + 8].copy_from_slice(&v[320 + y * 8..320 + y * 8 + 8]);
            }
            self.prir_qp = 0;
            info.druh = DruhMb::Pcm;
            info.cbp = 0x2f;
            info.cbf = u32::MAX;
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
            if self.pps.transformacia_8x8 {
                let inc = if e.je_cabac() { self.prir_susedia(a, 1, false, |n| n.t8x8) } else { 0 };
                info.t8x8 = e.t8x8(inc)?;
            }
            info.druh = if info.t8x8 { DruhMb::I8x8 } else { DruhMb::I4x4 };
            // mb_pred: Intra4x4PredMode / Intra8x8PredMode (8.3.1.1, 8.3.2.1), režim 8 × 8 v štyroch blokoch 4 × 4
            let (n, krok) = if info.t8x8 { (4, 2) } else { (16, 1) };
            for blk in 0..n {
                let (bx, by) = if info.t8x8 { ((blk % 2) * 2, (blk / 2) * 2) } else { blok_xy(blk) };
                // sused A: pri 8 × 8 z ľavého makrobloku horný pravý 4 × 4 bloku 8 × 8, B: dolný ľavý
                let mod_a = if bx > 0 {
                    Some(info.rezimy[by * 4 + bx - 1])
                } else {
                    self.rezim_suseda(ma, by * 4 + 3)
                };
                let mod_b = if by > 0 {
                    Some(info.rezimy[(by - 1) * 4 + bx])
                } else {
                    self.rezim_suseda(mb, 12 + bx)
                };
                let pred = match (mod_a, mod_b) {
                    (Some(x), Some(y)) => x.min(y),
                    _ => 2,
                };
                let r = match e.intra_rezim()? {
                    None => pred,
                    Some(rem) => {
                        if rem < pred {
                            rem
                        } else {
                            rem + 1
                        }
                    }
                };
                for y in 0..krok {
                    for x in 0..krok {
                        info.rezimy[(by + y) * 4 + bx + x] = r;
                    }
                }
            }
        }
        let inc = if e.je_cabac() {
            self.prir_susedia(a, 1, false, |n| n.je_intra() && n.druh != DruhMb::Pcm && n.rezim_farby != 0)
        } else {
            0
        };
        let rezim_farby = e.rezim_farby(inc)?;
        info.rezim_farby = rezim_farby;
        if !i16 {
            let cbp = {
                let (jas, farba) = self.prir_cbp(a);
                e.cbp(true, jas, farba)?
            };
            cbp_luma = cbp & 15;
            cbp_farby = cbp >> 4;
        }
        info.cbp = cbp_luma | (cbp_farby << 4);
        if i16 || cbp_luma != 0 || cbp_farby != 0 {
            self.qp_delta(e, qp)?;
        } else {
            self.prir_qp = 0;
        }
        info.qp = *qp;
        let z = self.citaj_zvysky(e, &mut info, a, i16, cbp_luma, cbp_farby, *qp)?;
        // rekonštrukcia jasu
        let w = self.snimka.sirka;
        let dostupne = self.dostupne_intra(s);
        let ls4 = &self.kvant.ls4[0];
        if i16 {
            let (hore, vlavo, roh) = self.susedia_jasu(px, py, dostupne);
            let mut p = [0i32; 256];
            let su = Susedia { hore: hore.as_deref(), vlavo: vlavo.as_deref(), roh };
            intra::predikcia_16x16(rezim16, su, 8, &mut p).ok_or_else(|| chyba("Intra_16x16 bez suseda"))?;
            for by in 0..4 {
                for bx in 0..4 {
                    let mut r = z.jas[by * 4 + bx];
                    skaluj_4x4(&mut r, *qp, Some(z.dc16[by * 4 + bx]), ls4);
                    transformuj_4x4(&mut r);
                    for y in 0..4 {
                        for x in 0..4 {
                            let v = p[(by * 4 + y) * 16 + bx * 4 + x] + r[y * 4 + x];
                            self.snimka.y[(py + by * 4 + y) * w + px + bx * 4 + x] = v.clamp(0, 255) as u8;
                        }
                    }
                }
            }
        } else if info.t8x8 {
            for b8 in 0..4 {
                let (x0, y0) = (px + (b8 % 2) * 8, py + (b8 / 2) * 8);
                // dostupnosť: hore, vľavo, roh, hore vpravo (bloky 8 × 8 v poradí 0–3)
                let h = b8 >= 2 || dostupne[1];
                let l = b8 % 2 == 1 || dostupne[0];
                let r = [dostupne[3], dostupne[1], dostupne[0], true][b8];
                let hv = [dostupne[1], dostupne[2], true, false][b8];
                let hore: Option<Vec<i32>> = h.then(|| {
                    (0..16)
                        .map(|i| {
                            let x = if i < 8 || hv { x0 + i } else { x0 + 7 };
                            i32::from(self.snimka.y[(y0 - 1) * w + x])
                        })
                        .collect()
                });
                let vlavo: Option<Vec<i32>> =
                    l.then(|| (0..8).map(|i| i32::from(self.snimka.y[(y0 + i) * w + x0 - 1])).collect());
                let roh = r.then(|| i32::from(self.snimka.y[(y0 - 1) * w + x0 - 1]));
                let su = Susedia { hore: hore.as_deref(), vlavo: vlavo.as_deref(), roh };
                let p = intra::predikcia_8x8(info.rezimy[(b8 / 2) * 8 + (b8 % 2) * 2], su, 8)
                    .ok_or_else(|| chyba("Intra_8x8 bez suseda"))?;
                let mut r = z.jas8[b8];
                skaluj_8x8(&mut r, *qp, &self.kvant.ls8[0]);
                transformuj_8x8(&mut r);
                for y in 0..8 {
                    for x in 0..8 {
                        self.snimka.y[(y0 + y) * w + x0 + x] =
                            (p[y * 8 + x] + r[y * 8 + x]).clamp(0, 255) as u8;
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
                skaluj_4x4(&mut r, *qp, None, ls4);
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
        self.rekonstrukcia_farby(&z, &pf, px, py, *qp, true);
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
    /// condTermFlagN pre coded_block_flag suseda mimo makrobloku (9.3.3.1.1.9): nedostupný = 1 pri vnútrosnímkovom
    /// makrobloku, I_PCM = 1, inak coded_block_flag bloku `f` (None = blok nie je k dispozícii → 0).
    fn cbf_sused(&self, m: Option<usize>, intra: bool, f: impl Fn(&InfoMb) -> Option<bool>) -> usize {
        match m.map(|m| &self.mapa[m]) {
            None => usize::from(intra),
            Some(n) if n.druh == DruhMb::Pcm => 1,
            Some(n) if n.preskoceny => 0,
            Some(n) => usize::from(f(n).unwrap_or(false)),
        }
    }

    /// coded_block_flag bloku jasu 4 × 4 (x, y) makrobloku `n` ako suseda (blok 8 × 8 pri transformácii 8 × 8 = 1).
    fn cbf_jas(n: &InfoMb, x: usize, y: usize) -> Option<bool> {
        (n.cbp & (1 << blok8(y * 4 + x)) != 0).then(|| n.t8x8 || n.cbf & (1 << (y * 4 + x)) != 0)
    }

    /// Prírastok kontextu coded_block_flag bloku jasu (x, y) (kategórie 1, 2).
    fn prir_cbf_jas(&self, info: &InfoMb, ma: Option<usize>, mb: Option<usize>, x: usize, y: usize) -> usize {
        let intra = info.je_intra();
        let a = if x > 0 {
            usize::from(Self::cbf_jas(info, x - 1, y).unwrap_or(false))
        } else {
            self.cbf_sused(ma, intra, |n| Self::cbf_jas(n, 3, y))
        };
        let b = if y > 0 {
            usize::from(Self::cbf_jas(info, x, y - 1).unwrap_or(false))
        } else {
            self.cbf_sused(mb, intra, |n| Self::cbf_jas(n, x, 3))
        };
        a + 2 * b
    }

    /// residual() (7.3.5.3): jas (DC Intra_16x16 a bloky 4 × 4 alebo 8 × 8), DC a AC farby – CAVLC aj CABAC.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn citaj_zvysky(
        &self,
        e: &mut Entropia,
        info: &mut InfoMb,
        a: usize,
        i16: bool,
        cbp_luma: u8,
        cbp_farby: u8,
        qp: i32,
    ) -> Vysledok<Zvysky> {
        let [ma, mb, _, _] = self.susedia_mb(a);
        let cabac = e.je_cabac();
        let intra = info.je_intra();
        let mut z = Zvysky {
            dc16: [0; 16],
            jas: [[0; 16]; 16],
            jas8: [[0; 64]; 4],
            dc_farby: [[0; 4]; 2],
            ac_farby: [[[0; 16]; 4]; 2],
        };
        if i16 {
            let mut k = [0i32; 16];
            let (nc, cbf) = if cabac {
                let f = |n: &InfoMb| (n.druh == DruhMb::I16x16).then_some(n.cbf & (1 << 16) != 0);
                (0, Some(self.cbf_sused(ma, intra, f) + 2 * self.cbf_sused(mb, intra, f)))
            } else {
                (self.nc_jasu(info, ma, mb, 0, 0), None)
            };
            if e.blok(&mut k, 0, 15, 16, nc, 0, cbf)? > 0 {
                info.cbf |= 1 << 16;
            }
            for (i, &v) in k.iter().enumerate() {
                z.dc16[CIK_CAK_4X4[i]] = v;
            }
            dc_jasu(&mut z.dc16, qp, &self.kvant.ls4[0]);
        }
        if cabac && info.t8x8 {
            // CABAC pri transformácii 8 × 8: blok 64 koeficientov bez coded_block_flag (4:2:0)
            for b8 in 0..4 {
                if cbp_luma & (1 << b8) == 0 {
                    continue;
                }
                let mut k = [0i32; 64];
                let pocet = e.blok(&mut k, 0, 63, 64, 0, 5, None)?.min(255) as u8;
                let (x, y) = ((b8 % 2) * 2, (b8 / 2) * 2);
                for i in [y * 4 + x, y * 4 + x + 1, (y + 1) * 4 + x, (y + 1) * 4 + x + 1] {
                    info.pocty[i] = pocet;
                }
                for (i, &v) in k.iter().enumerate() {
                    z.jas8[b8][CIK_CAK_8X8[i]] = v;
                }
            }
        } else {
            for blk in 0..16 {
                let (bx, by) = blok_xy(blk);
                if cbp_luma & (1 << (blk / 4)) == 0 {
                    continue;
                }
                let mut k = [0i32; 16];
                let (nc, cbf) = if cabac {
                    (0, Some(self.prir_cbf_jas(info, ma, mb, bx, by)))
                } else {
                    (self.nc_jasu(info, ma, mb, bx, by), None)
                };
                let pocet = if i16 {
                    e.blok(&mut k, 1, 15, 15, nc, 1, cbf)?
                } else {
                    e.blok(&mut k, 0, 15, 16, nc, 2, cbf)?
                };
                info.pocty[by * 4 + bx] = pocet as u8;
                if pocet > 0 {
                    info.cbf |= 1 << (by * 4 + bx);
                }
                if info.t8x8 {
                    // CAVLC pri transformácii 8 × 8: štyri prekladané bloky 4 × 4 (7.3.5.3.2, lumaLevel8x8[4i + i4x4])
                    let r = &mut z.jas8[blk / 4];
                    for (i, &v) in k.iter().enumerate() {
                        r[CIK_CAK_8X8[4 * i + blk % 4]] = v;
                    }
                } else {
                    let r = &mut z.jas[by * 4 + bx];
                    for (i, &v) in k.iter().enumerate() {
                        r[CIK_CAK_4X4[i]] = v;
                    }
                }
            }
        }
        if cbp_farby & 3 != 0 {
            for (k, d) in z.dc_farby.iter_mut().enumerate() {
                let cbf = cabac.then(|| {
                    let f = |n: &InfoMb| (n.cbp >> 4 != 0).then_some(n.cbf & (1 << (17 + k)) != 0);
                    self.cbf_sused(ma, intra, f) + 2 * self.cbf_sused(mb, intra, f)
                });
                if e.blok(d, 0, 3, 4, -1, 3, cbf)? > 0 {
                    info.cbf |= 1 << (17 + k);
                }
            }
        }
        if cbp_farby & 2 != 0 {
            for k in 0..2 {
                for b in 0..4 {
                    let (bx, by) = (b % 2, b / 2);
                    let bit = |b: usize| 1u32 << (19 + 4 * k + b);
                    let (nc, cbf) = if cabac {
                        let f = |n: &InfoMb, b: usize| (n.cbp >> 4 == 2).then_some(n.cbf & bit(b) != 0);
                        let ca = if bx > 0 {
                            usize::from(info.cbf & bit(b - 1) != 0)
                        } else {
                            self.cbf_sused(ma, intra, |n| f(n, by * 2 + 1))
                        };
                        let cb = if by > 0 {
                            usize::from(info.cbf & bit(b - 2) != 0)
                        } else {
                            self.cbf_sused(mb, intra, |n| f(n, 2 + bx))
                        };
                        (0, Some(ca + 2 * cb))
                    } else {
                        (self.nc_farby(info, ma, mb, k, b), None)
                    };
                    let mut kk = [0i32; 16];
                    let pocet = e.blok(&mut kk, 1, 15, 15, nc, 4, cbf)?;
                    info.pocty_farby[k][b] = pocet as u8;
                    if pocet > 0 {
                        info.cbf |= bit(b);
                    }
                    for (i, &v) in kk.iter().enumerate() {
                        z.ac_farby[k][b][CIK_CAK_4X4[i]] = v;
                    }
                }
            }
        }
        Ok(z)
    }

    /// Farba: DC 2 × 2, škálovanie, transformácia a pripočítanie k predikcii `pf`.
    pub(crate) fn rekonstrukcia_farby(
        &mut self,
        z: &Zvysky,
        pf: &[[i32; 64]; 2],
        px: usize,
        py: usize,
        qp: i32,
        vnutro: bool,
    ) {
        let wc = self.snimka.sirka / 2;
        for (k, pk) in pf.iter().enumerate() {
            let qpc = qp_farby((qp + self.pps.posun_qp_farby[k]).clamp(0, 51));
            // matica Cb/Cr vnútro (1, 2) alebo medzi (4, 5)
            let ls = &self.kvant.ls4[1 + k + if vnutro { 0 } else { 3 }];
            let mut dc = z.dc_farby[k];
            dc_farby(&mut dc, qpc, ls);
            for (b, &dcb) in dc.iter().enumerate() {
                let (bx, by) = (b % 2, b / 2);
                let mut r = z.ac_farby[k][b];
                skaluj_4x4(&mut r, qpc, Some(dcb), ls);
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

//! Dekódovanie makroblokov (7.3.4, 7.3.5) – zatiaľ CAVLC s transformáciou 4 × 4, 8 bitov, 4:2:0: dáta rezu,
//! vnútrosnímkové makrobloky (I_NxN, I_16x16, I_PCM – krok H2a), zvyšky a rekonštrukcia. Medzisnímkové
//! makrobloky rezov P a B sú v module [`crate::pohyb`].

use crate::entropia::Entropia;
use crate::intra::{self, Susedia};
use crate::obraz::ZdielanyObraz;
use crate::transformacia::{
    CIK_CAK_4X4, CIK_CAK_8X8, Kvantovanie, POLE_4X4, POLE_8X8, dc_farby, dc_jasu, qp_farby, skaluj_4x4,
    skaluj_8x8, transformuj_4x4, transformuj_8x8,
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
    /// mb_field_decoding_flag – makroblok poľa v snímke MBAFF
    pub pole: bool,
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
            pole: false,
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
    /// TopFieldOrderCnt, BottomFieldOrderCnt
    pub poc_poli: [i32; 2],
    pub dlhodoby: bool,
    /// pole snímky pri dekódovaní obrazu poľa (None = snímka)
    pub parita: Option<usize>,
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

impl Zvysky {
    /// Bez koeficientov (všetko 0).
    pub(crate) fn nove() -> Zvysky {
        Zvysky {
            dc16: [0; 16],
            jas: [[0; 16]; 16],
            jas8: [[0; 64]; 4],
            dc_farby: [[0; 4]; 2],
            ac_farby: [[[0; 16]; 4]; 2],
        }
    }

    /// Vynuluje všetko, čo mohol zapísať makroblok so vzorom cbp ([`DekoderRezu::citaj_zvysky`] píše len bloky
    /// s nastaveným bitom cbp, DC Intra_16x16 a farbu podľa cbp farby) – pamäť zvyškov sa používa opakovane.
    pub(crate) fn vynuluj(&mut self, i16: bool, cbp_luma: u8, cbp_farby: u8) {
        if i16 {
            self.dc16 = [0; 16];
        }
        for b8 in 0..4 {
            if cbp_luma & (1 << b8) != 0 {
                let (x, y) = ((b8 % 2) * 2, (b8 / 2) * 2);
                for i in [y * 4 + x, y * 4 + x + 1, (y + 1) * 4 + x, (y + 1) * 4 + x + 1] {
                    self.jas[i] = [0; 16];
                }
                self.jas8[b8] = [0; 64];
            }
        }
        if cbp_farby != 0 {
            self.dc_farby = [[0; 4]; 2];
            self.ac_farby = [[[0; 16]; 4]; 2];
        }
    }

    /// Je všetko 0? (kontrola invariantu opakovane používanej pamäte v ladiacom zostavení – `debug_assert!`)
    pub(crate) fn je_nulove(&self) -> bool {
        self.dc16 == [0; 16]
            && self.jas.iter().all(|b| *b == [0; 16])
            && self.jas8.iter().all(|b| *b == [0; 64])
            && self.dc_farby == [[0; 4]; 2]
            && self.ac_farby.iter().flatten().all(|b| *b == [0; 16])
    }
}

/// MBAFF, ľavý sused v stĺpci xN < 0 a riadku 0 ≤ yN < maxH podľa tab. 6-4: z horného makrobloku `m` ľavého páru
/// a príznakov (aktuálny pár snímkový, aktuálny makroblok horný, ľavý pár snímkový) vráti (makroblok, yM).
#[inline]
pub(crate) fn vlavo_tab64(m: usize, w: usize, f: (bool, bool, bool), yn: i32, max: i32) -> (usize, i32) {
    let polovica = yn < max / 2;
    match f {
        (true, true, true) => (m, yn),
        (true, true, false) => (if yn % 2 == 0 { m } else { m + w }, yn >> 1),
        (true, false, true) => (m + w, yn),
        (true, false, false) => (if yn % 2 == 0 { m } else { m + w }, (yn + max) >> 1),
        (false, true, true) => {
            if polovica {
                (m, yn << 1)
            } else {
                (m + w, (yn << 1) - max)
            }
        }
        (false, true, false) => (m, yn),
        (false, false, true) => {
            if polovica {
                (m, (yn << 1) + 1)
            } else {
                (m + w, (yn << 1) + 1 - max)
            }
        }
        (false, false, false) => (m + w, yn),
    }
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
    /// TopFieldOrderCnt, BottomFieldOrderCnt dekódovaného obrazu
    pub poc_poli: [i32; 2],
    /// LevelScale z matíc kvantovania rezu
    pub kvant: &'a Kvantovanie,
    /// (m, n) kontextov CABAC (tab. 9-12 až 9-33), ak sú k dispozícii
    pub cabac_mn: Option<&'a [[(i8, i8); 4]]>,
    /// prírastok kontextu mb_qp_delta z predošlého makrobloku (9.3.3.1.1.5)
    pub(crate) prir_qp: usize,
    /// zverejňovanie hotových pásov počas dekódovania (súbežné dekódovanie obrazov)
    pub zverejnenie: Option<Zverejnenie<'a>>,
    /// MbaffFrameFlag (7-25): adresa `a` v mape je raster miest 16 × 16 – horný makroblok páru v riadku 2·y,
    /// dolný v riadku 2·y + 1 (pri makroblokoch poľa sú to párne a nepárne riadky páru 16 × 32)
    pub(crate) mbaff: bool,
    /// mb_field_decoding_flag aktuálneho páru makroblokov
    pub(crate) pole_mb: bool,
    /// pamäť okolia vnútrosnímkovej predikcie (bez nulovania pri každom makrobloku)
    pub(crate) okolie: Option<Box<Okolie>>,
    /// obraz poľa (field_pic_flag): parita 0 horné, 1 dolné
    pub(crate) pole_obrazu: Option<usize>,
    /// posledný výsledok susedia_mb pri snímke bez MBAFF: (adresa, A, B, C, D) – susedia sú skôr dekódované
    /// makrobloky, počas dekódovania makrobloku sa nemenia
    pub(crate) susedia_pamat: std::cell::Cell<(usize, [Option<usize>; 4])>,
    /// pracovná pamäť makrobloku používaná opakovane ([`crate::pohyb::Pracovne`])
    pub(crate) pracovne: Option<Box<crate::pohyb::Pracovne>>,
}

/// Okolie makrobloku pre vnútrosnímkovú predikciu (8.3.1.2, 8.3.2.2, 8.3.3, 8.3.4): riadok −1 a stĺpec −1
/// zo susedov (6.4.12), vnútro sa dopĺňa počas rekonštrukcie a nakoniec sa makroblok zapíše do snímky.
#[derive(Debug)]
pub(crate) struct Okolie {
    /// jas [y + 1][x + 1], y = −1 … 15, x = −1 … 23
    pub(crate) y: [[i32; 25]; 17],
    /// farba [k][y + 1][x + 1], y = −1 … 7, x = −1 … 7
    pub(crate) c: [[[i32; 9]; 9]; 2],
    /// dostupnosť ľavých vzoriek jasu (bit y) a farby (bit y)
    pub(crate) vlavo: u16,
    pub(crate) vlavo_c: u8,
    /// horný riadok (x = 0 … 15), hore vpravo (x = 16 … 23), roh (−1, −1)
    pub(crate) hore: bool,
    pub(crate) hore_vpravo: bool,
    pub(crate) roh: bool,
}

impl Okolie {
    /// Ľavé vzorky jasu riadkov `y0 … y0 + n − 1` sú dostupné.
    fn vlavo(&self, y0: usize, n: usize) -> bool {
        let m = ((1u32 << n) - 1) << y0;
        u32::from(self.vlavo) & m == m
    }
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

    /// Susedné makrobloky A (vľavo), B (hore), C (hore vpravo), D (hore vľavo) – 6.4.9; pri MBAFF makrobloky
    /// so vzorkami (−1, 0), (0, −1), (16, −1) a (−1, −1) podľa 6.4.11.1 a tab. 6-4.
    pub(crate) fn susedia_mb(&self, a: usize) -> [Option<usize>; 4] {
        if self.mbaff || self.pole_obrazu.is_some() {
            // pri MBAFF závisia susedia aj od druhu páru (pole/snímka) – kľúč pamäte 2 · a + pole; dostupnosť
            // susedov sa počas dekódovania makrobloku nemení (horný makroblok páru je už zapísaný, aj dočasne)
            let kluc = 2 * a + usize::from(self.mapa[a].pole);
            let (pa, ps) = self.susedia_pamat.get();
            if pa == kluc {
                return ps;
            }
            let s = [(-1, 0), (0, -1), (16, -1), (-1, -1)].map(|(x, y)| self.sused(a, x, y, 16).map(|s| s.0));
            self.susedia_pamat.set((kluc, s));
            return s;
        }
        let (pa, ps) = self.susedia_pamat.get();
        if pa == a {
            return ps;
        }
        let w = self.sirka_mb();
        let (x, y) = (a % w, a / w);
        let mb = |dx: isize, dy: isize| {
            let (nx, ny) = (x as isize + dx, y as isize + dy);
            (nx >= 0 && ny >= 0 && (nx as usize) < w).then(|| ny as usize * w + nx as usize)
        };
        let s = [mb(-1, 0), mb(0, -1), mb(1, -1), mb(-1, -1)].map(|m| self.dostupny(m));
        self.susedia_pamat.set((a, s));
        s
    }

    /// Poloha ľavej hornej vzorky jasu makrobloku `a` v snímke a krok riadkov (6.4.1): makroblok poľa v MBAFF
    /// zaberá párne (horný) alebo nepárne (dolný) riadky páru.
    pub(crate) fn poloha(&self, a: usize) -> (usize, usize, usize) {
        let w = self.sirka_mb();
        let (x, r) = (a % w, a / w);
        if self.mapa[a].pole { (x * 16, (r / 2) * 32 + r % 2, 2) } else { (x * 16, r * 16, 1) }
    }

    /// Poloha ľavej hornej vzorky farby 4:2:0 makrobloku `a` a krok riadkov.
    pub(crate) fn poloha_farby(&self, a: usize) -> (usize, usize, usize) {
        let w = self.sirka_mb();
        let (x, r) = (a % w, a / w);
        if self.mapa[a].pole { (x * 8, (r / 2) * 16 + r % 2, 2) } else { (x * 8, r * 8, 1) }
    }

    /// Susedná poloha (xN, yN) voči makrobloku `a` (6.4.12): (makroblok, xW, yW), `max` = 16 pre jas, 8 pre farbu
    /// 4:2:0. Vo vnútri makrobloku vráti `a`; nedostupný sused (iný rez, mimo obrazu, ešte nedekódovaný) = None.
    /// Pri MBAFF podľa tab. 6-4 (makroblok poľa aktuálneho páru je v `mapa[a].pole`).
    pub(crate) fn sused(&self, a: usize, xn: i32, yn: i32, max: i32) -> Option<(usize, usize, usize)> {
        if (0..max).contains(&xn) && (0..max).contains(&yn) {
            return Some((a, xn as usize, yn as usize));
        }
        if yn >= max || (xn >= max && yn >= 0) {
            return None;
        }
        // max je 16 alebo 8 (mocnina 2): zvyšok modulo max bez delenia, aj pre −1
        debug_assert!(max == 16 || max == 8);
        let xw = (xn & (max - 1)) as usize;
        let w = self.sirka_mb();
        let (x, r) = (a % w, a / w);
        if !self.mbaff {
            let dx = if xn < 0 {
                -1
            } else if xn >= max {
                1
            } else {
                0
            };
            let dy = if yn < 0 { -1 } else { 0 };
            // obraz poľa: riadky mapy jednej parity (riadok poľa r/2, parita r%2)
            let (riadok, p, krok) = match self.pole_obrazu {
                Some(p) => (r / 2, p, 2),
                None => (r, 0, 1),
            };
            let (nx, ny) = (x as isize + dx, riadok as isize + dy);
            if nx < 0 || ny < 0 || nx as usize >= w {
                return None;
            }
            let m = self.dostupny(Some((ny as usize * krok + p) * w + nx as usize))?;
            return Some((m, xw, (yn & (max - 1)) as usize));
        }
        // MBAFF: páry A, B, C, D (6.4.10) – index horného makrobloku páru; mbAddrX + 1 = dolný (+ w)
        let (py, horny, snimkovy) = (r / 2, r % 2 == 0, !self.mapa[a].pole);
        let par = |dx: isize, dy: isize| -> Option<usize> {
            let (nx, ny) = (x as isize + dx, py as isize + dy);
            if nx < 0 || ny < 0 || nx as usize >= w {
                return None;
            }
            self.dostupny(Some(2 * ny as usize * w + nx as usize))
        };
        let snim = |m: usize| !self.mapa[m].pole;
        let (mn, ym) = if yn < 0 {
            // riadok nad makroblokom: D (xN < 0), B, C (xN > maxW − 1)
            let dx = if xn < 0 {
                -1
            } else if xn >= max {
                1
            } else {
                0
            };
            match (snimkovy, horny) {
                (true, true) => (par(dx, -1)? + w, yn),
                (true, false) => match dx {
                    0 => (a - w, yn),
                    1 => return None,
                    _ => {
                        let m = par(-1, 0)?;
                        if snim(m) { (m, yn) } else { (m + w, (yn + max) >> 1) }
                    }
                },
                (false, true) => {
                    let m = par(dx, -1)?;
                    if snim(m) { (m + w, 2 * yn) } else { (m, yn) }
                }
                (false, false) => (par(dx, -1)? + w, yn),
            }
        } else {
            // ľavý stĺpec: A
            let m = par(-1, 0)?;
            vlavo_tab64(m, w, (snimkovy, horny, snim(m)), yn, max)
        };
        Some((mn, xw, (ym & (max - 1)) as usize))
    }

    /// MBAFF: ľavý pár makroblokov (6.4.10) pre ľavý stĺpec – horný makroblok ľavého páru a príznaky pre
    /// [`vlavo_tab64`] (aktuálny pár snímkový, aktuálny makroblok horný, ľavý pár snímkový); nedostupný = None.
    pub(crate) fn par_vlavo(&self, a: usize) -> Option<(usize, (bool, bool, bool))> {
        let w = self.sirka_mb();
        let (x, r) = (a % w, a / w);
        if x == 0 {
            return None;
        }
        let m = self.dostupny(Some((r / 2) * 2 * w + x - 1))?;
        Some((m, (!self.mapa[a].pole, r.is_multiple_of(2), !self.mapa[m].pole)))
    }

    /// Ľavý sused v riadku `y` makrobloku (6.4.11.4, 6.4.11.5, 6.4.11.2): (makroblok, riadok yW v ňom);
    /// bez MBAFF je to makroblok A a ten istý riadok.
    #[inline]
    pub(crate) fn vlavo(&self, a: usize, ma: Option<usize>, y: usize, max: i32) -> Option<(usize, usize)> {
        if !self.mbaff {
            return ma.map(|m| (m, y));
        }
        self.sused(a, -1, y as i32, max).map(|(m, _, yw)| (m, yw))
    }

    /// Okolie makrobloku `a` pre vnútrosnímkovú predikciu: vzorky susedov a ich dostupnosť (aj
    /// constrained_intra_pred_flag, 8.3.1.2). Nedostupné časti sa neprepisujú (čítajú sa len dostupné).
    pub(crate) fn napln_okolie(&self, a: usize, o: &mut Okolie) {
        (o.vlavo, o.vlavo_c, o.hore, o.hore_vpravo, o.roh) = (0, 0, false, false, false);
        let s = &*self.snimka;
        let (w, wc) = (s.sirka, s.sirka / 2);
        let intra_ok = |m: usize| !self.pps.obmedzena_intra || self.mapa[m].je_intra();
        let sus = |xn: i32, yn: i32, max: i32| self.sused(a, xn, yn, max).filter(|&(m, ..)| intra_ok(m));
        let roviny = [&s.cb, &s.cr];
        // riadok −1: celý z jedného makrobloku (B, C, D alebo pri MBAFF iného makrobloku podľa tab. 6-4)
        if let Some((m, _, yw)) = sus(0, -1, 16) {
            o.hore = true;
            let (px, py, kr) = self.poloha(m);
            for (d, &v) in o.y[0][1..17].iter_mut().zip(&s.y[(py + yw * kr) * w + px..][..16]) {
                *d = i32::from(v);
            }
            let ywc = self.sused(a, 0, -1, 8).map_or(7, |t| t.2);
            let (cx, cy, krc) = self.poloha_farby(m);
            for (k, p) in roviny.iter().enumerate() {
                for (d, &v) in o.c[k][0][1..9].iter_mut().zip(&p[(cy + ywc * krc) * wc + cx..][..8]) {
                    *d = i32::from(v);
                }
            }
        }
        if let Some((m, _, yw)) = sus(16, -1, 16) {
            o.hore_vpravo = true;
            let (px, py, kr) = self.poloha(m);
            for (d, &v) in o.y[0][17..25].iter_mut().zip(&s.y[(py + yw * kr) * w + px..][..8]) {
                *d = i32::from(v);
            }
        }
        if let Some((m, xw, yw)) = sus(-1, -1, 16) {
            o.roh = true;
            let (px, py, kr) = self.poloha(m);
            o.y[0][0] = i32::from(s.y[(py + yw * kr) * w + px + xw]);
            let (_, xwc, ywc) = self.sused(a, -1, -1, 8).unwrap_or((m, 7, 7));
            let (cx, cy, krc) = self.poloha_farby(m);
            for (k, p) in roviny.iter().enumerate() {
                o.c[k][0][0] = i32::from(p[(cy + ywc * krc) * wc + cx + xwc]);
            }
        }
        // ľavý stĺpec: bez MBAFF celý z makrobloku A, pri MBAFF po riadkoch (A alebo A + 1, tab. 6-4)
        if !self.mbaff {
            if let Some((m, xw, _)) = sus(-1, 0, 16) {
                (o.vlavo, o.vlavo_c) = (0xffff, 0xff);
                let (px, py, kr) = self.poloha(m);
                for y in 0..16 {
                    o.y[y + 1][0] = i32::from(s.y[(py + y * kr) * w + px + xw]);
                }
                let (cx, cy, kr) = self.poloha_farby(m);
                for (k, p) in roviny.iter().enumerate() {
                    for y in 0..8 {
                        o.c[k][y + 1][0] = i32::from(p[(cy + y * kr) * wc + cx + 7]);
                    }
                }
            }
            return;
        }
        // ľavý pár raz, riadky podľa tab. 6-4 (ako `sused` s xN = −1)
        let Some((m0, f)) = self.par_vlavo(a) else { return };
        let wm = self.sirka_mb();
        for y in 0..16 {
            let (m, yw) = vlavo_tab64(m0, wm, f, y as i32, 16);
            if intra_ok(m) {
                o.vlavo |= 1 << y;
                let (px, py, kr) = self.poloha(m);
                o.y[y + 1][0] = i32::from(s.y[(py + yw as usize * kr) * w + px + 15]);
            }
        }
        for y in 0..8 {
            let (m, yw) = vlavo_tab64(m0, wm, f, y as i32, 8);
            if intra_ok(m) {
                o.vlavo_c |= 1 << y;
                let (cx, cy, kr) = self.poloha_farby(m);
                for (k, p) in roviny.iter().enumerate() {
                    o.c[k][y + 1][0] = i32::from(p[(cy + yw as usize * kr) * wc + cx + 7]);
                }
            }
        }
    }

    /// Zápis vnútra okolia (makroblok 16 × 16 a farba 8 × 8) do snímky.
    pub(crate) fn zapis_okolie(&mut self, a: usize, o: &Okolie) {
        let (px, py, kr) = self.poloha(a);
        let (cx, cy, krc) = self.poloha_farby(a);
        let s = &mut *self.snimka;
        let (w, wc) = (s.sirka, s.sirka / 2);
        for y in 0..16 {
            let d = &mut s.y[(py + y * kr) * w + px..][..16];
            for (d, &v) in d.iter_mut().zip(&o.y[y + 1][1..17]) {
                *d = v as u8;
            }
        }
        for (k, p) in [&mut s.cb, &mut s.cr].into_iter().enumerate() {
            for y in 0..8 {
                let d = &mut p[(cy + y * krc) * wc + cx..][..8];
                for (d, &v) in d.iter_mut().zip(&o.c[k][y + 1][1..9]) {
                    *d = v as u8;
                }
            }
        }
    }

    pub fn dekoduj(&mut self, data: &[u8]) -> Vysledok<()> {
        if !matches!(self.rez.typ, TypRezu::I | TypRezu::P | TypRezu::B) {
            return Err(chyba("zatiaľ len rezy I, P a B"));
        }
        if self.sps.bity_jasu != 8 || self.sps.bity_farby != 8 || self.sps.typ_farby() != 1 {
            return Err(chyba("zatiaľ len 8 bitov, 4:2:0"));
        }
        // MbaffFrameFlag (7-25); obraz poľa: všetky makrobloky sú makrobloky poľa jednej parity
        self.mbaff = self.sps.mbaff && !self.rez.pole;
        self.pole_obrazu = self.rez.pole.then_some(usize::from(self.rez.spodne_pole));
        self.pole_mb = self.pole_obrazu.is_some();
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
        if self.mbaff {
            return self.dekoduj_mbaff(&mut e);
        }
        e.nastav_pole(self.pole_mb);
        // obraz poľa: adresy makroblokov v poli (polovica snímky), v mape riadky jednej parity
        let pocet = if self.pole_obrazu.is_some() { self.mapa.len() / 2 } else { self.mapa.len() };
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
                    let a = self.adresa_mapy(adresa);
                    // poloha makrobloku poľa (poloha(a)) sa číta z mapy už počas dekódovania
                    self.mapa[a].pole = self.pole_mb;
                    self.preskoceny(a, qp)?;
                    self.po_mb(a);
                    adresa += 1;
                }
                if beh > 0 && !c.dalsie_data() {
                    return Ok(());
                }
            }
            if adresa >= pocet {
                return Err(chyba("makroblok mimo obrazu"));
            }
            let a = self.adresa_mapy(adresa);
            self.mapa[a].pole = self.pole_mb;
            if p && e.je_cabac() && {
                let inc = self.susedia_mb(a)[..2]
                    .iter()
                    .filter(|m| m.is_some_and(|m| !self.mapa[m].preskoceny))
                    .count();
                e.preskocenie(self.rez.typ == TypRezu::B, inc)
            } {
                self.preskoceny(a, qp)?;
                self.prir_qp = 0;
            } else {
                self.makroblok(&mut e, a, &mut qp)?;
            }
            self.po_mb(a);
            e.skontroluj()?;
            if e.koniec_rezu() {
                return Ok(());
            }
            adresa += 1;
        }
    }

    /// Adresa makrobloku v obraze → index v mape: pri obraze poľa riadok poľa `r` je riadok mapy 2 · r + parita.
    #[inline]
    fn adresa_mapy(&self, k: usize) -> usize {
        match self.pole_obrazu {
            None => k,
            Some(p) => {
                let w = self.sirka_mb();
                (2 * (k / w) + p) * w + k % w
            }
        }
    }

    /// Adresa makrobloku CurrMbAddr snímky MBAFF (páry v rastri, horný a dolný) → index v mape.
    fn adresa_mbaff(&self, n: usize) -> usize {
        let w = self.sirka_mb();
        let par = n / 2;
        ((par / w) * 2 + n % 2) * w + par % w
    }

    /// Prírastok kontextu mb_field_decoding_flag (9.3.3.1.1.2): ľavý a horný pár (6.4.10) sú páry polí.
    fn prir_pole(&self, a: usize) -> usize {
        let w = self.sirka_mb();
        let (x, py) = (a % w, a / w / 2);
        let pole = |m: Option<usize>| usize::from(self.dostupny(m).is_some_and(|m| self.mapa[m].pole));
        pole((x > 0).then(|| 2 * py * w + x - 1)) + pole((py > 0).then(|| 2 * (py - 1) * w + x))
    }

    /// Odvodený mb_field_decoding_flag páru bez príznaku (7.4.4): ľavý pár v tom istom reze, inak horný, inak snímka.
    fn odvod_pole(&self, a: usize) -> bool {
        let w = self.sirka_mb();
        let (x, py) = (a % w, a / w / 2);
        let par = |m: Option<usize>| self.dostupny(m).map(|m| self.mapa[m].pole);
        par((x > 0).then(|| 2 * py * w + x - 1))
            .or_else(|| par((py > 0).then(|| 2 * (py - 1) * w + x)))
            .unwrap_or(false)
    }

    /// Nastaví mb_field_decoding_flag aktuálneho páru (aj v mape oboch makroblokov a pre kontexty CABAC).
    fn nastav_pole_paru(&mut self, e: &mut Entropia, a: usize, pole: bool) {
        let w = self.sirka_mb();
        let horny = a - (a / w % 2) * w;
        self.pole_mb = pole;
        self.mapa[horny].pole = pole;
        self.mapa[horny + w].pole = pole;
        e.nastav_pole(pole);
    }

    /// Dáta rezu snímky MBAFF (7.3.4): páry makroblokov, mb_field_decoding_flag pri hornom makrobloku páru alebo
    /// pri dolnom, ak bol horný preskočený; pár bez príznaku podľa susedov (7.4.4). Preskočený horný makroblok sa
    /// rekonštruuje až keď je známy príznak páru (pohyb P_Skip a B_Skip závisí od poľa/snímky).
    fn dekoduj_mbaff(&mut self, e: &mut Entropia) -> Vysledok<()> {
        let pocet = self.mapa.len();
        let mut n = 2 * self.rez.prvy_mb as usize;
        let mut qp = self.rez.qp;
        let p = self.rez.typ != TypRezu::I;
        self.prir_qp = 0;
        // preskočený horný makroblok čakajúci na príznak páru; vopred dekódovaný mb_skip_flag dolného (CABAC)
        let mut cakajuci: Option<usize> = None;
        let mut skip_dolny: Option<bool> = None;
        let (mut beh, mut citat_beh) = (0usize, true);
        loop {
            if n >= pocet {
                return Err(chyba("makroblok mimo obrazu"));
            }
            let a = self.adresa_mbaff(n);
            let horny = n.is_multiple_of(2);
            if horny {
                // pred príznakom páru platí odvodená hodnota (aj pre kontexty mb_skip_flag – 9.3.3.1.1.1)
                let pole = self.odvod_pole(a);
                self.nastav_pole_paru(e, a, pole);
            }
            // mb_skip_run (CAVLC) alebo mb_skip_flag (CABAC)
            let mut preskoceny = false;
            if p {
                if !e.je_cabac() {
                    // mb_skip_run sa číta pred každým makroblokom s dátami (a na začiatku rezu)
                    if citat_beh {
                        let Entropia::Cavlc(c) = &mut *e else { unreachable!() };
                        beh = c.ue_najviac(pocet as u32, "mb_skip_run")? as usize;
                        citat_beh = false;
                    }
                    if beh > 0 {
                        preskoceny = true;
                        beh -= 1;
                    } else {
                        citat_beh = true;
                    }
                } else if let Some(sk) = skip_dolny.take() {
                    preskoceny = sk;
                } else {
                    let inc = self.susedia_mb(a)[..2]
                        .iter()
                        .filter(|m| m.is_some_and(|m| !self.mapa[m].preskoceny))
                        .count();
                    preskoceny = e.preskocenie(self.rez.typ == TypRezu::B, inc);
                }
            }
            if preskoceny {
                self.prir_qp = 0;
                if horny {
                    cakajuci = Some(a);
                    if e.je_cabac() {
                        // mb_skip_flag dolného makrobloku hneď (s odvodeným príznakom páru), pri dátach aj jeho príznak;
                        // horný makroblok je pre kontext dolného (mbAddrB = CurrMbAddr − 1) už preskočený
                        self.mapa[a] = InfoMb {
                            rez: self.index_rezu,
                            druh: DruhMb::Inter,
                            preskoceny: true,
                            pole: self.pole_mb,
                            ..InfoMb::default()
                        };
                        let d = a + self.sirka_mb();
                        let inc = self.susedia_mb(d)[..2]
                            .iter()
                            .filter(|m| m.is_some_and(|m| !self.mapa[m].preskoceny))
                            .count();
                        let sk = e.preskocenie(self.rez.typ == TypRezu::B, inc);
                        skip_dolny = Some(sk);
                        if !sk {
                            let pole = e.pole_mb(self.prir_pole(a))?;
                            self.nastav_pole_paru(e, a, pole);
                        }
                        let h = cakajuci.take().expect("čakajúci horný makroblok");
                        self.preskoceny(h, qp)?;
                        self.po_mb(h);
                    }
                } else {
                    if let Some(h) = cakajuci.take() {
                        // celý pár preskočený: odvodený príznak (už nastavený)
                        self.preskoceny(h, qp)?;
                        self.po_mb(h);
                    }
                    self.preskoceny(a, qp)?;
                    self.po_mb(a);
                }
            } else {
                if horny || cakajuci.is_some() {
                    let inc = if e.je_cabac() { self.prir_pole(a) } else { 0 };
                    let pole = e.pole_mb(inc)?;
                    self.nastav_pole_paru(e, a, pole);
                }
                if let Some(h) = cakajuci.take() {
                    self.preskoceny(h, qp)?;
                    self.po_mb(h);
                }
                self.makroblok(e, a, &mut qp)?;
                self.po_mb(a);
            }
            e.skontroluj()?;
            // koniec rezu: CAVLC po behu preskočených alebo po makrobloku s dátami, CABAC len po dolnom makrobloku
            let koniec = if e.je_cabac() { !horny && e.koniec_rezu() } else { beh == 0 && e.koniec_rezu() };
            if koniec {
                if horny || cakajuci.is_some() {
                    return Err(chyba("rez MBAFF končí v polovici páru makroblokov"));
                }
                return Ok(());
            }
            n += 1;
        }
    }

    /// Po makrobloku: pri konci riadku `r` sa odblokujú riadky pred ním (riadok `r − 1` až teraz – vnútrosnímková
    /// predikcia riadku `r` potrebovala neodblokované vzorky) a zverejní sa pás `r − 2`, ktorý je už konečný.
    /// Pri MBAFF až po dolnom riadku páru: riadok párov `q − 1` sa odblokuje po dekódovaní riadku párov `q`.
    fn po_mb(&mut self, a: usize) {
        let w = self.sirka_mb();
        let mbaff = self.mbaff;
        if !(a + 1).is_multiple_of(w) || (mbaff && (a / w).is_multiple_of(2)) {
            return;
        }
        let DekoderRezu { snimka, mapa, zverejnenie, .. } = self;
        let Some(z) = zverejnenie.as_mut() else { return };
        if !z.stav.suvisle {
            return;
        }
        let r = a / w;
        let od = if mbaff { r - 1 } else { r };
        if mapa[od * w..(r + 1) * w].iter().any(|m| m.rez == u32::MAX) {
            z.stav.suvisle = false;
            return;
        }
        // MBAFF: odblokovanie párneho riadku k spracuje celý riadok párov k / 2 (nepárny nič nerobí)
        while z.stav.odblokovane < od {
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
        // ľavé bloky 8 × 8 (6.4.11.2): makroblok a index bloku 8 × 8 v ňom pre riadky 0 a 8
        let la = [0, 8].map(|y| self.vlavo(a, ma, y, 16).map(|(m, yw)| (m, (yw / 8) * 2 + 1)));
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
            let ca = if x == 1 {
                cond(None, b8 - 1, true)
            } else {
                let l = la[y];
                cond(l.map(|l| l.0), l.map_or(0, |l| l.1), false)
            };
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
        let [ma, mb, _, _] = self.susedia_mb(a);
        let mut info = InfoMb { rez: self.index_rezu, qp: *qp, pole: self.pole_mb, ..InfoMb::default() };
        if mb_type == 25 {
            // I_PCM (7.3.5): zarovnanie a surové vzorky
            let v = e.pcm()?;
            let (px, py, kr) = self.poloha(a);
            let (cx, cy, krc) = self.poloha_farby(a);
            let w = self.snimka.sirka;
            for y in 0..16 {
                self.snimka.y[(py + y * kr) * w + px..][..16].copy_from_slice(&v[y * 16..y * 16 + 16]);
            }
            for y in 0..8 {
                let i = (cy + y * krc) * (w / 2) + cx;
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
                // sused A: blok 4 × 4 ľavého makrobloku v riadku yW / 4 (6.4.11.4), pri 8 × 8 horný pravý blok 4 × 4
                // bloku 8 × 8 v riadku yW / 8 (6.4.11.2); sused B: dolný riadok horného makrobloku
                let mod_a = if bx > 0 {
                    Some(info.rezimy[by * 4 + bx - 1])
                } else {
                    self.vlavo(a, ma, by * 4, 16).and_then(|(m, yw)| {
                        // 8 × 8: blok 4 × 4 n = 1 bloku 8 × 8 suseda (horný pravý); pri MBAFF, snímkovom
                        // makrobloku, poľovom susedovi a bloku 8 × 8 č. 2 n = 3 (dolný pravý) – 8.3.2.1
                        let b = if !info.t8x8 {
                            (yw / 4) * 4 + 3
                        } else if self.mbaff && !info.pole && self.mapa[m].pole && by == 2 {
                            (yw / 8) * 8 + 7
                        } else {
                            (yw / 8) * 8 + 3
                        };
                        self.rezim_suseda(Some(m), b)
                    })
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
        // zvyšky do opakovane používanej pamäte (mimo zapísaných blokov vždy 0)
        let mut prac = self.pracovne.take().unwrap_or_else(crate::pohyb::Pracovne::nove);
        debug_assert!(prac.z.je_nulove());
        let z = &mut prac.z;
        self.citaj_zvysky(e, &mut info, a, i16, cbp_luma, cbp_farby, *qp, z)?;
        // rekonštrukcia jasu do okolia (riadok a stĺpec −1 zo susedov); pamäť okolia sa používa opakovane
        let mut o = self.okolie.take().unwrap_or_else(|| {
            Box::new(Okolie {
                y: [[0; 25]; 17],
                c: [[[0; 9]; 9]; 2],
                vlavo: 0,
                vlavo_c: 0,
                hore: false,
                hore_vpravo: false,
                roh: false,
            })
        });
        self.napln_okolie(a, &mut o);
        let ls4 = &self.kvant.ls4[0];
        if i16 {
            let hore: Option<[i32; 16]> = o.hore.then(|| std::array::from_fn(|i| o.y[0][1 + i]));
            let vlavo: Option<[i32; 16]> = o.vlavo(0, 16).then(|| std::array::from_fn(|i| o.y[1 + i][0]));
            let su = Susedia {
                hore: hore.as_ref().map(|v| &v[..]),
                vlavo: vlavo.as_ref().map(|v| &v[..]),
                roh: o.roh.then_some(o.y[0][0]),
            };
            let mut p = [0i32; 256];
            intra::predikcia_16x16(rezim16, su, 8, &mut p).ok_or_else(|| chyba("Intra_16x16 bez suseda"))?;
            for by in 0..4 {
                for bx in 0..4 {
                    let mut r = z.jas[by * 4 + bx];
                    skaluj_4x4(&mut r, *qp, Some(z.dc16[by * 4 + bx]), ls4);
                    transformuj_4x4(&mut r);
                    for y in 0..4 {
                        for x in 0..4 {
                            let v = p[(by * 4 + y) * 16 + bx * 4 + x] + r[y * 4 + x];
                            o.y[by * 4 + y + 1][bx * 4 + x + 1] = v.clamp(0, 255);
                        }
                    }
                }
            }
        } else if info.t8x8 {
            for b8 in 0..4 {
                let (x0, y0) = ((b8 % 2) * 8, (b8 / 2) * 8);
                // dostupnosť: hore, vľavo, roh, hore vpravo (bloky 8 × 8 v poradí 0–3)
                let h = b8 >= 2 || o.hore;
                let l = b8 % 2 == 1 || o.vlavo(y0, 8);
                let r = [o.roh, o.hore, o.vlavo(7, 1), true][b8];
                let hv = [o.hore, o.hore_vpravo, true, false][b8];
                let hore: Option<[i32; 16]> = h
                    .then(|| std::array::from_fn(|i| o.y[y0][if i < 8 || hv { x0 + i } else { x0 + 7 } + 1]));
                let vlavo: Option<[i32; 8]> = l.then(|| std::array::from_fn(|i| o.y[y0 + 1 + i][x0]));
                let su = Susedia {
                    hore: hore.as_ref().map(|v| &v[..]),
                    vlavo: vlavo.as_ref().map(|v| &v[..]),
                    roh: r.then_some(o.y[y0][x0]),
                };
                let p = intra::predikcia_8x8(info.rezimy[(b8 / 2) * 8 + (b8 % 2) * 2], su, 8)
                    .ok_or_else(|| chyba("Intra_8x8 bez suseda"))?;
                let mut r = z.jas8[b8];
                // blok bez koeficientov: zvyšok je nulový
                if r.iter().any(|&v| v != 0) {
                    skaluj_8x8(&mut r, *qp, &self.kvant.ls8[0]);
                    transformuj_8x8(&mut r);
                }
                for y in 0..8 {
                    for x in 0..8 {
                        o.y[y0 + y + 1][x0 + x + 1] = (p[y * 8 + x] + r[y * 8 + x]).clamp(0, 255);
                    }
                }
            }
        } else {
            for blk in 0..16 {
                let (bx, by) = blok_xy(blk);
                let (x0, y0) = (bx * 4, by * 4);
                // hore vpravo: vnútri makrobloku len už dekódovaný blok, na pravom okraji riadka blokov nie
                let hv = if by > 0 {
                    bx < 3 && {
                        let (nbx, nby) = (bx + 1, by - 1);
                        (0..16).position(|b| blok_xy(b) == (nbx, nby)).is_some_and(|b| b < blk)
                    }
                } else if bx < 3 {
                    o.hore
                } else {
                    o.hore_vpravo
                };
                let h = by > 0 || o.hore;
                let l = bx > 0 || o.vlavo(y0, 4);
                let r = match (bx > 0, by > 0) {
                    (true, true) => true,
                    (false, true) => o.vlavo(y0 - 1, 1),
                    (true, false) => o.hore,
                    (false, false) => o.roh,
                };
                let hore: Option<[i32; 8]> = h
                    .then(|| std::array::from_fn(|i| o.y[y0][if i < 4 || hv { x0 + i } else { x0 + 3 } + 1]));
                let vlavo: Option<[i32; 4]> = l.then(|| std::array::from_fn(|i| o.y[y0 + 1 + i][x0]));
                let su = Susedia {
                    hore: hore.as_ref().map(|v| &v[..]),
                    vlavo: vlavo.as_ref().map(|v| &v[..]),
                    roh: r.then_some(o.y[y0][x0]),
                };
                let p = intra::predikcia_4x4(info.rezimy[by * 4 + bx], su, 8)
                    .ok_or_else(|| chyba("Intra_4x4 bez suseda"))?;
                let mut r = z.jas[by * 4 + bx];
                if r.iter().any(|&v| v != 0) {
                    skaluj_4x4(&mut r, *qp, None, ls4);
                    transformuj_4x4(&mut r);
                }
                for y in 0..4 {
                    for x in 0..4 {
                        o.y[y0 + y + 1][x0 + x + 1] = (p[y * 4 + x] + r[y * 4 + x]).clamp(0, 255);
                    }
                }
            }
        }
        // farba (pri MBAFF a constrained_intra_pred môže byť ľavý stĺpec dostupný len čiastočne: DC po
        // polovicách 4 riadkov, ostatné režimy potrebujú celý stĺpec)
        let mut pf = [[0i32; 64]; 2];
        for (k, p) in pf.iter_mut().enumerate() {
            let hore: Option<[i32; 8]> = o.hore.then(|| std::array::from_fn(|i| o.c[k][0][1 + i]));
            let stlpec: [i32; 8] = std::array::from_fn(|i| o.c[k][1 + i][0]);
            if rezim_farby == 0 {
                let pol = |h: usize| ((o.vlavo_c >> (4 * h)) & 0xf == 0xf).then(|| &stlpec[4 * h..4 * h + 4]);
                intra::dc_farby(hore.as_ref().map(|v| &v[..]), [pol(0), pol(1)], 8, p);
                continue;
            }
            let su = Susedia {
                hore: hore.as_ref().map(|v| &v[..]),
                vlavo: (o.vlavo_c == 0xff).then_some(&stlpec[..]),
                roh: o.roh.then_some(o.c[k][0][0]),
            };
            intra::predikcia_farby(rezim_farby, su, 8, p)
                .ok_or_else(|| chyba("predikcia farby bez suseda"))?;
        }
        self.rekonstrukcia_farby(z, &mut pf, *qp, true);
        z.vynuluj(i16, cbp_luma, cbp_farby);
        self.pracovne = Some(prac);
        for (k, p) in pf.iter().enumerate() {
            for y in 0..8 {
                o.c[k][y + 1][1..9].copy_from_slice(&p[y * 8..y * 8 + 8]);
            }
        }
        self.zapis_okolie(a, &o);
        self.okolie = Some(o);
        self.mapa[a] = info;
        Ok(())
    }

    /// Kontext nC bloku jasu (9.2.1).
    #[allow(clippy::too_many_arguments)]
    fn nc_jasu(
        &self,
        info: &InfoMb,
        a: usize,
        ma: Option<usize>,
        mb: Option<usize>,
        bx: usize,
        by: usize,
    ) -> i32 {
        let na = if bx > 0 {
            Some(info.pocty[by * 4 + bx - 1])
        } else {
            self.vlavo(a, ma, by * 4, 16).map(|(m, yw)| self.mapa[m].pocty[(yw / 4) * 4 + 3])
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
    #[allow(clippy::too_many_arguments)]
    fn nc_farby(
        &self,
        info: &InfoMb,
        a: usize,
        ma: Option<usize>,
        mb: Option<usize>,
        k: usize,
        b: usize,
    ) -> i32 {
        let (bx, by) = (b % 2, b / 2);
        let na = if bx > 0 {
            Some(info.pocty_farby[k][b - 1])
        } else {
            self.vlavo(a, ma, by * 4, 8).map(|(m, yw)| self.mapa[m].pocty_farby[k][(yw / 4) * 2 + 1])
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
    #[allow(clippy::too_many_arguments)]
    fn prir_cbf_jas(
        &self,
        info: &InfoMb,
        adr: usize,
        ma: Option<usize>,
        mb: Option<usize>,
        x: usize,
        y: usize,
    ) -> usize {
        let intra = info.je_intra();
        let a = if x > 0 {
            usize::from(Self::cbf_jas(info, x - 1, y).unwrap_or(false))
        } else {
            let l = self.vlavo(adr, ma, y * 4, 16);
            let r = l.map_or(0, |l| l.1 / 4);
            self.cbf_sused(l.map(|l| l.0), intra, |n| Self::cbf_jas(n, 3, r))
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
        z: &mut Zvysky,
    ) -> Vysledok<()> {
        let [ma, mb, _, _] = self.susedia_mb(a);
        let cabac = e.je_cabac();
        let intra = info.je_intra();
        // makroblok poľa: skenovanie poľa (8.5.6, 8.5.7)
        let (sken4, sken8) = if info.pole { (&POLE_4X4, &POLE_8X8) } else { (&CIK_CAK_4X4, &CIK_CAK_8X8) };
        if i16 {
            let mut k = [0i32; 16];
            let (nc, cbf) = if cabac {
                let f = |n: &InfoMb| (n.druh == DruhMb::I16x16).then_some(n.cbf & (1 << 16) != 0);
                (0, Some(self.cbf_sused(ma, intra, f) + 2 * self.cbf_sused(mb, intra, f)))
            } else {
                (self.nc_jasu(info, a, ma, mb, 0, 0), None)
            };
            if e.blok(&mut k, 0, 15, 16, nc, 0, cbf)? > 0 {
                info.cbf |= 1 << 16;
            }
            for (i, &v) in k.iter().enumerate() {
                z.dc16[sken4[i]] = v;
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
                    z.jas8[b8][sken8[i]] = v;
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
                    (0, Some(self.prir_cbf_jas(info, a, ma, mb, bx, by)))
                } else {
                    (self.nc_jasu(info, a, ma, mb, bx, by), None)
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
                        r[sken8[4 * i + blk % 4]] = v;
                    }
                } else {
                    let r = &mut z.jas[by * 4 + bx];
                    for (i, &v) in k.iter().enumerate() {
                        r[sken4[i]] = v;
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
                            let l = self.vlavo(a, ma, by * 4, 8);
                            let r = l.map_or(0, |l| l.1 / 4);
                            self.cbf_sused(l.map(|l| l.0), intra, |n| f(n, r * 2 + 1))
                        };
                        let cb = if by > 0 {
                            usize::from(info.cbf & bit(b - 2) != 0)
                        } else {
                            self.cbf_sused(mb, intra, |n| f(n, 2 + bx))
                        };
                        (0, Some(ca + 2 * cb))
                    } else {
                        (self.nc_farby(info, a, ma, mb, k, b), None)
                    };
                    let mut kk = [0i32; 16];
                    let pocet = e.blok(&mut kk, 1, 15, 15, nc, 4, cbf)?;
                    info.pocty_farby[k][b] = pocet as u8;
                    if pocet > 0 {
                        info.cbf |= bit(b);
                    }
                    for (i, &v) in kk.iter().enumerate() {
                        z.ac_farby[k][b][sken4[i]] = v;
                    }
                }
            }
        }
        Ok(())
    }

    /// Farba: DC 2 × 2, škálovanie, transformácia a pripočítanie k predikcii `pf` (výsledok v `pf`, 0 … 255).
    pub(crate) fn rekonstrukcia_farby(&self, z: &Zvysky, pf: &mut [[i32; 64]; 2], qp: i32, vnutro: bool) {
        for (k, pk) in pf.iter_mut().enumerate() {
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
                        let i = (by * 4 + y) * 8 + bx * 4 + x;
                        pk[i] = (pk[i] + r[y * 4 + x]).clamp(0, 255);
                    }
                }
            }
        }
    }

    /// Zápis farby makrobloku `a` (8 × 8 vzoriek Cb a Cr v rozsahu 0 … 255) do snímky.
    pub(crate) fn zapis_farby(&mut self, a: usize, pf: &[[i32; 64]; 2]) {
        let (cx, cy, kr) = self.poloha_farby(a);
        let wc = self.snimka.sirka / 2;
        let s = &mut *self.snimka;
        for (k, p) in [&mut s.cb, &mut s.cr].into_iter().enumerate() {
            for y in 0..8 {
                for (d, &v) in p[(cy + y * kr) * wc + cx..][..8].iter_mut().zip(&pf[k][y * 8..y * 8 + 8]) {
                    *d = v as u8;
                }
            }
        }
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

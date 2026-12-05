//! Spoločné údaje pre filtre v slučke (odblokovací filter a adaptívny posun vzoriek) – vyplní ich dekodér počas
//! dekódovania obrazu, filtre ich len čítajú.
//!
//! ROZHRANIE (pevné): [`PohybBloku`], [`RezFiltra`], [`InfoObrazu`], [`MapyFiltra`].

use crate::pohyb::PohybPu;

/// Pohyb bloku 4×4 jasu pre odblokovací filter (8.7.2.4): vektory a identita referenčných obrazov.
/// `obraz[i]` = číslo referenčného obrazu použitého zo zoznamu L`i` v rámci jedného obrazu (rovnaké číslo ⇔ ten
/// istý obraz vo všetkých rezoch), [`PohybBloku::BEZ`] = zoznam sa nepoužíva. Neukladá sa – filter ho skladá
/// z mapy pohybu ([`PohybPu`], tá istá ako pre predikciu vektorov) a tabuľky čísel obrazov rezu
/// ([`RezFiltra::cisla`]); do 5. 12. bola pre filter druhá mapa (24 B, neskôr 10 B na blok 4 × 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PohybBloku {
    pub mv: [[i16; 2]; 2],
    pub obraz: [u8; 2],
}

impl PohybBloku {
    /// Zoznam sa nepoužíva.
    pub const BEZ: u8 = u8::MAX;

    /// Pohyb bloku z pohybu PU a čísel referenčných obrazov jeho rezu.
    #[inline]
    pub fn z(p: &PohybPu, rez: &RezFiltra) -> PohybBloku {
        let cislo = |lx: usize| {
            if p.ref_idx[lx] >= 0 { rez.cisla[lx][p.ref_idx[lx] as usize & 15] } else { PohybBloku::BEZ }
        };
        PohybBloku { mv: p.mv, obraz: [cislo(0), cislo(1)] }
    }
}

impl Default for PohybBloku {
    fn default() -> PohybBloku {
        PohybBloku { mv: [[0; 2]; 2], obraz: [PohybBloku::BEZ; 2] }
    }
}

/// Údaje rezu (slice) potrebné pre filtre.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RezFiltra {
    /// SliceAddrRs – adresa prvého CTB rezu (nezávislého segmentu)
    pub adresa: u32,
    /// slice_loop_filter_across_slices_enabled_flag
    pub cez_rezy: bool,
    /// slice_beta_offset_div2
    pub beta_div2: i8,
    /// slice_tc_offset_div2
    pub tc_div2: i8,
    /// číslo referenčného obrazu (spoločné pre rezy obrazu) pre RefPicList0/1[refIdx] – identita obrazov pre
    /// silu hrany (8.7.2.4)
    pub cisla: [[u8; 16]; 2],
}

/// Geometria obrazu, rezy a dlaždice po CTB.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InfoObrazu {
    /// rozmery obrazu v jase (pic_width/height_in_luma_samples)
    pub sirka: usize,
    pub vyska: usize,
    /// CtbLog2SizeY
    pub log2_ctb: u32,
    pub sirka_ctb: usize,
    pub vyska_ctb: usize,
    /// index do `rezy` pre každý CTB (raster, index `ry * sirka_ctb + rx`)
    pub ctb_rez: Vec<u16>,
    /// TileId každého CTB (raster)
    pub ctb_dlazdica: Vec<u16>,
    /// CtbAddrRsToTs – poradie CTB v dekódovaní (raster → poradie v dlaždiciach)
    pub ctb_ts: Vec<u32>,
    /// loop_filter_across_tiles_enabled_flag
    pub cez_dlazdice: bool,
    pub rezy: Vec<RezFiltra>,
    /// pps_cb_qp_offset, pps_cr_qp_offset (cQpPicOffset odblokovania farby)
    pub cb_qp_offset: i32,
    pub cr_qp_offset: i32,
    pub bitova_hlbka: u32,
}

impl InfoObrazu {
    /// Rez CTB, ktorý obsahuje vzorku jasu (x, y).
    #[inline]
    pub fn rez_vzorky(&self, x: usize, y: usize) -> &RezFiltra {
        let i = (y >> self.log2_ctb) * self.sirka_ctb + (x >> self.log2_ctb);
        &self.rezy[self.ctb_rez[i] as usize]
    }
}

/// Mapy obrazu s jemnosťou blokov 4×4 vzoriek jasu: index bloku `(y / 4) * sirka4 + x / 4`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapyFiltra {
    pub sirka4: usize,
    pub vyska4: usize,
    /// prvý uložený riadok blokov 4×4 (0 pre celý obraz; pás riadkov CTB začína vyššie – `hevc-riadky.md`);
    /// blok (x4, y4) je na indexe `(y4 − y4_0) · sirka4 + x4`
    pub y4_0: usize,
    /// Zvislá hrana na **ľavej** strane bloku: 0 = nefiltruje sa, 1 = hrana predikčného bloku,
    /// 2 = hrana transformačného bloku (môže byť zároveň hranou predikčného bloku). Dekodér už započítal
    /// filterEdgeFlag (okraj obrazu, dlaždice, rezu) aj slice_deblocking_filter_disabled_flag; hrany sú
    /// zapísané len na mriežke 8 × 8 (x deliteľné 8).
    pub hrana_v: Vec<u8>,
    /// Vodorovná hrana na **hornej** strane bloku – rovnaký význam, y deliteľné 8.
    pub hrana_h: Vec<u8>,
    /// blok patrí vnútrosnímkovej kódovacej jednotke (CuPredMode = MODE_INTRA)
    pub intra: Vec<bool>,
    /// transformačný blok jasu, ktorý obsahuje tento blok, má aspoň jeden nenulový koeficient
    pub nenulove: Vec<bool>,
    /// pohyb PU (vnútrosnímkové bloky [`PohybPu::ZIADNY`]) – zároveň mapa pre predikciu vektorov susedov
    pub pohyb: Vec<PohybPu>,
    /// QpY kódovacej jednotky
    pub qp: Vec<i8>,
    /// vzorky bloku filtre nemenia: pcm_flag pri pcm_loop_filter_disabled_flag, alebo cu_transquant_bypass_flag
    pub bez_filtra: Vec<bool>,
}

impl MapyFiltra {
    /// Prázdne mapy pre obraz `sirka` × `vyska` vzoriek jasu.
    pub fn nove(sirka: usize, vyska: usize) -> MapyFiltra {
        let (s4, v4) = (sirka.div_ceil(4), vyska.div_ceil(4));
        let n = s4 * v4;
        MapyFiltra {
            sirka4: s4,
            vyska4: v4,
            y4_0: 0,
            hrana_v: vec![0; n],
            hrana_h: vec![0; n],
            intra: vec![false; n],
            nenulove: vec![false; n],
            pohyb: vec![PohybPu::ZIADNY; n],
            qp: vec![0; n],
            bez_filtra: vec![false; n],
        }
    }

    /// Index bloku 4×4, ktorý obsahuje vzorku jasu (x, y).
    #[inline]
    pub fn index(&self, x: usize, y: usize) -> usize {
        ((y >> 2) - self.y4_0) * self.sirka4 + (x >> 2)
    }

    /// Index začiatku riadka blokov 4×4 `y4`.
    #[inline]
    pub fn riadok4(&self, y4: usize) -> usize {
        (y4 - self.y4_0) * self.sirka4
    }
}

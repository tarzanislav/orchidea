//! Popis dekódovaného obrazu pre zobrazenie – spoločný pre softvérové dekodéry HEVC aj H.264 (VUI, príloha E
//! oboch noriem má rovnaké hodnoty colour_primaries, transfer_characteristics, matrix_coeffs a pomeru strán).

/// Popis obrazu pre zobrazenie z VUI SPS (príloha E): bez VUI všetko neurčené, obmedzený rozsah, štvorcový pixel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PopisObrazu {
    /// colour_primaries, transfer_characteristics, matrix_coeffs (tab. E-3 až E-5; 1 = BT.709, 9 = BT.2020,
    /// prenos 16 = PQ / HDR10, 18 = HLG); `None` = VUI bez popisu farieb
    pub farby: Option<(u8, u8, u8)>,
    /// video_full_range_flag – plný rozsah 0–255 (inak 16–235 / 16–240)
    pub plny_rozsah: bool,
    /// pomer strán pixela (sar_width, sar_height); `None` = neurčený (štvorcový)
    pub pomer_stran: Option<(u16, u16)>,
}

impl PopisObrazu {
    /// Z hodnôt VUI (SAR 0:0 = neurčený).
    pub fn nove(
        farby: Option<(u8, u8, u8)>,
        plny_rozsah: bool,
        pomer_stran: Option<(u16, u16)>,
    ) -> PopisObrazu {
        PopisObrazu { farby, plny_rozsah, pomer_stran: pomer_stran.filter(|&(a, b)| a > 0 && b > 0) }
    }

    /// Z VUI SPS HEVC (bez VUI = predvolený popis).
    pub fn z_vui(vui: Option<&crate::parametre::Vui>) -> PopisObrazu {
        vui.map_or_else(PopisObrazu::default, |v| PopisObrazu::nove(v.farby, v.plny_rozsah, v.pomer_stran))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::parametre::Vui;

    /// Bez VUI: neurčené farby, obmedzený rozsah, štvorcový pixel; s VUI: hodnoty z neho (SAR 0:0 = neurčený).
    #[test]
    fn popis_z_vui() {
        assert_eq!(PopisObrazu::z_vui(None), PopisObrazu::default());
        let v =
            Vui { farby: Some((9, 16, 9)), plny_rozsah: true, pomer_stran: Some((4, 3)), ..Vui::default() };
        assert_eq!(
            PopisObrazu::z_vui(Some(&v)),
            PopisObrazu { farby: Some((9, 16, 9)), plny_rozsah: true, pomer_stran: Some((4, 3)) }
        );
        let v = Vui { pomer_stran: Some((0, 0)), ..Vui::default() };
        assert_eq!(PopisObrazu::z_vui(Some(&v)).pomer_stran, None);
    }
}

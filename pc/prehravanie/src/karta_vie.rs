// SPDX-License-Identifier: Apache-2.0
//! **Čo grafická karta preukázateľne vie.** Nerozhoduje značka ani typ: karta dekóduje len to, v čom prešla skúškou na
//! umelých ukážkach. Výsledok sa zapamätá pre kartu a verziu ovládača; po ich zmene sa skúša znova.

/// Mení sa so skúškou alebo s prípravou údajov pre kartu; starší zápis potom neplatí.
const VERZIA: &str = "orchidea-karta-1";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KartaVie {
    pub h264: bool,
    /// HEVC s 8 bitmi
    pub hevc: bool,
    /// HEVC s 10 bitmi (aj HDR10)
    pub hevc_desat: bool,
}

/// Čo je o karte v súbore.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zapis {
    /// nič, alebo je zápis o inej karte, inom ovládači či zo staršieho programu
    Ziadny,
    /// koľký raz sa skúška začala a neskončila: program medzitým niekto zavrel, alebo ho zhodil ovládač karty
    Nedokoncena(u32),
    Vie(KartaVie),
}

impl KartaVie {
    pub const VSETKO: Self = Self { h264: true, hevc: true, hevc_desat: true };
}

impl Zapis {
    /// Riadok do súboru. `podpis` = odtlačok karty a verzie ovládača.
    pub fn text(self, podpis: &str) -> String {
        let b = |x: bool| if x { "ano" } else { "nie" };
        match self {
            Self::Ziadny => String::new(),
            Self::Nedokoncena(n) => format!("{VERZIA} {podpis} skusa {n}\n"),
            Self::Vie(v) => {
                format!("{VERZIA} {podpis} vie {} {} {}\n", b(v.h264), b(v.hevc), b(v.hevc_desat))
            }
        }
    }

    pub fn precitaj(text: &str, podpis: &str) -> Self {
        let c: Vec<&str> = text.split_whitespace().collect();
        let ano = |x: &str| x == "ano";
        match c[..] {
            [v, p, "skusa", n] if (v, p) == (VERZIA, podpis) => {
                n.parse().map_or(Self::Ziadny, Self::Nedokoncena)
            }
            [v, p, "vie", h264, hevc, desat] if (v, p) == (VERZIA, podpis) => {
                Self::Vie(KartaVie { h264: ano(h264), hevc: ano(hevc), hevc_desat: ano(desat) })
            }
            _ => Self::Ziadny,
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn zapis_plati_len_pre_tu_istu_kartu() {
        let vie = Zapis::Vie(KartaVie { h264: true, hevc: false, hevc_desat: true });
        for z in [vie, Zapis::Nedokoncena(2)] {
            let t = z.text("abc");
            assert_eq!(Zapis::precitaj(&t, "abc"), z);
            assert_eq!(Zapis::precitaj(&t, "abd"), Zapis::Ziadny, "iná karta alebo ovládač");
            assert_eq!(
                Zapis::precitaj(&t.replace("karta-1", "karta-0"), "abc"),
                Zapis::Ziadny,
                "starší program"
            );
        }
        for zle in ["", "orchidea-karta-1", "orchidea-karta-1 abc vie ano", "orchidea-karta-1 abc skusa x"] {
            assert_eq!(Zapis::precitaj(zle, "abc"), Zapis::Ziadny, "{zle:?}");
        }
    }
}

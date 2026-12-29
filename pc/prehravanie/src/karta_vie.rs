// SPDX-License-Identifier: Apache-2.0
//! **Čo grafická karta preukázateľne vie.** Nerozhoduje značka ani typ: karta dekóduje len to, v čom prešla skúškou na
//! umelých ukážkach. Výsledok sa zapamätá pre kartu a verziu ovládača; po ich zmene sa skúša znova.

/// Mení sa so skúškou alebo s prípravou údajov pre kartu; starší zápis potom neplatí.
const VERZIA: &str = "orchidea-karta-3";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KartaVie {
    pub h264: bool,
    /// HEVC s 8 bitmi
    pub hevc: bool,
    /// HEVC s 10 bitmi (aj HDR10)
    pub hevc_desat: bool,
}

/// Ako karta dopadla pri jednom druhu obrazu. Poradie je od najlepšieho po najhorší.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Dopadlo {
    VPoriadku,
    /// karta alebo jej ovládač to neponúka; nič nie je pokazené
    #[default]
    Nevie,
    /// dekóduje, ale snímky sú iné, než majú byť
    InyObraz,
    /// dekódovanie skončilo chybou, alebo sa skúška opakovane nedokončila
    Zlyhala,
}

impl Dopadlo {
    const SLOVA: [(Self, &str); 4] = [
        (Self::VPoriadku, "dobre"),
        (Self::Nevie, "nevie"),
        (Self::InyObraz, "zle"),
        (Self::Zlyhala, "zlyhala"),
    ];

    fn slovo(self) -> &'static str {
        Self::SLOVA.iter().find(|(d, _)| *d == self).map_or("", |(_, s)| s)
    }

    fn zo_slova(t: &str) -> Option<Self> {
        Self::SLOVA.iter().find(|(_, s)| *s == t).map(|(d, _)| *d)
    }

    pub fn kazi_obraz(self) -> bool {
        matches!(self, Self::InyObraz | Self::Zlyhala)
    }
}

/// Výsledok skúšky karty po druhoch obrazu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Skuska {
    pub h264: Dopadlo,
    pub hevc: Dopadlo,
    pub hevc_desat: Dopadlo,
}

impl Skuska {
    pub const ZLYHALA: Self =
        Self { h264: Dopadlo::Zlyhala, hevc: Dopadlo::Zlyhala, hevc_desat: Dopadlo::Zlyhala };

    /// Zložitejšie toky HEVC sú len medzi ukážkami s 8 bitmi, platia preto aj pre 10.
    pub fn vie(self) -> KartaVie {
        let dobre = |d| d == Dopadlo::VPoriadku;
        let hevc = dobre(self.hevc);
        KartaVie { h264: dobre(self.h264), hevc, hevc_desat: hevc && dobre(self.hevc_desat) }
    }

    pub fn kazi_obraz(self) -> bool {
        [self.h264, self.hevc, self.hevc_desat].into_iter().any(Dopadlo::kazi_obraz)
    }
}

/// Čo je o karte v súbore.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zapis {
    /// nič, alebo je zápis o inej karte, inom ovládači či zo staršieho programu
    Ziadny,
    /// koľký raz sa skúška začala a neskončila: program medzitým niekto zavrel, alebo ho zhodil ovládač karty
    Nedokoncena(u32),
    Hotova(Skuska),
}

impl KartaVie {
    pub const VSETKO: Self = Self { h264: true, hevc: true, hevc_desat: true };
}

impl Zapis {
    /// Riadok do súboru. `podpis` = odtlačok karty a verzie ovládača.
    pub fn text(self, podpis: &str) -> String {
        match self {
            Self::Ziadny => String::new(),
            Self::Nedokoncena(n) => format!("{VERZIA} {podpis} skusa {n}\n"),
            Self::Hotova(s) => {
                let [a, b, c] = [s.h264, s.hevc, s.hevc_desat].map(Dopadlo::slovo);
                format!("{VERZIA} {podpis} vie {a} {b} {c}\n")
            }
        }
    }

    pub fn precitaj(text: &str, podpis: &str) -> Self {
        let c: Vec<&str> = text.split_whitespace().collect();
        match c[..] {
            [v, p, "skusa", n] if (v, p) == (VERZIA, podpis) => {
                n.parse().map_or(Self::Ziadny, Self::Nedokoncena)
            }
            [v, p, "vie", h264, hevc, desat] if (v, p) == (VERZIA, podpis) => {
                match [h264, hevc, desat].map(Dopadlo::zo_slova) {
                    [Some(h264), Some(hevc), Some(hevc_desat)] => {
                        Self::Hotova(Skuska { h264, hevc, hevc_desat })
                    }
                    _ => Self::Ziadny,
                }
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
        let s = |h264, hevc, hevc_desat| Zapis::Hotova(Skuska { h264, hevc, hevc_desat });
        let a = s(Dopadlo::VPoriadku, Dopadlo::Nevie, Dopadlo::InyObraz);
        let b = s(Dopadlo::Zlyhala, Dopadlo::VPoriadku, Dopadlo::VPoriadku);
        for z in [a, b, Zapis::Nedokoncena(2)] {
            let t = z.text("abc");
            assert_eq!(Zapis::precitaj(&t, "abc"), z);
            assert_eq!(Zapis::precitaj(&t, "abd"), Zapis::Ziadny, "iná karta alebo ovládač");
            assert_eq!(
                Zapis::precitaj(&t.replace("karta-3", "karta-2"), "abc"),
                Zapis::Ziadny,
                "starší program"
            );
        }
        for zle in ["", VERZIA, "abc vie dobre", "abc vie dobre dobre inak", "abc skusa x"] {
            let zle = zle.replace("abc ", &format!("{VERZIA} abc "));
            assert_eq!(Zapis::precitaj(&zle, "abc"), Zapis::Ziadny, "{zle:?}");
        }
    }

    #[test]
    fn dekoduje_len_to_co_preslo() {
        let dobre =
            Skuska { h264: Dopadlo::VPoriadku, hevc: Dopadlo::VPoriadku, hevc_desat: Dopadlo::VPoriadku };
        assert_eq!((dobre.vie(), dobre.kazi_obraz()), (KartaVie::VSETKO, false));
        let nevie = Skuska { hevc: Dopadlo::Nevie, ..dobre };
        assert_eq!(nevie.vie(), KartaVie { h264: true, ..KartaVie::default() }, "bez 8 bitov ani 10");
        assert!(!nevie.kazi_obraz(), "staršia karta nie je pokazená");
        for zle in [Dopadlo::InyObraz, Dopadlo::Zlyhala] {
            let s = Skuska { h264: zle, ..dobre };
            assert!(s.kazi_obraz() && !s.vie().h264);
        }
        assert_eq!(Skuska::ZLYHALA.vie(), KartaVie::default());
        assert!(!Skuska::default().kazi_obraz(), "počítač bez karty");
    }
}

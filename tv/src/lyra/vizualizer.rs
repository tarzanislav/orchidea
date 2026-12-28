//! **LÝRA – vizualizér hudby** (H433, krok L7; návrh `docs/lyra-ladenie-merac-vizualizer.md`, časti 5.3 a 5.4):
//! pohľady od najchladnejšieho – **V0 zhasnutý obraz** (predvolený), okno merača ([`super::merac`]),
//! **V1 stĺpce** (spektrálny analyzátor s padajúcimi bodkami) a **V2 krivka zvuku** (osciloskop). Vizualizácie sa
//! kreslia do **malého plátna 480 × 270** – hostiteľ ho dá do malej roviny, ktorú obvod obrazu zväčší 4× (rovinu
//! v KLÍČi dohodne A, ako šetrič `setric_rovina.rs`).
//!
//! **Bezpečnosť obrazu** (ITU-R BT.1702-3, WCAG 2.2 kritérium 2.3.1): žiadne celoplošné bliknutie na úder,
//! stĺpce zaberajú najviac 25 % plochy a majú tlmený jas, žiadna sýta červená v pohybe; skúšky počítajú záblesky
//! nad vykreslenými snímkami. **Vypálenie obrazu (OLED):** celá kresba sa každú minútu posunie o pár bodov
//! ([`Vizualizer::nastav_minutu`]); po 60 s bez stlačenia polovičný jas ([`Vizualizer::stlm`]).

use orchidea_pismo::{Farba, zmiesaj};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::tema::Tema;

use super::merac::{DNO_DB, PASIEM};

/// Rozmery plátna vizualizácie (malá rovina, 16 bitov u hostiteľa).
pub const SIRKA: usize = 480;
pub const VYSKA: usize = 270;
/// Stĺpce: šírka, medzera, najväčšia výška a spodná čiara (body plátna) – 19 × 14 × 120 = 24,6 % plochy.
const W_STLPCA: f32 = 14.0;
const MEDZERA: f32 = 10.0;
pub const NAJVYSSI_STLPEC: f32 = 120.0;
const DNO_Y: f32 = 200.0;
/// Krivka: výchylka pri plnej úrovni (body) a hrúbka čiary.
const VYCHYLKA: f32 = 80.0;
const HRUBKA: f32 = 2.0;

/// Pohľad pri hraní hudby alebo rádia; **OK** prepína dokola.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PohladZvuku {
    /// V0 – nič sa nekreslí, rovina vypnutá (predvolené)
    #[default]
    Zhasnute,
    /// okno merača
    Merac,
    /// V1 – stĺpce spektra
    Stlpce,
    /// V2 – krivka zvuku
    Krivka,
}

impl PohladZvuku {
    pub const PORADIE: [PohladZvuku; 4] =
        [PohladZvuku::Zhasnute, PohladZvuku::Merac, PohladZvuku::Stlpce, PohladZvuku::Krivka];

    /// Ďalší pohľad dokola.
    pub fn dalsi(self) -> PohladZvuku {
        let i = Self::PORADIE.iter().position(|&p| p == self).unwrap_or(0);
        Self::PORADIE[(i + 1) % Self::PORADIE.len()]
    }

    /// Kreslí sa do malého plátna 480 × 270?
    pub fn male_platno(self) -> bool {
        matches!(self, PohladZvuku::Stlpce | PohladZvuku::Krivka)
    }
}

/// Údaje jednej snímky (z `lyra_ladenie::Snimka`).
#[derive(Clone, Debug, PartialEq)]
pub struct UdajeVizualizacie {
    pub pasma_db: [f32; PASIEM],
    pub bodky_db: [f32; PASIEM],
    /// krivka zvuku −1 … 1 (ľubovoľný počet bodov, kreslí sa na celú šírku)
    pub vlna: Vec<f32>,
}

impl Default for UdajeVizualizacie {
    fn default() -> Self {
        UdajeVizualizacie { pasma_db: [DNO_DB; PASIEM], bodky_db: [DNO_DB; PASIEM], vlna: Vec::new() }
    }
}

/// Vizualizér (stav: pohľad, stlmenie, posun proti vypáleniu).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vizualizer {
    pohlad: PohladZvuku,
    stlmeny: bool,
    posun: (i8, i8),
}

impl Vizualizer {
    pub fn novy(pohlad: PohladZvuku) -> Vizualizer {
        Vizualizer { pohlad, ..Vizualizer::default() }
    }

    pub fn pohlad(&self) -> PohladZvuku {
        self.pohlad
    }

    /// Ďalší pohľad (tlačidlo OK); stlačenie zruší stlmenie.
    pub fn dalsi(&mut self) -> PohladZvuku {
        self.pohlad = self.pohlad.dalsi();
        self.stlmeny = false;
        self.pohlad
    }

    /// Po 60 s bez stlačenia polovičný jas (`true`), stlačenie vráti plný.
    pub fn stlm(&mut self, stlmeny: bool) {
        self.stlmeny = stlmeny;
    }

    /// Minúta hrania → posun celej kresby o −4 … +4 body (proti vypáleniu obrazu OLED), mení sa raz za minútu.
    pub fn nastav_minutu(&mut self, minuta: u64) {
        const KROKY: [(i8, i8); 8] = [(0, 0), (4, 0), (4, 4), (0, 4), (-4, 4), (-4, 0), (-4, -4), (0, -4)];
        self.posun = KROKY[(minuta % KROKY.len() as u64) as usize];
    }

    /// Farby: pozadie, stĺpec alebo krivka, bodka – tlmené, odvodené z témy (aj vianočnej).
    fn farby(&self, t: &Tema) -> (Farba, Farba, Farba) {
        let pozadie = zmiesaj(0x000000, t.okolie, 60);
        let jas = if self.stlmeny { 70 } else { 140 };
        (pozadie, zmiesaj(pozadie, t.akcent_v_texte, jas), zmiesaj(pozadie, 0xFFFFFF, jas))
    }

    /// Nakreslí snímku do plátna 480 × 270; pri zhasnutom obraze a okne merača `None` (nekreslí sa nič).
    pub fn kresli(&self, t: &Tema, u: &UdajeVizualizacie) -> Option<Kreslic> {
        if !self.pohlad.male_platno() {
            return None;
        }
        let (pozadie, farba, bodka) = self.farby(t);
        let mut k = Kreslic::novy(SIRKA as f32, VYSKA as f32, 1.0, pozadie);
        let (dx, dy) = (self.posun.0 as f32, self.posun.1 as f32);
        match self.pohlad {
            PohladZvuku::Stlpce => {
                let spolu = PASIEM as f32 * (W_STLPCA + MEDZERA) - MEDZERA;
                let x0 = ((SIRKA as f32 - spolu) / 2.0).round() + dx;
                let vyska = |db: f32| (((db - DNO_DB) / -DNO_DB).clamp(0.0, 1.0) * NAJVYSSI_STLPEC).round();
                for i in 0..PASIEM {
                    let x = x0 + i as f32 * (W_STLPCA + MEDZERA);
                    let h = vyska(u.pasma_db[i]);
                    if h >= 1.0 {
                        k.obdlznik(x, DNO_Y + dy - h, W_STLPCA, h, 0.0, farba);
                    }
                    let hb = vyska(u.bodky_db[i]);
                    if hb >= 1.0 {
                        k.obdlznik(x, DNO_Y + dy - hb, W_STLPCA, 3.0f32.min(hb), 0.0, bodka);
                    }
                }
            }
            PohladZvuku::Krivka => {
                let n = u.vlna.len();
                if n >= 2 {
                    let stred = VYSKA as f32 / 2.0 + dy;
                    let okraj = 12.0;
                    let w = SIRKA as f32 - 2.0 * okraj;
                    let bod = |i: usize| {
                        let x = okraj + dx + w * i as f32 / (n - 1) as f32;
                        (x, stred - u.vlna[i].clamp(-1.0, 1.0) * VYCHYLKA)
                    };
                    let mut a = bod(0);
                    for i in 1..n {
                        let b = bod(i);
                        k.ciara(a, b, HRUBKA, farba);
                        a = b;
                    }
                }
            }
            PohladZvuku::Zhasnute | PohladZvuku::Merac => {}
        }
        Some(k)
    }
}

/// Plátno do 16 bitov RGB565 pre malú rovinu (riadok za riadkom).
pub fn do_rgb565(k: &Kreslic) -> Vec<u16> {
    k.p.body
        .iter()
        .map(|&b| {
            let (r, g, bl) = ((b >> 16) & 0xFF, (b >> 8) & 0xFF, b & 0xFF);
            (((r >> 3) << 11) | ((g >> 2) << 5) | (bl >> 3)) as u16
        })
        .collect()
}

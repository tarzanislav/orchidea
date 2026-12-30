//! **USB klávesnica ako klavír** (H435, časť 3.1) – podľa **fyzickej polohy klávesu** (kód evdev z
//! `linux/input-event-codes.h`), nie podľa písmena: na slovenskom QWERTZ aj anglickom QWERTY je kláves medzi T a U
//! ten istý (Z alebo Y) a hrá ten istý tón.
//!
//! - **Biele klávesy:** rad A S D F G H J K L ; ' = c d e f g a h c d e f (od c¹ pri oktáve 0);
//! - **čierne klávesy:** rad W E · T Y(Z) U · O P · ] = cis dis · fis gis b · cis dis · fis;
//! - **posun oktávy:** šípky ◀ ▶ alebo − =, rozsah −3 … +3 (MIDI 24 … 96 pri strede);
//! - USB klávesnica je **voliteľná** – po pripojení ju KLÍČ sám spozná (evdev) a hra ide aj ovládačom
//!   (rozhodnutie vlastníka 25. 12. 15:16).

/// Kódy evdev (Linux, `input-event-codes.h`).
pub mod kod {
    pub const W: u16 = 17;
    pub const E: u16 = 18;
    pub const T: u16 = 20;
    pub const Y: u16 = 21;
    pub const U: u16 = 22;
    pub const O: u16 = 24;
    pub const P: u16 = 25;
    pub const PRAVA_HRANATA: u16 = 27;
    pub const A: u16 = 30;
    pub const S: u16 = 31;
    pub const D: u16 = 32;
    pub const F: u16 = 33;
    pub const G: u16 = 34;
    pub const H: u16 = 35;
    pub const J: u16 = 36;
    pub const K: u16 = 37;
    pub const L: u16 = 38;
    pub const BODKOCIARKA: u16 = 39;
    pub const APOSTROF: u16 = 40;
    pub const MINUS: u16 = 12;
    pub const ROVNA_SA: u16 = 13;
    pub const VLAVO: u16 = 105;
    pub const VPRAVO: u16 = 106;
}

/// Odchýlka tónu od c oktávy (poltóny) pre kláves.
fn poltony(k: u16) -> Option<i32> {
    use kod::*;
    Some(match k {
        A => 0,
        W => 1,
        S => 2,
        E => 3,
        D => 4,
        F => 5,
        T => 6,
        G => 7,
        Y => 8,
        H => 9,
        U => 10,
        J => 11,
        K => 12,
        O => 13,
        L => 14,
        P => 15,
        BODKOCIARKA => 16,
        APOSTROF => 17,
        PRAVA_HRANATA => 18,
        _ => return None,
    })
}

/// Čo kláves urobí.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Udalost {
    /// tón MIDI
    Ton(u8),
    /// posun oktávy (nová oktáva −3 … +3)
    Oktava(i8),
}

/// Klávesnica ako klavír so stavom oktávy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Klavesnica {
    oktava: i8,
}

impl Klavesnica {
    pub fn oktava(&self) -> i8 {
        self.oktava
    }

    /// Stlačený kláves evdev → udalosť (iné klávesy `None` – patria hre, napr. Esc, medzerník).
    pub fn stlac(&mut self, k: u16) -> Option<Udalost> {
        match k {
            kod::VLAVO | kod::MINUS => {
                self.oktava = (self.oktava - 1).max(-3);
                Some(Udalost::Oktava(self.oktava))
            }
            kod::VPRAVO | kod::ROVNA_SA => {
                self.oktava = (self.oktava + 1).min(3);
                Some(Udalost::Oktava(self.oktava))
            }
            _ => self.ton(k).map(Udalost::Ton),
        }
    }

    /// Tón klávesu pri terajšej oktáve (aj pre pustenie klávesu).
    pub fn ton(&self, k: u16) -> Option<u8> {
        let n = 60 + 12 * self.oktava as i32 + poltony(k)?;
        (21..=108).contains(&n).then_some(n as u8)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn rady_klaves_a_oktavy() {
        let mut k = Klavesnica::default();
        let biele: Vec<u8> = [kod::A, kod::S, kod::D, kod::F, kod::G, kod::H, kod::J, kod::K]
            .iter()
            .map(|c| k.ton(*c).unwrap())
            .collect();
        assert_eq!(biele, [60, 62, 64, 65, 67, 69, 71, 72], "c d e f g a h c");
        let cierne: Vec<u8> = [kod::W, kod::E, kod::T, kod::Y, kod::U, kod::O, kod::P]
            .iter()
            .map(|c| k.ton(*c).unwrap())
            .collect();
        assert_eq!(cierne, [61, 63, 66, 68, 70, 73, 75], "cis dis fis gis b cis dis");
        assert_eq!(k.stlac(kod::VPRAVO), Some(Udalost::Oktava(1)));
        assert_eq!(k.stlac(kod::A), Some(Udalost::Ton(72)));
        for _ in 0..10 {
            k.stlac(kod::MINUS);
        }
        assert_eq!(k.oktava(), -3);
        assert_eq!(k.ton(kod::A), Some(24));
        assert_eq!(k.stlac(57), None, "medzerník patrí hre");
    }
}

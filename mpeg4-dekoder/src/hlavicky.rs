// SPDX-License-Identifier: Apache-2.0
//! Hlavičky toku (VOL), skupiny a obrazu (VOP) podľa ISO/IEC 14496-2, 6.2 a 6.3.

use crate::tabulky::{MATICE, TABULKY};
use orchidea_hevc::PopisObrazu;
use orchidea_mpeg2_dekoder::spolocne::{Bity, CIKCAK};

/// Druh obrazu; čísla sú z normy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    I,
    P,
    B,
    /// ako P, ale časť makroblokov sa hýbe spolu s celým obrazom (GMC)
    S,
}

/// Farby zo spoločnej hlavičky objektu: colour_primaries, transfer_characteristics, matrix_coefficients.
pub type Farby = (u8, u8, u8);

/// Čo platí pre celý tok.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tok {
    pub sirka: usize,
    pub vyska: usize,
    /// šírka a výška bodu
    pomer: Option<(u16, u16)>,
    farby: Option<Farby>,
    plny_rozsah: bool,
    pub prekladany: bool,
    /// obrazy B nie sú, netreba na ne čakať
    pub bez_oneskorenia: bool,
    /// koľko dielov má sekunda a koľkými bitmi sa zapisujú
    pub dielov: u32,
    bitov_casu: u32,
    /// GMC: počet bodov, ktorými sa pohyb opisuje
    pub gmc: Option<usize>,
    /// GMC počíta na 1/2, 1/4, 1/8 alebo 1/16 bodu: 0 až 3
    pub presnost: u32,
    /// prvý spôsob kvantovania: matice intra blokov a ostatných; `None` = druhý spôsob
    pub matice: Option<[[u8; 64]; 2]>,
    /// vektory na štvrť bodu
    pub stvrt: bool,
    /// obraz môže byť rozdelený značkami
    pub znacky: bool,
}

/// Matica v poradí cik-cak; nula ju ukončí a zvyšok je ako posledná hodnota.
fn matica(b: &mut Bity) -> [u8; 64] {
    let (mut m, mut predosla, mut koniec) = ([0; 64], 8, false);
    for i in CIKCAK {
        if !koniec {
            match b.citaj(8) as u8 {
                0 => koniec = true,
                v => predosla = v,
            }
        }
        m[usize::from(i)] = predosla;
    }
    m
}

/// Spoločná hlavička objektu (kód `B5`): verzia, rozsah hodnôt a farby.
pub fn objekt(d: &[u8]) -> (u32, bool, Option<Farby>) {
    let b = &mut Bity::nove(d);
    let verzia = if b.bit() { b.citaj(7) >> 3 } else { 1 };
    let video = matches!(b.citaj(4), 1 | 2);
    if !(video && b.bit()) {
        return (verzia, false, None);
    }
    b.posun(3);
    let plny = b.bit();
    let farby = b.bit().then(|| (b.citaj(8) as u8, b.citaj(8) as u8, b.citaj(8) as u8));
    (verzia, plny, farby)
}

impl Tok {
    /// Hlavička toku (kódy `20` až `2F`).
    pub fn citaj(d: &[u8], (verzia, plny_rozsah, farby): (u32, bool, Option<Farby>)) -> Result<Self, String> {
        let nerobi = |co: &str| Err(format!("obraz MPEG-4 používa {co}, čo program nevie prehrať"));
        let b = &mut Bity::nove(d);
        b.posun(1 + 8);
        let verzia = if b.bit() { b.citaj(7) >> 3 } else { verzia };
        let pomer = match b.citaj(4) {
            2 => Some((12, 11)),
            3 => Some((10, 11)),
            4 => Some((16, 11)),
            5 => Some((40, 33)),
            15 => Some((b.citaj(8) as u16, b.citaj(8) as u16)),
            _ => None,
        };
        let mut bez_oneskorenia = false;
        if b.bit() {
            if b.citaj(2) != 1 {
                return nerobi("inú farbu ako 4:2:0");
            }
            bez_oneskorenia = b.bit();
            if b.bit() {
                b.posun(79);
            }
        }
        if b.citaj(2) != 0 {
            return nerobi("tvarované objekty");
        }
        b.posun(1);
        let dielov = b.citaj(16).max(1);
        let bitov_casu = (32 - (dielov - 1).leading_zeros()).max(1);
        b.posun(1);
        if b.bit() {
            b.posun(bitov_casu);
        }
        b.posun(1);
        let sirka = b.citaj(13) as usize;
        b.posun(1);
        let vyska = b.citaj(13) as usize;
        b.posun(1);
        let prekladany = b.bit();
        if !b.bit() {
            return nerobi("prekrývanú predikciu (OBMC)");
        }
        let (mut gmc, mut presnost) = (None, 0);
        match b.citaj(if verzia == 1 { 1 } else { 2 }) {
            0 => {}
            2 => {
                gmc = Some(b.citaj(6) as usize);
                presnost = b.citaj(2);
                if b.bit() {
                    return nerobi("zmenu jasu celého obrazu");
                }
                if gmc > Some(3) {
                    return nerobi("pohyb celého obrazu opísaný štyrmi bodmi");
                }
            }
            _ => return nerobi("statický sprajt"),
        }
        if b.bit() {
            return nerobi("inú hĺbku ako 8 bitov");
        }
        let matice = b.bit().then(|| [0, 1].map(|i| if b.bit() { matica(b) } else { MATICE[i] }));
        let stvrt = verzia != 1 && b.bit();
        if !b.bit() {
            return nerobi("odhad zložitosti");
        }
        let znacky = !b.bit();
        if b.bit() {
            return nerobi("rozdelené údaje");
        }
        if verzia != 1 {
            if b.bit() {
                return nerobi("spätné správy (NEWPRED)");
            }
            if b.bit() {
                return nerobi("zmenšené obrazy");
            }
        }
        if b.bit() {
            return nerobi("škálovanie");
        }
        if b.za_koncom() || sirka == 0 || vyska == 0 {
            return Err("hlavička obrazu MPEG-4 je poškodená".into());
        }
        if sirka > 4_096 || vyska > 4_096 {
            return Err("obraz MPEG-4 je priveľký".into());
        }
        Ok(Self {
            sirka,
            vyska,
            pomer: pomer.filter(|p| p.0 > 0 && p.1 > 0),
            farby,
            plny_rozsah,
            prekladany,
            bez_oneskorenia,
            dielov,
            bitov_casu,
            gmc,
            presnost,
            matice,
            stvrt,
            znacky,
        })
    }

    pub fn mb(&self) -> (usize, usize) {
        (self.sirka.div_ceil(16), self.vyska.div_ceil(16))
    }

    pub fn popis(&self) -> PopisObrazu {
        PopisObrazu::nove(self.farby, self.plny_rozsah, self.pomer)
    }
}

/// Hlavička obrazu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlavickaObrazu {
    pub druh: Druh,
    /// koľko celých sekúnd pribudlo a diel sekundy
    pub sekund: u32,
    pub diel: u32,
    /// prázdny obraz: opakuje sa predošlý
    pub prazdny: bool,
    /// medzihodnoty sa zaokrúhlia nadol
    pub nadol: bool,
    /// od tohto kvantovania sa DC číta ako ostatné koeficienty
    pub prah_dc: i32,
    pub horne_skor: bool,
    pub ine_poradie: bool,
    /// posun bodov opisujúcich pohyb celého obrazu, v polbodoch
    pub draha: [[i32; 2]; 3],
    pub kvant: i32,
    /// rozsah vektorov dopredu a dozadu, 1 až 7
    pub f: [u32; 2],
}

/// Čas skupiny (kód `B3`) v sekundách a či sa obrazy B hneď za jej začiatkom zaobídu bez predošlých.
pub fn skupina(d: &[u8]) -> (u32, bool) {
    let b = &mut Bity::nove(d);
    let (h, m) = (b.citaj(5), b.citaj(6));
    b.posun(1);
    (h * 3_600 + m * 60 + b.citaj(6), b.bit())
}

fn prah_dc(kod: u32) -> i32 {
    [32, 13, 15, 17, 19, 21, 23, 0][(kod & 7) as usize]
}

/// Číslo zapísané ako v JPEG: `n` bitov, prvý bit 0 = záporné.
pub fn rozdiel(b: &mut Bity, n: u32) -> i32 {
    if n == 0 {
        return 0;
    }
    let v = b.citaj(n).cast_signed();
    if v >> (n - 1) == 1 { v } else { v + 1 - (1 << n) }
}

fn draha(b: &mut Bity, bodov: usize) -> Option<[[i32; 2]; 3]> {
    let mut v = [[0; 2]; 3];
    for x in v.iter_mut().take(bodov).flatten() {
        let n = TABULKY.draha.citaj(b)?;
        *x = rozdiel(b, n.into());
        b.posun(1);
    }
    Some(v)
}

impl HlavickaObrazu {
    /// Za kódom `B6`; `b` ostane na prvom makrobloku. `None` = poškodená.
    pub fn citaj(b: &mut Bity, t: &Tok) -> Option<Self> {
        let druh = [Druh::I, Druh::P, Druh::B, Druh::S][b.citaj(2) as usize];
        let mut sekund = 0;
        while b.bit() {
            sekund += 1;
            if b.za_koncom() {
                return None;
            }
        }
        b.posun(1);
        let diel = b.citaj(t.bitov_casu);
        b.posun(1);
        let mut h = Self {
            druh,
            sekund,
            diel,
            prazdny: !b.bit(),
            nadol: false,
            prah_dc: 0,
            horne_skor: true,
            ine_poradie: false,
            draha: [[0; 2]; 3],
            kvant: 1,
            f: [1; 2],
        };
        if b.za_koncom() || druh == Druh::S && t.gmc.is_none() {
            return None;
        }
        if h.prazdny {
            return Some(h);
        }
        h.nadol = matches!(druh, Druh::P | Druh::S) && b.bit();
        h.prah_dc = prah_dc(b.citaj(3));
        if t.prekladany {
            (h.horne_skor, h.ine_poradie) = (b.bit(), b.bit());
        }
        if druh == Druh::S {
            h.draha = draha(b, t.gmc?)?;
        }
        h.kvant = b.citaj(5).cast_signed();
        h.rozsahy(b);
        (h.kvant > 0 && !h.f.contains(&0) && !b.za_koncom()).then_some(h)
    }

    fn rozsahy(&mut self, b: &mut Bity) {
        if self.druh != Druh::I {
            self.f[0] = b.citaj(3);
        }
        if self.druh == Druh::B {
            self.f[1] = b.citaj(3);
        }
    }

    /// Koľko núl pred jednotkou má deliaca značka v tomto obraze.
    pub fn nul_znacky(&self) -> u32 {
        match self.druh {
            Druh::I => 16,
            Druh::P | Druh::S => 15 + self.f[0],
            Druh::B => (15 + self.f[0].max(self.f[1])).max(17),
        }
    }

    /// Hlavička časti obrazu za deliacou značkou: číslo makrobloku a kvantovanie.
    pub fn cast(&self, b: &mut Bity, t: &Tok) -> Option<(usize, i32)> {
        let mb = t.mb().0 * t.mb().1;
        let a = b.citaj((usize::BITS - (mb - 1).leading_zeros()).max(1)) as usize;
        let kvant = b.citaj(5).cast_signed();
        if b.bit() {
            // zopakovaná hlavička obrazu; tá, čo prišla na začiatku, platí ďalej
            while b.bit() {
                if b.za_koncom() {
                    return None;
                }
            }
            b.posun(1 + t.bitov_casu + 1 + 2 + 3);
            if self.druh == Druh::S {
                draha(b, t.gmc?)?;
            }
            self.clone().rozsahy(b);
        }
        (kvant > 0 && a < mb && !b.za_koncom()).then_some((a, kvant))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn neuplna_matica_a_rozdiely() {
        let mut b = Bity::nove(&[9, 20, 0, 0xFF]);
        let m = matica(&mut b);
        assert_eq!((m[0], m[1], m[8], m[63], b.citaj(8)), (9, 20, 20, 20, 0xFF));
        let mut b = Bity::nove(&[0b1010_1001, 0b1000_0000]);
        assert_eq!(
            [rozdiel(&mut b, 3), rozdiel(&mut b, 3), rozdiel(&mut b, 0), rozdiel(&mut b, 3)],
            [5, -5, 0, -4]
        );
    }
}

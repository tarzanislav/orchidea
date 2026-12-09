//! **Dekódovanie Huffmanových kníh AAC** (N2203 kap. 3.3 „Noiseless Coding“ podčasti 4, tab. 3.1 a 3.2 =
//! v texte „Table 00.11“ a „Table 00.22“, knihy v prílohe A).
//!
//! Každá kniha má **rozhodovací strom** (binárny strom kódu), postavený počas prekladu funkciou
//! [`postav_strom`]: preklad zlyhá, ak kniha nie je bez predpony alebo nie je úplná. Dekódovanie číta
//! bity po jednom ([`Bity::citaj`]) a prechádza stromom – najdlhší kód má 19 bitov (škálovacie faktory),
//! v spektre 16 bitov.
//!
//! Poradie v toku pri jednej n-tici spektra (N2203 kap. 3.3.3): kódové slovo, potom pri knihách bez
//! znamienka po jednom bite znamienka za každú nenulovú hodnotu (nižšia frekvencia prvá, `1` = záporná),
//! potom pri knihe ESC (11) 0 až 2 únikové postupnosti – najprv pre `y`, potom pre `z`.

use super::knihy::{
    KODY_1, KODY_2, KODY_3, KODY_4, KODY_5, KODY_6, KODY_7, KODY_8, KODY_9, KODY_10, KODY_11, KODY_SF,
};
use super::{ESC_HODNOTA, KNIHA_ESC, POSUN_INDEXU_SF};
use crate::bity::Bity;
use orchidea_jadro::{Chyba, Vysledok};
use std::sync::OnceLock;

/// Uzol rozhodovacieho stromu: deti pre bit 0 a bit 1. Hodnota `> 0` je index vnútorného uzla, `< 0` je list
/// s indexom kódového slova `−(hodnota + 1)`; `0` (koreň) ako dieťa nikdy nie je – počas stavby znamená
/// „zatiaľ prázdne“.
pub type Uzol = [i16; 2];

/// Postaví rozhodovací strom z knihy `(dĺžka, kódové slovo)`. Úplný kód bez predpony s `N` slovami má presne
/// `V = N − 1` vnútorných uzlov – iný počet, predpona alebo prázdna vetva zastaví preklad (`panic`
/// v `const`).
pub const fn postav_strom<const N: usize, const V: usize>(kody: &[(u8, u32); N]) -> [Uzol; V] {
    assert!(N >= 2 && N <= i16::MAX as usize && V + 1 == N, "zlý počet uzlov stromu");
    let mut uzly = [[0i16; 2]; V];
    let mut pocet = 1usize;
    let mut i = 0;
    while i < N {
        let (dlzka, slovo) = kody[i];
        assert!(dlzka >= 1 && dlzka <= 31 && (slovo >> dlzka) == 0, "kódové slovo nesedí s dĺžkou");
        let mut u = 0usize;
        let mut b = dlzka as u32;
        while b > 1 {
            b -= 1;
            let bit = ((slovo >> b) & 1) as usize;
            let d = uzly[u][bit];
            if d == 0 {
                assert!(pocet < V, "kniha nie je bez predpony (priveľa uzlov)");
                uzly[u][bit] = pocet as i16;
                u = pocet;
                pocet += 1;
            } else {
                assert!(d > 0, "kniha nie je bez predpony (kratšie slovo je začiatkom dlhšieho)");
                u = d as usize;
            }
        }
        let bit = (slovo & 1) as usize;
        assert!(uzly[u][bit] == 0, "kniha nie je bez predpony (slovo je začiatkom iného)");
        uzly[u][bit] = -(i as i16) - 1;
        i += 1;
    }
    // úplnosť: každý vnútorný uzol má obe deti
    assert!(pocet == V, "kniha nie je úplná");
    let mut u = 0;
    while u < V {
        assert!(uzly[u][0] != 0 && uzly[u][1] != 0, "kniha nie je úplná (prázdna vetva)");
        u += 1;
    }
    uzly
}

/// Prejde stromom podľa bitov toku a vráti index kódového slova. H128: ak v toku ostáva aspoň 32 bitov, strom
/// sa prejde z jedného načítaného slova ([`Bity::pozri32`]) a poloha sa posunie raz o dĺžku kódu – ten istý
/// výsledok ako po bitoch (skúška `strom_zo_slova_ako_po_bitoch`); pri konci údajov sa číta po bitoch ako doteraz.
fn dekoduj_strom(strom: &[Uzol], b: &mut Bity) -> Vysledok<u16> {
    if let Some(w) = b.pozri32() {
        let mut u = 0usize;
        for i in 0..32 {
            let d = strom[u][((w >> (31 - i)) & 1) as usize];
            if d < 0 {
                b.posun_overeny(i + 1);
                return Ok((-(d + 1)) as u16);
            }
            u = d as usize;
        }
    }
    dekoduj_strom_po_bitoch(strom, b)
}

/// Prechod stromom po jednom bite (pôvodná cesta; pri menej ako 32 bitoch do konca údajov).
fn dekoduj_strom_po_bitoch(strom: &[Uzol], b: &mut Bity) -> Vysledok<u16> {
    let mut u = 0usize;
    loop {
        let d = strom[u][b.citaj(1)? as usize];
        if d < 0 {
            return Ok((-(d + 1)) as u16);
        }
        u = d as usize;
    }
}

static STROM_SF: [Uzol; 120] = postav_strom(&KODY_SF);
static STROM_1: [Uzol; 80] = postav_strom(&KODY_1);
static STROM_2: [Uzol; 80] = postav_strom(&KODY_2);
static STROM_3: [Uzol; 80] = postav_strom(&KODY_3);
static STROM_4: [Uzol; 80] = postav_strom(&KODY_4);
static STROM_5: [Uzol; 80] = postav_strom(&KODY_5);
static STROM_6: [Uzol; 80] = postav_strom(&KODY_6);
static STROM_7: [Uzol; 63] = postav_strom(&KODY_7);
static STROM_8: [Uzol; 63] = postav_strom(&KODY_8);
static STROM_9: [Uzol; 168] = postav_strom(&KODY_9);
static STROM_10: [Uzol; 168] = postav_strom(&KODY_10);
static STROM_11: [Uzol; 288] = postav_strom(&KODY_11);

/// Index kódového slova knihy škálovacích faktorov (0–120) – N2203 tab. A.1.
pub fn dekoduj_index_sf(b: &mut Bity) -> Vysledok<u16> {
    dekoduj_strom(&STROM_SF, b)
}

/// Rozdiel (DPCM) škálovacieho faktora, polohy intenzity, energie šumu alebo zisku CCE: index − 60, teda
/// −60 … +60 (N2203 kap. 3.3.3 a tab. 3.1 „index_offset = −60“).
pub fn dekoduj_rozdiel_sf(b: &mut Bity) -> Vysledok<i32> {
    Ok(dekoduj_index_sf(b)? as i32 - POSUN_INDEXU_SF)
}

/// Spektrálna Huffmanova kniha 1–11 s parametrami podľa N2203 tab. 3.2 („Table 00.22“ v texte).
#[derive(Debug)]
pub struct KnihaSpektra {
    /// číslo knihy (1–11)
    pub cislo: u8,
    /// rozmer n-tice: 4 (knihy 1–4) alebo 2 (knihy 5–11)
    pub rozmer: u8,
    /// `unsigned_cb`: kniha kóduje absolútne hodnoty, znamienka idú osobitnými bitmi za kódovým slovom
    pub bez_znamienka: bool,
    /// najväčšia absolútna hodnota (LAV); pri knihe 11 je to 16 = únikový znak ESC
    pub najvacsia: u8,
    /// `(dĺžka, kódové slovo)` v poradí indexov – N2203 tab. A.2 – A.12
    pub kody: &'static [(u8, u32)],
    strom: &'static [Uzol],
}

/// Spektrálne knihy 1–11 (index poľa = číslo knihy − 1).
pub static KNIHY_SPEKTRA: [KnihaSpektra; 11] = [
    KnihaSpektra { cislo: 1, rozmer: 4, bez_znamienka: false, najvacsia: 1, kody: &KODY_1, strom: &STROM_1 },
    KnihaSpektra { cislo: 2, rozmer: 4, bez_znamienka: false, najvacsia: 1, kody: &KODY_2, strom: &STROM_2 },
    KnihaSpektra { cislo: 3, rozmer: 4, bez_znamienka: true, najvacsia: 2, kody: &KODY_3, strom: &STROM_3 },
    KnihaSpektra { cislo: 4, rozmer: 4, bez_znamienka: true, najvacsia: 2, kody: &KODY_4, strom: &STROM_4 },
    KnihaSpektra { cislo: 5, rozmer: 2, bez_znamienka: false, najvacsia: 4, kody: &KODY_5, strom: &STROM_5 },
    KnihaSpektra { cislo: 6, rozmer: 2, bez_znamienka: false, najvacsia: 4, kody: &KODY_6, strom: &STROM_6 },
    KnihaSpektra { cislo: 7, rozmer: 2, bez_znamienka: true, najvacsia: 7, kody: &KODY_7, strom: &STROM_7 },
    KnihaSpektra { cislo: 8, rozmer: 2, bez_znamienka: true, najvacsia: 7, kody: &KODY_8, strom: &STROM_8 },
    KnihaSpektra { cislo: 9, rozmer: 2, bez_znamienka: true, najvacsia: 12, kody: &KODY_9, strom: &STROM_9 },
    KnihaSpektra {
        cislo: 10,
        rozmer: 2,
        bez_znamienka: true,
        najvacsia: 12,
        kody: &KODY_10,
        strom: &STROM_10,
    },
    KnihaSpektra {
        cislo: 11,
        rozmer: 2,
        bez_znamienka: true,
        najvacsia: 16,
        kody: &KODY_11,
        strom: &STROM_11,
    },
];

/// Spektrálna kniha podľa čísla `sect_cb` (1–11); pre 0, 12–15 (nulová, vyhradená, šum, intenzita) `None`.
pub fn kniha_spektra(cislo: u8) -> Option<&'static KnihaSpektra> {
    match cislo {
        1..=11 => Some(&KNIHY_SPEKTRA[cislo as usize - 1]),
        _ => None,
    }
}

/// Najdlhšia úniková predpona: postupnosť `N` jednotiek, nula a `N + 4` bitov má podľa N2203 kap. 3.3.3 vždy
/// menej ako 24 bitov, teda `2N + 5 < 24` → `N ≤ 9`.
pub const MAX_PREDPONA_ESC: u32 = 9;

impl KnihaSpektra {
    /// Kniha ESC (11) – hodnota 16 ohlasuje únikovú postupnosť.
    pub const fn je_esc(&self) -> bool {
        self.cislo == KNIHA_ESC
    }

    /// Modul jednej zložky n-tice: `LAV + 1` bez znamienka, `2·LAV + 1` so znamienkom.
    pub const fn modul(&self) -> u32 {
        if self.bez_znamienka { self.najvacsia as u32 + 1 } else { 2 * self.najvacsia as u32 + 1 }
    }

    /// Index kódového slova z toku.
    pub fn dekoduj_index(&self, b: &mut Bity) -> Vysledok<u16> {
        dekoduj_strom(self.strom, b)
    }

    /// Hodnoty n-tice z indexu (N2203 kap. 3.3.3): pri rozmere 4 `[w, x, y, z]`, pri rozmere 2
    /// `[y, z, 0, 0]`.
    /// Pri knihách bez znamienka sú to absolútne hodnoty (znamienka ešte nie sú prečítané), pri knihe 11
    /// môže byť zložka 16 (únik).
    pub fn hodnoty(&self, index: u16) -> [i32; 4] {
        let m = self.modul();
        let posun = if self.bez_znamienka { 0 } else { self.najvacsia as i32 };
        let mut zvysok = index as u32;
        let mut v = [0i32; 4];
        let mut delitel = m.pow(self.rozmer as u32 - 1);
        for slot in v.iter_mut().take(self.rozmer as usize) {
            *slot = (zvysok / delitel) as i32 - posun;
            zvysok %= delitel;
            delitel = (delitel / m).max(1);
        }
        v
    }

    /// H128: [`KnihaSpektra::hodnoty`] všetkých indexov knihy vopred (pri prvom použití) – bez delenia
    /// premenlivým deliteľom pri každej n-tici; hodnoty −12 … 16 sa zmestia do `i8`.
    fn hodnoty_z_tabulky(&self, index: u16) -> [i32; 4] {
        static TABULKY: OnceLock<[Vec<[i8; 4]>; 11]> = OnceLock::new();
        let t = TABULKY.get_or_init(|| {
            std::array::from_fn(|i| {
                let k = &KNIHY_SPEKTRA[i];
                (0..k.kody.len()).map(|j| k.hodnoty(j as u16).map(|x| x as i8)).collect()
            })
        });
        match t[self.cislo as usize - 1].get(index as usize) {
            Some(v) => v.map(i32::from),
            None => self.hodnoty(index),
        }
    }

    /// Prečíta jednu n-ticu celú: kódové slovo, bity znamienka (knihy bez znamienka) a únikové postupnosti
    /// (kniha 11). Vráti hodnoty so znamienkom v tvare [`KnihaSpektra::hodnoty`].
    pub fn citaj_ntici(&self, b: &mut Bity) -> Vysledok<[i32; 4]> {
        let mut v = self.hodnoty_z_tabulky(self.dekoduj_index(b)?);
        let n = self.rozmer as usize;
        if self.bez_znamienka {
            for x in v.iter_mut().take(n) {
                if *x != 0 && b.bit()? {
                    *x = -*x;
                }
            }
        }
        if self.je_esc() {
            for x in v.iter_mut().take(n) {
                if x.unsigned_abs() == ESC_HODNOTA as u32 {
                    let hodnota = citaj_unik(b)? as i32;
                    *x = if *x < 0 { -hodnota } else { hodnota };
                }
            }
        }
        Ok(v)
    }
}

/// Úniková postupnosť knihy ESC (N2203 kap. 3.3.3): `N` jednotiek, oddeľovacia nula a slovo s `N + 4` bitmi;
/// hodnota je `2^(N+4) + slovo` (16 … 16383).
pub fn citaj_unik(b: &mut Bity) -> Vysledok<u32> {
    let mut n = 0u32;
    while b.bit()? {
        n += 1;
        if n > MAX_PREDPONA_ESC {
            return Err(Chyba::PoskodeneData(format!("AAC: úniková predpona dlhšia ako {MAX_PREDPONA_ESC}")));
        }
    }
    Ok((1u32 << (n + 4)) + b.citaj(n + 4)?)
}

#[cfg(test)]
mod skusky_h128 {
    use super::*;

    /// H128: prechod stromom z 32-bitového slova = prechod po bitoch (index, poloha aj chyba pri konci) pre všetky
    /// knihy na náhodných tokoch rôznej dĺžky.
    #[test]
    fn strom_zo_slova_ako_po_bitoch() {
        let stromy: [&[Uzol]; 12] = [
            &STROM_SF, &STROM_1, &STROM_2, &STROM_3, &STROM_4, &STROM_5, &STROM_6, &STROM_7, &STROM_8,
            &STROM_9, &STROM_10, &STROM_11,
        ];
        let mut x = 0x9e37_79b9u32;
        let mut nahodne = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x
        };
        for strom in stromy {
            for dlzka in [0usize, 1, 2, 3, 4, 5, 9, 64] {
                let d: Vec<u8> = (0..dlzka).map(|_| nahodne() as u8).collect();
                let (mut a, mut b) = (Bity::nove(&d), Bity::nove(&d));
                loop {
                    let (ra, rb) = (dekoduj_strom(strom, &mut a), dekoduj_strom_po_bitoch(strom, &mut b));
                    assert_eq!(ra.as_ref().ok(), rb.as_ref().ok(), "dĺžka {dlzka}");
                    if ra.is_err() {
                        break;
                    }
                    assert_eq!(a.poloha(), b.poloha());
                }
            }
        }
    }

    /// H128: tabuľka hodnôt n-tíc = výpočet delením pre všetky indexy všetkých kníh.
    #[test]
    fn hodnoty_z_tabulky_ako_delenim() {
        for k in &KNIHY_SPEKTRA {
            for i in 0..k.kody.len() as u16 {
                assert_eq!(k.hodnoty_z_tabulky(i), k.hodnoty(i), "kniha {} index {i}", k.cislo);
            }
        }
    }
}

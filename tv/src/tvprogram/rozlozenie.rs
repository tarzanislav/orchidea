//! **Rozloženie TV programu** (H473) podľa podkladov Večernice (`03-data/zobrazenie/rozlozenie.json`, pracovná
//! verzia 27. 12. 2026): miery prvkov pri 1280 × 720 bodoch; na 1920 × 1080 je všetko **1,5-krát** väčšie (iné
//! rozloženie nie je), voľba Veľkosť písma zväčší celú obrazovku ešte 1,14 alebo 1,3-krát. Okraj obrazovky je 32.
//! Pri opakovaných prvkoch je tu prvý a krok k ďalšiemu; záväzné sú stĺpce, riadky a rozostupy, šírky textov
//! závisia od obsahu. Písmo je STONKA (ORCHIDEA) – veľkosti a hrúbky z tokenov Večernice prepočíta [`rez`].

use orchidea_vzhlad::miery::Rez;

use super::tokeny::{DRUHY, FarbaA, Farby, FarbyDruhu, TEMY};
use orchidea_tvprogram::Druh;

/// Šírka základu rozloženia (body Večernice).
pub const ZAKLAD: f32 = 1280.0;
/// Výška základu.
pub const ZAKLAD_V: f32 = 720.0;
/// Okraj obrazovky v televíznom režime.
pub const OKRAJ: f32 = 32.0;

/// Prvok rozloženia: x, y, šírka, výška, krok vodorovne a zvisle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cast {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub krok_x: f32,
    pub krok_y: f32,
}

const fn c(x: f32, y: f32, w: f32, h: f32, krok_x: f32, krok_y: f32) -> Cast {
    Cast { x, y, w, h, krok_x, krok_y }
}

// ------------------------------------------------------------------- spoločné časti všetkých zobrazení
pub const HLAVICKA: Cast = c(0.0, 0.0, 1280.0, 130.2, 0.0, 0.0);
pub const ZNAK: Cast = c(32.0, 20.3, 124.8, 31.5, 0.0, 0.0);
/// šesť kariet zobrazení (šírka podľa textu, medzera 2)
pub const PONUKA: Cast = c(178.8, 14.0, 62.8, 44.0, 64.8, 0.0);
pub const POZIADAVKA: Cast = c(32.0, 68.0, 1216.0, 52.2, 0.0, 0.0);
/// dni (zobrazenia okrem Teraz)
pub const DNI: Cast = c(32.0, 142.2, 87.0, 42.0, 95.0, 0.0);
/// skupiny staníc v Teraz (bez riadku dní) a v ostatných
pub const SKUPINY_TERAZ: Cast = c(32.0, 142.2, 170.4, 40.0, 172.4, 0.0);
pub const SKUPINY: Cast = c(32.0, 190.2, 170.4, 40.0, 172.4, 0.0);

// ------------------------------------------------------------------- Teraz
pub const PLAGATY_NADPIS_TERAZ: Cast = c(32.0, 318.0, 112.0, 45.3, 0.0, 0.0);
pub const PLAGAT_TERAZ: Cast = c(144.0, 236.2, 212.8, 209.0, 222.8, 0.0);
pub const KARTA: Cast = c(32.0, 471.2, 386.7, 282.0, 414.7, 308.0);
pub const KARTA_STANICA_H: f32 = 32.0;
/// práve beží: od vrchu karty 37
pub const KARTA_BEZI: Cast = c(32.0, 508.2, 386.7, 108.8, 414.7, 308.0);
pub const KARTA_DALEJ: Cast = c(32.0, 622.0, 386.7, 62.0, 0.0, 62.0);
/// medzera pod pásom plagátov (karty pri plagátoch začínajú o 26 nižšie)
pub const POD_PLAGATMI: f32 = 26.0;

// ------------------------------------------------------------------- Prehľad (šošovka)
pub const SKOKY: Cast = c(32.0, 272.2, 66.8, 42.0, 72.8, 0.0);
pub const HODINY: Cast = c(874.8, 272.2, 89.0, 42.0, 97.0, 0.0);
pub const PLAGAT_PREHLAD: Cast = c(144.0, 326.2, 212.8, 209.0, 222.8, 0.0);
pub const PLAGATY_NADPIS_PREHLAD: Cast = c(32.0, 408.0, 112.0, 45.3, 0.0, 0.0);
pub const CASOVA_OS: Cast = c(172.0, 559.2, 1076.0, 30.0, 0.0, 0.0);
pub const RIADOK_STANICE: Cast = c(32.0, 589.2, 1216.0, 55.0, 0.0, 55.0);
pub const MENO_STANICE: Cast = c(32.0, 604.2, 140.0, 24.0, 0.0, 55.0);
pub const DRAHA: Cast = c(172.0, 589.2, 1076.0, 54.0, 0.0, 55.0);
/// políčko relácie: 3 body pod vrchom dráhy, výška 48, medzera medzi políčkami 2
pub const POLICKO: Cast = c(172.0, 592.2, 186.3, 48.0, 188.3, 55.0);
/// pod pásom plagátov v Prehľade 24
pub const POD_PLAGATMI_PREHLAD: f32 = 24.0;

// ------------------------------------------------------------------- Stĺpce
pub const CASTI: Cast = c(32.0, 272.2, 100.0, 42.0, 106.0, 0.0);
pub const TABULKA: Cast = c(32.0, 320.2, 1216.0, 570.0, 0.0, 0.0);
pub const STANICA_STLPCA: Cast = c(66.0, 321.2, 196.0, 44.0, 196.0, 0.0);
pub const CAST_DNA: Cast = c(32.0, 365.2, 34.0, 175.8, 0.0, 175.8);
pub const POLOZKA: Cast = c(71.0, 369.2, 187.0, 58.3, 196.0, 64.0);

// ------------------------------------------------------------------- Zoznam
pub const USEK: Cast = c(32.0, 272.2, 1216.0, 40.5, 0.0, 0.0);
pub const RIADOK: Cast = c(32.0, 316.7, 588.0, 62.0, 628.0, 64.5);

// ------------------------------------------------------------------- Témy
pub const TEMA: Cast = c(32.0, 322.2, 376.0, 551.5, 420.0, 581.5);
pub const TITUL: Cast = c(32.0, 361.7, 376.0, 58.5, 420.0, 58.5);

// ------------------------------------------------------------------- okná
pub const OKNO_DETAIL: Cast = c(330.0, 43.2, 620.0, 633.6, 0.0, 0.0);
pub const ZAHLAVIE_DETAILU_H: f32 = 135.0;
pub const AKCIE_DETAILU: Cast = c(356.0, 328.2, 121.7, 42.0, 129.7, 0.0);
pub const LISTA: Cast = c(372.1, 640.0, 535.7, 64.0, 0.0, 0.0);

/// Miery prvku v bodoch obrazovky pri mierke `m` (1,5 pre 1920 × 1080).
pub fn v(cast: Cast, m: f32) -> Cast {
    Cast {
        x: cast.x * m,
        y: cast.y * m,
        w: cast.w * m,
        h: cast.h * m,
        krok_x: cast.krok_x * m,
        krok_y: cast.krok_y * m,
    }
}

/// Mierka pre šírku plochy (1920 → 1,5) a zväčšenie písma (1; 1,14; 1,3).
pub fn mierka(sirka_plochy: f32, zvacsenie: f32) -> f32 {
    sirka_plochy / ZAKLAD * zvacsenie
}

/// Výška veľkého písmena písma Večernice voči veľkosti písma (CSS) – veľkosť STONKY je výška veľkého písmena.
const VYSKA_VELKEHO: f32 = 0.70;

/// Rez písma STONKA pre veľkosť a hrúbku písma z tokenov Večernice (body pri 1280, hrúbka 100–1000).
pub fn rez(velkost: f32, hrubka: f32, m: f32) -> Rez {
    let v = velkost * VYSKA_VELKEHO * m;
    let tah = v * (0.078 + ((hrubka - 400.0) / 350.0).clamp(-0.5, 1.2) * 0.045);
    Rez { meno: "TV program", velkost: v, hrubka: tah }
}

/// Riadkovanie (vzdialenosť základných čiar) pre veľkosť písma a riadkovanie z tokenov.
pub fn riadok(velkost: f32, riadkovanie: f32, m: f32) -> f32 {
    velkost * riadkovanie * m
}

/// Základná čiara textu zvisle v strede výšky `h` od `y`.
pub fn zakladna(y: f32, h: f32, r: Rez) -> f32 {
    y + (h + r.velkost) / 2.0
}

/// Farby témy (neznáma téma = Večernica).
pub fn farby(tema: &str, noc: bool) -> &'static Farby {
    let t = TEMY.iter().find(|t| t.0 == tema).unwrap_or(&TEMY[0]);
    if noc { &t.3 } else { &t.2 }
}

/// Farby druhu relácie; bez farieb druhov podľa `bezFarieb` tokenov (plocha = čiara, text, tichý text, plocha).
pub fn farby_druhu(d: Druh, noc: bool, farebne: bool, f: &Farby) -> FarbyDruhu {
    if !farebne {
        return FarbyDruhu { plocha: f.ciara, na_ploche: f.text, syta: f.text_tichy, ticha_plocha: f.plocha };
    }
    match DRUHY.iter().find(|x| x.0 == d.id()) {
        Some(x) if noc => x.2,
        Some(x) => x.1,
        None => FarbyDruhu { plocha: f.ciara, na_ploche: f.text, syta: f.text_tichy, ticha_plocha: f.plocha },
    }
}

/// Farba bez krytia (zmiešaná s podkladom `pod`).
pub fn plna(f: FarbaA, pod: u32) -> u32 {
    if f.1 == 255 { f.0 } else { orchidea_pismo::zmiesaj(pod, f.0, f.1) }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn mierky_a_farby() {
        assert_eq!(mierka(1920.0, 1.0), 1.5);
        let k = v(KARTA, 1.5);
        assert!((k.y - 706.8).abs() < 0.01 && (k.krok_x - 622.05).abs() < 0.01);
        assert_ne!(farby("vecernica", false).pozadie, farby("vecernica", true).pozadie);
        assert_eq!(farby("neznama", true), farby("vecernica", true));
        let r = rez(16.0, 450.0, 1.5);
        assert!((r.velkost - 16.8).abs() < 0.01 && r.hrubka > 1.0 && r.hrubka < 2.5);
    }
}

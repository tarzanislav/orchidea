//! Tabuľky rozložení: čo napíše kláves (kód evdev) bez modifikátora, so Shiftom a s AltGr.
//!
//! Vlastné tabuľky podľa verejných opisov bežných rozložení (nič neprevzaté zo súborov iných projektov):
//!
//! - **slovenské QWERTZ** – podľa slovenskej normy rozloženia klávesnice (STN 01 7020) a bežného opisu
//!   rozloženia v systémoch: rad číslic `+ ľ š č ť ž ý á í é`, so Shiftom číslice; vpravo od 0 `=`/`%`
//!   a mŕtvy kláves dĺžeň/mäkčeň; vpravo od P `ú` a `ä`, vpravo od L `ô` a `§`, nad Enter `ň`;
//! - **české QWERTZ** – podľa ČSN 36 9050: rad číslic `+ ě š č ř ž ý á í é`; vpravo od P `ú` a `)`,
//!   vpravo od L `ů` a `§`, nad Enter mŕtve dve bodky `¨` (so Shiftom apostrof);
//! - **anglické US QWERTY** – bežné americké rozloženie (bez AltGr a bez mŕtvych klávesov).
//!
//! AltGr na slovenskej a českej klávesnici (rovnaké v oboch): rad číslic ~ ˇ ^ ˘ ° ˛ (gravis) ˙ ´ ˝ (mŕtve
//! okrem ~ a gravisu), vpravo od 0 `¨` a `¸`, písmená `Q \`, `W |`, `E €`, `S đ`, `D Đ`, `F [`, `G ]`,
//! `K ł`, `L Ł`, `X #`, `C &`, `V @`, `B {`, `N }` (na slovenskej aj `P '` – apostrof), ďalej
//! `÷ × $ ß ¤ < > *`. Presné miesta symbolov s AltGr sa medzi systémami trochu líšia; tu je najbežnejší opis.

use super::Rozlozenie;
use super::kody::*;
use super::mrtve::Mrtvy;

/// Čo kláves napíše na jednej úrovni.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Symbol {
    Znak(char),
    Mrtvy(Mrtvy),
}

/// Úrovne jedného klávesu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Klaves {
    /// bez modifikátora
    pub zakladny: Symbol,
    /// so Shiftom
    pub shift: Symbol,
    /// s AltGr (pravý Alt); `None` = kláves s AltGr nič nepíše
    pub altgr: Option<Symbol>,
}

const fn z(c: char) -> Symbol {
    Symbol::Znak(c)
}

const fn m(d: Mrtvy) -> Symbol {
    Symbol::Mrtvy(d)
}

/// (kód, bez modifikátora, so Shiftom, s AltGr)
type Riadok = (u16, Symbol, Symbol, Option<Symbol>);

/// Písmená podľa polohy na americkej klávesnici (kód → malé písmeno).
const PISMENA_US: [(u16, char); 26] = [
    (Q, 'q'),
    (W, 'w'),
    (E, 'e'),
    (R, 'r'),
    (T, 't'),
    (Y, 'y'),
    (U, 'u'),
    (I, 'i'),
    (O, 'o'),
    (P, 'p'),
    (A, 'a'),
    (S, 's'),
    (D, 'd'),
    (F, 'f'),
    (G, 'g'),
    (H, 'h'),
    (J, 'j'),
    (K, 'k'),
    (L, 'l'),
    (Z, 'z'),
    (X, 'x'),
    (C, 'c'),
    (V, 'v'),
    (B, 'b'),
    (N, 'n'),
    (M, 'm'),
];

/// Symboly s AltGr na písmenových klávesoch (slovenská aj česká klávesnica).
const ALTGR_PISMENA: [(u16, char); 14] = [
    (Q, '\\'),
    (W, '|'),
    (E, '€'),
    (S, 'đ'),
    (D, 'Đ'),
    (F, '['),
    (G, ']'),
    (K, 'ł'),
    (L, 'Ł'),
    (X, '#'),
    (C, '&'),
    (V, '@'),
    (B, '{'),
    (N, '}'),
];

/// Slovenské QWERTZ – klávesy okrem písmen.
const SK: [Riadok; 23] = [
    (GRAVE, z(';'), z('°'), None),
    (K1, z('+'), z('1'), Some(z('~'))),
    (K2, z('ľ'), z('2'), Some(m(Mrtvy::Makcen))),
    (K3, z('š'), z('3'), Some(m(Mrtvy::Vokan))),
    (K4, z('č'), z('4'), Some(m(Mrtvy::Obluk))),
    (K5, z('ť'), z('5'), Some(m(Mrtvy::Kruzok))),
    (K6, z('ž'), z('6'), Some(m(Mrtvy::Chvostik))),
    (K7, z('ý'), z('7'), Some(z('`'))),
    (K8, z('á'), z('8'), Some(m(Mrtvy::Bodka))),
    (K9, z('í'), z('9'), Some(m(Mrtvy::Dlzen))),
    (K0, z('é'), z('0'), Some(m(Mrtvy::DvojityDlzen))),
    (MINUS, z('='), z('%'), Some(m(Mrtvy::DveBodky))),
    (EQUAL, m(Mrtvy::Dlzen), m(Mrtvy::Makcen), Some(m(Mrtvy::Cedila))),
    (LEFTBRACE, z('ú'), z('/'), Some(z('÷'))),
    (RIGHTBRACE, z('ä'), z('('), Some(z('×'))),
    (SEMICOLON, z('ô'), z('"'), Some(z('$'))),
    (APOSTROPHE, z('§'), z('!'), Some(z('ß'))),
    (BACKSLASH, z('ň'), z(')'), Some(z('¤'))),
    (K102ND, z('&'), z('*'), Some(z('<'))),
    (COMMA, z(','), z('?'), Some(z('<'))),
    (DOT, z('.'), z(':'), Some(z('>'))),
    (SLASH, z('-'), z('_'), Some(z('*'))),
    (SPACE, z(' '), z(' '), Some(z(' '))),
];

/// České QWERTZ – klávesy okrem písmen.
const CZ: [Riadok; 23] = [
    (GRAVE, z(';'), z('°'), None),
    (K1, z('+'), z('1'), Some(z('~'))),
    (K2, z('ě'), z('2'), Some(m(Mrtvy::Makcen))),
    (K3, z('š'), z('3'), Some(m(Mrtvy::Vokan))),
    (K4, z('č'), z('4'), Some(m(Mrtvy::Obluk))),
    (K5, z('ř'), z('5'), Some(m(Mrtvy::Kruzok))),
    (K6, z('ž'), z('6'), Some(m(Mrtvy::Chvostik))),
    (K7, z('ý'), z('7'), Some(z('`'))),
    (K8, z('á'), z('8'), Some(m(Mrtvy::Bodka))),
    (K9, z('í'), z('9'), Some(m(Mrtvy::Dlzen))),
    (K0, z('é'), z('0'), Some(m(Mrtvy::DvojityDlzen))),
    (MINUS, z('='), z('%'), Some(m(Mrtvy::DveBodky))),
    (EQUAL, m(Mrtvy::Dlzen), m(Mrtvy::Makcen), Some(m(Mrtvy::Cedila))),
    (LEFTBRACE, z('ú'), z('/'), Some(z('÷'))),
    (RIGHTBRACE, z(')'), z('('), Some(z('×'))),
    (SEMICOLON, z('ů'), z('"'), Some(z('$'))),
    (APOSTROPHE, z('§'), z('!'), Some(z('ß'))),
    (BACKSLASH, m(Mrtvy::DveBodky), z('\''), Some(z('¤'))),
    (K102ND, z('\\'), z('|'), None),
    (COMMA, z(','), z('?'), Some(z('<'))),
    (DOT, z('.'), z(':'), Some(z('>'))),
    (SLASH, z('-'), z('_'), Some(z('*'))),
    (SPACE, z(' '), z(' '), Some(z(' '))),
];

/// Anglické US QWERTY – klávesy okrem písmen (pravý Alt je obyčajný Alt, AltGr nie je).
const EN: [Riadok; 23] = [
    (GRAVE, z('`'), z('~'), None),
    (K1, z('1'), z('!'), None),
    (K2, z('2'), z('@'), None),
    (K3, z('3'), z('#'), None),
    (K4, z('4'), z('$'), None),
    (K5, z('5'), z('%'), None),
    (K6, z('6'), z('^'), None),
    (K7, z('7'), z('&'), None),
    (K8, z('8'), z('*'), None),
    (K9, z('9'), z('('), None),
    (K0, z('0'), z(')'), None),
    (MINUS, z('-'), z('_'), None),
    (EQUAL, z('='), z('+'), None),
    (LEFTBRACE, z('['), z('{'), None),
    (RIGHTBRACE, z(']'), z('}'), None),
    (SEMICOLON, z(';'), z(':'), None),
    (APOSTROPHE, z('\''), z('"'), None),
    (BACKSLASH, z('\\'), z('|'), None),
    (K102ND, z('\\'), z('|'), None),
    (COMMA, z(','), z('<'), None),
    (DOT, z('.'), z('>'), None),
    (SLASH, z('/'), z('?'), None),
    (SPACE, z(' '), z(' '), None),
];

/// Malé písmeno na klávese v danom rozložení (slovenské a české majú vymenené Y a Z).
pub fn pismeno(r: Rozlozenie, kod: u16) -> Option<char> {
    let kod = match (r, kod) {
        (Rozlozenie::Sk | Rozlozenie::Cz, Y) => Z,
        (Rozlozenie::Sk | Rozlozenie::Cz, Z) => Y,
        _ => kod,
    };
    PISMENA_US.iter().find(|&&(k, _)| k == kod).map(|&(_, p)| p)
}

/// Úrovne klávesu v rozložení; `None` = kláves nepíše (modifikátor, akcia, neznámy kód).
pub fn klaves(r: Rozlozenie, kod: u16) -> Option<Klaves> {
    if let Some(p) = pismeno(r, kod) {
        let altgr = match r {
            Rozlozenie::En => None,
            // apostrof je na slovenskej klávesnici len s AltGr na P (na českej Shift + kláves ¨)
            Rozlozenie::Sk if kod == P => Some(z('\'')),
            Rozlozenie::Sk | Rozlozenie::Cz => {
                ALTGR_PISMENA.iter().find(|&&(k, _)| k == kod).map(|&(_, c)| z(c))
            }
        };
        return Some(Klaves { zakladny: z(p), shift: z(super::mrtve::velke(p)), altgr });
    }
    let tabulka: &[Riadok] = match r {
        Rozlozenie::Sk => &SK,
        Rozlozenie::Cz => &CZ,
        Rozlozenie::En => &EN,
    };
    tabulka.iter().find(|&&(k, ..)| k == kod).map(|&(_, zakladny, shift, altgr)| Klaves {
        zakladny,
        shift,
        altgr,
    })
}

/// Klávesnica čísel: znak nezávislý od rozloženia (desatinný kláves: čiarka v SK/CZ, bodka v EN).
pub fn klavesnica_cisel(r: Rozlozenie, kod: u16) -> Option<char> {
    Some(match kod {
        KP0 => '0',
        KP1 => '1',
        KP2 => '2',
        KP3 => '3',
        KP4 => '4',
        KP5 => '5',
        KP6 => '6',
        KP7 => '7',
        KP8 => '8',
        KP9 => '9',
        KPDOT => {
            if r == Rozlozenie::En {
                '.'
            } else {
                ','
            }
        }
        KPSLASH => '/',
        KPASTERISK => '*',
        KPMINUS => '-',
        KPPLUS => '+',
        _ => return None,
    })
}

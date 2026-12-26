//! STONKA – vlastné ťahové písmo ORCHIDEE a SKLENÍKA (pracovný názov).
//!
//! Každý znak je opísaný niekoľkými ťahmi (úsečky a oblúky) v jednotkách výšky veľkého písmena, takže
//! písmo sa dá nakresliť **v akejkoľvek veľkosti** – od malej dotykovej obrazovky po 4K – a stále je ostré.
//! Kreslí sa vyhladene: každý bod obrazu dostane krytie podľa vzdialenosti od najbližšieho ťahu (okrúhle
//! konce a spoje vzniknú samy). Nakreslený znak sa uloží do pamäte, opakovaný text sa už len skopíruje.
//!
//! Znaky: veľké a malé písmená A–Z, celá latinka Latin-1 a Latin Extended-A (slovenčina, čeština, poľština,
//! maďarčina, nemčina, francúzština, škandinávske, pobaltské a ďalšie jazyky; aj rumunské ș ț – 13. 12. 2026),
//! číslice, interpunkcia, typografické úvodzovky a pomlčky a niekoľko značiek (°, ×, ✓, €, ©, …). Diakritika
//! sa skladá zo základného písmena a znamienka – rovnaký tvar znamienka na všetkých písmenách (nad písmenom
//! dĺžeň, mäkčeň, vokáň, dve bodky, krúžok, gravis, tilda, makrón, breve, bodka, dvojitý akút; pod ním cédila,
//! čiarka a ogonek). **H411:** text v kórejčine (hangul), japonskej kane, azbuke a gréčtine sa pred kreslením
//! a meraním prepíše do latinky ([`prepis`], [`Pismo::do_pisma`]); iný neznámy znak (napr. čínsky) sa nakreslí
//! ako „?“.
//!
//! Súradnice: základná čiara 0, výška malého písmena 0,7, výška veľkého písmena 1, spodný dotiahnutý ťah
//! −0,3; os y smeruje nahor. Celé písmo je pôvodný kód projektu, nevychádza zo žiadneho cudzieho písma.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Uloženie plátna do obrázka PNG (vlastný kód, R122).
mod dvojice;
pub mod png;
/// **H411:** prepis hangulu, kany, azbuky a gréčtiny do latinky (písmo tieto znaky nemá).
pub mod prepis;

/// Výška malého písmena (k výške veľkého písmena 1).
pub const VYSKA_MALEHO: f32 = 0.7;
/// Najvyšší bod znakov vrátane diakritiky nad veľkými písmenami.
pub const HORE: f32 = 1.3;
/// Najnižší bod znakov (g, j, p, q, y, zátvorky).
pub const DOLE: f32 = -0.32;
/// Sklon kurzívy (tangens 12°): ťahy sa skosia `x + y · sklon` – šikmý rez (oblique) toho istého písma, posun pera
/// sa nemení.
pub const SKLON_KURZIVY: f32 = 0.2126;

/// Základné znaky: (znak, šírka kresby, ťahy). Ťahy: `M x y` začne lomenú čiaru, `L x y` ju predĺži,
/// `O sx sy rx ry od do` je oblúk elipsy (uhly v stupňoch, proti smeru hodinových ručičiek).
const ZNAKY: &[(char, f32, &str)] = &[
    (' ', 0.3, ""),
    // nedeliteľná medzera (U+00A0) – rovnako široká ako medzera; riadok sa na nej nezalomí
    ('\u{a0}', 0.3, ""),
    // veľké písmená
    ('A', 0.72, "M 0 0 L 0.36 1 L 0.72 0 M 0.13 0.34 L 0.59 0.34"),
    (
        'B',
        0.62,
        "M 0.38 0.53 L 0 0.53 M 0 0 L 0 1 L 0.36 1 O 0.36 0.765 0.22 0.235 90 -90 M 0 0 L 0.38 0 O 0.38 0.265 0.24 0.265 -90 90",
    ),
    ('C', 0.74, "O 0.42 0.5 0.42 0.5 42 318"),
    ('D', 0.7, "M 0.25 0 L 0 0 L 0 1 L 0.25 1 O 0.25 0.5 0.45 0.5 90 -90"),
    ('E', 0.56, "M 0.56 1 L 0 1 L 0 0 L 0.56 0 M 0 0.52 L 0.48 0.52"),
    ('F', 0.54, "M 0.54 1 L 0 1 L 0 0 M 0 0.52 L 0.46 0.52"),
    ('G', 0.84, "O 0.42 0.5 0.42 0.5 40 360 M 0.84 0.5 L 0.5 0.5"),
    ('H', 0.66, "M 0 0 L 0 1 M 0.66 0 L 0.66 1 M 0 0.52 L 0.66 0.52"),
    ('I', 0.0, "M 0 0 L 0 1"),
    ('J', 0.5, "M 0.5 1 L 0.5 0.3 O 0.25 0.3 0.25 0.3 0 -180"),
    ('K', 0.64, "M 0 0 L 0 1 M 0.6 1 L 0 0.36 M 0.21 0.58 L 0.64 0"),
    ('L', 0.52, "M 0 1 L 0 0 L 0.52 0"),
    ('M', 0.84, "M 0 0 L 0 1 L 0.42 0.28 L 0.84 1 L 0.84 0"),
    ('N', 0.68, "M 0 0 L 0 1 L 0.68 0 L 0.68 1"),
    ('O', 0.88, "O 0.44 0.5 0.44 0.5 0 360"),
    ('P', 0.6, "M 0 0 L 0 1 L 0.34 1 O 0.34 0.73 0.26 0.27 90 -90 M 0.34 0.46 L 0 0.46"),
    ('Q', 0.9, "O 0.44 0.5 0.44 0.5 0 360 M 0.52 0.26 L 0.9 -0.08"),
    ('R', 0.64, "M 0 0 L 0 1 L 0.34 1 O 0.34 0.73 0.26 0.27 90 -90 M 0.34 0.46 L 0 0.46 M 0.3 0.46 L 0.64 0"),
    ('S', 0.6, "O 0.3 0.75 0.28 0.25 25 270 O 0.3 0.25 0.3 0.25 90 -155"),
    ('T', 0.66, "M 0 1 L 0.66 1 M 0.33 1 L 0.33 0"),
    ('U', 0.66, "M 0 1 L 0 0.33 O 0.33 0.33 0.33 0.33 180 360 M 0.66 0.33 L 0.66 1"),
    ('V', 0.7, "M 0 1 L 0.35 0 L 0.7 1"),
    ('W', 0.98, "M 0 1 L 0.25 0 L 0.49 0.72 L 0.73 0 L 0.98 1"),
    ('X', 0.66, "M 0 1 L 0.66 0 M 0.66 1 L 0 0"),
    ('Y', 0.68, "M 0 1 L 0.34 0.48 L 0.68 1 M 0.34 0.48 L 0.34 0"),
    ('Z', 0.6, "M 0 1 L 0.6 1 L 0 0 L 0.6 0"),
    // malé písmená
    ('a', 0.56, "O 0.28 0.35 0.28 0.35 0 360 M 0.56 0.7 L 0.56 0"),
    ('b', 0.56, "M 0 1 L 0 0 O 0.28 0.35 0.28 0.35 0 360"),
    ('c', 0.52, "O 0.3 0.35 0.3 0.35 48 312"),
    ('d', 0.56, "O 0.28 0.35 0.28 0.35 0 360 M 0.56 1 L 0.56 0"),
    ('e', 0.56, "M 0 0.36 L 0.56 0.36 O 0.28 0.35 0.28 0.35 0 318"),
    ('f', 0.43, "M 0.12 0 L 0.12 0.8 O 0.31 0.8 0.19 0.2 180 50 M 0 0.68 L 0.34 0.68"),
    ('g', 0.56, "O 0.28 0.38 0.28 0.32 0 360 M 0.56 0.7 L 0.56 -0.05 O 0.28 -0.05 0.28 0.25 0 -160"),
    ('h', 0.54, "M 0 1 L 0 0 O 0.27 0.43 0.27 0.27 180 0 M 0.54 0.43 L 0.54 0"),
    ('i', 0.0, "M 0 0 L 0 0.7 M 0 0.93 L 0 0.935"),
    ('ı', 0.0, "M 0 0 L 0 0.7"),
    ('j', 0.12, "M 0.12 0.7 L 0.12 -0.1 O -0.06 -0.1 0.18 0.2 0 -125 M 0.12 0.93 L 0.12 0.935"),
    ('k', 0.54, "M 0 1 L 0 0 M 0.5 0.7 L 0 0.26 M 0.17 0.41 L 0.54 0"),
    ('l', 0.12, "M 0 1 L 0 0.12 O 0.12 0.12 0.12 0.12 180 270"),
    (
        'm',
        0.86,
        "M 0 0.7 L 0 0 O 0.215 0.47 0.215 0.23 180 0 M 0.43 0.47 L 0.43 0 O 0.645 0.47 0.215 0.23 180 0 M 0.86 0.47 L 0.86 0",
    ),
    ('n', 0.54, "M 0 0.7 L 0 0 O 0.27 0.43 0.27 0.27 180 0 M 0.54 0.43 L 0.54 0"),
    ('o', 0.62, "O 0.31 0.35 0.31 0.35 0 360"),
    ('p', 0.56, "M 0 0.7 L 0 -0.3 O 0.28 0.35 0.28 0.35 0 360"),
    ('q', 0.56, "O 0.28 0.35 0.28 0.35 0 360 M 0.56 0.7 L 0.56 -0.3"),
    ('r', 0.36, "M 0 0.7 L 0 0 O 0.3 0.42 0.3 0.28 180 80"),
    ('s', 0.46, "O 0.23 0.53 0.21 0.17 25 270 O 0.23 0.18 0.23 0.18 90 -155"),
    ('t', 0.36, "M 0.12 0.92 L 0.12 0.14 O 0.28 0.14 0.16 0.14 180 285 M 0 0.7 L 0.34 0.7"),
    ('u', 0.54, "M 0 0.7 L 0 0.27 O 0.27 0.27 0.27 0.27 180 360 M 0.54 0.7 L 0.54 0"),
    ('v', 0.54, "M 0 0.7 L 0.27 0 L 0.54 0.7"),
    ('w', 0.82, "M 0 0.7 L 0.2 0 L 0.41 0.52 L 0.62 0 L 0.82 0.7"),
    ('x', 0.52, "M 0 0.7 L 0.52 0 M 0.52 0.7 L 0 0"),
    ('y', 0.54, "M 0 0.7 L 0.246 0 M 0.54 0.7 L 0.12 -0.3"),
    ('z', 0.5, "M 0 0.7 L 0.5 0.7 L 0 0 L 0.5 0"),
    // číslice
    ('0', 0.56, "O 0.28 0.5 0.28 0.5 0 360"),
    ('1', 0.56, "M 0.1 0.78 L 0.34 1 L 0.34 0"),
    ('2', 0.56, "O 0.28 0.72 0.27 0.28 160 -40 M 0.487 0.54 L 0 0 L 0.56 0"),
    ('3', 0.56, "O 0.27 0.75 0.25 0.25 150 -90 O 0.27 0.27 0.28 0.27 90 -150"),
    ('4', 0.56, "M 0.41 0 L 0.41 1 L 0 0.3 L 0.56 0.3"),
    ('5', 0.56, "M 0.52 1 L 0.08 1 L 0.06 0.57 O 0.27 0.33 0.29 0.33 135 -150"),
    ('6', 0.56, "M 0.46 1 L 0.07 0.42 O 0.29 0.31 0.27 0.31 0 360"),
    ('7', 0.56, "M 0 1 L 0.56 1 L 0.2 0"),
    ('8', 0.56, "O 0.28 0.765 0.23 0.235 0 360 O 0.28 0.265 0.28 0.265 0 360"),
    ('9', 0.56, "O 0.27 0.69 0.27 0.31 0 360 M 0.49 0.58 L 0.1 0"),
    // interpunkcia a značky
    ('.', 0.0, "M 0 0 L 0 0.005"),
    (',', 0.08, "M 0.08 0.03 L 0 -0.16"),
    (':', 0.0, "M 0 0 L 0 0.005 M 0 0.52 L 0 0.525"),
    (';', 0.08, "M 0.08 0.03 L 0 -0.16 M 0.08 0.52 L 0.08 0.525"),
    ('-', 0.36, "M 0 0.4 L 0.36 0.4"),
    ('–', 0.56, "M 0 0.4 L 0.56 0.4"),
    ('+', 0.56, "M 0 0.4 L 0.56 0.4 M 0.28 0.12 L 0.28 0.68"),
    // znamienko mínus (U+2212) – široké ako „+“ a na tej istej osi (spojovník je kratší)
    ('\u{2212}', 0.56, "M 0 0.4 L 0.56 0.4"),
    ('=', 0.56, "M 0 0.28 L 0.56 0.28 M 0 0.52 L 0.56 0.52"),
    ('/', 0.44, "M 0 -0.1 L 0.44 1.05"),
    // H411: spätná lomka (klávesnica hľadania – skupina ?123) – zrkadlo lomky
    ('\\', 0.44, "M 0 1.05 L 0.44 -0.1"),
    ('(', 0.22, "O 0.5 0.4 0.5 0.7 125 235"),
    (')', 0.22, "O -0.28 0.4 0.5 0.7 55 -55"),
    ('[', 0.2, "M 0.2 1.02 L 0 1.02 L 0 -0.18 L 0.2 -0.18"),
    (']', 0.2, "M 0 1.02 L 0.2 1.02 L 0.2 -0.18 L 0 -0.18"),
    ('<', 0.5, "M 0.5 0.68 L 0 0.4 L 0.5 0.12"),
    ('>', 0.5, "M 0 0.68 L 0.5 0.4 L 0 0.12"),
    ('%', 0.72, "M 0.06 0 L 0.66 1 O 0.15 0.82 0.13 0.17 0 360 O 0.57 0.18 0.13 0.17 0 360"),
    ('°', 0.3, "O 0.15 0.85 0.13 0.13 0 360"),
    ('!', 0.0, "M 0 1 L 0 0.3 M 0 0 L 0 0.005"),
    ('?', 0.5, "O 0.25 0.74 0.25 0.26 160 -70 M 0.336 0.496 L 0.25 0.4 L 0.25 0.27 M 0.25 0 L 0.25 0.005"),
    ('"', 0.2, "M 0 1 L 0 0.76 M 0.2 1 L 0.2 0.76"),
    ('\'', 0.0, "M 0 1 L 0 0.76"),
    ('_', 0.56, "M 0 -0.15 L 0.56 -0.15"),
    ('×', 0.46, "M 0 0.17 L 0.46 0.63 M 0.46 0.17 L 0 0.63"),
    ('·', 0.0, "M 0 0.42 L 0 0.425"),
    ('•', 0.3, "O 0.15 0.4 0.07 0.07 0 360"),
    ('*', 0.44, "M 0.22 1 L 0.22 0.56 M 0.02 0.89 L 0.42 0.67 M 0.02 0.67 L 0.42 0.89"),
    ('#', 0.66, "M 0.2 0 L 0.3 1 M 0.42 0 L 0.52 1 M 0.02 0.33 L 0.62 0.33 M 0.06 0.67 L 0.66 0.67"),
    // zavináč: vonkajší oblúk otvorený vpravo dole, vnútorné „a“ s driekom a háčikom (mená a e-maily v IPTV)
    (
        '@',
        0.8,
        "O 0.4 0.42 0.4 0.52 -17 305 O 0.4 0.46 0.18 0.18 0 360 M 0.58 0.64 L 0.58 0.3 O 0.68 0.3 0.1 0.1 180 360",
    ),
    // ampersand: horné očko, noha šikmo dole vpravo, misa vľavo dole a chvost hore vpravo (adresy M3U)
    (
        '&',
        0.66,
        "O 0.28 0.79 0.15 0.18 -60 230 L 0.66 0 M 0.355 0.634 L 0.106 0.378 O 0.27 0.24 0.2 0.24 145 330 L 0.62 0.38",
    ),
    ('$', 0.56, "O 0.28 0.73 0.25 0.22 25 270 O 0.28 0.29 0.27 0.22 90 -155 M 0.28 1.08 L 0.28 -0.08"),
    ('~', 0.5, "O 0.125 0.38 0.125 0.08 180 0 O 0.375 0.38 0.125 0.08 180 360"),
    ('|', 0.0, "M 0 1.1 L 0 -0.25"),
    ('…', 0.56, "M 0 0 L 0 0.005 M 0.28 0 L 0.28 0.005 M 0.56 0 L 0.56 0.005"),
    ('✓', 0.62, "M 0 0.36 L 0.22 0.08 L 0.62 0.72"),
    // približne (≈) – dve vlnovky (odhad okolia, R123)
    (
        '≈',
        0.5,
        "M 0 0.44 L 0.08 0.5 L 0.17 0.52 L 0.25 0.48 L 0.33 0.44 L 0.42 0.46 L 0.5 0.52 M 0 0.24 L 0.08 0.3 L 0.17 0.32 L 0.25 0.28 L 0.33 0.24 L 0.42 0.26 L 0.5 0.32",
    ),
    // grécke tau (časová konštanta dosky, R123)
    ('τ', 0.46, "M 0 0.7 L 0.46 0.7 M 0.2 0.7 L 0.2 0.12 L 0.26 0.02 L 0.36 0"),
    // krížik (zápis sa nepodaril) – mierne nepravidelný, aby sa nepoplietol so znamienkom ×
    ('✗', 0.56, "M 0.04 0.66 L 0.54 0.04 M 0.06 0.06 L 0.5 0.70"),
    // celá latinka (vlastník 13. 12.) – písmená bez skladania
    ('ȷ', 0.12, "M 0.12 0.7 L 0.12 -0.1 O -0.06 -0.1 0.18 0.2 0 -125"),
    ('ł', 0.26, "M 0.13 1 L 0.13 0 M 0 0.4 L 0.26 0.6"),
    ('Ł', 0.62, "M 0.12 1 L 0.12 0 L 0.62 0 M 0 0.42 L 0.3 0.62"),
    ('Đ', 0.82, "M 0.37 0 L 0.12 0 L 0.12 1 L 0.37 1 O 0.37 0.5 0.45 0.5 90 -90 M 0 0.5 L 0.32 0.5"),
    ('Ð', 0.82, "M 0.37 0 L 0.12 0 L 0.12 1 L 0.37 1 O 0.37 0.5 0.45 0.5 90 -90 M 0 0.5 L 0.32 0.5"),
    ('ð', 0.56, "O 0.28 0.35 0.28 0.35 0 360 M 0.53 0.5 L 0.44 0.8 L 0.24 1 M 0.16 0.8 L 0.48 0.96"),
    ('ħ', 0.64, "M 0.1 1 L 0.1 0 O 0.37 0.43 0.27 0.27 180 0 M 0.64 0.43 L 0.64 0 M 0 0.84 L 0.3 0.84"),
    ('Ħ', 0.82, "M 0.08 0 L 0.08 1 M 0.74 0 L 0.74 1 M 0.08 0.52 L 0.74 0.52 M 0 0.78 L 0.82 0.78"),
    (
        'ß',
        0.52,
        "M 0 0 L 0 0.78 O 0.23 0.78 0.23 0.22 180 0 M 0.46 0.78 L 0.24 0.58 O 0.24 0.29 0.28 0.29 90 -120",
    ),
    (
        'æ',
        1.0,
        "O 0.26 0.35 0.26 0.35 0 360 M 0.52 0.7 L 0.52 0 M 0.52 0.36 L 1 0.36 O 0.76 0.35 0.24 0.35 0 318",
    ),
    (
        'Æ',
        1.0,
        "M 0 0 L 0.45 1 L 1 1 M 0.45 1 L 0.45 0 L 1 0 M 0.45 0.52 L 0.92 0.52 M 0.16 0.34 L 0.45 0.34",
    ),
    ('œ', 1.06, "O 0.3 0.35 0.3 0.35 0 360 M 0.6 0.36 L 1.06 0.36 O 0.83 0.35 0.23 0.35 0 318"),
    ('Œ', 1.06, "O 0.5 0.5 0.5 0.5 90 270 M 1.06 1 L 0.5 1 L 0.5 0 L 1.06 0 M 0.5 0.52 L 0.98 0.52"),
    ('þ', 0.56, "M 0 1 L 0 -0.3 O 0.28 0.35 0.28 0.35 0 360"),
    ('Þ', 0.58, "M 0 0 L 0 1 M 0 0.82 L 0.32 0.82 O 0.32 0.55 0.26 0.27 90 -90 L 0 0.28"),
    ('ĸ', 0.54, "M 0 0.7 L 0 0 M 0.5 0.7 L 0 0.26 M 0.17 0.41 L 0.54 0"),
    (
        'ŋ',
        0.54,
        "M 0 0.7 L 0 0 O 0.27 0.43 0.27 0.27 180 0 M 0.54 0.43 L 0.54 -0.1 O 0.36 -0.1 0.18 0.2 0 -125",
    ),
    ('Ŋ', 0.68, "M 0 0 L 0 1 L 0.68 0 M 0.68 1 L 0.68 -0.05 O 0.48 -0.05 0.2 0.2 0 -125"),
    (
        'ĳ',
        0.3,
        "M 0 0 L 0 0.7 M 0 0.93 L 0 0.935 M 0.3 0.7 L 0.3 -0.1 O 0.12 -0.1 0.18 0.2 0 -125 M 0.3 0.93 L 0.3 0.935",
    ),
    ('Ĳ', 0.68, "M 0 0 L 0 1 M 0.68 1 L 0.68 0.3 O 0.43 0.3 0.25 0.3 0 -180"),
    ('ſ', 0.43, "M 0.12 0 L 0.12 0.8 O 0.31 0.8 0.19 0.2 180 50"),
    ('ŉ', 0.72, "M 0.04 1 L 0 0.78 M 0.18 0.7 L 0.18 0 O 0.45 0.43 0.27 0.27 180 0 M 0.72 0.43 L 0.72 0"),
    // typografia: úvodzovky, pomlčka, lomené úvodzovky, obrátené ! ?, mena a značky
    ('÷', 0.5, "M 0 0.4 L 0.5 0.4 M 0.25 0.62 L 0.25 0.625 M 0.25 0.18 L 0.25 0.185"),
    ('„', 0.24, "M 0.06 0.03 L 0 -0.16 M 0.24 0.03 L 0.18 -0.16"),
    ('‚', 0.06, "M 0.06 0.03 L 0 -0.16"),
    ('“', 0.24, "M 0 1 L 0.06 0.81 M 0.18 1 L 0.24 0.81"),
    ('”', 0.24, "M 0.06 1 L 0 0.81 M 0.24 1 L 0.18 0.81"),
    ('‘', 0.06, "M 0 1 L 0.06 0.81"),
    ('’', 0.06, "M 0.06 1 L 0 0.81"),
    ('—', 1.0, "M 0 0.4 L 1 0.4"),
    ('«', 0.4, "M 0.18 0.62 L 0 0.4 L 0.18 0.18 M 0.4 0.62 L 0.22 0.4 L 0.4 0.18"),
    ('»', 0.4, "M 0 0.62 L 0.18 0.4 L 0 0.18 M 0.22 0.62 L 0.4 0.4 L 0.22 0.18"),
    ('‹', 0.18, "M 0.18 0.62 L 0 0.4 L 0.18 0.18"),
    ('›', 0.18, "M 0 0.62 L 0.18 0.4 L 0 0.18"),
    ('¡', 0.0, "M 0 0.7 L 0 0.695 M 0 0.4 L 0 -0.3"),
    ('¿', 0.5, "O 0.25 -0.04 0.25 0.26 340 110 M 0.164 0.204 L 0.25 0.3 L 0.25 0.43 M 0.25 0.7 L 0.25 0.695"),
    ('€', 0.8, "O 0.46 0.5 0.4 0.5 40 320 M 0 0.6 L 0.5 0.6 M 0 0.4 L 0.46 0.4"),
    ('£', 0.56, "M 0.54 0 L 0.02 0 L 0.12 0.18 L 0.14 0.7 O 0.34 0.72 0.2 0.25 180 20 M 0 0.46 L 0.4 0.46"),
    ('©', 1.0, "O 0.5 0.5 0.5 0.5 0 360 O 0.52 0.5 0.2 0.24 45 315"),
    (
        '®',
        1.0,
        "O 0.5 0.5 0.5 0.5 0 360 M 0.36 0.24 L 0.36 0.76 L 0.52 0.76 O 0.52 0.65 0.12 0.11 90 -90 L 0.36 0.54 M 0.5 0.54 L 0.66 0.24",
    ),
    // návrh z Večernice: šípky, hviezdy, nota a znaky z popisov programu a z titulkov
    ('^', 0.4, "M 0 0.72 L 0.2 1 L 0.4 0.72"),
    ('`', 0.14, "M 0 1 L 0.14 0.83"),
    (
        '{',
        0.26,
        "M 0.26 1.04 L 0.17 1.0 L 0.13 0.9 L 0.13 0.55 L 0 0.42 L 0.13 0.29 L 0.13 -0.06 L 0.17 -0.16 L 0.26 -0.2",
    ),
    (
        '}',
        0.26,
        "M 0 1.04 L 0.09 1.0 L 0.13 0.9 L 0.13 0.55 L 0.26 0.42 L 0.13 0.29 L 0.13 -0.06 L 0.09 -0.16 L 0 -0.2",
    ),
    ('→', 0.72, "M 0 0.4 L 0.72 0.4 M 0.47 0.65 L 0.72 0.4 L 0.47 0.15"),
    ('←', 0.72, "M 0.72 0.4 L 0 0.4 M 0.25 0.65 L 0 0.4 L 0.25 0.15"),
    ('↑', 0.5, "M 0.25 0 L 0.25 0.8 M 0 0.55 L 0.25 0.8 L 0.5 0.55"),
    ('↓', 0.5, "M 0.25 0.8 L 0.25 0 M 0 0.25 L 0.25 0 L 0.5 0.25"),
    (
        '☆',
        0.76,
        "M 0.380 0.840 L 0.280 0.578 L -0.000 0.564 L 0.218 0.387 L 0.145 0.116 L 0.380 0.270 L 0.615 0.116 L 0.542 0.387 L 0.760 0.564 L 0.480 0.578 L 0.380 0.840",
    ),
    (
        '★',
        0.76,
        "M 0.380 0.840 L 0.280 0.578 L -0.000 0.564 L 0.218 0.387 L 0.145 0.116 L 0.380 0.270 L 0.615 0.116 L 0.542 0.387 L 0.760 0.564 L 0.480 0.578 L 0.380 0.840 M 0.380 0.728 L 0.308 0.539 L 0.106 0.529 L 0.264 0.402 L 0.211 0.207 L 0.380 0.318 L 0.549 0.207 L 0.496 0.402 L 0.654 0.529 L 0.452 0.539 L 0.380 0.728 M 0.380 0.616 L 0.336 0.501 L 0.213 0.494 L 0.309 0.417 L 0.277 0.298 L 0.380 0.365 L 0.483 0.298 L 0.451 0.417 L 0.547 0.494 L 0.424 0.501 L 0.380 0.616 M 0.38 0.44 L 0.38 0.445",
    ),
    ('♪', 0.5, "M 0.24 0.12 L 0.24 1 L 0.5 0.72 O 0.12 0.12 0.12 0.1 0 360 O 0.12 0.12 0.05 0.04 0 360"),
    (
        '½',
        0.8,
        "M 0.02 0.9 L 0.12 1 L 0.12 0.56 M 0.1 0 L 0.68 1 O 0.65 0.31 0.13 0.13 160 -40 M 0.75 0.226 L 0.52 0 L 0.8 0",
    ),
    ('²', 0.32, "O 0.16 0.87 0.14 0.13 160 -40 M 0.267 0.786 L 0.01 0.54 L 0.32 0.54"),
    ('³', 0.32, "O 0.15 0.885 0.13 0.115 150 -90 O 0.15 0.655 0.15 0.115 90 -150"),
    ('±', 0.56, "M 0 0.5 L 0.56 0.5 M 0.28 0.24 L 0.28 0.76 M 0 0.06 L 0.56 0.06"),
    (
        '§',
        0.44,
        "O 0.22 0.84 0.18 0.16 25 270 O 0.22 0.42 0.2 0.26 90 270 O 0.22 0.42 0.2 0.26 -90 90 O 0.22 0 0.18 0.16 90 -155",
    ),
    ('™', 0.78, "M 0 1 L 0.36 1 M 0.18 1 L 0.18 0.6 M 0.46 0.6 L 0.46 1 L 0.62 0.76 L 0.78 1 L 0.78 0.6"),
];

/// Znamienka diakritiky (súradnice voči kotve znamienka).
const AKUT: &str = "M -0.06 0 L 0.1 0.17";
const MAKCEN: &str = "M -0.14 0.16 L 0 0.03 L 0.14 0.16";
const VOKAN: &str = "M -0.14 0.03 L 0 0.16 L 0.14 0.03";
const BODKY: &str = "M -0.13 0.08 L -0.13 0.085 M 0.13 0.08 L 0.13 0.085";
const KRUZOK: &str = "O 0 0.09 0.08 0.08 0 360";
const APOSTROF: &str = "M 0.03 0.2 L -0.02 0";
// celá latinka (vlastník 13. 12.: poľské mená v Tvorcoch – „nesmie sa to diať nikde“)
const GRAVIS: &str = "M 0.06 0 L -0.1 0.17";
const TILDA: &str = "M -0.15 0.04 L -0.1 0.11 L -0.04 0.12 L 0.04 0.06 L 0.1 0.05 L 0.15 0.12";
const MAKRON: &str = "M -0.14 0.08 L 0.14 0.08";
const BREVE: &str = "O 0 0.15 0.13 0.11 180 360";
const BODKA: &str = "M 0 0.08 L 0 0.085";
const DVOJITY_AKUT: &str = "M -0.15 0 L -0.03 0.17 M 0.03 0 L 0.15 0.17";
/// Znamienka pod písmenom (kotva na základnej čiare): cédila, čiarka dole, ogonek (kotva na päte písmena).
const CEDILA: &str = "M 0 0 L 0 -0.07 L 0.07 -0.1 L 0.07 -0.17 L -0.05 -0.21";
const CIARKA_DOLE: &str = "M 0.02 -0.07 L -0.03 -0.22";
const OGONEK: &str = "M 0 0 L -0.07 -0.08 L -0.06 -0.17 L 0.05 -0.21";
/// Preškrtnutie (ø, Ø; kotva na základnej čiare v strede písmena).
const SIKMO_MALE: &str = "M -0.3 -0.04 L 0.3 0.74";
const SIKMO_VELKE: &str = "M -0.42 -0.04 L 0.42 1.04";
/// Vodorovná priečka (đ, ŧ, Ŧ).
const PRIECKA: &str = "M -0.13 0 L 0.13 0";

/// Kotva znamienka nad malým písmenom, nad vysokým písmenom (b, d, l …) a nad veľkým písmenom.
const NAD_MALYM: f32 = 0.84;
const NAD_VYSOKYM: f32 = 1.12;

/// Písmeno s diakritikou: (znak, základ, znamienko, x kotvy – `None` = stred, y kotvy, šírka navyše).
type Skladane = (char, char, &'static str, Option<f32>, f32, f32);

const SKLADANE: &[Skladane] = &[
    ('á', 'a', AKUT, None, NAD_MALYM, 0.0),
    ('ä', 'a', BODKY, None, NAD_MALYM, 0.0),
    ('č', 'c', MAKCEN, None, NAD_MALYM, 0.0),
    ('ď', 'd', APOSTROF, Some(0.7), 0.8, 0.14),
    ('é', 'e', AKUT, None, NAD_MALYM, 0.0),
    ('ě', 'e', MAKCEN, None, NAD_MALYM, 0.0),
    ('í', 'ı', AKUT, Some(0.0), NAD_MALYM, 0.0),
    ('ĺ', 'l', AKUT, Some(0.04), NAD_VYSOKYM, 0.0),
    ('ľ', 'l', APOSTROF, Some(0.16), 0.8, 0.07),
    ('ň', 'n', MAKCEN, None, NAD_MALYM, 0.0),
    ('ó', 'o', AKUT, None, NAD_MALYM, 0.0),
    ('ô', 'o', VOKAN, None, NAD_MALYM, 0.0),
    ('ö', 'o', BODKY, None, NAD_MALYM, 0.0),
    ('ŕ', 'r', AKUT, Some(0.18), NAD_MALYM, 0.0),
    ('ř', 'r', MAKCEN, Some(0.18), NAD_MALYM, 0.0),
    ('š', 's', MAKCEN, None, NAD_MALYM, 0.0),
    ('ť', 't', APOSTROF, Some(0.3), 0.76, 0.0),
    ('ú', 'u', AKUT, None, NAD_MALYM, 0.0),
    ('ů', 'u', KRUZOK, None, NAD_MALYM, 0.0),
    ('ü', 'u', BODKY, None, NAD_MALYM, 0.0),
    ('ý', 'y', AKUT, None, NAD_MALYM, 0.0),
    ('ž', 'z', MAKCEN, None, NAD_MALYM, 0.0),
    ('Á', 'A', AKUT, None, NAD_VYSOKYM, 0.0),
    ('Ä', 'A', BODKY, None, NAD_VYSOKYM, 0.0),
    ('Č', 'C', MAKCEN, None, NAD_VYSOKYM, 0.0),
    ('Ď', 'D', MAKCEN, Some(0.32), NAD_VYSOKYM, 0.0),
    ('É', 'E', AKUT, None, NAD_VYSOKYM, 0.0),
    ('Ě', 'E', MAKCEN, None, NAD_VYSOKYM, 0.0),
    ('Í', 'I', AKUT, Some(0.0), NAD_VYSOKYM, 0.0),
    ('Ĺ', 'L', AKUT, Some(0.1), NAD_VYSOKYM, 0.0),
    ('Ľ', 'L', APOSTROF, Some(0.24), 0.8, 0.0),
    ('Ň', 'N', MAKCEN, None, NAD_VYSOKYM, 0.0),
    ('Ó', 'O', AKUT, None, NAD_VYSOKYM, 0.0),
    ('Ô', 'O', VOKAN, None, NAD_VYSOKYM, 0.0),
    ('Ö', 'O', BODKY, None, NAD_VYSOKYM, 0.0),
    ('Ŕ', 'R', AKUT, Some(0.3), NAD_VYSOKYM, 0.0),
    ('Ř', 'R', MAKCEN, Some(0.3), NAD_VYSOKYM, 0.0),
    ('Š', 'S', MAKCEN, None, NAD_VYSOKYM, 0.0),
    ('Ť', 'T', MAKCEN, None, NAD_VYSOKYM, 0.0),
    ('Ú', 'U', AKUT, None, NAD_VYSOKYM, 0.0),
    ('Ů', 'U', KRUZOK, None, NAD_VYSOKYM, 0.0),
    ('Ü', 'U', BODKY, None, NAD_VYSOKYM, 0.0),
    ('Ý', 'Y', AKUT, None, NAD_VYSOKYM, 0.0),
    ('Ž', 'Z', MAKCEN, None, NAD_VYSOKYM, 0.0),
    ('à', 'a', GRAVIS, None, NAD_MALYM, 0.0),
    ('è', 'e', GRAVIS, None, NAD_MALYM, 0.0),
    ('ò', 'o', GRAVIS, None, NAD_MALYM, 0.0),
    ('ù', 'u', GRAVIS, None, NAD_MALYM, 0.0),
    ('ì', 'ı', GRAVIS, Some(0.0), NAD_MALYM, 0.0),
    ('À', 'A', GRAVIS, None, NAD_VYSOKYM, 0.0),
    ('È', 'E', GRAVIS, None, NAD_VYSOKYM, 0.0),
    ('Ò', 'O', GRAVIS, None, NAD_VYSOKYM, 0.0),
    ('Ù', 'U', GRAVIS, None, NAD_VYSOKYM, 0.0),
    ('Ì', 'I', GRAVIS, Some(0.0), NAD_VYSOKYM, 0.0),
    ('â', 'a', VOKAN, None, NAD_MALYM, 0.0),
    ('ê', 'e', VOKAN, None, NAD_MALYM, 0.0),
    ('û', 'u', VOKAN, None, NAD_MALYM, 0.0),
    ('ĉ', 'c', VOKAN, None, NAD_MALYM, 0.0),
    ('ĝ', 'g', VOKAN, None, NAD_MALYM, 0.0),
    ('ŝ', 's', VOKAN, None, NAD_MALYM, 0.0),
    ('ŵ', 'w', VOKAN, None, NAD_MALYM, 0.0),
    ('ŷ', 'y', VOKAN, None, NAD_MALYM, 0.0),
    ('î', 'ı', VOKAN, Some(0.0), NAD_MALYM, 0.0),
    ('ĵ', 'ȷ', VOKAN, Some(0.12), NAD_MALYM, 0.0),
    ('ĥ', 'h', VOKAN, Some(0.14), NAD_VYSOKYM, 0.0),
    ('Â', 'A', VOKAN, None, NAD_VYSOKYM, 0.0),
    ('Ê', 'E', VOKAN, None, NAD_VYSOKYM, 0.0),
    ('Û', 'U', VOKAN, None, NAD_VYSOKYM, 0.0),
    ('Ĉ', 'C', VOKAN, None, NAD_VYSOKYM, 0.0),
    ('Ĝ', 'G', VOKAN, None, NAD_VYSOKYM, 0.0),
    ('Ĥ', 'H', VOKAN, None, NAD_VYSOKYM, 0.0),
    ('Ŝ', 'S', VOKAN, None, NAD_VYSOKYM, 0.0),
    ('Ŵ', 'W', VOKAN, None, NAD_VYSOKYM, 0.0),
    ('Ŷ', 'Y', VOKAN, None, NAD_VYSOKYM, 0.0),
    ('Î', 'I', VOKAN, Some(0.0), NAD_VYSOKYM, 0.0),
    ('Ĵ', 'J', VOKAN, Some(0.5), NAD_VYSOKYM, 0.0),
    ('ã', 'a', TILDA, None, NAD_MALYM, 0.0),
    ('ñ', 'n', TILDA, None, NAD_MALYM, 0.0),
    ('õ', 'o', TILDA, None, NAD_MALYM, 0.0),
    ('ũ', 'u', TILDA, None, NAD_MALYM, 0.0),
    ('ĩ', 'ı', TILDA, Some(0.0), NAD_MALYM, 0.0),
    ('Ã', 'A', TILDA, None, NAD_VYSOKYM, 0.0),
    ('Ñ', 'N', TILDA, None, NAD_VYSOKYM, 0.0),
    ('Õ', 'O', TILDA, None, NAD_VYSOKYM, 0.0),
    ('Ũ', 'U', TILDA, None, NAD_VYSOKYM, 0.0),
    ('Ĩ', 'I', TILDA, Some(0.0), NAD_VYSOKYM, 0.0),
    ('ë', 'e', BODKY, None, NAD_MALYM, 0.0),
    ('ÿ', 'y', BODKY, None, NAD_MALYM, 0.0),
    ('ï', 'ı', BODKY, Some(0.0), NAD_MALYM, 0.0),
    ('Ë', 'E', BODKY, None, NAD_VYSOKYM, 0.0),
    ('Ÿ', 'Y', BODKY, None, NAD_VYSOKYM, 0.0),
    ('Ï', 'I', BODKY, Some(0.0), NAD_VYSOKYM, 0.0),
    ('å', 'a', KRUZOK, None, NAD_MALYM, 0.0),
    ('Å', 'A', KRUZOK, None, NAD_VYSOKYM, 0.0),
    ('ć', 'c', AKUT, None, NAD_MALYM, 0.0),
    ('ń', 'n', AKUT, None, NAD_MALYM, 0.0),
    ('ś', 's', AKUT, None, NAD_MALYM, 0.0),
    ('ź', 'z', AKUT, None, NAD_MALYM, 0.0),
    ('Ć', 'C', AKUT, None, NAD_VYSOKYM, 0.0),
    ('Ń', 'N', AKUT, None, NAD_VYSOKYM, 0.0),
    ('Ś', 'S', AKUT, None, NAD_VYSOKYM, 0.0),
    ('Ź', 'Z', AKUT, None, NAD_VYSOKYM, 0.0),
    ('ā', 'a', MAKRON, None, NAD_MALYM, 0.0),
    ('ē', 'e', MAKRON, None, NAD_MALYM, 0.0),
    ('ō', 'o', MAKRON, None, NAD_MALYM, 0.0),
    ('ū', 'u', MAKRON, None, NAD_MALYM, 0.0),
    ('ī', 'ı', MAKRON, Some(0.0), NAD_MALYM, 0.0),
    ('Ā', 'A', MAKRON, None, NAD_VYSOKYM, 0.0),
    ('Ē', 'E', MAKRON, None, NAD_VYSOKYM, 0.0),
    ('Ō', 'O', MAKRON, None, NAD_VYSOKYM, 0.0),
    ('Ū', 'U', MAKRON, None, NAD_VYSOKYM, 0.0),
    ('Ī', 'I', MAKRON, Some(0.0), NAD_VYSOKYM, 0.0),
    ('ă', 'a', BREVE, None, NAD_MALYM, 0.0),
    ('ĕ', 'e', BREVE, None, NAD_MALYM, 0.0),
    ('ğ', 'g', BREVE, None, NAD_MALYM, 0.0),
    ('ŏ', 'o', BREVE, None, NAD_MALYM, 0.0),
    ('ŭ', 'u', BREVE, None, NAD_MALYM, 0.0),
    ('ĭ', 'ı', BREVE, Some(0.0), NAD_MALYM, 0.0),
    ('Ă', 'A', BREVE, None, NAD_VYSOKYM, 0.0),
    ('Ĕ', 'E', BREVE, None, NAD_VYSOKYM, 0.0),
    ('Ğ', 'G', BREVE, None, NAD_VYSOKYM, 0.0),
    ('Ŏ', 'O', BREVE, None, NAD_VYSOKYM, 0.0),
    ('Ŭ', 'U', BREVE, None, NAD_VYSOKYM, 0.0),
    ('Ĭ', 'I', BREVE, Some(0.0), NAD_VYSOKYM, 0.0),
    ('ċ', 'c', BODKA, None, NAD_MALYM, 0.0),
    ('ė', 'e', BODKA, None, NAD_MALYM, 0.0),
    ('ġ', 'g', BODKA, None, NAD_MALYM, 0.0),
    ('ż', 'z', BODKA, None, NAD_MALYM, 0.0),
    ('Ċ', 'C', BODKA, None, NAD_VYSOKYM, 0.0),
    ('Ė', 'E', BODKA, None, NAD_VYSOKYM, 0.0),
    ('Ġ', 'G', BODKA, None, NAD_VYSOKYM, 0.0),
    ('Ż', 'Z', BODKA, None, NAD_VYSOKYM, 0.0),
    ('İ', 'I', BODKA, Some(0.0), NAD_VYSOKYM, 0.0),
    ('ő', 'o', DVOJITY_AKUT, None, NAD_MALYM, 0.0),
    ('ű', 'u', DVOJITY_AKUT, None, NAD_MALYM, 0.0),
    ('Ő', 'O', DVOJITY_AKUT, None, NAD_VYSOKYM, 0.0),
    ('Ű', 'U', DVOJITY_AKUT, None, NAD_VYSOKYM, 0.0),
    ('ç', 'c', CEDILA, Some(0.3), 0.0, 0.0),
    ('Ç', 'C', CEDILA, Some(0.42), 0.0, 0.0),
    ('ş', 's', CEDILA, Some(0.23), 0.0, 0.0),
    ('Ş', 'S', CEDILA, Some(0.3), 0.0, 0.0),
    ('ţ', 't', CEDILA, Some(0.22), 0.0, 0.0),
    ('Ţ', 'T', CEDILA, Some(0.33), 0.0, 0.0),
    ('ș', 's', CIARKA_DOLE, Some(0.23), 0.0, 0.0),
    ('Ș', 'S', CIARKA_DOLE, Some(0.3), 0.0, 0.0),
    ('ț', 't', CIARKA_DOLE, Some(0.22), 0.0, 0.0),
    ('Ț', 'T', CIARKA_DOLE, Some(0.33), 0.0, 0.0),
    ('ķ', 'k', CIARKA_DOLE, Some(0.27), 0.0, 0.0),
    ('Ķ', 'K', CIARKA_DOLE, Some(0.32), 0.0, 0.0),
    ('ļ', 'l', CIARKA_DOLE, Some(0.0), 0.0, 0.0),
    ('Ļ', 'L', CIARKA_DOLE, Some(0.26), 0.0, 0.0),
    ('ņ', 'n', CIARKA_DOLE, Some(0.27), 0.0, 0.0),
    ('Ņ', 'N', CIARKA_DOLE, Some(0.34), 0.0, 0.0),
    ('ŗ', 'r', CIARKA_DOLE, Some(0.0), 0.0, 0.0),
    ('Ŗ', 'R', CIARKA_DOLE, Some(0.0), 0.0, 0.0),
    ('Ģ', 'G', CIARKA_DOLE, Some(0.42), 0.0, 0.0),
    ('ģ', 'g', APOSTROF, Some(0.3), 0.78, 0.0),
    ('ą', 'a', OGONEK, Some(0.54), 0.0, 0.0),
    ('Ą', 'A', OGONEK, Some(0.68), 0.0, 0.0),
    ('ę', 'e', OGONEK, Some(0.38), 0.0, 0.0),
    ('Ę', 'E', OGONEK, Some(0.46), 0.0, 0.0),
    ('į', 'i', OGONEK, Some(0.0), 0.0, 0.0),
    ('Į', 'I', OGONEK, Some(0.0), 0.0, 0.0),
    ('ų', 'u', OGONEK, Some(0.52), 0.0, 0.0),
    ('Ų', 'U', OGONEK, Some(0.44), 0.0, 0.0),
    ('ø', 'o', SIKMO_MALE, None, 0.0, 0.0),
    ('Ø', 'O', SIKMO_VELKE, None, 0.0, 0.0),
    ('đ', 'd', PRIECKA, Some(0.56), 0.86, 0.1),
    ('ŧ', 't', PRIECKA, Some(0.12), 0.42, 0.0),
    ('Ŧ', 'T', PRIECKA, Some(0.33), 0.5, 0.0),
    ('ŀ', 'l', BODKA, Some(0.2), 0.42, 0.08),
    ('Ŀ', 'L', BODKA, Some(0.3), 0.42, 0.0),
];

type Bod = [f32; 2];

/// Znak: šírka kresby a ťahy (lomené čiary) v jednotkách výšky veľkého písmena.
#[derive(Debug, Clone)]
struct Znak {
    sirka: f32,
    tahy: Vec<Vec<Bod>>,
}

/// Prevedie zápis ťahov na lomené čiary; oblúky sa rozložia na krátke úsečky.
fn tahy(zapis: &str, posun: Bod) -> Vec<Vec<Bod>> {
    let t: Vec<&str> = zapis.split_whitespace().collect();
    let cislo = |i: usize| -> f32 { t.get(i).and_then(|s| s.parse().ok()).unwrap_or(0.0) };
    let mut out: Vec<Vec<Bod>> = Vec::new();
    let mut i = 0;
    while i < t.len() {
        match t[i] {
            "M" => {
                out.push(vec![[cislo(i + 1) + posun[0], cislo(i + 2) + posun[1]]]);
                i += 3;
            }
            "L" => {
                let b = [cislo(i + 1) + posun[0], cislo(i + 2) + posun[1]];
                match out.last_mut() {
                    Some(c) => c.push(b),
                    None => out.push(vec![b]),
                }
                i += 3;
            }
            "O" => {
                let (sx, sy, rx, ry) = (cislo(i + 1), cislo(i + 2), cislo(i + 3), cislo(i + 4));
                let (od, po) = (cislo(i + 5), cislo(i + 6));
                let n = (((po - od).abs() / 7.5).ceil() as usize).max(2);
                out.push(
                    (0..=n)
                        .map(|k| {
                            let u = (od + (po - od) * k as f32 / n as f32).to_radians();
                            [sx + rx * u.cos() + posun[0], sy + ry * u.sin() + posun[1]]
                        })
                        .collect(),
                );
                i += 7;
            }
            _ => i += 1,
        }
    }
    out
}

/// Vykreslený znak: krytie 0–255, počiatok znaku (ľavý koniec základnej čiary) je v bode (`ox`, `oy`).
#[derive(Debug)]
struct Maska {
    sirka: usize,
    vyska: usize,
    ox: i32,
    oy: i32,
    kryt: Vec<u8>,
}

/// Kľúč pamäte znakov: znak, veľkosť, hrúbka a sklon (bity `f32`).
type KlucMasky = (char, u32, u32, u32);

/// Písmo STONKA s pamäťou vykreslených znakov.
#[derive(Debug)]
pub struct Pismo {
    znaky: HashMap<char, Znak>,
    /// Už spočítané dvojice znakov – [`Pismo::dvojica`] (text sa meria často, tvary sa nemenia).
    dvojice: RefCell<dvojice::PamatDvojic>,
    pamat: RefCell<HashMap<KlucMasky, Rc<Maska>>>,
}

impl Default for Pismo {
    fn default() -> Self {
        Pismo::stonka()
    }
}

impl Pismo {
    /// Písmo STONKA so všetkými znakmi.
    pub fn stonka() -> Pismo {
        let mut znaky: HashMap<char, Znak> =
            ZNAKY.iter().map(|&(c, sirka, z)| (c, Znak { sirka, tahy: tahy(z, [0.0, 0.0]) })).collect();
        for &(c, zaklad, znamienko, x, y, navyse) in SKLADANE {
            let z = &znaky[&zaklad];
            let kotva = [x.unwrap_or(z.sirka / 2.0), y];
            let mut tahy_znaku = z.tahy.clone();
            tahy_znaku.extend(tahy(znamienko, kotva));
            let sirka = z.sirka + navyse;
            znaky.insert(c, Znak { sirka, tahy: tahy_znaku });
        }
        Pismo { znaky, dvojice: RefCell::default(), pamat: RefCell::new(HashMap::new()) }
    }

    /// Má písmo tento znak? (Neznámy znak sa nakreslí ako „?“.)
    pub fn ma(&self, c: char) -> bool {
        self.znaky.contains_key(&c)
    }

    fn znak(&self, c: char) -> &Znak {
        self.znaky.get(&c).unwrap_or(&self.znaky[&'?'])
    }

    /// **H411:** text, ako sa nakreslí – znaky, ktoré písmo nemá, prepísané do latinky ([`prepis::prepis`]: hangul,
    /// kana, azbuka, gréčtina). Bežný text (len znaky písma) sa nekopíruje; latinka (pod U+0370) sa ani nehľadá
    /// v tabuľke – rýchla cesta pri každom meraní.
    pub fn do_pisma<'a>(&self, t: &'a str) -> std::borrow::Cow<'a, str> {
        if t.chars().all(|c| ((c as u32) < 0x0300 && c != '\u{ad}') || self.ma(c)) {
            return std::borrow::Cow::Borrowed(t);
        }
        let mut z = String::with_capacity(t.len());
        for c in t.chars() {
            match c {
                // neviditeľné: voliteľný spojovník, nulové medzery, smer textu, BOM, voľba podoby znaku
                '\u{ad}'
                | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{2064}'
                | '\u{feff}'
                | '\u{fe00}'..='\u{fe0f}' => {}
                '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{205f}' => z.push('\u{a0}'),
                '\u{2010}' | '\u{2011}' => z.push('-'),
                '\u{2032}' => z.push('\''),
                '\u{2033}' => z.push('"'),
                '\u{300}'..='\u{36f}' => {
                    let hotovy = z.chars().next_back().and_then(|p| zloz(p, c));
                    if let Some(h) = hotovy {
                        z.pop();
                        z.push(h);
                    }
                }
                _ => z.push(c),
            }
        }
        std::borrow::Cow::Owned(if z.chars().all(|c| (c as u32) < 0x0370 || self.ma(c)) {
            z
        } else {
            prepis::prepis(&z, |c| self.ma(c))
        })
    }

    /// **H411:** každý znak textu má písmo – bez prepisu (medzery sa nerátajú).
    pub fn zobrazi(&self, t: &str) -> bool {
        t.chars().all(|c| c.is_whitespace() || self.ma(c))
    }

    /// Posun pera za znakom (v bodoch obrazu) pri výške veľkého písmena `velkost` a hrúbke ťahu `hrubka`.
    pub fn posun(&self, c: char, velkost: f32, hrubka: f32) -> f32 {
        self.znak(c).sirka * velkost + hrubka + 0.14 * velkost
    }

    /// Šírka textu v bodoch obrazu (s medzerami podľa tvaru písmen – [`Pismo::dvojica`]).
    pub fn sirka(&self, text: &str, velkost: f32, hrubka: f32) -> f32 {
        let text = self.do_pisma(text);
        let mut znaky = text.chars().peekable();
        let mut s = 0.0;
        while let Some(c) = znaky.next() {
            s += self.posun_v_texte(c, znaky.peek().copied(), velkost, hrubka);
        }
        if text.is_empty() { 0.0 } else { s - 0.14 * velkost }
    }

    /// Skráti text tak, aby sa zmestil do šírky `max` (na konci pridá „…“).
    pub fn skrat(&self, text: &str, max: f32, velkost: f32, hrubka: f32) -> String {
        let text = &*self.do_pisma(text);
        if self.sirka(text, velkost, hrubka) <= max {
            return text.to_string();
        }
        let tri_bodky = self.posun('…', velkost, hrubka);
        let mut s = String::new();
        // w = posun pera za ponechanými znakmi bez úpravy medzery za posledným (tá závisí od toho, čo nasleduje)
        let (mut w, mut pred) = (0.0, None);
        for c in text.chars() {
            let k = pred.map_or(0.0, |p| self.dvojica(p, Some(c)) * velkost);
            let p = self.posun(c, velkost, hrubka);
            if w + k + p + self.dvojica(c, Some('…')) * velkost + tri_bodky > max {
                break;
            }
            w += k + p;
            s.push(c);
            pred = Some(c);
        }
        s.trim_end().to_string() + "…"
    }

    fn maska(&self, c: char, velkost: f32, hrubka: f32, sklon: f32) -> Rc<Maska> {
        let kluc = (c, velkost.to_bits(), hrubka.to_bits(), sklon.to_bits());
        if let Some(m) = self.pamat.borrow().get(&kluc) {
            return m.clone();
        }
        let m = Rc::new(vykresli(self.znak(c), velkost, hrubka, sklon));
        self.pamat.borrow_mut().insert(kluc, m.clone());
        m
    }

    /// Počet znakov v pamäti (na skúšky a meranie).
    pub fn v_pamati(&self) -> usize {
        self.pamat.borrow().len()
    }
}

/// Kus ťahu znaku na vektorové kreslenie (PDF, SVG) – v jednotkách výšky veľkého písmena, os y nahor, počiatok
/// na ľavom konci základnej čiary. Oblúky ostávajú oblúkmi (kreslič ich nahradí krivkami, napr. Bézierovými).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kus {
    /// Začiatok novej lomenej čiary v bode (x, y).
    Zaciatok(f32, f32),
    /// Úsečka z posledného bodu do bodu (x, y).
    Usecka(f32, f32),
    /// Oblúk elipsy (začína novú čiaru): stred (`sx`, `sy`), polosi `rx`, `ry`, od uhla `od` po uhol `po`
    /// (stupne, proti smeru hodinových ručičiek – rovnako ako zápis `O` v tabuľke znakov).
    Obluk { sx: f32, sy: f32, rx: f32, ry: f32, od: f32, po: f32 },
}

/// Zápis ťahov (`M`, `L`, `O`) → kusy bez rozkladu oblúkov.
fn kusy_zapisu(zapis: &str, posun: Bod) -> Vec<Kus> {
    let t: Vec<&str> = zapis.split_whitespace().collect();
    let cislo = |i: usize| -> f32 { t.get(i).and_then(|s| s.parse().ok()).unwrap_or(0.0) };
    let mut out = Vec::new();
    let mut i = 0;
    while i < t.len() {
        match t[i] {
            "M" => {
                out.push(Kus::Zaciatok(cislo(i + 1) + posun[0], cislo(i + 2) + posun[1]));
                i += 3;
            }
            "L" => {
                let (x, y) = (cislo(i + 1) + posun[0], cislo(i + 2) + posun[1]);
                out.push(if out.is_empty() { Kus::Zaciatok(x, y) } else { Kus::Usecka(x, y) });
                i += 3;
            }
            "O" => {
                out.push(Kus::Obluk {
                    sx: cislo(i + 1) + posun[0],
                    sy: cislo(i + 2) + posun[1],
                    rx: cislo(i + 3),
                    ry: cislo(i + 4),
                    od: cislo(i + 5),
                    po: cislo(i + 6),
                });
                i += 7;
            }
            _ => i += 1,
        }
    }
    out
}

impl Pismo {
    /// Šírka kresby znaku a jeho ťahy ako úsečky a oblúky – na vektorové kreslenie (PDF, SVG) v ľubovoľnej
    /// veľkosti. Neznámy znak je „?“. Posun pera za znakom je rovnaký ako pri kreslení na plátno ([`Pismo::posun`]).
    pub fn kusy(&self, c: char) -> (f32, Vec<Kus>) {
        let c = if self.ma(c) { c } else { '?' };
        if let Some(&(_, sirka, zapis)) = ZNAKY.iter().find(|z| z.0 == c) {
            return (sirka, kusy_zapisu(zapis, [0.0, 0.0]));
        }
        match SKLADANE.iter().find(|z| z.0 == c) {
            Some(&(_, zaklad, znamienko, x, y, navyse)) => {
                let (sirka, mut v) = self.kusy(zaklad);
                v.extend(kusy_zapisu(znamienko, [x.unwrap_or(sirka / 2.0), y]));
                (sirka + navyse, v)
            }
            None => (0.0, Vec::new()),
        }
    }
}

/// Písmeno + samostatné znamienko (rozložený zápis Unicode, napr. názvy súborov z Macu) → jeden znak z tabuľky.
fn zloz(zaklad: char, znamienko: char) -> Option<char> {
    let podoby: &[&str] = match znamienko {
        '\u{300}' => &[GRAVIS],
        '\u{301}' => &[AKUT],
        '\u{302}' => &[VOKAN],
        '\u{303}' => &[TILDA],
        '\u{304}' => &[MAKRON],
        '\u{306}' => &[BREVE],
        '\u{307}' => &[BODKA],
        '\u{308}' => &[BODKY],
        '\u{30a}' => &[KRUZOK],
        '\u{30b}' => &[DVOJITY_AKUT],
        '\u{30c}' => &[MAKCEN, APOSTROF],
        '\u{326}' => &[CIARKA_DOLE],
        '\u{327}' => &[CEDILA, CIARKA_DOLE, APOSTROF],
        '\u{328}' => &[OGONEK],
        _ => return None,
    };
    let z = match zaklad {
        'i' if znamienko != '\u{328}' => 'ı',
        'j' => 'ȷ',
        z => z,
    };
    podoby.iter().find_map(|p| SKLADANE.iter().find(|s| s.1 == z && s.2 == *p).map(|s| s.0))
}

/// Vzdialenosť bodu od úsečky.
fn vzdialenost(p: Bod, a: Bod, b: Bod) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let d2 = dx * dx + dy * dy;
    let t = if d2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / d2).clamp(0.0, 1.0) } else { 0.0 };
    let (x, y) = (a[0] + t * dx - p[0], a[1] + t * dy - p[1]);
    (x * x + y * y).sqrt()
}

fn vykresli(z: &Znak, velkost: f32, hrubka: f32, sklon: f32) -> Maska {
    let r = hrubka / 2.0;
    // šikmý rez: x + y · sklon (pri sklone 0 bez zmeny)
    let skos = |b: &Bod| [b[0] + b[1] * sklon, b[1]];
    let body = z.tahy.iter().flatten().map(skos);
    let (mut x0, mut x1, mut y0, mut y1) = (0.0f32, z.sirka, 0.0f32, 0.0f32);
    for b in body {
        x0 = x0.min(b[0]);
        x1 = x1.max(b[0]);
        y0 = y0.min(b[1]);
        y1 = y1.max(b[1]);
    }
    // okraj masky: bodky o štvrtinu hrubšie (r · 1,25), vľavo a hore aj posadenie na mriežku (pol bodu)
    let ox = (-x0 * velkost + r * 1.25 + 1.5).ceil() as i32;
    let oy = (y1 * velkost + r * 1.25 + 1.5).ceil() as i32;
    let sirka = (ox as f32 + x1 * velkost + r * 1.25 + 1.0).ceil() as usize;
    let vyska = (oy as f32 - y0 * velkost + r * 1.25 + 1.0).ceil() as usize;
    // úsečky v bodoch masky (os y nadol)
    // posadenie na mriežku: ťah nepárnej hrúbky (≈ 1, 3, 5 bodov) má stred v strede bodu, nie na jeho hrane.
    // H461: posun doľava a hore – vpravo ostane kresba v nameranej šírke (ďalší kus textu za ňou sa nedotkne;
    // pri posune doprava presahoval pri 720p vyhladený ťah do ďalšieho kusu – skúška kontrastu S3 detailu)
    let m0 = if (hrubka.round().max(1.0) as i32) % 2 == 1 { 0.5 } else { 0.0 };
    let mut usecky: Vec<(Bod, Bod, f32)> = Vec::new();
    for tah in &z.tahy {
        let m: Vec<Bod> = tah
            .iter()
            .map(skos)
            .map(|b| [ox as f32 - m0 + b[0] * velkost, oy as f32 - m0 - b[1] * velkost])
            .collect();
        // bodka (veľmi krátky ťah) je o štvrtinu hrubšia ako ťah, inak pôsobí menšia
        let bodka = tah.iter().all(|b| (b[0] - tah[0][0]).abs() + (b[1] - tah[0][1]).abs() < 0.02);
        let r = if bodka { r * 1.25 } else { r };
        if m.len() == 1 {
            usecky.push((m[0], m[0], r));
        }
        usecky.extend(m.windows(2).map(|w| (w[0], w[1], r)));
    }
    let mut kryt = vec![0u8; sirka * vyska];
    for &(a, b, r) in &usecky {
        // len body v okolí úsečky
        let bx0 = (a[0].min(b[0]) - r - 1.0).floor().max(0.0) as usize;
        let bx1 = ((a[0].max(b[0]) + r + 1.0).ceil() as usize).min(sirka);
        let by0 = (a[1].min(b[1]) - r - 1.0).floor().max(0.0) as usize;
        let by1 = ((a[1].max(b[1]) + r + 1.0).ceil() as usize).min(vyska);
        for y in by0..by1 {
            for x in bx0..bx1 {
                let d = vzdialenost([x as f32 + 0.5, y as f32 + 0.5], a, b);
                let k = ((r + 0.5 - d).clamp(0.0, 1.0) * 255.0).round() as u8;
                let bunka = &mut kryt[y * sirka + x];
                *bunka = (*bunka).max(k);
            }
        }
    }
    Maska { sirka, vyska, ox, oy, kryt }
}

/// Krytie svetlého textu: krytie^0,7 – čiastočne zakryté body svetlého písma na tmavom by inak pohasli.
const SVETLE: [u8; 256] = [
    0, 5, 9, 11, 14, 16, 18, 21, 23, 25, 26, 28, 30, 32, 33, 35, 37, 38, 40, 41, 43, 44, 46, 47, 49, 50, 52,
    53, 54, 56, 57, 58, 60, 61, 62, 64, 65, 66, 67, 69, 70, 71, 72, 73, 75, 76, 77, 78, 79, 80, 82, 83, 84,
    85, 86, 87, 88, 89, 90, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109,
    110, 111, 112, 113, 114, 115, 116, 117, 118, 119, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129, 130,
    131, 131, 132, 133, 134, 135, 136, 137, 138, 139, 140, 141, 142, 142, 143, 144, 145, 146, 147, 148, 149,
    150, 150, 151, 152, 153, 154, 155, 156, 157, 157, 158, 159, 160, 161, 162, 163, 163, 164, 165, 166, 167,
    168, 168, 169, 170, 171, 172, 173, 173, 174, 175, 176, 177, 178, 178, 179, 180, 181, 182, 182, 183, 184,
    185, 186, 186, 187, 188, 189, 190, 190, 191, 192, 193, 194, 194, 195, 196, 197, 197, 198, 199, 200, 201,
    201, 202, 203, 204, 204, 205, 206, 207, 208, 208, 209, 210, 211, 211, 212, 213, 214, 214, 215, 216, 217,
    217, 218, 219, 220, 220, 221, 222, 223, 223, 224, 225, 226, 226, 227, 228, 228, 229, 230, 231, 231, 232,
    233, 234, 234, 235, 236, 237, 237, 238, 239, 239, 240, 241, 242, 242, 243, 244, 244, 245, 246, 247, 247,
    248, 249, 249, 250, 251, 251, 252, 253, 254, 254, 255,
];

/// Farba 0xRRGGBB.
pub type Farba = u32;

/// Zmieša dve farby v pomere `a` (0–255 = 0–100 % farby `f`).
///
/// H84: `#[inline]` – volá sa pre každý bod kreslenia aj z iných balíkov (kreslič, OSD); bez neho sa medzi balíkmi
/// nevloží a volanie stojí viac ako samotný výpočet.
///
/// V každom kanáli `(x · (255 − a) + y · a + 127) / 255`. Bez delenia: v / 255 = (v + 1 + (v >> 8)) >> 8 pre každé
/// v ≤ 65 534 (tu najviac 255 · 255 + 127) a červená s modrou naraz v dvoch 16-bitových poliach jedného u32
/// (súčty ≤ 65 407 do susedného poľa nepretečú) – bit po bite to isté (skúška `zmiesaj_ako_delenie`, všetkých
/// 256³ kombinácií x, y, a).
#[inline]
pub fn zmiesaj(p: Farba, f: Farba, a: u8) -> Farba {
    if a == 255 {
        return f;
    }
    let a = a as u32;
    let na = 255 - a;
    let rb = (p & 0x00FF_00FF) * na + (f & 0x00FF_00FF) * a + 0x007F_007F;
    let rb = ((rb + 0x0001_0001 + ((rb >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF;
    let g = ((p >> 8) & 0xFF) * na + ((f >> 8) & 0xFF) * a + 127;
    let g = (g + 1 + (g >> 8)) >> 8;
    rb | g << 8
}

/// Plátno: obraz v pamäti (0xRRGGBB po riadkoch).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Platno {
    pub sirka: usize,
    pub vyska: usize,
    pub body: Vec<Farba>,
}

impl Platno {
    pub fn nove(sirka: usize, vyska: usize, farba: Farba) -> Platno {
        Platno { sirka, vyska, body: vec![farba; sirka * vyska] }
    }

    /// Vyplní obdĺžnik (orezaný na plátno).
    pub fn vypln(&mut self, x: i32, y: i32, w: i32, h: i32, farba: Farba) {
        let (x0, y0) = (x.max(0) as usize, y.max(0) as usize);
        let x1 = ((x + w).max(0) as usize).min(self.sirka);
        let y1 = ((y + h).max(0) as usize).min(self.vyska);
        for r in y0..y1 {
            if x0 < x1 {
                self.body[r * self.sirka + x0..r * self.sirka + x1].fill(farba);
            }
        }
    }

    /// Nakreslí text; `x` je začiatok, `zakladna` je základná čiara. Vráti koniec textu.
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        pismo: &Pismo,
        text: &str,
        x: f32,
        zakladna: f32,
        velkost: f32,
        hrubka: f32,
        farba: Farba,
    ) -> f32 {
        self.text_so_sklonom(pismo, text, x, zakladna, velkost, hrubka, farba, 0.0)
    }

    /// Nakreslí text šikmým rezom so sklonom `sklon` (napr. [`SKLON_KURZIVY`]); posun pera ako pri [`Platno::text`].
    #[allow(clippy::too_many_arguments)]
    pub fn text_so_sklonom(
        &mut self,
        pismo: &Pismo,
        text: &str,
        x: f32,
        zakladna: f32,
        velkost: f32,
        hrubka: f32,
        farba: Farba,
        sklon: f32,
    ) -> f32 {
        let orez = (0, 0, self.sirka as i32, self.vyska as i32);
        self.text_v_orezi(pismo, text, x, zakladna, (velkost, hrubka, sklon), farba, orez)
    }

    /// H84: ako [`Platno::text_so_sklonom`] (`rez` = veľkosť, hrúbka, sklon), ale mení len body v obdĺžniku `orez`
    /// (x0, y0, x1, y1 v obrazových bodoch, bez x1 a y1) – prekreslenie výrezu roviny OSD. Body vnútri sú bod po bode
    /// rovnaké ako pri kreslení celého textu.
    #[allow(clippy::too_many_arguments)]
    pub fn text_v_orezi(
        &mut self,
        pismo: &Pismo,
        text: &str,
        x: f32,
        zakladna: f32,
        (velkost, hrubka, sklon): (f32, f32, f32),
        farba: Farba,
        orez: (i32, i32, i32, i32),
    ) -> f32 {
        let (ox0, oy0) = (orez.0.max(0), orez.1.max(0));
        let (ox1, oy1) = (orez.2.min(self.sirka as i32), orez.3.min(self.vyska as i32));
        let mut pero = x;
        let y = zakladna.round() as i32;
        // H411: hangul, kana, azbuka, gréčtina prepísané do latinky (ako pri meraní – `Pismo::sirka`)
        let text = pismo.do_pisma(text);
        let svetly = (farba >> 16 & 0xFF) * 3 + (farba >> 8 & 0xFF) * 6 + (farba & 0xFF) > 1400;
        let mut znaky = text.chars().peekable();
        while let Some(c) = znaky.next() {
            if c != ' ' && c != '\u{a0}' {
                let m = pismo.maska(c, velkost, hrubka, sklon);
                let (dx, dy) = (pero.round() as i32 - m.ox, y - m.oy);
                // stĺpce masky v orezaní raz pre znak (tie isté body ako skúška každého bodu)
                let mx0 = (ox0 - dx).clamp(0, m.sirka as i32) as usize;
                let mx1 = (ox1 - dx).clamp(mx0 as i32, m.sirka as i32) as usize;
                for my in 0..m.vyska {
                    let py = dy + my as i32;
                    if py < oy0 || py >= oy1 || mx0 >= mx1 {
                        continue;
                    }
                    let kryt = &m.kryt[my * m.sirka + mx0..my * m.sirka + mx1];
                    let i0 = py as usize * self.sirka + (dx + mx0 as i32) as usize;
                    for (b, &a) in self.body[i0..i0 + kryt.len()].iter_mut().zip(kryt) {
                        if a != 0 {
                            let a = if svetly { SVETLE[a as usize] } else { a };
                            *b = zmiesaj(*b, farba, a);
                        }
                    }
                }
            }
            pero += pismo.posun_v_texte(c, znaky.peek().copied(), velkost, hrubka);
        }
        pero - 0.14 * velkost
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// `zmiesaj` = pôvodný vzorec s delením v každom kanáli – všetky x, y, a (256³) v každom kanáli a náhodné
    /// celé body aj s horným bajtom.
    #[test]
    fn zmiesaj_ako_delenie() {
        let povodny = |p: Farba, f: Farba, a: u8| -> Farba {
            if a == 255 {
                return f;
            }
            let a = a as u32;
            let kanal = |s: u32| -> u32 {
                let (x, y) = ((p >> s) & 0xFF, (f >> s) & 0xFF);
                ((x * (255 - a) + y * a + 127) / 255) << s
            };
            kanal(16) | kanal(8) | kanal(0)
        };
        for a in 0..=255u8 {
            for x in 0..=255u32 {
                for y in 0..=255u32 {
                    // tri kanály naraz s rôznymi hodnotami (každá trojica x, y sa objaví v každom kanáli)
                    let p = x << 16 | (255 - x) << 8 | (x ^ 0x5A);
                    let f = y << 16 | (y ^ 0xA5) << 8 | (255 - y);
                    assert_eq!(zmiesaj(p, f, a), povodny(p, f, a), "{p:06x} {f:06x} {a}");
                }
            }
        }
        let mut st = 7u64;
        for _ in 0..1_000_000 {
            st = st.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            let (p, f, a) = ((st >> 32) as u32, st as u32, (st >> 24) as u8);
            assert_eq!(zmiesaj(p, f, a), povodny(p, f, a), "{p:08x} {f:08x} {a}");
        }
    }

    const ABECEDA: &str = "AÁÄBCČDĎEÉĚFGHIÍJKLĹĽMNŇOÓÔÖPQRŔŘSŠTŤUÚŮÜVWXYÝZŽ\
        aáäbcčdďeéěfghiíjklĺľmnňoóôöpqrŕřsštťuúůüvwxyýzž0123456789.,:;-–+=/()[]<>%°!?\"'_×·•*#…✓✗≈τ";
    /// Celá latinka: Latin-1 a Latin Extended-A (U+00C0–U+017F okrem ×), rumunské ș ț, úvodzovky, pomlčky, značky.
    const CELA_LATINKA: &str = "ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖØÙÚÛÜÝÞßàáâãäåæçèéêëìíîïðñòóôõö÷øùúûü\
        ýþÿĀāĂăĄąĆćĈĉĊċČčĎďĐđĒēĔĕĖėĘęĚěĜĝĞğĠġĢģĤĥĦħĨĩĪīĬĭĮįİıĲĳĴĵĶķĸ\
        ĹĺĻļĽľĿŀŁłŃńŅņŇňŉŊŋŌōŎŏŐőŒœŔŕŖŗŘřŚśŜŝŞşŠšŢţŤťŦŧŨũŪūŬŭŮůŰűŲųŴ\
        ŵŶŷŸŹźŻżŽžſȘșȚț„“”‚‘’—«»‹›¡¿€£©®™÷";

    fn plocha(p: &Platno, pozadie: Farba) -> usize {
        p.body.iter().filter(|&&b| b != pozadie).count()
    }

    #[test]
    fn kurziva_je_skosena_a_bez_sklonu_rovnaka() {
        let pismo = Pismo::stonka();
        // sklon 0 = obyčajný text bod po bode
        let mut a = Platno::nove(200, 80, 0);
        let mut b = Platno::nove(200, 80, 0);
        a.text(&pismo, "Hory 12", 10.0, 60.0, 30.0, 3.0, 0xFFFFFF);
        b.text_so_sklonom(&pismo, "Hory 12", 10.0, 60.0, 30.0, 3.0, 0xFFFFFF, 0.0);
        assert!(a.body == b.body);
        // „I“ v kurzíve: ťažisko horného riadku je vpravo od dolného o ≈ sklon · výška
        let mut k = Platno::nove(80, 80, 0);
        let koniec = k.text_so_sklonom(&pismo, "I", 20.0, 60.0, 40.0, 4.0, 0xFFFFFF, SKLON_KURZIVY);
        assert_eq!(koniec, a_koniec(&pismo, "I"), "posun pera rovnaký ako bez sklonu");
        let tazisko = |r: usize| {
            let riadok = &k.body[r * 80..(r + 1) * 80];
            let (s, n) =
                riadok.iter().enumerate().filter(|(_, b)| **b != 0).fold((0.0, 0.0), |(s, n), (x, b)| {
                    (s + x as f32 * (b & 0xFF) as f32, n + (b & 0xFF) as f32)
                });
            s / n
        };
        let posun = tazisko(60 - 36) - tazisko(60 - 4);
        assert!((posun - SKLON_KURZIVY * 32.0).abs() < 2.0, "posun {posun}");
    }

    /// Návrh z Večernice: rozdielne I a l, číslice rovnakej šírky, rozložená diakritika, neviditeľné znaky, medzery.
    #[test]
    fn navrh_vecernice() {
        let pismo = Pismo::stonka();
        let obraz = |t: &str| {
            let mut p = Platno::nove(40, 60, 0);
            p.text(&pismo, t, 10.0, 40.0, 28.0, 2.35, 0xFFFFFF);
            p
        };
        assert!(obraz("I") != obraz("l"), "I a l sa musia líšiť");
        for c in '0'..='9' {
            assert_eq!(pismo.posun(c, 20.0, 2.0), pismo.posun('0', 20.0, 2.0), "číslica {c}");
        }
        assert_eq!(pismo.do_pisma("C\u{30c}ernobyl\u{30c} i\u{301} u\u{30a} d\u{30c}"), "Černobyľ í ů ď");
        assert_eq!(pismo.do_pisma("mäk\u{ad}ký\u{200b} 10\u{202f}000"), "mäkký 10\u{a0}000");
        assert!(matches!(pismo.do_pisma("Žltý kôň – 20:15"), std::borrow::Cow::Borrowed(_)));
        assert_eq!(pismo.dvojica('n', Some('n')), 0.0);
        assert_eq!(pismo.dvojica('1', Some('1')), 0.0);
        assert!(pismo.dvojica('T', Some('o')) < -0.05 && pismo.dvojica('ľ', Some('a')) < -0.02);
        for a in ABECEDA.chars() {
            for b in ABECEDA.chars() {
                assert!((-0.12..=0.0).contains(&pismo.dvojica(a, Some(b))), "{a}{b}");
            }
        }
        // zvislý ťah hrúbky okolo 1 bodu má jeden plný stĺpec bodov
        let mut p = Platno::nove(40, 40, 0);
        p.text(&pismo, "I", 10.0, 30.0, 12.0, 1.1, 0xFFFFFF);
        assert!(p.body[24 * 40..25 * 40].contains(&0xFFFFFF), "ťah nie je ostrý");
    }

    /// H461: nameraná šírka (`sirka`) = nakreslená (`Platno::text`) aj s medzerami podľa tvaru, aj s rozloženou
    /// diakritikou; nezlomiteľná medzera sa nezužuje; skrátený text sa zmestí a nie je kratší, ako treba.
    #[test]
    fn dvojice_namerana_sirka_sedi_s_kreslenim() {
        let pismo = Pismo::stonka();
        for t in [
            "To Va ry ľa",
            "AVATAR – Toy Story",
            "C\u{30c}ernobyl\u{30c}",
            "Wolf «Ty» 12+",
            "P.Y. f/j",
            "★ 8,4",
        ] {
            for (v, h, sklon) in [(28.0, 2.35, 0.0), (16.0, 1.45, SKLON_KURZIVY), (12.0, 1.1, 0.0)] {
                let mut p = Platno::nove(900, 80, 0);
                let koniec = p.text_so_sklonom(&pismo, t, 10.0, 60.0, v, h, 0xFFFFFF, sklon);
                let s = pismo.sirka(t, v, h);
                assert!((koniec - 10.0 - s).abs() < 1e-3, "{t} {v}: nakreslené {} proti {s}", koniec - 10.0);
            }
        }
        // medzery podľa tvaru text naozaj zúžia, nezlomiteľná medzera ostane celá
        let bez: f32 = "To Va".chars().map(|c| pismo.posun(c, 28.0, 2.35)).sum::<f32>() - 0.14 * 28.0;
        assert!(pismo.sirka("To Va", 28.0, 2.35) < bez - 4.0);
        assert_eq!(pismo.dvojica('\u{a0}', Some('T')), 0.0);
        assert_eq!(pismo.dvojica('o', Some('\u{a0}')), 0.0);
        let dlhy = "Tom a Jerry: Veľký útek z Avatar Toy Story";
        for max in [60.0, 120.0, 200.0, 300.0] {
            let k = pismo.skrat(dlhy, max, 16.0, 1.45);
            assert!(pismo.sirka(&k, 16.0, 1.45) <= max, "{k} {max}");
            // o jeden znak dlhší by sa už nezmestil
            let n = k.trim_end_matches('…').chars().count();
            let dlhsi: String = dlhy.chars().take(n + 1).collect::<String>().trim_end().to_string() + "…";
            if dlhsi.chars().count() > k.chars().count() {
                assert!(pismo.sirka(&dlhsi, 16.0, 1.45) > max, "{dlhsi} {max}");
            }
        }
        // pamäť dvojíc: opakované meranie nepridáva
        let n = pismo.dvojic_v_pamati();
        pismo.sirka("To Va ry ľa", 28.0, 2.35);
        assert_eq!(pismo.dvojic_v_pamati(), n);
    }

    fn a_koniec(pismo: &Pismo, t: &str) -> f32 {
        let mut p = Platno::nove(80, 80, 0);
        p.text(pismo, t, 20.0, 60.0, 40.0, 4.0, 0xFFFFFF)
    }

    #[test]
    fn nedelitelna_medzera_a_minus() {
        let pismo = Pismo::stonka();
        assert!(pismo.ma('\u{a0}') && pismo.ma('\u{2212}'));
        let sirka = |t: &str| {
            let mut p = Platno::nove(400, 80, 0);
            p.text(&pismo, t, 10.0, 60.0, 30.0, 3.0, 0xFFFFFF)
        };
        assert_eq!(sirka("1\u{a0}000"), sirka("1 000"), "nedeliteľná medzera ako medzera");
        assert_eq!(sirka("\u{2212}5"), sirka("+5"), "mínus široký ako plus");
        assert!(sirka("\u{2212}5") > sirka("-5"), "mínus širší ako spojovník");
        let mut p = Platno::nove(80, 80, 0);
        p.text(&pismo, "\u{a0}", 10.0, 60.0, 30.0, 3.0, 0xFFFFFF);
        assert_eq!(plocha(&p, 0), 0, "nedeliteľná medzera je prázdna");
    }

    #[test]
    fn tlacitelne_ascii() {
        // všetky tlačiteľné znaky ASCII
        let pismo = Pismo::stonka();
        // H411: aj spätná lomka
        for c in (33u8..127).map(char::from) {
            assert!(pismo.ma(c), "chýba znak {c}");
            let mut p = Platno::nove(80, 80, 0);
            p.text(&pismo, &c.to_string(), 20.0, 55.0, 30.0, 3.0, 0xFFFFFF);
            assert!(plocha(&p, 0) > 10, "znak {c} je prázdny");
        }
        // zavináč a ampersand sú v rámčeku znakov (nad dolným ťahom, pod diakritikou)
        for c in ['@', '&', '$', '|'] {
            let mut p = Platno::nove(80, 120, 0);
            p.text(&pismo, &c.to_string(), 20.0, 80.0, 40.0, 3.0, 0xFFFFFF);
            let riadky: Vec<usize> = (0..120).filter(|&y| (0..80).any(|x| p.body[y * 80 + x] != 0)).collect();
            let (hore, dole) = (80.0 - riadky[0] as f32, riadky[riadky.len() - 1] as f32 - 80.0);
            assert!(hore <= HORE * 40.0 + 3.0 && dole <= -DOLE * 40.0 + 3.0, "{c}: hore {hore}, dole {dole}");
        }
    }

    #[test]
    fn vsetky_znaky_slovenciny_a_cestiny_su_nakreslene() {
        let pismo = Pismo::stonka();
        for c in ABECEDA.chars() {
            assert!(pismo.ma(c), "chýba znak {c}");
            let mut p = Platno::nove(60, 60, 0);
            p.text(&pismo, &c.to_string(), 10.0, 40.0, 24.0, 3.0, 0xFFFFFF);
            assert!(plocha(&p, 0) > 10, "znak {c} je prázdny");
        }
        assert!(!pismo.ma('中'));
    }

    /// **Celá latinka (vlastník 13. 12. – poľské mená v Tvorcoch kreslil „?“; nesmie sa to diať nikde):** každé
    /// písmeno Latin-1 a Latin Extended-A (aj rumunské ș ț) a typografické znaky sú v písme, nie sú prázdne,
    /// ostávajú v rámčeku znakov a podobné páry sa líšia.
    #[test]
    fn cela_latinka_a_typografia() {
        let pismo = Pismo::stonka();
        let obraz = |c: char| {
            let mut p = Platno::nove(140, 120, 0);
            p.text(&pismo, &c.to_string(), 30.0, 80.0, 40.0, 3.0, 0xFFFFFF);
            p
        };
        for c in CELA_LATINKA.chars() {
            assert!(pismo.ma(c), "chýba znak {c} (U+{:04X})", c as u32);
            let p = obraz(c);
            assert!(plocha(&p, 0) > 10, "znak {c} je prázdny");
            let riadky: Vec<usize> =
                (0..120).filter(|&y| (0..140).any(|x| p.body[y * 140 + x] != 0)).collect();
            let (hore, dole) = (80.0 - riadky[0] as f32, riadky[riadky.len() - 1] as f32 - 80.0);
            assert!(hore <= HORE * 40.0 + 3.0 && dole <= -DOLE * 40.0 + 3.0, "{c}: hore {hore}, dole {dole}");
        }
        for (a, b) in
            [('ş', 'ș'), ('ţ', 'ț'), ('a', 'ą'), ('l', 'ł'), ('z', 'ż'), ('o', 'ő'), ('o', 'ø'), ('“', '”')]
        {
            assert!(obraz(a) != obraz(b), "{a} a {b} sú rovnaké");
        }
        assert!(pismo.sirka("Łukasz Żółć", 20.0, 2.0) > 0.0);
    }

    #[test]
    fn diakritika_je_nad_pismenom_a_dolny_tah_pod_ciarou() {
        let pismo = Pismo::stonka();
        // body nad výškou malého písmena (riadky nad základnou čiarou viac ako 0,78 výšky)
        let nad = |c: char, hranica: f32| {
            let mut p = Platno::nove(60, 80, 0);
            p.text(&pismo, &c.to_string(), 10.0, 60.0, 30.0, 3.0, 0xFFFFFF);
            let riadok = (60.0 - hranica * 30.0) as usize;
            (0..riadok)
                .flat_map(|y| (0..60).map(move |x| (x, y)))
                .filter(|&(x, y)| p.body[y * 60 + x] != 0)
                .count()
        };
        assert_eq!(nad('c', 0.8), 0);
        assert!(nad('č', 0.8) > 5);
        assert_eq!(nad('C', 1.07), 0);
        assert!(nad('Č', 1.07) > 5);
        assert!(nad('Ó', 1.07) > 5 && nad('ů', 0.8) > 5 && nad('ô', 0.8) > 5);
        // „g“ a „p“ siahajú pod základnú čiaru, „a“ nie
        let pod = |c: char| {
            let mut p = Platno::nove(60, 80, 0);
            p.text(&pismo, &c.to_string(), 10.0, 40.0, 30.0, 3.0, 0xFFFFFF);
            (44..80)
                .flat_map(|y| (0..60).map(move |x| (x, y)))
                .filter(|&(x, y)| p.body[y * 60 + x] != 0)
                .count()
        };
        assert_eq!(pod('a'), 0);
        assert!(pod('g') > 5 && pod('p') > 5 && pod('j') > 5);
    }

    #[test]
    fn sirka_skratenie_a_pamat() {
        let pismo = Pismo::stonka();
        let a = pismo.sirka("SKLENÍK", 20.0, 2.0);
        assert!(a > 0.0 && pismo.sirka("ORCHIDEA OS pripravený", 20.0, 2.0) > a);
        assert!((pismo.sirka("SKLENÍK", 40.0, 4.0) - 2.0 * a).abs() < 0.5, "šírka rastie s veľkosťou");
        let s = pismo.skrat("Raspberry Pi 3 Model B Plus Rev 1.3", 120.0, 20.0, 2.0);
        assert!(s.ends_with('…') && pismo.sirka(&s, 20.0, 2.0) <= 120.0, "{s}");
        assert_eq!(pismo.skrat("krátke", 500.0, 20.0, 2.0), "krátke");
        let mut p = Platno::nove(400, 60, 0);
        p.text(&pismo, "aaaa", 0.0, 40.0, 20.0, 2.0, 0xFFFFFF);
        assert_eq!(pismo.v_pamati(), 1, "rovnaký znak sa kreslí len raz");
    }

    /// Vektorové kusy (PDF, SVG) opisujú ten istý znak ako ťahy na plátno: oblúky rozložené rovnako ako pri
    /// kreslení dajú tie isté body a šírka je rovnaká.
    #[test]
    fn vektorove_kusy_su_rovnake_ako_tahy() {
        let pismo = Pismo::stonka();
        for c in ABECEDA.chars().chain(CELA_LATINKA.chars()).chain(['中']) {
            let (sirka, kusy) = pismo.kusy(c);
            let z = pismo.znak(c);
            assert_eq!(sirka, z.sirka, "šírka {c}");
            let mut ciary: Vec<Vec<Bod>> = Vec::new();
            for k in kusy {
                match k {
                    Kus::Zaciatok(x, y) => ciary.push(vec![[x, y]]),
                    Kus::Usecka(x, y) => ciary.last_mut().unwrap().push([x, y]),
                    Kus::Obluk { sx, sy, rx, ry, od, po } => {
                        let n = (((po - od).abs() / 7.5).ceil() as usize).max(2);
                        ciary.push(
                            (0..=n)
                                .map(|k| {
                                    let u = (od + (po - od) * k as f32 / n as f32).to_radians();
                                    [sx + rx * u.cos(), sy + ry * u.sin()]
                                })
                                .collect(),
                        );
                    }
                }
            }
            // poradie sčítania posunu znamienka je iné – zhoda na zaokrúhlenie
            let blizko = |a: &[Bod], b: &[Bod]| {
                a.len() == b.len() && a.iter().zip(b).all(|(p, q)| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-5)
            };
            assert!(
                ciary.len() == z.tahy.len() && ciary.iter().zip(&z.tahy).all(|(a, b)| blizko(a, b)),
                "ťahy {c}"
            );
        }
        assert!(matches!(pismo.kusy('O').1[..], [Kus::Obluk { od: 0.0, po: 360.0, .. }]));
    }

    #[test]
    fn kreslenie_je_rovnake_a_miesa_farby() {
        let pismo = Pismo::stonka();
        let mut a = Platno::nove(200, 50, 0x102018);
        let mut b = a.clone();
        a.text(&pismo, "Teplota 48,5 °C", 4.0, 36.0, 18.0, 2.2, 0xE8F0EA);
        b.text(&Pismo::stonka(), "Teplota 48,5 °C", 4.0, 36.0, 18.0, 2.2, 0xE8F0EA);
        assert_eq!(a, b);
        assert_eq!(zmiesaj(0x000000, 0xFFFFFF, 255), 0xFFFFFF);
        assert_eq!(zmiesaj(0x000000, 0xFFFFFF, 0), 0);
        assert_eq!(zmiesaj(0x000000, 0xFF8000, 128), 0x804000);
        let mut p = Platno::nove(10, 10, 0);
        p.vypln(-5, 8, 100, 100, 7);
        assert_eq!(p.body.iter().filter(|&&x| x == 7).count(), 20);
    }
}

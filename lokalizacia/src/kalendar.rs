//! **H201 – kalendár ročných období a sviatkov** (spoločný pre vzhľad prostredia, tematické zoznamy a šetrič).
//!
//! Vlastník 10. 12. 2026 (19:34–20:14): vzhľad prostredia sa mení sám podľa ročného obdobia a sviatku – Zimná,
//! Jarná, Letná, Jesenná orchidea, Vianoce v zime, Valentín, MDŽ, Veľká noc; tie isté termíny budú mať tematické
//! zoznamy (doplnok S3) a šetrič. Pravidlá vlastníka (predvolené – [`RocneObdobie::rozsah`], [`Sviatok::rozsah`]):
//!
//! | obdobie | od | do (vrátane) |
//! |---|---|---|
//! | zima | 1. 12. | deň pred jarnou rovnodennosťou |
//! | jar | jarná rovnodennosť | deň pred letným slnovratom |
//! | leto | letný slnovrat | deň pred jesennou rovnodennosťou |
//! | jeseň | jesenná rovnodennosť | 30. 11. |
//! | Vianoce (v zime) | 1. adventná nedeľa | 7. 1. |
//! | Valentín | 11. 2. | 16. 2. |
//! | MDŽ | 6. 3. | 9. 3. |
//! | Veľká noc | Kvetná nedeľa | Veľkonočný pondelok |
//!
//! - **Rovnodennosti a slnovraty** ([`okamih_slnka`]): J. Meeus, *Astronomical Algorithms*, 2. vyd. (Willmann-Bell
//!   1998), kap. 27 – stredný okamih (tab. 27.B, roky 1000–3000) a oprava 24 periodickými členmi (tab. 27.C);
//!   presnosť lepšia ako minúta. Z dynamického času (TT) na svetový (UT) cez ΔT – polynómy F. Espenaka
//!   a J. Meeusa (NASA, „Polynomial Expressions for Delta T“, 2006). Skúšky: riešený príklad Meeus 27.a
//!   (letný slnovrat 1962 – každá medzihodnota) a vnútorná kontrola 1990–2200 (dni v známych hraniciach, poradie,
//!   dĺžky ročných období, plynulosť medzi rokmi); cudzie tabuľky okamihov sa v repozitári nepoužívajú.
//! - **Veľká noc** ([`velka_noc`]): gregoriánsky výpočet (J. Meeus, kap. 8; anonymný „newyorský“ postup, J. Butcher
//!   1876) – Veľkonočná nedeľa medzi 22. 3. a 25. 4.
//! - **1. adventná nedeľa** ([`prva_adventna_nedela`]): štvrtá nedeľa pred 25. 12. (27. 11. – 3. 12.).
//! - **Miestny čas** ([`miestny_cas`]): SEČ, letný čas SELČ podľa smernice EÚ 2000/84/ES (od poslednej nedele
//!   v marci 1:00 UTC do poslednej nedele v októbri 1:00 UTC) – deň rovnodennosti a slnovratu je deň v Česku
//!   a na Slovensku.
//! - **Pravidlá v texte** ([`Hranica::z_textu`], [`Rozsah::z_textu`]) – pre súbor pravidiel tematických zoznamov
//!   („11.2.–16.2.“, „velka_noc-7–velka_noc+1“, „advent–7.1.“, „jar–leto-1“).
//!
//! Všetko je čistý výpočet bez stavu (krabička sa nebudí – hostiteľ sa pýta pri minúte, ktorú aj tak spracúva).

use crate::datum::{den_v_tyzdni, platny_datum};

/// Deň gregoriánskeho kalendára (miestny).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Den {
    pub rok: i32,
    pub mesiac: u8,
    pub den: u8,
}

impl Den {
    pub const fn novy(rok: i32, mesiac: u8, den: u8) -> Den {
        Den { rok, mesiac, den }
    }

    /// Deň z počtu dní od 1. 1. 1970 (algoritmus „civil from days“, H. Hinnant, 2013).
    pub fn z_dni(dni: i64) -> Den {
        let z = dni + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let den = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let mesiac = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        Den { rok: (yoe + era * 400 + i64::from(mesiac <= 2)) as i32, mesiac, den }
    }

    /// Počet dní od 1. 1. 1970 („days from civil“, H. Hinnant).
    pub fn dni(self) -> i64 {
        let r = i64::from(self.rok) - i64::from(self.mesiac <= 2);
        let era = r.div_euclid(400);
        let yoe = r.rem_euclid(400);
        let mp = (i64::from(self.mesiac) + 9) % 12;
        let doy = (153 * mp + 2) / 5 + i64::from(self.den) - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    }

    /// Deň o `n` dní neskôr (záporné = skôr).
    pub fn posun(self, n: i64) -> Den {
        Den::z_dni(self.dni() + n)
    }

    /// Deň v týždni: 1 = pondelok … 7 = nedeľa (ISO 8601).
    pub fn den_v_tyzdni(self) -> u8 {
        den_v_tyzdni(self.rok, self.mesiac, self.den)
    }
}

impl std::fmt::Display for Den {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}. {}. {}", self.den, self.mesiac, self.rok)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Miestny čas (SEČ / SELČ)
// ---------------------------------------------------------------------------------------------------------------

/// Začiatok (`mesiac` = 3) alebo koniec (10) letného času v roku `rok` – čas Unix v s: posledná nedeľa mesiaca
/// 1:00 UTC (smernica 2000/84/ES).
fn hranica_letneho_casu(rok: i32, mesiac: u8) -> i64 {
    let posledny = Den::novy(rok, mesiac, 31);
    let nedela = posledny.posun(-i64::from(posledny.den_v_tyzdni() % 7));
    nedela.dni() * 86_400 + 3600
}

/// Posun miestneho času voči UTC v s v okamihu `unix_s`: 3600 (SEČ) alebo 7200 (SELČ).
pub fn posun_miestneho_casu(unix_s: i64) -> i64 {
    let rok = Den::z_dni(unix_s.div_euclid(86_400)).rok;
    let letny = unix_s >= hranica_letneho_casu(rok, 3) && unix_s < hranica_letneho_casu(rok, 10);
    if letny { 7200 } else { 3600 }
}

/// Miestny čas v Česku a na Slovensku z času Unix v s: (deň, hodina, minúta).
pub fn miestny_cas(unix_s: i64) -> (Den, u8, u8) {
    let t = unix_s + posun_miestneho_casu(unix_s);
    let sek = t.rem_euclid(86_400);
    (Den::z_dni(t.div_euclid(86_400)), (sek / 3600) as u8, (sek / 60 % 60) as u8)
}

// ---------------------------------------------------------------------------------------------------------------
// Rovnodennosti a slnovraty (Meeus, kap. 27)
// ---------------------------------------------------------------------------------------------------------------

/// Rovnodennosť alebo slnovrat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UdalostSlnka {
    /// jarná rovnodennosť (okolo 20. 3.) – prvý jarný deň
    JarnaRovnodennost,
    /// letný slnovrat (okolo 21. 6.) – prvý letný deň
    LetnySlnovrat,
    /// jesenná rovnodennosť (okolo 23. 9.) – prvý jesenný deň
    JesennaRovnodennost,
    /// zimný slnovrat (okolo 21. 12.) – astronomická zima
    ZimnySlnovrat,
}

impl UdalostSlnka {
    pub const VSETKY: [UdalostSlnka; 4] = [
        UdalostSlnka::JarnaRovnodennost,
        UdalostSlnka::LetnySlnovrat,
        UdalostSlnka::JesennaRovnodennost,
        UdalostSlnka::ZimnySlnovrat,
    ];
}

/// Meeus, tab. 27.B (roky 1000–3000): koeficienty stredného okamihu (JDE₀) ako mnohočlena v Y = (rok − 2000) / 1000.
const STREDNY_OKAMIH: [[f64; 5]; 4] = [
    [2_451_623.809_84, 365_242.374_04, 0.051_69, -0.004_11, -0.000_57],
    [2_451_716.567_67, 365_241.626_03, 0.003_25, 0.008_88, -0.000_30],
    [2_451_810.217_15, 365_242.017_67, -0.115_75, 0.003_37, 0.000_78],
    [2_451_900.059_52, 365_242.740_49, -0.062_23, -0.008_23, 0.000_32],
];

/// Meeus, tab. 27.C: periodické členy S = Σ A·cos(B + C·T) (B, C v stupňoch).
const PERIODICKE_CLENY: [(f64, f64, f64); 24] = [
    (485.0, 324.96, 1934.136),
    (203.0, 337.23, 32964.467),
    (199.0, 342.08, 20.186),
    (182.0, 27.85, 445_267.112),
    (156.0, 73.14, 45036.886),
    (136.0, 171.52, 22518.443),
    (77.0, 222.54, 65928.934),
    (74.0, 296.72, 3034.906),
    (70.0, 243.58, 9037.513),
    (58.0, 119.81, 33718.147),
    (52.0, 297.17, 150.678),
    (50.0, 21.02, 2281.226),
    (45.0, 247.54, 29929.562),
    (44.0, 325.15, 31555.956),
    (29.0, 60.93, 4443.417),
    (18.0, 155.12, 67555.328),
    (17.0, 288.79, 4562.452),
    (16.0, 198.04, 62894.029),
    (14.0, 199.76, 31436.921),
    (12.0, 95.39, 14577.848),
    (12.0, 287.11, 31931.756),
    (12.0, 320.81, 34777.259),
    (9.0, 227.73, 1222.114),
    (8.0, 15.45, 16859.074),
];

/// Juliánsky dátum (efemeridový, JDE – dynamický čas TT) rovnodennosti alebo slnovratu v roku `rok`
/// (Meeus, kap. 27).
pub fn jde_slnka(rok: i32, u: UdalostSlnka) -> f64 {
    medzihodnoty(rok, u).5
}

/// Medzihodnoty výpočtu (Meeus, kap. 27): (JDE₀, T, W v stupňoch, Δλ, S, JDE).
fn medzihodnoty(rok: i32, u: UdalostSlnka) -> (f64, f64, f64, f64, f64, f64) {
    let y = (f64::from(rok) - 2000.0) / 1000.0;
    let k = STREDNY_OKAMIH[u as usize];
    let jde0 = k[0] + y * (k[1] + y * (k[2] + y * (k[3] + y * k[4])));
    let t = (jde0 - 2_451_545.0) / 36_525.0;
    let w = 35_999.373 * t - 2.47;
    let dl = 1.0 + 0.0334 * w.to_radians().cos() + 0.0007 * (2.0 * w).to_radians().cos();
    let s: f64 = PERIODICKE_CLENY.iter().map(|&(a, b, c)| a * (b + c * t).to_radians().cos()).sum();
    (jde0, t, w, dl, s, jde0 + 0.000_01 * s / dl)
}

/// ΔT = TT − UT v s pre desatinný rok `y` (Espenak a Meeus, NASA 2006 – polynómy pre 1986–2005, 2005–2050,
/// 2050–2150 a po 2150; pred 1986 hodnota pre 1986 – na deň presne stačí).
pub fn delta_t(y: f64) -> f64 {
    if y < 2005.0 {
        let t = y.max(1986.0) - 2000.0;
        63.86
            + t * (0.3345 + t * (-0.060_374 + t * (0.001_727_5 + t * (0.000_651_814 + t * 0.000_023_735_99))))
    } else if y < 2050.0 {
        let t = y - 2000.0;
        62.92 + 0.322_17 * t + 0.005_589 * t * t
    } else {
        let u = (y - 1820.0) / 100.0;
        let oprava = if y < 2150.0 { 0.5628 * (2150.0 - y) } else { 0.0 };
        -20.0 + 32.0 * u * u - oprava
    }
}

/// Okamih rovnodennosti alebo slnovratu v roku `rok` – čas Unix v s (UT).
pub fn okamih_slnka(rok: i32, u: UdalostSlnka) -> i64 {
    let jde = jde_slnka(rok, u);
    let mesiac = [3.0, 6.0, 9.0, 12.0][u as usize];
    let ut = (jde - 2_440_587.5) * 86_400.0 - delta_t(f64::from(rok) + (mesiac - 0.5) / 12.0);
    ut.round() as i64
}

/// Miestny deň (SEČ/SELČ) rovnodennosti alebo slnovratu v roku `rok`.
pub fn den_slnka(rok: i32, u: UdalostSlnka) -> Den {
    miestny_cas(okamih_slnka(rok, u)).0
}

// ---------------------------------------------------------------------------------------------------------------
// Pohyblivé sviatky
// ---------------------------------------------------------------------------------------------------------------

/// **Veľkonočná nedeľa** v roku `rok` (gregoriánsky kalendár; Meeus, kap. 8 – postup bez výnimiek platný pre
/// každý rok od 1583).
pub fn velka_noc(rok: i32) -> Den {
    let y = rok;
    let a = y.rem_euclid(19);
    let (b, c) = (y.div_euclid(100), y.rem_euclid(100));
    let (d, e) = (b / 4, b % 4);
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15).rem_euclid(30);
    let (i, k) = (c / 4, c % 4);
    let l = (32 + 2 * e + 2 * i - h - k).rem_euclid(7);
    let m = (a + 11 * h + 22 * l) / 451;
    let n = h + l - 7 * m + 114;
    Den::novy(rok, (n / 31) as u8, (n % 31 + 1) as u8)
}

/// **1. adventná nedeľa** roku `rok`: nedeľa medzi 27. 11. a 3. 12. (4. nedeľa pred 25. 12.).
pub fn prva_adventna_nedela(rok: i32) -> Den {
    // 4. adventná nedeľa = posledná nedeľa pred 25. 12. (alebo o týždeň skôr, ak je 25. 12. nedeľa)
    let k = i64::from(Den::novy(rok, 12, 25).den_v_tyzdni());
    Den::novy(rok, 12, 25).posun(-k - 21)
}

// ---------------------------------------------------------------------------------------------------------------
// Hranice a rozsahy (pravidlá)
// ---------------------------------------------------------------------------------------------------------------

/// Na čo sa hranica viaže.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kotva {
    /// pevný dátum (mesiac, deň); 29. 2. v nepriestupnom roku = 1. 3.
    Datum(u8, u8),
    /// Veľkonočná nedeľa
    VelkaNoc,
    /// 1. adventná nedeľa
    Advent,
    /// rovnodennosť alebo slnovrat (miestny deň)
    Slnko(UdalostSlnka),
}

/// Hranica obdobia: deň kotvy posunutý o `posun` dní (napr. Kvetná nedeľa = Veľká noc − 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hranica {
    pub kotva: Kotva,
    pub posun: i16,
}

impl Hranica {
    pub const fn datum(mesiac: u8, den: u8) -> Hranica {
        Hranica { kotva: Kotva::Datum(mesiac, den), posun: 0 }
    }

    pub const fn kotva(kotva: Kotva, posun: i16) -> Hranica {
        Hranica { kotva, posun }
    }

    /// Deň hranice v roku `rok`.
    pub fn den(self, rok: i32) -> Den {
        let zaklad = match self.kotva {
            Kotva::Datum(m, d) if platny_datum(rok, m, d) => Den::novy(rok, m, d),
            Kotva::Datum(m, d) => Den::novy(rok, m, 1).posun(i64::from(d) - 1),
            Kotva::VelkaNoc => velka_noc(rok),
            Kotva::Advent => prva_adventna_nedela(rok),
            Kotva::Slnko(u) => den_slnka(rok, u),
        };
        zaklad.posun(i64::from(self.posun))
    }

    /// Hranica z textu pravidla: „11.2.“ (aj „11. 2.“), „velka_noc“, „advent“, „jar“, „leto“, „jesen“, „zima“
    /// (rovnodennosti a slnovraty), s posunom „+n“ alebo „-n“ dní (napr. „velka_noc-7“, „jar-1“).
    pub fn z_textu(t: &str) -> Option<Hranica> {
        let t: String = t.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
        let t = t.replace('ľ', "l").replace('á', "a").replace('é', "e").replace('ň', "n");
        // posun na konci: posledné „+“ alebo „-“ za menom kotvy
        let (meno, posun) = match t.rfind(['+', '-']) {
            Some(i) if i > 0 => (&t[..i], t[i..].parse::<i16>().ok()?),
            _ => (t.as_str(), 0),
        };
        let kotva = match meno {
            "velka_noc" | "velkanoc" | "easter" => Kotva::VelkaNoc,
            "advent" => Kotva::Advent,
            "jar" | "spring" => Kotva::Slnko(UdalostSlnka::JarnaRovnodennost),
            "leto" | "summer" => Kotva::Slnko(UdalostSlnka::LetnySlnovrat),
            "jesen" | "autumn" => Kotva::Slnko(UdalostSlnka::JesennaRovnodennost),
            "zima" | "winter" => Kotva::Slnko(UdalostSlnka::ZimnySlnovrat),
            _ => {
                let mut c = meno.trim_end_matches('.').split('.');
                let den: u8 = c.next()?.parse().ok()?;
                let mesiac: u8 = c.next()?.parse().ok()?;
                if c.next().is_some() || !platny_datum(2000, mesiac, den) {
                    return None;
                }
                Kotva::Datum(mesiac, den)
            }
        };
        Some(Hranica { kotva, posun })
    }

    /// Text hranice (opak [`Hranica::z_textu`]).
    pub fn text(self) -> String {
        let meno = match self.kotva {
            Kotva::Datum(m, d) => format!("{d}.{m}."),
            Kotva::VelkaNoc => "velka_noc".into(),
            Kotva::Advent => "advent".into(),
            Kotva::Slnko(UdalostSlnka::JarnaRovnodennost) => "jar".into(),
            Kotva::Slnko(UdalostSlnka::LetnySlnovrat) => "leto".into(),
            Kotva::Slnko(UdalostSlnka::JesennaRovnodennost) => "jesen".into(),
            Kotva::Slnko(UdalostSlnka::ZimnySlnovrat) => "zima".into(),
        };
        match self.posun {
            0 => meno,
            p => format!("{meno}{p:+}"),
        }
    }
}

/// Obdobie od hranice `od` po hranicu `po` vrátane; keď je koniec v roku pred začiatkom (napr. 1. 12. – 7. 1.),
/// obdobie prechádza cez Nový rok.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rozsah {
    pub od: Hranica,
    pub po: Hranica,
}

impl Rozsah {
    /// Obdobie, ktoré sa začína v roku `rok`: (prvý deň, posledný deň).
    pub fn v_roku(self, rok: i32) -> (Den, Den) {
        let od = self.od.den(rok);
        let po = self.po.den(rok);
        if po < od { (od, self.po.den(rok + 1)) } else { (od, po) }
    }

    /// Patrí deň `d` do obdobia (začatého v jeho roku alebo v predchádzajúcom)?
    pub fn obsahuje(self, d: Den) -> bool {
        [d.rok, d.rok - 1].into_iter().any(|r| {
            let (od, po) = self.v_roku(r);
            od <= d && d <= po
        })
    }

    /// Rozsah z textu „od–po“ (aj „od..po“, „od — po“ a „od - po“ s medzerami), napr. „11.2.–16.2.“,
    /// „velka_noc-7–velka_noc+1“, „advent–7.1.“.
    pub fn z_textu(t: &str) -> Option<Rozsah> {
        let (od, po) = t
            .split_once('–')
            .or_else(|| t.split_once('—'))
            .or_else(|| t.split_once(".."))
            .or_else(|| t.split_once(" - "))?;
        Some(Rozsah { od: Hranica::z_textu(od)?, po: Hranica::z_textu(po)? })
    }

    /// Text rozsahu (opak [`Rozsah::z_textu`]).
    pub fn text(self) -> String {
        format!("{}–{}", self.od.text(), self.po.text())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Ročné obdobia a sviatky podľa pravidiel vlastníka
// ---------------------------------------------------------------------------------------------------------------

/// Ročné obdobie (vlastník 10. 12. 2026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RocneObdobie {
    Zima,
    Jar,
    Leto,
    Jesen,
}

impl RocneObdobie {
    pub const VSETKY: [RocneObdobie; 4] =
        [RocneObdobie::Zima, RocneObdobie::Jar, RocneObdobie::Leto, RocneObdobie::Jesen];

    /// Predvolené pravidlo: zima 1. 12. – deň pred jarnou rovnodennosťou; jar a leto celé (od rovnodennosti
    /// a slnovratu); jeseň od jesennej rovnodennosti do 30. 11.
    pub fn rozsah(self) -> Rozsah {
        use UdalostSlnka::*;
        let s = |u, p| Hranica::kotva(Kotva::Slnko(u), p);
        match self {
            RocneObdobie::Zima => Rozsah { od: Hranica::datum(12, 1), po: s(JarnaRovnodennost, -1) },
            RocneObdobie::Jar => Rozsah { od: s(JarnaRovnodennost, 0), po: s(LetnySlnovrat, -1) },
            RocneObdobie::Leto => Rozsah { od: s(LetnySlnovrat, 0), po: s(JesennaRovnodennost, -1) },
            RocneObdobie::Jesen => Rozsah { od: s(JesennaRovnodennost, 0), po: Hranica::datum(11, 30) },
        }
    }

    /// Kód (pravidlá, denník).
    pub fn kod(self) -> &'static str {
        match self {
            RocneObdobie::Zima => "zima",
            RocneObdobie::Jar => "jar",
            RocneObdobie::Leto => "leto",
            RocneObdobie::Jesen => "jesen",
        }
    }
}

/// Sviatok s vlastným vzhľadom (obdobie okolo sviatku).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sviatok {
    /// od 1. adventnej nedele do 7. 1. (Traja králi + 1)
    Vianoce,
    /// sv. Valentín 14. 2. – od 11. 2. do 16. 2.
    Valentin,
    /// Medzinárodný deň žien 8. 3. – od 6. 3. do 9. 3.
    Mdz,
    /// od Kvetnej nedele do Veľkonočného pondelka
    VelkaNoc,
}

impl Sviatok {
    pub const VSETKY: [Sviatok; 4] = [Sviatok::Vianoce, Sviatok::Valentin, Sviatok::Mdz, Sviatok::VelkaNoc];

    /// Predvolené pravidlo vlastníka **pre vzhľad** (tematické zoznamy majú Vianoce do 8. 1. – „advent–8.1.“).
    pub fn rozsah(self) -> Rozsah {
        match self {
            Sviatok::Vianoce => Rozsah { od: Hranica::kotva(Kotva::Advent, 0), po: Hranica::datum(1, 7) },
            Sviatok::Valentin => Rozsah { od: Hranica::datum(2, 11), po: Hranica::datum(2, 16) },
            Sviatok::Mdz => Rozsah { od: Hranica::datum(3, 6), po: Hranica::datum(3, 9) },
            Sviatok::VelkaNoc => {
                Rozsah { od: Hranica::kotva(Kotva::VelkaNoc, -7), po: Hranica::kotva(Kotva::VelkaNoc, 1) }
            }
        }
    }

    /// Kód (pravidlá, denník).
    pub fn kod(self) -> &'static str {
        match self {
            Sviatok::Vianoce => "vianoce",
            Sviatok::Valentin => "valentin",
            Sviatok::Mdz => "mdz",
            Sviatok::VelkaNoc => "velka_noc",
        }
    }
}

/// Ročné obdobie v deň `d`.
pub fn rocne_obdobie(d: Den) -> RocneObdobie {
    use UdalostSlnka::*;
    if d < den_slnka(d.rok, JarnaRovnodennost) {
        RocneObdobie::Zima
    } else if d < den_slnka(d.rok, LetnySlnovrat) {
        RocneObdobie::Jar
    } else if d < den_slnka(d.rok, JesennaRovnodennost) {
        RocneObdobie::Leto
    } else if (d.mesiac, d.den) <= (11, 30) {
        RocneObdobie::Jesen
    } else {
        RocneObdobie::Zima
    }
}

/// Sviatok v deň `d` (obdobia sviatkov sa neprekrývajú – Kvetná nedeľa je najskôr 15. 3.).
pub fn sviatok(d: Den) -> Option<Sviatok> {
    Sviatok::VSETKY.into_iter().find(|s| s.rozsah().obsahuje(d))
}

/// Obdobie dňa: ročné obdobie a sviatok.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Obdobie {
    pub rocne: RocneObdobie,
    pub sviatok: Option<Sviatok>,
}

impl Obdobie {
    /// Krátky opis (denník): „zima“, „zima + vianoce“.
    pub fn opis(self) -> String {
        match self.sviatok {
            Some(s) => format!("{} + {}", self.rocne.kod(), s.kod()),
            None => self.rocne.kod().to_string(),
        }
    }
}

/// Obdobie v deň `d`.
pub fn obdobie(d: Den) -> Obdobie {
    Obdobie { rocne: rocne_obdobie(d), sviatok: sviatok(d) }
}

/// **Najbližšia zmena** po dni `d`: prvý neskorší deň s iným obdobím a toto obdobie (zmena platí od polnoci
/// miestneho času toho dňa). Najdlhšie obdobie bez zmeny (leto) má do 94 dní – hľadá sa najviac rok.
pub fn najblizsia_zmena(d: Den) -> (Den, Obdobie) {
    let teraz = obdobie(d);
    let mut n = d;
    for _ in 0..366 {
        n = n.posun(1);
        let o = obdobie(n);
        if o != teraz {
            return (n, o);
        }
    }
    (n, obdobie(n))
}

#[cfg(test)]
mod skusky {
    use super::*;
    use UdalostSlnka::*;

    #[test]
    fn den_a_dni_od_1970() {
        assert_eq!(Den::novy(1970, 1, 1).dni(), 0);
        assert_eq!(Den::z_dni(0), Den::novy(1970, 1, 1));
        assert_eq!(Den::novy(2026, 12, 11).dni(), 20_798);
        for n in -800_000..800_000i64 {
            if n % 37 == 0 {
                assert_eq!(Den::z_dni(n).dni(), n);
            }
        }
        assert_eq!(Den::novy(2028, 2, 28).posun(1), Den::novy(2028, 2, 29));
        assert_eq!(Den::novy(2100, 2, 28).posun(1), Den::novy(2100, 3, 1));
        assert_eq!(Den::novy(2026, 12, 31).posun(1), Den::novy(2027, 1, 1));
        assert_eq!(Den::novy(2026, 12, 11).den_v_tyzdni(), 5, "piatok");
    }

    #[test]
    fn miestny_cas_sec_a_selc() {
        // 2026: SELČ od 29. 3. 1:00 UTC do 25. 10. 1:00 UTC
        let zac = Den::novy(2026, 3, 29).dni() * 86_400 + 3600;
        let kon = Den::novy(2026, 10, 25).dni() * 86_400 + 3600;
        assert_eq!(miestny_cas(zac - 1), (Den::novy(2026, 3, 29), 1, 59));
        assert_eq!(miestny_cas(zac), (Den::novy(2026, 3, 29), 3, 0));
        assert_eq!(miestny_cas(kon - 1), (Den::novy(2026, 10, 25), 2, 59));
        assert_eq!(miestny_cas(kon), (Den::novy(2026, 10, 25), 2, 0));
        // polnoc SEČ = 23:00 UTC
        let silvester = Den::novy(2026, 12, 31).dni() * 86_400 + 23 * 3600;
        assert_eq!(miestny_cas(silvester), (Den::novy(2027, 1, 1), 0, 0));
        assert_eq!(miestny_cas(silvester - 60), (Den::novy(2026, 12, 31), 23, 59));
    }

    /// Riešený príklad J. Meeusa 27.a (Astronomical Algorithms, 2. vyd., kap. 27): letný slnovrat 1962 – JDE₀ =
    /// 2437837,38589, T = −0,375294, W = −13512,82°, Δλ = 0,9681, S = 635, JDE = 2437837,39245, teda 21. 6. 1962
    /// 21 h 25 min 08 s dynamického času.
    #[test]
    fn rieseny_priklad_meeus_27a() {
        let (jde0, t, w, dl, s, jde) = medzihodnoty(1962, LetnySlnovrat);
        assert!((jde0 - 2_437_837.385_89).abs() < 1e-5, "JDE₀ {jde0}");
        assert!((t + 0.375_294).abs() < 1e-6, "T {t}");
        assert!((w + 13_512.82).abs() < 0.01, "W {w}");
        assert!((dl - 0.9681).abs() < 1e-4, "Δλ {dl}");
        assert!((s - 635.0).abs() < 1.0, "S {s}");
        assert!((jde - 2_437_837.392_45).abs() < 1e-5, "JDE {jde}");
        // 21 h 25 min 08 s TT (JD sa začína na poludnie)
        let sekundy = ((jde + 0.5).fract() * 86_400.0).round() as i64;
        assert!((sekundy - (21 * 3600 + 25 * 60 + 8)).abs() <= 1, "{sekundy} s");
        assert_eq!(
            Den::z_dni(((jde - 2_440_587.5) * 86_400.0).div_euclid(86_400.0) as i64),
            Den::novy(1962, 6, 21)
        );
    }

    /// Vnútorná kontrola 1990–2200 (bez cudzích tabuliek): poradie jar → leto → jeseň → zima → jar, dĺžky ročných
    /// období v úzkych medziach (jar 92,6–92,8 dňa, leto 93,6–93,8, jeseň 89,8–90,0, zima 88,9–89,05) a plynulosť
    /// – okamih sa z roka na rok mení rovnomerne (druhá diferencia do 30 minút).
    #[test]
    fn poradie_dlzky_a_plynulost_1990_2200() {
        let medze = [(92.55, 92.82), (93.6, 93.78), (89.78, 90.04), (88.88, 89.05)];
        for rok in 1990..=2200 {
            let o: Vec<i64> = UdalostSlnka::VSETKY.iter().map(|&u| okamih_slnka(rok, u)).collect();
            let dalsia_jar = okamih_slnka(rok + 1, JarnaRovnodennost);
            for (i, (od, po)) in medze.into_iter().enumerate() {
                let koniec = if i == 3 { dalsia_jar } else { o[i + 1] };
                let dni = (koniec - o[i]) as f64 / 86_400.0;
                assert!((od..=po).contains(&dni), "{rok} {:?}: {dni:.3} dňa", UdalostSlnka::VSETKY[i]);
            }
            for u in UdalostSlnka::VSETKY {
                let (a, b, c) = (okamih_slnka(rok, u), okamih_slnka(rok + 1, u), okamih_slnka(rok + 2, u));
                assert!(
                    (c - 2 * b + a).abs() <= 30 * 60,
                    "{rok} {u:?}: druhá diferencia {} s",
                    c - 2 * b + a
                );
            }
        }
    }

    /// 1990–2200: dni v známych hraniciach (jar 19.–21. 3., leto 20.–22. 6., jeseň 21.–24. 9., zima 20.–23. 12.)
    /// a rok trvá 365,24 dňa (žiadny skok).
    #[test]
    fn rovnodennosti_1990_2200_v_hraniciach() {
        for rok in 1990..=2200 {
            for (u, m, od, po) in [
                (JarnaRovnodennost, 3, 19, 21),
                (LetnySlnovrat, 6, 20, 22),
                (JesennaRovnodennost, 9, 21, 24),
                (ZimnySlnovrat, 12, 20, 23),
            ] {
                let d = den_slnka(rok, u);
                assert!(d.mesiac == m && (od..=po).contains(&d.den), "{rok} {u:?}: {d}");
                let rok_s = okamih_slnka(rok + 1, u) - okamih_slnka(rok, u);
                assert!((rok_s - 31_556_926).abs() < 30 * 60, "{rok} {u:?}: dĺžka roka {rok_s}");
            }
        }
        // okamih tesne pred polnocou UT: 2044 jarná rovnodennosť 19. 3. večer UT, miestne (SEČ) už 20. 3.
        let o = okamih_slnka(2044, JarnaRovnodennost);
        assert_eq!(Den::z_dni(o.div_euclid(86_400)), Den::novy(2044, 3, 19));
        assert_eq!(den_slnka(2044, JarnaRovnodennost), Den::novy(2044, 3, 20));
        // 2026: jesenná rovnodennosť tesne po polnoci UT – miestne (SELČ) 23. 9.
        assert_eq!(den_slnka(2026, JesennaRovnodennost), Den::novy(2026, 9, 23));
        assert_eq!(den_slnka(2026, JarnaRovnodennost), Den::novy(2026, 3, 20));
        assert_eq!(den_slnka(2026, LetnySlnovrat), Den::novy(2026, 6, 21));
    }

    #[test]
    fn velka_noc_znamych_rokov() {
        for (rok, m, d) in [
            (1990, 4, 15),
            (1991, 3, 31),
            (2000, 4, 23),
            (2008, 3, 23),
            (2011, 4, 24),
            (2019, 4, 21),
            (2024, 3, 31),
            (2025, 4, 20),
            (2026, 4, 5),
            (2027, 3, 28),
            (2038, 4, 25),
            (2100, 3, 28),
            (2285, 3, 22),
        ] {
            assert_eq!(velka_noc(rok), Den::novy(rok, m, d), "{rok}");
        }
        for rok in 1583..=2500 {
            let v = velka_noc(rok);
            assert_eq!(v.den_v_tyzdni(), 7, "{rok}: nedeľa");
            assert!(Den::novy(rok, 3, 22) <= v && v <= Den::novy(rok, 4, 25), "{rok}: {v}");
        }
    }

    #[test]
    fn prva_adventna_nedela_1990_2200() {
        assert_eq!(prva_adventna_nedela(2026), Den::novy(2026, 11, 29));
        assert_eq!(prva_adventna_nedela(2023), Den::novy(2023, 12, 3));
        assert_eq!(prva_adventna_nedela(2022), Den::novy(2022, 11, 27));
        for rok in 1990..=2200 {
            let a = prva_adventna_nedela(rok);
            assert_eq!(a.den_v_tyzdni(), 7);
            assert!(Den::novy(rok, 11, 27) <= a && a <= Den::novy(rok, 12, 3), "{rok}: {a}");
            let vigilia = Den::novy(rok, 12, 24);
            assert!(
                a.posun(21) <= vigilia && a.posun(28) > vigilia,
                "{rok}: 4. adventná je posledná nedeľa pred 25. 12."
            );
        }
    }

    /// Prechody 1990–2200: každý deň má práve jedno ročné obdobie a ich rozsahy sú v súlade s [`rocne_obdobie`];
    /// poradie zima → jar → leto → jeseň → zima, prechody v správne dni; sviatky sa neprekrývajú.
    #[test]
    fn obdobia_a_prechody_1990_2200() {
        let mut d = Den::novy(1990, 1, 1);
        let koniec = Den::novy(2200, 12, 31);
        let mut pred = obdobie(d);
        let mut prechodov = 0;
        while d <= koniec {
            let o = obdobie(d);
            let v_rozsahoch: Vec<_> =
                RocneObdobie::VSETKY.into_iter().filter(|r| r.rozsah().obsahuje(d)).collect();
            assert_eq!(v_rozsahoch, [o.rocne], "{d}");
            let sviatky: Vec<_> = Sviatok::VSETKY.into_iter().filter(|s| s.rozsah().obsahuje(d)).collect();
            assert!(sviatky.len() <= 1, "{d}: {sviatky:?}");
            if o.rocne != pred.rocne {
                prechodov += 1;
                let dalsie = match pred.rocne {
                    RocneObdobie::Zima => RocneObdobie::Jar,
                    RocneObdobie::Jar => RocneObdobie::Leto,
                    RocneObdobie::Leto => RocneObdobie::Jesen,
                    RocneObdobie::Jesen => RocneObdobie::Zima,
                };
                assert_eq!(o.rocne, dalsie, "{d}");
                let prvy = match o.rocne {
                    RocneObdobie::Zima => Den::novy(d.rok, 12, 1),
                    RocneObdobie::Jar => den_slnka(d.rok, JarnaRovnodennost),
                    RocneObdobie::Leto => den_slnka(d.rok, LetnySlnovrat),
                    RocneObdobie::Jesen => den_slnka(d.rok, JesennaRovnodennost),
                };
                assert_eq!(d, prvy);
            }
            if o.sviatok == Some(Sviatok::Vianoce) {
                // advent sa môže začať 27.–30. 11. – ešte v jeseni (vzhľad má vtedy prednosť Vianoce)
                let v_jeseni = o.rocne == RocneObdobie::Jesen && d.mesiac == 11 && d.den >= 27;
                assert!(o.rocne == RocneObdobie::Zima || v_jeseni, "{d}: Vianoce v {:?}", o.rocne);
            }
            pred = o;
            d = d.posun(1);
        }
        assert_eq!(prechodov, 211 * 4);
    }

    #[test]
    fn sviatky_podla_pravidiel() {
        let s = |r, m, d| sviatok(Den::novy(r, m, d));
        // Vianoce 2026/27: 29. 11. – 7. 1.
        assert_eq!(s(2026, 11, 28), None);
        assert_eq!(s(2026, 11, 29), Some(Sviatok::Vianoce));
        assert_eq!(s(2027, 1, 7), Some(Sviatok::Vianoce));
        assert_eq!(s(2027, 1, 8), None);
        // Valentín 11. – 16. 2., MDŽ 6. – 9. 3.
        assert_eq!(s(2027, 2, 10), None);
        assert_eq!(s(2027, 2, 11), Some(Sviatok::Valentin));
        assert_eq!(s(2027, 2, 16), Some(Sviatok::Valentin));
        assert_eq!(s(2027, 2, 17), None);
        assert_eq!(s(2027, 3, 5), None);
        assert_eq!(s(2027, 3, 6), Some(Sviatok::Mdz));
        assert_eq!(s(2027, 3, 9), Some(Sviatok::Mdz));
        assert_eq!(s(2027, 3, 10), None);
        // Veľká noc 2027 (28. 3.): Kvetná nedeľa 21. 3. – Veľkonočný pondelok 29. 3.
        assert_eq!(s(2027, 3, 20), None);
        assert_eq!(s(2027, 3, 21), Some(Sviatok::VelkaNoc));
        assert_eq!(s(2027, 3, 29), Some(Sviatok::VelkaNoc));
        assert_eq!(s(2027, 3, 30), None);
        // najskoršia Veľká noc (2285: 22. 3.) – Kvetná nedeľa 15. 3., po MDŽ
        assert_eq!(s(2285, 3, 15), Some(Sviatok::VelkaNoc));
        assert_eq!(s(2285, 3, 9), Some(Sviatok::Mdz));
        // ročné obdobia 2026/27
        let r = |r, m, d| rocne_obdobie(Den::novy(r, m, d));
        assert_eq!(r(2026, 11, 30), RocneObdobie::Jesen);
        assert_eq!(r(2026, 12, 1), RocneObdobie::Zima);
        assert_eq!(r(2027, 3, 20), RocneObdobie::Jar, "2027: jar 20. 3. 20:25 UT = 21:25 SEČ");
        assert_eq!(r(2027, 3, 19), RocneObdobie::Zima);
    }

    #[test]
    fn najblizsia_zmena_a_opis() {
        let (d, o) = najblizsia_zmena(Den::novy(2026, 12, 11));
        assert_eq!((d, o.opis()), (Den::novy(2027, 1, 8), "zima".to_string()));
        let (d, o) = najblizsia_zmena(Den::novy(2027, 1, 8));
        assert_eq!((d, o.opis()), (Den::novy(2027, 2, 11), "zima + valentin".to_string()));
        let (d, o) = najblizsia_zmena(Den::novy(2027, 3, 9));
        assert_eq!((d, o.opis()), (Den::novy(2027, 3, 10), "zima".to_string()));
        let (d, o) = najblizsia_zmena(Den::novy(2027, 3, 10));
        assert_eq!((d, o.opis()), (Den::novy(2027, 3, 20), "jar".to_string()));
        let (d, o) = najblizsia_zmena(Den::novy(2027, 3, 20));
        assert_eq!((d, o.opis()), (Den::novy(2027, 3, 21), "jar + velka_noc".to_string()));
        let (d, _) = najblizsia_zmena(Den::novy(2026, 11, 28));
        assert_eq!(d, Den::novy(2026, 11, 29));
    }

    #[test]
    fn pravidla_v_texte() {
        for (t, r) in [
            ("11.2.–16.2.", Sviatok::Valentin.rozsah()),
            ("velka_noc-7–velka_noc+1", Sviatok::VelkaNoc.rozsah()),
            ("advent–7.1.", Sviatok::Vianoce.rozsah()),
            ("1.12.–jar-1", RocneObdobie::Zima.rozsah()),
            ("jesen–30.11.", RocneObdobie::Jesen.rozsah()),
        ] {
            assert_eq!(Rozsah::z_textu(t), Some(r), "{t}");
            assert_eq!(r.text(), t);
        }
        assert_eq!(Rozsah::z_textu(" 11. 2. .. 16. 2. "), Some(Sviatok::Valentin.rozsah()));
        assert_eq!(Rozsah::z_textu("11.2. - 16.2."), Some(Sviatok::Valentin.rozsah()));
        assert_eq!(Rozsah::z_textu("velka_noc-7 — velka_noc+1"), Some(Sviatok::VelkaNoc.rozsah()));
        assert_eq!(Hranica::z_textu("Veľká_noc-7"), Some(Hranica::kotva(Kotva::VelkaNoc, -7)));
        assert_eq!(Hranica::z_textu("advent+35").map(|h| h.den(2026)), Some(Den::novy(2027, 1, 3)));
        assert_eq!(Hranica::z_textu("30.2."), None);
        assert_eq!(Hranica::z_textu("xyz"), None);
        // 29. 2. v nepriestupnom roku = 1. 3.
        assert_eq!(Hranica::datum(2, 29).den(2027), Den::novy(2027, 3, 1));
        // vianočné tematické zoznamy (vlastník 19:34): do 8. 1.
        let z = Rozsah::z_textu("advent–8.1.").unwrap();
        assert!(z.obsahuje(Den::novy(2027, 1, 8)) && !z.obsahuje(Den::novy(2027, 1, 9)));
        assert_eq!(z.v_roku(2026), (Den::novy(2026, 11, 29), Den::novy(2027, 1, 8)));
    }
}

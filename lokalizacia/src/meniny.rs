//! Kalendár mien (A16, R9; rozhodnutie vlastníka 28. 11. 2026, balík od 4. 12. 2026).
//!
//! **Voľba kalendára je nezávislá od jazyka** ([`KalendarMien`]): české mená najprv (potom slovenské), slovenské
//! najprv (potom české) alebo žiadny. Predvolený podľa jazyka (cs → české, sk → slovenské, en → české); ak ho
//! používateľ zmení, zmena jazyka ho neprepíše ([`KalendarMien::zvoleny`]).
//!
//! **Mená sa neprekladajú** (rozhodnutie vlastníka 5. 12. 2026: „mená pre angličtinu vylúč“): v každom jazyku
//! prostredia, aj v angličtine, sa meniny ukazujú v pôvodnom tvare kalendára CZ a SK.
//!
//! **Tvar súborov kalendára** (`data/meniny-cz.tsv`, `data/meniny-sk.tsv`, UTF-8): riadok `MM-DD<TAB>položka|…`,
//! položka je meno alebo `!sviatok` (štátny sviatok či pamätný deň – deň bez mena ho má namiesto mena); riadky
//! s `#` na začiatku sú komentár (zdroj, licencia, dátum stiahnutia). Kalendár má všetkých 366 dní (aj 29. 2.).
//!
//! Mená ostávajú v krabičke – nič sa neposiela von.

use crate::Jazyk;
use crate::datum::dni_v_mesiaci;
use std::collections::{BTreeMap, HashSet};

/// Voľba kalendára mien (R9) – nezávislá od jazyka prostredia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KalendarMien {
    /// české mená, potom slovenské
    CeskePrednostne,
    /// slovenské mená, potom české
    SlovenskePrednostne,
    /// meniny sa nezobrazia
    Ziadny,
}

impl KalendarMien {
    /// Voľby v ponuke Nastavení – rovnaké pre každý jazyk prostredia.
    pub const VSETKY: [KalendarMien; 3] =
        [KalendarMien::CeskePrednostne, KalendarMien::SlovenskePrednostne, KalendarMien::Ziadny];

    /// Predvolený kalendár pre jazyk: cs → české prednostne, sk → slovenské prednostne, en → české prednostne
    /// (mená sa neprekladajú; predvolený jazyk systému je čeština).
    pub fn predvoleny(j: Jazyk) -> KalendarMien {
        match j {
            Jazyk::Cs | Jazyk::En => KalendarMien::CeskePrednostne,
            Jazyk::Sk => KalendarMien::SlovenskePrednostne,
        }
    }

    /// Kalendár, ktorý platí: voľba používateľa, ak ju uložil (zmena jazyka ju neprepíše), inak predvolený pre jazyk.
    pub fn zvoleny(ulozeny: Option<KalendarMien>, j: Jazyk) -> KalendarMien {
        ulozeny.unwrap_or_else(|| KalendarMien::predvoleny(j))
    }

    /// Kód v nastavení karty (`kalendar_mien=`): `cz`, `sk`, `ziadny`.
    pub fn kod(self) -> &'static str {
        match self {
            KalendarMien::CeskePrednostne => "cz",
            KalendarMien::SlovenskePrednostne => "sk",
            KalendarMien::Ziadny => "ziadny",
        }
    }

    /// Voľba z kódu nastavenia – bez ohľadu na veľkosť písmen a diakritiku v slovách; neznámy kód = `None`.
    pub fn z_kodu(kod: &str) -> Option<KalendarMien> {
        Some(match kod.trim().to_lowercase().as_str() {
            "cz" | "cs" | "ceske" | "české" | "cesky" | "český" => KalendarMien::CeskePrednostne,
            "sk" | "slovenske" | "slovenské" | "slovensky" | "slovenský" => {
                KalendarMien::SlovenskePrednostne
            }
            "ziadny" | "žiadny" | "zadny" | "žádný" | "nie" | "ne" | "no" | "none" | "0" => {
                KalendarMien::Ziadny
            }
            _ => return None,
        })
    }
}

/// Pôvod skupiny mien v meninách.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Krajina {
    /// občiansky kalendár Česka
    Cz,
    /// kalendár Slovenska
    Sk,
}

impl Krajina {
    /// Kód krajiny pre obrazovku („CZ“, „SK“ – `tv::udalosti::Meniny`).
    pub fn kod(self) -> &'static str {
        match self {
            Krajina::Cz => "CZ",
            Krajina::Sk => "SK",
        }
    }
}

/// Jedna položka dňa v kalendári.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Polozka<'a> {
    Meno(&'a str),
    /// štátny sviatok alebo pamätný deň (v súbore `!text`)
    Sviatok(&'a str),
}

/// Tabuľky kalendárov mien v tvare súborov `data/` (text celého súboru).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabulkyMien<'a> {
    pub cz: &'a str,
    pub sk: &'a str,
}

impl TabulkyMien<'static> {
    /// Tabuľky vložené do programu – údaje z CI (vydanie `udaje-meniny`, vložené 5. 12. 2026); súbor len
    /// s hlavičkou = meniny tej krajiny sú prázdne.
    pub const VSTAVANE: TabulkyMien<'static> =
        TabulkyMien { cz: include_str!("../data/meniny-cz.tsv"), sk: include_str!("../data/meniny-sk.tsv") };
}

/// Riadky s údajmi (bez komentárov a prázdnych riadkov).
fn riadky_udajov(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines()
        .enumerate()
        .map(|(i, r)| (i + 1, r.trim_end_matches('\r')))
        .filter(|(_, r)| !r.trim().is_empty() && !r.starts_with('#'))
}

/// Má súbor kalendára aspoň jeden riadok s údajmi?
pub fn ma_udaje(text: &str) -> bool {
    riadky_udajov(text).next().is_some()
}

/// Kľúč dňa `MM-DD` → (mesiac, deň); deň musí existovať v priestupnom roku.
fn kluc_dna(k: &str) -> Option<(u8, u8)> {
    let b = k.as_bytes();
    if b.len() != 5 || b[2] != b'-' || !b.iter().enumerate().all(|(i, c)| i == 2 || c.is_ascii_digit()) {
        return None;
    }
    let (m, d) = (k[..2].parse::<u8>().ok()?, k[3..].parse::<u8>().ok()?);
    (d >= 1 && d <= dni_v_mesiaci(2024, m)).then_some((m, d))
}

/// Položky riadku (`meno|!sviatok|…`).
fn polozky(s: &str) -> impl Iterator<Item = Polozka<'_>> {
    s.split('|').map(str::trim).filter(|p| !p.is_empty()).map(|p| match p.strip_prefix('!') {
        Some(sv) => Polozka::Sviatok(sv.trim()),
        None => Polozka::Meno(p),
    })
}

/// Položky dňa zo súboru kalendára (prvý riadok s kľúčom dňa).
fn polozky_dna(text: &str, mesiac: u8, den: u8) -> Option<&str> {
    riadky_udajov(text).find_map(|(_, r)| {
        let (k, p) = r.split_once('\t')?;
        (kluc_dna(k) == Some((mesiac, den))).then_some(p)
    })
}

impl<'a> TabulkyMien<'a> {
    fn subor(&self, k: Krajina) -> &'a str {
        match k {
            Krajina::Cz => self.cz,
            Krajina::Sk => self.sk,
        }
    }

    /// Mená dňa v kalendári krajiny (bez sviatkov).
    fn mena_dna(&self, k: Krajina, mesiac: u8, d: u8) -> Vec<&'a str> {
        polozky_dna(self.subor(k), mesiac, d)
            .map(|p| {
                polozky(p)
                    .filter_map(|x| match x {
                        Polozka::Meno(m) => Some(m),
                        Polozka::Sviatok(_) => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn poradie(k: KalendarMien) -> &'static [Krajina] {
        match k {
            KalendarMien::CeskePrednostne => &[Krajina::Cz, Krajina::Sk],
            KalendarMien::SlovenskePrednostne => &[Krajina::Sk, Krajina::Cz],
            KalendarMien::Ziadny => &[],
        }
    }

    /// Meniny dňa (`mesiac` 1–12, `den` 1–31) v poradí voľby: skupina na krajinu, prázdne skupiny vynechané; meno,
    /// ktoré už je v skoršej skupine, sa neopakuje („Adam, Eva“ v CZ aj SK = len raz). Mená v pôvodnom tvare
    /// kalendára (bez prekladu), pri [`KalendarMien::Ziadny`] nič.
    pub fn meniny(&self, mesiac: u8, d: u8, k: KalendarMien) -> Vec<(Krajina, Vec<&'a str>)> {
        let mut uz: Vec<&str> = Vec::new();
        let mut v = Vec::new();
        for &krajina in Self::poradie(k) {
            let mut mena: Vec<&'a str> = Vec::new();
            for m in self.mena_dna(krajina, mesiac, d) {
                if uz.contains(&m) {
                    continue;
                }
                uz.push(m);
                mena.push(m);
            }
            if !mena.is_empty() {
                v.push((krajina, mena));
            }
        }
        v
    }

    /// Sviatky a pamätné dni dňa z kalendárov v poradí voľby (text v jazyku kalendára).
    pub fn sviatky(&self, mesiac: u8, d: u8, k: KalendarMien) -> Vec<(Krajina, Vec<&'a str>)> {
        Self::poradie(k)
            .iter()
            .filter_map(|&krajina| {
                let s: Vec<&'a str> = polozky_dna(self.subor(krajina), mesiac, d)
                    .map(|p| {
                        polozky(p)
                            .filter_map(|x| match x {
                                Polozka::Sviatok(s) => Some(s),
                                Polozka::Meno(_) => None,
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                (!s.is_empty()).then_some((krajina, s))
            })
            .collect()
    }
}

/// Meniny dňa z kalendárov vložených do programu (pozri [`TabulkyMien::meniny`]).
pub fn meniny(mesiac: u8, den: u8, k: KalendarMien) -> Vec<(Krajina, Vec<&'static str>)> {
    TabulkyMien::VSTAVANE.meniny(mesiac, den, k)
}

/// Sviatky dňa z kalendárov vložených do programu (pozri [`TabulkyMien::sviatky`]).
pub fn sviatky(mesiac: u8, den: u8, k: KalendarMien) -> Vec<(Krajina, Vec<&'static str>)> {
    TabulkyMien::VSTAVANE.sviatky(mesiac, den, k)
}

/// Výsledok kontroly súboru kalendára.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kontrola {
    /// dni s údajmi
    pub poloziek: usize,
    /// mien spolu
    pub mien: usize,
    /// chyby – súbor sa nesmie vložiť do programu
    pub chyby: Vec<String>,
    /// na posúdenie človekom (vypíšu sa, neopravujú sa potichu)
    pub upozornenia: Vec<String>,
}

fn platne_meno(m: &str) -> bool {
    let mut z = m.chars();
    z.next().is_some_and(char::is_uppercase)
        && m.chars().count() <= 40
        && m.chars().all(|c| c.is_alphabetic() || matches!(c, '-' | '\'' | ' ' | '.'))
}

/// Kontrola súboru kalendára (CI na skutočných údajoch): tvar riadkov, každý deň najviac raz, všetkých 366 dní
/// (aj 29. 2.), každý deň aspoň jedno meno alebo sviatok, žiadna položka dvakrát v jednom dni. Meno vo viacerých
/// dňoch je len upozornenie (vypíše sa na posúdenie). Súbor bez údajov (len hlavička) má `poloziek == 0`.
pub fn over_kalendar(text: &str) -> Kontrola {
    let mut k = Kontrola::default();
    let mut dni: BTreeMap<(u8, u8), usize> = BTreeMap::new();
    let mut kde: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (cislo, r) in riadky_udajov(text) {
        let Some((kluc, p)) = r.split_once('\t') else {
            k.chyby.push(format!("riadok {cislo}: chýba tabulátor medzi dňom a menami"));
            continue;
        };
        let Some((m, d)) = kluc_dna(kluc) else {
            k.chyby.push(format!("riadok {cislo}: „{kluc}“ nie je deň v tvare MM-DD"));
            continue;
        };
        if let Some(prvy) = dni.insert((m, d), cislo) {
            k.chyby.push(format!("riadok {cislo}: deň {kluc} je už v riadku {prvy}"));
        }
        let mut v_dni: HashSet<&str> = HashSet::new();
        let mut pocet = 0;
        for cast in p.split('|').map(str::trim) {
            if cast.is_empty() || cast == "!" {
                k.chyby.push(format!("riadok {cislo}: prázdna položka v dni {kluc}"));
                continue;
            }
            pocet += 1;
            if !v_dni.insert(cast) {
                k.chyby.push(format!("riadok {cislo}: „{cast}“ je v dni {kluc} dvakrát"));
            }
            if cast.starts_with('!') {
                continue;
            }
            if !platne_meno(cast) {
                k.chyby.push(format!(
                    "riadok {cislo}: „{cast}“ nevyzerá ako meno (veľké začiatočné písmeno, len písmená)"
                ));
                continue;
            }
            k.mien += 1;
            kde.entry(cast).or_default().push(kluc.to_string());
        }
        if pocet == 0 {
            k.chyby.push(format!("riadok {cislo}: deň {kluc} nemá meno ani sviatok"));
        }
    }
    k.poloziek = dni.len();
    if k.poloziek > 0 {
        let mut chybaju = Vec::new();
        for m in 1..=12u8 {
            for d in 1..=dni_v_mesiaci(2024, m) {
                if !dni.contains_key(&(m, d)) {
                    chybaju.push(format!("{m:02}-{d:02}"));
                }
            }
        }
        if !chybaju.is_empty() {
            k.chyby.push(format!("chýbajúce dni ({} z 366): {}", chybaju.len(), chybaju.join(", ")));
        }
    }
    for (meno, dni) in kde {
        if dni.len() > 1 {
            k.upozornenia.push(format!("meno „{meno}“ je vo viacerých dňoch: {}", dni.join(", ")));
        }
    }
    k
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Skúšobné údaje (len pre skúšky – nie skutočný kalendár; ten stiahne CI zo zdrojov v zdroje.json).
    const SKUSKA_CZ: &str = "# skúšobný kalendár CZ\n01-01\t!Nový rok\n11-30\tOndřej\n\
                             12-24\tAdam|Eva|!Štědrý den\n02-29\tHorymír\n10-06\tBohumil\n";
    const SKUSKA_SK: &str = "# skúšobný kalendár SK\r\n11-30\tOndrej|Andrej\r\n12-24\tAdam|Eva\r\n";

    fn t() -> TabulkyMien<'static> {
        TabulkyMien { cz: SKUSKA_CZ, sk: SKUSKA_SK }
    }

    fn texty(v: &[(Krajina, Vec<&str>)]) -> Vec<(&'static str, Vec<String>)> {
        v.iter().map(|(k, m)| (k.kod(), m.iter().map(|s| s.to_string()).collect())).collect()
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn poradie_podla_volby_r9() {
        let t = t();
        assert_eq!(
            texty(&t.meniny(11, 30, KalendarMien::CeskePrednostne)),
            vec![("CZ", s(&["Ondřej"])), ("SK", s(&["Ondrej", "Andrej"]))]
        );
        assert_eq!(
            texty(&t.meniny(11, 30, KalendarMien::SlovenskePrednostne)),
            vec![("SK", s(&["Ondrej", "Andrej"])), ("CZ", s(&["Ondřej"]))]
        );
        assert!(t.meniny(11, 30, KalendarMien::Ziadny).is_empty(), "žiadny kalendár → nič");
        // rovnaké mená v oboch kalendároch sa neopakujú; sviatok nie je meno
        assert_eq!(
            texty(&t.meniny(12, 24, KalendarMien::SlovenskePrednostne)),
            vec![("SK", s(&["Adam", "Eva"]))]
        );
        // deň bez mena (len sviatok) a deň, ktorý v kalendári nie je
        assert!(t.meniny(1, 1, KalendarMien::CeskePrednostne).is_empty());
        assert!(t.meniny(3, 3, KalendarMien::CeskePrednostne).is_empty());
        assert_eq!(texty(&t.meniny(2, 29, KalendarMien::CeskePrednostne)), vec![("CZ", s(&["Horymír"]))]);
    }

    #[test]
    fn mena_bez_prekladu_v_kazdom_jazyku() {
        // rozhodnutie vlastníka 5. 12. 2026: mená sa neprekladajú – v angličtine české mená v pôvodnom tvare
        let t = t();
        let en = KalendarMien::zvoleny(None, Jazyk::En);
        assert_eq!(en, KalendarMien::CeskePrednostne);
        assert_eq!(
            texty(&t.meniny(11, 30, en)),
            vec![("CZ", s(&["Ondřej"])), ("SK", s(&["Ondrej", "Andrej"]))]
        );
        assert_eq!(texty(&t.meniny(10, 6, en)), vec![("CZ", s(&["Bohumil"]))]);
    }

    #[test]
    fn sviatky_dna() {
        let t = t();
        assert_eq!(t.sviatky(12, 24, KalendarMien::CeskePrednostne), vec![(Krajina::Cz, vec!["Štědrý den"])]);
        assert_eq!(t.sviatky(1, 1, KalendarMien::SlovenskePrednostne), vec![(Krajina::Cz, vec!["Nový rok"])]);
        assert!(t.sviatky(11, 30, KalendarMien::CeskePrednostne).is_empty());
        assert!(t.sviatky(1, 1, KalendarMien::Ziadny).is_empty());
    }

    #[test]
    fn volba_kalendara_a_kody() {
        assert_eq!(KalendarMien::predvoleny(Jazyk::Cs), KalendarMien::CeskePrednostne);
        assert_eq!(KalendarMien::predvoleny(Jazyk::Sk), KalendarMien::SlovenskePrednostne);
        assert_eq!(KalendarMien::predvoleny(Jazyk::En), KalendarMien::CeskePrednostne);
        // zmena jazyka neprepíše voľbu používateľa
        assert_eq!(
            KalendarMien::zvoleny(Some(KalendarMien::CeskePrednostne), Jazyk::Sk),
            KalendarMien::CeskePrednostne
        );
        assert_eq!(KalendarMien::zvoleny(None, Jazyk::Sk), KalendarMien::SlovenskePrednostne);
        for k in KalendarMien::VSETKY {
            assert_eq!(KalendarMien::z_kodu(k.kod()), Some(k));
        }
        assert_eq!(KalendarMien::z_kodu(" Žiadny "), Some(KalendarMien::Ziadny));
        assert_eq!(KalendarMien::z_kodu("CS"), Some(KalendarMien::CeskePrednostne));
        assert_eq!(KalendarMien::z_kodu("de"), None);
        // anglické podoby sa od 5. 12. 2026 nepoužívajú – starý kód „en“ je neznámy (predvolený podľa jazyka)
        assert_eq!(KalendarMien::z_kodu("en"), None);
        assert_eq!((Krajina::Cz.kod(), Krajina::Sk.kod()), ("CZ", "SK"));
    }

    #[test]
    fn kontrola_suboru_kalendara() {
        // neúplný skúšobný kalendár: tvar je dobrý, chýbajú dni
        let k = over_kalendar(SKUSKA_CZ);
        assert_eq!((k.poloziek, k.mien), (4 + 1, 5));
        assert_eq!(k.chyby.len(), 1, "{:?}", k.chyby);
        assert!(k.chyby[0].starts_with("chýbajúce dni (361 z 366)"), "{:?}", k.chyby);
        // úplný kalendár (366 dní vrátane 29. 2.) bez chýb; meno vo viacerých dňoch je len upozornenie
        let mut uplny = String::from("# celý rok\n");
        let mut i = 0u16;
        for m in 1..=12u8 {
            for d in 1..=dni_v_mesiaci(2024, m) {
                // skúšobné mená z písmen („Naa“, „Nab“, …), jedno meno v dvoch dňoch
                let meno = if (m, d) == (5, 18) || (m, d) == (12, 21) {
                    "Natálie".to_string()
                } else {
                    format!("N{}{}", char::from(b'a' + (i / 26) as u8), char::from(b'a' + (i % 26) as u8))
                };
                i += 1;
                uplny += &format!("{m:02}-{d:02}\t{meno}\n");
            }
        }
        let k = over_kalendar(&uplny);
        assert_eq!(k.poloziek, 366);
        assert!(k.chyby.is_empty(), "{:?}", k.chyby);
        assert_eq!(k.upozornenia, vec!["meno „Natálie“ je vo viacerých dňoch: 05-18, 12-21".to_string()]);
        // chyby tvaru
        let k = over_kalendar(
            "13-01\tJan\n02-30\tJan\n01-01 Jan\n01-01\tJan|Jan\n01-01\t!Nový rok\n01-02\t|\n01-03\tjan\n",
        );
        let c = k.chyby.join("\n");
        for ocakavane in [
            "riadok 1: „13-01“ nie je deň",
            "riadok 2: „02-30“ nie je deň",
            "riadok 3: chýba tabulátor",
            "riadok 4: „Jan“ je v dni 01-01 dvakrát",
            "riadok 5: deň 01-01 je už v riadku 4",
            "riadok 6: prázdna položka",
            "riadok 6: deň 01-02 nemá meno ani sviatok",
            "riadok 7: „jan“ nevyzerá ako meno",
        ] {
            assert!(c.contains(ocakavane), "chýba „{ocakavane}“ v:\n{c}");
        }
        // súbor len s hlavičkou nemá údaje
        assert!(!ma_udaje("# len hlavička\n\n") && ma_udaje(SKUSKA_SK));
        assert_eq!(over_kalendar("# len hlavička\n"), Kontrola::default());
    }

    /// Skutočné údaje v `data/` (CI): ak už sú vložené, musia prejsť kontrolou – 366 dní, žiadna položka dvakrát
    /// v dni. Upozornenia sa vypíšu.
    #[test]
    fn skutocne_udaje_su_platne() {
        let t = TabulkyMien::VSTAVANE;
        for (meno, text) in [("meniny-cz.tsv", t.cz), ("meniny-sk.tsv", t.sk)] {
            if !ma_udaje(text) {
                println!("{meno}: bez údajov – čaká na vloženie z CI (vydanie udaje-meniny, A16)");
                let krajina = if meno == "meniny-cz.tsv" { Krajina::Cz } else { Krajina::Sk };
                assert!(meniny(11, 30, KalendarMien::CeskePrednostne).iter().all(|(k, _)| *k != krajina));
                continue;
            }
            let k = over_kalendar(text);
            for u in &k.upozornenia {
                println!("{meno}: UPOZORNENIE {u}");
            }
            assert!(k.chyby.is_empty(), "{meno}:\n{}", k.chyby.join("\n"));
            assert_eq!(k.poloziek, 366, "{meno}");
            println!("{meno}: 366 dní, {} mien – v poriadku", k.mien);
        }
        if !ma_udaje(t.cz) && !ma_udaje(t.sk) {
            assert!(
                meniny(11, 30, KalendarMien::SlovenskePrednostne).is_empty(),
                "bez údajov sú meniny prázdne"
            );
        }
    }
}

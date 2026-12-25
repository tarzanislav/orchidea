//! **H428 (vlákno A, 25. 12. 2026) – jazyk originálu a anglický názov titulov zo zberača** (doplnok k H411 a H217).
//! Server S3 jazyk originálu ani anglický názov v súhrne neposiela; filter „Jazyk originálu“ a anglický názov pod
//! plagátom (`SuhrnPolozky::jazyk_originalu`, `SuhrnPolozky::anglicky_nazov`) ich dostanú rovnakou cestou ako
//! krajiny pôvodu ([`crate::krajiny`]) – **tou istou žiadosťou krabičky**, nič navyše na krabičke:
//!
//! - **Žiadosť** `ziadost=krajiny` s poľom [`POLE_ZIADOSTI`]`=1` (proces 1 KLÍČA ho pridá) – riadky titulov ako pri
//!   krajinách (len druh a čísla IMDb, TMDB). Starý zberač pole nepozná a odpovie po starom (4 polia).
//! - **Odpoveď s jazykmi** (len na žiadosť s poľom): `druh|imdb|tmdb|kódy krajín|jazyky|anglický názov`, napr.
//!   `film|tt0000001|11|KR|ko|Invented%20Title` – jazyky ISO 639-1 (malé písmená, viac čiarkou), `-` = nenájdené,
//!   `?` = zatiaľ nezistené; anglický názov kódovaný ([`do_pola`]), `-` = nie je. [`odpoved_z_bajtov`] prečíta aj
//!   starú odpoveď (jazyk potom `None`).
//! - **Pamäť zberača** `MERANIA\_krajiny\JAZYKY.TXT` – **len pridávanie riadkov** (v ZBER_MERANI sa nič nemaže;
//!   neskorší riadok titulu platí): `imdb|tmdb-druh|jazyky|anglický názov|dátum|zdroj`, napr.
//!   `tt0000001|11-film|ko|Invented%20Title|2026-12-25|wikidata`, `-|7-serial|-|-|2026-12-25|wikidata+tmdb`
//!   (nenájdené). Rovnaký riadok má slot `jazyky` na karte krabičky a súbor `S3JAZYK.TXT` v obraze pre používateľa.
//! - **Nenájdené** (bez jazyka) sa hľadá znova najskôr o [`crate::krajiny::OPAKOVAT_NENAJDENE_DNI`] dní; anglický
//!   názov bez jazyka sa zapamätá a použije aj tak.
//! - **Súkromie:** `Debug` bez čísel titulov a bez názvov (číslo aj názov prezradia titul); do denníkov len počty.

use crate::krajiny::{Druh, OPAKOVAT_NENAJDENE_DNI, Titul, datum, den_z_datumu};

/// Pole správy `ziadost=krajiny`: krabička chce aj jazyky (`1`).
pub const POLE_ZIADOSTI: &str = "jazyky";
/// Súbor pamäte zberača v `MERANIA\_krajiny\` (len pridávanie riadkov).
pub const SUBOR: &str = "JAZYKY.TXT";
/// Najviac jazykov jedného titulu (Wikidata môže mať pri koprodukcii viac rovnocenných).
pub const NAJVIAC_JAZYKOV: usize = 4;
/// Najviac znakov anglického názvu.
pub const NAJVIAC_ZNAKOV_NAZVU: usize = 200;
/// „Nenájdené“ v poli jazykov a „nie je“ v poli názvu.
pub const NENAJDENE: &str = "-";
/// „Zatiaľ nezistené“ v odpovedi.
pub const NEZISTENE: &str = "?";

/// Kód jazyka ISO 639-1 (dve malé písmená ASCII).
pub fn platny_jazyk(k: &str) -> bool {
    k.len() == 2 && k.bytes().all(|b| b.is_ascii_lowercase())
}

/// Jazyky z textu (`ko`, `en,fr`, aj veľkými písmenami): platné, bez opakovania, najviac [`NAJVIAC_JAZYKOV`].
pub fn jazyky_z_textu(t: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for k in t.split(',') {
        let k = k.trim().to_ascii_lowercase();
        if platny_jazyk(&k) && !v.contains(&k) && v.len() < NAJVIAC_JAZYKOV {
            v.push(k);
        }
    }
    v
}

/// Anglický názov upravený na uloženie: bez riadiacich znakov, orezaný, najviac [`NAJVIAC_ZNAKOV_NAZVU`] znakov;
/// prázdny → `None`.
pub fn uprav_nazov(t: &str) -> Option<String> {
    let s: String = t.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let s: String = s.trim().chars().take(NAJVIAC_ZNAKOV_NAZVU).collect();
    let s = s.trim_end().to_string();
    (!s.is_empty()).then_some(s)
}

/// **Kódovanie poľa** (RFC 3986 2.1 – `%XX` bajtov UTF-8): `%`, `|`, `,` a riadiace znaky vždy; `-` a `?` na
/// začiatku (inak by pole vyzeralo ako „nie je“ či „nezistené“). Ostatné znaky (aj diakritika) ostanú.
pub fn do_pola(t: &str) -> String {
    let mut s = String::with_capacity(t.len());
    for (i, c) in t.chars().enumerate() {
        if c == '%' || c == '|' || c == ',' || c.is_control() || (i == 0 && (c == '-' || c == '?')) {
            let mut b = [0u8; 4];
            for x in c.encode_utf8(&mut b).bytes() {
                s += &format!("%{x:02X}");
            }
        } else {
            s.push(c);
        }
    }
    s
}

/// Pole späť ([`do_pola`]); neplatné `%` ostane, ako je. Výsledok upravený ([`uprav_nazov`]).
pub fn z_pola(t: &str) -> Option<String> {
    let b = t.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |x: u8| (x as char).to_digit(16);
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            v.push((h * 16 + l) as u8);
            i += 3;
        } else {
            v.push(b[i]);
            i += 1;
        }
    }
    uprav_nazov(&String::from_utf8_lossy(&v))
}

/// Čo zberač vie o jazyku titulu.
#[derive(Clone, PartialEq, Eq)]
pub enum VysledokJazyka {
    /// zberač titul hľadal: jazyky (prázdne = nenájdené) a anglický názov, ak je
    Zistene { jazyky: Vec<String>, anglicky: Option<String> },
    /// zatiaľ nezistené – opýtať sa neskôr
    Nezistene,
}

impl std::fmt::Debug for VysledokJazyka {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VysledokJazyka::Zistene { jazyky, anglicky } => {
                write!(f, "Zistene(jazykov {}, názov {})", jazyky.len(), anglicky.is_some())
            }
            VysledokJazyka::Nezistene => f.write_str("Nezistene"),
        }
    }
}

impl VysledokJazyka {
    /// Dve polia odpovede `jazyky|názov`.
    fn polia(&self) -> String {
        match self {
            VysledokJazyka::Zistene { jazyky, anglicky } => format!(
                "{}|{}",
                if jazyky.is_empty() { NENAJDENE.to_string() } else { jazyky.join(",") },
                anglicky.as_deref().map_or(NENAJDENE.to_string(), do_pola)
            ),
            VysledokJazyka::Nezistene => format!("{NEZISTENE}|{NENAJDENE}"),
        }
    }

    fn z_poli(jazyky: &str, nazov: &str) -> Option<VysledokJazyka> {
        let anglicky = match nazov.trim() {
            NENAJDENE | "" => None,
            n => z_pola(n),
        };
        match jazyky.trim() {
            NEZISTENE => Some(VysledokJazyka::Nezistene),
            NENAJDENE => Some(VysledokJazyka::Zistene { jazyky: Vec::new(), anglicky }),
            j => {
                let jazyky = jazyky_z_textu(j);
                (!jazyky.is_empty()).then_some(VysledokJazyka::Zistene { jazyky, anglicky })
            }
        }
    }
}

/// **Odpoveď s jazykmi:** riadok `druh|imdb|tmdb|kódy|jazyky|názov` na titul.
pub fn odpoved_do_bajtov(v: &[(Titul, crate::krajiny::Vysledok, VysledokJazyka)]) -> Vec<u8> {
    let o: Vec<(Titul, crate::krajiny::Vysledok)> =
        v.iter().map(|(t, k, _)| (t.clone(), k.clone())).collect();
    let stara = crate::krajiny::odpoved_do_bajtov(&o);
    let mut t = String::new();
    for (r, (_, _, j)) in String::from_utf8_lossy(&stara).lines().zip(v) {
        t += &format!("{r}|{}\n", j.polia());
    }
    t.into_bytes()
}

/// Odpoveď (s jazykmi aj stará) → (titul, krajiny, jazyk); `None` pri jazyku = riadok starej odpovede (4 polia).
/// Neplatné riadky sa vynechajú.
#[allow(clippy::type_complexity)]
pub fn odpoved_z_bajtov(d: &[u8]) -> Vec<(Titul, crate::krajiny::Vysledok, Option<VysledokJazyka>)> {
    let d = d.get(..crate::krajiny::NAJVIAC_BAJTOV.min(d.len())).unwrap_or_default();
    String::from_utf8_lossy(d)
        .lines()
        .filter_map(|r| {
            let p: Vec<&str> = r.trim().split('|').collect();
            let (stary, jazyk) = match p.len() {
                4 => (r.trim().to_string(), None),
                6 => (p[..4].join("|"), Some(VysledokJazyka::z_poli(p[4], p[5])?)),
                _ => return None,
            };
            let (t, k) = crate::krajiny::odpoved_z_bajtov(stary.as_bytes()).into_iter().next()?;
            Some((t, k, jazyk))
        })
        .collect()
}

// ------------------------------------------------------------------------------------- pamäť (riadky)

/// Riadok pamäte jazykov: titul, jazyky (prázdne = nenájdené), anglický názov, deň (dni od 1970), zdroj.
#[derive(Clone, PartialEq, Eq)]
pub struct ZaznamJazyka {
    pub titul: Titul,
    /// prázdne = jazyk nenájdený
    pub jazyky: Vec<String>,
    pub anglicky: Option<String>,
    /// deň zápisu (dni od 1. 1. 1970, UTC)
    pub den: u32,
    /// zdroje údajov (`wikidata`, `tmdb`, `wikidata+tmdb`), pri nenájdenom zdroje, ktoré sa pýtali; krabička `zberac`
    pub zdroj: String,
}

impl std::fmt::Debug for ZaznamJazyka {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "ZaznamJazyka({:?}, jazykov {}, názov {}, deň {}, {})",
            self.titul,
            self.jazyky.len(),
            self.anglicky.is_some(),
            self.den,
            self.zdroj
        )
    }
}

impl ZaznamJazyka {
    /// Riadok `imdb|tmdb-druh|jazyky|názov|RRRR-MM-DD|zdroj` (bez konca riadku).
    pub fn riadok(&self) -> String {
        format!(
            "{}|{}-{}|{}|{}|{}|{}",
            self.titul.imdb.as_deref().unwrap_or("-"),
            self.titul.tmdb.map_or(String::new(), |t| t.to_string()),
            self.titul.druh.text(),
            if self.jazyky.is_empty() { NENAJDENE.to_string() } else { self.jazyky.join(",") },
            self.anglicky.as_deref().map_or(NENAJDENE.to_string(), do_pola),
            datum(self.den),
            self.zdroj
        )
    }

    /// Riadok pamäte → záznam; neplatný (aj komentár `#`) → `None`.
    pub fn z_riadku(r: &str) -> Option<ZaznamJazyka> {
        let r = r.trim();
        if r.starts_with('#') {
            return None;
        }
        let p: Vec<&str> = r.split('|').collect();
        if !(5..=6).contains(&p.len()) {
            return None;
        }
        let (tmdb, druh) = p[1].trim().rsplit_once('-')?;
        let imdb = Some(p[0].trim()).filter(|i| *i != "-");
        let tmdb = if tmdb.is_empty() { None } else { Some(tmdb.parse::<u64>().ok()?) };
        let titul = Titul::novy(Druh::z_textu(druh)?, imdb, tmdb)?;
        let jazyky = match p[2].trim() {
            NENAJDENE => Vec::new(),
            j => {
                let v = jazyky_z_textu(j);
                if v.is_empty() {
                    return None;
                }
                v
            }
        };
        let anglicky = match p[3].trim() {
            NENAJDENE | "" => None,
            n => z_pola(n),
        };
        let den = den_z_datumu(p[4].trim())?;
        let zdroj: String = p
            .get(5)
            .unwrap_or(&"")
            .trim()
            .chars()
            .filter(|c| c.is_ascii_lowercase() || *c == '+')
            .take(24)
            .collect();
        Some(ZaznamJazyka { titul, jazyky, anglicky, den, zdroj })
    }
}

/// **Pamäť jazykov** z riadkov: neskorší riadok toho istého titulu (podľa IMDb, alebo TMDB a druhu) platí.
#[derive(Default, Clone)]
pub struct PamatJazykov {
    imdb: std::collections::HashMap<String, ZaznamJazyka>,
    tmdb: std::collections::HashMap<(Druh, u64), ZaznamJazyka>,
}

impl std::fmt::Debug for PamatJazykov {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PamatJazykov(imdb {}, tmdb {})", self.imdb.len(), self.tmdb.len())
    }
}

impl PamatJazykov {
    /// Pamäť z textu (neplatné riadky sa vynechajú).
    pub fn z_textu(t: &str) -> PamatJazykov {
        let mut p = PamatJazykov::default();
        for z in t.lines().filter_map(ZaznamJazyka::z_riadku) {
            p.pridaj(z);
        }
        p
    }

    /// Pridá záznam (prepíše starší záznam titulu v pamäti – súbor len rastie).
    pub fn pridaj(&mut self, z: ZaznamJazyka) {
        if let Some(i) = &z.titul.imdb {
            self.imdb.insert(i.clone(), z.clone());
        }
        if let Some(t) = z.titul.tmdb {
            self.tmdb.insert((z.titul.druh, t), z);
        }
    }

    /// Všetky záznamy ako text (riadok na záznam, LF, zoradené; titul s oboma číslami raz).
    pub fn riadky(&self) -> String {
        let mut v: std::collections::BTreeSet<String> =
            self.imdb.values().map(ZaznamJazyka::riadok).collect();
        v.extend(self.tmdb.values().map(ZaznamJazyka::riadok));
        v.into_iter().map(|r| r + "\n").collect()
    }

    /// Počet titulov (podľa IMDb a TMDB).
    pub fn pocet(&self) -> (usize, usize) {
        (self.imdb.len(), self.tmdb.len())
    }

    /// Čo pamäť vie o titule: záznam s jazykom (ktorýkoľvek), inak s názvom, inak najnovší; nič → `None`.
    pub fn najdi(&self, t: &Titul) -> Option<&ZaznamJazyka> {
        let a = t.imdb.as_ref().and_then(|i| self.imdb.get(i));
        let b = t.tmdb.and_then(|n| self.tmdb.get(&(t.druh, n)));
        match (a, b) {
            (Some(x), Some(y)) => {
                let vaha = |z: &ZaznamJazyka| (!z.jazyky.is_empty(), z.anglicky.is_some(), z.den);
                Some(if vaha(y) > vaha(x) { y } else { x })
            }
            (x, y) => x.or(y),
        }
    }

    /// Odpoveď o titule v deň `dnes`: záznam s jazykom; bez jazyka mladší ako
    /// [`OPAKOVAT_NENAJDENE_DNI`] dní → tiež (nenájdené, prípadne s názvom); inak `None` (treba hľadať).
    pub fn vysledok(&self, t: &Titul, dnes: u32) -> Option<VysledokJazyka> {
        let z = self.najdi(t)?;
        (!z.jazyky.is_empty() || dnes.saturating_sub(z.den) < OPAKOVAT_NENAJDENE_DNI)
            .then(|| VysledokJazyka::Zistene { jazyky: z.jazyky.clone(), anglicky: z.anglicky.clone() })
    }

    /// Jazyk a anglický názov titulu na zobrazenie (aj zo starého „nenájdené“ – názov platí ďalej).
    pub fn udaje(&self, t: &Titul) -> (Option<String>, Option<String>) {
        self.najdi(t).map_or((None, None), |z| (z.jazyky.first().cloned(), z.anglicky.clone()))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::krajiny::Vysledok;

    fn t(d: Druh, i: Option<&str>, n: Option<u64>) -> Titul {
        Titul::novy(d, i, n).unwrap()
    }

    /// Vymyslené tituly a názvy (nie z knižnice vlastníka).
    #[test]
    fn h428_kodovanie_pola() {
        assert_eq!(do_pola("Invented Title"), "Invented Title");
        assert_eq!(do_pola("A|B, 100% -x"), "A%7CB%2C 100%25 -x");
        assert_eq!(do_pola("-"), "%2D");
        assert_eq!(do_pola("?Who"), "%3FWho");
        assert_eq!(do_pola("a\r\nb"), "a%0D%0Ab");
        for n in ["Invented Title", "A|B, 100% -x", "-", "?Who", "Čarovný Les", "x%y"] {
            assert_eq!(z_pola(&do_pola(n)).as_deref(), Some(n), "{n}");
        }
        assert_eq!(z_pola("a%0D%0Ab").as_deref(), Some("a  b"), "riadiace znaky preč");
        assert_eq!(z_pola("%zz%4").as_deref(), Some("%zz%4"), "neplatné % ostane");
        assert_eq!(z_pola("   "), None);
        assert_eq!(uprav_nazov(&"x".repeat(500)).unwrap().chars().count(), NAJVIAC_ZNAKOV_NAZVU);
        assert_eq!(jazyky_z_textu("KO, en,ko,eng,x"), ["ko", "en"]);
    }

    #[test]
    fn h428_odpoved_tam_a_spat_aj_stara() {
        let a = t(Druh::Film, Some("tt0000001"), Some(11));
        let b = t(Druh::Serial, None, Some(7));
        let c = t(Druh::Film, Some("tt0000003"), None);
        let v = vec![
            (
                a.clone(),
                Vysledok::Kody(vec!["KR".into()]),
                VysledokJazyka::Zistene {
                    jazyky: vec!["ko".into()],
                    anglicky: Some("Invented | Title".into()),
                },
            ),
            (b.clone(), Vysledok::Nenajdene, VysledokJazyka::Zistene { jazyky: vec![], anglicky: None }),
            (c.clone(), Vysledok::Nezistene, VysledokJazyka::Nezistene),
        ];
        let d = odpoved_do_bajtov(&v);
        assert_eq!(
            String::from_utf8_lossy(&d),
            "film|tt0000001|11|KR|ko|Invented %7C Title\nserial|-|7|-|-|-\nfilm|tt0000003|-|?|?|-\n"
        );
        let o = odpoved_z_bajtov(&d);
        assert_eq!(o.len(), 3);
        for ((t1, k1, j1), (t2, k2, j2)) in o.iter().zip(&v) {
            assert_eq!((t1, k1, j1.as_ref()), (t2, k2, Some(j2)));
        }
        // stará odpoveď (starý zberač): jazyk None; zlé riadky preč
        let o = odpoved_z_bajtov(b"film|tt0000001|11|KR\nzle\nfilm|-|5|US|xx1|-\nfilm|-|6|US|en\n");
        assert_eq!(o, vec![(a.clone(), Vysledok::Kody(vec!["KR".into()]), None)]);
        // Debug bez čísel a názvov
        assert!(!format!("{:?}", v[0].2).contains("Invented"));
    }

    #[test]
    fn h428_pamat_riadky_neskorsi_plati_a_nenajdene_30_dni() {
        let d = den_z_datumu("2026-12-25").unwrap();
        let a = t(Druh::Film, Some("tt0000001"), Some(11));
        let z = ZaznamJazyka {
            titul: a.clone(),
            jazyky: vec!["ko".into()],
            anglicky: Some("Invented Title".into()),
            den: d,
            zdroj: "wikidata".into(),
        };
        assert_eq!(z.riadok(), "tt0000001|11-film|ko|Invented Title|2026-12-25|wikidata");
        assert_eq!(ZaznamJazyka::z_riadku(&z.riadok()), Some(z.clone()));
        let s = t(Druh::Serial, None, Some(7));
        let n = ZaznamJazyka {
            titul: s.clone(),
            jazyky: vec![],
            anglicky: Some("Only English".into()),
            den: d - 31,
            zdroj: "wikidata+tmdb".into(),
        };
        assert_eq!(n.riadok(), "-|7-serial|-|Only English|2026-11-24|wikidata+tmdb");
        assert_eq!(ZaznamJazyka::z_riadku(&n.riadok()), Some(n.clone()));
        assert_eq!(ZaznamJazyka::z_riadku("# x"), None);
        assert_eq!(ZaznamJazyka::z_riadku("tt0000001|11-film|xyz|-|2026-12-25|x"), None);
        assert_eq!(ZaznamJazyka::z_riadku("tt0000001|11-film|ko|-"), None);
        let p = PamatJazykov::z_textu(&format!("{}\nzlý\n{}\n", z.riadok(), n.riadok()));
        assert_eq!(p.pocet(), (1, 2));
        assert_eq!(
            p.vysledok(&t(Druh::Film, None, Some(11)), d),
            Some(VysledokJazyka::Zistene {
                jazyky: vec!["ko".into()],
                anglicky: Some("Invented Title".into())
            })
        );
        assert_eq!(p.vysledok(&t(Druh::Serial, None, Some(11)), d), None, "seriál 11 ≠ film 11");
        // nenájdené pred 31 dňami → hľadať znova; názov sa použije aj tak
        assert_eq!(p.vysledok(&s, d), None);
        assert!(p.vysledok(&s, d - 2).is_some());
        assert_eq!(p.udaje(&s), (None, Some("Only English".into())));
        // neskorší riadok platí; záznam s jazykom má prednosť pred „nenájdené“ druhého čísla
        let mut p2 = p.clone();
        p2.pridaj(ZaznamJazyka {
            titul: t(Druh::Film, Some("tt0000001"), None),
            jazyky: vec![],
            anglicky: None,
            den: d + 1,
            zdroj: "wikidata".into(),
        });
        assert_eq!(p2.udaje(&a), (Some("ko".into()), Some("Invented Title".into())));
        // text pamäte späť rovnaký
        assert_eq!(PamatJazykov::z_textu(&p.riadky()).riadky(), p.riadky());
        assert!(!format!("{p:?} {z:?}").contains("0000001") && !format!("{z:?}").contains("Invented"));
    }
}

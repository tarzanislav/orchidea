//! **H217 (11. 12. 2026) – krajina pôvodu titulov zo zberača** (súhlas vlastníka 11. 12. 09:13: Wikidata áno,
//! zdroje sa uverejnia; von smú ísť **len čísla titulov** IMDb a TMDB a **len zo servera zberača**, nie z krabičiek;
//! zmena 09:15: tituly bez IMDb cez TMDB – Wikidata podľa TMDB, potom API TMDB s kľúčom vlastníka).
//!
//! Server médií S3 krajinu pôvodu neposiela (H172), posiela len čísla titulov TMDB a IMDb (H212). Filter Krajina
//! v Náhodnom výbere (H207) preto dostane kódy krajín od zberača:
//!
//! ```text
//! krabička (vlákno S3) ──▶ /run/sklenik/krajiny/ziadost ──▶ proces 1 ──(ziadost=krajiny, riadky titulov)──▶ zberač
//!     ◀── /run/sklenik/krajiny/odpoved ◀── proces 1 ◀──(riadky s kódmi krajín)── zberač (pamäť _krajiny\KRAJINY.TXT)
//! ```
//!
//! - **Žiadosť** (UTF-8, riadok na titul, LF alebo CRLF): `film|tt0099785|771`, `serial|-|1399` – druh, IMDb
//!   (`tt` a 7 až 10 číslic) alebo `-`, TMDB (kladné číslo) alebo `-`. Žiadne mená, názvy ani cesty. Najviac
//!   [`NAJVIAC_V_ZIADOSTI`] titulov; titul bez IMDb aj TMDB sa vynechá.
//! - **Odpoveď:** rovnaké tri polia a kódy krajín ISO 3166-1 alpha-2 (`US`, viac oddelených čiarkou `CZ,SK`),
//!   `-` = nenájdené (zberač sa znova opýta najskôr o [`OPAKOVAT_NENAJDENE_DNI`] dní), `?` = zatiaľ nezistené
//!   (krabička sa opýta znova neskôr).
//! - **Pamäť zberača** `MERANIA\_krajiny\KRAJINY.TXT` (na PC `ZBER_MERANI\_krajiny\`) – **len pridávanie riadkov**
//!   (nič sa nemaže ani neprepisuje; neskorší riadok toho istého titulu platí): `imdb|tmdb-druh|kody|dátum|zdroj`,
//!   napr. `tt0099785|771-film|US|2026-12-11|wikidata`, `-|1399-serial|US|2026-12-11|tmdb`,
//!   `tt0000001|-film|-|2026-12-11|wikidata` (nenájdené).
//! - **Spätná kompatibilita (H167 K1):** starý zberač žiadosť nepozná → krabička to zapíše raz a skúsi o hodinu.
//! - **Súkromie:** `Debug` bez čísel titulov (číslo titulu prezradí titul); do denníkov len počty.

/// Krabička → zberač: zoznam titulov v obsahu správy (odpoveď = riadky s kódmi krajín).
pub const ZIADOST: &str = "krajiny";
/// Priečinok pamäte v koreni meraní (zberač) – `MERANIA\_krajiny\`.
pub const PRIECINOK: &str = "_krajiny";
/// Súbor pamäte (len pridávanie riadkov).
pub const SUBOR: &str = "KRAJINY.TXT";
/// Najviac titulov v jednej žiadosti krabičky.
pub const NAJVIAC_V_ZIADOSTI: usize = 300;
/// Najväčšia žiadosť a odpoveď (300 riadkov po ~ 60 B).
pub const NAJVIAC_BAJTOV: usize = 64 << 10;
/// Nenájdený titul sa znova hľadá najskôr po toľkých dňoch.
pub const OPAKOVAT_NENAJDENE_DNI: u32 = 30;
/// Najviac kódov krajín jedného titulu.
pub const NAJVIAC_KODOV: usize = 12;
/// Kódy „nenájdené“ v odpovedi a v pamäti.
pub const NENAJDENE: &str = "-";
/// Kódy „zatiaľ nezistené“ v odpovedi.
pub const NEZISTENE: &str = "?";

/// Druh titulu – TMDB má pre film a seriál oddelené čísla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Druh {
    Film,
    Serial,
}

impl Druh {
    pub fn text(self) -> &'static str {
        match self {
            Druh::Film => "film",
            Druh::Serial => "serial",
        }
    }

    pub fn z_textu(t: &str) -> Option<Druh> {
        match t.trim() {
            "film" => Some(Druh::Film),
            "serial" => Some(Druh::Serial),
            _ => None,
        }
    }
}

/// Titul podľa čísel IMDb a TMDB. `Debug` bez čísel.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Titul {
    pub druh: Druh,
    pub imdb: Option<String>,
    pub tmdb: Option<u64>,
}

impl std::fmt::Debug for Titul {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let a = |b: bool| if b { "áno" } else { "nie" };
        write!(
            f,
            "Titul({}, imdb {}, tmdb {})",
            self.druh.text(),
            a(self.imdb.is_some()),
            a(self.tmdb.is_some())
        )
    }
}

impl Titul {
    /// Titul s overenými číslami (neplatné IMDb či nulové TMDB = žiadne); bez oboch → `None`.
    pub fn novy(druh: Druh, imdb: Option<&str>, tmdb: Option<u64>) -> Option<Titul> {
        let imdb = imdb.map(str::trim).filter(|i| platne_imdb(i)).map(str::to_string);
        let tmdb = tmdb.filter(|&t| t > 0);
        (imdb.is_some() || tmdb.is_some()).then_some(Titul { druh, imdb, tmdb })
    }

    /// Riadok žiadosti `film|tt0099785|771` (`-` = chýba).
    pub fn riadok(&self) -> String {
        format!(
            "{}|{}|{}",
            self.druh.text(),
            self.imdb.as_deref().unwrap_or("-"),
            self.tmdb.map_or("-".to_string(), |t| t.to_string())
        )
    }

    /// Riadok žiadosti → titul (prvé tri polia; ďalšie sa nečítajú). Neplatný → `None`.
    pub fn z_riadku(r: &str) -> Option<Titul> {
        let mut p = r.trim().split('|');
        let druh = Druh::z_textu(p.next()?)?;
        let imdb = p.next()?.trim();
        let tmdb = p.next()?.trim();
        let imdb = match imdb {
            "-" => None,
            i if platne_imdb(i) => Some(i),
            _ => return None,
        };
        let tmdb = match tmdb {
            "-" => None,
            t => Some(t.parse::<u64>().ok().filter(|&n| n > 0)?),
        };
        Titul::novy(druh, imdb, tmdb)
    }
}

/// IMDb titulu: `tt` a 7 až 10 číslic.
pub fn platne_imdb(t: &str) -> bool {
    t.strip_prefix("tt").is_some_and(|c| (7..=10).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_digit()))
}

/// Kód krajiny ISO 3166-1 alpha-2 (dve veľké písmená ASCII).
pub fn platny_kod(k: &str) -> bool {
    k.len() == 2 && k.bytes().all(|b| b.is_ascii_uppercase())
}

/// Kódy krajín z textu (`CZ,SK`, aj malými písmenami a s medzerami): platné, bez opakovania, najviac
/// [`NAJVIAC_KODOV`]. Prázdne → prázdny zoznam.
pub fn kody_z_textu(t: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for k in t.split(',') {
        let k = k.trim().to_ascii_uppercase();
        if platny_kod(&k) && !v.contains(&k) && v.len() < NAJVIAC_KODOV {
            v.push(k);
        }
    }
    v
}

/// Výsledok o jednom titule v odpovedi zberača.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vysledok {
    /// kódy ISO 3166-1 alpha-2 (aspoň jeden)
    Kody(Vec<String>),
    /// zberač titul hľadal a nenašiel
    Nenajdene,
    /// zatiaľ nezistené – opýtať sa neskôr
    Nezistene,
}

impl Vysledok {
    fn text(&self) -> String {
        match self {
            Vysledok::Kody(k) => k.join(","),
            Vysledok::Nenajdene => NENAJDENE.into(),
            Vysledok::Nezistene => NEZISTENE.into(),
        }
    }

    fn z_textu(t: &str) -> Option<Vysledok> {
        match t.trim() {
            NENAJDENE => Some(Vysledok::Nenajdene),
            NEZISTENE => Some(Vysledok::Nezistene),
            k => {
                let v = kody_z_textu(k);
                (!v.is_empty()).then_some(Vysledok::Kody(v))
            }
        }
    }
}

/// Žiadosť krabičky: riadky titulov (bez opakovania, najviac [`NAJVIAC_V_ZIADOSTI`]).
pub fn ziadost_do_bajtov(tituly: &[Titul]) -> Vec<u8> {
    let mut t = String::new();
    for x in tituly.iter().take(NAJVIAC_V_ZIADOSTI) {
        t += &x.riadok();
        t.push('\n');
    }
    t.into_bytes()
}

/// Žiadosť → tituly (neplatné riadky sa vynechajú, opakované tiež). Väčšia ako [`NAJVIAC_BAJTOV`] alebo nie UTF-8
/// → chyba (pevný text).
pub fn ziadost_z_bajtov(d: &[u8]) -> Result<Vec<Titul>, &'static str> {
    if d.len() > NAJVIAC_BAJTOV {
        return Err("žiadosť je väčšia ako 64 KiB");
    }
    let t = std::str::from_utf8(d).map_err(|_| "žiadosť nie je v kódovaní UTF-8")?;
    let mut v: Vec<Titul> = Vec::new();
    for x in t.lines().filter_map(Titul::z_riadku) {
        if v.len() >= NAJVIAC_V_ZIADOSTI {
            break;
        }
        if !v.contains(&x) {
            v.push(x);
        }
    }
    Ok(v)
}

/// Odpoveď zberača: riadok `film|tt0099785|771|US` na každý titul.
pub fn odpoved_do_bajtov(v: &[(Titul, Vysledok)]) -> Vec<u8> {
    let mut t = String::new();
    for (x, r) in v {
        t += &format!("{}|{}\n", x.riadok(), r.text());
    }
    t.into_bytes()
}

/// Odpoveď → (titul, výsledok); neplatné riadky sa vynechajú.
pub fn odpoved_z_bajtov(d: &[u8]) -> Vec<(Titul, Vysledok)> {
    let t = String::from_utf8_lossy(d.get(..NAJVIAC_BAJTOV.min(d.len())).unwrap_or_default());
    t.lines()
        .filter_map(|r| {
            let (titul, kody) = r.trim().rsplit_once('|')?;
            Some((Titul::z_riadku(titul)?, Vysledok::z_textu(kody)?))
        })
        .collect()
}

// ------------------------------------------------------------------------------------- pamäť zberača (riadky)

/// Zdroj kódov v pamäti zberača.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zdroj {
    Wikidata,
    Tmdb,
}

impl Zdroj {
    pub fn text(self) -> &'static str {
        match self {
            Zdroj::Wikidata => "wikidata",
            Zdroj::Tmdb => "tmdb",
        }
    }
}

/// Riadok pamäte zberača: titul, kódy (prázdne = nenájdené), deň (dni od 1970), zdroje.
#[derive(Clone, PartialEq, Eq)]
pub struct Zaznam {
    pub titul: Titul,
    /// prázdne = nenájdené
    pub kody: Vec<String>,
    /// deň zápisu (dni od 1. 1. 1970, UTC)
    pub den: u32,
    /// zdroj kódov, pri nenájdenom zdroje, ktoré sa pýtali (`wikidata`, `wikidata+tmdb`)
    pub zdroj: String,
}

impl std::fmt::Debug for Zaznam {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Zaznam({:?}, kódov {}, deň {}, {})", self.titul, self.kody.len(), self.den, self.zdroj)
    }
}

impl Zaznam {
    /// Riadok `imdb|tmdb-druh|kody|RRRR-MM-DD|zdroj` (bez konca riadku).
    pub fn riadok(&self) -> String {
        format!(
            "{}|{}-{}|{}|{}|{}",
            self.titul.imdb.as_deref().unwrap_or("-"),
            self.titul.tmdb.map_or(String::new(), |t| t.to_string()),
            self.titul.druh.text(),
            if self.kody.is_empty() { NENAJDENE.to_string() } else { self.kody.join(",") },
            datum(self.den),
            self.zdroj
        )
    }

    /// Riadok pamäte → záznam; neplatný (aj komentár `#`) → `None`.
    pub fn z_riadku(r: &str) -> Option<Zaznam> {
        let r = r.trim();
        if r.starts_with('#') {
            return None;
        }
        let mut p = r.split('|');
        let imdb = p.next()?.trim();
        let (tmdb, druh) = p.next()?.trim().rsplit_once('-')?;
        let kody = p.next()?.trim();
        let den = den_z_datumu(p.next()?.trim())?;
        let zdroj: String = p
            .next()
            .unwrap_or("")
            .trim()
            .chars()
            .filter(|c| c.is_ascii_lowercase() || *c == '+')
            .take(24)
            .collect();
        let imdb = (imdb != "-").then_some(imdb);
        let tmdb = if tmdb.is_empty() { None } else { Some(tmdb.parse::<u64>().ok()?) };
        let titul = Titul::novy(Druh::z_textu(druh)?, imdb, tmdb)?;
        let kody = if kody == NENAJDENE { Vec::new() } else { kody_z_textu(kody) };
        if kody.is_empty() && p_kody_neplatne(r) {
            return None;
        }
        Some(Zaznam { titul, kody, den, zdroj })
    }
}

/// Riadok s poľom kódov, ktoré nie je `-` ani platný kód → neplatný riadok.
fn p_kody_neplatne(r: &str) -> bool {
    r.split('|').nth(2).is_none_or(|k| k.trim() != NENAJDENE)
}

/// Dátum `RRRR-MM-DD` z dňa (dni od 1. 1. 1970) – občiansky kalendár (gregoriánsky).
pub fn datum(den: u32) -> String {
    let (r, m, d) = z_dna(i64::from(den));
    format!("{r:04}-{m:02}-{d:02}")
}

/// Deň (dni od 1. 1. 1970) z `RRRR-MM-DD`.
pub fn den_z_datumu(t: &str) -> Option<u32> {
    let mut p = t.split('-');
    let r: i64 = p.next()?.parse().ok()?;
    let m: i64 = p.next()?.parse().ok()?;
    let d: i64 = p.next()?.parse().ok()?;
    if p.next().is_some() || !(1970..=9999).contains(&r) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // dni od 1. 1. 1970 (posun roka na marec – priestupný deň na konci)
    let (r2, m2) = if m <= 2 { (r - 1, m + 9) } else { (r, m - 3) };
    let era = r2.div_euclid(400);
    let roe = r2 - era * 400;
    let doy = (153 * m2 + 2) / 5 + d - 1;
    let doe = roe * 365 + roe / 4 - roe / 100 + doy;
    u32::try_from(era * 146_097 + doe - 719_468).ok()
}

fn z_dna(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Dnešný deň (dni od 1970, UTC) podľa hodín systému.
pub fn dnes() -> u32 {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    u32::try_from(s / 86_400).unwrap_or(0)
}

/// **Pamäť zberača** z riadkov súboru: neskorší riadok toho istého titulu (podľa IMDb, alebo TMDB a druhu) platí.
#[derive(Default, Clone)]
pub struct Pamat {
    imdb: std::collections::HashMap<String, Zaznam>,
    tmdb: std::collections::HashMap<(Druh, u64), Zaznam>,
}

impl std::fmt::Debug for Pamat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pamat(imdb {}, tmdb {})", self.imdb.len(), self.tmdb.len())
    }
}

impl Pamat {
    /// Pamäť z textu súboru (neplatné riadky sa vynechajú).
    pub fn z_textu(t: &str) -> Pamat {
        let mut p = Pamat::default();
        for z in t.lines().filter_map(Zaznam::z_riadku) {
            p.pridaj(z);
        }
        p
    }

    /// Pridá záznam (prepíše starší záznam toho istého titulu v pamäti – súbor len rastie).
    pub fn pridaj(&mut self, z: Zaznam) {
        if let Some(i) = &z.titul.imdb {
            self.imdb.insert(i.clone(), z.clone());
        }
        if let Some(t) = z.titul.tmdb {
            self.tmdb.insert((z.titul.druh, t), z);
        }
    }

    /// Všetky platné záznamy ako text súboru (riadok na záznam, LF, zoradené; záznam titulu s oboma číslami raz).
    pub fn riadky(&self) -> String {
        let mut v: std::collections::BTreeSet<String> = self.imdb.values().map(Zaznam::riadok).collect();
        v.extend(self.tmdb.values().map(Zaznam::riadok));
        v.into_iter().map(|r| r + "\n").collect()
    }

    /// Všetky kódy krajín v pamäti (bez opakovania, zoradené).
    pub fn vsetky_kody(&self) -> Vec<String> {
        let mut v: std::collections::BTreeSet<&String> =
            self.imdb.values().flat_map(|z| z.kody.iter()).collect();
        v.extend(self.tmdb.values().flat_map(|z| z.kody.iter()));
        v.into_iter().cloned().collect()
    }

    /// Počet titulov (podľa IMDb a TMDB – titul s oboma číslami sa ráta raz za každé).
    pub fn pocet(&self) -> (usize, usize) {
        (self.imdb.len(), self.tmdb.len())
    }

    /// Čo pamäť vie o titule: kódy (ktorýkoľvek záznam s kódmi), inak najnovšie „nenájdené“, inak `None`.
    pub fn najdi(&self, t: &Titul) -> Option<&Zaznam> {
        let a = t.imdb.as_ref().and_then(|i| self.imdb.get(i));
        let b = t.tmdb.and_then(|n| self.tmdb.get(&(t.druh, n)));
        match (a, b) {
            (Some(x), Some(y)) => Some(match (x.kody.is_empty(), y.kody.is_empty()) {
                (false, _) => x,
                (true, false) => y,
                (true, true) if y.den > x.den => y,
                _ => x,
            }),
            (x, y) => x.or(y),
        }
    }

    /// Odpoveď o titule v deň `dnes`: kódy; nenájdené pred menej ako [`OPAKOVAT_NENAJDENE_DNI`] dňami → nenájdené;
    /// inak `None` (treba hľadať).
    pub fn vysledok(&self, t: &Titul, dnes: u32) -> Option<Vysledok> {
        let z = self.najdi(t)?;
        if !z.kody.is_empty() {
            Some(Vysledok::Kody(z.kody.clone()))
        } else if dnes.saturating_sub(z.den) < OPAKOVAT_NENAJDENE_DNI {
            Some(Vysledok::Nenajdene)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn t(d: Druh, i: Option<&str>, n: Option<u64>) -> Titul {
        Titul::novy(d, i, n).unwrap()
    }

    #[test]
    fn h217_ziadost_a_odpoved_tam_a_spat() {
        let a = t(Druh::Film, Some("tt0099785"), Some(771));
        let b = t(Druh::Serial, None, Some(1399));
        let c = t(Druh::Film, Some("tt0133093"), None);
        let d = ziadost_do_bajtov(&[a.clone(), b.clone(), c.clone()]);
        assert_eq!(d, b"film|tt0099785|771\nserial|-|1399\nfilm|tt0133093|-\n");
        // neplatné riadky a opakovanie preč, CRLF v poriadku
        let mut z = d.clone();
        z.extend_from_slice(b"film|tt0099785|771\r\nfilm|nm0000123|-\nserial|-|0\nfilm|-|-\nkniha|-|5\n");
        assert_eq!(ziadost_z_bajtov(&z).unwrap(), vec![a.clone(), b.clone(), c.clone()]);
        assert!(ziadost_z_bajtov(&[0xff]).is_err());
        assert!(ziadost_z_bajtov(&vec![b'a'; NAJVIAC_BAJTOV + 1]).is_err());
        let o = vec![
            (a.clone(), Vysledok::Kody(vec!["US".into()])),
            (b.clone(), Vysledok::Nenajdene),
            (c.clone(), Vysledok::Nezistene),
        ];
        let ob = odpoved_do_bajtov(&o);
        assert_eq!(ob, b"film|tt0099785|771|US\nserial|-|1399|-\nfilm|tt0133093|-|?\n");
        assert_eq!(odpoved_z_bajtov(&ob), o);
        assert_eq!(
            odpoved_z_bajtov(b"film|tt0099785|771|cz, sk ,CZ\nzle\n"),
            vec![(a.clone(), Vysledok::Kody(vec!["CZ".into(), "SK".into()]))]
        );
        assert!(!format!("{a:?} {o:?}").contains("0099785") && !format!("{b:?}").contains("1399"));
    }

    #[test]
    fn h217_datum_a_den() {
        assert_eq!(datum(0), "1970-01-01");
        assert_eq!(den_z_datumu("1970-01-01"), Some(0));
        let d = den_z_datumu("2026-12-11").unwrap();
        assert_eq!(datum(d), "2026-12-11");
        assert_eq!(datum(den_z_datumu("2024-02-29").unwrap()), "2024-02-29");
        assert_eq!(den_z_datumu("2026-12-11").unwrap() - den_z_datumu("2026-11-11").unwrap(), 30);
        assert_eq!(den_z_datumu("2026-13-01"), None);
        assert_eq!(den_z_datumu("x"), None);
    }

    #[test]
    fn h217_pamat_riadky_neskorsi_plati_a_nenajdene_30_dni() {
        let d = den_z_datumu("2026-12-11").unwrap();
        let a = t(Druh::Film, Some("tt0099785"), Some(771));
        let z = Zaznam { titul: a.clone(), kody: vec!["US".into()], den: d, zdroj: "wikidata".into() };
        assert_eq!(z.riadok(), "tt0099785|771-film|US|2026-12-11|wikidata");
        assert_eq!(Zaznam::z_riadku(&z.riadok()), Some(z.clone()));
        let s = t(Druh::Serial, None, Some(1399));
        let n = Zaznam { titul: s.clone(), kody: vec![], den: d - 31, zdroj: "wikidata+tmdb".into() };
        assert_eq!(n.riadok(), "-|1399-serial|-|2026-11-10|wikidata+tmdb");
        assert_eq!(Zaznam::z_riadku(&n.riadok()), Some(n.clone()));
        let bez_tmdb =
            Zaznam { titul: t(Druh::Film, Some("tt0133093"), None), kody: vec![], den: d, zdroj: "".into() };
        assert_eq!(bez_tmdb.riadok(), "tt0133093|-film|-|2026-12-11|");
        assert_eq!(Zaznam::z_riadku(&bez_tmdb.riadok()), Some(bez_tmdb.clone()));
        assert_eq!(Zaznam::z_riadku("# komentár"), None);
        assert_eq!(Zaznam::z_riadku("tt0099785|771-film|??|2026-12-11|x"), None);
        let text = format!("{}\n{}\nzlý riadok\n{}\n", n.riadok(), z.riadok(), bez_tmdb.riadok());
        let p = Pamat::z_textu(&text);
        assert_eq!(p.pocet(), (2, 2));
        assert_eq!(p.vysledok(&a, d), Some(Vysledok::Kody(vec!["US".into()])));
        // podľa samotného TMDB aj samotného IMDb
        assert_eq!(p.vysledok(&t(Druh::Film, None, Some(771)), d), Some(Vysledok::Kody(vec!["US".into()])));
        assert_eq!(
            p.vysledok(&t(Druh::Film, Some("tt0099785"), None), d),
            Some(Vysledok::Kody(vec!["US".into()]))
        );
        // seriál 771 ≠ film 771
        assert_eq!(p.vysledok(&t(Druh::Serial, None, Some(771)), d), None);
        // nenájdené pred 31 dňami → hľadať znova; pred 29 dňami → nenájdené
        assert_eq!(p.vysledok(&s, d), None);
        assert_eq!(p.vysledok(&s, d - 2), Some(Vysledok::Nenajdene));
        assert_eq!(p.vysledok(&bez_tmdb.titul, d + 29), Some(Vysledok::Nenajdene));
        // neskorší riadok platí (nájdené po nenájdenom)
        let s2 =
            Zaznam { titul: s.clone(), kody: vec!["GB".into(), "US".into()], den: d, zdroj: "tmdb".into() };
        let p = Pamat::z_textu(&format!("{text}{}\n", s2.riadok()));
        assert_eq!(p.vysledok(&s, d), Some(Vysledok::Kody(vec!["GB".into(), "US".into()])));
        // titul s IMDb nenájdeným a TMDB nájdeným → kódy
        let mut p = Pamat::default();
        p.pridaj(Zaznam {
            titul: t(Druh::Film, Some("tt1234567"), None),
            kody: vec![],
            den: d,
            zdroj: "wikidata".into(),
        });
        p.pridaj(Zaznam {
            titul: t(Druh::Film, None, Some(55)),
            kody: vec!["FR".into()],
            den: d - 5,
            zdroj: "tmdb".into(),
        });
        assert_eq!(
            p.vysledok(&t(Druh::Film, Some("tt1234567"), Some(55)), d),
            Some(Vysledok::Kody(vec!["FR".into()]))
        );
        assert!(!format!("{p:?} {z:?}").contains("0099785"));
        // text pamäte: záznam s oboma číslami raz, späť rovnaká pamäť
        let p = Pamat::z_textu(&format!("{}\n{}\n", z.riadok(), s2.riadok()));
        assert_eq!(p.riadky(), format!("{}\n{}\n", s2.riadok(), z.riadok()));
        assert_eq!(Pamat::z_textu(&p.riadky()).riadky(), p.riadky());
        assert_eq!(p.vsetky_kody(), ["GB", "US"]);
    }
}

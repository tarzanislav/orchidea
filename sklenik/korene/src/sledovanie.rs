//! **Služba sledovania pozretého – prenos nastavenia** (adresa služby a osobný token) z PC na krabičky
//! v šifrovanom protokole zberača ([`crate::zber`]: rámce AEAD_CHACHA20_POLY1305 kľúčom domácnosti). Čistá logika
//! bez súborov a siete – používa ju zberač (PC aj server) aj správca systému KLÍČ.
//!
//! ```text
//! okno zberača na PC ──(sledovanie-verzia, sledovanie-nastav)──▶ server zberača (RPi č. 7)
//!         │  (PC odpovedá krabičkám sám, len keď server nebeží – A11)          │
//!         └─────────────────────(sledovanie, verzia=N)◀── krabička ──────────┘
//! ```
//!
//! - **Verzia** je číslo z PC (sekundy od 1970, vždy aspoň o 1 vyššie než predošlá – [`nova_verzia`]); platí
//!   **len vyššia** verzia – starší server ani starší zberač nemôžu vrátiť starý token.
//! - **Odobratie** je tiež nastavenie s vyššou verziou ([`Stav::Odobrate`]) – krabička token zmaže a verzia ostane,
//!   aby sa staré nastavenie nevrátilo.
//! - Krabička posiela verziu, ktorú má; zberač pošle celé nastavenie **len pri vyššej verzii** – token ide sieťou
//!   čo najmenej. Server bez nastavenia odpovie [`Prijate::Nezname`] – krabička si nechá, čo má.
//! - **Token ani adresa služby sa nikde nevypíšu:** [`Tajne`] a [`Nastavenie`] majú `Debug` bez obsahu, chyby
//!   rozboru sú pevné texty bez obsahu správy; do záznamu ide len [`Nastavenie::popis`] (verzia, platné/odobraté).
//!   Meno služby sa nepíše.
//! - **H64 – kľúč TMDB** (vlákno A, 7. 12. 2026): voliteľné pole nastavenia ([`Nastavenie::tmdb`], riadok `tmdb=`) –
//!   vlastný bezplatný kľúč vlastníka pre API TMDB (kľúč API v3 alebo token na čítanie v4, [`over_kluc_tmdb`]).
//!   Krabička si s ním vyberie plagát v jazyku cs/sk/en/originál (proces TV, služba plagátov). Ide **tou istou cestou**
//!   (verzia, len vyššia verzia, šifrovaný protokol zberača); je [`Tajne`] – `Debug` ani [`Nastavenie::popis`] ho
//!   neukážu (popis len „kľúč TMDB“). Starší zberač či krabička riadok `tmdb=` prečíta ako neznámy a vynechá. Kľúč
//!   platí aj bez služby sledovania (stav „odobraté“ s kľúčom TMDB); **Odobrať** zmaže token aj kľúč TMDB.

/// Krabička → zberač: pole `verzia` (verzia, ktorú krabička má, 0 = žiadna); odpoveď bajtmi ([`odpoved_krabicke`]).
pub const ZIADOST: &str = "sledovanie";
/// PC → server: akú verziu nastavenia server má (odpoveď textom `ok verzia=N`, 0 = žiadnu).
pub const ZIADOST_VERZIA: &str = "sledovanie-verzia";
/// PC → server: nové nastavenie v obsahu správy ([`Nastavenie::do_textu`]); odpoveď `ok verzia=N`.
pub const ZIADOST_NASTAV: &str = "sledovanie-nastav";
/// Najdlhšia adresa služby.
pub const NAJDLHSIA_ADRESA: usize = 200;
/// Najdlhší osobný token.
pub const NAJDLHSI_TOKEN: usize = 1024;
/// H64: najdlhší kľúč TMDB (token na čítanie v4 má ≈ 220 znakov).
pub const NAJDLHSI_KLUC_TMDB: usize = 1024;

/// Tajný text (adresa služby, osobný token): `Debug` nikdy neukáže obsah, `Display` nemá.
#[derive(Clone, PartialEq, Eq)]
pub struct Tajne(String);

impl Tajne {
    /// Tajný text – len na uloženie a na odoslanie službe, nikdy do záznamu.
    pub fn odhal(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Tajne {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tajne(…)")
    }
}

/// Adresa služby, ako ju vlastník zadá: bez schémy → `https://` (verejná služba); len tlačiteľné ASCII bez medzier,
/// s menom hostiteľa, bez otázky (`?`) a fragmentu (`#`), najviac [`NAJDLHSIA_ADRESA`] znakov. Chyba bez adresy.
pub fn over_adresu(a: &str) -> Result<Tajne, &'static str> {
    let a = a.trim();
    if a.is_empty() {
        return Err("adresa služby je prázdna");
    }
    if !a.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("adresa služby smie mať len písmená, číslice a znaky bez medzier");
    }
    if a.contains(['?', '#']) {
        return Err("adresa služby nesmie mať otázku (?) ani fragment (#)");
    }
    let s = if a.starts_with("http://") || a.starts_with("https://") {
        a.to_string()
    } else if a.contains("://") {
        return Err("adresa služby musí začínať https:// alebo http://");
    } else {
        format!("https://{a}")
    };
    let s = s.trim_end_matches('/').to_string();
    if s.len() > NAJDLHSIA_ADRESA {
        return Err("adresa služby je pridlhá");
    }
    let hostitel = s.split_once("://").map_or("", |(_, z)| z.split('/').next().unwrap_or(""));
    if hostitel.is_empty() || hostitel.starts_with(':') || hostitel.contains('@') {
        return Err("adresa služby nemá meno ani adresu počítača");
    }
    Ok(Tajne(s))
}

/// Osobný token: 1 až [`NAJDLHSI_TOKEN`] tlačiteľných znakov ASCII bez medzier (ide v poli `Authorization`).
/// Chyba bez tokenu.
pub fn over_token(t: &str) -> Result<Tajne, &'static str> {
    let t = t.trim();
    if t.is_empty() {
        return Err("osobný token je prázdny");
    }
    if t.len() > NAJDLHSI_TOKEN {
        return Err("osobný token je pridlhý");
    }
    if !t.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("osobný token smie mať len písmená, číslice a znaky bez medzier");
    }
    Ok(Tajne(t.to_string()))
}

/// **H64:** kľúč TMDB, ako ho vlastník skopíruje zo stránky TMDB: **kľúč API (v3)** – 32 šestnástkových znakov,
/// alebo **token na čítanie (v4)** – dlhý text s dvoma bodkami (JWT: písmená, číslice, `-`, `_`). Chyba je pevný text
/// bez kľúča.
pub fn over_kluc_tmdb(k: &str) -> Result<Tajne, &'static str> {
    let k = k.trim();
    if k.is_empty() {
        return Err("kľúč TMDB je prázdny");
    }
    if k.len() > NAJDLHSI_KLUC_TMDB {
        return Err("kľúč TMDB je pridlhý");
    }
    let v3 = k.len() == 32 && k.bytes().all(|b| b.is_ascii_hexdigit());
    let v4 = k.len() >= 60
        && k.bytes().filter(|&b| b == b'.').count() == 2
        && k.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
    if !(v3 || v4) {
        return Err(
            "kľúč TMDB nemá tvar kľúča API (32 znakov) ani tokenu na čítanie (dlhý text s dvoma bodkami)",
        );
    }
    Ok(Tajne(k.to_string()))
}

/// H64: kľúč TMDB je token na čítanie v4 (ide v poli `Authorization: Bearer`), inak kľúč API v3 (parameter
/// `api_key`).
pub fn je_token_tmdb(k: &str) -> bool {
    k.len() > 60 && k.bytes().filter(|&b| b == b'.').count() == 2
}

/// Nová verzia nastavenia: čas teraz (s od 1970), ale vždy aspoň o 1 vyššia než predošlá (hodiny PC sa môžu
/// vrátiť – verzia nie).
pub fn nova_verzia(predosla: u64, teraz_s: u64) -> u64 {
    teraz_s.max(predosla.saturating_add(1))
}

/// Stav nastavenia. `Debug` vypíše len druh (adresa a token sú [`Tajne`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stav {
    /// služba nastavená – adresa a osobný token
    Platne { adresa: Tajne, token: Tajne },
    /// vlastník službu odobral – krabička token zmaže
    Odobrate,
}

/// Nastavenie služby sledovania pozretého s verziou. `Debug` ukáže len verziu a stav.
#[derive(Clone, PartialEq, Eq)]
pub struct Nastavenie {
    pub verzia: u64,
    pub stav: Stav,
    /// **H64:** kľúč TMDB vlastníka (plagáty v jazyku cs/sk/en/originál) – voliteľný, nezávislý od služby
    pub tmdb: Option<Tajne>,
}

impl std::fmt::Debug for Nastavenie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Nastavenie sledovania ({})", self.popis())
    }
}

/// Prvý riadok zápisu nastavenia (komentár – na PC je zápis v priečinku nastavenia, nie v priečinku MERANIA).
const HLAVICKA: &str =
    "# ORCHIDEA – služba sledovania pozretého (nastavenie z okna zberača). Súkromné – nikam nekopírovať.";

impl Nastavenie {
    /// Platné nastavenie (adresa a token sa overia – [`over_adresu`], [`over_token`]).
    pub fn platne(verzia: u64, adresa: &str, token: &str) -> Result<Nastavenie, &'static str> {
        Ok(Nastavenie {
            verzia,
            stav: Stav::Platne { adresa: over_adresu(adresa)?, token: over_token(token)? },
            tmdb: None,
        })
    }

    /// Odobratá služba (krabička token zmaže).
    pub fn odobrate(verzia: u64) -> Nastavenie {
        Nastavenie { verzia, stav: Stav::Odobrate, tmdb: None }
    }

    /// H64: s kľúčom TMDB (`None` = bez neho).
    pub fn s_tmdb(mut self, kluc: Option<Tajne>) -> Nastavenie {
        self.tmdb = kluc;
        self
    }

    /// H64: kľúč TMDB, ak je – len na odoslanie API TMDB, nikdy do záznamu.
    pub fn kluc_tmdb(&self) -> Option<&str> {
        self.tmdb.as_ref().map(Tajne::odhal)
    }

    /// Adresa a token, ak je služba nastavená.
    pub fn sluzba(&self) -> Option<(&str, &str)> {
        match &self.stav {
            Stav::Platne { adresa, token } => Some((adresa.odhal(), token.odhal())),
            Stav::Odobrate => None,
        }
    }

    /// Popis do záznamu – len verzia a stav, nikdy adresa ani token (H64: kľúč TMDB len slovom, či je).
    pub fn popis(&self) -> String {
        let s = match self.stav {
            Stav::Platne { .. } => "platné",
            Stav::Odobrate => "odobraté",
        };
        format!("verzia {}, {s}{}", self.verzia, if self.tmdb.is_some() { ", kľúč TMDB" } else { "" })
    }

    /// Zápis (riadky `kľúč=hodnota`) – do súboru nastavenia a do správy zberača. H64: `tmdb=` len s kľúčom TMDB.
    pub fn do_textu(&self) -> String {
        let mut t = match &self.stav {
            Stav::Platne { adresa, token } => format!(
                "{HLAVICKA}\nverzia={}\nstav=platne\nadresa={}\ntoken={}\n",
                self.verzia,
                adresa.odhal(),
                token.odhal()
            ),
            Stav::Odobrate => format!("{HLAVICKA}\nverzia={}\nstav=odobrate\n", self.verzia),
        };
        if let Some(k) = &self.tmdb {
            t += &format!("tmdb={}\n", k.odhal());
        }
        t
    }

    /// Nastavenie zo zápisu ([`Nastavenie::do_textu`]). Chyba je pevný text – obsah zápisu sa nevypíše.
    pub fn z_textu(t: &str) -> Result<Nastavenie, &'static str> {
        let pole = |k: &str| {
            t.lines()
                .map(|r| r.trim_end_matches('\r'))
                .filter(|r| !r.starts_with('#'))
                .find_map(|r| r.strip_prefix(k).and_then(|z| z.strip_prefix('=')))
        };
        let verzia = pole("verzia").and_then(|v| v.trim().parse::<u64>().ok()).ok_or("zápis bez verzie")?;
        if verzia == 0 {
            return Err("zápis s verziou 0");
        }
        // H64: kľúč TMDB je voliteľný; zlý tvar = poškodený zápis (chyba bez kľúča)
        let tmdb = match pole("tmdb") {
            Some(k) => Some(over_kluc_tmdb(k).map_err(|_| "zápis s neplatným kľúčom TMDB")?),
            None => None,
        };
        let n = match pole("stav").map(str::trim) {
            Some("platne") => Nastavenie::platne(
                verzia,
                pole("adresa").ok_or("zápis bez adresy služby")?,
                pole("token").ok_or("zápis bez tokenu")?,
            )?,
            Some("odobrate") => Nastavenie::odobrate(verzia),
            _ => return Err("zápis bez platného stavu"),
        };
        Ok(n.s_tmdb(tmdb))
    }
}

/// Odpoveď zberača krabičke (bajty za značkou `+` v [`crate::zber::odpoved_bajty`]) podľa verzie, ktorú krabička
/// má: celé nastavenie len pri vyššej verzii; inak len verzia; zberač bez nastavenia → „nezname“.
pub fn odpoved_krabicke(n: Option<&Nastavenie>, verzia_krabicky: u64) -> Vec<u8> {
    match n {
        None => b"stav=nezname\n".to_vec(),
        Some(n) if n.verzia <= verzia_krabicky => {
            format!("stav=bez-zmeny\nverzia={}\n", n.verzia).into_bytes()
        }
        Some(n) => n.do_textu().into_bytes(),
    }
}

/// Čo krabička dostala od zberača.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prijate {
    /// zberač nastavenie nemá (server po reštarte, PC bez nastavenia) – krabička si nechá svoje
    Nezname,
    /// zberač nemá vyššiu verziu (číslo jeho verzie)
    BezZmeny(u64),
    /// vyššia verzia – krabička ju uloží (platné → nový token, odobraté → token zmaže)
    Nove(Nastavenie),
}

/// Rozbor odpovede zberača ([`odpoved_krabicke`]); chyba je pevný text bez obsahu.
pub fn rozober_odpoved(b: &[u8]) -> Result<Prijate, &'static str> {
    let t = std::str::from_utf8(b).map_err(|_| "odpoveď nie je text")?;
    let stav = t.lines().find_map(|r| r.strip_prefix("stav=")).map(str::trim);
    match stav {
        Some("nezname") => Ok(Prijate::Nezname),
        Some("bez-zmeny") => t
            .lines()
            .find_map(|r| r.strip_prefix("verzia="))
            .and_then(|v| v.trim().parse().ok())
            .map(Prijate::BezZmeny)
            .ok_or("odpoveď bez verzie"),
        _ => Nastavenie::z_textu(t).map(Prijate::Nove),
    }
}

/// Verzia z odpovede servera `ok verzia=N` (na [`ZIADOST_VERZIA`] aj [`ZIADOST_NASTAV`]).
pub fn verzia_z_odpovede(t: &str) -> Option<u64> {
    t.strip_prefix("ok")?.split_whitespace().find_map(|w| w.strip_prefix("verzia="))?.parse().ok()
}

#[cfg(test)]
mod skusky {
    use super::*;

    const TOKEN: &str = "tajny-token-123";

    #[test]
    fn zapis_tam_a_spat_bez_tajomstiev_v_debug() {
        let n = Nastavenie::platne(1_796_472_000, "sluzba.example/", TOKEN).unwrap();
        assert_eq!(n.sluzba(), Some(("https://sluzba.example", TOKEN)));
        let t = n.do_textu();
        assert_eq!(Nastavenie::z_textu(&t).unwrap(), n);
        assert_eq!(Nastavenie::z_textu(&t.replace('\n', "\r\n")).unwrap(), n, "aj riadky Windows");
        for v in [format!("{n:?}"), n.popis(), format!("{:?}", n.stav)] {
            assert!(!v.contains(TOKEN) && !v.contains("sluzba.example"), "{v}");
        }
        assert_eq!(n.popis(), "verzia 1796472000, platné");
        let o = Nastavenie::odobrate(1_796_472_001);
        assert_eq!(Nastavenie::z_textu(&o.do_textu()).unwrap(), o);
        assert!(!o.do_textu().contains("token="), "odobraté nemá token");
        assert_eq!(o.sluzba(), None);
    }

    #[test]
    fn zle_zapisy_a_chyby_bez_obsahu() {
        for zly in [
            "",
            "verzia=x\nstav=platne",
            "verzia=0\nstav=odobrate",
            "verzia=5\nstav=iny",
            "verzia=5\nstav=platne\nadresa=https://sluzba.example",
            "verzia=5\nstav=platne\ntoken=tajny-token-123",
            "verzia=5\nstav=platne\nadresa=https://sluzba.example\ntoken=tajny token",
        ] {
            let e = Nastavenie::z_textu(zly).unwrap_err();
            assert!(!e.contains("tajny") && !e.contains("sluzba"), "{e}");
        }
        assert!(over_adresu("ftp://x").is_err() && over_adresu("https://").is_err());
        assert!(over_adresu("https://a b").is_err() && over_adresu("https://x/?q=1").is_err());
        assert!(over_adresu("https://user@x").is_err());
        assert_eq!(
            over_adresu("http://10.0.0.5:8080/sluzba/").unwrap().odhal(),
            "http://10.0.0.5:8080/sluzba"
        );
        assert!(over_token(&"a".repeat(NAJDLHSI_TOKEN + 1)).is_err() && over_token(" ").is_err());
    }

    /// H64: kľúč TMDB – tam a späť, `Debug` a popis bez kľúča, starší zápis bez neho, zlý tvar, kľúč bez služby.
    #[test]
    fn kluc_tmdb_tam_a_spat_bez_obsahu() {
        const V3: &str = "0123456789abcdef0123456789ABCDEF";
        let v4 = format!("eyJhbGciOiJIUzI1NiJ9.{}.podpis-_x", "e".repeat(80));
        assert!(over_kluc_tmdb(V3).is_ok() && over_kluc_tmdb(&format!(" {v4} ")).is_ok());
        assert!(!je_token_tmdb(V3) && je_token_tmdb(&v4));
        for zly in
            ["", "abc", "0123456789abcdef0123456789abcdeg", "a.b.c", "kľúč s medzerou 0123456789abcdef"]
        {
            let e = over_kluc_tmdb(zly).unwrap_err();
            assert!(!e.contains("0123") && !e.contains("abc"), "{e}");
        }
        let n = Nastavenie::platne(9, "sluzba.example", TOKEN).unwrap().s_tmdb(over_kluc_tmdb(V3).ok());
        assert_eq!(n.kluc_tmdb(), Some(V3));
        let t = n.do_textu();
        assert!(t.contains(&format!("\ntmdb={V3}\n")), "{t}");
        assert_eq!(Nastavenie::z_textu(&t).unwrap(), n);
        assert_eq!(n.popis(), "verzia 9, platné, kľúč TMDB");
        for v in [format!("{n:?}"), n.popis(), format!("{:?}", n.tmdb)] {
            assert!(!v.contains(V3) && !v.contains(TOKEN), "{v}");
        }
        // starší zápis bez kľúča TMDB a kľúč bez služby (odobraté)
        let bez = Nastavenie::platne(9, "sluzba.example", TOKEN).unwrap();
        assert_eq!(Nastavenie::z_textu(&bez.do_textu()).unwrap().tmdb, None);
        let len_tmdb = Nastavenie::odobrate(10).s_tmdb(over_kluc_tmdb(&v4).ok());
        assert_eq!(Nastavenie::z_textu(&len_tmdb.do_textu()).unwrap(), len_tmdb);
        assert_eq!(len_tmdb.sluzba(), None);
        assert_eq!(len_tmdb.popis(), "verzia 10, odobraté, kľúč TMDB");
        // zlý kľúč v zápise: chyba bez obsahu
        let e = Nastavenie::z_textu(&format!("{}tmdb=zly kluc\n", bez.do_textu())).unwrap_err();
        assert!(!e.contains("zly") && !e.contains(TOKEN), "{e}");
        // krabička s nižšou verziou dostane celé nastavenie aj s kľúčom
        let b = odpoved_krabicke(Some(&n), 3);
        assert_eq!(rozober_odpoved(&b).unwrap(), Prijate::Nove(n.clone()));
        assert!(!String::from_utf8_lossy(&odpoved_krabicke(Some(&n), 9)).contains(V3));
    }

    #[test]
    fn verzie_len_vyssie() {
        assert_eq!(nova_verzia(0, 1000), 1000);
        assert_eq!(nova_verzia(1000, 1000), 1001, "rovnaká sekunda");
        assert_eq!(nova_verzia(5000, 1000), 5001, "hodiny PC sa vrátili");
        let n = Nastavenie::platne(7, "https://sluzba.example", TOKEN).unwrap();
        // krabička bez nastavenia a so starším dostane celé; s rovnakým alebo novším len verziu
        assert_eq!(rozober_odpoved(&odpoved_krabicke(Some(&n), 0)).unwrap(), Prijate::Nove(n.clone()));
        assert_eq!(rozober_odpoved(&odpoved_krabicke(Some(&n), 6)).unwrap(), Prijate::Nove(n.clone()));
        assert_eq!(rozober_odpoved(&odpoved_krabicke(Some(&n), 7)).unwrap(), Prijate::BezZmeny(7));
        assert_eq!(rozober_odpoved(&odpoved_krabicke(Some(&n), 9)).unwrap(), Prijate::BezZmeny(7));
        assert!(!String::from_utf8_lossy(&odpoved_krabicke(Some(&n), 7)).contains(TOKEN));
        assert_eq!(rozober_odpoved(&odpoved_krabicke(None, 3)).unwrap(), Prijate::Nezname);
        assert!(rozober_odpoved(b"\xff").is_err() && rozober_odpoved(b"stav=bez-zmeny\n").is_err());
        assert_eq!(verzia_z_odpovede("ok verzia=42"), Some(42));
        assert_eq!(verzia_z_odpovede("chyba neznáma žiadosť sledovanie-verzia"), None);
    }
}

//! **Adresa doplnku** (transport URL) a skladanie adries zdrojov podľa popisu protokolu.
//!
//! Doplnok je daný adresou svojho manifestu: `https://…/manifest.json` alebo v domácej sieti
//! `http://…/manifest.json`. Iné schémy a adresy bez `/manifest.json` na konci LÝRA nepodporuje.
//!
//! Zdroje doplnku sú vedľa manifestu: `{základ}/{zdroj}/{typ}/{id}.json` a s doplnkovými parametrami
//! `{základ}/{zdroj}/{typ}/{id}/{parametre}.json` ([`crate::ziadosti`]).
//!
//! **Cesta adresy môže niesť nastavenia používateľa a tokeny** (popis protokolu, „User data“: údaje sú priamo
//! v ceste pred `/manifest.json`). Preto adresa nemá `Display`, `Debug` ukáže len hostiteľa a krátky odtlačok
//! ([`AdresaDoplnku::oznacenie`]) a celá adresa ([`AdresaDoplnku::uplna`]) slúži len na uloženie zbierky.

use std::fmt::Write as _;
use std::net::IpAddr;

use orchidea_kryptografia::Odtlacok as _;
use orchidea_kryptografia::sha2::Sha256;
use orchidea_media::odkaz::zakoduj;
use orchidea_siet::http::Url;

use crate::chyba::Chyba;

/// Koniec cesty adresy doplnku.
pub const KONIEC_MANIFESTU: &str = "/manifest.json";
/// Najdlhšia prijatá adresa doplnku (nastavenia v ceste bývajú dlhé, ale nie neobmedzene).
pub const NAJDLHSIA_ADRESA: usize = 4096;

/// Adresa doplnku – adresa manifestu a z nej základ adries zdrojov.
#[derive(Clone, PartialEq, Eq)]
pub struct AdresaDoplnku {
    /// adresa manifestu
    url: Url,
    /// cesta pred `/manifest.json` (prázdna, alebo začína „/“ a nekončí ňou)
    zaklad: String,
}

impl std::fmt::Debug for AdresaDoplnku {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AdresaDoplnku({})", self.oznacenie())
    }
}

impl AdresaDoplnku {
    /// Rozoberie adresu doplnku od používateľa: `https://…/manifest.json` alebo `http://…/manifest.json` (domáca
    /// sieť). Úlomok (`#…`) sa zahodí.
    pub fn rozober(t: &str) -> Result<AdresaDoplnku, Chyba> {
        let t = t.trim();
        if t.is_empty() {
            return Err(Chyba::Adresa("prázdna adresa"));
        }
        if t.len() > NAJDLHSIA_ADRESA {
            return Err(Chyba::Adresa("priveľmi dlhá adresa"));
        }
        if t.chars().any(|z| z.is_control() || z.is_whitespace()) {
            return Err(Chyba::Adresa("adresa s medzerou alebo riadiacim znakom"));
        }
        let (schema, _) = t.split_once("://").ok_or(Chyba::Adresa("adresa bez schémy (https://)"))?;
        if !schema.eq_ignore_ascii_case("https") && !schema.eq_ignore_ascii_case("http") {
            return Err(Chyba::Adresa("schéma adresy nie je https ani http"));
        }
        let url = Url::rozober(t).map_err(|_| Chyba::Adresa("neplatná adresa doplnku"))?;
        if url.cesta.contains('?') {
            // popis protokolu otázku v adrese doplnku nepozná – zdroje by ju stratili
            return Err(Chyba::Adresa("adresa doplnku nesmie mať otázku (?)"));
        }
        let zaklad = url
            .cesta
            .strip_suffix(KONIEC_MANIFESTU)
            .ok_or(Chyba::Adresa("adresa doplnku musí končiť /manifest.json"))?
            .to_string();
        Ok(AdresaDoplnku { url, zaklad })
    }

    /// Adresa manifestu.
    pub fn url_manifestu(&self) -> Url {
        self.url.clone()
    }

    /// Adresa zdroja: základ doplnku a `cesta` (začína „/“, úseky už zakódované – [`crate::ziadosti`]).
    pub fn url_zdroja(&self, cesta: &str) -> Url {
        Url { cesta: format!("{}{cesta}", self.zaklad), ..self.url.clone() }
    }

    /// Meno hostiteľa (bez cesty – tá môže niesť token).
    pub fn hostitel(&self) -> &str {
        &self.url.hostitel
    }

    /// `https://` – šifrované spojenie.
    pub fn zabezpecena(&self) -> bool {
        self.url.zabezpecene
    }

    /// Doplnok beží na tomto zariadení (`localhost`, 127.0.0.0/8, `::1`).
    pub fn miestna(&self) -> bool {
        je_miestna(&self.url)
    }

    /// Krátky odtlačok celej adresy (prvé 4 bajty SHA-256, 8 šestnástkových číslic) – rozlíši dva doplnky na tom
    /// istom hostiteľovi bez prezradenia cesty.
    pub fn odtlacok(&self) -> String {
        let h = Sha256::z(self.uplna().as_bytes());
        h.iter().take(4).fold(String::new(), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
    }

    /// Označenie na obrazovku a do `Debug`: `hostiteľ #odtlačok`.
    pub fn oznacenie(&self) -> String {
        format!("{} #{}", self.hostitel(), self.odtlacok())
    }

    /// Celá adresa manifestu – **len na uloženie zbierky** ([`crate::Zbierka::zapis`]); nikdy do záznamu, do
    /// zberača meraní ani na obrazovku (môže niesť token).
    pub fn uplna(&self) -> String {
        self.url.to_string()
    }
}

/// Úsek cesty podľa RFC 3986 §3.3 (`segment`): nevyhradené znaky (§2.3) a „:“, „@“ ostanú (identifikátory ako
/// `tt0898266:9:17` alebo `yt_id:…`), ostatné bajty UTF-8 ako `%XX` (§2.1) – aj „/“, „?“, „#“, „%“, medzera.
/// Úsek „.“ a „..“ sa zapíše ako `%2E` (nikdy nie skok v ceste, §5.2.4).
pub fn usek(t: &str) -> String {
    let mut v = String::with_capacity(t.len());
    for &b in t.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b':' | b'@') {
            v.push(b as char);
        } else {
            let _ = write!(v, "%{b:02X}");
        }
    }
    match v.as_str() {
        "." => "%2E".into(),
        ".." => "%2E%2E".into(),
        _ => v,
    }
}

/// Meno alebo hodnota doplnkového parametra (`search=game%20of%20thrones`): len nevyhradené znaky, ostatné `%XX`
/// – medzera ako `%20` ako v príklade popisu protokolu, „=“ a „&“ v hodnote tiež zakódované
/// ([`orchidea_media::odkaz::zakoduj`]).
pub fn hodnota(t: &str) -> String {
    zakoduj(t)
}

/// Adresa vedie na toto zariadenie: `localhost` (aj `*.localhost`, RFC 6761 §6.3), 127.0.0.0/8, `::1`,
/// `::ffff:127.…` a nešpecifikovaná adresa (`0.0.0.0`, `::`).
pub fn je_miestna(u: &Url) -> bool {
    let h = u.hostitel.trim_end_matches('.');
    if h == "localhost" || h.ends_with(".localhost") {
        return true;
    }
    match h.parse::<IpAddr>() {
        Ok(IpAddr::V4(a)) => a.is_loopback() || a.is_unspecified(),
        Ok(IpAddr::V6(a)) => {
            a.is_loopback() || a.is_unspecified() || a.to_ipv4_mapped().is_some_and(|m| m.is_loopback())
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn adresa_https_s_nastavenim_v_ceste() {
        let a = AdresaDoplnku::rozober(" https://doplnok.example/nastavenie%7B1%7D/manifest.json ").unwrap();
        assert_eq!(a.hostitel(), "doplnok.example");
        assert!(a.zabezpecena());
        assert_eq!(a.url_manifestu().cesta, "/nastavenie%7B1%7D/manifest.json");
        assert_eq!(a.url_zdroja("/stream/movie/tt1.json").cesta, "/nastavenie%7B1%7D/stream/movie/tt1.json");
        assert_eq!(a.uplna(), "https://doplnok.example/nastavenie%7B1%7D/manifest.json");
    }

    #[test]
    fn adresa_v_koreni_s_portom_a_ulomkom() {
        let a = AdresaDoplnku::rozober("http://192.168.1.20:7000/manifest.json#x").unwrap();
        assert!(!a.zabezpecena());
        assert_eq!(
            a.url_zdroja("/meta/series/x.json").to_string(),
            "http://192.168.1.20:7000/meta/series/x.json"
        );
        assert!(!a.miestna());
        let v6 = AdresaDoplnku::rozober("https://[2001:db8::1]:8443/a/manifest.json").unwrap();
        assert_eq!(v6.url_zdroja("/x.json").to_string(), "https://[2001:db8::1]:8443/a/x.json");
    }

    #[test]
    fn schema_a_hostitel_bez_ohladu_na_velkost_pismen() {
        let a = AdresaDoplnku::rozober("HTTPS://DOPLNOK.example/abc/manifest.json").unwrap();
        assert!(a.zabezpecena());
        assert_eq!(a.uplna(), "https://doplnok.example/abc/manifest.json");
        assert_eq!(a, AdresaDoplnku::rozober("https://doplnok.example/abc/manifest.json").unwrap());
    }

    #[test]
    fn nepodporovane_a_neplatne_adresy() {
        let adresa = |t: &str| matches!(AdresaDoplnku::rozober(t), Err(Chyba::Adresa(_)));
        assert!(adresa("ipfs://bafy/manifest.json"));
        assert!(adresa("doplnok://doplnok.example/manifest.json"));
        assert!(adresa("https://doplnok.example/v1"));
        assert!(adresa("https://doplnok.example/v1/"));
        assert!(adresa(""));
        assert!(adresa("doplnok.example/manifest.json"));
        assert!(adresa("ftp://doplnok.example/manifest.json"));
        assert!(adresa("https://doplnok.example/"));
        assert!(adresa("https://doplnok.example/manifest.json?token=1"));
        assert!(adresa("https://doplnok.example/a b/manifest.json"));
        assert!(adresa("https://doplnok.example/a\n/manifest.json"));
        assert!(adresa("https://meno:heslo@doplnok.example/manifest.json"));
        assert!(adresa("https:///manifest.json"));
        assert!(adresa(&format!("https://doplnok.example/{}/manifest.json", "a".repeat(5000))));
    }

    #[test]
    fn debug_a_oznacenie_bez_cesty() {
        let a = AdresaDoplnku::rozober("https://doplnok.example/tajny-token-42/manifest.json").unwrap();
        let b = AdresaDoplnku::rozober("https://doplnok.example/iny-token-43/manifest.json").unwrap();
        let d = format!("{a:?}");
        assert!(!d.contains("tajny"), "{d}");
        assert!(d.contains("doplnok.example"), "{d}");
        assert_eq!(a.odtlacok().len(), 8);
        assert!(a.odtlacok().bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a.odtlacok(), b.odtlacok());
        assert!(!a.oznacenie().contains("tajny"));
    }

    #[test]
    fn useky_ciest_podla_rfc3986() {
        assert_eq!(usek("tt0898266:9:17"), "tt0898266:9:17");
        assert_eq!(usek("yt_id:UCrDk-~_.x"), "yt_id:UCrDk-~_.x");
        assert_eq!(usek("a b/c?d#e%f"), "a%20b%2Fc%3Fd%23e%25f");
        assert_eq!(usek("čaj"), "%C4%8Daj");
        assert_eq!(usek("a&b=c+d"), "a%26b%3Dc%2Bd");
        assert_eq!(usek("."), "%2E");
        assert_eq!(usek(".."), "%2E%2E");
        assert_eq!(usek("..."), "...");
        assert_eq!(hodnota("game of thrones"), "game%20of%20thrones");
        assert_eq!(hodnota("a&b=c/d:e"), "a%26b%3Dc%2Fd%3Ae");
    }

    #[test]
    fn miestne_adresy() {
        let m = |t: &str| je_miestna(&Url::rozober(t).unwrap());
        assert!(m("http://127.0.0.1:8080/x"));
        assert!(m("http://127.8.9.1/x"));
        assert!(m("http://localhost/x"));
        assert!(m("http://doplnok.localhost/x"));
        assert!(m("http://[::1]:80/x"));
        assert!(m("http://[::ffff:127.0.0.1]/x"));
        assert!(m("http://0.0.0.0/x"));
        assert!(!m("http://192.168.0.5/x"));
        assert!(!m("https://doplnok.example/x"));
        assert!(!m("http://[2001:db8::1]/x"));
    }
}

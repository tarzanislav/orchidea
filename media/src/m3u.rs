//! **Zoznamy M3U** – zoznam staníc IPTV (rozšírené M3U) a rozpoznanie zoznamu HLS (RFC 8216, modul
//! [`crate::hls`]). Pre LÝRU (D5): poskytovateľ IPTV dá adresu zoznamu `.m3u` / `.m3u8`, ORCHIDEA OS ho stiahne
//! (rozhranie R7) a tento modul z neho urobí stanice.
//!
//! **Zdroje:** formát M3U a rozšírené M3U (`#EXTM3U`, `#EXTINF`) pochádza z prehrávača Winamp a nemá normu;
//! RFC 8216 §4 ho prevzala a spresnila pre HLS (kódovanie UTF-8, riadky LF alebo CRLF, `#EXT` = značka, iné
//! riadky s `#` = poznámky). Atribúty staníc IPTV (`tvg-id`, `tvg-name`, `tvg-logo`, `group-title`, `tvg-chno`,
//! `catchup`, `catchup-days`, `catchup-source`) a riadky `#EXTGRP`, `#EXTVLCOPT` sú **zaužívaná prax bez normy**
//! (zoznamy poskytovateľov a výstup `get.php` služieb Xtream) – rozbor je preto tolerantný a každý atribút
//! ostane aj v surovom tvare ([`Stanica::atributy`]).
//!
//! Neutrálne (vrstva 2): žiadna sieť ani systém; nikdy pád, limity veľkosti a počtu.

use crate::odkaz;
use orchidea_jadro::{Chyba, Vysledok};

/// Najväčší zoznam (veľkí poskytovatelia majú 50–100 tisíc položiek, ≈ 30 MB).
pub const NAJVIAC_BAJTOV: usize = 64 << 20;
/// Najviac staníc v jednom zozname.
pub const NAJVIAC_STANIC: usize = 250_000;
/// Najdlhší riadok (dlhé `catchup-source` a adresy s tokenmi majú pár kB).
pub const NAJDLHSI_RIADOK: usize = 64 << 10;

/// Druh zoznamu M3U.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhZoznamu {
    /// Zoznam staníc (IPTV) alebo obyčajný zoznam skladieb – položky sú celé zdroje.
    Stanice,
    /// Hlavný zoznam HLS (RFC 8216 §4.3.4) – varianty prúdu.
    HlsHlavny,
    /// Mediálny zoznam HLS (RFC 8216 §4.3.3) – segmenty jedného prúdu.
    HlsMedialny,
}

/// Text zoznamu po dekódovaní a odchýlky od RFC 8216 §4.1 (BOM, neplatné UTF-8) – na zobrazenie v LÝRE.
#[derive(Debug, Clone)]
pub struct TextZoznamu {
    pub text: String,
    pub odchylky: Vec<String>,
}

/// Dekóduje bajty zoznamu: UTF-8 (RFC 8216 §4.1); BOM sa odstráni a zapíše ako odchýlka (norma hovorí „SHOULD
/// fail“, zoznamy IPTV ho však často majú); neplatné UTF-8 sa nahradí znakom U+FFFD a zapíše.
pub fn dekoduj(bajty: &[u8]) -> Vysledok<TextZoznamu> {
    if bajty.len() > NAJVIAC_BAJTOV {
        return Err(Chyba::Limit(format!("zoznam M3U má {} B, najviac {NAJVIAC_BAJTOV} B", bajty.len())));
    }
    let mut odchylky = Vec::new();
    let mut b = bajty;
    if let Some(z) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        b = z;
        odchylky.push("zoznam začína znakom BOM (RFC 8216 §4.1 ho zakazuje) – ignorovaný".to_string());
    }
    let text = match std::str::from_utf8(b) {
        Ok(t) => t.to_string(),
        Err(_) => {
            odchylky.push("zoznam nie je platné UTF-8 – neplatné bajty nahradené znakom U+FFFD".to_string());
            String::from_utf8_lossy(b).into_owned()
        }
    };
    Ok(TextZoznamu { text, odchylky })
}

/// Riadky zoznamu bez koncov `\n` a `\r\n` (RFC 8216 §4.1); prázdne riadky sa vynechajú.
pub(crate) fn riadky(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').map(|r| r.strip_suffix('\r').unwrap_or(r)).filter(|r| !r.trim().is_empty())
}

/// Rozpozná druh zoznamu podľa značiek: mediálny zoznam HLS má povinnú `#EXT-X-TARGETDURATION` (RFC 8216
/// §4.3.3.1), hlavný zoznam `#EXT-X-STREAM-INF` alebo `#EXT-X-I-FRAME-STREAM-INF` (§4.3.4); inak zoznam staníc.
pub fn druh(text: &str) -> DruhZoznamu {
    let mut hlavny = false;
    for r in riadky(text) {
        let r = r.trim_start();
        if r.starts_with("#EXT-X-TARGETDURATION:") {
            return DruhZoznamu::HlsMedialny;
        }
        if r.starts_with("#EXT-X-STREAM-INF:") || r.starts_with("#EXT-X-I-FRAME-STREAM-INF:") {
            hlavny = true;
        }
    }
    if hlavny { DruhZoznamu::HlsHlavny } else { DruhZoznamu::Stanice }
}

/// Archív (spätné prehrávanie) stanice podľa atribútov `catchup*` (zaužívaná prax).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Archiv {
    /// `catchup` – spôsob (`default`, `append`, `shift`, `flussonic`, `xc` …).
    pub sposob: Option<String>,
    /// `catchup-days` alebo `timeshift` – koľko dní dozadu.
    pub dni: Option<u32>,
    /// `catchup-source` – vzor adresy archívu.
    pub zdroj: Option<String>,
}

/// Jedna stanica (položka zoznamu).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stanica {
    /// Meno na zobrazenie – text za čiarkou v `#EXTINF` (inak `tvg-name`, inak posledný úsek adresy).
    pub meno: String,
    /// Úplná adresa prúdu (relatívna sa rozlíši voči adrese zoznamu, RFC 3986 §5).
    pub adresa: String,
    /// Skupina – `group-title`, inak posledné `#EXTGRP`.
    pub skupina: Option<String>,
    /// Logo – `tvg-logo` (úplná adresa).
    pub logo: Option<String>,
    /// Identifikátor v programe (EPG, XMLTV) – `tvg-id`.
    pub tvg_id: Option<String>,
    /// Meno v programe – `tvg-name`.
    pub tvg_meno: Option<String>,
    /// Číslo stanice – `tvg-chno` alebo `channel-number`.
    pub cislo: Option<u32>,
    /// Trvanie z `#EXTINF` v sekundách (−1 a 0 = živý prúd → `None`).
    pub trvanie_s: Option<f64>,
    /// Archív, ak ho zoznam uvádza.
    pub archiv: Option<Archiv>,
    /// Hlavička `User-Agent` pre tento prúd (`user-agent` alebo `#EXTVLCOPT:http-user-agent=`).
    pub user_agent: Option<String>,
    /// Hlavička `Referer` (`#EXTVLCOPT:http-referrer=` alebo `referrer`).
    pub referer: Option<String>,
    /// Všetky atribúty z `#EXTINF` (kľúč malými písmenami, hodnota bez úvodzoviek) v poradí zo zoznamu.
    pub atributy: Vec<(String, String)>,
}

impl Stanica {
    /// Hodnota atribútu (kľúč bez ohľadu na veľkosť písmen).
    pub fn atribut(&self, kluc: &str) -> Option<&str> {
        self.atributy.iter().find(|(k, _)| k.eq_ignore_ascii_case(kluc)).map(|(_, v)| v.as_str())
    }
}

/// Zoznam staníc.
#[derive(Debug, Clone, Default)]
pub struct ZoznamStanic {
    /// Adresy programu (XMLTV) z hlavičky `#EXTM3U` – `url-tvg`, `x-tvg-url` (aj viac oddelených čiarkou).
    pub program: Vec<String>,
    /// Atribúty hlavičky `#EXTM3U`.
    pub atributy: Vec<(String, String)>,
    pub stanice: Vec<Stanica>,
    /// Odchýlky a vynechané riadky (na zobrazenie v LÝRE, nikdy dôvod na pád).
    pub odchylky: Vec<String>,
}

impl ZoznamStanic {
    /// Skupiny v poradí prvého výskytu.
    pub fn skupiny(&self) -> Vec<&str> {
        let mut v: Vec<&str> = Vec::new();
        for s in &self.stanice {
            if let Some(g) = s.skupina.as_deref()
                && !v.contains(&g)
            {
                v.push(g);
            }
        }
        v
    }
}

/// Rozloží atribúty `kľúč="hodnota"` alebo `kľúč=hodnota` oddelené bielymi znakmi (zaužívaná prax v `#EXTINF`
/// a `#EXTM3U`). Kľúče sa uložia malými písmenami.
pub(crate) fn atributy_iptv(mut s: &str) -> Vec<(String, String)> {
    let mut v = Vec::new();
    loop {
        s = s.trim_start();
        if s.is_empty() {
            break;
        }
        let Some(rovna) = s.find('=') else { break };
        let kluc = s[..rovna].trim();
        // kľúč bez bielych znakov; inak je to text bez atribútov – koniec
        if kluc.is_empty() || kluc.contains(char::is_whitespace) || kluc.contains('"') {
            break;
        }
        let zvysok = &s[rovna + 1..];
        let (hodnota, dalej) = if let Some(z) = zvysok.strip_prefix('"') {
            match z.find('"') {
                Some(k) => (&z[..k], &z[k + 1..]),
                None => (z, ""),
            }
        } else {
            let k = zvysok.find(char::is_whitespace).unwrap_or(zvysok.len());
            (&zvysok[..k], &zvysok[k..])
        };
        v.push((kluc.to_ascii_lowercase(), hodnota.to_string()));
        s = dalej;
    }
    v
}

/// Poloha prvej čiarky mimo úvodzoviek.
fn ciarka_mimo_uvodzoviek(s: &str) -> Option<usize> {
    let mut v_uvodzovkach = false;
    for (i, c) in s.char_indices() {
        match c {
            '"' => v_uvodzovkach = !v_uvodzovkach,
            ',' if !v_uvodzovkach => return Some(i),
            _ => {}
        }
    }
    None
}

/// Rozložené `#EXTINF` – (trvanie, atribúty, meno).
type Extinf = (Option<f64>, Vec<(String, String)>, String);

/// Rozloží `#EXTINF:<trvanie> <atribúty>,<meno>`.
fn extinf(hodnota: &str) -> Extinf {
    let hodnota = hodnota.trim_start();
    let koniec_trvania = hodnota.find(|c: char| c == ',' || c.is_whitespace()).unwrap_or(hodnota.len());
    let trvanie = hodnota[..koniec_trvania].parse::<f64>().ok().filter(|t| t.is_finite() && *t > 0.0);
    let zvysok = &hodnota[koniec_trvania..];
    let (attr, meno) = match ciarka_mimo_uvodzoviek(zvysok) {
        Some(i) => (&zvysok[..i], &zvysok[i + 1..]),
        None => (zvysok, ""),
    };
    (trvanie, atributy_iptv(attr), meno.trim().to_string())
}

fn hodnota(a: &[(String, String)], kluc: &str) -> Option<String> {
    a.iter().find(|(k, _)| k == kluc).map(|(_, v)| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Posledný úsek cesty adresy (meno položky bez `#EXTINF`).
fn meno_z_adresy(adresa: &str) -> String {
    let o = odkaz::rozloz(adresa);
    o.cesta.rsplit('/').find(|u| !u.is_empty()).unwrap_or(adresa).to_string()
}

/// Rozloží zoznam staníc (rozšírené M3U aj obyčajné M3U – riadky s adresami). `adresa_zoznamu` je základ pre
/// relatívne adresy (RFC 3986 §5); prázdna = adresy sa nechajú, ako sú.
pub fn rozober_stanice(text: &str, adresa_zoznamu: &str) -> Vysledok<ZoznamStanic> {
    if text.len() > NAJVIAC_BAJTOV {
        return Err(Chyba::Limit(format!("zoznam M3U má {} B, najviac {NAJVIAC_BAJTOV} B", text.len())));
    }
    let uplna = |a: &str| {
        if adresa_zoznamu.is_empty() { a.trim().to_string() } else { odkaz::rozlis(adresa_zoznamu, a) }
    };
    let mut z = ZoznamStanic::default();
    let mut caka: Option<Extinf> = None;
    let mut skupina_extgrp: Option<String> = None;
    let mut user_agent: Option<String> = None;
    let mut referer: Option<String> = None;
    for (n, r) in riadky(text).enumerate() {
        if r.len() > NAJDLHSI_RIADOK {
            z.odchylky.push(format!("riadok {}: dlhší ako {NAJDLHSI_RIADOK} B – vynechaný", n + 1));
            continue;
        }
        let r = r.trim();
        if let Some(h) = r.strip_prefix("#EXTM3U") {
            if n == 0 {
                z.atributy = atributy_iptv(h);
                for k in ["url-tvg", "x-tvg-url", "tvg-url"] {
                    if let Some(v) = hodnota(&z.atributy, k) {
                        for a in v.split(',').map(str::trim).filter(|a| !a.is_empty()) {
                            let a = uplna(a);
                            if !z.program.contains(&a) {
                                z.program.push(a);
                            }
                        }
                    }
                }
            }
        } else if let Some(h) = r.strip_prefix("#EXTINF:") {
            if caka.is_some() {
                z.odchylky.push(format!("riadok {}: #EXTINF bez adresy pred ďalším #EXTINF", n + 1));
            }
            caka = Some(extinf(h));
        } else if let Some(h) = r.strip_prefix("#EXTGRP:") {
            skupina_extgrp = Some(h.trim().to_string()).filter(|g| !g.is_empty());
        } else if let Some(h) = r.strip_prefix("#EXTVLCOPT:") {
            if let Some((k, v)) = h.split_once('=') {
                match k.trim().to_ascii_lowercase().as_str() {
                    "http-user-agent" => user_agent = Some(v.trim().to_string()),
                    "http-referrer" | "http-referer" => referer = Some(v.trim().to_string()),
                    _ => {}
                }
            }
        } else if r.starts_with('#') {
            // poznámka alebo neznáma značka (#KODIPROP, #EXT-X-… mimo HLS) – ignoruje sa (RFC 8216 §4.1, §6.3.1)
        } else {
            if z.stanice.len() >= NAJVIAC_STANIC {
                return Err(Chyba::Limit(format!("zoznam M3U má viac ako {NAJVIAC_STANIC} staníc")));
            }
            let adresa = uplna(r);
            let (trvanie_s, atributy, meno) = caka.take().unwrap_or_default();
            let tvg_meno = hodnota(&atributy, "tvg-name");
            let meno = if !meno.is_empty() {
                meno
            } else {
                tvg_meno.clone().unwrap_or_else(|| meno_z_adresy(&adresa))
            };
            let skupina = hodnota(&atributy, "group-title").or_else(|| skupina_extgrp.clone());
            let cislo = hodnota(&atributy, "tvg-chno")
                .or_else(|| hodnota(&atributy, "channel-number"))
                .and_then(|c| c.parse::<u32>().ok());
            let dni = hodnota(&atributy, "catchup-days")
                .or_else(|| hodnota(&atributy, "timeshift"))
                .or_else(|| hodnota(&atributy, "tvg-rec"))
                .and_then(|d| d.parse::<u32>().ok());
            let archiv = Archiv {
                sposob: hodnota(&atributy, "catchup"),
                dni,
                zdroj: hodnota(&atributy, "catchup-source"),
            };
            let archiv = (archiv != Archiv::default()).then_some(archiv);
            z.stanice.push(Stanica {
                meno,
                adresa,
                skupina,
                logo: hodnota(&atributy, "tvg-logo").map(|l| uplna(&l)),
                tvg_id: hodnota(&atributy, "tvg-id"),
                tvg_meno,
                cislo,
                trvanie_s,
                archiv,
                user_agent: hodnota(&atributy, "user-agent").or_else(|| user_agent.take()),
                referer: hodnota(&atributy, "referrer").or_else(|| referer.take()),
                atributy,
            });
            // #EXTGRP platí ďalej (skupina pre nasledujúce položky), #EXTVLCOPT len pre jednu položku
            user_agent = None;
            referer = None;
        }
    }
    if caka.is_some() {
        z.odchylky.push("posledné #EXTINF nemá adresu".to_string());
    }
    Ok(z)
}

#[cfg(test)]
mod skusky {
    use super::*;

    const ZOZNAM: &str = "\u{feff}#EXTM3U url-tvg=\"http://epg.priklad.sk/a.xml,http://epg.priklad.sk/b.xml\" x-tvg-url=\"http://epg.priklad.sk/a.xml\"\r\n\
#EXTINF:-1 tvg-id=\"jednotka.sk\" tvg-name=\"Jednotka HD\" tvg-logo=\"logo/j.png\" group-title=\"Správy, šport\" tvg-chno=\"1\" catchup=\"default\" catchup-days=\"7\",Jednotka\r\n\
http://iptv.priklad.sk:8080/live/u/p/101.ts\r\n\
\r\n\
#EXTGRP:Hudba\n\
#EXTVLCOPT:http-user-agent=Prehravac/1.0\n\
#EXTINF:-1,Rádio „Ž“\n\
radio/zet.m3u8\n\
#KODIPROP:inputstream=adaptive\n\
#EXTINF:0 tvg-name=\"Bez mena\" group-title=\"\",\n\
udp://@239.1.1.1:1234\n\
#EXTINF:215.5,Skladba\n\
../hudba/skladba.flac\n";

    #[test]
    fn rozsirene_m3u() {
        let t = dekoduj(ZOZNAM.as_bytes()).unwrap();
        assert_eq!(t.odchylky.len(), 1, "BOM");
        assert_eq!(druh(&t.text), DruhZoznamu::Stanice);
        let z = rozober_stanice(&t.text, "http://iptv.priklad.sk/zoznamy/vsetko.m3u").unwrap();
        assert_eq!(z.program, ["http://epg.priklad.sk/a.xml", "http://epg.priklad.sk/b.xml"]);
        assert_eq!(z.stanice.len(), 4);
        let j = &z.stanice[0];
        assert_eq!(j.meno, "Jednotka");
        assert_eq!(j.adresa, "http://iptv.priklad.sk:8080/live/u/p/101.ts");
        assert_eq!(j.skupina.as_deref(), Some("Správy, šport"));
        assert_eq!(j.logo.as_deref(), Some("http://iptv.priklad.sk/zoznamy/logo/j.png"));
        assert_eq!(j.tvg_id.as_deref(), Some("jednotka.sk"));
        assert_eq!(j.tvg_meno.as_deref(), Some("Jednotka HD"));
        assert_eq!(j.cislo, Some(1));
        assert_eq!(j.trvanie_s, None);
        assert_eq!(j.archiv, Some(Archiv { sposob: Some("default".into()), dni: Some(7), zdroj: None }));
        assert_eq!(j.atribut("TVG-ID"), Some("jednotka.sk"));
        let r = &z.stanice[1];
        assert_eq!(r.meno, "Rádio „Ž“");
        assert_eq!(r.adresa, "http://iptv.priklad.sk/zoznamy/radio/zet.m3u8");
        assert_eq!(r.skupina.as_deref(), Some("Hudba"));
        assert_eq!(r.user_agent.as_deref(), Some("Prehravac/1.0"));
        let b = &z.stanice[2];
        assert_eq!(b.meno, "Bez mena");
        assert_eq!(b.skupina.as_deref(), Some("Hudba"), "prázdne group-title → #EXTGRP");
        assert_eq!(b.user_agent, None, "#EXTVLCOPT len pre jednu položku");
        assert_eq!(b.adresa, "udp://@239.1.1.1:1234");
        let s = &z.stanice[3];
        assert_eq!(s.trvanie_s, Some(215.5));
        assert_eq!(s.adresa, "http://iptv.priklad.sk/hudba/skladba.flac");
        assert_eq!(z.skupiny(), ["Správy, šport", "Hudba"]);
    }

    #[test]
    fn obycajne_m3u_a_odchylky() {
        let z = rozober_stanice("/hudba/a.mp3\nb.flac\n#EXTINF:10,koniec bez adresy\n", "").unwrap();
        assert_eq!(z.stanice.len(), 2);
        assert_eq!(z.stanice[0].meno, "a.mp3");
        assert_eq!(z.stanice[1].adresa, "b.flac");
        assert_eq!(z.odchylky.len(), 1);
        let t = dekoduj(&[b'a', 0xFF, b'\n']).unwrap();
        assert_eq!(t.odchylky.len(), 1);
        assert!(rozober_stanice(&"x".repeat(NAJDLHSI_RIADOK + 1), "").unwrap().stanice.is_empty());
    }

    #[test]
    fn rozpoznanie_hls() {
        assert_eq!(druh("#EXTM3U\n#EXT-X-TARGETDURATION:10\n#EXTINF:9.0,\na.ts\n"), DruhZoznamu::HlsMedialny);
        assert_eq!(druh("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\na.m3u8\n"), DruhZoznamu::HlsHlavny);
        assert_eq!(druh("#EXTM3U\n#EXTINF:-1,A\na.ts\n"), DruhZoznamu::Stanice);
    }

    #[test]
    fn atributy_s_medzerami_a_bez_uvodzoviek() {
        let a = atributy_iptv(r#" tvg-id=abc  tvg-name="A B" group-title="X,Y" zle"#);
        assert_eq!(
            a,
            [
                ("tvg-id".to_string(), "abc".to_string()),
                ("tvg-name".to_string(), "A B".to_string()),
                ("group-title".to_string(), "X,Y".to_string())
            ]
        );
        let (t, a, m) = extinf(r#"-1 tvg-name="Meno, s čiarkou",Zobrazené meno, aj s čiarkou"#);
        assert_eq!((t, m.as_str()), (None, "Zobrazené meno, aj s čiarkou"));
        assert_eq!(a[0].1, "Meno, s čiarkou");
    }
}

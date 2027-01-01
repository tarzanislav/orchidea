//! **H501 – hlavná cesta hlásení cez vlastné relé** (záložná je `ntfy.sh`). Spoločné pre krabičku, zberač na počítači
//! a Zapisovač: adresa a téma, kľúče volaní, čo znamená odpoveď, zápis krabičky na relé.
//!
//! - **Adresa nie je v kóde.** Na počítači vlastníka je v `KLUCE/rele.txt` (`adresa=`, `tema=`), na karte v
//!   `SKLENIK.TXT` (`hlasenia_rele2=`, `hlasenia_tema2=`). Bez nich ide všetko záložnou cestou.
//! - **Kľúč ide len na relé:** [`Rele2`] sa nedá vytvoriť s adresou `ntfy.sh` a záložná cesta o kľúči nevie.
//! - Kľúče volaní ([`KlucVolania`]) `Debug` nevypíše a pri zahodení sa prepíšu nulami.

use super::kluc::KlucKrabicky;
use super::oh2::vymaz;
use super::{TEMA, adresa_poll, platna_tema, platne_rele};
use orchidea_pomocky::base64::{dekoduj_url, zakoduj_url};
use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Nastavenie relé v priečinku kľúčov (`adresa=https://…`, `tema=…`) – netajné.
pub const SUBOR_RELE: &str = "rele.txt";
/// Čítací kľúč relé v priečinku kľúčov.
pub const SUBOR_CITACI: &str = "rele-citaci.txt";
/// Registračný kľúč relé v priečinku kľúčov.
pub const SUBOR_REGISTRACNY: &str = "rele-registracny.txt";
/// Ktoré krabičky sú už na relé zapísané (v priečinku kľúčov): `<pseudonym> <adresa> <téma>`.
const SUBOR_ZAPISANYCH: &str = "rele-zapisane.txt";
/// Po nedostupnom relé sa skúsi znova najskôr o toľko sekúnd.
pub const ZNOVA_O_S: u64 = 3600;
/// Medze pre `Retry-After` pri stave 429.
const RETRY_AFTER_S: (u64, u64) = (60, 86_400);
/// Náhodných bajtov na novú tému (40 znakov base64url).
pub const NAHODA_TEMY_B: usize = 30;
/// Riadkov v jednej odpovedi relé – práve toľko znamená, že môžu byť ďalšie.
pub const RIADKOV_STRANKY: usize = 100;
/// Najväčší súbor nastavenia alebo kľúča.
const NAJVIAC_SUBOR_B: u64 = 8192;

/// Adresa a téma relé (overené).
#[derive(Clone, PartialEq, Eq)]
pub struct Rele2 {
    adresa: String,
    tema: String,
}

impl std::fmt::Debug for Rele2 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Rele2(…)")
    }
}

/// Adresa relé: `https://` a meno hostiteľa bez cesty, portu a prihlásenia; nikdy verejné `ntfy.sh`.
pub fn platna_adresa(a: &str) -> bool {
    platne_rele(a) && a != "https://ntfy.sh" && !a.ends_with(".ntfy.sh")
}

impl Rele2 {
    /// `None` = hodnoty neplatia; téma musí byť iná ako téma na `ntfy.sh`.
    pub fn nove(adresa: &str, tema: &str) -> Option<Rele2> {
        (platna_adresa(adresa) && platna_tema(tema) && tema != TEMA)
            .then(|| Rele2 { adresa: adresa.into(), tema: tema.into() })
    }

    pub fn adresa(&self) -> &str {
        &self.adresa
    }

    pub fn tema(&self) -> &str {
        &self.tema
    }

    /// `POST` správy krabičky.
    pub fn odoslanie(&self) -> String {
        super::adresa_odoslania(&self.adresa, &self.tema)
    }

    /// `GET` správ od posledného id (bez neho od začiatku).
    pub fn citanie(&self, od: Option<&str>) -> String {
        adresa_poll(&self.adresa, &self.tema, od)
    }

    /// `POST` zápisu krabičky (registračný kľúč).
    pub fn zapis_krabicky(&self) -> String {
        format!("{}/_krabicky", self.adresa)
    }
}

/// Kľúč volania relé – hodnota poľa `Authorization`.
pub struct KlucVolania(Vec<u8>);

impl std::fmt::Debug for KlucVolania {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("KlucVolania(tajné)")
    }
}

impl Drop for KlucVolania {
    fn drop(&mut self) {
        vymaz(&mut self.0);
    }
}

impl KlucVolania {
    /// `znaky` – 43 znakov base64url (32 bajtov).
    pub(super) fn zo_znakov(znaky: &[u8]) -> KlucVolania {
        let mut v = Vec::with_capacity(7 + znaky.len());
        v.extend_from_slice(b"Bearer ");
        v.extend_from_slice(znaky);
        KlucVolania(v)
    }

    /// Hodnota poľa `Authorization` (**tajná**; len na relé).
    pub fn autorizacia(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or("")
    }
}

/// Čo s odpoveďou relé na odoslanú správu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Odpoved {
    /// 200 – uložená
    Prijata,
    /// 400, 403, 413 – túto správu na relé už neposielať
    Odmietnuta,
    /// všetko ostatné aj bez spojenia – relé skúsiť znova najskôr o toľko sekúnd
    Nedostupne { znova_o_s: u64 },
}

/// `stav` – stav HTTP (`None` = bez spojenia); presmerovanie je „iný stav“, nikdy sa nenasleduje.
pub fn posud(stav: Option<u16>, retry_after: Option<&str>) -> Odpoved {
    match stav {
        Some(200) => Odpoved::Prijata,
        Some(400 | 403 | 413) => Odpoved::Odmietnuta,
        Some(429) => {
            let s = retry_after.and_then(|r| r.trim().parse().ok()).unwrap_or(ZNOVA_O_S);
            Odpoved::Nedostupne { znova_o_s: s.clamp(RETRY_AFTER_S.0, RETRY_AFTER_S.1) }
        }
        _ => Odpoved::Nedostupne { znova_o_s: ZNOVA_O_S },
    }
}

// ---------------------------------------------------------------------------------------------------------------
// počítač vlastníka: priečinok KLUCE
// ---------------------------------------------------------------------------------------------------------------

/// Priečinok `KLUCE` k priečinku kľúčov krabičiek ([`super::kluce_pc::priecinok`]).
pub fn priecinok_klucov(krabicky: &Path) -> Option<&Path> {
    krabicky.parent().filter(|p| !p.as_os_str().is_empty())
}

/// Text súboru tak, ako ho číta `ReadAllText` vo Windows: UTF-8 (aj so značkou BOM) alebo UTF-16 s BOM (Poznámkový blok,
/// presmerovanie v PowerShelli). `Ok(None)` = súbor nie je. Prečítané bajty sa vymažú.
fn citaj_text(cesta: &Path) -> io::Result<Option<String>> {
    use std::io::Read;
    let f = match std::fs::File::open(cesta) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut b = Vec::with_capacity(NAJVIAC_SUBOR_B as usize + 1);
    f.take(NAJVIAC_SUBOR_B + 1).read_to_end(&mut b)?;
    let utf16 = |b: &[u8], cislo: fn([u8; 2]) -> u16| {
        let v: Vec<u16> = b.chunks_exact(2).map(|k| cislo([k[0], k[1]])).collect();
        String::from_utf16_lossy(&v)
    };
    let t = match b.as_slice() {
        [0xff, 0xfe, z @ ..] => utf16(z, u16::from_le_bytes),
        [0xfe, 0xff, z @ ..] => utf16(z, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, z @ ..] => String::from_utf8_lossy(z).into_owned(),
        z => String::from_utf8_lossy(z).into_owned(),
    };
    vymaz(&mut b);
    Ok(Some(t))
}

/// Kľúč volania zo súboru ([`SUBOR_CITACI`], [`SUBOR_REGISTRACNY`]): 32 bajtov ako base64url bez `=`, medzery a nové
/// riadky okolo nevadia. `Ok(None)` = súbor nie je. Chyba nikdy neobsahuje obsah súboru.
pub fn kluc_zo_suboru(kluce: &Path, meno: &str) -> Result<Option<KlucVolania>, String> {
    let Some(t) = citaj_text(&kluce.join(meno)).map_err(|e| format!("{meno}: {e}"))? else { return Ok(None) };
    let mut t = t.into_bytes();
    let znaky = t.trim_ascii();
    let platny = std::str::from_utf8(znaky).ok().and_then(dekoduj_url).is_some_and(|mut k| {
        let ok = k.len() == 32;
        vymaz(&mut k);
        ok
    });
    let k = platny.then(|| KlucVolania::zo_znakov(znaky));
    vymaz(&mut t);
    k.map(Some).ok_or_else(|| format!("{meno}: súbor nemá platný kľúč relé (43 znakov)"))
}

/// Nastavenie relé z [`SUBOR_RELE`]. `Ok(None)` = súbor nie je, relé sa nepoužíva. Keď v ňom chýba téma, vytvorí sa
/// náhodná a do súboru sa doplní.
pub fn nastavenie(
    kluce: &Path,
    nahoda: impl FnOnce() -> Option<[u8; NAHODA_TEMY_B]>,
) -> Result<Option<Rele2>, String> {
    let cesta = kluce.join(SUBOR_RELE);
    let chyba = |e: io::Error| format!("{SUBOR_RELE}: {e}");
    let Some(t) = citaj_text(&cesta).map_err(chyba)? else { return Ok(None) };
    let pole = |k: &str| {
        t.lines().find_map(|r| {
            let (m, h) = r.split_once('=')?;
            (m.trim() == k).then(|| h.trim()).filter(|h| !h.is_empty())
        })
    };
    let adresa = pole("adresa").map(|a| a.trim_end_matches('/')).filter(|a| platna_adresa(a));
    let adresa = adresa.ok_or_else(|| format!("{SUBOR_RELE}: adresa= má byť https://<relé> bez cesty"))?;
    if let Some(tema) = pole("tema") {
        return Rele2::nove(adresa, tema).map(Some).ok_or_else(|| {
            format!("{SUBOR_RELE}: tema= má mať 24 až 64 znakov A–Z a–z 0–9 _ - a byť iná ako na ntfy.sh")
        });
    }
    let tema = zakoduj_url(&nahoda().ok_or("systém nedal náhodné bajty")?);
    let r = Rele2::nove(adresa, &tema).ok_or("nová téma relé neplatí")?;
    let ostatne: String = t
        .lines()
        .filter(|r| r.split('=').next().unwrap_or("").trim() != "tema")
        .map(|r| format!("{r}\r\n"))
        .collect();
    let docasny = kluce.join(format!("{SUBOR_RELE}.tmp"));
    std::fs::write(&docasny, format!("{ostatne}tema={tema}\r\n"))
        .and_then(|()| std::fs::rename(&docasny, &cesta))
        .map_err(chyba)?;
    Ok(Some(r))
}

/// Pseudonymy krabičiek, ktorých kľúč je na počítači (podľa mien súborov).
pub fn pseudonymy(krabicky: &Path) -> BTreeSet<String> {
    std::fs::read_dir(krabicky)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".kluc")?.to_string()))
        .filter(|p| super::je_pseudonym(p))
        .collect()
}

fn cesta_zapisanych(kluce: &Path) -> PathBuf {
    kluce.join(SUBOR_ZAPISANYCH)
}

/// Krabičky už zapísané na tomto relé s touto témou (iná adresa alebo téma = treba zapísať znova).
pub fn zapisane(kluce: &Path, r: &Rele2) -> BTreeSet<String> {
    let konci = format!(" {} {}", r.adresa, r.tema);
    std::fs::read_to_string(cesta_zapisanych(kluce))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.trim().strip_suffix(konci.as_str()).map(str::to_string))
        .collect()
}

/// Zapamätá si, že krabička je na relé zapísaná.
pub fn zapamataj_zapisanu(kluce: &Path, r: &Rele2, pseudonym: &str) -> io::Result<()> {
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(cesta_zapisanych(kluce))?;
    f.write_all(format!("{pseudonym} {} {}\n", r.adresa, r.tema).as_bytes())
}

/// Telo `POST /_krabicky`: pseudonym, odtlačok kľúča pre relé a téma. Výmena kľúča sa sama nikdy nežiada.
pub fn telo_zapisu(k: &KlucKrabicky, r: &Rele2) -> String {
    format!(
        "{{\"pseudonym\":\"{}\",\"odtlacok\":\"{}\",\"tema\":\"{}\"}}",
        k.pseudonym(),
        k.odtlacok_rele(),
        r.tema
    )
}

#[cfg(test)]
mod skusky {
    use super::*;

    const T: &str = "skusobna_tema-0123456789ABCD";

    /// **H501:** adresa a téma – prísne; `ntfy.sh` nikdy (kľúč by išiel cudzej službe).
    #[test]
    fn h501_adresa_a_tema() {
        let r = Rele2::nove("https://rele.example.org", T).unwrap();
        assert_eq!(r.odoslanie(), format!("https://rele.example.org/{T}"));
        assert_eq!(r.citanie(None), format!("https://rele.example.org/{T}/json?poll=1&since=all"));
        assert!(r.citanie(Some("m00000000000001")).ends_with("since=m00000000000001"));
        assert_eq!(r.zapis_krabicky(), "https://rele.example.org/_krabicky");
        assert_eq!(format!("{r:?}"), "Rele2(…)");
        for a in [
            "https://ntfy.sh",
            "https://x.ntfy.sh",
            "http://rele.example.org",
            "https://rele.example.org/",
            "https://rele.example.org/x",
            "https://rele.example.org:8443",
            "https://a@rele.example.org",
            "https://RELE.example.org",
            "",
        ] {
            assert!(Rele2::nove(a, T).is_none(), "{a}");
        }
        for t in ["kratka", "", "skusobna tema 0123456789ABCD", TEMA] {
            assert!(Rele2::nove("https://rele.example.org", t).is_none(), "{t}");
        }
    }

    /// **H501:** odpovede relé podľa dohodnutej tabuľky.
    #[test]
    fn h501_odpovede() {
        let hodina = Odpoved::Nedostupne { znova_o_s: 3600 };
        assert_eq!(posud(Some(200), None), Odpoved::Prijata);
        for s in [400, 403, 413] {
            assert_eq!(posud(Some(s), None), Odpoved::Odmietnuta);
        }
        for s in [201, 204, 301, 302, 307, 308, 401, 404, 405, 500, 503] {
            assert_eq!(posud(Some(s), Some("5")), hodina, "{s}");
        }
        assert_eq!(posud(None, None), hodina);
        for (r, s) in
            [(None, 3600), (Some("7200"), 7200), (Some("1"), 60), (Some("999999"), 86_400), (Some("x"), 3600)]
        {
            assert_eq!(posud(Some(429), r), Odpoved::Nedostupne { znova_o_s: s });
        }
    }

    /// **H501:** `rele.txt` a kľúče na počítači – BOM a UTF-16 z Windows, doplnená téma, zlé hodnoty bez obsahu v chybe.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h501_subory_na_pocitaci() {
        let d = std::env::temp_dir().join(format!("orchidea-h501-rele-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let ziadna = || -> Option<[u8; NAHODA_TEMY_B]> { panic!("téma nemá vzniknúť") };
        assert_eq!(nastavenie(&d, ziadna), Ok(None));
        let c = d.join(SUBOR_RELE);
        // bez témy – doplní sa raz a ostane
        std::fs::write(&c, "\u{feff}# relé\r\nadresa=https://rele.example.org/\r\ntema=\r\n").unwrap();
        let r = nastavenie(&d, || Some([9; NAHODA_TEMY_B])).unwrap().unwrap();
        assert_eq!((r.adresa(), r.tema().len()), ("https://rele.example.org", 40));
        assert_eq!(nastavenie(&d, ziadna), Ok(Some(r.clone())));
        assert!(std::fs::read_to_string(&c).unwrap().starts_with("# relé\r\n"));
        // UTF-16 LE z PowerShellu
        let t: Vec<u8> = format!("\u{feff}adresa = https://rele.example.org\r\ntema = {T}\r\n")
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        std::fs::write(&c, t).unwrap();
        assert_eq!(nastavenie(&d, ziadna).unwrap().unwrap().tema(), T);
        for zly in [
            "",
            "adresa=http://rele.example.org\n",
            "adresa=https://ntfy.sh\n",
            "adresa=https://a.b\ntema=x\n",
        ] {
            std::fs::write(&c, zly).unwrap();
            assert!(nastavenie(&d, ziadna).is_err(), "{zly}");
        }
        // kľúče
        assert!(kluc_zo_suboru(&d, SUBOR_CITACI).unwrap().is_none());
        let znaky = zakoduj_url(&[7u8; 32]);
        for obsah in [znaky.clone(), format!("\u{feff}{znaky}\r\n"), format!("  {znaky}  \n")] {
            std::fs::write(d.join(SUBOR_CITACI), obsah).unwrap();
            let k = kluc_zo_suboru(&d, SUBOR_CITACI).unwrap().unwrap();
            assert_eq!(k.autorizacia(), format!("Bearer {znaky}"));
            assert_eq!(format!("{k:?}"), "KlucVolania(tajné)");
        }
        for zly in [&znaky[..42], "", "tajomstvo-ktore-nie-je-kluc", &format!("{znaky}=")] {
            std::fs::write(d.join(SUBOR_CITACI), zly).unwrap();
            let e = kluc_zo_suboru(&d, SUBOR_CITACI).unwrap_err();
            assert!(zly.is_empty() || !e.contains(zly), "{e}");
        }
        // zapísané krabičky – pre danú adresu a tému
        let (a, b) =
            (Rele2::nove("https://a.example", T).unwrap(), Rele2::nove("https://b.example", T).unwrap());
        zapamataj_zapisanu(&d, &a, "0123456789abcdef").unwrap();
        assert!(zapisane(&d, &a).contains("0123456789abcdef") && zapisane(&d, &b).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}

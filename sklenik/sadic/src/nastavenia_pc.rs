//! **H182 (10. 12. 2026) – nastavenia krabičky z PC na jednom mieste** (vlastník 9. 12. 22:03: „zadávať tokeny cez
//! prepojenie s PC – napaľovač (Sadič)“; 20:37 „napaľovať s párovaním a nastavovaním“; návrh H173 časť 7.3).
//!
//! Polia karty „Nastavenie krabičky (Setup)“ ([`crate::nastavenie_krabicky::POLIA`] – adresa servera S3, IPTV
//! (M3U/Xtream, program XMLTV), počasie, jazyky, Wi-Fi, šetrič a API tokeny) si Zapisovač na požiadanie
//! („Zapamätať na tomto PC“ v okne, `sadic nastavenia-pc uloz`) zapamätá **v jednom súbore** [`SUBOR`] v
//! `%LOCALAPPDATA%\ORCHIDEA\Zapisovac\` – **celý šifrovaný DPAPI** (Windows, rozsah používateľa, CryptProtectData
//! s vlastnou entropiou): prečíta ho len ten istý používateľ Windows na tom istom PC. Nikdy nie v priečinku meraní
//! (`ZBER_MERANI` sa synchronizuje so serverom zberača), v obraze, v denníku ani v `zapisane.txt`.
//!
//! Pri zápise karty idú hodnoty do `API-TOKENY.TXT` na 1. oddiel ([`text_na_kartu`] – formát krabičky
//! `api_tokeny::rozober_subor`, KLÍČ ich pri štarte prevezme a súbor hneď prepíše bez tokenov a hesiel); Wi-Fi do
//! `SKLENIK.TXT` (len kľúč WPA). Okno ich pri štarte načíta do karty Setup – zápis karty ich tak dá na kartu sám.
//!
//! Na Linuxe (a v skúškach bez Windows) sa nič neukladá – DPAPI je len vo Windows. Skúška šifrovania
//! `h182_dpapi_tam_a_spat` je `#[cfg(windows)]` – beží v CI Windows v úlohe Zapisovača (`zostavenie.yml`, krok
//! „H182 – skúšky Zapisovača vo Windows“, `cargo test -p sklenik-sadic`); tam aj `nastavenia-pc uloz|zobraz|zmaz` a
//! zápis obrazu „bez S2“ s `nastavenia-pc` na virtuálny disk (H188 D1).

use std::path::PathBuf;

use crate::nastavenie_krabicky::{self as nk, Hodnoty, POLIA};

/// Súbor zapamätaných nastavení (šifrovaný DPAPI).
pub const SUBOR: &str = "nastavenia-krabicky.dpapi";
/// Hlavička súboru (pred šifrovaným blokom DPAPI) – verzia formátu.
const HLAVICKA: &[u8] = b"ORCHIDEA Zapisovac - nastavenia krabicky (DPAPI) 1\n";
/// Doplnková entropia DPAPI – blok sa nedá rozšifrovať ako „hocijaký“ blok DPAPI iného programu.
#[cfg_attr(not(windows), allow(dead_code))]
pub const ENTROPIA: &[u8] = b"ORCHIDEA Zapisovac H182 nastavenia krabicky";

/// Priečinok `%LOCALAPPDATA%\ORCHIDEA\Zapisovac` (mimo priečinka meraní; `None` bez premennej).
pub fn priecinok() -> Option<PathBuf> {
    let p = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(p).join("ORCHIDEA").join("Zapisovac"))
}

/// Text na uloženie (pred šifrovaním): `id=hodnota` pre každé vyplnené známe pole v poradí [`POLIA`].
pub fn text_ulozenia(h: &Hodnoty) -> Result<String, &'static str> {
    let mut t = String::new();
    for p in &POLIA {
        if let Some(v) = h.hodnota(p.id) {
            if v.contains(['\r', '\n']) {
                return Err("hodnota má zalomenie riadka");
            }
            t += &format!("{}={v}\r\n", p.id);
        }
    }
    Ok(t)
}

/// Hodnoty z rozšifrovaného textu (neznáme a prázdne riadky sa vynechajú). **H201:** staré pole H174
/// `vianocny_vzhlad=` (automaticky, vzdy, nikdy) sa prevedie na `vzhlad_obdobia=` (vždy = vianoce, nikdy = bezny),
/// keď nové pole nie je – zapamätaná voľba sa ticho nestratí.
pub fn z_textu(t: &str) -> Hodnoty {
    let mut h = Hodnoty::default();
    let mut stara_vianoc = None;
    for r in t.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')) {
        let Some((k, v)) = r.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        if k == "vianocny_vzhlad" {
            stara_vianoc = prevod_starej_volby_vzhladu(v);
        } else if let Some(p) = POLIA.iter().find(|p| p.id == k)
            && !v.is_empty()
        {
            h.nastav(p.id, v);
        }
    }
    if let Some(v) = stara_vianoc
        && h.hodnota("vzhlad_obdobia").is_none()
    {
        h.nastav("vzhlad_obdobia", v);
    }
    h
}

/// **H201:** kód novej voľby vzhľadu zo starej voľby H174 (`automaticky`, `vzdy`/`vždy`, `nikdy`; aj anglicky).
fn prevod_starej_volby_vzhladu(v: &str) -> Option<&'static str> {
    match v.trim().to_lowercase().replace('ž', "z").as_str() {
        "automaticky" | "auto" | "automatic" => Some("automaticky"),
        "vzdy" | "always" => Some("vianoce"),
        "nikdy" | "never" => Some("bezny"),
        _ => None,
    }
}

/// Súbor = hlavička + šifrovaný blok.
pub fn obal(blok: &[u8]) -> Vec<u8> {
    let mut v = HLAVICKA.to_vec();
    v.extend_from_slice(blok);
    v
}

/// Šifrovaný blok zo súboru (chyba = iný súbor alebo iná verzia).
pub fn blok(subor: &[u8]) -> Result<&[u8], &'static str> {
    subor.strip_prefix(HLAVICKA).filter(|b| !b.is_empty()).ok_or("súbor nastavení má neznámy tvar")
}

/// **Text `API-TOKENY.TXT` na kartu** pri zápise (bez Wi-Fi – tá ide do `SKLENIK.TXT`); `Ok(None)` = nič na kartu.
/// Miesto pre párovanie S3 zo Zapisovača ([`parovanie_s3`]) – zatiaľ nič.
pub fn text_na_kartu(h: &Hodnoty) -> Result<Option<String>, &'static str> {
    let t = nk::text_tokenov(&nk::bez_wifi(h))?;
    Ok(match (t, parovanie_s3()) {
        (Some(t), Some(p)) => Some(t + &p),
        (None, Some(p)) => Some(p),
        (t, None) => t,
    })
}

/// **Miesto pre párovanie S3 zo Zapisovača (návrh H173 7.3 bod 3 – čaká na otázku 2 vlastníkovi; zatiaľ nie).**
/// Zapisovač by pre každú kartu zavolal `pair/start` (klient `lyra_s3` s úložiskom v pamäti) s menom krabičky zo
/// `SKLENIK.TXT`, ukázal kód v okne, po potvrdení v S3 na PC dostal z `pair/poll` tokeny a do `API-TOKENY.TXT` (len
/// pri zápise na kartu, nikdy do obrazu ani na PC) by pridal jediný riadok `s3_parovanie=<id zariadenia>:<obnovovací
/// token>`; KLÍČ by ho pri prvom štarte hneď obnovil (kópia na karte tým prestane platiť), uložil do `S3/` a riadok
/// zmazal. Dovtedy krabička páruje kódom na TV ako doteraz – `None` = nič sa nepridá.
pub fn parovanie_s3() -> Option<String> {
    None
}

/// Mená vyplnených polí (pre výstup a okno – nikdy hodnoty).
pub fn mena(h: &Hodnoty) -> Vec<&'static str> {
    h.vyplnene()
}

/// **Uloží** hodnoty šifrované DPAPI do [`priecinok`]/[`SUBOR`]. Vráti mená uložených polí. Mimo Windows chyba
/// (DPAPI nie je).
pub fn uloz(h: &Hodnoty) -> Result<Vec<&'static str>, String> {
    uloz_do(&priecinok().ok_or("chýba premenná LOCALAPPDATA")?, h)
}

/// [`uloz`] do priečinka `d` (cez dočasný súbor a premenovanie).
pub fn uloz_do(d: &std::path::Path, h: &Hodnoty) -> Result<Vec<&'static str>, String> {
    let t = text_ulozenia(h).map_err(str::to_string)?;
    #[cfg(windows)]
    {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {:?}", d.display(), e.kind()))?;
        let blok = crate::windows::dpapi_zasifruj(t.as_bytes()).map_err(|e| format!("DPAPI: {e}"))?;
        let docasny = d.join(format!("{SUBOR}.tmp"));
        std::fs::write(&docasny, obal(&blok))
            .and_then(|()| std::fs::rename(&docasny, d.join(SUBOR)))
            .map_err(|e| format!("{SUBOR}: {:?}", e.kind()))?;
        Ok(mena(h))
    }
    #[cfg(not(windows))]
    {
        let _ = (t, d);
        Err("zapamätanie nastavení (šifrovanie DPAPI) je len vo Windows".into())
    }
}

/// **Načíta** zapamätané hodnoty (`Ok(None)` = nič zapamätané). Mimo Windows vždy `Ok(None)`.
pub fn nacitaj() -> Result<Option<Hodnoty>, String> {
    match priecinok() {
        Some(d) => nacitaj_z(&d),
        None => Ok(None),
    }
}

/// [`nacitaj`] z priečinka `d`.
pub fn nacitaj_z(d: &std::path::Path) -> Result<Option<Hodnoty>, String> {
    #[cfg(windows)]
    {
        let s = match std::fs::read(d.join(SUBOR)) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{SUBOR}: {:?}", e.kind())),
        };
        let t = crate::windows::dpapi_rozsifruj(blok(&s)?)
            .map_err(|e| format!("DPAPI (iný používateľ alebo PC?): {e}"))?;
        Ok(Some(z_textu(&String::from_utf8_lossy(&t))))
    }
    #[cfg(not(windows))]
    {
        let _ = d;
        Ok(None)
    }
}

/// **Zabudne** zapamätané nastavenia (zmaže súbor). `Ok(false)` = nebolo čo.
pub fn zmaz() -> Result<bool, String> {
    match priecinok() {
        Some(d) => zmaz_z(&d),
        None => Ok(false),
    }
}

/// [`zmaz`] v priečinku `d`.
pub fn zmaz_z(d: &std::path::Path) -> Result<bool, String> {
    // aj zvyšok rozpísaného súboru po výpadku (H188 d8)
    let _ = std::fs::remove_file(d.join(format!("{SUBOR}.tmp")));
    match std::fs::remove_file(d.join(SUBOR)) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{SUBOR}: {:?}", e.kind())),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Syntetické hodnoty (žiadne skutočné adresy ani tokeny).
    fn hodnoty() -> Hodnoty {
        let mut h = Hodnoty::default();
        h.nastav("s3_adresa", "192.0.2.10:8096");
        h.nastav("iptv_adresa", "http://192.0.2.20/zoznam.m3u");
        h.nastav("iptv_xmltv", "http://192.0.2.20/program.xml");
        h.nastav("tmdb", "SKUSOBNY-KLUC-0000");
        h.nastav("wifi", "SkusobnaSiet");
        h.nastav("wifi_heslo", "skusobneheslo");
        h.nastav("setric_druh", "cierna");
        h
    }

    #[test]
    fn h182_text_ulozenia_tam_a_spat_bez_neznamych() {
        let h = hodnoty();
        let t = text_ulozenia(&h).unwrap();
        let spat = z_textu(&t);
        for p in &POLIA {
            assert_eq!(spat.hodnota(p.id), h.hodnota(p.id), "{}", p.id);
        }
        assert!(z_textu("nezname=1\r\n# poznámka\r\ns3_adresa=\r\n").vyplnene().is_empty());
        let mut zle = Hodnoty::default();
        zle.nastav("tmdb", "a\nb");
        assert!(text_ulozenia(&zle).is_err());
        // Debug a mená polí nikdy nemajú hodnoty
        let d = format!("{h:?} {:?}", mena(&h));
        for v in ["192.0.2", "SKUSOBNY", "SkusobnaSiet", "skusobneheslo"] {
            assert!(!d.contains(v), "{d}");
        }
    }

    /// H201 (kontrola H203, d4): zapamätané staré `vianocny_vzhlad=` sa prevedie na `vzhlad_obdobia=`; nové pole
    /// má prednosť; neznáma stará hodnota sa vynechá.
    #[test]
    fn h201_stara_volba_vianoc_sa_prevedie() {
        let z = |t: &str| z_textu(t).hodnota("vzhlad_obdobia").map(str::to_string);
        assert_eq!(z("vianocny_vzhlad=vzdy\r\n").as_deref(), Some("vianoce"));
        assert_eq!(z("vianocny_vzhlad=Vždy\r\n").as_deref(), Some("vianoce"));
        assert_eq!(z("vianocny_vzhlad=nikdy\r\n").as_deref(), Some("bezny"));
        assert_eq!(z("vianocny_vzhlad=automaticky\r\n").as_deref(), Some("automaticky"));
        assert_eq!(z("vzhlad_obdobia=jar\r\nvianocny_vzhlad=vzdy\r\n").as_deref(), Some("jar"));
        assert_eq!(z("vianocny_vzhlad=vzdy\r\nvzhlad_obdobia=leto\r\n").as_deref(), Some("leto"));
        assert_eq!(z("vianocny_vzhlad=niekedy\r\n"), None);
        // na kartu ide už len nové pole
        let t = text_ulozenia(&z_textu("vianocny_vzhlad=nikdy\r\n")).unwrap();
        assert_eq!(t, "vzhlad_obdobia=bezny\r\n");
    }

    #[test]
    fn h182_obal_a_text_na_kartu() {
        assert_eq!(blok(&obal(b"xyz")), Ok(&b"xyz"[..]));
        assert!(blok(b"iny subor").is_err());
        assert!(blok(HLAVICKA).is_err(), "prázdny blok");
        let t = text_na_kartu(&hodnoty()).unwrap().unwrap();
        assert!(
            t.contains("s3_adresa=192.0.2.10:8096\r\n")
                && t.contains("iptv_xmltv=http://192.0.2.20/program.xml")
        );
        assert!(
            t.contains("\r\nwifi=\r\nwifi_heslo=\r\n"),
            "Wi-Fi ide do SKLENIK.TXT, nie do API-TOKENY.TXT"
        );
        assert!(!t.contains("SkusobnaSiet") && !t.contains("skusobneheslo"));
        assert_eq!(text_na_kartu(&Hodnoty::default()), Ok(None));
        assert_eq!(parovanie_s3(), None, "párovanie S3 zo Zapisovača zatiaľ nie (otázka vlastníkovi)");
    }

    #[cfg(not(windows))]
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h182_mimo_windows_sa_nic_neuklada() {
        let d = std::env::temp_dir().join(format!("h182-pc-{}", std::process::id()));
        assert!(uloz_do(&d, &hodnoty()).unwrap_err().contains("len vo Windows"));
        assert_eq!(nacitaj_z(&d), Ok(None));
        assert_eq!(zmaz_z(&d), Ok(false));
        assert!(!d.exists(), "nič sa nevytvorilo");
    }

    /// DPAPI: zašifrované tam a späť, poškodený blok sa nerozšifruje, v súbore nie je otvorený text (CI Windows).
    #[cfg(windows)]
    #[test]
    fn h182_dpapi_tam_a_spat() {
        let t = text_ulozenia(&hodnoty()).unwrap();
        let b = crate::windows::dpapi_zasifruj(t.as_bytes()).unwrap();
        assert!(!b.windows(12).any(|w| w == b"SkusobnaSiet"), "otvorený text v bloku");
        assert_eq!(crate::windows::dpapi_rozsifruj(&b).unwrap(), t.as_bytes());
        let mut zle = b.clone();
        let i = zle.len() / 2;
        zle[i] ^= 1;
        assert!(crate::windows::dpapi_rozsifruj(&zle).is_err());
        // celý súbor v dočasnom priečinku
        let d = std::env::temp_dir().join(format!("h182-dpapi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(nacitaj_z(&d), Ok(None));
        assert_eq!(uloz_do(&d, &hodnoty()).unwrap(), hodnoty().vyplnene());
        let s = std::fs::read(d.join(SUBOR)).unwrap();
        assert!(s.starts_with(HLAVICKA) && !String::from_utf8_lossy(&s).contains("192.0.2"));
        assert_eq!(nacitaj_z(&d).unwrap().unwrap().vyplnene(), hodnoty().vyplnene());
        assert_eq!(zmaz_z(&d), Ok(true));
        assert_eq!(zmaz_z(&d), Ok(false));
        let _ = std::fs::remove_dir_all(&d);
    }
}

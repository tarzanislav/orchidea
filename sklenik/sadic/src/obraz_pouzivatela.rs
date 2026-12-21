//! **H340 (vlákno A, 21. 12. 2026) – „Pripraviť obraz pre používateľa“** (vlastník: kľúč pre rodinu kamaráta – X96
//! Max Plus, štart z USB kľúča, bez techniky v domácnosti). Zapisovač z vybraného obrazu ORCHIDEA OS (`.img` alebo
//! ZIP) vyrobí **nový súbor** `…-pouzivatel.img` vedľa pôvodného ([`ciel_pre`]); pôvodný obraz sa nemení.
//!
//! Do 1. oddielu FAT32 **vnútri súboru** (začiatok oddielu z tabuľky MBR, zápis vlastným kódom KORENÍ
//! [`oddiel::zapis_do_korena`] – fatgen103, obe tabuľky FAT, FSInfo, kontrola čítaním):
//!
//! | súbor | obsah | kto ho použije |
//! |---|---|---|
//! | `SKLENIK.TXT` | riadok `rezim=pouzivatel` (bez `zberac=`) – [`sklenik_karta::REZIM_POUZIVATEL`] | KLÍČ: bez zberača, meraní, aktualizácií a S2, Hýfa len sleduje, predvolené časy šetriča |
//! | `API-TOKENY.TXT` | IPTV (Xtream Codes alebo M3U – polia karty Setup H69/H79) a adresa servera S3 | KLÍČ pri štarte (ako zo Zapisovača H182) |
//! | [`SUBOR_DOMOVA`] | meno a ikona dlaždice S3 z `_domov\S3` (H165) – **len S3**, S2 nikdy | Zapisovač pri zápise obrazu (na 2. oddiel, ako `_domov` vedľa programu) |
//!
//! - **Obec pre počasie** do obrazu nejde – kamarát ju zadá pri zápise kľúča (pole H339, nepovinné); Zapisovač pri
//!   zápise takého obrazu `rezim=pouzivatel` prenesie (`vykonaj_s`) a API-TOKENY.TXT z obrazu doplní, nie prepíše
//!   ([`zluc_tokeny`]).
//! - **Súkromie:** v obraze je heslo IPTV – je to **súkromný súbor** (okno to povie pred prípravou). Hodnoty nikdy
//!   do výstupu, denníka ani `Debug` – len mená sekcií.
//! - Výsledok sa píše najprv do `….img.cast` a až po kontrole sa premenuje; pri chybe ostane `.cast` (nič sa nemaže –
//!   priečinok meraní).

use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use sklenik_korene::{domov as kd, oddiel};

use crate::nastavenie_krabicky::{self as nk, Hodnoty};

/// Balík `_domov` (len S3) v koreni 1. oddielu obrazu u používateľa (meno 8.3 – prečíta ho `sklenik_karta::citaj_subor`).
pub const SUBOR_DOMOVA: &str = "DOMOVS3.BAL";
/// Prípona nového obrazu.
pub const PRIPONA: &str = "-pouzivatel.img";

/// Výsledok prípravy (bez hodnôt): cesta nového obrazu a riadky do okna.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pripravene {
    pub obraz: PathBuf,
    pub riadky: Vec<String>,
}

/// `C:\…\ORCHIDEA 20-12.img` → `C:\…\ORCHIDEA 20-12-pouzivatel.img` (ZIP rovnako; vedľa pôvodného).
pub fn ciel_pre(zdroj: &Path) -> PathBuf {
    let meno = zdroj.file_stem().map_or_else(|| "orchidea".into(), |m| m.to_string_lossy().into_owned());
    let meno = meno.strip_suffix("-pouzivatel").unwrap_or(&meno).to_string();
    zdroj.with_file_name(format!("{meno}{PRIPONA}"))
}

/// Balík len so S3 (S2 v obraze u používateľa nikdy).
pub fn len_s3(b: &kd::Balik) -> kd::Balik {
    kd::Balik { s2: kd::Polozka::default(), s3: b.s3.clone() }
}

/// **Text `SKLENIK.TXT` obrazu u používateľa:** pôvodný bez riadkov `zberac=` a `rezim=`, na konci poznámka
/// a `rezim=pouzivatel`.
pub fn text_nastavenia(povodny: &str) -> String {
    let mut t: String = povodny
        .lines()
        .filter(|r| {
            let k = r.trim().split('=').next().unwrap_or("").trim();
            k != "zberac" && k != "rezim"
        })
        .map(|r| format!("{r}\n"))
        .collect();
    t += &format!("# obraz u používateľa (H340)\nrezim={}\n", sklenik_karta::REZIM_POUZIVATEL);
    t
}

/// **API-TOKENY.TXT z obrazu + nové hodnoty z okna:** riadky `id=hodnota` z obrazu (len známe polia karty Setup),
/// nad nimi vyplnené hodnoty `h`. Kamarát pri zápise kľúča zadá napr. len adresu S3 – IPTV z obrazu ostane.
pub fn zluc_tokeny(z_obrazu: &str, h: &Hodnoty) -> Hodnoty {
    let mut v = Hodnoty::default();
    for r in z_obrazu.lines() {
        let r = r.trim().trim_start_matches('\u{feff}');
        if r.starts_with('#') {
            continue;
        }
        let Some((k, hod)) = r.split_once('=') else { continue };
        if let Some(p) = nk::POLIA.iter().find(|p| p.id == k.trim())
            && !hod.trim().is_empty()
        {
            v.nastav(p.id, hod.trim());
        }
    }
    for p in &nk::POLIA {
        if let Some(x) = h.hodnota(p.id) {
            v.nastav(p.id, x);
        }
    }
    v
}

/// **Balík `_domov` z obrazu u používateľa** ([`SUBOR_DOMOVA`]) – Zapisovač ho pri zápise použije, keď vedľa neho nie
/// je priečinok `_domov` ani `domov`. Bez súboru alebo neplatný → `None`.
pub fn domov_z_obrazu<R: Read + Seek>(f: &mut R) -> Option<crate::domov_karta::DomovZPc> {
    let d = sklenik_karta::citaj_subor(f, SUBOR_DOMOVA).ok()?;
    let b = len_s3(&kd::Balik::z_bajtov(&d).ok()?);
    Some(crate::domov_karta::DomovZPc {
        odtlacok: b.odtlacok(),
        popis_balika: format!("{} (z obrazu u používateľa)", b.popis()),
        balik: b,
    })
}

/// **Zápis obrazu (`vykonaj_s`):** obraz u používateľa (`rezim=pouzivatel` v jeho SKLENIK.TXT) ostane obrazom
/// u používateľa aj po prepísaní SKLENIK.TXT z okna – a bez kľúča domácnosti pre zberač ([`sklenik_karta::Nastavenie::text`]).
pub fn prenes_rezim(n: &mut sklenik_karta::Nastavenie, text_obrazu: Option<&str>) {
    if text_obrazu.is_some_and(sklenik_karta::rezim_pouzivatela_v_texte) {
        n.pouzivatel = true;
    }
}

/// Začiatok 1. oddielu (bajty) podľa tabuľky MBR.
fn zaciatok_prveho<R: Read + Seek>(f: &mut R) -> Result<u64, String> {
    let mbr = oddiel::citaj_sektor(f, 0).map_err(|e| format!("obraz sa nedá prečítať ({:?})", e.kind()))?;
    let z = oddiel::zaznamy(&mbr).ok_or("obraz nemá tabuľku oddielov (MBR)")?;
    if !matches!(z[0].typ, 0x0B | 0x0C) || z[0].zaciatok == 0 {
        return Err("1. oddiel obrazu nie je FAT32".into());
    }
    Ok(u64::from(z[0].zaciatok) * oddiel::SEKTOR)
}

/// **Pripraví obraz u používateľa** `ciel` zo `zdroj` (`.img` alebo ZIP): `setup` = hodnoty karty Setup (IPTV …),
/// `adresa_s3` = pole okna (prázdne = z karty Setup alebo nič), `domov` = balík `_domov` vedľa Zapisovača. Chyba je
/// text bez hodnôt.
pub fn priprav(
    zdroj: &Path,
    ciel: &Path,
    setup: &Hodnoty,
    adresa_s3: &str,
    domov: Option<&crate::domov_karta::DomovZPc>,
    unix_s: i64,
) -> Result<Pripravene, String> {
    // 1. hodnoty – tvar sa overí skôr, než sa čokoľvek kopíruje
    let h = nk::bez_wifi(&crate::kluc_pouzivatela::hodnoty_kluca(setup, adresa_s3, None)?);
    let tokeny = nk::text_tokenov(&h)?;
    if ciel == zdroj {
        return Err("nový obraz musí mať iné meno ako pôvodný".into());
    }
    // 2. kópia (ZIP sa rozbalí do dočasného súboru)
    let (cesta, docasny) =
        crate::zip::priprav_obraz(zdroj).map_err(|e| format!("obraz sa nedá otvoriť ({:?})", e.kind()))?;
    let cast = PathBuf::from(format!("{}.cast", ciel.display()));
    let kopia = std::fs::copy(&cesta, &cast);
    if docasny {
        let _ = std::fs::remove_file(&cesta);
    }
    kopia.map_err(|e| format!("kópia obrazu zlyhala ({:?})", e.kind()))?;
    let mut f = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&cast)
        .map_err(|e| format!("nový obraz sa nedá otvoriť ({:?})", e.kind()))?;
    let riadky = uprav(&mut f, tokeny.as_deref(), domov, unix_s)?;
    f.sync_all().map_err(|e| format!("zápis obrazu ({:?})", e.kind()))?;
    drop(f);
    std::fs::rename(&cast, ciel).map_err(|e| format!("premenovanie obrazu ({:?})", e.kind()))?;
    Ok(Pripravene { obraz: ciel.to_path_buf(), riadky })
}

/// Úprava otvoreného obrazu (súbor alebo pamäť v skúškach): SKLENIK.TXT, API-TOKENY.TXT, balík `_domov`; potom
/// kontrola čítaním. Vráti riadky bez hodnôt.
pub fn uprav<F: Read + Write + Seek>(
    f: &mut F,
    tokeny: Option<&str>,
    domov: Option<&crate::domov_karta::DomovZPc>,
    unix_s: i64,
) -> Result<Vec<String>, String> {
    let mut riadky = Vec::new();
    let povodny =
        sklenik_karta::citaj_nastavenie(f).map_err(|e| format!("nie je to obraz ORCHIDEA OS: {e}"))?;
    // SKLENIK.TXT má v obraze pevnú veľkosť (4 KB) – keď sa doň pôvodný text s riadkom nezmestí, šablóna Zapisovača
    let mut zaplaty = sklenik_karta::zaplaty_nastavenia(f, &text_nastavenia(&povodny));
    if zaplaty.is_err() {
        let n = sklenik_karta::Nastavenie { pouzivatel: true, ..Default::default() };
        zaplaty = sklenik_karta::zaplaty_nastavenia(f, &n.text());
    }
    for z in zaplaty? {
        f.seek(SeekFrom::Start(z.posun)).and_then(|_| f.write_all(&z.data)).map_err(|e| e.to_string())?;
    }
    riadky.push("SKLENIK.TXT: rezim=pouzivatel (bez zberača a meraní, aktualizácie z podpísaného kanála H350, bez S2)".into());
    let zaklad = zaciatok_prveho(f)?;
    if let Some(t) = tokeny {
        oddiel::zapis_do_korena(f, zaklad, nk::SUBOR_TOKENOV, Some(t.as_bytes()), unix_s)?;
        riadky.push(format!("{}: zapísané, skontrolované čítaním", nk::SUBOR_TOKENOV));
    } else {
        riadky.push(format!("{}: nič vyplnené – nezapísané", nk::SUBOR_TOKENOV));
    }
    match domov.map(|d| len_s3(&d.balik)).filter(|b| !b.prazdny()) {
        Some(b) => {
            oddiel::zapis_do_korena(f, zaklad, SUBOR_DOMOVA, Some(&b.do_bajtov()), unix_s)?;
            riadky.push(format!("meno a ikona S3: {} · odtlačok {}", b.popis(), kd::kratky(&b.odtlacok())));
        }
        None => riadky.push(crate::domov_karta::bez_priecinka()),
    }
    // kontrola: režim, balík a dĺžka skráteného obrazu (A19 – nový klaster môže byť za koncom súboru)
    let t = sklenik_karta::citaj_nastavenie(f).map_err(|e| format!("kontrola: {e}"))?;
    if !sklenik_karta::rezim_pouzivatela_v_texte(&t) {
        return Err("kontrola: v SKLENIK.TXT chýba rezim=pouzivatel".into());
    }
    let r = sklenik_karta::rozmery(f).map_err(|e| format!("kontrola: {e}"))?;
    let dlzka = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    if dlzka < r.dlzka_skrateneho() {
        // doplnenie nulami po zarovnaný koniec použitej časti (ako obraz z CI)
        f.seek(SeekFrom::Start(r.dlzka_skrateneho() - 1))
            .and_then(|_| f.write_all(&[0]))
            .map_err(|e| e.to_string())?;
    }
    Ok(riadky)
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::fs::File;
    use std::io::Cursor;

    /// Je súbor obraz u používateľa?
    fn je_obraz_pouzivatela(cesta: &Path) -> bool {
        File::open(cesta)
            .ok()
            .and_then(|mut f| sklenik_karta::citaj_nastavenie(&mut f).ok())
            .is_some_and(|t| sklenik_karta::rezim_pouzivatela_v_texte(&t))
    }

    fn hodnoty(p: &[(&'static str, &str)]) -> Hodnoty {
        let mut h = Hodnoty::default();
        for (k, v) in p {
            h.nastav(k, v);
        }
        h
    }

    #[test]
    fn h340_meno_noveho_obrazu() {
        assert_eq!(
            ciel_pre(Path::new("/x/ORCHIDEA 20-12 bez S2.img")),
            Path::new("/x/ORCHIDEA 20-12 bez S2-pouzivatel.img")
        );
        assert_eq!(ciel_pre(Path::new("karta.zip")), Path::new("karta-pouzivatel.img"));
        assert_eq!(ciel_pre(Path::new("a-pouzivatel.img")), Path::new("a-pouzivatel.img"));
    }

    #[test]
    fn h340_text_nastavenia_bez_zberaca() {
        let t = text_nastavenia("# x\nmeno=a\nzberac=00ff\nrezim=vlastnik\n");
        assert!(!t.contains("zberac=") && !t.contains("rezim=vlastnik") && t.contains("meno=a"));
        assert!(sklenik_karta::rezim_pouzivatela_v_texte(&t));
    }

    /// IPTV z obrazu ostane, keď kamarát pri zápise zadá len adresu S3; neznáme riadky sa zahodia.
    #[test]
    fn h340_zluc_tokeny_z_obrazu() {
        let obraz = "# poznámka\r\niptv_adresa=http://iptv.example:8080\r\niptv_meno=meno\r\niptv_heslo=heslo\r\n\
                     s3_adresa=http://stary.example:1\r\nneznamy=x\r\ntmdb=\r\n";
        let h = zluc_tokeny(obraz, &hodnoty(&[("s3_adresa", "http://novy.example:8096")]));
        assert_eq!(h.hodnota("iptv_adresa"), Some("http://iptv.example:8080"));
        assert_eq!(h.hodnota("iptv_heslo"), Some("heslo"));
        assert_eq!(h.hodnota("s3_adresa"), Some("http://novy.example:8096"));
        assert_eq!(h.hodnota("tmdb"), None);
        assert!(!format!("{h:?}").contains("example"), "Debug bez hodnôt");
    }

    /// Celá úprava na skúšobnom obraze (FAT32 v pamäti): rezim v SKLENIK.TXT, API-TOKENY.TXT s IPTV a S3, balík len so
    /// S3; Zapisovač ho z obrazu prečíta späť.
    #[test]
    fn h340_uprav_obraz() {
        let mut f = Cursor::new(sklenik_karta::skusobny_obraz(80));
        let povodne = sklenik_karta::citaj_nastavenie(&mut f).unwrap();
        let mut b = kd::Balik::default();
        b.s2.text = Some("meno=Druha\n".into());
        b.s3.text = Some("meno=Server domácnosti\n".into());
        let d =
            crate::domov_karta::DomovZPc { odtlacok: b.odtlacok(), popis_balika: String::new(), balik: b };
        let h = crate::kluc_pouzivatela::hodnoty_kluca(
            &hodnoty(&[("iptv_adresa", "http://iptv.example:8080"), ("iptv_meno", "m"), ("iptv_heslo", "h")]),
            "server.example:8096",
            None,
        )
        .unwrap();
        let t = nk::text_tokenov(&h).unwrap().unwrap();
        let r = uprav(&mut f, Some(&t), Some(&d), 1_797_000_000).unwrap();
        assert_eq!(r.len(), 3, "{r:?}");
        assert!(r.iter().all(|r| !r.contains("iptv.example") && !r.contains("Server domácnosti")));
        let nove = sklenik_karta::citaj_nastavenie(&mut f).unwrap();
        assert!(sklenik_karta::rezim_pouzivatela_v_texte(&nove));
        assert!(nove.starts_with(povodne.lines().next().unwrap()));
        let z = sklenik_karta::NastavenieZariadenia::z_textu(&nove).0;
        assert!(z.pouzivatel && z.zberac.is_none());
        // balík len so S3
        let d2 = domov_z_obrazu(&mut f).expect("balík v obraze");
        assert_eq!(d2.balik.s3.meno().as_deref(), Some("Server domácnosti"));
        assert_eq!(d2.balik.s2, kd::Polozka::default());
        // API-TOKENY.TXT (dlhé meno – krátke API-TO~1.TXT)
        let tok = sklenik_karta::citaj_subor(&mut f, "API-TO~1.TXT").unwrap();
        let tok = String::from_utf8(tok).unwrap();
        assert!(
            tok.contains("iptv_adresa=http://iptv.example:8080")
                && tok.contains("s3_adresa=http://server.example:8096")
        );
        // druhá úprava toho istého obrazu – nič sa nezdvojí
        uprav(&mut f, Some(&t), Some(&d), 1_797_000_000).unwrap();
        let nove2 = sklenik_karta::citaj_nastavenie(&mut f).unwrap();
        assert_eq!(nove2.matches("rezim=").count(), 1);
        // bez hodnôt a bez _domov – len režim
        let mut g = Cursor::new(sklenik_karta::skusobny_obraz(80));
        let r = uprav(&mut g, None, None, 0).unwrap();
        assert!(r[1].contains("nezapísané"), "{r:?}");
        assert!(domov_z_obrazu(&mut g).is_none());
    }

    /// Zápis obrazu u používateľa s menom a jazykom z okna kamaráta: režim ostane, kľúč zberača nie.
    #[test]
    fn h340_zapis_prenesie_rezim() {
        let mut f = Cursor::new(sklenik_karta::skusobny_obraz(80));
        uprav(&mut f, None, None, 0).unwrap();
        let t = sklenik_karta::citaj_nastavenie(&mut f).unwrap();
        let mut n =
            sklenik_karta::Nastavenie::z_argumentov(["meno=obyvacka", "jazyk=sk"].into_iter()).unwrap();
        n.zberac = Some([1; 32]);
        prenes_rezim(&mut n, Some(&t));
        let z = sklenik_karta::NastavenieZariadenia::z_textu(&n.text()).0;
        assert!(z.pouzivatel && z.zberac.is_none() && z.meno.as_deref() == Some("obyvacka"));
        // obraz vlastníka – nič sa nemení
        let mut n = sklenik_karta::Nastavenie::default();
        prenes_rezim(&mut n, Some("meno=a\n"));
        assert!(!n.pouzivatel);
    }

    /// Súbor: nový obraz vedľa pôvodného, pôvodný sa nemení; chybná adresa S3 → nič nevznikne.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h340_priprav_subor() {
        let d = std::env::temp_dir().join(format!("sadic-h340-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let zdroj = d.join("orchidea.img");
        let obsah = sklenik_karta::skusobny_obraz(80);
        std::fs::write(&zdroj, &obsah).unwrap();
        let ciel = ciel_pre(&zdroj);
        let iptv = hodnoty(&[("iptv_adresa", "http://iptv.example/zoznam.m3u")]);
        assert!(priprav(&zdroj, &ciel, &iptv, "ftp://zle", None, 0).is_err());
        assert!(!ciel.exists());
        let p = priprav(&zdroj, &ciel, &iptv, "", None, 0).unwrap();
        assert_eq!(p.obraz, ciel);
        assert!(je_obraz_pouzivatela(&ciel) && !je_obraz_pouzivatela(&zdroj));
        assert_eq!(std::fs::read(&zdroj).unwrap(), obsah, "pôvodný obraz sa nemení");
        assert!(priprav(&ciel, &ciel, &iptv, "", None, 0).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}

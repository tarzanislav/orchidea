//! **H477 (A, 27. 12. 2026) – „Nahlásiť problém“: fotka z mobilu, uloženie na kľúč a doručenie zberaču vlastníka.**
//!
//! - **Proces Domova** (obrazovka `orchidea_tv::nahlasit_problem`, relácia `tv_obrazovka/nahlasit.rs`): fotku z mobilu
//!   ([`spracuj_fotku`] – len JPEG/PNG do 10 MB) dekóduje vlastnými dekodérmi, natočí podľa Exif, **zmenší na
//!   krabičke** (najviac 1280 bodov, JPEG do 400 kB) a urobí náhľad pre TV. Fotka je len v pamäti, kým človek
//!   nestlačí Odoslať – potom ju [`uloz_na_kluc`] zapíše **len do priečinka hlásenia** na 2. oddiele kľúča
//!   (`ORCHIDEA/HLASENIA/PROBLEMY/P<čas>.TXT` a `.JPG`) a pošle správcovi systému riadok [`RIADOK_NOVE`].
//! - **Správca systému (PID 1)** ([`dorucit_na_pozadi`], vlastné vlákno s nízkou prioritou, beží len po novom
//!   hlásení): k hláseniu pridá **technický výťah z čiernej skrinky** ([`vytah`] – riadky prečistené filtrom
//!   súkromia `cierna_skrinka::cisti`: bez titulov, adries, mien staníc a relácií) a doručí ho:
//!   1. **domáca sieť** – zberaču vlastníka šifrovane kľúčom domácnosti (rámec R247, `sklenik_korene::problem`);
//!   2. inak **kanál hlásení H360** – len so súhlasom s hláseniami chýb na krabičke (text + fotka po častiach, menšia);
//!   3. inak ostane na kľúči (ďalší pokus pri ďalšom hlásení).
//!
//!   Doručené hlásenie sa z kľúča zmaže (je u vlastníka). **Do denníka len štruktúra** (kategória, dĺžka textu,
//!   veľkosť fotky, cesta doručenia) – nikdy text ani fotka. Fotky a texty nikdy na GitHub ani do dokumentov.

use orchidea_formaty::{self as f, Format};
use sklenik_korene::problem::{self as pr, Hlasenie};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Riadok Domova pre správcu systému: na kľúči je nové hlásenie problému.
pub const RIADOK_NOVE: &str = "PROBLEM_NOVE";
/// Najdlhšia strana zmenšenej fotky (body).
pub const STRANA_FOTKY: usize = 1280;
/// Najdlhšia strana náhľadu na TV (body).
pub const STRANA_NAHLADU: usize = 480;
/// Najviac hlásení v jednom kole doručenia.
const NAJVIAC_V_KOLE: usize = 16;
/// **H482 (audit Fable):** najviac neodoslaných hlásení na kľúči – pri novom sa najstaršie nad počet zmažú (len
/// v priečinku hlásení `ORCHIDEA/HLASENIA/PROBLEMY`, nikdy inde – napr. `ZBER_MERANI`).
pub const NAJVIAC_NA_KLUCI: usize = 20;
/// **H482 (audit Fable):** PNG z mobilu najviac toľko bodov (PNG sa nedá zmenšiť pri dekódovaní ako JPEG v DCT –
/// 64 Mpx by bolo stovky MB v pamäti krabičky).
pub const NAJVIAC_PNG_BODOV: usize = 16 << 20;

/// Zmenšená fotka z mobilu: JPEG do hlásenia a náhľad pre TV.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fotka {
    pub jpeg: Vec<u8>,
    /// body 0xRRGGBB náhľadu
    pub nahlad: Vec<u32>,
    pub w: usize,
    pub h: usize,
}

fn limity() -> f::Limity {
    // fotka z mobilu: najviac 64 Mpx, 512 MiB rozbalených vzoriek (dekóduje sa so zmenšením v DCT)
    f::Limity { pixelov: 1 << 26, bajtov: 512 << 20, metadat: 8 << 20 }
}

/// RGB bez alfy (alfa zložená na čiernu) – pre kóder JPEG.
fn na_rgb(o: &f::Obraz) -> Option<f::Obraz> {
    let p = crate::plagaty::na_body(o)?;
    let v: Vec<u8> = p.body.iter().flat_map(|b| [(b >> 16) as u8, (b >> 8) as u8, *b as u8]).collect();
    f::Obraz::novy(p.w, p.h, f::obraz::Model::Rgb, false, f::obraz::Vzorky::U8(v)).ok()
}

/// Zmenší obraz na najviac `strana` bodov dlhšej strany (menší ostane).
fn zmensi_na(o: &f::Obraz, strana: usize) -> Option<f::Obraz> {
    let (w, h) = f::zmensenie::rozmer_do(o.sirka, o.vyska, strana);
    if (w, h) == (o.sirka, o.vyska) { Some(o.clone()) } else { f::zmensenie::zmensi(o, w, h).ok() }
}

/// JPEG najviac `najviac_b` bajtov: kvalita 80 → 65 → 50, potom menší rozmer (1280 → 960 → 720 → 480).
pub fn jpeg_do(o: &f::Obraz, najviac_b: usize) -> Option<Vec<u8>> {
    for strana in [STRANA_FOTKY, 960, 720, 480] {
        let z = zmensi_na(o, strana)?;
        for kvalita in [80u8, 65, 50] {
            let n = f::jpeg::NastavenieJpeg { kvalita, ..Default::default() };
            let d = f::jpeg::zapis(&z, &n).ok()?;
            if d.len() <= najviac_b {
                return Some(d);
            }
        }
    }
    None
}

/// **Fotka z mobilu → zmenšená fotka a náhľad.** Len JPEG alebo PNG do 10 MB; chyba = slovo pre denník.
pub fn spracuj_fotku(data: &[u8]) -> Result<Fotka, &'static str> {
    if data.len() > pr::NAJVIAC_FOTKA_Z_MOBILU_B {
        return Err("priveľká");
    }
    let o = match f::rozpoznaj(data) {
        Some(Format::Jpeg) => {
            let hl = f::jpeg::citaj_hlavicku(data).map_err(|_| "poškodená")?;
            // zmenšenie v DCT tak, aby ostalo aspoň STRANA_FOTKY bodov dlhšej strany
            let dlhsia = hl.sirka.max(hl.vyska);
            let mierka = [8usize, 4, 2, 1].into_iter().find(|m| dlhsia / m >= STRANA_FOTKY).unwrap_or(1);
            f::jpeg::citaj_zmensene(data, &limity(), mierka).map_err(|_| "poškodená")?
        }
        // H482: PNG najviac 16 Mpx
        Some(Format::Png) => {
            let l = f::Limity { pixelov: NAJVIAC_PNG_BODOV as u64, ..limity() };
            f::png::citaj(data, &l).map_err(|_| "priveľká alebo poškodená")?
        }
        _ => return Err("formát"),
    };
    let o = f::nahlad::na_zobrazenie(o).map_err(|_| "poškodená")?;
    let o = na_rgb(&o).ok_or("poškodená")?;
    let jpeg = jpeg_do(&o, pr::NAJVIAC_FOTKA_B).ok_or("kóder")?;
    let n = zmensi_na(&o, STRANA_NAHLADU).ok_or("kóder")?;
    let p = crate::plagaty::na_body(&n).ok_or("kóder")?;
    Ok(Fotka { jpeg, nahlad: p.body, w: p.w, h: p.h })
}

/// Menšia fotka pre kanál hlásení (každá časť je jedna správa relé) – najviac [`pr::NAJVIAC_FOTKA_RELE_B`].
pub fn mensia_pre_rele(jpeg: &[u8]) -> Option<Vec<u8>> {
    let o = f::jpeg::citaj(jpeg, &limity()).ok()?;
    let o = na_rgb(&o)?;
    jpeg_do(&o, pr::NAJVIAC_FOTKA_RELE_B)
}

/// Text súboru hlásenia na kľúči (bez výťahu – ten pridá správca systému pri doručení).
pub fn text_suboru(kategoria: &str, text: &str, cas: &str) -> String {
    let mut t = format!("kategoria={kategoria}\ncas={cas}\ntext:\n");
    for l in pr::ocisti_text(text).lines() {
        t.push_str("> ");
        t.push_str(l);
        t.push('\n');
    }
    t
}

/// Rozbor súboru hlásenia z kľúča: (kategória, text, čas).
pub fn z_textu_suboru(t: &str) -> (String, String, String) {
    let pole = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)).unwrap_or("").to_string();
    let text: Vec<&str> =
        t.lines().filter_map(|l| l.strip_prefix("> ").or_else(|| (l == ">").then_some(""))).collect();
    let kategoria = pole("kategoria=");
    let kategoria = if pr::je_kategoria(&kategoria) { kategoria } else { "ine".into() };
    (kategoria, text.join("\n"), pole("cas="))
}

/// Meno súboru hlásenia z času `RRRR-MM-DD hh:mm:ss` (FAT 8.3 nie je nutné – dlhé mená VFAT).
pub fn meno_suboru(cas: &str) -> String {
    let c: String = cas.chars().filter(char::is_ascii_digit).collect();
    format!("P{c}")
}

/// **Proces Domova:** uloží hlásenie (a fotku) do priečinka hlásení na 2. oddiele kľúča `koren` (`…/ORCHIDEA/…` je
/// pod ním). Vráti meno (bez prípony). Riadok [`RIADOK_NOVE`] pošle volajúci.
pub fn uloz_do(
    koren: &Path,
    kategoria: &str,
    text: &str,
    fotka: Option<&[u8]>,
    cas: &str,
) -> std::io::Result<String> {
    use std::io::Write;
    let d = koren.join(pr::PRIECINOK_KLUCA);
    std::fs::create_dir_all(&d)?;
    let zaklad = meno_suboru(cas);
    let mut meno = zaklad.clone();
    let mut n = 1;
    while d.join(format!("{meno}.TXT")).exists() {
        n += 1;
        meno = format!("{zaklad}-{n}");
    }
    if let Some(f) = fotka {
        let mut s = std::fs::File::create(d.join(format!("{meno}.JPG")))?;
        s.write_all(f)?;
        s.sync_all()?;
    }
    // text nakoniec – správca systému berie len hlásenia s textom (fotka je už celá)
    let docasny = d.join(format!("{meno}.TMP"));
    let mut s = std::fs::File::create(&docasny)?;
    s.write_all(text_suboru(kategoria, text, cas).as_bytes())?;
    s.sync_all()?;
    std::fs::rename(&docasny, d.join(format!("{meno}.TXT")))?;
    // H482: najviac NAJVIAC_NA_KLUCI neodoslaných – najstaršie preč (len tento priečinok)
    uprac_najstarsie(&d, NAJVIAC_NA_KLUCI);
    Ok(meno)
}

/// **H482:** v priečinku hlásení `d` nechá najviac `najviac` hlásení – najstaršie (aj ich fotky) zmaže. Maže len
/// súbory `P….TXT` a `P….JPG` v tomto priečinku.
pub fn uprac_najstarsie(d: &Path, najviac: usize) -> usize {
    let v = cakajuce(d);
    let navyse = v.len().saturating_sub(najviac);
    for m in &v[..navyse] {
        for p in ["JPG", "TXT"] {
            let _ = std::fs::remove_file(d.join(format!("{m}.{p}")));
        }
    }
    navyse
}

/// Čakajúce hlásenia v priečinku (mená bez prípony, najstaršie prvé).
pub fn cakajuce(d: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|m| m.strip_suffix(".TXT").map(str::to_string))
        .filter(|m| m.starts_with('P'))
        .collect();
    v.sort();
    v
}

/// **Technický výťah z čiernej skrinky** – krabička, verzia, linka, dnešné počítadlá a posledné dôležité riadky,
/// každý ešte raz cez filter súkromia (bez titulov, adries, mien staníc a relácií).
#[cfg(target_os = "linux")]
pub fn vytah() -> (Vec<String>, String, String) {
    let Some(s) = crate::cierna_skrinka::snimka() else {
        return (vec!["čierna skrinka nie je k dispozícii".into()], String::new(), String::new());
    };
    let mut r = vec![format!(
        "model={} phy={} linka_mbs={} kriticky_bod={}",
        s.model, s.phy, s.linka_mbs, s.kriticky_bod
    )];
    if let Some(d) = s.dni.back() {
        r.push(crate::cierna_skrinka::cisti(&d.riadok()));
    }
    let od = s.riadky.len().saturating_sub(pr::NAJVIAC_RIADKOV_VYTAHU - r.len());
    r.extend(s.riadky.iter().skip(od).map(|l| crate::cierna_skrinka::cisti(l)));
    (r, s.verzia.clone(), s.model.clone())
}

static BEZI: AtomicBool = AtomicBool::new(false);

/// Ako sa hlásenie doručilo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dorucenie {
    DomacaSiet,
    Rele,
}

/// **Správca systému:** doručí čakajúce hlásenia z kľúča vo vlastnom vlákne (jedno naraz; riadok [`RIADOK_NOVE`]
/// počas behu sa zoberie v tom istom kole).
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
pub fn dorucit_na_pozadi() {
    if BEZI.swap(true, Ordering::SeqCst) {
        return;
    }
    let r = std::thread::Builder::new().name("problem-hlasenia".into()).spawn(|| {
        let _ = crate::sys::nizka_priorita();
        kolo();
        BEZI.store(false, Ordering::SeqCst);
    });
    if r.is_err() {
        BEZI.store(false, Ordering::SeqCst);
    }
}

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
fn kolo() {
    let hlas = |t: &str| crate::linux::hlas(&format!("hlásenie problému (H477): {t}"));
    let Some(karta) = crate::pocasie_domova::karta() else {
        hlas("karta nejde – hlásenia ostávajú na kľúči");
        return;
    };
    // 1. načítať (karta je otvorená len chvíľu – zámok karty nesmie čakať na sieť)
    let nacitane: Vec<(String, String, Option<Vec<u8>>)> = match karta.0.otvor_na_datovom(pr::PRIECINOK_KLUCA)
    {
        Ok(o) => {
            let d = o.priecinok();
            cakajuce(d)
                .into_iter()
                .take(NAJVIAC_V_KOLE)
                .filter_map(|m| {
                    let t = std::fs::read_to_string(d.join(format!("{m}.TXT"))).ok()?;
                    let f = std::fs::read(d.join(format!("{m}.JPG"))).ok();
                    Some((m, t, f))
                })
                .collect()
        }
        Err(e) => {
            hlas(&format!("priečinok hlásení sa nedá otvoriť ({:?}) – ostávajú na kľúči", e.kind()));
            return;
        }
    };
    // 2. doručiť
    let mut dorucene = Vec::new();
    for (meno, t, fotka) in nacitane {
        let (kategoria, text, cas) = z_textu_suboru(&t);
        let (vytah, verzia, model) = vytah();
        let h = Hlasenie { kategoria, text, vytah, fotka, verzia, krabicka: model };
        match dorucit(&h, &cas) {
            Ok(cesta) => {
                hlas(&format!(
                    "{} – doručené {}",
                    h.riadok_dennika(),
                    match cesta {
                        Dorucenie::DomacaSiet => "zberaču v domácej sieti",
                        Dorucenie::Rele => "do fronty šifrovaného kanála hlásení",
                    }
                ));
                dorucene.push(meno);
            }
            Err(e) => {
                hlas(&format!("{} – ostáva na kľúči ({e})", h.riadok_dennika()));
                break;
            }
        }
    }
    // 3. doručené z kľúča preč (sú u vlastníka)
    if !dorucene.is_empty()
        && let Ok(o) = karta.0.otvor_na_datovom(pr::PRIECINOK_KLUCA)
    {
        for m in dorucene {
            for p in ["TXT", "JPG"] {
                let _ = std::fs::remove_file(o.priecinok().join(format!("{m}.{p}")));
            }
        }
    }
}

/// Doručenie jedného hlásenia: domáca sieť, inak kanál hlásení (so súhlasom), inak chyba (ostane na kľúči).
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
fn dorucit(h: &Hlasenie, cas: &str) -> Result<Dorucenie, String> {
    let mut chyby = Vec::new();
    if crate::zber::kluc_domacnosti().is_some() {
        let text = h.text_hlasenia();
        let mut obsah = text.clone().into_bytes();
        obsah.extend_from_slice(h.fotka.as_deref().unwrap_or(&[]));
        let s = crate::zber::identita_spravy()
            .s("ziadost", pr::ZIADOST)
            .s("text_b", &text.len().to_string())
            .s("cas_hlasenia", cas)
            .s_obsahom(obsah);
        match crate::zber::poziadaj(s) {
            Ok(_) => return Ok(Dorucenie::DomacaSiet),
            Err(e) => chyby.push(format!("zberač: {e}")),
        }
    }
    let mensia = h.fotka.as_deref().and_then(mensia_pre_rele);
    if crate::hlasenia_von::zarad_problem(h, mensia) {
        return Ok(Dorucenie::Rele);
    }
    chyby.push("kanál hlásení vypnutý alebo bez súhlasu".into());
    Err(chyby.join("; "))
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI – súbory v dočasnom priečinku")]
    fn h477_subor_hlasenia_tam_a_spat() {
        let t = text_suboru("zvuk", "Riadok 1\n\nRiadok 3", "2026-12-27 10:11:12");
        assert_eq!(
            z_textu_suboru(&t),
            ("zvuk".into(), "Riadok 1\n\nRiadok 3".into(), "2026-12-27 10:11:12".into())
        );
        assert_eq!(z_textu_suboru("kategoria=zle\n").0, "ine");
        assert_eq!(meno_suboru("2026-12-27 10:11:12"), "P20261227101112");
        let d =
            (if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() })
                .join(format!("klic-h477-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let a = uloz_do(&d, "obraz", "x", Some(b"jpg"), "2026-12-27 10:11:12").unwrap();
        let b = uloz_do(&d, "obraz", "y", None, "2026-12-27 10:11:12").unwrap();
        assert_eq!((a.as_str(), b.as_str()), ("P20261227101112", "P20261227101112-2"));
        let p = d.join(pr::PRIECINOK_KLUCA);
        assert_eq!(cakajuce(&p), [a.clone(), b]);
        assert_eq!(std::fs::read(p.join(format!("{a}.JPG"))).unwrap(), b"jpg");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H482:** neodoslaných hlásení na kľúči najviac 20 – najstaršie (aj fotky) preč, iné súbory ostanú.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI – súbory v dočasnom priečinku")]
    fn h482_najviac_hlaseni_na_kluci() {
        let koren =
            (if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() })
                .join(format!("h482-hlasenia-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&koren);
        for i in 0..23u32 {
            let cas = format!("2026-12-27 10:{:02}:{:02}", i / 60, i % 60);
            uloz_do(&koren, "obraz", "text", (i % 2 == 0).then_some(&b"JPEG"[..]), &cas).unwrap();
        }
        let d = koren.join(pr::PRIECINOK_KLUCA);
        std::fs::write(d.join("INE.TXT"), "x").unwrap();
        let v = cakajuce(&d);
        assert_eq!(v.len(), NAJVIAC_NA_KLUCI);
        assert_eq!(v[0], meno_suboru("2026-12-27 10:00:03"), "tri najstaršie preč");
        assert!(!d.join(format!("{}.JPG", meno_suboru("2026-12-27 10:00:02"))).exists(), "aj fotka");
        assert!(d.join("INE.TXT").exists(), "iné súbory ostanú");
        assert_eq!(uprac_najstarsie(&d, NAJVIAC_NA_KLUCI), 0);
        let _ = std::fs::remove_dir_all(&koren);
    }

    /// **H482:** PNG z mobilu najviac 16 Mpx – väčšie sa odmietne podľa hlavičky (nič sa nedekóduje).
    #[test]
    fn h482_png_najviac_16_mpx() {
        fn crc(d: &[u8]) -> u32 {
            let mut c = !0u32;
            for &b in d {
                c ^= u32::from(b);
                for _ in 0..8 {
                    c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
                }
            }
            !c
        }
        let maly =
            f::Obraz::novy(8, 8, f::obraz::Model::Rgb, false, f::obraz::Vzorky::U8(vec![90; 8 * 8 * 3]))
                .unwrap();
        let mut png = f::png::zapis(&maly, &f::png::NastaveniePng::default()).unwrap();
        assert!(spracuj_fotku(&png).is_ok(), "malé PNG prejde");
        // IHDR: 5000 × 4000 = 20 Mpx (údaje IHDR od bajtu 16, CRC za nimi)
        png[16..20].copy_from_slice(&5000u32.to_be_bytes());
        png[20..24].copy_from_slice(&4000u32.to_be_bytes());
        let c = crc(&png[12..29]);
        png[29..33].copy_from_slice(&c.to_be_bytes());
        assert_eq!(f::png::citaj_hlavicku(&png).unwrap().sirka, 5000);
        assert!(spracuj_fotku(&png).is_err(), "20 Mpx PNG sa odmietne");
        // odmietne ho limit podľa hlavičky (pri 64 Mpx by sa dekódovalo – tu len poškodené údaje)
        let l16 = f::Limity { pixelov: NAJVIAC_PNG_BODOV as u64, ..limity() };
        let e16 = format!("{:?}", f::png::citaj(&png, &l16).unwrap_err());
        let e64 = format!("{:?}", f::png::citaj(&png, &limity()).unwrap_err());
        assert!(e16.starts_with("Limit"), "{e16}");
        assert!(!e64.starts_with("Limit"), "{e64}");
    }

    #[test]
    fn h477_fotka_len_jpeg_a_png_zmensena() {
        // PNG 2000 × 1000 → JPEG najviac 1280 bodov, náhľad 480
        let v: Vec<u8> = (0..2000 * 1000).flat_map(|i| [(i % 251) as u8, (i % 7) as u8 * 30, 90]).collect();
        let o = f::Obraz::novy(2000, 1000, f::obraz::Model::Rgb, false, f::obraz::Vzorky::U8(v)).unwrap();
        let png = f::png::zapis(&o, &f::png::NastaveniePng::default()).unwrap();
        let x = spracuj_fotku(&png).unwrap();
        assert!(x.jpeg.len() <= pr::NAJVIAC_FOTKA_B);
        let hl = f::jpeg::citaj_hlavicku(&x.jpeg).unwrap();
        assert_eq!((hl.sirka, hl.vyska), (1280, 640));
        assert_eq!((x.w, x.h, x.nahlad.len()), (480, 240, 480 * 240));
        // malá fotka cez relé
        let male = jpeg_do(&o, pr::NAJVIAC_FOTKA_RELE_B).unwrap();
        assert!(male.len() <= pr::NAJVIAC_FOTKA_RELE_B);
        assert_eq!(spracuj_fotku(b"GIF89a....").unwrap_err(), "formát");
        assert_eq!(spracuj_fotku(&vec![0u8; pr::NAJVIAC_FOTKA_Z_MOBILU_B + 1]).unwrap_err(), "priveľká");
    }
}

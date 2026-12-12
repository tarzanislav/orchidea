//! **H241 – Import súkromného balíka do Albumu** (vlastník 12. 12. 2026 09:33): fotky rodiny zo zipu (PC,
//! telefón) do Albumu na karte – **len** do podpriečinka [`PRIECINOK`] (`ORCHIDEA/ALBUM/sukromne/`, Album číta aj
//! podpriečinky – `setric_album::zoznam_v`). Ten istý výber zipu ako import balíkov šetriča (H240 – USB kľúč:
//! koreň a `SETRICE/`, navyše `ALBUM/`; bez kľúča 2. oddiel karty), ale:
//!
//! - **balík šetriča sa nikdy neberie ako súkromný** (zip s `<balík>/ZOZNAM.TXT` – [`je_balik_setrica`]) a súkromný
//!   zip nikdy nejde do `SETRICE/` (H240 ho odmietne – iné mená ako `ZOZNAM.TXT` a `<16 hex>.jpg`);
//! - **nič sa nikam neposiela:** export zip (`setrice::zapis_zip` – len priečinky balíkov pod
//!   `ORCHIDEA/PAMAT/SETRICE/`) ani server zberača `ORCHIDEA/ALBUM/` nikdy nečítajú (skúška
//!   `h241_export_bez_sukromnych`);
//! - **súkromie v denníku:** mená súborov ani obsah nikdy – len počty (pridané / rovnaké / preskočené / chyby) a čas;
//! - **žiadne duplikáty:** meno súboru = odtlačok obsahu BLAKE3 (16 šestnástkových znakov, `orchidea_jadro::odtlacok`)
//!   + `.jpg`/`.png` – tá istá fotka druhýkrát (aj z iného zipu či pod iným menom) sa nezapíše;
//! - **len JPEG a PNG** podľa obsahu (nie prípony) s platnou hlavičkou (vlastné dekodéry `orchidea_formaty`), limity
//!   Albumu: [`setric_album::NAJVIAC_BAJTOV`], [`setric_album::NAJVIAC_PNG_BODOV`], spolu najviac
//!   [`setric_album::NAJVIAC_FOTIEK`] fotiek v Albume;
//! - **bezpečné cesty:** každé meno v zipe musí prejsť `zip::bezpecna_cesta` (žiadne `..`, absolútne cesty, `\`,
//!   písmeno jednotky) – inak sa zo zipu nerozbalí nič; mená zo zipu sa aj tak nepoužijú (súbor dostane meno podľa
//!   obsahu, rovno do [`PRIECINOK`]) a odkaz (symlink) zo zipu sa nevytvorí nikdy – jeho obsah nie je JPEG ani PNG;
//! - komprimovaný zip (metóda 8 „deflate“ – Windows, macOS, Android) rozbalí vlastný dekodér
//!   `orchidea_formaty::deflate`; priečinky, `__MACOSX/` a skryté súbory (`._…`) sa preskočia bez chyby;
//! - **chladná krabička:** po každej fotke krátka pauza [`PAUZA`]; na obrazovke bez popisu (ako Album), celý
//!   obrázok bez orezu (Album).

use std::io::{self, Read, Seek};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use orchidea_formaty::obraz::Limity;
use sklenik_korene::zip::{CitanieZip, bezpecna_cesta};

use crate::setric_album::{NAJVIAC_BAJTOV, NAJVIAC_FOTIEK, NAJVIAC_PNG_BODOV, PRIECINOK_ALBUMU};

/// Podpriečinok Albumu pre súkromné balíky.
pub const PODPRIECINOK: &str = "sukromne";
/// Celá cesta na 2. oddiele karty (`ORCHIDEA/ALBUM/sukromne` – skúška `h241_cesty` stráži zhodu s Albumom).
#[cfg_attr(not(test), allow(dead_code))]
pub const PRIECINOK: &str = "ORCHIDEA/ALBUM/sukromne";
/// Pauza po každej zapísanej fotke (chladná krabička – import nebeží naplno).
pub const PAUZA: Duration = Duration::from_millis(40);
/// Priečinok na USB kľúči so súkromnými zipmi (popri koreni a `SETRICE/` ako H240).
pub const PRIECINOK_USB: &str = "ALBUM";
/// **Celkový strop rozbalených bajtov z jedného zipu** (A 12:40 – zip z Windows, metóda 8): 2 GiB; potom sa ďalšie
/// súbory zipu preskočia. Spolu s pomerom rozbalenia (`zip::POMER_DEFLATE`), deklarovanou aj skutočnou dĺžkou
/// a [`NAJVIAC_BAJTOV`] na súbor – žiadna „zip bomba“.
pub const NAJVIAC_ZO_ZIPU: u64 = 2 << 30;
/// **H249:** voľné miesto, ktoré import na karte vždy nechá (plná karta = nastavenia ani merania sa nezapíšu).
pub const REZERVA_KARTY: u64 = 512 << 20;

/// Limity hlavičky (ako Album – 50 Mpx).
fn limity() -> Limity {
    Limity { pixelov: 50_000_000, bajtov: 256 << 20, metadat: 8 << 20 }
}

/// Súhrn importu – **len počty** (do denníka a na obrazovku).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SuhrnAlbumu {
    /// prečítané súkromné zipy
    pub zipov: usize,
    /// nové fotky v Albume
    pub pridanych: usize,
    /// rovnaké fotky už boli (aj z toho istého zipu dvakrát)
    pub rovnakych: usize,
    /// iné súbory (nie JPEG/PNG), priveľké, nad limit Albumu
    pub preskocenych: usize,
    /// poškodené súbory alebo zipy, nebezpečné cesty, zápis
    pub chyb: usize,
}

impl SuhrnAlbumu {
    fn pripocitaj(&mut self, x: SuhrnAlbumu) {
        self.zipov += x.zipov;
        self.pridanych += x.pridanych;
        self.rovnakych += x.rovnakych;
        self.preskocenych += x.preskocenych;
        self.chyb += x.chyb;
    }

    /// Text na obrazovku a do denníka – len počty a čas, nikdy mená.
    pub fn text(&self, ms: u128) -> String {
        if self.zipov == 0 {
            return "Album: súkromný balík .zip sa nenašiel (USB kľúč – koreň, ALBUM alebo SETRICE)".into();
        }
        format!(
            "Album: zip {}, pridané {}, rovnaké {}, preskočené {}, chyby {} ({ms} ms)",
            self.zipov, self.pridanych, self.rovnakych, self.preskocenych, self.chyb
        )
    }
}

/// Fotka podľa obsahu: prípona súboru (`jpg`, `png`) alebo `None` (iný formát).
pub fn pripona_fotky(d: &[u8]) -> Option<&'static str> {
    match orchidea_formaty::rozpoznaj(d)? {
        orchidea_formaty::Format::Jpeg => Some("jpg"),
        orchidea_formaty::Format::Png => Some("png"),
        _ => None,
    }
}

/// Meno súboru v Albume podľa obsahu – 16 šestnástkových znakov BLAKE3 + prípona (tá istá fotka = to isté meno).
pub fn meno_fotky(d: &[u8], pripona: &str) -> String {
    let h = orchidea_jadro::odtlacok::Odtlacok::z(d).sestnastkovo();
    format!("{}.{pripona}", &h[..16])
}

/// Prečo sa fotka nevezme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Odmietnutie {
    /// nie JPEG/PNG – preskočí sa
    Iny,
    /// priveľká (súbor, PNG nad limit) – preskočí sa
    Velka,
    /// JPEG/PNG s poškodenou hlavičkou – chyba
    Poskodena,
}

/// Overí fotku (formát podľa obsahu, hlavička vlastným dekodérom, limity Albumu) → prípona.
pub fn over_fotku(d: &[u8]) -> Result<&'static str, Odmietnutie> {
    let pripona = pripona_fotky(d).ok_or(Odmietnutie::Iny)?;
    if d.len() as u64 > NAJVIAC_BAJTOV {
        return Err(Odmietnutie::Velka);
    }
    let p = orchidea_formaty::citaj_popis(d, &limity()).map_err(|_| Odmietnutie::Poskodena)?;
    if p.sirka == 0 || p.vyska == 0 {
        return Err(Odmietnutie::Poskodena);
    }
    if pripona == "png" && (p.sirka as u64) * (p.vyska as u64) > NAJVIAC_PNG_BODOV {
        return Err(Odmietnutie::Velka);
    }
    Ok(pripona)
}

/// Zip je balík šetriča (H240): niektorý súbor je `<balík>/ZOZNAM.TXT` – taký sa do súkromného Albumu nikdy neberie.
pub fn je_balik_setrica<R: Read + Seek>(c: &CitanieZip<R>) -> bool {
    c.subory.iter().any(|s| {
        let z: Vec<&str> = s.meno.split('/').collect();
        z.len() == 2 && z[1] == sklenik_korene::setrice::ZOZNAM
    })
}

/// Súbor zo zipu, ktorý sa ticho preskočí (priečinok, `__MACOSX/`, skrytý súbor `._…`, `Thumbs.db`).
fn je_vedlajsi(meno: &str) -> bool {
    let posledna = meno.rsplit('/').next().unwrap_or(meno);
    meno.ends_with('/')
        || meno.starts_with("__MACOSX/")
        || posledna.starts_with('.')
        || posledna.eq_ignore_ascii_case("thumbs.db")
        || posledna.eq_ignore_ascii_case("desktop.ini")
}

/// Rozbalenie DEFLATE vlastným dekodérom (`orchidea_formaty::deflate`).
fn rozbal(k: &[u8], dlzka: usize) -> Option<Vec<u8>> {
    orchidea_formaty::deflate::rozbal(k, dlzka).ok()
}

/// Zapíše fotku (dočasný súbor a premenovanie – nikdy polovičná fotka v Albume).
fn zapis_fotku(dir: &Path, meno: &str, d: &[u8]) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let docasny = dir.join(format!("{meno}.tmp"));
    let r = std::fs::write(&docasny, d).and_then(|_| std::fs::rename(&docasny, dir.join(meno)));
    if r.is_err() {
        let _ = std::fs::remove_file(&docasny);
    }
    r
}

/// **Import jedného súkromného zipu** do `ciel` (= `<karta>/ORCHIDEA/ALBUM/sukromne`); `fotiek` – koľko fotiek už
/// Album má (zvýši sa o pridané; pri [`NAJVIAC_FOTIEK`] sa ďalšie preskočia). Balík šetriča = `Ok` s nulami
/// (nič sa nevezme). Nebezpečná cesta v zipe = chyba, nerozbalí sa nič.
pub fn importuj_zip<R: Read + Seek>(
    zip: R,
    ciel: &Path,
    fotiek: &mut usize,
    pauza: Duration,
) -> Result<SuhrnAlbumu, String> {
    let mut c = CitanieZip::otvor(zip).map_err(|e| e.to_string())?;
    if je_balik_setrica(&c) {
        return Ok(SuhrnAlbumu::default());
    }
    if c.subory.iter().any(|s| bezpecna_cesta(s.meno.trim_end_matches('/')).is_none()) {
        return Err("zip obsahuje nebezpečnú cestu – nerozbalí sa nič".into());
    }
    let mut s = SuhrnAlbumu { zipov: 1, ..Default::default() };
    let mut rozbalene: u64 = 0;
    for i in 0..c.subory.len() {
        if je_vedlajsi(&c.subory[i].meno) || c.je_priecinok(i) {
            continue;
        }
        if c.subory[i].dlzka > NAJVIAC_BAJTOV || rozbalene.saturating_add(c.subory[i].dlzka) > NAJVIAC_ZO_ZIPU
        {
            s.preskocenych += 1;
            continue;
        }
        rozbalene += c.subory[i].dlzka;
        let d = match c.citaj_rozbal(i, NAJVIAC_BAJTOV, &rozbal) {
            Ok(d) => d,
            Err(_) => {
                s.chyb += 1;
                continue;
            }
        };
        let pripona = match over_fotku(&d) {
            Ok(p) => p,
            Err(Odmietnutie::Poskodena) => {
                s.chyb += 1;
                continue;
            }
            Err(_) => {
                s.preskocenych += 1;
                continue;
            }
        };
        let meno = meno_fotky(&d, pripona);
        let cesta = ciel.join(&meno);
        if std::fs::metadata(&cesta).is_ok_and(|m| m.is_file() && m.len() == d.len() as u64) {
            s.rovnakych += 1;
            continue;
        }
        if *fotiek >= NAJVIAC_FOTIEK {
            s.preskocenych += 1;
            continue;
        }
        // H249: rezerva na karte – Album nesmie zaplniť 2. oddiel (nastavenia, merania, pamäť plagátov)
        let volne = ciel
            .ancestors()
            .find(|p| p.exists())
            .and_then(|p| crate::sys::volne_bajty(&p.to_string_lossy()).ok());
        if volne.is_some_and(|v| v < REZERVA_KARTY.saturating_add(d.len() as u64)) {
            s.preskocenych += 1;
            continue;
        }
        if zapis_fotku(ciel, &meno, &d).is_err() {
            s.chyb += 1;
            continue;
        }
        *fotiek += 1;
        s.pridanych += 1;
        if !pauza.is_zero() {
            std::thread::sleep(pauza);
        }
    }
    Ok(s)
}

/// Súkromné zipy v `zdroj`: koreň, `SETRICE/` (H240 `setrice::zipy_v`) a `ALBUM/` ([`PRIECINOK_USB`]).
pub fn zipy_v(zdroj: &Path) -> Vec<PathBuf> {
    let mut v = sklenik_korene::setrice::zipy_v(zdroj);
    for e in std::fs::read_dir(zdroj).into_iter().flatten().flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir())
            && e.file_name().to_string_lossy().eq_ignore_ascii_case(PRIECINOK_USB)
        {
            for z in std::fs::read_dir(e.path()).into_iter().flatten().flatten() {
                let p = z.path();
                if z.file_type().is_ok_and(|t| t.is_file())
                    && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip"))
                {
                    v.push(p);
                }
            }
        }
    }
    v.sort();
    v.dedup();
    v
}

/// **Import všetkých súkromných zipov** z `zdroj` do Albumu `album` (`<karta>/ORCHIDEA/ALBUM`) → podpriečinok
/// [`PODPRIECINOK`]. Balíky šetriča sa preskočia (nepočítajú sa ako zip).
pub fn importuj_zipy(zdroj: &Path, album: &Path, pauza: Duration) -> SuhrnAlbumu {
    let ciel = album.join(PODPRIECINOK);
    let mut fotiek = crate::setric_album::zoznam_v(album).fotky.len();
    let mut s = SuhrnAlbumu::default();
    for z in zipy_v(zdroj) {
        let r = std::fs::File::open(&z)
            .map_err(|e| format!("{:?}", e.kind()))
            .and_then(|f| importuj_zip(io::BufReader::new(f), &ciel, &mut fotiek, pauza));
        match r {
            Ok(x) => s.pripocitaj(x),
            Err(_) => {
                s.zipov += 1;
                s.chyb += 1;
            }
        }
    }
    s
}

/// **Nastavenia → Šetrič → Import súkromného balíka do Albumu:** USB kľúč `usb` (pripojený len na čítanie – drží
/// volajúci), inak 2. oddiel karty; fotky do `ORCHIDEA/ALBUM/sukromne/` na karte. Vráti text na obrazovku (a do
/// denníka) – len počty a čas.
pub fn importuj(usb: Option<&Path>) -> String {
    let start = Instant::now();
    let Some(karta) = crate::pocasie_domova::karta() else { return "Album: karta nejde".into() };
    let r = match usb {
        Some(koren) => {
            karta.0.otvor_na_datovom(PRIECINOK_ALBUMU).map(|o| importuj_zipy(koren, o.priecinok(), PAUZA))
        }
        None => karta.0.otvor_na_datovom("").map(|o| {
            let koren = o.priecinok().to_path_buf();
            importuj_zipy(&koren, &koren.join(PRIECINOK_ALBUMU), PAUZA)
        }),
    };
    match r {
        Ok(s) => s.text(start.elapsed().as_millis()),
        Err(e) => format!("Album: karta nejde ({:?})", e.kind()),
    }
}

/// **Import z USB** – ten istý výber kľúča ako import balíkov šetriča (H240 `pripoj_usb`, len na čítanie): prvý
/// kľúč so súkromným zipom ([`zipy_v`]), inak 2. oddiel karty.
pub fn importuj_z_usb() -> String {
    let usb = crate::setric_fotky_commons::pripoj_usb(false, &|p| !zipy_v(p).is_empty());
    let r = importuj(usb.as_ref().map(|_| Path::new(crate::setric_fotky_commons::USB_SETRICE)));
    drop(usb);
    r
}

/// Posledný výsledok importu (hodnota riadku „Súkromné fotky“ – platí 10 min).
static VYSLEDOK: std::sync::Mutex<Option<(String, Instant)>> = std::sync::Mutex::new(None);

pub fn ohlas_vysledok(r: String) {
    *VYSLEDOK.lock().unwrap_or_else(|e| e.into_inner()) = Some((r, Instant::now()));
}

/// Výsledok posledného importu, ak je čerstvý (10 min) – len počty, nikdy mená.
pub fn posledny_vysledok() -> Option<String> {
    let v = VYSLEDOK.lock().unwrap_or_else(|e| e.into_inner()).clone();
    v.filter(|(_, t)| t.elapsed() < Duration::from_secs(600)).map(|(r, _)| r)
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_formaty::obraz::{Model, Obraz, Vzorky};
    use std::io::Cursor;

    fn priecinok(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("h241-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Malý platný JPEG (vlastný kodér) – `odtien` mení obsah.
    fn obraz(w: usize, h: usize, odtien: u8) -> Obraz {
        Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(vec![odtien; w * h * 3])).unwrap()
    }

    fn jpeg(w: usize, h: usize, odtien: u8) -> Vec<u8> {
        orchidea_formaty::zapis(&obraz(w, h, odtien), orchidea_formaty::Format::Jpeg).unwrap()
    }

    fn png(w: usize, h: usize) -> Vec<u8> {
        orchidea_formaty::zapis(&obraz(w, h, 9), orchidea_formaty::Format::Png).unwrap()
    }

    /// Zip s metódou 8 (DEFLATE vlastným kodérom) alebo 0 – miestne hlavičky, ústredný adresár, koniec (APPNOTE).
    fn zip(subory: &[(&str, &[u8])], deflate: bool) -> Vec<u8> {
        let mut v = Vec::new();
        let mut adresar = Vec::new();
        for (meno, d) in subory {
            let k = if deflate { orchidea_formaty::deflate::zbal(d, 6) } else { d.to_vec() };
            let crc = sklenik_korene::zip::crc32(d);
            let posun = v.len() as u32;
            let metoda: u16 = if deflate { 8 } else { 0 };
            let mut h = Vec::new();
            h.extend(0x0403_4b50u32.to_le_bytes());
            h.extend(20u16.to_le_bytes());
            h.extend(0u16.to_le_bytes());
            h.extend(metoda.to_le_bytes());
            h.extend([0u8; 4]);
            h.extend(crc.to_le_bytes());
            h.extend((k.len() as u32).to_le_bytes());
            h.extend((d.len() as u32).to_le_bytes());
            h.extend((meno.len() as u16).to_le_bytes());
            h.extend(0u16.to_le_bytes());
            h.extend(meno.as_bytes());
            v.extend(&h);
            v.extend(&k);
            let mut a = Vec::new();
            a.extend(0x0201_4b50u32.to_le_bytes());
            a.extend(20u16.to_le_bytes());
            a.extend(20u16.to_le_bytes());
            a.extend(0u16.to_le_bytes());
            a.extend(metoda.to_le_bytes());
            a.extend([0u8; 4]);
            a.extend(crc.to_le_bytes());
            a.extend((k.len() as u32).to_le_bytes());
            a.extend((d.len() as u32).to_le_bytes());
            a.extend((meno.len() as u16).to_le_bytes());
            a.extend([0u8; 12]);
            a.extend(posun.to_le_bytes());
            a.extend(meno.as_bytes());
            adresar.extend(a);
        }
        let posun = v.len() as u32;
        v.extend(&adresar);
        v.extend(0x0605_4b50u32.to_le_bytes());
        v.extend([0u8; 4]);
        v.extend((subory.len() as u16).to_le_bytes());
        v.extend((subory.len() as u16).to_le_bytes());
        v.extend((adresar.len() as u32).to_le_bytes());
        v.extend(posun.to_le_bytes());
        v.extend(0u16.to_le_bytes());
        v
    }

    #[test]
    fn h241_cesty() {
        assert_eq!(PRIECINOK, format!("{PRIECINOK_ALBUMU}/{PODPRIECINOK}"));
    }

    /// **H241 – súkromný zip do Albumu:** komprimovaný aj uložený zip, len JPEG a PNG podľa obsahu (prípona
    /// klame), mená podľa obsahu – opakovaný import a tá istá fotka pod iným menom = rovnaká; poškodený JPEG =
    /// chyba; priečinky, `__MACOSX` a `._` ticho; nebezpečná cesta = nič; balík šetriča sa nevezme; limit Albumu.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h241_import_sukromneho_zipu() {
        let album = priecinok("album");
        let ciel = album.join(PODPRIECINOK);
        let (a, b, p) = (jpeg(64, 48, 10), jpeg(32, 32, 200), png(20, 10));
        let mut zly = a.clone();
        zly.truncate(40);
        let d = zip(
            &[
                ("Dovolenka 2026/", b""),
                ("Dovolenka 2026/IMG_1.JPG", &a),
                ("Dovolenka 2026/kópia IMG_1.jpeg", &a),
                ("b.png", &b),
                ("obrazok.jpg", &p),
                ("poznamka.txt", b"ahoj"),
                ("zly.jpg", &zly),
                ("__MACOSX/Dovolenka 2026/._IMG_1.JPG", b"\0\x05\x16\x07"),
            ],
            true,
        );
        let mut fotiek = 0;
        let s = importuj_zip(Cursor::new(d.clone()), &ciel, &mut fotiek, Duration::ZERO).unwrap();
        assert_eq!(
            s,
            SuhrnAlbumu { zipov: 1, pridanych: 3, rovnakych: 1, preskocenych: 1, chyb: 1 },
            "a, b (JPEG s príponou png), p (PNG s príponou jpg); kópia a = rovnaká; txt; zlý"
        );
        assert_eq!(fotiek, 3);
        let mut mena: Vec<String> = std::fs::read_dir(&ciel)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into())
            .collect();
        mena.sort();
        assert_eq!(mena.len(), 3);
        assert!(mena.contains(&meno_fotky(&a, "jpg")) && mena.contains(&meno_fotky(&p, "png")), "{mena:?}");
        assert!(mena.iter().all(|m| !m.contains("IMG") && !m.ends_with(".tmp")), "mená zo zipu sa nepoužijú");
        // Album ich vidí (podpriečinok)
        assert_eq!(crate::setric_album::zoznam_v(&album).fotky.len(), 3);
        // opakovaný import – nič nové
        let s2 = importuj_zip(Cursor::new(d), &ciel, &mut fotiek, Duration::ZERO).unwrap();
        assert_eq!((s2.pridanych, s2.rovnakych), (0, 4));
        // uložený (nekomprimovaný) zip s tou istou fotkou pod iným menom
        let s3 =
            importuj_zip(Cursor::new(zip(&[("x/y/z.jpg", &a)], false)), &ciel, &mut fotiek, Duration::ZERO)
                .unwrap();
        assert_eq!((s3.pridanych, s3.rovnakych), (0, 1));
        // nebezpečná cesta – nerozbalí sa nič
        let c = jpeg(16, 16, 77);
        for zla in ["../c.jpg", "/etc/c.jpg", "a\\..\\c.jpg", "C:/c.jpg"] {
            let r = importuj_zip(
                Cursor::new(zip(&[("ok.jpg", &c), (zla, &c)], true)),
                &ciel,
                &mut fotiek,
                Duration::ZERO,
            );
            assert!(r.is_err(), "{zla}");
        }
        assert!(!ciel.join(meno_fotky(&c, "jpg")).exists());
        // balík šetriča sa do Albumu nevezme
        let setric =
            zip(&[("slovensko/ZOZNAM.TXT", b"# x\n"), ("slovensko/0123456789abcdef.jpg", &c)], false);
        assert_eq!(
            importuj_zip(Cursor::new(setric), &ciel, &mut fotiek, Duration::ZERO).unwrap(),
            SuhrnAlbumu::default()
        );
        // limit Albumu
        let mut plny = NAJVIAC_FOTIEK;
        let s4 =
            importuj_zip(Cursor::new(zip(&[("c.jpg", &c)], true)), &ciel, &mut plny, Duration::ZERO).unwrap();
        assert_eq!((s4.pridanych, s4.preskocenych), (0, 1));
        // text do denníka – len počty
        let t = s.text(12);
        assert_eq!(t, "Album: zip 1, pridané 3, rovnaké 1, preskočené 1, chyby 1 (12 ms)");
        let _ = std::fs::remove_dir_all(&album);
    }

    /// **H241 – priveľké PNG a výber zipov:** PNG nad limit Albumu sa preskočí; zipy z koreňa, `SETRICE/`
    /// a `ALBUM/` (veľkosť písmen nevadí); zlý zip sa započíta ako chyba, ostatné sa naimportujú.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h241_zipy_a_limity() {
        let usb = priecinok("usb");
        let album = priecinok("album2");
        std::fs::create_dir_all(usb.join("Album")).unwrap();
        std::fs::create_dir_all(usb.join("SETRICE")).unwrap();
        std::fs::write(usb.join("Album/rodina.ZIP"), zip(&[("1.jpg", &jpeg(8, 8, 1))], true)).unwrap();
        std::fs::write(usb.join("SETRICE/vylet.zip"), zip(&[("2.jpg", &jpeg(8, 8, 2))], true)).unwrap();
        std::fs::write(usb.join("babka.zip"), zip(&[("3.jpg", &jpeg(8, 8, 3))], false)).unwrap();
        std::fs::write(usb.join("zly.zip"), b"PK nie zip").unwrap();
        std::fs::write(usb.join("Album/fotka.jpg"), jpeg(8, 8, 4)).unwrap();
        assert_eq!(zipy_v(&usb).len(), 4);
        let s = importuj_zipy(&usb, &album, Duration::ZERO);
        assert_eq!(s, SuhrnAlbumu { zipov: 4, pridanych: 3, rovnakych: 0, preskocenych: 0, chyb: 1 });
        assert_eq!(std::fs::read_dir(album.join(PODPRIECINOK)).unwrap().count(), 3);
        // PNG nad limit Albumu (hlavička IHDR stačí – 5000 × 4000 = 20 Mpx)
        let mut velke = png(1, 1);
        velke[16..20].copy_from_slice(&5000u32.to_be_bytes());
        velke[20..24].copy_from_slice(&4000u32.to_be_bytes());
        assert!(matches!(over_fotku(&velke), Err(Odmietnutie::Velka) | Err(Odmietnutie::Poskodena)));
        assert_eq!(over_fotku(b"GIF89a"), Err(Odmietnutie::Iny));
        assert_eq!(over_fotku(&png(4, 4)), Ok("png"));
        assert_eq!(
            SuhrnAlbumu::default().text(0),
            "Album: súkromný balík .zip sa nenašiel (USB kľúč – koreň, ALBUM alebo SETRICE)"
        );
        let _ = std::fs::remove_dir_all(&usb);
        let _ = std::fs::remove_dir_all(&album);
    }

    /// **H241 – súkromné fotky nikdy von:** balík zip šetričov (H240 `zapis_zip` – to isté robí export na USB aj
    /// server zberača) z karty, kde je aj `ORCHIDEA/ALBUM/sukromne/`, neobsahuje nič z Albumu.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h241_export_bez_sukromnych() {
        use sklenik_korene::setrice as st;
        let karta = priecinok("karta");
        let album = karta.join(PRIECINOK_ALBUMU);
        let s = importuj_zip(
            Cursor::new(zip(&[("rodina.jpg", &jpeg(8, 8, 5))], true)),
            &album.join(PODPRIECINOK),
            &mut 0,
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!(s.pridanych, 1);
        let koren = karta.join(st::PRIECINOK_KARTY);
        std::fs::create_dir_all(&koren).unwrap();
        let mena: Vec<String> = st::baliky().into_iter().map(|b| b.meno).collect();
        let mena: Vec<&str> = mena.iter().map(String::as_str).collect();
        let mut von = Vec::new();
        st::zapis_zip(&koren, &mena, &mut von, 0).unwrap();
        let c = CitanieZip::otvor(Cursor::new(von)).unwrap();
        assert!(c.subory.iter().all(|s| s.meno.ends_with("/ZOZNAM.TXT")), "{:?}", c.subory);
        assert!(!c.subory.iter().any(|s| s.meno.contains("sukromne") || s.meno.contains("ALBUM")));
        let _ = std::fs::remove_dir_all(&karta);
    }
}

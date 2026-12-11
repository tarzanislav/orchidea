//! **H162 (9. 12. 2026) – meno a ikona dlaždíc S3 a S2 na Domove zo zdieľaného priečinka meraní** (vlastník 9. 12.
//! 14:42–14:43: „raz pre všetky krabičky“). Spoločná časť zberača a KLÍČA: priečinok, limity, **balík** s odtlačkom
//! BLAKE3, otázky protokolu zberača a dva sloty pre server.
//!
//! ```text
//! PC  MERANIA\_domov\S3\APLIKACIA.TXT, IKONA.PNG|JPG|JPEG      (zdroj pravdy – vlastník)
//!             \_domov\S2\APLIKACIA.TXT, IKONA.…
//!             \_domov\_ikony-na-vyber\…                         (neprenáša sa – len výber pre vlastníka)
//!      │ zberač na PC zloží balík (zo_priecinka); pri synchronizácii ho pošle serveru (domov-odtlacok, domov-nastav)
//!      ▼
//! server zberača: posledný balík v dvoch slotoch mimo zrkadleného stromu (uloz_slot, citaj_slot)
//!      │ krabička (proces 1) pri otázke zberača: ziadost=domov, odtlacok_domova=<čo má>
//!      ▼ rovnaký odtlačok → prázdna odpoveď (bez zmeny), inak celý balík (overený kľúčom domácnosti)
//! krabička: /run → Domov → karta DOMOV/ (dva sloty) → dlaždica sa prekreslí
//! ```
//!
//! - **Balík** ([`Balik`]): pre S2 a S3 text `APLIKACIA.TXT` (najviac [`NAJVIAC_TEXT`], UTF-8) a ikona PNG alebo
//!   JPEG (najviac [`NAJVIAC_IKONA`], druh podľa podpisu súboru – nie podľa prípony; rozmer z hlavičky IHDR, PNG –
//!   ISO/IEC 15948, alebo SOFn, JPEG – ISO/IEC 10918-1 B.2.2). Zápis je **kanonický** (pevné poradie, žiadne časy
//!   ani mená súborov), preto je odtlačok stabilný: rovnaký obsah = rovnaký odtlačok na PC, serveri aj krabičke.
//!   Prázdny balík („nič“ – `_domov` chýba alebo je prázdny) je tiež balík: krabičky potom použijú kartu a balík .deb.
//! - **Výber ikony** ([`vyber_ikonu`], vlastník 9. 12. 15:56 – ikony nepremenoval): (a) `IKONA.PNG|JPG|JPEG` bez
//!   ohľadu na veľkosť písmen (aj `IKONA.png`), ak je; (b) inak jediný obrázok `.png`, `.jpg`, `.jpeg` v priečinku
//!   (meno nevadí); (c) inak pri viacerých **najnovší podľa času zmeny** (vlastník ho skopíroval posledný), pri
//!   rovnakom čase prvý podľa mena. Skryté súbory (`.…`, `._…`) a podpriečinky nie. Do záznamu len „ikona: IKONA |
//!   jediná | najnovšia z N“ – nikdy meno súboru.
//! - **Pamäť na karte krabičky** ([`zapis_pamat`], [`citaj_pamat`] – KLÍČ aj Zapisovač): v priečinku nastavení Domova
//!   ([`PAMAT_NA_KARTE`] na 2. oddiele FAT32, bez neho [`PAMAT_NA_KARTE_ZALOZNA`] na 1. oddiele) dva sloty
//!   `zberac-1`, `zberac-2` s poradím a odtlačkom BLAKE3 – výpadok napájania počas zápisu nechá predošlý balík celý.
//! - **H206 – tematické zoznamy S3:** `_domov\TEMATICKE-ZOZNAMY.TXT` ([`SUBOR_TEMATICKYCH`], najviac
//!   [`NAJVIAC_TEMATICKYCH`], UTF-8) ide v tom istom balíku ako časť `Z` za S2 a S3 – pravidlá vlastníka (meno
//!   zoznamu → nadpis → obdobie, `orchidea_tv::s3::tematicke`). Bez súboru je zápis balíka rovnaký ako doteraz
//!   (rovnaký odtlačok – staré krabičky nič nové nedostanú); krabička staršia ako H206 balík so súborom odmietne
//!   („neznáma aplikácia v balíku“) a ponechá si predošlý, kým sa neaktualizuje.
//! - **Súkromie:** `Debug` typov nevypíše obsah, [`Balik::popis`] len „S3 meno áno, ikona 256×256“ a odtlačok
//!   8 znakov – meno ani ikona nikdy do denníka ani záznamu (tematické zoznamy len „áno, N B“).

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// Priečinok v koreni MERANIA na PC (meno sa porovnáva bez ohľadu na veľkosť písmen – Windows).
pub const PRIECINOK: &str = "_domov";
/// Text s riadkom `meno=` (UTF-8, aj s BOM a CRLF; riadky `#` sú poznámky).
pub const SUBOR_TEXTU: &str = "APLIKACIA.TXT";
/// Ikona – prvá, ktorá je (PNG pred JPG pred JPEG).
pub const SUBORY_IKONY: [&str; 3] = ["IKONA.PNG", "IKONA.JPG", "IKONA.JPEG"];
/// Najväčší text `APLIKACIA.TXT`.
pub const NAJVIAC_TEXT: usize = 4 << 10;
/// Najväčšia ikona.
pub const NAJVIAC_IKONA: usize = 1 << 20;
/// **H206:** súbor pravidiel tematických zoznamov S3 v koreni `_domov` (meno bez ohľadu na veľkosť písmen).
pub const SUBOR_TEMATICKYCH: &str = "TEMATICKE-ZOZNAMY.TXT";
/// **H206:** najväčší súbor pravidiel tematických zoznamov.
pub const NAJVIAC_TEMATICKYCH: usize = 16 << 10;
/// Najväčší zápis balíka (dve aplikácie, text aj ikona, tematické zoznamy, hlavičky).
pub const NAJVIAC_BALIK: usize = 2 * (NAJVIAC_TEXT + NAJVIAC_IKONA) + NAJVIAC_TEMATICKYCH + 64;
/// Najdlhšie meno dlaždice v znakoch (ako meno z karty `S3/APLIKACIA.TXT`).
pub const NAJDLHSIE_MENO: usize = 120;
/// Pamäť balíka na karte krabičky – priečinok nastavení Domova na 2. oddiele FAT32 (H76, KLÍČ `nastavenia_oddiel`).
pub const PAMAT_NA_KARTE: &str = "ORCHIDEA/NASTAVENIA/DOMOV";
/// Karta bez 2. oddielu: priečinok `DOMOV/` na 1. oddiele (záložná cesta H76).
pub const PAMAT_NA_KARTE_ZALOZNA: &str = "DOMOV";
/// Sloty pamäte na karte (`zberac-1`, `zberac-2`).
const SLOT_PAMATE: &str = "zberac";
/// Sloty servera zberača (`balik-1`, `balik-2`).
const SLOT_SERVERA: &str = "balik";

/// Krabička → zberač: aký balík mám (pole [`POLE_ODTLACKU`], prázdne = žiadny). Odpoveď bajtmi
/// (`sklenik_korene::zber::odpoved_bajty`): prázdna = bez zmeny, inak celý balík ([`rozober_odpoved`]).
pub const ZIADOST: &str = "domov";
/// Pole žiadosti s odtlačkom balíka, ktorý krabička (alebo PC) má.
pub const POLE_ODTLACKU: &str = "odtlacok_domova";
/// PC → server: odtlačok balíka na serveri (odpoveď `ok odtlacok=<hex>`, prázdny = server nemá nič).
pub const ZIADOST_ODTLACOK: &str = "domov-odtlacok";
/// PC → server: nový balík v obsahu správy (odpoveď `ok odtlacok=<hex>`).
pub const ZIADOST_NASTAV: &str = "domov-nastav";

const ZNACKA: &[u8; 4] = b"ODB1";

/// Aplikácia s dlaždicou na Domove, ktorú vlastník pomenuje sám (súkromné aplikácie – len označenie).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Aplikacia {
    S2,
    S3,
}

impl Aplikacia {
    pub const VSETKY: [Aplikacia; 2] = [Aplikacia::S2, Aplikacia::S3];

    /// Meno podpriečinka v `_domov` (aj do záznamu).
    pub fn meno(self) -> &'static str {
        match self {
            Aplikacia::S2 => "S2",
            Aplikacia::S3 => "S3",
        }
    }

    fn znak(self) -> u8 {
        match self {
            Aplikacia::S2 => b'2',
            Aplikacia::S3 => b'3',
        }
    }
}

/// Druh ikony podľa podpisu súboru.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhIkony {
    Png,
    Jpeg,
}

impl DruhIkony {
    fn znak(self) -> u8 {
        match self {
            DruhIkony::Png => b'P',
            DruhIkony::Jpeg => b'J',
        }
    }
}

/// Text a ikona jednej aplikácie. `Debug` bez obsahu.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Polozka {
    /// obsah `APLIKACIA.TXT` (UTF-8)
    pub text: Option<String>,
    /// bajty ikony (podpis overený, rozmer z hlavičky)
    pub ikona: Option<(DruhIkony, Vec<u8>)>,
}

impl std::fmt::Debug for Polozka {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Polozka(text {}, ikona {})", self.text.is_some(), self.ikona.is_some())
    }
}

impl Polozka {
    /// Meno z textu (riadok `meno=`); `None` = text chýba alebo meno nie je vyplnené.
    pub fn meno(&self) -> Option<String> {
        self.text.as_deref().and_then(meno)
    }

    /// Bajty ikony.
    pub fn ikona(&self) -> Option<&[u8]> {
        self.ikona.as_ref().map(|(_, b)| b.as_slice())
    }

    fn prazdna(&self) -> bool {
        self.text.is_none() && self.ikona.is_none()
    }

    /// „meno áno, ikona 256×256“ – bez obsahu.
    fn popis(&self) -> String {
        let ikona = match self.ikona.as_ref().and_then(|(_, b)| rozmer_ikony(b)) {
            Some((s, v)) => format!("{s}×{v}"),
            None => "nie".into(),
        };
        format!("meno {}, ikona {ikona}", if self.meno().is_some() { "áno" } else { "nie" })
    }
}

/// Balík `_domov` – S2 a S3 a (H206) pravidlá tematických zoznamov S3. `Debug` bez obsahu.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Balik {
    pub s2: Polozka,
    pub s3: Polozka,
    /// **H206:** text `TEMATICKE-ZOZNAMY.TXT` (UTF-8); `None` = súbor v `_domov` nie je
    pub tematicke: Option<String>,
}

impl std::fmt::Debug for Balik {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Balik(S2 {:?}, S3 {:?}, tematické {})", self.s2, self.s3, self.tematicke.is_some())
    }
}

/// **H206:** značka časti tematických zoznamov v zápise (za S2 a S3).
const ZNAK_TEMATICKYCH: u8 = b'Z';

impl Balik {
    pub fn polozka(&self, a: Aplikacia) -> &Polozka {
        match a {
            Aplikacia::S2 => &self.s2,
            Aplikacia::S3 => &self.s3,
        }
    }

    fn polozka_mut(&mut self, a: Aplikacia) -> &mut Polozka {
        match a {
            Aplikacia::S2 => &mut self.s2,
            Aplikacia::S3 => &mut self.s3,
        }
    }

    /// Balík „nič“ (`_domov` chýba alebo je prázdny).
    pub fn prazdny(&self) -> bool {
        self.s2.prazdna() && self.s3.prazdna() && self.tematicke.is_none()
    }

    /// Kanonický zápis: značka, potom pre S2 a S3 text a ikona (ak sú): aplikácia (1 B), druh (`T`, `P`, `J`),
    /// dĺžka (u32 LE), bajty.
    pub fn do_bajtov(&self) -> Vec<u8> {
        let mut v = ZNACKA.to_vec();
        for a in Aplikacia::VSETKY {
            let p = self.polozka(a);
            let mut pridaj = |druh: u8, d: &[u8]| {
                v.push(a.znak());
                v.push(druh);
                v.extend_from_slice(&(d.len() as u32).to_le_bytes());
                v.extend_from_slice(d);
            };
            if let Some(t) = &p.text {
                pridaj(b'T', t.as_bytes());
            }
            if let Some((d, b)) = &p.ikona {
                pridaj(d.znak(), b);
            }
        }
        // H206: tematické zoznamy za S2 a S3 (bez súboru nič – zápis ako pred H206)
        if let Some(t) = &self.tematicke {
            v.extend_from_slice(&[ZNAK_TEMATICKYCH, b'T']);
            v.extend_from_slice(&(t.len() as u32).to_le_bytes());
            v.extend_from_slice(t.as_bytes());
        }
        v
    }

    /// Zápis → balík s overením: značka, poradie (každá časť najviac raz, v kanonickom poradí), limity, UTF-8
    /// textu, podpis a rozmer ikony. Chyba je pevný text bez obsahu.
    pub fn z_bajtov(d: &[u8]) -> Result<Balik, &'static str> {
        if d.len() > NAJVIAC_BALIK {
            return Err("balík je priveľký");
        }
        let mut z = d.strip_prefix(ZNACKA.as_slice()).ok_or("balík bez značky")?;
        let mut b = Balik::default();
        let mut posledne: Option<(Aplikacia, u8)> = None;
        while !z.is_empty() {
            if z.len() < 6 {
                return Err("balík je neúplný");
            }
            let druh = z[1];
            let dlzka = u32::from_le_bytes([z[2], z[3], z[4], z[5]]) as usize;
            let obsah = z.get(6..6 + dlzka).ok_or("balík je neúplný")?;
            // H206: tematické zoznamy – posledná časť, najviac raz, len text
            if z[0] == ZNAK_TEMATICKYCH {
                if b.tematicke.is_some() {
                    return Err("balík nie je v kanonickom poradí");
                }
                if druh != b'T' {
                    return Err("neznámy druh časti balíka");
                }
                b.tematicke = Some(over_tematicke(obsah)?);
                z = &z[6 + dlzka..];
                continue;
            }
            if b.tematicke.is_some() {
                return Err("balík nie je v kanonickom poradí");
            }
            let a = match z[0] {
                b'2' => Aplikacia::S2,
                b'3' => Aplikacia::S3,
                _ => return Err("neznáma aplikácia v balíku"),
            };
            z = &z[6 + dlzka..];
            // kanonické poradie: S2 pred S3, text pred ikonou, každé najviac raz
            let trieda = if druh == b'T' { 0 } else { 1 };
            if posledne.is_some_and(|(pa, pt)| (pa, pt) >= (a, trieda)) {
                return Err("balík nie je v kanonickom poradí");
            }
            posledne = Some((a, trieda));
            let p = b.polozka_mut(a);
            match druh {
                b'T' => p.text = Some(over_text(obsah)?),
                b'P' | b'J' => {
                    let ocakavany = if druh == b'P' { DruhIkony::Png } else { DruhIkony::Jpeg };
                    if over_ikonu(obsah)? != ocakavany {
                        return Err("druh ikony nesedí s podpisom");
                    }
                    p.ikona = Some((ocakavany, obsah.to_vec()));
                }
                _ => return Err("neznámy druh časti balíka"),
            }
        }
        Ok(b)
    }

    /// Odtlačok BLAKE3 zápisu (64 šestnástkových znakov).
    pub fn odtlacok(&self) -> String {
        odtlacok(&self.do_bajtov())
    }

    /// Riadok bez mena a ikony: „S3 meno áno, ikona 256×256 · S2 nič“; prázdny balík „nič (karta a balík .deb)“.
    /// H206: s tematickými zoznamami aj „tematické zoznamy 812 B“ (bez obsahu).
    pub fn popis(&self) -> String {
        if self.prazdny() {
            return "nič (platí karta a balík .deb)".into();
        }
        let mut t = Aplikacia::VSETKY
            .iter()
            .map(|&a| {
                let p = self.polozka(a);
                if p.prazdna() { format!("{} nič", a.meno()) } else { format!("{} {}", a.meno(), p.popis()) }
            })
            .collect::<Vec<_>>()
            .join(" · ");
        if let Some(z) = &self.tematicke {
            t += &format!(" · tematické zoznamy {} B", z.len());
        }
        t
    }
}

/// Odtlačok BLAKE3 bajtov zápisu (64 šestnástkových znakov).
pub fn odtlacok(zapis: &[u8]) -> String {
    crate::aktualizacia::hex(&crate::aktualizacia::odtlacok(zapis))
}

/// Prvých 8 znakov odtlačku (do záznamu).
pub fn kratky(odtlacok: &str) -> &str {
    &odtlacok[..odtlacok.len().min(8)]
}

fn over_text(d: &[u8]) -> Result<String, &'static str> {
    if d.len() > NAJVIAC_TEXT {
        return Err("text > 4 KiB");
    }
    String::from_utf8(d.to_vec()).map_err(|_| "text nie je UTF-8")
}

/// **H206:** text tematických zoznamov – najviac [`NAJVIAC_TEMATICKYCH`], UTF-8.
fn over_tematicke(d: &[u8]) -> Result<String, &'static str> {
    if d.len() > NAJVIAC_TEMATICKYCH {
        return Err("tematické zoznamy > 16 KiB");
    }
    String::from_utf8(d.to_vec()).map_err(|_| "tematické zoznamy nie sú UTF-8")
}

fn over_ikonu(d: &[u8]) -> Result<DruhIkony, &'static str> {
    if d.len() > NAJVIAC_IKONA {
        return Err("ikona > 1 MiB");
    }
    let druh = druh_ikony(d).ok_or("ikona nie je PNG ani JPEG")?;
    rozmer_ikony(d).ok_or("ikona bez rozmeru v hlavičke")?;
    Ok(druh)
}

/// Meno z textu `APLIKACIA.TXT`: prvý riadok `meno=…` (kľúč bez ohľadu na veľkosť písmen, BOM, medzery okolo `=`;
/// riadky `#` sú poznámky), najviac [`NAJDLHSIE_MENO`] znakov; prázdne = `None`.
pub fn meno(text: &str) -> Option<String> {
    text.lines().find_map(|r| {
        let r = r.trim().trim_start_matches('\u{feff}').trim();
        if r.starts_with('#') {
            return None;
        }
        let (k, h) = r.split_once('=')?;
        let h = h.trim();
        (k.trim().eq_ignore_ascii_case("meno") && !h.is_empty())
            .then(|| h.chars().take(NAJDLHSIE_MENO).collect())
    })
}

/// Druh ikony podľa podpisu: PNG (8 bajtov podpisu, ISO/IEC 15948 5.2), JPEG (SOI `FF D8` a značka `FF`).
pub fn druh_ikony(d: &[u8]) -> Option<DruhIkony> {
    if d.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some(DruhIkony::Png)
    } else if d.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(DruhIkony::Jpeg)
    } else {
        None
    }
}

/// Rozmer ikony (šírka, výška) z hlavičky bez dekódovania: PNG – prvý blok musí byť IHDR (ISO/IEC 15948 11.2.2),
/// JPEG – prvá značka SOFn (`C0`–`CF` okrem DHT `C4`, JPG `C8`, DAC `CC`; ISO/IEC 10918-1 B.2.2) pred SOS.
pub fn rozmer_ikony(d: &[u8]) -> Option<(u32, u32)> {
    let be32 = |i: usize| Some(u32::from_be_bytes(d.get(i..i + 4)?.try_into().ok()?));
    let be16 = |i: usize| Some(u16::from_be_bytes(d.get(i..i + 2)?.try_into().ok()?));
    let rozmer = match druh_ikony(d)? {
        DruhIkony::Png => {
            (d.get(12..16)? == b"IHDR").then_some(())?;
            (be32(16)?, be32(20)?)
        }
        DruhIkony::Jpeg => {
            let mut i = 2;
            loop {
                // značka: FF (výplň FF môže byť viac), kód
                (*d.get(i)? == 0xff).then_some(())?;
                while *d.get(i + 1)? == 0xff {
                    i += 1;
                }
                let kod = *d.get(i + 1)?;
                i += 2;
                match kod {
                    // samostatné značky bez dĺžky (RSTn, TEM)
                    0xd0..=0xd7 | 0x01 => continue,
                    // koniec obrazu alebo začiatok skenu bez SOF
                    0xd9 | 0xda => return None,
                    0xc0..=0xcf if !matches!(kod, 0xc4 | 0xc8 | 0xcc) => {
                        // SOFn: dĺžka (2), presnosť (1), Y (2), X (2)
                        break (u32::from(be16(i + 5)?), u32::from(be16(i + 3)?));
                    }
                    _ => {
                        let dlzka = usize::from(be16(i)?);
                        (dlzka >= 2).then_some(())?;
                        i += dlzka;
                    }
                }
            }
        }
    };
    (rozmer.0 > 0 && rozmer.1 > 0).then_some(rozmer)
}

// ---------------------------------------------------------------------------------------------------------------
// PC: balík z priečinka `_domov`
// ---------------------------------------------------------------------------------------------------------------

/// Ako sa vybrala ikona aplikácie (do záznamu – nikdy meno súboru).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VyberIkony {
    /// `IKONA.PNG|JPG|JPEG` (bez ohľadu na veľkosť písmen)
    Ikona,
    /// jediný obrázok v priečinku
    Jedina,
    /// najnovší podľa času zmeny z N obrázkov
    Najnovsia(usize),
}

impl VyberIkony {
    /// „IKONA“, „jediná“, „najnovšia z 3“.
    pub fn popis(self) -> String {
        match self {
            VyberIkony::Ikona => "IKONA".into(),
            VyberIkony::Jedina => "jediná".into(),
            VyberIkony::Najnovsia(n) => format!("najnovšia z {n}"),
        }
    }
}

/// Balík z priečinka, výber ikon a čo sa odmietlo (riadky bez obsahu, napr. „S3: ikona > 1 MiB – odmietnutá“).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ZPriecinka {
    pub balik: Balik,
    pub vyber: Vec<(Aplikacia, VyberIkony)>,
    pub odmietnute: Vec<String>,
}

impl ZPriecinka {
    /// Riadok bez obsahu: [`Balik::popis`], výber ikon („S3 ikona: najnovšia z 2“) a odmietnuté súbory.
    pub fn popis(&self) -> String {
        let mut t = self.balik.popis();
        for (a, v) in &self.vyber {
            t += &format!(" · {} ikona: {}", a.meno(), v.popis());
        }
        if !self.odmietnute.is_empty() {
            t += &format!(" · odmietnuté: {}", self.odmietnute.join(", "));
        }
        t
    }
}

/// Obrázok podľa prípony (`.png`, `.jpg`, `.jpeg` bez ohľadu na veľkosť písmen).
fn je_obrazok(meno: &str) -> bool {
    let m = meno.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg"].iter().any(|p| m.ends_with(p))
}

/// Súbory priečinka `d` (bez skrytých `.…`, `._…` a podpriečinkov), zoradené podľa mena: (cesta, meno, čas zmeny).
fn subory(d: &Path) -> Vec<(PathBuf, String, std::time::SystemTime)> {
    let mut v: Vec<_> = fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let m = e.file_name().to_string_lossy().to_string();
            let cas = e.metadata().ok()?.modified().unwrap_or(std::time::UNIX_EPOCH);
            (!m.starts_with('.')).then(|| (e.path(), m, cas))
        })
        .collect();
    v.sort_by(|a, b| a.1.cmp(&b.1));
    v
}

/// **Výber ikony** v priečinku aplikácie `d`: (a) `IKONA.PNG|JPG|JPEG` bez ohľadu na veľkosť písmen; (b) jediný
/// obrázok; (c) najnovší podľa času zmeny, pri rovnakom čase prvý podľa mena. Žiadny obrázok → `None`.
pub fn vyber_ikonu(d: &Path) -> Option<(PathBuf, VyberIkony)> {
    if let Some(c) = SUBORY_IKONY.iter().find_map(|m| najdi(d, m, false)) {
        return Some((c, VyberIkony::Ikona));
    }
    let obrazky: Vec<_> = subory(d).into_iter().filter(|(_, m, _)| je_obrazok(m)).collect();
    match obrazky.len() {
        0 => None,
        1 => obrazky.into_iter().next().map(|(c, ..)| (c, VyberIkony::Jedina)),
        n => {
            // zoradené podľa mena – pri rovnakom čase ostane prvý (`>` nie `>=`)
            let mut najnovsi = &obrazky[0];
            for o in &obrazky[1..] {
                if o.2 > najnovsi.2 {
                    najnovsi = o;
                }
            }
            Some((najnovsi.0.clone(), VyberIkony::Najnovsia(n)))
        }
    }
}

/// Položka priečinka `d` s menom `meno` bez ohľadu na veľkosť písmen (Windows); skryté (`.…`, `._…`) nie.
fn najdi(d: &Path, meno: &str, priecinok: bool) -> Option<PathBuf> {
    let mut v: Vec<_> = fs::read_dir(d)
        .ok()?
        .flatten()
        .filter(|e| {
            let m = e.file_name().to_string_lossy().to_string();
            !m.starts_with('.')
                && m.eq_ignore_ascii_case(meno)
                && e.file_type().is_ok_and(|t| if priecinok { t.is_dir() } else { t.is_file() })
        })
        .map(|e| e.path())
        .collect();
    // pri dvoch menách líšiacich sa veľkosťou písmen (Linux) rozhoduje poradie mien – stabilne
    v.sort();
    v.into_iter().next()
}

/// Prečíta najviac `najviac + 1` bajtov (väčší súbor sa nečíta celý).
fn citaj_najviac(p: &Path, najviac: usize) -> io::Result<Vec<u8>> {
    let mut d = Vec::new();
    fs::File::open(p)?.take(najviac as u64 + 1).read_to_end(&mut d)?;
    Ok(d)
}

/// Priečinok `_domov` v koreni MERANIA (bez ohľadu na veľkosť písmen).
pub fn priecinok_domova(koren: &Path) -> Option<PathBuf> {
    najdi(koren, PRIECINOK, true)
}

/// **Balík z priečinka** `koren/_domov`: len `S2/` a `S3/` a v nich len `APLIKACIA.TXT` a ikona podľa
/// [`vyber_ikonu`]; skryté súbory (`.…`, `._…` z macOS) a iné priečinky (`_ikony-na-vyber`) nie. Súbor nad limit,
/// text, ktorý nie je UTF-8, alebo ikona bez podpisu PNG/JPEG sa vynechá a ide do [`ZPriecinka::odmietnute`].
/// Priečinok chýba = prázdny balík („nič“).
pub fn zo_priecinka(koren: &Path) -> ZPriecinka {
    let mut z = ZPriecinka::default();
    let Some(domov) = priecinok_domova(koren) else { return z };
    for a in Aplikacia::VSETKY {
        let Some(d) = najdi(&domov, a.meno(), true) else { continue };
        let mut p = Polozka::default();
        if let Some(c) = najdi(&d, SUBOR_TEXTU, false) {
            match citaj_najviac(&c, NAJVIAC_TEXT)
                .map_err(|_| "text sa nedá prečítať")
                .and_then(|b| over_text(&b))
            {
                Ok(t) => p.text = Some(t),
                Err(e) => z.odmietnute.push(format!("{}: {e} – odmietnutý", a.meno())),
            }
        }
        if let Some((c, vyber)) = vyber_ikonu(&d) {
            z.vyber.push((a, vyber));
            let r = citaj_najviac(&c, NAJVIAC_IKONA)
                .map_err(|_| "ikona sa nedá prečítať")
                .and_then(|b| over_ikonu(&b).map(|druh| (druh, b)));
            match r {
                Ok(i) => p.ikona = Some(i),
                Err(e) => z.odmietnute.push(format!("{}: {e} – odmietnutá", a.meno())),
            }
        }
        *z.balik.polozka_mut(a) = p;
    }
    // H206: pravidlá tematických zoznamov S3 v koreni `_domov`
    if let Some(c) = najdi(&domov, SUBOR_TEMATICKYCH, false) {
        match citaj_najviac(&c, NAJVIAC_TEMATICKYCH)
            .map_err(|_| "tematické zoznamy sa nedajú prečítať")
            .and_then(|b| over_tematicke(&b))
        {
            Ok(t) => z.balik.tematicke = Some(t),
            Err(e) => z.odmietnute.push(format!("{e} – odmietnuté")),
        }
    }
    z
}

/// Podpis priečinka `_domov` pre vyrovnávaciu pamäť zberača: (cesta, veľkosť, čas zmeny v ns) súborov, ktoré
/// [`zo_priecinka`] môže prečítať. Rovnaký podpis = rovnaký balík (bez čítania obsahu).
pub fn podpis(koren: &Path) -> Vec<(String, u64, u128)> {
    let mut v = Vec::new();
    let Some(domov) = priecinok_domova(koren) else { return v };
    for a in Aplikacia::VSETKY {
        let Some(d) = najdi(&domov, a.meno(), true) else { continue };
        // text a všetky obrázky (výber ikony závisí od mien a časov všetkých)
        for (c, m, cas) in subory(&d) {
            if !(m.eq_ignore_ascii_case(SUBOR_TEXTU) || je_obrazok(&m)) {
                continue;
            }
            let dlzka = fs::metadata(&c).map_or(0, |md| md.len());
            let cas = cas.duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos());
            v.push((c.to_string_lossy().to_string(), dlzka, cas));
        }
    }
    // H206: súbor tematických zoznamov v koreni `_domov`
    if let Some(c) = najdi(&domov, SUBOR_TEMATICKYCH, false) {
        let md = fs::metadata(&c).ok();
        let dlzka = md.as_ref().map_or(0, |m| m.len());
        let cas = md
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |t| t.as_nanos());
        v.push((c.to_string_lossy().to_string(), dlzka, cas));
    }
    v
}

// ---------------------------------------------------------------------------------------------------------------
// Odpoveď zberača krabičke
// ---------------------------------------------------------------------------------------------------------------

/// Odpoveď zberača na [`ZIADOST`]: `balik` = (zápis, odtlačok) zberača, `ma` = odtlačok krabičky. Zberač bez balíka
/// (server, ktorému PC ešte nič neposlalo) alebo rovnaký odtlačok → prázdna odpoveď (bez zmeny).
pub fn odpoved_krabicke(balik: Option<(&[u8], &str)>, ma: &str) -> Vec<u8> {
    match balik {
        Some((zapis, odtlacok)) if odtlacok != ma => zapis.to_vec(),
        _ => Vec::new(),
    }
}

/// Odpoveď zberača rozobratá krabičkou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Odpoved {
    /// zberač nemá nič nové
    BezZmeny,
    /// nový balík (overený) a jeho zápis
    Novy(Balik, Vec<u8>),
}

/// Rozbor odpovede na [`ZIADOST`] (bajty za značkou `+`).
pub fn rozober_odpoved(d: &[u8]) -> Result<Odpoved, &'static str> {
    if d.is_empty() {
        return Ok(Odpoved::BezZmeny);
    }
    Ok(Odpoved::Novy(Balik::z_bajtov(d)?, d.to_vec()))
}

/// Odtlačok z odpovede servera `ok odtlacok=<hex>` (prázdny = server nemá nič); iná odpoveď → `None`.
pub fn odtlacok_z_odpovede(t: &str) -> Option<String> {
    t.strip_prefix("ok")
        .map(str::trim)
        .and_then(|z| z.strip_prefix("odtlacok="))
        .map(|o| o.trim().to_string())
}

// ---------------------------------------------------------------------------------------------------------------
// Server: dva sloty mimo zrkadleného stromu
// ---------------------------------------------------------------------------------------------------------------

const ZNACKA_SLOTU: &[u8; 4] = b"ODS1";
const HLAVICKA_SLOTU: usize = 4 + 8 + 4;

fn cesta_slotu(d: &Path, meno: &str, i: u8) -> PathBuf {
    d.join(format!("{meno}-{i}"))
}

/// Platný slot → (poradie, zápis balíka); poškodený alebo neúplný → `None`. Slot: značka, poradie (u64 LE), dĺžka
/// (u32 LE), zápis, BLAKE3 všetkého pred ním (32 B).
fn rozober_slot(d: &[u8]) -> Option<(u64, Vec<u8>)> {
    if d.len() < HLAVICKA_SLOTU + 32 || &d[..4] != ZNACKA_SLOTU {
        return None;
    }
    let poradie = u64::from_le_bytes(d[4..12].try_into().ok()?);
    let dlzka = u32::from_le_bytes(d[12..16].try_into().ok()?) as usize;
    if dlzka > NAJVIAC_BALIK || d.len() != HLAVICKA_SLOTU + dlzka + 32 {
        return None;
    }
    let (obsah, kontrola) = d.split_at(HLAVICKA_SLOTU + dlzka);
    (crate::aktualizacia::odtlacok(obsah).as_slice() == kontrola)
        .then(|| (poradie, obsah[HLAVICKA_SLOTU..].to_vec()))
}

fn sloty(d: &Path, meno: &str) -> Vec<(u8, u64, Vec<u8>)> {
    [1u8, 2]
        .into_iter()
        .filter_map(|i| {
            let b = citaj_najviac(&cesta_slotu(d, meno, i), HLAVICKA_SLOTU + NAJVIAC_BALIK + 32).ok()?;
            rozober_slot(&b).map(|(p, z)| (i, p, z))
        })
        .collect()
}

fn citaj_slot_s(d: &Path, meno: &str) -> Option<(Balik, Vec<u8>)> {
    sloty(d, meno)
        .into_iter()
        .filter_map(|(_, p, z)| Balik::z_bajtov(&z).ok().map(|b| (p, b, z)))
        .max_by_key(|x| x.0)
        .map(|(_, b, z)| (b, z))
}

/// Server zberača: posledný uložený balík (`balik-1|2`, platný slot s vyšším poradím); nič → `None`.
pub fn citaj_slot(d: &Path) -> Option<(Balik, Vec<u8>)> {
    citaj_slot_s(d, SLOT_SERVERA)
}

/// Server zberača: uloží zápis balíka (`balik-1|2`) – [`uloz_slot_s`].
pub fn uloz_slot(d: &Path, zapis: &[u8]) -> io::Result<()> {
    uloz_slot_s(d, SLOT_SERVERA, zapis)
}

/// **Pamäť na karte krabičky** (KLÍČ aj Zapisovač): posledný balík zo slotov `zberac-1|2` v priečinku `d`
/// (na karte [`PAMAT_NA_KARTE`], bez 2. oddielu [`PAMAT_NA_KARTE_ZALOZNA`]); nič alebo oba sloty poškodené → `None`.
/// Vráti balík a jeho zápis (odtlačok = [`odtlacok`] zápisu).
pub fn citaj_pamat(d: &Path) -> Option<(Balik, Vec<u8>)> {
    citaj_slot_s(d, SLOT_PAMATE)
}

/// **Pamäť na karte krabičky** (KLÍČ aj Zapisovač): zapíše balík do staršieho slotu `zberac-1|2` v priečinku `d`
/// (vytvorí ho) s poradím o 1 vyšším, `fsync` súboru aj priečinka – výpadok nechá predošlý balík celý.
pub fn zapis_pamat(d: &Path, b: &Balik) -> io::Result<()> {
    uloz_slot_s(d, SLOT_PAMATE, &b.do_bajtov())
}

/// Slot: značka, poradie (u64 LE), dĺžka (u32 LE), zápis, BLAKE3 všetkého pred ním.
fn zakoduj_slot(poradie: u64, zapis: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(HLAVICKA_SLOTU + zapis.len() + 32);
    v.extend_from_slice(ZNACKA_SLOTU);
    v.extend_from_slice(&poradie.to_le_bytes());
    v.extend_from_slice(&(zapis.len() as u32).to_le_bytes());
    v.extend_from_slice(zapis);
    let k = crate::aktualizacia::odtlacok(&v);
    v.extend_from_slice(&k);
    v
}

/// **Pamäť pre čerstvý (prázdny) priečinok na karte** bez súborového systému: (meno súboru, obsah) – presne to, čo
/// [`zapis_pamat`] zapíše do prázdneho priečinka (`zberac-1`, poradie 1). Zapisovač ich dá do obrazu karty.
pub fn subory_novej_pamate(b: &Balik) -> Vec<(String, Vec<u8>)> {
    vec![(format!("{SLOT_PAMATE}-1"), zakoduj_slot(1, &b.do_bajtov()))]
}

/// Uloží zápis balíka do staršieho (alebo neplatného) slotu `meno-1|2` s poradím o 1 vyšším, `fsync` súboru aj
/// priečinka – výpadok napájania uprostred nechá predošlý balík celý.
fn uloz_slot_s(d: &Path, meno: &str, zapis: &[u8]) -> io::Result<()> {
    if zapis.len() > NAJVIAC_BALIK {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "balík je priveľký"));
    }
    fs::create_dir_all(d)?;
    let platne = sloty(d, meno);
    let najnovsi = platne.iter().max_by_key(|s| s.1);
    let poradie = najnovsi.map_or(1, |s| s.1 + 1);
    let ciel = if matches!(najnovsi, Some((1, ..))) { 2 } else { 1 };
    let v = zakoduj_slot(poradie, zapis);
    let mut f =
        fs::OpenOptions::new().write(true).create(true).truncate(true).open(cesta_slotu(d, meno, ciel))?;
    f.write_all(&v)?;
    f.sync_all()?;
    drop(f);
    // nové meno súboru musí prežiť výpadok (Linux; na Windows sa priečinok otvoriť nedá – nevadí)
    if let Ok(p) = fs::File::open(d) {
        let _ = p.sync_all();
    }
    Ok(())
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Syntetické PNG: podpis a IHDR s rozmerom (zvyšok nie je potrebný – Domov ho dekóduje sám).
    pub fn png(s: u32, v: u32) -> Vec<u8> {
        let mut d = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
        d.extend_from_slice(b"IHDR");
        d.extend_from_slice(&s.to_be_bytes());
        d.extend_from_slice(&v.to_be_bytes());
        d.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        d
    }

    /// Syntetické JPEG: SOI, APP0 (preskočí sa), SOF0 s rozmerom.
    fn jpeg(s: u16, v: u16) -> Vec<u8> {
        let mut d = vec![0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xff, 0xc0, 0, 11, 8];
        d.extend_from_slice(&v.to_be_bytes());
        d.extend_from_slice(&s.to_be_bytes());
        d.extend_from_slice(&[1, 1, 0x11, 0]);
        d
    }

    /// Dočasný priečinok skúšky – vo WebAssembly (WASI) v pracovnom priečinku (temp_dir tam nie je).
    fn docasny(meno: &str) -> PathBuf {
        let zaklad = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = zaklad.join(format!("orchidea-domov-{meno}-{n}"));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn rozmer_png_a_jpeg_z_hlavicky() {
        assert_eq!(rozmer_ikony(&png(256, 128)), Some((256, 128)));
        assert_eq!(rozmer_ikony(&jpeg(300, 200)), Some((300, 200)));
        assert_eq!(druh_ikony(&jpeg(1, 1)), Some(DruhIkony::Jpeg));
        assert_eq!(rozmer_ikony(b"GIF89a......"), None);
        assert_eq!(rozmer_ikony(&png(0, 5)), None, "nulový rozmer");
        assert_eq!(rozmer_ikony(&png(4, 4)[..20]), None, "neúplná hlavička");
        // JPEG so skenom pred SOF
        assert_eq!(rozmer_ikony(&[0xff, 0xd8, 0xff, 0xda, 0, 2]), None);
    }

    #[test]
    fn meno_z_textu_vlastnika() {
        let t = "\u{feff}# poznámka: meno=Príklad\r\n# meno = sem napíšte\r\nMENO = Kino \r\nmeno=Druhé\r\n";
        assert_eq!(meno(t).as_deref(), Some("Kino"));
        assert_eq!(meno("\u{feff}# len poznámka\r\nmeno=\r\n"), None, "nevyplnené");
        assert_eq!(
            meno(&format!("meno={}", "x".repeat(300))).map(|m| m.chars().count()),
            Some(NAJDLHSIE_MENO)
        );
    }

    #[test]
    fn zapis_kanonicky_a_odtlacok_stabilny() {
        let mut b = Balik::default();
        b.s3.text = Some("meno=Kino\r\n".into());
        b.s3.ikona = Some((DruhIkony::Png, png(64, 64)));
        b.s2.ikona = Some((DruhIkony::Jpeg, jpeg(32, 32)));
        let z = b.do_bajtov();
        let spat = Balik::z_bajtov(&z).unwrap();
        assert_eq!(spat, b);
        assert_eq!(spat.odtlacok(), b.odtlacok());
        assert_eq!(b.odtlacok().len(), 64);
        assert_eq!(b.popis(), "S2 meno nie, ikona 32×32 · S3 meno áno, ikona 64×64");
        assert!(!format!("{b:?}").contains("Kino"), "Debug bez obsahu");
        // prázdny balík je tiež balík (iný odtlačok)
        let nic = Balik::default();
        assert!(nic.prazdny() && Balik::z_bajtov(&nic.do_bajtov()).unwrap().prazdny());
        assert_ne!(nic.odtlacok(), b.odtlacok());
        // poškodené a nekanonické zápisy sa odmietnu
        assert!(Balik::z_bajtov(&z[..z.len() - 1]).is_err());
        assert!(Balik::z_bajtov(b"XXXX").is_err());
        let mut dvakrat = ZNACKA.to_vec();
        for _ in 0..2 {
            dvakrat.extend_from_slice(&[b'3', b'T', 1, 0, 0, 0, b'a']);
        }
        assert!(Balik::z_bajtov(&dvakrat).is_err(), "časť dvakrát");
        let mut zly_druh = ZNACKA.to_vec();
        let j = jpeg(2, 2);
        zly_druh.extend_from_slice(b"3P");
        zly_druh.extend_from_slice(&(j.len() as u32).to_le_bytes());
        zly_druh.extend_from_slice(&j);
        assert_eq!(Balik::z_bajtov(&zly_druh), Err("druh ikony nesedí s podpisom"));
    }

    /// **H206:** pravidlá tematických zoznamov S3 v balíku – časť `Z` za S2 a S3; bez súboru zápis ako pred H206
    /// (rovnaký odtlačok); súbor v koreni `_domov` (meno bez ohľadu na veľkosť písmen), limit, UTF-8, podpis.
    #[test]
    fn h206_tematicke_zoznamy_v_baliku() {
        let mut b = Balik::default();
        b.s3.text = Some("meno=Kino\r\n".into());
        let bez = b.do_bajtov();
        // bez súboru: presne zápis pred H206 (ZNACKA, S3 text)
        let mut stary = ZNACKA.to_vec();
        stary.extend_from_slice(&[b'3', b'T', 11, 0, 0, 0]);
        stary.extend_from_slice(b"meno=Kino\r\n");
        assert_eq!(bez, stary, "bez tematických zoznamov zápis ako doteraz");
        b.tematicke = Some("VIANOCE | Vianoce | advent–8.1.\r\n".into());
        let z = b.do_bajtov();
        let spat = Balik::z_bajtov(&z).unwrap();
        assert_eq!(spat, b);
        assert_ne!(spat.odtlacok(), Balik::z_bajtov(&bez).unwrap().odtlacok());
        assert!(b.popis().ends_with(" · tematické zoznamy 35 B"), "{}", b.popis());
        assert!(!format!("{b:?}").contains("VIANOCE") && !b.popis().contains("VIANOCE"), "bez obsahu");
        // len tematické zoznamy = nie prázdny balík
        let len_z = Balik { tematicke: Some("x".into()), ..Default::default() };
        assert!(!len_z.prazdny());
        assert_eq!(Balik::z_bajtov(&len_z.do_bajtov()).unwrap(), len_z);
        // časť Z pred S3, dvakrát, iný druh, priveľká, nie UTF-8 → odmietnuté
        let cast = |a: u8, d: u8, obsah: &[u8]| {
            let mut v = vec![a, d];
            v.extend_from_slice(&(obsah.len() as u32).to_le_bytes());
            v.extend_from_slice(obsah);
            v
        };
        let zapis = |casti: &[Vec<u8>]| ZNACKA.iter().copied().chain(casti.concat()).collect::<Vec<u8>>();
        assert!(Balik::z_bajtov(&zapis(&[cast(b'Z', b'T', b"a"), cast(b'3', b'T', b"b")])).is_err());
        assert!(Balik::z_bajtov(&zapis(&[cast(b'Z', b'T', b"a"), cast(b'Z', b'T', b"b")])).is_err());
        assert!(Balik::z_bajtov(&zapis(&[cast(b'Z', b'P', &png(2, 2))])).is_err());
        assert!(Balik::z_bajtov(&zapis(&[cast(b'Z', b'T', &[0xff, 0xfe])])).is_err());
        let velky = vec![b'a'; NAJVIAC_TEMATICKYCH + 1];
        assert_eq!(Balik::z_bajtov(&zapis(&[cast(b'Z', b'T', &velky)])), Err("tematické zoznamy > 16 KiB"));
        // z priečinka: koreň `_domov`, meno bez ohľadu na veľkosť písmen; podpis sa zmení so súborom
        let k = docasny("tematicke");
        let d = k.join("_domov");
        fs::create_dir_all(d.join("S3")).unwrap();
        fs::write(d.join("S3").join("APLIKACIA.TXT"), "meno=Kino\r\n").unwrap();
        let p0 = podpis(&k);
        assert_eq!(zo_priecinka(&k).balik.tematicke, None);
        fs::write(d.join("Tematicke-Zoznamy.txt"), "ZIMA | Zima | 1.12.–jar-1\r\n").unwrap();
        let z = zo_priecinka(&k);
        assert_eq!(z.balik.tematicke.as_deref(), Some("ZIMA | Zima | 1.12.–jar-1\r\n"));
        assert_eq!(z.balik.s3.meno().as_deref(), Some("Kino"));
        assert_ne!(podpis(&k), p0);
        fs::write(d.join("Tematicke-Zoznamy.txt"), vec![b'a'; NAJVIAC_TEMATICKYCH + 1]).unwrap();
        let z = zo_priecinka(&k);
        assert_eq!(z.balik.tematicke, None);
        assert_eq!(z.odmietnute, vec!["tematické zoznamy > 16 KiB – odmietnuté"]);
        let _ = fs::remove_dir_all(&k);
    }

    #[test]
    fn balik_z_priecinka_limity_skryte_a_vyber() {
        let k = docasny("priecinok");
        assert!(zo_priecinka(&k).balik.prazdny(), "priečinok chýba = nič");
        let s3 = k.join("_domov").join("S3");
        let s2 = k.join("_domov").join("s2");
        let vyber = k.join("_domov").join("_ikony-na-vyber");
        for d in [&s3, &s2, &vyber] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(k.join("_domov").join("CITAJ-MA.txt"), "pokyny").unwrap();
        fs::write(vyber.join("a.png"), png(9, 9)).unwrap();
        fs::write(s3.join("APLIKACIA.TXT"), "\u{feff}# poznámka\r\nmeno=Kino\r\n").unwrap();
        fs::write(s3.join("IKONA.JPG"), jpeg(48, 48)).unwrap();
        fs::write(s3.join("ikona.png"), png(64, 32)).unwrap();
        fs::write(s3.join("._IKONA.PNG"), b"macOS").unwrap();
        // S2: priveľká ikona a text, ktorý nie je UTF-8
        let mut velka = png(10, 10);
        velka.resize(NAJVIAC_IKONA + 1, 0);
        fs::write(s2.join("IKONA.PNG"), velka).unwrap();
        fs::write(s2.join("aplikacia.txt"), [0xffu8, 0xfe, 0x00]).unwrap();
        let z = zo_priecinka(&k);
        assert_eq!(z.balik.s3.meno().as_deref(), Some("Kino"));
        assert_eq!(z.balik.s3.ikona.as_ref().map(|i| i.0), Some(DruhIkony::Png), "PNG pred JPG");
        assert_eq!(rozmer_ikony(z.balik.s3.ikona().unwrap()), Some((64, 32)));
        assert!(z.balik.s2.prazdna());
        assert_eq!(
            z.odmietnute,
            vec!["S2: text nie je UTF-8 – odmietnutý", "S2: ikona > 1 MiB – odmietnutá"]
        );
        // rovnaký obsah = rovnaký odtlačok aj pri ďalšom čítaní; podpis sa zmení so súborom
        let p1 = podpis(&k);
        assert_eq!(zo_priecinka(&k).balik.odtlacok(), z.balik.odtlacok());
        fs::write(s3.join("APLIKACIA.TXT"), "meno=Moja aplikácia\r\n").unwrap();
        assert_ne!(podpis(&k), p1);
        assert_ne!(zo_priecinka(&k).balik.odtlacok(), z.balik.odtlacok());
        // `_ikony-na-vyber` ani CITAJ-MA nie sú v podpise ani v balíku
        assert!(podpis(&k).iter().all(|(c, ..)| !c.contains("vyber") && !c.contains("CITAJ")));
        let _ = fs::remove_dir_all(&k);
    }

    fn nastav_cas(p: &Path, s: u64) {
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_765_000_000 + s);
        fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
    }

    /// Výber ikony (vlastník 9. 12. 15:56, 16:02): `IKONA.png` (veľkosť písmen nevadí) má prednosť pred ostatnými
    /// obrázkami; inak jediný obrázok; inak najnovší podľa času zmeny, pri rovnakom čase prvý podľa mena. Skryté
    /// `._…` a podpriečinky nie; do popisu len „IKONA | jediná | najnovšia z N“.
    #[test]
    fn vyber_ikony_ikona_jedina_najnovsia() {
        let k = docasny("vyber");
        let s3 = k.join("_domov").join("S3");
        let s2 = k.join("_domov").join("S2");
        fs::create_dir_all(s3.join("podpriecinok")).unwrap();
        fs::create_dir_all(&s2).unwrap();
        // (a) IKONA.png pred novším obrázkom s iným menom
        fs::write(s3.join("IKONA.png"), png(64, 64)).unwrap();
        fs::write(s3.join("Moja aplikácia.png"), png(32, 32)).unwrap();
        nastav_cas(&s3.join("IKONA.png"), 0);
        nastav_cas(&s3.join("Moja aplikácia.png"), 100);
        fs::write(s3.join("podpriecinok").join("z.png"), png(9, 9)).unwrap();
        // (b) jediný obrázok s iným menom (skrytý `._` sa nepočíta)
        fs::write(s2.join("Kino logo.JPG"), png(48, 40)).unwrap();
        fs::write(s2.join("._Kino logo.JPG"), b"macOS").unwrap();
        fs::write(s2.join("APLIKACIA.TXT"), "meno=Kino\r\n").unwrap();
        let z = zo_priecinka(&k);
        assert_eq!(rozmer_ikony(z.balik.s3.ikona().unwrap()), Some((64, 64)));
        assert_eq!(
            rozmer_ikony(z.balik.s2.ikona().unwrap()),
            Some((48, 40)),
            "druh podľa podpisu, nie prípony"
        );
        assert_eq!(z.vyber, vec![(Aplikacia::S2, VyberIkony::Jedina), (Aplikacia::S3, VyberIkony::Ikona)]);
        let p = z.popis();
        assert!(p.contains("S2 ikona: jediná · S3 ikona: IKONA"), "{p}");
        assert!(!p.contains("Kino") && !p.contains("logo") && !p.contains("aplikácia.png"), "{p}");
        // ikona.PNG nájde aj malými písmenami v mene
        fs::rename(s3.join("IKONA.png"), s3.join("ikona.PNG")).unwrap();
        assert_eq!(vyber_ikonu(&s3).unwrap().1, VyberIkony::Ikona);
        // (c) bez IKONA – najnovší z troch; pri rovnakom čase prvý podľa mena
        fs::remove_file(s3.join("ikona.PNG")).unwrap();
        fs::write(s3.join("b.png"), png(2, 2)).unwrap();
        fs::write(s3.join("a.jpeg"), png(3, 3)).unwrap();
        nastav_cas(&s3.join("b.png"), 50);
        nastav_cas(&s3.join("a.jpeg"), 20);
        let (c, v) = vyber_ikonu(&s3).unwrap();
        assert_eq!(
            (c.file_name().unwrap().to_string_lossy().to_string(), v),
            ("Moja aplikácia.png".into(), VyberIkony::Najnovsia(3))
        );
        let p1 = podpis(&k);
        nastav_cas(&s3.join("b.png"), 100);
        assert_ne!(podpis(&k), p1, "zmena času obrázka mení podpis (výber)");
        let (c, _) = vyber_ikonu(&s3).unwrap();
        assert_eq!(c.file_name().unwrap(), "Moja aplikácia.png", "rovnaký čas – prvý podľa mena");
        nastav_cas(&s3.join("b.png"), 200);
        assert_eq!(vyber_ikonu(&s3).unwrap().0.file_name().unwrap(), "b.png");
        assert!(vyber_ikonu(&s3.join("podpriecinok").join("nic")).is_none());
        let _ = fs::remove_dir_all(&k);
    }

    /// Pamäť na karte (KLÍČ aj Zapisovač): `zberac-1|2`, výpadok uprostred zápisu nechá predošlý celý.
    #[test]
    fn pamat_na_karte_dva_sloty() {
        let d = docasny("pamat");
        assert!(citaj_pamat(&d).is_none());
        let mut b1 = Balik::default();
        b1.s3.text = Some("meno=Kino".into());
        zapis_pamat(&d, &b1).unwrap();
        let mut b2 = b1.clone();
        b2.s2.ikona = Some((DruhIkony::Png, png(16, 16)));
        zapis_pamat(&d, &b2).unwrap();
        let (b, z) = citaj_pamat(&d).unwrap();
        assert_eq!((b, odtlacok(&z)), (b2.clone(), b2.odtlacok()));
        let s1 = fs::read(d.join("zberac-1")).unwrap();
        fs::write(d.join("zberac-1"), &s1[..10]).unwrap();
        assert_eq!(citaj_pamat(&d).unwrap().0, b2);
        assert!(citaj_slot(&d).is_none(), "sloty servera sú iné súbory");
        // pamäť pre čerstvý priečinok bez súborového systému = to, čo zapíše zapis_pamat do prázdneho
        let prazdny = docasny("pamat-nova");
        zapis_pamat(&prazdny, &b2).unwrap();
        let v = subory_novej_pamate(&b2);
        assert_eq!(v.len(), 1);
        assert_eq!(fs::read(prazdny.join(&v[0].0)).unwrap(), v[0].1);
        assert_eq!(fs::read_dir(&prazdny).unwrap().count(), 1);
        let _ = fs::remove_dir_all(&prazdny);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn sloty_servera_vypadok_necha_predosly() {
        let d = docasny("sloty");
        assert!(citaj_slot(&d).is_none());
        let mut b1 = Balik::default();
        b1.s3.text = Some("meno=Kino".into());
        uloz_slot(&d, &b1.do_bajtov()).unwrap();
        assert_eq!(citaj_slot(&d).unwrap().0, b1);
        let mut b2 = b1.clone();
        b2.s3.ikona = Some((DruhIkony::Png, png(8, 8)));
        uloz_slot(&d, &b2.do_bajtov()).unwrap();
        assert_eq!(citaj_slot(&d).unwrap().0, b2);
        // výpadok uprostred tretieho zápisu (starší slot – balik-1 – polovičatý) → ostáva b2 celý
        let s1 = fs::read(cesta_slotu(&d, SLOT_SERVERA, 1)).unwrap();
        fs::write(cesta_slotu(&d, SLOT_SERVERA, 1), &s1[..s1.len() / 2]).unwrap();
        assert_eq!(citaj_slot(&d).unwrap().0, b2);
        // ďalší zápis ide do poškodeného slotu
        let nic = Balik::default();
        uloz_slot(&d, &nic.do_bajtov()).unwrap();
        assert!(citaj_slot(&d).unwrap().0.prazdny());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn odpoved_krabicke_len_pri_zmene() {
        let mut b = Balik::default();
        b.s3.text = Some("meno=Kino".into());
        let (z, o) = (b.do_bajtov(), b.odtlacok());
        assert!(odpoved_krabicke(Some((&z, &o)), &o).is_empty());
        assert!(odpoved_krabicke(None, "").is_empty(), "zberač bez balíka – bez zmeny");
        assert_eq!(odpoved_krabicke(Some((&z, &o)), ""), z);
        assert_eq!(rozober_odpoved(&[]), Ok(Odpoved::BezZmeny));
        assert_eq!(rozober_odpoved(&z), Ok(Odpoved::Novy(b, z.clone())));
        assert_eq!(odtlacok_z_odpovede("ok odtlacok=abc"), Some("abc".into()));
        assert_eq!(odtlacok_z_odpovede("ok odtlacok="), Some(String::new()));
        assert_eq!(odtlacok_z_odpovede("chyba neznáma žiadosť domov-odtlacok"), None);
    }
}

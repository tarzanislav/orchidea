//! **H89 – šetrič obrazovky: rodinný album, strana A** (vlákno A, 8. 12. 2026; nápad vlastníka 7. 12.: namiesto
//! čiernej obrazovky fotky rodiny; obrazovka C `orchidea_tv::album`, 36d6c93). Domov (`tv_obrazovka.rs`) pri
//! nečinnosti vytvorí `SetricAlbum` a fotky mu dáva táto služba:
//!
//! - **fotky z karty:** priečinok `ORCHIDEA/ALBUM/` na 2. oddiele (aj podpriečinky do hĺbky [`NAJVIAC_HLBKA`],
//!   najviac [`NAJVIAC_FOTIEK`] súborov v poradí mien), JPEG a PNG – vlastné dekodéry `orchidea_formaty`;
//! - **poradie náhodné bez opakovania**, kým neprejdú všetky ([`Poradie`] – Fisher–Yates, xorshift64*); nový kolobeh
//!   nezačne fotkou, ktorá bola práve posledná; poradie prežije ďalší šetrič, kým sa zoznam nezmení;
//! - **zmenšenie na rozmer obrazovky v obrazových bodoch** ([`rozmer_na_obrazovku`]: 1080p ≤ 1920 × 1080, 4K ≤
//!   3840 × 2160, pomer strán ostane, menšia fotka sa nezväčšuje): JPEG zmenšený už v DCT (1/2–1/8 – najviac, aby
//!   bol ešte aspoň rozmeru obrazovky), potom plošné priemerovanie v lineárnom svetle (`plagaty::zmensi_plosne`);
//!   **natočenie Exif** (`nahlad::na_zobrazenie`) a **dátum snímania** Exif `DateTimeOriginal` ([`datum_snimania`]);
//! - **na pozadí, v chlade** ([`SluzbaAlbumu`]): jedno vlákno s nízkou prioritou, spí na kanáli (žiadny časovač);
//!   pripravená je vždy len **ďalšia** fotka (nie album v RAM); krabička na cieli strážcu (tepelná brána ako plagáty
//!   H72) → ďalšia fotka sa nepripraví a terajšia ostane o interval dlhšie (pomalšie, po jednom);
//! - **karta len na čítanie:** oddiel pripojený len na čas zoznamu alebo čítania jedného súboru
//!   (`OddielKarty::otvor_na_datovom_citanie` – nič sa nevytvorí ani nezapíše);
//! - **súkromie:** mená a obsah fotiek nikdy do denníka ani zberača – len počty a časy
//!   (`TV šetrič: album – N fotiek na karte, fotka X ms (čítanie A, dekódovanie B, zmenšenie C)`);
//! - **pamäť (H101, nález kontroly 3):** PNG sa dekóduje celé (bez zmenšenia v dekodéri – 7000 × 7000 = +494 MB
//!   [F x86 VmHWM]), preto najviac [`NAJVIAC_PNG_BODOV`]; každá fotka aj podľa voľnej pamäte (`MemAvailable` –
//!   odhad [`odhad_pamate`] najviac polovica). Väčšia sa preskočí s riadkom v denníku – formát a Mpx, nikdy meno.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use orchidea_formaty::obraz::Limity;
use orchidea_tv::album::FotkaAlbumu;
use orchidea_tv::s3::Plagat;

use crate::plagaty::Teplo;

/// Priečinok albumu na 2. oddiele karty.
pub const PRIECINOK_ALBUMU: &str = "ORCHIDEA/ALBUM";
/// Najviac fotiek v zozname (ďalšie v poradí mien sa vynechajú – v denníku „aspoň“).
pub const NAJVIAC_FOTIEK: usize = 5000;
/// Najväčšia hĺbka podpriečinkov.
pub const NAJVIAC_HLBKA: usize = 8;
/// Najväčší súbor fotky, ktorý sa číta.
pub const NAJVIAC_BAJTOV: u64 = 48 << 20;
/// Koľko súborov sa najviac skúsi pri jednej žiadosti o fotku (chybné, posledná zobrazená).
const POKUSOV: usize = 8;

/// Limity dekodéra (ako plagáty – 50 Mpx).
fn limity() -> Limity {
    Limity { pixelov: 50_000_000, bajtov: 256 << 20, metadat: 8 << 20 }
}

/// **H101 (nález kontroly 3):** najviac obrazových bodov PNG – PNG sa dekóduje celé (JPEG zmenšený už v DCT), 16 Mpx
/// ≈ 160 MB (pokryje 4K a fotoaparát 12–16 Mpx); väčšie sa preskočí (RPi 3 B+ má 1 GB RAM).
pub const NAJVIAC_PNG_BODOV: u64 = 16_000_000;

/// **H101:** odhad pamäte (bajty) na dekódovanie fotky `sirka × vyska` – zmerané na x86 (VmHWM, nález kontroly 3):
/// PNG 7000 × 7000 → +494 MB (≈ 10 B na bod; 16-bitové vzorky 2×), JPEG 8000 × 6000 → +114 MB (≈ 2,5 B na bod
/// súboru).
pub fn odhad_pamate(format: orchidea_formaty::Format, sirka: usize, vyska: usize, bitov: u8) -> u64 {
    let bodov = sirka as u64 * vyska as u64;
    match format {
        orchidea_formaty::Format::Png => bodov.saturating_mul(if bitov > 8 { 20 } else { 10 }),
        _ => bodov.saturating_mul(5) / 2,
    }
}

/// **H101:** `MemAvailable` z textu `/proc/meminfo` v bajtoch (`None` = riadok chýba alebo je iný).
pub fn volna_z_meminfo(t: &str) -> Option<u64> {
    t.lines()
        .find_map(|r| r.strip_prefix("MemAvailable:")?.trim().strip_suffix("kB")?.trim().parse::<u64>().ok())
        .map(|kb| kb.saturating_mul(1024))
}

/// **H101:** voľná pamäť krabičky teraz (`MemAvailable`); `None` = nevedno (kontroluje sa len limit PNG).
fn volna_pamat() -> Option<u64> {
    volna_z_meminfo(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

/// **H101:** prečo sa fotka nepripravila.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preskok {
    /// iný formát alebo poškodený súbor
    Chybna,
    /// priveľká na pamäť: PNG nad [`NAJVIAC_PNG_BODOV`] alebo odhad nad polovicu voľnej pamäte – (PNG, Mpx, kvôli
    /// voľnej pamäti)
    Velka { png: bool, mpx: u64, pamat: bool },
}

impl Preskok {
    /// Riadok denníka – len formát a veľkosť, nikdy meno súboru.
    pub fn riadok(&self) -> Option<String> {
        let Preskok::Velka { png, mpx, pamat } = *self else { return None };
        Some(format!(
            "TV šetrič: album – fotka preskočená: {} {mpx} Mpx {}",
            if png { "PNG" } else { "JPEG" },
            if pamat {
                "– málo voľnej pamäte (H101)".to_string()
            } else {
                format!("nad limit PNG {} Mpx (H101)", NAJVIAC_PNG_BODOV / 1_000_000)
            }
        ))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// zoznam fotiek
// ---------------------------------------------------------------------------------------------------------------

/// Súbor je fotka albumu (JPEG, PNG podľa prípony; skryté súbory – napr. `._` z macOS – nie).
pub fn je_fotka(meno: &str) -> bool {
    if meno.starts_with('.') {
        return false;
    }
    let m = meno.to_ascii_lowercase();
    [".jpg", ".jpeg", ".jpe", ".png"].iter().any(|p| m.ends_with(p))
}

/// Zoznam fotiek albumu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ZoznamFotiek {
    /// cesty vzhľadom na priečinok albumu v poradí mien (priečinok po priečinku)
    pub fotky: Vec<PathBuf>,
    /// ďalšie fotky nad [`NAJVIAC_FOTIEK`] sa vynechali
    pub nad_limit: bool,
    /// priečinky, ktoré sa nedali čítať
    pub chyby: usize,
}

impl ZoznamFotiek {
    /// Odtlačok zoznamu (FNV-1a mien) – zmena zoznamu = nové poradie.
    pub fn odtlacok(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for f in &self.fotky {
            for b in f.as_os_str().as_encoded_bytes().iter().chain([&0u8]) {
                h = (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        h
    }
}

/// Fotky v priečinku `koren` a jeho podpriečinkoch (bez nasledovania odkazov); `koren`, ktorý nie je = prázdny.
pub fn zoznam_v(koren: &Path) -> ZoznamFotiek {
    let mut z = ZoznamFotiek::default();
    if !koren.is_dir() {
        return z;
    }
    // do hĺbky v poradí mien – priečinok po priečinku (poradie nezávisí od poradia položiek FAT)
    let mut zasobnik = vec![(PathBuf::new(), 0usize)];
    while let Some((rel, hlbka)) = zasobnik.pop() {
        let Ok(rd) = std::fs::read_dir(koren.join(&rel)) else {
            z.chyby += 1;
            continue;
        };
        let mut subory = Vec::new();
        let mut priecinky = Vec::new();
        for e in rd.flatten() {
            let Ok(t) = e.file_type() else { continue };
            let meno = e.file_name();
            let m = meno.to_string_lossy();
            if t.is_dir() && hlbka < NAJVIAC_HLBKA && !m.starts_with('.') {
                priecinky.push(rel.join(&meno));
            } else if t.is_file() && je_fotka(&m) {
                subory.push(rel.join(&meno));
            }
        }
        subory.sort();
        for s in subory {
            if z.fotky.len() >= NAJVIAC_FOTIEK {
                z.nad_limit = true;
                return z;
            }
            z.fotky.push(s);
        }
        priecinky.sort();
        zasobnik.extend(priecinky.into_iter().rev().map(|p| (p, hlbka + 1)));
    }
    z
}

/// Odkiaľ sú fotky: na krabičke karta ([`KartaAlbumu`]), v skúškach priečinok ([`PriecinokAlbumu`]).
pub trait ZdrojAlbumu: Send {
    /// Zoznam fotiek (karta pripojená len na čas zoznamu).
    fn zoznam(&self) -> io::Result<ZoznamFotiek>;
    /// Bajty jednej fotky (karta pripojená len na čas čítania).
    fn citaj(&self, cesta: &Path) -> io::Result<Vec<u8>>;
    /// **H191 (krok 1 návrhu H185):** popis obrázka na obrazovku (najviac 2 riadky – C
    /// [`orchidea_tv::album::RIADKOV_POPISU`]): tematické obrázky miesto, autor a licencia, filmy „Názov (rok)“.
    /// Predvolene nič – rodinný album (súkromné fotky) popis nemá. Popis ide len na TV, nikdy do denníka.
    fn popis(&self, _cesta: &Path) -> Vec<String> {
        Vec::new()
    }
    /// **H238:** názov filmu (šetrič Filmy – hodiny vpravo hore, názov vľavo dole podľa jazyka); predvolene nič.
    fn film(&self, _cesta: &Path) -> Option<orchidea_tv::album::NazovFilmu> {
        None
    }
    /// **H216 (vlastník 11. 12.: „orezať a prispôsobiť TV, nech zaberajú celú plochu“):** obrázok na celú obrazovku –
    /// stred sa oreže na pomer strán obrazovky (filmy zo servera médií); predvolene nie – rodinný album celý.
    fn vyplnit(&self) -> bool {
        false
    }
    /// **H240 (doplnok A 12. 12. 09:30 – umenie, H241):** celé dielo bez orezu na **tmavom pozadí** (nie rozmazané
    /// okraje z obrázka); predvolene nie.
    fn tmave_pozadie(&self) -> bool {
        false
    }
    /// **H483:** vlastné poradie zdroja (šetrič Filmy – vrecko bez opakovania uložené na karte): index ďalšej fotky
    /// zo `n` zoznamu; predvolene `None` = náhodné poradie albumu ([`Poradie`]).
    fn dalsi_index(&self, _n: usize) -> Option<usize> {
        None
    }
    /// **H483:** šetrič skončil – zdroj si uloží poradie; predvolene nič.
    fn koniec(&self) {}
}

/// **H240:** obrázok v strede plátna `sw × sh` s tmavým pozadím (celé dielo – [`ZdrojAlbumu::tmave_pozadie`]).
pub fn na_tmave_pozadie(p: &orchidea_tv::s3::Plagat, sw: usize, sh: usize) -> orchidea_tv::s3::Plagat {
    const TMAVA: u32 = 0x00_10_10_10;
    let mut body = vec![TMAVA; sw * sh];
    let (w, h) = (p.w.min(sw), p.h.min(sh));
    let (x0, y0) = ((sw - w) / 2, (sh - h) / 2);
    for y in 0..h {
        body[(y0 + y) * sw + x0..(y0 + y) * sw + x0 + w].copy_from_slice(&p.body[y * p.w..y * p.w + w]);
    }
    orchidea_tv::s3::Plagat { body, w: sw, h: sh }
}

/// Súbor najviac [`NAJVIAC_BAJTOV`].
fn citaj_subor(p: &Path) -> io::Result<Vec<u8>> {
    let f = std::fs::File::open(p)?;
    let dlzka = f.metadata()?.len();
    if dlzka > NAJVIAC_BAJTOV {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "fotka je priveľká"));
    }
    let mut v = Vec::with_capacity(dlzka as usize);
    f.take(NAJVIAC_BAJTOV).read_to_end(&mut v)?;
    Ok(v)
}

/// **H429 – fotorámik:** fotky z `ORCHIDEA/ALBUM` (H89, H241) **a** `ORCHIDEA/FOTKY` (prenos z telefónu alebo PC –
/// `albumy.rs`); albumy z `FOTKY/.skryte_vo_fotoramiku` sa vynechajú. Cesty vzhľadom na koreň oddielu `zaklad`
/// (`ORCHIDEA/ALBUM/…`, `ORCHIDEA/FOTKY/…`), spolu najviac [`NAJVIAC_FOTIEK`].
pub fn zoznam_fotoramiku(zaklad: &Path) -> ZoznamFotiek {
    let mut z = ZoznamFotiek::default();
    let fotky = crate::albumy::Druh::Fotky.koren();
    let skryte = crate::albumy::skryte_vo_fotoramiku(&zaklad.join(fotky));
    for koren in [PRIECINOK_ALBUMU, fotky] {
        let c = zoznam_v(&zaklad.join(koren));
        z.chyby += c.chyby;
        for f in c.fotky {
            let album = f.components().next().map(|k| k.as_os_str().to_string_lossy().into_owned());
            if koren == fotky && f.components().count() > 1 && album.is_some_and(|a| skryte.contains(&a)) {
                continue;
            }
            if z.fotky.len() >= NAJVIAC_FOTIEK {
                z.nad_limit = true;
                return z;
            }
            z.fotky.push(Path::new(koren).join(f));
        }
        z.nad_limit |= c.nad_limit;
    }
    z
}

/// Album na 2. oddiele karty tohto procesu (H429: `ORCHIDEA/ALBUM` aj `ORCHIDEA/FOTKY` – [`zoznam_fotoramiku`]).
pub struct KartaAlbumu(pub crate::s3::OddielKarty);

impl ZdrojAlbumu for KartaAlbumu {
    fn zoznam(&self) -> io::Result<ZoznamFotiek> {
        let o = self.0.otvor_na_datovom_citanie("")?;
        Ok(zoznam_fotoramiku(o.priecinok()))
    }

    fn citaj(&self, cesta: &Path) -> io::Result<Vec<u8>> {
        let o = self.0.otvor_na_datovom_citanie("")?;
        citaj_subor(&o.priecinok().join(cesta))
    }
}

/// Album v obyčajnom priečinku (skúšky).
#[cfg_attr(not(test), allow(dead_code))]
pub struct PriecinokAlbumu(pub PathBuf);

impl ZdrojAlbumu for PriecinokAlbumu {
    fn zoznam(&self) -> io::Result<ZoznamFotiek> {
        Ok(zoznam_v(&self.0))
    }

    fn citaj(&self, cesta: &Path) -> io::Result<Vec<u8>> {
        citaj_subor(&self.0.join(cesta))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// poradie – náhodne bez opakovania
// ---------------------------------------------------------------------------------------------------------------

/// Poradie fotiek: náhodná permutácia (Fisher–Yates), kým neprejdú všetky; potom nová.
#[derive(Debug, Clone)]
pub struct Poradie {
    zostava: Vec<u32>,
    stav: u64,
    posledna: Option<u32>,
    /// pre koľko fotiek a aký zoznam je permutácia
    zoznam: (usize, u64),
}

impl Poradie {
    pub fn nove(semienko: u64) -> Poradie {
        Poradie { zostava: Vec::new(), stav: semienko | 1, posledna: None, zoznam: (0, 0) }
    }

    /// xorshift64* (Marsaglia 2003; Vigna 2016).
    fn nahodne(&mut self) -> u64 {
        let mut x = self.stav;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.stav = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Ďalšia fotka z `n` (zoznam s odtlačkom `odtlacok`); iný zoznam = nová permutácia. `None` = žiadna fotka.
    pub fn dalsia(&mut self, n: usize, odtlacok: u64) -> Option<usize> {
        if n == 0 {
            return None;
        }
        if self.zoznam != (n, odtlacok) {
            self.zoznam = (n, odtlacok);
            self.zostava.clear();
            self.posledna = None;
        }
        if self.zostava.is_empty() {
            let mut v: Vec<u32> = (0..n as u32).collect();
            for i in (1..v.len()).rev() {
                let j = (self.nahodne() % (i as u64 + 1)) as usize;
                v.swap(i, j);
            }
            // berie sa od konca: nový kolobeh nezačne fotkou, ktorá bola práve posledná
            if v.len() > 1 && v.last().copied() == self.posledna {
                v.swap(0, n - 1);
            }
            self.zostava = v;
        }
        let i = self.zostava.pop()?;
        self.posledna = Some(i);
        Some(i as usize)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// fotka na obrazovku
// ---------------------------------------------------------------------------------------------------------------

/// Rozmer fotky `w × h`, ktorá sa zmestí do obrazovky `sw × sh` v obrazových bodoch (pomer strán ostane, menšia sa
/// nezväčšuje).
pub fn rozmer_na_obrazovku(w: usize, h: usize, sw: usize, sh: usize) -> (usize, usize) {
    let (w, h, sw, sh) = (w.max(1) as u64, h.max(1) as u64, sw.max(1) as u64, sh.max(1) as u64);
    if w <= sw && h <= sh {
        return (w as usize, h as usize);
    }
    if w * sh >= h * sw {
        // obmedzuje šírka
        (sw as usize, ((h * sw + w / 2) / w).clamp(1, sh) as usize)
    } else {
        (((w * sh + h / 2) / h).clamp(1, sw) as usize, sh as usize)
    }
}

/// Plagát zmenšený tak, aby sa zmestil do `sw × sh` (plošné priemerovanie v lineárnom svetle).
pub fn zmensi_na_obrazovku(p: &Plagat, sw: usize, sh: usize) -> Plagat {
    let (mut tw, _) = rozmer_na_obrazovku(p.w, p.h, sw, sh);
    if tw >= p.w {
        return p.clone();
    }
    // `zmensi_plosne` dopočíta výšku zaokrúhlením – nikdy nie vyššia ako obrazovka
    while tw > 1 && ((p.h as u64 * tw as u64 + p.w as u64 / 2) / p.w as u64) as usize > sh {
        tw -= 1;
    }
    crate::plagaty::zmensi_plosne(p, tw)
}

/// Dátum snímania z bloku Exif (TIFF): `DateTimeOriginal` (0x9003), inak `DateTimeDigitized` (0x9004) –
/// „RRRR:MM:DD hh:mm:ss“ (Exif 2.32, 4.6.5). Neplatný alebo nulový dátum = `None`.
pub fn datum_snimania(exif: &[u8]) -> Option<(u16, u8, u8)> {
    let e = orchidea_formaty::exif::rozober(exif)?;
    let p = [36867u16, 36868]
        .iter()
        .find_map(|z| e.exif.iter().find(|p| p.znacka == *z && p.typ == 2 && p.hodnota.len() >= 10))?;
    let t = std::str::from_utf8(&p.hodnota[..10]).ok()?;
    let mut c = t.split([':', '-']);
    let rok: u16 = c.next()?.trim().parse().ok()?;
    let mesiac: u8 = c.next()?.trim().parse().ok()?;
    let den: u8 = c.next()?.trim().parse().ok()?;
    ((1900..=2100).contains(&rok) && (1..=12).contains(&mesiac) && (1..=31).contains(&den))
        .then_some((rok, mesiac, den))
}

/// Časy prípravy jednej fotky.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Casy {
    pub citanie: Duration,
    pub dekodovanie: Duration,
    pub zmensenie: Duration,
}

impl Casy {
    pub fn spolu(&self) -> Duration {
        self.citanie + self.dekodovanie + self.zmensenie
    }
}

/// **Fotka pre obrazovku `sw × sh`** z bajtov súboru (JPEG, PNG): natočená podľa Exif, zmenšená, aby sa zmestila
/// do obrazovky, s dátumom snímania. Vráti aj časy dekódovania a zmenšenia. H101: `volna` – voľná pamäť
/// (`MemAvailable`); PNG nad [`NAJVIAC_PNG_BODOV`] a fotka s odhadom ([`odhad_pamate`]) nad polovicu voľnej pamäte
/// sa nedekóduje ([`Preskok::Velka`]).
#[cfg(test)]
pub fn priprav_fotku(
    data: &[u8],
    sw: usize,
    sh: usize,
    volna: Option<u64>,
) -> Result<(FotkaAlbumu, Duration, Duration), Preskok> {
    priprav_obrazok(data, sw, sh, volna, false)
}

/// **H216:** ako [`priprav_fotku`]; `vyplnit` – na celú obrazovku (stred orezaný na pomer strán `sw × sh`,
/// [`orez_na_pomer`]).
pub fn priprav_obrazok(
    data: &[u8],
    sw: usize,
    sh: usize,
    volna: Option<u64>,
    vyplnit: bool,
) -> Result<(FotkaAlbumu, Duration, Duration), Preskok> {
    use orchidea_formaty::Format;
    let t = Instant::now();
    let format = orchidea_formaty::rozpoznaj(data).ok_or(Preskok::Chybna)?;
    if !matches!(format, Format::Jpeg | Format::Png) {
        return Err(Preskok::Chybna);
    }
    let popis = orchidea_formaty::citaj_popis(data, &limity()).map_err(|_| Preskok::Chybna)?;
    // H101: priveľká fotka sa nedekóduje (PNG celé – stovky MB)
    let png = format == Format::Png;
    let bodov = popis.sirka as u64 * popis.vyska as u64;
    let pamat = volna.is_some_and(|v| odhad_pamate(format, popis.sirka, popis.vyska, popis.bitov) > v / 2);
    if pamat || (png && bodov > NAJVIAC_PNG_BODOV) {
        return Err(Preskok::Velka { png, mpx: bodov.div_ceil(1_000_000), pamat });
    }
    dekoduj_fotku(data, format, &popis, t, (sw, sh), vyplnit).ok_or(Preskok::Chybna)
}

/// **H216:** rozmer obrázka `w × h` zmenšeného tak, aby **pokryl** `sw × sh` (nezväčšuje sa) – pre zmenšenie
/// v DCT pri [`ZdrojAlbumu::vyplnit`].
pub fn rozmer_pokryt(w: usize, h: usize, sw: usize, sh: usize) -> (usize, usize) {
    let (w, h, sw, sh) = (w.max(1) as u64, h.max(1) as u64, sw.max(1) as u64, sh.max(1) as u64);
    if w <= sw || h <= sh {
        return (w as usize, h as usize);
    }
    if w * sh >= h * sw {
        // širší ako obrazovka – obmedzuje výška
        (((w * sh).div_ceil(h)) as usize, sh as usize)
    } else {
        (sw as usize, ((h * sw).div_ceil(w)) as usize)
    }
}

/// **H225:** obrázok zväčšený na presne `sw × sh` dvojlineárnou interpoláciou (stredy bodov zarovnané – ako
/// zväčšovač obvodu obrazu; pevná čiarka 16.16, kanály 0xRRGGBB). Raz na obrázok šetriča (nie pri každom snímku).
pub fn zvacsi_na(p: &Plagat, sw: usize, sh: usize) -> Plagat {
    let (sw, sh) = (sw.max(1), sh.max(1));
    if p.w == 0 || p.h == 0 || p.body.len() < p.w * p.h {
        return Plagat { body: vec![0; sw * sh], w: sw, h: sh };
    }
    // poloha stredu cieľového bodu v zdroji: (x + ½) · w / sw − ½ (16.16), orezaná na okraj
    let os = |n: usize, z: usize| -> Vec<(usize, usize, u32)> {
        (0..n)
            .map(|i| {
                let f = (((2 * i + 1) as i64 * z as i64 * 65_536) / (2 * n) as i64 - 32_768).max(0);
                let a = ((f >> 16) as usize).min(z - 1);
                let b = (a + 1).min(z - 1);
                (a, b, if a == b { 0 } else { (f & 0xFFFF) as u32 })
            })
            .collect()
    };
    let (xs, ys) = (os(sw, p.w), os(sh, p.h));
    let zmiesaj = |c0: u32, c1: u32, t: u32| -> u32 {
        let mut v = 0u32;
        for posun in [16u32, 8, 0] {
            let (a, b) = ((c0 >> posun) & 0xFF, (c1 >> posun) & 0xFF);
            let k = (a * (65_536 - t) + b * t + 32_768) >> 16;
            v |= k.min(255) << posun;
        }
        v
    };
    let mut body = Vec::with_capacity(sw * sh);
    for &(y0, y1, ty) in &ys {
        let (r0, r1) = (&p.body[y0 * p.w..(y0 + 1) * p.w], &p.body[y1 * p.w..(y1 + 1) * p.w]);
        for &(x0, x1, tx) in &xs {
            let hore = zmiesaj(r0[x0], r0[x1], tx);
            let dole = zmiesaj(r1[x0], r1[x1], tx);
            body.push(zmiesaj(hore, dole, ty));
        }
    }
    Plagat { body, w: sw, h: sh }
}

/// **H216:** stred obrázka orezaný na pomer strán `sw : sh` (celá obrazovka bez pásov); rovnaký pomer = bez zmeny.
pub fn orez_na_pomer(p: &Plagat, sw: usize, sh: usize) -> Plagat {
    let (w, h, sw, sh) = (p.w as u64, p.h as u64, sw.max(1) as u64, sh.max(1) as u64);
    let (nw, nh) = if w * sh > h * sw { ((h * sw / sh).max(1), h) } else { (w, (w * sh / sw).max(1)) };
    if nw == w && nh == h {
        return p.clone();
    }
    let (x0, y0) = (((w - nw) / 2) as usize, ((h - nh) / 2) as usize);
    let (nw, nh) = (nw as usize, nh as usize);
    let mut body = Vec::with_capacity(nw * nh);
    for y in y0..y0 + nh {
        body.extend_from_slice(&p.body[y * p.w + x0..y * p.w + x0 + nw]);
    }
    Plagat { body, w: nw, h: nh }
}

/// Dekódovanie, natočenie a zmenšenie fotky (`popis` – z [`orchidea_formaty::citaj_popis`]).
fn dekoduj_fotku(
    data: &[u8],
    format: orchidea_formaty::Format,
    popis: &orchidea_formaty::obraz::Popis,
    t: Instant,
    (sw, sh): (usize, usize),
    vyplnit: bool,
) -> Option<(FotkaAlbumu, Duration, Duration)> {
    use orchidea_formaty::{Format, jpeg};
    let datum = popis.metadata.exif.as_deref().and_then(datum_snimania);
    // cieľ na obrazovke (po natočení) a v polohe súboru (pred natočením – natočenie 5–8 vymení osi)
    let otocena = (5..=8).contains(&popis.metadata.natocenie);
    let (dw, dh) = if otocena { (popis.vyska, popis.sirka) } else { (popis.sirka, popis.vyska) };
    // H216: na celú obrazovku – zmenšenie v DCT len tak, aby obrázok ešte pokryl obrazovku (potom orez)
    let (tw, th) = if vyplnit { rozmer_pokryt(dw, dh, sw, sh) } else { rozmer_na_obrazovku(dw, dh, sw, sh) };
    let (cw, ch) = if otocena { (th, tw) } else { (tw, th) };
    let o = match format {
        Format::Jpeg => {
            let mierka = [8, 4, 2, 1]
                .into_iter()
                .find(|&m| popis.sirka / m >= cw && popis.vyska / m >= ch)
                .unwrap_or(1);
            jpeg::citaj_zmensene(data, &limity(), mierka).ok()?
        }
        _ => orchidea_formaty::citaj(data, &limity()).ok()?,
    };
    let o = orchidea_formaty::nahlad::na_zobrazenie(o).ok()?;
    let p = crate::plagaty::na_body(&o)?;
    let dekodovanie = t.elapsed();
    let t = Instant::now();
    let p = if vyplnit { orez_na_pomer(&p, sw, sh) } else { p };
    // H225: na celú obrazovku aj menší obrázok (pozadie S3 z náhľadu servera) – zväčší sa na plátno raz tu, nie
    // obvodom obrazu z polovičného buffra
    let p = if vyplnit && (p.w < sw || p.h < sh) {
        zvacsi_na(&p, sw, sh)
    } else {
        zmensi_na_obrazovku(&p, sw, sh)
    };
    // H191: popis dá zdroj ([`ZdrojAlbumu::popis`]) – súbor sám nie (album: súkromné fotky bez popisu)
    Some((FotkaAlbumu { obraz: p, datum, popis: Vec::new(), film: None }, dekodovanie, t.elapsed()))
}

/// **H216 (vlastník 9. 12., bod 41c – zmena po 2 h … týždni):** obrázok obdobia – index z čísla obdobia a odtlačku
/// zoznamu (zmiešanie SplitMix64): to isté obdobie a ten istý zoznam = ten istý obrázok aj po ďalšom spustení
/// šetriča či reštarte; susedné obdobia rôzne obrázky (rozptýlené, nie po rade).
pub fn index_obdobia(obdobie: i64, odtlacok: u64, n: usize) -> usize {
    let mut z = (obdobie as u64) ^ odtlacok.rotate_left(17);
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z % n.max(1) as u64) as usize
}

// ---------------------------------------------------------------------------------------------------------------
// služba na pozadí
// ---------------------------------------------------------------------------------------------------------------

/// Príkaz pre vlákno albumu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrikazAlbumu {
    /// šetrič začal: zoznam fotiek z karty a prvá fotka pre obrazovku `sirka × vyska` (obrazové body); **H216:**
    /// `obdobie` – „Obrázok každých“ ≥ 2 h: obrázok určený obdobím ([`index_obdobia`] – v tom istom období ten istý)
    Zacni { sirka: usize, vyska: usize, obdobie: Option<i64> },
    /// ďalšia fotka (interval z nastavení)
    Dalsia,
    /// **H216:** obrázok nového obdobia (dlhý interval) – bez prípravy vopred (do ďalšieho sú hodiny)
    Obdobie(i64),
    /// šetrič skončil – pripravená fotka preč z RAM, riadok do denníka
    Koniec,
}

/// Správa vlákna albumu pre Domov.
#[derive(Debug)]
pub enum SpravaAlbumu {
    /// ďalšia fotka
    Fotka(Box<FotkaAlbumu>),
    /// na karte nie je žiadna fotka (alebo sa žiadna nedá prečítať) – Domov ukáže šetrič Nočná orchidea (H94)
    Ziadna,
}

/// Štatistika jedného šetriča (len počty a časy).
#[derive(Debug, Clone, Default)]
struct Statistika {
    fotiek: usize,
    spolu: Casy,
    najdlhsie: Duration,
    chybnych: usize,
    /// H101: priveľké na pamäť (preskočené)
    velkych: usize,
    v_teple: usize,
    /// **H225:** rozmer posledného zdrojového obrázka (pred zmenšením či zväčšením) – do riadku denníka
    zdroj: (usize, usize),
}

/// Vlákno albumu.
struct Vlakno {
    zdroj: Box<dyn ZdrojAlbumu>,
    teplo: Teplo,
    zoznam: ZoznamFotiek,
    odtlacok: u64,
    poradie: Poradie,
    rozmer: (usize, usize),
    /// vždy len ďalšia fotka
    pripravena: Option<(FotkaAlbumu, Casy)>,
    /// posledná pripravená fotka (index) – po chybnom súbore na konci kolobehu sa hneď nezopakuje
    posledna: Option<usize>,
    stat: Statistika,
    posli: Box<dyn Fn(SpravaAlbumu) + Send>,
    zaznam: Box<dyn Fn(String) + Send>,
    /// H101: voľná pamäť (`MemAvailable`) pred každou fotkou
    volna: fn() -> Option<u64>,
    /// **H164:** album s jedinou fotkou – pripravená fotka (zmenšená) na ďalšie „Fotka každých“ bez čítania karty
    /// a dekódovania; `None` mimo šetriča a pri viac fotkách
    jedina: Option<FotkaAlbumu>,
    /// **H216:** obdobie dlhého intervalu (≥ 2 h) – obrázok určený obdobím, nič vopred
    obdobie: Option<i64>,
    /// **H225:** intervalov za sebou bez nového obrázka pre teplo nad stropom strážcu (najviac jeden)
    odlozene_za_sebou: usize,
}

/// **H225:** strop strážcu nad jeho cieľom (`strazca::Profil` – vždy cieľ + 10 °C: TV krabička 55/65, RPi 4/5 65/75).
pub const STROP_NAD_CIELOM: f64 = 10.0;

impl Vlakno {
    /// Krabička na cieli strážcu (tepelná brána ako plagáty H72) – nič vopred.
    fn teplo(&self) -> bool {
        (self.teplo.citaj)().is_some_and(|t| t >= self.teplo.ciel)
    }

    /// **H225:** krabička nad stropom strážcu (cieľ + [`STROP_NAD_CIELOM`]) – nový obrázok najviac každý druhý interval.
    fn nad_stropom(&self) -> bool {
        (self.teplo.citaj)().is_some_and(|t| t >= self.teplo.ciel + STROP_NAD_CIELOM)
    }

    /// Pripraví ďalšiu fotku podľa poradia (chybný súbor = ďalší, najviac [`POKUSOV`]); len počty, nikdy mená.
    /// H101: priveľká fotka sa preskočí – riadok do denníka pri prvej v šetriči (formát a Mpx), potom len počet.
    fn priprav(&mut self) -> Option<(FotkaAlbumu, Casy)> {
        self.priprav_v(None)
    }

    /// H216: `obdobie` – prvý pokus je obrázok obdobia ([`index_obdobia`]), ďalšie (chybný súbor) po poradí.
    fn priprav_v(&mut self, obdobie: Option<i64>) -> Option<(FotkaAlbumu, Casy)> {
        let n = self.zoznam.fotky.len();
        let mut prvy = obdobie.map(|o| index_obdobia(o, self.odtlacok, n));
        for _ in 0..POKUSOV.min(2 * n + 1) {
            let i = match prvy.take() {
                Some(i) => i,
                None => match self.zdroj.dalsi_index(n) {
                    Some(i) if i < n => i,
                    _ => self.poradie.dalsia(n, self.odtlacok)?,
                },
            };
            if n > 1 && Some(i) == self.posledna && obdobie.is_none() {
                continue;
            }
            let t = Instant::now();
            let data = self.zdroj.citaj(&self.zoznam.fotky[i]);
            let citanie = t.elapsed();
            let Ok(d) = data else {
                self.stat.chybnych += 1;
                continue;
            };
            // H225: rozmer zdroja do denníka (pozadia S3 z náhľadu servera bývajú menšie ako obrazovka)
            let zdroj = orchidea_formaty::citaj_popis(&d, &limity()).map_or((0, 0), |p| (p.sirka, p.vyska));
            match priprav_obrazok(&d, self.rozmer.0, self.rozmer.1, (self.volna)(), self.zdroj.vyplnit()) {
                Ok((mut f, dekodovanie, zmensenie)) => {
                    self.posledna = Some(i);
                    self.stat.zdroj = zdroj;
                    // H191: popis od zdroja (album nič)
                    f.popis = self.zdroj.popis(&self.zoznam.fotky[i]);
                    f.film = self.zdroj.film(&self.zoznam.fotky[i]);
                    // H240: celé dielo na tmavom pozadí (umenie)
                    if self.zdroj.tmave_pozadie() {
                        f.obraz = na_tmave_pozadie(&f.obraz, self.rozmer.0, self.rozmer.1);
                    }
                    return Some((f, Casy { citanie, dekodovanie, zmensenie }));
                }
                Err(Preskok::Chybna) => self.stat.chybnych += 1,
                Err(p) => {
                    if self.stat.velkych == 0
                        && let Some(r) = p.riadok()
                    {
                        (self.zaznam)(r);
                    }
                    self.stat.velkych += 1;
                }
            }
        }
        None
    }

    fn odovzdaj(&mut self, f: FotkaAlbumu, c: Casy) {
        // H164: jediná fotka albumu ostane pripravená – ďalšia „Fotka každých“ ju pošle znova bez karty a dekódovania
        if self.zoznam.fotky.len() == 1 {
            self.jedina = Some(f.clone());
        }
        self.stat.fotiek += 1;
        self.stat.spolu.citanie += c.citanie;
        self.stat.spolu.dekodovanie += c.dekodovanie;
        self.stat.spolu.zmensenie += c.zmensenie;
        self.stat.najdlhsie = self.stat.najdlhsie.max(c.spolu());
        (self.posli)(SpravaAlbumu::Fotka(Box::new(f)));
    }

    /// Ďalšia fotka vopred – len mimo tepla; H164: pri jedinej fotke nie (je pripravená – [`Vlakno::jedina`]).
    fn vopred(&mut self) {
        if self.pripravena.is_none() && self.jedina.is_none() && !self.teplo() {
            self.pripravena = self.priprav();
        }
    }

    fn zacni(&mut self, sirka: usize, vyska: usize, obdobie: Option<i64>) {
        self.rozmer = (sirka.max(1), vyska.max(1));
        self.obdobie = obdobie;
        self.pripravena = None;
        self.odlozene_za_sebou = 0;
        // H164: nový šetrič – karta sa mohla zmeniť, jediná fotka sa prečíta znova
        self.jedina = None;
        self.stat = Statistika::default();
        let t = Instant::now();
        self.zoznam = match self.zdroj.zoznam() {
            Ok(z) => z,
            Err(e) => {
                (self.zaznam)(format!(
                    "TV šetrič: album – karta sa nedá čítať ({:?}) – Nočná orchidea",
                    e.kind()
                ));
                (self.posli)(SpravaAlbumu::Ziadna);
                return;
            }
        };
        let zoznam_ms = t.elapsed().as_millis();
        self.odtlacok = self.zoznam.odtlacok();
        let n = self.zoznam.fotky.len();
        if n == 0 {
            (self.zaznam)(format!(
                "TV šetrič: album – na karte nie je žiadna fotka ({PRIECINOK_ALBUMU}/) – Nočná orchidea"
            ));
            (self.posli)(SpravaAlbumu::Ziadna);
            return;
        }
        let mut r = format!(
            "TV šetrič: album – {}{n} fotiek na karte (zoznam {zoznam_ms} ms{})",
            if self.zoznam.nad_limit { "aspoň " } else { "" },
            if self.zoznam.chyby > 0 {
                format!(", nečitateľné priečinky {}", self.zoznam.chyby)
            } else {
                String::new()
            }
        );
        match self.priprav_v(obdobie) {
            Some((f, c)) => {
                r += &format!(
                    ", fotka {} ms (čítanie {}, dekódovanie {}, zmenšenie {} ms) {}×{} (zdroj {}×{})",
                    c.spolu().as_millis(),
                    c.citanie.as_millis(),
                    c.dekodovanie.as_millis(),
                    c.zmensenie.as_millis(),
                    f.obraz.w,
                    f.obraz.h,
                    self.stat.zdroj.0,
                    self.stat.zdroj.1
                );
                (self.zaznam)(r);
                self.odovzdaj(f, c);
                // H216: dlhý interval – nič vopred (ďalší obrázok až o hodiny, nie v RAM celý čas)
                if self.obdobie.is_none() {
                    self.vopred();
                }
            }
            None => {
                (self.zaznam)(format!(
                    "{r} – žiadna sa nedá prečítať (chybné súbory {}, priveľké {}) – Nočná orchidea",
                    self.stat.chybnych, self.stat.velkych
                ));
                (self.posli)(SpravaAlbumu::Ziadna);
            }
        }
    }

    fn dalsia(&mut self) {
        if self.zoznam.fotky.is_empty() {
            return;
        }
        // H164: jediná fotka – tá istá znova (obrazovka ju posunie proti vypáleniu – C `album::posun`), bez čítania
        // karty a dekódovania (predtým každých N s celé znova – teplo naprázdno)
        if let Some(f) = &self.jedina {
            (self.posli)(SpravaAlbumu::Fotka(Box::new(f.clone())));
            return;
        }
        // H225 (skúška 11. 12. na 02: „po 30 s … ten prvý stojí“ – 20:24 `odložené v teple 6`, krabička 63–70 °C pri
        // cieli 55 °C): v teple sa obrázok pripraví až teraz (nič vopred), ale **zmení sa**; len nad stropom strážcu
        // najviac jeden interval za sebou ostane terajší (predtým v teple nikdy – na X96 v Domove stále nad cieľom)
        let f = match self.pripravena.take() {
            Some(x) => Some(x),
            None if self.nad_stropom() && self.odlozene_za_sebou == 0 => {
                self.stat.v_teple += 1;
                self.odlozene_za_sebou += 1;
                None
            }
            None => self.priprav(),
        };
        if let Some((f, c)) = f {
            self.odlozene_za_sebou = 0;
            self.odovzdaj(f, c);
        }
        self.vopred();
    }

    /// **H216:** obrázok nového obdobia (dlhý interval); jediná fotka – tá istá bez dekódovania; v teple ostane
    /// terajší (ďalší pokus o ďalšie obdobie). H219: to isté obdobie znova (hodinové budenie hostiteľa, prechod
    /// SELČ → SEČ) – nič (ten istý obrázok sa nečíta ani nedekóduje znova).
    fn obdobie(&mut self, o: i64) {
        if self.obdobie == Some(o) {
            return;
        }
        self.obdobie = Some(o);
        if self.zoznam.fotky.is_empty() {
            return;
        }
        if let Some(f) = &self.jedina {
            (self.posli)(SpravaAlbumu::Fotka(Box::new(f.clone())));
            return;
        }
        // H225: nad stropom strážcu (nie už nad cieľom – X96 je v Domove stále nad ním)
        if self.nad_stropom() {
            self.stat.v_teple += 1;
            return;
        }
        if let Some((f, c)) = self.priprav_v(Some(o)) {
            self.odovzdaj(f, c);
        }
    }

    fn koniec(&mut self) {
        self.zdroj.koniec();
        self.pripravena = None;
        self.jedina = None;
        self.obdobie = None;
        let s = std::mem::take(&mut self.stat);
        if s.fotiek > 0 {
            let n = s.fotiek as u32;
            (self.zaznam)(format!(
                "TV šetrič: album koniec – fotiek {}, priemer {} ms (čítanie {}, dekódovanie {}, zmenšenie {} ms), \
                 najdlhšie {} ms; chybné súbory {}, priveľké {}, odložené v teple {}",
                s.fotiek,
                (s.spolu.spolu() / n).as_millis(),
                (s.spolu.citanie / n).as_millis(),
                (s.spolu.dekodovanie / n).as_millis(),
                (s.spolu.zmensenie / n).as_millis(),
                s.najdlhsie.as_millis(),
                s.chybnych,
                s.velkych,
                s.v_teple
            ));
        }
    }
}

/// **Služba albumu** – vlákno s nízkou prioritou; bez príkazu spí na kanáli.
pub struct SluzbaAlbumu {
    tx: mpsc::Sender<PrikazAlbumu>,
}

impl SluzbaAlbumu {
    /// Spustí vlákno: `posli` – fotky pre Domov, `zaznam` – riadky denníka (len počty a časy).
    pub fn spusti(
        zdroj: Box<dyn ZdrojAlbumu>,
        teplo: Teplo,
        posli: Box<dyn Fn(SpravaAlbumu) + Send>,
        zaznam: Box<dyn Fn(String) + Send>,
    ) -> io::Result<SluzbaAlbumu> {
        let (tx, rx) = mpsc::channel::<PrikazAlbumu>();
        let semienko = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x5eed, |d| d.as_nanos() as u64)
            ^ u64::from(std::process::id()).rotate_left(32);
        std::thread::Builder::new().name("album".into()).spawn(move || {
            let _ = crate::sys::nizka_priorita();
            let mut v = Vlakno {
                zdroj,
                teplo,
                zoznam: ZoznamFotiek::default(),
                odtlacok: 0,
                poradie: Poradie::nove(semienko),
                rozmer: (1920, 1080),
                pripravena: None,
                posledna: None,
                stat: Statistika::default(),
                posli,
                zaznam,
                volna: volna_pamat,
                jedina: None,
                obdobie: None,
                odlozene_za_sebou: 0,
            };
            while let Ok(p) = rx.recv() {
                match p {
                    PrikazAlbumu::Zacni { sirka, vyska, obdobie } => v.zacni(sirka, vyska, obdobie),
                    PrikazAlbumu::Dalsia => v.dalsia(),
                    PrikazAlbumu::Obdobie(o) => v.obdobie(o),
                    PrikazAlbumu::Koniec => v.koniec(),
                }
            }
        })?;
        Ok(SluzbaAlbumu { tx })
    }

    pub fn posli(&self, p: PrikazAlbumu) {
        let _ = self.tx.send(p);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Čakanie na správu vlákna šetriča v skúškach. Vlákno beží s najnižšou prioritou (nice 19, `sys::nizka_priorita`)
    /// – pri súbežných skúškach na slabom stroji (CI ARM64 1 GB, 4 vlákna skúšok) dostane len zlomok procesora a 20 s
    /// nestačilo (25. 12. 2026). Úspešná skúška nečaká dlhšie – `recv_timeout` sa vráti hneď po správe.
    const CAKANIE_POZADIA: Duration = Duration::from_secs(120);
    use orchidea_formaty::exif::{Exif, Polozka};
    use orchidea_formaty::obraz::{Model, Obraz, Vzorky};

    fn docasny(meno: &str) -> PathBuf {
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = std::env::temp_dir().join(format!("klic-h89-{meno}-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// JPEG `w × h` (farebný prechod), voliteľne s natočením Exif a dátumom snímania.
    fn jpeg(w: usize, h: usize, natocenie: Option<u16>, datum: Option<&str>) -> Vec<u8> {
        let mut v = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                v.extend([(x * 255 / w) as u8, (y * 255 / h) as u8, 128]);
            }
        }
        let mut o = Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(v)).unwrap();
        let mut e = Exif::default();
        if let Some(n) = natocenie {
            e.ifd0.push(Polozka { znacka: 274, typ: 3, pocet: 1, hodnota: n.to_le_bytes().to_vec() });
        }
        if let Some(d) = datum {
            let mut b = d.as_bytes().to_vec();
            b.push(0);
            e.exif.push(Polozka { znacka: 36867, typ: 2, pocet: b.len() as u32, hodnota: b });
        }
        if natocenie.is_some() || datum.is_some() {
            o.metadata.exif = Some(e.zapis());
        }
        let n = orchidea_formaty::jpeg::NastavenieJpeg { kvalita: 80, ..Default::default() };
        orchidea_formaty::jpeg::zapis(&o, &n).unwrap()
    }

    #[test]
    fn h89_zoznam_fotiek_v_priecinkoch() {
        assert!(je_fotka("a.JPG") && je_fotka("b.jpeg") && je_fotka("c.Png") && je_fotka("d.jpe"));
        assert!(!je_fotka("._a.jpg") && !je_fotka("film.mkv") && !je_fotka("jpg"));
        let d = docasny("zoznam");
        std::fs::create_dir_all(d.join("2024/leto")).unwrap();
        std::fs::create_dir_all(d.join(".skryty")).unwrap();
        for f in ["b.jpg", "A.png", "pozn.txt", "._b.jpg", "2024/c.jpeg", "2024/leto/d.JPG", ".skryty/e.jpg"]
        {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        let z = zoznam_v(&d);
        let mena: Vec<String> = z.fotky.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        assert_eq!(mena, ["A.png", "b.jpg", "2024/c.jpeg", "2024/leto/d.JPG"]);
        assert!(!z.nad_limit && z.chyby == 0);
        assert_eq!(z.odtlacok(), zoznam_v(&d).odtlacok());
        assert_eq!(zoznam_v(&d.join("nie-je")), ZoznamFotiek::default(), "bez priečinka prázdny");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H429 – fotorámik:** `ALBUM` aj `FOTKY`, skryté albumy z `FOTKY/.skryte_vo_fotoramiku` nie (voľné fotky
    /// priamo vo `FOTKY` áno).
    #[test]
    fn h429_fotoramik_album_aj_fotky_bez_skrytych() {
        let d = docasny("fotoramik");
        for f in [
            "ORCHIDEA/ALBUM/a.jpg",
            "ORCHIDEA/FOTKY/z_telefonu/b.jpg",
            "ORCHIDEA/FOTKY/sukromne/c.jpg",
            "ORCHIDEA/FOTKY/d.jpg",
        ] {
            std::fs::create_dir_all(d.join(f).parent().unwrap()).unwrap();
            std::fs::write(d.join(f), b"x").unwrap();
        }
        std::fs::write(d.join("ORCHIDEA/FOTKY/.skryte_vo_fotoramiku"), "sukromne\n").unwrap();
        let mena: Vec<String> =
            zoznam_fotoramiku(&d).fotky.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        assert_eq!(mena, ["ORCHIDEA/ALBUM/a.jpg", "ORCHIDEA/FOTKY/d.jpg", "ORCHIDEA/FOTKY/z_telefonu/b.jpg"]);
        assert_eq!(PriecinokAlbumu(d.clone()).citaj(Path::new(&mena[2])).unwrap(), b"x");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Náhodne bez opakovania: v každom kolobehu každá fotka raz; kolobeh nezačne poslednou; iný zoznam = nový.
    #[test]
    fn h89_poradie_nahodne_bez_opakovania() {
        let mut p = Poradie::nove(42);
        let n = 7;
        let mut predosla = None;
        let mut kolobehy = Vec::new();
        for _ in 0..20 {
            let mut v: Vec<usize> = (0..n).map(|_| p.dalsia(n, 1).unwrap()).collect();
            assert_ne!(Some(v[0]), predosla, "kolobeh nezačne fotkou, ktorá bola práve posledná");
            predosla = v.last().copied();
            kolobehy.push(v.clone());
            v.sort();
            assert_eq!(v, (0..n).collect::<Vec<_>>(), "každá fotka raz");
        }
        assert!(kolobehy.windows(2).any(|w| w[0] != w[1]), "poradie sa mení");
        assert!(kolobehy.iter().any(|k| *k != (0..n).collect::<Vec<_>>()), "nie po poradí");
        // iný zoznam (pridaná fotka) – nová permutácia nad novým počtom
        let mut v: Vec<usize> = (0..n + 1).map(|_| p.dalsia(n + 1, 2).unwrap()).collect();
        v.sort();
        assert_eq!(v, (0..n + 1).collect::<Vec<_>>());
        assert_eq!(p.dalsia(0, 3), None);
        let mut jedna = Poradie::nove(1);
        assert_eq!((jedna.dalsia(1, 9), jedna.dalsia(1, 9)), (Some(0), Some(0)));
    }

    /// Zmenšenie na rozmer obrazovky v obrazových bodoch – 1080p aj 4K, pomer strán ostane, menšia sa nezväčší.
    #[test]
    fn h89_rozmer_na_obrazovku() {
        assert_eq!(rozmer_na_obrazovku(4000, 3000, 1920, 1080), (1440, 1080));
        assert_eq!(rozmer_na_obrazovku(4000, 3000, 3840, 2160), (2880, 2160));
        assert_eq!(rozmer_na_obrazovku(6000, 4000, 3840, 2160), (3240, 2160));
        assert_eq!(rozmer_na_obrazovku(4000, 1000, 1920, 1080), (1920, 480), "panoráma");
        assert_eq!(rozmer_na_obrazovku(1080, 1920, 1920, 1080), (608, 1080), "na výšku");
        assert_eq!(rozmer_na_obrazovku(800, 600, 1920, 1080), (800, 600), "menšia sa nezväčšuje");
        for (w, h) in [(4000, 3000), (3000, 4000), (5000, 1000), (1000, 7000), (1921, 1081), (3841, 2159)] {
            for (sw, sh) in [(1920, 1080), (3840, 2160)] {
                let (a, b) = rozmer_na_obrazovku(w, h, sw, sh);
                assert!(a <= sw && b <= sh, "{w}×{h} → {a}×{b}");
                if w > sw || h > sh {
                    assert!(a == sw || b == sh, "väčšia vyplní šírku alebo výšku: {w}×{h} → {a}×{b}");
                } else {
                    assert_eq!((a, b), (w, h));
                }
                let pomer = (a as f64 / b as f64) / (w as f64 / h as f64);
                assert!((pomer - 1.0).abs() < 0.01, "pomer strán {w}×{h} → {a}×{b}");
            }
        }
    }

    #[test]
    fn h89_datum_snimania_z_exif() {
        let e = |t: &str| {
            let mut b = t.as_bytes().to_vec();
            b.push(0);
            Exif {
                exif: vec![Polozka { znacka: 36867, typ: 2, pocet: b.len() as u32, hodnota: b }],
                ..Default::default()
            }
            .zapis()
        };
        assert_eq!(datum_snimania(&e("2019:07:14 10:20:30")), Some((2019, 7, 14)));
        assert_eq!(datum_snimania(&e("0000:00:00 00:00:00")), None);
        assert_eq!(datum_snimania(&e("    :  :     :  :  ")), None);
        assert_eq!(datum_snimania(&Exif::default().zapis()), None);
        assert_eq!(datum_snimania(b"nie je exif"), None);
    }

    /// Fotka z JPEG: zmestí sa do 1080p aj 4K v obrazových bodoch, pomer strán, natočenie Exif, dátum.
    #[test]
    fn h89_fotka_na_obrazovku_1080p_a_4k() {
        let d = jpeg(4800, 1200, None, Some("2021:12:24 18:00:00"));
        let (f, _, _) = priprav_fotku(&d, 1920, 1080, None).unwrap();
        assert_eq!((f.obraz.w, f.obraz.h, f.datum), (1920, 480, Some((2021, 12, 24))));
        assert_eq!(f.obraz.body.len(), 1920 * 480);
        let (f, _, _) = priprav_fotku(&d, 3840, 2160, None).unwrap();
        assert_eq!((f.obraz.w, f.obraz.h), (3840, 960), "4K: viac bodov, ten istý pomer strán");
        // natočenie 6 (na výšku): 640 × 480 v súbore → 480 × 640 na obrazovke; menšia sa nezväčšuje
        let d = jpeg(640, 480, Some(6), None);
        let (f, _, _) = priprav_fotku(&d, 1920, 1080, None).unwrap();
        assert_eq!((f.obraz.w, f.obraz.h, f.datum), (480, 640, None));
        // na výšku väčšia ako obrazovka: obmedzí výška
        let d = jpeg(1600, 1200, Some(8), None);
        let (f, _, _) = priprav_fotku(&d, 1920, 1080, None).unwrap();
        assert_eq!((f.obraz.w, f.obraz.h), (810, 1080));
        // PNG áno, iný formát a poškodený súbor nie
        let o = Obraz::novy(300, 200, Model::Rgb, false, Vzorky::U8(vec![90; 300 * 200 * 3])).unwrap();
        let png = orchidea_formaty::zapis(&o, orchidea_formaty::Format::Png).unwrap();
        let (f, _, _) = priprav_fotku(&png, 1920, 1080, None).unwrap();
        assert_eq!((f.obraz.w, f.obraz.h, f.obraz.body[0]), (300, 200, 0x5A5A5A));
        assert_eq!(
            priprav_fotku(b"\xFF\xD8\xFF\xE0 poskodene", 1920, 1080, None).err(),
            Some(Preskok::Chybna)
        );
        assert_eq!(priprav_fotku(b"text", 1920, 1080, None).err(), Some(Preskok::Chybna));
    }

    /// H89: meranie prípravy fotky 12 Mpx (4000 × 3000, JPEG) pre 1080p a 4K – len ručne
    /// (`klic h89_meranie --ignored --nocapture`).
    #[test]
    #[ignore = "meranie – len ručne"]
    fn h89_meranie_fotky_12mpx() {
        let d = jpeg(4000, 3000, Some(1), Some("2020:01:01 12:00:00"));
        for (sw, sh) in [(1920, 1080), (3840, 2160)] {
            let mut casy = Vec::new();
            for _ in 0..3 {
                let t = Instant::now();
                let (f, dek, zm) = priprav_fotku(&d, sw, sh, None).unwrap();
                casy.push((t.elapsed().as_millis(), dek.as_millis(), zm.as_millis(), f.obraz.w, f.obraz.h));
            }
            println!("H89 meranie: {} kB JPEG 4000×3000 → {sw}×{sh}: {casy:?}", d.len() / 1024);
            // kreslenie šetriča C (nová fotka – rozmazané pozadie, potom celý obraz s hodinami)
            let n = orchidea_tv::nastavenia::NastaveniaSetrica {
                druh: orchidea_tv::nastavenia::DruhSetrica::Album,
                ..Default::default()
            };
            let st = orchidea_vzhlad::miery::StupnicaTv::REFERENCNA;
            let v = orchidea_tv::kreslenie::Vzhlad {
                tema: orchidea_vzhlad::tema::TEMY[0],
                pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
                jazyk: orchidea_tv::texty::Jazyk::Sk,
            };
            let mut a = orchidea_tv::album::SetricAlbum::novy(st, n);
            let (f, _, _) = priprav_fotku(&d, sw, sh, None).unwrap();
            let t = Instant::now();
            a.udalost(orchidea_tv::album::UdalostAlbumu::Cas { hodina: 20, minuta: 15 });
            a.udalost(orchidea_tv::album::UdalostAlbumu::Fotka(Box::new(f)));
            let udalost = t.elapsed().as_millis();
            let t = Instant::now();
            let k = a.kresli(&v, sw as f32 / 1920.0);
            println!(
                "H89 meranie: šetrič C {sw}×{sh} – nová fotka {udalost} ms, kreslenie {} ms ({}×{})",
                t.elapsed().as_millis(),
                k.p.sirka,
                k.p.vyska
            );
        }
    }

    fn teplo(stupne: f64) -> Teplo {
        Teplo { citaj: Box::new(move || Some(stupne)), ciel: 55.0 }
    }

    /// Služba: prvá fotka hneď, ďalšia pripravená vopred, chybný súbor sa preskočí; v denníku len počty a časy –
    /// **nikdy mená súborov**; v teple sa ďalšia fotka odloží; prázdny album = `Ziadna` (Domov ukáže Nočnú orchideu).
    #[test]
    fn h89_sluzba_albumu_bez_mien_v_denniku() {
        let d = docasny("sluzba");
        std::fs::create_dir_all(d.join("Rodina-Tajne")).unwrap();
        std::fs::write(d.join("babka-narodeniny.jpg"), jpeg(320, 240, None, None)).unwrap();
        std::fs::write(d.join("Rodina-Tajne/dovolenka-more.jpg"), jpeg(240, 320, None, None)).unwrap();
        std::fs::write(d.join("Rodina-Tajne/poskodena-fotka.jpg"), b"\xFF\xD8 zle").unwrap();
        let spusti = |stupne: f64| {
            let (tx, rx) = mpsc::channel();
            let denn = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
            let dz = denn.clone();
            let s = SluzbaAlbumu::spusti(
                Box::new(PriecinokAlbumu(d.clone())),
                teplo(stupne),
                Box::new(move |m| {
                    let _ = tx.send(m);
                }),
                Box::new(move |r| dz.lock().unwrap().push(r)),
            )
            .unwrap();
            (s, rx, denn)
        };
        let fotka = |rx: &mpsc::Receiver<SpravaAlbumu>| match rx.recv_timeout(CAKANIE_POZADIA) {
            Ok(SpravaAlbumu::Fotka(f)) => Some(f),
            Ok(SpravaAlbumu::Ziadna) => None,
            Err(e) => panic!("bez odpovede ({e})"),
        };
        let (s, rx, denn) = spusti(20.0);
        s.posli(PrikazAlbumu::Zacni { sirka: 1920, vyska: 1080, obdobie: None });
        let prva = fotka(&rx).expect("prvá fotka");
        let mut rozmery = vec![(prva.obraz.w, prva.obraz.h)];
        for _ in 0..5 {
            s.posli(PrikazAlbumu::Dalsia);
            let f = fotka(&rx).expect("ďalšia fotka");
            rozmery.push((f.obraz.w, f.obraz.h));
        }
        // obe dobré fotky (na šírku aj na výšku), poškodená sa preskočila – každá žiadosť dostala fotku a tá istá
        // fotka nejde dvakrát po sebe (ani po poškodenej na konci kolobehu)
        assert!(rozmery.contains(&(320, 240)) && rozmery.contains(&(240, 320)), "{rozmery:?}");
        assert!(rozmery.windows(2).all(|w| w[0] != w[1]), "{rozmery:?}");
        s.posli(PrikazAlbumu::Koniec);
        drop(s);
        // vlákno zapíše záverečný riadok až po spracovaní Koniec – pri vyťaženom stroji to trvá dlhšie (CI, súbežné
        // zostavenia) – čakať na riadok s limitom, nie pevný čas
        let koniec = std::time::Instant::now() + Duration::from_secs(20);
        while std::time::Instant::now() < koniec
            && !denn.lock().unwrap().iter().any(|r| r.starts_with("TV šetrič: album koniec"))
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        let riadky = denn.lock().unwrap().clone();
        assert!(riadky[0].starts_with("TV šetrič: album – 3 fotiek na karte"), "{riadky:?}");
        assert!(riadky.iter().any(|r| r.starts_with("TV šetrič: album koniec – fotiek 6")), "{riadky:?}");
        for r in &riadky {
            for zakazane in ["babka", "narodeniny", "Rodina", "dovolenka", "poskodena", ".jpg"] {
                assert!(!r.contains(zakazane), "meno v denníku: {r}");
            }
        }
        // v teple: prvá fotka áno, ďalšia sa nepripraví (terajšia ostane)
        let (s, rx, denn) = spusti(70.0);
        s.posli(PrikazAlbumu::Zacni { sirka: 1920, vyska: 1080, obdobie: None });
        assert!(fotka(&rx).is_some());
        s.posli(PrikazAlbumu::Dalsia);
        assert!(rx.recv_timeout(Duration::from_millis(500)).is_err(), "nad stropom ďalšia o interval neskôr");
        // H225: najviac jeden interval za sebou – potom nový obrázok aj nad stropom
        s.posli(PrikazAlbumu::Dalsia);
        assert!(fotka(&rx).is_some(), "druhý interval nad stropom – nový obrázok");
        s.posli(PrikazAlbumu::Dalsia);
        assert!(rx.recv_timeout(Duration::from_millis(500)).is_err(), "znova jeden interval odložený");
        s.posli(PrikazAlbumu::Koniec);
        drop(s);
        let koniec = std::time::Instant::now() + Duration::from_secs(20);
        while std::time::Instant::now() < koniec && !denn.lock().unwrap().iter().any(|r| r.contains("koniec"))
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            denn.lock().unwrap().iter().any(|r| r.contains("odložené v teple 2")),
            "{:?}",
            denn.lock().unwrap()
        );
        // H225 (skúška 11. 12. na 02 – 63–70 °C pri cieli 55 °C): nad cieľom, pod stropom – obrázok sa mení po
        // každom intervale (pripraví sa až na žiadosť, nič vopred)
        let (s, rx, _) = spusti(62.0);
        s.posli(PrikazAlbumu::Zacni { sirka: 1920, vyska: 1080, obdobie: None });
        let mut predosla = fotka(&rx).map(|f| (f.obraz.w, f.obraz.h));
        for _ in 0..3 {
            s.posli(PrikazAlbumu::Dalsia);
            let f = fotka(&rx).map(|f| (f.obraz.w, f.obraz.h));
            assert!(f.is_some() && f != predosla, "v teple pod stropom nový obrázok po intervale");
            predosla = f;
        }
        s.posli(PrikazAlbumu::Koniec);
        // prázdny album – `Ziadna` (Domov ukáže Nočnú orchideu, H94)
        let prazdny = docasny("prazdny");
        let (tx, rx) = mpsc::channel();
        let s = SluzbaAlbumu::spusti(
            Box::new(PriecinokAlbumu(prazdny)),
            teplo(20.0),
            Box::new(move |m| {
                let _ = tx.send(m);
            }),
            Box::new(|_| {}),
        )
        .unwrap();
        s.posli(PrikazAlbumu::Zacni { sirka: 1920, vyska: 1080, obdobie: None });
        assert!(matches!(rx.recv_timeout(CAKANIE_POZADIA), Ok(SpravaAlbumu::Ziadna)));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H164 (kontrola šetriča, bod 2):** album s jedinou fotkou – fotka sa z karty prečíta a dekóduje raz za šetrič;
    /// ďalšia „Fotka každých“ dostane tú istú (obrazovka ju posunie proti vypáleniu), karta sa nepripája a nedekóduje
    /// sa znova (predtým každých N s čítanie a dekódovanie tej istej fotky – teplo naprázdno). Nový šetrič ju prečíta
    /// znova (karta sa medzitým mohla zmeniť).
    #[test]
    fn h164_jedina_fotka_cita_sa_raz_za_setric() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        struct Pocitadlo(PriecinokAlbumu, Arc<AtomicUsize>);
        impl ZdrojAlbumu for Pocitadlo {
            fn zoznam(&self) -> io::Result<ZoznamFotiek> {
                self.0.zoznam()
            }
            fn citaj(&self, cesta: &Path) -> io::Result<Vec<u8>> {
                self.1.fetch_add(1, Ordering::SeqCst);
                self.0.citaj(cesta)
            }
        }
        let d = docasny("jedina");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("jedina.jpg"), jpeg(320, 240, None, None)).unwrap();
        let citani = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = mpsc::channel();
        let s = SluzbaAlbumu::spusti(
            Box::new(Pocitadlo(PriecinokAlbumu(d.clone()), citani.clone())),
            teplo(20.0),
            Box::new(move |m| {
                let _ = tx.send(m);
            }),
            Box::new(|_| {}),
        )
        .unwrap();
        let fotka = |rx: &mpsc::Receiver<SpravaAlbumu>| match rx.recv_timeout(CAKANIE_POZADIA) {
            Ok(SpravaAlbumu::Fotka(f)) => (f.obraz.w, f.obraz.h),
            Ok(SpravaAlbumu::Ziadna) => panic!("Ziadna"),
            Err(e) => panic!("bez odpovede ({e})"),
        };
        s.posli(PrikazAlbumu::Zacni { sirka: 960, vyska: 540, obdobie: None });
        assert_eq!(fotka(&rx), (320, 240));
        for _ in 0..5 {
            s.posli(PrikazAlbumu::Dalsia);
            assert_eq!(fotka(&rx), (320, 240), "každá žiadosť dostane fotku (posun proti vypáleniu)");
        }
        assert_eq!(citani.load(Ordering::SeqCst), 1, "jediná fotka sa číta raz za šetrič");
        s.posli(PrikazAlbumu::Koniec);
        s.posli(PrikazAlbumu::Zacni { sirka: 960, vyska: 540, obdobie: None });
        assert_eq!(fotka(&rx), (320, 240));
        s.posli(PrikazAlbumu::Dalsia);
        assert_eq!(fotka(&rx), (320, 240));
        assert_eq!(citani.load(Ordering::SeqCst), 2, "nový šetrič ju prečíta znova");
        drop(s);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H219 (kontrola H216):** dlhý interval – nič vopred (karta sa číta len pre ukázaný obrázok), to isté obdobie
    /// znova nič nečíta ani nedekóduje (hodinové budenie, SELČ → SEČ), nové obdobie nový obrázok; ďalší šetrič
    /// v tom istom období ukáže ten istý obrázok.
    #[test]
    fn h219_dlhy_interval_nic_vopred_obdobie_raz() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        struct Pocitadlo(PriecinokAlbumu, Arc<AtomicUsize>);
        impl ZdrojAlbumu for Pocitadlo {
            fn zoznam(&self) -> io::Result<ZoznamFotiek> {
                self.0.zoznam()
            }
            fn citaj(&self, cesta: &Path) -> io::Result<Vec<u8>> {
                self.1.fetch_add(1, Ordering::SeqCst);
                self.0.citaj(cesta)
            }
        }
        let d = docasny("obdobie");
        std::fs::create_dir_all(&d).unwrap();
        for (i, (w, h)) in [(320, 240), (300, 200), (280, 210)].into_iter().enumerate() {
            std::fs::write(d.join(format!("{i}.jpg")), jpeg(w, h, None, None)).unwrap();
        }
        let citani = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = mpsc::channel();
        let s = SluzbaAlbumu::spusti(
            Box::new(Pocitadlo(PriecinokAlbumu(d.clone()), citani.clone())),
            teplo(20.0),
            Box::new(move |m| {
                let _ = tx.send(m);
            }),
            Box::new(|_| {}),
        )
        .unwrap();
        let fotka = |rx: &mpsc::Receiver<SpravaAlbumu>| match rx.recv_timeout(CAKANIE_POZADIA) {
            Ok(SpravaAlbumu::Fotka(f)) => (f.obraz.w, f.obraz.h),
            _ => panic!("fotka"),
        };
        s.posli(PrikazAlbumu::Zacni { sirka: 960, vyska: 540, obdobie: Some(7) });
        let prva = fotka(&rx);
        s.posli(PrikazAlbumu::Obdobie(7));
        assert!(rx.recv_timeout(Duration::from_millis(500)).is_err(), "to isté obdobie – nič");
        assert_eq!(citani.load(Ordering::SeqCst), 1, "nič vopred, to isté obdobie sa nečíta");
        s.posli(PrikazAlbumu::Obdobie(8));
        let _ = fotka(&rx);
        assert_eq!(citani.load(Ordering::SeqCst), 2);
        s.posli(PrikazAlbumu::Koniec);
        s.posli(PrikazAlbumu::Zacni { sirka: 960, vyska: 540, obdobie: Some(7) });
        assert_eq!(fotka(&rx), prva, "to isté obdobie – ten istý obrázok aj v ďalšom šetriči");
        drop(s);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H191 (krok 1 návrhu H185):** popis obrázka dá zdroj ([`ZdrojAlbumu::popis`]) – služba ho pošle s fotkou
    /// obrazovke, do denníka nikdy; album z karty (aj priečinok) popis nemá (predvolená metóda – súkromné fotky).
    #[test]
    fn h191_popis_od_zdroja_nie_do_dennika() {
        use std::sync::{Arc, Mutex};
        struct SPopisom(PriecinokAlbumu);
        impl ZdrojAlbumu for SPopisom {
            fn zoznam(&self) -> io::Result<ZoznamFotiek> {
                self.0.zoznam()
            }
            fn citaj(&self, cesta: &Path) -> io::Result<Vec<u8>> {
                self.0.citaj(cesta)
            }
            fn popis(&self, cesta: &Path) -> Vec<String> {
                vec![format!("Miesto {}", cesta.display()), "Foto: Autor ukážky · CC BY 4.0".into()]
            }
        }
        let d = docasny("popis");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("hrad.jpg"), jpeg(320, 240, None, None)).unwrap();
        assert!(PriecinokAlbumu(d.clone()).popis(Path::new("hrad.jpg")).is_empty(), "album bez popisu");
        for (zdroj, cakany) in [
            (Box::new(SPopisom(PriecinokAlbumu(d.clone()))) as Box<dyn ZdrojAlbumu>, 2),
            (Box::new(PriecinokAlbumu(d.clone())), 0),
        ] {
            let (tx, rx) = mpsc::channel();
            let dennik = Arc::new(Mutex::new(Vec::<String>::new()));
            let z = dennik.clone();
            let s = SluzbaAlbumu::spusti(
                zdroj,
                teplo(20.0),
                Box::new(move |m| {
                    let _ = tx.send(m);
                }),
                Box::new(move |r| z.lock().unwrap().push(r)),
            )
            .unwrap();
            s.posli(PrikazAlbumu::Zacni { sirka: 960, vyska: 540, obdobie: None });
            let f = match rx.recv_timeout(CAKANIE_POZADIA) {
                Ok(SpravaAlbumu::Fotka(f)) => f,
                _ => panic!("fotka"),
            };
            assert_eq!(f.popis.len(), cakany);
            if cakany > 0 {
                assert_eq!(f.popis[0], "Miesto hrad.jpg");
            }
            s.posli(PrikazAlbumu::Koniec);
            drop(s);
            let dennik = dennik.lock().unwrap();
            assert!(dennik.iter().all(|r| !r.contains("Miesto") && !r.contains("Autor")), "{dennik:?}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// H101: PNG `w × h` len v hlavičke – malý PNG s prepísaným rozmerom v IHDR (aj CRC); popis ho prečíta, dekódovať
    /// sa nemá (IDAT nesedí – keby sa dekódoval, skončí chybou, nie stovkami MB).
    fn png_hlavicka(w: u32, h: u32) -> Vec<u8> {
        let o = Obraz::novy(2, 2, Model::Rgb, false, Vzorky::U8(vec![90; 12])).unwrap();
        let mut d = orchidea_formaty::zapis(&o, orchidea_formaty::Format::Png).unwrap();
        assert_eq!(&d[12..16], b"IHDR");
        d[16..20].copy_from_slice(&w.to_be_bytes());
        d[20..24].copy_from_slice(&h.to_be_bytes());
        let crc = orchidea_formaty::kontrola::crc32(&d[12..29]);
        d[29..33].copy_from_slice(&crc.to_be_bytes());
        d
    }

    /// **H101 (nález kontroly 3):** PNG sa dekóduje celé – nad 16 Mpx sa preskočí (7000 × 7000 = +494 MB [F x86]),
    /// fotka s odhadom pamäte nad polovicu `MemAvailable` tiež (aj JPEG); riadok denníka bez mena súboru.
    #[test]
    fn h101_velke_png_a_malo_pamate_preskocit() {
        let velke = png_hlavicka(7000, 7000);
        let p = orchidea_formaty::citaj_popis(&velke, &limity()).unwrap();
        assert_eq!((p.sirka, p.vyska), (7000, 7000), "popis z hlavičky");
        let e = priprav_fotku(&velke, 1920, 1080, None).err();
        assert_eq!(e, Some(Preskok::Velka { png: true, mpx: 49, pamat: false }));
        let r = e.unwrap().riadok().unwrap();
        assert_eq!(r, "TV šetrič: album – fotka preskočená: PNG 49 Mpx nad limit PNG 16 Mpx (H101)");
        // tesne nad limitom áno, na limite nie (4000 × 4000 = 16 Mpx – len popis, dekódovanie zlyhá na IDAT)
        assert!(matches!(
            priprav_fotku(&png_hlavicka(4001, 4000), 1920, 1080, None),
            Err(Preskok::Velka { .. })
        ));
        assert_eq!(priprav_fotku(&png_hlavicka(4000, 4000), 1920, 1080, None).err(), Some(Preskok::Chybna));
        // voľná pamäť: odhad nad polovicu MemAvailable – preskočiť aj JPEG
        let d = jpeg(320, 240, None, None);
        assert_eq!(odhad_pamate(orchidea_formaty::Format::Jpeg, 320, 240, 8), 192_000);
        assert_eq!(odhad_pamate(orchidea_formaty::Format::Png, 7000, 7000, 8), 490_000_000);
        assert_eq!(odhad_pamate(orchidea_formaty::Format::Png, 100, 100, 16), 200_000);
        let e = priprav_fotku(&d, 1920, 1080, Some(300_000)).err();
        assert_eq!(e, Some(Preskok::Velka { png: false, mpx: 1, pamat: true }));
        assert!(e.unwrap().riadok().unwrap().ends_with("JPEG 1 Mpx – málo voľnej pamäte (H101)"));
        assert!(priprav_fotku(&d, 1920, 1080, Some(400_000)).is_ok());
        assert!(priprav_fotku(&d, 1920, 1080, None).is_ok(), "voľná pamäť nevedno – len limit PNG");
        assert_eq!(Preskok::Chybna.riadok(), None);
        // MemAvailable z /proc/meminfo
        let m = "MemTotal:        948012 kB\nMemFree:          41236 kB\nMemAvailable:    512000 kB\n";
        assert_eq!(volna_z_meminfo(m), Some(512_000 * 1024));
        assert_eq!(volna_z_meminfo("MemTotal: 1 kB"), None);
    }

    /// **H101:** služba albumu – priveľké PNG sa preskočí s riadkom v denníku (formát a Mpx, nikdy meno súboru); keď
    /// je jediné, `Ziadna` (Nočná orchidea) a v riadku počet priveľkých.
    #[test]
    fn h101_sluzba_preskoci_velke_png_bez_mena() {
        let d = docasny("velke");
        std::fs::create_dir_all(d.join("Rodina-Tajne")).unwrap();
        std::fs::write(d.join("Rodina-Tajne/svadba-panorama.png"), png_hlavicka(9000, 3000)).unwrap();
        let (tx, rx) = mpsc::channel();
        let denn = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let dz = denn.clone();
        let s = SluzbaAlbumu::spusti(
            Box::new(PriecinokAlbumu(d.clone())),
            teplo(20.0),
            Box::new(move |m| {
                let _ = tx.send(m);
            }),
            Box::new(move |r| dz.lock().unwrap().push(r)),
        )
        .unwrap();
        s.posli(PrikazAlbumu::Zacni { sirka: 1920, vyska: 1080, obdobie: None });
        assert!(matches!(rx.recv_timeout(CAKANIE_POZADIA), Ok(SpravaAlbumu::Ziadna)));
        drop(s);
        std::thread::sleep(Duration::from_millis(100));
        let riadky = denn.lock().unwrap().clone();
        assert_eq!(
            riadky.iter().filter(|r| r.contains("fotka preskočená: PNG 27 Mpx nad limit PNG 16 Mpx")).count(),
            1,
            "jeden riadok za šetrič: {riadky:?}"
        );
        assert!(riadky.iter().any(|r| r.contains("(chybné súbory 0, priveľké ")), "{riadky:?}");
        for r in &riadky {
            for zakazane in ["Rodina", "Tajne", "svadba", "panorama", ".png"] {
                assert!(!r.contains(zakazane), "meno v denníku: {r}");
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}

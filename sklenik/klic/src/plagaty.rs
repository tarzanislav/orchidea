//! **H42 – spoločná rýchla služba plagátov** (vlákno A, 6. 12. 2026) pre obrazovky procesu `klic --tv`: S3 (domov,
//! knižnica, detail), IPTV VOD (mriežka, detail) a doplnky (prehľad katalógov).
//!
//! Vlastník 6. 12. na 02 (X96 Max Plus): plagáty sa načítavali veľmi pomaly, ťažko sa v tom pohybovalo. Meranie
//! na x86 (H42, 2 jadrá, `--release`): originál JPEG 1000 × 1500 → karta 240 bodov `plagat_z_bajtov` **70 ms**
//! (dekódovanie 31 ms bez zmenšenia v DCT – podmienka „2 × cieľ“ – a dva Lanczosy v plávajúcej čiarke), nový
//! overovač `https://` pre každý obrázok IPTV (`Overenie::mozilla`) **46 ms**, celé prekreslenie mriežky po každom
//! plagáte **26 ms** (1080p); všetko po jednom za sebou v jednom vlákne. X96 [H] ≈ 5–8× pomalší.
//!
//! Služba ([`Plagaty`]):
//! - **fronta s prioritou** – relácia pošle **celý zoznam** chýbajúcich plagátov obrazovky (C `potrebne_*` po
//!   `zabudni_ziadosti` – viditeľné karty a najbližší rad, v poradí obrazovky); nový zoznam skupiny nahradí starý:
//!   čo už nie je potrebné, sa zruší (nestiahne), poradie sa zmení podľa posunu. Rozbehnuté sťahovanie dobehne.
//! - **súbežne** [`VLAKIEN`] spojenia; každé vlákno má vlastný sťahovač (overovač `https://` raz za hodinu, nie pre
//!   každý obrázok). **H54:** spojenia sú trvalé (keep-alive, bazén procesu `orchidea_siet::bazen`) – ďalší plagát
//!   z toho istého servera ide po tom istom spojení bez nového TCP a bez novej výmeny TLS; riadok dávky v zázname
//!   hovorí `spojenia nové X, znova Y`. **H56:** a sadu, ktorú servery pri nových spojeniach zvolili, s cestou AES
//!   (`TLS chacha X, aes Y (AES hw|soft)` – AES-GCM na doske bez inštrukcií AES ide softvérom v bitových rezoch).
//! - **dekódovanie priamo na veľkosť karty** ([`dekoduj`]): JPEG zmenšený už v DCT (1/2, 1/4, 1/8 – najmenší, ktorý
//!   je ešte aspoň veľkosti karty), potom jedno **plošné priemerovanie** v lineárnom svetle (celé čísla a tabuľky).
//! - **pamäť** dekódovaných plagátov v RAM (LRU, [`NAJVIAC_RAM`]) a **na karte** (`PLAGATY/` – zmenšené JPEG,
//!   meno = odtlačok adresy bez podpisu, nikdy adresa; [`NAJVIAC_KARTA`], mažú sa najstaršie). Karta sa pripojí
//!   na dávku čítaní alebo zápisov naraz (nie pre každý plagát).
//! - **chladne:** vlákna s nízkou prioritou spia na podmienke – bez žiadosti nič nerobia; zápis na kartu až keď je
//!   fronta prázdna (alebo po 12 plagátoch).
//! - **súkromie:** adresy plagátov ani serverov nikdy do záznamu ani `Debug` – len počty a časy
//!   (`TV plagáty: 24 ks (sieť 10, karta 4, pamäť 10), priemer 180 ms, najdlhšie 400 ms; spojenia nové 3, znova 7`).
//!
//! **H45 – logá staníc IPTV** (druh [`Druh::Logo`], 6. 12. 2026): vlastník má Xtream s 356 stanicami a chce mriežku
//! staníc s logom a rýchly pohyb; logá išli po starom (vo vlákne IPTV po jednom, jeden klient na dávku – a program
//! teraz/ďalej čakal za nimi). Logo (PNG/JPEG/WebP, často malé, často s priehľadnosťou) sa zmestí do obdĺžnika
//! karty alebo riadka (pomer strán, bez orezania, nezväčšuje sa), **alfa ostane** – priemerovanie v lineárnom svetle
//! s premultiplikovanou alfou, výsledok: farba zložená na čiernu a **priehľadnosť v hornom bajte**
//! (`orchidea_tv::s3::na_podklad` ho zloží na podklad obrazovky). Vlastná pamäť RAM ([`NAJVIAC_RAM_LOG`]) a vlastný
//! diel karty ([`NAJVIAC_KARTA_LOG`], PNG s alfou) – logá sa menia zriedka a plagáty ich nevytlačia.
//!
//! **H58 – plagáty rýchlo** (vlákno A, 7. 12. 2026; vlastník: „veľmi dlho načítava postery“). Denník 6. 12.
//! (02 aj 05): `S3: obrázky – zmenšené zo servera nejdú, beriem originály` – server S3 zmenšený obrázok (`?w=`)
//! nedal, a služba (H42) potom pri **každom** plagáte skúšala najprv zmenšený a až potom originál (stovky kB až
//! MB cez TLS). Preto:
//! - **rozpis času** v riadku dávky ([`Rozpis`]): fronta, DNS, TCP, TLS, server (odoslanie → hlavička), prenos
//!   (a priemerné kB), dekódovanie, zmenšenie, karta, doručenie, zápis – priemer a najdlhšie, len čísla;
//! - **prvá adresa skupiny, ktorá nejde** (zmenšený obrázok servera), sa po [`PRAH_PRVEJ`] zlyhaniach po sebe
//!   (a úspechu ďalšej adresy) **preskakuje**; do záznamu raz dôvod – len kód HTTP alebo druh (`HTTP 404`,
//!   `formát WebP`), nikdy adresa;
//! - **TMDB v menšej veľkosti** ([`tmdb_mensia`]): adresa obrázkového servera TMDB (IPTV VOD, doplnky) s veľkosťou
//!   väčšou, ako karta potrebuje (`original`, `w600_and_h900_bestv2` …), sa najprv skúsi v najmenšej štandardnej
//!   veľkosti, ktorá ešte stačí (`w154`, `w185`, `w342`, `w500`, `w780`), potom pôvodná;
//! - **predčítanie** ([`Plagaty::predcitaj`]): susedné rady a ďalšia strana s nižšou prioritou – až keď nie je
//!   žiadny viditeľný, len keď krabička nie je teplá; výsledok len do pamäte (RAM, karta), doručí sa hneď, keď ho
//!   obrazovka zažiada;
//! - **chladne:** súbežných vlákien najviac jadrá − 1 (≤ [`VLAKIEN`]); pri teplote na cieli strážcu len jedno;
//! - doručenie pred zápisom na kartu (kódovanie JPEG pre kartu už nebrzdí obrazovku).

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use orchidea_formaty::obraz::{Limity, Model, Obraz, Vzorky};
use orchidea_tv::s3::Plagat;

use crate::s3::MiestoS3;

/// Súbežné sťahovania (a dekódovania) – 3 zo 4 jadier X96; jedno ostáva slučke obrazovky.
pub const VLAKIEN: usize = 3;
/// Najviac bajtov dekódovaných plagátov v RAM.
pub const NAJVIAC_RAM: usize = 32 << 20;
/// Najviac bajtov plagátov na karte (`PLAGATY/`).
pub const NAJVIAC_KARTA: u64 = 64 << 20;
/// Priečinok pamäte plagátov na oddiele karty (vedľa `S3/`, `IPTV/`).
pub const PRIECINOK_PLAGATOV: &str = "PLAGATY";
/// Najväčší stiahnutý obrázok (originál plagátu má stovky kB až jednotky MB).
const NAJVIAC_BAJTOV: usize = 8 << 20;
/// Zápis na kartu po toľkých nových plagátoch, aj keď fronta ešte nie je prázdna.
const ZAPIS_PO: usize = 12;
/// Najviac čítaní z karty počas jedného pripojenia.
const CITANI_NARAZ: usize = 16;
/// Kvalita zmenšeného JPEG na karte (90 – takmer nerozoznateľný; 240 × 360 ≈ 20 kB).
const KVALITA_KARTY: u8 = 90;
/// H45: najviac bajtov dekódovaných log v RAM (vlastná pamäť – plagáty ich nevytlačia; logo riadka ≈ 20 kB).
pub const NAJVIAC_RAM_LOG: usize = 8 << 20;
/// H45: najviac bajtov log na karte (PNG s alfou, ≈ 5–15 kB – stovky staníc).
pub const NAJVIAC_KARTA_LOG: u64 = 16 << 20;
/// H45: najväčší stiahnutý súbor loga.
const NAJVIAC_BAJTOV_LOGA: usize = 1 << 20;
/// H58: po toľkých zlyhaniach prvej adresy skupiny po sebe (a úspechu ďalšej) sa prvá adresa preskakuje.
pub const PRAH_PRVEJ: u32 = 3;
/// H58: najviac predčítaných plagátov jednej skupiny (≈ dve obrazovky; 240 × 360 ≈ 340 kB v RAM).
pub const NAJVIAC_PREDCITANIA: usize = 24;
/// H58: predčítanie len pod cieľom strážcu o toľko °C (krabička nie je teplá).
const PREDCITANIE_POD_CIELOM: f64 = 3.0;
/// H58: teplota sa číta najviac raz za tento čas (súbor jadra, len keď je práca).
const OBNOVA_TEPLOTY: Duration = Duration::from_secs(2);

/// H45: druh obrázka služby.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    /// plagát: šírka zo žiadosti, výška podľa pomeru strán; alfa zložená na čiernu; na karte JPEG
    Plagat,
    /// logo: zmestí sa do `sirka × vyska` (pomer strán, bez orezania, nezväčšuje sa); alfa zachovaná (priehľadnosť
    /// v hornom bajte bodu, farba zložená na čiernu – [`dekoduj_logo`]); na karte PNG
    Logo { vyska: usize },
}

impl Druh {
    fn je_logo(self) -> bool {
        matches!(self, Druh::Logo { .. })
    }
}

/// Najviac bajtov dekódovaných obrázkov druhu v RAM a na karte.
#[derive(Debug, Clone, Copy)]
struct LimityPamate {
    ram: usize,
    karta: u64,
    ram_log: usize,
    karta_log: u64,
}

/// Skupina žiadostí (relácia, prípadne jej časť) – nový zoznam skupiny nahradí jej starý.
pub type Skupina = &'static str;
/// Doručenie plagátu: kľúč relácie (id položky) a plagát. Volá sa z vlákien služby.
pub type Dorucenie = Arc<dyn Fn(&str, Plagat) + Send + Sync>;

/// Žiadosť o plagát.
#[derive(Clone)]
pub struct Ziadost {
    /// kľúč relácie (id položky) – vráti sa s plagátom
    pub kluc: String,
    /// adresy v poradí skúšania (napr. zmenšená zo servera, potom originál) – nikdy do záznamu
    pub adresy: Vec<String>,
    /// šírka plagátu v pixeloch (výška podľa pomeru strán; nikdy sa nezväčšuje)
    pub sirka: usize,
    /// kontrola každej adresy aj po presmerovaní (doplnky: nie miestna sieť); `None` = každá
    pub povolena: Option<fn(&str) -> bool>,
}

impl std::fmt::Debug for Ziadost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Ziadost({} adries, šírka {})", self.adresy.len(), self.sirka)
    }
}

impl Ziadost {
    /// Kľúč pamäte: prvá adresa bez podpisu a parametrov veľkosti + šírka. Podpis (`sig`, `uid` …) sa môže meniť,
    /// obrázok nie.
    #[cfg(test)]
    fn pamat(&self) -> String {
        self.pamat_druhu(Druh::Plagat)
    }

    /// Kľúč pamäte druhu (logo: obdĺžnik `šírka × výška`).
    fn pamat_druhu(&self, druh: Druh) -> String {
        let a = kluc_adresy(self.adresy.first().map_or("", |a| a.as_str()));
        match druh {
            Druh::Plagat => format!("{a}#{}", self.sirka),
            Druh::Logo { vyska } => format!("{a}#L{}x{vyska}", self.sirka),
        }
    }
}

/// Adresa bez parametrov podpisu a veľkosti (pre kľúč pamäte).
pub fn kluc_adresy(adresa: &str) -> String {
    const BEZ: [&str; 9] = ["sig", "signature", "uid", "exp", "expires", "token", "w", "h", "width"];
    let Some((cesta, dotaz)) = adresa.split_once('?') else { return adresa.to_string() };
    let ponechane: Vec<&str> = dotaz
        .split('&')
        .filter(|p| !BEZ.iter().any(|b| p.split('=').next().is_some_and(|m| m.eq_ignore_ascii_case(b))))
        .collect();
    if ponechane.is_empty() { cesta.to_string() } else { format!("{cesta}?{}", ponechane.join("&")) }
}

/// Odtlačok kľúča pamäte (FNV-1a 64 b, dvakrát s iným základom) – meno súboru na karte bez adresy.
#[cfg(test)]
fn odtlacok(kluc: &str) -> String {
    odtlacok_druhu(kluc, Druh::Plagat)
}

/// Meno súboru na karte podľa druhu: plagát `.jpg`, logo `.png` (alfa).
fn odtlacok_druhu(kluc: &str, druh: Druh) -> String {
    let fnv =
        |zaklad: u64| kluc.bytes().fold(zaklad, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01B3));
    let pripona = if druh.je_logo() { "png" } else { "jpg" };
    format!("{:016x}{:08x}.{pripona}", fnv(0xcbf2_9ce4_8422_2325), fnv(0x84222325_cbf29ce4) as u32)
}

/// Súbor na karte je logo (`.png`).
fn je_logo_na_karte(meno: &str) -> bool {
    meno.ends_with(".png")
}

// ---------------------------------------------------------------------------------------------------------------
// Dekódovanie na veľkosť karty
// ---------------------------------------------------------------------------------------------------------------

fn limity() -> Limity {
    Limity { pixelov: 50_000_000, bajtov: 256 << 20, metadat: 8 << 20 }
}

/// Dekóduje obrázok (JPEG, PNG, WebP …) a zmenší ho na šírku `sirka` pixelov (pomer strán ostane, nezväčšuje
/// sa). JPEG sa zmenší už pri dekódovaní (DCT 1/2–1/8 – najviac, aby bol ešte aspoň veľkosti karty), potom jedno
/// plošné priemerovanie v lineárnom svetle. Alfa sa zloží na čiernu (ako `plagat_z_bajtov`). `None` = nepoznaný
/// alebo poškodený súbor.
pub fn dekoduj(data: &[u8], sirka: usize) -> Option<Plagat> {
    dekoduj_s_casmi(data, sirka).map(|(p, _)| p)
}

/// H58: [`dekoduj`] s časmi – (dekódovanie vrátane zmenšenia v DCT a prevodu do sRGB, plošné zmenšenie).
fn dekoduj_s_casmi(data: &[u8], sirka: usize) -> Option<(Plagat, (Duration, Duration))> {
    let t = Instant::now();
    let p = dekoduj_body(data, sirka)?;
    let dekodovanie = t.elapsed();
    let t = Instant::now();
    let p = if sirka.max(1) >= p.w { p } else { zmensi_plosne(&p, sirka.max(1)) };
    Some((p, (dekodovanie, t.elapsed())))
}

/// Dekódovanie (JPEG a WebP už zmenšené pri dekódovaní) do bodov 0xRRGGBB – bez plošného zmenšenia.
fn dekoduj_body(data: &[u8], sirka: usize) -> Option<Plagat> {
    use orchidea_formaty::{Format, jpeg};
    let sirka = sirka.max(1);
    let o = match orchidea_formaty::rozpoznaj(data) {
        Some(Format::Jpeg) => {
            let hl = jpeg::citaj_hlavicku(data).ok()?;
            let vyska = vyska_pre(hl.sirka, hl.vyska, sirka);
            let mierka = [8, 4, 2, 1]
                .into_iter()
                .find(|&m| hl.sirka / m >= sirka.min(hl.sirka) && hl.vyska / m >= vyska.min(hl.vyska))
                .unwrap_or(1);
            jpeg::citaj_zmensene(data, &limity(), mierka).ok()?
        }
        // H46: WebP – farba zmenšená priamo z rovín Y, U, V (dekódovanie VP8 sa zmenšiť nedá)
        Some(Format::Webp) => {
            let p = orchidea_formaty::webp::citaj_popis(data, &limity()).ok()?;
            let vyska = vyska_pre(p.sirka, p.vyska, sirka);
            let mierka = [8, 4, 2, 1]
                .into_iter()
                .find(|&m| p.sirka / m >= sirka.min(p.sirka) && p.vyska / m >= vyska.min(p.vyska))
                .unwrap_or(1);
            orchidea_formaty::webp::citaj_zmensene(data, &limity(), mierka).ok()?
        }
        _ => orchidea_formaty::citaj(data, &limity()).ok()?,
    };
    let o = orchidea_formaty::nahlad::na_zobrazenie(o).ok()?;
    na_body(&o)
}

/// Obrázkový server TMDB (bezplatný; aj v `s3.rs` – Moje zoznamy).
const TMDB: &str = "https://image.tmdb.org/t/p/";
/// H58: štandardné šírky plagátov TMDB (konfigurácia TMDB `poster_sizes`, okrem `original`).
const TMDB_SIRKY: [usize; 6] = [92, 154, 185, 342, 500, 780];

/// H58: adresa obrázka TMDB v najmenšej štandardnej šírke, ktorá ešte stačí na `sirka` bodov – len keď je menšia
/// ako šírka v adrese (`original`, `w780`, `w600_and_h900_bestv2` …); inak `None`. Karta širšia ako `w780` →
/// `None` (ostane pôvodná adresa).
pub fn tmdb_mensia(adresa: &str, sirka: usize) -> Option<String> {
    let zvysok = adresa.strip_prefix(TMDB)?;
    let (velkost, subor) = zvysok.split_once('/')?;
    if subor.is_empty() || subor.contains('/') || subor.contains('?') {
        return None;
    }
    // šírka v adrese: `original` = neznáma (veľká), `w342`, `w600_and_h900_bestv2` → 600
    let terajsia = match velkost {
        "original" => usize::MAX,
        v => {
            let c = v.strip_prefix('w')?;
            let cislice = c.bytes().take_while(u8::is_ascii_digit).count();
            c[..cislice].parse::<usize>().ok()?
        }
    };
    let nova = TMDB_SIRKY.into_iter().find(|&w| w >= sirka)?;
    (nova < terajsia).then(|| format!("{TMDB}w{nova}/{subor}"))
}

/// Výška pri šírke `sirka` (nezväčšuje sa).
fn vyska_pre(w: usize, h: usize, sirka: usize) -> usize {
    if sirka >= w { h } else { ((h as f64 * sirka as f64 / w as f64).round() as usize).max(1) }
}

/// 8-bitové sRGB (sivá, RGB, s alfou alebo bez) → 0xRRGGBB; alfa sa zloží na čiernu.
fn na_body(o: &Obraz) -> Option<Plagat> {
    let Vzorky::U8(v) = &o.vzorky else { return None };
    let k = o.kanaly();
    let farebnych = if o.alfa { k - 1 } else { k };
    let body = v
        .chunks_exact(k)
        .map(|p| {
            let a = if o.alfa { p[k - 1] as u32 } else { 255 };
            let (r, g, b) = match (o.model, farebnych) {
                (Model::Siva, _) | (_, 1) => (p[0], p[0], p[0]),
                _ => (p[0], p[1], p[2]),
            };
            let s = |c: u8| (c as u32 * a + 127) / 255;
            (s(r) << 16) | (s(g) << 8) | s(b)
        })
        .collect();
    Some(Plagat { body, w: o.sirka, h: o.vyska })
}

/// sRGB (8 b) → lineárne svetlo 0–65535 (IEC 61966-2-1).
fn tabulka_linearna() -> &'static [u16; 256] {
    static T: OnceLock<[u16; 256]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [0u16; 256];
        for (i, x) in t.iter_mut().enumerate() {
            let c = i as f64 / 255.0;
            let l = if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
            *x = (l * 65535.0).round() as u16;
        }
        t
    })
}

/// Lineárne svetlo (12 b – 4096 stupňov) → sRGB 8 b.
fn tabulka_srgb() -> &'static [u8; 4096] {
    static T: OnceLock<[u8; 4096]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [0u8; 4096];
        for (i, x) in t.iter_mut().enumerate() {
            let l = (i as f64 + 0.5) / 4096.0;
            let c = if l <= 0.003_130_8 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
            *x = (c * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        t
    })
}

/// Váhy plošného priemerovania jednej osi: pre každý výstupný bod prvý vstupný index a váhy (súčet 65536) – podiel
/// plochy vstupného bodu, ktorú výstupný bod pokrýva.
fn vahy_plochy(vstup: usize, vystup: usize) -> Vec<(usize, Vec<u32>)> {
    let krok = vstup as f64 / vystup as f64;
    (0..vystup)
        .map(|x| {
            let (od, po) = (x as f64 * krok, (x as f64 + 1.0) * krok);
            let (i0, i1) = (od.floor() as usize, (po.ceil() as usize).min(vstup));
            let mut w: Vec<u32> = (i0..i1)
                .map(|i| {
                    let pokryva = (po.min(i as f64 + 1.0) - od.max(i as f64)).max(0.0);
                    (pokryva / krok * 65536.0).round() as u32
                })
                .collect();
            // zaokrúhlenie: súčet presne 65536 (jednofarebná plocha ostane presne)
            let s: u32 = w.iter().sum();
            if let Some(m) = w.iter_mut().max() {
                *m = (*m + 65536).saturating_sub(s);
            }
            (i0, w)
        })
        .collect()
}

/// Zmenší plagát na šírku `sirka` plošným priemerovaním v lineárnom svetle (oddeliteľne: riadky, potom stĺpce).
/// Menší plagát sa nezväčšuje.
pub fn zmensi_plosne(p: &Plagat, sirka: usize) -> Plagat {
    if sirka >= p.w || p.w == 0 || p.h == 0 {
        return p.clone();
    }
    let (w, h) = (sirka.max(1), vyska_pre(p.w, p.h, sirka));
    let lin = tabulka_linearna();
    let srgb = tabulka_srgb();
    // vodorovne: lineárne 0–65535 → súčty s váhou /65536
    let vx = vahy_plochy(p.w, w);
    let mut medzi = vec![[0u32; 3]; w * p.h];
    for y in 0..p.h {
        let riadok = &p.body[y * p.w..(y + 1) * p.w];
        for (x, (od, vahy)) in vx.iter().enumerate() {
            let mut s = [0u64; 3];
            for (j, &v) in vahy.iter().enumerate() {
                let b = riadok[od + j];
                s[0] += v as u64 * lin[((b >> 16) & 0xFF) as usize] as u64;
                s[1] += v as u64 * lin[((b >> 8) & 0xFF) as usize] as u64;
                s[2] += v as u64 * lin[(b & 0xFF) as usize] as u64;
            }
            medzi[y * w + x] = s.map(|c| (c >> 16) as u32);
        }
    }
    // zvislo a späť do sRGB (12-bitový index tabuľky)
    let vy = vahy_plochy(p.h, h);
    let mut body = vec![0u32; w * h];
    for (y, (od, vahy)) in vy.iter().enumerate() {
        for x in 0..w {
            let mut s = [0u64; 3];
            for (j, &v) in vahy.iter().enumerate() {
                for (sc, &mc) in s.iter_mut().zip(&medzi[(od + j) * w + x]) {
                    *sc += v as u64 * mc as u64;
                }
            }
            let k = |c: u64| srgb[((c >> 16) >> 4).min(4095) as usize] as u32;
            body[y * w + x] = (k(s[0]) << 16) | (k(s[1]) << 8) | k(s[2]);
        }
    }
    Plagat { body, w, h }
}

/// Plagát → zmenšený JPEG pre kartu.
fn na_jpeg(p: &Plagat) -> Option<Vec<u8>> {
    let v: Vec<u8> = p.body.iter().flat_map(|b| [(b >> 16) as u8, (b >> 8) as u8, *b as u8]).collect();
    let o = Obraz::novy(p.w, p.h, Model::Rgb, false, Vzorky::U8(v)).ok()?;
    let n = orchidea_formaty::jpeg::NastavenieJpeg { kvalita: KVALITA_KARTY, ..Default::default() };
    orchidea_formaty::jpeg::zapis(&o, &n).ok()
}

// ---------------------------------------------------------------------------------------------------------------
// H45: logá s priehľadnosťou
// ---------------------------------------------------------------------------------------------------------------

/// Rozmer loga `w × h`, ktoré sa zmestí do `sirka × vyska` (pomer strán, bez orezania; menšie sa nezväčšuje).
fn rozmer_loga(w: usize, h: usize, sirka: usize, vyska: usize) -> (usize, usize) {
    if w <= sirka && h <= vyska {
        return (w, h);
    }
    let m = (sirka as f64 / w as f64).min(vyska as f64 / h as f64);
    (((w as f64 * m).round() as usize).clamp(1, sirka), ((h as f64 * m).round() as usize).clamp(1, vyska))
}

/// Dekóduje logo (PNG, JPEG, WebP …) a zmenší ho, aby sa zmestilo do `sirka × vyska` (pomer strán ostane, bez
/// orezania, nezväčšuje sa). **Alfa ostane:** bod je `(255 − α) << 24 | farba`, farba je zložená na čiernu
/// v lineárnom svetle (nepriehľadné logo má horný bajt 0 – ako každý plagát). Zmenšenie je plošné priemerovanie
/// v lineárnom svetle s premultiplikovanou alfou (priehľadný okraj nestmaví ani nezafarbí hranu loga). JPEG sa
/// zmenší už pri dekódovaní (DCT). `None` = nepoznaný alebo poškodený súbor.
pub fn dekoduj_logo(data: &[u8], sirka: usize, vyska: usize) -> Option<Plagat> {
    use orchidea_formaty::{Format, jpeg};
    let (sirka, vyska) = (sirka.max(1), vyska.max(1));
    // rozmer z pôvodného obrázka (zmenšenie v DCT zaokrúhľuje nahor – pomer strán podľa originálu)
    let (o, ciel) = match orchidea_formaty::rozpoznaj(data) {
        Some(Format::Jpeg) => {
            let hl = jpeg::citaj_hlavicku(data).ok()?;
            let (tw, th) = rozmer_loga(hl.sirka, hl.vyska, sirka, vyska);
            let mierka =
                [8, 4, 2, 1].into_iter().find(|&m| hl.sirka / m >= tw && hl.vyska / m >= th).unwrap_or(1);
            (jpeg::citaj_zmensene(data, &limity(), mierka).ok()?, Some((tw, th)))
        }
        _ => (orchidea_formaty::citaj(data, &limity()).ok()?, None),
    };
    let o = orchidea_formaty::nahlad::na_zobrazenie(o).ok()?;
    if o.sirka == 0 || o.vyska == 0 {
        return None;
    }
    let (w, h) = match ciel {
        // natočenie podľa Exif môže vymeniť strany
        Some((tw, th)) if tw <= o.sirka && th <= o.vyska && (tw >= th) == (o.sirka >= o.vyska) => (tw, th),
        _ => rozmer_loga(o.sirka, o.vyska, sirka, vyska),
    };
    zmensi_s_alfou(&o, w, h)
}

/// 8-bitové sRGB (sivá, RGB, s alfou alebo bez) → `w × h` plošným priemerovaním v lineárnom svetle s premultiplikovanou
/// alfou; bod `(255 − α) << 24 | farba zložená na čiernu`.
fn zmensi_s_alfou(o: &Obraz, w: usize, h: usize) -> Option<Plagat> {
    let Vzorky::U8(v) = &o.vzorky else { return None };
    let k = o.kanaly();
    let farebnych = if o.alfa { k - 1 } else { k };
    let lin = tabulka_linearna();
    let srgb = tabulka_srgb();
    let (ow, oh) = (o.sirka, o.vyska);
    // premultiplikované lineárne (0–65535) a alfa (0–65535)
    let vstup: Vec<[u32; 4]> = v
        .chunks_exact(k)
        .map(|p| {
            let a = if o.alfa { p[k - 1] as u32 } else { 255 };
            let (r, g, b) = match (o.model, farebnych) {
                (Model::Siva, _) | (_, 1) => (p[0], p[0], p[0]),
                _ => (p[0], p[1], p[2]),
            };
            let l = |c: u8| (lin[c as usize] as u32 * a + 127) / 255;
            [l(r), l(g), l(b), a * 257]
        })
        .collect();
    // vodorovne
    let vx = vahy_plochy(ow, w);
    let mut medzi = vec![[0u32; 4]; w * oh];
    for y in 0..oh {
        let riadok = &vstup[y * ow..(y + 1) * ow];
        for (x, (od, vahy)) in vx.iter().enumerate() {
            let mut s = [0u64; 4];
            for (j, &vh) in vahy.iter().enumerate() {
                for (sc, &c) in s.iter_mut().zip(&riadok[od + j]) {
                    *sc += vh as u64 * c as u64;
                }
            }
            medzi[y * w + x] = s.map(|c| ((c + 32768) >> 16) as u32);
        }
    }
    // zvislo a späť do sRGB
    let vy = vahy_plochy(oh, h);
    let mut body = vec![0u32; w * h];
    for (y, (od, vahy)) in vy.iter().enumerate() {
        for x in 0..w {
            let mut s = [0u64; 4];
            for (j, &vh) in vahy.iter().enumerate() {
                for (sc, &c) in s.iter_mut().zip(&medzi[(od + j) * w + x]) {
                    *sc += vh as u64 * c as u64;
                }
            }
            let s = s.map(|c| ((c + 32768) >> 16) as u32);
            let a = ((s[3] + 128) / 257).min(255);
            let f = |c: u32| if a == 0 { 0 } else { srgb[(c >> 4).min(4095) as usize] as u32 };
            body[y * w + x] = ((255 - a) << 24) | (f(s[0]) << 16) | (f(s[1]) << 8) | f(s[2]);
        }
    }
    Some(Plagat { body, w, h })
}

/// Logo → PNG pre kartu (s alfou len vtedy, keď je niekde priehľadné; farba späť bez premultiplikácie).
fn logo_na_png(p: &Plagat) -> Option<Vec<u8>> {
    let alfa = p.body.iter().any(|b| b >> 24 != 0);
    let lin = tabulka_linearna();
    let srgb = tabulka_srgb();
    let v: Vec<u8> = p
        .body
        .iter()
        .flat_map(|&b| {
            let a = 255 - (b >> 24);
            let c = |x: u32| match a {
                0 => 0,
                255 => x as u8,
                _ => srgb[((lin[x as usize] as u32 * 255 / a) >> 4).min(4095) as usize],
            };
            let px = [c((b >> 16) & 0xFF), c((b >> 8) & 0xFF), c(b & 0xFF), a as u8];
            px.into_iter().take(if alfa { 4 } else { 3 })
        })
        .collect();
    let o = Obraz::novy(p.w, p.h, Model::Rgb, alfa, Vzorky::U8(v)).ok()?;
    orchidea_formaty::png::zapis(&o, &Default::default()).ok()
}

/// Dekódovanie podľa druhu.
fn dekoduj_druh(data: &[u8], druh: Druh, sirka: usize) -> Option<Plagat> {
    match druh {
        Druh::Plagat => dekoduj(data, sirka),
        Druh::Logo { vyska } => dekoduj_logo(data, sirka, vyska),
    }
}

/// H58: dekódovanie podľa druhu s časmi (dekódovanie, zmenšenie); logo – zmenšenie je v dekódovaní.
fn dekoduj_druh_s_casmi(data: &[u8], druh: Druh, sirka: usize) -> Option<(Plagat, (Duration, Duration))> {
    match druh {
        Druh::Plagat => dekoduj_s_casmi(data, sirka),
        Druh::Logo { vyska } => {
            let t = Instant::now();
            dekoduj_logo(data, sirka, vyska).map(|p| (p, (t.elapsed(), Duration::ZERO)))
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Sťahovanie
// ---------------------------------------------------------------------------------------------------------------

/// Sťahovač jedného vlákna služby. Chyba je len druh (bez adresy). `povolena` sa skúsi na každú adresu, aj po
/// presmerovaní.
pub trait Stahovac {
    fn stiahni(
        &mut self,
        adresa: &str,
        najviac: usize,
        povolena: Option<fn(&str) -> bool>,
    ) -> Result<Vec<u8>, &'static str>;

    /// H54: spojenia od posledného volania – (nové, znovu použité z bazéna); potom od nuly.
    fn spojenia(&mut self) -> (usize, usize) {
        (0, 0)
    }

    /// H56: nové spojenia TLS od posledného volania podľa sady, ktorú zvolil server – (ChaCha20-Poly1305,
    /// AES-GCM); potom od nuly.
    fn sady_tls(&mut self) -> (usize, usize) {
        (0, 0)
    }

    /// H58: časti času posledného [`Stahovac::stiahni`] (aj cez presmerovania) a stav HTTP poslednej odpovede.
    fn casy(&mut self) -> CasySiete {
        CasySiete::default()
    }
}

/// H58: časti času sťahovania jedného obrázka – len čísla (do riadku dávky).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CasySiete {
    /// preklad mena (len pri novom spojení)
    pub dns: Duration,
    /// nadviazanie TCP (len pri novom spojení)
    pub tcp: Duration,
    /// výmena TLS (len pri novom spojení `https://`)
    pub tls: Duration,
    /// od odoslania požiadavky po hlavičku odpovede (cesta a práca servera)
    pub server: Duration,
    /// čítanie tela (pri `https://` aj dešifrovanie)
    pub prenos: Duration,
    /// bajty tela
    pub bajtov: usize,
    /// stav HTTP poslednej odpovede (0 = bez odpovede)
    pub stav: u16,
}

/// Vytvorí sťahovač pre vlákno služby (v prevádzke [`StahovacSiete`], v skúškach server v pamäti).
pub type VytvorStahovac = Arc<dyn Fn() -> Box<dyn Stahovac> + Send + Sync>;

/// Sťahovanie cez sieť KLÍČA: mená prekladá systém (a `.local` mDNS), `https://` s overením servera zoznamom
/// autorít Mozilla a **časom zo siete** (R435) – overovač sa vytvorí raz a obnoví po hodine, nie pre každý obrázok.
#[derive(Default)]
pub struct StahovacSiete {
    overenie: Option<(orchidea_siet::x509::Overenie, Instant)>,
    /// H54: (nové, znovu použité) spojenia od posledného [`Stahovac::spojenia`]
    spojenia: (usize, usize),
    /// H56: nové spojenia TLS (ChaCha20, AES-GCM) od posledného [`Stahovac::sady_tls`]
    sady: (usize, usize),
    /// H58: časti času posledného sťahovania
    casy: CasySiete,
}

/// Najviac presmerovaní pri plagáte.
const PRESMEROVANI: usize = 3;
/// H54: najväčší zvyšok tela presmerovania alebo chybovej stránky, ktorý sa dočíta, aby spojenie ostalo v bazéne.
const ZVYSOK_TELA: u64 = 16 << 10;

impl Stahovac for StahovacSiete {
    fn stiahni(
        &mut self,
        adresa: &str,
        najviac: usize,
        povolena: Option<fn(&str) -> bool>,
    ) -> Result<Vec<u8>, &'static str> {
        use orchidea_siet::dns::ChybaPrekladu;
        use orchidea_siet::http;
        self.casy = CasySiete::default();
        let mut url = http::Url::rozober(adresa).map_err(|_| "adresa")?;
        // H58: čas prekladu mena (volá sa len pri novom spojení)
        let dns = std::cell::Cell::new(Duration::ZERO);
        let mut preloz = |meno: &str| {
            let t = Instant::now();
            let r = http::preloz_systemom(meno)
                .map_err(|e| http::Chyba::Preklad(ChybaPrekladu::Zlyhanie(e.to_string())));
            dns.set(dns.get() + t.elapsed());
            r
        };
        for _ in 0..=PRESMEROVANI {
            if povolena.is_some_and(|f| !f(&url.to_string())) {
                return Err("adresa");
            }
            if url.zabezpecene
                && self.overenie.as_ref().is_none_or(|(_, od)| od.elapsed() > Duration::from_secs(3600))
            {
                let t = crate::s3::cakaj_na_cas().ok_or("bez času zo siete")?;
                self.overenie = Some((orchidea_siet::x509::Overenie::mozilla(t).0, Instant::now()));
            }
            let n = http::Nastavenie {
                cakanie: Duration::from_secs(10),
                necinnost: Duration::from_secs(15),
                presmerovani: 0,
                overenie: self.overenie.as_ref().map(|(o, _)| o as &dyn orchidea_siet::tls::Overovac),
            };
            // H54: spojenie z bazéna procesu (ten istý server – bez nového TCP a výmeny TLS)
            let _ = http::casy_spojenia();
            let (t, dns_pred) = (Instant::now(), dns.get());
            let r = orchidea_siet::bazen::ziadaj(
                orchidea_siet::bazen::spolocny(),
                http::Metoda::Get,
                &url,
                &[("Accept", "image/*")],
                None,
                &mut preloz,
                &n,
            );
            // H58: rozpis – TCP a TLS nového spojenia (siet), zvyšok po hlavičku je server
            let (tcp, tls) = http::casy_spojenia();
            let dns_teraz = dns.get() - dns_pred;
            self.casy.dns += dns_teraz;
            self.casy.tcp += tcp;
            self.casy.tls += tls;
            self.casy.server += t.elapsed().saturating_sub(dns_teraz + tcp + tls);
            let mut o = r.map_err(|_| "sieť")?;
            self.casy.stav = o.hlavicka.stav;
            if o.znova {
                self.spojenia.1 += 1;
            } else {
                self.spojenia.0 += 1;
                // H56: sada nového spojenia TLS
                match o.sada {
                    Some(s) if s.je_chacha() => self.sady.0 += 1,
                    Some(_) => self.sady.1 += 1,
                    None => {}
                }
            }
            match (o.hlavicka.stav, o.hlavicka.pole("location")) {
                (200..=299, _) => {
                    let t = Instant::now();
                    let r = o.telo.cele(najviac).map_err(|_| "sieť");
                    self.casy.prenos += t.elapsed();
                    self.casy.bajtov += r.as_ref().map_or(0, Vec::len);
                    return r;
                }
                (301 | 302 | 303 | 307 | 308, Some(kam)) => {
                    let novy = url.spoj(kam).map_err(|_| "adresa")?;
                    // nikdy zo zabezpečeného na nezabezpečené
                    if url.zabezpecene && !novy.zabezpecene {
                        return Err("presmerovanie");
                    }
                    url = novy;
                    o.telo.zahod_zvysok(ZVYSOK_TELA);
                }
                _ => {
                    o.telo.zahod_zvysok(ZVYSOK_TELA);
                    return Err("HTTP");
                }
            }
        }
        Err("presmerovanie")
    }

    fn spojenia(&mut self) -> (usize, usize) {
        std::mem::take(&mut self.spojenia)
    }

    fn sady_tls(&mut self) -> (usize, usize) {
        std::mem::take(&mut self.sady)
    }

    fn casy(&mut self) -> CasySiete {
        std::mem::take(&mut self.casy)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Služba
// ---------------------------------------------------------------------------------------------------------------

/// Úloha vo fronte.
struct Uloha {
    skupina: Skupina,
    z: Ziadost,
    druh: Druh,
    pamat: String,
    od: Instant,
    /// H58: predčítanie – bez čakateľa, výsledok len do pamäte
    predcitanie: bool,
}

impl Uloha {
    /// Meno súboru na karte.
    fn meno(&self) -> String {
        odtlacok_druhu(&self.pamat, self.druh)
    }
}

/// Čakateľ na plagát, ktorý sa práve sťahuje.
type Cakatel = (Skupina, String, Instant);

/// Pamäť dekódovaných plagátov v RAM (LRU podľa poradia použitia).
#[derive(Default)]
struct PamatRam {
    mapa: HashMap<String, (Plagat, u64)>,
    bajtov: usize,
    takt: u64,
}

impl PamatRam {
    fn daj(&mut self, k: &str) -> Option<Plagat> {
        self.takt += 1;
        let t = self.takt;
        self.mapa.get_mut(k).map(|(p, kedy)| {
            *kedy = t;
            p.clone()
        })
    }

    /// Je v pamäti (bez zmeny poradia LRU).
    fn ma(&self, k: &str) -> bool {
        self.mapa.contains_key(k)
    }

    fn vloz(&mut self, k: String, p: Plagat, limit: usize) {
        self.takt += 1;
        self.bajtov += p.body.len() * 4;
        if let Some((s, _)) = self.mapa.insert(k, (p, self.takt)) {
            self.bajtov -= s.body.len() * 4;
        }
        while self.bajtov > limit && self.mapa.len() > 1 {
            let Some(k) = self.mapa.iter().min_by_key(|(_, (_, t))| *t).map(|(k, _)| k.clone()) else {
                break;
            };
            if let Some((s, _)) = self.mapa.remove(&k) {
                self.bajtov -= s.body.len() * 4;
            }
        }
    }
}

/// H58: jedna časť rozpisu – súčet, najdlhšie a počet.
#[derive(Default, Clone, Copy)]
struct Cast {
    spolu: Duration,
    najviac: Duration,
    pocet: u32,
}

impl Cast {
    fn pridaj(&mut self, d: Duration) {
        self.spolu += d;
        self.najviac = self.najviac.max(d);
        self.pocet += 1;
    }

    /// `meno priemer/najdlhšie` v ms (zaokrúhlené), `None` bez merania.
    fn text(&self, meno: &str) -> Option<String> {
        let ms = |d: Duration| (d.as_micros() + 500) / 1000;
        (self.pocet > 0).then(|| format!("{meno} {}/{}", ms(self.spolu / self.pocet), ms(self.najviac)))
    }
}

/// **H58: rozpis času dávky** po častiach (priemer/najdlhšie v ms) – čo brzdí, len čísla:
/// - `fronta` – od žiadosti obrazovky po začiatok práce na plagáte (čakanie na voľné vlákno),
/// - `dns`, `tcp`, `tls` – nové spojenie (na jedno stiahnutie; znovu použité spojenie z bazéna = 0),
/// - `server` – od odoslania požiadavky po hlavičku odpovede, `prenos` – telo (pri `https://` aj dešifrovanie)
///   a priemerná veľkosť v kB,
/// - `dekódovanie` (so zmenšením v DCT a prevodom do sRGB), `zmenšenie` (plošné) – obrázky zo siete,
/// - `karta` – čítanie a dekódovanie zmenšeného plagátu z karty,
/// - `doručenie` – odovzdanie obrazovke (správa do slučky obrazovky),
/// - `kódovanie` – zmenšený JPEG (logo PNG) pre kartu, už po doručení,
/// - `zápis` – zápis jedného súboru na kartu (dávka, keď je fronta prázdna – môže padnúť do riadku ďalšej dávky).
#[derive(Default)]
struct Rozpis {
    fronta: Cast,
    dns: Cast,
    tcp: Cast,
    tls: Cast,
    server: Cast,
    prenos: Cast,
    bajtov: u64,
    dekodovanie: Cast,
    zmensenie: Cast,
    karta: Cast,
    dorucenie: Cast,
    kodovanie: Cast,
    zapis: Cast,
}

impl Rozpis {
    fn siet(&mut self, c: &CasySiete) {
        self.dns.pridaj(c.dns);
        self.tcp.pridaj(c.tcp);
        self.tls.pridaj(c.tls);
        self.server.pridaj(c.server);
        if c.bajtov > 0 {
            self.prenos.pridaj(c.prenos);
            self.bajtov += c.bajtov as u64;
        }
    }

    fn text(&self) -> Option<String> {
        let casti: Vec<String> = [
            self.fronta.text("fronta"),
            self.dns.text("dns"),
            self.tcp.text("tcp"),
            self.tls.text("tls"),
            self.server.text("server"),
            self.prenos.text("prenos").map(|t| {
                let kb = self.bajtov / u64::from(self.prenos.pocet.max(1)) / 1024;
                format!("{t} ({kb} kB)")
            }),
            self.dekodovanie.text("dekódovanie"),
            self.zmensenie.text("zmenšenie"),
            self.karta.text("karta"),
            self.dorucenie.text("doručenie"),
            self.kodovanie.text("kódovanie"),
            self.zapis.text("zápis"),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!casti.is_empty()).then(|| format!("rozpis ms (priemer/najdlhšie): {}", casti.join(", ")))
    }
}

/// Štatistika jednej dávky (od prvej žiadosti po prázdnu frontu) – do záznamu len počty a časy.
#[derive(Default)]
struct Statistika {
    siet: usize,
    karta: usize,
    ram: usize,
    chyby: usize,
    ms_spolu: u128,
    ms_najviac: u128,
    /// z toho logá (H45)
    loga: usize,
    /// H54: spojenia sťahovačov – nové a znovu použité z bazéna
    spojenia_nove: usize,
    spojenia_znova: usize,
    /// H56: nové spojenia TLS podľa sady zvolenej serverom
    tls_chacha: usize,
    tls_aes: usize,
    /// H58: predčítané (len do pamäte)
    predcitane: usize,
    /// H58: prvá adresa (zmenšený obrázok servera) nešla, ďalšia áno – počet a posledný dôvod
    prva_nejde: usize,
    prva_dovod: String,
    /// H58: rozpis času po častiach
    rozpis: Rozpis,
}

impl Statistika {
    fn dorucene(&mut self, od: Instant) {
        let ms = od.elapsed().as_millis();
        self.ms_spolu += ms;
        self.ms_najviac = self.ms_najviac.max(ms);
    }

    fn pocet(&self) -> usize {
        self.siet + self.karta + self.ram
    }

    fn riadok(&self) -> Option<String> {
        let n = self.pocet();
        (n + self.chyby + self.predcitane > 0).then(|| {
            let mut r = format!(
                "plagáty: {n} ks (sieť {}, karta {}, pamäť {}{}{}), priemer {} ms, najdlhšie {} ms{}{}",
                self.siet,
                self.karta,
                self.ram,
                if self.chyby > 0 { format!(", chyby {}", self.chyby) } else { String::new() },
                if self.loga > 0 { format!("; z toho logá {}", self.loga) } else { String::new() },
                self.ms_spolu / n.max(1) as u128,
                self.ms_najviac,
                // H54: účinok trvalých spojení (len počty)
                if self.spojenia_nove + self.spojenia_znova > 0 {
                    format!("; spojenia nové {}, znova {}", self.spojenia_nove, self.spojenia_znova)
                } else {
                    String::new()
                },
                // H56: sady TLS, ktoré zvolili servery, a cesta AES-GCM (inštrukcie procesora alebo softvér)
                if self.tls_chacha + self.tls_aes > 0 {
                    format!(
                        "; TLS chacha {}, aes {} (AES {})",
                        self.tls_chacha,
                        self.tls_aes,
                        if orchidea_kryptografia::aes::Cesta::zistena().hardver() { "hw" } else { "soft" }
                    )
                } else {
                    String::new()
                }
            );
            if self.predcitane > 0 {
                r += &format!("; predčítané {}", self.predcitane);
            }
            if self.prva_nejde > 0 {
                r += &format!("; zmenšené zo servera nejdú {} ({})", self.prva_nejde, self.prva_dovod);
            }
            if let Some(t) = self.rozpis.text() {
                r += "; ";
                r += &t;
            }
            r
        })
    }
}

/// Stav pamäte na karte.
#[derive(Default)]
struct StavKarty {
    /// súbory na karte: meno → (bajty, čas zápisu); `None` = ešte nečítané
    index: Option<HashMap<String, (u64, SystemTime)>>,
    /// zmenšené JPEG na zápis (meno, bajty)
    na_zapis: Vec<(String, Vec<u8>)>,
    /// karta nejde – do konca behu bez nej
    vypnuta: bool,
}

/// H58: prvá adresa skupiny – zlyhaní po sebe (a úspechov ďalšej) a či sa už preskakuje.
#[derive(Default, Clone, Copy)]
struct PrvaAdresa {
    zlyhani: u32,
    preskocit: bool,
}

struct Stav {
    fronta: VecDeque<Uloha>,
    /// H58: predčítanie – až po prázdnej fronte, len keď krabička nie je teplá
    predcitanie: VecDeque<Uloha>,
    bezi: HashMap<String, Vec<Cakatel>>,
    zlyhane: HashSet<String>,
    ram: PamatRam,
    /// H45: logá vo vlastnej pamäti (plagáty ich nevytlačia)
    ram_log: PamatRam,
    dorucenie: HashMap<Skupina, Dorucenie>,
    karta: StavKarty,
    stat: Statistika,
    /// vlákna, ktoré práve pracujú (sťahujú, čítajú kartu)
    pracuje: usize,
    /// H58: prvá adresa skupín (zmenšený obrázok servera)
    prva: HashMap<Skupina, PrvaAdresa>,
    /// H58: posledná prečítaná teplota (kedy, °C)
    teplota: Option<(Instant, Option<f64>)>,
    koniec: bool,
}

/// H58: teplota krabičky pre chladnú prácu služby: pri cieli strážcu len jedno vlákno a bez predčítania.
pub struct Teplo {
    /// aktuálna teplota v °C (`None` = nevie sa)
    pub citaj: Box<dyn Fn() -> Option<f64> + Send + Sync>,
    /// cieľ strážcu (`strazca::Profil::ciel`)
    pub ciel: f64,
}

impl Teplo {
    /// Bez merania teploty (skúšky) – bez obmedzenia.
    #[cfg(test)]
    pub fn ziadne() -> Teplo {
        Teplo { citaj: Box::new(|| None), ciel: f64::INFINITY }
    }

    /// Krabička: čidlo jadra (`thermal_zone0`) a cieľ strážcu podľa modelu.
    pub fn krabicky() -> Teplo {
        let model = fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
        Teplo {
            citaj: Box::new(|| crate::nastavenia_tv::teplota(Path::new("/")).map(f64::from)),
            ciel: crate::strazca::Profil::pre_model(&model).ciel,
        }
    }
}

impl std::fmt::Debug for Teplo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Teplo(cieľ {} °C)", self.ciel)
    }
}

struct Vnutro {
    stav: Mutex<Stav>,
    zmena: Condvar,
    stahovac: VytvorStahovac,
    karta: Option<Box<dyn MiestoS3 + Send + Sync>>,
    zaznam: Box<dyn Fn(String) + Send + Sync>,
    limity: LimityPamate,
    /// H58: počet vlákien služby a teplota
    vlakien: usize,
    teplo: Teplo,
}

/// Služba plagátov (klon zdieľa tú istú službu).
#[derive(Clone)]
pub struct Plagaty {
    v: Arc<Vnutro>,
}

impl std::fmt::Debug for Plagaty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self.v.stav();
        let n = s.ram.mapa.len() + s.ram_log.mapa.len();
        write!(
            f,
            "Plagaty(fronta {}, predčítanie {}, beží {}, v pamäti {n})",
            s.fronta.len(),
            s.predcitanie.len(),
            s.bezi.len()
        )
    }
}

/// Spoločná služba procesu `klic --tv` (S3, IPTV a doplnky ju zdieľajú – jedna pamäť, jedna karta).
static SLUZBA: OnceLock<Plagaty> = OnceLock::new();

/// H58: počet vlákien služby – jadrá − 1 (jedno ostáva slučke obrazovky), najviac [`VLAKIEN`], aspoň 1.
pub fn pocet_vlakien() -> usize {
    let jadier = std::thread::available_parallelism().map_or(1, |n| n.get());
    jadier.saturating_sub(1).clamp(1, VLAKIEN)
}

/// Spustí spoločnú službu procesu (raz; ďalšie volanie nič). `karta` = oddiel karty (`PLAGATY/`), `None` = len RAM.
pub fn spusti_spolocnu(karta: Option<crate::s3::OddielKarty>) {
    SLUZBA.get_or_init(|| {
        let karta = karta.map(|o| Box::new(MiestoPlagatov(o)) as Box<dyn MiestoS3 + Send + Sync>);
        let limity = LimityPamate {
            ram: NAJVIAC_RAM,
            karta: NAJVIAC_KARTA,
            ram_log: NAJVIAC_RAM_LOG,
            karta_log: NAJVIAC_KARTA_LOG,
        };
        Plagaty::s_limitmi(
            pocet_vlakien(),
            Arc::new(|| Box::new(StahovacSiete::default()) as Box<dyn Stahovac>),
            karta,
            Box::new(|r| println!("TV {r}")),
            limity,
            Teplo::krabicky(),
        )
    });
}

/// Spoločná služba, ak beží (v skúškach vlákien nie – tie sťahujú po starom).
pub fn sluzba() -> Option<&'static Plagaty> {
    SLUZBA.get()
}

/// Priečinok `PLAGATY/` na oddiele karty (pripojí sa len na čas dávky).
#[derive(Debug, Clone)]
pub struct MiestoPlagatov(pub crate::s3::OddielKarty);

impl MiestoS3 for MiestoPlagatov {
    fn otvor(&self) -> io::Result<crate::s3::Otvorene> {
        self.0.otvor_priecinok(PRIECINOK_PLAGATOV)
    }
}

impl Vnutro {
    fn stav(&self) -> MutexGuard<'_, Stav> {
        self.stav.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn limit_ram(&self, druh: Druh) -> usize {
        if druh.je_logo() { self.limity.ram_log } else { self.limity.ram }
    }

    /// H58: teplota (najviac raz za [`OBNOVA_TEPLOTY`] – čítanie súboru jadra len pri práci).
    fn teplota(&self, s: &mut Stav) -> Option<f64> {
        match s.teplota {
            Some((kedy, t)) if kedy.elapsed() < OBNOVA_TEPLOTY => t,
            _ => {
                let t = (self.teplo.citaj)();
                s.teplota = Some((Instant::now(), t));
                t
            }
        }
    }
}

impl Stav {
    /// Pamäť RAM druhu.
    fn ram(&mut self, druh: Druh) -> &mut PamatRam {
        if druh.je_logo() { &mut self.ram_log } else { &mut self.ram }
    }
}

impl Plagaty {
    /// Spustí službu s `vlakien` vláknami (nízka priorita), bez merania teploty. `zaznam` dostane riadky bez
    /// adries. V prevádzke [`spusti_spolocnu`].
    #[cfg(test)]
    pub fn spusti(
        vlakien: usize,
        stahovac: VytvorStahovac,
        karta: Option<Box<dyn MiestoS3 + Send + Sync>>,
        zaznam: Box<dyn Fn(String) + Send + Sync>,
    ) -> Plagaty {
        let limity = LimityPamate {
            ram: NAJVIAC_RAM,
            karta: NAJVIAC_KARTA,
            ram_log: NAJVIAC_RAM_LOG,
            karta_log: NAJVIAC_KARTA_LOG,
        };
        Self::s_limitmi(vlakien, stahovac, karta, zaznam, limity, Teplo::ziadne())
    }

    fn s_limitmi(
        vlakien: usize,
        stahovac: VytvorStahovac,
        karta: Option<Box<dyn MiestoS3 + Send + Sync>>,
        zaznam: Box<dyn Fn(String) + Send + Sync>,
        limity: LimityPamate,
        teplo: Teplo,
    ) -> Plagaty {
        let vlakien = vlakien.max(1);
        let v = Arc::new(Vnutro {
            stav: Mutex::new(Stav {
                fronta: VecDeque::new(),
                predcitanie: VecDeque::new(),
                bezi: HashMap::new(),
                zlyhane: HashSet::new(),
                ram: PamatRam::default(),
                ram_log: PamatRam::default(),
                dorucenie: HashMap::new(),
                karta: StavKarty::default(),
                stat: Statistika::default(),
                pracuje: 0,
                prva: HashMap::new(),
                teplota: None,
                koniec: false,
            }),
            zmena: Condvar::new(),
            stahovac,
            karta,
            zaznam,
            limity,
            vlakien,
            teplo,
        });
        for i in 0..vlakien {
            let v = Arc::clone(&v);
            let _ = std::thread::Builder::new().name(format!("plagaty-{i}")).spawn(move || {
                let _ = crate::sys::nizka_priorita();
                // H58: vlákna služby dekódujú každé svoj obrázok – bez ďalších vlákien na rovinu JPEG
                orchidea_jadro::paralel::v_jednom_vlakne(|| pracuj(&v));
            });
        }
        Plagaty { v }
    }

    /// Nový zoznam chýbajúcich plagátov skupiny (v poradí priority – viditeľné najprv). Nahradí starý zoznam
    /// skupiny: čo v ňom už nie je, sa zruší; nová skupina ide pred ostatné. Plagát z RAM sa doručí hneď (v tomto
    /// vlákne), rozbehnutý dobehne a doručí sa aj tejto žiadosti.
    pub fn nastav(&self, skupina: Skupina, dorucenie: Dorucenie, ziadosti: Vec<Ziadost>) {
        self.nastav_druh(skupina, dorucenie, Druh::Plagat, ziadosti);
    }

    /// H45: ako [`Plagaty::nastav`], ale pre obrázky druhu `druh` (logá staníc: [`Druh::Logo`] – obdĺžnik
    /// `Ziadost::sirka × vyska`, alfa). Skupina má jeden druh.
    pub fn nastav_druh(&self, skupina: Skupina, dorucenie: Dorucenie, druh: Druh, ziadosti: Vec<Ziadost>) {
        let mut hned = Vec::new();
        {
            let mut s = self.v.stav();
            s.dorucenie.insert(skupina, dorucenie.clone());
            let ostatne: VecDeque<Uloha> =
                std::mem::take(&mut s.fronta).into_iter().filter(|u| u.skupina != skupina).collect();
            let teraz = Instant::now();
            let mut v_zozname = HashSet::new();
            for z in ziadosti {
                let pamat = z.pamat_druhu(druh);
                if !v_zozname.insert((pamat.clone(), z.kluc.clone())) || s.zlyhane.contains(&pamat) {
                    continue;
                }
                if let Some(p) = s.ram(druh).daj(&pamat) {
                    s.stat.ram += 1;
                    s.stat.loga += druh.je_logo() as usize;
                    hned.push((z.kluc, p));
                } else if let Some(c) = s.bezi.get_mut(&pamat) {
                    if !c.iter().any(|(sk, k, _)| *sk == skupina && *k == z.kluc) {
                        c.push((skupina, z.kluc, teraz));
                    }
                } else {
                    s.fronta.push_back(Uloha { skupina, z, druh, pamat, od: teraz, predcitanie: false });
                }
            }
            s.fronta.extend(ostatne);
            if !s.fronta.is_empty() {
                self.v.zmena.notify_all();
            }
        }
        for (k, p) in hned {
            dorucenie(&k, p);
        }
    }

    /// **H58: predčítanie** – plagáty (logá), ktoré obrazovka ešte neukazuje (susedné rady, ďalšia strana), v poradí
    /// priority. Idú až po všetkých viditeľných (všetkých skupín) a len keď krabička nie je teplá (pod cieľom
    /// strážcu o [`PREDCITANIE_POD_CIELOM`] °C) – inak sa zahodia. Výsledok len do pamäte (RAM a karta), nedoručuje
    /// sa: keď ho obrazovka zažiada ([`Plagaty::nastav`]), doručí sa hneď z RAM. Nový zoznam skupiny nahradí starý
    /// (čo v ňom nie je, sa nestiahne; rozbehnuté dobehne); najviac [`NAJVIAC_PREDCITANIA`]. Prázdny zoznam =
    /// koniec predčítania skupiny (obrazovka sa zavrela).
    pub fn predcitaj(&self, skupina: Skupina, druh: Druh, ziadosti: Vec<Ziadost>) {
        let mut s = self.v.stav();
        let ostatne: VecDeque<Uloha> =
            std::mem::take(&mut s.predcitanie).into_iter().filter(|u| u.skupina != skupina).collect();
        let teraz = Instant::now();
        let mut v_zozname = HashSet::new();
        let mut nove = Vec::new();
        for z in ziadosti {
            let pamat = z.pamat_druhu(druh);
            let netreba = s.ram(druh).ma(&pamat)
                || s.bezi.contains_key(&pamat)
                || s.zlyhane.contains(&pamat)
                || s.fronta.iter().any(|u| u.pamat == pamat);
            if netreba || !v_zozname.insert(pamat.clone()) {
                continue;
            }
            nove.push(Uloha { skupina, z, druh, pamat, od: teraz, predcitanie: true });
            if nove.len() >= NAJVIAC_PREDCITANIA {
                break;
            }
        }
        let je = !nove.is_empty();
        s.predcitanie = nove.into_iter().chain(ostatne).collect();
        if je {
            self.v.zmena.notify_all();
        }
    }

    /// Počet žiadostí vo fronte (skúšky).
    #[cfg(test)]
    fn vo_fronte(&self) -> usize {
        self.v.stav().fronta.len()
    }
}

/// Koniec služby (skúšky): vlákna dobehnú a skončia.
#[cfg(test)]
impl Plagaty {
    fn skonci(&self) {
        self.v.stav().koniec = true;
        self.v.zmena.notify_all();
    }
}

/// Čo má vlákno robiť.
enum Praca {
    Uloha(Uloha),
    Zapis(Vec<(String, Vec<u8>)>),
}

/// H58: ďalšia práca – viditeľné, potom predčítanie (nie v teple), potom zápis na kartu; inak spánok na podmienke
/// (bez časovača – vlákno naprázdno nebeží). V teple (cieľ strážcu) pracuje len jedno vlákno.
fn dalsia_praca(v: &Vnutro) -> Option<Praca> {
    let mut s = v.stav();
    loop {
        if s.koniec {
            return None;
        }
        let ma_pracu = !s.fronta.is_empty() || !s.predcitanie.is_empty();
        let teplota = if ma_pracu { v.teplota(&mut s) } else { None };
        let povolenych = if teplota.is_some_and(|t| t >= v.teplo.ciel) { 1 } else { v.vlakien };
        if s.pracuje < povolenych {
            if let Some(u) = s.fronta.pop_front() {
                s.pracuje += 1;
                return Some(Praca::Uloha(u));
            }
            if teplota.is_some_and(|t| t >= v.teplo.ciel - PREDCITANIE_POD_CIELOM) {
                // chladný systém: v teple sa nepredčítava (obrazovka pošle nový zoznam pri ďalšom pohybe)
                s.predcitanie.clear();
            } else if let Some(u) = s.predcitanie.pop_front() {
                s.pracuje += 1;
                return Some(Praca::Uloha(u));
            }
        }
        if !s.karta.na_zapis.is_empty() && s.pracuje == 0 && s.fronta.is_empty() {
            return Some(Praca::Zapis(std::mem::take(&mut s.karta.na_zapis)));
        }
        s = v.zmena.wait(s).unwrap_or_else(|e| e.into_inner());
    }
}

/// Práca jedného vlákna služby.
fn pracuj(v: &Vnutro) {
    let mut stahovac: Option<Box<dyn Stahovac>> = None;
    while let Some(p) = dalsia_praca(v) {
        let u = match p {
            Praca::Zapis(z) => {
                zapis_na_kartu(v, z);
                continue;
            }
            Praca::Uloha(u) => u,
        };
        if let Some(dalsie) = zacni(v, &u) {
            // karta (dávka), potom sieť
            let mut ulohy = vec![u];
            ulohy.extend(dalsie);
            let z_karty = citaj_z_karty(v, &ulohy);
            for (u, p) in ulohy.into_iter().zip(z_karty) {
                let (p, zdroj) = match p {
                    Some(p) => (Some(p), Zdroj::Karta),
                    None => {
                        let s = stahovac.get_or_insert_with(|| (v.stahovac)());
                        let p = stiahni(v, s.as_mut(), &u);
                        // H54: spojenia do riadku dávky; H56: sady TLS nových spojení
                        let (nove, znova) = s.spojenia();
                        let (chacha, aes) = s.sady_tls();
                        if nove + znova + chacha + aes > 0 {
                            let mut st = v.stav();
                            st.stat.spojenia_nove += nove;
                            st.stat.spojenia_znova += znova;
                            st.stat.tls_chacha += chacha;
                            st.stat.tls_aes += aes;
                        }
                        (p, Zdroj::Siet)
                    }
                };
                hotovo(v, &u, p, zdroj);
            }
        }
        let mut s = v.stav();
        s.pracuje -= 1;
        if s.pracuje == 0 && s.fronta.is_empty() && s.predcitanie.is_empty() {
            if let Some(r) = s.stat.riadok() {
                (v.zaznam)(r);
            }
            s.stat = Statistika::default();
        }
        // ďalšie vlákno smie pracovať (teplo), alebo zápis na kartu
        if !s.fronta.is_empty() || !s.predcitanie.is_empty() || !s.karta.na_zapis.is_empty() {
            v.zmena.notify_all();
        }
    }
}

/// Začiatok úlohy: z RAM hneď (alebo nič pri predčítaní), k rozbehnutej sa pridá čakateľ; inak sa zapíše, že
/// beží, a vráti ďalšie úlohy z fronty, ktoré sú na karte (jedno pripojenie pre všetky). `None` = hotovo.
fn zacni(v: &Vnutro, u: &Uloha) -> Option<Vec<Uloha>> {
    let mut s = v.stav();
    if let Some(p) = s.ram(u.druh).daj(&u.pamat) {
        if u.predcitanie {
            return None;
        }
        s.stat.ram += 1;
        s.stat.loga += u.druh.je_logo() as usize;
        s.stat.dorucene(u.od);
        let d = s.dorucenie.get(u.skupina).cloned();
        drop(s);
        if let Some(d) = d {
            d(&u.z.kluc, p);
        }
        return None;
    }
    if let Some(c) = s.bezi.get_mut(&u.pamat) {
        if !u.predcitanie {
            c.push((u.skupina, u.z.kluc.clone(), u.od));
        }
        return None;
    }
    let cakatelia = if u.predcitanie { Vec::new() } else { vec![(u.skupina, u.z.kluc.clone(), u.od)] };
    s.bezi.insert(u.pamat.clone(), cakatelia);
    s.stat.rozpis.fronta.pridaj(u.od.elapsed());
    let mut dalsie = Vec::new();
    if let Some(index) = s.karta.index.as_ref().filter(|_| v.karta.is_some()) {
        let na_karte: Vec<usize> = s
            .fronta
            .iter()
            .enumerate()
            .filter(|(_, x)| index.contains_key(&x.meno()) && !s.bezi.contains_key(&x.pamat))
            .map(|(i, _)| i)
            .take(CITANI_NARAZ - 1)
            .collect();
        for i in na_karte.into_iter().rev() {
            if let Some(x) = s.fronta.remove(i) {
                dalsie.push(x);
            }
        }
        dalsie.reverse();
        for x in &dalsie {
            s.bezi.insert(x.pamat.clone(), vec![(x.skupina, x.z.kluc.clone(), x.od)]);
            s.stat.rozpis.fronta.pridaj(x.od.elapsed());
        }
    }
    Some(dalsie)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Zdroj {
    Karta,
    Siet,
}

/// H58: druh dát (dôvod „formát …“ do záznamu – nikdy obsah ani adresa).
fn druh_dat(b: &[u8]) -> &'static str {
    if let Some(f) = orchidea_formaty::rozpoznaj(b) {
        return f.meno();
    }
    let zaciatok = b.iter().position(|c| !c.is_ascii_whitespace()).map_or(&b[..0], |i| &b[i..]);
    match b.get(4..12) {
        _ if b.starts_with(b"GIF8") => "GIF",
        Some(t) if t.starts_with(b"ftypavi") => "AVIF",
        Some(t) if t.starts_with(b"ftyphei") || t.starts_with(b"ftypmif1") => "HEIF",
        _ if b.is_empty() => "prázdne",
        _ if zaciatok.starts_with(b"<") => "text (HTML/SVG)",
        _ if zaciatok.starts_with(b"{") => "JSON",
        _ => "neznámy",
    }
}

/// Stiahne a dekóduje plagát (logo): adresy v poradí, prvá, ktorá sa stiahne aj dekóduje. **H58:** pred adresou
/// TMDB s väčšou veľkosťou sa skúsi menšia ([`tmdb_mensia`]); prvá adresa skupiny, ktorá [`PRAH_PRVEJ`]× po sebe
/// nešla (a ďalšia áno), sa preskakuje; časti času do rozpisu.
fn stiahni(v: &Vnutro, st: &mut dyn Stahovac, u: &Uloha) -> Option<Plagat> {
    let z = &u.z;
    let najviac = if u.druh.je_logo() { NAJVIAC_BAJTOV_LOGA } else { NAJVIAC_BAJTOV };
    let preskocit = z.adresy.len() > 1 && v.stav().prva.get(u.skupina).is_some_and(|p| p.preskocit);
    // (adresa, je to prvá adresa hostiteľa)
    let mut adresy: Vec<(String, bool)> = Vec::new();
    for (i, a) in z.adresy.iter().enumerate() {
        if i == 0 && preskocit {
            continue;
        }
        if !u.druh.je_logo()
            && let Some(m) = tmdb_mensia(a, z.sirka)
        {
            adresy.push((m, false));
        }
        adresy.push((a.clone(), i == 0 && z.adresy.len() > 1));
    }
    let mut dovod_prvej: Option<String> = None;
    for (a, prva) in &adresy {
        let r = st.stiahni(a, najviac, z.povolena);
        let c = st.casy();
        let r = match r {
            Ok(b) => {
                let p = dekoduj_druh_s_casmi(&b, u.druh, z.sirka);
                let mut s = v.stav();
                if c != CasySiete::default() {
                    s.stat.rozpis.siet(&c);
                }
                match p {
                    Some((p, (dek, zm))) => {
                        s.stat.rozpis.dekodovanie.pridaj(dek);
                        if !u.druh.je_logo() {
                            s.stat.rozpis.zmensenie.pridaj(zm);
                        }
                        Ok(p)
                    }
                    None => Err(format!("formát {}", druh_dat(&b))),
                }
            }
            Err(e) => {
                if c != CasySiete::default() {
                    v.stav().stat.rozpis.siet(&c);
                }
                Err(if c.stav != 0 && !(200..300).contains(&c.stav) {
                    format!("HTTP {}", c.stav)
                } else {
                    e.to_string()
                })
            }
        };
        match r {
            Ok(p) => {
                prva_adresa(v, u.skupina, *prva, dovod_prvej);
                return Some(p);
            }
            Err(d) if *prva => dovod_prvej = Some(d),
            Err(_) => {}
        }
    }
    None
}

/// H58: výsledok prvej adresy skupiny (zmenšený obrázok servera): prvá šla → od nuly; nešla a ďalšia áno →
/// [`PRAH_PRVEJ`]× po sebe → odteraz sa preskakuje, do záznamu raz dôvod (len kód HTTP alebo druh).
fn prva_adresa(v: &Vnutro, skupina: Skupina, prva_sla: bool, dovod: Option<String>) {
    let mut s = v.stav();
    if prva_sla {
        s.prva.entry(skupina).or_default().zlyhani = 0;
        return;
    }
    let Some(d) = dovod else { return };
    s.stat.prva_nejde += 1;
    s.stat.prva_dovod.clone_from(&d);
    let p = s.prva.entry(skupina).or_default();
    p.zlyhani += 1;
    if p.zlyhani >= PRAH_PRVEJ && !p.preskocit {
        p.preskocit = true;
        drop(s);
        (v.zaznam)(format!(
            "plagáty: {skupina} – zmenšené zo servera nejdú {PRAH_PRVEJ}× po sebe ({d}) – ďalej len originály"
        ));
    }
}

/// Výsledok úlohy: do RAM, všetkým čakateľom, potom (zo siete) kódovanie a zápis na kartu.
fn hotovo(v: &Vnutro, u: &Uloha, p: Option<Plagat>, zdroj: Zdroj) {
    let mut s = v.stav();
    let cakatelia = s.bezi.remove(&u.pamat).unwrap_or_default();
    let Some(p) = p else {
        s.stat.chyby += 1;
        s.zlyhane.insert(u.pamat.clone());
        return;
    };
    for (_, _, od) in &cakatelia {
        match zdroj {
            Zdroj::Karta => s.stat.karta += 1,
            Zdroj::Siet => s.stat.siet += 1,
        }
        s.stat.loga += u.druh.je_logo() as usize;
        s.stat.dorucene(*od);
    }
    if u.predcitanie && cakatelia.is_empty() {
        s.stat.predcitane += 1;
    }
    s.ram(u.druh).vloz(u.pamat.clone(), p.clone(), v.limit_ram(u.druh));
    let dorucit: Vec<(Dorucenie, String)> =
        cakatelia.into_iter().filter_map(|(sk, k, _)| s.dorucenie.get(sk).cloned().map(|d| (d, k))).collect();
    drop(s);
    // H58: najprv obrazovke, až potom kódovanie pre kartu
    for (d, k) in dorucit {
        let t = Instant::now();
        d(&k, p.clone());
        v.stav().stat.rozpis.dorucenie.pridaj(t.elapsed());
    }
    if zdroj != Zdroj::Siet || v.karta.is_none() {
        return;
    }
    let t = Instant::now();
    let subor = if u.druh.je_logo() { logo_na_png(&p) } else { na_jpeg(&p) };
    let mut s = v.stav();
    s.stat.rozpis.kodovanie.pridaj(t.elapsed());
    if let Some(j) = subor
        && !s.karta.vypnuta
    {
        s.karta.na_zapis.push((u.meno(), j));
        if s.karta.na_zapis.len() >= ZAPIS_PO {
            let z = std::mem::take(&mut s.karta.na_zapis);
            drop(s);
            zapis_na_kartu(v, z);
        }
    }
}

/// Načíta zoznam súborov na karte (raz), potom plagáty úloh, ktoré na karte sú – jedno pripojenie. H58: čas
/// čítania a dekódovania z karty do rozpisu (na plagát).
fn citaj_z_karty(v: &Vnutro, ulohy: &[Uloha]) -> Vec<Option<Plagat>> {
    let mut vysledok: Vec<Option<Plagat>> = ulohy.iter().map(|_| None).collect();
    let Some(miesto) = v.karta.as_ref() else { return vysledok };
    let (treba_index, mena): (bool, Vec<Option<String>>) = {
        let s = v.stav();
        if s.karta.vypnuta {
            return vysledok;
        }
        let mena = ulohy
            .iter()
            .map(|u| {
                let m = u.meno();
                let je = s.karta.index.as_ref().is_none_or(|i| i.contains_key(&m));
                je.then_some(m)
            })
            .collect();
        (s.karta.index.is_none(), mena)
    };
    if !treba_index && mena.iter().all(Option::is_none) {
        return vysledok;
    }
    let t = Instant::now();
    let o = match miesto.otvor() {
        Ok(o) => o,
        Err(e) => {
            vypni_kartu(v, &e);
            return vysledok;
        }
    };
    let index = if treba_index { Some(citaj_index(o.priecinok())) } else { None };
    // pripojenie a zoznam súborov sa rozpočíta na prečítané plagáty
    let mut spolocne = t.elapsed();
    let mut casy = Vec::new();
    let mut chybne = Vec::new();
    for (i, m) in mena.iter().enumerate() {
        let Some(m) = m else { continue };
        if index.as_ref().is_some_and(|x| !x.contains_key(m)) {
            continue;
        }
        let t = Instant::now();
        let u = &ulohy[i];
        let p = fs::read(o.priecinok().join(m)).ok().and_then(|b| dekoduj_druh(&b, u.druh, u.z.sirka));
        if p.is_none() {
            chybne.push(m.clone());
            let _ = fs::remove_file(o.priecinok().join(m));
        } else {
            casy.push(t.elapsed() + std::mem::take(&mut spolocne));
        }
        vysledok[i] = p;
    }
    drop(o);
    let mut s = v.stav();
    for c in casy {
        s.stat.rozpis.karta.pridaj(c);
    }
    if let Some(x) = index {
        s.karta.index.get_or_insert(x);
    }
    if let Some(x) = s.karta.index.as_mut() {
        for m in chybne {
            x.remove(&m);
        }
    }
    vysledok
}

/// Súbory pamäte plagátov v priečinku (len naše mená – odtlačok `.jpg`, logá `.png`).
fn citaj_index(p: &Path) -> HashMap<String, (u64, SystemTime)> {
    let Ok(rd) = fs::read_dir(p) else { return HashMap::new() };
    rd.flatten()
        .filter_map(|e| {
            let m = e.file_name().into_string().ok()?;
            let md = e.metadata().ok()?;
            (md.is_file() && m.len() == 28 && (m.ends_with(".jpg") || je_logo_na_karte(&m)))
                .then(|| (m, (md.len(), md.modified().unwrap_or(SystemTime::UNIX_EPOCH))))
        })
        .collect()
}

/// Zapíše zmenšené plagáty na kartu (jedno pripojenie) a zmaže najstaršie nad limit.
fn zapis_na_kartu(v: &Vnutro, zapis: Vec<(String, Vec<u8>)>) {
    let Some(miesto) = v.karta.as_ref() else { return };
    let o = match miesto.otvor() {
        Ok(o) => o,
        Err(e) => return vypni_kartu(v, &e),
    };
    let index = if v.stav().karta.index.is_none() { Some(citaj_index(o.priecinok())) } else { None };
    let mut zapisane = Vec::new();
    let mut chyba = None;
    let mut casy = Vec::new();
    for (m, b) in zapis {
        let t = Instant::now();
        let r = fs::write(o.priecinok().join(&m), &b);
        casy.push(t.elapsed());
        match r {
            Ok(()) => zapisane.push((m, b.len() as u64)),
            Err(e) => {
                chyba = Some(e);
                break;
            }
        }
    }
    let mut s = v.stav();
    for c in casy {
        s.stat.rozpis.zapis.pridaj(c);
    }
    if let Some(x) = index {
        s.karta.index.get_or_insert(x);
    }
    let teraz = SystemTime::now();
    let ix = s.karta.index.get_or_insert_with(HashMap::new);
    for (m, n) in zapisane {
        ix.insert(m, (n, teraz));
    }
    // limit: najstaršie preč – plagáty a logá (H45) každé vo svojom diele karty
    let mut zmaz = Vec::new();
    for (logo, limit) in [(false, v.limity.karta), (true, v.limity.karta_log)] {
        let mut spolu: u64 =
            ix.iter().filter(|(m, _)| je_logo_na_karte(m) == logo).map(|(_, (n, _))| n).sum();
        if spolu <= limit {
            continue;
        }
        let mut podla_veku: Vec<(String, u64, SystemTime)> = ix
            .iter()
            .filter(|(m, _)| je_logo_na_karte(m) == logo)
            .map(|(m, (n, t))| (m.clone(), *n, *t))
            .collect();
        podla_veku.sort_by_key(|(_, _, t)| *t);
        for (m, n, _) in podla_veku {
            if spolu <= limit * 9 / 10 {
                break;
            }
            spolu -= n;
            ix.remove(&m);
            zmaz.push(m);
        }
    }
    drop(s);
    for m in &zmaz {
        let _ = fs::remove_file(o.priecinok().join(m));
    }
    drop(o);
    if let Some(e) = chyba {
        vypni_kartu(v, &e);
    }
}

/// Karta nejde (nepripojí sa, plná, len na čítanie) – do konca behu len RAM; jeden riadok do záznamu.
fn vypni_kartu(v: &Vnutro, e: &io::Error) {
    let mut s = v.stav();
    if !s.karta.vypnuta {
        s.karta.vypnuta = true;
        s.karta.na_zapis.clear();
        drop(s);
        (v.zaznam)(format!("plagáty: karta nejde ({:?}) – len pamäť RAM", e.kind()));
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Skúšobný obrázok PNG `w × h` (prechod) – bajty.
    fn png(w: usize, h: usize) -> Vec<u8> {
        let v: Vec<u8> =
            (0..w * h).flat_map(|i| [((i % w) * 255 / w) as u8, ((i / w) * 255 / h) as u8, 90]).collect();
        let o = Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(v)).unwrap();
        orchidea_formaty::png::zapis(&o, &Default::default()).unwrap()
    }

    fn jpeg(w: usize, h: usize, pruhy: bool) -> Vec<u8> {
        let v: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let b = if pruhy && (i % w / 7).is_multiple_of(2) { 40 } else { 200 };
                [((i % w) * 255 / w) as u8, ((i / w) * 255 / h) as u8, b]
            })
            .collect();
        let o = Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(v)).unwrap();
        orchidea_formaty::jpeg::zapis(&o, &Default::default()).unwrap()
    }

    /// Server v pamäti: adresa → obrázok, oneskorenie, počítadlo žiadostí a najviac súbežných.
    #[derive(Default)]
    struct Server {
        obrazky: Mutex<HashMap<String, Vec<u8>>>,
        oneskorenie: Duration,
        ziadosti: Mutex<Vec<String>>,
        naraz: AtomicUsize,
        najviac_naraz: AtomicUsize,
    }

    /// Sťahovač zo servera v pamäti; H58: časti času (server = oneskorenie, stav 200 alebo 404).
    struct StahovacServera(Arc<Server>, CasySiete);

    impl StahovacServera {
        fn novy(s: Arc<Server>) -> StahovacServera {
            StahovacServera(s, CasySiete::default())
        }
    }

    impl Stahovac for StahovacServera {
        fn stiahni(
            &mut self,
            a: &str,
            _: usize,
            povolena: Option<fn(&str) -> bool>,
        ) -> Result<Vec<u8>, &'static str> {
            let s = &self.0;
            if povolena.is_some_and(|f| !f(a)) {
                return Err("adresa");
            }
            let n = s.naraz.fetch_add(1, Ordering::SeqCst) + 1;
            s.najviac_naraz.fetch_max(n, Ordering::SeqCst);
            s.ziadosti.lock().unwrap().push(a.to_string());
            std::thread::sleep(s.oneskorenie);
            s.naraz.fetch_sub(1, Ordering::SeqCst);
            let r = s.obrazky.lock().unwrap().get(a).cloned().ok_or("HTTP");
            self.1 = CasySiete {
                server: s.oneskorenie,
                bajtov: r.as_ref().map_or(0, Vec::len),
                stav: if r.is_ok() { 200 } else { 404 },
                ..Default::default()
            };
            r
        }

        fn casy(&mut self) -> CasySiete {
            std::mem::take(&mut self.1)
        }
    }

    fn server(n: usize, oneskorenie_ms: u64) -> Arc<Server> {
        let s = Server { oneskorenie: Duration::from_millis(oneskorenie_ms), ..Default::default() };
        let b = png(60, 90);
        for i in 0..n {
            s.obrazky.lock().unwrap().insert(format!("http://s/p{i}.png?sig=x{i}"), b.clone());
        }
        Arc::new(s)
    }

    fn sluzba(s: &Arc<Server>, vlakien: usize, karta: Option<&Path>) -> Plagaty {
        let s2 = Arc::clone(s);
        Plagaty::s_limitmi(
            vlakien,
            Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>),
            karta.map(|p| Box::new(crate::s3::Priecinok(p.to_path_buf())) as Box<dyn MiestoS3 + Send + Sync>),
            Box::new(|r| assert!(!r.contains("http"), "{r}")),
            limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG),
            Teplo::ziadne(),
        )
    }

    fn limity_skusky(karta: u64, karta_log: u64) -> LimityPamate {
        LimityPamate { ram: NAJVIAC_RAM, karta, ram_log: NAJVIAC_RAM_LOG, karta_log }
    }

    fn z(i: usize) -> Ziadost {
        Ziadost {
            kluc: format!("k{i}"),
            adresy: vec![format!("http://s/p{i}.png?sig=x{i}")],
            sirka: 30,
            povolena: None,
        }
    }

    /// Doručenia do kanála.
    fn kanal() -> (Dorucenie, std::sync::mpsc::Receiver<(String, Plagat)>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        (Arc::new(move |k: &str, p| tx.lock().unwrap().send((k.to_string(), p)).unwrap()), rx)
    }

    /// Čaká, kým server nedostal prvú žiadosť (vlákna s nízkou prioritou sa pri záťaži stroja rozbehnú neskoro –
    /// pevné čakanie robilo skúšky „rozbehnuté dobehne“ nestále).
    fn cakaj_na_prvu(s: &Server) {
        let od = Instant::now();
        while s.ziadosti.lock().unwrap().is_empty() {
            assert!(od.elapsed() < Duration::from_secs(30), "server nedostal žiadosť");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn prijmi(rx: &std::sync::mpsc::Receiver<(String, Plagat)>, n: usize) -> Vec<String> {
        // lehota len zhora – pri plnej záťaži stroja (súbežné preklady) 5 s nestačilo, skúška bola nestála
        (0..n).map(|_| rx.recv_timeout(Duration::from_secs(30)).expect("plagát").0).collect()
    }

    /// H56: riadok dávky so sadami TLS nových spojení a cestou AES – len počty.
    #[test]
    fn riadok_davky_so_sadami_tls() {
        let s = Statistika { siet: 2, spojenia_nove: 2, tls_chacha: 1, tls_aes: 1, ..Default::default() };
        let r = s.riadok().unwrap();
        assert!(r.contains("; spojenia nové 2, znova 0; TLS chacha 1, aes 1 (AES "), "{r}");
        assert!(r.ends_with("hw)") || r.ends_with("soft)"), "{r}");
        let bez = Statistika { siet: 1, ..Default::default() }.riadok().unwrap();
        assert!(!bez.contains("TLS"), "{bez}");
        // H56 × H58: spojenia; TLS; predčítané; rozpis – v tomto poradí
        let mut s = Statistika { siet: 1, spojenia_nove: 1, tls_aes: 1, predcitane: 2, ..Default::default() };
        s.rozpis.fronta.pridaj(Duration::from_millis(3));
        let r = s.riadok().unwrap();
        let (a, b) =
            (r.find("; TLS chacha 0, aes 1 (AES ").unwrap(), r.find("; predčítané 2; rozpis ms").unwrap());
        assert!(r.find("; spojenia nové 1").unwrap() < a && a < b, "{r}");
        assert!(r.ends_with("rozpis ms (priemer/najdlhšie): fronta 3/3"), "{r}");
    }

    #[test]
    fn kluc_bez_podpisu_a_odtlacok() {
        assert_eq!(kluc_adresy("http://s/api/i/1?uid=u&sig=s&w=240"), "http://s/api/i/1");
        assert_eq!(kluc_adresy("http://s/i/1?tag=3&sig=s"), "http://s/i/1?tag=3");
        assert_eq!(kluc_adresy("http://s/a.jpg"), "http://s/a.jpg");
        let m = odtlacok("http://s/a.jpg#240");
        assert_eq!(m.len(), 28);
        assert!(m[..24].chars().all(|c| c.is_ascii_hexdigit()), "{m}");
        assert_ne!(m, odtlacok("http://s/a.jpg#200"));
        let d = format!("{:?}", z(1));
        assert!(!d.contains("http"), "{d}");
    }

    #[test]
    fn zmensenie_plosne_zachova_farbu_a_pomer() {
        let p = Plagat { body: vec![0x80_40_C0; 100 * 150], w: 100, h: 150 };
        let q = zmensi_plosne(&p, 37);
        assert_eq!((q.w, q.h), (37, 56));
        assert!(q.body.iter().all(|&b| b == 0x80_40_C0), "{:06x}", q.body[0]);
        // nezväčšuje
        assert_eq!(zmensi_plosne(&p, 300).w, 100);
        // šachovnica čierna/biela → priemer v lineárnom svetle ≈ sRGB 188 (nie 128)
        let s = Plagat {
            body: (0..64 * 64).map(|i| if (i % 64 + i / 64) % 2 == 0 { 0 } else { 0xFF_FF_FF }).collect(),
            w: 64,
            h: 64,
        };
        let q = zmensi_plosne(&s, 8);
        let g = q.body[27] & 0xFF;
        assert!((186..=190).contains(&g), "{g}");
    }

    #[test]
    fn dekodovanie_na_velkost_karty() {
        // JPEG 960 × 1440 → 240: zmenšenie v DCT 1/4 (240 × 360) a bez ďalšieho zmenšenia
        let p = dekoduj(&jpeg(960, 1440, true), 240).unwrap();
        assert_eq!((p.w, p.h), (240, 360));
        // JPEG 1000 × 1500 → 240: DCT 1/4 (250 × 375) a plošné zmenšenie
        let p = dekoduj(&jpeg(1000, 1500, true), 240).unwrap();
        assert_eq!((p.w, p.h), (240, 360));
        let p = dekoduj(&jpeg(1000, 1500, false), 240).unwrap();
        // farba ostane (porovnanie s Lanczosom `plagat_z_bajtov` na prechode)
        let l = orchidea_tv::s3::plagat_z_bajtov(&jpeg(1000, 1500, false), 240).unwrap();
        let rozdiel: u64 = p
            .body
            .iter()
            .zip(&l.body)
            .map(|(a, b)| {
                (0..3)
                    .map(|i| ((a >> (8 * i) & 0xFF) as i64 - (b >> (8 * i) & 0xFF) as i64).unsigned_abs())
                    .sum::<u64>()
            })
            .sum::<u64>()
            / (p.body.len() as u64 * 3);
        assert!(rozdiel < 12, "priemerný rozdiel {rozdiel}");
        // malý sa nezväčšuje, PNG a WebP
        let p = dekoduj(&png(120, 180), 240).unwrap();
        assert_eq!((p.w, p.h), (120, 180));
        let w = dekoduj(include_bytes!("../../../formaty/tests/data/bezstratovy_velky.webp"), 80).unwrap();
        assert_eq!((w.w, w.h), (80, 60));
        assert!(dekoduj(b"nie obrazok", 100).is_none());
    }

    #[test]
    fn subezne_a_raz_kazdy() {
        let s = server(12, 60);
        let pl = sluzba(&s, 4, None);
        let (d, rx) = kanal();
        let od = Instant::now();
        pl.nastav("a", d.clone(), (0..12).map(z).collect());
        let mut k = prijmi(&rx, 12);
        let cas = od.elapsed();
        k.sort();
        assert_eq!(k.len(), 12);
        // 12 × 60 ms po jednom = 720 ms; po štyroch ≈ 180 ms
        assert!(cas < Duration::from_millis(500), "{cas:?}");
        assert!((3..=4).contains(&s.najviac_naraz.load(Ordering::SeqCst)));
        // druhýkrát z RAM – bez servera, hneď (v tomto vlákne)
        pl.nastav("a", d, (0..12).map(z).collect());
        assert_eq!(prijmi(&rx, 12).len(), 12);
        assert_eq!(s.ziadosti.lock().unwrap().len(), 12);
        pl.skonci();
    }

    #[test]
    fn priorita_a_zrusenie() {
        let s = server(40, 30);
        let pl = sluzba(&s, 1, None);
        let (d, rx) = kanal();
        // obrazovka: karty 0–19; posun – teraz chýbajú 20–29 (viditeľné) a 0–19 už nie sú potrebné
        pl.nastav("a", d.clone(), (0..20).map(z).collect());
        cakaj_na_prvu(&s);
        pl.nastav("a", d.clone(), (20..30).map(z).collect());
        let k = prijmi(&rx, 11);
        // prvý (k0) už bežal – dobehne; potom nový zoznam v poradí obrazovky
        assert_eq!(k[0], "k0");
        assert_eq!(k[1..], (20..30).map(|i| format!("k{i}")).collect::<Vec<_>>()[..]);
        std::thread::sleep(Duration::from_millis(100));
        assert!(rx.try_recv().is_err(), "zrušené sa nesťahujú");
        assert_eq!(s.ziadosti.lock().unwrap().len(), 11);
        // iná skupina nezruší prvú, ide pred ňu
        pl.nastav("a", d.clone(), (30..34).map(z).collect());
        pl.nastav("b", d.clone(), vec![z(35)]);
        let k = prijmi(&rx, 5);
        assert!(k.iter().position(|x| x == "k35") < k.iter().position(|x| x == "k33"), "{k:?}");
        // prázdny zoznam = zrušiť čakajúce (relácia sa zavrela)
        pl.nastav("a", d.clone(), (40..50).map(z).collect());
        pl.nastav("a", d, Vec::new());
        assert_eq!(pl.vo_fronte(), 0);
        pl.skonci();
    }

    #[test]
    fn chyba_sa_neopakuje_a_druha_adresa() {
        let s = server(2, 0);
        let pl = sluzba(&s, 2, None);
        let (d, rx) = kanal();
        let mut zla = z(9);
        pl.nastav("a", d.clone(), vec![zla.clone()]);
        std::thread::sleep(Duration::from_millis(100));
        pl.nastav("a", d.clone(), vec![zla.clone()]);
        std::thread::sleep(Duration::from_millis(100));
        assert!(rx.try_recv().is_err());
        assert_eq!(s.ziadosti.lock().unwrap().len(), 1, "zlyhaný sa neskúša znova");
        // zmenšená adresa nejde → originál
        zla.kluc = "k1".into();
        zla.adresy = vec!["http://s/p1.png?sig=x1&w=40".into(), "http://s/p1.png?sig=x1".into()];
        zla.sirka = 20;
        pl.nastav("a", d.clone(), vec![zla]);
        assert_eq!(prijmi(&rx, 1), ["k1"]);
        // nepovolená adresa (doplnky: miestna sieť) sa nestiahne
        let n = s.ziadosti.lock().unwrap().len();
        let z0 = Ziadost { povolena: Some(|a: &str| !a.contains("/p0")), ..z(0) };
        pl.nastav("a", d, vec![z0]);
        std::thread::sleep(Duration::from_millis(100));
        assert!(rx.try_recv().is_err());
        assert_eq!(s.ziadosti.lock().unwrap().len(), n);
        pl.skonci();
    }

    #[test]
    fn lru_v_pamati() {
        let mut m = PamatRam::default();
        let p = |n| Plagat { body: vec![0; n], w: n, h: 1 };
        m.vloz("a".into(), p(100), 1000);
        m.vloz("b".into(), p(100), 1000);
        assert!(m.daj("a").is_some());
        m.vloz("c".into(), p(100), 1000);
        // 3 × 400 B > 1000 → preč najdávnejšie použitý (b)
        assert!(m.daj("b").is_none());
        assert!(m.daj("a").is_some() && m.daj("c").is_some());
        assert_eq!(m.bajtov, 800);
    }

    #[test]
    fn pamat_na_karte() {
        let dir = std::env::temp_dir().join(format!("orchidea-plagaty-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let s = server(30, 0);
        {
            let pl = sluzba(&s, 2, Some(&dir));
            let (d, rx) = kanal();
            pl.nastav("a", d, (0..20).map(z).collect());
            prijmi(&rx, 20);
            // zápis až po prázdnej fronte
            let od = Instant::now();
            while citaj_index(&dir).len() < 20 && od.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(10));
            }
            pl.skonci();
        }
        let mena = citaj_index(&dir);
        assert_eq!(mena.len(), 20);
        // mená bez adresy
        assert!(mena.keys().all(|m| !m.contains("p1") && m.ends_with(".jpg")));
        // nový beh (prázdna RAM): z karty, bez servera
        let pred = s.ziadosti.lock().unwrap().len();
        let pl = sluzba(&s, 2, Some(&dir));
        let (d, rx) = kanal();
        pl.nastav("a", d, (0..20).map(z).collect());
        let k = prijmi(&rx, 20);
        assert_eq!(k.len(), 20);
        assert_eq!(s.ziadosti.lock().unwrap().len(), pred, "z karty, nie zo siete");
        pl.skonci();
        // limit karty: najstaršie preč
        let pl = Plagaty::s_limitmi(
            1,
            {
                let s2 = Arc::clone(&s);
                Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>)
            },
            Some(Box::new(crate::s3::Priecinok(dir.clone()))),
            Box::new(|_| {}),
            limity_skusky(mena.values().map(|(n, _)| n).sum::<u64>() + 1000, NAJVIAC_KARTA_LOG),
            Teplo::ziadne(),
        );
        let (d, rx) = kanal();
        pl.nastav("a", d, (20..30).map(z).collect());
        prijmi(&rx, 10);
        let od = Instant::now();
        while od.elapsed() < Duration::from_secs(5) && [20, 30].contains(&citaj_index(&dir).len()) {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(50));
        let ix = citaj_index(&dir);
        assert!(ix.len() < 30, "{}", ix.len());
        let n: u64 = ix.values().map(|(n, _)| n).sum();
        assert!(n <= pl.v.limity.karta, "{n}");
        // najstaršie (prvý beh) preč, nové ostali
        assert!((20..30).all(|i| ix.contains_key(&odtlacok(&z(i).pamat()))));
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// H45: skúšobné logo PNG s alfou `w × h`: priehľadné pozadie, nepriehľadný biely obdĺžnik v strede (polovica
    /// šírky a výšky) a polopriehľadný (α 128) červený pás dole.
    pub(crate) fn logo_png(w: usize, h: usize) -> Vec<u8> {
        let v: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let (x, y) = (i % w, i / w);
                if y >= h * 7 / 8 {
                    [255, 0, 0, 128]
                } else if (w / 4..w * 3 / 4).contains(&x) && (h / 4..h * 3 / 4).contains(&y) {
                    [255, 255, 255, 255]
                } else {
                    [0, 0, 0, 0]
                }
            })
            .collect();
        let o = Obraz::novy(w, h, Model::Rgb, true, Vzorky::U8(v)).unwrap();
        orchidea_formaty::png::zapis(&o, &Default::default()).unwrap()
    }

    /// Priehľadnosť (0 = nepriehľadný) a farba bodu loga.
    fn bod(p: &Plagat, x: usize, y: usize) -> (u32, u32) {
        let b = p.body[y * p.w + x];
        (b >> 24, b & 0xFF_FF_FF)
    }

    #[test]
    fn logo_s_alfou_zmensenie_zachova_priehladnost() {
        // 400 × 200 → obdĺžnik riadka 100 × 56: pomer strán ostane (100 × 50), bez orezania
        let p = dekoduj_logo(&logo_png(400, 200), 100, 56).unwrap();
        assert_eq!((p.w, p.h), (100, 50));
        // roh priehľadný, stred nepriehľadný biely, pás dole polopriehľadný (farba zložená na čiernu v lineárnom
        // svetle: 50 % červenej ≈ sRGB 188)
        assert_eq!(bod(&p, 2, 2).0, 255);
        assert_eq!(bod(&p, 50, 25), (0, 0xFF_FF_FF));
        let (t, f) = bod(&p, 50, 48);
        assert!((126..=128).contains(&t), "{t}");
        assert!((186..=190).contains(&(f >> 16)) && f & 0xFFFF == 0, "{f:06x}");
        // hrana bieleho obdĺžnika (polovica bodu pokrytá): polopriehľadná, ale stále biela – nie stmavená ani
        // zafarbená priehľadným okolím (premultiplikovaná alfa)
        let q = dekoduj_logo(&logo_png(402, 200), 201, 100).unwrap();
        assert_eq!((q.w, q.h), (201, 100));
        let (t, f) = bod(&q, 150, 40);
        assert!((100..=155).contains(&t), "hrana {t}");
        let na_bielej = orchidea_tv::s3::na_podklad(
            &Plagat { body: vec![q.body[40 * 201 + 150]], w: 1, h: 1 },
            0xFF_FF_FF,
        )
        .body[0];
        assert_eq!(na_bielej & 0xFF, 0xFF, "{f:06x} → {na_bielej:06x}");
        // vysoké logo sa zmestí na výšku, malé sa nezväčšuje
        assert_eq!(dekoduj_logo(&logo_png(100, 400), 100, 56).map(|p| (p.w, p.h)), Some((14, 56)));
        assert_eq!(dekoduj_logo(&logo_png(40, 20), 100, 56).map(|p| (p.w, p.h)), Some((40, 20)));
        // JPEG bez alfy: nepriehľadné; zmenšené už v DCT
        let j = dekoduj_logo(&jpeg(800, 450, false), 100, 56).unwrap();
        assert_eq!((j.w, j.h), (100, 56));
        assert!(!orchidea_tv::s3::ma_priehladnost(&j));
        // na kartu PNG s alfou a späť – rovnaký rozmer, priehľadnosť aj farba (± zaokrúhlenie)
        let b = logo_na_png(&p).unwrap();
        assert_eq!(orchidea_formaty::rozpoznaj(&b), Some(orchidea_formaty::Format::Png));
        let r = dekoduj_logo(&b, 100, 56).unwrap();
        assert_eq!((r.w, r.h), (p.w, p.h));
        for (a, c) in p.body.iter().zip(&r.body) {
            for s in [24, 16, 8, 0] {
                let (x, y) = ((a >> s) & 0xFF, (c >> s) & 0xFF);
                assert!(x.abs_diff(y) <= 2, "{a:08x} ≠ {c:08x}");
            }
        }
        // nepriehľadné logo na kartu bez alfy
        let b = logo_na_png(&j).unwrap();
        assert!(!orchidea_tv::s3::ma_priehladnost(&dekoduj_logo(&b, 100, 56).unwrap()));
    }

    /// Server log (PNG s alfou) na `http://s/l{i}.png`.
    fn server_log(n: usize, oneskorenie_ms: u64) -> Arc<Server> {
        let s = Server { oneskorenie: Duration::from_millis(oneskorenie_ms), ..Default::default() };
        let b = logo_png(160, 90);
        for i in 0..n {
            s.obrazky.lock().unwrap().insert(format!("http://s/l{i}.png"), b.clone());
        }
        Arc::new(s)
    }

    fn zl(i: usize) -> Ziadost {
        Ziadost {
            kluc: format!("l{i}"),
            adresy: vec![format!("http://s/l{i}.png")],
            sirka: 64,
            povolena: None,
        }
    }

    const LOGO: Druh = Druh::Logo { vyska: 36 };

    #[test]
    fn fronta_log_s_prioritou_a_pamat() {
        let s = server_log(40, 20);
        let pl = sluzba(&s, 1, None);
        let (d, rx) = kanal();
        // zoznam staníc: viditeľné 0–11; rýchly posun – teraz viditeľné 20–31, 0–11 už netreba
        pl.nastav_druh("loga", d.clone(), LOGO, (0..12).map(zl).collect());
        cakaj_na_prvu(&s);
        pl.nastav_druh("loga", d.clone(), LOGO, (20..32).map(zl).collect());
        let k = prijmi(&rx, 13);
        assert_eq!(k[0], "l0", "rozbehnuté dobehne");
        assert_eq!(k[1..], (20..32).map(|i| format!("l{i}")).collect::<Vec<_>>()[..]);
        std::thread::sleep(Duration::from_millis(60));
        assert!(rx.try_recv().is_err(), "zrušené logá sa nesťahujú");
        assert_eq!(s.ziadosti.lock().unwrap().len(), 13);
        // logo v obdĺžniku 64 × 36 s alfou
        pl.nastav_druh("loga", d.clone(), LOGO, vec![zl(20)]);
        let (_, p) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!((p.w, p.h), (64, 36));
        assert!(orchidea_tv::s3::ma_priehladnost(&p));
        // to isté logo ako plagát je iný kľúč pamäte (iná veľkosť aj alfa)
        assert_ne!(zl(1).pamat_druhu(LOGO), zl(1).pamat_druhu(Druh::Plagat));
        assert_ne!(zl(1).pamat_druhu(LOGO), zl(1).pamat_druhu(Druh::Logo { vyska: 37 }));
        // logá vo vlastnej pamäti RAM: plagáty ich nevytlačia
        {
            let st = pl.v.stav();
            assert_eq!(st.ram_log.mapa.len(), 13);
            assert_eq!(st.ram.mapa.len(), 0);
        }
        pl.skonci();
        let s = server(4, 0);
        let pl = Plagaty::s_limitmi(
            1,
            {
                let s2 = Arc::clone(&s);
                Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>)
            },
            None,
            Box::new(|_| {}),
            LimityPamate { ram: 30 * 45 * 4, ..limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG) },
            Teplo::ziadne(),
        );
        let sl = server_log(2, 0);
        s.obrazky.lock().unwrap().extend(sl.obrazky.lock().unwrap().clone());
        let (d, rx) = kanal();
        pl.nastav_druh("loga", d.clone(), LOGO, vec![zl(0), zl(1)]);
        prijmi(&rx, 2);
        pl.nastav("a", d.clone(), (0..4).map(z).collect());
        prijmi(&rx, 4);
        let n = s.ziadosti.lock().unwrap().len();
        pl.nastav_druh("loga", d, LOGO, vec![zl(0), zl(1)]);
        assert_eq!(prijmi(&rx, 2), ["l0", "l1"]);
        assert_eq!(s.ziadosti.lock().unwrap().len(), n, "logá z pamäte RAM, nie zo siete");
        assert_eq!(pl.v.stav().ram.mapa.len(), 1, "plagáty nad limit vytlačili len plagáty");
        pl.skonci();
    }

    #[test]
    fn loga_na_karte_png_a_vlastny_diel() {
        let dir = std::env::temp_dir().join(format!("orchidea-loga-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let s = server_log(10, 0);
        {
            let pl = sluzba(&s, 2, Some(&dir));
            let (d, rx) = kanal();
            pl.nastav_druh("loga", d, LOGO, (0..10).map(zl).collect());
            prijmi(&rx, 10);
            let od = Instant::now();
            while citaj_index(&dir).len() < 10 && od.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(10));
            }
            pl.skonci();
        }
        let ix = citaj_index(&dir);
        assert_eq!(ix.len(), 10);
        assert!(ix.keys().all(|m| je_logo_na_karte(m) && !m.contains("l1")), "{ix:?}");
        // nový beh: z karty, s alfou, bez servera
        let pred = s.ziadosti.lock().unwrap().len();
        let pl = sluzba(&s, 2, Some(&dir));
        let (d, rx) = kanal();
        pl.nastav_druh("loga", d, LOGO, (0..10).map(zl).collect());
        for _ in 0..10 {
            let (_, p) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(orchidea_tv::s3::ma_priehladnost(&p) && (p.w, p.h) == (64, 36));
        }
        assert_eq!(s.ziadosti.lock().unwrap().len(), pred, "z karty, nie zo siete");
        pl.skonci();
        // plagáty nad svoj limit mažú len plagáty – logá ostanú
        let sp = server(6, 0);
        let pl = Plagaty::s_limitmi(
            1,
            {
                let s2 = Arc::clone(&sp);
                Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>)
            },
            Some(Box::new(crate::s3::Priecinok(dir.clone()))),
            Box::new(|_| {}),
            limity_skusky(1, NAJVIAC_KARTA_LOG),
            Teplo::ziadne(),
        );
        let (d, rx) = kanal();
        pl.nastav("a", d, (0..6).map(z).collect());
        prijmi(&rx, 6);
        std::thread::sleep(Duration::from_millis(200));
        let ix = citaj_index(&dir);
        assert_eq!(ix.keys().filter(|m| je_logo_na_karte(m)).count(), 10, "{ix:?}");
        assert!(ix.keys().filter(|m| !je_logo_na_karte(m)).count() < 6);
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// Meranie (H42, ručne): `PLAGATY_MERANIE=<priečinok s obrázkami> cargo test … meranie_dekodovania -- --ignored
    /// --nocapture` – `plagat_z_bajtov` (Lanczos) proti [`dekoduj`] na kartu 240 bodov.
    #[test]
    #[ignore]
    fn meranie_dekodovania() {
        let Ok(d) = std::env::var("PLAGATY_MERANIE") else { return };
        let mut mena: Vec<_> = fs::read_dir(&d).unwrap().flatten().map(|e| e.path()).collect();
        mena.sort();
        for m in mena {
            let b = fs::read(&m).unwrap();
            let cas = |f: &dyn Fn() -> Option<Plagat>| {
                let od = Instant::now();
                for _ in 0..5 {
                    std::hint::black_box(f());
                }
                od.elapsed().as_secs_f64() * 1000.0 / 5.0
            };
            let stare = cas(&|| orchidea_tv::s3::plagat_z_bajtov(&b, 240));
            let nove = cas(&|| dekoduj(&b, 240));
            let j = cas(&|| {
                dekoduj(&b, 240).and_then(|p| na_jpeg(&p)).map(|_| Plagat { body: Vec::new(), w: 0, h: 0 })
            });
            println!(
                "{:12} {:4} kB → 240: plagat_z_bajtov {stare:6.1} ms, dekoduj {nove:6.1} ms (+ JPEG na kartu {:4.1} ms)",
                m.file_name().unwrap().to_string_lossy(),
                b.len() / 1024,
                j - nove
            );
        }
        // 24 plagátov (originál JPEG 1000 × 1500), server s oneskorením 50 ms: po jednom (doteraz) a služba
        let b = fs::read(Path::new(&d).join("p1000.jpg")).unwrap();
        let s = Arc::new(Server { oneskorenie: Duration::from_millis(50), ..Default::default() });
        for i in 0..24 {
            s.obrazky.lock().unwrap().insert(format!("http://s/p{i}.png?sig=x{i}"), b.clone());
        }
        let od = Instant::now();
        for i in 0..24 {
            let mut st = StahovacServera::novy(Arc::clone(&s));
            let data = st.stiahni(&format!("http://s/p{i}.png?sig=x{i}"), NAJVIAC_BAJTOV, None).unwrap();
            std::hint::black_box(orchidea_tv::s3::plagat_z_bajtov(&data, 240));
        }
        let stare = od.elapsed();
        let pl = sluzba(&s, VLAKIEN, None);
        let (dor, rx) = kanal();
        let od = Instant::now();
        pl.nastav("a", dor, (0..24).map(|i| Ziadost { sirka: 240, ..z(i) }).collect());
        prijmi(&rx, 24);
        println!(
            "24 plagátov JPEG 1000 × 1500, server 50 ms: po jednom {stare:?}, služba ({VLAKIEN} vlákna) {:?}",
            od.elapsed()
        );
        pl.skonci();
    }

    // ------------------------------------------------------------------------------------------------- H58

    /// Služba so zachytenými riadkami záznamu (bez adries) a teplom.
    fn sluzba_so_zaznamom(
        s: &Arc<Server>,
        vlakien: usize,
        teplo: Teplo,
    ) -> (Plagaty, Arc<Mutex<Vec<String>>>) {
        let riadky = Arc::new(Mutex::new(Vec::new()));
        let (s2, r2) = (Arc::clone(s), Arc::clone(&riadky));
        let pl = Plagaty::s_limitmi(
            vlakien,
            Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>),
            None,
            Box::new(move |r| {
                assert!(!r.contains("http") && !r.contains("://"), "{r}");
                r2.lock().unwrap().push(r);
            }),
            limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG),
            teplo,
        );
        (pl, riadky)
    }

    /// Čaká, kým záznam nemá riadok s `text`.
    fn cakaj_riadok(riadky: &Mutex<Vec<String>>, text: &str) -> String {
        let od = Instant::now();
        loop {
            if let Some(r) = riadky.lock().unwrap().iter().find(|r| r.contains(text)) {
                return r.clone();
            }
            assert!(od.elapsed() < Duration::from_secs(30), "{text}: {:?}", riadky.lock().unwrap());
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Čaká, kým server nedostal `n` žiadostí a služba nemá prácu.
    fn cakaj_ziadosti(s: &Server, pl: &Plagaty, n: usize) {
        let od = Instant::now();
        loop {
            let hotovo = s.ziadosti.lock().unwrap().len() >= n && {
                let st = pl.v.stav();
                st.pracuje == 0 && st.fronta.is_empty() && st.predcitanie.is_empty()
            };
            if hotovo {
                return;
            }
            assert!(od.elapsed() < Duration::from_secs(30), "{:?}", s.ziadosti.lock().unwrap());
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn rozpis_casu_v_riadku_davky() {
        let s = Arc::new(Server { oneskorenie: Duration::from_millis(15), ..Default::default() });
        let b = jpeg(400, 600, false);
        for i in 0..6 {
            s.obrazky.lock().unwrap().insert(format!("http://s/p{i}.png?sig=x{i}"), b.clone());
        }
        let (pl, riadky) = sluzba_so_zaznamom(&s, 2, Teplo::ziadne());
        let (d, rx) = kanal();
        pl.nastav("a", d, (0..6).map(|i| Ziadost { sirka: 100, ..z(i) }).collect());
        prijmi(&rx, 6);
        let r = cakaj_riadok(&riadky, "plagáty: 6 ks");
        // len čísla: fronta, server (oneskorenie 15 ms), prenos s kB, dekódovanie, zmenšenie, doručenie
        assert!(r.contains("rozpis ms (priemer/najdlhšie): fronta "), "{r}");
        for cast in ["server 1", "prenos ", "dekódovanie ", "zmenšenie ", "doručenie "] {
            assert!(r.contains(cast), "{cast}: {r}");
        }
        let kb = b.len() / 1024;
        assert!(r.contains(&format!("({kb} kB)")), "{r}");
        // server v pamäti nemá DNS/TCP/TLS – nuly sa nevypisujú ako merania siete? (vypíšu sa 0/0)
        assert!(r.contains("dns 0/0, tcp 0/0, tls 0/0"), "{r}");
        pl.skonci();
    }

    #[test]
    fn prva_adresa_skupiny_ktora_nejde_sa_preskoci() {
        // server nemá zmenšené (`&w=`) – 404; originály áno. Jedno vlákno: poradie je dané.
        let s = server(8, 2);
        let (pl, riadky) = sluzba_so_zaznamom(&s, 1, Teplo::ziadne());
        let (d, rx) = kanal();
        let ziadosti = (0..8)
            .map(|i| Ziadost {
                adresy: vec![
                    format!("http://s/p{i}.png?sig=x{i}&w=40"),
                    format!("http://s/p{i}.png?sig=x{i}"),
                ],
                ..z(i)
            })
            .collect();
        pl.nastav("s3", d.clone(), ziadosti);
        assert_eq!(prijmi(&rx, 8).len(), 8);
        let zmensene = s.ziadosti.lock().unwrap().iter().filter(|a| a.contains("w=")).count();
        assert_eq!(zmensene, PRAH_PRVEJ as usize, "po {PRAH_PRVEJ} zlyhaniach už len originály");
        assert_eq!(s.ziadosti.lock().unwrap().len(), 8 + PRAH_PRVEJ as usize);
        let r = cakaj_riadok(&riadky, "ďalej len originály");
        assert!(r.contains("s3") && r.contains("(HTTP 404)"), "{r}");
        let r = cakaj_riadok(&riadky, "plagáty: 8 ks");
        assert!(r.contains("zmenšené zo servera nejdú 3 (HTTP 404)"), "{r}");
        // iná skupina sa skúša od začiatku; prvá adresa, ktorá ide, nuluje počet
        let s2 = server(2, 0);
        s2.obrazky.lock().unwrap().insert("http://s/z.png?w=40".into(), png(40, 60));
        let (pl2, _) = sluzba_so_zaznamom(&s2, 1, Teplo::ziadne());
        let (d2, rx2) = kanal();
        let z0 =
            Ziadost { adresy: vec!["http://s/z.png?w=40".into(), "http://s/p0.png?sig=x0".into()], ..z(0) };
        pl2.nastav("iptv", d2, vec![z0]);
        assert_eq!(prijmi(&rx2, 1), ["k0"]);
        assert_eq!(s2.ziadosti.lock().unwrap().as_slice(), ["http://s/z.png?w=40"]);
        pl.skonci();
        pl2.skonci();
    }

    #[test]
    fn tmdb_v_najmensej_postacujucej_velkosti() {
        let t = |a: &str, w| tmdb_mensia(a, w);
        let o = "https://image.tmdb.org/t/p/original/abc.jpg";
        assert_eq!(t(o, 240).as_deref(), Some("https://image.tmdb.org/t/p/w342/abc.jpg"));
        assert_eq!(t(o, 480).as_deref(), Some("https://image.tmdb.org/t/p/w500/abc.jpg"), "4K – mierka 2");
        assert_eq!(t(o, 150).as_deref(), Some("https://image.tmdb.org/t/p/w154/abc.jpg"));
        let b = "https://image.tmdb.org/t/p/w600_and_h900_bestv2/abc.jpg";
        assert_eq!(t(b, 300).as_deref(), Some("https://image.tmdb.org/t/p/w342/abc.jpg"));
        // už dosť malá, väčšia ako w780, iný server, parametre – bez zmeny
        assert_eq!(t("https://image.tmdb.org/t/p/w342/abc.jpg", 240), None);
        assert_eq!(t("https://image.tmdb.org/t/p/w154/abc.jpg", 240), None, "nezväčšuje");
        assert_eq!(t(o, 900), None);
        assert_eq!(t("https://example.org/t/p/original/abc.jpg", 240), None);
        assert_eq!(t("https://image.tmdb.org/t/p/original/abc.jpg?x=1", 240), None);
        assert_eq!(t("https://image.tmdb.org/t/p/original/", 240), None);
        // služba: najprv menšia, pôvodná sa nestiahne; nejde menšia → pôvodná
        let s = server(0, 0);
        s.obrazky.lock().unwrap().insert("https://image.tmdb.org/t/p/w154/a.jpg".into(), png(154, 231));
        s.obrazky.lock().unwrap().insert(o.into(), png(300, 450));
        let pl = sluzba(&s, 1, None);
        let (d, rx) = kanal();
        let za =
            |k: &str, a: &str| Ziadost { kluc: k.into(), adresy: vec![a.into()], sirka: 120, povolena: None };
        pl.nastav("iptv", d.clone(), vec![za("a", "https://image.tmdb.org/t/p/original/a.jpg")]);
        let (k, p) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
        assert_eq!((k.as_str(), p.w), ("a", 120));
        assert_eq!(s.ziadosti.lock().unwrap().as_slice(), ["https://image.tmdb.org/t/p/w154/a.jpg"]);
        pl.nastav("iptv", d, vec![za("b", o)]);
        assert_eq!(prijmi(&rx, 1), ["b"]);
        assert_eq!(s.ziadosti.lock().unwrap()[1..], ["https://image.tmdb.org/t/p/w154/abc.jpg", o]);
        pl.skonci();
    }

    #[test]
    fn predcitanie_az_po_viditelnych_a_len_do_pamate() {
        let s = server(30, 10);
        let pl = sluzba(&s, 1, None);
        let (d, rx) = kanal();
        pl.nastav("a", d.clone(), (0..5).map(z).collect());
        pl.predcitaj("a", Druh::Plagat, (10..20).map(z).collect());
        assert_eq!(prijmi(&rx, 5), (0..5).map(|i| format!("k{i}")).collect::<Vec<_>>());
        cakaj_ziadosti(&s, &pl, 15);
        let ziadosti = s.ziadosti.lock().unwrap().clone();
        let poradie: Vec<String> =
            (0..5).chain(10..20).map(|i| format!("http://s/p{i}.png?sig=x{i}")).collect();
        assert_eq!(ziadosti, poradie, "viditeľné najprv, potom predčítanie v poradí");
        assert!(rx.try_recv().is_err(), "predčítané sa nedoručujú");
        // obrazovka sa posunula: predčítané sú v pamäti – doručia sa hneď (v tomto vlákne), bez servera
        pl.nastav("a", d, vec![z(12), z(13)]);
        assert_eq!(
            (rx.try_recv().unwrap().0, rx.try_recv().unwrap().0),
            ("k12".to_string(), "k13".to_string())
        );
        assert_eq!(s.ziadosti.lock().unwrap().len(), 15);
        // už v pamäti, vo fronte alebo zlyhané sa nepredčítava
        pl.predcitaj("a", Druh::Plagat, (10..20).map(z).collect());
        assert_eq!(pl.v.stav().predcitanie.len(), 0);
        pl.skonci();
    }

    #[test]
    fn predcitanie_pri_pohybe_nezastane_a_zrusene_sa_nestiahne() {
        let s = server(40, 60);
        let pl = sluzba(&s, 1, None);
        let (d, rx) = kanal();
        pl.predcitaj("a", Druh::Plagat, (0..10).map(z).collect());
        cakaj_na_prvu(&s);
        // pohyb: viditeľný plagát ide pred predčítanie, predčítanie sa posunie o 5 (5–9 ostáva, 1–4 už netreba)
        pl.nastav("a", d, vec![z(30)]);
        pl.predcitaj("a", Druh::Plagat, (5..15).map(z).collect());
        assert_eq!(prijmi(&rx, 1), ["k30"]);
        cakaj_ziadosti(&s, &pl, 12);
        let ziadosti = s.ziadosti.lock().unwrap().clone();
        let a = |i: usize| format!("http://s/p{i}.png?sig=x{i}");
        // rozbehnutý 0 dobehol, potom viditeľný 30, potom 5–14 – každý raz; zrušené 1–4 nič nestiahli
        let mut cakane = vec![a(0), a(30)];
        cakane.extend((5..15).map(a));
        assert_eq!(ziadosti, cakane);
        // predčítanie inej skupiny nezruší prvú; prázdny zoznam skupiny = koniec
        pl.predcitaj("a", Druh::Plagat, (20..25).map(z).collect());
        pl.predcitaj("b", Druh::Plagat, Vec::new());
        pl.predcitaj("a", Druh::Plagat, Vec::new());
        let n = pl.v.stav().predcitanie.len();
        assert!(n <= 5);
        // najviac NAJVIAC_PREDCITANIA
        pl.skonci();
        let s = server(40, 0);
        let pl = sluzba(&s, 1, None);
        pl.skonci();
        pl.predcitaj("a", Druh::Plagat, (0..40).map(z).collect());
        assert_eq!(pl.v.stav().predcitanie.len(), NAJVIAC_PREDCITANIA);
    }

    #[test]
    fn v_teple_jedno_vlakno_a_bez_predcitania() {
        let s = server(12, 20);
        let teplota = Arc::new(Mutex::new(56.0));
        let t2 = Arc::clone(&teplota);
        let teplo = Teplo { citaj: Box::new(move || Some(*t2.lock().unwrap())), ciel: 55.0 };
        let (pl, _) = sluzba_so_zaznamom(&s, 3, teplo);
        let (d, rx) = kanal();
        pl.nastav("a", d.clone(), (0..6).map(z).collect());
        pl.predcitaj("a", Druh::Plagat, (6..12).map(z).collect());
        prijmi(&rx, 6);
        cakaj_ziadosti(&s, &pl, 6);
        assert_eq!(s.najviac_naraz.load(Ordering::SeqCst), 1, "na cieli strážcu len jedno vlákno");
        assert_eq!(s.ziadosti.lock().unwrap().len(), 6, "v teple sa nepredčítava");
        // vychladla (o viac ako PREDCITANIE_POD_CIELOM pod cieľ): opäť súbežne aj predčítanie
        *teplota.lock().unwrap() = 45.0;
        pl.v.stav().teplota = None;
        s.najviac_naraz.store(0, Ordering::SeqCst);
        pl.nastav("a", d, (6..9).map(z).collect());
        pl.predcitaj("a", Druh::Plagat, (9..12).map(z).collect());
        prijmi(&rx, 3);
        cakaj_ziadosti(&s, &pl, 12);
        assert!(s.najviac_naraz.load(Ordering::SeqCst) >= 2);
        pl.skonci();
        assert!((1..=VLAKIEN).contains(&pocet_vlakien()));
    }

    /// Miestny server HTTP/1.1 (127.0.0.1) s trvalými spojeniami: `cesta → (stav, telo)`; počíta spojenia.
    fn miestny_server(obsah: HashMap<String, (u16, Vec<u8>)>) -> (u16, Arc<AtomicUsize>) {
        use std::io::{BufRead, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let spojeni = Arc::new(AtomicUsize::new(0));
        let (sp, obsah) = (Arc::clone(&spojeni), Arc::new(obsah));
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                sp.fetch_add(1, Ordering::SeqCst);
                let obsah = Arc::clone(&obsah);
                std::thread::spawn(move || {
                    let mut r = io::BufReader::new(s.try_clone().unwrap());
                    let mut s = s;
                    loop {
                        let mut prvy = String::new();
                        if r.read_line(&mut prvy).unwrap_or(0) == 0 {
                            return;
                        }
                        loop {
                            let mut riadok = String::new();
                            if r.read_line(&mut riadok).unwrap_or(0) == 0 || riadok.trim_end().is_empty() {
                                break;
                            }
                        }
                        let cesta = prvy.split_whitespace().nth(1).unwrap_or("").to_string();
                        let (stav, telo) = obsah.get(&cesta).cloned().unwrap_or((404, b"nie".to_vec()));
                        let h = format!("HTTP/1.1 {stav} X\r\nContent-Length: {}\r\n\r\n", telo.len());
                        if s.write_all(h.as_bytes()).and_then(|_| s.write_all(&telo)).is_err() {
                            return;
                        }
                    }
                });
            }
        });
        (port, spojeni)
    }

    #[test]
    fn stahovac_siete_miestny_server_casy_a_stav() {
        let obr = jpeg(300, 450, false);
        let mut obsah = HashMap::new();
        for i in 0..5 {
            obsah.insert(format!("/p{i}.jpg?sig=s"), (200, obr.clone()));
        }
        let (port, spojeni) = miestny_server(obsah);
        let a = |c: &str| format!("http://127.0.0.1:{port}{c}");
        let mut st = StahovacSiete::default();
        let b = st.stiahni(&a("/p0.jpg?sig=s"), NAJVIAC_BAJTOV, None).unwrap();
        assert_eq!(b, obr);
        let c = st.casy();
        assert_eq!((c.stav, c.bajtov, c.dns), (200, obr.len(), Duration::ZERO), "adresa IP – bez prekladu");
        assert_eq!(c.tls, Duration::ZERO, "http – bez TLS");
        assert!(c.tcp > Duration::ZERO && c.server > Duration::ZERO, "{c:?}");
        assert_eq!(st.casy(), CasySiete::default(), "po prečítaní nuly");
        // to isté spojenie (bazén) – bez TCP; 404 → chyba s kódom
        assert_eq!(st.stiahni(&a("/p1.jpg?sig=s"), NAJVIAC_BAJTOV, None).unwrap().len(), obr.len());
        assert_eq!(st.casy().tcp, Duration::ZERO, "znovu použité spojenie");
        assert_eq!(st.spojenia(), (1, 1));
        assert_eq!(st.stiahni(&a("/p1.jpg?sig=s&w=40"), NAJVIAC_BAJTOV, None), Err("HTTP"));
        assert_eq!(st.casy().stav, 404);
        // celá služba so sieťou: zmenšené (404) → po PRAH_PRVEJ len originály; riadok s rozpisom a dôvodom
        let riadky = Arc::new(Mutex::new(Vec::new()));
        let r2 = Arc::clone(&riadky);
        let pl = Plagaty::s_limitmi(
            1,
            Arc::new(|| Box::new(StahovacSiete::default()) as Box<dyn Stahovac>),
            None,
            Box::new(move |r| {
                assert!(!r.contains("127.0.0.1") && !r.contains("http"), "{r}");
                r2.lock().unwrap().push(r);
            }),
            limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG),
            Teplo::ziadne(),
        );
        let (d, rx) = kanal();
        let ziadosti = (0..5)
            .map(|i| Ziadost {
                kluc: format!("k{i}"),
                adresy: vec![a(&format!("/p{i}.jpg?sig=s&w=120")), a(&format!("/p{i}.jpg?sig=s"))],
                sirka: 100,
                povolena: None,
            })
            .collect();
        pl.nastav("s3", d, ziadosti);
        assert_eq!(prijmi(&rx, 5).len(), 5);
        let r = cakaj_riadok(&riadky, "plagáty: 5 ks");
        assert!(r.contains("zmenšené zo servera nejdú 3 (HTTP 404)"), "{r}");
        assert!(r.contains("tcp ") && r.contains("server ") && r.contains("prenos "), "{r}");
        cakaj_riadok(&riadky, "ďalej len originály");
        assert!(spojeni.load(Ordering::SeqCst) <= 3, "trvalé spojenia: {}", spojeni.load(Ordering::SeqCst));
        pl.skonci();
    }

    #[test]
    fn druh_dat_bez_obsahu() {
        assert_eq!(druh_dat(&png(4, 4)), "PNG");
        assert_eq!(druh_dat(b"GIF89a..."), "GIF");
        assert_eq!(druh_dat(b"\0\0\0\x1cftypavif\0\0"), "AVIF");
        assert_eq!(druh_dat(b"  <!DOCTYPE html>"), "text (HTML/SVG)");
        assert_eq!(druh_dat(b"{\"chyba\":1}"), "JSON");
        assert_eq!(druh_dat(b""), "prázdne");
        assert_eq!(druh_dat(b"\x01\x02"), "neznámy");
    }

    /// Meranie (H58, ručne, napr. pod `valgrind --tool=callgrind` – počet inštrukcií nezávisí od záťaže stroja):
    /// `PLAGATY_SUBOR=<obrázok> cargo test … meranie_jedneho -- --ignored` – raz [`dekoduj`] na 240 bodov.
    #[test]
    #[ignore]
    fn meranie_jedneho() {
        let Ok(f) = std::env::var("PLAGATY_SUBOR") else { return };
        let b = fs::read(f).unwrap();
        std::hint::black_box(orchidea_jadro::paralel::v_jednom_vlakne(|| dekoduj(&b, 240)));
    }

    /// Meranie (H58, ručne): `PLAGATY_MERANIE=<priečinok> cargo test … meranie_rozpisu -- --ignored --nocapture` –
    /// časti dekódovania plagátu na kartu 240 bodov (najlepší z 15 behov): JPEG so zmenšením v DCT, prevod do sRGB
    /// a body, plošné zmenšenie, kódovanie pre kartu, čítanie z karty.
    #[test]
    #[ignore]
    fn meranie_rozpisu() {
        let Ok(d) = std::env::var("PLAGATY_MERANIE") else { return };
        let mut mena: Vec<_> = fs::read_dir(&d).unwrap().flatten().map(|e| e.path()).collect();
        mena.sort();
        let najlepsi = |f: &mut dyn FnMut()| {
            (0..15)
                .map(|_| {
                    let t = Instant::now();
                    f();
                    t.elapsed().as_secs_f64() * 1000.0
                })
                .fold(f64::MAX, f64::min)
        };
        for m in mena.into_iter().filter(|m| m.extension().is_some_and(|e| e == "jpg")) {
            let b = fs::read(&m).unwrap();
            let body = dekoduj_body(&b, 240).unwrap();
            let p = dekoduj(&b, 240).unwrap();
            let karta = na_jpeg(&p).unwrap();
            let t_body_vlakna = najlepsi(&mut || {
                std::hint::black_box(dekoduj_body(&b, 240));
            });
            let t_body = orchidea_jadro::paralel::v_jednom_vlakne(|| {
                najlepsi(&mut || {
                    std::hint::black_box(dekoduj_body(&b, 240));
                })
            });
            let t_zm = najlepsi(&mut || {
                std::hint::black_box(zmensi_plosne(&body, 240));
            });
            // z dekódovania: len entropické dekódovanie (koeficienty bez IDCT)
            let t_ent = najlepsi(&mut || {
                std::hint::black_box(orchidea_formaty::jpeg::citaj_koeficienty(&b, &limity()).ok());
            });
            let t_jpeg = najlepsi(&mut || {
                std::hint::black_box(na_jpeg(&p));
            });
            let t_karta = najlepsi(&mut || {
                std::hint::black_box(dekoduj(&karta, 240));
            });
            // odtlačok dekódovaných vzoriek pri každej mierke DCT (bitová zhoda pred a po zmene dekodéra)
            let odtlacky: Vec<String> = [1, 2, 4, 8]
                .into_iter()
                .map(|m| {
                    let o = orchidea_formaty::jpeg::citaj_zmensene(&b, &limity(), m).unwrap();
                    let Vzorky::U8(v) = &o.vzorky else { return "?".into() };
                    let h = v
                        .iter()
                        .fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100_0000_01B3));
                    format!("1/{m} {h:016x}")
                })
                .collect();
            println!("{:14} {}", m.file_name().unwrap().to_string_lossy(), odtlacky.join(", "));
            println!(
                "{:14} {:4} kB → 240: dekódovanie {t_body:5.1} ms ({}×{}; z toho entropia {t_ent:5.1} ms; \
                 s vláknami na rovinu {t_body_vlakna:5.1} ms), \
                 zmenšenie {t_zm:4.1} ms, kódovanie pre kartu {t_jpeg:4.1} ms ({} kB), čítanie z karty {t_karta:4.1} ms",
                m.file_name().unwrap().to_string_lossy(),
                b.len() / 1024,
                body.w,
                body.h,
                karta.len() / 1024
            );
        }
    }
}

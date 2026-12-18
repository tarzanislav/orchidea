//! Zberač meraní si sám sťahuje nové vydania z GitHubu (vlastník 28. 11. 2026, 20:47: „súhlasím, aby sa
//! pripájal a sťahoval, ale nič neodosielal“).
//!
//! Každé [`KAZDYCH`] (2 min) sa server zberača (RPi č. 7, Linux) opýta GitHubu na vydanie `aktualizacia-klic`
//! (systém v pamäti krabičiek). **Zberač vo Windows nesťahuje nič** ([`vydania`]). Odosiela sa len
//! požiadavka HTTP GET na verejnú adresu vydania – **žiadne údaje, žiadne merania, žiadne identifikátory**.
//!
//! 1. Požiadavka bez nasledovania presmerovania: GitHub odpovie presmerovaním na úložisko súborov; adresa (bez
//!    podpísaných parametrov) obsahuje číslo súboru vydania, ktoré sa pri každom novom vydaní zmení → ak je rovnaká
//!    ako pri poslednom stiahnutí, nič sa nesťahuje (pár stoviek bajtov namiesto 20 MB).
//! 2. Inak sa stiahne `.tar.gz` (vlastné HTTPS – `orchidea_siet::tls`, overenie cez zoznam autorít Mozilla), rozbalí sa
//!    vlastným kódom (gzip podľa RFC 1952 + DEFLATE z `orchidea-formaty`, CRC-32; tar ustar/GNU), do dočasného
//!    priečinka `_aktualizacia/.nove-<balík>` a **každý súbor sa overí proti `popis.txt` (BLAKE3)** – až potom sa
//!    priečinok vymení naraz (premenovaním). Starší balík ostane ako `.predosla-<balík>` – do ďalšieho sťahovania
//!    (R270: pred zápisom nového sa uvoľní, na karte sú najviac dva balíky).
//! 3. Krabičkám sa nový balík ponúkne ako doteraz (R264); zberač pre Windows nová verzia len ohlási (R269).
//! 4. A18 (4. 12. 2026): skúšobné médiá nie sú v balíku – sú druhý súbor vydania `aktualizacia-klic`
//!    (`skusobne-media.tar`). Server ho stiahne len vtedy, keď v sklade `_aktualizacia/media/` chýba niektoré médium
//!    zo zoznamu bežného balíka (`usr/share/orchidea/media.txt`), každé overí (veľkosť, BLAKE3) a uloží podľa odtlačku
//!    ([`skontroluj_media`]). Rovnaké médiá sa tak nesťahujú pri každej verzii.
//! 5. H90 (8. 12. 2026): vydanie `aktualizacia-klic` má viac súborov (balík krabičiek, zavádzacie súbory H33, médiá
//!    A18) – **číslo sa pamätá pre každý súbor zvlášť** (kľúč `<značka>/<súbor>`, [`Vydanie::kluc`]). Do H90 bol kľúčom
//!    len názov vydania: balík krabičiek a zavádzacie súbory si číslo navzájom prepisovali, a tak sa **obidva sťahovali
//!    pri každej kontrole** (denník servera 7.–8. 12.: „nové vydanie aktualizacia-klic → a627bee“ každé ~2 min dvakrát,
//!    ~13 s od seba – 2 × ~20 MB, rozbalenie, BLAKE3 a zápis na kartu). Riadok „nové vydanie“ je len pri skutočne novom
//!    balíku; nový súbor s rovnakým obsahom (rovnaký popis a súbory na karte sedia) sa nevymieňa ([`rovnaky_balik`]).
//!    Rovnaká chyba súboru sa ohlási znova najskôr po [`PRIPOMIENKA`]; po chybe pri sťahovaní alebo overení (napr.
//!    pokazený súbor vydania) sa súbor znova sťahuje s odstupom ([`odstup`]), malá otázka na číslo ostáva každé 2 min.
//!
//! Podmienená požiadavka (`If-None-Match`) tu nepomôže: presmerovanie GitHubu (302) nemá pole `ETag` a má
//! `Cache-Control: no-cache` [F, 8. 12. 2026]; je to jedna malá požiadavka na `github.com` (nie API – limit API sa
//! nemíňa, odpoveď nemá polia `X-RateLimit-*`). Súbor sa sťahuje len pri inom čísle.

use sklenik_korene::{aktualizacia, media};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Ako často sa zberač pýta na nové vydanie (jedna malá požiadavka – súbor sa sťahuje len pri novom vydaní).
pub const KAZDYCH: Duration = Duration::from_secs(2 * 60);
/// Najväčší balík (rozbalený aj zbalený) – ochrana pamäte.
const NAJVIAC: usize = 256 * 1024 * 1024;
const REPOZITAR: &str = "https://github.com/tarzanislav/orchidea/releases/download";
/// Súbor so zapamätanými číslami stiahnutých vydaní (v `_aktualizacia`).
const STIAHNUTE: &str = ".stiahnute.txt";

/// Jedno vydanie na GitHube.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vydanie {
    pub znacka: &'static str,
    pub subor: &'static str,
    /// priečinok balíka v `_aktualizacia` (aj koreň archívu)
    pub priecinok: &'static str,
}

/// Systém v pamäti krabičiek (KLÍČ, meranie, skúšobné súbory) – PC aj server zberača.
pub const KLIC: Vydanie = Vydanie {
    znacka: "aktualizacia-klic",
    subor: "aktualizacia-klic-aarch64.tar.gz",
    priecinok: "klic-aarch64",
};
/// Zberač a Zapisovač pre Windows – stiahne ho server a zberač na PC si ho prevezme zo servera (R272).
pub const ZBERAC_WINDOWS: Vydanie = Vydanie {
    znacka: "aktualizacia-zberac",
    subor: "aktualizacia-zberac-windows.tar.gz",
    priecinok: "zberac-windows-x86_64",
};

/// H33: zavádzacie súbory Raspberry Pi (jadrá, DTB, prekrytia, config.txt, cmdline.txt, odtlačky firmvéru) – tretí
/// súbor vydania `aktualizacia-klic`. Krabička si z neho po sieti vezme len súbory svojho modelu a skúša ich
/// jednorazovým štartom firmvéru (tryboot, `sklenik/klic/src/zavadzanie.rs`).
pub const ZAVADZANIE: Vydanie = Vydanie {
    znacka: "aktualizacia-klic",
    subor: "aktualizacia-zavadzanie-aarch64.tar.gz",
    priecinok: "zavadzanie-aarch64",
};
/// H33: server sťahuje zavádzacie súbory (~25 MB pri každom vydaní) – predvolene **nie**; zapne vlákno A spolu
/// s prepínačom krabičky (`zavadzanie::ZAPNUTE_KRABICKY`) po prvej skúške s vlastníkom.
pub const ZAVADZANIE_ZAPNUTE: bool = true; // vlastník 6. 12. 16:35 – prvá skúška na 06 RPi 5

/// A18: skúšobné médiá – druhý súbor vydania `aktualizacia-klic` (tar bez kompresie – toky a zvuk sú už skomprimované).
pub const MEDIA: Vydanie = Vydanie {
    znacka: "aktualizacia-klic",
    subor: "skusobne-media.tar",
    priecinok: crate::aktualizacia::MEDIA,
};

impl Vydanie {
    fn adresa(&self) -> String {
        format!("{REPOZITAR}/{}/{}", self.znacka, self.subor)
    }

    /// H90: kľúč v `.stiahnute.txt` – značka **a súbor** (vydanie `aktualizacia-klic` má tri súbory, každý vlastné
    /// číslo).
    pub fn kluc(&self) -> String {
        format!("{}/{}", self.znacka, self.subor)
    }

    /// Meno do denníka: značka vydania; zavádzacie súbory s poznámkou (inak by mali rovnaký riadok ako balík
    /// krabičiek).
    pub fn meno(&self) -> String {
        if self.priecinok == ZAVADZANIE.priecinok {
            format!("{} (zavádzacie súbory RPi)", self.znacka)
        } else {
            self.znacka.to_string()
        }
    }
}

/// Vydania, ktoré tento zberač sťahuje: **len server zberača (Linux)** – systém krabičiek a od R272 aj zberač pre
/// Windows (PC si ho prevezme zo servera pri synchronizácii a nainštaluje sám, keď vlastník nepracuje s počítačom –
/// H25, kliknutím v okne alebo pri štarte).
/// Zberač vo Windows z GitHubu nesťahuje nič (antivírus vlastníka 28. 11. 2026; od 29. 11. má priečinok meraní
/// a zberač medzi výnimkami).
pub fn vydania() -> Vec<Vydanie> {
    if cfg!(windows) {
        Vec::new()
    } else if ZAVADZANIE_ZAPNUTE {
        vec![KLIC, ZBERAC_WINDOWS, ZAVADZANIE]
    } else {
        vec![KLIC, ZBERAC_WINDOWS]
    }
}

// ---------------------------------------------------------------- gzip a tar (vlastný kód)

/// Rozbalí gzip (RFC 1952): hlavička, DEFLATE (RFC 1951), CRC-32 a dĺžka v pätičke.
pub fn rozbal_gzip(d: &[u8]) -> Result<Vec<u8>, String> {
    if d.len() < 18 || d[0] != 0x1F || d[1] != 0x8B || d[2] != 8 {
        return Err("nie je gzip".into());
    }
    let priznaky = d[3];
    let mut i = 10;
    if priznaky & 0x04 != 0 {
        let xlen =
            u16::from_le_bytes([*d.get(i).ok_or("gzip: krátky")?, *d.get(i + 1).ok_or("gzip: krátky")?]);
        i += 2 + xlen as usize;
    }
    for bit in [0x08u8, 0x10] {
        if priznaky & bit != 0 {
            let nula =
                d.get(i..).and_then(|z| z.iter().position(|&b| b == 0)).ok_or("gzip: meno bez konca")?;
            i += nula + 1;
        }
    }
    if priznaky & 0x02 != 0 {
        i += 2;
    }
    let data = d.get(i..).ok_or("gzip: krátky")?;
    let mut von = Vec::new();
    let precitane =
        orchidea_formaty::deflate::rozbal_do(data, NAJVIAC, &mut von).map_err(|e| format!("gzip: {e}"))?;
    let peta = data.get(precitane..precitane + 8).ok_or("gzip: chýba pätička")?;
    let crc = u32::from_le_bytes([peta[0], peta[1], peta[2], peta[3]]);
    let dlzka = u32::from_le_bytes([peta[4], peta[5], peta[6], peta[7]]);
    if orchidea_formaty::kontrola::crc32(&von) != crc || von.len() as u32 != dlzka {
        return Err("gzip: nesedí CRC-32 alebo dĺžka".into());
    }
    Ok(von)
}

fn osmickove(b: &[u8]) -> Result<u64, String> {
    let t: String = b.iter().take_while(|&&c| c != 0 && c != b' ').map(|&c| c as char).collect();
    let t = t.trim_start();
    if t.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(t, 8).map_err(|_| format!("tar: zlé číslo „{t}“"))
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]).into_owned()
}

/// Súbory archívu tar (POSIX ustar, dlhé mená GNU „L“ a pax „path“): (cesta, obsah). Priečinky sa vynechajú,
/// iné typy (odkazy, zariadenia) sú chyba.
pub fn rozbal_tar(d: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut von = Vec::new();
    let mut i = 0;
    let mut dlhe: Option<String> = None;
    while i + 512 <= d.len() {
        let h = &d[i..i + 512];
        if h.iter().all(|&b| b == 0) {
            break;
        }
        let sucet: u64 =
            h.iter().enumerate().map(|(k, &b)| if (148..156).contains(&k) { 32 } else { b as u64 }).sum();
        if osmickove(&h[148..156])? != sucet {
            return Err("tar: zlý kontrolný súčet hlavičky".into());
        }
        let velkost = osmickove(&h[124..136])? as usize;
        let obsah = d.get(i + 512..i + 512 + velkost).ok_or("tar: neúplný súbor")?;
        let mut meno = text(&h[0..100]);
        let predpona = text(&h[345..500]);
        if &h[257..262] == b"ustar" && !predpona.is_empty() {
            meno = format!("{predpona}/{meno}");
        }
        if let Some(m) = dlhe.take() {
            meno = m;
        }
        match h[156] {
            b'L' => dlhe = Some(text(obsah)),
            b'x' => {
                // pax: záznamy „dĺžka kľúč=hodnota\n“
                dlhe = String::from_utf8_lossy(obsah).lines().find_map(|r| {
                    r.split_once(' ').and_then(|(_, kv)| kv.strip_prefix("path=")).map(String::from)
                });
            }
            b'g' | b'5' => {}
            b'0' | 0 => von.push((meno.trim_start_matches("./").to_string(), obsah.to_vec())),
            t => return Err(format!("tar: nepodporovaný typ „{}“ ({meno})", t as char)),
        }
        i += 512 + velkost.div_ceil(512) * 512;
    }
    Ok(von)
}

/// Bezpečná relatívna cesta (bez `..`, bez začiatku `/` alebo písmena jednotky).
fn bezpecna(c: &str) -> bool {
    !c.is_empty()
        && !c.starts_with('/')
        && !c.contains('\\')
        && !c.contains(':')
        && c.split('/').all(|k| !k.is_empty() && k != "." && k != "..")
}

/// **H328:** výsledok overenia podpisu naposledy zapísaného balíka (do riadku „nové vydanie“; `None` = neoveruje sa).
static POSLEDNY_PODPIS: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Zapíše súbory rozbaleného archívu vydania ([`rozbal_tar`]) do `ciel` (priečinok balíka) a overí každý súbor proti
/// `popis.txt` (H328: a podpis vydavateľa nad popisom, ak je zapnutý). Vráti popis.
fn zapis_a_over(
    subory: &[(String, Vec<u8>)],
    v: &Vydanie,
    ciel: &Path,
) -> Result<aktualizacia::Balik, String> {
    let predpona = format!("{}/", v.priecinok);
    let _ = std::fs::remove_dir_all(ciel);
    for (cesta, obsah) in subory {
        let Some(c) = cesta.strip_prefix(&predpona) else {
            return Err(format!("archív: súbor mimo priečinka {} ({cesta})", v.priecinok));
        };
        if !bezpecna(c) {
            return Err(format!("archív: nebezpečná cesta {cesta}"));
        }
        let p = ciel.join(c);
        if let Some(r) = p.parent() {
            std::fs::create_dir_all(r).map_err(|e| e.to_string())?;
        }
        std::fs::write(&p, obsah).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    let popis = std::fs::read_to_string(ciel.join(aktualizacia::POPIS)).map_err(|_| "archív bez popisu")?;
    // H328: podpis vydavateľa nad popisom (vypnuté, kým zberač nemá zostavený verejný kľúč – `podpis::REZIM`)
    let podpis = std::fs::read_to_string(ciel.join(crate::podpis::SUBOR)).ok();
    let o_podpise = crate::podpis::posud(
        crate::podpis::REZIM,
        crate::podpis::VEREJNE_KLUCE,
        popis.as_bytes(),
        podpis.as_deref(),
    )?;
    if let Ok(mut p) = POSLEDNY_PODPIS.lock() {
        *p = o_podpise;
    }
    let b = aktualizacia::Balik::z_textu(&popis).map_err(|e| format!("popis: {e}"))?;
    for s in &b.subory {
        let d = std::fs::read(ciel.join(&s.cesta)).map_err(|_| format!("chýba {}", s.cesta))?;
        if d.len() as u64 != s.velkost || aktualizacia::odtlacok(&d) != s.odtlacok {
            return Err(format!("{} nesedí s popisom", s.cesta));
        }
    }
    Ok(b)
}

/// H90: archív nesie ten istý balík, aký už je v `ciel` – popis je rovnaký bajt po bajte a každý súbor na karte
/// s ním sedí (veľkosť, BLAKE3). Taký balík sa nevymieňa (krabička, ktorá si ho práve sťahuje, o nič nepríde
/// a predošlý balík `.predosla-…` ostane skutočne predošlou verziou).
fn rovnaky_balik(subory: &[(String, Vec<u8>)], v: &Vydanie, ciel: &Path) -> bool {
    let cesta = format!("{}/{}", v.priecinok, aktualizacia::POPIS);
    let Some((_, novy)) = subory.iter().find(|(c, _)| *c == cesta) else { return false };
    let Ok(stary) = std::fs::read_to_string(ciel.join(aktualizacia::POPIS)) else { return false };
    if novy.as_slice() != stary.as_bytes() {
        return false;
    }
    let Ok(b) = aktualizacia::Balik::z_textu(&stary) else { return false };
    b.subory.iter().all(|s| {
        std::fs::read(s.cesta.split('/').fold(ciel.to_path_buf(), |p, k| p.join(k)))
            .is_ok_and(|d| d.len() as u64 == s.velkost && aktualizacia::odtlacok(&d) == s.odtlacok)
    })
}

/// Číslo súboru vydania z presmerovania GitHubu (adresa úložiska bez podpísaných parametrov).
pub fn cislo_vydania(location: &str) -> String {
    location.split('?').next().unwrap_or(location).to_string()
}

// ---------------------------------------------------------------- sieť

pub(crate) fn nastavenie<'a>(
    overenie: &'a orchidea_siet::x509::Overenie,
    presmerovani: usize,
) -> orchidea_siet::http::Nastavenie<'a> {
    orchidea_siet::http::Nastavenie {
        cakanie: Duration::from_secs(15),
        necinnost: Duration::from_secs(30),
        presmerovani,
        overenie: Some(overenie),
    }
}

pub(crate) fn preloz(meno: &str) -> Result<Vec<std::net::IpAddr>, orchidea_siet::http::Chyba> {
    orchidea_siet::http::preloz_systemom(meno).map_err(orchidea_siet::http::Chyba::Spojenie)
}

/// Overenie servera: zoznam autorít Mozilla a čas systému.
pub(crate) fn overenie() -> orchidea_siet::x509::Overenie {
    let teraz =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    orchidea_siet::x509::Overenie::mozilla(teraz).0
}

/// Číslo aktuálneho vydania (bez sťahovania súboru).
fn zisti_cislo(v: &Vydanie, o: &orchidea_siet::x509::Overenie) -> Result<String, String> {
    let url = orchidea_siet::http::Url::rozober(&v.adresa()).map_err(|e| e.to_string())?;
    let odp = orchidea_siet::http::ziadaj_raz(&url, &[], &mut preloz, &nastavenie(o, 0))
        .map_err(|e| e.to_string())?;
    match (odp.hlavicka.stav, odp.hlavicka.pole("location")) {
        (301 | 302 | 303 | 307 | 308, Some(kam)) => Ok(cislo_vydania(kam)),
        (404, _) => Err("vydanie zatiaľ nie je".into()),
        (s, _) => Err(format!("GitHub odpovedal {s}")),
    }
}

fn stiahni_subor(v: &Vydanie, o: &orchidea_siet::x509::Overenie) -> Result<Vec<u8>, String> {
    let mut odp = orchidea_siet::http::stiahni_s(&v.adresa(), &[], &mut preloz, nastavenie(o, 3))
        .map_err(|e| e.to_string())?;
    if odp.hlavicka.stav != 200 {
        return Err(format!("sťahovanie: stav {}", odp.hlavicka.stav));
    }
    odp.telo.cele(NAJVIAC).map_err(|e| format!("sťahovanie: {e}"))
}

/// Odkiaľ sa berú súbory vydaní – GitHub ([`GitHub`]) alebo skúšobný zdroj v testoch (bez siete).
pub trait Zdroj {
    /// Číslo súboru vydania bez sťahovania súboru ([`cislo_vydania`]).
    fn cislo(&mut self, v: &Vydanie) -> Result<String, String>;
    /// Celý súbor vydania.
    fn stiahni(&mut self, v: &Vydanie) -> Result<Vec<u8>, String>;
}

/// GitHub cez vlastné HTTPS; zoznam autorít Mozilla sa pripraví až pri prvej požiadavke kola.
#[derive(Default)]
pub struct GitHub(Option<orchidea_siet::x509::Overenie>);

impl GitHub {
    fn overenie(&mut self) -> &orchidea_siet::x509::Overenie {
        self.0.get_or_insert_with(overenie)
    }
}

impl Zdroj for GitHub {
    fn cislo(&mut self, v: &Vydanie) -> Result<String, String> {
        zisti_cislo(v, self.overenie())
    }
    fn stiahni(&mut self, v: &Vydanie) -> Result<Vec<u8>, String> {
        stiahni_subor(v, self.overenie())
    }
}

/// Zapamätané čísla stiahnutých súborov vydaní: riadky `<značka>/<súbor> <číslo>` (do H90 `<značka> <číslo>`).
fn nacitaj_stiahnute(akt: &Path) -> Vec<(String, String)> {
    std::fs::read_to_string(akt.join(STIAHNUTE))
        .unwrap_or_default()
        .lines()
        .filter_map(|r| r.split_once(' ').map(|(a, b)| (a.to_string(), b.to_string())))
        .collect()
}

fn uloz_stiahnute(akt: &Path, zoznam: &[(String, String)]) {
    let t: String = zoznam.iter().map(|(a, b)| format!("{a} {b}\n")).collect();
    let _ = std::fs::write(akt.join(STIAHNUTE), t);
}

/// Je číslo `cislo` súboru vydania `v` už stiahnuté? Platí aj zápis spred H90 (kľúč len značka): číslo súboru je na
/// GitHube jedinečné, takže zhoda čísla patrí práve tomuto súboru – po prechode sa tak nič nesťahuje znova.
fn uz_stiahnute(zoznam: &[(String, String)], v: &Vydanie, cislo: &str) -> bool {
    zoznam.iter().any(|(z, c)| c == cislo && (*z == v.kluc() || z == v.znacka))
}

/// Zapamätá číslo súboru `v` pod vlastným kľúčom; zápis spred H90 s tým istým číslom (patril tomuto súboru) zmizne.
/// Vráti, či sa zoznam zmenil.
fn zapamataj(zoznam: &mut Vec<(String, String)>, v: &Vydanie, cislo: &str) -> bool {
    let k = v.kluc();
    let stary = |(z, c): &(String, String)| z == v.znacka && c == cislo;
    if zoznam.iter().any(|(z, c)| *z == k && c == cislo) && !zoznam.iter().any(stary) {
        return false;
    }
    zoznam.retain(|(z, c)| *z != k && !(z == v.znacka && c == cislo));
    zoznam.push((k, cislo.to_string()));
    true
}

/// Jedna kontrola súboru vydania: `Ok(Some(verzia))` = nový balík stiahnutý a pripravený, `Ok(None)` = nič nové.
/// Súbor sa sťahuje len pri inom čísle súboru ako pri poslednom stiahnutí **tohto súboru** (H90).
pub fn skontroluj(v: &Vydanie, koren: &Path, zdroj: &mut dyn Zdroj) -> Result<Option<String>, String> {
    let akt = koren.join(crate::aktualizacia::PRIECINOK);
    std::fs::create_dir_all(&akt).map_err(|e| e.to_string())?;
    let cislo = zdroj.cislo(v)?;
    let mut zoznam = nacitaj_stiahnute(&akt);
    let ciel = akt.join(v.priecinok);
    let ma_balik = ciel.join(aktualizacia::POPIS).exists();
    if ma_balik && uz_stiahnute(&zoznam, v, &cislo) {
        if zapamataj(&mut zoznam, v, &cislo) {
            uloz_stiahnute(&akt, &zoznam);
        }
        return Ok(None);
    }
    let tar = rozbal_gzip(&zdroj.stiahni(v)?)?;
    let subory = rozbal_tar(&tar)?;
    drop(tar);
    // H90: nové číslo, no ten istý balík (napr. CI nahralo súbor znova) – nič sa nevymieňa ani neohlasuje
    if ma_balik && rovnaky_balik(&subory, v, &ciel) {
        zapamataj(&mut zoznam, v, &cislo);
        uloz_stiahnute(&akt, &zoznam);
        return Ok(None);
    }
    let nove: PathBuf = akt.join(format!(".nove-{}", v.priecinok));
    // R270: miesto na karte servera – oddiel FAT má 256 MiB, nové karty od A19 1 GiB (29. 11. 2026 od 08:01
    // „No space left on device“ pri treťom balíku). Starší balík (.predosla-…) je len záloha výmeny, uvoľní sa ešte
    // pred zápisom nového: na karte sú tak najviac dva balíky naraz (bežný a nový), nikdy tri. Nedokončený nový
    // z prerušeného pokusu tiež preč.
    let predosla = akt.join(format!(".predosla-{}", v.priecinok));
    if ciel.exists() {
        let _ = std::fs::remove_dir_all(&predosla);
    }
    let _ = std::fs::remove_dir_all(&nove);
    let b = match zapis_a_over(&subory, v, &nove) {
        Ok(b) => b,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&nove);
            return Err(e);
        }
    };
    // výmena naraz: starý balík → .predosla-…, nový na jeho miesto
    if ciel.exists() {
        let _ = std::fs::remove_dir_all(&predosla);
        std::fs::rename(&ciel, &predosla).map_err(|e| format!("výmena balíka: {e}"))?;
    }
    if let Err(e) = std::fs::rename(&nove, &ciel) {
        let _ = std::fs::rename(&predosla, &ciel);
        return Err(format!("výmena balíka: {e}"));
    }
    zapamataj(&mut zoznam, v, &cislo);
    uloz_stiahnute(&akt, &zoznam);
    zapis_verziu(koren, &b.verzia, b.cas, &b.druh);
    Ok(Some(b.verzia))
}

// ---------------------------------------------------------------- A18: skúšobné médiá

/// Zoznam médií balíka v priečinku balíka `d` (`None` – balík bez zoznamu: starší, médiá sú v ňom).
fn zoznam_medii(d: &Path) -> Option<media::Zoznam> {
    let t = std::fs::read_to_string(media::ZOZNAM.split('/').fold(d.to_path_buf(), |p, k| p.join(k))).ok()?;
    media::Zoznam::z_textu(&t).ok()
}

/// Kľúč súboru médií v `.stiahnute.txt` (značka vydania je rovnaká ako pri balíku krabičiek).
fn kluc_medii() -> String {
    MEDIA.kluc()
}

/// Zo súborov archívu médií uloží do skladu `sklad` tie, ktoré sú v zozname a v sklade ešte nie sú – každý overený
/// veľkosťou aj BLAKE3 (súbor, ktorý nesedí, sa neuloží). Vráti (uložené súbory, bajty).
pub fn uloz_media_z_taru(tar: &[u8], zoznam: &media::Zoznam, sklad: &Path) -> Result<(usize, u64), String> {
    let subory = rozbal_tar(tar)?;
    let (mut n, mut b) = (0usize, 0u64);
    for s in &zoznam.subory {
        if media::v_sklade(sklad, s) {
            continue;
        }
        let Some((_, data)) = subory.iter().find(|(c, _)| *c == s.cesta) else { continue };
        if data.len() as u64 != s.velkost || aktualizacia::odtlacok(data) != s.odtlacok {
            continue;
        }
        media::uloz(sklad, s, data, &|_| {}).map_err(|e| e.to_string())?;
        n += 1;
        b += s.velkost;
    }
    Ok((n, b))
}

/// Médiá, ktoré sklad servera drží: zoznam bežného balíka krabičiek a predošlého (krabička, ktorá ešte beží na
/// predošlej verzii, si ich môže stiahnuť).
fn ponechat_media(akt: &Path) -> Vec<[u8; 32]> {
    let mut v = Vec::new();
    for d in [akt.join(KLIC.priecinok), akt.join(format!(".predosla-{}", KLIC.priecinok))] {
        if let Some(z) = zoznam_medii(&d) {
            v.extend(z.odtlacky());
        }
    }
    v
}

/// A18: zaistí, že sklad médií servera (`_aktualizacia/media/`) má všetky médiá zoznamu bežného balíka krabičiek.
/// Chýbajúce stiahne z vydania – súbor vydania sa sťahuje raz pre každé jeho číslo (keď nesedí, neskúša sa dookola).
/// Po úplnej sade zmaže médiá, ktoré nepotrebuje bežný ani predošlý balík. `Ok(Some(popis))` = uložené nové médiá.
pub fn skontroluj_media(koren: &Path, zdroj: &mut dyn Zdroj) -> Result<Option<String>, String> {
    let akt = koren.join(crate::aktualizacia::PRIECINOK);
    let Some(zoznam) = zoznam_medii(&akt.join(KLIC.priecinok)) else { return Ok(None) };
    let sklad = akt.join(crate::aktualizacia::MEDIA);
    let chyba = |sklad: &Path| zoznam.subory.iter().filter(|s| !media::v_sklade(sklad, s)).count();
    if chyba(&sklad) == 0 {
        media::uprac(&sklad, &ponechat_media(&akt));
        return Ok(None);
    }
    let cislo = zdroj.cislo(&MEDIA)?;
    let mut zoznam_stiahnutych = nacitaj_stiahnute(&akt);
    if zoznam_stiahnutych.iter().any(|(z, c)| *z == kluc_medii() && *c == cislo) {
        return Err(format!(
            "vo vydaní {} chýba {} médií zo zoznamu balíka – počkám na ďalšie vydanie",
            MEDIA.subor,
            chyba(&sklad)
        ));
    }
    let tar = zdroj.stiahni(&MEDIA)?;
    let (n, b) = uloz_media_z_taru(&tar, &zoznam, &sklad)?;
    zoznam_stiahnutych.retain(|(z, _)| *z != kluc_medii());
    zoznam_stiahnutych.push((kluc_medii(), cislo));
    uloz_stiahnute(&akt, &zoznam_stiahnutych);
    let zvysok = chyba(&sklad);
    if zvysok > 0 {
        return Err(format!("{n} médií uložených, {zvysok} vo vydaní chýba alebo nesedí so zoznamom balíka"));
    }
    media::uprac(&sklad, &ponechat_media(&akt));
    Ok(Some(format!("{n} súborov ({:.1} MB)", b as f64 / 1_048_576.0)))
}

/// R275: zoznam verzií pre človeka (`_verzie.txt` v priečinku meraní – synchronizuje sa na PC): krátky odtlačok,
/// čas zostavenia (s od 1970) a druh balíka. Okno zberača z neho ukáže verziu ako dátum a čas zostavenia
/// („29. 11. 16:42“) – vlastník 29. 11. 2026, 17:29. Každá verzia raz.
pub const VERZIE: &str = "_verzie.txt";

pub fn zapis_verziu(koren: &Path, verzia: &str, cas: u64, druh: &str) {
    let p = koren.join(VERZIE);
    let text = std::fs::read_to_string(&p).unwrap_or_default();
    if text.lines().any(|r| r.split(" | ").next() == Some(verzia)) {
        return;
    }
    let mut novy = if text.is_empty() {
        "# ORCHIDEA – verzie (R275): odtlačok | čas zostavenia (s od 1970, UTC) | druh balíka\r\n".to_string()
    } else {
        text
    };
    if !novy.ends_with('\n') {
        novy += "\r\n";
    }
    novy += &format!("{verzia} | {cas} | {druh}\r\n");
    let _ = std::fs::write(&p, novy);
}

/// H90: rovnaká chyba toho istého súboru vydania sa do denníka napíše znova najskôr po tomto čase.
pub const PRIPOMIENKA: Duration = Duration::from_secs(6 * 3600);
/// H90: najdlhší odstup pokusov po chybách toho istého súboru vydania.
const NAJDLHSI_ODSTUP: Duration = Duration::from_secs(30 * 60);

/// H90: po `n` chybách pri sťahovaní alebo overení súboru vydania za sebou sa ďalší pokus robí najskôr po 2, 4, 8, 16,
/// 30 min – pokazený súbor vydania sa tak nesťahuje (~20 MB, rozbalenie, BLAKE3) každé 2 min.
pub fn odstup(n: u32) -> Duration {
    KAZDYCH.saturating_mul(1 << n.clamp(1, 5).saturating_sub(1)).min(NAJDLHSI_ODSTUP)
}

/// Stav stálej kontroly medzi kolami (len v pamäti; kľúč = [`Vydanie::kluc`]).
#[derive(Debug, Default)]
pub struct Stav {
    /// posledná ohlásená chyba súboru vydania a kedy sa ohlásila
    hlasene: HashMap<String, (String, Instant)>,
    /// chyby pri sťahovaní alebo overení súboru vydania za sebou a čas poslednej – ďalší pokus až po [`odstup`]
    chyby: HashMap<String, (u32, Instant)>,
}

impl Stav {
    /// Smie sa súbor vydania skúsiť v čase `teraz`?
    fn smie(&self, kluc: &str, teraz: Instant) -> bool {
        self.chyby.get(kluc).is_none_or(|&(n, kedy)| teraz.saturating_duration_since(kedy) >= odstup(n))
    }

    /// Chyba pokusu (`stiahol` – chyba prišla až pri sťahovaní alebo overení súboru → odstup ďalšieho pokusu). Vráti
    /// riadok do denníka (rovnaká chyba len raz za [`PRIPOMIENKA`]).
    fn chyba(&mut self, kluc: &str, text: String, stiahol: bool, teraz: Instant) -> Option<String> {
        if stiahol {
            let n = self.chyby.get(kluc).map_or(0, |c| c.0);
            self.chyby.insert(kluc.to_string(), (n.saturating_add(1), teraz));
        }
        if let Some((t, kedy)) = self.hlasene.get(kluc)
            && *t == text
            && teraz.saturating_duration_since(*kedy) < PRIPOMIENKA
        {
            return None;
        }
        self.hlasene.insert(kluc.to_string(), (text.clone(), teraz));
        Some(text)
    }

    /// Úspešný pokus: odstup sa ruší; po novom stiahnutí sa zabudne aj ohlásená chyba (nová sa ohlási hneď).
    fn uspech(&mut self, kluc: &str, nove: bool) {
        self.chyby.remove(kluc);
        if nove {
            self.hlasene.remove(kluc);
        }
    }
}

/// Zdroj, ktorý si pamätá, či sa v pokuse sťahoval súbor (odstup [`odstup`] je len po drahom pokuse).
struct Sledovany<'a> {
    zdroj: &'a mut dyn Zdroj,
    stiahol: bool,
}

impl Zdroj for Sledovany<'_> {
    fn cislo(&mut self, v: &Vydanie) -> Result<String, String> {
        self.zdroj.cislo(v)
    }
    fn stiahni(&mut self, v: &Vydanie) -> Result<Vec<u8>, String> {
        self.stiahol = true;
        self.zdroj.stiahni(v)
    }
}

/// Jedno kolo kontroly vydaní `vydania` (a pri balíku krabičiek aj skúšobných médií A18). Vráti riadky do denníka:
/// „nové vydanie“ len pri skutočne novom balíku, chybu raz (H90).
pub fn kolo(
    vydania: &[Vydanie],
    koren: &Path,
    zdroj: &mut dyn Zdroj,
    stav: &mut Stav,
    teraz: Instant,
) -> Vec<String> {
    let mut riadky = Vec::new();
    for v in vydania {
        let kluc = v.kluc();
        if !stav.smie(&kluc, teraz) {
            continue;
        }
        let mut s = Sledovany { zdroj: &mut *zdroj, stiahol: false };
        match skontroluj(v, koren, &mut s) {
            Ok(Some(verzia)) => {
                stav.uspech(&kluc, true);
                if *v == KLIC {
                    // nový balík krabičiek môže mať nový zoznam médií – skúsiť hneď
                    stav.chyby.remove(&MEDIA.kluc());
                }
                riadky.push(format!(
                    "GitHub: nové vydanie {} → {verzia} stiahnuté a overené – {}",
                    v.meno(),
                    if v.priecinok.starts_with("zberac") {
                        "zberač na PC si ho prevezme (inštalácia sama alebo kliknutím v okne, R272)"
                    } else {
                        "ponúkam krabičkám"
                    }
                ));
                // H328: výsledok overenia podpisu vydavateľa (len keď je podpis zapnutý)
                if let Some(p) = POSLEDNY_PODPIS.lock().ok().and_then(|mut p| p.take()) {
                    riadky.push(format!("GitHub: vydanie {} → {verzia}: {p}", v.meno()));
                }
            }
            Ok(None) => stav.uspech(&kluc, false),
            Err(e) => {
                let stiahol = s.stiahol;
                riadky.extend(stav.chyba(&kluc, format!("{}: GitHub – {e}", v.meno()), stiahol, teraz));
            }
        }
    }
    // A18: skúšobné médiá k balíku krabičiek (len kde sa sťahuje balík krabičiek – server zberača)
    let kluc = MEDIA.kluc();
    if vydania.contains(&KLIC) && stav.smie(&kluc, teraz) {
        let mut s = Sledovany { zdroj, stiahol: false };
        match skontroluj_media(koren, &mut s) {
            Ok(Some(t)) => {
                stav.uspech(&kluc, true);
                riadky.push(format!(
                    "GitHub: skúšobné médiá (A18) – {t} stiahnutých a overených, krabičky si ich vezmú"
                ));
            }
            Ok(None) => stav.uspech(&kluc, false),
            Err(e) => {
                let stiahol = s.stiahol;
                riadky.extend(stav.chyba(&kluc, format!("{}: GitHub – {e}", MEDIA.subor), stiahol, teraz));
            }
        }
    }
    riadky
}

/// Stála kontrola vo vlastnom vlákne: prvá po 30 s, potom každých [`KAZDYCH`] ([`kolo`]).
pub fn spusti(koren: PathBuf, hlas: std::sync::Arc<dyn Fn(&str) + Send + Sync>) {
    let _ = std::thread::Builder::new().name("stahovanie".into()).spawn(move || {
        let mut stav = Stav::default();
        std::thread::sleep(Duration::from_secs(30));
        loop {
            for t in kolo(&vydania(), &koren, &mut GitHub::default(), &mut stav, Instant::now()) {
                hlas(&t);
            }
            std::thread::sleep(KAZDYCH);
        }
    });
}

#[cfg(test)]
mod skusky {

    #[test]
    fn r275_zoznam_verzii_kazda_raz() {
        let d =
            if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() }
                .join(format!(
                    "orchidea-r275-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |t| t.as_nanos())
                ));
        std::fs::create_dir_all(&d).unwrap();
        super::zapis_verziu(&d, "2bd901c", 1_795_962_671, "klic");
        super::zapis_verziu(&d, "2bd901c", 1_795_962_671, "zberac");
        super::zapis_verziu(&d, "7a74fa5", 1_795_966_000, "zberac");
        let t = std::fs::read_to_string(d.join(super::VERZIE)).unwrap();
        assert!(t.starts_with("# ORCHIDEA"));
        assert_eq!(
            t.lines().filter(|r| !r.starts_with('#')).collect::<Vec<_>>(),
            ["2bd901c | 1795962671 | klic", "7a74fa5 | 1795966000 | zberac"]
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    use super::*;

    fn rozbal_a_over(tar: &[u8], v: &Vydanie, ciel: &Path) -> Result<aktualizacia::Balik, String> {
        zapis_a_over(&rozbal_tar(tar)?, v, ciel)
    }

    /// Archív tar s jedným súborom (hlavička ustar so správnym súčtom).
    fn tar(subory: &[(&str, &[u8])]) -> Vec<u8> {
        let mut v = Vec::new();
        for (meno, obsah) in subory {
            let mut h = [0u8; 512];
            h[..meno.len()].copy_from_slice(meno.as_bytes());
            h[100..107].copy_from_slice(b"0000644");
            h[124..135].copy_from_slice(format!("{:011o}", obsah.len()).as_bytes());
            h[156] = b'0';
            h[257..263].copy_from_slice(b"ustar\0");
            h[263..265].copy_from_slice(b"00");
            h[148..156].fill(b' ');
            let s: u32 = h.iter().map(|&b| b as u32).sum();
            h[148..155].copy_from_slice(format!("{s:06o}\0").as_bytes());
            v.extend_from_slice(&h);
            v.extend_from_slice(obsah);
            v.resize(v.len().div_ceil(512) * 512, 0);
        }
        v.extend_from_slice(&[0u8; 1024]);
        v
    }

    /// gzip s uloženým (nekomprimovaným) blokom DEFLATE – na skúšku hlavičky a pätičky.
    fn gzip(d: &[u8]) -> Vec<u8> {
        let mut v = vec![0x1F, 0x8B, 8, 0x08, 0, 0, 0, 0, 0, 3];
        v.extend_from_slice(b"a.tar\0");
        for (k, kus) in d.chunks(65535).enumerate() {
            let posledny = (k + 1) * 65535 >= d.len();
            v.push(posledny as u8);
            v.extend_from_slice(&(kus.len() as u16).to_le_bytes());
            v.extend_from_slice(&(!(kus.len() as u16)).to_le_bytes());
            v.extend_from_slice(kus);
        }
        v.extend_from_slice(&orchidea_formaty::kontrola::crc32(d).to_le_bytes());
        v.extend_from_slice(&(d.len() as u32).to_le_bytes());
        v
    }

    fn docasny(meno: &str) -> PathBuf {
        let zaklad = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        zaklad.join(format!("orchidea-stahovanie-{meno}-{n}"))
    }

    #[test]
    fn gzip_a_tar_vlastnym_kodom() {
        let t = tar(&[("klic-aarch64/init", b"INIT"), ("klic-aarch64/zvuk/a.zvuk", &[7u8; 700])]);
        let g = gzip(&t);
        assert_eq!(rozbal_gzip(&g).unwrap(), t);
        let mut zly = g.clone();
        let n = zly.len();
        zly[n - 5] ^= 1;
        assert!(rozbal_gzip(&zly).is_err(), "zlá dĺžka v pätičke");
        let s = rozbal_tar(&t).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].0.as_str(), s[0].1.as_slice()), ("klic-aarch64/init", &b"INIT"[..]));
        assert_eq!(s[1].1.len(), 700);
        let mut zly = t.clone();
        zly[0] = b'X';
        assert!(rozbal_tar(&zly).unwrap_err().contains("súčet"));
    }

    #[test]
    fn rozbalenie_overi_kazdy_subor_proti_popisu() {
        let d = docasny("over");
        let zdroj = d.join("zdroj").join("klic-aarch64");
        std::fs::create_dir_all(&zdroj).unwrap();
        std::fs::write(zdroj.join("init"), b"INIT").unwrap();
        aktualizacia::zbal_priecinok(&zdroj, "klic", "aarch64", "1234567", 5).unwrap();
        let popis = std::fs::read(zdroj.join("popis.txt")).unwrap();
        let ok = tar(&[("klic-aarch64/init", b"INIT"), ("klic-aarch64/popis.txt", &popis)]);
        let b = rozbal_a_over(&ok, &KLIC, &d.join("ciel")).unwrap();
        assert_eq!(b.verzia, "1234567");
        let zly = tar(&[("klic-aarch64/init", b"INIX"), ("klic-aarch64/popis.txt", &popis)]);
        assert!(rozbal_a_over(&zly, &KLIC, &d.join("ciel2")).unwrap_err().contains("nesedí"));
        let mimo = tar(&[("klic-aarch64/../x", b"X")]);
        assert!(rozbal_a_over(&mimo, &KLIC, &d.join("ciel3")).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// H33: zavádzacie súbory RPi – predvolene sa nesťahujú; archív s priečinkom prekrytí sa rozbalí a overí a zberač
    /// z neho pošle súbor balíka `zavadzanie`-`aarch64` (rovnaká cesta ako R264).
    #[test]
    fn h33_zavadzanie_z_vydania() {
        assert_eq!(vydania().contains(&ZAVADZANIE), ZAVADZANIE_ZAPNUTE && !cfg!(windows));
        let d = docasny("zavadzanie");
        let zdroj = d.join("zdroj").join("zavadzanie-aarch64");
        std::fs::create_dir_all(zdroj.join("overlays")).unwrap();
        std::fs::write(zdroj.join("kernel8.img"), b"JADRO").unwrap();
        std::fs::write(zdroj.join("overlays").join("disable-bt.dtbo"), b"BT").unwrap();
        aktualizacia::zbal_priecinok(&zdroj, "zavadzanie", "aarch64", "1234567", 5).unwrap();
        let popis = std::fs::read(zdroj.join("popis.txt")).unwrap();
        let t = tar(&[
            ("zavadzanie-aarch64/kernel8.img", b"JADRO"),
            ("zavadzanie-aarch64/overlays/disable-bt.dtbo", b"BT"),
            ("zavadzanie-aarch64/popis.txt", &popis),
        ]);
        let merania = d.join("merania");
        let ciel = merania.join(crate::aktualizacia::PRIECINOK).join(ZAVADZANIE.priecinok);
        let b = rozbal_a_over(&t, &ZAVADZANIE, &ciel).unwrap();
        assert_eq!((b.druh.as_str(), b.subory.len()), ("zavadzanie", 2));
        let p = crate::aktualizacia::Ponuky::novy(&merania);
        assert_eq!(
            p.kus("zavadzanie", "aarch64", "1234567", "overlays/disable-bt.dtbo", 0, 100).unwrap(),
            b"BT"
        );
        assert!(p.popis("zavadzanie", "aarch64", "1234567").is_ok());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A18: zo súboru médií sa uložia len médiá zoznamu, ktoré sedia (veľkosť, BLAKE3) a v sklade ešte nie sú;
    /// skontroluj_media bez zoznamu v balíku (starší balík) nerobí nič a nič nesťahuje.
    #[test]
    fn a18_media_z_vydania_podla_zoznamu() {
        let d = docasny("media");
        let sklad = d.join("_aktualizacia").join(crate::aktualizacia::MEDIA);
        let sub = |c: &str, data: &[u8]| aktualizacia::Subor {
            cesta: c.into(),
            velkost: data.len() as u64,
            odtlacok: aktualizacia::odtlacok(data),
        };
        let zoznam = media::Zoznam {
            subory: vec![
                sub("hevc/film1080.hevc", b"HEVC-1080"),
                sub("zvuk/ODTLACKY.TXT", b"hudba 00"),
                sub("film/film_a6.mkv", b"FILM"),
            ],
        };
        let t = tar(&[
            ("hevc/film1080.hevc", b"HEVC-1080"),
            ("./zvuk/ODTLACKY.TXT", b"hudba 00"),
            ("film/film_a6.mkv", b"FILX"),
            ("navyse/subor", b"X"),
        ]);
        assert_eq!(uloz_media_z_taru(&t, &zoznam, &sklad).unwrap(), (2, 17));
        assert!(media::v_sklade(&sklad, &zoznam.subory[0]) && media::v_sklade(&sklad, &zoznam.subory[1]));
        assert!(!media::v_sklade(&sklad, &zoznam.subory[2]), "nesedí s odtlačkom – neuloží sa");
        assert_eq!(uloz_media_z_taru(&t, &zoznam, &sklad).unwrap(), (0, 0), "už sú v sklade");
        // balík bez zoznamu médií (starší) – nič, bez siete
        let mut z = Skusobny::default();
        assert_eq!(skontroluj_media(&d, &mut z).unwrap(), None);
        assert!(z.otazky.is_empty() && z.stiahnutia.is_empty(), "bez siete");
        // ponechané médiá: bežný aj predošlý balík
        let akt = d.join("_aktualizacia");
        for (p, z) in
            [(KLIC.priecinok.to_string(), &zoznam), (format!(".predosla-{}", KLIC.priecinok), &zoznam)]
        {
            let c = media::ZOZNAM.split('/').fold(akt.join(&p), |x, k| x.join(k));
            std::fs::create_dir_all(c.parent().unwrap()).unwrap();
            std::fs::write(&c, z.do_textu()).unwrap();
        }
        assert_eq!(ponechat_media(&akt).len(), 6);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A18 v CI: skutočný súbor vydania `skusobne-media.tar` (GNU tar) a zoznam `media.txt` z balíka – vlastný kód
    /// servera (tar, BLAKE3) z neho uloží každé médium zoznamu. Spúšťa krok balíka v `sklenik.yml`.
    #[test]
    #[ignore = "potrebuje súbor vydania z CI (SKLENIK_MEDIA_TAR, SKLENIK_MEDIA_ZOZNAM)"]
    fn a18_subor_vydania() {
        let (Some(t), Some(z)) =
            (std::env::var_os("SKLENIK_MEDIA_TAR"), std::env::var_os("SKLENIK_MEDIA_ZOZNAM"))
        else {
            panic!("chýba SKLENIK_MEDIA_TAR alebo SKLENIK_MEDIA_ZOZNAM");
        };
        let zoznam = media::Zoznam::z_textu(&std::fs::read_to_string(z).unwrap()).unwrap();
        let d = docasny("vydanie-media");
        let sklad = d.join(crate::aktualizacia::MEDIA);
        let (n, b) = uloz_media_z_taru(&std::fs::read(t).unwrap(), &zoznam, &sklad).unwrap();
        assert_eq!(n, zoznam.odtlacky().len(), "každé médium zoznamu je v súbore vydania");
        assert!(zoznam.subory.iter().all(|s| media::v_sklade(&sklad, s)));
        println!("A18: súbor vydania – {n} médií, {b} B, všetky sedia so zoznamom (veľkosť, BLAKE3)");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn cislo_vydania_bez_podpisu() {
        assert_eq!(
            cislo_vydania(
                "https://release-assets.githubusercontent.com/github-production-release-asset/1/77?sp=r&sig=x"
            ),
            "https://release-assets.githubusercontent.com/github-production-release-asset/1/77"
        );
        assert!(bezpecna("zvuk/a.zvuk") && !bezpecna("../a") && !bezpecna("/a") && !bezpecna("a//b"));
    }

    /// Skutočné vydanie z GitHubu (sieť) – spúšťa sa ručne: `cargo test -p sklenik-zberac -- --ignored`.
    #[test]
    #[ignore = "potrebuje internet"]
    fn skutocne_vydanie_z_githubu() {
        let d = docasny("github");
        // skúška v CI sťahuje obe vydania aj vo Windows (vlastné HTTPS, BCryptGenRandom) – na PC vlastníka nie
        for v in [KLIC, ZBERAC_WINDOWS] {
            let t = std::time::Instant::now();
            match skontroluj(&v, &d, &mut GitHub::default()) {
                // vydanie sa práve vymieňa (CI ho zmazalo a vytvára nové) – nie je to chyba sťahovania
                Err(e) if e.contains("zatiaľ nie je") => {
                    println!("{}: {e}", v.znacka);
                    continue;
                }
                r => {
                    let verzia = r.unwrap().expect("prvé stiahnutie");
                    assert_eq!(verzia.len(), 7);
                    println!(
                        "{}: {verzia} stiahnuté a overené za {:.1} s",
                        v.znacka,
                        t.elapsed().as_secs_f64()
                    );
                }
            }
            assert_eq!(
                skontroluj(&v, &d, &mut GitHub::default()).unwrap(),
                None,
                "druhá kontrola nič nesťahuje"
            );
            assert!(
                d.join(crate::aktualizacia::PRIECINOK).join(v.priecinok).join(aktualizacia::POPIS).exists()
            );
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// H90: skúšobný zdroj vydaní bez siete – súbor vydania → (číslo, obsah); počíta otázky a sťahovania.
    #[derive(Default)]
    struct Skusobny {
        subory: HashMap<&'static str, (String, Vec<u8>)>,
        /// súbor, pri ktorom zdroj hlási výpadok siete
        chyba: Option<&'static str>,
        otazky: HashMap<&'static str, usize>,
        stiahnutia: HashMap<&'static str, usize>,
    }

    impl Zdroj for Skusobny {
        fn cislo(&mut self, v: &Vydanie) -> Result<String, String> {
            *self.otazky.entry(v.subor).or_default() += 1;
            if self.chyba == Some(v.subor) {
                return Err("spojenie: sieť je nedostupná".into());
            }
            self.subory.get(v.subor).map(|s| s.0.clone()).ok_or_else(|| "vydanie zatiaľ nie je".into())
        }
        fn stiahni(&mut self, v: &Vydanie) -> Result<Vec<u8>, String> {
            *self.stiahnutia.entry(v.subor).or_default() += 1;
            self.subory.get(v.subor).map(|s| s.1.clone()).ok_or_else(|| "sťahovanie: stav 404".into())
        }
    }

    impl Skusobny {
        fn daj(&mut self, v: &Vydanie, cislo: &str, obsah: Vec<u8>) {
            self.subory.insert(v.subor, (format!("https://assets.example/vydanie/{cislo}"), obsah));
        }
        fn stiahnute(&self, v: &Vydanie) -> usize {
            self.stiahnutia.get(v.subor).copied().unwrap_or(0)
        }
        fn otazky(&self, v: &Vydanie) -> usize {
            self.otazky.get(v.subor).copied().unwrap_or(0)
        }
    }

    /// Súbor vydania (gzip s tar) s balíkom `v` verzie `verzia`: súbory `subory` a `popis.txt`.
    fn subor_vydania(d: &Path, v: &Vydanie, verzia: &str, cas: u64, subory: &[(&str, &[u8])]) -> Vec<u8> {
        let zdroj = d.join(format!("zdroj-{verzia}-{}", v.priecinok));
        let _ = std::fs::remove_dir_all(&zdroj);
        for (c, obsah) in subory {
            let p = c.split('/').fold(zdroj.clone(), |p, k| p.join(k));
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, obsah).unwrap();
        }
        let (druh, arch) = v.priecinok.split_once('-').unwrap();
        aktualizacia::zbal_priecinok(&zdroj, druh, arch, verzia, cas).unwrap();
        let popis = std::fs::read(zdroj.join(aktualizacia::POPIS)).unwrap();
        let mena: Vec<String> = subory
            .iter()
            .map(|(c, _)| c.to_string())
            .chain([aktualizacia::POPIS.to_string()])
            .map(|c| format!("{}/{c}", v.priecinok))
            .collect();
        let obsahy = subory.iter().map(|(_, o)| *o).chain([popis.as_slice()]);
        let pary: Vec<(&str, &[u8])> = mena.iter().map(String::as_str).zip(obsahy).collect();
        gzip(&tar(&pary))
    }

    /// Verzia balíka `priecinok` v `_aktualizacia` servera (z popisu).
    fn verzia_v(merania: &Path, priecinok: &str) -> String {
        let p = merania.join(crate::aktualizacia::PRIECINOK).join(priecinok).join(aktualizacia::POPIS);
        aktualizacia::Balik::z_textu(&std::fs::read_to_string(p).unwrap()).unwrap().verzia
    }

    fn s_textom<'a>(riadky: &'a [String], t: &str) -> Vec<&'a String> {
        riadky.iter().filter(|r| r.contains(t)).collect()
    }

    /// H90 (denník servera 8. 12.: „nové vydanie aktualizacia-klic → a627bee“ každé ~2 min dvakrát): vydanie
    /// `aktualizacia-klic` s tromi súbormi (balík krabičiek, zavádzacie súbory, médiá) a `aktualizacia-zberac`.
    /// Druhá a ďalšia kontrola toho istého vydania nič nesťahuje a nič nepíše; nový commit → každý balík raz „nové
    /// vydanie“; nový súbor s rovnakým obsahom sa stiahne raz, no nevymieňa sa a neohlasuje.
    #[test]
    fn h90_rovnake_vydanie_sa_nestahuje_znova() {
        let d = docasny("h90");
        let merania = d.join("merania");
        let film: &[u8] = b"HEVC-1080";
        let zoznam = media::Zoznam {
            subory: vec![aktualizacia::Subor {
                cesta: "hevc/film1080.hevc".into(),
                velkost: film.len() as u64,
                odtlacok: aktualizacia::odtlacok(film),
            }],
        };
        let zoznam_text = zoznam.do_textu();
        let klic = |verzia: &str, cas: u64| {
            subor_vydania(
                &d,
                &KLIC,
                verzia,
                cas,
                &[("init", b"INIT"), (media::ZOZNAM, zoznam_text.as_bytes())],
            )
        };
        let zavadzanie = |verzia: &str, cas: u64| {
            subor_vydania(
                &d,
                &ZAVADZANIE,
                verzia,
                cas,
                &[("kernel8.img", b"JADRO"), ("config.txt", b"[all]")],
            )
        };
        let mut z = Skusobny::default();
        z.daj(&KLIC, "k1", klic("a627bee", 1_796_000_000));
        z.daj(&ZAVADZANIE, "z1", zavadzanie("a627bee", 1_796_000_000));
        z.daj(
            &ZBERAC_WINDOWS,
            "w1",
            subor_vydania(&d, &ZBERAC_WINDOWS, "a627bee", 1_796_000_000, &[("a.exe", b"MZ")]),
        );
        z.daj(&MEDIA, "m1", tar(&[("hevc/film1080.hevc", film)]));
        let vsetky = [KLIC, ZBERAC_WINDOWS, ZAVADZANIE];
        let mut stav = Stav::default();
        let t0 = Instant::now();

        let r = kolo(&vsetky, &merania, &mut z, &mut stav, t0);
        assert_eq!(r.len(), 4, "{r:#?}");
        assert_eq!(s_textom(&r, "nové vydanie aktualizacia-klic → a627bee").len(), 1, "{r:#?}");
        assert_eq!(s_textom(&r, "nové vydanie aktualizacia-klic (zavádzacie súbory RPi) → a627bee").len(), 1);
        assert_eq!(s_textom(&r, "nové vydanie aktualizacia-zberac → a627bee").len(), 1);
        assert_eq!(s_textom(&r, "skúšobné médiá (A18) – 1 súborov").len(), 1);
        for v in [KLIC, ZAVADZANIE, ZBERAC_WINDOWS, MEDIA] {
            assert_eq!(z.stiahnute(&v), 1, "{}", v.subor);
        }

        // ďalšie kontroly toho istého vydania: len malá otázka na číslo, nič sa nesťahuje ani nepíše
        for k in 1..=3u32 {
            let r = kolo(&vsetky, &merania, &mut z, &mut stav, t0 + KAZDYCH * k);
            assert!(r.is_empty(), "kolo {k}: {r:#?}");
        }
        for v in [KLIC, ZAVADZANIE, ZBERAC_WINDOWS, MEDIA] {
            assert_eq!(z.stiahnute(&v), 1, "{}", v.subor);
        }
        assert_eq!((z.otazky(&KLIC), z.otazky(&ZAVADZANIE)), (4, 4));
        assert_eq!(z.otazky(&MEDIA), 1, "médiá sú v sklade – bez otázky");
        let akt = merania.join(crate::aktualizacia::PRIECINOK);
        let mut kluce: Vec<String> = nacitaj_stiahnute(&akt).into_iter().map(|(k, _)| k).collect();
        kluce.sort();
        assert_eq!(
            kluce,
            [
                "aktualizacia-klic/aktualizacia-klic-aarch64.tar.gz",
                "aktualizacia-klic/aktualizacia-zavadzanie-aarch64.tar.gz",
                "aktualizacia-klic/skusobne-media.tar",
                "aktualizacia-zberac/aktualizacia-zberac-windows.tar.gz"
            ]
        );

        // nový commit: balík krabičiek a zavádzanie raz „nové vydanie“, zberač (rovnaký súbor) nič
        z.daj(&KLIC, "k2", klic("c8e6510", 1_796_003_600));
        z.daj(&ZAVADZANIE, "z2", zavadzanie("c8e6510", 1_796_003_600));
        let r = kolo(&vsetky, &merania, &mut z, &mut stav, t0 + KAZDYCH * 4);
        assert_eq!(r.len(), 2, "{r:#?}");
        assert_eq!(s_textom(&r, "nové vydanie aktualizacia-klic → c8e6510").len(), 1, "{r:#?}");
        assert_eq!(s_textom(&r, "(zavádzacie súbory RPi) → c8e6510").len(), 1, "{r:#?}");
        assert_eq!((z.stiahnute(&KLIC), z.stiahnute(&ZAVADZANIE), z.stiahnute(&ZBERAC_WINDOWS)), (2, 2, 1));
        assert_eq!(verzia_v(&merania, KLIC.priecinok), "c8e6510");
        assert_eq!(verzia_v(&merania, ".predosla-klic-aarch64"), "a627bee");
        let r = kolo(&vsetky, &merania, &mut z, &mut stav, t0 + KAZDYCH * 5);
        assert!(r.is_empty(), "{r:#?}");
        assert_eq!((z.stiahnute(&KLIC), z.stiahnute(&ZAVADZANIE)), (2, 2));

        // CI nahralo ten istý balík znova (nové číslo súboru, rovnaký obsah): stiahne sa raz, nevymieňa sa
        z.daj(&KLIC, "k3", klic("c8e6510", 1_796_003_600));
        for k in 6..=7u32 {
            let r = kolo(&vsetky, &merania, &mut z, &mut stav, t0 + KAZDYCH * k);
            assert!(r.is_empty(), "{r:#?}");
        }
        assert_eq!(z.stiahnute(&KLIC), 3);
        assert_eq!(verzia_v(&merania, ".predosla-klic-aarch64"), "a627bee", "predošlá verzia ostala");
        assert!(!akt.join(".nove-klic-aarch64").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// H90: zápis `.stiahnute.txt` spred H90 (kľúč len značka – posledný stiahnutý súbor vydania) – po prechode sa
    /// stiahne nanajvýš ten súbor, ktorého číslo v zázname nie je, a aj ten sa pri rovnakom obsahu nevymieňa.
    #[test]
    fn h90_zapis_spred_h90() {
        let d = docasny("h90-stary");
        let merania = d.join("merania");
        let mut z = Skusobny::default();
        z.daj(&KLIC, "k1", subor_vydania(&d, &KLIC, "a627bee", 5, &[("init", b"INIT")]));
        z.daj(&ZAVADZANIE, "z1", subor_vydania(&d, &ZAVADZANIE, "a627bee", 5, &[("kernel8.img", b"J")]));
        z.daj(&ZBERAC_WINDOWS, "w1", subor_vydania(&d, &ZBERAC_WINDOWS, "a627bee", 5, &[("a.exe", b"MZ")]));
        let vsetky = [KLIC, ZBERAC_WINDOWS, ZAVADZANIE];
        let t0 = Instant::now();
        assert_eq!(kolo(&vsetky, &merania, &mut z, &mut Stav::default(), t0).len(), 3);
        let akt = merania.join(crate::aktualizacia::PRIECINOK);
        let cislo = |v: &Vydanie| z.subory[v.subor].0.clone();
        // starý server: zavádzanie stiahnuté posledné prepísalo číslo balíka krabičiek
        uloz_stiahnute(
            &akt,
            &[
                ("aktualizacia-klic".into(), cislo(&ZAVADZANIE)),
                ("aktualizacia-zberac".into(), cislo(&ZBERAC_WINDOWS)),
            ],
        );
        let mut stav = Stav::default();
        let r = kolo(&vsetky, &merania, &mut z, &mut stav, t0 + KAZDYCH);
        assert!(r.is_empty(), "rovnaký obsah – žiadne „nové vydanie“: {r:#?}");
        assert_eq!(
            (z.stiahnute(&KLIC), z.stiahnute(&ZAVADZANIE), z.stiahnute(&ZBERAC_WINDOWS)),
            (2, 1, 1),
            "zavádzanie a zberač sa podľa starého zápisu nesťahujú"
        );
        let r = kolo(&vsetky, &merania, &mut z, &mut stav, t0 + KAZDYCH * 2);
        assert!(r.is_empty(), "{r:#?}");
        assert_eq!((z.stiahnute(&KLIC), z.stiahnute(&ZAVADZANIE)), (2, 1));
        let zoznam = nacitaj_stiahnute(&akt);
        assert_eq!(zoznam.len(), 3, "{zoznam:?}");
        assert!(zoznam.iter().all(|(k, _)| k.contains('/')), "starý zápis prevedený: {zoznam:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// H90: chyba jedného súboru vydania sa ohlási raz (pripomenie sa najskôr po 6 h) a neovplyvní iný súbor toho
    /// istého vydania; výpadok siete (malá otázka) sa skúša každé kolo, pokazený súbor vydania sa sťahuje s odstupom.
    #[test]
    fn h90_chyba_raz_a_s_odstupom() {
        assert_eq!([0, 1, 2, 3, 4, 5, 9].map(|n| odstup(n).as_secs() / 60), [2, 2, 4, 8, 16, 30, 30]);
        let d = docasny("h90-chyba");
        let merania = d.join("merania");
        let mut z = Skusobny::default();
        z.daj(&KLIC, "k1", subor_vydania(&d, &KLIC, "a627bee", 5, &[("init", b"INIT")]));
        z.daj(&ZAVADZANIE, "z1", subor_vydania(&d, &ZAVADZANIE, "a627bee", 5, &[("kernel8.img", b"J")]));
        z.chyba = Some(ZAVADZANIE.subor);
        let vydania = [KLIC, ZAVADZANIE];
        let mut stav = Stav::default();
        let t0 = Instant::now();
        let min = |m: u64| t0 + Duration::from_secs(m * 60);
        let r = kolo(&vydania, &merania, &mut z, &mut stav, t0);
        assert_eq!(r.len(), 2, "{r:#?}");
        assert_eq!(s_textom(&r, "nové vydanie aktualizacia-klic → a627bee").len(), 1);
        let chyba = "aktualizacia-klic (zavádzacie súbory RPi): GitHub – spojenie: sieť je nedostupná";
        assert_eq!(s_textom(&r, chyba).len(), 1, "{r:#?}");
        // výpadok siete: malá otázka každé kolo, rovnaká chyba sa nepíše
        for m in [2, 4, 6] {
            assert!(kolo(&vydania, &merania, &mut z, &mut stav, min(m)).is_empty());
        }
        assert_eq!((z.otazky(&ZAVADZANIE), z.otazky(&KLIC)), (4, 4));
        assert_eq!(z.stiahnute(&KLIC), 1, "chyba zavádzania balík krabičiek nesťahuje znova");
        // po 6 h tá istá chyba raz znova (pripomienka)
        assert_eq!(kolo(&vydania, &merania, &mut z, &mut stav, min(7 * 60)).len(), 1);
        assert!(kolo(&vydania, &merania, &mut z, &mut stav, min(7 * 60 + 2)).is_empty());
        // sieť je späť – zavádzacie súbory raz „nové vydanie“, potom ticho
        z.chyba = None;
        let r = kolo(&vydania, &merania, &mut z, &mut stav, min(7 * 60 + 4));
        assert_eq!(r.len(), 1, "{r:#?}");
        assert!(r[0].contains("(zavádzacie súbory RPi) → a627bee"), "{r:#?}");
        assert!(kolo(&vydania, &merania, &mut z, &mut stav, min(7 * 60 + 6)).is_empty());
        assert_eq!((z.stiahnute(&KLIC), z.stiahnute(&ZAVADZANIE)), (1, 1));

        // pokazený súbor vydania (nie je gzip): raz v denníku, sťahuje sa po 2, 4, 8 … min, nie každé kolo
        z.daj(&KLIC, "k2", b"pokazene".to_vec());
        let t1 = min(8 * 60);
        let po = |m: u64| t1 + Duration::from_secs(m * 60);
        let r = kolo(&vydania, &merania, &mut z, &mut stav, t1);
        assert_eq!(r, ["aktualizacia-klic: GitHub – nie je gzip"]);
        let mut stiahnutia = Vec::new();
        for m in (2..=30).step_by(2) {
            assert!(kolo(&vydania, &merania, &mut z, &mut stav, po(m)).is_empty());
            stiahnutia.push(z.stiahnute(&KLIC));
        }
        // pokusy v 0, 2, 6, 14, 30 min (odstup 2, 4, 8, 16)
        assert_eq!(stiahnutia, [3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 5, 5, 5, 5, 6]);
        assert_eq!(verzia_v(&merania, KLIC.priecinok), "a627bee", "pokazený súbor nič nevymenil");
        // opravené vydanie: hneď po odstupe raz „nové vydanie“
        z.daj(&KLIC, "k3", subor_vydania(&d, &KLIC, "c8e6510", 6, &[("init", b"INIT2")]));
        let r = kolo(&vydania, &merania, &mut z, &mut stav, po(62));
        assert_eq!(r.len(), 1, "{r:#?}");
        assert!(r[0].contains("nové vydanie aktualizacia-klic → c8e6510"), "{r:#?}");
        assert!(kolo(&vydania, &merania, &mut z, &mut stav, po(64)).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}

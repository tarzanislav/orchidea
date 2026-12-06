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

use sklenik_korene::{aktualizacia, media};
use std::path::{Path, PathBuf};
use std::time::Duration;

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

/// Rozbalí archív vydania do `ciel` (priečinok balíka) a overí každý súbor proti `popis.txt`. Vráti popis.
pub fn rozbal_a_over(tar: &[u8], v: &Vydanie, ciel: &Path) -> Result<aktualizacia::Balik, String> {
    let subory = rozbal_tar(tar)?;
    let predpona = format!("{}/", v.priecinok);
    let _ = std::fs::remove_dir_all(ciel);
    for (cesta, obsah) in &subory {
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
    let b = aktualizacia::Balik::z_textu(&popis).map_err(|e| format!("popis: {e}"))?;
    for s in &b.subory {
        let d = std::fs::read(ciel.join(&s.cesta)).map_err(|_| format!("chýba {}", s.cesta))?;
        if d.len() as u64 != s.velkost || aktualizacia::odtlacok(&d) != s.odtlacok {
            return Err(format!("{} nesedí s popisom", s.cesta));
        }
    }
    Ok(b)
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

/// Zapamätané čísla stiahnutých vydaní: riadky `<značka> <číslo>`.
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

/// Jedna kontrola vydania: `Ok(Some(verzia))` = nový balík stiahnutý a pripravený, `Ok(None)` = nič nové.
pub fn skontroluj(v: &Vydanie, koren: &Path) -> Result<Option<String>, String> {
    let akt = koren.join(crate::aktualizacia::PRIECINOK);
    std::fs::create_dir_all(&akt).map_err(|e| e.to_string())?;
    let o = overenie();
    let cislo = zisti_cislo(v, &o)?;
    let mut zoznam = nacitaj_stiahnute(&akt);
    let ciel = akt.join(v.priecinok);
    if zoznam.iter().any(|(z, c)| z == v.znacka && *c == cislo) && ciel.join(aktualizacia::POPIS).exists() {
        return Ok(None);
    }
    let gz = stiahni_subor(v, &o)?;
    let tar = rozbal_gzip(&gz)?;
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
    let b = match rozbal_a_over(&tar, v, &nove) {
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
    zoznam.retain(|(z, _)| z != v.znacka);
    zoznam.push((v.znacka.to_string(), cislo));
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
    format!("{}/{}", MEDIA.znacka, MEDIA.subor)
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
pub fn skontroluj_media(koren: &Path) -> Result<Option<String>, String> {
    let akt = koren.join(crate::aktualizacia::PRIECINOK);
    let Some(zoznam) = zoznam_medii(&akt.join(KLIC.priecinok)) else { return Ok(None) };
    let sklad = akt.join(crate::aktualizacia::MEDIA);
    let chyba = |sklad: &Path| zoznam.subory.iter().filter(|s| !media::v_sklade(sklad, s)).count();
    if chyba(&sklad) == 0 {
        media::uprac(&sklad, &ponechat_media(&akt));
        return Ok(None);
    }
    let o = overenie();
    let cislo = zisti_cislo(&MEDIA, &o)?;
    let mut zoznam_stiahnutych = nacitaj_stiahnute(&akt);
    if zoznam_stiahnutych.iter().any(|(z, c)| *z == kluc_medii() && *c == cislo) {
        return Err(format!(
            "vo vydaní {} chýba {} médií zo zoznamu balíka – počkám na ďalšie vydanie",
            MEDIA.subor,
            chyba(&sklad)
        ));
    }
    let tar = stiahni_subor(&MEDIA, &o)?;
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

/// Stála kontrola vo vlastnom vlákne: prvá po 30 s, potom každých [`KAZDYCH`]; rovnaká chyba sa ohlási len raz.
pub fn spusti(koren: PathBuf, hlas: std::sync::Arc<dyn Fn(&str) + Send + Sync>) {
    let _ = std::thread::Builder::new().name("stahovanie".into()).spawn(move || {
        let mut posledne: Vec<String> = Vec::new();
        std::thread::sleep(Duration::from_secs(30));
        loop {
            for v in vydania() {
                let t = match skontroluj(&v, &koren) {
                    Ok(Some(verzia)) => {
                        posledne.retain(|p| !p.starts_with(v.znacka));
                        Some(format!(
                            "GitHub: nové vydanie {} → {verzia} stiahnuté a overené – {}",
                            v.znacka,
                            if v.priecinok.starts_with("zberac") {
                                "zberač na PC si ho prevezme (inštalácia sama alebo kliknutím v okne, R272)"
                            } else {
                                "ponúkam krabičkám"
                            }
                        ))
                    }
                    Ok(None) => None,
                    Err(e) => {
                        let t = format!("{}: GitHub – {e}", v.znacka);
                        (!posledne.contains(&t)).then(|| {
                            posledne.retain(|p| !p.starts_with(v.znacka));
                            posledne.push(t.clone());
                            t
                        })
                    }
                };
                if let Some(t) = t {
                    hlas(&t);
                }
            }
            // A18: skúšobné médiá k balíku krabičiek (len kde sa sťahuje balík krabičiek – server zberača)
            if vydania().contains(&KLIC) {
                let t = match skontroluj_media(&koren) {
                    Ok(Some(t)) => {
                        posledne.retain(|p| !p.starts_with(MEDIA.subor));
                        Some(format!(
                            "GitHub: skúšobné médiá (A18) – {t} stiahnutých a overených, krabičky si ich vezmú"
                        ))
                    }
                    Ok(None) => None,
                    Err(e) => {
                        let t = format!("{}: GitHub – {e}", MEDIA.subor);
                        (!posledne.contains(&t)).then(|| {
                            posledne.retain(|p| !p.starts_with(MEDIA.subor));
                            posledne.push(t.clone());
                            t
                        })
                    }
                };
                if let Some(t) = t {
                    hlas(&t);
                }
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
        assert_eq!(skontroluj_media(&d).unwrap(), None);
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
            match skontroluj(&v, &d) {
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
            assert_eq!(skontroluj(&v, &d).unwrap(), None, "druhá kontrola nič nesťahuje");
            assert!(
                d.join(crate::aktualizacia::PRIECINOK).join(v.priecinok).join(aktualizacia::POPIS).exists()
            );
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}

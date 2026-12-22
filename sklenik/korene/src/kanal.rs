//! **H350 – kanál aktualizácií obrazu u používateľa** (`rezim=pouzivatel`, H340 – kľúč rodiny kamaráta vlastníka).
//!
//! Vlastník 21. 12. 2026: „to je podstatné, aby sa vedela updatnúť“. Obraz u používateľa nemá zberač (kľúč
//! domácnosti), takže ponuku R264 nikdy nedostane. Krabička si preto sama, **len požiadavkou GET**, pozrie verejné
//! vydanie GitHubu so stálou značkou [`ZNACKA`] a nič iné nikam neposiela.
//!
//! **Súbory vydania** (nahráva ich vlastník – postup v `docs/kanal-pouzivatel.md`):
//!
//! - [`STAV`] – `stav-pouzivatel.txt`: riadok `kanal=pouzivatel-stabilne` a popis balíka `klic-<procesor>` v tvare
//!   `popis.txt` (R264: druh, procesor, verzia, čas zostavenia, `subor=<cesta> <veľkosť> <BLAKE3>`);
//! - [`PODPIS`] – `stav-pouzivatel.podpis`: podpis ECDSA P-256 so SHA-256 nad
//!   `"ORCHIDEA kanal pouzivatel v1\n" ‖ stav-pouzivatel.txt` ([`OBLAST`]), tvar `alg=ecdsa-p256-sha256`,
//!   `podpis=<r ‖ s šestnástkovo>` (rovnaký ako `popis.podpis` zberača, H328);
//! - každý súbor balíka pod menom [`subor_vydania`] (`klic-aarch64--init`, `klic-aarch64--usr--bin--hevc_meranie`…).
//!
//! Podpis kryje stav a stav kryje odtlačkom BLAKE3 každý súbor – **kto nemá súkromný kľúč, nevie krabičke podstrčiť
//! nič** (ani s ukradnutým účtom GitHubu). Verejný kľúč je konštanta [`VEREJNY_KLUC`]; súkromný kľúč **nikdy nie je
//! v repozitári** – je len na počítači vlastníka (`orchidea-zberac --kanal-kluce`, `--kanal-podpis`).
//!
//! Krabička nainštaluje len **novšiu** verziu (iná verzia a neskorší čas zostavenia ako jej vlastný – podpísaný
//! starší stav sa tak nedá prehrať znova), len pre svoj procesor, len druh `klic` a len keď podpis sedí. Všetko
//! ostatné (zápis na kartu, skúška, návrat) robí cesta R264 v KLÍČI.
//!
//! **H360 – nastavenia na diaľku:** stav môže niesť aj podpísané riadky `nastav <kľúč>=<hodnota>` a
//! `nastavenia_cas=<s>` (frekvencia hlásení, limity kritických správ, podrobné meranie – [`POVOLENE`]). Krabička ich
//! prijme len z overeného podpisu, len z bieleho zoznamu a v medziach, len novšie ako uložené – aj keď stav nenesie
//! novú verziu (stav len s nastaveniami: bez `druh=` → [`Posudok::Nic`]). Nástroj: `orchidea-zberac
//! --kanal-nastavenia`.
//!
//! **H361 – jadro a popis hardvéru Amlogic (X96, C4) v tom istom podpísanom stave:** riadky s predponou
//! [`PREDPONA_JADRA`] (`zavadzanie druh=zavadzanie`, `zavadzanie subor=amlogic/Image …`) nesú balík jadra – len
//! jadro `amlogic/Image`, popisy hardvéru `dtb/amlogic/*.dtb` a nastavenia extlinux X96 a C4 ([`subor_jadra`]),
//! súbory vydania `zavadzanie-aarch64--amlogic--Image`… Staršie KLÍČE (H350–H360) riadky preskočia (neznáme pole
//! popisu R264). Krabička ich prijme len z overeného podpisu ([`jadro_zo_stavu`]); zápis do neaktívnej sady A/B na
//! 2. oddiele, skúška U-Bootom a návrat sú cesta H262 v KLÍČI. RPi ostáva na H33 (súbory RPi kanál nenesie).
//! Nástroj: `orchidea-zberac --kanal-vydanie … --zavadzanie <priečinok zavadzanie-aarch64>`.

use crate::aktualizacia::{self as balik, Balik};
use orchidea_kryptografia::Odtlacok;
use std::collections::BTreeMap;

/// Stála značka vydania na GitHube.
pub const ZNACKA: &str = "pouzivatel-stabilne";
/// Hodnota riadku `kanal=` v podpísanom stave (podpis iného kanála tu neplatí).
pub const KANAL: &str = "pouzivatel-stabilne";
/// **H356 – skúšobný kanál:** značka vydania pre krabičky s `kanal_pouzivatel=skuska` v SKLENIK.TXT (vlastníkova 02
/// pred vydaním do `pouzivatel-stabilne`). Súbory, podpis aj riadok `kanal=` ([`KANAL`]) sú **presne tie isté** –
/// overená verzia sa zo skúšky do stabilného kanála len prenesie, nepodpisuje sa znova.
pub const ZNACKA_SKUSKA: &str = "pouzivatel-skuska";
/// Vydania repozitára (verejné – bez prihlásenia, bez API).
pub const VYDANIA: &str = "https://github.com/tarzanislav/orchidea/releases/download";
/// Adresa súborov vydania (verejné vydanie – bez prihlásenia, bez API).
pub const ADRESA: &str = "https://github.com/tarzanislav/orchidea/releases/download/pouzivatel-stabilne";
/// Stav kanála.
pub const STAV: &str = "stav-pouzivatel.txt";
/// Podpis stavu.
pub const PODPIS: &str = "stav-pouzivatel.podpis";
/// Predpona podpisovanej správy (oddelenie oblasti použitia kľúča – podpis balíka zberača H328 tu neplatí).
pub const OBLAST: &[u8] = b"ORCHIDEA kanal pouzivatel v1\n";
/// Najväčší stav a podpis (ochrana pamäte).
pub const NAJVIAC_STAV_B: usize = 64 * 1024;

/// **Verejný kľúč vydavateľa kanála** – nekomprimovaný bod P-256 (`04 ‖ X ‖ Y`) šestnástkovo. Pár vznikol 21. 12. 2026
/// nástrojom `orchidea-zberac --kanal-kluce`; súkromný kľúč má len vlastník (priečinok kľúčov na jeho počítači).
pub const VEREJNY_KLUC: &str = "042cdef10da44954277f4f661ee084a8215ea75846833e15e5c178211cf1c3b6ad\
                                bd66caf7437b00ab62b32549590a0ef7bfd9288687c2ee4c27fa0c90a9f27464";

/// Meno súboru vydania pre súbor balíka `cesta` (`/` nie je v mene súboru vydania dovolené): `klic-aarch64--init`,
/// `klic-aarch64--usr--bin--hevc_meranie`.
pub fn subor_vydania(druh: &str, arch: &str, cesta: &str) -> String {
    format!("{druh}-{arch}--{}", cesta.replace('/', "--"))
}

/// Úplná adresa súboru vydania (stabilný kanál [`ZNACKA`]).
pub fn adresa(subor: &str) -> String {
    format!("{ADRESA}/{subor}")
}

/// **H356:** značka vydania podľa nastavenia `kanal_pouzivatel` – `skuska` = [`ZNACKA_SKUSKA`], inak [`ZNACKA`].
pub fn znacka(skuska: bool) -> &'static str {
    if skuska { ZNACKA_SKUSKA } else { ZNACKA }
}

/// **H356:** úplná adresa súboru vydania so značkou `znacka`.
pub fn adresa_v(znacka: &str, subor: &str) -> String {
    format!("{VYDANIA}/{znacka}/{subor}")
}

/// **H356:** voľba kanála z textu (`stabilny` / `skuska`, aj s diakritikou; prázdne = stabilný) – `Some(true)` =
/// skúšobný. Rovnaké slová berie SKLENIK.TXT (`kanal_pouzivatel=`) aj nástroj `--kanal-vydanie`.
pub fn volba_kanala(t: &str) -> Option<bool> {
    match t.trim().to_lowercase().as_str() {
        "" | "stabilny" | "stabilný" | "stabilne" | "stabilné" => Some(false),
        "skuska" | "skúška" => Some(true),
        _ => None,
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn z_hex(t: &str) -> Option<Vec<u8>> {
    let t = t.trim();
    if !t.len().is_multiple_of(2) || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..t.len()).step_by(2).map(|i| u8::from_str_radix(&t[i..i + 2], 16).ok()).collect()
}

/// Odtlačok podpisovanej správy: SHA-256([`OBLAST`] ‖ `stav`).
pub fn odtlacok_spravy(stav: &[u8]) -> [u8; 32] {
    let mut h = orchidea_kryptografia::sha2::Sha256::novy();
    h.pridaj(OBLAST);
    h.pridaj(stav);
    let mut o = [0u8; 32];
    o.copy_from_slice(&h.hotovo());
    o
}

/// Text súboru [`PODPIS`] z r ‖ s.
pub fn podpis_do_textu(rs: &[u8; 64]) -> String {
    format!("# ORCHIDEA – podpis kanála používateľa (H350)\nalg=ecdsa-p256-sha256\npodpis={}\n", hex(rs))
}

/// r ‖ s zo súboru [`PODPIS`].
pub fn podpis_z_textu(t: &str) -> Result<[u8; 64], String> {
    let mut alg = None;
    let mut podpis = None;
    for r in t.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')) {
        match r.split_once('=') {
            Some(("alg", h)) => alg = Some(h.trim()),
            Some(("podpis", h)) => podpis = Some(h.trim()),
            _ => {}
        }
    }
    if alg != Some("ecdsa-p256-sha256") {
        return Err(format!("neznámy algoritmus podpisu ({})", alg.unwrap_or("chýba")));
    }
    let d = podpis.and_then(z_hex).ok_or("podpis chýba alebo nie je šestnástkový")?;
    d.try_into().map_err(|_| "podpis nemá 64 bajtov (r ‖ s)".to_string())
}

/// Overí podpis `podpis` (text súboru [`PODPIS`]) stavu `stav` verejným kľúčom `kluc` (šestnástkovo).
pub fn over(stav: &[u8], podpis: &str, kluc: &str) -> Result<(), String> {
    let rs = podpis_z_textu(podpis)?;
    let k = z_hex(kluc).filter(|k| k.len() == 65).ok_or("verejný kľúč kanála nie je platný")?;
    orchidea_kryptografia::ec::over(
        orchidea_kryptografia::ec::Krivka::P256,
        &k,
        &odtlacok_spravy(stav),
        &rs[..32],
        &rs[32..],
    )
    .map_err(|e| format!("podpis nesedí ({e:?})"))
}

/// Podpíše stav tajným kľúčom (nástroj vydania na počítači vlastníka). `None` – neplatný tajný kľúč.
pub fn podpis(tajny: &[u8; 32], stav: &[u8]) -> Option<String> {
    orchidea_kryptografia::p256::podpis_ecdsa(tajny, &odtlacok_spravy(stav)).map(|rs| podpis_do_textu(&rs))
}

/// Pár kľúčov z 40 náhodných bajtov (FIPS 186-5 A.2.1): (tajný, verejný šestnástkovo).
pub fn par_klucov(nahoda: &[u8; 40]) -> ([u8; 32], String) {
    let t = orchidea_kryptografia::p256::tajny_kluc(nahoda);
    (t, hex(&orchidea_kryptografia::p256::verejny_kluc(&t)))
}

/// Text súboru s tajným kľúčom (nástroj vydania – **len na počítač vlastníka**).
pub fn tajny_do_textu(tajny: &[u8; 32], verejny: &str) -> String {
    format!(
        "# ORCHIDEA – TAJNÝ kľúč vydavateľa kanála používateľa (H350).\n\
         # Nikdy do repozitára, e-mailu ani cloudu – len do priečinka kľúčov na počítači vlastníka.\n\
         tajny={}\nverejny={verejny}\n",
        hex(tajny)
    )
}

/// Tajný kľúč zo súboru ([`tajny_do_textu`]); overí, že k nemu patrí uvedený verejný kľúč.
pub fn tajny_z_textu(t: &str) -> Result<[u8; 32], String> {
    let pole = |k: &str| t.lines().find_map(|r| r.trim().strip_prefix(k)?.strip_prefix('=').map(str::trim));
    let tajny: [u8; 32] = pole("tajny")
        .and_then(z_hex)
        .and_then(|v| v.try_into().ok())
        .ok_or("súbor nemá riadok tajny= (64 šestnástkových znakov)")?;
    let verejny = hex(&orchidea_kryptografia::p256::verejny_kluc(&tajny));
    if pole("verejny").is_some_and(|v| !v.eq_ignore_ascii_case(&verejny)) {
        return Err("tajný a verejný kľúč v súbore k sebe nepatria".into());
    }
    Ok(tajny)
}

/// Text [`STAV`] z popisu balíka (`popis.txt`) – nástroj vydania.
pub fn stav_z_popisu(b: &Balik) -> String {
    format!("# ORCHIDEA – kanál aktualizácií obrazu u používateľa (H350)\nkanal={KANAL}\n{}", b.do_textu())
}

/// Balík zo stavu kanála: popis R264 a riadok `kanal=` [`KANAL`].
pub fn stav_z_textu(t: &str) -> Result<Balik, String> {
    over_kanal(t)?;
    Balik::z_textu(t)
}

/// Riadok `kanal=` musí byť [`KANAL`] (podpis iného kanála tu neplatí).
fn over_kanal(t: &str) -> Result<(), String> {
    let kanal = t.lines().find_map(|r| r.trim().strip_prefix("kanal=").map(str::trim));
    if kanal != Some(KANAL) {
        return Err(format!("stav iného kanála ({})", kanal.unwrap_or("chýba")));
    }
    Ok(())
}

/// **H360:** stav nesie len nastavenia (žiadny balík – chýba riadok `druh=`).
pub fn len_nastavenia(t: &str) -> bool {
    !t.lines().any(|r| r.trim().starts_with("druh="))
}

// ---------------------------------------------------------------------------------------------------------------
// H360: podpísané nastavenia na diaľku (len odchádzajúcim spojením – krabička si stav aj tak sťahuje)
// ---------------------------------------------------------------------------------------------------------------

/// Predpona podpísaného riadku nastavenia: `nastav <kľúč>=<hodnota>`. Staršie KLÍČE (H350) riadok preskočia
/// (neznáme pole popisu balíka R264).
pub const NASTAV: &str = "nastav ";
/// Riadok s časom vydania nastavení (sekundy od 1970) – krabička prijme len rovnaký alebo novší (staršie podpísané
/// nastavenia sa nedajú prehrať znova).
pub const NASTAVENIA_CAS: &str = "nastavenia_cas=";

/// Druh hodnoty povoleného nastavenia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhNastavenia {
    /// celé číslo v medziach (vrátane)
    Cislo(u32, u32),
    /// `ano` alebo `nie`
    AnoNie,
    /// téma relé ([`crate::hlasenia::platna_tema`])
    Tema,
    /// adresa relé `https://host` ([`crate::hlasenia::platne_rele`])
    Rele,
}

/// **Biely zoznam nastavení na diaľku** (kľúč, druh a medze) – čokoľvek iné krabička odmietne. Význam:
/// `docs/hlasenia-pouzivatel.md`; predvolené hodnoty [`crate::hlasenia::Pravidla::default`].
pub const POVOLENE: [(&str, DruhNastavenia); 12] = [
    ("hlasenia_suhrn_dni", DruhNastavenia::Cislo(0, 7)),
    ("hlasenia_denne_dni", DruhNastavenia::Cislo(0, 60)),
    ("hlasenia_po_kritickej_dni", DruhNastavenia::Cislo(0, 30)),
    ("hlasenia_pokoj_dni", DruhNastavenia::Cislo(1, 7)),
    ("hlasenia_tyzden_po_dni", DruhNastavenia::Cislo(1, 60)),
    ("hlasenia_dlhy_dni", DruhNastavenia::Cislo(1, 14)),
    ("hlasenia_kriticke_najviac_den", DruhNastavenia::Cislo(0, 48)),
    ("hlasenia_kriticke_odstup_min", DruhNastavenia::Cislo(5, 240)),
    ("meranie_podrobne_dni", DruhNastavenia::Cislo(0, 60)),
    ("hlasenia_pozastavit", DruhNastavenia::AnoNie),
    ("hlasenia_tema", DruhNastavenia::Tema),
    ("hlasenia_rele", DruhNastavenia::Rele),
];

/// Overí jedno nastavenie podľa [`POVOLENE`]; vráti normalizovanú hodnotu.
pub fn over_nastavenie(k: &str, v: &str) -> Result<String, String> {
    let (k, v) = (k.trim(), v.trim());
    let Some((_, druh)) = POVOLENE.iter().find(|(p, _)| *p == k) else {
        return Err(format!("{k}: nie je v bielom zozname nastavení"));
    };
    match *druh {
        DruhNastavenia::Cislo(od, po) => match v.parse::<u32>() {
            Ok(n) if (od..=po).contains(&n) => Ok(n.to_string()),
            _ => Err(format!("{k}={v}: má byť celé číslo {od}–{po}")),
        },
        DruhNastavenia::AnoNie => match v {
            "ano" | "nie" => Ok(v.to_string()),
            _ => Err(format!("{k}={v}: má byť ano alebo nie")),
        },
        DruhNastavenia::Tema if crate::hlasenia::platna_tema(v) => Ok(v.to_string()),
        DruhNastavenia::Tema => Err(format!("{k}: téma má 24–64 znakov A-Z a-z 0-9 _ -")),
        DruhNastavenia::Rele if crate::hlasenia::platne_rele(v) => Ok(v.to_string()),
        DruhNastavenia::Rele => Err(format!("{k}: relé má tvar https://meno.hostitela (bez cesty)")),
    }
}

/// Nastavenia z podpísaného stavu kanála (alebo uložené na krabičke).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NastaveniaKanala {
    /// čas vydania (sekundy od 1970)
    pub cas: u64,
    /// overené hodnoty (úplná sada – kľúč, ktorý chýba, má predvolenú hodnotu)
    pub hodnoty: BTreeMap<String, String>,
    /// odmietnuté riadky (mimo bieleho zoznamu alebo medzí) – len do denníka
    pub odmietnute: Vec<String>,
}

impl NastaveniaKanala {
    /// Riadky `nastav` a `nastavenia_cas=` z textu stavu (alebo uloženého súboru s predponou `nastav `).
    pub fn z_textu(t: &str) -> Option<NastaveniaKanala> {
        let mut n = NastaveniaKanala::default();
        let mut cas = None;
        for r in t.lines().map(str::trim) {
            if let Some(c) = r.strip_prefix(NASTAVENIA_CAS) {
                cas = c.trim().parse().ok();
            } else if let Some(z) = r.strip_prefix(NASTAV) {
                match z.split_once('=') {
                    Some((k, v)) => match over_nastavenie(k, v) {
                        Ok(v) => {
                            n.hodnoty.insert(k.trim().to_string(), v);
                        }
                        Err(e) => n.odmietnute.push(e),
                    },
                    None => n.odmietnute.push(format!("{z}: chýba „=“")),
                }
            }
        }
        n.cas = cas?;
        Some(n)
    }

    /// Riadky do stavu kanála (alebo do súboru na krabičke): čas a `nastav k=v`.
    pub fn riadky(&self) -> String {
        let mut t = format!("{NASTAVENIA_CAS}{}\n", self.cas);
        for (k, v) in &self.hodnoty {
            t.push_str(&format!("{NASTAV}{k}={v}\n"));
        }
        t
    }
}

/// **H360:** nastavenia z podpísaného stavu kanála – **len pri platnom podpise** kľúčom `kluc` a riadku `kanal=`
/// [`KANAL`]. `Ok(None)` – stav nastavenia nenesie (bez `nastavenia_cas=`); riadky mimo bieleho zoznamu alebo medzí
/// sú v [`NastaveniaKanala::odmietnute`] a neplatia. Platí aj keď v stave nie je novšia verzia KLÍČA.
pub fn nastavenia_zo_stavu(
    stav: &[u8],
    podpis: Option<&str>,
    kluc: &str,
) -> Result<Option<NastaveniaKanala>, String> {
    let p = podpis.ok_or("stav bez podpisu – nastavenia neplatia")?;
    over(stav, p, kluc).map_err(|e| format!("podpis stavu kanála ✗ – {e}; nastavenia neplatia"))?;
    let t = std::str::from_utf8(stav).map_err(|_| "stav kanála nie je text".to_string())?;
    over_kanal(t)?;
    Ok(NastaveniaKanala::z_textu(t))
}

/// Súbor nastavení vlastníka (riadky `kľúč=hodnota`, komentáre `#`) → overené dvojice; prvá chyba = chyba.
pub fn nastavenia_zo_suboru(t: &str) -> Result<BTreeMap<String, String>, String> {
    let mut v = BTreeMap::new();
    for (i, r) in t.lines().enumerate() {
        let r = r.trim().trim_start_matches('\u{feff}');
        if r.is_empty() || r.starts_with('#') {
            continue;
        }
        let r = r.strip_prefix(NASTAV).unwrap_or(r);
        let (k, h) = r.split_once('=').ok_or_else(|| format!("riadok {}: chýba „=“", i + 1))?;
        let h = over_nastavenie(k, h).map_err(|e| format!("riadok {}: {e}", i + 1))?;
        v.insert(k.trim().to_string(), h);
    }
    Ok(v)
}

/// Stav kanála s novými nastaveniami: zo `stary` (ak je) ostane všetko okrem riadkov nastavení (balík ostáva),
/// pripíše sa `nastavenia_cas=` a `nastav …`. Bez starého stavu vznikne stav len s nastaveniami.
pub fn stav_s_nastaveniami(stary: Option<&str>, n: &NastaveniaKanala) -> String {
    let mut t = match stary {
        Some(s) => s
            .lines()
            .filter(|r| !r.trim().starts_with(NASTAV) && !r.trim().starts_with(NASTAVENIA_CAS))
            .map(|r| format!("{r}\n"))
            .collect::<String>(),
        None => format!("# ORCHIDEA – kanál obrazu u používateľa: len nastavenia (H360)\nkanal={KANAL}\n"),
    };
    t.push_str(&n.riadky());
    t
}

/// Rozhodnutie nad stiahnutým stavom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Posudok {
    /// Novšia verzia pre túto krabičku – stiahnuť súbory balíka.
    Novsia(Balik),
    /// Nič nové (rovnaká alebo staršia verzia, iný procesor) – dôvod do denníka.
    Nic(String),
    /// Podpis chýba alebo nesedí, stav je pokazený – **nič neinštalovať**; riadok do denníka.
    Odmietnuty(String),
}

/// Posúdi stav kanála: podpis (kľúčom `kluc`), kanál, druh `klic`, procesor `arch` a či je verzia novšia ako bežiaca
/// (`verzia`, čas zostavenia `cas`). `zlyhane` – verzie, ktoré na tejto krabičke zlyhali (nikdy znova).
pub fn posud(
    stav: &[u8],
    podpis: Option<&str>,
    kluc: &str,
    arch: &str,
    verzia: &str,
    cas: u64,
    zlyhane: &[String],
) -> Posudok {
    let Some(p) = podpis else {
        return Posudok::Odmietnuty(format!("vydanie nemá podpis ({PODPIS}) – nič sa neinštaluje"));
    };
    if let Err(e) = over(stav, p, kluc) {
        return Posudok::Odmietnuty(format!("podpis stavu kanála ✗ – {e}; nič sa neinštaluje"));
    }
    let Ok(text) = std::str::from_utf8(stav) else {
        return Posudok::Odmietnuty("stav kanála nie je text".into());
    };
    // H360: stav len s nastaveniami (bez balíka) – nič nové, nastavenia spracuje klient zvlášť
    if over_kanal(text).is_ok() && len_nastavenia(text) {
        return Posudok::Nic("stav kanála nesie len nastavenia (bez novej verzie)".into());
    }
    let b = match stav_z_textu(text) {
        Ok(b) => b,
        Err(e) => return Posudok::Odmietnuty(format!("stav kanála: {e}")),
    };
    if b.druh != "klic" {
        return Posudok::Odmietnuty(format!("stav kanála nesie balík {} (len klic)", b.druh));
    }
    if b.arch != arch {
        return Posudok::Nic(format!("verzia {} je pre {} (táto krabička {arch})", b.verzia, b.arch));
    }
    if zlyhane.contains(&b.verzia) {
        return Posudok::Nic(format!("verzia {} tu predtým zlyhala – nenainštaluje sa", b.verzia));
    }
    // len novšia: iná verzia a neskorší známy čas zostavenia (podpísaný starší stav sa nedá prehrať znova)
    if b.verzia == verzia || b.cas == 0 || b.cas <= cas {
        return Posudok::Nic(format!(
            "verzia {} (čas {}) nie je novšia ako {verzia} (čas {cas})",
            b.verzia, b.cas
        ));
    }
    Posudok::Novsia(b)
}

/// Zdroj súborov vydania: (meno súboru vydania, najviac bajtov) → bajty.
pub type Ziskaj<'a> = dyn FnMut(&str, usize) -> Result<Vec<u8>, String> + 'a;

/// Stiahne súbory balíka `b` cez `ziskaj` (meno súboru vydania → bajty, najviac veľkosť súboru) a overí veľkosť aj
/// BLAKE3 každého; čokoľvek nesedí → chyba (nič sa nepoužije). `pokracuj` sa pýta pred každým súborom (napr. začal
/// film – sťahovanie sa preruší a skúsi neskôr).
pub fn stiahni_subory(
    b: &Balik,
    ziskaj: &mut Ziskaj<'_>,
    pokracuj: &mut dyn FnMut() -> bool,
) -> Result<balik::Stiahnuty, String> {
    let subory = stiahni_vybrane(b, &b.subory, ziskaj, pokracuj)?;
    Ok(balik::Stiahnuty { balik: b.clone(), popis: b.do_textu().into_bytes(), subory })
}

/// **H361:** stiahne len súbory `vybrane` balíka `b` (každý musí byť v jeho popise – inak chyba) a overí veľkosť aj
/// BLAKE3 každého; obsahy v poradí `vybrane`. Krabička tak z balíka jadra berie len svoje súbory.
pub fn stiahni_vybrane(
    b: &Balik,
    vybrane: &[balik::Subor],
    ziskaj: &mut Ziskaj<'_>,
    pokracuj: &mut dyn FnMut() -> bool,
) -> Result<Vec<Vec<u8>>, String> {
    let mut subory = Vec::with_capacity(vybrane.len());
    for s in vybrane {
        if b.subor(&s.cesta) != Some(s) {
            return Err(format!("{}: nie je v popise balíka", s.cesta));
        }
        if !pokracuj() {
            return Err("prerušené (film alebo teplo) – skúsi sa neskôr".into());
        }
        let meno = subor_vydania(&b.druh, &b.arch, &s.cesta);
        let d = ziskaj(&meno, s.velkost as usize)?;
        if d.len() as u64 != s.velkost {
            return Err(format!("{meno}: veľkosť {} B, stav hovorí {} B", d.len(), s.velkost));
        }
        if balik::odtlacok(&d) != s.odtlacok {
            return Err(format!("{meno}: odtlačok BLAKE3 nesedí so stavom kanála"));
        }
        subory.push(d);
    }
    Ok(subory)
}

// ---------------------------------------------------------------------------------------------------------------
// H361: jadro a popis hardvéru Amlogic (X96, C4) v tom istom podpísanom stave
// ---------------------------------------------------------------------------------------------------------------

/// **H361:** predpona riadkov balíka jadra v stave kanála (`zavadzanie druh=zavadzanie`, `zavadzanie subor=…`).
/// Staršie KLÍČE (H350–H360) ich preskočia: kľúč pred „=“ je `zavadzanie druh` – neznáme pole popisu R264.
pub const PREDPONA_JADRA: &str = "zavadzanie ";
/// **H361:** druh balíka jadra – ten istý ako H33/H262 (súbory vydania `zavadzanie-aarch64--amlogic--Image`…).
pub const DRUH_JADRA: &str = "zavadzanie";

/// **H361:** patrí súbor do balíka jadra v kanáli? Len jadro Amlogic, popisy hardvéru Amlogic a nastavenia extlinux
/// X96 a C4 (riadok jadra APPEND). Súbory RPi (`kernel8.img`, prekrytia, firmvér) nie – RPi ostáva na H33.
pub fn subor_jadra(cesta: &str) -> bool {
    matches!(
        cesta,
        "amlogic/Image" | "extlinux/x96.conf" | "extlinux/x96-100m.conf" | "extlinux/extlinux.conf"
    ) || (cesta.starts_with("dtb/amlogic/") && cesta.ends_with(".dtb") && cesta.matches('/').count() == 2)
}

/// **H361:** riadky balíka jadra `b` do stavu kanála (každý riadok popisu R264 s predponou [`PREDPONA_JADRA`]).
pub fn jadro_do_stavu(b: &Balik) -> String {
    let mut t = String::from(
        "# H361 – jadro a popis hardvéru Amlogic (X96, C4): neaktívna sada A/B na 2. oddiele, skúška U-Bootom \
         (H262)\n",
    );
    for r in b.do_textu().lines().filter(|r| !r.starts_with('#')) {
        t.push_str(PREDPONA_JADRA);
        t.push_str(r);
        t.push('\n');
    }
    t
}

/// **H361:** stav kanála s balíkom jadra `b` (riadky staršieho balíka jadra a jeho komentár preč; `None` = stav bez
/// jadra). Všetko ostatné (balík KLÍČA, nastavenia H360) ostáva.
pub fn stav_s_jadrom(stav: &str, b: Option<&Balik>) -> String {
    let mut t: String = stav
        .lines()
        .filter(|r| !r.trim().starts_with(PREDPONA_JADRA) && !r.starts_with("# H361 "))
        .map(|r| format!("{r}\n"))
        .collect();
    if let Some(b) = b {
        t.push_str(&jadro_do_stavu(b));
    }
    t
}

/// **H361:** balík jadra z textu stavu (bez overenia podpisu): `Ok(None)` – stav jadro nenesie. Odmietne iný druh a
/// súbor mimo [`subor_jadra`].
pub fn jadro_z_textu(t: &str) -> Result<Option<Balik>, String> {
    let riadky: Vec<&str> = t.lines().filter_map(|r| r.trim().strip_prefix(PREDPONA_JADRA)).collect();
    if riadky.is_empty() {
        return Ok(None);
    }
    let b = Balik::z_textu(&riadky.join("\n")).map_err(|e| format!("balík jadra v stave: {e}"))?;
    if b.druh != DRUH_JADRA {
        return Err(format!("balík jadra v stave má druh {} (len {DRUH_JADRA})", b.druh));
    }
    if let Some(s) = b.subory.iter().find(|s| !subor_jadra(&s.cesta)) {
        return Err(format!(
            "{}: nepatrí do balíka jadra kanála (len jadro a popisy hardvéru Amlogic)",
            s.cesta
        ));
    }
    Ok(Some(b))
}

/// **H361:** balík jadra z podpísaného stavu kanála – **len pri platnom podpise** kľúčom `kluc` a riadku `kanal=`
/// [`KANAL`]. `Ok(None)` – stav jadro nenesie. Zlý podpis, iný kanál, pokazený balík → chyba (nič sa nemení).
pub fn jadro_zo_stavu(stav: &[u8], podpis: Option<&str>, kluc: &str) -> Result<Option<Balik>, String> {
    let p = podpis.ok_or("stav bez podpisu – jadro sa nemení")?;
    over(stav, p, kluc).map_err(|e| format!("podpis stavu kanála ✗ – {e}; jadro sa nemení"))?;
    let t = std::str::from_utf8(stav).map_err(|_| "stav kanála nie je text".to_string())?;
    over_kanal(t)?;
    jadro_z_textu(t)
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::aktualizacia::Subor;

    fn par(i: u8) -> ([u8; 32], String) {
        par_klucov(&[i.wrapping_mul(37).wrapping_add(11); 40])
    }

    fn balik(verzia: &str, cas: u64, data: &[u8]) -> Balik {
        Balik {
            druh: "klic".into(),
            arch: "aarch64".into(),
            verzia: verzia.into(),
            cas,
            subory: vec![Subor {
                cesta: "init".into(),
                velkost: data.len() as u64,
                odtlacok: balik::odtlacok(data),
            }],
        }
    }

    /// **H350:** podpis dobrý / zlý / chýba; stav iného kanála; starší a rovnaký → nič; iný procesor → nič.
    #[test]
    fn h350_podpis_a_verzia() {
        let (t, v) = par(1);
        let stav = stav_z_popisu(&balik("bbb2222", 2000, b"KLIC"));
        let p = podpis(&t, stav.as_bytes()).unwrap();
        let ps = |stav: &str, p: Option<&str>, verzia: &str, cas: u64| {
            posud(stav.as_bytes(), p, &v, "aarch64", verzia, cas, &[])
        };
        // dobrý podpis, novšia verzia
        assert!(matches!(ps(&stav, Some(&p), "aaa1111", 1000), Posudok::Novsia(b) if b.verzia == "bbb2222"));
        // podpis chýba
        assert!(
            matches!(ps(&stav, None, "aaa1111", 1000), Posudok::Odmietnuty(e) if e.contains("nemá podpis"))
        );
        // zmenený stav (iný odtlačok súboru) – podpis nesedí
        let iny = stav.replace("subor=init 4 ", "subor=init 5 ");
        assert_ne!(iny, stav);
        assert!(matches!(ps(&iny, Some(&p), "aaa1111", 1000), Posudok::Odmietnuty(e) if e.contains("✗")));
        // cudzí kľúč
        let (t2, _) = par(2);
        let cudzi = podpis(&t2, stav.as_bytes()).unwrap();
        assert!(matches!(ps(&stav, Some(&cudzi), "aaa1111", 1000), Posudok::Odmietnuty(_)));
        // pokazený text podpisu
        assert!(matches!(ps(&stav, Some("alg=rsa\npodpis=00\n"), "aaa1111", 1000), Posudok::Odmietnuty(_)));
        let mut rs = podpis_z_textu(&p).unwrap();
        rs[5] ^= 1;
        assert!(matches!(ps(&stav, Some(&podpis_do_textu(&rs)), "aaa1111", 1000), Posudok::Odmietnuty(_)));
        // podpis bez predpony oblasti (napr. podpis balíka zberača H328) tu neplatí
        assert_ne!(
            odtlacok_spravy(stav.as_bytes()).to_vec(),
            orchidea_kryptografia::sha2::Sha256::z(stav.as_bytes())
        );
        // rovnaká verzia, starší a rovnaký čas → nič
        assert!(matches!(ps(&stav, Some(&p), "bbb2222", 1000), Posudok::Nic(_)));
        assert!(matches!(ps(&stav, Some(&p), "ccc3333", 2000), Posudok::Nic(_)));
        assert!(matches!(ps(&stav, Some(&p), "ccc3333", 3000), Posudok::Nic(_)));
        // zlyhaná verzia → nič
        let z = posud(stav.as_bytes(), Some(&p), &v, "aarch64", "aaa1111", 1000, &["bbb2222".into()]);
        assert!(matches!(z, Posudok::Nic(e) if e.contains("zlyhala")));
        // iný procesor → nič
        assert!(matches!(posud(stav.as_bytes(), Some(&p), &v, "arm", "aaa1111", 1000, &[]), Posudok::Nic(_)));
        // stav iného kanála (podpísaný správnym kľúčom) sa odmietne
        let iny_kanal = stav.replace("kanal=pouzivatel-stabilne", "kanal=vyvoj");
        let p2 = podpis(&t, iny_kanal.as_bytes()).unwrap();
        assert!(
            matches!(ps(&iny_kanal, Some(&p2), "aaa1111", 1000), Posudok::Odmietnuty(e) if e.contains("kanála"))
        );
        // stav bez času zostavenia sa nikdy nenainštaluje (nedá sa porovnať)
        let bez_casu = stav_z_popisu(&balik("ddd4444", 0, b"KLIC"));
        let p3 = podpis(&t, bez_casu.as_bytes()).unwrap();
        assert!(matches!(ps(&bez_casu, Some(&p3), "aaa1111", 1000), Posudok::Nic(_)));
    }

    /// **H350:** zlý BLAKE3 alebo veľkosť súboru vydania → chyba, nič sa nepoužije; prerušenie (film) → chyba.
    #[test]
    fn h350_subory_blake3() {
        let b = Balik {
            subory: vec![
                Subor { cesta: "init".into(), velkost: 4, odtlacok: balik::odtlacok(b"KLIC") },
                Subor { cesta: "usr/bin/x".into(), velkost: 1, odtlacok: balik::odtlacok(b"X") },
            ],
            ..balik("bbb2222", 2000, b"")
        };
        let mut ziadane = Vec::new();
        let mut dobre = |m: &str, _: usize| -> Result<Vec<u8>, String> {
            ziadane.push(m.to_string());
            Ok(if m.ends_with("init") { b"KLIC".to_vec() } else { b"X".to_vec() })
        };
        let st = stiahni_subory(&b, &mut dobre, &mut || true).unwrap();
        assert_eq!(st.subory, [b"KLIC".to_vec(), b"X".to_vec()]);
        assert_eq!(ziadane, ["klic-aarch64--init", "klic-aarch64--usr--bin--x"]);
        assert_eq!(Balik::z_textu(std::str::from_utf8(&st.popis).unwrap()).unwrap(), b);
        let mut zle = |m: &str, _: usize| -> Result<Vec<u8>, String> {
            Ok(if m.ends_with("init") { b"KLIc".to_vec() } else { b"X".to_vec() })
        };
        assert!(stiahni_subory(&b, &mut zle, &mut || true).unwrap_err().contains("BLAKE3"));
        let mut dlhe = |_: &str, _: usize| -> Result<Vec<u8>, String> { Ok(b"KLICX".to_vec()) };
        assert!(stiahni_subory(&b, &mut dlhe, &mut || true).unwrap_err().contains("veľkosť"));
        let mut nic = |_: &str, _: usize| -> Result<Vec<u8>, String> { panic!("nesťahuje sa") };
        assert!(stiahni_subory(&b, &mut nic, &mut || false).is_err());
    }

    /// **H350:** tajný kľúč – súbor tam a späť, nesúhlasný verejný kľúč sa odmietne; verejný kľúč v kóde je platný bod.
    #[test]
    fn h350_kluce() {
        let (t, v) = par(3);
        let text = tajny_do_textu(&t, &v);
        assert_eq!(tajny_z_textu(&text).unwrap(), t);
        let (_, v2) = par(4);
        assert!(tajny_z_textu(&tajny_do_textu(&t, &v2)).is_err());
        assert!(tajny_z_textu("nic\n").is_err());
        let k = z_hex(VEREJNY_KLUC).expect("verejný kľúč kanála je šestnástkový");
        assert_eq!((k.len(), k[0]), (65, 4));
        // podpis cudzím kľúčom pod verejným kľúčom kanála neprejde
        let stav = stav_z_popisu(&balik("bbb2222", 2000, b"KLIC"));
        assert!(over(stav.as_bytes(), &podpis(&t, stav.as_bytes()).unwrap(), VEREJNY_KLUC).is_err());
        assert_eq!(subor_vydania("klic", "aarch64", "usr/share/a.b"), "klic-aarch64--usr--share--a.b");
        assert!(adresa(STAV).ends_with("/releases/download/pouzivatel-stabilne/stav-pouzivatel.txt"));
    }

    /// **H360:** nastavenia na diaľku – podpis dobrý/zlý/chýba, biely zoznam a medze, stav len s nastaveniami (bez
    /// verzie) → posudok „nič“, nastavenia platia; stav s balíkom a nastaveniami – balík aj nastavenia; súbor
    /// vlastníka; starší KLÍČ (popis R264) riadky nastavení preskočí.
    #[test]
    fn h360_nastavenia_na_dialku() {
        let (t, v) = par(5);
        let mut n = NastaveniaKanala { cas: 1_797_900_000, ..NastaveniaKanala::default() };
        n.hodnoty.insert("hlasenia_suhrn_dni".into(), "3".into());
        n.hodnoty.insert("hlasenia_kriticke_najviac_den".into(), "6".into());
        // len nastavenia (bez balíka)
        let stav = stav_s_nastaveniami(None, &n);
        assert!(len_nastavenia(&stav) && stav.contains("kanal=pouzivatel-stabilne"), "{stav}");
        let p = podpis(&t, stav.as_bytes()).unwrap();
        let z = nastavenia_zo_stavu(stav.as_bytes(), Some(&p), &v).unwrap().unwrap();
        assert_eq!((z.cas, z.hodnoty.clone(), z.odmietnute.len()), (n.cas, n.hodnoty.clone(), 0));
        assert!(matches!(
            posud(stav.as_bytes(), Some(&p), &v, "aarch64", "aaa1111", 1000, &[]),
            Posudok::Nic(r) if r.contains("len nastavenia")
        ));
        // zlý podpis, chýba podpis, cudzí kľúč → nastavenia neplatia
        let zmeneny = stav.replace("hlasenia_suhrn_dni=3", "hlasenia_suhrn_dni=1");
        assert!(nastavenia_zo_stavu(zmeneny.as_bytes(), Some(&p), &v).is_err());
        assert!(nastavenia_zo_stavu(stav.as_bytes(), None, &v).is_err());
        let (t2, _) = par(6);
        assert!(
            nastavenia_zo_stavu(stav.as_bytes(), Some(&podpis(&t2, stav.as_bytes()).unwrap()), &v).is_err()
        );
        // iný kanál (podpísaný správne) → nie
        let iny = stav.replace("kanal=pouzivatel-stabilne", "kanal=vyvoj");
        assert!(nastavenia_zo_stavu(iny.as_bytes(), Some(&podpis(&t, iny.as_bytes()).unwrap()), &v).is_err());
        // mimo medzí a mimo bieleho zoznamu – podpísané, ale odmietnuté (ostatné platia)
        let zle = format!(
            "{stav}nastav hlasenia_kriticke_odstup_min=1\nnastav rezim=vyvoj\nnastav hlasenia_tema=kratka\n\
             nastav hlasenia_rele=http://zly.sk\nnastav meranie_podrobne_dni=61\nnastav hlasenia_pozastavit=ano\n"
        );
        let z = nastavenia_zo_stavu(zle.as_bytes(), Some(&podpis(&t, zle.as_bytes()).unwrap()), &v)
            .unwrap()
            .unwrap();
        assert_eq!(z.odmietnute.len(), 5, "{:?}", z.odmietnute);
        assert_eq!(z.hodnoty.get("hlasenia_pozastavit").map(String::as_str), Some("ano"));
        assert!(!z.hodnoty.contains_key("rezim") && !z.hodnoty.contains_key("meranie_podrobne_dni"));
        // stav bez nastavení → Ok(None)
        let bez = stav_z_popisu(&balik("bbb2222", 2000, b"KLIC"));
        assert_eq!(
            nastavenia_zo_stavu(bez.as_bytes(), Some(&podpis(&t, bez.as_bytes()).unwrap()), &v),
            Ok(None)
        );
        // stav s balíkom aj nastaveniami: balík platí (novšia verzia) aj nastavenia
        let oba = stav_s_nastaveniami(Some(&bez), &n);
        assert!(!len_nastavenia(&oba));
        let p2 = podpis(&t, oba.as_bytes()).unwrap();
        assert!(matches!(
            posud(oba.as_bytes(), Some(&p2), &v, "aarch64", "aaa1111", 1000, &[]),
            Posudok::Novsia(_)
        ));
        assert_eq!(nastavenia_zo_stavu(oba.as_bytes(), Some(&p2), &v).unwrap().unwrap().hodnoty, n.hodnoty);
        // popis balíka R264 (starší KLÍČ) riadky nastavení preskočí
        assert_eq!(Balik::z_textu(&oba).unwrap(), Balik::z_textu(&bez).unwrap());
        // nové nastavenia nahradia staré (balík ostane)
        let n2 = NastaveniaKanala { cas: n.cas + 1, ..NastaveniaKanala::default() };
        let oba2 = stav_s_nastaveniami(Some(&oba), &n2);
        assert!(
            !oba2.contains("hlasenia_suhrn_dni") && oba2.contains(&format!("nastavenia_cas={}", n.cas + 1))
        );
        assert_eq!(Balik::z_textu(&oba2).unwrap(), Balik::z_textu(&bez).unwrap());
        // súbor vlastníka
        let s = nastavenia_zo_suboru("# komentár\nhlasenia_suhrn_dni=2\nnastav meranie_podrobne_dni=21\n\n")
            .unwrap();
        assert_eq!(s.len(), 2);
        assert!(nastavenia_zo_suboru("hlasenia_suhrn_dni=9\n").unwrap_err().contains("riadok 1"));
        assert!(nastavenia_zo_suboru("nieco=1\n").is_err());
        assert!(nastavenia_zo_suboru("bez rovnasa\n").is_err());
        // uložený text na krabičke tam a späť
        assert_eq!(NastaveniaKanala::z_textu(&n.riadky()).unwrap(), n);
        assert_eq!(NastaveniaKanala::z_textu("nastav hlasenia_suhrn_dni=3\n"), None, "bez času neplatí");
    }

    /// Balík jadra Amlogic na skúšky (jadro, dva popisy hardvéru, nastavenie X96).
    fn jadro(verzia: &str, cas: u64) -> Balik {
        let s = |c: &str, d: &[u8]| Subor {
            cesta: c.into(),
            velkost: d.len() as u64,
            odtlacok: balik::odtlacok(d),
        };
        Balik {
            druh: DRUH_JADRA.into(),
            arch: "aarch64".into(),
            verzia: verzia.into(),
            cas,
            subory: vec![
                s("amlogic/Image", b"IMAGE"),
                s("dtb/amlogic/meson-sm1-x96-air-gbit.dtb", b"GBIT"),
                s("dtb/amlogic/meson-sm1-x96-air.dtb", b"STO"),
                s("extlinux/x96.conf", b"APPEND x"),
            ],
        }
    }

    /// **H361:** jadro v tom istom podpísanom stave – tam a späť; starší KLÍČ (popis R264, posudok H350, nastavenia
    /// H360) riadky jadra preskočí; zlý podpis, iný kanál, iný druh a súbory RPi → chyba; nastavenia a nové vydanie
    /// KLÍČA jadro zachovajú alebo nahradia.
    #[test]
    fn h361_jadro_v_podpisanom_stave() {
        let (t, v) = par(7);
        let klic = stav_z_popisu(&balik("bbb2222", 2000, b"KLIC"));
        let j = jadro("bbb2222", 2000);
        let stav = stav_s_jadrom(&klic, Some(&j));
        assert!(
            stav.contains("\nzavadzanie druh=zavadzanie\n")
                && stav.contains("zavadzanie subor=amlogic/Image 5 ")
        );
        let p = podpis(&t, stav.as_bytes()).unwrap();
        assert_eq!(jadro_zo_stavu(stav.as_bytes(), Some(&p), &v), Ok(Some(j.clone())));
        // starší KLÍČ: popis R264 a posudok KLÍČA ostávajú presne ako bez jadra
        assert_eq!(Balik::z_textu(&stav).unwrap(), Balik::z_textu(&klic).unwrap());
        assert!(!len_nastavenia(&stav));
        assert!(matches!(
            posud(stav.as_bytes(), Some(&p), &v, "aarch64", "aaa1111", 1000, &[]),
            Posudok::Novsia(b) if b.druh == "klic"
        ));
        assert_eq!(NastaveniaKanala::z_textu(&stav), None);
        // stav bez jadra
        let pk = podpis(&t, klic.as_bytes()).unwrap();
        assert_eq!(jadro_zo_stavu(klic.as_bytes(), Some(&pk), &v), Ok(None));
        // zlý podpis (zmenený odtlačok jadra), chýba podpis, cudzí kľúč, iný kanál
        let zmeneny = stav.replace("zavadzanie cas=2000", "zavadzanie cas=2001");
        assert_ne!(zmeneny, stav);
        assert!(jadro_zo_stavu(zmeneny.as_bytes(), Some(&p), &v).unwrap_err().contains("✗"));
        assert!(jadro_zo_stavu(stav.as_bytes(), None, &v).is_err());
        let (t2, _) = par(8);
        assert!(jadro_zo_stavu(stav.as_bytes(), Some(&podpis(&t2, stav.as_bytes()).unwrap()), &v).is_err());
        let iny = stav.replace("kanal=pouzivatel-stabilne", "kanal=vyvoj");
        assert!(jadro_zo_stavu(iny.as_bytes(), Some(&podpis(&t, iny.as_bytes()).unwrap()), &v).is_err());
        // súbor RPi alebo iný druh v balíku jadra – odmietnutý aj s dobrým podpisom
        let mut rpi = j.clone();
        rpi.subory.push(Subor { cesta: "kernel8.img".into(), velkost: 1, odtlacok: balik::odtlacok(b"K") });
        let s_rpi = stav_s_jadrom(&klic, Some(&rpi));
        let r = jadro_zo_stavu(s_rpi.as_bytes(), Some(&podpis(&t, s_rpi.as_bytes()).unwrap()), &v);
        assert!(r.unwrap_err().contains("kernel8.img"));
        let iny_druh = Balik { druh: "klic".into(), ..j.clone() };
        assert!(jadro_z_textu(&stav_s_jadrom(&klic, Some(&iny_druh))).is_err());
        assert!(subor_jadra("dtb/amlogic/meson-sm1-odroid-c4.dtb") && subor_jadra("extlinux/extlinux.conf"));
        assert!(
            !subor_jadra("dtb/amlogic/x/y.dtb")
                && !subor_jadra("overlays/a.dtbo")
                && !subor_jadra("u-boot.ext")
        );
        // nastavenia H360 jadro zachovajú; nové jadro nahradí staré; bez jadra zmizne aj komentár
        let n = NastaveniaKanala { cas: 5, ..NastaveniaKanala::default() };
        let s_n = stav_s_nastaveniami(Some(&stav), &n);
        assert_eq!(jadro_z_textu(&s_n), Ok(Some(j.clone())));
        let j2 = jadro("ccc3333", 3000);
        let s2 = stav_s_jadrom(&s_n, Some(&j2));
        assert_eq!(jadro_z_textu(&s2), Ok(Some(j2)));
        assert_eq!(s2.matches("# H361 ").count(), 1);
        assert!(NastaveniaKanala::z_textu(&s2).is_some());
        let bez = stav_s_jadrom(&s2, None);
        assert!(!bez.contains("zavadzanie") && !bez.contains("H361"));
        assert_eq!(Balik::z_textu(&bez).unwrap(), Balik::z_textu(&klic).unwrap());
        // súbory vydania jadra
        assert_eq!(
            subor_vydania(DRUH_JADRA, "aarch64", "amlogic/Image"),
            "zavadzanie-aarch64--amlogic--Image"
        );
    }

    /// **H361:** stiahnutie len vybraných súborov balíka – BLAKE3 a veľkosť každého; súbor mimo popisu → chyba.
    #[test]
    fn h361_stiahni_vybrane() {
        let j = jadro("bbb2222", 2000);
        let vybrane = vec![j.subory[0].clone(), j.subory[2].clone()];
        let mut ziadane = Vec::new();
        let mut z = |m: &str, _: usize| -> Result<Vec<u8>, String> {
            ziadane.push(m.to_string());
            Ok(if m.ends_with("Image") { b"IMAGE".to_vec() } else { b"STO".to_vec() })
        };
        assert_eq!(
            stiahni_vybrane(&j, &vybrane, &mut z, &mut || true).unwrap(),
            [b"IMAGE".to_vec(), b"STO".to_vec()]
        );
        assert_eq!(
            ziadane,
            ["zavadzanie-aarch64--amlogic--Image", "zavadzanie-aarch64--dtb--amlogic--meson-sm1-x96-air.dtb"]
        );
        let mut zle = |_: &str, _: usize| -> Result<Vec<u8>, String> { Ok(b"IMAGF".to_vec()) };
        assert!(stiahni_vybrane(&j, &vybrane[..1], &mut zle, &mut || true).unwrap_err().contains("BLAKE3"));
        let cudzi = Subor { cesta: "amlogic/Image".into(), velkost: 5, odtlacok: balik::odtlacok(b"INY!!") };
        let mut nic = |_: &str, _: usize| -> Result<Vec<u8>, String> { panic!("nesťahuje sa") };
        assert!(
            stiahni_vybrane(&j, &[cudzi], &mut nic, &mut || true).unwrap_err().contains("nie je v popise")
        );
        assert!(stiahni_vybrane(&j, &vybrane, &mut nic, &mut || false).is_err());
    }

    /// **H356:** skúšobný kanál – značka podľa nastavenia, adresa; stabilný kanál ostáva presne ako H350.
    #[test]
    fn h356_znacka_kanala() {
        assert_eq!(znacka(false), "pouzivatel-stabilne");
        assert_eq!(znacka(true), "pouzivatel-skuska");
        assert_eq!(adresa_v(znacka(false), STAV), adresa(STAV));
        assert_eq!(
            adresa_v(znacka(true), PODPIS),
            "https://github.com/tarzanislav/orchidea/releases/download/pouzivatel-skuska/stav-pouzivatel.podpis"
        );
        for (t, v) in
            [("", Some(false)), ("stabilny", Some(false)), (" Skúška ", Some(true)), ("skuska", Some(true))]
        {
            assert_eq!(volba_kanala(t), v, "{t}");
        }
        assert_eq!(volba_kanala("beta"), None);
        // podpísaný stav je v oboch kanáloch ten istý (riadok kanal= sa nemení)
        let stav = stav_z_popisu(&balik("bbb2222", 2000, b"KLIC"));
        assert!(stav.contains("kanal=pouzivatel-stabilne") && !stav.contains(ZNACKA_SKUSKA));
    }
}

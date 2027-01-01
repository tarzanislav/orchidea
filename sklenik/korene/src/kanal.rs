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
//! - [`PODPIS`] – `stav-pouzivatel.podpis`: **dvojitý podpis** (H500) ECDSA P-384 a SLH-DSA-SHA2-128s nad
//!   `kontext ‖ 0x0A ‖ stav-pouzivatel.txt` ([`dvojpodpis`], kontext [`KONTEXT`]); platí, len ak sedia oba;
//! - každý súbor balíka pod menom [`subor_vydania`] (`klic-aarch64--init`, `klic-aarch64--usr--bin--hevc_meranie`…).
//!
//! Podpis kryje stav a stav kryje odtlačkom BLAKE3 každý súbor – **kto nemá súkromný kľúč, nevie krabičke podstrčiť
//! nič** (ani s ukradnutým účtom GitHubu). Verejné kľúče sú konštanta [`VEREJNY_KLUC`]; tajné kľúče **nikdy nie sú
//! v repozitári** – sú len na počítači vlastníka (`orchidea-zberac --kanal-kluce`).
//!
//! Krabička nainštaluje len **novšiu** verziu (iná verzia a neskorší čas zostavenia ako jej vlastný), len pre svoj
//! procesor, len druh `klic` a len keď podpis sedí. **H500:** odmietne aj stav starší ako najvyšší, aký už kedy prijala
//! ([`Najvyssie`] – záznam na 2. oddiele), takže starší podpísaný stav neplatí ani vtedy, keď krabička beží zo staršieho
//! programu na karte. Všetko ostatné (zápis na kartu, skúška, návrat) robí cesta R264 v KLÍČI.
//!
//! **H360 – nastavenia na diaľku:** stav môže niesť aj podpísané riadky `nastav <kľúč>=<hodnota>` a
//! `nastavenia_cas=<s>` (frekvencia hlásení, limity kritických správ, podrobné meranie – [`POVOLENE`]). Krabička ich
//! prijme len z overeného podpisu, len z bieleho zoznamu a v medziach, len novšie ako uložené – aj keď stav nenesie
//! novú verziu (stav len s nastaveniami: bez `druh=` → [`Posudok::Nic`]). Nástroj: `orchidea-zberac
//! --kanal-nastavenia`.

use crate::aktualizacia::{self as balik, Balik};
use orchidea_kryptografia::dvojpodpis;
pub use orchidea_kryptografia::dvojpodpis::{TajneKluce, VerejneKluce};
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
/// Kontext dvojitého podpisu stavu (podpis balíka zberača ani programov pre Windows tu neplatí).
pub const KONTEXT: &str = dvojpodpis::KONTEXT_KANAL;
/// Najväčší stav a podpis (ochrana pamäte).
pub const NAJVIAC_STAV_B: usize = 64 * 1024;

/// **Verejný kľúč vydavateľa kanála** – dvojica P-384 a SLH-DSA šestnástkovo (H500). Vytvorí ju vlastník nástrojom
/// `orchidea-zberac --kanal-kluce`, hodnoty sú v `VEREJNE-KLUCE.TXT`; tajné kľúče má len on.
///
/// **Prázdne = kanál nič neprijme** (ani sa nepýta siete – `aktualizacia_pouzivatel::spusti`).
pub const VEREJNY_KLUC: &VerejneKluce<'static> = &VerejneKluce {
    p384: "0493089bf197d9b0d6543be4ec126e7ff5e4c3fd972c16b745bf490b234adad173c47c9601b359584a67bf47552472e3d2a403775e82fe115440869218a28fcf255e6c4028e47fa0d23e3debadfdaccd0cdc7013d72f2a5a1685f710849101f0af",
    slhdsa: "531f65cc70419fa122bf5890166a3c863bdae06091c5127ea9024076fa88e433",
};

// Poistky pri preklade: buď sú prázdne oba kľúče, alebo majú oba správnu dĺžku; skúšobné kľúče do programu nesmú.
const _: () = assert!(
    (VEREJNY_KLUC.p384.is_empty() && VEREJNY_KLUC.slhdsa.is_empty())
        || (VEREJNY_KLUC.p384.len() == 194 && VEREJNY_KLUC.slhdsa.len() == 64),
    "VEREJNY_KLUC: vyplň oba kľúče (194 a 64 číslic) alebo žiadny"
);
const _: () = assert!(
    !dvojpodpis::su_skusobne(VEREJNY_KLUC),
    "VEREJNY_KLUC: verejný skúšobný kľúč nesmie byť v programe"
);

/// **H506 – záložná sada verejných kľúčov** (voliteľná druhá dvojica, tajná časť je mimo počítača vlastníka). Jej podpis
/// platí **len na vydanie, ktoré mení kľúče** ([`posud_s`]): vlastný kontext, riadok [`NOVE_KLUCE`] a program, ktorý
/// nové kľúče naozaj nesie. Je na stratu alebo únik hlavnej sady; bežné vydania ani nastavenia ňou podpísať nejde.
///
/// **Prázdna = záložná sada nie je** a kanál sa správa presne ako bez nej.
pub const ZALOZNY_KLUC: &VerejneKluce<'static> = &VerejneKluce { p384: "", slhdsa: "" };

const _: () = assert!(
    (ZALOZNY_KLUC.p384.is_empty() && ZALOZNY_KLUC.slhdsa.is_empty())
        || (ZALOZNY_KLUC.p384.len() == 194 && ZALOZNY_KLUC.slhdsa.len() == 64),
    "ZALOZNY_KLUC: vyplň oba kľúče (194 a 64 číslic) alebo žiadny"
);
const _: () = assert!(
    !dvojpodpis::su_skusobne(ZALOZNY_KLUC) && !dvojpodpis::maju_spolocny(ZALOZNY_KLUC, VEREJNY_KLUC),
    "ZALOZNY_KLUC: nesmie byť skúšobný ani mať spoločný kľúč s VEREJNY_KLUC"
);

/// Čomu program verí: hlavná sada a (nepovinná) záložná.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kluce<'a> {
    pub hlavne: VerejneKluce<'a>,
    /// [`ZALOZNY_KLUC`]
    pub zalozne: VerejneKluce<'a>,
}

impl<'a> Kluce<'a> {
    /// Len hlavná sada, bez záložnej.
    pub const fn len_hlavne(hlavne: &VerejneKluce<'a>) -> Kluce<'a> {
        Kluce { hlavne: *hlavne, zalozne: VerejneKluce { p384: "", slhdsa: "" } }
    }
}

/// Kľúče tohto programu.
pub const KLUCE: &Kluce<'static> = &Kluce { hlavne: *VEREJNY_KLUC, zalozne: *ZALOZNY_KLUC };

/// **H506:** riadok stavu podpísaného záložnou sadou: `nove_kluce=<P-384> <SLH-DSA>` – hlavná sada, ktorú prinesie
/// program v tomto vydaní. Programy bez záložnej sady riadok preskočia.
pub const NOVE_KLUCE: &str = "nove_kluce=";

/// **H503:** verejné kľúče v programe pre denník a súhrn CI – odtlačok musí byť rovnaký ako `odtlacok=` vo
/// `VEREJNE-KLUCE.TXT` vlastníka.
pub fn popis_klucov(k: &VerejneKluce<'_>) -> String {
    if !k.nastavene() {
        return "verejné kľúče aktualizácií v tomto programe ešte nie sú".into();
    }
    let o = dvojpodpis::odtlacok_klucov(k);
    match dvojpodpis::skontroluj_kluce(k) {
        Ok(()) => format!("verejné kľúče aktualizácií v tomto programe: odtlačok {o}"),
        Err(e) => format!("verejné kľúče aktualizácií v tomto programe NEPLATIA ({e}), odtlačok {o}"),
    }
}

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

/// Overí dvojitý podpis `podpis` (text súboru [`PODPIS`]) stavu `stav` verejnými kľúčmi `kluc`.
pub fn over(stav: &[u8], podpis: &str, kluc: &VerejneKluce<'_>) -> Result<(), String> {
    dvojpodpis::over(kluc, KONTEXT, stav, podpis).map_err(|e| e.to_string())
}

/// Podpíše stav tajnými kľúčmi (nástroj vydania na počítači vlastníka); `nahoda` = 16 bajtov zo systému. `None` –
/// chyba výpočtu (hotový podpis neprešiel vlastným overením).
pub fn podpis(tajne: &TajneKluce, stav: &[u8], nahoda: &[u8; 16]) -> Option<String> {
    tajne.podpis(KONTEXT, stav, nahoda)
}

/// **H506:** podpíše stav, ktorý mení kľúče ([`stav_zmeny_klucov`]), tajnými kľúčmi **záložnej** sady.
pub fn podpis_zmeny(zalozne: &TajneKluce, stav: &[u8], nahoda: &[u8; 16]) -> Option<String> {
    zalozne.podpis(dvojpodpis::KONTEXT_ZMENA_KLUCOV, stav, nahoda)
}

/// **H506:** text stavu, ktorý mení hlavnú sadu na `nove` – balík `b` musí niesť program s týmito kľúčmi.
pub fn stav_zmeny_klucov(b: &Balik, nove: &VerejneKluce<'_>) -> String {
    format!("{}{NOVE_KLUCE}{} {}\n", stav_z_popisu(b), nove.p384, nove.slhdsa)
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
/// `docs/hlasenia-pouzivatel.md`; predvolené hodnoty [`crate::hlasenia::Pravidla::default`]. **H398:** pevný a dlhý
/// interval súhrnu najviac 31 dní (mesačný súhrn; čierna skrinka drží 31 dní počítadiel).
pub const POVOLENE: [(&str, DruhNastavenia); 12] = [
    ("hlasenia_suhrn_dni", DruhNastavenia::Cislo(0, 31)),
    ("hlasenia_denne_dni", DruhNastavenia::Cislo(0, 60)),
    ("hlasenia_po_kritickej_dni", DruhNastavenia::Cislo(0, 30)),
    ("hlasenia_pokoj_dni", DruhNastavenia::Cislo(1, 7)),
    ("hlasenia_tyzden_po_dni", DruhNastavenia::Cislo(1, 60)),
    ("hlasenia_dlhy_dni", DruhNastavenia::Cislo(1, 31)),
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
    kluc: &VerejneKluce<'_>,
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
    /// **H506:** novšia verzia podpísaná záložnou sadou, ktorá mení hlavnú sadu – po stiahnutí treba overiť, že program
    /// nové kľúče naozaj nesie ([`over_nove_kluce`]).
    ZmenaKlucov(Balik, NoveKluce),
    /// Podpis chýba alebo nesedí, stav je pokazený – **nič neinštalovať**; riadok do denníka.
    Odmietnuty(String),
}

/// **H506:** hlavná sada, ktorú vydanie prináša (riadok [`NOVE_KLUCE`]), šestnástkovo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoveKluce {
    pub p384: String,
    pub slhdsa: String,
}

impl NoveKluce {
    fn verejne(&self) -> VerejneKluce<'_> {
        VerejneKluce { p384: &self.p384, slhdsa: &self.slhdsa }
    }

    /// Práve jeden riadok [`NOVE_KLUCE`] s dvoma kľúčmi správneho tvaru.
    fn zo_stavu(t: &str) -> Result<NoveKluce, String> {
        let mut riadky = t.lines().filter_map(|r| r.trim().strip_prefix(NOVE_KLUCE));
        let (Some(r), None) = (riadky.next(), riadky.next()) else {
            return Err(format!("má mať práve jeden riadok {NOVE_KLUCE}"));
        };
        let (p384, slhdsa) = r.split_once(' ').ok_or(format!("{NOVE_KLUCE}: majú byť dva kľúče"))?;
        let n = NoveKluce { p384: p384.into(), slhdsa: slhdsa.into() };
        dvojpodpis::skontroluj_kluce(&n.verejne()).map_err(|e| format!("{NOVE_KLUCE} {e}"))?;
        Ok(n)
    }
}

/// Krabička, pre ktorú sa stav posudzuje.
#[derive(Debug, Clone, Copy)]
pub struct Krabicka<'a> {
    pub arch: &'a str,
    /// bežiaca verzia a jej čas zostavenia
    pub verzia: &'a str,
    pub cas: u64,
    /// **H500:** najvyšší čas zostavenia, aký už krabička prijala ([`Najvyssie::zostavenie`]; 0 = nevie)
    pub najvyssi_cas: u64,
    /// verzie, ktoré na tejto krabičke zlyhali (nikdy znova)
    pub zlyhane: &'a [String],
}

/// Posúdi stav kanála: podpis (kľúčmi `kluc`), kanál, druh `klic`, procesor a či je verzia novšia ako bežiaca a nie
/// staršia ako najvyššia už prijatá. [`Posudok::Novsia`] aj [`Posudok::Nic`] znamenajú platný podpis.
pub fn posud(stav: &[u8], podpis: Option<&str>, kluc: &VerejneKluce<'_>, k: &Krabicka<'_>) -> Posudok {
    posud_s(stav, podpis, &Kluce::len_hlavne(kluc), k)
}

/// [`posud`] s hlavnou aj záložnou sadou (H506). Záložná sa skúša, len keď je v programe a podpis hlavnou nesedí;
/// stav podpísaný záložnou sadou platí, len ak mení kľúče – inak sa odmietne.
pub fn posud_s(stav: &[u8], podpis: Option<&str>, kluce: &Kluce<'_>, k: &Krabicka<'_>) -> Posudok {
    let Some(p) = podpis else {
        return Posudok::Odmietnuty(format!("vydanie nemá podpis ({PODPIS}) – nič sa neinštaluje"));
    };
    let Err(e) = over(stav, p, &kluce.hlavne) else { return posud_podpisany(stav, k) };
    let zalozny = kluce.hlavne.nastavene()
        && kluce.zalozne.nastavene()
        && dvojpodpis::over(&kluce.zalozne, dvojpodpis::KONTEXT_ZMENA_KLUCOV, stav, p).is_ok();
    if zalozny {
        posud_zmenu(stav, kluce, k)
    } else {
        Posudok::Odmietnuty(format!("podpis stavu kanála ✗ – {e}; nič sa neinštaluje"))
    }
}

/// **H506:** stav s platným podpisom záložnej sady: bez nastavení na diaľku, s novou hlavnou sadou, ktorá nemá nič
/// spoločné s terajšou ani so záložnou; všetko ostatné (kanál, procesor, čas, zlyhané verzie) ako pri hlavnej sade.
fn posud_zmenu(stav: &[u8], kluce: &Kluce<'_>, k: &Krabicka<'_>) -> Posudok {
    let zle = |e: &str| Posudok::Odmietnuty(format!("podpis záložnou sadou: {e}; nič sa neinštaluje"));
    let Ok(text) = std::str::from_utf8(stav) else { return zle("stav kanála nie je text") };
    let nastavenie = |r: &str| r.trim().starts_with(NASTAV) || r.trim().starts_with(NASTAVENIA_CAS);
    if text.lines().any(nastavenie) || len_nastavenia(text) {
        return zle("platí len na vydanie, ktoré mení kľúče, nie na nastavenia");
    }
    let nove = match NoveKluce::zo_stavu(text) {
        Ok(n) => n,
        Err(e) => return zle(&format!("vydanie nemení kľúče – {e}")),
    };
    let v = nove.verejne();
    if v == kluce.hlavne {
        return Posudok::Nic("program už má kľúče, ktoré vydanie prináša".into());
    }
    if dvojpodpis::maju_spolocny(&v, &kluce.hlavne) || dvojpodpis::maju_spolocny(&v, &kluce.zalozne) {
        return zle("nová sada má spoločný kľúč s terajšou alebo so záložnou");
    }
    match posud_podpisany(stav, k) {
        Posudok::Novsia(b) => Posudok::ZmenaKlucov(b, nove),
        iny => iny,
    }
}

/// **H506:** nesie stiahnutý program kľúče, ktoré stav sľubuje? Verejné kľúče sú v programe ako text. Zachytí vydanie
/// zostavené omylom bez výmeny – krabička by po ňom ostala na starej sade.
pub fn over_nove_kluce(st: &balik::Stiahnuty, nove: &NoveKluce) -> Result<(), String> {
    let init = st.balik.subory.iter().position(|s| s.cesta == "init").and_then(|i| st.subory.get(i));
    let ma = |k: &str| init.is_some_and(|d| d.windows(k.len()).any(|w| w == k.as_bytes()));
    if ma(&nove.p384) && ma(&nove.slhdsa) {
        Ok(())
    } else {
        Err("balík nemá v programe kľúče, ktoré sľubuje stav kanála".into())
    }
}

/// Stav, ktorého podpis už platí: kanál, druh, procesor a či je verzia novšia.
fn posud_podpisany(stav: &[u8], k: &Krabicka<'_>) -> Posudok {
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
    if b.arch != k.arch {
        return Posudok::Nic(format!("verzia {} je pre {} (táto krabička {})", b.verzia, b.arch, k.arch));
    }
    if k.zlyhane.contains(&b.verzia) {
        return Posudok::Nic(format!("verzia {} tu predtým zlyhala – nenainštaluje sa", b.verzia));
    }
    // len novšia: iná verzia a neskorší známy čas zostavenia
    if b.verzia == k.verzia || b.cas == 0 || b.cas <= k.cas {
        return Posudok::Nic(format!(
            "verzia {} (čas {}) nie je novšia ako {} (čas {})",
            b.verzia, b.cas, k.verzia, k.cas
        ));
    }
    // H500: novšia ako bežiaca, ale staršia ako už raz prijatá (krabička beží zo staršieho programu na karte)
    if b.cas < k.najvyssi_cas {
        return Posudok::Odmietnuty(format!(
            "verzia {} (čas {}) je staršia ako už prijatá (čas {}) – starší stav kanála neplatí",
            b.verzia, b.cas, k.najvyssi_cas
        ));
    }
    Posudok::Novsia(b)
}

// ---------------------------------------------------------------------------------------------------------------
// H500: najvyššie prijaté časy (ochrana proti návratu k staršiemu podpísanému stavu)
// ---------------------------------------------------------------------------------------------------------------

/// **H500 – najvyššie časy, aké krabička prijala z overeného stavu kanála.** KLÍČ ich drží na 2. oddiele v dvoch kópiách
/// (`aktualizacia_pouzivatel::navrat`), takže prežijú aj návrat na program z karty. Hodnoty len rastú.
///
/// **Chýbajúci alebo poškodený záznam krabičku nezastaví:** číta sa ako nula, platí aspoň čas bežiaceho programu a záznam
/// vznikne znova pri najbližšom overenom stave.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Najvyssie {
    /// čas zostavenia verzie (`cas=` balíka pre túto krabičku)
    pub zostavenie: u64,
    /// čas vydania nastavení ([`NASTAVENIA_CAS`])
    pub nastavenia: u64,
}

impl Najvyssie {
    /// Časy zo stavu kanála – volať **len po overenom podpise**. Balík pre iný procesor sa neráta.
    pub fn zo_stavu(stav: &str, arch: &str) -> Najvyssie {
        Najvyssie {
            zostavenie: stav_z_textu(stav)
                .ok()
                .filter(|b| b.druh == "klic" && b.arch == arch)
                .map_or(0, |b| b.cas),
            nastavenia: NastaveniaKanala::z_textu(stav).map_or(0, |n| n.cas),
        }
    }

    /// Väčší z oboch časov po položkách.
    pub fn spoj(self, iny: Najvyssie) -> Najvyssie {
        Najvyssie {
            zostavenie: self.zostavenie.max(iny.zostavenie),
            nastavenia: self.nastavenia.max(iny.nastavenia),
        }
    }

    /// Smú sa použiť nastavenia zo stavu `stav`? Nie, keď sú staršie ako už prijaté. (Podpis overí
    /// [`nastavenia_zo_stavu`].)
    pub fn smu_nastavenia(&self, stav: &[u8]) -> bool {
        std::str::from_utf8(stav)
            .ok()
            .and_then(NastaveniaKanala::z_textu)
            .is_none_or(|n| n.cas >= self.nastavenia)
    }

    fn riadky(&self) -> String {
        format!("zostavenie={}\nnastavenia={}\n", self.zostavenie, self.nastavenia)
    }

    /// Text súboru záznamu – s kontrolným odtlačkom, aby sa poškodenie poznalo.
    pub fn do_textu(&self) -> String {
        let r = self.riadky();
        format!(
            "# ORCHIDEA – najvyššie prijaté časy kanála aktualizácií (H500). Nemeniť.\n{r}kontrola={}\n",
            balik::hex(&balik::odtlacok(r.as_bytes()))
        )
    }

    /// Záznam zo súboru; `None` – poškodený alebo neúplný.
    pub fn z_textu(t: &str) -> Option<Najvyssie> {
        let pole = |k: &str| t.lines().find_map(|r| r.strip_prefix(k)?.strip_prefix('='));
        let n = Najvyssie {
            zostavenie: pole("zostavenie")?.parse().ok()?,
            nastavenia: pole("nastavenia")?.parse().ok()?,
        };
        (pole("kontrola")? == balik::hex(&balik::odtlacok(n.riadky().as_bytes()))).then_some(n)
    }

    /// Záznam z oboch kópií: platí vyššia hodnota z tých, ktoré sú v poriadku; druhá hodnota = počet dobrých kópií.
    pub fn z_kopii(kopie: &[Option<String>]) -> (Najvyssie, usize) {
        kopie
            .iter()
            .filter_map(|k| Najvyssie::z_textu(k.as_deref()?))
            .fold((Najvyssie::default(), 0), |(n, i), k| (n.spoj(k), i + 1))
    }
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
    let mut subory = Vec::with_capacity(b.subory.len());
    for s in &b.subory {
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
    Ok(balik::Stiahnuty { balik: b.clone(), popis: b.do_textu().into_bytes(), subory })
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::aktualizacia::Subor;

    /// Pár kľúčov len pre skúšky (zo známych bajtov). Verejné texty ostanú v pamäti do konca behu.
    fn par(i: u8) -> (TajneKluce, VerejneKluce<'static>) {
        let t = TajneKluce::z_nahody(&[i.wrapping_mul(37).wrapping_add(11); dvojpodpis::NAHODA_KLUCOV_B]);
        let (p, s) = t.verejne();
        (t, VerejneKluce { p384: p.leak(), slhdsa: s.leak() })
    }

    fn podpis(t: &TajneKluce, stav: &[u8]) -> Option<String> {
        super::podpis(t, stav, &[3; 16])
    }

    /// Krabička s procesorom ARM64 bez záznamu o prijatých časoch.
    fn krabicka<'a>(verzia: &'a str, cas: u64, zlyhane: &'a [String]) -> Krabicka<'a> {
        Krabicka { arch: "aarch64", verzia, cas, najvyssi_cas: 0, zlyhane }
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
            posud(stav.as_bytes(), p, &v, &krabicka(verzia, cas, &[]))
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
        assert!(matches!(
            ps(&stav, Some("alg=ecdsa-p256-sha256\npodpis=00\n"), "aaa1111", 1000),
            Posudok::Odmietnuty(_)
        ));
        // zmenený bit v jednom aj v druhom podpise, len jeden podpis platný
        let (ec, slh) = dvojpodpis::rozober(&p).unwrap();
        let (mut ec2, mut slh2) = (ec, slh.clone());
        ec2[5] ^= 1;
        slh2[5000] ^= 1;
        for zly in [dvojpodpis::do_textu(&ec2, &slh), dvojpodpis::do_textu(&ec, &slh2)] {
            assert!(
                matches!(ps(&stav, Some(&zly), "aaa1111", 1000), Posudok::Odmietnuty(e) if e.contains("nesedí"))
            );
        }
        // podpis toho istého textu v inom kontexte (balík zberača) tu neplatí
        let iny_ucel = t.podpis(dvojpodpis::KONTEXT_BALIK, stav.as_bytes(), &[3; 16]).unwrap();
        assert!(matches!(ps(&stav, Some(&iny_ucel), "aaa1111", 1000), Posudok::Odmietnuty(_)));
        // rovnaká verzia, starší a rovnaký čas → nič
        assert!(matches!(ps(&stav, Some(&p), "bbb2222", 1000), Posudok::Nic(_)));
        assert!(matches!(ps(&stav, Some(&p), "ccc3333", 2000), Posudok::Nic(_)));
        assert!(matches!(ps(&stav, Some(&p), "ccc3333", 3000), Posudok::Nic(_)));
        // zlyhaná verzia → nič
        let z = posud(stav.as_bytes(), Some(&p), &v, &krabicka("aaa1111", 1000, &["bbb2222".into()]));
        assert!(matches!(z, Posudok::Nic(e) if e.contains("zlyhala")));
        // iný procesor → nič
        let arm = Krabicka { arch: "arm", ..krabicka("aaa1111", 1000, &[]) };
        assert!(matches!(posud(stav.as_bytes(), Some(&p), &v, &arm), Posudok::Nic(_)));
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

    /// Kľúče kanála v programe: cudzí podpis nimi neprejde; kým nie sú vyplnené, kanál nič neprijme a povie prečo.
    #[test]
    fn h500_kluce_kanala() {
        let (t, _) = par(3);
        let stav = stav_z_popisu(&balik("bbb2222", 2000, b"KLIC"));
        let p = podpis(&t, stav.as_bytes()).unwrap();
        assert!(over(stav.as_bytes(), &p, VEREJNY_KLUC).is_err());
        let k = krabicka("aaa1111", 1000, &[]);
        let prazdne = VerejneKluce { p384: "", slhdsa: "" };
        assert!(matches!(
            posud(stav.as_bytes(), Some(&p), &prazdne, &k),
            Posudok::Odmietnuty(e) if e.contains("nie sú v programe nastavené")
        ));
        assert!(nastavenia_zo_stavu(stav.as_bytes(), Some(&p), &prazdne).is_err());
        assert_eq!(subor_vydania("klic", "aarch64", "usr/share/a.b"), "klic-aarch64--usr--share--a.b");
        assert!(adresa(STAV).ends_with("/releases/download/pouzivatel-stabilne/stav-pouzivatel.txt"));
    }

    /// **H500:** krabička beží zo staršieho programu na karte (čas 1000), ale už raz prijala verziu s časom 3000 –
    /// podpísaný stav medzi nimi odmietne, ten istý a novší prijme; bez záznamu platí aspoň čas programu.
    #[test]
    fn h500_starsi_stav_po_navrate() {
        let (t, v) = par(7);
        let stav = |verzia: &str, cas: u64| {
            let s = stav_z_popisu(&balik(verzia, cas, b"KLIC"));
            let p = podpis(&t, s.as_bytes()).unwrap();
            (s, p)
        };
        let (bbb, ccc, ddd) = (stav("bbb2222", 2000), stav("ccc3333", 3000), stav("ddd4444", 4000));
        let ps = |(s, p): &(String, String), cas: u64, najvyssi_cas: u64| {
            let k = Krabicka { najvyssi_cas, ..krabicka("aaa1111", cas, &[]) };
            posud(s.as_bytes(), Some(p), &v, &k)
        };
        assert!(
            matches!(ps(&bbb, 1000, 3000), Posudok::Odmietnuty(e) if e.contains("staršia ako už prijatá"))
        );
        assert!(
            matches!(ps(&ccc, 1000, 3000), Posudok::Novsia(_)),
            "tá istá verzia sa smie nainštalovať znova"
        );
        assert!(matches!(ps(&ddd, 1000, 3000), Posudok::Novsia(_)));
        // bežiaca verzia je novšia ako stav – bežné „nič nové“, nie odmietnutie
        assert!(matches!(ps(&bbb, 3000, 3000), Posudok::Nic(_)));
        // bez záznamu (chýba, poškodený): krabička sa nezasekne, platí čas programu
        assert!(matches!(ps(&bbb, 1000, 0), Posudok::Novsia(_)));
        assert!(matches!(ps(&bbb, 2000, 0), Posudok::Nic(_)));
    }

    /// **H500:** záznam najvyšších časov – tam a späť, poškodenie, dve kópie, hodnoty len rastú; nastavenia.
    #[test]
    fn h500_zaznam_najvyssich_casov() {
        let n = Najvyssie { zostavenie: 1_798_700_000, nastavenia: 1_798_000_000 };
        let t = n.do_textu();
        assert_eq!(Najvyssie::z_textu(&t), Some(n));
        for zly in [
            t.replace("1798700000", "1798700001"),
            t.replace("nastavenia=", "nastavenie="),
            t[..t.len() / 2].to_string(),
            t.replace("kontrola=", "kontrola=0"),
            String::new(),
        ] {
            assert_eq!(Najvyssie::z_textu(&zly), None, "{zly}");
        }
        let mensi = Najvyssie { zostavenie: 5, nastavenia: 1_799_000_000 };
        let spolu = Najvyssie { zostavenie: n.zostavenie, nastavenia: mensi.nastavenia };
        let zla = Some("nic".to_string());
        assert_eq!(Najvyssie::z_kopii(&[Some(t.clone()), Some(mensi.do_textu())]), (spolu, 2));
        assert_eq!(Najvyssie::z_kopii(&[zla.clone(), Some(t)]), (n, 1), "jedna kópia poškodená");
        assert_eq!(Najvyssie::z_kopii(&[zla, None]), (Najvyssie::default(), 0));
        // časy zo stavu: balík pre iný procesor sa neráta, nastavenia áno
        let nast = NastaveniaKanala { cas: 77, ..NastaveniaKanala::default() };
        let s = stav_s_nastaveniami(Some(&stav_z_popisu(&balik("bbb2222", 2000, b"K"))), &nast);
        assert_eq!(Najvyssie::zo_stavu(&s, "aarch64"), Najvyssie { zostavenie: 2000, nastavenia: 77 });
        assert_eq!(Najvyssie::zo_stavu(&s, "arm"), Najvyssie { zostavenie: 0, nastavenia: 77 });
        assert_eq!(Najvyssie::zo_stavu("nezmysel", "arm"), Najvyssie::default());
        // staršie nastavenia nie, rovnaké (obnova po strate súboru), novšie a žiadne áno
        let z = |nastavenia| Najvyssie { zostavenie: 0, nastavenia };
        assert!(!z(78).smu_nastavenia(s.as_bytes()));
        assert!(z(77).smu_nastavenia(s.as_bytes()) && z(0).smu_nastavenia(s.as_bytes()));
        assert!(z(78).smu_nastavenia(b"kanal=pouzivatel-stabilne\n"));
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
            posud(stav.as_bytes(), Some(&p), &v, &krabicka("aaa1111", 1000, &[])),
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
            posud(oba.as_bytes(), Some(&p2), &v, &krabicka("aaa1111", 1000, &[])),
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
        assert!(nastavenia_zo_suboru("hlasenia_suhrn_dni=32\n").unwrap_err().contains("riadok 1"));
        assert!(nastavenia_zo_suboru("nieco=1\n").is_err());
        assert!(nastavenia_zo_suboru("bez rovnasa\n").is_err());
        // uložený text na krabičke tam a späť
        assert_eq!(NastaveniaKanala::z_textu(&n.riadky()).unwrap(), n);
        assert_eq!(NastaveniaKanala::z_textu("nastav hlasenia_suhrn_dni=3\n"), None, "bez času neplatí");
    }

    /// **H506:** sada kľúčov a meno jej súboru podpisu idú vždy spolu (`docs/dvojpodpis.md`, Výmena kľúčov). Keď táto skúška
    /// zlyhá po zmene [`VEREJNY_KLUC`], zmeň aj [`PODPIS`] na meno, ktoré ešte nebolo, a sem pripíš nový riadok.
    #[test]
    fn h506_sada_a_subor_podpisu() {
        const POUZITE: [(&str, &str); 1] = [("dfd6-165d-f929-376e", "stav-pouzivatel.podpis")];
        let terajsia = (dvojpodpis::odtlacok_klucov(VEREJNY_KLUC), PODPIS);
        assert_eq!((terajsia.0.as_str(), terajsia.1), POUZITE[POUZITE.len() - 1]);
        for (i, a) in POUZITE.iter().enumerate() {
            assert!(POUZITE[..i].iter().all(|b| a.0 != b.0 && a.1 != b.1), "{a:?}: sada alebo meno už boli");
        }
    }

    /// **H503:** kľúče vyplnené v programe sú platné (malé číslice, bod na krivke) – preklep zastaví už skúška, nie až
    /// krabička, ktorá by neprijala žiadnu aktualizáciu. Popis do denníka má odtlačok.
    #[test]
    fn h503_verejny_kluc_v_programe() {
        if VEREJNY_KLUC.nastavene() {
            assert_eq!(dvojpodpis::skontroluj_kluce(VEREJNY_KLUC), Ok(()), "VEREJNY_KLUC v kanal.rs");
        }
        println!("{}", popis_klucov(VEREJNY_KLUC));
        assert!(popis_klucov(&VerejneKluce { p384: "", slhdsa: "" }).contains("ešte nie sú"));
        let k = dvojpodpis::SKUSOBNE_KLUCE;
        let t = popis_klucov(&k);
        assert!(t.ends_with(&dvojpodpis::odtlacok_klucov(&k)) && !t.contains("NEPLATIA"), "{t}");
        let zly = k.p384.replacen("044f", "044e", 1);
        assert!(popis_klucov(&VerejneKluce { p384: &zly, ..k }).contains("NEPLATIA"));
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

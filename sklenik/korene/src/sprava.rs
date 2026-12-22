//! **H363 – vzdialená správa krabičiek mimo LAN** (vlastník 22. 12. 2026: „možnosť resetu všetkých nastavení
//! a upload nových nastavení … vzdialená správa“).
//!
//! Krabička u používateľa (`rezim=pouzivatel`) si raz za 24 h sťahuje podpísaný stav kanála H350
//! (`stav-pouzivatel.txt` + `.podpis`). Stav môže okrem balíka a nastavení H360 niesť **príkazy** – podpísané riadky
//!
//! ```text
//! pre <pseudonym|*> prikaz <meno> [kľúč=hodnota …] id=<číslo> plati_do=<sekundy od 1970>
//! ```
//!
//! - **Adresovanie:** pseudonym 8 B (16 šestnástkových znakov) z čiernej skrinky H357 – ten istý, ktorý vlastník
//!   vidí v hláseniach H360; `*` = všetky krabičky kanála. Príkaz pre inú krabičku sa ticho preskočí.
//! - **Biely zoznam príkazov** ([`MenoPrikazu`]) – žiadne skripty ani ľubovoľné súbory; hodnoty len z bieleho zoznamu
//!   kľúčov ([`povoleny_kluc`]) a v medziach.
//! - **Raz:** vykonané id sa uložia na 2. oddiel ([`Vykonane`]); id pod hranicou prečistených záznamov tiež neplatí
//!   – starý podpísaný príkaz sa nedá prehrať znova ani po zmazaní záznamu.
//! - **Len pred `plati_do`** a najviac [`NAJDLHSIA_PLATNOST_S`] dopredu (podpis s platnosťou na roky neprejde).
//! - **Len s platným podpisom** vlastníka (ten istý kľúč a oblasť ako kanál H350 – [`crate::kanal::over`]).
//!
//! Žiadny nový otvorený port: krabička nič nepočúva, príkazy prídu len v stave, ktorý si aj tak sťahuje (GET).
//! Výsledok ide do čiernej skrinky a do najbližšieho súhrnu H360 (`prikaz id=… meno=… vysledok=…`).
//! Zapojenie do KLÍČA: `sklenik/klic/src/vzdialena_sprava.rs`; nástroj vlastníka `orchidea-zberac --kanal-prikaz`;
//! postup `docs/vzdialena-sprava.md`.

use crate::kanal::{self, DruhNastavenia};
use std::collections::BTreeMap;

/// Predpona riadku príkazu v stave kanála.
pub const PRE: &str = "pre ";
/// Adresát „všetky krabičky kanála“.
pub const VSETKY: &str = "*";
/// Najviac príkazov v jednom stave (zvyšok sa odmietne – ochrana pamäte a času).
pub const NAJVIAC_PRIKAZOV: usize = 64;
/// Najviac kľúčov v jednom príkaze.
pub const NAJVIAC_HODNOT: usize = 32;
/// Platnosť príkazu najviac toľko dopredu (31 dní) – krabička príkaz s dlhšou platnosťou odmietne.
pub const NAJDLHSIA_PLATNOST_S: u64 = 31 * 86_400;
/// Predvolená platnosť príkazu z nástroja vlastníka (7 dní – krabička kanál pozerá raz za 24 h).
pub const PREDVOLENA_PLATNOST_S: u64 = 7 * 86_400;
/// Hodiny pred týmto časom (1. 12. 2025) nie sú platné (bez SNTP) – príkaz počká.
pub const PLATNE_HODINY_OD: u64 = 1_764_547_200;
/// Najviac záznamov vykonaných príkazov na krabičke (staršie prečistí – hranica id rastie).
pub const NAJVIAC_ZAZNAMOV: usize = 128;
/// Záznam ostáva ešte toľko po `plati_do` (rezerva na hodiny krabičky), potom ho nahradí hranica id.
pub const DOZIVOTIE_ZAZNAMU_S: u64 = 2 * 86_400;

/// Povolené príkazy (biely zoznam).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MenoPrikazu {
    /// zmení jednotlivé kľúče (ostatné ostávajú)
    Nastav,
    /// vráti voľby Domova a TV a nastavenia správy na predvolené – **nikdy** IPTV, párovanie S3, obec ani súhlas
    /// s hláseniami ([`CHRANENE`])
    ResetNastaveni,
    /// reštart Domova – len mimo filmu
    RestartDomova,
    /// reštart krabičky – len mimo filmu, v okne nečinnosti
    RestartKrabicky,
    /// súhrn H360 hneď (nečaká na interval)
    OdosliHlasenieTeraz,
    /// úplná sada nastavení správy (kľúč, ktorý chýba, má predvolenú hodnotu; kľúče Domova sa len zapíšu)
    NahrajNastavenia,
}

/// Všetky príkazy (poradie dokumentácie).
pub const PRIKAZY: [MenoPrikazu; 6] = [
    MenoPrikazu::Nastav,
    MenoPrikazu::ResetNastaveni,
    MenoPrikazu::RestartDomova,
    MenoPrikazu::RestartKrabicky,
    MenoPrikazu::OdosliHlasenieTeraz,
    MenoPrikazu::NahrajNastavenia,
];

impl MenoPrikazu {
    /// Slovo v riadku príkazu.
    pub fn slovo(self) -> &'static str {
        match self {
            MenoPrikazu::Nastav => "nastav",
            MenoPrikazu::ResetNastaveni => "reset_nastaveni",
            MenoPrikazu::RestartDomova => "restart_domova",
            MenoPrikazu::RestartKrabicky => "restart_krabicky",
            MenoPrikazu::OdosliHlasenieTeraz => "odosli_hlasenie_teraz",
            MenoPrikazu::NahrajNastavenia => "nahraj_nastavenia",
        }
    }

    /// Príkaz zo slova (len biely zoznam).
    pub fn zo_slova(t: &str) -> Option<MenoPrikazu> {
        PRIKAZY.into_iter().find(|p| p.slovo() == t)
    }

    /// Nesie príkaz hodnoty `kľúč=hodnota`? (`nastav` a `nahraj_nastavenia` aspoň jednu, ostatné žiadnu.)
    pub fn s_hodnotami(self) -> bool {
        matches!(self, MenoPrikazu::Nastav | MenoPrikazu::NahrajNastavenia)
    }
}

/// Údaje, ktoré `reset_nastaveni` nikdy nezmaže (zoznam pre dokumentáciu a skúšky KLÍČA).
pub const CHRANENE: [&str; 4] = ["iptv", "s3_parovanie", "obec", "hlasenia_von"];

/// Kde kľúč platí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiestoKluca {
    /// voľba Domova na karte (`DOMOV/nastavenia-*`) – zapíše sa tam (používateľ ju môže na TV zmeniť), Domov sa
    /// potom reštartuje (mimo filmu)
    Domov,
    /// prekryv nastavení zo SKLENIK.TXT (súbor správy na 2. oddiele) – SKLENIK.TXT sa nemení
    Prekryv,
    /// pravidlá hlásení H360 (prekryv má prednosť pred spoločnými nastaveniami kanála)
    Hlasenia,
}

/// **Nové kľúče správy** (okrem kľúčov hlásení H360 – [`kanal::POVOLENE`]): kľúč, druh a medze, miesto.
pub const KLUCE_SPRAVY: [(&str, DruhNastavenia, MiestoKluca); 7] = [
    // šetrič Domova „Zapnúť po“ (minúty – voľby obrazovky `orchidea_tv::nastavenia::SETRIC_PO_MIN`)
    ("setric_po_min", DruhNastavenia::Volba(&["1", "3", "5", "10", "15", "30", "60"]), MiestoKluca::Domov),
    // server médií (S3) hneď po štarte (H340 `s3_po_starte`)
    ("s3_po_starte", DruhNastavenia::AnoNie, MiestoKluca::Domov),
    // SKLENIK.TXT `zhasni=` a `vypni=` (minúty, 0 = nikdy; R158)
    ("zhasni_min", DruhNastavenia::Cislo(0, 1440), MiestoKluca::Prekryv),
    ("vypni_min", DruhNastavenia::Cislo(0, 1440), MiestoKluca::Prekryv),
    // H351 obnova televízora pri filme
    ("obnova_filmu", DruhNastavenia::Volba(&["podla_filmu", "60", "50"]), MiestoKluca::Prekryv),
    // H349 novinka – iná zvuková stopa bez nového prehrávača
    ("zvuk_bez_restartu", DruhNastavenia::AnoNie, MiestoKluca::Prekryv),
    // H347 strop rýchlosti linky
    ("siet_rychlost", DruhNastavenia::Volba(&["auto", "100", "1000"]), MiestoKluca::Prekryv),
];

/// Kľúč z bieleho zoznamu správy: (druh, miesto). Kľúče hlásení H360 ([`kanal::POVOLENE`]) majú miesto
/// [`MiestoKluca::Hlasenia`].
pub fn povoleny_kluc(k: &str) -> Option<(DruhNastavenia, MiestoKluca)> {
    KLUCE_SPRAVY
        .iter()
        .find(|(p, ..)| *p == k)
        .map(|(_, d, m)| (*d, *m))
        .or_else(|| kanal::POVOLENE.iter().find(|(p, _)| *p == k).map(|(_, d)| (*d, MiestoKluca::Hlasenia)))
}

/// Overí kľúč a hodnotu správy (biely zoznam, medze); vráti normalizovanú hodnotu.
pub fn over_kluc(k: &str, v: &str) -> Result<String, String> {
    let k = k.trim();
    let Some((druh, _)) = povoleny_kluc(k) else {
        return Err(format!("{k}: nie je v bielom zozname vzdialenej správy"));
    };
    kanal::over_hodnotu(k, druh, v)
}

/// Adresát príkazu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Adresat {
    /// všetky krabičky kanála (`*`)
    Vsetky,
    /// jedna krabička podľa pseudonymu (16 šestnástkových znakov, malé písmená)
    Krabicka(String),
}

impl Adresat {
    /// Patrí príkaz krabičke s pseudonymom `pseudonym`? Neplatný pseudonym krabičky dostane len `*`.
    pub fn pre(&self, pseudonym: &str) -> bool {
        match self {
            Adresat::Vsetky => true,
            Adresat::Krabicka(p) => crate::hlasenia::je_pseudonym(pseudonym) && p == pseudonym,
        }
    }

    /// Text v riadku príkazu.
    pub fn text(&self) -> &str {
        match self {
            Adresat::Vsetky => VSETKY,
            Adresat::Krabicka(p) => p,
        }
    }

    /// Adresát z textu (`*` alebo pseudonym; veľké písmená sa zmenšia).
    pub fn z_textu(t: &str) -> Result<Adresat, String> {
        let t = t.trim();
        if t == VSETKY {
            return Ok(Adresat::Vsetky);
        }
        let p = t.to_ascii_lowercase();
        if crate::hlasenia::je_pseudonym(&p) {
            Ok(Adresat::Krabicka(p))
        } else {
            Err(format!("adresát „{t}“: má byť * alebo pseudonym (16 šestnástkových znakov)"))
        }
    }
}

/// Jeden príkaz vzdialenej správy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prikaz {
    pub pre: Adresat,
    pub meno: MenoPrikazu,
    /// overené hodnoty (len pri `nastav` a `nahraj_nastavenia`)
    pub hodnoty: BTreeMap<String, String>,
    /// jednorazové číslo (nástroj dáva rastúce – sekundy vydania)
    pub id: u64,
    /// platí do (sekundy od 1970)
    pub plati_do: u64,
}

impl Prikaz {
    /// Príkaz z riadku `pre <adresát> prikaz <meno> [k=v …] id=<n> plati_do=<s>`; všetko sa overí (biely zoznam,
    /// medze, povinné polia, žiadne opakované kľúče).
    pub fn z_riadku(r: &str) -> Result<Prikaz, String> {
        let s: Vec<&str> = r.split_whitespace().collect();
        if s.len() > NAJVIAC_HODNOT + 6 {
            return Err("príkaz má priveľa polí".into());
        }
        let [pre, adresat, prikaz, meno, zvysok @ ..] = &s[..] else {
            return Err("príkaz má tvar: pre <pseudonym|*> prikaz <meno> … id=<n> plati_do=<s>".into());
        };
        if *pre != PRE.trim() || *prikaz != "prikaz" {
            return Err("príkaz má tvar: pre <pseudonym|*> prikaz <meno> … id=<n> plati_do=<s>".into());
        }
        let pre = Adresat::z_textu(adresat)?;
        let meno =
            MenoPrikazu::zo_slova(meno).ok_or_else(|| format!("príkaz „{meno}“ nie je v bielom zozname"))?;
        let (mut id, mut plati_do) = (None, None);
        let mut hodnoty = BTreeMap::new();
        for p in zvysok {
            let (k, v) = p.split_once('=').ok_or_else(|| format!("„{p}“: chýba „=“"))?;
            match k {
                "id" | "plati_do" => {
                    let n: u64 = v.parse().map_err(|_| format!("{k}={v}: má byť celé číslo"))?;
                    let pole = if k == "id" { &mut id } else { &mut plati_do };
                    if pole.replace(n).is_some() {
                        return Err(format!("{k} dvakrát"));
                    }
                }
                _ => {
                    let h = over_kluc(k, v)?;
                    if hodnoty.insert(k.to_string(), h).is_some() {
                        return Err(format!("{k} dvakrát"));
                    }
                }
            }
        }
        let id = id.filter(|&n| n > 0).ok_or("chýba id=<číslo> (väčšie ako 0)")?;
        let plati_do = plati_do.ok_or("chýba plati_do=<sekundy od 1970>")?;
        if meno.s_hodnotami() && hodnoty.is_empty() {
            return Err(format!("{} potrebuje aspoň jedno kľúč=hodnota", meno.slovo()));
        }
        if !meno.s_hodnotami() && !hodnoty.is_empty() {
            return Err(format!("{} nemá hodnoty", meno.slovo()));
        }
        Ok(Prikaz { pre, meno, hodnoty, id, plati_do })
    }

    /// Riadok do stavu kanála.
    pub fn riadok(&self) -> String {
        let mut t = format!("{PRE}{} prikaz {}", self.pre.text(), self.meno.slovo());
        for (k, v) in &self.hodnoty {
            t.push_str(&format!(" {k}={v}"));
        }
        t.push_str(&format!(" id={} plati_do={}", self.id, self.plati_do));
        t
    }
}

/// Je riadok stavu riadkom príkazu?
pub fn je_riadok_prikazu(r: &str) -> bool {
    r.trim_start().starts_with(PRE)
}

/// Príkazy z textu stavu: (platné, chyby). Najviac [`NAJVIAC_PRIKAZOV`]; zvyšok a pokazené riadky sú chyby
/// (len do denníka – nič sa nevykoná).
pub fn prikazy_z_textu(t: &str) -> (Vec<Prikaz>, Vec<String>) {
    let (mut v, mut chyby) = (Vec::new(), Vec::new());
    for r in t.lines().filter(|r| je_riadok_prikazu(r)) {
        if v.len() + chyby.len() >= NAJVIAC_PRIKAZOV {
            chyby.push(format!("priveľa príkazov (najviac {NAJVIAC_PRIKAZOV}) – ďalšie sa preskočia"));
            break;
        }
        match Prikaz::z_riadku(r) {
            Ok(p) => v.push(p),
            Err(e) => chyby.push(e),
        }
    }
    (v, chyby)
}

/// **Príkazy z podpísaného stavu kanála** – len pri platnom podpise kľúčom `kluc` a riadku `kanal=` H350; inak chyba
/// a **nič** sa nevykoná. `Ok((príkazy, chyby riadkov))`.
pub fn prikazy_zo_stavu(
    stav: &[u8],
    podpis: Option<&str>,
    kluc: &str,
) -> Result<(Vec<Prikaz>, Vec<String>), String> {
    let p = podpis.ok_or("stav bez podpisu – príkazy neplatia")?;
    kanal::over(stav, p, kluc).map_err(|e| format!("podpis stavu kanála ✗ – {e}; príkazy neplatia"))?;
    let t = std::str::from_utf8(stav).map_err(|_| "stav kanála nie je text".to_string())?;
    kanal::over_kanal(t)?;
    Ok(prikazy_z_textu(t))
}

/// Najbližšie id pre nový príkaz: väčšie ako všetky v starom stave a aspoň `teraz` (id len rastú – krabička
/// pamätá hranicu).
pub fn dalsie_id(stary: Option<&str>, teraz: u64) -> u64 {
    let max = stary.map_or(0, |t| prikazy_z_textu(t).0.iter().map(|p| p.id).max().unwrap_or(0));
    teraz.max(max + 1)
}

/// Stav kanála s pridaným príkazom: zo `stary` ostane všetko (balík, nastavenia H360, ostatné príkazy) okrem
/// príkazov, ktorým už vypršala platnosť (`teraz`); na koniec sa pridá `p`. Bez starého stavu vznikne stav len
/// s príkazom.
pub fn stav_s_prikazom(stary: Option<&str>, p: &Prikaz, teraz: u64) -> String {
    let mut t = match stary {
        Some(s) => s
            .lines()
            .filter(|r| !je_riadok_prikazu(r) || Prikaz::z_riadku(r).is_ok_and(|x| x.plati_do >= teraz))
            .map(|r| format!("{r}\n"))
            .collect::<String>(),
        None => format!(
            "# ORCHIDEA – kanál obrazu u používateľa: vzdialená správa (H363)\nkanal={}\n",
            kanal::KANAL
        ),
    };
    t.push_str(&p.riadok());
    t.push('\n');
    t
}

/// Platné príkazy zo `stary` (ešte nevypršali) pripíše k novému stavu `novy` (nový balík – príkazy nezaniknú).
pub fn prenes_prikazy(novy: &str, stary: &str, teraz: u64) -> String {
    let mut t = novy.lines().filter(|r| !je_riadok_prikazu(r)).map(|r| format!("{r}\n")).collect::<String>();
    for p in prikazy_z_textu(stary).0.into_iter().filter(|p| p.plati_do >= teraz) {
        t.push_str(&p.riadok());
        t.push('\n');
    }
    t
}

// ---------------------------------------------------------------------------------------------------------------
// krabička: vykonané príkazy a rozhodnutie
// ---------------------------------------------------------------------------------------------------------------

/// Záznam vykonaného (alebo definitívne odmietnutého) príkazu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zaznam {
    pub plati_do: u64,
    /// kedy sa vybavil (sekundy od 1970)
    pub cas: u64,
    pub prikaz: String,
    /// jedno slovo (`ok`, `vyprsal`, `chyba_zapisu` …)
    pub vysledok: String,
}

/// **Vykonané príkazy** na krabičke (2. oddiel): id pod [`Vykonane::hranica`] alebo so záznamom sa už nevykonajú.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Vykonane {
    /// každé id ≤ hranica je vybavené (prečistené záznamy)
    pub hranica: u64,
    pub zaznamy: BTreeMap<u64, Zaznam>,
}

/// Slovo výsledku: len `a-z 0-9 _` (nič iné do hlásenia ani súboru).
pub fn slovo_vysledku(v: &str) -> String {
    let s: String = v
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .take(40)
        .collect();
    if s.is_empty() { "nic".into() } else { s }
}

impl Vykonane {
    /// Bol príkaz s týmto id už vybavený?
    pub fn bol(&self, id: u64) -> bool {
        id <= self.hranica || self.zaznamy.contains_key(&id)
    }

    /// Zapíše výsledok príkazu.
    pub fn zapis(&mut self, p: &Prikaz, cas: u64, vysledok: &str) {
        self.zaznamy.insert(
            p.id,
            Zaznam {
                plati_do: p.plati_do,
                cas,
                prikaz: p.meno.slovo().to_string(),
                vysledok: slovo_vysledku(vysledok),
            },
        );
    }

    /// Prečistí záznamy dávno po platnosti (a nad [`NAJVIAC_ZAZNAMOV`] najstaršie id) – ich id prejde do hranice.
    pub fn precisti(&mut self, teraz: u64) {
        let stare: Vec<u64> = self
            .zaznamy
            .iter()
            .filter(|(_, z)| z.plati_do.saturating_add(DOZIVOTIE_ZAZNAMU_S) < teraz)
            .map(|(id, _)| *id)
            .collect();
        for id in stare {
            self.zaznamy.remove(&id);
            self.hranica = self.hranica.max(id);
        }
        while self.zaznamy.len() > NAJVIAC_ZAZNAMOV {
            let Some((id, _)) = self.zaznamy.pop_first() else { break };
            self.hranica = self.hranica.max(id);
        }
        // záznamy pod hranicou sú zbytočné
        let h = self.hranica;
        self.zaznamy.retain(|id, _| *id > h);
    }

    /// Riadky do hlásenia: príkazy vybavené od `od` (sekundy od 1970).
    pub fn na_hlasenie(&self, od: u64) -> Vec<String> {
        self.zaznamy
            .iter()
            .filter(|(_, z)| z.cas >= od)
            .map(|(id, z)| format!("prikaz id={id} meno={} vysledok={}", z.prikaz, z.vysledok))
            .collect()
    }

    /// Text súboru na krabičke.
    pub fn text(&self) -> String {
        let mut t = format!(
            "# ORCHIDEA – vybavené príkazy vzdialenej správy (H363). Nemeniť – id pod hranicou sa nevykonajú.\n\
             hranica={}\n",
            self.hranica
        );
        for (id, z) in &self.zaznamy {
            t.push_str(&format!(
                "id={id} plati_do={} cas={} prikaz={} vysledok={}\n",
                z.plati_do, z.cas, z.prikaz, z.vysledok
            ));
        }
        t
    }

    /// Zo súboru (pokazené riadky sa preskočia).
    pub fn z_textu(t: &str) -> Vykonane {
        let mut v = Vykonane::default();
        for r in t.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')) {
            if let Some(h) = r.strip_prefix("hranica=") {
                v.hranica = v.hranica.max(h.trim().parse().unwrap_or(0));
                continue;
            }
            let pole = |k: &str| r.split_whitespace().find_map(|p| p.strip_prefix(k)?.strip_prefix('='));
            let cislo = |k: &str| pole(k).and_then(|x| x.parse::<u64>().ok());
            if let (Some(id), Some(plati_do), Some(cas), Some(prikaz), Some(vysledok)) =
                (cislo("id"), cislo("plati_do"), cislo("cas"), pole("prikaz"), pole("vysledok"))
            {
                v.zaznamy.insert(
                    id,
                    Zaznam {
                        plati_do,
                        cas,
                        prikaz: slovo_vysledku(prikaz),
                        vysledok: slovo_vysledku(vysledok),
                    },
                );
            }
        }
        v
    }
}

/// Rozhodnutie nad príkazom zo stavu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rozhodnutie {
    /// príkaz pre inú krabičku – nič (ani riadok)
    InaKrabicka,
    /// už vybavený (id so záznamom alebo pod hranicou) – nič (stav visí vo vydaní ďalšie dni)
    UzVybaveny,
    /// hodiny krabičky ešte nie sú platné – počká
    Pockaj,
    /// platnosť vypršala – vybavené ako `vyprsal` (nevykoná sa nikdy)
    Vyprsal,
    /// `plati_do` priďaleko dopredu – vybavené ako odmietnuté
    PrilisDlhaPlatnost,
    /// vykonať
    Vykonaj,
}

/// **Posúdi príkaz** pre krabičku s pseudonymom `pseudonym` v čase `teraz` (sekundy od 1970).
pub fn posud(p: &Prikaz, pseudonym: &str, teraz: u64, v: &Vykonane) -> Rozhodnutie {
    if !p.pre.pre(pseudonym) {
        return Rozhodnutie::InaKrabicka;
    }
    if v.bol(p.id) {
        return Rozhodnutie::UzVybaveny;
    }
    if teraz < PLATNE_HODINY_OD {
        return Rozhodnutie::Pockaj;
    }
    if p.plati_do < teraz {
        return Rozhodnutie::Vyprsal;
    }
    if p.plati_do > teraz.saturating_add(NAJDLHSIA_PLATNOST_S) {
        return Rozhodnutie::PrilisDlhaPlatnost;
    }
    Rozhodnutie::Vykonaj
}

// ---------------------------------------------------------------------------------------------------------------
// prekryv nastavení (súbor správy na 2. oddiele)
// ---------------------------------------------------------------------------------------------------------------

/// Text súboru prekryvu (riadky `kľúč=hodnota` – len kľúče [`MiestoKluca::Prekryv`] a [`MiestoKluca::Hlasenia`]).
pub fn prekryv_do_textu(p: &BTreeMap<String, String>) -> String {
    let mut t = String::from(
        "# ORCHIDEA – nastavenia vzdialenej správy (H363) z podpísaného kanála; prednosť pred SKLENIK.TXT.\n\
         # Zmazanie = predvolené (SKLENIK.TXT a nastavenia hlásení H360).\n",
    );
    for (k, v) in p {
        t.push_str(&format!("{k}={v}\n"));
    }
    t
}

/// Prekryv zo súboru – každý riadok sa znova overí (biely zoznam, medze); kľúče Domova sa sem nepíšu.
pub fn prekryv_z_textu(t: &str) -> BTreeMap<String, String> {
    t.lines()
        .map(str::trim)
        .filter(|r| !r.is_empty() && !r.starts_with('#'))
        .filter_map(|r| r.split_once('='))
        .filter(|(k, _)| povoleny_kluc(k.trim()).is_some_and(|(_, m)| m != MiestoKluca::Domov))
        .filter_map(|(k, v)| Some((k.trim().to_string(), over_kluc(k, v).ok()?)))
        .collect()
}

/// Rozdelí hodnoty príkazu: (kľúče Domova, kľúče prekryvu vrátane hlásení).
pub fn rozdel(h: &BTreeMap<String, String>) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    h.iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .partition(|(k, _)| povoleny_kluc(k).is_some_and(|(_, m)| m == MiestoKluca::Domov))
}

/// Súbor vlastníka (`kľúč=hodnota`, komentáre `#`) pre `nahraj_nastavenia` → overené dvojice; prvá chyba = chyba.
pub fn nastavenia_zo_suboru(t: &str) -> Result<BTreeMap<String, String>, String> {
    let mut v = BTreeMap::new();
    for (i, r) in t.lines().enumerate() {
        let r = r.trim().trim_start_matches('\u{feff}');
        if r.is_empty() || r.starts_with('#') {
            continue;
        }
        let (k, h) = r.split_once('=').ok_or_else(|| format!("riadok {}: chýba „=“", i + 1))?;
        let h = over_kluc(k, h).map_err(|e| format!("riadok {}: {e}", i + 1))?;
        if v.insert(k.trim().to_string(), h).is_some() {
            return Err(format!("riadok {}: {} dvakrát", i + 1, k.trim()));
        }
    }
    if v.len() > NAJVIAC_HODNOT {
        return Err(format!("priveľa kľúčov (najviac {NAJVIAC_HODNOT})"));
    }
    Ok(v)
}

#[cfg(test)]
mod skusky {
    use super::*;

    const P: &str = "0123456789abcdef";
    const Q: &str = "fedcba9876543210";
    const T: u64 = 1_797_900_000;

    fn par(i: u8) -> ([u8; 32], String) {
        kanal::par_klucov(&[i.wrapping_mul(41).wrapping_add(7); 40])
    }

    fn prikaz(pre: &str, meno: &str, hodnoty: &str, id: u64, plati_do: u64) -> Prikaz {
        let h = if hodnoty.is_empty() { String::new() } else { format!(" {hodnoty}") };
        Prikaz::z_riadku(&format!("pre {pre} prikaz {meno}{h} id={id} plati_do={plati_do}")).unwrap()
    }

    /// **H363:** adresovanie – vlastný pseudonym a `*` áno, iný pseudonym nie; neplatný pseudonym krabičky len `*`.
    #[test]
    fn h363_adresovanie() {
        let v = Vykonane::default();
        let moj = prikaz(P, "restart_domova", "", 5, T + 60);
        assert_eq!(posud(&moj, P, T, &v), Rozhodnutie::Vykonaj);
        assert_eq!(posud(&moj, Q, T, &v), Rozhodnutie::InaKrabicka, "pseudonym inej krabičky → nič");
        let vsetky = prikaz("*", "odosli_hlasenie_teraz", "", 6, T + 60);
        assert_eq!(posud(&vsetky, Q, T, &v), Rozhodnutie::Vykonaj);
        assert_eq!(posud(&vsetky, "", T, &v), Rozhodnutie::Vykonaj, "bez pseudonymu len *");
        assert_eq!(posud(&moj, "", T, &v), Rozhodnutie::InaKrabicka);
        // veľké písmená sa zmenšia, zlý adresát sa odmietne
        let velke =
            Prikaz::z_riadku(&format!("pre {} prikaz restart_domova id=1 plati_do=9", P.to_uppercase()));
        assert_eq!(velke.unwrap().pre, Adresat::Krabicka(P.into()));
        for zly in ["0123", "0123456789abcdeg", "**", "vsetky"] {
            assert!(
                Prikaz::z_riadku(&format!("pre {zly} prikaz restart_domova id=1 plati_do=9")).is_err(),
                "{zly}"
            );
        }
        // riadok tam a späť
        let n = prikaz(P, "nastav", "zhasni_min=5 hlasenia_suhrn_dni=2", 7, T);
        assert_eq!(Prikaz::z_riadku(&n.riadok()).unwrap(), n);
        assert_eq!(
            n.riadok(),
            format!("pre {P} prikaz nastav hlasenia_suhrn_dni=2 zhasni_min=5 id=7 plati_do={T}")
        );
    }

    /// **H363:** jednorazovosť – vybavené id ani id pod hranicou sa nevykoná; prečistenie zdvihne hranicu, takže
    /// starý príkaz sa nedá prehrať ani po zmazaní záznamu; súbor tam a späť.
    #[test]
    fn h363_jednorazovost() {
        let mut v = Vykonane::default();
        let p = prikaz(P, "restart_krabicky", "", 100, T + 3600);
        assert_eq!(posud(&p, P, T, &v), Rozhodnutie::Vykonaj);
        v.zapis(&p, T, "ok");
        assert_eq!(posud(&p, P, T + 60, &v), Rozhodnutie::UzVybaveny);
        // súbor tam a späť
        let v2 = Vykonane::z_textu(&v.text());
        assert_eq!(v2, v);
        assert_eq!(posud(&p, P, T + 60, &v2), Rozhodnutie::UzVybaveny);
        // prečistenie po platnosti – záznam zmizne, hranica ostane
        v.precisti(T + 3600 + DOZIVOTIE_ZAZNAMU_S + 1);
        assert!(v.zaznamy.is_empty() && v.hranica == 100);
        assert_eq!(posud(&p, P, T + 60, &v), Rozhodnutie::UzVybaveny, "ani so starými hodinami");
        let nizsie = prikaz(P, "restart_domova", "", 99, T + 3600);
        assert_eq!(posud(&nizsie, P, T, &v), Rozhodnutie::UzVybaveny, "id pod hranicou");
        // najviac NAJVIAC_ZAZNAMOV – najstaršie id do hranice
        let mut v = Vykonane::default();
        for id in 1..=(NAJVIAC_ZAZNAMOV as u64 + 5) {
            v.zapis(&prikaz("*", "odosli_hlasenie_teraz", "", id, T + 60), T, "ok");
        }
        v.precisti(T);
        assert_eq!((v.zaznamy.len(), v.hranica), (NAJVIAC_ZAZNAMOV, 5));
        // hlásenie: len vybavené od času `od`, slová bez medzier
        let mut v = Vykonane::default();
        v.zapis(&prikaz(P, "nastav", "zhasni_min=5", 1, T + 60), T - 10, "ok");
        v.zapis(&prikaz(P, "restart_domova", "", 2, T + 60), T, "odlozene film!");
        assert_eq!(v.na_hlasenie(T), ["prikaz id=2 meno=restart_domova vysledok=odlozene_film_"]);
        assert_eq!(Vykonane::z_textu("hranica=x\nid=1 cas=2\nsmeti\n"), Vykonane::default());
    }

    /// **H363:** `plati_do` – po platnosti „vypršal“, priďaleko dopredu odmietnutý, bez platných hodín počká.
    #[test]
    fn h363_plati_do() {
        let v = Vykonane::default();
        let p = prikaz(P, "reset_nastaveni", "", 3, T);
        assert_eq!(posud(&p, P, T, &v), Rozhodnutie::Vykonaj, "presne v čase ešte platí");
        assert_eq!(posud(&p, P, T + 1, &v), Rozhodnutie::Vyprsal);
        assert_eq!(posud(&p, P, 1_000_000, &v), Rozhodnutie::Pockaj, "hodiny bez SNTP");
        let dlhy = prikaz(P, "reset_nastaveni", "", 4, T + NAJDLHSIA_PLATNOST_S + 1);
        assert_eq!(posud(&dlhy, P, T, &v), Rozhodnutie::PrilisDlhaPlatnost);
        let ok = prikaz(P, "reset_nastaveni", "", 4, T + NAJDLHSIA_PLATNOST_S);
        assert_eq!(posud(&ok, P, T, &v), Rozhodnutie::Vykonaj);
        // povinné polia
        assert!(Prikaz::z_riadku(&format!("pre {P} prikaz restart_domova id=1")).is_err());
        assert!(Prikaz::z_riadku(&format!("pre {P} prikaz restart_domova plati_do=9")).is_err());
        assert!(Prikaz::z_riadku(&format!("pre {P} prikaz restart_domova id=0 plati_do=9")).is_err());
        assert!(Prikaz::z_riadku(&format!("pre {P} prikaz restart_domova id=1 id=2 plati_do=9")).is_err());
        assert!(Prikaz::z_riadku(&format!("pre {P} prikaz restart_domova id=1 plati_do=zajtra")).is_err());
    }

    /// **H363:** zlý podpis – žiadny príkaz neplatí (zmenený riadok, cudzí kľúč, bez podpisu, iný kanál); dobrý
    /// podpis – príkazy aj chyby riadkov; staršie KLÍČE (popis R264, nastavenia H360) riadky príkazov preskočia.
    #[test]
    fn h363_zly_podpis() {
        let (t, v) = par(1);
        let p = prikaz(P, "nastav", "zhasni_min=5", 10, T + 60);
        let stav = stav_s_prikazom(None, &p, T);
        let pod = kanal::podpis(&t, stav.as_bytes()).unwrap();
        let (ok, chyby) = prikazy_zo_stavu(stav.as_bytes(), Some(&pod), &v).unwrap();
        assert_eq!((ok, chyby.len()), (vec![p.clone()], 0));
        // zmenený príkaz (iná krabička) – podpis nesedí
        let zmeneny = stav.replace(P, Q);
        assert!(prikazy_zo_stavu(zmeneny.as_bytes(), Some(&pod), &v).unwrap_err().contains("✗"));
        assert!(prikazy_zo_stavu(stav.as_bytes(), None, &v).is_err());
        let (t2, _) = par(2);
        let cudzi = kanal::podpis(&t2, stav.as_bytes()).unwrap();
        assert!(prikazy_zo_stavu(stav.as_bytes(), Some(&cudzi), &v).is_err());
        let iny = stav.replace("kanal=pouzivatel-stabilne", "kanal=vyvoj");
        assert!(
            prikazy_zo_stavu(iny.as_bytes(), Some(&kanal::podpis(&t, iny.as_bytes()).unwrap()), &v).is_err()
        );
        // verejný kľúč kanála v programe cudzí podpis neprijme
        assert!(prikazy_zo_stavu(stav.as_bytes(), Some(&pod), kanal::VEREJNY_KLUC).is_err());
        // staršie KLÍČE: posudok „len nastavenia“ (žiadny balík), nastavenia H360 bez času → None, balík R264 ostáva
        assert!(kanal::len_nastavenia(&stav));
        assert_eq!(kanal::NastaveniaKanala::z_textu(&stav), None);
        let balik = kanal::stav_z_popisu(&crate::aktualizacia::Balik {
            druh: "klic".into(),
            arch: "aarch64".into(),
            verzia: "bbb2222".into(),
            cas: 2000,
            subory: vec![crate::aktualizacia::Subor {
                cesta: "init".into(),
                velkost: 4,
                odtlacok: crate::aktualizacia::odtlacok(b"KLIC"),
            }],
        });
        let s_prikazom = stav_s_prikazom(Some(&balik), &prikaz("*", "restart_domova", "", 11, T), T);
        assert_eq!(
            crate::aktualizacia::Balik::z_textu(&s_prikazom).unwrap(),
            crate::aktualizacia::Balik::z_textu(&balik).unwrap()
        );
        assert!(!kanal::len_nastavenia(&s_prikazom));
    }

    /// **H363:** biely zoznam – neznámy príkaz, kľúč mimo zoznamu, hodnota mimo medzí, hodnoty pri príkaze bez nich
    /// a príkaz bez hodnôt pri `nastav`; súbor vlastníka; prekryv neprijme kľúče Domova.
    #[test]
    fn h363_biely_zoznam() {
        let zly = |r: &str| Prikaz::z_riadku(&format!("pre {P} prikaz {r} id=1 plati_do={T}"));
        for r in [
            "spusti_skript",
            "nastav",
            "nastav rezim=vyvoj",
            "nastav wifi=moja",
            "nastav zhasni_min=1441",
            "nastav siet_rychlost=10",
            "nastav obnova_filmu=24",
            "nastav setric_po_min=7",
            "nastav hlasenia_kriticke_odstup_min=1",
            "nastav zhasni_min=5 zhasni_min=6",
            "nastav zhasni_min",
            "restart_domova zhasni_min=5",
            "nahraj_nastavenia",
            "reset_nastaveni iptv=nie",
        ] {
            assert!(zly(r).is_err(), "{r}");
        }
        for r in [
            "nastav zhasni_min=0 vypni_min=1440 siet_rychlost=100 obnova_filmu=60 zvuk_bez_restartu=nie",
            "nastav setric_po_min=15 s3_po_starte=ano hlasenia_pozastavit=ano",
            "nahraj_nastavenia hlasenia_suhrn_dni=3",
            "reset_nastaveni",
            "restart_krabicky",
            "odosli_hlasenie_teraz",
        ] {
            assert!(zly(r).is_ok(), "{r}");
        }
        // chránené údaje nie sú v bielom zozname kľúčov – príkaz ich nevie zmeniť
        for k in CHRANENE {
            assert!(povoleny_kluc(k).is_none(), "{k}");
        }
        assert!(povoleny_kluc("meno").is_none() && povoleny_kluc("wifi_psk").is_none());
        // rozdelenie Domov / prekryv
        let p = zly("nastav setric_po_min=5 zhasni_min=3 hlasenia_suhrn_dni=1").unwrap();
        let (d, k) = rozdel(&p.hodnoty);
        assert_eq!(d.keys().collect::<Vec<_>>(), ["setric_po_min"]);
        assert_eq!(k.keys().collect::<Vec<_>>(), ["hlasenia_suhrn_dni", "zhasni_min"]);
        // prekryv tam a späť; kľúče Domova a smeti sa zahodia
        assert_eq!(prekryv_z_textu(&prekryv_do_textu(&k)), k);
        let z = prekryv_z_textu("zhasni_min=5\nsetric_po_min=5\nrezim=vyvoj\nvypni_min=99999\n# x=1\n");
        assert_eq!(z.into_iter().collect::<Vec<_>>(), [("zhasni_min".to_string(), "5".to_string())]);
        // súbor vlastníka
        let s = nastavenia_zo_suboru("\u{feff}# komentár\nzhasni_min=5\n\nsiet_rychlost=auto\n").unwrap();
        assert_eq!(s.len(), 2);
        assert!(nastavenia_zo_suboru("zhasni_min=5\nzhasni_min=6\n").unwrap_err().contains("dvakrát"));
        assert!(nastavenia_zo_suboru("meno=x\n").unwrap_err().contains("riadok 1"));
        // priveľa príkazov v stave
        let mut t = String::new();
        for id in 1..=(NAJVIAC_PRIKAZOV as u64 + 3) {
            t.push_str(&format!("pre * prikaz odosli_hlasenie_teraz id={id} plati_do={T}\n"));
        }
        let (ok, chyby) = prikazy_z_textu(&t);
        assert_eq!((ok.len(), chyby.len()), (NAJVIAC_PRIKAZOV, 1));
    }

    /// **H363:** nástroj – ďalšie id len rastie, vypršané príkazy sa zo stavu vyhodia, ostatné riadky (balík,
    /// nastavenia H360, platné príkazy) ostanú; nový balík príkazy prenesie.
    #[test]
    fn h363_stav_nastroja() {
        let mut n = kanal::NastaveniaKanala { cas: T, ..Default::default() };
        n.hodnoty.insert("hlasenia_suhrn_dni".into(), "3".into());
        let s0 = kanal::stav_s_nastaveniami(None, &n);
        let a = prikaz(P, "restart_domova", "", dalsie_id(Some(&s0), T), T + 100);
        assert_eq!(a.id, T);
        let s1 = stav_s_prikazom(Some(&s0), &a, T);
        let b = prikaz("*", "odosli_hlasenie_teraz", "", dalsie_id(Some(&s1), T - 50), T + 10);
        assert_eq!(b.id, T + 1, "id rastie aj so staršími hodinami");
        let s2 = stav_s_prikazom(Some(&s1), &b, T);
        assert_eq!(prikazy_z_textu(&s2).0, [a.clone(), b.clone()]);
        assert_eq!(
            kanal::NastaveniaKanala::z_textu(&s2).unwrap().hodnoty,
            n.hodnoty,
            "nastavenia H360 ostávajú"
        );
        // o 50 s neskôr: b vypršal a vypadne, a ostane
        let c = prikaz(P, "reset_nastaveni", "", dalsie_id(Some(&s2), T + 50), T + 500);
        let s3 = stav_s_prikazom(Some(&s2), &c, T + 50);
        assert_eq!(prikazy_z_textu(&s3).0, [a.clone(), c.clone()]);
        // H360 nástroj nastavení príkazy zachová
        let s4 = kanal::stav_s_nastaveniami(Some(&s3), &n);
        assert_eq!(prikazy_z_textu(&s4).0, [a.clone(), c.clone()]);
        // nový stav (balík) – platné príkazy sa prenesú
        let novy = format!("kanal={}\n", kanal::KANAL);
        assert_eq!(prikazy_z_textu(&prenes_prikazy(&novy, &s3, T + 50)).0, [a, c.clone()]);
        assert_eq!(prikazy_z_textu(&prenes_prikazy(&novy, &s3, T + 200)).0, [c]);
    }
}

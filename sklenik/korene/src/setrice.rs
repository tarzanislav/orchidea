//! **H240 – šetriče s obrázkami z voľných zdrojov, decentralizovane** (vlastník 11. 12. 22:35–22:37 a 12. 12.
//! 09:09, doplnok 09:24). Spoločná časť **bez siete a bez dekodéra obrázkov** pre KLÍČ (krabička) aj server zberača
//! (krabička č. 7) – ten istý kód na oboch miestach:
//!
//! ```text
//! setrice/BALIKY.TXT (zabudovaný) ──▶ Balik { meno, nadpisy, zdroj, zobrazenie, najviac, parametre }
//!      zdroj (rozhranie [`Zdroj`]: commons, H241 múzeá) ──otázka──▶ Polozka { id, adresa, autor, názov, rok,
//!                                                                         licencia, zdroj, odkaz }
//!      [`Stahovanie::krok`] – jeden krok (otázka alebo jeden obrázok): sieť ([`Siet`]), úprava obrázka
//!      ([`Uprava`] – orez 16 : 9 alebo celé dielo, vlastný JPEG), zápis do <koreň>/<balík>/ + ZOZNAM.TXT
//! krabička: ORCHIDEA/PAMAT/SETRICE/<balík>/      server zberača: MERANIA\_setrice\<balík>\ (len pribúda)
//!      balíky zip ([`zapis_zip`]) ◀──▶ import ([`importuj`]) – ten istý ZOZNAM.TXT, žiadne duplikáty
//! ```
//!
//! - **Zoznam balíkov je zabudovaný** ([`BALIKY_TXT`]); na GitHube je len zoznam, nie obrázky.
//! - **Položka je nezávislá od zdroja** ([`Polozka`]); nový zdroj = nový typ s [`Zdroj`] a jeden riadok v [`zdroj`]
//!   – sťahovanie, zipy, import ani kontrola duplikátov sa nemenia (doplnok A 12. 12. 09:30 – H241).
//! - **Spôsob zobrazenia** ([`Zobrazenie`]): fotky orez na celú obrazovku 16 : 9 (stred), umenie celé dielo bez
//!   orezu (na tmavom pozadí – kreslí šetrič).
//! - **Licencie** ([`Licencia`]): len CC0, voľné dielo, CC BY, CC BY-SA (aj 3.0 IGO); ostatné sa preskočia.
//! - **Žiadne duplikáty** (vlastník 09:24): obrázok je určený stálym `id` zdroja (`commons:File:…`); v ZOZNAM.TXT
//!   je aj veľkosť a odtlačok BLAKE3 (vlastný – `orchidea_jadro::odtlacok`). Obrázok, ktorý v zozname je a jeho
//!   súbor je celý (sedí veľkosť aj odtlačok – [`je_cely`]), sa nesťahuje ani neimportuje znova; nič sa neprepíše.
//! - **Súkromie:** do denníka len počty – mená, autori a adresy obrázkov nie (sú verejné, ale denník nie je ich
//!   miesto).

use std::collections::{HashSet, VecDeque};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};

/// Priečinok balíkov na 2. oddiele karty krabičky.
pub const PRIECINOK_KARTY: &str = "ORCHIDEA/PAMAT/SETRICE";
/// Priečinok v koreni meraní servera zberača (synchronizuje sa na PC – zdieľaný priečinok vlastníka).
pub const PRIECINOK_ZBERACA: &str = "_setrice";
/// Podpriečinok balíkov zip na serveri zberača (`_setrice\balicky\`).
pub const PRIECINOK_BALICKOV: &str = "balicky";
/// Zoznam obrázkov balíka (autor, licencia, odkaz, veľkosť, odtlačok).
pub const ZOZNAM: &str = "ZOZNAM.TXT";
/// Balík zip so všetkými šetričmi.
pub const VSETKY_ZIP: &str = "vsetky-setrice.zip";
/// Rozmer uloženého obrázka – šírka obrazovky Full HD (zmenšenina zo zdroja má túto šírku).
pub const SIRKA: usize = 1920;
pub const VYSKA: usize = 1080;
/// Krabička: najviac bajtov všetkých balíkov na karte (H240: 150 MiB).
pub const NAJVIAC_BAJTOV_KARTY: u64 = 150 << 20;
/// **H335:** strop obrázkov jedného balíka na karte krabičky, keď ho zberač nepovie (`na_krabicke=` v `ROZVRH.TXT`,
/// zdôvodnenie pri `rozvrh::Strategia`); [`Balik::najviac`] ostáva hornou hranicou.
pub const STROP_KRABICKY: usize = 80;
/// Server zberača: najviac obrázkov balíka (ukladá „všetky“ – toto je len poistka).
pub const NAJVIAC_POLOZIEK_SERVERA: usize = 5000;
/// Najväčší stiahnutý obrázok (zmenšenina zo zdroja).
pub const NAJVIAC_STIAHNUT: usize = 12 << 20;
/// Najväčší uložený obrázok (aj pri importe).
pub const NAJVIAC_OBRAZOK: u64 = 6 << 20;
/// Najväčšia odpoveď rozhrania zdroja.
pub const NAJVIAC_ODPOVED: usize = 2 << 20;
/// Najväčší ZOZNAM.TXT.
pub const NAJVIAC_ZOZNAM: u64 = 4 << 20;
/// Adresa repozitára v hlavičke `User-Agent` (pravidlá Wikimedia – kontakt; bez e-mailu, súhlas vlastníka).
pub const REPOZITAR: &str = "https://github.com/tarzanislav/orchidea";

/// **Zabudovaný zoznam balíkov** (`setrice/BALIKY.TXT` v repozitári).
pub const BALIKY_TXT: &str = include_str!("../../../setrice/BALIKY.TXT");

/// Hlavička `User-Agent` podľa pravidiel Wikimedia (meno programu, verzia, kontakt = verejný repozitár).
/// **H252 (server 12. 12. 17:06 „svetove-maliarstvo – otázka zlyhala (HTTP 403)“, o 26 min tá istá otázka prešla):**
/// hlavička `Accept` ku každej žiadosti – rozhrania múzeí (The Met za ochranou CDN) odmietajú žiadosti bez nej
/// častejšie; odpoveď JSON, HTML (Web umenia) aj obrázok.
pub const ACCEPT: &str = "application/json, text/html;q=0.9, image/*;q=0.8, */*;q=0.5";
/// **H252:** HTTP 403 zo zdroja (ochrana pred robotmi, dočasný limit) – nie trvalá chyba: znova o toľko sekúnd.
pub const CAKANIE_PO_403_S: u64 = 1800;

pub fn user_agent(program: &str, verzia: &str) -> String {
    format!("ORCHIDEA-{program}/{verzia} (+{REPOZITAR})")
}

// ------------------------------------------------------------------------------------------------- licencie

/// Povolená licencia obrázka (H240: CC0, voľné dielo, CC BY, CC BY-SA – ostatné sa preskočia).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Licencia {
    Cc0,
    /// voľné dielo (public domain – napr. NASA, USGS)
    VolneDielo,
    /// CC BY s verziou („4.0“, „2.5 pl“)
    CcBy(String),
    /// CC BY-SA s verziou („4.0“, „3.0 IGO“ – ESA)
    CcBySa(String),
}

impl Licencia {
    /// Licencia z kódu alebo krátkeho mena (`cc-by-sa-4.0`, `CC BY-SA 3.0 IGO`, `Public domain`, `pd`, `CC0`).
    /// Nekomerčné (NC), bez úprav (ND), GFDL a všetko neznáme = `None`.
    pub fn z_textu(t: &str) -> Option<Licencia> {
        let t = t.trim().to_ascii_lowercase().replace(['-', '_'], " ");
        let z: Vec<&str> = t.split_whitespace().collect();
        if z.is_empty() || z.iter().any(|x| matches!(*x, "nc" | "nd" | "gfdl" | "fal")) {
            return None;
        }
        if z[0] == "cc0" || (z.len() >= 2 && z[0] == "cc" && z[1] == "zero") {
            return Some(Licencia::Cc0);
        }
        if z == ["pd"] || t == "public domain" || (z[0] == "pd" && z.len() <= 3) {
            return Some(Licencia::VolneDielo);
        }
        if z.len() < 2 || z[0] != "cc" || z[1] != "by" {
            return None;
        }
        let (sa, zvysok) = if z.get(2) == Some(&"sa") { (true, &z[3..]) } else { (false, &z[2..]) };
        // verzia: číslo (2.0 – 4.0), potom nanajvýš „igo“ alebo kód krajiny (2 písmená)
        let mut v = Vec::new();
        for (i, x) in zvysok.iter().enumerate() {
            let cislo = x.chars().all(|c| c.is_ascii_digit() || c == '.')
                && x.starts_with(|c: char| c.is_ascii_digit());
            if i == 0 && cislo {
                v.push(x.to_string());
            } else if i > 0 && *x == "igo" {
                v.push("IGO".into());
            } else if i > 0 && x.len() == 2 && x.chars().all(|c| c.is_ascii_alphabetic()) {
                v.push(x.to_string());
            } else {
                return None;
            }
        }
        let v = v.join(" ");
        Some(if sa { Licencia::CcBySa(v) } else { Licencia::CcBy(v) })
    }

    /// Kód do ZOZNAM.TXT (`CC0`, `PD`, `CC BY 4.0`, `CC BY-SA 3.0 IGO`) – [`Licencia::z_textu`] ho prečíta späť.
    pub fn kod(&self) -> String {
        match self {
            Licencia::Cc0 => "CC0".into(),
            Licencia::VolneDielo => "PD".into(),
            Licencia::CcBy(v) => format!("CC BY {v}").trim_end().to_string(),
            Licencia::CcBySa(v) => format!("CC BY-SA {v}").trim_end().to_string(),
        }
    }

    /// Text na obrazovku v jazyku (`cs`, `sk`, `en`).
    pub fn text(&self, jazyk: &str) -> String {
        match self {
            Licencia::VolneDielo => match jazyk {
                "cs" => "volné dílo".into(),
                "en" => "public domain".into(),
                _ => "voľné dielo".into(),
            },
            l => l.kod(),
        }
    }

    /// Treba uviesť autora (CC BY, CC BY-SA).
    pub fn s_autorom(&self) -> bool {
        matches!(self, Licencia::CcBy(_) | Licencia::CcBySa(_))
    }
}

// --------------------------------------------------------------------------------------------------- balíky

/// **Spôsob zobrazenia** obrázkov balíka (doplnok A 09:30 pre H241).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zobrazenie {
    /// fotky – orez stredu na celú obrazovku 16 : 9 (*cover*)
    Vyplnit,
    /// umenie – celé dielo bez orezu, zmenšené do obrazovky, na tmavom pozadí (*contain*)
    Cele,
}

impl Zobrazenie {
    pub fn kod(self) -> &'static str {
        match self {
            Zobrazenie::Vyplnit => "vyplnit",
            Zobrazenie::Cele => "cele",
        }
    }

    pub fn z_kodu(t: &str) -> Option<Zobrazenie> {
        match t.trim() {
            "vyplnit" => Some(Zobrazenie::Vyplnit),
            "cele" => Some(Zobrazenie::Cele),
            _ => None,
        }
    }
}

/// Balík šetriča z [`BALIKY_TXT`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Balik {
    /// meno priečinka a balíka zip (`[a-z0-9-]`)
    pub meno: String,
    /// nadpisy cs, sk, en
    pub nadpisy: [String; 3],
    /// meno zdroja ([`zdroj`]) – `commons`
    pub zdroj: String,
    pub zobrazenie: Zobrazenie,
    /// najviac obrázkov na krabičke
    pub najviac: usize,
    /// parametre zdroja (Commons: kategórie)
    pub parametre: Vec<String>,
}

impl Balik {
    /// Nadpis v jazyku (`cs`, `sk`, `en`; iný → sk).
    pub fn nadpis(&self, jazyk: &str) -> &str {
        match jazyk {
            "cs" => &self.nadpisy[0],
            "en" => &self.nadpisy[2],
            _ => &self.nadpisy[1],
        }
    }
}

/// **H335:** zdroj, z ktorého sa pýta parameter `par` balíka `b` – jednotka rozvrhu práce („jeden zdroj – jeden
/// pracovník“, `rozvrh::ZDROJE`): balík zdroja `commons` má všetky parametre z Commons, balík `umenie` má zdroj
/// v predpone parametra (`met:`, `aic:`, `cma:`, `webumenia:`, `commons:`).
pub fn zdroj_parametra<'a>(b: &'a Balik, par: &'a str) -> &'a str {
    if b.zdroj == "commons" {
        return "commons";
    }
    match par.split_once(':') {
        Some((z, _)) if crate::rozvrh::ZDROJE.contains(&z) => z,
        _ => &b.zdroj,
    }
}

impl Balik {
    /// **H335:** ten istý balík len s parametrami zdrojov `zdroje` (pracovník sťahuje len svoje zdroje).
    pub fn len_zdroje(&self, zdroje: &[String]) -> Balik {
        let mut b = self.clone();
        b.parametre.retain(|p| zdroje.iter().any(|z| z == zdroj_parametra(self, p)));
        b
    }
}

/// Platné meno balíka – `[a-z0-9-]`, 1–40 znakov, nezačína ani nekončí `-`.
pub fn platne_meno_balika(m: &str) -> bool {
    (1..=40).contains(&m.len())
        && m.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !m.starts_with('-')
        && !m.ends_with('-')
}

/// Rozbor zoznamu balíkov (riadky `meno | cs | sk | en | zdroj | zobrazenie | najviac | parametre`; `#` poznámka).
pub fn rozober_baliky(t: &str) -> Result<Vec<Balik>, String> {
    let mut v: Vec<Balik> = Vec::new();
    for (i, r) in t.lines().enumerate() {
        let r = r.trim();
        if r.is_empty() || r.starts_with('#') {
            continue;
        }
        let p: Vec<&str> = r.split('|').map(str::trim).collect();
        let zle = |c: &str| format!("BALIKY.TXT riadok {}: {c}", i + 1);
        if p.len() != 8 {
            return Err(zle("treba 8 polí"));
        }
        if !platne_meno_balika(p[0]) || v.iter().any(|b| b.meno == p[0]) {
            return Err(zle("neplatné alebo opakované meno"));
        }
        if zdroj(p[4]).is_none() {
            return Err(zle("neznámy zdroj"));
        }
        let zobrazenie = Zobrazenie::z_kodu(p[5]).ok_or_else(|| zle("zobrazenie vyplnit alebo cele"))?;
        let najviac =
            p[6].parse::<usize>().ok().filter(|n| (1..=2000).contains(n)).ok_or_else(|| zle("najviac"))?;
        let parametre: Vec<String> =
            p[7].split(';').map(str::trim).filter(|x| !x.is_empty()).map(str::to_string).collect();
        if parametre.is_empty() || p[1..4].iter().any(|n| n.is_empty()) {
            return Err(zle("chýba nadpis alebo parameter"));
        }
        v.push(Balik {
            meno: p[0].into(),
            nadpisy: [p[1].into(), p[2].into(), p[3].into()],
            zdroj: p[4].into(),
            zobrazenie,
            najviac,
            parametre,
        });
    }
    Ok(v)
}

/// Zabudované balíky (chybný zoznam = žiadny – skúška `h240_zabudovane_baliky` ho stráži).
pub fn baliky() -> Vec<Balik> {
    rozober_baliky(BALIKY_TXT).unwrap_or_default()
}

/// Zabudovaný balík podľa mena.
pub fn balik(meno: &str) -> Option<Balik> {
    baliky().into_iter().find(|b| b.meno == meno)
}

// -------------------------------------------------------------------------------------------------- položka

/// **Položka balíka – jeden obrázok, nezávisle od zdroja** (rozhranie pre H241).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Polozka {
    /// stále id v zdroji s predponou zdroja (`commons:File:Bojnice castle.jpg`, `met:436535`) – podľa neho sa
    /// hľadajú duplikáty
    pub id: String,
    /// adresa obrázka na stiahnutie (zmenšenina na šírku obrazovky, ak ju zdroj vie); v ZOZNAM.TXT sa neukladá
    pub adresa: String,
    pub autor: String,
    pub nazov: String,
    /// rok (alebo „okolo 1890“); prázdny = neznámy
    pub rok: String,
    pub licencia: Option<Licencia>,
    /// zdroj alebo galéria na obrazovku („Wikimedia Commons“, „The Met“)
    pub zdroj: String,
    /// stránka obrázka alebo diela
    pub odkaz: String,
}

/// Meno súboru obrázka na karte – odtlačok id (BLAKE3, 16 šestnástkových znakov) + `.jpg`; to isté id = to isté
/// meno na krabičke, serveri aj v balíku zip.
pub fn meno_suboru(id: &str) -> String {
    let h = orchidea_jadro::odtlacok::Odtlacok::z(id.as_bytes()).sestnastkovo();
    format!("{}.jpg", &h[..16])
}

/// Je to meno obrázka na karte (16 šestnástkových znakov + `.jpg`).
pub fn je_meno_obrazka(m: &str) -> bool {
    m.len() == 20
        && m.ends_with(".jpg")
        && m[..16].bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Odtlačok obsahu do ZOZNAM.TXT – `b3:` + prvých 16 bajtov BLAKE3 šestnástkovo.
pub fn odtlacok(d: &[u8]) -> String {
    format!("b3:{}", &orchidea_jadro::odtlacok::Odtlacok::z(d).sestnastkovo()[..32])
}

/// Text poľa do ZOZNAM.TXT – bez `|` a riadiacich znakov, medzery zlúčené.
fn pole(t: &str) -> String {
    t.chars()
        .map(|c| {
            if c == '|' {
                '/'
            } else if c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Text z HTML (`extmetadata` Commons): značky preč, entity (`&amp;`, `&#39;`, `&#x2014;` …), medzery zlúčené,
/// najviac `najviac` znakov (dlhší s „…“).
pub fn text_z_html(h: &str, najviac: usize) -> String {
    let mut bez = String::with_capacity(h.len());
    let mut v_znacke = false;
    for c in h.chars() {
        match c {
            '<' => v_znacke = true,
            '>' if v_znacke => {
                v_znacke = false;
                bez.push(' ');
            }
            c if !v_znacke => bez.push(c),
            _ => {}
        }
    }
    let mut s = String::with_capacity(bez.len());
    let mut zvysok = bez.as_str();
    while let Some(i) = zvysok.find('&') {
        s.push_str(&zvysok[..i]);
        let za = &zvysok[i + 1..];
        // H246: `;` len v najbližších 11 bajtoch – veľa `&` bez `;` nesmie byť kvadratické (CPU krabičky)
        let koniec = za.bytes().take(11).position(|b| b == b';');
        let znak = koniec.and_then(|k| match &za[..k] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            e if e.starts_with("#x") || e.starts_with("#X") => {
                u32::from_str_radix(&e[2..], 16).ok().and_then(char::from_u32)
            }
            e if e.starts_with('#') => e[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        });
        match (znak, koniec) {
            (Some(z), Some(k)) => {
                s.push(z);
                zvysok = &za[k + 1..];
            }
            _ => {
                s.push('&');
                zvysok = za;
            }
        }
    }
    s.push_str(zvysok);
    let t = pole(&s);
    if t.chars().count() > najviac {
        let mut k: String = t.chars().take(najviac.saturating_sub(1)).collect();
        k = k.trim_end().to_string();
        k.push('…');
        k
    } else {
        t
    }
}

// --------------------------------------------------------------------------------------------- ZOZNAM.TXT

/// Riadok ZOZNAM.TXT: súbor, položka (bez adresy), veľkosť a odtlačok.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zaznam {
    pub subor: String,
    pub bajtov: u64,
    pub odtlacok: String,
    pub polozka: Polozka,
}

const HLAVICKA_ZOZNAMU: &str =
    "# súbor | id | bajtov | odtlačok | autor | licencia | názov | rok | zdroj | odkaz";

/// **H386 – licencie v ZOZNAM.TXT:** pri každom obrázku autor, licencia a odkaz na pôvodné dielo (stĺpce vyššie);
/// v hlavičke **vyznačenie zmien** (CC BY, CC BY-SA: „indicate if changes were made“) – každý obrázok je zmenšený
/// a znova uložený ako JPEG, fotky na celú obrazovku sú navyše orezané na 16 : 9 – a že obrázky **nie sú** pod
/// licenciou kódu ORCHIDEA (Apache-2.0, súbor NOTICE). Riadky `#` rozbor preskočí – staršie verzie aj zipy platia.
pub const POZNAMKA_ZOZNAMU: &str = "\
# Úprava: každý obrázok je zmenšený na najviac 1920 × 1080 bodov a uložený ako JPEG; fotky na celú obrazovku sú
# orezané na pomer 16 : 9 (stred), umelecké diela sú celé bez orezu. Pôvodné dielo je na odkaze v poslednom stĺpci.
# Licencia: každý obrázok má vlastnú licenciu (stĺpec licencia; autor a odkaz pri ňom) – CC0, voľné dielo, CC BY
# alebo CC BY-SA. Obrázky nie sú súčasťou ORCHIDEA ani pod jej licenciou Apache-2.0.
# Changes: each image was resized to at most 1920 × 1080 pixels and re-encoded as JPEG; full-screen photos were
# cropped to 16 : 9 (centre), artworks are shown whole. Each image keeps its own licence (column licencia) and is
# not covered by the Apache-2.0 licence of ORCHIDEA.";

impl Zaznam {
    fn riadok(&self) -> String {
        let p = &self.polozka;
        format!(
            "{} | {} | {} | {} | {} | {} | {} | {} | {} | {}",
            self.subor,
            pole(&p.id),
            self.bajtov,
            self.odtlacok,
            pole(&p.autor),
            p.licencia.as_ref().map(Licencia::kod).unwrap_or_default(),
            pole(&p.nazov),
            pole(&p.rok),
            pole(&p.zdroj),
            pole(&p.odkaz),
        )
    }

    fn z_riadku(r: &str) -> Option<Zaznam> {
        let p: Vec<&str> = r.split('|').map(str::trim).collect();
        if p.len() != 10
            || !je_meno_obrazka(p[0])
            || p[1].is_empty()
            || p[1].len() > 600
            || !p[3].starts_with("b3:")
            || p[3].len() > 40
        {
            return None;
        }
        let licencia = Some(Licencia::z_textu(p[5])?);
        // H246: zoznam môže prísť z cudzieho zipu – polia na obrazovku obmedzené (pamäť, kreslenie popisu); limity
        // sú nad tým, čo zapíše sťahovanie (autor 60, názov z mena súboru do 255 znakov), aby sa vlastný zoznam pri
        // prepise nezmenil
        let k = |t: &str, n: usize| t.chars().take(n).collect::<String>();
        Some(Zaznam {
            subor: p[0].into(),
            bajtov: p[2].parse().ok()?,
            odtlacok: p[3].into(),
            polozka: Polozka {
                id: p[1].into(),
                adresa: String::new(),
                autor: k(p[4], 200),
                nazov: k(p[6], 300),
                rok: k(p[7], 40),
                licencia,
                zdroj: k(p[8], 100),
                odkaz: k(p[9], 1000),
            },
        })
    }
}

/// ZOZNAM.TXT balíka – spoločný pre sťahovanie aj import.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Zoznam {
    pub zaznamy: Vec<Zaznam>,
}

impl Zoznam {
    /// Rozbor textu – neplatné riadky (aj zakázaná licencia, iné meno súboru) sa preskočia; každé id a súbor raz.
    pub fn z_textu(t: &str) -> Zoznam {
        let mut z = Zoznam::default();
        for r in t.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')) {
            // H246: najviac toľko záznamov, koľko má server (hľadanie duplikátov je lineárne – CPU krabičky)
            if z.zaznamy.len() >= NAJVIAC_POLOZIEK_SERVERA {
                break;
            }
            if let Some(x) = Zaznam::z_riadku(r)
                && z.podla_suboru(&x.subor).is_none()
            {
                match z.zaznamy.iter_mut().find(|y| y.polozka.id == x.polozka.id) {
                    // H241 (H246 S1): server zberača len pripisuje – oprava poškodeného obrázka je nový riadok
                    // s novým súborom na konci; platí posledný riadok id (krabička má každé id raz)
                    Some(y) => *y = x,
                    None => z.zaznamy.push(x),
                }
            }
        }
        z
    }

    pub fn text(&self, nadpis: &str) -> String {
        let mut s = format!("# ORCHIDEA – šetrič „{}“ – obrázky z voľných zdrojov\n", pole(nadpis));
        s += POZNAMKA_ZOZNAMU;
        s.push('\n');
        s += HLAVICKA_ZOZNAMU;
        s.push('\n');
        for z in &self.zaznamy {
            s += &z.riadok();
            s.push('\n');
        }
        s
    }

    /// ZOZNAM.TXT z priečinka balíka (chýba = prázdny).
    pub fn citaj(dir: &Path) -> Zoznam {
        let p = dir.join(ZOZNAM);
        match std::fs::metadata(&p) {
            Ok(m) if m.len() <= NAJVIAC_ZOZNAM => {
                Zoznam::z_textu(&String::from_utf8_lossy(&std::fs::read(p).unwrap_or_default()))
            }
            _ => Zoznam::default(),
        }
    }

    /// Zapíše celý zoznam (dočasný súbor a premenovanie – nikdy polovičný).
    pub fn zapis(&self, dir: &Path, nadpis: &str) -> io::Result<()> {
        let docasny = dir.join("ZOZNAM.TXT.tmp");
        std::fs::write(&docasny, self.text(nadpis))?;
        std::fs::rename(&docasny, dir.join(ZOZNAM))
    }

    pub fn podla_id(&self, id: &str) -> Option<&Zaznam> {
        self.zaznamy.iter().find(|z| z.polozka.id == id)
    }

    pub fn podla_suboru(&self, s: &str) -> Option<&Zaznam> {
        self.zaznamy.iter().find(|z| z.subor == s)
    }

    /// Pridá alebo nahradí záznam toho istého id.
    fn vloz(&mut self, z: Zaznam) {
        match self.zaznamy.iter_mut().find(|x| x.polozka.id == z.polozka.id) {
            Some(x) => *x = z,
            None => self.zaznamy.push(z),
        }
    }
}

/// Súbor záznamu je na mieste celý – sedí veľkosť aj odtlačok (číta celý súbor).
pub fn je_cely(dir: &Path, z: &Zaznam) -> bool {
    let p = dir.join(&z.subor);
    std::fs::metadata(&p).is_ok_and(|m| m.is_file() && m.len() == z.bajtov)
        && std::fs::read(&p).is_ok_and(|d| odtlacok(&d) == z.odtlacok)
}

/// Bajty súborov v priečinkoch balíkov pod `koren` (jedna úroveň).
pub fn bajtov_spolu(koren: &Path) -> u64 {
    std::fs::read_dir(koren)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .flat_map(|e| std::fs::read_dir(e.path()).into_iter().flatten().flatten())
        .filter_map(|e| e.metadata().ok().filter(|m| m.is_file()).map(|m| m.len()))
        .sum()
}

/// Počet obrázkov balíka v zozname, ktoré sú na karte (bez čítania obsahu – len meno a veľkosť).
pub fn pocet_obrazkov(dir: &Path) -> usize {
    Zoznam::citaj(dir)
        .zaznamy
        .iter()
        .filter(|z| std::fs::metadata(dir.join(&z.subor)).is_ok_and(|m| m.len() == z.bajtov))
        .count()
}

/// Zapíše obrázok (dočasný súbor a premenovanie).
fn zapis_obrazok(dir: &Path, subor: &str, d: &[u8]) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let docasny = dir.join(format!("{subor}.tmp"));
    let r = std::fs::write(&docasny, d).and_then(|_| std::fs::rename(&docasny, dir.join(subor)));
    if r.is_err() {
        let _ = std::fs::remove_file(&docasny);
    }
    r
}

/// **H241 (H246 S7):** čakanie po výpadku siete (s) – potom ten istý parameter znova.
pub const PO_VYPADKU_SIETE: u64 = 3600;

/// Chyba je výpadok siete (spojenie, preklad mena, TLS) – texty [`Siet`] krabičky aj zberača. **H249:** výpočet
/// výpadkov, nie odpovedí: všetko ostatné (`HTTP 404`, telo, zlá adresa – KLÍČ „HTTP“, zberač „odpoveď HTTP sa
/// nedá prečítať“, priveľa presmerovaní) je trvalá chyba – parameter sa preskočí, inak by sa ten istý zlý parameter
/// (napr. prázdna adresa neznámej predpony) skúšal každú hodinu navždy.
fn je_vypadok_siete(e: &str) -> bool {
    ["spojenie", "preklad mena", "TLS", "šifrované spojenie"].iter().any(|z| e.starts_with(z))
}

/// Najviac verzií jedného obrázka na serveri (oprava poškodeného = nový súbor `id#n`).
const NAJVIAC_VERZII: usize = 20;

/// **H241 (H246 S1) – server zberača, len pribúda:** obrázok `id` do `dir` bez prepísania čohokoľvek – meno podľa id;
/// ak súbor s tým menom už je (sirota alebo poškodený) a má **ten istý obsah**, nič sa nepíše (vráti jeho meno – len
/// pribudne riadok zoznamu); **iný obsah** sa nikdy neprepíše – skúsi sa meno `id#2`, `id#3` … Dočasný súbor sa píše
/// do `koren/balicky/` (tam sa smie prepisovať, synchronizácia ho neprenáša) a do priečinka balíka sa len premenuje.
fn zapis_len_pribuda(koren: &Path, dir: &Path, id: &str, d: &[u8]) -> io::Result<String> {
    let od = odtlacok(d);
    for n in 0..NAJVIAC_VERZII {
        let subor = if n == 0 { meno_suboru(id) } else { meno_suboru(&format!("{id}#{}", n + 1)) };
        let cesta = dir.join(&subor);
        match std::fs::metadata(&cesta) {
            Ok(m) if m.len() == d.len() as u64 && std::fs::read(&cesta).is_ok_and(|x| odtlacok(&x) == od) => {
                return Ok(subor);
            }
            Ok(_) => continue,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let docasne = koren.join(PRIECINOK_BALICKOV);
                std::fs::create_dir_all(&docasne)?;
                std::fs::create_dir_all(dir)?;
                let docasny = docasne.join(format!("{subor}.tmp"));
                let r = std::fs::write(&docasny, d).and_then(|_| std::fs::rename(&docasny, &cesta));
                if r.is_err() {
                    // vlastný dočasný súbor v balicky/ (mimo obrázkov a zoznamov)
                    let _ = std::fs::remove_file(&docasny);
                }
                return r.map(|_| subor);
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("priveľa verzií obrázka"))
}

/// **H241 (H246 S1):** riadok záznamu na koniec ZOZNAM.TXT (nový súbor s hlavičkou); nič sa neprepisuje – ak
/// posledný riadok nie je ukončený (výpadok počas zápisu), najprv sa doplní koniec riadku (neúplný riadok rozbor
/// preskočí).
fn pripis_do_zoznamu(dir: &Path, nadpis: &str, z: &Zaznam) -> io::Result<()> {
    let p = dir.join(ZOZNAM);
    let mut s = String::new();
    match std::fs::metadata(&p) {
        Ok(m) if m.len() > 0 => {
            let mut f = std::fs::File::open(&p)?;
            f.seek(io::SeekFrom::End(-1))?;
            let mut b = [0u8; 1];
            f.read_exact(&mut b)?;
            if b[0] != b'\n' {
                s.push('\n');
            }
        }
        _ => s = Zoznam::default().text(nadpis),
    }
    s += &z.riadok();
    s.push('\n');
    std::fs::create_dir_all(dir)?;
    std::fs::OpenOptions::new().create(true).append(true).open(&p)?.write_all(s.as_bytes())
}

// ---------------------------------------------------------------------------------------------------- zdroje

/// Chyba otázky alebo siete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChybaZdroja {
    /// preťaženie (HTTP 429, 5xx, Commons `maxlag`) – počkať aspoň toľko sekúnd (`Retry-After`)
    Pockaj(u64),
    /// iná chyba – pevný text bez adresy
    Ina(String),
}

/// Odpoveď zdroja na jednu otázku.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OdpovedZdroja {
    /// vyhovujúce položky (licencia, rozmer, orientácia – filtruje zdroj)
    pub polozky: Vec<Polozka>,
    /// ďalšie otázky na podrobnosti jednej položky (id, adresa) – napr. múzeum vráti v zozname len čísla diel;
    /// položka, ktorej id už je v zozname, sa nepýta
    pub podrobnosti: Vec<(String, String)>,
    /// preskočené (licencia, rozmer, orientácia, bez autora)
    pub preskocene: usize,
    /// pokračovanie zoznamu toho istého parametra; `None` = parameter je vyčerpaný
    pub pokracovanie: Option<String>,
}

/// **Zdroj obrázkov** (rozhranie pre H241): adresa otázky a rozbor odpovede – bez siete.
pub trait Zdroj: Sync {
    /// meno v BALIKY.TXT (`commons`)
    fn meno(&self) -> &'static str;
    /// adresa otázky na zoznam pre parameter balíka (kategóriu, hľadanie) a pokračovanie; `sirka` – šírka
    /// obrazovky (zmenšenina)
    fn otazka(&self, parameter: &str, pokracovanie: Option<&str>, sirka: usize) -> String;
    /// rozbor odpovede (zoznamu aj podrobností)
    fn rozober(&self, telo: &[u8]) -> Result<OdpovedZdroja, ChybaZdroja>;
}

/// **Zdroje podľa mena** – nový zdroj (H241) pribudne len tu.
pub fn zdroj(meno: &str) -> Option<&'static dyn Zdroj> {
    match meno {
        "commons" => Some(&Commons),
        "umenie" => Some(&crate::setrice_umenie::Umenie),
        _ => None,
    }
}

/// Kódovanie hodnoty do adresy (RFC 3986 §2.1 – okrem nevyhradených znakov všetko `%XX`).
pub fn do_adresy(t: &str) -> String {
    let mut s = String::with_capacity(t.len() * 2);
    for b in t.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            s.push(b as char);
        } else {
            s += &format!("%{b:02X}");
        }
    }
    s
}

/// **Wikimedia Commons** – rozhranie MediaWiki Action API (`api.php`): generátor `categorymembers` (súbory
/// kategórie) s `prop=imageinfo` (`iiurlwidth` = šírka obrazovky – zmenšenina, `extmetadata` – autor, licencia,
/// názov), `formatversion=2`, `maxlag=5` (API:Etiquette, Manual:Maxlag parameter). Filtruje: obrázok (JPEG, PNG,
/// TIFF – zmenšenina je JPEG/PNG), na šírku, originál aspoň 1920 × 1080, pomer strán 1,25–2,1, povolená licencia,
/// bez obmedzenia „personality“, pri CC BY/BY-SA s autorom.
#[derive(Debug, Clone, Copy)]
pub struct Commons;

/// Adresa rozhrania Commons.
pub const API_COMMONS: &str = "https://commons.wikimedia.org/w/api.php";
/// Súborov na jednu otázku (najviac 50 zmenšenín – API:Imageinfo).
pub const COMMONS_NA_OTAZKU: usize = 30;

impl Zdroj for Commons {
    fn meno(&self) -> &'static str {
        "commons"
    }

    fn otazka(&self, kategoria: &str, pokracovanie: Option<&str>, sirka: usize) -> String {
        let mut a = format!(
            "{API_COMMONS}?action=query&format=json&formatversion=2&maxlag=5&generator=categorymembers\
             &gcmtitle={}&gcmtype=file&gcmlimit={COMMONS_NA_OTAZKU}&prop=imageinfo\
             &iiprop={}&iiurlwidth={sirka}&iiextmetadatafilter={}&iiextmetadatalanguage=sk",
            do_adresy(&format!("Category:{kategoria}")),
            do_adresy("url|size|mime|extmetadata"),
            do_adresy(
                "ObjectName|Artist|Credit|LicenseShortName|License|AttributionRequired|Restrictions|DateTimeOriginal"
            ),
        );
        if let Some(p) = pokracovanie {
            a += &format!("&gcmcontinue={}&continue={}", do_adresy(p), do_adresy("gcmcontinue||"));
        }
        a
    }

    fn rozober(&self, telo: &[u8]) -> Result<OdpovedZdroja, ChybaZdroja> {
        rozober_commons(telo, Zobrazenie::Vyplnit)
    }
}

/// Rozbor odpovede Commons pre spôsob zobrazenia: fotky ([`Zobrazenie::Vyplnit`]) len na šírku (orez 16 : 9);
/// **H241** umenie ([`Zobrazenie::Cele`] – zdroj `umenie`) aj na výšku – socha či veža celá bez orezu.
pub(crate) fn rozober_commons(telo: &[u8], zobrazenie: Zobrazenie) -> Result<OdpovedZdroja, ChybaZdroja> {
    use crate::pocasie::Json;
    let t = std::str::from_utf8(telo).map_err(|_| ChybaZdroja::Ina("odpoveď nie je UTF-8".into()))?;
    let j = crate::pocasie::json(t).ok_or_else(|| ChybaZdroja::Ina("odpoveď nie je platný JSON".into()))?;
    if let Some(e) = j.kluc("error") {
        let kod = e.kluc("code").and_then(Json::text).unwrap_or("?");
        return Err(if kod == "maxlag" {
            ChybaZdroja::Pockaj(5)
        } else {
            ChybaZdroja::Ina(format!("Commons: chyba {}", pole(kod).chars().take(40).collect::<String>()))
        });
    }
    let mut o = OdpovedZdroja {
        pokracovanie: j
            .kluc("continue")
            .and_then(|c| c.kluc("gcmcontinue"))
            .and_then(Json::text)
            .map(str::to_string),
        ..Default::default()
    };
    let stranky = j.kluc("query").and_then(|q| q.kluc("pages")).map(Json::pole).unwrap_or(&[]);
    for s in stranky {
        match commons_polozka(s, zobrazenie) {
            Some(p) => o.polozky.push(p),
            None => o.preskocene += 1,
        }
    }
    Ok(o)
}

/// Položka zo stránky odpovede Commons (`None` = nevyhovuje).
fn commons_polozka(s: &crate::pocasie::Json, zobrazenie: Zobrazenie) -> Option<Polozka> {
    use crate::pocasie::Json;
    let titul = s.kluc("title").and_then(Json::text)?;
    let ii = s.kluc("imageinfo").map(Json::pole)?.first()?;
    let cislo = |k: &str| ii.kluc(k).and_then(Json::cislo).unwrap_or(0.0);
    let text = |k: &str| ii.kluc(k).and_then(Json::text).unwrap_or("");
    let meta = |k: &str| {
        ii.kluc("extmetadata")
            .and_then(|m| m.kluc(k))
            .and_then(|m| m.kluc("value"))
            .and_then(Json::text)
            .unwrap_or("")
    };
    if !matches!(text("mime"), "image/jpeg" | "image/png" | "image/tiff") {
        return None;
    }
    let (w, h) = (cislo("width"), cislo("height"));
    // H241: celé dielo – aj na výšku (výška aspoň obrazovky), zmenšenina široká ako originál, ak je užší
    let sirka_nahladu = match zobrazenie {
        Zobrazenie::Vyplnit if w < SIRKA as f64 || h < VYSKA as f64 || !(1.25..=2.1).contains(&(w / h)) => {
            return None;
        }
        Zobrazenie::Vyplnit => SIRKA as f64,
        Zobrazenie::Cele if h < VYSKA as f64 || w < 600.0 || !(0.4..=2.5).contains(&(w / h)) => return None,
        Zobrazenie::Cele => w.min(SIRKA as f64),
    };
    let adresa = text("thumburl");
    if !adresa.starts_with("https://") || cislo("thumbwidth") < sirka_nahladu {
        return None;
    }
    if meta("Restrictions").to_ascii_lowercase().contains("personality") {
        return None;
    }
    let licencia =
        Licencia::z_textu(meta("License")).or_else(|| Licencia::z_textu(meta("LicenseShortName")))?;
    let mut autor = text_z_html(meta("Artist"), 60);
    if autor.is_empty() {
        autor = text_z_html(meta("Credit"), 60);
    }
    if autor.is_empty() && (licencia.s_autorom() || meta("AttributionRequired") == "true") {
        return None;
    }
    let mut nazov = text_z_html(meta("ObjectName"), 80);
    if nazov.is_empty() {
        let bez = titul.trim_start_matches("File:");
        let bez = bez.rsplit_once('.').map_or(bez, |x| x.0);
        nazov = pole(&bez.replace('_', " "));
    }
    let datum = text_z_html(meta("DateTimeOriginal"), 40);
    let rok = datum
        .split(|c: char| !c.is_ascii_digit())
        .find(|x| x.len() == 4 && x.parse::<u32>().is_ok_and(|r| (1800..=2100).contains(&r)))
        .unwrap_or("")
        .to_string();
    let odkaz = match text("descriptionurl") {
        u if u.starts_with("https://") => u.to_string(),
        _ => format!("https://commons.wikimedia.org/wiki/{}", do_adresy(&titul.replace(' ', "_"))),
    };
    Some(Polozka {
        id: format!("commons:{titul}"),
        adresa: adresa.to_string(),
        autor,
        nazov,
        rok,
        licencia: Some(licencia),
        zdroj: "Wikimedia Commons".into(),
        odkaz,
    })
}

// ---------------------------------------------------------------------------------------------- sťahovanie

/// Sieť pre sťahovanie (krabička: vlastné HTTPS KLÍČa, server: HTTPS zberača, skúšky: bez siete).
pub trait Siet {
    /// GET `adresa` (najviac `najviac` bajtov; hlavička `User-Agent` – [`user_agent`]). HTTP 429 a 5xx →
    /// [`ChybaZdroja::Pockaj`] podľa `Retry-After`.
    fn ziskaj(&mut self, adresa: &str, najviac: usize) -> Result<Vec<u8>, ChybaZdroja>;
}

/// Čakanie podľa `Retry-After` (sekundy; dátum HTTP alebo nič → 60 s), 5 s až 1 h.
pub fn cakanie_po(retry_after: Option<&str>) -> u64 {
    retry_after.and_then(|t| t.trim().parse::<u64>().ok()).unwrap_or(60).clamp(5, 3600)
}

/// **Úprava obrázka** (vlastný dekodér a kodér JPEG – volajúci): zmenšenina zo zdroja → JPEG presne
/// [`SIRKA`] × [`VYSKA`] (orez stredu, [`Zobrazenie::Vyplnit`]) alebo zmenšený do obrazovky bez orezu
/// ([`Zobrazenie::Cele`]).
pub type Uprava<'a> = &'a dyn Fn(&[u8], Zobrazenie) -> Result<Vec<u8>, String>;

/// Limity sťahovania.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limity {
    /// najviac obrázkov balíka; `None` = podľa balíka ([`Balik::najviac`])
    pub poloziek: Option<usize>,
    /// najviac bajtov všetkých balíkov pod koreňom
    pub bajtov: u64,
    /// **H241 (H246 S1 – pravidlo projektu: v ZBER_MERANI sa nič nemaže ani neprepisuje):** server zberača – len
    /// pribúda: ZOZNAM.TXT sa len dopĺňa na konci, existujúci obrázok sa nikdy neprepíše (oprava = nový súbor pod
    /// novým menom), dočasný súbor v `balicky/` ([`zapis_len_pribuda`])
    pub len_pribuda: bool,
}

impl Limity {
    /// Krabička: podľa balíka a [`NAJVIAC_BAJTOV_KARTY`].
    pub const KRABICKA: Limity = Limity { poloziek: None, bajtov: NAJVIAC_BAJTOV_KARTY, len_pribuda: false };
    /// Server zberača: „všetky“ (poistka [`NAJVIAC_POLOZIEK_SERVERA`]), bez stropu bajtov.
    pub const SERVER: Limity =
        Limity { poloziek: Some(NAJVIAC_POLOZIEK_SERVERA), bajtov: u64::MAX, len_pribuda: true };
}

/// Výsledok jedného kroku sťahovania.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Krok {
    /// stiahnutý a uložený obrázok
    Obrazok { bajtov: u64 },
    /// otázka na zoznam alebo podrobnosti – nových položiek, preskočených
    Otazka { novych: usize, preskocenych: usize },
    /// limit balíka alebo karty – nič na práci
    Plny,
    /// všetky parametre zdroja prejdené – nič na práci (do [`Stahovanie::znova`])
    Vycerpane,
    /// preťaženie – počkať aspoň toľko sekúnd
    Pockaj(u64),
    /// chyba (pevný text bez adresy) – krok sa preskočil
    Chyba(String),
}

/// **Stav sťahovania jedného balíka** (v pamäti procesu – po reštarte sa začne od prvého parametra; čo je už
/// v zozname a na karte celé, sa nesťahuje znova).
#[derive(Debug, Default)]
pub struct Stahovanie {
    parameter: usize,
    pokracovanie: Option<String>,
    polozky: VecDeque<Polozka>,
    podrobnosti: VecDeque<(String, String)>,
    /// id, ktorých súbor je overený celý (odtlačok sa počíta raz)
    overene: HashSet<String>,
}

impl Stahovanie {
    /// Od začiatku (nové obrázky v zdroji) – overené súbory ostávajú.
    pub fn znova(&mut self) {
        self.parameter = 0;
        self.pokracovanie = None;
        self.polozky.clear();
        self.podrobnosti.clear();
    }

    /// Je id v zozname a jeho súbor celý (overí sa raz za beh).
    fn uz_je(&mut self, dir: &Path, zoznam: &Zoznam, id: &str) -> bool {
        if self.overene.contains(id) {
            return true;
        }
        match zoznam.podla_id(id) {
            Some(z) if je_cely(dir, z) => {
                self.overene.insert(id.to_string());
                true
            }
            _ => false,
        }
    }

    /// **Jeden krok** sťahovania balíka `b` do `koren/<b.meno>/` (server zberača, skúšky) – [`Stahovanie::krok_s`]
    /// s priečinkom, ktorý je otvorený stále.
    pub fn krok(
        &mut self,
        koren: &Path,
        b: &Balik,
        siet: &mut dyn Siet,
        uprav: Uprava<'_>,
        limity: Limity,
    ) -> Krok {
        let k = koren.to_path_buf();
        self.krok_s(&mut || Some(Box::new(k.clone()) as Box<dyn AsRef<Path>>), b, siet, uprav, limity)
    }

    /// **Jeden krok** sťahovania balíka `b`: najprv čakajúci obrázok (stiahnuť, upraviť, zapísať, pripísať do
    /// zoznamu), potom čakajúce podrobnosti, inak ďalšia otázka na zoznam. Obrázok, ktorý v zozname je a jeho súbor
    /// je celý, sa **nesťahuje** (ani podrobnosti k nemu). `otvor` dá koreň balíkov (krabička: 2. oddiel karty,
    /// zamknutý) – **karta je otvorená len na čítanie zoznamu a na zápis, nikdy počas siete** (album a plagáty ju
    /// medzitým majú).
    pub fn krok_s(
        &mut self,
        otvor: &mut dyn FnMut() -> Option<Box<dyn AsRef<Path>>>,
        b: &Balik,
        siet: &mut dyn Siet,
        uprav: Uprava<'_>,
        limity: Limity,
    ) -> Krok {
        let Some(zdroj) = zdroj(&b.zdroj) else { return Krok::Chyba("neznámy zdroj balíka".into()) };
        enum Praca {
            Obrazok(Polozka),
            Otazka(String, bool),
        }
        // 1. karta: zoznam, limity, výber práce
        let praca = {
            let Some(k) = otvor() else { return Krok::Chyba("karta nejde".into()) };
            let koren: &Path = (*k).as_ref();
            let dir = koren.join(&b.meno);
            let zoznam = Zoznam::citaj(&dir);
            if zoznam.zaznamy.len() >= limity.poloziek.unwrap_or(b.najviac)
                || (limity.bajtov != u64::MAX && bajtov_spolu(koren) + NAJVIAC_OBRAZOK > limity.bajtov)
            {
                return Krok::Plny;
            }
            let mut praca = None;
            while let Some(p) = self.polozky.pop_front() {
                if !self.uz_je(&dir, &zoznam, &p.id) {
                    praca = Some(Praca::Obrazok(p));
                    break;
                }
            }
            while praca.is_none() {
                match self.podrobnosti.pop_front() {
                    Some((id, _)) if self.uz_je(&dir, &zoznam, &id) => {}
                    Some((_, a)) => praca = Some(Praca::Otazka(a, false)),
                    None => {
                        let Some(par) = b.parametre.get(self.parameter) else { return Krok::Vycerpane };
                        praca =
                            Some(Praca::Otazka(zdroj.otazka(par, self.pokracovanie.as_deref(), SIRKA), true));
                    }
                }
            }
            praca
        };
        match praca {
            Some(Praca::Obrazok(p)) => self.obrazok(otvor, b, p, siet, uprav, limity.len_pribuda),
            Some(Praca::Otazka(a, zoznamova)) => self.otazka(otvor, b, zdroj, &a, zoznamova, siet),
            None => Krok::Vycerpane,
        }
    }

    /// Obrázok: sieť a úprava bez karty, potom zápis a zoznam.
    fn obrazok(
        &mut self,
        otvor: &mut dyn FnMut() -> Option<Box<dyn AsRef<Path>>>,
        b: &Balik,
        p: Polozka,
        siet: &mut dyn Siet,
        uprav: Uprava<'_>,
        len_pribuda: bool,
    ) -> Krok {
        let d = match siet.ziskaj(&p.adresa, NAJVIAC_STIAHNUT) {
            Ok(d) => d,
            Err(ChybaZdroja::Pockaj(s)) => {
                self.polozky.push_front(p);
                return Krok::Pockaj(s);
            }
            // H241 (H246 S7): výpadok siete – obrázok sa nestratí, znova o hodinu
            Err(ChybaZdroja::Ina(e)) if je_vypadok_siete(&e) => {
                self.polozky.push_front(p);
                return Krok::Pockaj(PO_VYPADKU_SIETE);
            }
            Err(ChybaZdroja::Ina(e)) => return Krok::Chyba(format!("obrázok sa nestiahol ({e})")),
        };
        let j = match uprav(&d, b.zobrazenie) {
            Ok(j) if (j.len() as u64) <= NAJVIAC_OBRAZOK => j,
            Ok(_) => return Krok::Chyba("upravený obrázok je priveľký".into()),
            Err(e) => return Krok::Chyba(format!("obrázok sa nedá upraviť ({e})")),
        };
        drop(d);
        let Some(k) = otvor() else {
            self.polozky.push_front(p);
            return Krok::Chyba("karta nejde".into());
        };
        let dir = (*k).as_ref().join(&b.meno);
        let subor = if len_pribuda {
            match zapis_len_pribuda((*k).as_ref(), &dir, &p.id, &j) {
                Ok(s) => s,
                Err(e) => return Krok::Chyba(format!("obrázok sa nezapísal ({:?})", e.kind())),
            }
        } else {
            let subor = meno_suboru(&p.id);
            if let Err(e) = zapis_obrazok(&dir, &subor, &j) {
                return Krok::Chyba(format!("obrázok sa nezapísal ({:?})", e.kind()));
            }
            subor
        };
        let z = Zaznam {
            subor,
            bajtov: j.len() as u64,
            odtlacok: odtlacok(&j),
            polozka: Polozka { adresa: String::new(), ..p },
        };
        self.overene.insert(z.polozka.id.clone());
        let r = if len_pribuda {
            pripis_do_zoznamu(&dir, b.nadpis("sk"), &z)
        } else {
            let mut zoznam = Zoznam::citaj(&dir);
            zoznam.vloz(z);
            zoznam.zapis(&dir, b.nadpis("sk"))
        };
        if let Err(e) = r {
            return Krok::Chyba(format!("zoznam sa nezapísal ({:?})", e.kind()));
        }
        Krok::Obrazok { bajtov: j.len() as u64 }
    }

    /// Otázka na zoznam alebo podrobnosti: sieť bez karty, potom nové položky (karta – zoznam).
    fn otazka(
        &mut self,
        otvor: &mut dyn FnMut() -> Option<Box<dyn AsRef<Path>>>,
        b: &Balik,
        zdroj: &dyn Zdroj,
        adresa: &str,
        zoznamova: bool,
        siet: &mut dyn Siet,
    ) -> Krok {
        let telo = match siet.ziskaj(adresa, NAJVIAC_ODPOVED) {
            Ok(t) => t,
            Err(ChybaZdroja::Pockaj(s)) => {
                if !zoznamova {
                    // podrobnosti sa nestratia
                    self.podrobnosti.push_front((String::new(), adresa.to_string()));
                }
                return Krok::Pockaj(s);
            }
            // H241 (H246 S7): výpadok siete (spojenie, DNS, TLS – napr. krabička bez času po štarte) – parameter ani
            // podrobnosti sa nepreskočia, znova o hodinu (nie všetky kategórie preč a 24 h nič)
            Err(ChybaZdroja::Ina(e)) if je_vypadok_siete(&e) => {
                if !zoznamova {
                    self.podrobnosti.push_front((String::new(), adresa.to_string()));
                }
                return Krok::Pockaj(PO_VYPADKU_SIETE);
            }
            Err(ChybaZdroja::Ina(e)) => {
                if zoznamova {
                    // odpoveď servera (napr. 404 – kategória nie je): tento parameter sa preskočí
                    self.dalsi_parameter();
                }
                return Krok::Chyba(format!("otázka zlyhala ({e})"));
            }
        };
        let o = match zdroj.rozober(&telo) {
            Ok(o) => o,
            Err(ChybaZdroja::Pockaj(s)) => return Krok::Pockaj(s),
            Err(ChybaZdroja::Ina(e)) => {
                if zoznamova {
                    self.dalsi_parameter();
                }
                return Krok::Chyba(e);
            }
        };
        if zoznamova {
            match o.pokracovanie {
                Some(p) => self.pokracovanie = Some(p),
                None => self.dalsi_parameter(),
            }
        }
        let Some(k) = otvor() else { return Krok::Chyba("karta nejde".into()) };
        let dir = (*k).as_ref().join(&b.meno);
        let zoznam = Zoznam::citaj(&dir);
        let mut novych = 0;
        for p in o.polozky {
            if !self.uz_je(&dir, &zoznam, &p.id) && !self.polozky.iter().any(|x| x.id == p.id) {
                novych += 1;
                self.polozky.push_back(p);
            }
        }
        for (id, a) in o.podrobnosti {
            if !self.uz_je(&dir, &zoznam, &id) {
                novych += 1;
                self.podrobnosti.push_back((id, a));
            }
        }
        Krok::Otazka { novych, preskocenych: o.preskocene }
    }

    fn dalsi_parameter(&mut self) {
        self.parameter += 1;
        self.pokracovanie = None;
    }
}

// ------------------------------------------------------------------------------------- balíky zip, import

/// **Balík zip** šetričov `mena` z priečinkov pod `koren` do `von`: `<balík>/ZOZNAM.TXT` (len celé obrázky)
/// a `<balík>/<súbor>.jpg`. Vráti (obrázkov, bajtov balíka).
pub fn zapis_zip<W: Write>(koren: &Path, mena: &[&str], von: W, unix_s: i64) -> io::Result<(usize, u64)> {
    let mut z = crate::zip::ZapisZip::novy(von);
    let mut obrazkov = 0;
    for m in mena {
        let Some(b) = balik(m) else { continue };
        let dir = koren.join(m);
        let mut celych = Zoznam::default();
        // H246: obrázok po obrázku – celý balík sa nedrží v pamäti (server zberača: až 5000 obrázkov balíka)
        for x in Zoznam::citaj(&dir).zaznamy {
            let p = dir.join(&x.subor);
            if !std::fs::metadata(&p).is_ok_and(|v| v.len() == x.bajtov && v.len() <= NAJVIAC_OBRAZOK) {
                continue;
            }
            let d = std::fs::read(&p).unwrap_or_default();
            if d.len() as u64 == x.bajtov && odtlacok(&d) == x.odtlacok {
                z.pridaj(&format!("{m}/{}", x.subor), &d, unix_s)?;
                obrazkov += 1;
                celych.zaznamy.push(x);
            }
        }
        // ZOZNAM.TXT za obrázkami (import ho hľadá podľa mena v ústrednom adresári)
        z.pridaj(&format!("{m}/{ZOZNAM}"), celych.text(b.nadpis("sk")).as_bytes(), unix_s)?;
    }
    let (_, n) = z.dokonci()?;
    Ok((obrazkov, n))
}

/// Súhrn importu (do denníka a na obrazovku – len počty).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SuhrnImportu {
    pub balikov: usize,
    /// nové obrázky
    pub novych: usize,
    /// rovnaké (to isté id a odtlačok) – preskočené
    pub rovnakych: usize,
    /// preskočené: neznámy balík, iný obsah pod tým istým id alebo menom, limit, poškodené
    pub preskocenych: usize,
}

/// **Import balíka zip** do `koren` (`SETRICE`): najprv sa overí **celý** balík (bezpečné mená – len
/// `<balík>/ZOZNAM.TXT` a `<balík>/<16 hex>.jpg`, žiadne cesty mimo priečinka; inak sa nerozbalí nič), potom pre
/// každý známy balík: obrázky zo ZOZNAM.TXT balíka, ktoré v zozname na karte ešte nie sú; rovnaké sa preskočia,
/// nič sa neprepíše ani nezdvojí; každý obrázok sa overí (CRC-32 zipu, veľkosť, odtlačok, JPEG); limit bajtov.
pub fn importuj<R: Read + Seek>(zip: R, koren: &Path, limit_bajtov: u64) -> Result<SuhrnImportu, String> {
    let mut c = crate::zip::CitanieZip::otvor(zip).map_err(|e| e.to_string())?;
    // 1. celý balík – mená
    let mut mena_balikov: Vec<String> = Vec::new();
    for s in &c.subory {
        let z = crate::zip::bezpecna_cesta(&s.meno)
            .ok_or("balík obsahuje nebezpečnú cestu – nerozbalí sa nič")?;
        let ok = z.len() == 2 && platne_meno_balika(z[0]) && (z[1] == ZOZNAM || je_meno_obrazka(z[1]));
        if !ok {
            return Err("balík obsahuje iný súbor ako ZOZNAM.TXT a obrázky – nerozbalí sa nič".into());
        }
        if !mena_balikov.iter().any(|m| m == z[0]) {
            mena_balikov.push(z[0].to_string());
        }
    }
    let mut suhrn = SuhrnImportu::default();
    let mut bajtov = bajtov_spolu(koren);
    for m in mena_balikov {
        let Some(b) = balik(&m) else {
            suhrn.preskocenych += c.subory.iter().filter(|s| s.meno.starts_with(&format!("{m}/"))).count();
            continue;
        };
        let Some(iz) = c.subory.iter().position(|s| s.meno == format!("{m}/{ZOZNAM}")) else {
            continue;
        };
        let zoznam_zipu = Zoznam::z_textu(&String::from_utf8_lossy(
            &c.citaj(iz, NAJVIAC_ZOZNAM).map_err(|e| e.to_string())?,
        ));
        suhrn.balikov += 1;
        let dir = koren.join(&m);
        let mut zoznam = Zoznam::citaj(&dir);
        let mut zmena = false;
        let mut chyba = None;
        for x in zoznam_zipu.zaznamy {
            if let Some(y) = zoznam.podla_id(&x.polozka.id) {
                if y.odtlacok == x.odtlacok && je_cely(&dir, y) {
                    suhrn.rovnakych += 1;
                } else {
                    // to isté id s iným obsahom alebo poškodený súbor na karte – nič sa neprepíše
                    suhrn.preskocenych += 1;
                }
                continue;
            }
            if zoznam.podla_suboru(&x.subor).is_some() || dir.join(&x.subor).exists() {
                suhrn.preskocenych += 1;
                continue;
            }
            let Some(iz) = c.subory.iter().position(|s| s.meno == format!("{m}/{}", x.subor)) else {
                suhrn.preskocenych += 1;
                continue;
            };
            // H241 (H246 D2): aj import dodrží najviac obrázkov balíka na krabičke (BALIKY.TXT – 120)
            if bajtov.saturating_add(x.bajtov) > limit_bajtov || zoznam.zaznamy.len() >= b.najviac {
                suhrn.preskocenych += 1;
                continue;
            }
            let d = match c.citaj(iz, NAJVIAC_OBRAZOK) {
                Ok(d)
                    if d.len() as u64 == x.bajtov
                        && odtlacok(&d) == x.odtlacok
                        && d.starts_with(&[0xFF, 0xD8, 0xFF]) =>
                {
                    d
                }
                _ => {
                    suhrn.preskocenych += 1;
                    continue;
                }
            };
            // H246: chyba zápisu (plná karta) – zoznam sa zapíše aj tak (zapísané obrázky nie sú „siroty“)
            if let Err(e) = zapis_obrazok(&dir, &x.subor, &d) {
                chyba = Some(format!("obrázok sa nezapísal ({:?})", e.kind()));
                break;
            }
            bajtov += x.bajtov;
            zoznam.zaznamy.push(x);
            suhrn.novych += 1;
            zmena = true;
        }
        if zmena {
            zoznam
                .zapis(&dir, b.nadpis("sk"))
                .map_err(|e| format!("zoznam sa nezapísal ({:?})", e.kind()))?;
        }
        if let Some(e) = chyba {
            return Err(e);
        }
    }
    Ok(suhrn)
}

/// Balíky zip na USB kľúči alebo karte: `.zip` v koreni a v priečinku `SETRICE` (bez rozlíšenia veľkosti písmen).
pub fn zipy_v(koren: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    let mut prehladaj = |d: &Path| {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if e.file_type().is_ok_and(|t| t.is_file())
                && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip"))
            {
                v.push(p);
            }
        }
    };
    prehladaj(koren);
    for e in std::fs::read_dir(koren).into_iter().flatten().flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir())
            && e.file_name().to_string_lossy().eq_ignore_ascii_case("setrice")
        {
            prehladaj(&e.path());
        }
    }
    v.sort();
    v
}

// ------------------------------------------------------------------------- H252: obrázky zo servera zberača

/// **H252 (vlastník 12. 12. 17:40 – „Fotky – Slovensko ukázal len Orchideu“; server zberača už mal 12 obrázkov
/// balíka slovensko, krabička 0):** krabička v LAN berie **hotové obrázky zo servera zberača** (`_setrice\<balík>\`) –
/// žiadosť `ziadost=setric-obrazok` s menom balíka a odtlačkami obrázkov, ktoré už má; zberač vráti jeden ďalší
/// obrázok (riadok ZOZNAM.TXT a súbor JPEG – už upravený, bez nového kódovania) a koľko ich má. Zvonka (Commons,
/// múzeá) krabička sťahuje len vtedy, keď zberač neodpovedá (mimo domácej siete).
pub const ZIADOST_OBRAZOK: &str = "setric-obrazok";

/// Žiadosť krabičky: meno balíka a odtlačky obrázkov, ktoré už má (`b3:…`).
pub fn ziadost_obrazka(balik: &str, mam: &[String]) -> Vec<u8> {
    let mut t = format!("balik={balik}\n");
    for o in mam.iter().take(NAJVIAC_POLOZIEK_SERVERA) {
        t += o;
        t.push('\n');
    }
    t.into_bytes()
}

/// Žiadosť → (balík, odtlačky). Neznámy balík → chyba (pevný text).
pub fn ziadost_obrazka_z_bajtov(
    d: &[u8],
) -> Result<(String, std::collections::HashSet<String>), &'static str> {
    if d.len() > 1 << 20 {
        return Err("žiadosť je priveľká");
    }
    let t = std::str::from_utf8(d).map_err(|_| "žiadosť nie je v kódovaní UTF-8")?;
    let mut r = t.lines();
    let balik = r.next().and_then(|x| x.strip_prefix("balik=")).map(str::trim).unwrap_or_default();
    if !platne_meno_balika(balik) || self::balik(balik).is_none() {
        return Err("neznámy balík šetriča");
    }
    let mam =
        r.map(str::trim).filter(|o| o.starts_with("b3:") && o.len() <= 40).map(str::to_string).collect();
    Ok((balik.to_string(), mam))
}

/// Odpoveď zberača: koľko obrázkov výberu balíka má, koľko z nich krabička ešte nemá a jeden z nich.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OdpovedObrazka {
    pub na_serveri: usize,
    pub zostava: usize,
    pub obrazok: Option<(Zaznam, Vec<u8>)>,
    /// **H335:** strop obrázkov balíka na krabičke (starý zberač ho nepovie)
    pub strop: Option<usize>,
    /// **H335:** odtlačky obrázkov, ktoré krabička má a do výberu už nepatria – pri plnom balíku ich smie vymeniť
    pub vyrad: Vec<String>,
}

/// **H335 – výber obrázkov balíka pre krabičky** (rozhoduje zberač, krabička len kopíruje): zo zbierky sa vyberie
/// najviac `strop` obrázkov a `bajtov`; každý mesiac sa okno výberu posunie o `vymena` obrázkov.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vyber {
    pub strop: usize,
    pub vymena: usize,
    /// poradie mesiaca ([`mesiac_vyberu`])
    pub mesiac: u32,
    pub bajtov: u64,
}

impl Vyber {
    /// Celá zbierka (starý spôsob H252 – skúšky).
    pub const VSETKO: Vyber = Vyber { strop: usize::MAX, vymena: 0, mesiac: 0, bajtov: u64::MAX };

    /// Výber podľa stratégie: strop a výmena z rozvrhu, karta rozdelená medzi balíky rovnakým dielom.
    pub fn podla(strop: usize, vymena: usize, rok: i32, mesiac: u32) -> Vyber {
        let balikov = baliky().len().max(1) as u64;
        Vyber { strop, vymena, mesiac: mesiac_vyberu(rok, mesiac), bajtov: NAJVIAC_BAJTOV_KARTY / balikov }
    }
}

/// Poradie mesiaca od decembra 2026 (0) – posun okna výberu.
pub fn mesiac_vyberu(rok: i32, mesiac: u32) -> u32 {
    ((i64::from(rok) - 2026) * 12 + i64::from(mesiac) - 12).clamp(0, 100_000) as u32
}

/// **H335:** výber zo zoznamu zbierky – bez stavu a rovnaký pre všetky krabičky: záznamy zoradené podľa odtlačku
/// (rovnomerne premiešané – vo výbere sú všetky kategórie zdroja, nie prvých 80 z jednej), okno `strop` záznamov
/// od miesta `mesiac × vymena` dokola. Mesačne teda `vymena` starších vypadne a `vymena` iných príde; po obehu
/// zbierky sa obrázky vracajú. Nový obrázok zbierky sa zaradí podľa svojho odtlačku.
pub fn vyber<'a>(zaznamy: &'a [Zaznam], v: &Vyber) -> Vec<&'a Zaznam> {
    let mut z: Vec<&Zaznam> = zaznamy.iter().collect();
    z.sort_by(|a, b| a.odtlacok.cmp(&b.odtlacok).then_with(|| a.subor.cmp(&b.subor)));
    let n = z.len();
    if n == 0 {
        return z;
    }
    let od = if n <= v.strop { 0 } else { (v.mesiac as usize).wrapping_mul(v.vymena) % n };
    let mut bajtov = 0u64;
    let mut von = Vec::new();
    for i in 0..n.min(v.strop) {
        let x = z[(od + i) % n];
        if bajtov.saturating_add(x.bajtov) > v.bajtov {
            break;
        }
        bajtov += x.bajtov;
        von.push(x);
    }
    von
}

/// **H335:** [`je_cely`] s pamäťou procesu – súbor s tou istou cestou, veľkosťou a časom zmeny sa číta celý len raz
/// (server zberača odpovedá krabičkám každú minútu; predtým pri každej žiadosti čítal celú zbierku balíka).
pub fn je_cely_raz(dir: &Path, z: &Zaznam) -> bool {
    /// cesta, veľkosť, čas zmeny a odtlačok overeného súboru
    type Overeny = (PathBuf, u64, u128, String);
    static OVERENE: std::sync::Mutex<Option<HashSet<Overeny>>> = std::sync::Mutex::new(None);
    let p = dir.join(&z.subor);
    let Ok(m) = std::fs::metadata(&p) else { return false };
    if !m.is_file() || m.len() != z.bajtov {
        return false;
    }
    let cas = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |t| t.as_nanos());
    let kluc = (p, z.bajtov, cas, z.odtlacok.clone());
    if OVERENE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.contains(&kluc)) {
        return true;
    }
    let cely = std::fs::read(&kluc.0).is_ok_and(|d| odtlacok(&d) == z.odtlacok);
    if cely {
        let mut s = OVERENE.lock().unwrap_or_else(|e| e.into_inner());
        let s = s.get_or_insert_with(HashSet::new);
        if s.len() >= 4 * NAJVIAC_POLOZIEK_SERVERA {
            s.clear();
        }
        s.insert(kluc);
    }
    cely
}

/// **Server:** odpoveď z priečinka balíkov `koren` (`_setrice`) – prvý celý obrázok, ktorý krabička nemá (celá
/// zbierka – [`Vyber::VSETKO`]).
pub fn odpoved_obrazka(koren: &Path, d: &[u8]) -> Result<Vec<u8>, String> {
    odpoved_obrazka_s(koren, d, &Vyber::VSETKO)
}

/// **Server (H335):** odpoveď z výberu `v` – prvý celý obrázok výberu, ktorý krabička nemá; hlavička navyše povie
/// strop balíka na krabičke a odtlačky, ktoré krabička má a do výberu už nepatria (`vyrad=` – najviac 8, len
/// obrázky zbierky zberača; cudzie obrázky krabičky zberač nepozná a nevyraďuje). Staršia krabička polia navyše
/// nečíta. V priečinku zberača sa nič nemení.
pub fn odpoved_obrazka_s(koren: &Path, d: &[u8], v: &Vyber) -> Result<Vec<u8>, String> {
    let (balik, mam) = ziadost_obrazka_z_bajtov(d).map_err(str::to_string)?;
    let dir = koren.join(&balik);
    let zoznam = Zoznam::citaj(&dir);
    let cele: Vec<&Zaznam> = vyber(&zoznam.zaznamy, v).into_iter().filter(|z| je_cely_raz(&dir, z)).collect();
    let nove: Vec<&&Zaznam> = cele.iter().filter(|z| !mam.contains(&z.odtlacok)).collect();
    let mut t = format!("na_serveri={} zostava={}", cele.len(), nove.len());
    if v.strop != usize::MAX {
        t += &format!(" strop={}", v.strop);
        let vo_vybere: HashSet<&str> = cele.iter().map(|z| z.odtlacok.as_str()).collect();
        let vyrad: Vec<&str> = zoznam
            .zaznamy
            .iter()
            .map(|z| z.odtlacok.as_str())
            .filter(|o| mam.contains(*o) && !vo_vybere.contains(o))
            .take(8)
            .collect();
        if !vyrad.is_empty() {
            t += &format!(" vyrad={}", vyrad.join(","));
        }
    }
    t.push('\n');
    let mut t = t.into_bytes();
    if let Some(z) = nove.first() {
        let data = std::fs::read(dir.join(&z.subor))
            .map_err(|e| format!("obrázok sa nedá čítať ({:?})", e.kind()))?;
        t.extend_from_slice(z.riadok().as_bytes());
        t.push(b'\n');
        t.extend_from_slice(&data);
    }
    Ok(t)
}

/// Odpoveď → [`OdpovedObrazka`]; neplatná → `None` (obrázok sa overí až pri zápise – [`pridaj_zo_zberaca`]).
pub fn odpoved_obrazka_z_bajtov(d: &[u8]) -> Option<OdpovedObrazka> {
    let k1 = d.iter().position(|&b| b == b'\n')?;
    let hlavicka = std::str::from_utf8(&d[..k1]).ok()?;
    let mut na_serveri = None;
    let mut zostava = None;
    let mut strop = None;
    let mut vyrad = Vec::new();
    for c in hlavicka.split_whitespace() {
        if let Some(n) = c.strip_prefix("na_serveri=") {
            na_serveri = n.parse().ok();
        } else if let Some(n) = c.strip_prefix("zostava=") {
            zostava = n.parse().ok();
        } else if let Some(n) = c.strip_prefix("strop=") {
            strop = n.parse::<usize>().ok().filter(|n| *n > 0);
        } else if let Some(n) = c.strip_prefix("vyrad=") {
            vyrad = n
                .split(',')
                .filter(|o| o.starts_with("b3:") && o.len() <= 40)
                .take(8)
                .map(str::to_string)
                .collect();
        }
    }
    let zvysok = &d[k1 + 1..];
    let obrazok = match zvysok.iter().position(|&b| b == b'\n') {
        Some(k2) => {
            let z = Zaznam::z_riadku(std::str::from_utf8(&zvysok[..k2]).ok()?.trim())?;
            Some((z, zvysok[k2 + 1..].to_vec()))
        }
        None => None,
    };
    Some(OdpovedObrazka { na_serveri: na_serveri?, zostava: zostava?, obrazok, strop, vyrad })
}

/// **Krabička:** obrázok zo zberača do balíka na karte (`koren` = `ORCHIDEA/PAMAT/SETRICE`) – ako import: overí
/// veľkosť, odtlačok a JPEG, rovnaké id ani súbor neprepíše, dodrží [`STROP_KRABICKY`] a `limit_bajtov`.
/// `Ok(true)` = pribudol.
pub fn pridaj_zo_zberaca(
    koren: &Path,
    balik_meno: &str,
    z: Zaznam,
    d: &[u8],
    limit_bajtov: u64,
) -> Result<bool, String> {
    pridaj_zo_zberaca_s(koren, balik_meno, z, d, limit_bajtov, None, &[]).map(|(pribudol, _)| pribudol)
}

/// **Krabička (H335):** ako [`pridaj_zo_zberaca`] so stropom balíka od zberača (`strop`, inak [`STROP_KRABICKY`];
/// nikdy nad [`Balik::najviac`]) a **výmenou**: keď je balík plný (počet alebo bajty karty), za nový obrázok sa
/// z karty krabičky vyradí **jeden** obrázok z `vyrad` (tie zberač označil ako staršie mimo výberu); bez takého
/// sa nič nepridá ani nezmaže. Balík na karte sa teda výmenou nikdy nezmenší. Karta krabičky nie je priečinok
/// meraní – tam sa nemaže nič. Vráti (pribudol, vyradený).
pub fn pridaj_zo_zberaca_s(
    koren: &Path,
    balik_meno: &str,
    z: Zaznam,
    d: &[u8],
    limit_bajtov: u64,
    strop: Option<usize>,
    vyrad: &[String],
) -> Result<(bool, bool), String> {
    let Some(b) = balik(balik_meno) else { return Err("neznámy balík šetriča".into()) };
    // H254: aj strop jedného obrázka ako import zo zipu ([`NAJVIAC_OBRAZOK`])
    if d.len() as u64 != z.bajtov
        || z.bajtov > NAJVIAC_OBRAZOK
        || odtlacok(d) != z.odtlacok
        || !d.starts_with(&[0xFF, 0xD8, 0xFF])
    {
        return Err("obrázok zo zberača nesedí (veľkosť, odtlačok alebo JPEG)".into());
    }
    let dir = koren.join(balik_meno);
    let mut zoznam = Zoznam::citaj(&dir);
    if zoznam.podla_id(&z.polozka.id).is_some()
        || zoznam.podla_suboru(&z.subor).is_some()
        || dir.join(&z.subor).exists()
    {
        return Ok((false, false));
    }
    let strop = strop.unwrap_or(STROP_KRABICKY).min(b.najviac);
    let mut vyradeny = false;
    if zoznam.zaznamy.len() >= strop || bajtov_spolu(koren).saturating_add(z.bajtov) > limit_bajtov {
        let Some(i) = zoznam.zaznamy.iter().position(|x| vyrad.contains(&x.odtlacok)) else {
            return Ok((false, false));
        };
        let stary = zoznam.zaznamy.remove(i);
        // po výmene jedného za jeden musí balík stále sedieť do stropu aj na kartu
        if zoznam.zaznamy.len() >= strop
            || bajtov_spolu(koren).saturating_sub(stary.bajtov).saturating_add(z.bajtov) > limit_bajtov
        {
            return Ok((false, false));
        }
        if je_meno_obrazka(&stary.subor) {
            match std::fs::remove_file(dir.join(&stary.subor)) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("starší obrázok sa nedá vyradiť ({:?})", e.kind())),
            }
        }
        vyradeny = true;
    }
    zapis_obrazok(&dir, &z.subor, d).map_err(|e| format!("obrázok sa nezapísal ({:?})", e.kind()))?;
    zoznam.zaznamy.push(z);
    zoznam.zapis(&dir, b.nadpis("sk")).map_err(|e| format!("zoznam sa nezapísal ({:?})", e.kind()))?;
    Ok((true, vyradeny))
}

/// **Krabička (H335):** odtlačky obrázkov balíka, ktoré na karte naozaj sú (súbor s veľkosťou zo zoznamu) – do
/// žiadosti zberaču; záznam bez súboru sa nepočíta (zberač ho môže poslať znova).
pub fn odtlacky_na_karte(dir: &Path) -> Vec<String> {
    Zoznam::citaj(dir)
        .zaznamy
        .into_iter()
        .filter(|z| std::fs::metadata(dir.join(&z.subor)).is_ok_and(|m| m.len() == z.bajtov))
        .map(|z| z.odtlacok)
        .collect()
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::io::Cursor;

    /// **H240:** zabudovaný zoznam balíkov je platný – Slovensko a Zem z vesmíru, zdroj Commons, orez 16 : 9.
    #[test]
    fn h240_zabudovane_baliky() {
        let b = rozober_baliky(BALIKY_TXT).expect("BALIKY.TXT");
        let mena: Vec<&str> = b.iter().map(|x| x.meno.as_str()).collect();
        assert!(mena.contains(&"slovensko") && mena.contains(&"zem-z-vesmiru"), "{mena:?}");
        for x in &b {
            assert!(zdroj(&x.zdroj).is_some());
            assert!(x.parametre.iter().all(|p| !p.starts_with("Category:")), "{:?}", x.parametre);
        }
        assert_eq!(balik("zem-z-vesmiru").unwrap().nadpis("en"), "Earth from space");
        assert_eq!(balik("slovensko").unwrap().zobrazenie, Zobrazenie::Vyplnit);
        assert!(rozober_baliky("Zle | a | b | c | commons | vyplnit | 10 | x").is_err(), "veľké písmená");
        assert!(rozober_baliky("a | a | b | c | nieco | vyplnit | 10 | x").is_err(), "neznámy zdroj");
        assert!(
            rozober_baliky("a | a | b | c | commons | cele | 10 | x").unwrap()[0].zobrazenie
                == Zobrazenie::Cele
        );
    }

    /// **H386:** zo zabudovaných balíkov sú vynechané kategórie fotiek moderných sôch (sloboda panorámy nie je
    /// istá); ZOZNAM.TXT má v hlavičke vyznačenie zmien a licenciu (CC BY, CC BY-SA) a rozbor ju preskočí.
    #[test]
    fn h386_bez_modernych_soch_a_vyznacenie_zmien() {
        for b in baliky() {
            for p in &b.parametre {
                assert!(
                    !p.contains("Statues in Bratislava") && !p.contains("Sculptures in Slovakia"),
                    "{}: {p}",
                    b.meno
                );
            }
        }
        let umenie = balik("slovenske-umenie").unwrap();
        assert!(
            umenie.parametre.iter().any(|p| p == "commons:Sculptures by Alojz Rigele"),
            "staré diela ostali"
        );
        let z = Zoznam {
            zaznamy: vec![Zaznam {
                subor: "0123456789abcdef.jpg".into(),
                bajtov: 3,
                odtlacok: "b3:00".into(),
                polozka: Polozka {
                    id: "commons:File:A.jpg".into(),
                    autor: "Eva".into(),
                    licencia: Some(Licencia::Cc0),
                    odkaz: "https://commons.wikimedia.org/wiki/File:A.jpg".into(),
                    ..Default::default()
                },
            }],
        };
        let t = z.text("Slovensko");
        assert!(
            t.contains("# Úprava: každý obrázok je zmenšený") && t.contains("orezané na pomer 16 : 9"),
            "{t}"
        );
        assert!(t.contains("nie sú súčasťou ORCHIDEA ani pod jej licenciou Apache-2.0"), "{t}");
        assert!(t.lines().filter(|r| !r.starts_with('#')).count() == 1, "poznámka je len v riadkoch #");
        assert_eq!(Zoznam::z_textu(&t), z, "rozbor poznámku preskočí – zoznam sa nezmení");
        assert!(POZNAMKA_ZOZNAMU.lines().all(|r| r.starts_with("# ") && r.chars().count() <= 118));
    }

    /// **H240 – filter licencií:** CC0, voľné dielo, CC BY, CC BY-SA (aj IGO a národné verzie) áno; NC, ND,
    /// GFDL, „Copyrighted free use“, prázdne a neznáme nie; kód do zoznamu sa prečíta späť.
    #[test]
    fn h240_filter_licencii() {
        for (t, l) in [
            ("CC0", Licencia::Cc0),
            ("cc0", Licencia::Cc0),
            ("Public domain", Licencia::VolneDielo),
            ("pd", Licencia::VolneDielo),
            ("CC BY 4.0", Licencia::CcBy("4.0".into())),
            ("cc-by-2.5-pl", Licencia::CcBy("2.5 pl".into())),
            ("CC BY-SA 4.0", Licencia::CcBySa("4.0".into())),
            ("cc-by-sa-3.0-igo", Licencia::CcBySa("3.0 IGO".into())),
            ("CC BY-SA 3.0 IGO", Licencia::CcBySa("3.0 IGO".into())),
        ] {
            assert_eq!(Licencia::z_textu(t), Some(l.clone()), "{t}");
            assert_eq!(Licencia::z_textu(&l.kod()), Some(l), "kód späť");
        }
        for zle in [
            "CC BY-NC 4.0",
            "cc-by-nc-sa-4.0",
            "CC BY-ND 2.0",
            "GFDL",
            "GFDL 1.2 + CC BY-SA 3.0",
            "Copyrighted free use",
            "Attribution",
            "",
            "CC BY-SA 4.0 alebo hocičo",
            "All rights reserved",
        ] {
            assert_eq!(Licencia::z_textu(zle), None, "{zle}");
        }
        assert_eq!(Licencia::VolneDielo.text("sk"), "voľné dielo");
        assert_eq!(Licencia::VolneDielo.text("en"), "public domain");
        assert!(Licencia::CcBy("4.0".into()).s_autorom() && !Licencia::Cc0.s_autorom());
    }

    /// Vymyslená odpoveď Commons v tvare dokumentácie API:Imageinfo (`formatversion=2`): 6 súborov – vyhovuje
    /// 2 (CC BY-SA s autorom v HTML, voľné dielo NASA), zakázaná licencia, na výšku, malý, `personality`.
    pub(crate) const ODPOVED: &str = r#"{"batchcomplete":true,"continue":{"gcmcontinue":"file|42414e534b41|123","continue":"gcmcontinue||"},
      "query":{"pages":[
        {"pageid":1,"ns":6,"title":"File:Bojnice castle 2019.jpg","imagerepository":"local","imageinfo":[{
          "thumburl":"https://upload.example/thumb/a/ab/Bojnice.jpg/1920px-Bojnice.jpg","thumbwidth":1920,"thumbheight":1280,
          "url":"https://upload.example/a/ab/Bojnice.jpg","descriptionurl":"https://commons.wikimedia.org/wiki/File:Bojnice_castle_2019.jpg",
          "width":6000,"height":4000,"size":9000000,"mime":"image/jpeg",
          "extmetadata":{"ObjectName":{"value":"Bojnický zámok","source":"description"},
            "Artist":{"value":"<a href=\"//commons.wikimedia.org/wiki/User:Jan\" title=\"User:Jan\">J\u00e1n &amp; Eva</a>","source":"commons-desc-page"},
            "LicenseShortName":{"value":"CC BY-SA 4.0","source":"commons-desc-page"},"License":{"value":"cc-by-sa-4.0"},
            "AttributionRequired":{"value":"true"},"Restrictions":{"value":""},"DateTimeOriginal":{"value":"2019-05-01 10:00:00"}}}]},
        {"pageid":2,"ns":6,"title":"File:Danube from ISS.jpg","imageinfo":[{
          "thumburl":"https://upload.example/thumb/d/Danube.jpg/1920px-Danube.jpg","thumbwidth":1920,"thumbheight":1080,
          "descriptionurl":"https://commons.wikimedia.org/wiki/File:Danube_from_ISS.jpg","width":4256,"height":2394,"mime":"image/jpeg",
          "extmetadata":{"Artist":{"value":"NASA"},"LicenseShortName":{"value":"Public domain"},"License":{"value":"pd"},
            "AttributionRequired":{"value":"false"}}}]},
        {"pageid":3,"ns":6,"title":"File:Nekomercne.jpg","imageinfo":[{"thumburl":"https://upload.example/n.jpg","thumbwidth":1920,
          "width":4000,"height":3000,"mime":"image/jpeg","extmetadata":{"Artist":{"value":"X"},"LicenseShortName":{"value":"CC BY-NC 4.0"}}}]},
        {"pageid":4,"ns":6,"title":"File:Na vysku.jpg","imageinfo":[{"thumburl":"https://upload.example/v.jpg","thumbwidth":1920,
          "width":3000,"height":4000,"mime":"image/jpeg","extmetadata":{"Artist":{"value":"X"},"LicenseShortName":{"value":"CC0"}}}]},
        {"pageid":5,"ns":6,"title":"File:Maly.jpg","imageinfo":[{"thumburl":"https://upload.example/m.jpg","thumbwidth":1920,
          "width":1280,"height":720,"mime":"image/jpeg","extmetadata":{"Artist":{"value":"X"},"LicenseShortName":{"value":"CC0"}}}]},
        {"pageid":6,"ns":6,"title":"File:Ludia.jpg","imageinfo":[{"thumburl":"https://upload.example/l.jpg","thumbwidth":1920,
          "width":4000,"height":2500,"mime":"image/jpeg","extmetadata":{"Artist":{"value":"X"},"LicenseShortName":{"value":"CC BY 4.0"},
          "Restrictions":{"value":"personality"}}}]}
      ]}}"#;

    /// **H246:** cudzí vstup – veľa `&` bez `;` (rýchlo), dlhé polia ZOZNAM.TXT orezané, najviac 5000 záznamov.
    #[test]
    fn h246_cudzi_vstup_obmedzeny() {
        assert_eq!(text_z_html(&"&".repeat(400_000), 5), "&&&&…");
        let r = |i: usize, autor: &str| {
            format!("{} | x:{i} | 1 | b3:00 | {autor} | CC0 | n | | z | o", meno_suboru(&i.to_string()))
        };
        let z = Zoznam::z_textu(&r(1, &"a".repeat(100_000)));
        assert_eq!(z.zaznamy[0].polozka.autor.chars().count(), 200);
        let t: String = (0..NAJVIAC_POLOZIEK_SERVERA + 10).map(|i| r(i, "a") + "\n").collect();
        assert_eq!(Zoznam::z_textu(&t).zaznamy.len(), NAJVIAC_POLOZIEK_SERVERA);
    }

    /// **H240 – rozbor odpovede API Commons** (vymyslená vzorka): položky s autorom z HTML (entity), licenciou,
    /// názvom, rokom a odkazom; pokračovanie; `maxlag` → počkať; iná chyba; adresa otázky (kategória, zmenšenina,
    /// pokračovanie zakódované).
    #[test]
    fn h240_rozbor_odpovede_commons() {
        let o = Commons.rozober(ODPOVED.as_bytes()).unwrap();
        assert_eq!(o.polozky.len(), 2, "{:?}", o.polozky);
        assert_eq!(o.preskocene, 4);
        assert_eq!(o.pokracovanie.as_deref(), Some("file|42414e534b41|123"));
        let p = &o.polozky[0];
        assert_eq!(p.id, "commons:File:Bojnice castle 2019.jpg");
        assert_eq!(p.autor, "Ján & Eva");
        assert_eq!(p.nazov, "Bojnický zámok");
        assert_eq!(p.rok, "2019");
        assert_eq!(p.licencia, Some(Licencia::CcBySa("4.0".into())));
        assert_eq!(p.zdroj, "Wikimedia Commons");
        assert!(p.adresa.ends_with("1920px-Bojnice.jpg"));
        assert_eq!(p.odkaz, "https://commons.wikimedia.org/wiki/File:Bojnice_castle_2019.jpg");
        let n = &o.polozky[1];
        assert_eq!((n.autor.as_str(), n.nazov.as_str()), ("NASA", "Danube from ISS"));
        assert_eq!(n.licencia, Some(Licencia::VolneDielo));
        let chyba = br#"{"error":{"code":"maxlag","info":"Waiting for a database server: 7 seconds lagged.","lag":7}}"#;
        assert_eq!(Commons.rozober(chyba), Err(ChybaZdroja::Pockaj(5)));
        assert!(matches!(Commons.rozober(br#"{"error":{"code":"badvalue"}}"#), Err(ChybaZdroja::Ina(_))));
        assert!(matches!(Commons.rozober(b"<html>"), Err(ChybaZdroja::Ina(_))));
        assert_eq!(Commons.rozober(br#"{"batchcomplete":true}"#).unwrap(), OdpovedZdroja::default());
        let a = Commons.otazka("Quality images of Slovakia", Some("file|AB|1"), 1920);
        assert!(a.starts_with(
            "https://commons.wikimedia.org/w/api.php?action=query&format=json&formatversion=2&maxlag=5"
        ));
        assert!(a.contains("&gcmtitle=Category%3AQuality%20images%20of%20Slovakia&gcmtype=file"), "{a}");
        assert!(a.contains("&iiurlwidth=1920") && a.contains("&gcmcontinue=file%7CAB%7C1"), "{a}");
        assert_eq!(text_z_html("A&#39;b &#x2014; <i>c</i>&nbsp;&unknown; &", 80), "A'b — c &unknown; &");
        assert_eq!(text_z_html("abcdefghij", 5), "abcd…");
        assert!(user_agent("klic", "2026-12-12").contains("(+https://github.com/tarzanislav/orchidea)"));
        assert!(!user_agent("klic", "x").contains('@'), "bez e-mailu");
    }

    /// Skúšobná sieť: odpovede podľa adresy, počíta žiadosti.
    #[derive(Default)]
    pub(crate) struct Skusobna {
        pub ziadosti: Vec<String>,
        pub odpovede: Vec<(String, Result<Vec<u8>, ChybaZdroja>)>,
    }

    impl Siet for Skusobna {
        fn ziskaj(&mut self, adresa: &str, _: usize) -> Result<Vec<u8>, ChybaZdroja> {
            self.ziadosti.push(adresa.to_string());
            self.odpovede
                .iter()
                .find(|(a, _)| adresa.contains(a.as_str()))
                .map(|x| x.1.clone())
                .unwrap_or(Err(ChybaZdroja::Ina("404".into())))
        }
    }

    pub(crate) fn priecinok(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("h240-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// „JPEG“ pre skúšky – úprava len pridá značku (skutočný orez skúša KLÍČ a formáty).
    fn uprav(d: &[u8], _: Zobrazenie) -> Result<Vec<u8>, String> {
        let mut v = vec![0xFF, 0xD8, 0xFF];
        v.extend(d);
        Ok(v)
    }

    fn balik_skusky() -> Balik {
        rozober_baliky("slovensko | Slovensko | Slovensko | Slovakia | commons | vyplnit | 3 | Kat A; Kat B")
            .unwrap()
            .remove(0)
    }

    /// **H240 – sťahovanie a limity:** otázka → 2 položky → 2 obrázky (ZOZNAM.TXT s veľkosťou a odtlačkom) →
    /// ďalšia kategória; limit balíka (3) a bajtov = Plny; 429 = počkať a ten istý obrázok znova; po
    /// [`Stahovanie::znova`] sa nič nestiahne druhýkrát (žiadna žiadosť na tie isté obrázky).
    /// **H241 (H246 S7, D2):** výpadok siete pri otázke na zoznam – parameter sa nepreskočí, čakanie hodinu, potom tá
    /// istá kategória; odpoveď servera (HTTP 404) – kategória sa preskočí; import dodrží najviac obrázkov balíka.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h241_vypadok_siete_a_limit_importu() {
        let koren = priecinok("vypadok");
        let b = balik_skusky();
        let mut s = Skusobna::default();
        s.odpovede.push(("Kat%20A".into(), Err(ChybaZdroja::Ina("spojenie (TimedOut)".into()))));
        let mut st = Stahovanie::default();
        assert_eq!(st.krok(&koren, &b, &mut s, &uprav, Limity::KRABICKA), Krok::Pockaj(PO_VYPADKU_SIETE));
        // H249: hodinu čaká len výpadok siete; zlá adresa (KLÍČ „HTTP“, zberač „odpoveď HTTP …“) je trvalá chyba
        for e in [
            "spojenie TimedOut",
            "preklad mena",
            "TLS",
            "šifrované spojenie (TLS) zlyhalo",
            "preklad mena servera zlyhal",
        ] {
            assert!(je_vypadok_siete(e), "{e}");
        }
        for e in ["HTTP", "HTTP 404", "telo InvalidData", "odpoveď HTTP sa nedá prečítať"] {
            assert!(!je_vypadok_siete(e), "{e}");
        }
        s.odpovede[0].1 = Err(ChybaZdroja::Ina("HTTP 404".into()));
        assert!(matches!(st.krok(&koren, &b, &mut s, &uprav, Limity::KRABICKA), Krok::Chyba(_)));
        assert!(s.ziadosti[1].contains("Kat%20A"), "po výpadku tá istá kategória");
        st.krok(&koren, &b, &mut s, &uprav, Limity::KRABICKA);
        assert!(s.ziadosti[2].contains("Kat%20B"), "po 404 ďalšia: {:?}", s.ziadosti);
        // import: karta má už 119 obrázkov balíka slovensko (najviac 120) – z dvoch sa vezme jeden
        let zdroj_dir = priecinok("vypadok-zdroj");
        s.odpovede[0].1 = Ok(ODPOVED.as_bytes().to_vec());
        s.odpovede.push(("1920px-Bojnice".into(), Ok(b"bojnice".to_vec())));
        s.odpovede.push(("1920px-Danube".into(), Ok(b"dunaj".to_vec())));
        let mut st = Stahovanie::default();
        for _ in 0..3 {
            st.krok(&zdroj_dir, &b, &mut s, &uprav, Limity::KRABICKA);
        }
        let mut zip = Vec::new();
        zapis_zip(&zdroj_dir, &["slovensko"], &mut zip, 0).unwrap();
        let karta = priecinok("vypadok-karta");
        let dir = karta.join("slovensko");
        std::fs::create_dir_all(&dir).unwrap();
        let mut z = Zoznam::default();
        for i in 0..balik("slovensko").unwrap().najviac - 1 {
            let d = [0xFF, 0xD8, 0xFF, i as u8];
            let id = format!("commons:File:{i}.jpg");
            let subor = meno_suboru(&id);
            std::fs::write(dir.join(&subor), d).unwrap();
            let polozka = Polozka { id, licencia: Some(Licencia::Cc0), ..Default::default() };
            z.zaznamy.push(Zaznam { subor, bajtov: 4, odtlacok: odtlacok(&d), polozka });
        }
        z.zapis(&dir, "Slovensko").unwrap();
        let r = importuj(Cursor::new(zip), &karta, NAJVIAC_BAJTOV_KARTY).unwrap();
        assert_eq!((r.novych, r.preskocenych), (1, 1), "{r:?}");
        for d in [koren, zdroj_dir, karta] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// **H241 (H246 S1) – server zberača, len pribúda:** ZOZNAM.TXT sa len predlžuje (starý obsah je vždy
    /// začiatkom nového), poškodený obrázok sa neprepíše – nový súbor `id#2` a nový riadok na konci (platí posledný),
    /// sirota s tým istým obsahom sa len zapíše do zoznamu; v priečinku balíka nikdy dočasný súbor.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h241_server_len_pribuda() {
        let koren = priecinok("len-pribuda");
        let dir = koren.join("slovensko");
        let b = balik_skusky();
        let mut s = Skusobna::default();
        s.odpovede.push(("Kat%20A".into(), Ok(ODPOVED.as_bytes().to_vec())));
        s.odpovede.push(("1920px-Bojnice".into(), Ok(b"bojnice".to_vec())));
        s.odpovede.push(("1920px-Danube".into(), Ok(b"dunaj".to_vec())));
        let lim = Limity::SERVER;
        let mut st = Stahovanie::default();
        assert!(matches!(st.krok(&koren, &b, &mut s, &uprav, lim), Krok::Otazka { novych: 2, .. }));
        assert_eq!(st.krok(&koren, &b, &mut s, &uprav, lim), Krok::Obrazok { bajtov: 10 });
        let prvy = std::fs::read(dir.join(ZOZNAM)).unwrap();
        assert!(String::from_utf8_lossy(&prvy).starts_with("# ORCHIDEA"), "hlavička");
        assert_eq!(st.krok(&koren, &b, &mut s, &uprav, lim), Krok::Obrazok { bajtov: 8 });
        let druhy = std::fs::read(dir.join(ZOZNAM)).unwrap();
        assert!(druhy.starts_with(&prvy) && druhy.len() > prvy.len(), "len pripísané na koniec");
        // poškodený obrázok: neprepíše sa, nový súbor id#2 a nový riadok
        let bojnice = Zoznam::citaj(&dir).zaznamy[0].clone();
        std::fs::write(dir.join(&bojnice.subor), b"poskodeny").unwrap();
        let mut st2 = Stahovanie::default();
        assert!(matches!(st2.krok(&koren, &b, &mut s, &uprav, lim), Krok::Otazka { novych: 1, .. }));
        assert_eq!(st2.krok(&koren, &b, &mut s, &uprav, lim), Krok::Obrazok { bajtov: 10 });
        assert_eq!(std::fs::read(dir.join(&bojnice.subor)).unwrap(), b"poskodeny", "starý ostal");
        let treti = std::fs::read(dir.join(ZOZNAM)).unwrap();
        assert!(treti.starts_with(&druhy));
        let z = Zoznam::citaj(&dir);
        let novy = z.podla_id(&bojnice.polozka.id).unwrap();
        assert_eq!(novy.subor, meno_suboru(&format!("{}#2", bojnice.polozka.id)));
        assert!(je_cely(&dir, novy) && z.zaznamy.len() == 2);
        // sirota s tým istým obsahom (obrázok zapísaný, zoznam nie) – súbor sa nepíše, riadok pribudne
        let sirota = Zaznam { subor: meno_suboru("commons:File:X.jpg"), ..novy.clone() };
        std::fs::write(dir.join(&sirota.subor), [0xFF, 0xD8, 0xFF, b'x']).unwrap();
        assert_eq!(
            zapis_len_pribuda(&koren, &dir, "commons:File:X.jpg", &[0xFF, 0xD8, 0xFF, b'x']).unwrap(),
            sirota.subor
        );
        // neukončený posledný riadok (výpadok) – nový riadok začne na novom riadku
        std::fs::OpenOptions::new()
            .append(true)
            .open(dir.join(ZOZNAM))
            .unwrap()
            .write_all(b"neuplny | riadok")
            .unwrap();
        pripis_do_zoznamu(
            &dir,
            "Slovensko",
            &Zaznam {
                polozka: Polozka { id: "commons:File:X.jpg".into(), ..novy.polozka.clone() },
                ..sirota
            },
        )
        .unwrap();
        assert_eq!(Zoznam::citaj(&dir).zaznamy.len(), 3);
        // v priečinku balíka žiadny dočasný súbor; dočasné len v balicky/
        assert!(
            std::fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .all(|e| !e.file_name().to_string_lossy().ends_with(".tmp"))
        );
        let _ = std::fs::remove_dir_all(&koren);
    }

    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h240_stahovanie_bez_duplikatov_a_limity() {
        let koren = priecinok("stahovanie");
        let b = balik_skusky();
        let mut s = Skusobna::default();
        s.odpovede.push(("Kat%20A".into(), Ok(ODPOVED.as_bytes().to_vec())));
        s.odpovede.push(("1920px-Bojnice".into(), Err(ChybaZdroja::Pockaj(30))));
        let mut st = Stahovanie::default();
        let lim = Limity::KRABICKA;
        assert_eq!(st.krok(&koren, &b, &mut s, &uprav, lim), Krok::Otazka { novych: 2, preskocenych: 4 });
        assert_eq!(st.krok(&koren, &b, &mut s, &uprav, lim), Krok::Pockaj(30), "429 – Retry-After");
        s.odpovede[1].1 = Ok(b"bojnice".to_vec());
        s.odpovede.push(("1920px-Danube".into(), Ok(b"dunaj".to_vec())));
        assert_eq!(st.krok(&koren, &b, &mut s, &uprav, lim), Krok::Obrazok { bajtov: 10 });
        assert_eq!(st.krok(&koren, &b, &mut s, &uprav, lim), Krok::Obrazok { bajtov: 8 });
        let z = Zoznam::citaj(&koren.join("slovensko"));
        assert_eq!(z.zaznamy.len(), 2);
        assert!(z.zaznamy.iter().all(|x| je_cely(&koren.join("slovensko"), x)));
        assert_eq!(z.zaznamy[0].polozka.licencia, Some(Licencia::CcBySa("4.0".into())));
        // pokračovanie tej istej kategórie: rovnaká odpoveď – nič nové, žiadne sťahovanie
        let pred = s.ziadosti.len();
        assert_eq!(st.krok(&koren, &b, &mut s, &uprav, lim), Krok::Otazka { novych: 0, preskocenych: 4 });
        assert_eq!(s.ziadosti.len(), pred + 1);
        assert!(s.ziadosti.last().unwrap().contains("gcmcontinue=file%7C"));
        // znova od začiatku – len otázky, obrázky nie
        st.znova();
        let mut st2 = Stahovanie::default();
        for st in [&mut st, &mut st2] {
            let pred = s.ziadosti.len();
            let k = st.krok(&koren, &b, &mut s, &uprav, lim);
            assert_eq!(k, Krok::Otazka { novych: 0, preskocenych: 4 });
            assert!(s.ziadosti[pred..].iter().all(|a| !a.contains("1920px")), "{:?}", &s.ziadosti[pred..]);
        }
        // limit bajtov – plný
        let plny = Limity { poloziek: None, bajtov: 100, len_pribuda: false };
        assert_eq!(st.krok(&koren, &b, &mut s, &uprav, plny), Krok::Plny);
        // limit položiek balíka (2 → plný)
        assert_eq!(
            st.krok(
                &koren,
                &b,
                &mut s,
                &uprav,
                Limity { poloziek: Some(2), bajtov: u64::MAX, len_pribuda: false }
            ),
            Krok::Plny
        );
        // poškodený súbor sa stiahne znova (nie je celý)
        let dunaj = Zoznam::citaj(&koren.join("slovensko")).zaznamy[1].clone();
        std::fs::write(koren.join("slovensko").join(&dunaj.subor), b"zle").unwrap();
        let mut st3 = Stahovanie::default();
        st3.krok(&koren, &b, &mut s, &uprav, lim);
        let pred = s.ziadosti.len();
        assert_eq!(st3.krok(&koren, &b, &mut s, &uprav, lim), Krok::Obrazok { bajtov: 8 });
        assert!(s.ziadosti[pred].contains("1920px-Danube"));
        assert_eq!(Zoznam::citaj(&koren.join("slovensko")).zaznamy.len(), 2, "nič nezdvojené");
        let _ = std::fs::remove_dir_all(&koren);
    }

    /// **H240 – balík zip, import a duplikáty** (vlastník 09:24): export → import do prázdnej karty (všetko nové)
    /// → sťahovanie: žiadna žiadosť na tie isté obrázky → import toho istého zipu znova: žiadna zmena; zip slip
    /// a iné súbory = nerozbalí sa nič; neznámy balík a poškodený obrázok sa preskočia; limit bajtov.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h240_zip_import_bez_duplikatov() {
        let zdroj_dir = priecinok("zip-zdroj");
        let b = balik_skusky();
        let mut s = Skusobna::default();
        s.odpovede.push(("Kat%20A".into(), Ok(ODPOVED.as_bytes().to_vec())));
        s.odpovede.push(("1920px-Bojnice".into(), Ok(b"bojnice".to_vec())));
        s.odpovede.push(("1920px-Danube".into(), Ok(b"dunaj".to_vec())));
        let mut st = Stahovanie::default();
        for _ in 0..3 {
            st.krok(&zdroj_dir, &b, &mut s, &uprav, Limity::KRABICKA);
        }
        let mut zip = Vec::new();
        let (n, bajtov) = zapis_zip(&zdroj_dir, &["slovensko", "nezname"], &mut zip, 1_765_530_000).unwrap();
        assert_eq!((n, bajtov as usize), (2, zip.len()));
        // import do prázdnej karty
        let karta = priecinok("zip-karta");
        let r = importuj(Cursor::new(zip.clone()), &karta, NAJVIAC_BAJTOV_KARTY).unwrap();
        assert_eq!(r, SuhrnImportu { balikov: 1, novych: 2, rovnakych: 0, preskocenych: 0 });
        assert_eq!(Zoznam::citaj(&karta.join("slovensko")), Zoznam::citaj(&zdroj_dir.join("slovensko")));
        // sťahovanie po importe – len otázka, žiadne obrázky
        let mut st = Stahovanie::default();
        let pred = s.ziadosti.len();
        assert_eq!(
            st.krok(&karta, &b, &mut s, &uprav, Limity::KRABICKA),
            Krok::Otazka { novych: 0, preskocenych: 4 }
        );
        assert_eq!(s.ziadosti.len(), pred + 1);
        // ten istý zip znova – žiadna zmena
        let pred_zoznam = std::fs::read(karta.join("slovensko").join(ZOZNAM)).unwrap();
        let r = importuj(Cursor::new(zip.clone()), &karta, NAJVIAC_BAJTOV_KARTY).unwrap();
        assert_eq!(r, SuhrnImportu { balikov: 1, novych: 0, rovnakych: 2, preskocenych: 0 });
        assert_eq!(std::fs::read(karta.join("slovensko").join(ZOZNAM)).unwrap(), pred_zoznam);
        assert_eq!(std::fs::read_dir(karta.join("slovensko")).unwrap().count(), 3);
        // zip slip a iný súbor – nerozbalí sa nič
        for zle in
            ["../slovensko/0123456789abcdef.jpg", "slovensko/../../x.jpg", "slovensko/skript.sh", "x.jpg"]
        {
            let d = if crate::zip::bezpecna_cesta(zle).is_some() {
                let mut z = crate::zip::ZapisZip::novy(Vec::new());
                z.pridaj("zem-z-vesmiru/ZOZNAM.TXT", b"", 0).unwrap();
                z.pridaj(zle, b"\xFF\xD8\xFFzle", 0).unwrap();
                z.dokonci().unwrap().0
            } else {
                // nebezpečné meno vlastný zápis odmietne – podvrhnúť ho priamo do bajtov balíka
                zip_s_menom(zle)
            };
            let k = priecinok("zip-slip");
            assert!(importuj(Cursor::new(d), &k, NAJVIAC_BAJTOV_KARTY).is_err(), "{zle}");
            assert_eq!(std::fs::read_dir(&k).unwrap().count(), 0, "{zle}: nič");
            let _ = std::fs::remove_dir_all(&k);
        }
        // limit bajtov – nič nové
        let k = priecinok("zip-limit");
        let r = importuj(Cursor::new(zip.clone()), &k, 5).unwrap();
        assert_eq!((r.novych, r.preskocenych), (0, 2));
        let _ = std::fs::remove_dir_all(&k);
        // poškodený obrázok v zipe (CRC) sa preskočí, ostatné idú
        let mut zly = zip.clone();
        let i = zly.windows(7).position(|w| w == b"bojnice").unwrap();
        zly[i] ^= 1;
        let k = priecinok("zip-poskodeny");
        let r = importuj(Cursor::new(zly), &k, NAJVIAC_BAJTOV_KARTY).unwrap();
        assert_eq!((r.novych, r.preskocenych), (1, 1));
        let _ = std::fs::remove_dir_all(&k);
        for d in [zdroj_dir, karta] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// Balík zip s jedným súborom `meno` (aj nebezpečným) – podvrh pre skúšku zip slip.
    fn zip_s_menom(meno: &str) -> Vec<u8> {
        let mut z = crate::zip::ZapisZip::novy(Vec::new());
        let nahradne = "a".repeat(meno.len());
        z.pridaj(&nahradne, b"\xFF\xD8\xFFzle", 0).unwrap();
        let (d, _) = z.dokonci().unwrap();
        // meno je v miestnej hlavičke aj ústrednom adresári – rovnaká dĺžka, prepíše sa na oboch miestach
        let mut out = d.clone();
        let n = nahradne.as_bytes();
        let mut i = 0;
        while let Some(p) = out[i..].windows(n.len()).position(|w| w == n) {
            out[i + p..i + p + n.len()].copy_from_slice(meno.as_bytes());
            i += p + n.len();
        }
        out
    }

    /// **H240:** balíky zip na USB – v koreni a v priečinku SETRICE (veľkosť písmen nerozhoduje), iné súbory nie.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h240_zipy_na_usb() {
        let k = priecinok("usb");
        std::fs::write(k.join("slovensko.zip"), b"").unwrap();
        std::fs::write(k.join("film.mkv"), b"").unwrap();
        std::fs::create_dir_all(k.join("Setrice")).unwrap();
        std::fs::write(k.join("Setrice").join("VSETKY-SETRICE.ZIP"), b"").unwrap();
        std::fs::create_dir_all(k.join("ine")).unwrap();
        std::fs::write(k.join("ine").join("x.zip"), b"").unwrap();
        let v: Vec<String> =
            zipy_v(&k).iter().map(|p| p.strip_prefix(&k).unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(v.len(), 2, "{v:?}");
        let _ = std::fs::remove_dir_all(&k);
    }

    /// **H252:** server dá krabičke obrázky, ktoré nemá, po jednom; krabička ich zapíše ako import (nič dvakrát).
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h252_obrazky_zo_zberaca() {
        let t = std::env::temp_dir().join(format!("h252-setrice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let (server, karta) = (t.join("server"), t.join("karta"));
        let b = balik("slovensko").unwrap();
        let mut zoznam = Zoznam::default();
        for i in 0..3u8 {
            let d = vec![0xFF, 0xD8, 0xFF, i, 1, 2, 3];
            let subor = format!("{i:016x}.jpg");
            zapis_obrazok(&server.join("slovensko"), &subor, &d).unwrap();
            let p = Polozka {
                id: format!("commons:File:{i}.jpg"),
                licencia: Some(Licencia::Cc0),
                ..Default::default()
            };
            zoznam.zaznamy.push(Zaznam { subor, bajtov: d.len() as u64, odtlacok: odtlacok(&d), polozka: p });
        }
        zoznam.zapis(&server.join("slovensko"), b.nadpis("sk")).unwrap();
        let mut pribudlo = 0;
        for _ in 0..5 {
            let mam: Vec<String> =
                Zoznam::citaj(&karta.join("slovensko")).zaznamy.iter().map(|z| z.odtlacok.clone()).collect();
            let odp = odpoved_obrazka(&server, &ziadost_obrazka("slovensko", &mam)).unwrap();
            let o = odpoved_obrazka_z_bajtov(&odp).unwrap();
            assert_eq!(o.na_serveri, 3);
            assert_eq!(o.zostava, 3 - mam.len());
            match o.obrazok {
                Some((z, d)) => {
                    // poškodený obrázok sa nezapíše
                    assert!(pridaj_zo_zberaca(&karta, "slovensko", z.clone(), &d[1..], u64::MAX).is_err());
                    assert!(pridaj_zo_zberaca(&karta, "slovensko", z.clone(), &d, u64::MAX).unwrap());
                    assert!(!pridaj_zo_zberaca(&karta, "slovensko", z, &d, u64::MAX).unwrap(), "dvakrát nie");
                    pribudlo += 1;
                }
                None => break,
            }
        }
        assert_eq!(pribudlo, 3);
        assert!(ziadost_obrazka_z_bajtov(b"balik=../x\n").is_err());
        let _ = std::fs::remove_dir_all(&t);
    }

    /// Zbierka skúšky: `n` obrázkov balíka slovensko na „serveri“ (rôzne odtlačky).
    fn zbierka(server: &Path, n: usize) -> Zoznam {
        let b = balik("slovensko").unwrap();
        let mut zoznam = Zoznam::default();
        for i in 0..n {
            let d = vec![0xFF, 0xD8, 0xFF, (i >> 8) as u8, i as u8, 7, 7, 7];
            let subor = format!("{i:016x}.jpg");
            zapis_obrazok(&server.join("slovensko"), &subor, &d).unwrap();
            let p = Polozka {
                id: format!("commons:File:{i}.jpg"),
                licencia: Some(Licencia::Cc0),
                ..Default::default()
            };
            zoznam.zaznamy.push(Zaznam { subor, bajtov: d.len() as u64, odtlacok: odtlacok(&d), polozka: p });
        }
        zoznam.zapis(&server.join("slovensko"), b.nadpis("sk")).unwrap();
        zoznam
    }

    /// **H335 – výber:** strop, mesačný posun o `vymena`, rozpočet bajtov, stálosť (rovnaký výber pri rovnakom
    /// mesiaci) a malá zmena výberu, keď do zbierky pribudne obrázok.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h335_vyber_strop_a_mesacna_vymena() {
        let t = priecinok("h335-vyber");
        let z = zbierka(&t, 40);
        let o = |v: &[&Zaznam]| v.iter().map(|x| x.odtlacok.clone()).collect::<HashSet<String>>();
        let m = |mesiac| Vyber { strop: 12, vymena: 3, mesiac, bajtov: u64::MAX };
        let (a, a2, b) = (vyber(&z.zaznamy, &m(0)), vyber(&z.zaznamy, &m(0)), vyber(&z.zaznamy, &m(1)));
        assert_eq!(a.len(), 12);
        assert_eq!(o(&a), o(&a2), "bez stavu – rovnaký výber");
        assert_eq!(o(&a).intersection(&o(&b)).count(), 9, "mesačne sa vymenia 3 z 12");
        // po obehu zbierky (40 obrázkov, posun 3) sa vystriedali všetky
        let vsetky: HashSet<String> = (0..14).flat_map(|i| o(&vyber(&z.zaznamy, &m(i)))).collect();
        assert_eq!(vsetky.len(), 40);
        // zbierka menšia ako strop – všetko, bez posunu
        assert_eq!(vyber(&z.zaznamy[..5], &m(7)).len(), 5);
        // rozpočet bajtov (obrázok skúšky má 8 B)
        assert_eq!(vyber(&z.zaznamy, &Vyber { bajtov: 40, ..m(0) }).len(), 5);
        assert!(vyber(&[], &m(0)).is_empty());
        // nový obrázok v zbierke zmení výber najviac o jeden obrázok
        let mut vacsia = z.clone();
        let d = b"\xFF\xD8\xFFnovy".to_vec();
        vacsia.zaznamy.push(Zaznam {
            subor: "ffff.jpg".into(),
            bajtov: d.len() as u64,
            odtlacok: odtlacok(&d),
            polozka: Polozka { id: "commons:File:novy.jpg".into(), ..Default::default() },
        });
        assert!(o(&a).difference(&o(&vyber(&vacsia.zaznamy, &m(0)))).count() <= 1);
        assert_eq!((mesiac_vyberu(2026, 12), mesiac_vyberu(2027, 1), mesiac_vyberu(2028, 3)), (0, 1, 15));
        assert_eq!(mesiac_vyberu(2020, 1), 0);
        let v = Vyber::podla(80, 10, 2027, 2);
        assert_eq!((v.strop, v.vymena, v.mesiac), (80, 10, 2));
        assert_eq!(v.bajtov * baliky().len() as u64, NAJVIAC_BAJTOV_KARTY);
        let _ = std::fs::remove_dir_all(&t);
    }

    /// **H335 – krabička len kopíruje a strieda:** zberač dáva obrázky výberu po jednom; pri plnom balíku krabička
    /// za nový obrázok vyradí jeden, ktorý zberač označil (`vyrad=`) – balík sa nezmenší ani neprerastie strop,
    /// na serveri sa nič nezmení; bez označenia sa nič nemaže. Stará krabička (bez výmeny) polia navyše nečíta.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h335_kopirovanie_strop_a_vymena_na_krabicke() {
        let t = priecinok("h335-vymena");
        let (server, karta) = (t.join("server"), t.join("karta"));
        let z = zbierka(&server, 20);
        let kolo = |mesiac: u32, karta: &Path| -> (usize, usize) {
            let v = Vyber { strop: 6, vymena: 2, mesiac, bajtov: u64::MAX };
            let (mut pribudlo, mut vyradene) = (0, 0);
            for _ in 0..30 {
                let mam = odtlacky_na_karte(&karta.join("slovensko"));
                let odp = odpoved_obrazka_s(&server, &ziadost_obrazka("slovensko", &mam), &v).unwrap();
                let o = odpoved_obrazka_z_bajtov(&odp).unwrap();
                assert_eq!((o.na_serveri, o.strop), (6, Some(6)));
                let Some((zz, d)) = o.obrazok else {
                    assert_eq!(o.zostava, 0);
                    break;
                };
                let (p, w) =
                    pridaj_zo_zberaca_s(karta, "slovensko", zz, &d, u64::MAX, o.strop, &o.vyrad).unwrap();
                assert!(p, "obrázok výberu sa na kartu zmestí (strop alebo výmena)");
                pribudlo += 1;
                vyradene += usize::from(w);
                assert!(odtlacky_na_karte(&karta.join("slovensko")).len() <= 6, "nikdy nad strop");
            }
            (pribudlo, vyradene)
        };
        assert_eq!(kolo(0, &karta), (6, 0), "prvé naplnenie po strop – nič sa nevyradí");
        assert_eq!(kolo(0, &karta), (0, 0), "ten istý mesiac – nič na práci");
        assert_eq!(kolo(1, &karta), (2, 2), "nový mesiac – dva staršie von, dva iné dnu");
        let na_karte = odtlacky_na_karte(&karta.join("slovensko"));
        assert_eq!(na_karte.len(), 6);
        let v1 = Vyber { strop: 6, vymena: 2, mesiac: 1, bajtov: u64::MAX };
        let vyber1: HashSet<String> = vyber(&z.zaznamy, &v1).iter().map(|x| x.odtlacok.clone()).collect();
        assert_eq!(
            na_karte.iter().cloned().collect::<HashSet<_>>(),
            vyber1,
            "na karte je práve výber mesiaca"
        );
        // na karte ostali len súbory zo zoznamu (vyradené sú preč), server má stále všetko
        let suborov = std::fs::read_dir(karta.join("slovensko")).unwrap().count();
        assert_eq!(suborov, 6 + 1, "6 obrázkov a ZOZNAM.TXT");
        assert_eq!(pocet_obrazkov(&server.join("slovensko")), 20, "v zbierke zberača sa nič nemaže");
        // plný balík bez označenia od zberača: nič sa nepridá ani nezmaže
        let cudzi = z.zaznamy.iter().find(|x| !vyber1.contains(&x.odtlacok)).unwrap().clone();
        let d = std::fs::read(server.join("slovensko").join(&cudzi.subor)).unwrap();
        assert_eq!(
            pridaj_zo_zberaca_s(&karta, "slovensko", cudzi.clone(), &d, u64::MAX, Some(6), &[]).unwrap(),
            (false, false)
        );
        assert_eq!(odtlacky_na_karte(&karta.join("slovensko")).len(), 6);
        // strop od zberača nikdy nad najviac balíka; bez stropu (starý zberač) platí STROP_KRABICKY
        assert!(STROP_KRABICKY <= balik("slovensko").unwrap().najviac);
        // záznam bez súboru sa do žiadosti nepočíta
        let prvy = Zoznam::citaj(&karta.join("slovensko")).zaznamy[0].clone();
        std::fs::remove_file(karta.join("slovensko").join(&prvy.subor)).unwrap();
        assert_eq!(odtlacky_na_karte(&karta.join("slovensko")).len(), 5);
        // stará krabička: hlavička s poľami navyše sa prečíta, celá zbierka bez stropu ako doteraz
        let stara =
            odpoved_obrazka_z_bajtov(&odpoved_obrazka(&server, &ziadost_obrazka("slovensko", &[])).unwrap());
        let stara = stara.unwrap();
        assert_eq!((stara.na_serveri, stara.strop, stara.vyrad.len()), (20, None, 0));
        let _ = std::fs::remove_dir_all(&t);
    }

    /// **H335:** zdroj parametra a balík len so zdrojmi pracovníka.
    #[test]
    fn h335_zdroje_balika() {
        let s = balik("slovensko").unwrap();
        assert!(s.parametre.iter().all(|p| zdroj_parametra(&s, p) == "commons"));
        let u = balik("slovenske-umenie").unwrap();
        let zdroje: HashSet<&str> = u.parametre.iter().map(|p| zdroj_parametra(&u, p)).collect();
        assert_eq!(zdroje, HashSet::from(["webumenia", "commons"]));
        let len_web = u.len_zdroje(&["webumenia".to_string()]);
        assert!(
            !len_web.parametre.is_empty() && len_web.parametre.iter().all(|p| p.starts_with("webumenia:"))
        );
        assert!(s.len_zdroje(&["met".to_string()]).parametre.is_empty());
        // každý parameter zabudovaných balíkov patrí známemu zdroju rozvrhu
        for b in baliky() {
            for p in &b.parametre {
                assert!(crate::rozvrh::ZDROJE.contains(&zdroj_parametra(&b, p)), "{} {p}", b.meno);
            }
        }
    }
}

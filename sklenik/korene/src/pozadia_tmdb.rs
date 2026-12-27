//! **H484 – pozadia filmov a seriálov z TMDB pre šetrič Filmy cez zberač v domácej sieti** (vlastník 27. 12. 2026
//! 17:31: „postupne zozbiera obrázky pre šetrič, nech začne najnovšími a nech to zosynchronizuje do jedného adresára
//! … u mňa v PC, ktorý sa bude distribuovať do krabičiek“; „nech je program šetrný k TMDB, nech nás nebloknú“).
//!
//! ```text
//! TMDB ──(len server zberača, 1 požiadavka / 4 s)──▶ MERANIA\_setric-pozadia\tmdb-*.jpg + ZOZNAM.TXT
//!                                                        │ synchronizácia (len server → PC)
//!                                                        ▼
//!                                         PC vlastníka (rovnaký priečinok – zdroj pre súkromný obraz)
//! krabička (proces 1) ──ziadost=pozadia-tmdb co=zoznam mam=<odtlačok>──▶ zberač (server, inak PC)
//!                     ◀── index bez názvov (súbor, druh, TMDB, id položky S3, cesta TMDB, veľkosť, SHA-256, deň)
//!                     ──co=obrazok subor=<meno>──▶ jeden obrázok (najviac 1 za 20 s, len tituly jej knižnice)
//! ```
//!
//! - **ZOZNAM.TXT** ([`Zaznam`]) má aj názvy (pre vlastníka – súkromný priečinok doma); krabičke ide len **index bez
//!   názvov** ([`Polozka`]). Názvy nikdy na GitHub, do vydaní, denníka ani okna zberača (tam len počty).
//! - **Podmienky TMDB:** obsah najviac 6 mesiacov – obrázok starší ako [`OBNOVIT_PO_DNOCH`] dní od stiahnutia
//!   z TMDB zberač zmaže (titul príde znova na rad); krabička dostane **pôvodný deň stiahnutia**, aby aj ona
//!   zmazala včas ([`Polozka::den`]).
//! - **Len domáca sieť:** protokol ide kanálom zberača (kľúč domácnosti); mimo domu zberač nie je a krabička si
//!   pozadia berie sama z TMDB (H483). Kľúč TMDB krabičke zberač kvôli tomu nikdy neposiela.

use std::collections::HashSet;
use std::path::Path;

use crate::krajiny::Druh;

/// Žiadosť krabičky (pole `ziadost`).
pub const ZIADOST: &str = "pozadia-tmdb";
/// Priečinok v koreni meraní zberača (`MERANIA\_setric-pozadia\`).
pub const PRIECINOK_ZBERACA: &str = "_setric-pozadia";
/// **Priečinok pribalených pozadí na 2. oddiele kľúča** (súkromný obraz Zapisovača – „Pribaliť údaje z tohto PC“):
/// obrázky s menom zberača a ZOZNAM.TXT (len pribalené riadky). Podpriečinok priečinka pozadí šetriča H483
/// (`ORCHIDEA/PAMAT/POZADIA-TMDB/`) – údržba H483 maže v ňom `.jpg` bez záznamu vo svojom priebehu, podpriečinok
/// nechá; šetrič ich číta podľa ZOZNAM.TXT a po [`OBNOVIT_PO_DNOCH`] dňoch od stiahnutia ich zmaže ([`zastarane`]).
pub const PRIECINOK_KARTY: &str = "ORCHIDEA/PAMAT/POZADIA-TMDB/PRIBALENE";
/// Zoznam obrázkov priečinka (prepisuje sa – synchronizácia ho prenáša celý, len server → PC).
pub const ZOZNAM: &str = "ZOZNAM.TXT";
/// **Podmienky TMDB (najviac 6 mesiacov):** obrázok starší ako toľko dní od stiahnutia sa zmaže.
pub const OBNOVIT_PO_DNOCH: u32 = 120;
/// Krabička nekopíruje obrázok, ktorému do zmazania ostáva menej ako toľko dní (zbytočný prenos).
pub const NEKOPIROVAT_POSLEDNYCH_DNI: u32 = 7;
/// Najväčší obrázok (správa zberača má strop 8 MiB).
pub const NAJVIAC_BAJTOV_OBRAZKA: usize = 6 << 20;
/// Najviac položiek indexu v odpovedi (~120 B na riadok → pod 8 MiB).
pub const NAJVIAC_POLOZIEK: usize = 50_000;
/// Krabička: najviac jeden obrázok zo zberača za tento čas (chladný systém).
pub const KRABICKA_KAZDYCH_S: u64 = 20;
/// Krabička: index sa pýta najskôr po tomto čase (zmena = nový odtlačok).
pub const INDEX_KAZDYCH_S: u64 = 6 * 3600;

const ZNACKA: &str = "OPZ1";

/// Cesta obrázka TMDB (`/abc123.jpg`): lomka, 1–64 znakov `A–Z a–z 0–9 _ -`, prípona `.jpg`.
pub fn je_cesta_tmdb(c: &str) -> bool {
    c.strip_prefix('/').and_then(|x| x.strip_suffix(".jpg")).is_some_and(|k| {
        (1..=64).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    })
}

/// Meno súboru na zberači: `tmdb-<f|s>-<TMDB id>-<cesta bez lomky>` – každé pozadie má svoje meno (synchronizácia
/// súbor nikdy neprepisuje, len pridá alebo – po 120 dňoch – zmaže). Zlá cesta → `None`.
pub fn meno_suboru(druh: Druh, tmdb: u64, cesta: &str) -> Option<String> {
    let d = if druh == Druh::Serial { "s" } else { "f" };
    (je_cesta_tmdb(cesta) && tmdb > 0).then(|| format!("tmdb-{d}-{tmdb}-{}", &cesta[1..]))
}

/// Platné meno obrázka priečinka (len také zberač vydá a len také smie zmazať).
pub fn je_meno_obrazka(m: &str) -> bool {
    let Some(z) = m.strip_prefix("tmdb-") else { return false };
    let mut p = z.splitn(3, '-');
    matches!(p.next(), Some("f" | "s"))
        && p.next().is_some_and(|n| !n.is_empty() && n.len() <= 12 && n.bytes().all(|b| b.is_ascii_digit()))
        && p.next().is_some_and(|c| je_cesta_tmdb(&format!("/{c}")))
}

/// Platné id položky S3: 1–100 znakov bez `|`, medzier a riadiacich znakov ([`crate::oznacenia_s3::platne_id`]).
pub fn platne_id(id: &str) -> bool {
    crate::oznacenia_s3::platne_id(id)
}

/// Text do poľa ZOZNAM.TXT: bez `|` a riadiacich znakov, najviac 200 znakov.
fn pole(t: &str) -> String {
    t.chars()
        .map(|c| if c == '|' || c.is_control() { ' ' } else { c })
        .take(200)
        .collect::<String>()
        .trim()
        .into()
}

/// SHA-256 šestnástkovo (vlastný kód ORCHIDEE).
pub fn sha256(d: &[u8]) -> String {
    use orchidea_kryptografia::Odtlacok;
    orchidea_kryptografia::sha2::Sha256::z(d).iter().map(|b| format!("{b:02x}")).collect()
}

fn je_sha(t: &str) -> bool {
    t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit())
}

// ---------------------------------------------------------------------------------------------- ZOZNAM.TXT

/// Riadok ZOZNAM.TXT – **s názvami** (súkromný priečinok vlastníka). `Debug` bez názvov a id.
#[derive(Clone, PartialEq, Eq)]
pub struct Zaznam {
    pub subor: String,
    pub druh: Druh,
    pub tmdb: u64,
    pub id_s3: String,
    pub rok: Option<u32>,
    pub nazov: String,
    pub povodny: String,
    /// deň stiahnutia z TMDB (UNIX dni)
    pub den: u32,
    pub sha256: String,
    /// cesta TMDB (`/abc.jpg`) – krabička podľa nej pomenuje súbor rovnako ako pri vlastnom sťahovaní (H483)
    pub cesta: String,
    pub bajtov: u64,
    /// osolený kľúč uloženej knižnice S3, z ktorej titul je (meno súboru v `_kniznica-s3`)
    pub kniznica: String,
}

impl std::fmt::Debug for Zaznam {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Zaznam({}, rok {:?}, deň {}, {} B)", self.druh.text(), self.rok, self.den, self.bajtov)
    }
}

impl Zaznam {
    /// Riadok: `súbor|druh|tmdb|id S3|rok|názov|pôvodný názov|dátum|SHA-256|cesta|bajtov|knižnica`.
    pub fn riadok(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.subor,
            self.druh.text(),
            self.tmdb,
            self.id_s3,
            self.rok.map_or(String::new(), |r| r.to_string()),
            pole(&self.nazov),
            pole(&self.povodny),
            crate::krajiny::datum(self.den),
            self.sha256,
            self.cesta,
            self.bajtov,
            self.kniznica
        )
    }

    pub fn z_riadku(r: &str) -> Option<Zaznam> {
        let p: Vec<&str> = r.trim_end_matches(['\r', '\n']).split('|').collect();
        if p.len() != 12 {
            return None;
        }
        let z = Zaznam {
            subor: p[0].to_string(),
            druh: Druh::z_textu(p[1])?,
            tmdb: p[2].parse().ok().filter(|&n| n > 0)?,
            id_s3: p[3].to_string(),
            rok: if p[4].is_empty() { None } else { Some(p[4].parse().ok()?) },
            nazov: p[5].to_string(),
            povodny: p[6].to_string(),
            den: crate::krajiny::den_z_datumu(p[7])?,
            sha256: p[8].to_string(),
            cesta: p[9].to_string(),
            bajtov: p[10].parse().ok()?,
            kniznica: p[11].to_string(),
        };
        (je_meno_obrazka(&z.subor)
            && meno_suboru(z.druh, z.tmdb, &z.cesta).as_deref() == Some(z.subor.as_str())
            && platne_id(&z.id_s3)
            && je_sha(&z.sha256))
        .then_some(z)
    }
}

/// Celý ZOZNAM.TXT (poradie = poradie zberu: najnovšie tituly prvé).
pub fn zoznam_z_textu(t: &str) -> Vec<Zaznam> {
    t.lines().filter(|r| !r.starts_with('#')).filter_map(Zaznam::z_riadku).collect()
}

/// Text ZOZNAM.TXT (CRLF – vlastník ho otvára vo Windows).
pub fn zoznam_do_textu(z: &[Zaznam]) -> String {
    let mut t = String::from(
        "# ORCHIDEA – pozadia šetriča Filmy z TMDB (H484). Súkromný priečinok domácnosti – nezverejňovať.\r\n\
         # This product uses the TMDB API but is not endorsed or certified by TMDB.\r\n\
         # súbor|druh|tmdb|id položky S3|rok|názov|pôvodný názov|dátum stiahnutia|SHA-256|cesta TMDB|bajtov|knižnica\r\n",
    );
    for x in z {
        t += &x.riadok();
        t += "\r\n";
    }
    t
}

/// Riadok je ešte dosť čerstvý na kopírovanie či pribalenie (do zmazania podľa podmienok TMDB ostáva viac ako
/// [`NEKOPIROVAT_POSLEDNYCH_DNI`] dní).
pub fn cerstvy(den: u32, dnes: u32) -> bool {
    dnes.saturating_add(NEKOPIROVAT_POSLEDNYCH_DNI) < den.saturating_add(OBNOVIT_PO_DNOCH)
}

/// **Podmienky TMDB (6 mesiacov):** riadky, ktoré treba zmazať (stiahnuté pred [`OBNOVIT_PO_DNOCH`] dňami a viac).
pub fn zastarane(zoznam: &[Zaznam], dnes: u32) -> impl Iterator<Item = &Zaznam> {
    zoznam.iter().filter(move |z| dnes >= z.den.saturating_add(OBNOVIT_PO_DNOCH))
}

/// ZOZNAM.TXT z priečinka (nič = prázdny).
pub fn citaj_zoznam(dir: &Path) -> Vec<Zaznam> {
    std::fs::read_to_string(dir.join(ZOZNAM)).map(|t| zoznam_z_textu(&t)).unwrap_or_default()
}

// --------------------------------------------------------------------------------------- index pre krabičku

/// Položka indexu pre krabičku – **bez názvov**. `Debug` bez id.
#[derive(Clone, PartialEq, Eq)]
pub struct Polozka {
    pub subor: String,
    pub druh: Druh,
    pub tmdb: u64,
    pub id_s3: String,
    pub cesta: String,
    pub bajtov: u64,
    pub sha256: String,
    /// deň stiahnutia z TMDB – krabička zmaže obrázok najneskôr o [`OBNOVIT_PO_DNOCH`] dní od neho
    pub den: u32,
}

impl std::fmt::Debug for Polozka {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Polozka({}, deň {}, {} B)", self.druh.text(), self.den, self.bajtov)
    }
}

impl Polozka {
    fn riadok(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}",
            self.subor,
            self.druh.text(),
            self.tmdb,
            self.id_s3,
            self.cesta,
            self.bajtov,
            self.sha256,
            self.den
        )
    }

    fn z_riadku(r: &str) -> Option<Polozka> {
        let p: Vec<&str> = r.split('|').collect();
        if p.len() != 8 {
            return None;
        }
        let x = Polozka {
            subor: p[0].into(),
            druh: Druh::z_textu(p[1])?,
            tmdb: p[2].parse().ok().filter(|&n| n > 0)?,
            id_s3: p[3].into(),
            cesta: p[4].into(),
            bajtov: p[5].parse().ok().filter(|&b| b > 0 && b <= NAJVIAC_BAJTOV_OBRAZKA as u64)?,
            sha256: p[6].into(),
            den: p[7].parse().ok()?,
        };
        (meno_suboru(x.druh, x.tmdb, &x.cesta).as_deref() == Some(x.subor.as_str())
            && platne_id(&x.id_s3)
            && je_sha(&x.sha256))
        .then_some(x)
    }

    /// Obrázok je ešte dosť čerstvý na kopírovanie (podmienky TMDB).
    pub fn cerstva(&self, dnes: u32) -> bool {
        cerstvy(self.den, dnes)
    }
}

/// Index zo ZOZNAM.TXT – len položky knižnice `kniznica` (ak je), bez názvov, v poradí zberu.
pub fn index(zoznam: &[Zaznam], kniznica: Option<&str>) -> Vec<Polozka> {
    zoznam
        .iter()
        .filter(|z| kniznica.is_none_or(|k| z.kniznica == k))
        .take(NAJVIAC_POLOZIEK)
        .map(|z| Polozka {
            subor: z.subor.clone(),
            druh: z.druh,
            tmdb: z.tmdb,
            id_s3: z.id_s3.clone(),
            cesta: z.cesta.clone(),
            bajtov: z.bajtov,
            sha256: z.sha256.clone(),
            den: z.den,
        })
        .collect()
}

fn index_do_textu(v: &[Polozka]) -> String {
    v.iter().map(|p| p.riadok() + "\n").collect()
}

/// Odtlačok indexu (BLAKE3, prvých 16 bajtov šestnástkovo).
pub fn odtlacok_indexu(v: &[Polozka]) -> String {
    crate::aktualizacia::odtlacok(index_do_textu(v).as_bytes())[..16]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

// ---------------------------------------------------------------------------------------------- protokol

/// Žiadosť krabičky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ziadost {
    /// index; `mam` = odtlačok indexu, ktorý krabička má (`None` = nič); `kniznica` = osolený kľúč knižnice S3
    Zoznam { mam: Option<String>, kniznica: Option<String> },
    /// jeden obrázok podľa mena
    Obrazok { subor: String },
}

fn platny_odtlacok(t: &str) -> bool {
    t.len() == 32 && t.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn ziadost_do_bajtov(z: &Ziadost) -> Vec<u8> {
    match z {
        Ziadost::Zoznam { mam, kniznica } => {
            let mut t = format!("{ZNACKA} co=zoznam mam={}", mam.as_deref().unwrap_or("-"));
            if let Some(k) = kniznica {
                t += &format!(" kniznica={k}");
            }
            t + "\n"
        }
        Ziadost::Obrazok { subor } => format!("{ZNACKA} co=obrazok subor={subor}\n"),
    }
    .into_bytes()
}

pub fn ziadost_z_bajtov(d: &[u8]) -> Result<Ziadost, &'static str> {
    if d.len() > 1024 {
        return Err("žiadosť je priveľká");
    }
    let t = std::str::from_utf8(d).map_err(|_| "žiadosť nie je UTF-8")?;
    let mut c = t.trim().split(' ');
    if c.next() != Some(ZNACKA) {
        return Err("bez značky");
    }
    let polia: Vec<(&str, &str)> = c.filter_map(|p| p.split_once('=')).collect();
    let daj = |k: &str| polia.iter().find(|(x, _)| *x == k).map(|(_, v)| *v);
    match daj("co") {
        Some("zoznam") => Ok(Ziadost::Zoznam {
            mam: daj("mam").filter(|m| platny_odtlacok(m)).map(str::to_string),
            kniznica: match daj("kniznica") {
                None => None,
                Some(k) if crate::kniznica_s3::platny_kluc(k) => Some(k.to_string()),
                Some(_) => return Err("zlý kľúč knižnice"),
            },
        }),
        Some("obrazok") => match daj("subor") {
            Some(s) if je_meno_obrazka(s) => Ok(Ziadost::Obrazok { subor: s.to_string() }),
            _ => Err("zlé meno obrázka"),
        },
        _ => Err("neznáma žiadosť pozadí"),
    }
}

/// Odpoveď zberača.
#[derive(Clone, PartialEq, Eq)]
pub enum Odpoved {
    /// index sa nezmenil
    BezZmeny,
    /// nový index (odtlačok, položky)
    Zoznam { odtlacok: String, polozky: Vec<Polozka> },
    /// obrázok (meno, bajty)
    Obrazok { subor: String, data: Vec<u8> },
    /// obrázok už nie je (zmazaný – 120 dní alebo miesto)
    Nic,
}

impl std::fmt::Debug for Odpoved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Odpoved::BezZmeny => write!(f, "BezZmeny"),
            Odpoved::Nic => write!(f, "Nic"),
            Odpoved::Zoznam { polozky, .. } => write!(f, "Zoznam({} položiek)", polozky.len()),
            Odpoved::Obrazok { data, .. } => write!(f, "Obrazok({} B)", data.len()),
        }
    }
}

pub fn odpoved_do_bajtov(o: &Odpoved) -> Vec<u8> {
    match o {
        Odpoved::BezZmeny => format!("{ZNACKA} bez_zmeny\n").into_bytes(),
        Odpoved::Nic => format!("{ZNACKA} nic\n").into_bytes(),
        Odpoved::Zoznam { odtlacok, polozky } => format!(
            "{ZNACKA} zoznam odtlacok={odtlacok} pocet={}\n{}",
            polozky.len(),
            index_do_textu(polozky)
        )
        .into_bytes(),
        Odpoved::Obrazok { subor, data } => {
            let mut v = format!("{ZNACKA} obrazok subor={subor} bajtov={}\n", data.len()).into_bytes();
            v.extend_from_slice(data);
            v
        }
    }
}

pub fn odpoved_z_bajtov(d: &[u8]) -> Result<Odpoved, &'static str> {
    let i = d.iter().position(|&b| b == b'\n').ok_or("bez hlavičky")?;
    let h = std::str::from_utf8(&d[..i]).map_err(|_| "hlavička nie je UTF-8")?;
    let telo = &d[i + 1..];
    let mut c = h.split(' ');
    if c.next() != Some(ZNACKA) {
        return Err("bez značky");
    }
    let druh = c.next().unwrap_or_default();
    let polia: Vec<(&str, &str)> = c.filter_map(|p| p.split_once('=')).collect();
    let daj = |k: &str| polia.iter().find(|(x, _)| *x == k).map(|(_, v)| *v);
    match druh {
        "bez_zmeny" => Ok(Odpoved::BezZmeny),
        "nic" => Ok(Odpoved::Nic),
        "zoznam" => {
            let odtlacok = daj("odtlacok").filter(|o| platny_odtlacok(o)).ok_or("zlý odtlačok")?.to_string();
            let t = std::str::from_utf8(telo).map_err(|_| "index nie je UTF-8")?;
            let polozky: Vec<Polozka> =
                t.lines().filter_map(Polozka::z_riadku).take(NAJVIAC_POLOZIEK).collect();
            if odtlacok_indexu(&polozky) != odtlacok {
                return Err("odtlačok indexu nesedí");
            }
            Ok(Odpoved::Zoznam { odtlacok, polozky })
        }
        "obrazok" => {
            let subor = daj("subor").filter(|s| je_meno_obrazka(s)).ok_or("zlé meno obrázka")?.to_string();
            let n: usize = daj("bajtov").and_then(|n| n.parse().ok()).ok_or("bez dĺžky")?;
            if n != telo.len() || n == 0 || n > NAJVIAC_BAJTOV_OBRAZKA {
                return Err("zlá dĺžka obrázka");
            }
            Ok(Odpoved::Obrazok { subor, data: telo.to_vec() })
        }
        _ => Err("neznáma odpoveď pozadí"),
    }
}

/// **Zberač (server aj PC zrkadlo):** odpoveď na žiadosť z priečinka `dir` (`_setric-pozadia`). V priečinku sa nič
/// nemení. Popis do okna len počtom (pri novom indexe), inak `None`.
pub fn odpoved_zberaca(dir: &Path, d: &[u8]) -> Result<(Vec<u8>, Option<String>), String> {
    match ziadost_z_bajtov(d).map_err(str::to_string)? {
        Ziadost::Zoznam { mam, kniznica } => {
            let v = index(&citaj_zoznam(dir), kniznica.as_deref());
            let o = odtlacok_indexu(&v);
            if mam.as_deref() == Some(o.as_str()) {
                return Ok((odpoved_do_bajtov(&Odpoved::BezZmeny), None));
            }
            let popis = format!("pozadia šetriča – index {} obrázkov", v.len());
            Ok((odpoved_do_bajtov(&Odpoved::Zoznam { odtlacok: o, polozky: v }), Some(popis)))
        }
        Ziadost::Obrazok { subor } => {
            let p = dir.join(&subor);
            let o = match std::fs::metadata(&p) {
                Ok(m) if m.is_file() && m.len() as usize <= NAJVIAC_BAJTOV_OBRAZKA => Odpoved::Obrazok {
                    data: std::fs::read(&p).map_err(|e| format!("obrázok sa nedá čítať ({:?})", e.kind()))?,
                    subor,
                },
                _ => Odpoved::Nic,
            };
            Ok((odpoved_do_bajtov(&o), None))
        }
    }
}

/// **Krabička:** ďalší obrázok na kopírovanie – prvý v poradí zberu (najnovšie tituly prvé), ktorý patrí titulu jej
/// knižnice (`moje` = id položiek S3), je dosť čerstvý a krabička ho ešte nemá (`ma`).
pub fn dalsi_na_kopirovanie<'a>(
    index: &'a [Polozka],
    moje: &HashSet<String>,
    ma: &dyn Fn(&Polozka) -> bool,
    dnes: u32,
) -> Option<&'a Polozka> {
    index.iter().find(|p| moje.contains(&p.id_s3) && p.cerstva(dnes) && !ma(p))
}

/// **Krabička:** prijatý obrázok sedí s položkou indexu (meno, dĺžka, SHA-256, začiatok JPEG).
pub fn over_obrazok(p: &Polozka, subor: &str, data: &[u8]) -> Result<(), &'static str> {
    if subor != p.subor || data.len() as u64 != p.bajtov {
        return Err("iný obrázok alebo dĺžka");
    }
    if !data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Err("nie je JPEG");
    }
    if sha256(data) != p.sha256 {
        return Err("SHA-256 nesedí");
    }
    Ok(())
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn zaznam(i: u64, k: &str) -> Zaznam {
        let cesta = format!("/vymysl{i}.jpg");
        let data = obrazok(i);
        Zaznam {
            subor: meno_suboru(Druh::Film, 1000 + i, &cesta).unwrap(),
            druh: Druh::Film,
            tmdb: 1000 + i,
            id_s3: format!("t{i}"),
            rok: Some(2020 + i as u32),
            nazov: format!("Vymyslený|film {i}"),
            povodny: String::new(),
            den: 20_000,
            sha256: sha256(&data),
            cesta,
            bajtov: data.len() as u64,
            kniznica: k.into(),
        }
    }

    fn obrazok(i: u64) -> Vec<u8> {
        let mut v = vec![0xFF, 0xD8, 0xFF, 0xE0];
        v.extend(std::iter::repeat_n(i as u8, 100 + i as usize));
        v
    }

    #[test]
    fn h484_mena_a_cesty() {
        assert!(je_cesta_tmdb("/abc_XYZ-09.jpg"));
        for zla in ["abc.jpg", "/a/b.jpg", "/../x.jpg", "/x.png", "/.jpg", "/x y.jpg"] {
            assert!(!je_cesta_tmdb(zla), "{zla}");
        }
        let m = meno_suboru(Druh::Serial, 42, "/abc.jpg").unwrap();
        assert_eq!(m, "tmdb-s-42-abc.jpg");
        assert!(je_meno_obrazka(&m));
        for zle in
            ["tmdb-x-42-abc.jpg", "tmdb-f--abc.jpg", "tmdb-f-1-../a.jpg", "ZOZNAM.TXT", "tmdb-f-1-a.jpg.tmp"]
        {
            assert!(!je_meno_obrazka(zle), "{zle}");
        }
        assert_eq!(meno_suboru(Druh::Film, 0, "/a.jpg"), None);
    }

    #[test]
    fn h484_zoznam_tam_a_spat_bez_mien_v_debug() {
        let v = vec![zaznam(1, "0123456789abcdef"), zaznam(2, "fedcba9876543210")];
        let t = zoznam_do_textu(&v);
        let z = zoznam_z_textu(&t);
        assert_eq!(z.len(), 2);
        assert_eq!(z[0].nazov, "Vymyslený film 1", "| v názve nahradené");
        assert_eq!(z[1], Zaznam { nazov: "Vymyslený film 2".into(), ..v[1].clone() });
        assert!(!format!("{:?}", z[0]).contains("Vymyslený") && !format!("{:?}", z[0]).contains("t1"));
        assert!(zoznam_z_textu("x|film|1|t|2020|a|b|2026-01-01|zle|/a.jpg|1|k\n").is_empty());
    }

    /// **H484 – protokol krabička ↔ zberač:** index bez názvov, len knižnica krabičky, `bez_zmeny` pri rovnakom
    /// odtlačku, obrázok s overením SHA-256, zmazaný obrázok = `nic`; v priečinku sa nič nemení.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h484_protokol_index_a_obrazok() {
        let tmp =
            if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() };
        let dir = tmp.join(format!("h484-korene-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let v =
            vec![zaznam(1, "0123456789abcdef"), zaznam(2, "fedcba9876543210"), zaznam(3, "0123456789abcdef")];
        std::fs::write(dir.join(ZOZNAM), zoznam_do_textu(&v)).unwrap();
        for (i, z) in v.iter().enumerate() {
            std::fs::write(dir.join(&z.subor), obrazok(i as u64 + 1)).unwrap();
        }
        let pred = std::fs::read_dir(&dir).unwrap().count();
        // index len knižnice krabičky, bez názvov
        let z = Ziadost::Zoznam { mam: None, kniznica: Some("0123456789abcdef".into()) };
        let (b, popis) = odpoved_zberaca(&dir, &ziadost_do_bajtov(&z)).unwrap();
        assert!(popis.unwrap().contains("index 2 obrázkov"));
        assert!(!String::from_utf8_lossy(&b).contains("Vymyslený"), "index bez názvov");
        let Ok(Odpoved::Zoznam { odtlacok, polozky }) = odpoved_z_bajtov(&b) else { panic!() };
        assert_eq!(polozky.iter().map(|p| p.id_s3.as_str()).collect::<Vec<_>>(), ["t1", "t3"]);
        // rovnaký odtlačok → bez zmeny
        let z = Ziadost::Zoznam { mam: Some(odtlacok), kniznica: Some("0123456789abcdef".into()) };
        let (b, _) = odpoved_zberaca(&dir, &ziadost_do_bajtov(&z)).unwrap();
        assert_eq!(odpoved_z_bajtov(&b), Ok(Odpoved::BezZmeny));
        // krabička: len svoje tituly, čerstvé, ktoré ešte nemá – v poradí zberu
        let moje: HashSet<String> = ["t3".to_string(), "t9".into()].into();
        let p = dalsi_na_kopirovanie(&polozky, &moje, &|_| false, 20_010).unwrap();
        assert_eq!(p.id_s3, "t3");
        assert!(dalsi_na_kopirovanie(&polozky, &moje, &|x| x.id_s3 == "t3", 20_010).is_none());
        assert!(
            dalsi_na_kopirovanie(&polozky, &moje, &|_| false, 20_000 + 115).is_none(),
            "o chvíľu 120 dní"
        );
        // obrázok
        let z = Ziadost::Obrazok { subor: p.subor.clone() };
        let (b, _) = odpoved_zberaca(&dir, &ziadost_do_bajtov(&z)).unwrap();
        let Ok(Odpoved::Obrazok { subor, data }) = odpoved_z_bajtov(&b) else { panic!() };
        assert_eq!(over_obrazok(p, &subor, &data), Ok(()));
        let mut zle = data.clone();
        zle[5] ^= 1;
        assert!(over_obrazok(p, &subor, &zle).is_err());
        let chyba = Ziadost::Obrazok { subor: "tmdb-f-9-nie.jpg".into() };
        let (b, _) = odpoved_zberaca(&dir, &ziadost_do_bajtov(&chyba)).unwrap();
        assert_eq!(odpoved_z_bajtov(&b), Ok(Odpoved::Nic));
        // zlé žiadosti
        for zla in [
            &b"OPZ1 co=obrazok subor=../ZOZNAM.TXT\n"[..],
            b"OPZ1 co=x\n",
            b"XXX\n",
            b"OPZ1 co=zoznam kniznica=zly\n",
        ] {
            assert!(ziadost_z_bajtov(zla).is_err());
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), pred, "zberač v priečinku nič nemení");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

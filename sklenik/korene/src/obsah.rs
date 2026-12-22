//! **H362 – obsah Domova na diaľku pre krabičky mimo LAN** (obraz u používateľa, `rezim=pouzivatel`, H340).
//!
//! Krabička u používateľa nemá zberač, takže balík `_domov` (H162 – meno a ikona dlaždice S3), pravidlá
//! tematických zoznamov (H206) ani šetriče zo zberača nikdy nedostane. Preto môže podpísaný stav kanála (H350,
//! [`crate::kanal`]) niesť aj **druh `obsah`** – balík povolených súborov zo `ZBER_MERANI\_domov`:
//!
//! ```text
//! stav-pouzivatel.txt (podpísaný):  obsah verzia=2026-12-27-1830
//!                                   obsah cas=1798392600
//!                                   obsah subor=S3/IKONA.PNG 20123 <BLAKE3>
//!                                   obsah subor=TEMATICKE-ZOZNAMY.TXT 812 <BLAKE3>
//! vydanie:                          obsah--S3--IKONA.PNG, obsah--TEMATICKE-ZOZNAMY.TXT …
//! krabička (2. oddiel):             ORCHIDEA/OBSAH/<verzia>/S3/IKONA.PNG …, OBSAH.TXT, ukazovateľ aktualny-1|2
//! ```
//!
//! - **Biely zoznam** ([`POVOLENE`]): len `S3/APLIKACIA.TXT`, `S3/IKONA.PNG|JPG`, `TEMATICKE-ZOZNAMY.TXT`,
//!   `SETRICE/BALIKY.TXT` (zoznam balíkov šetričov) a `SETRICE/PRAVIDLA.TXT` (stratégia šetričov – len
//!   `na_krabicke=`, `vymena_mesacne=`). Každý súbor sa overí aj obsahom ([`over_subor`]: UTF-8 a limity, ikona podľa
//!   podpisu PNG/JPEG s rozmerom, rozbor zoznamu a pravidiel šetričov). Nič iné – **žiadne súkromné údaje** (miesto
//!   domácnosti `_poloha.txt`, IPTV, tokeny, párovanie S3, voľby v Nastaveniach) – sa do obsahu nedostane ani na
//!   krabičke neprijme. **S2 nikdy (H366):** vydanie je verejné a súkromná aplikácia S2 sa nesmie menovať ani
//!   ukazovať – nástroj jej priečinok neotvorí, krabička `S2/…` (`obsah--S2--…`) odmietne ako mimo bieleho zoznamu.
//! - **Podpis a BLAKE3:** obsah platí len zo stavu s platným podpisom ECDSA ([`zo_stavu`]); každý súbor sa overí
//!   veľkosťou aj odtlačkom BLAKE3 zo stavu. Čokoľvek nesedí → **nič** (na karte sa nič nezmení).
//! - **Len novší:** čas vydania `obsah cas=` musí byť väčší ako pri uloženom obsahu ([`posud`]) – starší podpísaný
//!   obsah sa nedá prehrať znova.
//! - **Atomické prepnutie** ([`nainstaluj`]): nová verzia sa celá zapíše do `<verzia>.novy/` (`fsync` každého
//!   súboru), premenuje na `<verzia>/` a až potom sa prepne **ukazovateľ** – dva sloty `aktualny-1|2` s poradím
//!   a BLAKE3 (vzor H162): výpadok prúdu kedykoľvek nechá platnú predošlú verziu. Čítanie ([`aktualny`]) overí
//!   BLAKE3 každého súboru; poškodená verzia → staršia zo slotov, inak nič (platí nižší zdroj).
//! - Obsah je na **2. (dátovom) oddiele**, nikdy na zavádzacom; nič sa nereštartuje – Domov ho prevezme ako balík
//!   zo zberača. **Údaje používateľa sa nikdy neprepíšu:** obsah má vlastný priečinok a je len vrstva pod nimi.
//! - **Súkromie:** `Debug` ani [`Nacitany::popis`] nevypíšu mená ani obsah – len cesty bieleho zoznamu a počty.

use crate::aktualizacia::{self as balik, Subor};
use crate::{domov, kanal, rozvrh, setrice, tematicke};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Druh v mene súboru vydania (`obsah--S3--IKONA.PNG`).
pub const DRUH: &str = "obsah";
/// Predpona podpísaných riadkov obsahu v stave kanála. Starší KLÍČ (H350) ich preskočí – kľúč `obsah verzia` je pre
/// popis balíka R264 neznáme pole.
pub const PREDPONA: &str = "obsah ";
/// Priečinok obsahu na 2. oddiele karty (USB kľúča) krabičky.
pub const PRIECINOK_KARTY: &str = "ORCHIDEA/OBSAH";
/// Popis verzie v jej priečinku (riadky `obsah …` bez podpisu – overené pri inštalácii).
pub const POPIS: &str = "OBSAH.TXT";
/// Sloty ukazovateľa na aktuálnu verziu (`aktualny-1|2`).
const SLOT: &str = "aktualny";
/// Prípona priečinka rozpísanej verzie.
const NOVY: &str = ".novy";
/// Najviac bajtov celého obsahu (ikona do 1 MiB, texty, pravidlá, šetriče).
pub const NAJVIAC_SPOLU: u64 = 3 << 20;
/// Najväčší súbor šetričov (`SETRICE/BALIKY.TXT`, `SETRICE/PRAVIDLA.TXT`).
pub const NAJVIAC_SETRICE: usize = 64 << 10;
/// Priečinok šetričov v `_domov`.
pub const PRIECINOK_SETRICOV: &str = "SETRICE";

/// **Biely zoznam** ciest obsahu (relatívne k `_domov`). Ikona aplikácie je najviac jedna (PNG alebo JPG).
/// **H366:** nič z S2 (súkromná aplikácia – vydanie je verejné).
pub const POVOLENE: [&str; 6] = [
    "S3/APLIKACIA.TXT",
    "S3/IKONA.PNG",
    "S3/IKONA.JPG",
    "TEMATICKE-ZOZNAMY.TXT",
    "SETRICE/BALIKY.TXT",
    "SETRICE/PRAVIDLA.TXT",
];

/// Kľúče, ktoré smú byť v `SETRICE/PRAVIDLA.TXT` (stratégia obrázkov na krabičke – nič o iných krabičkách).
pub const KLUCE_PRAVIDIEL: [&str; 2] = ["na_krabicke", "vymena_mesacne"];

/// Obsah z podpísaného stavu kanála: verzia, čas vydania a súbory (cesta z [`POVOLENE`], veľkosť, BLAKE3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Obsah {
    pub verzia: String,
    /// čas vydania (sekundy od 1970) – krabička prijme len väčší ako uložený
    pub cas: u64,
    pub subory: Vec<Subor>,
}

/// Platná verzia obsahu (meno priečinka na FAT): 1–40 znakov `A-Z a-z 0-9 . _ -`, nezačína bodkou.
pub fn platna_verzia(v: &str) -> bool {
    (1..=40).contains(&v.len())
        && !v.starts_with('.')
        && v.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Verzia obsahu z času vydania (miestny čas SEČ/SELČ): `2026-12-27-1830` (vlastník: verzie ako dátum a čas).
pub fn verzia_z_casu(unix_s: u64) -> String {
    let (r, m, d, h, min) = crate::cas::miestny(unix_s as i64);
    format!("{r:04}-{m:02}-{d:02}-{h:02}{min:02}")
}

/// Meno súboru vydania pre cestu obsahu: `obsah--S3--IKONA.PNG`.
pub fn subor_vydania(cesta: &str) -> String {
    format!("{DRUH}--{}", cesta.replace('/', "--"))
}

impl Obsah {
    /// Podpisované riadky do stavu kanála (aj popis [`POPIS`] na karte).
    pub fn riadky(&self) -> String {
        let mut t = format!("{PREDPONA}verzia={}\n{PREDPONA}cas={}\n", self.verzia, self.cas);
        for s in &self.subory {
            t.push_str(&format!("{PREDPONA}subor={} {} {}\n", s.cesta, s.velkost, balik::hex(&s.odtlacok)));
        }
        t
    }

    /// Súčet veľkostí súborov.
    pub fn spolu(&self) -> u64 {
        self.subory.iter().map(|s| s.velkost).fold(0, u64::saturating_add)
    }

    /// Obsah z riadkov `obsah …` (stav kanála alebo [`POPIS`]); `Ok(None)` – žiadny riadok obsahu. Overí biely zoznam,
    /// jedinečnosť ciest, jednu ikonu na aplikáciu, verziu, čas a limity.
    pub fn z_textu(t: &str) -> Result<Option<Obsah>, String> {
        let (mut verzia, mut cas, mut subory, mut je) = (None, None, Vec::<Subor>::new(), false);
        for r in t.lines().map(str::trim) {
            let Some(z) = r.strip_prefix(PREDPONA) else { continue };
            je = true;
            let (k, h) = z.split_once('=').ok_or_else(|| format!("riadok obsahu bez „=“: {z}"))?;
            match k.trim() {
                "verzia" => verzia = Some(h.trim().to_string()),
                "cas" => {
                    cas = Some(h.trim().parse::<u64>().map_err(|_| format!("neplatný čas obsahu: {h}"))?)
                }
                "subor" => {
                    let p: Vec<&str> = h.split(' ').collect();
                    let [cesta, velkost, odtlacok] = p[..] else {
                        return Err(format!("neplatný súbor obsahu: {h}"));
                    };
                    if !POVOLENE.contains(&cesta) {
                        return Err(format!("súbor mimo bieleho zoznamu obsahu: {cesta}"));
                    }
                    if subory.iter().any(|s| s.cesta == cesta) {
                        return Err(format!("súbor obsahu dvakrát: {cesta}"));
                    }
                    subory.push(Subor {
                        cesta: cesta.to_string(),
                        velkost: velkost.parse().map_err(|_| format!("neplatná veľkosť: {velkost}"))?,
                        odtlacok: balik::z_hex(odtlacok)
                            .ok_or_else(|| format!("neplatný odtlačok: {odtlacok}"))?,
                    });
                }
                // neznáme polia (novšie verzie) sa preskočia
                _ => {}
            }
        }
        if !je {
            return Ok(None);
        }
        let verzia = verzia.filter(|v| platna_verzia(v)).ok_or("obsah bez platnej verzie")?;
        let cas = cas.filter(|&c| c > 0).ok_or("obsah bez času vydania")?;
        if subory.iter().filter(|s| s.cesta.starts_with("S3/IKONA.")).count() > 1 {
            return Err("S3: dve ikony v obsahu".into());
        }
        let o = Obsah { verzia, cas, subory };
        if o.spolu() > NAJVIAC_SPOLU {
            return Err(format!("obsah je príliš veľký ({} kB)", o.spolu() >> 10));
        }
        Ok(Some(o))
    }

    /// Obsah zo súborov (nástroj vydania): overí cesty a obsah každého súboru ([`over_subor`]).
    pub fn zo_suborov(verzia: &str, cas: u64, subory: &[(String, Vec<u8>)]) -> Result<Obsah, String> {
        let mut o = Obsah { verzia: verzia.to_string(), cas, subory: Vec::new() };
        for (c, d) in subory {
            over_subor(c, d)?;
            o.subory.push(Subor { cesta: c.clone(), velkost: d.len() as u64, odtlacok: balik::odtlacok(d) });
        }
        // rovnaké pravidlá ako krabička (biely zoznam, verzia, limity) – cez text tam a späť
        Obsah::z_textu(&o.riadky())?.filter(|z| *z == o).ok_or_else(|| "obsah je prázdny".to_string())
    }
}

/// **Overenie obsahu súboru** podľa cesty: texty UTF-8 v limitoch, ikona s podpisom PNG/JPEG a rozmerom (druh musí
/// sedieť s príponou), zoznam balíkov šetričov sa musí dať rozobrať, pravidlá šetričov len [`KLUCE_PRAVIDIEL`].
pub fn over_subor(cesta: &str, d: &[u8]) -> Result<(), String> {
    let text = |najviac: usize| -> Result<&str, String> {
        if d.len() > najviac {
            return Err(format!("{cesta}: viac ako {} kB", najviac >> 10));
        }
        std::str::from_utf8(d).map_err(|_| format!("{cesta}: nie je text UTF-8"))
    };
    match cesta {
        "S3/APLIKACIA.TXT" => text(domov::NAJVIAC_TEXT).map(|_| ()),
        "S3/IKONA.PNG" | "S3/IKONA.JPG" => {
            if d.len() > domov::NAJVIAC_IKONA {
                return Err(format!("{cesta}: ikona > 1 MiB"));
            }
            let ocakavany =
                if cesta.ends_with(".PNG") { domov::DruhIkony::Png } else { domov::DruhIkony::Jpeg };
            if domov::druh_ikony(d) != Some(ocakavany) || domov::rozmer_ikony(d).is_none() {
                return Err(format!(
                    "{cesta}: nie je platná ikona {}",
                    if cesta.ends_with(".PNG") { "PNG" } else { "JPEG" }
                ));
            }
            Ok(())
        }
        "TEMATICKE-ZOZNAMY.TXT" => text(tematicke::NAJVIAC).map(|_| ()),
        "SETRICE/BALIKY.TXT" => {
            let b = setrice::rozober_baliky(text(NAJVIAC_SETRICE)?).map_err(|e| format!("{cesta}: {e}"))?;
            if b.is_empty() {
                return Err(format!("{cesta}: žiadny balík šetriča"));
            }
            Ok(())
        }
        "SETRICE/PRAVIDLA.TXT" => {
            let t = text(NAJVIAC_SETRICE)?;
            for (i, r) in t.trim_start_matches('\u{feff}').lines().enumerate() {
                let r = r.split_once('#').map_or(r, |(a, _)| a).trim();
                if r.is_empty() {
                    continue;
                }
                let k = r.split_once('=').map_or(r, |(k, _)| k).trim();
                if !KLUCE_PRAVIDIEL.contains(&k) {
                    return Err(format!("{cesta} riadok {}: „{k}“ nie je pravidlo šetriča krabičky", i + 1));
                }
            }
            match rozvrh::Rozvrh::z_textu(t).chyby.first() {
                Some(e) => Err(format!("{cesta}: {e}")),
                None => Ok(()),
            }
        }
        _ => Err(format!("{cesta}: nie je v bielom zozname obsahu")),
    }
}

/// Stav kanála s novým obsahom: zo `stary` (ak je) ostane všetko okrem riadkov obsahu (balík KLÍČA aj nastavenia
/// H360 ostávajú), pripíšu sa riadky `o`. Bez starého stavu vznikne stav len s obsahom.
pub fn stav_s_obsahom(stary: Option<&str>, o: &Obsah) -> String {
    let mut t = match stary {
        Some(s) => s
            .lines()
            .filter(|r| !r.trim().starts_with(PREDPONA))
            .map(|r| format!("{r}\n"))
            .collect::<String>(),
        None => {
            format!("# ORCHIDEA – kanál obrazu u používateľa: obsah Domova (H362)\nkanal={}\n", kanal::KANAL)
        }
    };
    t.push_str(&o.riadky());
    t
}

/// **Obsah z podpísaného stavu kanála** – len pri platnom podpise kľúčom `kluc` a riadku `kanal=`; `Ok(None)` – stav
/// obsah nenesie.
pub fn zo_stavu(stav: &[u8], podpis: Option<&str>, kluc: &str) -> Result<Option<Obsah>, String> {
    let p = podpis.ok_or("stav bez podpisu – obsah neplatí")?;
    kanal::over(stav, p, kluc).map_err(|e| format!("podpis stavu kanála ✗ – {e}; obsah neplatí"))?;
    let t = std::str::from_utf8(stav).map_err(|_| "stav kanála nie je text".to_string())?;
    kanal::over_kanal(t)?;
    Obsah::z_textu(t)
}

/// Rozhodnutie nad stiahnutým stavom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Posudok {
    /// Novší obsah – stiahnuť súbory.
    Novy(Obsah),
    /// Nič nové (stav obsah nenesie, rovnaký alebo starší) – dôvod do denníka.
    Nic(String),
    /// Podpis chýba alebo nesedí, obsah je pokazený – **nič**; riadok do denníka.
    Odmietnuty(String),
}

/// Posúdi obsah v stave kanála; `ulozeny` = (verzia, čas) obsahu na karte.
pub fn posud(stav: &[u8], podpis: Option<&str>, kluc: &str, ulozeny: Option<(&str, u64)>) -> Posudok {
    let o = match zo_stavu(stav, podpis, kluc) {
        Ok(Some(o)) => o,
        Ok(None) => return Posudok::Nic("stav kanála obsah Domova nenesie".into()),
        Err(e) => return Posudok::Odmietnuty(e),
    };
    match ulozeny {
        Some((v, _)) if v == o.verzia => Posudok::Nic(format!("obsah {v} už je na karte")),
        Some((v, c)) if o.cas <= c => {
            Posudok::Nic(format!("obsah {} (čas {}) nie je novší ako {v} (čas {c})", o.verzia, o.cas))
        }
        _ => Posudok::Novy(o),
    }
}

/// Stiahne súbory obsahu cez `ziskaj` (meno súboru vydania, najviac bajtov) a overí veľkosť, BLAKE3 a obsah každého;
/// čokoľvek nesedí → chyba (nič sa nepoužije). `pokracuj` sa pýta pred každým súborom.
pub fn stiahni(
    o: &Obsah,
    ziskaj: &mut kanal::Ziskaj<'_>,
    pokracuj: &mut dyn FnMut() -> bool,
) -> Result<Vec<Vec<u8>>, String> {
    let mut v = Vec::with_capacity(o.subory.len());
    for s in &o.subory {
        if !pokracuj() {
            return Err("prerušené (film alebo teplo) – skúsi sa neskôr".into());
        }
        let meno = subor_vydania(&s.cesta);
        let d = ziskaj(&meno, s.velkost as usize)?;
        if d.len() as u64 != s.velkost {
            return Err(format!("{meno}: veľkosť {} B, stav hovorí {} B", d.len(), s.velkost));
        }
        if balik::odtlacok(&d) != s.odtlacok {
            return Err(format!("{meno}: odtlačok BLAKE3 nesedí so stavom kanála"));
        }
        over_subor(&s.cesta, &d)?;
        v.push(d);
    }
    Ok(v)
}

// ---------------------------------------------------------------------------------------------------------------
// Karta krabičky: verzie a ukazovateľ (2. oddiel)
// ---------------------------------------------------------------------------------------------------------------

fn na_karte(d: &Path, cesta: &str) -> PathBuf {
    cesta.split('/').fold(d.to_path_buf(), |p, k| p.join(k))
}

fn zapis_fsync(p: &Path, d: &[u8]) -> io::Result<()> {
    if let Some(r) = p.parent() {
        fs::create_dir_all(r)?;
    }
    let mut f = fs::File::create(p)?;
    f.write_all(d)?;
    f.sync_all()
}

fn fsync_priecinka(d: &Path) {
    // nové meno musí prežiť výpadok (Linux; na Windows sa priečinok otvoriť nedá – nevadí)
    if let Ok(p) = fs::File::open(d) {
        let _ = p.sync_all();
    }
}

/// Text ukazovateľa (slot `aktualny-1|2`).
fn text_ukazovatela(o: &Obsah) -> String {
    format!("verzia={}\ncas={}\n", o.verzia, o.cas)
}

fn verzia_z_ukazovatela(z: &[u8]) -> Option<String> {
    let t = std::str::from_utf8(z).ok()?;
    t.lines().find_map(|r| r.trim().strip_prefix("verzia=")).map(str::to_string).filter(|v| platna_verzia(v))
}

/// **Atomické prepnutie** obsahu v priečinku `koren` (na krabičke `ORCHIDEA/OBSAH` na 2. oddiele): súbory a popis do
/// `<verzia>.novy/` (`fsync`), premenovanie na `<verzia>/`, potom ukazovateľ (starší slot `aktualny-1|2`, `fsync`);
/// nakoniec preč staré verzie okrem predošlej. `data` v poradí `o.subory`, overené ([`stiahni`]).
pub fn nainstaluj(koren: &Path, o: &Obsah, data: &[Vec<u8>]) -> io::Result<()> {
    let zle = |t: &str| io::Error::new(io::ErrorKind::InvalidInput, t.to_string());
    if !platna_verzia(&o.verzia) || data.len() != o.subory.len() {
        return Err(zle("neplatná verzia alebo počet súborov obsahu"));
    }
    for (s, d) in o.subory.iter().zip(data) {
        if !POVOLENE.contains(&s.cesta.as_str())
            || d.len() as u64 != s.velkost
            || balik::odtlacok(d) != s.odtlacok
        {
            return Err(zle("súbor obsahu nesedí so stavom"));
        }
    }
    fs::create_dir_all(koren)?;
    let predosla = aktualny(koren).map(|n| n.obsah.verzia);
    let novy = koren.join(format!("{}{NOVY}", o.verzia));
    let _ = fs::remove_dir_all(&novy);
    let r = (|| {
        for (s, d) in o.subory.iter().zip(data) {
            zapis_fsync(&na_karte(&novy, &s.cesta), d)?;
        }
        zapis_fsync(&novy.join(POPIS), o.riadky().as_bytes())?;
        for a in ["S3", PRIECINOK_SETRICOV] {
            fsync_priecinka(&novy.join(a));
        }
        fsync_priecinka(&novy);
        let ciel = koren.join(&o.verzia);
        // rovnaké meno (napr. poškodená verzia, ktorú ukazovateľ už obišiel) – preč, potom premenovanie
        if predosla.as_deref() != Some(o.verzia.as_str()) {
            let _ = fs::remove_dir_all(&ciel);
        }
        fs::rename(&novy, &ciel)?;
        fsync_priecinka(koren);
        domov::uloz_slot_zapisu(koren, SLOT, text_ukazovatela(o).as_bytes())
    })();
    if r.is_err() {
        let _ = fs::remove_dir_all(&novy);
        return r;
    }
    // staré verzie preč – ostane aktuálna a predošlá (ukazovateľ v staršom slote na ňu ešte ukazuje)
    for z in fs::read_dir(koren).into_iter().flatten().flatten() {
        let meno = z.file_name().to_string_lossy().to_string();
        let verzia = meno.strip_suffix(NOVY).unwrap_or(&meno);
        if z.path().is_dir()
            && platna_verzia(verzia)
            && meno != o.verzia
            && Some(meno.as_str()) != predosla.as_deref()
        {
            let _ = fs::remove_dir_all(z.path());
        }
    }
    Ok(())
}

/// Obsah na karte s overenými súbormi. `Debug` bez obsahu.
#[derive(Clone, PartialEq, Eq)]
pub struct Nacitany {
    pub obsah: Obsah,
    /// (cesta, bajty) v poradí `obsah.subory`
    pub subory: Vec<(String, Vec<u8>)>,
}

impl std::fmt::Debug for Nacitany {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Nacitany({})", self.popis())
    }
}

impl Nacitany {
    /// Bajty súboru obsahu.
    pub fn subor(&self, cesta: &str) -> Option<&[u8]> {
        self.subory.iter().find(|(c, _)| c == cesta).map(|(_, d)| d.as_slice())
    }

    /// Balík `_domov` (H162) zo súborov S3 – Domov ho použije ako balík zo zberača (S2 obsah nikdy nenesie, H366).
    pub fn domov(&self) -> domov::Balik {
        let mut b = domov::Balik::default();
        b.s3.text = self.subor("S3/APLIKACIA.TXT").and_then(|d| String::from_utf8(d.to_vec()).ok());
        b.s3.ikona = self
            .subor("S3/IKONA.PNG")
            .map(|d| (domov::DruhIkony::Png, d.to_vec()))
            .or_else(|| self.subor("S3/IKONA.JPG").map(|d| (domov::DruhIkony::Jpeg, d.to_vec())));
        b
    }

    /// Pravidlá tematických zoznamov S3 (H206), ak ich obsah nesie (`None` – platia nižšie zdroje).
    pub fn tematicke(&self) -> Option<tematicke::Pravidla> {
        let d = self.subor("TEMATICKE-ZOZNAMY.TXT")?;
        Some(tematicke::Pravidla { text: Some(String::from_utf8(d.to_vec()).ok()?) })
    }

    /// Zoznam balíkov šetričov (`SETRICE/BALIKY.TXT`), ak ho obsah nesie.
    pub fn setrice_baliky(&self) -> Option<Vec<setrice::Balik>> {
        setrice::rozober_baliky(std::str::from_utf8(self.subor("SETRICE/BALIKY.TXT")?).ok()?).ok()
    }

    /// Stratégia šetričov (`SETRICE/PRAVIDLA.TXT`), ak ju obsah nesie.
    pub fn setrice_strategia(&self) -> Option<rozvrh::Strategia> {
        Some(
            rozvrh::Rozvrh::z_textu(std::str::from_utf8(self.subor("SETRICE/PRAVIDLA.TXT")?).ok()?).strategia,
        )
    }

    /// „obsah 2026-12-27-1830: S3/IKONA.PNG, TEMATICKE-ZOZNAMY.TXT (20 kB)“ – len cesty bieleho zoznamu, nič z obsahu.
    pub fn popis(&self) -> String {
        let c: Vec<&str> = self.subory.iter().map(|(c, _)| c.as_str()).collect();
        format!("obsah {}: {} ({} kB)", self.obsah.verzia, c.join(", "), self.obsah.spolu().div_ceil(1024))
    }
}

/// Verzia `v` v priečinku `koren` s overenými súbormi (popis, biely zoznam, veľkosť a BLAKE3 každého súboru).
fn nacitaj_verziu(koren: &Path, v: &str) -> Option<Nacitany> {
    let d = koren.join(v);
    let t = fs::read(d.join(POPIS)).ok().filter(|t| t.len() < kanal::NAJVIAC_STAV_B)?;
    let o = Obsah::z_textu(std::str::from_utf8(&t).ok()?).ok()??;
    if o.verzia != v {
        return None;
    }
    let mut subory = Vec::with_capacity(o.subory.len());
    for s in &o.subory {
        let b = domov::citaj_subor_najviac(&na_karte(&d, &s.cesta), s.velkost as usize).ok()?;
        if b.len() as u64 != s.velkost || balik::odtlacok(&b) != s.odtlacok {
            return None;
        }
        subory.push((s.cesta.clone(), b));
    }
    Some(Nacitany { obsah: o, subory })
}

/// **Aktuálny obsah na karte** (priečinok `koren`): verzia z najnovšieho platného slotu ukazovateľa, ktorej súbory
/// sedia; poškodená → verzia zo staršieho slotu; nič → `None` (platí nižší zdroj).
pub fn aktualny(koren: &Path) -> Option<Nacitany> {
    domov::sloty_zapisu(koren, SLOT)
        .into_iter()
        .filter_map(|(_, z)| verzia_z_ukazovatela(&z))
        .find_map(|v| nacitaj_verziu(koren, &v))
}

// ---------------------------------------------------------------------------------------------------------------
// Nástroj vydania (PC vlastníka): obsah z priečinka `_domov`
// ---------------------------------------------------------------------------------------------------------------

/// Obsah zostavený z priečinka `_domov`: povolené súbory, odmietnuté (riadky bez obsahu) a počet súborov, ktoré sa
/// **neprenesú** (všetko mimo bieleho zoznamu – mená sa nevypisujú).
#[derive(Debug, Default)]
pub struct Zostava {
    pub subory: Vec<(String, Vec<u8>)>,
    pub odmietnute: Vec<String>,
    pub vynechane: usize,
}

fn pocet_suborov(d: &Path, hlbka: u32) -> usize {
    if hlbka == 0 {
        return 0;
    }
    fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        // H366: priečinok S2 sa ani nespočíta
        .filter(|e| !e.file_name().to_string_lossy().eq_ignore_ascii_case(domov::Aplikacia::S2.meno()))
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => pocet_suborov(&e.path(), hlbka - 1),
            Ok(t) if t.is_file() => 1,
            _ => 0,
        })
        .sum()
}

/// **Zostava obsahu z priečinka `domov`** (`ZBER_MERANI\_domov`): S3 rovnakými pravidlami ako balík zberača
/// ([`domov::zo_priecinka_domova`] – text a vybraná ikona, uložená ako `IKONA.PNG` alebo `IKONA.JPG` podľa podpisu),
/// `TEMATICKE-ZOZNAMY.TXT`, `SETRICE/BALIKY.TXT` a `SETRICE/PRAVIDLA.TXT` (mená bez ohľadu na veľkosť písmen).
/// Súbor, ktorý neprejde [`over_subor`], sa odmietne; všetko ostatné sa len spočíta (nejde von). **S2 (H366):**
/// priečinok sa neotvorí, nečíta ani nespočíta – o súkromnej aplikácii nástroj nič nevypíše.
pub fn zo_priecinka(domov_dir: &Path) -> Zostava {
    let mut z = Zostava::default();
    let d = domov::zo_priecinka_domova_len(domov_dir, &[domov::Aplikacia::S3]);
    z.odmietnute.extend(d.odmietnute);
    let p = d.balik.polozka(domov::Aplikacia::S3);
    if let Some(t) = &p.text {
        z.subory.push(("S3/APLIKACIA.TXT".into(), t.as_bytes().to_vec()));
    }
    if let Some((druh, b)) = &p.ikona {
        let pripona = if *druh == domov::DruhIkony::Png { "PNG" } else { "JPG" };
        z.subory.push((format!("S3/IKONA.{pripona}"), b.clone()));
    }
    let mut pridaj = |dir: &Path, meno: &str, cesta: &str, najviac: usize| {
        let Some(c) = domov::najdi_subor(dir, meno) else { return };
        match domov::citaj_subor_najviac(&c, najviac)
            .map_err(|e| format!("{cesta}: {e}"))
            .and_then(|b| over_subor(cesta, &b).map(|()| b))
        {
            Ok(b) => z.subory.push((cesta.to_string(), b)),
            Err(e) => z.odmietnute.push(format!("{e} – odmietnutý")),
        }
    };
    pridaj(domov_dir, tematicke::SUBOR, "TEMATICKE-ZOZNAMY.TXT", tematicke::NAJVIAC);
    if let Some(s) = domov::najdi_priecinok(domov_dir, PRIECINOK_SETRICOV) {
        pridaj(&s, "BALIKY.TXT", "SETRICE/BALIKY.TXT", NAJVIAC_SETRICE);
        pridaj(&s, "PRAVIDLA.TXT", "SETRICE/PRAVIDLA.TXT", NAJVIAC_SETRICE);
    }
    z.vynechane = pocet_suborov(domov_dir, 4).saturating_sub(z.subory.len());
    z
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn png(s: u32, v: u32) -> Vec<u8> {
        let mut d = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
        d.extend_from_slice(b"IHDR");
        d.extend_from_slice(&s.to_be_bytes());
        d.extend_from_slice(&v.to_be_bytes());
        d.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        d
    }

    fn docasny(meno: &str) -> PathBuf {
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = std::env::temp_dir().join(format!("orchidea-obsah-{meno}-{n}"));
        let _ = fs::remove_dir_all(&d);
        d
    }

    fn subory(meno: &str) -> Vec<(String, Vec<u8>)> {
        vec![
            ("S3/APLIKACIA.TXT".into(), format!("meno={meno}\n").into_bytes()),
            ("S3/IKONA.PNG".into(), png(64, 64)),
            ("TEMATICKE-ZOZNAMY.TXT".into(), b"# pravidla\n".to_vec()),
        ]
    }

    /// **H362:** riadky obsahu tam a späť, biely zoznam, dve ikony, limity, verzia; stav s obsahom zachová balík
    /// KLÍČA aj nastavenia H360 a starší popis balíka R264 riadky obsahu preskočí.
    #[test]
    fn h362_riadky_a_biely_zoznam() {
        let o = Obsah::zo_suborov("2026-12-27-1830", 1_798_000_000, &subory("Kino")).unwrap();
        assert_eq!(Obsah::z_textu(&o.riadky()).unwrap().unwrap(), o);
        assert_eq!(Obsah::z_textu("kanal=x\n").unwrap(), None);
        // súkromné a cudzie súbory – mimo bieleho zoznamu
        for c in [
            "_poloha.txt",
            "S3/TOKENY.TXT",
            "IPTV/zoznam.m3u",
            "../SKLENIK.TXT",
            "S3/ikona.png",
            "S1/IKONA.PNG",
        ] {
            assert!(over_subor(c, b"x").is_err(), "{c}");
            let t = format!("{}obsah subor={c} 1 {}\n", o.riadky(), balik::hex(&balik::odtlacok(b"x")));
            assert!(Obsah::z_textu(&t).unwrap_err().contains("bieleho"), "{c}");
        }
        // dve ikony jednej aplikácie, priveľká ikona, ikona iného druhu než prípona, text nie UTF-8
        let mut dve = subory("Kino");
        dve.push(("S3/IKONA.JPG".into(), png(8, 8)));
        assert!(Obsah::zo_suborov("v1", 1, &dve).is_err());
        assert!(over_subor("S3/IKONA.JPG", &png(8, 8)).is_err(), "PNG pod menom JPG");
        let mut velka = png(8, 8);
        velka.resize(domov::NAJVIAC_IKONA + 1, 0);
        assert!(over_subor("S3/IKONA.PNG", &velka).is_err());
        assert!(over_subor("S3/APLIKACIA.TXT", &[0xff, 0xfe]).is_err());
        // šetriče: pravidlá len pre krabičku, zoznam balíkov sa musí dať rozobrať
        assert!(over_subor("SETRICE/PRAVIDLA.TXT", b"na_krabicke=40\nvymena_mesacne=5\n").is_ok());
        assert!(over_subor("SETRICE/PRAVIDLA.TXT", b"krabicka=06 uloha=zber\n").is_err());
        assert!(over_subor("SETRICE/PRAVIDLA.TXT", b"na_krabicke=1\n").is_err(), "mimo medzí");
        assert!(over_subor("SETRICE/BALIKY.TXT", setrice::BALIKY_TXT.as_bytes()).is_ok());
        assert!(over_subor("SETRICE/BALIKY.TXT", b"nezmysel\n").is_err());
        // verzia (meno priečinka na FAT)
        assert!(platna_verzia("2026-12-27-1830") && !platna_verzia("../x") && !platna_verzia(".novy"));
        assert!(Obsah::zo_suborov("a/b", 1, &subory("K")).is_err());
        assert!(Obsah::zo_suborov("v1", 0, &subory("K")).is_err(), "bez času");
        assert_eq!(verzia_z_casu(1_798_392_600).len(), 15);
        assert_eq!(subor_vydania("S3/IKONA.PNG"), "obsah--S3--IKONA.PNG");
        // stav: balík KLÍČA a nastavenia ostávajú, popis R264 obsah preskočí
        let b = balik::Balik {
            druh: "klic".into(),
            arch: "aarch64".into(),
            verzia: "bbb2222".into(),
            cas: 2000,
            subory: vec![Subor { cesta: "init".into(), velkost: 1, odtlacok: balik::odtlacok(b"K") }],
        };
        let mut n = kanal::NastaveniaKanala { cas: 5, ..Default::default() };
        n.hodnoty.insert("hlasenia_suhrn_dni".into(), "2".into());
        let s = kanal::stav_s_nastaveniami(Some(&kanal::stav_z_popisu(&b)), &n);
        let s = stav_s_obsahom(Some(&s), &o);
        assert_eq!(balik::Balik::z_textu(&s).unwrap(), b);
        assert_eq!(kanal::NastaveniaKanala::z_textu(&s).unwrap().hodnoty, n.hodnoty);
        assert_eq!(Obsah::z_textu(&s).unwrap().unwrap(), o);
        // nastavenia po obsahu obsah zachovajú; nový obsah starý nahradí
        let s2 = kanal::stav_s_nastaveniami(Some(&s), &n);
        assert_eq!(Obsah::z_textu(&s2).unwrap().unwrap(), o);
        let o2 = Obsah { verzia: "v2".into(), cas: o.cas + 1, ..o.clone() };
        let s3 = stav_s_obsahom(Some(&s2), &o2);
        assert_eq!(Obsah::z_textu(&s3).unwrap().unwrap(), o2);
        assert!(!s3.contains(&o.verzia));
        // stav len s obsahom: KLÍČ ho posúdi ako „nič nové“ (žiadny balík)
        assert!(kanal::len_nastavenia(&stav_s_obsahom(None, &o)));
    }

    /// **H362:** obsah prijatý len s dobrým podpisom; zlý/chýbajúci podpis, cudzí kľúč a iný kanál → nič; rovnaký
    /// alebo starší obsah → nič; zlý BLAKE3, veľkosť alebo obsah súboru → chyba.
    #[test]
    fn h362_podpis_a_blake3() {
        let (t, v) = kanal::par_klucov(&[9; 40]);
        let o = Obsah::zo_suborov("v2", 2000, &subory("Kino")).unwrap();
        let stav = stav_s_obsahom(None, &o);
        let p = kanal::podpis(&t, stav.as_bytes()).unwrap();
        assert_eq!(posud(stav.as_bytes(), Some(&p), &v, None), Posudok::Novy(o.clone()));
        assert_eq!(posud(stav.as_bytes(), Some(&p), &v, Some(("v1", 1000))), Posudok::Novy(o.clone()));
        assert!(matches!(posud(stav.as_bytes(), Some(&p), &v, Some(("v2", 1000))), Posudok::Nic(_)));
        assert!(matches!(posud(stav.as_bytes(), Some(&p), &v, Some(("v3", 2000))), Posudok::Nic(_)));
        assert!(matches!(posud(stav.as_bytes(), None, &v, None), Posudok::Odmietnuty(_)));
        let zmeneny = stav.replace("obsah cas=2000", "obsah cas=2001");
        assert!(
            matches!(posud(zmeneny.as_bytes(), Some(&p), &v, None), Posudok::Odmietnuty(e) if e.contains("✗"))
        );
        let (t2, _) = kanal::par_klucov(&[3; 40]);
        let cudzi = kanal::podpis(&t2, stav.as_bytes()).unwrap();
        assert!(matches!(posud(stav.as_bytes(), Some(&cudzi), &v, None), Posudok::Odmietnuty(_)));
        let iny = stav.replace("kanal=pouzivatel-stabilne", "kanal=vyvoj");
        let pi = kanal::podpis(&t, iny.as_bytes()).unwrap();
        assert!(matches!(posud(iny.as_bytes(), Some(&pi), &v, None), Posudok::Odmietnuty(_)));
        // súkromný súbor v podpísanom stave (vydavateľ sa pomýlil) → odmietnutý celý obsah
        let sukromny = format!("{stav}obsah subor=_poloha.txt 1 {}\n", balik::hex(&balik::odtlacok(b"x")));
        let ps = kanal::podpis(&t, sukromny.as_bytes()).unwrap();
        assert!(
            matches!(posud(sukromny.as_bytes(), Some(&ps), &v, None), Posudok::Odmietnuty(e) if e.contains("bieleho"))
        );
        // súbory: dobré, zlý BLAKE3, zlá veľkosť, prerušené
        let data: Vec<_> = subory("Kino");
        let mut dobre = |m: &str, _: usize| -> Result<Vec<u8>, String> {
            Ok(data.iter().find(|(c, _)| subor_vydania(c) == m).map(|x| x.1.clone()).unwrap())
        };
        assert_eq!(stiahni(&o, &mut dobre, &mut || true).unwrap().len(), 3);
        let mut zle = |m: &str, _: usize| -> Result<Vec<u8>, String> {
            Ok(if m.ends_with("APLIKACIA.TXT") { b"meno=Kinx\n".to_vec() } else { dobre(m, 0)? })
        };
        assert!(stiahni(&o, &mut zle, &mut || true).unwrap_err().contains("BLAKE3"));
        let mut dlhe = |_: &str, _: usize| -> Result<Vec<u8>, String> { Ok(vec![0; 3]) };
        assert!(stiahni(&o, &mut dlhe, &mut || true).unwrap_err().contains("veľkosť"));
        assert!(stiahni(&o, &mut dobre, &mut || false).unwrap_err().contains("prerušené"));
    }

    /// **H362:** atomické prepnutie – nová verzia celá, potom ukazovateľ; výpadok pri zápise verzie aj ukazovateľa
    /// nechá predošlú; poškodený súbor aktuálnej verzie → predošlá; staré verzie preč.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h362_atomicke_prepnutie() {
        let k = docasny("prepnutie");
        assert!(aktualny(&k).is_none());
        let s1 = subory("Prvé");
        let o1 = Obsah::zo_suborov("v1", 1000, &s1).unwrap();
        nainstaluj(&k, &o1, &s1.iter().map(|x| x.1.clone()).collect::<Vec<_>>()).unwrap();
        let n = aktualny(&k).unwrap();
        assert_eq!(n.obsah, o1);
        assert_eq!(n.domov().s3.meno().as_deref(), Some("Prvé"));
        assert!(n.tematicke().is_some() && n.setrice_baliky().is_none());
        assert!(!format!("{n:?}").contains("Prvé"), "Debug bez obsahu");
        // výpadok uprostred zápisu novej verzie: `.novy` bez ukazovateľa – platí v1
        let s2 = subory("Druhé");
        let o2 = Obsah::zo_suborov("v2", 2000, &s2).unwrap();
        fs::create_dir_all(k.join("v2.novy/S3")).unwrap();
        fs::write(k.join("v2.novy/S3/APLIKACIA.TXT"), b"meno=Dru").unwrap();
        assert_eq!(aktualny(&k).unwrap().obsah.verzia, "v1");
        // nový zápis rozpísanú verziu nahradí
        nainstaluj(&k, &o2, &s2.iter().map(|x| x.1.clone()).collect::<Vec<_>>()).unwrap();
        assert_eq!(aktualny(&k).unwrap().domov().s3.meno().as_deref(), Some("Druhé"));
        assert!(!k.join("v2.novy").exists() && k.join("v1").exists(), "predošlá ostáva");
        let sloty: Vec<_> = (1..=2).map(|i| k.join(format!("aktualny-{i}"))).collect();
        let o3 = Obsah::zo_suborov("v3", 3000, &subory("Tretie")).unwrap();
        let s3d: Vec<_> = subory("Tretie").into_iter().map(|x| x.1).collect();
        nainstaluj(&k, &o3, &s3d).unwrap();
        assert!(!k.join("v1").exists(), "staršia ako predošlá preč");
        // výpadok uprostred zápisu ukazovateľa (slot s v3 polovičatý) → platí v2
        let slot_v3 =
            sloty.iter().find(|p| fs::read(p).unwrap().windows(9).any(|w| w == b"verzia=v3")).unwrap();
        let b = fs::read(slot_v3).unwrap();
        fs::write(slot_v3, &b[..b.len() / 2]).unwrap();
        assert_eq!(aktualny(&k).unwrap().obsah.verzia, "v2");
        fs::write(slot_v3, &b).unwrap();
        assert_eq!(aktualny(&k).unwrap().obsah.verzia, "v3");
        // poškodený súbor aktuálnej verzie (BLAKE3) → predošlá v2
        fs::write(k.join("v3/S3/APLIKACIA.TXT"), b"meno=Tretiz\n").unwrap();
        assert_eq!(aktualny(&k).unwrap().obsah.verzia, "v2");
        // súbor, ktorý nesedí so stavom, sa nenainštaluje vôbec
        assert!(nainstaluj(&k, &o3, &[vec![0], vec![1], vec![2]]).is_err());
        assert_eq!(aktualny(&k).unwrap().obsah.verzia, "v2");
        let _ = fs::remove_dir_all(&k);
    }

    /// **H362:** nástroj – zo `_domov` len povolené súbory (ikona pod kanonickým menom), súkromné a ostatné sa
    /// neprenesú (len počet), chybné odmietnuté.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h362_zostava_z_priecinka() {
        let k = docasny("zostava");
        let d = k.join("_domov");
        fs::create_dir_all(d.join("S3")).unwrap();
        fs::create_dir_all(d.join("_ikony-na-vyber")).unwrap();
        fs::create_dir_all(d.join("setrice")).unwrap();
        fs::write(d.join("S3/aplikacia.txt"), "meno=Kino\n").unwrap();
        fs::write(d.join("S3/logo.png"), png(32, 32)).unwrap();
        fs::write(d.join("_ikony-na-vyber/a.png"), png(9, 9)).unwrap();
        fs::write(d.join("tematicke-zoznamy.txt"), "# t\n").unwrap();
        fs::write(d.join("setrice/PRAVIDLA.TXT"), "krabicka=06 uloha=zber\n").unwrap();
        fs::write(d.join("_poloha.txt"), "obec=Tajná\n").unwrap();
        fs::write(d.join("IPTV.TXT"), "heslo").unwrap();
        let z = zo_priecinka(&d);
        let cesty: Vec<&str> = z.subory.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(cesty, ["S3/APLIKACIA.TXT", "S3/IKONA.PNG", "TEMATICKE-ZOZNAMY.TXT"]);
        assert_eq!(z.odmietnute.len(), 1, "{:?}", z.odmietnute);
        assert_eq!(z.vynechane, 4, "výber ikon, chybné pravidlá, poloha, IPTV");
        assert!(z.subory.iter().all(|(_, b)| !b.starts_with(b"obec") && b != b"heslo"), "súkromné nejdú von");
        let o = Obsah::zo_suborov("v1", 1, &z.subory).unwrap();
        assert_eq!(o.subory.len(), 3);
        let _ = fs::remove_dir_all(&k);
    }

    /// **H366:** S2 (súkromná aplikácia) nikdy v obsahu – mimo bieleho zoznamu, krabička `obsah--S2--…` odmietne celý
    /// obsah (aj s platným podpisom), nástroj priečinok S2 nečíta, nevypíše ani nespočíta.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h366_bez_s2() {
        assert!(POVOLENE.iter().all(|c| !c.to_ascii_uppercase().starts_with("S2")));
        for c in ["S2/APLIKACIA.TXT", "S2/IKONA.PNG", "S2/IKONA.JPG", "s2/aplikacia.txt"] {
            assert!(over_subor(c, b"meno=X\n").is_err(), "{c}");
            assert!(over_subor(c, &png(8, 8)).is_err(), "{c}");
        }
        // krabička: podpísaný stav so súborom S2 → odmietnutý celý obsah
        let (t, v) = kanal::par_klucov(&[9; 40]);
        let o = Obsah::zo_suborov("v1", 1000, &subory("Kino")).unwrap();
        let stav = format!(
            "{}obsah subor=S2/APLIKACIA.TXT 7 {}\n",
            stav_s_obsahom(None, &o),
            balik::hex(&balik::odtlacok(b"meno=X\n"))
        );
        let p = kanal::podpis(&t, stav.as_bytes()).unwrap();
        assert!(
            matches!(posud(stav.as_bytes(), Some(&p), &v, None), Posudok::Odmietnuty(e) if e.contains("bieleho"))
        );
        // nástroj vydania zo súborov S2 neprijme
        let mut s2 = subory("Kino");
        s2.push(("S2/APLIKACIA.TXT".into(), b"meno=X\n".to_vec()));
        assert!(Obsah::zo_suborov("v1", 1, &s2).is_err());
        // nástroj z priečinka: S2 sa nečíta (ani chybné súbory nie sú v odmietnutých) ani nespočíta
        let k = docasny("bez-s2");
        let d = k.join("_domov");
        fs::create_dir_all(d.join("S2")).unwrap();
        fs::create_dir_all(d.join("S3")).unwrap();
        fs::write(d.join("S2/APLIKACIA.TXT"), "meno=Tajne\n").unwrap();
        fs::write(d.join("S2/IKONA.PNG"), png(16, 16)).unwrap();
        fs::write(d.join("S2/zla.png"), b"nie je png").unwrap();
        fs::write(d.join("S3/APLIKACIA.TXT"), "meno=Kino\n").unwrap();
        let z = zo_priecinka(&d);
        let cesty: Vec<&str> = z.subory.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(cesty, ["S3/APLIKACIA.TXT"]);
        assert!(z.odmietnute.is_empty(), "{:?}", z.odmietnute);
        assert_eq!(z.vynechane, 0, "S2 sa ani nespočíta");
        assert!(z.subory.iter().all(|(_, b)| !String::from_utf8_lossy(b).contains("Tajne")));
        // vypísaný popis ani balík Domova S2 nemajú
        let n = Nacitany { obsah: Obsah::zo_suborov("v1", 1, &z.subory).unwrap(), subory: z.subory.clone() };
        assert!(!n.popis().contains("S2"));
        assert_eq!(n.domov().s2, domov::Polozka::default());
        let _ = fs::remove_dir_all(&k);
    }
}

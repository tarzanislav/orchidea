//! Čítanie hlásení na počítači vlastníka: surové súbory `SIFRA_…` → čitateľné `HLASENIA_…` vedľa nich. Rovnako sa
//! prejdú aj `ODLOZENE_…` (H503 – záložná cesta nad stropom krabičky): pravú správu ukáže značka, ostatné sa spočítajú.
//!
//! - Správy prichádzajú dvoma cestami (H501): `SIFRA_…` zo záložnej cez server, `RELE_…` z relé. Tá istá správa z oboch
//!   je jedna; poradie čísel sa sleduje pre každú cestu zvlášť (jedna cesta smie druhú predbehnúť).
//! - **OH2** (H499): kľúč podľa pseudonymu krabičky. Keď kľúč na počítači ešte nie je, surová správa ostane a prečíta
//!   sa po jeho prevzatí. Rovnaká značka = tá istá správa poslaná znova – ticho sa vynechá. Nižšie číslo s inou
//!   značkou sa uloží s poznámkou. Zlá značka = zahodiť a počítať.
//! - **OH1** (staré správy): tajným kľúčom hlásení, keď ho počítač má; inak čakajú.
//!
//! Nič sa nemaže, len pripisuje. Kde čítanie skončilo, je v [`SPRACOVANE`] (pre každý tvar zvlášť).

use super::kluc::KlucKrabicky;
use super::surove::Cesta;
use super::{CITATELNE, EXTERNE, Prijata, SPRACOVANE, cas_utc, je_pseudonym, oh1, oh2, z_riadku_suroveho};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Prijaté správy OH2 krabičky – `_externe/_prijate_<pseudonym>.txt`, riadok `<počítadlo> <značka> <cesta>` (len na počítači,
/// nesynchronizuje sa).
const PRIJATE: &str = "_prijate_";
/// V [`SPRACOVANE`] majú správy OH2 pred menom súboru túto značku (samotné meno = staré OH1).
const ZNACKA_OH2: &str = "OH2:";

/// Kľúče počítača vlastníka.
pub struct Kluce<'a> {
    /// tajný kľúč starých hlásení OH1 (keď ho počítač má)
    pub stary: Option<[u8; 32]>,
    /// kľúč krabičky podľa pseudonymu ([`super::kluce_pc::nacitaj`])
    pub krabicky: &'a dyn Fn(&str) -> Result<Option<KlucKrabicky>, String>,
}

impl std::fmt::Debug for Kluce<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Kluce(staré: {})", self.stary.is_some())
    }
}

/// Výsledok čítania (do okna a denníka len počty).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VysledokPc {
    pub nove: usize,
    pub kriticke: usize,
    /// nečitateľné (smeti, zlá značka) – zahodené
    pub smeti: usize,
    /// tie isté správy prijaté znova – vynechané
    pub opakovane: usize,
    /// správy s nižším číslom ako predošlé (uložené s poznámkou): pseudonym → počet
    pub nizsie: BTreeMap<String, usize>,
    /// krabičky, ktorých kľúč na počítači nie je alebo sa nedá otvoriť – správy čakajú
    pub bez_kluca: BTreeSet<String>,
    /// staré správy OH1 čakajú na tajný kľúč
    pub stare_cakaju: bool,
    /// prečo sa kľúč krabičky nedal otvoriť
    pub chyby: BTreeSet<String>,
}

/// Čo už prišlo od jednej krabičky.
#[derive(Default)]
struct PrijateKrabicky {
    znacky: BTreeSet<String>,
    /// najvyššie číslo z každej cesty
    najvyssie: BTreeMap<Cesta, u64>,
    /// riadky na pripísanie
    nove: String,
}

/// Cesty a ich slovo v súbore prijatých (neznáme alebo chýbajúce slovo = záložná).
const SLOVA: [(Cesta, &str); 3] =
    [(Cesta::Zaloha, "zaloha"), (Cesta::Rele, "rele"), (Cesta::Odlozene, "odlozene")];

enum Zaradenie {
    Nova,
    Opakovana,
    NizsieCislo,
}

impl PrijateKrabicky {
    fn nacitaj(ext: &Path, pseudonym: &str) -> PrijateKrabicky {
        let mut v = PrijateKrabicky::default();
        for r in fs::read_to_string(cesta_prijatych(ext, pseudonym)).unwrap_or_default().lines() {
            let mut c = r.split(' ');
            if let (Some(Ok(p)), Some(z)) = (c.next().map(str::parse::<u64>), c.next()) {
                let slovo = c.next().unwrap_or_default();
                let cesta = SLOVA.iter().find(|s| s.1 == slovo).map_or(Cesta::Zaloha, |s| s.0);
                v.zdvihni(cesta, p);
                v.znacky.insert(z.to_string());
            }
        }
        v
    }

    fn zdvihni(&mut self, cesta: Cesta, cislo: u64) {
        let n = self.najvyssie.entry(cesta).or_default();
        *n = cislo.max(*n);
    }

    fn zarad(&mut self, s: &oh2::Sprava, cesta: Cesta) -> Zaradenie {
        let z = super::hex(&s.znacka);
        if self.znacky.contains(&z) {
            return Zaradenie::Opakovana;
        }
        let nizsie = self.najvyssie.get(&cesta).is_some_and(|n| s.pocitadlo <= *n);
        let slovo = SLOVA.iter().find(|s| s.0 == cesta).map_or("zaloha", |s| s.1);
        self.nove.push_str(&format!("{} {z} {slovo}\n", s.pocitadlo));
        self.znacky.insert(z);
        self.zdvihni(cesta, s.pocitadlo);
        if nizsie { Zaradenie::NizsieCislo } else { Zaradenie::Nova }
    }

    fn uloz(&mut self, ext: &Path, pseudonym: &str) -> io::Result<()> {
        if !self.nove.is_empty() {
            pripis(&cesta_prijatych(ext, pseudonym), &self.nove)?;
            self.nove.clear();
        }
        Ok(())
    }
}

fn cesta_prijatych(ext: &Path, pseudonym: &str) -> PathBuf {
    ext.join(format!("{PRIJATE}{pseudonym}.txt"))
}

fn pripis(cesta: &Path, text: &str) -> io::Result<()> {
    fs::OpenOptions::new().create(true).append(true).open(cesta)?.write_all(text.as_bytes())
}

fn citaj_spracovane(d: &Path) -> BTreeMap<String, u64> {
    fs::read_to_string(d.join(SPRACOVANE))
        .unwrap_or_default()
        .lines()
        .filter_map(|r| {
            let (m, n) = r.trim().rsplit_once(' ')?;
            Some((m.to_string(), n.parse().ok()?))
        })
        .collect()
}

fn zapis_spracovane(d: &Path, s: &BTreeMap<String, u64>) -> io::Result<()> {
    let mut t = String::from("# H360: koľko bajtov surových súborov je už prečítaných (len PC)\n");
    for (m, n) in s {
        t.push_str(&format!("{m} {n}\n"));
    }
    let docasny = d.join(format!("{SPRACOVANE}.tmp"));
    fs::write(&docasny, t)?;
    fs::rename(docasny, d.join(SPRACOVANE))
}

/// Podpriečinky v poradí mena.
fn podpriecinky(d: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> =
        fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    v.sort();
    v
}

/// Cesta a deň z mena surového súboru.
fn cesta_a_den(meno: &str) -> Option<(Cesta, &str)> {
    let den = meno.strip_suffix(".txt")?;
    SLOVA.into_iter().find_map(|(c, _)| Some((c, den.strip_prefix(c.predpona())?)))
}

/// Mená surových súborov priečinka (každá cesta v poradí dní).
fn surove_subory(d: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| cesta_a_den(n).is_some())
        .collect();
    v.sort();
    v
}

/// Celé riadky súboru od bajtu `od` (server môže práve pripisovať); `najviac` obmedzí čítanie. Prázdne = nič nové.
fn cele_riadky(cesta: &Path, od: u64, najviac: u64) -> io::Result<Vec<u8>> {
    let mut f = fs::File::open(cesta)?;
    if f.metadata()?.len() <= od {
        return Ok(Vec::new());
    }
    f.seek(SeekFrom::Start(od))?;
    let mut b = Vec::new();
    f.take(najviac).read_to_end(&mut b)?;
    b.truncate(b.iter().rposition(|&c| c == b'\n').map_or(0, |k| k + 1));
    Ok(b)
}

fn sprava_z_riadku(r: &[u8]) -> Option<Prijata> {
    z_riadku_suroveho(std::str::from_utf8(r).ok()?)
}

/// Blok čitateľného súboru jednej správy; časť fotky k hláseniu problému (H477) sa zloží vedľa (`FOTKA_<id>.jpg`).
fn citatelny_blok(d: &Path, p: &Prijata, text: &str, poznamka: &str) -> io::Result<String> {
    let foto = text.lines().any(|l| l.strip_prefix("druh=") == Some(crate::problem::DRUH_FOTKA));
    let telo = if foto {
        let hotova = crate::problem::zloz_fotku(d, text)?;
        let cast = text.lines().find(|l| l.starts_with("cast=")).unwrap_or("");
        let hotova = hotova.map_or(String::new(), |f| {
            format!(" – hotová: {}", f.file_name().unwrap_or_default().to_string_lossy())
        });
        format!("fotka k hláseniu problému ({cast}){hotova}")
    } else {
        text.trim_end().to_string()
    };
    Ok(format!("=== prijaté relé {} UTC · id {}{poznamka} ===\n{telo}\n", cas_utc(p.cas), p.id))
}

/// Čítanie jedného priečinka krabičky (mesiac × pseudonym).
struct Citanie<'a> {
    ext: &'a Path,
    d: &'a Path,
    pseudonym: &'a str,
    v: &'a mut VysledokPc,
}

impl Citanie<'_> {
    fn pridaj(&mut self, den: &str, citatelne: &str) -> io::Result<()> {
        if citatelne.is_empty() {
            return Ok(());
        }
        pripis(&self.d.join(format!("{CITATELNE}{den}.txt")), citatelne)
    }

    fn zapocitaj(&mut self, text: &str) {
        self.v.nove += 1;
        if text.lines().any(|l| l == "druh=kriticke") {
            self.v.kriticke += 1;
        }
    }

    /// Staré správy OH1 v nových riadkoch.
    fn stare(&mut self, tajny: &[u8; 32], den: &str, b: &[u8]) -> io::Result<()> {
        let mut citatelne = String::new();
        for p in b.split(|&c| c == b'\n').filter_map(sprava_z_riadku) {
            if oh1::tvar(&p.sprava).is_none() {
                continue;
            }
            match oh1::desifruj(tajny, &p.sprava) {
                Ok((_, text)) => {
                    self.zapocitaj(&text);
                    citatelne.push_str(&citatelny_blok(self.d, &p, &text, "")?);
                }
                Err(_) => self.v.smeti += 1,
            }
        }
        self.pridaj(den, &citatelne)
    }

    /// Správy OH2 v nových riadkoch.
    fn nove(
        &mut self,
        k: &KlucKrabicky,
        prijate: &mut PrijateKrabicky,
        (cesta, den): (Cesta, &str),
        b: &[u8],
    ) -> io::Result<()> {
        let mut citatelne = String::new();
        for r in b.split(|&c| c == b'\n').filter(|r| !r.trim_ascii().is_empty()) {
            let Some(p) = sprava_z_riadku(r) else {
                self.v.smeti += 1;
                continue;
            };
            if oh1::tvar(&p.sprava).is_some() {
                continue;
            }
            let Ok(s) = k.desifruj(&p.sprava) else {
                self.v.smeti += 1;
                continue;
            };
            let poznamka = match prijate.zarad(&s, cesta) {
                Zaradenie::Opakovana => {
                    self.v.opakovane += 1;
                    continue;
                }
                Zaradenie::NizsieCislo => {
                    *self.v.nizsie.entry(self.pseudonym.to_string()).or_default() += 1;
                    " · poznámka: číslo správy je nižšie ako pri predošlých"
                }
                Zaradenie::Nova => "",
            };
            self.zapocitaj(&s.text);
            citatelne.push_str(&citatelny_blok(self.d, &p, &s.text, poznamka)?);
        }
        self.pridaj(den, &citatelne)?;
        prijate.uloz(self.ext, self.pseudonym)
    }
}

/// Kde v nových riadkoch je prvá správa OH2 (tá čaká na kľúč); `None` = žiadna.
fn prva_oh2(b: &[u8]) -> Option<usize> {
    let mut od = 0;
    for r in b.split_inclusive(|&c| c == b'\n') {
        if sprava_z_riadku(r).is_some_and(|p| oh2::tvar(&p.sprava).is_some()) {
            return Some(od);
        }
        od += r.len();
    }
    None
}

/// Priečinok jednej krabičky v jednom mesiaci.
fn citaj_krabicku(ext: &Path, d: &Path, kluce: &Kluce<'_>, v: &mut VysledokPc) -> io::Result<()> {
    let Some(pseudonym) = d.file_name().and_then(|n| n.to_str()).filter(|p| je_pseudonym(p)) else {
        return Ok(());
    };
    let mut spracovane = citaj_spracovane(d);
    let povodne = spracovane.clone();
    // kľúč a zoznam prijatých sa čítajú, až keď je čo otvárať
    let mut kluc: Option<Option<(KlucKrabicky, PrijateKrabicky)>> = None;
    for meno in surove_subory(d) {
        let cesta = d.join(&meno);
        let Some((druh, den)) = cesta_a_den(&meno) else { continue };
        let mut c = Citanie { ext, d, pseudonym, v: &mut *v };
        // staré OH1
        let od = spracovane.get(&meno).copied().unwrap_or(0);
        let b = cele_riadky(&cesta, od, u64::MAX)?;
        let ma_stare =
            || b.split(|&c| c == b'\n').filter_map(sprava_z_riadku).any(|p| oh1::tvar(&p.sprava).is_some());
        match &kluce.stary {
            _ if b.is_empty() => {}
            Some(t) => {
                c.stare(t, den, &b)?;
                spracovane.insert(meno.clone(), od + b.len() as u64);
            }
            None if ma_stare() => c.v.stare_cakaju = true,
            None => {
                spracovane.insert(meno.clone(), od + b.len() as u64);
            }
        }
        // OH2
        let meno2 = format!("{ZNACKA_OH2}{meno}");
        let od = spracovane.get(&meno2).copied().unwrap_or(0);
        // najprv len jeden riadok – čakajúce správy sa nečítajú celé v každom kole
        let prvy = cele_riadky(&cesta, od, 2 * oh2::NAJVIAC_SPRAVA_B as u64)?;
        if prvy.is_empty() {
            continue;
        }
        let k = kluc.get_or_insert_with(|| match (kluce.krabicky)(pseudonym) {
            Ok(k) => k.map(|k| (k, PrijateKrabicky::nacitaj(ext, pseudonym))),
            Err(e) => {
                c.v.chyby.insert(e);
                None
            }
        });
        if let Some((k, prijate)) = k {
            let b = cele_riadky(&cesta, od, u64::MAX)?;
            c.nove(k, prijate, (druh, den), &b)?;
            spracovane.insert(meno2, od + b.len() as u64);
        } else if prva_oh2(&prvy) == Some(0) {
            c.v.bez_kluca.insert(pseudonym.to_string());
        } else {
            let b = cele_riadky(&cesta, od, u64::MAX)?;
            let prva = prva_oh2(&b);
            if prva.is_some() {
                c.v.bez_kluca.insert(pseudonym.to_string());
            }
            spracovane.insert(meno2, od + prva.unwrap_or(b.len()) as u64);
        }
        // po každom súbore – pád počítača uprostred nič nezdvojí
        if spracovane != povodne {
            zapis_spracovane(d, &spracovane)?;
        }
    }
    if spracovane != povodne {
        zapis_spracovane(d, &spracovane)?;
    }
    Ok(())
}

/// **PC vlastníka:** prečíta nové riadky surových súborov `_externe/RRRR-MM/<pseudonym>/SIFRA_*.txt` do čitateľných
/// `HLASENIA_RRRR-MM-DD.txt` vedľa nich (pripisuje, nič nemaže).
pub fn citaj_priecinok(koren: &Path, kluce: &Kluce<'_>) -> io::Result<VysledokPc> {
    let mut v = VysledokPc::default();
    let ext = koren.join(EXTERNE);
    for mesiac in podpriecinky(&ext) {
        for d in podpriecinky(&mesiac) {
            citaj_krabicku(&ext, &d, kluce, &mut v)?;
        }
    }
    Ok(v)
}

#[cfg(test)]
mod skusky {
    use super::super::kluc::NAHODA_B;
    use super::super::{Druh, hlavicka, uloz_na_serveri};
    use super::oh1::zostavenie;
    use super::*;

    const CAS: u64 = 1_797_897_600; // 2026-12-22 00:00 UTC

    fn kluc(i: u8) -> KlucKrabicky {
        let n: [u8; NAHODA_B] = std::array::from_fn(|j| (j as u8).wrapping_mul(41).wrapping_add(i) ^ 0x33);
        KlucKrabicky::novy(&n).unwrap()
    }

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("orchidea-h499-pc-{meno}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn prijata(id: &str, sprava: &str) -> Prijata {
        Prijata { id: id.into(), cas: CAS + 60, sprava: sprava.into() }
    }

    fn pocty(v: &VysledokPc) -> (usize, usize, usize, usize) {
        (v.nove, v.kriticke, v.smeti, v.opakovane)
    }

    const TEXT: &str = "hlasenie=1\ndruh=suhrn\n";

    /// Správa so správnym tvarom a cudzím obsahom.
    fn cudzia(pseudonym: &str, i: usize) -> String {
        format!("OH2 {pseudonym} {}", orchidea_pomocky::base64::zakoduj_url(&[i as u8; 60]))
    }

    /// **H360/H499:** staré správy OH1 sa stále prečítajú (smeti a cudzí kľúč zahodí, druhý beh nič nové, nedokončený
    /// riadok počká, nič sa nemaže); bez tajného kľúča čakajú.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h360_stare_spravy() {
        const P: &str = "0123456789abcdef";
        let k = docasny("stare");
        let ((t, v), (_, cudzi)) = (zostavenie::par(6), zostavenie::par(7));
        let sprava =
            |v: &str, text: &str, i| zostavenie::zasifruj(v, P, text.as_bytes(), &zostavenie::nahoda(i));
        let h = hlavicka(Druh::Kriticke, "a1b2c3d4", P, "2026-12-22 00:01:00");
        let s1 = sprava(&v, &format!("{h}cast=1/1\nudalost=pad_klica\n"), 1);
        uloz_na_serveri(&k, &[prijata("a1", &s1), prijata("a2", &sprava(&cudzi, TEXT, 2))]).unwrap();
        let ziadny = |_: &str| Ok(None);
        let citaj = |stary| citaj_priecinok(&k, &Kluce { stary, krabicky: &ziadny }).unwrap();
        // bez kľúča čaká a nič sa nestratí; kľúč krabičky OH2 k nim netreba
        let r = citaj(None);
        assert!(r.stare_cakaju && r.bez_kluca.is_empty() && pocty(&r) == (0, 0, 0, 0), "{r:?}");
        assert_eq!(pocty(&citaj(Some(t))), (1, 1, 1, 0));
        let d = k.join("_externe/2026-12").join(P);
        let citatelne = fs::read_to_string(d.join("HLASENIA_2026-12-22.txt")).unwrap();
        assert!(citatelne.contains("udalost=pad_klica") && citatelne.contains("id a1"), "{citatelne}");
        assert_eq!(citaj(Some(t)), VysledokPc::default());
        uloz_na_serveri(&k, &[prijata("a3", &sprava(&v, TEXT, 3))]).unwrap();
        pripis(&d.join("SIFRA_2026-12-22.txt"), "a4 1797897700 OH1 0123").unwrap();
        assert_eq!(pocty(&citaj(Some(t))), (1, 0, 0, 0));
        let citatelne2 = fs::read_to_string(d.join("HLASENIA_2026-12-22.txt")).unwrap();
        assert!(citatelne2.starts_with(&citatelne) && citatelne2.contains("id a3"));
        assert_eq!(fs::read_to_string(d.join("SIFRA_2026-12-22.txt")).unwrap().lines().count(), 4);
        assert_eq!(
            oh1::cesta_tajneho(Path::new("/x/RPI/ZBER_MERANI")).unwrap(),
            Path::new("/x/RPI/KLUCE/hlasenia-tajny.txt")
        );
        let _ = fs::remove_dir_all(&k);
    }

    /// **H499:** OH2 na počítači – neznámy pseudonym čaká a po prevzatí kľúča sa dočíta; zopakovaná správa sa ticho
    /// vynechá (aj v inom dni), nižšie číslo sa uloží s poznámkou, zlá značka sa zahodí a počíta.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h499_oh2_na_pocitaci() {
        let k = docasny("oh2");
        let kl = kluc(1);
        let p = kl.pseudonym().to_string();
        let s = |n: u64, text: &str| kl.zasifruj(&[n as u8; oh2::S_B], n, text).unwrap();
        let znamy = |x: &str| Ok((x == p).then(|| kl.clone()));
        let neznamy = |_: &str| Ok(None);
        let zly = |_: &str| Err("kľúč sa nedá otvoriť".to_string());
        let citaj = |krabicky: &dyn Fn(&str) -> Result<Option<KlucKrabicky>, String>| {
            citaj_priecinok(&k, &Kluce { stary: None, krabicky }).unwrap()
        };
        let kriticka =
            hlavicka(Druh::Kriticke, "a1b2c3d4", &p, "2026-12-22 00:01:00") + "udalost=pad_domova\n";
        uloz_na_serveri(&k, &[prijata("b1", &s(10, &kriticka)), prijata("b2", &s(11, TEXT))]).unwrap();
        for _ in 0..2 {
            let r = citaj(&neznamy);
            assert_eq!((pocty(&r), r.bez_kluca.iter().next()), ((0, 0, 0, 0), Some(&p)));
        }
        let r = citaj(&zly);
        assert!(r.bez_kluca.contains(&p) && r.chyby.len() == 1, "{r:?}");
        let d = k.join("_externe/2026-12").join(&p);
        assert!(!d.join("HLASENIA_2026-12-22.txt").exists());
        // kľúč prevzatý – všetko sa dočíta
        assert_eq!(pocty(&citaj(&znamy)), (2, 1, 0, 0));
        assert_eq!(citaj(&znamy), VysledokPc::default());
        // tá istá správa znova (iné id relé, aj ďalší deň), nižšie číslo, zmenená správa, cudzí kľúč
        let mut zmenena = s(12, TEXT);
        zmenena.replace_range(40..41, if &zmenena[40..41] == "A" { "B" } else { "A" });
        let zajtra = Prijata { cas: CAS + 86_460, ..prijata("b4", &s(11, TEXT)) };
        let davka = [
            prijata("b3", &s(11, TEXT)),
            prijata("b5", &s(9, "hlasenie=1\ndruh=suhrn\nneskora=ano\n")),
            prijata("b6", &zmenena),
            prijata("b7", &s(12, TEXT)),
            zajtra,
        ];
        uloz_na_serveri(&k, &davka).unwrap();
        let r = citaj(&znamy);
        assert_eq!(pocty(&r), (2, 0, 1, 2), "{r:?}");
        assert_eq!(r.nizsie, BTreeMap::from([(p.clone(), 1)]));
        let t = fs::read_to_string(d.join("HLASENIA_2026-12-22.txt")).unwrap();
        assert_eq!(t.matches("číslo správy je nižšie").count(), 1, "{t}");
        assert!(
            t.contains("neskora=ano") && !t.contains("id b3") && !t.contains("id b6") && t.contains("id b7")
        );
        assert!(!d.join("HLASENIA_2026-12-23.txt").exists(), "len zopakovaná správa – nič čitateľné");
        assert_eq!(citaj(&znamy), VysledokPc::default());
        // H501: tá istá správa z relé je opakovaná; relé smie záložnú cestu predbehnúť bez poznámky
        let cez_rele = |v: &[Prijata]| {
            super::super::surove::uloz(&k, v, Cesta::Rele, &BTreeSet::from([p.clone()])).unwrap();
            citaj(&znamy)
        };
        let r = cez_rele(&[prijata("b1", &s(12, TEXT)), prijata("r2", &s(20, TEXT))]);
        assert_eq!((pocty(&r), r.nizsie.len()), ((1, 0, 0, 1), 0), "{r:?}");
        uloz_na_serveri(&k, &[prijata("b8", &s(15, TEXT)), prijata("b9", &s(20, TEXT))]).unwrap();
        let r = citaj(&znamy);
        assert_eq!((pocty(&r), r.nizsie.len()), ((1, 0, 0, 1), 0), "{r:?}");
        let r = cez_rele(&[prijata("r3", &s(14, TEXT))]);
        assert_eq!((r.nove, r.nizsie.len()), (1, 1), "na tej istej ceste nižšie číslo poznámku má");
        // H503: správa odložená nad stropom sa prečíta (bez poznámky o poradí), cudzie s tým istým pseudonymom nie
        let mut vela: Vec<Prijata> = (0..48).map(|i| prijata(&format!("n{i}"), &cudzia(&p, i))).collect();
        vela.extend([prijata("n48", &s(30, "hlasenie=1\nodlozena=ano\n")), prijata("n49", &cudzia(&p, 49))]);
        let znami = BTreeSet::from([p.clone()]);
        let u = super::super::surove::uloz(&k, &vela, Cesta::Zaloha, &znami).unwrap();
        assert!(u.odlozene >= 2 && u.nad_limit == 0, "{u:?}");
        let r = citaj(&znamy);
        assert_eq!((pocty(&r), r.nizsie.len()), ((1, 0, 49, 0), 0), "{r:?}");
        assert!(fs::read_to_string(d.join("HLASENIA_2026-12-22.txt")).unwrap().contains("odlozena=ano"));
        assert_eq!(citaj(&znamy), VysledokPc::default());
        // surové ostali celé
        assert_eq!(fs::read_to_string(d.join("SIFRA_2026-12-22.txt")).unwrap().lines().count(), 8 + 48 - 8);
        let _ = fs::remove_dir_all(&k);
    }
}

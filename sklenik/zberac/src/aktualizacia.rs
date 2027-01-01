//! R264 (F4a): zberač rozosiela aktualizácie z priečinka `MERANIA\_aktualizacia` a sám sa aktualizuje (F3).
//!
//! Relácia A dá nový balík do priečinka cez spojenie aplikácie Claude s počítačom vlastníka – netreba internet
//! v zberači ani v krabičkách. Každý balík má vlastný priečinok `<druh>-<procesor>` s popisom `popis.txt`
//! (súbory s odtlačkami BLAKE3):
//!
//! ```text
//! MERANIA\_aktualizacia\
//!   klic-aarch64\              ← systém v pamäti krabičiek (KLÍČ, programy merania, zoznam skúšobných médií)
//!     popis.txt  init  usr\bin\hevc_meranie  usr\share\orchidea\media.txt  …
//!   media\                     ← A18: skúšobné médiá podľa odtlačku BLAKE3 (len server, z vydania)
//!   zberac-windows-x86_64\     ← tento program
//!     popis.txt  orchidea-zberac.exe
//! ```
//!
//! Zberač pošle len súbory uvedené v popise a len vtedy, keď sedí veľkosť aj odtlačok (overí sa raz pre každú
//! zmenu súboru). Pokazený alebo neúplne skopírovaný balík sa neponúkne.
//!
//! **H505:** kto v správe povie `podpis=1` (krabička a zberač na PC od H505), tomu server ponúkne len balík s platným
//! podpisom vydavateľa ([`Ponuky::podpisany`]). Staršie programy podpis nepoznajú a dostanú balík ako doteraz – tak sa
//! k nim dostane prvá verzia, ktorá ho už overuje. Zberač na PC vymení seba aj Zapisovač len za podpísaný balík
//! ([`Ponuky::na_vymenu`]), aj keď ho do priečinka dal človek ručne – odkedy prvý podpis sám overil ([`crate::podpis`]).

use orchidea_kryptografia::dvojpodpis::VerejneKluce;
use sklenik_korene::aktualizacia::{self, Balik, KUS_B, POPIS};
use sklenik_korene::podpis_balika::{self, Stav};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

pub use sklenik_merania::karta::{plna_karta, volne_z_kontroly};

/// Podpriečinok MERANIA s balíkmi.
pub const PRIECINOK: &str = "_aktualizacia";
/// A18 (4. 12. 2026): sklad skúšobných médií v `_aktualizacia` – súbory podľa odtlačku BLAKE3 (`media/<blake3>`).
/// Stiahne ich server z vydania `aktualizacia-klic` ([`crate::stahovanie::skontroluj_media`]); s PC sa neprenášajú.
pub const MEDIA: &str = "media";

/// Súbor mladší ako toto sa po overení nepamätá (kopírovanie balíka môže ešte bežať).
const CERSTVY: std::time::Duration = std::time::Duration::from_secs(10);

/// Cesta súboru → (čas zmeny, veľkosť, odtlačok obsahu).
type Odtlacky = HashMap<PathBuf, (SystemTime, u64, [u8; 32])>;

/// Odtlačok popisu s podpisom → výsledok overenia.
type Podpisy = Vec<([u8; 32], Result<(), String>)>;

/// Balík na výmenu zberača, jeho priečinok a dôvod, prečo podpis neplatí (`None` = platí; [`Ponuky::na_vymenu`]).
type NaVymenu = (Balik, PathBuf, Option<String>);

/// Balíky v priečinku `_aktualizacia`.
#[derive(Debug)]
pub struct Ponuky {
    koren: PathBuf,
    /// **H505:** kľúče vydavateľa – v programe vždy `kanal::VEREJNY_KLUC`, v skúškach skúšobný pár.
    kluce: VerejneKluce<'static>,
    /// **H505:** posledné overené podpisy: odtlačok popisu a podpisu → výsledok (overuje sa raz, nie pri každej otázke).
    podpisy: Mutex<Podpisy>,
    /// Prepočítané odtlačky súborov: cesta → (čas zmeny, veľkosť, odtlačok obsahu). Pamätá sa odtlačok, nie
    /// výsledok porovnania – nový popis sa tak porovná s tým istým súborom správne (chyba E 28. 11.: kontrola
    /// medzi zápisom nového programu a nového popisu si zapamätala „nesedí“ a nový popis už nič nezmenil).
    overene: Mutex<Odtlacky>,
    /// Komu už bola ktorá verzia ponúknutá (aby okno neopakovalo ten istý riadok).
    ponuknute: Mutex<HashSet<(String, String)>>,
    /// A 3. 12. 2026: krabičky, ktorým sa verzia nezmestila na kartu (starý KLÍČ po chybe nechal napoly zapísanú
    /// verziu a skúšal každých 5 min) – kto → [`BezMiesta`].
    bez_miesta: Mutex<HashMap<String, BezMiesta>>,
    /// **H328:** postupné nasadenie balíka krabičiek – najprv jedna skúšobná krabička ([`crate::nasadenie`]).
    pub nasadenie: crate::nasadenie::Nasadenie,
}

/// Krabička hlásila plnú kartu pri verzii `zlyhana`. Väčší alebo rovnako veľký balík sa jej neponúka, kým nebeží iná
/// verzia KLÍČA (karta vymenená alebo aktualizovaná inak).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BezMiesta {
    pub zlyhana: String,
    /// Veľkosť balíka, ktorý sa nezmestil (bajty) – `None`, kým sa nezistí.
    pub velkost: Option<u64>,
    /// Verzia, ktorú krabička spúšťala pri prvej otázke po chybe.
    pub verzia_krabicky: Option<String>,
}

/// Rezerva pre záznamy merania na karte (zhodne s KLÍČOM, `REZERVA_KARTY`).
const REZERVA_KARTY: u64 = 4 << 20;

/// Z denníka servera: posledná plná karta krabičky `kto` (verzia a veľkosť jej balíka z riadku ponuky), ak ju
/// krabička odvtedy neprekonala (aktualizácia pripravená alebo potvrdená).
pub fn plna_karta_v_denniku(dennik: &str, kto: &str) -> Option<BezMiesta> {
    let riadky: Vec<&str> = dennik.lines().collect();
    // voľné miesto z poslednej kontroly karty po chybe (po upratovaní karty – A 3. 12. 2026, 03)
    let mut kontrola: Option<u64> = None;
    for (i, r) in riadky.iter().enumerate().rev() {
        let Some(text) = r.get(21..).and_then(|z| z.strip_prefix(kto)).and_then(|z| z.strip_prefix(": "))
        else {
            continue;
        };
        if text.starts_with("aktualizácia ")
            && (text.contains(" pripravená na karte") || text.contains(" potvrdená"))
        {
            return None;
        }
        if kontrola.is_none() {
            kontrola = volne_z_kontroly(text);
        }
        if let Some(v) = plna_karta(text) {
            if kontrola.is_some() {
                return Some(BezMiesta { zlyhana: v.to_string(), velkost: kontrola, verzia_krabicky: None });
            }
            let ponuka = format!(" → {v} (");
            let velkost = riadky[..i].iter().rev().find_map(|r| {
                let t = r.get(21..)?.strip_prefix(kto)?.strip_prefix(": ponúkam aktualizáciu ")?;
                let mb = t.split_once(&ponuka)?.1.split_once(" MB")?.0;
                mb.parse::<f64>().ok().map(|m| (m * 1_048_576.0) as u64)
            });
            return Some(BezMiesta { zlyhana: v.to_string(), velkost, verzia_krabicky: None });
        }
    }
    None
}

fn platny_kus(t: &str) -> bool {
    !t.is_empty() && t.len() <= 40 && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl Ponuky {
    pub fn novy(merania: &Path) -> Ponuky {
        Ponuky::s_klucmi(merania, *sklenik_korene::kanal::VEREJNY_KLUC)
    }

    /// Ponuky overované skúšobným párom kľúčov (len skúšky).
    #[cfg(test)]
    pub fn skusobne(merania: &Path) -> Ponuky {
        Ponuky::s_klucmi(merania, orchidea_kryptografia::dvojpodpis::SKUSOBNE_KLUCE)
    }

    fn s_klucmi(merania: &Path, kluce: VerejneKluce<'static>) -> Ponuky {
        Ponuky {
            koren: merania.join(PRIECINOK),
            kluce,
            podpisy: Mutex::new(Vec::new()),
            overene: Mutex::new(HashMap::new()),
            ponuknute: Mutex::new(HashSet::new()),
            bez_miesta: Mutex::new(HashMap::new()),
            nasadenie: crate::nasadenie::Nasadenie::novy(
                &merania.join(PRIECINOK),
                crate::nasadenie::teraz_s(),
            ),
        }
    }

    /// **H328:** smie krabička `kto` dostať balík krabičiek `b` už teraz? `Err(dôvod)` – počká na skúšobnú
    /// krabičku. Druhá hodnota sú riadky do denníka (zmeny stavu nasadenia).
    pub fn nasadenie_dovoli(&self, kto: &str, b: &Balik, teraz: u64) -> (Result<(), String>, Vec<String>) {
        let Some(d) = self.priecinok(&b.druh, &b.arch) else { return (Ok(()), Vec::new()) };
        let n = self.nasadenie.nastavenie(&d);
        let (r, riadky) = self.nasadenie.otazka(&n, kto, &b.verzia, teraz);
        match r {
            crate::nasadenie::Rozhodnutie::Ponuknut => (Ok(()), riadky),
            crate::nasadenie::Rozhodnutie::Cakat(dovod) => (Err(dovod), riadky),
        }
    }

    /// Priečinok balíka `druh`-`arch` (len bezpečné mená).
    pub fn priecinok(&self, druh: &str, arch: &str) -> Option<PathBuf> {
        (platny_kus(druh) && platny_kus(arch)).then(|| self.koren.join(format!("{druh}-{arch}")))
    }

    /// Súbor balíka na disku (cesta z popisu s oddeľovačmi systému).
    fn cesta_suboru(priecinok: &Path, cesta: &str) -> PathBuf {
        cesta.split('/').fold(priecinok.to_path_buf(), |p, k| p.join(k))
    }

    /// Sedí súbor s popisom? Odtlačok súboru sa pamätá, kým sa súbor nezmení. Súbor zmenený pred menej ako
    /// [`CERSTVY`] sa nepamätá – kopírovanie môže ešte bežať (veľkosť už sedí, obsah ešte nie).
    fn over(&self, subor: &Path, s: &aktualizacia::Subor) -> bool {
        let Ok(m) = std::fs::metadata(subor) else { return false };
        let zmena = m.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        if m.len() != s.velkost {
            return false;
        }
        if let Ok(o) = self.overene.lock()
            && let Some(&(z, v, odt)) = o.get(subor)
            && z == zmena
            && v == m.len()
        {
            return odt == s.odtlacok;
        }
        let Ok(d) = std::fs::read(subor) else { return false };
        if d.len() as u64 != s.velkost {
            return false;
        }
        let odt = aktualizacia::odtlacok(&d);
        let usadeny = SystemTime::now().duration_since(zmena).is_ok_and(|t| t >= CERSTVY);
        if usadeny && let Ok(mut o) = self.overene.lock() {
            o.insert(subor.to_path_buf(), (zmena, m.len(), odt));
        }
        odt == s.odtlacok
    }

    /// Balík `druh`-`arch`: `Ok(None)` – žiadny nie je; chyba – popis alebo súbory nesedia (neponúka sa). Podpis sa tu
    /// **neoveruje** – na to je [`Ponuky::podpisany`].
    pub fn balik(&self, druh: &str, arch: &str) -> Result<Option<(Balik, PathBuf)>, String> {
        self.precitaj(druh, arch, false)
    }

    /// **H505:** ako [`Ponuky::balik`], ale popis musí mať platný podpis vydavateľa (`popis.podpis` vedľa neho).
    pub fn podpisany(&self, druh: &str, arch: &str) -> Result<Option<(Balik, PathBuf)>, String> {
        self.precitaj(druh, arch, true)
    }

    fn precitaj(&self, druh: &str, arch: &str, podpisany: bool) -> Result<Option<(Balik, PathBuf)>, String> {
        let Some(d) = self.priecinok(druh, arch) else { return Ok(None) };
        let Ok(popis) = std::fs::read(d.join(POPIS)) else { return Ok(None) };
        let kde = format!("{druh}-{arch}\\{POPIS}");
        if podpisany {
            self.over_podpis(&d, &popis, druh, arch).map_err(|e| format!("{kde}: {e}"))?;
        }
        // ďalej sa pracuje s presne tými bajtmi, ktoré prešli overením podpisu
        let text = String::from_utf8(popis).map_err(|_| format!("{kde}: nie je text"))?;
        let b = Balik::z_textu(&text).map_err(|e| format!("{kde}: {e}"))?;
        if b.druh != druh || b.arch != arch {
            return Err(format!("{kde}: balík je pre {}-{}", b.druh, b.arch));
        }
        for s in &b.subory {
            if !self.over(&Self::cesta_suboru(&d, &s.cesta), s) {
                return Err(format!("{druh}-{arch}: súbor {} chýba alebo nesedí s popisom", s.cesta));
            }
        }
        Ok(Some((b, d)))
    }

    /// Podpis popisu v priečinku balíka `d`; výsledok sa pamätá, kým sa popis alebo podpis nezmení.
    fn over_podpis(&self, d: &Path, popis: &[u8], druh: &str, arch: &str) -> Result<(), String> {
        let podpis = std::fs::read(d.join(podpis_balika::SUBOR))
            .map_err(|_| podpis_balika::CHYBA_BEZ_PODPISU.to_string())?;
        let mut oba = aktualizacia::odtlacok(popis).to_vec();
        oba.extend(aktualizacia::odtlacok(&podpis));
        oba.extend(format!("{druh}-{arch}").bytes());
        let o = aktualizacia::odtlacok(&oba);
        if let Ok(p) = self.podpisy.lock()
            && let Some((_, r)) = p.iter().find(|(x, _)| *x == o)
        {
            return r.clone();
        }
        let r = podpis_balika::over_popis(popis, &podpis, &self.kluce, druh, arch).map(|_| ());
        if let Ok(mut p) = self.podpisy.lock() {
            if p.len() >= 8 {
                drop(p.remove(0));
            }
            p.push((o, r.clone()));
        }
        r
    }

    /// Ponuka pre krabičku: verzia balíka, ak je novší ako to, čo krabička práve spúšťa. `len_podpisany` – kto sa pýta,
    /// podpis vyžaduje (`podpis=1`, H505).
    pub fn ponuka(
        &self,
        druh: &str,
        arch: &str,
        verzia: &str,
        cas: u64,
        len_podpisany: bool,
    ) -> Option<Balik> {
        match self.precitaj(druh, arch, len_podpisany) {
            Ok(Some((b, _))) if b.novsi_ako(verzia, cas) => Some(b),
            _ => None,
        }
    }

    /// **H505:** balík zberača pre tento systém, ktorým sa smie vymeniť zberač `verzia` z času `cas`: novší, podpísaný
    /// a nie starší ako už prijatý. Kým toto PC podpis ešte nevyžaduje, aj nepodpísaný – s dôvodom (tretia hodnota).
    /// `Ok(None)` – nič novšie; chyba – novší balík v priečinku je, ale neprijme sa.
    fn na_vymenu(&self, arch: &str, verzia: &str, cas: u64) -> Result<Option<NaVymenu>, String> {
        let b = match self.balik("zberac", arch)? {
            Some(b) if b.0.novsi_ako(verzia, cas) => b,
            _ => return Ok(None),
        };
        let stav = Stav::citaj(&self.koren);
        match self.podpisany("zberac", arch) {
            Ok(None) => Ok(None),
            Ok(Some((b, d))) => {
                podpis_balika::over_vek(&b, cas, stav.najvyssi("zberac", arch))?;
                crate::podpis::prijmi(&self.koren, &b);
                Ok(Some((b, d, None)))
            }
            Err(e) if stav.povinny => Err(e),
            Err(e) => Ok(Some((b.0, b.1, Some(e)))),
        }
    }

    /// Krabička `kto` hlásila plnú kartu (z hlásenia alebo z denníka pri štarte servera).
    pub fn plna_karta(&self, kto: &str, b: BezMiesta) {
        if let Ok(mut m) = self.bez_miesta.lock() {
            m.insert(kto.to_string(), b);
        }
    }

    /// Krabička `kto` hlásila voľné miesto na karte (kontrola karty) – platí pre krabičku, ktorej sa verzia predtým
    /// nezmestila (po upratovaní karty sa jej balík znova ponúkne, ak sa zmestí).
    pub fn volne_miesto(&self, kto: &str, bajty: u64) {
        if let Ok(mut m) = self.bez_miesta.lock()
            && let Some(e) = m.get_mut(kto)
        {
            e.velkost = Some(bajty);
        }
    }

    /// Nezmestí sa balík `b` krabičke `kto`, ktorá spúšťa `verzia`? Vráti dôvod (neponúka sa). Iná verzia KLÍČA na
    /// krabičke záznam zruší.
    pub fn nezmesti_sa(&self, kto: &str, b: &Balik, verzia: &str) -> Option<String> {
        let mut m = self.bez_miesta.lock().ok()?;
        let e = m.get_mut(kto)?;
        match e.verzia_krabicky.as_deref() {
            None => e.verzia_krabicky = Some(verzia.to_string()),
            Some(v) if v != verzia => {
                m.remove(kto);
                return None;
            }
            Some(_) => {}
        }
        if e.velkost.is_none() && e.zlyhana == b.verzia {
            e.velkost = Some(b.spolu());
        }
        let najviac = e.velkost?.saturating_sub(REZERVA_KARTY);
        (b.spolu() > najviac).then(|| {
            format!(
                "na karte nie je miesto (verzia {} sa nezmestila; balík {:.1} MB, zmestí sa najviac ~{:.1} MB)",
                e.zlyhana,
                b.spolu() as f64 / 1_048_576.0,
                najviac as f64 / 1_048_576.0
            )
        })
    }

    /// Prvá ponuka danej verzie tomuto zariadeniu? (riadok do okna len raz)
    pub fn prvy_raz(&self, kto: &str, verzia: &str) -> bool {
        self.ponuknute.lock().map(|mut p| p.insert((kto.to_string(), verzia.to_string()))).unwrap_or(false)
    }

    /// Popis balíka (presne text súboru) – len ak je to stále ponúkaná verzia.
    pub fn popis(&self, druh: &str, arch: &str, verzia: &str) -> Result<Vec<u8>, String> {
        let (b, d) = self.balik(druh, arch)?.ok_or("balík už nie je")?;
        if b.verzia != verzia {
            return Err(format!("ponúkaná je už verzia {}", b.verzia));
        }
        std::fs::read(d.join(POPIS)).map_err(|e| e.to_string())
    }

    /// A18: priečinok skladu skúšobných médií.
    pub fn sklad_medii(&self) -> PathBuf {
        self.koren.join(MEDIA)
    }

    /// A18: kus skúšobného média podľa odtlačku BLAKE3 (64 malých šestnástkových znakov) – len súbor skladu, ktorého
    /// obsah sedí s odtlačkom (overí sa raz pre každú zmenu súboru, ako súbory balíka).
    pub fn kus_media(&self, odtlacok: &str, od: u64, kolko: usize) -> Result<Vec<u8>, String> {
        let platny = odtlacok.len() == 64
            && odtlacok.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        let o = platny.then(|| aktualizacia::z_hex(odtlacok)).flatten().ok_or("neplatný odtlačok média")?;
        let p = self.sklad_medii().join(odtlacok);
        let velkost = std::fs::metadata(&p)
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .ok_or_else(|| format!("médium {} na zberači nie je", &odtlacok[..12]))?;
        let s = aktualizacia::Subor { cesta: odtlacok.to_string(), velkost, odtlacok: o };
        if !self.over(&p, &s) {
            return Err(format!("médium {} na zberači nesedí s odtlačkom", &odtlacok[..12]));
        }
        if od > velkost {
            return Err("začiatok za koncom súboru".into());
        }
        let kolko = kolko.min(KUS_B).min((velkost - od) as usize);
        use std::io::{Read, Seek, SeekFrom};
        let mut f = std::fs::File::open(&p).map_err(|e| e.to_string())?;
        f.seek(SeekFrom::Start(od)).map_err(|e| e.to_string())?;
        let mut v = vec![0u8; kolko];
        f.read_exact(&mut v).map_err(|e| e.to_string())?;
        Ok(v)
    }

    /// Kus súboru balíka (`od` bajtov od začiatku, najviac [`KUS_B`]).
    pub fn kus(
        &self,
        druh: &str,
        arch: &str,
        verzia: &str,
        cesta: &str,
        od: u64,
        kolko: usize,
    ) -> Result<Vec<u8>, String> {
        let (b, d) = self.balik(druh, arch)?.ok_or("balík už nie je")?;
        if b.verzia != verzia {
            return Err(format!("ponúkaná je už verzia {}", b.verzia));
        }
        let neni = || format!("súbor {cesta} {}", aktualizacia::NIE_JE_V_BALIKU);
        // H505: podpis nie je v popise, ale patrí k nemu – pošle sa celý (má 11 kB)
        if cesta == podpis_balika::SUBOR {
            return std::fs::read(d.join(cesta))
                .ok()
                .filter(|p| od == 0 && p.len() <= KUS_B)
                .ok_or_else(neni);
        }
        let s = b.subor(cesta).ok_or_else(neni)?;
        if od > s.velkost {
            return Err("začiatok za koncom súboru".into());
        }
        let kolko = kolko.min(KUS_B).min((s.velkost - od) as usize);
        use std::io::{Read, Seek, SeekFrom};
        let mut f = std::fs::File::open(Self::cesta_suboru(&d, cesta)).map_err(|e| e.to_string())?;
        f.seek(SeekFrom::Start(od)).map_err(|e| e.to_string())?;
        let mut v = vec![0u8; kolko];
        f.read_exact(&mut v).map_err(|e| e.to_string())?;
        Ok(v)
    }
}

/// Krátka verzia (7 znakov) odtlačku zostavenia tohto programu.
pub fn vlastna_verzia() -> String {
    option_env!("GITHUB_SHA").map(|c| c[..c.len().min(7)].to_string()).unwrap_or_else(|| "vyvojova".into())
}

/// Čas zostavenia tohto programu (čas commitu z CI, 0 = neznámy).
pub fn vlastny_cas() -> u64 {
    option_env!("ORCHIDEA_CAS").and_then(|c| c.trim().parse().ok()).unwrap_or(0)
}

/// Procesor a systém tohto programu v mene balíka.
pub fn vlastna_arch() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// Tento zberač pre [`crate::synchronizacia::prevezmi_zberac`] (`vlastna` = procesor a verzia).
pub fn tento_zberac(vlastna: &(String, String)) -> crate::synchronizacia::Zberac<'_> {
    crate::synchronizacia::Zberac {
        arch: &vlastna.0,
        verzia: &vlastna.1,
        cas: vlastny_cas(),
        kluce: sklenik_korene::kanal::VEREJNY_KLUC,
    }
}

/// F3: ak je v `_aktualizacia\zberac-<systém>-<procesor>` novší zberač, vymení tento program a spustí nový
/// (s rovnakými argumentmi). Vráti popis, čo sa stalo (`None` – nič nové). Pri úspechu sa proces ukončí.
/// **Vo Windows len ohlási, že nová verzia je pripravená** (R269) – nainštaluje ju [`nainstaluj`] (R272).
pub fn vymen_sa(ponuky: &Ponuky, hlas: &dyn Fn(&str)) -> Option<String> {
    // H505: len balík s podpisom vydavateľa, aj keď ho do priečinka dal človek ručne
    let (b, d, bez_podpisu) = match ponuky.na_vymenu(&vlastna_arch(), &vlastna_verzia(), vlastny_cas()) {
        Ok(Some(x)) => x,
        Ok(None) => return None,
        Err(e) => return Some(format!("aktualizácia zberača: {e} – ostáva terajšia verzia")),
    };
    // ochrana pred slučkou: nový program po spustení hlási inú verziu, než je v popise
    let znacka = d.join(".nainstalovane");
    if std::fs::read_to_string(&znacka).is_ok_and(|t| t.trim() == b.verzia) {
        return Some(format!(
            "aktualizácia zberača: verzia {} už bola nainštalovaná, no beží {} – popis balíka nesedí, vymeňte zberač ručne",
            b.verzia,
            vlastna_verzia()
        ));
    }
    let exe_meno = if cfg!(windows) { "orchidea-zberac.exe" } else { "orchidea-zberac" };
    let s = b.subor(exe_meno)?;
    let novy = std::fs::read(Ponuky::cesta_suboru(&d, &s.cesta)).ok()?;
    if aktualizacia::odtlacok(&novy) != s.odtlacok {
        return Some("aktualizácia zberača: súbor nesedí s popisom".into());
    }
    // R269/R272/H25: vo Windows tu zberač program nevymieňa – nainštaluje ho [`nainstaluj`] (kliknutím v okne, pri
    // ďalšom spustení alebo sám, keď vlastník nepracuje s počítačom); tu sa len ohlási
    if cfg!(windows) {
        return Some(format!(
            "aktualizácia zberača: nová verzia {} je pripravená – nainštaluje sa sama, keď nebudete pracovať s \
             počítačom (najneskôr o 6 h), hneď po kliknutí v okne alebo pri ďalšom spustení zberača{}",
            b.verzia,
            bez_podpisu.map(|e| format!(" · {e} (H505, zatiaľ nie je povinný)")).unwrap_or_default()
        ));
    }
    let exe = std::env::current_exe().ok()?;
    let stary = exe.with_extension("stary");
    let _ = std::fs::remove_file(&stary);
    if let Err(e) = std::fs::rename(&exe, &stary) {
        return Some(format!("aktualizácia zberača: program sa nedá premenovať ({e}) – vymeňte ho ručne"));
    }
    if let Err(e) = std::fs::write(&exe, &novy) {
        let _ = std::fs::rename(&stary, &exe);
        return Some(format!("aktualizácia zberača: zápis zlyhal ({e})"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755));
    }
    let _ = std::fs::write(&znacka, format!("{}\n", b.verzia));
    hlas(&format!("zberač sa aktualizuje: {} → {} – spúšťam novú verziu", vlastna_verzia(), b.verzia));
    match std::process::Command::new(&exe).args(std::env::args_os().skip(1)).env(NASLEDNIK, "1").spawn() {
        Ok(_) => {
            // nový zberač čaká, kým tento uvoľní porty
            std::thread::sleep(std::time::Duration::from_millis(300));
            std::process::exit(0);
        }
        Err(e) => {
            let _ = std::fs::remove_file(&exe);
            let _ = std::fs::rename(&stary, &exe);
            let _ = std::fs::remove_file(&znacka);
            Some(format!("aktualizácia zberača: nová verzia sa nespustila ({e}) – beží stará"))
        }
    }
}

/// Premenná prostredia nového zberača po výmene – počká, kým starý uvoľní porty.
pub const NASLEDNIK: &str = "ORCHIDEA_ZBERAC_NASLEDNIK";

/// R265: ostatné programy z balíka zberača (ORCHIDEA Zapisovač `sadic.exe`) vedľa zberača – vždy aktuálne.
/// Vlastník 27. 11.: „Zapisovač by mohol byť tiež tam ako zberač a vždy by bol aktuálny“. Vráti popisy zmien.
pub fn obnov_pomocne(ponuky: &Ponuky) -> Vec<String> {
    let Some(priecinok) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) else {
        return Vec::new();
    };
    let vlastne =
        std::env::current_exe().ok().and_then(|e| e.file_name().map(|n| n.to_string_lossy().to_string()));
    let mut zmeny: Vec<String> = crate::podpis::veta_raz(&ponuky.koren).into_iter().collect();
    zmeny.extend(obnov_pomocne_v(ponuky, &vlastna_arch(), &priecinok, vlastne.as_deref().unwrap_or("")));
    zmeny
}

/// Jadro [`obnov_pomocne`]: súbory balíka `zberac-<arch>` v koreni balíka (okrem zberača `vlastne`) skopíruje do
/// `ciel`, ak tam chýbajú alebo sa líšia od popisu. Bežiaci program sa len premenuje (Windows to dovolí).
pub fn obnov_pomocne_v(ponuky: &Ponuky, arch: &str, ciel: &Path, vlastne: &str) -> Vec<String> {
    let mut zmeny = Vec::new();
    // H505: len z podpísaného balíka, keď je už podpis povinný (dôvod odmietnutia píše vymen_sa)
    let stav = Stav::citaj(&ponuky.koren);
    let Ok(Some((b, d))) = ponuky.precitaj("zberac", arch, stav.povinny) else { return zmeny };
    // balík starší ako bežiaci zberač pomocné programy nevracia späť (28. 11. 2026: zberač 95141f8 spustený ručne,
    // v _aktualizacia ostal balík 751d76f → sadic.exe sa vrátil na 751d76f)
    if b.cas < vlastny_cas().max(stav.najvyssi("zberac", arch)) {
        return zmeny;
    }
    for s in &b.subory {
        let zberac = s.cesta.starts_with("orchidea-zberac");
        if s.cesta.contains('/') || zberac || s.cesta.eq_ignore_ascii_case(vlastne) {
            continue;
        }
        let cesta = ciel.join(&s.cesta);
        let aktualny = std::fs::read(&cesta)
            .is_ok_and(|x| x.len() as u64 == s.velkost && aktualizacia::odtlacok(&x) == s.odtlacok);
        if aktualny {
            continue;
        }
        let r = (|| -> std::io::Result<()> {
            let novy = cesta.with_extension("novy");
            // zapíšu sa presne tie bajty, ktoré sedia s podpísaným popisom
            let data = std::fs::read(Ponuky::cesta_suboru(&d, &s.cesta))?;
            if aktualizacia::odtlacok(&data) != s.odtlacok {
                return Err(std::io::Error::other("súbor nesedí s popisom"));
            }
            std::fs::write(&novy, data)?;
            if cesta.exists() {
                let stary = cesta.with_extension("stary");
                let _ = std::fs::remove_file(&stary);
                std::fs::rename(&cesta, &stary)?;
            }
            std::fs::rename(&novy, &cesta)
        })();
        zmeny.push(match r {
            Ok(()) => format!("{} aktualizovaný na {} (R265)", s.cesta, b.verzia),
            Err(e) => format!("{} sa nepodarilo aktualizovať: {e}", s.cesta),
        });
    }
    zmeny
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn docasny(meno: &str) -> PathBuf {
        let zaklad = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let n = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        zaklad.join(format!("orchidea-{meno}-{n}"))
    }

    /// H505: PC si vymení seba aj Zapisovač len za podpísaný, novší a nie starší balík – aj keď ho do priečinka vložil
    /// človek ručne. Pred prvým platným podpisom ako doteraz, s dôvodom.
    #[test]
    fn h505_vymena_len_za_podpisany_balik() {
        let m = docasny("h505-pc");
        let ciel = m.join("program");
        std::fs::create_dir_all(&ciel).unwrap();
        let p = Ponuky::skusobne(&m);
        let w = "windows-x86_64";
        let d = p.priecinok("zberac", w).unwrap();
        let sadic = || std::fs::read_to_string(ciel.join("sadic.exe")).unwrap_or_default();
        let vloz = |verzia: &str, cas: u64, podpisat: bool| {
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("orchidea-zberac.exe"), verzia).unwrap();
            std::fs::write(d.join("sadic.exe"), format!("SADIC {verzia}")).unwrap();
            aktualizacia::zbal_priecinok(&d, "zberac", w, verzia, cas).unwrap();
            if podpisat {
                crate::podpis::skusobny(&d);
            }
        };
        let vymena = || p.na_vymenu(w, "0000000", 1000);
        let pomocne = || obnov_pomocne_v(&p, w, &ciel, "orchidea-zberac.exe").len();
        // pred zapnutím: nepodpísaný balík ako doteraz, dôvod ide do denníka
        vloz("aaa1111", 2000, false);
        assert!(vymena().unwrap().unwrap().2.unwrap().contains(podpis_balika::CHYBA_BEZ_PODPISU));
        assert_eq!((pomocne(), sadic().as_str()), (1, "SADIC aaa1111"));
        // prvý platný podpis
        vloz("bbb2222", 3000, true);
        assert_eq!(vymena().unwrap().unwrap().2, None);
        assert!(Stav::citaj(&m.join(PRIECINOK)).povinny);
        assert_eq!((pomocne(), sadic().as_str()), (1, "SADIC bbb2222"));
        // ručne vložený nepodpísaný, podpis iného balíka, starší podpísaný: nič sa nevymení
        vloz("ccc3333", 4000, false);
        assert!(vymena().unwrap_err().contains(podpis_balika::CHYBA_BEZ_PODPISU));
        assert_eq!(pomocne(), 0);
        let cudzi = {
            vloz("ddd4444", 5000, true);
            std::fs::read(d.join(podpis_balika::SUBOR)).unwrap()
        };
        vloz("ccc3333", 4000, false);
        std::fs::write(d.join(podpis_balika::SUBOR), cudzi).unwrap();
        assert!(vymena().unwrap_err().contains("neplatí"));
        assert_eq!(pomocne(), 0);
        vloz("eee5555", 2500, true);
        assert!(vymena().unwrap_err().contains("staršia ako už prijatá"));
        assert_eq!(pomocne(), 0);
        // podpísaný, no súbor sa po podpise zmenil
        vloz("fff6666", 6000, true);
        std::fs::write(d.join("sadic.exe"), "SADIC fff6667").unwrap();
        assert!(vymena().is_err());
        assert_eq!((pomocne(), sadic().as_str()), (0, "SADIC bbb2222"));
        // rovnaká alebo staršia verzia ako bežiaca nie je dôvod na riadok, ani keď podpis nemá
        vloz("0000000", 1000, false);
        assert_eq!(vymena(), Ok(None));
        let _ = std::fs::remove_dir_all(&m);
    }

    /// R265: Zapisovač z balíka zberača sa skopíruje vedľa zberača; rovnaký sa znova nekopíruje, zmenený áno.
    #[test]
    fn r265_zapisovac_vedla_zberaca() {
        let m = docasny("pomocne");
        let ciel = docasny("pomocne-ciel");
        std::fs::create_dir_all(&ciel).unwrap();
        let p = Ponuky::novy(&m);
        let d = p.priecinok("zberac", "windows-x86_64").unwrap();
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("orchidea-zberac.exe"), b"ZBERAC").unwrap();
        std::fs::write(d.join("sadic.exe"), b"ZAPISOVAC-1").unwrap();
        aktualizacia::zbal_priecinok(&d, "zberac", "windows-x86_64", "abc1234", 1).unwrap();
        let z = obnov_pomocne_v(&p, "windows-x86_64", &ciel, "orchidea-zberac.exe");
        assert_eq!(z.len(), 1, "{z:?}");
        assert_eq!(std::fs::read(ciel.join("sadic.exe")).unwrap(), b"ZAPISOVAC-1");
        assert!(!ciel.join("orchidea-zberac.exe").exists(), "zberač sa vymieňa inak (vymen_sa)");
        assert!(
            obnov_pomocne_v(&p, "windows-x86_64", &ciel, "orchidea-zberac.exe").is_empty(),
            "už aktuálny"
        );
        std::fs::write(d.join("sadic.exe"), b"ZAPISOVAC-2").unwrap();
        aktualizacia::zbal_priecinok(&d, "zberac", "windows-x86_64", "def5678", 2).unwrap();
        assert_eq!(obnov_pomocne_v(&p, "windows-x86_64", &ciel, "orchidea-zberac.exe").len(), 1);
        assert_eq!(std::fs::read(ciel.join("sadic.exe")).unwrap(), b"ZAPISOVAC-2");
        assert_eq!(std::fs::read(ciel.join("sadic.stary")).unwrap(), b"ZAPISOVAC-1");
        let _ = std::fs::remove_dir_all(&m);
        let _ = std::fs::remove_dir_all(&ciel);
    }

    /// Chyba E 28. 11.: kontrola prebehla medzi zápisom nového programu (rovnaká veľkosť) a nového popisu.
    /// Nový popis musí platiť hneď – zapamätaný je odtlačok súboru, nie výsledok „nesedí“.
    #[test]
    fn novy_popis_po_kontrole_uprostred_kopirovania() {
        let m = docasny("poradie");
        let p = Ponuky::novy(&m);
        let d = p.priecinok("zberac", "windows-x86_64").unwrap();
        std::fs::create_dir_all(&d).unwrap();
        let exe = d.join("orchidea-zberac.exe");
        let stary_cas = SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::write(&exe, b"STARY-1").unwrap();
        aktualizacia::zbal_priecinok(&d, "zberac", "windows-x86_64", "1111111", 1).unwrap();
        // nový program (rovnaká veľkosť) je už zapísaný, popis ešte starý
        std::fs::write(&exe, b"NOVY--2").unwrap();
        std::fs::File::options().write(true).open(&exe).unwrap().set_modified(stary_cas).unwrap();
        assert!(p.balik("zberac", "windows-x86_64").is_err(), "starý popis s novým programom nesedí");
        // nový popis (súbor sa už nemení)
        let popis = aktualizacia::Balik::z_textu(&std::fs::read_to_string(d.join(POPIS)).unwrap()).unwrap();
        assert_eq!(popis.verzia, "1111111");
        aktualizacia::zbal_priecinok(&d, "zberac", "windows-x86_64", "2222222", 2).unwrap();
        std::fs::File::options().write(true).open(&exe).unwrap().set_modified(stary_cas).unwrap();
        let (b, _) = p.balik("zberac", "windows-x86_64").unwrap().expect("nový popis platí");
        assert_eq!(b.verzia, "2222222");
        // čerstvo zapísaný súbor sa nepamätá: zmena obsahu bez zmeny času a veľkosti sa ešte prejaví
        std::fs::write(d.join("sadic.exe"), b"Z1").unwrap();
        aktualizacia::zbal_priecinok(&d, "zberac", "windows-x86_64", "3333333", 3).unwrap();
        assert!(p.balik("zberac", "windows-x86_64").unwrap().is_some());
        assert!(!p.overene.lock().unwrap().contains_key(&d.join("sadic.exe")), "čerstvý súbor sa nepamätá");
        let _ = std::fs::remove_dir_all(&m);
    }

    /// A18: zberač pošle kus média len podľa platného odtlačku a len keď obsah v sklade sedí; cesty mimo skladu nie.
    #[test]
    fn a18_kus_media_podla_odtlacku() {
        let m = docasny("media");
        let p = Ponuky::novy(&m);
        let data: Vec<u8> = (0..(KUS_B + 7)).map(|i| (i % 253) as u8).collect();
        let o = aktualizacia::hex(&aktualizacia::odtlacok(&data));
        assert!(p.kus_media(&o, 0, KUS_B).unwrap_err().contains("na zberači nie je"));
        std::fs::create_dir_all(p.sklad_medii()).unwrap();
        std::fs::write(p.sklad_medii().join(&o), &data).unwrap();
        assert_eq!(p.kus_media(&o, 0, KUS_B * 4).unwrap(), data[..KUS_B]);
        assert_eq!(p.kus_media(&o, KUS_B as u64, KUS_B).unwrap(), data[KUS_B..]);
        assert!(p.kus_media(&o, (KUS_B + 8) as u64, 1).is_err(), "za koncom");
        for zly in ["../popis.txt", "", &o[..63], &o.to_uppercase(), &format!("{}/..", &o[..61])] {
            assert!(p.kus_media(zly, 0, 1).unwrap_err().contains("neplatný"), "{zly:?}");
        }
        // obsah v sklade sa zmenil (karta servera?) → nepošle sa
        let mut zle = data.clone();
        zle[5] ^= 1;
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(p.sklad_medii().join(&o), &zle).unwrap();
        assert!(p.kus_media(&o, 0, 1).unwrap_err().contains("nesedí"));
        let _ = std::fs::remove_dir_all(&m);
    }

    #[test]
    fn r264_ponuka_len_overeneho_noveho_balika() {
        let m = docasny("ponuky");
        let p = Ponuky::novy(&m);
        assert!(p.balik("klic", "aarch64").unwrap().is_none(), "žiadny balík");
        let d = p.priecinok("klic", "aarch64").unwrap();
        std::fs::create_dir_all(d.join("usr").join("bin")).unwrap();
        std::fs::write(d.join("init"), vec![7u8; KUS_B + 10]).unwrap();
        std::fs::write(d.join("usr").join("bin").join("hevc_meranie"), b"HEVC").unwrap();
        aktualizacia::zbal_priecinok(&d, "klic", "aarch64", "abc1234", 100).unwrap();
        let (b, _) = p.balik("klic", "aarch64").unwrap().unwrap();
        assert_eq!(b.verzia, "abc1234");
        assert!(p.ponuka("klic", "aarch64", "0000000", 50, false).is_some());
        assert!(p.ponuka("klic", "aarch64", "abc1234", 50, false).is_none(), "tá istá verzia");
        assert!(p.ponuka("klic", "aarch64", "0000000", 200, false).is_none(), "krabička má novšiu");
        assert!(p.ponuka("klic", "armv7", "0000000", 0, false).is_none(), "iný procesor");
        // kusy: prvý celý, druhý zvyšok; za koncom chyba; iná verzia chyba
        assert_eq!(p.kus("klic", "aarch64", "abc1234", "init", 0, KUS_B * 4).unwrap().len(), KUS_B);
        assert_eq!(p.kus("klic", "aarch64", "abc1234", "init", KUS_B as u64, KUS_B).unwrap().len(), 10);
        assert!(p.kus("klic", "aarch64", "abc1234", "init", (KUS_B + 11) as u64, 1).is_err());
        assert!(p.kus("klic", "aarch64", "ffff000", "init", 0, 1).is_err());
        assert!(p.kus("klic", "aarch64", "abc1234", "../popis.txt", 0, 1).is_err());
        assert!(p.popis("klic", "aarch64", "abc1234").unwrap().starts_with(b"# ORCHIDEA"));
        // zmenený súbor po zbalení: balík sa neponúkne
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(d.join("usr").join("bin").join("hevc_meranie"), b"HEVX").unwrap();
        assert!(p.balik("klic", "aarch64").is_err());
        assert!(p.ponuka("klic", "aarch64", "0000000", 50, false).is_none());
        assert!(p.priecinok("..", "x").is_none() && p.priecinok("klic", "a/b").is_none());
        let _ = std::fs::remove_dir_all(&m);
    }
}

// ---------------------------------------------------------------- R272: aktualizácia zberača vo Windows

/// Vlastník 29. 11. 2026, 13:37–13:39: „treba vyriešiť aj update zberača … v okne sa zobrazí nová verzia
/// a kliknutím sa nainštaluje; ak nekliknem, tak pri ďalšom spustení sa nainštaluje; dá pozor, aby neprerušilo
/// komunikáciu s krabičkami“.
///
/// - Novú verziu stiahne server zberača z GitHubu (vydanie `aktualizacia-zberac`) a PC si ju pri synchronizácii
///   prevezme zo servera ([`crate::synchronizacia::prevezmi_zberac`], overené BLAKE3).
/// - Výmenu nerobí bežiaci zberač (premenovanie seba, zápis a spustenie programu – to antivírus 28. a 29. 11.
///   vyhodnotil ako škodlivé), ale **príkazový súbor `orchidea-zberac-vymena.cmd`**, ktorý zberač napíše vedľa
///   seba: počká, kým sa zberač zavrie, starý program skopíruje na `.stary`, nový na jeho miesto (pri chybe vráti
///   starý) a spustí ho.
/// - Inštalácia sa spustí po kliknutí ([`ziadaj_instalaciu`]) alebo pri štarte, **len v bezpečnej chvíli**
///   ([`bezpecna_chvila`]): nebeží synchronizácia a žiadna krabička neposlala správu posledných 30 s.
/// - H25 (vlastník 5. 12. 2026, 14:56: „nech sám zváži, kedy sa môže spustiť aktualizácia; niekedy bude potrebná
///   a ja nebudem pri PC, tak nech si ju spustí sám, v najbližší najvhodnejší čas“): **bez kliknutia sa nainštaluje
///   sama** ([`cas_na_automaticku_instalaciu`]) – najskôr 10 min po pripravení, v bezpečnej chvíli, keď vlastník
///   aspoň 5 min nepracuje s počítačom a nie je otvorené dialógové okno zberača; najneskôr 6 h po pripravení aj
///   počas práce.
static ZIADOST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Inštaláciu žiadal používateľ kliknutím v okne (nová verzia sa otvorí s oknom).
static KLIKNUTE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SYNCHRONIZACIA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Čas poslednej správy krabičky (sekundy od 1970), 0 = žiadna.
static POSLEDNA_SPRAVA: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static STAV: Mutex<Option<String>> = Mutex::new(None);

/// Ticho od poslednej správy krabičky, kým sa smie zberač vymeniť.
const TICHO_PRED_VYMENOU: u64 = 30;
/// Príkazový súbor výmeny vedľa zberača.
pub const SKRIPT_VYMENY: &str = "orchidea-zberac-vymena.cmd";

/// Overený nový program vedľa zberača, z ktorého ho [`SKRIPT_VYMENY`] skopíruje (a potom zmaže).
const NOVY_ZBERAC: &str = "orchidea-zberac.novy";

fn teraz_s() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |t| t.as_secs())
}

/// Krabička práve poslala správu (volá siet.rs pri každom rámci od krabičky).
pub fn zaznamenaj_spravu_krabicky() {
    POSLEDNA_SPRAVA.store(teraz_s(), std::sync::atomic::Ordering::Relaxed);
}

/// Synchronizácia so serverom začína (`true`) alebo skončila (`false`).
pub fn synchronizacia_bezi(bezi: bool) {
    SYNCHRONIZACIA.store(bezi, std::sync::atomic::Ordering::Relaxed);
}

/// Smie sa zberač teraz na pár sekúnd zavrieť? Nebeží synchronizácia a krabičky mlčia aspoň 30 s.
pub fn bezpecna_chvila() -> bool {
    bezpecna(
        SYNCHRONIZACIA.load(std::sync::atomic::Ordering::Relaxed),
        POSLEDNA_SPRAVA.load(std::sync::atomic::Ordering::Relaxed),
        teraz_s(),
    )
}

fn bezpecna(synchronizacia: bool, posledna_sprava: u64, teraz: u64) -> bool {
    !synchronizacia && teraz.saturating_sub(posledna_sprava) >= TICHO_PRED_VYMENOU
}

/// Novší overený a podpísaný zberač pripravený na inštaláciu: (balík, nový program).
fn pripraveny(ponuky: &Ponuky) -> Option<(Balik, PathBuf)> {
    let (b, d, _) = ponuky.na_vymenu(&vlastna_arch(), &vlastna_verzia(), vlastny_cas()).ok()??;
    // ochrana pred slučkou (rovnaká ako vo vymen_sa): táto verzia už bola nainštalovaná, a predsa beží iná
    if std::fs::read_to_string(d.join(".nainstalovane")).is_ok_and(|t| t.trim() == b.verzia) {
        return None;
    }
    let exe = if cfg!(windows) { "orchidea-zberac.exe" } else { "orchidea-zberac" };
    let s = b.subor(exe)?;
    let p = Ponuky::cesta_suboru(&d, &s.cesta);
    Some((b, p))
}

/// Verzia novšieho overeného zberača pripraveného na inštaláciu (okno ju ukáže s tlačidlom).
pub fn pripravena_verzia(ponuky: &Ponuky) -> Option<String> {
    pripraveny(ponuky).map(|(b, _)| b.verzia)
}

/// Okno: používateľ klikol na „Nainštalovať teraz“ – zberač sa vymení v najbližšej bezpečnej chvíli.
#[cfg_attr(not(windows), allow(dead_code))] // volá okno zberača (len Windows)
pub fn ziadaj_instalaciu() {
    KLIKNUTE.store(true, std::sync::atomic::Ordering::Relaxed);
    AUTOMATICKA.store(false, std::sync::atomic::Ordering::Relaxed);
    ziadaj_pri_starte();
}

/// Pri štarte zberača: pripravená verzia sa nainštaluje v najbližšej bezpečnej chvíli (bez kliknutia – nová
/// verzia sa potom spustí rovnako ako táto, napr. skrytá po prihlásení).
pub fn ziadaj_pri_starte() {
    ZIADOST.store(true, std::sync::atomic::Ordering::Relaxed);
    nastav_stav(Some("inštalácia novej verzie čaká na vhodnú chvíľu (keď neprebieha prenos)".into()));
}

/// Argumenty nového zberača: rovnaké ako tohto; `ukaz_okno` = `Some(true)` – bez `--skryte` (po kliknutí v okne,
/// alebo okno bolo pri automatickej inštalácii vidieť), `Some(false)` – s `--skryte` (okno bolo skryté), `None` – bez
/// zmeny (inštalácia pri štarte).
fn argumenty_noveho(argumenty: impl Iterator<Item = String>, ukaz_okno: Option<bool>) -> Vec<String> {
    let mut v: Vec<String> = argumenty.filter(|a| !(ukaz_okno == Some(true) && a == "--skryte")).collect();
    if ukaz_okno == Some(false) && !v.iter().any(|a| a == "--skryte") {
        v.push("--skryte".into());
    }
    v
}

/// Žiada sa inštalácia (kliknutím)?
pub fn ziadost_instalacie() -> bool {
    ZIADOST.load(std::sync::atomic::Ordering::Relaxed)
}

/// Krátky text o inštalácii pre okno (`None` – nič sa nedeje).
#[cfg_attr(not(windows), allow(dead_code))] // volá okno zberača (len Windows)
pub fn stav_instalacie() -> Option<String> {
    STAV.lock().ok().and_then(|s| s.clone())
}

fn nastav_stav(t: Option<String>) {
    if let Ok(mut s) = STAV.lock() {
        *s = t;
    }
}

// ---------------------------------------------------------------- H25: automatická inštalácia vo Windows

/// Od pripravenia novej verzie aspoň toľko sekúnd – vlastník má čas kliknúť sám, nič sa nedeje hneď po stiahnutí.
const CAKANIE_PO_PRIPRAVENI: u64 = 10 * 60;
/// Vlastník nepracuje s počítačom: bez stlačenia klávesu či pohybu myši aspoň toľko sekúnd.
const NECINNOST_PRED_INSTALACIOU: u64 = 5 * 60;
/// Poistka: najneskôr toľko sekúnd po pripravení sa verzia nainštaluje aj počas práce (v bezpečnej chvíli).
const NAJNESKOR_PO_PRIPRAVENI: u64 = 6 * 3600;

/// Automatická inštalácia je ohlásená a čaká na druhú kontrolu (o pár sekúnd) – okno medzitým odoberie ikonu.
static AUTOMATICKA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Okno zberača: 0 – nie je, 1 – skryté (len ikona pri hodinách), 2 – viditeľné.
static OKNO: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// Počet otvorených dialógových okien zberača (správa s otázkou, uloženie zostavy, služba sledovania pozretého).
static DIALOGY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// Pripravená verzia a čas (sekundy od 1970), keď ju tento zberač prvý raz videl – len v pamäti (po reštarte platí
/// inštalácia pri štarte).
static PRIPRAVENA_OD: Mutex<Option<(String, u64)>> = Mutex::new(None);

/// Je čas na automatickú inštaláciu? (H25) Verzia pripravená od `pripravene_od`, teraz `teraz` (sekundy od 1970);
/// `necinnost_s` – ako dlho vlastník nepracuje s počítačom (`None` – nevie sa); `bezpecna` – [`bezpecna_chvila`].
///
/// - nikdy mimo bezpečnej chvíle a nikdy skôr ako 10 min po pripravení,
/// - keď vlastník aspoň 5 min nepracuje s počítačom a nie je otvorené dialógové okno zberača,
/// - poistka: 6 h po pripravení aj počas práce; otvorené dialógové okno vtedy len, ak je opustené (5 min nečinnosti)
///   – inak by zabudnutá otázka „Naozaj ukončiť?“ odkladala aktualizáciu donekonečna.
pub fn cas_na_automaticku_instalaciu(
    pripravene_od: u64,
    teraz: u64,
    necinnost_s: Option<u64>,
    dialog_otvoreny: bool,
    bezpecna: bool,
) -> bool {
    let od = teraz.saturating_sub(pripravene_od);
    if !bezpecna || od < CAKANIE_PO_PRIPRAVENI {
        return false;
    }
    let necinny = necinnost_s.is_some_and(|n| n >= NECINNOST_PRED_INSTALACIOU);
    let poistka = od >= NAJNESKOR_PO_PRIPRAVENI;
    if dialog_otvoreny {
        return poistka && necinny;
    }
    necinny || poistka
}

/// Dôvod automatickej inštalácie do denníka.
pub fn dovod_automatickej(necinnost_s: Option<u64>) -> String {
    match necinnost_s {
        Some(n) if n >= NECINNOST_PRED_INSTALACIOU => format!("nečinnosť {} min", n / 60),
        _ => "poistka – 6 h od pripravenia, počítač sa stále používa".into(),
    }
}

fn zapamataj(pamat: &mut Option<(String, u64)>, verzia: Option<&str>, teraz: u64) -> Option<u64> {
    match (verzia, pamat.as_ref()) {
        (None, _) => *pamat = None,
        (Some(v), Some((p, _))) if p == v => {}
        (Some(v), _) => *pamat = Some((v.to_string(), teraz)),
    }
    pamat.as_ref().map(|(_, od)| *od)
}

/// Odkedy je pripravená verzia `verzia` (prvý raz videná teraz → `teraz`); `None` – nič pripravené (pamäť sa zmaže).
pub fn pripravena_od(verzia: Option<&str>, teraz: u64) -> Option<u64> {
    PRIPRAVENA_OD.lock().ok().and_then(|mut p| zapamataj(&mut p, verzia, teraz))
}

/// Sekundy od 1970 teraz.
pub fn teraz() -> u64 {
    teraz_s()
}

/// Prvá kontrola automatickej inštalácie vyšla: ohlási ju (okno odoberie ikonu pri hodinách) – nainštaluje sa pri
/// druhej kontrole o pár sekúnd, ak podmienky stále platia ([`zrus_automaticku`] inak).
pub fn ziadaj_automaticky(dovod: &str) {
    AUTOMATICKA.store(true, std::sync::atomic::Ordering::Relaxed);
    ZIADOST.store(true, std::sync::atomic::Ordering::Relaxed);
    nastav_stav(Some(format!("o pár sekúnd sa nainštaluje sama ({dovod})")));
}

/// Čaká automatická inštalácia na druhú kontrolu?
pub fn automaticka_caka() -> bool {
    AUTOMATICKA.load(std::sync::atomic::Ordering::Relaxed)
}

/// Druhá kontrola nevyšla (vlastník sa vrátil k počítaču, krabička poslala správu …) – automatická inštalácia sa
/// odloží. Žiadosť z kliknutia alebo zo štartu ostáva.
pub fn zrus_automaticku() {
    if AUTOMATICKA.swap(false, std::sync::atomic::Ordering::Relaxed) {
        ZIADOST.store(false, std::sync::atomic::Ordering::Relaxed);
        nastav_stav(None);
    }
}

/// Okno zberača je vidieť (`true`) alebo je skryté v oblasti oznámení (`false`) – nová verzia sa po automatickej
/// inštalácii spustí rovnako.
#[cfg_attr(not(windows), allow(dead_code))] // volá okno zberača (len Windows)
pub fn okno_viditelne(viditelne: bool) {
    OKNO.store(if viditelne { 2 } else { 1 }, std::sync::atomic::Ordering::Relaxed);
}

fn stav_okna() -> Option<bool> {
    match OKNO.load(std::sync::atomic::Ordering::Relaxed) {
        0 => None,
        v => Some(v == 2),
    }
}

/// Otvorené dialógové okno zberača (kým žije, automatická inštalácia čaká).
#[cfg_attr(not(windows), allow(dead_code))] // len okno zberača (Windows)
pub struct OtvorenyDialog(());

#[cfg_attr(not(windows), allow(dead_code))]
impl OtvorenyDialog {
    pub fn novy() -> OtvorenyDialog {
        DIALOGY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        OtvorenyDialog(())
    }
}

impl Drop for OtvorenyDialog {
    fn drop(&mut self) {
        DIALOGY.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Je otvorené dialógové okno zberača?
pub fn dialog_otvoreny() -> bool {
    DIALOGY.load(std::sync::atomic::Ordering::Relaxed) > 0
}

/// Ako dlho (sekundy) vlastník nestlačil kláves ani nepohol myšou – Windows `GetLastInputInfo` a `GetTickCount`
/// (oba v milisekundách od štartu systému; rozdiel cez pretečenie po 49,7 dňa správne).
#[cfg(windows)]
pub fn necinnost_s() -> Option<u64> {
    #[repr(C)]
    struct LastInputInfo {
        velkost: u32,
        cas: u32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetLastInputInfo(i: *mut LastInputInfo) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetTickCount() -> u32;
    }
    let mut i = LastInputInfo { velkost: std::mem::size_of::<LastInputInfo>() as u32, cas: 0 };
    // SAFETY: štruktúra LASTINPUTINFO s vyplnenou veľkosťou žije počas volania; GetTickCount nemá predpoklady.
    unsafe {
        if GetLastInputInfo(&mut i) == 0 {
            return None;
        }
        Some(u64::from(GetTickCount().wrapping_sub(i.cas)) / 1000)
    }
}

/// Inde ako vo Windows sa nečinnosť nezisťuje (server zberača sa vymieňa sám – [`vymen_sa`]).
#[cfg(not(windows))]
pub fn necinnost_s() -> Option<u64> {
    None
}

/// Text pre okno: kedy sa pripravená verzia nainštaluje sama (`None` – nič pripravené).
#[cfg_attr(not(windows), allow(dead_code))] // volá okno zberača (len Windows)
pub fn plan_automatickej() -> Option<String> {
    let od = PRIPRAVENA_OD.lock().ok()?.as_ref()?.1;
    Some(text_planu(od, teraz_s()))
}

fn text_planu(od: u64, teraz: u64) -> String {
    let dnes = crate::prehlad::den(crate::prehlad::miestny(teraz));
    let kedy = |t: u64| crate::prehlad::kedy(crate::prehlad::miestny(t), dnes);
    let (najskor, najneskor) = (od + CAKANIE_PO_PRIPRAVENI, od + NAJNESKOR_PO_PRIPRAVENI);
    if teraz >= najneskor {
        "Nainštaluje sa sama v najbližšej chvíli, keď neprebieha prenos s krabičkami.".into()
    } else if teraz < najskor {
        format!(
            "Nainštaluje sa sama po {}, keď nebudete pracovať s počítačom (najneskôr o {}).",
            kedy(najskor),
            kedy(najneskor)
        )
    } else {
        format!("Nainštaluje sa sama, keď nebudete pracovať s počítačom (najneskôr o {}).", kedy(najneskor))
    }
}

/// Text príkazového súboru výmeny (Windows `cmd`). Pracuje v priečinku zberača (`%~dp0`), čaká na skončenie
/// procesu `pid`, starý program skopíruje na `.stary`, `novy` na `exe_meno`; ak kopírovanie zlyhá, vráti starý.
/// Spánok cez `ping` (príkaz `timeout` bez konzoly nefunguje).
pub fn skript_vymeny(pid: u32, exe_meno: &str, novy: &Path, argumenty: &[String]) -> String {
    let stary = Path::new(exe_meno).with_extension("stary");
    let stary = stary.display();
    let args: String = argumenty.iter().map(|a| format!(" \"{}\"", a.replace('"', ""))).collect();
    let novy = novy.display();
    format!(
        "@echo off\r\n\
         chcp 65001 >nul\r\n\
         rem ORCHIDEA – výmena zberača meraní (R272). Napísal ju zberač pred zavretím; po výmene sa zmaže sama.\r\n\
         cd /d \"%~dp0\"\r\n\
         set /a pokus=0\r\n\
         :cakaj\r\n\
         tasklist /FI \"PID eq {pid}\" /NH | find \" {pid} \" >nul || goto vymen\r\n\
         set /a pokus+=1\r\n\
         if %pokus% geq 60 goto vymen\r\n\
         ping -n 2 127.0.0.1 >nul\r\n\
         goto cakaj\r\n\
         :vymen\r\n\
         copy /y \"{exe_meno}\" \"{stary}\" >nul\r\n\
         copy /y \"{novy}\" \"{exe_meno}\" >nul\r\n\
         if errorlevel 1 copy /y \"{stary}\" \"{exe_meno}\" >nul\r\n\
         del /q \"{novy}\" >nul 2>nul\r\n\
         start \"\" \"{exe_meno}\"{args}\r\n\
         (goto) 2>nul & del \"%~f0\"\r\n"
    )
}

/// Nainštaluje pripravenú verziu: overí program, napíše príkazový súbor výmeny, spustí ho a **ukončí tento
/// proces** (vráti sa len pri chybe). Vo Windows cez `cmd`; inde ako doteraz ([`vymen_sa`]). `automaticky` – dôvod
/// automatickej inštalácie (H25, do denníka); nová verzia sa vtedy spustí s oknom, ak bolo okno vidieť, inak skrytá.
pub fn nainstaluj(ponuky: &Ponuky, hlas: &dyn Fn(&str), automaticky: Option<&str>) -> Result<(), String> {
    let (b, novy) = pripraveny(ponuky).ok_or("nová verzia nie je pripravená")?;
    let s = b
        .subor(if cfg!(windows) { "orchidea-zberac.exe" } else { "orchidea-zberac" })
        .ok_or("bez programu")?;
    let d = std::fs::read(&novy).map_err(|e| format!("nový program sa nedá prečítať: {e}"))?;
    if aktualizacia::odtlacok(&d) != s.odtlacok {
        return Err("nový program nesedí s popisom – neinštaluje sa".into());
    }
    if !cfg!(windows) {
        return vymen_sa(ponuky, hlas).map_or(Ok(()), Err);
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (priecinok, meno) = (
        exe.parent().ok_or("priečinok zberača")?.to_path_buf(),
        exe.file_name().ok_or("meno zberača")?.to_string_lossy().to_string(),
    );
    let okno = if KLIKNUTE.load(std::sync::atomic::Ordering::Relaxed) {
        Some(true)
    } else if automaticky.is_some() {
        stav_okna()
    } else {
        None
    };
    let argumenty = argumenty_noveho(std::env::args().skip(1), okno);
    let skript = priecinok.join(SKRIPT_VYMENY);
    // H505: skript kopíruje presne tie bajty, ktoré sa práve overili, nie súbor z priečinka balíka
    let overeny = priecinok.join(NOVY_ZBERAC);
    std::fs::write(&overeny, &d).map_err(|e| format!("nový program sa nedá zapísať: {e}"))?;
    std::fs::write(&skript, skript_vymeny(std::process::id(), &meno, &overeny, &argumenty))
        .map_err(|e| format!("príkazový súbor výmeny sa nedá zapísať: {e}"))?;
    if let Some(dd) = novy.parent() {
        let _ = std::fs::write(dd.join(".nainstalovane"), format!("{}\n", b.verzia));
    }
    match automaticky {
        Some(dovod) => hlas(&format!(
            "zberač sa aktualizuje automaticky: {} → {} ({dovod}) – zavrie sa a o pár sekúnd sa spustí nová verzia",
            vlastna_verzia(),
            b.verzia
        )),
        None => hlas(&format!(
            "zberač sa aktualizuje: {} → {} – zavrie sa a o pár sekúnd sa spustí nová verzia",
            vlastna_verzia(),
            b.verzia
        )),
    }
    nastav_stav(Some(format!("inštalujem verziu {} – zberač sa na pár sekúnd zavrie", b.verzia)));
    spusti_skript(&skript).map_err(|e| format!("výmena sa nespustila: {e}"))?;
    // riadok denníka sa ešte zapíše (vlákno okna), potom koniec – príkazový súbor čaká na tento proces
    std::thread::sleep(std::time::Duration::from_millis(500));
    std::process::exit(0);
}

#[cfg(windows)]
fn spusti_skript(skript: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP – bez okna konzoly, beží aj po skončení zberača
    std::process::Command::new("cmd")
        .arg("/c")
        .arg(skript)
        .creation_flags(0x0800_0000 | 0x0000_0200)
        .spawn()
        .map(|_| ())
}

#[cfg(not(windows))]
fn spusti_skript(_: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other("len Windows"))
}

#[cfg(test)]
mod r272 {
    use super::*;

    #[test]
    fn skript_vymeny_caka_kopiruje_a_vrati_stary_pri_chybe() {
        let t = skript_vymeny(
            4242,
            "orchidea-zberac.exe",
            Path::new(r"D:\M\_aktualizacia\zberac-windows-x86_64\orchidea-zberac.exe"),
            &["--priecinok".into(), r"D:\M".into()],
        );
        assert!(t.starts_with("@echo off\r\nchcp 65001"));
        assert!(t.contains("tasklist /FI \"PID eq 4242\" /NH | find \" 4242 \""));
        assert!(t.contains("copy /y \"orchidea-zberac.exe\" \"orchidea-zberac.stary\""));
        assert!(t.contains(
            r#"copy /y "D:\M\_aktualizacia\zberac-windows-x86_64\orchidea-zberac.exe" "orchidea-zberac.exe" >nul"#
        ));
        assert!(t.contains(
            "\r\nif errorlevel 1 copy /y \"orchidea-zberac.stary\" \"orchidea-zberac.exe\" >nul\r\n"
        ));
        assert!(!t.contains("||\u{20}copy"), "vetva || závisí od verzie cmd");
        assert!(t.contains("start \"\" \"orchidea-zberac.exe\" \"--priecinok\" \"D:\\M\"\r\n"));
        assert!(!t.contains("timeout"), "timeout bez konzoly nefunguje");
        assert!(t.lines().all(|r| !r.is_empty()));
    }

    #[test]
    fn po_kliknuti_nova_verzia_s_oknom() {
        let a = || ["--skryte".to_string(), "--priecinok".into(), "D:\\M".into()].into_iter();
        assert_eq!(argumenty_noveho(a(), None), vec!["--skryte", "--priecinok", "D:\\M"]);
        assert_eq!(argumenty_noveho(a(), Some(true)), vec!["--priecinok", "D:\\M"]);
        assert_eq!(argumenty_noveho(a(), Some(false)), vec!["--skryte", "--priecinok", "D:\\M"]);
    }

    /// H25: automatická inštalácia – okno sa po výmene ukáže, len ak bolo vidieť; skryté ostane skryté.
    #[test]
    fn h25_automaticka_okno_ako_pred_vymenou() {
        let a = || ["--priecinok".to_string(), "D:\\M".into()].into_iter();
        assert_eq!(argumenty_noveho(a(), Some(false)), vec!["--priecinok", "D:\\M", "--skryte"]);
        assert_eq!(argumenty_noveho(a(), Some(true)), vec!["--priecinok", "D:\\M"]);
        assert_eq!(argumenty_noveho(a(), None), vec!["--priecinok", "D:\\M"]);
    }

    /// H25: hranice 10 min po pripravení, 5 min nečinnosti, 6 h poistka, dialógové okno a bezpečná chvíľa.
    #[test]
    fn h25_cas_na_automaticku_instalaciu() {
        let od = 1_000_000;
        let c = cas_na_automaticku_instalaciu;
        let min = |m: u64| od + m * 60;
        // 10 min po pripravení
        assert!(!c(od, min(9) + 59, Some(3600), false, true), "9 min 59 s po pripravení – ešte nie");
        assert!(c(od, min(10), Some(3600), false, true), "presne 10 min, dlho nečinný");
        // 5 min nečinnosti
        assert!(!c(od, min(30), Some(299), false, true), "pracuje (nečinnosť 4 min 59 s)");
        assert!(c(od, min(30), Some(300), false, true), "nečinnosť presne 5 min");
        assert!(!c(od, min(30), None, false, true), "nečinnosť sa nevie – čaká sa na poistku");
        // bezpečná chvíľa vždy
        assert!(!c(od, min(30), Some(3600), false, false), "beží prenos");
        assert!(!c(od, min(24 * 60), Some(3600), false, false), "ani po poistke nie počas prenosu");
        // otvorené dialógové okno
        assert!(!c(od, min(30), Some(3600), true, true), "otvorený dialóg – čaká sa");
        // poistka 6 h
        assert!(!c(od, min(6 * 60) - 1, Some(0), false, true), "5 h 59 min 59 s, pracuje");
        assert!(c(od, min(6 * 60), Some(0), false, true), "6 h – aj keď pracuje");
        assert!(c(od, min(6 * 60), None, false, true), "6 h – aj bez údaja o nečinnosti");
        assert!(!c(od, min(6 * 60), Some(10), true, true), "6 h, dialóg a pracuje v ňom – čaká sa");
        assert!(c(od, min(6 * 60), Some(300), true, true), "6 h, dialóg opustený 5 min");
        // čas pripravenia v budúcnosti (zmena hodín) – nič
        assert!(!c(od, od - 100, Some(3600), false, true));
    }

    #[test]
    fn h25_dovod_a_cas_pripravenia() {
        assert_eq!(dovod_automatickej(Some(17 * 60 + 59)), "nečinnosť 17 min");
        assert!(dovod_automatickej(Some(10)).starts_with("poistka"));
        assert!(dovod_automatickej(None).starts_with("poistka"));
        let mut p = None;
        assert_eq!(zapamataj(&mut p, None, 5), None);
        assert_eq!(zapamataj(&mut p, Some("abc1234"), 10), Some(10), "prvý raz videná");
        assert_eq!(zapamataj(&mut p, Some("abc1234"), 70), Some(10), "tá istá – čas ostáva");
        assert_eq!(zapamataj(&mut p, Some("def5678"), 90), Some(90), "novšia verzia – nový čas");
        assert_eq!(zapamataj(&mut p, None, 100), None, "nainštalovaná alebo zmazaná");
        assert_eq!(zapamataj(&mut p, Some("def5678"), 120), Some(120));
    }

    /// H25: text v okne – najskôr / najneskôr (miestny čas SEČ), po poistke len bezpečná chvíľa.
    #[test]
    fn h25_text_planu() {
        // 5. 12. 2026 12:00 UTC = 13:00 SEČ
        let od = 1_796_472_000;
        assert_eq!(
            text_planu(od, od + 60),
            "Nainštaluje sa sama po 13:10, keď nebudete pracovať s počítačom (najneskôr o 19:00)."
        );
        assert_eq!(
            text_planu(od, od + 3600),
            "Nainštaluje sa sama, keď nebudete pracovať s počítačom (najneskôr o 19:00)."
        );
        assert!(text_planu(od, od + 6 * 3600).contains("v najbližšej chvíli"));
        // pripravená večer – najneskôr na druhý deň s dátumom
        let vecer = od + 9 * 3600;
        assert!(
            text_planu(vecer, vecer + 60).ends_with("(najneskôr o 6. 12. 04:00)."),
            "{}",
            text_planu(vecer, vecer + 60)
        );
    }

    #[test]
    fn h25_otvoreny_dialog() {
        assert!(!dialog_otvoreny());
        {
            let _d = OtvorenyDialog::novy();
            assert!(dialog_otvoreny());
        }
        assert!(!dialog_otvoreny());
    }

    #[test]
    fn bezpecna_chvila_len_bez_prenosu_a_po_tichu() {
        assert!(!bezpecna(true, 0, 1_000), "beží synchronizácia");
        assert!(!bezpecna(false, 990, 1_000), "krabička poslala správu pred 10 s");
        assert!(bezpecna(false, 969, 1_000));
        assert!(bezpecna(false, 0, 1_000), "žiadna správa od štartu");
    }
}

#[cfg(test)]
mod plna_karta_skusky {
    use super::*;

    fn balik(verzia: &str, mb: u64) -> Balik {
        Balik {
            druh: "klic".into(),
            arch: "aarch64".into(),
            verzia: verzia.into(),
            cas: 1,
            subory: vec![aktualizacia::Subor { cesta: "init".into(), velkost: mb << 20, odtlacok: [0; 32] }],
        }
    }

    /// A 3. 12. 2026 (03): plná karta → väčší balík sa neponúka; menší áno; iná verzia KLÍČA záznam zruší.
    #[test]
    fn plna_karta_neponuka_velky_balik() {
        let t = "aktualizácia 8568c8c zlyhala: zápis na kartu (usr/x): No space left on device (os error 28) (skúsi sa znova o 5 min)";
        assert_eq!(plna_karta(t), Some("8568c8c"));
        assert_eq!(plna_karta("aktualizácia 8568c8c zlyhala: sieť (os error 113)"), None);
        let p = Ponuky::novy(Path::new("/neexistuje"));
        let kto = "03 RPi 3 B+ kovový chladič (02-00-00-00-00-03)";
        p.plna_karta(kto, BezMiesta { zlyhana: "8568c8c".into(), velkost: None, verzia_krabicky: None });
        assert!(p.nezmesti_sa(kto, &balik("8568c8c", 37), "df634d8").is_some(), "tá istá verzia");
        assert!(p.nezmesti_sa(kto, &balik("aaaa111", 36), "df634d8").is_some(), "skoro rovnako veľká");
        assert!(p.nezmesti_sa(kto, &balik("bbbb222", 25), "df634d8").is_none(), "menší balík sa zmestí");
        assert!(p.nezmesti_sa("04 iná", &balik("8568c8c", 37), "df634d8").is_none(), "iná krabička");
        assert!(
            p.nezmesti_sa(kto, &balik("8568c8c", 37), "1111111").is_none(),
            "karta vymenená – iná verzia"
        );
        assert!(p.nezmesti_sa(kto, &balik("8568c8c", 37), "df634d8").is_none(), "záznam zrušený");
    }

    #[test]
    fn plna_karta_z_dennika() {
        let kto = "03 RPi 3 B+ kovový chladič (02-00-00-00-00-03)";
        let d = format!(
            "2026-12-03 20:31:00  {kto}: ponúkam aktualizáciu df634d8 → 8568c8c (36.8 MB, R264)\n\
             2026-12-03 21:02:07  {kto}: aktualizácia 8568c8c zlyhala: zápis na kartu (x): No space left on device (os error 28) (skúsi sa znova o 5 min)\n\
             2026-12-03 21:18:12  {kto}: hybrid – jadro: squashfs ✓\n"
        );
        let b = plna_karta_v_denniku(&d, kto).unwrap();
        assert_eq!(b.zlyhana, "8568c8c");
        assert_eq!(b.velkost, Some((36.8 * 1_048_576.0) as u64));
        let d2 = format!(
            "{d}2026-12-04 08:00:00  {kto}: aktualizácia 9999999 pripravená na karte – reštart hneď\n"
        );
        assert_eq!(plna_karta_v_denniku(&d2, kto), None);
        assert_eq!(plna_karta_v_denniku(&d, "05 RPi 400"), None);
        // po upratovaní karty: kontrola karty hlási viac miesta → balík sa zmestí
        let d3 = format!(
            "{d}2026-12-03 23:40:00  {kto}: kontrola karty – SD karta: 1. oddiel FAT32 ✓ · voľných 56 MB; 2. oddiel FAT32 ✓ · voľných 60687 MB\n"
        );
        let b = plna_karta_v_denniku(&d3, kto).unwrap();
        assert_eq!(b.velkost, Some(56 << 20));
        let p = Ponuky::novy(Path::new("/neexistuje"));
        p.plna_karta(kto, b);
        assert!(p.nezmesti_sa(kto, &balik("cccc333", 37), "df634d8").is_none(), "37 MB sa zmestí do 56 MB");
    }

    #[test]
    fn volne_miesto_z_kontroly_karty() {
        let t = "kontrola karty – SD karta: 1. oddiel FAT32 ✓ · voľných 37 MB; 2. oddiel FAT32 ✓ · voľných 60687 MB";
        assert_eq!(volne_z_kontroly(t), Some(37 << 20));
        let u = "kontrola karty – USB kľúč: 1. oddiel FAT32 ✓ · voľných 55 MB; 2. oddiel FAT32 ✓ · voľných 30477 MB";
        assert_eq!(volne_z_kontroly(u), Some(55 << 20));
        assert_eq!(volne_z_kontroly("kontrola karty – SD karta: 1. oddiel FAT32 ✗ (chyba)"), None);
        let p = Ponuky::novy(Path::new("/neexistuje"));
        let kto = "03";
        p.plna_karta(
            kto,
            BezMiesta { zlyhana: "8568c8c".into(), velkost: Some(37 << 20), verzia_krabicky: None },
        );
        assert!(p.nezmesti_sa(kto, &balik("dddd444", 37), "df634d8").is_some());
        p.volne_miesto(kto, 56 << 20);
        assert!(p.nezmesti_sa(kto, &balik("dddd444", 37), "df634d8").is_none());
        p.volne_miesto("iná", 1);
        assert!(p.nezmesti_sa("iná", &balik("dddd444", 37), "df634d8").is_none(), "bez záznamu nič");
    }
}

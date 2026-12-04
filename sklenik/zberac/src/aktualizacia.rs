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

use sklenik_korene::aktualizacia::{self, Balik, KUS_B, POPIS};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

/// Podpriečinok MERANIA s balíkmi.
pub const PRIECINOK: &str = "_aktualizacia";
/// A18 (4. 12. 2026): sklad skúšobných médií v `_aktualizacia` – súbory podľa odtlačku BLAKE3 (`media/<blake3>`).
/// Stiahne ich server z vydania `aktualizacia-klic` ([`crate::stahovanie::skontroluj_media`]); s PC sa neprenášajú.
pub const MEDIA: &str = "media";

/// Súbor mladší ako toto sa po overení nepamätá (kopírovanie balíka môže ešte bežať).
const CERSTVY: std::time::Duration = std::time::Duration::from_secs(10);

/// Cesta súboru → (čas zmeny, veľkosť, odtlačok obsahu).
type Odtlacky = HashMap<PathBuf, (SystemTime, u64, [u8; 32])>;

/// Balíky v priečinku `_aktualizacia`.
#[derive(Debug)]
pub struct Ponuky {
    koren: PathBuf,
    /// Prepočítané odtlačky súborov: cesta → (čas zmeny, veľkosť, odtlačok obsahu). Pamätá sa odtlačok, nie
    /// výsledok porovnania – nový popis sa tak porovná s tým istým súborom správne (chyba E 28. 11.: kontrola
    /// medzi zápisom nového programu a nového popisu si zapamätala „nesedí“ a nový popis už nič nezmenil).
    overene: Mutex<Odtlacky>,
    /// Komu už bola ktorá verzia ponúknutá (aby okno neopakovalo ten istý riadok).
    ponuknute: Mutex<HashSet<(String, String)>>,
    /// A 3. 12. 2026: krabičky, ktorým sa verzia nezmestila na kartu (starý KLÍČ po chybe nechal napoly zapísanú
    /// verziu a skúšal každých 5 min) – kto → [`BezMiesta`].
    bez_miesta: Mutex<HashMap<String, BezMiesta>>,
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

/// Hlásenie starého KLÍČA o plnej karte: „aktualizácia V zlyhala: … (os error 28) …“ → V.
pub fn plna_karta(text: &str) -> Option<&str> {
    let (v, zvysok) = text.strip_prefix("aktualizácia ")?.split_once(" zlyhala: ")?;
    (zvysok.contains("(os error 28)") && !v.is_empty() && !v.contains(' ')).then_some(v)
}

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

/// Hlásenie kontroly karty („kontrola karty – SD karta: 1. oddiel FAT32 ✓ · voľných 37 MB; 2. oddiel …“) → voľné
/// miesto 1. oddielu v bajtoch (tam sa ukladá aktualizácia).
pub fn volne_z_kontroly(text: &str) -> Option<u64> {
    let prvy = text.strip_prefix("kontrola karty – ")?.split_once("1. oddiel")?.1.split(';').next()?;
    let mb = prvy.split_once("voľných ")?.1.split_once(" MB")?.0.trim();
    mb.parse::<u64>().ok().map(|m| m << 20)
}

fn platny_kus(t: &str) -> bool {
    !t.is_empty() && t.len() <= 40 && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl Ponuky {
    pub fn novy(merania: &Path) -> Ponuky {
        Ponuky {
            koren: merania.join(PRIECINOK),
            overene: Mutex::new(HashMap::new()),
            ponuknute: Mutex::new(HashSet::new()),
            bez_miesta: Mutex::new(HashMap::new()),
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

    /// Balík `druh`-`arch`: `Ok(None)` – žiadny nie je; chyba – popis alebo súbory nesedia (neponúka sa).
    pub fn balik(&self, druh: &str, arch: &str) -> Result<Option<(Balik, PathBuf)>, String> {
        let Some(d) = self.priecinok(druh, arch) else { return Ok(None) };
        let Ok(text) = std::fs::read_to_string(d.join(POPIS)) else { return Ok(None) };
        let b = Balik::z_textu(&text).map_err(|e| format!("{druh}-{arch}\\{POPIS}: {e}"))?;
        if b.druh != druh || b.arch != arch {
            return Err(format!("{druh}-{arch}\\{POPIS}: balík je pre {}-{}", b.druh, b.arch));
        }
        for s in &b.subory {
            if !self.over(&Self::cesta_suboru(&d, &s.cesta), s) {
                return Err(format!("{druh}-{arch}: súbor {} chýba alebo nesedí s popisom", s.cesta));
            }
        }
        Ok(Some((b, d)))
    }

    /// Ponuka pre krabičku: verzia balíka, ak je novší ako to, čo krabička práve spúšťa.
    pub fn ponuka(&self, druh: &str, arch: &str, verzia: &str, cas: u64) -> Option<Balik> {
        match self.balik(druh, arch) {
            Ok(Some((b, _))) if b.novsi_ako(verzia, cas) => Some(b),
            _ => None,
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
        let s = b.subor(cesta).ok_or_else(|| format!("súbor {cesta} nie je v balíku"))?;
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

/// F3: ak je v `_aktualizacia\zberac-<systém>-<procesor>` novší zberač, vymení tento program a spustí nový
/// (s rovnakými argumentmi). Vráti popis, čo sa stalo (`None` – nič nové). Pri úspechu sa proces ukončí.
/// **Vo Windows len ohlási, že nová verzia je pripravená** (R269) – nainštaluje ju [`nainstaluj`] (R272).
pub fn vymen_sa(ponuky: &Ponuky, hlas: &dyn Fn(&str)) -> Option<String> {
    let arch = vlastna_arch();
    let b = match ponuky.balik("zberac", &arch) {
        Ok(Some((b, d))) => (b, d),
        Ok(None) => return None,
        Err(e) => return Some(format!("aktualizácia zberača: {e}")),
    };
    let (b, d) = b;
    if !b.novsi_ako(&vlastna_verzia(), vlastny_cas()) {
        return None;
    }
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
    // R269/R272: vo Windows sa zberač nevymieňa sám od seba – nainštaluje sa kliknutím v okne alebo pri ďalšom
    // spustení ([`nainstaluj`]); tu sa len ohlási
    if cfg!(windows) {
        return Some(format!(
            "aktualizácia zberača: nová verzia {} je pripravená – nainštaluje sa kliknutím v okne alebo pri \
             ďalšom spustení zberača",
            b.verzia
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
    obnov_pomocne_v(ponuky, &vlastna_arch(), &priecinok, vlastne.as_deref().unwrap_or(""))
}

/// Jadro [`obnov_pomocne`]: súbory balíka `zberac-<arch>` v koreni balíka (okrem zberača `vlastne`) skopíruje do
/// `ciel`, ak tam chýbajú alebo sa líšia od popisu. Bežiaci program sa len premenuje (Windows to dovolí).
pub fn obnov_pomocne_v(ponuky: &Ponuky, arch: &str, ciel: &Path, vlastne: &str) -> Vec<String> {
    let Ok(Some((b, d))) = ponuky.balik("zberac", arch) else { return Vec::new() };
    // balík starší ako bežiaci zberač pomocné programy nevracia späť (28. 11. 2026: zberač 95141f8 spustený ručne,
    // v _aktualizacia ostal balík 751d76f → sadic.exe sa vrátil na 751d76f)
    if b.cas < vlastny_cas() {
        return Vec::new();
    }
    let mut zmeny = Vec::new();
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
            std::fs::copy(Ponuky::cesta_suboru(&d, &s.cesta), &novy)?;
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
        assert!(p.ponuka("klic", "aarch64", "0000000", 50).is_some());
        assert!(p.ponuka("klic", "aarch64", "abc1234", 50).is_none(), "tá istá verzia");
        assert!(p.ponuka("klic", "aarch64", "0000000", 200).is_none(), "krabička má novšiu");
        assert!(p.ponuka("klic", "armv7", "0000000", 0).is_none(), "iný procesor");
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
        assert!(p.ponuka("klic", "aarch64", "0000000", 50).is_none());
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

/// Novší overený zberač pripravený na inštaláciu: (balík, nový program).
fn pripraveny(ponuky: &Ponuky) -> Option<(Balik, PathBuf)> {
    let (b, d) = ponuky.balik("zberac", &vlastna_arch()).ok()??;
    if !b.novsi_ako(&vlastna_verzia(), vlastny_cas()) {
        return None;
    }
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
    ziadaj_pri_starte();
}

/// Pri štarte zberača: pripravená verzia sa nainštaluje v najbližšej bezpečnej chvíli (bez kliknutia – nová
/// verzia sa potom spustí rovnako ako táto, napr. skrytá po prihlásení).
pub fn ziadaj_pri_starte() {
    ZIADOST.store(true, std::sync::atomic::Ordering::Relaxed);
    nastav_stav(Some("inštalácia novej verzie čaká na vhodnú chvíľu (keď neprebieha prenos)".into()));
}

/// Argumenty nového zberača: rovnaké ako tohto, po kliknutí v okne bez `--skryte` (používateľ chce okno vidieť).
fn argumenty_noveho(argumenty: impl Iterator<Item = String>, kliknute: bool) -> Vec<String> {
    argumenty.filter(|a| !(kliknute && a == "--skryte")).collect()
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
         copy /y \"{novy}\" \"{exe_meno}\" >nul || copy /y \"{stary}\" \"{exe_meno}\" >nul\r\n\
         start \"\" \"{exe_meno}\"{args}\r\n\
         (goto) 2>nul & del \"%~f0\"\r\n"
    )
}

/// Nainštaluje pripravenú verziu: overí program, napíše príkazový súbor výmeny, spustí ho a **ukončí tento
/// proces** (vráti sa len pri chybe). Vo Windows cez `cmd`; inde ako doteraz ([`vymen_sa`]).
pub fn nainstaluj(ponuky: &Ponuky, hlas: &dyn Fn(&str)) -> Result<(), String> {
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
    let argumenty =
        argumenty_noveho(std::env::args().skip(1), KLIKNUTE.load(std::sync::atomic::Ordering::Relaxed));
    let skript = priecinok.join(SKRIPT_VYMENY);
    std::fs::write(&skript, skript_vymeny(std::process::id(), &meno, &novy, &argumenty))
        .map_err(|e| format!("príkazový súbor výmeny sa nedá zapísať: {e}"))?;
    if let Some(dd) = novy.parent() {
        let _ = std::fs::write(dd.join(".nainstalovane"), format!("{}\n", b.verzia));
    }
    hlas(&format!(
        "zberač sa aktualizuje: {} → {} – zavrie sa a o pár sekúnd sa spustí nová verzia",
        vlastna_verzia(),
        b.verzia
    ));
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
            r#"copy /y "D:\M\_aktualizacia\zberac-windows-x86_64\orchidea-zberac.exe" "orchidea-zberac.exe" >nul || copy /y "orchidea-zberac.stary" "orchidea-zberac.exe""#
        ));
        assert!(t.contains("start \"\" \"orchidea-zberac.exe\" \"--priecinok\" \"D:\\M\"\r\n"));
        assert!(!t.contains("timeout"), "timeout bez konzoly nefunguje");
        assert!(t.lines().all(|r| !r.is_empty()));
    }

    #[test]
    fn po_kliknuti_nova_verzia_s_oknom() {
        let a = || ["--skryte".to_string(), "--priecinok".into(), "D:\\M".into()].into_iter();
        assert_eq!(argumenty_noveho(a(), false), vec!["--skryte", "--priecinok", "D:\\M"]);
        assert_eq!(argumenty_noveho(a(), true), vec!["--priecinok", "D:\\M"]);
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
        let kto = "03 RPi 3 B+ kovový chladič (b8-27-eb-a6-04-16)";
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
        let kto = "03 RPi 3 B+ kovový chladič (b8-27-eb-a6-04-16)";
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

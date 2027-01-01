//! **A272 krok 1 – obrazy kariet na PC** (vlastník 16. 12. 2026 07:54: „Začneme najprv 1“ – zberač na PC sťahuje
//! obrazy priamo z GitHubu; plán `claude/obrazy-ulozisko-plan.md`).
//!
//! CI zverejní obraz karty A (oficiálny: S3, bez S2, **bez osobných údajov** – stráž A272 v CI) ako vydanie:
//! skúšobný `obraz-skusobny` (posledný zelený beh, prepisuje sa) a stabilný `obraz-RRRR-MM-DD-<verzia>` (posledný je
//! „latest“). Každé vydanie má `popis-obrazu.txt` (druh, kanál, verzia, čas commitu, veľkosť a SHA-256 súboru) a
//! `sklenik-rpi.zip`. **Zberač sa GitHubu nepýta sám** (vlastník 16. 12. 08:00: „nemusí to skenovať každých 10 minút,
//! stačí, keď mu to povieš … a on si bude sledovať svoj txt súbor“): raz za minútu pozrie miestny súbor
//! `OBRAZY\POKYN.TXT` (bez siete). Riadok `stiahni=skusobny`, `stiahni=stabilny` (posledný stabilný) alebo
//! `stiahni=<značka vydania>` (napr. `obraz-2026-12-16-c2dd89c`) zapíše vlákno A (alebo vlastník). Zberač stiahne popis
//! a zip, **overí veľkosť a SHA-256** (vlastný kód `orchidea-kryptografia`), uloží ho a riadok prepíše na
//! `vybavene=… · čas · výsledok`:
//!
//! ```text
//! OBRAZY\                      (vedľa ZBER_MERANI)
//!   _CITAJ.TXT                 čo je kde a ako zapisovať
//!   NAJNOVSIE.TXT              najnovší skúšobný a stabilný obraz
//!   A-OFICIALNY-S3\SKUSOBNY\   sklenik-rpi.zip + popis.txt (prepisuje sa)
//!   A-OFICIALNY-S3\STABILNY\<RRRR-MM-DD HH-MM verzia>\   sklenik-rpi.zip + popis.txt (ukladajú sa všetky)
//! ```
//!
//! **H508 – podpis vydavateľa** ([`sklenik_korene::podpis_obrazu`]): vydanie má aj `popis-obrazu.podpis`, ktorý pridá
//! vlastník (`PODPISAT-DOMACE.bat`). Keď toto PC podpis už vyžaduje (ten istý stav ako pri aktualizáciách – [`crate::podpis`]),
//! obraz bez platného podpisu sa nestiahne ani neuloží; dovtedy sa uloží a dôvod je v denníku. Podpis sa ukladá vedľa popisu
//! ako `popis.podpis` a pred zápisom na kartu ho znova overí Zapisovač.
//!
//! Odosiela sa len požiadavka HTTP GET na verejné vydanie – žiadne údaje.
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use orchidea_kryptografia::dvojpodpis::VerejneKluce;
use sklenik_korene::podpis_balika::Stav;
use sklenik_korene::podpis_obrazu::{self, NA_PC, VO_VYDANI};
use sklenik_merania::obrazy::{
    DRUH_A, PopisObrazu, je_stabilny, meno_priecinka, najnovsi, priecinok_obrazov, rozober_popis,
};

/// Ako často zberač pozrie `POKYN.TXT` (len miestny súbor, bez siete).
pub const KAZDYCH: Duration = Duration::from_secs(60);
/// Súbor s pokynmi v `OBRAZY\`.
pub const POKYN: &str = "POKYN.TXT";
/// Najväčší zip obrazu (dnes ~150 MB).
const NAJVIAC_ZIP: usize = 512 * 1024 * 1024;
const NAJVIAC_POPIS: usize = 64 * 1024;
const REPOZITAR: &str = "https://github.com/tarzanislav/orchidea/releases";

/// Čo sa má stiahnuť (riadok `stiahni=…` v `POKYN.TXT`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Ciel {
    /// `obraz-skusobny` – posledný zelený beh
    Skusobny,
    /// posledný stabilný (vydanie „latest“)
    Stabilny,
    /// konkrétne vydanie `obraz-…`
    Znacka(String),
}

impl Ciel {
    fn z_textu(t: &str) -> Option<Ciel> {
        match t.trim() {
            "skusobny" | "skúšobný" | "obraz-skusobny" => Some(Ciel::Skusobny),
            "stabilny" | "stabilný" => Some(Ciel::Stabilny),
            z if z.starts_with("obraz-")
                && z.len() <= 64
                && z.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') =>
            {
                Some(Ciel::Znacka(z.to_string()))
            }
            _ => None,
        }
    }
    fn adresa(&self, subor: &str) -> String {
        match self {
            Ciel::Skusobny => format!("{REPOZITAR}/download/obraz-skusobny/{subor}"),
            Ciel::Stabilny => format!("{REPOZITAR}/latest/download/{subor}"),
            Ciel::Znacka(z) => format!("{REPOZITAR}/download/{z}/{subor}"),
        }
    }
}

/// Riadky `stiahni=…` z `POKYN.TXT` (neznáme sa vrátia ako chyba na prepis riadku).
pub fn pokyny(text: &str) -> Vec<(String, Option<Ciel>)> {
    text.lines()
        .filter_map(|r| r.trim_end_matches('\r').trim().strip_prefix("stiahni="))
        .map(|h| (h.trim().to_string(), Ciel::z_textu(h)))
        .collect()
}

fn meno_kanala(p: &PopisObrazu) -> &'static str {
    if je_stabilny(p) { "stabilný" } else { "skúšobný" }
}

fn priecinok(obrazy: &Path, p: &PopisObrazu) -> PathBuf {
    let a = obrazy.join(DRUH_A);
    if je_stabilny(p) { a.join("STABILNY").join(meno_priecinka(p)) } else { a.join("SKUSOBNY") }
}

/// SHA-256 ako malé hex (vlastný kód `orchidea-kryptografia`).
pub fn sha256_hex(d: &[u8]) -> String {
    use orchidea_kryptografia::Odtlacok;
    orchidea_kryptografia::sha2::Sha256::z(d).iter().map(|b| format!("{b:02x}")).collect()
}

/// Odkiaľ sa berú súbory – GitHub alebo skúšobný zdroj v testoch. `Ok(None)` = súbor/vydanie neexistuje (404).
pub trait ZdrojObrazov {
    fn stiahni(&mut self, adresa: &str, najviac: usize) -> Result<Option<Vec<u8>>, String>;
}

/// GitHub cez vlastné HTTPS (presmerovania na úložisko súborov).
#[derive(Default)]
pub struct GitHub(Option<orchidea_siet::x509::Overenie>);

impl ZdrojObrazov for GitHub {
    fn stiahni(&mut self, adresa: &str, najviac: usize) -> Result<Option<Vec<u8>>, String> {
        let o = self.0.get_or_insert_with(crate::stahovanie::overenie);
        let mut odp = orchidea_siet::http::stiahni_s(
            adresa,
            &[],
            &mut crate::stahovanie::preloz,
            crate::stahovanie::nastavenie(o, 4),
        )
        .map_err(|e| e.to_string())?;
        match odp.hlavicka.stav {
            200 => odp.telo.cele(najviac).map(Some).map_err(|e| format!("sťahovanie: {e}")),
            404 => Ok(None),
            s => Err(format!("GitHub odpovedal {s}")),
        }
    }
}

/// Stav medzi kolami (v pamäti zberača): čas poslednej zmeny `POKYN.TXT` – inak sa súbor nečíta znova.
#[derive(Default)]
pub struct StavObrazov {
    zmena: Option<std::time::SystemTime>,
}

fn rovnaky_obraz(ciel: &Path, p: &PopisObrazu) -> bool {
    let popis = fs::read_to_string(ciel.join("popis.txt")).ok().and_then(|t| rozober_popis(&t));
    let velkost = fs::metadata(ciel.join(&p.subor)).map(|m| m.len()).ok();
    popis.is_some_and(|q| q.verzia == p.verzia && q.sha256 == p.sha256) && velkost == Some(p.velkost)
}

/// Uloží podpis k obrazu v priečinku `ciel` (`None` = obraz ho nemá, starý zmizne).
fn uloz_podpis(ciel: &Path, podpis: Option<&[u8]>) -> Result<(), String> {
    let cesta = ciel.join(NA_PC[1]);
    match podpis {
        Some(p) if fs::read(&cesta).is_ok_and(|b| b == p) => Ok(()),
        Some(p) => fs::write(&cesta, p).map_err(|e| format!("{}: {e}", NA_PC[1])),
        None => {
            let _ = fs::remove_file(&cesta);
            Ok(())
        }
    }
}

/// Zápis obrazu: dočasný súbor → premenovanie (vo Windows najprv odstráni starý), potom podpis a `popis.txt`.
fn uloz(
    ciel: &Path,
    p: &PopisObrazu,
    zip: &[u8],
    (popis, podpis): (&str, Option<&[u8]>),
    teraz_s: u64,
) -> Result<(), String> {
    fs::create_dir_all(ciel).map_err(|e| format!("priečinok {}: {e}", ciel.display()))?;
    let docasny = ciel.join(format!(".stahuje-{}", p.subor));
    fs::write(&docasny, zip).map_err(|e| format!("zápis: {e}"))?;
    let konecny = ciel.join(&p.subor);
    let _ = fs::remove_file(ciel.join("popis.txt"));
    let _ = fs::remove_file(&konecny);
    fs::rename(&docasny, &konecny).map_err(|e| format!("premenovanie: {e}"))?;
    uloz_podpis(ciel, podpis)?;
    let c = crate::prehlad::miestny(teraz_s);
    let text =
        format!("{}\nstiahnute={:04}-{:02}-{:02} {:02}:{:02}\n", popis.trim_end(), c.0, c.1, c.2, c.3, c.4);
    fs::write(ciel.join("popis.txt"), text).map_err(|e| format!("popis.txt: {e}"))
}

/// `NAJNOVSIE.TXT` a `_CITAJ.TXT` v `OBRAZY\`.
pub fn zapis_prehlad(obrazy: &Path) {
    let mut t = String::from(
        "Najnovšie obrazy karty ORCHIDEA OS (zapisuje zberač meraní – nemeniť ručne)\r\n\
         Zapisovač (sadic.exe): Vybrať → súbor sklenik-rpi.zip z riadku nižšie.\r\n\
         Nový obraz: do POKYN.TXT riadok stiahni=skusobny alebo stiahni=stabilny (zapisuje aj vlákno A).\r\n\r\n",
    );
    for (stabilny, meno) in [(true, "stabilný"), (false, "skúšobný")] {
        match najnovsi(obrazy, stabilny) {
            Some((d, p)) => {
                let c = crate::prehlad::miestny(p.cas_s);
                let rel = d.strip_prefix(obrazy).unwrap_or(&d).display().to_string();
                t.push_str(&format!(
                    "{DRUH_A} {meno}: {}. {}. {} {:02}:{:02} · verzia {}{} → OBRAZY\\{}\\{}\r\n",
                    c.2,
                    c.1,
                    c.0,
                    c.3,
                    c.4,
                    p.verzia,
                    p.overene.as_deref().map(|o| format!(" · overené: {o}")).unwrap_or_default(),
                    rel.replace('/', "\\"),
                    p.subor
                ));
            }
            None => t.push_str(&format!("{DRUH_A} {meno}: zatiaľ nie je\r\n")),
        }
    }
    t.push_str("\r\nB-SUKROMNY-S3-S2 (S3 + S2): pripravuje sa (krok 2).\r\n");
    let _ = fs::create_dir_all(obrazy);
    let _ = fs::write(obrazy.join("NAJNOVSIE.TXT"), t);
    let citaj = obrazy.join("_CITAJ.TXT");
    if !citaj.exists() {
        let _ = fs::write(
            citaj,
            "OBRAZY – obrazy kariet ORCHIDEA OS na zápis Zapisovačom (sadic.exe)\r\n\r\n\
             A-OFICIALNY-S3\\SKUSOBNY\\  – posledný úspešne zostavený obraz (prepisuje sa; na skúšky)\r\n\
             A-OFICIALNY-S3\\STABILNY\\  – obrazy overené na krabičkách (ukladajú sa všetky)\r\n\
             B-SUKROMNY-S3-S2\\         – súkromný obraz so S2 (pripravuje sa)\r\n\r\n\
             V obrazoch nie sú osobné údaje (API kľúče, Wi-Fi, prihlásenia) – na kartu ich dá Zapisovač\r\n\
             („Nastavenie krabičky“, „Zachovať nastavenia“).\r\n\
             popis.txt: verzia, čas, veľkosť a odtlačok SHA-256 (overený pri stiahnutí).\r\n\
             popis.podpis: podpis vydavateľa – Zapisovač ho overí pred zápisom.\r\n\
             NAJNOVSIE.TXT: kde je najnovší obraz.\r\n",
        );
    }
}

/// Podpis obrazov na tomto PC: kľúče vydavateľa a priečinok so stavom (`_aktualizacia`).
#[derive(Debug, Clone, Copy)]
pub struct Podpisy<'a> {
    pub kluce: &'a VerejneKluce<'a>,
    pub akt: &'a Path,
}

/// Druh obrazu v [`Stav`] (spolu s kanálom) – najvyšší prijatý čas.
const DRUH_V_STAVE: &str = "obraz";

/// Posúdi podpis obrazu `p` z vydania `ciel`. `Ok(None)` = platí; `Ok(Some(dôvod))` = neplatí alebo chýba a toto PC ho ešte
/// nevyžaduje; chyba = obraz sa neprijme.
fn posud_podpis(
    ciel: &Ciel,
    p: &PopisObrazu,
    popis: &str,
    podpis: Option<&[u8]>,
    podpisy: &Podpisy<'_>,
) -> Result<Option<String>, String> {
    let stav = Stav::citaj(podpisy.akt);
    let overeny = podpis.ok_or_else(|| podpis_obrazu::CHYBA_BEZ_PODPISU.to_string()).and_then(|podpis| {
        podpis_obrazu::over(popis.as_bytes(), podpis, podpisy.kluce)?;
        // podpísaný obraz, ale iný, než sa žiadalo
        let sedi = match ciel {
            Ciel::Znacka(z) => z.ends_with(&format!("-{}", p.verzia)),
            Ciel::Skusobny | Ciel::Stabilny => p.cas_s >= stav.najvyssi(DRUH_V_STAVE, &p.kanal),
        };
        if sedi { Ok(()) } else { Err(format!("verzia {} je iná alebo staršia, než sa čaká", p.verzia)) }
    });
    match overeny {
        Ok(()) => Ok(None),
        Err(e) if stav.povinny => Err(format!("{e} – neuložené")),
        Err(e) => Ok(Some(e)),
    }
}

/// Stiahne a uloží jeden obraz podľa pokynu. Vráti text výsledku (aj do denníka).
fn vybav(
    obrazy: &Path,
    ciel: &Ciel,
    zdroj: &mut dyn ZdrojObrazov,
    teraz_s: u64,
    podpisy: &Podpisy<'_>,
) -> Result<String, String> {
    let popis = zdroj
        .stiahni(&ciel.adresa(VO_VYDANI[0]), NAJVIAC_POPIS)?
        .ok_or_else(|| "vydanie (popis-obrazu.txt) na GitHube nie je".to_string())?;
    let popis = String::from_utf8_lossy(&popis).into_owned();
    let p = rozober_popis(&popis)
        .filter(|p| p.druh == DRUH_A)
        .ok_or_else(|| "popis-obrazu.txt nie je obraz druhu A-OFICIALNY-S3".to_string())?;
    if je_stabilny(&p) == (*ciel == Ciel::Skusobny) {
        return Err(format!("vydanie nesie {} obraz – neuložené", meno_kanala(&p)));
    }
    let podpis = zdroj.stiahni(&ciel.adresa(VO_VYDANI[1]), NAJVIAC_POPIS)?;
    let bez_podpisu = posud_podpis(ciel, &p, &popis, podpis.as_deref(), podpisy)?;
    let podpis = podpis.filter(|_| bez_podpisu.is_none());
    let o_podpise = bez_podpisu
        .as_ref()
        .map_or("podpis vydavateľa ✓".to_string(), |e| format!("{e} (H508, zatiaľ nie je povinný)"));
    let prijmi = || {
        if podpis.is_some() {
            crate::podpis::prijmi_cas(podpisy.akt, DRUH_V_STAVE, &p.kanal, p.cas_s);
        }
    };
    let ciel_dir = priecinok(obrazy, &p);
    let rel = ciel_dir.strip_prefix(obrazy.parent().unwrap_or(obrazy)).unwrap_or(&ciel_dir);
    let rel = rel.display().to_string().replace('/', "\\");
    if rovnaky_obraz(&ciel_dir, &p) {
        // obraz stiahnutý pred podpisom: podpis sa len doplní (súbor overí Zapisovač pri zápise)
        if let Some(d) = &podpis {
            uloz_podpis(&ciel_dir, Some(d))?;
        }
        prijmi();
        return Ok(format!("{} obraz {} už je · {o_podpise} → {rel}", meno_kanala(&p), meno_priecinka(&p)));
    }
    let zip = zdroj
        .stiahni(&ciel.adresa(&p.subor), NAJVIAC_ZIP)?
        .ok_or_else(|| format!("{} vo vydaní chýba", p.subor))?;
    if zip.len() as u64 != p.velkost {
        return Err(format!("veľkosť {} B, popis {} B – neuložené", zip.len(), p.velkost));
    }
    let sha = sha256_hex(&zip);
    if sha != p.sha256 {
        return Err(format!("odtlačok SHA-256 nesedí ({}… ≠ {}…) – neuložené", &sha[..12], &p.sha256[..12]));
    }
    uloz(&ciel_dir, &p, &zip, (&popis, podpis.as_deref()), teraz_s)?;
    prijmi();
    Ok(format!(
        "{} obraz {} stiahnutý a overený (SHA-256, {} MB) · {o_podpise} → {rel}",
        meno_kanala(&p),
        meno_priecinka(&p),
        zip.len() >> 20
    ))
}

/// Jedno kolo: ak sa `POKYN.TXT` zmenil, vybaví riadky `stiahni=…` a prepíše ich na `vybavene=…`. Bez pokynu sa
/// na sieť nesiaha. Vráti riadky do denníka.
pub fn kolo(
    obrazy: &Path,
    zdroj: &mut dyn ZdrojObrazov,
    stav: &mut StavObrazov,
    teraz_s: u64,
    podpisy: &Podpisy<'_>,
) -> Vec<String> {
    let cesta = obrazy.join(POKYN);
    let zmena = fs::metadata(&cesta).and_then(|m| m.modified()).ok();
    if zmena.is_none() || zmena == stav.zmena {
        if !obrazy.join("NAJNOVSIE.TXT").exists() && obrazy.is_dir() {
            zapis_prehlad(obrazy);
        }
        return Vec::new();
    }
    let Ok(text) = fs::read_to_string(&cesta) else { return Vec::new() };
    let mut riadky = Vec::new();
    let mut novy = String::new();
    let mut vybavene = false;
    for r in text.lines() {
        let r = r.trim_end_matches('\r');
        let Some((hodnota, ciel)) = pokyny(r).into_iter().next() else {
            novy.push_str(r);
            novy.push_str("\r\n");
            continue;
        };
        let vysledok = match &ciel {
            Some(c) => vybav(obrazy, c, zdroj, teraz_s, podpisy),
            None => Err("neznámy pokyn – skusobny, stabilny alebo obraz-RRRR-MM-DD-verzia".to_string()),
        };
        let c = crate::prehlad::miestny(teraz_s);
        let kedy = format!("{:04}-{:02}-{:02} {:02}:{:02}", c.0, c.1, c.2, c.3, c.4);
        let text = match &vysledok {
            Ok(t) => t.clone(),
            Err(e) => format!("chyba: {e}"),
        };
        riadky.push(format!("OBRAZY ({hodnota}): {text}"));
        novy.push_str(&format!("vybavene={hodnota} · {kedy} · {text}\r\n"));
        vybavene = true;
    }
    if vybavene {
        let _ = fs::write(&cesta, novy);
        zapis_prehlad(obrazy);
    }
    stav.zmena = fs::metadata(&cesta).and_then(|m| m.modified()).ok();
    riadky
}

/// Vlákno: raz za [`KAZDYCH`] pozrie `OBRAZY\POKYN.TXT` (miestny súbor); sieť len pri pokyne.
pub fn spusti(merania: PathBuf, hlas: std::sync::Arc<dyn Fn(&str) + Send + Sync>) {
    let _ = std::thread::Builder::new().name("obrazy".into()).spawn(move || {
        let obrazy = priecinok_obrazov(&merania);
        let _ = fs::create_dir_all(&obrazy);
        let mut stav = StavObrazov::default();
        let akt = merania.join(crate::aktualizacia::PRIECINOK);
        let podpisy = Podpisy { kluce: sklenik_korene::kanal::VEREJNY_KLUC, akt: &akt };
        loop {
            for r in kolo(&obrazy, &mut GitHub::default(), &mut stav, crate::unix_s(), &podpisy) {
                hlas(&r);
            }
            std::thread::sleep(KAZDYCH);
        }
    });
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::collections::HashMap;

    struct Falosny {
        subory: HashMap<String, Vec<u8>>,
        ziadosti: Vec<String>,
    }

    impl ZdrojObrazov for Falosny {
        fn stiahni(&mut self, adresa: &str, _: usize) -> Result<Option<Vec<u8>>, String> {
            self.ziadosti.push(adresa.to_string());
            Ok(self.subory.get(adresa).cloned())
        }
    }

    fn popis(verzia: &str, kanal: &str, zip: &[u8], cas: &str) -> String {
        format!(
            "druh=A-OFICIALNY-S3\nkanal={kanal}\nverzia={verzia}\ncommit={verzia}000\ncas_commitu={cas}\n\
             beh=https://example.invalid/1\nsubor=sklenik-rpi.zip {} sha256:{}\nobraz=obraz/sklenik-rpi.img 9 sha256:{}\n",
            zip.len(),
            sha256_hex(zip),
            "0".repeat(64)
        )
    }

    const AKT: &str = "ZBER_MERANI/_aktualizacia";

    fn podpisy(akt: &Path) -> Podpisy<'_> {
        Podpisy { kluce: &orchidea_kryptografia::dvojpodpis::SKUSOBNE_KLUCE, akt }
    }

    fn podpis(popis: &str) -> Vec<u8> {
        use orchidea_kryptografia::dvojpodpis::{SKUSOBNE_SEMENO, TajneKluce};
        let t = podpis_obrazu::podpisany_text(popis).unwrap();
        let k = TajneKluce::z_nahody(&SKUSOBNE_SEMENO);
        k.podpis(podpis_obrazu::KONTEXT, t.as_bytes(), &[0; 16]).unwrap().into_bytes()
    }

    /// Pred prvým platným podpisom ako doteraz, s dôvodom; podpis sa doplní k uloženému obrazu a odvtedy je povinný:
    /// nepodpísaný, zle podpísaný, starší, zmenený a podvrhnutý pod cudziu značku sa neuloží a ostane terajší.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI v CI nemá dočasný priečinok (temp_dir)")]
    fn h508_obraz_len_s_podpisom() {
        let d = docasny("podpis");
        let (obrazy, akt) = (d.join("OBRAZY"), d.join(AKT));
        let mut z = Falosny { subory: HashMap::new(), ziadosti: Vec::new() };
        let mut stav = StavObrazov::default();
        let mut cas = 1_000_000;
        let mut daj = |c: &Ciel, t: &str, zip: &[u8], p: Option<Vec<u8>>| {
            z.ziadosti.clear();
            z.subory.clear();
            z.subory.insert(c.adresa("popis-obrazu.txt"), t.as_bytes().to_vec());
            z.subory.insert(c.adresa("sklenik-rpi.zip"), zip.to_vec());
            p.map(|p| z.subory.insert(c.adresa("popis-obrazu.podpis"), p));
            let pokyn_t = match c {
                Ciel::Skusobny => "skusobny".to_string(),
                Ciel::Stabilny => "stabilny".to_string(),
                Ciel::Znacka(z) => z.clone(),
            };
            pokyn(&obrazy, &format!("stiahni={pokyn_t}\r\n"));
            cas += 60;
            // čas zmeny pokynu musí byť v každom kole iný
            stav = StavObrazov::default();
            let r = kolo(&obrazy, &mut z, &mut stav, cas, &podpisy(&akt));
            (r.join("|"), z.ziadosti.iter().any(|a| a.ends_with(".zip")))
        };
        let sk = obrazy.join("A-OFICIALNY-S3/SKUSOBNY");
        let ulozeny = || fs::read(sk.join("sklenik-rpi.zip")).unwrap();
        let s = Ciel::Skusobny;
        let (a, b): (&[u8], &[u8]) = (b"PK prvy", b"PK druhy");
        let ta = popis("aaa1111", "skusobny", a, "2026-12-16T06:00:00Z");
        let tb = popis("bbb2222", "skusobny", b, "2026-12-17T06:00:00Z");
        // nezapnuté: nepodpísaný sa uloží s dôvodom
        let (r, _) = daj(&s, &ta, a, None);
        assert!(r.contains("stiahnutý a overený") && r.contains("nie je povinný"), "{r}");
        assert!(!sk.join("popis.podpis").exists() && !Stav::citaj(&akt).povinny);
        // podpis k tomu istému obrazu: bez sťahovania zipu
        let (r, zip) = daj(&s, &ta, a, Some(podpis(&ta)));
        assert!(r.contains("už je") && r.contains("podpis vydavateľa ✓") && !zip, "{r}");
        assert!(sk.join("popis.podpis").exists() && Stav::citaj(&akt).povinny);
        // povinný: nič z tohto sa neuloží a zip sa nesťahuje
        let stary = popis("ccc3333", "skusobny", b, "2026-12-15T06:00:00Z");
        for (meno, t, p, cast) in [
            ("bez podpisu", &tb, None, "nemá podpis"),
            ("podpis iného obrazu", &tb, Some(podpis(&ta)), "neplatí"),
            ("nie je podpis", &tb, Some(b"<html>".to_vec()), "neplatí"),
            ("starší", &stary, Some(podpis(&stary)), "staršia"),
            ("iný kanál", &tb.replace("kanal=skusobny", "kanal=stabilny"), Some(podpis(&tb)), "stabilný"),
        ] {
            let (r, zip) = daj(&s, t, b, p);
            assert!(r.contains("chyba: ") && r.contains(cast) && !zip, "{meno}: {r}");
            assert!(ulozeny() == a && sk.join("popis.podpis").exists(), "{meno}");
        }
        // zmenený zip (rovnaká dĺžka)
        let (r, _) = daj(&s, &tb, b"PK druhx", Some(podpis(&tb)));
        assert!(r.contains("SHA-256 nesedí") && ulozeny() == a, "{r}");
        // podpísaný nový
        let (r, _) = daj(&s, &tb, b, Some(podpis(&tb)));
        assert!(r.contains("stiahnutý a overený") && r.contains("✓") && ulozeny() == b, "{r}");
        // stabilné vydanie: ten istý podpis, pridaný riadok overene=; pod značkou inej verzie nie
        let st = tb.replace("kanal=skusobny", "kanal=stabilny") + "overene=02\n";
        let (r, _) = daj(&Ciel::Znacka("obraz-2026-12-18-ddd4444".into()), &st, b, Some(podpis(&tb)));
        assert!(r.contains("iná alebo staršia"), "{r}");
        let (r, _) = daj(&Ciel::Znacka("obraz-2026-12-17-bbb2222".into()), &st, b, Some(podpis(&tb)));
        assert!(r.contains("stabilný obraz") && r.contains("✓"), "{r}");
        let _ = fs::remove_dir_all(&d);
    }

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("obrazy-{meno}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("ZBER_MERANI")).unwrap();
        fs::create_dir_all(d.join("OBRAZY")).unwrap();
        d
    }

    fn pokyn(obrazy: &Path, text: &str) {
        fs::write(obrazy.join(POKYN), text).unwrap();
        // čas zmeny musí byť iný ako pri predošlom zápise (rozlíšenie súborového systému)
        let t = std::time::SystemTime::now()
            + Duration::from_secs(1 + fs::read_dir(obrazy).unwrap().count() as u64);
        let f = fs::File::options().write(true).open(obrazy.join(POKYN)).unwrap();
        f.set_modified(t).unwrap();
    }

    #[test]
    fn a272_rozbor_popisu_a_pokynov() {
        let t = popis("c2dd89c", "skusobny", b"abc", "2026-12-16T06:25:13Z");
        let p = rozober_popis(&t).unwrap();
        assert_eq!(p.verzia, "c2dd89c");
        assert_eq!(p.velkost, 3);
        assert_eq!(p.sha256, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(meno_priecinka(&p), "2026-12-16 07-25 c2dd89c", "miestny čas (SEČ)");
        let leto = rozober_popis(&popis("abc1234", "stabilny", b"x", "2026-07-01T10:00:00Z")).unwrap();
        assert_eq!(meno_priecinka(&leto), "2026-07-01 12-00 abc1234", "SELČ");
        assert!(rozober_popis("verzia=zlé\n").is_none());
        assert!(rozober_popis(&t.replace("sklenik-rpi.zip", "..\\x.zip")).is_none(), "cesta v mene súboru");
        assert_eq!(priecinok_obrazov(Path::new("E:/RPI/ZBER_MERANI")), Path::new("E:/RPI/OBRAZY"));
        let p = pokyny(
            "# poznámka\r\nstiahni=skusobny\r\nstiahni=obraz-2026-12-16-c2dd89c\nstiahni=../zle\nvybavene=x",
        );
        assert_eq!(p.len(), 3);
        assert_eq!(p[0].1, Some(Ciel::Skusobny));
        assert_eq!(p[1].1, Some(Ciel::Znacka("obraz-2026-12-16-c2dd89c".into())));
        assert_eq!(p[2].1, None);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI v CI nemá dočasný priečinok (temp_dir)")]
    fn a272_bez_pokynu_ziadna_siet_s_pokynom_stiahne_a_prepise() {
        let d = docasny("pokyn");
        let obrazy = d.join("OBRAZY");
        let zip = b"PK obraz karty".to_vec();
        let mut z = Falosny { subory: HashMap::new(), ziadosti: Vec::new() };
        z.subory.insert(
            Ciel::Skusobny.adresa("popis-obrazu.txt"),
            popis("c2dd89c", "skusobny", &zip, "2026-12-16T06:25:13Z").into_bytes(),
        );
        z.subory.insert(Ciel::Skusobny.adresa("sklenik-rpi.zip"), zip.clone());
        let mut stav = StavObrazov::default();
        assert!(kolo(&obrazy, &mut z, &mut stav, 1_000_000, &podpisy(&d.join(AKT))).is_empty());
        assert!(z.ziadosti.is_empty(), "bez POKYN.TXT žiadna sieť");
        assert!(obrazy.join("NAJNOVSIE.TXT").is_file() && obrazy.join("_CITAJ.TXT").is_file());
        pokyn(&obrazy, "# vlákno A\r\nstiahni=skusobny\r\n");
        let r = kolo(&obrazy, &mut z, &mut stav, 1_000_060, &podpisy(&d.join(AKT)));
        assert_eq!(r.len(), 1, "{r:?}");
        assert!(r[0].contains("skúšobný obraz 2026-12-16 07-25 c2dd89c stiahnutý a overený"), "{r:?}");
        assert_eq!(fs::read(obrazy.join("A-OFICIALNY-S3/SKUSOBNY/sklenik-rpi.zip")).unwrap(), zip);
        let p = fs::read_to_string(obrazy.join(POKYN)).unwrap();
        assert!(p.starts_with("# vlákno A\r\nvybavene=skusobny · "), "{p}");
        assert!(!p.contains("stiahni="), "{p}");
        let n = fs::read_to_string(obrazy.join("NAJNOVSIE.TXT")).unwrap();
        assert!(n.contains("skúšobný: 16. 12. 2026 07:25 · verzia c2dd89c"), "{n}");
        // ďalšie kolá bez zmeny súboru – nič
        z.ziadosti.clear();
        assert!(kolo(&obrazy, &mut z, &mut stav, 1_000_120, &podpisy(&d.join(AKT))).is_empty());
        assert!(z.ziadosti.is_empty());
        // ten istý obraz znova – len popis, zip nie
        pokyn(&obrazy, "stiahni=skusobny\r\n");
        let r = kolo(&obrazy, &mut z, &mut stav, 1_000_180, &podpisy(&d.join(AKT)));
        assert!(r[0].contains("už je"), "{r:?}");
        assert!(!z.ziadosti.iter().any(|a| a.ends_with(".zip")), "{:?}", z.ziadosti);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI v CI nemá dočasný priečinok (temp_dir)")]
    fn a272_stabilny_do_vlastneho_priecinka_a_zly_odtlacok() {
        let d = docasny("stabilny");
        let obrazy = d.join("OBRAZY");
        let zip = b"PK stabilny".to_vec();
        let znacka = Ciel::Znacka("obraz-2026-12-16-c2dd89c".into());
        let mut z = Falosny { subory: HashMap::new(), ziadosti: Vec::new() };
        let mut t = popis("c2dd89c", "stabilny", &zip, "2026-12-16T06:25:13Z");
        t.push_str("overene=02 X96 Max Plus, 06 RPi 5\n");
        z.subory.insert(znacka.adresa("popis-obrazu.txt"), t.into_bytes());
        z.subory.insert(znacka.adresa("sklenik-rpi.zip"), b"PK pokazeny!".to_vec());
        let mut stav = StavObrazov::default();
        pokyn(&obrazy, "stiahni=obraz-2026-12-16-c2dd89c\r\nstiahni=nieco\r\n");
        let r = kolo(&obrazy, &mut z, &mut stav, 1_000_000, &podpisy(&d.join(AKT)));
        assert!(r[0].contains("chyba: veľkosť"), "{r:?}");
        assert!(r[1].contains("neznámy pokyn"), "{r:?}");
        assert!(!obrazy.join("A-OFICIALNY-S3/STABILNY").exists(), "pokazený súbor sa neuloží");
        z.subory.insert(znacka.adresa("sklenik-rpi.zip"), zip.clone());
        pokyn(&obrazy, "stiahni=obraz-2026-12-16-c2dd89c\r\n");
        let r = kolo(&obrazy, &mut z, &mut stav, 1_000_600, &podpisy(&d.join(AKT)));
        assert!(r[0].contains("stabilný obraz 2026-12-16 07-25 c2dd89c stiahnutý"), "{r:?}");
        let ciel = obrazy.join("A-OFICIALNY-S3/STABILNY/2026-12-16 07-25 c2dd89c");
        assert_eq!(fs::read(ciel.join("sklenik-rpi.zip")).unwrap(), zip);
        assert!(fs::read_to_string(ciel.join("popis.txt")).unwrap().contains("stiahnute="));
        let n = fs::read_to_string(obrazy.join("NAJNOVSIE.TXT")).unwrap();
        assert!(
            n.contains("stabilný: 16. 12. 2026 07:25 · verzia c2dd89c · overené: 02 X96 Max Plus, 06 RPi 5"),
            "{n}"
        );
        assert!(
            !fs::read_dir(&ciel).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with('.'))
        );
        let _ = fs::remove_dir_all(&d);
    }
}

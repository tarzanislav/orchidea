//! **A272 krok 1 – obrazy kariet na PC** (vlastník 16. 12. 2026 07:54: „Začneme najprv 1“ – zberač na PC sťahuje
//! obrazy priamo z GitHubu; plán `claude/obrazy-ulozisko-plan.md`).
//!
//! CI zverejní obraz karty A (oficiálny: S3, bez S2, **bez osobných údajov** – stráž A272 v CI) ako vydanie:
//! skúšobný `obraz-skusobny` (posledný zelený beh, prepisuje sa) a stabilný `obraz-RRRR-MM-DD-<verzia>` (posledný je
//! „latest“). Každé vydanie má `popis-obrazu.txt` (druh, kanál, verzia, čas commitu, veľkosť a SHA-256 súboru) a
//! `sklenik-rpi.zip`. Zberač na PC (len Windows – server 07 má málo miesta) každých [`KAZDYCH`] stiahne malý popis;
//! keď je verzia nová, stiahne zip, **overí veľkosť a SHA-256** (vlastný kód `orchidea-kryptografia`) a uloží ho:
//!
//! ```text
//! OBRAZY\                      (vedľa ZBER_MERANI)
//!   _CITAJ.TXT                 čo je kde a ako zapisovať
//!   NAJNOVSIE.TXT              najnovší skúšobný a stabilný obraz
//!   A-OFICIALNY-S3\SKUSOBNY\   sklenik-rpi.zip + popis.txt (prepisuje sa)
//!   A-OFICIALNY-S3\STABILNY\<RRRR-MM-DD HH-MM verzia>\   sklenik-rpi.zip + popis.txt (ukladajú sa všetky)
//! ```
//!
//! Odosiela sa len požiadavka HTTP GET na verejné vydanie – žiadne údaje. Skúšobný obraz sa sťahuje najviac raz za
//! [`SKUSOBNY_NAJSKOR_PO`] (pri každom pushi by to bolo ~150 MB), stabilný vždy.
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Ako často sa zberač pýta na popis obrazu (jedna malá požiadavka na kanál).
pub const KAZDYCH: Duration = Duration::from_secs(10 * 60);
/// Skúšobný obraz najviac raz za 2 h (stabilný bez obmedzenia).
pub const SKUSOBNY_NAJSKOR_PO: u64 = 2 * 3600;
/// Najväčší zip obrazu (dnes ~150 MB).
const NAJVIAC_ZIP: usize = 512 * 1024 * 1024;
const NAJVIAC_POPIS: usize = 64 * 1024;
const REPOZITAR: &str = "https://github.com/tarzanislav/orchidea/releases";
/// Priečinok obrazov druhu A (oficiálny, S3 bez S2).
pub const DRUH_A: &str = "A-OFICIALNY-S3";

/// Kanál vydania obrazu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kanal {
    Skusobny,
    Stabilny,
}

impl Kanal {
    fn adresa(self, subor: &str) -> String {
        match self {
            Kanal::Skusobny => format!("{REPOZITAR}/download/obraz-skusobny/{subor}"),
            Kanal::Stabilny => format!("{REPOZITAR}/latest/download/{subor}"),
        }
    }
    fn meno(self) -> &'static str {
        match self {
            Kanal::Skusobny => "skúšobný",
            Kanal::Stabilny => "stabilný",
        }
    }
}

/// `popis-obrazu.txt` z vydania (riadky `kľúč=hodnota`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PopisObrazu {
    pub druh: String,
    pub kanal: String,
    pub verzia: String,
    /// čas commitu (sekundy od 1970, UTC)
    pub cas_s: u64,
    pub subor: String,
    pub velkost: u64,
    /// SHA-256 súboru (malé hex)
    pub sha256: String,
    pub overene: Option<String>,
}

/// ISO 8601 `RRRR-MM-DDTHH:MM:SSZ` (aj s `+00:00`) → sekundy od 1970.
pub fn iso_na_s(t: &str) -> Option<u64> {
    let b = t.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b' ') {
        return None;
    }
    let c = |a: usize, z: usize| t.get(a..z)?.parse::<u32>().ok();
    let (r, m, d, h, mi, s) = (c(0, 4)?, c(5, 7)?, c(8, 10)?, c(11, 13)?, c(14, 16)?, c(17, 19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let dni = crate::dni_od_1970(r as i32, m, d);
    u64::try_from(dni * 86_400 + i64::from(h * 3600 + mi * 60 + s)).ok()
}

/// Rozbor `popis-obrazu.txt`; `None`, keď chýba verzia, čas alebo riadok `subor=`.
pub fn rozober_popis(t: &str) -> Option<PopisObrazu> {
    let pole = |k: &str| {
        t.lines()
            .find_map(|r| r.trim_end_matches('\r').strip_prefix(k)?.strip_prefix('=').map(str::to_string))
    };
    let verzia = pole("verzia").filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_hexdigit()))?;
    let cas_s = iso_na_s(&pole("cas_commitu")?)?;
    let subor = pole("subor")?;
    let mut casti = subor.split_whitespace();
    let (meno, velkost, sha) =
        (casti.next()?, casti.next()?.parse().ok()?, casti.next()?.strip_prefix("sha256:")?);
    if meno.contains(['/', '\\']) || sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(PopisObrazu {
        druh: pole("druh").unwrap_or_default(),
        kanal: pole("kanal").unwrap_or_default(),
        verzia,
        cas_s,
        subor: meno.to_string(),
        velkost,
        sha256: sha.to_ascii_lowercase(),
        overene: pole("overene"),
    })
}

/// Meno priečinka obrazu: `RRRR-MM-DD HH-MM verzia` (miestny čas commitu).
pub fn meno_priecinka(p: &PopisObrazu) -> String {
    let c = crate::prehlad::miestny(p.cas_s);
    format!("{:04}-{:02}-{:02} {:02}-{:02} {}", c.0, c.1, c.2, c.3, c.4, p.verzia)
}

fn priecinok(obrazy: &Path, k: Kanal, p: &PopisObrazu) -> PathBuf {
    let a = obrazy.join(DRUH_A);
    match k {
        Kanal::Skusobny => a.join("SKUSOBNY"),
        Kanal::Stabilny => a.join("STABILNY").join(meno_priecinka(p)),
    }
}

/// Priečinok obrazov vedľa priečinka meraní (`…\RPI\ZBER_MERANI` → `…\RPI\OBRAZY`).
pub fn priecinok_obrazov(merania: &Path) -> PathBuf {
    merania.parent().unwrap_or(merania).join("OBRAZY")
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

/// Stav medzi kolami (v pamäti zberača).
#[derive(Default)]
pub struct StavObrazov {
    /// kedy sa naposledy stiahol skúšobný obraz (s od 1970)
    skusobny_s: Option<u64>,
    /// už ohlásené riadky (chyba alebo odklad danej verzie) – každý raz
    ohlasene: HashSet<String>,
}

fn rovnaky_obraz(ciel: &Path, p: &PopisObrazu) -> bool {
    let popis = fs::read_to_string(ciel.join("popis.txt")).ok().and_then(|t| rozober_popis(&t));
    let velkost = fs::metadata(ciel.join(&p.subor)).map(|m| m.len()).ok();
    popis.is_some_and(|q| q.verzia == p.verzia && q.sha256 == p.sha256) && velkost == Some(p.velkost)
}

/// Zápis obrazu: dočasný súbor → premenovanie (vo Windows najprv odstráni starý), potom `popis.txt`.
fn uloz(ciel: &Path, p: &PopisObrazu, zip: &[u8], popis: &str, teraz_s: u64) -> Result<(), String> {
    fs::create_dir_all(ciel).map_err(|e| format!("priečinok {}: {e}", ciel.display()))?;
    let docasny = ciel.join(format!(".stahuje-{}", p.subor));
    fs::write(&docasny, zip).map_err(|e| format!("zápis: {e}"))?;
    let konecny = ciel.join(&p.subor);
    let _ = fs::remove_file(ciel.join("popis.txt"));
    let _ = fs::remove_file(&konecny);
    fs::rename(&docasny, &konecny).map_err(|e| format!("premenovanie: {e}"))?;
    let c = crate::prehlad::miestny(teraz_s);
    let text =
        format!("{}\nstiahnute={:04}-{:02}-{:02} {:02}:{:02}\n", popis.trim_end(), c.0, c.1, c.2, c.3, c.4);
    fs::write(ciel.join("popis.txt"), text).map_err(|e| format!("popis.txt: {e}"))
}

/// Najnovší obraz v priečinku kanála (skúšobný priamo, stabilný podľa mena podpriečinka – dátum na začiatku).
fn najnovsi(obrazy: &Path, k: Kanal) -> Option<(PathBuf, PopisObrazu)> {
    let a = obrazy.join(DRUH_A);
    let kandidati: Vec<PathBuf> = match k {
        Kanal::Skusobny => vec![a.join("SKUSOBNY")],
        Kanal::Stabilny => {
            let mut v: Vec<PathBuf> = fs::read_dir(a.join("STABILNY"))
                .ok()?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            v.sort();
            v.reverse();
            v
        }
    };
    kandidati.into_iter().find_map(|d| {
        let p = rozober_popis(&fs::read_to_string(d.join("popis.txt")).ok()?)?;
        d.join(&p.subor).is_file().then_some((d, p))
    })
}

/// `NAJNOVSIE.TXT` a `_CITAJ.TXT` v `OBRAZY\`.
pub fn zapis_prehlad(obrazy: &Path) {
    let mut t = String::from(
        "Najnovšie obrazy karty ORCHIDEA OS (zapisuje zberač meraní – nemeniť ručne)\r\n\
         Zapisovač (sadic.exe): Vybrať → súbor sklenik-rpi.zip z riadku nižšie.\r\n\r\n",
    );
    for k in [Kanal::Stabilny, Kanal::Skusobny] {
        match najnovsi(obrazy, k) {
            Some((d, p)) => {
                let c = crate::prehlad::miestny(p.cas_s);
                let rel = d.strip_prefix(obrazy).unwrap_or(&d).display().to_string();
                t.push_str(&format!(
                    "{DRUH_A} {}: {}. {}. {} {:02}:{:02} · verzia {}{} → OBRAZY\\{}\\{}\r\n",
                    k.meno(),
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
            None => t.push_str(&format!("{DRUH_A} {}: zatiaľ nie je\r\n", k.meno())),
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
             NAJNOVSIE.TXT: kde je najnovší obraz.\r\n",
        );
    }
}

/// Jedno kolo: popis oboch kanálov, pri novej verzii stiahnutie, overenie a uloženie. Vráti riadky do denníka.
pub fn kolo(
    obrazy: &Path,
    zdroj: &mut dyn ZdrojObrazov,
    stav: &mut StavObrazov,
    teraz_s: u64,
) -> Vec<String> {
    let mut riadky = Vec::new();
    let mut zmena = false;
    for k in [Kanal::Stabilny, Kanal::Skusobny] {
        let popis = match zdroj.stiahni(&k.adresa("popis-obrazu.txt"), NAJVIAC_POPIS) {
            Ok(Some(b)) => String::from_utf8_lossy(&b).into_owned(),
            Ok(None) => continue, // vydanie zatiaľ nie je
            Err(e) => {
                if stav.ohlasene.insert(format!("popis {} {e}", k.meno())) {
                    riadky.push(format!("OBRAZY: {} obraz – popis sa nedal stiahnuť: {e}", k.meno()));
                }
                continue;
            }
        };
        let Some(p) = rozober_popis(&popis).filter(|p| p.druh == DRUH_A) else {
            continue; // „latest“ nie je obraz (napr. iné vydanie) alebo neznámy druh
        };
        let ciel = priecinok(obrazy, k, &p);
        if rovnaky_obraz(&ciel, &p) {
            continue;
        }
        if k == Kanal::Skusobny
            && stav.skusobny_s.is_some_and(|t| teraz_s.saturating_sub(t) < SKUSOBNY_NAJSKOR_PO)
        {
            if stav.ohlasene.insert(format!("odklad {}", p.verzia)) {
                riadky.push(format!(
                    "OBRAZY: nový skúšobný obraz {} – stiahnem najskôr 2 h po predošlom",
                    meno_priecinka(&p)
                ));
            }
            continue;
        }
        let vysledok = (|| -> Result<u64, String> {
            let zip = zdroj
                .stiahni(&k.adresa(&p.subor), NAJVIAC_ZIP)?
                .ok_or_else(|| format!("{} vo vydaní chýba", p.subor))?;
            if zip.len() as u64 != p.velkost {
                return Err(format!("veľkosť {} B, popis {} B", zip.len(), p.velkost));
            }
            let sha = sha256_hex(&zip);
            if sha != p.sha256 {
                return Err(format!("odtlačok SHA-256 nesedí ({}… ≠ {}…)", &sha[..12], &p.sha256[..12]));
            }
            uloz(&ciel, &p, &zip, &popis, teraz_s)?;
            Ok(zip.len() as u64)
        })();
        match vysledok {
            Ok(b) => {
                if k == Kanal::Skusobny {
                    stav.skusobny_s = Some(teraz_s);
                }
                zmena = true;
                let rel = ciel.strip_prefix(obrazy.parent().unwrap_or(obrazy)).unwrap_or(&ciel);
                riadky.push(format!(
                    "OBRAZY: nový {} obraz {} stiahnutý a overený (SHA-256, {} MB) → {}",
                    k.meno(),
                    meno_priecinka(&p),
                    b >> 20,
                    rel.display().to_string().replace('/', "\\")
                ));
            }
            Err(e) => {
                if stav.ohlasene.insert(format!("chyba {} {e}", p.verzia)) {
                    riadky.push(format!("OBRAZY: {} obraz {} – {e}", k.meno(), meno_priecinka(&p)));
                }
            }
        }
    }
    if zmena || !obrazy.join("NAJNOVSIE.TXT").exists() {
        zapis_prehlad(obrazy);
    }
    riadky
}

/// Vlákno: prvé kolo po 60 s, potom každých [`KAZDYCH`].
pub fn spusti(merania: PathBuf, hlas: std::sync::Arc<dyn Fn(&str) + Send + Sync>) {
    let _ = std::thread::Builder::new().name("obrazy".into()).spawn(move || {
        let obrazy = priecinok_obrazov(&merania);
        let mut stav = StavObrazov::default();
        std::thread::sleep(Duration::from_secs(60));
        loop {
            for r in kolo(&obrazy, &mut GitHub::default(), &mut stav, crate::unix_s()) {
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

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("obrazy-{meno}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("ZBER_MERANI")).unwrap();
        d
    }

    #[test]
    fn a272_rozbor_popisu_a_meno() {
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
    }

    #[test]
    fn a272_kolo_stiahne_overi_a_neopakuje() {
        let d = docasny("kolo");
        let obrazy = priecinok_obrazov(&d.join("ZBER_MERANI"));
        let zip = b"PK obraz karty".to_vec();
        let mut z = Falosny { subory: HashMap::new(), ziadosti: Vec::new() };
        z.subory.insert(
            Kanal::Skusobny.adresa("popis-obrazu.txt"),
            popis("c2dd89c", "skusobny", &zip, "2026-12-16T06:25:13Z").into_bytes(),
        );
        z.subory.insert(Kanal::Skusobny.adresa("sklenik-rpi.zip"), zip.clone());
        let mut stav = StavObrazov::default();
        let r = kolo(&obrazy, &mut z, &mut stav, 1_000_000);
        assert_eq!(r.len(), 1, "{r:?}");
        assert!(r[0].contains("nový skúšobný obraz 2026-12-16 07-25 c2dd89c stiahnutý a overený"), "{r:?}");
        assert_eq!(fs::read(obrazy.join("A-OFICIALNY-S3/SKUSOBNY/sklenik-rpi.zip")).unwrap(), zip);
        let najnovsie = fs::read_to_string(obrazy.join("NAJNOVSIE.TXT")).unwrap();
        assert!(najnovsie.contains("skúšobný: 16. 12. 2026 07:25 · verzia c2dd89c"), "{najnovsie}");
        assert!(najnovsie.contains("stabilný: zatiaľ nie je"), "{najnovsie}");
        assert!(obrazy.join("_CITAJ.TXT").is_file());
        // ďalšie kolo – tá istá verzia: len popisy, zip nie
        z.ziadosti.clear();
        assert!(kolo(&obrazy, &mut z, &mut stav, 1_000_600).is_empty());
        assert!(!z.ziadosti.iter().any(|a| a.ends_with(".zip")), "{:?}", z.ziadosti);
        // nová skúšobná verzia do 2 h – odklad (ohlásený raz), po 2 h stiahne
        let zip2 = b"PK novy".to_vec();
        z.subory.insert(
            Kanal::Skusobny.adresa("popis-obrazu.txt"),
            popis("985ce06", "skusobny", &zip2, "2026-12-16T07:00:00Z").into_bytes(),
        );
        z.subory.insert(Kanal::Skusobny.adresa("sklenik-rpi.zip"), zip2.clone());
        let r = kolo(&obrazy, &mut z, &mut stav, 1_001_000);
        assert!(r[0].contains("stiahnem najskôr 2 h po predošlom"), "{r:?}");
        assert!(kolo(&obrazy, &mut z, &mut stav, 1_002_000).is_empty(), "odklad sa hlási raz");
        let r = kolo(&obrazy, &mut z, &mut stav, 1_000_000 + SKUSOBNY_NAJSKOR_PO);
        assert!(r[0].contains("985ce06 stiahnutý"), "{r:?}");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a272_stabilny_do_vlastneho_priecinka_a_zly_odtlacok() {
        let d = docasny("stabilny");
        let obrazy = priecinok_obrazov(&d.join("ZBER_MERANI"));
        let zip = b"PK stabilny".to_vec();
        let mut z = Falosny { subory: HashMap::new(), ziadosti: Vec::new() };
        let mut t = popis("c2dd89c", "stabilny", &zip, "2026-12-16T06:25:13Z");
        t.push_str("overene=02 X96 Max Plus, 06 RPi 5\n");
        z.subory.insert(Kanal::Stabilny.adresa("popis-obrazu.txt"), t.into_bytes());
        z.subory.insert(Kanal::Stabilny.adresa("sklenik-rpi.zip"), b"PK pokazeny!".to_vec());
        let mut stav = StavObrazov::default();
        let r = kolo(&obrazy, &mut z, &mut stav, 1_000_000);
        assert!(r[0].contains("veľkosť") || r[0].contains("SHA-256"), "{r:?}");
        assert!(!obrazy.join("A-OFICIALNY-S3/STABILNY").exists(), "pokazený súbor sa neuloží");
        z.subory.insert(Kanal::Stabilny.adresa("sklenik-rpi.zip"), zip.clone());
        let r = kolo(&obrazy, &mut z, &mut stav, 1_000_600);
        assert!(r[0].contains("nový stabilný obraz 2026-12-16 07-25 c2dd89c"), "{r:?}");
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

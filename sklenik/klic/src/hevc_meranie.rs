//! R223: meranie vlastného dekodéra HEVC priamo na zariadení – bez ručného spúšťania skriptov.
//!
//! Program `hevc_meranie` (relácia B, rozhranie R4 v ORCHIDEA/rozhrania.md) je v systéme v pamäti; skúšobné toky od
//! A18 (4. 12. 2026) na 2. oddiele karty – na meranie sa skopírujú do pamäte ([`crate::media`]). Pri prvom štarte karty na zariadení (spolu s tepelným pokusom a skúškou videa) KLÍČ pre každý tok:
//! 1. počká, kým doska vychladne pod 60 °C (najviac 5 min) – chladný systém, nie číslo za každú cenu,
//! 2. raz dekóduje s overením (MD5 každého obrazu, zhoda s MD5 v SEI toku) – bitová zhoda,
//! 3. potom čistú rýchlosť pri 1, 2 a 4 vláknach (koľko jadier má zariadenie).
//!
//! Počas behu sleduje teplotu a takt; pri strope regulátora + 5 °C beh preruší. Výsledok ide do záznamu
//! (SPOLU.TXT) v časti „HEVC – VLASTNÝ DEKODÉR (R223)“.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Program merania v systéme v pamäti.
pub const PROGRAM: &str = "/usr/bin/hevc_meranie";
/// Priečinok so skúšobnými tokmi medzi skúšobnými médiami (A18: v pamäti alebo kópie z 2. oddielu karty,
/// [`crate::media::priecinok`]).
pub const TOKY: &str = "hevc";
/// Pred každým behom doska vychladne pod túto teplotu (najviac [`CAKANIE_NA_CHLAD`]).
const CHLADNA: f64 = 60.0;
const CAKANIE_NA_CHLAD: Duration = Duration::from_secs(300);
/// Jeden beh najviac (pomalé zariadenie, 1080p jedným vláknom).
const NAJDLHSI_BEH: Duration = Duration::from_secs(240);
/// Varianty (žiadosti B) len na chladnej doske – teplota čipu po ochladení najviac toľko °C.
const VARIANTY_DO: f64 = 45.0;

/// Výsledok jedného behu programu.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Beh {
    /// polia riadku `VYSLEDOK` (kľúč, hodnota)
    pub vysledok: Vec<(String, String)>,
    /// rozmer prvého obrazu (len v režime s overením)
    pub rozmer: Option<(u32, u32)>,
    pub chyba: Option<String>,
    pub teplota_max: Option<f64>,
    pub takt_mhz: Option<(u32, u32)>,
    pub prerusene: Option<String>,
    /// R232: riadky `CAS` a `CAS_SPOLU` (rozpis času po etapách, `--etapy`)
    pub cas: Vec<String>,
    /// Žiadosť B (#20, d377ce9): riadky `PROFIL_SPOLU`, `PROFIL`, `PROFIL_NEDOSTUPNY` (profil po funkciách,
    /// `--profil`) – odovzdávajú sa bez zmeny
    pub profil: Vec<String>,
    /// A13: všetky neprázdne riadky štandardného výstupu bez zmeny (R6 `media_meranie` – rozoberá prúd D)
    pub vystup: Vec<String>,
}

impl Beh {
    pub fn pole(&self, k: &str) -> Option<&str> {
        self.vysledok.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
}

/// Rozbor výstupu programu (rozhranie R4).
pub fn rozober(vystup: &str) -> Beh {
    let mut b = Beh::default();
    for r in vystup.lines() {
        let mut casti = r.split_whitespace();
        match casti.next() {
            Some("VYSLEDOK") => {
                b.vysledok = casti
                    .filter_map(|p| p.split_once('=').map(|(k, v)| (k.to_string(), v.to_string())))
                    .collect();
            }
            Some("OBRAZ") if b.rozmer.is_none() => {
                let pole = |k: &str| {
                    r.split_whitespace()
                        .find_map(|p| p.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
                        .and_then(|v| v.parse::<u32>().ok())
                };
                if let (Some(s), Some(v)) = (pole("sirka"), pole("vyska")) {
                    b.rozmer = Some((s, v));
                }
            }
            Some("CHYBA") => b.chyba = Some(r.trim_start_matches("CHYBA").trim().to_string()),
            Some("CAS") | Some("CAS_SPOLU") => b.cas.push(r.trim().to_string()),
            Some("PROFIL") | Some("PROFIL_SPOLU") | Some("PROFIL_NEDOSTUPNY") => {
                b.profil.push(r.trim().to_string())
            }
            _ => {}
        }
    }
    b
}

pub(crate) fn teplota() -> Option<f64> {
    let t = std::fs::read_to_string("/sys/class/thermal/thermal_zone0/temp").ok()?;
    t.trim().parse::<f64>().ok().map(|m| m / 1000.0)
}

fn takt_mhz() -> Option<u32> {
    let f = std::fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq").ok()?;
    f.trim().parse::<u32>().ok().map(|k| k / 1000)
}

/// Počká, kým doska vychladne (najviac 5 minút); vráti teplotu na začiatku behu.
pub(crate) fn ochlad() -> Option<f64> {
    let od = Instant::now();
    loop {
        let t = teplota();
        // H67: kláves počas merania pri nečinnosti – nečakať (ďalší beh sa ani nespustí)
        if t.is_none_or(|t| t < CHLADNA)
            || od.elapsed() >= CAKANIE_NA_CHLAD
            || crate::odklad_merania::prerusene()
        {
            return t;
        }
        std::thread::sleep(Duration::from_secs(5));
    }
}

/// H67: beh ukončený klávesom (meranie pri nečinnosti na krabičke s Domovom) – meranie sa zopakuje celé.
pub(crate) const PRERUSENE_KLAVESOM: &str = "prerušené klávesom – zopakuje sa pri nečinnosti (H67)";

/// Spustí program s argumentmi, sleduje teplotu a takt; pri `strop_behu` alebo po čase ho ukončí.
pub(crate) fn spusti_beh(program: &Path, argumenty: &[String], strop_behu: f64) -> Beh {
    // H67: kláves počas merania pri nečinnosti (krabička s Domovom) – ďalší beh sa nespustí, bežiaci sa ukončí
    if crate::odklad_merania::prerusene() {
        return Beh { prerusene: Some(PRERUSENE_KLAVESOM.into()), ..Beh::default() };
    }
    let mut potomok = match Command::new(program)
        .args(argumenty)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(p) => p,
        Err(e) => return Beh { chyba: Some(format!("program sa nespustil ({e})")), ..Beh::default() },
    };
    // výstup sa číta priebežne v osobitnom vlákne – plný kanál by program zastavil
    let mut out = potomok.stdout.take();
    let citac = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(o) = out.as_mut() {
            let _ = o.read_to_string(&mut s);
        }
        s
    });
    let mut err = potomok.stderr.take();
    let citac_chyb = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(e) = err.as_mut() {
            let _ = e.read_to_string(&mut s);
        }
        s
    });
    let od = Instant::now();
    let mut tmax: Option<f64> = None;
    let mut takty: Option<(u32, u32)> = None;
    let mut prerusene = None;
    loop {
        if let Some(t) = teplota() {
            tmax = Some(tmax.map_or(t, |m: f64| m.max(t)));
            if t >= strop_behu {
                prerusene = Some(format!("prerušené pri {t:.1} °C (chladný systém)"));
            }
        }
        if let Some(f) = takt_mhz() {
            takty = Some(takty.map_or((f, f), |(a, b)| (a.min(f), b.max(f))));
        }
        if prerusene.is_none() && od.elapsed() >= NAJDLHSI_BEH {
            prerusene = Some(format!("prerušené po {} s", NAJDLHSI_BEH.as_secs()));
        }
        if prerusene.is_none() && crate::odklad_merania::prerusene() {
            prerusene = Some(PRERUSENE_KLAVESOM.into());
        }
        if prerusene.is_some() {
            let _ = potomok.kill();
            let _ = potomok.wait();
            break;
        }
        match potomok.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => std::thread::sleep(Duration::from_millis(250)),
            Err(_) => break,
        }
    }
    let text = citac.join().unwrap_or_default();
    let mut b = rozober(&text);
    b.vystup = text.lines().map(str::trim).filter(|r| !r.is_empty()).map(str::to_string).collect();
    let chyby = citac_chyb.join().unwrap_or_default();
    if b.vysledok.is_empty() && b.chyba.is_none() && prerusene.is_none() {
        let prvy = chyby.lines().next().unwrap_or("bez výsledku").to_string();
        b.chyba = Some(prvy);
    }
    b.teplota_max = tmax;
    b.takt_mhz = takty;
    b.prerusene = prerusene;
    b
}

fn cislo(v: &str) -> String {
    v.replace('.', ",")
}

/// Popis behu s overením: bitová zhoda podľa SEI.
pub fn popis_zhody(b: &Beh) -> String {
    if let Some(p) = &b.prerusene {
        return format!("overenie {p}");
    }
    if let Some(e) = &b.chyba {
        return format!("chyba – {e}");
    }
    let n = |k: &str| b.pole(k).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    let (zhoda, nezhoda, bez, obrazov) = (n("sei_zhoda"), n("sei_nezhoda"), n("sei_bez"), n("obrazov"));
    match b.pole("stav") {
        Some("ok") if nezhoda == 0 && zhoda > 0 => {
            format!(
                "bitová zhoda ✓ (MD5 v SEI {zhoda}/{obrazov}{})",
                if bez > 0 { format!(", bez SEI {bez}") } else { String::new() }
            )
        }
        Some("ok") => format!("dekódovaných {obrazov} obrazov, tok bez MD5 v SEI – zhoda sa nedá overiť"),
        Some(s) => format!("NEZHODA ({s}) – MD5 v SEI {zhoda} zhodných, {nezhoda} nezhodných z {obrazov}"),
        None => "bez výsledku".into(),
    }
}

/// Popis behu rýchlosti.
pub fn popis_rychlosti(vlakna: usize, b: &Beh) -> String {
    let slovo = match vlakna {
        1 => "1 vlákno".to_string(),
        2..=4 => format!("{vlakna} vlákna"),
        _ => format!("{vlakna} vlákien"),
    };
    if let Some(p) = &b.prerusene {
        return format!("{slovo} {p}");
    }
    if let Some(e) = &b.chyba {
        return format!("{slovo} chyba – {e}");
    }
    match b.pole("obr_s") {
        Some(f) => format!("{slovo} {} obr./s", cislo(f)),
        None => format!("{slovo} bez výsledku"),
    }
}

/// Skúšobné toky v systéme (zoradené podľa mena).
pub fn toky(priecinok: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(priecinok)
        .into_iter()
        .flatten()
        .flatten()
        .map(|z| z.path())
        .filter(|p| p.extension().is_some_and(|e| e == "hevc"))
        .collect();
    v.sort();
    v
}

/// R224 (RPi 3 B+ 25. 11.): regulácia taktu „schedutil“ počas behu s 2 vláknami klesala až na 600 MHz, takže
/// 1 → 2 vlákna zrýchlili len 1,36× a 2 → 4 vlákna 1,9×. Počas merania sa regulácia prepne na „performance“
/// (takt = strop tepelného regulátora, ten ostáva v platnosti) a potom sa vráti.
struct PevnyTakt {
    povodne: Vec<(PathBuf, String)>,
}

impl PevnyTakt {
    fn zapni() -> PevnyTakt {
        let mut povodne = Vec::new();
        for z in std::fs::read_dir("/sys/devices/system/cpu/cpufreq").into_iter().flatten().flatten() {
            let p = z.path();
            if !p.file_name().is_some_and(|m| m.to_string_lossy().starts_with("policy")) {
                continue;
            }
            let g = p.join("scaling_governor");
            let dostupne = std::fs::read_to_string(p.join("scaling_available_governors")).unwrap_or_default();
            if let Ok(stary) = std::fs::read_to_string(&g)
                && dostupne.split_whitespace().any(|x| x == "performance")
                && std::fs::write(&g, "performance").is_ok()
            {
                povodne.push((g, stary.trim().to_string()));
            }
        }
        PevnyTakt { povodne }
    }
}

impl Drop for PevnyTakt {
    fn drop(&mut self) {
        for (g, stary) in &self.povodne {
            let _ = std::fs::write(g, stary);
        }
    }
}

/// Spustí celé meranie vo vlastnom vlákne; riadky výsledku pribúdajú do `riadky`.
/// R232: krátky rozpis času z riadkov `CAS` – etapy nad 2 % od najväčšej a využitie vlákien.
pub fn popis_etap(cas: &[String]) -> Option<String> {
    let pole = |r: &str, k: &str| {
        r.split_whitespace()
            .find_map(|p| p.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
            .map(str::to_string)
    };
    let mut etapy: Vec<(String, f64)> = cas
        .iter()
        .filter(|r| r.starts_with("CAS "))
        .filter_map(|r| Some((pole(r, "etapa")?, pole(r, "podiel")?.parse::<f64>().ok()?)))
        .filter(|(m, p)| *p >= 2.0 && !m.starts_with("cakanie") && m != "necinnost")
        .collect();
    if etapy.is_empty() {
        return None;
    }
    etapy.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut t: Vec<String> =
        etapy.iter().map(|(m, p)| format!("{m} {} %", cislo(&format!("{p:.0}")))).collect();
    if let Some(v) = cas.iter().find(|r| r.starts_with("CAS_SPOLU")).and_then(|s| pole(s, "vyuzitie")) {
        t.push(format!("využitie vlákien {} %", cislo(&v)));
    }
    Some(t.join(" · "))
}

/// Žiadosť B (#20, d377ce9): krátky popis profilu – počet vzoriek a tri najväčšie funkcie, alebo dôvod, prečo
/// profil nie je (vtedy aj `perf_event_paranoid`, ak ho jadro má).
pub fn popis_profilu(b: &Beh, paranoid: Option<&str>) -> String {
    let pole = |r: &str, k: &str| {
        r.split_whitespace()
            .find_map(|p| p.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
            .map(str::to_string)
    };
    if let Some(r) = b.profil.iter().find(|r| r.starts_with("PROFIL_NEDOSTUPNY")) {
        let dovod = r.trim_start_matches("PROFIL_NEDOSTUPNY").trim().trim_start_matches("dovod=");
        return format!(
            "profil nedostupný – {dovod}{}",
            paranoid.map(|p| format!(" · perf_event_paranoid={p}")).unwrap_or_default()
        );
    }
    let Some(spolu) = b.profil.iter().find(|r| r.starts_with("PROFIL_SPOLU")) else {
        if let Some(p) = &b.prerusene {
            return format!("profil {p}");
        }
        if let Some(e) = &b.chyba {
            return format!("profil chyba – {e}");
        }
        return "bez riadkov PROFIL (program bez --profil?)".into();
    };
    let vzoriek = pole(spolu, "vzoriek").unwrap_or_else(|| "?".into());
    let stratene = pole(spolu, "stratene").unwrap_or_else(|| "?".into());
    let najvacsie: Vec<String> = b
        .profil
        .iter()
        .filter(|r| r.starts_with("PROFIL "))
        .take(3)
        .filter_map(|r| Some(format!("{} {} %", pole(r, "symbol")?, cislo(&pole(r, "podiel")?))))
        .collect();
    format!(
        "{vzoriek} vzoriek (stratené {stratene}){}",
        if najvacsie.is_empty() { String::new() } else { format!(" · {}", najvacsie.join(" · ")) }
    )
}

/// R248: počet jadier procesora z `/sys/devices/system/cpu/possible` („0-3“ → 4), aj keď sú niektoré práve
/// vypnuté (parkovanie jadier v pokoji, R161).
fn jadra_procesora() -> Option<usize> {
    let t = std::fs::read_to_string("/sys/devices/system/cpu/possible").ok()?;
    let mut n = 0;
    for kus in t.trim().split(',') {
        n += match kus.split_once('-') {
            Some((a, b)) => b.trim().parse::<usize>().ok()? - a.trim().parse::<usize>().ok()? + 1,
            None => {
                kus.trim().parse::<usize>().ok()?;
                1
            }
        };
    }
    (n > 0).then_some(n)
}

/// Spustí meranie vo vlastnom vlákne: najprv dekodér HEVC (R223), potom samomeranie dekódovania zvuku (R6, A13) –
/// za sebou, nie súčasne (teplo a súbeh by merania skreslili).
pub fn spusti(
    strop_regulatora: f64,
    riadky: Arc<Mutex<Vec<String>>>,
    riadky_zvuku: Arc<Mutex<Vec<String>>>,
    hlas: fn(&str),
    citanie_obrazu: fn() -> Option<u32>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        meraj_hevc(strop_regulatora, &riadky, hlas, citanie_obrazu);
        // A18: kópie médií z karty v pamäti len počas merania
        crate::media::uvolni(TOKY);
        crate::media_meranie::meraj(strop_regulatora + 5.0, &riadky_zvuku, hlas);
        crate::media::uvolni(crate::media_meranie::SUBORY);
    })
}

fn meraj_hevc(
    strop_regulatora: f64,
    riadky: &Arc<Mutex<Vec<String>>>,
    hlas: fn(&str),
    citanie_obrazu: fn() -> Option<u32>,
) {
    {
        let pridaj = |r: String| {
            hlas(&format!("HEVC (R223): {r}"));
            {
                let mut v = crate::posledna_sanca::zamkni(riadky);
                v.push(r);
            }
        };
        let program = Path::new(PROGRAM);
        if !program.exists() {
            pridaj("program merania nie je v systéme (karta bez dekodéra HEVC)".into());
            return;
        }
        // bez snímača teploty sa nemeria (chladný systém – nevieme strážiť teplotu; aj emulátor v CI)
        if teplota().is_none() {
            pridaj("bez snímača teploty – meranie sa nerobí (chladný systém)".into());
            return;
        }
        // A18: toky z pamäti (starší balík) alebo overené kópie z 2. oddielu karty; chýbajúce sa vynechajú
        let pripravene = crate::media::priecinok(TOKY);
        let toky = pripravene.cesta.as_deref().map(toky).unwrap_or_default();
        if toky.is_empty() {
            pridaj(match pripravene.vynechanych {
                0 => "skúšobné toky chýbajú".into(),
                _ => format!("skúšobné toky vynechané – {}", crate::media::NESTIAHNUTE),
            });
            return;
        }
        if let Some(t) = pripravene.popis_vynechanych() {
            pridaj(format!("skúšobné toky: {t}"));
        }
        // R248: všetky jadrá procesora, nie len práve zapnuté (zaparkované jadrá zapne strážca naplno)
        let jadra =
            jadra_procesora().unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()));
        let vlakna: Vec<usize> = [1, 2, 4].into_iter().filter(|&n| n <= jadra.max(1)).collect();
        let strop_behu = strop_regulatora + 5.0;
        let takt = PevnyTakt::zapni();
        pridaj(format!(
            "vlastný softvérový dekodér – {} tokov, vlákna {:?}; pred každým behom chlad pod {CHLADNA:.0} °C, \
             strop behu {strop_behu:.0} °C; takt {} (R224)",
            toky.len(),
            vlakna,
            if takt.povodne.is_empty() {
                "podľa regulácie jadra"
            } else {
                "pevný (performance) počas merania"
            }
        ));
        for tok in toky {
            // H67: kláves počas merania pri nečinnosti – ďalšie toky až pri ďalšej nečinnosti
            if crate::odklad_merania::prerusene() {
                pridaj(format!("meranie HEVC {PRERUSENE_KLAVESOM}"));
                break;
            }
            let meno = tok.file_stem().map(|m| m.to_string_lossy().to_string()).unwrap_or_default();
            let start = ochlad();
            let overenie = spusti_beh(program, &[tok.to_string_lossy().to_string()], strop_behu);
            let rozmer = overenie.rozmer.map(|(s, v)| format!(" {s}×{v}")).unwrap_or_default();
            let mut casti = vec![popis_zhody(&overenie)];
            let mut riadky_vysledku =
                vec![format!("    VYSLEDOK overenie {}", vysledok_s_teplotou(&overenie))];
            for &n in &vlakna {
                ochlad();
                let b = spusti_beh(
                    program,
                    &[
                        "--rychlost".into(),
                        "--vlakna".into(),
                        n.to_string(),
                        tok.to_string_lossy().to_string(),
                    ],
                    strop_behu,
                );
                casti.push(popis_rychlosti(n, &b));
                riadky_vysledku.push(format!("    VYSLEDOK vlakna={n} {}", vysledok_s_teplotou(&b)));
                if b.prerusene.is_some() {
                    break;
                }
            }
            pridaj(format!(
                "{meno}{rozmer}: {}{}{}",
                casti.join(" · "),
                start.map(|t| format!(" · štart {} °C", cislo(&format!("{t:.1}")))).unwrap_or_default(),
                // R232: obvod obrazu číta pamäť súčasne s dekodérom – meranie je na to citlivé
                citanie_obrazu().map(|c| format!(" · obraz číta {c} MB/s")).unwrap_or_default()
            ));
            for r in riadky_vysledku {
                pridaj(r);
            }
            // R232: rozpis času po etapách (prúd B, #3) – len najväčší tok, 1 vlákno a všetky vlákna
            if meno.contains("1080") {
                // R255 (žiadosť B, #20): ťažký film aj s 1,5× jadier – predvolený počet vlákien dekodéra (ef38acc)
                let mut etapy = vec![1, *vlakna.last().unwrap_or(&1)];
                if meno.contains("tazky") && jadra >= 4 {
                    etapy.push(jadra * 3 / 2);
                }
                for n in etapy {
                    ochlad();
                    let b = spusti_beh(
                        program,
                        &[
                            "--rychlost".into(),
                            "--etapy".into(),
                            "--vlakna".into(),
                            n.to_string(),
                            tok.to_string_lossy().to_string(),
                        ],
                        strop_behu,
                    );
                    match popis_etap(&b.cas) {
                        Some(p) => pridaj(format!("{meno} rozpis času, {}: {p}", popis_rychlosti(n, &b))),
                        None => pridaj(format!(
                            "{meno} rozpis času, {n} vl.: bez riadkov CAS ({})",
                            b.chyba.as_deref().or(b.prerusene.as_deref()).unwrap_or("program bez --etapy?")
                        )),
                    }
                    for r in &b.cas {
                        pridaj(format!("    {} vlakna={n}", r));
                    }
                    if n == 1 && vlakna.len() == 1 {
                        break;
                    }
                }
                // R241 (prúd B, #3): viac vlákien ako jadier – len rýchlosť (obr_s); rozhodne, či pri prehrávaní
                // dekódovať viac obrazov naraz (čakanie hlavného vlákna ~30 % pri 4 vláknach)
                if jadra >= 4 {
                    let mut casti = Vec::new();
                    for n in [6usize, 8] {
                        ochlad();
                        let b = spusti_beh(
                            program,
                            &[
                                "--rychlost".into(),
                                "--vlakna".into(),
                                n.to_string(),
                                tok.to_string_lossy().to_string(),
                            ],
                            strop_behu,
                        );
                        casti.push(popis_rychlosti(n, &b));
                        let prerusene = b.prerusene.is_some();
                        pridaj(format!("    VYSLEDOK vlakna={n} {}", vysledok_s_teplotou(&b)));
                        if prerusene {
                            break;
                        }
                    }
                    pridaj(format!("{meno} viac vlákien ako jadier ({jadra}): {} (R241)", casti.join(" · ")));
                }
                // Žiadosť B (#20, d377ce9): profil po funkciách hlavného vlákna priamo na doske (perf_event_open,
                // softvérové hodiny jadra) – 1 vlákno, riadky PROFIL bez zmeny pre B
                ochlad();
                let b = spusti_beh(
                    program,
                    &[
                        "--rychlost".into(),
                        "--profil".into(),
                        "--vlakna".into(),
                        "1".into(),
                        tok.to_string_lossy().to_string(),
                    ],
                    strop_behu,
                );
                let paranoid = std::fs::read_to_string("/proc/sys/kernel/perf_event_paranoid").ok();
                pridaj(format!(
                    "{meno} profil, {}: {}",
                    popis_rychlosti(1, &b),
                    popis_profilu(&b, paranoid.as_deref().map(str::trim))
                ));
                for r in &b.profil {
                    pridaj(format!("    {r}"));
                }
                // Žiadosť B (#20 7387274813, 3. 12. 2026): súbežné riadky CTB (WPP) – variant 0 (doterajší) proti
                // variantu 1 (2 obrazy × 2 riadky) priamo na doske (RPi 3 B+, od 4. 12. aj ODROID C4 a RPi 400), len z chladnej dosky
                // (≤ 45 °C); film1080_10b pri 4 aj 6 vláknach, film1080_tazky pri 4. Riadky VARIANT a VARIANT_SPOLU
                // bez zmeny pre B. (Varianty prednačítania 30. 11. – 2. 12. sa už nemerajú.)
                // Žiadosť B (#20 7405753452, 4. 12. 2026): varianty aj na 01 ODROID C4 (Cortex-A55) a 05 RPi 400
                // (Cortex-A72); na RPi 3 B+ navyše rozpis času po etapách pre variant 0 a 1 (`--variant`, ad85cde)
                let model = std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
                let rpi3 = model.contains("Raspberry Pi 3");
                let varianty_na_doske =
                    rpi3 || model.contains("Raspberry Pi 400") || model.contains("ODROID-C4");
                let vlakna: &[&str] = if meno.contains("10b") {
                    &["4", "6"]
                } else if meno.contains("tazky") {
                    &["4"]
                } else {
                    &[]
                };
                if rpi3 && meno.contains("10b") {
                    // žiadosť B (#20 7411730253, 4. 12. 13:38, c98e538): priepustnosť pamäte dosky (--pamat) a
                    // hardvérové počítadlá PMUv3 (--citace) – 1 vlákno variant 0, 4 vlákna varianty 0–3; riadky
                    // PAMAT, CITAC, CITAC_NEDOSTUPNY bez zmeny, za nimi „vlakna=N variant=V“
                    // B 5. 12.: rozpis času po etapách pre variant 4 (SAO v páse), 4 vlákna
                    if let Some(t) = ochlad().filter(|t| *t <= VARIANTY_DO) {
                        let b = spusti_beh(
                            program,
                            &[
                                "--etapy".into(),
                                "--rychlost".into(),
                                "--vlakna".into(),
                                "4".into(),
                                "--variant".into(),
                                "4".into(),
                                tok.to_string_lossy().to_string(),
                            ],
                            strop_behu,
                        );
                        match popis_etap(&b.cas) {
                            Some(p) => pridaj(format!(
                                "{meno} rozpis času variantu 4 (žiadosť B), štart {} °C, {}: {p}",
                                cislo(&format!("{t:.1}")),
                                popis_rychlosti(4, &b)
                            )),
                            None => pridaj(format!(
                                "{meno} rozpis času variantu 4 (žiadosť B): bez riadkov CAS ({})",
                                b.chyba
                                    .as_deref()
                                    .or(b.prerusene.as_deref())
                                    .unwrap_or("program bez --variant?")
                            )),
                        }
                        for r in &b.cas {
                            pridaj(format!("    {r} vlakna=4 variant=4"));
                        }
                    }
                    let mut behy: Vec<(Vec<String>, String)> = vec![(
                        vec!["--pamat".into(), "--vlakna".into(), "4".into()],
                        "priepustnosť pamäte, 4 vl.".into(),
                    )];
                    // B 5. 12. (#20 7436153368): v0 = nové predvolené (bývalé v3), v3 = staré, v4 = SAO v páse bez kópie
                    for (n, v) in [("1", "0"), ("4", "0"), ("4", "3"), ("4", "4")] {
                        behy.push((
                            vec![
                                "--rychlost".into(),
                                "--citace".into(),
                                "--vlakna".into(),
                                n.into(),
                                "--variant".into(),
                                v.into(),
                                tok.to_string_lossy().to_string(),
                            ],
                            format!("počítadlá, {n} vl., variant {v}"),
                        ));
                    }
                    for (argumenty, popis) in behy {
                        match ochlad() {
                            Some(t) if t <= VARIANTY_DO => {
                                let b = spusti_beh(program, &argumenty, strop_behu);
                                let riadky: Vec<&String> = b
                                    .vystup
                                    .iter()
                                    .filter(|r| r.starts_with("PAMAT") || r.starts_with("CITAC"))
                                    .collect();
                                pridaj(format!(
                                    "{meno} {popis} (žiadosť B), štart {} °C: {}",
                                    cislo(&format!("{t:.1}")),
                                    if riadky.is_empty() {
                                        format!(
                                            "bez riadkov PAMAT/CITAC ({})",
                                            b.chyba
                                                .as_deref()
                                                .or(b.prerusene.as_deref())
                                                .unwrap_or("program bez --pamat/--citace?")
                                        )
                                    } else {
                                        format!("{} riadkov", riadky.len())
                                    }
                                ));
                                let n = argumenty
                                    .iter()
                                    .skip_while(|a| *a != "--vlakna")
                                    .nth(1)
                                    .cloned()
                                    .unwrap_or_default();
                                let v = argumenty.iter().skip_while(|a| *a != "--variant").nth(1).cloned();
                                for r in riadky {
                                    match &v {
                                        Some(v) => pridaj(format!("    {r} vlakna={n} variant={v}")),
                                        None => pridaj(format!("    {r} vlakna={n}")),
                                    }
                                }
                            }
                            t => pridaj(format!(
                                "{meno} {popis} (žiadosť B): vynechané – čip {} °C (> {VARIANTY_DO:.0} °C)",
                                t.map_or("?".into(), |t| cislo(&format!("{t:.1}")))
                            )),
                        }
                    }
                }
                for &n in if varianty_na_doske { vlakna } else { &[] } {
                    match ochlad() {
                        Some(t) if t <= VARIANTY_DO => {
                            let b = spusti_beh(
                                program,
                                &[
                                    "--vlakna".into(),
                                    n.into(),
                                    "--varianty".into(),
                                    // žiadosť B 4. 12. 13:38: na RPi 3 B+ aj pokus v3
                                    if rpi3 { "0,3,4" } else { "0,1,2" }.into(),
                                    "--opakovani".into(),
                                    "3".into(),
                                    tok.to_string_lossy().to_string(),
                                ],
                                strop_behu,
                            );
                            let varianty: Vec<&String> =
                                b.vystup.iter().filter(|r| r.starts_with("VARIANT")).collect();
                            let spolu = varianty.iter().filter(|r| r.starts_with("VARIANT_SPOLU")).count();
                            pridaj(format!(
                                "{meno} varianty riadkov CTB (žiadosť B), {n} vl., štart {} °C: {}",
                                cislo(&format!("{t:.1}")),
                                if spolu > 0 {
                                    format!("{spolu} variantov")
                                } else {
                                    format!(
                                        "bez riadkov VARIANT_SPOLU ({})",
                                        b.chyba
                                            .as_deref()
                                            .or(b.prerusene.as_deref())
                                            .unwrap_or("program bez --varianty?")
                                    )
                                }
                            ));
                            for r in varianty {
                                pridaj(format!("    {r}"));
                            }
                        }
                        t => pridaj(format!(
                            "{meno} varianty riadkov CTB (žiadosť B), {n} vl.: vynechané – čip {} °C (> {VARIANTY_DO:.0} °C)",
                            t.map_or("?".into(), |t| cislo(&format!("{t:.1}")))
                        )),
                    }
                }
            }
        }
        drop(takt);
        if !crate::odklad_merania::prerusene() {
            pridaj("meranie HEVC hotové".into());
        }
    }
}

fn vysledok_s_teplotou(b: &Beh) -> String {
    let mut s: Vec<String> = b.vysledok.iter().map(|(k, v)| format!("{k}={v}")).collect();
    if let Some(t) = b.teplota_max {
        s.push(format!("teplota_max={t:.1}"));
    }
    if let Some((a, z)) = b.takt_mhz {
        s.push(format!("takt_mhz={a}-{z}"));
    }
    if let Some(p) = &b.prerusene {
        s.push(format!("prerusene=\"{p}\""));
    }
    if let Some(e) = &b.chyba {
        s.push(format!("chyba=\"{e}\""));
    }
    s.join(" ")
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn rozbor_vystupu_r4() {
        let v = "HEVC_MERANIE verzia=1 subor=film720.hevc vlakna=4 rezim=md5\n\
                 OBRAZ poradie=0 poc=0 sirka=1280 vyska=720 md5=0123456789abcdef0123456789abcdef\n\
                 OBRAZ poradie=1 poc=1 sirka=1280 vyska=720 md5=0123456789abcdef0123456789abcdef\n\
                 VYSLEDOK obrazov=96 cas_ms=8123 obr_s=11.8 sei_zhoda=96 sei_nezhoda=0 sei_bez=0 chyby=0 stav=ok\n";
        let b = rozober(v);
        assert_eq!(b.rozmer, Some((1280, 720)));
        assert_eq!(b.pole("obr_s"), Some("11.8"));
        assert_eq!(popis_zhody(&b), "bitová zhoda ✓ (MD5 v SEI 96/96)");
        assert_eq!(popis_rychlosti(4, &b), "4 vlákna 11,8 obr./s");
        assert_eq!(popis_rychlosti(1, &b), "1 vlákno 11,8 obr./s");
        let zla = rozober(
            "VYSLEDOK obrazov=96 cas_ms=1 obr_s=1.0 sei_zhoda=90 sei_nezhoda=6 sei_bez=0 chyby=0 stav=nezhoda",
        );
        assert!(popis_zhody(&zla).starts_with("NEZHODA"));
        let ch = rozober("CHYBA tok sa nedá prečítať");
        assert_eq!(ch.chyba.as_deref(), Some("tok sa nedá prečítať"));
    }

    #[test]
    fn rozpis_etap() {
        let b = rozober(
            "CAS etapa=rozbor ms=10.0 podiel=1.0\nCAS etapa=cabac ms=300.0 podiel=31.4\n\
             CAS etapa=inter ms=250.0 podiel=26.2\nCAS etapa=cakanie_ref ms=50.0 podiel=5.2\n\
             CAS_SPOLU stena_ms=1000 praca_ms=955 vlakna=1 vyuzitie=95.5\n",
        );
        assert_eq!(b.cas.len(), 5);
        assert_eq!(popis_etap(&b.cas).as_deref(), Some("cabac 31 % · inter 26 % · využitie vlákien 95,5 %"));
        assert_eq!(popis_etap(&[]), None);
    }

    #[test]
    fn profil_po_funkciach() {
        let b = rozober(
            "VYSLEDOK obrazov=96 cas_ms=5000 obr_s=19.2 sei_zhoda=0 sei_nezhoda=0 sei_bez=96 chyby=0 stav=ok\n\
             PROFIL_SPOLU vzoriek=4980 stratene=0 frekvencia=1000\n\
             PROFIL vzoriek=1200 podiel=24.1 symbol=cabac_dekoduj\n\
             PROFIL vzoriek=800 podiel=16.1 symbol=interpolacia_jas\n\
             PROFIL vzoriek=500 podiel=10.0 symbol=odblokuj\n\
             PROFIL vzoriek=100 podiel=2.0 symbol=sao\n",
        );
        assert_eq!(b.profil.len(), 5, "riadky PROFIL sa odovzdajú všetky a bez zmeny");
        assert_eq!(b.profil[1], "PROFIL vzoriek=1200 podiel=24.1 symbol=cabac_dekoduj");
        assert_eq!(
            popis_profilu(&b, Some("2")),
            "4980 vzoriek (stratené 0) · cabac_dekoduj 24,1 % · interpolacia_jas 16,1 % · odblokuj 10,0 %"
        );
        let n = rozober(
            "PROFIL_NEDOSTUPNY dovod=perf_event_open errno=13\nVYSLEDOK obrazov=96 obr_s=19.0 stav=ok",
        );
        assert_eq!(
            popis_profilu(&n, Some("3")),
            "profil nedostupný – perf_event_open errno=13 · perf_event_paranoid=3"
        );
        assert_eq!(popis_profilu(&Beh::default(), None), "bez riadkov PROFIL (program bez --profil?)");
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore)]
    fn chybajuci_program_nespadne() {
        // pod QEMU (ARMv7, ARMv6) sa nespustí až potomok – chyba príde z jeho výstupu, nie zo spawn
        let b = spusti_beh(Path::new("/neexistuje/hevc_meranie"), &[], 200.0);
        assert!(b.chyba.is_some(), "{b:?}");
        assert!(b.vysledok.is_empty());
    }
}

//! Karta **Server zberača** – rozbor dohľadu servera (R277: `MERANIA\_server\RRRR-MM-DD.txt`, raz za minútu riadok
//! `HH:MM kľúč=hodnota …`, synchronizuje sa na PC). Vlastník 29. 11. 2026, 17:39: „čo mu robí najväčšiu námahu,
//! či niečo funguje alebo nefunguje, porovnať parametre, dať do súvisu a vyvodiť, či sa dá niečo zlepšiť“.
//!
//! Čistá logika (skúšky na Linuxe): rozbor riadkov (poradie polí nevadí, neznáme polia sa preskočia), námaha
//! činností za 24 h a 7 dní (`v_<činnosť>` = ms času procesora zberača), súvislosti (korelácia teploty
//! s vyťažením, špičky a ich príčina, zápis na kartu za deň, najmenej voľnej pamäte) a **zhrnutie pre človeka**
//! podľa pravidiel s prahmi ako konštantami – je to automatický rozbor, nie meranie.

#![cfg_attr(not(windows), allow(dead_code))]

use crate::prehlad::{Den, poradie};
use crate::sklad::Cas;

/// Podpriečinok dohľadu servera v priečinku MERANIA.
pub const PRIECINOK: &str = "_server";
/// Špička: minúta s vyťažením procesora nad toto (% celého procesora).
pub const SPICKA_CPU: f64 = 20.0;
/// „Dá sa zlepšiť“: sťahovanie z GitHubu nad tento podiel času procesora zberača (%).
pub const STAHOVANIE_VELA: f64 = 50.0;
/// „Dá sa zlepšiť“: krátke spojenia nad tento podiel (%).
pub const KRATKE_VELA: f64 = 30.0;
/// „Dá sa zlepšiť“: priemerné čakanie na kartu (iowait) nad toto (% procesora).
pub const IOWAIT_VELA: f64 = 5.0;
/// „Dá sa zlepšiť“: zápis na kartu nad toto za deň (MB) – opotrebenie karty.
pub const ZAPIS_VELA_MB_DEN: f64 = 500.0;
/// „Dá sa zlepšiť“: voľná pamäť pod toto (MB).
pub const PAMAT_MALO_MB: f64 = 100.0;
/// Server odpočíva, ak je priemerné vyťaženie pod toto (%).
pub const ODPOCIVA_CPU: f64 = 5.0;
/// Teplota sleduje záťaž od tejto korelácie.
pub const KORELACIA_SILNA: f64 = 0.5;
/// Najmenej minút na koreláciu.
pub const KORELACIA_MINUT: usize = 10;

/// Jedna minúta dohľadu servera.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Minuta {
    /// miestny čas (dátum zo súboru, hodina a minúta z riadku)
    pub cas: Cas,
    pub interval_s: f64,
    /// % celého procesora
    pub cpu: f64,
    pub iowait: f64,
    /// čas procesora zberača (ms) a podľa činností
    pub zberac_ms: f64,
    pub cinnosti: Vec<(String, f64)>,
    pub teplota: Option<f64>,
    pub siet_kb: f64,
    pub zapis_kb: f64,
    pub pamat_volna_mb: Option<f64>,
}

/// Riadok `17:42 interval_s=60 cpu=3.1 … v_stahovanie=1000 … teplota=41.2` dňa `den`; riadok `#` a chybný → `None`.
pub fn rozober_riadok(den: Den, r: &str) -> Option<Minuta> {
    let r = r.trim();
    if r.starts_with('#') {
        return None;
    }
    let mut slova = r.split_whitespace();
    let (h, m) = slova.next()?.split_once(':')?;
    let (h, m) = (h.parse::<u32>().ok().filter(|&h| h < 24)?, m.parse::<u32>().ok().filter(|&m| m < 60)?);
    let mut x = Minuta { cas: (den.0, den.1, den.2, h, m, 0), interval_s: 60.0, ..Minuta::default() };
    for (k, v) in slova.filter_map(|s| s.split_once('=')) {
        let Ok(v) = v.parse::<f64>() else { continue };
        if !v.is_finite() {
            continue;
        }
        match k {
            "interval_s" if v > 0.0 => x.interval_s = v,
            "cpu" => x.cpu = v,
            "iowait" => x.iowait = v,
            "zberac_ms" => x.zberac_ms = v,
            "teplota" => x.teplota = Some(v),
            "siet_prijate_kb" | "siet_odoslane_kb" => x.siet_kb += v,
            "karta_zapis_kb" => x.zapis_kb = v,
            "pamat_volna_mb" => x.pamat_volna_mb = Some(v),
            k => {
                if let Some(c) = k.strip_prefix("v_") {
                    x.cinnosti.push((c.to_string(), v));
                }
            }
        }
    }
    Some(x)
}

/// Deň z mena súboru `RRRR-MM-DD.txt`.
pub fn den_suboru(meno: &str) -> Option<Den> {
    let t = meno.strip_suffix(".txt")?;
    let mut c = t.split('-');
    let d = (c.next()?.parse().ok()?, c.next()?.parse().ok()?, c.next()?.parse().ok()?);
    (c.next().is_none() && (1..=12).contains(&d.1) && (1..=31).contains(&d.2)).then_some(d)
}

/// Všetky minúty súboru jedného dňa.
pub fn rozober_den(den: Den, text: &str) -> Vec<Minuta> {
    text.lines().filter_map(|r| rozober_riadok(den, r)).collect()
}

/// Činnosť pre človeka.
pub fn nazov_cinnosti(k: &str) -> String {
    match k {
        "stahovanie" => "sťahovanie z GitHubu".into(),
        "pocasie" => "počasie (Open-Meteo)".into(),
        "prenos" => "prenos ku krabičkám a PC".into(),
        "hladanie" => "odpovede na hľadanie".into(),
        "dennik" => "zápis denníka".into(),
        "aktualizacia" => "aktualizácia".into(),
        "dohlad_spojeni" => "dohľad spojení".into(),
        "hlavne" => "hlavné vlákno".into(),
        "kratke_spojenia" => "krátke spojenia".into(),
        "ine" => "iné".into(),
        k => k.replace('_', " "),
    }
}

/// Námaha jednej činnosti: čas procesora (ms) a podiel z času procesora zberača (%).
#[derive(Debug, Clone, PartialEq)]
pub struct Namaha {
    pub cinnost: String,
    pub ms: f64,
    pub podiel: f64,
}

/// Námaha činností v minútach (najväčšia prvá).
pub fn namaha(minuty: &[&Minuta]) -> Vec<Namaha> {
    let mut v: Vec<(String, f64)> = Vec::new();
    for m in minuty {
        for (c, ms) in &m.cinnosti {
            match v.iter_mut().find(|x| &x.0 == c) {
                Some(x) => x.1 += ms,
                None => v.push((c.clone(), *ms)),
            }
        }
    }
    let spolu: f64 = v.iter().map(|x| x.1).sum();
    let mut v: Vec<Namaha> = v
        .into_iter()
        .map(|(cinnost, ms)| Namaha {
            cinnost,
            ms,
            podiel: if spolu > 0.0 { 100.0 * ms / spolu } else { 0.0 },
        })
        .collect();
    v.sort_by(|a, b| b.ms.total_cmp(&a.ms).then(a.cinnost.cmp(&b.cinnost)));
    v
}

/// Pearsonova korelácia dvojíc (najmenej [`KORELACIA_MINUT`] a nenulový rozptyl, inak `None`).
pub fn korelacia(xy: &[(f64, f64)]) -> Option<f64> {
    if xy.len() < KORELACIA_MINUT {
        return None;
    }
    let n = xy.len() as f64;
    let (mx, my) = (xy.iter().map(|p| p.0).sum::<f64>() / n, xy.iter().map(|p| p.1).sum::<f64>() / n);
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for (x, y) in xy {
        sxy += (x - mx) * (y - my);
        sxx += (x - mx) * (x - mx);
        syy += (y - my) * (y - my);
    }
    (sxx > 1e-12 && syy > 1e-12).then(|| sxy / (sxx * syy).sqrt())
}

/// Rozbor dohľadu servera.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rozbor {
    /// minúty za posledných 24 h a 7 dní
    pub minut_24h: usize,
    pub minut_7d: usize,
    pub namaha_24h: Vec<Namaha>,
    pub namaha_7d: Vec<Namaha>,
    /// priemerné a najvyššie vyťaženie procesora za 24 h (%)
    pub cpu_priemer: f64,
    pub cpu_max: f64,
    pub iowait_priemer: f64,
    pub teplota_max: Option<f64>,
    pub teplota_priemer: Option<f64>,
    /// korelácia teploty s vyťažením (24 h)
    pub korelacia: Option<f64>,
    /// špičky (minúty s cpu > SPICKA_CPU, 24 h) a ich príčiny (najväčšia činnosť minúty → počet)
    pub spicky: usize,
    pub priciny_spiciek: Vec<(String, usize)>,
    /// zápis na kartu za deň (MB, priemer 7 dní na celý deň merania)
    pub zapis_mb_den: f64,
    pub siet_mb_den: f64,
    pub pamat_min_mb: Option<f64>,
    /// body grafu za 24 h: (hodiny pred teraz – záporné, cpu %, teplota, sieť kB za minútu)
    pub body_24h: Vec<(f64, f64, Option<f64>, f64)>,
}

/// Rozbor minút (ľubovoľne zoradených) voči času `teraz` (miestny).
pub fn rozbor(minuty: &[Minuta], teraz: Cas) -> Rozbor {
    let t = poradie(teraz);
    let vek = |m: &Minuta| t - poradie(m.cas);
    let m24: Vec<&Minuta> = minuty.iter().filter(|m| (0..86_400).contains(&vek(m))).collect();
    let m7: Vec<&Minuta> = minuty.iter().filter(|m| (0..7 * 86_400).contains(&vek(m))).collect();
    let mut r = Rozbor {
        minut_24h: m24.len(),
        minut_7d: m7.len(),
        namaha_24h: namaha(&m24),
        namaha_7d: namaha(&m7),
        ..Rozbor::default()
    };
    if !m24.is_empty() {
        let n = m24.len() as f64;
        r.cpu_priemer = m24.iter().map(|m| m.cpu).sum::<f64>() / n;
        r.cpu_max = m24.iter().map(|m| m.cpu).fold(0.0, f64::max);
        r.iowait_priemer = m24.iter().map(|m| m.iowait).sum::<f64>() / n;
        let teploty: Vec<f64> = m24.iter().filter_map(|m| m.teplota).collect();
        r.teplota_max = teploty.iter().copied().reduce(f64::max);
        r.teplota_priemer = (!teploty.is_empty()).then(|| teploty.iter().sum::<f64>() / teploty.len() as f64);
        let xy: Vec<(f64, f64)> = m24.iter().filter_map(|m| Some((m.cpu, m.teplota?))).collect();
        r.korelacia = korelacia(&xy);
        for m in m24.iter().filter(|m| m.cpu > SPICKA_CPU) {
            r.spicky += 1;
            if let Some((c, _)) = m.cinnosti.iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
                match r.priciny_spiciek.iter_mut().find(|x| &x.0 == c) {
                    Some(x) => x.1 += 1,
                    None => r.priciny_spiciek.push((c.clone(), 1)),
                }
            }
        }
        r.priciny_spiciek.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut body: Vec<(f64, f64, Option<f64>, f64)> =
            m24.iter().map(|m| (-(vek(m) as f64) / 3600.0, m.cpu, m.teplota, m.siet_kb)).collect();
        body.sort_by(|a, b| a.0.total_cmp(&b.0));
        r.body_24h = body;
    }
    if !m7.is_empty() {
        // na deň: súčet za 7 dní / dni s meraním (celé dni = 1440 minút)
        let dni = (m7.len() as f64 / 1440.0).max(1.0 / 24.0);
        r.zapis_mb_den = m7.iter().map(|m| m.zapis_kb).sum::<f64>() / 1024.0 / dni;
        r.siet_mb_den = m7.iter().map(|m| m.siet_kb).sum::<f64>() / 1024.0 / dni;
        r.pamat_min_mb = m7.iter().filter_map(|m| m.pamat_volna_mb).reduce(f64::min);
    }
    r
}

/// Číslo s čiarkou na `n` miest.
fn c(v: f64, n: usize) -> String {
    format!("{v:.n$}").replace('.', ",")
}

/// Zhrnutie pre človeka (3–6 viet) a odporúčania „Dá sa zlepšiť“ podľa pravidiel s prahmi vyššie.
pub fn zhrnutie(r: &Rozbor) -> (Vec<String>, Vec<String>) {
    let mut vety = Vec::new();
    let mut zlepsit = Vec::new();
    if r.minut_24h == 0 && r.minut_7d == 0 {
        return (vec!["Zatiaľ bez údajov – server ich začne zapisovať po aktualizácii.".into()], zlepsit);
    }
    let namaha = if r.namaha_24h.is_empty() { &r.namaha_7d } else { &r.namaha_24h };
    match namaha.first() {
        Some(n) if n.ms > 0.0 => {
            let mut t = format!(
                "Najviac námahy: {} ({} % času procesora zberača)",
                nazov_cinnosti(&n.cinnost),
                c(n.podiel, 0)
            );
            if let Some(d) = namaha.get(1).filter(|d| d.ms > 0.0) {
                t += &format!(", potom {} ({} %)", nazov_cinnosti(&d.cinnost), c(d.podiel, 0));
            }
            vety.push(t + ".");
        }
        _ => vety.push("Zberač na serveri takmer nepracoval (čas procesora činností 0).".into()),
    }
    if r.minut_24h > 0 {
        let stav = if r.cpu_priemer < ODPOCIVA_CPU {
            "server väčšinou odpočíva"
        } else {
            "server je priebežne vyťažený"
        };
        vety.push(format!(
            "Vyťaženie procesora za 24 h: priemer {} %, najviac {} % – {stav}.",
            c(r.cpu_priemer, 1),
            c(r.cpu_max, 0)
        ));
        if r.spicky > 0 {
            let pricina = r
                .priciny_spiciek
                .first()
                .map_or(String::new(), |p| format!(", najčastejšie {}", nazov_cinnosti(&p.0)));
            vety.push(format!("Špičky nad {} %: {} min{pricina}.", c(SPICKA_CPU, 0), r.spicky));
        }
    }
    if let Some(tmax) = r.teplota_max {
        let pasmo = if tmax < crate::farby::TEPLA_C {
            "chladný"
        } else if tmax < crate::farby::CIEL_C {
            "mierne teplý"
        } else if tmax < crate::farby::STROP_C {
            "teplý – nad cieľom 60 °C"
        } else {
            "prehrieva sa – nad stropom 70 °C"
        };
        let suvis = match r.korelacia {
            Some(k) if k >= KORELACIA_SILNA => format!("Teplota sleduje záťaž (r = {}), ", c(k, 2)),
            Some(k) => format!("Teplota so záťažou takmer nesúvisí (r = {}), ", c(k, 2)),
            None => "Teplota: ".into(),
        };
        vety.push(format!("{suvis}najviac {} °C – {pasmo}.", c(tmax, 0)));
    }
    if r.minut_7d > 0 {
        vety.push(format!(
            "Karta: {} MB zápisu za deň, sieť {} MB za deň{}.",
            c(r.zapis_mb_den, 1),
            c(r.siet_mb_den, 1),
            r.pamat_min_mb.map_or(String::new(), |p| format!(", voľnej pamäte najmenej {} MB", c(p, 0)))
        ));
    }
    // dá sa zlepšiť
    let podiel = |k: &str| namaha.iter().find(|n| n.cinnost == k).map_or(0.0, |n| n.podiel);
    if podiel("stahovanie") > STAHOVANIE_VELA {
        zlepsit.push("sťahovať z GitHubu len zmenené súbory (alebo menej často)".into());
    }
    if podiel("kratke_spojenia") > KRATKE_VELA {
        zlepsit.push("spájať správy krabičiek do menej spojení".into());
    }
    if r.iowait_priemer > IOWAIT_VELA {
        zlepsit.push(format!(
            "karta je úzke miesto (čakanie na kartu {} %) – menej zápisov alebo rýchlejšia karta",
            c(r.iowait_priemer, 1)
        ));
    }
    if r.zapis_mb_den > ZAPIS_VELA_MB_DEN {
        zlepsit.push("zapisovať na kartu menej (opotrebenie karty)".into());
    }
    if r.pamat_min_mb.is_some_and(|p| p < PAMAT_MALO_MB) {
        zlepsit.push("málo voľnej pamäte – skontrolovať, čo ju zaberá".into());
    }
    if r.teplota_max.is_some_and(|t| t >= crate::farby::CIEL_C) {
        zlepsit.push("lepšie chladenie servera (chladný systém: cieľ 60 °C)".into());
    }
    (vety, zlepsit)
}

#[cfg(test)]
mod skusky {
    use super::*;

    const DEN: &str = "# ORCHIDEA – dohľad servera zberača (R277): …\n\
        10:00 interval_s=60 cpu=2.0 uzivatel=1.0 jadro=1.0 iowait=0.2 zberac_ms=200 v_prenos=150 v_hlavne=50 \
        v_kratke_spojenia=0 klic_ms=10 jadro_ms=5 siet_prijate_kb=4 siet_odoslane_kb=2 karta_citanie_kb=0 \
        karta_zapis_kb=48 teplota=41.0 takt_mhz=600 pamat_volna_mb=412\n\
        nezmysel\n\
        10:01 cpu=35.0 iowait=0.4 v_stahovanie=25000 v_prenos=100 karta_zapis_kb=2048 teplota=47.5 pamat_volna_mb=380 siet_prijate_kb=9000\n\
        10:02 teplota=44.0 cpu=4.0 v_prenos=300 nove_pole=7 v_kratke_spojenia=100 karta_zapis_kb=48\n";

    #[test]
    fn riadky_dohladu() {
        let m = rozober_den((2026, 11, 29), DEN);
        assert_eq!(m.len(), 3);
        assert_eq!(m[0].cas, (2026, 11, 29, 10, 0, 0));
        assert_eq!((m[0].cpu, m[0].iowait, m[0].teplota, m[0].siet_kb), (2.0, 0.2, Some(41.0), 6.0));
        assert_eq!(
            m[0].cinnosti,
            vec![("prenos".into(), 150.0), ("hlavne".into(), 50.0), ("kratke_spojenia".into(), 0.0)]
        );
        // poradie polí a neznáme polia nevadia
        assert_eq!((m[2].teplota, m[2].cpu, m[2].interval_s), (Some(44.0), 4.0, 60.0));
        assert_eq!(rozober_riadok((2026, 1, 1), "25:00 cpu=1"), None);
        assert_eq!(den_suboru("2026-11-29.txt"), Some((2026, 11, 29)));
        assert_eq!(den_suboru("2026-13-29.txt"), None);
        assert_eq!(den_suboru("poznamky.txt"), None);
        assert_eq!(nazov_cinnosti("stahovanie"), "sťahovanie z GitHubu");
    }

    #[test]
    fn rozbor_a_zhrnutie() {
        let mut m = rozober_den((2026, 11, 29), DEN);
        // starší deň (mimo 24 h, v 7 dňoch)
        m.extend(rozober_den((2026, 11, 25), "12:00 cpu=1.0 v_prenos=1000 karta_zapis_kb=1024"));
        let r = rozbor(&m, (2026, 11, 29, 12, 0, 0));
        assert_eq!((r.minut_24h, r.minut_7d), (3, 4));
        assert_eq!(r.namaha_24h[0].cinnost, "stahovanie");
        assert!((r.namaha_24h[0].podiel - 100.0 * 25_000.0 / 25_700.0).abs() < 1e-9);
        assert_eq!(r.namaha_7d[0].cinnost, "stahovanie");
        assert_eq!(r.namaha_7d[1].cinnost, "prenos");
        assert!((r.cpu_priemer - 41.0 / 3.0).abs() < 1e-9);
        assert_eq!((r.cpu_max, r.spicky), (35.0, 1));
        assert_eq!(r.priciny_spiciek, vec![("stahovanie".into(), 1)]);
        assert_eq!(r.teplota_max, Some(47.5));
        assert_eq!(r.korelacia, None, "málo minút na koreláciu");
        assert_eq!(r.pamat_min_mb, Some(380.0));
        assert_eq!(r.body_24h.len(), 3);
        assert!((r.body_24h[0].0 + 2.0).abs() < 1e-9, "10:00 je 2 h pred 12:00");
        let (vety, zlepsit) = zhrnutie(&r);
        assert!(
            vety[0].starts_with("Najviac námahy: sťahovanie z GitHubu (97 % času procesora zberača)"),
            "{vety:?}"
        );
        assert!(
            vety.iter().any(|v| v.contains("Špičky nad 20 %: 1 min, najčastejšie sťahovanie z GitHubu")),
            "{vety:?}"
        );
        assert!(vety.iter().any(|v| v.contains("najviac 48 °C – chladný")), "{vety:?}");
        assert!((3..=6).contains(&vety.len()), "{vety:?}");
        assert_eq!(zlepsit, vec!["sťahovať z GitHubu len zmenené súbory (alebo menej často)".to_string()]);
        // prázdne
        let (v, z) = zhrnutie(&Rozbor::default());
        assert_eq!(v, vec!["Zatiaľ bez údajov – server ich začne zapisovať po aktualizácii.".to_string()]);
        assert!(z.is_empty());
    }

    #[test]
    fn korelacia_a_pravidla_zlepsenia() {
        let xy: Vec<(f64, f64)> = (0..20).map(|i| (f64::from(i), 40.0 + 0.5 * f64::from(i))).collect();
        assert!((korelacia(&xy).unwrap() - 1.0).abs() < 1e-9);
        let obratene: Vec<(f64, f64)> = xy.iter().map(|&(x, y)| (x, -y)).collect();
        assert!((korelacia(&obratene).unwrap() + 1.0).abs() < 1e-9);
        assert_eq!(korelacia(&vec![(1.0, 2.0); 20]), None, "nulový rozptyl");
        // horúci server s čakaním na kartu, veľa krátkych spojení, veľa zápisu, málo pamäte
        let minuty: Vec<Minuta> = (0..30)
            .map(|i| Minuta {
                cas: (2026, 11, 29, 11, i, 0),
                interval_s: 60.0,
                cpu: 10.0 + f64::from(i),
                iowait: 8.0,
                cinnosti: vec![("kratke_spojenia".into(), 600.0), ("prenos".into(), 400.0)],
                teplota: Some(55.0 + 0.3 * f64::from(i)),
                zapis_kb: 20_000.0,
                pamat_volna_mb: Some(80.0),
                ..Minuta::default()
            })
            .collect();
        let r = rozbor(&minuty, (2026, 11, 29, 12, 0, 0));
        assert!(r.korelacia.is_some_and(|k| k > 0.99));
        let (vety, zlepsit) = zhrnutie(&r);
        assert!(
            vety.iter().any(|v| v.starts_with("Teplota sleduje záťaž (r = 1,00), najviac 64 °C – teplý")),
            "{vety:?}"
        );
        for o in [
            "spájať správy",
            "karta je úzke miesto",
            "zapisovať na kartu menej",
            "málo voľnej pamäte",
            "lepšie chladenie",
        ] {
            assert!(zlepsit.iter().any(|z| z.contains(o)), "{o}: {zlepsit:?}");
        }
    }
}

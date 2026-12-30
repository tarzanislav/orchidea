//! Stránka servera zberača: čo robí, čo ho zamestnáva a posledných 24 hodín. Rozbor je spoločný so starým oknom
//! (`sklenik_merania::namaha`), tu sú len vety a čísla.

use crate::json::{des, fakt, obj, pole};
use crate::motor::{Obraz, Otvorene, Spojenie};
use crate::slova::{Miestny, cislo, hodiny, kedy, kedy_kratko, pocet, tisice, z_casu};
use orchidea_media::json::Json;
use sklenik_merania::namaha::{self, IOWAIT_VELA, KORELACIA_SILNA, PAMAT_MALO_MB, Rozbor, ZAPIS_VELA_MB_DEN};
use sklenik_merania::pocasie;

/// Koľko činností vypísať menom, ostatné sú „iné“.
const CINNOSTI: usize = 6;
/// Bod grafu je priemer (pri procesore najvyššia hodnota) piatich minút.
const KROK_GRAFU: usize = 5;

/// Karta „Beží bez prestávky“.
pub fn bezi_od(ot: &Otvorene, teraz: Miestny) -> Json {
    let Some(od) = ot.zbierka.server_spusteny else { return Json::Null };
    let h = (teraz - od).max(0) / 3600;
    let text = match h {
        0 => "menej ako hodinu".into(),
        1..48 => pocet(h as usize, "hodinu", "hodiny", "hodín"),
        _ => pocet((h / 24) as usize, "deň", "dni", "dní"),
    };
    obj(vec![("text", text.into()), ("pozn", format!("od {}", crate::slova::kedy_kratko(od, teraz)).into())])
}

pub fn obsah(ot: &mut Otvorene, o: &Obraz) -> Json {
    let minuty = ot.dohlad(o.teraz);
    let r = namaha::rozbor(&minuty, crate::slova::na_cas(o.teraz));
    if r.minut_7d == 0 {
        return obj(vec![("praca", Json::Null)]);
    }
    let zlepsit = namaha::zhrnutie(&r).1;
    let mut praca = praca(&r);
    if let Spojenie::Mlci(od) = o.spojenie {
        praca = format!("Posledné údaje sú z {}. {praca}", kedy_kratko(od, o.teraz));
    }
    obj(vec![
        ("praca", praca.into()),
        ("zlepsit", pole(zlepsit.into_iter().map(Json::from))),
        ("cinnosti", cinnosti(&r)),
        ("spolu", spolu(&r).into()),
        ("fakty", pole(podrobnosti(ot, &r, o.teraz))),
        ("graf", graf(&r)),
    ])
}

fn praca(r: &Rozbor) -> String {
    let mut vety = Vec::new();
    if r.minut_24h > 0 {
        let c = |x| cislo(x, 0);
        vety.push(format!(
            "{}: procesor je vyťažený priemerne na {} %, najviac na {} %.",
            if r.cpu_priemer < namaha::ODPOCIVA_CPU {
                "Server väčšinou odpočíva"
            } else {
                "Server má stále čo robiť"
            },
            c(r.cpu_priemer),
            c(r.cpu_max)
        ));
    }
    let n = if r.namaha_24h.is_empty() { &r.namaha_7d } else { &r.namaha_24h };
    if let Some(prva) = n.first().filter(|x| x.ms > 0.0) {
        vety.push(format!("Najviac práce mu dáva {}.", cinnost(&prva.cinnost)));
    }
    if let Some(t) = r.teplota_max {
        let t = cislo(t, 0);
        vety.push(match r.korelacia {
            Some(k) if k >= KORELACIA_SILNA => {
                format!("Teplota stúpa spolu so záťažou a neprekročila {t} °C.")
            }
            Some(_) => format!("Teplota so záťažou nesúvisí a neprekročila {t} °C."),
            None => format!("Teplota neprekročila {t} °C."),
        });
    }
    vety.join(" ")
}

/// Činnosť servera slovami vlastníka.
fn cinnost(k: &str) -> String {
    match k {
        "stahovanie" => "sťahovanie nových verzií".into(),
        "prenos" => "prenos ku krabičkám a počítaču".into(),
        "kratke_spojenia" => "krátke správy od krabičiek".into(),
        "pocasie" => "počasie".into(),
        k => namaha::nazov_cinnosti(k),
    }
}

fn cinnosti(r: &Rozbor) -> Json {
    let mut v: Vec<(String, f64)> = Vec::new();
    let mut ine = 0.0;
    for n in r.namaha_24h.iter().filter(|n| n.ms > 0.0) {
        if v.len() < CINNOSTI && n.cinnost != "ine" {
            v.push((cinnost(&n.cinnost), n.podiel))
        } else {
            ine += n.podiel
        }
    }
    if ine > 0.0 {
        v.push(("iné".into(), ine));
    }
    pole(v.into_iter().map(|(t, p)| obj(vec![("co", t.into()), ("podiel", des(p, 1))])))
}

fn spolu(r: &Rozbor) -> String {
    let min = r.namaha_24h.iter().map(|n| n.ms).sum::<f64>() / 60_000.0;
    format!(
        "Podiel z času procesora, ktorý zberač na serveri spotreboval za 24 hodín (spolu {} min).",
        cislo(min, if min < 10.0 { 1 } else { 0 })
    )
}

fn podrobnosti(ot: &Otvorene, r: &Rozbor, teraz: Miestny) -> Vec<Json> {
    let mut v = Vec::new();
    if r.minut_24h > 0 {
        let pozn = match r.priciny_spiciek.first() {
            Some((c, _)) => format!(
                "{} nad 20 %, najčastejšie {}",
                pocet(r.spicky, "minúta", "minúty", "minút"),
                cinnost(c)
            ),
            None => String::new(),
        };
        v.push(fakt(
            "Procesor za 24 h",
            Some("ok"),
            format!("priemer {} %, najviac {} %", cislo(r.cpu_priemer, 0), cislo(r.cpu_max, 0)),
            &pozn,
        ));
        v.push(fakt(
            "Čakanie na pamäťovú kartu",
            Some(if r.iowait_priemer > IOWAIT_VELA { "pozor" } else { "ok" }),
            format!("{} % času", cislo(r.iowait_priemer, 1)),
            "",
        ));
    }
    v.push(fakt(
        "Zápis na kartu",
        Some(if r.zapis_mb_den > ZAPIS_VELA_MB_DEN { "pozor" } else { "ok" }),
        format!("{} MB za deň", tisice(r.zapis_mb_den.round() as u64)),
        "šetrí kartu; pozor by bolo nad 500 MB",
    ));
    v.push(fakt("Prenos po sieti", None, format!("{} MB za deň", tisice(r.siet_mb_den.round() as u64)), ""));
    if let Some(p) = r.pamat_min_mb {
        v.push(fakt(
            "Voľná pamäť",
            Some(if p < PAMAT_MALO_MB { "pozor" } else { "ok" }),
            format!("najmenej {} MB za 7 dní", tisice(p.round() as u64)),
            "",
        ));
    }
    if let Some((den, p)) = pocasie::najnovsie(&ot.koren)
        && let Some(c) = sklenik_merania::prehlad::cas_z_textu(&format!("{den} {}", p.cas)).map(z_casu)
    {
        let kedy = if crate::slova::den(c) == crate::slova::den(teraz) {
            format!("o {}", hodiny(c))
        } else {
            kedy(c, teraz)
        };
        v.push(fakt("Počasie", None, "sťahuje päťkrát denne", &format!("naposledy {kedy}")));
    }
    v
}

/// Body za 24 hodín: [hodiny pred teraz (záporné), procesor %, °C, kB za minútu].
fn graf(r: &Rozbor) -> Json {
    pole(r.body_24h.chunks(KROK_GRAFU).map(|c| {
        let n = c.len() as f64;
        let tep: Vec<f64> = c.iter().filter_map(|b| b.2).collect();
        pole([
            des(c[c.len() - 1].0, 3),
            des(c.iter().map(|b| b.1).fold(0.0, f64::max), 1),
            des(tep.iter().sum::<f64>() / tep.len() as f64, 1),
            des(c.iter().map(|b| b.3).sum::<f64>() / n, 0),
        ])
    }))
}

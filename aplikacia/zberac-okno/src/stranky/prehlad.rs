//! Prehľad: jedna veta, čo treba urobiť, krabičky, dnešok, počasie a správa od vývoja.

use super::{mnozstvo, uloha};
use crate::json::{des, obj, pole, vol};
use crate::motor::{Obraz, Otvorene, Spojenie, kolko};
use crate::slova::{HODINA, Miestny, cislo, den, den_tyzdna, kedy, tvar, velke_prve, z_casu};
use crate::slova::{hodiny, trvanie};
use crate::stav::{Cinnost, Stav, Uloha};
use crate::udalosti::StavPokusu;
use orchidea_media::json::Json;
use sklenik_merania::pocasie::{self, posledny_cas};
use sklenik_merania::prehlad::cas_z_textu;
use std::collections::BTreeSet;

pub fn obsah(ot: &mut Otvorene, o: &Obraz, treba: &[Uloha], vediet: &[Uloha], skutocne: Miestny) -> Json {
    let (nadpis, veta) = verdikt(o, treba.len());
    obj(vec![
        ("nadpis", nadpis.into()),
        ("veta", veta.into()),
        ("treba", pole(treba.iter().map(uloha))),
        ("vediet", pole(vediet.iter().map(uloha))),
        ("dnes", dnes(ot, o)),
        ("pocasie", pocasie(ot, o, skutocne)),
        ("sprava", sprava(ot, skutocne)),
    ])
}

/// Jedna veta hore. „Na vedomie“ ju nemení.
fn verdikt(o: &Obraz, treba: usize) -> (String, String) {
    let bezia = o.krabicky.iter().filter(|k| k.zije()).count();
    let vypnute = kolko(&o.krabicky, |s| s == Stav::Vypnuta);
    let ticho = kolko(&o.krabicky, |s| s == Stav::Neozyva);
    let mut zvysok = format!("{} {}", mnozstvo(bezia), tvar(bezia, "beží", "bežia", "beží"));
    if vypnute > 0 {
        zvysok += &format!(", {vypnute} {}", tvar(vypnute, "je vypnutá", "sú vypnuté", "je vypnutých"));
    }
    if ticho > 0 {
        zvysok += &format!(", {ticho} {}", tvar(ticho, "sa neozýva", "sa neozývajú", "sa neozýva"));
    }
    zvysok += ".";
    if treba > 0 {
        let (h, p) = match treba {
            1 => ("Jedna vec potrebuje tvoju pozornosť".to_string(), "Je vypísaná"),
            2..=4 => (format!("{treba} veci potrebujú tvoju pozornosť"), "Sú vypísané"),
            _ => (format!("{treba} vecí potrebuje tvoju pozornosť"), "Sú vypísané"),
        };
        return (h, format!("{p} nižšie aj s tým, čo urobiť. Inak: {zvysok}"));
    }
    let zvysok = velke_prve(&zvysok);
    if let Spojenie::Mlci(_) = o.spojenie {
        return (
            "Server zberača neodpovedá".into(),
            format!("Tento počítač ho zastupuje, údaje sa nestrácajú. {zvysok}"),
        );
    }
    ("Všetko je v poriadku".into(), format!("{zvysok} Nemusíš robiť nič."))
}

fn dnes(ot: &mut Otvorene, o: &Obraz) -> Json {
    let je_dnes = |t: Miestny| den(t) == den(o.teraz);
    let (mut merani, mut dokoncenych) = (0, 0);
    for z in super::merane(ot, o) {
        for m in ot.merania.krabicky(&ot.koren, &z).iter().rev().take_while(|m| je_dnes(z_casu(m.zaciatok))) {
            merani += 1;
            dokoncenych += usize::from(m.hotove.is_some());
        }
    }
    let nove: BTreeSet<u32> = ot
        .zbierka
        .pokusy
        .iter()
        .filter(|p| p.stav == StavPokusu::Hotovy && je_dnes(p.kedy))
        .map(|p| p.c)
        .collect();
    let mut hralo: f64 =
        ot.zbierka.krabice.values().flat_map(|k| &k.prehrate).filter(|p| je_dnes(p.0)).map(|p| p.1).sum();
    hralo +=
        o.krabicky.iter().map(|k| if let Cinnost::Hra { s, .. } = k.cinnost { s } else { 0.0 }).sum::<f64>();
    let polozka = |cislo: String, text: String| obj(vec![("cislo", cislo.into()), ("text", text.into())]);
    pole([
        polozka(
            merani.to_string(),
            format!(
                "{}, z toho {dokoncenych} {}",
                tvar(merani, "meranie", "merania", "meraní"),
                tvar(dokoncenych, "dokončené", "dokončené", "dokončených")
            ),
        ),
        polozka(
            nove.len().to_string(),
            format!(
                "{} novú verziu",
                tvar(nove.len(), "krabička dostala", "krabičky dostali", "krabičiek dostalo")
            ),
        ),
        polozka(if hralo < 60.0 { "0 min".into() } else { trvanie(hralo) }, "prehrávania spolu".into()),
    ])
}

/// Ikona počasia podľa kódu WMO.
fn ikona(kod: Option<u8>) -> &'static str {
    match kod {
        Some(0..=2) => "slnko",
        Some(71..=77 | 85 | 86) => "sneh",
        _ => "oblak",
    }
}

fn pocasie(ot: &Otvorene, o: &Obraz, skutocne: Miestny) -> Json {
    let Some((d, p)) = pocasie::najnovsie(&ot.koren) else { return Json::Null };
    let Some(stiahnute) = cas_z_textu(&format!("{d} {}", p.cas)).map(z_casu) else { return Json::Null };
    let kod = |k: Option<u8>| k.map_or("–", pocasie::popis_kodu);
    // päťkrát denne; vynechaný čas znamená, že server nesťahuje
    let ocakavany = {
        let (dni, i) =
            posledny_cas(den(skutocne), (skutocne / HODINA % 24) as u32, (skutocne / 60 % 60) as u32);
        dni * 24 * HODINA + i64::from(sklenik_korene::pocasie::CASY[i].0) * HODINA
    };
    let stare =
        !matches!(o.spojenie, Spojenie::Ok) || (stiahnute < ocakavany && skutocne - ocakavany > HODINA);
    let mut detail = Vec::new();
    if let Some(v) = p.teraz.vietor_kmh {
        detail.push(format!("vietor {} km/h", cislo(v, 0)));
    }
    if let Some(v) = p.teraz.vlhkost {
        detail.push(format!("vlhkosť {} %", cislo(v, 0)));
    }
    let dni = p.dni.iter().filter_map(|d| {
        let kedy = z_casu(cas_z_textu(&format!("{} 00:00", d.datum))?);
        let rozdiel = den(kedy) - den(skutocne);
        (rozdiel >= 0).then(|| {
            obj(vec![
                ("den", if rozdiel == 0 { "dnes" } else { den_tyzdna(kedy) }.into()),
                ("text", kod(d.kod).into()),
                (
                    "teploty",
                    vol(d.min.zip(d.max).map(|(a, b)| format!("{} až {} °C", cislo(a, 0), cislo(b, 0)))),
                ),
            ])
        })
    });
    obj(vec![
        (
            "cas",
            if den(stiahnute) == den(skutocne) { hodiny(stiahnute) } else { kedy(stiahnute, skutocne) }
                .into(),
        ),
        ("stare", stare.into()),
        ("ikona", ikona(p.teraz.kod).into()),
        ("teplota", p.teraz.teplota.map_or(Json::Null, |t| cislo(t, 0).into())),
        ("text", kod(p.teraz.kod).into()),
        ("detail", detail.join(" · ").into()),
        ("dni", pole(dni.take(3))),
    ])
}

/// Najnovšia správa z priečinka `_suhrn` (`RRRR-MM-DD HH-MM.txt`), riadok po riadku.
fn sprava(ot: &Otvorene, skutocne: Miestny) -> Json {
    let najnovsi = std::fs::read_dir(ot.koren.join("_suhrn"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .max();
    let Some(p) = najnovsi else { return Json::Null };
    let meno = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let cas = meno.get(..16).and_then(|m| cas_z_textu(&format!("{}:{}", &m[..13], &m[14..]))).map(z_casu);
    let text: String = std::fs::read_to_string(&p).unwrap_or_default().chars().take(4000).collect();
    let riadky: Vec<Json> = text
        .lines()
        .map(|r| r.trim().trim_start_matches(['-', '•', '*', '–', '·']).trim())
        .filter(|r| r.chars().any(char::is_alphanumeric))
        .map(Json::from)
        .collect();
    if riadky.is_empty() {
        return Json::Null;
    }
    obj(vec![("kedy", vol(cas.map(|c| kedy(c, skutocne)))), ("riadky", Json::Pole(riadky))])
}

/// Teplota ako číslo na zobrazenie.
pub(super) fn teplota(t: Option<f64>) -> Json {
    t.map_or(Json::Null, |t| des(t.round(), 0))
}

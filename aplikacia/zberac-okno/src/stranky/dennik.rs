//! Denník: jeden zoznam zo servera aj z tohto počítača, od najnovšieho. „Pre vývoj“ sú technické záznamy, nie úlohy.

use super::vcera;
use crate::json::{obj, pole, vol};
use crate::motor::{Obraz, Otvorene};
use crate::slova::{Miestny, cislo, den, dlhy_datum, pocet, velke_prve, z_casu};
use crate::udalosti::{Druh, Zaznam, cas_zaznamu};
use orchidea_media::json::Json;
use sklenik_merania::prehlad::bez_diakritiky;

/// Najviac riadkov naraz; ďalšie nájde hľadanie.
const NAJVIAC: usize = 300;
/// Záznam o konci merania a jeho výsledok patria k sebe, keď sú od seba najviac toľko sekúnd.
const PRI_SEBE: i64 = 15 * 60;

/// Čo človek v Denníku hľadá.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Vyber {
    pub druh: Option<Druh>,
    pub krabicka: Option<u32>,
    pub hladaj: String,
}

pub fn obsah(ot: &mut Otvorene, o: &Obraz, v: &Vyber) -> Json {
    let h = bez_diakritiky(v.hladaj.trim());
    let od = vcera(o.teraz);
    let vsetky: Vec<Zaznam> = ot.zbierka.zaznamy.iter().filter(|z| z.kedy >= od).cloned().collect();
    let mut vybrane = Vec::new();
    let mut pocet_vybranych = 0;
    for z in vsetky.iter().rev() {
        if v.druh.is_some_and(|d| d != z.druh) || v.krabicka.is_some_and(|c| Some(c) != z.c) {
            continue;
        }
        let mut text = ot.verzie.dosad(&z.text);
        if z.druh == Druh::Meranie && z.znak == "ok" {
            text = vysledok_merania(ot, z).unwrap_or(text);
        }
        let cas = cas_zaznamu(z.kedy);
        if !h.is_empty() && !bez_diakritiky(&format!("{text} {cas}")).contains(&h) {
            continue;
        }
        pocet_vybranych += 1;
        if vybrane.len() < NAJVIAC {
            vybrane.push((z, cas, text));
        }
    }
    let riadky = vybrane.iter().map(|(z, cas, text)| {
        obj(vec![
            ("den", nazov_dna(z.kedy, o.teraz).into()),
            ("cas", cas.as_str().into()),
            ("c", vol(z.c)),
            ("znak", z.znak.into()),
            ("text", text.as_str().into()),
            ("vyvoj", (z.druh == Druh::Vyvoj).into()),
            ("kolkokrat", z.kolkokrat.into()),
        ])
    });
    obj(vec![
        ("riadky", pole(riadky)),
        ("prazdny", vsetky.is_empty().into()),
        ("bez_krabiciek", o.krabicky.is_empty().into()),
        (
            "pozn",
            format!(
                "Zobrazených {} z {} za posledné dva dni. Staršie záznamy a všetky merané hodnoty sú v priečinku meraní.",
                pocet_vybranych.min(NAJVIAC),
                pocet(vsetky.len(), "záznamu", "záznamov", "záznamov")
            )
            .into(),
        ),
    ])
}

fn nazov_dna(t: Miestny, teraz: Miestny) -> String {
    let d = dlhy_datum(t);
    match den(teraz) - den(t) {
        0 => format!("Dnes, {d}"),
        1 => format!("Včera, {d}"),
        _ => velke_prve(&d),
    }
}

/// „Meranie dokončené: Vynikajúce, najviac 59 °C.“
fn vysledok_merania(ot: &mut Otvorene, z: &Zaznam) -> Option<String> {
    let zar = ot.zbierka.zoznam.iter().find(|x| Some(x.cislo) == z.c).cloned()?;
    let m = ot
        .merania
        .krabicky(&ot.koren, &zar)
        .into_iter()
        .filter(|m| m.hotove.is_some_and(|h| (z_casu(h) - z.kedy).abs() <= PRI_SEBE))
        .min_by_key(|m| m.hotove.map(|h| (z_casu(h) - z.kedy).abs()))?;
    let x = super::zmerane(ot, &zar, m);
    let tep = x.v.najvyssia.map_or(String::new(), |t| format!(", najviac {} °C", cislo(t, 0)));
    Some(format!("Meranie dokončené: {}{tep}.", x.znamka()?.0))
}

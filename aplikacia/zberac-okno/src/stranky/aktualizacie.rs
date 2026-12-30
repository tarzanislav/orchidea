//! Aktualizácie: kto má akú verziu, posledné aktualizácie, zberač na tomto počítači, zapísané karty a stiahnuté obrazy.

use super::{ma_najnovsiu, z_poctu};
use crate::json::{fakt, obj, pole, vol};
use crate::motor::{Obraz, Otvorene, Spojenie};
use crate::slova::{HODINA, Miestny, datum, hodiny, kedy, pred, velkost, z_casu};
use crate::stav::{Cinnost, Krabicka, Stav};
use crate::udalosti::{Pokus, StavPokusu};
use orchidea_media::json::Json;
use sklenik_merania::obrazy;
use sklenik_merania::prehlad::{self, ZapisanaKarta, miestny};
use std::path::Path;

const POSLEDNYCH: usize = 10;
const KARIET: usize = 8;

pub fn obsah(ot: &Otvorene, o: &Obraz, nastavenia: &Path) -> Json {
    let krabicky = pole(o.krabicky.iter().map(|k| {
        let (znak, text) = stav_verzie(ot, o, k);
        obj(vec![
            ("c", k.c.into()),
            ("verzia", vol(k.verzia.as_deref().map(|v| ot.verzie.text(v)))),
            ("znak", znak.into()),
            ("text", text.into()),
        ])
    }));
    let najnovsiu = o.krabicky.iter().filter(|k| ma_najnovsiu(ot, o, k)).count();
    let pocet = o.nova.as_deref().filter(|_| !o.krabicky.is_empty()).map(|n| {
        format!(
            "{najnovsiu} {} {} najnovšiu {}",
            z_poctu(o.krabicky.len()),
            if (2..=4).contains(&najnovsiu) { "majú" } else { "má" },
            ot.verzie.text(n)
        )
    });
    let skusobna = ot
        .zbierka
        .skusobna
        .as_ref()
        .map_or("jedna skúšobná krabička".into(), |s| format!("skúšobná krabička {:02}", s.1));
    obj(vec![
        ("krabicky", krabicky),
        ("pocet", vol(pocet)),
        (
            "pozn",
            format!(
                "Novú verziu dostane najprv {skusobna}. Keď po reštarte potvrdí, že beží, dostanú ju ostatné."
            )
            .into(),
        ),
        ("pocitac", pocitac(ot, o)),
        ("posledne", pole(riadky(ot, o, None, POSLEDNYCH))),
        ("karty", karty(nastavenia, o.teraz)),
        ("obrazy", obrazy_kariet(ot, o.teraz)),
    ])
}

fn stav_verzie(ot: &Otvorene, o: &Obraz, k: &Krabicka) -> (&'static str, &'static str) {
    if ma_najnovsiu(ot, o, k) {
        return ("ok", "Najnovšia");
    }
    match (&k.cinnost, k.stav) {
        _ if k.verzia.is_none() => ("info", "Zatiaľ neznáma"),
        (Cinnost::Aktualizuje(_), _) => match ot.pokus(k.c).map(|p| p.stav) {
            Some(StavPokusu::Pripraveny) => ("pracuje", "Reštartuje sa"),
            _ => ("pracuje", "Sťahuje"),
        },
        (_, Stav::Vypnuta) => ("vypnuta", "Po zapnutí"),
        (_, Stav::Neozyva) => ("neozyva", "Čaká, kým sa ozve"),
        _ => ("pracuje", "Na rade"),
    }
}

/// Posledné aktualizácie, najnovšie hore. Ponuka, ktorú krabička ešte nezačala sťahovať, aktualizáciou nie je.
pub fn riadky(ot: &Otvorene, o: &Obraz, c: Option<u32>, najviac: usize) -> Vec<Json> {
    let vsetky = &ot.zbierka.pokusy;
    let mut v: Vec<(usize, &Pokus)> = vsetky
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            let dalsi = vsetky[i + 1..].iter().any(|x| x.c == p.c);
            let nedokonceny = matches!(p.stav, StavPokusu::Stahuje | StavPokusu::Pripraveny);
            c.is_none_or(|c| c == p.c) && p.stav != StavPokusu::Ponuknuty && !(nedokonceny && dalsi)
        })
        .collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1.kedy));
    v.into_iter().take(najviac).map(|(i, p)| riadok(ot, o, p, &vsetky[..i])).collect()
}

fn riadok(ot: &Otvorene, o: &Obraz, p: &Pokus, predosle: &[Pokus]) -> Json {
    let prebieha = o.teraz - p.kedy < HODINA;
    let (znak, slovo, mut pozn) = match p.stav {
        StavPokusu::Stahuje if prebieha => ("pracuje", "Sťahuje", String::new()),
        StavPokusu::Pripraveny if prebieha => ("pracuje", "Reštartuje sa", String::new()),
        StavPokusu::Hotovy => ("ok", "Hotová", String::new()),
        StavPokusu::Zlyhal if p.bez_miesta => ("info", "Nepodarila sa", "na karte nie je dosť miesta".into()),
        StavPokusu::Zlyhal => (
            "info",
            "Nepodarila sa",
            "krabička ostala pri pôvodnej verzii a skúsi to znova – nič netreba".into(),
        ),
        _ => ("info", "Nedokončená", "krabička sa odvtedy neozvala".into()),
    };
    if p.stav == StavPokusu::Hotovy {
        let druhy = predosle.iter().any(|x| x.c == p.c && x.na == p.na && x.stav == StavPokusu::Zlyhal);
        if ot.zbierka.server_c() == Some(p.c) {
            pozn = "server zberača".into();
        } else if ot.zbierka.skusobna.as_ref().is_some_and(|s| s.1 == p.c && s.0 == p.na) {
            pozn = "skúšobná krabička – dostáva verziu prvá".into();
        } else if druhy {
            pozn = "na druhý pokus".into();
        }
    }
    let mut detail = Vec::new();
    if !p.z.is_empty() {
        detail.push(format!("predtým {}", ot.verzie.text(&p.z)));
    }
    detail.extend((!pozn.is_empty()).then_some(pozn));
    obj(vec![
        ("c", p.c.into()),
        ("kedy", kedy(p.kedy, o.teraz).into()),
        ("na", ot.verzie.text(&p.na).into()),
        ("detail", detail.join(" · ").into()),
        ("znak", znak.into()),
        ("text", slovo.into()),
    ])
}

fn pocitac(ot: &Otvorene, o: &Obraz) -> Json {
    let pc = &ot.zbierka.pc;
    let nova = o.okolie.nova_verzia.as_ref();
    let mut v = Vec::new();
    if let Some((_, verzia)) = &pc.spusteny {
        let pozn = nova.map_or("najnovšia".into(), |n| format!("novšia {} je pripravená", n.0));
        v.push(fakt("Verzia", None, ot.verzie.text(verzia), &pozn));
    }
    let server = o.okolie.server_c.map_or("server".into(), |c| format!("server {c:02}"));
    v.push(match o.spojenie {
        Spojenie::Ok => fakt(
            "Úloha",
            Some("ok"),
            "záloha servera",
            &format!("krabičkám odpovedá {server}; tento počítač má kópiu všetkých údajov"),
        ),
        Spojenie::Mlci(_) => {
            fakt("Úloha", Some("pozor"), "zastupuje server", "krabičkám teraz odpovedá tento počítač")
        }
        Spojenie::Nikdy => fakt("Úloha", Some("ok"), "zbiera údaje", "krabičkám odpovedá tento počítač"),
        Spojenie::ZberacNebezi(_) => fakt("Úloha", Some("pozor"), "nebeží", "údaje sem teraz neprichádzajú"),
    });
    if let Some(t) = pc.vymena {
        let mlci = matches!(o.spojenie, Spojenie::Mlci(_));
        let hodnota = if mlci {
            format!("{}, {}", crate::slova::o_kedy(t, o.teraz), pred(t, o.teraz))
        } else {
            pred(t, o.teraz)
        };
        let znak = if mlci { "pozor" } else { "ok" };
        v.push(fakt("Posledná výmena údajov so serverom", Some(znak), hodnota, ""));
    }
    if let Some((od, _)) = pc.spusteny.as_ref().filter(|_| !matches!(o.spojenie, Spojenie::ZberacNebezi(_))) {
        v.push(fakt("Beží od", None, kedy(*od, o.teraz), ""));
    }
    obj(vec![
        ("fakty", pole(v)),
        (
            "nova",
            vol(nova.map(|n| {
                let d =
                    n.1.filter(|d| *d > o.teraz)
                        .map_or(String::new(), |d| format!(", najneskôr o {}", hodiny(d)));
                format!("Inak sa nainštaluje sama, keď s počítačom nepracuješ{d}.")
            })),
        ),
    ])
}

/// Karty zapísané programom ORCHIDEA Zapisovač na tomto počítači.
fn karty(nastavenia: &Path, teraz: Miestny) -> Json {
    let text = prehlad::citaj_koniec(&nastavenia.join(prehlad::ZAPISANE), 1 << 20).unwrap_or_default();
    pole(prehlad::citaj_zapisane(&text).iter().take(KARIET).map(|k| karta(k, teraz)))
}

fn karta(k: &ZapisanaKarta, teraz: Miestny) -> Json {
    let t = z_casu(miestny(k.cas_unix));
    let kedy = if teraz - t < 300 * crate::slova::DEN {
        format!("{} {}", datum(t), hodiny(t))
    } else {
        kedy(t, teraz)
    };
    let bez_miesta = k.druhy_oddiel.starts_with("nie");
    let mut pozn = format!("obraz {}", k.obraz);
    if bez_miesta {
        pozn += " · nastavenia ostali v prvej časti karty, krabička funguje";
    }
    // staršie riadky o druhej časti karty nehovoria nič
    let stav = match k.druhy_oddiel.as_str() {
        "" => Json::Null,
        _ if bez_miesta => obj(vec![("znak", "pozor".into()), ("text", "Bez miesta na nastavenia".into())]),
        _ => obj(vec![("znak", "ok".into()), ("text", "V poriadku".into())]),
    };
    obj(vec![
        ("kedy", kedy.into()),
        ("disk", nazov_disku(&k.disk).into()),
        ("meno", vol(Some(k.meno.as_str()).filter(|m| !m.is_empty() && *m != "–"))),
        ("pozn", pozn.into()),
        ("stav", stav),
    ])
}

/// „SD karta 62,3 GB“, „USB kľúč 7,5 GB“
fn nazov_disku(disk: &str) -> String {
    let t = prehlad::popis_disku(disk);
    let casti: Vec<&str> = t.split(" · ").collect();
    match casti[..] {
        [a, v] if a.starts_with("SD karta") => format!("SD karta {v}"),
        [_, "USB", v] => format!("USB kľúč {v}"),
        _ => t,
    }
}

fn obrazy_kariet(ot: &Otvorene, teraz: Miestny) -> Json {
    let kde = obrazy::priecinok_obrazov(&ot.koren);
    let v: Vec<Json> = [(true, "Stabilný"), (false, "Skúšobný")]
        .into_iter()
        .filter_map(|(stabilny, meno)| {
            let (d, p) = obrazy::najnovsi(&kde, stabilny)?;
            let popis = std::fs::read_to_string(d.join("popis.txt")).unwrap_or_default();
            let stiahnuty = popis
                .lines()
                .find_map(|r| r.strip_prefix("stiahnute="))
                .and_then(prehlad::cas_z_textu)
                .map_or("stiahnutý".into(), |c| format!("stiahnutý {}", kedy(z_casu(c), teraz)));
            let t = z_casu(miestny(p.cas_s));
            Some(fakt(
                meno,
                Some("ok"),
                format!("{} {} · {}", datum(t), hodiny(t), velkost(p.velkost)),
                &format!("{stiahnuty}, odtlačok overený"),
            ))
        })
        .collect();
    if v.is_empty() { Json::Null } else { Json::Pole(v) }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn disky_a_pocty() {
        assert_eq!(nazov_disku("4 (Generic STORAGE DEVICE, USB, 62.3 GB)"), "SD karta 62,3 GB");
        assert_eq!(nazov_disku("3 (Skúšobný disk, USB, 32,0 GB)"), "USB kľúč 32,0 GB");
        assert_eq!(nazov_disku("nič"), "nič");
        for (n, t) in [
            (1, "z 1"),
            (3, "z 3"),
            (4, "zo 4"),
            (5, "z 5"),
            (7, "zo 7"),
            (12, "z 12"),
            (14, "zo 14"),
            (45, "zo 45"),
        ] {
            assert_eq!(z_poctu(n), t);
        }
    }
}

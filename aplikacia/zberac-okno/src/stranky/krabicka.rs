//! Stránka jednej krabičky: teplota, verzia, posledné prehrávanie, rýchlosť, posledné meranie a jej aktualizácie.

use super::prehlad::teplota;
use super::{Zmerane, dlazdica, ma_najnovsiu, po_dnoch, posledne_meranie, server};
use crate::json::{fakt, obj, pole, vol};
use crate::merania::Vysledok;
use crate::motor::{Obraz, Otvorene};
use crate::slova::{Miestny, ako_dlho, cislo, kedy, pocet, pred, trvanie, z_casu};
use crate::stav::{Cinnost, Krabicka, Stav, Zasah};
use crate::udalosti::{Krabica, co_hra, od_kedy};
use orchidea_media::json::Json;
use sklenik_merania::beh::{self, Koniec, Prehravanie, StavKrabicky, Zdroj, Znacka};
use sklenik_merania::farby::{CIEL_C, STROP_C};
use sklenik_merania::prehlad::FILM_OBR_S;

/// Červená patrí úlohám vlastníka, zlý technický výsledok je na tejto stránke jantárový.
fn znak(z: Znacka) -> Option<&'static str> {
    match z {
        Znacka::Nic => None,
        Znacka::Dobre => Some("ok"),
        Znacka::Pozor | Znacka::Zle => Some("pozor"),
    }
}

/// Teplota oproti cieľu a stropu: (znak, vysvetlenie).
fn pasmo(t: f64) -> (&'static str, &'static str) {
    if t > STROP_C {
        ("zasah", "nad stropom 70 °C")
    } else if t > CIEL_C {
        ("pozor", "nad cieľom 60 °C, pod stropom 70 °C")
    } else {
        ("ok", "pod cieľom 60 °C")
    }
}

pub fn obsah(ot: &mut Otvorene, o: &Obraz, c: u32, nepouzivana: bool) -> Json {
    let Some(k) = o.krabicka(c) else { return Json::Null };
    let zar = ot.zbierka.zoznam.iter().find(|z| z.cislo == c).cloned();
    let kr = ot.zbierka.krabice.get(&c).cloned().unwrap_or_default();
    let posledna_teplota = k.tep.or(kr.teplota.map(|t| t.1));
    let zmerane = zar.filter(|_| !k.server).and_then(|z| Some((posledne_meranie(ot, &z)?, z)));
    let iskra = zmerane.as_ref().and_then(|(_, z)| {
        let u = ot.merania.grafy(&ot.koren, std::slice::from_ref(z), o.teraz, &[]);
        let r = u.najvyssie.first()?;
        Some(obj(vec![
            ("dni", pole(u.dni.iter().map(|d| Json::from(format!("{}. {}.", d.2, d.1))))),
            ("body", pole(po_dnoch(&r.body, u.dni.len()))),
        ]))
    });
    let zmerane = zmerane.map(|x| x.0);
    obj(vec![
        ("krabicka", dlazdica(ot, o, k)),
        ("oznam", oznam(k, o.teraz)),
        (
            "karty",
            obj(vec![
                ("teraz", k.zije().into()),
                ("teplota", teplota(posledna_teplota)),
                ("verzia", karta_verzie(ot, o, k)),
                ("ozvala", karta_kontaktu(k, o.teraz)),
                (
                    "posledna",
                    if k.server { server::bezi_od(ot, o.teraz) } else { karta_hodnotenia(zmerane.as_ref()) },
                ),
            ]),
        ),
        ("nepouzivana", if k.server { Json::Null } else { nepouzivana.into() }),
        ("hra", if k.server { Json::Null } else { hra(k, &kr, o.teraz) }),
        ("rychlost", if k.server { Json::Null } else { pole(rychlost(&kr.beh)) }),
        ("meranie", zmerane.map_or(Json::Null, |z| meranie(ot, &z, &kr.beh, o.teraz))),
        ("iskra", vol(iskra)),
        ("server", if k.server { server::obsah(ot, o) } else { Json::Null }),
        ("aktualizacie", pole(super::aktualizacie::riadky(ot, o, Some(c), 4))),
    ])
}

/// Pás pod menom, keď krabička nie je len v poriadku.
fn oznam(k: &Krabicka, teraz: Miestny) -> Json {
    let kedy_naposledy = k.posledna.map(|p| ako_dlho(p, teraz));
    let (druh, znak, nadpis, text) = match (k.stav, k.zasah) {
        (_, Some(Zasah::Prehrieva(t))) => (
            "cerveny",
            "zasah",
            format!("Prehrieva sa – {} °C, strop je 70 °C.", cislo(t, 0)),
            "Krabička si sama znížila výkon. Čo urobiť: skontroluj voľné vetracie otvory a miesto, kde stojí. Po \
             vychladnutí sa zmeria sama znova."
                .to_string(),
        ),
        (_, Some(Zasah::VyplaSa)) => (
            "cerveny",
            "zasah",
            "Vypla sa, aby sa neprehriala.".into(),
            "Čo urobiť: nechaj ju vychladnúť, uvoľni jej vetracie otvory a potom odpoj a znova zapoj napájanie.".into(),
        ),
        (_, Some(Zasah::PlnaKarta)) => (
            "cerveny",
            "zasah",
            "Nová verzia sa na jej kartu nezmestí.".into(),
            "Funguje ďalej pri staršej verzii. Čo urobiť: zapíš jej kartu nanovo v programe ORCHIDEA Zapisovač a \
             zaškrtni Zachovať nastavenia."
                .into(),
        ),
        (Stav::Vypnuta, _) => (
            "sivy",
            "vypnuta",
            match k.vypnuta_od {
                Some(v) if !k.nepouzivana => format!("Vypnutá {}.", od_kedy(v, teraz)),
                _ => "Označená ako nepoužívaná.".into(),
            },
            "To nie je chyba a nič netreba robiť. Po zapnutí sa ozve sama a dostane novšiu verziu. Nižšie sú posledné \
             údaje pred vypnutím."
                .into(),
        ),
        (Stav::Neozyva, _) if k.server => (
            "",
            "neozyva",
            k.posledna.map_or("Server neodpovedá.".into(), |p| format!("Server neodpovedá {}.", od_kedy(p, teraz))),
            format!(
                "Tento počítač ho zastupuje. Ak to trvá dlhšie ako hodinu, skontroluj napájanie a sieťový kábel \
                 krabičky {:02}.",
                k.c
            ),
        ),
        (Stav::Neozyva, _) => (
            "",
            "neozyva",
            kedy_naposledy.map_or("Zatiaľ sa neozvala.".into(), |d| format!("Neozýva sa {d}.")),
            "Ak si ju vypol, je to v poriadku – zapni prepínač „Teraz ju nepoužívam“. Ak má bežať, skontroluj napájanie \
             a sieťový kábel."
                .into(),
        ),
        _ => return Json::Null,
    };
    obj(vec![("druh", druh.into()), ("znak", znak.into()), ("nadpis", nadpis.into()), ("text", text.into())])
}

fn karta(text: String, pozn: String) -> Json {
    obj(vec![("text", text.into()), ("pozn", pozn.into())])
}

fn karta_verzie(ot: &Otvorene, o: &Obraz, k: &Krabicka) -> Json {
    let Some(v) = &k.verzia else { return Json::Null };
    let pozn = if ma_najnovsiu(ot, o, k) {
        "najnovšia".into()
    } else {
        let nova = o.nova.as_deref().map_or(String::new(), |n| format!(" {}", ot.verzie.text(n)));
        match k.cinnost {
            Cinnost::Aktualizuje(_) => format!("práve dostáva{nova}"),
            _ => format!("novšia{nova} čaká"),
        }
    };
    karta(ot.verzie.text(v), pozn)
}

fn karta_kontaktu(k: &Krabicka, teraz: Miestny) -> Json {
    let Some(p) = k.posledna else { return Json::Null };
    let pozn = if k.zije() { "pravidelne sa ozýva" } else { "ozýva sa, len keď je zapnutá" };
    karta(pred(p, teraz), pozn.into())
}

fn karta_hodnotenia(z: Option<&Zmerane>) -> Json {
    z.and_then(Zmerane::znamka).map_or(Json::Null, |(t, _)| karta(t.into(), "počíta sa automaticky".into()))
}

/// Posledné alebo práve bežiace prehrávanie.
fn hra(k: &Krabicka, kr: &Krabica, teraz: Miestny) -> Json {
    let Some(p) = &kr.beh.prehravanie else { return Json::Null };
    let bezi = matches!(k.cinnost, Cinnost::Hra { .. });
    let mut meta = vec![co_hra(p).to_string()];
    meta.extend(p.cas_s.map(trvanie));
    if !bezi {
        meta.push(kedy(z_casu(p.koniec.unwrap_or(p.od)), teraz));
    }
    if kr.robot {
        meta.push("skúšobný robot".into());
    }
    obj(vec![
        ("nadpis", if bezi { "Práve prehráva" } else { "Posledné prehrávanie" }.into()),
        ("meta", meta.join(" · ").into()),
        ("fakty", pole(fakty_prehravania(p))),
    ])
}

fn fakty_prehravania(p: &Prehravanie) -> Vec<Json> {
    let mut v = Vec::new();
    if let Some(podiel) = p.podiel_vynechanych() {
        v.push(if p.zobrazenych == 0 {
            fakt("Plynulosť obrazu", Some("pozor"), "obraz nebolo vidno", "")
        } else {
            fakt(
                "Plynulosť obrazu",
                znak(beh::znacka_vynechanych(podiel)),
                format!("{} % snímok zobrazených", cislo(100.0 - podiel * 100.0, 1)),
                &format!("vynechaných {} % – dobré je do 1 %", cislo(podiel * 100.0, 1)),
            )
        });
    }
    if let Some((lo, hi)) = p.teplota {
        let (z, pozn) = pasmo(hi);
        v.push(fakt(
            "Teplota pri prehrávaní",
            Some(z),
            format!("{} – {} °C", cislo(lo, 0), cislo(hi, 0)),
            pozn,
        ));
    }
    match (&p.chladne, &p.bez_chladneho) {
        (Some(c), _) => {
            let jadra = c.jadier_vsetkych.map_or(String::new(), |z| {
                format!(
                    ", {} {}",
                    pocet(c.jadra as usize, "jadro", "jadrá", "jadier"),
                    super::z_poctu(z as usize)
                )
            });
            let z = if c.zvyseni > 0 { "pozor" } else { "ok" };
            v.push(fakt(
                "Šetrenie výkonu",
                Some(z),
                format!("bežalo{jadra}"),
                if c.zvyseni > 0 {
                    "film nestíhal, krabička mu výkon pridala"
                } else {
                    "krabička spomalí procesor, kým film stíha – menej tepla"
                },
            ));
        }
        (None, Some(_)) => {
            let pozn = if p.dekoder.starts_with("sw-") {
                "video počíta procesor a potrebuje celý výkon"
            } else {
                ""
            };
            v.push(fakt("Šetrenie výkonu", None, "nebežalo", pozn));
        }
        (None, None) => {}
    }
    if let Some(ms) = p.osd_najviac_ms {
        let z = beh::znacka_osd(ms, p.snimka_ms());
        v.push(if z == Znacka::Dobre {
            fakt(
                "Nápisy na obraze",
                Some("ok"),
                "bez trhnutia",
                "čísla staníc, titulky a priebeh sa kreslili načas",
            )
        } else {
            fakt(
                "Nápisy na obraze",
                znak(z),
                "obraz pri nich mohol trhnúť",
                &format!("najdlhšie sa kreslili {ms} ms"),
            )
        });
    }
    if p.zdroj == Zdroj::Iptv {
        v.push(match p.ako_skoncila() {
            Koniec::Sama(_) => {
                fakt("Spojenie živej televízie", Some("pozor"), "prerušilo sa", "stanica skončila sama")
            }
            _ if p.obnov > 0 => fakt(
                "Spojenie živej televízie",
                Some("pozor"),
                format!("obnovené {}×", p.obnov),
                &format!(
                    "stanica po výpadku siete pokračovala sama, čakanie najviac {}",
                    trvanie(p.obnova_najdlhsie_ms as f64 / 1000.0)
                ),
            ),
            _ => fakt("Spojenie živej televízie", Some("ok"), "bez prerušenia", ""),
        });
    }
    v
}

fn rychlost(b: &StavKrabicky) -> Vec<Json> {
    let mut v = Vec::new();
    let mut pridaj = |co: &str, ms: u64, dobre: u64, zle: u64, predpona: &str| {
        let s = ms as f64 / 1000.0;
        let miest = if s < 0.095 { 2 } else { 1 };
        v.push(fakt(
            co,
            znak(beh::znacka_do(ms as f64, dobre as f64, zle as f64)),
            format!("{predpona}{} s", cislo(s, miest)),
            &format!("dobré je do {} s", cislo(dobre as f64 / 1000.0, 1)),
        ));
    };
    if let Some((_, _, ms)) = b.s3_otvorenie {
        pridaj("Otvorenie Kinovne", ms, beh::S3_DOBRE_MS, beh::S3_ZLE_MS, "");
    }
    if let Some((_, _, ms, _, _)) = b.iptv {
        pridaj("Zoznam staníc živej televízie", ms, beh::IPTV_DOBRE_MS, beh::IPTV_ZLE_MS, "");
    }
    if let Some(ms) = b.iptv_blokovany.map(|x| x.1).or(b.iptv.map(|x| x.4)) {
        pridaj("Reakcia na ovládač", ms, beh::BLOK_DOBRE_MS, beh::BLOK_ZLE_MS, "najviac ");
    }
    if let Some((_, (ms, _), _)) = b.plagaty {
        pridaj("Prvé plagáty filmov", ms, beh::PLAGAT_DOBRE_MS, beh::PLAGAT_ZLE_MS, "");
    }
    v
}

fn meranie(ot: &Otvorene, z: &Zmerane, b: &StavKrabicky, teraz: Miestny) -> Json {
    let kedy = kedy(z_casu(z.m.hotove.unwrap_or(z.m.zaciatok)), teraz);
    obj(vec![
        ("znamka", z.znamka_json()),
        ("meta", format!("{kedy} · verzia {}", ot.verzie.text(&z.m.verzia)).into()),
        ("preco", z.preco.as_str().into()),
        ("fakty", pole(fakty_merania(&z.v, b))),
        ("zaznam", z.m.zaznam.is_some().into()),
    ])
}

fn fakty_merania(m: &Vysledok, b: &StavKrabicky) -> Vec<Json> {
    let mut v = Vec::new();
    if let (Some(a), Some(z)) = (m.zaciatok, m.koniec) {
        v.push(fakt("Teplota: začiatok → koniec", None, format!("{} → {} °C", cislo(a, 0), cislo(z, 0)), ""));
    }
    if let Some(t) = m.najvyssia {
        let (z, pozn) = pasmo(t);
        v.push(fakt(
            "Najvyššia teplota",
            Some(z),
            format!("{} °C", cislo(t, 0)),
            pozn.split(',').next().unwrap_or(""),
        ));
    }
    if let Some(t) = m.ustalena {
        v.push(fakt("Ustálená teplota", None, format!("{} °C", cislo(t, 0)), ""));
    } else if m.neustalila {
        v.push(fakt("Ustálená teplota", None, "do konca merania sa neustálila", ""));
    }
    for (co, h, cela) in [("Video HEVC 1080p", m.hevc, "Full HD"), ("Video HEVC 720p", m.hevc720, "HD")] {
        if let Some(h) = h {
            let staci = h >= FILM_OBR_S;
            let pozn = match (staci, cela) {
                (false, _) => format!("film potrebuje 24 – {cela} bude trhať"),
                (true, "Full HD") => "film potrebuje 24".into(),
                _ => String::new(),
            };
            v.push(fakt(
                co,
                Some(if staci { "ok" } else { "pozor" }),
                format!("{} snímok za sekundu", cislo(h, 0)),
                &pozn,
            ));
        }
    }
    if let Some((a, b)) = m.h264 {
        let hodnota = if a == b {
            match b {
                1 => "skúška presná".into(),
                2..=4 => format!("všetky {b} skúšky presne"),
                _ => format!("všetkých {b} skúšok presne"),
            }
        } else {
            format!("presne {a} {} skúšok", super::z_poctu(b as usize))
        };
        let z = if a == b { "ok" } else { "pozor" };
        v.push(fakt("Video H.264", Some(z), hodnota, "prehráva ho čip krabičky, nie procesor"));
    } else if m.h264_nie_je {
        v.push(fakt("Video H.264", None, "čip ho na tejto krabičke zatiaľ neprehráva", ""));
    }
    if let Some(a) = &b.skuska_a6
        && let Some(podiel) = a.podiel_vynechanych()
    {
        let vidno = a.zobrazenych as f64 / a.dekodovanych.max(1) as f64;
        let (z, slovo) = match beh::znacka_vynechanych(podiel) {
            Znacka::Dobre if a.zobrazenych > 0 => ("ok", "plynulé"),
            Znacka::Pozor => ("pozor", "takmer plynulé"),
            _ => ("pozor", "trhalo sa"),
        };
        v.push(fakt(
            "Skúšobné prehrávanie filmu",
            Some(z),
            format!("{slovo}, {} % snímok", cislo(vidno * 100.0, 0)),
            "30 sekúnd filmu z karty pri každom meraní",
        ));
    }
    if let Some(p) = m.cpu {
        v.push(fakt("Vyťaženie procesora", None, format!("priemer {} %", cislo(p, 0)), ""));
    }
    if let Some(n) = m.vypadky_zvuku {
        let hodnota = if n == 0 {
            "bez výpadkov".into()
        } else {
            pocet(n as usize, "výpadok", "výpadky", "výpadkov")
        };
        v.push(fakt("Zvuk cez HDMI", Some(if n == 0 { "ok" } else { "pozor" }), hodnota, ""));
    }
    if let Some(t) = m.televizor {
        v.push(if t {
            fakt("Obraz cez HDMI", Some("ok"), "televízor rozpoznaný", "")
        } else {
            fakt(
                "Obraz cez HDMI",
                None,
                "zapojená náhrada televízora",
                "zástrčka, ktorá sa hlási ako televízor",
            )
        });
    }
    if let Some(n) = m.chyby {
        v.push(if n == 0 {
            fakt("Chyby systému", Some("ok"), "žiadne", "")
        } else {
            fakt("Chyby systému", Some("pozor"), n.to_string(), "sú v celom zázname, pozrie sa na ne vývoj")
        });
    }
    v
}

//! **Prevod položky na účet na sťahovanie** (H476). Položky návrhu a rozpracované sťahovania nesú čísla z katalógu
//! účtu na pozeranie (`stream_id`, `series_id`, id dielu). Účet na sťahovanie:
//!
//! - na **rovnakom serveri** (rovnaký hostiteľ a port) – čísla platia, použijú sa priamo,
//! - na **inom serveri** – zodpovedajúca položka sa nájde v katalógu účtu na sťahovanie (pamäť 12 h ako pri prvom
//!   účte, vlastný priečinok pamäte podľa odtlačku účtu): **film** podľa názvu (bez diakritiky, bez prípon kvality
//!   a jazyka – HD, 4K, SK, CZ …) a roka, **diel** podľa seriálu, série a čísla dielu, **stanica archívu** podľa
//!   `epg_channel_id`, inak podľa trvalého označenia stanice z katalógu Večernice (`orchidea_tvprogram::stanice`),
//!   inak podľa normalizovaného mena; stanica musí mať archív.
//!
//! Keď sa nenájde jednoznačne, vráti sa dôvod pre človeka ([`Neuspech`]) – rad skúsi ďalší účet. Prevod sa robí až
//! pri sťahovaní alebo sonde stôp, nie pri označovaní. Meno výsledného súboru ostáva podľa účtu na pozeranie (názov
//! a rok, seriál a diel, relácia) – mení sa len adresa.

use crate::katalog::{Katalog, StanicaKatalogu, diel, relacia};
use crate::rozpracovane::{Rozpracovane, Zdroj, film};
use crate::ucet::Ucet;
use lyra_iptv::bez_diakritiky;
use lyra_stiahnutie::{PlanStiahnutia, VolbyArchivu, plan_archivu, plan_dielu, plan_filmu};
use orchidea_tvprogram::{KatalogStanic, StanicaPoskytovatela};
use std::path::Path;

/// Prečo sa položka nedá stiahnuť týmto účtom (text pre človeka, bez adresy a hesla).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Neuspech {
    /// položka sa na účte nenašla (alebo nie jednoznačne)
    Nenaslo(String),
    /// účet odmietol prihlásenie alebo sieť zlyhala
    Chyba(String),
}

impl Neuspech {
    pub fn text(&self) -> &str {
        match self {
            Neuspech::Nenaslo(t) | Neuspech::Chyba(t) => t,
        }
    }
}

/// Slová, ktoré sa pri porovnaní názvov vynechajú (kvalita, jazyk, kodek).
const PRIPONY: [&str; 24] = [
    "hd", "fhd", "uhd", "sd", "4k", "8k", "1080p", "720p", "2160p", "480p", "hevc", "h264", "h265", "x264",
    "x265", "sk", "cz", "en", "eng", "multi", "dabing", "dab", "titulky", "tit",
];

/// Hostiteľ (malými písmenami) a port adresy servera (predvolený podľa schémy).
pub fn hostitel_port(server: &str) -> (String, u16) {
    let s = server.trim();
    let (schema, zvysok) = s.split_once("://").unwrap_or(("http", s));
    let hostitel = zvysok.split(['/', '?', '#']).next().unwrap_or("");
    let hostitel = hostitel.rsplit_once('@').map_or(hostitel, |x| x.1);
    let predvoleny = if schema.eq_ignore_ascii_case("https") { 443 } else { 80 };
    let (h, p) = match hostitel.strip_prefix('[') {
        // IPv6 v hranatých zátvorkách
        Some(z) => match z.split_once(']') {
            Some((h, r)) => (h, r.strip_prefix(':')),
            None => (z, None),
        },
        None => match hostitel.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (hostitel, None),
        },
    };
    (h.to_ascii_lowercase(), p.and_then(|p| p.parse().ok()).unwrap_or(predvoleny))
}

/// Sú dve adresy servera ten istý server (hostiteľ a port)?
pub fn rovnaky_server(a: &str, b: &str) -> bool {
    hostitel_port(a) == hostitel_port(b)
}

/// Normalizovaný názov (malé písmená bez diakritiky, slová bez prípon kvality a jazyka) a rok z názvu, ak tam bol.
pub fn normalizuj(nazov: &str) -> (String, Option<u32>) {
    let t: String =
        bez_diakritiky(nazov).chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    let mut rok = None;
    let slova: Vec<&str> = t
        .split_whitespace()
        .filter(|w| {
            if w.len() == 4
                && let Ok(r) = w.parse::<u32>()
                && (1900..=2100).contains(&r)
            {
                rok = Some(r);
                return false;
            }
            !PRIPONY.contains(w)
        })
        .collect();
    (slova.join(" "), rok)
}

/// Jediný kandidát, inak dôvod (žiadny / nejednoznačné); pri viacerých rozhodne presná zhoda mena.
fn jediny<'a, T>(
    v: Vec<&'a T>,
    meno: impl Fn(&T) -> &str,
    povodne: &str,
    co: &str,
) -> Result<&'a T, Neuspech> {
    match v.len() {
        0 => Err(Neuspech::Nenaslo(format!("{co} sa na účte na sťahovanie nenašiel"))),
        1 => Ok(v[0]),
        _ => {
            let p = bez_diakritiky(povodne.trim());
            let presne: Vec<&T> = v.iter().copied().filter(|x| bez_diakritiky(meno(x).trim()) == p).collect();
            if presne.len() == 1 {
                Ok(presne[0])
            } else {
                Err(Neuspech::Nenaslo(format!(
                    "{co} je na účte na sťahovanie viackrát – nedá sa vybrať jednoznačne"
                )))
            }
        }
    }
}

fn chyba(e: lyra_iptv::Chyba) -> Neuspech {
    Neuspech::Chyba(crate::rozhranie::text_chyby(&e))
}

/// Kľúč plánu pre účet na sťahovanie: iný účet = iný kontrolný súčet stavu (rozpracované iným účtom sa
/// nepokračuje, začne sa znova).
fn s_uctom(mut p: PlanStiahnutia, kluc: &str, ucet: &Ucet) -> PlanStiahnutia {
    p.kluc = format!("{kluc}@{:016x}", ucet.odtlacok());
    p
}

/// Plán položky pre účet na sťahovanie. `prvy_server` = server účtu na pozeranie (čísla položky sú z neho),
/// `pamat` = priečinok pamäte aplikácie, `katalog_stanic` = katalóg trvalých označení (z pamäte, ak je).
pub fn plan_na_ucte(
    z: &Rozpracovane,
    prvy_server: Option<&str>,
    ucet: &Ucet,
    pamat: &Path,
    hodiny: fn() -> i64,
    katalog_stanic: Option<&KatalogStanic>,
) -> Result<PlanStiahnutia, Neuspech> {
    let kluc = z.kluc();
    if prvy_server.is_some_and(|s| rovnaky_server(s, &ucet.server)) {
        return z
            .plan(&ucet.prihlasenie())
            .map(|p| s_uctom(p, &kluc, ucet))
            .map_err(|e| Neuspech::Nenaslo(e.to_string()));
    }
    let mut k = Katalog::novy(ucet, &pamat.join("ucty").join(format!("{:016x}", ucet.odtlacok())));
    k.hodiny = hodiny;
    let p = ucet.prihlasenie();
    let plan = match &z.zdroj {
        Zdroj::Film { meno, rok, .. } => {
            let (n0, r0) = normalizuj(meno);
            let rok0 = rok.or(r0);
            let v = k.filmy(None).map_err(chyba)?;
            let rok_filmu = |f: &lyra_iptv::FilmXtream| f.rok.or(normalizuj(&f.meno).1);
            let mut kand: Vec<&lyra_iptv::FilmXtream> = v
                .iter()
                .filter(|f| {
                    normalizuj(&f.meno).0 == n0
                        && match (rok0, rok_filmu(f)) {
                            (Some(a), Some(b)) => a == b,
                            _ => true,
                        }
                })
                .collect();
            // pri viacerých má prednosť zhoda roka
            if kand.len() > 1 && rok0.is_some() && kand.iter().any(|f| rok_filmu(f) == rok0) {
                kand.retain(|f| rok_filmu(f) == rok0);
            }
            let f = jediny(kand, |f| &f.meno, meno, "film")?.clone();
            let pripona = match f.pripona.clone() {
                Some(x) => Some(x),
                None => k.film(&f).ok().and_then(|d| d.film.pripona),
            };
            plan_filmu(&p, &film(f.id, meno, *rok, pripona))
        }
        Zdroj::Diel { serial, sezona, cislo, meno, .. } => {
            let n0 = normalizuj(serial).0;
            let v = k.serialy(None).map_err(chyba)?;
            let kand: Vec<_> = v.iter().filter(|s| normalizuj(&s.meno).0 == n0).collect();
            let s = jediny(kand, |s| &s.meno, serial, "seriál")?.clone();
            let d = k.diely(&s).map_err(chyba)?;
            let kand: Vec<_> = d
                .diely
                .iter()
                .filter(|x| {
                    x.sezona == *sezona
                        && match cislo {
                            Some(c) => x.cislo == Some(*c),
                            None => normalizuj(&x.meno).0 == normalizuj(meno).0,
                        }
                })
                .collect();
            let x = jediny(kand, |x| &x.meno, meno, "diel")?.clone();
            plan_dielu(&p, serial, &diel(&x.id, *sezona, *cislo, meno, x.pripona))
        }
        Zdroj::Archiv {
            zaciatok,
            koniec,
            nazov,
            teraz,
            predstih_s,
            presah_s,
            posun_servera_min,
            pasmo_mena_min,
            ..
        } => {
            let v = k.stanice().map_err(chyba)?;
            let s = najdi_stanicu(&v, &z.podklad, katalog_stanic)?;
            let volby = VolbyArchivu {
                predstih_s: *predstih_s,
                presah_s: *presah_s,
                posun_servera_min: *posun_servera_min,
                pasmo_mena_min: *pasmo_mena_min,
            };
            let r = relacia(*zaciatok, Some(*koniec), nazov, true);
            plan_archivu(&p, s.id, s.archiv_dni, &r, *teraz, &volby)
                .map_err(|e| Neuspech::Nenaslo(format!("na účte na sťahovanie: {e}")))?
        }
    };
    Ok(s_uctom(plan, &kluc, ucet))
}

/// Stanica s archívom na účte na sťahovanie: podľa `epg_channel_id`, inak trvalého označenia (katalóg Večernice),
/// inak normalizovaného mena.
pub fn najdi_stanicu<'a>(
    v: &'a [StanicaKatalogu],
    podklad: &crate::rozpracovane::Podklad,
    katalog: Option<&KatalogStanic>,
) -> Result<&'a StanicaKatalogu, Neuspech> {
    let s_archivom: Vec<&StanicaKatalogu> = v.iter().filter(|s| s.archiv_dni > 0).collect();
    let meno0 = podklad.stanica.as_deref().map(|m| normalizuj(m).0);
    let podla_mena = |k: Vec<&'a StanicaKatalogu>| -> Vec<&'a StanicaKatalogu> {
        match &meno0 {
            Some(m) if k.len() > 1 => {
                let z: Vec<_> = k.iter().copied().filter(|s| &normalizuj(&s.meno).0 == m).collect();
                if z.is_empty() { k } else { z }
            }
            _ => k,
        }
    };
    if let Some(e) = podklad.epg.as_deref().filter(|e| !e.trim().is_empty()) {
        let k: Vec<_> = s_archivom
            .iter()
            .copied()
            .filter(|s| s.epg_id.as_deref().is_some_and(|x| x.trim().eq_ignore_ascii_case(e.trim())))
            .collect();
        let k = podla_mena(k);
        if k.len() == 1 {
            return Ok(k[0]);
        }
    }
    if let (Some(kat), Some(m)) = (katalog, podklad.stanica.as_deref()) {
        let trvale = |nazov: &str, tvg: Option<&str>| {
            kat.najdi(&StanicaPoskytovatela { nazov, tvg_id: tvg, dvb: None }, None).map(|t| t.id)
        };
        if let Some(t0) = trvale(m, podklad.epg.as_deref()) {
            let k: Vec<_> = s_archivom
                .iter()
                .copied()
                .filter(|s| trvale(&s.meno, s.epg_id.as_deref()).as_deref() == Some(t0.as_str()))
                .collect();
            if k.len() == 1 {
                return Ok(k[0]);
            }
        }
    }
    let Some(m) = meno0 else {
        return Err(Neuspech::Nenaslo("stanica sa na účte na sťahovanie nenašla".into()));
    };
    let k: Vec<_> = s_archivom.into_iter().filter(|s| normalizuj(&s.meno).0 == m).collect();
    match k.len() {
        1 => Ok(k[0]),
        0 => Err(Neuspech::Nenaslo("stanica s archívom sa na účte na sťahovanie nenašla".into())),
        _ => Err(Neuspech::Nenaslo(
            "stanica je na účte na sťahovanie viackrát – nedá sa vybrať jednoznačne".into(),
        )),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::rozpracovane::Podklad;

    #[test]
    fn servery_a_nazvy() {
        assert!(rovnaky_server("http://Server.Example:8080", "server.example:8080/"));
        assert!(rovnaky_server("http://a.example", "http://a.example:80"));
        assert!(!rovnaky_server("http://a.example:8080", "http://a.example:8081"));
        assert!(!rovnaky_server("http://a.example", "https://a.example"));
        assert_eq!(normalizuj("SK: Javorová cesta (2001) [HD]"), ("javorova cesta".to_string(), Some(2001)));
        assert_eq!(normalizuj("Javorová Cesta 4K CZ").0, "javorova cesta");
    }

    fn st(id: u64, meno: &str, dni: u32, epg: Option<&str>) -> StanicaKatalogu {
        StanicaKatalogu {
            id,
            cislo: None,
            meno: meno.into(),
            kategorie: Vec::new(),
            logo: None,
            archiv_dni: dni,
            epg_id: epg.map(str::to_string),
        }
    }

    #[test]
    fn stanica_podla_epg_a_mena() {
        let v = vec![
            st(1, "Javor HD", 3, Some("javor.sk")),
            st(2, "Lipka", 0, Some("lipka.sk")),
            st(3, "Lipka", 2, None),
        ];
        let p = |m: &str, e: Option<&str>| Podklad { stanica: Some(m.into()), epg: e.map(str::to_string) };
        assert_eq!(najdi_stanicu(&v, &p("Iné meno", Some("JAVOR.sk")), None).unwrap().id, 1);
        // epg ukazuje na stanicu bez archívu – podľa mena stanica s archívom
        assert_eq!(najdi_stanicu(&v, &p("Lipka", Some("lipka.sk")), None).unwrap().id, 3);
        assert_eq!(najdi_stanicu(&v, &p("Javor", None), None).unwrap().id, 1);
        assert!(najdi_stanicu(&v, &p("Brest", None), None).is_err());
        let v2 = vec![st(1, "Javor", 3, None), st(2, "Javor HD", 3, None)];
        let e = najdi_stanicu(&v2, &p("Javor", None), None).unwrap_err();
        assert!(e.text().contains("jednoznačne"));
    }
}

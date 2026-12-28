//! **Rozpoznanie relácie z názvu a opisu** – služby Xtream neposielajú v programe kategórie ani epizódu, všetko je
//! v texte. Merané na skutočnom programe služby (28. 12. 2026, 41 staníc, 21 532 relácií): štvrtina názvov má tvar
//! `Názov IV (12)` (séria rímskym číslom, časť v zátvorke) a dlhé relácie majú v opise vetu o výrobe
//! `Romantická komédia, USA (2015)`.
//!
//! - **séria a časť** z konca názvu ([`rozdel_nazov`]); štvorciferný rok v zátvorke časťou nie je,
//! - **druh a žánre** len z vety o výrobe (text pred posledným `(rok)`), inak z prvej vety – nie z deja, aby film
//!   o hokejistovi nebol šport a dokument o filme nebol film,
//! - **film** bez žánru len podľa dĺžky a roka (staršia výroba s krajinou); dlhá relácia s hercami alebo réžiou
//!   (`Hrají: …`, `Režie: …`) je film; prenos a záznam udalosti film ani diel nie je; čo nie je isté, ostane relácia – radšej priečinok TV archív ako cudzí titul v knižnici.

use crate::model::{Druh, Relacia};
use crate::slovnik::{najdi_druh, najdi_zanre, slova};
use crate::text::hladkaj;

/// Od koľkých minút môže byť relácia bez uvedeného druhu filmom.
const FILM_OD_MIN: f64 = 70.0;
/// Najdlhší text vety o výrobe a prvej vety (znaky).
const VETA: usize = 110;

/// Hodnota rímskeho čísla v bežnom zápise (1 – 99); `None` = nie je to rímske číslo.
fn rimske(t: &str) -> Option<u32> {
    let hodnota = |c: char| match c {
        'I' => Some(1),
        'V' => Some(5),
        'X' => Some(10),
        'L' => Some(50),
        'C' => Some(100),
        _ => None,
    };
    let v: Vec<u32> = t.chars().map(hodnota).collect::<Option<_>>()?;
    let n: u32 = v
        .iter()
        .enumerate()
        .map(|(i, &x)| if v.get(i + 1).is_some_and(|&d| d > x) { -(x as i64) } else { x as i64 })
        .sum::<i64>()
        .try_into()
        .ok()?;
    // spätný zápis vylúči nezmysly ako „IIX“ a slová z rímskych písmen
    (1..100).contains(&n).then_some(n).filter(|&n| zapis_rimske(n) == t)
}

fn zapis_rimske(mut n: u32) -> String {
    const ZNAKY: [(u32, &str); 8] =
        [(90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")];
    let mut s = String::new();
    for (h, z) in ZNAKY {
        while n >= h {
            s.push_str(z);
            n -= h;
        }
    }
    s
}

/// Názov relácie bez čísla série a časti: `Lipka a Javor IV (12)` → (`Lipka a Javor`, 4, 12), `Lipka (3)` →
/// (`Lipka`, –, 3). Bez čísla časti v zátvorke sa nemení nič (`Rocky II`), rok (`Film (2016)`) časťou nie je.
pub fn rozdel_nazov(nazov: &str) -> (String, Option<u32>, Option<u32>) {
    let t = nazov.trim();
    let cely = || (t.to_string(), None, None);
    let Some((pred, cislo)) = t.strip_suffix(')').and_then(|x| x.rsplit_once('(')) else { return cely() };
    let cislo = cislo.split('/').next().unwrap_or("").trim();
    if cislo.is_empty() || cislo.len() > 4 || !cislo.bytes().all(|b| b.is_ascii_digit()) {
        return cely();
    }
    let Some(cast) = cislo.parse::<u32>().ok().filter(|n| *n > 0 && !(1900..=2100).contains(n)) else {
        return cely();
    };
    let zaklad = pred.trim_end();
    if zaklad.is_empty() {
        return cely();
    }
    match zaklad.rsplit_once(' ').and_then(|(a, r)| Some((a.trim_end(), rimske(r)?))) {
        Some((a, seria)) if !a.is_empty() => (a.to_string(), Some(seria), Some(cast)),
        _ => (zaklad.to_string(), None, Some(cast)),
    }
}

/// Veta o výrobe: text pred posledným `(rok)` v opise (od konca predošlej vety) a ten rok.
fn vyroba(opis: &str) -> Option<(String, i32)> {
    let mut najdene = None;
    for (i, _) in opis.match_indices('(') {
        let za = &opis[i + 1..];
        let rok = za.get(..4).filter(|r| r.bytes().all(|b| b.is_ascii_digit())).and_then(|r| r.parse().ok());
        // za rokom koniec zátvorky alebo rozsah „1972 – 1982“
        let koniec = za.get(4..).and_then(|z| z.trim_start().chars().next());
        if let (Some(r @ 1900..=2100), Some(')' | '-' | '–')) = (rok, koniec) {
            let pred = &opis[..i];
            let od = pred
                .char_indices()
                .rev()
                .find(|(j, c)| matches!(c, '!' | '?' | '\n') || (*c == '.' && pred[j + 1..].starts_with(' ')))
                .map_or(0, |(j, c)| j + c.len_utf8());
            najdene = Some((posledne(pred[od..].trim()), r));
        }
    }
    najdene
}

/// Posledných [`VETA`] znakov textu.
fn posledne(t: &str) -> String {
    let n = t.chars().count();
    t.chars().skip(n.saturating_sub(VETA)).collect()
}

/// Prvá veta opisu (najviac [`VETA`] znakov).
fn prva_veta(opis: &str) -> String {
    let koniec = opis
        .char_indices()
        .find(|(i, c)| matches!(c, '\n' | '!' | '?') || (*c == '.' && opis[i + 1..].starts_with([' ', '\n'])))
        .map_or(opis.len(), |(i, _)| i);
    opis[..koniec].trim().chars().take(VETA).collect()
}

fn je_serial(t: &str) -> bool {
    slova(t).iter().any(|s| s.contains("serial") || s.starts_with("sitkom") || s.starts_with("miniseri"))
}

/// Uvádza opis hercov alebo réžiu (`Hrají: …`, `Hrajú: …`, `Účinkujú: …`, `Režie: …`)?
fn obsadenie(opis: &str) -> bool {
    let t = hladkaj(opis);
    ["hraji:", "hraju:", "ucinkuju:", "ucinkuji:", "rezie:", "rezia:"].iter().any(|z| t.contains(z))
}

/// Prenos alebo záznam udalosti (zápas, koncert) – číslo v názve je poradie, nie časť seriálu.
fn udalost(opis: &str) -> bool {
    let t = hladkaj(opis.trim_start());
    ["primy prenos", "priamy prenos", "prenos ", "zaznam ", "sestrih ", "zostrih "]
        .iter()
        .any(|z| t.starts_with(z))
}

/// Doplní relácii bez kategórií sériu, časť, meno dielu, druh, žánre a rok z názvu a opisu.
pub fn dopln_z_nazvu_a_opisu(r: &mut Relacia) {
    let minuty = (r.do_ - r.od) as f64 / 60.0;
    let opis = r.opis.clone().unwrap_or_default();
    if r.cast.is_none() && !udalost(&opis) {
        let (_, seria, cast) = rozdel_nazov(&r.nazov);
        (r.seria, r.cast) = (seria, cast);
        // opis dielu začína menom dielu na vlastnom riadku
        if cast.is_some()
            && r.podnazov.is_none()
            && let Some((prvy, zvysok)) = opis.split_once('\n')
            && !zvysok.trim().is_empty()
            && (1..=80).contains(&prvy.trim().chars().count())
        {
            r.podnazov = Some(prvy.trim().to_string());
        }
    }
    let vyrobene = vyroba(&opis);
    if let Some((_, rok)) = &vyrobene {
        r.rok = Some(*rok);
    }
    // „Priamy prenos 15. kola …“ – bodka za poradím nie je koniec vety
    let veta = match &vyrobene {
        _ if udalost(&opis) => opis.chars().take(VETA).collect(),
        Some((v, _)) => v.clone(),
        None => prva_veta(&opis),
    };
    let kategoria = [veta.clone()];
    let zanre = najdi_zanre(&kategoria);
    let mut druh =
        if je_serial(&veta) { Druh::Serial } else { najdi_druh(&kategoria, minuty, r.cast.is_some()) };
    let dlhe = r.cast.is_none() && minuty >= FILM_OD_MIN && !udalost(&opis);
    if dlhe && matches!(druh, Druh::Sport | Druh::Zabava | Druh::Kultura) && obsadenie(&opis) {
        // hrané dielo s hercami a réžiou – aj „športová dráma“ alebo „hudobná komédia“
        druh = Druh::Film;
    } else if dlhe && druh == Druh::Zabava && zanre.is_empty() {
        let rok_vysielania = 1970 + r.od.div_euclid(31_556_952) as i32;
        // „Československo (1987)“ – len krajina a rok; nová výroba bez žánru býva relácia, nie film
        let stary_film = vyrobene.is_some_and(|(v, rok)| {
            rok <= rok_vysielania - 3 && !crate::krajiny::najdi_krajiny(&[v]).is_empty()
        });
        if stary_film {
            druh = Druh::Film;
        }
    }
    r.druh = druh;
    r.zanre = zanre;
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn nazov_seria_a_cast() {
        let r = |t: &str| {
            let (n, s, c) = rozdel_nazov(t);
            (n, s, c)
        };
        assert_eq!(r("Lipka a Javor IV (12)"), ("Lipka a Javor".into(), Some(4), Some(12)));
        assert_eq!(r("Lipka a Javor XXVI (3/10)"), ("Lipka a Javor".into(), Some(26), Some(3)));
        assert_eq!(r("Lipka (104)"), ("Lipka".into(), None, Some(104)));
        assert_eq!(r("Lipka (2016)"), ("Lipka (2016)".into(), None, None), "rok nie je časť");
        assert_eq!(r("Lipka II"), ("Lipka II".into(), None, None));
        assert_eq!(r("Vitamín CIVIC (5)"), ("Vitamín CIVIC".into(), None, Some(5)));
        assert_eq!(r("IV (2)"), ("IV".into(), None, Some(2)), "séria nemôže byť celý názov");
        assert_eq!(r("(5)"), ("(5)".into(), None, None));
        assert_eq!(r("Lipka (repríza)"), ("Lipka (repríza)".into(), None, None));
        for n in 1..100 {
            assert_eq!(rimske(&zapis_rimske(n)), Some(n));
        }
        assert_eq!([rimske("IIX"), rimske("MIX"), rimske("")], [None, None, None]);
    }

    fn rel(nazov: &str, minut: i64, opis: &str) -> Relacia {
        let od = 1_798_329_600; // 27. 12. 2026
        let mut r = Relacia::nova("x", "x1", od, od + minut * 60, nazov, Druh::Zabava);
        r.opis = Some(opis.into());
        dopln_z_nazvu_a_opisu(&mut r);
        r
    }

    #[test]
    fn filmy() {
        let r =
            rel("Brezový háj", 115, "Romantická komédia, USA (2015). Réžia V. Vymyslený. Hrajú: A. Lipka");
        assert_eq!((r.druh, r.rok, r.cast), (Druh::Film, Some(2015), None));
        assert!(!r.zanre.is_empty());
        // výroba až na konci opisu, v deji je iný druh
        let r = rel(
            "Brezový háj",
            100,
            "Mladý hokejista nájde seriál. Čo bude ďalej? Vojnové drama USA / Veľká Británia (1998). Hrají: A. Lipka",
        );
        assert_eq!((r.druh, r.rok), (Druh::Film, Some(1998)));
        // len krajina a rok: stará výroba je film, nová relácia nie
        assert_eq!(rel("Brezový háj", 95, "Československo (1987)").druh, Druh::Film);
        assert_eq!(rel("Dámska debata", 95, "Slovenská republika (2026)").druh, Druh::Zabava);
        // len obsadenie
        assert_eq!(rel("Brezový háj", 110, "Hrají: A. Lipka, B. Javorová").druh, Druh::Film);
        assert_eq!(rel("Brezový háj", 30, "Hrají: A. Lipka, B. Javorová").druh, Druh::Zabava);
        let r = rel(
            "Brezový ring",
            110,
            "Boxer sa vráti. Sportovní drama USA (1996). Hrají: A. Lipka. Režie: B. Javor.",
        );
        assert_eq!((r.druh, r.rok), (Druh::Film, Some(1996)), "športová dráma je film");
    }

    #[test]
    fn serialy_a_relacie() {
        let r = rel("Lipka a Javor V (14)", 75, "Kanec\\nArchitekt príde.\nNemecký krimiseriál (1999)");
        assert_eq!((r.druh, r.seria, r.cast, r.rok), (Druh::Serial, Some(5), Some(14), Some(1999)));
        let r = rel("Lipka a Javor (3)", 45, "Kanec\nArchitekt prespáva v altánku.");
        assert_eq!((r.druh, r.podnazov.as_deref()), (Druh::Serial, Some("Kanec")));
        assert_eq!(rel("Sedem brezov", 30, "Americký vojnový seriál (1972 – 1982)").druh, Druh::Serial);
        // zápas s poradovým číslom nie je diel seriálu
        let r =
            rel("Brezová - Javorová (15)", 180, "Přímý přenos 15. kola vymyslenej ligy amerického fotbalu");
        assert_eq!((r.druh, r.cast), (Druh::Sport, None));
        // bez výroby a žánru ostane relácia
        let r = rel("Veľká noc hudby", 120, "Prehliadka najúspešnejších programov s hosťami.");
        assert_eq!((r.druh, r.rok), (Druh::Zabava, None));
        // čísla v deji nie sú rok výroby
        assert_eq!(rel("Kronika", 60, "Bitka (1914 mužov) sa začala ráno.").rok, None);
    }
}

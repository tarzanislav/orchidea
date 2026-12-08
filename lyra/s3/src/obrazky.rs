//! **H93 – zmenšené obrázky servera S3** (`?w=` – náhľad WebP): ktoré šírky server berie.
//!
//! Denník 02 (7. 12. 2026): server zmenšený plagát odmietol kódom **HTTP 422** – plagáty sa potom sťahovali
//! v plnej veľkosti (~600 kB namiesto 20–40 kB). Klient pripája `w` správne – za podpísanú otázku ako `&w=`,
//! rovnaký parameter sa nahradí, podpis ostane ([`crate::Klient::adresa_obrazka`], skúška `adresy_z_odpovedi`)
//! **\[F, kód\]**. Ktoré šírky server berie, popis rozhrania v kóde neurčuje – preto **adaptívne**
//! ([`crate::Klient::over_sirky`]):
//! 1. šírka nahor na [`KROK_SIRKY`] (doterajší tvar, KLÍČ od 6. 12.),
//! 2. pri **422 alebo 400** povolené šírky z tela odpovede ([`povolene_sirky`] – RFC 9457 `errors[]`, `detail`,
//!    polia čísel), inak raz [`STANDARDNE_SIRKY`]; vždy najbližšia povolená **≥ potrebnej**,
//! 3. ani to nie → overí sa originál: ide → „zmenšené nejdú“ – len originály (ako doteraz).
//!
//! Výsledok ([`SirkyServera`]) si volajúci zapamätá ([`SirkyServera::zapis`] – KLÍČ na karte `ORCHIDEA/PAMAT/S3/`)
//! a nepýta sa znova. Dočasná chyba (sieť, 5xx, 404, 408, 429) nerozhodne nič – overí sa nabudúce.

use orchidea_media::json::{self, Json};

/// Krok šírky, keď server berie ľubovoľnú šírku (rovnaké šírky – server ich môže mať v pamäti).
pub const KROK_SIRKY: u32 = 40;
/// Štandardné šírky – skúsia sa raz, keď server ľubovoľnú šírku odmietne a nepovie, ktoré berie. **\[H\]**
pub const STANDARDNE_SIRKY: [u32; 4] = [300, 500, 780, 1280];
/// Rozumné šírky obrázka (body) – iné čísla z tela odpovede nie sú šírky.
const SIRKY_OD_DO: std::ops::RangeInclusive<u32> = 16..=4096;
/// Najviac zapamätaných povolených šírok.
const NAJVIAC_SIRIEK: usize = 32;
/// Značka zápisu ([`SirkyServera::zapis`]).
const ZNACKA: &str = "sirky-1";

/// Ako server zmenšuje obrázky (`?w=`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SirkyServera {
    /// ešte neoverené – prvý obrázok sa overí ([`crate::Klient::over_sirky`]); dovtedy tvar ako
    /// [`SirkyServera::Lubovolne`]
    #[default]
    Nezname,
    /// ľubovoľná šírka ide (nahor na [`KROK_SIRKY`])
    Lubovolne,
    /// len tieto šírky (zoradené) – z odpovede servera alebo štandardné
    Povolene(Vec<u32>),
    /// zmenšené nejdú – len originály
    Nejdu,
}

impl SirkyServera {
    /// Šírka `w` pre kartu široká `potrebna` bodov; `None` = originál (zmenšené nejdú, alebo žiadna povolená
    /// šírka nestačí).
    pub fn sirka(&self, potrebna: usize) -> Option<u32> {
        let p = u32::try_from(potrebna.max(1)).unwrap_or(u32::MAX);
        match self {
            SirkyServera::Nezname | SirkyServera::Lubovolne => p.checked_next_multiple_of(KROK_SIRKY),
            SirkyServera::Povolene(v) => v.iter().copied().find(|&w| w >= p),
            SirkyServera::Nejdu => None,
        }
    }

    /// Je rozhodnuté (overené) – nepýtať sa znova.
    pub fn overene(&self) -> bool {
        *self != SirkyServera::Nezname
    }

    /// Krátky opis do záznamu: `zmenšené áno (ľubovoľná šírka)`, `zmenšené áno (šírky 300, 500)`, `zmenšené nie`.
    pub fn opis(&self) -> String {
        match self {
            SirkyServera::Nezname => "neoverené".into(),
            SirkyServera::Lubovolne => format!("zmenšené áno (ľubovoľná šírka, krok {KROK_SIRKY})"),
            SirkyServera::Povolene(v) => format!(
                "zmenšené áno (šírky {})",
                v.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
            ),
            SirkyServera::Nejdu => "zmenšené nie (len originály)".into(),
        }
    }

    /// Zápis na kartu (text bez adries): `sirky-1 lubovolne`, `sirky-1 povolene 300,500`, `sirky-1 nejdu`.
    pub fn zapis(&self) -> String {
        match self {
            SirkyServera::Nezname => format!("{ZNACKA} nezname"),
            SirkyServera::Lubovolne => format!("{ZNACKA} lubovolne"),
            SirkyServera::Povolene(v) => {
                format!("{ZNACKA} povolene {}", v.iter().map(u32::to_string).collect::<Vec<_>>().join(","))
            }
            SirkyServera::Nejdu => format!("{ZNACKA} nejdu"),
        }
    }

    /// Rozbor zápisu [`SirkyServera::zapis`]; iná značka alebo poškodený zápis → `None`.
    pub fn rozober(t: &str) -> Option<SirkyServera> {
        let mut casti = t.split_whitespace();
        if casti.next()? != ZNACKA {
            return None;
        }
        let s = match (casti.next()?, casti.next()) {
            ("nezname", None) => SirkyServera::Nezname,
            ("lubovolne", None) => SirkyServera::Lubovolne,
            ("nejdu", None) => SirkyServera::Nejdu,
            ("povolene", Some(z)) => {
                let mut v = z.split(',').map(|x| x.parse().ok()).collect::<Option<Vec<u32>>>()?;
                v.retain(|w| SIRKY_OD_DO.contains(w));
                v.sort_unstable();
                v.dedup();
                v.truncate(NAJVIAC_SIRIEK);
                if v.is_empty() {
                    return None;
                }
                SirkyServera::Povolene(v)
            }
            _ => return None,
        };
        casti.next().is_none().then_some(s)
    }
}

/// Šírka na skúšku zo zoznamu: najbližšia ≥ potrebnej, inak najväčšia.
pub fn sirka_na_skusku(povolene: &[u32], potrebna: usize) -> Option<u32> {
    let p = u32::try_from(potrebna.max(1)).unwrap_or(u32::MAX);
    povolene.iter().copied().find(|&w| w >= p).or_else(|| povolene.iter().copied().max())
}

/// **Povolené šírky z tela chybovej odpovede** (422, 400): všetky čísla v rozumnom rozsahu ([`SIRKY_OD_DO`]) –
/// v poliach (`"allowed_widths":[160,320]`), v hodnotách (`"le":1000`) aj v textoch (`errors[].message`:
/// „w must be one of 160, 320, 640“, `detail`) – okrem polí, ktoré šírky nie sú (`status`, `code`, `type`,
/// `instance`, `loc`, `input`), stavového kódu odpovede a odmietnutej šírky. Telo, ktoré nie je JSON → nič.
pub fn povolene_sirky(telo: &[u8], stav: u16, odmietnuta: Option<u32>) -> Vec<u32> {
    let Ok(j) = json::rozober(telo) else { return Vec::new() };
    let mut v = Vec::new();
    zbieraj(&j, &mut v);
    v.retain(|w| SIRKY_OD_DO.contains(w) && *w != u32::from(stav) && Some(*w) != odmietnuta);
    v.sort_unstable();
    v.dedup();
    v.truncate(NAJVIAC_SIRIEK);
    v
}

fn zbieraj(j: &Json, v: &mut Vec<u32>) {
    match j {
        Json::Objekt(o) => {
            for (k, h) in o {
                if !matches!(k.as_str(), "status" | "code" | "type" | "instance" | "loc" | "input") {
                    zbieraj(h, v);
                }
            }
        }
        Json::Pole(p) => p.iter().for_each(|x| zbieraj(x, v)),
        Json::Cislo(_) => v.extend(j.cele().and_then(|c| u32::try_from(c).ok())),
        Json::Text(t) => cisla_v_texte(t, v),
        Json::Null | Json::Bool(_) => {}
    }
}

/// Celé čísla v texte (najviac 5 číslic – väčšie nie sú šírky).
fn cisla_v_texte(t: &str, v: &mut Vec<u32>) {
    for c in t.split(|c: char| !c.is_ascii_digit()).filter(|c| !c.is_empty() && c.len() <= 5) {
        v.extend(c.parse::<u32>().ok());
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn sirka_podla_stavu() {
        assert_eq!(SirkyServera::Nezname.sirka(240), Some(240));
        assert_eq!(SirkyServera::Lubovolne.sirka(241), Some(280));
        assert_eq!(SirkyServera::Lubovolne.sirka(0), Some(40));
        let p = SirkyServera::Povolene(vec![300, 500, 780]);
        assert_eq!(
            (p.sirka(240), p.sirka(300), p.sirka(301), p.sirka(800)),
            (Some(300), Some(300), Some(500), None)
        );
        assert_eq!(SirkyServera::Nejdu.sirka(240), None);
        assert_eq!(sirka_na_skusku(&[300, 500], 240), Some(300));
        assert_eq!(sirka_na_skusku(&[300, 500], 900), Some(500), "žiadna nestačí – najväčšia na skúšku");
        assert_eq!(sirka_na_skusku(&[], 900), None);
        assert!(!SirkyServera::Nezname.overene() && SirkyServera::Nejdu.overene());
    }

    #[test]
    fn zapis_a_rozbor() {
        for s in [
            SirkyServera::Nezname,
            SirkyServera::Lubovolne,
            SirkyServera::Povolene(vec![160, 320, 640]),
            SirkyServera::Nejdu,
        ] {
            assert_eq!(SirkyServera::rozober(&s.zapis()), Some(s.clone()), "{s:?}");
        }
        assert_eq!(
            SirkyServera::rozober("sirky-1 povolene 640,160,160"),
            Some(SirkyServera::Povolene(vec![160, 640]))
        );
        for zly in [
            "",
            "sirky-2 nejdu",
            "sirky-1",
            "sirky-1 povolene",
            "sirky-1 povolene x",
            "sirky-1 povolene 5",
            "sirky-1 nejdu navyse",
        ] {
            assert_eq!(SirkyServera::rozober(zly), None, "{zly}");
        }
        assert_eq!(SirkyServera::Povolene(vec![300, 500]).opis(), "zmenšené áno (šírky 300, 500)");
    }

    /// Tvary chybových odpovedí: RFC 9457 s `errors[]`, pole čísel, rozsah v texte (FastAPI `detail[]`), bez čísel.
    #[test]
    fn povolene_z_tela_odpovede() {
        let rfc = br#"{"type":"about:blank","status":422,"code":"validation_failed","title":"Unprocessable",
            "errors":[{"field":"w","message":"w must be one of 160, 320, 640 (got 280)"}]}"#;
        assert_eq!(povolene_sirky(rfc, 422, Some(280)), [160, 320, 640]);
        let pole = br#"{"status":422,"code":"invalid_width","allowed_widths":[640,320,160,320]}"#;
        assert_eq!(povolene_sirky(pole, 422, Some(240)), [160, 320, 640]);
        let fastapi = br#"{"detail":[{"type":"less_than_equal","loc":["query","w"],"msg":"Input should be less than or equal to 1000","input":"4000","ctx":{"le":1000}}]}"#;
        assert_eq!(povolene_sirky(fastapi, 422, Some(4000)), [1000]);
        assert_eq!(
            povolene_sirky(
                br#"{"status":422,"title":"Unprocessable Entity","detail":"422: bad w"}"#,
                422,
                None
            ),
            Vec::<u32>::new()
        );
        assert_eq!(povolene_sirky(b"<html>422</html>", 422, None), Vec::<u32>::new());
        assert_eq!(
            povolene_sirky(br#"{"detail":"id 123456 a 8"}"#, 400, None),
            Vec::<u32>::new(),
            "mimo rozsahu"
        );
    }
}

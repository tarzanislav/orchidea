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
//!
//! **H147 – šírky náhľadov zo servera** (vlákno A, 9. 12. 2026): popis rozhrania S3 (časť 2.10) hovorí, že povolené
//! šírky dáva server sám – `GET /api/v1/setup` (bez prihlásenia) pole **`image_widths`** (celé čísla ≥ 0, vzostupne;
//! prázdne = náhľady nie sú); iná šírka → 422 „width not allowed“ (denník 02, 8. 12. 20:11 **\[F\]**). Klient sa
//! spýta raz za pripojenie ([`crate::Klient::nastavenie_servera`], [`sirky_zo_setup`]) → [`SirkyServera::Nastavene`];
//! výber šírky [`vyber_sirku`]: **najmenšia povolená ≥ potrebnej, inak najväčšia povolená**, prázdny zoznam →
//! originál; pozadie [`vyber_sirku_pozadia`] (stačí ~[`SIRKA_POZADIA`], najviac [`NAJVIAC_POZADIA`]). Sondovanie
//! ([`crate::Klient::over_sirky`]) ostáva len ako záloha, keď `/setup` nejde (starší server).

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
/// **H147:** pozadiu (celá obrazovka, kreslí sa zmenšené/zväčšené a stmavené) stačí náhľad široký ~toľko bodov.
pub const SIRKA_POZADIA: u32 = 1280;
/// H147: pozadie najviac Full HD – širší náhľad sa pre pozadie neberie, ak je povolená aj užšia šírka.
pub const NAJVIAC_POZADIA: u32 = 1920;
/// H147: rozumné šírky zo `/setup` (0 a nezmysly sa vynechajú).
const SIRKY_SETUP: std::ops::RangeInclusive<u32> = 1..=16_384;
/// H147: najviac šírok zo `/setup`.
const NAJVIAC_SIRIEK_SETUP: usize = 64;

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
    /// **H147:** šírky zo servera (`GET /setup` – `image_widths`, zoradené, bez opakovania); prázdne = server
    /// náhľady nedáva – len originály. Výber [`vyber_sirku`] (najmenšia ≥ potrebnej, inak najväčšia).
    Nastavene(Vec<u32>),
}

impl SirkyServera {
    /// Šírka `w` pre kartu široká `potrebna` bodov; `None` = originál (zmenšené nejdú, alebo – pri šírkach zo
    /// sondovania – žiadna povolená šírka nestačí). H147: šírky zo servera ([`SirkyServera::Nastavene`]) –
    /// [`vyber_sirku`] (žiadna nestačí → najväčšia povolená).
    pub fn sirka(&self, potrebna: usize) -> Option<u32> {
        let p = u32::try_from(potrebna.max(1)).unwrap_or(u32::MAX);
        match self {
            SirkyServera::Nezname | SirkyServera::Lubovolne => p.checked_next_multiple_of(KROK_SIRKY),
            SirkyServera::Povolene(v) => v.iter().copied().find(|&w| w >= p),
            SirkyServera::Nejdu => None,
            SirkyServera::Nastavene(v) => vyber_sirku(v, potrebna),
        }
    }

    /// **H147:** šírka náhľadu pre **pozadie** (detail – celá obrazovka) široké `potrebna` bodov: stačí
    /// ~[`SIRKA_POZADIA`], najviac [`NAJVIAC_POZADIA`] ([`vyber_sirku_pozadia`]); `None` = originál.
    pub fn sirka_pozadia(&self, potrebna: usize) -> Option<u32> {
        let p = potrebna.min(SIRKA_POZADIA as usize);
        match self {
            SirkyServera::Nezname | SirkyServera::Lubovolne | SirkyServera::Nejdu => self.sirka(p),
            SirkyServera::Povolene(v) => {
                let p = u32::try_from(p.max(1)).unwrap_or(u32::MAX);
                v.iter().copied().find(|&w| w >= p && w <= NAJVIAC_POZADIA)
            }
            SirkyServera::Nastavene(v) => vyber_sirku_pozadia(v, potrebna),
        }
    }

    /// **H147:** server dáva náhľady (`?w=`) – áno, nie, alebo ešte nevedno (`None`).
    pub fn nahlady(&self) -> Option<bool> {
        match self {
            SirkyServera::Nezname => None,
            SirkyServera::Lubovolne | SirkyServera::Povolene(_) => Some(true),
            SirkyServera::Nejdu => Some(false),
            SirkyServera::Nastavene(v) => Some(!v.is_empty()),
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
            SirkyServera::Nastavene(v) if v.is_empty() => "náhľady nie (server žiadne šírky nedáva)".into(),
            SirkyServera::Nastavene(v) => format!(
                "náhľady áno (šírky servera {})",
                v.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
            ),
        }
    }

    /// Zápis na kartu (text bez adries): `sirky-1 lubovolne`, `sirky-1 povolene 300,500`, `sirky-1 nejdu`;
    /// H147: `sirky-1 nastavene 160,320,640` a prázdny zoznam `sirky-1 nastavene -`.
    pub fn zapis(&self) -> String {
        match self {
            SirkyServera::Nezname => format!("{ZNACKA} nezname"),
            SirkyServera::Lubovolne => format!("{ZNACKA} lubovolne"),
            SirkyServera::Povolene(v) => {
                format!("{ZNACKA} povolene {}", v.iter().map(u32::to_string).collect::<Vec<_>>().join(","))
            }
            SirkyServera::Nejdu => format!("{ZNACKA} nejdu"),
            SirkyServera::Nastavene(v) if v.is_empty() => format!("{ZNACKA} nastavene -"),
            SirkyServera::Nastavene(v) => {
                format!("{ZNACKA} nastavene {}", v.iter().map(u32::to_string).collect::<Vec<_>>().join(","))
            }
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
            ("nastavene", Some("-")) => SirkyServera::Nastavene(Vec::new()),
            ("nastavene", Some(z)) => {
                let mut v = z.split(',').map(|x| x.parse().ok()).collect::<Option<Vec<u32>>>()?;
                v.retain(|w| SIRKY_SETUP.contains(w));
                v.sort_unstable();
                v.dedup();
                v.truncate(NAJVIAC_SIRIEK_SETUP);
                if v.is_empty() {
                    return None;
                }
                SirkyServera::Nastavene(v)
            }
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
    vyber_sirku(povolene, potrebna)
}

/// **H147 – výber šírky náhľadu** zo šírok servera: **najmenšia povolená ≥ `potrebna`**, inak **najväčšia
/// povolená** (náhľad je vždy menší ako originál – krabička ho zväčší na kartu); prázdny zoznam → `None` (originál).
/// Poradie zoznamu nevadí (server ich má dať vzostupne, ale nezoradený zoznam sa vyberie rovnako).
pub fn vyber_sirku(povolene: &[u32], potrebna: usize) -> Option<u32> {
    let p = u32::try_from(potrebna.max(1)).unwrap_or(u32::MAX);
    povolene.iter().copied().filter(|&w| w >= p).min().or_else(|| povolene.iter().copied().max())
}

/// **H147 – šírka náhľadu pozadia** (celá obrazovka, stmavené): stačí ~[`SIRKA_POZADIA`] (menej, keď treba menej):
/// najmenšia povolená ≥ tejto šírke a ≤ [`NAJVIAC_POZADIA`], inak najväčšia povolená ≤ [`NAJVIAC_POZADIA`]; ak sú
/// všetky povolené širšie, najmenšia z nich (stále menšia ako originál); prázdny zoznam → `None` (originál).
pub fn vyber_sirku_pozadia(povolene: &[u32], potrebna: usize) -> Option<u32> {
    let do_full_hd: Vec<u32> = povolene.iter().copied().filter(|&w| w <= NAJVIAC_POZADIA).collect();
    if do_full_hd.is_empty() {
        return povolene.iter().copied().min();
    }
    vyber_sirku(&do_full_hd, potrebna.min(SIRKA_POZADIA as usize))
}

/// **H147:** šírky náhľadov z odpovede `GET /setup` – pole `image_widths` (celé čísla ≥ 0). **Tolerantne:** pole
/// chýba, je `null` alebo nie je pole → prázdne; prvky, ktoré nie sú celé čísla (aj `300.0` sa berie ako 300),
/// nula a nezmysly (nad 16 384) sa vynechajú; výsledok zoradený vzostupne bez opakovania, najviac 64 šírok.
pub fn sirky_zo_setup(j: &Json) -> Vec<u32> {
    let Some(Json::Pole(p)) = j.kluc("image_widths") else { return Vec::new() };
    let mut v: Vec<u32> = p
        .iter()
        .filter_map(|x| {
            x.cele().or_else(|| {
                x.desatinne()
                    .filter(|f| f.fract() == 0.0 && *f >= 0.0 && *f <= u32::MAX as f64)
                    .map(|f| f as u64)
            })
        })
        .filter_map(|c| u32::try_from(c).ok())
        .filter(|w| SIRKY_SETUP.contains(w))
        .collect();
    v.sort_unstable();
    v.dedup();
    v.truncate(NAJVIAC_SIRIEK_SETUP);
    v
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

    /// **H147:** výber šírky zo šírok servera – hranice (presne, o 1 viac), žiadna nestačí → najväčšia, prázdny
    /// zoznam → originál, nezoradený zoznam ako zoradený; pozadie ~1280, najviac 1920.
    #[test]
    fn vyber_sirky_h147() {
        let v = [160, 320, 640, 1280];
        assert_eq!(vyber_sirku(&v, 320), Some(320), "presne povolená");
        assert_eq!(vyber_sirku(&v, 321), Some(640), "o bod viac – ďalšia");
        assert_eq!(vyber_sirku(&v, 0), Some(160), "nula – najmenšia");
        assert_eq!(vyber_sirku(&v, 1), Some(160));
        assert_eq!(vyber_sirku(&v, 1280), Some(1280));
        assert_eq!(vyber_sirku(&v, 1281), Some(1280), "žiadna nestačí – najväčšia povolená");
        assert_eq!(vyber_sirku(&v, usize::MAX), Some(1280));
        assert_eq!(vyber_sirku(&[], 240), None, "prázdny zoznam – originál");
        let nezoradene = [1280, 160, 640, 320, 640];
        for p in [0, 159, 160, 161, 320, 500, 641, 1280, 5000] {
            assert_eq!(vyber_sirku(&nezoradene, p), vyber_sirku(&v, p), "nezoradené, {p}");
        }
        // pozadie: stačí 1280, najviac 1920
        assert_eq!(vyber_sirku_pozadia(&[300, 780, 1280, 1920, 3840], 1920), Some(1280));
        assert_eq!(vyber_sirku_pozadia(&[300, 780, 1600, 3840], 1920), Some(1600));
        assert_eq!(vyber_sirku_pozadia(&[300, 780, 3840], 1920), Some(780), "najväčšia ≤ 1920");
        assert_eq!(vyber_sirku_pozadia(&[2560, 3840], 1920), Some(2560), "všetky širšie – najmenšia");
        assert_eq!(vyber_sirku_pozadia(&[300, 780, 1280], 960), Some(1280), "menší výstup – stačí 960");
        assert_eq!(vyber_sirku_pozadia(&[300, 1000, 1280], 960), Some(1000));
        assert_eq!(vyber_sirku_pozadia(&[], 1920), None);
        // cez stav servera
        let n = SirkyServera::Nastavene(vec![160, 320, 640]);
        assert_eq!((n.sirka(240), n.sirka(700), n.sirka_pozadia(1920)), (Some(320), Some(640), Some(640)));
        assert_eq!(SirkyServera::Nastavene(Vec::new()).sirka(240), None);
        assert_eq!(SirkyServera::Nastavene(Vec::new()).nahlady(), Some(false));
        assert_eq!(n.nahlady(), Some(true));
        assert_eq!(SirkyServera::Nezname.nahlady(), None);
        assert_eq!(SirkyServera::Lubovolne.sirka_pozadia(1920), Some(1280));
        assert_eq!(SirkyServera::Lubovolne.sirka_pozadia(1000), Some(1000));
        assert_eq!(SirkyServera::Povolene(vec![300, 500, 780, 1280]).sirka_pozadia(1920), Some(1280));
        assert_eq!(SirkyServera::Povolene(vec![300, 2560]).sirka_pozadia(1920), None);
        assert_eq!(SirkyServera::Nejdu.sirka_pozadia(1920), None);
        assert!(n.overene() && SirkyServera::Nastavene(Vec::new()).overene());
    }

    /// **H147:** `image_widths` zo `/setup` tolerantne – chýba, `null`, nie pole, zmiešané prvky, nezoradené.
    #[test]
    fn sirky_zo_setup_tolerantne() {
        let s = |t: &str| sirky_zo_setup(&json::rozober(t.as_bytes()).unwrap());
        assert_eq!(s(r#"{"needs_setup":false,"image_widths":[160,320,640]}"#), [160, 320, 640]);
        assert_eq!(s(r#"{"needs_setup":false}"#), Vec::<u32>::new(), "chýba");
        assert_eq!(s(r#"{"image_widths":null}"#), Vec::<u32>::new(), "null");
        assert_eq!(s(r#"{"image_widths":"160,320"}"#), Vec::<u32>::new(), "nie pole");
        assert_eq!(s(r#"{"image_widths":{"a":160}}"#), Vec::<u32>::new(), "objekt nie je pole šírok");
        assert_eq!(s(r#"{"image_widths":[]}"#), Vec::<u32>::new());
        assert_eq!(
            s(r#"{"image_widths":[640,0,"320",160.0,-5,1.5,null,true,99999999,640,"x"]}"#),
            [160, 320, 640],
            "zmiešané – len celé kladné šírky, zoradené, bez opakovania"
        );
        assert_eq!(s("[160,320]"), Vec::<u32>::new(), "odpoveď nie je objekt");
    }

    /// H147: zápis šírok zo servera na kartu a späť (aj prázdny zoznam).
    #[test]
    fn zapis_nastavenych_h147() {
        for s in [SirkyServera::Nastavene(vec![160, 320, 640]), SirkyServera::Nastavene(Vec::new())] {
            assert_eq!(SirkyServera::rozober(&s.zapis()), Some(s.clone()), "{s:?}");
        }
        assert_eq!(SirkyServera::Nastavene(Vec::new()).zapis(), "sirky-1 nastavene -");
        assert_eq!(
            SirkyServera::rozober("sirky-1 nastavene 640,160,160"),
            Some(SirkyServera::Nastavene(vec![160, 640]))
        );
        for zly in
            ["sirky-1 nastavene", "sirky-1 nastavene x", "sirky-1 nastavene 0", "sirky-1 nastavene - -"]
        {
            assert_eq!(SirkyServera::rozober(zly), None, "{zly}");
        }
        assert_eq!(SirkyServera::Nastavene(vec![300, 500]).opis(), "náhľady áno (šírky servera 300, 500)");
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

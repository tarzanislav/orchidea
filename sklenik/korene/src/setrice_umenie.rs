//! **H241 – zdroj „umenie“ pre šetriče „Svetové maliarstvo“ a „Slovenské umenie“** (vlastník 12. 12. 2026).
//! Diela vo verejnom vlastníctve (voľné dielo) z otvorených múzeí **bez kľúča a registrácie** – rozhranie
//! [`Zdroj`] od H240 (sťahovanie, ZOZNAM.TXT, zip, import a kontrola duplikátov sa nemenia):
//!
//! | predpona parametra | zdroj | otázka | licencia, ktorú zdroj sám uvádza |
//! |---|---|---|---|
//! | `met:` | The Met (New York) – `collectionapi.metmuseum.org` | `v1.1/search` → čísla diel → `v1/objects/{id}` | `isPublicDomain: true` |
//! | `aic:` | Art Institute of Chicago – `api.artic.edu` | `artworks/search` + `is_public_domain` | `is_public_domain: true` |
//! | `cma:` | Cleveland Museum of Art – `openaccess-api.clevelandart.org` | `api/artworks/?cc0&has_image=1` | `share_license_status: "CC0"` |
//! | `webumenia:autor:` | Web umenia (SNG a slovenské galérie) – stránka autora (10 diel) | `/autor/{č}` → `/dielo/{ID}` | text „voľné dielo“ + odkaz `…/stiahnut` |
//! | `webumenia:dielo:` | Web umenia – jedno dielo | `/dielo/{ID}` | ako vyššie |
//! | `commons:` | Wikimedia Commons (H240 [`Commons`]) – sochy, architektúra | kategória | CC0, PD, CC BY, CC BY-SA |
//!
//! - **Len diela, ktoré zdroj sám označí ako voľné** – nič sa nepridáva ručne; zoznam autorov a oddelení
//!   v `setrice/BALIKY.TXT` len šetrí požiadavky (každé dielo sa overí v živej odpovedi zdroja).
//! - **Málo požiadaviek a pestrý výber:** z jedného parametra najviac [`NA_PARAMETER`] diel (pri The Met rozložené
//!   po celom výsledku hľadania – aj menej známe diela), potom ďalší parameter (iné oddelenie, krajina, obdobie).
//!   Odpoveď sa rozpozná podľa obsahu ([`rozober`]) – rozhranie [`Zdroj::rozober`] adresu nedostáva.
//! - **Web umenia** nemá verejné API bez prihlásenia (Elasticsearch – meno a heslo od lab@sng.sk; katalóg sa skladá
//!   v prehliadači) → verejné stránky autora a diela (HTML): `og:title` „Autor – Názov“, `og:image`, `og:description`
//!   „…, datovanie: …, miery: …“; voľné dielo **len** keď stránka má text „voľné dielo“ alebo odznak `zero.svg`
//!   **a zároveň** odkaz na stiahnutie tohto diela (chránené diela majú tie isté všeobecné odkazy na public domain
//!   a `katalog?is_free=1`, ale nie tieto dva znaky – overené 12. 12. na diele SVK:SNG.OP_4).
//! - **Obrázok:** The Met `primaryImageSmall` (originál býva 5–30 MB), AIC IIIF šírka 1686 (pre voľné diela; menší
//!   originál 843), CMA `print` (3400 na dlhšej strane; `web` len keď `print` chýba), Web umenia `og:image`.
//! - **Popis na obrazovke** ([`popis`]): „Autor – Názov (rok) · Galéria · Voľné dielo“; pri Commons
//!   „Názov · Foto: autor · licencia · Wikimedia Commons“ (dielo zobrazené cez slobodu panorámy – zákon 185/2015
//!   Z. z. § 41 – nie je voľné dielo, preto nie „voľné dielo“).

use crate::pocasie::Json;
use crate::setrice::{
    ChybaZdroja, Commons, Licencia, OdpovedZdroja, Polozka, Zdroj, Zobrazenie, do_adresy, rozober_commons,
    text_z_html,
};

/// Najviac diel z jedného parametra (pestrosť – potom ďalší parameter).
pub const NA_PARAMETER: usize = 10;
/// Šírka IIIF pre voľné diela AIC (dokumentácia: 1686 len pre public domain, inak 843).
pub const AIC_SIRKA: u32 = 1686;
pub const AIC_SIRKA_MALA: u32 = 843;

pub const MET_HLADANIE: &str = "https://collectionapi.metmuseum.org/public/collection/v1.1/search";
pub const MET_DIELO: &str = "https://collectionapi.metmuseum.org/public/collection/v1/objects/";
pub const AIC_HLADANIE: &str = "https://api.artic.edu/api/v1/artworks/search";
pub const CMA_DIELA: &str = "https://openaccess-api.clevelandart.org/api/artworks/";
pub const WEBUMENIA: &str = "https://www.webumenia.sk";

/// Polia AIC v odpovedi (menšia odpoveď).
const AIC_POLIA: &str =
    "id,title,artist_title,artist_display,date_display,image_id,is_public_domain,thumbnail";

/// **Zdroj „umenie“** – múzeá a Web umenia podľa predpony parametra (pozri tabuľku v module).
#[derive(Debug, Clone, Copy)]
pub struct Umenie;

impl Zdroj for Umenie {
    fn meno(&self) -> &'static str {
        "umenie"
    }

    fn otazka(&self, parameter: &str, pokracovanie: Option<&str>, sirka: usize) -> String {
        otazka(parameter, pokracovanie, sirka)
    }

    fn rozober(&self, telo: &[u8]) -> Result<OdpovedZdroja, ChybaZdroja> {
        rozober(telo)
    }
}

/// Parametre z BALIKY.TXT nesmú meniť povinné filtre – `&` a `=` áno, ale nie znaky mimo adresy.
fn cast_adresy(t: &str) -> String {
    t.trim().chars().filter(|c| c.is_ascii_graphic() && !matches!(c, '#' | '"' | '<' | '>' | '\\')).collect()
}

/// **Adresa otázky** podľa predpony parametra; neznáma predpona = prázdna adresa (krok skončí chybou a parameter sa
/// preskočí).
pub fn otazka(parameter: &str, pokracovanie: Option<&str>, sirka: usize) -> String {
    let p = parameter.trim();
    if let Some(q) = p.strip_prefix("met:") {
        // v1/search je od 1. 10. 2026 vypnutý – v1.1 (offset, limit ≤ 500)
        format!("{MET_HLADANIE}?hasImages=true&{}&limit=500", cast_adresy(q))
    } else if let Some(q) = p.strip_prefix("aic:") {
        format!(
            "{AIC_HLADANIE}?{}&query%5Bterm%5D%5Bis_public_domain%5D=true&fields={AIC_POLIA}&limit={NA_PARAMETER}",
            cast_adresy(q)
        )
    } else if let Some(q) = p.strip_prefix("cma:") {
        format!("{CMA_DIELA}?cc0=1&has_image=1&{}&limit={NA_PARAMETER}", cast_adresy(q))
    } else if let Some(c) = p.strip_prefix("webumenia:autor:") {
        format!("{WEBUMENIA}/autor/{}", c.trim().chars().filter(char::is_ascii_digit).collect::<String>())
    } else if let Some(id) = p.strip_prefix("webumenia:dielo:") {
        adresa_diela_webumenia(id.trim())
    } else if let Some(k) = p.strip_prefix("commons:") {
        Commons.otazka(k.trim(), pokracovanie, sirka)
    } else {
        String::new()
    }
}

/// **Rozbor odpovede** – zdroj sa rozpozná podľa obsahu: HTML = Web umenia (stránka autora alebo diela), JSON
/// s `objectIDs` = hľadanie The Met, `objectID` = dielo The Met, `config.iiif_url` = AIC, `share_license_status`
/// = CMA, inak Commons (H240).
pub fn rozober(telo: &[u8]) -> Result<OdpovedZdroja, ChybaZdroja> {
    let t = std::str::from_utf8(telo).map_err(|_| ChybaZdroja::Ina("odpoveď nie je UTF-8".into()))?;
    let zaciatok = t.trim_start_matches('\u{feff}').trim_start();
    if zaciatok.starts_with('<') {
        return Ok(webumenia(t));
    }
    let j = crate::pocasie::json(t).ok_or_else(|| ChybaZdroja::Ina("odpoveď nie je platný JSON".into()))?;
    if let Some(Json::Objekt(_)) = j.kluc("error") {
        return rozober_commons(telo, Zobrazenie::Cele);
    }
    if j.kluc("objectIDs").is_some() || (j.kluc("total").is_some() && j.kluc("data").is_none()) {
        return Ok(met_hladanie(&j, t));
    }
    if j.kluc("objectID").is_some() {
        let mut o = OdpovedZdroja::default();
        match met_dielo(&j) {
            Some(p) => o.polozky.push(p),
            None => o.preskocene = 1,
        }
        return Ok(o);
    }
    if j.kluc("message").is_some() || matches!(j.kluc("error"), Some(Json::Text(_))) {
        return Err(ChybaZdroja::Ina("zdroj vrátil chybu".into()));
    }
    if let Some(iiif) = j.kluc("config").and_then(|c| c.kluc("iiif_url")).and_then(Json::text) {
        return Ok(aic(&j, iiif));
    }
    if j.kluc("data").is_some() {
        return Ok(cma(&j));
    }
    rozober_commons(telo, Zobrazenie::Cele)
}

// ------------------------------------------------------------------------------------------------- pomôcky

fn text<'a>(j: &'a Json, k: &str) -> &'a str {
    j.kluc(k).and_then(Json::text).map(str::trim).unwrap_or("")
}

fn je_pravda(j: &Json, k: &str) -> bool {
    matches!(j.kluc(k), Some(Json::Bool(true)))
}

/// Krátky text na obrazovku a do ZOZNAM.TXT (bez HTML, najviac `n` znakov).
fn kratko(t: &str, n: usize) -> String {
    text_z_html(t, n)
}

/// Číslo ako text bez desatinnej časti (`436535`), ak je celé a kladné.
fn cele(j: &Json, k: &str) -> Option<u64> {
    match j.kluc(k)? {
        Json::Cislo(x) if *x >= 0.0 && x.fract() == 0.0 && *x < 1e15 => Some(*x as u64),
        Json::Text(t) => t.trim().parse().ok(),
        _ => None,
    }
}

/// Jednoduchý rozptyl (FNV-1a) – rovnaká odpoveď dá rovnaký výber, iná odpoveď iný.
fn rozptyl(t: &str) -> u64 {
    t.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// `n` indexov rozložených po celom zozname dĺžky `dlzka` (posun podľa `rozptyl`) – aj diela z konca výsledku.
pub fn rozlozene(dlzka: usize, n: usize, rozptyl: u64) -> Vec<usize> {
    if dlzka <= n {
        return (0..dlzka).collect();
    }
    let krok = dlzka / n;
    let posun = (rozptyl % krok as u64) as usize;
    (0..n).map(|i| i * krok + posun).collect()
}

/// Meno bez zátvorky s krajinou a rokmi („Claude Monet (French, 1840–1926)“ → „Claude Monet“) a bez ďalších riadkov.
fn bez_zatvorky(t: &str) -> String {
    let r = t.lines().next().unwrap_or("");
    let r = r.split(" (").next().unwrap_or(r);
    kratko(r, 60)
}

// ---------------------------------------------------------------------------------------------------- The Met

/// Hľadanie The Met → najviac [`NA_PARAMETER`] čísel diel rozložených po výsledku → otázky na podrobnosti.
fn met_hladanie(j: &Json, t: &str) -> OdpovedZdroja {
    let ids: Vec<u64> = j
        .kluc("objectIDs")
        .map(Json::pole)
        .unwrap_or(&[])
        .iter()
        .filter_map(|x| x.cislo())
        .filter(|x| *x > 0.0 && x.fract() == 0.0)
        .map(|x| x as u64)
        .collect();
    let podrobnosti = rozlozene(ids.len(), NA_PARAMETER, rozptyl(t))
        .into_iter()
        .map(|i| (format!("met:{}", ids[i]), format!("{MET_DIELO}{}", ids[i])))
        .collect();
    OdpovedZdroja { podrobnosti, ..Default::default() }
}

/// Dielo The Met – len `isPublicDomain: true` a s obrázkom `primaryImageSmall`.
fn met_dielo(j: &Json) -> Option<Polozka> {
    let id = cele(j, "objectID")?;
    if !je_pravda(j, "isPublicDomain") {
        return None;
    }
    let adresa = text(j, "primaryImageSmall");
    if !adresa.starts_with("https://") {
        return None;
    }
    let mut autor = kratko(text(j, "artistDisplayName"), 60);
    if autor.is_empty() {
        autor = kratko(text(j, "culture"), 60);
    }
    let nazov = kratko(text(j, "title"), 100);
    if nazov.is_empty() {
        return None;
    }
    let odkaz = match text(j, "objectURL") {
        u if u.starts_with("https://") => u.to_string(),
        _ => format!("https://www.metmuseum.org/art/collection/search/{id}"),
    };
    Some(Polozka {
        id: format!("met:{id}"),
        adresa: adresa.to_string(),
        autor,
        nazov,
        rok: kratko(text(j, "objectDate"), 40),
        licencia: Some(Licencia::VolneDielo),
        zdroj: "The Metropolitan Museum of Art".into(),
        odkaz,
    })
}

// -------------------------------------------------------------------------------------------------------- AIC

/// Hľadanie AIC – diela s `is_public_domain: true` a `image_id`; obrázok IIIF (`config.iiif_url`).
fn aic(j: &Json, iiif: &str) -> OdpovedZdroja {
    let mut o = OdpovedZdroja::default();
    for d in j.kluc("data").map(Json::pole).unwrap_or(&[]) {
        match aic_dielo(d, iiif) {
            Some(p) if o.polozky.len() < NA_PARAMETER => o.polozky.push(p),
            _ => o.preskocene += 1,
        }
    }
    o
}

fn aic_dielo(d: &Json, iiif: &str) -> Option<Polozka> {
    let id = cele(d, "id")?;
    let obraz = text(d, "image_id");
    if !je_pravda(d, "is_public_domain")
        || obraz.is_empty()
        || !obraz.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || !iiif.starts_with("https://")
    {
        return None;
    }
    let sirka_originalu =
        d.kluc("thumbnail").and_then(|t| t.kluc("width")).and_then(Json::cislo).unwrap_or(0.0);
    let sirka = if sirka_originalu >= AIC_SIRKA as f64 { AIC_SIRKA } else { AIC_SIRKA_MALA };
    let mut autor = kratko(text(d, "artist_title"), 60);
    if autor.is_empty() {
        autor = bez_zatvorky(text(d, "artist_display"));
    }
    let nazov = kratko(text(d, "title"), 100);
    if nazov.is_empty() {
        return None;
    }
    Some(Polozka {
        id: format!("aic:{id}"),
        adresa: format!("{}/{obraz}/full/{sirka},/0/default.jpg", iiif.trim_end_matches('/')),
        autor,
        nazov,
        rok: kratko(text(d, "date_display"), 40),
        licencia: Some(Licencia::VolneDielo),
        zdroj: "Art Institute of Chicago".into(),
        odkaz: format!("https://www.artic.edu/artworks/{id}"),
    })
}

// -------------------------------------------------------------------------------------------------------- CMA

/// Zoznam CMA – len `share_license_status: "CC0"` s obrázkom `print` (alebo `web`).
fn cma(j: &Json) -> OdpovedZdroja {
    let mut o = OdpovedZdroja::default();
    for d in j.kluc("data").map(Json::pole).unwrap_or(&[]) {
        match cma_dielo(d) {
            Some(p) if o.polozky.len() < NA_PARAMETER => o.polozky.push(p),
            _ => o.preskocene += 1,
        }
    }
    o
}

fn cma_dielo(d: &Json) -> Option<Polozka> {
    let id = cele(d, "id")?;
    if text(d, "share_license_status") != "CC0" {
        return None;
    }
    let obrazky = d.kluc("images")?;
    let adresa = ["print", "web"]
        .iter()
        .filter_map(|k| obrazky.kluc(k))
        .map(|o| text(o, "url"))
        .find(|u| u.starts_with("https://"))?;
    let autor = d
        .kluc("creators")
        .map(Json::pole)
        .and_then(|c| c.first())
        .map(|c| bez_zatvorky(text(c, "description")))
        .filter(|a| !a.is_empty())
        .or_else(|| {
            d.kluc("culture")
                .map(Json::pole)
                .and_then(|c| c.first())
                .and_then(Json::text)
                .map(|c| kratko(c, 60))
        })
        .unwrap_or_default();
    let nazov = kratko(text(d, "title"), 100);
    if nazov.is_empty() {
        return None;
    }
    let odkaz = match text(d, "url") {
        u if u.starts_with("https://") => u.to_string(),
        _ => format!("https://clevelandart.org/art/{}", do_adresy(text(d, "accession_number"))),
    };
    Some(Polozka {
        id: format!("cma:{id}"),
        adresa: adresa.to_string(),
        autor,
        nazov,
        rok: kratko(text(d, "creation_date"), 40),
        licencia: Some(Licencia::Cc0),
        zdroj: "Cleveland Museum of Art".into(),
        odkaz,
    })
}

// --------------------------------------------------------------------------------------------------- Web umenia

/// Platné ID diela Webu umenia (`SVK:SNG.O_614`, `SVK:SNG.UP-DK_4490`, `SVK:SNG.A_1631-54`).
pub fn je_id_webumenia(id: &str) -> bool {
    (5..=80).contains(&id.len())
        && id.as_bytes()[3] == b':'
        && id[..3].bytes().all(|b| b.is_ascii_uppercase())
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'.' | b'_' | b'-'))
}

/// Adresa stránky diela (prázdna pri neplatnom ID).
pub fn adresa_diela_webumenia(id: &str) -> String {
    if je_id_webumenia(id) { format!("{WEBUMENIA}/dielo/{id}") } else { String::new() }
}

/// Hodnota atribútu `meno="…"` alebo `meno='…'` v jednej značke HTML (bez rozlíšenia veľkosti písmen mena).
fn atribut<'a>(znacka: &'a str, meno: &str) -> Option<&'a str> {
    let male = znacka.to_ascii_lowercase();
    let mut od = 0;
    while let Some(i) = male[od..].find(meno) {
        let i = od + i;
        od = i + meno.len();
        let pred_ok = i == 0 || male.as_bytes()[i - 1].is_ascii_whitespace();
        let za = male[od..].trim_start();
        if !pred_ok || !za.starts_with('=') {
            continue;
        }
        let zac = znacka.len() - za.len() + 1;
        let zvysok = znacka[zac..].trim_start();
        let q = zvysok.chars().next()?;
        if q != '"' && q != '\'' {
            return None;
        }
        let telo = &zvysok[1..];
        return telo.find(q).map(|k| &telo[..k]);
    }
    None
}

/// Obsah `<meta property|name="kluc" content="…">` (entity rozvinuté).
pub fn meta(html: &str, kluc: &str) -> Option<String> {
    let mut od = 0;
    let male = html.to_ascii_lowercase();
    while let Some(i) = male[od..].find("<meta") {
        let zac = od + i;
        let kon = male[zac..].find('>').map_or(html.len(), |k| zac + k);
        let znacka = &html[zac..kon];
        od = kon;
        let meno = atribut(znacka, "property").or_else(|| atribut(znacka, "name"));
        if meno.is_some_and(|m| m.eq_ignore_ascii_case(kluc)) {
            return atribut(znacka, "content").map(|c| text_z_html(c, 400));
        }
    }
    None
}

/// ID diel z odkazov `/dielo/<ID>` (bez `/zoom`, `/stiahnut` …), v poradí na stránke, každé raz.
pub fn diela_v_html(html: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for (i, _) in html.match_indices("/dielo/") {
        let za = &html[i + 7..];
        let k = za
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, ':' | '.' | '_' | '-')))
            .unwrap_or(za.len());
        let id = &za[..k];
        let dalsi = za[k..].chars().next();
        if matches!(dalsi, Some('"' | '\'' | '?' | '#')) && je_id_webumenia(id) && !v.iter().any(|x| x == id)
        {
            v.push(id.to_string());
            // H249: strop (zmenená stránka s desaťtisícmi odkazov nesmie byť kvadratická – CPU krabičky)
            if v.len() >= 100 {
                break;
            }
        }
    }
    v
}

/// Datovanie z `og:description` („maliarstvo, datovanie: 19. storočie, 1880-1885, miery: …“ → „1880–1885“).
pub fn datovanie_webumenia(popis: &str) -> String {
    let Some(i) = popis.find("datovanie:") else { return String::new() };
    let za = &popis[i + "datovanie:".len()..];
    let d = za.split(", miery").next().unwrap_or(za).trim().trim_end_matches(',');
    let s_rokom = d.rsplit(", ").find(|c| c.bytes().filter(u8::is_ascii_digit).count() >= 4);
    kratko(&s_rokom.unwrap_or(d).replace('-', "–"), 40)
}

/// Galéria z odkazu katalógu `gallery=…` alebo podľa kódu v ID; inak „Web umenia“.
pub fn galeria_webumenia(html: &str, id: &str) -> String {
    if let Some(i) = html.find("gallery=") {
        let za = &html[i + 8..];
        // H249: koniec hodnoty najviac 200 bajtov ďalej – inak sa galéria neberie (rez na 200 bajtoch mohol padnúť
        // uprostred viacbajtového znaku UTF-8 → pád vlákna)
        let k = za.find(['"', '\'', '&']).unwrap_or(za.len());
        let g = if k <= 200 { dekoduj_adresu(&za[..k]) } else { String::new() };
        let g = g.split(", ").next().unwrap_or(&g).trim().to_string();
        if !g.is_empty() && g.chars().any(char::is_alphabetic) {
            return kratko(&g, 60);
        }
    }
    let kod = id.get(4..).and_then(|z| z.split('.').next()).unwrap_or("");
    match kod {
        "SNG" => "Slovenská národná galéria",
        "GMB" => "Galéria mesta Bratislavy",
        "VSG" => "Východoslovenská galéria",
        "SGB" => "Stredoslovenská galéria",
        "OGD" => "Oravská galéria",
        _ => "Web umenia",
    }
    .to_string()
}

/// Percentové kódovanie (`%C3%A1`) a `+` → text (neplatné bajty nahradené).
fn dekoduj_adresu(t: &str) -> String {
    let b = t.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                match std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok())
                {
                    Some(x) => {
                        v.push(x);
                        i += 3;
                        continue;
                    }
                    None => v.push(b'%'),
                }
            }
            b'+' => v.push(b' '),
            x => v.push(x),
        }
        i += 1;
    }
    String::from_utf8_lossy(&v).into_owned()
}

/// Stránka Webu umenia: dielo (`og:image` z `/images/diela/`) → položka, ak je voľné; inak stránka autora →
/// otázky na najviac [`NA_PARAMETER`] diel.
fn webumenia(html: &str) -> OdpovedZdroja {
    let mut o = OdpovedZdroja::default();
    let obraz = meta(html, "og:image").unwrap_or_default();
    if obraz.contains("/images/diela/") {
        match webumenia_dielo(html) {
            Some(p) => o.polozky.push(p),
            None => o.preskocene = 1,
        }
        return o;
    }
    for id in diela_v_html(html).into_iter().take(NA_PARAMETER) {
        let a = adresa_diela_webumenia(&id);
        o.podrobnosti.push((format!("webumenia:{id}"), a));
    }
    o
}

/// Dielo Webu umenia – **len voľné dielo**: odkaz `/dielo/<ID>/stiahnut` a text „voľné dielo“ (alebo odznak
/// `license/zero.svg`).
pub fn webumenia_dielo(html: &str) -> Option<Polozka> {
    let obraz = meta(html, "og:image")?;
    if !obraz.starts_with("https://") || !obraz.contains("/images/diela/") {
        return None;
    }
    // ID z odkazu na stiahnutie – H249: len odkaz **toho istého diela** ako `og:image` (`…/SVK_SNG.O_614/…`);
    // odkaz na stiahnutie iného (voľného) diela na stránke chráneného diela sa nesmie počítať
    let id = html
        .match_indices("/dielo/")
        .filter_map(|(i, _)| {
            let za = &html[i + 7..];
            let k = za.find('/')?;
            let id = &za[..k];
            (za[k..].starts_with("/stiahnut")
                && je_id_webumenia(id)
                && obraz.contains(&format!("/{}/", id.replace(':', "_"))))
            .then(|| id.to_string())
        })
        .next()?;
    let male = html.to_lowercase();
    let volne = male.contains("voľné dielo") || male.contains("license/zero.svg");
    if !volne {
        return None;
    }
    let titul = meta(html, "og:title")?;
    let (autor, nazov) = match titul.split_once(" – ") {
        Some((a, n)) => (kratko(a, 60), kratko(n, 100)),
        None => (String::new(), kratko(&titul, 100)),
    };
    if nazov.is_empty() {
        return None;
    }
    let rok = datovanie_webumenia(&meta(html, "og:description").unwrap_or_default());
    let galeria = galeria_webumenia(html, &id);
    Some(Polozka {
        id: format!("webumenia:{id}"),
        adresa: obraz,
        autor,
        nazov,
        rok,
        licencia: Some(Licencia::VolneDielo),
        zdroj: format!("{galeria} – webumenia.sk"),
        odkaz: format!("{WEBUMENIA}/dielo/{id}"),
    })
}

// ------------------------------------------------------------------------------------------------------ popis

/// **Popis diela na obrazovku** (malým písmom dole, 2 riadky – C `album::RIADKOV_POPISU`): dielo
/// „Autor – Názov (rok)“ a kredit „Galéria · Voľné dielo“; Commons „Názov“ a „Foto: autor · licencia · Wikimedia
/// Commons“ (autor je fotograf, dielo na fotke nie je voľné dielo). Jazyk `cs`, `sk`, `en` (iný → sk).
pub fn popis_riadky(p: &Polozka, jazyk: &str) -> Vec<String> {
    let lic = p.licencia.as_ref();
    let mut kredit: Vec<String> = Vec::new();
    let dielo = if p.id.starts_with("commons:") {
        if !p.autor.is_empty() {
            kredit.push(format!("{}: {}", if jazyk == "en" { "Photo" } else { "Foto" }, p.autor));
        }
        kredit.extend(lic.map(|l| l.text(jazyk)));
        kredit.push("Wikimedia Commons".into());
        p.nazov.clone()
    } else {
        kredit.push(p.zdroj.clone());
        kredit.extend(lic.map(|l| match l {
            Licencia::VolneDielo | Licencia::Cc0 => match jazyk {
                "cs" => "Volné dílo".to_string(),
                "en" => "Public domain".to_string(),
                _ => "Voľné dielo".to_string(),
            },
            l => l.text(jazyk),
        }));
        let mut d = String::new();
        if !p.autor.is_empty() {
            d = format!("{} – ", p.autor);
        }
        d += &p.nazov;
        if !p.rok.is_empty() {
            d += &format!(" ({})", p.rok);
        }
        d
    };
    let kredit = kredit.into_iter().filter(|x| !x.trim().is_empty()).collect::<Vec<_>>().join(" · ");
    [dielo, kredit].into_iter().filter(|x| !x.trim().is_empty()).collect()
}

/// Popis v jednom riadku („Autor – Názov (rok) · Galéria · Voľné dielo“) – [`popis_riadky`] spojené ` · `.
pub fn popis(p: &Polozka, jazyk: &str) -> String {
    popis_riadky(p, jazyk).join(" · ")
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// **H241 – The Met:** hľadanie → čísla diel rozložené po výsledku (najviac 10, každé raz) ako otázky na
    /// podrobnosti; dielo len `isPublicDomain: true` s `primaryImageSmall`; autor, názov, rok, odkaz, licencia.
    #[test]
    fn h241_met() {
        let ids: Vec<String> = (1..=95).map(|i| (1000 + i).to_string()).collect();
        let telo = format!(r#"{{"total":95,"objectIDs":[{}]}}"#, ids.join(","));
        let o = rozober(telo.as_bytes()).unwrap();
        assert_eq!(o.podrobnosti.len(), NA_PARAMETER);
        assert!(o.polozky.is_empty() && o.pokracovanie.is_none());
        let (id, a) = &o.podrobnosti[0];
        assert!(id.starts_with("met:10") && a.starts_with(MET_DIELO), "{id} {a}");
        let posledne: u64 = o.podrobnosti[9].0[4..].parse().unwrap();
        assert!(posledne > 1080, "aj diela z konca výsledku: {posledne}");
        let mut v: Vec<&String> = o.podrobnosti.iter().map(|x| &x.0).collect();
        v.dedup();
        assert_eq!(v.len(), NA_PARAMETER);
        assert_eq!(rozober(br#"{"total":0,"objectIDs":null}"#).unwrap(), OdpovedZdroja::default());

        let dielo = r#"{"objectID":436535,"isPublicDomain":true,
            "primaryImage":"https://images.metmuseum.org/CRDImages/ep/original/X.jpg",
            "primaryImageSmall":"https://images.metmuseum.org/CRDImages/ep/web-large/X.jpg",
            "artistDisplayName":"Vincent van Gogh","title":"Wheat Field with Cypresses","objectDate":"1889",
            "objectURL":"https://www.metmuseum.org/art/collection/search/436535","culture":""}"#;
        let o = rozober(dielo.as_bytes()).unwrap();
        let p = &o.polozky[0];
        assert_eq!(p.id, "met:436535");
        assert_eq!(p.adresa, "https://images.metmuseum.org/CRDImages/ep/web-large/X.jpg");
        assert_eq!(
            (p.autor.as_str(), p.nazov.as_str(), p.rok.as_str()),
            ("Vincent van Gogh", "Wheat Field with Cypresses", "1889")
        );
        assert_eq!(p.licencia, Some(Licencia::VolneDielo));
        assert_eq!(p.odkaz, "https://www.metmuseum.org/art/collection/search/436535");
        // chránené dielo, bez obrázka, bez názvu – preskočené
        for zle in [
            dielo.replace("\"isPublicDomain\":true", "\"isPublicDomain\":false"),
            dielo.replace("https://images.metmuseum.org/CRDImages/ep/web-large/X.jpg", ""),
            dielo.replace("Wheat Field with Cypresses", " "),
        ] {
            let o = rozober(zle.as_bytes()).unwrap();
            assert!(o.polozky.is_empty() && o.preskocene == 1, "{zle}");
        }
        // bez autora → kultúra
        let anonym =
            dielo.replace("Vincent van Gogh", "").replace("\"culture\":\"\"", "\"culture\":\"Japan\"");
        assert_eq!(rozober(anonym.as_bytes()).unwrap().polozky[0].autor, "Japan");
        assert!(matches!(rozober(br#"{"message":"Not a valid object"}"#), Err(ChybaZdroja::Ina(_))));
        let a = otazka("met:departmentId=11&q=painting", None, 1920);
        assert_eq!(a, format!("{MET_HLADANIE}?hasImages=true&departmentId=11&q=painting&limit=500"));
    }

    /// **H241 – AIC:** len voľné diela s `image_id`; IIIF 1686 (originál aspoň taký široký), inak 843; autor
    /// z `artist_title`, inak z `artist_display` bez zátvorky; najviac 10 z odpovede.
    #[test]
    fn h241_aic() {
        let telo = r#"{"pagination":{"total":3,"limit":10,"offset":0,"total_pages":1,"current_page":1},
          "data":[
           {"id":27992,"title":"A Sunday on La Grande Jatte — 1884","artist_title":"Georges Seurat",
            "artist_display":"Georges Seurat\nFrench, 1859–1891","date_display":"1884–86",
            "image_id":"2d484387-2509-5e8e-2c43-22f9981972eb","is_public_domain":true,
            "thumbnail":{"width":9310,"height":6237}},
           {"id":5,"title":"Malý","artist_title":null,"artist_display":"Katsushika Hokusai (Japanese, 1760–1849)",
            "date_display":"1830","image_id":"abc-1","is_public_domain":true,"thumbnail":{"width":1200}},
           {"id":6,"title":"Chránené","artist_title":"X","image_id":"abc-2","is_public_domain":false},
           {"id":7,"title":"Bez obrázka","artist_title":"Y","image_id":null,"is_public_domain":true}],
          "info":{"license_text":"…"},"config":{"iiif_url":"https://www.artic.edu/iiif/2","website_url":"http://www.artic.edu"}}"#;
        let o = rozober(telo.as_bytes()).unwrap();
        assert_eq!((o.polozky.len(), o.preskocene), (2, 2));
        let p = &o.polozky[0];
        assert_eq!(p.id, "aic:27992");
        assert_eq!(
            p.adresa,
            "https://www.artic.edu/iiif/2/2d484387-2509-5e8e-2c43-22f9981972eb/full/1686,/0/default.jpg"
        );
        assert_eq!((p.autor.as_str(), p.rok.as_str()), ("Georges Seurat", "1884–86"));
        assert_eq!(p.odkaz, "https://www.artic.edu/artworks/27992");
        assert_eq!(p.zdroj, "Art Institute of Chicago");
        let m = &o.polozky[1];
        assert!(m.adresa.ends_with("/abc-1/full/843,/0/default.jpg"), "{}", m.adresa);
        assert_eq!(m.autor, "Katsushika Hokusai");
        let a = otazka("aic:q=ukiyo-e", None, 1920);
        assert!(
            a.starts_with(&format!("{AIC_HLADANIE}?q=ukiyo-e&query%5Bterm%5D%5Bis_public_domain%5D=true")),
            "{a}"
        );
        assert!(a.contains("&fields=id,title,") && a.ends_with("&limit=10"), "{a}");
        // AIC chyba („error“ ako text) – nie Commons
        assert!(matches!(
            rozober(br#"{"status":404,"error":"Not found","detail":"x"}"#),
            Err(ChybaZdroja::Ina(_))
        ));
    }

    /// **H241 – CMA:** len `share_license_status: "CC0"`; obrázok `print`, inak `web`; autor z `creators`
    /// bez zátvorky, inak kultúra.
    #[test]
    fn h241_cma() {
        let telo = r#"{"info":{"total":3,"parameters":{"cc0":"1"}},"data":[
          {"id":135382,"accession_number":"1916.1044","share_license_status":"CC0","title":"Water Lilies",
           "creation_date":"c. 1915–1926","creators":[{"description":"Claude Monet (French, 1840–1926)","role":"artist"}],
           "url":"https://clevelandart.org/art/1916.1044",
           "images":{"web":{"url":"https://openaccess-cdn.clevelandart.org/1916.1044/1916.1044_web.jpg","width":"900"},
                     "print":{"url":"https://openaccess-cdn.clevelandart.org/1916.1044/1916.1044_print.jpg","width":"3400"}}},
          {"id":2,"share_license_status":"Copyrighted","title":"Nie","images":{"web":{"url":"https://x/y.jpg"}}},
          {"id":3,"share_license_status":"CC0","title":"Hlava","creators":[],"culture":["Spain or Northern Italy"],
           "images":{"web":{"url":"https://openaccess-cdn.clevelandart.org/3/3_web.jpg"}},"accession_number":"1953.424"}]}"#;
        let o = rozober(telo.as_bytes()).unwrap();
        assert_eq!((o.polozky.len(), o.preskocene), (2, 1));
        let p = &o.polozky[0];
        assert_eq!(p.id, "cma:135382");
        assert!(p.adresa.ends_with("_print.jpg"));
        assert_eq!((p.autor.as_str(), p.rok.as_str()), ("Claude Monet", "c. 1915–1926"));
        assert_eq!(p.licencia, Some(Licencia::Cc0));
        let h = &o.polozky[1];
        assert!(h.adresa.ends_with("_web.jpg"));
        assert_eq!(h.autor, "Spain or Northern Italy");
        assert_eq!(h.odkaz, "https://clevelandart.org/art/1953.424");
        let a = otazka("cma:type=Painting&department=Chinese%20Art", None, 1920);
        assert_eq!(
            a,
            format!("{CMA_DIELA}?cc0=1&has_image=1&type=Painting&department=Chinese%20Art&limit=10")
        );
    }

    const AUTOR: &str = r#"<!DOCTYPE html><html><head>
        <meta property="og:image" content="https://www.webumenia.sk/images/og-image-2.jpg">
        </head><body><h1>Ladislav Mednyánszky</h1>
        <a href="https://www.webumenia.sk/dielo/SVK:SNG.O_82">Hlava robotníka</a>
        <a href='/dielo/SVK:SNG.O_296?x=1'>Krajina</a> <a href="/dielo/SVK:SNG.O_82">znova</a>
        <a href="/dielo/SVK:SNG.O_296/zoom">zoom</a> <a href="/dielo/../etc">zle</a>
        <a href="/katalog?author=Medny%C3%A1nszky%2C%20Ladislav">3226 diel</a></body></html>"#;

    fn dielo(volne: bool) -> String {
        let licencia = if volne {
            r#"<a href="https://www.webumenia.sk/katalog?is_free=1" title="Public Domain"><img src="/images/license/zero.svg"> voľné dielo</a>
               <a href="https://www.webumenia.sk/dielo/SVK:SNG.O_614/stiahnut">stiahnuť</a>"#
        } else {
            r#"<img src="/images/license/cc.svg" alt="Creative Commons">"#
        };
        format!(
            r#"<html><head><meta content="Ladislav Mednyánszky – Večer na pastve" property="og:title" />
            <meta property="og:description" content="maliarstvo, datovanie: 19. storočie, 1880-1885, miery: výška 59.0 cm, šírka 80.6 cm">
            <meta property="og:image" content="https://www.webumenia.sk/images/diela/SNG/95/SVK_SNG.O_614/SVK_SNG.O_614.jpeg?1783888065">
            </head><body>{licencia}
            <a href="https://www.webumenia.sk/katalog?gallery=Slovensk%C3%A1+n%C3%A1rodn%C3%A1+gal%C3%A9ria%2C+SNG">SNG</a>
            <p>Digitálne reprodukcie voľných diel … <a href="https://creativecommons.org/publicdomain/mark/1.0/">verejné vlastníctvo (public domain)</a>
            <a href="https://www.webumenia.sk/katalog?is_free=1">Všetky voľne stiahnuteľné diela</a></p></body></html>"#
        )
    }

    /// **H241 – Web umenia:** stránka autora → otázky na diela (každé raz, bez `/zoom`, neplatné ID nie); dielo
    /// **len voľné** (text „voľné dielo“/odznak zero a odkaz na stiahnutie) – chránené dielo s rovnakými
    /// všeobecnými odkazmi na public domain sa preskočí; autor a názov z `og:title`, rok z datovania, galéria.
    #[test]
    fn h241_webumenia() {
        let o = rozober(AUTOR.as_bytes()).unwrap();
        let ids: Vec<&str> = o.podrobnosti.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(ids, ["webumenia:SVK:SNG.O_82", "webumenia:SVK:SNG.O_296"]);
        assert_eq!(o.podrobnosti[1].1, "https://www.webumenia.sk/dielo/SVK:SNG.O_296");
        let o = rozober(dielo(true).as_bytes()).unwrap();
        assert_eq!(o.polozky.len(), 1, "{o:?}");
        let p = &o.polozky[0];
        assert_eq!(p.id, "webumenia:SVK:SNG.O_614");
        assert_eq!(
            (p.autor.as_str(), p.nazov.as_str(), p.rok.as_str()),
            ("Ladislav Mednyánszky", "Večer na pastve", "1880–1885")
        );
        assert_eq!(p.zdroj, "Slovenská národná galéria – webumenia.sk");
        assert!(p.adresa.starts_with("https://www.webumenia.sk/images/diela/SNG/95/SVK_SNG.O_614/"));
        assert_eq!(p.odkaz, "https://www.webumenia.sk/dielo/SVK:SNG.O_614");
        assert_eq!(p.licencia, Some(Licencia::VolneDielo));
        let o = rozober(dielo(false).as_bytes()).unwrap();
        assert!(o.polozky.is_empty() && o.preskocene == 1, "chránené dielo sa nesmie vziať");
        assert_eq!(otazka("webumenia:autor:6478", None, 1920), "https://www.webumenia.sk/autor/6478");
        assert_eq!(
            otazka("webumenia:dielo:SVK:SNG.O_614", None, 1920),
            "https://www.webumenia.sk/dielo/SVK:SNG.O_614"
        );
        assert_eq!(otazka("webumenia:dielo:../x", None, 1920), "");
        assert_eq!(datovanie_webumenia("grafika, datovanie: 1936, miery: x"), "1936");
        assert_eq!(datovanie_webumenia("kresba, datovanie: 19. storočie"), "19. storočie");
        assert_eq!(galeria_webumenia("", "SVK:GMB.A_1"), "Galéria mesta Bratislavy");
        // H249: chránené dielo s odznakom a odkazom na stiahnutie **iného** (voľného) diela – nevezme sa
        let cudzi = dielo(true).replace("SVK:SNG.O_614/stiahnut", "SVK:SNG.O_999/stiahnut");
        let o = rozober(cudzi.as_bytes()).unwrap();
        assert!(o.polozky.is_empty() && o.preskocene == 1, "odkaz na stiahnutie iného diela");
        // H249: dlhá hodnota `gallery=` s diakritikou (rez na 200 bajtoch uprostred znaku) – bez pádu
        let dlha = format!("gallery=x{}", "á".repeat(150));
        assert_eq!(galeria_webumenia(&dlha, "SVK:SNG.O_1"), "Slovenská národná galéria");
        let mnoho: String = (0..5000).map(|i| format!("<a href=\"/dielo/SVK:SNG.O_{i}\">")).collect();
        assert_eq!(diela_v_html(&mnoho).len(), 100);
    }

    /// **H241 – Commons pri umení:** socha na výšku (1500 × 3000) sa pri celom diele vezme (fotky šetriča H240 ju
    /// odmietnu – orez 16 : 9), malá alebo príliš úzka nie; licencia a autor fotografie ako pri H240.
    #[test]
    fn h241_commons_na_vysku() {
        let stranka = |titul: &str, w: u32, h: u32, tw: u32| {
            format!(
                r#"{{"title":"File:{titul}.jpg","imageinfo":[{{"width":{w},"height":{h},"mime":"image/jpeg",
                "thumburl":"https://upload.wikimedia.org/x/{tw}px-{titul}.jpg","thumbwidth":{tw},
                "descriptionurl":"https://commons.wikimedia.org/wiki/File:{titul}.jpg",
                "extmetadata":{{"Artist":{{"value":"<a href=\"/wiki/User:J\">Ján</a>"}},
                "LicenseShortName":{{"value":"CC BY-SA 4.0"}},"ObjectName":{{"value":"{titul}"}}}}}}]}}"#
            )
        };
        let telo = format!(
            r#"{{"batchcomplete":true,"query":{{"pages":[{},{},{},{}]}}}}"#,
            stranka("Socha", 1500, 3000, 1500),
            stranka("Hrad", 4000, 2250, 1920),
            stranka("Mala", 800, 600, 800),
            stranka("Uzka", 500, 3000, 500)
        );
        let o = rozober(telo.as_bytes()).unwrap();
        let mena: Vec<&str> = o.polozky.iter().map(|p| p.nazov.as_str()).collect();
        assert_eq!(mena, ["Socha", "Hrad"]);
        assert_eq!(o.preskocene, 2);
        assert_eq!(o.polozky[0].autor, "Ján");
        assert_eq!(o.polozky[0].licencia, Some(Licencia::CcBySa("4.0".into())));
        let fotky = Commons.rozober(telo.as_bytes()).unwrap();
        assert_eq!(
            fotky.polozky.iter().map(|p| p.nazov.as_str()).collect::<Vec<_>>(),
            ["Hrad"],
            "orez 16 : 9"
        );
    }

    /// **H241 – Commons cez zdroj umenie** (H240) a popis na obrazovke.
    #[test]
    fn h241_commons_a_popis() {
        let a = otazka("commons:Sculptures by Alojz Rigele", None, 1920);
        assert!(a.contains("gcmtitle=Category%3ASculptures%20by%20Alojz%20Rigele"), "{a}");
        assert_eq!(rozober(br#"{"batchcomplete":true}"#).unwrap(), OdpovedZdroja::default());
        assert_eq!(rozober(br#"{"error":{"code":"maxlag"}}"#), Err(ChybaZdroja::Pockaj(5)));
        assert_eq!(otazka("nieco:x", None, 1920), "");
        let mut p = Polozka {
            id: "webumenia:SVK:SNG.O_614".into(),
            autor: "Ladislav Mednyánszky".into(),
            nazov: "Večer na pastve".into(),
            rok: "1880–1885".into(),
            licencia: Some(Licencia::VolneDielo),
            zdroj: "Slovenská národná galéria – webumenia.sk".into(),
            ..Default::default()
        };
        assert_eq!(
            popis(&p, "sk"),
            "Ladislav Mednyánszky – Večer na pastve (1880–1885) · Slovenská národná galéria – webumenia.sk · Voľné dielo"
        );
        p.licencia = Some(Licencia::Cc0);
        assert!(popis(&p, "en").ends_with(" · Public domain"));
        let c = Polozka {
            id: "commons:File:Socha.jpg".into(),
            autor: "Ján Novák".into(),
            nazov: "Socha".into(),
            licencia: Some(Licencia::CcBySa("4.0".into())),
            zdroj: "Wikimedia Commons".into(),
            ..Default::default()
        };
        assert_eq!(popis(&c, "sk"), "Socha · Foto: Ján Novák · CC BY-SA 4.0 · Wikimedia Commons");
        assert_eq!(popis_riadky(&c, "en"), ["Socha", "Photo: Ján Novák · CC BY-SA 4.0 · Wikimedia Commons"]);
        p.licencia = Some(Licencia::VolneDielo);
        assert_eq!(
            popis_riadky(&p, "cs"),
            [
                "Ladislav Mednyánszky – Večer na pastve (1880–1885)",
                "Slovenská národná galéria – webumenia.sk · Volné dílo"
            ]
        );
        assert_eq!(rozlozene(5, 10, 7), vec![0, 1, 2, 3, 4]);
        assert_eq!(rozlozene(100, 10, 13), (0..10).map(|i| i * 10 + 3).collect::<Vec<_>>());
    }
}

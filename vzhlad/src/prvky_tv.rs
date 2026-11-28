//! Prvky obrazovky TV krabičky – spoločné pre návrh (`examples/navrh`) aj program obrazovky (balík `tv`): rámik
//! zamerania, ikona aplikácie s popisom, karta „Pokračovať“, symboly počasia, rez hodín, pozadie domovskej obrazovky
//! TV (Domov) a panel ako jemné sklo. Texty prichádzajú zvonka (lokalizácia) – tu nie je žiadny text pre používateľa.

use crate::ikony_aplikacii::{self, Aplikacia};
use crate::kreslic::{Kreslic, zakladna_v_strede};
use crate::miery::*;
use crate::tema::{CLONA_OBRAZU, TEXT_NA_OBRAZE, Tema};
use orchidea_pismo::{Farba, zmiesaj};

/// Text rozdelený na najviac dva riadky tak, aby sa zmestil do šírky `w` (rozdelí sa pri medzere najbližšie stredu).
pub fn dva_riadky(k: &Kreslic, text: &str, w: f32, rez: Rez) -> Vec<String> {
    if k.sirka(text, rez) <= w {
        return vec![text.to_string()];
    }
    let medzery: Vec<usize> = text.char_indices().filter(|(_, c)| *c == ' ').map(|(i, _)| i).collect();
    let stred = text.len() / 2;
    match medzery.iter().min_by_key(|&&i| (i as i64 - stred as i64).abs()) {
        Some(&i) => vec![text[..i].to_string(), text[i + 1..].to_string()],
        None => vec![text.to_string()],
    }
}

/// Text zalomený do riadkov šírky najviac `w` (pri medzerách; slovo dlhšie ako `w` ostane samo v riadku).
pub fn zalom(k: &Kreslic, text: &str, w: f32, rez: Rez) -> Vec<String> {
    let mut riadky: Vec<String> = Vec::new();
    let mut riadok = String::new();
    for slovo in text.split(' ').filter(|s| !s.is_empty()) {
        let skuska = if riadok.is_empty() { slovo.to_string() } else { format!("{riadok} {slovo}") };
        if riadok.is_empty() || k.sirka(&skuska, rez) <= w {
            riadok = skuska;
        } else {
            riadky.push(std::mem::replace(&mut riadok, slovo.to_string()));
        }
    }
    if !riadok.is_empty() {
        riadky.push(riadok);
    }
    riadky
}

/// Rámik zamerania na TV (4 body, odstup 4 body).
pub fn zameranie(k: &mut Kreslic, t: &Tema, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let o = TV_ZAMERANIE_ODSTUP + TV_ZAMERANIE_HRUBKA / 2.0;
    k.ram(x - o, y - o, w + 2.0 * o, h + 2.0 * o, r + o, TV_ZAMERANIE_HRUBKA, t.zameranie);
}

/// Ikona aplikácie s popisom `popis` pod ňou (v bunke šírky `bunka`, dlhý popis na dva riadky); zameraná je o 5 %
/// väčšia, leží vyššie, má rámik a popis v plnej farbe textu.
#[allow(clippy::too_many_arguments)]
pub fn aplikacia(
    k: &mut Kreslic,
    t: &Tema,
    a: Aplikacia,
    popis: &str,
    x: f32,
    y: f32,
    s: f32,
    bunka: f32,
    rez: Rez,
    zamerana: bool,
    farba_popisu: Option<Farba>,
) {
    let q = if zamerana { TV_ZAMERANE_ZVACSENIE } else { 1.0 };
    let (zs, zx, zy) = (s * q, x - s * (q - 1.0) / 2.0, y - s * (q - 1.0) / 2.0);
    ikony_aplikacii::kresli(k, a, zx, zy, zs, zamerana);
    if zamerana {
        zameranie(k, t, zx, zy, zs, zs, zs * 0.24);
    }
    let f = farba_popisu.unwrap_or(if zamerana { t.text } else { t.text_druhy });
    // pod zameranou ikonou je rámik – popis o kúsok nižšie, aby sa ho nedotýkal
    let mut zakladna = y + s + rez.velkost + if zamerana { 28.0 } else { 20.0 };
    for r in dva_riadky(k, popis, bunka - 8.0, rez) {
        let sirka = k.sirka(&r, rez);
        k.text(&r, x + (s - sirka) / 2.0, zakladna, rez, f);
        zakladna += rez.velkost + 12.0;
    }
}

/// Ikona s popisom vpravo (Zdroje, Systém); zameraná má rámik okolo ikony aj popisu. Vráti pravý okraj popisu.
#[allow(clippy::too_many_arguments)]
pub fn polozka_vedla(
    k: &mut Kreslic,
    t: &Tema,
    a: Aplikacia,
    popis: &str,
    x: f32,
    y: f32,
    s: f32,
    rez: Rez,
    zamerana: bool,
    tlmena: bool,
) -> f32 {
    ikony_aplikacii::kresli(k, a, x, y, s, zamerana);
    if tlmena {
        // nedostupná položka (napr. nepripojený zdroj) – tlmená ikona aj popis
        let clona = if t.tmava { 0x000000 } else { 0xFFFFFF };
        k.obdlznik_a(x - 2.0, y - 2.0, s + 4.0, s + 4.0, s * 0.24, clona, 150.0);
    }
    let f = if tlmena { t.text_vypnuty } else { t.text };
    let koniec = k.text(popis, x + s + 14.0, zakladna_v_strede(y, s, rez), rez, f);
    if zamerana {
        zameranie(k, t, x - 6.0, y - 6.0, koniec - x + 18.0, s + 12.0, R_VELKE);
    }
    koniec
}

/// Obrázok (body 0xRRGGBB) s rozmermi – snímka z videa, plagát, fotka.
#[derive(Debug, Clone, Copy)]
pub struct Obrazok<'a> {
    pub body: &'a [u32],
    pub w: usize,
    pub h: usize,
}

/// Karta „Pokračovať“ – snímka z videa (alebo tlmená plocha, keď náhľad ešte nie je), názov na tmavej clone
/// dopočítanej z obrázka, priebeh pozerania `postup` 0–1.
#[allow(clippy::too_many_arguments)]
pub fn karta(
    k: &mut Kreslic,
    t: &Tema,
    obraz: Option<Obrazok>,
    nazov: &str,
    postup: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rez: Rez,
    zamerana: bool,
) {
    let q = if zamerana { TV_ZAMERANE_ZVACSENIE } else { 1.0 };
    let (zw, zh) = (w * q, h * q);
    let (zx, zy) = (x - (zw - w) / 2.0, y - (zh - h) / 2.0);
    let r = R_VELKE;
    if zamerana {
        k.tien(zx, zy, zw, zh, r, 24.0, t.tien.max(4));
    }
    let mut body: Vec<u32>;
    let (ow, oh);
    match obraz {
        Some(o) => {
            body = o.body.to_vec();
            (ow, oh) = (o.w, o.h);
        }
        None => {
            // náhľad ešte nie je – tmavá plocha s jemným prechodom (text je aj tak biely na clone)
            (ow, oh) = (((zw * k.mierka) as usize).max(1), ((zh * k.mierka) as usize).max(1));
            body = (0..ow * oh).map(|i| zmiesaj(0x1A1C22, 0x2A2D36, ((i / ow) * 255 / oh) as u8)).collect();
        }
    }
    k.obraz(&body, ow, oh, zx, zy, zw, zh, r);
    let zakladna = zy + zh - 30.0;
    let min = if t.vysoky_kontrast { 7.0 } else { 4.5 };
    let nazvy = dva_riadky(k, nazov, zw - 32.0, rez);
    let vyska_textu = nazvy.len() as f32 * (rez.velkost + 12.0) - 12.0;
    let tw = nazvy.iter().map(|r| k.sirka(r, rez)).fold(0.0, f32::max).min(zw - 32.0);
    let a = k.potrebna_clona(
        zx + 16.0,
        zakladna - vyska_textu,
        tw,
        vyska_textu,
        TEXT_NA_OBRAZE,
        CLONA_OBRAZU,
        min,
    );
    // clona nad celou šírkou od textu nadol, hore mäkký prechod (48 bodov)
    let my = zh / oh as f32;
    let od = ((zakladna - vyska_textu - 8.0 - zy) / my).max(0.0);
    for py in 0..oh {
        let v = ((od - py as f32) / (48.0 / my)).clamp(0.0, 1.0);
        let kryt = (a as f32 * (1.0 - v * v * (3.0 - 2.0 * v))).round() as u8;
        if kryt > 0 {
            for b in &mut body[py * ow..(py + 1) * ow] {
                *b = zmiesaj(*b, CLONA_OBRAZU, kryt);
            }
        }
    }
    k.obraz(&body, ow, oh, zx, zy, zw, zh, r);
    let mut z = zakladna - vyska_textu + rez.velkost;
    for r in &nazvy {
        if k.sirka(r, rez) <= zw - 32.0 {
            k.text(r, zx + 16.0, z, rez, TEXT_NA_OBRAZE);
        }
        z += rez.velkost + 12.0;
    }
    k.obdlznik(zx + 16.0, zy + zh - 14.0, zw - 32.0, 6.0, 3.0, zmiesaj(0x000000, 0xFFFFFF, 90));
    k.obdlznik(zx + 16.0, zy + zh - 14.0, (zw - 32.0) * postup.clamp(0.0, 1.0), 6.0, 3.0, t.akcent);
    if zamerana {
        zameranie(k, t, zx, zy, zw, zh, r);
    }
}

/// Stav počasia (zjednodušený z kódu služby).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StavPocasia {
    Jasno,
    Polojasno,
    Zamracene,
    Hmla,
    Dazd,
    Sneh,
    Burka,
}

impl StavPocasia {
    pub const VSETKY: [StavPocasia; 7] = [
        StavPocasia::Jasno,
        StavPocasia::Polojasno,
        StavPocasia::Zamracene,
        StavPocasia::Hmla,
        StavPocasia::Dazd,
        StavPocasia::Sneh,
        StavPocasia::Burka,
    ];
}

/// Symbol počasia veľkosti `s` (ľavý horný roh); `oblak` – farba oblaku a zrážok, `slnko` – farba slnka a blesku.
#[allow(clippy::too_many_arguments)]
pub fn pocasie(k: &mut Kreslic, p: StavPocasia, x: f32, y: f32, s: f32, oblak: Farba, slnko: Farba) {
    let q = s / 100.0;
    let oblak_tvar = |k: &mut Kreslic, dy: f32| {
        k.kruh(x + 34.0 * q, y + (58.0 + dy) * q, 18.0 * q, oblak);
        k.kruh(x + 55.0 * q, y + (46.0 + dy) * q, 24.0 * q, oblak);
        k.kruh(x + 74.0 * q, y + (60.0 + dy) * q, 16.0 * q, oblak);
        k.obdlznik(x + 18.0 * q, y + (58.0 + dy) * q, 72.0 * q, 18.0 * q, 9.0 * q, oblak);
    };
    match p {
        StavPocasia::Jasno => {
            let (cx, cy) = (x + 50.0 * q, y + 50.0 * q);
            k.kruh(cx, cy, 18.0 * q, slnko);
            for i in 0..8 {
                let u = (i as f32 * 45.0f32).to_radians();
                k.ciara(
                    (cx + 27.0 * q * u.cos(), cy + 27.0 * q * u.sin()),
                    (cx + 37.0 * q * u.cos(), cy + 37.0 * q * u.sin()),
                    6.0 * q,
                    slnko,
                );
            }
        }
        StavPocasia::Polojasno => {
            k.kruh(x + 66.0 * q, y + 34.0 * q, 16.0 * q, slnko);
            oblak_tvar(k, 4.0);
        }
        StavPocasia::Zamracene => oblak_tvar(k, 0.0),
        StavPocasia::Hmla => {
            for (i, dx) in [0.0, 10.0, 4.0].iter().enumerate() {
                let yy = y + (40.0 + i as f32 * 16.0) * q;
                k.ciara((x + (18.0 + dx) * q, yy), (x + (82.0 - dx) * q, yy), 7.0 * q, oblak);
            }
        }
        StavPocasia::Dazd => {
            oblak_tvar(k, -8.0);
            for dx in [32.0, 50.0, 68.0] {
                k.ciara((x + dx * q, y + 80.0 * q), (x + (dx - 5.0) * q, y + 92.0 * q), 5.0 * q, oblak);
            }
        }
        StavPocasia::Sneh => {
            oblak_tvar(k, -8.0);
            for dx in [32.0, 50.0, 68.0] {
                k.kruh(x + dx * q, y + 86.0 * q, 4.5 * q, oblak);
            }
        }
        StavPocasia::Burka => {
            oblak_tvar(k, -10.0);
            let b = |px: f32, py: f32| (x + px * q, y + py * q);
            k.mnohouholnik(
                &[b(56.0, 68.0), b(42.0, 86.0), b(52.0, 86.0), b(46.0, 98.0), b(64.0, 80.0), b(54.0, 80.0)],
                slnko,
            );
        }
    }
}

/// Veľké hodiny – tenší a vyšší rez ako titul (číslice rovnakej šírky, minúta nehýbe zvyškom).
pub fn rez_hodin(st: &StupnicaTv, nasobok: f32) -> Rez {
    Rez {
        meno: "hodiny",
        velkost: (st.titul.velkost * nasobok / 2.0).round() * 2.0,
        hrubka: st.titul.hrubka * nasobok * 0.8,
    }
}

/// Pozadie domovskej obrazovky TV – bez sivej (vlastník 28. 11. 2026: „nepáči sa mi to sivé pozadie“), statické.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PozadieDomova {
    /// 1 – uhlopriečny prechod z okolia témy s nádychom akcentu a mäkká žiara zľava hore
    Farebne,
    /// 2 – atmosféra zameraného filmu: obrázok s nízkou sýtosťou pod clonou dopočítanou z obrázka
    Atmosfera,
}

/// Nakreslí pozadie Domova na celé plátno 1920 × 1080; pri `Atmosfera` bez obrázka ostane farebné.
pub fn pozadie_domova(k: &mut Kreslic, t: &Tema, p: PozadieDomova, obraz: Option<Obrazok>) {
    let (w, h) = (1920.0, 1080.0);
    let polnoc = t.okolie == 0x000000 && !t.vysoky_kontrast;
    let zaklad = if t.tmava {
        zmiesaj(t.okolie, t.akcent, if polnoc { 10 } else { 34 })
    } else {
        zmiesaj(t.okolie, t.akcent, 26)
    };
    let tmavsi = if t.tmava { zmiesaj(t.okolie, 0x000000, 90) } else { zmiesaj(t.okolie, t.akcent, 8) };
    if let (PozadieDomova::Atmosfera, Some(o)) = (p, obraz) {
        k.obraz(o.body, o.w, o.h, 0.0, 0.0, w, h, 0.0);
        // nízka sýtosť: polovica k sivej rovnakej svietivosti
        for b in k.p.body.iter_mut() {
            let (r, g, bb) = ((*b >> 16) & 0xFF, (*b >> 8) & 0xFF, *b & 0xFF);
            let y = (r * 54 + g * 183 + bb * 19) >> 8;
            *b = zmiesaj(*b, (y << 16) | (y << 8) | y, 128);
        }
        // rezerva 20 % na sklo panelov, ktoré pozadie trochu zosvetlí (skúška meria výsledok)
        let min = if t.vysoky_kontrast { 7.0 } else { 4.5 } * 1.2;
        let a = k.potrebna_clona(0.0, 0.0, w, h, t.text_druhy, zaklad, min);
        k.clona(0.0, 0.0, w, h, zaklad, a.max(150));
        // vlastník 12:43: celé pozadie „iba trošíčku tmavšie“ – o 8 %
        k.clona(0.0, 0.0, w, h, 0x000000, 20);
        return;
    }
    k.obdlznik_s_prechodom(0.0, 0.0, w, h, 0.0, zaklad, tmavsi);
    // mäkká žiara akcentu zľava hore (kruhový prechod, slabne do stratena)
    let (m, pw) = (k.mierka, k.p.sirka);
    let (cx, cy, rr) = (w * 0.18, h * 0.05, w * 0.55);
    let ziara = if t.tmava { t.akcent } else { 0xFFFFFF };
    let sila = if polnoc {
        26.0
    } else if t.tmava {
        46.0
    } else {
        120.0
    };
    for py in 0..k.p.vyska {
        for px in 0..pw {
            let d = ((px as f32 / m - cx).hypot(py as f32 / m - cy) / rr).min(1.0);
            let a = (sila * (1.0 - d) * (1.0 - d)).round() as u8;
            if a > 0 {
                let i = py * pw + px;
                k.p.body[i] = zmiesaj(k.p.body[i], ziara, a);
            }
        }
    }
    // vlastník 12:43: celé pozadie „iba trošíčku tmavšie“ – o 8 %
    k.clona(0.0, 0.0, w, h, 0x000000, 20);
}

/// Panel ako jemné sklo (nie sivá plocha): mierne svetlejšia výplň s nádychom pozadia, svetlý lem hore a mäkký tieň
/// pod panelom (svetlo zhora zľava ako pri ikonách). Nadpis v reze `rez`, ak je.
#[allow(clippy::too_many_arguments)]
pub fn panel(k: &mut Kreslic, t: &Tema, x: f32, y: f32, w: f32, h: f32, nadpis: Option<&str>, rez: Rez) {
    let r = 24.0;
    k.tien_mimo(x, y, w, h, r, 10.0, 28.0, if t.tmava { 90 } else { 40 });
    if t.tmava {
        k.obdlznik_a(x, y, w, h, r, 0xFFFFFF, if t.vysoky_kontrast { 14.0 } else { 12.0 });
    } else {
        k.obdlznik_a(x, y, w, h, r, 0xFFFFFF, 70.0);
    }
    k.lem_svetla(x, y, w, h, r, 1.5, 0xFFFFFF, if t.tmava { 60 } else { 150 });
    if t.vysoky_kontrast {
        k.ram_dnu(x, y, w, h, r, 2.0, t.okraj_silny);
    }
    if let Some(n) = nadpis {
        k.text(n, x + 32.0, y + 32.0 + rez.velkost, rez, t.text);
    }
}

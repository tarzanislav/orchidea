//! Prvky obrazovky TV krabičky – spoločné pre návrh (`examples/navrh`) aj program obrazovky (balík `tv`): rámik
//! zamerania, ikona aplikácie s popisom, karta „Pokračovať“, symboly počasia, rez hodín, pozadie domovskej obrazovky
//! TV (Domov) a panel ako jemné sklo. Texty prichádzajú zvonka (lokalizácia) – tu nie je žiadny text pre používateľa.

use crate::ikony_aplikacii::{self, Aplikacia};
use crate::kreslic::{Kreslic, bajt, zakladna_v_strede, zmiesaj_usek};
use crate::miery::*;
use crate::tema::{CLONA_OBRAZU, TEXT_NA_OBRAZE, Tema};
use orchidea_pismo::{Farba, Platno, zmiesaj};

/// Rozstup riadkov textu s rezom `rez` (od účaria k účariu): diakritika nad veľkým písmenom (1,3 výšky
/// veľkého písmena) a dolný ťah (0,32) susedných riadkov sa nedotknú pri žiadnej veľkosti písma.
pub fn rozstup_riadkov(rez: Rez) -> f32 {
    (orchidea_pismo::HORE - orchidea_pismo::DOLE) * rez.velkost + rez.hrubka
}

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

/// Najviac dva riadky, každý najviac `w` široký: krátky text ako [`dva_riadky`] (rozdelený pri strednej medzere),
/// dlhší zalomený a druhý riadok skrátený „…“ (meno od vlastníka alebo zdroja môže byť ľubovoľne dlhé).
pub fn dva_riadky_v_sirke(k: &Kreslic, text: &str, w: f32, rez: Rez) -> Vec<String> {
    let v = dva_riadky(k, text, w, rez);
    if v.iter().all(|r| k.sirka(r, rez) <= w) {
        return v;
    }
    let skrat = |t: &str| -> String {
        if k.sirka(t, rez) <= w {
            return t.to_string();
        }
        let mut z: Vec<char> = t.chars().collect();
        while !z.is_empty() {
            z.pop();
            let s = format!("{}…", z.iter().collect::<String>().trim_end());
            if k.sirka(&s, rez) <= w {
                return s;
            }
        }
        String::new()
    };
    let mut r = zalom(k, text, w, rez);
    if r.len() > 2 {
        let zvysok = r[1..].join(" ");
        r.truncate(1);
        r.push(format!("{zvysok}…"));
    }
    r.iter().map(|t| skrat(t)).filter(|t| !t.is_empty()).collect()
}

/// Text skrátený „…“ na šírku `w` (celý, keď sa zmestí; prázdny, keď sa nezmestí ani jeden znak).
pub fn skrat_na(k: &Kreslic, text: &str, w: f32, rez: Rez) -> String {
    if k.sirka(text, rez) <= w {
        return text.to_string();
    }
    let mut z: Vec<char> = text.chars().collect();
    while !z.is_empty() {
        z.pop();
        let s = format!("{}…", z.iter().collect::<String>().trim_end());
        if k.sirka(&s, rez) <= w {
            return s;
        }
    }
    String::new()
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

/// Šírka zvislého posuvníka zoznamu na TV v bodoch pri referencii (násobí sa mierkou stupnice).
pub const SIRKA_POSUVNIKA: f32 = 8.0;

/// Zvislý posuvník zoznamu na TV – **náznak, že zoznam pokračuje** (vlastník 5. 12. 2026): tenká dráha vo farbe
/// okraja a jazdec v druhej farbe textu s dĺžkou podľa viditeľnej časti. Kreslí sa len, keď sa obsah nezmestí;
/// `od`, `vidno` a `spolu` v rovnakých jednotkách (riadky alebo body). Vráti, či sa kreslil.
#[allow(clippy::too_many_arguments)]
pub fn posuvnik(
    k: &mut Kreslic,
    t: &Tema,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    od: f32,
    vidno: f32,
    spolu: f32,
) -> bool {
    if spolu <= vidno + 0.01 || h <= 0.0 || w <= 0.0 {
        return false;
    }
    k.obdlznik(x, y, w, h, w / 2.0, t.okraj);
    let jh = (h * vidno / spolu).clamp((3.0 * w).min(h), h);
    let jy = y + (h - jh) * (od / (spolu - vidno)).clamp(0.0, 1.0);
    k.obdlznik(x, jy, w, jh, w / 2.0, t.text_druhy);
    true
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
    aplikacia_s_ikonou(k, t, a, None, popis, x, y, s, bunka, rez, zamerana, farba_popisu);
}

/// Ako [`aplikacia`], ale dlaždica môže mať vlastný obraz (`vlastna` – štvorec dlaždice, napr. ikona z karty
/// vlastníka zložená na podklad); bez neho naša ikona aplikácie `a`.
#[allow(clippy::too_many_arguments)]
pub fn aplikacia_s_ikonou(
    k: &mut Kreslic,
    t: &Tema,
    a: Aplikacia,
    vlastna: Option<Obrazok<'_>>,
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
    match vlastna {
        Some(o) => ikony_aplikacii::kresli_obraz(k, a, o.body, o.w, o.h, zx, zy, zs, zamerana),
        None => ikony_aplikacii::kresli(k, a, zx, zy, zs, zamerana),
    }
    if zamerana {
        zameranie(k, t, zx, zy, zs, zs, zs * 0.24);
    }
    let f = farba_popisu.unwrap_or(if zamerana { t.text } else { t.text_druhy });
    for (i, r) in dva_riadky_v_sirke(k, popis, bunka - 8.0, rez).iter().enumerate() {
        let sirka = k.sirka(r, rez);
        k.text(r, x + (s - sirka) / 2.0, zakladna_popisu(y, s, rez, zamerana, i), rez, f);
    }
}

/// Základná čiara riadku `riadok` (0, 1) popisu pod ikonou aplikácie (ikona `s` bodov od `y`, rez `rez`); pod
/// zameranou ikonou je rámik – popis o kúsok nižšie, aby sa ho nedotýkal. (H161: aj podnázov dlaždice na Domove.)
pub fn zakladna_popisu(y: f32, s: f32, rez: Rez, zamerana: bool, riadok: usize) -> f32 {
    let mut z = y + s + rez.velkost + if zamerana { 28.0 } else { 20.0 };
    for _ in 0..riadok {
        z += rez.velkost + 12.0;
    }
    z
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
    let zakladna = zy + zh - 30.0;
    let min = if t.vysoky_kontrast { 7.0 } else { 4.5 };
    let nazvy = dva_riadky(k, nazov, zw - 32.0, rez);
    let vyska_textu = nazvy.len() as f32 * (rez.velkost + 12.0) - 12.0;
    let tw = nazvy.iter().map(|r| k.sirka(r, rez)).fold(0.0, f32::max).min(zw - 32.0);
    // prvé kreslenie slúži len na meranie clony pod textom a na okraj karty (zaoblené rohy sa pri druhom kreslení
    // miešajú s ním); vnútro druhé kreslenie celé prepíše – kreslí sa preto len pás textu a okraj
    obraz_na_meranie(
        k,
        &body,
        ow,
        oh,
        (zx, zy, zw, zh, r),
        (zx + 16.0, zakladna - vyska_textu, tw, vyska_textu),
    );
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

/// Prvé kreslenie náhľadu karty (pred clonou) len tam, kde na ňom záleží: okraj karty (body s krytím pod 1 sa pri
/// druhom kreslení miešajú s týmto) a pás textu `text` (meria sa v ňom clona). Kreslí sa v nepretínajúcich sa
/// obdĺžnikoch (pás hore a dole cez celú šírku po koniec rohov, boky medzi nimi, pás textu vnútri) – každý bod
/// najviac raz a bod po bode ako celé kreslenie (obraz bodu nezávisí od orezania). Vnútro mimo pásu textu druhé
/// kreslenie prepíše celé. Pri malej karte (pásy by sa prekrývali) celé kreslenie.
fn obraz_na_meranie(
    k: &mut Kreslic,
    body: &[u32],
    ow: usize,
    oh: usize,
    (x, y, w, h, r): (f32, f32, f32, f32, f32),
    (tx, ty, tw, th): (f32, f32, f32, f32),
) {
    let m = k.mierka;
    let povodny = k.orez();
    let (cx0, cy0, cx1, cy1) = povodny.unwrap_or((0, 0, k.p.sirka, k.p.vyska));
    let bod = |v: f32| v.floor() as i64;
    let (l0, l1) = (bod(x * m) - 2, bod(x * m) + 3);
    let (p0, p1) = (bod((x + w) * m) - 2, bod((x + w) * m) + 3);
    let (h0, h1) = (bod(y * m) - 2, bod((y + r.min(h / 2.0).min(w / 2.0)) * m) + 3);
    let (d0, d1) = (bod((y + h - r.min(h / 2.0).min(w / 2.0)) * m) - 2, bod((y + h) * m) + 3);
    let rozumne = [x, y, w, h, r, tx, ty, tw, th].iter().all(|v| v.is_finite()) && m > 0.0;
    if !rozumne || l1 >= p0 || h1 >= d0 {
        k.obraz(body, ow, oh, x, y, w, h, r);
        return;
    }
    // pás textu ako v `Kreslic::potrebna_clona`
    let (t0, t1) = (bod(tx * m).max(0), ((tx + tw) * m).ceil() as i64);
    let (u0, u1) = (bod(ty * m).max(0), ((ty + th) * m).ceil() as i64);
    let obdlzniky = [
        (i64::MIN, h0.min(h1), i64::MAX, h1),
        (i64::MIN, d0, i64::MAX, d1),
        (l0, h1, l1, d0),
        (p0, h1, p1, d0),
        (t0.max(l1), u0.max(h1), t1.min(p0), u1.min(d0)),
    ];
    for (a0, b0, a1, b1) in obdlzniky {
        let ox0 = a0.max(cx0 as i64);
        let oy0 = b0.max(cy0 as i64);
        let ox1 = a1.min(cx1 as i64);
        let oy1 = b1.min(cy1 as i64);
        if ox0 < ox1 && oy0 < oy1 {
            k.nastav_orez(Some((ox0 as usize, oy0 as usize, ox1 as usize, oy1 as usize)));
            k.obraz(body, ow, oh, x, y, w, h, r);
        }
    }
    k.nastav_orez(povodny);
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
    let f = FarbyPocasia { oblak, slnko, dazd: oblak, sneh: oblak, blesk: slnko, hmla: oblak };
    pocasie_s(k, p, x, y, s, f);
}

/// **H238:** farby častí symbolu počasia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FarbyPocasia {
    pub oblak: Farba,
    pub slnko: Farba,
    pub dazd: Farba,
    pub sneh: Farba,
    pub blesk: Farba,
    pub hmla: Farba,
}

/// **H238 (vlastník 12. 12. 11:11 – „farebné symboly počasia“):** jasno teplá žltá a oranžová, oblak svetlosivý, dážď
/// modré kvapky, sneh bledomodrý, búrka žltý blesk, hmla sivá. Na tmavej ploche každá farba ≥ 3 : 1 (WCAG 1.4.11 –
/// skúška `h238_farby_pocasia_kontrast`); svetlá téma tmavšie odtiene, téma s vysokým kontrastom farby textu
/// a hviezdy témy.
pub fn farby_pocasia(t: &Tema) -> FarbyPocasia {
    if t.vysoky_kontrast {
        return FarbyPocasia {
            oblak: t.text,
            slnko: t.hviezda,
            dazd: t.text,
            sneh: t.text,
            blesk: t.hviezda,
            hmla: t.text_druhy,
        };
    }
    if t.tmava {
        FarbyPocasia {
            oblak: 0xD3D9E2,
            slnko: 0xFFB830,
            dazd: 0x5AA9FF,
            sneh: 0xCFE8FF,
            blesk: 0xFFD84A,
            hmla: 0xA3ABB6,
        }
    } else {
        FarbyPocasia {
            oblak: 0x4A5260,
            slnko: 0x8F4A00,
            dazd: 0x1A5FB0,
            sneh: 0x2F5F8C,
            blesk: 0x7A5500,
            hmla: 0x5A626D,
        }
    }
}

/// **H238:** farebný symbol počasia v téme `t` ([`farby_pocasia`]).
pub fn pocasie_farebne(k: &mut Kreslic, t: &Tema, p: StavPocasia, x: f32, y: f32, s: f32) {
    pocasie_s(k, p, x, y, s, farby_pocasia(t));
}

/// **H238 (vlastník 12. 12.: „teploty jemne podľa hodnoty – pod 0 °C studený tón, nad 25 °C teplý, inak biele“):**
/// farba teploty `c` – studený alebo teplý tón, len keď má voči ploche `plocha` aspoň 4,5 : 1 (inak text); vo svetlej
/// téme tmavé tóny (sklenený panel na svetlom pozadí je svetlejší ako plocha témy – skúška kontrastu výzdob).
pub fn farba_teploty(t: &Tema, c: i16, plocha: Farba) -> Farba {
    let ton = match c {
        ..0 => {
            if t.tmava {
                0x9FD0FF
            } else {
                0x15437A
            }
        }
        26.. => {
            if t.tmava {
                0xFFC07A
            } else {
                0x6E3000
            }
        }
        _ => return t.text,
    };
    if t.vysoky_kontrast || crate::kontrast::pomer(ton, plocha) < 4.5 { t.text } else { ton }
}

#[allow(clippy::too_many_arguments)]
fn pocasie_s(k: &mut Kreslic, p: StavPocasia, x: f32, y: f32, s: f32, f: FarbyPocasia) {
    let FarbyPocasia { oblak, slnko, dazd, sneh, blesk, hmla } = f;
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
        // **H253 (vlastník 12. 12.: „3 vodorovné nerovnako dlhé čiary“ nie sú zrozumiteľné):** hmla ako zvyčajný
        // symbol – oblak a pod ním dva pásy hmly (posunuté proti sebe), nie samé čiary
        StavPocasia::Hmla => {
            oblak_tvar(k, -14.0);
            for (yy, x1, x2) in [(78.0, 16.0, 76.0), (91.0, 26.0, 86.0)] {
                k.ciara((x + x1 * q, y + yy * q), (x + x2 * q, y + yy * q), 7.0 * q, hmla);
            }
        }
        StavPocasia::Dazd => {
            oblak_tvar(k, -8.0);
            for dx in [32.0, 50.0, 68.0] {
                k.ciara((x + dx * q, y + 80.0 * q), (x + (dx - 5.0) * q, y + 92.0 * q), 5.0 * q, dazd);
            }
        }
        StavPocasia::Sneh => {
            oblak_tvar(k, -8.0);
            for dx in [32.0, 50.0, 68.0] {
                k.kruh(x + dx * q, y + 86.0 * q, 4.5 * q, sneh);
            }
        }
        StavPocasia::Burka => {
            oblak_tvar(k, -10.0);
            let b = |px: f32, py: f32| (x + px * q, y + py * q);
            k.mnohouholnik(
                &[b(56.0, 68.0), b(42.0, 86.0), b(52.0, 86.0), b(46.0, 98.0), b(64.0, 80.0), b(54.0, 80.0)],
                blesk,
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

/// Nakreslí pozadie Domova na celé plátno 1920 × 1080; pri `Atmosfera` bez obrázka ostane farebné. **H208:**
/// ozdoby rámu (výzdoba témy) pri okraji viditeľného obrazu – orezanie televízora `okraje`
/// (`StupnicaTv::okraje`).
pub fn pozadie_domova(k: &mut Kreslic, t: &Tema, p: PozadieDomova, obraz: Option<Obrazok>, okraje: OkrajeTv) {
    if let (PozadieDomova::Atmosfera, Some(o)) = (p, obraz) {
        pozadie_z_obrazu(k, t, o, okraje);
        return;
    }
    // H27: farebné pozadie (prechod, žiara, clona – na RPi 400 ~0,5 s) nezávisí od toho, čo je na plátne (prechod
    // ho celé prekryje), ani od obsahu obrazovky – kreslí sa raz pre tému a rozmer a potom sa len kopíruje
    let kluc = KlucPozadia {
        okolie: t.okolie,
        akcent: t.akcent,
        tmava: t.tmava,
        vysoky_kontrast: t.vysoky_kontrast,
        vyzdoba: t.vyzdoba,
        okraje,
        mierka: k.mierka.to_bits(),
        sirka: k.p.sirka,
        vyska: k.p.vyska,
    };
    // H207: pri orezaní (prekreslenie len časti – kláves, karta) sa kopíruje len orezaný obdĺžnik (body mimo ostanú,
    // ako sľubuje `Kreslic::nastav_orez`); do pamäte sa pozadie kreslí vždy celé (bez orezania)
    let orez = k.orez();
    let (w, h) = (k.p.sirka, k.p.vyska);
    let kopiruj = |k: &mut Kreslic, body: &[u32]| match orez {
        None => k.p.body.copy_from_slice(body),
        Some((x0, y0, x1, y1)) => {
            let (x0, x1) = (x0.min(w), x1.clamp(x0.min(w), w));
            for y in y0.min(h)..y1.min(h) {
                let r = y * w;
                k.p.body[r + x0..r + x1].copy_from_slice(&body[r + x0..r + x1]);
            }
        }
    };
    let hotove = POZADIE.with(|c| match &*c.borrow() {
        Some((kl, body)) if *kl == kluc => {
            kopiruj(k, body);
            true
        }
        _ => false,
    });
    if !hotove {
        match orez {
            // bez orezania priamo do plátna (ako pred H207)
            None => {
                pozadie_farebne(k, t, okraje);
                POZADIE.with(|c| *c.borrow_mut() = Some((kluc, k.p.body.clone())));
            }
            // H209 d5: s orezaním do jedného plátna navyše (kreslič s malým plátnom, potom celé)
            Some(_) => {
                let mut cele = Kreslic::novy(1.0, 1.0, k.mierka, t.okolie);
                cele.p = Platno::nove(w, h, t.okolie);
                pozadie_farebne(&mut cele, t, okraje);
                kopiruj(k, &cele.p.body);
                POZADIE.with(|c| *c.borrow_mut() = Some((kluc, cele.p.body)));
            }
        }
    }
}

/// Od čoho farebné pozadie Domova závisí (téma, mierka, rozmer plátna).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KlucPozadia {
    okolie: Farba,
    akcent: Farba,
    tmava: bool,
    vysoky_kontrast: bool,
    /// H174, H201: výzdoba má v pozadí ozdoby rámu
    vyzdoba: crate::tema::Vyzdoba,
    /// H208: ozdoby rámu ležia pri okraji viditeľného obrazu
    okraje: OkrajeTv,
    mierka: u32,
    sirka: usize,
    vyska: usize,
}

thread_local! {
    /// Posledné nakreslené farebné pozadie (jedno – pri 1920 × 1080 je to 8 MB).
    static POZADIE: std::cell::RefCell<Option<(KlucPozadia, Vec<Farba>)>> = const { std::cell::RefCell::new(None) };
}

/// Pozadie 2 (atmosféra) z obrázka – mení sa s filmom, nekopíruje sa.
fn pozadie_z_obrazu(k: &mut Kreslic, t: &Tema, o: Obrazok, okraje: OkrajeTv) {
    let (w, h) = (1920.0, 1080.0);
    let zaklad = if t.tmava {
        zmiesaj(t.okolie, t.akcent, if t.okolie == 0x000000 && !t.vysoky_kontrast { 10 } else { 34 })
    } else {
        zmiesaj(t.okolie, t.akcent, 26)
    };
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
    ozdoby_pozadia(k, t, okraje);
}

/// **H174, H201:** výzdoba témy – ozdoby rámu (mimo plochy akcie, pri spodnom okraji) do pozadia; kreslia sa
/// s ním, teda raz (farebné pozadie je v pamäti `POZADIE`).
fn ozdoby_pozadia(k: &mut Kreslic, t: &Tema, okraje: OkrajeTv) {
    crate::ozdoby::ram(k, t, okraje);
}

/// Farebné pozadie: prechod, mäkká žiara akcentu zľava hore a jemné stmavenie.
fn pozadie_farebne(k: &mut Kreslic, t: &Tema, okraje: OkrajeTv) {
    let (w, h) = (1920.0, 1080.0);
    let polnoc = t.okolie == 0x000000 && !t.vysoky_kontrast;
    let zaklad = if t.tmava {
        zmiesaj(t.okolie, t.akcent, if polnoc { 10 } else { 34 })
    } else {
        zmiesaj(t.okolie, t.akcent, 26)
    };
    let tmavsi = if t.tmava { zmiesaj(t.okolie, 0x000000, 90) } else { zmiesaj(t.okolie, t.akcent, 8) };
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
    // vodorovná vzdialenosť stĺpca od stredu žiary raz pre stĺpec (ten istý výpočet ako v každom bode)
    let stlpce: Vec<f32> = (0..pw).map(|px| px as f32 / m - cx).collect();
    for py in 0..k.p.vyska {
        let dy = py as f32 / m - cy;
        ziara_riadka(&mut k.p.body[py * pw..(py + 1) * pw], &stlpce, dy, rr, sila, ziara);
    }
    // vlastník 12:43: celé pozadie „iba trošíčku tmavšie“ – o 8 %
    k.clona(0.0, 0.0, w, h, 0x000000, 20);
    ozdoby_pozadia(k, t, okraje);
}

/// Krytie žiary v bode: d = vzdialenosť od stredu / polomer (najviac 1), krytie sila · (1 − d)².
#[inline]
fn krytie_ziary(dx: f32, dy: f32, rr: f32, sila: f32) -> u8 {
    let d = (dx.hypot(dy) / rr).min(1.0);
    bajt(sila * (1.0 - d) * (1.0 - d))
}

/// Jeden riadok žiary – bod po bode rovnaký ako [`ziara_riadka_po_bodoch`]: stĺpce rastú, preto vľavo od stredu
/// (dx ≤ 0) krytie neklesá a vpravo nerastie (každý krok výpočtu je monotónny) – body s rovnakým krytím tvoria
/// súvislé úseky, zmiešajú sa naraz; koniec úseku sa hľadá pri dĺžke predošlého úseku, inak delením intervalu.
/// Pri krytí 0 sa bod nemení (vpravo od prvého bodu mimo kruhu už všetky).
fn ziara_riadka(riadok: &mut [Farba], stlpce: &[f32], dy: f32, rr: f32, sila: f32, ziara: Farba) {
    if stlpce.iter().any(|v| v.is_nan()) || stlpce.windows(2).any(|d| d[0] > d[1]) {
        ziara_riadka_po_bodoch(riadok, stlpce, dy, rr, sila, ziara);
        return;
    }
    let n = riadok.len().min(stlpce.len());
    let stred = stlpce[..n].partition_point(|&dx| dx <= 0.0);
    let a = |i: usize| krytie_ziary(stlpce[i], dy, rr, sila);
    for (zac, kon) in [(0, stred), (stred, n)] {
        let mut i = zac;
        let mut dlzka = 1usize;
        while i < kon {
            let a0 = a(i);
            // a(lo) = a0; hi = kon alebo a(hi) ≠ a0
            let (mut lo, mut hi) = (i, kon);
            let g = i + dlzka;
            if g < kon {
                if a(g) != a0 {
                    hi = g;
                    if g - 1 > lo {
                        if a(g - 1) == a0 {
                            lo = g - 1;
                        } else {
                            hi = g - 1;
                        }
                    }
                } else {
                    lo = g;
                    let mut krok = 1;
                    loop {
                        let q = lo + krok;
                        if q >= kon {
                            break;
                        }
                        if a(q) != a0 {
                            hi = q;
                            break;
                        }
                        lo = q;
                        krok = (krok * 2).min(dlzka * 4);
                    }
                }
            }
            while hi - lo > 1 {
                let s = lo + (hi - lo) / 2;
                if a(s) == a0 {
                    lo = s;
                } else {
                    hi = s;
                }
            }
            if a0 > 0 {
                zmiesaj_usek(&mut riadok[i..hi], ziara, a0);
            } else if i >= stred {
                // vpravo od stredu krytie nerastie – zvyšok riadka ostáva
                break;
            }
            dlzka = hi - i;
            i = hi;
        }
    }
}

/// Pôvodný riadok žiary bod po bode (aj vzor pre skúšku).
fn ziara_riadka_po_bodoch(riadok: &mut [Farba], stlpce: &[f32], dy: f32, rr: f32, sila: f32, ziara: Farba) {
    for (b, &dx) in riadok.iter_mut().zip(stlpce) {
        let d = (dx.hypot(dy) / rr).min(1.0);
        // za stredom vzdialenosť len rastie – od prvého bodu mimo kruhu je krytie 0 až do konca riadka
        if d >= 1.0 && dx > 0.0 {
            break;
        }
        let a = bajt(sila * (1.0 - d) * (1.0 - d));
        if a > 0 {
            *b = zmiesaj(*b, ziara, a);
        }
    }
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

/// Údaje karty plagátu (film, seriál – na výšku 2 : 3).
#[derive(Debug, Clone, Copy)]
pub struct KartaPlagatu<'a> {
    pub obraz: Option<Obrazok<'a>>,
    pub nazov: &'a str,
    /// druhý riadok pod názvom (rok, sezóna) – tlmene
    pub podnazov: Option<&'a str>,
    /// priebeh pozerania 0–1 (nezobrazí sa pri 0 a pri pozretom)
    pub priebeh: Option<f32>,
    /// štítky v ľavom hornom rohu (4K, HDR, zamknuté …), najviac dva
    pub stitky: [Option<&'a str>; 2],
    /// nedostupná položka (chýbajúci diel) – tlmená
    pub tlmena: bool,
}

/// H116: texty pod kartou plagátu v **stĺpci** širšom ako plagát (vlastník 8. 12.: „postery nezväčšuj, len ich
/// horizontálne roztiahni, aby názov bol viditeľný“) – plagát leží v strede stĺpca, názov (najviac dva riadky,
/// dlhší skrátený „…“) a podnázov (rok, sezóna – menším rezom) na stred stĺpca.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextyKarty {
    /// rez názvu a rez podnázvu
    pub nazov: Rez,
    pub podnazov: Rez,
    /// ľavý okraj a šírka stĺpca (≥ šírka plagátu)
    pub x: f32,
    pub w: f32,
}

impl TextyKarty {
    /// Výška textov pod kartou výšky `h` od spodnej hrany karty po dolný ťah podnázvu (zameraná – väčší odstup,
    /// zväčšenie o 5 %; dva riadky názvu a podnázov) – na rozloženie radov mriežky.
    pub fn vyska_pod_kartou(nazov: Rez, podnazov: Rez, h: f32) -> f32 {
        28.0 + h * 0.03 + nazov.velkost + 2.0 * rozstup_riadkov(nazov)
            - orchidea_pismo::DOLE * podnazov.velkost
            + 4.0
    }
}

/// Karta plagátu: obrázok so zaoblenými rohmi (bez obrázka tlmená plocha s názvom), štítky na tmavej clone,
/// priebeh dole, pod kartou názov (dva riadky) a podnázov; zameraná je o 5 % väčšia, má tieň a rámik.
/// `popis` = rez textov pod kartou; `bez_textu` = len obrázok (karta naznačená za okrajom).
#[allow(clippy::too_many_arguments)]
pub fn karta_plagatu(
    k: &mut Kreslic,
    t: &Tema,
    p: &KartaPlagatu,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    popis: Rez,
    zamerana: bool,
    bez_textu: bool,
) {
    karta_plagatu_s(k, t, p, (x, y, w, h), popis, None, zamerana, bez_textu);
}

/// H116: karta plagátu s textami v stĺpci [`TextyKarty`] (knižnica a domov S3, VOD IPTV); `popis` = rez štítkov
/// na plagáte a názvu na plagáte bez obrázka.
#[allow(clippy::too_many_arguments)]
pub fn karta_plagatu_v_stlpci(
    k: &mut Kreslic,
    t: &Tema,
    p: &KartaPlagatu,
    (x, y, w, h): (f32, f32, f32, f32),
    popis: Rez,
    texty: TextyKarty,
    zamerana: bool,
    bez_textu: bool,
) {
    karta_plagatu_s(k, t, p, (x, y, w, h), popis, Some(texty), zamerana, bez_textu);
}

#[allow(clippy::too_many_arguments)]
fn karta_plagatu_s(
    k: &mut Kreslic,
    t: &Tema,
    p: &KartaPlagatu,
    (x, y, w, h): (f32, f32, f32, f32),
    popis: Rez,
    texty: Option<TextyKarty>,
    zamerana: bool,
    bez_textu: bool,
) {
    let q = if zamerana { TV_ZAMERANE_ZVACSENIE } else { 1.0 };
    let (zw, zh) = (w * q, h * q);
    let (zx, zy) = (x - (zw - w) / 2.0, y - (zh - h) / 2.0);
    let r = R_VELKE;
    if zamerana {
        k.tien(zx, zy, zw, zh, r, 24.0, t.tien.max(4));
    }
    match p.obraz {
        Some(o) => k.obraz(o.body, o.w, o.h, zx, zy, zw, zh, r),
        None => k.obdlznik_s_prechodom(zx, zy, zw, zh, r, zmiesaj(t.plocha_vyssia, t.akcent, 30), t.plocha),
    }
    // stmavenie pred textami – meraný kontrast je kontrast na obrazovke
    if p.tlmena {
        k.obdlznik_a(zx, zy, zw, zh, r, 0x000000, 150.0);
    }
    // H404: na úzkej karte (malý plagát Domova TV) sa názov v strede nekreslí – zmestili by sa len zlomky slov
    // („n…“); názov je pod kartou
    if p.obraz.is_none() && !bez_textu && zw - 24.0 >= 2.0 * popis.velkost {
        // bez obrázka aspoň názov v strede
        let riadky = dva_riadky(k, p.nazov, zw - 24.0, popis);
        let mut z =
            zy + zh / 2.0 - (riadky.len() as f32 - 1.0) * rozstup_riadkov(popis) / 2.0 + popis.velkost / 2.0;
        // H410: na stlmenej karte (chýba súbor – stmavená) biely text na obraze; tmavý text svetlých tém by na
        // stmavenom podklade mal kontrast len ~1,3 : 1 (na väčšom plagáte Domova sa názov v strede už kreslí)
        let f = if p.tlmena { TEXT_NA_OBRAZE } else { t.text_druhy };
        for riadok in riadky {
            if k.sirka(&riadok, popis) <= zw - 24.0 {
                k.text_v_strede(&riadok, zx, zw, z, popis, f);
            }
            z += rozstup_riadkov(popis);
        }
    }
    if !bez_textu {
        let mut sx = zx + 10.0;
        for s in p.stitky.iter().flatten() {
            let sw = k.sirka(s, popis) + 16.0;
            if sx + sw > zx + zw - 10.0 {
                break;
            }
            let sh = popis.velkost + 14.0;
            k.obdlznik_a(sx, zy + 10.0, sw, sh, sh / 2.0, CLONA_OBRAZU, 200.0);
            k.text(s, sx + 8.0, zakladna_v_strede(zy + 10.0, sh, popis), popis, TEXT_NA_OBRAZE);
            sx += sw + 6.0;
        }
    }
    if let Some(pr) = p.priebeh.filter(|pr| *pr > 0.0 && *pr < 1.0) {
        k.obdlznik(zx + 12.0, zy + zh - 14.0, zw - 24.0, 6.0, 3.0, zmiesaj(0x000000, 0xFFFFFF, 90));
        k.obdlznik(zx + 12.0, zy + zh - 14.0, (zw - 24.0) * pr, 6.0, 3.0, t.akcent);
    }
    if zamerana {
        zameranie(k, t, zx, zy, zw, zh, r);
    }
    if bez_textu {
        return;
    }
    let f = if zamerana { t.text } else { t.text_druhy };
    if let Some(tx) = texty {
        // H116: v stĺpci – názov na stred (jeden riadok, dlhší dva, potom „…“), podnázov menším rezom
        let mut z = y + h + if zamerana { 28.0 } else { 20.0 } + tx.nazov.velkost;
        for riadok in dva_riadky_v_sirke(k, p.nazov, tx.w, tx.nazov) {
            k.text_v_strede(&riadok, tx.x, tx.w, z, tx.nazov, f);
            z += rozstup_riadkov(tx.nazov);
        }
        if let Some(pn) = p.podnazov {
            let pn = skrat_na(k, pn, tx.w, tx.podnazov);
            // rok stlmenejší ako názov (posúdenie H116), pri zameraní ako doteraz
            let f = if zamerana { t.text_druhy } else { stlmeny_podnazov(t) };
            k.text_v_strede(&pn, tx.x, tx.w, z, tx.podnazov, f);
        }
        return;
    }
    // pod kartou: názov (najviac dva riadky v šírke karty) a podnázov
    let mut z = y + h + if zamerana { 28.0 } else { 20.0 } + popis.velkost;
    let mut riadky = dva_riadky(k, p.nazov, w, popis);
    riadky.truncate(2);
    for riadok in riadky {
        if k.sirka(&riadok, popis) <= w + 4.0 {
            k.text(&riadok, x, z, popis, f);
        }
        z += rozstup_riadkov(popis);
    }
    if let Some(pn) = p.podnazov
        && k.sirka(pn, popis) <= w + 4.0
    {
        k.text(pn, x, z, popis, t.text_druhy);
    }
}

/// Podnázov (rok) pod plagátom v stĺpci (posúdenie H116 – rok stlmenejší ako názov): [`Tema::text_druhy`]
/// vmiešaný do okolia, kým má voči okoliu aspoň 6 : 1 – WCAG 1.4.3 žiada 4,5 a farebné pozadie obrazovky je miestami
/// svetlejšie ako okolie (skúšky kontrastu nakreslených obrazoviek); najviac o 90/255. Téma s vysokým kontrastom
/// (7 : 1) rok nestlmí.
pub fn stlmeny_podnazov(t: &Tema) -> Farba {
    if t.vysoky_kontrast {
        return t.text_druhy;
    }
    let s = crate::kontrast::najsilnejsie_vmiesanie(t.text_druhy, t.okolie, 90, &[t.okolie], 6.0);
    orchidea_pismo::zmiesaj(t.text_druhy, t.okolie, s)
}

/// Výška bloku riadkov s rôznymi rezmi: od vrchu veľkých písmen prvého riadku po účarie posledného
/// (riadok `i` je o `rozstup_riadkov` svojho rezu pod predošlým).
fn vyska_bloku(riadky: &[(String, Rez)]) -> f32 {
    riadky.first().map_or(0.0, |(_, r)| r.velkost)
        + riadky.iter().skip(1).map(|(_, r)| rozstup_riadkov(*r)).sum::<f32>()
}

/// Veľká karta odporúčania (banner): obrázok na celú šírku, vľavo dole názov, podnázov a začiatok popisu deja
/// na clone (krytie clony podľa skutočného kontrastu), vľavo hore štítky.
#[derive(Debug, Clone, Copy)]
pub struct Banner<'a> {
    pub obraz: Option<Obrazok<'a>>,
    pub nazov: &'a str,
    pub podnazov: Option<&'a str>,
    pub popis: Option<&'a str>,
    pub stitky: [Option<&'a str>; 2],
    pub tlmeny: bool,
}

/// H57: obdĺžnik banneru – pri zameraní zväčšený o [`TV_ZAMERANE_ZVACSENIE`] okolo stredu a zarovnaný na celé
/// obrazové body v mierke `m` (obrázok pripravený na tento rozmer sa len skopíruje). Bez zamerania bez zmeny.
pub fn zvacseny_na_body(x: f32, y: f32, w: f32, h: f32, zamerany: bool, m: f32) -> (f32, f32, f32, f32) {
    if !zamerany {
        return (x, y, w, h);
    }
    let q = TV_ZAMERANE_ZVACSENIE;
    let (zw, zh) = (w * q, h * q);
    let (zx, zy) = (x - (zw - w) / 2.0, y - (zh - h) / 2.0);
    let (x0, y0) = ((zx * m).round(), (zy * m).round());
    let (x1, y1) = (((zx + zw) * m).round(), ((zy + zh) * m).round());
    (x0 / m, y0 / m, (x1 - x0) / m, (y1 - y0) / m)
}

/// Nakreslí banner; `nadpis` je rez názvu, `text` rez podnázvu a popisu. Texty, ktoré sa nezmestia na výšku,
/// sa vynechajú odspodu (najprv popis, potom podnázov). `bez_textu` – len obrázok (banner mimo bezpečnej plochy).
#[allow(clippy::too_many_arguments)]
pub fn banner(
    k: &mut Kreslic,
    t: &Tema,
    b: &Banner,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    nadpis: Rez,
    text: Rez,
    zamerany: bool,
    bez_textu: bool,
) {
    let (zx, zy, zw, zh) = zvacseny_na_body(x, y, w, h, zamerany, k.mierka);
    let r = R_VELKE;
    if zamerany {
        k.tien(zx, zy, zw, zh, r, 24.0, t.tien.max(4));
    }
    let (mut body, ow, oh) = match b.obraz {
        Some(o) => (o.body.to_vec(), o.w, o.h),
        None => {
            let (ow, oh) = (((zw * k.mierka) as usize).max(1), ((zh * k.mierka) as usize).max(1));
            let b = (0..ow * oh)
                .map(|i| {
                    zmiesaj(zmiesaj(t.plocha_vyssia, t.akcent, 40), t.plocha, ((i % ow) * 255 / ow) as u8)
                })
                .collect();
            (b, ow, oh)
        }
    };
    if b.tlmeny {
        for v in &mut body {
            *v = zmiesaj(*v, 0x000000, 150);
        }
    }
    // texty odspodu: popis (najviac dva riadky), podnázov, názov (najviac dva riadky)
    let sirka = (zw * 0.55).max(zw.min(560.0)).min(zw - 64.0);
    let mut riadky: Vec<(String, Rez)> = Vec::new();
    if !bez_textu {
        let volne = zh - 64.0 - (text.velkost + 30.0);
        let mut nazov = dva_riadky(k, b.nazov, sirka, nadpis);
        nazov.truncate(2);
        let vyska = |rr: &[(String, Rez)]| vyska_bloku(rr);
        riadky.extend(nazov.into_iter().map(|r| (r, nadpis)));
        let mut s_podnazvom = riadky.clone();
        if let Some(pn) = b.podnazov.filter(|pn| k.sirka(pn, text) <= sirka) {
            s_podnazvom.push((pn.to_string(), text));
        }
        let mut s_popisom = s_podnazvom.clone();
        if let Some(po) = b.popis {
            let mut z = zalom(k, po, sirka, text);
            if z.len() > 2 {
                z.truncate(2);
                z[1].push('…');
                while k.sirka(&z[1], text) > sirka && z[1].chars().count() > 1 {
                    let mut c: Vec<char> = z[1].chars().collect();
                    c.truncate(c.len() - 2);
                    z[1] = c.into_iter().collect::<String>() + "…";
                }
            }
            s_popisom.extend(z.into_iter().map(|r| (r, text)));
        }
        riadky = if vyska(&s_popisom) <= volne {
            s_popisom
        } else if vyska(&s_podnazvom) <= volne {
            s_podnazvom
        } else {
            riadky
        };
        if vyska(&riadky) > volne {
            riadky.clear();
        }
    }
    let vyska_textu = vyska_bloku(&riadky);
    let dole = zy + zh - 32.0;
    if !riadky.is_empty() {
        // clona podľa skutočného obrázka pod textom: obrázok sa najprv nakreslí, potom sa zmeria
        k.obraz(&body, ow, oh, zx, zy, zw, zh, r);
        let min = if t.vysoky_kontrast { 7.0 } else { 4.5 };
        let a = k.potrebna_clona(
            zx + 32.0,
            dole - vyska_textu,
            sirka,
            vyska_textu,
            TEXT_NA_OBRAZE,
            CLONA_OBRAZU,
            min,
        );
        let my = zh / oh as f32;
        let od = ((dole - vyska_textu - 16.0 - zy) / my).max(0.0);
        for py in 0..oh {
            let v = ((od - py as f32) / (64.0 / my)).clamp(0.0, 1.0);
            let kryt = (a as f32 * (1.0 - v * v * (3.0 - 2.0 * v))).round() as u8;
            if kryt > 0 {
                for c in &mut body[py * ow..(py + 1) * ow] {
                    *c = zmiesaj(*c, CLONA_OBRAZU, kryt);
                }
            }
        }
    }
    k.obraz(&body, ow, oh, zx, zy, zw, zh, r);
    let mut z = dole - vyska_textu;
    for (i, (riadok, rez)) in riadky.iter().enumerate() {
        if i > 0 {
            z += rozstup_riadkov(*rez) - rez.velkost;
        }
        z += rez.velkost;
        k.text(riadok, zx + 32.0, z, *rez, TEXT_NA_OBRAZE);
    }
    if !bez_textu {
        let mut sx = zx + 16.0;
        for s in b.stitky.iter().flatten() {
            let sw = k.sirka(s, text) + 20.0;
            if sx + sw > zx + zw - 16.0 {
                break;
            }
            let sh = text.velkost + 16.0;
            k.obdlznik_a(sx, zy + 16.0, sw, sh, sh / 2.0, CLONA_OBRAZU, 200.0);
            k.text(s, sx + 10.0, zakladna_v_strede(zy + 16.0, sh, text), text, TEXT_NA_OBRAZE);
            sx += sw + 8.0;
        }
    }
    if zamerany {
        zameranie(k, t, zx, zy, zw, zh, r);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// **H238:** farebné symboly počasia – každá farba ≥ 3 : 1 voči ploche a okoliu témy (WCAG 1.4.11) vo všetkých
    /// témach; farba teploty (studená, teplá) len s ≥ 4,5 : 1, inak text témy; 0–25 °C vždy text.
    #[test]
    fn h238_farby_pocasia_kontrast() {
        for t in crate::tema::TEMY {
            let f = farby_pocasia(t);
            for (meno, c) in [
                ("oblak", f.oblak),
                ("slnko", f.slnko),
                ("dážď", f.dazd),
                ("sneh", f.sneh),
                ("blesk", f.blesk),
                ("hmla", f.hmla),
            ] {
                for pod in [t.plocha, t.okolie, t.plocha_vyssia] {
                    let k = crate::kontrast::pomer(c, pod);
                    assert!(k >= 3.0, "{} {meno}: {k:.2} : 1 voči {pod:06X}", t.meno);
                }
            }
            for c in [-12i16, -1, 0, 12, 25, 26, 35] {
                let fc = farba_teploty(t, c, t.plocha);
                assert!(crate::kontrast::pomer(fc, t.plocha) >= 4.5, "{} {c} °C", t.meno);
                if (0..=25).contains(&c) {
                    assert_eq!(fc, t.text, "{} {c} °C", t.meno);
                }
            }
        }
    }
    use crate::tema::TEMY;

    /// Pôvodná karta (prvé kreslenie celé) – vzor pre skúšku.
    /// Karta „Pokračovať“ – snímka z videa (alebo tlmená plocha, keď náhľad ešte nie je), názov na tmavej clone
    /// dopočítanej z obrázka, priebeh pozerania `postup` 0–1.
    #[allow(clippy::too_many_arguments)]
    fn karta_povodna(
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
                body =
                    (0..ow * oh).map(|i| zmiesaj(0x1A1C22, 0x2A2D36, ((i / ow) * 255 / oh) as u8)).collect();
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

    /// Karta s prvým kreslením len v páse textu a na okraji je bod po bode rovnaká ako s celým prvým kreslením –
    /// zameraná aj nie, s náhľadom aj bez, rôzne veľkosti, orezania a mierky.
    #[test]
    fn karta_s_meranim_v_pase_ako_povodna() {
        let (ow, oh) = (558usize, 315usize);
        let obr: Vec<u32> =
            (0..ow * oh).map(|j| (j as u32).wrapping_mul(2_654_435_761) & 0xFF_FFFF).collect();
        let t = &TEMY[0];
        let rez = Rez { meno: "skúška", velkost: 22.0, hrubka: 1.2 };
        let orezy = [None, Some((0, 0, 700, 330)), Some((120, 60, 400, 200)), Some((300, 0, 301, 400))];
        for &m in &[1.0f32, 2.0 / 3.0, 1.5] {
            for (i, &(x, y, w, h)) in [
                (40.0, 30.0, 400.0, 224.0),
                (12.5, 7.25, 532.0, 300.0),
                (60.0, 40.0, 90.0, 60.0),
                (5.0, 5.0, 48.0, 24.0),
            ]
            .iter()
            .enumerate()
            {
                for zam in [false, true] {
                    for (o, orez) in orezy.iter().enumerate() {
                        for nahlad in [true, false] {
                            let mut nove = Kreslic::novy(720.0, 420.0, m, 0x101418);
                            let mut stare = Kreslic::novy(720.0, 420.0, m, 0x101418);
                            nove.nastav_orez(*orez);
                            stare.nastav_orez(*orez);
                            let ob = nahlad.then_some(Obrazok { body: &obr, w: ow, h: oh });
                            let nazov = if i % 2 == 0 {
                                "Svetlo nad jazerom"
                            } else {
                                "Mestá v daždi a dlhý názov filmu"
                            };
                            karta(&mut nove, t, ob, nazov, 0.4, x, y, w, h, rez, zam);
                            karta_povodna(&mut stare, t, ob, nazov, 0.4, x, y, w, h, rez, zam);
                            assert!(
                                nove.p.body == stare.p.body,
                                "mierka {m}, karta {i}, zameraná {zam}, orez {o}, náhľad {nahlad}"
                            );
                            assert_eq!(nove.orez(), *orez);
                        }
                    }
                }
            }
        }
    }

    /// Riadok žiary po úsekoch je bod po bode rovnaký ako po bodoch – mierky obrazovky 2/3 až 2, rôzne riadky
    /// (aj pod a nad kruhom), sila pre tmavé, polnočné a svetlé témy aj väčšia, ľubovoľné pozadie.
    #[test]
    fn ziara_po_usekoch_ako_po_bodoch() {
        let mut st = 3u64;
        let mut c = |n: f32| {
            st = st.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (st >> 40) as f32 / (1u64 << 24) as f32 * n
        };
        for &(m, pw) in &[(2.0 / 3.0, 1280usize), (1.0, 1920), (1.5, 2880), (2.0, 3840), (1.0, 7)] {
            let (cx, cy, rr) = (1920.0 * 0.18, 1080.0 * 0.05, 1920.0 * 0.55);
            let stlpce: Vec<f32> = (0..pw).map(|px| px as f32 / m - cx).collect();
            for i in 0..400 {
                let py = if i % 7 == 0 { (c(3000.0)) as usize } else { (c(1080.0 * m)) as usize };
                let dy = py as f32 / m - cy;
                let sila = [26.0, 46.0, 120.0, 255.0, 1.0 + c(254.0)][i % 5];
                let ziara = (c(16_777_215.0) as u32) & 0xFF_FFFF;
                let mut nove: Vec<Farba> =
                    (0..pw as u32).map(|j| j.wrapping_mul(2_654_435_761) & 0xFF_FFFF).collect();
                let mut stare = nove.clone();
                let r = if i % 9 == 0 { 40.0 + c(100.0) } else { rr };
                ziara_riadka(&mut nove, &stlpce, dy, r, sila, ziara);
                ziara_riadka_po_bodoch(&mut stare, &stlpce, dy, r, sila, ziara);
                assert!(nove == stare, "mierka {m}, riadok {py}, sila {sila}, polomer {r}");
            }
        }
    }

    /// H27: skopírované pozadie je bod po bode rovnaké ako nakreslené znova a nezávisí od toho, čo bolo na plátne.
    #[test]
    fn pozadie_z_pamate_rovnake() {
        for t in TEMY.iter().take(3) {
            for mierka in [0.25, 0.5] {
                POZADIE.with(|c| *c.borrow_mut() = None);
                let mut a = Kreslic::novy(1920.0, 1080.0, mierka, 0x123456);
                pozadie_domova(&mut a, t, PozadieDomova::Farebne, None, OkrajeTv::ZIADNE);
                let mut b = Kreslic::novy(1920.0, 1080.0, mierka, 0xABCDEF);
                pozadie_domova(&mut b, t, PozadieDomova::Atmosfera, None, OkrajeTv::ZIADNE);
                let mut c = Kreslic::novy(1920.0, 1080.0, mierka, 0);
                pozadie_farebne(&mut c, t, OkrajeTv::ZIADNE);
                assert!(a.p.body == b.p.body && b.p.body == c.p.body, "{} {mierka}", t.meno);
            }
        }
    }

    /// H174: vianočné pozadie je v pamäti samostatne (kľúč `vyzdoba`) – po vianočnom bežné bod po bode ako čerstvé,
    /// vianočné sa líši len v páse rámu (mimo plochy akcie s odstupom).
    #[test]
    fn h174_vianocne_pozadie_v_pamati() {
        use crate::tema::{NOC, NOC_VIANOCE};
        let mierka = 0.5;
        POZADIE.with(|c| *c.borrow_mut() = None);
        let mut cerstve = Kreslic::novy(1920.0, 1080.0, mierka, 0);
        pozadie_farebne(&mut cerstve, &NOC, OkrajeTv::ZIADNE);
        let mut v = Kreslic::novy(1920.0, 1080.0, mierka, 0);
        pozadie_domova(&mut v, &NOC_VIANOCE, PozadieDomova::Farebne, None, OkrajeTv::ZIADNE);
        let mut b = Kreslic::novy(1920.0, 1080.0, mierka, 0);
        pozadie_domova(&mut b, &NOC, PozadieDomova::Farebne, None, OkrajeTv::ZIADNE);
        assert!(b.p.body == cerstve.p.body, "bežné po vianočnom");
        let p = crate::ozdoby::PasyRamu::pre(1920.0, 1080.0, OkrajeTv::ZIADNE);
        let w = v.p.sirka;
        let mut ine = 0;
        for (i, (x, y)) in v.p.body.iter().zip(&b.p.body).enumerate() {
            if x != y {
                ine += 1;
                let (bx, by) = ((i % w) as f32 / mierka, (i / w) as f32 / mierka);
                assert!(
                    bx <= p.vlavo + 4.0 || bx >= p.vpravo - 4.0 || by <= p.hore + 4.0 || by >= p.dole - 4.0,
                    "ozdoba v ({bx}, {by})"
                );
            }
        }
        assert!(ine > 1000, "rám nie je vidieť ({ine} bodov)");
    }
}

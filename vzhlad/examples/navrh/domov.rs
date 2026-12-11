//! Domovská obrazovka TV (Domov) – návrhy na porovnanie: 1 a 3 a usporiadanie po radoch pri väčšom písme.
//! **Vybraný návrh 2 – mozaika dlaždíc (Mozaika)**, prvé spustenie Počasia a šetrič kreslí program obrazovky TV
//! (balík `tv`, `cargo run --release -p orchidea-tv --example navrh_domova`) – spoločné prvky sú v `vzhlad::prvky_tv`.
//!
//! 1 **Panoráma** – informačný pás hore (veľké hodiny, dátum, meniny, počasie), pod ním rady; pri väčšom písme
//!   (mierka nad 1,2) aj usporiadanie Mozaiky.
//! 3 **Scéna** – celá plocha patrí zameranému filmu, informácie vľavo, aplikácie a pokračovanie dole.
//!
//! Rozmery sa počítajú zo stupnice TV (`StupnicaTv`). Zameraný je vždy práve jeden prvok; v nečinnosti sa nič nehýbe.

use crate::obrazky::{Obr, plagat};
use orchidea_pismo::Farba;
use orchidea_vzhlad::ikony_aplikacii::{self, Aplikacia};
use orchidea_vzhlad::kreslic::{Kreslic, SmerPrechodu, zakladna_v_strede};
use orchidea_vzhlad::miery::*;
use orchidea_vzhlad::prvky_tv::{self, Obrazok, PozadieDomova, StavPocasia as Pocasie, rez_hodin};
use orchidea_vzhlad::tema::{CLONA_OBRAZU, TEXT_NA_OBRAZE, Tema};
use orchidea_vzhlad::znak::{self, Znak};

const W: f32 = 1920.0;
const H: f32 = 1080.0;
const XL: f32 = TV_OKRAJ_BEZ_OREZANIA_X;
const XP: f32 = W - TV_OKRAJ_BEZ_OREZANIA_X;
const YH: f32 = TV_OKRAJ_BEZ_OREZANIA_Y;
const YD: f32 = H - TV_OKRAJ_BEZ_OREZANIA_Y;

/// Ukážkové údaje (vymyslené – skutočné dodá systém: čas zo siete, meniny z tabuľky v systéme, počasie).
const CAS: &str = "20:45";
const DATUM: &str = "pondelok 30. novembra";
const MENINY: &str = "Meniny: Ondrej, Andrej · CZ Ondřej";
const MIESTO: &str = "Bratislava";
const ZDROJ_POCASIA: &str = "Údaje: Open-Meteo.com (CC BY 4.0)";

const PREDPOVED: [(&str, Pocasie, &str); 4] = [
    ("ut", Pocasie::Jasno, "4° / 1°"),
    ("st", Pocasie::Polojasno, "6° / 2°"),
    ("št", Pocasie::Dazd, "5° / 3°"),
    ("pi", Pocasie::Sneh, "2° / 0°"),
];

const APLIKACIE: [Aplikacia; 7] = [
    Aplikacia::Lyra,
    Aplikacia::ZivaTv,
    Aplikacia::Fotografie,
    Aplikacia::MedialnyServer,
    Aplikacia::WebovyPrehliadac,
    Aplikacia::Subory,
    Aplikacia::Doplnok,
];
const ZDROJE: [Aplikacia; 4] =
    [Aplikacia::UsbKluc, Aplikacia::Karta, Aplikacia::DomacaSiet, Aplikacia::Stiahnute];
const SYSTEM: [Aplikacia; 4] =
    [Aplikacia::Nastavenia, Aplikacia::StavKrabicky, Aplikacia::Aktualizacie, Aplikacia::Vypnut];

const POKRACOVAT: [(&str, &str, f32); 6] = [
    ("Svetlo nad jazerom", "zostáva 40 min", 0.64),
    ("Mestá v daždi", "zostáva 1 h 12 min", 0.42),
    ("Polárna noc", "zostáva 18 min", 0.81),
    ("Medená hodina", "zostáva 1 h 31 min", 0.15),
    ("Hlboký les", "zostáva 55 min", 0.4),
    ("Stanica 9", "zostáva 2 h 01 min", 0.08),
];

/// Ikona aplikácie s popisom (meno aplikácie).
#[allow(clippy::too_many_arguments)]
fn aplikacia(
    k: &mut Kreslic,
    t: &Tema,
    a: Aplikacia,
    x: f32,
    y: f32,
    s: f32,
    bunka: f32,
    rez: Rez,
    zamerana: bool,
    farba_popisu: Option<Farba>,
) {
    prvky_tv::aplikacia(k, t, a, a.meno(), x, y, s, bunka, rez, zamerana, farba_popisu);
}

/// Karta „Pokračovať“ s ukážkovým plagátom `i`.
#[allow(clippy::too_many_arguments)]
fn karta(k: &mut Kreslic, t: &Tema, i: usize, x: f32, y: f32, w: f32, h: f32, rez: Rez, zamerana: bool) {
    let q = if zamerana { TV_ZAMERANE_ZVACSENIE } else { 1.0 };
    let o = plagat(i + 1, (w * q * k.mierka) as usize, (h * q * k.mierka) as usize, "");
    let (nazov, _, postup) = POKRACOVAT[i % POKRACOVAT.len()];
    let obr = Obrazok { body: &o.body, w: o.w, h: o.h };
    prvky_tv::karta(k, t, Some(obr), nazov, postup, x, y, w, h, rez, zamerana);
}

fn pocasie(k: &mut Kreslic, p: Pocasie, x: f32, y: f32, s: f32, oblak: Farba, slnko: Farba) {
    prvky_tv::pocasie(k, p, x, y, s, oblak, slnko);
}

// ---------------------------------------------------------------------------------------------------------------
// 1 Panoráma

fn koncept_panorama(k: &mut Kreslic, t: &Tema, st: &StupnicaTv) {
    let r = |b: f32| st.rozmer(b);
    let hodiny = rez_hodin(st, 1.5);
    let zaklad_hodin = YH + r(8.0) + hodiny.velkost;
    let sirka_hodin = k.sirka_cisel(CAS, hodiny);
    // rozmery počasia podľa skutočného textu
    let ik = r(80.0);
    let teraz_w = ik + r(16.0) + k.sirka("2 °C", st.nadpis).max(k.sirka("zamračené", st.popis)) + r(40.0);
    let stlpec = PREDPOVED.iter().map(|p| k.sirka(p.2, st.popis)).fold(0.0, f32::max) + r(28.0);
    let sirka_datumu = k.sirka(MENINY, st.popis).max(k.sirka(DATUM, st.text));
    let kx = XL + sirka_hodin + r(40.0);
    // rozloženie hlavičky: (a) hodiny | dátum | počasie so 4 dňami, (b) hodiny | počasie (koľko dní sa zmestí),
    // dátum a meniny pod hodinami – pri väčšom písme
    let siroke = kx + sirka_datumu + r(48.0) + teraz_w + 4.0 * stlpec <= XP;
    let dni = if siroke { 4 } else { (((XP - kx - teraz_w) / stlpec).floor() as usize).clamp(1, 4) };
    let pocasie_w = teraz_w + dni as f32 * stlpec;
    k.cisla(CAS, XL, zaklad_hodin, hodiny, t.text);
    let (px, py) = if siroke { (XP - pocasie_w, YH) } else { (kx, YH) };
    let mut y;
    if siroke {
        k.text(DATUM, kx, zaklad_hodin - hodiny.velkost + st.text.velkost + r(4.0), st.text, t.text);
        k.text(MENINY, kx, zaklad_hodin, st.popis, t.text_druhy);
        y = zaklad_hodin;
    } else {
        y = zaklad_hodin.max(py + 2.0 * st.popis.velkost + r(88.0)) + r(20.0) + st.popis.velkost;
        k.text(&format!("{DATUM} · {MENINY}"), XL, y, st.popis, t.text);
    }
    pocasie(k, Pocasie::Polojasno, px, py + r(4.0), ik, t.text, t.hviezda);
    let tz = py + r(8.0) + st.nadpis.velkost;
    k.cisla("2 °C", px + ik + r(16.0), tz, st.nadpis, t.text);
    k.text("zamračené", px + ik + r(16.0), tz + st.popis.velkost + r(16.0), st.popis, t.text_druhy);
    for (i, (den, p, teploty)) in PREDPOVED.iter().take(dni).enumerate() {
        let x = px + teraz_w + i as f32 * stlpec;
        k.text(den, x, py + st.popis.velkost, st.popis, t.text_druhy);
        pocasie(k, *p, x - r(4.0), py + st.popis.velkost + r(8.0), r(52.0), t.text_druhy, t.hviezda);
        k.cisla(teploty, x, py + st.popis.velkost + r(60.0) + st.popis.velkost + r(4.0), st.popis, t.text);
    }
    let zdroj = format!("{MIESTO} · {ZDROJ_POCASIA}");
    let zdroj_y = if siroke {
        py + 2.0 * st.popis.velkost + r(64.0) + r(16.0) + st.popis.velkost + r(8.0)
    } else {
        y + r(16.0) + st.popis.velkost
    };
    if siroke {
        k.text_vpravo(&zdroj, px + pocasie_w, zdroj_y, st.popis, t.text_druhy);
        // Zdroje a Systém v pravom hornom rohu nad počasím nie sú – pri bežnom písme idú vľavo pod hodiny
    } else {
        k.text(&zdroj, XL, zdroj_y, st.popis, t.text_druhy);
    }
    y = y.max(zdroj_y) + r(48.0);
    // Aplikácie
    let ikona = r(144.0);
    let medzera = r(64.0);
    k.text("Aplikácie", XL, y + st.text.velkost, st.text, t.text);
    y += st.text.velkost + r(28.0);
    let v_rade = (((XP - XL) + medzera) / (ikona + medzera)).floor().max(1.0) as usize;
    for (i, a) in APLIKACIE.iter().enumerate().take(v_rade + 1) {
        let x = XL + i as f32 * (ikona + medzera);
        let naznacena = i == v_rade;
        if naznacena {
            // ďalšie aplikácie – len naznačené (popis by bol mimo bezpečnej plochy)
            ikony_aplikacii::kresli(k, *a, x, y, ikona, false);
            k.obdlznik_a(x - 8.0, y - 8.0, W - x + 8.0, ikona + 16.0, 0.0, t.okolie, 150.0);
        } else {
            aplikacia(k, t, *a, x, y, ikona, ikona + medzera, st.popis, i == 0, None);
        }
    }
    y += ikona + 2.0 * st.popis.velkost + r(32.0) + r(40.0);
    // Pokračovať v pozeraní
    if y + st.text.velkost > YD {
        return;
    }
    k.text("Pokračovať v pozeraní", XL, y + st.text.velkost, st.text, t.text);
    y += st.text.velkost + r(28.0);
    let (kw, kh, km) = (r(320.0), r(180.0), r(32.0));
    let mut x = XL;
    let mut i = 0;
    // rad, ktorý siaha pod bezpečnú plochu, je len naznačený (obsah pokračuje nižšie – posun nadol)
    let cely = y + kh <= YD;
    while x < W && y + kh / 2.0 < H {
        if cely && x + kw <= XP {
            karta(k, t, i, x, y, kw, kh, st.popis, false);
        } else {
            let o = plagat(i + 1, (kw * k.mierka) as usize, (kh * k.mierka) as usize, "");
            k.obraz(&o.body, o.w, o.h, x, y, kw, kh, R_VELKE);
        }
        x += kw + km;
        i += 1;
    }
    y += kh + r(56.0);
    // Zdroje a Systém – rad malých ikon s nadpismi skupín; popis ikony sa ukáže pri zameraní (bublina)
    let mala = r(56.0);
    if y + mala > YD {
        return;
    }
    let mut x = XL;
    for (nadpis, polozky) in [("Zdroje", ZDROJE), ("Systém", SYSTEM)] {
        let w = k.text(nadpis, x, zakladna_v_strede(y, mala, st.popis), st.popis, t.text_druhy) - x;
        x += w + r(24.0);
        for a in polozky {
            if x + mala > XP {
                return;
            }
            ikony_aplikacii::kresli(k, a, x, y, mala, false);
            x += mala + r(20.0);
        }
        x += r(56.0);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// 3 Scéna

fn koncept_scena(k: &mut Kreslic, t: &Tema, st: &StupnicaTv, foto: &Obr) {
    // celá plocha patrí zameranému filmu; text na ňom biely na tmavej clone dopočítanej z obrázka
    k.obraz(&foto.body, foto.w, foto.h, 0.0, 0.0, W, H, 0.0);
    let min = if t.vysoky_kontrast { 7.0 } else { 4.5 };
    let biela_druha = 0xD8DADF;
    let a = k.potrebna_clona(XL, YH, 900.0, 560.0, biela_druha, CLONA_OBRAZU, min);
    k.clona_s_prechodom(0.0, 0.0, 980.0, H, CLONA_OBRAZU, a.max(110), 480.0, SmerPrechodu::Doprava);
    let a = k.potrebna_clona(0.0, 640.0, W, H - 640.0, biela_druha, CLONA_OBRAZU, min);
    k.clona_s_prechodom(0.0, 640.0, W, H - 640.0, CLONA_OBRAZU, a.max(140), 200.0, SmerPrechodu::Nahor);
    // hore: logo vľavo, zdroje a systém ako malé ikony vpravo
    znak::kresli(k, Znak::Orchidea, t, XL, YH, 40.0);
    let mala = 56.0;
    for (i, a) in ZDROJE.iter().chain(SYSTEM.iter()).enumerate() {
        let x = XP - (8 - i) as f32 * (mala + 20.0) + 20.0 - if i < 4 { 32.0 } else { 0.0 };
        ikony_aplikacii::kresli(k, *a, x, YH - 8.0, mala, false);
    }
    // vľavo: čas, dátum, meniny, počasie
    let hodiny = rez_hodin(st, 1.7);
    let mut y = YH + 72.0 + hodiny.velkost;
    k.cisla(CAS, XL, y, hodiny, TEXT_NA_OBRAZE);
    y += 24.0 + st.text.velkost;
    k.text(DATUM, XL, y, st.text, TEXT_NA_OBRAZE);
    y += 16.0 + st.popis.velkost;
    k.text(MENINY, XL, y, st.popis, biela_druha);
    y += 28.0;
    pocasie(k, Pocasie::Polojasno, XL - 8.0, y, 64.0, TEXT_NA_OBRAZE, 0xF2C14E);
    let x = k.cisla("2 °C", XL + 64.0, y + 12.0 + st.text.velkost, st.text, TEXT_NA_OBRAZE) + 24.0;
    k.text("zamračené · ut 4° · st 6° · št 5°", x, y + 12.0 + st.text.velkost, st.popis, biela_druha);
    k.text(ZDROJ_POCASIA, XL + 64.0, y + 60.0 + st.popis.velkost, st.popis, biela_druha);
    // zameraný film
    let (nazov, zostava, _) = POKRACOVAT[0];
    y = 476.0;
    k.text(nazov, XL, y + st.titul.velkost, st.titul, TEXT_NA_OBRAZE);
    k.text(
        &format!("Pokračovať · {zostava} · OK prehrá"),
        XL,
        y + st.titul.velkost + 48.0,
        st.popis,
        biela_druha,
    );
    // Aplikácie (dock) nad Pokračovať
    let ikona = 96.0;
    let ay = 628.0;
    for (i, a) in APLIKACIE.iter().enumerate() {
        let x = XL + 16.0 + i as f32 * (ikona + 100.0);
        aplikacia(k, t, *a, x, ay, ikona, ikona + 100.0, st.popis, false, Some(biela_druha));
    }
    // Pokračovať – menšie karty, prvá zameraná (pozadie scény patrí jej)
    let (kw, kh) = (288.0, 162.0);
    let ky = YD - kh;
    let mut x = XL;
    let mut i = 0;
    while x + kw <= XP {
        karta(k, t, i, x, ky, kw, kh, st.popis, i == 0);
        x += kw + 32.0;
        i += 1;
    }
}

/// Obrazovka domova: návrh `c` (1 Panoráma, 3 Scéna, 2 = usporiadanie Mozaiky pri väčšom písme – po radoch ako
/// Panoráma na pozadí Domova) v téme `t`, mierke kresliča `m` a so stupnicou TV `st`.
pub fn obrazovka(t: &Tema, c: char, m: f32, st: &StupnicaTv, foto: &Obr) -> Kreslic {
    let mut k = Kreslic::novy(W, H, m, t.okolie);
    match c {
        '2' => {
            prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, OkrajeTv::ZIADNE);
            koncept_panorama(&mut k, t, st);
        }
        '3' => koncept_scena(&mut k, t, st, foto),
        _ => koncept_panorama(&mut k, t, st),
    }
    k
}

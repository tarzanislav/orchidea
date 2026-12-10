//! **H174 – vianočné ozdoby** (vlastník 9. 12. 22:31: „teraz je prostredie prekrásne, ale dajú sa tam dodať pekné
//! vianočné doplnky … krabička musí ostať chladná“). Vlastné kreslenie kódom, žiadne cudzie obrázky ani logá:
//!
//! - [`ram_so_snehom`] – vločky v pásoch **mimo bezpečnej plochy akcie** (s odstupom – nikdy pod textom ani pod
//!   rámikom zamerania) a závej pri spodnom okraji; kreslí sa do farebného pozadia (`prvky_tv::pozadie_domova`), teda
//!   **raz** – potom sa pozadie len kopíruje (H27) na Domove, v Nastaveniach, S3, IPTV aj Doplnkoch;
//! - [`vetvicka`] – ozdobená vetvička jedličky s tromi guľami (Domov, Mozaika – v podklade H36, kreslí sa raz);
//! - [`sneh_setrica`] – vločky šetriča Nočná orchidea; poloha je funkcia minúty – posunú sa raz za minútu spolu
//!   s hodinami (žiadne prebudenie navyše, OLED nevypáli);
//! - [`Ozdoby`] – farby ozdôb odvodené z témy (každá farebná ozdoba ≥ 3 : 1 voči pozadiu, na ktorom leží).
//!
//! Rozmiestnenie je pevné (xorshift32 s pevným semienkom – G. Marsaglia, „Xorshift RNGs“, Journal of Statistical
//! Software 8(14), 2003): ten istý obraz pri každom kreslení (pamäte a skúšky bod po bode).

use crate::kontrast::{farba_so_svietivostou, pomer, svietivost};
use crate::kreslic::Kreslic;
use crate::miery::okraj_akcie;
use crate::tema::Tema;
use orchidea_pismo::{Farba, zmiesaj};

/// Farby vianočných ozdôb pre tému.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ozdoby {
    /// ihličie (svetlejší a tmavší odtieň – striedajú sa)
    pub ihlicie: Farba,
    pub ihlicie_tmave: Farba,
    /// halúzka vetvičky
    pub haluzka: Farba,
    /// gule: červená, zlatá (aj niťky a čiapočky), orchideová (akcent témy – väzba na značku, nie presne akcent)
    pub cervena: Farba,
    pub zlata: Farba,
    pub orchideova: Farba,
    /// sneh (vločky, závej) a jeho krytie 0–255 (Polnoc menej – OLED)
    pub sneh: Farba,
    pub krytie_snehu: u8,
}

/// Najmenší kontrast farebnej ozdoby voči pozadiu, na ktorom leží (cieľ pri dorovnaní je o kúsok vyšší).
pub const KONTRAST_OZDOBY: f64 = 3.0;

impl Ozdoby {
    /// Farby ozdôb v téme `t` – východiskové odtiene dorovnané svetlosťou (odtieň ostane), aby mali voči pozadiu
    /// ozdôb ([`pozadie_ozdob`]) aspoň [`KONTRAST_OZDOBY`].
    pub fn pre(t: &Tema) -> Ozdoby {
        let pozadie = pozadie_ozdob(t);
        let d = |f: Farba| dorovnaj(f, pozadie, KONTRAST_OZDOBY + 0.25);
        let polnoc = t.okolie == 0x000000 && !t.vysoky_kontrast;
        if t.tmava {
            Ozdoby {
                ihlicie: d(0x3F9A66),
                ihlicie_tmave: 0x2E7A4C,
                haluzka: 0x8A6040,
                cervena: d(0xD8453B),
                zlata: d(0xE8B04A),
                orchideova: d(zmiesaj(t.akcent, 0xFFFFFF, 40)),
                sneh: 0xE8EEF5,
                krytie_snehu: if polnoc { 100 } else { 150 },
            }
        } else {
            Ozdoby {
                ihlicie: d(0x1E6B40),
                ihlicie_tmave: 0x16502F,
                haluzka: 0x5A3E2B,
                cervena: d(0xA8241C),
                zlata: d(0x7A5200),
                orchideova: d(zmiesaj(t.akcent, 0x000000, 40)),
                sneh: 0x5F7388,
                krytie_snehu: 170,
            }
        }
    }
}

/// Pozadie, voči ktorému sa meria kontrast ozdôb: v tmavej téme svetlejšie z dvoch (sklenený panel nad pozadím
/// Domova), vo svetlej tmavšie (pozadie Domova) – teda horší prípad.
pub fn pozadie_ozdob(t: &Tema) -> Farba {
    let polnoc = t.okolie == 0x000000 && !t.vysoky_kontrast;
    if t.tmava {
        let zaklad = zmiesaj(t.okolie, t.akcent, if polnoc { 10 } else { 34 });
        zmiesaj(zaklad, 0xFFFFFF, 12)
    } else {
        zmiesaj(t.okolie, t.akcent, 26)
    }
}

/// Farba `f` posunutá svetlosťou tak, aby mala voči `pozadie` aspoň `min` (ak už má, bez zmeny).
fn dorovnaj(f: Farba, pozadie: Farba, min: f64) -> Farba {
    if pomer(f, pozadie) >= min {
        return f;
    }
    let lp = svietivost(pozadie);
    let l = if svietivost(f) >= lp { min * (lp + 0.05) - 0.05 } else { (lp + 0.05) / min - 0.05 };
    farba_so_svietivostou(f, l.clamp(0.0, 1.0))
}

/// Generátor xorshift32 (Marsaglia 2003) – pevné rozmiestnenie ozdôb.
struct Nahoda(u32);

impl Nahoda {
    fn dalsie(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// Číslo v [0, 1).
    fn cislo(&mut self) -> f32 {
        (self.dalsie() >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Číslo v [a, b).
    fn medzi(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.cislo()
    }
}

/// Bod plátna pod bodom (x, y) v bodoch (mimo plátna najbližší okrajový).
fn bod(k: &Kreslic, x: f32, y: f32) -> Farba {
    let px = ((x * k.mierka) as isize).clamp(0, k.p.sirka as isize - 1) as usize;
    let py = ((y * k.mierka) as isize).clamp(0, k.p.vyska as isize - 1) as usize;
    k.p.body[py * k.p.sirka + px]
}

/// Druh vločky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhVlocky {
    /// guľatá bodka
    Bodka,
    /// šesťramenná hviezdička
    Hviezdicka,
    /// šesťramenná vločka s bočnými vetvičkami
    Vlocka,
}

/// Vločka druhu `d` so stredom (cx, cy) a priemerom `s` bodov vo farbe `f` (šesť ramien = tri úsečky pod 60°).
pub fn vlocka(k: &mut Kreslic, d: DruhVlocky, cx: f32, cy: f32, s: f32, f: Farba) {
    let r = s / 2.0;
    if d == DruhVlocky::Bodka {
        k.kruh(cx, cy, r, f);
        return;
    }
    let hrubka = (s * 0.11).max(1.3);
    for i in 0..3 {
        let u = (90.0 + 60.0 * i as f32).to_radians();
        let (dx, dy) = (r * u.cos(), r * u.sin());
        k.ciara((cx - dx, cy - dy), (cx + dx, cy + dy), hrubka, f);
    }
    if d == DruhVlocky::Vlocka {
        // bočné vetvičky v 60 % ramena pod ±45°
        for i in 0..6 {
            let u = (90.0 + 60.0 * i as f32).to_radians();
            let (bx, by) = (cx + 0.55 * r * u.cos(), cy + 0.55 * r * u.sin());
            for z in [-1.0f32, 1.0] {
                let v = u + z * 45f32.to_radians();
                k.ciara((bx, by), (bx + 0.32 * r * v.cos(), by + 0.32 * r * v.sin()), hrubka * 0.85, f);
            }
        }
    }
}

/// Náhodný druh a priemer vločky (60 % bodky 3–5 bodov, 30 % hviezdičky 8–12, 10 % vločky 14–20), najviac `najviac`.
fn nahodna_vlocka(n: &mut Nahoda, najviac: f32) -> (DruhVlocky, f32) {
    let c = n.cislo();
    let (d, s) = if c < 0.6 {
        (DruhVlocky::Bodka, n.medzi(3.0, 5.0))
    } else if c < 0.9 {
        (DruhVlocky::Hviezdicka, n.medzi(8.0, 12.0))
    } else {
        (DruhVlocky::Vlocka, n.medzi(14.0, 20.0))
    };
    (d, s.min(najviac))
}

/// Pásy snehového rámu na ploche `w` × `h` bodov: vločky vľavo do `vlavo`, vpravo od `vpravo`, hore do `hore`;
/// závej od `dole` po spodok. Všetko mimo bezpečnej plochy akcie (`miery::okraj_akcie`) s odstupom 24 bodov
/// vodorovne a 16 zvislo – obsah na hranici plochy akcie (plagáty S3) aj s rámikom a zväčšením pri zameraní tam
/// nezasiahne.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PasyRamu {
    pub vlavo: f32,
    pub vpravo: f32,
    pub hore: f32,
    pub dole: f32,
}

impl PasyRamu {
    pub fn pre(w: f32, h: f32) -> PasyRamu {
        let (ax, ay) = okraj_akcie(w, h);
        PasyRamu { vlavo: ax - 24.0, vpravo: w - ax + 24.0, hore: ay - 16.0, dole: h - ay + 16.0 }
    }
}

/// Vločky snehového rámu: (druh, stred x, stred y, priemer, krytie 0–1) – pevné rozmiestnenie v bunkách pásov
/// (stratifikované – nezhlukujú sa), asi 60 % buniek má vločku.
pub fn vlocky_ramu(w: f32, h: f32) -> Vec<(DruhVlocky, f32, f32, f32, f32)> {
    let p = PasyRamu::pre(w, h);
    let mut n = Nahoda(0x0C1D_2026);
    let mut v = Vec::new();
    let mut bunka = |n: &mut Nahoda, x0: f32, x1: f32, y0: f32, y1: f32| {
        if n.cislo() >= 0.6 {
            return;
        }
        let (d, s) = nahodna_vlocka(n, (x1 - x0).min(y1 - y0) - 2.0);
        if s < 2.0 {
            return;
        }
        let x = n.medzi(x0 + s / 2.0, x1 - s / 2.0);
        let y = n.medzi(y0 + s / 2.0, y1 - s / 2.0);
        v.push((d, x, y, s, n.medzi(0.6, 1.0)));
    };
    // bočné pásy: bunky 40 bodov na výšku (nad závejom)
    for (x0, x1) in [(4.0, p.vlavo - 2.0), (p.vpravo + 2.0, w - 4.0)] {
        let mut y = 4.0;
        while y + 40.0 <= p.dole - 4.0 {
            bunka(&mut n, x0, x1, y, y + 40.0);
            y += 40.0;
        }
    }
    // horný pás medzi bočnými: bunky 48 bodov na šírku
    let mut x = p.vlavo;
    while x + 48.0 <= p.vpravo {
        bunka(&mut n, x, x + 48.0, 3.0, p.hore - 2.0);
        x += 48.0;
    }
    v
}

/// Výška závejov nad spodným okrajom v bode `x` (body) – mäkká vlna dvoch sínusov, 6 až 22 bodov.
pub fn vyska_zaveja(x: f32) -> f32 {
    use std::f32::consts::TAU;
    14.0 + 5.0 * (TAU * x / 530.0 + 0.7).sin() + 3.0 * (TAU * x / 170.0 + 2.1).sin()
}

/// **Snehový rám** na celom plátne `k` (plocha obrazovky): vločky v pásoch [`PasyRamu`] a závej dole (prechod
/// krytia snehu od vrcholu nadol a svetlý lem vrcholu). Farba vločky = bod pozadia v jej strede zmiešaný so snehom.
pub fn ram_so_snehom(k: &mut Kreslic, t: &Tema) {
    let o = Ozdoby::pre(t);
    let m = k.mierka;
    let (w, h) = (k.p.sirka as f32 / m, k.p.vyska as f32 / m);
    for (d, x, y, s, a) in vlocky_ramu(w, h) {
        let f = zmiesaj(bod(k, x, y), o.sneh, (o.krytie_snehu as f32 * a).round() as u8);
        vlocka(k, d, x, y, s, f);
    }
    // závej: po stĺpcoch obrazových bodov, vrchol s vyhladením (podiel bodu pod vrcholom)
    let (pw, ph) = (k.p.sirka, k.p.vyska);
    let krytie = o.krytie_snehu as f32;
    for px in 0..pw {
        let x = (px as f32 + 0.5) / m;
        let vrchol = (h - vyska_zaveja(x)) * m;
        let od = (vrchol.floor() as isize - 1).max(0) as usize;
        for py in od..ph {
            let pod = (py as f32 + 1.0 - vrchol).clamp(0.0, 1.0);
            if pod <= 0.0 {
                continue;
            }
            // krytie: pri vrchole 80 %, dole 133 % krytia snehu (najviac 215); lem 1,5 bodu pod vrcholom svetlejší
            let hlbka = ((py as f32 + 0.5 - vrchol) / (ph as f32 - vrchol).max(1.0)).clamp(0.0, 1.0);
            let mut a = krytie * (0.8 + 0.53 * hlbka);
            let lem = (py as f32 + 0.5 - vrchol) / m;
            if lem < 1.5 {
                a += 60.0 * (1.0 - lem / 1.5).max(0.0);
            }
            let a = (a.min(215.0) * pod).round() as u8;
            let i = py * pw + px;
            k.p.body[i] = zmiesaj(k.p.body[i], o.sneh, a);
        }
    }
}

/// Bod kvadratickej Bézierovej krivky P0–P1–P2 v parametri `t`.
fn bezier(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), t: f32) -> (f32, f32) {
    let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
    (a * p0.0 + b * p1.0 + c * p2.0, a * p0.1 + b * p1.1 + c * p2.1)
}

/// Halúzka s ihličím od `p0` po `p2` (cez `p1`): halúzka hrúbky `hrubka` (k špičke tenšia), ihly po oboch stranách
/// každých ~5,5 bodu dĺžky `ihla` (k špičke kratšie) pod 48–66° k špičke, odtiene sa striedajú.
#[allow(clippy::too_many_arguments)]
fn haluzka_s_ihlicim(
    k: &mut Kreslic,
    o: &Ozdoby,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    hrubka: f32,
    ihla: f32,
    seme: u32,
) {
    let mut n = Nahoda(seme);
    let dlzka = (p1.0 - p0.0).hypot(p1.1 - p0.1) + (p2.0 - p1.0).hypot(p2.1 - p1.1);
    let kusov = ((dlzka / 10.0).ceil() as usize).max(2);
    for i in 0..kusov {
        let (t0, t1) = (i as f32 / kusov as f32, (i + 1) as f32 / kusov as f32);
        k.ciara(bezier(p0, p1, p2, t0), bezier(p0, p1, p2, t1), hrubka * (1.0 - 0.5 * t0), o.haluzka);
    }
    let ihiel = ((dlzka / 5.5).round() as usize).max(2);
    // najprv tmavšie (vzadu), potom svetlejšie
    for vrstva in 0..2 {
        for i in 0..ihiel {
            let t = (i as f32 + 0.5) / ihiel as f32;
            let a = bezier(p0, p1, p2, t);
            let b = bezier(p0, p1, p2, (t + 0.01).min(1.0));
            let c = bezier(p0, p1, p2, (t - 0.01).max(0.0));
            let smer = (b.1 - c.1).atan2(b.0 - c.0);
            for (z, strana) in [(-1.0f32, 0usize), (1.0, 1)] {
                if (i + strana) % 2 != vrstva {
                    continue;
                }
                let u = smer + z * n.medzi(48.0, 66.0).to_radians();
                let l = ihla * (1.0 - 0.35 * t) * n.medzi(0.85, 1.1);
                let f = if vrstva == 0 { o.ihlicie_tmave } else { o.ihlicie };
                k.ciara(a, (a.0 + l * u.cos(), a.1 + l * u.sin()), 3.0, f);
            }
        }
    }
}

/// Vianočná guľa so stredom (cx, cy) a polomerom `r` vo farbe `f`: tmavší okraj, telo, odlesk zľava hore
/// a zlatá čiapočka.
pub fn gula(k: &mut Kreslic, o: &Ozdoby, cx: f32, cy: f32, r: f32, f: Farba) {
    k.kruh(cx, cy, r, zmiesaj(f, 0x000000, 70));
    k.kruh(cx - r * 0.07, cy - r * 0.09, r * 0.86, f);
    k.kruh(cx - r * 0.36, cy - r * 0.38, r * 0.26, zmiesaj(f, 0xFFFFFF, 150));
    k.obdlznik(cx - r * 0.28, cy - r * 1.22, r * 0.56, r * 0.36, r * 0.08, o.zlata);
}

/// Päťcípa hviezda – body mnohouholníka so stredom (cx, cy), vonkajším polomerom `r` (prvý cíp hore).
pub fn hviezda5(cx: f32, cy: f32, r: f32) -> Vec<(f32, f32)> {
    (0..10)
        .map(|i| {
            let u = (-90.0 + 36.0 * i as f32).to_radians();
            let q = if i % 2 == 0 { r } else { r * 0.42 };
            (cx + q * u.cos(), cy + q * u.sin())
        })
        .collect()
}

/// **Ozdobená vetvička** jedličky cez pravý horný roh obdĺžnika (panel Aplikácie na Domove): halúzka z bodu
/// (`pravy` + 10, `horny` − 16) mierne prehnutá doľava (~380 bodov), dve bočné halúzky, ihličie a tri gule na
/// zlatých niťkach – červená, orchideová, zlatá. Všetko v rozsahu x ∈ [`pravy` − 400, `pravy` + 14],
/// y ∈ [`horny` − 40, `horny` + 58] (skúška `tv/tests/vianoce.rs`).
pub fn vetvicka(k: &mut Kreslic, t: &Tema, pravy: f32, horny: f32) {
    let o = Ozdoby::pre(t);
    let p0 = (pravy + 10.0, horny - 16.0);
    let p1 = (pravy - 160.0, horny + 24.0);
    let p2 = (pravy - 372.0, horny + 12.0);
    // bočné halúzky (pod hlavnou – kreslia sa prvé)
    let b1 = bezier(p0, p1, p2, 0.34);
    haluzka_s_ihlicim(
        k,
        &o,
        b1,
        (b1.0 - 40.0, b1.1 + 10.0),
        (b1.0 - 86.0, b1.1 + 18.0),
        3.0,
        19.0,
        0x5EED_0001,
    );
    let b2 = bezier(p0, p1, p2, 0.62);
    haluzka_s_ihlicim(
        k,
        &o,
        b2,
        (b2.0 - 30.0, b2.1 - 12.0),
        (b2.0 - 66.0, b2.1 - 12.0),
        2.6,
        17.0,
        0x5EED_0002,
    );
    haluzka_s_ihlicim(k, &o, p0, p1, p2, 5.0, 25.0, 0x5EED_0003);
    // gule: (parameter na halúzke, dĺžka niťky, polomer, farba)
    for (tt, nit, r, f) in
        [(0.22, 16.0, 15.0, o.cervena), (0.5, 16.0, 13.0, o.orchideova), (0.78, 10.0, 12.0, o.zlata)]
    {
        let (hx, hy) = bezier(p0, p1, p2, tt);
        let cy = hy + nit + r * 1.22 + 0.5;
        k.ciara((hx, hy), (hx, hy + nit), 1.3, o.zlata);
        gula(k, &o, hx, cy, r, f);
    }
}

/// Vločky šetriča: 56 vločiek s pevnou počiatočnou polohou, rýchlosťou a výchylkou; v minúte `minuta` (minúty
/// miestneho času od začiatku roku 1970) je vločka `i` na `y = (y₀ + v·minuta) mod (h + 48) − 24`,
/// `x = x₀ + A·sin(0,35·minuta + φ)`. Vráti (druh, x, y, priemer, jas 0–1).
pub fn vlocky_setrica(w: f32, h: f32, minuta: i64) -> Vec<(DruhVlocky, f32, f32, f32, f32)> {
    let mut n = Nahoda(0x5E7_2026);
    (0..56)
        .map(|_| {
            let (d, s) = nahodna_vlocka(&mut n, 20.0);
            let (x0, y0) = (n.medzi(0.0, w), n.medzi(0.0, h + 48.0));
            let (v, a, fi) = (n.medzi(8.0, 24.0), n.medzi(6.0, 18.0), n.medzi(0.0, std::f32::consts::TAU));
            let jas = n.medzi(0.0, 1.0);
            let y = (y0 as f64 + v as f64 * minuta as f64).rem_euclid(h as f64 + 48.0) as f32 - 24.0;
            let faza = (0.35 * minuta as f64).rem_euclid(std::f64::consts::TAU) as f32;
            let x = x0 + a * (faza + fi).sin();
            (d, x, y, s, jas)
        })
        .collect()
}

/// **Sneh šetriča** na čiernom plátne `k`: vločky [`vlocky_setrica`] v tlmenej modrosivej (tmavšie ako text šetriča)
/// mimo obdĺžnikov `vynechat` (x, y, šírka, výška v bodoch – blok textu), aby text ostal na čiernej.
pub fn sneh_setrica(k: &mut Kreslic, minuta: i64, vynechat: &[(f32, f32, f32, f32)]) {
    let m = k.mierka;
    let (w, h) = (k.p.sirka as f32 / m, k.p.vyska as f32 / m);
    for (d, x, y, s, jas) in vlocky_setrica(w, h, minuta) {
        let r = s / 2.0 + 2.0;
        if vynechat
            .iter()
            .any(|&(vx, vy, vw, vh)| x + r > vx && x - r < vx + vw && y + r > vy && y - r < vy + vh)
        {
            continue;
        }
        let f = zmiesaj(0x000000, 0xC8D4E6, (45.0 + 65.0 * jas).round() as u8);
        vlocka(k, d, x, y, s, f);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::tema::{TEMY, VIANOCNE};

    #[test]
    fn farby_ozdob_maju_kontrast() {
        for t in TEMY.iter().chain(VIANOCNE.iter()) {
            let o = Ozdoby::pre(t);
            let p = pozadie_ozdob(t);
            for (meno, f) in [
                ("ihličie", o.ihlicie),
                ("červená", o.cervena),
                ("zlatá", o.zlata),
                ("orchideová", o.orchideova),
            ] {
                assert!(pomer(f, p) >= KONTRAST_OZDOBY, "{} {meno} #{f:06X}: {:.2}", t.meno, pomer(f, p));
                assert_ne!(f, t.akcent, "{} {meno}", t.meno);
                assert_ne!(f, crate::tema::vianocna(t).zameranie, "{} {meno}", t.meno);
            }
        }
    }

    #[test]
    fn rozmiestnenie_je_pevne_a_v_pasoch() {
        let (w, h) = (1920.0, 1080.0);
        let a = vlocky_ramu(w, h);
        assert_eq!(a, vlocky_ramu(w, h));
        assert!(a.len() > 40, "vločiek {}", a.len());
        let p = PasyRamu::pre(w, h);
        assert_eq!((p.vlavo, p.hore, p.dole), (44.0, 24.0, 1056.0));
        for (_, x, y, s, _) in &a {
            let r = s / 2.0 + 1.0;
            let v_pase = x + r <= p.vlavo || x - r >= p.vpravo || y + r <= p.hore;
            assert!(
                v_pase && *x - r >= 0.0 && *x + r <= w && *y - r >= 0.0 && *y + r <= p.dole,
                "({x}, {y}) {s}"
            );
        }
        for x in 0..1920 {
            assert!(h - vyska_zaveja(x as f32) >= p.dole, "závej v {x}");
        }
    }

    #[test]
    fn sneh_setrica_sa_hybe_po_minutach() {
        let a = vlocky_setrica(1920.0, 1080.0, 29_000_000);
        assert_eq!(a, vlocky_setrica(1920.0, 1080.0, 29_000_000));
        let b = vlocky_setrica(1920.0, 1080.0, 29_000_001);
        let pohnute = a.iter().zip(&b).filter(|(p, q)| (p.1 - q.1).abs() + (p.2 - q.2).abs() > 4.0).count();
        assert!(pohnute > 40, "pohnuté {pohnute}");
    }
}

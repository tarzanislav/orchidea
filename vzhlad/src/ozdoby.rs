//! **H174 – vianočné ozdoby, H201 – ozdoby ročných období a sviatkov** (vlastník 9. 12. 22:31: „dajú sa tam dodať
//! pekné vianočné doplnky … krabička musí ostať chladná“; 10. 12. 20:10: „zakaždým niečo typické pre ročné
//! obdobie“). Vlastné kreslenie kódom, žiadne cudzie obrázky ani logá:
//!
//! - [`ram`] – ozdoby v pásoch **mimo bezpečnej plochy akcie** (s odstupom – nikdy pod textom ani pod rámikom
//!   zamerania) a pri spodnom okraji podľa výzdoby témy: zima sneh, vločky a cencúle; Vianoce sneh (H174); jar
//!   kvety, púčiky a tráva; leto slnko, lesk a more; jeseň lístie; Valentín srdiečka; MDŽ kvety a tulipány; Veľká
//!   noc kraslice a bahniatka. Kreslí sa do farebného pozadia (`prvky_tv::pozadie_domova`), teda **raz** – potom
//!   sa pozadie len kopíruje (H27) na Domove, v Nastaveniach, S3, IPTV aj Doplnkoch;
//! - [`ozdoba_domova`] – ozdoba cez pravý horný roh panela Aplikácie (Domov, Mozaika – v podklade H36, kreslí sa
//!   raz): zasnežená jedlička, ozdobená vetvička (Vianoce), kvitnúca halúzka, slnko s čajkami a plachetnicou,
//!   halúzka s lístím a žaluďmi, girlanda srdiečok, karafiáty s mašľou, bahniatka s kraslicami;
//! - [`castice_setrica`] – vločky, lupene, svetlušky, lístie, srdiečka alebo vajíčka šetriča Nočná orchidea; poloha
//!   je funkcia minúty – posunú sa raz za minútu spolu s hodinami (žiadne prebudenie navyše, OLED nevypáli);
//! - [`Ozdoby`] – farby ozdôb odvodené z témy (každá farebná ozdoba ≥ 3 : 1 voči pozadiu, na ktorom leží).
//!
//! Rozmiestnenie je pevné (xorshift32 s pevným semienkom – G. Marsaglia, „Xorshift RNGs“, Journal of Statistical
//! Software 8(14), 2003): ten istý obraz pri každom kreslení (pamäte a skúšky bod po bode).

use crate::kontrast::{farba_so_svietivostou, pomer, svietivost};
use crate::kreslic::Kreslic;
use crate::miery::{OkrajeTv, TV_AKCIA_BEZ_OREZANIA_X, TV_AKCIA_BEZ_OREZANIA_Y};
use crate::tema::{Tema, Vyzdoba};
use orchidea_pismo::{Farba, zmiesaj};

/// Farby ozdôb pre tému.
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
    /// H201: kvety a srdiečka
    pub ruzova: Farba,
    /// H201: lupene a bahniatka (vo svetlých témach sivohnedá – biela by nebola vidieť)
    pub biela: Farba,
    /// H201: stredy kvetov, slnko, kraslice
    pub zlta: Farba,
    /// H201: lístie, lúče slnka
    pub oranzova: Farba,
    /// H201: lístie, žalude, trup lodičky
    pub hneda: Farba,
    /// H201: more, kraslice
    pub modra: Farba,
    /// H201: pena mora
    pub tyrkysova: Farba,
    /// H201: tráva a mladé listy
    pub zelena: Farba,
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
                ruzova: d(0xF27BA8),
                biela: 0xF4EEF0,
                zlta: d(0xF5CF4A),
                oranzova: d(0xEE8A3A),
                hneda: d(0xB57E4E),
                modra: d(0x4FA3E0),
                tyrkysova: d(0x6ADBD0),
                zelena: d(0x6CC24A),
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
                ruzova: d(0xA82E66),
                biela: d(0x7E7470),
                zlta: d(0x7D6200),
                oranzova: d(0x9A4A0A),
                hneda: d(0x6A4428),
                modra: d(0x1F5E99),
                tyrkysova: d(0x13766E),
                zelena: d(0x2F6E1E),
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
/// závej od `dole` po spodok. Všetko mimo plochy akcie s odstupom [`ODSTUP_RAMU`] – obsah na hranici plochy akcie
/// (plagáty S3) tam nezasiahne. **H208:** plocha akcie podľa orezania televízora (`miery::OkrajeTv` – tá istá
/// kalibrácia ako obrazovky; nález H203 d12) – pásy ležia medzi okrajom viditeľného obrazu (`orez_x`, `orez_y`)
/// a plochou akcie; pri televízore bez orezania sú úzke (obsah ide skoro po okraj – vlastník 10. 12.).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PasyRamu {
    pub vlavo: f32,
    pub vpravo: f32,
    pub hore: f32,
    pub dole: f32,
    /// H208: okraj viditeľného obrazu (orezanie televízora) vľavo a vpravo, hore a dole
    pub orez_x: f32,
    pub orez_y: f32,
}

/// **H208:** odstup ozdôb rámu od plochy akcie (vodorovne, zvislo) – do H208 24 × 16 bodov pri ploche akcie
/// 68 × 40; s vnútorným okrajom dizajnu 32 × 24 menší, aby pásy ostali (rámik zamerania horného radu môže
/// ozdobu horného pásu prekryť – ozdoby sú v pozadí).
pub const ODSTUP_RAMU: (f32, f32) = (16.0, 8.0);

impl PasyRamu {
    pub fn pre(w: f32, h: f32, okraje: OkrajeTv) -> PasyRamu {
        let (ox, oy) = (okraje.x as f32, okraje.y as f32);
        let (ax, ay) = (TV_AKCIA_BEZ_OREZANIA_X + ox, TV_AKCIA_BEZ_OREZANIA_Y + oy);
        let (dx, dy) = ODSTUP_RAMU;
        // dole bez odstupu: závej, tráva, more a lístie sú najviac 22 bodov vysoké (pod plochou akcie 24 bodov)
        PasyRamu { vlavo: ax - dx, vpravo: w - ax + dx, hore: ay - dy, dole: h - ay, orez_x: ox, orez_y: oy }
    }
}

/// Vločky snehového rámu: (druh, stred x, stred y, priemer, krytie 0–1) – pevné rozmiestnenie v bunkách pásov
/// (stratifikované – nezhlukujú sa), asi 60 % buniek má vločku.
pub fn vlocky_ramu(w: f32, h: f32, okraje: OkrajeTv) -> Vec<(DruhVlocky, f32, f32, f32, f32)> {
    miesta_ramu(w, h, okraje, 0x0C1D_2026)
}

/// **H201:** miesta ozdôb rámu so semienkom `seme` – rovnaké bunky ako [`vlocky_ramu`] (druh = veľkosť: malá,
/// stredná, veľká ozdoba).
pub fn miesta_ramu(w: f32, h: f32, okraje: OkrajeTv, seme: u32) -> Vec<(DruhVlocky, f32, f32, f32, f32)> {
    let p = PasyRamu::pre(w, h, okraje);
    let (ox, oy) = (p.orez_x, p.orez_y);
    let mut n = Nahoda(seme);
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
    for (x0, x1) in [(ox + 4.0, p.vlavo - 2.0), (p.vpravo + 2.0, w - ox - 4.0)] {
        let mut y = oy + 4.0;
        while y + 40.0 <= p.dole - 4.0 {
            bunka(&mut n, x0, x1, y, y + 40.0);
            y += 40.0;
        }
    }
    // horný pás medzi bočnými: bunky 48 bodov na šírku
    let mut x = p.vlavo;
    while x + 48.0 <= p.vpravo {
        bunka(&mut n, x, x + 48.0, oy + 3.0, p.hore - 2.0);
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
/// H208: závej pri spodnom okraji viditeľného obrazu (orezanie `okraje`).
pub fn ram_so_snehom(k: &mut Kreslic, t: &Tema, okraje: OkrajeTv) {
    let o = Ozdoby::pre(t);
    let m = k.mierka;
    let (w, h) = (k.p.sirka as f32 / m, k.p.vyska as f32 / m);
    for (d, x, y, s, a) in vlocky_ramu(w, h, okraje) {
        let f = zmiesaj(bod(k, x, y), o.sneh, (o.krytie_snehu as f32 * a).round() as u8);
        vlocka(k, d, x, y, s, f);
    }
    let h = h - okraje.y as f32;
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

// ---------------------------------------------------------------------------------------------------------------
// H201 – ozdoby ročných období a sviatkov
// ---------------------------------------------------------------------------------------------------------------

/// Body elipsy so stredom (cx, cy), polosami `a` (pozdĺž smeru `uhol`, radiány) a `b`.
pub fn elipsa(cx: f32, cy: f32, a: f32, b: f32, uhol: f32) -> Vec<(f32, f32)> {
    let (su, cu) = uhol.sin_cos();
    (0..24)
        .map(|i| {
            let t = std::f32::consts::TAU * i as f32 / 24.0;
            let (x, y) = (a * t.cos(), b * t.sin());
            (cx + x * cu - y * su, cy + x * su + y * cu)
        })
        .collect()
}

/// Body srdiečka so stredom (cx, cy) a šírkou `s` otočeného o `uhol` – známa parametrická krivka srdca
/// x = 16 sin³ t, y = 13 cos t − 5 cos 2t − 2 cos 3t − cos 4t (E. W. Weisstein, „Heart Curve“, MathWorld –
/// A Wolfram Web Resource; len rovnica, kód vlastný).
pub fn srdce(cx: f32, cy: f32, s: f32, uhol: f32) -> Vec<(f32, f32)> {
    let m = s / 33.0;
    let (su, cu) = uhol.sin_cos();
    (0..40)
        .map(|i| {
            let t = std::f32::consts::TAU * i as f32 / 40.0;
            let x = 16.0 * t.sin().powi(3) * m;
            let y = -(13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos()) * m
                + 2.5 * m;
            (cx + x * cu - y * su, cy + x * su + y * cu)
        })
        .collect()
}

/// Body lístka špicatého na oboch koncoch: stred (cx, cy), dĺžka `l` v smere `uhol`, šírka `w`.
pub fn list(cx: f32, cy: f32, l: f32, w: f32, uhol: f32) -> Vec<(f32, f32)> {
    let (su, cu) = uhol.sin_cos();
    let n = 10;
    let mut b = Vec::with_capacity(2 * n + 2);
    for strana in [1.0f32, -1.0] {
        for i in 0..=n {
            let i = if strana > 0.0 { i } else { n - i };
            let t = i as f32 / n as f32;
            let x = -l / 2.0 + l * t;
            let y = strana * w / 2.0 * (std::f32::consts::PI * t).sin().powf(0.8) * (1.0 - 0.25 * t);
            b.push((cx + x * cu - y * su, cy + x * su + y * cu));
        }
    }
    b
}

/// Polovičná šírka vajíčka v relatívnej výške `v` ∈ [−1, 1] (dole širšie).
fn polsirka_vajca(w: f32, v: f32) -> f32 {
    w / 2.0 * (1.0 - v * v).max(0.0).sqrt() * (1.0 + 0.12 * v)
}

/// Body vajíčka (kraslice) so stredom (cx, cy), šírkou `w` a výškou `h` – dole širšie.
pub fn vajce(cx: f32, cy: f32, w: f32, h: f32) -> Vec<(f32, f32)> {
    (0..28)
        .map(|i| {
            let t = std::f32::consts::TAU * i as f32 / 28.0;
            let v = t.sin();
            (cx + w / 2.0 * t.cos() * (1.0 + 0.12 * v), cy + h / 2.0 * v)
        })
        .collect()
}

/// **Kraslica** so stredom (cx, cy): vajíčko vo farbe `zaklad`, dva pásy vo farbe `vzor` a medzi nimi cikcak
/// (`druh` párny) alebo bodky (nepárny); odlesk zľava hore.
#[allow(clippy::too_many_arguments)]
pub fn kraslica(k: &mut Kreslic, cx: f32, cy: f32, w: f32, h: f32, zaklad: Farba, vzor: Farba, druh: u32) {
    k.mnohouholnik(&vajce(cx, cy, w, h), zaklad);
    let hp = (h * 0.07).max(1.2);
    for v in [-0.42f32, 0.38] {
        let y = cy + v * h / 2.0;
        let sw = polsirka_vajca(w, v) - 0.6;
        k.obdlznik(cx - sw, y - hp / 2.0, 2.0 * sw, hp, 0.0, vzor);
    }
    if druh.is_multiple_of(2) {
        // cikcak medzi pásmi
        let n = 6;
        let (y0, y1) = (cy - 0.18 * h / 2.0, cy + 0.14 * h / 2.0);
        let sw = polsirka_vajca(w, 0.0) * 0.86;
        let body: Vec<(f32, f32)> = (0..=n)
            .map(|i| (cx - sw + 2.0 * sw * i as f32 / n as f32, if i % 2 == 0 { y0 } else { y1 }))
            .collect();
        for d in body.windows(2) {
            k.ciara(d[0], d[1], (w * 0.07).max(1.1), vzor);
        }
    } else {
        for dx in [-0.45f32, 0.0, 0.45] {
            k.kruh(cx + dx * w / 2.0, cy - 0.02 * h, (w * 0.08).max(1.1), vzor);
        }
    }
    k.mnohouholnik(
        &elipsa(cx - w * 0.2, cy - h * 0.24, w * 0.08, h * 0.12, 0.5),
        zmiesaj(zaklad, 0xFFFFFF, 120),
    );
}

/// **Kvet** s `n` lupeňmi (elipsy) polomeru `r`, otočený o `rot`, so stredom vo farbe `stred`.
#[allow(clippy::too_many_arguments)]
pub fn kvet(k: &mut Kreslic, cx: f32, cy: f32, r: f32, n: usize, rot: f32, lupene: Farba, stred: Farba) {
    for i in 0..n {
        let u = rot + std::f32::consts::TAU * i as f32 / n as f32;
        let (su, cu) = u.sin_cos();
        k.mnohouholnik(&elipsa(cx + 0.5 * r * cu, cy + 0.5 * r * su, 0.52 * r, 0.34 * r, u), lupene);
    }
    k.kruh(cx, cy, (0.28 * r).max(0.9), stred);
}

/// **Karafiát** (MDŽ): zúbkovaná hlava polomeru `r` (tmavší stred) nad zeleným kalichom.
pub fn karafiat(k: &mut Kreslic, cx: f32, cy: f32, r: f32, f: Farba, kalich: Farba) {
    k.mnohouholnik(&elipsa(cx + 0.95 * r, cy + 0.1 * r, 0.55 * r, 0.28 * r, 0.0), kalich);
    let zubky: Vec<(f32, f32)> = (0..36)
        .map(|i| {
            let u = std::f32::consts::TAU * i as f32 / 36.0;
            let q = r * if i % 2 == 0 { 1.0 } else { 0.84 };
            (cx + q * u.cos(), cy + q * u.sin())
        })
        .collect();
    k.mnohouholnik(&zubky, zmiesaj(f, 0x000000, 50));
    let vnutro: Vec<(f32, f32)> =
        zubky.iter().map(|&(x, y)| (cx + (x - cx) * 0.8, cy + (y - cy) * 0.8)).collect();
    k.mnohouholnik(&vnutro, f);
    k.kruh(cx - 0.1 * r, cy - 0.1 * r, 0.3 * r, zmiesaj(f, 0xFFFFFF, 70));
}

/// **Tulipán** so stredom kalicha (cx, cy) a veľkosťou `s`: tri špicaté lupene.
pub fn tulipan(k: &mut Kreslic, cx: f32, cy: f32, s: f32, f: Farba) {
    let mut b = Vec::new();
    for i in 0..=12 {
        let u = std::f32::consts::PI * i as f32 / 12.0;
        b.push((cx - s / 2.0 * u.cos(), cy + s * 0.12 + s * 0.38 * u.sin()));
    }
    b.extend([(cx + s / 2.0, cy - s * 0.42), (cx + s * 0.2, cy - s * 0.12), (cx, cy - s * 0.48)]);
    b.extend([(cx - s * 0.2, cy - s * 0.12), (cx - s / 2.0, cy - s * 0.42)]);
    k.mnohouholnik(&b, f);
    k.ciara((cx, cy - s * 0.3), (cx, cy + s * 0.3), (s * 0.08).max(1.0), zmiesaj(f, 0x000000, 60));
}

/// **Slnko**: kruh polomeru `r` a `luce` lúčov (striedavo dlhé a krátke) vo farbách `f` a `f2`.
pub fn slnko(k: &mut Kreslic, cx: f32, cy: f32, r: f32, luce: usize, f: Farba, f2: Farba) {
    for i in 0..luce {
        let u = std::f32::consts::TAU * i as f32 / luce as f32;
        let dlzka = if i % 2 == 0 { 1.75 } else { 1.45 };
        let (su, cu) = u.sin_cos();
        let farba = if i % 2 == 0 { f } else { f2 };
        k.ciara(
            (cx + 1.22 * r * cu, cy + 1.22 * r * su),
            (cx + dlzka * r * cu, cy + dlzka * r * su),
            r * 0.16,
            farba,
        );
    }
    k.kruh(cx, cy, r, f);
    k.kruh(cx - 0.2 * r, cy - 0.2 * r, 0.55 * r, zmiesaj(f, 0xFFFFFF, 70));
}

/// **Čajka** – dve prehnuté krídla so stredom (cx, cy) a rozpätím `s`.
pub fn cajka(k: &mut Kreslic, cx: f32, cy: f32, s: f32, f: Farba) {
    for strana in [-1.0f32, 1.0] {
        let p0 = (cx, cy);
        let p1 = (cx + strana * s * 0.22, cy - s * 0.3);
        let p2 = (cx + strana * s * 0.5, cy - s * 0.08);
        let mut a = p0;
        for i in 1..=6 {
            let b = bezier(p0, p1, p2, i as f32 / 6.0);
            k.ciara(a, b, (s * 0.09).max(1.2), f);
            a = b;
        }
    }
}

/// **Cencúľ** zo stropu v bode (x, y0): dĺžka `l`, šírka `w`, svetlý lem vľavo.
pub fn cencul(k: &mut Kreslic, x: f32, y0: f32, l: f32, w: f32, f: Farba, lem: Farba) {
    k.mnohouholnik(
        &[(x - w / 2.0, y0), (x + w / 2.0, y0), (x + w * 0.08, y0 + l), (x - w * 0.08, y0 + l)],
        f,
    );
    k.ciara((x - w * 0.22, y0 + 0.5), (x - w * 0.05, y0 + l * 0.7), (w * 0.22).max(0.8), lem);
}

/// **Bahniatko** (kvet vŕby) – chlpatá elipsa v smere `uhol` s odleskom.
pub fn bahniatko(k: &mut Kreslic, cx: f32, cy: f32, l: f32, uhol: f32, f: Farba) {
    k.mnohouholnik(&elipsa(cx, cy, l / 2.0, l * 0.32, uhol), zmiesaj(f, 0x000000, 40));
    k.mnohouholnik(&elipsa(cx, cy, l * 0.44, l * 0.26, uhol), f);
    let (su, cu) = uhol.sin_cos();
    k.kruh(
        cx - 0.12 * l * cu + 0.06 * l * su,
        cy - 0.12 * l * su - 0.06 * l * cu,
        l * 0.1,
        zmiesaj(f, 0xFFFFFF, 140),
    );
}

/// **Žaluď** visiaci z bodu (x, y): stopka, telo a čiapočka.
pub fn zalud(k: &mut Kreslic, o: &Ozdoby, x: f32, y: f32, s: f32) {
    k.ciara((x, y), (x + 1.0, y + s * 0.35), (s * 0.12).max(1.2), o.haluzka);
    let cy = y + s * 0.35 + s * 0.62;
    k.mnohouholnik(&elipsa(x + 1.0, cy, s * 0.42, s * 0.34, std::f32::consts::FRAC_PI_2), o.hneda);
    k.mnohouholnik(&elipsa(x + 1.0, cy - s * 0.32, s * 0.4, s * 0.22, 0.0), zmiesaj(o.hneda, 0x000000, 90));
    k.kruh(x - s * 0.08, cy + s * 0.02, s * 0.1, zmiesaj(o.hneda, 0xFFFFFF, 90));
}

/// Veľkosť drobnej ozdoby rámu (tri triedy ako vločky).
fn trieda(d: DruhVlocky) -> usize {
    match d {
        DruhVlocky::Bodka => 0,
        DruhVlocky::Hviezdicka => 1,
        DruhVlocky::Vlocka => 2,
    }
}

/// Semienko rozmiestnenia ozdôb rámu pre výzdobu (sneh – H174).
fn seme_ramu(v: Vyzdoba) -> u32 {
    match v {
        Vyzdoba::Ziadna | Vyzdoba::Zima | Vyzdoba::Vianoce => 0x0C1D_2026,
        Vyzdoba::Jar => 0x1A2B_0320,
        Vyzdoba::Leto => 0x2B3C_0621,
        Vyzdoba::Jesen => 0x3C4D_0923,
        Vyzdoba::Valentin => 0x4D5E_0214,
        Vyzdoba::Mdz => 0x5E6F_0308,
        Vyzdoba::VelkaNoc => 0x6F70_0405,
    }
}

/// Je téma Polnoc (OLED – ozdoby tlmenejšie)?
fn je_polnoc(t: &Tema) -> bool {
    t.okolie == 0x000000 && !t.vysoky_kontrast
}

/// **Ozdoby rámu** podľa výzdoby témy `t` na celom plátne `k` (farebné pozadie – kreslí sa raz): drobné ozdoby
/// v pásoch [`PasyRamu`] a pás pri spodnom okraji pod hranicou `PasyRamu::dole` (sneh, tráva s kvetmi,
/// tulipánmi alebo kraslicami, more, lístie, girlanda srdiečok). Farba ozdoby = bod pozadia pod ňou zmiešaný
/// s farbou ozdoby (mäkko zapadne do pozadia; žiadna ozdoba nemá presne farbu rámika ani akcentu).
/// **H208:** všetko pri okraji viditeľného obrazu – orezanie televízora `okraje` (tá istá kalibrácia ako
/// obrazovky).
pub fn ram(k: &mut Kreslic, t: &Tema, okraje: OkrajeTv) {
    let v = t.vyzdoba;
    let oy = okraje.y as f32;
    match v {
        Vyzdoba::Ziadna => return,
        Vyzdoba::Vianoce => return ram_so_snehom(k, t, okraje),
        Vyzdoba::Zima => {
            cencule(k, t, oy);
            return ram_so_snehom(k, t, okraje);
        }
        _ => {}
    }
    let o = Ozdoby::pre(t);
    let m = k.mierka;
    let (w, h) = (k.p.sirka as f32 / m, k.p.vyska as f32 / m);
    let kr = if je_polnoc(t) { 0.7 } else { 1.0 };
    if v == Vyzdoba::Leto {
        // polovica slnka nad horným okrajom vpravo (lúče končia nad hranicou horného pásu)
        let (sx, pz) = (w * 0.86, bod(k, w * 0.86, oy + 6.0));
        let zm = |f: Farba, a: f32| zmiesaj(pz, f, (a * kr) as u8);
        slnko(k, sx, oy + 1.0, 11.0, 12, zm(o.zlta, 230.0), zm(o.oranzova, 200.0));
    }
    let mut n = Nahoda(seme_ramu(v) ^ 0x9E37_79B9);
    for (i, (d, x, y, sz, a)) in miesta_ramu(w, h, okraje, seme_ramu(v)).into_iter().enumerate() {
        let pz = bod(k, x, y);
        let zm = |f: Farba, sila: f32| zmiesaj(pz, f, (235.0 * sila * a * kr).round().min(255.0) as u8);
        let c = trieda(d);
        let rot = n.medzi(-0.6, 0.6);
        let r = sz / 2.0;
        match v {
            Vyzdoba::Jar => match c {
                0 => k.kruh(x, y, r, zm(if i % 2 == 0 { o.ruzova } else { o.biela }, 0.8)),
                1 => kvet(k, x, y, r, 5, rot, zm(zmiesaj(o.biela, o.ruzova, 90), 1.0), zm(o.zlta, 1.0)),
                _ => {
                    // púčik: zelený kalich a ružová špička
                    let u = rot - std::f32::consts::FRAC_PI_2;
                    let (su, cu) = u.sin_cos();
                    k.mnohouholnik(
                        &elipsa(x - 0.2 * r * cu, y - 0.2 * r * su, 0.62 * r, 0.36 * r, u),
                        zm(o.zelena, 1.0),
                    );
                    k.mnohouholnik(
                        &elipsa(x + 0.25 * r * cu, y + 0.25 * r * su, 0.5 * r, 0.3 * r, u),
                        zm(o.ruzova, 1.0),
                    );
                }
            },
            Vyzdoba::Leto => match c {
                0 => k.kruh(x, y, r, zm(if i % 2 == 0 { o.zlta } else { o.oranzova }, 0.85)),
                1 => {
                    // lesk slnka na vode: štvorcípa iskra
                    let f = zm(o.zlta, 1.0);
                    k.ciara((x - r, y), (x + r, y), (r * 0.22).max(1.0), f);
                    k.ciara((x, y - r * 0.7), (x, y + r * 0.7), (r * 0.22).max(1.0), f);
                }
                _ => slnko(k, x, y, sz * 0.27, 8, zm(o.zlta, 1.0), zm(o.oranzova, 1.0)),
            },
            Vyzdoba::Jesen => {
                let farby = [o.oranzova, o.cervena, o.zlta, o.hneda];
                if c == 0 {
                    k.kruh(x, y, r, zm(farby[i % 4], 0.8));
                } else {
                    let f = zm(farby[i % 4], 1.0);
                    let u = rot * 2.5 + i as f32;
                    k.mnohouholnik(&list(x, y, sz, sz * 0.5, u), f);
                    let (su, cu) = u.sin_cos();
                    k.ciara(
                        (x - 0.4 * sz * cu, y - 0.4 * sz * su),
                        (x + 0.4 * sz * cu, y + 0.4 * sz * su),
                        0.9,
                        zmiesaj(f, 0, 70),
                    );
                }
            }
            Vyzdoba::Valentin => {
                let (f, s2) = match c {
                    0 => (o.ruzova, sz * 1.15),
                    1 => (if i % 2 == 0 { o.ruzova } else { o.cervena }, sz),
                    _ => (o.cervena, sz),
                };
                k.mnohouholnik(&srdce(x, y, s2.min(sz), rot * 0.5), zm(f, if c == 0 { 0.8 } else { 1.0 }));
                if c == 2 {
                    k.mnohouholnik(&srdce(x, y, sz * 0.5, rot * 0.5), zm(o.ruzova, 1.0));
                }
            }
            Vyzdoba::Mdz => match c {
                0 => k.kruh(x, y, r, zm(if i % 2 == 0 { o.ruzova } else { o.cervena }, 0.8)),
                1 => tulipan(k, x, y, sz, zm([o.cervena, o.ruzova, o.zlta][i % 3], 1.0)),
                _ => karafiat(k, x, y, sz * 0.33, zm(o.cervena, 1.0), zm(o.zelena, 1.0)),
            },
            Vyzdoba::VelkaNoc => match c {
                0 => bahniatko(k, x, y, sz * 1.2, rot + std::f32::consts::FRAC_PI_2, zm(o.biela, 0.85)),
                _ => {
                    let farby =
                        [(o.cervena, o.zlta), (o.modra, o.biela), (o.zlta, o.cervena), (o.zelena, o.zlta)];
                    let (z, vz) = farby[i % 4];
                    kraslica(k, x, y, sz * 0.72, sz, zm(z, 1.0), zm(vz, 1.0), i as u32);
                }
            },
            Vyzdoba::Ziadna | Vyzdoba::Zima | Vyzdoba::Vianoce => {}
        }
    }
    match v {
        Vyzdoba::Jar | Vyzdoba::Mdz | Vyzdoba::VelkaNoc => trava(k, t, &o, oy),
        Vyzdoba::Leto => more(k, t, &o, oy),
        Vyzdoba::Jesen => kopa_listia(k, t, &o, oy),
        Vyzdoba::Valentin => girlanda(k, t, &o, oy),
        Vyzdoba::Ziadna | Vyzdoba::Zima | Vyzdoba::Vianoce => {}
    }
}

/// **Cencúle a mráz** pri hornom okraji (Zimná orchidea): inovať 2 body a cencúle dĺžky 5–18 bodov – všetko nad
/// hranicou horného pásu.
fn cencule(k: &mut Kreslic, t: &Tema, oy: f32) {
    let o = Ozdoby::pre(t);
    let m = k.mierka;
    let w = k.p.sirka as f32 / m;
    let a = o.krytie_snehu as f32;
    // inovať: 2 body pri hornom okraji viditeľného obrazu (H208: pod orezaním televízora)
    let od = ((oy * m).round() as usize).min(k.p.vyska);
    let (pw, riadkov) = (k.p.sirka, ((2.0 * m).ceil() as usize).min(k.p.vyska - od));
    for py in 0..riadkov {
        let sila = (a * (1.0 - py as f32 / riadkov as f32 * 0.5)) as u8;
        let py = py + od;
        for px in 0..pw {
            let i = py * pw + px;
            k.p.body[i] = zmiesaj(k.p.body[i], o.sneh, sila);
        }
    }
    let mut n = Nahoda(0x1CE_2026);
    let mut x = 6.0 + n.medzi(0.0, 20.0);
    while x < w - 6.0 {
        let (l, sirka) = (n.medzi(5.0, 18.0), n.medzi(3.0, 6.0));
        let pz = bod(k, x, oy + 8.0);
        let f = zmiesaj(pz, o.sneh, (a * n.medzi(0.9, 1.3)).min(230.0) as u8);
        let lem = zmiesaj(pz, if t.tmava { 0xFFFFFF } else { o.sneh }, (a * 1.4).min(240.0) as u8);
        cencul(k, x, oy, l, sirka, f, lem);
        x += n.medzi(18.0, 46.0);
    }
}

/// **Tráva** pri spodnom okraji (jar, MDŽ, Veľká noc): steblá 5–20 bodov (pod hranicou spodného pásu) a v nej
/// kvietky (jar), tulipány (MDŽ) alebo kraslice (Veľká noc).
fn trava(k: &mut Kreslic, t: &Tema, o: &Ozdoby, oy: f32) {
    let m = k.mierka;
    let (w, h) = (k.p.sirka as f32 / m, k.p.vyska as f32 / m - oy);
    let kr = if je_polnoc(t) { 0.7 } else { 1.0 };
    let mut n = Nahoda(0x7EA_2026 ^ t.vyzdoba as u32);
    let zelene = [o.zelena, o.ihlicie, zmiesaj(o.zelena, o.zlta, 50)];
    for vrstva in 0..2 {
        let mut x = 1.0 + n.medzi(0.0, 3.0);
        while x < w {
            let vyska = n.medzi(5.0, 13.0) + 7.0 * (0.5 + 0.5 * (x / 97.0 + vrstva as f32).sin());
            let vyska = vyska.min(20.0) * if vrstva == 0 { 1.0 } else { 0.75 };
            let sklon = n.medzi(-4.0, 4.0);
            let pz = bod(k, x, h - vyska / 2.0);
            let zaklad = zelene[(n.dalsie() % 3) as usize];
            let f =
                zmiesaj(pz, if vrstva == 0 { zmiesaj(zaklad, 0, 50) } else { zaklad }, (215.0 * kr) as u8);
            k.mnohouholnik(&[(x - 1.7, h + 1.0), (x + 1.7, h + 1.0), (x + sklon, h - vyska)], f);
            x += n.medzi(3.0, 6.5);
        }
    }
    // kvety v tráve
    let mut x = 40.0 + n.medzi(0.0, 60.0);
    let mut i = 0usize;
    while x < w - 20.0 {
        let zm = |k: &Kreslic, f: Farba, y: f32| zmiesaj(bod(k, x, y), f, (240.0 * kr) as u8);
        match t.vyzdoba {
            Vyzdoba::Mdz => {
                let stonka = zm(k, o.ihlicie, h - 6.0);
                k.ciara((x, h), (x + 0.5, h - 9.0), 1.6, stonka);
                let f = zm(k, [o.cervena, o.ruzova, o.zlta, o.cervena][i % 4], h - 14.0);
                tulipan(k, x + 0.5, h - 14.0, 10.5, f);
            }
            Vyzdoba::VelkaNoc => {
                let farby =
                    [(o.cervena, o.zlta), (o.modra, o.biela), (o.zlta, o.cervena), (o.ruzova, o.biela)];
                let (z, vz) = farby[i % 4];
                let (z, vz) = (zm(k, z, h - 9.0), zm(k, vz, h - 9.0));
                kraslica(k, x, h - 9.0, 11.0, 15.0, z, vz, i as u32);
            }
            _ => {
                let lupene =
                    zm(k, if i % 3 == 2 { o.modra } else { zmiesaj(o.biela, o.ruzova, 70) }, h - 15.0);
                let stred = zm(k, o.zlta, h - 15.0);
                kvet(k, x, h - 15.0, 4.6, 5, i as f32, lupene, stred);
            }
        }
        x += n.medzi(80.0, 170.0);
        i += 1;
    }
}

/// **More** pri spodnom okraji (leto): zadná vlna (modrá) a predná (tyrkysová) so svetlou penou – po stĺpcoch
/// obrazových bodov s vyhladeným vrcholom; najvyššia vlna 21 bodov nad spodkom.
fn more(k: &mut Kreslic, t: &Tema, o: &Ozdoby, oy: f32) {
    use std::f32::consts::TAU;
    let m = k.mierka;
    let h = k.p.vyska as f32 / m - oy;
    let (pw, ph) = (k.p.sirka, k.p.vyska);
    let kr = if je_polnoc(t) { 0.7 } else { 1.0 };
    let pena = if t.tmava { 0xFFFFFF } else { o.sneh };
    // (základ, amplitúdy a vlnové dĺžky dvoch sínusov, fázy) zadnej a prednej vlny
    let vlny = [
        ((14.0, 4.0, 180.0, 0.3, 2.5, 67.0, 1.1), o.modra, 150.0),
        ((8.0, 3.0, 120.0, 2.0, 1.5, 41.0, 0.0), o.tyrkysova, 175.0),
    ];
    for ((h0, a1, l1, f1, a2, l2, f2), f, krytie) in vlny {
        let vyska = |x: f32| h0 + a1 * (TAU * x / l1 + f1).sin() + a2 * (TAU * x / l2 + f2).sin();
        for px in 0..pw {
            let x = (px as f32 + 0.5) / m;
            let vrchol = (h - vyska(x)) * m;
            let od = (vrchol.floor() as isize - 1).max(0) as usize;
            for py in od..ph {
                let pod = (py as f32 + 1.0 - vrchol).clamp(0.0, 1.0);
                if pod <= 0.0 {
                    continue;
                }
                let hlbka = ((py as f32 + 0.5 - vrchol) / (ph as f32 - vrchol).max(1.0)).clamp(0.0, 1.0);
                let lem = (py as f32 + 0.5 - vrchol) / m;
                let i = py * pw + px;
                let mut b =
                    zmiesaj(k.p.body[i], f, (krytie * kr * (0.85 + 0.25 * hlbka) * pod).min(255.0) as u8);
                if lem < 1.6 {
                    b = zmiesaj(b, pena, (150.0 * kr * (1.0 - (lem / 1.6).max(0.0)) * pod) as u8);
                }
                k.p.body[i] = b;
            }
        }
    }
}

/// **Kopa lístia** pri spodnom okraji (jeseň): mäkký val 4–16 bodov a na ňom lístky (vrch najviac 22 bodov nad
/// spodkom).
fn kopa_listia(k: &mut Kreslic, t: &Tema, o: &Ozdoby, oy: f32) {
    use std::f32::consts::TAU;
    let m = k.mierka;
    let (w, h) = (k.p.sirka as f32 / m, k.p.vyska as f32 / m - oy);
    let (pw, ph) = (k.p.sirka, k.p.vyska);
    let kr = if je_polnoc(t) { 0.7 } else { 1.0 };
    let val = |x: f32| 10.0 + 4.0 * (TAU * x / 430.0 + 0.4).sin() + 2.0 * (TAU * x / 150.0 + 1.7).sin();
    for px in 0..pw {
        let x = (px as f32 + 0.5) / m;
        let vrchol = (h - val(x)) * m;
        let od = (vrchol.floor() as isize - 1).max(0) as usize;
        for py in od..ph {
            let pod = (py as f32 + 1.0 - vrchol).clamp(0.0, 1.0);
            if pod <= 0.0 {
                continue;
            }
            let i = py * pw + px;
            k.p.body[i] = zmiesaj(k.p.body[i], o.hneda, (150.0 * kr * pod) as u8);
        }
    }
    let mut n = Nahoda(0x1157_2026);
    let farby = [o.oranzova, o.cervena, o.zlta, o.hneda];
    let mut x = 4.0;
    let mut i = 0;
    while x < w - 4.0 {
        let l = n.medzi(10.0, 14.0);
        let y = h - val(x) + n.medzi(1.0, 4.0);
        let f = zmiesaj(bod(k, x, y), farby[i % 4], (225.0 * kr) as u8);
        k.mnohouholnik(&list(x, y, l, l * 0.5, n.medzi(-0.5, 0.5)), f);
        x += n.medzi(14.0, 30.0);
        i += 1;
    }
}

/// **Girlanda srdiečok** pri spodnom okraji (Valentín): šnúra prevesená medzi kolíkmi (každých 160 bodov) a na nej
/// srdiečka.
fn girlanda(k: &mut Kreslic, t: &Tema, o: &Ozdoby, oy: f32) {
    let m = k.mierka;
    let (w, h) = (k.p.sirka as f32 / m, k.p.vyska as f32 / m - oy);
    let kr = if je_polnoc(t) { 0.7 } else { 1.0 };
    let snura = |x: f32| {
        let u = (x / 160.0).fract();
        h - 19.0 + 6.0 * (1.0 - (2.0 * u - 1.0).powi(2))
    };
    let fs = zmiesaj(bod(k, 10.0, h - 16.0), o.zlata, (200.0 * kr) as u8);
    let mut x = 0.0;
    while x < w {
        k.ciara((x, snura(x)), (x + 4.0, snura(x + 4.0)), 1.3, fs);
        x += 4.0;
    }
    let farby = [o.cervena, o.ruzova, o.orchideova];
    let mut x = 20.0;
    let mut i = 0;
    while x < w - 10.0 {
        let y = snura(x) + 6.0;
        let f = zmiesaj(bod(k, x, y), farby[i % 3], (235.0 * kr) as u8);
        k.mnohouholnik(&srdce(x, y, 10.0, 0.0), f);
        x += 40.0;
        i += 1;
    }
}

/// Bod a smer (uhol) na kvadratickej Bézierovej krivke v parametri `t`.
fn bod_a_smer(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), t: f32) -> ((f32, f32), f32) {
    let a = bezier(p0, p1, p2, t);
    let b = bezier(p0, p1, p2, (t + 0.01).min(1.0));
    let c = bezier(p0, p1, p2, (t - 0.01).max(0.0));
    (a, (b.1 - c.1).atan2(b.0 - c.0))
}

/// Holá halúzka od `p0` po `p2` cez `p1` hrúbky `hrubka` (k špičke tenšia).
fn haluzka(k: &mut Kreslic, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), hrubka: f32, f: Farba) {
    let dlzka = (p1.0 - p0.0).hypot(p1.1 - p0.1) + (p2.0 - p1.0).hypot(p2.1 - p1.1);
    let kusov = ((dlzka / 10.0).ceil() as usize).max(2);
    for i in 0..kusov {
        let (t0, t1) = (i as f32 / kusov as f32, (i + 1) as f32 / kusov as f32);
        k.ciara(bezier(p0, p1, p2, t0), bezier(p0, p1, p2, t1), hrubka * (1.0 - 0.55 * t0), f);
    }
}

/// Hlavná a dve bočné halúzky ozdoby Domova (rovnaký tvar ako vianočná vetvička): ((p0, p1, p2) hlavnej,
/// bočná 1, bočná 2).
type Krivka = ((f32, f32), (f32, f32), (f32, f32));
fn krivky_domova(pravy: f32, horny: f32) -> [Krivka; 3] {
    let p0 = (pravy + 10.0, horny - 16.0);
    let p1 = (pravy - 160.0, horny + 24.0);
    let p2 = (pravy - 372.0, horny + 12.0);
    let b1 = bezier(p0, p1, p2, 0.34);
    let b2 = bezier(p0, p1, p2, 0.62);
    [
        (p0, p1, p2),
        (b1, (b1.0 - 40.0, b1.1 + 10.0), (b1.0 - 86.0, b1.1 + 18.0)),
        (b2, (b2.0 - 30.0, b2.1 - 12.0), (b2.0 - 66.0, b2.1 - 12.0)),
    ]
}

/// **H201: ozdoba Domova** podľa výzdoby témy `t` cez pravý horný roh obdĺžnika (panel Aplikácie): rozsah ako
/// [`vetvicka`] – x ∈ [`pravy` − 400, `pravy` + 14], y ∈ [`horny` − 40, `horny` + 58].
pub fn ozdoba_domova(k: &mut Kreslic, t: &Tema, pravy: f32, horny: f32) {
    let o = Ozdoby::pre(t);
    let [hl, b1, b2] = krivky_domova(pravy, horny);
    match t.vyzdoba {
        Vyzdoba::Ziadna => {}
        Vyzdoba::Vianoce => vetvicka(k, t, pravy, horny),
        Vyzdoba::Zima => {
            // zasnežená jedlička s cencúľmi
            haluzka_s_ihlicim(k, &o, b1.0, b1.1, b1.2, 3.0, 19.0, 0x5EED_0001);
            haluzka_s_ihlicim(k, &o, b2.0, b2.1, b2.2, 2.6, 17.0, 0x5EED_0002);
            haluzka_s_ihlicim(k, &o, hl.0, hl.1, hl.2, 5.0, 25.0, 0x5EED_0003);
            let mut n = Nahoda(0x5E0_2026);
            for (kr, od, po) in [(hl, 0.03, 0.97), (b1, 0.1, 0.9), (b2, 0.1, 0.9)] {
                let mut tt = od;
                while tt <= po {
                    let ((x, y), u) = bod_a_smer(kr.0, kr.1, kr.2, tt);
                    let (a, b) = (n.medzi(7.0, 11.0), n.medzi(3.0, 4.6));
                    k.mnohouholnik(&elipsa(x, y - 4.5, a, b, u), o.sneh);
                    tt += 0.07;
                }
            }
            for (tt, l) in [(0.16, 14.0), (0.4, 19.0), (0.63, 13.0), (0.86, 17.0)] {
                let ((x, y), _) = bod_a_smer(hl.0, hl.1, hl.2, tt);
                let lem = if t.tmava { 0xFFFFFF } else { zmiesaj(o.sneh, 0xFFFFFF, 90) };
                cencul(k, x, y + 2.0, l, 5.0, zmiesaj(o.sneh, o.modra, 50), lem);
            }
        }
        Vyzdoba::Jar => {
            // kvitnúca halúzka (čerešňa): holé halúzky, kvety, púčiky a mladé listy
            for (kr, hr) in [(b1, 2.4), (b2, 2.2), (hl, 4.2)] {
                haluzka(k, kr.0, kr.1, kr.2, hr, o.haluzka);
            }
            let lupene = zmiesaj(o.biela, o.ruzova, 80);
            for (kr, tt, strana) in
                [(hl, 0.2, -1.0f32), (hl, 0.5, 1.0), (hl, 0.8, -1.0), (b1, 0.7, 1.0), (b2, 0.8, -1.0)]
            {
                let ((x, y), u) = bod_a_smer(kr.0, kr.1, kr.2, tt);
                let (su, cu) = (u + strana * 1.1).sin_cos();
                k.mnohouholnik(&list(x + 8.0 * cu, y + 8.0 * su, 15.0, 7.0, u + strana * 1.1), o.zelena);
            }
            let kvety =
                [(hl, 0.08), (hl, 0.3), (hl, 0.47), (hl, 0.66), (hl, 0.9), (b1, 1.0), (b1, 0.45), (b2, 1.0)];
            for (i, (kr, tt)) in kvety.into_iter().enumerate() {
                let ((x, y), _) = bod_a_smer(kr.0, kr.1, kr.2, tt);
                let r = if i % 2 == 0 { 13.5 } else { 11.0 };
                let f = if i % 3 == 1 { o.ruzova } else { lupene };
                kvet(k, x, y - 3.0, r, 5, i as f32 * 0.7, f, o.zlta);
            }
            for (kr, tt) in [(hl, 0.2), (hl, 0.57), (hl, 0.78), (b2, 0.5)] {
                let ((x, y), u) = bod_a_smer(kr.0, kr.1, kr.2, tt);
                let v = u - std::f32::consts::FRAC_PI_2 - 0.4;
                let (su, cu) = v.sin_cos();
                k.mnohouholnik(&elipsa(x + 4.0 * cu, y + 4.0 * su, 5.0, 3.2, v), o.zelena);
                k.mnohouholnik(&elipsa(x + 8.0 * cu, y + 8.0 * su, 3.8, 2.6, v), o.ruzova);
            }
        }
        Vyzdoba::Leto => {
            // slnko s lúčmi, dve čajky a plachetnica na vlnke
            slnko(k, pravy - 40.0, horny + 2.0, 18.0, 16, o.zlta, o.oranzova);
            let cajky = if t.tmava { o.biela } else { zmiesaj(o.biela, 0x000000, 60) };
            cajka(k, pravy - 132.0, horny - 18.0, 22.0, cajky);
            cajka(k, pravy - 182.0, horny - 4.0, 16.0, cajky);
            let (bx, by) = (pravy - 290.0, horny + 14.0);
            k.mnohouholnik(
                &[(bx - 22.0, by), (bx + 22.0, by), (bx + 15.0, by + 9.0), (bx - 15.0, by + 9.0)],
                o.hneda,
            );
            k.ciara((bx, by), (bx, by - 36.0), 2.0, o.hneda);
            k.mnohouholnik(&[(bx + 2.0, by - 34.0), (bx + 2.0, by - 4.0), (bx + 22.0, by - 4.0)], o.biela);
            k.mnohouholnik(&[(bx - 2.0, by - 28.0), (bx - 2.0, by - 4.0), (bx - 16.0, by - 4.0)], o.cervena);
            let mut a = (bx - 48.0, by + 10.0);
            for i in 1..=24 {
                let x = bx - 48.0 + 4.0 * i as f32;
                let b = (x, by + 10.0 + 2.5 * (x / 9.0).sin());
                k.ciara(a, b, 2.2, o.modra);
                a = b;
            }
        }
        Vyzdoba::Jesen => {
            // halúzka s farebným lístím a dvoma žaluďmi
            for (kr, hr) in [(b1, 2.6), (b2, 2.4), (hl, 4.6)] {
                haluzka(k, kr.0, kr.1, kr.2, hr, o.haluzka);
            }
            zalud(k, &o, bezier(hl.0, hl.1, hl.2, 0.36).0, bezier(hl.0, hl.1, hl.2, 0.36).1 + 2.0, 18.0);
            zalud(k, &o, bezier(hl.0, hl.1, hl.2, 0.72).0, bezier(hl.0, hl.1, hl.2, 0.72).1 + 2.0, 16.0);
            let farby = [o.oranzova, o.cervena, o.zlta, o.hneda, o.oranzova, o.zlta, o.cervena];
            let listy = [
                (hl, 0.06, 1.0f32),
                (hl, 0.22, -1.0),
                (hl, 0.5, 1.0),
                (hl, 0.88, -1.0),
                (b1, 0.95, 1.0),
                (b2, 0.9, -1.0),
                (b1, 0.4, -1.0),
            ];
            for (i, (kr, tt, strana)) in listy.into_iter().enumerate() {
                let ((x, y), u) = bod_a_smer(kr.0, kr.1, kr.2, tt);
                let v = u + strana * 1.0;
                let (su, cu) = v.sin_cos();
                let (l, sirka) = if i % 2 == 0 { (36.0, 17.0) } else { (30.0, 14.0) };
                let (lx, ly) = (x + l * 0.45 * cu, y + l * 0.45 * su);
                k.mnohouholnik(&list(lx, ly, l, sirka, v), farby[i]);
                let rebro = zmiesaj(farby[i], 0x000000, 80);
                k.ciara((x, y), (lx + l * 0.4 * cu, ly + l * 0.4 * su), 1.2, rebro);
            }
        }
        Vyzdoba::Valentin => {
            // šnúra so štyrmi srdiečkami na niťkach
            haluzka(k, hl.0, hl.1, hl.2, 2.6, o.zlata);
            let farby = [o.cervena, o.ruzova, o.orchideova, o.cervena];
            for (i, (tt, nit, sz)) in
                [(0.14, 9.0, 29.0), (0.38, 11.0, 31.0), (0.62, 7.0, 28.0), (0.86, 9.0, 30.0)]
                    .into_iter()
                    .enumerate()
            {
                let (hx, hy) = bezier(hl.0, hl.1, hl.2, tt);
                k.ciara((hx, hy), (hx, hy + nit), 1.3, o.zlata);
                let cy = hy + nit + sz * 0.42;
                k.mnohouholnik(&srdce(hx, cy, sz, 0.0), zmiesaj(farby[i], 0x000000, 60));
                k.mnohouholnik(&srdce(hx, cy - 0.5, sz * 0.86, 0.0), farby[i]);
                k.mnohouholnik(
                    &elipsa(hx - sz * 0.22, cy - sz * 0.16, sz * 0.1, sz * 0.06, -0.6),
                    zmiesaj(farby[i], 0xFFFFFF, 150),
                );
            }
        }
        Vyzdoba::Mdz => {
            // tri karafiáty so stonkami a listami, mašľa vpravo
            let viaz = (pravy - 70.0, horny + 4.0);
            let hlavy =
                [(pravy - 330.0, horny + 8.0), (pravy - 268.0, horny - 16.0), (pravy - 212.0, horny + 24.0)];
            for (i, &(hx, hy)) in hlavy.iter().enumerate() {
                let p1 = ((hx + viaz.0) / 2.0, (hy + viaz.1) / 2.0 + 6.0);
                haluzka(k, viaz, p1, (hx + 16.0, hy), 3.0, o.ihlicie);
                let ((lx, ly), u) = bod_a_smer(viaz, p1, (hx + 16.0, hy), 0.55);
                let strana = if i % 2 == 0 { 1.0 } else { -1.0 };
                let (su, cu) = (u + strana * 0.5).sin_cos();
                k.mnohouholnik(&list(lx + 12.0 * cu, ly + 12.0 * su, 30.0, 5.0, u + strana * 0.5), o.ihlicie);
            }
            for (i, &(hx, hy)) in hlavy.iter().enumerate() {
                karafiat(k, hx, hy, 17.0, [o.cervena, o.ruzova, o.cervena][i], o.ihlicie);
            }
            k.ciara((viaz.0, viaz.1), (pravy + 6.0, horny - 12.0), 3.0, o.ihlicie);
            for strana in [-1.0f32, 1.0] {
                k.mnohouholnik(
                    &elipsa(viaz.0 + strana * 11.0, viaz.1 - 4.0, 11.0, 6.0, strana * 0.5),
                    o.orchideova,
                );
                k.mnohouholnik(
                    &[
                        (viaz.0, viaz.1),
                        (viaz.0 + strana * 8.0, viaz.1 + 24.0),
                        (viaz.0 + strana * 14.0, viaz.1 + 20.0),
                    ],
                    o.orchideova,
                );
            }
            k.kruh(viaz.0, viaz.1, 4.5, zmiesaj(o.orchideova, 0x000000, 60));
        }
        Vyzdoba::VelkaNoc => {
            // bahniatka (vŕbové prútiky) a tri kraslice na stužkách
            for (kr, hr) in [(b1, 2.0), (b2, 1.8), (hl, 3.4)] {
                haluzka(k, kr.0, kr.1, kr.2, hr, zmiesaj(o.haluzka, o.cervena, 40));
            }
            let siva = zmiesaj(o.biela, o.haluzka, 50);
            for (kr, kusov) in [(hl, 14), (b1, 4), (b2, 3)] {
                for i in 0..kusov {
                    let tt = (i as f32 + 0.6) / (kusov as f32 + 0.2);
                    let ((x, y), u) = bod_a_smer(kr.0, kr.1, kr.2, tt);
                    let strana = if i % 2 == 0 { 1.0 } else { -1.0 };
                    let v = u + strana * 0.55;
                    let (su, cu) = v.sin_cos();
                    bahniatko(k, x + 6.0 * cu, y + 6.0 * su, 12.0, v, siva);
                }
            }
            let kraslice = [
                (0.22, 10.0, o.cervena, o.zlta),
                (0.5, 12.0, o.modra, o.biela),
                (0.78, 6.0, o.zlta, o.cervena),
            ];
            for (i, (tt, nit, z, vz)) in kraslice.into_iter().enumerate() {
                let (hx, hy) = bezier(hl.0, hl.1, hl.2, tt);
                k.ciara((hx, hy), (hx, hy + nit), 1.4, o.ruzova);
                kraslica(k, hx, hy + nit + 14.5, 22.0, 29.0, z, vz, i as u32);
            }
        }
    }
}

/// Farba častice šetriča podľa výzdoby (pred stlmením jasom).
fn farba_setrica(v: Vyzdoba, i: usize) -> Farba {
    match v {
        Vyzdoba::Jar => [0xF2C4D8, 0xF4ECF2, 0xF5D97A][i % 3],
        Vyzdoba::Leto => [0xF5D27A, 0xF5B070][i % 2],
        Vyzdoba::Jesen => [0xE89A50, 0xD8604A, 0xE8C060, 0xB88050][i % 4],
        Vyzdoba::Valentin => [0xF08AB0, 0xE85A6A][i % 2],
        Vyzdoba::Mdz => [0xF07A8A, 0xF2A8C4, 0xF5D27A][i % 3],
        Vyzdoba::VelkaNoc => [0xE8D890, 0xA8C8F0, 0xF0A8B8, 0xB8E0A0][i % 4],
        Vyzdoba::Ziadna | Vyzdoba::Zima | Vyzdoba::Vianoce => 0xC8D4E6,
    }
}

/// **H201: častice šetriča** podľa výzdoby `v` na čiernom plátne `k`: zima a Vianoce sneh ([`sneh_setrica`]),
/// jar lupene a kvietky, leto svetlušky, jeseň lístie, Valentín srdiečka, MDŽ kvety, Veľká noc vajíčka a kvietky –
/// tlmené (tmavšie ako text šetriča), mimo obdĺžnikov `vynechat`; poloha ako vločky ([`vlocky_setrica`]).
pub fn castice_setrica(k: &mut Kreslic, v: Vyzdoba, minuta: i64, vynechat: &[(f32, f32, f32, f32)]) {
    if v == Vyzdoba::Ziadna {
        return;
    }
    if v.zimna() {
        return sneh_setrica(k, minuta, vynechat);
    }
    let m = k.mierka;
    let (w, h) = (k.p.sirka as f32 / m, k.p.vyska as f32 / m);
    for (i, (d, x, y, s, jas)) in vlocky_setrica(w, h, minuta).into_iter().enumerate() {
        // lupene, lístky a srdiečka väčšie ako vločky (inak by boli len bodky)
        let s = (s * 1.6).max(10.0);
        let r = s / 2.0 + 3.0;
        if vynechat
            .iter()
            .any(|&(vx, vy, vw, vh)| x + r > vx && x - r < vx + vw && y + r > vy && y - r < vy + vh)
        {
            continue;
        }
        let f = zmiesaj(0x000000, farba_setrica(v, i), (45.0 + 65.0 * jas).round() as u8);
        let rot = (i as f32 * 1.7 + minuta as f32 * 0.21).rem_euclid(std::f32::consts::TAU);
        let c = trieda(d);
        match v {
            Vyzdoba::Jar | Vyzdoba::Mdz => {
                if c == 0 {
                    k.mnohouholnik(&elipsa(x, y, s * 0.5, s * 0.3, rot), f);
                } else {
                    kvet(k, x, y, s / 2.0, 5, rot, f, zmiesaj(f, 0xF5D97A, 90));
                }
            }
            Vyzdoba::Leto => {
                // svetluška: tlmená žiara a jasnejšie jadro
                k.kruh(x, y, s * 0.45, zmiesaj(0x000000, f, 110));
                k.kruh(x, y, (s * 0.16).max(1.5), f);
            }
            Vyzdoba::Jesen => k.mnohouholnik(&list(x, y, s, s * 0.5, rot), f),
            Vyzdoba::Valentin => k.mnohouholnik(&srdce(x, y, s, (rot - 3.1).sin() * 0.4), f),
            Vyzdoba::VelkaNoc => {
                if c == 2 {
                    k.mnohouholnik(&vajce(x, y, s * 0.72, s), f);
                } else {
                    kvet(k, x, y, s / 2.0, 5, rot, f, zmiesaj(f, 0xF5D97A, 90));
                }
            }
            Vyzdoba::Ziadna | Vyzdoba::Zima | Vyzdoba::Vianoce => {}
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::tema::{TEMY, Vyzdoba, s_vyzdobou, vsetky_s_vyzdobou};

    #[test]
    fn farby_ozdob_maju_kontrast() {
        for t in TEMY.iter().copied().chain(vsetky_s_vyzdobou()) {
            let o = Ozdoby::pre(t);
            let p = pozadie_ozdob(t);
            for (meno, f) in [
                ("ihličie", o.ihlicie),
                ("červená", o.cervena),
                ("zlatá", o.zlata),
                ("orchideová", o.orchideova),
                ("ružová", o.ruzova),
                ("biela", o.biela),
                ("žltá", o.zlta),
                ("oranžová", o.oranzova),
                ("hnedá", o.hneda),
                ("modrá", o.modra),
                ("tyrkysová", o.tyrkysova),
                ("zelená", o.zelena),
            ] {
                assert!(pomer(f, p) >= KONTRAST_OZDOBY, "{} {meno} #{f:06X}: {:.2}", t.meno, pomer(f, p));
                assert_ne!(f, t.akcent, "{} {meno}", t.meno);
                for v in Vyzdoba::S_OZDOBAMI {
                    assert_ne!(f, s_vyzdobou(t, v).zameranie, "{} {meno} {v:?}", t.meno);
                }
            }
        }
    }

    #[test]
    fn rozmiestnenie_je_pevne_a_v_pasoch() {
        let (w, h) = (1920.0, 1080.0);
        // H208: bez orezania televízora, s orezaním ako do H208 (EDID „vždy“) a s kalibrovaným orezaním
        for (okraje, pasy) in [
            (OkrajeTv::ZIADNE, (16.0, 16.0, 1056.0)),
            (OkrajeTv::standardne(w), (52.0, 32.0, 1040.0)),
            (OkrajeTv { x: 48, y: 28 }, (64.0, 44.0, 1028.0)),
        ] {
            let a = vlocky_ramu(w, h, okraje);
            assert_eq!(a, vlocky_ramu(w, h, okraje));
            assert!(a.len() > 30, "vločiek {} pri {okraje:?}", a.len());
            let p = PasyRamu::pre(w, h, okraje);
            assert_eq!((p.vlavo, p.hore, p.dole), pasy);
            let (ox, oy) = (okraje.x as f32, okraje.y as f32);
            for (_, x, y, s, _) in &a {
                let r = s / 2.0 + 1.0;
                let v_pase = x + r <= p.vlavo || x - r >= p.vpravo || y + r <= p.hore;
                assert!(
                    v_pase && *x - r >= ox && *x + r <= w - ox && *y - r >= oy && *y + r <= p.dole,
                    "({x}, {y}) {s} pri {okraje:?}"
                );
            }
            for x in 0..1920 {
                assert!(h - oy - vyska_zaveja(x as f32) >= p.dole, "závej v {x} pri {okraje:?}");
            }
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

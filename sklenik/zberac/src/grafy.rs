//! Karta **Grafy** okna zberača – údaje z meraní krabičiek a ich kreslenie vlastným kódom do bitmapy kresličom
//! ORCHIDEE (`orchidea_vzhlad::Kreslic`: vyhladené čiary, písmo STONKA – rovnaký štýl ako obrazovka TV).
//!
//! Štyri grafy (každý zvlášť alebo všetky štyri naraz):
//! 1. **teplota posledného dokončeného merania** – krivka každej krabičky (minúty, °C) s čiarami cieľa 60 °C
//!    a stropu 70 °C (chladný systém),
//! 2. **najvyššia teplota v čase** – bod za každé dokončené meranie posledných 14 dní, čiara za krabičku,
//! 3. **výkon HEVC 1080p (4 vlákna)** podľa verzie – čiara za krabičku, na osi x popis verzie
//!    (`prehlad::popis_verzie`),
//! 4. **aktivita** – meraní za deň (stĺpce po krabičkách) a potvrdené aktualizácie (značka ◆).
//!
//! Farba čiary = farba zariadenia (`farby`), text grafu nosí farby textu; legenda „NN Názov“ je pri každom grafe
//! s dvoma a viac radmi, do štyroch radov aj s číslom pri konci čiary. Bez údajov: „zatiaľ bez údajov“.
//! Čistá logika (skúšky na Linuxe); okno len skopíruje hotový obraz na obrazovku.

#![cfg_attr(not(windows), allow(dead_code))]

use crate::farby::{CIEL_C, Paleta, STROP_C};
use crate::prehlad::{Den, RozborZaznamu, popis_verzie, poradie};
use crate::sklad::Cas;
use orchidea_pismo::{Farba, Platno};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{NADPIS, POPIS, Rez};

/// Dni grafov „v čase“ (dnes a 13 dní pred ním).
pub const DNI: usize = 14;
/// Najviac verzií na osi grafu výkonu.
pub const NAJVIAC_VERZII: usize = 12;
/// Krytie pásma 60–70 °C a nad 70 °C v grafe teploty.
pub const PASMO_CIEL: u8 = 0x0E;
pub const PASMO_STROP: u8 = 0x16;

/// Ktorý graf ukázať.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    Teplota,
    Najvyssia,
    Hevc,
    Aktivita,
    Vsetky,
}

/// Prepínače karty Grafy (poradie tlačidiel).
pub const DRUHY: [(Druh, &str); 5] = [
    (Druh::Teplota, "Teplota merania"),
    (Druh::Najvyssia, "Najvyššia teplota"),
    (Druh::Hevc, "Výkon HEVC 1080p"),
    (Druh::Aktivita, "Aktivita"),
    (Druh::Vsetky, "Všetky štyri"),
];

/// Jeden rad (čiara) – krabička.
#[derive(Debug, Clone, PartialEq)]
pub struct Rad {
    pub cislo: u32,
    /// „NN Názov“
    pub meno: String,
    pub body: Vec<(f64, f64)>,
}

/// Údaje všetkých grafov.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Udaje {
    /// x = minúty od začiatku merania, y = °C
    pub krivky: Vec<Rad>,
    /// x = dni od začiatku obdobia (0–14, zlomok = čas dňa), y = °C
    pub najvyssie: Vec<Rad>,
    /// popisy verzií na osi x grafu výkonu (najstaršia vľavo)
    pub verzie: Vec<String>,
    /// x = index verzie, y = obr./s
    pub hevc: Vec<Rad>,
    /// dni obdobia (posledný = dnes)
    pub dni: Vec<Den>,
    /// x = index dňa, y = počet meraní
    pub merania: Vec<Rad>,
    /// potvrdené aktualizácie za deň
    pub aktualizacie: Vec<u32>,
}

/// Meranie zariadenia, ako ho vidia grafy.
#[derive(Debug, Clone, PartialEq)]
pub struct MeranieGrafu {
    pub zaciatok: Cas,
    pub verzia: String,
    pub hotove: bool,
    /// rozbor hlavného záznamu (len dokončené meranie so záznamom)
    pub rozbor: Option<RozborZaznamu>,
}

/// Krabička s meraniami (najstaršie prvé).
#[derive(Debug, Clone, PartialEq)]
pub struct ZariadenieGrafu {
    pub cislo: u32,
    pub meno: String,
    pub merania: Vec<MeranieGrafu>,
}

fn cislo_dna(d: Den) -> i64 {
    crate::dni_od_1970(d.0, d.1, d.2)
}

fn den_z_cisla(n: i64) -> Den {
    let c = crate::z_unix((n.max(0) * 86_400) as u64);
    (c.0, c.1, c.2)
}

/// Údaje grafov z meraní krabičiek, dnešného dňa a časov potvrdených aktualizácií.
pub fn zostav(zariadenia: &[ZariadenieGrafu], dnes: Den, potvrdene: &[Cas]) -> Udaje {
    let zaciatok = cislo_dna(dnes) - (DNI as i64 - 1);
    let mut u = Udaje {
        dni: (0..DNI as i64).map(|i| den_z_cisla(zaciatok + i)).collect(),
        aktualizacie: vec![0; DNI],
        ..Udaje::default()
    };
    // deň v období (index) a poloha v dňoch
    let v_obdobi = |c: Cas| {
        let d = crate::dni_od_1970(c.0, c.1, c.2) - zaciatok;
        (0..DNI as i64).contains(&d).then(|| (d as usize, (poradie(c) - zaciatok * 86_400) as f64 / 86_400.0))
    };
    for c in potvrdene {
        if let Some((i, _)) = v_obdobi(*c) {
            u.aktualizacie[i] += 1;
        }
    }
    let mut hevc: Vec<(i64, String, u32, f64)> = Vec::new();
    for z in zariadenia {
        let hotove: Vec<&MeranieGrafu> = z.merania.iter().filter(|m| m.hotove).collect();
        let rad = |body: Vec<(f64, f64)>| Rad { cislo: z.cislo, meno: z.meno.clone(), body };
        // 1: krivka posledného dokončeného merania so záznamom
        if let Some(r) = hotove.iter().rev().find_map(|m| m.rozbor.as_ref()).filter(|r| !r.krivka.is_empty())
        {
            u.krivky.push(rad(r.krivka.iter().map(|&(s, c)| (f64::from(s) / 60.0, c)).collect()));
        }
        // 2: najvyššia teplota každého dokončeného merania v období
        let body: Vec<(f64, f64)> = hotove
            .iter()
            .filter_map(|m| Some((v_obdobi(m.zaciatok)?.1, m.rozbor.as_ref()?.najvyssia?)))
            .collect();
        if !body.is_empty() {
            u.najvyssie.push(rad(body));
        }
        // 3: výkon podľa verzie
        for m in &hotove {
            if let Some(v) = m.rozbor.as_ref().and_then(|r| r.hevc_1080) {
                hevc.push((poradie(m.zaciatok), m.verzia.clone(), z.cislo, v));
            }
        }
        // 4: merania za deň (aj nedokončené)
        let mut pocty = [0u32; DNI];
        for m in &z.merania {
            if let Some((i, _)) = v_obdobi(m.zaciatok) {
                pocty[i] += 1;
            }
        }
        if pocty.iter().any(|&n| n > 0) {
            u.merania.push(rad(pocty.iter().enumerate().map(|(i, &n)| (i as f64, f64::from(n))).collect()));
        }
    }
    // verzie podľa prvého merania, posledných NAJVIAC_VERZII
    hevc.sort_by_key(|x| x.0);
    let mut verzie: Vec<String> = Vec::new();
    for (_, v, _, _) in &hevc {
        if !verzie.contains(v) {
            verzie.push(v.clone());
        }
    }
    let verzie: Vec<String> = verzie.split_off(verzie.len().saturating_sub(NAJVIAC_VERZII));
    for z in zariadenia {
        let body: Vec<(f64, f64)> = verzie
            .iter()
            .enumerate()
            .filter_map(|(i, v)| {
                // posledné meranie tej verzie
                hevc.iter().rev().find(|x| x.2 == z.cislo && &x.1 == v).map(|x| (i as f64, x.3))
            })
            .collect();
        if !body.is_empty() {
            u.hevc.push(Rad { cislo: z.cislo, meno: z.meno.clone(), body });
        }
    }
    u.verzie = verzie.iter().map(|v| popis_verzie(v)).collect();
    u
}

/// Má graf čo ukázať?
pub fn ma_udaje(druh: Druh, u: &Udaje) -> bool {
    match druh {
        Druh::Teplota => !u.krivky.is_empty(),
        Druh::Najvyssia => !u.najvyssie.is_empty(),
        Druh::Hevc => !u.hevc.is_empty(),
        Druh::Aktivita => !u.merania.is_empty() || u.aktualizacie.iter().any(|&n| n > 0),
        Druh::Vsetky => {
            [Druh::Teplota, Druh::Najvyssia, Druh::Hevc, Druh::Aktivita].iter().any(|&d| ma_udaje(d, u))
        }
    }
}

// ---------------------------------------------------------------- osi

/// Pekná mierka osi: (od, do, krok) s krokom 1, 2, 2,5 alebo 5 × 10ⁿ a najviac asi `dielikov` dielikmi.
pub fn mierka_osi(lo: f64, hi: f64, dielikov: usize) -> (f64, f64, f64) {
    let (lo, hi) = if hi > lo { (lo, hi) } else { (lo - 1.0, lo + 1.0) };
    let hruby = (hi - lo) / dielikov.max(1) as f64;
    let rad = 10f64.powf(hruby.log10().floor());
    let krok = [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|k| k * rad)
        .find(|&k| k >= hruby * (1.0 - 1e-9))
        .unwrap_or(10.0 * rad);
    ((lo / krok + 1e-9).floor() * krok, (hi / krok - 1e-9).ceil() * krok, krok)
}

/// Hodnoty dielikov osi.
pub fn dieliky(od: f64, po: f64, krok: f64) -> Vec<f64> {
    let n = ((po - od) / krok + 1e-6).floor() as usize;
    (0..=n).map(|i| od + krok * i as f64).collect()
}

/// Číslo dielika: „40“, „2,5“.
pub fn popis_cisla(v: f64, krok: f64) -> String {
    if krok.fract().abs() < 1e-9 && v.fract().abs() < 1e-9 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}").replace('.', ",")
    }
}

/// Rozsah teploty v grafe: vždy s cieľom 60 °C aj stropom 70 °C (bezpečnostná rezerva je vidieť).
pub fn rozsah_teploty(rady: &[Rad]) -> (f64, f64, f64) {
    let y = rady.iter().flat_map(|r| r.body.iter().map(|b| b.1));
    let (lo, hi) = y.fold((CIEL_C, STROP_C), |(a, b), v| (a.min(v), b.max(v)));
    mierka_osi(lo - 3.0, hi + 2.0, 6)
}

// ---------------------------------------------------------------- kreslenie

/// Okraj panelu grafu (body).
const OKRAJ: f32 = 16.0;

/// Obdĺžnik v bodoch.
#[derive(Debug, Clone, Copy)]
struct Obd {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

/// Nakreslí graf do obrazu `w × h` bodov v mierke `mierka` (100 % = 1).
pub fn kresli(druh: Druh, u: &Udaje, p: &Paleta, w: f32, h: f32, mierka: f32) -> Platno {
    kreslic(druh, u, p, w, h, mierka).p
}

/// Ako [`kresli`], vráti celý kreslič (skúšky merajú kontrast nakresleného textu).
pub fn kreslic(druh: Druh, u: &Udaje, p: &Paleta, w: f32, h: f32, mierka: f32) -> Kreslic {
    let mut k = Kreslic::novy(w.max(1.0), h.max(1.0), mierka, p.zoznam);
    match druh {
        Druh::Vsetky => {
            let (w2, h2) = (w / 2.0, h / 2.0);
            for (i, d) in [Druh::Teplota, Druh::Najvyssia, Druh::Hevc, Druh::Aktivita].into_iter().enumerate()
            {
                let o = Obd { x: (i % 2) as f32 * w2, y: (i / 2) as f32 * h2, w: w2, h: h2 };
                panel(&mut k, d, u, p, o);
            }
            k.obdlznik(w2 - 0.5, OKRAJ, 1.0, h - 2.0 * OKRAJ, 0.0, p.okraj);
            k.obdlznik(OKRAJ, h2 - 0.5, w - 2.0 * OKRAJ, 1.0, 0.0, p.okraj);
        }
        d => panel(&mut k, d, u, p, Obd { x: 0.0, y: 0.0, w, h }),
    }
    k
}

fn nadpis(druh: Druh) -> &'static str {
    match druh {
        Druh::Teplota => "Teplota posledného dokončeného merania (°C)",
        Druh::Najvyssia => "Najvyššia teplota merania – posledných 14 dní (°C)",
        Druh::Hevc => "Výkon HEVC 1080p, 4 vlákna (obr./s) podľa verzie",
        Druh::Aktivita => "Aktivita – meraní za deň (14 dní)",
        Druh::Vsetky => "",
    }
}

fn rady(druh: Druh, u: &Udaje) -> &[Rad] {
    match druh {
        Druh::Teplota => &u.krivky,
        Druh::Najvyssia => &u.najvyssie,
        Druh::Hevc => &u.hevc,
        Druh::Aktivita => &u.merania,
        Druh::Vsetky => &[],
    }
}

/// Text skrátený na šírku `max` (bodov) s „…“.
fn skrat(k: &Kreslic, t: &str, rez: Rez, max: f32) -> String {
    if k.sirka(t, rez) <= max {
        return t.into();
    }
    let mut z: Vec<char> = t.chars().collect();
    while !z.is_empty() && k.sirka(&(z.iter().collect::<String>() + "…"), rez) > max {
        z.pop();
    }
    z.iter().collect::<String>() + "…"
}

/// Legenda (štvorček farby zariadenia + „NN Názov“), zalomená na šírku; vráti spodok legendy.
fn legenda(k: &mut Kreslic, polozky: &[(Option<u32>, String)], p: &Paleta, o: Obd, y: f32) -> f32 {
    let (mut x, mut zakladna) = (o.x + OKRAJ, y + POPIS.velkost);
    for (cislo, meno) in polozky {
        let t = skrat(k, meno, POPIS, o.w - 2.0 * OKRAJ - 16.0);
        let sirka = 14.0 + k.sirka(&t, POPIS) + 16.0;
        if x > o.x + OKRAJ && x + sirka > o.x + o.w - OKRAJ {
            x = o.x + OKRAJ;
            zakladna += POPIS.velkost + 9.0;
        }
        match cislo {
            Some(c) => k.obdlznik(x, zakladna - 10.0, 10.0, 10.0, 2.0, p.zariadenie(*c)),
            None => kosostvorec(k, x + 5.0, zakladna - 5.0, 5.5, p.uspech),
        }
        k.text(&t, x + 14.0, zakladna, POPIS, p.text_druhy);
        x += sirka;
    }
    zakladna + 4.0
}

fn kosostvorec(k: &mut Kreslic, cx: f32, cy: f32, r: f32, f: Farba) {
    k.mnohouholnik(&[(cx, cy - r), (cx + r, cy), (cx, cy + r), (cx - r, cy)], f);
}

/// Prerušovaná vodorovná čiara.
fn prerusovana(k: &mut Kreslic, x0: f32, x1: f32, y: f32, f: Farba) {
    let mut x = x0;
    while x < x1 {
        k.obdlznik(x, y - 0.75, (6.0f32).min(x1 - x), 1.5, 0.0, f);
        x += 10.0;
    }
}

/// Jeden graf v obdĺžniku `o`.
fn panel(k: &mut Kreslic, druh: Druh, u: &Udaje, p: &Paleta, o: Obd) {
    let mut y = o.y + OKRAJ + NADPIS.velkost;
    let nad = skrat(k, nadpis(druh), NADPIS, o.w - 2.0 * OKRAJ);
    k.text(&nad, o.x + OKRAJ, y, NADPIS, p.text);
    y += 10.0;
    let rady = rady(druh, u);
    let mut polozky: Vec<(Option<u32>, String)> =
        rady.iter().map(|r| (Some(r.cislo), r.meno.clone())).collect();
    if druh == Druh::Aktivita && u.aktualizacie.iter().any(|&n| n > 0) {
        polozky.push((None, "potvrdená aktualizácia".into()));
    }
    if polozky.len() >= 2 || druh == Druh::Aktivita && !polozky.is_empty() {
        y = legenda(k, &polozky, p, o, y);
    } else if let Some((_, meno)) = polozky.first() {
        // jeden rad: meno pod nadpisom (bez legendy)
        y += POPIS.velkost;
        k.text(meno, o.x + OKRAJ, y, POPIS, p.text_druhy);
        y += 4.0;
    }
    let spodok = o.y + o.h - OKRAJ - POPIS.velkost - 8.0;
    let plocha = Obd { x: o.x + OKRAJ, y: y + 12.0, w: o.w - 2.0 * OKRAJ, h: spodok - y - 12.0 };
    if plocha.h < 30.0 || plocha.w < 60.0 {
        return;
    }
    if !ma_udaje(druh, u) {
        let t = "zatiaľ bez údajov";
        k.text_v_strede(t, plocha.x, plocha.w, plocha.y + plocha.h / 2.0, Rez { ..NADPIS }, p.text_druhy);
        return;
    }
    match druh {
        Druh::Teplota => {
            let (od, po, krok) = rozsah_teploty(rady);
            let max_x = rady.iter().flat_map(|r| r.body.iter().map(|b| b.0)).fold(1.0, f64::max);
            let (_, x_po, x_krok) = mierka_osi(0.0, max_x, 8);
            let x_dieliky: Vec<(f64, String)> = dieliky(0.0, x_po, x_krok)
                .into_iter()
                .map(|v| (v, format!("{} min", popis_cisla(v, x_krok))))
                .collect();
            let g = os(k, p, plocha, (od, po, krok), (0.0, x_po), &x_dieliky, pravy_okraj(rady));
            pasma_teploty(k, p, &g, (od, po));
            ciary(k, p, &g, rady);
            popisy_hranic(k, p, &g, (od, po));
        }
        Druh::Najvyssia => {
            let (od, po, krok) = rozsah_teploty(rady);
            let g = os(k, p, plocha, (od, po, krok), (0.0, DNI as f64), &popisy_dni(u), pravy_okraj(rady));
            pasma_teploty(k, p, &g, (od, po));
            ciary(k, p, &g, rady);
            popisy_hranic(k, p, &g, (od, po));
        }
        Druh::Hevc => {
            let max = rady.iter().flat_map(|r| r.body.iter().map(|b| b.1)).fold(1.0, f64::max);
            let (_, po, krok) = mierka_osi(0.0, max * 1.1, 5);
            let n = u.verzie.len().max(1);
            let popisy: Vec<(f64, String)> =
                u.verzie.iter().enumerate().map(|(i, v)| (i as f64 + 0.5, v.clone())).collect();
            let g = os(k, p, plocha, (0.0, po, krok), (0.0, n as f64), &popisy, pravy_okraj(rady));
            let posunute: Vec<Rad> = rady
                .iter()
                .map(|r| Rad { body: r.body.iter().map(|b| (b.0 + 0.5, b.1)).collect(), ..r.clone() })
                .collect();
            ciary(k, p, &g, &posunute);
        }
        Druh::Aktivita => {
            let spolu: Vec<f64> =
                (0..DNI).map(|i| rady.iter().map(|r| r.body.get(i).map_or(0.0, |b| b.1)).sum()).collect();
            let max = spolu.iter().copied().fold(1.0, f64::max);
            let (_, po, krok) = mierka_osi(0.0, max * 1.3 + 0.5, 5);
            let krok = krok.max(1.0);
            let po = (po / krok).ceil() * krok;
            let g = os(k, p, plocha, (0.0, po, krok), (0.0, DNI as f64), &popisy_dni(u), 4.0);
            stlpce(k, p, &g, rady, &spolu, &u.aktualizacie);
        }
        Druh::Vsetky => {}
    }
}

/// Mriežka grafu – prevod hodnôt na body.
struct Mriezka {
    o: Obd,
    y: (f64, f64),
    x: (f64, f64),
}

impl Mriezka {
    fn bod(&self, x: f64, y: f64) -> (f32, f32) {
        let fx = ((x - self.x.0) / (self.x.1 - self.x.0).max(1e-9)) as f32;
        let fy = ((y - self.y.0) / (self.y.1 - self.y.0).max(1e-9)) as f32;
        (self.o.x + fx * self.o.w, self.o.y + self.o.h - fy * self.o.h)
    }
}

fn popisy_dni(u: &Udaje) -> Vec<(f64, String)> {
    u.dni.iter().enumerate().map(|(i, d)| (i as f64 + 0.5, format!("{}. {}.", d.2, d.1))).collect()
}

/// Osi: vodorovná mriežka s číslami vľavo, popisy osi x pod grafom (preriedené, aby sa neprekrývali).
#[allow(clippy::too_many_arguments)]
fn os(
    k: &mut Kreslic,
    p: &Paleta,
    plocha: Obd,
    y: (f64, f64, f64),
    x: (f64, f64),
    popisy_x: &[(f64, String)],
    pravy: f32,
) -> Mriezka {
    let y_dieliky = dieliky(y.0, y.1, y.2);
    let texty: Vec<String> = y_dieliky.iter().map(|&v| popis_cisla(v, y.2)).collect();
    let lavy = texty.iter().map(|t| k.sirka_cisel(t, POPIS)).fold(0.0, f32::max) + 8.0;
    let o = Obd { x: plocha.x + lavy, y: plocha.y, w: plocha.w - lavy - pravy.max(4.0), h: plocha.h };
    let g = Mriezka { o, y: (y.0, y.1), x };
    for (v, t) in y_dieliky.iter().zip(&texty) {
        let (_, py) = g.bod(x.0, *v);
        let f = if (v - y.0).abs() < 1e-9 { p.okraj_silny } else { p.okraj };
        k.obdlznik(o.x, py - 0.5, o.w, 1.0, 0.0, f);
        k.cisla_vpravo(t, o.x - 6.0, py + POPIS.velkost / 2.0, POPIS, p.text_druhy);
    }
    let sirka = popisy_x.iter().map(|(_, t)| k.sirka(t, POPIS)).fold(0.0, f32::max) + 10.0;
    let rozostup = if popisy_x.len() > 1 {
        (g.bod(popisy_x[1].0, 0.0).0 - g.bod(popisy_x[0].0, 0.0).0).abs().max(1.0)
    } else {
        o.w
    };
    let krok = (sirka / rozostup).ceil().max(1.0) as usize;
    let n = popisy_x.len();
    // sprava doľava: posledný popis (dnes, najnovšia verzia) ostane vždy, prekrytý sa vynechá
    let mut volne_do = f32::MAX;
    for (i, (v, t)) in popisy_x.iter().enumerate().rev() {
        if !(n - 1 - i).is_multiple_of(krok) {
            continue;
        }
        let (px, _) = g.bod(*v, y.0);
        let w = k.sirka(t, POPIS);
        let x0 = (px - w / 2.0).clamp(plocha.x, (plocha.x + plocha.w - w).max(plocha.x));
        if x0 + w + 6.0 > volne_do {
            continue;
        }
        volne_do = x0;
        k.text(t, x0, o.y + o.h + 8.0 + POPIS.velkost, POPIS, p.text_druhy);
    }
    g
}

/// Pásma 60–70 °C a od 70 °C, prerušované čiary cieľa a stropu s popisom.
fn pasma_teploty(k: &mut Kreslic, p: &Paleta, g: &Mriezka, (od, po): (f64, f64)) {
    let (x0, x1) = (g.o.x, g.o.x + g.o.w);
    let y = |c: f64| g.bod(g.x.0, c.clamp(od, po)).1;
    let (y60, y70, hore) = (y(CIEL_C), y(STROP_C), y(po));
    k.obdlznik_a(x0, y70, g.o.w, y60 - y70, 0.0, p.oranzova, f32::from(PASMO_CIEL));
    k.obdlznik_a(x0, hore, g.o.w, y70 - hore, 0.0, p.chyba, f32::from(PASMO_STROP));
    prerusovana(k, x0, x1, y60, p.oranzova);
    prerusovana(k, x0, x1, y70, p.chyba);
}

/// Popisy cieľa a stropu na vlastnom podklade (nad čiarami radov – text ostane čitateľný).
fn popisy_hranic(k: &mut Kreslic, p: &Paleta, g: &Mriezka, (od, po): (f64, f64)) {
    let x1 = g.o.x + g.o.w;
    for (c, t) in [(CIEL_C, "cieľ 60 °C"), (STROP_C, "strop 70 °C")] {
        let y = g.bod(g.x.0, c.clamp(od, po)).1;
        let w = k.sirka(t, POPIS);
        k.obdlznik(x1 - w - 10.0, y - 6.0 - POPIS.velkost - 3.0, w + 8.0, POPIS.velkost + 6.0, 3.0, p.zoznam);
        k.text(t, x1 - w - 6.0, y - 6.0, POPIS, p.text_druhy);
    }
}

/// Pravý okraj grafu: miesto na čísla krabičiek pri konci čiar (do 4 radov).
fn pravy_okraj(rady: &[Rad]) -> f32 {
    if rady.len() <= 4 { 26.0 } else { 4.0 }
}

/// Čiary radov (2 body) so značkami bodov (ak ich nie je priveľa) a číslom krabičky pri konci (do 4 radov).
fn ciary(k: &mut Kreslic, p: &Paleta, g: &Mriezka, rady: &[Rad]) {
    let mut konce: Vec<(f32, f32, String)> = Vec::new();
    for r in rady {
        let f = p.zariadenie(r.cislo);
        let body: Vec<(f32, f32)> = r.body.iter().map(|&(x, y)| g.bod(x, y)).collect();
        for w in body.windows(2) {
            k.ciara(w[0], w[1], 2.0, f);
        }
        if body.len() <= 24 {
            for &(x, y) in &body {
                k.kruh(x, y, 4.2, p.zoznam);
                k.kruh(x, y, 3.0, f);
            }
        }
        if let Some(&(x, y)) = body.last() {
            konce.push((x, y, format!("{:02}", r.cislo)));
        }
    }
    if rady.len() > 4 {
        return;
    }
    // čísla pri konci čiar v pravom okraji – zhora nadol, aspoň 13 bodov od seba
    konce.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut posledna = f32::MIN;
    for (_, y, t) in konce {
        let zakladna = (y + POPIS.velkost / 2.0).max(posledna + 13.0);
        posledna = zakladna;
        k.text(&t, g.o.x + g.o.w + 8.0, zakladna, POPIS, p.text_druhy);
    }
}

/// Stĺpce aktivity: úseky po krabičkách s medzerou, súčet nad stĺpcom, ◆ potvrdené aktualizácie.
fn stlpce(k: &mut Kreslic, p: &Paleta, g: &Mriezka, rady: &[Rad], spolu: &[f64], aktualizacie: &[u32]) {
    let slot = g.o.w / DNI as f32;
    let sirka = (slot * 0.62).max(2.0);
    for (i, &suma) in spolu.iter().enumerate().take(DNI) {
        let stred = g.o.x + slot * (i as f32 + 0.5);
        let mut dole = 0.0;
        for r in rady {
            let n = r.body.get(i).map_or(0.0, |b| b.1);
            if n <= 0.0 {
                continue;
            }
            let (_, y0) = g.bod(0.0, dole);
            let (_, y1) = g.bod(0.0, dole + n);
            k.obdlznik(stred - sirka / 2.0, y1, sirka, (y0 - y1 - 1.5).max(1.0), 2.0, p.zariadenie(r.cislo));
            dole += n;
        }
        let (_, vrch) = g.bod(0.0, suma);
        let mut y = vrch - 5.0;
        if suma > 0.0 {
            k.text_v_strede(&format!("{suma}"), stred - slot / 2.0, slot, y, POPIS, p.text_druhy);
            y -= POPIS.velkost + 6.0;
        }
        if let Some(&n) = aktualizacie.get(i).filter(|&&n| n > 0) {
            kosostvorec(k, stred, y - 5.0, 5.5, p.uspech);
            if n > 1 {
                k.text(&n.to_string(), stred + 8.0, y, POPIS, p.text_druhy);
            }
        }
    }
}

// ---------------------------------------------------------------- karta Server zberača

/// Body dohľadu servera za 24 h: (hodiny pred teraz – záporné, vyťaženie %, teplota °C, sieť kB za minútu).
pub type BodServera = (f64, f64, Option<f64>, f64);

/// Graf servera za 24 h: tri panely pod sebou so spoločnou osou času (vyťaženie procesora, teplota s cieľom
/// a stropom, sieť) – každý so svojou jedinou osou y; dlhšia medzera v údajoch (> 5 min) čiaru preruší.
pub fn kresli_server(body: &[BodServera], p: &Paleta, w: f32, h: f32, mierka: f32) -> Platno {
    kreslic_server(body, p, w, h, mierka).p
}

/// Ako [`kresli_server`], vráti celý kreslič (skúšky).
pub fn kreslic_server(body: &[BodServera], p: &Paleta, w: f32, h: f32, mierka: f32) -> Kreslic {
    let mut k = Kreslic::novy(w.max(1.0), h.max(1.0), mierka, p.zoznam);
    let tretina = h / 3.0;
    let popisy: Vec<(f64, String)> = (0..=4)
        .map(|i| {
            let x = -24.0 + 6.0 * f64::from(i);
            (x, if i == 4 { "teraz".to_string() } else { format!("pred {} h", -x) })
        })
        .collect();
    let rady: [(&str, Vec<(f64, f64)>); 3] = [
        ("Vyťaženie procesora servera (% celého procesora, 24 h)", body.iter().map(|b| (b.0, b.1)).collect()),
        ("Teplota servera (°C, 24 h)", body.iter().filter_map(|b| Some((b.0, b.2?))).collect()),
        ("Sieť servera (kB za minútu, 24 h)", body.iter().map(|b| (b.0, b.3)).collect()),
    ];
    for (i, (nadpis, rad)) in rady.iter().enumerate() {
        let o = Obd { x: 0.0, y: tretina * i as f32, w, h: tretina };
        let y = o.y + OKRAJ + NADPIS.velkost;
        let nad = skrat(&k, nadpis, NADPIS, o.w - 2.0 * OKRAJ);
        k.text(&nad, o.x + OKRAJ, y, NADPIS, p.text);
        let spodok = o.y + o.h - OKRAJ - POPIS.velkost - 4.0;
        let plocha = Obd { x: o.x + OKRAJ, y: y + 12.0, w: o.w - 2.0 * OKRAJ, h: spodok - y - 12.0 };
        if plocha.h < 24.0 || plocha.w < 60.0 {
            continue;
        }
        if rad.is_empty() {
            let t = "zatiaľ bez údajov – server ich začne zapisovať po aktualizácii";
            k.text_v_strede(t, plocha.x, plocha.w, plocha.y + plocha.h / 2.0, POPIS, p.text_druhy);
            continue;
        }
        let (lo, hi) = rad.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v.1), b.max(v.1)));
        let mierka_y = if i == 1 {
            rozsah_teploty(&[Rad { cislo: 0, meno: String::new(), body: rad.clone() }])
        } else {
            let (_, po, krok) = mierka_osi(0.0, hi.max(lo).max(1.0) * 1.1, 4);
            (0.0, po, krok)
        };
        let g = os(&mut k, p, plocha, mierka_y, (-24.0, 0.0), &popisy, 4.0);
        if i == 1 {
            pasma_teploty(&mut k, p, &g, (mierka_y.0, mierka_y.1));
        }
        let f = p.zariadenia[i];
        for w2 in rad.windows(2) {
            if w2[1].0 - w2[0].0 <= 5.0 / 60.0 {
                k.ciara(g.bod(w2[0].0, w2[0].1), g.bod(w2[1].0, w2[1].1), 2.0, f);
            }
        }
        if rad.len() <= 24 {
            for &(x, y) in rad {
                let b = g.bod(x, y);
                k.kruh(b.0, b.1, 3.0, f);
            }
        }
        if i == 1 {
            popisy_hranic(&mut k, p, &g, (mierka_y.0, mierka_y.1));
        }
    }
    k
}

/// Podiel bodov obrazu presne vo farbe `f` (skúšky – čiara je nakreslená).
pub fn body_farby(p: &Platno, f: Farba) -> usize {
    p.body.iter().filter(|&&b| b == f).count()
}

/// Farba pásma nad stropom (skúška kontrastu popisu „strop 70 °C“).
#[cfg(test)]
pub fn farba_pasma(p: &Paleta, strop: bool) -> Farba {
    use orchidea_pismo::zmiesaj;
    if strop { zmiesaj(p.zoznam, p.chyba, PASMO_STROP) } else { zmiesaj(p.zoznam, p.oranzova, PASMO_CIEL) }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::farby::paleta;
    use orchidea_vzhlad::kontrast::pomer;

    fn rozbor(krivka: &[(u32, f64)], hevc: Option<f64>) -> Option<RozborZaznamu> {
        Some(RozborZaznamu {
            krivka: krivka.to_vec(),
            najvyssia: krivka.iter().map(|b| b.1).reduce(f64::max),
            hevc_1080: hevc,
        })
    }

    fn meranie(zaciatok: Cas, verzia: &str, hotove: bool, r: Option<RozborZaznamu>) -> MeranieGrafu {
        MeranieGrafu { zaciatok, verzia: verzia.into(), hotove, rozbor: r }
    }

    /// Vymyslené údaje: dve krabičky, krivka teploty, tri verzie.
    fn zariadenia() -> Vec<ZariadenieGrafu> {
        vec![
            ZariadenieGrafu {
                cislo: 1,
                meno: "01 Skúšobná krabička".into(),
                merania: vec![
                    meranie(
                        (2026, 11, 20, 10, 0, 0),
                        "aaa1111",
                        true,
                        rozbor(&[(0, 40.0), (180, 48.0)], Some(30.0)),
                    ),
                    meranie(
                        (2026, 11, 29, 12, 0, 0),
                        "bbb2222",
                        true,
                        rozbor(&[(0, 41.0), (90, 43.0), (180, 44.5)], Some(32.9)),
                    ),
                    meranie((2026, 11, 29, 13, 0, 0), "ccc3333", false, None),
                ],
            },
            ZariadenieGrafu {
                cislo: 2,
                meno: "02 Druhá krabička".into(),
                merania: vec![
                    // mimo 14 dní – len vo výkone
                    meranie((2026, 11, 1, 9, 0, 0), "aaa1111", true, rozbor(&[(0, 50.0)], Some(20.0))),
                    meranie(
                        (2026, 11, 28, 22, 30, 0),
                        "bbb2222",
                        true,
                        rozbor(&[(0, 52.0), (30, 61.0), (60, 72.0)], Some(21.5)),
                    ),
                ],
            },
        ]
    }

    #[test]
    fn udaje_grafov_z_merani() {
        let u = zostav(
            &zariadenia(),
            (2026, 11, 29),
            &[(2026, 11, 29, 12, 58, 0), (2026, 11, 29, 13, 5, 0), (2026, 10, 1, 1, 0, 0)],
        );
        assert_eq!(u.dni.len(), DNI);
        assert_eq!((u.dni[0], u.dni[13]), ((2026, 11, 16), (2026, 11, 29)));
        // 1: krivka posledného dokončeného (nedokončené 13:00 sa preskočí), x v minútach
        assert_eq!(u.krivky.len(), 2);
        assert_eq!(u.krivky[0].body, vec![(0.0, 41.0), (1.5, 43.0), (3.0, 44.5)]);
        assert_eq!((u.krivky[1].cislo, u.krivky[1].body.len()), (2, 3));
        // 2: najvyššia – len 14 dní; 20. 11. 10:00 = deň 4 + 10/24
        assert_eq!(u.najvyssie[0].body.len(), 2);
        assert!((u.najvyssie[0].body[0].0 - (4.0 + 10.0 / 24.0)).abs() < 1e-9);
        assert_eq!(u.najvyssie[0].body[0].1, 48.0);
        assert_eq!(u.najvyssie[1].body, vec![(12.0 + 22.5 / 24.0, 72.0)]);
        // 3: verzie podľa prvého merania, hodnota za verziu
        assert_eq!(u.verzie, vec!["aaa1111", "bbb2222"]);
        assert_eq!(u.hevc[0].body, vec![(0.0, 30.0), (1.0, 32.9)]);
        assert_eq!(u.hevc[1].body, vec![(0.0, 20.0), (1.0, 21.5)]);
        // 4: merania za deň aj nedokončené; aktualizácie mimo obdobia sa nerátajú
        assert_eq!(u.merania[0].body[13], (13.0, 2.0));
        assert_eq!(u.merania[0].body[4], (4.0, 1.0));
        assert_eq!(u.merania[1].body[12], (12.0, 1.0));
        assert_eq!(u.aktualizacie[13], 2);
        assert_eq!(u.aktualizacie.iter().sum::<u32>(), 2);
        for d in [Druh::Teplota, Druh::Najvyssia, Druh::Hevc, Druh::Aktivita, Druh::Vsetky] {
            assert!(ma_udaje(d, &u), "{d:?}");
            assert!(!ma_udaje(d, &Udaje::default()), "{d:?}");
        }
    }

    #[test]
    fn najviac_dvanast_verzii() {
        let merania: Vec<MeranieGrafu> = (0..15)
            .map(|i| {
                meranie(
                    (2026, 11, 10 + i, 10, 0, 0),
                    &format!("v{i:02}"),
                    true,
                    rozbor(&[(0, 40.0)], Some(f64::from(i))),
                )
            })
            .collect();
        let u = zostav(&[ZariadenieGrafu { cislo: 3, meno: "03 X".into(), merania }], (2026, 11, 29), &[]);
        assert_eq!(u.verzie.len(), NAJVIAC_VERZII);
        assert_eq!((u.verzie[0].as_str(), u.verzie[11].as_str()), ("v03", "v14"));
        assert_eq!(u.hevc[0].body.last(), Some(&(11.0, 14.0)));
    }

    #[test]
    fn mierky_osi() {
        assert_eq!(mierka_osi(36.5, 72.0, 6), (30.0, 80.0, 10.0));
        assert_eq!(mierka_osi(0.0, 43.5, 5), (0.0, 50.0, 10.0));
        assert_eq!(mierka_osi(0.0, 3.0, 8), (0.0, 3.0, 0.5));
        let (od, po, krok) = mierka_osi(0.0, 1.0, 4);
        assert!((od, po) == (0.0, 1.0) && (krok - 0.25).abs() < 1e-12);
        assert_eq!(mierka_osi(5.0, 5.0, 4).0, 4.0, "nulový rozsah sa roztiahne");
        assert_eq!(dieliky(30.0, 80.0, 10.0), vec![30.0, 40.0, 50.0, 60.0, 70.0, 80.0]);
        assert_eq!(
            (popis_cisla(40.0, 10.0), popis_cisla(2.5, 0.5), popis_cisla(3.0, 0.5)),
            ("40".into(), "2,5".into(), "3,0".into())
        );
        // graf teploty má vždy cieľ aj strop
        let (od, po, _) =
            rozsah_teploty(&[Rad { cislo: 1, meno: "x".into(), body: vec![(0.0, 36.0), (3.0, 41.0)] }]);
        assert!(od <= 33.0 && po >= 72.0, "{od}–{po}");
    }

    #[test]
    fn kreslenie_v_oboch_rezimoch() {
        let u = zostav(&zariadenia(), (2026, 11, 29), &[(2026, 11, 29, 12, 58, 0)]);
        for p in [paleta(true), paleta(false)] {
            for (druh, _) in DRUHY {
                for mierka in [1.0, 2.0] {
                    orchidea_vzhlad::kreslic::merat_kontrast(true);
                    let k = kreslic(druh, &u, &p, 720.0, 420.0, mierka);
                    orchidea_vzhlad::kreslic::merat_kontrast(false);
                    assert_eq!(
                        (k.p.sirka, k.p.vyska),
                        ((720.0 * mierka) as usize, (420.0 * mierka) as usize)
                    );
                    // čiary oboch krabičiek v ich farbe
                    for c in [1, 2] {
                        let n = body_farby(&k.p, p.zariadenie(c));
                        assert!(n > 20, "{} {druh:?} {mierka}: farba {c:02} len {n} bodov", p.tema.druh);
                    }
                    // každý nakreslený text má kontrast aspoň 4,5 : 1 voči tomu, čo je naozaj pod ním
                    for m in k.merania.iter().flatten() {
                        assert!(
                            m.percentil_2 >= 4.5,
                            "{} {druh:?}: „{}“ {:.2} : 1",
                            p.tema.druh,
                            m.co,
                            m.percentil_2
                        );
                    }
                    // žiadna oslnivá biela v tmavom režime
                    if p.tmava {
                        assert!(k.p.body.iter().all(|&b| b != 0xFFFFFF));
                    }
                }
            }
            for strop in [true, false] {
                assert!(pomer(p.text_druhy, farba_pasma(&p, strop)) >= 4.5);
            }
        }
    }

    #[test]
    fn graf_servera() {
        let body: Vec<BodServera> = (0..120)
            .map(|i| {
                (
                    -2.0 + f64::from(i) / 60.0,
                    2.0 + f64::from(i % 30),
                    Some(40.0 + f64::from(i % 30) * 0.3),
                    6.0,
                )
            })
            .collect();
        for p in [paleta(true), paleta(false)] {
            orchidea_vzhlad::kreslic::merat_kontrast(true);
            let k = kreslic_server(&body, &p, 700.0, 520.0, 1.0);
            orchidea_vzhlad::kreslic::merat_kontrast(false);
            for i in 0..3 {
                assert!(body_farby(&k.p, p.zariadenia[i]) > 20, "{}: rad {i}", p.tema.druh);
            }
            for m in k.merania.iter().flatten() {
                assert!(m.percentil_2 >= 4.5, "{}: „{}“ {:.2} : 1", p.tema.druh, m.co, m.percentil_2);
            }
        }
        orchidea_vzhlad::kreslic::merat_kontrast(true);
        let k = kreslic_server(&[], &paleta(true), 700.0, 520.0, 1.0);
        orchidea_vzhlad::kreslic::merat_kontrast(false);
        let texty: Vec<&str> = k.merania.iter().flatten().map(|m| m.co.as_str()).collect();
        assert_eq!(texty.iter().filter(|t| t.starts_with("zatiaľ bez údajov")).count(), 3, "{texty:?}");
    }

    #[test]
    fn prazdny_graf_ukaze_text() {
        let p = paleta(true);
        for (druh, _) in DRUHY {
            orchidea_vzhlad::kreslic::merat_kontrast(true);
            let k = kreslic(druh, &Udaje::default(), &p, 600.0, 360.0, 1.0);
            orchidea_vzhlad::kreslic::merat_kontrast(false);
            let texty: Vec<&str> = k.merania.iter().flatten().map(|m| m.co.as_str()).collect();
            assert!(texty.contains(&"zatiaľ bez údajov"), "{druh:?}: {texty:?}");
            assert!(
                p.zariadenia.iter().all(|&f| body_farby(&k.p, f) == 0),
                "{druh:?}: bez údajov žiadna čiara"
            );
        }
    }
}

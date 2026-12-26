//! PDF 1.7 (ISO 32000-1) vlastným kódom: strana A4, okraje, nadpis, odseky, tabuľky s orámovaním a farbami buniek
//! (hlavička sa opakuje na každej strane), grafy (čiary, stĺpce) a číslovanie strán „strana X z Y“.
//!
//! **Text je kreslený ťahmi písma STONKA ako vektorové cesty** – úsečky (`l`) a oblúky nahradené Bézierovými
//! krivkami (`c`, po najviac 90°), ťah `S` so zaoblenými koncami a spojmi (`1 J 1 j`); tučné písmo je hrubší ťah,
//! kurzíva skosenie. Žiadne cudzie písmo sa nevkladá, diakritika funguje všade; text sa síce nedá vyhľadať, ale
//! vyzerá rovnako v každom prehliadači aj pri tlači. Obsah strán je stlačený (FlateDecode – vlastný zlib písma
//! STONKA). Tabuľka xref má presné posuny objektov, informácie dokumentu (názov) sú v UTF-16.

use super::graf::{self, Atrament, Kreslic, Kus, Zarovnanie};
use super::{AKCENT, Bunka, Cast, HLAVICKA, OKRAJ, Rgb, SIVA, TEXT, Zostava, graf_ako_tabulka};
use orchidea_pismo::{Kus as Tah, Pismo};

/// Strana A4 v bodoch (1/72 palca).
const SIRKA: f64 = 595.276;
const VYSKA: f64 = 841.89;
const OKRAJ_L: f64 = 45.0;
const OKRAJ_P: f64 = 45.0;
const OKRAJ_HORE: f64 = 50.0;
const OKRAJ_DOLE: f64 = 58.0;
const SIRKA_TEXTU: f64 = SIRKA - OKRAJ_L - OKRAJ_P;
/// Výška grafu na strane.
const VYSKA_GRAFU: f64 = 235.0;
/// Písmo tabuľky, vnútorné okraje bunky.
const PISMO_TABULKY: f64 = 8.5;
const PAD_X: f64 = 4.0;
const PAD_Y: f64 = 3.2;
/// Skosenie kurzívy.
const SKOSENIE: f64 = 0.2;

/// Číslo pre obsah strany: najviac 2 desatinné miesta, bez zbytočných núl.
fn c(x: f64) -> String {
    let t = format!("{x:.2}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" || t.is_empty() { "0".into() } else { t.into() }
}

fn farba(f: Rgb) -> String {
    let k = |x: u8| c(f64::from(x) / 255.0);
    format!("{} {} {}", k(f[0]), k(f[1]), k(f[2]))
}

/// Výška veľkého písmena STONKA a hrúbka ťahu pre veľkosť písma `s` (em).
fn rozmer(s: f64, tucne: bool) -> (f64, f64) {
    (s * 0.7, s * if tucne { 0.13 } else { 0.08 })
}

/// Znaky, ktoré písmo STONKA nemá, nahradí najbližšími, ktoré má (úvodzovky „“ → ", šípka → „->“, & → „a“ …);
/// ostatné neznáme znaky písmo nakreslí ako „?“.
fn pre_stonku(p: &Pismo, t: &str) -> String {
    let mut v = String::with_capacity(t.len());
    for z in t.chars() {
        if p.ma(z) {
            v.push(z);
            continue;
        }
        v.push_str(match z {
            '„' | '“' | '”' | '«' | '»' | '″' => "\"",
            '‚' | '‘' | '’' | '′' | '`' | '´' => "'",
            '→' | '⇒' => "->",
            '←' => "<-",
            '&' => "a",
            '±' => "+-",
            '—' | '−' | '‐' | '‑' => "–",
            '≤' => "<=",
            '≥' => ">=",
            'µ' | 'μ' => "u",
            '\u{a0}' | '\u{202f}' | '\u{2009}' | '\t' => " ",
            '~' => "≈",
            _ => {
                v.push(z);
                continue;
            }
        });
    }
    v
}

/// Šírka textu písma STONKA vo veľkosti `s`.
fn sirka_textu(p: &Pismo, t: &str, s: f64, tucne: bool) -> f64 {
    let (v, h) = rozmer(s, tucne);
    f64::from(p.sirka(&pre_stonku(p, t), v as f32, h as f32))
}

/// Cesty ťahov textu: `x` je ľavý okraj kresby, `y` základná čiara (súradnice PDF, os y nahor).
fn tahy_textu(p: &Pismo, t: &str, x: f64, y: f64, s: f64, tucne: bool, kurziva: bool) -> String {
    let (v, h) = rozmer(s, tucne);
    let mut o = String::new();
    let mut pero = x + h / 2.0;
    // rovnaký text ako pri meraní (`sirka_textu` → `Pismo::sirka`): zložená diakritika, bez neviditeľných znakov
    let t = pre_stonku(p, t);
    let t = p.do_pisma(&t);
    let mut znaky = t.chars().peekable();
    while let Some(znak) = znaky.next() {
        if !znak.is_whitespace() {
            let bod = |gx: f32, gy: f32| {
                let (gx, gy) = (f64::from(gx) * v, f64::from(gy) * v);
                (pero + gx + if kurziva { gy * SKOSENIE } else { 0.0 }, y + gy)
            };
            // samotný začiatok bez úsečky (bodka) – nulová úsečka, zaoblený koniec z nej urobí bod
            let mut osamely: Option<(f64, f64)> = None;
            for k in p.kusy(znak).1 {
                if let Some((a, b)) = osamely.take()
                    && !matches!(k, Tah::Usecka(..))
                {
                    o += &format!("{} {} l\n", c(a), c(b));
                }
                match k {
                    Tah::Zaciatok(gx, gy) => {
                        let (a, b) = bod(gx, gy);
                        o += &format!("{} {} m ", c(a), c(b));
                        osamely = Some((a, b));
                    }
                    Tah::Usecka(gx, gy) => {
                        let (a, b) = bod(gx, gy);
                        o += &format!("{} {} l ", c(a), c(b));
                    }
                    Tah::Obluk { sx, sy, rx, ry, od, po } => {
                        let n = ((po - od).abs() / 90.0).ceil().max(1.0) as usize;
                        let krok = (po - od) / n as f32;
                        let na = |u: f32| (sx + rx * u.to_radians().cos(), sy + ry * u.to_radians().sin());
                        let dotycnica = |u: f32| (-rx * u.to_radians().sin(), ry * u.to_radians().cos());
                        let (a, b) = na(od);
                        let (a, b) = bod(a, b);
                        o += &format!("{} {} m ", c(a), c(b));
                        for i in 0..n {
                            let (u0, u1) = (od + krok * i as f32, od + krok * (i + 1) as f32);
                            let k = 4.0 / 3.0 * (krok.to_radians() / 4.0).tan();
                            let (p0, p3) = (na(u0), na(u1));
                            let (t0, t1) = (dotycnica(u0), dotycnica(u1));
                            let q1 = bod(p0.0 + k * t0.0, p0.1 + k * t0.1);
                            let q2 = bod(p3.0 - k * t1.0, p3.1 - k * t1.1);
                            let q3 = bod(p3.0, p3.1);
                            o += &format!(
                                "{} {} {} {} {} {} c ",
                                c(q1.0),
                                c(q1.1),
                                c(q2.0),
                                c(q2.1),
                                c(q3.0),
                                c(q3.1)
                            );
                        }
                    }
                }
            }
            if let Some((a, b)) = osamely {
                o += &format!("{} {} l\n", c(a), c(b));
            }
            o.push('\n');
        }
        // H461: aj úprava medzery podľa tvaru dvojice (`Pismo::dvojica`) – ako pri meraní v `sirka_textu`
        pero += f64::from(p.posun_v_texte(znak, znaky.peek().copied(), v as f32, h as f32));
    }
    o
}

/// Text ako jeden ťah (farba, hrúbka, zaoblené konce).
#[allow(clippy::too_many_arguments)]
fn text_ops(p: &Pismo, t: &str, x: f64, y: f64, s: f64, f: Rgb, tucne: bool, kurziva: bool) -> String {
    if t.trim().is_empty() {
        return String::new();
    }
    let (_, h) = rozmer(s, tucne);
    format!("q {} RG {} w 1 J 1 j\n{}S Q\n", farba(f), c(h), tahy_textu(p, t, x, y, s, tucne, kurziva))
}

/// Obrys plochy (os y nadol, strana výšky `VYSKA`) ako cesta PDF.
fn obrys_ops(obrys: &[Kus]) -> String {
    let y = |v: f64| c(VYSKA - v);
    let mut o = String::new();
    for k in obrys {
        o += &match *k {
            Kus::Presun(a, b) => format!("{} {} m ", c(a), y(b)),
            Kus::Usecka(a, b) => format!("{} {} l ", c(a), y(b)),
            Kus::Krivka(a, b, d, e, f, g) => {
                format!("{} {} {} {} {} {} c ", c(a), y(b), c(d), y(e), c(f), y(g))
            }
        };
    }
    o + "h"
}

/// Dokument v tvorbe: strany (obsah) a poloha pera (os y nadol od horného okraja strany).
struct Dokument<'a> {
    pismo: &'a Pismo,
    strany: Vec<String>,
    y: f64,
}

impl Dokument<'_> {
    fn obsah(&mut self) -> &mut String {
        if self.strany.is_empty() {
            self.strany.push(String::new());
        }
        let n = self.strany.len() - 1;
        &mut self.strany[n]
    }

    fn nova_strana(&mut self) {
        self.strany.push(String::new());
        self.y = OKRAJ_HORE;
    }

    /// Zostáva na strane aspoň `h`? Inak nová strana (ak strana nie je prázdna).
    fn miesto(&mut self, h: f64) {
        if self.y + h > VYSKA - OKRAJ_DOLE && self.y > OKRAJ_HORE + 0.5 {
            self.nova_strana();
        }
    }

    /// Text so základnou čiarou `y` (os y nadol).
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, x: f64, y: f64, t: &str, s: f64, f: Rgb, tucne: bool, kurziva: bool) {
        let o = text_ops(self.pismo, t, x, VYSKA - y, s, f, tucne, kurziva);
        self.obsah().push_str(&o);
    }

    fn obdlznik(&mut self, x: f64, y: f64, w: f64, h: f64, f: Rgb) {
        let o = format!("q {} rg {} {} {} {} re f Q\n", farba(f), c(x), c(VYSKA - y - h), c(w), c(h));
        self.obsah().push_str(&o);
    }

    fn ciara(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, f: Rgb, hrubka: f64) {
        let o = format!(
            "q {} RG {} w 0 J {} {} m {} {} l S Q\n",
            farba(f),
            c(hrubka),
            c(x0),
            c(VYSKA - y0),
            c(x1),
            c(VYSKA - y1)
        );
        self.obsah().push_str(&o);
    }

    fn sirka(&self, t: &str, s: f64, tucne: bool) -> f64 {
        sirka_textu(self.pismo, t, s, tucne)
    }

    /// Zalomí text na riadky najviac `max` široké (po slovách; príliš dlhé slovo po znakoch).
    fn zalom(&self, t: &str, s: f64, tucne: bool, max: f64) -> Vec<String> {
        let mut v = Vec::new();
        for odsek in t.split('\n') {
            let mut riadok = String::new();
            for slovo in odsek.split(' ') {
                let kandidat =
                    if riadok.is_empty() { slovo.to_string() } else { format!("{riadok} {slovo}") };
                if self.sirka(&kandidat, s, tucne) <= max {
                    riadok = kandidat;
                    continue;
                }
                if !riadok.is_empty() {
                    v.push(std::mem::take(&mut riadok));
                }
                if self.sirka(slovo, s, tucne) <= max {
                    riadok = slovo.into();
                } else {
                    for znak in slovo.chars() {
                        if !riadok.is_empty() && self.sirka(&format!("{riadok}{znak}"), s, tucne) > max {
                            v.push(std::mem::take(&mut riadok));
                        }
                        riadok.push(znak);
                    }
                }
            }
            v.push(riadok);
        }
        v
    }

    /// Odsek zalomený na šírku textu strany.
    fn odsek(&mut self, t: &str, s: f64, f: Rgb, tucne: bool, kurziva: bool) {
        let riadok = s * 1.4;
        for r in self.zalom(t, s, tucne, SIRKA_TEXTU) {
            self.miesto(riadok);
            self.y += riadok;
            self.text(OKRAJ_L, self.y - s * 0.3, &r, s, f, tucne, kurziva);
        }
    }

    /// Nadpis časti; s ním musí na strane ostať aj `nasleduje` (začiatok tabuľky, graf).
    fn nadpis(&mut self, t: &str, nasleduje: f64) {
        self.y += 10.0;
        self.miesto(13.0 * 1.5 + nasleduje);
        self.odsek(t, 13.0, AKCENT, true, false);
        self.y += 4.0;
    }

    /// Tabuľka: šírky stĺpcov podľa obsahu (najviac šírka strany), zalomenie v bunkách, hlavička na každej strane.
    fn tabulka(&mut self, hlavicka: &[String], riadky: &[Vec<Bunka>]) {
        let n = riadky.iter().map(Vec::len).max().unwrap_or(0).max(hlavicka.len());
        if n == 0 {
            self.odsek("(bez údajov)", 9.0, SIVA, false, true);
            return;
        }
        let s = PISMO_TABULKY;
        let prazdna = Bunka::default();
        let bunka = |r: &Vec<Bunka>, i: usize| r.get(i).unwrap_or(&prazdna).clone();
        let hlavicka_b: Vec<Bunka> =
            (0..n).map(|i| Bunka::nova(hlavicka.get(i).map_or("", String::as_str)).tucna()).collect();
        let vsetky: Vec<Vec<Bunka>> = std::iter::once(hlavicka_b.clone())
            .filter(|_| !hlavicka.is_empty())
            .chain(riadky.iter().map(|r| (0..n).map(|i| bunka(r, i)).collect()))
            .collect();
        // prirodzená šírka (najdlhší riadok) a najmenšia (najdlhšie slovo, najviac 110 b.)
        let mut prirodzena = vec![0.0f64; n];
        let mut najmensia = vec![0.0f64; n];
        for r in &vsetky {
            for (i, b) in r.iter().enumerate() {
                for riadok in b.text.split('\n') {
                    prirodzena[i] = prirodzena[i].max(self.sirka(riadok, s, b.tucne) + 2.0 * PAD_X);
                    for slovo in riadok.split(' ') {
                        let w = (self.sirka(slovo, s, b.tucne) + 2.0 * PAD_X).min(110.0);
                        najmensia[i] = najmensia[i].max(w);
                    }
                }
            }
        }
        for i in 0..n {
            prirodzena[i] = prirodzena[i].max(2.0 * PAD_X + 12.0);
            najmensia[i] = najmensia[i].max(2.0 * PAD_X + 12.0).min(prirodzena[i]);
        }
        let spolu: f64 = prirodzena.iter().sum();
        let sirky: Vec<f64> = if spolu <= SIRKA_TEXTU {
            prirodzena.clone()
        } else {
            let minimum: f64 = najmensia.iter().sum();
            if minimum >= SIRKA_TEXTU {
                najmensia.iter().map(|w| w * SIRKA_TEXTU / minimum).collect()
            } else {
                let navyse = SIRKA_TEXTU - minimum;
                let rozdiel = spolu - minimum;
                (0..n).map(|i| najmensia[i] + (prirodzena[i] - najmensia[i]) * navyse / rozdiel).collect()
            }
        };
        let lh = s * 1.3;
        let zalomene = |d: &Dokument, r: &[Bunka]| -> Vec<Vec<String>> {
            r.iter().zip(&sirky).map(|(b, w)| d.zalom(&b.text, s, b.tucne, w - 2.0 * PAD_X)).collect()
        };
        let vyska =
            |z: &[Vec<String>]| z.iter().map(Vec::len).max().unwrap_or(1).max(1) as f64 * lh + 2.0 * PAD_Y;
        let hlavicka_z = zalomene(self, &hlavicka_b);
        let vyska_hlavicky = if hlavicka.is_empty() { 0.0 } else { vyska(&hlavicka_z) };
        let kresli_riadok = |d: &mut Dokument, r: &[Bunka], z: &[Vec<String>], h: f64, je_hlavicka: bool| {
            let y0 = d.y;
            let mut x = OKRAJ_L;
            for ((b, riadky), w) in r.iter().zip(z).zip(&sirky) {
                let pozadie = if je_hlavicka { Some(HLAVICKA) } else { b.farba_pozadia };
                if let Some(p) = pozadie {
                    d.obdlznik(x, y0, *w, h, p);
                }
                let f = b.farba_textu.unwrap_or(TEXT);
                for (k, t) in riadky.iter().enumerate() {
                    let tx = if b.je_cislo() { x + w - PAD_X - d.sirka(t, s, b.tucne) } else { x + PAD_X };
                    let ty = y0 + PAD_Y + lh * (k as f64 + 1.0) - s * 0.32;
                    d.text(tx, ty, t, s, f, b.tucne, b.kurziva);
                }
                x += w;
            }
            // orámovanie riadka
            let spolu: f64 = sirky.iter().sum();
            d.ciara(OKRAJ_L, y0, OKRAJ_L + spolu, y0, OKRAJ, 0.5);
            d.ciara(OKRAJ_L, y0 + h, OKRAJ_L + spolu, y0 + h, OKRAJ, 0.5);
            let mut x = OKRAJ_L;
            d.ciara(x, y0, x, y0 + h, OKRAJ, 0.5);
            for w in &sirky {
                x += w;
                d.ciara(x, y0, x, y0 + h, OKRAJ, 0.5);
            }
            d.y += h;
        };
        let mut prvy = true;
        for r in riadky {
            let r: Vec<Bunka> = (0..n).map(|i| bunka(r, i)).collect();
            let mut z = zalomene(self, &r);
            // riadok vyšší ako strana sa skráti
            let najviac =
                ((VYSKA - OKRAJ_HORE - OKRAJ_DOLE - vyska_hlavicky - 2.0 * PAD_Y) / lh).floor() as usize;
            for riadky_bunky in &mut z {
                if riadky_bunky.len() > najviac {
                    riadky_bunky.truncate(najviac.max(1));
                    if let Some(p) = riadky_bunky.last_mut() {
                        p.push('…');
                    }
                }
            }
            let h = vyska(&z);
            let strana = self.strany.len();
            self.miesto(h + if prvy { vyska_hlavicky } else { 0.0 });
            if (prvy || self.strany.len() != strana) && !hlavicka.is_empty() {
                kresli_riadok(self, &hlavicka_b, &hlavicka_z, vyska_hlavicky, true);
            }
            prvy = false;
            kresli_riadok(self, &r, &z, h, false);
        }
        if riadky.is_empty() && !hlavicka.is_empty() {
            self.miesto(vyska_hlavicky);
            kresli_riadok(self, &hlavicka_b, &hlavicka_z, vyska_hlavicky, true);
        }
    }
}

/// Kreslič grafu do obsahu strany PDF (svetlý vzhľad pre tlač).
struct Platno<'a> {
    o: &'a mut String,
    pismo: &'a Pismo,
}

fn atrament(a: Atrament) -> Rgb {
    match a {
        Atrament::Text => TEXT,
        Atrament::Text2 => SIVA,
        Atrament::Mriezka => [0xE7, 0xE7, 0xE7],
        Atrament::Os => OKRAJ,
        Atrament::Povrch => [0xFF; 3],
        Atrament::Rad(f) => f,
    }
}

impl Kreslic for Platno<'_> {
    fn plocha(&mut self, obrys: &[Kus], f: Atrament, _: &str) {
        *self.o += &format!("q {} rg {} f Q\n", farba(atrament(f)), obrys_ops(obrys));
    }

    fn ciara(&mut self, body: &[(f64, f64)], f: Atrament, hrubka: f64, prerusovana: bool) {
        let Some(((x, y), dalsie)) = body.split_first() else { return };
        let mut o = format!(
            "q {} RG {} w 1 J 1 j {}{} {} m",
            farba(atrament(f)),
            c(hrubka),
            if prerusovana { "[3.5 3] 0 d " } else { "" },
            c(*x),
            c(VYSKA - y)
        );
        for (x, y) in dalsie {
            o += &format!(" {} {} l", c(*x), c(VYSKA - y));
        }
        *self.o += &(o + " S Q\n");
    }

    fn text(&mut self, x: f64, y: f64, t: &str, velkost: f64, f: Atrament, zarovnanie: Zarovnanie) {
        let w = self.sirka(t, velkost);
        let x = match zarovnanie {
            Zarovnanie::Vlavo => x,
            Zarovnanie::Stred => x - w / 2.0,
            Zarovnanie::Vpravo => x - w,
        };
        *self.o += &text_ops(self.pismo, t, x, VYSKA - y, velkost, atrament(f), false, false);
    }

    fn sirka(&self, t: &str, velkost: f64) -> f64 {
        sirka_textu(self.pismo, t, velkost, false)
    }
}

/// Reťazec PDF v UTF-16BE so značkou poradia bajtov (informácie dokumentu s diakritikou).
fn retazec(t: &str) -> String {
    let mut v = String::from("<FEFF");
    for u in t.encode_utf16() {
        v += &format!("{u:04X}");
    }
    v + ">"
}

/// Celý dokument PDF.
pub(super) fn pdf(z: &Zostava) -> Vec<u8> {
    let pismo = Pismo::stonka();
    let mut d = Dokument { pismo: &pismo, strany: vec![String::new()], y: OKRAJ_HORE - 6.0 };
    d.odsek(&z.nazov, 20.0, AKCENT, true, false);
    d.y += 2.0;
    if !z.podnadpis.is_empty() {
        d.odsek(&z.podnadpis, 9.5, SIVA, false, false);
    }
    d.y += 6.0;
    for cast in &z.casti {
        match cast {
            Cast::Odsek(t) => {
                d.y += 4.0;
                d.odsek(t, 9.5, TEXT, false, false);
            }
            Cast::Tabulka { nazov, hlavicka, riadky } => {
                d.nadpis(nazov, 60.0);
                d.tabulka(hlavicka, riadky);
            }
            Cast::Graf { nazov, .. } => {
                let Some(g) = cast.graf() else { continue };
                if graf::os_y(&g).is_none() {
                    d.nadpis(nazov, 20.0);
                    d.odsek("(graf bez údajov)", 9.0, SIVA, false, true);
                    continue;
                }
                // údaje grafu pod grafom (malá tabuľka) – len ak graf nie je prázdny a údajov je málo; s grafom
                // na jednej strane
                let (h, r) = graf_ako_tabulka(&g);
                let s_udajmi = !r.is_empty() && r.len() <= 8 && h.len() <= 9;
                let udaje = if s_udajmi {
                    4.0 + (r.len() + 1) as f64 * (PISMO_TABULKY * 1.3 + 2.0 * PAD_Y)
                } else {
                    0.0
                };
                d.nadpis(nazov, VYSKA_GRAFU + udaje);
                d.miesto(VYSKA_GRAFU);
                let y = d.y;
                let n = d.strany.len() - 1;
                let mut p = Platno { o: &mut d.strany[n], pismo: &pismo };
                graf::kresli(&mut p, &g, OKRAJ_L, y, SIRKA_TEXTU, VYSKA_GRAFU, 0.78);
                d.y += VYSKA_GRAFU;
                if s_udajmi {
                    d.y += 4.0;
                    d.tabulka(&h, &r);
                }
            }
        }
    }
    // päta: názov a číslo strany
    let pocet = d.strany.len();
    for i in 0..pocet {
        let t = format!("{} · strana {} z {}", z.nazov, i + 1, pocet);
        let w = sirka_textu(&pismo, &t, 7.5, false);
        let o = text_ops(&pismo, &t, (SIRKA - w) / 2.0, 30.0, 7.5, SIVA, false, false);
        d.strany[i].push_str(&o);
        let ciara =
            format!("q {} RG 0.5 w {} 42 m {} 42 l S Q\n", farba(OKRAJ), c(OKRAJ_L), c(SIRKA - OKRAJ_P));
        d.strany[i].push_str(&ciara);
    }
    zapis(z, &d.strany)
}

/// Súbor PDF: hlavička, objekty (katalóg, strany, informácie, strany a ich obsah), xref, trailer.
fn zapis(z: &Zostava, strany: &[String]) -> Vec<u8> {
    let n = strany.len();
    let mut objekty: Vec<Vec<u8>> = Vec::new();
    objekty.push(
        b"<< /Type /Catalog /Pages 2 0 R /Lang (sk-SK) /ViewerPreferences << /DisplayDocTitle true >> >>"
            .to_vec(),
    );
    let deti: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    objekty.push(format!("<< /Type /Pages /Kids [{}] /Count {n} >>", deti.join(" ")).into_bytes());
    objekty.push(
        format!(
            "<< /Title {} /Subject {} /Creator {} /Producer {} >>",
            retazec(&z.nazov),
            retazec(&z.podnadpis),
            retazec("ORCHIDEA – zberač meraní"),
            retazec("ORCHIDEA – vlastný zapisovač PDF (písmo STONKA)")
        )
        .into_bytes(),
    );
    for (i, obsah) in strany.iter().enumerate() {
        objekty.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << >> /Contents {} 0 R >>",
                c(SIRKA),
                c(VYSKA),
                5 + 2 * i
            )
            .into_bytes(),
        );
        let stlacene = orchidea_pismo::png::zlib(obsah.as_bytes());
        let mut o = format!("<< /Length {} /Filter /FlateDecode >>\nstream\n", stlacene.len()).into_bytes();
        o.extend(&stlacene);
        o.extend(b"\nendstream");
        objekty.push(o);
    }
    let mut v: Vec<u8> = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut posuny = Vec::with_capacity(objekty.len());
    for (i, o) in objekty.iter().enumerate() {
        posuny.push(v.len());
        v.extend(format!("{} 0 obj\n", i + 1).as_bytes());
        v.extend(o);
        v.extend(b"\nendobj\n");
    }
    let xref = v.len();
    v.extend(format!("xref\n0 {}\n0000000000 65535 f\r\n", objekty.len() + 1).as_bytes());
    for p in posuny {
        v.extend(format!("{p:010} 00000 n\r\n").as_bytes());
    }
    v.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info 3 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objekty.len() + 1
        )
        .as_bytes(),
    );
    v
}

#[cfg(test)]
pub(crate) mod skusky {
    use super::super::skusky::vymyslena;
    use super::*;

    /// Poloha vzoru v bajtoch od `od`.
    fn najdi(d: &[u8], vzor: &[u8], od: usize) -> Option<usize> {
        d.get(od..)?.windows(vzor.len()).position(|w| w == vzor).map(|i| i + od)
    }

    /// Kontrola PDF (v bajtoch – prúdy sú binárne): hlavička, `startxref` ukazuje na `xref`, každý posun v xref
    /// ukazuje na „n 0 obj“, záznamy xref majú 20 bajtov, dĺžky prúdov sedia s `endstream`, trailer má /Size a /Root.
    /// Vráti počet strán.
    pub(crate) fn kontrola_pdf(d: &[u8]) -> Result<usize, String> {
        if !d.starts_with(b"%PDF-1.7\n") || !d.ends_with(b"%%EOF\n") {
            return Err("hlavička alebo koniec".into());
        }
        let s = d.windows(10).rposition(|w| w == b"startxref\n").ok_or("startxref")?;
        let koniec = najdi(d, b"\n", s + 10).ok_or("posun")?;
        let xref: usize =
            std::str::from_utf8(&d[s + 10..koniec]).unwrap_or("").parse().map_err(|_| "posun xref")?;
        if d.get(xref..xref + 5) != Some(b"xref\n") {
            return Err(format!("na posune {xref} nie je xref"));
        }
        let k = najdi(d, b"\n", xref + 5).ok_or("xref")?;
        let hlavicka = std::str::from_utf8(&d[xref + 5..k]).unwrap_or("");
        let pocet: usize = hlavicka.strip_prefix("0 ").ok_or("xref 0 n")?.parse().map_err(|_| "počet")?;
        let zaciatok = k + 1;
        for i in 0..pocet {
            let z = d.get(zaciatok + 20 * i..zaciatok + 20 * (i + 1)).ok_or("krátka xref")?;
            if !z.ends_with(b"\r\n") {
                return Err(format!("záznam xref {i} nemá 20 bajtov"));
            }
            if i == 0 {
                continue;
            }
            let posun: usize =
                std::str::from_utf8(&z[..10]).unwrap_or("").parse().map_err(|_| "posun objektu")?;
            if !d[posun..].starts_with(format!("{i} 0 obj\n").as_bytes()) {
                return Err(format!("objekt {i}: posun {posun} nesedí"));
            }
        }
        let trailer = String::from_utf8_lossy(&d[zaciatok + 20 * pocet..]);
        if !trailer.starts_with(&format!("trailer\n<< /Size {pocet} /Root 1 0 R")) {
            return Err(format!("trailer: {}", &trailer[..trailer.len().min(60)]));
        }
        // dĺžky prúdov
        let mut i = 0;
        let mut stran = 0;
        while let Some(j) = najdi(d, b" 0 obj\n", i) {
            let telo = j + 7;
            if d[telo..].starts_with(b"<< /Type /Page ") {
                stran += 1;
            }
            if d[telo..].starts_with(b"<< /Length ") {
                let k = najdi(d, b" ", telo + 11).ok_or("dĺžka")?;
                let dlzka: usize =
                    std::str::from_utf8(&d[telo + 11..k]).unwrap_or("").parse().map_err(|_| "dĺžka")?;
                let z = najdi(d, b">>\nstream\n", telo).ok_or("stream")? + 10;
                if d.get(z + dlzka..z + dlzka + 10) != Some(b"\nendstream") {
                    return Err(format!("dĺžka prúdu objektu na {j} nesedí"));
                }
                i = z + dlzka;
            } else {
                i = telo;
            }
        }
        Ok(stran)
    }

    #[test]
    fn pdf_xref_trailer_a_strany() {
        let d = pdf(&vymyslena());
        let strany = kontrola_pdf(&d).unwrap();
        assert!(strany >= 3, "dlhá tabuľka a grafy na viac stranách: {strany}");
        let t = String::from_utf8_lossy(&d);
        assert!(t.contains(&format!("/Count {strany}")));
        assert!(t.contains(&retazec("Výsledky meraní – skúška")), "názov v UTF-16");
        assert!(t.contains("/Filter /FlateDecode") && !t.contains("/Font"), "žiadne písmo sa nevkladá");
        // prázdna zostava je jedna platná strana
        let p = pdf(&Zostava::default());
        assert_eq!(kontrola_pdf(&p).unwrap(), 1);
    }

    /// H461: posun pera pri kreslení textu do PDF sedí so `sirka_textu` aj s medzerami podľa tvaru dvojíc – pravý
    /// ťah posledného písmena (H, len úsečky) leží pol hrúbky pred koncom nameranej šírky.
    #[test]
    fn text_stonka_sirka_sedi_s_kreslenim() {
        let p = Pismo::stonka();
        for (t, tucne) in [("TAVA LT H", false), ("Tvoj VLAK H", true), ("C\u{30c}ATA\u{ad}VA H", false)] {
            let (s, x) = (12.0, 50.0);
            let o = tahy_textu(&p, t, x, 100.0, s, tucne, false);
            let cisla: Vec<&str> = o.split_whitespace().collect();
            let mut najviac = f64::MIN;
            for (i, op) in cisla.iter().enumerate() {
                if (*op == "m" || *op == "l") && i >= 2 {
                    najviac = najviac.max(cisla[i - 2].parse::<f64>().unwrap());
                }
            }
            let (_, h) = rozmer(s, tucne);
            let ocakavane = x + sirka_textu(&p, t, s, tucne) - h / 2.0;
            assert!((najviac - ocakavane).abs() < 0.02, "{t}: koniec kresby {najviac}, čakám {ocakavane}");
        }
    }

    #[test]
    fn text_stonka_ako_cesty() {
        let p = Pismo::stonka();
        // „O“ je jeden oblúk 360° → štyri Bézierove krivky; „i“ má bodku (nulová úsečka)
        let o = tahy_textu(&p, "O", 0.0, 0.0, 10.0, false, false);
        assert_eq!((o.matches(" m ").count(), o.matches(" c ").count()), (1, 4), "{o}");
        let i = tahy_textu(&p, "i", 0.0, 0.0, 10.0, false, false);
        assert_eq!(i.matches(" m ").count(), 2);
        assert!(i.contains(" l\n") || i.matches(" l ").count() >= 2);
        // diakritika: „č“ má o ťah viac ako „c“
        let (c1, c2) = (
            tahy_textu(&p, "c", 0.0, 0.0, 10.0, false, false),
            tahy_textu(&p, "č", 0.0, 0.0, 10.0, false, false),
        );
        assert_eq!(c2.matches(" m ").count(), c1.matches(" m ").count() + 1);
        // kurzíva posunie horné body doprava
        let rovne = tahy_textu(&p, "l", 0.0, 0.0, 10.0, false, false);
        let sikmo = tahy_textu(&p, "l", 0.0, 0.0, 10.0, false, true);
        assert_ne!(rovne, sikmo);
        assert_eq!(text_ops(&p, "  ", 0.0, 0.0, 10.0, TEXT, false, false), "");
        // náhradné znaky: dvojitá šípka, dvojitá čiarka (″); „&“ má STONKA od 4. 12. 2026, úvodzovky „ “ od 13. 12. 2026
        // (C – celá latinka), šípka → a ± od H461 (návrh Večernice) – ostanú, náhrada len bez znaku v písme
        assert_eq!(pre_stonku(&p, "„a“ → b ⇒ c & d ± 1 ″"), "„a“ → b -> c & d ± 1 \"");
        assert!(p.ma('&') && p.ma('„') && p.ma('→') && p.ma('±') && !p.ma('″') && !p.ma('⇒'));
        assert_eq!(sirka_textu(&p, "″x″", 10.0, false), sirka_textu(&p, "\"x\"", 10.0, false));
        assert_eq!(
            (c(1.0), c(0.126), c(-0.001), c(595.276)),
            ("1".into(), "0.13".into(), "0".into(), "595.28".into())
        );
    }

    #[test]
    fn zalomenie_textu() {
        let p = Pismo::stonka();
        let d = Dokument { pismo: &p, strany: vec![], y: 0.0 };
        let r = d.zalom("jeden dva tri štyri päť šesť sedem", 10.0, false, 60.0);
        assert!(r.len() > 2 && r.iter().all(|x| d.sirka(x, 10.0, false) <= 60.0), "{r:?}");
        let r = d.zalom("dlhéslovobezmedzierdlhéslovobezmedzier", 10.0, false, 50.0);
        assert!(r.len() > 2 && r.iter().all(|x| d.sirka(x, 10.0, false) <= 50.0), "{r:?}");
        assert_eq!(d.zalom("a\nb", 10.0, false, 100.0), vec!["a", "b"]);
    }
}

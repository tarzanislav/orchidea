//! Pravý panel úprav (variant A návrhu `vzhlad/navrh/varianty/pohlad_a.png`, C2 F1): Svetlo – posuvníky jasu,
//! kontrastu a gamy s Obnoviť; Veľkosť – rozmer a zmenšenie na polovicu. Jedno rozloženie pre kreslenie aj zásah
//! myšou. Histogram, hodnotenie, kľúčové slová a údaje prídu do panela vo fáze F1b.
//!
//! **Posuvníky** ukazujú súhrn bodových úprav histórie (súčet jasu, súčin kontrastu a gamy – `Historia::svetlo`).
//! Kliknutie alebo ťahanie pridá jeden krok histórie s rozdielom k novej hodnote (späť ho vráti celý), hodnoty sú
//! zaokrúhlené na 1 %. Klávesy J, K, G pridávajú kroky ako doteraz.

use orchidea_pismo::Pismo;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{NADPIS, PANEL, POPIS, TEXT, TLACIDLO_MALE, TLACIDLO_REZ};
use orchidea_vzhlad::prvky::{self, Druh, Stav};
use orchidea_vzhlad::tema::Tema;

/// Šírka panela v bodoch (`miery::PANEL`).
pub const SIRKA: usize = PANEL as usize;
/// Okraj obsahu panela.
const OKRAJ: f32 = 20.0;
/// Výška riadku posuvníka (posuvník má 36 bodov).
const RIADOK: f32 = 44.0;
/// Najväčší jas na posuvníku (posun kódovanej hodnoty 0–1).
const JAS_MAX: f32 = 0.5;

/// Posuvník Svetla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Svetlo {
    Jas,
    Kontrast,
    Gama,
}

impl Svetlo {
    pub const VSETKY: [Svetlo; 3] = [Svetlo::Jas, Svetlo::Kontrast, Svetlo::Gama];

    pub fn meno(self) -> &'static str {
        match self {
            Svetlo::Jas => "Jas",
            Svetlo::Kontrast => "Kontrast",
            Svetlo::Gama => "Gama",
        }
    }

    /// Hodnota súhrnu `(jas, kontrast, gama)`.
    pub fn z(self, s: (f32, f32, f32)) -> f32 {
        match self {
            Svetlo::Jas => s.0,
            Svetlo::Kontrast => s.1,
            Svetlo::Gama => s.2,
        }
    }

    /// Poloha posuvníka −1…1 pre hodnotu (jas lineárne, kontrast a gama v dvojkovom logaritme: 0,5× … 2×).
    pub fn poloha(self, h: f32) -> f32 {
        match self {
            Svetlo::Jas => h / JAS_MAX,
            _ => h.max(1e-6).log2(),
        }
        .clamp(-1.0, 1.0)
    }

    /// Hodnota pre polohu −1…1, zaokrúhlená na 1 %.
    pub fn hodnota(self, v: f32) -> f32 {
        let v = v.clamp(-1.0, 1.0);
        match self {
            Svetlo::Jas => (v * JAS_MAX * 100.0).round() / 100.0,
            _ => (v.exp2() * 100.0).round() / 100.0,
        }
    }

    /// Text hodnoty v percentách so znamienkom (mínus U+2212).
    pub fn text(self, h: f32) -> String {
        let n = match self {
            Svetlo::Jas => (h * 100.0).round(),
            _ => ((h - 1.0) * 100.0).round(),
        } as i32;
        match n {
            0 => "0".into(),
            n if n > 0 => format!("+{n}"),
            n => format!("\u{2212}{}", -n),
        }
    }

    /// Hodnota o jeden krok klávesu (J, K, G) vyššie alebo nižšie.
    pub fn krok(self, h: f32, viac: bool) -> f32 {
        match (self, viac) {
            (Svetlo::Jas, true) => h + 0.05,
            (Svetlo::Jas, false) => h - 0.05,
            (_, true) => h * 1.1,
            (_, false) => h / 1.1,
        }
    }

    /// Bodová úprava, ktorá zmení hodnotu `od` na `na` (ostatné zložky ostanú).
    pub fn rozdiel(self, od: f32, na: f32) -> (f32, f32, f32) {
        match self {
            Svetlo::Jas => (na - od, 1.0, 1.0),
            Svetlo::Kontrast => (0.0, na / od.max(1e-6), 1.0),
            Svetlo::Gama => (0.0, 1.0, na / od.max(1e-6)),
        }
    }
}

/// Prvok panela.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrvokPanela {
    /// Obnoviť svetlo (odkaz pri nadpise Svetlo).
    Obnovit,
    Posuvnik(Svetlo),
    /// Zmenšiť na polovicu.
    Zmensit,
}

impl PrvokPanela {
    /// Stále meno (skúšky, samotest okna).
    pub fn id(self) -> &'static str {
        match self {
            PrvokPanela::Obnovit => "obnovit_svetlo",
            PrvokPanela::Posuvnik(Svetlo::Jas) => "jas",
            PrvokPanela::Posuvnik(Svetlo::Kontrast) => "kontrast",
            PrvokPanela::Posuvnik(Svetlo::Gama) => "gama",
            PrvokPanela::Zmensit => "zmensit",
        }
    }

    /// Bublina.
    pub fn tip(self) -> (&'static str, Option<&'static str>) {
        match self {
            PrvokPanela::Obnovit => ("Vrátiť jas, kontrast a gamu na pôvodné", None),
            PrvokPanela::Posuvnik(Svetlo::Jas) => ("Jas – ťahajte alebo kliknite", Some("J, Shift+J")),
            PrvokPanela::Posuvnik(Svetlo::Kontrast) => {
                ("Kontrast – ťahajte alebo kliknite", Some("K, Shift+K"))
            }
            PrvokPanela::Posuvnik(Svetlo::Gama) => ("Gama – stredné tóny", Some("G, Shift+G")),
            PrvokPanela::Zmensit => ("Zmenšiť na polovicu – kvalitné zmenšenie", Some("Z")),
        }
    }
}

/// Rozloženie panela: ľavý okraj, horný okraj a obdĺžniky prvkov (x, y, šírka, výška).
#[derive(Debug, Clone, PartialEq)]
pub struct Rozlozenie {
    pub x: f32,
    pub y: f32,
    pub vyska: f32,
    pub prvky: Vec<(PrvokPanela, [f32; 4])>,
    /// Nadpisy sekcií (text, y hornej hrany).
    nadpisy: Vec<(&'static str, f32)>,
    /// Oddeľovače (y).
    oddelovace: Vec<f32>,
    /// Riadok s rozmerom (y základnej čiary).
    y_rozmeru: f32,
}

/// Ďalšie y po nadpise sekcie.
fn po_nadpise(y: f32) -> f32 {
    y + NADPIS.velkost + 14.0
}

/// Rozloží panel s ľavým horným rohom (`x`, `y`) a výškou `vyska` (okno je vysoké aspoň na Svetlo a Veľkosť).
pub fn rozloz(pismo: &Pismo, x: f32, y: f32, vyska: f32) -> Rozlozenie {
    let (sx, w) = (x + OKRAJ, PANEL - 2.0 * OKRAJ);
    let mut prvky = Vec::new();
    let mut nadpisy = Vec::new();
    let mut oddelovace = Vec::new();
    let mut yy = y + OKRAJ;
    nadpisy.push(("Svetlo", yy));
    let ow = pismo.sirka("Obnoviť", TEXT.velkost, TEXT.hrubka);
    prvky.push((PrvokPanela::Obnovit, [sx + w - ow - 6.0, yy - 4.0, ow + 6.0, NADPIS.velkost + 10.0]));
    yy = po_nadpise(yy);
    for s in Svetlo::VSETKY {
        prvky.push((PrvokPanela::Posuvnik(s), [sx, yy, w, 36.0]));
        yy += RIADOK;
    }
    yy -= 8.0;
    oddelovace.push(yy + 16.0);
    yy += 33.0;
    nadpisy.push(("Veľkosť", yy));
    yy = po_nadpise(yy);
    let y_rozmeru = yy + 11.0;
    yy += 22.0;
    let zw = pismo.sirka("Zmenšiť na polovicu", TLACIDLO_REZ.velkost, TLACIDLO_REZ.hrubka) + 32.0;
    prvky.push((PrvokPanela::Zmensit, [sx, yy, zw, TLACIDLO_MALE]));
    Rozlozenie { x, y, vyska, prvky, nadpisy, oddelovace, y_rozmeru }
}

impl Rozlozenie {
    /// Prvok na bode.
    pub fn na_bode(&self, x: f32, y: f32) -> Option<PrvokPanela> {
        self.prvky
            .iter()
            .find(|(_, [px, py, pw, ph])| x >= *px && x < px + pw && y >= *py && y < py + ph)
            .map(|(p, _)| *p)
    }

    /// Je bod v paneli?
    pub fn obsahuje(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && y < self.y + self.vyska
    }

    fn obdlznik(&self, p: PrvokPanela) -> Option<[f32; 4]> {
        self.prvky.iter().find(|(q, _)| *q == p).map(|(_, o)| *o)
    }

    /// Poloha posuvníka −1…1 pre bod `x`.
    pub fn poloha_z_x(&self, s: Svetlo, x: f32) -> f32 {
        let Some([sx, _, w, _]) = self.obdlznik(PrvokPanela::Posuvnik(s)) else { return 0.0 };
        ((x - sx) / w * 2.0 - 1.0).clamp(-1.0, 1.0)
    }

    /// Bod na stope posuvníka pre polohu −1…1 (stred stopy na výšku).
    pub fn bod_polohy(&self, s: Svetlo, v: f32) -> Option<(f32, f32)> {
        let [sx, sy, w, _] = self.obdlznik(PrvokPanela::Posuvnik(s))?;
        Some((sx + (v.clamp(-1.0, 1.0) + 1.0) / 2.0 * w, sy + 26.0))
    }

    /// Stred prvku.
    pub fn stred(&self, p: PrvokPanela) -> Option<(f32, f32)> {
        let [x, y, w, h] = self.obdlznik(p)?;
        Some((x + w / 2.0, y + h / 2.0))
    }
}

/// Stav panela na kreslenie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StavPanela {
    /// Súhrn svetla (jas, kontrast, gama).
    pub svetlo: (f32, f32, f32),
    /// Je čo upravovať (obraz načítaný, nie je orezanie).
    pub aktivny: bool,
    pub rozmer: Option<(usize, usize)>,
    pub pod_mysou: Option<PrvokPanela>,
    /// Ťahaný posuvník.
    pub tah: Option<Svetlo>,
}

/// Nakreslí panel.
pub fn kresli(k: &mut Kreslic, t: &Tema, r: &Rozlozenie, s: &StavPanela) {
    let (sx, w) = (r.x + OKRAJ, PANEL - 2.0 * OKRAJ);
    k.obdlznik(r.x, r.y, PANEL, r.vyska, 0.0, t.plocha);
    k.obdlznik(r.x, r.y, 1.0, r.vyska, 0.0, t.okraj);
    for &(n, y) in &r.nadpisy {
        k.text(n, sx, y + NADPIS.velkost, NADPIS, t.text);
    }
    for &y in &r.oddelovace {
        k.obdlznik(sx, y, w, 1.0, 0.0, t.okraj);
    }
    let neutralne = s.svetlo == (0.0, 1.0, 1.0);
    for &(p, [x, y, pw, ph]) in &r.prvky {
        let stav = |aktivny: bool| {
            if !aktivny {
                Stav::Vypnuty
            } else if s.pod_mysou == Some(p) {
                Stav::PodMysou
            } else {
                Stav::Bezny
            }
        };
        match p {
            PrvokPanela::Obnovit => {
                let a = s.aktivny && !neutralne;
                let f = match stav(a) {
                    Stav::Vypnuty => t.text_vypnuty,
                    Stav::PodMysou => t.akcent_pod_mysou,
                    _ => t.akcent_v_texte,
                };
                if s.pod_mysou == Some(p) && a {
                    k.obdlznik(x, y + ph - 3.0, pw - 6.0, 1.0, 0.0, f);
                }
                k.text_vpravo("Obnoviť", x + pw, r.nadpisy[0].1 + NADPIS.velkost, TEXT, f);
            }
            PrvokPanela::Posuvnik(sv) => {
                let h = sv.z(s.svetlo);
                let st = if s.tah == Some(sv) && s.aktivny { Stav::Stlaceny } else { stav(s.aktivny) };
                prvky::posuvnik(k, t, st, x, y, pw, sv.meno(), &sv.text(h), sv.poloha(h), true);
            }
            PrvokPanela::Zmensit => {
                if let Some((rw, rh)) = s.rozmer {
                    k.cisla(&format!("{rw} × {rh} bodov"), sx, r.y_rozmeru, POPIS, t.text_druhy);
                }
                prvky::tlacidlo(
                    k,
                    t,
                    Druh::Druhe,
                    stav(s.aktivny),
                    false,
                    x,
                    y,
                    ph,
                    None,
                    Some("Zmenšiť na polovicu"),
                );
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn hodnoty_posuvnikov() {
        // jas: krok klávesu 0,05 = 5 %; poloha a späť zaokrúhlene na 1 %
        let j = Svetlo::Jas;
        assert_eq!(j.text(0.12), "+12");
        assert_eq!(j.text(-0.06), "\u{2212}6");
        assert_eq!(j.hodnota(j.poloha(0.05)), 0.05);
        let k = Svetlo::Kontrast;
        assert_eq!(k.text(1.21), "+21");
        assert_eq!(k.text(1.0), "0");
        assert!((k.poloha(2.0) - 1.0).abs() < 1e-6 && (k.poloha(0.5) + 1.0).abs() < 1e-6);
        assert_eq!(k.hodnota(k.poloha(1.1)), 1.1);
        assert_eq!(k.rozdiel(1.1, 1.21).1, 1.21 / 1.1);
        assert_eq!(j.rozdiel(0.05, 0.1), (0.05, 1.0, 1.0));
    }

    #[test]
    fn rozlozenie_a_zasah() {
        let p = Pismo::stonka();
        let r = rozloz(&p, 1120.0, 52.0, 848.0);
        for s in Svetlo::VSETKY {
            let (x, y) = r.bod_polohy(s, 0.25).unwrap();
            assert_eq!(r.na_bode(x, y), Some(PrvokPanela::Posuvnik(s)));
            assert!((r.poloha_z_x(s, x) - 0.25).abs() < 1e-5);
        }
        let (x, y) = r.stred(PrvokPanela::Zmensit).unwrap();
        assert_eq!(r.na_bode(x, y), Some(PrvokPanela::Zmensit));
        let (x, y) = r.stred(PrvokPanela::Obnovit).unwrap();
        assert_eq!(r.na_bode(x, y), Some(PrvokPanela::Obnovit));
        assert!(r.obsahuje(1121.0, 60.0) && !r.obsahuje(1100.0, 60.0));
        // všetko v paneli: okraj 20 bodov
        for (_, [x, _, w, _]) in &r.prvky {
            assert!(*x >= 1140.0 && x + w <= 1420.0 + 0.01);
        }
    }
}

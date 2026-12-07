//! Pravý panel úprav (variant A návrhu `vzhlad/navrh/varianty/pohlad_a.png`, C2 F1): Histogram; Svetlo –
//! posuvníky jasu, kontrastu a gamy s Obnoviť; Veľkosť – rozmer a zmenšenie na polovicu; Hodnotenie a Kľúčové
//! slová (do súboru XMP vedľa fotky); Údaje. Jedno rozloženie pre kreslenie aj zásah myšou; v nízkom okne
//! vypadnú najprv Údaje, potom Histogram.
//!
//! **Posuvníky** ukazujú súhrn bodových úprav histórie (súčet jasu, súčin kontrastu a gamy – `Historia::svetlo`).
//! Kliknutie alebo ťahanie pridá jeden krok histórie s rozdielom k novej hodnote (späť ho vráti celý), hodnoty sú
//! zaokrúhlené na 1 %. Klávesy J, K, G pridávajú kroky ako doteraz.

use crate::orezanie::Pomer;
use crate::panel::PrvokMeta;
use orchidea_pismo::Pismo;
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{
    NADPIS, PANEL, POLE, POPIS, R, STITOK, TEXT, TEXT_SILNY, TLACIDLO, TLACIDLO_MALE, TLACIDLO_REZ,
};
use orchidea_vzhlad::prvky::{self, Druh, Stav};
use orchidea_vzhlad::tema::Tema;

/// Šírka panela v bodoch (`miery::PANEL`).
pub const SIRKA: usize = PANEL as usize;
/// Okraj obsahu panela.
const OKRAJ: f32 = 20.0;
/// Výška riadku posuvníka (posuvník má 36 bodov).
const RIADOK: f32 = 42.0;
/// Najväčší jas na posuvníku (posun kódovanej hodnoty 0–1).
const JAS_MAX: f32 = 0.5;
/// Výška histogramu.
const HISTOGRAM: f32 = 96.0;
/// Rozstup hviezdičiek hodnotenia.
const HVIEZDA: f32 = 28.0;
/// Najviac riadkov štítkov kľúčových slov.
const RIADKOV_STITKOV: usize = 3;
/// Výška riadku údajov.
const RIADOK_UDAJOV: f32 = 22.0;

/// Posuvník Svetla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Svetlo {
    Jas,
    Kontrast,
    Gama,
    /// V2: sýtosť farieb (0 = sivá … 2×)
    Sytost,
    /// V2: teplota farby – vyváženie bielej (−1 chladnejšie … +1 teplejšie), stav
    Teplota,
}

/// Súhrn posuvníkov Svetla: (jas, kontrast, gama, sýtosť, teplota); neutrálny je [`SVETLO_NEUTRALNE`].
pub type SuhrnSvetla = (f32, f32, f32, f32, f32);

/// Súhrn bez úprav.
pub const SVETLO_NEUTRALNE: SuhrnSvetla = (0.0, 1.0, 1.0, 1.0, 0.0);

impl Svetlo {
    pub const VSETKY: [Svetlo; 5] =
        [Svetlo::Jas, Svetlo::Kontrast, Svetlo::Gama, Svetlo::Sytost, Svetlo::Teplota];
    /// Posuvníky v najnižšom okne (farba – Sýtosť a Teplota – len klávesmi S a W).
    pub const ZAKLADNE: [Svetlo; 3] = [Svetlo::Jas, Svetlo::Kontrast, Svetlo::Gama];

    pub fn meno(self) -> &'static str {
        match self {
            Svetlo::Jas => "Jas",
            Svetlo::Kontrast => "Kontrast",
            Svetlo::Gama => "Gama",
            Svetlo::Sytost => "Sýtosť",
            Svetlo::Teplota => "Teplota",
        }
    }

    /// Hodnota súhrnu `(jas, kontrast, gama, sýtosť, teplota)`.
    pub fn z(self, s: SuhrnSvetla) -> f32 {
        match self {
            Svetlo::Jas => s.0,
            Svetlo::Kontrast => s.1,
            Svetlo::Gama => s.2,
            Svetlo::Sytost => s.3,
            Svetlo::Teplota => s.4,
        }
    }

    /// Poloha posuvníka −1…1 pre hodnotu (jas lineárne, kontrast a gama v dvojkovom logaritme: 0,5× … 2×,
    /// sýtosť lineárne 0 … 2×).
    pub fn poloha(self, h: f32) -> f32 {
        match self {
            Svetlo::Jas => h / JAS_MAX,
            Svetlo::Sytost => h - 1.0,
            Svetlo::Teplota => h,
            _ => h.max(1e-6).log2(),
        }
        .clamp(-1.0, 1.0)
    }

    /// Hodnota pre polohu −1…1, zaokrúhlená na 1 %.
    pub fn hodnota(self, v: f32) -> f32 {
        let v = v.clamp(-1.0, 1.0);
        match self {
            Svetlo::Jas => (v * JAS_MAX * 100.0).round() / 100.0,
            Svetlo::Sytost => ((1.0 + v) * 100.0).round() / 100.0,
            Svetlo::Teplota => (v * 100.0).round() / 100.0,
            _ => (v.exp2() * 100.0).round() / 100.0,
        }
    }

    /// Text hodnoty v percentách so znamienkom (mínus U+2212).
    pub fn text(self, h: f32) -> String {
        let n = match self {
            Svetlo::Jas | Svetlo::Teplota => (h * 100.0).round(),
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
            (Svetlo::Sytost, true) => h + 0.1,
            (Svetlo::Sytost, false) => (h - 0.1).max(0.0),
            (Svetlo::Teplota, true) => (h + 0.1).min(1.0),
            (Svetlo::Teplota, false) => (h - 0.1).max(-1.0),
            (_, true) => h * 1.1,
            (_, false) => h / 1.1,
        }
    }

    /// Úprava, ktorá zmení hodnotu `od` na `na` (ostatné zložky ostanú): bodová pre jas, kontrast a gamu, sýtosť
    /// násobkom (zo sivej – sýtosť 0 – sa farba vrátiť nedá, len krokom späť alebo Obnoviť).
    pub fn rozdiel(self, od: f32, na: f32) -> crate::upravy::Uprava {
        use crate::upravy::Uprava;
        let b = |jas, kontrast, gama| Uprava::Bodova { jas, kontrast, gama };
        match self {
            Svetlo::Jas => b(na - od, 1.0, 1.0),
            Svetlo::Kontrast => b(0.0, na / od.max(1e-6), 1.0),
            Svetlo::Gama => b(0.0, 1.0, na / od.max(1e-6)),
            Svetlo::Sytost => Uprava::Sytost { nasobok: if od > 1e-3 { na / od } else { 1.0 } },
            // teplota je stav – nová poloha, nie rozdiel
            Svetlo::Teplota => Uprava::Teplota { poloha: na },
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
    /// Pole šírky alebo výšky obrazu (písanie čísla → kvalitné zmenšenie, pomer strán ostáva).
    Rozmer(Strana),
    /// Reťaz medzi šírkou a výškou (pomer strán je vždy zachovaný).
    Retaz,
    /// Hviezdička 1–5.
    Hviezda(i8),
    /// Štítok kľúčového slova (poradie medzi zobrazenými; `usize::MAX` = „+N“ ďalších).
    Kluc(usize),
    /// Odobrať kľúčové slovo (× v štítku).
    Odober(usize),
    /// Pridať kľúčové slovo.
    Pridaj,
    /// Pole na písanie nového slova.
    Vstup,
    /// Pomer strán orezania.
    Pomer(Pomer),
    /// Orezanie na šírku / na výšku.
    NaSirku,
    NaVysku,
    /// Pole šírky alebo výšky výberu orezania (písanie čísla).
    RozmerVyberu(Strana),
    /// Orezať na výber (hlavná akcia panela orezania).
    OrezPotvrd,
    /// Zrušiť orezanie.
    OrezZrus,
}

/// Strana obrazu v poli Veľkosti.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Strana {
    Sirka,
    Vyska,
}

/// Pomery strán v paneli orezania (text štítku).
pub const POMERY: [(Pomer, &str); 6] = [
    (Pomer::Volny, "Voľný"),
    (Pomer::Povodny, "Pôvodný"),
    (Pomer::Stvorec, "1:1"),
    (Pomer::P4x3, "4:3"),
    (Pomer::P3x2, "3:2"),
    (Pomer::P16x9, "16:9"),
];

/// Klávesy a myš v paneli orezania.
const KLAVESY_OREZANIA: [(&str, &str); 4] = [
    ("Nakresliť výber", "ťahať ľavým"),
    ("Posunúť fotku", "ťahať pravým"),
    ("Orezať", "Enter"),
    ("Zrušiť", "Esc"),
];

impl PrvokPanela {
    /// Stále meno (skúšky, samotest okna).
    pub fn id(self) -> &'static str {
        match self {
            PrvokPanela::Obnovit => "obnovit_svetlo",
            PrvokPanela::Posuvnik(Svetlo::Jas) => "jas",
            PrvokPanela::Posuvnik(Svetlo::Kontrast) => "kontrast",
            PrvokPanela::Posuvnik(Svetlo::Gama) => "gama",
            PrvokPanela::Posuvnik(Svetlo::Sytost) => "sytost",
            PrvokPanela::Posuvnik(Svetlo::Teplota) => "teplota",
            PrvokPanela::Zmensit => "zmensit",
            PrvokPanela::Rozmer(Strana::Sirka) => "rozmer_sirka",
            PrvokPanela::Rozmer(Strana::Vyska) => "rozmer_vyska",
            PrvokPanela::Retaz => "retaz",
            PrvokPanela::Hviezda(-1) => "odmietnut",
            PrvokPanela::Hviezda(_) => "hviezda",
            PrvokPanela::Kluc(_) => "kluc",
            PrvokPanela::Odober(_) => "odober",
            PrvokPanela::Pridaj => "pridaj",
            PrvokPanela::Vstup => "vstup",
            PrvokPanela::Pomer(Pomer::Volny) => "orez_volny",
            PrvokPanela::Pomer(Pomer::Povodny) => "orez_povodny",
            PrvokPanela::Pomer(Pomer::Stvorec) => "orez_1x1",
            PrvokPanela::Pomer(Pomer::P4x3) => "orez_4x3",
            PrvokPanela::Pomer(Pomer::P3x2) => "orez_3x2",
            PrvokPanela::Pomer(Pomer::P16x9) => "orez_16x9",
            PrvokPanela::NaSirku => "orez_na_sirku",
            PrvokPanela::NaVysku => "orez_na_vysku",
            PrvokPanela::RozmerVyberu(Strana::Sirka) => "orez_sirka",
            PrvokPanela::RozmerVyberu(Strana::Vyska) => "orez_vyska",
            PrvokPanela::OrezPotvrd => "orez_potvrd",
            PrvokPanela::OrezZrus => "orez_zrus",
        }
    }

    /// Prvok riadku hodnotenia s rovnakým účinkom (hodnotenie a kľúčové slová).
    pub fn ako_meta(self) -> Option<PrvokMeta> {
        match self {
            PrvokPanela::Hviezda(n) => Some(PrvokMeta::Hviezda(n)),
            PrvokPanela::Kluc(i) => Some(PrvokMeta::Kluc(i)),
            PrvokPanela::Odober(i) => Some(PrvokMeta::Odober(i)),
            PrvokPanela::Pridaj => Some(PrvokMeta::Pridaj),
            PrvokPanela::Vstup => Some(PrvokMeta::Vstup),
            _ => None,
        }
    }

    /// Prvok panela pre prvok riadku hodnotenia.
    pub fn z_meta(m: PrvokMeta) -> PrvokPanela {
        match m {
            PrvokMeta::Hviezda(n) => PrvokPanela::Hviezda(n),
            PrvokMeta::Kluc(i) => PrvokPanela::Kluc(i),
            PrvokMeta::Odober(i) => PrvokPanela::Odober(i),
            PrvokMeta::Pridaj => PrvokPanela::Pridaj,
            PrvokMeta::Vstup => PrvokPanela::Vstup,
        }
    }

    /// Bublina (prvky hodnotenia a kľúčových slov majú bublinu z `panel::tip_meta`).
    pub fn tip(self) -> (&'static str, Option<&'static str>) {
        match self {
            PrvokPanela::Hviezda(_)
            | PrvokPanela::Kluc(_)
            | PrvokPanela::Odober(_)
            | PrvokPanela::Pridaj
            | PrvokPanela::Vstup => ("", None),
            PrvokPanela::Obnovit => ("Vrátiť jas, kontrast, gamu, sýtosť a teplotu na pôvodné", None),
            PrvokPanela::Posuvnik(Svetlo::Jas) => ("Jas – ťahajte alebo kliknite", Some("J, Shift+J")),
            PrvokPanela::Posuvnik(Svetlo::Kontrast) => {
                ("Kontrast – ťahajte alebo kliknite", Some("K, Shift+K"))
            }
            PrvokPanela::Posuvnik(Svetlo::Gama) => ("Gama – stredné tóny", Some("G, Shift+G")),
            PrvokPanela::Posuvnik(Svetlo::Sytost) => {
                ("Sýtosť farieb – vľavo sivá, vpravo 2×", Some("S, Shift+S"))
            }
            PrvokPanela::Posuvnik(Svetlo::Teplota) => {
                ("Teplota farby – vľavo chladnejšie, vpravo teplejšie", Some("W, Shift+W"))
            }
            PrvokPanela::Zmensit => ("Zmenšiť na polovicu – kvalitné zmenšenie", Some("Z")),
            PrvokPanela::Rozmer(_) => ("Napíšte menší rozmer – Enter zmenší, Esc zruší", None),
            PrvokPanela::Retaz => ("Pomer strán ostáva zachovaný", None),
            PrvokPanela::Pomer(Pomer::Volny) => ("Ľubovoľný pomer strán", None),
            PrvokPanela::Pomer(Pomer::Povodny) => ("Pomer strán celej fotky – znova = na výšku", None),
            PrvokPanela::Pomer(_) => ("Pevný pomer strán – znova kliknúť = na výšku", None),
            PrvokPanela::NaSirku => ("Výber na šírku", None),
            PrvokPanela::NaVysku => ("Výber na výšku", None),
            PrvokPanela::RozmerVyberu(_) => ("Napíšte rozmer výberu – Enter ho nastaví, Esc zruší", None),
            PrvokPanela::OrezPotvrd => ("Orezať na výber", Some("Enter")),
            PrvokPanela::OrezZrus => ("Zrušiť orezanie, obraz ostane", Some("Esc")),
        }
    }
}

/// Obsah panela, od ktorého závisí rozloženie.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Obsah<'a> {
    /// Je vybraná fotka (sekcie Hodnotenie a Kľúčové slová).
    pub fotka: bool,
    /// Zobrazené kľúčové slová.
    pub kluce: &'a [String],
    /// Píše sa nové slovo.
    pub vstup: Option<&'a str>,
    /// Riadky údajov (meno, hodnota).
    pub udaje: &'a [(String, String)],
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
    /// Obdĺžnik histogramu.
    pub histogram: Option<[f32; 4]>,
    /// Texty štítkov (prvok `Kluc(i)` → text).
    stitky: Vec<String>,
    /// Pod štítkami (y) – správa o chybe zápisu XMP.
    y_pod_stitkami: f32,
    /// Údaje (y základnej čiary prvého riadku, počet riadkov).
    udaje: Option<(f32, usize)>,
    /// Panel orezania: rozmer výberu (y polí), bezstratovo (y), klávesy (y základnej čiary prvého riadku).
    orezanie: Option<(f32, Option<f32>, f32)>,
}

/// Ďalšie y po nadpise sekcie.
fn po_nadpise(y: f32) -> f32 {
    y + NADPIS.velkost + 14.0
}

/// Šírka štítku kľúčového slova s × (text, okraje a miesto na ×).
fn sirka_stitku(pismo: &Pismo, t: &str) -> f32 {
    pismo.sirka(t, TEXT.velkost, TEXT.hrubka) + 12.0 + 30.0
}

/// Rozloží panel s ľavým horným rohom (`x`, `y`) a výškou `vyska`. V nízkom okne vypadnú Údaje, potom Histogram.
pub fn rozloz(pismo: &Pismo, x: f32, y: f32, vyska: f32, o: &Obsah) -> Rozlozenie {
    let mut r = rozloz_s(pismo, x, y, vyska, o, true, true, true, true);
    // v nízkom okne vypadnú Údaje, Histogram, posuvníky farby (Sýtosť, Teplota – ostanú klávesy S, W), napokon polia
    // rozmeru (ostane Zmenšiť na polovicu)
    for (h, u, p, f) in [
        (true, false, true, true),
        (false, false, true, true),
        (false, false, true, false),
        (false, false, false, false),
    ] {
        if r.dolu() <= y + vyska - OKRAJ {
            break;
        }
        r = rozloz_s(pismo, x, y, vyska, o, h, u, p, f);
    }
    r
}

/// Rozloženie s voliteľnými časťami: histogram, údaje, polia rozmeru (bez nich len Zmenšiť na polovicu).
#[allow(clippy::too_many_arguments)]
fn rozloz_s(
    pismo: &Pismo,
    x: f32,
    y: f32,
    vyska: f32,
    o: &Obsah,
    histogram: bool,
    udaje: bool,
    polia: bool,
    farba: bool,
) -> Rozlozenie {
    let (sx, w) = (x + OKRAJ, PANEL - 2.0 * OKRAJ);
    let mut r = Rozlozenie {
        x,
        y,
        vyska,
        prvky: Vec::new(),
        nadpisy: Vec::new(),
        oddelovace: Vec::new(),
        y_rozmeru: 0.0,
        histogram: None,
        stitky: Vec::new(),
        y_pod_stitkami: 0.0,
        udaje: None,
        orezanie: None,
    };
    let mut yy = y + OKRAJ;
    let oddel = |r: &mut Rozlozenie, yy: f32| {
        r.oddelovace.push(yy + 16.0);
        yy + 33.0
    };
    if histogram {
        r.nadpisy.push(("Histogram", yy));
        yy = po_nadpise(yy);
        r.histogram = Some([sx, yy, w, HISTOGRAM]);
        yy = oddel(&mut r, yy + HISTOGRAM);
    }
    r.nadpisy.push(("Svetlo", yy));
    let ow = pismo.sirka("Obnoviť", TEXT.velkost, TEXT.hrubka);
    r.prvky.push((PrvokPanela::Obnovit, [sx + w - ow - 6.0, yy - 4.0, ow + 6.0, NADPIS.velkost + 10.0]));
    yy = po_nadpise(yy);
    let posuvniky: &[Svetlo] = if farba { &Svetlo::VSETKY } else { &Svetlo::ZAKLADNE };
    for &s in posuvniky {
        r.prvky.push((PrvokPanela::Posuvnik(s), [sx, yy, w, 36.0]));
        yy += RIADOK;
    }
    yy = oddel(&mut r, yy - 8.0);
    r.nadpisy.push(("Veľkosť", yy));
    yy = po_nadpise(yy);
    // šírka a výška s reťazou medzi nimi (návrh B16), popisy nad poľami
    if polia {
        r.y_rozmeru = yy + 11.0;
        let pw = (w - 2.0 * 6.0 - POLE) / 2.0;
        r.prvky.push((PrvokPanela::Rozmer(Strana::Sirka), [sx, yy + 18.0, pw, POLE]));
        r.prvky.push((PrvokPanela::Retaz, [sx + pw + 6.0, yy + 18.0, POLE, POLE]));
        r.prvky.push((PrvokPanela::Rozmer(Strana::Vyska), [sx + pw + 12.0 + POLE, yy + 18.0, pw, POLE]));
        yy += 18.0 + POLE + 12.0;
    }
    let zw = pismo.sirka("Zmenšiť na polovicu", TLACIDLO_REZ.velkost, TLACIDLO_REZ.hrubka) + 32.0;
    r.prvky.push((PrvokPanela::Zmensit, [sx, yy, zw, TLACIDLO_MALE]));
    yy += TLACIDLO_MALE;
    if o.fotka {
        yy = oddel(&mut r, yy);
        r.nadpisy.push(("Hodnotenie", yy));
        yy = po_nadpise(yy);
        for n in 1..=5 {
            r.prvky.push((
                PrvokPanela::Hviezda(n),
                [sx + (n - 1) as f32 * HVIEZDA - 4.0, yy - 4.0, HVIEZDA, HVIEZDA],
            ));
        }
        // odmietnuť fotku (hodnotenie −1) – za hviezdičkami s medzerou
        r.prvky
            .push((PrvokPanela::Hviezda(-1), [sx + 5.0 * HVIEZDA + 12.0 - 4.0, yy - 4.0, HVIEZDA, HVIEZDA]));
        yy += 20.0 + 16.0;
        r.nadpisy.push(("Kľúčové slová", yy));
        yy = po_nadpise(yy);
        // štítky po riadkoch; pole na písanie alebo „+ pridať“ má prednosť pred ďalšími slovami
        let koncove = match o.vstup {
            Some(_) => (PrvokPanela::Vstup, w),
            None => (PrvokPanela::Pridaj, pismo.sirka("+ pridať", TEXT.velkost, TEXT.hrubka) + 24.0),
        };
        let (mut cx, mut riadok) = (sx, 0usize);
        let mut vynechane = 0;
        for (i, k) in o.kluce.iter().enumerate() {
            let kw = sirka_stitku(pismo, k).min(w);
            if cx + kw > sx + w + 0.01 {
                cx = sx;
                riadok += 1;
            }
            // posledný riadok: za slovom musí ostať miesto na „+N“ a koncový prvok
            let rezerva =
                if riadok + 1 == RIADKOV_STITKOV { 8.0 + 40.0 + 8.0 + koncove.1.min(w) } else { 0.0 };
            if riadok >= RIADKOV_STITKOV || (riadok + 1 == RIADKOV_STITKOV && cx + kw + rezerva > sx + w) {
                vynechane = o.kluce.len() - i;
                break;
            }
            let sy = yy + riadok as f32 * (STITOK + 8.0);
            r.prvky.push((PrvokPanela::Kluc(i), [cx, sy, kw - 24.0, STITOK]));
            r.prvky.push((PrvokPanela::Odober(i), [cx + kw - 24.0, sy, 24.0, STITOK]));
            r.stitky.push(k.clone());
            cx += kw + 8.0;
        }
        if vynechane > 0 {
            let t = format!("+{vynechane}");
            let tw = pismo.sirka(&t, TEXT.velkost, TEXT.hrubka) + 8.0;
            if cx + tw > sx + w {
                cx = sx;
                riadok += 1;
            }
            let sy = yy + riadok as f32 * (STITOK + 8.0);
            r.prvky.push((PrvokPanela::Kluc(usize::MAX), [cx, sy, tw, STITOK]));
            r.stitky.push(t);
            cx += tw + 8.0;
        }
        let kh = if koncove.0 == PrvokPanela::Vstup { POLE } else { STITOK };
        if cx > sx && cx + koncove.1 > sx + w + 0.01 {
            cx = sx;
            riadok += 1;
        }
        let sy = yy + riadok as f32 * (STITOK + 8.0);
        r.prvky.push((koncove.0, [cx, sy, koncove.1, kh]));
        yy = sy + kh;
        r.y_pod_stitkami = yy;
    }
    if udaje && !o.udaje.is_empty() {
        yy = oddel(&mut r, yy);
        r.nadpisy.push(("Údaje", yy));
        yy = po_nadpise(yy);
        r.udaje = Some((yy + 12.0, o.udaje.len()));
    }
    r
}

/// Rozloží panel orezania (variant A, `pohlad_a_orezanie.png`): pomer strán, rozmer výberu, bezstratovo pri JPEG,
/// Orezať a Zrušiť, klávesy.
pub fn rozloz_orezanie(pismo: &Pismo, x: f32, y: f32, vyska: f32, bezstratovo: bool) -> Rozlozenie {
    let (sx, w) = (x + OKRAJ, PANEL - 2.0 * OKRAJ);
    let mut r = Rozlozenie {
        x,
        y,
        vyska,
        prvky: Vec::new(),
        nadpisy: Vec::new(),
        oddelovace: Vec::new(),
        y_rozmeru: 0.0,
        histogram: None,
        stitky: Vec::new(),
        y_pod_stitkami: 0.0,
        udaje: None,
        orezanie: None,
    };
    let mut yy = y + OKRAJ;
    r.nadpisy.push(("Pomer strán", yy));
    r.prvky.push((
        PrvokPanela::NaSirku,
        [sx + w - 2.0 * TLACIDLO_MALE - 4.0, yy - 7.0, TLACIDLO_MALE, TLACIDLO_MALE],
    ));
    r.prvky.push((PrvokPanela::NaVysku, [sx + w - TLACIDLO_MALE, yy - 7.0, TLACIDLO_MALE, TLACIDLO_MALE]));
    yy = po_nadpise(yy);
    let mut cx = sx;
    for (p, t) in POMERY {
        let tw = pismo.sirka(t, TEXT.velkost, TEXT.hrubka) + 24.0;
        if cx + tw > sx + w + 0.01 {
            cx = sx;
            yy += STITOK + 6.0;
        }
        r.prvky.push((PrvokPanela::Pomer(p), [cx, yy, tw, STITOK]));
        cx += tw + 6.0;
    }
    yy += STITOK;
    r.oddelovace.push(yy + 16.0);
    yy += 33.0;
    r.nadpisy.push(("Rozmer výberu", yy));
    yy = po_nadpise(yy);
    let y_poli = yy;
    let pw = (w - 2.0 * 6.0 - POLE) / 2.0;
    r.prvky.push((PrvokPanela::RozmerVyberu(Strana::Sirka), [sx, y_poli + 18.0, pw, POLE]));
    r.prvky
        .push((PrvokPanela::RozmerVyberu(Strana::Vyska), [sx + pw + 12.0 + POLE, y_poli + 18.0, pw, POLE]));
    yy += 18.0 + POLE;
    let y_bezstratovo = bezstratovo.then(|| {
        r.oddelovace.push(yy + 16.0);
        let b = yy + 33.0;
        yy = b + 36.0;
        b
    });
    yy += 20.0;
    let ow = pismo.sirka("Orezať", TLACIDLO_REZ.velkost, TLACIDLO_REZ.hrubka) + 32.0;
    let zw = pismo.sirka("Zrušiť", TLACIDLO_REZ.velkost, TLACIDLO_REZ.hrubka) + 32.0;
    r.prvky.push((PrvokPanela::OrezPotvrd, [sx, yy, ow, TLACIDLO]));
    r.prvky.push((PrvokPanela::OrezZrus, [sx + ow + 8.0, yy, zw, TLACIDLO]));
    yy += TLACIDLO + 28.0;
    r.orezanie = Some((y_poli, y_bezstratovo, yy));
    r
}

impl Rozlozenie {
    /// Spodný okraj obsahu.
    fn dolu(&self) -> f32 {
        let prvky = self.prvky.iter().map(|(_, [_, y, _, h])| y + h).fold(self.y, f32::max);
        let udaje = self.udaje.map_or(0.0, |(y, n)| y + (n as f32 - 1.0) * RIADOK_UDAJOV + 6.0);
        prvky.max(udaje)
    }

    /// Prvok na bode.
    pub fn na_bode(&self, x: f32, y: f32) -> Option<PrvokPanela> {
        self.prvky
            .iter()
            .find(|(p, [px, py, pw, ph])| {
                x >= *px && x < px + pw && y >= *py && y < py + ph && *p != PrvokPanela::Kluc(usize::MAX)
            })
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
pub struct StavPanela<'a> {
    /// Súhrn svetla (jas, kontrast, gama, sýtosť).
    pub svetlo: SuhrnSvetla,
    /// Je čo upravovať (obraz načítaný, nie je orezanie).
    pub aktivny: bool,
    pub rozmer: Option<(usize, usize)>,
    pub pod_mysou: Option<PrvokPanela>,
    /// Ťahaný posuvník.
    pub tah: Option<Svetlo>,
    /// Histogram (R, G, B po 64 košoch).
    pub histogram: Option<&'a [[u32; 64]; 3]>,
    pub hodnotenie: Option<i8>,
    /// Text písaného slova.
    pub vstup: Option<&'a str>,
    pub udaje: &'a [(String, String)],
    /// Chyba posledného zápisu XMP.
    pub chyba: Option<&'a str>,
    /// Písanie rozmeru: pole (`Rozmer` alebo `RozmerVyberu`) a doteraz napísané číslice.
    pub rozmer_vstup: Option<(PrvokPanela, &'a str)>,
    /// Režim orezania.
    pub orezanie: Option<StavOrezania>,
}

/// Stav orezania pre panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StavOrezania {
    pub pomer: Pomer,
    pub na_vysku: bool,
    /// Rozmer výberu v bodoch obrazu.
    pub rozmer: (usize, usize),
    /// Mriežka bezstratového orezania JPEG.
    pub mriezka: Option<(usize, usize)>,
    /// Výber nie je celý obraz (Orezať niečo urobí).
    pub potvrdit: bool,
}

/// Histogram v rámčeku: tri kanály cez seba (odmocnina počtu – vidno aj malé počty), štvrtiny.
fn kresli_histogram(k: &mut Kreslic, t: &Tema, [x, y, w, h]: [f32; 4], hist: Option<&[[u32; 64]; 3]>) {
    k.obdlznik(x, y, w, h, R, t.prvok);
    if let Some(hist) = hist {
        let max = hist.iter().flat_map(|h| h.iter()).copied().max().unwrap_or(1).max(1) as f32;
        let farby = [0xF0605D, 0x4FCB7E, 0x5B9BFF];
        let sb = (w - 16.0) / 64.0;
        for (i, hi) in hist.iter().enumerate() {
            for (j, &n) in hi.iter().enumerate() {
                let v = (n as f32 / max).sqrt() * (h - 16.0);
                let a = if t.tmava { 120.0 } else { 150.0 };
                k.obdlznik_a(x + 8.0 + j as f32 * sb, y + h - 8.0 - v, sb + 0.3, v, 0.0, farby[i], a);
            }
        }
    }
    for q in 1..4 {
        k.obdlznik_a(x + 8.0 + (w - 16.0) * q as f32 / 4.0, y + 8.0, 1.0, h - 16.0, 0.0, t.text_druhy, 40.0);
    }
}

/// Nakreslí panel.
pub fn kresli(k: &mut Kreslic, t: &Tema, r: &Rozlozenie, s: &StavPanela) {
    let (sx, w) = (r.x + OKRAJ, PANEL - 2.0 * OKRAJ);
    k.obdlznik(r.x, r.y, PANEL, r.vyska, 0.0, t.plocha);
    k.obdlznik(r.x, r.y, 1.0, r.vyska, 0.0, t.okraj);
    for &(n, y) in &r.nadpisy {
        k.text(n, sx, y + NADPIS.velkost, NADPIS, t.text);
    }
    if let (Some((y_poli, y_bez, y_klaves)), Some(o)) = (r.orezanie, s.orezanie) {
        // reťaz medzi šírkou a výškou výberu (zapnutá = pevný pomer strán); polia kreslia prvky
        let pw = (w - 2.0 * 6.0 - POLE) / 2.0;
        let pevny = o.pomer != Pomer::Volny;
        let (rx, ry) = (sx + pw + 6.0, y_poli + 18.0);
        prvky::tlacidlo(k, t, Druh::Ikona, Stav::Bezny, pevny, rx, ry, POLE, Some(Ikona::Retaz), None);
        if let (Some(yb), Some((mw, mh))) = (y_bez, o.mriezka) {
            k.text("Bezstratovo", sx, yb + 12.0, TEXT_SILNY, t.text);
            k.text(&format!("prichytí sa k mriežke {mw} × {mh}"), sx, yb + 28.0, POPIS, t.text_druhy);
            prvky::prepinac(k, t, Stav::Bezny, sx + w - 40.0, yb + 4.0, true);
        }
        for (i, (co, klaves)) in KLAVESY_OREZANIA.iter().enumerate() {
            let y = y_klaves + i as f32 * 24.0;
            k.text(co, sx, y, POPIS, t.text_druhy);
            let kw = k.sirka(klaves, POPIS) + 12.0;
            k.obdlznik(sx + w - kw, y - 13.0, kw, 18.0, 4.0, t.prvok_pod_mysou);
            k.text(klaves, sx + w - kw + 6.0, y, POPIS, t.text);
        }
    }
    if let Some(o) = r.histogram {
        k.text_vpravo("RGB", sx + w, o[1] - 14.0, TEXT, t.text_druhy);
        kresli_histogram(k, t, o, s.histogram);
    }
    if let (Some((y0, n)), true) = (r.udaje, !s.udaje.is_empty()) {
        for (i, (m, v)) in s.udaje.iter().take(n).enumerate() {
            let y = y0 + i as f32 * RIADOK_UDAJOV;
            let mw = k.text(m, sx, y, POPIS, t.text_druhy) - sx;
            let v = k.pismo.skrat(v, w - mw - 12.0, TEXT.velkost, TEXT.hrubka);
            k.cisla_vpravo(&v, sx + w, y, TEXT, t.text);
        }
    }
    if let Some(c) = s.chyba {
        let c = k.pismo.skrat(c, w, POPIS.velkost, POPIS.hrubka);
        k.text(&c, sx, r.y_pod_stitkami + 16.0, POPIS, t.chyba);
    }
    let nahlad = match s.pod_mysou {
        Some(PrvokPanela::Hviezda(n)) => Some(n),
        _ => None,
    };
    for &y in &r.oddelovace {
        k.obdlznik(sx, y, w, 1.0, 0.0, t.okraj);
    }
    let neutralne = s.svetlo == SVETLO_NEUTRALNE;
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
            PrvokPanela::Pomer(pm) => {
                let vybrany = s.orezanie.is_some_and(|o| o.pomer == pm);
                let text = POMERY.iter().find(|(q, _)| *q == pm).map_or("", |(_, t)| t);
                prvky::stitok(k, t, stav(true), x, y, text, vybrany, ph);
            }
            PrvokPanela::NaSirku | PrvokPanela::NaVysku => {
                let vysku = p == PrvokPanela::NaVysku;
                let o = s.orezanie;
                // štvorec ani voľný pomer nemajú orientáciu
                let aktivny = o.is_some_and(|o| !matches!(o.pomer, Pomer::Volny | Pomer::Stvorec));
                let vybrane = aktivny && o.is_some_and(|o| o.na_vysku == vysku);
                let ik = if vysku { Ikona::NaVysku } else { Ikona::NaSirku };
                prvky::tlacidlo(k, t, Druh::Ikona, stav(aktivny), vybrane, x, y, ph, Some(ik), None);
            }
            PrvokPanela::OrezPotvrd => {
                let a = s.orezanie.is_some_and(|o| o.potvrdit);
                prvky::tlacidlo(k, t, Druh::Hlavne, stav(a), false, x, y, ph, None, Some("Orezať"));
            }
            PrvokPanela::OrezZrus => {
                prvky::tlacidlo(k, t, Druh::Druhe, stav(true), false, x, y, ph, None, Some("Zrušiť"));
            }
            PrvokPanela::Hviezda(-1) => {
                // odmietnutá: znak zákazu vo farbe chyby (pod myšou svetlejší), inak obrys ako neobsadená hviezda
                let zapnute = nahlad.map_or(s.hodnotenie == Some(-1), |h| h == -1);
                let f = match (zapnute, nahlad.is_some()) {
                    (true, false) => t.chyba,
                    (true, true) => orchidea_pismo::zmiesaj(t.chyba, 0xFFFFFF, 70),
                    _ => t.okraj_silny,
                };
                k.ikona(Ikona::Odmietnut, x + 4.0, y + 4.0, 20.0, f);
            }
            PrvokPanela::Hviezda(n) => {
                let plna = nahlad.map_or(s.hodnotenie.unwrap_or(0) >= n, |h| h >= n);
                let (ik, f) = match (plna, nahlad.is_some()) {
                    (true, false) => (Ikona::Hviezda, t.hviezda),
                    (true, true) => (Ikona::Hviezda, orchidea_pismo::zmiesaj(t.hviezda, 0xFFFFFF, 70)),
                    _ => (Ikona::HviezdaPrazdna, t.okraj_silny),
                };
                k.ikona(ik, x + 4.0, y + 4.0, 20.0, f);
            }
            PrvokPanela::Kluc(usize::MAX) => {
                let i = r.prvky.iter().filter(|(q, _)| matches!(q, PrvokPanela::Kluc(_))).count() - 1;
                if let Some(text) = r.stitky.get(i) {
                    k.text(text, x + 4.0, zakladna_v_strede(y, ph, TEXT), TEXT, t.text_druhy);
                }
            }
            PrvokPanela::Kluc(i) => {
                // štítok aj s miestom na × (prvok Odober je jeho pravá časť)
                let f = if matches!(s.pod_mysou, Some(PrvokPanela::Kluc(j) | PrvokPanela::Odober(j)) if j == i)
                {
                    t.prvok_pod_mysou
                } else {
                    t.prvok
                };
                k.obdlznik(x, y, pw + 24.0, ph, ph / 2.0, f);
                if t.vysoky_kontrast {
                    k.ram_dnu(x, y, pw + 24.0, ph, ph / 2.0, 1.0, t.okraj_silny);
                }
                if let Some(text) = r.stitky.get(i) {
                    let text = k.pismo.skrat(text, pw - 18.0, TEXT.velkost, TEXT.hrubka);
                    k.text(&text, x + 12.0, zakladna_v_strede(y, ph, TEXT), TEXT, t.text);
                }
            }
            PrvokPanela::Odober(_) => {
                let f = if s.pod_mysou == Some(p) { t.chyba } else { t.text_druhy };
                k.ikona(Ikona::Zavriet, x + 2.0, y + (ph - 14.0) / 2.0, 14.0, f);
            }
            PrvokPanela::Pridaj => {
                if s.pod_mysou == Some(p) {
                    k.obdlznik(x, y, pw, ph, ph / 2.0, t.prvok_pod_mysou);
                }
                k.ram_dnu(x, y, pw, ph, ph / 2.0, 1.0, t.okraj_silny);
                k.text("+ pridať", x + 12.0, zakladna_v_strede(y, ph, TEXT), TEXT, t.text_druhy);
            }
            PrvokPanela::Vstup => {
                let text = k.pismo.skrat(s.vstup.unwrap_or(""), pw - 30.0, TEXT.velkost, TEXT.hrubka);
                prvky::pole(k, t, Stav::Zamerany, x, y, pw, &text, "");
            }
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
                // rovnaká základná čiara ako nadpis Svetlo (obdĺžnik siaha 4 body nad nadpis)
                k.text_vpravo("Obnoviť", x + pw, y + 4.0 + NADPIS.velkost, TEXT, f);
            }
            PrvokPanela::Posuvnik(sv) => {
                let h = sv.z(s.svetlo);
                let st = if s.tah == Some(sv) && s.aktivny { Stav::Stlaceny } else { stav(s.aktivny) };
                prvky::posuvnik(k, t, st, x, y, pw, sv.meno(), &sv.text(h), sv.poloha(h), true);
            }
            PrvokPanela::RozmerVyberu(strana) => {
                let popis = if strana == Strana::Sirka { "Šírka" } else { "Výška" };
                k.text(popis, x, y - 7.0, POPIS, t.text_druhy);
                let (hodnota, st) = match (s.rozmer_vstup, s.orezanie) {
                    (Some((q, text)), _) if q == p => (text.to_string(), Stav::Zamerany),
                    (_, Some(o)) => (
                        (if strana == Strana::Sirka { o.rozmer.0 } else { o.rozmer.1 }).to_string(),
                        stav(true),
                    ),
                    _ => (String::new(), Stav::Vypnuty),
                };
                prvky::pole(k, t, st, x, y, pw, &hodnota, "bodov");
            }
            PrvokPanela::Rozmer(strana) => {
                let popis = if strana == Strana::Sirka { "Šírka" } else { "Výška" };
                k.text(popis, x, r.y_rozmeru, POPIS, t.text_druhy);
                let (hodnota, st) = match (s.rozmer_vstup, s.rozmer) {
                    (Some((q, text)), _) if q == p => (text.to_string(), Stav::Zamerany),
                    (_, Some((rw, rh))) => {
                        ((if strana == Strana::Sirka { rw } else { rh }).to_string(), stav(s.aktivny))
                    }
                    _ => (String::new(), Stav::Vypnuty),
                };
                prvky::pole(k, t, st, x, y, pw, &hodnota, "bodov");
            }
            PrvokPanela::Retaz => {
                let st = if s.aktivny { Stav::Bezny } else { Stav::Vypnuty };
                prvky::tlacidlo(k, t, Druh::Ikona, st, true, x, y, ph, Some(Ikona::Retaz), None);
            }
            PrvokPanela::Zmensit => {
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
        use crate::upravy::Uprava;
        assert_eq!(k.rozdiel(1.1, 1.21), Uprava::Bodova { jas: 0.0, kontrast: 1.21 / 1.1, gama: 1.0 });
        assert_eq!(j.rozdiel(0.05, 0.1), Uprava::Bodova { jas: 0.05, kontrast: 1.0, gama: 1.0 });
        // sýtosť: lineárne 0 … 2×, násobok voči hodnote pred ťahaním
        let s = Svetlo::Sytost;
        assert_eq!((s.poloha(0.0), s.poloha(1.0), s.poloha(2.0)), (-1.0, 0.0, 1.0));
        assert_eq!(s.hodnota(s.poloha(1.3)), 1.3);
        assert_eq!(s.text(1.3), "+30");
        assert_eq!(s.rozdiel(0.5, 1.0), Uprava::Sytost { nasobok: 2.0 });
        // teplota: stav −1 … 1, nová poloha (nie rozdiel)
        let t = Svetlo::Teplota;
        assert_eq!((t.poloha(-1.0), t.poloha(0.0), t.poloha(0.4)), (-1.0, 0.0, 0.4));
        assert_eq!(t.text(0.25), "+25");
        assert_eq!(t.rozdiel(0.3, 0.0), Uprava::Teplota { poloha: 0.0 });
    }

    #[test]
    fn rozlozenie_a_zasah() {
        let p = Pismo::stonka();
        let kluce: Vec<String> = ["západ slnka", "hory", "jazero", "Tatry"].map(String::from).to_vec();
        let udaje = vec![("Rozmer".to_string(), "6000 × 4000 bodov".to_string())];
        let o = Obsah { fotka: true, kluce: &kluce, vstup: None, udaje: &udaje };
        let r = rozloz(&p, 1120.0, 52.0, 848.0, &o);
        assert!(r.histogram.is_some() && r.udaje.is_some());
        for s in Svetlo::VSETKY {
            let (x, y) = r.bod_polohy(s, 0.25).unwrap();
            assert_eq!(r.na_bode(x, y), Some(PrvokPanela::Posuvnik(s)));
            assert!((r.poloha_z_x(s, x) - 0.25).abs() < 1e-5);
        }
        for q in [
            PrvokPanela::Zmensit,
            PrvokPanela::Rozmer(Strana::Sirka),
            PrvokPanela::Rozmer(Strana::Vyska),
            PrvokPanela::Retaz,
            PrvokPanela::Obnovit,
            PrvokPanela::Hviezda(1),
            PrvokPanela::Hviezda(5),
            PrvokPanela::Kluc(3),
            PrvokPanela::Odober(0),
            PrvokPanela::Pridaj,
        ] {
            let (x, y) = r.stred(q).unwrap();
            assert_eq!(r.na_bode(x, y), Some(q), "{q:?}");
        }
        assert!(r.obsahuje(1121.0, 60.0) && !r.obsahuje(1100.0, 60.0));
        // všetko v paneli: okraj 20 bodov, nič sa neprekrýva
        for (i, (_, [x, y, w, h])) in r.prvky.iter().enumerate() {
            assert!(*x >= 1140.0 - 4.0 && x + w <= 1420.0 + 0.01, "{i}");
            for (_, [x2, y2, w2, h2]) in &r.prvky[i + 1..] {
                assert!(x + w <= *x2 || x2 + w2 <= *x || y + h <= *y2 || y2 + h2 <= *y, "prekryv {i}");
            }
        }
        assert!(r.dolu() <= 52.0 + 848.0 - OKRAJ);
        // nízke okno (600): vypadnú Údaje, potom Histogram; pole na písanie na celú šírku
        let o = Obsah { vstup: Some("nové"), ..o };
        let r = rozloz(&p, 480.0, 52.0, 548.0, &o);
        assert!(r.udaje.is_none() && r.dolu() <= 52.0 + 548.0 - OKRAJ);
        let (_, _, w, _) = r.obdlznik(PrvokPanela::Vstup).map(|[a, b, c, d]| (a, b, c, d)).unwrap();
        assert_eq!(w, PANEL - 2.0 * OKRAJ);
        // veľa slov: najviac tri riadky a „+N“
        let vela: Vec<String> = (0..30).map(|i| format!("slovo {i}")).collect();
        let r = rozloz(&p, 1120.0, 52.0, 848.0, &Obsah { kluce: &vela, vstup: None, ..o });
        assert!(r.prvky.iter().any(|(q, _)| *q == PrvokPanela::Kluc(usize::MAX)));
        let riadky: std::collections::BTreeSet<i32> = r
            .prvky
            .iter()
            .filter(|(q, _)| matches!(q, PrvokPanela::Kluc(_) | PrvokPanela::Pridaj))
            .map(|(_, [_, y, _, _])| *y as i32)
            .collect();
        assert!(riadky.len() <= RIADKOV_STITKOV, "{riadky:?}");
    }

    #[test]
    fn panel_orezania() {
        let p = Pismo::stonka();
        for bez in [false, true] {
            let r = rozloz_orezanie(&p, 1120.0, 52.0, 848.0, bez);
            for (q, _) in POMERY {
                let (x, y) = r.stred(PrvokPanela::Pomer(q)).unwrap();
                assert_eq!(r.na_bode(x, y), Some(PrvokPanela::Pomer(q)));
            }
            for q in [
                PrvokPanela::NaSirku,
                PrvokPanela::NaVysku,
                PrvokPanela::RozmerVyberu(Strana::Sirka),
                PrvokPanela::RozmerVyberu(Strana::Vyska),
                PrvokPanela::OrezPotvrd,
                PrvokPanela::OrezZrus,
            ] {
                let (x, y) = r.stred(q).unwrap();
                assert_eq!(r.na_bode(x, y), Some(q), "{q:?}");
                assert!(q.id().starts_with("orez_"));
            }
            for (i, (_, [x, y, w, h])) in r.prvky.iter().enumerate() {
                assert!(*x >= 1140.0 && x + w <= 1420.0 + 0.01, "{i}");
                for (_, [x2, y2, w2, h2]) in &r.prvky[i + 1..] {
                    assert!(x + w <= *x2 || x2 + w2 <= *x || y + h <= *y2 || y2 + h2 <= *y, "prekryv {i}");
                }
            }
        }
    }
}

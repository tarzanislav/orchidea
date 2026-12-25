//! **Riadok nápovedy** (posudok Fable 25. 12., bod 7; fronta C bod 1): jeden riadok dole na obrazovke TV – čo robia
//! tlačidlá diaľkového ovládača práve tu („OK prehrať · ☰ obľúbené · 4 hľadať“). Tlačidlo je nakreslené ako malá
//! klávesa ovládača (OK, Späť, Ponuka, šípky, číslice, farebné tlačidlá …), za ňou krátky popis.
//!
//! Texty prichádzajú zvonka (lokalizácia v balíku `tv`); tu sú len značky z tlačidiel ovládača („OK“, „CH“, „123“).
//! Položky sa kreslia zľava v poradí dôležitosti – čo sa nezmestí, vypadne celé od konca (nikdy nie orezaný popis).

use crate::kreslic::Kreslic;
use crate::miery::{Rez, StupnicaTv};
use crate::tema::Tema;
use orchidea_pismo::{DOLE, Farba, HORE};

/// Tlačidlo diaľkového ovládača v riadku nápovedy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tlacidlo {
    /// potvrdiť (OK)
    Ok,
    /// späť
    Spat,
    /// ponuka (☰ / Menu)
    Ponuka,
    /// všetky štyri šípky
    Sipky,
    /// ▲ ▼
    HoreDole,
    /// ◀ ▶
    VlavoVpravo,
    /// číslice 0–9
    Cislice,
    /// CH+ / CH− (o stranu)
    Strana,
    /// ▶ prehrať
    Prehrat,
    /// domov
    Domov,
    /// Info
    Info,
    /// farebné tlačidlo ovládača TV (H421)
    Farba(FarbaTlacidla),
}

/// Farebné tlačidlo ovládača TV (poradie na ovládači).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FarbaTlacidla {
    Cervena,
    Zelena,
    Zlta,
    Modra,
}

impl FarbaTlacidla {
    /// Farba bodky – sýte farby ovládačov TV, tmavšie tak, aby bodka bola viditeľná aj na svetlej téme.
    pub fn farba(self) -> Farba {
        match self {
            FarbaTlacidla::Cervena => 0xE03C3C,
            FarbaTlacidla::Zelena => 0x2EA84A,
            FarbaTlacidla::Zlta => 0xE6B81E,
            FarbaTlacidla::Modra => 0x2F6FD8,
        }
    }
}

/// Jedna položka riadku: tlačidlo (alebo dve, napr. ▲ ▼ a OK) a popis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Polozka<'a> {
    pub tlacidlo: Tlacidlo,
    pub text: &'a str,
}

impl<'a> Polozka<'a> {
    pub const fn nova(tlacidlo: Tlacidlo, text: &'a str) -> Polozka<'a> {
        Polozka { tlacidlo, text }
    }
}

/// Rez popisu v riadku nápovedy – popis stupnice (24 bodov pri referencii, rovnaký ako doterajšie nápovedy).
pub fn rez(st: &StupnicaTv) -> Rez {
    st.popis
}

/// Výška klávesy (tlačidla): značka v nej („OK“, „123“) má veľkosť popisu – nie menšiu, ako dovoľuje hranica
/// čitateľnosti – a nad aj pod ňou vzduch.
pub fn vyska_klavesy(st: &StupnicaTv) -> f32 {
    st.rozmer(4.0).max(1.0) + 1.4 * rez(st).velkost
}

/// Výška pásu, ktorý riadok nápovedy zaberie dole na obrazovke (klávesa a vzduch nad ňou).
pub fn vyska_pasu(st: &StupnicaTv) -> f32 {
    let r = rez(st);
    ((HORE - DOLE) * r.velkost).max(vyska_klavesy(st)) + st.rozmer(16.0)
}

/// Účarie popisu vedľa nadpisu obrazovky s účarím `zakladna_nadpisu` a rezom `nadpis`: riadok nápovedy v strede
/// výšky malých písmen nadpisu (vpravo v riadku nadpisu – obrazovky s dlhým zoznamom, kde by pás dole vzal riadok).
pub fn zakladna_pri_nadpise(st: &StupnicaTv, zakladna_nadpisu: f32, nadpis: Rez) -> f32 {
    let stred = zakladna_nadpisu - 0.5 * nadpis.velkost;
    stred + 0.5 * rez(st).velkost
}

/// Účarie popisu v páse, ktorého spodok je `dno` (dno plochy obrazovky – nad bezpečným okrajom).
pub fn zakladna_v_pase(st: &StupnicaTv, dno: f32) -> f32 {
    let (h, v) = (vyska_klavesy(st), rez(st).velkost);
    // popis v strede klávesy; dolný ťah písma aj spodok klávesy nad dnom pásu
    (dno + DOLE * v).min(dno - h / 2.0 + 0.5 * v)
}

fn medzera_za_klavesou(st: &StupnicaTv) -> f32 {
    st.rozmer(10.0).max(4.0)
}

fn medzera_medzi(st: &StupnicaTv) -> f32 {
    st.rozmer(36.0).max(12.0)
}

/// Značka v klávese (text vo vnútri) a jej rez.
fn znacka(t: Tlacidlo) -> Option<&'static str> {
    match t {
        Tlacidlo::Ok => Some("OK"),
        Tlacidlo::Cislice => Some("123"),
        Tlacidlo::Strana => Some("CH"),
        Tlacidlo::Info => Some("i"),
        _ => None,
    }
}

/// Rez značky v klávese – veľkosť popisu (hranica čitateľnosti), o niečo hrubší ťah.
fn rez_znacky(st: &StupnicaTv) -> Rez {
    let r = rez(st);
    Rez { hrubka: r.hrubka * 1.2, ..r }
}

/// Šírka klávesy tlačidla `t`.
pub fn sirka_klavesy(k: &Kreslic, st: &StupnicaTv, t: Tlacidlo) -> f32 {
    let h = vyska_klavesy(st);
    match t {
        Tlacidlo::Farba(_) => h * 0.7,
        Tlacidlo::Sipky | Tlacidlo::Domov | Tlacidlo::Spat | Tlacidlo::Ponuka | Tlacidlo::Prehrat => h * 1.2,
        Tlacidlo::HoreDole | Tlacidlo::VlavoVpravo => h * 1.35,
        _ => match znacka(t) {
            Some(z) => (k.sirka(z, rez_znacky(st)) + h * 0.45).max(h * 1.2),
            None => h * 1.2,
        },
    }
}

/// Šírka celej položky (klávesa, medzera, popis).
pub fn sirka_polozky(k: &Kreslic, st: &StupnicaTv, p: &Polozka) -> f32 {
    sirka_klavesy(k, st, p.tlacidlo) + medzera_za_klavesou(st) + k.sirka(p.text, rez(st))
}

/// Koľko položiek zľava sa zmestí do šírky `w` (celé, s medzerami medzi nimi).
pub fn kolko_sa_zmesti(k: &Kreslic, st: &StupnicaTv, w: f32, polozky: &[Polozka]) -> usize {
    let mut x = 0.0;
    for (i, p) in polozky.iter().enumerate() {
        let s = sirka_polozky(k, st, p);
        let x1 = if i == 0 { s } else { x + medzera_medzi(st) + s };
        if x1 > w + 0.01 {
            return i;
        }
        x = x1;
    }
    polozky.len()
}

/// Šírka položiek `polozky` za sebou (s medzerami).
pub fn sirka_riadku(k: &Kreslic, st: &StupnicaTv, polozky: &[Polozka]) -> f32 {
    let n = polozky.len();
    polozky.iter().map(|p| sirka_polozky(k, st, p)).sum::<f32>()
        + n.saturating_sub(1) as f32 * medzera_medzi(st)
}

/// Kde sa kreslí riadok v páse šírky `x0`–`x1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zarovnanie {
    Vlavo,
    VStrede,
    /// k pravému okraju (riadok nadpisu obrazovky)
    Vpravo,
}

/// Nakreslí riadok nápovedy medzi `x0` a `x1` s účarím popisu `zakladna` ([`zakladna_v_pase`]). Položky, ktoré sa
/// nezmestia, vypadnú od konca. Vráti obdĺžnik nakreslenej časti `(x, y, w, h)` (prázdny, keď sa nezmestí nič).
#[allow(clippy::too_many_arguments)]
pub fn kresli(
    k: &mut Kreslic,
    t: &Tema,
    st: &StupnicaTv,
    x0: f32,
    x1: f32,
    zakladna: f32,
    polozky: &[Polozka],
    zarovnanie: Zarovnanie,
) -> (f32, f32, f32, f32) {
    let n = kolko_sa_zmesti(k, st, x1 - x0, polozky);
    let polozky = &polozky[..n];
    let h = vyska_klavesy(st);
    let r = rez(st);
    let y = zakladna - 0.5 * r.velkost - h / 2.0;
    if polozky.is_empty() {
        return (x0, y, 0.0, 0.0);
    }
    let w = sirka_riadku(k, st, polozky);
    let mut x = match zarovnanie {
        Zarovnanie::Vlavo => x0,
        Zarovnanie::VStrede => x0 + ((x1 - x0 - w) / 2.0).max(0.0),
        Zarovnanie::Vpravo => x1 - w,
    };
    let zaciatok = x;
    for p in polozky {
        let sk = sirka_klavesy(k, st, p.tlacidlo);
        klavesa(k, t, st, p.tlacidlo, x, y, sk, h);
        let tx = x + sk + medzera_za_klavesou(st);
        k.text(p.text, tx, zakladna, r, t.text_druhy);
        x = tx + k.sirka(p.text, r) + medzera_medzi(st);
    }
    (zaciatok, y, w, h)
}

/// Klávesa tlačidla `tl` v obdĺžniku `x, y, w, h`: jemná podložka s obrysom a značka (text alebo symbol).
#[allow(clippy::too_many_arguments)]
pub fn klavesa(k: &mut Kreslic, t: &Tema, st: &StupnicaTv, tl: Tlacidlo, x: f32, y: f32, w: f32, h: f32) {
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let hr = st.rozmer(2.0).max(1.5);
    let znak = t.text;
    if let Tlacidlo::Farba(f) = tl {
        // farebné tlačidlo: plná bodka (ako na ovládači), tenký obrys pre svetlé témy
        let rb = w.min(h) * 0.42;
        k.kruh(cx, cy, rb, f.farba());
        if !t.tmava {
            k.ram(cx - rb, cy - rb, 2.0 * rb, 2.0 * rb, rb, hr * 0.5, t.okraj_silny);
        }
        return;
    }
    let polomer = h * 0.32;
    k.obdlznik_a(x, y, w, h, polomer, t.text, if t.tmava { 28.0 } else { 20.0 });
    k.ram(x, y, w, h, polomer, hr * 0.75, t.text_druhy);
    let s = h * 0.5; // veľkosť symbolu
    let ht = hr * 1.35; // hrúbka ťahu symbolu
    match tl {
        Tlacidlo::Ok | Tlacidlo::Cislice | Tlacidlo::Strana | Tlacidlo::Info => {
            let z = znacka(tl).unwrap_or("");
            let rz = rez_znacky(st);
            let zw = k.sirka(z, rz);
            k.text(z, cx - zw / 2.0, cy + rz.velkost / 2.0, rz, znak);
        }
        Tlacidlo::Spat => {
            // šípka doľava s oblúkom (↩): oblúk vpravo, hrot vľavo hore
            let rr = s * 0.48;
            let (ox, oy) = (cx + s * 0.14, cy + s * 0.02);
            let kroky = 10;
            let mut pred = (ox, oy - rr);
            for i in 1..=kroky {
                let u = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / kroky as f32;
                let b = (ox + rr * u.cos(), oy + rr * u.sin());
                k.ciara(pred, b, ht, znak);
                pred = b;
            }
            let spod = (ox, oy + rr);
            let lavo = (cx - s * 0.62, oy + rr);
            k.ciara(spod, lavo, ht, znak);
            let hrot = s * 0.28;
            k.ciara(lavo, (lavo.0 + hrot, lavo.1 - hrot), ht, znak);
            k.ciara(lavo, (lavo.0 + hrot, lavo.1 + hrot), ht, znak);
        }
        Tlacidlo::Ponuka => {
            for i in -1..=1 {
                let yy = cy + i as f32 * s * 0.32;
                k.ciara((cx - s * 0.42, yy), (cx + s * 0.42, yy), ht, znak);
            }
        }
        Tlacidlo::Sipky => {
            let d = s * 0.56;
            let a = s * 0.25;
            trojuholnik(k, (cx, cy - d), a, Smer::Hore, znak);
            trojuholnik(k, (cx, cy + d), a, Smer::Dole, znak);
            trojuholnik(k, (cx - d, cy), a, Smer::Vlavo, znak);
            trojuholnik(k, (cx + d, cy), a, Smer::Vpravo, znak);
        }
        Tlacidlo::HoreDole => {
            let a = s * 0.36;
            trojuholnik(k, (cx, cy - s * 0.36), a, Smer::Hore, znak);
            trojuholnik(k, (cx, cy + s * 0.36), a, Smer::Dole, znak);
        }
        Tlacidlo::VlavoVpravo => {
            let a = s * 0.36;
            trojuholnik(k, (cx - s * 0.46, cy), a, Smer::Vlavo, znak);
            trojuholnik(k, (cx + s * 0.46, cy), a, Smer::Vpravo, znak);
        }
        Tlacidlo::Prehrat => {
            let a = s * 0.42;
            k.mnohouholnik(&[(cx - a * 0.7, cy - a), (cx + a, cy), (cx - a * 0.7, cy + a)], znak);
        }
        Tlacidlo::Domov => {
            // domček: strecha a telo
            let a = s * 0.5;
            let strecha = cy - a * 0.15;
            k.ciara((cx - a, strecha), (cx, cy - a), ht, znak);
            k.ciara((cx, cy - a), (cx + a, strecha), ht, znak);
            let (l, p, d) = (cx - a * 0.7, cx + a * 0.7, cy + a * 0.85);
            k.ciara((l, strecha + a * 0.1), (l, d), ht, znak);
            k.ciara((p, strecha + a * 0.1), (p, d), ht, znak);
            k.ciara((l, d), (p, d), ht, znak);
        }
        Tlacidlo::Farba(_) => {}
    }
}

#[derive(Clone, Copy)]
enum Smer {
    Hore,
    Dole,
    Vlavo,
    Vpravo,
}

/// Plný trojuholník (hrot šípky) so stredom `c` a polovicou základne `a`.
fn trojuholnik(k: &mut Kreslic, c: (f32, f32), a: f32, smer: Smer, f: Farba) {
    let v = a * 0.9;
    let body = match smer {
        Smer::Hore => [(c.0 - a, c.1 + v / 2.0), (c.0 + a, c.1 + v / 2.0), (c.0, c.1 - v / 2.0)],
        Smer::Dole => [(c.0 - a, c.1 - v / 2.0), (c.0 + a, c.1 - v / 2.0), (c.0, c.1 + v / 2.0)],
        Smer::Vlavo => [(c.0 + v / 2.0, c.1 - a), (c.0 + v / 2.0, c.1 + a), (c.0 - v / 2.0, c.1)],
        Smer::Vpravo => [(c.0 - v / 2.0, c.1 - a), (c.0 - v / 2.0, c.1 + a), (c.0 + v / 2.0, c.1)],
    };
    k.mnohouholnik(&body, f);
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::tema::TEMY;

    const VSETKY: [Tlacidlo; 15] = [
        Tlacidlo::Ok,
        Tlacidlo::Spat,
        Tlacidlo::Ponuka,
        Tlacidlo::Sipky,
        Tlacidlo::HoreDole,
        Tlacidlo::VlavoVpravo,
        Tlacidlo::Cislice,
        Tlacidlo::Strana,
        Tlacidlo::Prehrat,
        Tlacidlo::Domov,
        Tlacidlo::Info,
        Tlacidlo::Farba(FarbaTlacidla::Cervena),
        Tlacidlo::Farba(FarbaTlacidla::Zelena),
        Tlacidlo::Farba(FarbaTlacidla::Zlta),
        Tlacidlo::Farba(FarbaTlacidla::Modra),
    ];

    #[test]
    fn napoveda_klavesa_kazdeho_tlacidla_kresli_v_obdlzniku() {
        let st = StupnicaTv::REFERENCNA;
        for t in TEMY.iter() {
            for &tl in &VSETKY {
                let pozadie = t.plocha;
                let mut k = Kreslic::novy(200.0, 100.0, 1.0, pozadie);
                let h = vyska_klavesy(&st);
                let w = sirka_klavesy(&k, &st, tl);
                let (x, y) = (40.0, 20.0);
                klavesa(&mut k, t, &st, tl, x, y, w, h);
                let mut zmenene = 0;
                for yy in 0..100 {
                    for xx in 0..200 {
                        let b = k.p.body[yy * k.p.sirka + xx];
                        if b != pozadie {
                            zmenene += 1;
                            let (fx, fy) = (xx as f32, yy as f32);
                            assert!(
                                fx >= x - 2.0 && fx <= x + w + 2.0 && fy >= y - 2.0 && fy <= y + h + 2.0,
                                "{tl:?} v téme {} kreslí mimo klávesy ({xx}, {yy})",
                                t.meno
                            );
                        }
                    }
                }
                assert!(zmenene > 20, "{tl:?} v téme {}: klávesa takmer prázdna", t.meno);
            }
        }
    }

    #[test]
    fn napoveda_co_sa_nezmesti_vypadne_cele() {
        let st = StupnicaTv::REFERENCNA;
        let k = Kreslic::novy(10.0, 10.0, 1.0, 0);
        let p = [
            Polozka::nova(Tlacidlo::Ok, "prehrať"),
            Polozka::nova(Tlacidlo::Ponuka, "obľúbené"),
            Polozka::nova(Tlacidlo::Cislice, "hľadať"),
        ];
        let w_vsetko = sirka_riadku(&k, &st, &p);
        assert_eq!(kolko_sa_zmesti(&k, &st, w_vsetko, &p), 3);
        assert_eq!(kolko_sa_zmesti(&k, &st, w_vsetko - 1.0, &p), 2);
        assert_eq!(kolko_sa_zmesti(&k, &st, sirka_polozky(&k, &st, &p[0]) - 1.0, &p), 0);
        assert_eq!(kolko_sa_zmesti(&k, &st, 1e6, &[]), 0);
    }

    #[test]
    fn napoveda_pas_obsiahne_klavesu_a_text() {
        for velkost in [0.55_f32, 0.8, 1.0, 1.3, 1.67] {
            let st = StupnicaTv { mierka: velkost, ..StupnicaTv::REFERENCNA };
            let st = StupnicaTv {
                popis: Rez { velkost: StupnicaTv::REFERENCNA.popis.velkost * velkost, ..st.popis },
                ..st
            };
            let dno = 1000.0;
            let z = zakladna_v_pase(&st, dno);
            let h = vyska_klavesy(&st);
            // klávesa aj text (s diakritikou a dolným ťahom) sú vnútri pásu
            assert!(z - 0.5 * st.popis.velkost + h / 2.0 <= dno + 0.01, "klávesa pod dnom pri {velkost}");
            assert!(z - 0.5 * st.popis.velkost - h / 2.0 >= dno - vyska_pasu(&st) - 0.01);
            assert!(z - DOLE * st.popis.velkost <= dno + 0.01, "dolný ťah pod dnom pri {velkost}");
            assert!(
                z - HORE * st.popis.velkost >= dno - vyska_pasu(&st) - 0.01,
                "diakritika nad pásom pri {velkost}"
            );
        }
    }
}

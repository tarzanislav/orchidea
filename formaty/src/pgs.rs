//! **Obrazové titulky Blu-ray – PGS** (Presentation Graphic Stream) vlastným kódom: segmenty, skupiny zobrazenia,
//! dekódovanie RLE a paleta YCbCr s priehľadnosťou → body ARGB (C, smer „b – prehrávač“: segmenty pošle prúd D
//! z MKV `S_HDMV/PGS`, z TS alebo zo súboru SUP, výsledok sa vykreslí do roviny titulkov nad videom).
//!
//! **Zdroj:** verejný opis formátu – článok „Presentation Graphic Stream (SUP files) BluRay Subtitle Format“
//! (TheScorpius666, 15. 7. 2017): hlavička segmentu, polia PCS, WDS, PDS, ODS, END a vzory RLE. Kód sa nečítal
//! (žiadna cudzia knižnica), norma BD-ROM nie je verejná a nepoužila sa. Zápis v registri `zdroje.json`.
//!
//! **Čo opis neuvádza:**
//! - farby: matica ITU-R BT.709 pre video s výškou aspoň 720 riadkov, inak BT.601, obmedzený rozsah (Y 16–235,
//!   Cb a Cr 16–240); priehľadnosť ostáva, ako je v palete (0 = priehľadné). **Zmerané:** FFmpeg ako nezávislý
//!   rozhodca vykreslí vzorku 1080 riadkov zhodne s BT.709 do 1/255, s BT.601 by bol rozdiel 22/255
//!   (`formaty/nastroje/pgs_rozhodca.py`, 5. 12. 2026);
//! - predpoklad: pokračovanie objektu v ďalšom ODS má za príznakom poradia hneď dáta (dĺžku a rozmer má len prvý
//!   kus);
//! - vzor RLE `00 10LLLLLL CC` sa prijme aj pre L = 1 a 2 (opis uvádza 3–63), dĺžka 0 sa vynechá;
//! - polia výrezu v PCS sa čítajú pri príznaku 0x40 (opis) aj 0x80, ak na ne v segmente zostáva miesto.
//!
//! **Skupina zobrazenia** (display set) je PCS, potom WDS, PDS a ODS podľa potreby a END. Začiatok epochy
//! (`stav` 0x80) zmaže objekty, palety a okná; iné stavy menia len to, čo prišlo. Po END dekodér vráti
//! [`Zobrazenie`] – zoznam obrázkov na obrazovke (prázdny = zmazať titulky).

use orchidea_jadro::{Chyba, Vysledok};
use std::collections::HashMap;

/// Druh segmentu: paleta.
pub const PDS: u8 = 0x14;
/// Druh segmentu: objekt (obrázok v RLE).
pub const ODS: u8 = 0x15;
/// Druh segmentu: zloženie (začína skupinu zobrazenia).
pub const PCS: u8 = 0x16;
/// Druh segmentu: okná.
pub const WDS: u8 = 0x17;
/// Druh segmentu: koniec skupiny zobrazenia.
pub const END: u8 = 0x80;

/// Najväčší rozmer objektu a videa (bodov) – ochrana pamäte.
const NAJVIAC_STRANA: usize = 4096;
/// Najviac objektov v epoche (opis: viac ako 64 sa nevyskytuje).
const NAJVIAC_OBJEKTOV: usize = 64;

/// Segment súboru SUP: čas zobrazenia (90 kHz), druh a dáta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmentSup<'a> {
    pub pts_90k: u32,
    pub druh: u8,
    pub data: &'a [u8],
}

/// Rozdelí súbor SUP (každý segment s hlavičkou „PG“, PTS, DTS, druh, veľkosť) na segmenty.
pub fn segmenty_sup(d: &[u8]) -> Vysledok<Vec<SegmentSup<'_>>> {
    let mut v = Vec::new();
    let mut i = 0;
    while i < d.len() {
        let h =
            d.get(i..i + 13).ok_or_else(|| Chyba::PoskodeneData("SUP: neúplná hlavička segmentu".into()))?;
        if &h[..2] != b"PG" {
            return Err(Chyba::PoskodeneData(format!("SUP: chýba značka PG na bajte {i}")));
        }
        let pts_90k = u32::from_be_bytes([h[2], h[3], h[4], h[5]]);
        let n = u16::from_be_bytes([h[11], h[12]]) as usize;
        let data =
            d.get(i + 13..i + 13 + n).ok_or_else(|| Chyba::PoskodeneData("SUP: neúplný segment".into()))?;
        v.push(SegmentSup { pts_90k, druh: h[10], data });
        i += 13 + n;
    }
    Ok(v)
}

/// Rozdelí blok bez hlavičky „PG“ (MKV `S_HDMV/PGS`, obsah PES v TS): druh (1 B), veľkosť (2 B), dáta.
pub fn segmenty_bloku(d: &[u8]) -> Vysledok<Vec<(u8, &[u8])>> {
    let mut v = Vec::new();
    let mut i = 0;
    while i < d.len() {
        let h =
            d.get(i..i + 3).ok_or_else(|| Chyba::PoskodeneData("PGS: neúplná hlavička segmentu".into()))?;
        let n = u16::from_be_bytes([h[1], h[2]]) as usize;
        let data =
            d.get(i + 3..i + 3 + n).ok_or_else(|| Chyba::PoskodeneData("PGS: neúplný segment".into()))?;
        v.push((h[0], data));
        i += 3 + n;
    }
    Ok(v)
}

/// Obrázok titulku na obrazovke (súradnice v obraze videa z PCS), body ARGB 0xAARRGGBB bez predvynásobenia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObrazokPgs {
    pub x: u16,
    pub y: u16,
    pub sirka: u16,
    pub vyska: u16,
    pub argb: Vec<u32>,
}

/// Výsledok skupiny zobrazenia: čo je na obrazovke od času `pts_ms` (prázdne `obrazky` = zmazať titulky).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zobrazenie {
    pub pts_ms: u64,
    /// rozmer videa, ku ktorému sa vzťahujú súradnice
    pub video: (u16, u16),
    pub obrazky: Vec<ObrazokPgs>,
}

/// Objekt zloženia (z PCS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ObjektZlozenia {
    objekt: u16,
    okno: u8,
    x: u16,
    y: u16,
    /// výrez v objekte (x, y, šírka, výška), ak je zapnutý
    vyrez: Option<(u16, u16, u16, u16)>,
}

/// Zloženie (PCS).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Zlozenie {
    video: (u16, u16),
    paleta: u8,
    objekty: Vec<ObjektZlozenia>,
}

/// Objekt (ODS) – RLE sa skladá z kúskov, kým nepríde posledný.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Objekt {
    sirka: u16,
    vyska: u16,
    rle: Vec<u8>,
    hotovy: bool,
}

/// Dekodér PGS: stav epochy (palety, objekty, okná) a rozpracovaná skupina zobrazenia.
#[derive(Debug, Clone, Default)]
pub struct DekoderPgs {
    palety: HashMap<u8, [u32; 256]>,
    objekty: HashMap<u16, Objekt>,
    okna: HashMap<u8, (u16, u16, u16, u16)>,
    zlozenie: Option<Zlozenie>,
    pts_ms: u64,
}

fn u16_be(d: &[u8], i: usize) -> Vysledok<u16> {
    d.get(i..i + 2)
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
        .ok_or_else(|| Chyba::PoskodeneData("PGS: krátky segment".into()))
}

fn bajt(d: &[u8], i: usize) -> Vysledok<u8> {
    d.get(i).copied().ok_or_else(|| Chyba::PoskodeneData("PGS: krátky segment".into()))
}

/// Farba palety YCbCr (obmedzený rozsah) s priehľadnosťou → ARGB; `bt709` = matica ITU-R BT.709, inak BT.601.
pub fn ycbcr_na_argb(y: u8, cb: u8, cr: u8, a: u8, bt709: bool) -> u32 {
    // Kr, Kb podľa odporúčania; Kg = 1 − Kr − Kb. Y' = (Y − 16) / 219, Pb, Pr = (C − 128) / 224.
    let (kr, kb) = if bt709 { (0.2126f32, 0.0722f32) } else { (0.299f32, 0.114f32) };
    let kg = 1.0 - kr - kb;
    let yy = (y as f32 - 16.0) / 219.0;
    let pb = (cb as f32 - 128.0) / 224.0;
    let pr = (cr as f32 - 128.0) / 224.0;
    let r = yy + 2.0 * (1.0 - kr) * pr;
    let b = yy + 2.0 * (1.0 - kb) * pb;
    let g = yy - (2.0 * kb * (1.0 - kb) / kg) * pb - (2.0 * kr * (1.0 - kr) / kg) * pr;
    let k = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u32;
    (a as u32) << 24 | k(r) << 16 | k(g) << 8 | k(b)
}

/// Dekóduje RLE objektu na indexy palety (šírka × výška). Riadok kratší ako šírka sa doplní farbou 0, dlhší sa
/// oreže; chýbajúce riadky ostanú 0 (poškodené dáta nezhodia prehrávač).
pub fn dekoduj_rle(rle: &[u8], sirka: usize, vyska: usize) -> Vysledok<Vec<u8>> {
    if sirka == 0 || vyska == 0 || sirka > NAJVIAC_STRANA || vyska > NAJVIAC_STRANA {
        return Err(Chyba::Limit(format!("PGS: rozmer objektu {sirka} × {vyska}")));
    }
    let mut out = vec![0u8; sirka * vyska];
    let (mut x, mut y, mut i) = (0usize, 0usize, 0usize);
    let mut pis = |farba: u8, n: usize, x: &mut usize, y: usize| {
        if y < vyska {
            let od = (*x).min(sirka);
            let po = (*x + n).min(sirka);
            out[y * sirka + od..y * sirka + po].fill(farba);
        }
        *x += n;
    };
    while i < rle.len() && y < vyska {
        let b = rle[i];
        i += 1;
        if b != 0 {
            pis(b, 1, &mut x, y);
            continue;
        }
        let Some(&c) = rle.get(i) else { break };
        i += 1;
        if c == 0 {
            // koniec riadku
            x = 0;
            y += 1;
            continue;
        }
        let dlha = c & 0x40 != 0;
        let mut n = (c & 0x3F) as usize;
        if dlha {
            let Some(&d) = rle.get(i) else { break };
            i += 1;
            n = n << 8 | d as usize;
        }
        let farba = if c & 0x80 != 0 {
            let Some(&f) = rle.get(i) else { break };
            i += 1;
            f
        } else {
            0
        };
        pis(farba, n, &mut x, y);
    }
    Ok(out)
}

impl DekoderPgs {
    pub fn novy() -> DekoderPgs {
        DekoderPgs::default()
    }

    /// Spracuje jeden segment s časom zobrazenia `pts_ms` (z hlavičky SUP, bloku MKV alebo PES). Po segmente END
    /// vráti zobrazenie skupiny.
    pub fn segment(&mut self, druh: u8, d: &[u8], pts_ms: u64) -> Vysledok<Option<Zobrazenie>> {
        match druh {
            PCS => {
                let video = (u16_be(d, 0)?, u16_be(d, 2)?);
                if video.0 as usize > NAJVIAC_STRANA || video.1 as usize > NAJVIAC_STRANA {
                    return Err(Chyba::Limit(format!("PGS: rozmer videa {} × {}", video.0, video.1)));
                }
                let stav = bajt(d, 7)?;
                let paleta = bajt(d, 9)?;
                let n = bajt(d, 10)? as usize;
                let mut objekty = Vec::with_capacity(n);
                let mut i = 11;
                for k in 0..n {
                    let objekt = u16_be(d, i)?;
                    let okno = bajt(d, i + 2)?;
                    // opis: príznak 0x40 = výrez (polia výrezu sú len vtedy); horný bit sa berie rovnako – polia
                    // výrezu sa však čítajú, len ak na ne v segmente zostáva miesto (ostatné objekty po 8 B)
                    let priznak = bajt(d, i + 3)?;
                    let zvysne = d.len().saturating_sub(i + 8);
                    let vyrez_zapnuty = priznak & 0xC0 != 0 && zvysne >= 8 + 8 * (n - k - 1);
                    let (x, y) = (u16_be(d, i + 4)?, u16_be(d, i + 6)?);
                    i += 8;
                    let vyrez = if vyrez_zapnuty {
                        let v = (u16_be(d, i)?, u16_be(d, i + 2)?, u16_be(d, i + 4)?, u16_be(d, i + 6)?);
                        i += 8;
                        Some(v)
                    } else {
                        None
                    };
                    objekty.push(ObjektZlozenia { objekt, okno, x, y, vyrez });
                }
                if stav & 0x80 != 0 {
                    // začiatok epochy: všetko odznova
                    self.palety.clear();
                    self.objekty.clear();
                    self.okna.clear();
                }
                self.zlozenie = Some(Zlozenie { video, paleta, objekty });
                self.pts_ms = pts_ms;
                Ok(None)
            }
            WDS => {
                let n = bajt(d, 0)? as usize;
                for k in 0..n {
                    let i = 1 + 9 * k;
                    let id = bajt(d, i)?;
                    let o = (u16_be(d, i + 1)?, u16_be(d, i + 3)?, u16_be(d, i + 5)?, u16_be(d, i + 7)?);
                    self.okna.insert(id, o);
                }
                Ok(None)
            }
            PDS => {
                let id = bajt(d, 0)?;
                let bt709 = self.zlozenie.as_ref().is_none_or(|z| z.video.1 >= 720);
                let p = self.palety.entry(id).or_insert([0; 256]);
                for z in d.get(2..).unwrap_or(&[]).chunks_exact(5) {
                    // poradie v opise: číslo, Y, Cr, Cb, priehľadnosť
                    p[z[0] as usize] = ycbcr_na_argb(z[1], z[3], z[2], z[4], bt709);
                }
                Ok(None)
            }
            ODS => {
                let id = u16_be(d, 0)?;
                let poradie = bajt(d, 3)?;
                if poradie & 0x80 != 0 {
                    // prvý kus: dĺžka (3 B, počíta aj 4 B rozmeru), šírka, výška, dáta
                    let (sirka, vyska) = (u16_be(d, 7)?, u16_be(d, 9)?);
                    if sirka as usize > NAJVIAC_STRANA || vyska as usize > NAJVIAC_STRANA {
                        return Err(Chyba::Limit(format!("PGS: objekt {sirka} × {vyska}")));
                    }
                    if !self.objekty.contains_key(&id) && self.objekty.len() >= NAJVIAC_OBJEKTOV {
                        return Err(Chyba::Limit("PGS: priveľa objektov v epoche".into()));
                    }
                    let rle = d.get(11..).unwrap_or(&[]).to_vec();
                    self.objekty.insert(id, Objekt { sirka, vyska, rle, hotovy: poradie & 0x40 != 0 });
                } else if let Some(o) = self.objekty.get_mut(&id).filter(|o| !o.hotovy) {
                    // ďalší kus: dáta hneď za príznakom poradia
                    let navyse = d.get(4..).unwrap_or(&[]);
                    if o.rle.len() + navyse.len() > 4 * NAJVIAC_STRANA * NAJVIAC_STRANA {
                        return Err(Chyba::Limit("PGS: priveľké dáta objektu".into()));
                    }
                    o.rle.extend_from_slice(navyse);
                    o.hotovy = poradie & 0x40 != 0;
                }
                Ok(None)
            }
            END => self.zobrazenie().map(Some),
            _ => Ok(None),
        }
    }

    /// Zloží obrázky skupiny zobrazenia (objekty s paletou zloženia, výrez, orezanie oknom).
    fn zobrazenie(&mut self) -> Vysledok<Zobrazenie> {
        let Some(z) = self.zlozenie.clone() else {
            return Ok(Zobrazenie { pts_ms: self.pts_ms, video: (0, 0), obrazky: Vec::new() });
        };
        let prazdna = [0u32; 256];
        let paleta = self.palety.get(&z.paleta).unwrap_or(&prazdna);
        let mut obrazky = Vec::new();
        for oz in &z.objekty {
            let Some(o) = self.objekty.get(&oz.objekt).filter(|o| o.hotovy) else { continue };
            let (ow, oh) = (o.sirka as usize, o.vyska as usize);
            let indexy = dekoduj_rle(&o.rle, ow, oh)?;
            // výrez v objekte, potom orezanie oknom
            let (vx, vy, vw, vh) = oz.vyrez.map_or((0, 0, ow, oh), |(x, y, w, h)| {
                let (x, y) = ((x as usize).min(ow), (y as usize).min(oh));
                (x, y, (w as usize).min(ow - x), (h as usize).min(oh - y))
            });
            let (mut x0, mut y0) = (oz.x as usize, oz.y as usize);
            let (mut x1, mut y1) = (x0 + vw, y0 + vh);
            if let Some(&(wx, wy, ww, wh)) = self.okna.get(&oz.okno) {
                x0 = x0.max(wx as usize);
                y0 = y0.max(wy as usize);
                x1 = x1.min(wx as usize + ww as usize);
                y1 = y1.min(wy as usize + wh as usize);
            }
            x1 = x1.min(z.video.0 as usize);
            y1 = y1.min(z.video.1 as usize);
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let (w, h) = (x1 - x0, y1 - y0);
            let (dx, dy) = (vx + x0 - oz.x as usize, vy + y0 - oz.y as usize);
            let mut argb = Vec::with_capacity(w * h);
            for r in 0..h {
                let riadok = &indexy[(dy + r) * ow + dx..(dy + r) * ow + dx + w];
                argb.extend(riadok.iter().map(|&i| paleta[i as usize]));
            }
            if argb.iter().all(|b| b >> 24 == 0) {
                continue;
            }
            obrazky.push(ObrazokPgs { x: x0 as u16, y: y0 as u16, sirka: w as u16, vyska: h as u16, argb });
        }
        Ok(Zobrazenie { pts_ms: self.pts_ms, video: z.video, obrazky })
    }
}

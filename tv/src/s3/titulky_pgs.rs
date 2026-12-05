//! Obrazové titulky Blu-ray (PGS) v rovine titulkov nad videom (C, smer „b – prehrávač“): prúd D pošle segmenty
//! (z MKV `S_HDMV/PGS`, z TS alebo zo súboru SUP) s časom zobrazenia, dekóduje ich [`orchidea_formaty::pgs`] a tu sa
//! obrázky v správnom čase vykreslia – zmenšené alebo zväčšené z rozmeru videa (PCS) na rovinu 1920 × 1080 so
//! zachovaním pomeru strán, s priehľadnosťou palety.
//!
//! **Čas:** skupiny zobrazenia prichádzajú vopred (demultiplexor číta dopredu) – čakajú v rade zoradené podľa času
//! a zobrazí sa posledná, ktorej čas už nastal. Pri skoku v čase (posun prehrávania) hostiteľ rad vymaže
//! (`UdalostTitulkov::ObrazoveTitulky(true)`), segmenty od nového miesta prídu znova.
//!
//! **Chladný systém a pamäť:** bez časovača (čas posiela hostiteľ, [`TitulkyPgs::dalsia_zmena_ms`] povie, kedy
//! nastane ďalšia zmena), prekreslí sa len oblasť starých a nových obrázkov. Rad má obmedzený počet bodov – pri
//! prekročení sa zahodia najvzdialenejšie budúce skupiny (prídu znova po posune).

use crate::navigacia::Obdlznik;
use orchidea_formaty::pgs::{DekoderPgs, ObrazokPgs, Zobrazenie};
use orchidea_pismo::zmiesaj;
use orchidea_vzhlad::kreslic::Kreslic;
use std::collections::VecDeque;

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Najviac bodov obrázkov v rade (4 milióny = 16 MB ARGB).
const NAJVIAC_BODOV: usize = 4 << 20;

/// Obrazové titulky PGS na obrazovke.
#[derive(Debug, Clone, Default)]
pub struct TitulkyPgs {
    dekoder: DekoderPgs,
    /// budúce skupiny zobrazenia zoradené podľa času
    rad: VecDeque<Zobrazenie>,
    aktualne: Option<Zobrazenie>,
    cas_ms: u64,
    posun_ms: i64,
    /// poškodené segmenty (na skúšky a záznam; prehrávanie pokračuje)
    chyb: usize,
}

/// Obdĺžnik obrázka v rovine 1920 × 1080 (video z PCS vpísané so zachovaním pomeru strán).
fn na_obrazovke(z: &Zobrazenie, o: &ObrazokPgs) -> Obdlznik {
    let (vw, vh) = (z.video.0.max(1) as f32, z.video.1.max(1) as f32);
    let s = (W / vw).min(H / vh);
    let (ox, oy) = ((W - vw * s) / 2.0, (H - vh * s) / 2.0);
    Obdlznik::novy(ox + o.x as f32 * s, oy + o.y as f32 * s, o.sirka as f32 * s, o.vyska as f32 * s)
}

fn body(z: &Zobrazenie) -> usize {
    z.obrazky.iter().map(|o| o.argb.len()).sum()
}

impl TitulkyPgs {
    pub fn nove() -> TitulkyPgs {
        TitulkyPgs::default()
    }

    /// Čas v titulkoch (ms) – mediálny čas mínus posun.
    fn cas(&self) -> i64 {
        self.cas_ms as i64 - self.posun_ms
    }

    /// Oblasť zobrazených obrázkov (s rezervou na zaokrúhlenie); `None` = nič.
    pub fn oblast(&self) -> Option<Obdlznik> {
        let z = self.aktualne.as_ref()?;
        z.obrazky
            .iter()
            .map(|o| {
                let r = na_obrazovke(z, o);
                Obdlznik::novy(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0)
            })
            .reduce(|a, b| a.spoj(&b))
    }

    /// Počet poškodených segmentov od začiatku.
    pub fn chyb(&self) -> usize {
        self.chyb
    }

    /// Zobrazené obrázky (na skúšky): obdĺžnik v rovine a počet bodov.
    pub fn zobrazene(&self) -> Vec<Obdlznik> {
        self.aktualne.as_ref().map_or(Vec::new(), |z| z.obrazky.iter().map(|o| na_obrazovke(z, o)).collect())
    }

    /// Mediálny čas (ms) ďalšej zmeny – najbližšia čakajúca skupina.
    pub fn dalsia_zmena_ms(&self) -> Option<u64> {
        self.rad.front().map(|z| (z.pts_ms as i64 + self.posun_ms).max(0) as u64)
    }

    /// Segment od prúdu D (druh, dáta bez hlavičky, čas zobrazenia v ms).
    pub fn segment(&mut self, druh: u8, data: &[u8], pts_ms: u64) -> Option<Obdlznik> {
        match self.dekoder.segment(druh, data, pts_ms) {
            Ok(Some(z)) => {
                let i = self.rad.iter().position(|q| q.pts_ms > z.pts_ms).unwrap_or(self.rad.len());
                self.rad.insert(i, z);
                // pamäť: zahodia sa najvzdialenejšie budúce skupiny
                while self.rad.len() > 1 && self.rad.iter().map(body).sum::<usize>() > NAJVIAC_BODOV {
                    self.rad.pop_back();
                }
                self.vyber()
            }
            Ok(None) => None,
            Err(_) => {
                self.chyb += 1;
                None
            }
        }
    }

    /// Mediálny čas filmu (ms).
    pub fn nastav_cas(&mut self, ms: u64) -> Option<Obdlznik> {
        self.cas_ms = ms;
        self.vyber()
    }

    /// Posun titulkov voči filmu (ms; kladný = neskôr).
    pub fn nastav_posun(&mut self, ms: i64) -> Option<Obdlznik> {
        self.posun_ms = ms;
        self.vyber()
    }

    /// Zobrazí poslednú skupinu, ktorej čas nastal; vráti oblasť zmeny.
    fn vyber(&mut self) -> Option<Obdlznik> {
        let t = self.cas();
        let mut nova = None;
        while self.rad.front().is_some_and(|z| z.pts_ms as i64 <= t) {
            nova = self.rad.pop_front();
        }
        let nova = nova?;
        let pred = self.oblast();
        self.aktualne = Some(nova);
        match (pred, self.oblast()) {
            (None, None) => None,
            (Some(a), None) | (None, Some(a)) => Some(a),
            (Some(a), Some(b)) => Some(a.spoj(&b)),
        }
    }

    /// Nakreslí zobrazené obrázky (najbližší bod zdroja, priehľadnosť palety) do kresliča roviny.
    pub fn kresli_do(&self, k: &mut Kreslic) {
        let Some(z) = &self.aktualne else { return };
        let m = k.mierka;
        let (pw, ph) = (k.p.sirka, k.p.vyska);
        for o in &z.obrazky {
            let r = na_obrazovke(z, o);
            let (x0, y0) = (((r.x * m).floor().max(0.0)) as usize, ((r.y * m).floor().max(0.0)) as usize);
            let x1 = (((r.x + r.w) * m).ceil().max(0.0) as usize).min(pw);
            let y1 = (((r.y + r.h) * m).ceil().max(0.0) as usize).min(ph);
            let (sx, sy) = (o.sirka as f32 / (r.w * m), o.vyska as f32 / (r.h * m));
            for py in y0..y1 {
                let zy = (((py as f32 + 0.5) - r.y * m) * sy).floor();
                if zy < 0.0 || zy >= o.vyska as f32 {
                    continue;
                }
                let riadok = &o.argb[zy as usize * o.sirka as usize..(zy as usize + 1) * o.sirka as usize];
                for px in x0..x1 {
                    let zx = (((px as f32 + 0.5) - r.x * m) * sx).floor();
                    if zx < 0.0 || zx >= o.sirka as f32 {
                        continue;
                    }
                    let c = riadok[zx as usize];
                    let a = (c >> 24) as u8;
                    if a > 0 {
                        let i = py * pw + px;
                        k.p.body[i] = zmiesaj(k.p.body[i], c & 0x00FF_FFFF, a);
                    }
                }
            }
        }
    }
}

//! **H383 (vlastník 23. 12. 2026):** ikony počasia Domova – 29 druhov podľa kódov WMO služby Open-Meteo (deň a noc
//! podľa `is_day`) a päť pomocných (vietor, zrážky, teplomer, východ a západ slnka). Mená zodpovedajú súborom
//! `grafika/pocasie/NN-meno.png`; kým súbor nie je, ikonu nakreslí kód ([`kresli`]) – vektorovo, vrstvami (zadný
//! tmavší oblak, predný perlový, jemná žiara slnka a mesiaca), bez písmen a emoji.
//!
//! Kódy WMO (tabuľka 4677, podmnožina Open-Meteo): 0 jasno, 1 takmer jasno, 2 polojasno, 3 zamračené, 45 hmla,
//! 48 hmla s námrazou, 51/53/55 mrholenie, 56/57 mrznúce mrholenie, 61/63 dážď, 65 silný dážď, 66/67 mrznúci dážď,
//! 71/73 sneženie, 75 silné sneženie, 77 snehové zrná, 80/81 prehánky, 82 silné prehánky, 85/86 snehové prehánky,
//! 95 búrka, 96/99 búrka s krupobitím.

use crate::kreslic::Kreslic;
use crate::prvky_tv::{FarbyPocasia, StavPocasia};
use crate::tema::Tema;
use orchidea_pismo::Farba;

/// Druh ikony počasia (poradie = číslo súboru `grafika/pocasie/NN-…png`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IkonaPocasia {
    JasnoDen,
    JasnoNoc,
    TakmerJasnoDen,
    TakmerJasnoNoc,
    PolojasnoDen,
    PolojasnoNoc,
    Zamracene,
    Hmla,
    NamrazaHmla,
    Mrholenie,
    MrznuceMrholenie,
    Dazd,
    SilnyDazd,
    MrznuciDazd,
    Sneh,
    SilneSnezenie,
    SnehoveZrnka,
    PrehankyDen,
    PrehankyNoc,
    SilnePrehanky,
    SnehovePrehankyDen,
    SnehovePrehankyNoc,
    Burka,
    BurkaSKrupobitim,
    Vietor,
    Zrazky,
    Teplomer,
    VychodSlnka,
    ZapadSlnka,
}

impl IkonaPocasia {
    pub const VSETKY: [IkonaPocasia; 29] = [
        IkonaPocasia::JasnoDen,
        IkonaPocasia::JasnoNoc,
        IkonaPocasia::TakmerJasnoDen,
        IkonaPocasia::TakmerJasnoNoc,
        IkonaPocasia::PolojasnoDen,
        IkonaPocasia::PolojasnoNoc,
        IkonaPocasia::Zamracene,
        IkonaPocasia::Hmla,
        IkonaPocasia::NamrazaHmla,
        IkonaPocasia::Mrholenie,
        IkonaPocasia::MrznuceMrholenie,
        IkonaPocasia::Dazd,
        IkonaPocasia::SilnyDazd,
        IkonaPocasia::MrznuciDazd,
        IkonaPocasia::Sneh,
        IkonaPocasia::SilneSnezenie,
        IkonaPocasia::SnehoveZrnka,
        IkonaPocasia::PrehankyDen,
        IkonaPocasia::PrehankyNoc,
        IkonaPocasia::SilnePrehanky,
        IkonaPocasia::SnehovePrehankyDen,
        IkonaPocasia::SnehovePrehankyNoc,
        IkonaPocasia::Burka,
        IkonaPocasia::BurkaSKrupobitim,
        IkonaPocasia::Vietor,
        IkonaPocasia::Zrazky,
        IkonaPocasia::Teplomer,
        IkonaPocasia::VychodSlnka,
        IkonaPocasia::ZapadSlnka,
    ];

    /// Poradové číslo 0–28 (súbor má číslo o 1 väčšie).
    pub fn index(self) -> usize {
        IkonaPocasia::VSETKY.iter().position(|i| *i == self).unwrap_or(0)
    }

    /// Meno súboru bez prípony (`grafika/pocasie/<meno>.png`).
    pub fn subor(self) -> &'static str {
        SUBORY[self.index()]
    }

    /// Ikona pre kód WMO `kod` a časť dňa (`den` = `is_day` služby); kód mimo zoznamu Open-Meteo podľa hrubého
    /// stavu [`stav_z_kodu`].
    pub fn z_wmo(kod: u8, den: bool) -> IkonaPocasia {
        use IkonaPocasia::*;
        let dn = |d: IkonaPocasia, n: IkonaPocasia| if den { d } else { n };
        match kod {
            0 => dn(JasnoDen, JasnoNoc),
            1 => dn(TakmerJasnoDen, TakmerJasnoNoc),
            2 => dn(PolojasnoDen, PolojasnoNoc),
            3 => Zamracene,
            45 => Hmla,
            48 => NamrazaHmla,
            51 | 53 | 55 => Mrholenie,
            56 | 57 => MrznuceMrholenie,
            61 | 63 => Dazd,
            65 => SilnyDazd,
            66 | 67 => MrznuciDazd,
            71 | 73 => Sneh,
            75 => SilneSnezenie,
            77 => SnehoveZrnka,
            80 | 81 => dn(PrehankyDen, PrehankyNoc),
            82 => SilnePrehanky,
            85 | 86 => dn(SnehovePrehankyDen, SnehovePrehankyNoc),
            95 => Burka,
            96 | 99 => BurkaSKrupobitim,
            _ => IkonaPocasia::zo_stavu(stav_z_kodu(kod), den),
        }
    }

    /// Ikona podľa hrubého stavu (keď kód WMO nie je – staršie údaje).
    pub fn zo_stavu(s: StavPocasia, den: bool) -> IkonaPocasia {
        use IkonaPocasia::*;
        match s {
            StavPocasia::Jasno => {
                if den {
                    JasnoDen
                } else {
                    JasnoNoc
                }
            }
            StavPocasia::Polojasno => {
                if den {
                    PolojasnoDen
                } else {
                    PolojasnoNoc
                }
            }
            StavPocasia::Zamracene => Zamracene,
            StavPocasia::Hmla => Hmla,
            StavPocasia::Dazd => Dazd,
            StavPocasia::Sneh => Sneh,
            StavPocasia::Burka => Burka,
        }
    }
}

/// Mená súborov v poradí [`IkonaPocasia::VSETKY`] (zadanie vlastníka 23. 12.).
pub const SUBORY: [&str; 29] = [
    "01-jasno-den",
    "02-jasno-noc",
    "03-takmer-jasno-den",
    "04-takmer-jasno-noc",
    "05-polojasno-den",
    "06-polojasno-noc",
    "07-zamracene",
    "08-hmla",
    "09-namraza-hmla",
    "10-mrholenie",
    "11-mrznuce-mrholenie",
    "12-dazd",
    "13-silny-dazd",
    "14-mrznuci-dazd",
    "15-sneh",
    "16-silne-snezenie",
    "17-snehove-zrnka",
    "18-prehanky-den",
    "19-prehanky-noc",
    "20-silne-prehanky",
    "21-snehove-prehanky-den",
    "22-snehove-prehanky-noc",
    "23-burka",
    "24-burka-s-krupobitim",
    "25-vietor",
    "26-zrazky",
    "27-teplomer",
    "28-vychod-slnka",
    "29-zapad-slnka",
];

/// Hrubý stav z celej tabuľky WMO 4677 (0–99) – ten istý ako KLÍČ (`pocasie_domova::stav_z_kodu`).
pub fn stav_z_kodu(kod: u8) -> StavPocasia {
    use StavPocasia::*;
    match kod {
        0 | 1 => Jasno,
        2 => Polojasno,
        3 => Zamracene,
        4..=12 | 28 | 30..=35 | 40..=49 => Hmla,
        13 | 17 | 19 | 27 | 29 | 89 | 90 | 91..=99 => Burka,
        22 | 26 | 36..=39 | 68..=79 | 83..=88 => Sneh,
        20 | 21 | 23..=25 | 50..=67 | 80..=82 => Dazd,
        _ => Zamracene,
    }
}

/// Farby ikon – z farieb symbolov počasia témy ([`crate::prvky_tv::farby_pocasia`]) a niekoľko doplnkových.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FarbyIkon {
    pub zaklad: FarbyPocasia,
    /// zadný (tmavší) oblak a búrkový oblak
    pub oblak_zadny: Farba,
    /// mesiac a hviezdičky
    pub mesiac: Farba,
    /// ľad (mrznúce zrážky, námraza, krúpy)
    pub lad: Farba,
    /// ortuť teplomera
    pub teplo: Farba,
    /// jemná žiara (slnko, mesiac) – kreslí sa s malým krytím
    pub ziara: Farba,
    /// vysoký kontrast: bez žiary a tieňov
    pub ploche: bool,
    /// svetlo zhora na prednom oblaku (len tmavé témy – na tmavom oblaku svetlej témy by pôsobilo ako bublina)
    pub svetlo_zhora: bool,
}

/// Farby ikon v téme `t`.
pub fn farby_ikon(t: &Tema) -> FarbyIkon {
    let zaklad = crate::prvky_tv::farby_pocasia(t);
    if t.vysoky_kontrast {
        return FarbyIkon {
            zaklad,
            oblak_zadny: t.text_druhy,
            mesiac: t.text,
            lad: t.text,
            teplo: t.hviezda,
            ziara: t.hviezda,
            ploche: true,
            svetlo_zhora: false,
        };
    }
    if t.tmava {
        FarbyIkon {
            zaklad: FarbyPocasia { oblak: 0xE4EAF3, ..zaklad },
            oblak_zadny: 0x8E9BB0,
            mesiac: 0xF1EBD0,
            lad: 0x9FE7F5,
            teplo: 0xFF7A6B,
            ziara: 0xFFD27A,
            ploche: false,
            svetlo_zhora: true,
        }
    } else {
        FarbyIkon {
            zaklad,
            oblak_zadny: 0x7D8797,
            mesiac: 0x6B5A1E,
            lad: 0x14667A,
            teplo: 0xB3261E,
            ziara: 0xE0A030,
            ploche: false,
            svetlo_zhora: false,
        }
    }
}

/// Bod v štvorci 100 × 100 ikony.
#[derive(Clone, Copy)]
struct M {
    x: f32,
    y: f32,
    q: f32,
}

impl M {
    fn p(self, px: f32, py: f32) -> (f32, f32) {
        (self.x + px * self.q, self.y + py * self.q)
    }
    fn d(self, v: f32) -> f32 {
        v * self.q
    }
}

/// Mäkká žiara: sústredné kruhy s malým krytím (obdĺžnik so zaoblením na polovicu = kruh).
fn ziara(k: &mut Kreslic, m: M, cx: f32, cy: f32, r: f32, f: Farba) {
    for (n, a) in [(1.0, 18.0), (0.82, 22.0), (0.66, 26.0)] {
        let rr = m.d(r * n);
        let (x, y) = m.p(cx, cy);
        k.obdlznik_a(x - rr, y - rr, 2.0 * rr, 2.0 * rr, rr, f, a);
    }
}

/// Slnko so stredom (cx, cy) a polomerom jadra `r` (lúče 8, okrúhle konce).
fn slnko(k: &mut Kreslic, m: M, f: &FarbyIkon, cx: f32, cy: f32, r: f32, luce: bool) {
    if !f.ploche {
        ziara(k, m, cx, cy, r * 1.9, f.ziara);
    }
    let (x, y) = m.p(cx, cy);
    k.kruh(x, y, m.d(r), f.zaklad.slnko);
    if luce {
        for i in 0..8 {
            let u = (i as f32 * 45.0 + 22.5f32).to_radians();
            let (a, b) = (r * 1.45, r * 1.95);
            k.ciara(
                m.p(cx + a * u.cos(), cy + a * u.sin()),
                m.p(cx + b * u.cos(), cy + b * u.sin()),
                m.d(r * 0.32),
                f.zaklad.slnko,
            );
        }
    }
}

/// Kosák mesiaca: kruh polomeru `r` bez kruhu `0,9 r` posunutého doprava hore (priesečníky počítané presne).
fn mesiac(k: &mut Kreslic, m: M, f: &FarbyIkon, cx: f32, cy: f32, r: f32) {
    if !f.ploche {
        ziara(k, m, cx, cy, r * 1.7, f.mesiac);
    }
    let (dx, dy, ri) = (r * 0.52, -r * 0.34, r * 0.9);
    let l = dx.hypot(dy);
    let phi = dy.atan2(dx);
    // vzdialenosť priesečníkovej tetivy od stredu vonkajšieho kruhu a polovičné uhly oblúkov
    let a = (r * r - ri * ri + l * l) / (2.0 * l);
    let alfa = (a / r).clamp(-1.0, 1.0).acos();
    let beta = ((l - a) / ri).clamp(-1.0, 1.0).acos();
    let n = 40;
    let mut body = Vec::with_capacity(2 * n + 2);
    // vonkajší oblúk odvrátený od posunu: φ + α → φ + 2π − α
    for i in 0..=n {
        let u = phi + alfa + (std::f32::consts::TAU - 2.0 * alfa) * i as f32 / n as f32;
        body.push((cx + r * u.cos(), cy + r * u.sin()));
    }
    // vnútorný oblúk (časť vnútorného kruhu vo vonkajšom): okolo φ + π, od konca vonkajšieho oblúka späť
    let mut vnut: Vec<(f32, f32)> = (0..=n)
        .map(|i| {
            let u = phi + std::f32::consts::PI - beta + 2.0 * beta * i as f32 / n as f32;
            (cx + dx + ri * u.cos(), cy + dy + ri * u.sin())
        })
        .collect();
    if let (Some(&koniec), Some(&prvy), Some(&posl)) = (body.last(), vnut.first(), vnut.last()) {
        let d1 = (prvy.0 - koniec.0).hypot(prvy.1 - koniec.1);
        let d2 = (posl.0 - koniec.0).hypot(posl.1 - koniec.1);
        if d2 < d1 {
            vnut.reverse();
        }
    }
    body.extend(vnut);
    let body: Vec<(f32, f32)> = body.into_iter().map(|(x, y)| m.p(x, y)).collect();
    k.mnohouholnik(&body, f.mesiac);
}

/// Oblak: kruhy a zaoblený spodok. `dx`, `dy` posun, `n` mierka (1 = plný oblak ikony).
fn oblak(k: &mut Kreslic, m: M, c: Farba, dx: f32, dy: f32, n: f32) {
    let b = |px: f32, py: f32| m.p(dx + 50.0 + (px - 50.0) * n, dy + 50.0 + (py - 50.0) * n);
    let (x, y) = b(32.0, 60.0);
    k.kruh(x, y, m.d(16.0 * n), c);
    let (x, y) = b(52.0, 47.0);
    k.kruh(x, y, m.d(23.0 * n), c);
    let (x, y) = b(72.0, 58.0);
    k.kruh(x, y, m.d(17.0 * n), c);
    let (x0, y0) = b(16.0, 57.0);
    k.obdlznik(x0, y0, m.d(73.0 * n), m.d(19.0 * n), m.d(9.5 * n), c);
}

/// Oblak vo dvoch vrstvách: zadný tmavší (vpravo hore) a predný perlový s jemným svetlom zhora.
fn oblaky(k: &mut Kreslic, m: M, f: &FarbyIkon, dy: f32, predny: Farba) {
    if !f.ploche {
        oblak(k, m, f.oblak_zadny, 10.0, dy - 9.0, 0.72);
    }
    oblak(k, m, predny, 0.0, dy, 1.0);
    if f.svetlo_zhora {
        // svetlo zhora – ľahké zosvetlenie hornej časti stredného kruhu
        let (x, y) = m.p(50.0, dy + 40.0);
        let r = m.d(14.0);
        k.obdlznik_a(x - r, y - r, 2.0 * r, 2.0 * r, r, 0xFFFFFF, 40.0);
    }
}

/// Šikmé kvapky dažďa pod oblakom: `n` stĺpcov, `dlzka` (0–1 – mrholenie krátke).
fn kvapky(k: &mut Kreslic, m: M, c: Farba, n: usize, dlzka: f32, hrubka: f32, y0: f32) {
    let sirka = 52.0;
    for i in 0..n {
        let x = 50.0 - sirka / 2.0 + sirka * (i as f32 + 0.5) / n as f32;
        let y = y0 + if i % 2 == 1 { 5.0 } else { 0.0 };
        let d = 14.0 * dlzka;
        k.ciara(m.p(x + 2.5 * dlzka, y), m.p(x - 2.5 * dlzka, y + d), m.d(hrubka), c);
    }
}

/// Snehová vločka so stredom (cx, cy), polomer `r` (tri čiary s vetvičkami).
fn vlocka(k: &mut Kreslic, m: M, c: Farba, cx: f32, cy: f32, r: f32) {
    let h = (r * 0.26).max(1.6);
    for i in 0..3 {
        let u = (i as f32 * 60.0 + 90.0f32).to_radians();
        let (ux, uy) = (u.cos() * r, u.sin() * r);
        k.ciara(m.p(cx - ux, cy - uy), m.p(cx + ux, cy + uy), m.d(h), c);
        if r >= 6.0 {
            for s in [-1.0f32, 1.0] {
                let (bx, by) = (cx + s * ux * 0.55, cy + s * uy * 0.55);
                for v in [-1.0f32, 1.0] {
                    let w = u + v * 0.9;
                    let (wx, wy) = (w.cos() * r * 0.32 * s, w.sin() * r * 0.32 * s);
                    k.ciara(m.p(bx, by), m.p(bx + wx, by + wy), m.d(h * 0.8), c);
                }
            }
        }
    }
}

/// Pásy hmly (rovnaké, posunuté proti sebe).
fn pasy_hmly(k: &mut Kreslic, m: M, c: Farba, y0: f32) {
    for (i, (x1, x2)) in [(14.0, 74.0), (26.0, 86.0), (18.0, 66.0)].iter().enumerate() {
        let y = y0 + i as f32 * 10.0;
        k.ciara(m.p(*x1, y), m.p(*x2, y), m.d(6.0), c);
    }
}

/// Blesk (vyplnený lomený tvar).
fn blesk(k: &mut Kreslic, m: M, c: Farba, dx: f32) {
    let b = |px: f32, py: f32| m.p(px + dx, py);
    k.mnohouholnik(
        &[
            b(56.0, 64.0),
            b(40.0, 84.0),
            b(50.0, 84.0),
            b(43.0, 99.0),
            b(64.0, 77.0),
            b(53.0, 77.0),
            b(60.0, 64.0),
        ],
        c,
    );
}

/// Kvapka (zrážky) so stredom spodnej guľôčky (cx, cy) a polomerom `r`.
fn kvapka(k: &mut Kreslic, m: M, c: Farba, cx: f32, cy: f32, r: f32) {
    let mut body = Vec::with_capacity(40);
    body.push(m.p(cx, cy - r * 2.3));
    for i in 0..=32 {
        let u = (-25.0 + i as f32 * (230.0 / 32.0)).to_radians();
        body.push(m.p(cx + r * u.cos(), cy + r * u.sin()));
    }
    k.mnohouholnik(&body, c);
}

/// Oblúk vetra – lomená čiara po krátkych úsekoch (koniec stočený nahor).
fn vietor_oblak(k: &mut Kreslic, m: M, c: Farba, y: f32, x0: f32, dlzka: f32, hrubka: f32) {
    let x1 = x0 + dlzka;
    k.ciara(m.p(x0, y), m.p(x1, y), m.d(hrubka), c);
    // stočenie: štvrť až tri štvrte kruhu nad koncom
    let r = 7.0;
    let (cx, cy) = (x1, y - r);
    let mut pred = (x1, y);
    for i in 1..=12 {
        let u = (90.0 - i as f32 * 22.5f32).to_radians();
        let p = (cx + r * u.cos(), cy + r * u.sin());
        k.ciara(m.p(pred.0, pred.1), m.p(p.0, p.1), m.d(hrubka), c);
        pred = p;
    }
}

/// Polkruh slnka nad obzorom so stredom (cx, cy) – vyplnený mnohouholník.
fn pol_slnka(k: &mut Kreslic, m: M, c: Farba, cx: f32, cy: f32, r: f32) {
    let mut body = Vec::with_capacity(34);
    for i in 0..=32 {
        let u = (180.0 + i as f32 * (180.0 / 32.0)).to_radians();
        body.push(m.p(cx + r * u.cos(), cy + r * u.sin()));
    }
    k.mnohouholnik(&body, c);
}

/// Šípka hore (`hore`) alebo dole so stredom (cx, cy).
fn sipka(k: &mut Kreslic, m: M, c: Farba, cx: f32, cy: f32, hore: bool) {
    let s = if hore { -1.0 } else { 1.0 };
    k.ciara(m.p(cx, cy - 9.0 * s), m.p(cx, cy + 10.0 * s), m.d(5.0), c);
    k.ciara(m.p(cx, cy + 11.0 * s), m.p(cx - 7.0, cy + 4.0 * s), m.d(5.0), c);
    k.ciara(m.p(cx, cy + 11.0 * s), m.p(cx + 7.0, cy + 4.0 * s), m.d(5.0), c);
}

/// Nakreslí ikonu `i` veľkosti `s` (ľavý horný roh x, y) vektorovo.
pub fn kresli(k: &mut Kreslic, i: IkonaPocasia, x: f32, y: f32, s: f32, f: &FarbyIkon) {
    use IkonaPocasia::*;
    let m = M { x, y, q: s / 100.0 };
    let z = f.zaklad;
    match i {
        JasnoDen => slnko(k, m, f, 50.0, 50.0, 19.0, true),
        JasnoNoc => {
            mesiac(k, m, f, 48.0, 52.0, 27.0);
            if !f.ploche {
                for (hx, hy, hr) in [(78.0, 24.0, 2.6), (70.0, 40.0, 1.8), (84.0, 46.0, 1.6)] {
                    let (px, py) = m.p(hx, hy);
                    k.kruh(px, py, m.d(hr), f.mesiac);
                }
            }
        }
        TakmerJasnoDen => {
            slnko(k, m, f, 42.0, 40.0, 17.0, true);
            oblak(k, m, z.oblak, 18.0, 22.0, 0.55);
        }
        TakmerJasnoNoc => {
            mesiac(k, m, f, 42.0, 42.0, 22.0);
            oblak(k, m, z.oblak, 18.0, 22.0, 0.55);
        }
        PolojasnoDen => {
            slnko(k, m, f, 64.0, 32.0, 14.0, true);
            oblaky(k, m, f, 6.0, z.oblak);
        }
        PolojasnoNoc => {
            mesiac(k, m, f, 66.0, 30.0, 17.0);
            oblaky(k, m, f, 6.0, z.oblak);
        }
        Zamracene => oblaky(k, m, f, 2.0, z.oblak),
        Hmla => {
            oblaky(k, m, f, -14.0, z.oblak);
            pasy_hmly(k, m, z.hmla, 72.0);
        }
        NamrazaHmla => {
            oblaky(k, m, f, -14.0, z.oblak);
            pasy_hmly(k, m, z.hmla, 72.0);
            vlocka(k, m, f.lad, 84.0, 82.0, 8.0);
        }
        Mrholenie => {
            oblaky(k, m, f, -10.0, z.oblak);
            kvapky(k, m, z.dazd, 4, 0.45, 4.5, 76.0);
        }
        MrznuceMrholenie => {
            oblaky(k, m, f, -10.0, z.oblak);
            kvapky(k, m, z.dazd, 3, 0.45, 4.5, 76.0);
            vlocka(k, m, f.lad, 80.0, 86.0, 7.0);
        }
        Dazd => {
            oblaky(k, m, f, -10.0, z.oblak);
            kvapky(k, m, z.dazd, 3, 1.0, 5.0, 74.0);
        }
        SilnyDazd => {
            oblaky(k, m, f, -12.0, f.oblak_zadny);
            kvapky(k, m, z.dazd, 5, 1.2, 5.0, 72.0);
        }
        MrznuciDazd => {
            oblaky(k, m, f, -10.0, z.oblak);
            kvapky(k, m, z.dazd, 3, 1.0, 5.0, 74.0);
            vlocka(k, m, f.lad, 82.0, 86.0, 7.5);
        }
        Sneh => {
            oblaky(k, m, f, -12.0, z.oblak);
            for (cx, cy) in [(34.0, 82.0), (66.0, 82.0)] {
                vlocka(k, m, z.sneh, cx, cy, 8.5);
            }
        }
        SilneSnezenie => {
            oblaky(k, m, f, -14.0, z.oblak);
            for (cx, cy) in [(26.0, 78.0), (50.0, 88.0), (74.0, 78.0)] {
                vlocka(k, m, z.sneh, cx, cy, 8.5);
            }
        }
        SnehoveZrnka => {
            oblaky(k, m, f, -10.0, z.oblak);
            for (cx, cy) in [(30.0, 80.0), (44.0, 90.0), (58.0, 80.0), (72.0, 90.0)] {
                let (px, py) = m.p(cx, cy);
                k.kruh(px, py, m.d(3.4), z.sneh);
            }
        }
        PrehankyDen | PrehankyNoc => {
            if i == PrehankyDen {
                slnko(k, m, f, 70.0, 28.0, 13.0, true);
            } else {
                mesiac(k, m, f, 70.0, 28.0, 15.0);
            }
            oblak(k, m, z.oblak, 0.0, -6.0, 0.92);
            kvapky(k, m, z.dazd, 3, 0.9, 5.0, 74.0);
        }
        SilnePrehanky => {
            slnko(k, m, f, 72.0, 26.0, 11.0, false);
            oblaky(k, m, f, -10.0, f.oblak_zadny);
            kvapky(k, m, z.dazd, 4, 1.2, 5.0, 72.0);
        }
        SnehovePrehankyDen | SnehovePrehankyNoc => {
            if i == SnehovePrehankyDen {
                slnko(k, m, f, 70.0, 28.0, 13.0, true);
            } else {
                mesiac(k, m, f, 70.0, 28.0, 15.0);
            }
            oblak(k, m, z.oblak, 0.0, -6.0, 0.92);
            for (cx, cy) in [(34.0, 84.0), (64.0, 84.0)] {
                vlocka(k, m, z.sneh, cx, cy, 7.5);
            }
        }
        Burka => {
            oblaky(k, m, f, -12.0, f.oblak_zadny);
            blesk(k, m, z.blesk, 0.0);
            kvapky(k, m, z.dazd, 2, 0.8, 4.5, 72.0);
        }
        BurkaSKrupobitim => {
            oblaky(k, m, f, -12.0, f.oblak_zadny);
            blesk(k, m, z.blesk, -6.0);
            for (cx, cy) in [(26.0, 80.0), (74.0, 78.0), (70.0, 92.0)] {
                let (px, py) = m.p(cx, cy);
                k.kruh(px, py, m.d(4.2), f.lad);
            }
        }
        Vietor => {
            vietor_oblak(k, m, z.oblak, 36.0, 12.0, 56.0, 6.0);
            vietor_oblak(k, m, z.hmla, 56.0, 20.0, 62.0, 6.0);
            vietor_oblak(k, m, z.oblak, 76.0, 12.0, 40.0, 6.0);
        }
        Zrazky => kvapka(k, m, z.dazd, 50.0, 62.0, 22.0),
        Teplomer => {
            let (x0, y0) = m.p(42.0, 10.0);
            k.obdlznik(x0, y0, m.d(16.0), m.d(62.0), m.d(8.0), z.oblak);
            let (cx, cy) = m.p(50.0, 76.0);
            k.kruh(cx, cy, m.d(15.0), z.oblak);
            let (x1, y1) = m.p(46.0, 34.0);
            k.obdlznik(x1, y1, m.d(8.0), m.d(42.0), m.d(4.0), f.teplo);
            k.kruh(cx, cy, m.d(10.0), f.teplo);
        }
        VychodSlnka | ZapadSlnka => {
            if !f.ploche {
                ziara(k, m, 50.0, 66.0, 34.0, f.ziara);
            }
            pol_slnka(k, m, z.slnko, 50.0, 66.0, 20.0);
            for u in [200.0f32, 235.0, 270.0, 305.0, 340.0] {
                let u = u.to_radians();
                k.ciara(
                    m.p(50.0 + 27.0 * u.cos(), 66.0 + 27.0 * u.sin()),
                    m.p(50.0 + 35.0 * u.cos(), 66.0 + 35.0 * u.sin()),
                    m.d(5.0),
                    z.slnko,
                );
            }
            k.ciara(m.p(10.0, 70.0), m.p(90.0, 70.0), m.d(5.0), z.oblak);
            sipka(k, m, z.oblak, 50.0, 86.0, i == VychodSlnka);
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Všetky kódy Open-Meteo majú vlastnú ikonu (nie náhradu podľa hrubého stavu) a deň a noc sa líšia tam, kde má.
    #[test]
    fn h383_kody_open_meteo_maju_ikonu() {
        use IkonaPocasia::*;
        let kody: [(u8, IkonaPocasia, IkonaPocasia); 28] = [
            (0, JasnoDen, JasnoNoc),
            (1, TakmerJasnoDen, TakmerJasnoNoc),
            (2, PolojasnoDen, PolojasnoNoc),
            (3, Zamracene, Zamracene),
            (45, Hmla, Hmla),
            (48, NamrazaHmla, NamrazaHmla),
            (51, Mrholenie, Mrholenie),
            (53, Mrholenie, Mrholenie),
            (55, Mrholenie, Mrholenie),
            (56, MrznuceMrholenie, MrznuceMrholenie),
            (57, MrznuceMrholenie, MrznuceMrholenie),
            (61, Dazd, Dazd),
            (63, Dazd, Dazd),
            (65, SilnyDazd, SilnyDazd),
            (66, MrznuciDazd, MrznuciDazd),
            (67, MrznuciDazd, MrznuciDazd),
            (71, Sneh, Sneh),
            (73, Sneh, Sneh),
            (75, SilneSnezenie, SilneSnezenie),
            (77, SnehoveZrnka, SnehoveZrnka),
            (80, PrehankyDen, PrehankyNoc),
            (81, PrehankyDen, PrehankyNoc),
            (82, SilnePrehanky, SilnePrehanky),
            (85, SnehovePrehankyDen, SnehovePrehankyNoc),
            (86, SnehovePrehankyDen, SnehovePrehankyNoc),
            (95, Burka, Burka),
            (96, BurkaSKrupobitim, BurkaSKrupobitim),
            (99, BurkaSKrupobitim, BurkaSKrupobitim),
        ];
        for (kod, den, noc) in kody {
            assert_eq!(IkonaPocasia::z_wmo(kod, true), den, "kód {kod} deň");
            assert_eq!(IkonaPocasia::z_wmo(kod, false), noc, "kód {kod} noc");
        }
        // každý bajt dá ikonu počasia (nie pomocnú)
        for kod in 0..=255u8 {
            let i = IkonaPocasia::z_wmo(kod, true);
            assert!(i.index() < 24, "kód {kod} → {i:?}");
        }
        // mená súborov: číslo = poradie + 1, bez opakovania
        for (n, i) in IkonaPocasia::VSETKY.iter().enumerate() {
            assert_eq!(i.index(), n);
            assert!(i.subor().starts_with(&format!("{:02}-", n + 1)), "{}", i.subor());
        }
    }

    /// Každá ikona niečo nakreslí v každej téme a nevyjde zo svojho štvorca (s rezervou na vyhladenie a žiaru).
    #[test]
    fn h383_ikony_kreslia_v_stvorci() {
        for t in crate::tema::TEMY {
            let f = farby_ikon(t);
            for i in IkonaPocasia::VSETKY {
                let mut k = Kreslic::novy(200.0, 200.0, 1.0, 0x000000);
                kresli(&mut k, i, 50.0, 50.0, 100.0, &f);
                let p = &k.p;
                let (mut zmenene, mut mimo) = (0, 0);
                for y in 0..200 {
                    for x in 0..200 {
                        if p.body[y * 200 + x] & 0xFFFFFF != 0 {
                            zmenene += 1;
                            if !(42..158).contains(&x) || !(42..158).contains(&y) {
                                mimo += 1;
                            }
                        }
                    }
                }
                assert!(zmenene > 300, "{} {i:?}: nič nenakreslené ({zmenene})", t.meno);
                assert_eq!(mimo, 0, "{} {i:?}: {mimo} bodov mimo štvorca", t.meno);
            }
        }
    }
}

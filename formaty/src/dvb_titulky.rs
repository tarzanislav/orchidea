//! **Obrazové titulky vysielania – DVB** vlastným kódom: segmenty, strana, oblasti, palety a objekty → body ARGB
//! v tom istom tvare ako titulky Blu-ray ([`crate::pgs::Zobrazenie`]).
//!
//! **Zdroj:** norma ETSI EN 300 743 V1.5.1 (2014-01), voľne dostupná na etsi.org: syntax segmentov (7.2), kódy bodov
//! (7.2.5.2), zmenšenie počtu farieb (9), predvolené palety a mapy (10). Cudzí kód sa nečítal.
//!
//! **Ako to funguje:** strana (page) hovorí, ktoré oblasti (regions) sú kde na obrazovke. Oblasť je obdĺžnik bodov
//! s paletou, do ktorého sa kreslia objekty. Oblasti a palety platia celú epochu, čiže až po stranu so stavom „nová
//! strana“; medzitým prichádzajú len zmeny. Skupina segmentov sa končí segmentom [`KONIEC`], v starších tokoch koncom
//! paketu.
//!
//! **Čo sa z normy nedalo určiť, je tu ako predpoklad:**
//! - mapa farieb platí pre celý objekt (obe polia) a „nemenná farba“ sa porovnáva až po mape;
//! - nová oblasť bez príznaku vyplnenia začína kódom 0;
//! - farby sa prevádzajú podľa ITU-R BT.601 aj pri veľkom rozlíšení (norma iné odporúčanie neuvádza);
//! - keď čísla strán nie sú známe, platí prvá strana v toku.
//!
//! Znakové objekty (písmo v prijímači) a posun pre 3D sa preskočia, vysielanie ich bežne nepoužíva.

use crate::pgs::{ObrazokPgs, Zobrazenie, ycbcr_na_argb};
use std::collections::{HashMap, HashSet};

/// Druhy segmentov (norma, tabuľka 2).
pub const STRANA: u8 = 0x10;
pub const OBLAST: u8 = 0x11;
pub const PALETA: u8 = 0x12;
pub const OBJEKT: u8 = 0x13;
pub const OBRAZOVKA: u8 = 0x14;
pub const KONIEC: u8 = 0x80;

/// Každý segment sa začína týmto bajtom.
const ZNACKA: u8 = 0x0F;
/// Najviac bodov všetkých oblastí spolu – ochrana pamäte.
const NAJVIAC_BODOV: usize = 4096 * 4096;
/// Najviac objektov v oblasti – ochrana času.
const NAJVIAC_OBJEKTOV: usize = 256;

/// Čo má byť na obrazovke a najviac ako dlho.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StranaTitulkov {
    pub zobrazenie: Zobrazenie,
    /// po toľkých sekundách titulky zmiznú, ak dovtedy nepríde ďalšia strana
    pub trva_s: u8,
}

/// Bajty z jedného miesta segmentu; za koncom dát nič.
fn u16_be(d: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(i)?, *d.get(i + 1)?]))
}

#[derive(Debug, Clone)]
struct Oblast {
    sirka: usize,
    vyska: usize,
    /// bitov na bod: 2, 4 alebo 8
    hlbka: u8,
    paleta: u8,
    body: Vec<u8>,
    /// objekty, ktoré sa majú do oblasti nakresliť: číslo, vľavo, hore
    objekty: Vec<(u16, usize, usize)>,
}

/// Paleta má tri podoby podľa hĺbky oblasti; farby sú ARGB.
#[derive(Debug, Clone)]
struct Farby {
    dva: [u32; 4],
    styri: [u32; 16],
    osem: [u32; 256],
}

impl Default for Farby {
    /// Predvolené palety normy (10.1 až 10.3). Najvyšší bit čísla farby je `b1`.
    fn default() -> Self {
        let argb = |a: u32, z: [u32; 3]| (a << 24) | (z[0] << 16) | (z[1] << 8) | z[2];
        let osem = std::array::from_fn(|i| {
            let bit = |n: u32| (i as u32 >> (8 - n)) & 1;
            // červená, zelená a modrá majú po jednom slabom a silnom bite
            let zlozky = |slaby: u32, silny: u32, zaklad: u32| {
                [(8, 4), (7, 3), (6, 2)].map(|(a, b)| (bit(a) * slaby + bit(b) * silny + zaklad).min(255))
            };
            match (bit(1), bit(5)) {
                (0, 0) if i == 0 => 0,
                (0, 0) if i < 8 => argb(64, zlozky(255, 0, 0)),
                (0, 0) => argb(255, zlozky(85, 170, 0)),
                (0, _) => argb(128, zlozky(85, 170, 0)),
                (_, 0) => argb(255, zlozky(43, 85, 128)),
                _ => argb(255, zlozky(43, 85, 0)),
            }
        });
        let styri = std::array::from_fn(|i| {
            let sila = if i < 8 { 255 } else { 128 };
            let z = [0, 1, 2].map(|b| ((i as u32 >> b) & 1) * sila);
            if i == 0 { 0 } else { argb(255, z) }
        });
        Self { dva: [0, 0xffff_ffff, 0xff00_0000, 0xff80_8080], styri, osem }
    }
}

impl Farby {
    fn farba(&self, hlbka: u8, kod: u8) -> u32 {
        match hlbka {
            2 => self.dva[usize::from(kod & 3)],
            4 => self.styri[usize::from(kod & 15)],
            _ => self.osem[usize::from(kod)],
        }
    }

    /// Zmeny z tela segmentu palety za číslom palety a verziou.
    fn zmen(&mut self, mut d: &[u8]) {
        while let [cislo, priznaky, zvysok @ ..] = d {
            let ([y, cr, cb, t], dalej) = if priznaky & 1 != 0 {
                let [y, cr, cb, t, dalej @ ..] = zvysok else { return };
                ([*y, *cr, *cb, *t], dalej)
            } else {
                // skrátený zápis: 6, 4, 4 a 2 horné bity
                let [a, b, dalej @ ..] = zvysok else { return };
                ([a & 0xFC, (a << 6) | ((b >> 2) & 0x30), (b << 2) & 0xF0, b << 6], dalej)
            };
            // jas 0 znamená úplne priehľadné
            let f = if y == 0 { 0 } else { ycbcr_na_argb(y, cb, cr, 255 - t, false) };
            let i = usize::from(*cislo);
            if priznaky & 0x80 != 0 && i < 4 {
                self.dva[i] = f;
            }
            if priznaky & 0x40 != 0 && i < 16 {
                self.styri[i] = f;
            }
            if priznaky & 0x20 != 0 {
                self.osem[i] = f;
            }
            d = dalej;
        }
    }
}

/// Prevod kódu bodu na hĺbku oblasti: predvolené mapy normy (10.4 až 10.6), kým objekt nepošle vlastné.
struct Mapy {
    dva_styri: [u8; 4],
    dva_osem: [u8; 4],
    styri_osem: [u8; 16],
}

impl Mapy {
    fn predvolene() -> Self {
        Self {
            dva_styri: [0, 7, 8, 15],
            dva_osem: [0, 0x77, 0x88, 0xFF],
            styri_osem: std::array::from_fn(|i| i as u8 * 0x11),
        }
    }

    fn kod(&self, zdroj: u8, oblast: u8, kod: u8) -> u8 {
        // zmenšenie na 4 farby: horný bit ostáva, dolný povie, či bol nastavený niektorý z ďalších troch
        let na_dva = |k: u8| ((k >> 2) & 2) | u8::from(k & 7 != 0);
        match (zdroj, oblast) {
            (2, 4) => self.dva_styri[usize::from(kod & 3)],
            (2, 8) => self.dva_osem[usize::from(kod & 3)],
            (4, 8) => self.styri_osem[usize::from(kod & 15)],
            (4, 2) => na_dva(kod),
            (8, 2) => na_dva(kod >> 4),
            (8, 4) => kod >> 4,
            _ => kod,
        }
    }
}

/// Čítanie po bitoch od najvyššieho.
struct Bity<'a> {
    d: &'a [u8],
    bit: usize,
}

impl Bity<'_> {
    fn daj(&mut self, n: usize) -> Option<u8> {
        let mut v = 0;
        for _ in 0..n {
            v = (v << 1) | ((self.d.get(self.bit / 8)? >> (7 - self.bit % 8)) & 1);
            self.bit += 1;
        }
        Some(v)
    }

    fn zarovnaj(&mut self) {
        self.bit = self.bit.next_multiple_of(8);
    }

    /// Dĺžka behu v `n` bitoch zmenšená o `posun`, za ňou kód farby.
    fn dlhy(&mut self, n: usize, posun: usize, hlbka: u8) -> Option<(usize, u8)> {
        Some((usize::from(self.daj(n)?) + posun, self.daj(usize::from(hlbka))?))
    }

    /// Ďalší beh rovnakých bodov: počet a kód. `None` = koniec reťazca alebo dát.
    fn beh(&mut self, hlbka: u8) -> Option<(usize, u8)> {
        let kod = self.daj(usize::from(hlbka))?;
        if kod != 0 {
            return Some((1, kod));
        }
        let druhy = self.daj(1)? == 1;
        match hlbka {
            2 if druhy => self.dlhy(3, 3, hlbka),
            2 => match self.daj(1)? {
                1 => Some((1, 0)),
                _ => match self.daj(2)? {
                    0 => None,
                    1 => Some((2, 0)),
                    2 => self.dlhy(4, 12, hlbka),
                    _ => self.dlhy(8, 29, hlbka),
                },
            },
            4 if !druhy => self.daj(3).filter(|&n| n > 0).map(|n| (usize::from(n) + 2, 0)),
            4 => match self.daj(1)? {
                0 => self.dlhy(2, 4, hlbka),
                _ => match self.daj(2)? {
                    0 => Some((1, 0)),
                    1 => Some((2, 0)),
                    2 => self.dlhy(4, 9, hlbka),
                    _ => self.dlhy(8, 25, hlbka),
                },
            },
            _ if druhy => self.dlhy(7, 0, hlbka),
            _ => self.daj(7).filter(|&n| n > 0).map(|n| (usize::from(n), 0)),
        }
    }
}

impl Oblast {
    /// Nakreslí jedno pole objektu (každý druhý riadok od `y`) s ľavým okrajom `x0`; čo presahuje, sa oreže.
    fn nakresli(&mut self, x0: usize, mut y: usize, d: &[u8], mapy: &mut Mapy, nemenna: bool) {
        let (mut b, mut x) = (Bity { d, bit: 0 }, x0);
        while let Some(druh) = b.daj(8) {
            let hlbka = match druh {
                0x10 => 2,
                0x11 => 4,
                0x12 => 8,
                0x20 => {
                    mapy.dva_styri = std::array::from_fn(|_| b.daj(4).unwrap_or(0));
                    continue;
                }
                0x21 => {
                    mapy.dva_osem = std::array::from_fn(|_| b.daj(8).unwrap_or(0));
                    continue;
                }
                0x22 => {
                    mapy.styri_osem = std::array::from_fn(|_| b.daj(8).unwrap_or(0));
                    continue;
                }
                // koniec riadku
                0xF0 => {
                    x = x0;
                    y += 2;
                    continue;
                }
                // neznámy blok nemá dĺžku, ďalej sa čítať nedá
                _ => return,
            };
            while let Some((n, kod)) = b.beh(hlbka) {
                let kod = mapy.kod(hlbka, self.hlbka, kod);
                let (od, po) = (x.min(self.sirka), (x + n).min(self.sirka));
                x += n;
                if y < self.vyska && !(nemenna && kod == 1) {
                    self.body[y * self.sirka + od..y * self.sirka + po].fill(kod);
                }
            }
            b.zarovnaj();
        }
    }
}

/// Zloženie strany: ako dlho platí a kde sú jej oblasti.
#[derive(Debug, Clone)]
struct Zlozenie {
    trva_s: u8,
    oblasti: Vec<(u8, u16, u16)>,
}

/// Dekodér titulkov DVB; drží stav epochy medzi paketmi.
#[derive(Debug, Clone)]
pub struct DekoderDvb {
    /// číslo našej strany
    strana: Option<u16>,
    /// strana so spoločnými objektmi a paletami
    doplnkova: Option<u16>,
    /// strany iných titulkov v tom istom toku
    cudzie: HashSet<u16>,
    /// rozmer obrazovky titulkov a miesto okna, do ktorého sa kreslia
    obrazovka: (u16, u16),
    okno: (u16, u16),
    zlozenie: Option<Zlozenie>,
    oblasti: HashMap<u8, Oblast>,
    palety: HashMap<u8, Farby>,
    zmenene: bool,
}

impl DekoderDvb {
    /// `konfiguracia` = údaje stopy z Matrosky alebo z deskriptora vysielania: číslo strany (2 B) a číslo doplnkovej
    /// strany (2 B). Keď chýbajú, vyberie sa prvá strana v toku.
    pub fn novy(konfiguracia: &[u8]) -> Self {
        Self {
            strana: u16_be(konfiguracia, 0),
            doplnkova: u16_be(konfiguracia, 2),
            cudzie: HashSet::new(),
            // bez segmentu obrazovky ide o vysielanie v pôvodnom rozlíšení
            obrazovka: (720, 576),
            okno: (0, 0),
            zlozenie: None,
            oblasti: HashMap::new(),
            palety: HashMap::new(),
            zmenene: false,
        }
    }

    /// Zabudne obraz (posun vo filme), vybraná strana ostáva.
    pub fn zabudni(&mut self) {
        self.zlozenie = None;
        self.oblasti.clear();
        self.palety.clear();
        self.zmenene = false;
    }

    /// Spracuje obsah jedného paketu (PES vo vysielaní, blok v Matroske) a vráti strany, ktoré ním vznikli.
    /// Poškodené a neznáme segmenty preskočí.
    pub fn paket(&mut self, d: &[u8]) -> Vec<StranaTitulkov> {
        // vo vysielaní sú pred segmentmi dva bajty hlavičky, v Matroske nie
        let mut d = d.strip_prefix(&[0x20, 0]).unwrap_or(d);
        let mut von = Vec::new();
        while let [ZNACKA, druh, s1, s2, n1, n2, zvysok @ ..] = d {
            let n = usize::from(u16::from_be_bytes([*n1, *n2]));
            let Some((telo, dalej)) = zvysok.split_at_checked(n) else { break };
            d = dalej;
            let strana = u16::from_be_bytes([*s1, *s2]);
            if !self.patri(*druh, strana) {
                continue;
            }
            if *druh == KONIEC {
                von.extend(self.vykresli());
            } else if self.segment(*druh, telo).is_some() {
                self.zmenene = true;
            }
        }
        von.extend(self.vykresli());
        von
    }

    fn patri(&mut self, druh: u8, strana: u16) -> bool {
        if druh == STRANA && self.strana.is_none() {
            self.strana = Some(strana);
        }
        match self.strana {
            Some(s) if s == strana => return true,
            Some(_) if matches!(druh, STRANA | OBLAST) => {
                self.cudzie.insert(strana);
            }
            None => return druh == OBRAZOVKA,
            _ => {}
        }
        matches!(druh, PALETA | OBJEKT)
            && self.doplnkova.map_or_else(|| !self.cudzie.contains(&strana), |x| x == strana)
    }

    /// `None` = segment sa nepoužil.
    fn segment(&mut self, druh: u8, d: &[u8]) -> Option<()> {
        match druh {
            OBRAZOVKA => {
                self.obrazovka = (u16_be(d, 1)?.checked_add(1)?, u16_be(d, 3)?.checked_add(1)?);
                let ma_okno = d[0] & 8 != 0;
                self.okno = if ma_okno { (u16_be(d, 5)?, u16_be(d, 9)?) } else { (0, 0) };
            }
            STRANA => {
                let (trva_s, stav) = (*d.first()?, (*d.get(1)? >> 2) & 3);
                if stav == 2 {
                    self.oblasti.clear();
                    self.palety.clear();
                }
                let oblasti = d[2..].chunks_exact(6);
                let oblasti = oblasti.filter_map(|o| Some((o[0], u16_be(o, 2)?, u16_be(o, 4)?))).collect();
                self.zlozenie = Some(Zlozenie { trva_s, oblasti });
            }
            OBLAST => self.oblast(d)?,
            PALETA => self.palety.entry(*d.first()?).or_default().zmen(d.get(2..)?),
            OBJEKT => self.objekt(d)?,
            _ => return None,
        }
        Some(())
    }

    fn oblast(&mut self, d: &[u8]) -> Option<()> {
        let cislo = *d.first()?;
        let vyplnit = d.get(1)? & 8 != 0;
        let (sirka, vyska) = (usize::from(u16_be(d, 2)?), usize::from(u16_be(d, 4)?));
        let hlbka = match (d.get(6)? >> 2) & 7 {
            1 => 2,
            2 => 4,
            3 => 8,
            _ => return None,
        };
        let (paleta, pozadie8, pozadie) = (*d.get(7)?, *d.get(8)?, *d.get(9)?);
        let pozadie = match hlbka {
            2 => (pozadie >> 2) & 3,
            4 => pozadie >> 4,
            _ => pozadie8,
        };
        let mut objekty = Vec::new();
        let mut i = 10;
        while let (Some(id), Some(x), Some(y)) = (u16_be(d, i), u16_be(d, i + 2), u16_be(d, i + 4))
            && objekty.len() < NAJVIAC_OBJEKTOV
        {
            objekty.push((id, usize::from(x & 0xFFF), usize::from(y & 0xFFF)));
            // znakové objekty majú navyše farbu písma a pozadia
            i += if matches!(x >> 14, 1 | 2) { 8 } else { 6 };
        }
        let predosla = self.oblasti.remove(&cislo);
        let mut body = predosla
            .filter(|o| (o.sirka, o.vyska, o.hlbka) == (sirka, vyska, hlbka))
            .map(|o| o.body)
            .unwrap_or_default();
        if body.is_empty() {
            let zabrate: usize = self.oblasti.values().map(|o| o.body.len()).sum();
            if sirka == 0 || vyska == 0 || sirka * vyska > NAJVIAC_BODOV - zabrate.min(NAJVIAC_BODOV) {
                return None;
            }
            body = vec![0; sirka * vyska];
        }
        if vyplnit {
            body.fill(pozadie);
        }
        self.oblasti.insert(cislo, Oblast { sirka, vyska, hlbka, paleta, body, objekty });
        Some(())
    }

    fn objekt(&mut self, d: &[u8]) -> Option<()> {
        let id = u16_be(d, 0)?;
        let priznaky = *d.get(2)?;
        if priznaky & 0x0C != 0 {
            // znaky alebo iné kódovanie
            return None;
        }
        let (n, m) = (usize::from(u16_be(d, 3)?), usize::from(u16_be(d, 5)?));
        let horne = d.get(7..7 + n)?;
        // bez dolného poľa sa zopakuje horné
        let dolne = if m == 0 { horne } else { d.get(7 + n..7 + n + m)? };
        for o in self.oblasti.values_mut() {
            for (_, x, y) in o.objekty.clone().into_iter().filter(|z| z.0 == id) {
                let mut mapy = Mapy::predvolene();
                for (pole, data) in [horne, dolne].into_iter().enumerate() {
                    o.nakresli(x, y + pole, data, &mut mapy, priznaky & 2 != 0);
                }
            }
        }
        Some(())
    }

    /// Obrázky strany, ak sa od posledného vykreslenia niečo zmenilo.
    fn vykresli(&mut self) -> Option<StranaTitulkov> {
        if !std::mem::take(&mut self.zmenene) {
            return None;
        }
        let z = self.zlozenie.as_ref()?;
        let predvolena = Farby::default();
        let mut obrazky = Vec::new();
        for &(cislo, x, y) in &z.oblasti {
            let Some(o) = self.oblasti.get(&cislo) else { continue };
            let (x, y) = (x.saturating_add(self.okno.0), y.saturating_add(self.okno.1));
            let sirka = o.sirka.min(usize::from(self.obrazovka.0.saturating_sub(x)));
            let vyska = o.vyska.min(usize::from(self.obrazovka.1.saturating_sub(y)));
            if sirka == 0 || vyska == 0 {
                continue;
            }
            let farby = self.palety.get(&o.paleta).unwrap_or(&predvolena);
            let riadky = o.body.chunks_exact(o.sirka).take(vyska);
            let argb: Vec<u32> = riadky.flat_map(|r| &r[..sirka]).map(|&k| farby.farba(o.hlbka, k)).collect();
            if argb.iter().any(|b| b >> 24 != 0) {
                obrazky.push(ObrazokPgs { x, y, sirka: sirka as u16, vyska: vyska as u16, argb });
            }
        }
        let zobrazenie = Zobrazenie { pts_ms: 0, video: self.obrazovka, obrazky };
        Some(StranaTitulkov { zobrazenie, trva_s: z.trva_s })
    }
}

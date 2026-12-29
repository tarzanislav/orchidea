//! **Obrazové titulky DVD – VobSub** vlastným kódom: jednotka titulkov (SPU) z Matrosky `S_VOBSUB` → body ARGB v tom
//! istom tvare ako titulky Blu-ray ([`crate::pgs::Zobrazenie`]).
//!
//! **Zdroj:** verejný opis jednotky „Sub-Pictures“ z DVD-Video Information (dvd.sourceforge.net/dvdinfo/spu.html) –
//! hlavička, tvary behov, príkazy a jednotka času; uloženie v Matroske podľa matroska.org (subtitles). Norma DVD-Video
//! nie je verejná a nepoužila sa, cudzí kód sa nečítal. Zápis v registri `zdroje.json`.
//!
//! **Ako to funguje:** jednotka má obrázok s dvoma bitmi na bod, zvlášť nepárne a párne riadky, a tabuľku príkazov
//! s časom. Príkazy priradia štyrom kódom bodov farbu z palety šestnástich farieb a krytie, určia miesto na obrazovke
//! a zapnú alebo vypnú zobrazenie. Paleta a rozmer obrazovky sú v konfigurácii stopy (text zo súboru .idx).
//!
//! **Čo opis neuvádza, je tu ako predpoklad:**
//! - čas príkazov sa ráta od času jednotky, nie od predošlých príkazov;
//! - paleta v konfigurácii je RGB, prvé číslo je farba 0 (potvrdil nezávislý rozhodca FFmpeg,
//!   `pc/prehravanie/nastroje/dvd_rozhodca.py`);
//! - posledný stĺpec a riadok miesta patria k obrázku;
//! - zmena farieb uprostred obrázka (`CHG_COLCON`, karaoke) sa vynechá, titulky ostanú v základných farbách.

use crate::pgs::{ObrazokPgs, Zobrazenie};

/// Obrazovka DVD v Európe; platí, keď ju konfigurácia neuvádza.
const OBRAZOVKA: (u16, u16) = (720, 576);
const NAJVIAC_STRANA: u16 = 4096;
/// Najviac skupín príkazov v jednotke – ochrana času.
const NAJVIAC_SKUPIN: usize = 256;

/// Čo má byť na obrazovke od okamihu `po_ns` po čase paketu (prázdne `obrazky` = nič).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZmenaDvd {
    pub po_ns: i64,
    pub zobrazenie: Zobrazenie,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DekoderVobSub {
    obrazovka: (u16, u16),
    /// posun celých titulkov
    posun: (i32, i32),
    /// RGB
    paleta: [u32; 16],
}

/// Stav, ktorý menia príkazy; prvý údaj v poliach patrí kódu 0 (pozadie).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Prikazy {
    svieti: bool,
    farby: [u8; 4],
    krytie: [u8; 4],
    /// vľavo, vpravo, hore, dole; vrátane
    miesto: Option<[u16; 4]>,
    /// kde sa začínajú nepárne a párne riadky
    data: Option<[usize; 2]>,
}

fn u16_be(d: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(i)?, *d.get(i + 1)?]))
}

/// Štyri hodnoty po štyroch bitoch, od kódu 3 po kód 0 → podľa kódu.
fn podla_kodu(d: &[u8]) -> Option<[u8; 4]> {
    let (a, b) = (*d.first()?, *d.get(1)?);
    Some([b & 15, b >> 4, a & 15, a >> 4])
}

/// Dve hodnoty po dvanástich bitoch.
fn dvojica(d: &[u8]) -> Option<[u16; 2]> {
    let [a, b, c] = [*d.first()?, *d.get(1)?, *d.get(2)?].map(u16::from);
    Some([a << 4 | b >> 4, (b & 15) << 8 | c])
}

impl Prikazy {
    /// Vykoná skupinu príkazov; pri neznámom príkaze alebo konci dát skončí s tým, čo už vie.
    fn vykonaj(&mut self, mut d: &[u8]) -> Option<()> {
        loop {
            let (&prikaz, zvysok) = d.split_first()?;
            let dlzka = match prikaz {
                // aj vynútené zobrazenie: stopu si vybral človek, ukáže sa všetko
                0x00 | 0x01 => {
                    self.svieti = true;
                    0
                }
                0x02 => {
                    self.svieti = false;
                    0
                }
                0x03 => {
                    self.farby = podla_kodu(zvysok)?;
                    2
                }
                0x04 => {
                    self.krytie = podla_kodu(zvysok)?;
                    2
                }
                0x05 => {
                    let ([x0, x1], [y0, y1]) = (dvojica(zvysok)?, dvojica(zvysok.get(3..)?)?);
                    self.miesto = Some([x0, x1, y0, y1]);
                    6
                }
                0x06 => {
                    self.data = Some([u16_be(zvysok, 0)?.into(), u16_be(zvysok, 2)?.into()]);
                    4
                }
                0x07 => usize::from(u16_be(zvysok, 0)?).max(2),
                _ => return None,
            };
            d = zvysok.get(dlzka..)?;
        }
    }
}

/// Číta po štyroch bitoch; za koncom dát nič.
struct Stvorice<'a> {
    d: &'a [u8],
    /// poradie štvorice
    i: usize,
}

impl Stvorice<'_> {
    fn dalsia(&mut self) -> Option<u16> {
        let b = *self.d.get(self.i / 2)?;
        let v = if self.i.is_multiple_of(2) { b >> 4 } else { b & 15 };
        self.i += 1;
        Some(v.into())
    }

    /// Beh: koľko bodov (0 = po koniec riadka) a ich kód. Čím dlhší beh, tým viac núl na začiatku a štvoríc.
    fn beh(&mut self) -> Option<(usize, u8)> {
        let mut v = self.dalsia()?;
        for najmenej in [0x4, 0x10, 0x40] {
            if v >= najmenej {
                break;
            }
            v = v << 4 | self.dalsia()?;
        }
        Some((usize::from(v >> 2), (v & 3) as u8))
    }

    /// Jeden riadok; ďalší sa začína celým bajtom. `None` = dáta sa skončili.
    fn riadok(&mut self, body: &mut [u8]) -> Option<()> {
        let mut x = 0;
        while x < body.len() {
            let (n, kod) = self.beh()?;
            let koniec = if n == 0 { body.len() } else { (x + n).min(body.len()) };
            body[x..koniec].fill(kod);
            x = koniec;
        }
        self.i = self.i.next_multiple_of(2);
        Some(())
    }
}

/// Hodnota riadka `kluc: …` konfigurácie.
fn hodnota<'a>(t: &'a str, kluc: &str) -> Option<&'a str> {
    t.lines().find_map(|r| r.trim().strip_prefix(kluc)?.trim_start().strip_prefix(':')).map(str::trim)
}

impl DekoderVobSub {
    /// `konfiguracia` je text zo súboru .idx (`CodecPrivate`).
    pub fn novy(konfiguracia: &[u8]) -> Self {
        let t = String::from_utf8_lossy(konfiguracia);
        let dve = |h: &str, delic| {
            let (a, b) = h.split_once(delic)?;
            Some((a.trim().parse::<i32>().ok()?, b.trim().parse::<i32>().ok()?))
        };
        let rozmer = |v: i32| u16::try_from(v).ok().filter(|v| (1..=NAJVIAC_STRANA).contains(v));
        let obrazovka = hodnota(&t, "size")
            .and_then(|h| dve(h, 'x'))
            .and_then(|(s, v)| rozmer(s).zip(rozmer(v)))
            .unwrap_or(OBRAZOVKA);
        // bez palety aspoň rozoznateľné stupne sivej
        let mut paleta = std::array::from_fn(|i| i as u32 * 0x11_1111);
        if let Some(h) = hodnota(&t, "palette") {
            for (p, c) in paleta.iter_mut().zip(h.split(',')) {
                *p = u32::from_str_radix(c.trim(), 16).map_or(*p, |c| c & 0xff_ffff);
            }
        }
        let posun = hodnota(&t, "org").and_then(|h| dve(h, ',')).unwrap_or_default();
        Self { obrazovka, posun, paleta }
    }

    /// Zmeny z jednej jednotky v poradí. Z poškodenej ostane, čo sa dalo prečítať.
    pub fn paket(&self, d: &[u8]) -> Vec<ZmenaDvd> {
        let velkost = u16_be(d, 0).map_or(0, usize::from);
        let d = &d[..velkost.min(d.len())];
        let mut zmeny: Vec<ZmenaDvd> = Vec::new();
        let mut p = Prikazy::default();
        let mut kde = u16_be(d, 2).map_or(0, usize::from);
        for _ in 0..NAJVIAC_SKUPIN {
            let (Some(cas), Some(dalsia)) = (u16_be(d, kde), u16_be(d, kde + 2)) else { break };
            let _ = p.vykonaj(&d[kde + 4..]);
            let obrazky: Vec<_> = self.obrazok(&p, d).into_iter().collect();
            // kým nič nesvietilo, nie je čo zhasnúť
            let predtym = zmeny.last().map_or(&[][..], |z| &z.zobrazenie.obrazky);
            if obrazky != predtym {
                zmeny.push(ZmenaDvd {
                    // jednotka času je 1024 tikov hodín 90 kHz
                    po_ns: i64::from(cas) * 1024 * 1_000_000 / 90,
                    zobrazenie: Zobrazenie { pts_ms: 0, video: self.obrazovka, obrazky },
                });
            }
            // posledná skupina ukazuje sama na seba
            let dalsia = usize::from(dalsia);
            if dalsia <= kde {
                break;
            }
            kde = dalsia;
        }
        zmeny
    }

    /// Obrázok orezaný na viditeľné body; `None` = nič nevidno.
    fn obrazok(&self, p: &Prikazy, d: &[u8]) -> Option<ObrazokPgs> {
        let ([x0, x1, y0, y1], data) = (p.miesto?, p.data?);
        if !p.svieti || x1 < x0 || y1 < y0 || x1.max(y1) >= NAJVIAC_STRANA {
            return None;
        }
        let (sirka, vyska) = (usize::from(x1 - x0) + 1, usize::from(y1 - y0) + 1);
        let mut body = vec![0u8; sirka * vyska];
        for (pole, od) in data.into_iter().enumerate() {
            let mut s = Stvorice { d: d.get(od..).unwrap_or_default(), i: 0 };
            for riadok in body.chunks_exact_mut(sirka).skip(pole).step_by(2) {
                if s.riadok(riadok).is_none() {
                    break;
                }
            }
        }
        let farba: [u32; 4] = std::array::from_fn(|k| {
            // krytie 0 až 15 → 0 až 255
            ((u32::from(p.krytie[k]) * 17) << 24) | self.paleta[usize::from(p.farby[k])]
        });
        let vidno = |k: &u8| p.krytie[usize::from(*k)] > 0;
        let stlpec = |x: usize| body.iter().skip(x).step_by(sirka).any(vidno);
        let (vlavo, vpravo) = ((0..sirka).find(|x| stlpec(*x))?, (0..sirka).rfind(|x| stlpec(*x))?);
        let riadok = |y: &usize| body[y * sirka..(y + 1) * sirka].iter().any(vidno);
        let (hore, dole) = ((0..vyska).find(riadok)?, (0..vyska).rfind(riadok)?);
        let argb = body
            .chunks_exact(sirka)
            .take(dole + 1)
            .skip(hore)
            .flat_map(|r| &r[vlavo..=vpravo])
            .map(|k| farba[usize::from(*k)])
            .collect();
        let na = |od: u16, kus: usize, posun: i32| {
            (i32::from(od) + kus as i32).saturating_add(posun).clamp(0, NAJVIAC_STRANA.into()) as u16
        };
        Some(ObrazokPgs {
            x: na(x0, vlavo, self.posun.0),
            y: na(y0, hore, self.posun.1),
            sirka: (vpravo - vlavo + 1) as u16,
            vyska: (dole - hore + 1) as u16,
            argb,
        })
    }
}

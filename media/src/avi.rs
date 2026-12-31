//! **AVI** – staré filmy (DivX, Xvid), kamery a nahrávky. Opis: Microsoft (AVI RIFF File Reference) a OpenDML AVI
//! File Format Extensions 1.02.
//!
//! - Súbor nemá časy: obraz číslo `n` patrí do `n`-tej snímky, zvuk sa ráta z bajtov alebo blokov pred ním.
//! - Index `idx1`, pri veľkých súboroch OpenDML (`indx` a `ix##`). Keď chýba alebo nesedí, prejde sa celý súbor.
//! - Časy obrazov B sa preusporiadajú do poradia zobrazenia ([`crate::poradie`]).
//! - Súbor, ktorý má zvuk ďaleko od obrazu, sa číta podľa času, nie podľa polohy.

use crate::cas::{na_ns, z_ns, zakladna_90k, zakladna_z_frekvencie};
use crate::kontajner::{FormatKontajnera, Kontajner, Posun};
use crate::limity::Limity;
use crate::paket::Paket;
use crate::pcm_subor::{meno_znacky, opis_wav, zvukova_stopa};
use crate::poradie::Poradie;
use crate::ramce;
use crate::ramcovac::Ramcovac;
use crate::sps;
use crate::stopa::{DruhStopy, Kodek, ParametreVidea, ParametreZvuku, Stopa};
use crate::ts::klucova_jednotka;
use crate::zdroj::{Citac, ZdrojBajtov};
use crate::znacky::{self, Znacky};
use crate::zvuk::RozlozenieKanalov;
use orchidea_jadro::jednotka::Zlomok;
use orchidea_jadro::{Chyba, Vysledok};
use std::collections::VecDeque;

/// Najviac blokov v jednom zozname pri hľadaní hlavičiek.
const NAJVIAC_BLOKOV: usize = 10_000;
/// Keď sú prúdy v súbore od seba ďalej, číta sa podľa času.
const DALEKO_NS: i64 = 3_000_000_000;

/// Jeden blok s obrazom alebo zvukom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Polozka {
    poloha: u64,
    dlzka: u32,
    prud: u8,
    klucova: bool,
    /// poradie prvého obrazu, pri zvuku bloku alebo vzorky
    cas: i64,
}

#[derive(Debug)]
struct Prud {
    /// trvanie jednotky `cas` v sekundách
    jednotka: Zlomok,
    /// bajtov v jednotke; 0 = jednotka je celý blok
    vzorka: u32,
    /// zvuk po blokoch: najviac bajtov, ktoré ešte patria jednej jednotke
    najviac_v_bloku: Option<u32>,
    /// stopa v zozname; `None` = prúd, ktorý nečítame
    stopa: Option<usize>,
    spracovanie: Spracovanie,
    prerusenie: bool,
    /// po posune sa začne týmto miestom v zozname
    od: usize,
    /// index OpenDML: (poloha, dĺžka) jeho častí
    casti: Vec<(u64, u32)>,
}

impl Prud {
    /// Koľko jednotiek trvá blok. Prázdny blok obrazu je vynechaná snímka, prázdny blok zvuku nič netrvá.
    fn jednotiek(&self, dlzka: u32) -> i64 {
        match self.najviac_v_bloku {
            _ if self.vzorka > 0 => dlzka.into(),
            Some(n) => dlzka.div_ceil(n.max(1)).into(),
            None => 1,
        }
    }
}

#[derive(Debug)]
enum Spracovanie {
    Cele,
    Ramce(Ramcovac),
    Obrazy(Poradie),
}

/// Čítačka súborov AVI.
#[derive(Debug)]
pub struct Avi<Z> {
    c: Citac<Z>,
    limity: Limity,
    prudy: Vec<Prud>,
    stopy: Vec<Stopa>,
    znacky: Znacky,
    polozky: Vec<Polozka>,
    dalsia: usize,
    fronta: VecDeque<Paket>,
    trvanie_ns: Option<i64>,
}

/// Čo sa našlo v zoznamoch súboru.
#[derive(Debug, Default)]
struct Obsah {
    /// (začiatok slova `movi`, koniec)
    movi: Vec<(u64, u64)>,
    idx1: Option<(u64, u32)>,
}

pub fn je_subor(d: &[u8]) -> bool {
    d.starts_with(b"RIFF") && d.get(8..12) == Some(b"AVI ")
}

fn u32_(d: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?))
}

fn u16_(d: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(i..i + 2)?.try_into().ok()?))
}

/// Číslo prúdu z mena bloku (`01wb`); iné bloky nie sú údaje.
fn prud_bloku(id: &[u8]) -> Option<usize> {
    let cislica = |b: u8| (b as char).to_digit(10).map(|x| x as usize);
    let druh = matches!(id.get(2..4)?, b"dc" | b"db" | b"wb" | b"DC" | b"DB" | b"WB" | b"iv" | b"pc" | b"sb");
    druh.then_some(cislica(id[0])? * 10 + cislica(id[1])?)
}

pub(crate) fn kodek_obrazu(meno: [u8; 4]) -> Kodek {
    match &meno.map(|b| b.to_ascii_uppercase()) {
        b"XVID" | b"DIVX" | b"DX50" | b"FMP4" | b"MP4V" | b"3IV2" | b"RMP4" | b"M4S2" | b"SEDG" | b"BLZ0" => {
            Kodek::Mpeg4Cast2
        }
        b"H264" | b"X264" | b"AVC1" | b"DAVC" | b"VSSH" => Kodek::H264,
        b"HEVC" | b"H265" | b"HVC1" | b"X265" => Kodek::Hevc,
        b"MPG2" | b"MPG1" | b"MPEG" | b"DVR " => Kodek::Mpeg2Video,
        b"VP80" => Kodek::Vp8,
        b"VP90" => Kodek::Vp9,
        b"AV01" => Kodek::Av1,
        b"WMV3" | b"WVC1" => Kodek::Vc1,
        b"DIV3" | b"DIV4" | b"DIV5" | b"MP43" | b"COL1" => Kodek::Neznamy("DivX 3".into()),
        b"MJPG" | b"AVRN" | b"JPEG" | b"DMB1" => Kodek::Mjpeg,
        _ => Kodek::Neznamy(String::from_utf8_lossy(&meno).trim().to_string()),
    }
}

fn kodek_zvuku(druh: u16) -> Kodek {
    match druh {
        0x50 => Kodek::MpegAudio { vrstva: 0 },
        0x55 => Kodek::MpegAudio { vrstva: 3 },
        0xFF | 0x706D | 0x1600 => Kodek::Aac,
        0x2000 => Kodek::Ac3,
        0x2001 => Kodek::Dts,
        0xF1AC => Kodek::Flac,
        0x02 | 0x11 => Kodek::Neznamy("ADPCM".into()),
        0x160..=0x163 => Kodek::Neznamy("WMA".into()),
        _ => Kodek::Neznamy(format!("zvuk 0x{druh:04X}")),
    }
}

impl<Z: ZdrojBajtov> Avi<Z> {
    pub fn otvor(zdroj: Z, limity: Limity) -> Vysledok<Avi<Z>> {
        let mut s = Avi {
            c: Citac::novy(zdroj, Citac::<Z>::PREDVOLENA_DAVKA),
            limity,
            prudy: Vec::new(),
            stopy: Vec::new(),
            znacky: Znacky::nove(),
            polozky: Vec::new(),
            dalsia: 0,
            fronta: VecDeque::new(),
            trvanie_ns: None,
        };
        let mut obsah = Obsah::default();
        s.zoznam(0, s.c.dlzka(), 0, &mut obsah)?;
        if s.stopy.is_empty() {
            return Err(Chyba::PoskodeneData("AVI: súbor nemá obraz ani zvuk".into()));
        }
        s.nacitaj_index(&obsah)?;
        s.zorad();
        s.zisti_parametre()?;
        s.vrat_na(0);
        Ok(s)
    }

    /// Bloky v [od, po); do zoznamov sa vnára.
    fn zoznam(&mut self, od: u64, po: u64, hlbka: u32, o: &mut Obsah) -> Vysledok<()> {
        let mut p = od;
        for _ in 0..NAJVIAC_BLOKOV {
            let h = self.c.bajty(p, 12)?.to_vec();
            let (Some(id), Some(dlzka)) = (h.get(..4), u32_(&h, 4)) else { break };
            let telo = p + 8;
            // useknutý súbor: posledný zoznam siaha po koniec
            let koniec = (telo + u64::from(dlzka)).min(po);
            let druh = h.get(8..12).unwrap_or_default();
            match (id, druh) {
                (b"RIFF", _) if hlbka == 0 => self.zoznam(telo + 4, koniec, 1, o)?,
                (b"LIST", b"movi") => o.movi.push((telo, koniec)),
                (b"LIST", b"hdrl" | b"INFO") if hlbka < 4 => self.zoznam(telo + 4, koniec, hlbka + 1, o)?,
                (b"LIST", b"strl") => self.prud(telo + 4, koniec)?,
                (b"idx1", _) => o.idx1 = Some((telo, (koniec - telo) as u32)),
                (id, _) if dlzka < 4096 => {
                    if let Some(meno) = id.try_into().ok().and_then(meno_znacky) {
                        let text = znacky::text(self.c.bajty(telo, dlzka as usize)?);
                        self.znacky.pridaj(meno, &text);
                    }
                }
                _ => {}
            }
            // za neznámou alebo nulovou dĺžkou zoznamu movi sa ďalej nedá spoľahnúť
            p = telo + u64::from(dlzka) + u64::from(dlzka % 2);
            if p + 8 > po {
                break;
            }
        }
        Ok(())
    }

    /// Opis jedného prúdu: `strh`, `strf` a prípadne index OpenDML.
    fn prud(&mut self, od: u64, po: u64) -> Vysledok<()> {
        let (mut strh, mut strf, mut meno, mut casti) = (Vec::new(), Vec::new(), None, Vec::new());
        let mut p = od;
        for _ in 0..64 {
            let h = self.c.bajty(p, 8)?.to_vec();
            let (Some(id), Some(dlzka)) = (h.get(..4), u32_(&h, 4)) else { break };
            if p + 8 > po || u64::from(dlzka) > self.limity.paket.min(po - p) {
                break;
            }
            let d = self.c.bajty(p + 8, dlzka as usize)?.to_vec();
            match id {
                b"strh" => strh = d,
                b"strf" => strf = d,
                b"strn" => meno = Some(znacky::text(&d)).filter(|m| !m.is_empty()),
                // hlavný index: časti s polohou (64 bitov) a dĺžkou
                b"indx" if d.get(3) == Some(&0) => {
                    let n = u32_(&d, 4).unwrap_or(0) as usize;
                    casti = d
                        .get(24..)
                        .unwrap_or_default()
                        .chunks_exact(16)
                        .take(n)
                        .filter_map(|c| {
                            Some((u64::from(u32_(c, 4)?) << 32 | u64::from(u32_(c, 0)?), u32_(c, 8)?))
                        })
                        .collect();
                }
                _ => {}
            }
            p += 8 + u64::from(dlzka) + u64::from(dlzka % 2);
        }
        self.limity.over_stopy(self.prudy.len() + 1)?;
        let cislo = |i| u32_(&strh, i).unwrap_or(0);
        let (krok, frekvencia) = (cislo(20).max(1), cislo(24).max(1));
        let jednotka = Zlomok::novy(krok.into(), frekvencia.into())?;
        let mut prud = Prud {
            jednotka,
            vzorka: cislo(44),
            najviac_v_bloku: None,
            stopa: None,
            spracovanie: Spracovanie::Cele,
            prerusenie: true,
            od: 0,
            casti,
        };
        let stopa = match strh.get(..4) {
            Some(b"vids") => self.stopa_obrazu(&strh, &strf, &mut prud),
            Some(b"auds") => self.stopa_zvuku(&strf, &mut prud),
            _ => None,
        };
        if let Some(mut s) = stopa {
            s.meno = meno;
            s.predvolena = self.stopy.iter().all(|x| x.druh != s.druh);
            prud.stopa = Some(self.stopy.len());
            self.stopy.push(s);
        }
        self.prudy.push(prud);
        Ok(())
    }

    fn stopa_obrazu(&self, strh: &[u8], strf: &[u8], prud: &mut Prud) -> Option<Stopa> {
        let meno: [u8; 4] = strf.get(16..20)?.try_into().ok()?;
        let mut kodek = kodek_obrazu(meno);
        if let (Kodek::Neznamy(_), Some(Ok(druhe))) = (&kodek, strh.get(4..8).map(<[u8; 4]>::try_from)) {
            // niektoré programy zapíšu kodek len do hlavičky prúdu
            if !matches!(kodek_obrazu(druhe), Kodek::Neznamy(_)) {
                kodek = kodek_obrazu(druhe);
            }
        }
        // obraz číslo n: jednotka je vždy celý blok
        prud.vzorka = 0;
        if let Some(o) = Poradie::pre(&kodek) {
            prud.spracovanie = Spracovanie::Obrazy(o);
        }
        let mut s = Stopa::nova(self.prudy.len() as u64, kodek, prud.jednotka);
        s.konfiguracia = strf.get(40..).unwrap_or_default().to_vec();
        let (sirka, vyska) = (u32_(strf, 4)?, u32_(strf, 8)? as i32);
        s.video = Some(ParametreVidea {
            sirka,
            vyska: vyska.unsigned_abs(),
            snimkova_frekvencia: Zlomok::novy(
                prud.jednotka.menovatel() as i64,
                prud.jednotka.citatel() as u64,
            )
            .ok(),
            ..ParametreVidea::default()
        });
        Some(s)
    }

    fn stopa_zvuku(&self, strf: &[u8], prud: &mut Prud) -> Option<Stopa> {
        let cislo = self.prudy.len() as u64;
        if let Some(o) = opis_wav(strf) {
            // nekomprimovaný zvuk: čas v rámcoch
            let mut s = zvukova_stopa(&o).ok()?;
            s.cislo = cislo;
            prud.jednotka = s.zakladna;
            prud.vzorka = u32::from(o.kanalov) * u32::from(o.pcm.bajtov);
            return Some(s);
        }
        let (druh, kanalov, frekvencia) = (u16_(strf, 0)?, u16_(strf, 2)?, u32_(strf, 4)?);
        prud.najviac_v_bloku = u16_(strf, 12).filter(|n| *n > 0).map(u32::from).or(Some(u32::MAX));
        let kodek = kodek_zvuku(druh);
        let dalsie = usize::from(u16_(strf, 16).unwrap_or(0));
        let konfiguracia = strf.get(18..18 + dalsie).unwrap_or_default().to_vec();
        // AAC s nastavením má v bloku jeden rámec bez hlavičky
        let ramce = ramce::ma_ramcovanie(&kodek) && (kodek != Kodek::Aac || konfiguracia.is_empty());
        let zakladna = if ramce { zakladna_90k() } else { zakladna_z_frekvencie(frekvencia.into())? };
        let mut s = Stopa::nova(cislo, kodek, zakladna);
        s.konfiguracia = konfiguracia;
        if ramce {
            prud.spracovanie = Spracovanie::Ramce(Ramcovac::default());
        } else {
            let kanalov = u8::try_from(kanalov).ok()?;
            let rozlozenie = RozlozenieKanalov::predvolene(kanalov)?;
            s.zvuk = Some(ParametreZvuku { frekvencia, kanalov, rozlozenie, bitov: None });
        }
        Some(s)
    }

    /// Zoznam blokov: index OpenDML, potom `idx1`, nakoniec prechod celým súborom.
    fn nacitaj_index(&mut self, o: &Obsah) -> Vysledok<()> {
        let najviac = (self.limity.index / size_of::<Polozka>() as u64) as usize;
        let open_dml = self.prudy.iter().any(|p| p.stopa.is_some() && !p.casti.is_empty());
        if open_dml {
            self.index_open_dml(najviac)?;
        } else if let ([movi], Some(idx1)) = (&o.movi[..], o.idx1) {
            self.index_idx1(movi.0, idx1, najviac)?;
        }
        if !self.index_sedi(o)? {
            self.polozky.clear();
            for &(od, po) in &o.movi {
                self.prejdi(od + 4, po, 0, najviac)?;
            }
        }
        self.polozky.retain(|p| p.poloha + u64::from(p.dlzka) <= self.c.dlzka());
        self.polozky.sort_by_key(|p| p.poloha);
        // čas každého bloku = koľko jednotiek jeho prúdu je pred ním
        let mut jednotiek = vec![0i64; self.prudy.len()];
        for p in &mut self.polozky {
            let (prud, pred) = (&self.prudy[usize::from(p.prud)], &mut jednotiek[usize::from(p.prud)]);
            p.cas = if prud.vzorka > 0 { *pred / i64::from(prud.vzorka) } else { *pred };
            *pred += prud.jednotiek(p.dlzka);
        }
        let koniec = |(i, n): (usize, &i64)| {
            let p = &self.prudy[i];
            p.stopa.and_then(|_| na_ns(n / i64::from(p.vzorka.max(1)), p.jednotka))
        };
        self.trvanie_ns = jednotiek.iter().enumerate().filter_map(koniec).max().filter(|t| *t > 0);
        Ok(())
    }

    fn pridaj_polozku(&mut self, prud: usize, poloha: u64, dlzka: u32, klucova: bool) {
        if self.prudy.get(prud).is_some_and(|p| p.stopa.is_some()) {
            self.polozky.push(Polozka { poloha, dlzka, prud: prud as u8, klucova, cas: 0 });
        }
    }

    fn index_open_dml(&mut self, najviac: usize) -> Vysledok<()> {
        for prud in 0..self.prudy.len() {
            for (poloha, dlzka) in std::mem::take(&mut self.prudy[prud].casti) {
                if u64::from(dlzka) > self.limity.prvok {
                    continue;
                }
                let d = self.c.bajty(poloha, dlzka as usize)?.to_vec();
                let slov = usize::from(u16_(&d, 8).unwrap_or(0));
                let (Some(n), Some(nizke), Some(vysoke), true) =
                    (u32_(&d, 12), u32_(&d, 20), u32_(&d, 24), slov >= 2)
                else {
                    continue;
                };
                let zaklad = u64::from(vysoke) << 32 | u64::from(nizke);
                let volne = najviac.saturating_sub(self.polozky.len()).min(n as usize);
                for c in d.get(32..).unwrap_or_default().chunks_exact(4 * slov).take(volne) {
                    if let (Some(od), Some(n)) = (u32_(c, 0), u32_(c, 4)) {
                        self.pridaj_polozku(prud, zaklad + u64::from(od), n & 0x7FFF_FFFF, n >> 31 == 0);
                    }
                }
            }
        }
        Ok(())
    }

    fn index_idx1(&mut self, movi: u64, (od, dlzka): (u64, u32), najviac: usize) -> Vysledok<()> {
        let mut zaklad = None;
        let mut p = od;
        while p < od + u64::from(dlzka) && self.polozky.len() < najviac {
            let kus = (od + u64::from(dlzka) - p).min(1 << 20) as usize / 16 * 16;
            let d = self.c.bajty(p, kus)?.to_vec();
            if kus == 0 || d.len() < 16 {
                break;
            }
            p += d.len() as u64;
            for e in d.chunks_exact(16) {
                let (Some(prud), Some(kde), Some(n)) = (prud_bloku(e), u32_(e, 8), u32_(e, 12)) else {
                    continue;
                };
                // polohy sa rátajú od slova movi, v niektorých súboroch od začiatku súboru
                let zaklad = match zaklad {
                    Some(z) => z,
                    None => {
                        let od_movi = self.c.bajty(movi + u64::from(kde), 4)? == &e[..4];
                        *zaklad.insert(if od_movi { movi } else { 0 })
                    }
                };
                self.pridaj_polozku(prud, zaklad + u64::from(kde) + 8, n, e[4] & 0x10 != 0);
            }
        }
        Ok(())
    }

    /// Ukazuje index na skutočné bloky? Pozrie sa na niekoľko miest a či siaha po koniec údajov.
    fn index_sedi(&mut self, o: &Obsah) -> Vysledok<bool> {
        let n = self.polozky.len();
        let vzorky: Vec<_> =
            (0..16).filter_map(|i| self.polozky.get(i * n.saturating_sub(1) / 15).copied()).collect();
        for v in &vzorky {
            let h = self.c.bajty(v.poloha.saturating_sub(8), 8)?;
            if prud_bloku(h) != Some(v.prud.into()) || u32_(h, 4) != Some(v.dlzka) {
                return Ok(false);
            }
        }
        // useknutá nahrávka má index len po miesto, kde sa naposledy zapisoval
        let koniec = self.polozky.iter().map(|p| p.poloha + u64::from(p.dlzka)).max().unwrap_or(0);
        let udajov = o.movi.iter().map(|m| m.1).max().unwrap_or(0);
        Ok(n > 0 && koniec + (4 << 20) >= udajov)
    }

    /// Prejde bloky v [od, po) podľa ich hlavičiek; poškodené miesto preskočí po bajtoch.
    fn prejdi(&mut self, od: u64, po: u64, hlbka: u32, najviac: usize) -> Vysledok<()> {
        let mut p = od;
        while p + 8 <= po && self.polozky.len() < najviac {
            let h = self.c.bajty(p, 12)?;
            let Some(dlzka) = u32_(h, 4) else { break };
            let koniec = p + 8 + u64::from(dlzka);
            if h.starts_with(b"LIST") && hlbka == 0 {
                self.prejdi(p + 12, koniec.min(po), 1, najviac)?;
            } else if let Some(prud) = prud_bloku(h).filter(|i| *i < self.prudy.len() && koniec <= po) {
                // bez indexu povie len začiatok obrazu, či je kľúčový
                let klucova = match self.prudy[prud].stopa.map(|i| &self.stopy[i]) {
                    Some(s) if s.druh == DruhStopy::Video => {
                        klucova_jednotka(&s.kodek, self.c.bajty(p + 8, dlzka.min(1024) as usize)?)
                    }
                    _ => None,
                };
                self.pridaj_polozku(prud, p + 8, dlzka, klucova.unwrap_or(true));
            } else if !(h.starts_with(b"ix") || h.starts_with(b"JUNK") || h.starts_with(b"idx1")) {
                p += 1;
                continue;
            }
            p = koniec + u64::from(dlzka % 2);
        }
        Ok(())
    }

    fn cas_ns(&self, p: &Polozka) -> i64 {
        na_ns(p.cas, self.prudy[usize::from(p.prud)].jednotka).unwrap_or(0)
    }

    /// Prúdy uložené ďaleko od seba (najprv celý obraz, potom zvuk) sa čítajú podľa času.
    fn zorad(&mut self) {
        let mut casy = vec![0i64; self.prudy.len()];
        let mut daleko = false;
        for p in &self.polozky {
            casy[usize::from(p.prud)] = self.cas_ns(p);
            let citane = || self.prudy.iter().zip(&casy).filter(|(p, _)| p.stopa.is_some()).map(|(_, t)| *t);
            let (Some(a), Some(b)) = (citane().min(), citane().max()) else { continue };
            daleko |= b - a > DALEKO_NS;
        }
        if daleko {
            let mut polozky = std::mem::take(&mut self.polozky);
            polozky.sort_by_key(|p| self.cas_ns(p));
            self.polozky = polozky;
        }
    }

    /// Parametre, ktoré povie až obsah: zvuk v rámcoch a rozmery z toku.
    fn zisti_parametre(&mut self) -> Vysledok<()> {
        self.vrat_na(0);
        for _ in 0..2_000 {
            if self.stopy.iter().all(|s| s.druh != DruhStopy::Zvuk || s.zvuk.is_some()) {
                break;
            }
            let Some(p) = self.dalsi_paket()? else { break };
            let s = &mut self.stopy[p.stopa];
            if let Some(v) = sps::z_annex_b(&s.kodek, &p.data) {
                s.video = Some(ParametreVidea {
                    snimkova_frekvencia: s.video.and_then(|v| v.snimkova_frekvencia),
                    ..v
                });
            }
        }
        // stopy, z ktorých sa nedá nič prečítať, sa neponúkajú
        for prud in &mut self.prudy {
            prud.stopa = prud.stopa.filter(|&i| {
                let s = &self.stopy[i];
                s.druh != DruhStopy::Zvuk || s.zvuk.is_some()
            });
        }
        let ostanu: Vec<_> = self.prudy.iter().filter_map(|p| p.stopa).collect();
        for p in &mut self.prudy {
            p.stopa = p.stopa.and_then(|s| ostanu.iter().position(|o| *o == s));
        }
        self.stopy = ostanu.iter().map(|&i| self.stopy[i].clone()).collect();
        Ok(())
    }

    /// Čítanie bude pokračovať od položky `i`.
    fn vrat_na(&mut self, i: usize) {
        self.dalsia = i;
        self.fronta.clear();
        for p in &mut self.prudy {
            p.prerusenie = true;
            p.od = 0;
            match &mut p.spracovanie {
                Spracovanie::Cele => {}
                Spracovanie::Ramce(r) => r.vynuluj(),
                Spracovanie::Obrazy(o) => o.vynuluj(),
            }
        }
    }

    /// Prečíta blok `i` a jeho pakety pridá do frontu.
    fn precitaj(&mut self, i: usize) -> Vysledok<()> {
        let polozka = self.polozky[i];
        let prud = &mut self.prudy[usize::from(polozka.prud)];
        let Some(stopa) = prud.stopa.filter(|_| i >= prud.od && polozka.dlzka > 0) else { return Ok(()) };
        if u64::from(polozka.dlzka) > self.limity.paket {
            prud.prerusenie = true;
            return Ok(());
        }
        let d = self.c.presne(polozka.poloha, polozka.dlzka as usize)?;
        let s = &mut self.stopy[stopa];
        let v_stope = na_ns(polozka.cas, prud.jednotka).and_then(|t| z_ns(t, s.zakladna));
        let mut vzor = Paket {
            stopa,
            pts: v_stope,
            dts: v_stope,
            klucovy: true,
            prerusenie: prud.prerusenie,
            pozicia: polozka.poloha,
            ..Paket::default()
        };
        match &mut prud.spracovanie {
            Spracovanie::Ramce(r) => {
                // ďalej sa čas ráta zo vzoriek, bloky sa s rámcami nekryjú
                let pts = v_stope.filter(|_| prud.prerusenie);
                r.pridaj(d, pts, polozka.poloha, self.limity.paket as usize);
                r.vyrez(s, stopa, false, &mut prud.prerusenie, &mut self.fronta);
                return Ok(());
            }
            Spracovanie::Obrazy(o) => {
                (vzor.pts, vzor.trvanie) = (None, Some(1));
                o.pridaj(d, polozka.cas, &vzor, &mut self.fronta);
            }
            Spracovanie::Cele => {
                vzor.data = d.to_vec();
                if s.druh == DruhStopy::Video {
                    vzor.klucovy = klucova_jednotka(&s.kodek, d).unwrap_or(polozka.klucova);
                    vzor.trvanie = Some(1);
                }
                self.fronta.push_back(vzor);
            }
        }
        prud.prerusenie = false;
        Ok(())
    }

    /// Koniec súboru: posledný obraz a posledné rámce zvuku.
    fn dokonci(&mut self) {
        for (i, p) in self.prudy.iter_mut().enumerate() {
            let Some(stopa) = p.stopa else { continue };
            match &mut p.spracovanie {
                Spracovanie::Cele => {}
                Spracovanie::Ramce(r) => {
                    r.vyrez(&mut self.stopy[stopa], stopa, true, &mut p.prerusenie, &mut self.fronta);
                }
                Spracovanie::Obrazy(o) => {
                    let posledny = self.polozky.iter().rev().find(|x| usize::from(x.prud) == i);
                    o.uzavri(posledny.map_or(0, |x| x.cas) + 1, &mut self.fronta);
                }
            }
        }
    }
}

impl<Z: ZdrojBajtov> Kontajner for Avi<Z> {
    fn format(&self) -> FormatKontajnera {
        FormatKontajnera::Avi
    }

    fn stopy(&self) -> &[Stopa] {
        &self.stopy
    }

    fn trvanie_ns(&self) -> Option<i64> {
        self.trvanie_ns
    }

    fn znacky(&self) -> Option<&Znacky> {
        (!self.znacky.je_prazdne()).then_some(&self.znacky)
    }

    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        while self.fronta.is_empty() && self.dalsia <= self.polozky.len() {
            if self.dalsia == self.polozky.len() {
                self.dokonci();
            } else {
                self.precitaj(self.dalsia)?;
            }
            self.dalsia += 1;
        }
        Ok(self.fronta.pop_front())
    }

    fn posun(&mut self, ciel_ns: i64, _sposob: Posun) -> Vysledok<i64> {
        let obraz =
            self.prudy.iter().position(|p| p.stopa.is_some_and(|s| self.stopy[s].druh == DruhStopy::Video));
        // posledný kľúčový obraz pred cieľom, inak prvý
        let je = |p: &Polozka| obraz.is_none_or(|o| usize::from(p.prud) == o) && p.klucova && p.dlzka > 0;
        let pred = self.polozky.iter().rposition(|p| je(p) && self.cas_ns(p) <= ciel_ns);
        let kluc = pred.or_else(|| self.polozky.iter().position(je)).unwrap_or(0);
        let cas = self.polozky.get(kluc).map_or(0, |p| self.cas_ns(p));
        // ostatné prúdy začnú blokom, ktorý v tom čase hrá
        let mut od = vec![0; self.prudy.len()];
        for (i, p) in self.polozky.iter().enumerate() {
            if self.cas_ns(p) <= cas {
                od[usize::from(p.prud)] = i;
            }
        }
        if let Some(p) = self.polozky.get(kluc) {
            od[usize::from(p.prud)] = kluc;
        }
        let citane = self.prudy.iter().zip(&od).filter(|(p, _)| p.stopa.is_some()).map(|(_, i)| *i);
        self.vrat_na(citane.min().unwrap_or(0));
        for (p, od) in self.prudy.iter_mut().zip(od) {
            p.od = od;
        }
        Ok(cas)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::zdroj::PametovyZdroj;
    use orchidea_jadro::nahoda::Nahoda;

    #[derive(Clone, Copy, PartialEq)]
    enum Index {
        OdMovi,
        OdZaciatku,
        Ziadny,
        Zly,
        OpenDml,
    }

    fn blok(id: &[u8], d: &[u8]) -> Vec<u8> {
        let mut v = [id, &(d.len() as u32).to_le_bytes(), d].concat();
        v.resize(v.len().next_multiple_of(2), 0);
        v
    }

    fn slova(s: &[u32]) -> Vec<u8> {
        s.iter().flat_map(|x| x.to_le_bytes()).collect()
    }

    /// Obraz MPEG-4: kľúčový každý desiaty, ostatné P; číslo obrazu je v poslednom bajte.
    fn obraz(i: usize, bajtov: usize) -> Vec<u8> {
        let mut v = vec![0x55; bajtov];
        v[..5].copy_from_slice(&[0, 0, 1, 0xB6, if i.is_multiple_of(10) { 0x05 } else { 0x45 }]);
        v[bajtov - 1] = i as u8;
        v
    }

    /// `blokov` blokov údajov, každý (prúd, kľúčový, telo). Obraz 25/s, zvuk PCM 8 kHz mono, 16 bitov.
    fn subor(bloky: &[(u8, bool, Vec<u8>)], index: Index) -> Vec<u8> {
        let strh_v = [&b"vidsXVID"[..], &slova(&[0, 0, 0, 1, 25, 0, 0, 0, 0, 0, 0, 0])].concat();
        let strf_v = [slova(&[40, 64, 48, 0x18_0001]), b"XVID".to_vec(), slova(&[0; 5]), vec![7, 8]].concat();
        let strh_a = [&b"auds\0\0\0\0"[..], &slova(&[0, 0, 0, 2, 16_000, 0, 0, 0, 0, 2, 0, 0])].concat();
        let strf_a = slova(&[0x1_0001, 8_000, 16_000, 0x10_0002]);
        let mut movi = b"movi".to_vec();
        let mut polohy = Vec::new();
        for (prud, klucovy, d) in bloky {
            polohy.push((*prud, *klucovy, movi.len() as u32, d.len() as u32));
            movi.extend(blok(if *prud == 0 { b"00dc" } else { b"01wb" }, d));
        }
        // kde bude slovo movi, sa zistí zostavením hlavičiek s prázdnym indexom
        let hlavicky = |casti: [(u64, u32); 2]| {
            let indx = |(kde, dlzka): (u64, u32), id: &[u8]| match index {
                Index::OpenDml => {
                    let cast = slova(&[kde as u32, (kde >> 32) as u32, dlzka, 0]);
                    blok(b"indx", &[&[4, 0, 0, 0, 1, 0, 0, 0][..], id, &[0; 12], &cast].concat())
                }
                _ => Vec::new(),
            };
            let obraz = [&b"strl"[..], &blok(b"strh", &strh_v), &blok(b"strf", &strf_v)].concat();
            let zvuk = [&b"strl"[..], &blok(b"strh", &strh_a), &blok(b"strf", &strf_a)].concat();
            let strl = [
                blok(b"LIST", &[obraz, indx(casti[0], b"00dc")].concat()),
                blok(b"LIST", &[zvuk, indx(casti[1], b"01wb"), blok(b"strn", b"Slovensky\0")].concat()),
            ];
            let info = [&b"INFO"[..], &blok(b"INAM", b"Film\0")].concat();
            let hdrl = [&b"hdrl"[..], &blok(b"avih", &[0; 56]), &strl.concat()].concat();
            [blok(b"LIST", &hdrl), blok(b"LIST", &info), blok(b"JUNK", &[1; 9])].concat()
        };
        let od_movi = 12 + hlavicky([(0, 0); 2]).len() as u32 + 8;
        let mut casti = [(0, 0); 2];
        for (prud, cast) in casti.iter_mut().enumerate() {
            if index == Index::OpenDml {
                let moje: Vec<_> = polohy.iter().filter(|p| usize::from(p.0) == prud).collect();
                let zaklad = 100u32;
                let mut d = [&[2, 0, 0, 1][..], &slova(&[moje.len() as u32, 0])].concat();
                d.extend(slova(&[od_movi - zaklad, 0, 0]));
                for (_, klucovy, kde, n) in moje {
                    d.extend(slova(&[kde + 8 + zaklad, n | u32::from(!klucovy) << 31]));
                }
                let id: &[u8] = if prud == 0 { b"ix00" } else { b"ix01" };
                *cast = (u64::from(od_movi) + movi.len() as u64, d.len() as u32 + 8);
                movi.extend(blok(id, &d));
            }
        }
        let mut telo = [&b"AVI "[..], &hlavicky(casti), &blok(b"LIST", &movi)].concat();
        let posun = match index {
            Index::OdMovi => Some(0),
            Index::OdZaciatku => Some(od_movi),
            Index::Zly => Some(12),
            Index::Ziadny | Index::OpenDml => None,
        };
        if let Some(posun) = posun {
            let zapis = |&(prud, klucovy, kde, n): &(u8, bool, u32, u32)| {
                let id: &[u8] = if prud == 0 { b"00dc" } else { b"01wb" };
                [id, &slova(&[u32::from(klucovy) << 4, kde + posun, n])].concat()
            };
            telo.extend(blok(b"idx1", &polohy.iter().flat_map(zapis).collect::<Vec<_>>()));
        }
        blok(b"RIFF", &telo)
    }

    /// `n` obrazov a ku každému 40 ms zvuku.
    fn bezne(n: usize, bajtov: usize) -> Vec<(u8, bool, Vec<u8>)> {
        (0..n).flat_map(|i| [(0, i % 10 == 0, obraz(i, bajtov)), (1, true, vec![i as u8; 640])]).collect()
    }

    fn otvor(d: Vec<u8>) -> Vysledok<Avi<PametovyZdroj>> {
        Avi::otvor(PametovyZdroj::novy(d), Limity::default())
    }

    fn vsetky(s: &mut Avi<PametovyZdroj>) -> Vec<Paket> {
        std::iter::from_fn(|| s.dalsi_paket().unwrap()).collect()
    }

    /// (stopa, čas v ms, posledný bajt, kľúčový)
    fn prehlad(s: &Avi<PametovyZdroj>, p: &[Paket]) -> Vec<(usize, i64, u8, bool)> {
        let ms = |p: &Paket| na_ns(p.pts.unwrap(), s.stopy()[p.stopa].zakladna).unwrap() / 1_000_000;
        p.iter().map(|p| (p.stopa, ms(p), *p.data.last().unwrap(), p.klucovy)).collect()
    }

    #[test]
    fn stopy_a_vsetky_druhy_indexu() {
        let mut ocak = None;
        for index in [Index::OdMovi, Index::OdZaciatku, Index::Ziadny, Index::Zly, Index::OpenDml] {
            let mut s = otvor(subor(&bezne(25, 101), index)).unwrap();
            let (v, a) = (&s.stopy()[0], &s.stopy()[1]);
            assert_eq!((&v.kodek, &v.konfiguracia[..]), (&Kodek::Mpeg4Cast2, &[7, 8][..]));
            assert_eq!(v.video.map(|v| (v.sirka, v.vyska)), Some((64, 48)));
            assert_eq!(a.zvuk.map(|z| (z.frekvencia, z.kanalov)), Some((8_000, 1)));
            assert_eq!(a.meno.as_deref(), Some("Slovensky"));
            assert_eq!(s.znacky().and_then(|z| z.hodnota("TITLE")), Some("Film"));
            assert_eq!(s.trvanie_ns(), Some(1_000_000_000));
            let p = vsetky(&mut s);
            let p = prehlad(&s, &p);
            assert_eq!(p.len(), 50);
            for i in 0..25 {
                assert!(p.contains(&(0, i * 40, i as u8, i % 10 == 0)), "obraz {i}");
                assert!(p.contains(&(1, i * 40, i as u8, true)), "zvuk {i}");
            }
            assert_eq!(*ocak.get_or_insert(p.clone()), p);
        }
    }

    #[test]
    fn posun_a_zvuk_daleko_od_obrazu() {
        let bezne = bezne(500, 60);
        let mut rozdelene = bezne.clone();
        rozdelene.sort_by_key(|b| b.0);
        for (bloky, index) in [(&bezne, Index::OdMovi), (&bezne, Index::Ziadny), (&rozdelene, Index::OdMovi)]
        {
            let mut s = otvor(subor(bloky, index)).unwrap();
            // čas v poradí čítania: prúdy sa rozídu najviac o jeden obraz
            let p = vsetky(&mut s);
            let p = prehlad(&s, &p);
            assert_eq!(p.len(), 1000);
            assert!(p.windows(2).all(|w| (w[0].1 - w[1].1).abs() <= 80));
            for (ciel, kluc) in [(10_000, 10_000), (10_399, 10_000), (0, 0), (99_000, 19_600)] {
                assert_eq!(s.posun(ciel * 1_000_000, Posun::Presny).unwrap(), kluc * 1_000_000);
                let p = vsetky(&mut s);
                let videa: Vec<_> = p.iter().filter(|p| p.stopa == 0).collect();
                assert!(videa[0].klucovy && videa[0].prerusenie && !videa[1].prerusenie);
                let p = prehlad(&s, &p);
                for stopa in 0..2 {
                    let prvy = p.iter().find(|p| p.0 == stopa).unwrap();
                    assert_eq!((prvy.1, i64::from(prvy.2)), (kluc, kluc / 40 % 256), "stopa {stopa}");
                }
            }
        }
    }

    #[test]
    fn vynechane_obrazy_a_useknuty_subor() {
        // prázdny blok obrazu predĺži predošlú snímku, prázdny blok zvuku nič netrvá
        let mut bloky = bezne(20, 60);
        bloky[8].2.clear();
        bloky.insert(5, (1, true, Vec::new()));
        let mut s = otvor(subor(&bloky, Index::OdMovi)).unwrap();
        let p = vsetky(&mut s);
        let p = prehlad(&s, &p);
        assert_eq!(p.len(), 39);
        assert!(p.contains(&(0, 200, 5, false)) && p.contains(&(1, 760, 19, true)));
        // bez konca a bez indexu: všetko, čo sa stihlo zapísať
        let d = subor(&bezne(100, 60), Index::OdMovi);
        let mut s = otvor(d[..d.len() - 16 * 200 - 8 - 400].to_vec()).unwrap();
        let p = vsetky(&mut s);
        assert_eq!(p.len(), 199);
        assert_eq!(s.trvanie_ns(), Some(4_000_000_000));
    }

    #[test]
    fn poskodene_subory() {
        let mut n = Nahoda::zo_semienka(8);
        for index in [Index::OdMovi, Index::OpenDml, Index::Ziadny] {
            let dobry = subor(&bezne(8, 20), index);
            for _ in 0..3_000 {
                let mut d = dobry.clone();
                for _ in 0..1 + n.dalsie() % 6 {
                    let kde = 12 + n.dalsie() as usize % (d.len() - 12);
                    d[kde] = n.dalsie() as u8;
                }
                if n.dalsie().is_multiple_of(4) {
                    d.truncate(12 + n.dalsie() as usize % d.len());
                }
                let Ok(mut s) = otvor(d) else { continue };
                s.posun((n.dalsie() % 400_000_000) as i64, Posun::Presny).unwrap();
                assert!(vsetky(&mut s).len() < 200);
            }
        }
    }
}

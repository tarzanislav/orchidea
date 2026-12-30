//! **Programový tok MPEG** – súbory MPG, MPEG a VOB (ISO/IEC 11172-1, ISO/IEC 13818-1 časť 2.5).
//!
//! - Zväzky (pack) nesú PES jednotlivých tokov. Zoznam stôp formát nemá (mapa programu je nepovinná), preto sa stopy
//!   nájdu v prvých [`SKUSKA`] bajtoch: obraz MPEG-1 a MPEG-2, MPEG-4 časť 2, H.264 a HEVC, zvuk MPEG, AAC a AC-3.
//! - **DVD** má v súkromnom toku 1 za číslom podtoku AC-3, DTS, nekomprimovaný zvuk (LPCM, tu prevedený na bežné PCM)
//!   a obrázkové titulky. Farby titulkov sú v súboroch IFO, preto sú tu len stupne sivej. Šifrované DVD nie.
//! - Obrazy sa vyrežú podľa obsahu a chýbajúce časy sa dopočítajú ([`crate::jednotky`]).
//! - Posun: delenie intervalu podľa času obrazu a kľúčový obraz pred cieľom. Pri skoku hodín uprostred súboru (spojené
//!   nahrávky) nie je presný.

use crate::cas::{Rozbalenie33, na_ns, z_ns, zakladna_90k};
use crate::jednotky::{Casovac, Delic};
use crate::kontajner::{FormatKontajnera, Kontajner, Posun};
use crate::limity::Limity;
use crate::paket::Paket;
use crate::ramce;
use crate::ramcovac::Ramcovac;
use crate::sps;
use crate::stopa::{CisloPcm, DruhStopy, Kodek, ParametreZvuku, PopisPcm, PoradieBajtov, Stopa};
use crate::ts::{casova_znacka, hlavicka_pes, klucova_jednotka, za_pociatocnymi_kodmi};
use crate::zdroj::{Citac, ZdrojBajtov};
use crate::zvuk::RozlozenieKanalov;
use orchidea_jadro::{Chyba, Vysledok};
use std::collections::VecDeque;

/// Koľko bajtov od začiatku sa hľadajú stopy a koľko od konca trvanie.
const SKUSKA: u64 = 4 << 20;
/// Kratší interval sa pri posune už nedelí.
const KROK: u64 = 512 << 10;
/// Ako ďaleko sa hľadá začiatok zväzku.
const HLADANIE: u64 = 16 << 20;
const ZVAZOK: [u8; 4] = [0, 0, 1, 0xBA];

/// Je to začiatok zväzku MPEG-2 alebo MPEG-1?
pub fn je_tok(d: &[u8]) -> bool {
    d.starts_with(&ZVAZOK) && d.get(4).is_some_and(|b| b & 0xC4 == 0x44 || b & 0xF1 == 0x21)
}

/// Čo sa robí s údajmi toku.
#[derive(Debug)]
enum Spracovanie {
    Ramce(Ramcovac),
    Obrazy(Delic, Casovac),
    Lpcm(Lpcm),
    Titulky {
        spu: Vec<u8>,
        pts: Option<i64>,
        pozicia: u64,
    },
    /// jeden paket = údaje jedného PES (DTS)
    Cele,
}

#[derive(Debug)]
struct Tok {
    /// číslo toku, v súkromnom toku 1 aj podtoku
    cislo: u16,
    spracovanie: Spracovanie,
    rozbalenie: Rozbalenie33,
    prerusenie: bool,
    /// po posune: zahadzuj po prvý kľúčový obraz a ten má tento čas
    od_kluca: Option<i64>,
}

/// Nekomprimovaný zvuk DVD.
#[derive(Debug, Default)]
struct Lpcm {
    zvysok: Vec<u8>,
}

/// Čítačka súborov MPG a VOB.
#[derive(Debug)]
pub struct Ps<Z> {
    c: Citac<Z>,
    limity: Limity,
    stopy: Vec<Stopa>,
    toky: Vec<Tok>,
    fronta: VecDeque<Paket>,
    /// typy tokov z mapy programu
    mapa: [u8; 256],
    hladam_stopy: bool,
    p: u64,
    prvy_pts: i64,
    trvanie_ns: Option<i64>,
    skoncene: bool,
}

/// Podtok súkromného toku 1: (číslo, kodek, dĺžka hlavičky pred údajmi).
fn podtok(d: &[u8]) -> Option<(u8, Kodek, usize)> {
    let c = *d.first()?;
    Some(match c {
        // AC-3 bez hlavičky DVD (vysielanie, videokamery)
        0x0B if d.get(1) == Some(&0x77) => (0, Kodek::Ac3, 0),
        0x20..=0x3F => (c, Kodek::VobSub, 1),
        0x80..=0x87 => (c, Kodek::Ac3, 4),
        0x88..=0x8F => (c, Kodek::Dts, 4),
        0xA0..=0xA7 => (c, Kodek::Pcm(Lpcm::popis(d)?.0), 7),
        _ => return None,
    })
}

/// Hlavička PES: (PTS, začiatok údajov). MPEG-1 ju má inú než MPEG-2.
fn hlavicka(d: &[u8]) -> Option<(Option<u64>, usize)> {
    if d.get(6)? & 0xC0 == 0x80 {
        return hlavicka_pes(d).map(|h| (h.0, h.2));
    }
    let mut i = 6 + d[6..].iter().take(16).take_while(|b| **b == 0xFF).count();
    if d.get(i)? >> 6 == 1 {
        i += 2; // veľkosť zásobníka
    }
    let dlzka = match d.get(i)? >> 4 {
        2 => 5,
        3 => 10,
        _ => return Some((None, i + 1)),
    };
    Some((Some(casova_znacka(d.get(i..i + 5)?)), i + dlzka))
}

/// Kodek obrazu z hlavičky v údajoch, keď ho nehovorí mapa programu.
fn kodek_obrazu(d: &[u8]) -> Option<Kodek> {
    za_pociatocnymi_kodmi(d, |k| {
        Some(match k[0] {
            0xB3 => Kodek::Mpeg2Video,
            0xB0 => Kodek::Mpeg4Cast2,
            0x27 | 0x47 | 0x67 => Kodek::H264,
            0x40 if k.get(1) == Some(&1) => Kodek::Hevc,
            _ => return None,
        })
    })
}

/// Kodek zvukového toku: vrstvu MPEG určí prvý rámec.
fn kodek_zvuku(d: &[u8]) -> Kodek {
    let mpeg = |i: &usize| ramce::mpeg_audio(&d[*i..]).is_some() || ramce::adts(&d[*i..]).is_some();
    match (0..d.len()).find(mpeg) {
        Some(i) if ramce::mpeg_audio(&d[i..]).is_none() => Kodek::Aac,
        _ => Kodek::MpegAudio { vrstva: 0 },
    }
}

impl Lpcm {
    /// Popis z hlavičky podtoku: vzorky, frekvencia, kanálov.
    fn popis(d: &[u8]) -> Option<(PopisPcm, u32, u8)> {
        let (b, _) = (*d.get(5)?, d.get(6)?);
        let bitov = [16, 20, 24][usize::from(b >> 6).min(2)];
        let frekvencia = [48_000, 96_000, 44_100, 32_000][usize::from(b >> 4 & 3)];
        let bajtov = if bitov == 16 { 2 } else { 3 };
        let pcm =
            PopisPcm { bitov, bajtov, poradie: PoradieBajtov::VelkoKoncove, cislo: CisloPcm::SoZnamienkom };
        (b >> 6 < 3).then_some((pcm, frekvencia, (b & 7) + 1))
    }

    /// Bežné PCM a posun značky PES (v rámcoch): značka platí až pre prvú jednotku, ktorá v PES začína.
    fn preved(&mut self, d: &[u8]) -> Option<(Vec<u8>, i64)> {
        let (pcm, _, kanalov) = Self::popis(d)?;
        let (k, bitov) = (usize::from(kanalov), usize::from(pcm.bitov));
        let pred = self.zvysok.len() + usize::from(u16::from_be_bytes([d[2], d[3]])).saturating_sub(4);
        self.zvysok.extend_from_slice(d.get(7..)?);
        // 20 a 24 bitov: skupiny po štyroch vzorkách (mono po dvoch), najprv horných 16 bitov každej, potom ostatné;
        // naraz toľko skupín, aby v nich boli celé rámce
        let vzoriek = if k == 1 { 2 } else { 4 };
        let blok = bitov * k / 8 * if bitov == 16 { 1 } else { vzoriek };
        let zvysok = self.zvysok.split_off(self.zvysok.len() / blok * blok);
        let vstup = std::mem::replace(&mut self.zvysok, zvysok);
        let von = if bitov == 16 {
            vstup
        } else {
            let mut von = Vec::with_capacity(vstup.len() * 24 / bitov);
            for s in vstup.chunks_exact(vzoriek * bitov / 8) {
                let (hore, dole) = s.split_at(2 * vzoriek);
                for (i, h) in hore.chunks_exact(2).enumerate() {
                    von.extend(h);
                    von.push(match bitov {
                        20 if i % 2 == 0 => dole[i / 2] & 0xF0,
                        20 => dole[i / 2] << 4,
                        _ => dole[i],
                    });
                }
            }
            von
        };
        Some((von, (pred * 8 / (bitov * k)) as i64))
    }
}

impl Tok {
    fn novy(cislo: u16, kodek: &Kodek) -> Tok {
        let spracovanie = match kodek {
            k if ramce::ma_ramcovanie(k) => Spracovanie::Ramce(Ramcovac::default()),
            k if k.druh() == DruhStopy::Video => {
                Spracovanie::Obrazy(Delic::novy(k.clone()), Casovac::default())
            }
            Kodek::Pcm(_) => Spracovanie::Lpcm(Lpcm::default()),
            Kodek::VobSub => Spracovanie::Titulky { spu: Vec::new(), pts: None, pozicia: 0 },
            _ => Spracovanie::Cele,
        };
        Tok { cislo, spracovanie, rozbalenie: Rozbalenie33::nove(), prerusenie: true, od_kluca: None }
    }

    fn vynuluj(&mut self, rozbalit_od: i64, od_kluca: Option<i64>) {
        match &mut self.spracovanie {
            Spracovanie::Ramce(r) => r.vynuluj(),
            Spracovanie::Obrazy(d, c) => {
                d.vynuluj();
                c.vynuluj();
                self.od_kluca = od_kluca;
            }
            Spracovanie::Lpcm(l) => l.zvysok.clear(),
            Spracovanie::Titulky { spu, .. } => spu.clear(),
            Spracovanie::Cele => {}
        }
        self.rozbalenie.zacni(rozbalit_od);
        self.prerusenie = true;
    }

    /// Údaje jedného PES (alebo koniec súboru, keď `pes` nie je) → hotové pakety stopy `i`.
    fn prijmi(
        &mut self,
        pes: Option<(&[u8], Option<u64>, u64)>,
        stopa: &mut Stopa,
        i: usize,
        najviac: usize,
        fronta: &mut VecDeque<Paket>,
    ) {
        let koniec = pes.is_none();
        let (data, pts, pozicia) = pes.unwrap_or_default();
        let pts = pts.map(|t| self.rozbalenie.rozbal(t));
        let mut paket = Paket { stopa: i, pts, dts: pts, klucovy: true, pozicia, ..Paket::default() };
        match &mut self.spracovanie {
            Spracovanie::Ramce(r) => {
                if !koniec {
                    self.prerusenie |= !r.pridaj(data, pts, pozicia, najviac);
                }
                r.vyrez(stopa, i, koniec, &mut self.prerusenie, fronta);
                return;
            }
            Spracovanie::Obrazy(delic, casovac) => {
                if !koniec {
                    self.prerusenie |= !delic.pridaj(data, pts, pozicia, najviac);
                }
                while let Some(j) = delic.dalsia(koniec) {
                    let klucovy = klucova_jednotka(&stopa.kodek, &j.data).unwrap_or(false);
                    let mut pts = j.pts;
                    if let Some(cas) = self.od_kluca {
                        if !klucovy {
                            continue;
                        }
                        pts = pts.or(Some(cas));
                        self.od_kluca = None;
                    }
                    if stopa.video.is_none() {
                        stopa.video = sps::z_annex_b(&stopa.kodek, &j.data);
                    }
                    let prerusenie = std::mem::take(&mut self.prerusenie);
                    let pozicia = j.pozicia;
                    let p = Paket {
                        stopa: i,
                        data: j.data,
                        pts,
                        klucovy,
                        prerusenie,
                        pozicia,
                        ..Paket::default()
                    };
                    match stopa.kodek {
                        Kodek::Mpeg2Video => casovac.pridaj(p, fronta),
                        _ => fronta.push_back(p),
                    }
                }
                if koniec {
                    casovac.koniec(fronta);
                }
                return;
            }
            _ if koniec => return,
            Spracovanie::Lpcm(l) => {
                let Some((zvuk, pred)) = l.preved(data) else { return };
                let Some(z) = stopa.zvuk else { return };
                let Kodek::Pcm(pcm) = stopa.kodek else { return };
                let ramcov = (zvuk.len() / (usize::from(pcm.bajtov) * usize::from(z.kanalov))) as i64;
                let tiky = |n: i64| n * 90_000 / i64::from(z.frekvencia);
                paket.pts = pts.map(|t| t - tiky(pred));
                paket.dts = paket.pts;
                paket.trvanie = Some(tiky(ramcov));
                paket.data = zvuk;
            }
            Spracovanie::Titulky { spu, pts: zaciatok, pozicia: kde } => {
                // jednotka titulkov má na začiatku svoju dĺžku a môže byť vo viacerých PES
                if spu.is_empty() {
                    (*zaciatok, *kde) = (pts, pozicia);
                }
                spu.extend_from_slice(data.get(1..).unwrap_or_default());
                let dlzka = spu.get(..2).map_or(usize::MAX, |d| u16::from_be_bytes([d[0], d[1]]).into());
                if spu.len() < dlzka {
                    return;
                }
                (paket.pts, paket.dts, paket.pozicia) = (*zaciatok, *zaciatok, *kde);
                paket.data = std::mem::take(spu);
                paket.data.truncate(dlzka);
            }
            Spracovanie::Cele => paket.data = data.to_vec(),
        }
        paket.prerusenie = std::mem::take(&mut self.prerusenie);
        if !paket.data.is_empty() {
            fronta.push_back(paket);
        }
    }
}

impl<Z: ZdrojBajtov> Ps<Z> {
    pub fn otvor(zdroj: Z, limity: Limity) -> Vysledok<Ps<Z>> {
        let mut s = Ps {
            c: Citac::novy(zdroj, Citac::<Z>::PREDVOLENA_DAVKA),
            limity,
            stopy: Vec::new(),
            toky: Vec::new(),
            fronta: VecDeque::new(),
            mapa: [0; 256],
            hladam_stopy: true,
            p: 0,
            prvy_pts: 0,
            trvanie_ns: None,
            skoncene: false,
        };
        s.najdi_stopy()?;
        s.zisti_trvanie()?;
        Ok(s)
    }

    /// Prejde začiatok súboru: stopy, ich parametre a prvý čas.
    fn najdi_stopy(&mut self) -> Vysledok<()> {
        let mut prvy = None;
        while self.p < SKUSKA && !self.skoncene {
            self.krok()?;
            // čas pred prvou značkou obrazu chýba, preto sa hľadá najmenší
            let casy = self.fronta.drain(..).filter_map(|p| p.pts);
            prvy = casy.chain(prvy).min();
        }
        self.hladam_stopy = false;
        let mut dvojice: Vec<_> = self.stopy.drain(..).zip(self.toky.drain(..)).collect();
        // zvuk, v ktorom sa nenašiel ani jeden rámec, nie je zvuk
        dvojice.retain(|(s, _)| s.druh != DruhStopy::Zvuk || s.zvuk.is_some() || s.kodek == Kodek::Dts);
        dvojice.sort_by_key(|(s, t)| (s.druh != DruhStopy::Video, s.druh != DruhStopy::Zvuk, t.cislo));
        (self.stopy, self.toky) = dvojice.into_iter().unzip();
        if self.stopy.is_empty() {
            return Err(Chyba::PoskodeneData("MPEG: súbor nemá žiadnu známu stopu".into()));
        }
        let rozmer = self.stopy.iter().find_map(|s| s.video).map(|v| (v.sirka, v.vyska));
        for druh in [DruhStopy::Video, DruhStopy::Zvuk] {
            if let Some(s) = self.stopy.iter_mut().find(|s| s.druh == druh) {
                s.predvolena = true;
            }
        }
        if let Some((s, v)) = rozmer {
            // titulky DVD: plocha, na ktorú sa kreslia (ako v súbore .idx)
            for t in self.stopy.iter_mut().filter(|s| s.kodek == Kodek::VobSub) {
                t.konfiguracia = format!("size: {s}x{v}\n").into_bytes();
            }
        }
        self.prvy_pts = prvy.unwrap_or(0);
        self.vrat_na(0, None);
        Ok(())
    }

    fn zisti_trvanie(&mut self) -> Vysledok<()> {
        let od = self.c.dlzka().saturating_sub(SKUSKA);
        let od = if od > 0 { self.zvazok_od(od)?.unwrap_or(0) } else { 0 };
        self.vrat_na(od, None);
        let mut koniec = None;
        while let Some(p) = self.dalsi_paket()? {
            koniec = koniec.max(p.pts.map(|t| t + p.trvanie.unwrap_or(0)));
        }
        let trvanie = koniec.map(|k| k - self.prvy_pts).filter(|t| *t > 0);
        self.trvanie_ns = trvanie.and_then(|t| na_ns(t, zakladna_90k()));
        self.vrat_na(0, None);
        Ok(())
    }

    /// Čítanie bude pokračovať od `p`; s `od_kluca` obraz začne kľúčovým obrazom s týmto časom.
    fn vrat_na(&mut self, p: u64, od_kluca: Option<i64>) {
        self.p = p;
        self.skoncene = false;
        self.fronta.clear();
        for t in &mut self.toky {
            t.vynuluj(od_kluca.unwrap_or(self.prvy_pts), od_kluca);
        }
    }

    /// Najbližší začiatok zväzku od `p`.
    fn zvazok_od(&mut self, mut p: u64) -> Vysledok<Option<u64>> {
        let hranica = p.saturating_add(HLADANIE);
        while p < hranica {
            let okno = self.c.bajty(p, 64 << 10)?;
            if let Some(i) = okno.windows(4).position(|w| w == ZVAZOK) {
                return Ok(Some(p + i as u64));
            }
            if okno.len() < 4 {
                break;
            }
            p += okno.len() as u64 - 3;
        }
        Ok(None)
    }

    /// Spracuje jednu časť toku na polohe `p` (hlavičku zväzku alebo PES).
    fn krok(&mut self) -> Vysledok<()> {
        let p = self.p;
        let h = self.c.bajty(p, 14)?;
        if h.len() < 6 {
            return self.dokonci();
        }
        let id = h[3];
        let mut dlzka = 6 + u64::from(u16::from_be_bytes([h[4], h[5]]));
        if h[..3] != [0, 0, 1] || id < 0xB9 || (dlzka == 6 && id > 0xBB) {
            // poškodenie alebo PES bez dĺžky: pokračuje sa ďalším zväzkom
            self.toky.iter_mut().for_each(|t| t.prerusenie = true);
            match self.zvazok_od(p + 1)? {
                Some(q) => self.p = q,
                None => self.dokonci()?,
            }
            return Ok(());
        }
        if id == 0xBA {
            dlzka = if h[4] >> 6 == 1 { 14 + u64::from(h.get(13).map_or(0, |b| b & 7)) } else { 12 };
        } else if id == 0xB9 {
            dlzka = 4;
        }
        self.p = p + dlzka;
        if matches!(id, 0xBC | 0xBD | 0xC0..=0xEF) {
            let d = self.c.bajty(p, dlzka as usize)?.to_vec();
            if id == 0xBC {
                self.precitaj_mapu(&d);
            } else {
                self.pes(id, &d, p)?;
            }
        }
        Ok(())
    }

    /// Mapa programu: typ každého toku.
    fn precitaj_mapu(&mut self, d: &[u8]) {
        let dvojica = |i: usize| Some(usize::from(u16::from_be_bytes([*d.get(i)?, *d.get(i + 1)?])));
        let Some(mut i) = dvojica(8).map(|n| 10 + n) else { return };
        let Some(po) = dvojica(i).map(|n| i + 2 + n) else { return };
        i += 2;
        while let (true, Some(typ), Some(n)) = (i < po, dvojica(i), dvojica(i + 2)) {
            self.mapa[typ & 0xFF] = (typ >> 8) as u8;
            i += 4 + n;
        }
    }

    fn pes(&mut self, id: u8, d: &[u8], pozicia: u64) -> Vysledok<()> {
        let Some((pts, od)) = hlavicka(d) else { return Ok(()) };
        let mut data = d.get(od..).unwrap_or_default();
        if data.is_empty() {
            return Ok(());
        }
        let mut cislo = u16::from(id) << 8;
        let mut kodek = None;
        if id == 0xBD {
            let Some((c, k, hlava)) = podtok(data) else { return Ok(()) };
            cislo |= u16::from(c);
            // LPCM a titulky si hlavičku podtoku prečítajú samy
            if !matches!(k, Kodek::Pcm(_) | Kodek::VobSub) {
                data = data.get(hlava..).unwrap_or_default();
            }
            kodek = Some(k);
        }
        let i = match self.toky.iter().position(|t| t.cislo == cislo) {
            Some(i) => i,
            None if self.hladam_stopy => {
                let k = kodek.or_else(|| match (self.mapa[usize::from(id)], id) {
                    (0x01 | 0x02, _) => Some(Kodek::Mpeg2Video),
                    (0x10, _) => Some(Kodek::Mpeg4Cast2),
                    (0x1B, _) => Some(Kodek::H264),
                    (0x24, _) => Some(Kodek::Hevc),
                    (0x0F, _) => Some(Kodek::Aac),
                    (0x11, _) => Some(Kodek::AacLatm),
                    (0x81, _) => Some(Kodek::Ac3),
                    (_, 0xE0..) => kodek_obrazu(data),
                    _ => Some(kodek_zvuku(data)),
                });
                // obraz sa spozná až od hlavičky sekvencie
                let Some(k) = k else { return Ok(()) };
                self.limity.over_stopy(self.stopy.len() + 1)?;
                self.toky.push(Tok::novy(cislo, &k));
                let mut s = Stopa::nova(cislo.into(), k, zakladna_90k());
                if let (Kodek::Pcm(pcm), Some((_, frekvencia, kanalov))) = (&s.kodek, Lpcm::popis(data)) {
                    let rozlozenie =
                        RozlozenieKanalov::predvolene(kanalov).unwrap_or(RozlozenieKanalov::STEREO);
                    s.zvuk = Some(ParametreZvuku { frekvencia, kanalov, rozlozenie, bitov: Some(pcm.bitov) });
                }
                self.stopy.push(s);
                self.toky.len() - 1
            }
            None => return Ok(()),
        };
        let najviac = self.limity.paket as usize;
        self.toky[i].prijmi(Some((data, pts, pozicia)), &mut self.stopy[i], i, najviac, &mut self.fronta);
        Ok(())
    }

    /// Koniec súboru: z rozpracovaných údajov ostane, čo je celé.
    fn dokonci(&mut self) -> Vysledok<()> {
        let najviac = self.limity.paket as usize;
        for (i, (t, s)) in self.toky.iter_mut().zip(&mut self.stopy).enumerate() {
            t.prijmi(None, s, i, najviac, &mut self.fronta);
        }
        self.skoncene = true;
        Ok(())
    }

    /// Kľúčové obrazy (alebo pakety) stopy v [od, po): (poloha, čas).
    fn kluce(&mut self, od: u64, po: u64, stopa: usize) -> Vysledok<Vec<(u64, i64)>> {
        self.vrat_na(od, None);
        let mut von = Vec::new();
        while self.p < po && !self.skoncene {
            self.krok()?;
            let kluce = self.fronta.drain(..).filter(|p| p.stopa == stopa && p.klucovy);
            von.extend(kluce.filter_map(|p| Some((p.pozicia, p.pts?))));
        }
        Ok(von)
    }

    /// Prvý čas stopy od polohy `od`; hľadá sa len po hranicu `po`.
    fn cas_od(&mut self, od: u64, po: u64, stopa: usize) -> Vysledok<Option<i64>> {
        let Some(od) = self.zvazok_od(od)? else { return Ok(None) };
        self.vrat_na(od, None);
        while self.p < po && !self.skoncene {
            self.krok()?;
            let cas = self.fronta.drain(..).filter(|p| p.stopa == stopa).find_map(|p| p.pts);
            if cas.is_some() {
                return Ok(cas);
            }
        }
        Ok(None)
    }

    fn posun_na(&mut self, ciel: i64) -> Vysledok<i64> {
        // stopy sú zoradené, obraz je prvý
        let stopa = 0;
        let (mut lo, mut hi) = (0, self.c.dlzka());
        while hi - lo > KROK {
            let stred = lo + (hi - lo) / 2;
            match self.cas_od(stred, hi, stopa)? {
                Some(t) if t <= ciel => lo = stred,
                _ => hi = stred,
            }
        }
        let po = lo + 2 * KROK;
        let mut okno = 2 * KROK;
        let (poloha, cas) = loop {
            let od = po.saturating_sub(okno);
            let od = if od > 0 { self.zvazok_od(od)?.unwrap_or(0) } else { 0 };
            let kluce = self.kluce(od, po, stopa)?;
            match kluce.iter().rfind(|k| k.1 <= ciel).or(kluce.first().filter(|_| od == 0)) {
                Some(k) => break *k,
                None if od == 0 => break (0, self.prvy_pts),
                None => okno *= 2,
            }
        };
        self.vrat_na(poloha, Some(cas));
        Ok(cas)
    }
}

impl<Z: ZdrojBajtov> Kontajner for Ps<Z> {
    fn format(&self) -> FormatKontajnera {
        FormatKontajnera::MpegPs
    }

    fn stopy(&self) -> &[Stopa] {
        &self.stopy
    }

    fn trvanie_ns(&self) -> Option<i64> {
        self.trvanie_ns
    }

    fn zaciatok_ns(&self) -> Option<i64> {
        na_ns(self.prvy_pts, zakladna_90k())
    }

    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        while self.fronta.is_empty() && !self.skoncene {
            self.krok()?;
        }
        Ok(self.fronta.pop_front())
    }

    fn posun(&mut self, ciel_ns: i64, _sposob: Posun) -> Vysledok<i64> {
        let davka = self.c.davka();
        self.c.nastav_davku(256 << 10);
        let r = self.posun_na(z_ns(ciel_ns, zakladna_90k()).unwrap_or(0));
        self.c.nastav_davku(davka);
        r.map(|t| na_ns(t, zakladna_90k()).unwrap_or(0))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::jednotky::skusky::{obraz, sekvencia};
    use crate::zdroj::PametovyZdroj;
    use orchidea_jadro::nahoda::Nahoda;

    fn znacka(uvod: u8, t: u64) -> [u8; 5] {
        let b = |posun: u32| (t >> posun) as u8;
        [uvod << 4 | b(29) & 0xE | 1, b(22), b(14) | 1, b(7), b(0) << 1 | 1]
    }

    /// PES so značkou alebo bez nej, v podobe MPEG-2 alebo MPEG-1.
    fn pes(id: u8, pts: Option<u64>, data: &[u8], mpeg1: bool) -> Vec<u8> {
        let hlava = match (mpeg1, pts) {
            (true, Some(t)) => [&[0xFF, 0xFF, 0x60, 0x20][..], &znacka(2, t)].concat(),
            (true, None) => vec![0x0F],
            (false, Some(t)) => [&[0x80, 0x80, 5][..], &znacka(2, t)].concat(),
            (false, None) => vec![0x80, 0, 0],
        };
        let n = (hlava.len() + data.len()) as u16;
        [&[0, 0, 1, id][..], &n.to_be_bytes(), &hlava, data].concat()
    }

    fn zvazok(mpeg1: bool) -> Vec<u8> {
        let mut v = ZVAZOK.to_vec();
        v.extend(if mpeg1 {
            vec![0x21, 0, 1, 0, 1, 0x80, 0, 1]
        } else {
            vec![0x44, 0, 4, 0, 4, 1, 0, 0, 3, 0xF9]
        });
        if !mpeg1 {
            v.extend([0xFF]); // jeden bajt výplne podľa dolných bitov 0xF9
        }
        v
    }

    /// `skupin` skupín po 15 obrazoch I B B P … (30000/1001), časovú značku má len obraz I. K tomu LPCM a titulky.
    fn subor(skupin: u64, mpeg1: bool) -> Vec<u8> {
        let mut video = Vec::new();
        for g in 0..skupin {
            // obraz I je v poradí zobrazenia druhý, prvé dva obrazy B patria pred neho
            let prvy = 90_000 + (g * 15 + 2) * 3003;
            for i in 0..15u16 {
                let (poradie, druh) = match (i, i % 3) {
                    (0, _) => (2, 1),
                    (_, 0) => (i + 2, 2),
                    _ => (i - 1, 3),
                };
                let mut d = if i == 0 { sekvencia() } else { Vec::new() };
                d.extend(obraz(poradie, druh, 3, false));
                d.extend([0x55; 300]);
                video.push((d, (i == 0).then_some(prvy)));
            }
        }
        let mut v = Vec::new();
        let titulky: Vec<u8> = [&[0, 10][..], &[1, 2, 3, 4, 5, 6, 7, 8]].concat();
        for (i, (d, pts)) in video.iter().enumerate() {
            v.extend(zvazok(mpeg1));
            // každý obraz vo dvoch PES
            v.extend(pes(0xE0, *pts, &d[..200], mpeg1));
            v.extend(pes(0xE0, None, &d[200..], mpeg1));
            let hlava = [0xA0, 1, 0, 4, 0, 1, 0x80];
            let zvuk = [&hlava[..], &[i as u8; 1600 * 4]].concat();
            v.extend(pes(0xBD, Some(90_000 + i as u64 * 3000), &zvuk, mpeg1));
            if i % 40 == 5 {
                v.extend(pes(0xBD, Some(100_000), &[&[0x21][..], &titulky[..4]].concat(), mpeg1));
                v.extend(pes(0xBD, None, &[&[0x21][..], &titulky[4..]].concat(), mpeg1));
            }
            v.extend([0, 0, 1, 0xBE, 0, 3, 0xFF, 0xFF, 0xFF]);
        }
        v.extend([0, 0, 1, 0xB9]);
        v
    }

    fn otvor(d: Vec<u8>) -> Vysledok<Ps<PametovyZdroj>> {
        Ps::otvor(PametovyZdroj::novy(d), Limity::default())
    }

    #[test]
    fn stopy_casy_a_podtoky_dvd() {
        for mpeg1 in [false, true] {
            let d = subor(4, mpeg1);
            assert!(je_tok(&d));
            let mut s = otvor(d).unwrap();
            let stopy: Vec<_> = s.stopy().iter().map(|s| (s.cislo, s.kodek.meno(), s.predvolena)).collect();
            assert_eq!(
                stopy,
                [
                    (0xE000, "MPEG-2 video".into(), true),
                    (0xBDA0, "PCM 16 b".into(), true),
                    (0xBD21, "VobSub".into(), false)
                ]
            );
            assert_eq!(s.stopy()[0].video.map(|v| (v.sirka, v.vyska)), Some((720, 480)));
            assert_eq!(s.stopy()[2].konfiguracia, b"size: 720x480\n");
            assert_eq!(s.zaciatok_ns(), Some(1_000_000_000));
            assert_eq!(s.trvanie_ns(), na_ns(60 * 3003, zakladna_90k()));
            let p: Vec<_> = std::iter::from_fn(|| s.dalsi_paket().unwrap()).collect();
            let mut casy: Vec<_> = p.iter().filter(|p| p.stopa == 0).map(|p| p.pts.unwrap()).collect();
            casy.sort_unstable();
            assert_eq!(casy, (0..60).map(|i| 90_000 + i * 3003).collect::<Vec<_>>());
            let zvuk: Vec<_> = p.iter().filter(|p| p.stopa == 1).collect();
            assert!(zvuk.iter().enumerate().all(|(i, p)| p.pts == Some(90_000 + i as i64 * 3000)));
            assert!(zvuk.iter().all(|p| (p.data.len(), p.trvanie) == (6400, Some(3000))));
            let t: Vec<_> = p.iter().filter(|p| p.stopa == 2).collect();
            assert_eq!((t.len(), t[0].pts, &t[0].data[..4]), (2, Some(100_000), &[0, 10, 1, 2][..]));
            assert_eq!(p.iter().filter(|p| p.stopa == 0 && p.klucovy).count(), 4);
        }
    }

    #[test]
    fn posun_na_klucovy_obraz() {
        // vyše 5 MB, aby sa interval delil
        let mut s = otvor(subor(50, false)).unwrap();
        let snimka = |n: i64| 90_000 + n * 3003;
        for (ciel, kluc) in
            [(snimka(496), 482), (snimka(497), 497), (snimka(500), 497), (snimka(3), 2), (0, 2)]
        {
            let t = s.posun(na_ns(ciel, zakladna_90k()).unwrap(), Posun::Presny).unwrap();
            assert_eq!(t, na_ns(snimka(kluc), zakladna_90k()).unwrap(), "{ciel}");
            let p: Vec<_> = std::iter::from_fn(|| s.dalsi_paket().unwrap()).collect();
            let v: Vec<_> = p.iter().filter(|p| p.stopa == 0).take(4).map(|p| (p.pts, p.klucovy)).collect();
            let ocak = [(kluc, true), (kluc - 2, false), (kluc - 1, false), (kluc + 3, false)];
            assert_eq!(v, ocak.map(|(n, k)| (Some(snimka(n)), k)));
            let zvuk = p.iter().find(|p| p.stopa == 1).unwrap();
            assert!(zvuk.prerusenie && zvuk.pts.unwrap() <= snimka(kluc));
        }
        s.posun(i64::MAX, Posun::Presny).unwrap();
        assert!(s.dalsi_paket().unwrap().unwrap().pts.unwrap() > snimka(700));
    }

    #[test]
    fn dvadsat_a_dvadsatstyri_bitov() {
        // dva rámce stereo: vzorky 0x111213, 0x212223, 0x313233, 0x414243
        let mut l = Lpcm::default();
        let hlava = |b| [0xA0, 1, 0, 4, 0, b, 0x80];
        let hore = [0x11, 0x12, 0x21, 0x22, 0x31, 0x32, 0x41, 0x42];
        let celky = [&hlava(0x81)[..], &hore, &[0x13, 0x23, 0x33, 0x43]].concat();
        // skupina rozdelená do dvoch PES; druhá značka platí až za zvyškom
        assert_eq!(l.preved(&celky[..15]).unwrap().0, []);
        let druhy = [&hlava(0x81)[..], &celky[15..], &hore, &[0x13, 0x23, 0x33, 0x43]].concat();
        let (von, _) = l.preved(&druhy).unwrap();
        let ocak = [0x11, 0x12, 0x13, 0x21, 0x22, 0x23, 0x31, 0x32, 0x33, 0x41, 0x42, 0x43];
        assert_eq!(von, [ocak, ocak].concat());
        let dvadsat = [&hlava(0x41)[..], &hore, &[0x1F, 0x2E], &hore, &[0x1F, 0x2E]].concat();
        let (von, pred) = Lpcm::default().preved(&dvadsat).unwrap();
        let ocak = [0x11, 0x12, 0x10, 0x21, 0x22, 0xF0, 0x31, 0x32, 0x20, 0x41, 0x42, 0xE0];
        assert_eq!((von, pred), ([ocak, ocak].concat(), 0));
    }

    #[test]
    fn poskodene_subory() {
        let dobry = subor(1, false);
        let mut n = Nahoda::zo_semienka(8);
        for i in 0..2_000 {
            let mut d = dobry.clone();
            for _ in 0..1 + n.dalsie() % 20 {
                let kde = n.dalsie() as usize % d.len();
                d[kde] = n.dalsie() as u8;
            }
            if i % 3 == 0 {
                d.truncate(n.dalsie() as usize % d.len());
            }
            let Ok(mut s) = otvor(d) else { continue };
            s.posun((n.dalsie() % 3_000_000_000) as i64, Posun::Presny).unwrap();
            let pocet = std::iter::from_fn(|| s.dalsi_paket().unwrap()).count();
            assert!(pocet < 1000);
        }
    }
}

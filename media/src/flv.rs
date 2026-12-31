//! **FLV** (Flash Video) – staršie videá z webu a nahrávky vysielacích programov. Opis: Adobe Flash Video File Format
//! 10.1, príloha E; novšie kodeky (HEVC, AV1, VP9, Opus, AC-3) podľa Enhanced RTMP (Veovera).
//!
//! - Súbor je rad značiek: zvuk, obraz a údaje, každá s časom v milisekundách a za ňou jej dĺžka.
//! - Obraz H.264, HEVC, AV1, VP9 a VP8, zvuk AAC, MP3, PCM, G.711, Opus, FLAC, AC-3 a E-AC-3. Najstaršie kodeky
//!   (Sorenson H.263, VP6, Speex, Nellymoser) sa ukážu ako neznáme.
//! - Posun: delenie intervalu; začiatok značky sa z ľubovoľného miesta nájde podľa zhody dĺžok.

use crate::cas::{na_ns, z_ns, zakladna_z_frekvencie};
use crate::delenie::{Hladatelne, kluc_pred};
use crate::kontajner::{FormatKontajnera, Kontajner, Posun};
use crate::limity::Limity;
use crate::paket::Paket;
use crate::sps;
use crate::stopa::{
    CisloPcm, DruhStopy, Kodek, ParametreVidea, ParametreZvuku, PopisPcm, PoradieBajtov, Stopa,
};
use crate::zdroj::{Citac, ZdrojBajtov};
use crate::zvuk::RozlozenieKanalov;
use orchidea_jadro::{Chyba, Vysledok};

const ZVUK: u8 = 8;
const OBRAZ: u8 = 9;
const UDAJE: u8 = 18;
/// Koľko bajtov od začiatku sa hľadajú stopy a ako ďaleko začiatok značky po poškodení.
const SKUSKA: u64 = 4 << 20;
const HLADANIE: u64 = 32 << 20;

/// Čítačka súborov FLV.
#[derive(Debug)]
pub struct Flv<Z> {
    c: Citac<Z>,
    limity: Limity,
    stopy: Vec<Stopa>,
    /// poloha prvej značky
    zaciatok: u64,
    p: u64,
    trvanie_ns: Option<i64>,
    prvy_pts: i64,
    prerusenie: [bool; 2],
}

/// Hlavička značky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Znacka {
    druh: u8,
    dlzka: u32,
    /// milisekundy
    cas: i64,
}

/// Obsah značky so zvukom alebo obrazom.
#[derive(Debug, PartialEq, Eq)]
struct Obsah<'a> {
    kodek: Kodek,
    nastavenie: bool,
    klucovy: bool,
    /// o koľko neskôr sa obraz zobrazí (ms)
    posun: i64,
    data: &'a [u8],
}

pub fn je_subor(d: &[u8]) -> bool {
    d.starts_with(b"FLV\x01") && d.len() >= 9 && d[5..8] == [0; 3]
}

fn be24(d: &[u8]) -> u32 {
    u32::from_be_bytes([0, d[0], d[1], d[2]])
}

impl Znacka {
    fn z_hlavicky(d: &[u8]) -> Option<Znacka> {
        let d = d.get(..11)?;
        // číslo prúdu je vždy 0; tretí bit druhu znamená šifrovanie
        let dobra = matches!(d[0], ZVUK | OBRAZ | UDAJE) && d[8..11] == [0; 3];
        let cas = i32::from_be_bytes([d[7], d[4], d[5], d[6]]);
        dobra.then(|| Znacka { druh: d[0], dlzka: be24(&d[1..]), cas: cas.into() })
    }

    /// Dĺžka s hlavičkou; za ňou ide ešte raz ako 32-bitové číslo.
    fn celkom(&self) -> u64 {
        11 + u64::from(self.dlzka)
    }
}

/// Kodek podľa štyroch písmen (Enhanced RTMP).
fn podla_mena(meno: &[u8]) -> Kodek {
    match meno {
        b"avc1" => Kodek::H264,
        b"hvc1" => Kodek::Hevc,
        b"av01" => Kodek::Av1,
        b"vp09" => Kodek::Vp9,
        b"vp08" => Kodek::Vp8,
        b"mp4a" => Kodek::Aac,
        b"Opus" => Kodek::Opus,
        b"fLaC" => Kodek::Flac,
        b"ac-3" => Kodek::Ac3,
        b"ec-3" => Kodek::Eac3,
        b".mp3" => Kodek::MpegAudio { vrstva: 3 },
        _ => Kodek::Neznamy(String::from_utf8_lossy(meno).into_owned()),
    }
}

fn obraz(d: &[u8]) -> Option<Obsah<'_>> {
    let (&prvy, telo) = d.split_first()?;
    let klucovy = prvy >> 4 & 7 == 1;
    if prvy >> 4 & 7 == 5 {
        return None; // pokyn pre prehrávač, nie obraz
    }
    let posun = |d: &[u8]| i64::from((be24(d) << 8) as i32 >> 8);
    let obsah = |kodek, nastavenie, posun, data| Some(Obsah { kodek, nastavenie, klucovy, posun, data });
    if prvy & 0x80 != 0 {
        let (meno, telo) = telo.split_at_checked(4)?;
        let kodek = podla_mena(meno);
        let s_posunom = matches!(kodek, Kodek::H264 | Kodek::Hevc);
        return match prvy & 15 {
            0 => obsah(kodek, true, 0, telo),
            1 if s_posunom => obsah(kodek, false, posun(telo.get(..3)?), &telo[3..]),
            1 | 3 => obsah(kodek, false, 0, telo),
            _ => None,
        };
    }
    let kodek = match prvy & 15 {
        2 => Kodek::Neznamy("Sorenson H.263".into()),
        3 | 6 => Kodek::Neznamy("Screen Video".into()),
        4 | 5 => Kodek::Neznamy("VP6".into()),
        7 => Kodek::H264,
        // mimo normy, ale rozšírené u ázijských služieb
        12 => Kodek::Hevc,
        _ => return None,
    };
    if !matches!(kodek, Kodek::H264 | Kodek::Hevc) {
        return obsah(kodek, false, 0, telo);
    }
    let data = telo.get(4..)?;
    match telo[0] {
        0 => obsah(kodek, true, 0, data),
        1 => obsah(kodek, false, posun(&telo[1..]), data),
        _ => None,
    }
}

fn zvuk(d: &[u8]) -> Option<Obsah<'_>> {
    let (&prvy, telo) = d.split_first()?;
    let obsah = |kodek, nastavenie, data| Some(Obsah { kodek, nastavenie, klucovy: true, posun: 0, data });
    let pcm = |bitov, bajtov, cislo| {
        Kodek::Pcm(PopisPcm { bitov, bajtov, poradie: PoradieBajtov::MaloKoncove, cislo })
    };
    match prvy >> 4 {
        0 | 3 if prvy & 2 == 0 => obsah(pcm(8, 1, CisloPcm::BezZnamienka), false, telo),
        0 | 3 => obsah(pcm(16, 2, CisloPcm::SoZnamienkom), false, telo),
        2 | 14 => obsah(Kodek::MpegAudio { vrstva: 3 }, false, telo),
        7 => obsah(pcm(16, 1, CisloPcm::ZakonA), false, telo),
        8 => obsah(pcm(16, 1, CisloPcm::ZakonMi), false, telo),
        9 => {
            let (meno, telo) = telo.split_at_checked(4)?;
            (prvy & 15 < 2).then(|| obsah(podla_mena(meno), prvy & 15 == 0, telo))?
        }
        10 => obsah(Kodek::Aac, *telo.first()? == 0, &telo[1..]),
        1 => obsah(Kodek::Neznamy("ADPCM".into()), false, telo),
        4..=6 => obsah(Kodek::Neznamy("Nellymoser".into()), false, telo),
        11 => obsah(Kodek::Neznamy("Speex".into()), false, telo),
        _ => None,
    }
}

/// Frekvencia a kanály z prvého bajtu značky so zvukom; pri AAC, MP3 a G.711 neplatia vždy.
fn podla_znacky(prvy: u8) -> ParametreZvuku {
    let frekvencia = match prvy >> 4 {
        7 | 8 => 8_000,
        9 => 48_000,
        _ => [5_512, 11_025, 22_050, 44_100][usize::from(prvy >> 2 & 3)],
    };
    let kanalov = if prvy >> 4 == 9 { 2 } else { 1 + (prvy & 1) };
    let rozlozenie = if kanalov == 1 { RozlozenieKanalov::MONO } else { RozlozenieKanalov::STEREO };
    ParametreZvuku { frekvencia, kanalov, rozlozenie, bitov: None }
}

/// Číslo z údajov `onMetaData` (AMF0): za menom je druh 0 a osem bajtov.
fn udaj(d: &[u8], meno: &str) -> Option<f64> {
    let kluc = [&(meno.len() as u16).to_be_bytes()[..], meno.as_bytes(), &[0]].concat();
    let i = d.windows(kluc.len()).position(|w| w == kluc)? + kluc.len();
    let x = f64::from_be_bytes(d.get(i..i + 8)?.try_into().ok()?);
    (x.is_finite() && x > 0.0).then_some(x)
}

impl<Z: ZdrojBajtov> Flv<Z> {
    pub fn otvor(zdroj: Z, limity: Limity) -> Vysledok<Flv<Z>> {
        let mut c = Citac::novy(zdroj, Citac::<Z>::PREDVOLENA_DAVKA);
        let h = c.bajty(0, 9)?;
        if !je_subor(h) {
            return Err(Chyba::PoskodeneData("FLV: neznámy začiatok súboru".into()));
        }
        // za hlavičkou je dĺžka „nultej“ značky
        let zaciatok = u64::from(h[8]).max(9) + 4;
        let mut s = Flv {
            c,
            limity,
            stopy: Vec::new(),
            zaciatok,
            p: zaciatok,
            trvanie_ns: None,
            prvy_pts: 0,
            prerusenie: [true; 2],
        };
        let trvanie = s.najdi_stopy()?;
        s.trvanie_ns = s.posledny_cas()?.map(|t| t - s.prvy_pts).filter(|t| *t > 0).map(|t| t * 1_000_000);
        s.trvanie_ns = s.trvanie_ns.or(trvanie.map(|t| (t * 1e9) as i64));
        s.vrat_na(zaciatok);
        Ok(s)
    }

    /// Prejde začiatok súboru: stopy a ich nastavenie. Vráti trvanie z údajov (s), ak ho súbor uvádza.
    fn najdi_stopy(&mut self) -> Vysledok<Option<f64>> {
        let zakladna = zakladna_z_frekvencie(1000).ok_or_else(|| Chyba::PoskodeneData("FLV: čas".into()))?;
        let (mut trvanie, mut rozmer, mut prvy) = (None, None, None);
        while self.p < SKUSKA && self.stopy.iter().filter(|s| pripravena(s)).count() < 2 {
            let Some((z, d, _)) = self.znacka()? else { break };
            if z.druh == UDAJE {
                trvanie = trvanie.or(udaj(&d, "duration"));
                rozmer = rozmer.or(udaj(&d, "width").zip(udaj(&d, "height")));
                continue;
            }
            let Some(o) = obsah(z.druh, &d) else { continue };
            let i = match self.stopy.iter().position(|s| s.cislo == z.druh.into()) {
                Some(i) => i,
                None => {
                    let mut s = Stopa::nova(z.druh.into(), o.kodek.clone(), zakladna);
                    s.predvolena = true;
                    self.stopy.push(s);
                    self.stopy.len() - 1
                }
            };
            let s = &mut self.stopy[i];
            if !o.nastavenie {
                let cas = z.cas + o.posun;
                prvy = Some(prvy.map_or(cas, |p: i64| p.min(cas)));
            } else if s.konfiguracia.is_empty() {
                s.konfiguracia = o.data.to_vec();
            }
            if z.druh == ZVUK && s.zvuk.is_none() {
                s.zvuk = parametre_zvuku(s, d[0], &o);
            } else if z.druh == OBRAZ && s.video.is_none() {
                s.video = sps::z_konfiguracie(&s.kodek, &s.konfiguracia);
            }
        }
        // zvuk bez nastavenia sa nedá dekódovať
        self.stopy.retain(|s| s.druh != DruhStopy::Zvuk || s.zvuk.is_some());
        self.stopy.sort_by_key(|s| s.cislo != OBRAZ.into());
        if let (Some(s), Some((sirka, vyska))) = (self.stopy.first_mut(), rozmer)
            && s.cislo == OBRAZ.into()
            && s.video.is_none()
        {
            s.video = Some(ParametreVidea {
                sirka: sirka as u32,
                vyska: vyska as u32,
                ..ParametreVidea::default()
            });
        }
        if self.stopy.is_empty() {
            return Err(Chyba::PoskodeneData("FLV: súbor nemá obraz ani zvuk".into()));
        }
        self.prvy_pts = prvy.unwrap_or(0);
        Ok(trvanie)
    }

    fn vrat_na(&mut self, p: u64) {
        self.p = p;
        self.prerusenie = [true; 2];
    }

    /// Ďalšia celá značka: hlavička, obsah, poloha. Na poškodenom mieste nájde najbližšiu ďalšiu.
    fn znacka(&mut self) -> Vysledok<Option<(Znacka, Vec<u8>, u64)>> {
        loop {
            let p = self.p;
            let hlavicka = Znacka::z_hlavicky(self.c.bajty(p, 11)?);
            let zmesti =
                |z: &Znacka| p + z.celkom() <= self.c.dlzka() && u64::from(z.dlzka) <= self.limity.paket;
            let Some(z) = hlavicka.filter(zmesti) else {
                match self.najblizsia(p + 1)? {
                    Some(q) => {
                        self.vrat_na(q);
                        continue;
                    }
                    None => return Ok(None),
                }
            };
            let d = self.c.presne(p + 11, z.dlzka as usize)?.to_vec();
            self.p = p + z.celkom() + 4;
            return Ok(Some((z, d, p)));
        }
    }

    /// Začiatok značky od `p`: hlavička a na jej konci tá istá dĺžka.
    fn najblizsia(&mut self, mut p: u64) -> Vysledok<Option<u64>> {
        let hranica = p.saturating_add(HLADANIE).min(self.c.dlzka());
        while p + 15 < hranica {
            let okno = self.c.bajty(p, 64 << 10)?.to_vec();
            for i in 0..okno.len().saturating_sub(10) {
                let Some(z) = Znacka::z_hlavicky(&okno[i..]) else { continue };
                let q = p + i as u64;
                let koniec = self.c.bajty(q + z.celkom(), 4)?;
                if koniec == (z.celkom() as u32).to_be_bytes() {
                    return Ok(Some(q));
                }
            }
            p += okno.len().saturating_sub(10).max(1) as u64;
        }
        Ok(None)
    }

    /// Čas poslednej značky so zvukom alebo obrazom.
    fn posledny_cas(&mut self) -> Vysledok<Option<i64>> {
        let mut koniec = self.c.dlzka();
        for _ in 0..64 {
            if koniec < self.zaciatok + 15 {
                break;
            }
            let n = self.c.presne(koniec - 4, 4)?;
            let n = u64::from(u32::from_be_bytes([n[0], n[1], n[2], n[3]]));
            let Some(p) = koniec.checked_sub(n + 4).filter(|p| *p >= self.zaciatok) else { break };
            match Znacka::z_hlavicky(self.c.bajty(p, 11)?) {
                Some(z) if z.celkom() == n && z.druh != UDAJE => return Ok(Some(z.cas)),
                Some(z) if z.celkom() == n => koniec = p,
                _ => break,
            }
        }
        // useknutý súbor: prejdú sa jeho posledné značky
        self.p = self.c.dlzka().saturating_sub(SKUSKA).max(self.zaciatok);
        let mut cas = None;
        while let Some((z, ..)) = self.znacka()? {
            if z.druh != UDAJE {
                cas = Some(z.cas);
            }
        }
        Ok(cas)
    }
}

fn obsah(druh: u8, d: &[u8]) -> Option<Obsah<'_>> {
    if druh == OBRAZ { obraz(d) } else { zvuk(d) }
}

/// Vie sa o stope všetko potrebné?
fn pripravena(s: &Stopa) -> bool {
    let bez_nastavenia = matches!(s.kodek, Kodek::Neznamy(_) | Kodek::Vp8 | Kodek::Vp9);
    s.zvuk.is_some()
        || s.video.is_some()
        || bez_nastavenia
        || (s.druh == DruhStopy::Video && !s.konfiguracia.is_empty())
}

fn parametre_zvuku(s: &Stopa, prvy: u8, o: &Obsah) -> Option<ParametreZvuku> {
    let podla_znacky = podla_znacky(prvy);
    match &s.kodek {
        Kodek::MpegAudio { .. } | Kodek::Ac3 | Kodek::Eac3 => {
            let h = crate::ramce::hlavicka(&s.kodek, o.data)?;
            let rozlozenie = h.rozlozenie.or(RozlozenieKanalov::predvolene(h.kanalov))?;
            Some(ParametreZvuku { frekvencia: h.frekvencia, kanalov: h.kanalov, rozlozenie, bitov: None })
        }
        Kodek::Pcm(p) => Some(ParametreZvuku { bitov: Some(p.bitov), ..podla_znacky }),
        Kodek::Neznamy(_) => Some(podla_znacky),
        // ostatné majú parametre v nastavení, prečíta ich dekodér
        _ if s.konfiguracia.is_empty() => None,
        _ => {
            let mut s = s.clone();
            s.zvuk = Some(podla_znacky);
            crate::zvuk::dekoder_zvuku(&s).ok().map(|d| *d.parametre())
        }
    }
}

/// Hlavná stopa je obraz, ak ho súbor má. Čas je čas značky (dekódovania).
impl<Z: ZdrojBajtov> Hladatelne for Flv<Z> {
    fn dlzka_suboru(&self) -> u64 {
        self.c.dlzka()
    }

    fn cas_od(&mut self, od: u64, po: u64) -> Vysledok<Option<i64>> {
        Ok(self.kluce_alebo_casy(od, po, false)?.first().map(|k| k.1))
    }

    fn kluce(&mut self, od: u64, po: u64) -> Vysledok<Vec<(u64, i64)>> {
        self.kluce_alebo_casy(od, po, true)
    }
}

impl<Z: ZdrojBajtov> Flv<Z> {
    /// Kľúčové pakety hlavnej stopy v [od, po), alebo len jej prvý paket.
    fn kluce_alebo_casy(&mut self, od: u64, po: u64, kluce: bool) -> Vysledok<Vec<(u64, i64)>> {
        let mut von = Vec::new();
        self.p = self.zaciatok;
        if od > self.zaciatok {
            let Some(p) = self.najblizsia(od)? else { return Ok(von) };
            self.p = p;
        }
        let hlavna = self.stopy[0].cislo;
        while self.p < po
            && let Some((z, d, p)) = self.znacka()?
        {
            if u64::from(z.druh) == hlavna
                && let Some(o) = obsah(z.druh, &d).filter(|o| !o.nastavenie && (o.klucovy || !kluce))
            {
                von.push((p, z.cas + o.posun));
                if !kluce {
                    break;
                }
            }
        }
        Ok(von)
    }
}

impl<Z: ZdrojBajtov> Kontajner for Flv<Z> {
    fn format(&self) -> FormatKontajnera {
        FormatKontajnera::Flv
    }

    fn stopy(&self) -> &[Stopa] {
        &self.stopy
    }

    fn trvanie_ns(&self) -> Option<i64> {
        self.trvanie_ns
    }

    fn zaciatok_ns(&self) -> Option<i64> {
        na_ns(self.prvy_pts, self.stopy[0].zakladna)
    }

    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        while let Some((z, d, pozicia)) = self.znacka()? {
            let Some(stopa) = self.stopy.iter().position(|s| s.cislo == z.druh.into()) else { continue };
            let Some(o) = obsah(z.druh, &d).filter(|o| !o.nastavenie && !o.data.is_empty()) else { continue };
            return Ok(Some(Paket {
                stopa,
                data: o.data.to_vec(),
                pts: Some(z.cas + o.posun),
                dts: Some(z.cas),
                klucovy: o.klucovy,
                prerusenie: std::mem::take(&mut self.prerusenie[stopa]),
                pozicia,
                ..Paket::default()
            }));
        }
        Ok(None)
    }

    fn posun(&mut self, ciel_ns: i64, _sposob: Posun) -> Vysledok<i64> {
        let zakladna = self.stopy[0].zakladna;
        let davka = self.c.davka();
        self.c.nastav_davku(256 << 10);
        let najdeny = kluc_pred(self, z_ns(ciel_ns, zakladna).unwrap_or(0));
        self.c.nastav_davku(davka);
        let (poloha, cas) = najdeny?.unwrap_or((self.zaciatok, self.prvy_pts));
        self.vrat_na(poloha);
        Ok(na_ns(cas, zakladna).unwrap_or(0))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::zdroj::PametovyZdroj;

    fn znacka(druh: u8, cas: i32, d: &[u8]) -> Vec<u8> {
        let (n, t) = ((d.len() as u32).to_be_bytes(), cas.to_be_bytes());
        let mut v = vec![druh, n[1], n[2], n[3], t[1], t[2], t[3], t[0], 0, 0, 0];
        v.extend(d);
        v.extend((v.len() as u32).to_be_bytes());
        v
    }

    fn hlavicka() -> Vec<u8> {
        b"FLV\x01\x05\0\0\0\x09\0\0\0\0".to_vec()
    }

    /// H.264 a AAC, 25 obrazov za sekundu, kľúčový každý desiaty, obraz sa zobrazí o 80 ms neskôr.
    fn subor(obrazov: i32, bajtov: usize) -> Vec<u8> {
        let mut v = hlavicka();
        let trvanie = 12.5f64.to_be_bytes();
        v.extend(znacka(
            UDAJE,
            0,
            &[&b"\x02\0\x0AonMetaData\x08\0\0\0\x01\0\x08duration\0"[..], &trvanie].concat(),
        ));
        v.extend(znacka(OBRAZ, 0, &[0x17, 0, 0, 0, 0, 1, 2, 3]));
        v.extend(znacka(ZVUK, 0, &[0xAF, 0, 0x11, 0x90]));
        for i in 0..obrazov {
            let telo =
                [&[if i % 10 == 0 { 0x17 } else { 0x27 }, 1, 0, 0, 80][..], &vec![i as u8; bajtov]].concat();
            v.extend(znacka(OBRAZ, i * 40, &telo));
            v.extend(znacka(ZVUK, i * 40, &[0xAF, 1, 9, i as u8]));
        }
        v
    }

    fn otvor(d: Vec<u8>) -> Vysledok<Flv<PametovyZdroj>> {
        Flv::otvor(PametovyZdroj::novy(d), Limity::default())
    }

    fn vsetky(s: &mut Flv<PametovyZdroj>) -> Vec<Paket> {
        std::iter::from_fn(|| s.dalsi_paket().unwrap()).collect()
    }

    #[test]
    fn stopy_pakety_a_trvanie() {
        let mut s = otvor(subor(20, 50)).unwrap();
        let stopy: Vec<_> = s.stopy().iter().map(|s| (s.kodek.clone(), s.konfiguracia.clone())).collect();
        assert_eq!(stopy, [(Kodek::H264, vec![1, 2, 3]), (Kodek::Aac, vec![0x11, 0x90])]);
        let z = s.stopy()[1].zvuk.unwrap();
        assert_eq!((z.frekvencia, z.kanalov), (48_000, 2));
        assert_eq!((s.trvanie_ns(), s.zaciatok_ns()), (Some(760_000_000), Some(0)));
        let p = vsetky(&mut s);
        assert_eq!(p.len(), 40);
        assert_eq!((p[2].pts, p[2].dts, p[2].klucovy, p[2].data.len()), (Some(120), Some(40), false, 50));
        assert!(p[0].klucovy && p[0].prerusenie && p[1].prerusenie && !p[2].prerusenie);
        assert_eq!((p[3].stopa, p[3].pts, &p[3].data[..]), (1, Some(40), &[9, 1][..]));
        // useknutý súbor: trvanie podľa poslednej celej značky
        let d = subor(20, 50);
        assert_eq!(otvor(d[..d.len() - 30].to_vec()).unwrap().trvanie_ns(), Some(720_000_000));
    }

    #[test]
    fn rozsirene_a_stare_kodeky() {
        let hevc = [&[0x90][..], b"hvc1", &[5, 6]].concat();
        let ocak =
            |nastavenie, klucovy, posun, data| Obsah { kodek: Kodek::Hevc, nastavenie, klucovy, posun, data };
        assert_eq!(obraz(&hevc), Some(ocak(true, true, 0, &[5, 6])));
        let hevc = [&[0xA1][..], b"hvc1", &[0xFF, 0xFF, 0xFE, 7]].concat();
        assert_eq!(obraz(&hevc), Some(ocak(false, false, -2, &[7])));
        let hevc = [&[0xA3][..], b"hvc1", &[7, 8, 9]].concat();
        assert_eq!(obraz(&hevc), Some(ocak(false, false, 0, &[7, 8, 9])));
        let opus = [&[0x91][..], b"Opus", &[1]].concat();
        assert_eq!(zvuk(&opus).map(|o| (o.kodek, o.data)), Some((Kodek::Opus, &[1][..])));
        assert_eq!(obraz(&[0x24, 0, 9]).unwrap().kodek.meno(), "neznámy (VP6)");
        assert_eq!(obraz(&[0x57, 1, 0, 0, 0, 0]), None);
        assert_eq!(podla_znacky(0x2F).frekvencia, 44_100);
    }

    #[test]
    fn posun_a_poskodene_miesto() {
        // 9 MB, 60 s; uprostred je kus prepísaný a čítanie sa zachytí na ďalšej značke
        let mut d = subor(1500, 6000);
        let mut s = otvor(d.clone()).unwrap();
        for (ciel, kluc) in [(30_000, 29_680), (30_080, 30_080), (100, 80), (0, 80), (99_000, 59_680)] {
            assert_eq!(s.posun(ciel * 1_000_000, Posun::Presny).unwrap(), kluc * 1_000_000, "{ciel}");
            let p = s.dalsi_paket().unwrap().unwrap();
            assert_eq!((p.pts, p.klucovy, p.prerusenie), (Some(kluc), true, true));
        }
        let kde = d.len() / 2;
        d[kde..kde + 20_000].fill(9);
        let p = vsetky(&mut otvor(d).unwrap());
        assert!((2990..3000).contains(&p.len()), "{}", p.len());
        assert_eq!(p.iter().filter(|p| p.prerusenie).count(), 4);
    }

    #[test]
    fn poskodene_subory() {
        let dobry = subor(8, 20);
        let (pokusov, mut n) = crate::fuzzer::pokusy(5_000, 4, 6);
        for _ in 0..pokusov {
            let mut d = dobry.clone();
            for _ in 0..1 + n.dalsie() % 6 {
                let kde = 13 + n.dalsie() as usize % (d.len() - 13);
                d[kde] = n.dalsie() as u8;
            }
            d.truncate(13 + n.dalsie() as usize % d.len());
            let Ok(mut s) = otvor(d) else { continue };
            s.posun((n.dalsie() % 400_000_000) as i64, Posun::Presny).unwrap();
            // každá značka dá najviac jeden paket; poškodené nastavenie sa smie tváriť ako obraz
            assert!(vsetky(&mut s).windows(2).all(|p| p[0].pozicia < p[1].pozicia));
        }
    }
}

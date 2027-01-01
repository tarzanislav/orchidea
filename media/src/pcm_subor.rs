//! **WAV a AIFF** – súbory s nekomprimovaným zvukom (`.wav`, `.aif`, `.aiff`, `.aifc`).
//!
//! - **WAV** (RIFF, IBM a Microsoft 1991 a doplnok 1994): bloky `fmt ` a `data`, aj WAVE_FORMAT_EXTENSIBLE s polohami
//!   reproduktorov. Nad 4 GB RF64 alebo BW64 (EBU Tech 3306, ITU-R BS.2088): skutočné dĺžky nesie blok `ds64`.
//! - **AIFF a AIFF-C** (Apple 1989 a 1991): bloky `COMM` a `SSND`, čísla v poradí od najvyššieho bajtu.
//! - Celé čísla do 32 bitov, plávajúca čiarka a telefónne G.711. Iné kodeky vo WAV (ADPCM, MP3) hlásia chybu.
//! - Neznáma dĺžka zvuku (nedokončená nahrávka) platí po koniec súboru. Posun je presný na vzorku.

use crate::cas::{na_ns, z_ns, zakladna_z_frekvencie};
use crate::kontajner::{FormatKontajnera, Kontajner, Posun};
use crate::limity::Limity;
use crate::paket::Paket;
use crate::stopa::{CisloPcm, Kodek, ParametreZvuku, PopisPcm, PoradieBajtov, Stopa};
use crate::zdroj::{Citac, ZdrojBajtov};
use crate::znacky::{self, Znacky};
use crate::zvuk::RozlozenieKanalov;
use orchidea_jadro::{Chyba, Vysledok};

/// Najviac blokov, ktoré sa prejdú pri otvorení.
const NAJVIAC_BLOKOV: usize = 4096;
const NAJVIAC_ZNACIEK: u64 = 16 << 20;
/// Paketov za sekundu.
const PAKETOV: u32 = 25;

/// Čítačka súboru WAV alebo AIFF.
#[derive(Debug)]
pub struct SuborPcm<Z> {
    c: Citac<Z>,
    format: FormatKontajnera,
    stopy: Vec<Stopa>,
    znacky: Znacky,
    /// poloha prvej vzorky, bajtov v rámci všetkých kanálov, počet rámcov
    zaciatok: u64,
    ramec: u64,
    ramcov: u64,
    dalsi: u64,
    prerusenie: bool,
}

/// Popis zvuku z bloku `fmt ` alebo `COMM`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Opis {
    pub pcm: PopisPcm,
    pub frekvencia: u32,
    pub kanalov: u8,
    maska: u32,
}

fn chyba(s: &str) -> Chyba {
    Chyba::PoskodeneData(format!("WAV/AIFF: {s}"))
}

/// Súbor podľa prvých 12 bajtov.
pub fn rozpoznaj(d: &[u8]) -> Option<FormatKontajnera> {
    match (d.get(..4)?, d.get(8..12)?) {
        (b"RIFF" | b"RF64" | b"BW64", b"WAVE") => Some(FormatKontajnera::Wav),
        (b"FORM", b"AIFF" | b"AIFC") => Some(FormatKontajnera::Aiff),
        _ => None,
    }
}

fn pole<const N: usize>(d: &[u8], i: usize) -> Option<[u8; N]> {
    d.get(i..i + N)?.try_into().ok()
}

pub(crate) fn opis_wav(d: &[u8]) -> Option<Opis> {
    let u16_ = |i| pole(d, i).map(u16::from_le_bytes);
    let u32_ = |i| pole(d, i).map(u32::from_le_bytes);
    let (mut druh, kanalov, frekvencia) = (u16_(0)?, u16_(2)?, u32_(4)?);
    let (ramec, siroke) = (u16_(12)?, u16_(14)?);
    let (mut platnych, mut maska) = (siroke, 0);
    if druh == 0xFFFE {
        // rozšírený popis: platné bity, polohy kanálov a druh v prvých dvoch bajtoch GUID
        platnych = u16_(18)?;
        maska = u32_(20)?;
        druh = u16_(24)?;
    }
    let bajtov = u8::try_from(ramec / kanalov.max(1)).ok()?;
    let platnych = if (1..=siroke).contains(&platnych) { platnych } else { siroke };
    let bitov = u8::try_from(platnych).ok()?;
    let (bitov, cislo) = match druh {
        1 if bajtov == 1 => (bitov, CisloPcm::BezZnamienka),
        1 => (bitov, CisloPcm::SoZnamienkom),
        3 => (u8::try_from(siroke).ok()?, CisloPcm::Plavajuce),
        6 => (16, CisloPcm::ZakonA),
        7 => (16, CisloPcm::ZakonMi),
        _ => return None,
    };
    let pcm = PopisPcm { bitov, bajtov, poradie: PoradieBajtov::MaloKoncove, cislo };
    Some(Opis { pcm, frekvencia, kanalov: u8::try_from(kanalov).ok()?, maska })
}

/// Frekvencia ako 80-bitové číslo: znamienko a exponent, potom 64 bitov mantisy.
fn frekvencia80(d: [u8; 10]) -> Option<u32> {
    let e = i32::from(u16::from_be_bytes([d[0], d[1]])) - 16_383;
    let mantisa = u64::from_be_bytes(pole(&d, 2)?);
    // zaokrúhlené na celé hertze
    (0..31).contains(&e).then(|| (((mantisa >> (62 - e)) + 1) >> 1) as u32)
}

fn opis_aiff(d: &[u8], aifc: bool) -> Option<Opis> {
    let kanalov = u8::try_from(u16::from_be_bytes(pole(d, 0)?)).ok()?;
    let bitov = u8::try_from(u16::from_be_bytes(pole(d, 6)?)).ok()?;
    let frekvencia = frekvencia80(pole(d, 8)?)?;
    let druh: [u8; 4] = if aifc { pole(d, 18)? } else { *b"NONE" };
    use CisloPcm::*;
    use PoradieBajtov::*;
    let (bitov, bajtov, poradie, cislo) = match &druh {
        b"NONE" | b"twos" => (bitov, bitov.div_ceil(8), VelkoKoncove, SoZnamienkom),
        b"sowt" => (bitov, bitov.div_ceil(8), MaloKoncove, SoZnamienkom),
        b"raw " => (8, 1, VelkoKoncove, BezZnamienka),
        b"in24" => (24, 3, VelkoKoncove, SoZnamienkom),
        b"in32" => (32, 4, VelkoKoncove, SoZnamienkom),
        b"42ni" => (24, 3, MaloKoncove, SoZnamienkom),
        b"23ni" => (32, 4, MaloKoncove, SoZnamienkom),
        b"fl32" | b"FL32" => (32, 4, VelkoKoncove, Plavajuce),
        b"fl64" | b"FL64" => (64, 8, VelkoKoncove, Plavajuce),
        b"alaw" | b"ALAW" => (16, 1, VelkoKoncove, ZakonA),
        b"ulaw" | b"ULAW" => (16, 1, VelkoKoncove, ZakonMi),
        _ => return None,
    };
    Some(Opis { pcm: PopisPcm { bitov, bajtov, poradie, cislo }, frekvencia, kanalov, maska: 0 })
}

/// Blok s textom na meno značky (zoznam INFO vo WAV, textové bloky AIFF).
pub(crate) fn meno_znacky(id: [u8; 4]) -> Option<&'static str> {
    Some(match &id {
        b"INAM" | b"NAME" => "TITLE",
        b"IART" | b"AUTH" => "ARTIST",
        b"IPRD" => "ALBUM",
        b"ICRD" => "DATE",
        b"IGNR" => "GENRE",
        b"IPRT" | b"ITRK" => "TRACKNUMBER",
        b"ICMT" | b"ANNO" => "COMMENT",
        b"ICOP" | b"(c) " => "COPYRIGHT",
        b"ISFT" => "ENCODER",
        _ => return None,
    })
}

impl<Z: ZdrojBajtov> SuborPcm<Z> {
    pub fn otvor(zdroj: Z, limity: Limity) -> Vysledok<SuborPcm<Z>> {
        let mut c = Citac::novy(zdroj, Citac::<Z>::PREDVOLENA_DAVKA);
        let hlava = c.bajty(0, 12)?.to_vec();
        let format = rozpoznaj(&hlava).ok_or_else(|| chyba("neznámy začiatok súboru"))?;
        let wav = format == FormatKontajnera::Wav;
        let koniec = c.dlzka();
        let (mut opis, mut zvuk, mut dlzka64, mut znacky) = (None, None, None, Znacky::nove());
        let mut p = 12;
        for _ in 0..NAJVIAC_BLOKOV {
            let h = c.bajty(p, 8)?;
            let (Some(id), Some(n)) = (pole::<4>(h, 0), pole(h, 4)) else { break };
            let n = u64::from(if wav { u32::from_le_bytes(n) } else { u32::from_be_bytes(n) });
            let telo = p + 8;
            // blok má párnu dĺžku; keď je zvuk dlhší než súbor, ďalej už nič nie je
            let mut dalej = telo + n + n % 2;
            let kratky = |c: &mut Citac<Z>| c.bajty(telo, n.min(64) as usize).map(<[u8]>::to_vec);
            match &id {
                b"fmt " if wav => opis = Some(opis_wav(&kratky(&mut c)?)),
                b"COMM" if !wav => opis = Some(opis_aiff(&kratky(&mut c)?, &hlava[8..12] == b"AIFC")),
                b"ds64" if wav => dlzka64 = pole(&kratky(&mut c)?, 8).map(u64::from_le_bytes),
                b"data" if wav && zvuk.is_none() => {
                    let dlzka = match dlzka64 {
                        Some(d) if n == u32::MAX.into() => d,
                        _ if n == 0 || n == u32::MAX.into() => koniec,
                        _ => n,
                    };
                    dalej = telo.saturating_add(dlzka).saturating_add(dlzka % 2);
                    zvuk = Some((telo, dlzka));
                }
                b"SSND" if !wav && zvuk.is_none() => {
                    // posun prvej vzorky a veľkosť zarovnania pred zvukom
                    let posun = pole(&kratky(&mut c)?, 0).map_or(0, u32::from_be_bytes);
                    zvuk = Some((telo + 8 + u64::from(posun), n.saturating_sub(8 + u64::from(posun))));
                }
                _ if n <= NAJVIAC_ZNACIEK.min(limity.paket) => {
                    let zoznam = &id == b"LIST";
                    if zoznam || [*b"id3 ", *b"ID3 "].contains(&id) || meno_znacky(id).is_some() {
                        let d = c.bajty(telo, n as usize)?.to_vec();
                        znacky.dopln(z_bloku(id, &d));
                    }
                }
                _ => {}
            }
            if dalej >= koniec {
                break;
            }
            p = dalej;
        }
        let opis = opis.ok_or_else(|| chyba("chýba popis zvuku"))?;
        let opis = opis.ok_or_else(|| Chyba::MimoRozsahu("WAV/AIFF: nepodporený kodek".into()))?;
        let (zaciatok, dlzka) = zvuk.ok_or_else(|| chyba("chýba zvuk"))?;
        let dlzka = dlzka.min(koniec.saturating_sub(zaciatok));
        let ramec = u64::from(opis.kanalov) * u64::from(opis.pcm.bajtov);
        let stopa = zvukova_stopa(&opis)?;
        let ramcov = dlzka / ramec.max(1);
        Ok(SuborPcm {
            c,
            format,
            stopy: vec![stopa],
            znacky,
            zaciatok,
            ramec,
            ramcov,
            dalsi: 0,
            prerusenie: true,
        })
    }
}

pub(crate) fn zvukova_stopa(o: &Opis) -> Vysledok<Stopa> {
    let zakladna = zakladna_z_frekvencie(o.frekvencia.into()).ok_or_else(|| chyba("frekvencia"))?;
    let rozlozenie = Some(RozlozenieKanalov(o.maska))
        .filter(|r| r.kanalov() == u32::from(o.kanalov))
        .or_else(|| RozlozenieKanalov::predvolene(o.kanalov))
        .ok_or_else(|| Chyba::MimoRozsahu(format!("WAV/AIFF: {} kanálov", o.kanalov)))?;
    let mut s = Stopa::nova(1, Kodek::Pcm(o.pcm), zakladna);
    let zvuk =
        ParametreZvuku { frekvencia: o.frekvencia, kanalov: o.kanalov, rozlozenie, bitov: Some(o.pcm.bitov) };
    // nezmyselnú hĺbku odmietne už otvorenie, nie až prvý paket
    crate::pcm::PcmDekoder::novy(o.pcm, zvuk)?;
    s.zvuk = Some(zvuk);
    s.predvolena = true;
    Ok(s)
}

/// Značky z jedného bloku: zoznam INFO, ID3v2 alebo text.
fn z_bloku(id: [u8; 4], d: &[u8]) -> Znacky {
    let mut z = Znacky::nove();
    match (&id, d) {
        (b"id3 " | b"ID3 ", _) => return znacky::id3v2(d).map(|z| z.0).unwrap_or_default(),
        (b"LIST", [b'I', b'N', b'F', b'O', zvysok @ ..]) => {
            let mut d = zvysok;
            while let (Some(id), Some(n)) = (pole::<4>(d, 0), pole(d, 4)) {
                let n = u32::from_le_bytes(n) as usize;
                let Some(text) = d.get(8..8 + n) else { break };
                if let Some(meno) = meno_znacky(id) {
                    z.pridaj(meno, &znacky::text(text));
                }
                d = d.get(8 + n + n % 2..).unwrap_or_default();
            }
        }
        _ => {
            if let Some(meno) = meno_znacky(id) {
                z.pridaj(meno, &znacky::text(d));
            }
        }
    }
    z
}

impl<Z: ZdrojBajtov> Kontajner for SuborPcm<Z> {
    fn format(&self) -> FormatKontajnera {
        self.format
    }

    fn stopy(&self) -> &[Stopa] {
        &self.stopy
    }

    fn trvanie_ns(&self) -> Option<i64> {
        na_ns(self.ramcov as i64, self.stopy[0].zakladna)
    }

    fn znacky(&self) -> Option<&Znacky> {
        (!self.znacky.je_prazdne()).then_some(&self.znacky)
    }

    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        let frekvencia = self.stopy[0].zvuk.map_or(48_000, |z| z.frekvencia);
        let n = u64::from(frekvencia.div_ceil(PAKETOV)).min(self.ramcov - self.dalsi);
        if n == 0 {
            return Ok(None);
        }
        let pozicia = self.zaciatok + self.dalsi * self.ramec;
        let data = self.c.presne(pozicia, (n * self.ramec) as usize)?.to_vec();
        let pts = self.dalsi as i64;
        self.dalsi += n;
        Ok(Some(Paket {
            data,
            pts: Some(pts),
            dts: Some(pts),
            trvanie: Some(n as i64),
            klucovy: true,
            prerusenie: std::mem::take(&mut self.prerusenie),
            pozicia,
            ..Paket::default()
        }))
    }

    fn posun(&mut self, ciel_ns: i64, _sposob: Posun) -> Vysledok<i64> {
        let zakladna = self.stopy[0].zakladna;
        let ciel = z_ns(ciel_ns.max(0), zakladna).unwrap_or(0) as u64;
        self.dalsi = ciel.min(self.ramcov);
        self.prerusenie = true;
        Ok(na_ns(self.dalsi as i64, zakladna).unwrap_or(0))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::zdroj::PametovyZdroj;

    fn blok(id: &[u8; 4], d: &[u8], wav: bool) -> Vec<u8> {
        let n = d.len() as u32;
        let mut v = id.to_vec();
        v.extend(if wav { n.to_le_bytes() } else { n.to_be_bytes() });
        v.extend(d);
        v.resize(v.len() + d.len() % 2, 0);
        v
    }

    fn fmt(druh: u16, kanalov: u16, frekvencia: u32, bajtov: u16, bitov: u16) -> Vec<u8> {
        let mut v = [druh, kanalov].map(u16::to_le_bytes).concat();
        v.extend(frekvencia.to_le_bytes());
        v.extend((frekvencia * u32::from(kanalov * bajtov)).to_le_bytes());
        v.extend([kanalov * bajtov, bitov].map(u16::to_le_bytes).concat());
        v
    }

    fn wav(bloky: &[Vec<u8>]) -> Vec<u8> {
        blok(b"RIFF", &[b"WAVE".to_vec(), bloky.concat()].concat(), true)
    }

    fn otvor(d: Vec<u8>) -> Vysledok<SuborPcm<PametovyZdroj>> {
        SuborPcm::otvor(PametovyZdroj::novy(d), Limity::default())
    }

    #[test]
    fn wav_pakety_posun_a_znacky() {
        let zvuk: Vec<u8> = (0..4 * 3001).map(|i| i as u8).collect();
        let info =
            [b"INFO".to_vec(), blok(b"INAM", "Skúška\0".as_bytes(), true), blok(b"IART", b"Kto", true)];
        let d = wav(&[
            blok(b"fmt ", &fmt(1, 2, 8000, 2, 16), true),
            blok(b"fact", &[0; 5], true),
            blok(b"data", &zvuk, true),
            blok(b"LIST", &info.concat(), true),
        ]);
        let mut s = otvor(d).unwrap();
        assert_eq!((s.format(), s.trvanie_ns()), (FormatKontajnera::Wav, Some(375_125_000)));
        let z = s.znacky().unwrap();
        assert_eq!((z.hodnota("TITLE"), z.hodnota("ARTIST")), (Some("Skúška"), Some("Kto")));
        let p: Vec<_> = std::iter::from_fn(|| s.dalsi_paket().unwrap()).collect();
        assert_eq!(p.iter().flat_map(|p| p.data.clone()).collect::<Vec<_>>(), zvuk);
        assert_eq!((p.len(), p[1].pts, p[0].prerusenie, p[1].prerusenie), (10, Some(320), true, false));
        assert_eq!(s.posun(100_060_000, Posun::Presny).unwrap(), 100_000_000);
        let q = s.dalsi_paket().unwrap().unwrap();
        assert_eq!((q.pts, q.prerusenie, &q.data[..4]), (Some(800), true, &zvuk[3200..3204]));
        s.posun(i64::MAX, Posun::Presny).unwrap();
        assert!(s.dalsi_paket().unwrap().is_none());
    }

    #[test]
    fn wav_rozsireny_velky_a_nedokonceny() {
        // 24 bitov platných v 32, šesť kanálov so zadnými reproduktormi
        let mut f = fmt(0xFFFE, 6, 48_000, 4, 32);
        f.extend([22, 0, 24, 0, 0x3F, 0, 0, 0, 1, 0]);
        f.extend([0; 14]);
        let mut d = wav(&[blok(b"fmt ", &f, true), blok(b"data", &[7; 48], true)]);
        let s = otvor(d.clone()).unwrap();
        let z = s.stopy()[0].zvuk.unwrap();
        assert_eq!((z.rozlozenie, z.bitov, s.ramcov), (RozlozenieKanalov::S5_1_ZADNE, Some(24), 2));
        // nedokončená nahrávka: dĺžka 0 alebo samé jednotky platí po koniec
        let kde = d.len() - 48 - 4;
        for n in [0, u32::MAX, 5_000] {
            d[kde..kde + 4].copy_from_slice(&n.to_le_bytes());
            assert_eq!(otvor(d.clone()).unwrap().ramcov, 2, "{n}");
        }
        // RF64: dĺžka v ds64, za zvukom ešte značky
        let ds64 = [0u64, 48, 2].map(u64::to_le_bytes).concat();
        let mut d = [&b"RF64\xFF\xFF\xFF\xFFWAVE"[..], &blok(b"ds64", &ds64, true)].concat();
        d.extend(blok(b"fmt ", &f, true));
        d.extend(b"data\xFF\xFF\xFF\xFF");
        d.extend([7; 48]);
        d.extend(blok(b"LIST", &[&b"INFO"[..], &blok(b"INAM", b"X", true)].concat(), true));
        let s = otvor(d).unwrap();
        assert_eq!((s.ramcov, s.znacky().unwrap().hodnota("TITLE")), (2, Some("X")));
    }

    #[test]
    fn aiff() {
        // 44 100 Hz ako 80-bitové číslo
        let mut comm = [0, 1, 0, 0, 0, 3, 0, 16, 0x40, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0].to_vec();
        let zvuk = [&[0; 8][..], &[1, 2, 3, 4, 5, 6]].concat();
        let subor = |druh: &[u8; 4], comm: &[u8]| {
            let telo = [druh.to_vec(), blok(b"NAME", b"Meno", false), blok(b"SSND", &zvuk, false)];
            blok(b"FORM", &[telo.concat(), blok(b"COMM", comm, false)].concat(), false)
        };
        let mut s = otvor(subor(b"AIFF", &comm)).unwrap();
        assert_eq!((s.format(), s.ramcov), (FormatKontajnera::Aiff, 3));
        assert_eq!(s.stopy()[0].zvuk.unwrap().frekvencia, 44_100);
        assert_eq!(s.znacky().unwrap().hodnota("TITLE"), Some("Meno"));
        assert_eq!(s.dalsi_paket().unwrap().unwrap().data, [1, 2, 3, 4, 5, 6]);
        comm.extend(b"sowt\0\0");
        let Kodek::Pcm(p) = otvor(subor(b"AIFC", &comm)).unwrap().stopy()[0].kodek.clone() else { panic!() };
        assert_eq!(p.poradie, PoradieBajtov::MaloKoncove);
        comm[18..22].copy_from_slice(b"ima4");
        assert!(matches!(otvor(subor(b"AIFC", &comm)), Err(Chyba::MimoRozsahu(_))));
        assert_eq!(frekvencia80([0x40, 0x0D, 0xAD, 0xDD, 0x17, 0x45, 0xD1, 0x74, 0x5D, 0x17]), Some(22_255));
    }

    #[test]
    fn poskodene_subory() {
        let (pokusov, mut n) = crate::fuzzer::pokusy(20_000, 2, 4);
        let dobry = wav(&[
            blok(b"fmt ", &fmt(1, 2, 8000, 2, 16), true),
            blok(b"LIST", &[&b"INFO"[..], &blok(b"INAM", b"abc", true)].concat(), true),
            blok(b"data", &[1; 400], true),
        ]);
        for _ in 0..pokusov {
            let mut d = dobry.clone();
            for _ in 0..1 + n.dalsie() % 3 {
                let i = 12 + n.dalsie() as usize % 60;
                d[i] = n.dalsie() as u8;
            }
            d.truncate(12 + n.dalsie() as usize % d.len());
            let Ok(mut s) = otvor(d) else { continue };
            while s.dalsi_paket().unwrap().is_some() {}
        }
    }
}

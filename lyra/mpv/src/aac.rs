//! **Zvuk AAC (dočasne cez FFmpeg z obrazu)** – rozhodnutie vlastníka 2. 12. 2026: AAC dočasne cez FFmpeg
//! z obrazu Debianu, len v hybride; vlastný dekodér neskôr. Za vnútorným rozhraním [`DekoderPaketov`]:
//! [`PrevodAac`] je kontajner nad kontajnerom, ktorý pakety stopy AAC zmení na pakety PCM (f32, prekladané) –
//! jadro prehrávania LÝRA (R5d) ich potom spracuje ako každý iný zvuk (hodiny, posun, orezanie, prevod pre HDMI).
//! Keď bude vlastný dekodér AAC v `orchidea-media`, tento modul odpadne.

use crate::abi::ffmpeg::{DekoderAac, Vzorky};
use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::kontajner::{FormatKontajnera, Kontajner, Posun};
use orchidea_media::paket::Paket;
use orchidea_media::stopa::{CisloPcm, DruhStopy, Kodek, ParametreZvuku, PopisPcm, PoradieBajtov, Stopa};
use orchidea_media::zvuk::RozlozenieKanalov;
use std::collections::VecDeque;

/// Vonkajší dekodér paketov zvuku (výstup: frekvencia, kanály, prekladané f32).
pub trait DekoderPaketov: std::fmt::Debug {
    fn popis(&self) -> String;
    fn dekoduj(&mut self, data: &[u8]) -> Result<Option<Vzorky>, String>;
    fn reset(&mut self);
}

impl DekoderPaketov for DekoderAac {
    fn popis(&self) -> String {
        DekoderAac::popis(self)
    }
    fn dekoduj(&mut self, data: &[u8]) -> Result<Option<Vzorky>, String> {
        DekoderAac::dekoduj(self, data)
    }
    fn reset(&mut self) {
        DekoderAac::reset(self)
    }
}

/// Dekodér AAC z obrazu pre stopu (konfigurácia AudioSpecificConfig alebo ADTS bez nej; LATM – rámce LOAS).
pub fn dekoder_aac(stopa: &Stopa) -> Result<Box<dyn DekoderPaketov>, String> {
    if stopa.kodek == Kodek::AacLatm {
        return Ok(Box::new(DekoderAac::novy_latm()?));
    }
    Ok(Box::new(DekoderAac::novy(&stopa.konfiguracia)?))
}

/// Popis PCM, na ktoré sa AAC mení: 32-bitová plávajúca čiarka, malokoncová, prekladaná.
const PCM_F32: PopisPcm =
    PopisPcm { bitov: 32, bajtov: 4, poradie: PoradieBajtov::MaloKoncove, cislo: CisloPcm::Plavajuce };

/// Kontajner, v ktorom je stopa AAC nahradená stopou PCM f32 (dekódovanou dekodérom [`DekoderPaketov`]).
#[derive(Debug)]
pub struct PrevodAac {
    vnutri: Box<dyn Kontajner>,
    index: usize,
    dekoder: Box<dyn DekoderPaketov>,
    stopy: Vec<Stopa>,
    frekvencia: u32,
    kanalov: u8,
    fronta: VecDeque<Paket>,
    chybnych: u64,
}

/// Najviac paketov prečítaných pri otvorení, kým dekodér vydá prvý zvuk (formát výstupu).
const NAJVIAC_NA_ZACIATKU: usize = 2000;

impl PrevodAac {
    /// Obalí kontajner: stopa `index` (AAC) sa dekóduje dekodérom `dekoder`. Formát výstupu (frekvencia aj s SBR,
    /// kanály) sa zistí z prvého dekódovaného paketu – pakety prečítané dovtedy sa vrátia v pôvodnom poradí.
    pub fn novy(
        mut vnutri: Box<dyn Kontajner>,
        index: usize,
        mut dekoder: Box<dyn DekoderPaketov>,
    ) -> Vysledok<PrevodAac> {
        let mut fronta = VecDeque::new();
        let mut format = None;
        let mut chybnych = 0;
        for _ in 0..NAJVIAC_NA_ZACIATKU {
            let Some(p) = vnutri.dalsi_paket()? else { break };
            if p.stopa != index {
                fronta.push_back(p);
                continue;
            }
            match dekoder.dekoduj(&p.data) {
                Ok(Some(v)) => {
                    format = Some((v.frekvencia, v.kanalov));
                    fronta.push_back(paket_pcm(p, &v));
                    break;
                }
                Ok(None) => {}
                Err(_) => chybnych += 1,
            }
        }
        let (frekvencia, kanalov) =
            format.ok_or_else(|| Chyba::PoskodeneData("AAC: dekodér nevydal žiadny zvuk".into()))?;
        let mut stopy = vnutri.stopy().to_vec();
        let s = stopy.get_mut(index).ok_or_else(|| Chyba::Chybajuce("stopa AAC".into()))?;
        s.kodek = Kodek::Pcm(PCM_F32);
        s.druh = DruhStopy::Zvuk;
        s.konfiguracia = Vec::new();
        s.zvuk = Some(ParametreZvuku {
            frekvencia,
            kanalov,
            rozlozenie: RozlozenieKanalov::predvolene(kanalov).unwrap_or(RozlozenieKanalov::STEREO),
            bitov: None,
        });
        s.oneskorenie_kodeku_ns = 0;
        Ok(PrevodAac { vnutri, index, dekoder, stopy, frekvencia, kanalov, fronta, chybnych })
    }

    pub fn popis(&self) -> String {
        format!("{} → PCM {} Hz, {} kanálov", self.dekoder.popis(), self.frekvencia, self.kanalov)
    }

    pub fn chybnych(&self) -> u64 {
        self.chybnych
    }
}

/// Paket PCM f32 z dekódovaného paketu AAC (časy, kľúčovosť a orezanie zostávajú – orezanie v rámcoch výstupu).
fn paket_pcm(p: Paket, v: &Vzorky) -> Paket {
    let mut data = Vec::with_capacity(v.data.len() * 4);
    for x in &v.data {
        data.extend_from_slice(&x.to_le_bytes());
    }
    Paket { data, klucovy: true, ..p }
}

impl Kontajner for PrevodAac {
    fn format(&self) -> FormatKontajnera {
        self.vnutri.format()
    }

    fn stopy(&self) -> &[Stopa] {
        &self.stopy
    }

    fn trvanie_ns(&self) -> Option<i64> {
        self.vnutri.trvanie_ns()
    }

    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        if let Some(p) = self.fronta.pop_front() {
            return Ok(Some(p));
        }
        loop {
            let Some(p) = self.vnutri.dalsi_paket()? else { return Ok(None) };
            if p.stopa != self.index {
                return Ok(Some(p));
            }
            match self.dekoder.dekoduj(&p.data) {
                Ok(Some(v)) if v.frekvencia == self.frekvencia && v.kanalov == self.kanalov => {
                    return Ok(Some(paket_pcm(p, &v)));
                }
                // dekodér ešte nič nevydal, alebo iný formát uprostred prúdu (zatiaľ sa vynechá)
                Ok(_) => {}
                Err(_) => self.chybnych += 1,
            }
        }
    }

    fn caka_na_udaje(&self) -> bool {
        self.vnutri.caka_na_udaje()
    }

    fn posun(&mut self, ciel_ns: i64, sposob: Posun) -> Vysledok<i64> {
        self.fronta.clear();
        self.dekoder.reset();
        self.vnutri.posun(ciel_ns, sposob)
    }

    fn znacky(&self) -> Option<&orchidea_media::znacky::Znacky> {
        self.vnutri.znacky()
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Skúšobný dekodér: „AAC“ paket = bajt počtu rámcov, výstup stereo 48 kHz s hodnotou = poradie paketu.
    #[derive(Debug, Default)]
    struct Umely {
        n: u32,
        resetov: u32,
    }

    impl DekoderPaketov for Umely {
        fn popis(&self) -> String {
            "umelý".into()
        }
        fn dekoduj(&mut self, data: &[u8]) -> Result<Option<Vzorky>, String> {
            self.n += 1;
            if self.n == 1 {
                return Ok(None); // prvý paket bez výstupu (ako dekodér s oneskorením)
            }
            let r = *data.first().ok_or("prázdny")? as usize;
            Ok(Some(Vzorky { frekvencia: 48_000, kanalov: 2, data: vec![self.n as f32; r * 2] }))
        }
        fn reset(&mut self) {
            self.resetov += 1;
        }
    }

    #[derive(Debug)]
    struct Pakety {
        stopy: Vec<Stopa>,
        p: VecDeque<Paket>,
    }

    impl Kontajner for Pakety {
        fn format(&self) -> FormatKontajnera {
            FormatKontajnera::Matroska
        }
        fn stopy(&self) -> &[Stopa] {
            &self.stopy
        }
        fn trvanie_ns(&self) -> Option<i64> {
            Some(1_000_000_000)
        }
        fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
            Ok(self.p.pop_front())
        }
        fn posun(&mut self, _: i64, _: Posun) -> Vysledok<i64> {
            Ok(0)
        }
    }

    #[test]
    fn aac_na_pcm_v_poradi() {
        let z = orchidea_jadro::Zlomok::novy(1, 48_000).unwrap();
        let stopy = vec![Stopa::nova(1, Kodek::H264, z), Stopa::nova(2, Kodek::Aac, z)];
        let pk = |stopa, pts, r: u8| Paket { stopa, pts: Some(pts), data: vec![r], ..Paket::default() };
        let k =
            Pakety { stopy, p: VecDeque::from([pk(1, 0, 4), pk(0, 0, 0), pk(1, 1024, 3), pk(1, 2048, 2)]) };
        let mut a = PrevodAac::novy(Box::new(k), 1, Box::new(Umely::default())).unwrap();
        let s = &a.stopy()[1];
        assert_eq!(s.kodek, Kodek::Pcm(PCM_F32));
        assert_eq!(s.zvuk.map(|z| (z.frekvencia, z.kanalov)), Some((48_000, 2)));
        // video prečítané počas zisťovania formátu ide prvé, potom PCM s pôvodnými časmi
        let p = a.dalsi_paket().unwrap().unwrap();
        assert_eq!((p.stopa, p.pts), (0, Some(0)));
        let p = a.dalsi_paket().unwrap().unwrap();
        assert_eq!((p.stopa, p.pts, p.data.len()), (1, Some(1024), 3 * 2 * 4));
        assert_eq!(&p.data[..4], &2.0f32.to_le_bytes());
        let p = a.dalsi_paket().unwrap().unwrap();
        assert_eq!((p.pts, p.data.len()), (Some(2048), 2 * 2 * 4));
        assert!(a.dalsi_paket().unwrap().is_none());
        a.posun(0, Posun::Presny).unwrap();
        assert!(a.popis().starts_with("umelý → PCM 48000 Hz, 2 kanálov"));
    }
}

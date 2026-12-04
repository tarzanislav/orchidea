//! **Dekodér zvuku AAC** pre prehrávanie – obal vlastného dekodéra `orchidea-aac-dekoder` (D4) ako [`DekoderZvuku`].
//!
//! Konfigurácia: `AudioSpecificConfig` zo stopy (MP4 `esds`, Matroska `CodecPrivate`), alebo – keď je prázdna
//! (súbor ADTS, MPEG-TS) – hlavička ADTS na začiatku každého paketu. Kým vlastná syntax nie je hotová
//! (`SYNTAX_HOTOVA`), [`AacDekoder::novy`] vracia `MimoRozsahu` a prehrávanie použije vonkajší dekodér (A5).
//! Každá iná chyba konfigurácie sa tiež hlási ako `MimoRozsahu`, aby vonkajší dekodér dostal šancu.

use orchidea_aac_dekoder::dekoder::{DekoderAac, hlavicka_adts, poradie_kanalov};
use orchidea_aac_dekoder::konfiguracia::{AOT_LC, FREKVENCIE, KonfiguraciaAac};
use orchidea_jadro::{Chyba, Vysledok};

use crate::paket::Paket;
use crate::stopa::ParametreZvuku;
use crate::zvuk::{BlokZvuku, DekoderZvuku, VzorkyZvuku, orez};

/// Koľko rámcov pred cieľom posunu dekódovať: prekrytie MDCT potrebuje predošlý rámec, druhý pre istotu (TNS,
/// prechod okien).
const PREDBEH_RAMCOV: i64 = 2;

/// Konfigurácia, keď ju stopa nemá (ADTS): AAC-LC s frekvenciou a kanálmi stopy – presný profil je v hlavičke
/// každého rámca a [`AacDekoder::dekoduj`] ho overí.
fn konfiguracia_adts(p: &ParametreZvuku) -> Vysledok<KonfiguraciaAac> {
    let konfiguracia_kanalov = match p.kanalov {
        1..=6 => p.kanalov,
        8 => 7,
        n => return Err(Chyba::MimoRozsahu(format!("AAC: {n} kanálov bez PCE"))),
    };
    Ok(KonfiguraciaAac {
        typ_objektu: AOT_LC,
        index_frekvencie: FREKVENCIE.iter().position(|&f| f == p.frekvencia).map_or(15, |i| i as u8),
        frekvencia: p.frekvencia,
        konfiguracia_kanalov,
        ramec_960: false,
        sbr: None,
        ps: false,
    })
}

/// Dekodér AAC pre `media`.
#[derive(Debug)]
pub struct AacDekoder {
    dekoder: DekoderAac,
    parametre: ParametreZvuku,
    /// pakety začínajú hlavičkou ADTS (stopa bez `AudioSpecificConfig`)
    adts: bool,
    poradie: Option<&'static [usize]>,
    planar: Vec<Vec<f32>>,
}

impl AacDekoder {
    pub fn novy(konfiguracia: &[u8], parametre: ParametreZvuku) -> Vysledok<AacDekoder> {
        let adts = konfiguracia.is_empty();
        let konf = if adts {
            konfiguracia_adts(&parametre)?
        } else {
            KonfiguraciaAac::z_asc(konfiguracia).map_err(|e| match e {
                Chyba::MimoRozsahu(t) => Chyba::MimoRozsahu(t),
                e => Chyba::MimoRozsahu(format!("AAC: konfigurácia ({e})")),
            })?
        };
        let poradie = poradie_kanalov(konf.konfiguracia_kanalov);
        Ok(AacDekoder { dekoder: DekoderAac::novy(konf)?, parametre, adts, poradie, planar: Vec::new() })
    }
}

impl DekoderZvuku for AacDekoder {
    fn parametre(&self) -> &ParametreZvuku {
        &self.parametre
    }

    fn dekoduj(&mut self, paket: &Paket, vystup: &mut BlokZvuku) -> Vysledok<()> {
        let mut blok: &[u8] = &paket.data;
        if self.adts {
            let h = hlavicka_adts(blok)?;
            let k = &h.konfiguracia;
            if k.typ_objektu != AOT_LC || k.frekvencia != self.parametre.frekvencia {
                return Err(Chyba::PoskodeneData("AAC: hlavička ADTS nesedí so stopou".into()));
            }
            if h.blokov != 1 {
                return Err(Chyba::PoskodeneData("AAC: viac raw_data_block v rámci ADTS zatiaľ nie".into()));
            }
            blok = blok
                .get(h.dlzka_hlavicky..h.dlzka_ramca)
                .ok_or_else(|| Chyba::PoskodeneData("AAC: orezaný rámec ADTS".into()))?;
        }
        self.dekoder.dekoduj(blok, &mut self.planar)?;
        let kanalov = self.planar.len();
        if kanalov != self.parametre.kanalov as usize {
            return Err(Chyba::PoskodeneData(format!(
                "AAC: {kanalov} kanálov, stopa má {}",
                self.parametre.kanalov
            )));
        }
        let ramcov = self.planar.first().map_or(0, Vec::len);
        let poradie = self.poradie.filter(|p| p.len() == kanalov);
        let mut data = match std::mem::replace(&mut vystup.vzorky, VzorkyZvuku::F32(Vec::new())) {
            VzorkyZvuku::F32(mut v) => {
                v.clear();
                v
            }
            _ => Vec::new(),
        };
        data.reserve(ramcov * kanalov);
        for i in 0..ramcov {
            for k in 0..kanalov {
                data.push(self.planar[poradie.map_or(k, |p| p[k])][i]);
            }
        }
        vystup.frekvencia = self.parametre.frekvencia;
        vystup.rozlozenie = self.parametre.rozlozenie;
        vystup.ramcov = ramcov;
        vystup.vzorky = VzorkyZvuku::F32(data);
        orez(vystup, paket.orezat_zaciatok as usize, paket.orezat_koniec as usize);
        Ok(())
    }

    fn predbeh_ns(&self) -> i64 {
        PREDBEH_RAMCOV * self.dekoder.konfiguracia().vzoriek_ramca() as i64 * 1_000_000_000
            / i64::from(self.parametre.frekvencia.max(1))
    }

    fn reset(&mut self) {
        self.dekoder.reset();
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::zvuk::RozlozenieKanalov;

    fn parametre(kanalov: u8) -> ParametreZvuku {
        ParametreZvuku {
            frekvencia: 48_000,
            kanalov,
            rozlozenie: RozlozenieKanalov::predvolene(kanalov).unwrap(),
            bitov: None,
        }
    }

    #[test]
    fn kym_nie_je_syntax_ide_vonkajsi() {
        // ADTS (bez konfigurácie) aj ASC (LC 48 kHz stereo = 0x11 0x90) → MimoRozsahu, prehrávanie skúsi vonkajší
        for konf in [&[][..], &[0x11, 0x90]] {
            let e = AacDekoder::novy(konf, parametre(2)).unwrap_err();
            assert!(matches!(e, Chyba::MimoRozsahu(_)) && e.to_string().contains("AAC"), "{e}");
        }
        // poškodená konfigurácia a PCE (0 kanálov) tiež MimoRozsahu, nie iná chyba
        for konf in [&[0x11][..], &[0x11, 0x80]] {
            assert!(matches!(AacDekoder::novy(konf, parametre(2)), Err(Chyba::MimoRozsahu(_))), "{konf:?}");
        }
        let p7 = ParametreZvuku { kanalov: 7, ..parametre(2) };
        assert!(matches!(AacDekoder::novy(&[], p7), Err(Chyba::MimoRozsahu(_))));
    }

    #[test]
    fn konfiguracia_zo_stopy() {
        let k = konfiguracia_adts(&parametre(8)).unwrap();
        assert_eq!((k.typ_objektu, k.index_frekvencie, k.konfiguracia_kanalov), (AOT_LC, 3, 7));
        let p = ParametreZvuku { frekvencia: 50_000, ..parametre(2) };
        assert_eq!(konfiguracia_adts(&p).unwrap().index_frekvencie, 15);
    }
}

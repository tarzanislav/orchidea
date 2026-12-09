//! Dekodér stopy AC-3 pre prehrávač (`DekoderZvuku`): paket = jeden synchronizačný rámec (6 blokov po 256
//! vzoriek), výstup planárne f32 ±1,0 vo všetkých kanáloch toku (spoločné poradie FL FR FC LFE …).
//!
//! Rozloženie výstupu určí prvý rámec (acmod, lfeon); kontajner udáva len počet kanálov. Rámec s iným počtom
//! kanálov ako stopa (vysielanie prepína 2/0 a 3/2) – výstup ostáva v počte kanálov stopy: chýbajúce kanály sú
//! ticho, prebytočné sa vynechajú (zmiešanie podľa §7.8 patrí R5b). Predbeh pri posune: 1 rámec (prekrytie okna).
//!
//! **H124:** pri výstupe stereo ([`DekoderZvuku::zmiesavaj_na_stereo`] – prevodník HDMI zmiešava na stereo) dekodér
//! zmieša kanály stopy koeficientmi prevodníka už pred IMDCT ([`super::DekoderAc3::dekoduj_ramec_stereo`]) a vracia
//! bloky stereo – výsledok je ten istý ako zmiešanie dekódovaných kanálov (rovnaké priradenie kanálov rámca ku
//! kanálom stopy), až na zaokrúhlenie; obmedzovač a zaokrúhlenie robí ďalej prevodník.

use super::{DekoderAc3, Hlavicka};
use crate::paket::Paket;
use crate::stopa::ParametreZvuku;
use crate::zvuk::{BlokZvuku, DekoderZvuku, RozlozenieKanalov, VzorkyZvuku, orez};
use orchidea_jadro::{Chyba, Vysledok};

/// H124: zmiešanie na stereo v dekodéri – rozloženie, pre ktoré sú koeficienty (H154: posledného rámca), a koeficienty
/// (ľavý, pravý) pre jeho kanály v spoločnom poradí.
#[derive(Debug, Clone)]
struct ZmiesanieStereo {
    rozlozenie: RozlozenieKanalov,
    koeficienty: Vec<[f32; 2]>,
}

#[derive(Debug)]
pub struct Ac3Dekoder {
    dekoder: DekoderAc3,
    /// Parametre výstupu (pri zmiešaní na stereo 2 kanály stereo).
    parametre: ParametreZvuku,
    /// Počet kanálov stopy (kontajner).
    kanalov: usize,
    /// Rozloženie určené prvým rámcom.
    rozlozenie: Option<RozlozenieKanalov>,
    /// H124: `Some` = výstup už zmiešaný na stereo.
    stereo: Option<ZmiesanieStereo>,
    /// H124: zmiešaný rámec (2 × 1536) – pamäť sa používa znova.
    zmiesane: Vec<f32>,
}

impl Ac3Dekoder {
    pub fn novy(parametre: ParametreZvuku) -> Vysledok<Ac3Dekoder> {
        if ![32_000, 44_100, 48_000].contains(&parametre.frekvencia) || !(1..=6).contains(&parametre.kanalov)
        {
            return Err(Chyba::PoskodeneData("AC-3: parametre stopy".into()));
        }
        Ok(Ac3Dekoder {
            dekoder: DekoderAc3::novy(),
            parametre: ParametreZvuku { bitov: None, ..parametre },
            kanalov: parametre.kanalov as usize,
            rozlozenie: None,
            stereo: None,
            zmiesane: Vec::new(),
        })
    }
}

impl DekoderZvuku for Ac3Dekoder {
    fn parametre(&self) -> &ParametreZvuku {
        &self.parametre
    }

    fn dekoduj(&mut self, paket: &Paket, vystup: &mut BlokZvuku) -> Vysledok<()> {
        let h =
            Hlavicka::z_bajtov(&paket.data).ok_or_else(|| Chyba::PoskodeneData("AC-3: hlavička".into()))?;
        if h.frekvencia != self.parametre.frekvencia {
            return Err(Chyba::PoskodeneData("AC-3: frekvencia rámca nesedí so stopou".into()));
        }
        let kanalov = self.kanalov;
        let rozlozenie = *self.rozlozenie.get_or_insert(if h.kanalov() == kanalov {
            h.rozlozenie()
        } else {
            RozlozenieKanalov::predvolene(kanalov as u8).unwrap_or(RozlozenieKanalov::STEREO)
        });
        let ramcov = 1536;
        let (data, rozlozenie_vystupu) = match &mut self.stereo {
            Some(z) => {
                // H154 (nález H151 d1): rozloženie určí rámec (BSI acmod + lfeon, A/52 §5.4.2.3), kontajner je len
                // nápoveda – Matroska dá len počet kanálov (4 = FL FR BL BR, rámec 3/1 = FL FR FC BC, 2/2 = FL FR
                // SL SR), predtým tu bola chyba pri každom rámci (film bez zvuku). Iné rozloženie rámca ako to, pre
                // ktoré sú koeficienty (aj zmena počas toku – prepnutie programov 2/0 ↔ 3/2) → koeficienty
                // ITU-R BS.775 pre rozloženie rámca, tie isté, aké by dal prevodník HDMI stope s týmto rozložením.
                // Výstup ostáva stereo, prevodník sa nemení.
                let r = h.rozlozenie();
                if r != z.rozlozenie {
                    z.koeficienty =
                        crate::hdmi::zmiesanie_stereo(r).iter().map(|k| [k[0] as f32, k[1] as f32]).collect();
                    z.rozlozenie = r;
                }
                self.zmiesane.resize(2 * ramcov, 0.0);
                self.dekoder.dekoduj_ramec_stereo(&paket.data, &z.koeficienty, &mut self.zmiesane)?;
                // pamäť bloku sa použije znova (bez alokácie pri každom pakete)
                let mut data = match std::mem::replace(&mut vystup.vzorky, VzorkyZvuku::F32(Vec::new())) {
                    VzorkyZvuku::F32(d) => d,
                    VzorkyZvuku::Cele { .. } => Vec::new(),
                };
                data.clear();
                data.extend_from_slice(&self.zmiesane);
                (data, RozlozenieKanalov::STEREO)
            }
            None => {
                let kanaly = self.dekoder.dekoduj_ramec(&paket.data)?;
                self.parametre.rozlozenie = rozlozenie;
                let mut data = vec![0f32; ramcov * kanalov];
                for (k, kanal) in kanaly.iter().enumerate().take(kanalov) {
                    data[k * ramcov..(k + 1) * ramcov].copy_from_slice(kanal);
                }
                (data, rozlozenie)
            }
        };
        vystup.frekvencia = h.frekvencia;
        vystup.rozlozenie = rozlozenie_vystupu;
        vystup.ramcov = ramcov;
        vystup.vzorky = VzorkyZvuku::F32(data);
        orez(vystup, paket.orezat_zaciatok as usize, paket.orezat_koniec as usize);
        Ok(())
    }

    fn predbeh_ns(&self) -> i64 {
        1536 * 1_000_000_000 / self.parametre.frekvencia as i64
    }

    fn reset(&mut self) {
        self.dekoder.reset();
    }

    /// H124: zmiešanie na stereo pred IMDCT – koeficienty pre kanály rozloženia stopy (ako ich dostal prevodník
    /// HDMI z [`Self::parametre`]); po prvom rámci sa už nemení (oneskorenie by patrilo inému výstupu).
    fn zmiesavaj_na_stereo(&mut self, koeficienty: &[[f64; 2]]) -> bool {
        if self.stereo.is_some() || koeficienty.len() != self.kanalov || self.dekoder.hlavicka().is_some() {
            return self.stereo.is_some();
        }
        self.stereo = Some(ZmiesanieStereo {
            rozlozenie: self.parametre.rozlozenie,
            koeficienty: koeficienty.iter().map(|k| [k[0] as f32, k[1] as f32]).collect(),
        });
        self.parametre.kanalov = 2;
        self.parametre.rozlozenie = RozlozenieKanalov::STEREO;
        true
    }
}

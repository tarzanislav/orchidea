//! Dekodér stopy AC-3 pre prehrávač (`DekoderZvuku`): paket = jeden synchronizačný rámec (6 blokov po 256
//! vzoriek), výstup planárne f32 ±1,0 vo všetkých kanáloch toku (spoločné poradie FL FR FC LFE …).
//!
//! **H158 (nález H157 d3):** rozloženie výstupu je rozloženie stopy ([`DekoderZvuku::parametre`] – podľa neho vzniká
//! prevodník HDMI, Matroska dá len počet kanálov, MP4 `dac3`). Rámec s iným rozložením (Matroska 3/1 alebo 2/2 pri
//! „4 kanáloch“ = FL FR BL BR, vysielanie prepína 2/0 ↔ 3/2) sa do rozloženia stopy zmieša ([`zmiesanie_na`]: ten
//! istý reproduktor 1:1, chýbajúci podľa ITU-R BS.775) – predtým dekodér hlásil rozloženie rámca, prevodník pri
//! každom bloku „zmena formátu zvuku“ a pri viackanálovom výstupe LPCM (bez priechodu AC-3) nebol zvuk.
//! Predbeh pri posune: 1 rámec (prekrytie okna).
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

/// H158: člen zmiešania do rozloženia výstupu – (kanál rámca, kanál výstupu, koeficient).
type ClenZmiesania = (usize, usize, f32);

#[derive(Debug)]
pub struct Ac3Dekoder {
    dekoder: DekoderAc3,
    /// Parametre výstupu (pri zmiešaní na stereo 2 kanály stereo).
    parametre: ParametreZvuku,
    /// Počet kanálov stopy (kontajner).
    kanalov: usize,
    /// **H158:** zmiešanie rámca s iným rozložením ako výstup: (rozloženie rámca, členy (kanál rámca, kanál výstupu,
    /// koeficient)) – počíta sa znova len pri zmene rozloženia rámca.
    premapovanie: Option<(RozlozenieKanalov, Vec<ClenZmiesania>)>,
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
        // H158: výstup v rozložení stopy; rozloženie s iným počtom kanálov ako stopa → predvolené pre ten počet
        let rozlozenie = if parametre.rozlozenie.kanalov() == u32::from(parametre.kanalov) {
            parametre.rozlozenie
        } else {
            RozlozenieKanalov::predvolene(parametre.kanalov).unwrap_or(RozlozenieKanalov::STEREO)
        };
        Ok(Ac3Dekoder {
            dekoder: DekoderAc3::novy(),
            parametre: ParametreZvuku { bitov: None, rozlozenie, ..parametre },
            kanalov: parametre.kanalov as usize,
            premapovanie: None,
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
                let (zdroj, ciel) = (h.rozlozenie(), self.parametre.rozlozenie);
                let mut data = vec![0f32; ramcov * kanalov];
                if zdroj == ciel {
                    for (k, kanal) in kanaly.iter().enumerate().take(kanalov) {
                        data[k * ramcov..(k + 1) * ramcov].copy_from_slice(kanal);
                    }
                } else {
                    // H158 (nález H157 d3): rámec v inom rozložení ako výstup – zmiešanie do rozloženia výstupu
                    if self.premapovanie.as_ref().is_none_or(|(r, _)| *r != zdroj) {
                        self.premapovanie = Some((zdroj, zmiesanie_na(zdroj, ciel)));
                    }
                    let clenov = self.premapovanie.as_ref().map_or(&[][..], |(_, c)| c.as_slice());
                    for &(z, c, k) in clenov {
                        let (Some(vstup), Some(von)) =
                            (kanaly.get(z), data.get_mut(c * ramcov..(c + 1) * ramcov))
                        else {
                            continue;
                        };
                        for (v, x) in von.iter_mut().zip(vstup) {
                            *v += k * x;
                        }
                    }
                }
                (data, ciel)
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

/// **H158 (nález H157 d3):** zmiešanie kanálov rozloženia `zdroj` (rámec AC-3) do rozloženia `ciel` (výstup): členy
/// (kanál zdroja, kanál cieľa, koeficient), kanály v spoločnom poradí (bity [`RozlozenieKanalov`] vzostupne).
/// Reproduktor, ktorý cieľ má, ide 1:1. Chýbajúci podľa ITU-R BS.775: predný stredný do predného ľavého a pravého
/// (·1/√2), zadný stredný (2/1, 3/1 „S“) do zadných, inak bočných, inak predných (·1/√2), zadné ↔ bočné (1:1), inak
/// do predného na tej istej strane (·1/√2), basy (LFE) sa vynechajú (ako v zmiešaní na stereo); do mono cieľa
/// predný ľavý a pravý ·1/√2. Výkon každého kanála cieľa normovaný ako [`crate::hdmi::zmiesanie_stereo`] (súčet
/// štvorcov ≤ 1, súčet koeficientov ≤ 2) – bez preťaženia.
fn zmiesanie_na(zdroj: RozlozenieKanalov, ciel: RozlozenieKanalov) -> Vec<ClenZmiesania> {
    type R = RozlozenieKanalov;
    const C: f64 = std::f64::consts::FRAC_1_SQRT_2;
    let index = |r: RozlozenieKanalov, bit: u32| (r.0 & (bit - 1)).count_ones() as usize;
    let ma = |bit: u32| ciel.0 & bit != 0;
    // prvá možnosť, ktorej reproduktory cieľ má
    let prva = |moznosti: &[(&[u32], f64)]| -> Vec<(u32, f64)> {
        moznosti
            .iter()
            .find(|(bity, _)| bity.iter().all(|&b| ma(b)))
            .map(|(bity, k)| bity.iter().map(|&b| (b, *k)).collect())
            .unwrap_or_default()
    };
    let (lp, pp, sp) = (R::PREDNY_LAVY, R::PREDNY_PRAVY, R::PREDNY_STRED);
    let mut cleny: Vec<(usize, usize, f64)> = Vec::new();
    for b in (0..32).map(|i| 1u32 << i).filter(|b| zdroj.0 & b != 0) {
        let ciele = if ma(b) {
            vec![(b, 1.0)]
        } else {
            match b {
                R::BASY => Vec::new(),
                R::PREDNY_STRED | R::HORNY_STRED | R::HORNY_PREDNY_STRED => prva(&[(&[lp, pp], C)]),
                R::ZADNY_STRED | R::HORNY_ZADNY_STRED => prva(&[
                    (&[R::ZADNY_LAVY, R::ZADNY_PRAVY], C),
                    (&[R::BOCNY_LAVY, R::BOCNY_PRAVY], C),
                    (&[lp, pp], C),
                    (&[sp], 1.0),
                ]),
                R::ZADNY_LAVY => prva(&[(&[R::BOCNY_LAVY], 1.0), (&[lp], C), (&[sp], C)]),
                R::ZADNY_PRAVY => prva(&[(&[R::BOCNY_PRAVY], 1.0), (&[pp], C), (&[sp], C)]),
                R::BOCNY_LAVY => prva(&[(&[R::ZADNY_LAVY], 1.0), (&[lp], C), (&[sp], C)]),
                R::BOCNY_PRAVY => prva(&[(&[R::ZADNY_PRAVY], 1.0), (&[pp], C), (&[sp], C)]),
                R::PREDNY_LAVY | R::PREDNY_LAVY_STRED | R::HORNY_PREDNY_LAVY | R::HORNY_ZADNY_LAVY => {
                    prva(&[(&[lp], 1.0), (&[sp], C)])
                }
                R::PREDNY_PRAVY | R::PREDNY_PRAVY_STRED | R::HORNY_PREDNY_PRAVY | R::HORNY_ZADNY_PRAVY => {
                    prva(&[(&[pp], 1.0), (&[sp], C)])
                }
                _ => prva(&[(&[lp, pp], C), (&[sp], 1.0)]),
            }
        };
        cleny.extend(ciele.into_iter().map(|(c, k)| (index(zdroj, b), index(ciel, c), k)));
    }
    for c in 0..ciel.kanalov() as usize {
        let (sucet, stvorce) =
            cleny.iter().filter(|x| x.1 == c).fold((0.0, 0.0), |(s, q), x| (s + x.2, q + x.2 * x.2));
        let delitel = stvorce.sqrt().max(sucet / 2.0);
        if delitel > 1.0 {
            cleny.iter_mut().filter(|x| x.1 == c).for_each(|x| x.2 /= delitel);
        }
    }
    cleny.into_iter().map(|(z, c, k)| (z, c, k as f32)).collect()
}

#[cfg(test)]
mod skusky {
    use super::*;
    type R = RozlozenieKanalov;

    fn koef(cleny: &[(usize, usize, f32)], z: usize, c: usize) -> f32 {
        cleny.iter().filter(|x| x.0 == z && x.1 == c).map(|x| x.2).sum()
    }

    /// **H158 (nález H157 d3):** 3/1 (FL FR FC BC) do „4 kanálov“ Matrosky (FL FR BL BR): FC do FL a FR, BC do BL a BR
    /// (1/√2); FL s FC normované na výkon. 2/2 (FL FR SL SR) do FL FR BL BR 1:1. 3/2+LFE do 2/0+LFE: stred do
    /// predných, bočné do predných, LFE 1:1. Rovnaké rozloženie = jednotková matica.
    #[test]
    fn h158_zmiesanie_do_rozlozenia_vystupu() {
        let quad = R::predvolene(4).unwrap();
        let r31 = RozlozenieKanalov(R::PREDNY_LAVY | R::PREDNY_PRAVY | R::PREDNY_STRED | R::ZADNY_STRED);
        let m = zmiesanie_na(r31, quad);
        let c = std::f32::consts::FRAC_1_SQRT_2;
        let n = (1.0f32 + 0.5).sqrt();
        // zdroj: 0 FL, 1 FR, 2 FC, 3 BC; cieľ: 0 FL, 1 FR, 2 BL, 3 BR
        for (z, ci, k) in
            [(0, 0, 1.0 / n), (2, 0, c / n), (1, 1, 1.0 / n), (2, 1, c / n), (3, 2, c), (3, 3, c)]
        {
            assert!((koef(&m, z, ci) - k).abs() < 1e-6, "{z}→{ci}: {} ≠ {k}", koef(&m, z, ci));
        }
        assert_eq!(m.len(), 6);
        let r22 = RozlozenieKanalov(R::PREDNY_LAVY | R::PREDNY_PRAVY | R::BOCNY_LAVY | R::BOCNY_PRAVY);
        assert_eq!(zmiesanie_na(r22, quad), vec![(0, 0, 1.0), (1, 1, 1.0), (2, 2, 1.0), (3, 3, 1.0)]);
        let r20_lfe = RozlozenieKanalov(R::STEREO.0 | R::BASY);
        let m = zmiesanie_na(R::S5_1, r20_lfe);
        // zdroj 5.1: 0 FL 1 FR 2 FC 3 LFE 4 SL 5 SR; cieľ: 0 FL 1 FR 2 LFE
        assert_eq!(koef(&m, 3, 2), 1.0);
        assert!(koef(&m, 2, 0) > 0.0 && koef(&m, 4, 0) > 0.0 && koef(&m, 5, 0) == 0.0);
        assert!(koef(&m, 2, 1) > 0.0 && koef(&m, 5, 1) > 0.0 && koef(&m, 4, 1) == 0.0);
        let vykon: f32 = [0, 2, 4].iter().map(|&z| koef(&m, z, 0).powi(2)).sum();
        assert!((vykon - 1.0).abs() < 1e-5, "{vykon}");
        assert_eq!(zmiesanie_na(R::S5_1, R::S5_1), (0..6).map(|i| (i, i, 1.0)).collect::<Vec<_>>());
        // stereo do 5.1: L R 1:1, ostatné ticho
        assert_eq!(zmiesanie_na(R::STEREO, R::S5_1), vec![(0, 0, 1.0), (1, 1, 1.0)]);
    }
}

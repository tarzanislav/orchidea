//! **Dekodér zvuku AAC** pre prehrávanie – obal vlastného dekodéra `orchidea-aac-dekoder` (D4) ako [`DekoderZvuku`].
//!
//! Konfigurácia: `AudioSpecificConfig` zo stopy (MP4 `esds`, Matroska `CodecPrivate`, LATM z MPEG-TS), alebo –
//! keď je prázdna (súbor ADTS, MPEG-TS) – hlavička ADTS na začiatku každého paketu. Pakety `Kodek::AacLatm` sú
//! rámce LOAS s jednou alebo viac prístupovými jednotkami. Kým vlastná syntax nie je hotová
//! (`SYNTAX_HOTOVA`), [`AacDekoder::novy`] vracia `MimoRozsahu` a prehrávanie použije vonkajší dekodér (A5).
//! Každá iná chyba konfigurácie sa tiež hlási ako `MimoRozsahu`, aby vonkajší dekodér dostal šancu.

use orchidea_aac_dekoder::dekoder::{DekoderAac, SBR_OVERENE, hlavicka_adts, poradie_kanalov};
use orchidea_aac_dekoder::konfiguracia::{AOT_LC, FREKVENCIE, KonfiguraciaAac};
use orchidea_aac_dekoder::latm::Latm;
use orchidea_jadro::{Chyba, Vysledok};

use crate::paket::Paket;
use crate::stopa::ParametreZvuku;
use crate::zvuk::{BlokZvuku, DekoderZvuku, VzorkyZvuku, orez};

/// Koľko rámcov pred cieľom posunu dekódovať: prekrytie MDCT potrebuje predošlý rámec, druhý pre istotu (TNS,
/// prechod okien).
const PREDBEH_RAMCOV: i64 = 2;

/// Konfigurácia, keď ju stopa nemá (ADTS): AAC-LC s frekvenciou a kanálmi stopy – presný profil je v hlavičke
/// každého rámca a [`AacDekoder::dekoduj`] ho overí. **Implicitné SBR** (HE-AAC v ADTS nemá signalizáciu): pri
/// frekvencii jadra do 24 kHz sa predpokladá SBR a výstup má dvojnásobnú frekvenciu aj bez údajov SBR
/// (prevzorkovanie QMF) [H] – len keď je SBR overené (`SBR_OVERENE`). Mono HE-AAC má vždy 2 výstupné kanály
/// (implicitné PS – dekodér ich dá rovnaké, kým neprídu parametre PS).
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
        sbr: (SBR_OVERENE && p.frekvencia <= 24_000).then_some(2 * p.frekvencia),
        ps: false,
        pce: Vec::new(),
    })
}

/// **Implicitné SBR v MP4, Matroske a LATM:** `AudioSpecificConfig` len s jadrom AAC-LC do 24 kHz (2 bajty – bez
/// rozšírenia, bez PCE, frekvencia z tabuľky) HE-AAC nevylučuje (ISO/IEC 14496-3 pripúšťa implicitnú signalizáciu) –
/// predpokladá sa SBR ako pri ADTS ([`konfiguracia_adts`]); výstupné parametre treba poznať pri otvorení stopy,
/// pred prvým paketom. Výslovné „bez SBR“ (rozšírenie 0x2B7 s `sbrPresentFlag` 0) má konfiguráciu dlhšiu.
fn implicitne_sbr(mut k: KonfiguraciaAac, asc: &[u8]) -> KonfiguraciaAac {
    if SBR_OVERENE && asc.len() <= 2 && k.sbr.is_none() && k.typ_objektu == AOT_LC && k.frekvencia <= 24_000 {
        k.sbr = Some(2 * k.frekvencia);
    }
    k
}

/// Ako prichádzajú pakety.
#[derive(Debug)]
enum Rezim {
    /// prístupová jednotka (`raw_data_block`) – MP4, Matroska
    Surovy,
    /// rámec ADTS s hlavičkou
    Adts,
    /// rámec LOAS (LATM) s jednou alebo viac jednotkami
    Loas(Latm, Vec<Vec<u8>>),
}

/// Dekodér AAC pre `media`.
#[derive(Debug)]
pub struct AacDekoder {
    dekoder: DekoderAac,
    /// parametre výstupu: pri SBR frekvencia SBR, pri mono HE-AAC (PS) 2 kanály
    parametre: ParametreZvuku,
    /// frekvencia jadra AAC (hlavička ADTS, predbeh)
    frekvencia_jadra: u32,
    rezim: Rezim,
    poradie: Option<&'static [usize]>,
    planar: Vec<Vec<f32>>,
    /// kanály jedného paketu (planárne, poradie WAVE)
    kanaly: Vec<Vec<f32>>,
}

/// Konfigurácia zo `AudioSpecificConfig`; každá chyba je `MimoRozsahu` (šanca pre vonkajší dekodér).
fn z_asc(konfiguracia: &[u8]) -> Vysledok<KonfiguraciaAac> {
    KonfiguraciaAac::z_asc(konfiguracia).map_err(|e| match e {
        Chyba::MimoRozsahu(t) => Chyba::MimoRozsahu(t),
        e => Chyba::MimoRozsahu(format!("AAC: konfigurácia ({e})")),
    })
}

impl AacDekoder {
    /// `Kodek::Aac`: s `AudioSpecificConfig` pakety bez hlavičky, bez nej rámce ADTS.
    pub fn novy(konfiguracia: &[u8], parametre: ParametreZvuku) -> Vysledok<AacDekoder> {
        if konfiguracia.is_empty() {
            AacDekoder::s_konfiguraciou(konfiguracia_adts(&parametre)?, parametre, Rezim::Adts)
        } else {
            AacDekoder::s_konfiguraciou(
                implicitne_sbr(z_asc(konfiguracia)?, konfiguracia),
                parametre,
                Rezim::Surovy,
            )
        }
    }

    /// **A Fable zvuk:** AAC-LC s jadrom do 24 kHz, ktorého konfigurácia SBR výslovne nemá (napr. zvukové vydanie
    /// filmu vo fMP4 s 22,05 alebo 24 kHz) a televízor takú frekvenciu neprijme (HDMI berie spravidla 32, 44,1
    /// a 48 kHz) – dekodér s bankou QMF dá výstup na dvojnásobnej frekvencii (ako pri implicitnom SBR bez údajov
    /// SBR), namiesto filmu bez zvuku. `None` = konfigurácia taká nie je.
    pub fn novy_s_dvojnasobkom(konfiguracia: &[u8], parametre: ParametreZvuku) -> Option<AacDekoder> {
        let mut k = z_asc(konfiguracia).ok()?;
        if !SBR_OVERENE || k.sbr.is_some() || k.typ_objektu != AOT_LC || k.frekvencia > 24_000 {
            return None;
        }
        k.sbr = Some(2 * k.frekvencia);
        AacDekoder::s_konfiguraciou(k, parametre, Rezim::Surovy).ok()
    }

    /// `Kodek::AacLatm`: pakety sú rámce LOAS; `konfiguracia` (ak je) je `AudioSpecificConfig` z toku.
    pub fn novy_latm(konfiguracia: &[u8], parametre: ParametreZvuku) -> Vysledok<AacDekoder> {
        let k = if konfiguracia.is_empty() {
            konfiguracia_adts(&parametre)?
        } else {
            implicitne_sbr(z_asc(konfiguracia)?, konfiguracia)
        };
        AacDekoder::s_konfiguraciou(k, parametre, Rezim::Loas(Latm::nove(), Vec::new()))
    }

    fn s_konfiguraciou(
        konf: KonfiguraciaAac,
        parametre: ParametreZvuku,
        rezim: Rezim,
    ) -> Vysledok<AacDekoder> {
        AacDekoder::s_dekoderom(DekoderAac::novy(konf)?, parametre, rezim)
    }

    /// Parametre výstupu podľa konfigurácie dekodéra: frekvencia SBR, pri PS (mono HE-AAC) stereo.
    ///
    /// **A Fable 206 – počet kanálov dáva konfigurácia dekodéra, nie kontajner.** Záznam vzorky MP4 (`mp4a`) má pole
    /// `channelcount` zo šablóny ISO/IEC 14496-12 (2) – viaceré zapisovače ho píšu 2 aj pri mono a 5.1; rozhoduje
    /// `AudioSpecificConfig` (channelConfiguration alebo PCE). \[F\] Kým sa bral počet z kontajnera, každý paket
    /// takej stopy končil chybou „AAC: 1 kanálov, stopa má 2“ (alebo 6 a 2) – jadro hlásilo, že zvuk hrá, a film bol
    /// ticho. Bez počtu v konfigurácii (channelConfiguration 0 bez PCE, ADTS – tam je konfigurácia zo stopy) ostáva
    /// počet kontajnera.
    fn s_dekoderom(dekoder: DekoderAac, mut parametre: ParametreZvuku, rezim: Rezim) -> Vysledok<AacDekoder> {
        let k = dekoder.konfiguracia();
        let poradie = poradie_kanalov(k.konfiguracia_kanalov);
        let frekvencia_jadra = k.frekvencia;
        parametre.frekvencia = k.vystupna_frekvencia();
        if k.ps {
            parametre.kanalov = 2;
            parametre.rozlozenie = crate::zvuk::RozlozenieKanalov::predvolene(2)
                .ok_or_else(|| Chyba::MimoRozsahu("AAC: rozloženie 2 kanálov".into()))?;
        } else if let Some(n) = k.kanalov().filter(|&n| n != parametre.kanalov)
            && let Some(rozlozenie) = crate::zvuk::RozlozenieKanalov::predvolene(n)
        {
            parametre.kanalov = n;
            parametre.rozlozenie = rozlozenie;
        }
        Ok(AacDekoder {
            dekoder,
            parametre,
            frekvencia_jadra,
            rezim,
            poradie,
            planar: Vec::new(),
            kanaly: Vec::new(),
        })
    }

    /// Dekóduje jednu jednotku a pridá jej vzorky do `kanaly` (poradie WAVE, každý kanál zvlášť); vráti počet
    /// rámcov.
    fn jednotka(&mut self, au: &[u8], kanaly: &mut [Vec<f32>]) -> Vysledok<usize> {
        self.dekoder.dekoduj(au, &mut self.planar)?;
        let kanalov = self.planar.len();
        if kanalov != kanaly.len() {
            return Err(Chyba::PoskodeneData(format!("AAC: {kanalov} kanálov, stopa má {}", kanaly.len())));
        }
        let poradie = self.poradie.filter(|p| p.len() == kanalov);
        for (k, ciel) in kanaly.iter_mut().enumerate() {
            ciel.extend_from_slice(&self.planar[poradie.map_or(k, |p| p[k])]);
        }
        Ok(self.planar.first().map_or(0, Vec::len))
    }
}

impl AacDekoder {
    fn dekoduj_do(&mut self, paket: &Paket, kanaly: &mut [Vec<f32>]) -> Vysledok<usize> {
        match &mut self.rezim {
            Rezim::Surovy => self.jednotka(&paket.data, kanaly),
            Rezim::Adts => {
                let h = hlavicka_adts(&paket.data)?;
                let k = &h.konfiguracia;
                if k.typ_objektu != AOT_LC || k.frekvencia != self.frekvencia_jadra {
                    return Err(Chyba::PoskodeneData("AAC: hlavička ADTS nesedí so stopou".into()));
                }
                if h.blokov != 1 {
                    return Err(Chyba::PoskodeneData(
                        "AAC: viac raw_data_block v rámci ADTS zatiaľ nie".into(),
                    ));
                }
                let telo = paket
                    .data
                    .get(h.dlzka_hlavicky..h.dlzka_ramca)
                    .ok_or_else(|| Chyba::PoskodeneData("AAC: orezaný rámec ADTS".into()))?;
                self.jednotka(telo, kanaly)
            }
            Rezim::Loas(latm, jednotky) => {
                latm.rozober_loas(&paket.data, jednotky)?;
                if latm.konfiguracia().is_some_and(|k| &k.asc != self.dekoder.konfiguracia()) {
                    return Err(Chyba::PoskodeneData("AAC: konfigurácia LATM sa zmenila".into()));
                }
                let jednotky = std::mem::take(jednotky);
                let mut ramcov = 0;
                let mut r = Ok(());
                for au in &jednotky {
                    match self.jednotka(au, kanaly) {
                        Ok(n) => ramcov += n,
                        Err(e) => {
                            r = Err(e);
                            break;
                        }
                    }
                }
                if let Rezim::Loas(_, j) = &mut self.rezim {
                    *j = jednotky;
                }
                r.map(|()| ramcov)
            }
        }
    }
}

impl DekoderZvuku for AacDekoder {
    fn parametre(&self) -> &ParametreZvuku {
        &self.parametre
    }

    fn dekoduj(&mut self, paket: &Paket, vystup: &mut BlokZvuku) -> Vysledok<()> {
        // výstup je planárny: kanál 0 celý, potom kanál 1 … (ako ostatné dekodéry `media`)
        let mut kanaly = std::mem::take(&mut self.kanaly);
        kanaly.resize_with(self.parametre.kanalov as usize, Vec::new);
        kanaly.iter_mut().for_each(Vec::clear);
        let r = self.dekoduj_do(paket, &mut kanaly);
        let ramcov = match r {
            Ok(n) => n,
            Err(e) => {
                self.kanaly = kanaly;
                return Err(e);
            }
        };
        let mut data = match std::mem::replace(&mut vystup.vzorky, VzorkyZvuku::F32(Vec::new())) {
            VzorkyZvuku::F32(mut v) => {
                v.clear();
                v
            }
            _ => Vec::new(),
        };
        for k in &kanaly {
            data.extend_from_slice(k);
        }
        self.kanaly = kanaly;
        vystup.frekvencia = self.dekoder.konfiguracia().vystupna_frekvencia();
        vystup.rozlozenie = self.parametre.rozlozenie;
        vystup.ramcov = ramcov;
        vystup.vzorky = VzorkyZvuku::F32(data);
        orez(vystup, paket.orezat_zaciatok as usize, paket.orezat_koniec as usize);
        Ok(())
    }

    fn predbeh_ns(&self) -> i64 {
        PREDBEH_RAMCOV * self.dekoder.konfiguracia().vzoriek_ramca() as i64 * 1_000_000_000
            / i64::from(self.frekvencia_jadra.max(1))
    }

    fn reset(&mut self) {
        self.dekoder.reset();
    }

    /// H146: zmiešanie na stereo **pred bankou filtrov** (AAC-LC bez SBR, viac ako 2 kanály) – koeficienty pre
    /// kanály rozloženia stopy (poradie WAVE z [`Self::parametre`]) sa preložia na kanály dekodéra (poradie prvkov) a
    /// dekodér odteraz vracia stereo bez orezania. Zapína ho `vystup_zvuku` len s voľbou `VolbyZvuku::aac_pred_bankou`
    /// (rozhodnutie vlastníka 9. 12.: iba X96); pred prvým paketom, potom sa nemení.
    fn zmiesavaj_na_stereo(&mut self, koeficienty: &[[f64; 2]]) -> bool {
        let kanalov = self.parametre.kanalov as usize;
        if kanalov <= 2 || koeficienty.len() != kanalov {
            return false;
        }
        let poradie = self.poradie.filter(|p| p.len() == kanalov);
        let mut k = vec![[0f32; 2]; kanalov];
        for (i, x) in koeficienty.iter().enumerate() {
            k[poradie.map_or(i, |p| p[i])] = [x[0] as f32, x[1] as f32];
        }
        if !self.dekoder.zmiesavaj_na_stereo_pred_bankou(&k) {
            return false;
        }
        self.parametre.kanalov = 2;
        self.parametre.rozlozenie = crate::zvuk::RozlozenieKanalov::STEREO;
        self.poradie = None;
        true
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
    fn vlastny_alebo_vonkajsi() {
        // AAC-LC 48 kHz stereo: ADTS (bez konfigurácie) aj ASC (0x11 0x90) dekóduje vlastný dekodér
        for konf in [&[][..], &[0x11, 0x90]] {
            assert!(AacDekoder::novy(konf, parametre(2)).is_ok(), "{konf:?}");
            assert!(AacDekoder::novy_latm(konf, parametre(2)).is_ok(), "{konf:?}");
        }
        // HE-AAC (explicitné SBR, SBR_OVERENE): vlastný dekodér, výstup na frekvencii SBR
        let he = KonfiguraciaAac {
            sbr: Some(48_000),
            ..konfiguracia_adts(&ParametreZvuku { frekvencia: 24_000, ..parametre(2) }).unwrap()
        }
        .na_asc();
        let d = AacDekoder::novy(&he, ParametreZvuku { frekvencia: 24_000, ..parametre(2) }).unwrap();
        assert_eq!((d.parametre().frekvencia, d.parametre().kanalov), (48_000, 2));
        // poškodená konfigurácia a PCE (0 kanálov) → MimoRozsahu, prehrávanie skúsi vonkajší dekodér
        for konf in [&[0x11][..], &[0x11, 0x80]] {
            let e = AacDekoder::novy(konf, parametre(2)).unwrap_err();
            assert!(matches!(e, Chyba::MimoRozsahu(_)) && e.to_string().contains("AAC"), "{konf:?}: {e}");
        }
        let p7 = ParametreZvuku { kanalov: 7, ..parametre(2) };
        assert!(matches!(AacDekoder::novy(&[], p7), Err(Chyba::MimoRozsahu(_))));
        // 96 kHz: pásma z úplného N2203 (H22, 1894608) → vlastný dekodér; 7,35 kHz: pásma v zdroji nie sú
        let p96 = ParametreZvuku { frekvencia: 96_000, ..parametre(2) };
        assert!(AacDekoder::novy(&[], p96).is_ok());
        let p7 = ParametreZvuku { frekvencia: 7_350, ..parametre(2) };
        assert!(matches!(AacDekoder::novy(&[], p7), Err(Chyba::MimoRozsahu(_))));
    }

    /// H146: zmiešanie AAC na stereo pred bankou filtrov len s voľbou `VolbyZvuku::aac_pred_bankou` (KLÍČ ju
    /// zapína len na X96) a len pri AAC-LC s viac ako 2 kanálmi bez SBR – inak po banke v prevodníku ako doteraz.
    #[test]
    fn zmiesanie_pred_bankou_len_s_volbou() {
        use crate::hdmi::{CestaZvuku, VolbyZvuku};
        use crate::prehravanie::vystup_zvuku;
        use crate::r5::{FormatVzoriekHdmi, SchopnostiHdmi};
        use crate::stopa::{Kodek, Stopa};
        let sch = SchopnostiHdmi {
            formaty: vec![FormatVzoriekHdmi::S32Le],
            max_kanalov: 2,
            frekvencie: vec![],
            max_bitov: 24,
            priechod_ac3: false,
            priechod_eac3: false,
            oneskorenie_tv_ns: None,
        };
        // (kanály, frekvencia, voľba, zmiešanie v dekodéri, kanálov z dekodéra)
        for (kanalov, frekvencia, volba, v_dekoderi, vystupnych) in [
            (6, 48_000, false, false, 6),
            (6, 48_000, true, true, 2),
            (5, 44_100, true, true, 2),
            // stereo zdroj: nezmiešava sa
            (2, 48_000, true, false, 2),
            // 24 kHz: implicitné SBR (HE-AAC) – SBR spracúva časový signál kanála, len po banke
            (6, 24_000, true, false, 6),
        ] {
            let mut s =
                Stopa::nova(1, Kodek::Aac, orchidea_jadro::Zlomok::novy(1, u64::from(frekvencia)).unwrap());
            s.zvuk = Some(ParametreZvuku { frekvencia, ..parametre(kanalov) });
            let volby = VolbyZvuku { aac_pred_bankou: volba, ..VolbyZvuku::default() };
            let (p, d) = vystup_zvuku(&s, &sch, volby, None).unwrap();
            let d = d.unwrap();
            let pripad = (kanalov, frekvencia, volba);
            assert_eq!(p.zmiesava_dekoder(), v_dekoderi, "{pripad:?}");
            assert_eq!(d.parametre().kanalov, vystupnych, "{pripad:?}");
            assert_eq!(p.cesta() == CestaZvuku::ZmiesanieNaStereo, kanalov > 2, "{pripad:?}");
        }
        // priamo: koeficienty pre iný počet kanálov alebo stereo – nie
        let mut d = AacDekoder::novy(&[], parametre(6)).unwrap();
        assert!(!d.zmiesavaj_na_stereo(&[[1.0, 0.0]; 5]));
        assert!(d.zmiesavaj_na_stereo(&[[0.5, 0.5]; 6]));
        assert_eq!(d.parametre().rozlozenie, RozlozenieKanalov::STEREO);
        assert!(!AacDekoder::novy(&[], parametre(2)).unwrap().zmiesavaj_na_stereo(&[[1.0, 0.0], [0.0, 1.0]]));
    }

    /// Mono HE-AAC: výstup 2 kanály (implicitné PS) a frekvencia SBR;
    /// ADTS sa ďalej overuje proti frekvencii jadra.
    #[test]
    fn mono_he_aac_dava_stereo() {
        let p = ParametreZvuku { frekvencia: 24_000, ..parametre(1) };
        let konf = KonfiguraciaAac { sbr: Some(48_000), ..konfiguracia_adts(&p).unwrap() };
        let d = AacDekoder::s_dekoderom(DekoderAac::novy_vratane_sbr(konf).unwrap(), p, Rezim::Adts).unwrap();
        let v = d.parametre();
        assert_eq!((v.frekvencia, v.kanalov, d.frekvencia_jadra), (48_000, 2, 24_000));
        assert_eq!(v.rozlozenie, RozlozenieKanalov::predvolene(2).unwrap());
        // predbeh podľa jadra: 2 rámce po 1024 vzoriek pri 24 kHz
        assert_eq!(d.predbeh_ns(), 2 * 1024 * 1_000_000_000 / 24_000);
    }

    /// Implicitné SBR: dvojbajtové ASC s jadrom do 24 kHz → HE-AAC (mono s PS → stereo); 44,1 kHz, dlhšie ASC
    /// (výslovná signalizácia) alebo iný profil nie.
    #[test]
    fn implicitne_sbr_v_asc() {
        // AAC-LC (2), index 6 (24 kHz), 1 kanál: 00010 0110 0001 000
        let asc = [0x13, 0x08];
        let k = implicitne_sbr(z_asc(&asc).unwrap(), &asc);
        assert_eq!((k.frekvencia, k.sbr), (24_000, Some(48_000)));
        let d = AacDekoder::novy(&asc, ParametreZvuku { frekvencia: 24_000, ..parametre(1) }).unwrap();
        assert_eq!((d.parametre().frekvencia, d.parametre().kanalov), (48_000, 2));
        // 44,1 kHz (index 4): 00010 0100 0010 000
        let asc44 = [0x12, 0x10];
        assert_eq!(implicitne_sbr(z_asc(&asc44).unwrap(), &asc44).sbr, None);
        // výslovne bez SBR: rovnaké jadro + 0x2B7, typ 5, sbrPresentFlag 0
        let mut dlhe = asc.to_vec();
        dlhe.extend_from_slice(&[0x56, 0xE5, 0x00]);
        let kd = z_asc(&dlhe).unwrap();
        assert_eq!(implicitne_sbr(kd, &dlhe).sbr, None);
    }

    /// **A Fable 206:** počet kanálov dáva `AudioSpecificConfig`, nie kontajner – záznam vzorky MP4 so šablónou
    /// `channelcount = 2` pri mono a 5.1 (\[F\] FFmpeg-om zapísané fMP4 s prepísaným poľom: každý paket „AAC: 1
    /// kanálov, stopa má 2“, film ticho). Tichý rámec mono (SCE bez spektra) sa dekóduje ako 1 kanál; ADTS (bez
    /// konfigurácie) ide ďalej podľa stopy a PS (mono HE-AAC) dáva 2 kanály.
    #[test]
    fn kanaly_z_konfiguracie_nie_z_kontajnera() {
        let predvolene = |n: u8| RozlozenieKanalov::predvolene(n).unwrap();
        // AAC-LC 48 kHz: mono 0x11 0x88, stereo 0x11 0x90, 5.1 0x11 0xB0; (konfigurácia, kanály kontajnera, výstup)
        for (asc, kontajner, vystup) in [
            ([0x11, 0x88], 2u8, 1u8),
            ([0x11, 0x88], 1, 1),
            ([0x11, 0xB0], 2, 6),
            ([0x11, 0x90], 6, 2),
            ([0x11, 0x90], 2, 2),
        ] {
            let d = AacDekoder::novy(&asc, parametre(kontajner)).unwrap();
            assert_eq!(
                (d.parametre().kanalov, d.parametre().rozlozenie),
                (vystup, predvolene(vystup)),
                "{asc:?}"
            );
            let d = AacDekoder::novy_latm(&asc, parametre(kontajner)).unwrap();
            assert_eq!(d.parametre().kanalov, vystup, "LATM {asc:?}");
        }
        // mono so záznamom vzorky „2 kanály“: rámec SCE (značka 0, bez spektra) a ID_END sa dekóduje – 1024 vzoriek
        let mut d = AacDekoder::novy(&[0x11, 0x88], parametre(2)).unwrap();
        let p = Paket { data: vec![0x00, 0x00, 0x00, 0x07], ..Paket::default() };
        let mut blok = BlokZvuku::f32(48_000, RozlozenieKanalov::STEREO);
        d.dekoduj(&p, &mut blok).unwrap();
        assert_eq!((blok.ramcov, blok.rozlozenie, blok.frekvencia), (1024, predvolene(1), 48_000));
        blok.over().unwrap();
        // výstup HDMI sa otvára podľa dekodéra (mono → televízor dostane stereo ako pri každej mono stope)
        use crate::prehravanie::vystup_zvuku;
        use crate::r5::{FormatVzoriekHdmi, SchopnostiHdmi};
        use crate::stopa::{Kodek, Stopa};
        let mut s = Stopa::nova(1, Kodek::Aac, orchidea_jadro::Zlomok::novy(1, 48_000).unwrap());
        s.zvuk = Some(parametre(2));
        s.konfiguracia = vec![0x11, 0xB0];
        let sch = SchopnostiHdmi {
            formaty: vec![FormatVzoriekHdmi::S32Le],
            max_kanalov: 2,
            frekvencie: vec![48_000],
            max_bitov: 24,
            priechod_ac3: false,
            priechod_eac3: false,
            oneskorenie_tv_ns: None,
        };
        let (prevodnik, d) = vystup_zvuku(&s, &sch, crate::hdmi::VolbyZvuku::default(), None).unwrap();
        assert_eq!(d.unwrap().parametre().kanalov, 6, "5.1 so záznamom vzorky „2 kanály“");
        assert_eq!(prevodnik.cesta(), crate::hdmi::CestaZvuku::ZmiesanieNaStereo);
        // ADTS (konfigurácia zo stopy) a mono HE-AAC s PS bez zmeny
        assert_eq!(AacDekoder::novy(&[], parametre(6)).unwrap().parametre().kanalov, 6);
        let he = [0x13, 0x08];
        let d = AacDekoder::novy(&he, ParametreZvuku { frekvencia: 24_000, ..parametre(1) }).unwrap();
        assert_eq!((d.parametre().frekvencia, d.parametre().kanalov), (48_000, 2));
    }

    /// A Fable zvuk: AAC-LC 24 kHz výslovne bez SBR a televízor len so 44,1 a 48 kHz – výstup 48 kHz bankou QMF
    /// (predtým „televízor neprijme 24000 Hz“ a film bez zvuku); televízor, ktorý 24 kHz berie, dostane 24 kHz.
    #[test]
    fn lc_24_khz_na_tv_bez_24_khz() {
        use crate::prehravanie::vystup_zvuku;
        use crate::r5::{FormatVzoriekHdmi, SchopnostiHdmi};
        use crate::stopa::{Kodek, Stopa};
        let asc = [0x13, 0x10, 0x56, 0xE5, 0x00];
        assert_eq!(z_asc(&asc).unwrap().sbr, None);
        let mut s = Stopa::nova(1, Kodek::Aac, orchidea_jadro::Zlomok::novy(1, 24_000).unwrap());
        s.zvuk = Some(ParametreZvuku { frekvencia: 24_000, ..parametre(2) });
        s.konfiguracia = asc.to_vec();
        for (frekvencie, vystup) in
            [(vec![44_100, 48_000], 48_000), (vec![24_000, 48_000], 24_000), (vec![], 24_000)]
        {
            let sch = SchopnostiHdmi {
                formaty: vec![FormatVzoriekHdmi::S32Le],
                max_kanalov: 2,
                frekvencie,
                max_bitov: 24,
                priechod_ac3: false,
                priechod_eac3: false,
                oneskorenie_tv_ns: None,
            };
            let (_, d) = vystup_zvuku(&s, &sch, crate::hdmi::VolbyZvuku::default(), None).unwrap();
            assert_eq!(d.unwrap().parametre().frekvencia, vystup);
        }
        // 44,1 kHz jadro alebo už s SBR: nie
        assert!(AacDekoder::novy_s_dvojnasobkom(&[0x12, 0x10], parametre(2)).is_none());
    }

    #[test]
    fn konfiguracia_zo_stopy() {
        let k = konfiguracia_adts(&parametre(8)).unwrap();
        assert_eq!((k.typ_objektu, k.index_frekvencie, k.konfiguracia_kanalov), (AOT_LC, 3, 7));
        let p = ParametreZvuku { frekvencia: 50_000, ..parametre(2) };
        assert_eq!(konfiguracia_adts(&p).unwrap().index_frekvencie, 15);
    }
}

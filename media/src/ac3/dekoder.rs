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
//!
//! **H228 – E-AC-3** (ATSC A/52 príloha E): paket = nezávislé rámce programu 0 (substreamid 0) a ich závislé podtoky
//! (ako ich skladá `ac3_subor` a vyrezávanie z MPEG-TS; pri 1–3 blokoch v rámci aj viac rámcov za sebou). Iné
//! programy (nezávislé podtoky substreamid > 0) sa preskočia (§3.8.3). **Závislé podtoky** sa dekódujú len pri
//! výstupe s viac ako 6 kanálmi (§3.8.2: pri 5.1 a menej len podtok 0 – obsahuje zmiešanie 5.1): kanály podtoku
//! (`chanmap`, inak acmod a lfeon) nahradia rovnaké umiestnenia podtoku 0 a pridajú nové (7.1: Lrs/Rrs → zadné).
//! Dynamický rozsah úplného zmiešania (§3.8.5): dynrng podtoku 0 sa ignoruje, všetky podtoky použijú kódy
//! posledného závislého podtoku (ten sa preto dekóduje prvý).
//! Zmiešanie na stereo pred IMDCT a do rozloženia výstupu je to isté ako pri AC-3.
//!
//! **H332 – zmiešanie úrovňami toku:** pri výstupe stereo sa rámec s 3 a viac kanálmi plnej šírky mieša **LoRo
//! úrovňami zo svojho BSI** ([`super::koeficienty_stereo_toku`]: `cmixlev`/`surmixlev`, pri alternatívnej syntaxi
//! a E-AC-3 `lorocmixlev`/`lorosurmixlev`) – predtým vždy stred aj zadné −3 dB (ITU-R BS.775), hoci tok často žiada
//! zadné −6 dB a stred −4,5 dB (zadné boli o 3 dB silnejšie, než určil autor zvuku). **Kompresia dynamiky**
//! (`dynrng`) sa riadi voľbou prehrávača ([`DekoderZvuku::kompresia_dynamiky`]).

use super::eac3::umiestnenia_kanalov;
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

/// H232 (R211): najviac rámcov v pakete E-AC-3 – 6 nezávislých rámcov po 1 bloku × 8 programov × (1 + 8 závislých
/// podtokov) = 432; viac je poškodený paket (8 B rámec by inak vyhradil 1536 vzoriek na kanál).
const NAJVIAC_RAMCOV_EAC3: usize = 512;
/// H232 (R211): najviac vzoriek programu 0 v pakete E-AC-3 (bežne 1536 – rezerva 8×).
const NAJVIAC_VZORIEK_EAC3: usize = 8 * 1536;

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
    /// H228: dekodéry závislých podtokov E-AC-3 (substreamid 0–7) – vlastné prekrytie kanálov.
    zavisle: Vec<DekoderAc3>,
    /// H232: kanály rámca AC-3 v poradí toku – pamäť sa používa znova.
    kanaly: Vec<Vec<f32>>,
}

impl Ac3Dekoder {
    /// H228: dekodér podtoku 0 (štatistika, voľby rozhodcu).
    pub fn dekoder_ac3(&mut self) -> &mut DekoderAc3 {
        &mut self.dekoder
    }

    /// H228: voľby rozhodcu pre všetky podtoky – bez ditheru, dynamický rozsah.
    pub fn volby(&mut self, bez_ditheru: bool, dynrng: bool) {
        for d in std::iter::once(&mut self.dekoder).chain(self.zavisle.iter_mut()) {
            d.bez_ditheru = bez_ditheru;
            d.dynrng = dynrng;
        }
    }
}

impl Ac3Dekoder {
    pub fn novy(parametre: ParametreZvuku) -> Vysledok<Ac3Dekoder> {
        // H228: E-AC-3 aj polovičné vzorkovania (tabuľka E2.3) a 7.1 (závislé podtoky)
        if ![16_000, 22_050, 24_000, 32_000, 44_100, 48_000].contains(&parametre.frekvencia)
            || !(1..=8).contains(&parametre.kanalov)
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
            zavisle: Vec::new(),
            kanaly: Vec::new(),
        })
    }

    /// **H228:** paket E-AC-3 – rámce nezávislého podtoku 0 za sebou (každý so svojimi závislými podtokmi).
    fn dekoduj_eac3(&mut self, paket: &Paket, vystup: &mut BlokZvuku) -> Vysledok<()> {
        let d = &paket.data;
        // rámce paketu: (poloha, hlavička)
        let mut ramce = Vec::new();
        let mut p = 0;
        while p < d.len() {
            if ramce.len() >= NAJVIAC_RAMCOV_EAC3 {
                return Err(Chyba::Limit("E-AC-3: priveľa rámcov v pakete".into()));
            }
            let h =
                Hlavicka::z_bajtov(&d[p..]).ok_or_else(|| Chyba::PoskodeneData("E-AC-3: hlavička".into()))?;
            if p + h.dlzka > d.len() {
                return Err(Chyba::PoskodeneData("E-AC-3: neúplný rámec v pakete".into()));
            }
            ramce.push((p, h));
            p += h.dlzka;
        }
        // nezávislé rámce programu 0 a ich závislé podtoky (iné programy sa preskočia – §3.8.3)
        let mut program0 = false;
        let mut skupiny: Vec<(usize, Vec<usize>)> = Vec::new(); // (index rámca, závislé)
        for (i, (_, h)) in ramce.iter().enumerate() {
            let e =
                h.eac3.ok_or_else(|| Chyba::PoskodeneData("E-AC-3: AC-3 rámec v pakete E-AC-3".into()))?;
            if e.frekvencia != self.parametre.frekvencia {
                return Err(Chyba::PoskodeneData("E-AC-3: frekvencia rámca nesedí so stopou".into()));
            }
            if !e.zavisly() {
                program0 = e.substreamid == 0;
                if program0 {
                    skupiny.push((i, Vec::new()));
                }
            } else if program0 && let Some(g) = skupiny.last_mut() {
                g.1.push(i);
            }
        }
        let ramcov: usize = skupiny.iter().map(|(i, _)| ramce[*i].1.vzoriek()).sum();
        if ramcov == 0 {
            return Err(Chyba::PoskodeneData("E-AC-3: paket bez programu 0".into()));
        }
        if ramcov > NAJVIAC_VZORIEK_EAC3 {
            return Err(Chyba::Limit(format!("E-AC-3: {ramcov} vzoriek v pakete")));
        }
        let mut data = match std::mem::replace(&mut vystup.vzorky, VzorkyZvuku::F32(Vec::new())) {
            VzorkyZvuku::F32(d) => d,
            VzorkyZvuku::Cele { .. } => Vec::new(),
        };
        data.clear();
        let rozlozenie_vystupu;
        let mut poloha = 0;
        if let Some(z) = &mut self.stereo {
            // stereo: len podtok 0 (§3.8.2), zmiešanie pred IMDCT ako AC-3
            data.resize(2 * ramcov, 0.0);
            for (i, _) in &skupiny {
                let (q, h) = ramce[*i];
                let r = h.rozlozenie();
                if r != z.rozlozenie {
                    z.koeficienty =
                        crate::hdmi::zmiesanie_stereo(r).iter().map(|k| [k[0] as f32, k[1] as f32]).collect();
                    z.rozlozenie = r;
                }
                let n = h.vzoriek();
                self.zmiesane.resize(2 * n, 0.0);
                self.dekoder.dekoduj_ramec_stereo(&d[q..q + h.dlzka], &z.koeficienty, &mut self.zmiesane)?;
                data[poloha..poloha + n].copy_from_slice(&self.zmiesane[..n]);
                data[ramcov + poloha..ramcov + poloha + n].copy_from_slice(&self.zmiesane[n..]);
                poloha += n;
            }
            rozlozenie_vystupu = RozlozenieKanalov::STEREO;
        } else {
            let ciel = self.parametre.rozlozenie;
            let kanalov = self.kanalov;
            let viac_ako_51 = kanalov > 6;
            data.resize(kanalov * ramcov, 0.0);
            for (i, zavisle) in &skupiny {
                let (q, h) = ramce[*i];
                let n = h.vzoriek();
                // závislé podtoky (len pri výstupe nad 5.1) – posledný prvý: jeho dynrng platí pre všetky (§3.8.5)
                let mut kanaly_zavislych: Vec<(u32, Vec<f32>)> = Vec::new();
                let mut prepis = None;
                if viac_ako_51 {
                    for &j in zavisle.iter().rev() {
                        let (qz, hz) = ramce[j];
                        let id = hz.eac3.map_or(0, |e| e.substreamid as usize);
                        while self.zavisle.len() <= id {
                            let mut z = DekoderAc3::novy();
                            z.bez_ditheru = self.dekoder.bez_ditheru;
                            z.dynrng = self.dekoder.dynrng;
                            self.zavisle.push(z);
                        }
                        let dz = &mut self.zavisle[id];
                        dz.dynrng_prepis = prepis;
                        let k = dz.dekoduj_ramec_toku(&d[qz..qz + hz.dlzka])?;
                        if prepis.is_none() {
                            prepis = Some(dz.dynrng_ramca());
                        }
                        if k.first().is_some_and(|x| x.len() != n) {
                            return Err(Chyba::PoskodeneData(
                                "E-AC-3: závislý podtok má iný počet blokov".into(),
                            ));
                        }
                        for (miesto, kanal) in
                            umiestnenia_kanalov(hz.acmod, hz.lfeon, dz.chanmap()).into_iter().zip(k)
                        {
                            // skorší (nižší) závislý podtok neprepíše kanál neskoršieho
                            if miesto != 0 && !kanaly_zavislych.iter().any(|(m, _)| *m == miesto) {
                                kanaly_zavislych.push((miesto, kanal));
                            }
                        }
                    }
                }
                self.dekoder.dynrng_prepis = prepis;
                let vysledok = self.dekoder.dekoduj_ramec_toku(&d[q..q + h.dlzka]);
                self.dekoder.dynrng_prepis = None;
                let mut kanaly: Vec<(u32, Vec<f32>)> =
                    umiestnenia_kanalov(h.acmod, h.lfeon, None).into_iter().zip(vysledok?).collect();
                for (miesto, kanal) in kanaly_zavislych {
                    match kanaly.iter_mut().find(|(m, _)| *m == miesto) {
                        Some(x) => x.1 = kanal,
                        None => kanaly.push((miesto, kanal)),
                    }
                }
                kanaly.retain(|(m, _)| *m != 0);
                kanaly.sort_by_key(|(m, _)| *m);
                let zdroj = RozlozenieKanalov(kanaly.iter().fold(0, |a, (m, _)| a | m));
                if self.premapovanie.as_ref().is_none_or(|(r, _)| *r != zdroj) {
                    self.premapovanie = Some((zdroj, zmiesanie_na(zdroj, ciel)));
                }
                let clenov = self.premapovanie.as_ref().map_or(&[][..], |(_, c)| c.as_slice());
                for &(z, c, k) in clenov {
                    let (Some((_, vstup)), Some(von)) =
                        (kanaly.get(z), data.get_mut(c * ramcov + poloha..c * ramcov + poloha + n))
                    else {
                        continue;
                    };
                    for (v, x) in von.iter_mut().zip(vstup) {
                        *v += k * x;
                    }
                }
                poloha += n;
            }
            rozlozenie_vystupu = ciel;
        }
        vystup.frekvencia = self.parametre.frekvencia;
        vystup.rozlozenie = rozlozenie_vystupu;
        vystup.ramcov = ramcov;
        vystup.vzorky = VzorkyZvuku::F32(data);
        orez(vystup, paket.orezat_zaciatok as usize, paket.orezat_koniec as usize);
        Ok(())
    }
}

impl DekoderZvuku for Ac3Dekoder {
    fn parametre(&self) -> &ParametreZvuku {
        &self.parametre
    }

    fn dekoduj(&mut self, paket: &Paket, vystup: &mut BlokZvuku) -> Vysledok<()> {
        let h =
            Hlavicka::z_bajtov(&paket.data).ok_or_else(|| Chyba::PoskodeneData("AC-3: hlavička".into()))?;
        if h.eac3.is_some() {
            return self.dekoduj_eac3(paket, vystup);
        }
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
                // H232: kanály v poradí toku do pamäte dekodéra, výstup do pamäte bloku (bez alokácie v rámci)
                self.dekoder.dekoduj_ramec_do(&paket.data, &mut self.kanaly)?;
                let poradie = h.poradie_vystupu();
                let kanal = |c: usize| poradie.get(c).and_then(|&ch| self.kanaly.get(ch));
                let (zdroj, ciel) = (h.rozlozenie(), self.parametre.rozlozenie);
                let mut data = match std::mem::replace(&mut vystup.vzorky, VzorkyZvuku::F32(Vec::new())) {
                    VzorkyZvuku::F32(d) => d,
                    VzorkyZvuku::Cele { .. } => Vec::new(),
                };
                data.clear();
                data.resize(ramcov * kanalov, 0.0);
                if zdroj == ciel {
                    for k in 0..kanalov {
                        if let Some(x) = kanal(k) {
                            data[k * ramcov..(k + 1) * ramcov].copy_from_slice(x);
                        }
                    }
                } else {
                    // H158 (nález H157 d3): rámec v inom rozložení ako výstup – zmiešanie do rozloženia výstupu
                    if self.premapovanie.as_ref().is_none_or(|(r, _)| *r != zdroj) {
                        self.premapovanie = Some((zdroj, zmiesanie_na(zdroj, ciel)));
                    }
                    let clenov = self.premapovanie.as_ref().map_or(&[][..], |(_, c)| c.as_slice());
                    for &(z, c, k) in clenov {
                        let (Some(vstup), Some(von)) = (kanal(z), data.get_mut(c * ramcov..(c + 1) * ramcov))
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
        self.zavisle.iter_mut().for_each(DekoderAc3::reset);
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
        // H332: rámec s 3 a viac kanálmi plnej šírky sa mieša úrovňami svojho BSI (LoRo, A/52 §7.8.2)
        self.dekoder.miesanie_podla_toku = true;
        true
    }

    /// H332: zosilnenie podľa `dialnorm` – len keď dekodér mieša na stereo (špičky stlmí obmedzovač prevodníka).
    fn hlasitost_tv(&mut self, zapnuta: bool) {
        self.dekoder.hlasitost_tv = zapnuta && self.stereo.is_some();
    }

    fn hlasitost_toku(&self) -> Option<crate::zvuk::HlasitostToku> {
        self.dekoder.hlavicka().map(|_| crate::zvuk::HlasitostToku {
            dialnorm: self.dekoder.urovne_miesania().dialnorm,
            zisk_db: self.dekoder.posledny_zisk_db(),
        })
    }

    /// H332: kompresia dynamiky `dynrng` všetkých podtokov (A/52 §7.7.1).
    fn kompresia_dynamiky(&mut self, zapnuta: bool) {
        self.volby(self.dekoder.bez_ditheru, zapnuta);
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

    /// **H332 (skúška 19. 12. 2026 – „akoby všetky úrovne zvuku boli na rovnakej výške“):** prehrávač predvolene
    /// nechce kompresiu dynamiky z toku (`VolbyZvuku::default`), dekodér ju podľa voľby vypne vo všetkých podtokoch
    /// (aj v tých, ktoré vzniknú neskôr – berú nastavenie podtoku 0) a zmiešanie na stereo zapne úrovne toku.
    #[test]
    fn h332_kompresia_dynamiky_a_urovne_toku_podla_volby() {
        assert!(!crate::hdmi::VolbyZvuku::default().kompresia_dynamiky, "predvolene plná dynamika");
        let parametre = ParametreZvuku { frekvencia: 48_000, kanalov: 6, rozlozenie: R::S5_1, bitov: None };
        let mut d = Ac3Dekoder::novy(parametre).unwrap();
        assert!(
            d.dekoder.dynrng && !d.dekoder.miesanie_podla_toku,
            "knižnica: podľa normy, kým prehrávač nezvolí"
        );
        d.zavisle.push(DekoderAc3::novy());
        d.kompresia_dynamiky(false);
        assert!(!d.dekoder.dynrng && !d.zavisle[0].dynrng);
        d.kompresia_dynamiky(true);
        assert!(d.dekoder.dynrng && d.zavisle[0].dynrng);
        let k = crate::hdmi::zmiesanie_stereo(R::S5_1);
        assert!(d.zmiesavaj_na_stereo(&k));
        assert!(d.dekoder.miesanie_podla_toku);
        assert_eq!(d.parametre().kanalov, 2);
    }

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

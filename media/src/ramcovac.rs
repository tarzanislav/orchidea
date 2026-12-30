//! **Rámce zvuku z tokov MPEG** (transportný aj programový tok): údaje PES sa skladajú za seba a vyrežú sa z nich
//! celé rámce ADTS, LATM, MPEG audio, AC-3 a E-AC-3. Rámec dostane PTS toho PES, v ktorom začína, ďalšie rámce čas
//! dopočítaný presne z počtu vzoriek.

use crate::paket::Paket;
use crate::ramce::{self, HlavickaRamca};
use crate::stopa::{Kodek, ParametreZvuku, Stopa};
use crate::zvuk::RozlozenieKanalov;
use std::collections::VecDeque;

/// Značka začiatku PES v toku rámcov: od bajtu `offset` platí PTS.
#[derive(Debug, Clone, Copy)]
struct Znacka {
    offset: usize,
    pts: Option<i64>,
    pozicia: u64,
}

/// Rozpracovaný tok rámcov jednej stopy.
#[derive(Debug, Default)]
pub(crate) struct Ramcovac {
    tok: Vec<u8>,
    znacky: VecDeque<Znacka>,
    /// PTS základu a vzorky od neho (čas ďalších rámcov sa dopočíta presne z počtu vzoriek).
    zaklad: Option<(i64, u64)>,
    pozicia_ramca: u64,
    /// hlavička posledného rámca (LATM: rámce bez `StreamMuxConfig` ju preberajú)
    posledna: Option<HlavickaRamca>,
}

impl Ramcovac {
    /// Zabudne rozpracované údaje, pamäť ostane. Aj hlavičku LATM: po posune sa čaká na rámec so StreamMuxConfig
    /// (ako dekodér na začiatku prúdu).
    pub fn vynuluj(&mut self) {
        let mut tok = std::mem::take(&mut self.tok);
        tok.clear();
        *self = Ramcovac { tok, ..Ramcovac::default() };
    }

    /// Pridá údaje jedného PES; `false` = tok by prerástol `najviac` bajtov, začalo sa odznova.
    pub fn pridaj(&mut self, data: &[u8], pts: Option<i64>, pozicia: u64, najviac: usize) -> bool {
        let zmesti = self.tok.len() + data.len() <= najviac;
        if !zmesti {
            self.tok.clear();
            self.znacky.clear();
        }
        self.znacky.push_back(Znacka { offset: self.tok.len(), pts, pozicia });
        self.tok.extend_from_slice(data);
        zmesti
    }

    /// Vyreže úplné rámce toku stopy s poradím `i`; `koniec` = koniec súboru (neúplný zvyšok sa zahodí). Doplní
    /// parametre stopy z prvého rámca.
    pub fn vyrez(
        &mut self,
        stopa: &mut Stopa,
        i: usize,
        koniec: bool,
        prerusenie: &mut bool,
        fronta: &mut VecDeque<Paket>,
    ) {
        let kodek = stopa.kodek.clone();
        loop {
            if self.tok.len() < ramce::NAJMENEJ_HLAVICKY {
                break;
            }
            let Some(h) = ramce::hlavicka_toku(&kodek, &self.tok, self.posledna.as_ref()) else {
                // nesynchronizované bajty: preskočí sa k ďalšej platnej hlavičke
                let n = self.tok.len();
                let dalsia = (1..n.saturating_sub(ramce::NAJMENEJ_HLAVICKY - 1)).find(|&k| {
                    ramce::hlavicka_toku(&kodek, &self.tok[k..], self.posledna.as_ref()).is_some()
                });
                let zahodit = dalsia.unwrap_or(n.saturating_sub(ramce::NAJMENEJ_HLAVICKY - 1).max(1));
                self.odstran(zahodit);
                *prerusenie = true;
                continue;
            };
            let mut dlzka = h.dlzka;
            if dlzka > self.tok.len() {
                break;
            }
            // E-AC-3: závislé podtoky (H229: aj nezávislé podtoky iných programov) patria do paketu nezávislého
            // rámca programu 0 – dekodér dostane celý prístupový celok a čas ide len podľa programu 0
            let mut cakaj = false;
            let skladat = matches!(kodek, Kodek::Ac3 | Kodek::Eac3) && !h.zavisly;
            if skladat {
                loop {
                    let zvysok = self.tok.get(dlzka..).unwrap_or(&[]);
                    match ramce::ac3(zvysok) {
                        Some(z) if ramce::pokracovanie_eac3(&z, zvysok) => {
                            if dlzka + z.dlzka > self.tok.len() {
                                cakaj = !koniec;
                                break;
                            }
                            dlzka += z.dlzka;
                        }
                        Some(_) => break,
                        None => {
                            cakaj = self.tok.len() - dlzka < ramce::NAJMENEJ_HLAVICKY && !koniec;
                            break;
                        }
                    }
                }
            }
            if cakaj {
                break;
            }
            let mut paket = self.ramec(stopa, &h, dlzka);
            paket.stopa = i;
            paket.prerusenie = std::mem::take(prerusenie);
            fronta.push_back(paket);
            self.posledna = Some(h);
        }
        if koniec {
            self.tok.clear();
            self.znacky.clear();
        }
    }

    fn ramec(&mut self, stopa: &mut Stopa, h: &HlavickaRamca, dlzka: usize) -> Paket {
        if stopa.zvuk.is_none() {
            stopa.zvuk = Some(ParametreZvuku {
                frekvencia: h.frekvencia,
                kanalov: h.kanalov,
                rozlozenie: h.rozlozenie.unwrap_or(RozlozenieKanalov(0)),
                bitov: None,
            });
            if let Kodek::MpegAudio { vrstva: 0 } = stopa.kodek {
                stopa.kodek = Kodek::MpegAudio { vrstva: h.vrstva };
            }
        }
        // LATM: AudioSpecificConfig z prvej StreamMuxConfig – dekodér podľa nej pozná HE-AAC už pri otvorení
        if stopa.kodek == Kodek::AacLatm && stopa.konfiguracia.is_empty() {
            let k = self.tok.get(..dlzka).and_then(orchidea_aac_dekoder::latm::konfiguracia_loas);
            if let Some(Ok(k)) = k {
                stopa.konfiguracia = k.asc.na_asc();
            }
        }
        // značky PES, ktoré začínajú najneskôr na začiatku rámca: posledná určí čas rámca
        let mut znacka = None;
        while self.znacky.front().is_some_and(|z| z.offset == 0) {
            znacka = self.znacky.pop_front();
        }
        if let Some(z) = znacka {
            self.pozicia_ramca = z.pozicia;
            if let Some(p) = z.pts {
                self.zaklad = Some((p, 0));
            }
        }
        let f = h.frekvencia.max(1) as i128;
        let tik = |(p, n): (i64, u64)| p.saturating_add(((n as i128 * 90_000 + f / 2) / f) as i64);
        let (pts, trvanie) = match self.zaklad {
            Some(z) => {
                let a = tik(z);
                let b = tik((z.0, z.1 + h.vzoriek as u64));
                self.zaklad = Some((z.0, z.1 + h.vzoriek as u64));
                (Some(a), Some(b - a))
            }
            None => (None, Some(((h.vzoriek as i128 * 90_000 + f / 2) / f) as i64)),
        };
        let data = self.tok[..dlzka].to_vec();
        let pozicia = self.pozicia_ramca;
        self.odstran(dlzka);
        Paket { data, pts, dts: pts, trvanie, klucovy: true, pozicia, ..Paket::default() }
    }

    fn odstran(&mut self, n: usize) {
        let n = n.min(self.tok.len());
        self.tok.drain(..n);
        // značka vnútri odstránených bajtov patrí ďalšiemu rámcu, ktorý začína v jej PES (posun na 0)
        for z in &mut self.znacky {
            z.offset = z.offset.saturating_sub(n);
        }
    }
}

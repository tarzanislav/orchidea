//! Dekodér toku HEVC Main 8-bit: jednotky NAL → obrazy v poradí zobrazenia. Správa obrazov je spoločná
//! s hardvérovou cestou (`orchidea_hevc::SpravaObrazov`); každý obraz sa overí odtlačkom MD5 zo SEI, ak ho tok má.

use super::obraz::{ObrazPasov, Vzorka, Zdroj};
use super::riadky;
use super::syntax::{DekoderRezu, DekodovanyObraz, ReferencieRezu, StavObrazu};
use super::transformacia::FaktorySkalovania;
use crate::etapy::{self, Etapa};
use crate::filtre::{PohybBloku, RezFiltra};
use crate::geometria::Geometria;
use crate::vzorka::TypVzorky;
use orchidea_hevc::nal::typ;
use orchidea_hevc::obrazy::Udalost;
use orchidea_hevc::sei::{self, OdtlacokObrazu};
use orchidea_hevc::{
    HlavickaNal, HlavickaRezu, Pps, Sady, SpravaObrazov, Sps, ochranne_bajty, rbsp, zaciatky_podprudov,
};
use orchidea_jadro::{Chyba, Vysledok};
use std::collections::HashMap;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

pub use crate::statistika::Statistika;

/// Segment rezu pripravený na dekódovanie: hlavička, dáta (RBSP) a referencie.
struct SegmentUlohy {
    rez: HlavickaRezu,
    data: Vec<u8>,
    /// začiatky podprúdov 1, 2, … v `data` podľa vstupných bodov (dlaždice, riadky WPP)
    podprudy: Vec<usize>,
    refs: ReferencieRezu,
    kol: Option<Arc<DekodovanyObraz>>,
}

/// Rozbieraný obraz (hlavné vlákno zbiera segmenty rezov, kým obraz neskončí).
struct Aktualny {
    ciel: Arc<DekodovanyObraz>,
    sps: Arc<Sps>,
    pps: Arc<Pps>,
    geometria: Arc<Geometria>,
    faktory: Option<Arc<FaktorySkalovania>>,
    odtlacky: Vec<OdtlacokObrazu>,
    poradie: usize,
    /// stručný opis segmentov rezov (pre ladenie)
    opis: Vec<String>,
    segmenty: Vec<SegmentUlohy>,
    /// referenčné obrazy (id v DPB) použité v rezoch obrazu – poradie = číslo obrazu v mape pohybu filtra
    referencie: Vec<u32>,
}

/// Dekódovanie jedného obrazu – beží v pracovnom vlákne (pri jednom vlákne priamo).
struct Uloha {
    ciel: Arc<DekodovanyObraz>,
    segmenty: Vec<SegmentUlohy>,
    sps: Arc<Sps>,
    pps: Arc<Pps>,
    geometria: Arc<Geometria>,
    faktory: Option<Arc<FaktorySkalovania>>,
    odtlacky: Vec<OdtlacokObrazu>,
    poradie: usize,
    opis: Vec<String>,
    overovat: bool,
    /// súbežné riadky CTB v obraze (1 = sekvenčne; riadky.rs)
    riadkov: usize,
    /// odblokovanie a SAO hneď po CTB (pokus v2), inak po riadkoch CTB
    filtre_po_ctb: bool,
}

/// Spoločné pre hlavné a pracovné vlákna: štatistika a počet dokončených úloh.
#[derive(Default)]
struct Spolocne {
    statistika: Mutex<Statistika>,
    dokoncene: Mutex<usize>,
    zmena: Condvar,
    /// rozpracované a čakajúce obrazy sa zrušia (dekodér sa zahadzuje – reset, koniec prehrávania)
    zrusene: Arc<AtomicBool>,
}

fn zamkni<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Pracovné vlákna dekódovania obrazov (súbežnosť po obrazoch).
struct Vlakna {
    odoslat: Option<SyncSender<Uloha>>,
    vlakna: Vec<JoinHandle<()>>,
}

impl Drop for Vlakna {
    fn drop(&mut self) {
        self.odoslat = None;
        for v in self.vlakna.drain(..) {
            let _ = v.join();
        }
    }
}

/// Softvérový dekodér HEVC.
///
/// **Súbežnosť po obrazoch:** hlavné vlákno rozoberá jednotky NAL, hlavičky rezov a spravuje pamäť obrazov;
/// každý obraz sa dekóduje v pracovnom vlákne. Obraz sa zverejňuje po riadkoch CTB (aj s filtrami v slučke)
/// a ďalší obraz, ktorý ho má ako referenciu, môže bežať súčasne – čaká len na riadky, ktoré naozaj číta.
/// Úlohy sa berú v poradí dekódovania a každá čaká len na skoršie, takže najstaršia rozpracovaná úloha vždy
/// pokračuje (nikdy sa nezasekne). Výsledok je bitovo rovnaký pri ľubovoľnom počte vlákien.
#[allow(missing_debug_implementations)]
pub struct Dekoder {
    sady: Sady,
    sprava: SpravaObrazov,
    dpb: HashMap<u32, Arc<DekodovanyObraz>>,
    aktualny: Option<Aktualny>,
    nezavisla: Option<HlavickaRezu>,
    cakajuce_odtlacky: Vec<OdtlacokObrazu>,
    preskakuje: bool,
    /// obrazy pred prvým IRAP sa preskočia (prehrávanie od stredu toku, po [`Dekoder::reset`])
    cakat_na_irap: bool,
    /// značka paketu práve spracúvanej jednotky NAL ([`Dekoder::nal_s_id`])
    id_paketu: Option<u64>,
    /// nedekódovať obrazy, na ktoré sa nič neodkazuje ([`Dekoder::preskakuj_nereferencne`])
    preskakovat_nereferencne: bool,
    /// dekódovať len obrazy IRAP a každý hneď vydať ([`Dekoder::len_irap`])
    len_irap: bool,
    vystup: Vec<Arc<DekodovanyObraz>>,
    geometria: Option<(Pps, Sps, Arc<Geometria>)>,
    faktory: Option<(Pps, Sps, Arc<FaktorySkalovania>)>,
    /// stav obrazu na opätovné použitie pri dekódovaní v tomto vlákne (chladný systém – bez alokácií na obraz)
    rezerva_stavu: Option<StavObrazu>,
    spolocne: Arc<Spolocne>,
    vlakien: usize,
    vlakna: Option<Vlakna>,
    odoslane: usize,
    /// bitová hĺbka jasu a farby aktuálnej sekvencie (aj pre chýbajúce referenčné obrazy)
    hlbky: (u32, u32),
    /// overovať odtlačky MD5 zo SEI (skúšky); pri prehrávaní sa vypne a ušetrí sa práca
    pub overovat_odtlacky: bool,
    /// výsledky overenia – úplné po [`Dekoder::koniec`]; priebežne [`Dekoder::statistika_teraz`]
    pub statistika: Statistika,
}

impl Default for Dekoder {
    fn default() -> Self {
        Self::novy()
    }
}

/// Zahodenie dekodéra (reset, koniec prehrávania) nečaká na dokončenie rozpracovaných obrazov – zruší ich a vlákna
/// skončia hneď po aktuálnom CTB.
impl Drop for Dekoder {
    fn drop(&mut self) {
        self.zrus_rozpracovane();
    }
}

fn nepodporovane(t: impl Into<String>) -> Chyba {
    Chyba::MimoRozsahu(format!("HEVC dekodér: mimo profilu Main / Main 10: {}", t.into()))
}

/// Najviac bodov jasu v obraze (H.265 tab. A.8, MaxLumaPs úrovní 5, 5.1 a 5.2 – napr. 4096 × 2176). Väčší obraz
/// (aj z poškodeného SPS) dekodér odmietne chybou; predtým si vyžiadal pamäť pre 16384 × 16384 a proces skončil
/// (H314 D3).
const NAJVIAC_BODOV: u64 = 8_912_896;

/// Overí, že tok používa len nástroje profilu Main 8-bit 4:2:0.
fn over_profil(sps: &Sps, pps: &Pps) -> Vysledok<()> {
    if sps.chroma_format_idc != 1 {
        return Err(nepodporovane(format!("chroma_format_idc = {}", sps.chroma_format_idc)));
    }
    // u8: len 8 bitov (Main); u16: 8–10 bitov jasu aj farby, aj rôzne (Main 10)
    let max = if size_of::<Vzorka>() == 1 { 8 } else { 10 };
    if !(8..=max).contains(&sps.bity_jasu) || !(8..=max).contains(&sps.bity_farby) {
        return Err(nepodporovane(format!("bitová hĺbka {}/{}", sps.bity_jasu, sps.bity_farby)));
    }
    let r = &sps.rozsirenie;
    if r.transform_skip_rotation
        || r.transform_skip_context
        || r.implicit_rdpcm
        || r.explicit_rdpcm
        || r.extended_precision_processing
        || r.intra_smoothing_disabled
        || r.high_precision_offsets
        || r.persistent_rice_adaptation
        || r.cabac_bypass_alignment
    {
        return Err(nepodporovane("nástroje rozšírenia rozsahu (RExt) v SPS"));
    }
    if let Some(r) = &pps.rozsirenie
        && (r.log2_max_transform_skip > 2
            || r.cross_component_prediction
            || r.chroma_qp_offset.is_some()
            || r.log2_sao_offset_scale_luma != 0
            || r.log2_sao_offset_scale_chroma != 0)
    {
        return Err(nepodporovane("nástroje rozšírenia rozsahu (RExt) v PPS"));
    }
    Ok(())
}

/// Predvolený počet vlákien dekódovania: **1,5-násobok jadier, najviac 8** (1 jadro → 1; bez vlákien, napr.
/// wasm32-wasip1, sa dekóduje v hlavnom vlákne). Viac obrazov naraz ako jadier vyplní čas, keď vlákno čaká na
/// riadky referencie. Film 1080p, 27. 11., 4 / 6 / 8 vlákien: Odroid C4 (A55) 38,5 / 40,8 / 41,7 obr./s,
/// RPi 3 B+ (A53) 27,1 / **28,6** / 28,0 obr./s – 6 a 8 v rámci šumu, 6 má menej obrazov v pamäti (chladnejšie).
/// Práca sa tým nezväčší – len menej čakania; vlákna nečakajú aktívne.
pub fn predvolene_vlakna() -> usize {
    if cfg!(target_os = "wasi") {
        return 1;
    }
    let jadra = std::thread::available_parallelism().map_or(1, |n| n.get());
    if jadra <= 1 { 1 } else { (jadra + jadra / 2).min(8) }
}

impl Dekoder {
    pub fn novy() -> Dekoder {
        Dekoder {
            sady: Sady::nove(),
            sprava: SpravaObrazov::nova(),
            dpb: HashMap::new(),
            aktualny: None,
            nezavisla: None,
            cakajuce_odtlacky: Vec::new(),
            preskakuje: false,
            cakat_na_irap: false,
            id_paketu: None,
            preskakovat_nereferencne: false,
            len_irap: false,
            vystup: Vec::new(),
            geometria: None,
            faktory: None,
            rezerva_stavu: None,
            spolocne: Arc::new(Spolocne::default()),
            vlakien: predvolene_vlakna(),
            vlakna: None,
            odoslane: 0,
            hlbky: (8, 8),
            overovat_odtlacky: true,
            statistika: Statistika::default(),
        }
    }

    /// Dekodér na prehrávanie: bez overovania odtlačkov MD5; obrazy pred prvým IRAP sa preskočia (vstup do toku
    /// v strede, napr. živé vysielanie – bez sivých obrazov z chýbajúcich referencií).
    pub fn na_prehravanie() -> Dekoder {
        let mut d = Self::novy();
        (d.overovat_odtlacky, d.cakat_na_irap) = (false, true);
        d
    }

    /// Prehrávač nestíha: obrazy, na ktoré sa žiadny iný obraz neodkazuje (sub-layer non-reference – typ `*_N`
    /// v najvyššej časovej podvrstve SPS), sa nedekódujú ani nevydajú. Ostatné obrazy ostanú bitovo presné (na
    /// vynechané sa podľa 8.3.1 a 8.3.2 nič neodkazuje). Pri x265 bez časových podvrstiev ≈ polovica obrazov.
    /// Dá sa zapnúť a vypnúť kedykoľvek (platí od ďalšieho obrazu).
    pub fn preskakuj_nereferencne(&mut self, ano: bool) {
        self.preskakovat_nereferencne = ano;
    }

    /// Najvyšší stupeň chladu: dekódujú sa **len obrazy IRAP** (IDR, CRA, BLA) a každý sa vydá hneď, ako príde
    /// začiatok ďalšieho obrazu (koniec toku podľa 7.4.3.6 – ďalší IRAP začína s NoRaslOutputFlag = 1). Ostatné
    /// obrazy sa zahodia už po hlavičke NAL. Po vypnutí sa ďalšie obrazy preskakujú až po nasledujúci IRAP (ich
    /// referencie sa nedekódovali). Zapnúť a vypnúť kedykoľvek.
    pub fn len_irap(&mut self, ano: bool) {
        if self.len_irap && !ano {
            self.cakat_na_irap = true;
        }
        self.len_irap = ano;
    }

    /// Kópia štatistiky aj počas dekódovania (chyby, preskočené obrazy, odtlačky dokončených obrazov) – úplná je
    /// až po [`Dekoder::koniec`].
    pub fn statistika_teraz(&self) -> Statistika {
        zamkni(&self.spolocne.statistika).clone()
    }

    /// Preskakovať obrazy pred prvým IRAP (predvolene len [`Dekoder::na_prehravanie`]).
    pub fn s_cakanim_na_irap(mut self, ano: bool) -> Dekoder {
        self.cakat_na_irap = ano;
        self
    }

    /// Ako [`Dekoder::nal`], ale obraz, ktorého prvý segment rezu je v tejto jednotke NAL, dostane značku `id`
    /// ([`DekodovanyObraz::id_paketu`]) – prehrávač páruje vydaný obraz s paketom (čas zobrazenia).
    pub fn nal_s_id(&mut self, nal: &[u8], id: u64) -> Vec<Arc<DekodovanyObraz>> {
        self.id_paketu = Some(id);
        let v = self.nal(nal);
        self.id_paketu = None;
        v
    }

    /// Počet vlákien dekódovania (predvolene [`predvolene_vlakna`]; 1 = všetko v hlavnom vlákne).
    pub fn s_vlaknami(mut self, n: usize) -> Dekoder {
        self.vlakien = n.max(1);
        self
    }

    /// Súbežné riadky CTB v jednom obraze: pokus (`pokus.rs`) variant 1 = 2 vlákna na obraz (najviac počet
    /// vlákien), inak 1 (súbežné sú len obrazy).
    fn riadkov_obrazu(&self) -> usize {
        if crate::pokus::variant() == 1 { 2.min(self.vlakien) } else { 1 }
    }

    /// Vlákna na súbežné obrazy (každé s [`Dekoder::riadkov_obrazu`] vláknami riadkov).
    fn vlakien_obrazov(&self) -> usize {
        (self.vlakien / self.riadkov_obrazu()).max(1)
    }

    /// Spracuje jednotku NAL (bez štartovacieho kódu) a vráti obrazy pripravené na výstup (v poradí zobrazenia).
    /// Vrátený obraz sa môže ešte dekódovať – čítanie jeho riadkov počká, kým nie sú hotové.
    pub fn nal(&mut self, nal: &[u8]) -> Vec<Arc<DekodovanyObraz>> {
        if let Err(e) = self.nal_vnutorne(nal) {
            zamkni(&self.spolocne.statistika).chyby.push(e.to_string());
        }
        std::mem::take(&mut self.vystup)
    }

    /// Zruší rozpracované a čakajúce obrazy (rýchly reset): pracovné vlákna ich nedokončia, zostatok sa doplní
    /// strednou hodnotou. Dekodér sa potom už nepoužíva (zavolá sa aj pri jeho zahodení).
    pub fn zrus_rozpracovane(&self) {
        self.spolocne.zrusene.store(true, Ordering::Relaxed);
    }

    /// Koniec toku: dokončí posledný obraz, počká na všetky rozpracované a vydá všetky zostávajúce.
    pub fn koniec(&mut self) -> Vec<Arc<DekodovanyObraz>> {
        self.dokonci_obraz();
        let u = self.sprava.vyprazdni();
        self.udalosti(&u, (0, 0));
        {
            let _m = etapy::meraj(Etapa::CakanieHlavne);
            self.cakaj_na_vsetky();
        }
        self.statistika = zamkni(&self.spolocne.statistika).clone();
        std::mem::take(&mut self.vystup)
    }

    fn cakaj_na_vsetky(&self) {
        let mut n = zamkni(&self.spolocne.dokoncene);
        while *n < self.odoslane {
            n = self.spolocne.zmena.wait(n).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Odovzdá obraz na dekódovanie: pracovnému vláknu, alebo (jedno vlákno, chyba vlákien) dekóduje hneď.
    fn odosli(&mut self, u: Uloha) {
        self.odoslane += 1;
        if self.vlakien_obrazov() > 1 && self.vlakna.is_none() {
            self.vlakna = spusti_vlakna(self.vlakien_obrazov(), &self.spolocne);
        }
        let u = match self.vlakna.as_ref().and_then(|v| v.odoslat.as_ref()) {
            Some(o) => {
                let odoslane = {
                    let _m = etapy::meraj(Etapa::CakanieHlavne);
                    o.send(u)
                };
                match odoslane {
                    Ok(()) => return,
                    Err(e) => e.0,
                }
            }
            None => u,
        };
        vykonaj(u, &mut self.rezerva_stavu, &self.spolocne);
    }

    fn nal_vnutorne(&mut self, nal: &[u8]) -> Vysledok<()> {
        let h = HlavickaNal::citaj(nal)?;
        if h.vrstva != 0 {
            return Ok(());
        }
        match h.typ {
            typ::VPS | typ::SPS | typ::PPS => {
                self.sady.pridaj(&h, &rbsp(&nal[2..]))?;
            }
            typ::PREFIX_SEI | typ::SUFFIX_SEI => {
                let r = rbsp(&nal[2..]);
                for (t, obsah) in sei::spravy(&r)? {
                    if t == sei::ODTLACOK_OBRAZU
                        && let Ok(o) = OdtlacokObrazu::citaj(obsah, 3)
                    {
                        match (h.typ, &mut self.aktualny) {
                            (typ::SUFFIX_SEI, Some(a)) => a.odtlacky.push(o),
                            (typ::SUFFIX_SEI, None) => {}
                            _ => self.cakajuce_odtlacky.push(o),
                        }
                    }
                }
            }
            typ::EOS => {
                self.dokonci_obraz();
                self.sprava.koniec_sekvencie();
            }
            typ::EOB => {
                self.dokonci_obraz();
                let u = self.sprava.koniec_toku();
                self.udalosti(&u, (0, 0));
            }
            typ::AUD => self.dokonci_obraz(),
            t if t <= 9 || (16..=21).contains(&t) => self.rez(h, nal)?,
            _ => {}
        }
        Ok(())
    }

    fn rez(&mut self, h: HlavickaNal, nal: &[u8]) -> Vysledok<()> {
        let data = rbsp(&nal[2..]);
        let prvy = data.first().is_some_and(|b| b & 0x80 != 0);
        if prvy {
            self.dokonci_obraz();
            // režim len IRAP: predošlý obraz sa vydá hneď (koniec toku), ostatné ako IRAP sa zahodia
            if self.len_irap {
                let u = self.sprava.koniec_toku();
                self.udalosti(&u, (0, 0));
                if !h.je_irap() {
                    self.preskakuje = true;
                    zamkni(&self.spolocne.statistika).preskocene_len_irap += 1;
                    return Ok(());
                }
            }
            // vstup do toku: obraz pred prvým IRAP nemá referencie – preskočiť celý (aj jeho ďalšie segmenty)
            if self.cakat_na_irap {
                if !h.je_irap() {
                    self.preskakuje = true;
                    zamkni(&self.spolocne.statistika).preskocene += 1;
                    return Ok(());
                }
                self.cakat_na_irap = false;
            }
        } else if self.preskakuje {
            return Ok(()); // ďalší segment preskočeného obrazu – hlavička sa ani nečíta
        }
        let rez = HlavickaRezu::citaj(&data, h, &self.sady, self.nezavisla.as_ref())?;
        if !rez.zavisly {
            self.nezavisla = Some(rez.clone());
        }
        if prvy {
            let (sps, pps) = self.sady.pre_rez(rez.pps_id)?;
            let (sps, pps) = (sps.clone(), pps.clone());
            // najväčší obraz, na ktorý dekodér vyhradí pamäť: MaxLumaPs úrovní 5 až 5.2 (tab. A.8) – 4096 × 2176;
            // väčší (aj z poškodeného SPS) sa odmietne chybou, nie pádom pri nedostatku pamäte
            if sps.sirka as u64 * sps.vyska as u64 > NAJVIAC_BODOV {
                self.preskakuje = true;
                return Err(nepodporovane(format!(
                    "obraz {} × {} je väčší ako úroveň 5.2",
                    sps.sirka, sps.vyska
                )));
            }
            // SLNR (typ *_N, 7.4.2.2) v najvyššej podvrstve: nikto naň neodkazuje a nemení ani prevTid0Pic (8.3.1)
            if self.preskakovat_nereferencne
                && h.typ <= 14
                && h.typ.is_multiple_of(2)
                && u32::from(h.casova_vrstva) == sps.max_podvrstiev_minus1
            {
                self.preskakuje = true;
                zamkni(&self.spolocne.statistika).preskocene_nereferencne += 1;
                return Ok(());
            }
            let z = self.sprava.zacni_obraz(&rez, &sps)?;
            self.hlbky = (sps.bity_jasu, sps.bity_farby);
            let rozmery = (sps.sirka as usize, sps.vyska as usize);
            self.udalosti(&z.udalosti, rozmery);
            self.preskakuje = z.preskocit;
            if z.preskocit {
                zamkni(&self.spolocne.statistika).preskocene += 1;
                self.cakajuce_odtlacky.clear();
                return Ok(());
            }
            let (sx, sy) = sps.delenie_farby();
            let okno = [
                (sps.okno[0] * sx) as usize,
                (sps.okno[1] * sx) as usize,
                (sps.okno[2] * sy) as usize,
                (sps.okno[3] * sy) as usize,
            ];
            // obraz je v pamäti dekodéra hneď – ďalšie obrazy ho môžu mať ako referenciu už počas dekódovania
            let mut obraz =
                DekodovanyObraz::novy(z.id, z.poc, rozmery.0, rozmery.1, sps.log2_ctb, okno, self.hlbky);
            obraz.id_paketu = self.id_paketu;
            obraz.popis = crate::popis::PopisObrazu::z_vui(sps.vui.as_ref());
            let ciel = Arc::new(obraz);
            self.dpb.insert(z.id, ciel.clone());
            if let Err(e) = over_profil(&sps, &pps) {
                // obraz sa nedekóduje – v pamäti ostane sivý, aby referencie ostali konzistentné
                self.preskakuje = true;
                ciel.dopln();
                let u = self.sprava.ukonci_obraz(&sps);
                self.udalosti(&u, rozmery);
                return Err(e);
            }
            let geometria = self.geometria_pre(&sps, &pps);
            let faktory = self.faktory_pre(&sps, &pps);
            let poradie = {
                let mut s = zamkni(&self.spolocne.statistika);
                s.obrazov += 1;
                s.obrazov - 1
            };
            self.aktualny = Some(Aktualny {
                ciel,
                sps: Arc::new(sps),
                pps: Arc::new(pps),
                geometria,
                faktory,
                odtlacky: std::mem::take(&mut self.cakajuce_odtlacky),
                poradie,
                opis: Vec::new(),
                segmenty: Vec::new(),
                referencie: Vec::new(),
            });
        }
        if self.preskakuje {
            return Ok(());
        }
        let Some(a) = self.aktualny.as_mut() else {
            return Err(Chyba::PoskodeneData("HEVC dekodér: segment rezu bez začiatku obrazu".into()));
        };
        if rez.pps_id != a.pps.id {
            return Err(Chyba::PoskodeneData("HEVC dekodér: rez obrazu s iným PPS".into()));
        }
        // zoznamy referencií
        let zoznamy = self.sprava.zoznamy(&rez)?;
        let mut refs = ReferencieRezu::default();
        for (lx, zoznam) in zoznamy.iter().enumerate() {
            for &id in zoznam {
                let o =
                    self.dpb.get(&id).ok_or_else(|| Chyba::Chybajuce(format!("HEVC: referencia {id}")))?;
                refs.poc[lx].push(o.poc);
                refs.lt[lx].push(self.sprava.je_dlhodoby(id));
                refs.obrazy[lx].push(o.clone());
                // číslo obrazu spoločné pre všetky rezy obrazu (najviac 16 + 16 rôznych)
                let cislo = match a.referencie.iter().position(|&r| r == id) {
                    Some(i) => i,
                    None => {
                        a.referencie.push(id);
                        a.referencie.len() - 1
                    }
                };
                refs.cislo[lx].push(u8::try_from(cislo).unwrap_or(PohybBloku::BEZ - 1));
            }
        }
        let kol = if rez.tmvp && rez.typ != orchidea_hevc::TypRezu::I {
            let lx = if rez.typ == orchidea_hevc::TypRezu::B && !rez.kolokovany_z_l0 { 1 } else { 0 };
            refs.obrazy[lx].get(rez.kolokovany_ref as usize).cloned()
        } else {
            None
        };
        if a.opis.len() < 12 {
            a.opis.push(format!(
                "{:?}{} nal {} adr {} qp {} ref {:?} tmvp {} sao {}{} dbk {}{} cez {} body {} vahy {} merge {}",
                rez.typ,
                if rez.zavisly { "z" } else { "" },
                rez.nal.typ,
                rez.adresa,
                rez.qp,
                rez.aktivne,
                rez.tmvp as u8,
                rez.sao_jas as u8,
                rez.sao_farba as u8,
                rez.odblokovanie_vypnute as u8,
                if rez.beta_div2 != 0 || rez.tc_div2 != 0 { format!("({},{})", rez.beta_div2, rez.tc_div2) } else { String::new() },
                rez.filter_cez_rezy as u8,
                rez.vstupne_body.len(),
                rez.vahy.is_some() as u8,
                rez.max_zlucenie,
            ));
        }
        let podprudy = if rez.vstupne_body.is_empty() {
            Vec::new()
        } else {
            zaciatky_podprudov(rez.dlzka_rbsp, &rez.vstupne_body, &ochranne_bajty(&nal[2..]))
        };
        a.segmenty.push(SegmentUlohy { rez, data, podprudy, refs, kol });
        Ok(())
    }

    fn geometria_pre(&mut self, sps: &Sps, pps: &Pps) -> Arc<Geometria> {
        if let Some((p, s, g)) = &self.geometria
            && p == pps
            && s == sps
        {
            return g.clone();
        }
        let g = Arc::new(Geometria::nova(sps, pps));
        self.geometria = Some((pps.clone(), sps.clone(), g.clone()));
        g
    }

    fn faktory_pre(&mut self, sps: &Sps, pps: &Pps) -> Option<Arc<FaktorySkalovania>> {
        sps.matice.as_ref()?;
        let m = pps.matice.as_ref().or(sps.matice.as_ref())?;
        if let Some((p, s, f)) = &self.faktory
            && p == pps
            && s == sps
        {
            return Some(f.clone());
        }
        let f = Arc::new(FaktorySkalovania::z_matic(m));
        self.faktory = Some((pps.clone(), sps.clone(), f.clone()));
        Some(f)
    }

    fn udalosti(&mut self, udalosti: &[Udalost], rozmery: (usize, usize)) {
        for u in udalosti {
            match *u {
                Udalost::Vytvor { id, poc } => {
                    // chýbajúci referenčný obraz (8.3.3.2): stredná hodnota vzoriek, bez pohybu
                    let o = DekodovanyObraz::novy(id, poc, rozmery.0, rozmery.1, 6, [0; 4], self.hlbky);
                    o.dopln();
                    self.dpb.insert(id, Arc::new(o));
                }
                Udalost::Vystup(id) => {
                    if let Some(o) = self.dpb.get(&id) {
                        self.vystup.push(o.clone());
                    }
                }
                Udalost::Uvolni(id) => {
                    self.dpb.remove(&id);
                }
            }
        }
    }

    /// Koniec obrazu: odovzdá ho na dekódovanie (filtre v slučke a odtlačok sú súčasťou úlohy) a pokračuje
    /// výstupom podľa C.5.2.3.
    fn dokonci_obraz(&mut self) {
        self.nezavisla = None;
        if self.preskakuje {
            self.preskakuje = false;
            return;
        }
        let Some(a) = self.aktualny.take() else { return };
        let sps = a.sps.clone();
        self.odosli(Uloha {
            ciel: a.ciel,
            segmenty: a.segmenty,
            sps: a.sps,
            pps: a.pps,
            geometria: a.geometria,
            faktory: a.faktory,
            odtlacky: a.odtlacky,
            poradie: a.poradie,
            opis: a.opis,
            overovat: self.overovat_odtlacky,
            riadkov: self.riadkov_obrazu(),
            // predvolene (v0) odblokovanie po CTB a SAO v páse; v4 = SAO po riadkoch do nového výstupu (predvolené
            // 5. 12.), v3 = filtre po riadkoch CTB (predvolené do 5. 12.)
            filtre_po_ctb: matches!(crate::pokus::variant(), 0 | 2 | 4),
        });
        let u = self.sprava.ukonci_obraz(&sps);
        self.udalosti(&u, (0, 0));
    }
}

fn spusti_vlakna(n: usize, spolocne: &Arc<Spolocne>) -> Option<Vlakna> {
    let (odoslat, prijat) = sync_channel::<Uloha>(n);
    let prijat: Arc<Mutex<Receiver<Uloha>>> = Arc::new(Mutex::new(prijat));
    let mut vlakna = Vec::with_capacity(n);
    for i in 0..n {
        let (prijat, spolocne) = (prijat.clone(), spolocne.clone());
        let v = std::thread::Builder::new().name(format!("hevc-{i}")).spawn(move || {
            let mut rezerva = None;
            loop {
                // úlohy v poradí dekódovania – každá čaká len na skoršie, ktoré už niekto dekóduje
                let u = {
                    let _m = etapy::meraj(Etapa::Necinnost);
                    zamkni(&prijat).recv()
                };
                match u {
                    Ok(u) => vykonaj(u, &mut rezerva, &spolocne),
                    Err(_) => break,
                }
            }
        });
        match v {
            Ok(v) => vlakna.push(v),
            Err(_) => break,
        }
    }
    (!vlakna.is_empty()).then(|| Vlakna { odoslat: Some(odoslat), vlakna })
}

/// Zaručí zverejnenie celého obrazu a započítanie úlohy aj pri chybe či panike – nikto nesmie čakať naveky.
struct Strazca<'a> {
    ciel: &'a DekodovanyObraz,
    spolocne: &'a Spolocne,
}

impl Drop for Strazca<'_> {
    fn drop(&mut self) {
        self.ciel.dopln();
        *zamkni(&self.spolocne.dokoncene) += 1;
        self.spolocne.zmena.notify_all();
    }
}

/// Dekódovanie obrazu (všetky segmenty rezov, filtre, zverejnenie) a overenie odtlačku.
fn vykonaj(u: Uloha, rezerva: &mut Option<StavObrazu>, spolocne: &Spolocne) {
    let meranie = etapy::meraj(Etapa::Ostatne);
    let strazca = Strazca { ciel: &u.ciel, spolocne };
    let zrusene = || spolocne.zrusene.load(Ordering::Relaxed);
    // zrušený dekodér: čakajúci obraz sa nedekóduje (strážca ho doplní, aby naň nikto nečakal)
    let chyby = if zrusene() {
        Vec::new()
    } else {
        match std::panic::catch_unwind(AssertUnwindSafe(|| dekoduj_obraz(&u, rezerva, &spolocne.zrusene))) {
            Ok(chyby) => chyby,
            Err(_) => {
                *rezerva = None;
                vec![format!("HEVC dekodér: vnútorná chyba pri dekódovaní obrazu POC {}", u.ciel.poc)]
            }
        }
    };
    let chyby = if zrusene() { Vec::new() } else { chyby };
    u.ciel.dopln();
    // odtlačok obrazu (D.3.19): MD5, CRC alebo kontrolný súčet každej zložky
    let zhoda = if u.overovat && !zrusene() {
        let _m = etapy::meraj(Etapa::Odtlacok);
        u.odtlacky.first().map(|o| over_odtlacok(o, &u.ciel.obraz))
    } else {
        None
    };
    let mut s = zamkni(&spolocne.statistika);
    s.chyby.extend(chyby);
    match zhoda {
        Some(true) => s.zhoda += 1,
        Some(false) => {
            s.nezhoda.push((u.poradie, u.ciel.poc));
            if s.opis_nezhody.len() < 2 {
                s.opis_nezhody.push(opis_obrazu(&u));
            }
        }
        None => s.bez_odtlacku += 1,
    }
    drop(s);
    drop(meranie);
    // súčty etáp tohto vlákna do spoločných (pred započítaním úlohy, aby ich koniec() videl)
    etapy::vyprazdni();
    drop(strazca);
}

/// Údaje segmentu rezu pre filtre: posuny, filtrovanie cez rezy a čísla referenčných obrazov.
fn rez_filtra(s: &SegmentUlohy) -> RezFiltra {
    let mut cisla = [[PohybBloku::BEZ; 16]; 2];
    for (c, z) in cisla.iter_mut().zip(&s.refs.cislo) {
        for (c, &z) in c.iter_mut().zip(z) {
            *c = z;
        }
    }
    RezFiltra {
        adresa: s.rez.adresa_rezu,
        cez_rezy: s.rez.filter_cez_rezy,
        beta_div2: s.rez.beta_div2 as i8,
        tc_div2: s.rez.tc_div2 as i8,
        cisla,
    }
}

fn dekoduj_obraz(u: &Uloha, rezerva: &mut Option<StavObrazu>, zrusene: &Arc<AtomicBool>) -> Vec<String> {
    let g = &u.geometria;
    let mut stav = match rezerva.take() {
        Some(mut s) => {
            if s.obnov(g, u.ciel.poc) {
                s
            } else {
                StavObrazu::novy(g, u.ciel.poc)
            }
        }
        None => StavObrazu::novy(g, u.ciel.poc),
    };
    // pásy po riadkoch CTB (claude/hevc-riadky.md); dlaždice menia poradie CTB – jeden pás na celý obraz
    let hlbky = (u.sps.bity_jasu, u.sps.bity_farby);
    stav.zacni(
        u.pps.dlazdice.is_none(),
        hlbky,
        u.filtre_po_ctb && u.riadkov == 1,
        matches!(crate::pokus::variant(), 0 | 4),
        // SAO priamo v páse a zverejnenie pásu bez kópie – predvolené od 5. 12. (A #21 7444532823)
        crate::pokus::variant() == 0,
    );
    stav.info.bitova_hlbka = u.sps.bity_jasu;
    stav.info.cb_qp_offset = u.pps.cb_qp_offset;
    stav.info.cr_qp_offset = u.pps.cr_qp_offset;
    stav.info.cez_dlazdice = u.pps.dlazdice.as_ref().is_none_or(|d| d.filter_cez_dlazdice);
    stav.ciel = Some(u.ciel.clone());
    stav.zrusene = Some(zrusene.clone());
    if u.riadkov > 1
        && let [s] = &u.segmenty[..]
        && riadky::vhodny(g, &u.pps, 1, &s.rez, s.podprudy.len())
    {
        stav.info.rezy.push(rez_filtra(s));
        let p = riadky::Parametre {
            data: &s.data,
            g,
            sps: &u.sps,
            pps: &u.pps,
            h: &s.rez,
            refs: &s.refs,
            kol: s.kol.as_ref().map(|k| &k.kol),
            faktory: u.faktory.as_deref(),
            podprudy: &s.podprudy,
            poc: stav.poc,
            hlbky,
        };
        let chyby = riadky::dekoduj(p, &mut stav, u.riadkov);
        stav.ciel = None;
        *rezerva = Some(stav);
        return chyby;
    }
    let mut rez = stav.vezmi_rez();
    let mut chyby = Vec::new();
    for (i, s) in u.segmenty.iter().enumerate() {
        stav.info.rezy.push(rez_filtra(s));
        let mut d = DekoderRezu::novy(
            &s.data,
            &mut rez,
            &mut stav,
            g,
            &u.sps,
            &u.pps,
            &s.rez,
            &s.refs,
            s.kol.as_ref().map(|k| &k.kol),
            u.faktory.as_deref(),
            i as u16,
            &s.podprudy,
        );
        if let Err(e) = d.dekoduj() {
            chyby.push(e.to_string());
        }
        chyby.extend(d.upozornenia());
    }
    stav.dokonci(rez);
    stav.ciel = None;
    *rezerva = Some(stav);
    chyby
}

fn over_odtlacok(o: &OdtlacokObrazu, obraz: &ObrazPasov) -> bool {
    (0..3).all(|c| {
        let r = &obraz.roviny[c];
        let mut d = Vec::with_capacity(r.sirka * r.vyska);
        for y in 0..r.vyska {
            d.extend_from_slice(r.riadok(y));
        }
        let (w, h) = (r.sirka, r.vyska);
        let hlbka = if c == 0 { obraz.bitova_hlbka } else { obraz.bitova_hlbka_farby };
        match o {
            OdtlacokObrazu::Md5(m) => m.get(c).is_some_and(|x| Vzorka::md5(&d, w, h, w, hlbka) == *x),
            OdtlacokObrazu::Crc(m) => m.get(c).is_some_and(|x| Vzorka::crc(&d, w, h, w, hlbka) == *x),
            OdtlacokObrazu::Kontrolny(m) => m.get(c).is_some_and(|x| Vzorka::sucet(&d, w, h, w, hlbka) == *x),
        }
    })
}

fn opis_obrazu(u: &Uloha) -> String {
    let (sps, pps) = (&u.sps, &u.pps);
    format!(
        "obraz {} POC {} {}×{} CTB {} PPS {} (dlaždice {:?}, wpp {}, závislé {}, pcm {:?}, tskip {}, bypass {}, \
         cip {}, sdh {}, matice {}): {}",
        u.poradie,
        u.ciel.poc,
        sps.sirka,
        sps.vyska,
        1 << sps.log2_ctb,
        pps.id,
        pps.dlazdice.as_ref().map(|d| (d.stlpcov, d.riadkov, d.sirky.is_none(), d.filter_cez_dlazdice)),
        pps.wpp as u8,
        pps.zavisle_rezy as u8,
        sps.pcm.map(|p| (p.log2_min, p.log2_max, p.bez_filtra)),
        pps.transform_skip as u8,
        pps.transquant_bypass as u8,
        pps.obmedzena_intra as u8,
        pps.skryvanie_znamienok as u8,
        sps.matice.is_some() as u8,
        u.opis.join(" | ")
    )
}

impl DekodovanyObraz {
    /// Zapíše orezaný obraz (okno SPS) ako surové YUV 4:2:0 – 8 bitov po bajte, viac bitov po 2 bajtoch (malý
    /// koniec, ako yuv420p10le); počká na nehotové riadky.
    pub fn zapis_yuv(&self, ciel: &mut Vec<u8>) {
        self.zapis(ciel, self.okno);
    }

    /// Celý obraz bez orezania v tom istom tvare ako [`DekodovanyObraz::zapis_yuv`].
    pub fn zapis_yuv_cely(&self, ciel: &mut Vec<u8>) {
        self.zapis(ciel, [0; 4]);
    }

    /// Zapíše orezaný obraz (okno SPS) ako **NV12** (8 bitov: rovina Y, potom Cb a Cr striedavo) priamo do pamäte
    /// cieľa s krokmi `krok_y` a `krok_uv` (napr. buffer roviny videa) – bez medzikópie. 10 bitov sa zníži na 8
    /// s usporiadaným rozptylom 2 × 2 podľa polohy vzorky v obraze ([`TypVzorky::do_8_bitov_rozptyl`]), iné vyššie
    /// hĺbky so zaokrúhlením. Počká na nehotové riadky. Chyba (nič sa nezapíše):
    /// farba nie je 4:2:0, krok je menší ako šírka alebo pamäť je krátka.
    pub fn zapis_nv12(
        &self,
        y: &mut [u8],
        krok_y: usize,
        uv: &mut [u8],
        krok_uv: usize,
    ) -> Result<(), String> {
        let [l, p, h, d] = self.okno;
        let [jas, cb, cr] = &self.obraz.roviny;
        if cb.sirka != jas.sirka.div_ceil(2) || cb.vyska != jas.vyska.div_ceil(2) || l % 2 != 0 || h % 2 != 0
        {
            return Err("NV12: obraz nie je 4:2:0".into());
        }
        let (w, v) = (jas.sirka.saturating_sub(l + p), jas.vyska.saturating_sub(h + d));
        let (wc, vc) = (w.div_ceil(2), v.div_ceil(2));
        let treba = |krok: usize, riadkov: usize, sirka: usize| {
            if riadkov == 0 { 0 } else { (riadkov - 1) * krok + sirka }
        };
        if krok_y < w
            || krok_uv < 2 * wc
            || y.len() < treba(krok_y, v, w)
            || uv.len() < treba(krok_uv, vc, 2 * wc)
        {
            return Err(format!("NV12: malá pamäť alebo krok pre {w} × {v} (krok Y {krok_y}, UV {krok_uv})"));
        }
        let (hj, hf) = (self.obraz.bitova_hlbka, self.obraz.bitova_hlbka_farby);
        for j in 0..v {
            Vzorka::do_8_bitov_rozptyl(&jas.riadok(h + j)[l..l + w], hj, &mut y[j * krok_y..][..w], l, h + j);
        }
        let (lc, hc) = (l / 2, h / 2);
        for j in 0..vc {
            let (b, r) = (&cb.riadok(hc + j)[lc..lc + wc], &cr.riadok(hc + j)[lc..lc + wc]);
            Vzorka::do_8_bitov_striedavo_rozptyl(b, r, hf, &mut uv[j * krok_uv..][..2 * wc], lc, hc + j);
        }
        Ok(())
    }

    fn zapis(&self, ciel: &mut Vec<u8>, [l, p, h, d]: [usize; 4]) {
        for c in 0..3 {
            let r = &self.obraz.roviny[c];
            let s = usize::from(c > 0);
            let (x0, x1) = (l >> s, r.sirka - (p >> s));
            let (y0, y1) = (h >> s, r.vyska - (d >> s));
            for y in y0..y1 {
                Vzorka::pridaj_bajty(ciel, &r.riadok(y)[x0..x1]);
            }
        }
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use orchidea_jadro::nahoda::Nahoda;

    /// Najmenší tok 16 × 16 (nezávislá kontrola): IDR (POC 0), koniec toku (EOB), CRA (POC 8), RASL (POC 6)
    /// s referenciou na POC 4 z predošlého toku a TRAIL (POC 12). Za EOB začína nový tok (7.4.3.6), CRA je jeho
    /// prvým obrazom s NoRaslOutputFlag = 1 (8.1.3) – RASL sa nedekóduje ani nevydá, obraz POC 0 sa vydá pri
    /// konci svojho toku.
    const TOK_EOB: [u8; 139] = [
        0x00, 0x00, 0x00, 0x01, 0x40, 0x01, 0x0C, 0x01, 0xFF, 0xFF, 0x01, 0x60, 0x00, 0x00, 0x03, 0x00, 0x90,
        0x00, 0x00, 0x03, 0x00, 0x00, 0x03, 0x00, 0x99, 0x89, 0x50, 0x24, 0x00, 0x00, 0x00, 0x01, 0x42, 0x01,
        0x01, 0x01, 0x60, 0x00, 0x00, 0x03, 0x00, 0x90, 0x00, 0x00, 0x03, 0x00, 0x00, 0x03, 0x00, 0x99, 0xA0,
        0x88, 0x45, 0x96, 0x25, 0x56, 0xF0, 0x92, 0x00, 0x00, 0x00, 0x01, 0x44, 0x01, 0xD0, 0xA4, 0x3C, 0x08,
        0x15, 0x04, 0xB2, 0x00, 0x00, 0x00, 0x01, 0x26, 0x01, 0xEE, 0xC3, 0x21, 0x7C, 0xE6, 0xB7, 0x8C, 0xC0,
        0x00, 0x00, 0x00, 0x01, 0x4A, 0x01, 0x00, 0x00, 0x00, 0x01, 0x2A, 0x01, 0xEE, 0x10, 0x52, 0x2B, 0x80,
        0xDA, 0xDF, 0xF0, 0x00, 0x00, 0x00, 0x01, 0x12, 0x01, 0xD4, 0x18, 0x92, 0xAE, 0x14, 0xC2, 0xC3, 0x38,
        0xC7, 0x6C, 0x76, 0x40, 0x00, 0x00, 0x00, 0x01, 0x02, 0x01, 0xD4, 0x30, 0xA4, 0xF2, 0x0B, 0x14, 0x19,
        0xC0, 0xF6, 0xF0,
    ];

    /// Režim len IRAP: IDR a CRA sa dekódujú, každý sa vydá hneď pri začiatku ďalšieho obrazu (bez `koniec`),
    /// RASL a TRAIL sa zahodia; priebežná štatistika ich počíta. To isté cez verejný dekodér (prepínač hĺbky).
    #[test]
    fn len_irap_vydava_hned() {
        let mut d = Dekoder::novy();
        d.len_irap(true);
        let mut poc = Vec::new();
        for j in orchidea_hevc::jednotky_annex_b(&TOK_EOB) {
            poc.extend(d.nal(j).iter().map(|o| o.poc));
        }
        assert_eq!(poc, vec![0, 8], "IRAP sa vydá hneď pri začiatku ďalšieho obrazu");
        let s = d.statistika_teraz();
        assert_eq!((s.preskocene_len_irap, s.obrazov), (2, 2), "{s:?}");
        assert!(d.koniec().is_empty());
        assert!(d.statistika.chyby.is_empty(), "{:?}", d.statistika.chyby);

        let mut v = crate::Dekoder::novy();
        v.len_irap(true);
        let mut poc = Vec::new();
        for j in orchidea_hevc::jednotky_annex_b(&TOK_EOB) {
            poc.extend(v.nal(j).iter().map(|o| o.poc()));
        }
        assert_eq!(poc, vec![0, 8]);
        assert_eq!(v.statistika_teraz().preskocene_len_irap, 2);
        assert!(v.koniec().is_empty());
        assert_eq!(v.statistika.preskocene_len_irap, 2);
    }

    /// Po vypnutí režimu len IRAP sa obrazy preskakujú až po ďalší IRAP (ich referencie sa nedekódovali).
    #[test]
    fn len_irap_vypnutie_caka_na_irap() {
        let mut d = Dekoder::novy();
        d.len_irap(true);
        let j = orchidea_hevc::jednotky_annex_b(&TOK_EOB);
        let mut poc = Vec::new();
        // parametre, IDR a EOB v režime len IRAP, potom vypnúť: CRA sa dekóduje, RASL nie (nový tok), TRAIL áno
        let po_eob = j.iter().position(|n| (n[0] >> 1) & 0x3f == 37).expect("EOB") + 1;
        for n in &j[..po_eob] {
            poc.extend(d.nal(n).iter().map(|o| o.poc));
        }
        d.len_irap(false);
        for n in &j[po_eob..] {
            poc.extend(d.nal(n).iter().map(|o| o.poc));
        }
        poc.extend(d.koniec().iter().map(|o| o.poc));
        assert!(d.statistika.chyby.is_empty(), "{:?}", d.statistika.chyby);
        assert_eq!(poc, vec![0, 8, 12]);
    }

    #[test]
    fn koniec_toku_a_novy_tok_s_cra() {
        let mut d = Dekoder::novy();
        let mut poc = Vec::new();
        for j in orchidea_hevc::jednotky_annex_b(&TOK_EOB) {
            poc.extend(d.nal(j).iter().map(|o| o.poc));
        }
        poc.extend(d.koniec().iter().map(|o| o.poc));
        assert!(d.statistika.chyby.is_empty(), "{:?}", d.statistika.chyby);
        assert_eq!(d.statistika.preskocene, 1, "RASL za CRA nového toku sa nedekóduje");
        assert_eq!(poc, vec![0, 8, 12]);
    }

    fn yuv(tok: &[u8], vlakien: usize) -> Vec<u8> {
        let mut d = Dekoder::novy().s_vlaknami(vlakien);
        let mut obrazy = Vec::new();
        for j in orchidea_hevc::jednotky_annex_b(tok) {
            obrazy.extend(d.nal(j));
        }
        obrazy.extend(d.koniec());
        let mut v = Vec::new();
        for o in obrazy {
            v.extend(o.poc.to_le_bytes());
            o.zapis_yuv(&mut v);
        }
        v
    }

    /// Prehrávač drží dekodér vo vlastnom vlákne a obrazy posiela ďalej: `Dekoder` je `Send`, `Vystup` `Send + Sync`.
    #[test]
    fn dekoder_a_obraz_medzi_vlaknami() {
        fn send<T: Send>() {}
        fn send_sync<T: Send + Sync>() {}
        send::<crate::Dekoder>();
        send_sync::<crate::Vystup>();
    }

    /// Jednotky NAL toku TOK_EOB: 0 VPS, 1 SPS, 2 PPS, 3 IDR (POC 0), 4 EOB, 5 CRA (POC 8), 6 RASL, 7 TRAIL (POC 12).
    fn jednotky() -> Vec<&'static [u8]> {
        orchidea_hevc::jednotky_annex_b(&TOK_EOB)
    }

    /// Značka paketu prejde od jednotky NAL prvého segmentu rezu až do vydaného obrazu (v poradí zobrazenia).
    #[test]
    fn id_paketu_az_do_obrazu() {
        for vlakien in [1, 4] {
            let mut d = crate::Dekoder::na_prehravanie().s_vlaknami(vlakien);
            let mut v = Vec::new();
            for (i, j) in jednotky().into_iter().enumerate() {
                v.extend(d.nal_s_id(j, 100 + i as u64));
            }
            v.extend(d.koniec());
            let z: Vec<(i32, Option<u64>)> = v.iter().map(|o| (o.poc(), o.id_paketu())).collect();
            assert_eq!(z, vec![(0, Some(103)), (8, Some(105)), (12, Some(107))], "{vlakien} vlákien");
        }
        // bez značky
        let mut d = crate::Dekoder::na_prehravanie().s_vlaknami(1);
        let mut v: Vec<_> = jednotky().into_iter().flat_map(|j| d.nal(j)).collect();
        v.extend(d.koniec());
        assert!(v.iter().all(|o| o.id_paketu().is_none()));
    }

    /// NV12 s krokmi = orezané YUV 4:2:0 (Y, potom Cb a Cr striedavo); okolie riadkov v kroku sa nezmení;
    /// malá pamäť = chyba bez zápisu.
    #[test]
    fn zapis_nv12_ako_yuv() {
        let mut d = crate::Dekoder::novy().s_vlaknami(1);
        let mut v: Vec<_> = jednotky().into_iter().flat_map(|j| d.nal(j)).collect();
        v.extend(d.koniec());
        assert_eq!(v.len(), 3);
        for o in &v {
            let (w, h) = (o.sirka() - o.okno()[0] - o.okno()[1], o.vyska() - o.okno()[2] - o.okno()[3]);
            let mut yuv = Vec::new();
            o.zapis_yuv(&mut yuv);
            let (ky, kuv) = (w + 8, w + 4);
            let mut y = vec![0xAAu8; ky * h];
            let mut uv = vec![0xAAu8; kuv * h / 2];
            o.zapis_nv12(&mut y, ky, &mut uv, kuv).unwrap();
            let (wc, hc) = (w / 2, h / 2);
            for r in 0..h {
                assert_eq!(&y[r * ky..r * ky + w], &yuv[r * w..(r + 1) * w], "Y riadok {r}");
                assert!(y[r * ky + w..(r + 1) * ky].iter().all(|&b| b == 0xAA), "okolie Y");
            }
            let (u0, v0) = (w * h, w * h + wc * hc);
            for r in 0..hc {
                for i in 0..wc {
                    assert_eq!(uv[r * kuv + 2 * i], yuv[u0 + r * wc + i], "Cb {r} {i}");
                    assert_eq!(uv[r * kuv + 2 * i + 1], yuv[v0 + r * wc + i], "Cr {r} {i}");
                }
                assert!(uv[r * kuv + 2 * wc..(r + 1) * kuv].iter().all(|&b| b == 0xAA), "okolie UV");
            }
            let mut maly = vec![0u8; (h - 1) * ky + w - 1];
            assert!(o.zapis_nv12(&mut maly, ky, &mut uv, kuv).is_err());
            assert!(o.zapis_nv12(&mut y, w - 1, &mut uv, kuv).is_err());
        }
    }

    /// Prehrávanie od stredu toku: obrazy pred prvým IRAP sa preskočia (bez sivých obrazov a bez chýb).
    #[test]
    fn prehravanie_caka_na_irap() {
        let j = jednotky();
        let mut d = crate::Dekoder::na_prehravanie().s_vlaknami(1);
        let mut v = Vec::new();
        for i in [0, 1, 2, 7, 5, 7] {
            v.extend(d.nal(j[i]));
        }
        v.extend(d.koniec());
        assert_eq!(v.iter().map(|o| o.poc()).collect::<Vec<_>>(), vec![8, 12]);
        assert!(d.statistika.chyby.is_empty(), "{:?}", d.statistika.chyby);
    }

    /// Posun: `reset` zahodí rozpracovaný a nevydaný obraz, ďalej sa dekóduje od IRAP (RASL sa preskočí).
    #[test]
    fn reset_pri_posune() {
        for vlakien in [1, 4] {
            let j = jednotky();
            let mut d = crate::Dekoder::na_prehravanie().s_vlaknami(vlakien);
            let mut v = Vec::new();
            for &n in &j[..4] {
                v.extend(d.nal(n));
            }
            d.reset();
            for &n in &j[4..] {
                v.extend(d.nal(n));
            }
            v.extend(d.koniec());
            assert_eq!(v.iter().map(|o| o.poc()).collect::<Vec<_>>(), vec![8, 12], "{vlakien} vlákien");
            assert!(d.statistika.chyby.is_empty(), "{:?}", d.statistika.chyby);
        }
    }

    /// Poškodený tok (náhodne zmenené bajty, aj štartovacie kódy) nikdy nespôsobí pád ani zaseknutie; každý
    /// vydaný obraz sa dá zapísať (čakanie na riadky skončí).
    #[test]
    #[cfg_attr(target_os = "wasi", ignore)]
    fn poskodeny_tok_bez_padu() {
        let mut n = Nahoda::zo_semienka(0x5E1F_0B0D);
        for pokus in 0..400 {
            let mut tok = TOK_EOB.to_vec();
            for _ in 0..1 + n.mensie_ako(4) {
                let i = n.mensie_ako(tok.len() as u64) as usize;
                tok[i] ^= 1 << n.mensie_ako(8);
            }
            let vlakien = if pokus % 2 == 0 { 1 } else { 3 };
            let mut d = crate::Dekoder::na_prehravanie().s_vlaknami(vlakien);
            let mut v = Vec::new();
            for j in orchidea_hevc::jednotky_annex_b(&tok) {
                v.extend(d.nal(j));
                if pokus % 7 == 0 && v.len() == 1 {
                    d.reset();
                }
            }
            v.extend(d.koniec());
            let mut yuv = Vec::new();
            for o in &v {
                o.zapis_yuv(&mut yuv);
                let (w, h) = (o.sirka(), o.vyska());
                let (mut y, mut uv) = (vec![0u8; w * h], vec![0u8; w * h / 2]);
                let _ = o.zapis_nv12(&mut y, w, &mut uv, w);
            }
        }
    }

    /// Súbežnosť po obrazoch nesmie zmeniť ani poradie výstupu, ani jeden bit (1 vlákno = rozhodca).
    #[test]
    #[cfg_attr(target_os = "wasi", ignore)]
    fn rovnaky_vysledok_pri_vlaknach() {
        let jedno = yuv(&TOK_EOB, 1);
        assert!(!jedno.is_empty());
        for n in [2, 4, 8] {
            assert_eq!(yuv(&TOK_EOB, n), jedno, "{n} vlákien");
        }
    }
}

//! **Rozhranie dekodéra AAC** (D4) – pre `media` (`DekoderZvuku` pre `Kodek::Aac`) a príklad `aac_pcm` (rozhodca P1).
//!
//! Jeden `raw_data_block` → syntax ([`crate::syntax`]) → nástroje spektra ([`crate::spektrum`]: inverzná
//! kvantizácia, PNS, M/S a intenzitné stereo, TNS) → banka filtrov ([`crate::banka`]) → 1024 vzoriek na kanál.
//! Kanály sú v poradí PCE, inak v poradí prvkov (SCE, CPE, LFE); kanály väzby (CCE) sa pripočítajú k cieľom.
//! Čo dekodér nevie (iný typ objektu ako LC, SBR/PS, rámec 960, frekvencie bez tabuliek v zdroji, predikcia,
//! viac ako 64 kanálov), vráti `Chyba::MimoRozsahu` – `media` potom použije vonkajší dekodér (hybrid, A5).
//!
//! Rámce ADTS delí [`ramce_adts`] (hlavička rovnaká ako v `media::ramce` a [`KonfiguraciaAac::z_adts`]) – pre
//! príklad `aac_pcm`; v `media` delí rámce kontajner.

use orchidea_jadro::{Chyba, Vysledok};

use crate::banka::{BankaFiltrov, DLZKA_RAMCA, SekvenciaOkien, SyntezaBezPrekrytia, TvarOkna};
use crate::bity::Bity;
use crate::konfiguracia::{AOT_LC, KonfiguraciaAac};
use crate::sbr::prvok::PrvokSbr;
use crate::sbr::syntax::{EXT_SBR_DATA, EXT_SBR_DATA_CRC};
use crate::spektrum::{
    GeneratorSumu, LimityTns, MsMaska, OknoTns, Pasmo, Rozlozenie, dopln_sum, dopln_sum_par,
    inverzne_kvantuj, pasma_z_knih, stereo, tns,
};
use crate::syntax::{self, HlavickaVazby, IcsInfo, KROK, Kanal, SKUPIN};
use crate::tabulky::prvok;

/// Syntax `raw_data_block` je hotová (D4b-1): CI AAC dá príklad `aac_pcm` rozhodcovi (P1).
pub const SYNTAX_HOTOVA: bool = true;

/// SBR (HE-AAC) je overené rozhodcom – **zapnuté 5. 12. 2026 (schválil A, #23):** proti vzorom ISO/IEC 14496-26
/// (dekodér HQ, PS základnej úrovne) 66 zo 73 tokov ✅ (K 16–23); známe odchýlky: umelé toky `al_sbr_gh_*`
/// (reset v každom rámci, zlyháva aj FFmpeg) a 3 rámce `al_sbr_cm_96_5`. Pri `false` by [`DekoderAac::novy`]
/// vrátil pre SBR `MimoRozsahu` (prehrávanie vonkajším dekodérom).
pub const SBR_OVERENE: bool = true;

/// Počty prvkov a nástrojov – riadok `AAC …` príkladu `aac_pcm` (rozhodca P1 kontroluje, že nástroj sa naozaj použil).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pocty {
    pub sce: u32,
    pub cpe: u32,
    pub lfe: u32,
    pub cce: u32,
    pub pce: u32,
    pub dse: u32,
    pub fil: u32,
    pub dlhe: u32,
    pub start: u32,
    pub kratke: u32,
    pub stop: u32,
    pub kbd: u32,
    pub ms: u32,
    pub is: u32,
    pub pns: u32,
    pub tns: u32,
    pub pulz: u32,
    /// prečítané údaje SBR (výplňové prvky `EXT_SBR_DATA[_CRC]`)
    pub sbr: u32,
    /// údaje SBR, ktoré sa nedali prečítať (rámec sa len prevzorkoval)
    pub sbr_chyby: u32,
    /// rámce SBR: premenná mriežka, sínusovky, väzba, prechodová obálka, reset tabuliek, parametre PS
    pub sbr_var: u32,
    pub sbr_sin: u32,
    pub sbr_vaz: u32,
    pub sbr_pre: u32,
    pub sbr_reset: u32,
    pub ps: u32,
    /// rámce PS: 34 pásiem, IPD/OPD, jemná mriežka IID, miešanie Rb
    pub ps_34: u32,
    pub ps_ipd: u32,
    pub ps_jem: u32,
    pub ps_rb: u32,
}

impl Pocty {
    /// Pripočíta počty ďalšieho rámca.
    pub fn pripocitaj(&mut self, o: &Pocty) {
        let mut a = self.polozky();
        for (x, (_, y)) in a.iter_mut().zip(o.polozky()) {
            x.1 = x.1.saturating_add(y);
        }
        let v: Vec<u32> = a.iter().map(|x| x.1).collect();
        *self = Pocty {
            sce: v[0],
            cpe: v[1],
            lfe: v[2],
            cce: v[3],
            pce: v[4],
            dse: v[5],
            fil: v[6],
            dlhe: v[7],
            start: v[8],
            kratke: v[9],
            stop: v[10],
            kbd: v[11],
            ms: v[12],
            is: v[13],
            pns: v[14],
            tns: v[15],
            pulz: v[16],
            sbr: v[17],
            sbr_chyby: v[18],
            sbr_var: v[19],
            sbr_sin: v[20],
            sbr_vaz: v[21],
            sbr_pre: v[22],
            sbr_reset: v[23],
            ps: v[24],
            ps_34: v[25],
            ps_ipd: v[26],
            ps_jem: v[27],
            ps_rb: v[28],
        };
    }

    /// Mená a hodnoty v poradí riadku `AAC …` zmluvy P1.
    pub fn polozky(&self) -> [(&'static str, u32); 29] {
        [
            ("sce", self.sce),
            ("cpe", self.cpe),
            ("lfe", self.lfe),
            ("cce", self.cce),
            ("pce", self.pce),
            ("dse", self.dse),
            ("fil", self.fil),
            ("dlhe", self.dlhe),
            ("start", self.start),
            ("kratke", self.kratke),
            ("stop", self.stop),
            ("kbd", self.kbd),
            ("ms", self.ms),
            ("is", self.is),
            ("pns", self.pns),
            ("tns", self.tns),
            ("pulz", self.pulz),
            ("sbr", self.sbr),
            ("sbr_chyby", self.sbr_chyby),
            ("sbr_var", self.sbr_var),
            ("sbr_sin", self.sbr_sin),
            ("sbr_vaz", self.sbr_vaz),
            ("sbr_pre", self.sbr_pre),
            ("sbr_reset", self.sbr_reset),
            ("ps", self.ps),
            ("ps_34", self.ps_34),
            ("ps_ipd", self.ps_ipd),
            ("ps_jem", self.ps_jem),
            ("ps_rb", self.ps_rb),
        ]
    }
}

/// Hlavička rámca ADTS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlavickaAdts {
    pub konfiguracia: KonfiguraciaAac,
    /// celý rámec vrátane hlavičky (B)
    pub dlzka_ramca: usize,
    /// hlavička vrátane CRC (7 alebo 9 B)
    pub dlzka_hlavicky: usize,
    /// počet `raw_data_block` v rámci (1–4)
    pub blokov: usize,
}

/// Rozloží hlavičku ADTS na začiatku `d`: dĺžka rámca 13 b od bitu 30, `protection_absent` v najnižšom bite
/// 2. bajtu, počet blokov − 1 v najnižších 2 b 7. bajtu.
pub fn hlavicka_adts(d: &[u8]) -> Vysledok<HlavickaAdts> {
    let konfiguracia = KonfiguraciaAac::z_adts(d)?;
    let dlzka_ramca = (((d[3] & 3) as usize) << 11) | ((d[4] as usize) << 3) | (d[5] >> 5) as usize;
    let dlzka_hlavicky = if d[1] & 1 != 0 { 7 } else { 9 };
    if dlzka_ramca < dlzka_hlavicky {
        return Err(Chyba::PoskodeneData(format!("ADTS: dĺžka rámca {dlzka_ramca} B")));
    }
    Ok(HlavickaAdts { konfiguracia, dlzka_ramca, dlzka_hlavicky, blokov: (d[6] & 3) as usize + 1 })
}

/// Rámce ADTS za sebou (súbor `.aac`): hlavička a telo bez hlavičky. Chyba ukončí rozdeľovanie.
pub fn ramce_adts(d: &[u8]) -> impl Iterator<Item = Vysledok<(HlavickaAdts, &[u8])>> {
    let mut poz = 0usize;
    let mut koniec = false;
    std::iter::from_fn(move || {
        if koniec || poz >= d.len() {
            return None;
        }
        let r = hlavicka_adts(&d[poz..]).and_then(|h| {
            let telo = d
                .get(poz + h.dlzka_hlavicky..poz + h.dlzka_ramca)
                .ok_or_else(|| Chyba::PoskodeneData(format!("ADTS: rámec na {poz} presahuje súbor")))?;
            Ok((h, telo))
        });
        match &r {
            Ok((h, _)) => poz += h.dlzka_ramca,
            Err(_) => koniec = true,
        }
        Some(r)
    })
}

/// Poradie kanálov: dekodér dáva kanály v poradí prvkov `raw_data_block` (C, L, R, Ls, Rs, LFE …), `media` chce
/// poradie WAVE (FL FR FC LFE …). `poradie[i]` = index kanála dekodéra pre i-ty výstupný kanál. Pre 1–6 podľa
/// tabuľky rozložení kanálov (ARIB STD-B32 časť 2); 7 (7.1, `SCE CPE CPE CPE LFE` = C; Lc/Rc; L/R; Ls/Rs; LFE)
/// potvrdzujú ITU-T Technical Paper HSTP-MCTA (2009) §7.5.1 tab. 7-6 a ARIB STD-B32 v3.9 časť 2 §5.2.3(2), §6.2.3(1)
/// (pomocník A H19, 5. 12.).
pub fn poradie_kanalov(konfiguracia: u8) -> Option<&'static [usize]> {
    Some(match konfiguracia {
        1 => &[0],
        2 => &[0, 1],
        // C, L, R → L, R, C
        3 => &[1, 2, 0],
        // C, L, R, S (zadný stred) → L, R, C, S
        4 => &[1, 2, 0, 3],
        // C, L, R, Ls, Rs → L, R, C, Ls, Rs
        5 => &[1, 2, 0, 3, 4],
        // C, L, R, Ls, Rs, LFE → L, R, C, LFE, Ls, Rs
        6 => &[1, 2, 0, 5, 3, 4],
        // C, Lc, Rc, L, R, Ls, Rs, LFE → L, R, C, LFE, Ls, Rs, Lc, Rc
        7 => &[3, 4, 0, 7, 5, 6, 1, 2],
        _ => return None,
    })
}

/// `TNS_MAX_BANDS` AAC-LC podľa indexu frekvencie (dlhé, krátke okno); najviac `num_swb`. N2203 ich nedáva („závisia
/// od profilu“), hodnoty sú z rozšíreného opisu profilu LC. **Dlhé okno \[F – zmerané H22\]** pri 96, 88,2, 64, 48,
/// 44,1 a 8 kHz (31, 31, 34, 40, 42, 39): skutočný dekodér sedí so vzormi PCM tokov ISO/IEC 14496-26 len pri tejto
/// hodnote – každú určí jednoznačne aspoň jeden tok s TNS, pri susedných nesedí (príklad `zmeraj_pasma`, CI
/// 47523774667, 5. 12. 2026). Pri 32, 24, 22,05, 16, 12 a 11,025 kHz toky odlíšia len dolnú hranicu (≥ 50, 46, 46,
/// 42, 42, 42) – tam \[H\] v zmeranom rozsahu. **Krátke okno \[H\]**: toky dávajú len dolné hranice (96 kHz ≥ 8,
/// 88,2 ≥ 9, 64 ≥ 10, 32 ≥ 13, ostatné ≥ 14; pri 48 a 44,1 kHz krátke okná s TNS nemajú) – všetky hodnoty v nich sú.
/// Rád LC dlhé 12 (zmerané ≥ 12), krátke 7 [F – zmerané H22]; najviac 3 filtre (dlhé) / 1 (krátke) – N2957 tab. 10, US 7,099,830.
fn tns_max_pasiem(index: u8, kratke: bool) -> u16 {
    const DLHE: [u16; 12] = [31, 31, 34, 40, 42, 51, 46, 46, 42, 42, 42, 39];
    const KRATKE: [u16; 12] = [9, 9, 10, 14, 14, 14, 14, 14, 14, 14, 14, 14];
    let t = if kratke { &KRATKE } else { &DLHE };
    t.get(index as usize).copied().unwrap_or(0)
}

/// Stav kanála medzi rámcami (banka filtrov, generátor šumu) a jeho spektrum v bloku medzi fázami dekódovania
/// (prvky → väzby → TNS → banka).
#[derive(Debug)]
struct StavKanala {
    banka: BankaFiltrov,
    sum: GeneratorSumu,
    spektrum: Box<[f32; DLZKA_RAMCA]>,
    ics: IcsInfo,
    tns: Option<[OknoTns; SKUPIN]>,
    /// kanál bol v práve dekódovanom bloku
    v_bloku: bool,
}

/// Kanál väzby (CCE) z bloku: hlavička, okná, spektrum (už s vlastným TNS) a zisky.
#[derive(Debug)]
struct Vazba {
    hlavicka: HlavickaVazby,
    ics: IcsInfo,
    spektrum: Box<[f32; DLZKA_RAMCA]>,
    zisky: Vec<[f32; SKUPIN * KROK]>,
}

/// Stav kanála väzby medzi rámcami (podľa značky): banka (nezávislá väzba) a generátor šumu.
#[derive(Debug)]
struct StavVazby {
    znacka: u8,
    banka: BankaFiltrov,
    sum: GeneratorSumu,
}

/// Najviac výstupných kanálov (konformančný tok ISO al08 má 48).
const NAJVIAC_KANALOV: usize = 64;

/// **H146 (A, 9. 12. 2026): stav zmiešania na stereo pred bankou filtrov** – voľba
/// [`DekoderAac::zmiesavaj_na_stereo_pred_bankou`] (predvolene vypnutá).
///
/// Banka filtrov (IMDCT, okno, prekrytie so sčítaním) je lineárna; okno rámca kanála určuje trojica (tvar okna
/// predošlého rámca, `window_sequence`, `window_shape`). Kanály s rovnakou trojicou tvoria v rámci **skupinu**:
/// spektrá skupiny (už po TNS a väzbách – tie sú po kanáloch) sa zmiešajú koeficientmi strany a urobí sa jedna
/// IMDCT na stranu. Skupina s jedným kanálom do oboch strán (stred) – jedna IMDCT kanála a zmiešanie v čase.
/// Kanál s nulovými koeficientmi (LFE) alebo s nulovým spektrom v bloku (ticho) sa nesyntetizuje.
/// Prekrytie sa drží **zmiešané** (po stranách): prekrytie kanála je len pripočítané k výstupu ďalšieho rámca
/// (nevažuje sa už oknom), takže súčet prekrytí s koeficientmi je presne prekrytie zmiešaného výstupu – pri zmene
/// skupín (prepnutie okien uprostred toku) netreba prechodový rámec ani prekrytie po kanáloch. Tvar okna
/// predošlého rámca sa drží po kanáloch (ľavá polovica okna ďalšieho rámca).
#[derive(Debug)]
struct PredBankou {
    /// (ľavý, pravý) pre kanál dekodéra (poradie prvkov); kanál s oboma nulovými (LFE) sa nesyntetizuje vôbec
    koef: Vec<[f32; 2]>,
    /// `window_shape` predošlého rámca po kanáloch
    tvary: Vec<TvarOkna>,
    /// výstup rámca a prekrytie do ďalšieho rámca po stranách (mierka banky, ±32768)
    vystup: [Box<[f32; DLZKA_RAMCA]>; 2],
    prekrytie: [Box<[f32; DLZKA_RAMCA]>; 2],
    /// zmiešané spektrum strany skupiny; polovice bloku kanála pri zmiešaní v čase
    spektrum: Box<[f32; DLZKA_RAMCA]>,
    prva: Box<[f32; DLZKA_RAMCA]>,
    druha: Box<[f32; DLZKA_RAMCA]>,
    synteza: SyntezaBezPrekrytia,
    /// pomocné polia skupín (bez alokácie v slučke)
    hotove: Vec<bool>,
    clenovia: Vec<usize>,
    /// štatistika: IMDCT rámcov (dlhá alebo 8 krátkych) a dekódovaných blokov
    transformacii: u64,
    blokov: u64,
}

impl PredBankou {
    fn nove(koef: Vec<[f32; 2]>) -> PredBankou {
        let nuly = || Box::new([0.0f32; DLZKA_RAMCA]);
        PredBankou {
            koef,
            tvary: Vec::new(),
            vystup: [nuly(), nuly()],
            prekrytie: [nuly(), nuly()],
            spektrum: nuly(),
            prva: nuly(),
            druha: nuly(),
            synteza: SyntezaBezPrekrytia::nova(),
            hotove: Vec::new(),
            clenovia: Vec::new(),
            transformacii: 0,
            blokov: 0,
        }
    }

    /// Kanál `c` ide do zmiešania: bol v bloku a má nenulový koeficient.
    fn aktivny(&self, kanaly: &[StavKanala], c: usize) -> bool {
        kanaly.get(c).is_some_and(|k| k.v_bloku) && self.koef[c] != [0.0, 0.0]
    }

    /// Kľúč skupiny kanála: (tvar predošlého rámca, sekvencia, tvar).
    fn kluc(&self, kanaly: &[StavKanala], c: usize) -> (TvarOkna, SekvenciaOkien, TvarOkna) {
        (self.tvary[c], kanaly[c].ics.sekvencia, kanaly[c].ics.tvar)
    }

    /// Syntéza bloku: zmiešané strany (ľavá, pravá) do `vystup` (±1,0, 1024 vzoriek). `kanalov` = kanály
    /// rozloženia; pri inom počte ako koeficienty chyba (banky sa nezmenia).
    fn syntetizuj(
        &mut self,
        kanaly: &[StavKanala],
        kanalov: usize,
        vystup: &mut Vec<Vec<f32>>,
    ) -> Vysledok<()> {
        if self.koef.len() != kanalov {
            return Err(Chyba::PoskodeneData(format!(
                "AAC: zmiešanie pred bankou pre {} kanálov, blok má {kanalov}",
                self.koef.len()
            )));
        }
        self.tvary.resize(kanalov, TvarOkna::Sinus);
        // mimo zmiešania: kanál mimo bloku, s nulovými koeficientmi (LFE) a s nulovým spektrom (ticho – IMDCT nuly
        // je nula, prekrytie predošlého rámca už je v zmiešanom)
        self.hotove.clear();
        for c in 0..kanalov {
            let preskoc = !self.aktivny(kanaly, c) || kanaly[c].spektrum.iter().all(|&x| x == 0.0);
            self.hotove.push(preskoc);
        }
        for o in 0..2 {
            self.vystup[o].copy_from_slice(&self.prekrytie[o][..]);
            self.prekrytie[o].fill(0.0);
        }
        for c in 0..kanalov {
            if self.hotove[c] {
                continue;
            }
            let kluc = self.kluc(kanaly, c);
            self.clenovia.clear();
            for d in c..kanalov {
                if !self.hotove[d] && self.kluc(kanaly, d) == kluc {
                    self.clenovia.push(d);
                    self.hotove[d] = true;
                }
            }
            let strany = [0, 1].map(|o| self.clenovia.iter().any(|&d| self.koef[d][o] != 0.0));
            let (predosly, sekvencia, tvar) = kluc;
            if self.clenovia.len() == 1 && strany == [true, true] {
                // jeden kanál do oboch strán (stred): jedna IMDCT kanála, zmiešanie v čase
                self.prva.fill(0.0);
                self.druha.fill(0.0);
                self.synteza.pripocitaj(
                    &kanaly[c].spektrum,
                    sekvencia,
                    predosly,
                    tvar,
                    &mut self.prva,
                    &mut self.druha,
                );
                self.transformacii += 1;
                for o in 0..2 {
                    let k = self.koef[c][o];
                    for (v, x) in self.vystup[o].iter_mut().zip(self.prva.iter()) {
                        *v += k * x;
                    }
                    for (v, x) in self.prekrytie[o].iter_mut().zip(self.druha.iter()) {
                        *v += k * x;
                    }
                }
                continue;
            }
            for o in (0..2).filter(|&o| strany[o]) {
                // zmiešané spektrum strany: Σ k · X kanálov skupiny
                let mut prvy = true;
                for &d in &self.clenovia {
                    let k = self.koef[d][o];
                    if k == 0.0 {
                        continue;
                    }
                    let x = &kanaly[d].spektrum;
                    if prvy {
                        for (s, x) in self.spektrum.iter_mut().zip(x.iter()) {
                            *s = k * x;
                        }
                        prvy = false;
                    } else {
                        for (s, x) in self.spektrum.iter_mut().zip(x.iter()) {
                            *s += k * x;
                        }
                    }
                }
                self.synteza.pripocitaj(
                    &self.spektrum,
                    sekvencia,
                    predosly,
                    tvar,
                    &mut self.vystup[o],
                    &mut self.prekrytie[o],
                );
                self.transformacii += 1;
            }
        }
        // tvar okna predošlého rámca – všetky kanály bloku (aj LFE bez koeficientov)
        for (t, k) in self.tvary.iter_mut().zip(kanaly) {
            if k.v_bloku {
                *t = k.ics.tvar;
            }
        }
        self.blokov += 1;
        vystup.resize_with(2, Vec::new);
        vystup.truncate(2);
        for (v, z) in vystup.iter_mut().zip(&self.vystup) {
            v.clear();
            v.extend(z.iter().map(|x| x * NA_JEDNOTKU));
        }
        Ok(())
    }

    /// Zabudne prekrytie a tvary okien (po posune).
    fn vynuluj(&mut self) {
        for p in &mut self.prekrytie {
            p.fill(0.0);
        }
        self.tvary.iter_mut().for_each(|t| *t = TvarOkna::Sinus);
    }
}

/// Dekodér jednej stopy AAC.
#[derive(Debug)]
pub struct DekoderAac {
    konf: KonfiguraciaAac,
    pocty: Pocty,
    kanaly: Vec<StavKanala>,
    /// rozloženie: (`id_syn_ele`, značka, prvý kanál) v poradí kanálov
    mapa: Vec<(u8, u8, usize)>,
    /// rozloženie z PCE (prvky podľa značky), inak podľa poradia prvkov rovnakého typu z prvého bloku
    mapa_z_pce: bool,
    kanalov: usize,
    /// výskyty (typ, značka) a typov v bloku – rovnaká značka smie byť viackrát
    vyskyty: Vec<(u8, u8, usize)>,
    vazby: Vec<Vazba>,
    stav_vazieb: Vec<StavVazby>,
    lavy: Box<Kanal>,
    pravy: Box<Kanal>,
    ms: Box<[bool; SKUPIN * KROK]>,
    pasma_l: Vec<Pasmo>,
    pasma_r: Vec<Pasmo>,
    pcm: Box<[f32; DLZKA_RAMCA]>,
    /// výstupná frekvencia SBR (HE-AAC, dvojnásobok jadra); `None` = bez SBR
    sbr_fs: Option<u32>,
    /// SBR po prvkoch – index = prvý kanál prvku
    sbr: Vec<Option<PrvokSbr>>,
    /// rôzne hlavičky SBR v toku (najviac 8; štatistika pre rozhodcu)
    sbr_hlavicky: Vec<crate::sbr::syntax::HlavickaSbr>,
    /// vlastnosti rámcov SBR posledného bloku (rozbor po rámcoch v rozhodcovi)
    sbr_ramce: Vec<crate::sbr::prvok::VlastnostiRamca>,
    /// háčik merania (H22): `TNS_MAX_BANDS` (dlhé, krátke okno) namiesto [`tns_max_pasiem`]
    tns_max: Option<[u16; 2]>,
    /// H146: zmiešanie na stereo pred bankou filtrov (`None` = vypnuté, predvolené – bitovo presná cesta)
    pred_bankou: Option<Box<PredBankou>>,
}

fn chyba_spektra(e: crate::spektrum::ChybaSpektra) -> Chyba {
    Chyba::PoskodeneData(format!("AAC: {e}"))
}

fn rozlozenie(i: &IcsInfo, idx: u8) -> Vysledok<Rozlozenie<'static>> {
    Rozlozenie::nove(i.skupiny()?, i.hranice(idx)?, i.max_sfb)
        .and_then(|r| r.s_krokom(KROK))
        .map_err(chyba_spektra)
}

/// Mierka výstupu banky (±32768 pri 16 bitoch) na ±1,0.
const NA_JEDNOTKU: f32 = 1.0 / 32768.0;

impl DekoderAac {
    /// Dekodér pre konfiguráciu (z `AudioSpecificConfig` alebo hlavičky ADTS): AAC-LC s rámcom 1024 a frekvenciou,
    /// ktorej pásma má zdroj (8–96 kHz), aj s SBR a PS (HE-AAC v1/v2, ak [`SBR_OVERENE`]); inak `MimoRozsahu`
    /// (príklad `aac_pcm` vráti kód 3).
    pub fn novy(konf: KonfiguraciaAac) -> Vysledok<DekoderAac> {
        if konf.sbr.is_some() && !SBR_OVERENE {
            return Err(Chyba::MimoRozsahu("AAC: SBR (HE-AAC) ešte nie je overené rozhodcom".into()));
        }
        Self::novy_vratane_sbr(konf)
    }

    /// Vlastnosti rámcov SBR naposledy dekódovaného bloku (po prvkoch) – rozbor po rámcoch v rozhodcovi.
    pub fn sbr_ramce(&self) -> &[crate::sbr::prvok::VlastnostiRamca] {
        &self.sbr_ramce
    }

    /// Rôzne hlavičky SBR videné v toku, stručne (štatistika pre rozhodcu): `a` amp_res, `s`/`e` štart/koniec,
    /// `x` xover, `f` freq_scale a alter_scale, `n` noise_bands, `l` limiter_bands a gains, `i` interpol_freq,
    /// `h` smoothing_mode.
    pub fn sbr_opis_hlaviciek(&self) -> Vec<String> {
        self.sbr_hlavicky
            .iter()
            .map(|h| {
                format!(
                    "a{}s{}e{}x{}f{}{}n{}l{}{}i{}h{}",
                    u8::from(h.amp_res),
                    h.start_freq,
                    h.stop_freq,
                    h.xover_band,
                    h.freq_scale,
                    u8::from(h.alter_scale),
                    h.noise_bands,
                    h.limiter_bands,
                    h.limiter_gains,
                    u8::from(h.interpol_freq),
                    u8::from(h.smoothing_mode)
                )
            })
            .collect()
    }

    /// Ako [`DekoderAac::novy`], ale SBR (HE-AAC s dvojnásobnou frekvenciou) dekóduje aj pred overením rozhodcom.
    pub fn novy_vratane_sbr(mut konf: KonfiguraciaAac) -> Vysledok<DekoderAac> {
        // mono HE-AAC: PS sa predpokladá aj bez signalizácie (implicitné PS) – výstup sú vždy 2 kanály, bez údajov
        // PS rovnaké (SP 8.A.1, Cor 1 8.6.5.1)
        if konf.sbr.is_some() && konf.kanalov() == Some(1) {
            konf.ps = true;
        }
        if konf.typ_objektu != AOT_LC {
            return Err(Chyba::MimoRozsahu(format!(
                "AAC: typ objektu {} zatiaľ nie (len AAC-LC)",
                konf.typ_objektu
            )));
        }
        if konf.ps && (konf.sbr.is_none() || konf.kanalov() != Some(1)) {
            return Err(Chyba::MimoRozsahu("AAC: PS len pri mono HE-AAC (SBR)".into()));
        }
        // SBR na dvojnásobnej frekvencii, alebo režim „downsampled“ (SBR = jadro: 32-pásmová syntéza, výstup na
        // frekvencii jadra – výťah kap. 10, Cor 1 4.6.18.4.3 [H])
        if let Some(f) = konf.sbr
            && f != 2 * konf.frekvencia
            && f != konf.frekvencia
        {
            return Err(Chyba::MimoRozsahu(format!(
                "AAC: SBR {f} Hz pri jadre {} Hz (len dvojnásobná alebo rovnaká frekvencia)",
                konf.frekvencia
            )));
        }
        if konf.ramec_960 {
            return Err(Chyba::MimoRozsahu("AAC: rámec 960 vzoriek zatiaľ nie".into()));
        }
        if !SYNTAX_HOTOVA {
            return Err(Chyba::MimoRozsahu("AAC: vlastný dekodér ešte nie je".into()));
        }
        if crate::tabulky::swb_offset_dlhe(konf.index_frekvencie).is_none() {
            return Err(Chyba::MimoRozsahu(format!(
                "AAC: pásma pre {} Hz v zdroji nie sú (vonkajší dekodér)",
                konf.frekvencia
            )));
        }
        if crate::konfiguracia::sirka_prvkov(&konf.pce) > NAJVIAC_KANALOV {
            return Err(Chyba::MimoRozsahu(format!("AAC: viac ako {NAJVIAC_KANALOV} kanálov")));
        }
        // tabuľky SBR vždy pre dvojnásobok jadra (aj v režime „downsampled“)
        let konf_sbr = konf.sbr.map(|_| 2 * konf.frekvencia);
        let mut d = DekoderAac {
            konf,
            pocty: Pocty::default(),
            kanaly: Vec::new(),
            mapa: Vec::new(),
            mapa_z_pce: false,
            kanalov: 0,
            vyskyty: Vec::new(),
            vazby: Vec::new(),
            stav_vazieb: Vec::new(),
            lavy: Box::default(),
            pravy: Box::default(),
            ms: Box::new([false; SKUPIN * KROK]),
            pasma_l: vec![Pasmo::Nulove; SKUPIN * KROK],
            pasma_r: vec![Pasmo::Nulove; SKUPIN * KROK],
            pcm: Box::new([0.0; DLZKA_RAMCA]),
            sbr_fs: konf_sbr,
            sbr: Vec::new(),
            sbr_hlavicky: Vec::new(),
            sbr_ramce: Vec::new(),
            tns_max: None,
            pred_bankou: None,
        };
        let pce = d.konf.pce.clone();
        d.nastav_mapu(&pce);
        Ok(d)
    }

    /// **Háčik merania** (H22, príklad `zmeraj_pasma`): `TNS_MAX_BANDS` dlhého a krátkeho okna namiesto tabuľky
    /// [`tns_max_pasiem`] – na meranie hodnôt proti vzorom PCM konformančných tokov; prehrávanie ho nepoužíva.
    pub fn nastav_tns_max_pasiem(&mut self, dlhe: u16, kratke: u16) {
        self.tns_max = Some([dlhe, kratke]);
    }

    pub fn konfiguracia(&self) -> &KonfiguraciaAac {
        &self.konf
    }

    /// **H146 (A, 9. 12. 2026) – voľba, predvolene vypnutá: zmiešanie na stereo pred bankou filtrov.**
    /// `koeficienty[c]` = (ľavý, pravý) pre kanál `c` dekodéra (poradie, v akom [`Self::dekoduj`] vracia kanály bez
    /// voľby – poradie prvkov alebo PCE). Pri `true` vracia [`Self::dekoduj`] odteraz **2 kanály** (ľavý, pravý) –
    /// `Σ k · kanál` bez orezania (obmedzovač a zaokrúhlenie robí volajúci), spektrá kanálov s rovnakými oknami sa
    /// zmiešajú pred IMDCT ([`PredBankou`]): pri 5.1 s rovnakými oknami 2 IMDCT namiesto 6, LFE s nulovými
    /// koeficientmi sa nesyntetizuje. Od dekódovania po kanáloch a zmiešania po banke sa líši len zaokrúhlením
    /// `f32` (nie je bitovo rovnaké – skúšky `zmiesanie_pred_bankou_*`).
    ///
    /// `false` (voľba ostane vypnutá): SBR/PS (HE-AAC – SBR spracúva časový signál kanála nelineárne), už
    /// dekódovaný blok (prekrytie bánk po kanáloch by sa stratilo – volá sa pred prvým blokom), menej ako 3
    /// koeficienty, iný počet než kanály rozloženia, koeficient nekonečný alebo všetky nulové. Raz zapnutá ostane.
    pub fn zmiesavaj_na_stereo_pred_bankou(&mut self, koeficienty: &[[f32; 2]]) -> bool {
        if self.pred_bankou.is_some() {
            return true;
        }
        let kanalov_ok = self.kanalov == 0 || self.kanalov == koeficienty.len();
        let koef_ok = koeficienty.iter().flatten().all(|k| k.is_finite())
            && koeficienty.iter().flatten().any(|&k| k != 0.0);
        if self.sbr_fs.is_some()
            || self.konf.ps
            || !self.kanaly.is_empty()
            || koeficienty.len() < 3
            || koeficienty.len() > NAJVIAC_KANALOV
            || !kanalov_ok
            || !koef_ok
        {
            return false;
        }
        self.pred_bankou = Some(Box::new(PredBankou::nove(koeficienty.to_vec())));
        true
    }

    /// H146: štatistika zmiešania pred bankou – (IMDCT rámcov, blokov); `None` = voľba vypnutá. Bez voľby by
    /// bolo IMDCT = kanály × bloky.
    pub fn transformacii_pred_bankou(&self) -> Option<(u64, u64)> {
        self.pred_bankou.as_ref().map(|z| (z.transformacii, z.blokov))
    }

    /// **Implicitné SBR:** konfigurácia bez SBR s jadrom do 24 kHz (MP4/ADTS bez signalizácie HE-AAC) – skúšobne
    /// dekóduje prvú jednotku s SBR; ak obsahuje údaje SBR, zapne SBR s dvojnásobnou frekvenciou (pri mono aj PS).
    /// Volá sa pred prvým [`DekoderAac::dekoduj`]; vráti, či sa SBR zaplo.
    pub fn zisti_implicitne_sbr(&mut self, prva: &[u8]) -> bool {
        let k = &self.konf;
        if self.sbr_fs.is_some()
            || k.frekvencia > 24_000
            || k.typ_objektu != AOT_LC
            || self.pred_bankou.is_some()
        {
            return false;
        }
        let mut skusobna = k.clone();
        skusobna.sbr = Some(2 * k.frekvencia);
        let Ok(mut d) = Self::novy_vratane_sbr(skusobna.clone()) else { return false };
        let mut v = Vec::new();
        if d.dekoduj(prva, &mut v).is_err() || d.pocty().sbr == 0 {
            return false;
        }
        let pce = self.konf.pce.clone();
        let Ok(novy) = Self::novy_vratane_sbr(skusobna) else { return false };
        *self = novy;
        self.nastav_mapu(&pce);
        true
    }

    /// Rozloženie kanálov z PCE (kap. 2.2.2.1: predné, bočné, zadné, LFE).
    fn nastav_mapu(&mut self, prvky: &[(u8, u8)]) {
        if prvky.is_empty() || crate::konfiguracia::sirka_prvkov(prvky) > NAJVIAC_KANALOV {
            return;
        }
        self.mapa.clear();
        self.kanalov = 0;
        for &(typ, znacka) in prvky {
            self.mapa.push((typ, znacka, self.kanalov));
            self.kanalov += if typ == prvok::CPE { 2 } else { 1 };
        }
        self.mapa_z_pce = true;
    }

    /// Dekóduje jeden `raw_data_block` do `vystup`: planárne f32 (±1,0), 1024 vzoriek na kanál (vektory sa použijú
    /// znova). Kanály idú v poradí PCE, inak v poradí prvkov prvého bloku; prvok sa priradí kanálu podľa značky
    /// (PCE), inak podľa poradia prvkov rovnakého typu v bloku. Dekódovanie má fázy: prvky (spektrum po PNS a
    /// stereu) → väzby CCE pred TNS → TNS → väzby po TNS → banka filtrov → nezávislé väzby v časovej oblasti. Pri
    /// chybe v bloku sa banky filtrov nezmenia (ďalší rámec pokračuje).
    pub fn dekoduj(&mut self, blok: &[u8], vystup: &mut Vec<Vec<f32>>) -> Vysledok<()> {
        self.sbr_ramce.clear();
        let idx = self.konf.index_frekvencie;
        let mut b = Bity::nove(blok);
        let mut p = Pocty::default();
        for k in &mut self.kanaly {
            k.v_bloku = false;
        }
        self.vyskyty.clear();
        self.vazby.clear();
        let nova_mapa = !self.mapa_z_pce && self.kanalov == 0;
        if nova_mapa {
            // rozloženie podľa poradia prvkov sa tvorí znova, kým prvý blok neprejde bez chyby
            self.mapa.clear();
        }
        // posledný SCE/CPE (typ, prvý kanál) – k nemu patrí nasledujúci výplňový prvok s SBR
        let mut posledny: Option<(u8, usize)> = None;
        loop {
            let id = b.citaj(3)? as u8;
            match id {
                prvok::SCE | prvok::LFE => {
                    let znacka = b.citaj(4)? as u8;
                    syntax::citaj_kanal(&mut b, None, idx, &mut self.lavy)?;
                    if id == prvok::LFE {
                        p.lfe += 1
                    } else {
                        p.sce += 1
                    }
                    let ch = self.kanal_prvku(id, znacka)?;
                    self.sce(ch, &mut p)?;
                    posledny = Some((id, ch));
                }
                prvok::CPE => {
                    let znacka = b.citaj(4)? as u8;
                    let spolocne = if b.bit()? {
                        let i = syntax::citaj_ics_info(&mut b, idx)?;
                        let ms = syntax::citaj_ms(&mut b, &i, &mut self.ms)?;
                        Some((i, ms))
                    } else {
                        None
                    };
                    let ics = spolocne.as_ref().map(|(i, _)| i);
                    syntax::citaj_kanal(&mut b, ics, idx, &mut self.lavy)?;
                    syntax::citaj_kanal(&mut b, ics, idx, &mut self.pravy)?;
                    p.cpe += 1;
                    let ch = self.kanal_prvku(id, znacka)?;
                    self.cpe(ch, spolocne.map(|(_, ms)| ms), &mut p)?;
                    posledny = Some((id, ch));
                }
                prvok::CCE => {
                    self.cce(&mut b)?;
                    p.cce += 1;
                }
                prvok::DSE => {
                    syntax::preskoc_dse(&mut b)?;
                    p.dse += 1;
                }
                prvok::PCE => {
                    let prvky = crate::konfiguracia::citaj_pce(&mut b)?;
                    if self.mapa.is_empty() {
                        self.nastav_mapu(&prvky);
                    }
                    p.pce += 1;
                }
                prvok::FIL => {
                    match (self.sbr_fs, posledny) {
                        (Some(fs), Some((typ, ch))) if typ != prvok::LFE => {
                            self.fil_sbr(&mut b, fs, typ, ch, &mut p)?
                        }
                        _ => syntax::preskoc_fil(&mut b)?,
                    }
                    p.fil += 1;
                }
                _ => break, // ID_END
            }
        }
        if nova_mapa && !self.mapa_z_pce {
            // rozloženie podľa poradia prvkov platí od prvého úspešného bloku
            self.kanalov = self
                .mapa
                .iter()
                .map(|&(t, _, ch)| ch + if t == prvok::CPE { 2 } else { 1 })
                .max()
                .unwrap_or(0);
        }
        self.pridaj_vazby(false)?;
        let tns_max = self.tns_max;
        for st in self.kanaly.iter_mut().filter(|k| k.v_bloku) {
            Self::tns_kanala(&st.ics, st.tns.as_ref(), idx, tns_max, &mut st.spektrum)?;
        }
        self.pridaj_vazby(true)?;
        if let Some(z) = self.pred_bankou.as_deref_mut() {
            // H146: zmiešanie na stereo pred bankou filtrov (voľba)
            z.syntetizuj(&self.kanaly, self.kanalov, vystup)?;
            self.pridaj_nezavisle(vystup)?;
            self.pocty.pripocitaj(&p);
            return Ok(());
        }
        vystup.resize_with(self.kanalov, Vec::new);
        vystup.truncate(self.kanalov);
        for (ch, v) in vystup.iter_mut().enumerate() {
            v.clear();
            match self.kanaly.get_mut(ch).filter(|k| k.v_bloku) {
                Some(st) => {
                    st.banka.syntetizuj(&st.spektrum, st.ics.sekvencia, st.ics.tvar, &mut self.pcm);
                    v.extend(self.pcm.iter().map(|x| x * NA_JEDNOTKU));
                }
                None => v.resize(DLZKA_RAMCA, 0.0),
            }
        }
        self.pridaj_nezavisle(vystup)?;
        if let Some(fs) = self.sbr_fs {
            self.sbr_vystup(fs, vystup);
        }
        self.pocty.pripocitaj(&p);
        Ok(())
    }

    /// Výplňový prvok pri SBR: `EXT_SBR_DATA[_CRC]` sa prečíta do SBR prvku `(typ, ch)`, iné rozšírenia sa preskočia.
    fn fil_sbr(&mut self, b: &mut Bity, fs: u32, typ: u8, ch: usize, p: &mut Pocty) -> Vysledok<()> {
        let mut n = b.citaj(4)? as usize;
        if n == 15 {
            n += b.citaj(8)? as usize;
            n -= 1;
        }
        let mut data = Vec::with_capacity(n);
        for _ in 0..n {
            data.push(b.citaj(8)? as u8);
        }
        let mut sb = Bity::nove(&data);
        let Ok(typ_rozsirenia) = sb.citaj(4) else { return Ok(()) };
        if typ_rozsirenia == EXT_SBR_DATA || typ_rozsirenia == EXT_SBR_DATA_CRC {
            let kanalov = if typ == prvok::CPE { 2 } else { 1 };
            let prvok_sbr = self.sbr_prvok(ch, kanalov, fs);
            let ps_pred = prvok_sbr.ramcov_s_ps;
            match prvok_sbr.citaj(&mut sb, typ_rozsirenia == EXT_SBR_DATA_CRC) {
                Ok(()) => {
                    p.sbr += 1;
                    if let Some(h) = prvok_sbr.hlavicka()
                        && !self.sbr_hlavicky.contains(&h)
                        && self.sbr_hlavicky.len() < 8
                    {
                        self.sbr_hlavicky.push(h);
                    }
                    let prvok_sbr = self.sbr_prvok(ch, kanalov, fs);
                    let ps_teraz = prvok_sbr.ramcov_s_ps;
                    let vlastnosti = prvok_sbr.vlastnosti();
                    p.ps += (ps_teraz - ps_pred) as u32;
                    if let Some(v) = vlastnosti {
                        self.sbr_ramce.push(v);
                        p.sbr_var += u32::from(v.premenna_mriezka);
                        p.sbr_sin += u32::from(v.sinusovky);
                        p.sbr_vaz += u32::from(v.vazba);
                        p.sbr_pre += u32::from(v.prechod);
                        p.sbr_reset += u32::from(v.reset);
                        p.ps_34 += u32::from(v.ps_34);
                        p.ps_ipd += u32::from(v.ps_ipd_opd);
                        p.ps_jem += u32::from(v.ps_jemna);
                        p.ps_rb += u32::from(v.ps_rb);
                    }
                }
                Err(_) => p.sbr_chyby += 1,
            }
        }
        Ok(())
    }

    /// SBR prvok s prvým kanálom `ch` (vytvorí sa pri prvom použití, pri zmene šírky nanovo).
    fn sbr_prvok(&mut self, ch: usize, kanalov: usize, fs: u32) -> &mut PrvokSbr {
        if self.sbr.len() <= ch {
            self.sbr.resize_with(ch + 1, || None);
        }
        let ps = self.konf.ps && kanalov == 1 && ch == 0;
        let s = &mut self.sbr[ch];
        if s.as_ref().is_none_or(|x| x.kanalov() != kanalov) {
            *s = Some(if ps { PrvokSbr::novy_s_ps(fs) } else { PrvokSbr::novy(fs, kanalov) });
        }
        s.as_mut().unwrap()
    }

    /// SBR na výstupe bloku: každý prvok rozloženia (LFE len prevzorkuje) → 2048 vzoriek na kanál (v režime
    /// „downsampled“ 1024).
    fn sbr_vystup(&mut self, fs: u32, vystup: &mut Vec<Vec<f32>>) {
        let prvky: Vec<(u8, usize)> = self.mapa.iter().map(|&(t, _, ch)| (t, ch)).collect();
        // 2048 vzoriek, v režime „downsampled“ 1024 (32-pásmová syntéza podľa dĺžky výstupu)
        let dlzka = self.konf.vzoriek_vystupu();
        if self.konf.ps && vystup.len() == 1 {
            // PS: mono prvok → 2 výstupné kanály
            vystup.push(Vec::new());
        }
        let mut hotove = vec![false; vystup.len()];
        for (typ, ch) in prvky {
            let kanalov = if typ == prvok::CPE { 2 } else { 1 };
            if ch + kanalov > vystup.len() || hotove[ch] {
                continue;
            }
            // SBR počíta v mierke 16-bitového PCM (E_Orig = 64·2^(amp·E) je v nej, N5203 kap. 5.3.5)
            let jadra: Vec<Vec<f32>> = vystup[ch..ch + kanalov]
                .iter()
                .map(|v| v.iter().map(|x| x / NA_JEDNOTKU).collect())
                .collect();
            let vystupnych = self.sbr_prvok(ch, kanalov, fs).vystupnych_kanalov().min(vystup.len() - ch);
            for v in &mut vystup[ch..ch + vystupnych] {
                v.clear();
                v.resize(dlzka, 0.0);
            }
            let jadra_ref: Vec<&[f32]> = jadra.iter().map(|j| &j[..DLZKA_RAMCA]).collect();
            let mut vystupy: Vec<&mut [f32]> =
                vystup[ch..ch + vystupnych].iter_mut().map(|v| v.as_mut_slice()).collect();
            self.sbr_prvok(ch, kanalov, fs).spracuj(&jadra_ref, &mut vystupy);
            for v in &mut vystup[ch..ch + vystupnych] {
                v.iter_mut().for_each(|x| *x *= NA_JEDNOTKU);
            }
            hotove[ch..ch + vystupnych].iter_mut().for_each(|h| *h = true);
        }
        // kanály mimo rozloženia (nemali by byť): ticho s dĺžkou výstupu
        for (v, h) in vystup.iter_mut().zip(hotove) {
            if !h {
                v.clear();
                v.resize(dlzka, 0.0);
            }
        }
    }

    /// Poradie výskytu kľúča (typ, značka) v bloku.
    fn vyskyt(&mut self, typ: u8, znacka: u8) -> usize {
        match self.vyskyty.iter_mut().find(|v| v.0 == typ && v.1 == znacka) {
            Some(v) => {
                v.2 += 1;
                v.2 - 1
            }
            None => {
                self.vyskyty.push((typ, znacka, 1));
                0
            }
        }
    }

    /// Prvý kanál prvku v bloku podľa rozloženia: pri PCE podľa značky (ak značka v PCE nie je, podľa poradia
    /// prvkov rovnakého typu), inak podľa poradia prvkov rovnakého typu; v prvom bloku bez PCE rozloženie vytvára.
    fn kanal_prvku(&mut self, typ: u8, znacka: u8) -> Vysledok<usize> {
        let n_znacky = self.vyskyt(typ, znacka);
        let n_typu = self.vyskyt(typ, u8::MAX);
        let sirka = if typ == prvok::CPE { 2 } else { 1 };
        let podla_znacky = || self.mapa.iter().filter(|m| m.0 == typ && m.1 == znacka).nth(n_znacky);
        let podla_typu = || self.mapa.iter().filter(|m| m.0 == typ).nth(n_typu);
        let najdeny = if self.mapa_z_pce { podla_znacky().or_else(podla_typu) } else { podla_typu() };
        let ch = match najdeny.map(|m| m.2) {
            Some(ch) => ch,
            None if !self.mapa_z_pce && self.kanalov == 0 => {
                let ch = self
                    .mapa
                    .iter()
                    .map(|&(t, _, c)| c + if t == prvok::CPE { 2 } else { 1 })
                    .max()
                    .unwrap_or(0);
                if ch + sirka > NAJVIAC_KANALOV {
                    return Err(Chyba::MimoRozsahu(format!("AAC: viac ako {NAJVIAC_KANALOV} kanálov")));
                }
                self.mapa.push((typ, znacka, ch));
                ch
            }
            None => {
                return Err(Chyba::PoskodeneData(format!(
                    "AAC: prvok {typ} so značkou {znacka} nie je v rozložení kanálov"
                )));
            }
        };
        while self.kanaly.len() < ch + sirka {
            let i = self.kanaly.len() as u32;
            self.kanaly.push(StavKanala {
                banka: BankaFiltrov::novy(),
                sum: GeneratorSumu::pre_kanal(i),
                spektrum: Box::new([0.0; DLZKA_RAMCA]),
                ics: IcsInfo::default(),
                tns: None,
                v_bloku: false,
            });
        }
        if self.kanaly[ch..ch + sirka].iter().any(|k| k.v_bloku) {
            return Err(Chyba::PoskodeneData("AAC: kanál dvakrát v jednom bloku".into()));
        }
        Ok(ch)
    }

    fn pocitaj_ics(i: &IcsInfo, k: &Kanal, p: &mut Pocty) {
        match i.sekvencia {
            SekvenciaOkien::LenDlhe => p.dlhe += 1,
            SekvenciaOkien::DlheStart => p.start += 1,
            SekvenciaOkien::OsemKratkych => p.kratke += 1,
            SekvenciaOkien::DlheStop => p.stop += 1,
        }
        if i.tvar == TvarOkna::Kbd {
            p.kbd += 1;
        }
        if k.tns.is_some() {
            p.tns += 1;
        }
        if k.pulzy {
            p.pulz += 1;
        }
        if k.knihy.contains(&crate::spektrum::KNIHA_SUM) {
            p.pns += 1;
        }
    }

    /// Spektrum kanála po PNS (bez TNS): pásma, inverzná kvantizácia, šum.
    fn spektrum(k: &Kanal, idx: u8, pasma: &mut [Pasmo], spektrum: &mut [f32; DLZKA_RAMCA]) -> Vysledok<()> {
        let r = rozlozenie(&k.ics, idx)?;
        pasma_z_knih(&r, &k.knihy, &k.hodnoty, pasma).map_err(chyba_spektra)?;
        inverzne_kvantuj(&k.kvanty, &r, pasma, spektrum).map_err(chyba_spektra)
    }

    /// TNS kanála (N2203 kap. 3.8.3: rád = min(order, TNS_MAX_ORDER) – koeficienty nad ním sa nepoužijú).
    fn tns_kanala(
        ics: &IcsInfo,
        okna: Option<&[OknoTns; SKUPIN]>,
        idx: u8,
        tns_max: Option<[u16; 2]>,
        spektrum: &mut [f32; DLZKA_RAMCA],
    ) -> Vysledok<()> {
        let Some(okna) = okna else { return Ok(()) };
        let skupiny = ics.skupiny()?;
        let r = rozlozenie(ics, idx)?;
        let max_pasiem = match tns_max {
            Some(t) => t[ics.kratke() as usize],
            None => tns_max_pasiem(idx, ics.kratke()),
        };
        let limity = LimityTns::lc(skupiny, max_pasiem);
        let okna = okna.map(|mut o| {
            for f in o.filtre.iter_mut() {
                f.rad = f.rad.min(limity.max_rad);
            }
            o
        });
        tns(spektrum, &r, limity, &okna).map_err(chyba_spektra)
    }

    fn sce(&mut self, ch: usize, p: &mut Pocty) -> Vysledok<()> {
        let idx = self.konf.index_frekvencie;
        let k = &*self.lavy;
        Self::pocitaj_ics(&k.ics, k, p);
        let st = &mut self.kanaly[ch];
        Self::spektrum(k, idx, &mut self.pasma_l, &mut st.spektrum)?;
        dopln_sum(&mut st.spektrum, &rozlozenie(&k.ics, idx)?, &self.pasma_l, &mut st.sum)
            .map_err(chyba_spektra)?;
        (st.ics, st.tns, st.v_bloku) = (k.ics, k.tns, true);
        Ok(())
    }

    fn cpe(&mut self, ch: usize, ms: Option<u8>, p: &mut Pocty) -> Vysledok<()> {
        let idx = self.konf.index_frekvencie;
        let (l, r) = (&*self.lavy, &*self.pravy);
        Self::pocitaj_ics(&l.ics, l, p);
        Self::pocitaj_ics(&r.ics, r, p);
        let (stav_l, stav_r) = {
            let (a, b) = self.kanaly.split_at_mut(ch + 1);
            (&mut a[ch], &mut b[0])
        };
        Self::spektrum(l, idx, &mut self.pasma_l, &mut stav_l.spektrum)?;
        Self::spektrum(r, idx, &mut self.pasma_r, &mut stav_r.spektrum)?;
        match ms {
            Some(ms_pritomne) => {
                // spoločné okno: PNS páru (spoločný šum pri M/S), potom M/S a intenzitné stereo
                let roz = rozlozenie(&l.ics, idx)?;
                let maska = MsMaska::z_bitov(ms_pritomne, &self.ms[..]).map_err(chyba_spektra)?;
                if ms_pritomne > 0 {
                    p.ms += 1;
                }
                if self.pasma_r.iter().any(|x| matches!(x, Pasmo::Intenzita { .. })) {
                    p.is += 1;
                }
                dopln_sum_par(
                    &mut stav_l.spektrum,
                    &mut stav_r.spektrum,
                    &roz,
                    &self.pasma_l,
                    &self.pasma_r,
                    maska,
                    &mut stav_l.sum,
                    &mut stav_r.sum,
                )
                .map_err(chyba_spektra)?;
                stereo(&mut stav_l.spektrum, &mut stav_r.spektrum, &roz, &self.pasma_l, &self.pasma_r, maska)
                    .map_err(chyba_spektra)?;
            }
            None => {
                for (k, pasma, st) in [(l, &self.pasma_l, &mut *stav_l), (r, &self.pasma_r, &mut *stav_r)] {
                    dopln_sum(&mut st.spektrum, &rozlozenie(&k.ics, idx)?, pasma, &mut st.sum)
                        .map_err(chyba_spektra)?;
                }
            }
        }
        (stav_l.ics, stav_l.tns, stav_l.v_bloku) = (l.ics, l.tns, true);
        (stav_r.ics, stav_r.tns, stav_r.v_bloku) = (r.ics, r.tns, true);
        Ok(())
    }

    /// `coupling_channel_element`: hlavička, vložený kanál (spektrum po PNS a vlastnom TNS) a zisky. Pripočíta sa
    /// po dekódovaní všetkých prvkov bloku.
    fn cce(&mut self, b: &mut Bity) -> Vysledok<()> {
        let idx = self.konf.index_frekvencie;
        let hlavicka = syntax::citaj_hlavicku_vazby(b)?;
        syntax::citaj_kanal(b, None, idx, &mut self.lavy)?;
        let zisky = syntax::citaj_zisky_vazby(b, &hlavicka, &self.lavy)?;
        let k = &*self.lavy;
        let i = match self.stav_vazieb.iter().position(|s| s.znacka == hlavicka.znacka) {
            Some(i) => i,
            None => {
                self.stav_vazieb.push(StavVazby {
                    znacka: hlavicka.znacka,
                    banka: BankaFiltrov::novy(),
                    sum: GeneratorSumu::pre_kanal(NAJVIAC_KANALOV as u32 + u32::from(hlavicka.znacka)),
                });
                self.stav_vazieb.len() - 1
            }
        };
        let mut spektrum = Box::new([0.0f32; DLZKA_RAMCA]);
        Self::spektrum(k, idx, &mut self.pasma_l, &mut spektrum)?;
        dopln_sum(&mut spektrum, &rozlozenie(&k.ics, idx)?, &self.pasma_l, &mut self.stav_vazieb[i].sum)
            .map_err(chyba_spektra)?;
        // vlastné TNS kanála väzby vždy (aj pri väzbe pred TNS cieľa) – zmerané na tokoch ISO al07 (4. 12.):
        // bez neho K 7–8, s ním al07_16 K 24
        Self::tns_kanala(&k.ics, k.tns.as_ref(), idx, self.tns_max, &mut spektrum)?;
        self.vazby.push(Vazba { hlavicka, ics: k.ics, spektrum, zisky });
        Ok(())
    }

    /// Kanály cieľa väzby a ich zoznamy ziskov.
    fn ciele(&self, v: &Vazba) -> Vysledok<Vec<(usize, usize)>> {
        let mut von = Vec::new();
        for c in &v.hlavicka.ciele {
            let typ = if c.cpe { prvok::CPE } else { prvok::SCE };
            let Some(&(_, _, ch)) = self.mapa.iter().find(|m| m.0 == typ && m.1 == c.znacka) else {
                return Err(Chyba::PoskodeneData(format!("AAC: cieľ väzby {typ}/{} chýba", c.znacka)));
            };
            for (posun, zoznam) in [(0, c.zoznam_l), (1, c.zoznam_r)] {
                if let Some(z) = zoznam
                    && self.kanaly.get(ch + posun).is_some_and(|k| k.v_bloku)
                {
                    von.push((ch + posun, z));
                }
            }
        }
        Ok(von)
    }

    /// Závislé väzby v spektre: cieľ += zisk pásma · spektrum väzby (pásma podľa okien väzby).
    fn pridaj_vazby(&mut self, po_tns: bool) -> Vysledok<()> {
        let idx = self.konf.index_frekvencie;
        let vazby = std::mem::take(&mut self.vazby);
        let vysledok = (|| {
            for v in vazby.iter().filter(|v| !v.hlavicka.nezavisla && v.hlavicka.po_tns == po_tns) {
                let roz = rozlozenie(&v.ics, idx)?;
                for (ch, z) in self.ciele(v)? {
                    let (zisky, ciel) = (&v.zisky[z], &mut self.kanaly[ch].spektrum);
                    roz.pre_kazde(|i, rozsah| {
                        for x in rozsah {
                            ciel[x] += zisky[i] * v.spektrum[x];
                        }
                    });
                }
            }
            Ok(())
        })();
        self.vazby = vazby;
        vysledok
    }

    /// Nezávislé väzby: vlastná banka filtrov a pripočítanie k výstupu cieľa so spoločným ziskom zoznamu.
    fn pridaj_nezavisle(&mut self, vystup: &mut [Vec<f32>]) -> Vysledok<()> {
        let vazby = std::mem::take(&mut self.vazby);
        let vysledok = (|| {
            for v in vazby.iter().filter(|v| v.hlavicka.nezavisla) {
                let ciele = self.ciele(v)?;
                let Some(st) = self.stav_vazieb.iter_mut().find(|s| s.znacka == v.hlavicka.znacka) else {
                    continue;
                };
                st.banka.syntetizuj(&v.spektrum, v.ics.sekvencia, v.ics.tvar, &mut self.pcm);
                for (ch, z) in ciele {
                    let zisk = v.zisky[z][0] * NA_JEDNOTKU;
                    if let Some(pb) = self.pred_bankou.as_deref() {
                        // H146: výstup je zmiešaný – väzba ide do strán s koeficientmi cieľa
                        for (o, y) in vystup.iter_mut().enumerate().take(2) {
                            let k = pb.koef.get(ch).map_or(0.0, |k| k[o]) * zisk;
                            if k != 0.0 {
                                for (y, x) in y.iter_mut().zip(self.pcm.iter()) {
                                    *y += k * x;
                                }
                            }
                        }
                        continue;
                    }
                    for (y, x) in vystup[ch].iter_mut().zip(self.pcm.iter()) {
                        *y += zisk * x;
                    }
                }
            }
            Ok(())
        })();
        self.vazby = vazby;
        vysledok
    }

    /// Zabudne stav (prekrytie, predošlé okno) – po posune.
    pub fn reset(&mut self) {
        for k in &mut self.kanaly {
            k.banka.vynuluj();
        }
        for v in &mut self.stav_vazieb {
            v.banka.vynuluj();
        }
        if let Some(z) = self.pred_bankou.as_deref_mut() {
            z.vynuluj();
        }
    }

    /// Súčet počtov prvkov a nástrojov od vytvorenia.
    pub fn pocty(&self) -> Pocty {
        self.pocty
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Rámec ADTS: LC, 44,1 kHz, 2 kanály, `n` B spolu s hlavičkou.
    fn adts(n: usize, crc: bool) -> Vec<u8> {
        let mut v = vec![
            0xFF,
            if crc { 0xF0 } else { 0xF1 },
            (1 << 6) | (4 << 2),
            (2 << 6) | ((n >> 11) as u8 & 3),
            (n >> 3) as u8,
            ((n as u8 & 7) << 5) | 0x1F,
            0xFC,
        ];
        v.resize(n, 0xAA);
        v
    }

    #[test]
    fn hlavicka() {
        let h = hlavicka_adts(&adts(300, false)).unwrap();
        assert_eq!((h.dlzka_ramca, h.dlzka_hlavicky, h.blokov), (300, 7, 1));
        assert_eq!(h.konfiguracia.typ_objektu, AOT_LC);
        assert_eq!((h.konfiguracia.frekvencia, h.konfiguracia.konfiguracia_kanalov), (44_100, 2));
        assert_eq!(hlavicka_adts(&adts(300, true)).unwrap().dlzka_hlavicky, 9);
        assert!(hlavicka_adts(&[0xFF, 0xF1]).is_err());
        assert!(hlavicka_adts(&[0x12; 9]).is_err());
        assert!(hlavicka_adts(&adts(8, true)[..8]).is_err(), "rámec 8 B je kratší než hlavička s CRC");
    }

    #[test]
    fn rozdelenie_ramcov() {
        let mut d = adts(100, false);
        d.extend(adts(150, true));
        d.extend(adts(80, false));
        let r: Vec<_> = ramce_adts(&d).collect::<Vysledok<Vec<_>>>().unwrap();
        assert_eq!(r.iter().map(|(_, t)| t.len()).collect::<Vec<_>>(), vec![93, 141, 73]);
        d.truncate(d.len() - 10);
        let r: Vec<_> = ramce_adts(&d).collect();
        assert_eq!(r.len(), 3);
        assert!(r[2].is_err(), "orezaný posledný rámec");
    }

    #[test]
    fn poradie() {
        for k in 1..=7u8 {
            let p = poradie_kanalov(k).unwrap();
            let mut s = p.to_vec();
            s.sort_unstable();
            assert_eq!(s, (0..p.len()).collect::<Vec<_>>(), "permutácia pre {k}");
        }
        assert!(poradie_kanalov(0).is_none() && poradie_kanalov(8).is_none());
    }

    #[test]
    fn co_dekoder_nevie() {
        let k = hlavicka_adts(&adts(100, false)).unwrap().konfiguracia;
        assert!(DekoderAac::novy(k.clone()).is_ok(), "AAC-LC 44,1 kHz");
        // HE-AAC (SBR_OVERENE): dvojnásobná frekvencia aj „downsampled“ (SBR = jadro); iný pomer nie
        assert!(DekoderAac::novy(KonfiguraciaAac { sbr: Some(88_200), ..k.clone() }).is_ok());
        assert!(DekoderAac::novy(KonfiguraciaAac { sbr: Some(44_100), ..k.clone() }).is_ok());
        let he = KonfiguraciaAac { sbr: Some(32_000), ..k.clone() };
        assert!(matches!(DekoderAac::novy(he), Err(Chyba::MimoRozsahu(_))));
        let main = KonfiguraciaAac { typ_objektu: 1, ..k.clone() };
        assert!(matches!(DekoderAac::novy(main), Err(Chyba::MimoRozsahu(_))));
        let f96 = KonfiguraciaAac { index_frekvencie: 0, frekvencia: 96_000, ..k.clone() };
        assert!(DekoderAac::novy(f96).is_ok(), "96 kHz má pásma (FCD N2203 tab. 2.14, zmerané H22)");
        let f7350 = KonfiguraciaAac { index_frekvencie: 12, frekvencia: 7_350, ..k };
        let e = DekoderAac::novy(f7350).unwrap_err();
        assert!(matches!(e, Chyba::MimoRozsahu(_)) && e.to_string().contains("7350"), "{e}");
        let mut p = Pocty { sce: 1, ..Pocty::default() };
        p.pripocitaj(&Pocty { sce: 2, tns: 3, ..Pocty::default() });
        assert_eq!((p.sce, p.polozky()[15]), (3, ("tns", 3)));
    }

    /// Blok HE-AAC: SCE s tichom a výplňový prvok s SBR (hlavička + jedna obálka); s `ps` aj rozšírenie PS
    /// (IID +25 dB v 10 pásmach). Vráti blok a konfiguráciu.
    fn blok_he(ps: bool) -> (Vec<u8>, KonfiguraciaAac) {
        blok_he_pri(ps, None)
    }

    /// Ako [`blok_he`] s inou frekvenciou jadra (index `sampling_frequency_index`).
    fn blok_he_pri(ps: bool, index: Option<u8>) -> (Vec<u8>, KonfiguraciaAac) {
        crate::skusobne::blok_he(ps, index)
    }

    /// Meranie rýchlosti HE-AAC (len ručne: `cargo test --release -- --ignored meranie_he --nocapture`).
    #[test]
    #[ignore]
    fn meranie_he() {
        for ps in [false, true] {
            let (blok, k) = blok_he(ps);
            let fs = k.sbr.unwrap();
            let mut d = DekoderAac::novy_vratane_sbr(k).unwrap();
            let mut v = Vec::new();
            let ramcov = 2000;
            let t = std::time::Instant::now();
            for _ in 0..ramcov {
                d.dekoduj(&blok, &mut v).unwrap();
            }
            let s = t.elapsed().as_secs_f64();
            let realny = ramcov as f64 * 2048.0 / f64::from(fs);
            eprintln!(
                "HE-AAC{}: {ramcov} rámcov za {s:.3} s = {:.0}× reálny čas",
                if ps { " v2" } else { "" },
                realny / s
            );
        }
        // cena SBR oproti samotnému jadru (ten istý blok; bez SBR v konfigurácii sa výplňový prvok preskočí)
        let (blok, k) = blok_he(false);
        for sbr in [None, k.sbr] {
            let mut d =
                DekoderAac::novy_vratane_sbr(KonfiguraciaAac { sbr, ps: false, ..k.clone() }).unwrap();
            let mut v = Vec::new();
            let ramcov = 2000;
            let t = std::time::Instant::now();
            for _ in 0..ramcov {
                d.dekoduj(&blok, &mut v).unwrap();
            }
            let s = t.elapsed().as_secs_f64();
            let realny = ramcov as f64 * 1024.0 / f64::from(k.frekvencia);
            eprintln!("jadro {} Hz, SBR {:?}: {:.0}× reálny čas", k.frekvencia, sbr, realny / s);
        }
    }

    /// HE-AAC: SCE s tichom a výplňový prvok s SBR → 2048 vzoriek, údaje SBR prečítané.
    #[test]
    fn ticho_so_sbr() {
        let (blok, k) = blok_he(false);
        assert!(DekoderAac::novy(k.clone()).is_err() || SBR_OVERENE);
        let mut d = DekoderAac::novy_vratane_sbr(k).unwrap();
        let mut v = Vec::new();
        for _ in 0..3 {
            d.dekoduj(&blok, &mut v).unwrap();
        }
        // mono HE-AAC → implicitné PS: 2 kanály, bez údajov PS rovnaké
        assert_eq!(v.len(), 2);
        assert!(v[0].len() == 2048 && v[0].iter().all(|x| x.is_finite()));
        assert_eq!(v[0], v[1]);
        assert_eq!((d.pocty().sbr, d.pocty().sbr_chyby, d.pocty().fil), (3, 0, 3));
        // štatistika pre rozhodcu: jedna hlavička, reset len pri prvej
        assert_eq!(d.sbr_opis_hlaviciek().len(), 1);
        assert_eq!(d.pocty().sbr_reset, 1);
        // bez SBR v konfigurácii sa výplňový prvok preskočí a výstup má 1024 vzoriek
        let mut d2 = DekoderAac::novy(hlavicka_adts(&adts(100, false)).unwrap().konfiguracia).unwrap();
        d2.dekoduj(&blok, &mut v).unwrap();
        assert_eq!((v[0].len(), d2.pocty().sbr), (1024, 0));
    }

    /// Režim „downsampled“: SBR na frekvencii jadra → 1024 vzoriek na kanál (32-pásmová syntéza), tabuľky SBR
    /// pre dvojnásobok jadra.
    #[test]
    fn sbr_v_rezime_downsampled() {
        let (blok, mut k) = blok_he(false);
        k.sbr = Some(k.frekvencia);
        assert_eq!((k.vystupna_frekvencia(), k.vzoriek_vystupu()), (k.frekvencia, 1024));
        let mut d = DekoderAac::novy_vratane_sbr(k).unwrap();
        let mut v = Vec::new();
        for _ in 0..3 {
            d.dekoduj(&blok, &mut v).unwrap();
        }
        assert_eq!(v.len(), 2);
        assert!(v[0].len() == 1024 && v[0].iter().all(|x| x.is_finite()));
        assert_eq!(v[0], v[1]);
        assert_eq!((d.pocty().sbr, d.pocty().sbr_chyby), (3, 0));
    }

    /// Implicitné SBR: konfigurácia bez SBR (jadro do 24 kHz) a prvá jednotka s údajmi SBR → SBR sa zapne.
    #[test]
    fn implicitne_sbr_z_prvej_jednotky() {
        // jadro 22,05 kHz (index 7) → SBR 44,1 kHz
        let (blok, mut k) = blok_he_pri(false, Some(7));
        let fs = k.sbr.take().unwrap();
        k.ps = false;
        let mut d = DekoderAac::novy_vratane_sbr(k.clone()).unwrap();
        assert!(d.zisti_implicitne_sbr(&blok));
        assert_eq!((d.konfiguracia().sbr, d.konfiguracia().ps, fs), (Some(fs), true, 44_100));
        let mut v = Vec::new();
        d.dekoduj(&blok, &mut v).unwrap();
        assert_eq!((v.len(), v[0].len()), (2, 2048));
        // jadro 44,1 kHz sa neskúša
        let (blok44, mut k44) = blok_he(false);
        k44.sbr = None;
        k44.ps = false;
        assert!(!DekoderAac::novy_vratane_sbr(k44).unwrap().zisti_implicitne_sbr(&blok44));
    }

    /// HE-AAC v2: mono SBR s PS → 2 kanály; IID +25 dB → ľavý kanál výrazne silnejší (šum SBR v hornom pásme).
    #[test]
    fn ticho_so_sbr_a_ps() {
        let (blok, k) = blok_he(true);
        let mut d = DekoderAac::novy_vratane_sbr(k).unwrap();
        let mut v = Vec::new();
        let (mut el, mut er) = (0f64, 0f64);
        for r in 0..4 {
            d.dekoduj(&blok, &mut v).unwrap();
            assert_eq!(v.len(), 2);
            assert!(v.iter().all(|c| c.len() == 2048 && c.iter().all(|x| x.is_finite())));
            if r >= 2 {
                el += v[0].iter().map(|&x| f64::from(x) * f64::from(x)).sum::<f64>();
                er += v[1].iter().map(|&x| f64::from(x) * f64::from(x)).sum::<f64>();
            }
        }
        assert_eq!((d.pocty().sbr, d.pocty().sbr_chyby), (4, 0));
        assert!(el > 0.0 && 10.0 * (el / er.max(1e-30)).log10() > 15.0, "L {el}, P {er}");
    }

    /// Najmenší rámec: SCE s tichom (global_gain 100, dlhé okno, max_sfb 0, bez nástrojov) a END → 1024 núl.
    #[test]
    fn ticho_sce() {
        let mut z = Vec::new();
        let mut n = 0usize;
        let mut pis = |h: u32, bitov: u32| {
            for i in (0..bitov).rev() {
                if n.is_multiple_of(8) {
                    z.push(0u8);
                }
                if (h >> i) & 1 == 1 {
                    *z.last_mut().unwrap() |= 0x80 >> (n % 8);
                }
                n += 1;
            }
        };
        // SCE, tag, global_gain, ics_info (vyhradený, ONLY_LONG, sínus, max_sfb 0, predikcia 0),
        // pulzy 0, TNS 0, gain control 0, END
        for (h, b) in
            [(0, 3), (0, 4), (100, 8), (0, 1), (0, 2), (0, 1), (0, 6), (0, 1), (0, 1), (0, 1), (0, 1), (7, 3)]
        {
            pis(h, b);
        }
        let k = hlavicka_adts(&adts(100, false)).unwrap().konfiguracia;
        let mut d = DekoderAac::novy(k).unwrap();
        let mut v = Vec::new();
        d.dekoduj(&z, &mut v).unwrap();
        assert_eq!(v.len(), 1);
        assert!(v[0].len() == 1024 && v[0].iter().all(|&x| x == 0.0));
        assert_eq!((d.pocty().sce, d.pocty().dlhe), (1, 1));
        // useknutý CCE → chyba, nie pád
        assert!(d.dekoduj(&[0b0100_0000], &mut v).is_err());
    }

    /// SCE a závislý CCE (cieľ SCE 0, ticho) → 1 kanál núl, CCE započítaný; CCE s neznámym cieľom → chyba.
    #[test]
    fn ticho_s_vazbou() {
        let bity = |polia: &[(u32, u32)]| {
            let mut z = Vec::new();
            for (n, bit) in
                polia.iter().flat_map(|&(h, b)| (0..b).rev().map(move |i| (h >> i) & 1)).enumerate()
            {
                if n.is_multiple_of(8) {
                    z.push(0u8);
                }
                *z.last_mut().unwrap() |= (bit as u8) << (7 - n % 8);
            }
            z
        };
        // individual_channel_stream: global_gain 100, ONLY_LONG, max_sfb 0, bez nástrojov
        let ics = [(100, 8), (0, 1), (0, 2), (0, 1), (0, 6), (0, 1), (0, 1), (0, 1), (0, 1)];
        let mut blok = vec![(0, 3), (0, 4)];
        blok.extend(ics);
        // CCE: značka 0, závislý, 1 cieľ SCE 0, pred TNS, bez znamienka, mierka 0, vložený kanál
        blok.extend([(2, 3), (0, 4), (0, 1), (0, 3), (0, 1), (0, 4), (0, 1), (0, 1), (0, 2)]);
        blok.extend(ics);
        blok.push((7, 3));
        let k = hlavicka_adts(&adts(100, false)).unwrap().konfiguracia;
        let mut d = DekoderAac::novy(k).unwrap();
        let mut v = Vec::new();
        d.dekoduj(&bity(&blok), &mut v).unwrap();
        assert_eq!(v.len(), 1);
        assert!(v[0].len() == 1024 && v[0].iter().all(|&x| x == 0.0));
        assert_eq!((d.pocty().sce, d.pocty().cce), (1, 1));
        // cieľ SCE so značkou 5 v rozložení nie je
        blok[2 + ics.len() + 5] = (5, 4);
        assert!(matches!(d.dekoduj(&bity(&blok), &mut v), Err(Chyba::PoskodeneData(_))));
    }

    /// H146: koeficienty 5.1 → stereo (ITU-R BS.775 normované na výkon ako `media::hdmi::zmiesanie_stereo`, H118)
    /// v poradí kanálov dekodéra C, L, R, Ls, Rs, LFE.
    const KOEF_51: [[f32; 2]; 6] =
        [[0.5, 0.5], [0.707_106_77, 0.0], [0.0, 0.707_106_77], [0.5, 0.0], [0.0, 0.5], [0.0, 0.0]];

    /// Pseudonáhodné čísla pre skúšky (LCG).
    struct Nahoda(u64);

    impl Nahoda {
        fn dalsie(&mut self) -> u32 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) as u32
        }
        /// rovnomerne v ⟨−1, 1)
        fn znamienkove(&mut self) -> f32 {
            self.dalsie() as f32 / (1u64 << 30) as f32 - 1.0
        }
    }

    /// Ďalšia sekvencia okien kanála podľa povolených prechodov (T403 tab. 2): po START len krátke, po krátkych
    /// krátke alebo STOP, inak dlhé alebo START.
    fn dalsia_sekvencia(predosla: SekvenciaOkien, n: &mut Nahoda, prepinat: bool) -> SekvenciaOkien {
        use SekvenciaOkien::*;
        let r = n.dalsie() % 4;
        match predosla {
            DlheStart => OsemKratkych,
            OsemKratkych if r < 2 => OsemKratkych,
            OsemKratkych => DlheStop,
            _ if prepinat && r == 0 => DlheStart,
            _ => LenDlhe,
        }
    }

    /// H146 (c): zmiešanie pred bankou = banky po kanáloch a zmiešanie po nich tými istými koeficientmi – aj pri
    /// prepínaní sekvencií a tvarov okien po kanáloch uprostred toku (skupiny sa menia rámec po rámci), pri kanáli
    /// mimo bloku a po resete. Odchýlka len zo zaokrúhlenia `f32` (najviac tisíciny najnižšieho bitu 16-bitového
    /// zvuku); počet IMDCT: rovnaké okná 2 na blok namiesto 6.
    #[test]
    fn zmiesanie_pred_bankou_ako_po_banke() {
        let mut kanaly: Vec<StavKanala> = (0..6)
            .map(|i| StavKanala {
                banka: BankaFiltrov::novy(),
                sum: GeneratorSumu::pre_kanal(i),
                spektrum: Box::new([0.0; DLZKA_RAMCA]),
                ics: IcsInfo::default(),
                tns: None,
                v_bloku: true,
            })
            .collect();
        let mut pb = PredBankou::nove(KOEF_51.to_vec());
        let mut n = Nahoda(146);
        let mut pcm = Box::new([0.0f32; DLZKA_RAMCA]);
        let mut v = Vec::new();
        let (mut najviac, mut sucet_e, mut sucet_s, mut vzoriek) = (0f64, 0f64, 0f64, 0usize);
        let mut kratkych = 0;
        for ramec in 0..600 {
            // 0–99 všetky kanály dlhé a sínus; 100–399 sekvencie a tvary náhodne po kanáloch; 400–599 tvary po
            // pároch, raz kanál mimo bloku, 500–519 ticho v zadných kanáloch; 300 reset
            let faza = ramec / 100;
            if ramec == 300 {
                pb.vynuluj();
                kanaly.iter_mut().for_each(|k| k.banka.vynuluj());
            }
            let tvar_bloku = TvarOkna::z_bitu((n.dalsie() % 2) as u8);
            for (c, k) in kanaly.iter_mut().enumerate() {
                k.v_bloku = !(ramec == 450 && c == 3);
                k.ics.sekvencia = match faza {
                    0 => SekvenciaOkien::LenDlhe,
                    _ => dalsia_sekvencia(k.ics.sekvencia, &mut n, true),
                };
                k.ics.tvar = match faza {
                    0 => TvarOkna::Sinus,
                    1..=3 => TvarOkna::z_bitu((n.dalsie() % 2) as u8),
                    _ if c % 2 == 1 => tvar_bloku,
                    _ => TvarOkna::z_bitu((n.dalsie() % 2) as u8),
                };
                kratkych += usize::from(k.ics.sekvencia == SekvenciaOkien::OsemKratkych);
                // spektrum klesajúce s frekvenciou, hlasitosť po rámcoch (−40 až 0 dB pod ~−10 dBFS)
                let hlas = 400_000.0 * 10f32.powf(-2.0 * (n.dalsie() % 100) as f32 / 100.0);
                for (i, x) in k.spektrum.iter_mut().enumerate() {
                    let f = if k.ics.sekvencia == SekvenciaOkien::OsemKratkych { i % 128 * 8 } else { i };
                    *x = hlas * n.znamienkove() / (1.0 + f as f32 / 64.0);
                }
                // ticho v zadných kanáloch (nulové spektrum sa nesyntetizuje)
                if (500..520).contains(&ramec) && c >= 3 {
                    k.spektrum.fill(0.0);
                }
            }
            // referencia: banky po kanáloch (ako dekódovanie bez voľby), zmiešanie po banke v f64
            let mut ref_l = vec![0f64; DLZKA_RAMCA];
            let mut ref_r = vec![0f64; DLZKA_RAMCA];
            for (c, k) in kanaly.iter_mut().enumerate().filter(|(_, k)| k.v_bloku) {
                k.banka.syntetizuj(&k.spektrum, k.ics.sekvencia, k.ics.tvar, &mut pcm);
                for (i, x) in pcm.iter().enumerate() {
                    let x = f64::from(x * NA_JEDNOTKU);
                    ref_l[i] += f64::from(KOEF_51[c][0]) * x;
                    ref_r[i] += f64::from(KOEF_51[c][1]) * x;
                }
            }
            let pred = pb.transformacii;
            pb.syntetizuj(&kanaly, 6, &mut v).unwrap();
            assert_eq!((v.len(), v[0].len()), (2, DLZKA_RAMCA));
            if faza == 0 {
                assert_eq!(pb.transformacii - pred, 2, "rovnaké okná: 2 IMDCT namiesto 6");
            }
            assert!(pb.transformacii - pred <= 5, "najviac 5 IMDCT (LFE sa nesyntetizuje)");
            if ramec == 450 || ramec == 451 {
                // kanál mimo bloku (poškodený tok): banka po kanáloch drží jeho prekrytie až do ďalšieho bloku
                // s kanálom, zmiešané prekrytie ho vydá hneď – líši sa len tento a nasledujúci rámec
                continue;
            }
            for (vy, re) in v.iter().zip([&ref_l, &ref_r]) {
                for (&a, &b) in vy.iter().zip(re.iter()) {
                    let e = (f64::from(a) - b) * 32768.0;
                    najviac = najviac.max(e.abs());
                    sucet_e += e * e;
                    sucet_s += b * b * 32768.0 * 32768.0;
                    vzoriek += 1;
                }
            }
        }
        assert!(kratkych > 300, "krátke okná: {kratkych}");
        let snr = 10.0 * (sucet_s / sucet_e.max(1e-30)).log10();
        let rms = (sucet_e / vzoriek as f64).sqrt();
        eprintln!("H146 pred bankou: najviac {najviac:.5} LSB16, RMS {rms:.6} LSB16, SNR {snr:.1} dB");
        assert!(najviac < 0.02 && snr > 120.0, "najviac {najviac} LSB16, SNR {snr} dB");
        // počet kanálov iný než koeficienty → chyba, nie pád
        assert!(matches!(pb.syntetizuj(&kanaly, 5, &mut v), Err(Chyba::PoskodeneData(_))));
    }

    /// H146: voľba sa zapne len pred prvým blokom, bez SBR/PS a s rozumnými koeficientmi; zapnutá s iným počtom
    /// kanálov v toku → chyba bloku, náhodné bloky bez pádu.
    #[test]
    fn zmiesanie_pred_bankou_podmienky() {
        let k = hlavicka_adts(&adts(100, false)).unwrap().konfiguracia;
        let k51 = KonfiguraciaAac { konfiguracia_kanalov: 6, ..k.clone() };
        let mut d = DekoderAac::novy(k51.clone()).unwrap();
        assert!(d.transformacii_pred_bankou().is_none(), "predvolene vypnuté");
        assert!(!d.zmiesavaj_na_stereo_pred_bankou(&KOEF_51[..2]), "menej ako 3 kanály");
        assert!(!d.zmiesavaj_na_stereo_pred_bankou(&[[0.0; 2]; 6]), "všetky nulové");
        assert!(!d.zmiesavaj_na_stereo_pred_bankou(&[[f32::NAN, 0.0]; 6]), "nekonečné");
        assert!(d.zmiesavaj_na_stereo_pred_bankou(&KOEF_51));
        assert!(d.zmiesavaj_na_stereo_pred_bankou(&KOEF_51), "raz zapnutá ostane");
        assert_eq!(d.transformacii_pred_bankou(), Some((0, 0)));
        // HE-AAC: SBR pracuje s časovým signálom kanála – nie
        let mut he = DekoderAac::novy(KonfiguraciaAac { sbr: Some(88_200), ..k51.clone() }).unwrap();
        assert!(!he.zmiesavaj_na_stereo_pred_bankou(&KOEF_51));
        // po dekódovanom bloku už nie (prekrytie bánk po kanáloch by sa stratilo)
        let (blok, _) = blok_he(false);
        let mut po = DekoderAac::novy(k51.clone()).unwrap();
        let mut v = Vec::new();
        let _ = po.dekoduj(&blok, &mut v);
        assert!(!po.zmiesavaj_na_stereo_pred_bankou(&KOEF_51));
        // tok s 1 kanálom pri koeficientoch pre 6 → chyba bloku (ako nezhoda kanálov v `media`)
        assert!(matches!(d.dekoduj(&blok, &mut v), Err(Chyba::PoskodeneData(_))));
        // náhodné bloky so zapnutou voľbou: bez pádu, výstup 2 kanály po 1024 alebo chyba
        let mut d = DekoderAac::novy(k51).unwrap();
        assert!(d.zmiesavaj_na_stereo_pred_bankou(&KOEF_51));
        let mut n = Nahoda(7);
        for i in 0..2000 {
            let dlzka = 1 + (n.dalsie() as usize + i) % 900;
            let mut b: Vec<u8> = (0..dlzka).map(|_| n.dalsie() as u8).collect();
            if i % 2 == 0 {
                b[0] = if i % 4 == 0 { 0x00 } else { 0x20 } | (b[0] & 0x0F);
            }
            if d.dekoduj(&b, &mut v).is_ok() {
                assert!(v.len() == 2 && v.iter().all(|c| c.len() == 1024 && c.iter().all(|s| s.is_finite())));
            }
        }
    }

    /// Poškodené údaje nesmú dekodér zhodiť: náhodné bloky aj bloky so začiatkom platného prvku.
    #[test]
    fn nahodne_bloky_bez_padu() {
        let k = hlavicka_adts(&adts(100, false)).unwrap().konfiguracia;
        let mut d = DekoderAac::novy(k).unwrap();
        let mut v = Vec::new();
        let mut x = 0x1234_5678u32;
        let mut nahodny = || {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 24) as u8
        };
        for i in 0..3000 {
            let n = 1 + (nahodny() as usize * 7 + i) % 900;
            let mut b: Vec<u8> = (0..n).map(|_| nahodny()).collect();
            // každý druhý začína SCE alebo CPE s rozumným global_gain
            if i % 2 == 0 {
                b[0] = if i % 4 == 0 { 0x00 } else { 0x20 } | (b[0] & 0x0F);
            }
            let _ = d.dekoduj(&b, &mut v);
            assert!(v.iter().all(|c| c.len() == 1024 && c.iter().all(|s| s.is_finite())) || v.is_empty());
        }
    }
}

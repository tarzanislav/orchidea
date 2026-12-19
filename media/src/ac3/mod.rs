//! **AC-3** (L9) podľa textu normy **ATSC A/52:2018** (Digital Audio Compression Standard). Čísla tabuliek a oddielov
//! v komentároch sú z normy; tabuľky generuje `media/nastroje/ac3_tabulky.py` z textu normy (kód iných dekodérov
//! sa nečíta).
//!
//! Postup dekódovania (§6.1, obrázok 6.1): synchronizácia a CRC (§7.10.1) → BSI (tabuľka 5.2) → pre každý zo 6
//! blokov rozbor `audblk` (tabuľka 5.3) → exponenty (§7.1.3) → rozdelenie bitov (§7.2.2, celočíselne presne podľa
//! pseudokódu) → mantisy (§7.3: skupiny, symetrická a asymetrická kvantizácia, dither) → väzba kanálov (§7.4) →
//! rematrix (§7.5) → dynamický rozsah dynrng (§7.7.1, predvolene zapnutý – „shall, by default“) → IMDCT, okno,
//! prekrytie (§7.9). Výstup: všetky kanály toku v spoločnom poradí (FL FR FC LFE … podľa masky rozloženia),
//! plávajúca čiarka ±1,0, bez zmiešania (§7.8 patrí výstupu s menej kanálmi – R5b zmiešava na stereo).
//! **H124:** pri výstupe stereo zmieša dekodér kanály už vo frekvenčnej oblasti pred IMDCT
//! ([`DekoderAc3::dekoduj_ramec_stereo`] – koeficienty a normovanie z `hdmi::zmiesanie_stereo`, 2 transformácie
//! namiesto 6 na blok); obmedzovač špičiek a zaokrúhlenie ostávajú v prevodníku HDMI.
//!
//! **Miesta, kde text nestačí alebo je nepresný – rozhodnuté a zapísané:**
//! - pseudokód `calc_lowcomp` (§7.2.2.4) má za `if ((b0 + 256) == b1)` bodkočiarku (prázdny príkaz) – v ďalších
//!   vetvách rovnakého tvaru nie je; čítame ho bez nej (podmienka platí pre priradenie 384), rozhodne meranie;
//! - `dexp = M − 2` (§7.1.3 krok 2 – v PDF chýba znamienko mínus; pseudokód ďalej ho má);
//! - floortab[7] = 0xf800 je 16-bitové −2048 (§7.2.1: doplnkový kód);
//! - dither (§7.3.4): ľubovoľná „dostatočne náhodná“ postupnosť, rovnomerne ±0,707 – vlastný generátor (xorshift),
//!   pri väzbe sa generuje pre každý kanál zvlášť a násobí koordinátom väzby kanála.
//!
//! **H228 – E-AC-3** (príloha E) je nadstavba v module [`eac3`]: [`Hlavicka::z_bajtov`] rozpozná aj bsid 11–16,
//! [`DekoderAc3::dekoduj_ramec`] a [`DekoderAc3::dekoduj_ramec_stereo`] dekódujú rámec ktoréhokoľvek druhu (E-AC-3:
//! 256 · 1, 2, 3 alebo 6 vzoriek), [`dekoder::Ac3Dekoder`] skladá pakety s podtokmi. Spoločné časti: čítanie bitov,
//! exponenty, rozdelenie bitov (s hebaptab pre AHT a pamäťou H128), mantisy, koordináty väzby, delta, rematrix,
//! dynrng, IMDCT (tichý blok bez transformácie) a zmiešanie na stereo pred IMDCT (H124 – len kanály s rovnakým
//! blksw spolu, rôzne druhy transformácie sa sčítajú až po IMDCT).

#![allow(clippy::needless_range_loop)]

pub mod dekoder;
pub mod eac3;
mod imdct;
#[allow(clippy::unreadable_literal, clippy::excessive_precision)]
mod tabulky;
#[allow(clippy::unreadable_literal, clippy::excessive_precision)]
mod tabulky_eac3;

use crate::zvuk::RozlozenieKanalov;
use orchidea_jadro::{Chyba, Vysledok};
use tabulky::*;

fn chyba(sprava: &str) -> Chyba {
    Chyba::PoskodeneData(format!("AC-3: {sprava}"))
}

/// Čítanie bitov od najvyššieho (A/52 §5.2: prvý bit je najvyšší).
#[derive(Clone, Debug)]
struct Bity<'a> {
    data: &'a [u8],
    poloha: usize,
}

impl<'a> Bity<'a> {
    fn bit(&mut self) -> u32 {
        let b = self.data.get(self.poloha >> 3).map_or(0, |&b| (b >> (7 - (self.poloha & 7))) & 1);
        self.poloha += 1;
        b as u32
    }
    /// `n` ≤ 32 bitov naraz (H128: jedno načítanie 8 bajtov namiesto `n` volaní [`Bity::bit`]); za koncom údajov
    /// nuly – rovnako ako po bitoch.
    fn citaj(&mut self, n: u32) -> u32 {
        debug_assert!(n <= 32);
        if n == 0 {
            return 0;
        }
        let bajt = self.poloha >> 3;
        let mut w = [0u8; 8];
        match self.data.get(bajt..bajt.saturating_add(8)) {
            Some(c) => w.copy_from_slice(c),
            None => {
                for (i, x) in w.iter_mut().enumerate() {
                    *x = self.data.get(bajt.saturating_add(i)).copied().unwrap_or(0);
                }
            }
        }
        let v = u64::from_be_bytes(w) << (self.poloha & 7);
        self.poloha += n as usize;
        (v >> (64 - n)) as u32
    }
    fn priznak(&mut self) -> bool {
        self.bit() == 1
    }
    fn preskoc(&mut self, n: usize) {
        self.poloha += n;
    }
}

/// CRC-16 s mnohočlenom x^16 + x^15 + x^2 + 1 (§7.10.1), register od nuly, bity od najvyššieho.
pub fn crc16(data: &[u8]) -> u16 {
    crc16_pokracuj(0, data)
}

/// H128: tabuľka CRC-16 po bajtoch – `TABULKA_CRC[b]` = register po 8 krokoch posuvu zo stavu `b << 8` (ten istý
/// mnohočlen 0x8005; výpočet po bitoch je v skúške `crc_po_bajtoch_ako_po_bitoch`).
const TABULKA_CRC: [u16; 256] = {
    let mut t = [0u16; 256];
    let mut b = 0;
    while b < 256 {
        let mut r = (b as u16) << 8;
        let mut i = 0;
        while i < 8 {
            r = if r & 0x8000 != 0 { (r << 1) ^ 0x8005 } else { r << 1 };
            i += 1;
        }
        t[b] = r;
        b += 1;
    }
    t
};

/// Pokračovanie CRC-16 z registra `r` (CRC je posuvný register – CRC celku = pokračovanie z CRC začiatku).
fn crc16_pokracuj(mut r: u16, data: &[u8]) -> u16 {
    for &b in data {
        r = (r << 8) ^ TABULKA_CRC[((r >> 8) as u8 ^ b) as usize];
    }
    r
}

/// Hlavička rámca – syncinfo (tabuľka 5.1) a začiatok BSI (tabuľka 5.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hlavicka {
    pub fscod: u8,
    pub frmsizecod: u8,
    pub frekvencia: u32,
    /// Dĺžka rámca v bajtoch (tabuľka 5.18).
    pub dlzka: usize,
    pub bsid: u8,
    pub bsmod: u8,
    pub acmod: u8,
    pub lfeon: bool,
    /// **H228:** rámec E-AC-3 (bsid 11–16, príloha E) – polia syncinfo a bsi; `None` = AC-3.
    pub eac3: Option<eac3::HlavickaEac3>,
}

impl Hlavicka {
    /// Rozpozná hlavičku AC-3 (bsid ≤ 8) alebo **E-AC-3** (bsid 11–16, príloha E §2.3.1.6 – H228). Pri E-AC-3
    /// je `fscod` stĺpec tabuľky prahu počutia (pri polovičných vzorkovaniach `fscod2`), `frmsizecod` 0.
    pub fn z_bajtov(b: &[u8]) -> Option<Hlavicka> {
        if b.len() < 7 || b[0] != 0x0B || b[1] != 0x77 {
            return None;
        }
        if (11..=16).contains(&(b[5] >> 3)) {
            return eac3::HlavickaEac3::z_bajtov(b).map(|e| e.hlavicka());
        }
        let fscod = b[4] >> 6;
        let frmsizecod = b[4] & 0x3F;
        if fscod == 3 || frmsizecod >= 38 {
            return None; // tabuľka 5.6 (vyhradené) a tabuľka 5.18
        }
        let bsid = b[5] >> 3;
        if bsid > 8 {
            return None; // §5.4.2.1 – vyššie bsid sú prílohy (E-AC-3)
        }
        let acmod = b[6] >> 5;
        // lfeon nasleduje za voliteľnými poliami cmixlev, surmixlev, dsurmod (tabuľka 5.2)
        let mut poloha = 3;
        if acmod & 1 != 0 && acmod != 1 {
            poloha += 2;
        }
        if acmod & 4 != 0 {
            poloha += 2;
        }
        if acmod == 2 {
            poloha += 2;
        }
        let lfeon = (b[6] >> (7 - poloha)) & 1 != 0;
        Some(Hlavicka {
            fscod,
            frmsizecod,
            frekvencia: [48_000, 44_100, 32_000][fscod as usize],
            dlzka: VELKOST_RAMCA[frmsizecod as usize][fscod as usize] as usize * 2,
            bsid,
            bsmod: b[5] & 7,
            acmod,
            lfeon,
            eac3: None,
        })
    }

    /// Počet blokov po 256 vzoriek v rámci (AC-3 6, E-AC-3 1, 2, 3 alebo 6).
    pub fn blokov(&self) -> usize {
        self.eac3.map_or(6, |e| e.blokov)
    }

    /// Vzoriek každého kanála v rámci.
    pub fn vzoriek(&self) -> usize {
        256 * self.blokov()
    }

    /// Počet kanálov plnej šírky (tabuľka 5.8).
    pub fn nfchans(&self) -> usize {
        [2, 1, 2, 3, 3, 4, 4, 5][self.acmod as usize]
    }

    /// Všetky kanály vrátane LFE.
    pub fn kanalov(&self) -> usize {
        self.nfchans() + self.lfeon as usize
    }

    /// Rozloženie výstupu (spoločné poradie): 1+1 ako dva kanály, 2/1 so zadným stredom, 2/2 a 3/2 s bočnými.
    pub fn rozlozenie(&self) -> RozlozenieKanalov {
        rozlozenie_acmod(self.acmod, self.lfeon)
    }

    /// Poradie výstupu: pre každý výstupný kanál index v poradí toku (tabuľka 5.8; LFE je posledný v toku).
    fn poradie_vystupu(&self) -> Vec<usize> {
        let lfe = self.nfchans();
        let mut p: Vec<usize> = match self.acmod {
            3 => vec![0, 2, 1],       // L C R → L R C
            5 => vec![0, 2, 1, 3],    // L C R S → L R C S
            7 => vec![0, 2, 1, 3, 4], // L C R SL SR → L R C SL SR
            _ => (0..self.nfchans()).collect(),
        };
        if self.lfeon {
            // LFE je v maske za predným stredom (FL FR FC LFE …)
            let za = if self.acmod & 1 != 0 && self.acmod != 1 {
                3
            } else if self.acmod == 1 {
                1
            } else {
                2
            };
            p.insert(za, lfe);
        }
        p
    }
}

/// Rozloženie kanálov podľa acmod a lfeon (ATSC A/52 §5.4.2.3 a §5.4.2.7, tabuľka 5.8) v spoločnom poradí:
/// 1+1 ako dva kanály, 2/1 so zadným stredom, 2/2 a 3/2 s bočnými. **H154:** aj pre `dac3` v MP4 (ETSI TS 102 366
/// F.4 – tie isté polia ako BSI rámca).
pub fn rozlozenie_acmod(acmod: u8, lfeon: bool) -> RozlozenieKanalov {
    type R = RozlozenieKanalov;
    let maska = match acmod & 7 {
        0 | 2 => R::STEREO.0,
        1 => R::PREDNY_STRED,
        3 => R::STEREO.0 | R::PREDNY_STRED,
        4 => R::STEREO.0 | R::ZADNY_STRED,
        5 => R::STEREO.0 | R::PREDNY_STRED | R::ZADNY_STRED,
        6 => R::STEREO.0 | R::BOCNY_LAVY | R::BOCNY_PRAVY,
        _ => R::STEREO.0 | R::PREDNY_STRED | R::BOCNY_LAVY | R::BOCNY_PRAVY,
    } | if lfeon { R::BASY } else { 0 };
    RozlozenieKanalov(maska)
}

/// Stratégia exponentov (tabuľka 7.4): 0 = opakovať, 1 = D15, 2 = D25, 3 = D45.
fn velkost_skupiny(strategia: u8) -> usize {
    [0, 1, 2, 4][strategia as usize]
}

/// Delta rozdelenia bitov jedného kanála (§5.4.3.47–57, §7.2.2.6): segmenty (posun, dĺžka, delta kód).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Delta {
    segmenty: Vec<(u8, u8, u8)>,
}

/// Parametre rozdelenia bitov spoločné pre blok (§5.4.3.30–35).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ParametreRozdelenia {
    sdcycod: u8,
    fdcycod: u8,
    sgaincod: u8,
    dbpbcod: u8,
    floorcod: u8,
    csnroffst: u8,
}

/// Štatistika pokrytia nástrojov (pre rozhodcu).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatistikaAc3 {
    pub ramcov: u64,
    pub blokov: u64,
    pub kratke: u64,
    pub vazba: u64,
    pub fazove_priznaky: u64,
    pub rematrix: u64,
    pub d15: u64,
    pub d25: u64,
    pub d45: u64,
    pub opakovane_exponenty: u64,
    pub delta: u64,
    pub dither: u64,
    pub dynrng: u64,
    pub preskok: u64,
    pub lfe: u64,
    pub nulove_rozdelenie: u64,
    pub chyby_crc: u64,
    /// H228: rámce E-AC-3, z toho závislé podtoky, bloky s SPX, kanály s AHT (za rámec), odmietnuté ECPL.
    pub eac3: u64,
    pub zavisle: u64,
    pub spx: u64,
    pub aht: u64,
    pub ecpl: u64,
}

/// Koeficienty jedného bloku: kanály v poradí toku (kanály plnej šírky, potom LFE) a blksw.
type BlokKoeficientov = (Vec<[f32; 256]>, [bool; 5]);

/// Stav kanála plnej šírky (index 0–4), väzbového kanála (5) a LFE (6) v rámci rámca.
const VAZBOVY: usize = 5;
const LFE: usize = 6;

#[derive(Clone, Debug)]
struct StavRamca {
    blksw: [bool; 5],
    dithflag: [bool; 5],
    dynrng: [u8; 2],
    cplinu: bool,
    chincpl: [bool; 5],
    phsflginu: bool,
    cplbegf: usize,
    /// Pri E-AC-3 so SPX môže byť záporné (−2 … 7, príloha E §3.3.1).
    cplendf: i32,
    cplbndstrc: [bool; 18],
    /// Koordináty väzby po podpásmach (už rozšírené podľa cplbndstrc).
    cplco: [[f32; 18]; 5],
    phsflg: [bool; 18],
    rematflg: [bool; 4],
    strategia: [u8; 7],
    endmant: [usize; 5],
    exp: [[u8; 256]; 7],
    rozdelenie: ParametreRozdelenia,
    fsnroffst: [u8; 7],
    fgaincod: [u8; 7],
    cplfleak: u8,
    cplsleak: u8,
    delta: [Option<Delta>; 6],
    /// Väzba bola v predošlom bloku (kontroly §7.10.2).
    cplinu_predtym: bool,
    /// H128: počítadlo zápisov exponentov a delty kanála `i` v rámci (kľúč [`KlucRozdelenia`]).
    zapisy: [u32; 7],
}

/// H128: všetky vstupy rozdelenia bitov kanála (§7.2.2) – rovnaký kľúč = rovnaké `bap` (výpočet je funkcia týchto
/// vstupov). Exponenty a delta sú zastúpené počítadlom zápisov v rámci ([`StavRamca::zapisy`]), ostatné hodnotou.
/// Pri opakovaných exponentoch (stratégia 0 v blokoch 1–5) bez nových parametrov sa `bap` nepočíta znova.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KlucRozdelenia {
    start: usize,
    end: usize,
    rozdelenie: ParametreRozdelenia,
    fsnroffst: u8,
    fgaincod: u8,
    unik: (u8, u8),
    zapisy: u32,
    /// H228: hebaptab (AHT) namiesto baptab.
    hebap: bool,
}

impl StavRamca {
    fn novy() -> StavRamca {
        StavRamca {
            blksw: [false; 5],
            dithflag: [false; 5],
            dynrng: [0; 2],
            cplinu: false,
            chincpl: [false; 5],
            phsflginu: false,
            cplbegf: 0,
            cplendf: 0,
            cplbndstrc: [false; 18],
            cplco: [[0.0; 18]; 5],
            phsflg: [false; 18],
            rematflg: [false; 4],
            strategia: [0; 7],
            endmant: [0; 5],
            exp: [[0; 256]; 7],
            rozdelenie: ParametreRozdelenia::default(),
            fsnroffst: [0; 7],
            fgaincod: [0; 7],
            cplfleak: 0,
            cplsleak: 0,
            delta: Default::default(),
            cplinu_predtym: false,
            zapisy: [0; 7],
        }
    }

    fn cplstrtmant(&self) -> usize {
        37 + 12 * self.cplbegf
    }
    fn cplendmant(&self) -> usize {
        (37 + 12 * (self.cplendf + 3).max(0)) as usize
    }
    /// Koniec väzby v podpásmach (`cplendf + 3`).
    fn cplkoniec(&self) -> usize {
        (self.cplendf + 3).max(0) as usize
    }
}

/// **H332:** úrovne miešania a hlasitosti z BSI rámca (A/52 §5.4.2.4–5.4.2.8, príloha D §2.3.1, príloha E §2.3.1) –
/// podľa nich sa mieša na stereo LoRo ([`koeficienty_stereo_toku`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UrovneMiesania {
    /// Úroveň predného stredného kanála `clev` (lineárne): `cmixlev`, pri alternatívnej syntaxi (bsid 6) a E-AC-3
    /// `lorocmixlev`.
    pub stred: f32,
    /// Úroveň zadných (bočných) kanálov `slev`: `surmixlev`, resp. `lorosurmixlev`.
    pub zadne: f32,
    /// `dialnorm` (1–31 = −1 až −31 dB; 0 je vyhradená) – len údaj, hlasitosť sa podľa neho nemení.
    pub dialnorm: u8,
    /// `compr` (silná kompresia režimu RF, §7.7.2), ak ho rámec má – len údaj, nepoužíva sa.
    pub compr: Option<u8>,
}

/// H332: úroveň −3 dB (2^−1/2), −4,5 dB (2^−3/4) a −6 dB.
const UROVEN_3: f32 = std::f32::consts::FRAC_1_SQRT_2;
const UROVEN_4_5: f32 = 0.594_603_56;
const UROVEN_6: f32 = 0.5;
/// H332: 3-bitové kódy úrovne stredu (tabuľky D2.3 a D2.5): +3; +1,5; 0; −1,5; −3; −4,5; −6 dB; −∞.
const STRED_3_BITY: [f32; 8] =
    [std::f32::consts::SQRT_2, 1.189_207_1, 1.0, 0.840_896_4, UROVEN_3, UROVEN_4_5, UROVEN_6, 0.0];
/// H332: 3-bitové kódy úrovne zadných (tabuľky D2.4 a D2.6): kódy 0–2 sú vyhradené – dekodér má použiť −1,5 dB.
const ZADNE_3_BITY: [f32; 8] =
    [0.840_896_4, 0.840_896_4, 0.840_896_4, 0.840_896_4, UROVEN_3, UROVEN_4_5, UROVEN_6, 0.0];

impl UrovneMiesania {
    /// AC-3 pred čítaním BSI: stred −3 dB, zadné −3 dB (kódy „00“ tabuliek 5.9 a 5.10).
    pub const AC3: UrovneMiesania =
        UrovneMiesania { stred: UROVEN_3, zadne: UROVEN_3, dialnorm: 0, compr: None };
    /// E-AC-3 bez údajov o miešaní (`mixmdate = 0`): norma predvolené úrovne neurčuje – stredné hodnoty −4,5 dB
    /// a −6 dB, ktoré A/52 odporúča pri vyhradených kódoch AC-3 (§5.4.2.4, §5.4.2.5); rovnako mieša rozhodca.
    pub const EAC3: UrovneMiesania =
        UrovneMiesania { stred: UROVEN_4_5, zadne: UROVEN_6, dialnorm: 0, compr: None };
}

/// **H332:** cieľová hlasitosť reči pre televízor – −23 dB pod plným rozsahom (EBU R 128: hlasitosť programu
/// −23 LUFS; ATSC A/85: −24 LKFS) – úroveň televízneho vysielania.
pub const CIEL_HLASITOSTI_TV_DB: i32 = -23;

/// **H332:** zosilnenie (dB) podľa `dialnorm` na [`CIEL_HLASITOSTI_TV_DB`]: reč na −31 dB dostane +8 dB, na −27 dB
/// +4 dB, na −23 dB a hlasnejšia 0 (nestlmuje sa – údaj býva aj nesprávny). Vyhradený kód 0 znamená −31 dB
/// (A/52 §5.4.2.8).
pub fn zisk_hlasitosti_tv_db(dialnorm: u8) -> f32 {
    let rec = -i32::from(if dialnorm == 0 { 31 } else { dialnorm.min(31) });
    (CIEL_HLASITOSTI_TV_DB - rec).max(0) as f32
}

/// **H332:** zosilní koeficienty zmiešania podľa `dialnorm` ([`zisk_hlasitosti_tv_db`]) a vráti uplatnený zisk (dB).
/// Súčet koeficientov strany ostane najviac 4 – toľko rezervy má prevodník pred obmedzovačom špičiek.
fn zosilni_zmiesanie(k: &mut [[f32; 2]; 6], dialnorm: u8) -> f32 {
    let sucet = (0..2).map(|s| k.iter().map(|x| x[s].abs()).sum::<f32>()).fold(0f32, f32::max);
    let zisk = 10f32.powf(zisk_hlasitosti_tv_db(dialnorm) / 20.0).min(4.0 / sucet.max(1e-6));
    if zisk <= 1.0 {
        return 0.0;
    }
    k.iter_mut().for_each(|x| *x = [x[0] * zisk, x[1] * zisk]);
    20.0 * zisk.log10()
}

/// **H332:** koeficienty zmiešania na stereo **LoRo podľa úrovní toku** (A/52 §7.8.2) pre kanály rámca **v poradí
/// toku** (kanály plnej šírky podľa acmod, potom LFE): `Lo = L + clev·C + slev·Ls`, `Ro = R + clev·C + slev·Rs`,
/// jediný zadný kanál `0,7·slev·S` do oboch strán. **LFE sa nemieša** (§7.8: zmiešanie LFE je voliteľné – do
/// reproduktorov televízora basy pod 120 Hz nepatria, len by brali rozsah). Každá strana je normovaná ako
/// [`crate::hdmi::zmiesanie_stereo`]: súčet štvorcov ≤ 1 a súčet koeficientov ≤ 2 – špičky nad plný rozsah rieši
/// obmedzovač výstupu (delenie súčtom podľa §7.8.1 by zvuk stíšilo o ďalších 4,6 dB). `None` pre mono, stereo a 1+1
/// (nič sa nemieša – platia koeficienty prevodníka).
pub fn koeficienty_stereo_toku(acmod: u8, u: UrovneMiesania) -> Option<[[f32; 2]; 6]> {
    let (c, s) = (f64::from(u.stred), f64::from(u.zadne));
    let jeden = s * std::f64::consts::FRAC_1_SQRT_2;
    let (l, r) = ([1.0, 0.0], [0.0, 1.0]);
    let mut k = [[0f64; 2]; 6];
    let kanaly: &[[f64; 2]] = match acmod {
        3 => &[l, [c, c], r],
        4 => &[l, r, [jeden, jeden]],
        5 => &[l, [c, c], r, [jeden, jeden]],
        6 => &[l, r, [s, 0.0], [0.0, s]],
        7 => &[l, [c, c], r, [s, 0.0], [0.0, s]],
        _ => return None,
    };
    k[..kanaly.len()].copy_from_slice(kanaly);
    for strana in 0..2 {
        let sucet: f64 = k.iter().map(|x| x[strana]).sum();
        let vykon: f64 = k.iter().map(|x| x[strana] * x[strana]).sum::<f64>().sqrt();
        let delitel = vykon.max(sucet / 2.0);
        if delitel > 1.0 {
            k.iter_mut().for_each(|x| x[strana] /= delitel);
        }
    }
    Some(k.map(|x| [x[0] as f32, x[1] as f32]))
}

/// Dekodér AC-3: jeden rámec → 1536 vzoriek každého kanála.
#[derive(Clone, Debug)]
pub struct DekoderAc3 {
    imdct: imdct::Imdct,
    /// Druhá polovica okna predošlého bloku, v poradí toku (kanály plnej šírky, potom LFE).
    oneskorenie: [[f32; 256]; 6],
    /// H124: pri zmiešaní na stereo pred IMDCT ([`DekoderAc3::dekoduj_ramec_stereo`]) oneskorenie strán (ľavá,
    /// pravá) – prekrytie je lineárne, takže stačí zmiešané oneskorenie `Σ k·oneskorenie[kanál]`.
    oneskorenie_stereo: [[f32; 256]; 2],
    /// H124: posledný rámec bol dekódovaný so zmiešaním na stereo (pri zmene režimu sa oneskorenie vynuluje).
    rezim_stereo: bool,
    /// H332: úrovne miešania posledného rámca (BSI).
    pub(super) urovne: UrovneMiesania,
    /// **H332:** zmiešanie na stereo ([`DekoderAc3::dekoduj_ramec_stereo`]) úrovňami toku
    /// ([`koeficienty_stereo_toku`]) namiesto odovzdaných koeficientov – pri 3 a viac kanáloch plnej šírky.
    /// Predvolene vypnuté; prehrávač ([`dekoder::Ac3Dekoder`]) ho zapína.
    pub miesanie_podla_toku: bool,
    /// H332: koeficienty zmiešania posledného rámca v poradí toku.
    posledne_zmiesanie: [[f32; 2]; 6],
    /// **H332:** hlasitosť pre televízor – zmiešanie na stereo sa zosilní podľa `dialnorm` rámca
    /// ([`zisk_hlasitosti_tv_db`]); súčet koeficientov strany ostane najviac 4 (rezerva prevodníka pred
    /// obmedzovačom). Predvolene vypnuté.
    pub hlasitost_tv: bool,
    /// H332: zosilnenie posledného rámca (dB) – 0 bez hlasitosti pre televízor.
    posledny_zisk_db: f32,
    nahoda: u32,
    hlavicka: Option<Hlavicka>,
    statistika: StatistikaAc3,
    /// Ladenie rozhodcu: zakáže dither (výstup nuly ako pri dithflag = 0).
    pub bez_ditheru: bool,
    /// Kontrola crc1 a crc2 (predvolene zapnutá; fuzzer ju vypne, aby skúšal rozbor poškodených rámcov).
    pub kontrola_crc: bool,
    /// Dynamický rozsah dynrng (§7.7.1) – predvolene zapnutý; poslucháč ho smie vypnúť (plný dynamický rozsah).
    pub dynrng: bool,
    /// Záznam blokov pre rozhodcu: jeden riadok na blok (príznaky, dynrng, väzba, preskok).
    pub zaznam: Option<Vec<String>>,
    /// Pri zázname: bitové polohy blksw a dithflag v každom bloku (nástroj rozhodcu `media_ac3 --uprav`).
    polohy: Option<Vec<(Vec<usize>, Vec<usize>)>>,
    /// H128: pamäť rozdelenia bitov (predvolene zapnutá; skúšky ju vypnú a porovnajú výstup bit po bite).
    pub pamat_rozdelenia: bool,
    /// H128: `bap` kanálov z predošlého bloku rámca a ich kľúče (na začiatku rámca prázdne).
    bap: Box<[[u8; 256]; 7]>,
    bap_kluc: [Option<KlucRozdelenia>; 7],
    /// H228: mantisy AHT celého rámca X(k, j) pred inverznou DCT (kanály, väzbový, LFE).
    aht: Box<[[[f32; 6]; 256]; 7]>,
    /// H228: tabuľka inverznej DCT-II AHT (§E.3.4.5) – počíta sa raz.
    idct6: [[f32; 6]; 6],
    /// H228: chanmap posledného rámca E-AC-3 (závislý podtok, tabuľka E2.5).
    chanmap: Option<u16>,
    /// H228: pri zázname bitové polohy príznakov E-AC-3 (nástroj rozhodcu `media_ac3 --uprav`).
    polohy_eac3: Option<eac3::PolohyEac3>,
    /// H228: kódy dynrng (dynrng, dynrng2) každého bloku posledného rámca E-AC-3.
    dynrng_ramca: [[u8; 2]; 6],
    /// H228 (príloha E §3.8.5): pri úplnom zmiešaní 7.1 sa dynrng podtoku 0 ignoruje – použijú sa kódy posledného
    /// závislého podtoku (po blokoch); `None` = vlastné kódy rámca.
    pub(crate) dynrng_prepis: Option<[[u8; 2]; 6]>,
    /// H234, len porovnanie s rozhodcom (`media_ac3 --rozhodca-vq4`): AHT hebap 4 sa dekóduje ako u rozhodcu
    /// FFmpeg – index i riadkom i + 1 tabuľky E4.4, index 31 nulovým vektorom ([F] zmerané na súboroch FATE;
    /// tabuľka normy a PDF majú 32 riadkov, žiadny nulový). Predvolene vypnuté – výstup je podľa normy.
    pub odchylka_vq4_rozhodcu: bool,
    /// H234, len rozbor rozhodcu (`media_ac3 --oznac-aht0`): koeficient koša AHT bez bitov (hebap 0) dostane
    /// značku 1 + 0,25 · kanál namiesto ditheru alebo nuly – rozhodca tam pridáva šum aj pri dithflag = 0 (§7.3.4
    /// vyžaduje nulu), porovnanie tieto koše vynechá. Predvolene vypnuté.
    pub oznac_aht_bez_bitov: bool,
    /// H232: pamäť koeficientov blokov (vektory kanálov a zoznam blokov rámca) – používa sa znova, bez alokácie
    /// v každom bloku a rámci.
    pamat_koef: Vec<Vec<[f32; 256]>>,
    pamat_blokov: Vec<BlokKoeficientov>,
}

impl Default for DekoderAc3 {
    fn default() -> Self {
        Self::novy()
    }
}

impl DekoderAc3 {
    pub fn novy() -> DekoderAc3 {
        DekoderAc3 {
            imdct: imdct::Imdct::nova(),
            oneskorenie: [[0.0; 256]; 6],
            oneskorenie_stereo: [[0.0; 256]; 2],
            rezim_stereo: false,
            urovne: UrovneMiesania::AC3,
            miesanie_podla_toku: false,
            posledne_zmiesanie: [[0.0; 2]; 6],
            hlasitost_tv: false,
            posledny_zisk_db: 0.0,
            nahoda: 0x2545_F491,
            hlavicka: None,
            statistika: StatistikaAc3::default(),
            bez_ditheru: false,
            kontrola_crc: true,
            dynrng: true,
            zaznam: None,
            polohy: None,
            pamat_rozdelenia: true,
            bap: Box::new([[0; 256]; 7]),
            bap_kluc: [None; 7],
            aht: Box::new([[[0.0; 6]; 256]; 7]),
            idct6: eac3::tabulka_idct6(),
            chanmap: None,
            polohy_eac3: None,
            dynrng_ramca: [[0; 2]; 6],
            dynrng_prepis: None,
            odchylka_vq4_rozhodcu: false,
            oznac_aht_bez_bitov: false,
            pamat_koef: Vec::new(),
            pamat_blokov: Vec::new(),
        }
    }

    /// H228: kódy dynrng (dynrng, dynrng2) každého bloku posledného rámca E-AC-3.
    pub fn dynrng_ramca(&self) -> [[u8; 2]; 6] {
        self.dynrng_ramca
    }

    /// H228: chanmap posledného dekódovaného rámca E-AC-3 (len závislý podtok s vlastnou mapou kanálov).
    pub fn chanmap(&self) -> Option<u16> {
        self.chanmap
    }

    /// H228: bitové polohy príznakov blkswe, dithflage a začiatkov blokov rámca E-AC-3 – rámec sa pritom dekóduje.
    pub fn polohy_eac3(&mut self, ramec: &[u8]) -> Vysledok<eac3::PolohyEac3> {
        self.polohy_eac3 = Some(eac3::PolohyEac3::default());
        let v = self.koeficienty_eac3(ramec, false);
        let p = self.polohy_eac3.take().unwrap_or_default();
        v.map(|_| p)
    }

    /// H332: úrovne miešania a hlasitosti posledného rámca (BSI).
    pub fn urovne_miesania(&self) -> UrovneMiesania {
        self.urovne
    }

    /// H332: zosilnenie posledného rámca zmiešaného na stereo (dB).
    pub fn posledny_zisk_db(&self) -> f32 {
        self.posledny_zisk_db
    }

    /// H332: koeficienty (ľavý, pravý), ktorými sa zmiešal posledný rámec na stereo – kanály v spoločnom poradí
    /// (ako výstup [`DekoderAc3::dekoduj_ramec`]).
    pub fn posledne_zmiesanie(&self) -> Vec<[f32; 2]> {
        self.hlavicka.map_or_else(Vec::new, |h| {
            h.poradie_vystupu().iter().map(|&ch| self.posledne_zmiesanie[ch]).collect()
        })
    }

    pub fn reset(&mut self) {
        self.oneskorenie = [[0.0; 256]; 6];
        self.oneskorenie_stereo = [[0.0; 256]; 2];
        self.hlavicka = None;
    }

    pub fn hlavicka(&self) -> Option<Hlavicka> {
        self.hlavicka
    }

    pub fn statistika(&self) -> StatistikaAc3 {
        self.statistika
    }

    /// Bitové polohy príznakov blksw a dithflag v každom bloku rámca (od začiatku rámca) – rámec sa pritom dekóduje.
    pub fn polohy_priznakov(&mut self, ramec: &[u8]) -> Vysledok<Vec<(Vec<usize>, Vec<usize>)>> {
        self.polohy = Some(Vec::new());
        let v = self.dekoduj_ramec(ramec);
        let p = self.polohy.take().unwrap_or_default();
        v.map(|_| p)
    }

    /// Dither: rovnomerne v ±0,707 (§7.3.4) – xorshift32, horných 16 bitov.
    fn dither(&mut self) -> f32 {
        let mut x = self.nahoda;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.nahoda = x;
        ((x >> 16) as i32 - 32768) as f32 * (0.707 / 32768.0)
    }

    /// Dekóduje jeden synchronizačný rámec: kanály v spoločnom poradí (`Hlavicka::rozlozenie`), po 256 vzoriek
    /// na blok (AC-3 1536; E-AC-3 256 · počet blokov – H228).
    pub fn dekoduj_ramec(&mut self, ramec: &[u8]) -> Vysledok<Vec<Vec<f32>>> {
        let mut kanaly = self.dekoduj_ramec_toku(ramec)?;
        let h = self.hlavicka.ok_or_else(|| chyba("hlavička"))?;
        let mut vystup = Vec::with_capacity(kanaly.len());
        for &ch in &h.poradie_vystupu() {
            vystup.push(std::mem::take(&mut kanaly[ch]));
        }
        Ok(vystup)
    }

    /// H228: ako [`DekoderAc3::dekoduj_ramec`], ale kanály v **poradí toku** (kanály plnej šírky podľa acmod, potom
    /// LFE) – pre závislé podtoky E-AC-3 s vlastnou mapou kanálov (`chanmap`).
    pub fn dekoduj_ramec_toku(&mut self, ramec: &[u8]) -> Vysledok<Vec<Vec<f32>>> {
        let mut vystup = Vec::new();
        self.dekoduj_ramec_do(ramec, &mut vystup)?;
        Ok(vystup)
    }

    /// H232: ako [`DekoderAc3::dekoduj_ramec_toku`] do `vystup` (pamäť sa použije znova, každá vzorka sa prepíše);
    /// vráti hlavičku rámca.
    pub fn dekoduj_ramec_do(&mut self, ramec: &[u8], vystup: &mut Vec<Vec<f32>>) -> Vysledok<Hlavicka> {
        let (h, bloky) = self.koeficienty_ramca(ramec, false)?;
        vystup.resize_with(h.kanalov(), Vec::new);
        vystup.iter_mut().for_each(|v| v.resize(h.vzoriek(), 0.0));
        for (blk, (koef, blksw)) in bloky.iter().enumerate() {
            for (ch, k) in koef.iter().enumerate() {
                let kratke = ch < h.nfchans() && blksw[ch];
                self.imdct.blok(
                    k,
                    kratke,
                    &mut self.oneskorenie[ch],
                    &mut vystup[ch][blk * 256..(blk + 1) * 256],
                );
            }
        }
        self.vrat_bloky(bloky);
        Ok(h)
    }

    /// H232: vektory koeficientov a zoznam blokov sa vrátia do pamäte pre ďalší rámec.
    fn vrat_bloky(&mut self, mut bloky: Vec<BlokKoeficientov>) {
        self.pamat_koef.extend(bloky.drain(..).map(|(k, _)| k));
        self.pamat_blokov = bloky;
    }

    /// Koeficienty všetkých blokov rámca (AC-3 alebo E-AC-3): pre každý blok koeficienty kanálov v poradí toku
    /// a blksw. Stav prekrytia sa tu nemení (chybný rámec ho nepokazí).
    fn koeficienty_ramca(
        &mut self,
        ramec: &[u8],
        stereo: bool,
    ) -> Vysledok<(Hlavicka, Vec<BlokKoeficientov>)> {
        if ramec.len() > 5 && (11..=16).contains(&(ramec[5] >> 3)) {
            return self.koeficienty_eac3(ramec, stereo);
        }
        let (h, mut b) = self.zaciatok_ramca(ramec, stereo)?;
        let mut stav = StavRamca::novy();
        let mut bloky = std::mem::take(&mut self.pamat_blokov);
        for blk in 0..6 {
            let koef = self.blok_ramca(&mut b, &h, &mut stav, blk)?;
            bloky.push((koef, stav.blksw));
        }
        Ok((h, bloky))
    }

    /// **H124:** dekóduje rámec a zmieša ho na stereo **vo frekvenčnej oblasti pred IMDCT** (A/52 §7.8: zmiešanie
    /// je lineárne a spätná transformácia s oknom a prekrytím §7.9.4 tiež – zmiešať koeficienty a transformovať
    /// 2 strany je to isté ako transformovať všetky kanály a zmiešať vzorky, až na zaokrúhlenie). Namiesto 6 IMDCT
    /// na blok (5.1 vrátane LFE) sú 2.
    ///
    /// `koeficienty[c]` = (ľavý, pravý) pre výstupný kanál `c` v spoločnom poradí – rovnaký index ako výstup
    /// [`DekoderAc3::dekoduj_ramec`]; kanál bez koeficientu (index za koncom) sa vynechá. Dither (dithflag) a
    /// dynrng sa uplatnia na koeficienty každého kanála pred zmiešaním, rovnako ako pri dekódovaní všetkých kanálov
    /// (tá istá postupnosť ditheru). Kanály s rôznym prepnutím bloku (`blksw` – jedna IMDCT 512 alebo dve IMDCT 256)
    /// sa zmiešajú len v rámci rovnakého druhu transformácie; ak blok má oba druhy, každá strana sa transformuje
    /// dvakrát a vzorky po okne sa sčítajú pred prekrytím. Oneskorenie (prekrytie) je jedno na stranu.
    ///
    /// `von` = planárne 2 × 1536 vzoriek (ľavá, potom pravá), plávajúca čiarka bez orezania (súčet koeficientov
    /// strany môže byť nad 1 – špičky rieši obmedzovač výstupu).
    pub fn dekoduj_ramec_stereo(
        &mut self,
        ramec: &[u8],
        koeficienty: &[[f32; 2]],
        von: &mut [f32],
    ) -> Vysledok<()> {
        let vzoriek = Hlavicka::z_bajtov(ramec).map_or(1536, |h| h.vzoriek());
        if von.len() != 2 * vzoriek {
            return Err(chyba("výstup zmiešania nie je 2 × vzoriek rámca"));
        }
        let (h, bloky) = self.koeficienty_ramca(ramec, true)?;
        let nfchans = h.nfchans();
        // koeficienty v poradí toku (kanály plnej šírky, potom LFE)
        let mut k = [[0f32; 2]; 6];
        for (ciel, &ch) in h.poradie_vystupu().iter().enumerate() {
            if let Some(&kc) = koeficienty.get(ciel) {
                k[ch] = kc;
            }
        }
        // H332: úrovne miešania z BSI tohto rámca (zmena medzi rámcami sa prelína oknom – prekrytie je lineárne)
        if self.miesanie_podla_toku
            && let Some(podla_toku) = koeficienty_stereo_toku(h.acmod, self.urovne)
        {
            k = podla_toku;
        }
        self.posledny_zisk_db =
            if self.hlasitost_tv { zosilni_zmiesanie(&mut k, self.urovne.dialnorm) } else { 0.0 };
        self.posledne_zmiesanie = k;
        for (blk, (koef, blksw)) in bloky.iter().enumerate() {
            let mut kratke = [false; 6];
            kratke[..nfchans].copy_from_slice(&blksw[..nfchans]);
            let (lavy, pravy) = von.split_at_mut(vzoriek);
            self.imdct.stereo_blok(
                koef,
                &k[..h.kanalov()],
                &kratke[..h.kanalov()],
                &mut self.oneskorenie_stereo,
                &mut lavy[blk * 256..(blk + 1) * 256],
                &mut pravy[blk * 256..(blk + 1) * 256],
            );
        }
        self.vrat_bloky(bloky);
        Ok(())
    }

    /// Spoločný začiatok rámca: hlavička, crc1 a crc2, zmena kanálov (oneskorenie sa vynuluje), BSI. Vráti hlavičku
    /// a čítač na začiatku prvého `audblk`. `stereo` = režim zmiešania na stereo pred IMDCT (pri zmene režimu
    /// sa oneskorenie vynuluje – patrí inému výstupu).
    fn zaciatok_ramca<'a>(&mut self, ramec: &'a [u8], stereo: bool) -> Vysledok<(Hlavicka, Bity<'a>)> {
        let h = Hlavicka::z_bajtov(ramec).ok_or_else(|| chyba("hlavička"))?;
        if ramec.len() < h.dlzka {
            return Err(chyba("rámec je kratší ako frmsizecod"));
        }
        let ramec = &ramec[..h.dlzka];
        // §7.10.1: crc1 – prvých 5/8 bez synchronizačného slova, crc2 – celý rámec bez synchronizačného slova
        let slov = h.dlzka / 2;
        let pat_osmin = (slov >> 1) + (slov >> 3);
        // H128: jeden prechod – register po 5/8 rámca (crc1) pokračuje do konca (crc2)
        let crc_chyba = || {
            let r1 = crc16(&ramec[2..pat_osmin * 2]);
            r1 != 0 || crc16_pokracuj(r1, &ramec[pat_osmin * 2..]) != 0
        };
        if self.kontrola_crc && crc_chyba() {
            self.statistika.chyby_crc += 1;
            return Err(chyba("CRC"));
        }
        self.zmena_rezimu(&h, stereo);
        self.statistika.ramcov += 1;
        let mut b = Bity { data: ramec, poloha: 40 };
        // BSI (tabuľka 5.2)
        b.preskoc(5 + 3 + 3); // bsid, bsmod, acmod (už v hlavičke)
        // H332: úrovne miešania (tabuľky 5.9 a 5.10; vyhradený kód „11“ = stredná hodnota −4,5 dB, resp. −6 dB)
        let mut u = UrovneMiesania::AC3;
        let (ma_stred, ma_zadne) = (h.acmod & 1 != 0 && h.acmod != 1, h.acmod & 4 != 0);
        if ma_stred {
            u.stred = [UROVEN_3, UROVEN_4_5, UROVEN_6, UROVEN_4_5][b.citaj(2) as usize]; // cmixlev
        }
        if ma_zadne {
            u.zadne = [UROVEN_3, UROVEN_6, 0.0, UROVEN_6][b.citaj(2) as usize]; // surmixlev
        }
        if h.acmod == 2 {
            b.preskoc(2); // dsurmod
        }
        b.preskoc(1); // lfeon
        for druhy in 0..if h.acmod == 0 { 2 } else { 1 } {
            let dialnorm = b.citaj(5) as u8;
            let compr = if b.priznak() { Some(b.citaj(8) as u8) } else { None };
            if druhy == 0 {
                (u.dialnorm, u.compr) = (dialnorm, compr);
            }
            if b.priznak() {
                b.preskoc(8); // langcod
            }
            if b.priznak() {
                b.preskoc(5 + 2); // mixlevel, roomtyp
            }
        }
        b.preskoc(2); // copyrightb, origbs
        if b.priznak() {
            if h.bsid == 6 {
                // príloha D (alternatívna syntax, bsid 6) – xbsi1: dmixmod, ltrtcmixlev, ltrtsurmixlev, lorocmixlev,
                // lorosurmixlev; miešame LoRo, platia úrovne LoRo (len pre kanály, ktoré rámec má – §2.3.1.5–6)
                b.preskoc(2 + 3 + 3);
                let (stred, zadne) = (b.citaj(3) as usize, b.citaj(3) as usize);
                if ma_stred {
                    u.stred = STRED_3_BITY[stred];
                }
                if ma_zadne {
                    u.zadne = ZADNE_3_BITY[zadne];
                }
            } else {
                b.preskoc(14); // timecod1
            }
        }
        self.urovne = u;
        if b.priznak() {
            b.preskoc(14); // timecod2 (príloha D: xbsi2)
        }
        if b.priznak() {
            let addbsil = b.citaj(6) as usize;
            b.preskoc((addbsil + 1) * 8);
        }
        Ok((h, b))
    }

    /// Zmena kanálov alebo režimu (stereo pred IMDCT): oneskorenie patrí iným kanálom – vynuluje sa.
    fn zmena_rezimu(&mut self, h: &Hlavicka, stereo: bool) {
        let zmena_kanalov = self.hlavicka.is_some_and(|p| p.acmod != h.acmod || p.lfeon != h.lfeon);
        if zmena_kanalov || stereo != self.rezim_stereo {
            self.oneskorenie = [[0.0; 256]; 6];
            self.oneskorenie_stereo = [[0.0; 256]; 2];
        }
        self.rezim_stereo = stereo;
        self.hlavicka = Some(*h);
    }

    /// Počty stratégií exponentov použitých kanálov (pokrytie pre rozhodcu).
    fn pocitaj_strategie(&mut self, s: &StavRamca, h: &Hlavicka) {
        let nfchans = h.nfchans();
        for (i, &st) in s.strategia.iter().enumerate() {
            let pouzity = (i < nfchans) || (i == VAZBOVY && s.cplinu) || (i == LFE && h.lfeon);
            if pouzity {
                match st {
                    0 => self.statistika.opakovane_exponenty += 1,
                    1 => self.statistika.d15 += 1,
                    2 => self.statistika.d25 += 1,
                    _ => self.statistika.d45 += 1,
                }
            }
        }
    }

    /// Dynamický rozsah (§7.7.1): Ch2 v režime 1+1 má dynrng2, inak všetky kanály (aj LFE) dynrng.
    fn dynrng_kanalov(&self, s: &StavRamca, h: &Hlavicka, koef: &mut [[f32; 256]], blk: usize) {
        let kody = self.dynrng_prepis.map_or(s.dynrng, |p| p[blk.min(5)]);
        for (ch, k) in koef.iter_mut().enumerate() {
            let kod = kody[if h.acmod == 0 && ch == 1 { 1 } else { 0 }];
            if kod != 0 && self.dynrng {
                let zisk = dynrng_zisk(kod);
                for v in k.iter_mut() {
                    *v *= zisk;
                }
            }
        }
    }

    /// Jeden blok rámca: rozbor a koeficienty ([`DekoderAc3::blok`]) a kontrola konca rámca.
    fn blok_ramca(
        &mut self,
        b: &mut Bity,
        h: &Hlavicka,
        stav: &mut StavRamca,
        blk: usize,
    ) -> Vysledok<Vec<[f32; 256]>> {
        let koef = self.blok(b, h, stav, blk)?;
        if b.poloha > h.dlzka * 8 {
            return Err(chyba("blok presahuje koniec rámca")); // §7.10.2 bod 21
        }
        self.statistika.blokov += 1;
        Ok(koef)
    }

    /// Jeden blok `audblk` (tabuľka 5.3): rozbor a výpočet transformačných koeficientov všetkých kanálov.
    fn blok(
        &mut self,
        b: &mut Bity,
        h: &Hlavicka,
        s: &mut StavRamca,
        blk: usize,
    ) -> Vysledok<Vec<[f32; 256]>> {
        let nfchans = h.nfchans();
        let acmod = h.acmod;
        let zac = b.poloha;
        for ch in 0..nfchans {
            s.blksw[ch] = b.priznak();
            self.statistika.kratke += s.blksw[ch] as u64;
        }
        for ch in 0..nfchans {
            s.dithflag[ch] = b.priznak();
        }
        if let Some(p) = self.polohy.as_mut() {
            p.push(((zac..zac + nfchans).collect(), (zac + nfchans..zac + 2 * nfchans).collect()));
        }
        // dynamický rozsah (§5.4.3.3–6): bez nového slova sa opakuje, v bloku 0 je 0
        for i in 0..if acmod == 0 { 2 } else { 1 } {
            if b.priznak() {
                s.dynrng[i] = b.citaj(8) as u8;
                self.statistika.dynrng += (s.dynrng[i] != 0) as u64;
            } else if blk == 0 {
                s.dynrng[i] = 0;
            }
        }
        // stratégia väzby (§5.4.3.7–13)
        let cplinu_predtym = if blk == 0 { false } else { s.cplinu };
        s.cplinu_predtym = cplinu_predtym;
        if b.priznak() {
            s.cplinu = b.priznak();
            if s.cplinu {
                if acmod < 2 {
                    return Err(chyba("väzba v režime 1/0 alebo 1+1")); // §7.10.2 bod 22
                }
                for ch in 0..nfchans {
                    s.chincpl[ch] = b.priznak();
                }
                s.phsflginu = acmod == 2 && b.priznak();
                s.cplbegf = b.citaj(4) as usize;
                s.cplendf = b.citaj(4) as i32;
                if s.cplbegf > s.cplkoniec() - 1 {
                    return Err(chyba("cplbegf > cplendf + 2")); // bod 3
                }
                let ncplsubnd = s.cplkoniec() - s.cplbegf;
                s.cplbndstrc = [false; 18];
                for bnd in 1..ncplsubnd {
                    s.cplbndstrc[s.cplbegf + bnd] = b.priznak();
                }
                if s.chincpl[..nfchans].iter().filter(|&&c| c).count() < 2 {
                    return Err(chyba("menej ako dva kanály vo väzbe")); // bod 2
                }
            } else {
                s.chincpl = [false; 5];
                s.phsflginu = false;
            }
        } else if blk == 0 {
            return Err(chyba("cplstre = 0 v bloku 0")); // bod 1
        }
        if s.cplinu {
            self.statistika.vazba += 1;
            // koordináty väzby (§5.4.3.14–18, §7.4.3)
            let (pasma, npasiem) = pasma_vazby(s);
            let pasma = &pasma[..npasiem];
            let mut cplcoe_niektory = false;
            for ch in 0..nfchans {
                if !s.chincpl[ch] {
                    continue;
                }
                let cplcoe = b.priznak();
                if !cplcoe && !cplinu_predtym {
                    return Err(chyba("chýbajú koordináty väzby")); // bod 4
                }
                if cplcoe {
                    cplcoe_niektory |= ch < 2;
                    citaj_koordinaty(b, pasma, &mut s.cplco[ch]);
                }
            }
            if acmod == 2 && s.phsflginu && cplcoe_niektory {
                for &(sb, n) in pasma {
                    let f = b.priznak();
                    for k in sb..sb + n {
                        s.phsflg[k] = f;
                    }
                }
            }
            if !s.phsflginu {
                s.phsflg = [false; 18];
            }
        }
        // rematrix (§5.4.3.19–20, tabuľka 5.15)
        if acmod == 2 {
            if b.priznak() {
                let pasiem = rematrix_pasiem(s);
                for r in 0..4 {
                    s.rematflg[r] = r < pasiem && b.priznak();
                }
            } else if blk == 0 {
                return Err(chyba("rematstr = 0 v bloku 0")); // bod 5
            }
        }
        // stratégie exponentov (§5.4.3.21–24)
        if s.cplinu {
            s.strategia[VAZBOVY] = b.citaj(2) as u8;
            if s.strategia[VAZBOVY] == 0 && !cplinu_predtym {
                return Err(chyba("cplexpstr = opakovať bez predošlej väzby")); // bod 6
            }
        }
        for ch in 0..nfchans {
            s.strategia[ch] = b.citaj(2) as u8;
            if s.strategia[ch] == 0 && blk == 0 {
                return Err(chyba("chexpstr = opakovať v bloku 0")); // bod 8
            }
        }
        if h.lfeon {
            s.strategia[LFE] = b.citaj(1) as u8;
            if s.strategia[LFE] == 0 && blk == 0 {
                return Err(chyba("lfeexpstr = opakovať v bloku 0")); // bod 10
            }
            self.statistika.lfe += 1;
        }
        for ch in 0..nfchans {
            if s.strategia[ch] != 0 {
                if s.chincpl[ch] {
                    s.endmant[ch] = s.cplstrtmant();
                } else {
                    let chbwcod = b.citaj(6) as usize;
                    if chbwcod > 60 {
                        return Err(chyba("chbwcod > 60")); // bod 11
                    }
                    s.endmant[ch] = (chbwcod + 12) * 3 + 37;
                }
            }
        }
        citaj_exponenty(b, s, h)?;
        self.pocitaj_strategie(s, h);
        // parametre rozdelenia bitov (§5.4.3.30–46)
        if b.priznak() {
            s.rozdelenie.sdcycod = b.citaj(2) as u8;
            s.rozdelenie.fdcycod = b.citaj(2) as u8;
            s.rozdelenie.sgaincod = b.citaj(2) as u8;
            s.rozdelenie.dbpbcod = b.citaj(2) as u8;
            s.rozdelenie.floorcod = b.citaj(3) as u8;
        } else if blk == 0 {
            return Err(chyba("baie = 0 v bloku 0")); // bod 12
        }
        if b.priznak() {
            s.rozdelenie.csnroffst = b.citaj(6) as u8;
            if s.cplinu {
                s.fsnroffst[VAZBOVY] = b.citaj(4) as u8;
                s.fgaincod[VAZBOVY] = b.citaj(3) as u8;
            }
            for ch in 0..nfchans {
                s.fsnroffst[ch] = b.citaj(4) as u8;
                s.fgaincod[ch] = b.citaj(3) as u8;
            }
            if h.lfeon {
                s.fsnroffst[LFE] = b.citaj(4) as u8;
                s.fgaincod[LFE] = b.citaj(3) as u8;
            }
        } else if blk == 0 {
            return Err(chyba("snroffste = 0 v bloku 0")); // bod 13
        }
        if s.cplinu {
            if b.priznak() {
                s.cplfleak = b.citaj(3) as u8;
                s.cplsleak = b.citaj(3) as u8;
            } else if !cplinu_predtym {
                return Err(chyba("cplleake = 0 pri zapnutí väzby")); // bod 14
            }
        }
        // delta rozdelenia bitov (§5.4.3.47–57): kód 0 opakovať, 1 nové, 2 žiadna, 3 vyhradené
        if b.priznak() {
            citaj_deltu(b, s, nfchans)?;
        } else if blk == 0 {
            s.delta = Default::default();
            s.zapisy.iter_mut().for_each(|z| *z += 1);
        }
        // preskočenie (§5.4.3.58–60)
        if b.priznak() {
            let skipl = b.citaj(9) as usize;
            b.preskoc(skipl * 8);
            self.statistika.preskok += 1;
        }
        // rozdelenie bitov (§7.2.2) a mantisy (§7.3)
        if blk == 0 {
            self.bap_kluc = [None; 7];
        }
        let nulove = self.rozdel_blok(s, h, [false; 7])?;
        const NULY: [[u8; 256]; 7] = [[0; 256]; 7];
        let bap: &[[u8; 256]; 7] = if nulove { &NULY } else { &self.bap };
        for i in 0..6 {
            self.statistika.delta += s.delta[i].is_some() as u64;
        }
        // mantisy v poradí toku: kanály, väzbový kanál po prvom kanáli vo väzbe, LFE
        let mut mantisy = [[0f32; 256]; 7]; // hodnota mantisy (bez exponentu); NaN = bap 0 (dither)
        let mut skupiny = Skupiny::default();
        let mut vazbovy_precitany = false;
        for ch in 0..nfchans {
            let end = if s.chincpl[ch] { s.cplstrtmant() } else { s.endmant[ch] };
            citaj_mantisy(b, &bap[ch], 0, end, &mut skupiny, &mut mantisy[ch])?;
            if s.cplinu && s.chincpl[ch] && !vazbovy_precitany {
                let (zac, kon) = (s.cplstrtmant(), s.cplendmant());
                citaj_mantisy(b, &bap[VAZBOVY], zac, kon, &mut skupiny, &mut mantisy[VAZBOVY])?;
                vazbovy_precitany = true;
            }
        }
        if h.lfeon {
            citaj_mantisy(b, &bap[LFE], 0, 7, &mut skupiny, &mut mantisy[LFE])?;
        }
        // koeficienty: mantisa · 2^−exp, väzba, dither (H232: vektor z pamäte, vynulovaný)
        let mut koef = self.pamat_koef.pop().unwrap_or_default();
        koef.clear();
        koef.resize(h.kanalov(), [0f32; 256]);
        for ch in 0..nfchans {
            let end = if s.chincpl[ch] { s.cplstrtmant() } else { s.endmant[ch] };
            for k in 0..end {
                koef[ch][k] = self.hodnota(mantisy[ch][k], s.dithflag[ch]) * mocnina2(-(s.exp[ch][k] as i32));
            }
            if s.cplinu && s.chincpl[ch] {
                for k in s.cplstrtmant()..s.cplendmant() {
                    let sb = (k - 37) / 12;
                    let m = self.hodnota(mantisy[VAZBOVY][k], s.dithflag[ch]);
                    let mut v = m * mocnina2(-(s.exp[VAZBOVY][k] as i32)) * s.cplco[ch][sb] * 8.0;
                    if ch == 1 && acmod == 2 && s.phsflg[sb] {
                        v = -v;
                    }
                    koef[ch][k] = v;
                }
            }
        }
        if s.cplinu && acmod == 2 && s.phsflg.iter().any(|&f| f) {
            self.statistika.fazove_priznaky += 1;
        }
        if h.lfeon {
            for k in 0..7 {
                // LFE nemá dithflag (tabuľka 5.3) – bap 0 je nula
                koef[nfchans][k] = self.hodnota(mantisy[LFE][k], false) * mocnina2(-(s.exp[LFE][k] as i32));
            }
        }
        // rematrix (§7.5.4) – len pod hranicou väzby, najviac po užšiu šírku kanálov
        if acmod == 2 {
            let hranice = [13usize, 25, 37, 61, 253];
            let horna = if s.cplinu { s.cplstrtmant() } else { s.endmant[0].min(s.endmant[1]) };
            for r in 0..rematrix_pasiem(s) {
                if !s.rematflg[r] {
                    continue;
                }
                self.statistika.rematrix += 1;
                for k in hranice[r]..hranice[r + 1].min(horna) {
                    let (l, p) = (koef[0][k], koef[1][k]);
                    koef[0][k] = l + p;
                    koef[1][k] = l - p;
                }
            }
        }
        // dynamický rozsah (§7.7.1): Ch2 v režime 1+1 má dynrng2, inak všetky kanály (aj LFE) dynrng
        if let Some(z) = self.zaznam.as_mut() {
            z.push(format!(
                "blksw={:?} dynrng={:?} cplinu={} cplbegf={} cplendf={} remat={:?} strategia={:?} delta={}",
                &s.blksw[..nfchans],
                s.dynrng,
                s.cplinu,
                s.cplbegf,
                s.cplendf,
                s.rematflg,
                s.strategia,
                s.delta.iter().filter(|d| d.is_some()).count()
            ));
        }
        self.dynrng_kanalov(s, h, &mut koef, blk);
        Ok(koef)
    }

    /// Rozdelenie bitov všetkých kanálov bloku (§7.2.2) do `self.bap`; vráti `true`, ak sú všetky SNR posuny nulové
    /// (všetky bap = 0, `self.bap` sa nemení). `hebap[i]` = kanál `i` s AHT (príloha E §3.4.3.1: hebaptab namiesto
    /// baptab). H128: kanál sa počíta znova len pri zmene niektorého vstupu (inak `bap` z predošlého bloku).
    fn rozdel_blok(&mut self, s: &StavRamca, h: &Hlavicka, hebap: [bool; 7]) -> Vysledok<bool> {
        let nfchans = h.nfchans();
        let nulove = s.rozdelenie.csnroffst == 0
            && (0..nfchans).all(|ch| s.fsnroffst[ch] == 0)
            && (!s.cplinu || s.fsnroffst[VAZBOVY] == 0)
            && (!h.lfeon || s.fsnroffst[LFE] == 0);
        if nulove {
            self.statistika.nulove_rozdelenie += 1;
            return Ok(true);
        }
        let mut kanaly = [(0usize, 0usize, 0usize); 7];
        let mut n = 0;
        for ch in 0..nfchans {
            kanaly[n] = (ch, 0, s.endmant[ch]);
            n += 1;
        }
        if s.cplinu {
            kanaly[n] = (VAZBOVY, s.cplstrtmant(), s.cplendmant());
            n += 1;
        }
        if h.lfeon {
            kanaly[n] = (LFE, 0, 7);
            n += 1;
        }
        for &(i, start, end) in &kanaly[..n] {
            let kluc = KlucRozdelenia {
                start,
                end,
                rozdelenie: s.rozdelenie,
                fsnroffst: s.fsnroffst[i],
                fgaincod: s.fgaincod[i],
                unik: (s.cplfleak, s.cplsleak),
                zapisy: s.zapisy[i],
                hebap: hebap[i],
            };
            if !self.pamat_rozdelenia || self.bap_kluc[i] != Some(kluc) {
                self.bap_kluc[i] = None;
                self.bap[i] = [0; 256];
                let tab = if hebap[i] { &tabulky_eac3::HEBAPTAB } else { &BAPTAB };
                rozdel_bity(s, h, i, start, end, tab, &mut self.bap[i])?;
                self.bap_kluc[i] = Some(kluc);
            }
        }
        Ok(false)
    }

    /// Hodnota mantisy; NaN označuje bap = 0 – dither pri dithflag (§7.3.4), inak nula.
    fn hodnota(&mut self, m: f32, dithflag: bool) -> f32 {
        if !m.is_nan() {
            m
        } else if dithflag && !self.bez_ditheru {
            self.statistika.dither += 1;
            self.dither()
        } else {
            0.0
        }
    }
}

/// 2^e presne (|e| ≤ 60).
fn mocnina2(e: i32) -> f32 {
    f32::from_bits(((127 + e.clamp(-126, 127)) as u32) << 23)
}

/// Zisk dynrng (§7.7.1.2, tabuľka 7.29): X (3 bity so znamienkom) → 2^(X+1), Y → 0.1Y₃Y₄Y₅Y₆Y₇ (base 2).
fn dynrng_zisk(kod: u8) -> f32 {
    let x = ((kod as i8) >> 5) as i32;
    let y = (kod & 0x1F) as f32;
    mocnina2(x + 1) * (32.0 + y) / 64.0
}

/// Počet pásiem rematrixu (tabuľka 5.15).
fn rematrix_pasiem(s: &StavRamca) -> usize {
    if !s.cplinu || s.cplbegf > 2 {
        4
    } else if s.cplbegf > 0 {
        3
    } else {
        2
    }
}

/// Exponenty bloku (§7.1.3; príloha E tabuľka E1.4 – rovnaká syntax): väzbový kanál, kanály plnej šírky (s gainrng),
/// LFE – pre každý kanál, ktorého stratégia nie je „opakovať“.
fn citaj_exponenty(b: &mut Bity, s: &mut StavRamca, h: &Hlavicka) -> Vysledok<()> {
    let nfchans = h.nfchans();
    if s.cplinu && s.strategia[VAZBOVY] != 0 {
        let absexp = (b.citaj(4) as i32) << 1;
        let n = s.cplendmant() - s.cplstrtmant();
        let skupina = velkost_skupiny(s.strategia[VAZBOVY]);
        let ngrps = n / (3 * skupina);
        let mut docasne = [0u8; 256];
        dekoduj_exponenty(b, absexp, ngrps, skupina, &mut docasne)?;
        let zac = s.cplstrtmant();
        s.exp[VAZBOVY][zac..zac + n].copy_from_slice(&docasne[1..1 + n]);
        s.zapisy[VAZBOVY] += 1;
    }
    for ch in 0..nfchans {
        if s.strategia[ch] != 0 {
            let absexp = b.citaj(4) as i32;
            let skupina = velkost_skupiny(s.strategia[ch]);
            let endmant = s.endmant[ch];
            let ngrps = match skupina {
                1 => (endmant - 1) / 3,
                2 => (endmant - 1 + 3) / 6,
                _ => (endmant - 1 + 9) / 12,
            };
            let mut docasne = [0u8; 256];
            dekoduj_exponenty(b, absexp, ngrps, skupina, &mut docasne)?;
            s.exp[ch] = docasne;
            s.zapisy[ch] += 1;
            b.preskoc(2); // gainrng (§7.9.5 – len pre pevnú čiarku)
        }
    }
    if h.lfeon && s.strategia[LFE] != 0 {
        let absexp = b.citaj(4) as i32;
        let mut docasne = [0u8; 256];
        dekoduj_exponenty(b, absexp, 2, 1, &mut docasne)?;
        s.exp[LFE] = docasne;
        s.zapisy[LFE] += 1;
    }
    Ok(())
}

/// Dekódovanie skupín exponentov (§7.1.3, pseudokód): `exp[0]` = absolútny exponent, ďalej každý absolútny
/// exponent skopírovaný do `skupina` polôh (D15 1, D25 2, D45 4).
fn dekoduj_exponenty(
    b: &mut Bity,
    absexp: i32,
    ngrps: usize,
    skupina: usize,
    exp: &mut [u8; 256],
) -> Vysledok<()> {
    exp[0] = absexp as u8;
    let mut predosly = absexp;
    let mut poloha = 1;
    for _ in 0..ngrps {
        let gexp = b.citaj(7) as i32;
        if gexp > 124 {
            return Err(chyba("skupina exponentov > 124")); // §7.10.2 bod 17
        }
        for m in [gexp / 25, (gexp % 25) / 5, (gexp % 25) % 5] {
            predosly += m - 2; // dexp = M − 2
            if !(0..=24).contains(&predosly) {
                return Err(chyba("exponent mimo 0–24"));
            }
            for _ in 0..skupina {
                if poloha < 256 {
                    exp[poloha] = predosly as u8;
                }
                poloha += 1;
            }
        }
    }
    Ok(())
}

/// Skupiny mantís (§7.3.5) – zdieľané v rámci bloku naprieč sadami exponentov. H128: pevné polia s počtom
/// zostávajúcich (predtým `Vec` – alokácia pri každej skupine); poradie ako `pop()` z `[m₃, m₂, m₁]`.
#[derive(Default)]
struct Skupiny {
    b1: [f32; 3],
    n1: usize,
    b2: [f32; 3],
    n2: usize,
    b4: [f32; 2],
    n4: usize,
}

/// Mantisy bap[zac..kon] (§7.3): NaN pre bap = 0.
fn citaj_mantisy(
    b: &mut Bity,
    bap: &[u8; 256],
    zac: usize,
    kon: usize,
    skup: &mut Skupiny,
    von: &mut [f32; 256],
) -> Vysledok<()> {
    for k in zac..kon {
        von[k] = match bap[k] {
            0 => f32::NAN,
            1 => {
                if skup.n1 == 0 {
                    let kod = b.citaj(5) as usize;
                    if kod > 26 {
                        return Err(chyba("skupina 3 úrovní > 26")); // bod 18
                    }
                    skup.b1 = [KVANT_3[kod % 3], KVANT_3[(kod % 9) / 3], KVANT_3[kod / 9]];
                    skup.n1 = 3;
                }
                skup.n1 -= 1;
                skup.b1[skup.n1]
            }
            2 => {
                if skup.n2 == 0 {
                    let kod = b.citaj(7) as usize;
                    if kod > 124 {
                        return Err(chyba("skupina 5 úrovní > 124")); // bod 19
                    }
                    skup.b2 = [KVANT_5[kod % 5], KVANT_5[(kod % 25) / 5], KVANT_5[kod / 25]];
                    skup.n2 = 3;
                }
                skup.n2 -= 1;
                skup.b2[skup.n2]
            }
            3 => KVANT_7[(b.citaj(3) as usize).min(6)],
            4 => {
                if skup.n4 == 0 {
                    let kod = b.citaj(7) as usize;
                    if kod > 120 {
                        return Err(chyba("skupina 11 úrovní > 120")); // bod 20
                    }
                    skup.b4 = [KVANT_11[kod % 11], KVANT_11[kod / 11]];
                    skup.n4 = 2;
                }
                skup.n4 -= 1;
                skup.b4[skup.n4]
            }
            5 => KVANT_15[(b.citaj(4) as usize).min(14)],
            bap => {
                // asymetrická (§7.3.2): doplnkový kód, desatinná čiarka za znamienkom
                let n = BITY_MANTISY[bap as usize] as u32;
                let m = b.citaj(n) as i32;
                let so_znamienkom = (m << (32 - n)) >> (32 - n);
                so_znamienkom as f32 * mocnina2(1 - n as i32)
            }
        };
    }
    Ok(())
}

/// Rozdelenie bitov jedného kanála (§7.2.2, celočíselne podľa pseudokódu) do `bap[start..end]`.
fn rozdel_bity(
    s: &StavRamca,
    h: &Hlavicka,
    i: usize,
    start: usize,
    end: usize,
    tab: &[u8; 64],
    bap: &mut [u8; 256],
) -> Vysledok<()> {
    if start >= end {
        return Ok(());
    }
    let r = &s.rozdelenie;
    let sdecay = SLOWDEC[r.sdcycod as usize];
    let fdecay = FASTDEC[r.fdcycod as usize];
    let sgain = SLOWGAIN[r.sgaincod as usize];
    let dbknee = DBPBTAB[r.dbpbcod as usize];
    let floor = FLOORTAB[r.floorcod as usize];
    let fgain = FASTGAIN[s.fgaincod[i] as usize];
    let snroffset = (((r.csnroffst as i32 - 15) << 4) + s.fsnroffst[i] as i32) << 2;
    let exp = &s.exp[i];
    // §7.2.2.2
    let mut psd = [0i32; 256];
    for bin in start..end {
        psd[bin] = 3072 - ((exp[bin] as i32) << 7);
    }
    // §7.2.2.3 – integrácia po pásmach s logaritmickým sčítaním
    let mut bndpsd = [0i32; 50];
    let mut j = start;
    let mut k = MASKTAB[start] as usize;
    loop {
        let lastbin = (BNDTAB[k] as usize + BNDSZ[k] as usize).min(end);
        bndpsd[k] = psd[j];
        j += 1;
        while j < lastbin {
            bndpsd[k] = logadd(bndpsd[k], psd[j]);
            j += 1;
        }
        k += 1;
        if end <= lastbin {
            break;
        }
    }
    // §7.2.2.4 – excitácia
    let bndstrt = MASKTAB[start] as usize;
    let bndend = MASKTAB[end - 1] as usize + 1;
    let mut excite = [0i32; 50];
    let (mut fastleak, mut slowleak);
    let mut lowcomp = 0;
    let begin;
    if bndstrt == 0 {
        lowcomp = calc_lowcomp(lowcomp, bndpsd[0], bndpsd[1], 0);
        excite[0] = bndpsd[0] - fgain - lowcomp;
        lowcomp = calc_lowcomp(lowcomp, bndpsd[1], bndpsd[2], 1);
        excite[1] = bndpsd[1] - fgain - lowcomp;
        let mut zac = 7;
        fastleak = 0;
        slowleak = 0;
        for bin in 2..7 {
            let posledny_lfe = bndend == 7 && bin == 6;
            if !posledny_lfe {
                lowcomp = calc_lowcomp(lowcomp, bndpsd[bin], bndpsd[bin + 1], bin);
            }
            fastleak = bndpsd[bin] - fgain;
            slowleak = bndpsd[bin] - sgain;
            excite[bin] = fastleak - lowcomp;
            if !posledny_lfe && bndpsd[bin] <= bndpsd[bin + 1] {
                zac = bin + 1;
                break;
            }
        }
        for bin in zac..bndend.min(22) {
            if !(bndend == 7 && bin == 6) {
                lowcomp = calc_lowcomp(lowcomp, bndpsd[bin], bndpsd[bin + 1], bin);
            }
            fastleak -= fdecay;
            fastleak = fastleak.max(bndpsd[bin] - fgain);
            slowleak -= sdecay;
            slowleak = slowleak.max(bndpsd[bin] - sgain);
            excite[bin] = (fastleak - lowcomp).max(slowleak);
        }
        begin = 22;
    } else {
        // väzbový kanál
        fastleak = ((s.cplfleak as i32) << 8) + 768;
        slowleak = ((s.cplsleak as i32) << 8) + 768;
        begin = bndstrt;
    }
    for bin in begin..bndend {
        fastleak -= fdecay;
        fastleak = fastleak.max(bndpsd[bin] - fgain);
        slowleak -= sdecay;
        slowleak = slowleak.max(bndpsd[bin] - sgain);
        excite[bin] = fastleak.max(slowleak);
    }
    // §7.2.2.5 – maskovacia krivka
    let mut mask = [0i32; 50];
    for bin in bndstrt..bndend {
        if bndpsd[bin] < dbknee {
            excite[bin] += (dbknee - bndpsd[bin]) >> 2;
        }
        mask[bin] = excite[bin].max(prah_pocutia(h, bin));
    }
    // §7.2.2.6 – delta rozdelenia bitov
    if i < 6
        && let Some(d) = &s.delta[i]
    {
        let mut band = 0usize;
        for &(offst, len, ba) in &d.segmenty {
            band += offst as usize;
            let delta = if ba >= 4 { (ba as i32 - 3) << 7 } else { (ba as i32 - 4) << 7 };
            for _ in 0..len {
                if band >= 50 {
                    return Err(chyba("delta rozdelenia bitov za pásmom 49")); // body 15, 16
                }
                mask[band] += delta;
                band += 1;
            }
        }
    }
    // §7.2.2.7 – ukazovatele rozdelenia bitov
    let mut i_bin = start;
    let mut j = MASKTAB[start] as usize;
    loop {
        let lastbin = (BNDTAB[j] as usize + BNDSZ[j] as usize).min(end);
        let mut m = mask[j] - snroffset - floor;
        if m < 0 {
            m = 0;
        }
        m &= 0x1fe0;
        m += floor;
        while i_bin < lastbin {
            let adresa = ((psd[i_bin] - m) >> 5).clamp(0, 63);
            bap[i_bin] = tab[adresa as usize];
            i_bin += 1;
        }
        j += 1;
        if end <= lastbin {
            break;
        }
    }
    Ok(())
}

/// Prah počutia `hth[pásmo][fscod]` (tabuľka 7.16). **H228:** pri polovičných vzorkovaniach E-AC-3 (fscod 3,
/// `fscod2`, príloha E tabuľka E2.3) text normy tabuľku neurčuje – použije sa stĺpec `fscod2` (24 / 22,05 / 16 kHz
/// ako 48 / 44,1 / 32 kHz) s pásmom `pásmo >> 1` (pásmo pri polovičnom vzorkovaní pokrýva polovičné frekvencie);
/// hypotéza bez rozhodcu (kodér FFmpeg tieto vzorkovania nevie).
fn prah_pocutia(h: &Hlavicka, pasmo: usize) -> i32 {
    match h.eac3 {
        Some(e) if e.fscod == 3 => HTH[e.fscod2 as usize % 3][pasmo >> 1],
        _ => HTH[h.fscod as usize % 3][pasmo],
    }
}

/// Podpásma väzby zoskupené do pásiem podľa `cplbndstrc` (§7.4.2): (prvé podpásmo, počet), počet pásiem.
fn pasma_vazby(s: &StavRamca) -> ([(usize, usize); 18], usize) {
    let mut pasma = [(0usize, 0usize); 18];
    let mut n = 0;
    for sb in s.cplbegf..s.cplkoniec().min(18) {
        if sb > s.cplbegf && s.cplbndstrc[sb] && n > 0 {
            pasma[n - 1].1 += 1;
        } else {
            pasma[n] = (sb, 1);
            n += 1;
        }
    }
    (pasma, n)
}

/// Koordináty väzby jedného kanála (§5.4.3.15–18, §7.4.3): mstrcplco a pre každé pásmo exponent a mantisa;
/// hodnota sa rozpíše do podpásiem pásma.
fn citaj_koordinaty(b: &mut Bity, pasma: &[(usize, usize)], cplco: &mut [f32; 18]) {
    let mstrcplco = b.citaj(2) as i32;
    for &(sb, n) in pasma {
        let e = b.citaj(4) as i32;
        let m = b.citaj(4) as f32;
        let docasne = if e == 15 { m / 16.0 } else { (m + 16.0) / 32.0 };
        let co = docasne * mocnina2(-(e + 3 * mstrcplco));
        for k in sb..sb + n {
            cplco[k] = co;
        }
    }
}

/// Delta rozdelenia bitov (§5.4.3.47–57, príloha E tabuľka E1.4 – rovnaké poradie): kódy väzbového kanála
/// a kanálov, potom segmenty; kód 0 opakovať, 1 nové, 2 žiadna, 3 vyhradené.
fn citaj_deltu(b: &mut Bity, s: &mut StavRamca, nfchans: usize) -> Vysledok<()> {
    let mut kody = [2u8; 6];
    if s.cplinu {
        kody[VAZBOVY] = b.citaj(2) as u8;
    }
    for ch in 0..nfchans {
        kody[ch] = b.citaj(2) as u8;
    }
    for i in [VAZBOVY, 0, 1, 2, 3, 4] {
        if (i == VAZBOVY && !s.cplinu) || (i < 5 && i >= nfchans) {
            continue;
        }
        match kody[i] {
            0 => {}
            1 => {
                let nseg = b.citaj(3) as usize + 1;
                let mut d = Delta::default();
                for _ in 0..nseg {
                    let offst = b.citaj(5) as u8;
                    let len = b.citaj(4) as u8;
                    let ba = b.citaj(3) as u8;
                    d.segmenty.push((offst, len, ba));
                }
                s.delta[i] = Some(d);
                s.zapisy[i] += 1;
            }
            2 => {
                s.delta[i] = None;
                s.zapisy[i] += 1;
            }
            _ => return Err(chyba("vyhradený kód deltbae")),
        }
    }
    Ok(())
}

/// logadd (§7.2.2.3).
fn logadd(a: i32, b: i32) -> i32 {
    let c = a - b;
    let adresa = ((c.abs() >> 1) as usize).min(255);
    if c >= 0 { a + LATAB[adresa] } else { b + LATAB[adresa] }
}

/// calc_lowcomp (§7.2.2.4).
fn calc_lowcomp(mut a: i32, b0: i32, b1: i32, bin: usize) -> i32 {
    if bin < 7 {
        if b0 + 256 == b1 {
            a = 384;
        } else if b0 > b1 {
            a = (a - 64).max(0);
        }
    } else if bin < 20 {
        if b0 + 256 == b1 {
            a = 320;
        } else if b0 > b1 {
            a = (a - 64).max(0);
        }
    } else {
        a = (a - 128).max(0);
    }
    a
}

#[cfg(test)]
mod skusky;

/// **H228:** dekodér vie E-AC-3 (ATSC A/52:2018 príloha E) – pre zapojenie do prehrávača (`Kodek::Eac3` →
/// [`dekoder::Ac3Dekoder`], ten istý dekodér zvuku ako AC-3). Rozšírená väzba (ECPL) sa bezpečne odmietne (chyba
/// rámca), objekty Dolby Atmos (JOC) sa nedekódujú (tok sa dekóduje ako E-AC-3 bez objektov).
pub fn podporuje_eac3() -> bool {
    true
}

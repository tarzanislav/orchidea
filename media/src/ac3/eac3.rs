//! **E-AC-3** (H228) podľa textu normy **ATSC A/52:2018, príloha E** – nadstavba dekodéra AC-3 v tomto module:
//! čítanie bitov, exponenty (§7.1.3), rozdelenie bitov (§7.2.2), mantisy (§7.3), väzba (§7.4), rematrix (§7.5),
//! dynrng (§7.7.1), IMDCT s oknom a prekrytím (§7.9) aj zmiešanie na stereo pred IMDCT (H124) sú spoločné.
//!
//! Čo pridáva príloha E (čísla oddielov sú oddiely prílohy E):
//! - **syncinfo a bsi** (tabuľky E1.1, E1.2): `strmtyp`, `substreamid`, `frmsiz`, `fscod2` (polovičné
//!   vzorkovania, tabuľka E2.3), `numblkscod` (1, 2, 3 alebo 6 blokov, tabuľka E2.4), `chanmap` (tabuľka E2.5),
//!   mixdata a infomdat sa prečítajú (preskočia), jediné CRC na konci rámca (§3.2);
//! - **audfrm** (tabuľka E1.3): stratégie exponentov po blokoch alebo za rámec (tabuľka E2.10), AHT stavy
//!   (§3.4.2), stratégie SNR posunu (tabuľka E2.9), TPNP (syntax), útlm SPX;
//! - **audblk** (tabuľka E1.4): **SPX** (§3.6 – preklad koeficientov, miešanie so šumom, zárez na hraniciach,
//!   škálovanie koordinátmi), **AHT** (§3.4 – hebaptab, VQ tabuľky E4.1–E4.7, GAQ tabuľky E3.3–E3.6, inverzná
//!   DCT-II dĺžky 6 priamym vzorcom §3.4.5), väzba s `firstcplcos`, rematrix s `nrematbd` (§3.3.2), `endmant`
//!   (§3.3.3).
//!
//! **Obmedzenia (rozhodnuté a zapísané):**
//! - **rozšírená väzba ECPL** (§3.5) sa nespracúva – rámec s `ecplinu = 1` sa **bezpečne odmietne** (chyba, žiadny
//!   zvuk z toho rámca; spracovanie potrebuje koeficienty nasledujúceho bloku – oneskorenie o blok);
//! - **TPNP** (§3.7) – syntax sa prečíta, časové spracovanie pred prechodom sa nerobí (zvuk je platný, len bez
//!   potlačenia šumu pred prechodom);
//! - **pgmscl, extpgmscl, mixdata** (§3.10) patria miešaniu s iným programom – prečítajú sa, neuplatnia;
//! - **AHT pri hebap 0** (H234): mantisa bez bitov (tabuľka E3.2) – §7.3.4 platí pre každú mantisu s 0 bitmi:
//!   pri dithflag = 1 náhodná hodnota, pri dithflag = 0 nula. Dither sa priradí mantise C(k, m) **po** inverznej
//!   DCT (§3.4.5 – exponent sa uplatní až na C(k, m)), v každom bloku podľa dithflag toho bloku; pri väzbovom kanáli
//!   po vybratí kanála z väzby (§7.3.4). Druhé čítanie (náhodné X(k, j) pred inverznou DCT bez ohľadu na dithflag)
//!   zodpovedá rozhodcovi FFmpeg, ale odporuje vete „pri dithflag = 0 sa použije nula“ (§7.3.4);
//! - **šum SPX** (§3.6.4.2.4): ľubovoľný generátor s nulovou strednou hodnotou a jednotkovým rozptylom – vlastný
//!   (xorshift, rovnomerne ±√3);
//! - **poradie rematrix → SPX**: text ho neurčuje; preklad SPX kopíruje koeficienty kanálov (ľavý, pravý), preto
//!   sa rematrix urobí pred SPX.

use super::tabulky_eac3::*;
use super::*;

/// Najkratší rámec, ktorý sa vôbec skúša (syncinfo, bsi a errorcheck).
const NAJKRATSI: usize = 8;

/// Syncinfo a začiatok bsi rámca E-AC-3 (tabuľky E1.1, E1.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HlavickaEac3 {
    /// 0 nezávislý, 1 závislý podtok, 2 nezávislý prevedený z AC-3 (tabuľka E2.1).
    pub strmtyp: u8,
    pub substreamid: u8,
    /// Dĺžka rámca v bajtoch: (frmsiz + 1) · 2.
    pub dlzka: usize,
    pub fscod: u8,
    /// Polovičné vzorkovanie (len pri fscod = 3).
    pub fscod2: u8,
    pub numblkscod: u8,
    /// Blokov po 256 vzoriek (tabuľka E2.4).
    pub blokov: usize,
    pub frekvencia: u32,
    pub acmod: u8,
    pub lfeon: bool,
    pub bsid: u8,
}

impl HlavickaEac3 {
    /// Rozpozná hlavičku E-AC-3 (bsid 11–16 – §2.3.1.6: verzie 11–15 dekóduje dekodér verzie 16).
    pub fn z_bajtov(b: &[u8]) -> Option<HlavickaEac3> {
        if b.len() < 6 || b[0] != 0x0B || b[1] != 0x77 {
            return None;
        }
        let strmtyp = b[2] >> 6;
        let bsid = b[5] >> 3;
        if strmtyp == 3 || !(11..=16).contains(&bsid) {
            return None;
        }
        let frmsiz = (((b[2] & 7) as usize) << 8) | b[3] as usize;
        let fscod = b[4] >> 6;
        let (fscod2, numblkscod) = if fscod == 3 { ((b[4] >> 4) & 3, 3) } else { (0, (b[4] >> 4) & 3) };
        if fscod == 3 && fscod2 == 3 {
            return None; // tabuľka E2.3 – vyhradené
        }
        let frekvencia = if fscod == 3 {
            [24_000, 22_050, 16_000][fscod2 as usize]
        } else {
            [48_000, 44_100, 32_000][fscod as usize]
        };
        let dlzka = (frmsiz + 1) * 2;
        if dlzka < NAJKRATSI {
            return None;
        }
        Some(HlavickaEac3 {
            strmtyp,
            substreamid: (b[2] >> 3) & 7,
            dlzka,
            fscod,
            fscod2,
            numblkscod,
            blokov: [1, 2, 3, 6][numblkscod as usize],
            frekvencia,
            acmod: (b[4] >> 1) & 7,
            lfeon: b[4] & 1 != 0,
            bsid,
        })
    }

    /// Závislý podtok (strmtyp 1) – patrí k predošlému nezávislému.
    pub fn zavisly(&self) -> bool {
        self.strmtyp == 1
    }

    /// Spoločná hlavička (pre rozloženie kanálov a rozdelenie bitov).
    pub fn hlavicka(&self) -> Hlavicka {
        Hlavicka {
            fscod: if self.fscod == 3 { self.fscod2 } else { self.fscod },
            frmsizecod: 0,
            frekvencia: self.frekvencia,
            dlzka: self.dlzka,
            bsid: self.bsid,
            bsmod: 0,
            acmod: self.acmod,
            lfeon: self.lfeon,
            eac3: Some(*self),
        }
    }
}

/// Rozloženie kanálov závislého podtoku podľa `chanmap` (tabuľka E2.5, bit 0 = najvyšší bit poľa): pre každý
/// kódovaný kanál toku (kanály plnej šírky v poradí acmod, potom LFE) bit [`RozlozenieKanalov`] alebo 0, ak také
/// umiestnenie spoločné poradie nemá (Lsd/Rsd, Lw/Rw, Lts/Rts, LFE2 – kanál sa vynechá). Bez `chanmap` (§3.8.2)
/// určí umiestnenia acmod a lfeon.
pub fn umiestnenia_kanalov(acmod: u8, lfeon: bool, chanmap: Option<u16>) -> Vec<u32> {
    type R = RozlozenieKanalov;
    let mut v: Vec<u32> = match chanmap {
        None => {
            let mut v: Vec<u32> = match acmod & 7 {
                0 | 2 => vec![R::PREDNY_LAVY, R::PREDNY_PRAVY],
                1 => vec![R::PREDNY_STRED],
                3 => vec![R::PREDNY_LAVY, R::PREDNY_STRED, R::PREDNY_PRAVY],
                4 => vec![R::PREDNY_LAVY, R::PREDNY_PRAVY, R::ZADNY_STRED],
                5 => vec![R::PREDNY_LAVY, R::PREDNY_STRED, R::PREDNY_PRAVY, R::ZADNY_STRED],
                6 => vec![R::PREDNY_LAVY, R::PREDNY_PRAVY, R::BOCNY_LAVY, R::BOCNY_PRAVY],
                _ => vec![R::PREDNY_LAVY, R::PREDNY_STRED, R::PREDNY_PRAVY, R::BOCNY_LAVY, R::BOCNY_PRAVY],
            };
            if lfeon {
                v.push(R::BASY);
            }
            v
        }
        Some(mapa) => {
            // tabuľka E2.5: (bit, umiestnenia – dvojica = dva susedné kanály)
            const MIESTA: [&[u32]; 16] = [
                &[R::PREDNY_LAVY],
                &[R::PREDNY_STRED],
                &[R::PREDNY_PRAVY],
                &[R::BOCNY_LAVY],
                &[R::BOCNY_PRAVY],
                &[R::PREDNY_LAVY_STRED, R::PREDNY_PRAVY_STRED],
                &[R::ZADNY_LAVY, R::ZADNY_PRAVY],
                &[R::ZADNY_STRED],
                &[R::HORNY_STRED],
                &[0, 0],
                &[0, 0],
                &[R::HORNY_PREDNY_LAVY, R::HORNY_PREDNY_PRAVY],
                &[R::HORNY_PREDNY_STRED],
                &[0, 0],
                &[0],
                &[R::BASY],
            ];
            let mut v = Vec::new();
            for (bit, miesta) in MIESTA.iter().enumerate() {
                if mapa & (0x8000 >> bit) != 0 {
                    v.extend_from_slice(miesta);
                }
            }
            v
        }
    };
    // počet umiestnení musí sedieť s počtom kódovaných kanálov (§2.3.1.8) – inak sa prebytočné vynechajú
    let kanalov = [2, 1, 2, 3, 3, 4, 4, 5][(acmod & 7) as usize] + lfeon as usize;
    v.resize(kanalov, 0);
    v
}

/// Začiatok podpásma SPX v koeficientoch (tabuľka E3.13: 25 + 12·podpásmo).
fn spx_kos(podpasmo: usize) -> usize {
    25 + 12 * podpasmo
}

/// Stav rámca E-AC-3: audfrm (tabuľka E1.3) a stav blokov, ktorý AC-3 nemá.
#[derive(Clone, Debug)]
pub(super) struct RamecEac3 {
    pub(super) h: HlavickaEac3,
    blkswe: bool,
    dithflage: bool,
    bamode: bool,
    snroffststr: u8,
    frmfgaincode: bool,
    dbaflde: bool,
    skipflde: bool,
    cplstre: [bool; 6],
    cplinu: [bool; 6],
    cplexpstr: [u8; 6],
    chexpstr: [[u8; 5]; 6],
    lfeexpstr: [u8; 6],
    /// AHT: 0 nie, 1 áno (mantisy sa ešte nečítali), −1 mantisy celého rámca už prečítané.
    cplahtinu: i8,
    chahtinu: [i8; 5],
    lfeahtinu: i8,
    frmcsnroffst: u8,
    frmfsnroffst: u8,
    chinspxatten: [bool; 5],
    spxattencod: [u8; 5],
    firstspxcos: [bool; 5],
    firstcplcos: [bool; 5],
    firstcplleak: bool,
    // SPX (§2.3.3.1–13, §3.6)
    spxinu: bool,
    chinspx: [bool; 5],
    spxstrtf: usize,
    spxbegf: usize,
    spx_zac: usize,
    spx_kon: usize,
    spxbndstrc: [bool; 17],
    nspxbnds: usize,
    spxbndsz: [usize; 17],
    spxco: [[f32; 17]; 5],
    nblend: [[f32; 17]; 5],
    sblend: [[f32; 17]; 5],
    nrematbd: usize,
}

impl RamecEac3 {
    fn ahtinu(&self) -> [bool; 7] {
        let mut a = [false; 7];
        for ch in 0..5 {
            a[ch] = self.chahtinu[ch] != 0;
        }
        a[VAZBOVY] = self.cplahtinu != 0;
        a[LFE] = self.lfeahtinu != 0;
        a
    }
}

/// Bitové polohy pre nástroj rozhodcu (`media_ac3 --uprav`): príznaky blkswe a dithflage v audfrm a začiatok
/// každého bloku (tam sú blksw a dithflag, ak sú zapnuté).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PolohyEac3 {
    pub blkswe: usize,
    pub dithflage: usize,
    pub bloky: Vec<usize>,
    pub kanalov: usize,
    /// Koniec posledného bloku (za ním auxdata a errorcheck).
    pub koniec: usize,
}

/// bsi (tabuľka E1.2) od strmtyp po addbsi; vráti `chanmap`.
/// H332: do `u` úrovne miešania LoRo (`lorocmixlev`, `lorosurmixlev`), `dialnorm` a `compr`.
fn bsi(b: &mut Bity, e: &HlavickaEac3, u: &mut UrovneMiesania) -> Vysledok<Option<u16>> {
    b.poloha = 16;
    b.preskoc(2 + 3 + 11 + 2 + 2 + 3 + 1 + 5); // strmtyp … bsid (už v hlavičke)
    let acmod = e.acmod;
    *u = UrovneMiesania::EAC3;
    u.dialnorm = b.citaj(5) as u8;
    if b.priznak() {
        u.compr = Some(b.citaj(8) as u8);
    }
    if acmod == 0 {
        b.preskoc(5); // dialnorm2
        if b.priznak() {
            b.preskoc(8); // compr2
        }
    }
    let mut chanmap = None;
    if e.strmtyp == 1 && b.priznak() {
        chanmap = Some(b.citaj(16) as u16);
    }
    if b.priznak() {
        // mixmdate (§2.3.1.9–61)
        if acmod > 2 {
            b.preskoc(2); // dmixmod
        }
        if acmod & 1 != 0 && acmod > 2 {
            b.preskoc(3); // ltrtcmixlev
            u.stred = STRED_3_BITY[b.citaj(3) as usize]; // lorocmixlev
        }
        if acmod & 4 != 0 {
            b.preskoc(3); // ltrtsurmixlev
            u.zadne = ZADNE_3_BITY[b.citaj(3) as usize]; // lorosurmixlev
        }
        if e.lfeon && b.priznak() {
            b.preskoc(5); // lfemixlevcod
        }
        if e.strmtyp == 0 {
            if b.priznak() {
                b.preskoc(6); // pgmscl
            }
            if acmod == 0 && b.priznak() {
                b.preskoc(6); // pgmscl2
            }
            if b.priznak() {
                b.preskoc(6); // extpgmscl
            }
            match b.citaj(2) {
                1 => b.preskoc(5),  // premixcmpsel, drcsrc, premixcmpscl
                2 => b.preskoc(12), // mixdata
                3 => {
                    // mixdeflen: pole mixdata má (mixdeflen + 2) bajtov (§2.3.1.22) – vrátane mixdata2e,
                    // mixdata3e a výplne mixdatafill
                    let mixdeflen = b.citaj(5) as usize;
                    b.preskoc(8 * (mixdeflen + 2));
                }
                _ => {}
            }
            if acmod < 2 {
                if b.priznak() {
                    b.preskoc(14); // panmean, paninfo
                }
                if acmod == 0 && b.priznak() {
                    b.preskoc(14); // panmean2, paninfo2
                }
            }
            if b.priznak() {
                // frmmixcfginfoe
                if e.numblkscod == 0 {
                    b.preskoc(5);
                } else {
                    for _ in 0..e.blokov {
                        if b.priznak() {
                            b.preskoc(5);
                        }
                    }
                }
            }
        }
    }
    if b.priznak() {
        // infomdate (§2.3.1.62–63)
        b.preskoc(3 + 1 + 1); // bsmod, copyrightb, origbs
        if acmod == 2 {
            b.preskoc(4); // dsurmod, dheadphonmod
        }
        if acmod >= 6 {
            b.preskoc(2); // dsurexmod
        }
        if b.priznak() {
            b.preskoc(8); // mixlevel, roomtyp, adconvtyp
        }
        if acmod == 0 && b.priznak() {
            b.preskoc(8);
        }
        if e.fscod < 3 {
            b.preskoc(1); // sourcefscod
        }
    }
    if e.strmtyp == 0 && e.numblkscod != 3 {
        b.preskoc(1); // convsync
    }
    if e.strmtyp == 2 {
        let blkid = e.numblkscod == 3 || b.priznak();
        if blkid {
            b.preskoc(6); // frmsizecod
        }
    }
    if b.priznak() {
        let addbsil = b.citaj(6) as usize;
        b.preskoc((addbsil + 1) * 8);
    }
    Ok(chanmap)
}

/// audfrm (tabuľka E1.3).
fn audfrm(b: &mut Bity, e: &HlavickaEac3, polohy: Option<&mut PolohyEac3>) -> Vysledok<RamecEac3> {
    let nfchans = [2, 1, 2, 3, 3, 4, 4, 5][e.acmod as usize];
    let blokov = e.blokov;
    let (expstre, ahte) = if e.numblkscod == 3 { (b.priznak(), b.priznak()) } else { (true, false) };
    let snroffststr = b.citaj(2) as u8;
    if snroffststr == 3 {
        return Err(chyba("E-AC-3: vyhradená stratégia SNR posunu")); // tabuľka E2.9
    }
    let transproce = b.priznak();
    if let Some(p) = polohy {
        p.blkswe = b.poloha;
        p.dithflage = b.poloha + 1;
        p.kanalov = nfchans;
    }
    let blkswe = b.priznak();
    let dithflage = b.priznak();
    let bamode = b.priznak();
    let frmfgaincode = b.priznak();
    let dbaflde = b.priznak();
    let skipflde = b.priznak();
    let spxattene = b.priznak();
    let mut f = RamecEac3 {
        h: *e,
        blkswe,
        dithflage,
        bamode,
        snroffststr,
        frmfgaincode,
        dbaflde,
        skipflde,
        cplstre: [false; 6],
        cplinu: [false; 6],
        cplexpstr: [0; 6],
        chexpstr: [[0; 5]; 6],
        lfeexpstr: [0; 6],
        cplahtinu: 0,
        chahtinu: [0; 5],
        lfeahtinu: 0,
        frmcsnroffst: 0,
        frmfsnroffst: 0,
        chinspxatten: [false; 5],
        spxattencod: [0; 5],
        firstspxcos: [true; 5],
        firstcplcos: [true; 5],
        firstcplleak: true,
        spxinu: false,
        chinspx: [false; 5],
        spxstrtf: 0,
        spxbegf: 0,
        spx_zac: 0,
        spx_kon: 0,
        // §3.6.2: pri začiatku rámca sa skopíruje predvolená štruktúra pásiem (tabuľka E2.11)
        spxbndstrc: PREDVOLENE_PASMA_SPX,
        nspxbnds: 0,
        spxbndsz: [0; 17],
        spxco: [[0.0; 17]; 5],
        nblend: [[0.0; 17]; 5],
        sblend: [[0.0; 17]; 5],
        nrematbd: 4,
    };
    // väzba
    if e.acmod > 1 {
        f.cplstre[0] = true;
        f.cplinu[0] = b.priznak();
        for blk in 1..blokov {
            f.cplstre[blk] = b.priznak();
            f.cplinu[blk] = if f.cplstre[blk] { b.priznak() } else { f.cplinu[blk - 1] };
        }
    }
    // stratégie exponentov
    if expstre {
        for blk in 0..blokov {
            if f.cplinu[blk] {
                f.cplexpstr[blk] = b.citaj(2) as u8;
            }
            for ch in 0..nfchans {
                f.chexpstr[blk][ch] = b.citaj(2) as u8;
            }
        }
    } else {
        let ncplblks = f.cplinu[..blokov].iter().filter(|&&c| c).count();
        if e.acmod > 1 && ncplblks > 0 {
            let frm = b.citaj(5) as usize;
            f.cplexpstr = STRATEGIE_RAMCA[frm];
        }
        for ch in 0..nfchans {
            let frm = b.citaj(5) as usize;
            for blk in 0..6 {
                f.chexpstr[blk][ch] = STRATEGIE_RAMCA[frm][blk];
            }
        }
    }
    if e.lfeon {
        for blk in 0..blokov {
            f.lfeexpstr[blk] = b.citaj(1) as u8;
        }
    }
    // stratégie exponentov prevodníka na AC-3
    if e.strmtyp == 0 {
        let convexpstre = e.numblkscod == 3 || b.priznak();
        if convexpstre {
            b.preskoc(5 * nfchans);
        }
    }
    // AHT (§3.4.2: počet prenosov exponentov v rámci; AHT len pri 6 blokoch)
    if ahte {
        let ncplblks = f.cplinu.iter().filter(|&&c| c).count();
        let ncplregs = (0..6).filter(|&blk| f.cplstre[blk] || f.cplexpstr[blk] != 0).count();
        f.cplahtinu = (ncplblks == 6 && ncplregs == 1 && b.priznak()) as i8;
        for ch in 0..nfchans {
            let nchregs = (0..6).filter(|&blk| f.chexpstr[blk][ch] != 0).count();
            f.chahtinu[ch] = (nchregs == 1 && b.priznak()) as i8;
        }
        if e.lfeon {
            let nlferegs = (0..6).filter(|&blk| f.lfeexpstr[blk] != 0).count();
            f.lfeahtinu = (nlferegs == 1 && b.priznak()) as i8;
        }
    }
    if snroffststr == 0 {
        f.frmcsnroffst = b.citaj(6) as u8;
        f.frmfsnroffst = b.citaj(4) as u8;
    }
    if transproce {
        // TPNP (§2.3.2.21–23) – syntax; časové spracovanie §3.7 sa nerobí (obmedzenie v dokumentácii modulu)
        for _ in 0..nfchans {
            if b.priznak() {
                b.preskoc(10 + 8); // transprocloc, transproclen
            }
        }
    }
    if spxattene {
        for ch in 0..nfchans {
            f.chinspxatten[ch] = b.priznak();
            if f.chinspxatten[ch] {
                f.spxattencod[ch] = b.citaj(5) as u8;
            }
        }
    }
    let blkstrtinfoe = e.numblkscod != 0 && b.priznak();
    if blkstrtinfoe {
        // nblkstrtbits = (numblks − 1)·(4 + ceiling(log2(words_per_frame))) (§2.3.2.27)
        let slov = e.dlzka / 2;
        let log = usize::BITS - (slov - 1).leading_zeros();
        b.preskoc((blokov - 1) * (4 + log as usize));
    }
    Ok(f)
}

/// Počet pásiem rematrixu (príloha E §3.3.2; rozšírená väzba sa odmieta skôr).
fn nrematbd(s: &StavRamca, f: &RamecEac3) -> usize {
    if s.cplinu {
        rematrix_pasiem(s)
    } else if f.spxinu && f.spxbegf < 2 {
        3
    } else {
        4
    }
}

/// Mantisa skalárneho kvantizéra s GAQ (§3.4.4.2, tabuľky E3.5 a E3.6): `m` bitov pri zisku 1; pri zisku 2 a 4
/// malá mantisa m − 1, resp. m − 2 bitov (delená ziskom), a ak je to značka (plná záporná hodnota), nasleduje
/// veľká mantisa m − 1, resp. m bitov s premapovaním `y = x + a·x + b`. Pri zisku 1 premapovanie symetrického
/// kvantizéra (b = 0).
fn mantisa_gaq(b: &mut Bity, hebap: usize, zisk: u8) -> f32 {
    let m = BITY_HEBAP[hebap] as u32;
    let r = &PREMAPOVANIE[hebap - 8];
    let zlomok_c = |c: i16| c as f32 * (1.0 / 32768.0);
    match zisk {
        2 | 4 => {
            let ms = if zisk == 2 { m - 1 } else { m - 2 };
            let kod = b.citaj(ms);
            if kod == 1 << (ms - 1) {
                let ml = if zisk == 2 { m - 1 } else { m };
                let x = zlomok(b.citaj(ml), ml);
                let (a, bk, bz) = if zisk == 2 { (r[1], r[2], r[3]) } else { (r[4], r[5], r[6]) };
                x + x * zlomok_c(a) + zlomok_c(if x >= 0.0 { bk } else { bz })
            } else {
                zlomok(kod, ms) * (1.0 / zisk as f32)
            }
        }
        _ => {
            let x = zlomok(b.citaj(m), m);
            x + x * zlomok_c(r[0])
        }
    }
}

/// `n`-bitový doplnkový kód ako zlomok (desatinná čiarka za znamienkom): hodnota / 2^(n−1).
fn zlomok(kod: u32, n: u32) -> f32 {
    let v = ((kod << (32 - n)) as i32) >> (32 - n);
    v as f32 * mocnina2(1 - n as i32)
}

/// Tabuľky VQ podľa hebap 1–7 (tabuľky E4.1–E4.7).
const VQ: [&[[i16; 6]]; 8] = [&[], &VQ1, &VQ2, &VQ3, &VQ4, &VQ5, &VQ6, &VQ7];

/// Mantisy AHT jedného kanála pre celý rámec (tabuľka E1.4, §3.4.2–3.4.4): gaqmod, zisky GAQ, potom pre každý
/// kôš 6 mantís (skalárne, GAQ) alebo index VQ. `von[kôš][j]` = X(k, j) pred inverznou DCT; kôš s hebap 0 (bez
/// bitov) má NaN – dither alebo nula sa rozhodne až pri C(k, m) podľa dithflag bloku (§7.3.4).
///
/// `vq4_rozhodcu` je len pre porovnanie s rozhodcom (H234, [`DekoderAc3::odchylka_vq4_rozhodcu`]).
fn citaj_aht(
    b: &mut Bity,
    hebap: &[u8; 256],
    zac: usize,
    kon: usize,
    von: &mut [[f32; 6]; 256],
    vq4_rozhodcu: bool,
) -> Vysledok<()> {
    let gaqmod = b.citaj(2) as u8;
    let endbap: u8 = if gaqmod < 2 { 12 } else { 17 };
    let aktivnych = (zac..kon).filter(|&k| (8..endbap).contains(&hebap[k])).count();
    let sekcii = match gaqmod {
        0 => 0,
        1 | 2 => aktivnych,
        _ => aktivnych.div_ceil(3),
    };
    let mut zisky = [1u8; 256];
    match gaqmod {
        1 | 2 => {
            let velky = if gaqmod == 1 { 2 } else { 4 };
            for z in zisky.iter_mut().take(sekcii) {
                *z = if b.priznak() { velky } else { 1 };
            }
        }
        3 => {
            for i in 0..sekcii {
                let g = b.citaj(5) as usize;
                if g > 26 {
                    return Err(chyba("E-AC-3: skupina ziskov GAQ > 26"));
                }
                for (j, m) in [g / 9, (g % 9) / 3, g % 3].into_iter().enumerate() {
                    if let Some(z) = zisky.get_mut(3 * i + j) {
                        *z = [1, 2, 4][m];
                    }
                }
            }
        }
        _ => {}
    }
    let mut aktivny = 0;
    for k in zac..kon {
        let hb = hebap[k] as usize;
        von[k] = match hb {
            0 => [f32::NAN; 6],
            1..=7 => {
                let index = b.citaj(BITY_VQ[hb] as u32) as usize;
                let v = if vq4_rozhodcu && hb == 4 {
                    // H234 [F]: rozhodca dekóduje index i hodnotou riadku i + 1 tabuľky E4.4 a index 31 nulovým
                    // vektorom – len pre porovnanie, výstup dekodéra je podľa normy
                    VQ4.get(index + 1).copied().unwrap_or_default()
                } else {
                    VQ[hb].get(index).copied().unwrap_or_default()
                };
                v.map(|x| x as f32 * (1.0 / 32768.0))
            }
            _ => {
                let zisk = if hb < endbap as usize {
                    aktivny += 1;
                    zisky[aktivny - 1]
                } else {
                    1
                };
                let mut x = [0f32; 6];
                for v in x.iter_mut() {
                    *v = mantisa_gaq(b, hb.min(19), zisk);
                }
                x
            }
        };
    }
    Ok(())
}

/// Inverzná DCT-II AHT (§3.4.5): `C(k, m) = √2 · Σ_j R_j · X(k, j) · cos(j(2m + 1)π/12)`, R₀ = 1/√2, inak 1.
/// Tabuľka `[m][j]` sa počíta vlastným kosínusom (`jadro::matematika`, bitovo rovnako na každej platforme – R307).
pub(super) fn tabulka_idct6() -> [[f32; 6]; 6] {
    let mut t = [[0f32; 6]; 6];
    for (m, riadok) in t.iter_mut().enumerate() {
        for (j, v) in riadok.iter_mut().enumerate() {
            let r = if j == 0 { core::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
            let uhol = (j * (2 * m + 1)) as f64 * core::f64::consts::PI / 12.0;
            *v = (core::f64::consts::SQRT_2 * r * orchidea_jadro::matematika::cos(uhol)) as f32;
        }
    }
    t
}

/// Hodnota bloku `m` z mantís AHT jedného koša (súčin s riadkom tabuľky, bez FMA).
fn idct6(t: &[[f32; 6]; 6], x: &[f32; 6], m: usize) -> f32 {
    let r = &t[m];
    let mut s = 0f32;
    for j in 0..6 {
        s += r[j] * x[j];
    }
    s
}

impl DekoderAc3 {
    /// Šum SPX (§3.6.4.2.4): nulová stredná hodnota, jednotkový rozptyl – rovnomerne ±√3 (xorshift32).
    fn sum_spx(&mut self) -> f32 {
        let mut x = self.nahoda;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.nahoda = x;
        ((x >> 8) as f32 * (1.0 / 16_777_216.0) - 0.5) * (2.0 * 1.732_050_8)
    }

    /// Koeficienty všetkých blokov rámca E-AC-3 (jeden podtok): pre každý blok koeficienty kanálov v poradí toku
    /// (kanály plnej šírky, potom LFE) a blksw.
    pub(super) fn koeficienty_eac3(
        &mut self,
        ramec: &[u8],
        stereo: bool,
    ) -> Vysledok<(Hlavicka, Vec<BlokKoeficientov>)> {
        let h = Hlavicka::z_bajtov(ramec).ok_or_else(|| chyba("hlavička"))?;
        let e = h.eac3.ok_or_else(|| chyba("nie je E-AC-3"))?;
        if ramec.len() < h.dlzka {
            return Err(chyba("E-AC-3: rámec je kratší ako frmsiz"));
        }
        let ramec = &ramec[..h.dlzka];
        // §3.2: jediné CRC pokrýva celý rámec bez synchronizačného slova
        if self.kontrola_crc && crc16(&ramec[2..]) != 0 {
            self.statistika.chyby_crc += 1;
            return Err(chyba("E-AC-3: CRC"));
        }
        self.zmena_rezimu(&h, stereo);
        self.statistika.ramcov += 1;
        self.statistika.eac3 += 1;
        self.statistika.zavisle += e.zavisly() as u64;
        let mut b = Bity { data: ramec, poloha: 16 };
        let mut urovne = UrovneMiesania::EAC3;
        let chanmap = bsi(&mut b, &e, &mut urovne)?;
        self.urovne = urovne;
        let mut polohy = self.polohy_eac3.take();
        let mut f = audfrm(&mut b, &e, polohy.as_mut())?;
        self.chanmap = chanmap;
        let mut s = StavRamca::novy();
        // tabuľka E2.12 – predvolená štruktúra pásiem väzby pre prvý blok s väzbou
        s.cplbndstrc = PREDVOLENE_PASMA_VAZBY;
        let mut bloky = std::mem::take(&mut self.pamat_blokov);
        let mut vysledok = Ok(());
        for blk in 0..e.blokov {
            if let Some(p) = polohy.as_mut() {
                p.bloky.push(b.poloha);
            }
            match self.blok_eac3(&mut b, &h, &mut f, &mut s, blk) {
                Ok(koef) => {
                    // errorcheck (encinfo, crc2) – 17 bitov na konci rámca
                    if b.poloha + 17 > h.dlzka * 8 {
                        vysledok = Err(chyba("E-AC-3: blok presahuje koniec rámca"));
                        break;
                    }
                    self.statistika.blokov += 1;
                    bloky.push((koef, s.blksw));
                }
                Err(c) => {
                    vysledok = Err(c);
                    break;
                }
            }
        }
        if let Some(mut p) = polohy {
            p.koniec = b.poloha;
            self.polohy_eac3 = Some(p);
        }
        vysledok.map(|_| (h, bloky))
    }

    /// Jeden blok `audblk` E-AC-3 (tabuľka E1.4): rozbor a koeficienty kanálov v poradí toku.
    fn blok_eac3(
        &mut self,
        b: &mut Bity,
        h: &Hlavicka,
        f: &mut RamecEac3,
        s: &mut StavRamca,
        blk: usize,
    ) -> Vysledok<Vec<[f32; 256]>> {
        let nfchans = h.nfchans();
        let acmod = h.acmod;
        let e = f.h;
        // prepnutie bloku a dither
        for ch in 0..nfchans {
            s.blksw[ch] = f.blkswe && b.priznak();
            self.statistika.kratke += s.blksw[ch] as u64;
        }
        for ch in 0..nfchans {
            s.dithflag[ch] = !f.dithflage || b.priznak();
        }
        // dynamický rozsah – ako AC-3 (§5.4.3.3–6)
        for i in 0..if acmod == 0 { 2 } else { 1 } {
            if b.priznak() {
                s.dynrng[i] = b.citaj(8) as u8;
                self.statistika.dynrng += (s.dynrng[i] != 0) as u64;
            } else if blk == 0 {
                s.dynrng[i] = 0;
            }
        }
        // stratégia SPX (§2.3.3.1–8)
        let spxstre = blk == 0 || b.priznak();
        if spxstre {
            f.spxinu = b.priznak();
            if f.spxinu {
                if acmod == 1 {
                    f.chinspx = [true, false, false, false, false];
                } else {
                    for ch in 0..nfchans {
                        f.chinspx[ch] = b.priznak();
                    }
                }
                f.spxstrtf = b.citaj(2) as usize;
                f.spxbegf = b.citaj(3) as usize;
                let spxendf = b.citaj(3) as usize;
                f.spx_zac = if f.spxbegf < 6 { f.spxbegf + 2 } else { f.spxbegf * 2 - 3 };
                f.spx_kon = if spxendf < 3 { spxendf + 5 } else { spxendf * 2 + 3 };
                if f.spx_zac >= f.spx_kon {
                    return Err(chyba("E-AC-3: začiatok SPX nie je pod koncom"));
                }
                if f.spxstrtf >= f.spx_zac {
                    return Err(chyba("E-AC-3: oblasť kopírovania SPX je prázdna"));
                }
                if b.priznak() {
                    for bnd in f.spx_zac + 1..f.spx_kon {
                        f.spxbndstrc[bnd] = b.priznak();
                    }
                }
                // §3.6.2 – počet a veľkosti pásiem
                f.nspxbnds = 1;
                f.spxbndsz = [0; 17];
                f.spxbndsz[0] = 12;
                for bnd in f.spx_zac + 1..f.spx_kon {
                    if f.spxbndstrc[bnd] {
                        f.spxbndsz[f.nspxbnds - 1] += 12;
                    } else {
                        f.spxbndsz[f.nspxbnds] = 12;
                        f.nspxbnds += 1;
                    }
                }
            } else {
                f.chinspx = [false; 5];
                f.firstspxcos = [true; 5];
            }
        }
        // koordináty SPX (§2.3.3.9–13, §3.6.3) a miešacie činitele (§3.6.4.2.1)
        if f.spxinu {
            self.statistika.spx += 1;
            for ch in 0..nfchans {
                if !f.chinspx[ch] {
                    f.firstspxcos[ch] = true;
                    continue;
                }
                let spxcoe = if f.firstspxcos[ch] {
                    f.firstspxcos[ch] = false;
                    true
                } else {
                    b.priznak()
                };
                if spxcoe {
                    let spxblnd = b.citaj(5) as f32;
                    let mstrspxco = b.citaj(2) as i32;
                    let noffset = spxblnd / 32.0;
                    let koniec = spx_kos(f.spx_kon) as f32;
                    let mut spxmant = spx_kos(f.spx_zac);
                    for bnd in 0..f.nspxbnds {
                        let exp = b.citaj(4) as i32;
                        let mant = b.citaj(2) as f32;
                        let docasne = if exp == 15 { mant / 4.0 } else { (mant + 4.0) / 8.0 };
                        f.spxco[ch][bnd] = docasne * mocnina2(-(exp + 3 * mstrspxco));
                        let velkost = f.spxbndsz[bnd];
                        let nratio =
                            ((spxmant as f32 + 0.5 * velkost as f32) / koniec - noffset).clamp(0.0, 1.0);
                        f.nblend[ch][bnd] = nratio.sqrt();
                        f.sblend[ch][bnd] = (1.0 - nratio).sqrt();
                        spxmant += velkost;
                    }
                }
            }
        }
        // stratégia väzby (§2.3.3.14–15)
        let cplinu_predtym = blk > 0 && f.cplinu[blk - 1];
        s.cplinu_predtym = cplinu_predtym;
        if f.cplstre[blk] {
            if f.cplinu[blk] {
                if b.priznak() {
                    // ecplinu – rozšírená väzba (§3.5) sa nespracúva: rámec sa odmietne (bez zlého zvuku)
                    self.statistika.ecpl += 1;
                    return Err(chyba("E-AC-3: rozšírená väzba (ECPL) nie je podporovaná"));
                }
                if acmod == 2 {
                    s.chincpl[0] = true;
                    s.chincpl[1] = true;
                } else {
                    for ch in 0..nfchans {
                        s.chincpl[ch] = b.priznak();
                    }
                }
                s.phsflginu = acmod == 2 && b.priznak();
                s.cplbegf = b.citaj(4) as usize;
                s.cplendf = if !f.spxinu {
                    b.citaj(4) as i32
                } else if f.spxbegf < 6 {
                    f.spxbegf as i32 - 2
                } else {
                    f.spxbegf as i32 * 2 - 7
                };
                if s.cplkoniec() <= s.cplbegf {
                    return Err(chyba("cplbegf > cplendf + 2"));
                }
                if b.priznak() {
                    for bnd in 1..s.cplkoniec() - s.cplbegf {
                        s.cplbndstrc[s.cplbegf + bnd] = b.priznak();
                    }
                }
                if !s.chincpl[..nfchans].iter().any(|&c| c) {
                    return Err(chyba("E-AC-3: väzba bez kanálov"));
                }
            } else {
                s.chincpl = [false; 5];
                f.firstcplcos = [true; 5];
                f.firstcplleak = true;
                s.phsflginu = false;
            }
        }
        s.cplinu = f.cplinu[blk];
        if s.cplinu {
            // koordináty väzby (§2.3.3, §7.4.3) – prvé v rámci vždy
            self.statistika.vazba += 1;
            let (pasma, npasiem) = pasma_vazby(s);
            let pasma = &pasma[..npasiem];
            let mut cplcoe_niektory = false;
            for ch in 0..nfchans {
                if !s.chincpl[ch] {
                    f.firstcplcos[ch] = true;
                    continue;
                }
                let cplcoe = if f.firstcplcos[ch] {
                    f.firstcplcos[ch] = false;
                    true
                } else {
                    b.priznak()
                };
                if cplcoe {
                    cplcoe_niektory |= ch < 2;
                    citaj_koordinaty(b, pasma, &mut s.cplco[ch]);
                }
            }
            if acmod == 2 && s.phsflginu && cplcoe_niektory {
                for &(sb, n) in pasma {
                    let p = b.priznak();
                    for k in sb..sb + n {
                        s.phsflg[k] = p;
                    }
                }
            }
            if !s.phsflginu {
                s.phsflg = [false; 18];
            }
        }
        // rematrix (§3.3.2)
        if acmod == 2 && (blk == 0 || b.priznak()) {
            f.nrematbd = nrematbd(s, f);
            for r in 0..4 {
                s.rematflg[r] = r < f.nrematbd && b.priznak();
            }
        }
        // stratégie exponentov bloku (z audfrm) a kontroly ako §7.10.2
        s.strategia[VAZBOVY] = if s.cplinu { f.cplexpstr[blk] } else { 0 };
        if s.cplinu && s.strategia[VAZBOVY] == 0 && !cplinu_predtym {
            return Err(chyba("cplexpstr = opakovať bez predošlej väzby"));
        }
        for ch in 0..nfchans {
            s.strategia[ch] = f.chexpstr[blk][ch];
            if s.strategia[ch] == 0 && blk == 0 {
                return Err(chyba("chexpstr = opakovať v bloku 0"));
            }
        }
        if h.lfeon {
            s.strategia[LFE] = f.lfeexpstr[blk];
            if s.strategia[LFE] == 0 && blk == 0 {
                return Err(chyba("lfeexpstr = opakovať v bloku 0"));
            }
            self.statistika.lfe += 1;
        }
        // šírka pásma kanálov (§3.3.3)
        for ch in 0..nfchans {
            if s.strategia[ch] != 0 {
                if s.chincpl[ch] {
                    s.endmant[ch] = s.cplstrtmant();
                } else if f.chinspx[ch] {
                    s.endmant[ch] = spx_kos(f.spx_zac);
                } else {
                    let chbwcod = b.citaj(6) as usize;
                    if chbwcod > 60 {
                        return Err(chyba("chbwcod > 60"));
                    }
                    s.endmant[ch] = (chbwcod + 12) * 3 + 37;
                }
            }
        }
        citaj_exponenty(b, s, h)?;
        self.pocitaj_strategie(s, h);
        // parametre rozdelenia bitov
        if f.bamode {
            if b.priznak() {
                s.rozdelenie.sdcycod = b.citaj(2) as u8;
                s.rozdelenie.fdcycod = b.citaj(2) as u8;
                s.rozdelenie.sgaincod = b.citaj(2) as u8;
                s.rozdelenie.dbpbcod = b.citaj(2) as u8;
                s.rozdelenie.floorcod = b.citaj(3) as u8;
            } else if blk == 0 {
                return Err(chyba("baie = 0 v bloku 0"));
            }
        } else {
            s.rozdelenie.sdcycod = 2;
            s.rozdelenie.fdcycod = 1;
            s.rozdelenie.sgaincod = 1;
            s.rozdelenie.dbpbcod = 2;
            s.rozdelenie.floorcod = 7;
        }
        // SNR posun (tabuľka E2.9)
        if f.snroffststr == 0 {
            s.rozdelenie.csnroffst = f.frmcsnroffst;
            s.fsnroffst = [f.frmfsnroffst; 7];
        } else if blk == 0 || b.priznak() {
            s.rozdelenie.csnroffst = b.citaj(6) as u8;
            if f.snroffststr == 1 {
                s.fsnroffst = [b.citaj(4) as u8; 7];
            } else {
                if s.cplinu {
                    s.fsnroffst[VAZBOVY] = b.citaj(4) as u8;
                }
                for ch in 0..nfchans {
                    s.fsnroffst[ch] = b.citaj(4) as u8;
                }
                if h.lfeon {
                    s.fsnroffst[LFE] = b.citaj(4) as u8;
                }
            }
        }
        // rýchle zisky
        if f.frmfgaincode && b.priznak() {
            if s.cplinu {
                s.fgaincod[VAZBOVY] = b.citaj(3) as u8;
            }
            for ch in 0..nfchans {
                s.fgaincod[ch] = b.citaj(3) as u8;
            }
            if h.lfeon {
                s.fgaincod[LFE] = b.citaj(3) as u8;
            }
        } else {
            s.fgaincod = [4; 7];
        }
        if e.strmtyp == 0 && b.priznak() {
            b.preskoc(10); // convsnroffst
        }
        if s.cplinu {
            let cplleake = if f.firstcplleak {
                f.firstcplleak = false;
                true
            } else {
                b.priznak()
            };
            if cplleake {
                s.cplfleak = b.citaj(3) as u8;
                s.cplsleak = b.citaj(3) as u8;
            }
        }
        if f.dbaflde && b.priznak() {
            citaj_deltu(b, s, nfchans)?;
        }
        if f.skipflde && b.priznak() {
            let skipl = b.citaj(9) as usize;
            b.preskoc(skipl * 8);
            self.statistika.preskok += 1;
        }
        // rozdelenie bitov (AHT kanály hebaptab – §3.4.3.1) a mantisy
        if blk == 0 {
            self.bap_kluc = [None; 7];
        }
        let ahtinu = f.ahtinu();
        let nulove = self.rozdel_blok(s, h, ahtinu)?;
        const NULY: [[u8; 256]; 7] = [[0; 256]; 7];
        let bap: &[[u8; 256]; 7] = if nulove { &NULY } else { &self.bap };
        let mut mantisy = [[0f32; 256]; 7];
        let mut skupiny = Skupiny::default();
        let mut vazbovy = false;
        let (cpl_zac, cpl_kon) = (s.cplstrtmant(), s.cplendmant());
        for ch in 0..nfchans {
            let end = if s.chincpl[ch] { cpl_zac } else { s.endmant[ch] };
            match f.chahtinu[ch] {
                0 => citaj_mantisy(b, &bap[ch], 0, end, &mut skupiny, &mut mantisy[ch])?,
                1 => {
                    citaj_aht(b, &bap[ch], 0, end, &mut self.aht[ch], self.odchylka_vq4_rozhodcu)?;
                    f.chahtinu[ch] = -1;
                    self.statistika.aht += 1;
                }
                _ => {}
            }
            if s.cplinu && s.chincpl[ch] && !vazbovy {
                match f.cplahtinu {
                    0 => citaj_mantisy(
                        b,
                        &bap[VAZBOVY],
                        cpl_zac,
                        cpl_kon,
                        &mut skupiny,
                        &mut mantisy[VAZBOVY],
                    )?,
                    1 => {
                        let vq4 = self.odchylka_vq4_rozhodcu;
                        citaj_aht(b, &bap[VAZBOVY], cpl_zac, cpl_kon, &mut self.aht[VAZBOVY], vq4)?;
                        f.cplahtinu = -1;
                        self.statistika.aht += 1;
                    }
                    _ => {}
                }
                vazbovy = true;
            }
        }
        if h.lfeon {
            match f.lfeahtinu {
                0 => citaj_mantisy(b, &bap[LFE], 0, 7, &mut skupiny, &mut mantisy[LFE])?,
                1 => {
                    citaj_aht(b, &bap[LFE], 0, 7, &mut self.aht[LFE], self.odchylka_vq4_rozhodcu)?;
                    f.lfeahtinu = -1;
                    self.statistika.aht += 1;
                }
                _ => {}
            }
        }
        // koeficienty: mantisa (AHT po inverznej DCT) · 2^−exp, väzba, dither
        let mut koef = self.pamat_koef.pop().unwrap_or_default();
        koef.clear();
        koef.resize(h.kanalov(), [0f32; 256]);
        for ch in 0..nfchans {
            let end = if s.chincpl[ch] { cpl_zac } else { s.endmant[ch] };
            for k in 0..end {
                let m = if f.chahtinu[ch] != 0 {
                    let x = self.aht[ch][k];
                    if let Some(z) = self.znacka_aht(&x, ch) {
                        koef[ch][k] = z;
                        continue;
                    }
                    self.mantisa_aht(&x, blk, s.dithflag[ch])
                } else {
                    self.hodnota(mantisy[ch][k], s.dithflag[ch])
                };
                koef[ch][k] = m * mocnina2(-(s.exp[ch][k] as i32));
            }
            if s.cplinu && s.chincpl[ch] {
                for k in cpl_zac..cpl_kon {
                    let sb = (k - 37) / 12;
                    let m = if f.cplahtinu != 0 {
                        let x = self.aht[VAZBOVY][k];
                        if let Some(z) = self.znacka_aht(&x, ch) {
                            koef[ch][k] = z;
                            continue;
                        }
                        // §7.3.4: dither až po vybratí kanála z väzby (nekorelovaný medzi kanálmi)
                        self.mantisa_aht(&x, blk, s.dithflag[ch])
                    } else {
                        self.hodnota(mantisy[VAZBOVY][k], s.dithflag[ch])
                    };
                    let mut v = m * mocnina2(-(s.exp[VAZBOVY][k] as i32)) * s.cplco[ch][sb] * 8.0;
                    if ch == 1 && acmod == 2 && s.phsflg[sb] {
                        v = -v;
                    }
                    koef[ch][k] = v;
                }
            }
        }
        if h.lfeon {
            for k in 0..7 {
                let m = if f.lfeahtinu != 0 {
                    let x = self.aht[LFE][k];
                    if let Some(z) = self.znacka_aht(&x, nfchans) {
                        koef[nfchans][k] = z;
                        continue;
                    }
                    // LFE bez ditheru: dithflag majú len kanály plnej šírky (ako cesta AC-3)
                    self.mantisa_aht(&x, blk, false)
                } else {
                    self.hodnota(mantisy[LFE][k], false)
                };
                koef[nfchans][k] = m * mocnina2(-(s.exp[LFE][k] as i32));
            }
        }
        // rematrix (§7.5.4, pásma §3.3.2) – pod väzbou, resp. po užšiu šírku kanálov (pri SPX = začiatok SPX)
        if acmod == 2 {
            let hranice = [13usize, 25, 37, 61, 253];
            let horna = if s.cplinu { cpl_zac } else { s.endmant[0].min(s.endmant[1]) };
            for r in 0..f.nrematbd {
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
        // SPX (§3.6.4)
        if f.spxinu {
            for ch in 0..nfchans {
                if f.chinspx[ch] {
                    self.spx_kanal(f, ch, &mut koef[ch]);
                }
            }
        }
        if let Some(z) = self.zaznam.as_mut() {
            z.push(format!(
                "eac3 blksw={:?} dynrng={:?} cplinu={} cplbegf={} cplendf={} remat={:?} strategia={:?} delta={} \
                 spx={} aht={:?}",
                &s.blksw[..nfchans],
                s.dynrng,
                s.cplinu,
                s.cplbegf,
                s.cplendf,
                s.rematflg,
                s.strategia,
                s.delta.iter().filter(|d| d.is_some()).count(),
                f.spxinu,
                ahtinu
            ));
        }
        self.dynrng_ramca[blk.min(5)] = s.dynrng;
        self.dynrng_kanalov(s, h, &mut koef, blk);
        Ok(koef)
    }

    /// Mantisa C(k, m) koša AHT v bloku `blk` (§3.4.5): inverzná DCT z X(k, j); kôš bez bitov (hebap 0 – NaN z
    /// [`citaj_aht`]) dostane podľa §7.3.4 dither pri dithflag = 1, inak nulu (H234).
    fn mantisa_aht(&mut self, x: &[f32; 6], blk: usize, dithflag: bool) -> f32 {
        if x[0].is_nan() { self.hodnota(f32::NAN, dithflag) } else { idct6(&self.idct6, x, blk) }
    }

    /// H234, len rozbor rozhodcu ([`DekoderAc3::oznac_aht_bez_bitov`]): hotový koeficient koša AHT bez bitov –
    /// značka 1 + 0,25 · kanál (iná pre každý kanál, aby sa pri rematrixe ani zmiešaní nezrušila).
    fn znacka_aht(&self, x: &[f32; 6], ch: usize) -> Option<f32> {
        (self.oznac_aht_bez_bitov && x[0].is_nan()).then_some(1.0 + 0.25 * ch as f32)
    }

    /// Syntéza vysokých koeficientov SPX jedného kanála (§3.6.4): preklad (§3.6.4.1), efektívna hodnota pásiem
    /// (§3.6.4.2.2), zárez na hraniciach (§3.6.4.2.3), miešanie so šumom (§3.6.4.2.4), škálovanie (§3.6.4.3).
    fn spx_kanal(&mut self, f: &RamecEac3, ch: usize, tc: &mut [f32; 256]) {
        let copystart = spx_kos(f.spxstrtf);
        let copyend = spx_kos(f.spx_zac);
        let n = f.nspxbnds;
        let mut copy = copystart;
        let mut vloz = copyend;
        let mut zalomenie = [false; 17];
        for bnd in 0..n {
            let velkost = f.spxbndsz[bnd];
            if copy + velkost > copyend {
                copy = copystart;
                zalomenie[bnd] = true;
            }
            for _ in 0..velkost {
                if copy == copyend {
                    copy = copystart;
                }
                tc[vloz] = tc[copy];
                vloz += 1;
                copy += 1;
            }
        }
        let mut rms = [0f32; 17];
        let mut k = copyend;
        for bnd in 0..n {
            let velkost = f.spxbndsz[bnd];
            let mut sucet = 0f32;
            for _ in 0..velkost {
                sucet += tc[k] * tc[k];
                k += 1;
            }
            rms[bnd] = (sucet / velkost as f32).sqrt();
        }
        if f.chinspxatten[ch] {
            let utlm = UTLM_SPX[f.spxattencod[ch] as usize & 31];
            let zarez = |tc: &mut [f32; 256], od: usize| {
                for (i, &u) in [utlm[0], utlm[1], utlm[2], utlm[1], utlm[0]].iter().enumerate() {
                    tc[od + i] *= u;
                }
            };
            zarez(tc, copyend - 2);
            let mut hranica = copyend + f.spxbndsz[0];
            for bnd in 1..n {
                if zalomenie[bnd] {
                    zarez(tc, hranica - 2);
                }
                hranica += f.spxbndsz[bnd];
            }
        }
        let mut k = copyend;
        for bnd in 0..n {
            let nscale = rms[bnd] * f.nblend[ch][bnd];
            let sscale = f.sblend[ch][bnd];
            let co = f.spxco[ch][bnd] * 32.0;
            for _ in 0..f.spxbndsz[bnd] {
                let sum = self.sum_spx();
                tc[k] = (tc[k] * sscale + sum * nscale) * co;
                k += 1;
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// **H332:** úrovne miešania z BSI E-AC-3 (tabuľka E1.2): bez `mixmdate` stredné hodnoty −4,5 dB a −6 dB,
    /// s ním `lorocmixlev` a `lorosurmixlev` (nie Lt/Rt), `dialnorm` a `compr`; čítanie pokračuje na správnom mieste
    /// (za `lfemixlevcod`).
    #[test]
    fn h332_urovne_miesania_z_bsi_eac3() {
        // (mixmdate, lorocmixlev, lorosurmixlev, compr)
        let bsi_ramca = |miesanie: Option<(u32, u32)>, compr: Option<u32>| {
            let mut d = vec![0u8; 64];
            let mut p = 0usize;
            let mut w = |v: u32, n: u32| {
                for i in (0..n).rev() {
                    if (v >> i) & 1 == 1 {
                        d[p / 8] |= 1 << (7 - p % 8);
                    }
                    p += 1;
                }
            };
            w(0x0B77, 16);
            w(0, 2); // strmtyp nezávislý
            w(0, 3); // substreamid
            w(31, 11); // frmsiz – 64 bajtov
            w(0, 2); // fscod 48 kHz
            w(3, 2); // numblkscod 6 blokov
            w(7, 3); // acmod 3/2
            w(1, 1); // lfeon
            w(16, 5); // bsid
            w(24, 5); // dialnorm
            w(compr.is_some() as u32, 1);
            if let Some(c) = compr {
                w(c, 8);
            }
            w(miesanie.is_some() as u32, 1);
            if let Some((stred, zadne)) = miesanie {
                w(1, 2); // dmixmod
                w(0, 3); // ltrtcmixlev (nesmie sa použiť)
                w(stred, 3);
                w(7, 3); // ltrtsurmixlev (nesmie sa použiť)
                w(zadne, 3);
                w(1, 1); // lfemixlevcode
                w(10, 5); // lfemixlevcod
                w(0, 1 + 1 + 2 + 1); // pgmscle, extpgmscle, mixdef, frmmixcfginfoe
            }
            w(1, 1); // infomdate
            w(0, 3 + 1 + 1 + 2 + 1); // bsmod, copyrightb, origbs, dsurexmod, audprodie
            w(0, 1); // sourcefscod (fscod < 3)
            w(1, 1); // addbsie – značka konca: addbsil = 2
            w(2, 6);
            let koniec = p + 24;
            (d, koniec)
        };
        for (miesanie, compr, stred, zadne) in [
            (None, None, UROVEN_4_5, UROVEN_6),
            (None, Some(0x9C), UROVEN_4_5, UROVEN_6),
            (Some((4, 4)), None, UROVEN_3, UROVEN_3),
            (Some((2, 6)), Some(1), 1.0, UROVEN_6),
            (Some((6, 7)), None, UROVEN_6, 0.0),
            (Some((0, 1)), None, std::f32::consts::SQRT_2, 0.840_896_4),
        ] {
            let (d, koniec) = bsi_ramca(miesanie, compr);
            let e = HlavickaEac3::z_bajtov(&d).expect("hlavička");
            let mut b = Bity { data: &d, poloha: 16 };
            let mut u = UrovneMiesania::AC3;
            assert_eq!(bsi(&mut b, &e, &mut u).expect("bsi"), None);
            assert_eq!((u.stred, u.zadne, u.dialnorm, u.compr), (stred, zadne, 24, compr.map(|c| c as u8)));
            assert_eq!(b.poloha, koniec, "{miesanie:?}: BSI sa prečítalo celé");
        }
    }

    /// Tabuľky E4.1–E4.7: počty vektorov 2^bity a kontrolné súčty z generátora (poradie aj hodnoty).
    #[test]
    fn eac3_vq_kontrolne_sucty() {
        for k in 1..8 {
            let t = VQ[k];
            assert_eq!(t.len(), 1 << BITY_VQ[k], "VQ{k}");
            let mut s = 0u32;
            for (i, r) in t.iter().enumerate() {
                for (j, &v) in r.iter().enumerate() {
                    s = s.wrapping_add(((i * 6 + j + 1) as u32).wrapping_mul(v as i32 as u32));
                }
            }
            assert_eq!(s, SUCTY_VQ[k - 1], "kontrolný súčet VQ{k}");
        }
        // tabuľka E3.1: hebaptab neklesá a končí 19; E3.2: bity
        assert!(HEBAPTAB.windows(2).all(|w| w[0] <= w[1]) && HEBAPTAB[63] == 19);
        assert_eq!(BITY_HEBAP[8..], [3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 16]);
    }

    /// Inverzná DCT-II (§3.4.5) proti priamemu vzorcu v f64 a proti doprednej DCT-II (ortogonalita: z dopredného
    /// `X_j = c_j · Σ_m C(m) cos(j(2m+1)π/12)` s c₀ = 1/6, c_j = 1/(3√2) sa vráti pôvodné C).
    #[test]
    fn eac3_idct6_proti_vzorcu() {
        let t = tabulka_idct6();
        let mut x = 0x1234_5678u32;
        for _ in 0..200 {
            let mut c = [0f64; 6];
            for v in c.iter_mut() {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                *v = (x >> 8) as f64 / 16_777_216.0 * 2.0 - 1.0;
            }
            let mut xx = [0f64; 6];
            for (j, v) in xx.iter_mut().enumerate() {
                let s: f64 = (0..6)
                    .map(|m| c[m] * ((j * (2 * m + 1)) as f64 * std::f64::consts::PI / 12.0).cos())
                    .sum();
                *v = if j == 0 { s / 6.0 } else { s / (3.0 * std::f64::consts::SQRT_2) };
            }
            let x32 = xx.map(|v| v as f32);
            for m in 0..6 {
                // priamy vzorec normy v f64
                let priamy: f64 = (0..6)
                    .map(|j| {
                        let r = if j == 0 { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
                        std::f64::consts::SQRT_2
                            * r
                            * xx[j]
                            * ((j * (2 * m + 1)) as f64 * std::f64::consts::PI / 12.0).cos()
                    })
                    .sum();
                let nas = idct6(&t, &x32, m) as f64;
                assert!((nas - priamy).abs() < 1e-5, "m={m}: {nas} ≠ {priamy}");
                assert!((nas - c[m]).abs() < 1e-5, "inverzia m={m}: {nas} ≠ {}", c[m]);
            }
        }
    }

    /// GAQ (tabuľky E3.5, E3.6): hebap 8 (m = 3) – zisk 1: symetrických 7 úrovní ±6/7, ±4/7, ±2/7, 0; zisk 2: malé
    /// 0, ±1/4, značka 10 + veľké ±1/2, ±5/6; zisk 4: malá 0, značka 1 + veľké s krokom 3/14.
    #[test]
    fn eac3_gaq_urovne() {
        let mantisa = |bity: &[u8], hebap: usize, zisk: u8| {
            let mut d = [0u8; 4];
            for (i, &x) in bity.iter().enumerate() {
                d[i / 8] |= x << (7 - i % 8);
            }
            let mut b = Bity { data: &d, poloha: 0 };
            (mantisa_gaq(&mut b, hebap, zisk), b.poloha)
        };
        let blizko = |a: f32, b: f32| (a - b).abs() < 2e-4;
        let (v, n) = mantisa(&[0, 1, 1], 8, 1);
        assert!(blizko(v, 6.0 / 7.0) && n == 3, "{v}");
        let (v, _) = mantisa(&[1, 0, 1], 8, 1);
        assert!(blizko(v, -6.0 / 7.0), "{v}");
        let (v, n) = mantisa(&[0, 1], 8, 2);
        assert!(blizko(v, 0.25) && n == 2, "{v}");
        let (v, n) = mantisa(&[1, 0, 0, 0], 8, 2);
        assert!(blizko(v, 0.5) && n == 4, "{v}");
        let (v, _) = mantisa(&[1, 0, 1, 0], 8, 2);
        assert!(blizko(v, -0.8333), "{v}");
        let (v, n) = mantisa(&[0], 8, 4);
        assert!(v == 0.0 && n == 1);
        let (v, n) = mantisa(&[1, 0, 1, 1], 8, 4);
        assert!(blizko(v, 0.25 + 3.0 * 3.0 / 14.0) && n == 4, "{v}");
        let (v, _) = mantisa(&[1, 1, 1, 1], 8, 4);
        assert!(blizko(v, -0.25), "{v}");
    }

    /// AHT (§3.4.2–3.4.4) celou cestou citaj_aht: gaqmod 3 so ziskami v trojici (grpgain 5 = 1, 2, 4), VQ hebap 1,
    /// GAQ hebap 8 so ziskom 1, 2 (malé a značka + veľká) a 4, hebap 18 bez zisku (≥ endbap) a hebap 0.
    #[test]
    fn eac3_aht_cela_cesta() {
        let mut bity: Vec<(u32, u32)> = vec![(3, 2), (5, 5), (2, 2)]; // gaqmod, grpgain, index VQ1
        bity.extend([(0b011, 3); 6]); // kôš 1: zisk 1, m = 3 → 6/7
        bity.extend([(0b01, 2); 5]); // kôš 2: zisk 2 – malé 0,25 …
        bity.extend([(0b10, 2), (0b00, 2)]); // … značka a veľká 0 → 0,5
        bity.extend([(0, 1); 5]); // kôš 3: zisk 4 – malé 0 …
        bity.extend([(1, 1), (0b011, 3)]); // … značka a veľká 0,75 → 0,75·(1 − 1/7) + 1/4
        bity.extend([(0x1000, 14); 6]); // kôš 4: hebap 18, m = 14 → 0,5 · (1 + 2/32768)
        let mut d = Vec::new();
        let mut n = 0usize;
        for &(v, k) in &bity {
            for i in (0..k).rev() {
                if n.is_multiple_of(8) {
                    d.push(0u8);
                }
                if (v >> i) & 1 != 0 {
                    *d.last_mut().expect("bajt") |= 0x80 >> (n & 7);
                }
                n += 1;
            }
        }
        d.extend([0u8; 8]);
        let mut hebap = [0u8; 256];
        hebap[..6].copy_from_slice(&[1, 8, 8, 8, 18, 0]);
        let mut von = [[9f32; 6]; 256];
        let mut b = Bity { data: &d, poloha: 0 };
        citaj_aht(&mut b, &hebap, 0, 6, &mut von, false).expect("AHT");
        assert_eq!(b.poloha, n, "spotrebované bity");
        assert_eq!(von[0], VQ1[2].map(|x| x as f32 / 32768.0));
        let blizko = |a: f32, b: f32| (a - b).abs() < 2e-4;
        assert!(von[1].iter().all(|&v| blizko(v, 6.0 / 7.0)), "{:?}", von[1]);
        assert!(von[2][..5].iter().all(|&v| v == 0.25) && von[2][5] == 0.5, "{:?}", von[2]);
        assert!(
            von[3][..5].iter().all(|&v| v == 0.0) && blizko(von[3][5], 0.75 * 6.0 / 7.0 + 0.25),
            "{:?}",
            von[3]
        );
        assert!(von[4].iter().all(|&v| v == 0.5 + 0.5 * 2.0 / 32768.0), "{:?}", von[4]);
        assert!(von[5].iter().all(|v| v.is_nan()), "hebap 0 – bez bitov (NaN): {:?}", von[5]);
    }

    /// H234: tabuľka E4.4 (hebap 4) – riadky 0, 1, 30 a 31 presne podľa PDF A/52:2018 (strana 218): 32 riadkov,
    /// riadok 0 nie je nulový. Odchýlka rozhodcu (`vq4_rozhodcu`): index i → riadok i + 1, index 31 → nuly.
    #[test]
    fn h234_vq4_podla_normy_a_odchylka_rozhodcu() {
        let r = |v: [u16; 6]| v.map(|x| x as i16);
        assert_eq!(VQ4.len(), 32);
        assert_eq!(VQ4[0], r([0x5903, 0x15c0, 0xe9e6, 0xff64, 0xfe06, 0xffdf]));
        assert_eq!(VQ4[1], r([0x19ec, 0xee0f, 0x375d, 0xbc6f, 0xbf75, 0x0360]));
        assert_eq!(VQ4[30], r([0xffad, 0x0116, 0x0143, 0x0037, 0xff66, 0x00e8]));
        assert_eq!(VQ4[31], r([0x1e6c, 0x05b6, 0x47db, 0x3bc0, 0xc26d, 0xfb95]));
        // tok: gaqmod 0, potom indexy VQ4 (5 bitov) 0 a 31 v dvoch košoch s hebap 4
        let d = [0b0000_0001, 0b1111_0000, 0, 0, 0, 0, 0, 0];
        let mut hebap = [0u8; 256];
        hebap[..2].copy_from_slice(&[4, 4]);
        for (rozhodca, ocakavane) in [(false, [VQ4[0], VQ4[31]]), (true, [VQ4[1], [0; 6]])] {
            let mut von = [[9f32; 6]; 256];
            let mut b = Bity { data: &d, poloha: 0 };
            citaj_aht(&mut b, &hebap, 0, 2, &mut von, rozhodca).expect("AHT");
            assert_eq!(b.poloha, 2 + 5 + 5);
            for k in 0..2 {
                assert_eq!(von[k], ocakavane[k].map(|x| x as f32 / 32768.0), "rozhodca={rozhodca} kôš {k}");
            }
        }
    }

    /// H234: mantisa koša AHT – z X(k, j) inverzná DCT; kôš bez bitov (NaN) podľa §7.3.4: dithflag = 1 → dither
    /// (nenulový, |v| ≤ 0,707, rôzny v blokoch), dithflag = 0 alebo `bez_ditheru` → nula; značka len pri rozbore.
    #[test]
    fn h234_aht_kos_bez_bitov_dither_podla_dithflag() {
        let mut d = DekoderAc3::novy();
        let x = [0.5f32, 0.25, -0.125, 0.0, 0.0625, 0.0];
        for blk in 0..6 {
            assert_eq!(d.mantisa_aht(&x, blk, true), idct6(&d.idct6, &x, blk));
        }
        let nic = [f32::NAN; 6];
        let v: Vec<f32> = (0..6).map(|blk| d.mantisa_aht(&nic, blk, true)).collect();
        assert!(v.iter().all(|m| m.abs() <= 0.707 && *m != 0.0), "{v:?}");
        assert!(v.windows(2).any(|w| w[0] != w[1]), "dither v blokoch rovnaký: {v:?}");
        assert!((0..6).all(|blk| d.mantisa_aht(&nic, blk, false) == 0.0));
        d.bez_ditheru = true;
        assert!((0..6).all(|blk| d.mantisa_aht(&nic, blk, true) == 0.0));
        assert_eq!(d.znacka_aht(&nic, 1), None);
        d.oznac_aht_bez_bitov = true;
        assert_eq!(d.znacka_aht(&nic, 1), Some(1.25));
        assert_eq!(d.znacka_aht(&x, 1), None);
    }

    /// Umiestnenia kanálov závislého podtoku: príklady z §2.3.1.8 (chanmap bity 0, 3, 4 pri acmod 3 → L, Ls, Rs;
    /// bity 3, 4, 6 pri acmod 6 → Ls, Rs, Lrs, Rrs) a bez chanmap podľa acmod.
    #[test]
    fn eac3_chanmap() {
        type R = RozlozenieKanalov;
        let mapa = |bity: &[u32]| bity.iter().fold(0u16, |m, &b| m | (0x8000 >> b));
        assert_eq!(
            umiestnenia_kanalov(3, false, Some(mapa(&[0, 3, 4]))),
            vec![R::PREDNY_LAVY, R::BOCNY_LAVY, R::BOCNY_PRAVY]
        );
        assert_eq!(
            umiestnenia_kanalov(6, false, Some(mapa(&[3, 4, 6]))),
            vec![R::BOCNY_LAVY, R::BOCNY_PRAVY, R::ZADNY_LAVY, R::ZADNY_PRAVY]
        );
        assert_eq!(umiestnenia_kanalov(1, true, None), vec![R::PREDNY_STRED, R::BASY]);
    }

    /// SPX (§3.6): pásma z predvolenej štruktúry, preklad so zalomením, energia pásma po škálovaní = (spxco·32)²
    /// · energia prekladu (sblend² + nblend² = 1, šum s jednotkovým rozptylom) a zárez útlmom z tabuľky E3.14.
    #[test]
    fn eac3_spx_pasma_a_pomery() {
        let mut d = DekoderAc3::novy();
        let e = HlavickaEac3::z_bajtov(&[0x0B, 0x77, 0x01, 0x7F, 0x34, 0x80]).expect("hlavička");
        let mut b = Bity { data: &[0u8; 64], poloha: 0 };
        let mut f = audfrm(&mut b, &e, None).expect("audfrm");
        f.spxinu = true;
        f.spxstrtf = 0; // kopíruje od 25
        f.spx_zac = 2; // vkladá od 49
        f.spx_kon = 17; // po 229
        // pásma podľa tabuľky E2.11 od podpásma 2: 2, 3, 4, 5, 6 samostatne, potom 7+8, 9+10, 11+12, 13+14, 15+16
        f.nspxbnds = 1;
        f.spxbndsz = [0; 17];
        f.spxbndsz[0] = 12;
        for bnd in 3..17 {
            if PREDVOLENE_PASMA_SPX[bnd] {
                f.spxbndsz[f.nspxbnds - 1] += 12;
            } else {
                f.spxbndsz[f.nspxbnds] = 12;
                f.nspxbnds += 1;
            }
        }
        assert_eq!(&f.spxbndsz[..f.nspxbnds], &[12, 12, 12, 12, 12, 24, 24, 24, 24, 24]);
        assert_eq!(f.spxbndsz.iter().sum::<usize>(), spx_kos(17) - spx_kos(2));
        f.spxco[0] = [1.0 / 32.0; 17];
        f.nblend[0] = [0.6; 17];
        f.sblend[0] = [0.8; 17];
        let mut tc = [0f32; 256];
        for (k, v) in tc.iter_mut().enumerate().take(49).skip(25) {
            *v = ((k * 7919) % 13) as f32 / 13.0 - 0.5;
        }
        let povodne = tc;
        d.spx_kanal(&f, 0, &mut tc);
        assert_eq!(tc[..49], povodne[..49]);
        assert!(tc[229..].iter().all(|&v| v == 0.0));
        // energia: Σ pásma ≈ (0,8² + 0,6²) · Σ preklad (štatisticky – šum v priemere cez všetky pásma)
        let e_prekladu: f32 = (49..229).map(|k| povodne[25 + (k - 49) % 24].powi(2)).sum();
        let e_vysledku: f32 = tc[49..229].iter().map(|v| v * v).sum();
        let pomer = e_vysledku / e_prekladu;
        assert!((0.75..1.25).contains(&pomer), "pomer energie {pomer}");
        // zárez na hranici: 47, 48 (pod SPX) utlmené činiteľmi z tabuľky E3.14
        f.chinspxatten[0] = true;
        f.spxattencod[0] = 14; // 0,5 / 0,25 / 0,125
        f.nblend[0] = [0.0; 17];
        f.sblend[0] = [1.0; 17];
        let mut tc2 = povodne;
        d.spx_kanal(&f, 0, &mut tc2);
        assert_eq!(tc2[47], povodne[47] * 0.5);
        assert_eq!(tc2[48], povodne[48] * 0.25);
        // prvý vložený kôš 49 = kópia 25 · 0,125 (stred zárezu) · škálovanie 1
        assert_eq!(tc2[49], povodne[25] * 0.125);
        assert_eq!(tc2[50], povodne[26] * 0.25);
        assert_eq!(tc2[51], povodne[27] * 0.5);
        assert_eq!(tc2[52], povodne[28]);
    }
}

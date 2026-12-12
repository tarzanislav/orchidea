//! **E-AC-3 (H228)** – fuzzer a skúšky celých rámcov (R211, ATSC A/52:2018 príloha E): generátor syntakticky
//! platných rámcov s nástrojmi, ktoré kodér FFmpeg nevytvára (SPX, AHT, 1–3 bloky, polovičné vzorkovania, závislé
//! podtoky s chanmap, stratégie exponentov rámca, TPNP, útlm SPX). Náhodné aj pozmenené rámce nesmú spôsobiť pád
//! ani nekonečné hodnoty; „tiché“ rámce (všetky SNR posuny 0 – bap 0, bez bitov mantís) musia byť celé platné.
//! Pamäť rozdelenia bitov (H128) dáva bit po bite to isté ako výpočet v každom bloku.
//! Semienko je pevné; dlhý beh cez ORCHIDEA_FUZZER a ORCHIDEA_FUZZER_SEMIENKO (ako `fuzzer.rs`).
// generátor píše polia v poradí syntaxe normy (indexy kanálov a blokov ako v tabuľkách E1.3, E1.4)
#![allow(clippy::needless_range_loop)]

use orchidea_jadro::nahoda::Nahoda;
use orchidea_media::Paket;
use orchidea_media::ac3::dekoder::Ac3Dekoder;
use orchidea_media::ac3::{DekoderAc3, Hlavicka, crc16};
use orchidea_media::stopa::ParametreZvuku;
use orchidea_media::zvuk::{BlokZvuku, DekoderZvuku, RozlozenieKanalov, VzorkyZvuku};

fn pocet_pokusov() -> usize {
    let zaklad = if cfg!(debug_assertions) { 1_500 } else { 10_000 };
    std::env::var("ORCHIDEA_FUZZER").ok().and_then(|v| v.parse().ok()).unwrap_or(zaklad)
}

fn nahoda(semienko: u64) -> Nahoda {
    let extra: u64 = std::env::var("ORCHIDEA_FUZZER_SEMIENKO").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    Nahoda::zo_semienka(semienko ^ extra.wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

fn zmutuj(zaklad: &[u8], n: &mut Nahoda) -> Vec<u8> {
    let mut d = zaklad.to_vec();
    for _ in 0..1 + n.mensie_ako(4) {
        if d.len() < 7 {
            break;
        }
        // hlavičku (prvých 6 bajtov) nechá, aby sa skúšal rozbor tela
        let i = 6 + n.mensie_ako(d.len() as u64 - 6) as usize;
        match n.mensie_ako(6) {
            0..=2 => d[i] = n.dalsie() as u8,
            3 => d[i] ^= 1 << n.mensie_ako(8),
            4 => d.insert(i, n.dalsie() as u8),
            _ => d.truncate(i),
        }
    }
    d
}

struct ZapisBitov {
    d: Vec<u8>,
    bitov: usize,
}

impl ZapisBitov {
    fn zapis(&mut self, hodnota: u32, n: u32) {
        for i in (0..n).rev() {
            if self.bitov.is_multiple_of(8) {
                self.d.push(0);
            }
            if (hodnota >> i) & 1 != 0 {
                *self.d.last_mut().expect("bajt") |= 0x80 >> (self.bitov & 7);
            }
            self.bitov += 1;
        }
    }
}

/// Voľby generátora.
#[derive(Clone, Copy)]
struct Volby {
    ticho: bool,
    strmtyp: u32,
    acmod: Option<u32>,
    lfeon: Option<u32>,
    blokov6: bool,
    /// Závislý podtok: pevná chanmap (tabuľka E2.5); `None` = náhodne s ňou alebo bez nej.
    chanmap: Option<u16>,
}

/// Syntakticky platný rámec E-AC-3 (tabuľky E1.1–E1.6) s náhodnými nástrojmi. Pri `ticho` sú SNR posuny nulové
/// (bap 0 – mantisy bez bitov, AHT len gaqmod) a celý rámec je platný; inak je platný začiatok a ďalej náhodné bity.
fn ramec_eac3(n: &mut Nahoda, v: Volby) -> Vec<u8> {
    let mut b = |m: u64| n.mensie_ako(m) as u32;
    let mut w = ZapisBitov { d: Vec::new(), bitov: 0 };
    let polovicne = !v.blokov6 && b(6) == 0;
    let fscod = if polovicne { 3 } else { b(3) };
    let numblkscod = if fscod == 3 || v.blokov6 { 3 } else { b(4) };
    let blokov = [1usize, 2, 3, 6][numblkscod as usize];
    let acmod = v.acmod.unwrap_or_else(|| b(8));
    let lfeon = v.lfeon.unwrap_or_else(|| b(2));
    let nfchans = [2usize, 1, 2, 3, 3, 4, 4, 5][acmod as usize];
    w.zapis(0x0B77, 16);
    w.zapis(v.strmtyp, 2);
    w.zapis(0, 3); // substreamid
    w.zapis(0, 11); // frmsiz – doplní sa
    w.zapis(fscod, 2);
    if fscod == 3 {
        w.zapis(b(3), 2);
    } else {
        w.zapis(numblkscod, 2);
    }
    w.zapis(acmod, 3);
    w.zapis(lfeon, 1);
    w.zapis(16, 5);
    w.zapis(b(32), 5); // dialnorm
    w.zapis(0, 1); // compre
    if acmod == 0 {
        w.zapis(b(32), 5);
        w.zapis(0, 1);
    }
    if v.strmtyp == 1 {
        match v.chanmap {
            Some(m) => w.zapis(0x1_0000 | m as u32, 17),
            None => {
                let chanmape = b(2);
                w.zapis(chanmape, 1);
                if chanmape == 1 {
                    w.zapis(b(65536), 16);
                }
            }
        }
    }
    // mixmdate s mixdef 3 (mixdeflen) – pole sa má preskočiť celé
    let mixmdate = b(2);
    w.zapis(mixmdate, 1);
    if mixmdate == 1 {
        if acmod > 2 {
            w.zapis(b(4), 2);
        }
        if acmod & 1 != 0 && acmod > 2 {
            w.zapis(b(64), 6);
        }
        if acmod & 4 != 0 {
            w.zapis(b(64), 6);
        }
        if lfeon == 1 {
            w.zapis(0, 1);
        }
        if v.strmtyp == 0 {
            w.zapis(0, 1); // pgmscle
            if acmod == 0 {
                w.zapis(0, 1); // pgmscl2e
            }
            w.zapis(0, 1); // extpgmscle
            w.zapis(3, 2); // mixdef 3
            let mixdeflen = b(4);
            w.zapis(mixdeflen, 5);
            for _ in 0..8 * (mixdeflen + 2) {
                w.zapis(b(2), 1);
            }
            if acmod < 2 {
                w.zapis(0, 1);
                if acmod == 0 {
                    w.zapis(0, 1);
                }
            }
            w.zapis(0, 1); // frmmixcfginfoe
        }
    }
    let infomdate = b(2);
    w.zapis(infomdate, 1);
    if infomdate == 1 {
        w.zapis(b(32), 5);
        if acmod == 2 {
            w.zapis(b(16), 4);
        }
        if acmod >= 6 {
            w.zapis(b(4), 2);
        }
        w.zapis(0, 1);
        if acmod == 0 {
            w.zapis(0, 1);
        }
        if fscod < 3 {
            w.zapis(0, 1);
        }
    }
    if v.strmtyp == 0 && numblkscod != 3 {
        w.zapis(0, 1); // convsync
    }
    w.zapis(0, 1); // addbsie
    // audfrm
    let (expstre, ahte) = if numblkscod == 3 { (b(2), b(2)) } else { (1, 0) };
    if numblkscod == 3 {
        w.zapis(expstre, 1);
        w.zapis(ahte, 1);
    }
    let snroffststr = b(3);
    w.zapis(snroffststr, 2);
    let transproce = b(2);
    let blkswe = b(2);
    let dithflage = b(2);
    let bamode = b(2);
    let frmfgaincode = b(2);
    let dbaflde = b(2);
    let skipflde = b(2);
    let spxattene = b(2);
    for x in [transproce, blkswe, dithflage, bamode, frmfgaincode, dbaflde, skipflde, spxattene] {
        w.zapis(x, 1);
    }
    let mut cplstre = [false; 6];
    let mut cplinu = [false; 6];
    if acmod > 1 {
        cplstre[0] = true;
        cplinu[0] = b(2) == 1;
        w.zapis(cplinu[0] as u32, 1);
        for blk in 1..blokov {
            cplstre[blk] = b(3) == 0;
            w.zapis(cplstre[blk] as u32, 1);
            cplinu[blk] = if cplstre[blk] { b(2) == 1 } else { cplinu[blk - 1] };
            if cplstre[blk] {
                w.zapis(cplinu[blk] as u32, 1);
            }
        }
    }
    let mut cplexpstr = [0u32; 6];
    let mut chexpstr = [[0u32; 5]; 6];
    let mut lfeexpstr = [0u32; 6];
    if expstre == 1 {
        for blk in 0..blokov {
            if cplinu[blk] {
                let nova = blk == 0 || !cplinu[blk - 1];
                cplexpstr[blk] = if nova { 1 + b(3) } else { b(4) };
                w.zapis(cplexpstr[blk], 2);
            }
            for ch in 0..nfchans {
                chexpstr[blk][ch] = if blk == 0 { 1 + b(3) } else { b(4) };
                w.zapis(chexpstr[blk][ch], 2);
            }
        }
    } else {
        // tabuľka E2.10 (riadok 0: D15 R R R R R, riadok 31: D45 ×6, riadok 4: D25 R R D25 R R)
        const RIADKY: [(u32, [u32; 6]); 3] =
            [(0, [1, 0, 0, 0, 0, 0]), (31, [3, 3, 3, 3, 3, 3]), (4, [2, 0, 0, 2, 0, 0])];
        let ncplblks = cplinu.iter().filter(|&&c| c).count();
        if acmod > 1 && ncplblks > 0 {
            // väzba v rámci od bloku 0 – inak „opakovať“ bez predošlej väzby (dekodér odmietne – aj to sa skúša)
            let r = RIADKY[b(3) as usize];
            w.zapis(r.0, 5);
            cplexpstr = r.1;
        }
        for ch in 0..nfchans {
            let r = RIADKY[b(3) as usize];
            w.zapis(r.0, 5);
            for blk in 0..6 {
                chexpstr[blk][ch] = r.1[blk];
            }
        }
    }
    if lfeon == 1 {
        for blk in 0..blokov {
            lfeexpstr[blk] = if blk == 0 { 1 } else { b(2) };
            w.zapis(lfeexpstr[blk], 1);
        }
    }
    if v.strmtyp == 0 {
        if numblkscod != 3 {
            w.zapis(0, 1);
        } else {
            for _ in 0..nfchans {
                w.zapis(b(32), 5);
            }
        }
    }
    let mut chahtinu = [false; 5];
    let mut cplahtinu = false;
    let mut lfeahtinu = false;
    if ahte == 1 {
        let ncplblks = cplinu.iter().filter(|&&c| c).count();
        let ncplregs = (0..6).filter(|&blk| cplstre[blk] || cplexpstr[blk] != 0).count();
        if ncplblks == 6 && ncplregs == 1 {
            cplahtinu = b(2) == 1;
            w.zapis(cplahtinu as u32, 1);
        }
        for ch in 0..nfchans {
            if (0..6).filter(|&blk| chexpstr[blk][ch] != 0).count() == 1 {
                chahtinu[ch] = b(2) == 1;
                w.zapis(chahtinu[ch] as u32, 1);
            }
        }
        if lfeon == 1 && (0..6).filter(|&blk| lfeexpstr[blk] != 0).count() == 1 {
            lfeahtinu = b(2) == 1;
            w.zapis(lfeahtinu as u32, 1);
        }
    }
    let snr = |b: &mut dyn FnMut(u64) -> u32, w: &mut ZapisBitov, bity: u32| {
        w.zapis(if v.ticho { 0 } else { b(1 << bity) }, bity);
    };
    if snroffststr == 0 {
        snr(&mut b, &mut w, 6);
        snr(&mut b, &mut w, 4);
    }
    if transproce == 1 {
        for _ in 0..nfchans {
            let t = b(2);
            w.zapis(t, 1);
            if t == 1 {
                w.zapis(b(1 << 18), 18);
            }
        }
    }
    let mut chinspxatten = [false; 5];
    if spxattene == 1 {
        for ch in 0..nfchans {
            chinspxatten[ch] = b(2) == 1;
            w.zapis(chinspxatten[ch] as u32, 1);
            if chinspxatten[ch] {
                w.zapis(b(32), 5);
            }
        }
    }
    if numblkscod != 0 {
        w.zapis(0, 1); // blkstrtinfoe
    }
    // bloky
    let mut spxinu = false;
    let mut chinspx = [false; 5];
    let mut spxbegf = 0u32;
    let mut nspxbnds = 0usize;
    let mut firstspxcos = [true; 5];
    let mut firstcplcos = [true; 5];
    let mut firstcplleak = true;
    let mut chincpl = [false; 5];
    let (mut cplbegf, mut cplkoniec) = (0usize, 0usize);
    let mut endmant = [0usize; 5];
    for blk in 0..blokov {
        if !v.ticho && blk > 0 {
            break;
        }
        if blkswe == 1 {
            w.zapis(b(1 << nfchans), nfchans as u32);
        }
        if dithflage == 1 {
            w.zapis(b(1 << nfchans), nfchans as u32);
        }
        w.zapis(0, 1); // dynrnge
        if acmod == 0 {
            w.zapis(0, 1);
        }
        let spxstre = blk == 0 || b(2) == 1;
        if blk > 0 {
            w.zapis(spxstre as u32, 1);
        }
        if spxstre {
            spxinu = b(2) == 1;
            w.zapis(spxinu as u32, 1);
            if spxinu {
                if acmod == 1 {
                    chinspx = [true, false, false, false, false];
                } else {
                    for ch in 0..nfchans {
                        chinspx[ch] = b(2) == 1;
                        w.zapis(chinspx[ch] as u32, 1);
                    }
                }
                w.zapis(0, 2); // spxstrtf
                spxbegf = b(8);
                w.zapis(spxbegf, 3);
                w.zapis(7, 3); // spxendf – koniec 17
                w.zapis(0, 1); // spxbndstrce – predvolené pásma (tabuľka E2.11)
                let zac = if spxbegf < 6 { spxbegf + 2 } else { spxbegf * 2 - 3 } as usize;
                const PREDVOLENE: [bool; 17] = [
                    false, false, false, false, false, false, false, false, true, false, true, false, true,
                    false, true, false, true,
                ];
                nspxbnds = 1 + (zac + 1..17).filter(|&p| !PREDVOLENE[p]).count();
            } else {
                chinspx = [false; 5];
                firstspxcos = [true; 5];
            }
        }
        if spxinu {
            for ch in 0..nfchans {
                if chinspx[ch] {
                    if firstspxcos[ch] {
                        firstspxcos[ch] = false;
                    } else {
                        w.zapis(1, 1);
                    }
                    w.zapis(b(32), 5);
                    w.zapis(b(4), 2);
                    for _ in 0..nspxbnds {
                        w.zapis(b(64), 6);
                    }
                } else {
                    firstspxcos[ch] = true;
                }
            }
        }
        if cplstre[blk] {
            if cplinu[blk] {
                w.zapis(0, 1); // ecplinu
                if acmod == 2 {
                    chincpl = [true, true, false, false, false];
                } else {
                    for ch in 0..nfchans {
                        chincpl[ch] = true;
                        w.zapis(1, 1);
                    }
                }
                if acmod == 2 {
                    w.zapis(0, 1); // phsflginu
                }
                if spxinu {
                    let cplendf = if spxbegf < 6 { spxbegf as i32 - 2 } else { spxbegf as i32 * 2 - 7 };
                    cplkoniec = (cplendf + 3) as usize;
                    cplbegf = 0;
                    w.zapis(0, 4);
                } else {
                    cplbegf = b(8) as usize;
                    let cplendf = cplbegf.saturating_sub(2) + b(6) as usize;
                    cplkoniec = cplendf + 3;
                    w.zapis(cplbegf as u32, 4);
                    w.zapis(cplendf as u32, 4);
                }
                w.zapis(0, 1); // cplbndstrce – predvolené
            } else {
                chincpl = [false; 5];
                firstcplcos = [true; 5];
                firstcplleak = true;
            }
        }
        let cplstrt = 37 + 12 * cplbegf;
        let cplend = 37 + 12 * cplkoniec;
        if cplinu[blk] {
            // počet pásiem väzby z predvolenej štruktúry (tabuľka E2.12)
            const PREDVOLENE: [bool; 18] = [
                false, false, false, false, false, false, false, false, true, false, true, true, false, true,
                true, true, true, true,
            ];
            let npasiem = 1 + (cplbegf + 1..cplkoniec).filter(|&p| !PREDVOLENE[p]).count();
            let mut prve = [false; 5];
            for ch in 0..nfchans {
                if chincpl[ch] {
                    if firstcplcos[ch] {
                        firstcplcos[ch] = false;
                        prve[ch] = true;
                    } else {
                        w.zapis(0, 1); // cplcoe – opakovať
                    }
                    if prve[ch] {
                        w.zapis(b(4), 2);
                        for _ in 0..npasiem {
                            w.zapis(b(256), 8);
                        }
                    }
                }
            }
        }
        if acmod == 2 {
            if blk > 0 {
                w.zapis(0, 1); // rematstr – opakovať
            } else {
                // nrematbd (príloha E §3.3.2)
                let nrematbd = if cplinu[blk] {
                    if cplbegf == 0 {
                        2
                    } else if cplbegf < 3 {
                        3
                    } else {
                        4
                    }
                } else if spxinu && spxbegf < 2 {
                    3
                } else {
                    4
                };
                w.zapis(b(1 << nrematbd), nrematbd);
            }
        }
        for ch in 0..nfchans {
            if chexpstr[blk][ch] != 0 {
                endmant[ch] = if chincpl[ch] {
                    cplstrt
                } else if chinspx[ch] && spxinu {
                    let zac = if spxbegf < 6 { spxbegf + 2 } else { spxbegf * 2 - 3 } as usize;
                    25 + 12 * zac
                } else {
                    let chbwcod = b(61);
                    w.zapis(chbwcod, 6);
                    (chbwcod as usize + 12) * 3 + 37
                };
            }
        }
        // exponenty: absolútny 4 bity, skupiny 62 (M = 2, 2, 2 – bez zmeny), gainrng
        let skupina = |st: u32| [0usize, 3, 6, 12][st as usize];
        if cplinu[blk] && cplexpstr[blk] != 0 {
            w.zapis(b(13), 4); // cplabsexp · 2 ≤ 24
            for _ in 0..(cplend - cplstrt) / skupina(cplexpstr[blk]) {
                w.zapis(62, 7);
            }
        }
        for ch in 0..nfchans {
            if chexpstr[blk][ch] != 0 {
                w.zapis(b(16), 4);
                let ngrps = match chexpstr[blk][ch] {
                    1 => (endmant[ch] - 1) / 3,
                    2 => (endmant[ch] - 1 + 3) / 6,
                    _ => (endmant[ch] - 1 + 9) / 12,
                };
                for _ in 0..ngrps {
                    w.zapis(62, 7);
                }
                w.zapis(0, 2);
            }
        }
        if lfeon == 1 && lfeexpstr[blk] != 0 {
            w.zapis(b(16), 4);
            w.zapis(62, 7);
            w.zapis(62, 7);
        }
        if bamode == 1 {
            w.zapis(1, 1);
            w.zapis(b(2048), 11);
        }
        if snroffststr != 0 {
            if blk > 0 {
                w.zapis(0, 1);
            } else {
                snr(&mut b, &mut w, 6);
                let n4 = if snroffststr == 1 { 1 } else { cplinu[blk] as usize + nfchans + lfeon as usize };
                for _ in 0..n4 {
                    snr(&mut b, &mut w, 4);
                }
            }
        }
        if frmfgaincode == 1 {
            w.zapis(0, 1);
        }
        if v.strmtyp == 0 {
            w.zapis(0, 1);
        }
        if cplinu[blk] {
            if firstcplleak {
                firstcplleak = false;
                w.zapis(b(64), 6);
            } else {
                w.zapis(0, 1);
            }
        }
        if dbaflde == 1 {
            w.zapis(0, 1);
        }
        if skipflde == 1 {
            w.zapis(0, 1);
        }
        // mantisy: pri tichu bap 0 – AHT len gaqmod (0: bez ziskov); inak náhodné bity
        if v.ticho && blk == 0 {
            let mut vazba = false;
            for ch in 0..nfchans {
                if chahtinu[ch] {
                    w.zapis(b(4), 2);
                }
                if cplinu[blk] && chincpl[ch] && !vazba {
                    if cplahtinu {
                        w.zapis(b(4), 2);
                    }
                    vazba = true;
                }
            }
            if lfeon == 1 && lfeahtinu {
                w.zapis(b(4), 2);
            }
        }
    }
    let _ = chinspxatten;
    // náhodné bity mantís (netiché) a výplň, potom errorcheck
    let ciel_slov =
        if v.ticho { w.bitov.div_ceil(16) + 2 } else { w.bitov.div_ceil(16) + 2 + b(200) as usize };
    while w.bitov < ciel_slov * 16 - 17 {
        let x = if v.ticho { 0 } else { b(2) };
        w.zapis(x, 1);
    }
    w.zapis(0, 1); // encinfo
    w.zapis(0, 16); // crc2
    let mut d = w.d;
    let frmsiz = d.len() / 2 - 1;
    if frmsiz < 2048 {
        d[2] = (d[2] & 0xF8) | (frmsiz >> 8) as u8;
        d[3] = frmsiz as u8;
    }
    let l = d.len();
    let c = crc16(&d[2..l - 2]);
    d[l - 2..].copy_from_slice(&c.to_be_bytes());
    d
}

/// Náhodné a pozmenené rámce: žiadny pád, výstup konečný a správnej dĺžky; pamäť rozdelenia bitov bez vplyvu.
#[test]
fn eac3_ramce_fuzzer() {
    let mut n = nahoda(228);
    let mut dek = DekoderAc3::novy();
    dek.kontrola_crc = false;
    let mut bez_pamate = DekoderAc3::novy();
    bez_pamate.kontrola_crc = false;
    bez_pamate.pamat_rozdelenia = false;
    let (mut uspesnych, mut tichych) = (0, 0);
    for i in 0..pocet_pokusov() {
        let ticho = i % 2 == 0;
        let zaklad = ramec_eac3(
            &mut n,
            Volby {
                ticho,
                strmtyp: (i % 5 == 4) as u32,
                acmod: None,
                lfeon: None,
                blokov6: false,
                chanmap: None,
            },
        );
        let h = Hlavicka::z_bajtov(&zaklad).expect("hlavička E-AC-3");
        assert!(h.eac3.is_some());
        let d = if i % 4 < 2 { zaklad } else { zmutuj(&zaklad, &mut n) };
        let v = dek.dekoduj_ramec(&d);
        let bity = |v: &orchidea_jadro::Vysledok<Vec<Vec<f32>>>| {
            v.as_ref().ok().map(|k| k.iter().flatten().map(|x| x.to_bits()).collect::<Vec<u32>>())
        };
        // dither a šum SPX sú náhodné – druhý dekodér má rovnakú postupnosť, len ak dekódoval rovnaké rámce
        let w = bez_pamate.dekoduj_ramec(&d);
        assert_eq!(bity(&v), bity(&w), "pokus {i}: pamäť rozdelenia bitov");
        if let Ok(k) = v {
            assert!(k.iter().all(|kanal| kanal.len() == h.vzoriek() && kanal.iter().all(|v| v.is_finite())));
            uspesnych += 1;
            tichych += ticho as usize;
        }
        if i % 97 == 0 {
            dek.reset();
            bez_pamate.reset();
        }
    }
    let s = dek.statistika();
    // generátor musí naozaj vytvárať platné rámce so SPX a AHT (inak by fuzzer skúšal len odmietnutie)
    assert!(tichych * 6 > pocet_pokusov() / 4, "platných {uspesnych}, tichých {tichych}");
    assert!(s.spx > 0 && s.aht > 0 && s.eac3 > 0, "pokrytie: {s:?}");
}

/// Paket so závislým podtokom (7.1): výstup 8 kanálov s chanmap Lrs/Rrs, pri 5.1 a stereo len podtok 0 (§3.8.2);
/// pakety s viac rámcami po 1–3 blokoch; pozmenené pakety bez pádu.
#[test]
fn eac3_zavisle_podtoky_a_pakety() {
    let mut n = nahoda(229);
    let ticho = |n: &mut Nahoda, strmtyp, acmod, lfeon, blokov6| {
        loop {
            let r = ramec_eac3(
                n,
                Volby {
                    ticho: true,
                    strmtyp,
                    acmod: Some(acmod),
                    lfeon: Some(lfeon),
                    blokov6,
                    chanmap: None,
                },
            );
            // len platný rámec (dekodér ho prijme) so 48 kHz
            let h = Hlavicka::z_bajtov(&r).expect("hlavička");
            if h.frekvencia == 48_000 && h.blokov() == 6 && DekoderAc3::novy().dekoduj_ramec(&r).is_ok() {
                return r;
            }
        }
    };
    for pokus in 0..20 {
        let nezavisly = ticho(&mut n, 0, 7, 1, true);
        let mut zavisly = ticho(&mut n, 1, 2, 0, true);
        // chanmap: nastaví sa priamo v bitoch – generátor ho nemusel zapísať; preto sa skúša aj bez neho
        let p = Paket { data: [nezavisly.clone(), zavisly.clone()].concat(), ..Default::default() };
        for (kanalov, rozlozenie) in
            [(8u8, RozlozenieKanalov::S7_1), (6, RozlozenieKanalov::S5_1), (2, RozlozenieKanalov::STEREO)]
        {
            let mut d =
                Ac3Dekoder::novy(ParametreZvuku { frekvencia: 48_000, kanalov, rozlozenie, bitov: None })
                    .expect("dekodér");
            let mut blok = BlokZvuku::f32(48_000, rozlozenie);
            d.dekoduj(&p, &mut blok).unwrap_or_else(|e| panic!("pokus {pokus}, {kanalov} kanálov: {e}"));
            assert_eq!((blok.ramcov, blok.kanalov()), (1536, kanalov as usize));
            let VzorkyZvuku::F32(v) = &blok.vzorky else { panic!("f32") };
            assert!(v.iter().all(|x| x.is_finite()));
        }
        zavisly.truncate(zavisly.len() / 2);
        let mut d = Ac3Dekoder::novy(ParametreZvuku {
            frekvencia: 48_000,
            kanalov: 8,
            rozlozenie: RozlozenieKanalov::S7_1,
            bitov: None,
        })
        .expect("dekodér");
        let mut blok = BlokZvuku::f32(48_000, RozlozenieKanalov::S7_1);
        let zly = Paket { data: [nezavisly, zavisly].concat(), ..Default::default() };
        assert!(d.dekoduj(&zly, &mut blok).is_err(), "neúplný závislý rámec");
    }
    // pakety z rámcov s 1–3 blokmi (viac rámcov podtoku 0 za sebou) a pozmenené pakety
    let mut d = Ac3Dekoder::novy(ParametreZvuku {
        frekvencia: 48_000,
        kanalov: 2,
        rozlozenie: RozlozenieKanalov::STEREO,
        bitov: None,
    })
    .expect("dekodér");
    let mut blok = BlokZvuku::f32(48_000, RozlozenieKanalov::STEREO);
    let mut platnych = 0;
    for i in 0..400 {
        let r = ramec_eac3(
            &mut n,
            Volby { ticho: true, strmtyp: 0, acmod: Some(2), lfeon: Some(0), blokov6: false, chanmap: None },
        );
        let h = Hlavicka::z_bajtov(&r).expect("hlavička");
        if h.frekvencia != 48_000 {
            continue;
        }
        let kolko = 6 / h.blokov();
        let data: Vec<u8> = std::iter::repeat_n(r, kolko).flatten().collect();
        let data = if i % 3 == 2 { zmutuj(&data, &mut n) } else { data };
        let v = d.dekoduj(&Paket { data, ..Default::default() }, &mut blok);
        if i % 3 != 2 && std::env::var("H228_LADENIE").is_ok() {
            eprintln!("{i}: {} blokov {:?}", h.blokov(), v.as_ref().err());
        }
        if v.is_ok() {
            platnych += 1;
            assert_eq!(blok.ramcov % 256, 0);
            let VzorkyZvuku::F32(v) = &blok.vzorky else { panic!("f32") };
            assert!(v.iter().all(|x| x.is_finite()));
        }
    }
    assert!(platnych > 50, "platných paketov {platnych}");
}

/// Surový súbor E-AC-3 cez čítačku `ac3_subor` (paket = nezávislý rámec a jeho závislý podtok) a `Ac3Dekoder` –
/// ako v prehrávači: počet vzoriek = rámce · 1536, rozloženie stopy 5.1 (závislý podtok sa pri 5.1 nedekóduje).
#[test]
fn eac3_surovy_subor_a_dekoder() {
    use orchidea_media::ac3_subor::SuborAc3;
    use orchidea_media::{Kontajner, Limity, PametovyZdroj};
    let mut n = nahoda(230);
    let mut ramec = |strmtyp, acmod, lfeon| loop {
        let r = ramec_eac3(
            &mut n,
            Volby {
                ticho: true,
                strmtyp,
                acmod: Some(acmod),
                lfeon: Some(lfeon),
                blokov6: true,
                chanmap: None,
            },
        );
        let h = Hlavicka::z_bajtov(&r).expect("hlavička");
        if h.frekvencia == 48_000 && DekoderAc3::novy().dekoduj_ramec(&r).is_ok() {
            return r;
        }
    };
    let mut d = Vec::new();
    for _ in 0..12 {
        d.extend(ramec(0, 7, 1));
        d.extend(ramec(1, 2, 0));
    }
    let mut s = SuborAc3::otvor(PametovyZdroj::novy(d), Limity::default()).expect("súbor E-AC-3");
    let stopa = s.stopy()[0].clone();
    let p = stopa.zvuk.expect("zvuk");
    assert_eq!((p.kanalov, p.frekvencia), (6, 48_000));
    let mut dek = Ac3Dekoder::novy(p).expect("dekodér");
    let mut blok = BlokZvuku::f32(48_000, p.rozlozenie);
    let (mut paketov, mut vzoriek) = (0, 0);
    while let Some(paket) = s.dalsi_paket().expect("paket") {
        dek.dekoduj(&paket, &mut blok).expect("dekódovanie paketu");
        paketov += 1;
        vzoriek += blok.ramcov;
        assert_eq!(blok.kanalov(), 6);
    }
    assert_eq!((paketov, vzoriek), (12, 12 * 1536));
}

/// 7.1 (§3.8.2, tabuľka E2.5): závislý podtok s chanmap Lrs/Rrs (2/0) pridá zadné kanály – pri výstupe 7.1 majú
/// signál (dither tichých rámcov), bez závislého podtoku sú ticho; predné kanály podtoku 0 ostávajú.
#[test]
fn eac3_71_chanmap_zadne() {
    let mut n = nahoda(231);
    let mut ramec = |strmtyp, acmod, lfeon, chanmap| loop {
        let r = ramec_eac3(
            &mut n,
            Volby { ticho: true, strmtyp, acmod: Some(acmod), lfeon: Some(lfeon), blokov6: true, chanmap },
        );
        let h = Hlavicka::z_bajtov(&r).expect("hlavička");
        if h.frekvencia == 48_000 && DekoderAc3::novy().dekoduj_ramec(&r).is_ok() {
            return r;
        }
    };
    let zadne = 0x8000u16 >> 6; // bit 6 – Lrs/Rrs
    let nezavisly = ramec(0, 7, 1, None);
    let zavisly = ramec(1, 2, 0, Some(zadne));
    let energia = |data: &[u8]| {
        let mut d = Ac3Dekoder::novy(ParametreZvuku {
            frekvencia: 48_000,
            kanalov: 8,
            rozlozenie: RozlozenieKanalov::S7_1,
            bitov: None,
        })
        .expect("dekodér");
        let mut blok = BlokZvuku::f32(48_000, RozlozenieKanalov::S7_1);
        d.dekoduj(&Paket { data: data.to_vec(), ..Default::default() }, &mut blok).expect("paket");
        let VzorkyZvuku::F32(v) = &blok.vzorky else { panic!("f32") };
        (0..8).map(|c| v[c * 1536..(c + 1) * 1536].iter().map(|x| x * x).sum::<f32>()).collect::<Vec<f32>>()
    };
    // S7_1 v spoločnom poradí: FL FR FC LFE BL BR SL SR
    let s = energia(&[nezavisly.clone(), zavisly].concat());
    let bez = energia(&nezavisly);
    assert!(s[4] > 0.0 && s[5] > 0.0, "zadné so závislým podtokom: {s:?}");
    assert!(bez[4] == 0.0 && bez[5] == 0.0, "zadné bez závislého podtoku: {bez:?}");
    assert!(s[0] > 0.0 && s[6] > 0.0 && bez[6] > 0.0, "predné a bočné z podtoku 0: {s:?} {bez:?}");
}

/// **H229 – celá cesta prehrávača s dekodérom H228:** surový tok E-AC-3 5.1 so závislým podtokom (ako z `.ec3`,
/// MPEG-TS) → jadro prehrávania (`Prehravanie`, rovnaké ako v KLÍČi pre súbor, S3 aj IPTV) → náš dekodér AC-3
/// (`dekoder_zvuku`: `Kodek::Eac3` → `Ac3Dekoder`) → HDMI: stereo TV (zmiešanie pred IMDCT, H124 – len podtok 0),
/// TV s 6 kanálmi LPCM (5.1 bez zmiešania) a priechod IEC 61937 (192 kHz, procesor nedekóduje). Každá cesta
/// odovzdá všetkých 12 × 1536 rámcov bez chybného paketu.
#[test]
fn h229_eac3_cela_cesta_prehravaca() {
    use orchidea_media::ac3_subor::SuborAc3;
    use orchidea_media::hdmi::CestaZvuku;
    use orchidea_media::prehravanie::{Prehravanie, VolbyPrehravania};
    use orchidea_media::r5::{FormatVzoriekHdmi, SchopnostiHdmi};
    use orchidea_media::{Kodek, Kontajner, Limity, PametovyZdroj};
    assert!(orchidea_media::ac3::podporuje_eac3() && orchidea_media::zvuk::dekoduje_vlastny(&Kodek::Eac3));
    let mut n = nahoda(229);
    let mut ramec = |strmtyp, acmod, lfeon| loop {
        let r = ramec_eac3(
            &mut n,
            Volby {
                ticho: true,
                strmtyp,
                acmod: Some(acmod),
                lfeon: Some(lfeon),
                blokov6: true,
                chanmap: None,
            },
        );
        let h = Hlavicka::z_bajtov(&r).expect("hlavička");
        if h.frekvencia == 48_000 && DekoderAc3::novy().dekoduj_ramec(&r).is_ok() {
            return r;
        }
    };
    let mut d = Vec::new();
    for _ in 0..12 {
        d.extend(ramec(0, 7, 1));
        d.extend(ramec(1, 2, 0));
    }
    let tv = |kanalov: u8, priechod: bool| SchopnostiHdmi {
        formaty: vec![FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le],
        max_kanalov: kanalov,
        frekvencie: vec![32_000, 44_100, 48_000],
        max_bitov: 24,
        priechod_ac3: priechod,
        priechod_eac3: priechod,
        oneskorenie_tv_ns: None,
    };
    for (schopnosti, cesta, kanalov, dekoder) in [
        (tv(2, false), CestaZvuku::ZmiesanieNaStereo, 2, "vlastny"),
        (tv(6, false), CestaZvuku::Pcm, 6, "vlastny"),
        (tv(2, true), CestaZvuku::Priechod(orchidea_media::r5::DruhPriechodu::Eac3), 2, "priechod"),
    ] {
        let s = SuborAc3::otvor(PametovyZdroj::novy(d.clone()), Limity::default()).expect("súbor E-AC-3");
        assert_eq!(s.stopy()[0].kodek, Kodek::Eac3);
        let mut p =
            Prehravanie::otvor(Box::new(s), &schopnosti, &VolbyPrehravania::default()).expect("otvorenie");
        let z = p.info().zvuk.clone().unwrap_or_else(|| panic!("bez zvuku: {:?}", p.info().chyba_zvuku));
        assert_eq!((z.cesta, z.nastavenie.kanalov, z.dekoder()), (cesta, kanalov, dekoder));
        if cesta == CestaZvuku::ZmiesanieNaStereo {
            assert!(z.zmiesane_v_dekoderi, "stereo pred IMDCT (H124)");
        }
        let mut ramcov = 0usize;
        while let Some(b) = p.dalsi_zvuk().expect("zvuk") {
            ramcov += b.ramcov;
        }
        // priechod: dávky po 6144 rámcov pri 192 kHz = 1536 vzoriek pri 48 kHz
        let vzoriek = if dekoder == "priechod" { ramcov / 4 } else { ramcov };
        assert_eq!(vzoriek, 12 * 1536, "{cesta:?}");
        assert_eq!(p.stav(0).chybnych_paketov_zvuku, 0, "{cesta:?}");
    }
}

/// H232 (R211): paket z mnohých 8-bajtových rámcov (každý hlási 1536 vzoriek) sa odmietne skôr, ako si dekodér
/// vyhradí pamäť na výstup (predtým 8192 rámcov = 64 KB → ~390 MB).
#[test]
fn eac3_paket_z_mnohych_ramcov_odmietnuty() {
    // syncword, strmtyp 0, frmsiz 3 (8 B), 48 kHz, 6 blokov, acmod 7, LFE, bsid 16
    let data = [0x0B, 0x77, 0x00, 0x03, 0x3F, 0x80, 0x00, 0x00].repeat(8192);
    let rozlozenie = RozlozenieKanalov::S7_1;
    let p = ParametreZvuku { frekvencia: 48_000, kanalov: 8, rozlozenie, bitov: None };
    let mut d = Ac3Dekoder::novy(p).expect("dekodér");
    let mut blok = BlokZvuku::f32(48_000, rozlozenie);
    let v = d.dekoduj(&Paket { data, ..Default::default() }, &mut blok);
    assert!(matches!(v, Err(orchidea_jadro::Chyba::Limit(_))), "{v:?}");
}

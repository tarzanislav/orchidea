use super::*;

#[test]
fn crc_a_tabulky() {
    // mnohočlen x^16 + x^15 + x^2 + 1 (0x8005), register od nuly, bez zrkadlenia: kontrolná hodnota „123456789“
    // pre tieto parametre (katalóg CRC: CRC-16/UMTS) je 0xFEE8
    assert_eq!(crc16(b"123456789"), 0xFEE8);
    // správa nasledovaná vlastným CRC dá nulu (tak sa kontroluje crc2)
    let mut d = b"AC-3 ramec".to_vec();
    let c = crc16(&d);
    d.extend(c.to_be_bytes());
    assert_eq!(crc16(&d), 0);
    // tabuľka 5.18: 48 kHz, 192 kb/s = 384 slov; 44,1 kHz nepárny kód o slovo viac
    assert_eq!(VELKOST_RAMCA[20][0], 384);
    assert_eq!(VELKOST_RAMCA[21][1], VELKOST_RAMCA[20][1] + 1);
    assert_eq!(FLOORTAB[7], -2048);
}

#[test]
fn hlavicka_a_poradie() {
    // fscod 0, frmsizecod 0x14 (192 kb/s), bsid 8, bsmod 0, acmod 7, cmixlev, surmixlev, lfeon (najnižší bit)
    let h = Hlavicka::z_bajtov(&[0x0B, 0x77, 0, 0, 0x14, 0x40, 0xE0, 0x00]).expect("hlavička");
    assert_eq!((h.frekvencia, h.dlzka, h.acmod, h.lfeon), (48_000, 768, 7, false));
    let h = Hlavicka::z_bajtov(&[0x0B, 0x77, 0, 0, 0x14, 0x40, 0xE1, 0x00]).expect("hlavička");
    assert!(h.lfeon && h.kanalov() == 6);
    assert_eq!(h.rozlozenie(), RozlozenieKanalov::S5_1);
    // L C R SL SR LFE → FL FR FC LFE SL SR
    assert_eq!(h.poradie_vystupu(), vec![0, 2, 1, 5, 3, 4]);
    // E-AC-3 (bsid 16) nie je AC-3
    assert!(Hlavicka::z_bajtov(&[0x0B, 0x77, 0, 0, 0x14, 0x80, 0, 0]).is_none());
}

#[test]
fn dynrng_a_mocniny() {
    assert_eq!(dynrng_zisk(0), 1.0);
    // 0x7F: X = 3, Y = 31 → 2^4 · 63/64 (+23,95 dB)
    assert_eq!(dynrng_zisk(0x7F), 16.0 * 63.0 / 64.0);
    // 0x80: X = −4, Y = 0 → 2^−3 · 1/2 (−24,08 dB)
    assert_eq!(dynrng_zisk(0x80), 1.0 / 16.0);
    assert_eq!(mocnina2(-24), 1.0 / 16_777_216.0);
    assert_eq!(mocnina2(3), 8.0);
}

#[test]
fn rozdelenie_bitov_nulova_maska() {
    // pri psd = 3072 (exponent 0) a nulovom maskovaní dá adresa 63 → bap 15
    let mut s = StavRamca::novy();
    s.rozdelenie =
        ParametreRozdelenia { sdcycod: 2, fdcycod: 1, sgaincod: 1, dbpbcod: 2, floorcod: 7, csnroffst: 63 };
    s.fsnroffst[0] = 15;
    s.fgaincod[0] = 4;
    let h = Hlavicka::z_bajtov(&[0x0B, 0x77, 0, 0, 0x14, 0x40, 0x40, 0x00]).expect("hlavička");
    let mut bap = [0u8; 256];
    rozdel_bity(&s, &h, 0, 0, 253, &BAPTAB, &mut bap).expect("rozdelenie");
    assert!(bap[..253].iter().all(|&b| b > 0));
    // exponent 24 (ticho) dostane menej bitov ako exponent 0
    s.exp[0] = [24; 256];
    let mut bap2 = [0u8; 256];
    rozdel_bity(&s, &h, 0, 0, 253, &BAPTAB, &mut bap2).expect("rozdelenie");
    assert!(bap2[..253].iter().zip(&bap[..253]).all(|(a, b)| a <= b));
}

/// H124: zmiešanie na stereo pred IMDCT ([`imdct::Imdct::stereo_blok`]) dá to isté ako IMDCT každého kanála
/// a zmiešanie vzoriek v `f64` (dnešná cesta prevodníka HDMI) – aj v blokoch, kde majú kanály **rôzne blksw**,
/// a cez prekrytie viacerých blokov (prechody dlhý ↔ krátky). Koeficienty 5.1 ako `hdmi::zmiesanie_stereo`.
#[test]
fn zmiesanie_pred_imdct_linearne() {
    let im = imdct::Imdct::nova();
    let k = crate::hdmi::zmiesanie_stereo(RozlozenieKanalov::S5_1);
    // poradie toku 3/2 + LFE: L C R SL SR LFE ← spoločné poradie FL FR FC LFE SL SR
    let poradie = [0usize, 2, 1, 4, 5, 3];
    let k_toku: Vec<[f32; 2]> = poradie.iter().map(|&c| [k[c][0] as f32, k[c][1] as f32]).collect();
    assert_eq!(k_toku[5], [0.0, 0.0], "LFE sa pri stereo vynechá");
    let mut x = 0x1357_9BDFu32;
    let mut nahodne = move || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x
    };
    let (mut onesk, mut onesk_s) = ([[0f32; 256]; 6], [[0f32; 256]; 2]);
    let (mut max_rozdiel, mut max_hodnota, mut zmiesanych) = (0f64, 0f64, 0);
    for blk in 0..48 {
        // koeficienty ako po dekódovaní: mantisa ±1 · 2^−exp, horné koše nulové (šírka pásma)
        let mut koef = vec![[0f32; 256]; 6];
        for (ch, kanal) in koef.iter_mut().enumerate() {
            let koniec = if ch == 5 { 7 } else { 100 + (nahodne() % 154) as usize };
            for v in kanal[..koniec].iter_mut() {
                let m = (nahodne() >> 8) as f32 / (1u32 << 23) as f32 - 1.0;
                *v = m * mocnina2(-((3 + nahodne() % 12) as i32));
            }
        }
        // blksw: dlhé, všetky krátke, náhodne zmiešané (LFE vždy dlhý)
        let mut kratke = [false; 6];
        for (ch, kr) in kratke.iter_mut().enumerate().take(5) {
            *kr = match blk % 4 {
                0 | 1 => false,
                2 => true,
                _ => nahodne() & 1 == 1 || ch == 0,
            };
        }
        if kratke[..5].iter().any(|&a| a) && kratke[..5].iter().any(|&a| !a) {
            zmiesanych += 1;
        }
        // dnešná cesta: IMDCT každého kanála, zmiešanie vzoriek v f64
        let mut ref_lr = [[0f64; 256]; 2];
        let mut pcm = [0f32; 256];
        for ch in 0..6 {
            im.blok(&koef[ch], kratke[ch], &mut onesk[ch], &mut pcm);
            for s in 0..2 {
                for (r, &v) in ref_lr[s].iter_mut().zip(pcm.iter()) {
                    *r += k_toku[ch][s] as f64 * v as f64;
                }
            }
        }
        let (mut l, mut p) = ([0f32; 256], [0f32; 256]);
        im.stereo_blok(&koef, &k_toku, &kratke, &mut onesk_s, &mut l, &mut p);
        for (s, von) in [l, p].iter().enumerate() {
            for (r, &v) in ref_lr[s].iter().zip(von.iter()) {
                max_rozdiel = max_rozdiel.max((r - v as f64).abs());
                max_hodnota = max_hodnota.max(r.abs());
            }
        }
    }
    assert!(zmiesanych >= 8, "bloky s rôznym blksw: {zmiesanych}");
    assert!(max_hodnota > 0.2, "skúška bez signálu: {max_hodnota}");
    // zaokrúhlenie f32: hlboko pod 1 LSB 16 bitov (2^−15 ≈ 3,1e−5) aj pri plnom rozsahu
    assert!(max_rozdiel < 2e-6 * max_hodnota.max(1.0), "rozdiel {max_rozdiel:e} pri špičke {max_hodnota}");
}

/// xorshift32 – len skúšobné hodnoty
fn nahodne(x: &mut u32) -> u32 {
    *x ^= *x << 13;
    *x ^= *x >> 17;
    *x ^= *x << 5;
    *x
}

/// H128: CRC po bajtoch (tabuľka) a pokračovanie z registra = pôvodný výpočet po bitoch (§7.10.1).
#[test]
fn crc_po_bajtoch_ako_po_bitoch() {
    fn po_bitoch(data: &[u8]) -> u16 {
        let mut r: u16 = 0;
        for &b in data {
            r ^= (b as u16) << 8;
            for _ in 0..8 {
                r = if r & 0x8000 != 0 { (r << 1) ^ 0x8005 } else { r << 1 };
            }
        }
        r
    }
    let mut x = 0x1234_5678u32;
    for n in 0..400usize {
        let d: Vec<u8> = (0..n).map(|_| nahodne(&mut x) as u8).collect();
        assert_eq!(crc16(&d), po_bitoch(&d), "dĺžka {n}");
        let p = if n == 0 { 0 } else { nahodne(&mut x) as usize % n };
        assert_eq!(crc16_pokracuj(crc16(&d[..p]), &d[p..]), po_bitoch(&d), "dĺžka {n}, rez {p}");
    }
}

/// H128: čítanie až 32 bitov naraz = pôvodné čítanie po bitoch, aj cez koniec údajov a po preskočení za koniec.
#[test]
fn citanie_bitov_naraz_ako_po_bitoch() {
    let mut x = 0x0bad_f00du32;
    for dlzka in 0..24usize {
        let d: Vec<u8> = (0..dlzka).map(|_| nahodne(&mut x) as u8).collect();
        for _ in 0..50 {
            let mut a = Bity { data: &d, poloha: 0 };
            let mut b = a.clone();
            while a.poloha < dlzka * 8 + 80 {
                let n = nahodne(&mut x) % 33;
                if n == 7 {
                    let k = (nahodne(&mut x) % 20) as usize;
                    a.preskoc(k);
                    b.preskoc(k);
                    continue;
                }
                let po_bitoch = (0..n).fold(0u32, |v, _| (v << 1) | b.bit());
                assert_eq!(a.citaj(n), po_bitoch, "dĺžka {dlzka}, n = {n}, poloha {}", a.poloha);
                assert_eq!(a.poloha, b.poloha);
            }
        }
    }
}

/// H232: tichý blok (skratka bez IMDCT, H228) dáva bit po bite to isté ako celý výpočet krokov 2–6 – aj znamienko
/// nuly (okno nulového spektra má 128 hodnôt −0, nikdy v dvojici n, n + 256 – zmerané H232); dlhý aj krátky blok,
/// tichý blok po zvuku aj po tichu.
#[test]
fn imdct_tichy_blok_bit_po_bite() {
    let t = imdct::Imdct::nova();
    for kratke in [false, true] {
        let (mut d1, mut d2) = ([0f32; 256], [0f32; 256]);
        for blk in 0..4 {
            let mut k = [0f32; 256];
            if blk == 0 {
                k[3] = 0.25;
                k[100] = -0.5;
            }
            let (mut p1, mut p2, mut x) = ([0f32; 256], [0f32; 256], [0f32; 512]);
            t.blok(&k, kratke, &mut d1, &mut p1);
            t.okno(&k, kratke, &mut x);
            imdct::Imdct::prekrytie(&x, &mut d2, &mut p2);
            assert_eq!(p1.map(f32::to_bits), p2.map(f32::to_bits), "blok {blk}, krátky {kratke}");
            assert_eq!(d1.map(f32::to_bits), d2.map(f32::to_bits), "oneskorenie {blk}, krátky {kratke}");
        }
    }
}

/// Zapisovač bitov BSI pre skúšky H332 (MSB prvý).
#[cfg(test)]
struct ZapisBitov {
    d: Vec<u8>,
    p: usize,
}

#[cfg(test)]
impl ZapisBitov {
    fn w(&mut self, v: u32, n: u32) {
        for i in (0..n).rev() {
            if (v >> i) & 1 == 1 {
                self.d[self.p / 8] |= 1 << (7 - self.p % 8);
            }
            self.p += 1;
        }
    }
}

/// H332: hlavička a BSI rámca AC-3 (48 kHz, 448 kb/s) – `xbsi1` = (lorocmixlev, lorosurmixlev) pri bsid 6.
#[cfg(test)]
fn bsi_ac3(
    bsid: u32,
    acmod: u32,
    cmixlev: u32,
    surmixlev: u32,
    compr: Option<u32>,
    xbsi1: Option<(u32, u32)>,
) -> Vec<u8> {
    let mut w = ZapisBitov { d: vec![0u8; 1792], p: 0 };
    w.w(0x0B77, 16);
    w.w(0, 16); // crc1
    w.w(0, 2); // fscod 48 kHz
    w.w(30, 6); // 448 kb/s
    w.w(bsid, 5);
    w.w(0, 3); // bsmod
    w.w(acmod, 3);
    if acmod & 1 != 0 && acmod != 1 {
        w.w(cmixlev, 2);
    }
    if acmod & 4 != 0 {
        w.w(surmixlev, 2);
    }
    if acmod == 2 {
        w.w(0, 2);
    }
    w.w(1, 1); // lfeon
    w.w(27, 5); // dialnorm −27 dB
    w.w(compr.is_some() as u32, 1);
    if let Some(c) = compr {
        w.w(c, 8);
    }
    w.w(0, 2); // langcode, audprodie
    w.w(0, 2); // copyrightb, origbs
    w.w(xbsi1.is_some() as u32, 1);
    if let Some((stred, zadne)) = xbsi1 {
        w.w(1, 2); // dmixmod Lt/Rt – miešame aj tak LoRo
        w.w(0, 3); // ltrtcmixlev +3 dB (nesmie sa použiť)
        w.w(7, 3); // ltrtsurmixlev −∞ (nesmie sa použiť)
        w.w(stred, 3);
        w.w(zadne, 3);
    }
    w.d
}

/// **H332:** úrovne miešania z BSI AC-3 – tabuľky 5.9 a 5.10 (vyhradený kód = stredná hodnota), `dialnorm`,
/// `compr`; alternatívna syntax (bsid 6) dá `lorocmixlev` a `lorosurmixlev` (tabuľky D2.5 a D2.6, vyhradené kódy
/// zadných = −1,5 dB), ale len kanálom, ktoré rámec má, a len pri bsid 6 (inak je to isté miesto časový kód).
#[test]
fn h332_urovne_miesania_z_bsi() {
    let urovne = |ramec: &[u8]| {
        let mut d = DekoderAc3::novy();
        d.kontrola_crc = false;
        d.zaciatok_ramca(ramec, true).expect("BSI");
        d.urovne_miesania()
    };
    let (m3, m45, m6) = (UROVEN_3, UROVEN_4_5, UROVEN_6);
    for (kod, stred) in [(0, m3), (1, m45), (2, m6), (3, m45)] {
        for (kod_z, zadne) in [(0, m3), (1, m6), (2, 0.0), (3, m6)] {
            let u = urovne(&bsi_ac3(8, 7, kod, kod_z, None, None));
            assert_eq!((u.stred, u.zadne, u.dialnorm, u.compr), (stred, zadne, 27, None), "{kod} {kod_z}");
        }
    }
    let u = urovne(&bsi_ac3(8, 7, 0, 1, Some(0xE4), None));
    assert_eq!((u.dialnorm, u.compr), (27, Some(0xE4)));
    // 2/0: nič sa nečíta; 2/2: len zadné; 3/0: len stred
    assert_eq!(
        urovne(&bsi_ac3(8, 2, 0, 0, None, None)),
        UrovneMiesania { dialnorm: 27, ..UrovneMiesania::AC3 }
    );
    let u = urovne(&bsi_ac3(8, 6, 2, 2, None, None));
    assert_eq!((u.stred, u.zadne), (m3, 0.0));
    let u = urovne(&bsi_ac3(8, 3, 2, 2, None, None));
    assert_eq!((u.stred, u.zadne), (m6, m3));
    // príloha D: bsid 6 – úrovne LoRo prepíšu cmixlev a surmixlev
    for (kod, stred) in STRED_3_BITY.iter().enumerate() {
        let u = urovne(&bsi_ac3(6, 7, 0, 0, None, Some((kod as u32, 7 - kod as u32))));
        assert_eq!((u.stred, u.zadne), (*stred, ZADNE_3_BITY[7 - kod]), "kód {kod}");
    }
    assert_eq!(STRED_3_BITY[2], 1.0);
    assert_eq!(ZADNE_3_BITY[..4], [0.840_896_4; 4]);
    assert!((STRED_3_BITY[1] - 2f32.powf(0.25)).abs() < 1e-6 && (UROVEN_4_5 - 2f32.powf(-0.75)).abs() < 1e-6);
    // 2/2 pri bsid 6: stred rámec nemá – lorocmixlev sa nepoužije
    let u = urovne(&bsi_ac3(6, 6, 0, 0, None, Some((0, 6))));
    assert_eq!((u.stred, u.zadne), (m3, m6));
    // bsid 8: to isté miesto je časový kód – úrovne ostávajú z cmixlev a surmixlev
    let u = urovne(&bsi_ac3(8, 7, 1, 1, None, Some((0, 3))));
    assert_eq!((u.stred, u.zadne), (m45, m6));
}

/// **H332:** koeficienty LoRo podľa úrovní toku (A/52 §7.8.2) v poradí toku. Stred aj zadné −3 dB dajú presne to,
/// čo doteraz `hdmi::zmiesanie_stereo` (ITU-R BS.775); −4,5 dB a −6 dB (bežné nastavenie kodérov) dá slabšie zadné;
/// „zadné vypnuté“ ich vynechá; jediný zadný kanál ide 0,7·slev do oboch strán; LFE vždy 0. Výkon strany ≤ 1,
/// súčet ≤ 2. Mono, stereo a 1+1 sa nemiešajú.
#[test]
fn h332_koeficienty_stereo_podla_toku() {
    let u = |stred, zadne| UrovneMiesania { stred, zadne, ..UrovneMiesania::AC3 };
    let blizko = |a: f32, b: f64| (f64::from(a) - b).abs() < 1e-6;
    // 3/2 −3/−3 dB = doterajšie koeficienty 5.1 (tok L C R SL SR LFE ← spoločné FL FR FC LFE SL SR)
    let k = koeficienty_stereo_toku(7, UrovneMiesania::AC3).unwrap();
    let stare = crate::hdmi::zmiesanie_stereo(RozlozenieKanalov::S5_1);
    for (tok, spolocne) in [0usize, 2, 1, 4, 5, 3].into_iter().enumerate() {
        assert!(
            blizko(k[tok][0], stare[spolocne][0]) && blizko(k[tok][1], stare[spolocne][1]),
            "kanál {tok}"
        );
    }
    // 3/2 −4,5/−6 dB: L = 1/√(1 + 0,595² + 0,5²)
    let k = koeficienty_stereo_toku(7, u(UROVEN_4_5, UROVEN_6)).unwrap();
    let n = (1.0 + 0.594_603_56f64.powi(2) + 0.25).sqrt();
    assert!(blizko(k[0][0], 1.0 / n) && blizko(k[1][0], 0.594_603_56 / n) && blizko(k[3][0], 0.5 / n));
    assert_eq!((k[0][1], k[2][0], k[3][1], k[4][0], k[5]), (0.0, 0.0, 0.0, 0.0, [0.0, 0.0]));
    assert_eq!((k[2][1], k[1][1], k[4][1]), (k[0][0], k[1][0], k[3][0]), "strany sú zrkadlové");
    // pomery sú presne úrovne toku
    assert!(blizko(k[1][0] / k[0][0], 0.594_603_56) && blizko(k[3][0] / k[0][0], 0.5));
    // zadné vypnuté (surmixlev „10“)
    let k = koeficienty_stereo_toku(7, u(UROVEN_3, 0.0)).unwrap();
    assert_eq!((k[3], k[4]), ([0.0, 0.0], [0.0, 0.0]));
    assert!(blizko(k[0][0], 1.0 / 1.5f64.sqrt()));
    // 3/1: jediný zadný 0,7·slev do oboch strán; 2/1 a 2/2 bez stredu; 3/0
    let k = koeficienty_stereo_toku(5, u(UROVEN_3, UROVEN_3)).unwrap();
    assert!(blizko(k[3][0] / k[0][0], 0.5) && k[3][0] == k[3][1] && k[4] == [0.0, 0.0]);
    let k = koeficienty_stereo_toku(4, u(UROVEN_3, UROVEN_6)).unwrap();
    assert!(blizko(k[2][0] / k[0][0], 0.5 * std::f64::consts::FRAC_1_SQRT_2) && k[1] == [0.0, k[0][0]]);
    let k = koeficienty_stereo_toku(6, u(0.0, UROVEN_6)).unwrap();
    assert!(blizko(k[2][0] / k[0][0], 0.5) && k[3] == [0.0, k[2][0]] && k[1] == [0.0, k[0][0]]);
    let k = koeficienty_stereo_toku(3, u(1.0, 0.0)).unwrap();
    assert!(blizko(k[0][0], std::f64::consts::FRAC_1_SQRT_2) && k[1] == [k[0][0], k[0][0]]);
    // +3 dB stred a −1,5 dB zadné (príloha D): súčet koeficientov strany najviac 2, výkon najviac 1
    for acmod in 3..8 {
        for stred in STRED_3_BITY {
            for zadne in ZADNE_3_BITY {
                let k = koeficienty_stereo_toku(acmod, u(stred, zadne)).unwrap();
                for strana in 0..2 {
                    let sucet: f32 = k.iter().map(|x| x[strana]).sum();
                    let vykon: f32 = k.iter().map(|x| x[strana] * x[strana]).sum();
                    assert!(
                        sucet <= 2.0 + 1e-5 && vykon <= 1.0 + 1e-5,
                        "{acmod} {stred} {zadne}: {sucet} {vykon}"
                    );
                }
            }
        }
    }
    for acmod in 0..3 {
        assert!(koeficienty_stereo_toku(acmod, UrovneMiesania::AC3).is_none());
    }
}

/// **H332:** hlasitosť pre televízor – zisk zmiešania podľa `dialnorm` a strop: súčet koeficientov strany najviac 4
/// (rezerva prevodníka pred obmedzovačom). Bežné úrovne 3/2 (súčet 1,65) dostanú pri reči −31 dB +7,7 dB namiesto
/// +8 dB, stereo celý zisk; reč −23 dB a hlasnejšia nič.
#[test]
fn h332_hlasitost_tv_strop_suctu() {
    let u = |stred, zadne| UrovneMiesania { stred, zadne, ..UrovneMiesania::AC3 };
    let sucet = |k: &[[f32; 2]; 6]| k.iter().map(|x| x[0]).sum::<f32>();
    // všetky úrovne toku: po zosilnení súčet najviac 4, zisk najviac +8 dB a aspoň +6 dB (súčet pred ním ≤ 2)
    for stred in STRED_3_BITY {
        for zadne in ZADNE_3_BITY {
            let mut k = koeficienty_stereo_toku(7, u(stred, zadne)).unwrap();
            let zisk = zosilni_zmiesanie(&mut k, 31);
            assert!(
                (6.02..=8.0001).contains(&zisk) && sucet(&k) <= 4.0001,
                "{stred} {zadne}: {zisk} {}",
                sucet(&k)
            );
        }
    }
    let mut k = koeficienty_stereo_toku(7, UrovneMiesania::EAC3).unwrap();
    let povodne = k;
    let zisk = zosilni_zmiesanie(&mut k, 31);
    assert!(zisk > 7.6 && zisk <= 8.0001 && sucet(&k) <= 4.0001, "{zisk} {}", sucet(&k));
    assert_eq!(k[5], [0.0, 0.0]);
    let mut k = [[0f32; 2]; 6];
    (k[0], k[1]) = ([1.0, 0.0], [0.0, 1.0]);
    assert!((zosilni_zmiesanie(&mut k, 27) - 4.0).abs() < 1e-4 && (k[0][0] - 1.584_893_2).abs() < 1e-5);
    for dialnorm in 1..=23 {
        let mut k2 = povodne;
        assert_eq!((zosilni_zmiesanie(&mut k2, dialnorm), k2), (0.0, povodne));
    }
    assert_eq!([0u8, 24, 31, 40].map(zisk_hlasitosti_tv_db), [8.0, 1.0, 8.0, 8.0]);
}

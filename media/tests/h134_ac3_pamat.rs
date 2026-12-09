//! H134 (kontrola), prevzaté H135 (nález H134 d4): pamäť rozdelenia bitov AC-3 (H128) – rámce so 6 platnými
//! blokmi, v ktorých sa v blokoch 1–5 náhodne opakujú alebo menia jednotlivé vstupy §7.2.2 (exponenty kanála, väzby,
//! LFE, šírka pásma, baie, csnroffst/fsnroffst/fgaincod jedného kanála, cplleak, delta, poloha väzby, nulové bloky).
//! Výstup s pamäťou a bez nej musí byť rovnaký bit po bite (fuzzer `ramec_ac3` pamäť takmer netrafí). Mantisy sú nuly (platné pre každé bap); poloha ďalšieho bloku sa zistí
//! referenčným dekodérom (bez pamäte) cez `polohy_priznakov`.

use orchidea_media::ac3::DekoderAc3;

struct Nahoda(u64);
impl Nahoda {
    fn dalsie(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn m(&mut self, n: u64) -> u32 {
        (self.dalsie() % n) as u32
    }
    fn p(&mut self, pct: u64) -> bool {
        self.dalsie() % 100 < pct
    }
}

struct Pis<'a> {
    d: &'a mut [u8],
    p: usize,
}
impl Pis<'_> {
    fn w(&mut self, v: u32, n: u32) {
        for i in (0..n).rev() {
            let bit = (v >> i) & 1;
            let (b, o) = (self.p / 8, 7 - self.p % 8);
            self.d[b] = (self.d[b] & !(1 << o)) | ((bit as u8) << o);
            self.p += 1;
        }
    }
}

#[derive(Clone, Default)]
struct Stav {
    cplinu: bool,
    phsflginu: bool,
    cplbegf: u32,
    cplendf: u32,
    ncplbnd: u32,
    csnr: u32,
    fsnr: [u32; 4],
    fgain: [u32; 4],
}

/// Blok `blk` od bitu `p`; mantisy ostávajú nulové (zvyšok bufra).
fn blok(d: &mut [u8], p: usize, blk: usize, n: &mut Nahoda, st: &mut Stav, lfeon: bool) {
    let mut w = Pis { d, p };
    let nfchans = 2usize;
    let prvy = blk == 0;
    for _ in 0..nfchans * 2 {
        w.w(n.m(2), 1);
    }
    w.w(0, 1); // dynrnge
    // väzba
    let nova_vazba = prvy || (st.cplinu && n.p(20));
    if nova_vazba {
        w.w(1, 1);
        if prvy {
            st.cplinu = n.p(50);
        }
        w.w(st.cplinu as u32, 1);
        if st.cplinu {
            w.w(1, 1);
            w.w(1, 1); // chincpl
            st.phsflginu = n.p(50);
            w.w(st.phsflginu as u32, 1);
            st.cplbegf = n.m(6);
            st.cplendf = st.cplbegf + n.m(8);
            w.w(st.cplbegf, 4);
            w.w(st.cplendf, 4);
            st.ncplbnd = 1;
            for _ in 1..3 + st.cplendf - st.cplbegf {
                let b = n.m(2);
                st.ncplbnd += 1 - b;
                w.w(b, 1);
            }
        }
    } else {
        w.w(0, 1);
    }
    if st.cplinu {
        let mut niektory = false;
        for _ in 0..nfchans {
            let coe = nova_vazba || n.p(40);
            w.w(coe as u32, 1);
            if coe {
                niektory = true;
                w.w(n.m(4), 2);
                for _ in 0..st.ncplbnd {
                    w.w(n.m(256), 8);
                }
            }
        }
        if st.phsflginu && niektory {
            for _ in 0..st.ncplbnd {
                w.w(n.m(2), 1);
            }
        }
    }
    // rematrix (acmod 2)
    let remat = prvy || n.p(30);
    w.w(remat as u32, 1);
    if remat {
        let pasiem = if !st.cplinu || st.cplbegf > 2 {
            4
        } else if st.cplbegf > 0 {
            3
        } else {
            2
        };
        for _ in 0..pasiem {
            w.w(n.m(2), 1);
        }
    }
    // stratégie exponentov
    let strat = |n: &mut Nahoda, povinne: bool| {
        if povinne {
            1 + n.m(3)
        } else if n.p(60) {
            0
        } else {
            1 + n.m(3)
        }
    };
    let cplstr = if st.cplinu { strat(n, nova_vazba) } else { 0 };
    if st.cplinu {
        w.w(cplstr, 2);
    }
    let chstr: Vec<u32> = (0..nfchans).map(|_| strat(n, prvy || (nova_vazba && st.cplinu))).collect();
    for &s in &chstr {
        w.w(s, 2);
    }
    let lfestr = if lfeon { (prvy || n.p(40)) as u32 } else { 0 };
    if lfeon {
        w.w(lfestr, 1);
    }
    let mut endmant = [0usize; 2];
    for ch in 0..nfchans {
        if chstr[ch] != 0 {
            if st.cplinu {
                endmant[ch] = 37 + 12 * st.cplbegf as usize;
            } else {
                let bw = n.m(16);
                w.w(bw, 6);
                endmant[ch] = (bw as usize + 12) * 3 + 37;
            }
        }
    }
    if st.cplinu && cplstr != 0 {
        w.w(n.m(16), 4);
        let skup = [0, 3, 6, 12][cplstr as usize];
        for _ in 0..(12 * (3 + st.cplendf - st.cplbegf) as usize) / skup {
            w.w(62, 7);
        }
    }
    for ch in 0..nfchans {
        if chstr[ch] != 0 {
            w.w(n.m(16), 4);
            let e = endmant[ch];
            let ngrps = match chstr[ch] {
                1 => (e - 1) / 3,
                2 => (e - 1 + 3) / 6,
                _ => (e - 1 + 9) / 12,
            };
            for _ in 0..ngrps {
                w.w(62, 7);
            }
            w.w(0, 2);
        }
    }
    if lfestr != 0 {
        w.w(n.m(16), 4);
        w.w(62, 7);
        w.w(62, 7);
    }
    // baie
    let baie = prvy || n.p(25);
    w.w(baie as u32, 1);
    if baie {
        w.w(n.m(2048), 11);
    }
    // snroffste: nové všetky, alebo zmena jedného kanála, alebo nulový blok
    let snr = prvy || n.p(45);
    w.w(snr as u32, 1);
    if snr {
        let kanalov = nfchans + st.cplinu as usize + lfeon as usize;
        if prvy || n.p(30) {
            st.csnr = 8 + n.m(20);
            for i in 0..4 {
                st.fsnr[i] = n.m(16);
                st.fgain[i] = n.m(8);
            }
        } else if n.p(15) {
            st.csnr = 0;
            st.fsnr = [0; 4];
        } else {
            if st.csnr == 0 {
                st.csnr = 10;
            }
            let i = n.m(kanalov as u64) as usize;
            if n.p(50) {
                st.fsnr[i] = (st.fsnr[i] + 1 + n.m(15)) % 16;
            } else {
                st.fgain[i] = (st.fgain[i] + 1 + n.m(7)) % 8;
            }
        }
        w.w(st.csnr, 6);
        for i in 0..kanalov {
            w.w(st.fsnr[i], 4);
            w.w(st.fgain[i], 3);
        }
    }
    if st.cplinu {
        let leak = nova_vazba || n.p(30);
        w.w(leak as u32, 1);
        if leak {
            w.w(n.m(8), 3);
            w.w(n.m(8), 3);
        }
    }
    // delta
    let deltbaie = n.p(40);
    w.w(deltbaie as u32, 1);
    if deltbaie {
        let pocet = nfchans + st.cplinu as usize;
        let kody: Vec<u32> = (0..pocet).map(|_| n.m(3)).collect();
        for &k in &kody {
            w.w(k, 2);
        }
        for &k in &kody {
            if k == 1 {
                let nseg = 1 + n.m(2);
                w.w(nseg - 1, 3);
                let mut band = 0;
                for _ in 0..nseg {
                    let offst = n.m(10);
                    let len = n.m(8);
                    band += offst;
                    w.w(offst, 5);
                    w.w(len, 4);
                    w.w(n.m(8), 3);
                    band += len;
                }
                assert!(band < 50);
            }
        }
    }
    w.w(0, 1); // skiple
}

fn ramec(n: &mut Nahoda) -> Option<Vec<u8>> {
    let lfeon = n.p(50);
    let mut d = vec![0u8; 2560]; // 48 kHz, 640 kb/s
    let mut w = Pis { d: &mut d, p: 0 };
    w.w(0x0B77, 16);
    w.w(0, 16);
    w.w(0, 2); // fscod 48 kHz
    w.w(36, 6); // 640 kb/s
    w.w(8, 5);
    w.w(0, 3);
    w.w(2, 3); // acmod 2/0
    w.w(0, 2); // dsurmod
    w.w(lfeon as u32, 1);
    w.w(27, 5);
    w.w(0, 3);
    w.w(0, 5);
    let p0 = w.p;
    let mut st = Stav::default();
    blok(&mut d, p0, 0, n, &mut st, lfeon);
    let mut ref_dek = DekoderAc3::novy();
    ref_dek.kontrola_crc = false;
    ref_dek.pamat_rozdelenia = false;
    for k in 1..6 {
        let polohy = ref_dek.polohy_priznakov(&d).ok()?;
        let p = polohy.get(k)?.0[0];
        blok(&mut d, p, k, n, &mut st, lfeon);
    }
    let polohy = ref_dek.polohy_priznakov(&d).ok()?;
    (polohy.len() == 6).then_some(d)
}

#[test]
fn h134_pamat_rozdelenia_bitov_bit_po_bite() {
    let mut n = Nahoda(0x9e37_79b9_7f4a_7c15);
    let mut s_pamatou = DekoderAc3::novy();
    s_pamatou.kontrola_crc = false;
    let mut bez = DekoderAc3::novy();
    bez.kontrola_crc = false;
    bez.pamat_rozdelenia = false;
    let (mut platnych, mut pokusov) = (0, 0);
    let mut nenulovych = 0u64;
    while platnych < 3000 && pokusov < 20000 {
        pokusov += 1;
        let Some(d) = ramec(&mut n) else { continue };
        platnych += 1;
        let a = s_pamatou.dekoduj_ramec(&d).expect("s pamäťou");
        let b = bez.dekoduj_ramec(&d).expect("bez pamäte");
        let bity = |v: &Vec<Vec<f32>>| v.iter().flatten().map(|x| x.to_bits()).collect::<Vec<u32>>();
        nenulovych += a.iter().flatten().filter(|x| **x != 0.0).count() as u64;
        assert_eq!(bity(&a), bity(&b), "rámec {platnych}: pamäť rozdelenia bitov");
        let k = [[1.0f32, 0.0], [0.0, 1.0], [0.5, 0.5]];
        let (mut va, mut vb) = (vec![0f32; 3072], vec![0f32; 3072]);
        let ra = s_pamatou.dekoduj_ramec_stereo(&d, &k, &mut va);
        let rb = bez.dekoduj_ramec_stereo(&d, &k, &mut vb);
        assert_eq!(ra.is_ok(), rb.is_ok(), "rámec {platnych}: stereo");
        assert_eq!(
            va.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
            vb.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
            "rámec {platnych}: stereo"
        );
    }
    let st = s_pamatou.statistika();
    eprintln!(
        "H134 AC-3 pamäť: {platnych} platných rámcov z {pokusov}, nenulových vzoriek {nenulovych}, štatistika {st:?}"
    );
    assert!(platnych >= 1000, "generátor: len {platnych} platných rámcov");
}

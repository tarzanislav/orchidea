//! **Skúšobné toky** (skryté v dokumentácii): syntetický blok HE-AAC – jadro ticho (SCE bez spektra) a výplňový
//! prvok s SBR (hlavička, jedna obálka FIXFIX, šum), voliteľne PS. Používajú ho skúšky dekodéra a meranie ceny
//! HE-AAC na krabičkách (`media_meranie --syntetika`) – SBR počíta rovnako ako pri skutočnom signáli.

use crate::konfiguracia::KonfiguraciaAac;

/// Blok HE-AAC (`raw_data_block`) a konfigurácia: mono, jadro 44,1 kHz alebo `index` frekvencie, SBR na
/// dvojnásobku, `ps` = s parametrami PS (1 obálka, IID).
pub fn blok_he(ps: bool, index: Option<u8>) -> (Vec<u8>, KonfiguraciaAac) {
    use crate::sbr::prvok::postav_nastroje;
    use crate::sbr::syntax::HlavickaSbr;
    use crate::tabulky::ps::kniha_iid;
    use crate::tabulky::sbr::{kniha_obalky, kniha_sumu};
    #[derive(Default)]
    struct Z {
        d: Vec<u8>,
        n: usize,
    }
    impl Z {
        fn pis(&mut self, h: u32, bitov: u32) {
            for i in (0..bitov).rev() {
                if self.n.is_multiple_of(8) {
                    self.d.push(0);
                }
                if (h >> i) & 1 == 1 {
                    *self.d.last_mut().unwrap() |= 0x80 >> (self.n % 8);
                }
                self.n += 1;
            }
        }
    }
    let mut k = KonfiguraciaAac {
        typ_objektu: crate::konfiguracia::AOT_LC,
        index_frekvencie: 4,
        frekvencia: 44_100,
        konfiguracia_kanalov: 1,
        ramec_960: false,
        sbr: None,
        ps: false,
        pce: Vec::new(),
    };
    if let Some(i) = index {
        k.index_frekvencie = i;
        k.frekvencia = crate::konfiguracia::FREKVENCIE[usize::from(i)];
    }
    let fs = 2 * k.frekvencia;
    k.sbr = Some(fs);
    k.ps = ps;
    k.konfiguracia_kanalov = 1;
    // prvý štart a mierka, s ktorými sa tabuľky pre túto frekvenciu dajú postaviť
    let (h, t) = (0..16u8)
        .flat_map(|st| (1..4u8).map(move |fsc| (st, fsc)))
        .find_map(|(start_freq, freq_scale)| {
            let h = HlavickaSbr {
                amp_res: false,
                start_freq,
                stop_freq: 9,
                xover_band: 0,
                freq_scale,
                alter_scale: true,
                noise_bands: 2,
                limiter_bands: 2,
                limiter_gains: 2,
                interpol_freq: true,
                smoothing_mode: true,
            };
            postav_nastroje(&h, fs).ok().map(|n| (h, n.tabulky))
        })
        .expect("tabuľky SBR pre skúšobný blok");
    let (n_low, nq) = (t.nizke.len() - 1, t.sumove.len() - 1);
    // údaje SBR: typ 13, hlavička, SCE (FIXFIX 1 obálka, nízke rozlíšenie, rozdiely vo frekvencii)
    let mut s = Z::default();
    s.pis(13, 4);
    s.pis(1, 1);
    for (hod, b) in [(0, 1), (u32::from(h.start_freq), 4), (9, 4), (0, 3), (0, 2), (1, 1), (0, 1)] {
        s.pis(hod, b);
    }
    s.pis(u32::from(h.freq_scale), 2);
    s.pis(1, 1);
    s.pis(2, 2);
    s.pis(0, 1); // data_extra
    s.pis(0, 2); // FIXFIX
    s.pis(0, 2); // 1 obálka
    s.pis(0, 1); // nízke rozlíšenie
    s.pis(0, 1); // df_env
    s.pis(0, 1); // df_noise
    for _ in 0..nq {
        s.pis(0, 2);
    }
    let ko = kniha_obalky(false, false, false);
    s.pis(10, 7);
    for _ in 1..n_low {
        let (d, c) = ko.kody[ko.lav as usize];
        s.pis(c, u32::from(d));
    }
    let ks = kniha_sumu(false, false);
    s.pis(10, 5);
    for _ in 1..nq {
        let (d, c) = ks.kody[ks.lav as usize];
        s.pis(c, u32::from(d));
    }
    s.pis(0, 1); // bez sínusoviek
    if ps {
        // rozšírenie: ps_data v samostatnom zápise, potom veľkosť v bajtoch, id 2 a obsah
        let mut p = Z::default();
        p.pis(1, 1); // enable_ps_header
        p.pis(1, 1); // IID
        p.pis(0, 3); // iid_mode 0: 10 parametrov, hrubá mriežka
        p.pis(0, 1); // bez ICC
        p.pis(0, 1); // bez rozšírenia
        p.pis(0, 1); // trieda 0
        p.pis(1, 2); // 1 obálka
        p.pis(0, 1); // iid_dt
        let ki = kniha_iid(false, false);
        let (d, c) = ki.kody[(7 - ki.od) as usize];
        p.pis(c, u32::from(d));
        for _ in 1..10 {
            let (d, c) = ki.kody[(0 - ki.od) as usize];
            p.pis(c, u32::from(d));
        }
        let bity = 2 + p.n;
        let bajtov = bity.div_ceil(8);
        s.pis(1, 1);
        s.pis(bajtov as u32, 4);
        s.pis(2, 2);
        for i in 0..p.n {
            s.pis(u32::from(p.d[i / 8] >> (7 - i % 8)) & 1, 1);
        }
        s.pis(0, (8 * bajtov - bity) as u32);
    } else {
        s.pis(0, 1); // bez rozšírení
    }
    let bajtov = s.d.len();
    let mut z = Z::default();
    for (hod, b) in [(0, 3), (0, 4), (100, 8), (0, 1), (0, 2), (0, 1), (0, 6), (0, 1), (0, 1), (0, 1), (0, 1)]
    {
        z.pis(hod, b);
    }
    z.pis(6, 3); // FIL
    if bajtov < 15 {
        z.pis(bajtov as u32, 4);
    } else {
        z.pis(15, 4);
        z.pis((bajtov - 14) as u32, 8); // počet = 15 + esc − 1
    }
    for &x in &s.d {
        z.pis(u32::from(x), 8);
    }
    z.pis(7, 3); // END
    (z.d, k)
}

/// Tok ADTS so `ramcov` rovnakými blokmi [`blok_he`] (profil LC, implicitné SBR – dekodér ho predpokladá pri jadre
/// ≤ 24 kHz) a jeho konfigurácia.
pub fn adts_he(ps: bool, index: u8, ramcov: usize) -> (Vec<u8>, KonfiguraciaAac) {
    let (blok, k) = blok_he(ps, Some(index));
    let n = blok.len() + 7;
    let mut v = Vec::with_capacity(n * ramcov);
    for _ in 0..ramcov {
        v.extend_from_slice(&[
            0xFF,
            0xF1,
            (1 << 6) | (index << 2),
            (1 << 6) | ((n >> 11) as u8 & 3),
            (n >> 3) as u8,
            ((n as u8 & 7) << 5) | 0x1F,
            0xFC,
        ]);
        v.extend_from_slice(&blok);
    }
    (v, k)
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::dekoder::{DekoderAac, hlavicka_adts};

    /// Tok ADTS z jadra 24 kHz: hlavička sedí, s implicitným SBR 2048 vzoriek na kanál a mono → 2 kanály (PS).
    #[test]
    fn tok_adts_he() {
        for ps in [false, true] {
            let (tok, k) = adts_he(ps, 6, 3);
            let h = hlavicka_adts(&tok).unwrap();
            assert_eq!((h.konfiguracia.frekvencia, h.konfiguracia.konfiguracia_kanalov), (24_000, 1));
            assert_eq!(tok.len(), 3 * h.dlzka_ramca);
            let mut d = DekoderAac::novy(KonfiguraciaAac { ps: false, ..k }).unwrap();
            let mut v = Vec::new();
            for r in tok.chunks(h.dlzka_ramca) {
                d.dekoduj(&r[h.dlzka_hlavicky..], &mut v).unwrap();
            }
            assert_eq!((v.len(), v[0].len()), (2, 2048));
            assert_eq!(d.pocty().ps > 0, ps);
        }
    }
}

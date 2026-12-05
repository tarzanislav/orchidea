//! **SBR jedného prvku AAC** (SCE alebo CPE; LFE len prevzorkuje): drží hlavičku a z nej postavené tabuľky
//! (frekvenčné, záplaty, obmedzovač – pri resete podľa N5203 kap. 5.3.1), číta `sbr_extension_data` z výplňového
//! prvku, dekóduje a dekvantizuje obálky a šum (aj pri väzbe kanálov) a spracuje kanály ([`KanalSbr`]).
//!
//! Kým nepríde prvá hlavička, rámec sa len prevzorkuje (N5203 kap. 4.1). Keď sa údaje rámca nedajú prečítať
//! alebo chýbajú, zakryje sa podľa 3GPP TS 26.402 kap. 5.2 (výťah kap. 10): jedna obálka s vysokým rozlíšením
//! od konca predošlej mriežky, obálka sa krokuje k cieľu (−krok nad ním, inak +krok; krok 2 pri `amp_res = 1`,
//! inak 1; cieľ 0, pri vyvážení posun vyváženia), šum bez zmeny, `invf_mode` z predošlého rámca, bez sínusoviek.
//! [H] Úprava prvej obálky po chybe (odhad začiatku) sa vynecháva.

use super::frekvencie::{self, ChybaTabuliek, Tabulky, Zaplaty};
use super::kanal::{KanalSbr, RamecSbr};
use super::obalky::{
    Rozdiely, StavObaliek, dekoduj_obalky, dekoduj_sum, energia_obalky, energia_vazby, pomer_sumu,
    pomer_sumu_vazby, z_predoslej,
};
use super::qmf::{Komplex, PASIEM_SYNTEZY, SyntezaQmf, SyntezaQmf32};
use super::syntax::{HlavickaSbr, KanalToku, MriezkaToku, Rozmery, UdajeSbr, citaj_data, citaj_zaciatok};
use super::uprava::{Mriezka, Nastavenia};
use crate::bity::Bity;
use crate::ps::stereo::StereoPs;
use crate::ps::syntax::{RamecPs, StavPs};
use crate::tabulky::sbr::{CASOVE_USEKY_1024, MAX_KANALOV_SBR, POSUN_VYVAZENIA_OBALKY, posun_startu_mpeg};
use orchidea_jadro::Vysledok;

/// Tabuľky postavené z hlavičky.
#[derive(Debug, Clone)]
pub struct Nastroje {
    pub tabulky: Tabulky,
    pub zaplaty: Zaplaty,
    pub obmedzovac: Vec<i32>,
    pub k0: i32,
}

/// Najviac kanálov v rozsahu SBR pre výstupnú frekvenciu (N5203 príloha B.1.8).
fn max_kanalov(fs: u32) -> i32 {
    MAX_KANALOV_SBR.iter().rev().find(|&&(f, _)| fs >= f).map_or(48, |&(_, n)| n as i32)
}

/// Tabuľky z hlavičky pre výstupnú frekvenciu `fs` (posuny štartu MPEG podľa `fs`).
pub fn postav_nastroje(h: &HlavickaSbr, fs: u32) -> Result<Nastroje, ChybaTabuliek> {
    let posun = posun_startu_mpeg(fs).ok_or(ChybaTabuliek("frekvencia bez tabuľky posunov štartu"))?;
    let k0 = frekvencie::k0(fs, i32::from(posun[usize::from(h.start_freq & 15)]));
    let k2 = frekvencie::k2(fs, h.stop_freq, k0);
    if k2 - k0 > 48 {
        return Err(ChybaTabuliek("rozsah k0 … k2 nad 48 kanálov"));
    }
    let f = frekvencie::f_master(k0, k2, h.freq_scale, h.alter_scale)?;
    let tabulky = frekvencie::odvodene(f, h.xover_band, h.noise_bands, k2)?;
    if tabulky.m > max_kanalov(fs) {
        return Err(ChybaTabuliek("rozsah SBR nad obmedzením toku"));
    }
    let zaplaty = frekvencie::zaplaty(&tabulky, k0, fs)?;
    let obmedzovac = frekvencie::obmedzovac(&tabulky, &zaplaty, h.limiter_bands);
    Ok(Nastroje { tabulky, zaplaty, obmedzovac, k0 })
}

/// Vlastnosti prečítaného rámca SBR (štatistika pre rozhodcu).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VlastnostiRamca {
    /// trieda mriežky iná ako FIXFIX
    pub premenna_mriezka: bool,
    /// aspoň jedna sínusovka
    pub sinusovky: bool,
    /// väzba kanálov
    pub vazba: bool,
    /// prechodová obálka `lA`
    pub prechod: bool,
    /// hlavička spustila reset tabuliek
    pub reset: bool,
    /// hlavička v rámci
    pub hlavicka: bool,
    /// parametre PS v rámci: 34 pásiem, IPD/OPD, jemná mriežka IID, miešanie Rb
    pub ps_34: bool,
    pub ps_ipd_opd: bool,
    pub ps_jemna: bool,
    pub ps_rb: bool,
    /// rozbor po rámcoch: `bs_xover_band`, `kx`, trieda mriežky, počet obálok a `lA` prvého kanála (−1 = nie je)
    pub xover: u8,
    pub kx: u8,
    pub trieda: u8,
    pub obalok: u8,
    pub l_a: i8,
}

/// Posledné platné údaje pre zakrytie: väzba a po kanáloch (koniec mriežky `tE(LE)`, `invf_mode`).
type PosledneUdaje = (bool, Vec<(usize, Vec<u8>)>);

/// SBR jedného prvku.
#[derive(Debug, Clone)]
pub struct PrvokSbr {
    /// výstupná frekvencia SBR (dvojnásobok jadra)
    fs: u32,
    hlavicka: Option<HlavickaSbr>,
    nastroje: Option<Nastroje>,
    kanaly: Vec<KanalSbr>,
    stav: Vec<StavObaliek>,
    udaje: Option<UdajeSbr>,
    /// parametrické stereo (mono SCE → 2 kanály), ak je povolené
    ps: Option<Box<StavStereo>>,
    /// rámcov s prečítanými údajmi SBR (štatistika)
    pub ramcov_s_udajmi: u64,
    /// rámcov s parametrami PS (štatistika)
    pub ramcov_s_ps: u64,
    /// zakrytých rámcov (chybné alebo chýbajúce údaje SBR)
    pub ramcov_zakrytych: u64,
    /// posledné platné údaje: väzba a po kanáloch (koniec mriežky `tE(LE)`, `invf_mode`)
    posledne: Option<PosledneUdaje>,
    /// posledné čítanie spustilo reset
    posledny_reset: bool,
    /// vlastnosti PS posledného čítania (34 pásiem, IPD/OPD, jemná, Rb)
    posledne_ps: Option<[bool; 4]>,
}

/// Stav PS prvku: syntax, dekorelátor a miešanie, druhá banka syntézy (pravý kanál).
#[derive(Debug, Clone)]
struct StavStereo {
    syntax: StavPs,
    stereo: StereoPs,
    synteza: SyntezaQmf,
    /// pravý kanál v režime „downsampled“ (32 pásiem)
    synteza32: Option<Box<SyntezaQmf32>>,
    ramec: Option<RamecPs>,
    lavy: Vec<[Komplex; PASIEM_SYNTEZY]>,
    pravy: Vec<[Komplex; PASIEM_SYNTEZY]>,
}

impl PrvokSbr {
    pub fn novy(fs: u32, kanalov: usize) -> PrvokSbr {
        PrvokSbr {
            fs,
            hlavicka: None,
            nastroje: None,
            kanaly: (0..kanalov).map(|_| KanalSbr::novy()).collect(),
            stav: vec![StavObaliek::default(); kanalov],
            udaje: None,
            ps: None,
            ramcov_s_udajmi: 0,
            ramcov_s_ps: 0,
            ramcov_zakrytych: 0,
            posledne: None,
            posledny_reset: false,
            posledne_ps: None,
        }
    }

    /// Mono prvok s parametrickým stereom: výstup sú 2 kanály (kým nepríde prvá hlavička PS, oba rovnaké).
    pub fn novy_s_ps(fs: u32) -> PrvokSbr {
        let mut p = PrvokSbr::novy(fs, 1);
        p.ps = Some(Box::new(StavStereo {
            syntax: StavPs::default(),
            stereo: StereoPs::nove(),
            synteza: SyntezaQmf::nova(),
            synteza32: None,
            ramec: None,
            lavy: vec![[Komplex::NULA; PASIEM_SYNTEZY]; 32],
            pravy: vec![[Komplex::NULA; PASIEM_SYNTEZY]; 32],
        }));
        p
    }

    /// Vlastnosti naposledy prečítaného rámca (pred [`PrvokSbr::spracuj`]); `None` = bez údajov.
    pub fn vlastnosti(&self) -> Option<VlastnostiRamca> {
        let u = self.udaje.as_ref()?;
        Some(VlastnostiRamca {
            premenna_mriezka: u.kanaly.iter().any(|k| k.mriezka.trieda != 0),
            sinusovky: u.kanaly.iter().any(|k| k.sinusy.iter().any(|&x| x)),
            vazba: u.vazba,
            prechod: u.kanaly.iter().any(|k| k.mriezka.l_a.is_some()),
            reset: self.posledny_reset,
            hlavicka: u.hlavicka.is_some(),
            ps_34: self.posledne_ps.is_some_and(|p| p[0]),
            ps_ipd_opd: self.posledne_ps.is_some_and(|p| p[1]),
            ps_jemna: self.posledne_ps.is_some_and(|p| p[2]),
            ps_rb: self.posledne_ps.is_some_and(|p| p[3]),
            xover: self.hlavicka.map_or(0, |h| h.xover_band),
            kx: self.nastroje.as_ref().map_or(0, |n| n.tabulky.kx as u8),
            trieda: u.kanaly.first().map_or(0, |k| k.mriezka.trieda),
            obalok: u.kanaly.first().map_or(0, |k| k.mriezka.vysoke.len() as u8),
            l_a: u.kanaly.first().and_then(|k| k.mriezka.l_a).map_or(-1, |l| l as i8),
        })
    }

    /// Platná hlavička SBR (posledná prečítaná).
    pub fn hlavicka(&self) -> Option<HlavickaSbr> {
        self.hlavicka
    }

    /// Počet výstupných kanálov (pri PS 2).
    pub fn vystupnych_kanalov(&self) -> usize {
        if self.ps.is_some() { 2 } else { self.kanaly.len() }
    }

    pub fn kanalov(&self) -> usize {
        self.kanaly.len()
    }

    /// Údaje na zakrytie rámca (TS 26.402 kap. 5.2), ak už bol platný rámec s hlavičkou.
    fn zakrytie(&self) -> Option<UdajeSbr> {
        let (h, n) = (self.hlavicka?, self.nastroje.as_ref()?);
        let (vazba, kanaly) = self.posledne.as_ref()?;
        let t = &n.tabulky;
        let (n_high, nq) = (t.vysoke.len() - 1, t.sumove.len() - 1);
        let krok = if h.amp_res { 2 } else { 1 };
        let useky = CASOVE_USEKY_1024;
        let kanaly = kanaly
            .iter()
            .enumerate()
            .map(|(ch, (koniec, invf))| {
                let t0 = koniec.saturating_sub(useky).min(3);
                let vyvazenie = *vazba && ch == 1;
                let (ciel, krok) =
                    if vyvazenie { (POSUN_VYVAZENIA_OBALKY[h.amp_res as usize], 1) } else { (0, krok) };
                let st = &self.stav[ch];
                let hodnoty = (0..n_high)
                    .map(|k| if z_predoslej(t, &st.obalka, st.vysoke, true, k) > ciel { -krok } else { krok })
                    .collect();
                KanalToku {
                    mriezka: MriezkaToku {
                        trieda: 0,
                        t_e: vec![t0, useky],
                        vysoke: vec![true],
                        t_q: vec![t0, useky],
                        l_a: None,
                        amp_res_0: false,
                    },
                    obalky: vec![Rozdiely { v_case: true, vysoke: true, hodnoty }],
                    sum: vec![(true, vec![0; nq])],
                    invf: invf.clone(),
                    sinusy: Vec::new(),
                }
            })
            .collect();
        Some(UdajeSbr { hlavicka: None, vazba: *vazba, kanaly })
    }

    fn reset(&mut self) {
        self.posledne = None;
        for k in &mut self.kanaly {
            k.reset_hlavicky();
        }
        if !super::varianty::reset_zachova_obalky() {
            for s in &mut self.stav {
                s.vynuluj();
            }
        }
    }

    /// Prečíta `sbr_extension_data` (za 4-bitovým `extension_type`); `cpe` podľa prvku, ku ktorému patrí. Pri chybe
    /// sa údaje rámca zahodia (rámec sa len prevzorkuje) a chyba sa vráti volajúcemu na štatistiku.
    pub fn citaj(&mut self, b: &mut Bity, crc: bool) -> Vysledok<()> {
        self.udaje = None;
        self.posledny_reset = false;
        self.posledne_ps = None;
        let hlavicka = citaj_zaciatok(b, crc)?;
        if let Some(h) = hlavicka {
            let reset = self.hlavicka.is_none_or(|p| h.vyzaduje_reset(&p));
            self.posledny_reset = reset;
            if reset {
                self.nastroje = postav_nastroje(&h, self.fs).ok();
                self.reset();
            } else if let (Some(n), Some(p)) = (self.nastroje.as_mut(), self.hlavicka)
                && p.limiter_bands != h.limiter_bands
            {
                n.obmedzovac = frekvencie::obmedzovac(&n.tabulky, &n.zaplaty, h.limiter_bands);
            }
            self.hlavicka = Some(h);
        }
        let (Some(h), Some(n)) = (self.hlavicka, self.nastroje.as_ref()) else {
            return Ok(());
        };
        let t = &n.tabulky;
        let rozmery =
            Rozmery { n_low: t.nizke.len() - 1, n_high: t.vysoke.len() - 1, nq: t.sumove.len() - 1 };
        let ps_stav = self.ps.as_mut().map(|p| &mut p.syntax);
        let (vazba, kanaly, ps) = citaj_data(b, self.kanaly.len() == 2, h.amp_res, &rozmery, ps_stav)?;
        if let (Some(p), Some(r)) = (self.ps.as_mut(), ps) {
            self.posledne_ps = Some([r.pasiem_34, r.ipd_opd, r.jemna, r.rb]);
            p.ramec = Some(r);
            self.ramcov_s_ps += 1;
        }
        if kanaly.len() != self.kanaly.len() {
            return Ok(());
        }
        self.udaje = Some(UdajeSbr { hlavicka, vazba, kanaly });
        self.ramcov_s_udajmi += 1;
        Ok(())
    }

    /// Spracuje rámec: `jadra[ch]` = 1024 vzoriek jadra, `vystupy[ch]` = 2048 vzoriek.
    pub fn spracuj(&mut self, jadra: &[&[f32]], vystupy: &mut [&mut [f32]]) {
        let mut udaje = self.udaje.take();
        if udaje.is_none() {
            udaje = self.zakrytie();
            if udaje.is_some() {
                self.ramcov_zakrytych += 1;
            }
        }
        if let Some(u) = &udaje {
            self.posledne = Some((
                u.vazba,
                u.kanaly.iter().map(|k| (*k.mriezka.t_e.last().unwrap_or(&16), k.invf.clone())).collect(),
            ));
        }
        let (Some(u), Some(h), Some(n)) = (udaje.as_ref(), self.hlavicka, self.nastroje.as_ref()) else {
            for (ch, (k, j)) in self.kanaly.iter_mut().zip(jadra).enumerate() {
                k.priprav(j, None);
                Self::vystup(k, self.ps.as_deref_mut(), ch, vystupy);
            }
            return;
        };
        let t = &n.tabulky;
        // 1. celočíselné obálky a šum po kanáloch
        let mut e_int = Vec::with_capacity(u.kanaly.len());
        let mut q_int = Vec::with_capacity(u.kanaly.len());
        for (ch, k) in u.kanaly.iter().enumerate() {
            let vyvazenie = u.vazba && ch == 1;
            e_int.push(dekoduj_obalky(&mut self.stav[ch], t, &k.obalky, vyvazenie));
            q_int.push(dekoduj_sum(&mut self.stav[ch], t, &k.sum, vyvazenie));
        }
        // 2. dekvantizácia (pri väzbe z úrovne a vyváženia)
        let mut energie: Vec<Vec<Vec<f32>>> = Vec::with_capacity(u.kanaly.len());
        let mut sumy: Vec<Vec<Vec<f32>>> = Vec::with_capacity(u.kanaly.len());
        for (ch, k) in u.kanaly.iter().enumerate() {
            let amp = h.amp_res && !k.mriezka.amp_res_0;
            if u.vazba {
                let vyber = |(l, p): (f32, f32)| if ch == 0 { l } else { p };
                energie.push(
                    e_int[0]
                        .iter()
                        .zip(&e_int[1])
                        .map(|(a, b)| {
                            a.iter().zip(b).map(|(&x, &y)| vyber(energia_vazby(x, y, amp))).collect()
                        })
                        .collect(),
                );
                sumy.push(
                    q_int[0]
                        .iter()
                        .zip(&q_int[1])
                        .map(|(a, b)| a.iter().zip(b).map(|(&x, &y)| vyber(pomer_sumu_vazby(x, y))).collect())
                        .collect(),
                );
            } else {
                energie.push(
                    e_int[ch].iter().map(|o| o.iter().map(|&e| energia_obalky(e, amp)).collect()).collect(),
                );
                sumy.push(q_int[ch].iter().map(|o| o.iter().map(|&q| pomer_sumu(q)).collect()).collect());
            }
        }
        // 3. kanály
        let nastavenia = Nastavenia {
            zisk_obmedzovaca: h.limiter_gains,
            interpolacia: h.interpol_freq,
            vyhladzovanie: !h.smoothing_mode,
        };
        for (ch, (kanal, j)) in self.kanaly.iter_mut().zip(jadra).enumerate() {
            let k = &u.kanaly[ch];
            let mriezka = Mriezka {
                t_e: k.mriezka.t_e.clone(),
                vysoke: k.mriezka.vysoke.clone(),
                t_q: k.mriezka.t_q.clone(),
                l_a: k.mriezka.l_a,
            };
            let ramec = RamecSbr {
                tabulky: t,
                zaplaty: &n.zaplaty,
                obmedzovac: &n.obmedzovac,
                k0: n.k0,
                mriezka: &mriezka,
                energie: &energie[ch],
                sum: &sumy[ch],
                invf: &k.invf,
                sinusy: &k.sinusy,
                nastavenia,
            };
            kanal.priprav(j, Some(&ramec));
            Self::vystup(kanal, self.ps.as_deref_mut(), ch, vystupy);
        }
    }

    /// Syntéza kanála `ch`; pri PS (mono prvok) stereo do `vystupy[0]` a `vystupy[1]`.
    fn vystup(kanal: &mut KanalSbr, ps: Option<&mut StavStereo>, ch: usize, vystupy: &mut [&mut [f32]]) {
        match ps {
            Some(p) if vystupy.len() >= 2 => {
                let dopredu = kanal.dopredu::<3>();
                let ramec = p.ramec.take();
                p.stereo.spracuj(kanal.vstup_syntezy(), &dopredu, ramec.as_ref(), &mut p.lavy, &mut p.pravy);
                let lavy = std::mem::take(&mut p.lavy);
                kanal.syntetizuj(&lavy, vystupy[0]);
                p.lavy = lavy;
                if vystupy[1].len() == 32 * p.pravy.len() {
                    let s = p.synteza32.get_or_insert_with(|| Box::new(SyntezaQmf32::nova()));
                    for (l, r) in p.pravy.iter().enumerate() {
                        s.podvzorok(r, &mut vystupy[1][32 * l..32 * l + 32]);
                    }
                } else {
                    for (l, r) in p.pravy.iter().enumerate() {
                        p.synteza.podvzorok(r, &mut vystupy[1][64 * l..64 * l + 64]);
                    }
                }
            }
            _ => {
                let x = kanal.vstup_syntezy().to_vec();
                kanal.syntetizuj(&x, vystupy[ch]);
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::tabulky::sbr::{kniha_obalky, kniha_sumu};

    #[derive(Default)]
    struct Zapis {
        d: Vec<u8>,
        n: usize,
    }

    impl Zapis {
        fn bity(&mut self, hodnota: u32, pocet: u32) {
            for i in (0..pocet).rev() {
                if self.n.is_multiple_of(8) {
                    self.d.push(0);
                }
                if (hodnota >> i) & 1 == 1 {
                    *self.d.last_mut().unwrap() |= 0x80 >> (self.n % 8);
                }
                self.n += 1;
            }
        }
    }

    fn hlavicka() -> HlavickaSbr {
        HlavickaSbr {
            amp_res: true,
            start_freq: 5,
            stop_freq: 9,
            xover_band: 0,
            freq_scale: 2,
            alter_scale: true,
            noise_bands: 2,
            limiter_bands: 2,
            limiter_gains: 2,
            interpol_freq: true,
            smoothing_mode: true,
        }
    }

    /// Zakrytie: po platných rámcoch chýbajúce údaje dajú vysoké pásmo ďalej (obálka sa krokuje k nule).
    #[test]
    fn zakrytie_chybneho_ramca() {
        let fs = 44_100;
        let mut p = PrvokSbr::novy(fs, 1);
        p.hlavicka = Some(hlavicka());
        p.nastroje = postav_nastroje(&hlavicka(), fs).ok();
        assert!(p.zakrytie().is_none(), "bez predošlého platného rámca sa nezakrýva");
        let t = p.nastroje.as_ref().unwrap().tabulky.clone();
        p.posledne = Some((false, vec![(18, vec![2; t.sumove.len() - 1])]));
        p.stav[0].obalka = vec![5; t.vysoke.len() - 1];
        p.stav[0].vysoke = true;
        let u = p.zakrytie().unwrap();
        let k = &u.kanaly[0];
        assert_eq!((k.mriezka.t_e.clone(), k.mriezka.t_q.clone()), (vec![2, 16], vec![2, 16]));
        assert!(
            k.obalky[0].v_case && k.obalky[0].hodnoty.iter().all(|&d| d == -2),
            "amp_res 1 → krok 2 nadol"
        );
        assert_eq!(k.invf, vec![2; t.sumove.len() - 1]);
        // spracovanie bez údajov použije zakrytie
        let jadro = vec![0.1f32; 1024];
        let mut v = vec![0f32; 2048];
        p.spracuj(&[&jadro], &mut [&mut v]);
        assert_eq!(p.ramcov_zakrytych, 1);
        assert!(v.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn nastroje_pre_bezne_frekvencie() {
        for fs in [32_000, 44_100, 48_000] {
            let n = postav_nastroje(&hlavicka(), fs).unwrap();
            assert!(n.tabulky.kx <= 32 && n.tabulky.m > 0 && n.tabulky.m <= max_kanalov(fs), "Fs {fs}");
        }
        assert!(postav_nastroje(&hlavicka(), 40_000).is_err(), "N5203 nemá posuny pre 40 kHz");
        assert_eq!((max_kanalov(32_000), max_kanalov(44_100), max_kanalov(48_000)), (48, 35, 32));
    }

    /// Celá cesta: hlavička + údaje SCE (jedna obálka, frekvenčné rozdiely) → vysoké pásmo s energiou.
    #[test]
    fn hlavicka_udaje_a_spracovanie() {
        let fs = 44_100;
        let h = hlavicka();
        let n = postav_nastroje(&h, fs).unwrap();
        let (n_high, nq) = (n.tabulky.vysoke.len() - 1, n.tabulky.sumove.len() - 1);
        let zapis_ramec = |z: &mut Zapis, s_hlavickou: bool| {
            z.bity(s_hlavickou as u32, 1);
            if s_hlavickou {
                z.bity(1, 1);
                z.bity(5, 4);
                z.bity(9, 4);
                z.bity(0, 3);
                z.bity(0, 2);
                z.bity(0, 1);
                z.bity(0, 1);
            }
            z.bity(0, 1); // data_extra
            z.bity(0, 2); // FIXFIX
            z.bity(1, 2); // 2 obálky
            z.bity(1, 1); // vysoké
            z.bity(0, 2); // df_env
            z.bity(0, 2); // df_noise
            for _ in 0..nq {
                z.bity(2, 2);
            }
            let k = kniha_obalky(false, false, true);
            for _ in 0..2 {
                z.bity(12, 6); // prvá hodnota (amp_res 1 → 6 bitov): E = 12 → 64·2^12
                for _ in 1..n_high {
                    let (d, s) = k.kody[k.lav as usize];
                    z.bity(s, u32::from(d));
                }
            }
            let ks = kniha_sumu(false, false);
            for _ in 0..2 {
                z.bity(8, 5);
                for _ in 1..nq {
                    let (d, s) = ks.kody[ks.lav as usize];
                    z.bity(s, u32::from(d));
                }
            }
            z.bity(0, 1); // bez sínusoviek
            z.bity(0, 1); // bez rozšírení
        };
        let mut p = PrvokSbr::novy(fs, 1);
        let mut s = 9u32;
        let jadro: Vec<f32> = (0..1024 * 6)
            .map(|_| {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((s >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 0.3
            })
            .collect();
        let mut vystup = vec![0f32; 2048 * 6];
        for r in 0..6 {
            let mut z = Zapis::default();
            zapis_ramec(&mut z, r == 0);
            p.citaj(&mut Bity::nove(&z.d), false).unwrap();
            let (j, v) = (&jadro[1024 * r..1024 * r + 1024], &mut vystup[2048 * r..2048 * r + 2048]);
            p.spracuj(&[j], &mut [v]);
        }
        assert_eq!(p.ramcov_s_udajmi, 6);
        assert!(vystup.iter().all(|v| v.is_finite()));
        // porovnanie s cestou bez SBR: rozdiel = vysoké pásmo
        let mut bez = PrvokSbr::novy(fs, 1);
        let mut zaklad = vec![0f32; 2048 * 6];
        for r in 0..6 {
            let (j, v) = (&jadro[1024 * r..1024 * r + 1024], &mut zaklad[2048 * r..2048 * r + 2048]);
            bez.spracuj(&[j], &mut [v]);
        }
        let rozdiel: f64 = vystup.iter().zip(&zaklad).skip(4096).map(|(a, b)| f64::from(a - b).powi(2)).sum();
        assert!(rozdiel > 0.0, "vysoké pásmo chýba");
        // rámec bez hlavičky pred prvou hlavičkou: údaje sa nečítajú, len prevzorkovanie
        let mut p2 = PrvokSbr::novy(fs, 1);
        let mut z = Zapis::default();
        zapis_ramec(&mut z, false);
        p2.citaj(&mut Bity::nove(&z.d), false).unwrap();
        assert_eq!(p2.ramcov_s_udajmi, 0);
    }
}

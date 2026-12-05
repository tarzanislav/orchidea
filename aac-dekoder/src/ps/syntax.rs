//! **Syntax `ps_data`** – SP-040428 tab. 8.1 (výťah kap. 12.2–12.3): hlavička (IID, ICC, rozšírenie), trieda rámca,
//! počet obálok a ich hranice, IID a ICC Huffmanom s rozdielmi v čase alebo vo frekvencii. Rozšírenie (IPD/OPD)
//! sa preskočí – základná úroveň ho ignoruje.
//!
//! Parametre sa vracajú ako indexy mriežok v 20 pásmach: 10 parametrov sa zdvojí (tab. 8.19). **[H]** 34 pásiem
//! (tab. 8.20) zatiaľ nie – rámec s 34 parametrami sa hlási ako nepodporovaný a stereo podrží posledné hodnoty.

use crate::bity::Bity;
use crate::tabulky::ps::{BITY_HRANICE, POCET_ICC_PAR, POCET_IID_PAR, POCET_OBALOK, kniha_icc, kniha_iid};
use orchidea_jadro::{Chyba, Vysledok};

/// Počet stereo pásiem základnej úrovne.
pub const PASIEM: usize = 20;
/// Podvzorkov QMF v rámci 1024 (`numQMFSlots`).
pub const PODVZORKOV: usize = 32;

fn chyba(t: &str) -> Chyba {
    Chyba::PoskodeneData(format!("PS: {t}"))
}

/// Stav medzi rámcami: posledná konfigurácia hlavičky a posledné parametre (pre rozdiely v čase).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StavPs {
    /// prišla aspoň jedna hlavička (`enable_ps_header = 1`) – dovtedy mono v oboch kanáloch (Cor 1 8.6.5.1)
    pub hlavicka: bool,
    pub iid: bool,
    pub iid_mode: u8,
    pub icc: bool,
    pub icc_mode: u8,
    pub rozsirenie: bool,
    /// posledné indexy IID a ICC v rozlíšení toku (10, 20 alebo 34 parametrov) – pre rozdiely v čase; prázdne =
    /// predchodca nie je (rozdiely voči indexu 0)
    pub posledne_iid: Vec<i8>,
    pub posledne_icc: Vec<i8>,
}

/// Parametre jedného rámca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RamecPs {
    /// pozície obálok `n_e` v podvzorkoch (prázdne = žiadne nové parametre, platia posledné)
    pub pozicie: Vec<usize>,
    /// IID indexy po obálkach (20 pásiem)
    pub iid: Vec<[i8; PASIEM]>,
    /// ICC indexy po obálkach (20 pásiem)
    pub icc: Vec<[i8; PASIEM]>,
    /// jemná mriežka IID (`iid_mode` 3–5)
    pub jemna: bool,
    /// miešanie Rb (`icc_mode` 3–5), inak Ra
    pub rb: bool,
    /// rámec mal 34 parametrov (prevedené na 20 podľa SP tab. 8.20)
    pub pasiem_34: bool,
    /// rozšírenie v0 so zapnutými IPD/OPD (základná úroveň ich ignoruje – len štatistika)
    pub ipd_opd: bool,
}

/// Rozdiely jednej obálky → indexy (`v_case`: k predošlej obálke, inak kumulatívne vo frekvencii).
fn dekoduj_rozdiely(d: &[i32], v_case: bool, pred: &[i8], od: i32, po: i32) -> Vysledok<Vec<i8>> {
    let mut v = Vec::with_capacity(d.len());
    let mut s = 0i32;
    for (b, &x) in d.iter().enumerate() {
        let hodnota = if v_case { i32::from(pred.get(b).copied().unwrap_or(0)) + x } else { s + x };
        s = hodnota;
        if !(od..=po).contains(&hodnota) {
            return Err(chyba("index parametra mimo mriežky"));
        }
        v.push(hodnota as i8);
    }
    Ok(v)
}

/// Rozšíri parametre na 20 pásiem: 10 → zdvojenie (tab. 8.19), 20 ostáva.
fn na_20(v: &[i8]) -> [i8; PASIEM] {
    let mut a = [0i8; PASIEM];
    match v.len() {
        10 => {
            for (i, x) in a.iter_mut().enumerate() {
                *x = v[i / 2];
            }
        }
        20 => a.copy_from_slice(v),
        34 => {
            // SP tab. 8.20 (výťah kap. 12.8): priemery celočíselných indexov pred dekvantizáciou, delenie ako v ANSI-C
            // (odrezaním k nule; variant: nadol – super::super::sbr::varianty)
            let i = |k: usize| i32::from(v[k]);
            let nadol = crate::sbr::varianty::ps_34_nadol();
            let d = |x: i32, n: i32| if nadol { x.div_euclid(n) } else { x / n };
            let t = [
                d(2 * i(0) + i(1), 3),
                d(i(1) + 2 * i(2), 3),
                d(2 * i(3) + i(4), 3),
                d(i(4) + 2 * i(5), 3),
                d(i(6) + i(7), 2),
                d(i(8) + i(9), 2),
                i(10),
                i(11),
                d(i(12) + i(13), 2),
                d(i(14) + i(15), 2),
                i(16),
                i(17),
                i(18),
                i(19),
                d(i(20) + i(21), 2),
                d(i(22) + i(23), 2),
                d(i(24) + i(25), 2),
                d(i(26) + i(27), 2),
                d(i(28) + i(29) + i(30) + i(31), 4),
                d(i(32) + i(33), 2),
            ];
            for (a, x) in a.iter_mut().zip(t) {
                *a = x as i8;
            }
        }
        _ => {}
    }
    a
}

/// Prečíta `ps_data` a vráti parametre rámca; `stav` sa aktualizuje.
pub fn citaj_ps(b: &mut Bity, stav: &mut StavPs) -> Vysledok<RamecPs> {
    if b.bit()? {
        stav.hlavicka = true;
        stav.iid = b.bit()?;
        if stav.iid {
            stav.iid_mode = b.citaj(3)? as u8;
        }
        stav.icc = b.bit()?;
        if stav.icc {
            stav.icc_mode = b.citaj(3)? as u8;
        }
        stav.rozsirenie = b.bit()?;
    }
    if stav.iid_mode > 5 || stav.icc_mode > 5 {
        return Err(chyba("vyhradený režim IID/ICC"));
    }
    let trieda = b.citaj(1)? as usize;
    let obalok = usize::from(POCET_OBALOK[trieda][b.citaj(2)? as usize]);
    let mut pozicie = Vec::with_capacity(obalok);
    if trieda == 1 {
        for _ in 0..obalok {
            pozicie.push(b.citaj(BITY_HRANICE)? as usize);
        }
        if pozicie.windows(2).any(|w| w[1] <= w[0]) || pozicie.last().is_some_and(|&p| p >= PODVZORKOV) {
            return Err(chyba("hranice obálok nerastú"));
        }
    } else {
        for e in 0..obalok {
            pozicie.push(PODVZORKOV * (e + 1) / obalok - 1);
        }
    }
    let jemna = stav.iid_mode >= 3;
    let n_iid = usize::from(POCET_IID_PAR[usize::from(stav.iid_mode)]);
    let n_icc = usize::from(POCET_ICC_PAR[usize::from(stav.icc_mode)]);
    let pasiem_34 = (stav.iid && n_iid == 34) || (stav.icc && n_icc == 34);
    let (iid_od, iid_po) = if jemna { (-15, 15) } else { (-7, 7) };
    let mut iid_obalky = Vec::with_capacity(obalok);
    let mut icc_obalky = Vec::with_capacity(obalok);
    // IID (najprv všetky obálky), potom ICC
    // predchodca v tom istom rozlíšení (pri zmene režimu musí byť rozdiel vo frekvencii), inak indexy 0
    let mut pred_iid: Vec<i8> =
        if stav.posledne_iid.len() == n_iid { stav.posledne_iid.clone() } else { vec![0; n_iid] };
    if stav.iid {
        for _ in 0..obalok {
            let v_case = b.bit()?;
            let kniha = kniha_iid(v_case, jemna);
            let d = (0..n_iid).map(|_| kniha.citaj(b)).collect::<Vysledok<Vec<i32>>>()?;
            let v = dekoduj_rozdiely(&d, v_case, &pred_iid, iid_od, iid_po)?;
            iid_obalky.push(v.clone());
            pred_iid = v;
        }
    }
    let mut pred_icc: Vec<i8> =
        if stav.posledne_icc.len() == n_icc { stav.posledne_icc.clone() } else { vec![0; n_icc] };
    if stav.icc {
        for _ in 0..obalok {
            let v_case = b.bit()?;
            let kniha = kniha_icc(v_case);
            let d = (0..n_icc).map(|_| kniha.citaj(b)).collect::<Vysledok<Vec<i32>>>()?;
            let v = dekoduj_rozdiely(&d, v_case, &pred_icc, 0, 7)?;
            icc_obalky.push(v.clone());
            pred_icc = v;
        }
    }
    let mut ipd_opd = false;
    if stav.rozsirenie {
        let mut bajtov = b.citaj(4)? as usize;
        if bajtov == 15 {
            bajtov += b.citaj(8)? as usize;
        }
        // ps_extension_id 2 bity; pri 0 (v0) enable_ipdopd 1 bit – zvyšok sa preskočí
        let mut zvysok = 8 * bajtov;
        if zvysok >= 3 {
            let id = b.citaj(2)?;
            zvysok -= 2;
            if id == 0 {
                ipd_opd = b.bit()?;
                zvysok -= 1;
            }
        }
        b.preskoc(zvysok)?;
    }
    let mut ramec = RamecPs {
        pozicie,
        iid: Vec::new(),
        icc: Vec::new(),
        jemna,
        rb: stav.icc_mode >= 3,
        pasiem_34,
        ipd_opd,
    };
    for e in 0..obalok {
        let iid = if stav.iid { na_20(&iid_obalky[e]) } else { [0; PASIEM] };
        let icc = if stav.icc { na_20(&icc_obalky[e]) } else { [0; PASIEM] };
        ramec.iid.push(iid);
        ramec.icc.push(icc);
    }
    if obalok > 0 {
        stav.posledne_iid = if stav.iid { pred_iid } else { Vec::new() };
        stav.posledne_icc = if stav.icc { pred_icc } else { Vec::new() };
    }
    Ok(ramec)
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// 34 → 20 podľa SP tab. 8.20: vážené priemery, delenie odrezaním k nule (aj záporné), 10 → 20 zdvojením.
    #[test]
    fn prevod_34_na_20() {
        let mut v = [0i8; 34];
        for (k, x) in v.iter_mut().enumerate() {
            *x = k as i8 - 17;
        }
        let a = na_20(&v);
        // (2·(−17) + (−16))/3 = −50/3 → −16; (−16 + 2·(−15))/3 = −46/3 → −15; i10 = −7; (i28..i31)/4 = 50/4 → 12
        assert_eq!((a[0], a[1], a[6], a[18], a[19]), (-16, -15, -7, 12, 15));
        let b = na_20(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
        assert_eq!(&b[..4], &[1, 1, 2, 2]);
    }
    use crate::tabulky::ps::KnihaPs;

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
        fn kod(&mut self, k: &KnihaPs, hodnota: i32) {
            let (d, s) = k.kody[(hodnota - k.od) as usize];
            self.bity(s, u32::from(d));
        }
    }

    #[test]
    fn hlavicka_obalky_rozdiely() {
        // hlavička: IID režim 1 (20, hrubá), ICC režim 0 (10, Ra), bez rozšírenia; trieda 0, 2 obálky
        let mut z = Zapis::default();
        z.bity(1, 1);
        z.bity(1, 1);
        z.bity(1, 3);
        z.bity(1, 1);
        z.bity(0, 3);
        z.bity(0, 1);
        z.bity(0, 1);
        z.bity(2, 2); // 2 obálky
        // IID obálka 0: frekvenčne +1, potom 0 → všetky 1; obálka 1: v čase +1 → 2
        z.bity(0, 1);
        z.kod(kniha_iid(false, false), 1);
        for _ in 1..20 {
            z.kod(kniha_iid(false, false), 0);
        }
        z.bity(1, 1);
        for _ in 0..20 {
            z.kod(kniha_iid(true, false), 1);
        }
        // ICC (10 parametrov): obálka 0 frekvenčne 0..9 striedavo, obálka 1 v čase 0
        z.bity(0, 1);
        for i in 0..10 {
            z.kod(kniha_icc(false), if i == 0 { 3 } else { 0 });
        }
        z.bity(1, 1);
        for _ in 0..10 {
            z.kod(kniha_icc(true), 0);
        }
        let mut st = StavPs::default();
        let r = citaj_ps(&mut Bity::nove(&z.d), &mut st).unwrap();
        assert_eq!(r.pozicie, vec![15, 31]);
        assert_eq!(r.iid[0], [1; 20]);
        assert_eq!(r.iid[1], [2; 20]);
        assert_eq!(r.icc[0], [3; 20], "10 parametrov zdvojených");
        assert_eq!(r.icc[1], [3; 20]);
        assert!(!r.jemna && !r.rb && !r.pasiem_34 && st.hlavicka);
        assert_eq!(st.posledne_iid, vec![2; 20]);
        // ďalší rámec bez hlavičky: trieda 1, 1 obálka na pozícii 20, IID v čase −2 → 0
        let mut z = Zapis::default();
        z.bity(0, 1);
        z.bity(1, 1);
        z.bity(0, 2); // POCET_OBALOK[1][0] = 1
        z.bity(20, 5);
        z.bity(1, 1);
        for _ in 0..20 {
            z.kod(kniha_iid(true, false), -2);
        }
        z.bity(1, 1);
        for _ in 0..10 {
            z.kod(kniha_icc(true), 1);
        }
        let r = citaj_ps(&mut Bity::nove(&z.d), &mut st).unwrap();
        assert_eq!((r.pozicie.clone(), r.iid[0], r.icc[0]), (vec![20], [0; 20], [4; 20]));
        // index mimo mriežky → chyba
        let mut z = Zapis::default();
        z.bity(0, 1);
        z.bity(0, 1);
        z.bity(1, 2);
        z.bity(0, 1);
        z.kod(kniha_iid(false, false), 8);
        for _ in 1..20 {
            z.kod(kniha_iid(false, false), 0);
        }
        assert!(citaj_ps(&mut Bity::nove(&z.d), &mut st).is_err());
    }
}

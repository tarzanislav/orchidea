//! **Syntax MPEG-SBR** – WG11 N5203 tab. 2–12 (výťah kap. 16.2): `sbr_extension_data` vo výplňovom prvku
//! (`EXT_SBR_DATA` 13, `EXT_SBR_DATA_CRC` 14), `sbr_header` s predvolenými hodnotami, `sbr_single_channel_element`,
//! `sbr_channel_pair_element`, `sbr_grid` (2-bitové hranice), `sbr_dtdf`, `invf_mode` za šumové pásmo,
//! `sbr_envelope`, `sbr_noise`, `sinusoidal_coding`. Výsledok sú prečítané hodnoty (rozdiely obálok a šumu);
//! dekódovanie a dekvantizácia sú v [`super::obalky`].
//!
//! Podľa konečného Amd 1 sa `bs_samplerate_mode` (len v návrhu N5203) nečíta. V rozšírených údajoch
//! (`bs_extended_data`) sa pri SCE prečíta PS (`bs_extension_id = 2`, SP príloha 8.A), ostatné sa preskočia. [!][H] Pri väzbe sa mriežka a `invf_mode` kanála 1 preberú z kanála 0 (N5203 to
//! nepíše, `sbr_dtdf(1)` to potrebuje).

use super::obalky::Rozdiely;
use crate::bity::Bity;
use crate::ps::syntax::{RamecPs, StavPs, citaj_ps};
use crate::tabulky::sbr::{
    BITY_PRVEHO_SUMU, BITY_PRVEJ_OBALKY, CASOVE_USEKY_1024, MAX_OBALOK, kniha_obalky, kniha_sumu,
};
use orchidea_jadro::{Chyba, Vysledok};

/// Typy rozšírenia vo výplňovom prvku (N5203 tab. 4.59).
pub const EXT_SBR_DATA: u32 = 13;
pub const EXT_SBR_DATA_CRC: u32 = 14;

fn chyba(t: &str) -> Chyba {
    Chyba::PoskodeneData(format!("SBR: {t}"))
}

/// Hlavička SBR (`sbr_header`) s doplnenými predvolenými hodnotami (N5203 tab. 15–21).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HlavickaSbr {
    pub amp_res: bool,
    pub start_freq: u8,
    pub stop_freq: u8,
    pub xover_band: u8,
    pub freq_scale: u8,
    pub alter_scale: bool,
    pub noise_bands: u8,
    pub limiter_bands: u8,
    pub limiter_gains: u8,
    pub interpol_freq: bool,
    /// `bs_smoothing_mode` (1 = bez vyhladenia)
    pub smoothing_mode: bool,
}

impl HlavickaSbr {
    /// Zmena polí, ktoré spúšťajú reset (N5203 kap. 5.3.1): štart, koniec, `freq_scale`, `alter_scale`,
    /// `xover_band`, `noise_bands`.
    pub fn vyzaduje_reset(&self, pred: &HlavickaSbr) -> bool {
        (
            self.start_freq,
            self.stop_freq,
            self.freq_scale,
            self.alter_scale,
            self.xover_band,
            self.noise_bands,
        ) != (
            pred.start_freq,
            pred.stop_freq,
            pred.freq_scale,
            pred.alter_scale,
            pred.xover_band,
            pred.noise_bands,
        )
    }
}

/// `sbr_header` – chýbajúce voliteľné časti dostanú predvolené hodnoty (nie predošlé; Cor 1 tab. 4.55A).
pub fn citaj_hlavicku(b: &mut Bity) -> Vysledok<HlavickaSbr> {
    let amp_res = b.bit()?;
    let start_freq = b.citaj(4)? as u8;
    let stop_freq = b.citaj(4)? as u8;
    let xover_band = b.citaj(3)? as u8;
    b.citaj(2)?; // bs_reserved_bits_hdr
    let extra_1 = b.bit()?;
    let extra_2 = b.bit()?;
    let (freq_scale, alter_scale, noise_bands) =
        if extra_1 { (b.citaj(2)? as u8, b.bit()?, b.citaj(2)? as u8) } else { (2, true, 2) };
    let (limiter_bands, limiter_gains, interpol_freq, smoothing_mode) =
        if extra_2 { (b.citaj(2)? as u8, b.citaj(2)? as u8, b.bit()?, b.bit()?) } else { (2, 2, true, true) };
    Ok(HlavickaSbr {
        amp_res,
        start_freq,
        stop_freq,
        xover_band,
        freq_scale,
        alter_scale,
        noise_bands,
        limiter_bands,
        limiter_gains,
        interpol_freq,
        smoothing_mode,
    })
}

/// Mriežka jedného kanála (`sbr_grid`) – hranice v časových úsekoch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MriezkaToku {
    /// `bs_frame_class`: FIXFIX 0, FIXVAR 1, VARFIX 2, VARVAR 3 (N5203 tab. 27)
    pub trieda: u8,
    pub t_e: Vec<usize>,
    /// `freq_res` po obálkach (`true` = vysoké)
    pub vysoke: Vec<bool>,
    pub t_q: Vec<usize>,
    /// prechodová obálka `lA` (môže byť aj `LE` – vtedy platí až pre ďalší rámec ako `lAPrev`)
    pub l_a: Option<usize>,
    /// FIXFIX s jednou obálkou vynúti `bs_amp_res = 0` pre obálky rámca
    pub amp_res_0: bool,
}

/// Bitov pre `bs_pointer`: `⌈log2(n)⌉`.
fn bity_ukazovatela(n: usize) -> u32 {
    usize::BITS - (n.max(1) - 1).leading_zeros()
}

/// `sbr_grid` (N5203 tab. 7; mriežka kap. 16.4 s opravou koncových hraníc `LE − nRelTrail ≤ l < LE`).
pub fn citaj_mriezku(b: &mut Bity) -> Vysledok<MriezkaToku> {
    let n = CASOVE_USEKY_1024;
    let trieda = b.citaj(2)? as u8;
    let (mut abs_lead, mut abs_trail) = (0usize, n);
    let (mut rel_lead, mut rel_trail): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    let mut ukazovatel = 0usize;
    let mut amp_res_0 = false;
    let le;
    let mut vysoke;
    let rel = |b: &mut Bity| -> Vysledok<usize> { Ok(2 * b.citaj(2)? as usize + 2) };
    match trieda {
        0 => {
            le = 1usize << b.citaj(2)?;
            if le > MAX_OBALOK {
                return Err(chyba("FIXFIX s viac ako 5 obálkami"));
            }
            amp_res_0 = le == 1;
            vysoke = vec![b.bit()?; le];
            rel_lead = vec![n / le; le - 1];
        }
        1 => {
            abs_trail = b.citaj(2)? as usize + n;
            let num_rel = b.citaj(2)? as usize;
            le = num_rel + 1;
            for _ in 0..num_rel {
                rel_trail.push(rel(b)?);
            }
            ukazovatel = b.citaj(bity_ukazovatela(le + 1))? as usize;
            vysoke = vec![false; le];
            for i in (0..le).rev() {
                vysoke[i] = b.bit()?;
            }
        }
        2 => {
            abs_lead = b.citaj(2)? as usize;
            let num_rel = b.citaj(2)? as usize;
            le = num_rel + 1;
            for _ in 0..num_rel {
                rel_lead.push(rel(b)?);
            }
            ukazovatel = b.citaj(bity_ukazovatela(le + 1))? as usize;
            vysoke = Vec::with_capacity(le);
            for _ in 0..le {
                vysoke.push(b.bit()?);
            }
        }
        _ => {
            abs_lead = b.citaj(2)? as usize;
            abs_trail = b.citaj(2)? as usize + n;
            let n0 = b.citaj(2)? as usize;
            let n1 = b.citaj(2)? as usize;
            le = n0 + n1 + 1;
            if le > MAX_OBALOK {
                return Err(chyba("VARVAR s viac ako 5 obálkami"));
            }
            for _ in 0..n0 {
                rel_lead.push(rel(b)?);
            }
            for _ in 0..n1 {
                rel_trail.push(rel(b)?);
            }
            ukazovatel = b.citaj(bity_ukazovatela(n0 + n1 + 2))? as usize;
            vysoke = Vec::with_capacity(le);
            for _ in 0..le {
                vysoke.push(b.bit()?);
            }
        }
    }
    // hranice obálok
    let mut t_e = vec![0usize; le + 1];
    t_e[0] = abs_lead;
    t_e[le] = abs_trail;
    for l in 1..=rel_lead.len() {
        t_e[l] = t_e[l - 1] + rel_lead[l - 1];
    }
    for l in le - rel_trail.len()..le {
        let s: usize = rel_trail[..le - l].iter().sum();
        t_e[l] = abs_trail.checked_sub(s).ok_or_else(|| chyba("záporná hranica obálky"))?;
    }
    if t_e.windows(2).any(|w| w[1] <= w[0]) || t_e[0] > 3 || !(16..=19).contains(&t_e[le]) {
        return Err(chyba("hranice obálok nerastú alebo sú mimo rozsah"));
    }
    // stredná hranica (tab. 30/31) a lA (tab. 32)
    let stred = match trieda {
        0 => le / 2,
        2 => match ukazovatel {
            0 => 1,
            1 => le - 1,
            p => p - 1,
        },
        _ => match ukazovatel {
            0 | 1 => le - 1,
            p => (le + 1).checked_sub(p).ok_or_else(|| chyba("bs_pointer mimo rozsah"))?,
        },
    };
    let l_a = match (trieda, ukazovatel) {
        (0, _) | (_, 0) => None,
        (2, 1) => None,
        (2, p) => Some(p - 1),
        (_, p) => Some((le + 1).checked_sub(p).ok_or_else(|| chyba("bs_pointer mimo rozsah"))?),
    };
    if l_a.is_some_and(|a| a > le) {
        return Err(chyba("lA za poslednou obálkou"));
    }
    let t_q = if le == 1 {
        vec![t_e[0], t_e[1]]
    } else {
        if stred == 0 || stred >= le {
            return Err(chyba("stredná hranica šumu mimo rozsah"));
        }
        vec![t_e[0], t_e[stred], t_e[le]]
    };
    Ok(MriezkaToku { trieda, t_e, vysoke, t_q, l_a, amp_res_0 })
}

/// Prečítané údaje jedného kanála v rámci.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KanalToku {
    pub mriezka: MriezkaToku,
    /// rozdiely obálok (`v_case` z `bs_df_env`)
    pub obalky: Vec<Rozdiely>,
    /// šumové prahy: (`v_case`, rozdiely)
    pub sum: Vec<(bool, Vec<i32>)>,
    /// `bs_invf_mode` po šumových pásmach
    pub invf: Vec<u8>,
    /// `bs_add_harmonic` po pásmach vysokého rozlíšenia (prázdne = bez sínusoviek)
    pub sinusy: Vec<bool>,
}

/// Údaje SBR jedného prvku (SCE alebo CPE) v rámci.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UdajeSbr {
    /// hlavička, ak bola v tomto rámci
    pub hlavicka: Option<HlavickaSbr>,
    /// väzba kanálov (CPE): kanál 1 nesie vyváženie
    pub vazba: bool,
    pub kanaly: Vec<KanalToku>,
}

/// Rozmery tabuliek potrebné na čítanie (z aktuálnej hlavičky): `NLow`, `NHigh`, `NQ`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rozmery {
    pub n_low: usize,
    pub n_high: usize,
    pub nq: usize,
}

fn citaj_dtdf(b: &mut Bity, m: &MriezkaToku) -> Vysledok<(Vec<bool>, Vec<bool>)> {
    let env = (0..m.vysoke.len()).map(|_| b.bit()).collect::<Vysledok<Vec<_>>>()?;
    let sum = (0..m.t_q.len() - 1).map(|_| b.bit()).collect::<Vysledok<Vec<_>>>()?;
    Ok((env, sum))
}

fn citaj_invf(b: &mut Bity, r: &Rozmery) -> Vysledok<Vec<u8>> {
    (0..r.nq).map(|_| Ok(b.citaj(2)? as u8)).collect()
}

fn citaj_obalky(
    b: &mut Bity,
    m: &MriezkaToku,
    df: &[bool],
    r: &Rozmery,
    vyvazenie: bool,
    amp_res: bool,
) -> Vysledok<Vec<Rozdiely>> {
    let amp_res = amp_res && !m.amp_res_0;
    let mut v = Vec::with_capacity(m.vysoke.len());
    for (l, &vysoke) in m.vysoke.iter().enumerate() {
        let n = if vysoke { r.n_high } else { r.n_low };
        let v_case = df[l];
        let kniha = kniha_obalky(v_case, vyvazenie, amp_res);
        let mut hodnoty = Vec::with_capacity(n);
        if v_case {
            for _ in 0..n {
                hodnoty.push(kniha.citaj(b)?);
            }
        } else if n > 0 {
            hodnoty.push(b.citaj(u32::from(BITY_PRVEJ_OBALKY[vyvazenie as usize][amp_res as usize]))? as i32);
            for _ in 1..n {
                hodnoty.push(kniha.citaj(b)?);
            }
        }
        v.push(Rozdiely { v_case, vysoke, hodnoty });
    }
    Ok(v)
}

fn citaj_sum(b: &mut Bity, df: &[bool], r: &Rozmery, vyvazenie: bool) -> Vysledok<Vec<(bool, Vec<i32>)>> {
    let mut v = Vec::with_capacity(df.len());
    for &v_case in df {
        let kniha = kniha_sumu(v_case, vyvazenie);
        let mut hodnoty = Vec::with_capacity(r.nq);
        if v_case {
            for _ in 0..r.nq {
                hodnoty.push(kniha.citaj(b)?);
            }
        } else if r.nq > 0 {
            hodnoty.push(b.citaj(u32::from(BITY_PRVEHO_SUMU))? as i32);
            for _ in 1..r.nq {
                hodnoty.push(kniha.citaj(b)?);
            }
        }
        v.push((v_case, hodnoty));
    }
    Ok(v)
}

fn citaj_sinusy(b: &mut Bity, r: &Rozmery) -> Vysledok<Vec<bool>> {
    if !b.bit()? {
        return Ok(Vec::new());
    }
    (0..r.n_high).map(|_| b.bit()).collect()
}

/// Id rozšírenia s parametrickým stereom (SP tab. 8.A.1).
pub const EXTENSION_ID_PS: u32 = 2;

/// `bs_extended_data`: pri `ps` sa prečíta prvé rozšírenie PS, ostatné rozšírenia a výplň sa preskočia.
fn citaj_rozsirenie(b: &mut Bity, ps: Option<&mut StavPs>) -> Vysledok<Option<RamecPs>> {
    if !b.bit()? {
        return Ok(None);
    }
    let mut bajtov = b.citaj(4)? as usize;
    if bajtov == 15 {
        bajtov += b.citaj(8)? as usize;
    }
    let (zaciatok, bitov) = (b.poloha(), 8 * bajtov);
    let mut vysledok = None;
    if let Some(stav) = ps
        && bitov > 7
        && b.citaj(2)? == EXTENSION_ID_PS
    {
        vysledok = Some(citaj_ps(b, stav)?);
        if b.poloha() - zaciatok > bitov {
            return Err(chyba("PS presahuje rozšírenie"));
        }
    }
    b.preskoc(bitov - (b.poloha() - zaciatok))?;
    Ok(vysledok)
}

/// Výsledok `sbr_data`: väzba, kanály a pri SCE parametre PS, ak boli v rozšírení.
pub type DataSbr = (bool, Vec<KanalToku>, Option<RamecPs>);

/// `sbr_data` pre SCE (`cpe = false`) alebo CPE. `rozmery` z hlavičky platnej pre tento rámec; `ps` = stav PS
/// (len pri SCE s povoleným PS).
pub fn citaj_data(
    b: &mut Bity,
    cpe: bool,
    amp_res: bool,
    rozmery: &Rozmery,
    ps: Option<&mut StavPs>,
) -> Vysledok<DataSbr> {
    let r = rozmery;
    if !cpe {
        if b.bit()? {
            b.citaj(4)?;
        }
        let m = citaj_mriezku(b)?;
        let (df_env, df_sum) = citaj_dtdf(b, &m)?;
        let invf = citaj_invf(b, r)?;
        let obalky = citaj_obalky(b, &m, &df_env, r, false, amp_res)?;
        let sum = citaj_sum(b, &df_sum, r, false)?;
        let sinusy = citaj_sinusy(b, r)?;
        let ps = citaj_rozsirenie(b, ps)?;
        return Ok((false, vec![KanalToku { mriezka: m, obalky, sum, invf, sinusy }], ps));
    }
    if b.bit()? {
        b.citaj(8)?;
    }
    let vazba = b.bit()?;
    let kanaly = if vazba {
        let m = citaj_mriezku(b)?;
        let (df_env0, df_sum0) = citaj_dtdf(b, &m)?;
        let (df_env1, df_sum1) = citaj_dtdf(b, &m)?;
        let invf = citaj_invf(b, r)?;
        let obalky0 = citaj_obalky(b, &m, &df_env0, r, false, amp_res)?;
        let sum0 = citaj_sum(b, &df_sum0, r, false)?;
        let obalky1 = citaj_obalky(b, &m, &df_env1, r, true, amp_res)?;
        let sum1 = citaj_sum(b, &df_sum1, r, true)?;
        let sinusy0 = citaj_sinusy(b, r)?;
        let sinusy1 = citaj_sinusy(b, r)?;
        vec![
            KanalToku { mriezka: m.clone(), obalky: obalky0, sum: sum0, invf: invf.clone(), sinusy: sinusy0 },
            KanalToku { mriezka: m, obalky: obalky1, sum: sum1, invf, sinusy: sinusy1 },
        ]
    } else {
        let m0 = citaj_mriezku(b)?;
        let m1 = citaj_mriezku(b)?;
        let (df_env0, df_sum0) = citaj_dtdf(b, &m0)?;
        let (df_env1, df_sum1) = citaj_dtdf(b, &m1)?;
        let invf0 = citaj_invf(b, r)?;
        let invf1 = citaj_invf(b, r)?;
        let obalky0 = citaj_obalky(b, &m0, &df_env0, r, false, amp_res)?;
        let obalky1 = citaj_obalky(b, &m1, &df_env1, r, false, amp_res)?;
        let sum0 = citaj_sum(b, &df_sum0, r, false)?;
        let sum1 = citaj_sum(b, &df_sum1, r, false)?;
        let sinusy0 = citaj_sinusy(b, r)?;
        let sinusy1 = citaj_sinusy(b, r)?;
        vec![
            KanalToku { mriezka: m0, obalky: obalky0, sum: sum0, invf: invf0, sinusy: sinusy0 },
            KanalToku { mriezka: m1, obalky: obalky1, sum: sum1, invf: invf1, sinusy: sinusy1 },
        ]
    };
    citaj_rozsirenie(b, None)?;
    Ok((vazba, kanaly, None))
}

/// Začiatok `sbr_extension_data`: CRC (10 bitov, ak `crc`) a hlavička, ak je (`bs_header_flag`). Údaje sa čítajú
/// až potom ([`citaj_data`]) – volajúci medzitým podľa hlavičky prepočíta tabuľky.
pub fn citaj_zaciatok(b: &mut Bity, crc: bool) -> Vysledok<Option<HlavickaSbr>> {
    if crc {
        b.citaj(10)?;
    }
    if b.bit()? { Ok(Some(citaj_hlavicku(b)?)) } else { Ok(None) }
}

#[cfg(test)]
mod skusky {
    use super::*;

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
        fn kod(&mut self, kniha: &crate::tabulky::sbr::KnihaSbr, hodnota: i32) {
            let (d, s) = kniha.kody[(hodnota + kniha.lav) as usize];
            self.bity(s, u32::from(d));
        }
    }

    #[test]
    fn hlavicka_s_predvolenymi_hodnotami() {
        let mut z = Zapis::default();
        z.bity(1, 1); // amp_res
        z.bity(5, 4);
        z.bity(9, 4);
        z.bity(1, 3);
        z.bity(0, 2);
        z.bity(0, 1); // bez extra_1
        z.bity(1, 1); // extra_2
        z.bity(3, 2);
        z.bity(1, 2);
        z.bity(0, 1);
        z.bity(0, 1);
        let h = citaj_hlavicku(&mut Bity::nove(&z.d)).unwrap();
        assert_eq!((h.amp_res, h.start_freq, h.stop_freq, h.xover_band), (true, 5, 9, 1));
        assert_eq!((h.freq_scale, h.alter_scale, h.noise_bands), (2, true, 2), "predvolené extra_1");
        assert_eq!(
            (h.limiter_bands, h.limiter_gains, h.interpol_freq, h.smoothing_mode),
            (3, 1, false, false)
        );
        let mut h2 = h;
        h2.limiter_gains = 3;
        assert!(!h2.vyzaduje_reset(&h));
        h2.xover_band = 2;
        assert!(h2.vyzaduje_reset(&h));
    }

    #[test]
    fn mriezky_tried() {
        // FIXFIX, 2 obálky, vysoké rozlíšenie
        let mut z = Zapis::default();
        z.bity(0, 2);
        z.bity(1, 2);
        z.bity(1, 1);
        let m = citaj_mriezku(&mut Bity::nove(&z.d)).unwrap();
        assert_eq!(
            (m.t_e.clone(), m.t_q.clone(), m.l_a, m.amp_res_0),
            (vec![0, 8, 16], vec![0, 8, 16], None, false)
        );
        assert_eq!(m.vysoke, vec![true, true]);
        // FIXFIX s 1 obálkou vynúti amp_res 0
        let mut z = Zapis::default();
        z.bity(0, 2);
        z.bity(0, 2);
        z.bity(0, 1);
        let m = citaj_mriezku(&mut Bity::nove(&z.d)).unwrap();
        assert!(m.amp_res_0 && m.t_e == vec![0, 16] && m.t_q == vec![0, 16]);
        // FIXVAR: koniec 16+2, jedna relatívna hranica 4 → tE = [0, 14, 18]; pointer 1 → lA = LE = 2
        let mut z = Zapis::default();
        z.bity(1, 2);
        z.bity(2, 2); // abs_bord_raw → 18
        z.bity(1, 2); // num_rel 1 → 2 obálky
        z.bity(1, 2); // rel 2·1+2 = 4
        z.bity(1, 2); // pointer (⌈log2 3⌉ = 2 bity)
        z.bity(0, 1); // freq_res obálky 1 (od poslednej)
        z.bity(1, 1); // freq_res obálky 0
        let m = citaj_mriezku(&mut Bity::nove(&z.d)).unwrap();
        assert_eq!(m.t_e, vec![0, 14, 18]);
        assert_eq!(m.vysoke, vec![true, false]);
        assert_eq!((m.l_a, m.t_q.clone()), (Some(2), vec![0, 14, 18]));
        // VARVAR: začiatok 2, koniec 17, po jednej relatívnej hranici z každej strany → 3 obálky
        let mut z = Zapis::default();
        z.bity(3, 2);
        z.bity(2, 2);
        z.bity(1, 2);
        z.bity(1, 2);
        z.bity(1, 2);
        z.bity(0, 2); // rel_0 = 2
        z.bity(2, 2); // rel_1 = 6
        z.bity(2, 2); // pointer (⌈log2 4⌉ = 2) = 2 → lA = 3 + 1 − 2 = 2, stred = 2
        z.bity(0b101, 3);
        let m = citaj_mriezku(&mut Bity::nove(&z.d)).unwrap();
        assert_eq!(m.t_e, vec![2, 4, 11, 17]);
        assert_eq!((m.l_a, m.t_q.clone()), (Some(2), vec![2, 11, 17]));
        assert_eq!(m.vysoke, vec![true, false, true]);
        // VARFIX: začiatok 3, dve relatívne hranice; pointer 3 → lA = 2
        let mut z = Zapis::default();
        z.bity(2, 2);
        z.bity(3, 2);
        z.bity(2, 2);
        z.bity(0, 2);
        z.bity(1, 2);
        z.bity(3, 2); // pointer 3 (⌈log2 4⌉ = 2 bity)
        z.bity(0, 3);
        let m = citaj_mriezku(&mut Bity::nove(&z.d)).unwrap();
        assert_eq!(m.t_e, vec![3, 5, 9, 16]);
        assert_eq!((m.l_a, m.t_q.clone()), (Some(2), vec![3, 9, 16]));
        // FIXFIX s 8 obálkami je chyba
        let mut z = Zapis::default();
        z.bity(0, 2);
        z.bity(3, 2);
        z.bity(0, 1);
        assert!(citaj_mriezku(&mut Bity::nove(&z.d)).is_err());
    }

    #[test]
    fn data_sce_a_cpe_s_vazbou() {
        let r = Rozmery { n_low: 4, n_high: 7, nq: 2 };
        let zapis_kanal = |z: &mut Zapis, vyvazenie: bool, cas: bool| {
            // obálky (1 obálka, vysoké rozlíšenie)
            let k = kniha_obalky(cas, vyvazenie, false);
            if cas {
                for i in 0..7 {
                    z.kod(k, i - 3);
                }
            } else {
                z.bity(20, if vyvazenie { 6 } else { 7 });
                for i in 1..7 {
                    z.kod(k, i % 3 - 1);
                }
            }
        };
        let zapis_sum = |z: &mut Zapis, vyvazenie: bool| {
            z.bity(9, 5);
            z.kod(kniha_sumu(false, vyvazenie), -2);
        };
        // SCE: bez data_extra, FIXFIX 1 obálka (vysoké), dtdf, invf, obálka, šum, sínusovky, bez rozšírení
        let mut z = Zapis::default();
        z.bity(0, 1);
        z.bity(0, 2);
        z.bity(0, 2);
        z.bity(1, 1);
        z.bity(0, 1); // df_env
        z.bity(0, 1); // df_noise
        z.bity(2, 2);
        z.bity(3, 2); // invf
        zapis_kanal(&mut z, false, false);
        zapis_sum(&mut z, false);
        z.bity(1, 1);
        z.bity(0b0100001, 7); // sínusovky
        z.bity(0, 1); // extended
        let (vazba, k, _) = citaj_data(&mut Bity::nove(&z.d), false, true, &r, None).unwrap();
        assert!(!vazba && k.len() == 1);
        assert_eq!(k[0].invf, vec![2, 3]);
        assert_eq!(k[0].obalky[0].hodnoty, vec![20, 0, 1, -1, 0, 1, -1]);
        assert_eq!(k[0].sum[0], (false, vec![9, -2]));
        assert_eq!(k[0].sinusy, vec![false, true, false, false, false, false, true]);
        // CPE s väzbou: mriežka raz, dtdf dvakrát, jedno invf, kanál 1 s knihami vyváženia; rozšírenie 2 bajty
        let mut z = Zapis::default();
        z.bity(0, 1);
        z.bity(1, 1); // coupling
        z.bity(0, 2);
        z.bity(0, 2);
        z.bity(1, 1);
        z.bity(0, 1);
        z.bity(0, 1); // dtdf 0
        z.bity(1, 1);
        z.bity(0, 1); // dtdf 1: obálka v čase
        z.bity(1, 2);
        z.bity(1, 2);
        zapis_kanal(&mut z, false, false);
        zapis_sum(&mut z, false);
        zapis_kanal(&mut z, true, true);
        zapis_sum(&mut z, true);
        z.bity(0, 1);
        z.bity(0, 1);
        z.bity(1, 1);
        z.bity(2, 4);
        z.bity(0xABCD, 16);
        z.bity(0b101, 3); // za prvkom
        let mut b = Bity::nove(&z.d);
        let (vazba, k, _) = citaj_data(&mut b, true, false, &r, None).unwrap();
        assert!(vazba && k.len() == 2);
        assert_eq!(k[0].mriezka, k[1].mriezka);
        assert_eq!(k[1].invf, vec![1, 1]);
        assert_eq!(k[1].obalky[0].hodnoty, vec![-3, -2, -1, 0, 1, 2, 3]);
        assert!(k[1].obalky[0].v_case);
        assert_eq!(b.citaj(3).unwrap(), 0b101, "rozšírenie preskočené presne");
    }

    #[test]
    fn bity_ukazovatela_podla_n5203() {
        assert_eq!(
            [bity_ukazovatela(2), bity_ukazovatela(3), bity_ukazovatela(4), bity_ukazovatela(5)],
            [1, 2, 2, 3]
        );
        assert_eq!(bity_ukazovatela(6), 3);
    }
}

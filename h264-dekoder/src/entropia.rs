//! Entropické dekódovanie prvkov syntaxe makrobloku: CAVLC (Exp-Golomb, 9.2) alebo CABAC (binarizácie 9.3.2,
//! priradenie kontextov 9.3.3.1). Poradie syntaxe je pre oba spôsoby rovnaké; prírastky kontextov (ctxIdxInc),
//! ktoré závisia od susedov, počíta dekodér makroblokov a odovzdá ich sem (CAVLC ich ignoruje).

use crate::cabac::{Cabac, Kontext, POCET_KONTEXTOV, inicializuj};
use crate::cavlc;
use orchidea_hevc::bity::Citac;
use orchidea_jadro::{Chyba, Vysledok};

fn chyba(t: impl Into<String>) -> Chyba {
    Chyba::PoskodeneData(format!("H.264: {}", t.into()))
}

/// ctxBlockCatOffset (tab. 9-40) pre coded_block_flag, significant/last a coeff_abs_level_minus1 (kategórie 0–4).
const CBF_OFF: [usize; 5] = [0, 4, 8, 12, 16];
const SIG_OFF: [usize; 5] = [0, 15, 29, 44, 47];
const ABS_OFF: [usize; 5] = [0, 10, 20, 30, 39];

/// ctxIdxInc pre significant_coeff_flag (snímkové makrobloky) a last_significant_coeff_flag blokov 8 × 8 podľa
/// levelListIdx (tab. 9-43; 6. 12. strojovo porovnané s výpisom normy, strana 297 – zhodné).
const SIG8: [u8; 63] = [
    0, 1, 2, 3, 4, 5, 5, 4, 4, 3, 3, 4, 4, 4, 5, 5, 4, 4, 4, 4, 3, 3, 6, 7, 7, 7, 8, 9, 10, 9, 8, 7, 7, 6,
    11, 12, 13, 11, 6, 7, 8, 9, 14, 10, 9, 8, 6, 11, 12, 13, 11, 6, 9, 14, 10, 9, 11, 12, 13, 11, 14, 10, 12,
];
/// ctxIdxInc pre significant_coeff_flag blokov 8 × 8 poľových makroblokov (tab. 9-43, vygenerované z výpisu normy).
const SIG8_POLE: [u8; 63] = [
    0, 1, 1, 2, 2, 3, 3, 4, 5, 6, 7, 7, 7, 8, 4, 5, 6, 9, 10, 10, 8, 11, 12, 11, 9, 9, 10, 10, 8, 11, 12, 11,
    9, 9, 10, 10, 8, 11, 12, 11, 9, 9, 10, 10, 8, 13, 13, 9, 9, 10, 10, 8, 13, 13, 9, 9, 10, 10, 14, 14, 14,
    14, 14,
];
const LAST8: [u8; 63] = [
    0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3,
    3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 6, 7, 7, 7, 7, 8, 8, 8,
];

/// Stav CABAC: aritmetický dekodér a 1 024 kontextov.
#[derive(Debug)]
pub struct StavCabac<'a> {
    d: Cabac<'a>,
    k: [Kontext; POCET_KONTEXTOV],
    data: &'a [u8],
    /// aktuálny makroblok je makroblok poľa (MBAFF) – iné kontexty mapy významnosti (tab. 9-34)
    pole: bool,
}

/// Entropický dekodér rezu.
#[derive(Debug)]
pub enum Entropia<'a> {
    Cavlc(Citac<'a>),
    Cabac(Box<StavCabac<'a>>),
}

impl StavCabac<'_> {
    #[inline]
    fn bin(&mut self, ctx: usize) -> bool {
        self.d.rozhodnutie(&mut self.k[ctx])
    }

    /// Unárny kód s kontextmi `ctx0` pre prvý bin a `ctx(i)` pre ďalšie, najviac `max` jednotiek.
    fn unarny(&mut self, ctx0: usize, ctx: impl Fn(u32) -> usize, max: u32) -> u32 {
        if !self.bin(ctx0) {
            return 0;
        }
        let mut v = 1;
        while v < max && self.bin(ctx(v)) {
            v += 1;
        }
        v
    }

    /// Exp-Golomb rádu k v obchvate (prípona UEGk, 9.3.2.3).
    fn eg(&mut self, mut k: u32) -> Vysledok<u32> {
        let mut v = 0u32;
        while self.d.obchvat() {
            v = v.checked_add(1 << k).ok_or_else(|| chyba("CABAC – príliš dlhá prípona Exp-Golomb"))?;
            k += 1;
            if k > 24 {
                return Err(chyba("CABAC – príliš dlhá prípona Exp-Golomb"));
            }
        }
        while k > 0 {
            k -= 1;
            v += u32::from(self.d.obchvat()) << k;
        }
        Ok(v)
    }

    /// mb_type vnútrosnímkového makrobloku (tab. 9-36): v reze I `offset` 3 s prírastkom `inc` pre prvý bin,
    /// ako prípona v rezoch P a B (`offset` 17 alebo 32, bez prírastku).
    fn mb_type_intra(&mut self, offset: usize, inc: usize, pripona: bool) -> u32 {
        if !self.bin(if pripona { offset } else { offset + inc }) {
            return 0;
        }
        if self.d.koniec() {
            return 25;
        }
        let (c_jas, c_farba, c_f2, c_p1, c_p2) = if pripona { (1, 2, 2, 3, 3) } else { (3, 4, 5, 6, 7) };
        let jas = u32::from(self.bin(offset + c_jas));
        let farba = if self.bin(offset + c_farba) { 1 + u32::from(self.bin(offset + c_f2)) } else { 0 };
        // dva biny režimu predikcie Intra_16x16 (pri reze I prírastky 6 a 7, pri prípone 3 a 3 – 9.3.3.1.2)
        let rezim = (u32::from(self.bin(offset + c_p1)) << 1) | u32::from(self.bin(offset + c_p2));
        1 + rezim + 4 * farba + 12 * jas
    }
}

impl<'a> Entropia<'a> {
    /// CABAC od bitu `poz` (po cabac_alignment_one_bit) s inicializáciou kontextov (9.3.1.1).
    pub fn cabac(
        data: &'a [u8],
        poz: usize,
        mn: &[[(i8, i8); 4]],
        stlpec: usize,
        qp: i32,
    ) -> Vysledok<Entropia<'a>> {
        let mut k = [0u8; POCET_KONTEXTOV];
        for (i, s) in k.iter_mut().enumerate().take(mn.len()) {
            let (m, n) = mn[i][stlpec];
            *s = inicializuj(i32::from(m), i32::from(n), qp);
        }
        Ok(Entropia::Cabac(Box::new(StavCabac { d: Cabac::novy(data, poz)?, k, data, pole: false })))
    }

    pub fn je_cabac(&self) -> bool {
        matches!(self, Entropia::Cabac(_))
    }

    fn cavlc_citac(&mut self) -> Option<&mut Citac<'a>> {
        match self {
            Entropia::Cavlc(c) => Some(c),
            Entropia::Cabac(_) => None,
        }
    }

    /// Poškodený tok CABAC (čítanie ďaleko za koncom dát).
    pub fn skontroluj(&self) -> Vysledok<()> {
        match self {
            Entropia::Cabac(s) if s.d.za_koncom() => Err(chyba("CABAC – čítanie za koncom rezu")),
            _ => Ok(()),
        }
    }

    /// mb_skip_flag (CABAC; `inc` = condTermFlagA + condTermFlagB, 9.3.3.1.1.1).
    pub fn preskocenie(&mut self, b_rez: bool, inc: usize) -> bool {
        match self {
            Entropia::Cabac(s) => s.bin(if b_rez { 24 } else { 11 } + inc),
            Entropia::Cavlc(_) => false,
        }
    }

    /// mb_field_decoding_flag (`inc` = condTermFlagA + condTermFlagB párov, 9.3.3.1.1.2).
    pub fn pole_mb(&mut self, inc: usize) -> Vysledok<bool> {
        match self {
            Entropia::Cavlc(c) => c.bit(),
            Entropia::Cabac(s) => Ok(s.bin(70 + inc)),
        }
    }

    /// Makroblok poľa (MBAFF): kontexty significant/last_significant_coeff_flag pre polia (tab. 9-34).
    pub fn nastav_pole(&mut self, pole: bool) {
        if let Entropia::Cabac(s) = self {
            s.pole = pole;
        }
    }

    /// end_of_slice_flag (CABAC) alebo !more_rbsp_data() (CAVLC).
    pub fn koniec_rezu(&mut self) -> bool {
        match self {
            Entropia::Cabac(s) => s.d.koniec(),
            Entropia::Cavlc(c) => !c.dalsie_data(),
        }
    }

    /// mb_type v reze I (0 = I_NxN, 1–24 I_16x16, 25 I_PCM); `inc` podľa 9.3.3.1.1.3.
    pub fn mb_type_i(&mut self, inc: usize) -> Vysledok<u32> {
        match self {
            Entropia::Cavlc(c) => c.ue_najviac(25, "mb_type"),
            Entropia::Cabac(s) => Ok(s.mb_type_intra(3, inc, false)),
        }
    }

    /// mb_type v reze P: 0–3 medzisnímkové (tab. 7-13; CAVLC aj 4 = P_8x8ref0), 5 + typ I pre vnútrosnímkové.
    pub fn mb_type_p(&mut self) -> Vysledok<u32> {
        match self {
            Entropia::Cavlc(c) => c.ue_najviac(30, "mb_type"),
            Entropia::Cabac(s) => Ok(if s.bin(14) {
                5 + s.mb_type_intra(17, 0, true)
            } else if !s.bin(15) {
                if s.bin(16) { 3 } else { 0 }
            } else if s.bin(17) {
                1
            } else {
                2
            }),
        }
    }

    /// mb_type v reze B: 0–22 (tab. 7-14), 23 + typ I pre vnútrosnímkové; `inc` podľa 9.3.3.1.1.3.
    pub fn mb_type_b(&mut self, inc: usize) -> Vysledok<u32> {
        match self {
            Entropia::Cavlc(c) => c.ue_najviac(48, "mb_type"),
            Entropia::Cabac(s) => {
                if !s.bin(27 + inc) {
                    return Ok(0);
                }
                if !s.bin(27 + 3) {
                    return Ok(1 + u32::from(s.bin(27 + 5)));
                }
                let mut bity = u32::from(s.bin(27 + 4)) << 3;
                for i in (0..3).rev() {
                    bity |= u32::from(s.bin(27 + 5)) << i;
                }
                Ok(match bity {
                    0..=7 => bity + 3,
                    13 => 23 + s.mb_type_intra(32, 0, true),
                    14 => 11,
                    15 => 22,
                    _ => ((bity << 1) | u32::from(s.bin(27 + 5))) - 4,
                })
            }
        }
    }

    /// sub_mb_type v reze P (0–3, tab. 7-17).
    pub fn sub_mb_type_p(&mut self) -> Vysledok<u32> {
        match self {
            Entropia::Cavlc(c) => c.ue_najviac(3, "sub_mb_type"),
            Entropia::Cabac(s) => Ok(if s.bin(21) {
                0
            } else if !s.bin(22) {
                1
            } else if s.bin(23) {
                2
            } else {
                3
            }),
        }
    }

    /// sub_mb_type v reze B (0–12, tab. 7-18).
    pub fn sub_mb_type_b(&mut self) -> Vysledok<u32> {
        match self {
            Entropia::Cavlc(c) => c.ue_najviac(12, "sub_mb_type"),
            Entropia::Cabac(s) => {
                if !s.bin(36) {
                    return Ok(0);
                }
                if !s.bin(37) {
                    return Ok(1 + u32::from(s.bin(39)));
                }
                if s.bin(38) {
                    if s.bin(39) {
                        return Ok(11 + u32::from(s.bin(39)));
                    }
                    let b = (u32::from(s.bin(39)) << 1) | u32::from(s.bin(39));
                    return Ok(7 + b);
                }
                let b = (u32::from(s.bin(39)) << 1) | u32::from(s.bin(39));
                Ok(3 + b)
            }
        }
    }

    /// transform_size_8x8_flag (`inc` = condTermFlagA + condTermFlagB).
    pub fn t8x8(&mut self, inc: usize) -> Vysledok<bool> {
        match self {
            Entropia::Cavlc(c) => c.bit(),
            Entropia::Cabac(s) => Ok(s.bin(399 + inc)),
        }
    }

    /// prev_intra4x4/8x8_pred_mode_flag a rem_intra_pred_mode: `None` = použiť predikovaný režim.
    pub fn intra_rezim(&mut self) -> Vysledok<Option<u8>> {
        match self {
            Entropia::Cavlc(c) => Ok(if c.bit()? { None } else { Some(c.u(3)? as u8) }),
            Entropia::Cabac(s) => Ok(if s.bin(68) {
                None
            } else {
                // FL s najnižším bitom prvým
                Some(u8::from(s.bin(69)) | (u8::from(s.bin(69)) << 1) | (u8::from(s.bin(69)) << 2))
            }),
        }
    }

    /// intra_chroma_pred_mode (0–3; `inc` = condTermFlagA + condTermFlagB, 9.3.3.1.1.8).
    pub fn rezim_farby(&mut self, inc: usize) -> Vysledok<u8> {
        match self {
            Entropia::Cavlc(c) => Ok(c.ue_najviac(3, "intra_chroma_pred_mode")? as u8),
            Entropia::Cabac(s) => Ok(s.unarny(64 + inc, |_| 67, 3) as u8),
        }
    }

    /// ref_idx_lX s `n` aktívnymi referenciami; `inc` = condTermFlagA + 2 · condTermFlagB (9.3.3.1.1.6).
    pub fn ref_idx(&mut self, n: u32, inc: usize) -> Vysledok<i8> {
        match self {
            Entropia::Cavlc(c) => match n {
                0 | 1 => Ok(0),
                2 => Ok(i8::from(!c.bit()?)),
                n => Ok(c.ue_najviac(n - 1, "ref_idx")? as i8),
            },
            Entropia::Cabac(s) => {
                if n <= 1 {
                    return Ok(0);
                }
                let v = s.unarny(54 + inc, |i| if i == 1 { 58 } else { 59 }, 32);
                if v >= n {
                    return Err(chyba(format!("ref_idx = {v} (najviac {})", n - 1)));
                }
                Ok(v as i8)
            }
        }
    }

    /// mvd_lX zložky `z` (0 vodorovná, 1 zvislá); `inc` z absMvdComp susedov (9.3.3.1.1.7).
    pub fn mvd(&mut self, z: usize, inc: usize) -> Vysledok<i32> {
        match self {
            Entropia::Cavlc(c) => c.se(),
            Entropia::Cabac(s) => {
                let b = if z == 0 { 40 } else { 47 };
                let mut v = s.unarny(b + inc, |i| b + (i as usize + 2).min(6), 9);
                if v == 0 {
                    return Ok(0);
                }
                if v == 9 {
                    v += s.eg(3)?;
                }
                let v = i32::try_from(v).map_err(|_| chyba("mvd mimo rozsahu"))?;
                Ok(if s.d.obchvat() { -v } else { v })
            }
        }
    }

    /// coded_block_pattern: `vnutro` (mapovanie me(v) pri CAVLC), pri CABAC `inc_jas(b8, doteraz)` pre bin
    /// bloku 8 × 8 a `inc_farba` pre dva biny farby (9.3.3.1.1.4).
    pub fn cbp(
        &mut self,
        vnutro: bool,
        inc_jas: impl Fn(usize, u8) -> usize,
        inc_farba: [usize; 2],
    ) -> Vysledok<u8> {
        match self {
            Entropia::Cavlc(c) => {
                let k = c.ue_najviac(47, "coded_block_pattern")? as usize;
                Ok(if vnutro { crate::makroblok::CBP_INTRA[k] } else { crate::makroblok::CBP_INTER[k] })
            }
            Entropia::Cabac(s) => {
                let mut jas = 0u8;
                for b8 in 0..4 {
                    if s.bin(73 + inc_jas(b8, jas)) {
                        jas |= 1 << b8;
                    }
                }
                let farba = if !s.bin(77 + inc_farba[0]) {
                    0
                } else if s.bin(77 + 4 + inc_farba[1]) {
                    2
                } else {
                    1
                };
                Ok(jas | (farba << 4))
            }
        }
    }

    /// mb_qp_delta (−26 … 25; `inc` podľa predošlého makrobloku, 9.3.3.1.1.5).
    pub fn qp_delta(&mut self, inc: usize) -> Vysledok<i32> {
        match self {
            Entropia::Cavlc(c) => c.se_rozsah(-26, 25, "mb_qp_delta"),
            Entropia::Cabac(s) => {
                let k = s.unarny(60 + inc, |i| if i == 1 { 62 } else { 63 }, 53);
                let v = if k % 2 == 1 { (k as i32 + 1) / 2 } else { -(k as i32 / 2) };
                if !(-26..=25).contains(&v) {
                    return Err(chyba(format!("mb_qp_delta = {v}")));
                }
                Ok(v)
            }
        }
    }

    /// Vzorky I_PCM (384 bajtov pri 8 bitoch 4:2:0); pri CABAC nová inicializácia dekodéra za nimi (9.3.1.2).
    pub fn pcm(&mut self) -> Vysledok<[u8; 384]> {
        let mut out = [0u8; 384];
        match self {
            Entropia::Cavlc(c) => {
                while !c.je_zarovnany() {
                    c.bit()?;
                }
                for v in out.iter_mut() {
                    *v = c.u(8)? as u8;
                }
            }
            Entropia::Cabac(s) => {
                // Dekodér prečítal 9 bitov pri inicializácii a 1 bit za každé posunutie (RenormD, obchvat);
                // kódovač zapísal pri vyprázdnení (9.3.4.5) práve toľko bitov – posledný zapísaný bit (rovný 1)
                // je teda posledný prečítaný. Za ním nasleduje pcm_alignment_zero_bit po hranicu bajtu.
                let zac = s.d.pozicia().div_ceil(8);
                let d = s.data.get(zac..zac + 384).ok_or_else(|| chyba("I_PCM za koncom rezu"))?;
                out.copy_from_slice(d);
                s.d = Cabac::novy(s.data, (zac + 384) * 8)?;
            }
        }
        Ok(out)
    }

    /// Blok zvyškov: koeficienty v poradí skenovania do `koef[od ..= po]`. CAVLC: `nc` (9.2.1), vráti TotalCoeff.
    /// CABAC: kategória `kat` (0–5), `cbf` = prírastok kontextu coded_block_flag (`None` = bez príznaku, kategória
    /// 5), vráti počet nenulových koeficientov.
    #[allow(clippy::too_many_arguments)]
    pub fn blok(
        &mut self,
        koef: &mut [i32],
        od: usize,
        po: usize,
        max: usize,
        nc: i32,
        kat: usize,
        cbf: Option<usize>,
    ) -> Vysledok<usize> {
        if let Some(c) = self.cavlc_citac() {
            return cavlc::blok(c, koef, od, po, max, nc).map(|n| n as usize);
        }
        let Entropia::Cabac(s) = self else { unreachable!() };
        if let Some(inc) = cbf
            && !s.bin(85 + CBF_OFF[kat] + inc)
        {
            return Ok(0);
        }
        // mapa významnosti (7.3.5.3.3) nad zoznamom 0 … max − 1 (koef[od + i]); makroblok poľa má vlastné
        // kontexty significant/last (tab. 9-34: 277, 338, 436, 451) a pri 8 × 8 iný stĺpec tab. 9-43
        let pole = s.pole;
        let (sig_b, last_b, abs_b) = match (kat == 5, pole) {
            (true, false) => (402, 417, 426),
            (true, true) => (436, 451, 426),
            (false, false) => (105 + SIG_OFF[kat], 166 + SIG_OFF[kat], 227 + ABS_OFF[kat]),
            (false, true) => (277 + SIG_OFF[kat], 338 + SIG_OFF[kat], 227 + ABS_OFF[kat]),
        };
        let sig8 = if pole { &SIG8_POLE } else { &SIG8 };
        let prir = |i: usize, posledny: bool| -> usize {
            match kat {
                5 => usize::from(if posledny { LAST8[i] } else { sig8[i] }),
                3 => i.min(2),
                _ => i,
            }
        };
        let mut vyz = [false; 64];
        let mut n = max;
        let mut i = 0;
        while i + 1 < n {
            if s.bin(sig_b + prir(i, false)) {
                vyz[i] = true;
                if s.bin(last_b + prir(i, true)) {
                    n = i + 1;
                    break;
                }
            }
            i += 1;
        }
        vyz[n - 1] = true;
        // úrovne v opačnom poradí (9.3.3.1.3)
        let (mut rovne1, mut viac1) = (0usize, 0usize);
        let mut pocet = 0;
        let max_viac = if kat == 3 { 3 } else { 4 };
        for i in (0..n).rev() {
            if !vyz[i] {
                continue;
            }
            let inc0 = if viac1 != 0 { 0 } else { (1 + rovne1).min(4) };
            let inc = 5 + viac1.min(max_viac);
            let mut v = s.unarny(abs_b + inc0, |_| abs_b + inc, 14);
            if v == 14 {
                v += s.eg(0)?;
            }
            let abs = v as i32 + 1;
            if abs == 1 {
                rovne1 += 1;
            } else {
                viac1 += 1;
            }
            koef[od + i] = if s.d.obchvat() { -abs } else { abs };
            pocet += 1;
        }
        Ok(pocet)
    }
}

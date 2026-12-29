//! **Skrytie obrazu bez prekódovania** (strih na snímku presne): dekodér obraz dekóduje, lebo naň odkazujú ďalšie, ale
//! neukáže ho.
//!
//! - ITU-T H.265 má na to `pic_output_flag` v hlavičke rezu (§7.4.7.1, §8.3.1). Prítomný je, len keď to povie PPS
//!   (`output_flag_present_flag`, §7.4.3.3.1). Ku každej PPS sa preto pridá dvojník s voľným číslom, ktorý sa líši len
//!   týmto príznakom, a skrytý obraz sa odkáže naň.
//! - Mení sa len hlavička rezu; komprimované údaje za ňou ostanú bajt po bajte rovnaké. Dĺžky podprúdov
//!   (`entry_point_offset`) sa rátajú od nich, takže platia ďalej.
//! - [`premenuj_na_bla`]: kľúčový obraz `CRA` na spoji dvoch tokov.

use crate::bity::Citac;
use crate::nal::{HlavickaNal, jednotky_s_dlzkou, rbsp, typ};
use crate::rez::HlavickaRezu;
use crate::sady::Sady;
use orchidea_jadro::{Chyba, Vysledok};

fn chyba(t: &str) -> Chyba {
    Chyba::Chybajuce(format!("skrytie obrazu: {t}"))
}

/// Zapisovač bitov RBSP.
#[derive(Default)]
struct Zapis {
    d: Vec<u8>,
    bitov: usize,
}

impl Zapis {
    fn bit(&mut self, b: bool) {
        if self.bitov.is_multiple_of(8) {
            self.d.push(0);
        }
        if b && let Some(x) = self.d.last_mut() {
            *x |= 0x80 >> (self.bitov % 8);
        }
        self.bitov += 1;
    }

    /// ue(v) podľa §9.2
    fn ue(&mut self, x: u32) {
        let v = x as u64 + 1;
        let n = v.ilog2();
        (0..n).for_each(|_| self.bit(false));
        (0..=n).rev().for_each(|i| self.bit(v >> i & 1 != 0));
    }

    fn kopiruj(&mut self, d: &[u8], od: usize, po: usize) {
        (od..po).for_each(|i| self.bit(d[i / 8] >> (7 - i % 8) & 1 != 0));
    }

    /// Jednotka a nuly po celý bajt: `rbsp_trailing_bits()` aj `byte_alignment()`.
    fn zarovnaj(&mut self) {
        self.bit(true);
        while !self.bitov.is_multiple_of(8) {
            self.bit(false);
        }
    }
}

/// Poloha poslednej jednotky v `d` (bity); za ňou sú už len nuly.
fn posledna_jednotka(d: &[u8]) -> Option<usize> {
    let i = d.iter().rposition(|b| *b != 0)?;
    Some(i * 8 + 7 - d[i].trailing_zeros() as usize)
}

/// Jednotka NAL z hlavičky a RBSP, s bajtmi `emulation_prevention_three_byte` (§7.4.2).
fn nal_z_rbsp(hlavicka: &[u8], telo: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(hlavicka.len() + telo.len() + 16);
    v.extend_from_slice(hlavicka);
    let mut nuly = 0;
    for &b in telo {
        if nuly >= 2 && b <= 3 {
            v.push(3);
            nuly = 0;
        }
        nuly = if b == 0 { nuly + 1 } else { 0 };
        v.push(b);
    }
    if nuly > 0 {
        v.push(3);
    }
    v
}

/// Skrývanie obrazov jedného toku s konfiguráciou `hvcC` (ISO/IEC 14496-15 §8.3.3.1).
#[derive(Debug, Clone)]
pub struct Skrytie {
    sady: Sady,
    dlzka_pola: usize,
    /// RBSP pôvodných PPS a číslo dvojníka (`None` = PPS už príznak má)
    pps: Vec<Option<(Vec<u8>, Option<u32>)>>,
    konfiguracia: Vec<u8>,
}

impl Skrytie {
    /// Pripraví dvojníkov PPS. Zlyhá, keď tok nemá parametrické sady v konfigurácii.
    pub fn nove(hvcc: &[u8]) -> Vysledok<Skrytie> {
        let kratka = || chyba("krátka konfigurácia hvcC");
        let mut s = Skrytie {
            sady: Sady::nove(),
            dlzka_pola: (hvcc.get(21).ok_or_else(kratka)? & 3) as usize + 1,
            pps: vec![None; 64],
            konfiguracia: hvcc.get(..23).ok_or_else(kratka)?.to_vec(),
        };
        let mut polia: Vec<(u8, Vec<Vec<u8>>)> = Vec::new();
        let mut i = 23;
        for _ in 0..hvcc[22] {
            let h = hvcc.get(i..i + 3).ok_or_else(kratka)?;
            let mut jednotky = Vec::new();
            i += 3;
            for _ in 0..u16::from_be_bytes([h[1], h[2]]) {
                let d = hvcc.get(i..i + 2).ok_or_else(kratka)?;
                let n = u16::from_be_bytes([d[0], d[1]]) as usize;
                jednotky.push(hvcc.get(i + 2..i + 2 + n).ok_or_else(kratka)?.to_vec());
                i += 2 + n;
            }
            polia.push((h[0], jednotky));
        }
        for nal in polia.iter().flat_map(|p| &p.1) {
            let h = HlavickaNal::citaj(nal)?;
            s.sady.pridaj(&h, &rbsp(&nal[2..]))?;
        }
        for (_, jednotky) in polia.iter_mut().filter(|p| p.0 & 0x3F == typ::PPS) {
            for i in 0..jednotky.len() {
                let telo = rbsp(&jednotky[i][2..]);
                if let Some(d) = s.dvojnik(telo)? {
                    let nal = nal_z_rbsp(&jednotky[i][..2], &d);
                    jednotky.push(nal);
                }
            }
        }
        if s.pps.iter().all(Option::is_none) {
            return Err(chyba("v konfigurácii nie je PPS"));
        }
        for (druh, jednotky) in &polia {
            s.konfiguracia.push(*druh);
            s.konfiguracia.extend((jednotky.len() as u16).to_be_bytes());
            for n in jednotky {
                s.konfiguracia.extend((n.len() as u16).to_be_bytes());
                s.konfiguracia.extend(n);
            }
        }
        Ok(s)
    }

    /// Konfigurácia `hvcC` doplnená o dvojníkov PPS. S ňou sa dajú dekódovať pôvodné aj skryté obrazy.
    pub fn konfiguracia(&self) -> &[u8] {
        &self.konfiguracia
    }

    /// RBSP dvojníka PPS `telo`; `None`, keď netreba.
    fn dvojnik(&mut self, telo: Vec<u8>) -> Vysledok<Option<Vec<u8>>> {
        let mut c = Citac::novy(&telo);
        let id = c.ue_najviac(63, "pps_pic_parameter_set_id")?;
        let po_id = c.pozicia();
        c.ue_najviac(15, "pps_seq_parameter_set_id")?;
        c.bit()?;
        let priznak = c.pozicia();
        if c.bit()? {
            self.pps[id as usize] = Some((telo, None));
            return Ok(None);
        }
        let nove = (0..64u32)
            .rev()
            .find(|n| {
                let obsadene =
                    |p: &Option<(Vec<u8>, Option<u32>)>| p.as_ref().is_some_and(|p| p.1 == Some(*n));
                self.sady.pps[*n as usize].is_none() && !self.pps.iter().any(obsadene)
            })
            .ok_or_else(|| chyba("nie je voľné číslo PPS"))?;
        let mut z = Zapis::default();
        z.ue(nove);
        z.kopiruj(&telo, po_id, priznak);
        z.bit(true);
        z.kopiruj(&telo, priznak + 1, posledna_jednotka(&telo).ok_or_else(|| chyba("prázdna PPS"))?);
        z.zarovnaj();
        self.pps[id as usize] = Some((telo, Some(nove)));
        Ok(Some(z.d))
    }

    /// Ten istý obraz (rámec s dĺžkami jednotiek NAL), ktorý sa po dekódovaní neukáže.
    pub fn skry(&self, ramec: &[u8]) -> Vysledok<Vec<u8>> {
        let jednotky = jednotky_s_dlzkou(ramec, self.dlzka_pola)
            .ok_or_else(|| chyba("poškodené dĺžky jednotiek NAL"))?;
        let mut v = Vec::with_capacity(ramec.len() + 64);
        let mut nezavisly: Option<HlavickaRezu> = None;
        for nal in jednotky {
            let h = HlavickaNal::citaj(nal)?;
            let novy = if h.je_vcl() {
                Some(self.rez(nal, h, &mut nezavisly)?)
            } else {
                if h.typ == typ::PPS {
                    let telo = rbsp(&nal[2..]);
                    let id = Citac::novy(&telo).ue_najviac(63, "pps_pic_parameter_set_id")?;
                    if self.pps[id as usize].as_ref().is_none_or(|p| p.0 != telo) {
                        return Err(chyba("PPS sa počas záznamu mení"));
                    }
                }
                None
            };
            let nal = novy.as_deref().unwrap_or(nal);
            v.extend_from_slice(&(nal.len() as u32).to_be_bytes()[4 - self.dlzka_pola..]);
            v.extend_from_slice(nal);
        }
        Ok(v)
    }

    fn rez(&self, nal: &[u8], h: HlavickaNal, nezavisly: &mut Option<HlavickaRezu>) -> Vysledok<Vec<u8>> {
        let telo = rbsp(&nal[2..]);
        let r = HlavickaRezu::citaj(&telo, h, &self.sady, nezavisly.as_ref())?;
        let (sps, pps) = self.sady.pre_rez(r.pps_id)?;
        let dvojnik = self.pps[r.pps_id as usize].as_ref().and_then(|p| p.1);
        // polohy v hlavičke (§7.3.6.1): číslo PPS a miesto za slice_type
        let mut c = Citac::novy(&telo);
        c.preskoc(1 + usize::from(h.je_irap()))?;
        let pred_id = c.pozicia();
        c.ue()?;
        let po_id = c.pozicia();
        if !r.prvy_v_obraze {
            let (s, v) = sps.ctb_mriezka();
            let bitov_adresy = (s * v).next_power_of_two().ilog2();
            c.preskoc(usize::from(pps.zavisle_rezy) + bitov_adresy as usize)?;
        }
        let koniec =
            posledna_jednotka(&telo[..r.dlzka_rbsp]).ok_or_else(|| chyba("prázdna hlavička rezu"))?;
        let mut z = Zapis::default();
        z.kopiruj(&telo, 0, pred_id);
        z.ue(dvojnik.unwrap_or(r.pps_id));
        if r.zavisly {
            z.kopiruj(&telo, po_id, koniec);
        } else {
            c.preskoc(pps.extra_bity_hlavicky as usize)?;
            c.ue()?;
            z.kopiruj(&telo, po_id, c.pozicia());
            z.bit(false);
            z.kopiruj(&telo, c.pozicia() + usize::from(pps.priznak_vystupu), koniec);
        }
        z.zarovnaj();
        z.d.extend_from_slice(&telo[r.dlzka_rbsp..]);
        if !r.zavisly {
            *nezavisly = Some(r);
        }
        Ok(nal_z_rbsp(&nal[..2], &z.d))
    }
}

/// Kľúčový obraz za spojom dvoch tokov: `CRA` → `BLA_N_LP` (§7.4.2.2, tabuľka 7-1). Dekodér začne počítať poradie
/// odznova a predošlé obrazy ešte ukáže. Hlavička rezu je pri oboch rovnaká. Obrazy, ktoré sa v poradí zobrazenia
/// začínajú pred ním, v toku byť nesmú.
pub fn premenuj_na_bla(hvcc: &[u8], ramec: &mut [u8]) {
    let Some(b) = hvcc.get(21) else { return };
    let sirka = (b & 3) as usize + 1;
    let mut i = 0;
    while let Some(h) = ramec.get(i..i + sirka) {
        let dlzka = h.iter().fold(0usize, |a, b| a << 8 | *b as usize);
        i += sirka;
        if let Some(x) = ramec.get_mut(i).filter(|x| **x >> 1 & 0x3F == typ::CRA_NUT) {
            *x = *x & 0x81 | typ::BLA_N_LP << 1;
        }
        i = i.saturating_add(dlzka);
    }
}

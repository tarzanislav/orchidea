//! Dekodér stopy Vorbis pre prehrávač.

use super::hlavicky::{Nastavenie, Zaklad, rozbal};
use super::podlaha::stupne;
use super::zle;
use crate::opus::dekoder::poradie_vorbis;
use crate::opus::mdct::SpatnaMdct;
use crate::paket::Paket;
use crate::stopa::ParametreZvuku;
use crate::zvuk::{BlokZvuku, DekoderZvuku, RozlozenieKanalov, VzorkyZvuku};
use orchidea_jadro::{Vysledok, matematika as mat};

#[derive(Debug)]
pub struct VorbisDekoder {
    zaklad: Zaklad,
    nastavenie: Nastavenie,
    parametre: ParametreZvuku,
    /// miesto každého kanála toku v spoločnom poradí
    poradie: Vec<usize>,
    stupne: Vec<f32>,
    mdct: [SpatnaMdct; 2],
    /// stúpajúca polovica okna krátkeho a dlhého bloku
    okna: [Vec<f32>; 2],
    /// pravé polovice predošlého bloku po kanáloch; prázdne = nie je na čo nadviazať
    predosle: Vec<Vec<f32>>,
    /// prvá hlavička nového článku živého prúdu, kým nepríde tretia
    novy_zaklad: Option<Zaklad>,
}

/// Časť 4.3.1: okno, ktorého druhé mocniny so susedným oknom dávajú spolu jednotku.
fn okno(n: usize) -> Vec<f32> {
    let stvrt = std::f64::consts::FRAC_PI_2;
    (0..n)
        .map(|i| {
            let s = mat::sin((i as f64 + 0.5) / n as f64 * stvrt);
            mat::sin(stvrt * s * s) as f32
        })
        .collect()
}

/// Spätné spojenie dvojice kanálov (časť 4.3.5).
fn rozpoj(velkost: &mut [f32], uhol: &mut [f32]) {
    for (m, a) in velkost.iter_mut().zip(uhol) {
        let (v, u) = (*m, *a);
        let druhy = if (v > 0.0) == (u > 0.0) { v - u } else { v + u };
        (*m, *a) = if u > 0.0 { (v, druhy) } else { (druhy, v) };
    }
}

impl VorbisDekoder {
    /// `konfiguracia`: tri hlavičky v jednom bloku ([`super::hlavicky::zabal`], v Matroske CodecPrivate).
    pub fn novy(konfiguracia: &[u8]) -> Vysledok<VorbisDekoder> {
        let [prva, _, tretia] = rozbal(konfiguracia).ok_or_else(|| zle("konfigurácia"))?;
        let zaklad = Zaklad::z_paketu(prva)?;
        Self::z_hlaviciek(zaklad, Nastavenie::z_paketu(tretia, &zaklad)?)
    }

    fn z_hlaviciek(zaklad: Zaklad, nastavenie: Nastavenie) -> Vysledok<VorbisDekoder> {
        let kanalov = zaklad.kanalov as u8;
        let rozlozenie = RozlozenieKanalov::predvolene(kanalov).ok_or_else(|| zle("počet kanálov"))?;
        Ok(VorbisDekoder {
            parametre: ParametreZvuku { frekvencia: zaklad.frekvencia, kanalov, rozlozenie, bitov: None },
            poradie: poradie_vorbis(kanalov),
            stupne: stupne(),
            mdct: zaklad.bloky.map(|b| SpatnaMdct::nova(b / 2)),
            okna: zaklad.bloky.map(|b| okno(b / 2)),
            predosle: Vec::new(),
            novy_zaklad: None,
            zaklad,
            nastavenie,
        })
    }

    /// Živý prúd posiela hlavičky novej skladby medzi zvukom.
    fn hlavicka(&mut self, d: &[u8]) -> Vysledok<()> {
        match (d.first(), self.novy_zaklad.take()) {
            (Some(1), _) => self.novy_zaklad = Some(Zaklad::z_paketu(d)?),
            (Some(5), Some(z)) => *self = Self::z_hlaviciek(z, Nastavenie::z_paketu(d, &z)?)?,
            (Some(3), z) => self.novy_zaklad = z,
            _ => return Err(zle("paket nenesie zvuk")),
        }
        Ok(())
    }

    /// Spektrum každého kanála (polovica bloku); `None` = kanál mlčí. Druhá hodnota: blok je dlhý.
    fn spektrum(&self, d: &[u8]) -> Vysledok<(Vec<Option<Vec<f32>>>, bool)> {
        let s = &self.nastavenie;
        let (rezim, mut b) = s.rezim(d).ok_or_else(|| zle("režim bloku"))?;
        if rezim.dlhy {
            // dĺžky susedov; prekrytie sa riadi skutočnými susedmi, aby sedelo aj po strate
            b.citaj(2).ok_or_else(|| zle("krátky paket"))?;
        }
        let n = self.zaklad.bloky[usize::from(rezim.dlhy)] / 2;
        let m = &s.mapovania[rezim.mapovanie];
        let mut krivky = Vec::new();
        for &skupina in &m.kanaly {
            let mut k = vec![0.0; n];
            let podlaha = &s.podlahy[m.skupiny[skupina].podlaha];
            krivky.push(podlaha.dekoduj(&mut b, &s.knihy, &self.stupne, rezim.dlhy, &mut k).then_some(k));
        }
        // zvyšok dvojice treba celý, aj keď jeden z nej mlčí
        let mut treba: Vec<bool> = krivky.iter().map(Option::is_some).collect();
        for &(v, u) in &m.dvojice {
            let spolu = treba[v] || treba[u];
            (treba[v], treba[u]) = (spolu, spolu);
        }
        let mut zvysky = vec![vec![0.0; n]; self.zaklad.kanalov];
        for (i, skupina) in m.skupiny.iter().enumerate() {
            let clenovia = zvysky.iter_mut().zip(&treba).zip(&m.kanaly).filter(|(_, k)| **k == i);
            let mut clenovia: Vec<_> = clenovia.map(|((z, t), _)| (*t, &mut z[..])).collect();
            s.zvysky[skupina.zvysok].dekoduj(&mut b, &s.knihy, &mut clenovia);
        }
        for &(v, u) in m.dvojice.iter().rev() {
            if let Ok([v, u]) = zvysky.get_disjoint_mut([v, u]) {
                rozpoj(v, u);
            }
        }
        for (k, z) in krivky.iter_mut().zip(&zvysky) {
            if let Some(k) = k {
                k.iter_mut().zip(z).for_each(|(k, z)| *k *= z);
            }
        }
        Ok((krivky, rezim.dlhy))
    }

    /// Blok do vzoriek: nadviaže na predošlý a odloží svoju pravú polovicu. Vráti počet rámcov.
    fn preloz(&mut self, spektrum: &[Option<Vec<f32>>], dlhy: bool, von: &mut Vec<f32>) -> usize {
        let i = usize::from(dlhy);
        let n = self.zaklad.bloky[i] / 2;
        let pred = self.predosle.first().map_or(0, Vec::len);
        let ramcov = if pred > 0 { (pred + n) / 2 } else { 0 };
        von.resize(ramcov * spektrum.len(), 0.0);
        self.predosle.resize(spektrum.len(), Vec::new());
        let mut u = vec![0.0; n];
        let mut lava = vec![0.0; n];
        for (c, s) in spektrum.iter().enumerate() {
            match s {
                Some(s) => self.mdct[i].dct4(s, 1, &mut u),
                None => u.fill(0.0),
            }
            let pol = n / 2;
            if ramcov > 0 {
                // ľavá polovica bloku zo súmernosti: druhá polovica u a tá istá odzadu so znamienkom
                lava[..pol].copy_from_slice(&u[pol..]);
                lava[pol..].iter_mut().zip(u[pol..].iter().rev()).for_each(|(l, u)| *l = -u);
                let von = &mut von[self.poradie[c] * ramcov..][..ramcov];
                let okno = &self.okna[usize::from(pred.min(n) > self.okna[0].len())];
                prekry(&self.predosle[c], &lava, okno, von);
            }
            let prava = &mut self.predosle[c];
            prava.clear();
            prava.extend(u[..pol].iter().rev().chain(&u[..pol]).map(|x| -x));
        }
        ramcov
    }
}

/// Prekrytie pravej polovice predošlého bloku s ľavou polovicou nového; stredy ich šikmých častí sa kryjú.
fn prekry(prava: &[f32], lava: &[f32], okno: &[f32], von: &mut [f32]) {
    let w = okno.len();
    let zac = (prava.len() - w) / 2;
    let lava = &lava[(lava.len() - w) / 2..];
    von[..zac].copy_from_slice(&prava[..zac]);
    for (i, z) in von[zac..zac + w].iter_mut().enumerate() {
        *z = prava[zac + i] * okno[w - 1 - i] + lava[i] * okno[i];
    }
    let zvysok = &mut von[zac + w..];
    let n = zvysok.len();
    zvysok.copy_from_slice(&lava[w..w + n]);
}

impl DekoderZvuku for VorbisDekoder {
    fn parametre(&self) -> &ParametreZvuku {
        &self.parametre
    }

    fn dekoduj(&mut self, paket: &Paket, vystup: &mut BlokZvuku) -> Vysledok<()> {
        let mut data = match std::mem::replace(&mut vystup.vzorky, VzorkyZvuku::F32(Vec::new())) {
            VzorkyZvuku::F32(v) => v,
            VzorkyZvuku::Cele { .. } => Vec::new(),
        };
        data.clear();
        vystup.ramcov = 0;
        if paket.data.first().is_some_and(|x| x & 1 == 1) {
            self.hlavicka(&paket.data)?;
        } else {
            let (spektrum, dlhy) = self.spektrum(&paket.data)?;
            vystup.ramcov = self.preloz(&spektrum, dlhy, &mut data);
        }
        vystup.frekvencia = self.parametre.frekvencia;
        vystup.rozlozenie = self.parametre.rozlozenie;
        vystup.vzorky = VzorkyZvuku::F32(data);
        crate::zvuk::orez(vystup, paket.orezat_zaciatok as usize, paket.orezat_koniec as usize);
        Ok(())
    }

    /// Prvý blok po posune nedá nič, druhý je už celý.
    fn predbeh_ns(&self) -> i64 {
        self.zaklad.bloky[1] as i64 * 1_000_000_000 / i64::from(self.zaklad.frekvencia)
    }

    fn reset(&mut self) {
        self.predosle.clear();
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn okno_a_prekrytie() {
        let o = okno(128);
        assert!((0..128).all(|i| (o[i] * o[i] + o[127 - i] * o[127 - i] - 1.0).abs() < 1e-6));
        // dlhý blok za krátkym: 32 + 128 vzoriek, šikmá časť len 64
        let mut von = vec![0.0; 160];
        prekry(&[1.0; 64], &[2.0; 256], &okno(64), &mut von);
        assert!((von[32] - 2.1).abs() < 0.8 && von[64..].iter().all(|x| *x == 2.0));
        let mut von = vec![0.0; 160];
        prekry(&[1.0; 256], &[2.0; 64], &okno(64), &mut von);
        assert!(von[..96].iter().all(|x| *x == 1.0) && von[96] != 1.0);
    }

    #[test]
    fn spojenie_kanalov() {
        // (veľkosť, uhol) → (ľavý, pravý) vo všetkých štyroch prípadoch normy
        let mut m = [5.0, 5.0, -5.0, -5.0, 0.0, 0.0];
        let mut a = [2.0, -2.0, 2.0, -2.0, 2.0, 0.0];
        rozpoj(&mut m, &mut a);
        assert_eq!(m, [5.0, 3.0, -5.0, -3.0, 0.0, 0.0]);
        assert_eq!(a, [3.0, 5.0, -3.0, -5.0, 2.0, 0.0]);
    }
}

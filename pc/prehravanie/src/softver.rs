// SPDX-License-Identifier: Apache-2.0
//! **Dekódovanie procesorom** vlastnými dekodérmi: H.264, keď to grafická karta nevie alebo jej ovládač chýba,
//! a MPEG-2, MPEG-1, MPEG-4 časť 2 (DivX, Xvid), VP8 a Motion JPEG vždy, lebo je to pre procesor málo práce (MPEG-2
//! 1080i asi 7 ms, VP8 1080p asi 12 ms na snímku).
//!
//! HEVC tu nie je: softvérový dekodér HEVC má v projekte výnimku len pre krabičky (R214).

use crate::dekodovanie::Dekodovac;
use orchidea_formaty::jpeg::film as mjpeg;
use orchidea_formaty::obraz::Limity;
use orchidea_formaty::webp::vp8::film as vp8;
use orchidea_h264::Sps;
use orchidea_h264::nal::typ;
use orchidea_h264::rozsah::over_sps;
use orchidea_h264_dekoder::{Dekoder, Obraz};
use orchidea_hevc::nal::jednotky_annex_b;
use orchidea_hevc::{PopisObrazu, rbsp};
use orchidea_mpeg2_dekoder as mpeg2;
use orchidea_mpeg4_dekoder as mpeg4;
use std::sync::{Arc, Mutex, PoisonError};

/// Koľko hotových snímok smie naraz čakať na zobrazenie.
const NAJVIAC_SNIMOK: usize = 8;

/// Pamäť po zobrazených snímkach; ďalšia snímka ju použije znova.
type Zasoba = Mutex<Vec<Vec<u8>>>;

/// Viditeľná časť snímky v tvare NV12: jas a za ním striedavo Cb a Cr.
pub struct SnimkaPamate {
    pub sirka: u32,
    pub vyska: u32,
    pub popis: PopisObrazu,
    /// prekladaný obraz: `Some(true)` = horné pole je skôr
    pub polia: Option<bool>,
    data: Vec<u8>,
    zasoba: Arc<Zasoba>,
}

fn krok(sirka: u32) -> usize {
    sirka.div_ceil(2) as usize * 2
}

impl SnimkaPamate {
    /// `zapis` dostane roviny jasu a farby s krokom riadkov; keď sa mu nepodaria, snímka nebude.
    fn nova(
        zasoba: &Arc<Zasoba>,
        (sirka, vyska): (usize, usize),
        popis: PopisObrazu,
        polia: Option<bool>,
        zapis: impl FnOnce(&mut [u8], &mut [u8], usize) -> Result<(), String>,
    ) -> Option<Self> {
        let k = krok(sirka as u32);
        let mut data = zasoba.lock().unwrap_or_else(PoisonError::into_inner).pop().unwrap_or_default();
        data.resize(k * (vyska + vyska.div_ceil(2)), 0);
        let (jas, farba) = data.split_at_mut(k * vyska);
        let zapisane = zapis(jas, farba, k).is_ok();
        let s = Self { sirka: sirka as u32, vyska: vyska as u32, popis, polia, data, zasoba: zasoba.clone() };
        zapisane.then_some(s)
    }

    /// Bajtov na riadok jasu aj farby.
    pub fn krok(&self) -> usize {
        krok(self.sirka)
    }

    pub fn jas(&self) -> &[u8] {
        &self.data[..self.krok() * self.vyska as usize]
    }

    pub fn farba(&self) -> &[u8] {
        &self.data[self.krok() * self.vyska as usize..]
    }
}

impl Drop for SnimkaPamate {
    fn drop(&mut self) {
        let data = std::mem::take(&mut self.data);
        self.zasoba.lock().unwrap_or_else(PoisonError::into_inner).push(data);
    }
}

pub struct SoftverH264 {
    dekoder: Dekoder,
    zasoba: Arc<Zasoba>,
    len_prechod: bool,
}

impl Default for SoftverH264 {
    fn default() -> Self {
        Self { dekoder: Dekoder::na_prehravanie(), zasoba: Arc::default(), len_prechod: false }
    }
}

impl SoftverH264 {
    fn vydaj(&self, obrazy: Vec<Obraz>, von: &mut Vec<(u64, SnimkaPamate)>) {
        for o in obrazy {
            let rozmer = (o.sirka_okna(), o.vyska_okna());
            let Some(id) = o.id_paketu().filter(|_| rozmer.0 > 0 && rozmer.1 > 0) else { continue };
            // zápis počká, kým sa obraz dodekóduje
            let s = SnimkaPamate::nova(&self.zasoba, rozmer, o.popis(), o.polia, |jas, farba, k| {
                o.zapis_nv12(jas, k, farba, k)
            });
            von.extend(s.map(|s| (id, s)));
        }
    }
}

/// Druh obrazu, ktorý dekodér nerobí (napríklad 10 bitov). On ho len potichu preskočí a film by ostal stáť; takto
/// prehrávač vie, že má hrať aspoň zvuk a povedať prečo.
fn v_rozsahu(nal: &[u8]) -> Result<(), String> {
    match nal.split_first() {
        Some((h, d)) if h & 31 == typ::SPS => {
            Sps::citaj(&rbsp(d)).map_or(Ok(()), |s| over_sps(&s)).map_err(|m| m.to_string())
        }
        _ => Ok(()),
    }
}

impl Dekodovac for SoftverH264 {
    type Snimka = SnimkaPamate;

    fn volno(&self) -> bool {
        // každá živá snímka drží jeden odkaz na zásobu
        Arc::strong_count(&self.zasoba) <= NAJVIAC_SNIMOK
    }

    fn paket(
        &mut self,
        data: &[u8],
        id: u64,
        len_prechod: bool,
        von: &mut Vec<(u64, SnimkaPamate)>,
    ) -> Result<(), String> {
        if len_prechod != self.len_prechod {
            self.len_prechod = len_prechod;
            self.dekoder.preskakuj_nereferencne(len_prechod);
        }
        for n in jednotky_annex_b(data) {
            v_rozsahu(n)?;
            let obrazy = self.dekoder.nal_s_id(n, id);
            self.vydaj(obrazy, von);
        }
        Ok(())
    }

    fn koniec(&mut self, von: &mut Vec<(u64, SnimkaPamate)>) -> Result<(), String> {
        let obrazy = self.dekoder.koniec();
        self.vydaj(obrazy, von);
        Ok(())
    }

    fn posun(&mut self) {
        self.dekoder.reset();
    }
}

/// Tri roviny (údaje a krok riadkov) ako NV12; farba má v každom riadku `krok / 2` vzoriek.
fn z_rovin(jas: &mut [u8], farba: &mut [u8], krok: usize, sirka: usize, [y, u, v]: [(&[u8], usize); 3]) {
    for (c, z) in jas.chunks_mut(krok).zip(y.0.chunks_exact(y.1)) {
        c[..sirka].copy_from_slice(&z[..sirka]);
    }
    let farby = u.0.chunks_exact(u.1).zip(v.0.chunks_exact(v.1));
    for (c, (b, r)) in farba.chunks_mut(krok).zip(farby) {
        for (c, (b, r)) in c.as_chunks_mut::<2>().0.iter_mut().zip(b.iter().zip(r)) {
            *c = [*b, *r];
        }
    }
}

/// Motion JPEG: každý paket je samostatná snímka (staré fotoaparáty a webkamery).
#[derive(Default)]
pub struct SoftverMjpeg {
    zasoba: Arc<Zasoba>,
    skryte: Vec<u64>,
}

/// Najväčšia snímka Motion JPEG a VP8: 8K, spolu s koeficientmi do 512 MB.
const NAJVIAC_OBRAZ: Limity = Limity { pixelov: 8_192 * 4_608, bajtov: 512 << 20, metadat: 1 << 20 };

impl Dekodovac for SoftverMjpeg {
    type Snimka = SnimkaPamate;

    fn volno(&self) -> bool {
        Arc::strong_count(&self.zasoba) <= NAJVIAC_SNIMOK
    }

    fn paket(
        &mut self,
        data: &[u8],
        id: u64,
        len_prechod: bool,
        von: &mut Vec<(u64, SnimkaPamate)>,
    ) -> Result<(), String> {
        // poškodená alebo prázdna snímka (fotoaparát ju vynechal): ostane vidno predošlú
        let snimka = if len_prechod { None } else { mjpeg::citaj(data, &NAJVIAC_OBRAZ).ok() };
        let Some(s) = snimka else {
            self.skryte.push(id);
            return Ok(());
        };
        // JFIF: plný rozsah, matica BT.601
        let popis = PopisObrazu::nove(Some((1, 1, 6)), true, None);
        let polovica = s.sirka.div_ceil(2);
        let hotova =
            SnimkaPamate::nova(&self.zasoba, (s.sirka, s.vyska), popis, s.polia, |jas, farba, krok| {
                let [y, u, v] = &s.roviny;
                z_rovin(jas, farba, krok, s.sirka, [(y, s.sirka), (u, polovica), (v, polovica)]);
                Ok(())
            });
        von.extend(hotova.map(|h| (id, h)));
        Ok(())
    }

    fn koniec(&mut self, _: &mut Vec<(u64, SnimkaPamate)>) -> Result<(), String> {
        Ok(())
    }

    fn skryte(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.skryte)
    }

    fn posun(&mut self) {}
}

/// VP8: staršie súbory WebM.
pub struct SoftverVp8 {
    dekoder: vp8::Dekoder,
    zasoba: Arc<Zasoba>,
    skryte: Vec<u64>,
}

impl Default for SoftverVp8 {
    fn default() -> Self {
        Self { dekoder: vp8::Dekoder::novy(NAJVIAC_OBRAZ), zasoba: Arc::default(), skryte: Vec::new() }
    }
}

impl Dekodovac for SoftverVp8 {
    type Snimka = SnimkaPamate;

    fn volno(&self) -> bool {
        Arc::strong_count(&self.zasoba) <= NAJVIAC_SNIMOK
    }

    fn paket(
        &mut self,
        data: &[u8],
        id: u64,
        len_prechod: bool,
        von: &mut Vec<(u64, SnimkaPamate)>,
    ) -> Result<(), String> {
        // chybný paket: ostane vidno predošlú snímku; skrytá snímka je len predloha ďalších
        let Some(s) = self.dekoder.dekoduj(data).ok().filter(|(_, ukazat)| *ukazat && !len_prechod) else {
            self.skryte.push(id);
            return Ok(());
        };
        let s = s.0;
        // norma pozná len BT.601 v obmedzenom rozsahu
        let popis = PopisObrazu::nove(Some((1, 1, 6)), false, None);
        let hotova = SnimkaPamate::nova(&self.zasoba, (s.sirka, s.vyska), popis, None, |jas, farba, krok| {
            z_rovin(jas, farba, krok, s.sirka, [(&s.y, s.y_krok), (&s.u, s.uv_krok), (&s.v, s.uv_krok)]);
            Ok(())
        });
        von.extend(hotova.map(|h| (id, h)));
        Ok(())
    }

    fn koniec(&mut self, _: &mut Vec<(u64, SnimkaPamate)>) -> Result<(), String> {
        Ok(())
    }

    fn skryte(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.skryte)
    }

    fn posun(&mut self) {
        self.dekoder.reset();
    }
}

/// MPEG-2 a MPEG-1: staršie stanice, DVD a súbory MPG.
pub type SoftverMpeg2 = SoftverStarsi<mpeg2::Dekoder>;
/// MPEG-4 časť 2: súbory AVI s obrazom DivX a Xvid.
pub type SoftverMpeg4 = SoftverStarsi<mpeg4::Dekoder>;

/// Čo majú dekodéry MPEG-2 a MPEG-4 spoločné.
pub trait StarsiDekoder: Default {
    fn paket(&mut self, d: &[u8], id: u64) -> Result<Vec<mpeg2::Obraz>, String>;
    fn koniec(&mut self) -> Vec<mpeg2::Obraz>;
    fn preskakuj_b(&mut self, ano: bool);
    fn skryte(&mut self) -> Vec<u64>;
    fn reset(&mut self);
}

macro_rules! starsi {
    ($d:ty) => {
        impl StarsiDekoder for $d {
            fn paket(&mut self, d: &[u8], id: u64) -> Result<Vec<mpeg2::Obraz>, String> {
                self.paket(d, id)
            }
            fn koniec(&mut self) -> Vec<mpeg2::Obraz> {
                self.koniec()
            }
            fn preskakuj_b(&mut self, ano: bool) {
                self.preskakuj_b(ano);
            }
            fn skryte(&mut self) -> Vec<u64> {
                self.skryte()
            }
            fn reset(&mut self) {
                self.reset();
            }
        }
    };
}
starsi!(mpeg2::Dekoder);
starsi!(mpeg4::Dekoder);

#[derive(Default)]
pub struct SoftverStarsi<D> {
    dekoder: D,
    zasoba: Arc<Zasoba>,
}

impl<D> SoftverStarsi<D> {
    fn vydaj(&self, obrazy: Vec<mpeg2::Obraz>, von: &mut Vec<(u64, SnimkaPamate)>) {
        for o in obrazy {
            let s =
                SnimkaPamate::nova(&self.zasoba, (o.sirka, o.vyska), o.popis, o.polia, |jas, farba, k| {
                    o.zapis_nv12(jas, k, farba, k)
                });
            von.extend(s.map(|s| (o.id, s)));
        }
    }
}

impl<D: StarsiDekoder> Dekodovac for SoftverStarsi<D> {
    type Snimka = SnimkaPamate;

    fn volno(&self) -> bool {
        Arc::strong_count(&self.zasoba) <= NAJVIAC_SNIMOK
    }

    fn paket(
        &mut self,
        data: &[u8],
        id: u64,
        len_prechod: bool,
        von: &mut Vec<(u64, SnimkaPamate)>,
    ) -> Result<(), String> {
        self.dekoder.preskakuj_b(len_prechod);
        let obrazy = self.dekoder.paket(data, id)?;
        self.vydaj(obrazy, von);
        Ok(())
    }

    fn koniec(&mut self, von: &mut Vec<(u64, SnimkaPamate)>) -> Result<(), String> {
        let obrazy = self.dekoder.koniec();
        self.vydaj(obrazy, von);
        Ok(())
    }

    fn skryte(&mut self) -> Vec<u64> {
        self.dekoder.skryte()
    }

    fn posun(&mut self) {
        self.dekoder.reset();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod skusky {
    use super::*;

    /// Celý malý tok (48 × 32, s obrazmi B) cez rozhranie prehrávača: rovnaké snímky ako priamo z dekodéra.
    #[test]
    fn rovnake_snimky_ako_dekoder() {
        let tok = include_bytes!("../../../h264-dekoder/skusky/mini_b.264");
        let nal = jednotky_annex_b(tok);
        let mut priamo = Vec::new();
        let mut d = Dekoder::na_prehravanie();
        let mut obrazy: Vec<Obraz> =
            nal.iter().enumerate().flat_map(|(i, n)| d.nal_s_id(n, i as u64)).collect();
        obrazy.extend(d.koniec());
        for o in &obrazy {
            let mut v = vec![0; 48 * 48];
            let (y, uv) = v.split_at_mut(48 * 32);
            o.zapis_nv12(y, 48, uv, 48).unwrap();
            priamo.push((o.id_paketu().unwrap(), v));
        }
        assert!(priamo.len() > 2);

        let mut s = SoftverH264::default();
        let mut nase = Vec::new();
        // druhý prechod po posune musí dať to isté a použiť vrátenú pamäť
        for _ in 0..2 {
            let mut von = Vec::new();
            for (i, n) in nal.iter().enumerate() {
                let mut paket = vec![0, 0, 0, 1];
                paket.extend_from_slice(n);
                s.paket(&paket, i as u64, false, &mut von).unwrap();
            }
            s.koniec(&mut von).unwrap();
            nase = von.iter().map(|(id, o)| (*id, [o.jas(), o.farba()].concat())).collect();
            assert_eq!(s.volno(), von.len() < NAJVIAC_SNIMOK);
            drop(von);
            assert!(s.volno());
            s.posun();
        }
        assert_eq!(nase, priamo);
        assert!(s.zasoba.lock().unwrap().len() <= priamo.len(), "pamäť sa používa znova");
    }

    /// VP8 s nepárnym rozmerom a skrytými snímkami: každý paket sa ohlási raz, po posune sa čaká na kľúčovú snímku.
    #[test]
    fn vp8_snimky_a_skryte() {
        let ivf = include_bytes!("../../../formaty/tests/data/vp8/nahodny_0.ivf");
        let mut pakety = Vec::new();
        let mut d = &ivf[32..];
        while let Some((h, po)) = d.split_first_chunk::<12>() {
            let (p, dalej) = po.split_at(u32::from_le_bytes([h[0], h[1], h[2], h[3]]) as usize);
            pakety.push(p);
            d = dalej;
        }
        let mut priamo = vp8::Dekoder::novy(NAJVIAC_OBRAZ);
        let mut s = SoftverVp8::default();
        for (i, p) in pakety.iter().enumerate() {
            let (o, ukazat) = priamo.dekoduj(p).unwrap();
            let mut von = Vec::new();
            s.paket(p, i as u64, false, &mut von).unwrap();
            assert_eq!((von.len(), s.skryte().len()), if ukazat { (1, 0) } else { (0, 1) });
            let Some((_, n)) = von.pop() else { continue };
            assert_eq!((n.sirka, n.vyska, n.krok()), (31, 29, 32));
            for y in 0..29 {
                assert_eq!(n.jas()[y * 32..][..31], o.y[y * o.y_krok..][..31]);
            }
            for (i, c) in n.farba().as_chunks::<2>().0.iter().enumerate() {
                let j = i / 16 * o.uv_krok + i % 16;
                assert_eq!(*c, [o.u[j], o.v[j]]);
            }
        }
        s.posun();
        let mut von = Vec::new();
        s.paket(pakety[1], 1, false, &mut von).unwrap();
        s.paket(pakety[0], 2, true, &mut von).unwrap();
        assert!(von.is_empty());
        assert_eq!(s.skryte(), [1, 2]);
        s.paket(pakety[1], 3, false, &mut von).unwrap();
        assert_eq!(von.len() + s.skryte().len(), 1);
    }

    /// Film s 10 bitmi (H.264 High 10) dekodér nerobí; prehrávač sa to musí dozvedieť hneď.
    #[test]
    fn druh_obrazu_mimo_rozsahu() {
        let sada = [
            0, 0, 0, 1, 0x67, 0x6e, 0x00, 0x0c, 0xa6, 0xcd, 0x94, 0x14, 0x19, 0xf9, 0xf0, 0x11, 0x00, 0x00,
            0x03, 0x00, 0x01, 0x00, 0x00, 0x03, 0x00, 0x32, 0x0f, 0x14, 0x29, 0x96,
        ];
        let mut von = Vec::new();
        let e = SoftverH264::default().paket(&sada, 1, false, &mut von).unwrap_err();
        assert!(e.contains("110") && von.is_empty(), "{e}");
    }
}

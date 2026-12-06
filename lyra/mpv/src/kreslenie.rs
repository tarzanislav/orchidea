//! **Vykresľovací kontext** (`mpv_render_context`, render.h) – bezpečná strana: OpenGL ES 2.0 cez balík
//! KRESLENIE (funkcie GL dodá aplikácia, kreslí sa do jej rámca FBO) alebo softvérové kreslenie do pamäte
//! (`MPV_RENDER_API_TYPE_SW` – záložná cesta media_kit, inventár §5.6).
//!
//! Kreslí sa vždy posledná snímka zo schránky ([`crate::video::VystupVidea`]); textúra sa nahrá len pri zmene.
//! Kreslenie nikdy nečaká na prehrávač (`BLOCK_FOR_TARGET_TIME` sa neblokuje – media_kit dáva 0).
//! Titulky ([`crate::titulky::VystupTitulkov`]) sa nad snímku prikryjú ako bitmapa, ktorá sa rastruje (a pri
//! OpenGL ES nahrá do textúry) len pri zmene titulku, volieb alebo rozmeru rámca.

use crate::hodnota::Chyba;
use crate::klient::zamkni;
use crate::titulky::{Bitmapa, VystupTitulkov, rastruj, zloz_sw};
use crate::video::VystupVidea;
use sklenik_kreslenie::farby::Norma;
use sklenik_kreslenie::gl::{Gl, Kreslic, SnimkaNv12};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug)]
struct StavGl {
    kreslic: Kreslic,
    nahrata: u64,
    /// bitmapa titulkov nahratá do textúry prekryvu
    prekryv: Option<Arc<Bitmapa>>,
}

/// Kľúč bitmapy titulkov: poradie zmeny titulkov, rámec a rozmer videa.
type KlucBitmapy = (u64, usize, usize, Option<(u32, u32)>);

#[derive(Debug)]
enum Druh {
    Gl(Box<Mutex<StavGl>>),
    Softverovy,
}

/// Vykresľovací kontext jednej rukoväte.
#[derive(Debug)]
pub struct KontextKreslenia {
    pub(crate) video: Arc<VystupVidea>,
    titulky: Arc<VystupTitulkov>,
    druh: Druh,
    /// Poradie snímky pri poslednom kreslení (`mpv_render_context_update` – je nová?).
    nakreslena: AtomicU64,
    /// Poradie titulkov pri poslednom kreslení.
    nakreslene_titulky: AtomicU64,
    /// Posledná bitmapa titulkov (rastruje sa len pri zmene kľúča).
    bitmapa: Mutex<Option<(KlucBitmapy, Option<Arc<Bitmapa>>)>>,
}

/// Čierna snímka 2×2 (Y' 16, Cb Cr 128) – po konci súboru rámec ostane čierny.
const CIERNA: [u8; 6] = [16, 16, 16, 16, 128, 128];

impl KontextKreslenia {
    /// Kontext OpenGL ES – volá sa s aktuálnym kontextom GL aplikácie (shadery a textúry vzniknú v ňom).
    pub fn opengl(
        video: Arc<VystupVidea>,
        titulky: Arc<VystupTitulkov>,
        gl: Gl,
    ) -> Result<KontextKreslenia, String> {
        let kreslic = Kreslic::novy(gl)?;
        let stav = StavGl { kreslic, nahrata: u64::MAX, prekryv: None };
        Ok(KontextKreslenia::novy(video, titulky, Druh::Gl(Box::new(Mutex::new(stav)))))
    }

    pub fn softverovy(video: Arc<VystupVidea>, titulky: Arc<VystupTitulkov>) -> KontextKreslenia {
        KontextKreslenia::novy(video, titulky, Druh::Softverovy)
    }

    fn novy(video: Arc<VystupVidea>, titulky: Arc<VystupTitulkov>, druh: Druh) -> KontextKreslenia {
        KontextKreslenia {
            video,
            titulky,
            druh,
            nakreslena: AtomicU64::new(u64::MAX),
            nakreslene_titulky: AtomicU64::new(u64::MAX),
            bitmapa: Mutex::new(None),
        }
    }

    /// Bitmapa titulkov pre rámec `w`×`h` (z pamäte, ak sa nič nezmenilo); zapíše poradie nakreslených titulkov.
    fn bitmapa_titulkov(&self, w: usize, h: usize, video: Option<(u32, u32)>) -> Option<Arc<Bitmapa>> {
        let poradie = self.titulky.poradie();
        let kluc = (poradie, w, h, video);
        let mut g = zamkni(&self.bitmapa);
        let b = match g.as_ref() {
            Some((k, b)) if *k == kluc => b.clone(),
            _ => {
                let (obsah, volby) = self.titulky.aktualne();
                let b = obsah.and_then(|o| rastruj(&o, volby, video, w, h)).map(Arc::new);
                *g = Some((kluc, b.clone()));
                b
            }
        };
        self.nakreslene_titulky.store(poradie, Ordering::Release);
        b
    }

    pub fn je_gl(&self) -> bool {
        matches!(self.druh, Druh::Gl(_))
    }

    /// Je v schránke snímka, ktorá ešte nebola nakreslená (`MPV_RENDER_UPDATE_FRAME`)?
    pub fn ma_novu(&self) -> bool {
        self.video.poradie() != self.nakreslena.load(Ordering::Acquire)
            || self.titulky.poradie() != self.nakreslene_titulky.load(Ordering::Acquire)
    }

    /// Nakreslí do rámca `fbo` (w×h) aplikácie; `prevratit_y` = `MPV_RENDER_PARAM_FLIP_Y`.
    pub fn kresli_gl(&self, fbo: u32, w: i32, h: i32, prevratit_y: bool) -> Result<(), Chyba> {
        let Druh::Gl(stav) = &self.druh else { return Err(Chyba::ZlyParameter) };
        if w <= 0 || h <= 0 {
            return Err(Chyba::ZlyParameter);
        }
        let mut g = zamkni(stav);
        let poradie = self.video.poradie();
        let snimka = self.video.aktualna();
        if poradie != g.nahrata {
            let r = match &snimka {
                Some(s) => s.pouzi(|n| g.kreslic.nahraj(n)),
                None => g.kreslic.nahraj(&SnimkaNv12 {
                    sirka: 2,
                    vyska: 2,
                    jas: &CIERNA[..4],
                    krok_jas: 2,
                    farba: &CIERNA[4..],
                    krok_farba: 2,
                    norma: Norma::Bt709,
                }),
            };
            if r.is_err() {
                return Err(Chyba::Vseobecna);
            }
            g.nahrata = poradie;
        }
        g.kreslic.kresli(fbo, w, h, prevratit_y);
        let video = snimka.as_ref().map(|s| (s.sirka, s.vyska));
        if let Some(b) = self.bitmapa_titulkov(w as usize, h as usize, video) {
            // textúra prekryvu sa nahrá len pri novej bitmape
            if !g.prekryv.as_ref().is_some_and(|p| Arc::ptr_eq(p, &b)) {
                if g.kreslic.nahraj_prekryv(b.sirka as u32, b.vyska as u32, &b.rgba).is_err() {
                    return Err(Chyba::Vseobecna);
                }
                g.prekryv = Some(b.clone());
            }
            g.kreslic.kresli_prekryv(fbo, w, h, prevratit_y, (b.x, b.y, b.sirka as i32, b.vyska as i32));
        }
        self.nakreslena.store(poradie, Ordering::Release);
        Ok(())
    }

    /// Softvérové kreslenie do pamäte `ciel` (w×h bodov po 4 bajtoch, krok riadku `krok`); `format` = `rgb0`,
    /// `bgr0`, `rgba`, `bgra`, `0rgb`, `0bgr`.
    pub fn kresli_sw(
        &self,
        w: usize,
        h: usize,
        format: &str,
        krok: usize,
        ciel: &mut [u8],
    ) -> Result<(), Chyba> {
        let poradie = match format {
            "rgb0" | "rgba" => [0, 1, 2, 3],
            "bgr0" | "bgra" => [2, 1, 0, 3],
            "0rgb" | "argb" => [1, 2, 3, 0],
            "0bgr" | "abgr" => [3, 2, 1, 0],
            _ => return Err(Chyba::Nepodporovane),
        };
        if w == 0 || h == 0 || krok < w * 4 || ciel.len() < krok * (h - 1) + w * 4 {
            return Err(Chyba::ZlyParameter);
        }
        let p = self.video.poradie();
        let snimka = self.video.aktualna();
        match &snimka {
            Some(s) => s.kresli_sw(w, h, krok, poradie, ciel),
            None => {
                for r in 0..h {
                    for b in ciel[r * krok..r * krok + w * 4].chunks_exact_mut(4) {
                        b.fill(0);
                        b[poradie[3]] = 255;
                    }
                }
            }
        }
        if let Some(b) = self.bitmapa_titulkov(w, h, snimka.as_ref().map(|s| (s.sirka, s.vyska))) {
            zloz_sw(&b, w, h, krok, poradie, ciel);
        }
        self.nakreslena.store(p, Ordering::Release);
        Ok(())
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::video::{Snimka, skusobny_obraz};

    #[test]
    fn softverove_kreslenie_novej_snimky() {
        let v = Arc::new(VystupVidea::novy());
        let t = Arc::new(VystupTitulkov::novy());
        let k = KontextKreslenia::softverovy(v.clone(), t.clone());
        assert!(k.ma_novu());
        let mut ciel = vec![1u8; 16 * 8 * 4];
        k.kresli_sw(16, 8, "bgr0", 64, &mut ciel).unwrap();
        assert_eq!(&ciel[..4], &[0, 0, 0, 255]);
        assert!(!k.ma_novu());
        let s = Snimka::v_pamati(16, 8, Norma::Bt601, skusobny_obraz(16, 8, Norma::Bt601)).unwrap();
        v.zobraz(Some(Arc::new(s)));
        assert!(k.ma_novu());
        k.kresli_sw(16, 8, "bgr0", 64, &mut ciel).unwrap();
        // bod 12 = pruh 6 (modrá) – bgr0: B na +0
        let b = &ciel[12 * 4..12 * 4 + 4];
        assert!(b[0] >= 250 && b[1] <= 5 && b[2] <= 5, "{b:?}");
        assert_eq!(k.kresli_sw(16, 8, "yuv", 64, &mut ciel), Err(Chyba::Nepodporovane));
        assert_eq!(k.kresli_sw(16, 8, "rgb0", 32, &mut ciel), Err(Chyba::ZlyParameter));
    }

    /// Titulky sa prikryjú len do dolnej časti; zmena titulku je „nová snímka“, bitmapa sa rastruje len pri zmene.
    #[test]
    fn softverove_kreslenie_titulkov() {
        let v = Arc::new(VystupVidea::novy());
        let t = Arc::new(VystupTitulkov::novy());
        let k = KontextKreslenia::softverovy(v.clone(), t.clone());
        let (w, h) = (320usize, 180usize);
        let mut ciel = vec![0u8; w * h * 4];
        k.kresli_sw(w, h, "rgba", w * 4, &mut ciel).unwrap();
        assert!(!k.ma_novu());
        assert!(t.zobraz(Some(crate::titulky::ObsahTitulkov::Text(vec!["Dobrý deň".into()]))));
        assert!(k.ma_novu());
        k.kresli_sw(w, h, "rgba", w * 4, &mut ciel).unwrap();
        assert!(!k.ma_novu());
        let svetle = |c: &[u8], od: usize, po: usize| {
            c[od * w * 4..po * w * 4].iter().step_by(4).filter(|&&x| x > 200).count()
        };
        assert!(svetle(&ciel, h / 2, h) > 50, "titulok dole");
        assert_eq!(svetle(&ciel, 0, h / 2), 0, "hore nič");
        let prva = k.bitmapa.lock().unwrap().as_ref().and_then(|(_, b)| b.clone()).unwrap();
        k.kresli_sw(w, h, "rgba", w * 4, &mut ciel).unwrap();
        let druha = k.bitmapa.lock().unwrap().as_ref().and_then(|(_, b)| b.clone()).unwrap();
        assert!(Arc::ptr_eq(&prva, &druha), "bez zmeny sa nerastruje znova");
        // sub-visibility=no – titulok zmizne
        let vyp = crate::titulky::Volby { viditelne: false, ..Default::default() };
        assert!(t.nastav_volby(vyp));
        k.kresli_sw(w, h, "rgba", w * 4, &mut ciel).unwrap();
        assert_eq!(svetle(&ciel, 0, h), 0);
    }
}

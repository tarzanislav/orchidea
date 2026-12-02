//! **Vykresľovací kontext** (`mpv_render_context`, render.h) – bezpečná strana: OpenGL ES 2.0 cez balík
//! KRESLENIE (funkcie GL dodá aplikácia, kreslí sa do jej rámca FBO) alebo softvérové kreslenie do pamäte
//! (`MPV_RENDER_API_TYPE_SW` – záložná cesta media_kit, inventár §5.6).
//!
//! Kreslí sa vždy posledná snímka zo schránky ([`crate::video::VystupVidea`]); textúra sa nahrá len pri zmene.
//! Kreslenie nikdy nečaká na prehrávač (`BLOCK_FOR_TARGET_TIME` sa neblokuje – media_kit dáva 0).

use crate::hodnota::Chyba;
use crate::klient::zamkni;
use crate::video::VystupVidea;
use sklenik_kreslenie::farby::Norma;
use sklenik_kreslenie::gl::{Gl, Kreslic, SnimkaNv12};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug)]
struct StavGl {
    kreslic: Kreslic,
    nahrata: u64,
}

#[derive(Debug)]
enum Druh {
    Gl(Box<Mutex<StavGl>>),
    Softverovy,
}

/// Vykresľovací kontext jednej rukoväte.
#[derive(Debug)]
pub struct KontextKreslenia {
    pub(crate) video: Arc<VystupVidea>,
    druh: Druh,
    /// Poradie snímky pri poslednom kreslení (`mpv_render_context_update` – je nová?).
    nakreslena: AtomicU64,
}

/// Čierna snímka 2×2 (Y' 16, Cb Cr 128) – po konci súboru rámec ostane čierny.
const CIERNA: [u8; 6] = [16, 16, 16, 16, 128, 128];

impl KontextKreslenia {
    /// Kontext OpenGL ES – volá sa s aktuálnym kontextom GL aplikácie (shadery a textúry vzniknú v ňom).
    pub fn opengl(video: Arc<VystupVidea>, gl: Gl) -> Result<KontextKreslenia, String> {
        let kreslic = Kreslic::novy(gl)?;
        Ok(KontextKreslenia {
            video,
            druh: Druh::Gl(Box::new(Mutex::new(StavGl { kreslic, nahrata: u64::MAX }))),
            nakreslena: AtomicU64::new(u64::MAX),
        })
    }

    pub fn softverovy(video: Arc<VystupVidea>) -> KontextKreslenia {
        KontextKreslenia { video, druh: Druh::Softverovy, nakreslena: AtomicU64::new(u64::MAX) }
    }

    pub fn je_gl(&self) -> bool {
        matches!(self.druh, Druh::Gl(_))
    }

    /// Je v schránke snímka, ktorá ešte nebola nakreslená (`MPV_RENDER_UPDATE_FRAME`)?
    pub fn ma_novu(&self) -> bool {
        self.video.poradie() != self.nakreslena.load(Ordering::Acquire)
    }

    /// Nakreslí do rámca `fbo` (w×h) aplikácie; `prevratit_y` = `MPV_RENDER_PARAM_FLIP_Y`.
    pub fn kresli_gl(&self, fbo: u32, w: i32, h: i32, prevratit_y: bool) -> Result<(), Chyba> {
        let Druh::Gl(stav) = &self.druh else { return Err(Chyba::ZlyParameter) };
        if w <= 0 || h <= 0 {
            return Err(Chyba::ZlyParameter);
        }
        let mut g = zamkni(stav);
        let poradie = self.video.poradie();
        if poradie != g.nahrata {
            let r = match self.video.aktualna() {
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
        match self.video.aktualna() {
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
        let k = KontextKreslenia::softverovy(v.clone());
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
}

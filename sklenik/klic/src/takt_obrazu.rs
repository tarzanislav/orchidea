//! **H260 (A, 13. 12. 2026) – takt obvodu obrazu VPU aj pri zapnutom obraze.**
//!
//! Denník 02 X96 Max Plus 13. 12. 12:12–12:30 [F]: šetrič, CPU 1,5 %, 1000 MHz, 1 jadro – a predsa 58–60 °C;
//! `DOMOV_POKOJ vpu=666`. Príčina [F, kód]: `chlad::takt_vpu` (R182) mení takt VPU len pri vypnutom obraze – pri
//! zapnutom vždy 666 MHz, kým sa nižší takt neoverí na televízore. Overené na X96 Max Plus (R175, pokus 23. 11.):
//! **333 MHz stačí na Full HD bez zväčšovania**, **500 MHz na zväčšovanú rovinu** (960 × 540 → 1080p, −0,7 °C).
//!
//! Rozhodnutie ([`takt_vpu`], čistá funkcia) podľa skutočného stavu rovín z `debugfs` DRM (len čítanie – ten istý
//! súbor ako `DOMOV_POKOJ rovina=`):
//! - film (aj stanica, hybrid S2) → **666** – pri filme sa nič neoverené nemení (prehrávač si VPU zvýši sám ešte
//!   pred kartou – `takt_dekodera::vpu_pre_film`);
//! - režim nad 1920 × 1080 alebo nad 60 Hz, rovina videa (YUV), neznámy stav → **666**;
//! - šetrič Domova (KLÍČ ho žiada `OBRAZ setric` – takt ide hore ešte pred príkazom) alebo zväčšovaná rovina → **500**;
//! - inak (Domov, obrazovky S3 Full HD bez zväčšovania, čierny obraz) → **333**;
//! - vypnutý obraz → zaparkovaný (≈ 51 MHz, R166 – ako doteraz).
//!
//! KLÍČ takt zvyšuje pred zmenou obrazu a znižuje až po nej (R166); znižuje len podľa stavu rovín, ktorý nižší takt
//! dovolí (návrat zo šetriča: 500 → 333, až keď Domov ukáže svoj buffer). Riadok denníka pri každej zmene:
//! `TAKT_VPU mhz=<n> pred=<n> dovod=<slovo>`. SKLENIK.TXT `takt_obrazu_pri_obraze=nie` vráti správanie R182.

use crate::chlad::{StavObrazu, VPU_PARKOVANY, VPU_PLNY, VPU_STREDNY};

/// Takt VPU pre Full HD bez zväčšovania (R175: 333 MHz stačí na 1080p60 bez zväčšovania).
pub const VPU_NIZKY: u32 = 333;

/// Zapnutá rovina: rozmer zdroja (body buffra, `src-pos`), cieľa na obrazovke (`crtc-pos`) a formát buffra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rovina {
    pub zdroj: (u32, u32),
    pub ciel: (u32, u32),
    pub format: String,
}

impl Rovina {
    /// Rovina je zväčšovaná (alebo zmenšovaná) obvodom obrazu.
    pub fn meni_mierku(&self) -> bool {
        self.zdroj != self.ciel
    }

    /// Formát je RGB (rovina OSD); iný (NV12, YUV…) = rovina videa.
    pub fn rgb(&self) -> bool {
        matches!(
            self.format.as_str(),
            "XR24"
                | "AR24"
                | "XB24"
                | "AB24"
                | "RX24"
                | "RA24"
                | "RG16"
                | "BG16"
                | "XR15"
                | "AR15"
                | "RG24"
                | "BG24"
                | "XR30"
                | "AR30"
                | "XB30"
                | "AB30"
        )
    }
}

/// Stav obrazovky z `debugfs`: režim aktívneho CRTC (šírka, výška, obnova Hz) a zapnuté roviny.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StavObrazovky {
    pub rezim: Option<(u32, u32, u32)>,
    pub roviny: Vec<Rovina>,
}

/// `1920x1080+0+0` alebo `1920.000000x1080.000000+0.000000+0.000000` → (šírka, výška) – celé body.
fn rozmer(t: &str) -> Option<(u32, u32)> {
    let wh = t.split('+').next()?;
    let (w, h) = wh.split_once('x')?;
    let cislo = |x: &str| {
        x.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0).map(|v| v.round() as u32)
    };
    Some((cislo(w)?, cislo(h)?))
}

/// Stav DRM z `debugfs` (`/sys/kernel/debug/dri/N/state`, jadro Linux `drm_atomic_print_new_state`): blok
/// `plane[N]: …` (`crtc=crtc-0` alebo `(null)`, `fb=N`, `format=XR24 …`, `crtc-pos=WxH+x+y`, `src-pos=W.xxxxxxxH.…`),
/// blok `crtc[N]: …` (`active=1`, `mode: "1920x1080": 50 148500 1920 … 1080 …` – obnova, takt bodu, hdisplay na
/// 3. mieste, vdisplay na 7.).
pub fn z_drm_stavu(text: &str) -> StavObrazovky {
    let mut s = StavObrazovky::default();
    let mut blok = "";
    let (mut crtc, mut fb, mut aktivne) = (false, false, false);
    let mut format: Option<String> = None;
    let mut zdroj: Option<(u32, u32)> = None;
    let mut ciel: Option<(u32, u32)> = None;
    let mut uzavri = |blok: &str,
                      crtc: bool,
                      fb: bool,
                      format: &mut Option<String>,
                      zdroj: &mut Option<(u32, u32)>,
                      ciel: &mut Option<(u32, u32)>| {
        if blok == "plane"
            && crtc
            && fb
            && let (Some(f), Some(z), Some(c)) = (format.take(), zdroj.take(), ciel.take())
        {
            s.roviny.push(Rovina { zdroj: z, ciel: c, format: f });
        }
        (*format, *zdroj, *ciel) = (None, None, None);
    };
    let mut rezim = None;
    for r in text.lines() {
        if !r.starts_with(char::is_whitespace) {
            uzavri(blok, crtc, fb, &mut format, &mut zdroj, &mut ciel);
            blok = if r.starts_with("plane[") {
                "plane"
            } else if r.starts_with("crtc[") {
                "crtc"
            } else {
                ""
            };
            (crtc, fb, aktivne) = (false, false, false);
            continue;
        }
        let r = r.trim();
        match blok {
            "plane" => {
                if let Some(c) = r.strip_prefix("crtc=") {
                    crtc = c != "(null)";
                } else if let Some(f) = r.strip_prefix("fb=") {
                    fb = f.trim().parse::<u32>().is_ok_and(|f| f > 0);
                } else if let Some(f) = r.strip_prefix("format=") {
                    if format.is_none() {
                        format = f.split_whitespace().next().map(str::to_string);
                    }
                } else if let Some(p) = r.strip_prefix("crtc-pos=") {
                    ciel = rozmer(p);
                } else if let Some(p) = r.strip_prefix("src-pos=") {
                    zdroj = rozmer(p);
                }
            }
            "crtc" => {
                if r == "active=1" {
                    aktivne = true;
                } else if aktivne
                    && rezim.is_none()
                    && let Some(m) = r.strip_prefix("mode:")
                    && let Some((_, cisla)) = m.rsplit_once("\":")
                {
                    let c: Vec<u32> =
                        cisla.split_whitespace().take(7).filter_map(|x| x.parse().ok()).collect();
                    if c.len() == 7 {
                        rezim = Some((c[2], c[6], c[0]));
                    }
                }
            }
            _ => {}
        }
    }
    uzavri(blok, crtc, fb, &mut format, &mut zdroj, &mut ciel);
    s.rezim = rezim;
    s
}

/// **H260:** takt VPU (MHz) a dôvod do denníka. `film` – prehráva sa film, stanica alebo beží hybrid; `setric` –
/// KLÍČ žiada od Domova šetrič (`chlad::cierny_je_setric`); `obrazovka` – stav rovín (`None` = `debugfs` nie je).
pub fn takt_vpu(
    stav: StavObrazu,
    film: bool,
    setric: bool,
    obrazovka: Option<&StavObrazovky>,
) -> (u32, &'static str) {
    if stav == StavObrazu::Vypnuty {
        return (VPU_PARKOVANY, "vypnuty");
    }
    if film {
        return (VPU_PLNY, "film");
    }
    let Some(o) = obrazovka else { return (VPU_PLNY, "bez_stavu") };
    let Some((w, h, hz)) = o.rezim else { return (VPU_PLNY, "bez_rezimu") };
    if w > 1920 || h > 1080 || hz > 60 {
        return (VPU_PLNY, "4k");
    }
    if o.roviny.iter().any(|r| !r.rgb()) {
        return (VPU_PLNY, "video");
    }
    if setric {
        return (VPU_STREDNY, "setric");
    }
    if o.roviny.iter().any(Rovina::meni_mierku) {
        return (VPU_STREDNY, "zvacseny");
    }
    (VPU_NIZKY, "bez_zvacsenia")
}

/// **H276:** najvyššia obnova režimu filmu (Hz), pri ktorej stačí stredný takt VPU – filmové režimy 23,976/24/25/
/// 29,97/30 Hz (rezerva na zápis `29.970`).
pub const FILM_STREDNY_DO_HZ: f64 = 30.5;

/// **H276 – takt VPU počas filmu podľa režimu obrazovky** (riadok `FILM … rezim=<š>x<v>@<hz>`): Full HD a menej pri
/// obnove do [`FILM_STREDNY_DO_HZ`] → **500 MHz** (`film_do_30hz`), inak (50/60 Hz, 4K, neznámy režim) **666 MHz**
/// (`film`) ako doteraz.
///
/// Prečo to stačí [F – normy a meranie, H – rovina videa]: R175 (X96 Max Plus 23. 11.) overil 500 MHz na
/// **zväčšovanej** rovine OSD pri 1080p60 (takt bodu 148,5 MHz – 3,4 taktu VPU na bod); filmový režim 1080p24/25/30
/// má takt bodu 74,25 MHz (CTA-861, formáty 32, 33, 34) – 6,7 taktu VPU na bod, a riadok trvá 2,5× dlhšie
/// (1080p24: 2750 bodov / 74,25 MHz = 37 µs, 1080p60: 2200 / 148,5 MHz = 14,8 µs), čiže rovina videa (aj
/// zväčšovaná) má aspoň dvojnásobnú rezervu oproti overenému prípadu. Úspora R175: −0,7 °C (666 → 500 MHz). Prepínač
/// SKLENIK.TXT `takt_vpu_film=nie` vráti 666 MHz.
pub fn takt_vpu_pri_filme(rezim: Option<(u32, u32, f64)>) -> (u32, &'static str) {
    match rezim {
        Some((w, h, hz)) if w <= 1920 && h <= 1080 && hz > 0.0 && hz <= FILM_STREDNY_DO_HZ => {
            (VPU_STREDNY, "film_do_30hz")
        }
        _ => (VPU_PLNY, "film"),
    }
}

/// Riadok denníka pri zmene taktu.
pub fn riadok(mhz: u32, pred: Option<u32>, dovod: &str) -> String {
    format!("TAKT_VPU mhz={mhz} pred={} dovod={dovod}", pred.map_or("-".into(), |p| p.to_string()))
}

/// Stav rovín z `debugfs` (prvá karta s aktívnym CRTC); `None` = `debugfs` nie je alebo žiadny aktívny CRTC.
#[cfg(target_os = "linux")]
pub fn citaj() -> Option<StavObrazovky> {
    let d = std::fs::read_dir("/sys/kernel/debug/dri").ok()?;
    let mut mena: Vec<std::path::PathBuf> = d.flatten().map(|z| z.path().join("state")).collect();
    mena.sort();
    mena.iter()
        .filter_map(|c| std::fs::read_to_string(c).ok())
        .map(|t| z_drm_stavu(&t))
        .find(|s| s.rezim.is_some())
}

/// **A H295 (16. 12. 2026):** VPU 500 MHz pri filme do 30 Hz (H276) dal na TV vlastníka **vodorovné pruhy celý čas
/// a narastajúce kockatenie** (02 X96 Max Plus, H.264 1080p24, 19:21 a 19:46 – riadok `TAKT_VPU mhz=500
/// dovod=film_do_30hz`). Hypotéza H276 sa nepotvrdila → predvolene vypnuté (film ostáva na 666 MHz); prepínač
/// `takt_vpu_film` sa uplatní, len keď je toto `true`.
pub const TAKT_VPU_FILM_POVOLENY: bool = false;

#[cfg(test)]
mod skusky {
    use super::*;

    const DRM: &str = "plane[31]: plane-0
\tcrtc=crtc-0
\tfb=48
\t\tallocated by = klic
\t\trefcount=2
\t\tformat=XR24 little-endian (0x34325258)
\t\tmodifier=0x0
\t\tsize=1920x1080
\t\tlayers:
\t\t\tsize[0]=1920x1080
\t\t\tpitch[0]=7680
\tcrtc-pos=1920x1080+0+0
\tsrc-pos=1920.000000x1080.000000+0.000000+0.000000
\trotation=1
plane[33]: plane-1
\tcrtc=(null)
\tfb=0
\tcrtc-pos=0x0+0+0
\tsrc-pos=0.000000x0.000000+0.000000+0.000000
crtc[35]: crtc-0
\tenable=1
\tactive=1
\tself_refresh_active=0
\tplanes_changed=1
\tmode: \"1920x1080\": 50 148500 1920 2448 2492 2640 1080 1084 1089 1125 0x40 0x5
connector[37]: HDMI-A-1
\tcrtc=crtc-0
";

    fn setric() -> String {
        DRM.replace("format=XR24 little-endian (0x34325258)", "format=RG16 little-endian (0x36314752)")
            .replace("size=1920x1080", "size=960x540")
            .replace("src-pos=1920.000000x1080.000000", "src-pos=960.000000x540.000000")
    }

    fn film() -> String {
        DRM.replace(
            "plane[33]: plane-1\n\tcrtc=(null)\n\tfb=0\n\tcrtc-pos=0x0+0+0\n\tsrc-pos=0.000000x0.000000",
            "plane[33]: plane-1\n\tcrtc=crtc-0\n\tfb=52\n\t\tformat=NV12 little-endian (0x3231564e)\n\tcrtc-pos=1920x1080+0+0\n\tsrc-pos=720.000000x576.000000",
        )
    }

    /// H260: stav rovín z `debugfs` – režim (šírka, výška, obnova), roviny so zdrojom, cieľom a formátom.
    #[test]
    fn h260_stav_z_debugfs() {
        let s = z_drm_stavu(DRM);
        assert_eq!(s.rezim, Some((1920, 1080, 50)));
        assert_eq!(
            s.roviny,
            vec![Rovina { zdroj: (1920, 1080), ciel: (1920, 1080), format: "XR24".into() }],
            "vypnutá rovina sa neráta"
        );
        assert!(!s.roviny[0].meni_mierku() && s.roviny[0].rgb());
        let z = z_drm_stavu(&setric());
        assert_eq!(z.roviny[0].zdroj, (960, 540));
        assert!(z.roviny[0].meni_mierku());
        let f = z_drm_stavu(&film());
        assert_eq!(f.roviny.len(), 2);
        assert!(!f.roviny[1].rgb());
        assert_eq!(z_drm_stavu(&DRM.replace("active=1", "active=0")).rezim, None);
        assert_eq!(z_drm_stavu("").rezim, None);
        let uhd = DRM.replace(
            "mode: \"1920x1080\": 50 148500 1920 2448 2492 2640 1080",
            "mode: \"3840x2160\": 30 297000 3840 4016 4104 4400 2160",
        );
        assert_eq!(z_drm_stavu(&uhd).rezim, Some((3840, 2160, 30)));
    }

    /// H260: Domov Full HD bez zväčšovania 333, šetrič a zväčšovaná rovina 500, film, video, 4K a neznámy stav 666,
    /// vypnutý obraz zaparkovaný.
    #[test]
    fn h260_takt_vpu_podla_obrazu() {
        let z = StavObrazu::Zapnuty;
        let domov = z_drm_stavu(DRM);
        assert_eq!(takt_vpu(z, false, false, Some(&domov)), (333, "bez_zvacsenia"));
        assert_eq!(takt_vpu(StavObrazu::Cierny, false, false, Some(&domov)), (333, "bez_zvacsenia"));
        // šetrič: KLÍČ ho žiada → 500 ešte pred príkazom (Domov má ešte svoj buffer); potom zväčšovaná rovina
        assert_eq!(takt_vpu(StavObrazu::Cierny, false, true, Some(&domov)), (500, "setric"));
        let s = z_drm_stavu(&setric());
        assert_eq!(takt_vpu(StavObrazu::Cierny, false, true, Some(&s)), (500, "setric"));
        // návrat do Domova: kým je na obrazovke šetrič, ostáva 500
        assert_eq!(takt_vpu(z, false, false, Some(&s)), (500, "zvacseny"));
        assert_eq!(takt_vpu(z, true, false, Some(&domov)), (666, "film"));
        assert_eq!(takt_vpu(z, false, false, Some(&z_drm_stavu(&film()))), (666, "video"));
        assert_eq!(takt_vpu(z, false, true, Some(&z_drm_stavu(&film()))), (666, "video"));
        assert_eq!(takt_vpu(z, false, false, None), (666, "bez_stavu"));
        assert_eq!(takt_vpu(z, false, false, Some(&StavObrazovky::default())), (666, "bez_rezimu"));
        let uhd = StavObrazovky { rezim: Some((3840, 2160, 30)), ..domov.clone() };
        assert_eq!(takt_vpu(z, false, false, Some(&uhd)), (666, "4k"));
        let r120 = StavObrazovky { rezim: Some((1920, 1080, 120)), ..domov.clone() };
        assert_eq!(takt_vpu(z, false, false, Some(&r120)), (666, "4k"));
        assert_eq!(takt_vpu(StavObrazu::Vypnuty, true, false, None), (VPU_PARKOVANY, "vypnuty"));
        assert_eq!(riadok(333, Some(666), "bez_zvacsenia"), "TAKT_VPU mhz=333 pred=666 dovod=bez_zvacsenia");
        assert_eq!(riadok(666, None, "film"), "TAKT_VPU mhz=666 pred=- dovod=film");
    }

    /// **H276:** film v režime do 30 Hz (02 X96 14. 12.: 1080p23.976 a 1080p24 – 4 z 5 filmov) 500 MHz, 1080p50
    /// (film 25 snímok/s na násobku – 20:09:38), 60 Hz, 4K a neznámy režim 666 MHz.
    #[test]
    fn h276_takt_vpu_pri_filme_podla_rezimu() {
        assert_eq!(takt_vpu_pri_filme(Some((1920, 1080, 23.976))), (500, "film_do_30hz"));
        assert_eq!(takt_vpu_pri_filme(Some((1920, 1080, 24.0))), (500, "film_do_30hz"));
        assert_eq!(takt_vpu_pri_filme(Some((1920, 1080, 25.0))), (500, "film_do_30hz"));
        assert_eq!(takt_vpu_pri_filme(Some((1920, 1080, 29.970))), (500, "film_do_30hz"));
        assert_eq!(takt_vpu_pri_filme(Some((1280, 720, 30.0))), (500, "film_do_30hz"));
        assert_eq!(takt_vpu_pri_filme(Some((1920, 1080, 50.0))), (666, "film"));
        assert_eq!(takt_vpu_pri_filme(Some((1920, 1080, 59.94))), (666, "film"));
        assert_eq!(takt_vpu_pri_filme(Some((3840, 2160, 24.0))), (666, "film"));
        assert_eq!(takt_vpu_pri_filme(Some((1920, 1080, 0.0))), (666, "film"));
        assert_eq!(takt_vpu_pri_filme(None), (666, "film"));
    }
}

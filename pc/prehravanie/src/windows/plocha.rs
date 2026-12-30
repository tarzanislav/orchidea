// SPDX-License-Identifier: Apache-2.0
//! **Plocha obrazu pod rozhraním.**
//!
//! Snímky majú rozmer videa, nie okna. Na veľkosť okna ich zväčší až skladanie obrazovky vo Windows, takže pri
//! ťahaní okna ani na celej obrazovke sa nič nevytvára nanovo a nemá čo bliknúť.
//!
//! Dva spôsoby, ako obraz pod stránku dostať; ktorý sa použije, rozhodne skúška:
//! * [`Sposob::Kompozicia`] – vrstva DirectComposition priamo v okne programu, za jeho podradenými oknami;
//! * [`Sposob::Podokno`] – samostatné podradené okno úplne naspodku.
//!
//! Plochu vytvára a ruší hlavné vlákno (vlákno okna) a hovorí jej, kde v okne smie byť. Snímky do nej posiela vlákno
//! prehrávača ([`super::platno`]) alebo skúšky ([`super::premietac`]); keď sa zmení rozmer videa, prepočíta si miesto
//! sama. Po strate grafickej karty si vlákno prehrávača vyžiada nové vnútro ([`Plocha::obnov`]); miesto v okne ostáva.

use super::cas;
use crate::umiestnenie::{Obdlznik, Presun, Tvar};
use std::sync::{Mutex, MutexGuard, Once, PoisonError};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::DirectComposition::{
    DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR, DCompositionCreateDevice, IDCompositionAnimation,
    IDCompositionDevice, IDCompositionTarget, IDCompositionTransform, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
    DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_MWA_NO_ALT_ENTER, DXGI_MWA_NO_WINDOW_CHANGES, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIOutput, IDXGISwapChain2, IDXGISwapChain3,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_BOTTOM, RegisterClassExW, SW_HIDE, SW_SHOWNA,
    SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WNDCLASSEXW, WS_CHILD,
};
use windows::core::{Error, Interface, Result, w};

use super::grafika::Grafika;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sposob {
    Kompozicia,
    Podokno,
}

enum Hostenie {
    Kompozicia { zariadenie: IDCompositionDevice, ciel: IDCompositionTarget, vrstva: IDCompositionVisual },
    Podokno(HWND),
}

/// Čo zanikne s grafickou kartou.
struct Vnutro {
    retaz: IDXGISwapChain2,
    /// snímky sú pre obrazovku so zapnutým HDR
    hdr: bool,
    hostenie: Hostenie,
}

/// Okná, ktoré stratu karty prežijú.
#[derive(Clone, Copy)]
enum Okna {
    /// okno programu, do ktorého patrí vrstva
    Program(HWND),
    Podokno(HWND),
}

pub struct Plocha {
    okna: Okna,
    /// `None` = karta zmizla a obraz sa ešte nevytvoril znova; zámok sa berie vždy až po `miesto`
    vnutro: Mutex<Option<Vnutro>>,
    miesto: Mutex<Miesto>,
}

#[derive(Debug, Clone, Copy)]
struct Miesto {
    /// rozmer snímok
    video: (u32, u32),
    /// v akom tvare sa majú ukázať
    zobrazene: (u32, u32),
    /// tvar celého obrazu aj s odrezanými pruhmi
    cele: (u32, u32),
    /// kde v okne smie obraz byť a ako sa doň uloží
    oblast: Option<Obdlznik>,
    tvar: Tvar,
    /// kde obraz je alebo kam sa práve presúva
    presun: Option<Presun>,
    vidno: bool,
}

impl Miesto {
    fn uloz(&self, oblast: Obdlznik) -> Option<Obdlznik> {
        oblast.uloz(self.zobrazene, self.tvar.orezany(self.zobrazene, self.cele))
    }
}

// SAFETY: DirectComposition aj DXGI sú voľne použiteľné z viacerých vlákien, okno sa z cudzieho vlákna mení len
// odloženou správou a premenlivý stav stráži zámok. Vytvoriť a zrušiť plochu smie len vlákno okna (opis modulu).
unsafe impl Send for Plocha {}
// SAFETY: ako vyššie
unsafe impl Sync for Plocha {}

impl Plocha {
    /// Vytvorí skrytú plochu v okne programu. Volať z vlákna okna.
    pub fn nova(g: &Grafika, okno: HWND, sposob: Sposob, video: (u32, u32)) -> Result<Self> {
        let okna = match sposob {
            Sposob::Kompozicia => Okna::Program(okno),
            Sposob::Podokno => Okna::Podokno(podokno(okno)?),
        };
        // pri chybe zruší podokno Drop
        let plocha = Self {
            okna,
            vnutro: Mutex::new(None),
            miesto: Mutex::new(Miesto {
                video,
                zobrazene: video,
                cele: video,
                oblast: None,
                tvar: Tvar::Povodny,
                presun: None,
                vidno: false,
            }),
        };
        *plocha.vnutro() = Some(Vnutro::nove(g, okna, video)?);
        Ok(plocha)
    }

    /// Karta zmizla: vnútro sa zahodí. Kto drží reťaz snímok, musí ju pustiť, kým sa vytvorí nová.
    pub fn zahod(&self) {
        *self.vnutro() = None;
    }

    /// Vytvorí vnútro znova na inej karte a dá obraz na rovnaké miesto. Volať z vlákna, ktoré do plochy kreslí.
    pub fn obnov(&self, g: &Grafika) -> Result<()> {
        self.zahod();
        let (video, vidno) = {
            let mut m = self.miesto();
            // nová vrstva sa z ničoho nepresúva
            m.presun = None;
            (m.video, m.vidno)
        };
        let nove = Vnutro::nove(g, self.okna, video)?;
        *self.vnutro() = Some(nove);
        self.prepocitaj()?;
        self.ukaz(vidno)
    }

    fn vnutro(&self) -> MutexGuard<'_, Option<Vnutro>> {
        self.vnutro.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn miesto(&self) -> MutexGuard<'_, Miesto> {
        self.miesto.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn video(&self) -> (u32, u32) {
        self.miesto().video
    }

    /// Kde v okne smie obraz byť. Drží sa aj pri zmene videa; `None` = obraz sa neposúva sám. Keď sa obraz práve
    /// presúva, zvyšok cesty dokončí k novému miestu (zmena veľkosti okna počas zmenšovania do rohu).
    pub fn nastav_oblast(&self, oblast: Option<Obdlznik>) -> Result<()> {
        self.miesto().oblast = oblast;
        self.prepocitaj()
    }

    /// Pôvodný tvar, vyplnenie plochy alebo vynútený pomer strán.
    pub fn nastav_tvar(&self, tvar: Tvar) -> Result<()> {
        self.miesto().tvar = tvar;
        self.prepocitaj()
    }

    /// To isté čo [`Self::nastav_oblast`], ale obraz sa tam plynulo presunie za `za_ms` z miesta, kde práve je.
    pub fn presun_do(&self, oblast: Obdlznik, za_ms: u32) -> Result<()> {
        let kam = {
            let mut m = self.miesto();
            m.oblast = Some(oblast);
            m.uloz(oblast)
        };
        kam.map_or(Ok(()), |kam| self.umiestni_za(kam, i64::from(za_ms.min(2_000)) * 1_000_000))
    }

    /// Snímky budú mať iný rozmer; `cele` je tvar obrazu aj s odrezanými pruhmi. Volať z vlákna, ktoré do plochy kreslí, keď už nedrží žiadnu jej snímku.
    pub fn zmen_video(&self, video: (u32, u32), zobrazene: (u32, u32), cele: (u32, u32)) -> Result<()> {
        let zmena = {
            let mut m = self.miesto();
            let zmena = m.video != video;
            if !zmena && (m.zobrazene, m.cele) == (zobrazene, cele) {
                return Ok(());
            }
            (m.video, m.zobrazene, m.cele) = (video, zobrazene, cele);
            zmena
        };
        if zmena && let Some(v) = &*self.vnutro() {
            v.nastav_snimky(video, v.hdr)?;
        }
        self.prepocitaj()
    }

    /// Snímky budú pre obrazovku so zapnutým HDR (signál PQ, farby BT.2020, 10 bitov) alebo zase bežné. Volať za
    /// rovnakých podmienok ako [`Self::zmen_video`]. Pri chybe ostanú bežné.
    pub fn nastav_hdr(&self, ano: bool) -> Result<()> {
        let video = self.video();
        let mut vnutro = self.vnutro();
        let Some(v) = vnutro.as_mut().filter(|v| v.hdr != ano) else { return Ok(()) };
        let vysledok = v.nastav_snimky(video, ano);
        v.hdr = ano && vysledok.is_ok();
        if ano && vysledok.is_err() {
            v.nastav_snimky(video, false)?;
        }
        vysledok
    }

    /// Okno programu (alebo vlastné podokno), podľa ktorého sa pozná obrazovka.
    pub fn okno(&self) -> HWND {
        match self.okna {
            Okna::Program(h) | Okna::Podokno(h) => h,
        }
    }

    fn prepocitaj(&self) -> Result<()> {
        let m = *self.miesto();
        let Some(kam) = m.oblast.and_then(|o| m.uloz(o)) else { return Ok(()) };
        let zostava = m.presun.map_or(0, |p| p.zaciatok_ns.saturating_add(p.trvanie_ns) - cas::teraz_ns());
        self.umiestni_za(kam, zostava.max(0))
    }

    /// Reťaz snímok pre vlákno premietania.
    pub fn retaz(&self) -> Result<IDXGISwapChain2> {
        self.vnutro().as_ref().map(|v| v.retaz.clone()).ok_or_else(Error::empty)
    }

    /// Posunie a zväčší obraz v okne hneď.
    pub fn umiestni(&self, kam: Obdlznik) -> Result<()> {
        self.umiestni_za(kam, 0)
    }

    fn umiestni_za(&self, kam: Obdlznik, trvanie_ns: i64) -> Result<()> {
        let mut m = self.miesto();
        let teraz = cas::teraz_ns();
        let ciel = kam.cisla();
        let od = m.presun.map_or(ciel, |p| p.poloha(teraz));
        // celé body sa pohybom nedajú dosiahnuť presne, preto až po ňom; krátky zvyšok netreba hýbať
        let trvanie_ns = if od == ciel || trvanie_ns < 10_000_000 { 0 } else { trvanie_ns };
        let p = Presun { od, kam: ciel, zaciatok_ns: teraz, trvanie_ns };
        let video = [m.video.0.max(1), m.video.1.max(1)].map(f64::from);
        // bez karty sa miesto len zapamätá
        let vnutro = self.vnutro();
        let Some(v) = &*vnutro else { return Ok(()) };
        // SAFETY: objekty sú platné; podradené okno sa mení odloženou správou, aby vlákna na seba nečakali
        unsafe {
            match &v.hostenie {
                Hostenie::Kompozicia { zariadenie, vrstva, .. } => {
                    if trvanie_ns == 0 {
                        vrstva.SetTransform2(&windows_numerics::Matrix3x2 {
                            M11: (ciel[2] / video[0]) as f32,
                            M12: 0.0,
                            M21: 0.0,
                            M22: (ciel[3] / video[1]) as f32,
                            M31: ciel[0] as f32,
                            M32: ciel[1] as f32,
                        })?;
                    } else {
                        vrstva.SetTransform(&pohyb(zariadenie, &p, video)?)?;
                    }
                    zariadenie.Commit()?;
                }
                Hostenie::Podokno(h) => SetWindowPos(
                    *h,
                    Some(HWND_BOTTOM),
                    kam.x,
                    kam.y,
                    kam.sirka.cast_signed(),
                    kam.vyska.cast_signed(),
                    SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                )?,
            }
        }
        m.presun = Some(p);
        Ok(())
    }

    pub fn ukaz(&self, ano: bool) -> Result<()> {
        let mut m = self.miesto();
        m.vidno = ano;
        let vnutro = self.vnutro();
        let Some(v) = &*vnutro else { return Ok(()) };
        // SAFETY: ako vyššie
        unsafe {
            match &v.hostenie {
                Hostenie::Kompozicia { zariadenie, ciel, vrstva } => {
                    if ano {
                        ciel.SetRoot(vrstva)?;
                    } else {
                        ciel.SetRoot(None::<&IDCompositionVisual>)?;
                    }
                    zariadenie.Commit()
                }
                Hostenie::Podokno(h) => {
                    let _ = ShowWindow(*h, if ano { SW_SHOWNA } else { SW_HIDE });
                    Ok(())
                }
            }
        }
    }
}

impl Vnutro {
    fn nove(g: &Grafika, okna: Okna, video: (u32, u32)) -> Result<Self> {
        let opis = DXGI_SWAP_CHAIN_DESC1 {
            Width: video.0,
            Height: video.1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 3,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32,
            ..Default::default()
        };
        let tovaren = g.tovaren()?;
        // SAFETY: všetky objekty sú platné a okno patrí tomuto programu; okná sa tu nevytvárajú, preto to smie robiť
        // aj vlákno prehrávača
        let (retaz, hostenie) = unsafe {
            match okna {
                Okna::Program(okno) => {
                    let retaz =
                        tovaren.CreateSwapChainForComposition(&g.zariadenie, &opis, None::<&IDXGIOutput>)?;
                    let zariadenie: IDCompositionDevice =
                        DCompositionCreateDevice(&g.zariadenie.cast::<IDXGIDevice>()?)?;
                    let ciel = zariadenie.CreateTargetForHwnd(okno, false)?;
                    let vrstva = zariadenie.CreateVisual()?;
                    vrstva.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
                    vrstva.SetContent(&retaz)?;
                    (retaz, Hostenie::Kompozicia { zariadenie, ciel, vrstva })
                }
                Okna::Podokno(podokno) => {
                    let retaz = tovaren.CreateSwapChainForHwnd(
                        &g.zariadenie,
                        podokno,
                        &opis,
                        None,
                        None::<&IDXGIOutput>,
                    )?;
                    let _ = tovaren
                        .MakeWindowAssociation(podokno, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
                    (retaz, Hostenie::Podokno(podokno))
                }
            }
        };
        let retaz: IDXGISwapChain2 = retaz.cast()?;
        // SAFETY: reťaz má príznak čakania; dve pripravené snímky pokryjú krátke zaváhanie procesora
        unsafe { retaz.SetMaximumFrameLatency(2)? };
        Ok(Self { retaz, hdr: false, hostenie })
    }
}

impl Vnutro {
    /// Rozmer a druh snímok reťaze. Nikto nesmie držať žiadnu jej snímku.
    fn nastav_snimky(&self, video: (u32, u32), hdr: bool) -> Result<()> {
        let (format, farby) = if hdr {
            (DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020)
        } else {
            (DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709)
        };
        let priznaky = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT;
        // SAFETY: rovnaké príznaky ako pri vytvorení; že nikto nedrží snímku reťaze, vyžaduje opis
        unsafe { self.retaz.ResizeBuffers(0, video.0, video.1, format, priznaky)? };
        match self.retaz.cast::<IDXGISwapChain3>() {
            // SAFETY: platná reťaz
            Ok(r) => unsafe { r.SetColorSpace1(farby) }.or_else(|e| if hdr { Err(e) } else { Ok(()) }),
            // staršie Windows iné než bežné farby nemajú
            Err(e) if hdr => Err(e),
            Err(_) => Ok(()),
        }
    }
}

impl Drop for Vnutro {
    fn drop(&mut self) {
        if let Hostenie::Kompozicia { zariadenie, ciel, .. } = &self.hostenie {
            // okno smie mať len jednu vrstvu; systém ju pustí až po odovzdaní zmeny
            // SAFETY: platné objekty; na stratenej karte sa volania len nepodaria
            let _ = unsafe { ciel.SetRoot(None::<&IDCompositionVisual>).and_then(|()| zariadenie.Commit()) };
        }
    }
}

/// Presun, ktorý celý vykoná skladanie obrazovky; program pri ňom nič nerobí.
fn pohyb(z: &IDCompositionDevice, p: &Presun, video: [f64; 2]) -> Result<IDCompositionTransform> {
    let trvanie_s = p.trvanie_ns as f64 / 1e9;
    let krivka = |a: f64, b: f64| -> Result<IDCompositionAnimation> {
        let [c, l, q, k] = Presun::mnohoclen(a, b, trvanie_s);
        // SAFETY: platné zariadenie; úsek začína nulou a končí pred svojím koncom
        unsafe {
            let v = z.CreateAnimation()?;
            v.AddCubic(0.0, c, l, q, k)?;
            v.End(trvanie_s, b as f32)?;
            Ok(v)
        }
    };
    let [x, y, s, v] = std::array::from_fn(|i| (p.od[i], p.kam[i]));
    // SAFETY: všetky objekty sú z toho istého zariadenia
    unsafe {
        let mierka = z.CreateScaleTransform()?;
        mierka.SetScaleX(&krivka(s.0 / video[0], s.1 / video[0])?)?;
        mierka.SetScaleY(&krivka(v.0 / video[1], v.1 / video[1])?)?;
        let miesto = z.CreateTranslateTransform()?;
        miesto.SetOffsetX(&krivka(x.0, x.1)?)?;
        miesto.SetOffsetY(&krivka(y.0, y.1)?)?;
        // najprv zväčšiť, potom posunúť
        z.CreateTransformGroup(&[Some(mierka.cast()?), Some(miesto.cast()?)])?.cast()
    }
}

impl Drop for Plocha {
    fn drop(&mut self) {
        let _ = self.ukaz(false);
        self.zahod();
        if let Okna::Podokno(h) = self.okna {
            // SAFETY: okno sme vytvorili my na tomto vlákne
            let _ = unsafe { DestroyWindow(h) };
        }
    }
}

unsafe extern "system" fn sprava(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: predáva nezmenené parametre od systému
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// Podradené okno pre obraz: skryté, naspodku, bez vlastného pozadia (systém do neho nič nekreslí).
fn podokno(rodic: HWND) -> Result<HWND> {
    static TRIEDA: Once = Once::new();
    let meno = w!("ORCHIDEA_OBRAZ");
    // SAFETY: vlastný modul, trieda sa registruje raz a jej obsluha je platná celý čas behu
    unsafe {
        let modul: HINSTANCE = GetModuleHandleW(None)?.into();
        TRIEDA.call_once(|| {
            let t = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(sprava),
                hInstance: modul,
                lpszClassName: meno,
                ..Default::default()
            };
            RegisterClassExW(&t);
        });
        let h = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            meno,
            None,
            WS_CHILD,
            0,
            0,
            16,
            16,
            Some(rodic),
            None,
            Some(modul),
            None,
        )?;
        let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 16, 16, SWP_NOACTIVATE);
        Ok(h)
    }
}

// SPDX-License-Identifier: Apache-2.0
//! **Oko pre CI** (len s vlastnosťou `oko`, v programe pre ľudí nie je): pozerá na obrazovku skúšobného stroja, či pod
//! stránkou naozaj vidno vzor a či pri zmene okna neblikne, a kliká skutočnou myšou.

#![allow(unsafe_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tauri::WebviewWindow;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, COLORONCOLOR, ClientToScreen, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HGDIOBJ, ReleaseDC, SRCCOPY, SelectObject,
    SetStretchBltMode, StretchBlt,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, SendInput,
};
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, SetCursorPos};

/// Zmenšený pohľad: stačí na podiely farieb.
const S: usize = 128;
const V: usize = 72;

pub struct Oko {
    okno: isize,
    kam: Option<PathBuf>,
    bezi: Option<(Arc<AtomicBool>, JoinHandle<String>)>,
}

/// Podiely plochy okna v percentách.
#[derive(Clone, Copy, Default)]
struct Pohlad {
    vzor: f64,
    biela: f64,
    cierna: f64,
}

/// Skopíruje obdĺžnik obrazovky do poľa BGRA daného rozmeru.
fn odfot(x: i32, y: i32, sirka: i32, vyska: i32, s: usize, v: usize) -> Option<Vec<u8>> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: s as i32,
            biHeight: -(v as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: všetko sa vytvorí a zruší tu; obraz má s × v × 4 bajtov
    unsafe {
        let obrazovka = GetDC(None);
        let pamat = CreateCompatibleDC(Some(obrazovka));
        let mut body = std::ptr::null_mut();
        let bmp = CreateDIBSection(Some(pamat), &info, DIB_RGB_COLORS, &mut body, None, 0).ok()?;
        let stary = SelectObject(pamat, HGDIOBJ(bmp.0));
        SetStretchBltMode(pamat, COLORONCOLOR);
        let ok = StretchBlt(pamat, 0, 0, s as i32, v as i32, Some(obrazovka), x, y, sirka, vyska, SRCCOPY);
        let p = ok.as_bool().then(|| std::slice::from_raw_parts(body.cast::<u8>(), s * v * 4).to_vec());
        SelectObject(pamat, stary);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        let _ = DeleteDC(pamat);
        ReleaseDC(None, obrazovka);
        p
    }
}

fn vnutro(okno: isize) -> Option<(i32, i32, i32, i32)> {
    let h = HWND(okno as *mut _);
    let (mut r, mut b) = (RECT::default(), POINT::default());
    // SAFETY: okno žije celú skúšku
    unsafe {
        GetClientRect(h, &mut r).ok()?;
        ClientToScreen(h, &mut b).ok().ok()?;
    }
    (r.right > 0 && r.bottom > 0).then_some((b.x, b.y, r.right, r.bottom))
}

fn pohlad(okno: isize) -> Option<Pohlad> {
    let (x, y, s, v) = vnutro(okno)?;
    let body = odfot(x, y, s, v, S, V)?;
    let mut p = Pohlad::default();
    for b in body.chunks_exact(4) {
        let (m, z, c) = (b[0], b[1], b[2]);
        if c < 80 && (15..150).contains(&z) && (70..155).contains(&m) {
            p.vzor += 1.0;
        } else if m > 240 && z > 240 && c > 240 {
            p.biela += 1.0;
        } else if m < 12 && z < 12 && c < 12 {
            p.cierna += 1.0;
        }
    }
    let k = 100.0 / (S * V) as f64;
    Some(Pohlad { vzor: p.vzor * k, biela: p.biela * k, cierna: p.cierna * k })
}

impl Oko {
    pub fn nove(okno: &WebviewWindow, kam: Option<PathBuf>) -> Self {
        Self { okno: okno.hwnd().map_or(0, |h| h.0 as isize), kam, bezi: None }
    }

    /// Celá obrazovka do súboru BMP (skúšobný stroj, nie počítač človeka).
    pub fn snimka(&self, meno: &str) {
        let Some(kam) = &self.kam else { return };
        let znak = meno.chars().next().unwrap_or('x');
        if let Some(p) = pohlad(self.okno) {
            let _ = std::fs::write(
                kam.join(format!("pohlad-{znak}.txt")),
                format!("vzor {:.0} %, biela {:.0} %, čierna {:.0} %\r\n", p.vzor, p.biela, p.cierna),
            );
        }
        if let Some((x, y, s, v)) = vnutro(self.okno) {
            uloz(&kam.join(format!("snimka-{znak}.bmp")), x, y, s, v);
        }
    }

    /// Skutočný klik myši do stredu okna.
    pub fn klikni(&self) {
        let Some((x, y, s, v)) = vnutro(self.okno) else { return };
        let i = |f| INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: f, ..Default::default() } },
        };
        // SAFETY: platné štruktúry so správnou veľkosťou
        unsafe {
            let _ = SetCursorPos(x + s / 2, y + v / 2);
            SendInput(&[i(MOUSEEVENTF_LEFTDOWN), i(MOUSEEVENTF_LEFTUP)], size_of::<INPUT>() as i32);
        }
    }

    pub fn zacni(&mut self) {
        let (stoj, okno) = (Arc::new(AtomicBool::new(false)), self.okno);
        let s = stoj.clone();
        let v = thread::spawn(move || {
            let (mut n, mut zle) = (0u32, Vec::new());
            let (mut najmenej, mut biela, mut cierna) = (100.0f64, 0.0f64, 0.0f64);
            let t = Instant::now();
            while !s.load(Ordering::Relaxed) {
                if let Some(p) = pohlad(okno) {
                    n += 1;
                    najmenej = najmenej.min(p.vzor);
                    biela = biela.max(p.biela);
                    cierna = cierna.max(p.cierna);
                    if p.vzor < 35.0 || p.biela > 25.0 {
                        zle.push(format!(
                            "{:.2} s vzor {:.0} biela {:.0} čierna {:.0}",
                            t.elapsed().as_secs_f64(),
                            p.vzor,
                            p.biela,
                            p.cierna
                        ));
                    }
                }
                thread::sleep(Duration::from_millis(4));
            }
            format!(
                "pohľadov {n}, vzor najmenej {najmenej:.0} %, biela najviac {biela:.0} %, čierna najviac {cierna:.0} %, \
                 podozrivých {}: {}",
                zle.len(),
                zle.iter().take(12).cloned().collect::<Vec<_>>().join(" | ")
            )
        });
        self.bezi = Some((stoj, v));
    }

    pub fn skonci(&mut self) -> String {
        let Some((stoj, v)) = self.bezi.take() else { return String::new() };
        stoj.store(true, Ordering::Relaxed);
        v.join().unwrap_or_default()
    }
}

fn uloz(kam: &Path, x: i32, y: i32, s: i32, v: i32) {
    let (Ok(us), Ok(uv)) = (usize::try_from(s), usize::try_from(v)) else { return };
    let Some(body) = odfot(x, y, s, v, us, uv) else { return };
    let mut d = Vec::with_capacity(54 + body.len());
    d.extend(b"BM");
    d.extend((54 + body.len() as u32).to_le_bytes());
    d.extend([0; 4]);
    d.extend(54u32.to_le_bytes());
    d.extend(40u32.to_le_bytes());
    d.extend(s.to_le_bytes());
    d.extend((-v).to_le_bytes());
    d.extend(1u16.to_le_bytes());
    d.extend(32u16.to_le_bytes());
    d.extend([0; 24]);
    d.extend(body);
    let _ = std::fs::write(kam, d);
}

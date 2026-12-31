// SPDX-License-Identifier: Apache-2.0
//! Bežné okno Windows na výber súboru.

use orchidea_prehravanie::windows::HWND;
use std::path::PathBuf;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_DONTADDTORECENT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog,
    SIGDN_FILESYSPATH,
};
use windows::core::{Result, w};

/// Vybraný súbor; `None` = človek výber zrušil. Volať z vlákna okna.
#[allow(unsafe_code)]
pub fn vyber_film(okno: HWND) -> Option<PathBuf> {
    let vyber = || -> Result<PathBuf> {
        // SAFETY: vlákno okna má COM zapnutý; texty a zoznam druhov žijú počas volaní; cestu treba uvoľniť
        unsafe {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            d.SetTitle(w!("Vybrať film"))?;
            d.SetFileTypes(&[
                COMDLG_FILTERSPEC {
                    pszName: w!("Filmy a hudba"),
                    pszSpec: w!("*.mkv;*.mp4;*.m4v;*.mov;*.ts;*.m2ts;*.webm;*.mpg;*.mpeg;*.vob;*.flv;*.avi;*.mp3;*.flac;*.m4a;*.ogg;*.opus;*.wav;*.aiff"),
                },
                COMDLG_FILTERSPEC { pszName: w!("Všetky súbory"), pszSpec: w!("*.*") },
            ])?;
            d.SetOptions(d.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_DONTADDTORECENT)?;
            d.Show(Some(okno))?;
            let p = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let t = String::from_utf16_lossy(p.as_wide());
            CoTaskMemFree(Some(p.0.cast()));
            Ok(PathBuf::from(t))
        }
    };
    vyber().ok()
}

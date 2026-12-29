// SPDX-License-Identifier: Apache-2.0
//! Čo vie tento počítač: ktoré videá dekóduje grafická karta, či je obrazovka v HDR a aké formáty berie zvukový výstup.
//! Mená zariadení ani používateľa sa nezisťujú, len schopnosti.

use super::grafika::Grafika;
use super::premietac::obnov_za_sekundu;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_DECODER_PROFILE_AV1_VLD_PROFILE0, D3D11_DECODER_PROFILE_H264_VLD_NOFGT,
    D3D11_DECODER_PROFILE_HEVC_VLD_MAIN, D3D11_DECODER_PROFILE_HEVC_VLD_MAIN10,
    D3D11_DECODER_PROFILE_MPEG2_VLD, D3D11_DECODER_PROFILE_VP9_VLD_10BIT_PROFILE2,
    D3D11_DECODER_PROFILE_VP9_VLD_PROFILE0, D3D11_VIDEO_DECODER_DESC, ID3D11VideoDevice,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12,
    DXGI_FORMAT_P010, DXGI_FORMAT_R10G10B10A2_UNORM,
};
use windows::Win32::Graphics::Dxgi::{IDXGIOutput3, IDXGIOutput6};
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_EXCLUSIVE, IAudioClient, IAudioClient3, IMMDeviceEnumerator, MMDeviceEnumerator,
    WAVEFORMATEX, WAVEFORMATEXTENSIBLE, WAVEFORMATEXTENSIBLE_0, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::core::{GUID, Interface, Result};

fn ano(a: bool) -> &'static str {
    if a { "áno" } else { "nie" }
}

/// Riadky do výsledku skúšky.
pub fn opis(g: &Grafika) -> Vec<String> {
    let mut o = vec![karta(g).unwrap_or_else(|e| format!("grafická karta: nezistené ({e})"))];
    o.push(dekodery(g).unwrap_or_else(|e| format!("dekódovanie grafickou kartou: nie je ({e})")));
    o.extend(obrazovky(g));
    // SAFETY: párové zapnutie a vypnutie COM na tomto vlákne
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    o.extend(zvuk().unwrap_or_else(|e| vec![format!("zvuk: nezistené ({e})")]));
    if com.is_ok() {
        // SAFETY: zodpovedá úspešnému zapnutiu vyššie
        unsafe { CoUninitialize() };
    }
    o
}

fn karta(g: &Grafika) -> Result<String> {
    // SAFETY: platné rozhranie
    let d = unsafe { g.karta()?.GetDesc1()? };
    // výrobca podľa čísla PCI; presný typ do výsledku netreba
    let vyrobca = match d.VendorId {
        0x10de => "NVIDIA",
        0x1002 | 0x1022 => "AMD",
        0x8086 => "Intel",
        0x1414 => "Microsoft (softvérová)",
        0x5143 | 0x4d4f_4351 => "Qualcomm",
        _ => "iný výrobca",
    };
    Ok(format!(
        "grafická karta: {vyrobca} {:04x}, vlastná pamäť {} MB{}",
        d.DeviceId,
        d.DedicatedVideoMemory >> 20,
        if g.softverova { ", KRESLÍ PROCESOR (chýba ovládač)" } else { "" }
    ))
}

fn dekodery(g: &Grafika) -> Result<String> {
    let v: ID3D11VideoDevice = g.zariadenie.cast()?;
    let druhy: [(&str, GUID, DXGI_FORMAT); 7] = [
        ("H.264", D3D11_DECODER_PROFILE_H264_VLD_NOFGT, DXGI_FORMAT_NV12),
        ("HEVC", D3D11_DECODER_PROFILE_HEVC_VLD_MAIN, DXGI_FORMAT_NV12),
        ("HEVC 10 bitov", D3D11_DECODER_PROFILE_HEVC_VLD_MAIN10, DXGI_FORMAT_P010),
        ("MPEG-2", D3D11_DECODER_PROFILE_MPEG2_VLD, DXGI_FORMAT_NV12),
        ("VP9", D3D11_DECODER_PROFILE_VP9_VLD_PROFILE0, DXGI_FORMAT_NV12),
        ("VP9 10 bitov", D3D11_DECODER_PROFILE_VP9_VLD_10BIT_PROFILE2, DXGI_FORMAT_P010),
        ("AV1", D3D11_DECODER_PROFILE_AV1_VLD_PROFILE0, DXGI_FORMAT_NV12),
    ];
    let zistene: Vec<String> = druhy
        .iter()
        .map(|(meno, profil, format)| {
            let vie = |s, h| {
                let d = D3D11_VIDEO_DECODER_DESC {
                    Guid: *profil,
                    SampleWidth: s,
                    SampleHeight: h,
                    OutputFormat: *format,
                };
                // SAFETY: platné rozhranie a opis
                unsafe {
                    v.CheckVideoDecoderFormat(profil, *format).is_ok_and(|b| b.as_bool())
                        && v.GetVideoDecoderConfigCount(&d).is_ok_and(|n| n > 0)
                }
            };
            let kolko = match (vie(3840, 2160), vie(1920, 1080)) {
                (true, _) => "4K",
                (_, true) => "Full HD",
                _ => "nie",
            };
            format!("{meno} {kolko}")
        })
        .collect();
    Ok(format!("dekódovanie grafickou kartou: {}", zistene.join(", ")))
}

fn obrazovky(g: &Grafika) -> Vec<String> {
    let mut o = Vec::new();
    if let Some(hz) = obnov_za_sekundu() {
        o.push(format!("skladanie obrazovky: {hz:.2} Hz"));
    }
    let Ok(karta) = g.karta() else { return o };
    for i in 0..8 {
        // SAFETY: platné rozhranie; za posledným výstupom vráti chybu
        let Ok(v) = (unsafe { karta.EnumOutputs(i) }) else { break };
        let mut t = format!("obrazovka {}:", i + 1);
        // SAFETY: platné rozhrania
        unsafe {
            if let Some(d) = v.cast::<IDXGIOutput6>().ok().and_then(|v| v.GetDesc1().ok()) {
                let r = d.DesktopCoordinates;
                t.push_str(&format!(
                    " {}×{}, {} bitov, HDR zapnuté: {}, jas najviac {:.0} cd/m²",
                    r.right - r.left,
                    r.bottom - r.top,
                    d.BitsPerColor,
                    ano(d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020),
                    d.MaxLuminance
                ));
            }
            if let Ok(v) = v.cast::<IDXGIOutput3>() {
                let p = |f| {
                    v.CheckOverlaySupport(f, &g.zariadenie)
                        .map_or_else(|_| "?".into(), |b: u32| format!("{b}"))
                };
                t.push_str(&format!(
                    ", prekrytie kartou NV12 {} · P010 {} · RGB {} · RGB10 {}",
                    p(DXGI_FORMAT_NV12),
                    p(DXGI_FORMAT_P010),
                    p(DXGI_FORMAT_B8G8R8A8_UNORM),
                    p(DXGI_FORMAT_R10G10B10A2_UNORM)
                ));
            }
        }
        o.push(t);
    }
    o
}

const PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
/// Dolby Digital a Dolby Digital Plus v balení IEC 61937 (priechod zvuku do zosilňovača).
const AC3: GUID = GUID::from_u128(0x00000092_0000_0010_8000_00aa00389b71);
const EAC3: GUID = GUID::from_u128(0x0000000a_0cea_0010_8000_00aa00389b71);

/// 5.1 so zadnými alebo s bočnými reproduktormi – zariadenia uvádzajú jedno alebo druhé.
const MASKY_5_1: [u32; 2] = [0x3f, 0x60f];

fn format(druh: GUID, hz: u32, kanalov: u16, nadoba: u16, bitov: u16) -> WAVEFORMATEXTENSIBLE {
    let blok = kanalov * nadoba / 8;
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: 0xfffe, // WAVE_FORMAT_EXTENSIBLE
            nChannels: kanalov,
            nSamplesPerSec: hz,
            nAvgBytesPerSec: hz * u32::from(blok),
            nBlockAlign: blok,
            wBitsPerSample: nadoba,
            cbSize: 22,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: bitov },
        dwChannelMask: if kanalov == 2 { 0x3 } else { MASKY_5_1[0] },
        SubFormat: druh,
    }
}

fn zvuk() -> Result<Vec<String>> {
    // SAFETY: COM je na tomto vlákne zapnuté; formát od systému sa po prečítaní uvoľní raz
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let z = e.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let k: IAudioClient = z.Activate(CLSCTX_ALL, None)?;
        let f = k.GetMixFormat()?;
        let (hz, kanalov, bitov) = {
            let f = f.read_unaligned();
            (f.nSamplesPerSec, f.nChannels, f.wBitsPerSample)
        };
        let (mut bezne, mut najmenej) = (0i64, 0i64);
        k.GetDevicePeriod(Some(&mut bezne), Some(&mut najmenej))?;
        let mut o = vec![format!(
            "zvuk: miešanie systému {hz} Hz, kanálov {kanalov}, {bitov} bitov, úsek {:.1} ms (výhradne {:.1} ms)",
            bezne as f64 / 1e4,
            najmenej as f64 / 1e4
        )];
        if let Ok(k3) = k.cast::<IAudioClient3>() {
            let (mut b, mut z, mut min, mut max) = (0, 0, 0, 0);
            if k3.GetSharedModeEnginePeriod(f, &mut b, &mut z, &mut min, &mut max).is_ok() {
                o.push(format!("zvuk: úsek zdieľaného výstupu {b} vzoriek, najkratší {min}"));
            }
        }
        CoTaskMemFree(Some(f.cast()));
        let vie = |f: WAVEFORMATEXTENSIBLE| {
            k.IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE, (&raw const f).cast(), None).0 == 0
        };
        let skus = |f| ano(vie(f));
        let f51 = format(PCM, 48_000, 6, 16, 16);
        o.push(format!(
            "zvuk výhradne: 44,1 kHz 16 b {} · 48 kHz 16 b {} · 48 kHz 24 b {} · 96 kHz 24 b {} · 192 kHz 24 b {} · 5.1 48 kHz {}",
            skus(format(PCM, 44_100, 2, 16, 16)),
            skus(format(PCM, 48_000, 2, 16, 16)),
            skus(format(PCM, 48_000, 2, 32, 24)),
            skus(format(PCM, 96_000, 2, 32, 24)),
            skus(format(PCM, 192_000, 2, 32, 24)),
            ano(MASKY_5_1.iter().any(|&m| vie(WAVEFORMATEXTENSIBLE { dwChannelMask: m, ..f51 }))),
        ));
        o.push(format!(
            "zvuk do zosilňovača: Dolby Digital {} · Dolby Digital Plus {}",
            skus(format(AC3, 48_000, 2, 16, 16)),
            skus(format(EAC3, 192_000, 2, 16, 16)),
        ));
        Ok(o)
    }
}

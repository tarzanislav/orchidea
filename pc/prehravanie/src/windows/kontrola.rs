// SPDX-License-Identifier: Apache-2.0
//! Čo o počítači hlási Windows pre [`crate::kontrola`]. Iba číta, práva správcu nepotrebuje a mená zariadení nezisťuje.

use super::grafika::Grafika;
use super::zvuk;
use crate::karta_vie::Skuska;
use crate::kontrola::{Kam, Vyrobca, Zariadenie, Zistene};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_DEVNODE_STATUS_FLAGS, CM_GETIDLIST_FILTER_CLASS, CM_GETIDLIST_FILTER_PRESENT,
    CM_Get_DevNode_PropertyW, CM_Get_DevNode_Status, CM_Get_Device_ID_List_SizeW, CM_Get_Device_ID_ListW,
    CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CM_PROB, CR_SUCCESS, DN_HAS_PROBLEM, GUID_DEVCLASS_DISPLAY,
    GUID_DEVCLASS_MEDIA,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_CompatibleIds, DEVPKEY_Device_Service, DEVPROPTYPE,
};
use windows::Win32::Foundation::{DEVPROPKEY, HWND};
use windows::Win32::Graphics::Gdi::{
    DEVMODEW, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_FLAGS, ENUM_DISPLAY_SETTINGS_MODE,
    EnumDisplaySettingsExW, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MONITORINFOEXW,
    MonitorFromWindow,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION, SW_SHOWNORMAL};
use windows::core::{GUID, HSTRING, PCWSTR, w};

/// Zistí všetko okrem skúšky karty, tú dostane hotovú. Trvá desiatky milisekúnd; volať mimo vlákna okna.
pub fn zisti(okno: HWND, karta: Skuska) -> Zistene {
    let k = Grafika::karty().into_iter().next();
    // SAFETY: platné rozhranie karty
    let vyrobca = k.as_ref().and_then(|k| unsafe { k.GetDesc1() }.ok()).map(|d| d.VendorId);
    let grafika = zariadenia(Some(&GUID_DEVCLASS_DISPLAY), "PCI\\CC_03");
    Zistene {
        // bez ovládača karta v zozname nie je, výrobcu však povie zariadenie
        vyrobca: vyrobca.or_else(|| grafika.iter().find_map(|g| g.vyrobca)).and_then(Vyrobca::z_cisla),
        grafika: grafika.into_iter().map(|g| g.stav).collect(),
        zvuk: zariadenia(Some(&GUID_DEVCLASS_MEDIA), "PCI\\CC_04").into_iter().map(|g| g.stav).collect(),
        // keď sa to zistiť nedá, nemá sa čo tvrdiť
        vystup_zvuku: zvuk::ma_vystup().unwrap_or(true),
        karta,
        obnovy: obnovy(okno),
        // SAFETY: jednoduchá otázka na systém
        na_dialku: unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0,
        setri: setri(),
        podpis: k.and_then(|k| Grafika::podpis(&k).ok()).unwrap_or_default(),
    }
}

/// Otvorí Nastavenia Windows alebo stránku výrobcu v prehliadači.
pub fn otvor(kam: Kam) -> bool {
    let adresa = HSTRING::from(kam.adresa());
    // SAFETY: texty sú ukončené nulou a žijú počas volania
    let v =
        unsafe { ShellExecuteW(None, w!("open"), &adresa, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    // podľa dokumentácie je hodnota nad 32 úspech
    v.0 as usize > 32
}

struct Najdene {
    stav: Zariadenie,
    /// číslo výrobcu z označenia PCI
    vyrobca: Option<u32>,
}

/// Zapojené zariadenia triedy a k nim tie, ktoré pre chýbajúci ovládač do žiadnej triedy nepatria; pozná ich začiatok
/// všeobecného označenia `druh`. Virtuálne sa vynechajú.
fn zariadenia(trieda: Option<&GUID>, druh: &str) -> Vec<Najdene> {
    let v_triede = zoznam(trieda).into_iter().filter(|id| skutocne(id)).filter_map(|id| {
        let uzol = uzol(&id)?;
        let zakladne =
            vlastnost(uzol, &DEVPKEY_Device_Service).iter().any(|s| s.eq_ignore_ascii_case("BasicDisplay"));
        Some(Najdene { stav: Zariadenie { zakladne, chyba: chyba(uzol) }, vyrobca: vyrobca(&id) })
    });
    let bez_triedy = zoznam(None).into_iter().filter(|id| id.starts_with("PCI\\")).filter_map(|id| {
        let uzol = uzol(&id)?;
        let chyba = chyba(uzol).filter(|c| *c == crate::kontrola::BEZ_OVLADACA)?;
        let patri = vlastnost(uzol, &DEVPKEY_Device_CompatibleIds).iter().any(|t| t.starts_with(druh));
        patri.then(|| Najdene {
            stav: Zariadenie { zakladne: false, chyba: Some(chyba) },
            vyrobca: vyrobca(&id),
        })
    });
    v_triede.chain(bez_triedy).collect()
}

/// Virtuálne obrazovky a zvukové karty programov nič nehovoria o počítači.
fn skutocne(id: &str) -> bool {
    !["ROOT\\", "SWD\\"].iter().any(|z| id.starts_with(z))
}

fn vyrobca(id: &str) -> Option<u32> {
    let cislo = id.strip_prefix("PCI\\VEN_")?.get(..4)?;
    u32::from_str_radix(cislo, 16).ok()
}

/// Označenia zapojených zariadení triedy, alebo všetkých.
fn zoznam(trieda: Option<&GUID>) -> Vec<String> {
    let filter = trieda.map(|t| HSTRING::from(format!("{{{t:?}}}")));
    let priznaky = CM_GETIDLIST_FILTER_PRESENT | if trieda.is_some() { CM_GETIDLIST_FILTER_CLASS } else { 0 };
    let filter = filter.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr()));
    let mut dlzka = 0;
    // SAFETY: filter žije počas volania, výstup je platná premenná
    if unsafe { CM_Get_Device_ID_List_SizeW(&mut dlzka, filter, priznaky) } != CR_SUCCESS || dlzka == 0 {
        return Vec::new();
    }
    let mut v = vec![0u16; dlzka as usize];
    // SAFETY: ako vyššie, zásobník má dĺžku, ktorú systém povedal
    if unsafe { CM_Get_Device_ID_ListW(filter, &mut v, priznaky) } != CR_SUCCESS {
        return Vec::new();
    }
    texty(&v)
}

/// Texty ukončené nulami.
fn texty(v: &[u16]) -> Vec<String> {
    v.split(|c| *c == 0).filter(|t| !t.is_empty()).map(String::from_utf16_lossy).collect()
}

fn uzol(id: &str) -> Option<u32> {
    let mut uzol = 0;
    // SAFETY: text je ukončený nulou, výstup je platná premenná
    let v = unsafe { CM_Locate_DevNodeW(&mut uzol, &HSTRING::from(id), CM_LOCATE_DEVNODE_NORMAL) };
    (v == CR_SUCCESS).then_some(uzol)
}

fn chyba(uzol: u32) -> Option<u32> {
    let (mut stav, mut cislo) = (CM_DEVNODE_STATUS_FLAGS::default(), CM_PROB::default());
    // SAFETY: výstupy sú platné premenné
    let v = unsafe { CM_Get_DevNode_Status(&mut stav, &mut cislo, uzol, 0) };
    (v == CR_SUCCESS && stav.0 & DN_HAS_PROBLEM.0 != 0).then_some(cislo.0)
}

/// Text alebo zoznam textov.
fn vlastnost(uzol: u32, kluc: &DEVPROPKEY) -> Vec<String> {
    let (mut druh, mut data) = (DEVPROPTYPE::default(), vec![0u8; 4096]);
    let mut dlzka = data.len() as u32;
    // SAFETY: zásobník má uvedenú dĺžku, výstupy sú platné premenné
    let v =
        unsafe { CM_Get_DevNode_PropertyW(uzol, kluc, &mut druh, Some(data.as_mut_ptr()), &mut dlzka, 0) };
    if v != CR_SUCCESS {
        return Vec::new();
    }
    data.truncate(dlzka as usize);
    texty(&data.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>())
}

/// Obnovy za sekundu obrazovky, na ktorej je okno: teraz a najviac v tom istom rozlíšení.
fn obnovy(okno: HWND) -> Option<(u32, u32)> {
    let mut o = MONITORINFOEXW::default();
    o.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: štruktúra má správnu veľkosť a začína sa MONITORINFO
    let ok = unsafe {
        let m = MonitorFromWindow(okno, MONITOR_DEFAULTTOPRIMARY);
        GetMonitorInfoW(m, (&raw mut o).cast::<MONITORINFO>())
    };
    if !ok.as_bool() {
        return None;
    }
    let rezim = |i| {
        let mut r = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        // SAFETY: meno je ukončené nulou, štruktúra má správnu veľkosť; bez príznakov príde len to, čo monitor vie
        let ok = unsafe {
            EnumDisplaySettingsExW(PCWSTR(o.szDevice.as_ptr()), i, &mut r, ENUM_DISPLAY_SETTINGS_FLAGS(0))
        };
        ok.as_bool().then_some(r)
    };
    let teraz = rezim(ENUM_CURRENT_SETTINGS)?;
    let rozmer = |r: &DEVMODEW| (r.dmPelsWidth, r.dmPelsHeight);
    let vsetky = (0..).map_while(|i| rezim(ENUM_DISPLAY_SETTINGS_MODE(i)));
    let najviac = vsetky.filter(|r| rozmer(r) == rozmer(&teraz)).map(|r| r.dmDisplayFrequency).max();
    Some((teraz.dmDisplayFrequency, najviac?))
}

/// Je zapnutý šetrič batérie?
fn setri() -> bool {
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: výstup je platná premenná
    unsafe { GetSystemPowerStatus(&mut s) }.is_ok() && s.SystemStatusFlag == 1
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::kontrola::posud;

    /// Na každom počítači, kde skúšky bežia: otázky na systém prejdú a program by sa zbytočne neozval.
    #[test]
    fn pocitac_na_skusky() {
        let z = zisti(HWND::default(), Skuska::default());
        println!("grafika {:?}, zvuk {:?}, výstup {}", z.grafika, z.zvuk, z.vystup_zvuku);
        println!("obnovy {:?}, na diaľku {}, šetrí {}", z.obnovy, z.na_dialku, z.setri);
        for n in posud(&z) {
            println!("nález {} (sám {}): {}", n.id, n.sam, n.veta);
            assert!(!n.sam, "{}", n.id);
        }
        println!("zapojených zariadení: {}", zoznam(None).len());
    }

    #[test]
    fn oznacenia() {
        assert_eq!(texty(&[65, 0, 66, 67, 0, 0]), ["A", "BC"]);
        assert_eq!(vyrobca("PCI\\VEN_10DE&DEV_1234&SUBSYS_0"), Some(0x10de));
        assert_eq!(vyrobca("USB\\VID_10DE"), None);
        assert!(skutocne("PCI\\VEN_8086") && !skutocne("ROOT\\DISPLAY\\0000") && !skutocne("SWD\\X"));
    }
}

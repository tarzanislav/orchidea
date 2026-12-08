//! Postup volaní media_kit (inventár #23) priamo nad funkciami rozhrania C z balíka – beží na každej platforme
//! v `cargo test` (bez `dlopen`, bez hardvéru): skúšobný dekodér (pruhy), softvérové kreslenie, súbor Matroska
//! z vlastného zapisovača (video H.264 + zvuk PCM, a samotný zvuk – virtuálne zvukové zariadenie).

#![allow(unsafe_code)]

mod spolocne;

use spolocne::{
    Api, Docasny, SRT, Softverove, V, matroska, matroska_s_titulkami, over_pruhy, postup, postup_titulkov,
    postup_vnutornych_titulkov, riadok,
};

/// Funkcia balíka ako ukazovateľ s typmi skúšky (rovnaké rozloženie – nepriehľadné rukoväte sú `void*`).
macro_rules! f {
    ($f:path) => {
        // SAFETY: ukazovatele na funkcie majú rovnakú veľkosť a volaciu konvenciu "C"; typy argumentov sú
        // rozložením zhodné (rukoväte ako void*, štruktúry #[repr(C)] podľa client.h)
        unsafe { spolocne::na_funkciu($f as *const std::ffi::c_void) }
    };
}

fn api() -> Api {
    use mpv::abi::*;
    Api {
        client_api_version: f!(mpv_client_api_version),
        error_string: f!(mpv_error_string),
        create: f!(mpv_create),
        initialize: f!(mpv_initialize),
        terminate_destroy: f!(mpv_terminate_destroy),
        set_option_string: f!(mpv_set_option_string),
        set_property: f!(mpv_set_property),
        set_property_string: f!(mpv_set_property_string),
        set_property_async: f!(mpv_set_property_async),
        get_property: f!(mpv_get_property),
        get_property_string: f!(mpv_get_property_string),
        free: f!(mpv_free),
        free_node_contents: f!(mpv_free_node_contents),
        observe_property: f!(mpv_observe_property),
        command: f!(mpv_command),
        command_async: f!(mpv_command_async),
        wait_event: f!(mpv_wait_event),
        set_wakeup_callback: f!(mpv_set_wakeup_callback),
        request_log_messages: f!(mpv_request_log_messages),
        hook_add: f!(mpv_hook_add),
        hook_continue: f!(mpv_hook_continue),
        render_context_create: f!(mpv_render_context_create),
        render_context_set_update_callback: f!(mpv_render_context_set_update_callback),
        render_context_render: f!(mpv_render_context_render),
        render_context_free: f!(mpv_render_context_free),
    }
}

#[test]
#[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna (prehrávač beží vo vlákne)")]
fn media_kit_video_so_zvukom_softverove_kreslenie() {
    // skúšobný dekodér cez premennú prostredia (ako v CI pri knižnici); voľba `lyra-dekoder` je to isté
    // SAFETY: nastavuje sa pred vytvorením rukoväte; skúšky v tomto súbore ju čítajú rovnako
    unsafe { std::env::set_var("LYRA_MPV_DEKODER", "skuska") };
    let subor = Docasny::novy("video.mkv", &matroska(64, 48, 10, 30, true, true));
    let v = postup(&api(), &subor.cesta(), 3.0, true, &mut Softverove::nove(128, 96));
    println!("{}", riadok("priamo-video", &v));
    over_pruhy(&v.pruhy, 6);
    assert!(v.snimok_pri_konci >= 15, "zobrazených snímok {}", v.snimok_pri_konci);
}

/// H98: S2 na doske bez hardvérového kodeku (03/04 RPi 3 B+, 06 RPi 5) – celý postup media_kit nad súborom Matroska
/// so **skutočným** tokom H.264 (3 × mini_b z `h264-dekoder/skusky`, 21 obrazov s obrazmi B po 0,1 s): voľba
/// `lyra-dekoder=sw` aj `auto` (media_kit posiela `hwdec=auto`; v CI bez V4L2 → softvér) – rozmer z toku,
/// `hwdec-current`, kreslenie, posun na 1 s (od IDR), koniec súboru, znova od začiatku.
#[test]
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
fn h98_media_kit_softverovy_h264() {
    let b = include_bytes!("../../../h264-dekoder/skusky/mini_b.264");
    let (mkv, w, h, n) = spolocne::matroska_h264(&[&b[..], b, b].concat(), 10);
    assert_eq!(n, 21);
    let subor = Docasny::novy("sw-h264.mkv", &mkv);
    for volba in ["sw", "auto"] {
        let v = spolocne::postup_s_volbami(
            &api(),
            &subor.cesta(),
            n as f64 / 10.0,
            true,
            &mut Softverove::nove(128, 96),
            &[("lyra-dekoder", volba)],
        );
        println!(
            "{} hwdec-current={:?} rozmer={:?}",
            riadok(&format!("h98-{volba}"), &v),
            v.hwdec_current,
            v.rozmer
        );
        assert_eq!(v.rozmer, (w as i64, h as i64), "{volba}: rozmer z toku");
        let hw = v.hwdec_current.as_deref();
        if volba == "sw" {
            assert_eq!(hw, Some("no"), "softvér hlási hwdec-current=no ako mpv");
        } else {
            assert!(matches!(hw, Some("no" | "v4l2m2m")), "{hw:?}");
        }
        assert!(v.snimok_pri_konci >= 8, "{volba}: zobrazených snímok {}", v.snimok_pri_konci);
        assert!(v.nakreslenych >= 2);
    }
}

/// H98 (CI so skúšobnými médiami `nastroje/skusobne_media.sh` – `SKLENIK_FILM_HEVC`, `SKLENIK_FILM_H264`: x265 a x264
/// 640 × 360 23,976 snímok/s, 10 s, FLAC, kľúčový obraz každú sekundu): celý postup media_kit so softvérovým
/// dekodérom (`lyra-dekoder=sw`) – rozmer, `hwdec-current=no`, posun, koniec, prehrávanie v reálnom čase.
#[test]
#[ignore]
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
fn h98_film_softverovy_dekoder() {
    for prem in ["SKLENIK_FILM_HEVC", "SKLENIK_FILM_H264"] {
        let Ok(cesta) = std::env::var(prem) else { continue };
        let v = spolocne::postup_s_volbami(
            &api(),
            &cesta,
            10.0,
            true,
            &mut Softverove::nove(160, 90),
            &[("lyra-dekoder", "sw")],
        );
        println!(
            "{} hwdec-current={:?} rozmer={:?}",
            riadok(&format!("h98-{prem}"), &v),
            v.hwdec_current,
            v.rozmer
        );
        assert_eq!(v.rozmer, (640, 360), "{prem}");
        assert_eq!(v.hwdec_current.as_deref(), Some("no"), "{prem}");
        assert!(v.snimok_pri_konci > 150, "{prem}: zobrazených snímok {}", v.snimok_pri_konci);
    }
}

#[test]
#[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna (prehrávač beží vo vlákne)")]
fn media_kit_samotny_zvuk() {
    // SAFETY: ako vyššie
    unsafe { std::env::set_var("LYRA_MPV_DEKODER", "skuska") };
    let subor = Docasny::novy("zvuk.mkv", &matroska(64, 48, 10, 30, false, true));
    let v = postup(&api(), &subor.cesta(), 3.0, false, &mut Softverove::nove(32, 16));
    println!("{}", riadok("priamo-zvuk", &v));
}

#[test]
#[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna (prehrávač beží vo vlákne)")]
fn titulky_sub_add_sid_sub_text_a_kreslenie() {
    // SAFETY: ako vyššie
    unsafe { std::env::set_var("LYRA_MPV_DEKODER", "skuska") };
    let subor = Docasny::novy("titulky.mkv", &matroska(64, 48, 10, 30, true, false));
    let v = postup_titulkov(&api(), &subor.cesta(), SRT, &mut Softverove::nove(320, 240));
    println!(
        "LYRA_TITULKY priamo-sw dole={} hore={} udalosti={:?}",
        v.zmenenych_dole, v.zmenenych_hore, v.udalosti_sub_text
    );
    assert!(v.zmenenych_dole > 100, "titulok v dolnej časti: {}", v.zmenenych_dole);
    assert_eq!(v.zmenenych_hore, 0, "horná polovica bez zmeny");
}

#[test]
#[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna (prehrávač beží vo vlákne)")]
fn titulky_zo_stopy_kontajnera() {
    // SAFETY: ako vyššie
    unsafe { std::env::set_var("LYRA_MPV_DEKODER", "skuska") };
    let t = [(500, 1500, "Vnútorný <i>titulok</i>"), (2000, 2600, "Druhý")];
    let subor = Docasny::novy("vnutorne.mkv", &matroska_s_titulkami(64, 48, 10, 30, true, false, &t));
    let zoznam = postup_vnutornych_titulkov(&api(), &subor.cesta());
    let V::Pole(p) = zoznam else { panic!("track-list") };
    let s = p.iter().find(|s| s.k("type") == Some(&V::T("sub".into()))).expect("stopa titulkov");
    assert_eq!(s.k("codec"), Some(&V::T("subrip".into())));
    assert_eq!(s.k("external"), Some(&V::B(false)));
    assert_eq!(s.k("lang"), Some(&V::T("slk".into())));
    assert_eq!(s.k("id"), Some(&V::I(1)));
}

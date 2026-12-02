//! Postup volaní media_kit (inventár #23) priamo nad funkciami rozhrania C z balíka – beží na každej platforme
//! v `cargo test` (bez `dlopen`, bez hardvéru): skúšobný dekodér (pruhy), softvérové kreslenie, súbor Matroska
//! z vlastného zapisovača (video H.264 + zvuk PCM, a samotný zvuk – virtuálne zvukové zariadenie).

#![allow(unsafe_code)]

mod spolocne;

use spolocne::{Api, Docasny, Softverove, matroska, over_pruhy, postup, riadok};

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
    let subor = Docasny::novy("video.mkv", &matroska(64, 48, 10, 20, true, true));
    let v = postup(&api(), &subor.cesta(), 2.0, true, &mut Softverove::nove(128, 96));
    println!("{}", riadok("priamo-video", &v));
    over_pruhy(&v.pruhy, 6);
    assert!(v.snimok_pri_konci >= 15, "zobrazených snímok {}", v.snimok_pri_konci);
}

#[test]
#[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna (prehrávač beží vo vlákne)")]
fn media_kit_samotny_zvuk() {
    // SAFETY: ako vyššie
    unsafe { std::env::set_var("LYRA_MPV_DEKODER", "skuska") };
    let subor = Docasny::novy("zvuk.mkv", &matroska(64, 48, 10, 20, false, true));
    let v = postup(&api(), &subor.cesta(), 2.0, false, &mut Softverove::nove(32, 16));
    println!("{}", riadok("priamo-zvuk", &v));
}

//! Sledovanie nad skutočnou libmpv (ak je v systéme – v CI balík libmpv-dev z Ubuntu, rozhodca): volania prejdú,
//! záznam má mená funkcií, vlastností, príkazov a udalostí, **nemá** adresu média ani text záznamu mpv.
#![allow(unsafe_code)]
#![cfg(all(unix, not(target_family = "wasm")))]

use mpv_sledovanie::abi::*;
use std::ffi::{CStr, CString, c_char, c_int, c_void};

/// Skutočný súbor libmpv v systéme (plná cesta, nie odkaz – sledovanie ho otvára len plnou cestou).
fn skutocna() -> Option<std::path::PathBuf> {
    ["/usr/lib/x86_64-linux-gnu/libmpv.so.2", "/usr/lib/aarch64-linux-gnu/libmpv.so.2"]
        .iter()
        .find_map(|c| std::fs::canonicalize(c).ok())
}

#[test]
fn nad_skutocnou_libmpv() {
    let Some(k) = skutocna() else {
        eprintln!(
            "skutočná libmpv nie je nainštalovaná – skúška preskočená (v CI ju nainštaluje úloha lyra-sledovanie)"
        );
        return;
    };
    let zaznam = std::env::temp_dir().join(format!("lyra-sledovanie-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&zaznam);
    // SAFETY: jediná skúška v tomto procese, premenné sa nastavia pred prvým volaním knižnice
    unsafe {
        std::env::set_var("LYRA_SLEDOVANIE_KNIZNICA", &k);
        std::env::set_var("LYRA_SLEDOVANIE_ZAZNAM", &zaznam);
    }
    let c = |s: &str| CString::new(s).unwrap();
    unsafe {
        assert_eq!(mpv_client_api_version() >> 16, 2);
        let h = mpv_create();
        assert!(!h.is_null());
        for (m, v) in [("vo", "null"), ("ao", "null"), ("idle", "yes"), ("config", "no")] {
            assert_eq!(mpv_set_option_string(h, c(m).as_ptr(), c(v).as_ptr()), 0, "{m}");
        }
        assert_eq!(mpv_request_log_messages(h, c("error").as_ptr()), 0);
        assert_eq!(mpv_observe_property(h, 1, c("idle-active").as_ptr(), 3), 0);
        assert_eq!(mpv_initialize(h), 0);
        // tajná adresa: do záznamu sa nesmie dostať
        let tajne = std::env::temp_dir().join("tajne-heslo-xyz.mkv");
        let a = [c("loadfile"), c(tajne.to_str().unwrap())];
        let mut p: Vec<*const c_char> = a.iter().map(|x| x.as_ptr()).collect();
        p.push(std::ptr::null());
        assert_eq!(mpv_command_async(h, 7, p.as_ptr()), 0);
        let mut koniec = false;
        for _ in 0..500 {
            let e = mpv_wait_event(h, 0.02) as *const c_int;
            if *e == 7 {
                koniec = true;
                break;
            }
        }
        assert!(koniec, "END_FILE pre neexistujúci súbor");
        let mut n = [0u64; 2]; // mpv_node: 16 B, zarovnanie 8
        assert_eq!(mpv_get_property(h, c("playlist").as_ptr(), 6, n.as_mut_ptr() as *mut c_void), 0);
        mpv_free_node_contents(n.as_mut_ptr() as *mut c_void);
        // nečinnosť nastane po END_FILE (v CI o chvíľu neskôr) – čaká sa najviac 5 s
        let mut necinne = false;
        for _ in 0..250 {
            let t = mpv_get_property_string(h, c("idle-active").as_ptr());
            assert!(!t.is_null());
            necinne = CStr::from_ptr(t).to_bytes() == b"yes";
            mpv_free(t as *mut c_void);
            if necinne {
                break;
            }
            mpv_wait_event(h, 0.02);
        }
        assert!(necinne, "idle-active po neúspešnom načítaní");
        mpv_terminate_destroy(h);
    }
    let z = std::fs::read_to_string(&zaznam).unwrap();
    let _ = std::fs::remove_file(&zaznam);
    for ma in [
        "skutočná libmpv: ",
        "PRVÉ mpv_create · vlákno 0",
        "mpv_set_option_string vo → 0",
        "mpv_command_async loadfile reply≠0 → 0",
        "udalosť END_FILE dôvod=4",
        "udalosť LOG_MESSAGE",
        "kľúče playlist",
        "SÚHRN",
    ] {
        assert!(z.contains(ma), "záznam nemá „{ma}“:\n{z}");
    }
    for nesmie in ["tajne", "heslo", "xyz.mkv", "/tmp/"] {
        assert!(!z.contains(nesmie), "záznam obsahuje „{nesmie}“:\n{z}");
    }
}

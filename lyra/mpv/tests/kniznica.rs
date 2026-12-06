//! Hotová knižnica `libmpv.so` otvorená cez `dlopen` ako aplikácia (Linux, glibc) – postup volaní media_kit
//! (inventár #23) cez symboly z `dlsym`: meno pre zavádzač (soname) `libmpv.so.2`, softvérové kreslenie a s
//! `LYRA_GL=1` aj kreslenie OpenGL ES do rámca (FBO) v Mesa (llvmpipe – nezávislý rozhodca, ako
//! `sklenik/kreslenie/tests/mesa`; knižnica Mesa nelinkuje, funkcie GL dostane cez `get_proc_address`).
//!
//! Knižnica: `LYRA_MPV_KNIZNICA=<cesta>`, inak `libmpv.so` vedľa skúšky (cargo ju zostaví s balíkom). Bez nej sa
//! skúška preskočí s upozornením (napr. cieľ musl – tam cdylib nie je).

#![cfg(all(target_os = "linux", target_env = "gnu"))]
#![allow(unsafe_code)]

mod spolocne;

#[allow(dead_code, clippy::all)]
#[path = "../../../sklenik/kreslenie/tests/mesa/egl.rs"]
mod egl;

use spolocne::{
    Api, Docasny, FboC, InitGlC, Kreslenie, ParamC, SRT, Softverove, matroska, over_pruhy, postup,
    postup_titulkov, riadok,
};
use std::ffi::{CStr, CString, c_char, c_int, c_void};

#[link(name = "dl")]
unsafe extern "C" {
    fn dlopen(subor: *const c_char, priznaky: c_int) -> *mut c_void;
    fn dlsym(kniznica: *mut c_void, meno: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}

const RTLD_NOW: c_int = 2;
const RTLD_LOCAL: c_int = 0;

fn cesta_kniznice() -> Option<String> {
    if let Ok(c) = std::env::var("LYRA_MPV_KNIZNICA") {
        return Some(c);
    }
    let exe = std::env::current_exe().ok()?;
    let priecinok = exe.parent()?;
    [priecinok.join("libmpv.so"), priecinok.join("../libmpv.so")]
        .into_iter()
        .find(|p| p.exists())
        .map(|p| p.to_string_lossy().into_owned())
}

/// Otvorí knižnicu a načíta tabuľku funkcií (chýbajúci symbol = chyba skúšky).
fn otvor() -> Option<(Api, String)> {
    let Some(cesta) = cesta_kniznice() else {
        println!("LYRA_KNIZNICA preskočené: libmpv.so vedľa skúšky nie je (cieľ bez cdylib?)");
        return None;
    };
    let c = CString::new(cesta.clone()).unwrap();
    // SAFETY: platný reťazec; knižnica ostane otvorená do konca procesu
    let k = unsafe { dlopen(c.as_ptr(), RTLD_NOW | RTLD_LOCAL) };
    if k.is_null() {
        // SAFETY: dlerror vráti reťazec alebo NULL
        let e = unsafe { dlerror() };
        let e = if e.is_null() {
            String::new()
        } else {
            unsafe { CStr::from_ptr(e) }.to_string_lossy().into_owned()
        };
        panic!("dlopen {cesta}: {e}");
    }
    let s = |m: &str| -> *const c_void {
        let c = CString::new(m).unwrap();
        // SAFETY: platná rukoväť a reťazec
        let p = unsafe { dlsym(k, c.as_ptr()) };
        assert!(!p.is_null(), "symbol {m} chýba");
        p
    };
    // všetkých 54 funkcií verejného rozhrania (inventár §6 – Ubuntu libmpv2 0.37: 54 mpv_*)
    let vsetky = [
        "abort_async_command",
        "client_api_version",
        "client_id",
        "client_name",
        "command",
        "command_async",
        "command_node",
        "command_node_async",
        "command_ret",
        "command_string",
        "create",
        "create_client",
        "create_weak_client",
        "del_property",
        "destroy",
        "error_string",
        "event_name",
        "event_to_node",
        "free",
        "free_node_contents",
        "get_property",
        "get_property_async",
        "get_property_osd_string",
        "get_property_string",
        "get_time_ns",
        "get_time_us",
        "get_wakeup_pipe",
        "hook_add",
        "hook_continue",
        "initialize",
        "load_config_file",
        "observe_property",
        "render_context_create",
        "render_context_free",
        "render_context_get_info",
        "render_context_render",
        "render_context_report_swap",
        "render_context_set_parameter",
        "render_context_set_update_callback",
        "render_context_update",
        "request_event",
        "request_log_messages",
        "set_option",
        "set_option_string",
        "set_property",
        "set_property_async",
        "set_property_string",
        "set_wakeup_callback",
        "stream_cb_add_ro",
        "terminate_destroy",
        "unobserve_property",
        "wait_async_requests",
        "wait_event",
        "wakeup",
    ];
    assert_eq!(vsetky.len(), 54);
    for m in vsetky {
        s(&format!("mpv_{m}"));
    }
    macro_rules! f {
        ($m:literal) => {
            // SAFETY: symbol z knižnice s rozhraním podľa client.h/render.h
            unsafe { spolocne::na_funkciu(s($m)) }
        };
    }
    let api = Api {
        client_api_version: f!("mpv_client_api_version"),
        error_string: f!("mpv_error_string"),
        create: f!("mpv_create"),
        initialize: f!("mpv_initialize"),
        terminate_destroy: f!("mpv_terminate_destroy"),
        set_option_string: f!("mpv_set_option_string"),
        set_property: f!("mpv_set_property"),
        set_property_string: f!("mpv_set_property_string"),
        set_property_async: f!("mpv_set_property_async"),
        get_property: f!("mpv_get_property"),
        get_property_string: f!("mpv_get_property_string"),
        free: f!("mpv_free"),
        free_node_contents: f!("mpv_free_node_contents"),
        observe_property: f!("mpv_observe_property"),
        command: f!("mpv_command"),
        command_async: f!("mpv_command_async"),
        wait_event: f!("mpv_wait_event"),
        set_wakeup_callback: f!("mpv_set_wakeup_callback"),
        request_log_messages: f!("mpv_request_log_messages"),
        hook_add: f!("mpv_hook_add"),
        hook_continue: f!("mpv_hook_continue"),
        render_context_create: f!("mpv_render_context_create"),
        render_context_set_update_callback: f!("mpv_render_context_set_update_callback"),
        render_context_render: f!("mpv_render_context_render"),
        render_context_free: f!("mpv_render_context_free"),
    };
    Some((api, cesta))
}

/// Meno pre zavádzač (DT_SONAME) zo súboru ELF – vlastné čítanie hlavičiek (ELF64 aj ELF32, little-endian).
fn soname(cesta: &str) -> Option<String> {
    let d = std::fs::read(cesta).ok()?;
    if d.get(..4)? != b"\x7fELF" || d[5] != 1 {
        return None;
    }
    let b64 = d[4] == 2;
    let u = |o: usize, n: usize| -> Option<u64> {
        let s = d.get(o..o + n)?;
        Some(s.iter().rev().fold(0u64, |a, &x| (a << 8) | x as u64))
    };
    let (shoff, shentsize, shnum) = if b64 {
        (u(0x28, 8)? as usize, u(0x3A, 2)? as usize, u(0x3C, 2)? as usize)
    } else {
        (u(0x20, 4)? as usize, u(0x2E, 2)? as usize, u(0x30, 2)? as usize)
    };
    let sekcia = |i: usize| -> Option<(u64, usize, usize, usize)> {
        let o = shoff + i * shentsize;
        if b64 {
            Some((u(o + 4, 4)?, u(o + 0x18, 8)? as usize, u(o + 0x20, 8)? as usize, u(o + 0x28, 4)? as usize))
        } else {
            Some((u(o + 4, 4)?, u(o + 0x10, 4)? as usize, u(o + 0x14, 4)? as usize, u(o + 0x18, 4)? as usize))
        }
    };
    for i in 0..shnum {
        let (typ, off, size, link) = sekcia(i)?;
        if typ != 6 {
            continue; // SHT_DYNAMIC
        }
        let (_, stroff, _, _) = sekcia(link)?;
        let krok = if b64 { 16 } else { 8 };
        for k in (off..off + size).step_by(krok) {
            let (tag, val) = if b64 { (u(k, 8)?, u(k + 8, 8)?) } else { (u(k, 4)?, u(k + 4, 4)?) };
            if tag == 14 {
                let z = stroff + val as usize;
                let n = d[z..].iter().position(|&b| b == 0)?;
                return Some(String::from_utf8_lossy(&d[z..z + n]).into_owned());
            }
        }
    }
    None
}

#[test]
fn kniznica_cez_dlopen_softverove_kreslenie() {
    let Some((api, cesta)) = otvor() else { return };
    assert_eq!(soname(&cesta).as_deref(), Some("libmpv.so.2"), "{cesta}");
    let d = std::fs::read(&cesta).unwrap();
    let znacka = b"ORCHIDEA-LYRA-VERZIA: ";
    let i = d.windows(znacka.len()).position(|w| w == znacka).expect("značka verzie");
    let verzia: String = d[i + znacka.len()..]
        .iter()
        .take_while(|&&b| (0x20..0x7f).contains(&b))
        .map(|&b| b as char)
        .collect();
    println!("LYRA_KNIZNICA {cesta} soname=libmpv.so.2 verzia={verzia}");
    // SAFETY: pred vytvorením rukoväte; tento proces má len túto skúšku s premennou
    unsafe { std::env::set_var("LYRA_MPV_DEKODER", "skuska") };
    let subor = Docasny::novy("dlopen.mkv", &matroska(64, 48, 10, 30, true, true));
    let v = postup(&api, &subor.cesta(), 3.0, true, &mut Softverove::nove(128, 96));
    println!("{}", riadok("dlopen-sw", &v));
    over_pruhy(&v.pruhy, 6);
}

/// Kreslenie cez OpenGL ES (Mesa) – rámec ako od media_kit: FBO s textúrou RGBA, FLIP_Y = 0,
/// BLOCK_FOR_TARGET_TIME = 0.
struct GlMesa {
    mesa: Box<egl::Mesa>,
    ram: egl::Ram,
    init: Box<InitGlC>,
    api_typ: CString,
    fbo: Box<FboC>,
    nula: Box<c_int>,
    /// posledný prečítaný rámec (riadky od horného okraja obrazu – FLIP_Y = 0)
    posledny: Vec<u8>,
}

unsafe extern "C" fn ziskaj(ctx: *mut c_void, meno: *const c_char) -> *mut c_void {
    // SAFETY: ctx je Box<Mesa> skúšky, meno reťazec od knižnice
    unsafe {
        let m = &*(ctx as *const egl::Mesa);
        m.ziskaj(&CStr::from_ptr(meno).to_string_lossy()) as *mut c_void
    }
}

impl Kreslenie for GlMesa {
    fn parametre(&mut self) -> Vec<ParamC> {
        self.init.ctx = &*self.mesa as *const egl::Mesa as *mut c_void;
        vec![
            ParamC { typ: 1, data: self.api_typ.as_ptr() as *mut c_void },
            ParamC { typ: 2, data: &mut *self.init as *mut InitGlC as *mut c_void },
        ]
    }
    fn kresli(&mut self, api: &Api, ctx: *mut c_void) -> Vec<[u8; 3]> {
        let mut p = [
            ParamC { typ: 3, data: &mut *self.fbo as *mut FboC as *mut c_void },
            ParamC { typ: 4, data: &mut *self.nula as *mut c_int as *mut c_void },
            ParamC { typ: 12, data: &mut *self.nula as *mut c_int as *mut c_void },
            ParamC { typ: 0, data: std::ptr::null_mut() },
        ];
        // SAFETY: parametre žijú počas volania, kontext GL je aktuálny v tomto vlákne
        let r = unsafe { (api.render_context_render)(ctx, p.as_mut_ptr()) };
        assert_eq!(r, 0, "mpv_render_context_render (opengl)");
        assert_eq!(self.mesa.chyba(), 0, "chyba GL po kreslení");
        let body = self.mesa.citaj(&self.ram);
        self.posledny = body.clone();
        let (w, h) = (self.ram.w as usize, self.ram.h as usize);
        let y = h / 2;
        (0..8)
            .map(|i| {
                let x = (2 * i + 1) * w / 16;
                let o = (y * w + x) * 4;
                [body[o], body[o + 1], body[o + 2]]
            })
            .collect()
    }
    fn popis(&self) -> String {
        format!("OpenGL ES {}×{} ({})", self.ram.w, self.ram.h, self.mesa.popis)
    }
    fn obraz(&self) -> (usize, usize, Vec<u8>) {
        (self.ram.w as usize, self.ram.h as usize, self.posledny.clone())
    }
}

impl GlMesa {
    fn novy(w: i32, h: i32) -> GlMesa {
        let mesa = Box::new(egl::Mesa::otvor().expect("Mesa EGL"));
        let ram = mesa.novy_ram(w, h).expect("rámec");
        let mut gl = GlMesa {
            mesa,
            ram,
            init: Box::new(InitGlC { get_proc_address: Some(ziskaj), ctx: std::ptr::null_mut() }),
            api_typ: CString::new("opengl").unwrap(),
            fbo: Box::new(FboC { fbo: 0, w, h, internal_format: 0 }),
            nula: Box::new(0),
            posledny: Vec::new(),
        };
        gl.fbo.fbo = gl.ram.fbo as c_int;
        gl
    }
}

#[test]
fn kniznica_cez_dlopen_opengl_es_mesa() {
    if std::env::var_os("LYRA_GL").is_none() {
        println!("LYRA_GL preskočené: bez LYRA_GL=1 (Mesa EGL)");
        return;
    }
    let Some((api, _)) = otvor() else { return };
    let mut gl = GlMesa::novy(128, 96);
    let verzia = gl.mesa.retazec_gl(egl::GL_VERSION);
    // SAFETY: pred vytvorením rukoväte
    unsafe { std::env::set_var("LYRA_MPV_DEKODER", "skuska") };
    let subor = Docasny::novy("gl.mkv", &matroska(64, 48, 10, 30, true, false));
    let v = postup(&api, &subor.cesta(), 3.0, true, &mut gl);
    println!("LYRA_GL {verzia}");
    println!("{}", riadok("dlopen-gl", &v));
    over_pruhy(&v.pruhy, 6);
    gl.mesa.zmaz_ram(&gl.ram);
}

/// Titulky cez knižnicu otvorenú `dlopen`: sub-add SRT, sid, sub-text v čase, kreslenie do snímky softvérovo a
/// s `LYRA_GL=1` aj cez OpenGL ES (prekryv textúrou v Mesa).
#[test]
fn kniznica_cez_dlopen_titulky() {
    let Some((api, _)) = otvor() else { return };
    // SAFETY: pred vytvorením rukoväte
    unsafe { std::env::set_var("LYRA_MPV_DEKODER", "skuska") };
    let subor = Docasny::novy("titulky.mkv", &matroska(64, 48, 10, 30, true, false));
    let v = postup_titulkov(&api, &subor.cesta(), SRT, &mut Softverove::nove(320, 240));
    println!("LYRA_TITULKY dlopen-sw dole={} hore={}", v.zmenenych_dole, v.zmenenych_hore);
    assert!(v.zmenenych_dole > 100 && v.zmenenych_hore == 0, "{v:?}");
    if std::env::var_os("LYRA_GL").is_none() {
        println!("LYRA_GL preskočené: titulky cez OpenGL ES bez LYRA_GL=1");
        return;
    }
    let mut gl = GlMesa::novy(320, 240);
    let v = postup_titulkov(&api, &subor.cesta(), SRT, &mut gl);
    println!("LYRA_TITULKY dlopen-gl dole={} hore={}", v.zmenenych_dole, v.zmenenych_hore);
    assert!(v.zmenenych_dole > 100 && v.zmenenych_hore == 0, "{v:?}");
    gl.mesa.zmaz_ram(&gl.ram);
}

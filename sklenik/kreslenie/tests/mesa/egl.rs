//! Skutočný kontext OpenGL ES z knižníc Mesa cez EGL – len pre skúšku (nezávislý rozhodca, softvérový
//! llvmpipe v CI). Výrobok (balík KRESLENIE) tieto knižnice nikdy nelinkuje: funkcie GL dostane od aplikácie.
//!
//! Vlastné deklarácie FFI podľa noriem Khronos (EGL 1.5, OpenGL ES 2.0.25): `dlopen`/`dlsym` z knižnice C,
//! knižnica `libEGL.so.1` sa otvorí až za behu, funkcie GL cez `eglGetProcAddress` (záloha `dlsym`
//! v `libGLESv2.so.2`). Jediný nebezpečný kód skúšky je tu; `main.rs` volá len bezpečné metódy.

#![allow(unsafe_code)]

use std::ffi::{CStr, CString, c_char, c_void};

// v glibc je dlopen v libc aj v libdl (náhrada); v musl je priamo v knižnici C
#[cfg_attr(not(target_env = "musl"), link(name = "dl"))]
unsafe extern "C" {
    fn dlopen(subor: *const c_char, priznaky: i32) -> *mut c_void;
    fn dlsym(kniznica: *mut c_void, meno: *const c_char) -> *mut c_void;
}

const RTLD_NOW: i32 = 2;

type Ukaz = *mut c_void;

// EGL 1.5 (Khronos) a EGL_MESA_platform_surfaceless
const EGL_NONE: i32 = 0x3038;
const EGL_RED_SIZE: i32 = 0x3024;
const EGL_GREEN_SIZE: i32 = 0x3023;
const EGL_BLUE_SIZE: i32 = 0x3022;
const EGL_ALPHA_SIZE: i32 = 0x3021;
const EGL_SURFACE_TYPE: i32 = 0x3033;
const EGL_PBUFFER_BIT: i32 = 0x0001;
const EGL_RENDERABLE_TYPE: i32 = 0x3040;
const EGL_OPENGL_ES2_BIT: i32 = 0x0004;
const EGL_DONT_CARE: i32 = -1;
const EGL_WIDTH: i32 = 0x3057;
const EGL_HEIGHT: i32 = 0x3056;
const EGL_CONTEXT_CLIENT_VERSION: i32 = 0x3098;
const EGL_OPENGL_ES_API: u32 = 0x30A0;
const EGL_VENDOR: i32 = 0x3053;
const EGL_VERSION: i32 = 0x3054;
const EGL_EXTENSIONS: i32 = 0x3055;
const EGL_PLATFORM_SURFACELESS_MESA: u32 = 0x31DD;

// OpenGL ES 2.0.25
pub const GL_VENDOR: u32 = 0x1F00;
pub const GL_RENDERER: u32 = 0x1F01;
pub const GL_VERSION: u32 = 0x1F02;
pub const GL_SHADING_LANGUAGE_VERSION: u32 = 0x8B8C;
const GL_EXTENSIONS: u32 = 0x1F03;
const GL_NO_ERROR: u32 = 0;
const GL_TEXTURE_2D: u32 = 0x0DE1;
const GL_TEXTURE0: u32 = 0x84C0;
const GL_RGBA: u32 = 0x1908;
const GL_UNSIGNED_BYTE: u32 = 0x1401;
const GL_FLOAT: u32 = 0x1406;
const GL_NEAREST: i32 = 0x2600;
const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
const GL_FRAMEBUFFER: u32 = 0x8D40;
const GL_COLOR_ATTACHMENT0: u32 = 0x8CE0;
const GL_FRAMEBUFFER_COMPLETE: u32 = 0x8CD5;
const GL_ARRAY_BUFFER: u32 = 0x8892;
const GL_STATIC_DRAW: u32 = 0x88E4;
const GL_VERTEX_SHADER: u32 = 0x8B31;
const GL_FRAGMENT_SHADER: u32 = 0x8B30;
const GL_COMPILE_STATUS: u32 = 0x8B81;
const GL_LINK_STATUS: u32 = 0x8B82;
const GL_CURRENT_PROGRAM: u32 = 0x8B8D;
const GL_ACTIVE_TEXTURE: u32 = 0x84E0;
const GL_TEXTURE_BINDING_2D: u32 = 0x8069;
const GL_ARRAY_BUFFER_BINDING: u32 = 0x8894;
const GL_FRAMEBUFFER_BINDING: u32 = 0x8CA6;
const GL_VIEWPORT: u32 = 0x0BA2;
const GL_SCISSOR_BOX: u32 = 0x0C10;
const GL_COLOR_CLEAR_VALUE: u32 = 0x0C22;
const GL_UNPACK_ALIGNMENT: u32 = 0x0CF5;
const GL_PACK_ALIGNMENT: u32 = 0x0D05;
const GL_MAX_TEXTURE_SIZE: u32 = 0x0D33;
const GL_BLEND: u32 = 0x0BE2;
const GL_SCISSOR_TEST: u32 = 0x0C11;
const GL_DEPTH_TEST: u32 = 0x0B71;
const GL_CULL_FACE: u32 = 0x0B44;
const GL_STENCIL_TEST: u32 = 0x0B90;
const GL_DITHER: u32 = 0x0BD0;
const GL_VERTEX_ATTRIB_ARRAY_ENABLED: u32 = 0x8622;
const GL_VERTEX_ATTRIB_ARRAY_SIZE: u32 = 0x8623;
const GL_VERTEX_ATTRIB_ARRAY_STRIDE: u32 = 0x8624;
const GL_VERTEX_ATTRIB_ARRAY_TYPE: u32 = 0x8625;
const GL_VERTEX_ATTRIB_ARRAY_NORMALIZED: u32 = 0x886A;
const GL_VERTEX_ATTRIB_ARRAY_BUFFER_BINDING: u32 = 0x889F;
const GL_VERTEX_ATTRIB_ARRAY_POINTER: u32 = 0x8645;
// OpenGL ES 3.0 (len v kontexte ES 3 – Panfrost na S905X3 dá aplikácii ES 3.1)
const GL_VERTEX_ARRAY_BINDING: u32 = 0x85B5;

macro_rules! tabulka {
    ($nazov:ident, $popis:literal { $($pole:ident : $meno:literal => fn($($a:ty),*) $(-> $r:ty)?;)* }) => {
        #[doc = $popis]
        #[allow(clippy::type_complexity)]
        struct $nazov { $($pole: unsafe extern "C" fn($($a),*) $(-> $r)?,)* }

        impl $nazov {
            fn nacitaj(ziskaj: &mut dyn FnMut(&str) -> *const c_void) -> Result<$nazov, String> {
                Ok($nazov { $($pole: {
                    let p = ziskaj($meno);
                    if p.is_null() {
                        return Err(format!("chýba funkcia {}", $meno));
                    }
                    // SAFETY: ukazovateľ na funkciu daného mena; prototyp podľa normy Khronos (EGL 1.5,
                    // OpenGL ES 2.0.25) – ukazovateľ na funkciu má rovnakú veľkosť ako `*const c_void`.
                    unsafe { std::mem::transmute::<*const c_void, unsafe extern "C" fn($($a),*) $(-> $r)?>(p) }
                },)* })
            }
        }
    };
}

tabulka!(Egl, "Funkcie EGL 1.4/1.5 z `libEGL.so.1`." {
    get_proc_address: "eglGetProcAddress" => fn(*const c_char) -> *const c_void;
    get_error: "eglGetError" => fn() -> i32;
    query_string: "eglQueryString" => fn(Ukaz, i32) -> *const c_char;
    get_display: "eglGetDisplay" => fn(Ukaz) -> Ukaz;
    initialize: "eglInitialize" => fn(Ukaz, *mut i32, *mut i32) -> u32;
    bind_api: "eglBindAPI" => fn(u32) -> u32;
    choose_config: "eglChooseConfig" => fn(Ukaz, *const i32, *mut Ukaz, i32, *mut i32) -> u32;
    create_context: "eglCreateContext" => fn(Ukaz, Ukaz, Ukaz, *const i32) -> Ukaz;
    create_pbuffer_surface: "eglCreatePbufferSurface" => fn(Ukaz, Ukaz, *const i32) -> Ukaz;
    make_current: "eglMakeCurrent" => fn(Ukaz, Ukaz, Ukaz, Ukaz) -> u32;
    destroy_surface: "eglDestroySurface" => fn(Ukaz, Ukaz) -> u32;
    destroy_context: "eglDestroyContext" => fn(Ukaz, Ukaz) -> u32;
    terminate: "eglTerminate" => fn(Ukaz) -> u32;
});

tabulka!(GlSkusky, "Funkcie OpenGL ES 2.0, ktoré potrebuje skúška (rámec, čítanie bodov, stav aplikácie)." {
    get_string: "glGetString" => fn(u32) -> *const c_char;
    get_error: "glGetError" => fn() -> u32;
    get_integerv: "glGetIntegerv" => fn(u32, *mut i32);
    get_floatv: "glGetFloatv" => fn(u32, *mut f32);
    is_enabled: "glIsEnabled" => fn(u32) -> u8;
    enable: "glEnable" => fn(u32);
    gen_textures: "glGenTextures" => fn(i32, *mut u32);
    delete_textures: "glDeleteTextures" => fn(i32, *const u32);
    bind_texture: "glBindTexture" => fn(u32, u32);
    active_texture: "glActiveTexture" => fn(u32);
    tex_parameteri: "glTexParameteri" => fn(u32, u32, i32);
    tex_image_2d: "glTexImage2D" => fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
    gen_framebuffers: "glGenFramebuffers" => fn(i32, *mut u32);
    delete_framebuffers: "glDeleteFramebuffers" => fn(i32, *const u32);
    bind_framebuffer: "glBindFramebuffer" => fn(u32, u32);
    framebuffer_texture_2d: "glFramebufferTexture2D" => fn(u32, u32, u32, u32, i32);
    check_framebuffer_status: "glCheckFramebufferStatus" => fn(u32) -> u32;
    read_pixels: "glReadPixels" => fn(i32, i32, i32, i32, u32, u32, *mut c_void);
    pixel_storei: "glPixelStorei" => fn(u32, i32);
    viewport: "glViewport" => fn(i32, i32, i32, i32);
    scissor: "glScissor" => fn(i32, i32, i32, i32);
    clear_color: "glClearColor" => fn(f32, f32, f32, f32);
    create_shader: "glCreateShader" => fn(u32) -> u32;
    shader_source: "glShaderSource" => fn(u32, i32, *const *const c_char, *const i32);
    compile_shader: "glCompileShader" => fn(u32);
    get_shaderiv: "glGetShaderiv" => fn(u32, u32, *mut i32);
    delete_shader: "glDeleteShader" => fn(u32);
    create_program: "glCreateProgram" => fn() -> u32;
    attach_shader: "glAttachShader" => fn(u32, u32);
    bind_attrib_location: "glBindAttribLocation" => fn(u32, u32, *const c_char);
    link_program: "glLinkProgram" => fn(u32);
    get_programiv: "glGetProgramiv" => fn(u32, u32, *mut i32);
    use_program: "glUseProgram" => fn(u32);
    delete_program: "glDeleteProgram" => fn(u32);
    gen_buffers: "glGenBuffers" => fn(i32, *mut u32);
    delete_buffers: "glDeleteBuffers" => fn(i32, *const u32);
    bind_buffer: "glBindBuffer" => fn(u32, u32);
    buffer_data: "glBufferData" => fn(u32, isize, *const c_void, u32);
    vertex_attrib_pointer: "glVertexAttribPointer" => fn(u32, i32, u32, u8, i32, *const c_void);
    enable_vertex_attrib_array: "glEnableVertexAttribArray" => fn(u32);
    get_vertex_attribiv: "glGetVertexAttribiv" => fn(u32, u32, *mut i32);
    get_vertex_attrib_pointerv: "glGetVertexAttribPointerv" => fn(u32, u32, *mut *mut c_void);
});

tabulka!(GlEs3, "Objekty vrcholových polí (VAO) – len kontext OpenGL ES 3." {
    gen_vertex_arrays: "glGenVertexArrays" => fn(i32, *mut u32);
    bind_vertex_array: "glBindVertexArray" => fn(u32);
    delete_vertex_arrays: "glDeleteVertexArrays" => fn(i32, *const u32);
});

/// Otvorená knižnica (zostane otvorená do konca behu skúšky).
struct Kniznica(Ukaz);

impl Kniznica {
    fn otvor(meno: &str) -> Option<Kniznica> {
        let c = CString::new(meno).ok()?;
        // SAFETY: platný reťazec ukončený nulou
        let r = unsafe { dlopen(c.as_ptr(), RTLD_NOW) };
        (!r.is_null()).then_some(Kniznica(r))
    }

    fn symbol(&self, meno: &str) -> *const c_void {
        let Ok(c) = CString::new(meno) else { return std::ptr::null() };
        // SAFETY: platná rukoväť z dlopen a reťazec ukončený nulou
        unsafe { dlsym(self.0, c.as_ptr()) as *const c_void }
    }
}

fn retazec(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: EGL a GL vracajú reťazce ukončené nulou, platné počas života displeja/kontextu
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

/// Rámec (FBO) s textúrou RGBA – cieľ kreslenia ako od aplikácie.
#[derive(Debug)]
pub struct Ram {
    pub fbo: u32,
    textura: u32,
    pub w: i32,
    pub h: i32,
}

/// Stav GL, ktorý aplikácia čaká po kreslení nezmenený.
#[derive(Debug, Clone, PartialEq)]
pub struct Stav {
    pub program: i32,
    pub aktivna_textura: i32,
    pub textury_jednotiek: [i32; 3],
    pub buffer_vrcholov: i32,
    pub ram: i32,
    pub viewport: [i32; 4],
    pub noznice: [i32; 4],
    pub farba_mazania: [f32; 4],
    pub zarovnanie_nahratia: i32,
    pub zapnute: [bool; 6],
    /// pre polia 0 a 1: zapnuté, veľkosť, krok, typ, normalizované, buffer, ukazovateľ
    pub polia: [[i64; 7]; 2],
    pub vao: Option<i32>,
}

/// Objekty „aplikácie“ nastavené pred kreslením (program, textúry, rámec, buffer, VAO).
#[derive(Debug)]
pub struct CudziStav {
    program: u32,
    textury: [u32; 3],
    ram: Ram,
    buffer: u32,
    vao: u32,
}

/// Kontext OpenGL ES (EGL, Mesa) aktuálny vo vlákne skúšky.
pub struct Mesa {
    egl: Egl,
    gl: GlSkusky,
    es3: Option<GlEs3>,
    _libegl: Kniznica,
    libgles: Option<Kniznica>,
    displej: Ukaz,
    kontext: Ukaz,
    povrch: Ukaz,
    pub popis: String,
}

impl std::fmt::Debug for Mesa {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mesa").field("popis", &self.popis).finish()
    }
}

impl Mesa {
    /// Vytvorí kontext OpenGL ES 2 bez okna: najprv platforma EGL_MESA_platform_surfaceless,
    /// inak predvolený displej s pbufferom.
    pub fn otvor() -> Result<Mesa, String> {
        let libegl = Kniznica::otvor("libEGL.so.1").ok_or("libEGL.so.1 sa nedá otvoriť (chýba Mesa EGL?)")?;
        let egl = Egl::nacitaj(&mut |m| libegl.symbol(m)).map_err(|e| format!("EGL: {e}"))?;
        let libgles = Kniznica::otvor("libGLESv2.so.2");
        // SAFETY: volania EGL 1.5 podľa normy; zoznamy atribútov sú ukončené EGL_NONE a žijú počas volania
        unsafe {
            let klientske = retazec((egl.query_string)(std::ptr::null_mut(), EGL_EXTENSIONS));
            let mut displej = std::ptr::null_mut();
            let mut platforma = "predvolený displej";
            if klientske.split(' ').any(|r| r == "EGL_MESA_platform_surfaceless") {
                let p15 = libegl.symbol("eglGetPlatformDisplay");
                let pext = (egl.get_proc_address)(c"eglGetPlatformDisplayEXT".as_ptr());
                if !p15.is_null() {
                    let f = std::mem::transmute::<
                        *const c_void,
                        unsafe extern "C" fn(u32, Ukaz, *const isize) -> Ukaz,
                    >(p15);
                    displej = f(EGL_PLATFORM_SURFACELESS_MESA, std::ptr::null_mut(), std::ptr::null());
                } else if !pext.is_null() {
                    let f = std::mem::transmute::<
                        *const c_void,
                        unsafe extern "C" fn(u32, Ukaz, *const i32) -> Ukaz,
                    >(pext);
                    displej = f(EGL_PLATFORM_SURFACELESS_MESA, std::ptr::null_mut(), std::ptr::null());
                }
                if !displej.is_null() {
                    platforma = "EGL_PLATFORM_SURFACELESS_MESA";
                }
            }
            if displej.is_null() {
                displej = (egl.get_display)(std::ptr::null_mut());
            }
            if displej.is_null() {
                return Err(format!("EGL: žiadny displej (chyba 0x{:X})", (egl.get_error)()));
            }
            let (mut hlavna, mut vedlajsia) = (0, 0);
            if (egl.initialize)(displej, &mut hlavna, &mut vedlajsia) == 0 {
                return Err(format!("eglInitialize zlyhal (chyba 0x{:X})", (egl.get_error)()));
            }
            if (egl.bind_api)(EGL_OPENGL_ES_API) == 0 {
                return Err(format!("eglBindAPI(OpenGL ES) zlyhal (chyba 0x{:X})", (egl.get_error)()));
            }
            // najprv nastavenie s pbufferom, inak bez povrchu (EGL_KHR_surfaceless_context)
            let mut nastavenie = std::ptr::null_mut();
            let mut s_pbufferom = false;
            for typ in [EGL_PBUFFER_BIT, EGL_DONT_CARE] {
                let atributy = [
                    EGL_SURFACE_TYPE,
                    typ,
                    EGL_RENDERABLE_TYPE,
                    EGL_OPENGL_ES2_BIT,
                    EGL_RED_SIZE,
                    8,
                    EGL_GREEN_SIZE,
                    8,
                    EGL_BLUE_SIZE,
                    8,
                    EGL_ALPHA_SIZE,
                    EGL_DONT_CARE,
                    EGL_NONE,
                ];
                let mut n = 0;
                if (egl.choose_config)(displej, atributy.as_ptr(), &mut nastavenie, 1, &mut n) != 0 && n > 0 {
                    s_pbufferom = typ == EGL_PBUFFER_BIT;
                    break;
                }
                nastavenie = std::ptr::null_mut();
            }
            if nastavenie.is_null() {
                (egl.terminate)(displej);
                return Err("EGL: žiadne nastavenie pre OpenGL ES 2".into());
            }
            let atributy_kontextu = [EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE];
            let kontext =
                (egl.create_context)(displej, nastavenie, std::ptr::null_mut(), atributy_kontextu.as_ptr());
            if kontext.is_null() {
                let e = (egl.get_error)();
                (egl.terminate)(displej);
                return Err(format!("eglCreateContext(ES 2) zlyhal (chyba 0x{e:X})"));
            }
            let mut povrch = std::ptr::null_mut();
            if s_pbufferom {
                let rozmer = [EGL_WIDTH, 16, EGL_HEIGHT, 16, EGL_NONE];
                povrch = (egl.create_pbuffer_surface)(displej, nastavenie, rozmer.as_ptr());
            }
            if (egl.make_current)(displej, povrch, povrch, kontext) == 0 {
                let e = (egl.get_error)();
                (egl.destroy_context)(displej, kontext);
                (egl.terminate)(displej);
                return Err(format!("eglMakeCurrent zlyhal (chyba 0x{e:X})"));
            }
            let popis = format!(
                "EGL {hlavna}.{vedlajsia} ({}, {}), {platforma}, {}",
                retazec((egl.query_string)(displej, EGL_VENDOR)),
                retazec((egl.query_string)(displej, EGL_VERSION)),
                if povrch.is_null() { "bez povrchu" } else { "pbuffer 16×16" }
            );
            let ziskaj_gl = |m: &str| -> *const c_void {
                let Ok(c) = CString::new(m) else { return std::ptr::null() };
                let p = (egl.get_proc_address)(c.as_ptr());
                if !p.is_null() {
                    return p;
                }
                libgles.as_ref().map_or(std::ptr::null(), |l| l.symbol(m))
            };
            let gl = match GlSkusky::nacitaj(&mut |m| ziskaj_gl(m)) {
                Ok(g) => g,
                Err(e) => {
                    (egl.make_current)(
                        displej,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    );
                    (egl.destroy_context)(displej, kontext);
                    (egl.terminate)(displej);
                    return Err(format!("OpenGL ES: {e}"));
                }
            };
            let verzia = retazec((gl.get_string)(GL_VERSION));
            let es3 = if verzia.starts_with("OpenGL ES 3") {
                GlEs3::nacitaj(&mut |m| ziskaj_gl(m)).ok()
            } else {
                None
            };
            Ok(Mesa { egl, gl, es3, _libegl: libegl, libgles, displej, kontext, povrch, popis })
        }
    }

    /// `get_proc_address` pre balík KRESLENIE – rovnaká cesta, ako keď funkcie dodá aplikácia.
    pub fn ziskaj(&self, meno: &str) -> *const c_void {
        let Ok(c) = CString::new(meno) else { return std::ptr::null() };
        // SAFETY: eglGetProcAddress s reťazcom ukončeným nulou
        let p = unsafe { (self.egl.get_proc_address)(c.as_ptr()) };
        if !p.is_null() {
            return p;
        }
        self.libgles.as_ref().map_or(std::ptr::null(), |l| l.symbol(meno))
    }

    pub fn retazec_gl(&self, co: u32) -> String {
        // SAFETY: glGetString v aktuálnom kontexte
        retazec(unsafe { (self.gl.get_string)(co) })
    }

    /// Prvá chyba GL (GL_NO_ERROR = 0) – a vyprázdni ostatné.
    pub fn chyba(&self) -> u32 {
        // SAFETY: glGetError v aktuálnom kontexte
        unsafe {
            let prva = (self.gl.get_error)();
            for _ in 0..16 {
                if (self.gl.get_error)() == GL_NO_ERROR {
                    break;
                }
            }
            prva
        }
    }

    pub fn max_textura(&self) -> i32 {
        let mut m = 0;
        // SAFETY: dotaz na stav v aktuálnom kontexte
        unsafe { (self.gl.get_integerv)(GL_MAX_TEXTURE_SIZE, &mut m) };
        m
    }

    /// Kontext je presne OpenGL ES 2.0 (ako vc4 na RPi 3 B+) – nie ES 3.x.
    pub fn prisne_es2(&self) -> bool {
        self.retazec_gl(GL_VERSION).starts_with("OpenGL ES 2.0")
    }

    /// Má kontext rozšírenie daného mena (zoznam GL_EXTENSIONS)?
    pub fn rozsirenie(&self, meno: &str) -> bool {
        self.retazec_gl(GL_EXTENSIONS).split(' ').any(|r| r == meno)
    }

    pub fn ma_vao(&self) -> bool {
        self.es3.is_some()
    }

    /// Rámec w×h s textúrou RGBA (ako rámec, ktorý dá aplikácia).
    pub fn novy_ram(&self, w: i32, h: i32) -> Result<Ram, String> {
        let g = &self.gl;
        // SAFETY: volania ES 2.0 v aktuálnom kontexte; väzby sa vrátia
        unsafe {
            let (mut stary_ram, mut stara_aktivna, mut stara_textura) = (0, 0, 0);
            (g.get_integerv)(GL_FRAMEBUFFER_BINDING, &mut stary_ram);
            (g.get_integerv)(GL_ACTIVE_TEXTURE, &mut stara_aktivna);
            (g.active_texture)(GL_TEXTURE0);
            (g.get_integerv)(GL_TEXTURE_BINDING_2D, &mut stara_textura);
            let (mut t, mut f) = (0, 0);
            (g.gen_textures)(1, &mut t);
            (g.bind_texture)(GL_TEXTURE_2D, t);
            (g.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
            (g.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
            let rgba = GL_RGBA as i32;
            (g.tex_image_2d)(GL_TEXTURE_2D, 0, rgba, w, h, 0, GL_RGBA, GL_UNSIGNED_BYTE, std::ptr::null());
            (g.gen_framebuffers)(1, &mut f);
            (g.bind_framebuffer)(GL_FRAMEBUFFER, f);
            (g.framebuffer_texture_2d)(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, t, 0);
            let stav = (g.check_framebuffer_status)(GL_FRAMEBUFFER);
            (g.bind_framebuffer)(GL_FRAMEBUFFER, stary_ram as u32);
            (g.bind_texture)(GL_TEXTURE_2D, stara_textura as u32);
            (g.active_texture)(stara_aktivna as u32);
            let ram = Ram { fbo: f, textura: t, w, h };
            if stav != GL_FRAMEBUFFER_COMPLETE {
                self.zmaz_ram(&ram);
                return Err(format!("rámec {w}×{h} nie je úplný (0x{stav:X})"));
            }
            Ok(ram)
        }
    }

    pub fn zmaz_ram(&self, r: &Ram) {
        // SAFETY: mazanie vlastných objektov v aktuálnom kontexte
        unsafe {
            (self.gl.delete_framebuffers)(1, &r.fbo);
            (self.gl.delete_textures)(1, &r.textura);
        }
    }

    /// Body rámca RGBA po riadkoch od spodného (glReadPixels – počiatok vľavo dole); väzba rámca sa vráti.
    pub fn citaj(&self, r: &Ram) -> Vec<u8> {
        let mut body = vec![0u8; (r.w * r.h * 4) as usize];
        let g = &self.gl;
        // SAFETY: cieľ má presne w·h·4 bajtov (RGBA, krok riadku 4w – zarovnanie 4 vždy sedí)
        unsafe {
            let (mut stary, mut zarovnanie) = (0, 4);
            (g.get_integerv)(GL_FRAMEBUFFER_BINDING, &mut stary);
            (g.get_integerv)(GL_PACK_ALIGNMENT, &mut zarovnanie);
            (g.pixel_storei)(GL_PACK_ALIGNMENT, 4);
            (g.bind_framebuffer)(GL_FRAMEBUFFER, r.fbo);
            (g.read_pixels)(0, 0, r.w, r.h, GL_RGBA, GL_UNSIGNED_BYTE, body.as_mut_ptr().cast());
            (g.bind_framebuffer)(GL_FRAMEBUFFER, stary as u32);
            (g.pixel_storei)(GL_PACK_ALIGNMENT, zarovnanie);
        }
        body
    }

    /// Nastaví stav ako „cudzia aplikácia“ pred volaním kreslenia: vlastný program, textúry v jednotkách 0–2
    /// (aktívna 2), iný rámec, viewport, nožnice a miešanie zapnuté, farba mazania, zarovnanie nahrávania 8,
    /// pole vrcholov 0 zapnuté z buffera, pole 1 nastavené (vypnuté); v ES 3 aj vlastný VAO.
    pub fn nastav_cudzi_stav(&self) -> Result<CudziStav, String> {
        let g = &self.gl;
        let ram = self.novy_ram(8, 8)?;
        // SAFETY: volania ES 2.0 v aktuálnom kontexte; reťazce a polia žijú počas volaní
        unsafe {
            let mut vao = 0;
            if let Some(e) = &self.es3 {
                (e.gen_vertex_arrays)(1, &mut vao);
                (e.bind_vertex_array)(vao);
            }
            let program = maly_program(g)?;
            (g.use_program)(program);
            let mut textury = [0u32; 3];
            (g.gen_textures)(3, textury.as_mut_ptr());
            for (j, &t) in textury.iter().enumerate() {
                (g.active_texture)(GL_TEXTURE0 + j as u32);
                (g.bind_texture)(GL_TEXTURE_2D, t);
                let rgba = GL_RGBA as i32;
                (g.tex_image_2d)(
                    GL_TEXTURE_2D,
                    0,
                    rgba,
                    1,
                    1,
                    0,
                    GL_RGBA,
                    GL_UNSIGNED_BYTE,
                    [9u8; 4].as_ptr().cast(),
                );
            }
            (g.active_texture)(GL_TEXTURE0 + 2);
            (g.bind_framebuffer)(GL_FRAMEBUFFER, ram.fbo);
            (g.viewport)(3, 5, 17, 19);
            (g.scissor)(1, 2, 3, 4);
            (g.enable)(GL_SCISSOR_TEST);
            (g.enable)(GL_BLEND);
            (g.clear_color)(0.25, 0.5, 0.75, 0.125);
            (g.pixel_storei)(GL_UNPACK_ALIGNMENT, 8);
            let mut buffer = 0;
            (g.gen_buffers)(1, &mut buffer);
            (g.bind_buffer)(GL_ARRAY_BUFFER, buffer);
            (g.buffer_data)(GL_ARRAY_BUFFER, 256, std::ptr::null(), GL_STATIC_DRAW);
            (g.vertex_attrib_pointer)(0, 3, GL_FLOAT, 0, 24, 12usize as *const c_void);
            (g.enable_vertex_attrib_array)(0);
            (g.vertex_attrib_pointer)(1, 4, GL_UNSIGNED_BYTE, 1, 8, 4usize as *const c_void);
            Ok(CudziStav { program, textury, ram, buffer, vao })
        }
    }

    pub fn zmaz_cudzi_stav(&self, c: CudziStav) {
        let g = &self.gl;
        // SAFETY: mazanie vlastných objektov skúšky v aktuálnom kontexte
        unsafe {
            (g.use_program)(0);
            (g.delete_program)(c.program);
            (g.delete_textures)(3, c.textury.as_ptr());
            (g.bind_framebuffer)(GL_FRAMEBUFFER, 0);
            (g.bind_buffer)(GL_ARRAY_BUFFER, 0);
            (g.delete_buffers)(1, &c.buffer);
            if let Some(e) = &self.es3 {
                (e.bind_vertex_array)(0);
                (e.delete_vertex_arrays)(1, &c.vao);
            }
        }
        self.zmaz_ram(&c.ram);
    }

    /// Snímka stavu GL, ktorý kreslenie nesmie zmeniť.
    pub fn stav(&self) -> Stav {
        let g = &self.gl;
        let int = |q: u32| -> i32 {
            let mut v = 0;
            // SAFETY: dotaz na stav s jednou hodnotou v aktuálnom kontexte
            unsafe { (g.get_integerv)(q, &mut v) };
            v
        };
        // SAFETY: dotazy na stav v aktuálnom kontexte; cieľové polia majú dĺžku podľa normy
        unsafe {
            let aktivna = int(GL_ACTIVE_TEXTURE);
            let mut textury_jednotiek = [0; 3];
            for (j, t) in textury_jednotiek.iter_mut().enumerate() {
                (g.active_texture)(GL_TEXTURE0 + j as u32);
                *t = int(GL_TEXTURE_BINDING_2D);
            }
            (g.active_texture)(aktivna as u32);
            let mut viewport = [0; 4];
            (g.get_integerv)(GL_VIEWPORT, viewport.as_mut_ptr());
            let mut noznice = [0; 4];
            (g.get_integerv)(GL_SCISSOR_BOX, noznice.as_mut_ptr());
            let mut farba_mazania = [0.0; 4];
            (g.get_floatv)(GL_COLOR_CLEAR_VALUE, farba_mazania.as_mut_ptr());
            let mut zapnute = [false; 6];
            for (z, t) in zapnute.iter_mut().zip([
                GL_BLEND,
                GL_SCISSOR_TEST,
                GL_DEPTH_TEST,
                GL_CULL_FACE,
                GL_STENCIL_TEST,
                GL_DITHER,
            ]) {
                *z = (g.is_enabled)(t) != 0;
            }
            let mut polia = [[0i64; 7]; 2];
            for (i, p) in polia.iter_mut().enumerate() {
                for (k, q) in [
                    GL_VERTEX_ATTRIB_ARRAY_ENABLED,
                    GL_VERTEX_ATTRIB_ARRAY_SIZE,
                    GL_VERTEX_ATTRIB_ARRAY_STRIDE,
                    GL_VERTEX_ATTRIB_ARRAY_TYPE,
                    GL_VERTEX_ATTRIB_ARRAY_NORMALIZED,
                    GL_VERTEX_ATTRIB_ARRAY_BUFFER_BINDING,
                ]
                .into_iter()
                .enumerate()
                {
                    let mut v = 0;
                    (g.get_vertex_attribiv)(i as u32, q, &mut v);
                    p[k] = i64::from(v);
                }
                let mut u = std::ptr::null_mut();
                (g.get_vertex_attrib_pointerv)(i as u32, GL_VERTEX_ATTRIB_ARRAY_POINTER, &mut u);
                p[6] = u as usize as i64;
            }
            Stav {
                program: int(GL_CURRENT_PROGRAM),
                aktivna_textura: aktivna,
                textury_jednotiek,
                buffer_vrcholov: int(GL_ARRAY_BUFFER_BINDING),
                ram: int(GL_FRAMEBUFFER_BINDING),
                viewport,
                noznice,
                farba_mazania,
                zarovnanie_nahratia: int(GL_UNPACK_ALIGNMENT),
                zapnute,
                polia,
                vao: self.es3.as_ref().map(|_| int(GL_VERTEX_ARRAY_BINDING)),
            }
        }
    }
}

/// Malý program „aplikácie“ (pozícia z poľa 0, biela farba).
///
/// # Safety
/// Volá sa s aktuálnym kontextom GL.
unsafe fn maly_program(g: &GlSkusky) -> Result<u32, String> {
    let preloz = |druh: u32, zdroj: &CStr| -> Result<u32, String> {
        // SAFETY: volania ES 2.0 v aktuálnom kontexte; zdroj žije počas glShaderSource
        unsafe {
            let s = (g.create_shader)(druh);
            let p = zdroj.as_ptr();
            (g.shader_source)(s, 1, &p, std::ptr::null());
            (g.compile_shader)(s);
            let mut ok = 0;
            (g.get_shaderiv)(s, GL_COMPILE_STATUS, &mut ok);
            if ok == 0 {
                return Err(format!("shader aplikácie sa nedá preložiť ({druh:#X})"));
            }
            Ok(s)
        }
    };
    let vs = preloz(GL_VERTEX_SHADER, c"attribute vec4 a;\nvoid main() { gl_Position = a; }\n")?;
    let fs =
        preloz(GL_FRAGMENT_SHADER, c"precision mediump float;\nvoid main() { gl_FragColor = vec4(1.0); }\n")?;
    // SAFETY: volania ES 2.0 v aktuálnom kontexte
    unsafe {
        let p = (g.create_program)();
        (g.attach_shader)(p, vs);
        (g.attach_shader)(p, fs);
        (g.bind_attrib_location)(p, 0, c"a".as_ptr());
        (g.link_program)(p);
        (g.delete_shader)(vs);
        (g.delete_shader)(fs);
        let mut ok = 0;
        (g.get_programiv)(p, GL_LINK_STATUS, &mut ok);
        if ok == 0 {
            return Err("program aplikácie sa nedá spojiť".into());
        }
        Ok(p)
    }
}

impl Drop for Mesa {
    fn drop(&mut self) {
        // SAFETY: uvoľnenie vlastného kontextu, povrchu a displeja
        unsafe {
            (self.egl.make_current)(
                self.displej,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if !self.povrch.is_null() {
                (self.egl.destroy_surface)(self.displej, self.povrch);
            }
            (self.egl.destroy_context)(self.displej, self.kontext);
            (self.egl.terminate)(self.displej);
        }
    }
}

//! Kreslenie snímky NV12 do rámca (FBO) aplikácie cez OpenGL ES 2.0 – funkcie GL sa získajú od aplikácie
//! (`get_proc_address` z vykresľovacieho rozhrania; knižnica sama nič nelinkuje). Jediné miesto balíka
//! s nebezpečným kódom (volania cez ukazovatele na funkcie GL).
//!
//! Cesta 1 (táto): rovina jasu ako textúra LUMINANCE, rovina farby ako LUMINANCE_ALPHA (Cb v L, Cr v A) –
//! nahratie kópiou (OpenGL ES 2.0 bez rozšírení; na vc4 – RPi 3 B+ – je ES 2.0 najvyššia verzia, zmerané 1. 12.:
//! „VC4 V3D 2.1 · OpenGL ES 2.0“). Cesta 2 (dmabuf → EGLImage bez kópie) príde po meraní na krabičkách.
//! Stav GL, ktorý kreslenie mení, sa po ňom vráti (program, textúry, buffer, viewport, rámec, testy).

#![allow(unsafe_code)]

use crate::farby::{FARBA_MIERKA, FARBA_POSUN, JAS_MIERKA, JAS_POSUN, Norma};
use std::ffi::{CString, c_char, c_void};

type GLenum = u32;
type GLuint = u32;
type GLint = i32;
type GLsizei = i32;
type GLfloat = f32;
type GLboolean = u8;

const GL_VERTEX_SHADER: GLenum = 0x8B31;
const GL_FRAGMENT_SHADER: GLenum = 0x8B30;
const GL_COMPILE_STATUS: GLenum = 0x8B81;
const GL_LINK_STATUS: GLenum = 0x8B82;
const GL_TEXTURE_2D: GLenum = 0x0DE1;
const GL_TEXTURE0: GLenum = 0x84C0;
const GL_TEXTURE_MIN_FILTER: GLenum = 0x2801;
const GL_TEXTURE_MAG_FILTER: GLenum = 0x2800;
const GL_TEXTURE_WRAP_S: GLenum = 0x2802;
const GL_TEXTURE_WRAP_T: GLenum = 0x2803;
const GL_LINEAR: GLint = 0x2601;
const GL_CLAMP_TO_EDGE: GLint = 0x812F;
const GL_LUMINANCE: GLenum = 0x1909;
const GL_LUMINANCE_ALPHA: GLenum = 0x190A;
const GL_UNSIGNED_BYTE: GLenum = 0x1401;
const GL_FLOAT: GLenum = 0x1406;
const GL_TRIANGLE_STRIP: GLenum = 0x0005;
const GL_FRAMEBUFFER: GLenum = 0x8D40;
const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
const GL_UNPACK_ALIGNMENT: GLenum = 0x0CF5;
const GL_ARRAY_BUFFER: GLenum = 0x8892;
const GL_CURRENT_PROGRAM: GLenum = 0x8B8D;
const GL_ACTIVE_TEXTURE: GLenum = 0x84E0;
const GL_TEXTURE_BINDING_2D: GLenum = 0x8069;
const GL_ARRAY_BUFFER_BINDING: GLenum = 0x8894;
const GL_VIEWPORT: GLenum = 0x0BA2;
const GL_FRAMEBUFFER_BINDING: GLenum = 0x8CA6;
const GL_BLEND: GLenum = 0x0BE2;
const GL_SCISSOR_TEST: GLenum = 0x0C11;
const GL_DEPTH_TEST: GLenum = 0x0B71;
const GL_CULL_FACE: GLenum = 0x0B44;
const GL_STENCIL_TEST: GLenum = 0x0B90;

/// Ukazovatele na funkcie OpenGL ES 2.0 (jadro ES 2.0, žiadne rozšírenie).
#[derive(Debug)]
pub struct Gl {
    create_shader: unsafe extern "C" fn(GLenum) -> GLuint,
    shader_source: unsafe extern "C" fn(GLuint, GLsizei, *const *const c_char, *const GLint),
    compile_shader: unsafe extern "C" fn(GLuint),
    get_shaderiv: unsafe extern "C" fn(GLuint, GLenum, *mut GLint),
    get_shader_info_log: unsafe extern "C" fn(GLuint, GLsizei, *mut GLsizei, *mut c_char),
    delete_shader: unsafe extern "C" fn(GLuint),
    create_program: unsafe extern "C" fn() -> GLuint,
    attach_shader: unsafe extern "C" fn(GLuint, GLuint),
    bind_attrib_location: unsafe extern "C" fn(GLuint, GLuint, *const c_char),
    link_program: unsafe extern "C" fn(GLuint),
    get_programiv: unsafe extern "C" fn(GLuint, GLenum, *mut GLint),
    delete_program: unsafe extern "C" fn(GLuint),
    use_program: unsafe extern "C" fn(GLuint),
    get_uniform_location: unsafe extern "C" fn(GLuint, *const c_char) -> GLint,
    uniform1i: unsafe extern "C" fn(GLint, GLint),
    uniform3f: unsafe extern "C" fn(GLint, GLfloat, GLfloat, GLfloat),
    uniform4f: unsafe extern "C" fn(GLint, GLfloat, GLfloat, GLfloat, GLfloat),
    gen_textures: unsafe extern "C" fn(GLsizei, *mut GLuint),
    delete_textures: unsafe extern "C" fn(GLsizei, *const GLuint),
    bind_texture: unsafe extern "C" fn(GLenum, GLuint),
    active_texture: unsafe extern "C" fn(GLenum),
    tex_parameteri: unsafe extern "C" fn(GLenum, GLenum, GLint),
    tex_image_2d:
        unsafe extern "C" fn(GLenum, GLint, GLint, GLsizei, GLsizei, GLint, GLenum, GLenum, *const c_void),
    pixel_storei: unsafe extern "C" fn(GLenum, GLint),
    vertex_attrib_pointer: unsafe extern "C" fn(GLuint, GLint, GLenum, GLboolean, GLsizei, *const c_void),
    enable_vertex_attrib_array: unsafe extern "C" fn(GLuint),
    disable_vertex_attrib_array: unsafe extern "C" fn(GLuint),
    draw_arrays: unsafe extern "C" fn(GLenum, GLint, GLsizei),
    viewport: unsafe extern "C" fn(GLint, GLint, GLsizei, GLsizei),
    bind_framebuffer: unsafe extern "C" fn(GLenum, GLuint),
    bind_buffer: unsafe extern "C" fn(GLenum, GLuint),
    clear_color: unsafe extern "C" fn(GLfloat, GLfloat, GLfloat, GLfloat),
    clear: unsafe extern "C" fn(u32),
    get_integerv: unsafe extern "C" fn(GLenum, *mut GLint),
    is_enabled: unsafe extern "C" fn(GLenum) -> GLboolean,
    enable: unsafe extern "C" fn(GLenum),
    disable: unsafe extern "C" fn(GLenum),
}

macro_rules! funkcia {
    ($ziskaj:expr, $meno:literal) => {{
        let p = $ziskaj($meno);
        if p.is_null() {
            return Err(format!("OpenGL ES: chýba funkcia {}", $meno));
        }
        // SAFETY: ukazovateľ vrátila aplikácia pre funkciu daného mena; typ zodpovedá prototypu z normy
        // OpenGL ES 2.0 (Khronos, „OpenGL ES Common Profile Specification Version 2.0.25“).
        unsafe { na_funkciu(p) }
    }};
}

/// Ukazovateľ od `get_proc_address` → typ funkcie (rovnaká veľkosť ako ukazovateľ – overené).
unsafe fn na_funkciu<F: Copy>(p: *const c_void) -> F {
    assert_eq!(std::mem::size_of::<F>(), std::mem::size_of::<*const c_void>());
    // SAFETY: volajúci zaručuje, že `p` je funkcia s prototypom `F`
    unsafe { std::mem::transmute_copy::<*const c_void, F>(&p) }
}

impl Gl {
    /// Načíta funkcie cez `ziskaj(meno)` (napr. `get_proc_address` od aplikácie). Chýbajúca funkcia = chyba.
    pub fn nacitaj(ziskaj: &mut dyn FnMut(&str) -> *const c_void) -> Result<Gl, String> {
        Ok(Gl {
            create_shader: funkcia!(ziskaj, "glCreateShader"),
            shader_source: funkcia!(ziskaj, "glShaderSource"),
            compile_shader: funkcia!(ziskaj, "glCompileShader"),
            get_shaderiv: funkcia!(ziskaj, "glGetShaderiv"),
            get_shader_info_log: funkcia!(ziskaj, "glGetShaderInfoLog"),
            delete_shader: funkcia!(ziskaj, "glDeleteShader"),
            create_program: funkcia!(ziskaj, "glCreateProgram"),
            attach_shader: funkcia!(ziskaj, "glAttachShader"),
            bind_attrib_location: funkcia!(ziskaj, "glBindAttribLocation"),
            link_program: funkcia!(ziskaj, "glLinkProgram"),
            get_programiv: funkcia!(ziskaj, "glGetProgramiv"),
            delete_program: funkcia!(ziskaj, "glDeleteProgram"),
            use_program: funkcia!(ziskaj, "glUseProgram"),
            get_uniform_location: funkcia!(ziskaj, "glGetUniformLocation"),
            uniform1i: funkcia!(ziskaj, "glUniform1i"),
            uniform3f: funkcia!(ziskaj, "glUniform3f"),
            uniform4f: funkcia!(ziskaj, "glUniform4f"),
            gen_textures: funkcia!(ziskaj, "glGenTextures"),
            delete_textures: funkcia!(ziskaj, "glDeleteTextures"),
            bind_texture: funkcia!(ziskaj, "glBindTexture"),
            active_texture: funkcia!(ziskaj, "glActiveTexture"),
            tex_parameteri: funkcia!(ziskaj, "glTexParameteri"),
            tex_image_2d: funkcia!(ziskaj, "glTexImage2D"),
            pixel_storei: funkcia!(ziskaj, "glPixelStorei"),
            vertex_attrib_pointer: funkcia!(ziskaj, "glVertexAttribPointer"),
            enable_vertex_attrib_array: funkcia!(ziskaj, "glEnableVertexAttribArray"),
            disable_vertex_attrib_array: funkcia!(ziskaj, "glDisableVertexAttribArray"),
            draw_arrays: funkcia!(ziskaj, "glDrawArrays"),
            viewport: funkcia!(ziskaj, "glViewport"),
            bind_framebuffer: funkcia!(ziskaj, "glBindFramebuffer"),
            bind_buffer: funkcia!(ziskaj, "glBindBuffer"),
            clear_color: funkcia!(ziskaj, "glClearColor"),
            clear: funkcia!(ziskaj, "glClear"),
            get_integerv: funkcia!(ziskaj, "glGetIntegerv"),
            is_enabled: funkcia!(ziskaj, "glIsEnabled"),
            enable: funkcia!(ziskaj, "glEnable"),
            disable: funkcia!(ziskaj, "glDisable"),
        })
    }
}

const VRCHOLY: &str = "attribute vec2 poloha;\nattribute vec2 suradnica;\nvarying vec2 v;\n\
void main() { gl_Position = vec4(poloha, 0.0, 1.0); v = suradnica; }\n";

const BODY: &str = "precision mediump float;\nvarying vec2 v;\nuniform sampler2D jas;\nuniform sampler2D farba;\n\
uniform vec3 kr;\nuniform vec3 kg;\nuniform vec3 kb;\nuniform vec4 vyber_cb;\nuniform vec4 vyber_cr;\n\
uniform vec4 posun_mierka;\n\
void main() {\n\
  vec4 c = texture2D(farba, v);\n\
  vec3 yuv = vec3((texture2D(jas, v).r - posun_mierka.x) * posun_mierka.y,\n\
                  (dot(c, vyber_cb) - posun_mierka.z) * posun_mierka.w,\n\
                  (dot(c, vyber_cr) - posun_mierka.z) * posun_mierka.w);\n\
  gl_FragColor = vec4(clamp(vec3(dot(kr, yuv), dot(kg, yuv), dot(kb, yuv)), 0.0, 1.0), 1.0);\n\
}\n";

/// Snímka NV12 v pamäti (rovina jasu a rovina farby Cb/Cr po dvojiciach, krok = bajty na riadok).
#[derive(Debug, Clone, Copy)]
pub struct SnimkaNv12<'a> {
    pub sirka: u32,
    pub vyska: u32,
    pub jas: &'a [u8],
    pub krok_jas: usize,
    pub farba: &'a [u8],
    pub krok_farba: usize,
    pub norma: Norma,
}

/// Kresliaci program a dve textúry (jas, farba).
#[derive(Debug)]
pub struct Kreslic {
    gl: Gl,
    program: GLuint,
    textury: [GLuint; 2],
    u: [GLint; 8],
    velkost: (u32, u32),
    norma: Norma,
    /// pomocná pamäť na zhustenie riadkov, keď krok ≠ šírka (ES 2.0 nemá GL_UNPACK_ROW_LENGTH)
    husto: Vec<u8>,
}

impl Kreslic {
    /// Preloží shadery a pripraví textúry v aktuálnom kontexte GL aplikácie.
    pub fn novy(gl: Gl) -> Result<Kreslic, String> {
        // SAFETY: volania podľa normy ES 2.0 v aktuálnom kontexte; ukazovatele na reťazce žijú počas volania.
        unsafe {
            let vs = shader(&gl, GL_VERTEX_SHADER, VRCHOLY)?;
            let fs = match shader(&gl, GL_FRAGMENT_SHADER, BODY) {
                Ok(f) => f,
                Err(e) => {
                    (gl.delete_shader)(vs);
                    return Err(e);
                }
            };
            let p = (gl.create_program)();
            (gl.attach_shader)(p, vs);
            (gl.attach_shader)(p, fs);
            (gl.bind_attrib_location)(p, 0, c"poloha".as_ptr());
            (gl.bind_attrib_location)(p, 1, c"suradnica".as_ptr());
            (gl.link_program)(p);
            (gl.delete_shader)(vs);
            (gl.delete_shader)(fs);
            let mut ok = 0;
            (gl.get_programiv)(p, GL_LINK_STATUS, &mut ok);
            if ok == 0 {
                (gl.delete_program)(p);
                return Err("OpenGL ES: program kreslenia sa nedá spojiť".into());
            }
            let mut u = [0; 8];
            for (i, meno) in
                ["jas", "farba", "kr", "kg", "kb", "vyber_cb", "vyber_cr", "posun_mierka"].iter().enumerate()
            {
                let c = CString::new(*meno).map_err(|e| e.to_string())?;
                u[i] = (gl.get_uniform_location)(p, c.as_ptr());
            }
            let mut t = [0u32; 2];
            (gl.gen_textures)(2, t.as_mut_ptr());
            let mut k = Kreslic {
                gl,
                program: p,
                textury: t,
                u,
                velkost: (0, 0),
                norma: Norma::Bt709,
                husto: Vec::new(),
            };
            k.pouzi_textury(|gl, t| {
                for &tx in t {
                    (gl.bind_texture)(GL_TEXTURE_2D, tx);
                    (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
                    (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
                    (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
                    (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
                }
            });
            Ok(k)
        }
    }

    /// Spustí `f` s uloženou a potom vrátenou väzbou textúry a aktívnou jednotkou.
    unsafe fn pouzi_textury(&mut self, f: impl FnOnce(&Gl, &[GLuint; 2])) {
        let gl = &self.gl;
        let (mut aktivna, mut viazana) = (0, 0);
        // SAFETY: dotazy na stav podľa normy ES 2.0 v aktuálnom kontexte
        unsafe {
            (gl.get_integerv)(GL_ACTIVE_TEXTURE, &mut aktivna);
            (gl.active_texture)(GL_TEXTURE0);
            (gl.get_integerv)(GL_TEXTURE_BINDING_2D, &mut viazana);
            f(gl, &self.textury);
            (gl.bind_texture)(GL_TEXTURE_2D, viazana as GLuint);
            (gl.active_texture)(aktivna as GLenum);
        }
    }

    /// Nahrá snímku do textúr (kópiou). Rovina farby má (šírka/2)×(výška/2) dvojíc Cb, Cr.
    pub fn nahraj(&mut self, s: &SnimkaNv12) -> Result<(), String> {
        let (w, h) = (s.sirka as usize, s.vyska as usize);
        let (wc, hc) = (w.div_ceil(2), h.div_ceil(2));
        if s.krok_jas < w || s.jas.len() < s.krok_jas * (h - 1) + w {
            return Err("snímka NV12: rovina jasu je kratšia ako rozmery".into());
        }
        if s.krok_farba < 2 * wc || s.farba.len() < s.krok_farba * (hc - 1) + 2 * wc {
            return Err("snímka NV12: rovina farby je kratšia ako rozmery".into());
        }
        self.norma = s.norma;
        let mut husto = std::mem::take(&mut self.husto);
        let zhusti = |zdroj: &'_ [u8],
                      krok: usize,
                      sirka_b: usize,
                      riadkov: usize,
                      ciel: &mut Vec<u8>|
         -> *const c_void {
            if krok == sirka_b {
                return zdroj.as_ptr().cast();
            }
            ciel.clear();
            for r in 0..riadkov {
                ciel.extend_from_slice(&zdroj[r * krok..r * krok + sirka_b]);
            }
            ciel.as_ptr().cast()
        };
        // SAFETY: ukazovatele na dáta s overenou dĺžkou žijú počas glTexImage2D (kópia do GL)
        unsafe {
            let mut zarovnanie = 4;
            (self.gl.get_integerv)(GL_UNPACK_ALIGNMENT, &mut zarovnanie);
            (self.gl.pixel_storei)(GL_UNPACK_ALIGNMENT, 1);
            let pj = zhusti(s.jas, s.krok_jas, w, h, &mut husto);
            let tj = self.textury[0];
            let gl = &self.gl;
            let (mut aktivna, mut viazana) = (0, 0);
            (gl.get_integerv)(GL_ACTIVE_TEXTURE, &mut aktivna);
            (gl.active_texture)(GL_TEXTURE0);
            (gl.get_integerv)(GL_TEXTURE_BINDING_2D, &mut viazana);
            (gl.bind_texture)(GL_TEXTURE_2D, tj);
            let lum = GL_LUMINANCE as GLint;
            (gl.tex_image_2d)(
                GL_TEXTURE_2D,
                0,
                lum,
                w as GLsizei,
                h as GLsizei,
                0,
                GL_LUMINANCE,
                GL_UNSIGNED_BYTE,
                pj,
            );
            let pf = zhusti(s.farba, s.krok_farba, 2 * wc, hc, &mut husto);
            (gl.bind_texture)(GL_TEXTURE_2D, self.textury[1]);
            let la = GL_LUMINANCE_ALPHA as GLint;
            (gl.tex_image_2d)(
                GL_TEXTURE_2D,
                0,
                la,
                wc as GLsizei,
                hc as GLsizei,
                0,
                GL_LUMINANCE_ALPHA,
                GL_UNSIGNED_BYTE,
                pf,
            );
            (gl.bind_texture)(GL_TEXTURE_2D, viazana as GLuint);
            (gl.active_texture)(aktivna as GLenum);
            (gl.pixel_storei)(GL_UNPACK_ALIGNMENT, zarovnanie);
        }
        self.husto = husto;
        self.velkost = (s.sirka, s.vyska);
        Ok(())
    }

    /// Nakreslí poslednú nahratú snímku do rámca `fbo` (w×h) so zachovaním pomeru strán (čierne okraje);
    /// `prevratit_y` – rámec má počiatok hore (ako pri vykresľovacom rozhraní s FLIP_Y). Stav GL sa vráti.
    pub fn kresli(&mut self, fbo: u32, w: i32, h: i32, prevratit_y: bool) {
        if w <= 0 || h <= 0 {
            return;
        }
        let gl = &self.gl;
        let poloha = obdlznik(self.velkost, (w, h));
        let (y0, y1) = if prevratit_y { (0.0f32, 1.0f32) } else { (1.0, 0.0) };
        let suradnice: [f32; 8] = [0.0, y0, 1.0, y0, 0.0, y1, 1.0, y1];
        let m = self.norma.riadky();
        // SAFETY: volania ES 2.0 v aktuálnom kontexte; polia vrcholov žijú do glDrawArrays (klientske polia)
        unsafe {
            let mut st = [0i32; 6];
            for (i, q) in
                [GL_CURRENT_PROGRAM, GL_ACTIVE_TEXTURE, GL_ARRAY_BUFFER_BINDING, GL_FRAMEBUFFER_BINDING]
                    .iter()
                    .enumerate()
            {
                (gl.get_integerv)(*q, &mut st[i]);
            }
            let mut vp = [0i32; 4];
            (gl.get_integerv)(GL_VIEWPORT, vp.as_mut_ptr());
            let testy = [GL_BLEND, GL_SCISSOR_TEST, GL_DEPTH_TEST, GL_CULL_FACE, GL_STENCIL_TEST];
            let zapnute: Vec<bool> = testy.iter().map(|&t| (gl.is_enabled)(t) != 0).collect();
            for &t in &testy {
                (gl.disable)(t);
            }
            let mut viazane = [0i32; 2];
            for (j, v) in viazane.iter_mut().enumerate() {
                (gl.active_texture)(GL_TEXTURE0 + j as u32);
                (gl.get_integerv)(GL_TEXTURE_BINDING_2D, v);
            }

            (gl.bind_framebuffer)(GL_FRAMEBUFFER, fbo);
            (gl.viewport)(0, 0, w, h);
            (gl.clear_color)(0.0, 0.0, 0.0, 1.0);
            (gl.clear)(GL_COLOR_BUFFER_BIT);
            if self.velkost.0 > 0 {
                (gl.use_program)(self.program);
                for j in 0..2 {
                    (gl.active_texture)(GL_TEXTURE0 + j as u32);
                    (gl.bind_texture)(GL_TEXTURE_2D, self.textury[j]);
                    (gl.uniform1i)(self.u[j], j as GLint);
                }
                for (i, r) in m.iter().enumerate() {
                    (gl.uniform3f)(self.u[2 + i], r[0], r[1], r[2]);
                }
                // LUMINANCE_ALPHA: Cb v .r (L), Cr v .a
                (gl.uniform4f)(self.u[5], 1.0, 0.0, 0.0, 0.0);
                (gl.uniform4f)(self.u[6], 0.0, 0.0, 0.0, 1.0);
                (gl.uniform4f)(self.u[7], JAS_POSUN, JAS_MIERKA, FARBA_POSUN, FARBA_MIERKA);
                (gl.bind_buffer)(GL_ARRAY_BUFFER, 0);
                (gl.vertex_attrib_pointer)(0, 2, GL_FLOAT, 0, 0, poloha.as_ptr().cast());
                (gl.vertex_attrib_pointer)(1, 2, GL_FLOAT, 0, 0, suradnice.as_ptr().cast());
                (gl.enable_vertex_attrib_array)(0);
                (gl.enable_vertex_attrib_array)(1);
                (gl.draw_arrays)(GL_TRIANGLE_STRIP, 0, 4);
                (gl.disable_vertex_attrib_array)(0);
                (gl.disable_vertex_attrib_array)(1);
            }

            // vrátiť stav aplikácie
            for (j, v) in viazane.iter().enumerate() {
                (gl.active_texture)(GL_TEXTURE0 + j as u32);
                (gl.bind_texture)(GL_TEXTURE_2D, *v as GLuint);
            }
            (gl.active_texture)(st[1] as GLenum);
            (gl.use_program)(st[0] as GLuint);
            (gl.bind_buffer)(GL_ARRAY_BUFFER, st[2] as GLuint);
            (gl.bind_framebuffer)(GL_FRAMEBUFFER, st[3] as GLuint);
            (gl.viewport)(vp[0], vp[1], vp[2], vp[3]);
            for (&t, &z) in testy.iter().zip(&zapnute) {
                if z {
                    (gl.enable)(t);
                }
            }
        }
    }
}

impl Drop for Kreslic {
    fn drop(&mut self) {
        // SAFETY: mazanie vlastných objektov v kontexte, v ktorom vznikli (volajúci ruší pri aktuálnom kontexte)
        unsafe {
            (self.gl.delete_textures)(2, self.textury.as_ptr());
            (self.gl.delete_program)(self.program);
        }
    }
}

/// Preloží shader; pri chybe vráti záznam prekladača.
unsafe fn shader(gl: &Gl, druh: GLenum, zdroj: &str) -> Result<GLuint, String> {
    let c = CString::new(zdroj).map_err(|e| e.to_string())?;
    // SAFETY: volania ES 2.0 v aktuálnom kontexte; `c` žije počas glShaderSource
    unsafe {
        let s = (gl.create_shader)(druh);
        let p = c.as_ptr();
        (gl.shader_source)(s, 1, &p, std::ptr::null());
        (gl.compile_shader)(s);
        let mut ok = 0;
        (gl.get_shaderiv)(s, GL_COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let mut buf = vec![0u8; 1024];
            let mut n = 0;
            (gl.get_shader_info_log)(s, buf.len() as GLsizei, &mut n, buf.as_mut_ptr().cast());
            (gl.delete_shader)(s);
            buf.truncate(n.max(0) as usize);
            return Err(format!("OpenGL ES: shader sa nedá preložiť: {}", String::from_utf8_lossy(&buf)));
        }
        Ok(s)
    }
}

/// Vrcholy obdĺžnika videa (−1…1) so zachovaným pomerom strán v rámci w×h (štvorec bodov).
pub fn obdlznik(video: (u32, u32), ram: (i32, i32)) -> [f32; 8] {
    let (vw, vh) = (video.0.max(1) as f32, video.1.max(1) as f32);
    let (rw, rh) = (ram.0.max(1) as f32, ram.1.max(1) as f32);
    let (mut sx, mut sy) = (1.0, 1.0);
    if vw / vh > rw / rh {
        sy = (rw / rh) / (vw / vh);
    } else {
        sx = (vw / vh) / (rw / rh);
    }
    [-sx, -sy, sx, -sy, -sx, sy, sx, sy]
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn pomer_stran() {
        // 16:9 v 16:9 – celý rámec
        assert_eq!(obdlznik((1920, 1080), (1280, 720)), [-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0]);
        // 4:3 v 16:9 – okraje vľavo a vpravo
        let o = obdlznik((640, 480), (1920, 1080));
        assert!((o[0] + 0.75).abs() < 1e-6 && (o[1] + 1.0).abs() < 1e-6, "{o:?}");
        // 2,39:1 v 16:9 – okraje hore a dole
        let o = obdlznik((1920, 804), (1920, 1080));
        assert!((o[0] + 1.0).abs() < 1e-6 && (o[1] + 0.7444).abs() < 1e-3, "{o:?}");
    }

    #[test]
    fn chybajuca_funkcia_gl() {
        let e = Gl::nacitaj(&mut |_| std::ptr::null()).unwrap_err();
        assert!(e.contains("glCreateShader"), "{e}");
    }
}

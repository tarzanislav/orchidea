//! Kreslenie snímky NV12 do rámca (FBO) aplikácie cez OpenGL ES 2.0 – funkcie GL sa získajú od aplikácie
//! (`get_proc_address` z vykresľovacieho rozhrania; knižnica sama nič nelinkuje). Jediné miesto balíka
//! s nebezpečným kódom (volania cez ukazovatele na funkcie GL).
//!
//! Cesta 1 (táto): rovina jasu ako textúra LUMINANCE, rovina farby ako LUMINANCE_ALPHA (Cb v L, Cr v A) –
//! nahratie kópiou (OpenGL ES 2.0 bez rozšírení; na vc4 – RPi 3 B+ – je ES 2.0 najvyššia verzia, zmerané 1. 12.:
//! „VC4 V3D 2.1 · OpenGL ES 2.0“). Cesta 2 (dmabuf → EGLImage bez kópie) príde po meraní na krabičkách.
//! Stav GL, ktorý kreslenie mení, sa po ňom vráti (program, textúry, buffer, viewport, rámec, testy, farba
//! mazania, polia vrcholov 0 a 1). Vrcholy idú z vlastného buffera (nie z pamäte klienta) – v kontexte ES 3
//! (Panfrost dá ES 3.1) s viazaným VAO aplikácie by pole z pamäte klienta bolo GL_INVALID_OPERATION.
//! Overenie v skutočnom OpenGL ES (Mesa llvmpipe, prísne ES 2.0 aj ES 3.2): `tests/mesa`.
//!
//! **Prekryv** (titulky prehrávača LÝRA): obraz RGBA s predvynásobenou priehľadnosťou sa nahrá do vlastnej
//! textúry len pri zmene ([`Kreslic::nahraj_prekryv`]) a po snímke sa prikryje do obdĺžnika rámca so zmiešaním
//! `ONE, ONE_MINUS_SRC_ALPHA` ([`Kreslic::kresli_prekryv`]); stav zmiešavania aplikácie sa vráti.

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
const GL_NEAREST: GLint = 0x2600;
const GL_RGBA: GLenum = 0x1908;
const GL_ONE: GLenum = 1;
const GL_ONE_MINUS_SRC_ALPHA: GLenum = 0x0303;
const GL_BLEND_DST_RGB: GLenum = 0x80C8;
const GL_BLEND_SRC_RGB: GLenum = 0x80C9;
const GL_BLEND_DST_ALPHA: GLenum = 0x80CA;
const GL_BLEND_SRC_ALPHA: GLenum = 0x80CB;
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
const GL_COLOR_CLEAR_VALUE: GLenum = 0x0C22;
const GL_STREAM_DRAW: GLenum = 0x88E0;
const GL_VERTEX_ATTRIB_ARRAY_ENABLED: GLenum = 0x8622;
const GL_VERTEX_ATTRIB_ARRAY_SIZE: GLenum = 0x8623;
const GL_VERTEX_ATTRIB_ARRAY_STRIDE: GLenum = 0x8624;
const GL_VERTEX_ATTRIB_ARRAY_TYPE: GLenum = 0x8625;
const GL_VERTEX_ATTRIB_ARRAY_NORMALIZED: GLenum = 0x886A;
const GL_VERTEX_ATTRIB_ARRAY_BUFFER_BINDING: GLenum = 0x889F;
const GL_VERTEX_ATTRIB_ARRAY_POINTER: GLenum = 0x8645;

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
    get_floatv: unsafe extern "C" fn(GLenum, *mut GLfloat),
    is_enabled: unsafe extern "C" fn(GLenum) -> GLboolean,
    enable: unsafe extern "C" fn(GLenum),
    disable: unsafe extern "C" fn(GLenum),
    gen_buffers: unsafe extern "C" fn(GLsizei, *mut GLuint),
    delete_buffers: unsafe extern "C" fn(GLsizei, *const GLuint),
    buffer_data: unsafe extern "C" fn(GLenum, isize, *const c_void, GLenum),
    get_vertex_attribiv: unsafe extern "C" fn(GLuint, GLenum, *mut GLint),
    get_vertex_attrib_pointerv: unsafe extern "C" fn(GLuint, GLenum, *mut *mut c_void),
    blend_func_separate: unsafe extern "C" fn(GLenum, GLenum, GLenum, GLenum),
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
            get_floatv: funkcia!(ziskaj, "glGetFloatv"),
            is_enabled: funkcia!(ziskaj, "glIsEnabled"),
            enable: funkcia!(ziskaj, "glEnable"),
            disable: funkcia!(ziskaj, "glDisable"),
            gen_buffers: funkcia!(ziskaj, "glGenBuffers"),
            delete_buffers: funkcia!(ziskaj, "glDeleteBuffers"),
            buffer_data: funkcia!(ziskaj, "glBufferData"),
            get_vertex_attribiv: funkcia!(ziskaj, "glGetVertexAttribiv"),
            get_vertex_attrib_pointerv: funkcia!(ziskaj, "glGetVertexAttribPointerv"),
            blend_func_separate: funkcia!(ziskaj, "glBlendFuncSeparate"),
        })
    }
}

const VRCHOLY: &str = "attribute vec2 poloha;\nattribute vec2 suradnica;\nvarying vec2 v;\n\
void main() { gl_Position = vec4(poloha, 0.0, 1.0); v = suradnica; }\n";

// Súradnica textúry v presnosti highp, keď ju ovládač vo fragment shaderi má (GLSL ES 1.00, odd. 4.5.4):
// pri mediump môže byť 16-bitová (Mali – hypotéza, nezmerané) a 2^-11 je pri šírke 1920 menej ako jeden bod.
const BODY: &str = "#ifdef GL_FRAGMENT_PRECISION_HIGH\nprecision highp float;\n#else\nprecision mediump float;\n#endif\n\
varying vec2 v;\nuniform sampler2D jas;\nuniform sampler2D farba;\n\
uniform vec3 kr;\nuniform vec3 kg;\nuniform vec3 kb;\nuniform vec4 vyber_cb;\nuniform vec4 vyber_cr;\n\
uniform vec4 posun_mierka;\n\
void main() {\n\
  vec4 c = texture2D(farba, v);\n\
  vec3 yuv = vec3((texture2D(jas, v).r - posun_mierka.x) * posun_mierka.y,\n\
                  (dot(c, vyber_cb) - posun_mierka.z) * posun_mierka.w,\n\
                  (dot(c, vyber_cr) - posun_mierka.z) * posun_mierka.w);\n\
  gl_FragColor = vec4(clamp(vec3(dot(kr, yuv), dot(kg, yuv), dot(kb, yuv)), 0.0, 1.0), 1.0);\n\
}\n";

// Prekryv: textúra RGBA s predvynásobenou priehľadnosťou bez zmeny.
const PREKRYV: &str = "precision mediump float;\nvarying vec2 v;\nuniform sampler2D obraz;\n\
void main() { gl_FragColor = texture2D(obraz, v); }\n";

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

/// Kresliaci program, dve textúry (jas, farba) a buffer vrcholov.
#[derive(Debug)]
pub struct Kreslic {
    gl: Gl,
    program: GLuint,
    textury: [GLuint; 2],
    buffer: GLuint,
    u: [GLint; 8],
    velkost: (u32, u32),
    norma: Norma,
    /// pomocná pamäť na zhustenie riadkov, keď krok ≠ šírka (ES 2.0 nemá GL_UNPACK_ROW_LENGTH)
    husto: Vec<u8>,
    /// program a textúra prekryvu (titulky), rozmer nahratého prekryvu
    program_prekryvu: GLuint,
    textura_prekryvu: GLuint,
    u_prekryv: GLint,
    velkost_prekryvu: (u32, u32),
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
            let pp = match program(&gl, PREKRYV) {
                Ok(pp) => pp,
                Err(e) => {
                    (gl.delete_program)(p);
                    return Err(e);
                }
            };
            let u_prekryv = (gl.get_uniform_location)(pp, c"obraz".as_ptr());
            let mut t = [0u32; 3];
            (gl.gen_textures)(3, t.as_mut_ptr());
            let mut b = 0;
            (gl.gen_buffers)(1, &mut b);
            let mut k = Kreslic {
                gl,
                program: p,
                textury: [t[0], t[1]],
                buffer: b,
                u,
                velkost: (0, 0),
                norma: Norma::Bt709,
                husto: Vec::new(),
                program_prekryvu: pp,
                textura_prekryvu: t[2],
                u_prekryv,
                velkost_prekryvu: (0, 0),
            };
            let tp = t[2];
            k.pouzi_textury(|gl, _| {
                (gl.bind_texture)(GL_TEXTURE_2D, tp);
                (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
                (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
                (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
                (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            });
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
        if w == 0 || h == 0 {
            return Err(format!("snímka NV12: nulový rozmer {w}×{h}"));
        }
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

    /// Nakreslí poslednú nahratú snímku do rámca `fbo` (w×h) so zachovaním pomeru strán (čierne okraje).
    ///
    /// `prevratit_y` má význam MPV_RENDER_PARAM_FLIP_Y vykresľovacieho rozhrania: vypnuté – horný riadok
    /// snímky je riadok 0 rámca (počiatok hore, napr. rámec, ktorý aplikácia ďalej použije ako textúru);
    /// zapnuté – obraz je vzpriamený v rámci s počiatkom vľavo dole (predvolený rámec okna, FBO 0).
    /// Stav GL aplikácie sa po kreslení vráti.
    pub fn kresli(&mut self, fbo: u32, w: i32, h: i32, prevratit_y: bool) {
        if w <= 0 || h <= 0 {
            return;
        }
        let gl = &self.gl;
        let p = obdlznik(self.velkost, (w, h));
        // vrcholy (−1…1): vľavo dole, vpravo dole, vľavo hore, vpravo hore; súradnica textúry t = 0 je horný
        // riadok snímky – bez otočenia patrí k spodným vrcholom (riadok 0 rámca), s otočením k horným
        let (t_dole, t_hore) = if prevratit_y { (1.0f32, 0.0f32) } else { (0.0, 1.0) };
        let vrcholy: [f32; 16] = [
            p[0], p[1], p[2], p[3], p[4], p[5], p[6], p[7], //
            0.0, t_dole, 1.0, t_dole, 0.0, t_hore, 1.0, t_hore,
        ];
        let m = self.norma.riadky();
        // SAFETY: volania ES 2.0 v aktuálnom kontexte; `vrcholy` žijú počas glBufferData (kópia do GL)
        unsafe {
            let stav = StavAplikacie::uloz(gl);
            for &t in &TESTY {
                (gl.disable)(t);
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
                (gl.bind_buffer)(GL_ARRAY_BUFFER, self.buffer);
                let bajtov = std::mem::size_of_val(&vrcholy) as isize;
                (gl.buffer_data)(GL_ARRAY_BUFFER, bajtov, vrcholy.as_ptr().cast(), GL_STREAM_DRAW);
                (gl.vertex_attrib_pointer)(0, 2, GL_FLOAT, 0, 0, std::ptr::null());
                (gl.vertex_attrib_pointer)(1, 2, GL_FLOAT, 0, 0, std::ptr::without_provenance(8 * 4));
                (gl.enable_vertex_attrib_array)(0);
                (gl.enable_vertex_attrib_array)(1);
                (gl.draw_arrays)(GL_TRIANGLE_STRIP, 0, 4);
            }
            stav.vrat(gl);
        }
    }
}

impl Kreslic {
    /// Nahrá prekryv (RGBA s predvynásobenou priehľadnosťou, `sirka`×`vyska`, riadky hore → dole) – len pri zmene.
    pub fn nahraj_prekryv(&mut self, sirka: u32, vyska: u32, rgba: &[u8]) -> Result<(), String> {
        if sirka == 0 || vyska == 0 || rgba.len() < sirka as usize * vyska as usize * 4 {
            return Err(format!("prekryv {sirka}×{vyska}: málo údajov"));
        }
        let t = self.textura_prekryvu;
        // SAFETY: ukazovateľ na údaje s overenou dĺžkou žije počas glTexImage2D (kópia do GL)
        unsafe {
            let mut zarovnanie = 4;
            (self.gl.get_integerv)(GL_UNPACK_ALIGNMENT, &mut zarovnanie);
            (self.gl.pixel_storei)(GL_UNPACK_ALIGNMENT, 1);
            self.pouzi_textury(|gl, _| {
                (gl.bind_texture)(GL_TEXTURE_2D, t);
                (gl.tex_image_2d)(
                    GL_TEXTURE_2D,
                    0,
                    GL_RGBA as GLint,
                    sirka as GLsizei,
                    vyska as GLsizei,
                    0,
                    GL_RGBA,
                    GL_UNSIGNED_BYTE,
                    rgba.as_ptr().cast(),
                );
            });
            (self.gl.pixel_storei)(GL_UNPACK_ALIGNMENT, zarovnanie);
        }
        self.velkost_prekryvu = (sirka, vyska);
        Ok(())
    }

    /// Prikryje rámec `fbo` (w×h) nahratým prekryvom v obdĺžniku `obl` = (x, y, šírka, výška) v bodoch rámca,
    /// y od horného riadku obrazu (`prevratit_y` ako pri [`Kreslic::kresli`]). Stav GL aplikácie sa vráti.
    pub fn kresli_prekryv(&mut self, fbo: u32, w: i32, h: i32, prevratit_y: bool, obl: (i32, i32, i32, i32)) {
        let (x, y, pw, ph) = obl;
        if w <= 0 || h <= 0 || pw <= 0 || ph <= 0 || self.velkost_prekryvu.0 == 0 {
            return;
        }
        let nx = |px: i32| -1.0 + 2.0 * px as f32 / w as f32;
        // horný okraj obrazu je riadok 0 rámca (bez otočenia), s otočením je hore
        let ny = |py: i32| {
            if prevratit_y { 1.0 - 2.0 * py as f32 / h as f32 } else { -1.0 + 2.0 * py as f32 / h as f32 }
        };
        let (x0, x1, y_hore, y_dole) = (nx(x), nx(x + pw), ny(y), ny(y + ph));
        // vrcholy: hore vľavo, hore vpravo (t = 0 – prvý riadok prekryvu), dole vľavo, dole vpravo (t = 1)
        let vrcholy: [f32; 16] = [
            x0, y_hore, x1, y_hore, x0, y_dole, x1, y_dole, //
            0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0,
        ];
        let gl = &self.gl;
        // SAFETY: volania ES 2.0 v aktuálnom kontexte; `vrcholy` žijú počas glBufferData (kópia do GL)
        unsafe {
            let stav = StavAplikacie::uloz(gl);
            for &t in &TESTY {
                (gl.disable)(t);
            }
            (gl.bind_framebuffer)(GL_FRAMEBUFFER, fbo);
            (gl.viewport)(0, 0, w, h);
            (gl.enable)(GL_BLEND);
            (gl.blend_func_separate)(GL_ONE, GL_ONE_MINUS_SRC_ALPHA, GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
            (gl.use_program)(self.program_prekryvu);
            (gl.active_texture)(GL_TEXTURE0);
            (gl.bind_texture)(GL_TEXTURE_2D, self.textura_prekryvu);
            (gl.uniform1i)(self.u_prekryv, 0);
            (gl.bind_buffer)(GL_ARRAY_BUFFER, self.buffer);
            let bajtov = std::mem::size_of_val(&vrcholy) as isize;
            (gl.buffer_data)(GL_ARRAY_BUFFER, bajtov, vrcholy.as_ptr().cast(), GL_STREAM_DRAW);
            (gl.vertex_attrib_pointer)(0, 2, GL_FLOAT, 0, 0, std::ptr::null());
            (gl.vertex_attrib_pointer)(1, 2, GL_FLOAT, 0, 0, std::ptr::without_provenance(8 * 4));
            (gl.enable_vertex_attrib_array)(0);
            (gl.enable_vertex_attrib_array)(1);
            (gl.draw_arrays)(GL_TRIANGLE_STRIP, 0, 4);
            (gl.disable)(GL_BLEND);
            stav.vrat(gl);
        }
    }
}

/// Testy, ktoré kreslenie vypne (a potom vráti podľa aplikácie).
const TESTY: [GLenum; 5] = [GL_BLEND, GL_SCISSOR_TEST, GL_DEPTH_TEST, GL_CULL_FACE, GL_STENCIL_TEST];

/// Pole vrcholov aplikácie (ES 2.0 nemá VAO – v ES 3 je to pole jej viazaného VAO).
#[derive(Clone, Copy)]
struct PoleVrcholov {
    zapnute: GLint,
    velkost: GLint,
    krok: GLint,
    typ: GLint,
    normalizovane: GLint,
    buffer: GLint,
    ukazovatel: *mut c_void,
}

/// Stav GL aplikácie, ktorý kreslenie mení.
struct StavAplikacie {
    program: GLint,
    aktivna: GLint,
    buffer: GLint,
    ram: GLint,
    viewport: [GLint; 4],
    farba_mazania: [GLfloat; 4],
    zapnute: [bool; 5],
    textury: [GLint; 2],
    polia: [PoleVrcholov; 2],
    /// zmiešavanie: zdroj RGB, cieľ RGB, zdroj A, cieľ A
    zmiesanie: [GLint; 4],
}

impl StavAplikacie {
    /// # Safety
    /// Aktuálny kontext GL, `gl` sú jeho funkcie.
    unsafe fn uloz(gl: &Gl) -> StavAplikacie {
        // SAFETY: dotazy na stav podľa normy ES 2.0; cieľové polia majú dĺžku, ktorú norma pre dotaz určuje
        unsafe {
            let int = |q: GLenum| {
                let mut v = 0;
                (gl.get_integerv)(q, &mut v);
                v
            };
            let mut s = StavAplikacie {
                program: int(GL_CURRENT_PROGRAM),
                aktivna: int(GL_ACTIVE_TEXTURE),
                buffer: int(GL_ARRAY_BUFFER_BINDING),
                ram: int(GL_FRAMEBUFFER_BINDING),
                viewport: [0; 4],
                farba_mazania: [0.0; 4],
                zapnute: TESTY.map(|t| (gl.is_enabled)(t) != 0),
                textury: [0; 2],
                polia: [PoleVrcholov {
                    zapnute: 0,
                    velkost: 4,
                    krok: 0,
                    typ: GL_FLOAT as GLint,
                    normalizovane: 0,
                    buffer: 0,
                    ukazovatel: std::ptr::null_mut(),
                }; 2],
                zmiesanie: [
                    int(GL_BLEND_SRC_RGB),
                    int(GL_BLEND_DST_RGB),
                    int(GL_BLEND_SRC_ALPHA),
                    int(GL_BLEND_DST_ALPHA),
                ],
            };
            (gl.get_integerv)(GL_VIEWPORT, s.viewport.as_mut_ptr());
            (gl.get_floatv)(GL_COLOR_CLEAR_VALUE, s.farba_mazania.as_mut_ptr());
            for (j, v) in s.textury.iter_mut().enumerate() {
                (gl.active_texture)(GL_TEXTURE0 + j as u32);
                (gl.get_integerv)(GL_TEXTURE_BINDING_2D, v);
            }
            for (i, p) in s.polia.iter_mut().enumerate() {
                let i = i as GLuint;
                (gl.get_vertex_attribiv)(i, GL_VERTEX_ATTRIB_ARRAY_ENABLED, &mut p.zapnute);
                (gl.get_vertex_attribiv)(i, GL_VERTEX_ATTRIB_ARRAY_SIZE, &mut p.velkost);
                (gl.get_vertex_attribiv)(i, GL_VERTEX_ATTRIB_ARRAY_STRIDE, &mut p.krok);
                (gl.get_vertex_attribiv)(i, GL_VERTEX_ATTRIB_ARRAY_TYPE, &mut p.typ);
                (gl.get_vertex_attribiv)(i, GL_VERTEX_ATTRIB_ARRAY_NORMALIZED, &mut p.normalizovane);
                (gl.get_vertex_attribiv)(i, GL_VERTEX_ATTRIB_ARRAY_BUFFER_BINDING, &mut p.buffer);
                (gl.get_vertex_attrib_pointerv)(i, GL_VERTEX_ATTRIB_ARRAY_POINTER, &mut p.ukazovatel);
            }
            s
        }
    }

    /// # Safety
    /// Ten istý kontext GL ako pri `uloz`.
    unsafe fn vrat(&self, gl: &Gl) {
        // SAFETY: obnova stavu hodnotami, ktoré GL vrátil pri `uloz` (platné objekty a hodnoty aplikácie)
        unsafe {
            for (i, p) in self.polia.iter().enumerate() {
                let i = i as GLuint;
                (gl.bind_buffer)(GL_ARRAY_BUFFER, p.buffer as GLuint);
                let (typ, norm) = (p.typ as GLenum, p.normalizovane as GLboolean);
                (gl.vertex_attrib_pointer)(i, p.velkost, typ, norm, p.krok, p.ukazovatel.cast_const());
                if p.zapnute != 0 {
                    (gl.enable_vertex_attrib_array)(i);
                } else {
                    (gl.disable_vertex_attrib_array)(i);
                }
            }
            for (j, v) in self.textury.iter().enumerate() {
                (gl.active_texture)(GL_TEXTURE0 + j as u32);
                (gl.bind_texture)(GL_TEXTURE_2D, *v as GLuint);
            }
            (gl.active_texture)(self.aktivna as GLenum);
            (gl.use_program)(self.program as GLuint);
            (gl.bind_buffer)(GL_ARRAY_BUFFER, self.buffer as GLuint);
            (gl.bind_framebuffer)(GL_FRAMEBUFFER, self.ram as GLuint);
            (gl.viewport)(self.viewport[0], self.viewport[1], self.viewport[2], self.viewport[3]);
            let c = self.farba_mazania;
            (gl.clear_color)(c[0], c[1], c[2], c[3]);
            let z = self.zmiesanie.map(|x| x as GLenum);
            (gl.blend_func_separate)(z[0], z[1], z[2], z[3]);
            for (&t, &z) in TESTY.iter().zip(&self.zapnute) {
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
            (self.gl.delete_buffers)(1, &self.buffer);
            (self.gl.delete_textures)(2, self.textury.as_ptr());
            (self.gl.delete_textures)(1, &self.textura_prekryvu);
            (self.gl.delete_program)(self.program);
            (self.gl.delete_program)(self.program_prekryvu);
        }
    }
}

/// Program z vrcholov [`VRCHOLY`] a shadera bodov `body` (atribúty 0 = poloha, 1 = súradnica).
unsafe fn program(gl: &Gl, body: &str) -> Result<GLuint, String> {
    // SAFETY: volania ES 2.0 v aktuálnom kontexte
    unsafe {
        let vs = shader(gl, GL_VERTEX_SHADER, VRCHOLY)?;
        let fs = match shader(gl, GL_FRAGMENT_SHADER, body) {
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
            return Err("OpenGL ES: program prekryvu sa nedá spojiť".into());
        }
        Ok(p)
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

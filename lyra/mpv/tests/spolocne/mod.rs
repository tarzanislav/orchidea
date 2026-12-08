//! Spoločné pre skúšky knižnice: vlastný zapisovač skúšobných súborov Matroska (EBML podľa RFC 8794 a Matroska
//! RFC 9559) a **postup volaní media_kit** podľa inventára #23 (§2, §3, §5) nad tabuľkou funkcií rozhrania C –
//! raz priamo z balíka (`postup.rs`), raz z knižnice otvorenej cez `dlopen` (`kniznica.rs`) ako aplikácia.
//!
//! Skúška používa **vlastné** štruktúry C (nie tie z balíka) – ako aplikácia s hlavičkami mpv.

#![allow(dead_code, unsafe_code)]

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_int, c_ulong, c_void};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

// ------------------------------------------------------------------------------------------- Matroska

fn vint_velkost(n: u64) -> Vec<u8> {
    // vždy 8 bajtov (0x01 + 7 bajtov dĺžky) – platné a jednoduché
    let mut v = vec![0x01];
    v.extend_from_slice(&n.to_be_bytes()[1..]);
    v
}

fn prvok(id: u32, obsah: &[u8]) -> Vec<u8> {
    let mut v: Vec<u8> = id.to_be_bytes().iter().copied().skip_while(|&b| b == 0).collect();
    v.extend(vint_velkost(obsah.len() as u64));
    v.extend_from_slice(obsah);
    v
}

fn uint(id: u32, x: u64) -> Vec<u8> {
    let b: Vec<u8> = x.to_be_bytes().iter().copied().skip_while(|&b| b == 0).collect();
    prvok(id, if b.is_empty() { &[0] } else { &b })
}

fn float(id: u32, x: f64) -> Vec<u8> {
    prvok(id, &x.to_be_bytes())
}

fn text(id: u32, t: &str) -> Vec<u8> {
    prvok(id, t.as_bytes())
}

fn spoj(c: &[Vec<u8>]) -> Vec<u8> {
    c.concat()
}

/// Skúšobný súbor Matroska: video H.264 (avcC, dĺžka NAL 4 B; obsah paketov len značky – dekóduje ho skúšobný
/// dekodér) `snimok` snímok po `1/fps` s, kľúčová každá 5.; voliteľne zvuk PCM 48 kHz stereo 16 b (ticho);
/// bez videa = len zvuk dĺžky `snimok/fps`. Zhluky po 0,5 s, Cues pre posun.
pub fn matroska(w: u32, h: u32, fps: u32, snimok: u32, video: bool, zvuk: bool) -> Vec<u8> {
    matroska_s_titulkami(w, h, fps, snimok, video, zvuk, &[])
}

/// Ako [`matroska`] a k tomu stopa textových titulkov `S_TEXT/UTF8` (predvolená, jazyk „slk“) s udalosťami
/// (od ms, do ms, text) – bloky BlockGroup s BlockDuration.
pub fn matroska_s_titulkami(
    w: u32,
    h: u32,
    fps: u32,
    snimok: u32,
    video: bool,
    zvuk: bool,
    titulky: &[(u64, u64, &str)],
) -> Vec<u8> {
    let trvanie_ms = snimok as u64 * 1000 / fps as u64;
    let hlavicka = prvok(
        0x1A45DFA3,
        &spoj(&[
            uint(0x4286, 1),
            uint(0x42F7, 1),
            uint(0x42F2, 4),
            uint(0x42F3, 8),
            text(0x4282, "matroska"),
            uint(0x4287, 4),
            uint(0x4285, 2),
        ]),
    );
    let info = prvok(
        0x1549A966,
        &spoj(&[
            uint(0x2AD7B1, 1_000_000),
            float(0x4489, trvanie_ms as f64),
            text(0x4D80, "skuska LYRA"),
            text(0x5741, "skuska LYRA"),
        ]),
    );
    let sps = [0x67u8, 0x64, 0x00, 0x1E, 0xAC];
    let pps = [0x68u8, 0xEE, 0x3C, 0x80];
    let mut avcc = vec![1, 0x64, 0x00, 0x1E, 0xFF, 0xE1];
    avcc.extend_from_slice(&(sps.len() as u16).to_be_bytes());
    avcc.extend_from_slice(&sps);
    avcc.push(1);
    avcc.extend_from_slice(&(pps.len() as u16).to_be_bytes());
    avcc.extend_from_slice(&pps);
    let mut stopy = Vec::new();
    let cislo_zvuku = if video { 2 } else { 1 };
    if video {
        stopy.push(prvok(
            0xAE,
            &spoj(&[
                uint(0xD7, 1),
                uint(0x73C5, 1),
                uint(0x83, 1),
                text(0x86, "V_MPEG4/ISO/AVC"),
                prvok(0x63A2, &avcc),
                uint(0x23E383, 1_000_000_000 / fps as u64),
                uint(0x88, 1),
                prvok(0xE0, &spoj(&[uint(0xB0, w as u64), uint(0xBA, h as u64)])),
            ]),
        ));
    }
    if zvuk {
        stopy.push(prvok(
            0xAE,
            &spoj(&[
                uint(0xD7, cislo_zvuku),
                uint(0x73C5, 2),
                uint(0x83, 2),
                text(0x86, "A_PCM/INT/LIT"),
                uint(0x88, 1),
                text(0x22B59C, "slk"),
                prvok(0xE1, &spoj(&[float(0xB5, 48_000.0), uint(0x9F, 2), uint(0x6264, 16)])),
            ]),
        ));
    }
    let cislo_titulkov = cislo_zvuku + 1;
    if !titulky.is_empty() {
        stopy.push(prvok(
            0xAE,
            &spoj(&[
                uint(0xD7, cislo_titulkov),
                uint(0x73C5, 3),
                uint(0x83, 0x11),
                text(0x86, "S_TEXT/UTF8"),
                uint(0x88, 1),
                text(0x22B59C, "slk"),
                text(0x536E, "Vnútorné"),
            ]),
        ));
    }
    let stopy = prvok(0x1654AE6B, &stopy.concat());
    let mut telo = spoj(&[info, stopy]);
    let mut cues = Vec::new();
    let blok = |stopa: u8, rel: i16, kluc: bool, data: &[u8]| {
        let mut b = vec![0x80 | stopa];
        b.extend_from_slice(&rel.to_be_bytes());
        b.push(if kluc { 0x80 } else { 0 });
        b.extend_from_slice(data);
        prvok(0xA3, &b)
    };
    let zhluk_ms = 500u64;
    let mut t0 = 0u64;
    while t0 < trvanie_ms {
        let mut bloky: Vec<(u64, u8, Vec<u8>)> = Vec::new();
        if video {
            for n in 0..snimok as u64 {
                let t = n * 1000 / fps as u64;
                if t >= t0 && t < t0 + zhluk_ms {
                    let kluc = n % 5 == 0;
                    let mut nal = vec![if kluc { 0x65 } else { 0x41 }, 0x88, (n & 0xFF) as u8, 0x10];
                    nal.extend(std::iter::repeat_n(0x5A, 20));
                    let mut p = (nal.len() as u32).to_be_bytes().to_vec();
                    p.extend(nal);
                    bloky.push((t, 1, blok(1, (t - t0) as i16, kluc, &p)));
                }
            }
        }
        if zvuk {
            // 100 ms bloky (4800 rámcov × 2 kanály × 2 B)
            let mut t = t0;
            while t < (t0 + zhluk_ms).min(trvanie_ms) {
                let ramcov = (((trvanie_ms - t).min(100)) * 48) as usize;
                bloky.push((t, 2, blok(cislo_zvuku as u8, (t - t0) as i16, true, &vec![0u8; ramcov * 4])));
                t += 100;
            }
        }
        for &(od, po, t) in titulky {
            if od >= t0 && od < t0 + zhluk_ms {
                let mut b = vec![0x80 | cislo_titulkov as u8];
                b.extend_from_slice(&((od - t0) as i16).to_be_bytes());
                b.push(0);
                b.extend_from_slice(t.as_bytes());
                bloky.push((od, 3, prvok(0xA0, &spoj(&[prvok(0xA1, &b), uint(0x9B, po - od)]))));
            }
        }
        bloky.sort_by_key(|(t, s, _)| (*t, *s));
        let mut z = uint(0xE7, t0);
        for (_, _, b) in bloky {
            z.extend(b);
        }
        let poloha = telo.len() as u64;
        cues.push(prvok(
            0xBB,
            &spoj(&[
                uint(0xB3, t0),
                prvok(0xB7, &spoj(&[uint(0xF7, if video { 1 } else { cislo_zvuku }), uint(0xF1, poloha)])),
            ]),
        ));
        telo.extend(prvok(0x1F43B675, &z));
        t0 += zhluk_ms;
    }
    telo.extend(prvok(0x1C53BB6B, &cues.concat()));
    spoj(&[hlavicka, prvok(0x18538067, &telo)])
}

/// H98: súbor Matroska so **skutočným** tokom H.264 (Annex B, napr. malé toky B `h264-dekoder/skusky`): prístupové
/// jednotky ako bloky (dĺžka NAL 4 B, sady parametrov aj v bloku), avcC z prvých SPS a PPS, čas zobrazenia =
/// poradie zobrazenia podľa dekodéra B × `1/fps` (obrazy B mimo poradia), zhluk a bod Cues pri každom IDR.
/// Vráti (súbor, šírka, výška, obrazov).
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
pub fn matroska_h264(tok: &[u8], fps: u32) -> (Vec<u8>, u32, u32, usize) {
    // jednotky NAL → prístupové jednotky (nová pri SEI/SPS/PPS/AUD alebo reze s first_mb_in_slice = 0 po reze)
    let mut au: Vec<Vec<&[u8]>> = Vec::new();
    let mut ma_rez = false;
    for nal in jednotky(tok) {
        let t = nal[0] & 0x1F;
        let rez = matches!(t, 1 | 5);
        let novy = (rez && nal.get(1).is_some_and(|b| b & 0x80 != 0)) || matches!(t, 6..=9);
        if au.is_empty() || (ma_rez && novy) {
            au.push(Vec::new());
            ma_rez = false;
        }
        ma_rez |= rez;
        au.last_mut().unwrap().push(nal);
    }
    // poradie zobrazenia a rozmer podľa dekodéra B (značka = index prístupovej jednotky)
    let mut d = orchidea_h264_dekoder::Dekoder::novy();
    let mut poradie = Vec::new();
    let mut rozmer = (0, 0);
    let mut vydaj = |o: orchidea_h264_dekoder::Obraz| {
        rozmer = (o.sirka_okna() as u32, o.vyska_okna() as u32);
        poradie.push(o.id_paketu().unwrap());
    };
    for (i, a) in au.iter().enumerate() {
        for nal in a {
            d.nal_s_id(nal, i as u64).into_iter().for_each(&mut vydaj);
        }
    }
    d.koniec().into_iter().for_each(&mut vydaj);
    let mut pts_ms = vec![0u64; au.len()];
    for (k, &i) in poradie.iter().enumerate() {
        pts_ms[i as usize] = k as u64 * 1000 / fps as u64;
    }
    let trvanie_ms = poradie.len() as u64 * 1000 / fps as u64;
    let sps = au.iter().flatten().find(|n| n[0] & 0x1F == 7).unwrap();
    let pps = au.iter().flatten().find(|n| n[0] & 0x1F == 8).unwrap();
    let mut avcc = vec![1, sps[1], sps[2], sps[3], 0xFF, 0xE1];
    avcc.extend_from_slice(&(sps.len() as u16).to_be_bytes());
    avcc.extend_from_slice(sps);
    avcc.push(1);
    avcc.extend_from_slice(&(pps.len() as u16).to_be_bytes());
    avcc.extend_from_slice(pps);
    let hlavicka = prvok(
        0x1A45DFA3,
        &spoj(&[
            uint(0x4286, 1),
            uint(0x42F7, 1),
            uint(0x42F2, 4),
            uint(0x42F3, 8),
            text(0x4282, "matroska"),
            uint(0x4287, 4),
            uint(0x4285, 2),
        ]),
    );
    let info = prvok(
        0x1549A966,
        &spoj(&[uint(0x2AD7B1, 1_000_000), float(0x4489, trvanie_ms as f64), text(0x4D80, "skuska LYRA")]),
    );
    let stopa = prvok(
        0xAE,
        &spoj(&[
            uint(0xD7, 1),
            uint(0x73C5, 1),
            uint(0x83, 1),
            text(0x86, "V_MPEG4/ISO/AVC"),
            prvok(0x63A2, &avcc),
            uint(0x23E383, 1_000_000_000 / fps as u64),
            uint(0x88, 1),
            prvok(0xE0, &spoj(&[uint(0xB0, rozmer.0 as u64), uint(0xBA, rozmer.1 as u64)])),
        ]),
    );
    let mut telo = spoj(&[info, prvok(0x1654AE6B, &stopa)]);
    let mut cues = Vec::new();
    let mut zhluk: Option<(u64, Vec<u8>)> = None;
    let uzavri = |telo: &mut Vec<u8>, z: Option<(u64, Vec<u8>)>, cues: &mut Vec<Vec<u8>>| {
        if let Some((t0, z)) = z {
            let poloha = telo.len() as u64;
            cues.push(prvok(
                0xBB,
                &spoj(&[uint(0xB3, t0), prvok(0xB7, &spoj(&[uint(0xF7, 1), uint(0xF1, poloha)]))]),
            ));
            telo.extend(prvok(0x1F43B675, &spoj(&[uint(0xE7, t0), z])));
        }
    };
    for (i, a) in au.iter().enumerate() {
        let kluc = a.iter().any(|n| n[0] & 0x1F == 5);
        if kluc || zhluk.is_none() {
            uzavri(&mut telo, zhluk.take(), &mut cues);
            zhluk = Some((pts_ms[i], Vec::new()));
        }
        let (t0, z) = zhluk.as_mut().unwrap();
        let mut b = vec![0x81];
        b.extend_from_slice(&((pts_ms[i] as i64 - *t0 as i64) as i16).to_be_bytes());
        b.push(if kluc { 0x80 } else { 0 });
        for nal in a {
            b.extend_from_slice(&(nal.len() as u32).to_be_bytes());
            b.extend_from_slice(nal);
        }
        z.extend(prvok(0xA3, &b));
    }
    uzavri(&mut telo, zhluk.take(), &mut cues);
    telo.extend(prvok(0x1C53BB6B, &cues.concat()));
    (spoj(&[hlavicka, prvok(0x18538067, &telo)]), rozmer.0, rozmer.1, poradie.len())
}

/// Jednotky NAL z toku Annex B (štartovací kód 00 00 01, nuly na konci jednotky preč).
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
fn jednotky(tok: &[u8]) -> Vec<&[u8]> {
    let mut zaciatky = Vec::new();
    let mut i = 0;
    while i + 3 <= tok.len() {
        if tok[i..i + 3] == [0, 0, 1] {
            zaciatky.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut v = Vec::new();
    for (k, &z) in zaciatky.iter().enumerate() {
        let mut k_ = zaciatky.get(k + 1).map_or(tok.len(), |&d| d - 3);
        while k_ > z && tok[k_ - 1] == 0 {
            k_ -= 1;
        }
        if k_ > z {
            v.push(&tok[z..k_]);
        }
    }
    v
}

/// Dočasný súbor (zmaže sa pri zániku).
pub struct Docasny(pub std::path::PathBuf);

impl Docasny {
    pub fn novy(meno: &str, data: &[u8]) -> Docasny {
        // jedinečné meno aj pri súbežných skúškach v jednom procese
        static POCET: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = POCET.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("lyra-mpv-{}-{n}-{meno}", std::process::id()));
        std::fs::write(&p, data).unwrap();
        Docasny(p)
    }
    pub fn cesta(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
}

impl Drop for Docasny {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

// ------------------------------------------------------------------------------------------- rozhranie C (vlastné)

#[repr(C)]
#[derive(Clone, Copy)]
pub union UzolU {
    pub string: *mut c_char,
    pub flag: c_int,
    pub int64: i64,
    pub double_: f64,
    pub list: *mut ZoznamC,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct UzolC {
    pub u: UzolU,
    pub format: c_int,
}

#[repr(C)]
pub struct ZoznamC {
    pub num: c_int,
    pub values: *mut UzolC,
    pub keys: *mut *mut c_char,
}

#[repr(C)]
pub struct UdalostC {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct VlastnostC {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct HakC {
    pub name: *const c_char,
    pub id: u64,
}

#[repr(C)]
pub struct ParamC {
    pub typ: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct InitGlC {
    pub get_proc_address: Option<unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void>,
    pub ctx: *mut c_void,
}

#[repr(C)]
pub struct FboC {
    pub fbo: c_int,
    pub w: c_int,
    pub h: c_int,
    pub internal_format: c_int,
}

pub type H = *mut c_void;

/// Ukazovateľ na funkciu (adresa z balíka alebo z `dlsym`) ako typ funkcie `T`.
///
/// # Safety
/// `p` je adresa funkcie s volacou konvenciou "C" a signatúrou zhodnou s `T`.
pub unsafe fn na_funkciu<T: Copy>(p: *const c_void) -> T {
    assert!(!p.is_null(), "chýba funkcia");
    assert_eq!(size_of::<T>(), size_of::<*const c_void>());
    // SAFETY: podľa zmluvy funkcie
    unsafe { std::mem::transmute_copy::<*const c_void, T>(&p) }
}
pub type Cb = Option<unsafe extern "C" fn(*mut c_void)>;

/// Tabuľka funkcií rozhrania (z balíka alebo z `dlsym`).
pub struct Api {
    pub client_api_version: unsafe extern "C" fn() -> c_ulong,
    pub error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    pub create: unsafe extern "C" fn() -> H,
    pub initialize: unsafe extern "C" fn(H) -> c_int,
    pub terminate_destroy: unsafe extern "C" fn(H),
    pub set_option_string: unsafe extern "C" fn(H, *const c_char, *const c_char) -> c_int,
    pub set_property: unsafe extern "C" fn(H, *const c_char, c_int, *mut c_void) -> c_int,
    pub set_property_string: unsafe extern "C" fn(H, *const c_char, *const c_char) -> c_int,
    pub set_property_async: unsafe extern "C" fn(H, u64, *const c_char, c_int, *mut c_void) -> c_int,
    pub get_property: unsafe extern "C" fn(H, *const c_char, c_int, *mut c_void) -> c_int,
    pub get_property_string: unsafe extern "C" fn(H, *const c_char) -> *mut c_char,
    pub free: unsafe extern "C" fn(*mut c_void),
    pub free_node_contents: unsafe extern "C" fn(*mut UzolC),
    pub observe_property: unsafe extern "C" fn(H, u64, *const c_char, c_int) -> c_int,
    pub command: unsafe extern "C" fn(H, *mut *const c_char) -> c_int,
    pub command_async: unsafe extern "C" fn(H, u64, *mut *const c_char) -> c_int,
    pub wait_event: unsafe extern "C" fn(H, f64) -> *mut UdalostC,
    pub set_wakeup_callback: unsafe extern "C" fn(H, Cb, *mut c_void),
    pub request_log_messages: unsafe extern "C" fn(H, *const c_char) -> c_int,
    pub hook_add: unsafe extern "C" fn(H, u64, *const c_char, c_int) -> c_int,
    pub hook_continue: unsafe extern "C" fn(H, u64) -> c_int,
    pub render_context_create: unsafe extern "C" fn(*mut H, H, *mut ParamC) -> c_int,
    pub render_context_set_update_callback: unsafe extern "C" fn(H, Cb, *mut c_void),
    pub render_context_render: unsafe extern "C" fn(H, *mut ParamC) -> c_int,
    pub render_context_free: unsafe extern "C" fn(H),
}

/// Hodnota z udalosti alebo čítania (zjednodušená).
#[derive(Debug, Clone, PartialEq)]
pub enum V {
    Nic,
    T(String),
    B(bool),
    I(i64),
    D(f64),
    Uzol(Vec<(String, V)>),
    Pole(Vec<V>),
}

impl V {
    pub fn d(&self) -> Option<f64> {
        match self {
            V::D(x) => Some(*x),
            _ => None,
        }
    }
    pub fn k(&self, kluc: &str) -> Option<&V> {
        match self {
            V::Uzol(m) => m.iter().find(|(k, _)| k == kluc).map(|(_, v)| v),
            _ => None,
        }
    }
}

/// Uzol z C do `V` (skúška – dôverujeme len tomu, čo knižnica vrátila).
pub unsafe fn citaj_uzol(n: *const UzolC) -> V {
    // SAFETY: uzol vyplnila knižnica
    unsafe {
        match (*n).format {
            1 => V::T(CStr::from_ptr((*n).u.string).to_string_lossy().into_owned()),
            3 => V::B((*n).u.flag != 0),
            4 => V::I((*n).u.int64),
            5 => V::D((*n).u.double_),
            7 | 8 => {
                let l = (*n).u.list;
                let mut v = Vec::new();
                for i in 0..(*l).num as usize {
                    v.push(citaj_uzol((*l).values.add(i)));
                }
                if (*n).format == 7 {
                    V::Pole(v)
                } else {
                    V::Uzol(
                        v.into_iter()
                            .enumerate()
                            .map(|(i, x)| {
                                (CStr::from_ptr(*(*l).keys.add(i)).to_string_lossy().into_owned(), x)
                            })
                            .collect(),
                    )
                }
            }
            _ => V::Nic,
        }
    }
}

fn c(t: &str) -> CString {
    CString::new(t).unwrap()
}

/// Budenie ako `NativeCallable.listener` media_kit: len zaznamená a prebudí čakajúce vlákno.
pub struct Budenie {
    pub pocet: Mutex<u64>,
    pub cv: Condvar,
}

unsafe extern "C" fn budenie_cb(d: *mut c_void) {
    // SAFETY: d je Arc<Budenie> držané skúškou dlhšie ako rukoväť
    let b = unsafe { &*(d as *const Budenie) };
    *b.pocet.lock().unwrap() += 1;
    b.cv.notify_all();
}

pub struct Aktualizacia(pub Mutex<u64>);

unsafe extern "C" fn aktualizacia_cb(d: *mut c_void) {
    // SAFETY: d je Arc<Aktualizacia> držané skúškou
    let a = unsafe { &*(d as *const Aktualizacia) };
    *a.0.lock().unwrap() += 1;
}

/// Kreslenie do rámca a odber 8 pruhov (stredný riadok) – softvérovo alebo cez OpenGL ES.
pub trait Kreslenie {
    /// Parametre `mpv_render_context_create` (bez ukončovacieho INVALID).
    fn parametre(&mut self) -> Vec<ParamC>;
    /// Nakreslí a vráti farby 8 pruhov (R, G, B) v strede rámca.
    fn kresli(&mut self, api: &Api, ctx: H) -> Vec<[u8; 3]>;
    fn popis(&self) -> String;
    /// Celý posledný nakreslený rámec: (šírka, výška, body R, G, B, x po riadkoch od horného okraja obrazu).
    fn obraz(&self) -> (usize, usize, Vec<u8>);
}

/// Softvérové kreslenie (`sw`) ako záložná cesta media_kit: SW_STRIDE ako ukazovateľ na 32-bitové číslo.
pub struct Softverove {
    pub w: usize,
    pub h: usize,
    buf: Vec<u8>,
    krok: i32,
    velkost: [c_int; 2],
    format: CString,
}

impl Softverove {
    pub fn nove(w: usize, h: usize) -> Softverove {
        Softverove {
            w,
            h,
            buf: vec![0; w * h * 4],
            krok: (w * 4) as i32,
            velkost: [w as c_int, h as c_int],
            format: c("rgb0"),
        }
    }
}

static SW: &CStr = c"sw";

impl Kreslenie for Softverove {
    fn parametre(&mut self) -> Vec<ParamC> {
        vec![ParamC { typ: 1, data: SW.as_ptr() as *mut c_void }]
    }
    fn kresli(&mut self, api: &Api, ctx: H) -> Vec<[u8; 3]> {
        let mut p = [
            ParamC { typ: 17, data: self.velkost.as_mut_ptr() as *mut c_void },
            ParamC { typ: 18, data: self.format.as_ptr() as *mut c_void },
            ParamC { typ: 19, data: &mut self.krok as *mut i32 as *mut c_void },
            ParamC { typ: 20, data: self.buf.as_mut_ptr() as *mut c_void },
            ParamC { typ: 0, data: std::ptr::null_mut() },
        ];
        // SAFETY: parametre žijú počas volania
        let r = unsafe { (api.render_context_render)(ctx, p.as_mut_ptr()) };
        assert_eq!(r, 0, "mpv_render_context_render (sw)");
        let y = self.h / 2;
        (0..8)
            .map(|i| {
                let x = (2 * i + 1) * self.w / 16;
                let o = (y * self.w + x) * 4;
                [self.buf[o], self.buf[o + 1], self.buf[o + 2]]
            })
            .collect()
    }
    fn popis(&self) -> String {
        format!("softvérové {}×{}", self.w, self.h)
    }
    fn obraz(&self) -> (usize, usize, Vec<u8>) {
        (self.w, self.h, self.buf.clone())
    }
}

/// Výsledok postupu (riadok LYRA_VYSLEDOK v CI – porovnanie s rozhodcom).
#[derive(Debug, Default, Clone)]
pub struct Vysledok {
    /// H98: `hwdec-current` počas prehrávania a rozmer z `video-params` (w, h)
    pub hwdec_current: Option<String>,
    pub rozmer: (i64, i64),
    pub trvanie: f64,
    pub cas_po_posune: f64,
    pub snimok_pri_konci: i64,
    pub nakreslenych: u64,
    pub aktualizacii: u64,
    pub najdlhsie_video_out_ms: f64,
    pub odpovedi: usize,
    pub budeni: u64,
    pub pruhy: Vec<[u8; 3]>,
}

/// Postup media_kit (Player + VideoController) nad súborom `subor`; `ocakavane_trvanie` v s; `video` = súbor
/// s videom (čaká sa na video-params a kreslenie).
pub fn postup(
    api: &Api,
    subor: &str,
    ocakavane_trvanie: f64,
    video: bool,
    kreslenie: &mut dyn Kreslenie,
) -> Vysledok {
    postup_s_volbami(api, subor, ocakavane_trvanie, video, kreslenie, &[])
}

/// Ako [`postup`] a k tomu voľby `navyse` (napr. `lyra-dekoder`) – nastavia sa po voľbách media_kit.
pub fn postup_s_volbami(
    api: &Api,
    subor: &str,
    ocakavane_trvanie: f64,
    video: bool,
    kreslenie: &mut dyn Kreslenie,
    navyse: &[(&'static str, &'static str)],
) -> Vysledok {
    let mut vysl = Vysledok::default();
    // SAFETY: celý postup volá funkcie rozhrania podľa client.h a render.h s platnými údajmi
    unsafe {
        assert_eq!((api.client_api_version)() >> 16, 2, "API 2.x");
        assert!(!(api.error_string)(-999).is_null());
        let h = (api.create)();
        assert!(!h.is_null(), "mpv_create");
        assert_eq!((api.set_option_string)(h, c("vid").as_ptr(), c("no").as_ptr()), 0);
        assert_eq!((api.initialize)(h), 0);
        let budenie = Arc::new(Budenie { pocet: Mutex::new(0), cv: Condvar::new() });
        (api.set_wakeup_callback)(h, Some(budenie_cb), Arc::as_ptr(&budenie) as *mut c_void);
        assert!(*budenie.pocet.lock().unwrap() >= 1, "budenie sa volá hneď pri nastavení");

        let mut ud = 0u64;
        let mut cakajuce: HashMap<u64, &'static str> = HashMap::new();
        let mut hodnoty: HashMap<String, V> = HashMap::new();
        let mut odpovede: HashMap<u64, c_int> = HashMap::new();
        let mut idle_active_flag = false;
        let mut haky: Vec<String> = Vec::new();

        // §3.2 – všetky voľby naraz ako reťazce (Future.wait), každá čaká na odpoveď
        let volby: [(&str, &str); 30] = [
            ("idle", "yes"),
            ("pause", "yes"),
            ("keep-open", "yes"),
            ("audio-display", "no"),
            ("network-timeout", "5"),
            ("scale", "bilinear"),
            ("dscale", "bilinear"),
            ("dither", "no"),
            ("correct-downscaling", "no"),
            ("linear-downscaling", "no"),
            ("sigmoid-upscaling", "no"),
            ("hdr-compute-peak", "no"),
            ("cache", "yes"),
            ("cache-on-disk", "yes"),
            ("hr-seek", "yes"),
            ("hr-seek-framedrop", "no"),
            ("subs-fallback", "yes"),
            ("subs-with-matching-audio", "yes"),
            ("osc", "no"),
            ("osd-level", "0"),
            ("title", "package:media_kit"),
            ("demuxer-max-bytes", "33554432"),
            ("demuxer-max-back-bytes", "33554432"),
            ("vo", "null"),
            (
                "demuxer-lavf-o",
                "seg_max_retry=5,strict=experimental,allowed_extensions=ALL,protocol_whitelist=[udp,rtp,tcp,tls,data,file,http,https,crypto]",
            ),
            ("sub-ass", "no"),
            ("sub-visibility", "no"),
            ("secondary-sub-visibility", "no"),
            ("speed", "1.0"),
            ("volume", "100.0"),
        ];
        for &(m, v) in volby.iter().chain(navyse) {
            let hodnota = c(v);
            let mut p = hodnota.as_ptr();
            assert_eq!((api.set_property_async)(h, ud, c(m).as_ptr(), 1, &mut p as *mut _ as *mut c_void), 0);
            cakajuce.insert(ud, m);
            ud += 1;
        }
        assert_eq!((api.request_log_messages)(h, c("error").as_ptr()), 0);
        assert_eq!((api.hook_add)(h, 0, c("on_load").as_ptr(), 0), 0);
        assert_eq!((api.hook_add)(h, 0, c("on_unload").as_ptr(), 0), 0);
        let sledovane: [(&str, c_int); 20] = [
            ("idle-active", 3),
            ("pause", 3),
            ("core-idle", 3),
            ("paused-for-cache", 3),
            ("eof-reached", 3),
            ("time-pos", 5),
            ("duration", 5),
            ("demuxer-cache-time", 5),
            ("cache-buffering-state", 5),
            ("playlist-playing-pos", 4),
            ("volume", 5),
            ("speed", 5),
            ("audio-bitrate", 5),
            ("audio-params", 6),
            ("video-params", 6),
            ("track-list", 6),
            ("audio-device", 6),
            ("audio-device-list", 6),
            ("sub-text", 6),
            ("secondary-sub-text", 6),
        ];
        let mena: HashMap<u64, &str> =
            sledovane.iter().enumerate().map(|(i, (m, _))| (1000 + i as u64, *m)).collect();
        for (i, (m, f)) in sledovane.iter().enumerate() {
            assert_eq!((api.observe_property)(h, 1000 + i as u64, c(m).as_ptr(), *f), 0, "{m}");
        }

        // spracovanie udalostí ako v Darte (wait_event(0) až po NONE, po prebudení)
        let spracuj = |hodnoty: &mut HashMap<String, V>,
                       odpovede: &mut HashMap<u64, c_int>,
                       haky: &mut Vec<String>,
                       idle: &mut bool| {
            loop {
                let e = (api.wait_event)(h, 0.0);
                assert!(!e.is_null(), "mpv_wait_event nikdy nevracia NULL");
                match (*e).event_id {
                    0 => break,
                    4 | 5 => {
                        let stara = odpovede.insert((*e).reply_userdata, (*e).error);
                        assert!(stara.is_none(), "dvojitá odpoveď na {}", (*e).reply_userdata);
                    }
                    22 => {
                        let p = (*e).data as *const VlastnostC;
                        let meno = CStr::from_ptr((*p).name).to_string_lossy().into_owned();
                        assert_eq!(Some(meno.as_str()), mena.get(&(*e).reply_userdata).copied());
                        let v = match (*p).format {
                            0 => V::Nic,
                            3 => V::B(*((*p).data as *const u8) != 0),
                            4 => V::I(*((*p).data as *const i64)),
                            5 => V::D(*((*p).data as *const f64)),
                            6 => citaj_uzol((*p).data as *const UzolC),
                            f => panic!("formát {f} pre {meno}"),
                        };
                        if meno == "idle-active" && (*p).format == 3 {
                            *idle = true;
                        }
                        hodnoty.insert(meno, v);
                    }
                    25 => {
                        // háčiky media_kit (§3.6): on_load – path, http-header-fields, playlist-pos; on_unload –
                        // http-header-fields NONE, start/end none
                        let k = (*e).data as *const HakC;
                        let meno = CStr::from_ptr((*k).name).to_string_lossy().into_owned();
                        let id = (*k).id;
                        let mut prazdny = UzolC { u: UzolU { int64: 0 }, format: 0 };
                        if meno == "on_load" {
                            let p = (api.get_property_string)(h, c("path").as_ptr());
                            assert!(!p.is_null(), "path v on_load");
                            (api.free)(p as *mut c_void);
                            assert_eq!(
                                (api.set_property)(
                                    h,
                                    c("http-header-fields").as_ptr(),
                                    6,
                                    &mut prazdny as *mut _ as *mut c_void
                                ),
                                0
                            );
                            let mut poz: i64 = -1;
                            assert_eq!(
                                (api.get_property)(
                                    h,
                                    c("playlist-pos").as_ptr(),
                                    4,
                                    &mut poz as *mut i64 as *mut c_void
                                ),
                                0
                            );
                            assert!(poz >= 0);
                        } else {
                            assert_eq!(
                                (api.set_property)(
                                    h,
                                    c("http-header-fields").as_ptr(),
                                    6,
                                    &mut prazdny as *mut _ as *mut c_void
                                ),
                                0
                            );
                            assert_eq!(
                                (api.set_property_string)(h, c("start").as_ptr(), c("none").as_ptr()),
                                0
                            );
                            assert_eq!(
                                (api.set_property_string)(h, c("end").as_ptr(), c("none").as_ptr()),
                                0
                            );
                        }
                        assert_eq!((api.hook_continue)(h, id), 0);
                        haky.push(meno);
                    }
                    _ => {}
                }
            }
        };
        let cakaj = |podmienka: &dyn Fn(&HashMap<String, V>) -> bool,
                     limit_s: f64,
                     co: &str,
                     hodnoty: &mut HashMap<String, V>,
                     odpovede: &mut HashMap<u64, c_int>,
                     haky: &mut Vec<String>,
                     idle: &mut bool| {
            let koniec = Instant::now() + Duration::from_secs_f64(limit_s);
            loop {
                spracuj(hodnoty, odpovede, haky, idle);
                if podmienka(hodnoty) {
                    return;
                }
                assert!(Instant::now() < koniec, "čakanie na „{co}“ vypršalo; stav: {hodnoty:?}");
                let g = budenie.pocet.lock().unwrap();
                let _ = budenie.cv.wait_timeout(g, Duration::from_millis(50)).unwrap();
            }
        };
        macro_rules! cakaj {
            ($p:expr, $limit:expr, $co:expr) => {
                cakaj(&$p, $limit, $co, &mut hodnoty, &mut odpovede, &mut haky, &mut idle_active_flag)
            };
        }
        // inicializácia Playera končí prvou udalosťou idle-active s formátom FLAG (§1 bod 2)
        cakaj!(|_: &HashMap<String, V>| true, 1.0, "prvé udalosti");
        let mut i = 0;
        while !idle_active_flag && i < 40 {
            cakaj!(|_: &HashMap<String, V>| true, 1.0, "idle-active");
            i += 1;
        }
        assert!(idle_active_flag, "idle-active ako FLAG");
        assert_eq!(hodnoty.get("idle-active"), Some(&V::B(true)));

        // VideoController (media_kit_video): vo=libmpv, hwdec=auto, vid=auto; C++ video-sync=audio; decoder-list
        for (m, v) in [("vo", "libmpv"), ("hwdec", "auto"), ("vid", "auto")] {
            assert_eq!((api.set_property_string)(h, c(m).as_ptr(), c(v).as_ptr()), 0, "{m}");
        }
        assert_eq!((api.set_option_string)(h, c("video-sync").as_ptr(), c("audio").as_ptr()), 0);
        let mut dek = UzolC { u: UzolU { int64: 0 }, format: 0 };
        assert_eq!(
            (api.get_property)(h, c("decoder-list").as_ptr(), 6, &mut dek as *mut _ as *mut c_void),
            0
        );
        let zoznam = citaj_uzol(&dek);
        (api.free_node_contents)(&mut dek);
        let V::Pole(dekodery) = zoznam else { panic!("decoder-list nie je pole") };
        assert!(dekodery.iter().any(|d| d.k("codec") == Some(&V::T("h264".into()))), "decoder-list bez h264");
        // video-out-params pred videom: chyba a uzol NONE (§7 bod 6)
        let mut vop = UzolC { u: UzolU { int64: 0x55 }, format: 99 };
        assert!(
            (api.get_property)(h, c("video-out-params").as_ptr(), 6, &mut vop as *mut _ as *mut c_void) < 0
        );
        assert_eq!(vop.format, 0);
        (api.free_node_contents)(&mut vop);

        // vykresľovací kontext
        let mut parametre = kreslenie.parametre();
        parametre.push(ParamC { typ: 0, data: std::ptr::null_mut() });
        let mut ctx: H = std::ptr::null_mut();
        assert_eq!(
            (api.render_context_create)(&mut ctx, h, parametre.as_mut_ptr()),
            0,
            "{}",
            kreslenie.popis()
        );
        let aktualizacia = Arc::new(Aktualizacia(Mutex::new(0)));
        (api.render_context_set_update_callback)(
            ctx,
            Some(aktualizacia_cb),
            Arc::as_ptr(&aktualizacia) as *mut c_void,
        );
        assert!(*aktualizacia.0.lock().unwrap() >= 1, "aktualizácia sa volá hneď pri nastavení");

        // Player.open (§3.5): stop, playlist-clear, playlist-play-index none, pause=yes (1-bajtový Bool!),
        // loadlist <dočasný súbor bez prípony> append, pause=no, playlist-pos=0
        let posli_prikaz =
            |a: &[&str], ud: &mut u64, cakajuce: &mut HashMap<u64, &'static str>, co: &'static str| {
                let cs: Vec<CString> = a.iter().map(|x| c(x)).collect();
                let mut pole: Vec<*const c_char> = cs.iter().map(|x| x.as_ptr()).collect();
                pole.push(std::ptr::null());
                assert_eq!((api.command_async)(h, *ud, pole.as_mut_ptr()), 0, "{a:?}");
                cakajuce.insert(*ud, co);
                *ud += 1;
            };
        let nastav_priznak = |m: &str, b: bool, ud: &mut u64, cakajuce: &mut HashMap<u64, &'static str>| {
            let mut bajt: u8 = b as u8;
            assert_eq!(
                (api.set_property_async)(h, *ud, c(m).as_ptr(), 3, &mut bajt as *mut u8 as *mut c_void),
                0
            );
            cakajuce.insert(*ud, "príznak");
            *ud += 1;
        };
        let nastav_cislo = |m: &str, x: i64, ud: &mut u64, cakajuce: &mut HashMap<u64, &'static str>| {
            let mut v = x;
            assert_eq!(
                (api.set_property_async)(h, *ud, c(m).as_ptr(), 4, &mut v as *mut i64 as *mut c_void),
                0
            );
            cakajuce.insert(*ud, "číslo");
            *ud += 1;
        };
        posli_prikaz(&["stop"], &mut ud, &mut cakajuce, "stop");
        posli_prikaz(&["playlist-clear"], &mut ud, &mut cakajuce, "playlist-clear");
        posli_prikaz(&["playlist-play-index", "none"], &mut ud, &mut cakajuce, "playlist-play-index");
        nastav_priznak("pause", true, &mut ud, &mut cakajuce);
        let zoznam = Docasny::novy("zoznam", format!("{subor}\n").as_bytes());
        posli_prikaz(&["loadlist", &zoznam.cesta(), "append"], &mut ud, &mut cakajuce, "loadlist");
        // súbor zoznamu zmizne skôr, ako sa prehrávanie rozbehne (media_kit ho maže o 5 s)
        drop(zoznam);
        nastav_priznak("pause", false, &mut ud, &mut cakajuce);
        nastav_cislo("playlist-pos", 0, &mut ud, &mut cakajuce);

        let t0 = Instant::now();
        cakaj!(|v: &HashMap<String, V>| v.get("duration").and_then(V::d).is_some(), 10.0, "duration");
        vysl.trvanie = hodnoty["duration"].d().unwrap();
        assert!((vysl.trvanie - ocakavane_trvanie).abs() < 0.11, "duration {}", vysl.trvanie);
        let tl = hodnoty.get("track-list").cloned().unwrap_or(V::Nic);
        let V::Pole(stopy) = tl else { panic!("track-list nie je pole: {tl:?}") };
        assert!(!stopy.is_empty(), "track-list prázdny");
        for s in &stopy {
            assert!(matches!(s.k("id"), Some(V::I(_))) && matches!(s.k("type"), Some(V::T(_))), "{s:?}");
        }
        // čas ide dopredu, Player nie je v pauze
        cakaj!(
            |v: &HashMap<String, V>| v.get("time-pos").and_then(V::d).is_some_and(|t| t >= 0.5),
            10.0,
            "time-pos ≥ 0,5"
        );
        assert_eq!(hodnoty.get("pause"), Some(&V::B(false)));
        assert_eq!(hodnoty.get("playlist-playing-pos"), Some(&V::I(0)));

        if video {
            cakaj!(
                |v: &HashMap<String, V>| v.get("video-params").is_some_and(|p| p.k("dw").is_some()),
                5.0,
                "video-params"
            );
            let vp = &hodnoty["video-params"];
            assert!(matches!(vp.k("dw"), Some(V::I(_))) && matches!(vp.k("rotate"), Some(V::I(0))), "{vp:?}");
            if let (Some(V::I(w)), Some(V::I(v))) = (vp.k("w"), vp.k("h")) {
                vysl.rozmer = (*w, *v);
            }
            let t = (api.get_property_string)(h, c("hwdec-current").as_ptr());
            if !t.is_null() {
                vysl.hwdec_current = Some(CStr::from_ptr(t).to_string_lossy().into_owned());
                (api.free)(t as *mut c_void);
            }
            // video-out-params z „rastrovacieho vlákna“ – nikdy nečaká (merané počas prehrávania)
            let api_ptr = api as *const Api as usize;
            let hh = h as usize;
            let rastrovacie = std::thread::spawn(move || {
                let api = &*(api_ptr as *const Api);
                let mut najdlhsie = 0f64;
                let mut uspesnych = 0;
                for _ in 0..100 {
                    let mut n = UzolC { u: UzolU { int64: 0 }, format: 0 };
                    let t = Instant::now();
                    let r = (api.get_property)(
                        hh as H,
                        c"video-out-params".as_ptr(),
                        6,
                        &mut n as *mut _ as *mut c_void,
                    );
                    najdlhsie = najdlhsie.max(t.elapsed().as_secs_f64() * 1000.0);
                    if r == 0 && n.format == 8 {
                        let m = citaj_uzol(&n);
                        assert!(matches!(m.k("dw"), Some(V::I(w)) if *w > 0));
                        uspesnych += 1;
                    }
                    (api.free_node_contents)(&mut n);
                    std::thread::sleep(Duration::from_millis(2));
                }
                (najdlhsie, uspesnych)
            });
            // kreslenie počas prehrávania (rastrovacie vlákno aplikácie kreslí po každej aktualizácii)
            let mut posledna = 0;
            let mut pruhy = Vec::new();
            let koniec = Instant::now() + Duration::from_millis(400);
            while Instant::now() < koniec {
                let a = *aktualizacia.0.lock().unwrap();
                if a != posledna {
                    posledna = a;
                    pruhy = kreslenie.kresli(api, ctx);
                    vysl.nakreslenych += 1;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            let (najdlhsie, uspesnych) = rastrovacie.join().unwrap();
            vysl.najdlhsie_video_out_ms = najdlhsie;
            assert!(uspesnych >= 90, "video-out-params úspešne {uspesnych}/100");
            assert!(najdlhsie < 50.0, "video-out-params čakalo {najdlhsie:.1} ms");
            assert!(vysl.nakreslenych >= 2, "nakreslených {}", vysl.nakreslenych);
            vysl.pruhy = pruhy;
        }

        // posun (Player.seek): „seek <s so 4 desatinnými> absolute“
        posli_prikaz(&["seek", "1.0000", "absolute"], &mut ud, &mut cakajuce, "seek");
        // Player.play(): na pomalom stroji (macOS v CI, ladiaci preklad) môže byť súbor už na konci – keep-open
        // vtedy drží pauzu aj po posune (ako mpv), prehrávanie treba pustiť
        nastav_priznak("pause", false, &mut ud, &mut cakajuce);
        let t_posun = Instant::now();
        cakaj!(
            |v: &HashMap<String, V>| v
                .get("time-pos")
                .and_then(V::d)
                .is_some_and(|t| (1.0..1.25).contains(&t)),
            5.0,
            "time-pos po posune"
        );
        vysl.cas_po_posune = hodnoty["time-pos"].d().unwrap();
        assert!(t_posun.elapsed() < Duration::from_secs(2));

        // koniec súboru: eof-reached (keep-open=yes), pauza na poslednej snímke (§1 bod 5)
        cakaj!(
            |v: &HashMap<String, V>| v.get("eof-reached") == Some(&V::B(true)),
            ocakavane_trvanie + 5.0,
            "eof-reached"
        );
        cakaj!(|v: &HashMap<String, V>| v.get("pause") == Some(&V::B(true)), 2.0, "pauza na konci");
        let mut snimok: i64 = 0;
        let r = (api.get_property)(h, c("lyra-snimok").as_ptr(), 4, &mut snimok as *mut i64 as *mut c_void);
        if r == 0 {
            vysl.snimok_pri_konci = snimok;
        }
        let cas_konca = hodnoty["time-pos"].d().unwrap();
        assert!(
            cas_konca > ocakavane_trvanie - 0.35 && cas_konca <= ocakavane_trvanie + 0.01,
            "čas na konci {cas_konca}"
        );
        assert!(
            t0.elapsed() > Duration::from_secs_f64(ocakavane_trvanie * 0.4),
            "prehrávanie v reálnom čase"
        );

        // znova od začiatku (Player.play pri completed): seek 0 absolute, playlist-pos=0, pause=no
        posli_prikaz(&["seek", "0.0000", "absolute"], &mut ud, &mut cakajuce, "seek 0");
        nastav_cislo("playlist-pos", 0, &mut ud, &mut cakajuce);
        nastav_priznak("pause", false, &mut ud, &mut cakajuce);
        cakaj!(
            |v: &HashMap<String, V>| v.get("eof-reached") == Some(&V::B(false))
                && v.get("pause") == Some(&V::B(false))
                && v.get("time-pos").and_then(V::d).is_some_and(|t| t > 0.1 && t < 1.0),
            5.0,
            "znova od začiatku"
        );

        // Player.stop / dispose
        posli_prikaz(&["stop"], &mut ud, &mut cakajuce, "stop");
        posli_prikaz(&["playlist-clear"], &mut ud, &mut cakajuce, "playlist-clear");
        posli_prikaz(&["playlist-play-index", "none"], &mut ud, &mut cakajuce, "playlist-play-index");
        cakaj!(|v: &HashMap<String, V>| v.get("idle-active") == Some(&V::B(true)), 5.0, "nečinnosť po stop");
        cakaj!(|_: &HashMap<String, V>| true, 1.0, "posledné odpovede");
        let koniec = Instant::now() + Duration::from_secs(2);
        while odpovede.len() < cakajuce.len() && Instant::now() < koniec {
            cakaj!(|_: &HashMap<String, V>| true, 1.0, "odpovede");
        }
        for (k, co) in &cakajuce {
            assert!(odpovede.contains_key(k), "chýba odpoveď na {co} ({k})");
        }
        assert_eq!(odpovede.len(), cakajuce.len(), "odpovede navyše");
        // chyby v odpovediach: len voľby, ktoré libmpv nepozná (aj mpv ich odmietne) – žiadna iná
        for (k, e) in &odpovede {
            assert_eq!(*e, 0, "odpoveď {} ({k}) s chybou {e}", cakajuce[k]);
        }
        assert!(
            haky.iter().any(|x| x == "on_load") && haky.iter().any(|x| x == "on_unload"),
            "háčiky {haky:?}"
        );
        vysl.odpovedi = odpovede.len();
        vysl.aktualizacii = *aktualizacia.0.lock().unwrap();
        vysl.budeni = *budenie.pocet.lock().unwrap();

        (api.render_context_set_update_callback)(ctx, None, std::ptr::null_mut());
        (api.render_context_free)(ctx);
        (api.set_wakeup_callback)(h, None, std::ptr::null_mut());
        (api.terminate_destroy)(h);
    }
    vysl
}

/// Farby pruhov skúšobného obrazu (R, G, B) – 100 % pruhy.
pub const PRUHY: [[u8; 3]; 8] = [
    [255, 255, 255],
    [255, 255, 0],
    [0, 255, 255],
    [0, 255, 0],
    [255, 0, 255],
    [255, 0, 0],
    [0, 0, 255],
    [0, 0, 0],
];

/// Porovná pruhy s očakávanými (±tolerancia na zložku).
pub fn over_pruhy(pruhy: &[[u8; 3]], tolerancia: i32) {
    assert_eq!(pruhy.len(), 8, "{pruhy:?}");
    for (i, (p, o)) in pruhy.iter().zip(PRUHY.iter()).enumerate() {
        for k in 0..3 {
            assert!((p[k] as i32 - o[k] as i32).abs() <= tolerancia, "pruh {i}: {p:?} namiesto {o:?}");
        }
    }
}

/// Riadok výsledku pre CI.
pub fn riadok(meno: &str, v: &Vysledok) -> String {
    format!(
        "LYRA_VYSLEDOK {meno} trvanie_s={:.3} cas_po_posune_s={:.3} snimok={} nakreslenych={} aktualizacii={} \
         video_out_najviac_ms={:.2} odpovedi={} budeni={}",
        v.trvanie,
        v.cas_po_posune,
        v.snimok_pri_konci,
        v.nakreslenych,
        v.aktualizacii,
        v.najdlhsie_video_out_ms,
        v.odpovedi,
        v.budeni
    )
}

// ------------------------------------------------------------------------------------------- titulky

/// Skúšobné titulky SRT (časy na osi `time-pos` skúšobného súboru 3 s).
pub const SRT: &str = "1\r\n00:00:00,500 --> 00:00:01,500\r\nPrvý <i>titulok</i>\r\n\r\n\
2\r\n00:00:02,000 --> 00:00:02,800\r\nDruhý\r\nriadok\r\n";

/// Výsledok skúšky titulkov.
#[derive(Debug, Default, Clone)]
pub struct VysledokTitulkov {
    /// zmenené body v dolnej a hornej polovici rámca medzi kreslením s titulkom a bez neho
    pub zmenenych_dole: usize,
    pub zmenenych_hore: usize,
    /// udalosti PROPERTY_CHANGE pre sub-text (hodnoty v poradí)
    pub udalosti_sub_text: Vec<String>,
}

/// Titulky cez rozhranie C: `sub-add` SRT → `track-list` s externou stopou → `sid` → `sub-text` v správnom čase
/// (udalosť PROPERTY_CHANGE), `sub-start`/`sub-end`, kreslenie titulku do snímky (body v dolnej časti),
/// `sub-visibility`, `sub-remove`, `sub-seek` ako čistá chyba.
pub fn postup_titulkov(api: &Api, subor: &str, srt: &str, kreslenie: &mut dyn Kreslenie) -> VysledokTitulkov {
    let mut v = VysledokTitulkov::default();
    // SAFETY: volania rozhrania podľa client.h a render.h s platnými údajmi
    unsafe {
        let h = (api.create)();
        assert!(!h.is_null());
        assert_eq!((api.set_option_string)(h, c("pause").as_ptr(), c("yes").as_ptr()), 0);
        assert_eq!((api.set_option_string)(h, c("keep-open").as_ptr(), c("yes").as_ptr()), 0);
        assert_eq!((api.initialize)(h), 0);
        assert_eq!((api.observe_property)(h, 1, c("sub-text").as_ptr(), 6), 0);
        let mut parametre = kreslenie.parametre();
        parametre.push(ParamC { typ: 0, data: std::ptr::null_mut() });
        let mut ctx: H = std::ptr::null_mut();
        assert_eq!(
            (api.render_context_create)(&mut ctx, h, parametre.as_mut_ptr()),
            0,
            "{}",
            kreslenie.popis()
        );
        let prikaz = |a: &[&str]| -> c_int {
            let cs: Vec<CString> = a.iter().map(|x| c(x)).collect();
            let mut pole: Vec<*const c_char> = cs.iter().map(|x| x.as_ptr()).collect();
            pole.push(std::ptr::null());
            (api.command)(h, pole.as_mut_ptr())
        };
        let text = |m: &str| -> Option<String> {
            let p = (api.get_property_string)(h, c(m).as_ptr());
            if p.is_null() {
                return None;
            }
            let t = CStr::from_ptr(p).to_string_lossy().into_owned();
            (api.free)(p as *mut c_void);
            Some(t)
        };
        let uzol = |m: &str| -> V {
            let mut n = UzolC { u: UzolU { int64: 0 }, format: 0 };
            let r = (api.get_property)(h, c(m).as_ptr(), 6, &mut n as *mut _ as *mut c_void);
            let x = if r == 0 { citaj_uzol(&n) } else { V::Nic };
            (api.free_node_contents)(&mut n);
            x
        };
        // udalosti: zaznamená zmeny sub-text (NODE – reťazec)
        let mut pumpa = |v: &mut VysledokTitulkov| loop {
            let e = (api.wait_event)(h, 0.0);
            if (*e).event_id == 0 {
                break;
            }
            if (*e).event_id == 22 && (*e).reply_userdata == 1 {
                let p = (*e).data as *const VlastnostC;
                if (*p).format == 6
                    && let V::T(t) = citaj_uzol((*p).data as *const UzolC)
                {
                    v.udalosti_sub_text.push(t);
                }
            }
        };
        let cakaj = |co: &str,
                     podmienka: &dyn Fn() -> bool,
                     v: &mut VysledokTitulkov,
                     pumpa: &mut dyn FnMut(&mut VysledokTitulkov)| {
            let koniec = Instant::now() + Duration::from_secs(10);
            while !podmienka() {
                pumpa(v);
                assert!(Instant::now() < koniec, "čakanie na „{co}“ vypršalo");
                std::thread::sleep(Duration::from_millis(10));
            }
            pumpa(v);
        };

        // sub-add bez súboru nejde (ako mpv)
        let titulky = Docasny::novy("titulky.srt", srt.as_bytes());
        assert!(prikaz(&["sub-add", &titulky.cesta()]) < 0, "sub-add bez súboru");
        assert_eq!(prikaz(&["loadfile", subor]), 0);
        cakaj(
            "track-list",
            &|| matches!(uzol("track-list"), V::Pole(p) if !p.is_empty()),
            &mut v,
            &mut pumpa,
        );
        assert_eq!(prikaz(&["sub-add", &titulky.cesta(), "select", "Slovenčina", "slk"]), 0, "sub-add");
        let V::Pole(stopy) = uzol("track-list") else { panic!("track-list") };
        let ext: Vec<&V> = stopy.iter().filter(|s| s.k("type") == Some(&V::T("sub".into()))).collect();
        assert_eq!(ext.len(), 1, "{stopy:?}");
        let s = ext[0];
        assert_eq!(s.k("external"), Some(&V::B(true)));
        assert_eq!(s.k("selected"), Some(&V::B(true)));
        assert_eq!(s.k("title"), Some(&V::T("Slovenčina".into())));
        assert_eq!(s.k("lang"), Some(&V::T("slk".into())));
        assert_eq!(s.k("codec"), Some(&V::T("subrip".into())));
        let Some(V::I(id)) = s.k("id") else { panic!("id") };
        assert_eq!(text("sid").as_deref(), Some(id.to_string().as_str()), "sub-add select nastaví sid");
        assert!(matches!(uzol("current-tracks").k("sub"), Some(t) if t.k("id") == Some(&V::I(*id))));
        // memory:// (WebVTT) s príznakom auto: stopa pribudne, výber ostane; sub-remove <id> ju odstráni
        let vtt = "memory://WEBVTT\n\n00:00.000 --> 00:05.000\nZ pamäte\n";
        assert_eq!(prikaz(&["sub-add", vtt, "auto"]), 0, "sub-add memory://");
        let V::Pole(stopy) = uzol("track-list") else { panic!("track-list") };
        let druha = stopy.iter().find(|s| s.k("codec") == Some(&V::T("webvtt".into()))).expect("webvtt");
        assert_eq!(druha.k("selected"), Some(&V::B(false)));
        let Some(V::I(id2)) = druha.k("id") else { panic!("id2") };
        assert_eq!(*id2, id + 1);
        assert_eq!(text("sid").as_deref(), Some(id.to_string().as_str()));
        assert_eq!(prikaz(&["sub-remove", &id2.to_string()]), 0);
        assert!(prikaz(&["sub-remove", "99"]) < 0, "sub-remove neexistujúcej stopy");

        // posun v pauze: sub-text podľa času (time-pos 1,0 s → prvý titulok)
        let na_case = |t: f64| {
            (text("time-pos").and_then(|x| x.parse::<f64>().ok())).is_some_and(|x| (x - t).abs() < 0.06)
        };
        assert_eq!(prikaz(&["seek", "1.0", "absolute", "exact"]), 0);
        cakaj("time-pos 1,0", &|| na_case(1.0), &mut v, &mut pumpa);
        cakaj("sub-text", &|| text("sub-text").as_deref() == Some("Prvý titulok"), &mut v, &mut pumpa);
        assert!(
            v.udalosti_sub_text.iter().any(|t| t == "Prvý titulok"),
            "udalosť sub-text: {:?}",
            v.udalosti_sub_text
        );
        assert_eq!(text("sub-start").and_then(|x| x.parse::<f64>().ok()), Some(0.5));
        assert_eq!(text("sub-end").and_then(|x| x.parse::<f64>().ok()), Some(1.5));

        // kreslenie: s titulkom a bez neho (sub-visibility) – rozdiel len v dolnej polovici
        kreslenie.kresli(api, ctx);
        let (w, hh, s_titulkom) = kreslenie.obraz();
        assert_eq!((api.set_property_string)(h, c("sub-visibility").as_ptr(), c("no").as_ptr()), 0);
        kreslenie.kresli(api, ctx);
        let (_, _, bez) = kreslenie.obraz();
        for y in 0..hh {
            for x in 0..w {
                let i = (y * w + x) * 4;
                if (0..3).any(|k| s_titulkom[i + k].abs_diff(bez[i + k]) > 40) {
                    if y >= hh / 2 { v.zmenenych_dole += 1 } else { v.zmenenych_hore += 1 }
                }
            }
        }
        assert_eq!((api.set_property_string)(h, c("sub-visibility").as_ptr(), c("yes").as_ptr()), 0);
        // sub-text ostáva aj pri sub-visibility=no (media_kit kreslí titulky sám)
        assert_eq!(text("sub-text").as_deref(), Some("Prvý titulok"));

        // medzi titulkami prázdny text, druhý titulok dva riadky; sub-delay posúva časy
        assert_eq!(prikaz(&["seek", "1.8", "absolute", "exact"]), 0);
        cakaj("time-pos 1,8", &|| na_case(1.8), &mut v, &mut pumpa);
        cakaj("prázdny sub-text", &|| text("sub-text").as_deref() == Some(""), &mut v, &mut pumpa);
        assert_eq!((api.set_property_string)(h, c("sub-delay").as_ptr(), c("0.5").as_ptr()), 0);
        cakaj("sub-delay", &|| text("sub-text").as_deref() == Some("Prvý titulok"), &mut v, &mut pumpa);
        assert_eq!((api.set_property_string)(h, c("sub-delay").as_ptr(), c("0").as_ptr()), 0);
        assert_eq!(prikaz(&["seek", "2.4", "absolute", "exact"]), 0);
        cakaj("druhý titulok", &|| text("sub-text").as_deref() == Some("Druhý\nriadok"), &mut v, &mut pumpa);

        // sid=no vypne, sid=<id> zapne; sub-seek zatiaľ čistá chyba; sub-remove odstráni stopu
        assert_eq!((api.set_property_string)(h, c("sid").as_ptr(), c("no").as_ptr()), 0);
        cakaj("sid=no", &|| text("sub-text").as_deref() == Some(""), &mut v, &mut pumpa);
        assert_eq!((api.set_property_string)(h, c("sid").as_ptr(), c(&id.to_string()).as_ptr()), 0);
        cakaj("sid=id", &|| text("sub-text").as_deref() == Some("Druhý\nriadok"), &mut v, &mut pumpa);
        assert!(prikaz(&["sub-seek", "1"]) < 0, "sub-seek");
        assert_eq!(prikaz(&["sub-remove"]), 0);
        let V::Pole(stopy) = uzol("track-list") else { panic!("track-list") };
        assert!(!stopy.iter().any(|s| s.k("type") == Some(&V::T("sub".into()))), "{stopy:?}");
        cakaj("po sub-remove", &|| text("sub-text").as_deref() == Some(""), &mut v, &mut pumpa);

        (api.render_context_free)(ctx);
        (api.terminate_destroy)(h);
    }
    v
}

/// Stopa titulkov kontajnera (Matroska `S_TEXT/UTF8`, predvolená): `sid=auto` ju vyberie, `sub-text` podľa času,
/// `sid=no` vypne. Vráti `track-list`.
pub fn postup_vnutornych_titulkov(api: &Api, subor: &str) -> V {
    // SAFETY: volania rozhrania podľa client.h s platnými údajmi
    unsafe {
        let h = (api.create)();
        assert_eq!((api.set_option_string)(h, c("pause").as_ptr(), c("yes").as_ptr()), 0);
        assert_eq!((api.set_option_string)(h, c("keep-open").as_ptr(), c("yes").as_ptr()), 0);
        assert_eq!((api.initialize)(h), 0);
        let prikaz = |a: &[&str]| -> c_int {
            let cs: Vec<CString> = a.iter().map(|x| c(x)).collect();
            let mut pole: Vec<*const c_char> = cs.iter().map(|x| x.as_ptr()).collect();
            pole.push(std::ptr::null());
            (api.command)(h, pole.as_mut_ptr())
        };
        let text = |m: &str| -> Option<String> {
            let p = (api.get_property_string)(h, c(m).as_ptr());
            if p.is_null() {
                return None;
            }
            let t = CStr::from_ptr(p).to_string_lossy().into_owned();
            (api.free)(p as *mut c_void);
            Some(t)
        };
        let uzol = |m: &str| -> V {
            let mut n = UzolC { u: UzolU { int64: 0 }, format: 0 };
            let r = (api.get_property)(h, c(m).as_ptr(), 6, &mut n as *mut _ as *mut c_void);
            let x = if r == 0 { citaj_uzol(&n) } else { V::Nic };
            (api.free_node_contents)(&mut n);
            x
        };
        let cakaj = |co: &str, podmienka: &dyn Fn() -> bool| {
            let koniec = Instant::now() + Duration::from_secs(10);
            while !podmienka() {
                while (*(api.wait_event)(h, 0.0)).event_id != 0 {}
                assert!(
                    Instant::now() < koniec,
                    "čakanie na „{co}“ vypršalo; sub-text {:?}",
                    text("sub-text")
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        assert_eq!(prikaz(&["loadfile", subor]), 0);
        let vybrana = || match uzol("track-list") {
            V::Pole(p) => p
                .iter()
                .any(|s| s.k("type") == Some(&V::T("sub".into())) && s.k("selected") == Some(&V::B(true))),
            _ => false,
        };
        cakaj("vybraná stopa titulkov", &vybrana);
        let zoznam = uzol("track-list");
        // posun do zhluku, v ktorom udalosť začína (titulok začatý v predošlom zhluku sa po posune ukáže až
        // s ďalšou udalosťou – bez „predčítania“ titulkov pred bodom posunu, ako ho robí mpv)
        assert_eq!(prikaz(&["seek", "0.8", "absolute", "exact"]), 0);
        cakaj("vnútorný titulok", &|| text("sub-text").as_deref() == Some("Vnútorný titulok"));
        assert_eq!(prikaz(&["seek", "2.2", "absolute", "exact"]), 0);
        cakaj("druhý vnútorný", &|| text("sub-text").as_deref() == Some("Druhý"));
        assert_eq!((api.set_property_string)(h, c("sid").as_ptr(), c("no").as_ptr()), 0);
        cakaj("sid=no", &|| text("sub-text").as_deref() == Some(""));
        assert_eq!((api.set_property_string)(h, c("sid").as_ptr(), c("1").as_ptr()), 0);
        cakaj("sid=1", &|| text("sub-text").as_deref() == Some("Druhý"));
        (api.terminate_destroy)(h);
        zoznam
    }
}

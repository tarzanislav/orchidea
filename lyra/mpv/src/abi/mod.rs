//! **Rozhranie C (ABI) knižnice `libmpv.so.2`** – jediné miesto balíka s nebezpečným kódom.
//!
//! Funkcie a štruktúry podľa verejnej dokumentácie mpv (`include/mpv/client.h`, `render.h`, `render_gl.h`,
//! API 2.x) a inventára media_kit (#23): 54 exportovaných funkcií `mpv_*` bez verzií symbolov (ako libmpv
//! z Debianu); rozloženia `#[repr(C)]` overujú skúšky `size_of`/`offset_of` pre 64-bit (aarch64, x86-64) aj
//! 32-bit ARM. Nepoužívané funkcie vracajú `MPV_ERROR_NOT_IMPLEMENTED` alebo bezpečnú predvolenú hodnotu.
//!
//! Zásady: každý ukazovateľ od aplikácie sa kontroluje na NULL, reťazce sa čítajú ako UTF-8 (neplatné bajty sa
//! nahradia), uzly do hĺbky 64; pamäť pre aplikáciu je z `malloc` (uvoľní ju `mpv_free`/`mpv_free_node_contents`);
//! panika v Ruste sa nikdy nedostane do C (vráti sa chyba). Logika je v bezpečných moduloch ([`crate::klient`],
//! [`crate::prehravac`], [`crate::kreslenie`]).

#![allow(unsafe_code)]
#![allow(non_camel_case_types)]

pub mod ffmpeg;
pub mod sys;

use crate::hodnota::{Chyba, Format, Hodnota, popis_chyby};
use crate::klient::{Klient, Spatne, Udalost, meno_udalosti, zamkni};
use crate::kreslenie::KontextKreslenia;
use crate::prikazy::argumenty_z_uzla;
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_ulong, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

// ------------------------------------------------------------------------------------------- štruktúry (client.h)

/// `mpv_node.u`
#[repr(C)]
#[derive(Clone, Copy)]
pub union mpv_node_u {
    pub string: *mut c_char,
    pub flag: c_int,
    pub int64: i64,
    pub double_: c_double,
    pub list: *mut mpv_node_list,
    pub ba: *mut mpv_byte_array,
}

impl std::fmt::Debug for mpv_node_u {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // SAFETY: čítanie 8 bajtov únie ako čísla je vždy dovolené (všetky polia sú obyčajné hodnoty)
        write!(f, "mpv_node_u({:#x})", unsafe { self.int64 })
    }
}

/// `mpv_node`
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct mpv_node {
    pub u: mpv_node_u,
    pub format: c_int,
}

/// `mpv_node_list`
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct mpv_node_list {
    pub num: c_int,
    pub values: *mut mpv_node,
    pub keys: *mut *mut c_char,
}

/// `mpv_byte_array`
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct mpv_byte_array {
    pub data: *mut c_void,
    pub size: usize,
}

/// `mpv_event`
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct mpv_event {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

/// `mpv_event_property`
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct mpv_event_property {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

/// `mpv_event_log_message`
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct mpv_event_log_message {
    pub prefix: *const c_char,
    pub level: *const c_char,
    pub text: *const c_char,
    pub log_level: c_int,
}

/// `mpv_event_start_file`
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct mpv_event_start_file {
    pub playlist_entry_id: i64,
}

/// `mpv_event_end_file`
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct mpv_event_end_file {
    pub reason: c_int,
    pub error: c_int,
    pub playlist_entry_id: i64,
    pub playlist_insert_id: i64,
    pub playlist_insert_num_entries: c_int,
}

/// `mpv_event_hook`
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct mpv_event_hook {
    pub name: *const c_char,
    pub id: u64,
}

/// `mpv_event_command`
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct mpv_event_command {
    pub result: mpv_node,
}

/// `mpv_event_client_message`
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct mpv_event_client_message {
    pub num_args: c_int,
    pub args: *mut *const c_char,
}

// ------------------------------------------------------------------------------------- štruktúry (render.h, render_gl.h)

/// `mpv_render_param`
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct mpv_render_param {
    pub type_: c_int,
    pub data: *mut c_void,
}

/// `mpv_opengl_init_params`
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct mpv_opengl_init_params {
    pub get_proc_address: Option<unsafe extern "C" fn(ctx: *mut c_void, name: *const c_char) -> *mut c_void>,
    pub get_proc_address_ctx: *mut c_void,
}

/// `mpv_opengl_fbo`
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct mpv_opengl_fbo {
    pub fbo: c_int,
    pub w: c_int,
    pub h: c_int,
    pub internal_format: c_int,
}

/// `mpv_render_frame_info`
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct mpv_render_frame_info {
    pub flags: u64,
    pub target_time: i64,
}

// čísla z render.h
const PARAM_INVALID: c_int = 0;
const PARAM_API_TYPE: c_int = 1;
const PARAM_OPENGL_INIT_PARAMS: c_int = 2;
const PARAM_OPENGL_FBO: c_int = 3;
const PARAM_FLIP_Y: c_int = 4;
const PARAM_X11_DISPLAY: c_int = 8;
const PARAM_WL_DISPLAY: c_int = 9;
const PARAM_SKIP_RENDERING: c_int = 13;
const PARAM_SW_SIZE: c_int = 17;
const PARAM_SW_FORMAT: c_int = 18;
const PARAM_SW_STRIDE: c_int = 19;
const PARAM_SW_POINTER: c_int = 20;
/// `MPV_RENDER_UPDATE_FRAME`
const AKTUALIZACIA_SNIMKY: u64 = 1;

const MPV_ERROR_INVALID_PARAMETER: c_int = -4;
const MPV_ERROR_NOT_IMPLEMENTED: c_int = -19;

// ------------------------------------------------------------------------------------------- nepriehľadné typy

/// Rukoväť (`mpv_handle`) – pre aplikáciu nepriehľadná.
#[derive(Debug)]
pub struct Rukovat {
    klient: Arc<Klient>,
    slot: Mutex<SlotUdalosti>,
}

/// Vykresľovací kontext (`mpv_render_context`) – pre aplikáciu nepriehľadný.
#[derive(Debug)]
pub struct Kontext {
    kontext: KontextKreslenia,
}

/// Posledná udalosť vrátená z `mpv_wait_event` a pamäť jej údajov (platí do ďalšieho volania).
#[derive(Debug)]
struct SlotUdalosti {
    udalost: Box<mpv_event>,
    rust: Option<Udalost>,
    pamat: Vec<*mut c_void>,
    uzly: Vec<*mut mpv_node>,
}

// SAFETY: ukazovatele v slote patria len slotu (pamäť z malloc) a pristupuje sa k nim pod zámkom rukoväte.
unsafe impl Send for SlotUdalosti {}

impl SlotUdalosti {
    fn uvolni(&mut self) {
        // SAFETY: uzly a bloky vytvoril tento slot (malloc), každý sa uvoľní raz
        unsafe {
            for n in self.uzly.drain(..) {
                uvolni_uzol(n);
            }
            for p in self.pamat.drain(..) {
                sys::free(p);
            }
        }
        *self.udalost = mpv_event { event_id: 0, error: 0, reply_userdata: 0, data: std::ptr::null_mut() };
        self.rust = None;
    }
}

impl Drop for SlotUdalosti {
    fn drop(&mut self) {
        self.uvolni();
    }
}

/// Ukazovateľ od aplikácie, ktorý sa smie preniesť do iného vlákna (aplikácia zaručuje platnosť – client.h).
#[derive(Clone, Copy)]
struct Ukazovatel(*mut c_void);
// SAFETY: hodnotu len odovzdávame späť aplikácii v jej spätnom volaní
unsafe impl Send for Ukazovatel {}
// SAFETY: ako vyššie
unsafe impl Sync for Ukazovatel {}
impl Ukazovatel {
    fn p(self) -> *mut c_void {
        self.0
    }
}

/// Spätné volanie aplikácie `void (*cb)(void *d)` ako bezpečná uzávera.
fn spatne(cb: Option<unsafe extern "C" fn(*mut c_void)>, d: *mut c_void) -> Option<Spatne> {
    let f = cb?;
    let d = Ukazovatel(d);
    // SAFETY: aplikácia zaručuje, že cb s d sa dá volať z ľubovoľného vlákna, kým ho nezruší (client.h, render.h)
    Some(Box::new(move || unsafe { f(d.p()) }))
}

/// Panika v Ruste sa nesmie dostať do C – vráti sa náhradná hodnota.
fn chran<R>(nahrada: R, f: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(nahrada)
}

fn kod(r: Result<(), Chyba>) -> c_int {
    r.err().map_or(0, Chyba::kod)
}

// ------------------------------------------------------------------------------------------- pomôcky pamäte

/// Reťazec od aplikácie (NULL → `None`).
unsafe fn text<'a>(p: *const c_char) -> Option<std::borrow::Cow<'a, str>> {
    if p.is_null() {
        return None;
    }
    // SAFETY: aplikácia dáva reťazec ukončený nulou (client.h)
    Some(unsafe { CStr::from_ptr(p) }.to_string_lossy())
}

/// Kópia reťazca pre aplikáciu (malloc; nuly v texte sa vynechajú).
fn c_text(t: &str) -> *mut c_char {
    let b: Vec<u8> = t.bytes().filter(|&b| b != 0).collect();
    // SAFETY: malloc s dĺžkou + 1, zápis presne do nej
    unsafe {
        let p = sys::malloc(b.len() + 1) as *mut u8;
        if p.is_null() {
            return std::ptr::null_mut();
        }
        std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
        *p.add(b.len()) = 0;
        p as *mut c_char
    }
}

/// Zapíše hodnotu do uzla `n` (deti z malloc/calloc – uvoľní ich `uvolni_uzol`).
unsafe fn zapis_uzol(h: &Hodnota, n: *mut mpv_node) {
    // SAFETY: n ukazuje na zapisovateľný mpv_node; alokácie sa kontrolujú na NULL
    unsafe {
        (*n).u.int64 = 0;
        (*n).format = Format::Nic as c_int;
        match h {
            Hodnota::Nic => {}
            Hodnota::Text(t) => {
                let s = c_text(t);
                if !s.is_null() {
                    (*n).u.string = s;
                    (*n).format = Format::Text as c_int;
                }
            }
            Hodnota::Priznak(b) => {
                (*n).u.flag = c_int::from(*b);
                (*n).format = Format::Priznak as c_int;
            }
            Hodnota::Cislo(i) => {
                (*n).u.int64 = *i;
                (*n).format = Format::Cislo as c_int;
            }
            Hodnota::Desatinne(x) => {
                (*n).u.double_ = *x;
                (*n).format = Format::Desatinne as c_int;
            }
            Hodnota::Pole(_) | Hodnota::Mapa(_) => {
                let (prvky, kluce): (Vec<&Hodnota>, Option<Vec<&str>>) = match h {
                    Hodnota::Pole(p) => (p.iter().collect(), None),
                    Hodnota::Mapa(m) => (
                        m.iter().map(|(_, v)| v).collect(),
                        Some(m.iter().map(|(k, _)| k.as_str()).collect()),
                    ),
                    _ => return,
                };
                let l = sys::calloc(1, size_of::<mpv_node_list>()) as *mut mpv_node_list;
                if l.is_null() {
                    return;
                }
                // aj prázdny zoznam má platné pole (media_kit číta u.list bez kontroly – inventár §7 bod 7)
                let hodnoty = sys::calloc(prvky.len().max(1), size_of::<mpv_node>()) as *mut mpv_node;
                if hodnoty.is_null() {
                    sys::free(l as *mut c_void);
                    return;
                }
                (*l).values = hodnoty;
                (*l).num = prvky.len() as c_int;
                for (i, v) in prvky.iter().enumerate() {
                    zapis_uzol(v, hodnoty.add(i));
                }
                if let Some(k) = kluce {
                    let pk = sys::calloc(k.len().max(1), size_of::<*mut c_char>()) as *mut *mut c_char;
                    (*l).keys = pk;
                    if !pk.is_null() {
                        for (i, k) in k.iter().enumerate() {
                            *pk.add(i) = c_text(k);
                        }
                    }
                    (*n).format = Format::MapaUzlov as c_int;
                } else {
                    (*n).format = Format::PoleUzlov as c_int;
                }
                (*n).u.list = l;
            }
            Hodnota::Bajty(b) => {
                let ba = sys::calloc(1, size_of::<mpv_byte_array>()) as *mut mpv_byte_array;
                if ba.is_null() {
                    return;
                }
                let d = sys::malloc(b.len().max(1));
                if d.is_null() {
                    sys::free(ba as *mut c_void);
                    return;
                }
                std::ptr::copy_nonoverlapping(b.as_ptr(), d as *mut u8, b.len());
                (*ba).data = d;
                (*ba).size = b.len();
                (*n).u.ba = ba;
                (*n).format = Format::Bajty as c_int;
            }
        }
    }
}

/// Uvoľní obsah uzla vytvoreného `zapis_uzol` (nie uzol samotný) a nastaví formát NONE.
unsafe fn uvolni_uzol(n: *mut mpv_node) {
    if n.is_null() {
        return;
    }
    // SAFETY: obsah vytvoril zapis_uzol (malloc/calloc), uvoľní sa raz
    unsafe {
        match (*n).format {
            1 | 2 => sys::free((*n).u.string as *mut c_void),
            7 | 8 => {
                let l = (*n).u.list;
                if !l.is_null() {
                    for i in 0..(*l).num.max(0) as usize {
                        if !(*l).values.is_null() {
                            uvolni_uzol((*l).values.add(i));
                        }
                        if !(*l).keys.is_null() {
                            sys::free(*(*l).keys.add(i) as *mut c_void);
                        }
                    }
                    sys::free((*l).values as *mut c_void);
                    sys::free((*l).keys as *mut c_void);
                    sys::free(l as *mut c_void);
                }
            }
            9 => {
                let ba = (*n).u.ba;
                if !ba.is_null() {
                    sys::free((*ba).data);
                    sys::free(ba as *mut c_void);
                }
            }
            _ => {}
        }
        (*n).u.int64 = 0;
        (*n).format = 0;
    }
}

/// Prečíta uzol od aplikácie (do hĺbky 64, najviac milión prvkov v zozname).
unsafe fn citaj_uzol(n: *const mpv_node, hlbka: u32) -> Result<Hodnota, Chyba> {
    if n.is_null() || hlbka > 64 {
        return Err(Chyba::ZlyParameter);
    }
    // SAFETY: n je platný uzol podľa client.h; zoznamy majú `num` prvkov
    unsafe {
        let u = (*n).u;
        Ok(match (*n).format {
            0 => Hodnota::Nic,
            1 | 2 => Hodnota::Text(text(u.string).ok_or(Chyba::ZlyParameter)?.into_owned()),
            3 => Hodnota::Priznak(u.flag != 0),
            4 => Hodnota::Cislo(u.int64),
            5 => Hodnota::Desatinne(u.double_),
            7 | 8 => {
                let l = u.list;
                if l.is_null() {
                    return Err(Chyba::ZlyParameter);
                }
                let num = (*l).num;
                if !(0..=1_000_000).contains(&num) || (num > 0 && (*l).values.is_null()) {
                    return Err(Chyba::ZlyParameter);
                }
                let mut v = Vec::with_capacity(num as usize);
                for i in 0..num as usize {
                    v.push(citaj_uzol((*l).values.add(i), hlbka + 1)?);
                }
                if (*n).format == 7 {
                    Hodnota::Pole(v)
                } else {
                    if num > 0 && (*l).keys.is_null() {
                        return Err(Chyba::ZlyParameter);
                    }
                    let mut m = Vec::with_capacity(v.len());
                    for (i, h) in v.into_iter().enumerate() {
                        m.push((text(*(*l).keys.add(i)).ok_or(Chyba::ZlyParameter)?.into_owned(), h));
                    }
                    Hodnota::Mapa(m)
                }
            }
            9 => {
                let ba = u.ba;
                if ba.is_null() || ((*ba).size > 0 && (*ba).data.is_null()) || (*ba).size > 1 << 30 {
                    return Err(Chyba::ZlyParameter);
                }
                Hodnota::Bajty(std::slice::from_raw_parts((*ba).data as *const u8, (*ba).size).to_vec())
            }
            _ => return Err(Chyba::ZlyParameter),
        })
    }
}

/// Údaje od aplikácie podľa formátu (`mpv_set_property`, `mpv_set_option`).
unsafe fn citaj_data(format: c_int, data: *const c_void) -> Result<Hodnota, Chyba> {
    if data.is_null() {
        return Err(Chyba::ZlyParameter);
    }
    // SAFETY: data ukazujú na hodnotu daného formátu (client.h); čísla sa čítajú bez predpokladu zarovnania
    unsafe {
        match Format::z_cisla(format) {
            Some(Format::Text | Format::OsdText) => {
                let s = *(data as *const *const c_char);
                Ok(Hodnota::Text(text(s).ok_or(Chyba::ZlyParameter)?.into_owned()))
            }
            // príznak: media_kit dáva ukazovateľ na 1-bajtový Bool, mpv číta int (inventár §7 bod 5) – rozhoduje
            // len najnižší bajt (malokoncové; správne pre int 0/1 aj bool)
            #[cfg(target_endian = "little")]
            Some(Format::Priznak) => Ok(Hodnota::Priznak(*(data as *const u8) != 0)),
            #[cfg(target_endian = "big")]
            Some(Format::Priznak) => Ok(Hodnota::Priznak((data as *const c_int).read_unaligned() != 0)),
            Some(Format::Cislo) => Ok(Hodnota::Cislo((data as *const i64).read_unaligned())),
            Some(Format::Desatinne) => Ok(Hodnota::Desatinne((data as *const f64).read_unaligned())),
            Some(Format::Uzol) => citaj_uzol(data as *const mpv_node, 0),
            _ => Err(Chyba::FormatVlastnosti),
        }
    }
}

/// Zapíše hodnotu (už vo formáte `format`) do pamäte aplikácie (`mpv_get_property`).
unsafe fn zapis_data(h: &Hodnota, format: Format, data: *mut c_void) {
    // SAFETY: data ukazujú na miesto pre hodnotu daného formátu (client.h)
    unsafe {
        match (format, h) {
            (Format::Text | Format::OsdText, Hodnota::Text(t)) => *(data as *mut *mut c_char) = c_text(t),
            (Format::Priznak, Hodnota::Priznak(b)) => (data as *mut c_int).write_unaligned(c_int::from(*b)),
            (Format::Cislo, Hodnota::Cislo(i)) => (data as *mut i64).write_unaligned(*i),
            (Format::Desatinne, Hodnota::Desatinne(x)) => (data as *mut f64).write_unaligned(*x),
            (Format::Uzol, h) => zapis_uzol(h, data as *mut mpv_node),
            _ => {}
        }
    }
}

/// Rukoväť od aplikácie.
unsafe fn rukovat<'a>(h: *mut Rukovat) -> Option<&'a Rukovat> {
    // SAFETY: aplikácia dáva rukoväť z mpv_create, platnú do mpv_terminate_destroy (client.h)
    unsafe { h.as_ref() }
}

/// Pole argumentov `const char**` zakončené NULL (najviac 4096 – poistka).
unsafe fn argumenty(a: *const *const c_char) -> Result<Vec<String>, Chyba> {
    if a.is_null() {
        return Err(Chyba::ZlyParameter);
    }
    let mut v = Vec::new();
    // SAFETY: pole je zakončené NULL (client.h)
    unsafe {
        for i in 0..4096 {
            let p = *a.add(i);
            if p.is_null() {
                return Ok(v);
            }
            v.push(text(p).ok_or(Chyba::ZlyParameter)?.into_owned());
        }
    }
    Err(Chyba::ZlyParameter)
}

// ------------------------------------------------------------------------------------------- udalosti do C

/// Statická prázdna udalosť (rukoväť NULL – `mpv_wait_event` nikdy nevracia NULL).
struct PrazdnaUdalost(mpv_event);
// SAFETY: len na čítanie, bez ukazovateľov
unsafe impl Sync for PrazdnaUdalost {}
static PRAZDNA: PrazdnaUdalost =
    PrazdnaUdalost(mpv_event { event_id: 0, error: 0, reply_userdata: 0, data: std::ptr::null_mut() });

impl SlotUdalosti {
    fn alokuj<T>(&mut self, h: T) -> *mut T {
        // SAFETY: malloc veľkosti T, zápis hodnoty; uvoľní sa pri ďalšej udalosti
        unsafe {
            let p = sys::malloc(size_of::<T>().max(1)) as *mut T;
            if !p.is_null() {
                p.write(h);
                self.pamat.push(p as *mut c_void);
            }
            p
        }
    }

    fn text(&mut self, t: &str) -> *mut c_char {
        let p = c_text(t);
        if !p.is_null() {
            self.pamat.push(p as *mut c_void);
        }
        p
    }

    /// Údaje vlastnosti v udalosti podľa formátu (STRING → `char**`, FLAG → `int*`, … NODE → `mpv_node*`).
    fn data_vlastnosti(&mut self, f: Format, h: &Option<Hodnota>) -> *mut c_void {
        let Some(h) = h else { return std::ptr::null_mut() };
        match (f, h) {
            (Format::Text | Format::OsdText, Hodnota::Text(t)) => {
                let s = self.text(t);
                self.alokuj(s) as *mut c_void
            }
            (Format::Priznak, Hodnota::Priznak(b)) => self.alokuj(c_int::from(*b)) as *mut c_void,
            (Format::Cislo, Hodnota::Cislo(i)) => self.alokuj(*i) as *mut c_void,
            (Format::Desatinne, Hodnota::Desatinne(x)) => self.alokuj(*x) as *mut c_void,
            (Format::Uzol, h) => {
                let n = self.alokuj(mpv_node { u: mpv_node_u { int64: 0 }, format: 0 });
                if !n.is_null() {
                    // SAFETY: n je nový uzol tohto slotu
                    unsafe { zapis_uzol(h, n) };
                    self.uzly.push(n);
                }
                n as *mut c_void
            }
            _ => std::ptr::null_mut(),
        }
    }

    /// Vyplní slot udalosťou (pamäť platí do ďalšieho `mpv_wait_event`).
    fn napln(&mut self, u: Udalost) {
        self.uvolni();
        let mut e = mpv_event { event_id: u.id(), error: 0, reply_userdata: 0, data: std::ptr::null_mut() };
        match &u {
            Udalost::Zaznam { prefix, uroven, text } => {
                let m = mpv_event_log_message {
                    prefix: self.text(prefix),
                    level: self.text(uroven.meno()),
                    text: self.text(text),
                    log_level: *uroven as c_int,
                };
                e.data = self.alokuj(m) as *mut c_void;
            }
            Udalost::OdpovedCitania { ud, chyba, meno, format, hodnota } => {
                e.reply_userdata = *ud;
                e.error = *chyba;
                let data = self.data_vlastnosti(*format, hodnota);
                let format = if data.is_null() { 0 } else { *format as c_int };
                let p = mpv_event_property { name: self.text(meno), format, data };
                e.data = self.alokuj(p) as *mut c_void;
            }
            Udalost::ZmenaVlastnosti { ud, meno, format, hodnota } => {
                e.reply_userdata = *ud;
                let data = self.data_vlastnosti(*format, hodnota);
                let format = if data.is_null() { 0 } else { *format as c_int };
                let p = mpv_event_property { name: self.text(meno), format, data };
                e.data = self.alokuj(p) as *mut c_void;
            }
            Udalost::OdpovedZapisu { ud, chyba } => {
                e.reply_userdata = *ud;
                e.error = *chyba;
            }
            Udalost::OdpovedPrikazu { ud, chyba, vysledok } => {
                e.reply_userdata = *ud;
                e.error = *chyba;
                let c = self
                    .alokuj(mpv_event_command { result: mpv_node { u: mpv_node_u { int64: 0 }, format: 0 } });
                if !c.is_null() {
                    // SAFETY: c je nová štruktúra tohto slotu; výsledok je jej prvé pole
                    unsafe {
                        let n = std::ptr::addr_of_mut!((*c).result);
                        zapis_uzol(vysledok, n);
                        self.uzly.push(n);
                    }
                }
                e.data = c as *mut c_void;
            }
            Udalost::ZaciatokSuboru { id } => {
                e.data = self.alokuj(mpv_event_start_file { playlist_entry_id: *id }) as *mut c_void;
            }
            Udalost::KoniecSuboru { dovod, chyba, id } => {
                let k = mpv_event_end_file {
                    reason: *dovod as c_int,
                    error: *chyba,
                    playlist_entry_id: *id,
                    playlist_insert_id: 0,
                    playlist_insert_num_entries: 0,
                };
                e.data = self.alokuj(k) as *mut c_void;
            }
            Udalost::Hak { ud, meno, id } => {
                e.reply_userdata = *ud;
                let h = mpv_event_hook { name: self.text(meno), id: *id };
                e.data = self.alokuj(h) as *mut c_void;
            }
            Udalost::SpravaKlienta { argumenty } => {
                let ptrs: Vec<*const c_char> =
                    argumenty.iter().map(|a| self.text(a) as *const c_char).collect();
                // SAFETY: pole ukazovateľov z malloc, uvoľní sa so slotom
                let pole = unsafe {
                    sys::calloc(ptrs.len().max(1), size_of::<*const c_char>()) as *mut *const c_char
                };
                if !pole.is_null() {
                    self.pamat.push(pole as *mut c_void);
                    // SAFETY: pole má miesto pre ptrs.len() ukazovateľov
                    unsafe { std::ptr::copy_nonoverlapping(ptrs.as_ptr(), pole, ptrs.len()) };
                }
                let m = mpv_event_client_message { num_args: ptrs.len() as c_int, args: pole };
                e.data = self.alokuj(m) as *mut c_void;
            }
            _ => {}
        }
        *self.udalost = e;
        self.rust = Some(u);
    }
}

/// Udalosť ako uzol (`mpv_event_to_node`).
fn udalost_na_uzol(id: i32, error: i32, ud: u64, u: Option<&Udalost>) -> Hodnota {
    let meno = meno_udalosti(id).map_or("unknown".into(), |m| m.to_string_lossy().into_owned());
    let mut m = vec![("event".to_string(), Hodnota::Text(meno))];
    if ud != 0 || matches!(id, 3 | 4 | 5 | 22 | 25) {
        m.push(("reply_userdata".into(), Hodnota::Cislo(ud as i64)));
    }
    if error < 0 {
        m.push(("error".into(), Hodnota::Text(popis_chyby(error).to_string_lossy().into_owned())));
    }
    match u {
        Some(Udalost::ZmenaVlastnosti { meno, hodnota, .. })
        | Some(Udalost::OdpovedCitania { meno, hodnota, .. }) => {
            m.push(("name".into(), Hodnota::Text(meno.clone())));
            if let Some(h) = hodnota {
                m.push(("data".into(), h.clone()));
            }
        }
        Some(Udalost::Zaznam { prefix, uroven, text }) => {
            m.push(("prefix".into(), Hodnota::Text(prefix.clone())));
            m.push(("level".into(), Hodnota::text(uroven.meno())));
            m.push(("text".into(), Hodnota::Text(text.clone())));
        }
        Some(Udalost::ZaciatokSuboru { id }) => m.push(("playlist_entry_id".into(), Hodnota::Cislo(*id))),
        Some(Udalost::KoniecSuboru { dovod, chyba, id }) => {
            let d = match *dovod as i32 {
                0 => "eof",
                2 => "stop",
                3 => "quit",
                _ => "error",
            };
            m.push(("reason".into(), Hodnota::text(d)));
            m.push(("playlist_entry_id".into(), Hodnota::Cislo(*id)));
            if *chyba < 0 {
                m.push((
                    "file_error".into(),
                    Hodnota::Text(popis_chyby(*chyba).to_string_lossy().into_owned()),
                ));
            }
        }
        Some(Udalost::Hak { id, .. }) => m.push(("hook_id".into(), Hodnota::Cislo(*id as i64))),
        Some(Udalost::OdpovedPrikazu { vysledok, .. }) => m.push(("result".into(), vysledok.clone())),
        Some(Udalost::SpravaKlienta { argumenty }) => m.push((
            "args".into(),
            Hodnota::Pole(argumenty.iter().map(|a| Hodnota::Text(a.clone())).collect()),
        )),
        _ => {}
    }
    Hodnota::Mapa(m)
}

// =========================================================================================== client.h

/// `unsigned long mpv_client_api_version(void)` – 2.5 (úroveň Debianu trixie, inventár §4.4).
#[unsafe(no_mangle)]
pub extern "C" fn mpv_client_api_version() -> c_ulong {
    (2 << 16) | 5
}

/// `const char *mpv_error_string(int error)` – vždy statický reťazec.
#[unsafe(no_mangle)]
pub extern "C" fn mpv_error_string(error: c_int) -> *const c_char {
    popis_chyby(error).as_ptr()
}

/// `void mpv_free(void *data)`
///
/// # Safety
/// `data` je NULL alebo pamäť, ktorú vrátila táto knižnica (reťazec z `mpv_get_property_string` …).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_free(data: *mut c_void) {
    // SAFETY: pamäť z malloc tejto knižnice (alebo NULL – free ho ignoruje)
    unsafe { sys::free(data) }
}

/// `const char *mpv_client_name(mpv_handle *ctx)`
///
/// # Safety
/// `ctx` je rukoväť z `mpv_create` alebo NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_client_name(_ctx: *mut Rukovat) -> *const c_char {
    c"main".as_ptr()
}

/// `int64_t mpv_client_id(mpv_handle *ctx)`
///
/// # Safety
/// `ctx` je rukoväť z `mpv_create` alebo NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_client_id(_ctx: *mut Rukovat) -> i64 {
    1
}

/// `mpv_handle *mpv_create(void)`
#[unsafe(no_mangle)]
pub extern "C" fn mpv_create() -> *mut Rukovat {
    chran(std::ptr::null_mut(), || {
        let r = Rukovat {
            klient: Klient::novy(),
            slot: Mutex::new(SlotUdalosti {
                udalost: Box::new(PRAZDNA.0),
                rust: None,
                pamat: Vec::new(),
                uzly: Vec::new(),
            }),
        };
        Box::into_raw(Box::new(r))
    })
}

/// `int mpv_initialize(mpv_handle *ctx)`
///
/// # Safety
/// `ctx` je rukoväť z `mpv_create` alebo NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_initialize(ctx: *mut Rukovat) -> c_int {
    // SAFETY: rukoväť podľa zmluvy
    let Some(r) = (unsafe { rukovat(ctx) }) else { return MPV_ERROR_INVALID_PARAMETER };
    chran(Chyba::Vseobecna.kod(), || kod(r.klient.inicializuj()))
}

/// `void mpv_terminate_destroy(mpv_handle *ctx)`
///
/// # Safety
/// `ctx` je rukoväť z `mpv_create` (potom už neplatná) alebo NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_terminate_destroy(ctx: *mut Rukovat) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: rukoväť vznikla z Box::into_raw v mpv_create a ruší sa raz (client.h)
    let r = unsafe { Box::from_raw(ctx) };
    chran((), || r.klient.ukonci());
    drop(r);
}

/// `void mpv_destroy(mpv_handle *ctx)` – jediný klient, rovnako ako `mpv_terminate_destroy`.
///
/// # Safety
/// Ako [`mpv_terminate_destroy`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_destroy(ctx: *mut Rukovat) {
    // SAFETY: rovnaká zmluva
    unsafe { mpv_terminate_destroy(ctx) }
}

/// `mpv_handle *mpv_create_client(mpv_handle *ctx, const char *name)` – viac klientov LÝRA nemá (NULL = chyba).
///
/// # Safety
/// Bez požiadaviek (nič sa nečíta).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_create_client(_ctx: *mut Rukovat, _name: *const c_char) -> *mut Rukovat {
    std::ptr::null_mut()
}

/// `mpv_handle *mpv_create_weak_client(mpv_handle *ctx, const char *name)` – NULL (nepodporované).
///
/// # Safety
/// Bez požiadaviek (nič sa nečíta).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_create_weak_client(_ctx: *mut Rukovat, _name: *const c_char) -> *mut Rukovat {
    std::ptr::null_mut()
}

/// `int mpv_load_config_file(mpv_handle *ctx, const char *filename)` – riadky `meno=hodnota` (aj `--meno=…`),
/// `#` poznámka, `[časť]` sa preskočí.
///
/// # Safety
/// `ctx` platná rukoväť, `filename` reťazec ukončený nulou.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_load_config_file(ctx: *mut Rukovat, filename: *const c_char) -> c_int {
    // SAFETY: podľa zmluvy
    let (Some(r), Some(f)) = (unsafe { rukovat(ctx) }, unsafe { text(filename) }) else {
        return MPV_ERROR_INVALID_PARAMETER;
    };
    chran(Chyba::Vseobecna.kod(), || {
        let Ok(t) = std::fs::read_to_string(f.as_ref()) else { return Chyba::ChybaVolby.kod() };
        for r2 in t.lines().map(str::trim) {
            if r2.is_empty() || r2.starts_with('#') || r2.starts_with('[') {
                continue;
            }
            let r2 = r2.strip_prefix("--").unwrap_or(r2);
            let (k, v) = r2.split_once('=').unwrap_or((r2, "yes"));
            if let Err(e) = r.klient.nastav(k.trim(), Hodnota::text(v.trim().trim_matches('"'))) {
                return e.kod();
            }
        }
        0
    })
}

/// `int64_t mpv_get_time_ns(mpv_handle *ctx)`
///
/// # Safety
/// `ctx` platná rukoväť alebo NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_get_time_ns(ctx: *mut Rukovat) -> i64 {
    // SAFETY: podľa zmluvy
    unsafe { rukovat(ctx) }.map_or(0, |r| r.klient.cas_ns())
}

/// `int64_t mpv_get_time_us(mpv_handle *ctx)`
///
/// # Safety
/// `ctx` platná rukoväť alebo NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_get_time_us(ctx: *mut Rukovat) -> i64 {
    // SAFETY: podľa zmluvy
    unsafe { mpv_get_time_ns(ctx) / 1000 }
}

/// `void mpv_free_node_contents(mpv_node *node)` – aj pre uzol s formátom NONE (media_kit ho volá aj po chybe).
///
/// # Safety
/// `node` je NULL alebo uzol, ktorý vyplnila táto knižnica.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_free_node_contents(node: *mut mpv_node) {
    // SAFETY: podľa zmluvy
    unsafe { uvolni_uzol(node) }
}

/// `int mpv_set_option(mpv_handle *ctx, const char *name, mpv_format format, void *data)`
///
/// # Safety
/// `ctx` platná rukoväť, `name` reťazec, `data` hodnota formátu `format`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_set_option(
    ctx: *mut Rukovat,
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
) -> c_int {
    // SAFETY: rovnaká zmluva ako mpv_set_property
    unsafe { mpv_set_property(ctx, name, format, data) }
}

/// `int mpv_set_option_string(mpv_handle *ctx, const char *name, const char *data)`
///
/// # Safety
/// `ctx` platná rukoväť, `name` a `data` reťazce.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_set_option_string(
    ctx: *mut Rukovat,
    name: *const c_char,
    data: *const c_char,
) -> c_int {
    // SAFETY: rovnaká zmluva ako mpv_set_property_string
    unsafe { mpv_set_property_string(ctx, name, data) }
}

/// `int mpv_command(mpv_handle *ctx, const char **args)`
///
/// # Safety
/// `ctx` platná rukoväť, `args` pole reťazcov zakončené NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_command(ctx: *mut Rukovat, args: *mut *const c_char) -> c_int {
    // SAFETY: podľa zmluvy
    unsafe { mpv_command_ret(ctx, args, std::ptr::null_mut()) }
}

/// `int mpv_command_ret(mpv_handle *ctx, const char **args, mpv_node *result)`
///
/// # Safety
/// Ako [`mpv_command`]; `result` je NULL alebo zapisovateľný uzol.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_command_ret(
    ctx: *mut Rukovat,
    args: *mut *const c_char,
    result: *mut mpv_node,
) -> c_int {
    // SAFETY: podľa zmluvy
    let Some(r) = (unsafe { rukovat(ctx) }) else { return MPV_ERROR_INVALID_PARAMETER };
    chran(Chyba::Vseobecna.kod(), || {
        // SAFETY: pole argumentov podľa zmluvy
        let vysledok = unsafe { argumenty(args) }.and_then(|a| r.klient.prikaz(a));
        if !result.is_null() {
            // SAFETY: result je zapisovateľný uzol
            unsafe { zapis_uzol(vysledok.as_ref().unwrap_or(&Hodnota::Nic), result) };
        }
        vysledok.err().map_or(0, Chyba::kod)
    })
}

/// `int mpv_command_node(mpv_handle *ctx, mpv_node *args, mpv_node *result)`
///
/// # Safety
/// `ctx` platná rukoväť, `args` uzol (pole alebo mapa), `result` NULL alebo zapisovateľný uzol.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_command_node(
    ctx: *mut Rukovat,
    args: *mut mpv_node,
    result: *mut mpv_node,
) -> c_int {
    // SAFETY: podľa zmluvy
    let Some(r) = (unsafe { rukovat(ctx) }) else { return MPV_ERROR_INVALID_PARAMETER };
    chran(Chyba::Vseobecna.kod(), || {
        // SAFETY: uzol od aplikácie
        let vysledok = unsafe { citaj_uzol(args, 0) }
            .and_then(|u| argumenty_z_uzla(&u))
            .and_then(|a| r.klient.prikaz(a));
        if !result.is_null() {
            // SAFETY: result je zapisovateľný uzol
            unsafe { zapis_uzol(vysledok.as_ref().unwrap_or(&Hodnota::Nic), result) };
        }
        vysledok.err().map_or(0, Chyba::kod)
    })
}

/// `int mpv_command_string(mpv_handle *ctx, const char *args)`
///
/// # Safety
/// `ctx` platná rukoväť, `args` reťazec.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_command_string(ctx: *mut Rukovat, args: *const c_char) -> c_int {
    // SAFETY: podľa zmluvy
    let (Some(r), Some(a)) = (unsafe { rukovat(ctx) }, unsafe { text(args) }) else {
        return MPV_ERROR_INVALID_PARAMETER;
    };
    chran(Chyba::Vseobecna.kod(), || r.klient.prikaz_text(&a).err().map_or(0, Chyba::kod))
}

/// `int mpv_command_async(mpv_handle *ctx, uint64_t reply_userdata, const char **args)` – odpoveď
/// `MPV_EVENT_COMMAND_REPLY` príde presne raz.
///
/// # Safety
/// Ako [`mpv_command`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_command_async(
    ctx: *mut Rukovat,
    reply_userdata: u64,
    args: *mut *const c_char,
) -> c_int {
    // SAFETY: podľa zmluvy
    let Some(r) = (unsafe { rukovat(ctx) }) else { return MPV_ERROR_INVALID_PARAMETER };
    chran(Chyba::Vseobecna.kod(), || {
        // SAFETY: pole argumentov podľa zmluvy
        match unsafe { argumenty(args) } {
            Ok(a) if !a.is_empty() => {
                r.klient.prikaz_async(reply_userdata, a);
                0
            }
            Ok(_) => MPV_ERROR_INVALID_PARAMETER,
            Err(e) => e.kod(),
        }
    })
}

/// `int mpv_command_node_async(mpv_handle *ctx, uint64_t reply_userdata, mpv_node *args)`
///
/// # Safety
/// Ako [`mpv_command_node`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_command_node_async(
    ctx: *mut Rukovat,
    reply_userdata: u64,
    args: *mut mpv_node,
) -> c_int {
    // SAFETY: podľa zmluvy
    let Some(r) = (unsafe { rukovat(ctx) }) else { return MPV_ERROR_INVALID_PARAMETER };
    chran(Chyba::Vseobecna.kod(), || {
        // SAFETY: uzol od aplikácie
        match unsafe { citaj_uzol(args, 0) }.and_then(|u| argumenty_z_uzla(&u)) {
            Ok(a) => {
                r.klient.prikaz_async(reply_userdata, a);
                0
            }
            Err(e) => e.kod(),
        }
    })
}

/// `void mpv_abort_async_command(mpv_handle *ctx, uint64_t reply_userdata)` – príkazy LÝRY sú hotové hneď.
///
/// # Safety
/// Bez požiadaviek.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_abort_async_command(_ctx: *mut Rukovat, _reply_userdata: u64) {}

/// `int mpv_set_property(mpv_handle *ctx, const char *name, mpv_format format, void *data)`
///
/// # Safety
/// `ctx` platná rukoväť, `name` reťazec, `data` hodnota formátu `format`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_set_property(
    ctx: *mut Rukovat,
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
) -> c_int {
    // SAFETY: podľa zmluvy
    let (Some(r), Some(meno)) = (unsafe { rukovat(ctx) }, unsafe { text(name) }) else {
        return MPV_ERROR_INVALID_PARAMETER;
    };
    chran(Chyba::Vseobecna.kod(), || {
        // SAFETY: údaje podľa formátu
        match unsafe { citaj_data(format, data) } {
            Ok(h) => kod(r.klient.nastav(&meno, h)),
            Err(e) => e.kod(),
        }
    })
}

/// `int mpv_set_property_string(mpv_handle *ctx, const char *name, const char *data)`
///
/// # Safety
/// `ctx` platná rukoväť, `name` a `data` reťazce.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_set_property_string(
    ctx: *mut Rukovat,
    name: *const c_char,
    data: *const c_char,
) -> c_int {
    // SAFETY: podľa zmluvy
    let (Some(r), Some(meno), Some(d)) =
        (unsafe { rukovat(ctx) }, unsafe { text(name) }, unsafe { text(data) })
    else {
        return MPV_ERROR_INVALID_PARAMETER;
    };
    chran(Chyba::Vseobecna.kod(), || kod(r.klient.nastav(&meno, Hodnota::Text(d.into_owned()))))
}

/// `int mpv_del_property(mpv_handle *ctx, const char *name)`
///
/// # Safety
/// `ctx` platná rukoväť, `name` reťazec.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_del_property(ctx: *mut Rukovat, name: *const c_char) -> c_int {
    // SAFETY: podľa zmluvy
    let (Some(r), Some(meno)) = (unsafe { rukovat(ctx) }, unsafe { text(name) }) else {
        return MPV_ERROR_INVALID_PARAMETER;
    };
    chran(Chyba::Vseobecna.kod(), || kod(r.klient.zmaz(&meno)))
}

/// `int mpv_set_property_async(mpv_handle *ctx, uint64_t reply_userdata, const char *name, mpv_format format,
/// void *data)` – údaje sa prečítajú hneď; odpoveď `MPV_EVENT_SET_PROPERTY_REPLY` presne raz.
///
/// # Safety
/// Ako [`mpv_set_property`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_set_property_async(
    ctx: *mut Rukovat,
    reply_userdata: u64,
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
) -> c_int {
    // SAFETY: podľa zmluvy
    let (Some(r), Some(meno)) = (unsafe { rukovat(ctx) }, unsafe { text(name) }) else {
        return MPV_ERROR_INVALID_PARAMETER;
    };
    chran(Chyba::Vseobecna.kod(), || {
        // SAFETY: údaje podľa formátu
        match unsafe { citaj_data(format, data) } {
            Ok(h) => {
                r.klient.nastav_async(reply_userdata, &meno, h);
                0
            }
            Err(e) => e.kod(),
        }
    })
}

/// `int mpv_get_property(mpv_handle *ctx, const char *name, mpv_format format, void *data)` – pri chybe a formáte
/// NODE sa zapíše uzol NONE (C++ media_kit číta neinicializovaný uzol – inventár §7 bod 6).
///
/// # Safety
/// `ctx` platná rukoväť, `name` reťazec, `data` miesto pre hodnotu formátu `format`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_get_property(
    ctx: *mut Rukovat,
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
) -> c_int {
    // SAFETY: podľa zmluvy
    let (Some(r), Some(meno)) = (unsafe { rukovat(ctx) }, unsafe { text(name) }) else {
        return MPV_ERROR_INVALID_PARAMETER;
    };
    if data.is_null() {
        return MPV_ERROR_INVALID_PARAMETER;
    }
    let Some(f) = Format::z_cisla(format)
        .filter(|f| !matches!(f, Format::Nic | Format::PoleUzlov | Format::MapaUzlov | Format::Bajty))
    else {
        return Chyba::FormatVlastnosti.kod();
    };
    chran(Chyba::Vseobecna.kod(), || match r.klient.citaj_vo_formate(&meno, f) {
        Ok(h) => {
            // SAFETY: data majú miesto pre formát f
            unsafe { zapis_data(&h, f, data) };
            0
        }
        Err(e) => {
            if f == Format::Uzol {
                // SAFETY: data ukazujú na mpv_node
                unsafe { zapis_uzol(&Hodnota::Nic, data as *mut mpv_node) };
            }
            e.kod()
        }
    })
}

/// `char *mpv_get_property_string(mpv_handle *ctx, const char *name)` – NULL pri chybe; uvoľní `mpv_free`.
///
/// # Safety
/// `ctx` platná rukoväť, `name` reťazec.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_get_property_string(ctx: *mut Rukovat, name: *const c_char) -> *mut c_char {
    let mut v: *mut c_char = std::ptr::null_mut();
    // SAFETY: podľa zmluvy; v je miesto pre char*
    unsafe { mpv_get_property(ctx, name, Format::Text as c_int, &mut v as *mut *mut c_char as *mut c_void) };
    v
}

/// `char *mpv_get_property_osd_string(mpv_handle *ctx, const char *name)`
///
/// # Safety
/// Ako [`mpv_get_property_string`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_get_property_osd_string(ctx: *mut Rukovat, name: *const c_char) -> *mut c_char {
    let mut v: *mut c_char = std::ptr::null_mut();
    // SAFETY: podľa zmluvy; v je miesto pre char*
    unsafe {
        mpv_get_property(ctx, name, Format::OsdText as c_int, &mut v as *mut *mut c_char as *mut c_void)
    };
    v
}

/// `int mpv_get_property_async(mpv_handle *ctx, uint64_t reply_userdata, const char *name, mpv_format format)`
///
/// # Safety
/// `ctx` platná rukoväť, `name` reťazec.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_get_property_async(
    ctx: *mut Rukovat,
    reply_userdata: u64,
    name: *const c_char,
    format: c_int,
) -> c_int {
    // SAFETY: podľa zmluvy
    let (Some(r), Some(meno)) = (unsafe { rukovat(ctx) }, unsafe { text(name) }) else {
        return MPV_ERROR_INVALID_PARAMETER;
    };
    let Some(f) = Format::z_cisla(format) else { return Chyba::FormatVlastnosti.kod() };
    chran(Chyba::Vseobecna.kod(), || {
        r.klient.citaj_async(reply_userdata, &meno, f);
        0
    })
}

/// `int mpv_observe_property(mpv_handle *mpv, uint64_t reply_userdata, const char *name, mpv_format format)`
///
/// # Safety
/// `ctx` platná rukoväť, `name` reťazec.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_observe_property(
    ctx: *mut Rukovat,
    reply_userdata: u64,
    name: *const c_char,
    format: c_int,
) -> c_int {
    // SAFETY: podľa zmluvy
    let (Some(r), Some(meno)) = (unsafe { rukovat(ctx) }, unsafe { text(name) }) else {
        return MPV_ERROR_INVALID_PARAMETER;
    };
    let Some(f) = Format::z_cisla(format) else { return Chyba::FormatVlastnosti.kod() };
    chran(Chyba::Vseobecna.kod(), || kod(r.klient.sleduj(reply_userdata, &meno, f)))
}

/// `int mpv_unobserve_property(mpv_handle *mpv, uint64_t registered_reply_userdata)` – počet zrušených.
///
/// # Safety
/// `ctx` platná rukoväť.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_unobserve_property(ctx: *mut Rukovat, reply_userdata: u64) -> c_int {
    // SAFETY: podľa zmluvy
    let Some(r) = (unsafe { rukovat(ctx) }) else { return MPV_ERROR_INVALID_PARAMETER };
    chran(Chyba::Vseobecna.kod(), || r.klient.nesleduj(reply_userdata))
}

/// `const char *mpv_event_name(mpv_event_id event)` – NULL pre neznáme.
#[unsafe(no_mangle)]
pub extern "C" fn mpv_event_name(event: c_int) -> *const c_char {
    meno_udalosti(event).map_or(std::ptr::null(), CStr::as_ptr)
}

/// `int mpv_event_to_node(mpv_node *dst, mpv_event *src)`
///
/// # Safety
/// `dst` zapisovateľný uzol, `src` udalosť (najlepšie z `mpv_wait_event`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_event_to_node(dst: *mut mpv_node, src: *mut mpv_event) -> c_int {
    if dst.is_null() || src.is_null() {
        return MPV_ERROR_INVALID_PARAMETER;
    }
    // SAFETY: src je platná udalosť; ak je to udalosť z nášho slotu, použije sa jej rustová podoba
    let (id, chyba, ud) = unsafe { ((*src).event_id, (*src).error, (*src).reply_userdata) };
    let h = chran(Hodnota::Nic, || {
        let u = NAPOSLEDY.with(|n| n.borrow().clone()).filter(|(p, _)| *p == src as usize).map(|(_, u)| u);
        udalost_na_uzol(id, chyba, ud, u.as_ref())
    });
    // SAFETY: dst je zapisovateľný uzol
    unsafe { zapis_uzol(&h, dst) };
    0
}

thread_local! {
    /// Posledná udalosť z `mpv_wait_event` v tomto vlákne (pre `mpv_event_to_node`).
    static NAPOSLEDY: std::cell::RefCell<Option<(usize, Udalost)>> = const { std::cell::RefCell::new(None) };
}

/// `int mpv_request_event(mpv_handle *ctx, mpv_event_id event, int enable)`
///
/// # Safety
/// `ctx` platná rukoväť.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_request_event(ctx: *mut Rukovat, event: c_int, enable: c_int) -> c_int {
    // SAFETY: podľa zmluvy
    let Some(r) = (unsafe { rukovat(ctx) }) else { return MPV_ERROR_INVALID_PARAMETER };
    chran(Chyba::Vseobecna.kod(), || kod(r.klient.ziadaj_udalost(event, enable != 0)))
}

/// `int mpv_request_log_messages(mpv_handle *ctx, const char *min_level)`
///
/// # Safety
/// `ctx` platná rukoväť, `min_level` reťazec.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_request_log_messages(ctx: *mut Rukovat, min_level: *const c_char) -> c_int {
    // SAFETY: podľa zmluvy
    let (Some(r), Some(u)) = (unsafe { rukovat(ctx) }, unsafe { text(min_level) }) else {
        return MPV_ERROR_INVALID_PARAMETER;
    };
    chran(Chyba::Vseobecna.kod(), || kod(r.klient.ziadaj_zaznamy(&u)))
}

/// `mpv_event *mpv_wait_event(mpv_handle *ctx, double timeout)` – nikdy NULL; pamäť platí do ďalšieho volania.
///
/// # Safety
/// `ctx` platná rukoväť alebo NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_wait_event(ctx: *mut Rukovat, timeout: c_double) -> *mut mpv_event {
    let prazdna = &PRAZDNA.0 as *const mpv_event as *mut mpv_event;
    // SAFETY: podľa zmluvy
    let Some(r) = (unsafe { rukovat(ctx) }) else { return prazdna };
    chran(prazdna, || {
        let u = r.klient.cakaj(timeout);
        let mut slot = zamkni(&r.slot);
        match u {
            Some(u) => slot.napln(u),
            None => slot.uvolni(),
        }
        let p = &mut *slot.udalost as *mut mpv_event;
        let kopia = slot.rust.clone();
        NAPOSLEDY.with(|n| *n.borrow_mut() = kopia.map(|u| (p as usize, u)));
        p
    })
}

/// `void mpv_wakeup(mpv_handle *ctx)`
///
/// # Safety
/// `ctx` platná rukoväť alebo NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_wakeup(ctx: *mut Rukovat) {
    // SAFETY: podľa zmluvy
    if let Some(r) = unsafe { rukovat(ctx) } {
        chran((), || r.klient.prebud());
    }
}

/// `void mpv_set_wakeup_callback(mpv_handle *ctx, void (*cb)(void *d), void *d)`
///
/// # Safety
/// `ctx` platná rukoväť; `cb` (ak nie je NULL) sa dá volať z ľubovoľného vlákna s `d`, kým ho aplikácia nezruší.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_set_wakeup_callback(
    ctx: *mut Rukovat,
    cb: Option<unsafe extern "C" fn(*mut c_void)>,
    d: *mut c_void,
) {
    // SAFETY: podľa zmluvy
    if let Some(r) = unsafe { rukovat(ctx) } {
        chran((), || r.klient.nastav_budenie(spatne(cb, d)));
    }
}

/// `void mpv_wait_async_requests(mpv_handle *ctx)` – odpovede LÝRY sú vo fronte hneď.
///
/// # Safety
/// Bez požiadaviek.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_wait_async_requests(_ctx: *mut Rukovat) {}

/// `int mpv_get_wakeup_pipe(mpv_handle *ctx)` – −1 (nepodporované; media_kit ho nepoužíva).
///
/// # Safety
/// Bez požiadaviek.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_get_wakeup_pipe(_ctx: *mut Rukovat) -> c_int {
    -1
}

/// `int mpv_hook_add(mpv_handle *ctx, uint64_t reply_userdata, const char *name, int priority)`
///
/// # Safety
/// `ctx` platná rukoväť, `name` reťazec.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_hook_add(
    ctx: *mut Rukovat,
    reply_userdata: u64,
    name: *const c_char,
    priority: c_int,
) -> c_int {
    // SAFETY: podľa zmluvy
    let (Some(r), Some(meno)) = (unsafe { rukovat(ctx) }, unsafe { text(name) }) else {
        return MPV_ERROR_INVALID_PARAMETER;
    };
    chran(Chyba::Vseobecna.kod(), || kod(r.klient.pridaj_hak(reply_userdata, &meno, priority)))
}

/// `int mpv_hook_continue(mpv_handle *ctx, uint64_t id)`
///
/// # Safety
/// `ctx` platná rukoväť.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_hook_continue(ctx: *mut Rukovat, id: u64) -> c_int {
    // SAFETY: podľa zmluvy
    let Some(r) = (unsafe { rukovat(ctx) }) else { return MPV_ERROR_INVALID_PARAMETER };
    chran(Chyba::Vseobecna.kod(), || kod(r.klient.pokracuj_hak(id)))
}

/// `int mpv_stream_cb_add_ro(mpv_handle *ctx, const char *protocol, void *user_data, open_fn)` – nie je.
///
/// # Safety
/// Bez požiadaviek.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_stream_cb_add_ro(
    _ctx: *mut Rukovat,
    _protocol: *const c_char,
    _user_data: *mut c_void,
    _open_fn: *mut c_void,
) -> c_int {
    MPV_ERROR_NOT_IMPLEMENTED
}

// =========================================================================================== render.h

/// `int mpv_render_context_create(mpv_render_context **res, mpv_handle *mpv, mpv_render_param *params)` – API
/// „opengl“ (KRESLENIE, OpenGL ES 2.0) alebo „sw“; 0 = úspech (media_kit kontroluje presne 0).
///
/// # Safety
/// `res` zapisovateľný ukazovateľ, `mpv` platná rukoväť, `params` pole zakončené `MPV_RENDER_PARAM_INVALID`;
/// pri „opengl“ je kontext GL aplikácie aktuálny vo vlákne volania.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_render_context_create(
    res: *mut *mut Kontext,
    mpv: *mut Rukovat,
    params: *mut mpv_render_param,
) -> c_int {
    // SAFETY: podľa zmluvy
    let Some(r) = (unsafe { rukovat(mpv) }) else { return MPV_ERROR_INVALID_PARAMETER };
    if res.is_null() || params.is_null() {
        return MPV_ERROR_INVALID_PARAMETER;
    }
    chran(Chyba::Vseobecna.kod(), || {
        let mut api = None;
        let mut init: Option<mpv_opengl_init_params> = None;
        let mut displej = "žiadny";
        // SAFETY: pole parametrov je zakončené typom 0 (najviac 64 – poistka)
        unsafe {
            for i in 0..64 {
                let p = *params.add(i);
                match p.type_ {
                    PARAM_INVALID => break,
                    PARAM_API_TYPE => api = text(p.data as *const c_char).map(|t| t.into_owned()),
                    PARAM_OPENGL_INIT_PARAMS if !p.data.is_null() => {
                        init = Some(*(p.data as *const mpv_opengl_init_params));
                    }
                    PARAM_X11_DISPLAY if !p.data.is_null() => displej = "X11",
                    PARAM_WL_DISPLAY if !p.data.is_null() => displej = "Wayland",
                    _ => {}
                }
            }
        }
        let video = r.klient.video.clone();
        let titulky = r.klient.titulky.clone();
        let kontext = match api.as_deref() {
            Some("opengl") => {
                let Some(init) = init else { return MPV_ERROR_INVALID_PARAMETER };
                let Some(f) = init.get_proc_address else { return MPV_ERROR_INVALID_PARAMETER };
                let ctx = init.get_proc_address_ctx;
                let gl = sklenik_kreslenie::gl::Gl::nacitaj(&mut |meno| {
                    let Ok(c) = CString::new(meno) else { return std::ptr::null() };
                    // SAFETY: get_proc_address aplikácie s jej kontextom a reťazcom ukončeným nulou (render_gl.h)
                    unsafe { f(ctx, c.as_ptr()) as *const c_void }
                });
                match gl.and_then(|gl| KontextKreslenia::opengl(video, titulky, gl)) {
                    Ok(k) => k,
                    Err(e) => {
                        r.klient.zaznam(crate::klient::Uroven::Chyba, "vo", &format!("OpenGL ES: {e}"));
                        return Chyba::Nepodporovane.kod();
                    }
                }
            }
            Some("sw") => KontextKreslenia::softverovy(video, titulky),
            _ => return MPV_ERROR_NOT_IMPLEMENTED,
        };
        r.klient.zaznam(
            crate::klient::Uroven::Podrobne,
            "vo",
            &format!(
                "vykresľovanie {} (displej {displej})",
                if kontext.je_gl() { "OpenGL ES" } else { "softvérové" }
            ),
        );
        // SAFETY: res je zapisovateľný
        unsafe { *res = Box::into_raw(Box::new(Kontext { kontext })) };
        0
    })
}

/// `int mpv_render_context_set_parameter(mpv_render_context *ctx, mpv_render_param param)` – nie je.
///
/// # Safety
/// Bez požiadaviek.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_render_context_set_parameter(
    _ctx: *mut Kontext,
    _param: mpv_render_param,
) -> c_int {
    MPV_ERROR_NOT_IMPLEMENTED
}

/// `int mpv_render_context_get_info(mpv_render_context *ctx, mpv_render_param param)` – nie je.
///
/// # Safety
/// Bez požiadaviek.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_render_context_get_info(_ctx: *mut Kontext, _param: mpv_render_param) -> c_int {
    MPV_ERROR_NOT_IMPLEMENTED
}

/// `void mpv_render_context_set_update_callback(mpv_render_context *ctx, cb, void *callback_ctx)` – hneď raz
/// zavolá; potom pri každej novej snímke (z vlákna prehrávača); po NULL už nikdy.
///
/// # Safety
/// `ctx` platný kontext; `cb` sa dá volať z ľubovoľného vlákna, kým ho aplikácia nezruší.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_render_context_set_update_callback(
    ctx: *mut Kontext,
    cb: Option<unsafe extern "C" fn(*mut c_void)>,
    callback_ctx: *mut c_void,
) {
    // SAFETY: kontext z mpv_render_context_create
    if let Some(k) = unsafe { ctx.as_ref() } {
        chran((), || k.kontext.video.nastav_aktualizaciu(spatne(cb, callback_ctx)));
    }
}

/// `uint64_t mpv_render_context_update(mpv_render_context *ctx)` – `MPV_RENDER_UPDATE_FRAME`, ak je nová snímka.
///
/// # Safety
/// `ctx` platný kontext alebo NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_render_context_update(ctx: *mut Kontext) -> u64 {
    // SAFETY: kontext z mpv_render_context_create
    unsafe { ctx.as_ref() }.map_or(0, |k| if k.kontext.ma_novu() { AKTUALIZACIA_SNIMKY } else { 0 })
}

/// `int mpv_render_context_render(mpv_render_context *ctx, mpv_render_param *params)` – nikdy nečaká
/// (`BLOCK_FOR_TARGET_TIME` sa ignoruje).
///
/// # Safety
/// `ctx` platný kontext, `params` pole zakončené typom 0 s platnými údajmi (FBO, FLIP_Y, SW_*); pri OpenGL je
/// kontext GL aplikácie aktuálny vo vlákne volania.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_render_context_render(
    ctx: *mut Kontext,
    params: *mut mpv_render_param,
) -> c_int {
    // SAFETY: kontext z mpv_render_context_create
    let Some(k) = (unsafe { ctx.as_ref() }) else { return MPV_ERROR_INVALID_PARAMETER };
    if params.is_null() {
        return MPV_ERROR_INVALID_PARAMETER;
    }
    chran(Chyba::Vseobecna.kod(), || {
        let mut fbo: Option<mpv_opengl_fbo> = None;
        let mut prevratit = false;
        let mut preskoc = false;
        let mut sw_rozmer: Option<(usize, usize)> = None;
        let mut sw_format: Option<String> = None;
        let mut sw_krok: Option<usize> = None;
        let mut sw_ciel: *mut u8 = std::ptr::null_mut();
        // SAFETY: parametre podľa render.h; čísla sa čítajú bez predpokladu zarovnania
        unsafe {
            for i in 0..64 {
                let p = *params.add(i);
                if p.type_ == PARAM_INVALID {
                    break;
                }
                if p.data.is_null() {
                    continue;
                }
                match p.type_ {
                    PARAM_OPENGL_FBO => fbo = Some((p.data as *const mpv_opengl_fbo).read_unaligned()),
                    PARAM_FLIP_Y => prevratit = (p.data as *const c_int).read_unaligned() != 0,
                    PARAM_SKIP_RENDERING => preskoc = (p.data as *const c_int).read_unaligned() != 0,
                    PARAM_SW_SIZE => {
                        let d = p.data as *const c_int;
                        sw_rozmer = Some((
                            d.read_unaligned().max(0) as usize,
                            d.add(1).read_unaligned().max(0) as usize,
                        ));
                    }
                    PARAM_SW_FORMAT => sw_format = text(p.data as *const c_char).map(|t| t.into_owned()),
                    // size_t* podľa render.h, media_kit dáva ukazovateľ na 32-bitové číslo (inventár §5.6):
                    // na malokoncovom systéme stačí dolných 32 bitov (krok < 4 GB) a nečíta sa za koniec
                    #[cfg(target_endian = "little")]
                    PARAM_SW_STRIDE => sw_krok = Some((p.data as *const u32).read_unaligned() as usize),
                    #[cfg(target_endian = "big")]
                    PARAM_SW_STRIDE => sw_krok = Some((p.data as *const usize).read_unaligned()),
                    PARAM_SW_POINTER => sw_ciel = p.data as *mut u8,
                    _ => {}
                }
            }
        }
        if preskoc {
            return 0;
        }
        if let Some(f) = fbo {
            return kod(k.kontext.kresli_gl(f.fbo.max(0) as u32, f.w, f.h, prevratit));
        }
        if let (Some((w, h)), Some(format), Some(krok)) = (sw_rozmer, sw_format, sw_krok) {
            if sw_ciel.is_null() || w == 0 || h == 0 || w > 16384 || h > 16384 || krok < w * 4 {
                return MPV_ERROR_INVALID_PARAMETER;
            }
            // SAFETY: aplikácia dáva pamäť h riadkov po `krok` bajtoch (render.h, MPV_RENDER_PARAM_SW_POINTER)
            let ciel = unsafe { std::slice::from_raw_parts_mut(sw_ciel, krok * (h - 1) + w * 4) };
            return kod(k.kontext.kresli_sw(w, h, &format, krok, ciel));
        }
        MPV_ERROR_INVALID_PARAMETER
    })
}

/// `void mpv_render_context_report_swap(mpv_render_context *ctx)` – bez účinku.
///
/// # Safety
/// Bez požiadaviek.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_render_context_report_swap(_ctx: *mut Kontext) {}

/// `void mpv_render_context_free(mpv_render_context *ctx)` – zruší spätné volanie a objekty GL (kontext GL aplikácie
/// má byť aktuálny, render.h).
///
/// # Safety
/// `ctx` je kontext z `mpv_render_context_create` (potom neplatný) alebo NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mpv_render_context_free(ctx: *mut Kontext) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: kontext vznikol z Box::into_raw a ruší sa raz
    let k = unsafe { Box::from_raw(ctx) };
    chran((), || k.kontext.video.zrus_aktualizaciu());
    drop(k);
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Rozloženie štruktúr presne podľa inventára #23 §4.2 (clang offsetof nad hlavičkami mpv).
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn rozlozenie_64_bit() {
        use std::mem::{align_of, offset_of, size_of};
        assert_eq!((size_of::<mpv_node>(), align_of::<mpv_node>()), (16, 8));
        assert_eq!((offset_of!(mpv_node, u), offset_of!(mpv_node, format)), (0, 8));
        assert_eq!(size_of::<mpv_node_u>(), 8);
        assert_eq!((size_of::<mpv_node_list>(), align_of::<mpv_node_list>()), (24, 8));
        assert_eq!(
            (
                offset_of!(mpv_node_list, num),
                offset_of!(mpv_node_list, values),
                offset_of!(mpv_node_list, keys)
            ),
            (0, 8, 16)
        );
        assert_eq!((size_of::<mpv_byte_array>(), offset_of!(mpv_byte_array, size)), (16, 8));
        assert_eq!((size_of::<mpv_event>(), align_of::<mpv_event>()), (24, 8));
        assert_eq!(
            (
                offset_of!(mpv_event, event_id),
                offset_of!(mpv_event, error),
                offset_of!(mpv_event, reply_userdata),
                offset_of!(mpv_event, data)
            ),
            (0, 4, 8, 16)
        );
        assert_eq!(size_of::<mpv_event_property>(), 24);
        assert_eq!((offset_of!(mpv_event_property, format), offset_of!(mpv_event_property, data)), (8, 16));
        assert_eq!(size_of::<mpv_event_log_message>(), 32);
        assert_eq!(offset_of!(mpv_event_log_message, log_level), 24);
        assert_eq!(size_of::<mpv_event_start_file>(), 8);
        assert_eq!(size_of::<mpv_event_end_file>(), 32);
        assert_eq!(
            (
                offset_of!(mpv_event_end_file, error),
                offset_of!(mpv_event_end_file, playlist_entry_id),
                offset_of!(mpv_event_end_file, playlist_insert_id),
                offset_of!(mpv_event_end_file, playlist_insert_num_entries)
            ),
            (4, 8, 16, 24)
        );
        assert_eq!((size_of::<mpv_event_hook>(), offset_of!(mpv_event_hook, id)), (16, 8));
        assert_eq!(size_of::<mpv_event_command>(), 16);
        assert_eq!(
            (size_of::<mpv_event_client_message>(), offset_of!(mpv_event_client_message, args)),
            (16, 8)
        );
        assert_eq!((size_of::<mpv_render_param>(), offset_of!(mpv_render_param, data)), (16, 8));
        assert_eq!(
            (size_of::<mpv_opengl_init_params>(), offset_of!(mpv_opengl_init_params, get_proc_address_ctx)),
            (16, 8)
        );
        assert_eq!((size_of::<mpv_opengl_fbo>(), align_of::<mpv_opengl_fbo>()), (16, 4));
        assert_eq!(
            (
                offset_of!(mpv_opengl_fbo, w),
                offset_of!(mpv_opengl_fbo, h),
                offset_of!(mpv_opengl_fbo, internal_format)
            ),
            (4, 8, 12)
        );
        assert_eq!(
            (size_of::<mpv_render_frame_info>(), offset_of!(mpv_render_frame_info, target_time)),
            (16, 8)
        );
    }

    /// 32-bitový ARM (armv7, EABI: int64 a double zarovnané na 8) – inventár §4.2, stĺpec armv7.
    #[test]
    #[cfg(all(target_pointer_width = "32", target_arch = "arm"))]
    fn rozlozenie_armv7() {
        use std::mem::{align_of, offset_of, size_of};
        assert_eq!((size_of::<mpv_node>(), align_of::<mpv_node>()), (16, 8));
        assert_eq!(size_of::<mpv_node_list>(), 12);
        assert_eq!(size_of::<mpv_byte_array>(), 8);
        assert_eq!(size_of::<mpv_event>(), 24);
        assert_eq!(offset_of!(mpv_event, data), 16);
        assert_eq!(size_of::<mpv_event_property>(), 12);
        assert_eq!(size_of::<mpv_event_log_message>(), 16);
        assert_eq!(size_of::<mpv_event_start_file>(), 8);
        assert_eq!(size_of::<mpv_event_end_file>(), 32);
        assert_eq!(size_of::<mpv_event_hook>(), 16);
        assert_eq!(size_of::<mpv_event_command>(), 16);
        assert_eq!(size_of::<mpv_event_client_message>(), 8);
        assert_eq!(size_of::<mpv_render_param>(), 8);
        assert_eq!(size_of::<mpv_opengl_init_params>(), 8);
        assert_eq!(size_of::<mpv_opengl_fbo>(), 16);
        assert_eq!(size_of::<mpv_render_frame_info>(), 16);
    }

    #[test]
    fn uzol_tam_a_spat() {
        let h = Hodnota::mapa([
            ("a", Hodnota::Pole(vec![Hodnota::Cislo(1), Hodnota::text("x"), Hodnota::Pole(Vec::new())])),
            ("b", Hodnota::Desatinne(0.5)),
            ("c", Hodnota::Priznak(true)),
            ("d", Hodnota::Bajty(vec![1, 2, 3])),
            ("e", Hodnota::Nic),
        ]);
        let mut n = mpv_node { u: mpv_node_u { int64: 0 }, format: 0 };
        // SAFETY: n je lokálny uzol; zapis/citaj/uvolni v jednom vlákne
        unsafe {
            zapis_uzol(&h, &mut n);
            assert_eq!(n.format, 8);
            assert_eq!(citaj_uzol(&n, 0), Ok(h));
            // prázdne pole má platný ukazovateľ na zoznam aj hodnoty
            let l = n.u.list;
            let a = (*l).values;
            assert_eq!((*a).format, 7);
            let prazdne = *(*(*a).u.list).values.add(2);
            assert_eq!(prazdne.format, 7);
            assert!(!prazdne.u.list.is_null() && !(*prazdne.u.list).values.is_null());
            uvolni_uzol(&mut n);
            assert_eq!(n.format, 0);
            uvolni_uzol(&mut n);
        }
    }

    #[test]
    fn priznak_z_jedneho_bajtu() {
        // media_kit: calloc<Bool> – 1 bajt; za ním môže byť smetie
        let b: [u8; 4] = [1, 0xAA, 0xBB, 0xCC];
        // SAFETY: ukazovateľ na lokálne pole
        assert_eq!(unsafe { citaj_data(3, b.as_ptr() as *const c_void) }, Ok(Hodnota::Priznak(true)));
        let b: [u8; 4] = [0, 0xAA, 0xBB, 0xCC];
        // SAFETY: ako vyššie
        assert_eq!(unsafe { citaj_data(3, b.as_ptr() as *const c_void) }, Ok(Hodnota::Priznak(false)));
        // SAFETY: NULL sa odmietne
        assert_eq!(unsafe { citaj_data(3, std::ptr::null()) }, Err(Chyba::ZlyParameter));
    }
}

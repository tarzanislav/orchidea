//! Rozhranie C libmpv (54 funkcií z hlavičiek mpv – client.h, render.h, stream_cb.h): každá funkcia zavolá tú istú
//! funkciu **skutočnej libmpv** (otvorenej plnou cestou cez `dlopen`) a zapíše do súhrnu len mená (modul
//! [`crate::zaznam`]). Jediný modul s `unsafe`; ukazovatele idú ďalej nezmenené – platí zmluva rozhrania libmpv.
//!
//! Skutočná knižnica: `LYRA_SLEDOVANIE_KNIZNICA` (plná cesta – rovnaké soname `libmpv.so.2` ako táto knižnica,
//! preto len plnou cestou, nie menom), inak `/usr/lib/<trojica>/lyra-debian/libmpv.so.2`.
//! Vnorené volania (skutočná libmpv volá vlastné verejné funkcie cez tabuľku PLT a zavádzač ich nájde tu) sa
//! nezapisujú – počíta sa len to, čo volá aplikácia.

#![allow(unsafe_code)]
#![allow(clippy::missing_safety_doc)]
// makro `preposli!` dostáva návratový typ aj pri funkciách bez hodnoty – `-> ()` je tam zámerne
#![allow(clippy::unused_unit)]

use crate::zaznam::{self, format, ocisti, udalost};
use std::cell::Cell;
use std::ffi::{CStr, c_char, c_double, c_int, c_ulong, c_void};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::time::Instant;

unsafe extern "C" {
    fn dlopen(subor: *const c_char, priznaky: c_int) -> *mut c_void;
    fn dlsym(kniznica: *mut c_void, meno: *const c_char) -> *mut c_void;
    fn dlerror() -> *mut c_char;
}
const RTLD_NOW: c_int = 2;

/// Predvolené cesty skutočnej libmpv (vrstva hybridu `prehravac=sledovanie`, R426).
const PREDVOLENE: [&str; 3] = [
    "/usr/lib/aarch64-linux-gnu/lyra-debian/libmpv.so.2",
    "/usr/lib/arm-linux-gnueabihf/lyra-debian/libmpv.so.2",
    "/usr/lib/x86_64-linux-gnu/lyra-debian/libmpv.so.2",
];

struct Kniznica(*mut c_void);
// SAFETY: handle z dlopen je platný v celom procese a dlsym je bezpečné volať z ľubovoľného vlákna
unsafe impl Send for Kniznica {}
unsafe impl Sync for Kniznica {}

fn kniznica() -> Option<&'static Kniznica> {
    static K: OnceLock<Option<Kniznica>> = OnceLock::new();
    K.get_or_init(|| {
        let cesty: Vec<String> = match std::env::var("LYRA_SLEDOVANIE_KNIZNICA") {
            Ok(c) if !c.is_empty() => vec![c],
            _ => PREDVOLENE.iter().map(|s| s.to_string()).collect(),
        };
        for c in &cesty {
            if !c.starts_with('/') {
                zaznam::oznam(
                    "CHYBA: LYRA_SLEDOVANIE_KNIZNICA musí byť plná cesta (rovnaké soname ako sledovanie)",
                );
                return None;
            }
            let Ok(cc) = std::ffi::CString::new(c.as_str()) else { continue };
            // SAFETY: reťazec zakončený nulou; dlopen spustí konštruktory skutočnej libmpv
            let h = unsafe { dlopen(cc.as_ptr(), RTLD_NOW) };
            if !h.is_null() {
                let k = Kniznica(h);
                let verzia = symbol(&k, c"mpv_client_api_version")
                    // SAFETY: funkcia bez parametrov z hlavičky client.h
                    .map(|p| unsafe {
                        std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> c_ulong>(p)()
                    })
                    .unwrap_or(0);
                zaznam::oznam(&format!(
                    "skutočná libmpv: {c} (API {}.{}), sledovanie lyra-sledovanie {}",
                    verzia >> 16,
                    verzia & 0xffff,
                    env!("CARGO_PKG_VERSION")
                ));
                return Some(k);
            }
            // SAFETY: dlerror vráti text chyby z posledného dlopen (alebo NULL)
            let e = unsafe { dlerror() };
            let text = if e.is_null() {
                "?".into()
            } else {
                // SAFETY: reťazec od zavádzača
                unsafe { CStr::from_ptr(e) }.to_string_lossy().into_owned()
            };
            zaznam::oznam(&format!("skutočná libmpv sa nedá otvoriť: {text}"));
        }
        zaznam::oznam("CHYBA: skutočná libmpv nenájdená – všetky volania vrátia chybu");
        None
    })
    .as_ref()
}

fn symbol(k: &Kniznica, meno: &CStr) -> Option<*mut c_void> {
    // SAFETY: platný handle a meno zakončené nulou
    let p = unsafe { dlsym(k.0, meno.as_ptr()) };
    (!p.is_null()).then_some(p)
}

/// Adresa funkcie skutočnej libmpv (raz zistená, potom z vyrovnávacej pamäte volajúcej funkcie).
fn skutocna(miesto: &AtomicPtr<c_void>, meno: &CStr) -> Option<*mut c_void> {
    let p = miesto.load(Ordering::Acquire);
    if !p.is_null() {
        return Some(p);
    }
    let p = symbol(kniznica()?, meno)?;
    miesto.store(p, Ordering::Release);
    Some(p)
}

thread_local! {
    static HLBKA: Cell<u32> = const { Cell::new(0) };
}

/// Ochrana pred vnorenými volaniami: zapisuje sa len vonkajšie volanie (z aplikácie).
struct Vnorenie(bool);

impl Vnorenie {
    fn vstup() -> Self {
        Vnorenie(HLBKA.with(|h| {
            let v = h.get();
            h.set(v + 1);
            v == 0
        }))
    }
}

impl Drop for Vnorenie {
    fn drop(&mut self) {
        HLBKA.with(|h| h.set(h.get().saturating_sub(1)));
    }
}

/// Text C → očistené meno pre záznam.
unsafe fn meno(p: *const c_char) -> String {
    if p.is_null() {
        return "<NULL>".into();
    }
    // SAFETY: reťazec zakončený nulou (zmluva rozhrania)
    ocisti(&unsafe { CStr::from_ptr(p) }.to_string_lossy())
}

/// Prvé slovo príkazu z poľa `const char **`.
unsafe fn prikaz(args: *const *const c_char) -> String {
    if args.is_null() {
        return "<NULL>".into();
    }
    // SAFETY: pole zakončené NULL (zmluva rozhrania); čítame len prvý prvok
    unsafe { meno(*args) }
}

// rozloženie podľa hlavičiek mpv (len čo treba na čítanie mien)
#[repr(C)]
#[derive(Clone, Copy)]
union HodnotaUzla {
    string: *const c_char,
    flag: c_int,
    int64: i64,
    double_: c_double,
    list: *const ZoznamUzlov,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Uzol {
    u: HodnotaUzla,
    format: c_int,
}

#[repr(C)]
struct ZoznamUzlov {
    num: c_int,
    values: *const Uzol,
    keys: *const *const c_char,
}

#[repr(C)]
struct Udalost {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct UdalostVlastnosti {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct UdalostZaznamu {
    prefix: *const c_char,
    level: *const c_char,
    text: *const c_char,
    log_level: c_int,
}

#[repr(C)]
struct UdalostKonca {
    reason: c_int,
    error: c_int,
    playlist_entry_id: i64,
    playlist_insert_id: i64,
    playlist_insert_num_entries: c_int,
}

#[repr(C)]
struct UdalostHaku {
    name: *const c_char,
    id: u64,
}

/// `mpv_render_param` (typ + ukazovateľ).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ParameterKreslenia {
    pub typ: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
struct Fbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

/// Kľúče mapy (alebo prvej mapy poľa) – len mená, najviac 32.
unsafe fn kluce(n: *const Uzol) -> String {
    // SAFETY: uzol vrátený skutočnou libmpv
    let Some(n) = (unsafe { n.as_ref() }) else { return String::new() };
    let mapa = match n.format {
        8 => n,
        7 => {
            // SAFETY: pole uzlov podľa formátu
            let l = unsafe { n.u.list.as_ref() };
            match l {
                Some(l) if l.num > 0 && !l.values.is_null() => unsafe { &*l.values },
                _ => return "[]".into(),
            }
        }
        f => return format!("({})", format(f)),
    };
    if mapa.format != 8 {
        return format!("({})", format(mapa.format));
    }
    // SAFETY: mapa uzlov – num kľúčov
    let Some(l) = (unsafe { mapa.u.list.as_ref() }) else { return "{}".into() };
    if l.keys.is_null() {
        return "{}".into();
    }
    let mut v: Vec<String> =
        (0..l.num.clamp(0, 32) as usize).map(|i| unsafe { meno(*l.keys.add(i)) }).collect();
    v.sort();
    format!("{{{}}}", v.join(","))
}

/// Udalosť vrátená aplikácii → kľúč pre záznam.
unsafe fn zapis_udalost(e: *const Udalost, vlakno: usize) {
    // SAFETY: udalosť zo skutočnej libmpv, platná do ďalšieho mpv_wait_event
    let Some(e) = (unsafe { e.as_ref() }) else { return };
    let mut k = format!("udalosť {}", udalost(e.event_id));
    if e.error != 0 {
        k += &format!(" chyba={}", e.error);
    }
    // SAFETY: `data` podľa druhu udalosti (client.h)
    unsafe {
        match e.event_id {
            3 | 22 if !e.data.is_null() => {
                let p = &*(e.data as *const UdalostVlastnosti);
                let m = meno(p.name);
                k += &format!(" {m} {}", format(p.format));
                if p.format == 6 && zaznam::kluce_uzla_zapisat(&m) {
                    zaznam::vyskyt(format!("kľúče {m} {}", kluce(p.data as *const Uzol)), None);
                }
            }
            2 if !e.data.is_null() => {
                // text záznamu nikdy (môže niesť adresu) – len predpona a úroveň
                let p = &*(e.data as *const UdalostZaznamu);
                k += &format!(" {} {}", meno(p.prefix), meno(p.level));
            }
            7 if !e.data.is_null() => {
                let p = &*(e.data as *const UdalostKonca);
                k += &format!(" dôvod={} chyba={}", p.reason, p.error);
            }
            25 if !e.data.is_null() => {
                let p = &*(e.data as *const UdalostHaku);
                k += &format!(" {}", meno(p.name));
            }
            5 if e.reply_userdata == 0 => k += " (reply 0)",
            _ => {}
        }
    }
    if e.event_id != 0 {
        zaznam::vyskyt(format!("{k} · vlákno {vlakno}"), None);
    }
}

/// Parametre kreslenia → zoznam typov (a pri FBO rozmer, pri FLIP_Y hodnota).
unsafe fn parametre(p: *const ParameterKreslenia) -> String {
    if p.is_null() {
        return "<NULL>".into();
    }
    let mut v = Vec::new();
    for i in 0..32 {
        // SAFETY: pole zakončené typom 0 (zmluva render.h)
        let x = unsafe { *p.add(i) };
        if x.typ == 0 {
            break;
        }
        let mut t = x.typ.to_string();
        if !x.data.is_null() {
            // SAFETY: dáta podľa typu parametra (render.h, render_gl.h)
            unsafe {
                match x.typ {
                    1 => t = format!("1:{}", meno(x.data as *const c_char)),
                    3 => {
                        let f = &*(x.data as *const Fbo);
                        t = format!("3:{}x{}", f.w, f.h);
                        let _ = (f.fbo, f.internal_format);
                    }
                    4 => t = format!("4:{}", *(x.data as *const c_int)),
                    18 => t = format!("18:{}", meno(x.data as *const c_char)),
                    _ => {}
                }
            }
        }
        v.push(t);
    }
    v.join(",")
}

/// Funkcia rozhrania: zavolá skutočnú, vonkajšie volanie zapíše kľúčom z bloku `zapis` (vidí parametre a `$r`).
macro_rules! preposli {
    ($meno:ident ( $($a:ident : $t:ty),* ) -> $ret:ty, chyba: $chyba:expr, |$r:ident| $zapis:block) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $meno($($a: $t),*) -> $ret {
            static MIESTO: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
            type Funkcia = unsafe extern "C" fn($($t),*) -> $ret;
            let v = Vnorenie::vstup();
            let Some(p) = skutocna(&MIESTO, &cstr(concat!(stringify!($meno), "\0"))) else {
                if v.0 {
                    zaznam::vyskyt(format!("{} – CHYBA: chýba v skutočnej libmpv", stringify!($meno)), None);
                }
                return $chyba;
            };
            // SAFETY: adresa funkcie s touto signatúrou z hlavičiek mpv
            let f = unsafe { std::mem::transmute::<*mut c_void, Funkcia>(p) };
            let zac = Instant::now();
            // SAFETY: parametre od aplikácie idú ďalej nezmenené (zmluva rozhrania libmpv)
            let $r = unsafe { f($($a),*) };
            if v.0 {
                let trvanie = zac.elapsed();
                let vlakno = zaznam::vlakno();
                #[allow(unused_unsafe)]
                let k: String = unsafe { $zapis };
                let medzera = if k.is_empty() { "" } else { " " };
                zaznam::vyskyt(format!("{}{medzera}{k} · vlákno {vlakno}", stringify!($meno)), Some(trvanie));
            }
            $r
        }
    };
}

/// Meno funkcie z `concat!` ako `&CStr`.
fn cstr(s: &'static str) -> &'static CStr {
    CStr::from_bytes_with_nul(s.as_bytes()).unwrap_or(c"?")
}

type Rucka = *mut c_void;
type Kontext = *mut c_void;
type Spatne = Option<unsafe extern "C" fn(*mut c_void)>;

// ---- client.h ----------------------------------------------------------------------------------------------------

preposli!(mpv_client_api_version() -> c_ulong, chyba: 0, |r| { format!("→ {}.{}", r >> 16, r & 0xffff) });
preposli!(mpv_error_string(error: c_int) -> *const c_char, chyba: c"unknown error".as_ptr(), |_r| { format!("{error}") });
preposli!(mpv_free(data: *mut c_void) -> (), chyba: (), |_r| { let _ = data; String::new() });
preposli!(mpv_client_name(ctx: Rucka) -> *const c_char, chyba: std::ptr::null(), |_r| { let _ = ctx; String::new() });
preposli!(mpv_client_id(ctx: Rucka) -> i64, chyba: -1, |_r| { let _ = ctx; String::new() });
preposli!(mpv_create() -> Rucka, chyba: std::ptr::null_mut(), |r| { if r.is_null() { "→ NULL".into() } else { String::new() } });
preposli!(mpv_initialize(ctx: Rucka) -> c_int, chyba: -1, |r| { let _ = ctx; format!("→ {r}") });
preposli!(mpv_destroy(ctx: Rucka) -> (), chyba: (), |_r| { let _ = ctx; zaznam::suhrn(); String::new() });
preposli!(mpv_terminate_destroy(ctx: Rucka) -> (), chyba: (), |_r| { let _ = ctx; zaznam::suhrn(); String::new() });
preposli!(mpv_create_client(ctx: Rucka, name: *const c_char) -> Rucka, chyba: std::ptr::null_mut(), |_r| { let _ = ctx; meno(name) });
preposli!(mpv_create_weak_client(ctx: Rucka, name: *const c_char) -> Rucka, chyba: std::ptr::null_mut(), |_r| { let _ = ctx; meno(name) });
preposli!(mpv_load_config_file(ctx: Rucka, filename: *const c_char) -> c_int, chyba: -1, |r| { let _ = (ctx, filename); format!("→ {r}") });
preposli!(mpv_get_time_ns(ctx: Rucka) -> i64, chyba: 0, |_r| { let _ = ctx; String::new() });
preposli!(mpv_get_time_us(ctx: Rucka) -> i64, chyba: 0, |_r| { let _ = ctx; String::new() });
preposli!(mpv_free_node_contents(node: *mut c_void) -> (), chyba: (), |_r| { let _ = node; String::new() });
preposli!(mpv_set_option(ctx: Rucka, name: *const c_char, fmt: c_int, data: *mut c_void) -> c_int, chyba: -1,
    |r| { let _ = (ctx, data); format!("{} {} → {r}", meno(name), format(fmt)) });
preposli!(mpv_set_option_string(ctx: Rucka, name: *const c_char, data: *const c_char) -> c_int, chyba: -1,
    |r| { let _ = (ctx, data); format!("{} → {r}", meno(name)) });
preposli!(mpv_command(ctx: Rucka, args: *const *const c_char) -> c_int, chyba: -1,
    |r| { let _ = ctx; format!("{} → {r}", prikaz(args)) });
preposli!(mpv_command_node(ctx: Rucka, args: *mut c_void, result: *mut c_void) -> c_int, chyba: -1,
    |r| { let _ = (ctx, result); format!("{} → {r}", prikaz_uzla(args as *const Uzol)) });
preposli!(mpv_command_ret(ctx: Rucka, args: *const *const c_char, result: *mut c_void) -> c_int, chyba: -1,
    |r| { let _ = (ctx, result); format!("{} → {r}", prikaz(args)) });
preposli!(mpv_command_string(ctx: Rucka, args: *const c_char) -> c_int, chyba: -1,
    |r| { let _ = ctx; format!("{} → {r}", prve_slovo(args)) });
preposli!(mpv_command_async(ctx: Rucka, reply_userdata: u64, args: *const *const c_char) -> c_int, chyba: -1,
    |r| { let _ = ctx; format!("{} reply{} → {r}", prikaz(args), if reply_userdata == 0 { "=0" } else { "≠0" }) });
preposli!(mpv_command_node_async(ctx: Rucka, reply_userdata: u64, args: *mut c_void) -> c_int, chyba: -1,
    |r| { let _ = (ctx, reply_userdata); format!("{} → {r}", prikaz_uzla(args as *const Uzol)) });
preposli!(mpv_abort_async_command(ctx: Rucka, reply_userdata: u64) -> (), chyba: (),
    |_r| { let _ = (ctx, reply_userdata); String::new() });
preposli!(mpv_set_property(ctx: Rucka, name: *const c_char, fmt: c_int, data: *mut c_void) -> c_int, chyba: -1,
    |r| { let _ = (ctx, data); format!("{} {} → {r}", meno(name), format(fmt)) });
preposli!(mpv_set_property_string(ctx: Rucka, name: *const c_char, data: *const c_char) -> c_int, chyba: -1,
    |r| { let _ = (ctx, data); format!("{} → {r}", meno(name)) });
preposli!(mpv_del_property(ctx: Rucka, name: *const c_char) -> c_int, chyba: -1,
    |r| { let _ = ctx; format!("{} → {r}", meno(name)) });
preposli!(mpv_set_property_async(ctx: Rucka, reply_userdata: u64, name: *const c_char, fmt: c_int, data: *mut c_void) -> c_int,
    chyba: -1, |r| { let _ = (ctx, reply_userdata, data); format!("{} {} → {r}", meno(name), format(fmt)) });
preposli!(mpv_get_property(ctx: Rucka, name: *const c_char, fmt: c_int, data: *mut c_void) -> c_int, chyba: -1,
|r| {
    let _ = ctx;
    let m = meno(name);
    if r == 0 && fmt == 6 && zaznam::kluce_uzla_zapisat(&m) {
        zaznam::vyskyt(format!("kľúče {m} {}", kluce(data as *const Uzol)), None);
    }
    format!("{m} {} → {r}", format(fmt))
});
preposli!(mpv_get_property_string(ctx: Rucka, name: *const c_char) -> *mut c_char, chyba: std::ptr::null_mut(),
    |r| { let _ = ctx; format!("{} → {}", meno(name), if r.is_null() { "NULL" } else { "text" }) });
preposli!(mpv_get_property_osd_string(ctx: Rucka, name: *const c_char) -> *mut c_char, chyba: std::ptr::null_mut(),
    |r| { let _ = ctx; format!("{} → {}", meno(name), if r.is_null() { "NULL" } else { "text" }) });
preposli!(mpv_get_property_async(ctx: Rucka, reply_userdata: u64, name: *const c_char, fmt: c_int) -> c_int, chyba: -1,
    |r| { let _ = (ctx, reply_userdata); format!("{} {} → {r}", meno(name), format(fmt)) });
preposli!(mpv_observe_property(ctx: Rucka, reply_userdata: u64, name: *const c_char, fmt: c_int) -> c_int, chyba: -1,
    |r| { let _ = (ctx, reply_userdata); format!("{} {} → {r}", meno(name), format(fmt)) });
preposli!(mpv_unobserve_property(ctx: Rucka, registered_reply_userdata: u64) -> c_int, chyba: -1,
    |r| { let _ = (ctx, registered_reply_userdata); format!("→ {r}") });
preposli!(mpv_event_name(event: c_int) -> *const c_char, chyba: std::ptr::null(), |_r| { udalost(event).to_string() });
preposli!(mpv_event_to_node(dst: *mut c_void, src: *mut c_void) -> c_int, chyba: -1,
    |r| { let _ = dst; format!("{} → {r}", (src as *const Udalost).as_ref().map_or("?", |e| udalost(e.event_id))) });
preposli!(mpv_request_event(ctx: Rucka, event: c_int, enable: c_int) -> c_int, chyba: -1,
    |r| { let _ = ctx; format!("{} {} → {r}", udalost(event), enable) });
preposli!(mpv_request_log_messages(ctx: Rucka, min_level: *const c_char) -> c_int, chyba: -1,
    |r| { let _ = ctx; format!("{} → {r}", meno(min_level)) });
preposli!(mpv_wait_event(ctx: Rucka, timeout: c_double) -> *mut c_void, chyba: std::ptr::null_mut(),
|r| {
    let _ = ctx;
    zapis_udalost(r as *const Udalost, zaznam::vlakno());
    (if timeout == 0.0 { "čakanie=0" } else if timeout < 0.0 { "čakanie=navždy" } else { "čakanie>0" }).to_string()
});
preposli!(mpv_wakeup(ctx: Rucka) -> (), chyba: (), |_r| { let _ = ctx; String::new() });
preposli!(mpv_set_wakeup_callback(ctx: Rucka, cb: Spatne, d: *mut c_void) -> (), chyba: (),
    |_r| { let _ = (ctx, d); (if cb.is_some() { "nastavené" } else { "NULL" }).to_string() });
preposli!(mpv_wait_async_requests(ctx: Rucka) -> (), chyba: (), |_r| { let _ = ctx; String::new() });
preposli!(mpv_hook_add(ctx: Rucka, reply_userdata: u64, name: *const c_char, priority: c_int) -> c_int, chyba: -1,
    |r| { let _ = (ctx, reply_userdata); format!("{} priorita {priority} → {r}", meno(name)) });
preposli!(mpv_hook_continue(ctx: Rucka, id: u64) -> c_int, chyba: -1, |r| { let _ = (ctx, id); format!("→ {r}") });
preposli!(mpv_get_wakeup_pipe(ctx: Rucka) -> c_int, chyba: -1, |r| { let _ = ctx; format!("→ {}", if r < 0 { "-1" } else { "fd" }) });

// ---- render.h ----------------------------------------------------------------------------------------------------

preposli!(mpv_render_context_create(res: *mut Kontext, mpv: Rucka, params: *mut ParameterKreslenia) -> c_int, chyba: -1,
    |r| { let _ = (res, mpv); format!("[{}] → {r}", parametre(params)) });
preposli!(mpv_render_context_set_parameter(ctx: Kontext, param: ParameterKreslenia) -> c_int, chyba: -1,
    |r| { let _ = ctx; format!("{} → {r}", param.typ) });
preposli!(mpv_render_context_get_info(ctx: Kontext, param: ParameterKreslenia) -> c_int, chyba: -1,
    |r| { let _ = ctx; format!("{} → {r}", param.typ) });
preposli!(mpv_render_context_set_update_callback(ctx: Kontext, callback: Spatne, callback_ctx: *mut c_void) -> (), chyba: (),
    |_r| { let _ = (ctx, callback_ctx); (if callback.is_some() { "nastavené" } else { "NULL" }).to_string() });
preposli!(mpv_render_context_update(ctx: Kontext) -> u64, chyba: 0, |r| { let _ = ctx; format!("→ {r}") });
preposli!(mpv_render_context_render(ctx: Kontext, params: *mut ParameterKreslenia) -> c_int, chyba: -1,
    |r| { let _ = ctx; format!("[{}] → {r}", parametre(params)) });
preposli!(mpv_render_context_report_swap(ctx: Kontext) -> (), chyba: (), |_r| { let _ = ctx; String::new() });
preposli!(mpv_render_context_free(ctx: Kontext) -> (), chyba: (), |_r| { let _ = ctx; String::new() });

// ---- stream_cb.h -------------------------------------------------------------------------------------------------

preposli!(mpv_stream_cb_add_ro(ctx: Rucka, protocol: *const c_char, user_data: *mut c_void, open_fn: *mut c_void) -> c_int,
    chyba: -1, |r| { let _ = (ctx, user_data, open_fn); format!("{} → {r}", meno(protocol)) });

/// Prvé slovo `mpv_command_string`.
unsafe fn prve_slovo(p: *const c_char) -> String {
    if p.is_null() {
        return "<NULL>".into();
    }
    // SAFETY: reťazec zakončený nulou
    let t = unsafe { CStr::from_ptr(p) }.to_string_lossy();
    ocisti(t.split_whitespace().next().unwrap_or(""))
}

/// Meno príkazu z uzla (pole reťazcov alebo mapa s kľúčom `name`).
unsafe fn prikaz_uzla(n: *const Uzol) -> String {
    // SAFETY: uzol od aplikácie podľa zmluvy rozhrania
    unsafe {
        let Some(n) = n.as_ref() else { return "<NULL>".into() };
        let Some(l) = n.u.list.as_ref() else { return "<prázdny>".into() };
        if l.num <= 0 || l.values.is_null() {
            return "<prázdny>".into();
        }
        match n.format {
            7 => {
                let v = &*l.values;
                if v.format == 1 { meno(v.u.string) } else { format!("({})", format(v.format)) }
            }
            8 if !l.keys.is_null() => {
                for i in 0..l.num as usize {
                    if CStr::from_ptr(*l.keys.add(i)).to_bytes() == b"name" {
                        let v = &*l.values.add(i);
                        return if v.format == 1 { meno(v.u.string) } else { "?".into() };
                    }
                }
                "<bez name>".into()
            }
            f => format!("({})", format(f)),
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn rozlozenie() {
        use std::mem::{offset_of, size_of};
        assert_eq!(size_of::<Uzol>(), 16);
        assert_eq!(offset_of!(Uzol, format), 8);
        assert_eq!(size_of::<Udalost>(), 24);
        assert_eq!(offset_of!(Udalost, data), 16);
        assert_eq!(size_of::<UdalostKonca>(), 32);
        assert_eq!(offset_of!(UdalostHaku, id), 8);
        if size_of::<usize>() == 8 {
            assert_eq!(size_of::<ZoznamUzlov>(), 24);
            assert_eq!(size_of::<UdalostVlastnosti>(), 24);
            assert_eq!(size_of::<UdalostZaznamu>(), 32);
            assert_eq!(size_of::<ParameterKreslenia>(), 16);
        }
        assert_eq!(size_of::<Fbo>(), 16);
    }
}

//! Vlastný klient hardvérového dekodéra videa cez V4L2 mem2mem (R165) – surové ioctl, žiadne knižnice.
//!
//! Dekodér v jadre (Amlogic meson-vdec; HEVC vlastným kódom SKLENÍKA) má dve fronty: **OUTPUT** berie
//! komprimovaný tok, **CAPTURE** vracia dekódované snímky NV12 (rovina Y a rovina striedavých Cb/Cr). KLÍČ
//! ním overuje celú cestu – firmvér, prerušenia, pamäť, poradie snímok – na tokoch s presne známym obrazom
//! (`video.rs`) a meria čas. Rovnaké rozhranie neskôr použije ORCHIDEA na prehrávanie (snímky NV12 idú
//! cez dmabuf priamo do roviny VD1 obvodu obrazu, bez kopírovania).
//!
//! Rozloženie štruktúr je podľa `include/uapi/linux/videodev2.h` pre 64-bitové jadro (aarch64); na 32-bitových
//! systémoch sa modul neprekladá.

use crate::sys;
use crate::video::{Obraz, OdtlackyToku, porovnaj};
use std::ffi::c_ulong;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

const fn io(smer: u32, nr: u32, velkost: usize) -> c_ulong {
    ((smer << 30) | ((velkost as u32) << 16) | (0x56 << 8) | nr) as c_ulong
}
const R: u32 = 2;
const W: u32 = 1;
const RW: u32 = 3;

/// `struct v4l2_capability`
#[repr(C)]
#[derive(Clone, Copy)]
struct Schopnosti {
    ovladac: [u8; 16],
    karta: [u8; 32],
    zbernica: [u8; 32],
    verzia: u32,
    schopnosti: u32,
    schopnosti_zariadenia: u32,
    rezerva: [u32; 3],
}

/// `struct v4l2_fmtdesc`
#[repr(C)]
#[derive(Clone, Copy)]
struct PopisFormatu {
    index: u32,
    typ: u32,
    priznaky: u32,
    popis: [u8; 32],
    fourcc: u32,
    mbus: u32,
    rezerva: [u32; 3],
}

/// `struct v4l2_frmsizeenum` (spojitý rozsah: min šírka, max šírka, krok, min výška, max výška, krok)
#[repr(C)]
#[derive(Clone, Copy)]
struct Velkosti {
    index: u32,
    fourcc: u32,
    typ: u32,
    hodnoty: [u32; 6],
    rezerva: [u32; 2],
}

/// `struct v4l2_plane_pix_format`
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct FormatRoviny {
    velkost: u32,
    riadok: u32,
    rezerva: [u16; 6],
}

/// `struct v4l2_pix_format_mplane`
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct FormatObrazu {
    sirka: u32,
    vyska: u32,
    fourcc: u32,
    pole: u32,
    farby: u32,
    roviny: [FormatRoviny; 8],
    pocet_rovin: u8,
    priznaky: u8,
    ycbcr: u8,
    kvantovanie: u8,
    prenos: u8,
    rezerva: [u8; 7],
}

/// `struct v4l2_format` (únia formátov má 200 bajtov a zarovnanie 8)
#[repr(C)]
#[derive(Clone, Copy)]
struct Format {
    typ: u32,
    _vypln: u32,
    mp: FormatObrazu,
    zvysok: [u8; 8],
}

/// `struct v4l2_requestbuffers`
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Ziadost {
    pocet: u32,
    typ: u32,
    pamat: u32,
    schopnosti: u32,
    priznaky: u8,
    rezerva: [u8; 3],
}

/// `struct v4l2_plane`
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rovina {
    pouzite: u32,
    dlzka: u32,
    posun: u64,
    posun_dat: u32,
    rezerva: [u32; 11],
}

/// `struct v4l2_buffer` (64-bitové jadro – čas ako dve 64-bitové čísla)
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Buffer {
    index: u32,
    typ: u32,
    pouzite: u32,
    priznaky: u32,
    pole: u32,
    _vypln: u32,
    cas_s: i64,
    cas_us: i64,
    casovy_kod: [u32; 4],
    poradie: u32,
    pamat: u32,
    roviny: u64,
    pocet_rovin: u32,
    rezerva2: u32,
    poziadavka: u32,
    _vypln2: u32,
}

/// `struct v4l2_event_subscription`
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Odber {
    typ: u32,
    id: u32,
    priznaky: u32,
    rezerva: [u32; 5],
}

/// `struct v4l2_event`
#[repr(C)]
#[derive(Clone, Copy)]
struct Udalost {
    typ: u32,
    _vypln: u32,
    data: [u64; 8],
    cakajuce: u32,
    poradie: u32,
    cas_s: i64,
    cas_ns: i64,
    id: u32,
    rezerva: [u32; 8],
    _vypln2: u32,
}

/// `struct v4l2_decoder_cmd`
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PrikazDekodera {
    prikaz: u32,
    priznaky: u32,
    data: [u32; 16],
}

/// `struct v4l2_control`
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Ovladanie {
    id: u32,
    hodnota: i32,
}

const QUERYCAP: c_ulong = io(R, 0, size_of::<Schopnosti>());
const ENUM_FMT: c_ulong = io(RW, 2, size_of::<PopisFormatu>());
const G_FMT: c_ulong = io(RW, 4, size_of::<Format>());
const S_FMT: c_ulong = io(RW, 5, size_of::<Format>());
const REQBUFS: c_ulong = io(RW, 8, size_of::<Ziadost>());
const QUERYBUF: c_ulong = io(RW, 9, size_of::<Buffer>());
const QBUF: c_ulong = io(RW, 15, size_of::<Buffer>());
const DQBUF: c_ulong = io(RW, 17, size_of::<Buffer>());
const STREAMON: c_ulong = io(W, 18, size_of::<i32>());
const STREAMOFF: c_ulong = io(W, 19, size_of::<i32>());
const G_CTRL: c_ulong = io(RW, 27, size_of::<Ovladanie>());
const ENUM_FRAMESIZES: c_ulong = io(RW, 74, size_of::<Velkosti>());
const DQEVENT: c_ulong = io(R, 89, size_of::<Udalost>());
const SUBSCRIBE_EVENT: c_ulong = io(W, 90, size_of::<Odber>());
const DECODER_CMD: c_ulong = io(RW, 96, size_of::<PrikazDekodera>());

const VYSTUP: u32 = 9; // V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE – snímky z dekodéra
const VSTUP: u32 = 10; // V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE – tok do dekodéra
const MMAP: u32 = 1;
const POLE_ZIADNE: u32 = 1;
const CAP_M2M_MPLANE: u32 = 0x4000;
const CAP_DEVICE_CAPS: u32 = 0x8000_0000;
const UDALOST_EOS: u32 = 2;
const UDALOST_ZMENA_ZDROJA: u32 = 5;
const BUF_POSLEDNY: u32 = 0x0010_0000;
const BUF_CHYBA: u32 = 0x40;
const MIN_BUFFROV_VYSTUPU: u32 = 0x0098_0927;
const PRIKAZ_STOP: u32 = 1;
const PRIKAZ_START: u32 = 0;

/// Kód formátu (fourcc) zo štyroch znakov.
pub const fn fourcc(k: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*k)
}
pub const H264: u32 = fourcc(b"H264");
pub const HEVC: u32 = fourcc(b"HEVC");
pub const NV12M: u32 = fourcc(b"NM12");
/// NV12 v jednej rovine (farba hneď za jasom).
pub const NV12: u32 = fourcc(b"NV12");

/// Kód formátu ako text (napr. „H264“, „VP90“).
pub fn nazov(f: u32) -> String {
    f.to_le_bytes().iter().map(|&c| if c.is_ascii_graphic() { c as char } else { '?' }).collect()
}

fn text(b: &[u8]) -> String {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..n]).into_owned()
}

/// Formát, ktorý dekodér prijíma.
#[derive(Debug, Clone, PartialEq)]
pub struct FormatDekodera {
    pub fourcc: u32,
    pub popis: String,
    /// najväčšie rozlíšenie (šírka, výška)
    pub max: Option<(u32, u32)>,
}

/// Nájdený hardvérový dekodér.
#[derive(Debug, Clone, PartialEq)]
pub struct Dekoder {
    pub cesta: String,
    pub ovladac: String,
    pub karta: String,
    pub formaty: Vec<FormatDekodera>,
}

impl Dekoder {
    pub fn vie(&self, f: u32) -> bool {
        self.formaty.iter().any(|x| x.fourcc == f)
    }

    /// Riadok do záznamu: „meson-vdec: H.264 do 3840×2160 · VP9 do 3840×2160 · …“
    pub fn popis(&self) -> String {
        let f: Vec<String> = self
            .formaty
            .iter()
            .map(|f| match f.max {
                Some((s, v)) => format!("{} do {s}×{v}", nazov(f.fourcc)),
                None => nazov(f.fourcc),
            })
            .collect();
        format!("{} ({}): {}", self.ovladac, self.cesta, f.join(" · "))
    }
}

fn otvor(cesta: &str) -> io::Result<File> {
    // O_NONBLOCK – výber hotového buffra nečaká (čaká sa cez poll)
    OpenOptions::new().read(true).write(true).custom_flags(0o4000).open(cesta)
}

/// Nájde dekodér videa (zariadenie mem2mem s komprimovanými formátmi na vstupe) medzi `/dev/video*`.
pub fn najdi() -> Option<Dekoder> {
    for i in 0..16 {
        let cesta = format!("/dev/video{i}");
        let Ok(f) = otvor(&cesta) else { continue };
        let fd = f.as_raw_fd();
        let mut s = Schopnosti {
            ovladac: [0; 16],
            karta: [0; 32],
            zbernica: [0; 32],
            verzia: 0,
            schopnosti: 0,
            schopnosti_zariadenia: 0,
            rezerva: [0; 3],
        };
        if sys::ioctl_struct(fd, QUERYCAP, &mut s).is_err() {
            continue;
        }
        let caps = if s.schopnosti & CAP_DEVICE_CAPS != 0 { s.schopnosti_zariadenia } else { s.schopnosti };
        if caps & CAP_M2M_MPLANE == 0 {
            continue;
        }
        let mut formaty = Vec::new();
        for index in 0..32 {
            let mut p = PopisFormatu {
                index,
                typ: VSTUP,
                priznaky: 0,
                popis: [0; 32],
                fourcc: 0,
                mbus: 0,
                rezerva: [0; 3],
            };
            if sys::ioctl_struct(fd, ENUM_FMT, &mut p).is_err() {
                break;
            }
            // len komprimované formáty (príznak V4L2_FMT_FLAG_COMPRESSED) – to je dekodér
            if p.priznaky & 1 == 0 {
                continue;
            }
            let mut v = Velkosti { index: 0, fourcc: p.fourcc, typ: 0, hodnoty: [0; 6], rezerva: [0; 2] };
            let max = match sys::ioctl_struct(fd, ENUM_FRAMESIZES, &mut v) {
                // 1 = pevné rozmery (šírka, výška), 2/3 = rozsah (min, max, krok …)
                Ok(()) if v.typ == 1 => Some((v.hodnoty[0], v.hodnoty[1])),
                Ok(()) => Some((v.hodnoty[1], v.hodnoty[4])),
                Err(_) => None,
            };
            formaty.push(FormatDekodera { fourcc: p.fourcc, popis: text(&p.popis), max });
        }
        if !formaty.is_empty() {
            return Some(Dekoder { cesta, ovladac: text(&s.ovladac), karta: text(&s.karta), formaty });
        }
    }
    None
}

/// Buffer s namapovanými rovinami.
struct Buf {
    mapy: Vec<sys::Mapa>,
    dlzky: Vec<u32>,
}

fn ziadaj(fd: i32, typ: u32, pocet: u32) -> io::Result<u32> {
    let mut z = Ziadost { pocet, typ, pamat: MMAP, ..Default::default() };
    sys::ioctl_struct(fd, REQBUFS, &mut z)?;
    Ok(z.pocet)
}

fn mapuj(fd: i32, typ: u32, pocet: u32, rovin: usize) -> io::Result<Vec<Buf>> {
    (0..pocet)
        .map(|index| {
            let mut roviny = [Rovina::default(); 4];
            let mut b = Buffer {
                index,
                typ,
                pamat: MMAP,
                roviny: sys::adresa(&mut roviny[..rovin]),
                pocet_rovin: rovin as u32,
                ..Default::default()
            };
            sys::ioctl_struct(fd, QUERYBUF, &mut b)?;
            let mut mapy = Vec::new();
            let mut dlzky = Vec::new();
            for r in &roviny[..rovin] {
                mapy.push(sys::Mapa::otvor(fd, r.dlzka as usize, r.posun & 0xFFFF_FFFF)?);
                dlzky.push(r.dlzka);
            }
            Ok(Buf { mapy, dlzky })
        })
        .collect()
}

fn zarad(fd: i32, typ: u32, index: u32, buf: &Buf, pouzite: &[u32], cas_us: i64) -> io::Result<()> {
    zarad_dlzky(fd, typ, index, &buf.dlzky, pouzite, cas_us)
}

fn zarad_dlzky(fd: i32, typ: u32, index: u32, dlzky: &[u32], pouzite: &[u32], cas_us: i64) -> io::Result<()> {
    let mut roviny = [Rovina::default(); 4];
    for (i, r) in roviny.iter_mut().enumerate().take(dlzky.len()) {
        r.dlzka = dlzky[i];
        r.pouzite = pouzite.get(i).copied().unwrap_or(0);
    }
    let n = dlzky.len();
    let mut b = Buffer {
        index,
        typ,
        pamat: MMAP,
        pole: POLE_ZIADNE,
        cas_us,
        roviny: sys::adresa(&mut roviny[..n]),
        pocet_rovin: n as u32,
        ..Default::default()
    };
    sys::ioctl_struct(fd, QBUF, &mut b)
}

/// Vyberie hotový buffer: (index, príznaky, použité bajty rovín); `None`, keď ešte nie je.
/// Vybraný buffer: (index, príznaky, použité bajty rovín, časová značka v µs).
type Vybrany = (u32, u32, [u32; 4], i64);

fn vyber(fd: i32, typ: u32, rovin: usize) -> io::Result<Option<Vybrany>> {
    let mut roviny = [Rovina::default(); 4];
    let mut b = Buffer {
        typ,
        pamat: MMAP,
        roviny: sys::adresa(&mut roviny[..rovin]),
        pocet_rovin: rovin as u32,
        ..Default::default()
    };
    match sys::ioctl_raz(fd, DQBUF, &mut b) {
        Ok(()) => {
            let mut p = [0u32; 4];
            for (i, r) in roviny.iter().enumerate().take(rovin) {
                p[i] = r.pouzite;
            }
            Ok(Some((b.index, b.priznaky, p, b.cas_s * 1_000_000 + b.cas_us)))
        }
        Err(e) if e.raw_os_error() == Some(11) => Ok(None),
        // EPIPE: po poslednom buffri (dekodér zastavený)
        Err(e) if e.raw_os_error() == Some(32) => Ok(None),
        Err(e) => Err(e),
    }
}

fn prud(fd: i32, typ: u32, zapni: bool) -> io::Result<()> {
    let mut t = typ as i32;
    sys::ioctl_struct(fd, if zapni { STREAMON } else { STREAMOFF }, &mut t)
}

fn format(fd: i32, typ: u32) -> io::Result<Format> {
    let mut f = Format { typ, _vypln: 0, mp: FormatObrazu::default(), zvysok: [0; 8] };
    sys::ioctl_struct(fd, G_FMT, &mut f)?;
    Ok(f)
}

/// Snímky dekodéra v NV12, ktoré obrazovka zobrazí bez kópie: najprv dve roviny (NV12M – meson-vdec), potom jedna
/// rovina (NV12 – bcm2835-codec NV12M nevie a ponechal by si YU12; RPi 3 B+ 30. 11. 2026: „dekodér dáva YU12 –
/// obrazovka chce NV12“). Vráti formát, ktorý dekodér prijal (ak ani jeden, jeho vlastný).
fn nastav_nv12(fd: i32, sirka: u32, vyska: u32) -> io::Result<Format> {
    for (fourcc, rovin) in [(NV12M, 2), (NV12, 1)] {
        let mut f = Format { typ: VYSTUP, _vypln: 0, mp: FormatObrazu::default(), zvysok: [0; 8] };
        f.mp.sirka = sirka;
        f.mp.vyska = vyska;
        f.mp.fourcc = fourcc;
        f.mp.pocet_rovin = rovin;
        if sys::ioctl_struct(fd, S_FMT, &mut f).is_ok() && f.mp.fourcc == fourcc {
            return Ok(f);
        }
    }
    format(fd, VYSTUP)
}

/// Výsledok skúšky dekodéra.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Vysledok {
    /// dekódovaných snímok
    pub snimok: usize,
    /// z nich presných (bit po bite)
    pub presnych: usize,
    /// prvá odchýlka (snímka, rovina, riadok, stĺpec, čakané → dekódované)
    pub prva_chyba: Option<String>,
    /// čas od spustenia po poslednú snímku
    pub ms: u64,
    /// rozmery hlásené dekodérom
    pub rozmer: (u32, u32),
    /// zmien zdroja (udalosť SOURCE_CHANGE)
    pub zmien: u32,
    /// R225: ku každému výstupu najbližší vzor (index, počet odlišných bodov) – ukáže vynechané, zdvojené alebo
    /// prehodené snímky a posun, nielen „0/8 presne“
    pub poradie: Vec<(usize, usize, i64)>,
    /// R246: výstupné buffre pripravené bez udalosti zmeny zdroja (dekodér ju do 1 s neohlásil)
    pub bez_udalosti: bool,
}

impl Vysledok {
    pub fn popis(&self, cakanych: usize) -> String {
        let mut t = format!(
            "{}/{} snímok presne, {} ms, {}×{}",
            self.presnych, cakanych, self.ms, self.rozmer.0, self.rozmer.1
        );
        if self.snimok != cakanych {
            t += &format!(" (dekódovaných {})", self.snimok);
        }
        if self.bez_udalosti {
            t += " · výstupy bez udalosti zmeny zdroja (po 1 s, R246)";
        }
        if let Some(c) = &self.prva_chyba {
            t += &format!(" – prvá chyba: {c}");
        }
        if self.presnych < self.snimok && !self.poradie.is_empty() {
            let p: Vec<String> = self
                .poradie
                .iter()
                .enumerate()
                .map(|(i, &(vzor, chyb, jednotka))| {
                    let zhoda = if chyb == 0 { "✓".to_string() } else { format!("({chyb})") };
                    format!("{}[tok {jednotka}]→{}{zhoda}", i + 1, vzor + 1)
                })
                .collect();
            t += &format!(" · výstup[časová značka = číslo jednotky toku]→najbližší vzor: {}", p.join(" "));
        }
        t
    }
}

/// Snímky NV12 z dekodéra.
struct Vystupy {
    bufy: Vec<Buf>,
    sirka: u32,
    vyska: u32,
    riadok_y: u32,
    riadok_uv: u32,
}

fn priprav_vystupy(fd: i32) -> io::Result<Vystupy> {
    let f = format(fd, VYSTUP)?;
    let mut min = Ovladanie { id: MIN_BUFFROV_VYSTUPU, hodnota: 0 };
    let min = if sys::ioctl_struct(fd, G_CTRL, &mut min).is_ok() { min.hodnota.max(1) as u32 } else { 2 };
    let pocet = ziadaj(fd, VYSTUP, (min + 2).max(4))?;
    let rovin = (f.mp.pocet_rovin as usize).clamp(1, 2);
    let bufy = mapuj(fd, VYSTUP, pocet, rovin)?;
    for (i, b) in bufy.iter().enumerate() {
        zarad(fd, VYSTUP, i as u32, b, &[], 0)?;
    }
    prud(fd, VYSTUP, true)?;
    Ok(Vystupy {
        bufy,
        sirka: f.mp.sirka,
        vyska: f.mp.vyska,
        riadok_y: f.mp.roviny[0].riadok.max(f.mp.sirka),
        riadok_uv: f.mp.roviny[1].riadok.max(f.mp.sirka),
    })
}

/// Porovnanie jednej dekódovanej snímky s čakaným výsledkom.
pub struct Porovnanie {
    pub presna: bool,
    /// R225: najbližšia čakaná snímka a miera rozdielu (body alebo rady makroblokov)
    pub najblizsi: (usize, usize),
    /// popis prvej chyby (len pri `podrobne`)
    pub chyba: Option<String>,
}

/// Čakaný výsledok skúšky: presne známe obrazy vlastných tokov alebo odtlačky snímok od rozhodcu (A13, x264).
pub trait Cakane {
    fn rozmer(&self) -> (usize, usize);
    fn pocet(&self) -> usize;
    fn porovnaj(&self, i: usize, y: &[u8], cb: &[u8], cr: &[u8], podrobne: bool) -> Porovnanie;
}

impl Cakane for OdtlackyToku {
    fn rozmer(&self) -> (usize, usize) {
        (self.sirka, self.vyska)
    }
    fn pocet(&self) -> usize {
        self.snimky.len()
    }
    fn porovnaj(&self, i: usize, y: &[u8], cb: &[u8], cr: &[u8], podrobne: bool) -> Porovnanie {
        let (presna, najblizsi, chyba) = self.porovnaj_snimku(i, y, cb, cr, podrobne);
        Porovnanie { presna, najblizsi, chyba }
    }
}

impl Cakane for [Obraz] {
    fn rozmer(&self) -> (usize, usize) {
        (self[0].sirka, self[0].vyska)
    }
    fn pocet(&self) -> usize {
        self.len()
    }
    fn porovnaj(&self, i: usize, y: &[u8], cb: &[u8], cr: &[u8], podrobne: bool) -> Porovnanie {
        let cakane = self;
        let c = &cakane[i];
        let (chyb, prva) = porovnaj(c, y, cb, cr);
        // R225: najbližší vzor (pri zhode vlastný index)
        let najblizsi = if chyb == 0 {
            (i, 0)
        } else {
            cakane
                .iter()
                .enumerate()
                .filter(|(_, o)| o.sirka == c.sirka && o.vyska == c.vyska)
                .map(|(k, o)| (k, porovnaj(o, y, cb, cr).0))
                .min_by_key(|&(_, n)| n)
                .unwrap_or((i, chyb))
        };
        if chyb == 0 || !podrobne {
            return Porovnanie { presna: chyb == 0, najblizsi, chyba: None };
        }
        // R225: ako vyzerá chybná snímka – nezapísaná (samé 0/255) alebo iný obsah
        let n = y.len().max(1) as f64;
        let priemer = y.iter().map(|&b| b as f64).sum::<f64>() / n;
        let nuly = y.iter().filter(|&&b| b == 0).count() as f64 / n * 100.0;
        let plne = y.iter().filter(|&&b| b == 255).count() as f64 / n * 100.0;
        let riadkov_ok = (0..c.vyska)
            .take_while(|&r| {
                y.get(r * c.sirka..(r + 1) * c.sirka) == Some(&c.y[r * c.sirka..(r + 1) * c.sirka])
            })
            .count();
        // R237: ktoré riadky v rámci makrobloku sú chybné (Y 0–15, Cb 0–7)
        let zle_y = crate::video::chybne_riadky_bloku(&c.y, y, c.sirka, 16);
        let zle_cb = crate::video::chybne_riadky_bloku(&c.cb, cb, c.sirka / 2, 8);
        // R237: pôvod prvých chybných riadkov jasu (stará snímka? posunutý riadok? stála hodnota?)
        let povod: Vec<String> = (0..c.vyska.min(y.len() / c.sirka.max(1)))
            .filter(|&r| y[r * c.sirka..(r + 1) * c.sirka] != c.y[r * c.sirka..(r + 1) * c.sirka])
            .take(6)
            .map(|r| {
                let p = crate::video::povod_riadku(cakane, &y[r * c.sirka..(r + 1) * c.sirka]);
                format!("r{r}={p}")
            })
            .collect();
        // R239: ukážka prvého chybného riadka jasu – 8 bodov od prvého rozdielu (čakané → prišlo)
        let ukazka = (0..c.vyska.min(y.len() / c.sirka.max(1)))
            .find_map(|r| {
                let (zr, sr) = (&c.y[r * c.sirka..(r + 1) * c.sirka], &y[r * c.sirka..(r + 1) * c.sirka]);
                let st = (0..c.sirka).find(|&i| zr[i] != sr[i])?;
                let k = (st + 8).min(c.sirka);
                let cisla = |v: &[u8]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
                Some(format!("r{r} s{st}: {} → {}", cisla(&zr[st..k]), cisla(&sr[st..k])))
            })
            .unwrap_or_default();
        let chyba = prva.map(|(rov, r, s, a, b)| {
            format!(
                "snímka {} {rov} riadok {r} stĺpec {s}: {a} → {b} ({chyb} bodov; Y priemer {priemer:.0}, \
                 nuly {nuly:.0} %, 255 {plne:.0} %, presných riadkov zhora {riadkov_ok}; chybné riadky \
                 makroblokov Y {zle_y}, Cb {zle_cb}; pôvod riadkov (táto = s{}) {}; ukážka {ukazka}",
                i + 1,
                i + 1,
                povod.join(" "),
            )
        });
        Porovnanie { presna: false, najblizsi, chyba }
    }
}

/// Skúška dekodéra: pošle prístupové jednotky `jednotky` (formát `fourcc`) a porovná vrátené snímky so
/// vzorom `cakane` bit po bite. Najviac `limit` času; dekodér sa vždy zastaví a uvoľní.
pub fn skus(
    cesta: &str,
    fourcc: u32,
    jednotky: &[Vec<u8>],
    cakane: &[Obraz],
    limit: Duration,
    po_udalosti: bool,
) -> io::Result<Vysledok> {
    skus_s(cesta, fourcc, jednotky, cakane, limit, po_udalosti)
}

/// Skúška dekodéra s ľubovoľným čakaným výsledkom (vzory alebo odtlačky snímok).
pub fn skus_s<C: Cakane + ?Sized>(
    cesta: &str,
    fourcc: u32,
    jednotky: &[Vec<u8>],
    cakane: &C,
    limit: Duration,
    po_udalosti: bool,
) -> io::Result<Vysledok> {
    let subor = otvor(cesta)?;
    let fd = subor.as_raw_fd();
    let (sirka, vyska) = cakane.rozmer();
    let (sirka, vyska) = (sirka as u32, vyska as u32);
    let najvacsia = jednotky.iter().map(|j| j.len()).max().unwrap_or(0) as u32;

    // vstup: komprimovaný tok, jedna rovina
    let mut f = Format { typ: VSTUP, _vypln: 0, mp: FormatObrazu::default(), zvysok: [0; 8] };
    f.mp.sirka = sirka;
    f.mp.vyska = vyska;
    f.mp.fourcc = fourcc;
    f.mp.pocet_rovin = 1;
    f.mp.roviny[0].velkost = (najvacsia + 4096).max(1 << 20);
    sys::ioctl_struct(fd, S_FMT, &mut f)?;
    // výstup: NV12 v dvoch rovinách
    let mut f = Format { typ: VYSTUP, _vypln: 0, mp: FormatObrazu::default(), zvysok: [0; 8] };
    f.mp.sirka = sirka;
    f.mp.vyska = vyska;
    f.mp.fourcc = NV12M;
    f.mp.pocet_rovin = 2;
    sys::ioctl_struct(fd, S_FMT, &mut f)?;
    for typ in [UDALOST_ZMENA_ZDROJA, UDALOST_EOS] {
        let mut o = Odber { typ, ..Default::default() };
        sys::ioctl_struct(fd, SUBSCRIBE_EVENT, &mut o)?;
    }

    let pocet_vstupov = ziadaj(fd, VSTUP, 2)?;
    let mut vstupy = mapuj(fd, VSTUP, pocet_vstupov, 1)?;
    let mut volne: Vec<u32> = (0..pocet_vstupov).collect();
    // R246: výstupné buffre až po udalosti zmeny zdroja – postup normy V4L2 pre stavový dekodér (najprv tok,
    // dekodér rozoberie hlavičky a ohlási rozmery a počet snímok, potom výstupy). Predtým boli pripravené vopred
    // a pri malých snímkach (Intra 16×16 DC, 0,7–4 KB) dekodér zapísal 1. snímku ešte do starých buffrov, ktoré
    // klient pri zmene zdroja uvoľnil → 1. snímka celá zlá (Odroid C4 27. 11., ostatné presné).
    // `po_udalosti` = false: výstupy vopred ako doteraz (HEVC, kým B nedokončí koniec toku – jedna zmena naraz).
    let mut vystupy: Option<Vystupy> = if po_udalosti { None } else { Some(priprav_vystupy(fd)?) };
    let mut vstup_od: Option<Instant> = None;

    let start = Instant::now();
    let mut v = Vysledok::default();
    let mut dalsia = 0usize;
    let mut zastaveny = false;
    let mut prud_vstupu = false;
    let mut chyba: Option<io::Error> = None;

    'hlavna: while start.elapsed() < limit && v.snimok < cakane.pocet() {
        // tok do dekodéra – kým sú voľné buffre
        while dalsia < jednotky.len() {
            let Some(i) = volne.pop() else { break };
            let tok = &jednotky[dalsia];
            let buf = &mut vstupy[i as usize];
            if tok.len() > buf.dlzky[0] as usize {
                chyba = Some(io::Error::new(io::ErrorKind::InvalidInput, "tok je väčší ako buffer dekodéra"));
                break 'hlavna;
            }
            buf.mapy[0].bajty()[..tok.len()].copy_from_slice(tok);
            if let Err(e) = zarad(fd, VSTUP, i, buf, &[tok.len() as u32], dalsia as i64 + 1) {
                chyba = Some(e);
                break 'hlavna;
            }
            dalsia += 1;
            if !prud_vstupu {
                if let Err(e) = prud(fd, VSTUP, true) {
                    chyba = Some(e);
                    break 'hlavna;
                }
                prud_vstupu = true;
                vstup_od = Some(Instant::now());
            }
        }
        // R246: dekodér zmenu zdroja do 1 s neohlásil – výstupy aj tak (inak by skúška stála)
        if vystupy.is_none() && vstup_od.is_some_and(|t| t.elapsed() >= Duration::from_secs(1)) {
            match priprav_vystupy(fd) {
                Ok(n) => {
                    vystupy = Some(n);
                    v.bez_udalosti = true;
                }
                Err(e) => {
                    chyba = Some(e);
                    break 'hlavna;
                }
            }
        }
        // všetko odoslané → dekodér nech vydá aj zvyšné snímky (R246: až keď beží aj výstup – inak ovládač
        // príkaz STOP ignoruje a zvyšok by nevyprázdnil)
        if dalsia == jednotky.len() && !zastaveny && prud_vstupu && vystupy.is_some() {
            let mut p = PrikazDekodera { prikaz: PRIKAZ_STOP, ..Default::default() };
            let _ = sys::ioctl_struct(fd, DECODER_CMD, &mut p);
            zastaveny = true;
        }
        let zostava = limit.saturating_sub(start.elapsed()).as_millis() as u64;
        let r = match sys::cakaj_na(fd, 1 | 2 | 4, zostava.min(if vystupy.is_none() { 50 } else { 500 })) {
            Ok(r) => r,
            Err(e) => {
                chyba = Some(e);
                break;
            }
        };
        // R246: bez výstupu poll hlási chybu hneď (žiadny buffer v rade) – nečakať naprázdno v slučke
        if vystupy.is_none() && r & 2 == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
        // udalosti: zmena zdroja (rozmery / počet snímok, ktoré dekodér potrebuje)
        if r & 2 != 0 {
            let mut u = Udalost {
                typ: 0,
                _vypln: 0,
                data: [0; 8],
                cakajuce: 0,
                poradie: 0,
                cas_s: 0,
                cas_ns: 0,
                id: 0,
                rezerva: [0; 8],
                _vypln2: 0,
            };
            while sys::ioctl_raz(fd, DQEVENT, &mut u).is_ok() {
                if u.typ == UDALOST_ZMENA_ZDROJA {
                    v.zmien += 1;
                    if vystupy.is_some() {
                        let _ = prud(fd, VYSTUP, false);
                        drop(vystupy.take());
                        let _ = ziadaj(fd, VYSTUP, 0);
                    }
                    match priprav_vystupy(fd) {
                        Ok(n) => vystupy = Some(n),
                        Err(e) => {
                            chyba = Some(e);
                            break 'hlavna;
                        }
                    }
                }
                if u.typ == UDALOST_EOS && v.snimok >= cakane.pocet() {
                    break 'hlavna;
                }
            }
        }
        // vrátené buffre toku
        while let Ok(Some((i, _, _, _))) = vyber(fd, VSTUP, 1) {
            volne.push(i);
        }
        // hotové snímky
        if let Some(vy) = vystupy.as_mut() {
            loop {
                let (i, priznaky, _, cas) = match vyber(fd, VYSTUP, vy.bufy[0].mapy.len()) {
                    Ok(Some(x)) => x,
                    Ok(None) => break,
                    Err(e) => {
                        chyba = Some(e);
                        break 'hlavna;
                    }
                };
                let posledny = priznaky & BUF_POSLEDNY != 0;
                let buf = &mut vy.bufy[i as usize];
                let obsah = buf.dlzky[0] > 0 && priznaky & BUF_CHYBA == 0;
                if obsah && v.snimok < cakane.pocet() {
                    v.rozmer = (vy.sirka, vy.vyska);
                    let (cs, cv) = cakane.rozmer();
                    let (y, cb, cr) = rozbal_nv12(buf, cs, cv, vy.riadok_y as usize, vy.riadok_uv as usize);
                    let p = cakane.porovnaj(v.snimok, &y, &cb, &cr, v.prva_chyba.is_none());
                    if v.poradie.len() < 16 {
                        v.poradie.push((p.najblizsi.0, p.najblizsi.1, cas));
                    }
                    if p.presna {
                        v.presnych += 1;
                    } else if v.prva_chyba.is_none() {
                        v.prva_chyba = p
                            .chyba
                            .map(|c| format!("{c}; riadok Y {} B, UV {} B)", vy.riadok_y, vy.riadok_uv));
                    }
                    v.snimok += 1;
                    v.ms = start.elapsed().as_millis() as u64;
                }
                if posledny {
                    break 'hlavna;
                }
                let _ = zarad(fd, VYSTUP, i, buf, &[], 0);
            }
        }
    }
    let _ = prud(fd, VSTUP, false);
    let _ = prud(fd, VYSTUP, false);
    drop(vystupy);
    drop(vstupy);
    drop(subor);
    match chyba {
        Some(e) if v.snimok == 0 => Err(e),
        _ => Ok(v),
    }
}

/// NV12 (Y a striedavé Cb/Cr) s dĺžkou riadkov `riadok_*` → tri roviny bez zarovnania.
fn rozbal_nv12(
    buf: &mut Buf,
    sirka: usize,
    vyska: usize,
    riadok_y: usize,
    riadok_uv: usize,
) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let mut y = Vec::with_capacity(sirka * vyska);
    let mut cb = Vec::with_capacity(sirka * vyska / 4);
    let mut cr = Vec::with_capacity(sirka * vyska / 4);
    let jedna_rovina = buf.mapy.len() == 1;
    let (rov_y, rov_uv) = if jedna_rovina {
        let vsetko = buf.mapy[0].bajty();
        let (a, b) = vsetko.split_at(riadok_y * vyska);
        (a.to_vec(), b.to_vec())
    } else {
        (buf.mapy[0].bajty().to_vec(), buf.mapy[1].bajty().to_vec())
    };
    for r in 0..vyska {
        if let Some(riadok) = rov_y.get(r * riadok_y..r * riadok_y + sirka) {
            y.extend_from_slice(riadok);
        }
    }
    for r in 0..vyska / 2 {
        if let Some(riadok) = rov_uv.get(r * riadok_uv..r * riadok_uv + sirka) {
            for p in riadok.chunks_exact(2) {
                cb.push(p[0]);
                cr.push(p[1]);
            }
        }
    }
    (y, cb, cr)
}

// ---------------------------------------------------------------------------------------------------------------
// A6 – prúd dekodéra na prehrávanie filmu: pakety R5a (z jadra prehrávania LÝRA, R5d) do OUTPUT, snímky NV12
// z CAPTURE ako dmabuf priamo na rovinu videa KMS – procesor obraz nekopíruje ani nečíta. Neblokuje: všetko
// riadi udalostná slučka prehrávača (poll na deskriptore).
// ---------------------------------------------------------------------------------------------------------------

/// `struct v4l2_exportbuffer`
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Export {
    typ: u32,
    index: u32,
    rovina: u32,
    priznaky: u32,
    fd: i32,
    rezerva: [u32; 11],
}

const EXPBUF: c_ulong = io(RW, 16, size_of::<Export>());
/// dmabuf len na čítanie, zatvorí sa pri exec (O_RDONLY | O_CLOEXEC)
const EXPORT_PRIZNAKY: u32 = 0o2_000_000;

/// Čo sa stalo v dekodéri (z `PrudDekodera::spracuj`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UdalostDekodera {
    /// Dekodér rozobral tok (rozmery, počet snímok) – volajúci zruší staré snímky (obrazovka) a zavolá
    /// `priprav_snimky`.
    ZmenaZdroja,
    /// Dekódovaná snímka v bufferi `index` s časovou značkou `id` (z paketu R5a).
    Snimka { index: u32, id: u64 },
    /// Chybná alebo prázdna snímka – už je späť v dekodéri.
    Chybna,
    /// Posledná snímka po `koniec_toku` – nič ďalšie nepríde.
    Koniec,
}

/// Snímky dekodéra (CAPTURE) ako dmabuf.
pub struct SnimkyDekodera {
    /// Rozmery buffra (výška môže byť zarovnaná, napr. 1088).
    pub sirka: u32,
    pub vyska: u32,
    pub fourcc: u32,
    pub rovin: usize,
    /// Dĺžka riadku jasu a farby v bajtoch.
    pub riadok: [u32; 2],
    dlzky: Vec<Vec<u32>>,
    dmabuf: Vec<Vec<File>>,
    /// Najmenej buffrov snímok podľa dekodéra (V4L2_CID_MIN_BUFFERS_FOR_CAPTURE).
    pub min_buffrov: u32,
}

impl SnimkyDekodera {
    /// Popis pre záznam (A6 – rozbor dekodéra bez TV): formát, rozmer, roviny, riadok, počet a veľkosť buffrov.
    pub fn popis(&self) -> String {
        format!(
            "snimky={} {}x{} rovin={} riadok={} buffrov={} min={} velkost={}",
            nazov(self.fourcc),
            self.sirka,
            self.vyska,
            self.rovin,
            self.riadok[0],
            self.dlzky.len(),
            self.min_buffrov,
            self.dlzky.first().map_or(0, |d| d.iter().sum::<u32>())
        )
    }

    pub fn pocet(&self) -> usize {
        self.dmabuf.len()
    }

    /// (dmabuf, posun, riadok) jasu a farby snímky `i` pre KMS: NV12M = dva dmabuf, NV12 = jeden s posunom.
    pub fn roviny_kms(&self, i: usize) -> Option<[(i32, u32, u32); 2]> {
        let d = self.dmabuf.get(i)?;
        Some(if self.rovin >= 2 && d.len() >= 2 {
            [(d[0].as_raw_fd(), 0, self.riadok[0]), (d[1].as_raw_fd(), 0, self.riadok[1])]
        } else {
            let y = d.first()?.as_raw_fd();
            [(y, 0, self.riadok[0]), (y, self.riadok[0] * self.vyska, self.riadok[1])]
        })
    }
}

/// Stavový dekodér (meson-vdec, bcm2835-codec) ako prúd pre prehrávanie.
pub struct PrudDekodera {
    subor: File,
    vstupy: Vec<Buf>,
    volne: Vec<u32>,
    prud_vstupu: bool,
    vstup_od: Option<Instant>,
    snimky: Option<SnimkyDekodera>,
    zastaveny: bool,
    /// Dekodér neohlásil zmenu zdroja do 1 s – snímky pripravené aj tak (R246).
    pub bez_udalosti: bool,
    /// Koľkokrát dekodér ohlásil zmenu zdroja.
    pub zmien: u32,
}

impl PrudDekodera {
    /// Otvorí dekodér `cesta` pre tok `fourcc` (H264, HEVC) s rozmermi videa z kontajnera (len odhad – skutočné
    /// povie dekodér zmenou zdroja). Buffre toku: 4 × aspoň 2 MiB (kľúčová snímka Blu-ray má do ~1,5 MB).
    pub fn otvor(cesta: &str, fourcc: u32, sirka: u32, vyska: u32) -> io::Result<PrudDekodera> {
        let subor = otvor(cesta)?;
        let fd = subor.as_raw_fd();
        let mut f = Format { typ: VSTUP, _vypln: 0, mp: FormatObrazu::default(), zvysok: [0; 8] };
        f.mp.sirka = sirka;
        f.mp.vyska = vyska;
        f.mp.fourcc = fourcc;
        f.mp.pocet_rovin = 1;
        f.mp.roviny[0].velkost = (sirka * vyska * 3 / 4).max(2 << 20);
        sys::ioctl_struct(fd, S_FMT, &mut f)?;
        if f.mp.fourcc != fourcc {
            return Err(io::Error::other(format!("dekodér neprijal tok {}", nazov(fourcc))));
        }
        nastav_nv12(fd, sirka, vyska)?;
        for typ in [UDALOST_ZMENA_ZDROJA, UDALOST_EOS] {
            let mut o = Odber { typ, ..Default::default() };
            sys::ioctl_struct(fd, SUBSCRIBE_EVENT, &mut o)?;
        }
        let pocet = ziadaj(fd, VSTUP, 4)?;
        let vstupy = mapuj(fd, VSTUP, pocet, 1)?;
        Ok(PrudDekodera {
            subor,
            vstupy,
            volne: (0..pocet).rev().collect(),
            prud_vstupu: false,
            vstup_od: None,
            snimky: None,
            zastaveny: false,
            bez_udalosti: false,
            zmien: 0,
        })
    }

    /// Deskriptor na čakanie: POLLIN (snímka), POLLOUT (voľný buffer toku), POLLPRI (udalosť).
    pub fn fd(&self) -> i32 {
        self.subor.as_raw_fd()
    }

    pub fn snimky(&self) -> Option<&SnimkyDekodera> {
        self.snimky.as_ref()
    }

    /// Voľný buffer toku (index a pamäť) – ostáva voľný, kým sa nezavolá `posli`.
    pub fn volny_vstup(&mut self) -> Option<(u32, &mut [u8])> {
        let i = *self.volne.last()?;
        Some((i, self.vstupy[i as usize].mapy[0].bajty()))
    }

    /// Pošle `dlzka` bajtov z buffra `i` s časovou značkou `id` (R5a – dekodér ju skopíruje k snímke).
    pub fn posli(&mut self, i: u32, dlzka: usize, id: u64) -> io::Result<()> {
        let fd = self.fd();
        let buf = &self.vstupy[i as usize];
        if dlzka > buf.dlzky[0] as usize {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "paket je väčší ako buffer dekodéra"));
        }
        zarad(fd, VSTUP, i, buf, &[dlzka as u32], id as i64)?;
        self.volne.retain(|&x| x != i);
        if !self.prud_vstupu {
            prud(fd, VSTUP, true)?;
            self.prud_vstupu = true;
            self.vstup_od = Some(Instant::now());
        }
        Ok(())
    }

    /// Koniec toku: dekodér vydá zvyšné snímky, posledná nesie príznak (→ `UdalostDekodera::Koniec`).
    /// Až keď bežia snímky (R246 – inak ovládač príkaz ignoruje); inak sa zavolá znova neskôr.
    pub fn koniec_toku(&mut self) -> bool {
        if self.zastaveny {
            return true;
        }
        if !self.prud_vstupu || self.snimky.is_none() {
            return false;
        }
        let mut p = PrikazDekodera { prikaz: PRIKAZ_STOP, ..Default::default() };
        self.zastaveny = sys::ioctl_struct(self.fd(), DECODER_CMD, &mut p).is_ok();
        self.zastaveny
    }

    /// Spracuje, čo dekodér hlási (volať pri každom prebudení – neblokuje).
    pub fn spracuj(&mut self) -> io::Result<Vec<UdalostDekodera>> {
        let fd = self.fd();
        let mut v = Vec::new();
        let mut u = Udalost {
            typ: 0,
            _vypln: 0,
            data: [0; 8],
            cakajuce: 0,
            poradie: 0,
            cas_s: 0,
            cas_ns: 0,
            id: 0,
            rezerva: [0; 8],
            _vypln2: 0,
        };
        while sys::ioctl_raz(fd, DQEVENT, &mut u).is_ok() {
            if u.typ == UDALOST_ZMENA_ZDROJA {
                self.zmien += 1;
                if !v.contains(&UdalostDekodera::ZmenaZdroja) {
                    v.push(UdalostDekodera::ZmenaZdroja);
                }
            }
        }
        // R246: dekodér zmenu zdroja do 1 s neohlásil – snímky aj tak
        if self.snimky.is_none()
            && !v.contains(&UdalostDekodera::ZmenaZdroja)
            && self.vstup_od.is_some_and(|t| t.elapsed() >= Duration::from_secs(1))
        {
            self.bez_udalosti = true;
            v.push(UdalostDekodera::ZmenaZdroja);
        }
        while let Some((i, _, _, _)) = vyber(fd, VSTUP, 1)? {
            if !self.volne.contains(&i) {
                self.volne.push(i);
            }
        }
        if let Some(s) = self.snimky.as_ref() {
            while let Some((i, priznaky, pouzite, cas)) = vyber(fd, VYSTUP, s.rovin)? {
                let posledny = priznaky & BUF_POSLEDNY != 0;
                if pouzite[0] > 0 && priznaky & BUF_CHYBA == 0 {
                    v.push(UdalostDekodera::Snimka { index: i, id: cas.max(0) as u64 });
                } else if !posledny {
                    zarad_dlzky(fd, VYSTUP, i, &s.dlzky[i as usize], &[], 0)?;
                    v.push(UdalostDekodera::Chybna);
                }
                if posledny {
                    v.push(UdalostDekodera::Koniec);
                    break;
                }
            }
        }
        Ok(v)
    }

    /// Pripraví snímky podľa toho, čo dekodér rozobral (po `ZmenaZdroja`; staré snímky musí volajúci najprv
    /// stiahnuť z obrazovky a zrušiť). Počet: najmenej, koľko dekodér žiada, + 3 (zobrazená, prepínaná a jedna
    /// čakajúca), najviac 12 (1080p NV12 = 3 MB na snímku z pamäte CMA).
    pub fn priprav_snimky(&mut self) -> io::Result<()> {
        let fd = self.fd();
        if self.snimky.take().is_some() {
            let _ = prud(fd, VYSTUP, false);
            let _ = ziadaj(fd, VYSTUP, 0);
        }
        let mut f = format(fd, VYSTUP)?;
        if f.mp.fourcc != NV12M && f.mp.fourcc != NV12 {
            // po zmene zdroja niektoré dekodéry (bcm2835-codec) vrátia predvolený formát – znova NV12 v novom rozmere
            f = nastav_nv12(fd, f.mp.sirka, f.mp.vyska)?;
        }
        let mut min = Ovladanie { id: MIN_BUFFROV_VYSTUPU, hodnota: 0 };
        let min = if sys::ioctl_struct(fd, G_CTRL, &mut min).is_ok() { min.hodnota.max(1) as u32 } else { 2 };
        let min_buffrov = min;
        let pocet = ziadaj(fd, VYSTUP, (min + 3).clamp(4, 12))?;
        let rovin = (f.mp.pocet_rovin as usize).clamp(1, 2);
        let mut dlzky = Vec::new();
        let mut dmabuf = Vec::new();
        for index in 0..pocet {
            let mut roviny = [Rovina::default(); 4];
            let mut b = Buffer {
                index,
                typ: VYSTUP,
                pamat: MMAP,
                roviny: sys::adresa(&mut roviny[..rovin]),
                pocet_rovin: rovin as u32,
                ..Default::default()
            };
            sys::ioctl_struct(fd, QUERYBUF, &mut b)?;
            dlzky.push(roviny[..rovin].iter().map(|r| r.dlzka).collect::<Vec<u32>>());
            let mut d = Vec::new();
            for rovina in 0..rovin as u32 {
                let mut e =
                    Export { typ: VYSTUP, index, rovina, priznaky: EXPORT_PRIZNAKY, ..Default::default() };
                sys::ioctl_struct(fd, EXPBUF, &mut e)?;
                d.push(sys::novy_deskriptor(e.fd)?);
            }
            dmabuf.push(d);
        }
        for (i, d) in dlzky.iter().enumerate() {
            zarad_dlzky(fd, VYSTUP, i as u32, d, &[], 0)?;
        }
        prud(fd, VYSTUP, true)?;
        self.snimky = Some(SnimkyDekodera {
            sirka: f.mp.sirka,
            vyska: f.mp.vyska,
            fourcc: f.mp.fourcc,
            rovin,
            riadok: [f.mp.roviny[0].riadok.max(f.mp.sirka), f.mp.roviny[1].riadok.max(f.mp.sirka)],
            dlzky,
            dmabuf,
            min_buffrov,
        });
        Ok(())
    }

    /// Posun v súbore (A8): tok sa preruší – všetky buffre toku späť (STREAMOFF), dekodér zabudne rozpracované;
    /// ďalší paket (s `prerusenie` a sadami parametrov, R5a) ho znova spustí. Po koncovom príkaze sa dekodér
    /// znova naštartuje (V4L2_DEC_CMD_START). Snímky (CAPTURE) ostávajú – tie, ktoré drží volajúci, vráti sám.
    pub fn vyprazdni(&mut self) -> io::Result<()> {
        let fd = self.fd();
        if self.prud_vstupu {
            prud(fd, VSTUP, false)?;
            self.prud_vstupu = false;
        }
        self.volne = (0..self.vstupy.len() as u32).rev().collect();
        if self.zastaveny {
            let mut p = PrikazDekodera { prikaz: PRIKAZ_START, ..Default::default() };
            let _ = sys::ioctl_struct(fd, DECODER_CMD, &mut p);
            self.zastaveny = false;
        }
        Ok(())
    }

    /// Vráti snímku `index` dekodéru (po zobrazení alebo vynechaní).
    pub fn vrat(&mut self, index: u32) -> io::Result<()> {
        let Some(s) = self.snimky.as_ref() else { return Ok(()) };
        let Some(d) = s.dlzky.get(index as usize) else { return Ok(()) };
        zarad_dlzky(self.fd(), VYSTUP, index, d, &[], 0)
    }
}

impl Drop for PrudDekodera {
    fn drop(&mut self) {
        let fd = self.fd();
        let _ = prud(fd, VSTUP, false);
        let _ = prud(fd, VYSTUP, false);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn struktury_a_volania_ako_v_jadre() {
        // include/uapi/linux/videodev2.h, 64-bitové jadro
        assert_eq!(size_of::<Format>(), 208);
        assert_eq!(size_of::<Buffer>(), 88);
        assert_eq!(size_of::<Rovina>(), 64);
        assert_eq!(size_of::<Ziadost>(), 20);
        assert_eq!(size_of::<Udalost>(), 136);
        assert_eq!(size_of::<Export>(), 64);
        assert_eq!(size_of::<PrikazDekodera>(), 72);
        assert_eq!(QBUF, 0xC058_560F);
        assert_eq!(DQBUF, 0xC058_5611);
        assert_eq!(EXPBUF, 0xC040_5610);
        assert_eq!(S_FMT, 0xC0D0_5605);
        assert_eq!(REQBUFS, 0xC014_5608);
        assert_eq!(DQEVENT, 0x8088_5659);
        assert_eq!(DECODER_CMD, 0xC048_5660);
        assert_eq!(STREAMON, 0x4004_5612);
    }
}

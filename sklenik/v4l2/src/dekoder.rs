//! Dekodér: vyhľadanie (`najdi`), fronty OUTPUT a CAPTURE a prúd na prehrávanie (`PrudDekodera`, A6).

use crate::sys;
use crate::uapi::*;
use crate::{NV12, NV12M, nazov};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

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

pub(crate) fn otvor(cesta: &str) -> io::Result<File> {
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
#[derive(Debug)]
pub(crate) struct Buf {
    pub(crate) mapy: Vec<sys::Mapa>,
    pub(crate) dlzky: Vec<u32>,
}

pub(crate) fn ziadaj(fd: i32, typ: u32, pocet: u32) -> io::Result<u32> {
    let mut z = Ziadost { pocet, typ, pamat: MMAP, ..Default::default() };
    sys::ioctl_struct(fd, REQBUFS, &mut z)?;
    Ok(z.pocet)
}

pub(crate) fn mapuj(fd: i32, typ: u32, pocet: u32, rovin: usize) -> io::Result<Vec<Buf>> {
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

pub(crate) fn zarad(
    fd: i32,
    typ: u32,
    index: u32,
    buf: &Buf,
    pouzite: &[u32],
    cas_us: i64,
) -> io::Result<()> {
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

/// H47 (A, 6. 12. 2026): chyba volania jadra s menom volania, frontou a buffrom – „Invalid argument“ samo nepovie,
/// ktoré volanie zlyhalo (X96 a RPi 400: `FILM_CHYBA dekodér: Invalid argument (os error 22)` po 749 paketoch).
/// Druh chyby ostáva (`ErrorKind`), text: „VIDIOC_QBUF CAPTURE index=3: Invalid argument (os error 22)“.
fn s_volanim(volanie: std::fmt::Arguments<'_>, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{volanie}: {e}"))
}

/// Vybraný buffer: (index, príznaky, použité bajty rovín, časová značka v µs, pole `v4l2_field`).
pub(crate) type Vybrany = (u32, u32, [u32; 4], i64, u32);

/// Vyberie hotový buffer; `None`, keď ešte nie je.
pub(crate) fn vyber(fd: i32, typ: u32, rovin: usize) -> io::Result<Option<Vybrany>> {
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
            Ok(Some((b.index, b.priznaky, p, b.cas_s * 1_000_000 + b.cas_us, b.pole)))
        }
        Err(e) if e.raw_os_error() == Some(11) => Ok(None),
        // EPIPE: po poslednom buffri (dekodér zastavený)
        Err(e) if e.raw_os_error() == Some(32) => Ok(None),
        Err(e) => Err(e),
    }
}

pub(crate) fn prud(fd: i32, typ: u32, zapni: bool) -> io::Result<()> {
    let mut t = typ as i32;
    sys::ioctl_struct(fd, if zapni { STREAMON } else { STREAMOFF }, &mut t)
}

pub(crate) fn format(fd: i32, typ: u32) -> io::Result<Format> {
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

/// Rovina `rovina` buffra snímky `index` (CAPTURE) ako nový dmabuf (`VIDIOC_EXPBUF`) – len na čítanie, zatvorí sa
/// pri exec.
fn exportuj(fd: i32, index: u32, rovina: u32) -> io::Result<OwnedFd> {
    let mut e = Export { typ: VYSTUP, index, rovina, priznaky: EXPORT_PRIZNAKY, ..Default::default() };
    sys::ioctl_struct(fd, EXPBUF, &mut e)?;
    sys::novy_deskriptor(e.fd)
}

// ---------------------------------------------------------------------------------------------------------------
// A6 – prúd dekodéra na prehrávanie filmu: pakety R5a (z jadra prehrávania LÝRA, R5d) do OUTPUT, snímky NV12
// z CAPTURE ako dmabuf priamo na rovinu videa KMS – procesor obraz nekopíruje ani nečíta. Neblokuje: všetko
// riadi udalostná slučka prehrávača (poll na deskriptore).
// ---------------------------------------------------------------------------------------------------------------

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
#[derive(Debug)]
pub struct SnimkyDekodera {
    /// Rozmery buffra (výška môže byť zarovnaná, napr. 1088).
    pub sirka: u32,
    pub vyska: u32,
    pub fourcc: u32,
    pub rovin: usize,
    /// Dĺžka riadku jasu a farby v bajtoch.
    pub riadok: [u32; 2],
    /// H252: posun roviny farby (UV) v bajtoch – NV12M 0 (vlastný buffer), NV12 za jasom (`riadok` × výška buffra).
    pub posun_uv: u32,
    /// H252: veľkosť rovín podľa formátu (`sizeimage`) – NV12 jedna (druhá 0).
    pub velkost: [u32; 2],
    /// H252: pole (`v4l2_field`) prvej dekódovanej snímky – 1 = progresívna, 4/8/9 = prekladané (rozbor SD staníc).
    pub pole: Option<u32>,
    /// H252: formát nesedí s rozmerom (rovina menšia ako riadok × výška) – popis pre denník.
    pub nesulad: Option<String>,
    dlzky: Vec<Vec<u32>>,
    dmabuf: Vec<Vec<OwnedFd>>,
    /// H47: buffer snímky je v dekodéri (zaradený `QBUF`, ešte nevybraný `DQBUF`) – druhé zaradenie toho istého
    /// buffra jadro odmietne `EINVAL` („buffer not in dequeued state“, videobuf2).
    vo_fronte: Vec<bool>,
    /// H74: snímku drží volajúci (vybraná `DQBUF` ako `Snimka`, ešte nevrátená) – pri zastavenej fronte snímok
    /// (`zastav_snimky`) sa podľa toho určí, ktoré buffre `obnov_snimky` zaradí.
    u_volajuceho: Vec<bool>,
    /// Najmenej buffrov snímok podľa dekodéra (V4L2_CID_MIN_BUFFERS_FOR_CAPTURE).
    pub min_buffrov: u32,
}

impl SnimkyDekodera {
    /// Popis pre záznam (A6 – rozbor dekodéra bez TV): formát, rozmer, roviny, riadok, počet a veľkosť buffrov.
    /// H252: aj riadok a posun roviny farby a veľkosti rovín (formát / skutočné buffre).
    pub fn popis(&self) -> String {
        format!(
            "snimky={} {}x{} rovin={} riadok={} buffrov={} min={} velkost={} riadok_uv={} posun_uv={} \
             velkost_rovin={}/{} buffer_rovin={} rozlozenie={}",
            nazov(self.fourcc),
            self.sirka,
            self.vyska,
            self.rovin,
            self.riadok[0],
            self.dlzky.len(),
            self.min_buffrov,
            self.dlzky.first().map_or(0, |d| d.iter().sum::<u32>()),
            self.riadok[1],
            self.posun_uv,
            self.velkost[0],
            self.velkost[1],
            self.dlzky.first().map_or_else(
                || "-".to_string(),
                |d| d.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("/")
            ),
            self.nesulad.as_deref().map_or("ok".to_string(), |n| n.replace(' ', "_"))
        )
    }

    /// H252: pole prvej snímky slovom (`FILM_DEKODER pole=`) – prekladané SD stanice sa takto odlíšia.
    pub fn pole_slovom(&self) -> &'static str {
        match self.pole {
            None => "-",
            Some(0) => "lubovolne",
            Some(1) => "progresivne",
            Some(2) => "horne",
            Some(3) => "dolne",
            Some(4) => "prekladane",
            Some(5) => "sekv_hd",
            Some(6) => "sekv_dh",
            Some(7) => "striedave",
            Some(8) => "prekladane_hd",
            Some(9) => "prekladane_dh",
            Some(_) => "ine",
        }
    }

    pub fn pocet(&self) -> usize {
        self.dmabuf.len()
    }

    /// (dmabuf, posun, riadok) jasu a farby snímky `i` pre KMS: NV12M = dva dmabuf, NV12 = jeden s posunom.
    /// Rovnaké trojice potrebuje aj dovoz do EGLImage (`EGL_DMA_BUF_PLANE0_FD_EXT`, `…_OFFSET_EXT`, `…_PITCH_EXT`);
    /// deskriptory patria snímkam a platia, kým žijú.
    pub fn roviny_kms(&self, i: usize) -> Option<[(i32, u32, u32); 2]> {
        let d = self.dmabuf.get(i)?;
        Some(if self.rovin >= 2 && d.len() >= 2 {
            [(d[0].as_raw_fd(), 0, self.riadok[0]), (d[1].as_raw_fd(), self.posun_uv, self.riadok[1])]
        } else {
            let y = d.first()?.as_raw_fd();
            [(y, 0, self.riadok[0]), (y, self.posun_uv, self.riadok[1])]
        })
    }
}

/// H252 – rozloženie snímky NV12 podľa formátu z dekodéra (`VIDIOC_G_FMT` CAPTURE): riadok jasu a farby, posun
/// roviny farby, veľkosti rovín. Všeobecne pre ľubovoľnú šírku a výšku (720 × 576 so `bytesperline` 736 aj
/// 1920 × 1088): riadok = `bytesperline` (aspoň šírka); **NV12 s jednou rovinou má farbu s tým istým riadkom ako
/// jas** (V4L2: `bytesperline` platí pre všetky roviny v jednom buffri – predtým sa pri jednej rovine bral riadok
/// neexistujúcej druhej roviny = šírka 720 namiesto 736 → farba šikmo posunutá, farebný šum); farba začína za
/// jasom buffra `riadok × výška`. Chyba, keď rovina podľa `sizeimage` nestačí na rozmer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RozlozenieNv12 {
    pub riadok: [u32; 2],
    pub posun_uv: u32,
    pub velkost: [u32; 2],
}

/// Rozloženie z formátu: `rovin` 1 (NV12) alebo 2 (NV12M), `roviny` = (`sizeimage`, `bytesperline`) rovín.
pub fn rozlozenie_nv12(
    sirka: u32,
    vyska: u32,
    rovin: usize,
    roviny: [(u32, u32); 2],
) -> io::Result<RozlozenieNv12> {
    let vyska_uv = vyska.div_ceil(2);
    let zle = |co: &str| {
        io::Error::other(format!(
            "rozloženie NV12 {sirka}x{vyska}: {co} (rovín {rovin}, veľkosť {}/{}, riadok {}/{})",
            roviny[0].0, roviny[1].0, roviny[0].1, roviny[1].1
        ))
    };
    if rovin < 2 && roviny[0].1.max(sirka).checked_mul(vyska).is_none() {
        return Err(zle("pretečenie"));
    }
    let r = rozlozenie_bez_kontroly(sirka, vyska, rovin, roviny);
    let jas = u64::from(r.riadok[0]) * u64::from(vyska);
    let farba = u64::from(r.riadok[1]) * u64::from(vyska_uv);
    // sizeimage 0 = ovládač ju neudal – stráži ju potom dĺžka dmabuf
    if rovin >= 2 {
        if r.velkost[0] != 0 && u64::from(r.velkost[0]) < jas {
            return Err(zle("rovina jasu je menšia ako riadok × výška"));
        }
        if r.velkost[1] != 0 && u64::from(r.velkost[1]) < farba {
            return Err(zle("rovina farby je menšia ako riadok × výška/2"));
        }
    } else if r.velkost[0] != 0 && u64::from(r.velkost[0]) < u64::from(r.posun_uv) + farba {
        return Err(zle("buffer je menší ako jas + farba"));
    }
    Ok(r)
}

/// Rozloženie bez kontroly veľkostí (pri nesúlade sa film neprerušuje).
pub(crate) fn rozlozenie_bez_kontroly(
    sirka: u32,
    vyska: u32,
    rovin: usize,
    roviny: [(u32, u32); 2],
) -> RozlozenieNv12 {
    let riadok_y = roviny[0].1.max(sirka);
    if rovin >= 2 {
        // NV12M: farba vo vlastnom buffri; riadok farby 0 (niektoré ovládače ho nevyplnia) = riadok jasu
        let riadok_uv = if roviny[1].1 == 0 { riadok_y } else { roviny[1].1.max(sirka.next_multiple_of(2)) };
        RozlozenieNv12 { riadok: [riadok_y, riadok_uv], posun_uv: 0, velkost: [roviny[0].0, roviny[1].0] }
    } else {
        RozlozenieNv12 {
            riadok: [riadok_y, riadok_y],
            posun_uv: riadok_y.saturating_mul(vyska),
            velkost: [roviny[0].0, 0],
        }
    }
}

impl SnimkyDekodera {
    /// H252: umelé snímky bez dekodéra (skúšky rozloženia) – `dmabuf[i]` = deskriptory rovín snímky `i`.
    #[cfg(test)]
    fn umele(
        sirka: u32,
        vyska: u32,
        rozlozenie: RozlozenieNv12,
        dmabuf: Vec<Vec<OwnedFd>>,
    ) -> SnimkyDekodera {
        let n = dmabuf.len();
        let rovin = dmabuf.first().map_or(1, |d| d.len());
        SnimkyDekodera {
            sirka,
            vyska,
            fourcc: if rovin >= 2 { NV12M } else { NV12 },
            rovin,
            riadok: rozlozenie.riadok,
            posun_uv: rozlozenie.posun_uv,
            velkost: rozlozenie.velkost,
            pole: None,
            nesulad: None,
            dlzky: vec![vec![0; rovin]; n],
            dmabuf,
            vo_fronte: vec![false; n],
            u_volajuceho: vec![false; n],
            min_buffrov: 1,
        }
    }
}

/// Stavový dekodér (meson-vdec, bcm2835-codec) ako prúd pre prehrávanie.
#[derive(Debug)]
pub struct PrudDekodera {
    subor: File,
    vstupy: Vec<Buf>,
    volne: Vec<u32>,
    prud_vstupu: bool,
    vstup_od: Option<Instant>,
    snimky: Option<SnimkyDekodera>,
    /// H74: fronta snímok (CAPTURE) je zastavená po posune (`zastav_snimky`), kým ju `obnov_snimky` nespustí.
    snimky_stoja: bool,
    zastaveny: bool,
    /// Dekodér neohlásil zmenu zdroja do 1 s – snímky pripravené aj tak (R246).
    pub bez_udalosti: bool,
    /// Koľkokrát dekodér ohlásil zmenu zdroja.
    pub zmien: u32,
    /// H47: koľkokrát volajúci vrátil snímku, ktorá už v dekodéri bola (`vrat` ju preskočí, jadro by vrátilo EINVAL).
    pub dvojitych_vrateni: u32,
    /// **H351:** snímok navyše k doterajšiemu počtu (zásoba pred zobrazením) – [`pocet_snimok`]; `0` = ako doteraz.
    pub zasoba_navyse: u32,
    /// **H351:** čo `priprav_snimky` naposledy žiadalo a dostalo (riadok `FILM_ZASOBA`).
    pub zasoba: Option<Zasoba>,
}

/// **H351:** počet buffrov snímok (CAPTURE) – žiadané, pridelené, najmenej podľa dekodéra, či sa zásoba vrátila
/// na doterajší počet (jadro väčší počet odmietlo).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zasoba {
    pub ziadane: u32,
    pub pridelene: u32,
    pub min: u32,
    pub navyse: u32,
    pub naspat: bool,
}

/// Strop buffrov snímok doteraz (1080p NV12 = 3 MB na snímku z pamäte CMA).
pub const STROP_SNIMOK: u32 = 12;
/// **H351:** strop so zásobou pri snímke do Full HD (16 × 3,1 MB = 50 MB z CMA 512 MB; meson-vdec má 24 plátien).
pub const STROP_SNIMOK_ZASOBA: u32 = 16;

/// Počet buffrov snímok: najmenej, koľko dekodér žiada, + 3 (zobrazená, prepínaná a jedna čakajúca), najviac
/// [`STROP_SNIMOK`]. **H351:** s `navyse` > 0 a snímkou do 1920 × 1088 ešte `navyse` snímok (zásoba pred zobrazením),
/// najviac [`STROP_SNIMOK_ZASOBA`]; 4K ako doteraz.
pub fn pocet_snimok(min: u32, navyse: u32, sirka: u32, vyska: u32) -> u32 {
    let do_full_hd = sirka as u64 * vyska as u64 <= 1920 * 1088;
    if navyse == 0 || !do_full_hd {
        return (min + 3).clamp(4, STROP_SNIMOK);
    }
    (min + 3 + navyse).clamp(4, STROP_SNIMOK_ZASOBA)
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
            snimky_stoja: false,
            zastaveny: false,
            bez_udalosti: false,
            zmien: 0,
            dvojitych_vrateni: 0,
            zasoba_navyse: 0,
            zasoba: None,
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
        zarad(fd, VSTUP, i, buf, &[dlzka as u32], id as i64)
            .map_err(|e| s_volanim(format_args!("VIDIOC_QBUF OUTPUT index={i} bajtov={dlzka}"), e))?;
        self.volne.retain(|&x| x != i);
        if !self.prud_vstupu {
            prud(fd, VSTUP, true).map_err(|e| s_volanim(format_args!("VIDIOC_STREAMON OUTPUT"), e))?;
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
        if !self.prud_vstupu || self.snimky.is_none() || self.snimky_stoja {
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
        // H47: buffre toku vyberať len z bežiacej fronty – `DQBUF` na fronte bez `STREAMON` (pred prvým paketom
        // alebo po `vyprazdni` pri posune, keď zo siete ešte nič neprišlo) jadro odmietne `EINVAL` („streaming off,
        // will not wait for buffers“, videobuf2) a prehrávanie skončilo chybou; po `STREAMOFF` sú aj tak všetky voľné
        while self.prud_vstupu
            && let Some((i, _, _, _, _)) =
                vyber(fd, VSTUP, 1).map_err(|e| s_volanim(format_args!("VIDIOC_DQBUF OUTPUT"), e))?
        {
            if !self.volne.contains(&i) {
                self.volne.push(i);
            }
        }
        // H74: zastavená fronta snímok (po posune) – `DQBUF` by jadro odmietlo („streaming off“)
        if let Some(s) = self.snimky.as_mut().filter(|_| !self.snimky_stoja) {
            while let Some((i, priznaky, pouzite, cas, pole)) =
                vyber(fd, VYSTUP, s.rovin).map_err(|e| s_volanim(format_args!("VIDIOC_DQBUF CAPTURE"), e))?
            {
                if pouzite[0] > 0 && s.pole.is_none() {
                    s.pole = Some(pole);
                }
                if let Some(q) = s.vo_fronte.get_mut(i as usize) {
                    *q = false;
                }
                let posledny = priznaky & BUF_POSLEDNY != 0;
                if pouzite[0] > 0 && priznaky & BUF_CHYBA == 0 {
                    if let Some(u) = s.u_volajuceho.get_mut(i as usize) {
                        *u = true;
                    }
                    v.push(UdalostDekodera::Snimka { index: i, id: cas.max(0) as u64 });
                } else if !posledny {
                    let d = s.dlzky.get(i as usize).ok_or_else(|| {
                        io::Error::other(format!(
                            "VIDIOC_DQBUF CAPTURE: index {i} mimo {} buffrov",
                            s.dlzky.len()
                        ))
                    })?;
                    zarad_dlzky(fd, VYSTUP, i, d, &[], 0).map_err(|e| {
                        s_volanim(
                            format_args!(
                                "VIDIOC_QBUF CAPTURE index={i} (chybná snímka, príznaky {priznaky:#x})"
                            ),
                            e,
                        )
                    })?;
                    s.vo_fronte[i as usize] = true;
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
        let mut f = format(fd, VYSTUP).map_err(|e| s_volanim(format_args!("VIDIOC_G_FMT CAPTURE"), e))?;
        if f.mp.fourcc != NV12M && f.mp.fourcc != NV12 {
            // po zmene zdroja niektoré dekodéry (bcm2835-codec) vrátia predvolený formát – znova NV12 v novom rozmere
            f = nastav_nv12(fd, f.mp.sirka, f.mp.vyska).map_err(|e| {
                s_volanim(format_args!("VIDIOC_S_FMT CAPTURE {}x{}", f.mp.sirka, f.mp.vyska), e)
            })?;
        }
        let mut min = Ovladanie { id: MIN_BUFFROV_VYSTUPU, hodnota: 0 };
        let min = if sys::ioctl_struct(fd, G_CTRL, &mut min).is_ok() { min.hodnota.max(1) as u32 } else { 2 };
        let min_buffrov = min;
        // H351: zásoba pred zobrazením; keď jadro väčší počet odmietne (pamäť CMA), doterajší počet
        let ziadane = pocet_snimok(min, self.zasoba_navyse, f.mp.sirka, f.mp.vyska);
        let doterajsi = pocet_snimok(min, 0, f.mp.sirka, f.mp.vyska);
        let (pocet, naspat) = match ziadaj(fd, VYSTUP, ziadane) {
            Ok(p) => (p, false),
            Err(_) if ziadane != doterajsi => {
                let _ = ziadaj(fd, VYSTUP, 0);
                let p = ziadaj(fd, VYSTUP, doterajsi)
                    .map_err(|e| s_volanim(format_args!("VIDIOC_REQBUFS CAPTURE"), e))?;
                (p, true)
            }
            Err(e) => return Err(s_volanim(format_args!("VIDIOC_REQBUFS CAPTURE"), e)),
        };
        self.zasoba = Some(Zasoba { ziadane, pridelene: pocet, min, navyse: self.zasoba_navyse, naspat });
        let rovin = (f.mp.pocet_rovin as usize).clamp(1, 2);
        // H252: riadky, posun farby a veľkosti podľa formátu (všeobecne, nie len 1920 × 1080); nesúlad veľkostí film
        // nezastaví (stráži ho dĺžka dmabuf), len sa zapíše do `FILM_DEKODER … rozlozenie=`
        let roviny_fmt = [
            (f.mp.roviny[0].velkost, f.mp.roviny[0].riadok),
            (f.mp.roviny[1].velkost, f.mp.roviny[1].riadok),
        ];
        let (rozlozenie, nesulad) = match rozlozenie_nv12(f.mp.sirka, f.mp.vyska, rovin, roviny_fmt) {
            Ok(r) => (r, None),
            Err(e) => {
                (rozlozenie_bez_kontroly(f.mp.sirka, f.mp.vyska, rovin, roviny_fmt), Some(e.to_string()))
            }
        };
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
            sys::ioctl_struct(fd, QUERYBUF, &mut b)
                .map_err(|e| s_volanim(format_args!("VIDIOC_QUERYBUF CAPTURE index={index}"), e))?;
            dlzky.push(roviny[..rovin].iter().map(|r| r.dlzka).collect::<Vec<u32>>());
            let mut d = Vec::new();
            for rovina in 0..rovin as u32 {
                d.push(exportuj(fd, index, rovina).map_err(|e| {
                    s_volanim(format_args!("VIDIOC_EXPBUF CAPTURE index={index} rovina={rovina}"), e)
                })?);
            }
            dmabuf.push(d);
        }
        for (i, d) in dlzky.iter().enumerate() {
            zarad_dlzky(fd, VYSTUP, i as u32, d, &[], 0)
                .map_err(|e| s_volanim(format_args!("VIDIOC_QBUF CAPTURE index={i} (príprava)"), e))?;
        }
        prud(fd, VYSTUP, true).map_err(|e| s_volanim(format_args!("VIDIOC_STREAMON CAPTURE"), e))?;
        self.snimky_stoja = false;
        let vo_fronte = vec![true; dlzky.len()];
        let u_volajuceho = vec![false; dlzky.len()];
        self.snimky = Some(SnimkyDekodera {
            sirka: f.mp.sirka,
            vyska: f.mp.vyska,
            fourcc: f.mp.fourcc,
            rovin,
            riadok: rozlozenie.riadok,
            posun_uv: rozlozenie.posun_uv,
            velkost: rozlozenie.velkost,
            pole: None,
            nesulad,
            dlzky,
            dmabuf,
            vo_fronte,
            u_volajuceho,
            min_buffrov,
        });
        Ok(())
    }

    /// F8: rovina `rovina` snímky `index` (CAPTURE) ako nový dmabuf (`VIDIOC_EXPBUF`, len na čítanie, zatvorí sa
    /// pri exec) – pre vykresľovač, ktorý snímku dovezie do OpenGL ES cez EGLImage (`EGL_EXT_image_dma_buf_import`)
    /// bez kopírovania, aj keď `SnimkyDekodera` medzitým zanikne. Deskriptor vlastní volajúci; posun a dĺžku riadku
    /// roviny dá `SnimkyDekodera::roviny_kms`. Snímky musia byť pripravené (`priprav_snimky`).
    pub fn exportuj_snimku(&self, index: u32, rovina: u32) -> io::Result<OwnedFd> {
        let Some(s) = self.snimky.as_ref() else {
            return Err(io::Error::other("snímky dekodéra nie sú pripravené"));
        };
        if index as usize >= s.dlzky.len() || rovina as usize >= s.rovin {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "snímka alebo rovina mimo rozsahu"));
        }
        exportuj(self.fd(), index, rovina)
    }

    /// Posun v súbore (A8): tok sa preruší – všetky buffre toku späť (STREAMOFF), dekodér zabudne rozpracované;
    /// ďalší paket (s `prerusenie` a sadami parametrov, R5a) ho znova spustí. Po koncovom príkaze sa dekodér
    /// znova naštartuje (V4L2_DEC_CMD_START). Snímky (CAPTURE) ostávajú – tie, ktoré drží volajúci, vráti sám.
    pub fn vyprazdni(&mut self) -> io::Result<()> {
        let fd = self.fd();
        if self.prud_vstupu {
            prud(fd, VSTUP, false).map_err(|e| s_volanim(format_args!("VIDIOC_STREAMOFF OUTPUT"), e))?;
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

    /// H74: zastaví frontu snímok (`VIDIOC_STREAMOFF` CAPTURE) po posune – videobuf2 vráti všetky buffre
    /// a zahodí hotové, ešte nevybrané snímky spred posunu (dev-decoder.rst, „Seek“: na okamžitý posun treba
    /// zastaviť aj CAPTURE). Snímky, ktoré drží volajúci (obrazovka), ostávajú jeho; `vrat` ich počas zastavenia
    /// len označí za voľné. Spustí ju znova [`PrudDekodera::obnov_snimky`].
    pub fn zastav_snimky(&mut self) -> io::Result<()> {
        let fd = self.fd();
        let Some(s) = self.snimky.as_mut() else { return Ok(()) };
        if self.snimky_stoja {
            return Ok(());
        }
        prud(fd, VYSTUP, false).map_err(|e| s_volanim(format_args!("VIDIOC_STREAMOFF CAPTURE"), e))?;
        self.snimky_stoja = true;
        s.vo_fronte.iter_mut().for_each(|q| *q = false);
        Ok(())
    }

    /// H74: zaradí **všetky voľné** buffre snímok v poradí indexov (tie, ktoré volajúci nedrží) a spustí frontu
    /// (`VIDIOC_STREAMON` CAPTURE) – pri meson-vdec musí byť vo fronte každý buffer v poradí indexov skôr, ako
    /// dekodér dostane prvý paket ([`crate::snimky_v_poradi_indexov`]). Vráti počet zaradených.
    pub fn obnov_snimky(&mut self) -> io::Result<usize> {
        let fd = self.fd();
        let Some(s) = self.snimky.as_mut() else { return Ok(0) };
        if !self.snimky_stoja {
            return Ok(0);
        }
        let mut n = 0;
        for i in 0..s.dlzky.len() {
            if s.u_volajuceho[i] || s.vo_fronte[i] {
                continue;
            }
            zarad_dlzky(fd, VYSTUP, i as u32, &s.dlzky[i], &[], 0)
                .map_err(|e| s_volanim(format_args!("VIDIOC_QBUF CAPTURE index={i} (po posune)"), e))?;
            s.vo_fronte[i] = true;
            n += 1;
        }
        prud(fd, VYSTUP, true)
            .map_err(|e| s_volanim(format_args!("VIDIOC_STREAMON CAPTURE (po posune)"), e))?;
        self.snimky_stoja = false;
        Ok(n)
    }

    /// H74: fronta snímok stojí (po `zastav_snimky`, pred `obnov_snimky`).
    pub fn snimky_stoja(&self) -> bool {
        self.snimky_stoja
    }

    /// Vráti snímku `index` dekodéru (po zobrazení alebo vynechaní). H47: snímku, ktorá už v dekodéri je (druhé
    /// vrátenie), preskočí a započíta do `dvojitych_vrateni` – jadro by ju odmietlo `EINVAL` a film by skončil.
    /// H74: pri zastavenej fronte snímok ju len označí za voľnú – zaradí ju `obnov_snimky` (v poradí indexov).
    pub fn vrat(&mut self, index: u32) -> io::Result<()> {
        let fd = self.fd();
        let Some(s) = self.snimky.as_mut() else { return Ok(()) };
        let Some(d) = s.dlzky.get(index as usize) else { return Ok(()) };
        if s.vo_fronte[index as usize] {
            self.dvojitych_vrateni += 1;
            return Ok(());
        }
        s.u_volajuceho[index as usize] = false;
        if self.snimky_stoja {
            return Ok(());
        }
        zarad_dlzky(fd, VYSTUP, index, d, &[], 0)
            .map_err(|e| s_volanim(format_args!("VIDIOC_QBUF CAPTURE index={index}"), e))?;
        s.vo_fronte[index as usize] = true;
        Ok(())
    }

    /// H47: stav prúdu do záznamu chyby – beží fronta toku, voľné buffre toku, snímky v dekodéri / všetky.
    pub fn stav(&self) -> String {
        let (v, n) = self
            .snimky
            .as_ref()
            .map_or((0, 0), |s| (s.vo_fronte.iter().filter(|&&q| q).count(), s.vo_fronte.len()));
        format!(
            "tok={} volnych_vstupov={}/{} snimok_v_dekoderi={v}/{n} snimky={} zastaveny={} dvojitych_vrateni={}",
            if self.prud_vstupu { "bezi" } else { "stoji" },
            self.volne.len(),
            self.vstupy.len(),
            if self.snimky_stoja { "stoja" } else { "bezia" },
            if self.zastaveny { "ano" } else { "nie" },
            self.dvojitych_vrateni
        )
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

    /// H252: rozloženie NV12 podľa formátu – SD 720 × 576 s riadkom 736 (meson-vdec: `ALIGN(šírka, 32)`,
    /// `sizeimage` = `ALIGN(šírka × výška, 64 KiB)` a polovica), jedna rovina (riadok farby = riadok jasu, nie šírka),
    /// HD 1920 × 1088 a chyby veľkosti.
    #[test]
    fn rozlozenie_nv12_vseobecne() {
        // X96 12. 12.: „snimky=NM12 720x576 rovin=2 riadok=736 … velkost=688128“ = 458752 + 229376
        let m = rozlozenie_nv12(720, 576, 2, [(458_752, 736), (229_376, 736)]).unwrap();
        assert_eq!(m, RozlozenieNv12 { riadok: [736, 736], posun_uv: 0, velkost: [458_752, 229_376] });
        // NV12 jedna rovina: farba s riadkom jasu (736), za jasom výšky buffra
        let j = rozlozenie_nv12(720, 576, 1, [(736 * 576 * 3 / 2, 736), (0, 0)]).unwrap();
        assert_eq!(j.riadok, [736, 736], "farba jednej roviny má riadok jasu, nie šírku 720");
        assert_eq!(j.posun_uv, 736 * 576);
        // RPi 3 B+: NV12 1920x1088 rovin=1 riadok=1920 velkost=3133440
        let h = rozlozenie_nv12(1920, 1088, 1, [(3_133_440, 1920), (0, 0)]).unwrap();
        assert_eq!((h.riadok, h.posun_uv), ([1920, 1920], 1920 * 1088));
        // riadok 0 (ovládač ho neudal) = šírka; riadok farby 0 pri dvoch rovinách = riadok jasu
        let n = rozlozenie_nv12(720, 576, 2, [(0, 0), (0, 0)]).unwrap();
        assert_eq!(n.riadok, [720, 720]);
        let n = rozlozenie_nv12(720, 576, 2, [(0, 768), (0, 0)]).unwrap();
        assert_eq!(n.riadok, [768, 768]);
        // malé roviny → chyba (film sa neprerušuje – bez kontroly vráti to isté rozloženie)
        assert!(rozlozenie_nv12(720, 576, 2, [(736 * 575, 736), (229_376, 736)]).is_err());
        assert!(rozlozenie_nv12(720, 576, 2, [(458_752, 736), (736 * 287, 736)]).is_err());
        assert!(rozlozenie_nv12(720, 576, 1, [(736 * 576, 736), (0, 0)]).is_err());
        assert_eq!(
            rozlozenie_bez_kontroly(720, 576, 1, [(736 * 576, 736), (0, 0)]),
            RozlozenieNv12 { riadok: [736, 736], posun_uv: 736 * 576, velkost: [736 * 576, 0] }
        );
    }

    #[test]
    fn roviny_kms_z_rozlozenia_a_popis() {
        let subor = |meno: &str| -> OwnedFd {
            let c = std::env::temp_dir().join(format!("h252-{}-{meno}", std::process::id()));
            let f = File::create(&c).unwrap();
            let _ = std::fs::remove_file(&c);
            OwnedFd::from(f)
        };
        // NV12M 720 × 576: dva buffre, riadok 736 pre jas aj farbu, posun farby 0
        let r = rozlozenie_nv12(720, 576, 2, [(458_752, 736), (229_376, 736)]).unwrap();
        let s = SnimkyDekodera::umele(720, 576, r, vec![vec![subor("y"), subor("uv")]]);
        let [(fy, py, ry), (fuv, puv, ruv)] = s.roviny_kms(0).unwrap();
        assert!(fy != fuv);
        assert_eq!((py, ry, puv, ruv), (0, 736, 0, 736));
        let p = s.popis();
        assert!(p.contains("720x576 rovin=2 riadok=736"), "{p}");
        assert!(p.contains("riadok_uv=736 posun_uv=0 velkost_rovin=458752/229376"), "{p}");
        assert!(p.ends_with("rozlozenie=ok"), "{p}");
        assert_eq!(s.pole_slovom(), "-");
        // NV12 jeden buffer: farba za jasom s rovnakým riadkom
        let r = rozlozenie_nv12(720, 576, 1, [(736 * 864, 736), (0, 0)]).unwrap();
        let mut s = SnimkyDekodera::umele(720, 576, r, vec![vec![subor("nv12")]]);
        let [(fy, py, ry), (fuv, puv, ruv)] = s.roviny_kms(0).unwrap();
        assert_eq!(fy, fuv);
        assert_eq!((py, ry, puv, ruv), (0, 736, 736 * 576, 736));
        s.pole = Some(9);
        assert_eq!(s.pole_slovom(), "prekladane_dh");
        s.nesulad = Some("rovina farby je menšia".into());
        assert!(s.popis().ends_with("rozlozenie=rovina_farby_je_menšia"));
    }

    #[test]
    fn popis_dekodera() {
        let d = Dekoder {
            cesta: "/dev/video0".into(),
            ovladac: "meson-vdec".into(),
            karta: "Amlogic Video Decoder".into(),
            formaty: vec![
                FormatDekodera { fourcc: crate::H264, popis: "H.264".into(), max: Some((3840, 2160)) },
                FormatDekodera { fourcc: crate::HEVC, popis: "HEVC".into(), max: None },
            ],
        };
        assert!(d.vie(crate::HEVC) && !d.vie(NV12));
        assert_eq!(d.popis(), "meson-vdec (/dev/video0): H264 do 3840×2160 · HEVC");
        assert_eq!(text(b"bcm2835-codec\0\0\0"), "bcm2835-codec");
    }

    #[test]
    fn chyba_povie_volanie() {
        // H47: druh chyby ostáva, text povie volanie, frontu a buffer
        let e = s_volanim(format_args!("VIDIOC_QBUF CAPTURE index={}", 3), io::Error::from_raw_os_error(22));
        assert_eq!(e.kind(), io::ErrorKind::InvalidInput);
        assert!(e.to_string().starts_with("VIDIOC_QBUF CAPTURE index=3: "), "{e}");
        assert!(e.to_string().contains("os error 22"), "{e}");
    }

    #[test]
    fn bez_dekodera_ziadna_chyba() {
        // cesta, ktorá nie je zariadením – chyba otvorenia, nie pád
        assert!(PrudDekodera::otvor("/neexistuje/video99", crate::H264, 320, 240).is_err());
    }

    /// H351: zásoba pred zobrazením – bez nej ako doteraz (min + 3, 4–12), s ňou pri Full HD +navyse do 16, 4K nie.
    #[test]
    fn h351_pocet_snimok_so_zasobou() {
        // meson-vdec H.264 1080p: 4 referencie → min 10 (referencie + 1 + 5) → doteraz 12 (strop)
        assert_eq!(pocet_snimok(10, 0, 1920, 1088), 12);
        assert_eq!(pocet_snimok(10, 4, 1920, 1088), 16);
        assert_eq!(pocet_snimok(6, 4, 1920, 1080), 13);
        assert_eq!(pocet_snimok(1, 0, 720, 576), 4);
        assert_eq!(pocet_snimok(1, 4, 720, 576), 8);
        // 4K ostáva (12,4 MB na snímku)
        assert_eq!(pocet_snimok(9, 4, 3840, 2160), 12);
        assert_eq!(pocet_snimok(20, 4, 1920, 1080), STROP_SNIMOK_ZASOBA);
    }
}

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

/// Vybraný buffer: (index, príznaky, použité bajty rovín, časová značka v µs).
pub(crate) type Vybrany = (u32, u32, [u32; 4], i64);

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
            Ok(Some((b.index, b.priznaky, p, b.cas_s * 1_000_000 + b.cas_us)))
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
    dlzky: Vec<Vec<u32>>,
    dmabuf: Vec<Vec<OwnedFd>>,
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
    /// Rovnaké trojice potrebuje aj dovoz do EGLImage (`EGL_DMA_BUF_PLANE0_FD_EXT`, `…_OFFSET_EXT`, `…_PITCH_EXT`);
    /// deskriptory patria snímkam a platia, kým žijú.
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
#[derive(Debug)]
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
                d.push(exportuj(fd, index, rovina)?);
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
    fn bez_dekodera_ziadna_chyba() {
        // cesta, ktorá nie je zariadením – chyba otvorenia, nie pád
        assert!(PrudDekodera::otvor("/neexistuje/video99", crate::H264, 320, 240).is_err());
    }
}

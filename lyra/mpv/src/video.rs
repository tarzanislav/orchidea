//! **Obraz** – dekodéry videa za spoločným rozhraním [`DekoderVidea`] a schránka snímok pre vykresľovanie
//! ([`VystupVidea`]).
//!
//! - [`V4l2Dekoder`] (Linux 64-bit) – hardvérový stavový dekodér V4L2 (`sklenik-v4l2`, A6): pakety R5a do OUTPUT,
//!   snímky NV12 z CAPTURE ako dmabuf; procesor ich číta len pri nahratí do textúry (KRESLENIE, cesta 1 – kópiou).
//! - [`SyntetickyDekoder`] – skúšobný zdroj pre CI bez hardvéru: snímka za každý paket v poradí zobrazenia
//!   (oneskorenie 2 snímky ako dekodér s B-snímkami), obsah = 8 farebných pruhov so známym Y'CbCr.
//! - `SoftverovyDekoder` (Linux 64-bit, modul `softver`, H98) – vlastné softvérové dekodéry HEVC a H.264
//!   (vlákno B) vo vlastnom vlákne: snímky NV12 v pamäti procesu zo zásoby (pamäť sa vráti, keď snímku nikto nedrží).
//! - [`PrazdnyDekoder`] – len čas (bez obrazu): `vid=no` alebo keď dekodér pre kodek nie je.
//!
//! Schránka drží poslednú zobrazenú snímku; rozmery pre `video-out-params` sú v atomických premenných –
//! rastrovacie vlákno aplikácie ich číta pri každej snímke bez zámku jadra (inventár §7 bod 10).

use crate::hodnota::Hodnota;
use crate::klient::{Spatne, zamkni};
use orchidea_media::r5::PaketVidea;
use sklenik_kreslenie::farby::{Norma, na_rgb};
use sklenik_kreslenie::gl::SnimkaNv12;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Obsah snímky NV12.
#[derive(Debug)]
enum Obsah {
    /// V pamäti procesu (skúšobný dekodér): jas a za ním farba.
    Pamat { data: Arc<[u8]>, posun_farby: usize, krok: usize },
    /// Namapovaný dmabuf dekodéra V4L2 (jas a farba môžu byť v dvoch).
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    Dmabuf {
        jas: Arc<crate::abi::sys::MapaDmabuf>,
        posun_jas: usize,
        farba: Arc<crate::abi::sys::MapaDmabuf>,
        posun_farby: usize,
        krok_jas: usize,
        krok_farby: usize,
    },
}

/// Čo urobiť, keď snímka zanikne (vrátiť buffer dekodéru).
#[derive(Debug)]
enum Navrat {
    Pocitadlo(Arc<AtomicUsize>),
    #[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
    Kanal(std::sync::mpsc::Sender<(u64, u32)>, u64, u32),
    /// Návrat vykoná `Drop` objektu (softvérový dekodér H98 – pamäť späť do zásoby vlákna dekodéra). Snímka zahodí
    /// najprv obsah, až potom návrat (poradie polí [`Snimka`]) – objekt tak drží posledný odkaz na pamäť. Pole sa
    /// nečíta – účinok má len jeho zánik.
    #[allow(dead_code)]
    Objekt(Box<dyn std::fmt::Debug + Send + Sync>),
}

impl Drop for Navrat {
    fn drop(&mut self) {
        match self {
            Navrat::Pocitadlo(p) => {
                p.fetch_sub(1, Ordering::AcqRel);
            }
            Navrat::Kanal(k, generacia, index) => {
                let _ = k.send((*generacia, *index));
            }
            Navrat::Objekt(_) => {}
        }
    }
}

/// Dekódovaná snímka (zdieľaná medzi prehrávačom a vykresľovaním – buffer sa vráti, keď ju nedrží nikto).
/// Poradie polí je dôležité: obsah zaniká pred návratom (`Navrat::Objekt` dostane posledný odkaz na pamäť).
#[derive(Debug)]
pub struct Snimka {
    pub sirka: u32,
    pub vyska: u32,
    pub norma: Norma,
    obsah: Obsah,
    _navrat: Option<Navrat>,
}

impl Snimka {
    /// Snímka NV12 v pamäti (krok = šírka zarovnaná na párne).
    pub fn v_pamati(sirka: u32, vyska: u32, norma: Norma, data: Arc<[u8]>) -> Option<Snimka> {
        let krok = (sirka as usize).div_ceil(2) * 2;
        let posun_farby = krok * vyska as usize;
        let farby = krok * (vyska as usize).div_ceil(2);
        (data.len() >= posun_farby + farby).then_some(Snimka {
            sirka,
            vyska,
            norma,
            obsah: Obsah::Pamat { data, posun_farby, krok },
            _navrat: None,
        })
    }

    /// Ako [`Snimka::v_pamati`] s návratom: keď snímku nikto nedrží, zanikne najprv obsah a potom `navrat` (jeho
    /// `Drop` vráti pamäť – softvérový dekodér H98).
    #[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
    pub(crate) fn v_pamati_s_navratom(
        sirka: u32,
        vyska: u32,
        norma: Norma,
        data: Arc<[u8]>,
        navrat: Box<dyn std::fmt::Debug + Send + Sync>,
    ) -> Option<Snimka> {
        let mut s = Snimka::v_pamati(sirka, vyska, norma, data)?;
        s._navrat = Some(Navrat::Objekt(navrat));
        Some(s)
    }

    /// Prístup k rovinám (pri dmabuf so synchronizáciou vyrovnávacej pamäte procesora – DMA_BUF_IOCTL_SYNC).
    pub fn pouzi<R>(&self, f: impl FnOnce(&SnimkaNv12) -> R) -> R {
        match &self.obsah {
            Obsah::Pamat { data, posun_farby, krok } => f(&SnimkaNv12 {
                sirka: self.sirka,
                vyska: self.vyska,
                jas: &data[..*posun_farby],
                krok_jas: *krok,
                farba: &data[*posun_farby..],
                krok_farba: *krok,
                norma: self.norma,
            }),
            #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
            Obsah::Dmabuf { jas, posun_jas, farba, posun_farby, krok_jas, krok_farby } => {
                jas.synchronizuj(true);
                if !Arc::ptr_eq(jas, farba) {
                    farba.synchronizuj(true);
                }
                let r = f(&SnimkaNv12 {
                    sirka: self.sirka,
                    vyska: self.vyska,
                    jas: jas.bajty().get(*posun_jas..).unwrap_or(&[]),
                    krok_jas: *krok_jas,
                    farba: farba.bajty().get(*posun_farby..).unwrap_or(&[]),
                    krok_farba: *krok_farby,
                    norma: self.norma,
                });
                jas.synchronizuj(false);
                if !Arc::ptr_eq(jas, farba) {
                    farba.synchronizuj(false);
                }
                r
            }
        }
    }

    /// Body R'G'B' 8-bit v bode (x, y) snímky.
    fn bod(s: &SnimkaNv12, x: usize, y: usize) -> [u8; 3] {
        let jas = s.jas.get(y * s.krok_jas + x).copied().unwrap_or(16);
        let i = (y / 2) * s.krok_farba + (x / 2) * 2;
        let cb = s.farba.get(i).copied().unwrap_or(128);
        let cr = s.farba.get(i + 1).copied().unwrap_or(128);
        na_rgb(jas, cb, cr, s.norma)
    }

    /// Celá snímka ako `bgr0` (`screenshot-raw`): (šírka, výška, krok, bajty).
    pub fn na_bgr0(&self) -> Option<(u32, u32, usize, Vec<u8>)> {
        let (w, h) = (self.sirka as usize, self.vyska as usize);
        if w == 0 || h == 0 {
            return None;
        }
        let mut v = vec![0u8; w * h * 4];
        self.pouzi(|s| {
            for y in 0..h {
                for x in 0..w {
                    let [r, g, b] = Snimka::bod(s, x, y);
                    let i = (y * w + x) * 4;
                    v[i..i + 4].copy_from_slice(&[b, g, r, 0]);
                }
            }
        });
        Some((self.sirka, self.vyska, w * 4, v))
    }

    /// Softvérové kreslenie (`MPV_RENDER_API_TYPE_SW`): snímka do rámca `w`×`h` so zachovaním pomeru strán (čierne
    /// okraje), najbližší bod. `poradie` = indexy R, G, B a výplne v 4 bajtoch bodu (napr. `rgb0` = [0, 1, 2, 3]).
    pub fn kresli_sw(&self, w: usize, h: usize, krok: usize, poradie: [usize; 4], ciel: &mut [u8]) {
        let (sw, sh) = (self.sirka as usize, self.vyska as usize);
        for r in 0..h {
            let riadok = &mut ciel[r * krok..r * krok + w * 4];
            riadok.fill(0);
            for b in riadok.chunks_exact_mut(4) {
                b[poradie[3]] = 255;
            }
        }
        if sw == 0 || sh == 0 || w == 0 || h == 0 {
            return;
        }
        // obdĺžnik obrazu: celá šírka alebo celá výška
        let (ow, oh) = if w * sh <= h * sw { (w, (w * sh / sw).max(1)) } else { ((h * sw / sh).max(1), h) };
        let (ox, oy) = ((w - ow) / 2, (h - oh) / 2);
        self.pouzi(|s| {
            for y in 0..oh {
                let zy = (y * sh / oh).min(sh - 1);
                let riadok = &mut ciel[(oy + y) * krok..];
                for x in 0..ow {
                    let zx = (x * sw / ow).min(sw - 1);
                    let [cr, cg, cb] = Snimka::bod(s, zx, zy);
                    let i = (ox + x) * 4;
                    riadok[i + poradie[0]] = cr;
                    riadok[i + poradie[1]] = cg;
                    riadok[i + poradie[2]] = cb;
                    riadok[i + poradie[3]] = 255;
                }
            }
        });
    }
}

// ---------------------------------------------------------------------------------------------- schránka

/// Rozmery videa pre `video-out-params`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RozmerVidea {
    pub zdroj: (u32, u32),
    /// Na zobrazenie (s pomerom strán bodu).
    pub zobrazeny: (u32, u32),
    pub norma: Norma,
}

/// Schránka poslednej snímky a rozmerov pre vykresľovanie.
pub struct VystupVidea {
    snimka: Mutex<Option<Arc<Snimka>>>,
    poradie: AtomicU64,
    /// (šírka << 32) | výška zdroja; 0 = bez obrazu.
    rozmer: AtomicU64,
    /// (šírka << 32) | výška na zobrazenie (pomer strán bodu).
    zobrazeny: AtomicU64,
    /// 0 = BT.601, 1 = BT.709.
    farba: AtomicU32,
    aktualizacia: Mutex<Option<Spatne>>,
}

impl std::fmt::Debug for VystupVidea {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VystupVidea").field("poradie", &self.poradie.load(Ordering::Relaxed)).finish()
    }
}

impl Default for VystupVidea {
    fn default() -> Self {
        Self::novy()
    }
}

impl VystupVidea {
    pub fn novy() -> VystupVidea {
        VystupVidea {
            snimka: Mutex::new(None),
            poradie: AtomicU64::new(0),
            rozmer: AtomicU64::new(0),
            zobrazeny: AtomicU64::new(0),
            farba: AtomicU32::new(1),
            aktualizacia: Mutex::new(None),
        }
    }

    /// Nová snímka na zobrazenie (alebo žiadna) – a oznámenie vykresľovaciemu kontextu.
    pub fn zobraz(&self, s: Option<Arc<Snimka>>) {
        let stara = std::mem::replace(&mut *zamkni(&self.snimka), s);
        self.poradie.fetch_add(1, Ordering::AcqRel);
        drop(stara);
        self.zavolaj_aktualizaciu();
    }

    pub fn aktualna(&self) -> Option<Arc<Snimka>> {
        zamkni(&self.snimka).clone()
    }

    /// Číslo poslednej zmeny snímky (vykresľovanie nahrá textúru len pri zmene).
    pub fn poradie(&self) -> u64 {
        self.poradie.load(Ordering::Acquire)
    }

    /// Rozmery videa (zdroj, na zobrazenie) a norma farieb; `None` = bez obrazu.
    pub fn nastav_rozmer(&self, r: Option<RozmerVidea>) {
        match r {
            Some(RozmerVidea { zdroj: (w, h), zobrazeny: (dw, dh), norma: n }) => {
                self.farba.store(u32::from(n == Norma::Bt709), Ordering::Release);
                self.zobrazeny.store((u64::from(dw) << 32) | u64::from(dh), Ordering::Release);
                self.rozmer.store((u64::from(w) << 32) | u64::from(h), Ordering::Release);
            }
            None => {
                self.rozmer.store(0, Ordering::Release);
                self.zobrazeny.store(0, Ordering::Release);
            }
        }
    }

    /// `video-out-params` – mapa z atomických hodnôt (nikdy nečaká na jadro); `None` = bez obrazu.
    pub fn parametre_vystupu(&self) -> Option<Hodnota> {
        let r = self.rozmer.load(Ordering::Acquire);
        if r == 0 {
            return None;
        }
        let z = self.zobrazeny.load(Ordering::Acquire);
        let (w, h) = ((r >> 32) as i64, (r & 0xFFFF_FFFF) as i64);
        let (dw, dh) = if z == 0 { (w, h) } else { ((z >> 32) as i64, (z & 0xFFFF_FFFF) as i64) };
        Some(parametre_mapa(w, h, dw, dh, self.farba.load(Ordering::Acquire) == 1))
    }

    /// `mpv_render_context_set_update_callback` – mpv ho hneď raz zavolá; po zrušení už nikdy (pod zámkom).
    pub fn nastav_aktualizaciu(&self, cb: Option<Spatne>) {
        let mut a = zamkni(&self.aktualizacia);
        *a = cb;
        if let Some(f) = a.as_ref() {
            f();
        }
    }

    /// Oznámi vykresľovaciemu kontextu, že treba prekresliť (zmena titulkov – snímka ostáva).
    pub(crate) fn oznam(&self) {
        self.zavolaj_aktualizaciu();
    }

    pub fn zrus_aktualizaciu(&self) {
        *zamkni(&self.aktualizacia) = None;
    }

    fn zavolaj_aktualizaciu(&self) {
        if let Some(f) = zamkni(&self.aktualizacia).as_ref() {
            f();
        }
    }
}

/// Mapa `video-params`/`video-out-params` (input.rst; typy podľa media_kit video_params.dart – inventár §3.3).
pub fn parametre_mapa(w: i64, h: i64, dw: i64, dh: i64, bt709: bool) -> Hodnota {
    let t = Hodnota::text;
    let (matica, zakladne, gama) =
        if bt709 { ("bt.709", "bt.709", "bt.1886") } else { ("bt.601", "bt.601-525", "bt.1886") };
    Hodnota::mapa([
        ("pixelformat", t("nv12")),
        ("hw-pixelformat", t("nv12")),
        ("average-bpp", Hodnota::Cislo(12)),
        ("w", Hodnota::Cislo(w)),
        ("h", Hodnota::Cislo(h)),
        ("dw", Hodnota::Cislo(dw)),
        ("dh", Hodnota::Cislo(dh)),
        ("aspect", Hodnota::Desatinne(if dh > 0 { dw as f64 / dh as f64 } else { 1.0 })),
        (
            "par",
            Hodnota::Desatinne(if w > 0 && dh > 0 && h > 0 {
                (dw * h) as f64 / (dh * w) as f64
            } else {
                1.0
            }),
        ),
        ("colormatrix", t(matica)),
        ("colorlevels", t("limited")),
        ("primaries", t(zakladne)),
        ("gamma", t(gama)),
        ("sig-peak", Hodnota::Desatinne(1.0)),
        ("light", t("display")),
        ("chroma-location", t("mpeg2/4/h264")),
        ("rotate", Hodnota::Cislo(0)),
        ("stereo-in", t("mono")),
        ("alpha", t("straight")),
    ])
}

// ---------------------------------------------------------------------------------------------- dekodéry

/// Snímka z dekodéra: časová značka paketu (`PaketVidea::id`) a obraz (`None` pri dekodéri bez obrazu).
#[derive(Debug)]
pub struct SnimkaDekodera {
    pub id: u64,
    pub obraz: Option<Arc<Snimka>>,
}

/// Dekodér videa pre prehrávač (neblokuje – volá sa pri každom kroku prehrávača).
pub trait DekoderVidea: std::fmt::Debug {
    /// Meno na zobrazenie (`hwdec-current`, záznam).
    fn popis(&self) -> String;
    /// Pošle paket; `Ok(false)` = dekodér je plný (skúsiť neskôr s tým istým paketom).
    fn posli(&mut self, p: &PaketVidea) -> Result<bool, String>;
    /// Najviac `najviac` hotových snímok v poradí, v akom ich dekodér vydal.
    fn prijmi(&mut self, najviac: usize) -> Result<Vec<SnimkaDekodera>, String>;
    /// Koniec toku – dekodér vydá zvyšné snímky.
    fn koniec_toku(&mut self);
    /// Po `koniec_toku` už nič nepríde.
    fn vycerpany(&self) -> bool;
    /// Posun: zabudnúť rozpracované (prvý ďalší paket má `prerusenie`).
    fn vyprazdni(&mut self);
    /// Má dekodér obraz (nie len čas)?
    fn ma_obraz(&self) -> bool;
    /// Po [`DekoderVidea::vyprazdni`] pri presnom posune: čas zobrazenia cieľa (ns na osi média) – snímky pred ním
    /// jadro prehrávania aj tak zahodí; softvérový dekodér pred cieľom nedekóduje obrazy bez odkazov (H98).
    fn ciel_posunu(&mut self, _ciel_ns: Option<i64>) {}
    /// Prehrávač oznamuje počet snímok vynechaných od otvorenia (po každom obnovení) – softvérový dekodér podľa neho
    /// zistí, že nestíha, a uberie prácu (H98). Hardvérový ho nepotrebuje.
    fn vynechane(&mut self, _spolu: u64) {}
}

/// Kr a Kb podľa ITU-R BT.601 a BT.709.
fn kr_kb(n: Norma) -> (f64, f64) {
    match n {
        Norma::Bt601 => (0.299, 0.114),
        Norma::Bt709 => (0.2126, 0.0722),
    }
}

/// R'G'B' (0–1) → 8-bitové Y'CbCr v obmedzenom rozsahu (ITU-R BT.601/BT.709).
pub fn rgb_na_ycbcr(c: [f64; 3], n: Norma) -> [u8; 3] {
    let (kr, kb) = kr_kb(n);
    let y = kr * c[0] + (1.0 - kr - kb) * c[1] + kb * c[2];
    let cb = (c[2] - y) / (2.0 * (1.0 - kb));
    let cr = (c[0] - y) / (2.0 * (1.0 - kr));
    let q = |v: f64| v.round().clamp(0.0, 255.0) as u8;
    [q(16.0 + 219.0 * y), q(128.0 + 224.0 * cb), q(128.0 + 224.0 * cr)]
}

/// Pruhy skúšobného obrazu (100 %): biela, žltá, azúrová, zelená, purpurová, červená, modrá, čierna.
pub const PRUHY: [[f64; 3]; 8] = [
    [1.0, 1.0, 1.0],
    [1.0, 1.0, 0.0],
    [0.0, 1.0, 1.0],
    [0.0, 1.0, 0.0],
    [1.0, 0.0, 1.0],
    [1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0],
    [0.0, 0.0, 0.0],
];

/// Skúšobný obraz NV12 `w`×`h`: 8 zvislých pruhov (pruh `i` od x = i·w/8).
pub fn skusobny_obraz(w: u32, h: u32, n: Norma) -> Arc<[u8]> {
    let krok = (w as usize).div_ceil(2) * 2;
    let (hu, hc) = (h as usize, (h as usize).div_ceil(2));
    let mut d = vec![0u8; krok * hu + krok * hc];
    let pruh = |x: usize| (x * 8 / (w as usize).max(1)).min(7);
    for y in 0..hu {
        for x in 0..krok {
            d[y * krok + x] = rgb_na_ycbcr(PRUHY[pruh(x.min(w as usize - 1))], n)[0];
        }
    }
    for y in 0..hc {
        for x in (0..krok).step_by(2) {
            let c = rgb_na_ycbcr(PRUHY[pruh(x.min(w as usize - 1))], n);
            let i = krok * hu + y * krok + x;
            d[i] = c[1];
            d[i + 1] = c[2];
        }
    }
    d.into()
}

/// Skúšobný dekodér (CI): snímka za každý paket, výstup v poradí času zobrazenia s oneskorením 2 snímok, najviac
/// 4 pakety vnútri a 8 snímok vonku (ako buffre CAPTURE).
#[derive(Debug)]
pub struct SyntetickyDekoder {
    vnutri: Vec<(i64, u64)>,
    koniec: bool,
    vonku: Arc<AtomicUsize>,
    obraz: Option<(u32, u32, Norma, Arc<[u8]>)>,
}

impl SyntetickyDekoder {
    /// `obraz` = rozmery snímok s pruhmi; `None` = dekodér bez obrazu (len čas).
    pub fn novy(obraz: Option<(u32, u32)>) -> SyntetickyDekoder {
        let obraz = obraz.filter(|&(w, h)| w > 0 && h > 0 && w <= 8192 && h <= 8192).map(|(w, h)| {
            let n = Norma::podla_vysky(h);
            (w, h, n, skusobny_obraz(w, h, n))
        });
        SyntetickyDekoder { vnutri: Vec::new(), koniec: false, vonku: Arc::new(AtomicUsize::new(0)), obraz }
    }
}

const SYNTETICKE_VNUTRI: usize = 4;
const SYNTETICKE_ONESKORENIE: usize = 2;
const SYNTETICKE_VONKU: usize = 8;

impl DekoderVidea for SyntetickyDekoder {
    fn popis(&self) -> String {
        if self.obraz.is_some() { "skúšobný (pruhy)".into() } else { "bez obrazu".into() }
    }

    fn posli(&mut self, p: &PaketVidea) -> Result<bool, String> {
        if self.vnutri.len() >= SYNTETICKE_VNUTRI {
            return Ok(false);
        }
        self.vnutri.push((p.pts_ns.unwrap_or(i64::MIN), p.id));
        Ok(true)
    }

    fn prijmi(&mut self, najviac: usize) -> Result<Vec<SnimkaDekodera>, String> {
        let mut v = Vec::new();
        while v.len() < najviac
            && (self.obraz.is_none() || self.vonku.load(Ordering::Acquire) < SYNTETICKE_VONKU)
            && (self.vnutri.len() > SYNTETICKE_ONESKORENIE || (self.koniec && !self.vnutri.is_empty()))
        {
            let i = (0..self.vnutri.len()).min_by_key(|&i| self.vnutri[i]).unwrap_or(0);
            let (_, id) = self.vnutri.remove(i);
            let obraz = self.obraz.as_ref().and_then(|(w, h, n, d)| {
                self.vonku.fetch_add(1, Ordering::AcqRel);
                let mut s = Snimka::v_pamati(*w, *h, *n, d.clone())?;
                s._navrat = Some(Navrat::Pocitadlo(self.vonku.clone()));
                Some(Arc::new(s))
            });
            v.push(SnimkaDekodera { id, obraz });
        }
        Ok(v)
    }

    fn koniec_toku(&mut self) {
        self.koniec = true;
    }

    fn vycerpany(&self) -> bool {
        self.koniec && self.vnutri.is_empty()
    }

    fn vyprazdni(&mut self) {
        self.vnutri.clear();
        self.koniec = false;
    }

    fn ma_obraz(&self) -> bool {
        self.obraz.is_some()
    }
}

/// Dekodér bez obrazu (len čas videa – `vid=no` alebo chýba hardvérový dekodér).
pub type PrazdnyDekoder = SyntetickyDekoder;

// ---------------------------------------------------------------------------------------------- V4L2

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
pub use v4l2::{V4l2Dekoder, v4l2_vie};

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod v4l2 {
    use super::*;
    use crate::abi::sys::MapaDmabuf;
    use orchidea_media::r5::TokVidea;
    use sklenik_v4l2::{PrudDekodera, UdalostDekodera};
    use std::collections::{BTreeSet, HashMap, VecDeque};
    use std::sync::OnceLock;
    use std::sync::mpsc::{Receiver, Sender, channel};

    /// Namapované roviny jednej snímky (buffer CAPTURE): jas a farba (môže byť ten istý dmabuf s posunom).
    #[derive(Debug, Clone)]
    struct MapaSnimky {
        jas: Arc<MapaDmabuf>,
        posun_jas: usize,
        farba: Arc<MapaDmabuf>,
        posun_farby: usize,
        krok_jas: usize,
        krok_farby: usize,
    }

    /// Hardvérový stavový dekodér V4L2 (meson-vdec – S905X3, bcm2835-codec – RPi).
    #[derive(Debug)]
    pub struct V4l2Dekoder {
        prud: PrudDekodera,
        ovladac: String,
        /// (w, h) z kontajnera – viditeľná časť buffra (dekodér zarovnáva výšku, napr. 1088).
        rozmer: (u32, u32),
        norma: Norma,
        mapy: HashMap<u32, MapaSnimky>,
        generacia: u64,
        navrat_tx: Sender<(u64, u32)>,
        navrat_rx: Receiver<(u64, u32)>,
        hotove: VecDeque<SnimkaDekodera>,
        /// Odoslané pakety bez vrátenej snímky (čas zobrazenia, id).
        cakajuce: BTreeSet<(i64, u64)>,
        cas_paketu: HashMap<u64, i64>,
        /// meson-vdec vracia nespoľahlivé časové značky (A6, X96 1. 12.) – snímka patrí najstaršiemu čakajúcemu
        /// paketu podľa času zobrazenia (stavový dekodér vydáva v poradí zobrazenia).
        neverit_znackam: bool,
        koniec_toku: bool,
        skoncil: bool,
    }

    /// H102: nájdený dekodér krabičky – zariadenie sa za behu nemení, takže po prvom nájdení sa `/dev/video*` už
    /// neprechádza (pri rýchlej zmene filmu ho môže ešte držať predošlý prehrávač a hľadanie by ho minulo).
    static NAJDENY: OnceLock<sklenik_v4l2::Dekoder> = OnceLock::new();

    fn najdi() -> Option<sklenik_v4l2::Dekoder> {
        if let Some(d) = NAJDENY.get() {
            return Some(d.clone());
        }
        let d = sklenik_v4l2::najdi()?;
        Some(NAJDENY.get_or_init(|| d).clone())
    }

    /// Dekodér krabičky, ktorý vie tok (H.264, HEVC); `Err` = dôvod, prečo nie.
    fn dekoder_pre(tok: TokVidea) -> Result<(sklenik_v4l2::Dekoder, u32), String> {
        let fourcc = match tok {
            TokVidea::H264 => sklenik_v4l2::H264,
            TokVidea::Hevc => sklenik_v4l2::HEVC,
            _ => return Err(format!("kodek {tok:?} hardvérový dekodér LÝRY zatiaľ nevie")),
        };
        najdi()
            .filter(|d| d.vie(fourcc))
            .map(|d| (d, fourcc))
            .ok_or_else(|| format!("hardvérový dekodér {} nie je", sklenik_v4l2::nazov(fourcc)))
    }

    /// H102: vie hardvérový dekodér krabičky tok (bez otvorenia prúdu)? `Err` = dôvod, prečo nie.
    pub fn v4l2_vie(tok: TokVidea) -> Result<(), String> {
        dekoder_pre(tok).map(|_| ())
    }

    impl V4l2Dekoder {
        /// Otvorí dekodér pre tok (H.264, HEVC), ak ho krabička má.
        pub fn otvor(tok: TokVidea, sirka: u32, vyska: u32) -> Result<V4l2Dekoder, String> {
            let (d, fourcc) = dekoder_pre(tok)?;
            let prud = PrudDekodera::otvor(&d.cesta, fourcc, sirka.max(16), vyska.max(16))
                .map_err(|e| format!("dekodér {}: {e}", d.cesta))?;
            let (navrat_tx, navrat_rx) = channel();
            Ok(V4l2Dekoder {
                prud,
                neverit_znackam: d.ovladac == "meson-vdec",
                ovladac: d.ovladac,
                rozmer: (sirka, vyska),
                norma: Norma::podla_vysky(vyska),
                mapy: HashMap::new(),
                generacia: 0,
                navrat_tx,
                navrat_rx,
                hotove: VecDeque::new(),
                cakajuce: BTreeSet::new(),
                cas_paketu: HashMap::new(),
                koniec_toku: false,
                skoncil: false,
            })
        }

        fn mapa(&mut self, index: u32) -> Option<MapaSnimky> {
            if let Some(m) = self.mapy.get(&index) {
                return Some(m.clone());
            }
            let s = self.prud.snimky()?;
            let [(fd_j, posun_j, krok_j), (fd_f, posun_f, krok_f)] = s.roviny_kms(index as usize)?;
            let jas = Arc::new(MapaDmabuf::otvor(fd_j).ok()?);
            let farba = if fd_f == fd_j { jas.clone() } else { Arc::new(MapaDmabuf::otvor(fd_f).ok()?) };
            let m = MapaSnimky {
                jas,
                posun_jas: posun_j as usize,
                farba,
                posun_farby: posun_f as usize,
                krok_jas: krok_j as usize,
                krok_farby: krok_f as usize,
            };
            self.mapy.insert(index, m.clone());
            Some(m)
        }
    }

    impl DekoderVidea for V4l2Dekoder {
        fn popis(&self) -> String {
            format!("v4l2m2m ({})", self.ovladac)
        }

        fn posli(&mut self, p: &PaketVidea) -> Result<bool, String> {
            let Some((i, buf)) = self.prud.volny_vstup() else { return Ok(false) };
            if p.data.len() > buf.len() {
                return Err(format!("paket {} B je väčší ako buffer dekodéra {} B", p.data.len(), buf.len()));
            }
            buf[..p.data.len()].copy_from_slice(&p.data);
            self.prud.posli(i, p.data.len(), p.id).map_err(|e| format!("dekodér: {e}"))?;
            let pts = p.pts_ns.unwrap_or(i64::MIN);
            self.cakajuce.insert((pts, p.id));
            self.cas_paketu.insert(p.id, pts);
            // poistka pamäte: pakety bez snímky (dekodér niektoré nevráti)
            while self.cakajuce.len() > 512 {
                if let Some(x) = self.cakajuce.pop_first() {
                    self.cas_paketu.remove(&x.1);
                }
            }
            Ok(true)
        }

        fn prijmi(&mut self, najviac: usize) -> Result<Vec<SnimkaDekodera>, String> {
            while let Ok((g, index)) = self.navrat_rx.try_recv() {
                if g == self.generacia {
                    let _ = self.prud.vrat(index);
                }
            }
            if self.koniec_toku && !self.skoncil {
                self.prud.koniec_toku();
            }
            for u in self.prud.spracuj().map_err(|e| format!("dekodér: {e}"))? {
                match u {
                    UdalostDekodera::ZmenaZdroja => {
                        // staré snímky drží vykresľovanie cez mapy (dmabuf žije, kým je namapovaný)
                        self.mapy.clear();
                        self.generacia += 1;
                        self.prud.priprav_snimky().map_err(|e| format!("snímky dekodéra: {e}"))?;
                        // kontajner bez rozmerov (MPEG-TS): rozmer buffra dekodéra (výška môže byť zarovnaná)
                        if (self.rozmer.0 < 16 || self.rozmer.1 < 16)
                            && let Some(s) = self.prud.snimky()
                        {
                            self.rozmer = (s.sirka, s.vyska);
                            self.norma = Norma::podla_vysky(s.vyska);
                        }
                    }
                    UdalostDekodera::Snimka { index, id } => {
                        let id = match (self.neverit_znackam, self.cas_paketu.get(&id)) {
                            (false, Some(&pts)) => {
                                self.cakajuce.remove(&(pts, id));
                                id
                            }
                            _ => match self.cakajuce.pop_first() {
                                Some((_, najstarsi)) => najstarsi,
                                None => id,
                            },
                        };
                        self.cas_paketu.remove(&id);
                        let Some(MapaSnimky { jas, posun_jas, farba, posun_farby, krok_jas, krok_farby }) =
                            self.mapa(index)
                        else {
                            let _ = self.prud.vrat(index);
                            continue;
                        };
                        let s = Snimka {
                            sirka: self.rozmer.0,
                            vyska: self.rozmer.1,
                            norma: self.norma,
                            obsah: Obsah::Dmabuf { jas, posun_jas, farba, posun_farby, krok_jas, krok_farby },
                            _navrat: Some(Navrat::Kanal(self.navrat_tx.clone(), self.generacia, index)),
                        };
                        self.hotove.push_back(SnimkaDekodera { id, obraz: Some(Arc::new(s)) });
                    }
                    UdalostDekodera::Chybna => {}
                    UdalostDekodera::Koniec => self.skoncil = true,
                }
            }
            let n = najviac.min(self.hotove.len());
            Ok(self.hotove.drain(..n).collect())
        }

        fn koniec_toku(&mut self) {
            self.koniec_toku = true;
            self.prud.koniec_toku();
        }

        fn vycerpany(&self) -> bool {
            self.skoncil && self.hotove.is_empty()
        }

        fn vyprazdni(&mut self) {
            let _ = self.prud.vyprazdni();
            self.hotove.clear();
            self.cakajuce.clear();
            self.cas_paketu.clear();
            self.koniec_toku = false;
            self.skoncil = false;
        }

        fn ma_obraz(&self) -> bool {
            true
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn paket(id: u64, pts: i64) -> PaketVidea {
        PaketVidea {
            tok: orchidea_media::r5::TokVidea::H264,
            data: vec![0, 0, 0, 1, 0x65],
            id,
            pts_ns: Some(pts),
            trvanie_ns: None,
            klucovy: id == 1,
            parametre: id == 1,
            prerusenie: false,
        }
    }

    #[test]
    fn synteticky_dekoder_v_poradi_zobrazenia_s_obmedzenim() {
        let mut d = SyntetickyDekoder::novy(Some((64, 48)));
        // poradie dekódovania I P B B (pts 0, 3, 1, 2)
        for (id, pts) in [(1, 0), (2, 3), (3, 1), (4, 2)] {
            assert!(d.posli(&paket(id, pts)).unwrap());
        }
        assert!(!d.posli(&paket(5, 4)).unwrap(), "najviac 4 pakety vnútri");
        let v = d.prijmi(8).unwrap();
        assert_eq!(v.iter().map(|s| s.id).collect::<Vec<_>>(), vec![1, 3]);
        d.koniec_toku();
        let w = d.prijmi(8).unwrap();
        assert_eq!(w.iter().map(|s| s.id).collect::<Vec<_>>(), vec![4, 2]);
        assert!(d.vycerpany());
        // snímky vonku sa počítajú, kým ich niekto drží
        assert_eq!(d.vonku.load(Ordering::SeqCst), 4);
        drop(v);
        drop(w);
        assert_eq!(d.vonku.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn skusobny_obraz_a_prevod_farieb() {
        let s = Snimka::v_pamati(16, 8, Norma::Bt601, skusobny_obraz(16, 8, Norma::Bt601)).unwrap();
        let (w, h, krok, bgr) = s.na_bgr0().unwrap();
        assert_eq!((w, h, krok), (16, 8, 64));
        // pruh 5 (červená) od x = 10
        let b = &bgr[10 * 4..10 * 4 + 4];
        assert!(b[2] >= 250 && b[1] <= 5 && b[0] <= 5, "{b:?}");
        // softvérové kreslenie do rámca 32×8 (rgba): obraz 16×8 → 16 bodov šírky v strede, okraje čierne
        let mut ciel = vec![7u8; 32 * 8 * 4];
        s.kresli_sw(32, 8, 32 * 4, [0, 1, 2, 3], &mut ciel);
        assert_eq!(&ciel[0..4], &[0, 0, 0, 255]);
        let v = &ciel[(8 + 10) * 4..(8 + 10) * 4 + 4];
        assert!(v[0] >= 250 && v[1] <= 5 && v[2] <= 5 && v[3] == 255, "{v:?}");
    }

    #[test]
    fn video_out_params_atomicky() {
        let v = VystupVidea::novy();
        assert_eq!(v.parametre_vystupu(), None);
        v.nastav_rozmer(Some(RozmerVidea {
            zdroj: (1920, 1080),
            zobrazeny: (1920, 1080),
            norma: Norma::Bt709,
        }));
        let p = v.parametre_vystupu().unwrap();
        assert_eq!(p.kluc("dw"), Some(&Hodnota::Cislo(1920)));
        assert_eq!(p.kluc("dh"), Some(&Hodnota::Cislo(1080)));
        assert_eq!(p.kluc("rotate"), Some(&Hodnota::Cislo(0)));
        assert_eq!(p.kluc("colormatrix"), Some(&Hodnota::text("bt.709")));
        v.nastav_rozmer(None);
        assert_eq!(v.parametre_vystupu(), None);
    }
}

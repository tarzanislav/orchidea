//! Vlastný ovládač obrazovky cez DRM/KMS jadra Linux – **chladný obraz** (R158).
//!
//! Meranie na X96 Max Plus (22. 11. 2026) ukázalo, že krabičku v pokoji nezohrieva procesor, ale obraz:
//! obvod obrazu (VPU) číta obraz z pamäte DDR stále dokola, aj keď sa nemení, a vysielač HDMI beží na takte
//! bodov. 4K → Full HD znížilo ustálenú teplotu o 23 °C. Tento ovládač ide ďalej – rovnakým smerom, akým
//! idú vedecké práce o energii (energiu žerie **pohyb dát**, nie výpočet – Horowitz, ISSCC 2014):
//!
//! 1. **najnižšia bežná obnova, ktorú televízor sám ponúka** (1080p24/25/30 – takt bodov a vysielača HDMI
//!    74,25 MHz namiesto 148,5 MHz; režim sa berie len zo zoznamu televízora, nič sa nevymýšľa),
//! 2. **16 bitov na bod (RGB565) a polovičné rozlíšenie** – rovina OSD obvodu obrazu má vlastný zväčšovač,
//!    takže z pamäte sa číta 960 × 540 × 2 B × 24 Hz ≈ 25 MB/s namiesto 1920 × 1080 × 4 B × 60 Hz ≈ 500 MB/s
//!    (20× menej); zväčšenie robí obvod obrazu za letu, bez práce procesora,
//! 3. **čierny obraz** (rovina vypnutá – z pamäte sa nečíta nič, televízor má stále signál, prebudenie
//!    okamžité) a **vypnutý obraz** (CRTC vypnuté – stojí kódovač obrazu aj vysielač HDMI).
//!
//! Používa atómové nastavenie (atomic KMS) – každá zmena sa najprv **vyskúša nanečisto** (TEST_ONLY), až
//! potom sa použije; keď ovládač jadra niečo nedovolí, KLÍČ ostane pri obyčajnom `/dev/fb0`. To isté
//! rozhranie neskôr použije ORCHIDEA na video: rovina VD1 prijíma NV12 priamo z hardvérového dekodéra.
//!
//! Žiadny nebezpečný kód – volania jadra sú v `sys.rs`.

use crate::chlad::{Ciel, StavObrazu};
use crate::sys;
use sklenik_karta::ObnovaFilmu;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

const fn iowr(nr: u32, velkost: usize) -> std::ffi::c_ulong {
    ((3u32 << 30) | ((velkost as u32) << 16) | (0x64 << 8) | nr) as std::ffi::c_ulong
}
const fn iow(nr: u32, velkost: usize) -> std::ffi::c_ulong {
    ((1u32 << 30) | ((velkost as u32) << 16) | (0x64 << 8) | nr) as std::ffi::c_ulong
}

// štruktúry presne podľa include/uapi/drm/drm.h a drm_mode.h (veľkosti overuje skúška nižšie)
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Schopnost {
    schopnost: u64,
    hodnota: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Zdroje {
    fb_id_ptr: u64,
    crtc_id_ptr: u64,
    connector_id_ptr: u64,
    encoder_id_ptr: u64,
    count_fbs: u32,
    count_crtcs: u32,
    count_connectors: u32,
    count_encoders: u32,
    min_width: u32,
    max_width: u32,
    min_height: u32,
    max_height: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Konektor {
    encoders_ptr: u64,
    modes_ptr: u64,
    props_ptr: u64,
    prop_values_ptr: u64,
    count_modes: u32,
    count_props: u32,
    count_encoders: u32,
    encoder_id: u32,
    connector_id: u32,
    connector_type: u32,
    connector_type_id: u32,
    connection: u32,
    mm_width: u32,
    mm_height: u32,
    subpixel: u32,
    pad: u32,
}

/// `struct drm_mode_modeinfo` – režim obrazu tak, ako ho hlási televízor (EDID) cez ovládač jadra.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct ModeInfo {
    pub clock: u32,
    pub hdisplay: u16,
    hsync_start: u16,
    hsync_end: u16,
    pub htotal: u16,
    hskew: u16,
    pub vdisplay: u16,
    vsync_start: u16,
    vsync_end: u16,
    pub vtotal: u16,
    vscan: u16,
    pub vrefresh: u32,
    pub flags: u32,
    pub typ: u32,
    name: [u8; 32],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Koder {
    encoder_id: u32,
    encoder_type: u32,
    crtc_id: u32,
    possible_crtcs: u32,
    possible_clones: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ZdrojeRovin {
    plane_id_ptr: u64,
    count_planes: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rovina {
    plane_id: u32,
    crtc_id: u32,
    fb_id: u32,
    possible_crtcs: u32,
    gamma_size: u32,
    count_format_types: u32,
    format_type_ptr: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct VlastnostiObjektu {
    props_ptr: u64,
    prop_values_ptr: u64,
    count_props: u32,
    obj_id: u32,
    obj_type: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Vlastnost {
    values_ptr: u64,
    enum_blob_ptr: u64,
    prop_id: u32,
    flags: u32,
    name: [u8; 32],
    count_values: u32,
    count_enum_blobs: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HlupyBuffer {
    height: u32,
    width: u32,
    bpp: u32,
    flags: u32,
    handle: u32,
    pitch: u32,
    size: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct MapovanieBuffra {
    handle: u32,
    pad: u32,
    offset: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rukovat {
    handle: u32,
}

/// `struct drm_mode_closefb` (H38).
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ZatvorSnimku {
    fb_id: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Snimka2 {
    fb_id: u32,
    width: u32,
    height: u32,
    pixel_format: u32,
    flags: u32,
    handles: [u32; 4],
    pitches: [u32; 4],
    offsets: [u32; 4],
    pad: u32,
    modifier: [u64; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Atomicky {
    flags: u32,
    count_objs: u32,
    objs_ptr: u64,
    count_props_ptr: u64,
    props_ptr: u64,
    prop_values_ptr: u64,
    reserved: u64,
    user_data: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct NovyBlob {
    data: u64,
    length: u32,
    blob_id: u32,
}

/// H66: `struct drm_mode_crtc` (DRM_IOCTL_MODE_GETCRTC) – stav CRTC v jadre: snímka hlavnej roviny a režim
/// (`mode_valid` = CRTC má režim). Na 32-bitovom ARM rovnaké rozloženie (u64 zarovnaný na 8 B, 104 B bez výplne).
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct StavCrtc {
    set_connectors_ptr: u64,
    count_connectors: u32,
    crtc_id: u32,
    fb_id: u32,
    x: u32,
    y: u32,
    gamma_size: u32,
    mode_valid: u32,
    mode: ModeInfo,
}

const SET_CLIENT_CAP: std::ffi::c_ulong = iow(0x0D, 16);
const GET_CAP: std::ffi::c_ulong = iowr(0x0C, 16);
const GETRESOURCES: std::ffi::c_ulong = iowr(0xA0, 64);
/// H66: `DRM_IOCTL_MODE_GETCRTC` = `DRM_IOWR(0xA1, struct drm_mode_crtc)`.
const GETCRTC: std::ffi::c_ulong = iowr(0xA1, 104);
const GETENCODER: std::ffi::c_ulong = iowr(0xA6, 20);
const GETCONNECTOR: std::ffi::c_ulong = iowr(0xA7, 80);
const GETPROPERTY: std::ffi::c_ulong = iowr(0xAA, 64);
const RMFB: std::ffi::c_ulong = iowr(0xAF, 4);
const CREATE_DUMB: std::ffi::c_ulong = iowr(0xB2, 32);
const MAP_DUMB: std::ffi::c_ulong = iowr(0xB3, 16);
const DESTROY_DUMB: std::ffi::c_ulong = iowr(0xB4, 4);
const GETPLANERESOURCES: std::ffi::c_ulong = iowr(0xB5, 16);
const GETPLANE: std::ffi::c_ulong = iowr(0xB6, 32);
const ADDFB2: std::ffi::c_ulong = iowr(0xB8, 104);
const OBJ_GETPROPERTIES: std::ffi::c_ulong = iowr(0xB9, 32);
const ATOMIC: std::ffi::c_ulong = iowr(0xBC, 56);
const CREATEPROPBLOB: std::ffi::c_ulong = iowr(0xBD, 16);
const DESTROYPROPBLOB: std::ffi::c_ulong = iowr(0xBE, 4);
/// H38: `DRM_IOCTL_MODE_CLOSEFB` (jadro 6.8+) – ako RMFB, ale rovinu ani CRTC nevypne: snímka žije, kým ju rovina
/// zobrazuje (prechod medzi dvoma procesmi bez bliknutia).
const CLOSEFB: std::ffi::c_ulong = iowr(0xD0, 8);
/// H38: `DRM_IOCTL_DROP_MASTER` = `DRM_IO(0x1f)` (bez argumentu).
const DROP_MASTER: std::ffi::c_ulong = (0x64 << 8) | 0x1f;

/// **H122:** riadok hostiteľa prehrávaču pred Stop (reštart prehrávača S3 – iný zvuk HLS, obrázkové titulky; iná
/// stanica): posledná snímka videa ostane na obrazovke aj po skončení procesu (CLOSEFB), kým ďalší prehrávač
/// neukáže svoju prvú – bez čiernej medzi nimi.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const RIADOK_PONECHAJ_OBRAZ: &str = "PONECHAJ_OBRAZ";
/// H122: prehrávač dostal [`RIADOK_PONECHAJ_OBRAZ`].
static PONECHAT_OBRAZ: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// **H168 (kontrola H178 d4):** riadok hostiteľa pre **nový** prehrávač toho istého filmu (zmena stopy, nová
/// relácia HLS, nie ďalší diel): režim obrazovky predošlého prehrávača smie ostať, keď prúd snímkovú frekvenciu
/// nehlási ([`Kms::rezim_predosleho_prehravaca`]).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const RIADOK_PONECHAJ_REZIM: &str = "PONECHAJ_REZIM";
static PONECHAT_REZIM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// H168: prehrávač dostal [`RIADOK_PONECHAJ_REZIM`].
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn ponechaj_rezim() {
    PONECHAT_REZIM.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// H168: smie nový prehrávač ostať v režime predošlého (ten istý film)?
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn ponechat_rezim() -> bool {
    PONECHAT_REZIM.load(std::sync::atomic::Ordering::Relaxed)
}

/// H122: hostiteľ chce snímku ponechať (riadok [`RIADOK_PONECHAJ_OBRAZ`] na vstupe prehrávača).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn ponechaj_obraz() {
    PONECHAT_OBRAZ.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// H122: má sa posledná snímka videa ponechať na obrazovke aj po skončení prehrávača?
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn ponechat_obraz() -> bool {
    PONECHAT_OBRAZ.load(std::sync::atomic::Ordering::Relaxed)
}

/// **H131 (nález H129 D3):** najdlhšie držanie snímky, ktorú tento prehrávač neukázal sám – posledná snímka
/// predošlej stanice ([`Kms::drz_snimku`]) alebo predošlého prehrávača ([`RIADOK_PONECHAJ_OBRAZ`]) – kým neukáže
/// svoju prvú. Potom rovina videa preč: radšej čierna ako zamrznutý obraz so zvukom (bod 27 testu 8. 12.).
/// 3 s > najdlhšie zmerané prepnutie stanice na 02 X96 (`prvy_obraz_ms` 1302–2388, 14 prepnutí 8. 12.).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const LEHOTA_DRZANIA: Duration = Duration::from_secs(3);

/// **H131:** vypršala lehota držania cudzej snímky? `drzana` = (od kedy, už ju nahradila prvá snímka ďalšej
/// stanice), `cudzia_od` = od kedy rovina videa ukazuje snímku predošlého prehrávača, `video_zapnute` = tento
/// proces už ukázal vlastnú. Vráti druh (`stanica`, `prehravac`) a čas držania.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
fn vyprsane_drzanie(
    drzana: Option<(Instant, bool)>,
    cudzia_od: Option<Instant>,
    video_zapnute: bool,
    teraz: Instant,
) -> Option<(&'static str, Duration)> {
    let (od, druh) = match (drzana, cudzia_od) {
        // prvá snímka ďalšej stanice už ide na obrazovku – držaná sa uvoľní po prepnutí (`udalosti`)
        (Some((_, true)), _) => return None,
        (Some((od, false)), _) => (od, "stanica"),
        (None, Some(od)) if !video_zapnute => (od, "prehravac"),
        _ => return None,
    };
    let t = teraz.saturating_duration_since(od);
    (t >= LEHOTA_DRZANIA).then_some((druh, t))
}

/// **H135 (nález H134 d5):** lehota cudzej snímky predošlého prehrávača počas pauzy stojí – pauza pred prvou vlastnou
/// snímkou (v pauze sa nedekóduje, ponechaná snímka zodpovedá polohe pauzy) nesmie po 3 s dať čiernu. `pauza_od` =
/// od kedy pauza trvá; po pokračovaní sa `cudzia_od` posunie o čas pauzy. Vráti (`cudzia_od`, `pauza_od`) na
/// uloženie a `cudzia_od` na porovnanie s lehotou (počas pauzy `None`).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
fn lehota_s_pauzou(
    cudzia_od: Option<Instant>,
    pauza_od: Option<Instant>,
    pauza: bool,
    teraz: Instant,
) -> (Option<Instant>, Option<Instant>, Option<Instant>) {
    match (cudzia_od, pauza) {
        (None, _) => (None, None, None),
        (Some(od), true) => (Some(od), Some(pauza_od.unwrap_or(teraz)), None),
        (Some(od), false) => {
            let od = pauza_od.map_or(od, |p| od + teraz.saturating_duration_since(p));
            (Some(od), None, Some(od))
        }
    }
}

const CAP_DUMB_BUFFER: u64 = 1;
const CLIENT_CAP_UNIVERSAL_PLANES: u64 = 2;
const CLIENT_CAP_ATOMIC: u64 = 3;
const OBJ_CRTC: u32 = 0xcccc_cccc;
const OBJ_CONNECTOR: u32 = 0xc0c0_c0c0;
const OBJ_PLANE: u32 = 0xeeee_eeee;
const ATOMIC_TEST_ONLY: u32 = 0x0100;
const ATOMIC_ALLOW_MODESET: u32 = 0x0400;
const MODE_TYPE_PREFERRED: u32 = 1 << 3;
const MODE_FLAG_INTERLACE: u32 = 1 << 4;
const MODE_FLAG_3D_MASK: u32 = 0x1f << 14;
/// H66: `DRM_MODE_FLAG_PIC_AR_MASK` – pomer strán obrazu v príznakoch režimu (jadro ho klientovi bez
/// `DRM_CLIENT_CAP_ASPECT_RATIO` odstráni; Weston túto schopnosť zapína).
const MODE_FLAG_PIC_AR_MASK: u32 = 0x0f << 19;
const PLANE_TYPE_PRIMARY: u64 = 1;
const PLANE_TYPE_OVERLAY: u64 = 0;

/// Formáty bodov (fourcc).
pub const RGB565: u32 = u32::from_le_bytes(*b"RG16");
pub const XRGB8888: u32 = u32::from_le_bytes(*b"XR24");
pub const NV12: u32 = u32::from_le_bytes(*b"NV12");

/// Režim obrazu bez technických podrobností – na výber a na obrazovku.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rezim {
    pub sirka: u16,
    pub vyska: u16,
    /// Obnova v Hz (presná, napr. 23,976).
    pub obnova: f64,
    /// Takt bodov (kHz) = takt vysielača HDMI.
    pub takt_khz: u32,
    pub prekladany: bool,
    pub preferovany: bool,
}

impl Rezim {
    pub fn z(m: &ModeInfo) -> Rezim {
        let body = m.htotal as f64 * m.vtotal as f64;
        let mut obnova = if body > 0.0 { m.clock as f64 * 1000.0 / body } else { m.vrefresh as f64 };
        if m.flags & MODE_FLAG_INTERLACE != 0 {
            obnova *= 2.0;
        }
        Rezim {
            sirka: m.hdisplay,
            vyska: m.vdisplay,
            obnova,
            takt_khz: m.clock,
            prekladany: m.flags & (MODE_FLAG_INTERLACE | MODE_FLAG_3D_MASK) != 0,
            preferovany: m.typ & MODE_TYPE_PREFERRED != 0,
        }
    }

    pub fn popis(&self) -> String {
        let obnova = if (self.obnova - self.obnova.round()).abs() < 0.01 {
            format!("{:.0}", self.obnova)
        } else {
            format!("{:.3}", self.obnova).replace('.', ",")
        };
        format!("{}×{} · {obnova} Hz", self.sirka, self.vyska)
    }

    /// **H378:** krátko pre riadky `kľúč=hodnota` – `1920x1080@50`, `1920x1080@23.976`.
    pub fn kratko(&self) -> String {
        let obnova = if (self.obnova - self.obnova.round()).abs() < 0.01 {
            format!("{:.0}", self.obnova)
        } else {
            format!("{:.3}", self.obnova)
        };
        format!("{}x{}@{obnova}", self.sirka, self.vyska)
    }
}

/// **H378:** režim obrazovky KLÍČA. Keď po obrazovke štartu príde Domov (`domov`), hneď **režim Domova**
/// ([`vyber_rezim_domov`]) – Domov potom prevezme obraz bez zmeny režimu (H66) a televízor sa nesynchronizuje znova
/// uprostred štartu (vlastník 23. 12.: „pri zmene priebehu vždy preblikla obrazovka“ – predtým jadro 1080p60 →
/// KLÍČ chladne 1080p24 → Domov 1080p50, dve zmeny režimu). Inak ako doteraz podľa cieľa ([`vyber_rezim`]).
///
/// **H378 (2):** `beziaci` = režim, v ktorom CRTC už beží ([`Kms::rezim_crtc`] – konzola jadra fbdev, KLÍČ, iný
/// proces): keď je to režim vhodný pre Domov ([`rezim_domova_bez_zmeny`]), ostáva – žiadna zmena režimu, televízor
/// nestratí obraz ani na chvíľu.
///
/// **H445:** poradie pokusov o kreslenie obrazovky KLÍČA. Vlastník 25. 12. (X96): „pri nabiehaní je vidieť 3 snímky
/// obrázku Orchidey, ako sa prepnú – stredný je rozmazanejší“. Z kódu [F]: obraz jadra (fbdev) aj Domov kreslia
/// obrázok štartu v 1920 × 1080 × 32 b, ale KLÍČ v chladnom cieli (predvolený aj v režime používateľa) v 960 × 540
/// × 16 b ([`Kreslenie::chladne`]) – obrázok sa zmenšil na polovicu, stratil farby (RGB565) a obvod obrazu ho
/// zväčšil späť 2× (rozmazaný stredný snímok). Keď sa do nového buffra kreslí obrazovka štartu pred Domovom
/// (`start_pred_domovom`), najprv **presne snímka rozhrania Domova** ([`Kreslenie::rozhrania_domova`]) – všetky tri
/// snímky sú bod po bode rovnaké. Teplo: obrazovka štartu trvá len do Domova, ktorý potom číta z pamäte rovnako
/// (1080p × 32 b). Ak ovládač snímku Domova neprijme, ďalej ako doteraz podľa cieľa.
pub fn poradie_kreslenia(r: &Rezim, ciel: Ciel, ostre: bool, start_pred_domovom: bool) -> Vec<Kreslenie> {
    let plne16 = Kreslenie { sirka: r.sirka as u32, vyska: r.vyska as u32, bitov: 16 };
    let podla_ciela = match ciel {
        Ciel::Povodny => vec![Kreslenie::povodne(r)],
        Ciel::Chladny if ostre => vec![plne16, Kreslenie::povodne(r)],
        Ciel::Chladny => vec![Kreslenie::chladne(r), plne16, Kreslenie::povodne(r)],
    };
    let pred_domovom = [Kreslenie::rozhrania_domova(r), Kreslenie::povodne(r)];
    let mut v = Vec::new();
    for k in pred_domovom.into_iter().filter(|_| start_pred_domovom).chain(podla_ciela) {
        if !v.contains(&k) {
            v.push(k);
        }
    }
    v
}

pub fn vyber_rezim_startu(
    rezimy: &[Rezim],
    ciel: Ciel,
    domov: bool,
    beziaci: Option<usize>,
) -> Option<usize> {
    if domov && let Some(i) = rezim_domova_bez_zmeny(rezimy, beziaci) {
        return Some(i);
    }
    vyber_rezim(rezimy, ciel)
}

/// **H378 (2, vlastník 23. 12. 13:48: „medzi obrázkom prvej orchidey a ďalším je asi 4–5 s čierna obrazovka“):**
/// režim Domova bez zbytočnej zmeny režimu. Keď CRTC už beží v režime s rovnakým rozmerom ako režim Domova
/// ([`vyber_rezim_domov`]), neprekladanom a s obnovou 49–61 Hz (jadro štartuje v 1080p60 – `video=` v x96.conf),
/// Domov aj obrazovka štartu ho prevezmú tak, ako je – televízor sa nesynchronizuje znova (pri každej zmene režimu
/// je obraz 1–5 s čierny, [H] podľa televízora). Takt HDMI je pri 1080p50 aj 1080p60 rovnaký (148,5 MHz); pri 60 Hz
/// sa z pamäte číta o 20 % viac (Domov 1920 × 1080 × 32 b: 498 namiesto 415 MB/s) – [H] teplo zanedbateľné, overí
/// riadok DOMOV_POKOJ. Inak (CRTC bez režimu, film 24 Hz, iný rozmer) režim Domova ako doteraz.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn rezim_domova_bez_zmeny(rezimy: &[Rezim], beziaci: Option<usize>) -> Option<usize> {
    let p = vyber_rezim_domov(rezimy)?;
    let d = rezimy[p];
    let vhodny = |r: &Rezim| {
        (r.sirka, r.vyska) == (d.sirka, d.vyska) && !r.prekladany && r.obnova >= 49.0 && r.obnova <= 61.0
    };
    Some(beziaci.filter(|&b| rezimy.get(b).is_some_and(vhodny)).unwrap_or(p))
}

/// Vyberie režim zo zoznamu televízora. Nikdy si režim nevymýšľa – iba vyberá z toho, čo televízor ponúkol;
/// 4K sa nevyberie nikdy (meranie: +23 °C).
pub fn vyber_rezim(rezimy: &[Rezim], ciel: Ciel) -> Option<usize> {
    let bezne = |r: &Rezim| !r.prekladany && r.obnova >= 23.0 && r.obnova <= 61.0;
    let s_rozmerom = |w: u16, h: u16| {
        rezimy.iter().enumerate().filter(move |(_, r)| bezne(r) && r.sirka == w && r.vyska == h)
    };
    // pri rovnakej obnove radšej presná (24,000 pred 23,976 – vyšší takt o 1/1000)
    let najnizsia = |w: u16, h: u16| {
        s_rozmerom(w, h).min_by(|a, b| {
            a.1.obnova.round().total_cmp(&b.1.obnova.round()).then(b.1.takt_khz.cmp(&a.1.takt_khz))
        })
    };
    let najvyssia = |w: u16, h: u16| {
        s_rozmerom(w, h).filter(|(_, r)| r.obnova >= 49.0).max_by(|a, b| {
            a.1.obnova.round().total_cmp(&b.1.obnova.round()).then(a.1.takt_khz.cmp(&b.1.takt_khz))
        })
    };
    let vyber = match ciel {
        Ciel::Chladny => najnizsia(1920, 1080).or_else(|| najnizsia(1280, 720)),
        Ciel::Povodny => najvyssia(1920, 1080).or_else(|| najvyssia(1280, 720)),
    };
    vyber.map(|(i, _)| i).or_else(|| {
        // neznámy televízor: preferovaný režim, ak nie je väčší ako Full HD, inak najmenší takt od 720 riadkov
        rezimy
            .iter()
            .position(|r| r.preferovany && bezne(r) && r.vyska <= 1080)
            .or_else(|| {
                rezimy
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| bezne(r) && r.vyska >= 720 && r.vyska <= 1080)
                    .min_by_key(|(_, r)| r.takt_khz)
                    .map(|(i, _)| i)
            })
            .or_else(|| (!rezimy.is_empty()).then_some(0))
    })
}

/// Režim pre Domov (A8, 4. 12. 2026): Domov sa ovláda diaľkovým ovládačom – pri 24 Hz trvá snímka 42 ms a odozva je
/// pomalá (05 RPi 400 hlásila 3. 12. „1920×1080 · 24 Hz“). Full HD (inak 720p) s **najnižšou obnovou od 49 Hz**
/// (v Európe 50 Hz – menší takt ako 60 Hz); pri rovnakej obnove presná (50,000 pred 49,95). Ak ju TV neponúka, ako
/// doteraz najchladnejší režim. Film si režim vyberá sám podľa snímok za sekundu. [H] Rozdiel teploty medzi 24 a 50 Hz
/// pri nemennom Domove je malý – overí meranie na krabičke.
///
/// **H135 (zvyšok H130):** široký televízor ([`siroky_televizor`] – natívny režim z EDID 21 : 9) dostane najprv
/// **2560 × 1080** s tým istým pravidlom obnovy (plocha Domova 21 : 9 bez čiernych pásov). Ako pri 4K (Domov vždy
/// Full HD) ostáva Domov na 1080 riadkoch aj na doske 4K – 3440 × 1440 a 3840 × 1600 len ručne v Nastaveniach;
/// televízor bez 2560 × 1080 a televízor 16 : 9 (aj keď 2560 × 1080 ponúka) ako doteraz.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn vyber_rezim_domov(rezimy: &[Rezim]) -> Option<usize> {
    rezim_domov(rezimy, siroky_televizor(rezimy))
}

/// **H139 (D5 kontroly H138):** záloha režimu Domova bez širokého režimu – Full HD (inak 720p) s pravidlom obnovy
/// [`vyber_rezim_domov`]; keď sa 2560 × 1080 širokého televízora nedá nastaviť (atomický commit zlyhá – takt HDMI,
/// šírka roviny), Domov nabehne na 1920 × 1080 namiesto chyby obrazovky.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn zaloha_rezimu_domov(rezimy: &[Rezim]) -> Option<usize> {
    rezim_domov(rezimy, false)
}

#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
fn rezim_domov(rezimy: &[Rezim], siroky: bool) -> Option<usize> {
    let siroky = siroky.then_some((2560u16, 1080u16));
    for (w, h) in siroky.into_iter().chain([(1920u16, 1080u16), (1280, 720)]) {
        let najlepsi = rezimy
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                !r.prekladany && r.sirka == w && r.vyska == h && r.obnova >= 49.0 && r.obnova <= 61.0
            })
            .min_by(|a, b| {
                a.1.obnova.round().total_cmp(&b.1.obnova.round()).then(b.1.takt_khz.cmp(&a.1.takt_khz))
            });
        if let Some((i, _)) = najlepsi {
            return Some(i);
        }
    }
    vyber_rezim(rezimy, Ciel::Chladny)
}

/// H130: pomer strán 21 : 9 – 64 : 27 (2560 × 1080, 2,370), 43 : 18 (3440 × 1440, 2,389), 12 : 5 (3840 × 1600,
/// 2,4); ± 2 % okolo 2,37 až 2,4. H135: presunuté z `nastavenia_tv` (Domov ho potrebuje aj v [`vyber_rezim_domov`]).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn rezim_21_9(r: &Rezim) -> bool {
    let p = r.sirka as f64 / r.vyska.max(1) as f64;
    (2.32..=2.45).contains(&p)
}

/// **H130:** široký televízor (21 : 9) – preferovaný režim z EDID (prvý podrobný časovač = natívne rozlíšenie
/// panelu) má pomer 21 : 9. Len vtedy sa na výber ponúknu režimy 21 : 9 – televízor 16 : 9, ktorý 2560 × 1080
/// v zozname tiež má (napr. pre počítače), ostáva bez zmeny. H135: presunuté z `nastavenia_tv`.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn siroky_televizor(rezimy: &[Rezim]) -> bool {
    rezimy.iter().any(|r| r.preferovany && rezim_21_9(r))
}

/// Ako sa kreslí: rozmery plátna a bity na bod. Plátno menšie ako režim zväčší obvod obrazu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kreslenie {
    pub sirka: u32,
    pub vyska: u32,
    /// 16 (RGB565) alebo 32 (XRGB8888).
    pub bitov: u32,
}

impl Kreslenie {
    /// Chladné kreslenie: polovičné rozlíšenie (najviac 2× zväčšenie – písmo ostane čitateľné, obvod obrazu
    /// dovolí až 5×) a 16 bitov. Pri malých režimoch plné rozlíšenie.
    pub fn chladne(r: &Rezim) -> Kreslenie {
        let (w, h) = (r.sirka as u32, r.vyska as u32);
        if w >= 1600 && h >= 900 {
            Kreslenie { sirka: w / 2, vyska: h / 2, bitov: 16 }
        } else {
            Kreslenie { sirka: w, vyska: h, bitov: 16 }
        }
    }

    pub fn povodne(r: &Rezim) -> Kreslenie {
        Kreslenie { sirka: r.sirka as u32, vyska: r.vyska as u32, bitov: 32 }
    }

    /// **H445:** snímka rozhrania Domova pri úspornej ostrosti (predvolené, H49) – **jediné miesto pravidla**
    /// (`nastavenia_tv::rozhranie`, obrazovka štartu KLÍČA pred Domovom [`poradie_kreslenia`]): do 1080 riadkov
    /// plné rozlíšenie režimu, nad 1080 (4K) výška 1080 s rovnakým pomerom strán (zväčší obvod obrazu); vždy 32 bitov.
    pub fn rozhrania_domova(r: &Rezim) -> Kreslenie {
        let (w, h) = (r.sirka as u32, r.vyska as u32);
        if h > 1080 {
            Kreslenie { sirka: (w * 1080).div_ceil(h), vyska: 1080, bitov: 32 }
        } else {
            Kreslenie { sirka: w, vyska: h, bitov: 32 }
        }
    }

    pub fn format(&self) -> u32 {
        if self.bitov == 16 { RGB565 } else { XRGB8888 }
    }

    /// Koľko bajtov za sekundu prečíta obvod obrazu z pamäte pri danej obnove.
    pub fn citanie_mb_s(&self, obnova: f64) -> f64 {
        self.sirka as f64 * self.vyska as f64 * (self.bitov / 8) as f64 * obnova / 1e6
    }
}

/// H49 (7. 12. 2026): obdĺžniky hlavnej roviny – snímka `buffer` (šírka, výška) celá na celý režim `rezim`:
/// `SRC_X, SRC_Y, SRC_W, SRC_H` (pevná čiarka 16.16, ako ich chce KMS) a `CRTC_X, CRTC_Y, CRTC_W, CRTC_H` (body
/// režimu). Menšia snímka ako režim = zväčšenie obvodom obrazu (napr. rozhranie 1920 × 1080 na 3840 × 2160).
pub fn obdlznik_roviny(buffer: (u32, u32), rezim: (u32, u32)) -> ([u64; 4], [u64; 4]) {
    ([0, 0, (buffer.0 as u64) << 16, (buffer.1 as u64) << 16], [0, 0, rezim.0 as u64, rezim.1 as u64])
}

/// H49: dovolí ovládač jadra zväčšiť hlavnú rovinu zo `src` na `dst` (body)? Podľa kódu jadra Linux (verejný,
/// `drm_atomic_helper_check_plane_state` v kontrole roviny):
/// - **meson-drm** (Amlogic, `drivers/gpu/drm/meson/meson_plane.c`, `meson_plane_atomic_check`): najmenšia mierka
///   `FRAC_16_16(1, 5)`, najväčšia `DRM_PLANE_NO_SCALING` – rovina OSD1 sa smie **zväčšiť najviac 5×** v každom
///   smere, zmenšiť nie (zväčšuje zväčšovač OSD – `osd_sc_*` v `meson_plane_atomic_update`);
/// - **vc4-drm** (Raspberry Pi, `drivers/gpu/drm/vc4/vc4_plane.c`, `vc4_plane_atomic_check`): mierka `1` až
///   `INT_MAX` – zväčšenie aj zmenšenie (zväčšovač HVS na každej rovine).
///
/// `None` = ovládač neznámy (rozhodne skúška nanečisto – TEST_ONLY). Rovnaká veľkosť je vždy v poriadku.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn zvacsenie_roviny(ovladac: &str, src: (u32, u32), dst: (u32, u32)) -> Option<bool> {
    if src == dst {
        return Some(true);
    }
    if src.0 == 0 || src.1 == 0 {
        return Some(false);
    }
    match ovladac {
        "meson-drm" => {
            let os = |s: u32, d: u32| d >= s && d as u64 <= 5 * s as u64;
            Some(os(src.0, dst.0) && os(src.1, dst.1))
        }
        "vc4-drm" => Some(true),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// H66 (7. 12. 2026) – rýchle otvorenie obrazovky: bez novej zmeny režimu (modesetu), keď je režim CRTC už ten istý.
//
// Každý proces KLÍČA (Domov, prehrávač, stavová obrazovka) si obrazovku otvára sám a doteraz pri `nastav` vždy
// posielal MODE_ID, ACTIVE a CRTC_ID konektora s príznakom ALLOW_MODESET. Teraz `nastav` najprv prečíta stav jadra
// (`DRM_IOCTL_MODE_GETCRTC` – režim CRTC, vlastnosť ACTIVE, vlastnosť CRTC_ID konektora); keď CRTC beží v režime
// s rovnakým časovaním a výstup je na ňom, nastaví **len hlavnú rovinu** – skúška nanečisto aj naostro **bez
// ALLOW_MODESET**. Jadro vtedy zmenu režimu nikdy neurobí: `drm_atomic_check_only` (drivers/gpu/drm/drm_atomic.c)
// odmietne nastavenie, ktoré by ju potrebovalo („requires full modeset“, -EINVAL), keď ALLOW_MODESET chýba. Takéto
// odmietnutie (alebo hocijaká chyba) = pôvodná cesta so zmenou režimu – nič sa nezhorší.
//
// Porovnanie režimov ako `drm_mode_equal` (drivers/gpu/drm/drm_modes.c: časovanie, takt, príznaky, 3D) **bez pomeru
// strán**: Weston (hybrid S2) a konzola jadra nastavujú režim s pomerom strán z EDID, KLÍČ bez neho – pri MODE_ID
// v nastavení by jadro (`drm_atomic_helper_check_modeset`, `drm_mode_equal` vrátane `picture_aspect_ratio`) režim
// menilo aj pri rovnakom časovaní; bez MODE_ID ostáva režim jadra nedotknutý.
// ---------------------------------------------------------------------------------------------------------------

/// H66: prečo sa pri `nastav` menil režim (atómové nastavenie s ALLOW_MODESET – televízor sa môže znova
/// synchronizovať, čierna 1–3 s).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DovodModesetu {
    /// stav CRTC sa nedal prečítať (GETCRTC, vlastnosti ACTIVE / CRTC_ID)
    StavNeznamy,
    /// CRTC nemá režim (prvé nastavenie po štarte, CRTC vypnutý jadrom)
    BezRezimu,
    /// CRTC má režim, ale obraz je vypnutý (ACTIVE 0 – `StavObrazu::Vypnuty`)
    Vypnuty,
    /// výstup (konektor) nie je na tomto CRTC
    InyVystup,
    /// iné časovanie – napr. film 23,976 Hz → Domov 50 Hz, stavová obrazovka 24 Hz → Domov 50 Hz
    InyRezim,
    /// režim rovnaký, ale nastavenie bez zmeny režimu jadro neprijalo (skúška nanečisto alebo naostro) – pôvodná cesta
    SkuskaZlyhala,
}

impl DovodModesetu {
    /// Slovo pre riadky `kľúč=hodnota` (`FILM_OBRAZOVKA … dovod=`).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn slovo(self) -> &'static str {
        match self {
            DovodModesetu::StavNeznamy => "stav_neznamy",
            DovodModesetu::BezRezimu => "bez_rezimu",
            DovodModesetu::Vypnuty => "vypnuty",
            DovodModesetu::InyVystup => "iny_vystup",
            DovodModesetu::InyRezim => "iny_rezim",
            DovodModesetu::SkuskaZlyhala => "skuska_zlyhala",
        }
    }

    pub fn popis(self) -> &'static str {
        match self {
            DovodModesetu::StavNeznamy => "stav CRTC neznámy",
            DovodModesetu::BezRezimu => "CRTC bez režimu",
            DovodModesetu::Vypnuty => "obraz bol vypnutý",
            DovodModesetu::InyVystup => "výstup na inom CRTC",
            DovodModesetu::InyRezim => "iný režim",
            DovodModesetu::SkuskaZlyhala => "jadro bez zmeny režimu neprijalo",
        }
    }
}

/// H66: ako sa naposledy nastavil obraz (`Kms::nastav`) – do riadkov merania (`modeset áno|nie`, čas).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NastavenieObrazu {
    /// `None` = bez zmeny režimu (len rovina – televízor sa nesynchronizuje znova); `Some` = so zmenou režimu a prečo
    pub modeset: Option<DovodModesetu>,
    /// čítanie stavu CRTC a atómové nastavenia (nanečisto aj naostro – naostro čaká na obnovenie displeja), µs
    pub commit_us: u64,
}

impl NastavenieObrazu {
    /// „modeset nie · commit 21 ms“ / „modeset áno (iný režim) · commit 140 ms“.
    pub fn popis(&self) -> String {
        let ms = self.commit_us.div_ceil(1000);
        match self.modeset {
            None => format!("modeset nie · commit {ms} ms"),
            Some(d) => format!("modeset áno ({}) · commit {ms} ms", d.popis()),
        }
    }

    /// `modeset=nie commit_ms=21` / `modeset=ano dovod=iny_rezim commit_ms=140`.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn kluce(&self) -> String {
        let ms = self.commit_us.div_ceil(1000);
        match self.modeset {
            None => format!("modeset=nie commit_ms={ms}"),
            Some(d) => format!("modeset=ano dovod={} commit_ms={ms}", d.slovo()),
        }
    }
}

/// H66: stav CRTC a výstupu v jadre pred nastavením obrazu.
#[derive(Clone, Copy, PartialEq, Eq)]
struct AktivnyStav {
    /// režim CRTC (GETCRTC `mode_valid`, `mode`); `None` = CRTC bez režimu
    rezim: Option<ModeInfo>,
    /// vlastnosť ACTIVE CRTC
    aktivny: bool,
    /// vlastnosť CRTC_ID konektora (0 = výstup nikde)
    crtc_konektora: u32,
}

/// H66: rovnaké časovanie ako `drm_mode_equal` (drivers/gpu/drm/drm_modes.c – `drm_mode_match_timings`, `_clock`,
/// `_flags`, `_3d_flags`) bez pomeru strán; meno, typ a zaokrúhlená obnova (`vrefresh`) sa neporovnávajú (jadro ich
/// pri porovnaní tiež nepoužíva). Takt presne v kHz (jadro porovnáva pikosekundy – prísnejšie tu nevadí).
fn rovnake_casovanie(a: &ModeInfo, b: &ModeInfo) -> bool {
    let casovanie = |m: &ModeInfo| {
        (
            m.clock,
            [m.hdisplay, m.hsync_start, m.hsync_end, m.htotal, m.hskew],
            [m.vdisplay, m.vsync_start, m.vsync_end, m.vtotal, m.vscan],
            m.flags & !MODE_FLAG_PIC_AR_MASK,
        )
    };
    casovanie(a) == casovanie(b)
}

/// H66: dá sa obraz nastaviť bez zmeny režimu? `Ok` = CRTC beží v rovnakom režime a výstup je na ňom.
fn bez_zmeny_rezimu(s: &AktivnyStav, crtc: u32, ziadany: &ModeInfo) -> Result<(), DovodModesetu> {
    let Some(r) = s.rezim else { return Err(DovodModesetu::BezRezimu) };
    if !s.aktivny {
        return Err(DovodModesetu::Vypnuty);
    }
    if s.crtc_konektora != crtc {
        return Err(DovodModesetu::InyVystup);
    }
    if !rovnake_casovanie(&r, ziadany) {
        return Err(DovodModesetu::InyRezim);
    }
    Ok(())
}

/// **H378:** kreslenie do nového buffra pred ukázaním – (bajty, riadok v bajtoch, šírka, výška, formát).
pub type KresliPredUkazanim<'a> = dyn FnMut(&mut [u8], usize, u32, u32, u32) + 'a;

/// Atómové zmeny: objekt → (vlastnosť, hodnota).
type Zmeny = [(u32, Vec<(u32, u64)>)];
/// Atómové zmeny vo vlastnom zozname.
type ZoznamZmien = Vec<(u32, Vec<(u32, u64)>)>;

/// H66: postup atómového nastavenia obrazu. `rovnaky` = rozhodnutie zo stavu jadra ([`bez_zmeny_rezimu`]).
/// Bez zmeny režimu len `rovina` – nanečisto (TEST_ONLY) a naostro, obe **bez ALLOW_MODESET**; keď jadro niečo
/// odmietne, pôvodná cesta: `s_rezimom()` (MODE_ID, ACTIVE, CRTC_ID konektora, rovina – blob režimu sa vytvorí až
/// tu) nanečisto a naostro s ALLOW_MODESET. `jadro(zmeny, priznaky)` = DRM_IOCTL_MODE_ATOMIC (v skúškach falošné
/// rozhranie). Vráti dôvod zmeny režimu (`None` = bez nej).
fn postup_nastavenia(
    rovnaky: Result<(), DovodModesetu>,
    rovina: &Zmeny,
    s_rezimom: impl FnOnce() -> io::Result<ZoznamZmien>,
    jadro: impl Fn(&Zmeny, u32) -> io::Result<()>,
) -> io::Result<Option<DovodModesetu>> {
    let dovod = match rovnaky {
        Ok(()) if jadro(rovina, ATOMIC_TEST_ONLY).is_ok() && jadro(rovina, 0).is_ok() => return Ok(None),
        Ok(()) => DovodModesetu::SkuskaZlyhala,
        Err(d) => d,
    };
    let zmeny = s_rezimom()?;
    jadro(&zmeny, ATOMIC_TEST_ONLY | ATOMIC_ALLOW_MODESET)?;
    jadro(&zmeny, ATOMIC_ALLOW_MODESET)?;
    Ok(Some(dovod))
}

struct Buffer {
    rukovat: u32,
    snimka: u32,
    sirka: u32,
    vyska: u32,
    riadok: u32,
    format: u32,
    mapa: sys::Mapa,
}

/// Identifikátory vlastností, ktoré ovládač mení.
#[derive(Default, Clone, Copy)]
struct Ids {
    mode_id: u32,
    active: u32,
    kon_crtc: u32,
    fb_id: u32,
    crtc_id: u32,
    src: [u32; 4],
    dst: [u32; 4],
}

/// Obrazovka riadená priamo cez KMS.
pub struct Kms {
    karta: fs::File,
    /// H38: cesta ku karte (`/dev/dri/cardN`) – pre strážcu karty (`otvor_strazcu`).
    cesta: String,
    crtc: u32,
    konektor: u32,
    rovina: u32,
    ids: Ids,
    rezimy: Vec<ModeInfo>,
    /// Formáty, ktoré prijme hlavná rovina (OSD).
    pub formaty: Vec<u32>,
    /// Rovina pre video NV12 (VD1) – pre ORCHIDEU; KLÍČ ju len hlási.
    pub video: Option<u32>,
    rezim: Option<usize>,
    blob: u32,
    buffer: Option<Buffer>,
    cierny: Option<Buffer>,
    pub stav: StavObrazu,
    /// Čierny obraz bez roviny ovládač nedovolil – použije sa malý čierny buffer (5× zväčšený).
    cierny_cez_buffer: bool,
    /// A6: poradie CRTC v zozname karty (pre čakanie na obnovenie – `WAIT_VBLANK`).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pipe: u32,
    /// A6: vlastnosti roviny videa (NV12).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    ids_videa: Option<IdsRoviny>,
    /// A6: priehľadný buffer hlavnej roviny (ARGB8888 s alfou 0), keď ju ovládač pri videu nedovolí vypnúť.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    priehladny: Option<Buffer>,
    /// A6: prvá snímka videa už je na rovine (ďalšie menia len snímku).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    video_zapnute: bool,
    /// H74: rovina videa je dočasne vypnutá (posun pri meson-vdec – `docasne_vypni_video`); ďalšia snímka ju zapne
    /// celú (CRTC, zdroj, cieľ) bez zmeny hlavnej roviny (OSD na nej ostáva).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    video_docasne_vypnute: bool,
    /// A20: prekryvné roviny s ARGB8888 (okrem roviny videa) – kandidáti pre OSD nad videom.
    #[allow(dead_code)]
    osd_kandidati: Vec<u32>,
    /// A20: OSD nad videom (buffer, rovina).
    osd: Option<Osd>,
    /// H66: posledné nastavenie obrazu (`nastav`) – modeset áno/nie a čas, do riadkov merania
    posledne: Option<NastavenieObrazu>,
    /// **H122:** snímka videa poslaná na rovinu naposledy (`zobraz_snimku`)
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    video_fb: Option<u32>,
    /// **H122:** posledná snímka predošlej stanice ostáva na rovine videa ([`Kms::drz_snimku`]) – kedy a či ju už
    /// nahradila prvá snímka ďalšej (zruší sa po jej prepnutí)
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    drzana: Option<(SnimkaKms, Instant, bool)>,
    /// H122: držaná snímka sa uvoľnila po prepnutí na prvú snímku ďalšej stanice – ako dlho bola na obrazovke
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    drzana_hotovo: Option<Duration>,
    /// **H171:** lehota držanej snímky beží od tohto času (nová stanica dávala len sivé snímky –
    /// [`Kms::predlz_drzanie`]); `None` = od začiatku držania
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    drzana_lehota_od: Option<Instant>,
    /// **H131:** od kedy rovina videa ukazuje snímku predošlého prehrávača ([`RIADOK_PONECHAJ_OBRAZ`] –
    /// `nastav_pre_video` ju nechal), kým tento proces neukáže vlastnú ([`LEHOTA_DRZANIA`])
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    cudzia_od: Option<Instant>,
    /// **H135:** od kedy trvá pauza, kým je na obrazovke cudzia snímka – lehota držania počas pauzy stojí
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    cudzia_pauza_od: Option<Instant>,
    /// **H127:** čo sa stalo s hlavnou rovinou, keď sa rovina videa naposledy zapla celá (`zobraz_snimku`):
    /// `vypnuta`, `priehladna`, `pod_videom` (ostala, video je nad ňou), `ostava` (H74/H122 – bez zmeny), `-` = ešte nie
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    hlavna_pri_videu: &'static str,
    /// **H145:** buffer šetriča na menšej rovine (napr. 960 × 540 RGB565 – zväčší ho obvod obrazu na celý režim);
    /// buffer Domova (`buffer`) ostáva nedotknutý
    setric: Option<Buffer>,
    /// **H145:** hlavná rovina teraz ukazuje buffer šetriča (nie buffer Domova)
    setric_na_rovine: bool,
    /// **H309:** vlastnosť konektora `HDR_OUTPUT_METADATA` (meson-drm G12A/SM1 v jadre 6.18); `None` = jadro ju nemá
    hdr_id: Option<u32>,
    /// **H309:** blob metadát HDR, ktorý nastavil tento proces (film HDR10/HLG); 0 = žiadny
    hdr_blob: u32,
    /// **H309:** obsah `hdr_blob`
    hdr_data: Option<[u8; 32]>,
    /// **H309:** metadáta HDR pre najbližšiu zmenu režimu ([`Kms::priprav_hdr`]) – jeden modeset namiesto dvoch
    hdr_cakajuce: Option<[u8; 32]>,
    /// **H325:** tabuľka jasu OSD pre EOTF výstupu (`None` = SDR) – [`crate::hdr_vystup::tabulka_osd`]; počíta sa
    /// raz pri prvom OSD po zmene výstupu
    osd_tabulka: Option<(Option<u8>, Option<[u8; 256]>)>,
    /// **H378:** snímka hlavnej roviny ponechaná na obrazovke pri zatvorení karty ([`Kms::zatvor_s_obrazom`] –
    /// CLOSEFB): obraz štartu ostane, kým ďalší proces (Domov) neukáže svoj buffer; `Drop` ju už nesmie rušiť
    ponechana_hlavna: Option<u32>,
}

/// A6: vlastnosti roviny, ktoré sa menia pri zobrazení snímky.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
#[derive(Default, Clone, Copy)]
struct IdsRoviny {
    fb_id: u32,
    crtc_id: u32,
    src: [u32; 4],
    dst: [u32; 4],
}

fn meno(b: &[u8]) -> String {
    String::from_utf8_lossy(b.split(|&c| c == 0).next().unwrap_or(&[])).into_owned()
}

/// Hodnoty vlastností objektu KMS: (číslo vlastnosti, hodnota) – bez mien (OBJ_GETPROPERTIES dvakrát: počet, polia).
fn hodnoty_fd(fd: i32, obj: u32, typ: u32) -> io::Result<Vec<(u32, u64)>> {
    let mut v = VlastnostiObjektu { obj_id: obj, obj_type: typ, ..VlastnostiObjektu::default() };
    sys::ioctl_struct(fd, OBJ_GETPROPERTIES, &mut v)?;
    let mut ids = vec![0u32; v.count_props as usize];
    let mut hodnoty = vec![0u64; v.count_props as usize];
    let mut v2 = VlastnostiObjektu {
        props_ptr: sys::adresa(&mut ids),
        prop_values_ptr: sys::adresa(&mut hodnoty),
        count_props: ids.len() as u32,
        obj_id: obj,
        obj_type: typ,
        pad: 0,
    };
    sys::ioctl_struct(fd, OBJ_GETPROPERTIES, &mut v2)?;
    let n = (v2.count_props as usize).min(ids.len());
    Ok(ids.into_iter().zip(hodnoty).take(n).collect())
}

/// Vlastnosti objektu KMS: meno → (číslo vlastnosti, hodnota).
fn vlastnosti_fd(fd: i32, obj: u32, typ: u32) -> io::Result<HashMap<String, (u32, u64)>> {
    let mut mapa = HashMap::new();
    for (id, hodnota) in hodnoty_fd(fd, obj, typ)? {
        let mut p = Vlastnost { prop_id: id, ..Vlastnost::default() };
        if sys::ioctl_struct(fd, GETPROPERTY, &mut p).is_ok() {
            mapa.insert(meno(&p.name), (id, hodnota));
        }
    }
    Ok(mapa)
}

impl Kms {
    /// Otvorí prvú grafickú kartu s pripojeným výstupom (card0 – card3: grafický procesor môže mať vlastnú
    /// kartu bez výstupov). Chyba = KLÍČ ostane pri `/dev/fb0`.
    pub fn otvor() -> io::Result<Kms> {
        let mut chyba = io::Error::other("žiadna grafická karta");
        for i in 0..4 {
            let cesta = format!("/dev/dri/card{i}");
            match fs::OpenOptions::new().read(true).write(true).open(&cesta) {
                Ok(karta) => match Kms::otvor_kartu(karta) {
                    Ok(mut k) => {
                        k.cesta = cesta;
                        return Ok(k);
                    }
                    Err(e) => chyba = e,
                },
                Err(e) if i == 0 => chyba = e,
                Err(_) => break,
            }
        }
        Err(chyba)
    }

    fn otvor_kartu(karta: fs::File) -> io::Result<Kms> {
        let fd = karta.as_raw_fd();
        let mut c = Schopnost { schopnost: CAP_DUMB_BUFFER, hodnota: 0 };
        sys::ioctl_struct(fd, GET_CAP, &mut c)?;
        if c.hodnota == 0 {
            return Err(io::Error::other("ovládač nemá jednoduché buffery"));
        }
        for s in [CLIENT_CAP_UNIVERSAL_PLANES, CLIENT_CAP_ATOMIC] {
            sys::ioctl_struct(fd, SET_CLIENT_CAP, &mut Schopnost { schopnost: s, hodnota: 1 })?;
        }
        // zdroje (dvakrát: počty, potom polia)
        let mut z = Zdroje::default();
        sys::ioctl_struct(fd, GETRESOURCES, &mut z)?;
        let mut crtcs = vec![0u32; z.count_crtcs as usize];
        let mut konektory = vec![0u32; z.count_connectors as usize];
        let mut z2 = Zdroje {
            crtc_id_ptr: sys::adresa(&mut crtcs),
            connector_id_ptr: sys::adresa(&mut konektory),
            count_crtcs: crtcs.len() as u32,
            count_connectors: konektory.len() as u32,
            ..Zdroje::default()
        };
        sys::ioctl_struct(fd, GETRESOURCES, &mut z2)?;
        konektory.truncate((z2.count_connectors as usize).min(konektory.len()));
        // hdmi_force_hotplug: firmvér hlási HDMI-A-1 ako pripojený aj bez monitora (RPi 400 č. 5 kreslil na prázdny
        // výstup 1024×768, monitor bol na HDMI-A-2 – 28. 11. 2026) – prednosť má výstup s popisom monitora (EDID)
        // H66: GETCONNECTOR s `count_modes` 0 = jadro znova zisťuje monitor a číta EDID cez DDC (drm_mode_getconnector
        // → `fill_modes`, drivers/gpu/drm/drm_connector.c) – výsledok z triedenia sa použije aj nižšie (doteraz sa
        // vybraný výstup zisťoval dvakrát)
        let mut zistene: HashMap<u32, Konektor> = HashMap::new();
        konektory.sort_by_cached_key(|&k| {
            // GETCONNECTOR najprv zistí monitor (jadro pri tom prečíta EDID), potom sa číta vlastnosť EDID
            let mut kon = Konektor { connector_id: k, ..Konektor::default() };
            let ok = sys::ioctl_struct(fd, GETCONNECTOR, &mut kon).is_ok();
            if ok {
                zistene.insert(k, kon);
            }
            let edid = ok
                && vlastnosti_fd(fd, k, OBJ_CONNECTOR).is_ok_and(|m| m.get("EDID").is_some_and(|v| v.1 != 0));
            !edid
        });
        for &k in &konektory {
            // jediný výstup sa netriedi (kľúč sa nepočíta) – zistí sa tu
            let kon = match zistene.get(&k) {
                Some(&kon) => kon,
                None => {
                    let mut kon = Konektor { connector_id: k, ..Konektor::default() };
                    sys::ioctl_struct(fd, GETCONNECTOR, &mut kon)?;
                    kon
                }
            };
            if kon.connection != 1 || kon.count_modes == 0 {
                continue;
            }
            let mut rezimy = vec![ModeInfo::default(); kon.count_modes as usize];
            let mut kodery = vec![0u32; kon.count_encoders as usize];
            let mut kon2 = Konektor {
                connector_id: k,
                modes_ptr: sys::adresa(&mut rezimy),
                count_modes: rezimy.len() as u32,
                encoders_ptr: sys::adresa(&mut kodery),
                count_encoders: kodery.len() as u32,
                ..Konektor::default()
            };
            sys::ioctl_struct(fd, GETCONNECTOR, &mut kon2)?;
            rezimy.truncate(kon2.count_modes.min(rezimy.len() as u32) as usize);
            // CRTC: ktorý kóder ho môže použiť
            let mut maska = 0u32;
            for &e in kodery.iter().take(kon2.count_encoders as usize) {
                let mut kod = Koder { encoder_id: e, ..Koder::default() };
                if sys::ioctl_struct(fd, GETENCODER, &mut kod).is_ok() {
                    maska |= kod.possible_crtcs;
                }
            }
            let Some(ci) = (0..crtcs.len()).find(|i| maska & (1 << i) != 0) else { continue };
            let crtc = crtcs[ci];
            let mut kms = Kms {
                karta,
                cesta: String::new(),
                crtc,
                konektor: k,
                rovina: 0,
                ids: Ids::default(),
                rezimy,
                formaty: Vec::new(),
                video: None,
                rezim: None,
                blob: 0,
                buffer: None,
                cierny: None,
                stav: StavObrazu::Zapnuty,
                cierny_cez_buffer: false,
                pipe: ci as u32,
                ids_videa: None,
                priehladny: None,
                video_zapnute: false,
                video_docasne_vypnute: false,
                osd_kandidati: Vec::new(),
                osd: None,
                posledne: None,
                video_fb: None,
                drzana: None,
                drzana_hotovo: None,
                drzana_lehota_od: None,
                cudzia_od: None,
                cudzia_pauza_od: None,
                hlavna_pri_videu: "-",
                setric: None,
                setric_na_rovine: false,
                hdr_id: None,
                hdr_blob: 0,
                hdr_data: None,
                hdr_cakajuce: None,
                osd_tabulka: None,
                ponechana_hlavna: None,
            };
            kms.najdi_roviny(1 << ci)?;
            kms.najdi_vlastnosti()?;
            return Ok(kms);
        }
        Err(io::Error::other("žiadny pripojený výstup"))
    }

    fn fd(&self) -> i32 {
        self.karta.as_raw_fd()
    }

    /// Vlastnosti objektu: meno → (id, hodnota).
    fn vlastnosti(&self, obj: u32, typ: u32) -> io::Result<HashMap<String, (u32, u64)>> {
        vlastnosti_fd(self.fd(), obj, typ)
    }

    fn najdi_roviny(&mut self, maska_crtc: u32) -> io::Result<()> {
        let fd = self.fd();
        let mut r = ZdrojeRovin::default();
        sys::ioctl_struct(fd, GETPLANERESOURCES, &mut r)?;
        let mut roviny = vec![0u32; r.count_planes as usize];
        let mut r2 =
            ZdrojeRovin { plane_id_ptr: sys::adresa(&mut roviny), count_planes: roviny.len() as u32, pad: 0 };
        sys::ioctl_struct(fd, GETPLANERESOURCES, &mut r2)?;
        for &p in roviny.iter().take(r2.count_planes as usize) {
            let mut g = Rovina { plane_id: p, ..Rovina::default() };
            sys::ioctl_struct(fd, GETPLANE, &mut g)?;
            if g.possible_crtcs & maska_crtc == 0 {
                continue;
            }
            let mut formaty = vec![0u32; g.count_format_types as usize];
            let mut g2 = Rovina {
                plane_id: p,
                format_type_ptr: sys::adresa(&mut formaty),
                count_format_types: formaty.len() as u32,
                ..Rovina::default()
            };
            sys::ioctl_struct(fd, GETPLANE, &mut g2)?;
            let typ = self.vlastnosti(p, OBJ_PLANE)?.get("type").map(|v| v.1);
            if typ == Some(PLANE_TYPE_PRIMARY) && self.rovina == 0 {
                self.rovina = p;
                self.formaty = formaty;
            } else if formaty.contains(&NV12) && self.video.is_none() {
                self.video = Some(p);
            } else if formaty.contains(&ARGB8888) && typ == Some(PLANE_TYPE_OVERLAY) {
                // A20: prekryvná rovina pre OSD (kurzorová rovina nie – býva len 64 × 64)
                self.osd_kandidati.push(p);
            }
        }
        if self.rovina == 0 {
            return Err(io::Error::other("bez hlavnej roviny"));
        }
        Ok(())
    }

    fn najdi_vlastnosti(&mut self) -> io::Result<()> {
        let c = self.vlastnosti(self.crtc, OBJ_CRTC)?;
        let k = self.vlastnosti(self.konektor, OBJ_CONNECTOR)?;
        let r = self.vlastnosti(self.rovina, OBJ_PLANE)?;
        let id = |m: &HashMap<String, (u32, u64)>, n: &str| {
            m.get(n).map(|v| v.0).ok_or_else(|| io::Error::other(format!("chýba vlastnosť {n}")))
        };
        self.ids = Ids {
            mode_id: id(&c, "MODE_ID")?,
            active: id(&c, "ACTIVE")?,
            kon_crtc: id(&k, "CRTC_ID")?,
            fb_id: id(&r, "FB_ID")?,
            crtc_id: id(&r, "CRTC_ID")?,
            src: [id(&r, "SRC_X")?, id(&r, "SRC_Y")?, id(&r, "SRC_W")?, id(&r, "SRC_H")?],
            dst: [id(&r, "CRTC_X")?, id(&r, "CRTC_Y")?, id(&r, "CRTC_W")?, id(&r, "CRTC_H")?],
        };
        // H309: metadáta HDR konektora – voliteľné (bez nich obraz HDR ako SDR)
        self.hdr_id = k.get("HDR_OUTPUT_METADATA").map(|v| v.0);
        // A6: rovina videa – keď jej chýba niektorá vlastnosť, video ide bez nej (nie chyba obrazovky)
        if let Some(v) = self.video {
            let m = self.vlastnosti(v, OBJ_PLANE)?;
            let vsetky = || -> io::Result<IdsRoviny> {
                Ok(IdsRoviny {
                    fb_id: id(&m, "FB_ID")?,
                    crtc_id: id(&m, "CRTC_ID")?,
                    src: [id(&m, "SRC_X")?, id(&m, "SRC_Y")?, id(&m, "SRC_W")?, id(&m, "SRC_H")?],
                    dst: [id(&m, "CRTC_X")?, id(&m, "CRTC_Y")?, id(&m, "CRTC_W")?, id(&m, "CRTC_H")?],
                })
            };
            self.ids_videa = vsetky().ok();
        }
        Ok(())
    }

    /// Režimy, ktoré ponúka televízor.
    pub fn rezimy(&self) -> Vec<Rezim> {
        self.rezimy.iter().map(Rezim::z).collect()
    }

    fn novy_buffer(&self, k: Kreslenie) -> io::Result<Buffer> {
        self.novy_buffer_f(k, k.format())
    }

    fn novy_buffer_f(&self, k: Kreslenie, format: u32) -> io::Result<Buffer> {
        let fd = self.fd();
        let mut d = HlupyBuffer { height: k.vyska, width: k.sirka, bpp: k.bitov, ..HlupyBuffer::default() };
        sys::ioctl_struct(fd, CREATE_DUMB, &mut d)?;
        let zrus = |e: io::Error| {
            let _ = sys::ioctl_struct(fd, DESTROY_DUMB, &mut Rukovat { handle: d.handle });
            e
        };
        let mut f = Snimka2 {
            width: k.sirka,
            height: k.vyska,
            pixel_format: format,
            handles: [d.handle, 0, 0, 0],
            pitches: [d.pitch, 0, 0, 0],
            ..Snimka2::default()
        };
        sys::ioctl_struct(fd, ADDFB2, &mut f).map_err(zrus)?;
        let mut m = MapovanieBuffra { handle: d.handle, ..MapovanieBuffra::default() };
        let mapa = sys::ioctl_struct(fd, MAP_DUMB, &mut m)
            .and_then(|_| sys::Mapa::otvor(fd, d.size as usize, m.offset))
            .map_err(|e| {
                let _ = sys::ioctl_struct(fd, RMFB, &mut Rukovat { handle: f.fb_id });
                zrus(e)
            })?;
        let mut b = Buffer {
            rukovat: d.handle,
            snimka: f.fb_id,
            sirka: k.sirka,
            vyska: k.vyska,
            riadok: d.pitch,
            format,
            mapa,
        };
        b.mapa.bajty().fill(0);
        Ok(b)
    }

    fn zrus_buffer(&self, b: Buffer) {
        let fd = self.fd();
        let (snimka, rukovat) = (b.snimka, b.rukovat);
        drop(b.mapa);
        let _ = sys::ioctl_struct(fd, RMFB, &mut Rukovat { handle: snimka });
        let _ = sys::ioctl_struct(fd, DESTROY_DUMB, &mut Rukovat { handle: rukovat });
    }

    fn novy_blob(&self, m: &ModeInfo) -> io::Result<u32> {
        let mut kopia = [*m];
        let mut b =
            NovyBlob { data: sys::adresa(&mut kopia), length: size_of::<ModeInfo>() as u32, blob_id: 0 };
        sys::ioctl_struct(self.fd(), CREATEPROPBLOB, &mut b)?;
        Ok(b.blob_id)
    }

    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    /// **H309:** má jadro vlastnosť `HDR_OUTPUT_METADATA` (DRM InfoFrame HDR10 / HLG)?
    pub fn hdr_mozne(&self) -> bool {
        self.hdr_id.is_some()
    }

    /// **H309:** metadáta HDR konektora: `Some(blob)` = HDR10 / HLG (`hdr_vystup::blob_metadat`), `None` = SDR.
    /// Nastaví sa len pri zmene oproti jadru – jedno atómové nastavenie s ALLOW_MODESET (meson-drm pri zmene metadát
    /// vynúti modeset: `meson_encoder_hdmi_atomic_check`; dw-hdmi pošle DRM InfoFrame pri zapnutí výstupu – TV sa
    /// synchronizuje znova). `Ok(false)` = bez zmeny alebo jadro vlastnosť nemá.
    pub fn nastav_hdr(&mut self, metadata: Option<&[u8; 32]>) -> io::Result<bool> {
        self.hdr_cakajuce = None;
        let Some(id) = self.hdr_id else { return Ok(false) };
        let teraz = hodnoty_fd(self.fd(), self.konektor, OBJ_CONNECTOR)?
            .into_iter()
            .find(|&(v, _)| v == id)
            .map_or(0, |(_, h)| h);
        if metadata.is_none() && teraz == 0 {
            return Ok(false);
        }
        // už nastavené pri zmene režimu (priprav_hdr) – druhý modeset netreba
        if metadata.is_some()
            && self.hdr_blob != 0
            && teraz == self.hdr_blob as u64
            && self.hdr_data.as_ref() == metadata
        {
            return Ok(false);
        }
        let blob = match metadata {
            Some(m) => {
                let mut kopia = *m;
                let mut b = NovyBlob { data: sys::adresa(&mut kopia), length: 32, blob_id: 0 };
                sys::ioctl_struct(self.fd(), CREATEPROPBLOB, &mut b)?;
                b.blob_id
            }
            None => 0,
        };
        if let Err(e) = self.uplatni(&[(self.konektor, vec![(id, blob as u64)])], true) {
            if blob != 0 {
                let _ = sys::ioctl_struct(self.fd(), DESTROYPROPBLOB, &mut Rukovat { handle: blob });
            }
            return Err(e);
        }
        if self.hdr_blob != 0 {
            let _ = sys::ioctl_struct(self.fd(), DESTROYPROPBLOB, &mut Rukovat { handle: self.hdr_blob });
        }
        self.hdr_blob = blob;
        self.hdr_data = metadata.copied();
        Ok(true)
    }

    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    /// **H309:** metadáta HDR pre najbližšiu zmenu režimu (film) – pošlú sa v tom istom atómovom nastavení ako nový
    /// režim; keď sa režim nemení, nastaví ich až [`Kms::nastav_hdr`] (vlastný modeset).
    pub fn priprav_hdr(&mut self, metadata: Option<[u8; 32]>) {
        self.hdr_cakajuce = metadata.filter(|_| self.hdr_id.is_some());
    }

    /// **H325:** tabuľka jasu OSD a titulkov, keď výstup beží v HDR (PQ alebo HLG) – biela rozhrania 203 cd/m²
    /// (ITU-R BT.2408) namiesto najvyššieho jasu televízora. `None` = výstup SDR alebo prepínač `hdr_osd=nie`.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    fn tabulka_osd(&mut self) -> Option<[u8; 256]> {
        let eotf = if self.hdr_blob != 0 { self.hdr_data.map(|d| d[4]) } else { None };
        if self.osd_tabulka.as_ref().map(|x| x.0) != Some(eotf) {
            let t = eotf.filter(|_| jas_osd_povoleny()).and_then(crate::hdr_vystup::tabulka_osd);
            self.osd_tabulka = Some((eotf, t));
        }
        self.osd_tabulka.as_ref().and_then(|x| x.1)
    }

    /// H66: stav CRTC a výstupu v jadre – režim (GETCRTC), ACTIVE a CRTC_ID konektora (vlastnosti podľa čísel z
    /// `najdi_vlastnosti`).
    fn aktivny_stav(&self) -> io::Result<AktivnyStav> {
        let mut c = StavCrtc { crtc_id: self.crtc, ..StavCrtc::default() };
        sys::ioctl_struct(self.fd(), GETCRTC, &mut c)?;
        let hodnota = |obj: u32, typ: u32, vlastnost: u32| -> io::Result<u64> {
            hodnoty_fd(self.fd(), obj, typ)?
                .into_iter()
                .find(|&(id, _)| id == vlastnost)
                .map(|(_, h)| h)
                .ok_or_else(|| io::Error::other("chýba vlastnosť"))
        };
        Ok(AktivnyStav {
            rezim: (c.mode_valid != 0).then_some(c.mode),
            aktivny: hodnota(self.crtc, OBJ_CRTC, self.ids.active)? != 0,
            crtc_konektora: hodnota(self.konektor, OBJ_CONNECTOR, self.ids.kon_crtc)? as u32,
        })
    }

    /// **H168:** index režimu ([`Kms::rezimy`]), ktorý nastavil predošlý proces prehrávača a nechal na rovine videa
    /// svoju poslednú snímku (H122 – nový prehrávač po zmene zvuku filmu S3); `None` = rovina videa bez cudzej
    /// snímky (napr. po Domove), CRTC bez režimu, vypnutý alebo režim mimo zoznamu konektora.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn rezim_predosleho_prehravaca(&self) -> Option<usize> {
        if !self.cudzia_snimka_videa() {
            return None;
        }
        let s = self.aktivny_stav().ok().filter(|s| s.aktivny)?;
        let m = s.rezim?;
        self.rezimy.iter().position(|r| rovnake_casovanie(r, &m))
    }

    /// **H253:** index režimu ([`Kms::rezimy`]), v ktorom CRTC práve beží (nastavil ho iný proces – Domov, zoznam
    /// staníc); `None` = CRTC vypnutý, bez režimu alebo režim mimo zoznamu konektora.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn rezim_crtc(&self) -> Option<usize> {
        let s = self.aktivny_stav().ok().filter(|s| s.aktivny)?;
        let m = s.rezim?;
        self.rezimy.iter().position(|r| rovnake_casovanie(r, &m))
    }

    /// H66: posledné nastavenie obrazu (`nastav`) – modeset áno/nie, dôvod a čas; `None` = ešte nebolo.
    pub fn posledne_nastavenie(&self) -> Option<NastavenieObrazu> {
        self.posledne
    }

    /// Jedno atómové nastavenie: najprv nanečisto, potom naozaj.
    fn uplatni(&self, zmeny: &[(u32, Vec<(u32, u64)>)], modeset: bool) -> io::Result<()> {
        let mut objekty: Vec<u32> = zmeny.iter().map(|z| z.0).collect();
        let mut pocty: Vec<u32> = zmeny.iter().map(|z| z.1.len() as u32).collect();
        let mut ids: Vec<u32> = zmeny.iter().flat_map(|z| z.1.iter().map(|v| v.0)).collect();
        let mut hodnoty: Vec<u64> = zmeny.iter().flat_map(|z| z.1.iter().map(|v| v.1)).collect();
        for test in [true, false] {
            let mut a = Atomicky {
                flags: if test { ATOMIC_TEST_ONLY } else { 0 }
                    | if modeset { ATOMIC_ALLOW_MODESET } else { 0 },
                count_objs: objekty.len() as u32,
                objs_ptr: sys::adresa(&mut objekty),
                count_props_ptr: sys::adresa(&mut pocty),
                props_ptr: sys::adresa(&mut ids),
                prop_values_ptr: sys::adresa(&mut hodnoty),
                reserved: 0,
                user_data: 0,
            };
            sys::ioctl_struct(self.fd(), ATOMIC, &mut a)?;
        }
        Ok(())
    }

    fn rovina_s(&self, b: &Buffer, r: &ModeInfo) -> Vec<(u32, u64)> {
        self.rovina_z((b.snimka, b.sirka, b.vyska), r)
    }

    /// Hlavná rovina so snímkou (id, šírka, výška) roztiahnutou na celý režim.
    fn rovina_z(&self, (snimka, sirka, vyska): (u32, u32, u32), r: &ModeInfo) -> Vec<(u32, u64)> {
        let i = &self.ids;
        let (src, dst) = obdlznik_roviny((sirka, vyska), (r.hdisplay as u32, r.vdisplay as u32));
        let mut v = vec![(i.fb_id, snimka as u64), (i.crtc_id, self.crtc as u64)];
        v.extend(i.src.iter().copied().zip(src));
        v.extend(i.dst.iter().copied().zip(dst));
        v
    }

    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    /// H49: meno ovládača karty (`/sys/class/drm/cardN/device/driver` – `meson-drm`, `vc4-drm`); `None` = neznáme.
    pub fn ovladac(&self) -> Option<String> {
        let karta = self.cesta.rsplit('/').next().filter(|k| k.starts_with("card"))?;
        let c = fs::read_link(format!("/sys/class/drm/{karta}/device/driver")).ok()?;
        c.file_name().map(|m| m.to_string_lossy().into_owned())
    }

    /// Nastaví režim a kreslenie (nový buffer; starý sa zruší až po úspešnej zmene). Obraz sa zapne.
    ///
    /// H66: keď CRTC už beží v rovnakom režime a výstup je na ňom (iný proces KLÍČA ho tak nechal – H38 – alebo
    /// ten istý proces), nastaví sa len hlavná rovina bez ALLOW_MODESET – televízor sa nesynchronizuje znova; inak
    /// (aj keď jadro rovinu bez zmeny režimu odmietne) pôvodná cesta. Výsledok: [`Kms::posledne_nastavenie`].
    pub fn nastav(&mut self, rezim: usize, k: Kreslenie) -> io::Result<()> {
        self.nastav_s(rezim, k, &mut |_, _, _, _, _| {})
    }

    /// **H378:** [`Kms::nastav`] s obrázkom nakresleným do nového buffra **pred** tým, ako ho dostane rovina –
    /// `kresli(bajty, riadok v bajtoch, šírka, výška, formát)`. Na obrazovke je až do commitu doterajší obraz (iný
    /// proces – obrazovka štartu jadra alebo KLÍČA) a hneď po ňom celý nový obrázok: žiadny čierny medzisnímok
    /// (predtým nový buffer = nuly na rovine a kreslenie po riadkoch až potom). Pri opakovaní (HDR) sa kreslí znova.
    pub fn nastav_s(
        &mut self,
        rezim: usize,
        k: Kreslenie,
        kresli: &mut KresliPredUkazanim,
    ) -> io::Result<()> {
        let m = *self.rezimy.get(rezim).ok_or_else(|| io::Error::other("neznámy režim"))?;
        // H309: HDR, ktoré nechal iný proces (prehrávač filmu HDR10 skončil) – Domov a ďalší film bez HDR ho zrušia
        if self.hdr_blob == 0 && self.hdr_cakajuce.is_none() {
            let _ = self.nastav_hdr(None);
        }
        if !self.formaty.contains(&k.format()) {
            return Err(io::Error::other("rovina nemá tento formát"));
        }
        let mut b = self.novy_buffer(k)?;
        // H378: najprv celý obrázok do buffra, až potom na rovinu
        let (riadok, sirka, vyska, format) = (b.riadok as usize, b.sirka, b.vyska, b.format);
        kresli(b.mapa.bajty(), riadok, sirka, vyska, format);
        let zaciatok = Instant::now();
        let rovnaky = match self.aktivny_stav() {
            Ok(s) => bez_zmeny_rezimu(&s, self.crtc, &m),
            Err(_) => Err(DovodModesetu::StavNeznamy),
        };
        let mut rovina = vec![(self.rovina, self.rovina_s(&b, &m))];
        // H122: snímku videa nechal predošlý prehrávač (PONECHAJ_OBRAZ) a tento proces video neukazuje (Domov,
        // iný režim) – preč, inak by ju obvod obrazu čítal ďalej (pod hlavnou rovinou)
        if !self.video_zapnute
            && self.drzana.is_none()
            && self.cudzia_snimka_videa()
            && let Some(v) = self.video
        {
            rovina.extend(self.vypnutie_roviny(v));
        }
        // blob režimu len pre cestu so zmenou režimu (bez nej sa MODE_ID neposiela – režim jadra ostáva)
        let novy_blob = std::cell::Cell::new(0u32);
        // H309: metadáta HDR pripravené pre film – v tom istom nastavení so zmenou režimu (jeden modeset)
        let hdr_blob = std::cell::Cell::new(0u32);
        let i = self.ids;
        let vysledok = postup_nastavenia(
            rovnaky,
            &rovina,
            || {
                let blob = self.novy_blob(&m)?;
                novy_blob.set(blob);
                let mut konektor = vec![(i.kon_crtc, self.crtc as u64)];
                if let (Some(id), Some(d)) = (self.hdr_id, self.hdr_cakajuce)
                    && hdr_blob.get() == 0
                {
                    let mut kopia = d;
                    let mut b = NovyBlob { data: sys::adresa(&mut kopia), length: 32, blob_id: 0 };
                    if sys::ioctl_struct(self.fd(), CREATEPROPBLOB, &mut b).is_ok() {
                        hdr_blob.set(b.blob_id);
                        konektor.push((id, b.blob_id as u64));
                    }
                }
                let mut z = vec![
                    (self.crtc, vec![(i.mode_id, blob as u64), (i.active, 1)]),
                    (self.konektor, konektor),
                ];
                z.extend(rovina.iter().cloned());
                Ok(z)
            },
            |zmeny, priznaky| self.atomicky(zmeny, priznaky),
        );
        let commit_us = zaciatok.elapsed().as_micros().min(u64::MAX as u128) as u64;
        let blob = novy_blob.get();
        let modeset = match vysledok {
            Ok(d) => d,
            Err(e) => {
                self.zrus_buffer(b);
                for x in [blob, hdr_blob.get()] {
                    if x != 0 {
                        let _ = sys::ioctl_struct(self.fd(), DESTROYPROPBLOB, &mut Rukovat { handle: x });
                    }
                }
                // H309: jadro odmietlo režim s metadátami HDR – ešte raz bez nich (film ide ako SDR, nie chyba)
                if hdr_blob.get() != 0 {
                    self.hdr_cakajuce = None;
                    return self.nastav_s(rezim, k, kresli);
                }
                return Err(e);
            }
        };
        if hdr_blob.get() != 0 && modeset.is_some() {
            if self.hdr_blob != 0 {
                let _ = sys::ioctl_struct(self.fd(), DESTROYPROPBLOB, &mut Rukovat { handle: self.hdr_blob });
            }
            self.hdr_blob = hdr_blob.get();
            self.hdr_data = self.hdr_cakajuce;
        } else if hdr_blob.get() != 0 {
            let _ = sys::ioctl_struct(self.fd(), DESTROYPROPBLOB, &mut Rukovat { handle: hdr_blob.get() });
        }
        self.hdr_cakajuce = None;
        if let Some(stary) = self.buffer.replace(b) {
            self.zrus_buffer(stary);
        }
        if let Some(c) = self.cierny.take() {
            self.zrus_buffer(c);
        }
        // H145: rovina ukazuje nový buffer – buffer šetriča už nie je na obrazovke
        self.setric_na_rovine = false;
        if let Some(s) = self.setric.take() {
            self.zrus_buffer(s);
        }
        // bez zmeny režimu ostáva doterajší blob (ak je z tohto procesu, CRTC ho stále používa)
        if blob != 0 {
            if self.blob != 0 {
                let _ = sys::ioctl_struct(self.fd(), DESTROYPROPBLOB, &mut Rukovat { handle: self.blob });
            }
            self.blob = blob;
        }
        self.rezim = Some(rezim);
        self.stav = StavObrazu::Zapnuty;
        self.posledne = Some(NastavenieObrazu { modeset, commit_us });
        Ok(())
    }

    /// Zapne, začierni alebo vypne obraz (obsah buffra ostáva – po zapnutí je obraz hneď späť).
    ///
    /// **H145:** vždy s buffrom Domova – keď rovina ukazovala šetrič (menšia rovina), po zmene ho už neukazuje
    /// (`Zapnuty` pri zapnutom obraze so šetričom = späť na buffer Domova).
    pub fn stav_obrazu(&mut self, stav: StavObrazu) -> io::Result<()> {
        if stav == self.stav && !(stav == StavObrazu::Zapnuty && self.setric_na_rovine) {
            return Ok(());
        }
        let (Some(ri), Some(b)) = (self.rezim, self.buffer.as_ref()) else {
            return Err(io::Error::other("obraz nie je nastavený"));
        };
        let m = self.rezimy[ri];
        let i = self.ids;
        let hlavny = (b.snimka, b.sirka, b.vyska);
        let s_buffrom = |kms: &Kms, snimka: (u32, u32, u32), aktivny: u64| {
            vec![(kms.crtc, vec![(i.active, aktivny)]), (kms.rovina, kms.rovina_z(snimka, &m))]
        };
        let vysledok = match stav {
            StavObrazu::Zapnuty => self.uplatni(&s_buffrom(self, hlavny, 1), true),
            StavObrazu::Vypnuty => self.uplatni(&s_buffrom(self, hlavny, 0), true),
            StavObrazu::Cierny => {
                let bez_roviny =
                    vec![(self.crtc, vec![(i.active, 1)]), (self.rovina, vec![(i.fb_id, 0), (i.crtc_id, 0)])];
                if !self.cierny_cez_buffer && self.uplatni(&bez_roviny, true).is_ok() {
                    Ok(())
                } else {
                    // ovládač chce rovinu stále – malý čierny buffer zväčšený 5× (číta sa 25× menej)
                    self.cierny_cez_buffer = true;
                    if self.cierny.is_none() {
                        let k = Kreslenie {
                            sirka: (m.hdisplay as u32).div_ceil(5),
                            vyska: (m.vdisplay as u32).div_ceil(5),
                            bitov: 16,
                        };
                        self.cierny = Some(self.novy_buffer(k)?);
                    }
                    let c = self.cierny.as_ref().map(|c| (c.snimka, c.sirka, c.vyska)).unwrap_or(hlavny);
                    self.uplatni(&s_buffrom(self, c, 1), true)
                }
            }
        };
        vysledok?;
        self.stav = stav;
        self.setric_na_rovine = false;
        Ok(())
    }

    /// Pamäť buffra na kreslenie: (bajty, riadok v bajtoch, šírka, výška, formát).
    pub fn pamat(&mut self) -> Option<(&mut [u8], usize, u32, u32, u32)> {
        let b = self.buffer.as_mut()?;
        let (riadok, w, h, f) = (b.riadok as usize, b.sirka, b.vyska, b.format);
        Some((b.mapa.bajty(), riadok, w, h, f))
    }

    pub fn cierny_cez_buffer(&self) -> bool {
        self.cierny_cez_buffer
    }

    /// **H378:** snímka na hlavnej rovine (GETPLANE); `None` = rovina vypnutá.
    #[cfg(test)]
    fn snimka_hlavnej_roviny(&self) -> Option<u32> {
        let mut g = Rovina { plane_id: self.rovina, ..Rovina::default() };
        sys::ioctl_struct(self.fd(), GETPLANE, &mut g).ok()?;
        (g.fb_id != 0).then_some(g.fb_id)
    }

    /// **H378:** režim, v ktorom CRTC práve beží (nastavil ho iný proces alebo konzola jadra fbdev) – aj keď nie je
    /// v zozname konektora; `None` = CRTC bez režimu, vypnutý alebo stav sa nedá prečítať.
    pub fn rezim_jadra(&self) -> Option<Rezim> {
        let s = self.aktivny_stav().ok().filter(|s| s.aktivny)?;
        s.rezim.as_ref().map(Rezim::z)
    }

    /// **H378:** zatvorí kartu a obraz hlavnej roviny **nechá na obrazovke** (CLOSEFB – ako H122 pri snímke videa):
    /// rovina ho zobrazuje, kým ďalší proces (Domov) nenastaví svoj buffer – žiadna čierna medzi procesmi. Len keď
    /// rovina ukazuje buffer tohto procesu (obraz zapnutý, bez šetriča, videa a OSD). `Err` = nedá sa (starší
    /// ovládač bez CLOSEFB, iný stav) – karta sa zatvorí ako doteraz (čierna bez zmeny režimu).
    pub fn zatvor_s_obrazom(mut self) -> io::Result<()> {
        let snimka = match &self.buffer {
            Some(b)
                if self.stav == StavObrazu::Zapnuty
                    && !self.setric_na_rovine
                    && !self.video_zapnute
                    && self.drzana.is_none()
                    && self.osd.as_ref().is_none_or(|o| !o.zapnute) =>
            {
                b.snimka
            }
            _ => return Err(io::Error::other("rovina neukazuje obraz tohto procesu")),
        };
        sys::ioctl_struct(self.fd(), CLOSEFB, &mut ZatvorSnimku { fb_id: snimka, pad: 0 })?;
        self.ponechana_hlavna = Some(snimka);
        Ok(())
    }

    /// H38: strážca karty – druhé otvorenie tej istej karty **bez vlastníctva obrazu** (DROP_MASTER). Kým ho
    /// správca systému drží, jadro pri zatvorení karty posledným procesom neobnoví svoju konzolu (fbdev
    /// „lastclose“ – na obrazovke by bol starý text konzoly) a obraz ostane taký, aký ho `Drop` nechal (čierny).
    /// Vlastníkom obrazu sa stane ďalší proces, ktorý kartu otvorí (Domov, prehrávač) – nikto iný ním nie je.
    pub fn otvor_strazcu(&self) -> io::Result<fs::File> {
        let f = fs::OpenOptions::new().read(true).write(true).open(&self.cesta)?;
        // kým karta patrí tomuto procesu, nové otvorenie vlastníkom nie je (EINVAL – v poriadku); keby už bola
        // voľná, jadro by ho vlastníkom urobilo – vlastníctvo sa hneď vzdá
        let _ = sys::ioctl_cislo(f.as_raw_fd(), DROP_MASTER, 0);
        Ok(f)
    }

    /// H38: vypnutie roviny (FB_ID 0, CRTC_ID 0) podľa jej vlastností.
    fn vypnutie_roviny(&self, rovina: u32) -> Option<(u32, Vec<(u32, u64)>)> {
        if rovina == self.rovina {
            return Some((rovina, vec![(self.ids.fb_id, 0), (self.ids.crtc_id, 0)]));
        }
        if let (Some(v), Some(video)) = (self.ids_videa, self.video)
            && video == rovina
        {
            return Some((rovina, vec![(v.fb_id, 0), (v.crtc_id, 0)]));
        }
        let m = self.vlastnosti(rovina, OBJ_PLANE).ok()?;
        Some((rovina, vec![(m.get("FB_ID")?.0, 0), (m.get("CRTC_ID")?.0, 0)]))
    }

    /// H38: vedľajšie roviny (video, OSD), ktoré pri odovzdaní obrazovky treba vypnúť.
    fn vedlajsie_roviny(&self) -> Vec<(u32, Vec<(u32, u64)>)> {
        let mut r = Vec::new();
        if let Some(v) = self.video
            && self.ids_videa.is_some()
        {
            r.extend(self.vypnutie_roviny(v));
        }
        if let Some(o) = self.osd.as_ref()
            && o.rovina.0 != self.rovina
            && Some(o.rovina.0) != self.video
        {
            r.extend(self.vypnutie_roviny(o.rovina.0));
        }
        r
    }

    /// H38: čierna obrazovka bez rovín – CRTC beží ďalej v tom istom režime (televízor nestratí signál).
    fn cierna_bez_rovin(&self) -> io::Result<()> {
        let mut zmeny = self.vedlajsie_roviny();
        zmeny.extend(self.vypnutie_roviny(self.rovina));
        self.uplatni(&zmeny, false)
    }

    /// H38: čierna obrazovka malým čiernym buffrom na hlavnej rovine (ovládač ju chce stále zapnutú) – snímka sa
    /// zatvorí cez CLOSEFB, takže zatvorenie karty ju neodstráni (rovina ju zobrazuje, kým ďalší proces nenastaví
    /// svoju). Vráti číslo snímky ponechanej na obrazovke; `None` = nepodarilo sa (starší ovládač bez CLOSEFB).
    fn cierna_s_buffrom(&mut self) -> Option<u32> {
        let m = self.rezimy[self.rezim?];
        if self.cierny.is_none() {
            let k = Kreslenie {
                sirka: (m.hdisplay as u32).div_ceil(5),
                vyska: (m.vdisplay as u32).div_ceil(5),
                bitov: 16,
            };
            self.cierny = Some(self.novy_buffer(k).ok()?);
        }
        let c = self.cierny.as_ref()?;
        let snimka = c.snimka;
        let mut zmeny = self.vedlajsie_roviny();
        zmeny.push((self.rovina, self.rovina_z((snimka, c.sirka, c.vyska), &m)));
        self.uplatni(&zmeny, false).ok()?;
        sys::ioctl_struct(self.fd(), CLOSEFB, &mut ZatvorSnimku { fb_id: snimka, pad: 0 }).ok()?;
        Some(snimka)
    }

    /// H38: pred zatvorením karty nechá na obrazovke čiernu (bez textu konzoly, ideálne bez zmeny režimu).
    /// Vráti snímku ponechanú na obrazovke (tá sa už nesmie rušiť cez RMFB).
    fn odovzdaj_ciernu(&mut self) -> Option<u32> {
        for krok in plan_odovzdania(self.rezim.is_some(), self.stav, self.cierny_cez_buffer) {
            match krok {
                KrokOdovzdania::VypniRoviny if self.cierna_bez_rovin().is_ok() => return None,
                KrokOdovzdania::CiernyBuffer => {
                    if let Some(s) = self.cierna_s_buffrom() {
                        return Some(s);
                    }
                }
                _ => {}
            }
        }
        None
    }
}

/// H38: kroky odovzdania obrazovky pri zatvorení karty (skúšajú sa po poradí, kým jeden nevyjde; buffre sa
/// potom zrušia vždy). Keď obraz nebeží (bez režimu, vypnutý CRTC), niet čo odovzdávať.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KrokOdovzdania {
    /// všetky roviny vypnuté, CRTC beží – čierna bez zmeny režimu, nič sa nečíta z pamäte
    VypniRoviny,
    /// malý čierny buffer na hlavnej rovine + CLOSEFB (ovládač, ktorý hlavnú rovinu vypnúť nedovolí)
    CiernyBuffer,
}

fn plan_odovzdania(rezim: bool, stav: StavObrazu, cierny_cez_buffer: bool) -> &'static [KrokOdovzdania] {
    match (rezim, stav) {
        (false, _) | (_, StavObrazu::Vypnuty) => &[],
        // ovládač už raz rovinu vypnúť nedovolil – rovno čierny buffer
        _ if cierny_cez_buffer => &[KrokOdovzdania::CiernyBuffer],
        _ => &[KrokOdovzdania::VypniRoviny, KrokOdovzdania::CiernyBuffer],
    }
}

// ---------------------------------------------------------------------------------------------------------------
// H145 (9. 12. 2026, rozhodnutie vlastníka 08:53 „šetrič na menšej rovine 960×540 – súhlasím“; Domov ostáva
// XRGB8888 1920 × 1080): šetrič Domova (Nočná orchidea, rodinný album) na **menšom buffri** – hlavná rovina počas
// šetriča ukazuje buffer 960 × 540 RGB565 zväčšený obvodom obrazu na celý režim (z pamäte DDR sa číta
// 960 × 540 × 2 B × 50 Hz ≈ 52 MB/s namiesto 1920 × 1080 × 4 B × 50 Hz ≈ 415 MB/s – H137).
//
// Len **rovina** (FB_ID, SRC_*, CRTC_*): žiadna zmena režimu – skúška nanečisto (TEST_ONLY) aj naostro bez
// ALLOW_MODESET (televízor nezabliká); zväčšenie roviny a formát RGB565 povoľuje ovládač jadra (meson-drm:
// `meson_plane_atomic_check` zväčšenie najviac 5×, `supported_drm_formats` obsahuje DRM_FORMAT_RGB565; vc4-drm:
// `vc4_plane_setup_clipping_and_scaling` mierka 1 až INT_MAX, `hvs_formats` obsahuje DRM_FORMAT_RGB565). Buffer
// Domova ostáva celý čas na svojom mieste – návrat je jedno atómové nastavenie roviny späť na neho.
// ---------------------------------------------------------------------------------------------------------------

/// **H145:** ako ukázať buffer šetriča pri stave obrazu `stav`: (zapnúť CRTC – ACTIVE 1, s ALLOW_MODESET). Zapnutý
/// obraz = len rovina bez zmeny režimu; čierny (CRTC beží, rovina vypnutá) = ACTIVE 1 bez zmeny režimu (už je 1);
/// vypnutý (ACTIVE 0 – televízor sa zobudil z pohotovosti a správca systému poslal `OBRAZ setric`) = zapnutie CRTC
/// so zmenou režimu ako doteraz pri zapnutí obrazu.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn zapnutie_setrica(stav: StavObrazu) -> (bool, bool) {
    match stav {
        StavObrazu::Zapnuty => (false, false),
        StavObrazu::Cierny => (true, false),
        StavObrazu::Vypnuty => (true, true),
    }
}

/// **H145:** návrat hlavnej roviny na buffer Domova – nanečisto (TEST_ONLY) a naostro **bez ALLOW_MODESET**; keď
/// to jadro odmietne, ešte raz s ALLOW_MODESET (jadro zmení režim len, keď ho zmena naozaj potrebuje – rovina sama
/// ho nepotrebuje). `jadro(zmeny, priznaky)` = DRM_IOCTL_MODE_ATOMIC (v skúškach falošné rozhranie). Vráti, či bol
/// treba ALLOW_MODESET.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
fn postup_navratu(zmeny: &Zmeny, jadro: impl Fn(&Zmeny, u32) -> io::Result<()>) -> io::Result<bool> {
    if jadro(zmeny, ATOMIC_TEST_ONLY).is_ok() && jadro(zmeny, 0).is_ok() {
        return Ok(false);
    }
    jadro(zmeny, ATOMIC_TEST_ONLY | ATOMIC_ALLOW_MODESET)?;
    jadro(zmeny, ATOMIC_ALLOW_MODESET)?;
    Ok(true)
}

impl Kms {
    /// H145: zmeny pre buffer šetriča `b` na hlavnej rovine (a zapnutie CRTC podľa stavu – [`zapnutie_setrica`]).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    fn zmeny_setrica(&self, b: &Buffer, m: &ModeInfo) -> (ZoznamZmien, bool) {
        let (zapni, modeset) = zapnutie_setrica(self.stav);
        let mut z = Vec::new();
        if zapni {
            z.push((self.crtc, vec![(self.ids.active, 1)]));
        }
        z.push((self.rovina, self.rovina_s(b, m)));
        (z, modeset)
    }

    /// **H145:** pripraví buffer šetriča `k` (čierny) a vyskúša ho na hlavnej rovine **nanečisto** (TEST_ONLY, bez
    /// ALLOW_MODESET pri zapnutom obraze); na obrazovke sa nič nezmení. Chyba = ovládač to nedovolí (formát, zväčšenie)
    /// – buffer sa zruší a šetrič ostane na buffri Domova ako doteraz. Rovnaký buffer už pripravený = nič.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn priprav_setric(&mut self, k: Kreslenie) -> io::Result<()> {
        let ri = self.rezim.ok_or_else(|| io::Error::other("obraz nie je nastavený"))?;
        if !self.formaty.contains(&k.format()) {
            return Err(io::Error::other("rovina nemá tento formát"));
        }
        if let Some(b) = self.setric.as_ref() {
            if (b.sirka, b.vyska, b.format) == (k.sirka, k.vyska, k.format()) {
                return Ok(());
            }
            if self.setric_na_rovine {
                return Err(io::Error::other("iný buffer šetriča je na rovine"));
            }
        }
        if let Some(b) = self.setric.take() {
            self.zrus_buffer(b);
        }
        let b = self.novy_buffer(k)?;
        let m = self.rezimy[ri];
        let (zmeny, modeset) = self.zmeny_setrica(&b, &m);
        let priznaky = ATOMIC_TEST_ONLY | if modeset { ATOMIC_ALLOW_MODESET } else { 0 };
        if let Err(e) = self.atomicky(&zmeny, priznaky) {
            self.zrus_buffer(b);
            return Err(e);
        }
        self.setric = Some(b);
        Ok(())
    }

    /// H145: pamäť buffra šetriča: (bajty, riadok v bajtoch, šírka, výška, formát); `None` = nie je pripravený.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn pamat_setrica(&mut self) -> Option<(&mut [u8], usize, u32, u32, u32)> {
        let b = self.setric.as_mut()?;
        let (riadok, w, h, f) = (b.riadok as usize, b.sirka, b.vyska, b.format);
        Some((b.mapa.bajty(), riadok, w, h, f))
    }

    /// H145: hlavná rovina ukazuje buffer šetriča (skúška na vkms).
    #[cfg(test)]
    pub fn setric_na_rovine(&self) -> bool {
        self.setric_na_rovine
    }

    /// **H145:** buffer šetriča na hlavnú rovinu – nanečisto a naostro; pri zapnutom obraze len rovina bez
    /// ALLOW_MODESET (žiadna zmena režimu). Obraz potom svieti (`stav` = zapnutý). Chyba = nič sa nezmenilo.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn ukaz_setric(&mut self) -> io::Result<()> {
        if self.setric_na_rovine {
            return Ok(());
        }
        let ri = self.rezim.ok_or_else(|| io::Error::other("obraz nie je nastavený"))?;
        let b = self.setric.as_ref().ok_or_else(|| io::Error::other("buffer šetriča nie je pripravený"))?;
        let (zmeny, modeset) = self.zmeny_setrica(b, &self.rezimy[ri]);
        self.uplatni(&zmeny, modeset)?;
        self.setric_na_rovine = true;
        self.stav = StavObrazu::Zapnuty;
        Ok(())
    }

    /// **H145:** šetrič končí – hlavná rovina späť na buffer Domova ([`postup_navratu`]: bez ALLOW_MODESET, až keď
    /// to jadro odmietne, s ním) a buffer šetriča sa zruší. Keď rovina šetrič neukazuje (čierny alebo vypnutý obraz
    /// ho už vymenil), len zruší buffer. Vráti `Some(modeset)` = rovina sa vracala; chyba = buffer šetriča ostáva na
    /// rovine (nezruší sa – zrušenie snímky na obrazovke by vyplo CRTC).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn skry_setric(&mut self) -> io::Result<Option<bool>> {
        let mut navrat = None;
        if self.setric_na_rovine {
            let (Some(ri), Some(b)) = (self.rezim, self.buffer.as_ref()) else {
                return Err(io::Error::other("obraz nie je nastavený"));
            };
            let zmeny = vec![(self.rovina, self.rovina_s(b, &self.rezimy[ri]))];
            navrat = Some(postup_navratu(&zmeny, |z, p| self.atomicky(z, p))?);
            self.setric_na_rovine = false;
        }
        if let Some(b) = self.setric.take() {
            self.zrus_buffer(b);
        }
        Ok(navrat)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// A6 – obraz filmu na KMS bez kopírovania: snímky NV12 z dekodéra (dmabuf) priamo na rovinu videa, obnova podľa
// videa, udalosti obnovenia displeja (časy pre hodiny prehrávania R5c).
// ---------------------------------------------------------------------------------------------------------------

/// `struct drm_prime_handle`
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PrimeRukovat {
    handle: u32,
    flags: u32,
    fd: i32,
}

/// `struct drm_gem_close`
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ZavriGem {
    handle: u32,
    pad: u32,
}

/// `union drm_wait_vblank` na 64-bitovom jadre (žiadosť: typ, poradie, signál; odpoveď: typ, poradie, sekundy,
/// mikrosekundy) – 24 bajtov.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CakanieObnovy {
    typ: u32,
    poradie: u32,
    sekundy: i64,
    mikrosekundy: i64,
}

#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
/// `struct drm_mode_get_blob`
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Blob {
    blob_id: u32,
    length: u32,
    data: u64,
}

#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
const GETPROPBLOB: std::ffi::c_ulong = iowr(0xAC, 16);
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
const GEM_CLOSE: std::ffi::c_ulong = iow(0x09, 8);
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
const PRIME_FD_TO_HANDLE: std::ffi::c_ulong = iowr(0x2E, 12);
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
const WAIT_VBLANK: std::ffi::c_ulong = iowr(0x3A, 24);
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
const CAP_TIMESTAMP_MONOTONIC: u64 = 6;
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
const PAGE_FLIP_EVENT: u32 = 0x01;
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
const ATOMIC_NONBLOCK: u32 = 0x0200;
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
const VBLANK_RELATIVE: u32 = 0x1;
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
const VBLANK_EVENT: u32 = 0x0400_0000;
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
const VBLANK_HIGH_CRTC_SHIFT: u32 = 1;
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
const VBLANK_HIGH_CRTC_MASK: u32 = 0x3e;
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
const UDALOST_OBNOVA: u32 = 1;
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
const UDALOST_PREPNUTIE: u32 = 2;
/// Formát s alfou pre priehľadnú hlavnú rovinu nad videom.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const ARGB8888: u32 = u32::from_le_bytes(*b"AR24");

/// Snímka videa ako obrazový buffer KMS (dmabuf z dekodéra – žiadna kópia).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
#[derive(Debug)]
pub struct SnimkaKms {
    pub fb: u32,
    rukovate: Vec<u32>,
}

/// Udalosť displeja: obnovenie (z `WAIT_VBLANK`) alebo dokončené prepnutie snímky.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UdalostObrazu {
    pub prepnutie: bool,
    /// Čas obnovenia (CLOCK_MONOTONIC, ns).
    pub cas_ns: i64,
    pub poradie: u32,
}

/// Rozoberie udalosti prečítané z karty (`struct drm_event` + `drm_event_vblank`); neznáme preskočí.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn rozober_udalosti(b: &[u8]) -> Vec<UdalostObrazu> {
    let u32_z = |i: usize| b.get(i..i + 4).map(|x| u32::from_ne_bytes([x[0], x[1], x[2], x[3]]));
    let mut v = Vec::new();
    let mut i = 0;
    while let (Some(typ), Some(dlzka)) = (u32_z(i), u32_z(i + 4)) {
        let dlzka = dlzka as usize;
        if dlzka < 8 || i + dlzka > b.len() {
            break;
        }
        if (typ == UDALOST_OBNOVA || typ == UDALOST_PREPNUTIE)
            && dlzka >= 32
            && let (Some(s), Some(us), Some(p)) = (u32_z(i + 16), u32_z(i + 20), u32_z(i + 24))
        {
            v.push(UdalostObrazu {
                prepnutie: typ == UDALOST_PREPNUTIE,
                cas_ns: s as i64 * 1_000_000_000 + us as i64 * 1000,
                poradie: p,
            });
        }
        i += dlzka;
    }
    v
}

/// Perióda obnovenia režimu v ns (takt bodov a celkové rozmery riadku a obrazu).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn perioda_ns(m: &ModeInfo) -> i64 {
    let body = m.htotal as i64 * m.vtotal as i64;
    if m.clock == 0 || body == 0 {
        return 1_000_000_000 / m.vrefresh.max(1) as i64;
    }
    // clock v kHz: perióda = body / (clock · 1000) s → ns
    body * 1_000_000 / m.clock as i64
}

/// Obnova podľa videa (A6): režim pre film so snímkovou frekvenciou `fps` a rozmermi videa. Len zo zoznamu
/// televízora, nikdy 4K (chladný systém – meranie +23 °C) a nikdy prekladaný. Rozlíšenie: 1920 × 1080, potom
/// 1280 × 720, potom najväčšie do Full HD. Obnova: presne `fps` (23,976 ≠ 24 – inak by sa raz za 42 s opakovala
/// snímka), potom násobok (2×, 3× …), pri rovnakom výsledku nižšia (menej prenosov z pamäte, chladnejšie).
/// Bez známej frekvencie alebo bez zhody: najnižšia obnova od 50 Hz (plynulý pohyb), inak chladný výber.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn rezim_pre_video(rezimy: &[Rezim], fps: Option<f64>) -> Option<usize> {
    let bezne = |r: &Rezim| !r.prekladany && r.obnova >= 23.0 && r.obnova <= 61.0 && r.vyska <= 1080;
    let rozmer = rozmer_pre_video(rezimy, &bezne)?;
    rezim_s_rozmerom(rezimy, fps, rozmer, &bezne)
}

/// **H305:** najvyšší takt bodov režimu 2160p pre film (kHz) – 3840 × 2160 pri 24, 25 a 30 Hz má 297 MHz (CTA-861,
/// HDMI 1.4 bez kódovania signálu). 50 a 60 Hz (594 MHz) potrebuje HDMI 2.0 s kódovaním signálu (scrambling), ktoré
/// SKLENÍK pri Full HD vypína (R187) – a vysielač by hrial viac. Preto 2160p len do 30 Hz.
pub const TAKT_2160P_KHZ: u32 = 297_000;

/// **H305 (vlastník 17. 12.: `vystup_4k=ano|nie`, predvolene `nie`):** režim pre film s rozmermi videa `video`.
/// Bez prepínača alebo pri videe do 1080 riadkov ako [`rezim_pre_video`] (4K obraz zmenší škálovač VPU). S prepínačom
/// a videom nad 1080 riadkov (snímková frekvencia do 30 alebo neznáma): 3840 × 2160, ak ho televízor ponúka a takt bodov je najviac [`TAKT_2160P_KHZ`]
/// (2160p24/25/30), s tým istým výberom obnovy podľa snímkovej frekvencie; inak 1080p ako doteraz.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn rezim_pre_film(
    rezimy: &[Rezim],
    fps: Option<f64>,
    video: (u32, u32),
    vystup_4k: bool,
) -> Option<usize> {
    // 2160p len do 30 Hz – film 50p/60p by v ňom trhal, ostáva 1080p
    if vystup_4k && video.1 > 1080 && fps.is_none_or(|f| f <= 31.0) {
        let bezpecny_4k = |r: &Rezim| {
            !r.prekladany
                && r.obnova >= 23.0
                && r.obnova <= 31.0
                && (r.sirka, r.vyska) == (3840, 2160)
                && r.takt_khz <= TAKT_2160P_KHZ + TAKT_2160P_KHZ / 1000
        };
        if rezimy.iter().any(bezpecny_4k) {
            let i = rezim_s_rozmerom(rezimy, fps, (3840, 2160), &bezpecny_4k);
            if i.is_some_and(|i| bezpecny_4k(&rezimy[i])) {
                return i;
            }
        }
    }
    rezim_pre_video(rezimy, fps)
}

/// **H351:** účinná voľba obnovy pri filme a jej zdroj (do denníka): riadok `obnova_filmu=` v SKLENIK.TXT má
/// prednosť (`nastavenie`); bez neho obraz u používateľa (`rezim=pouzivatel`) na Amlogic (X96, Odroid C4) `60`
/// (`pouzivatel_amlogic`); inak – krabičky vlastníka a RPi – podľa filmu ako doteraz (`predvolene`).
pub fn volba_obnovy(
    nastavenie: Option<ObnovaFilmu>,
    pouzivatel: bool,
    amlogic: bool,
) -> (ObnovaFilmu, &'static str) {
    match nastavenie {
        Some(o) => (o, "nastavenie"),
        None if pouzivatel && amlogic => (ObnovaFilmu::Hz60, "pouzivatel_amlogic"),
        None => (ObnovaFilmu::PodlaFilmu, "predvolene"),
    }
}

/// **H351 – obnova pri filme podľa voľby `obnova_filmu=`** (SKLENIK.TXT). Vráti (index režimu, dôvod do denníka).
///
/// Zmerané 21. 12. [F]: na X96 (S905X3) film 23,976 sn./s v režime 23,976 Hz vynecháva 1,2–3,6 % snímok
/// (H.264 a HEVC 1920 × 1080), Android na tej istej krabičke posiela 60 Hz a netrhá. Pri 23,976 Hz má každá snímka
/// jediné obnovenie a o nej sa rozhoduje celú periódu (41,7 ms) vopred – snímka, ktorá príde čo i len trochu neskoro,
/// sa vynechá. Pri 60 Hz sa rozhoduje 16,7 ms vopred a neskorá snímka má ešte 1–2 ďalšie obnovenia (rozvrh 3:2).
///
/// - [`ObnovaFilmu::PodlaFilmu`]: ako [`rezim_pre_film`] (dôvod `podla_filmu`);
/// - [`ObnovaFilmu::Hz60`]: film 23,976/24 sn./s na režime ~60 Hz najbližšom 2,5 × fps (23,976 → 59,94 Hz presne
///   3:2, ak ho TV ponúka; dôvod `60_3_2`), 29,97/30 na 2 × fps, 59,94/60 na 1 × fps (dôvod `60`); 25/50 sn./s
///   na 50 Hz (dôvod `50_2_2`; nie 25 Hz – 1:1 má rovnaký problém ako 23,976 Hz); neznáma a iná frekvencia ako
///   [`rezim_pre_film`] (dôvod `fps_neznama`, `film_ine`);
/// - [`ObnovaFilmu::Hz50`]: všetko okrem 29,97/30/59,94/60 sn./s na ~50 Hz (dôvod `50`);
///
/// vždy Full HD (nikdy 4K – chladný systém); keď TV potrebný režim nemá, ako [`rezim_pre_film`] (dôvod `bez_60hz`,
/// `bez_50hz`). Video nad 1088 riadkov ostáva podľa filmu (dôvod `video_4k`, s `vystup_4k=ano` dôvod `vystup_4k`) –
/// obvod obrazu by snímku 4K čítal z pamäte pri každom obnovení.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn rezim_filmu(
    rezimy: &[Rezim],
    fps: Option<f64>,
    video: (u32, u32),
    vystup_4k: bool,
    volba: ObnovaFilmu,
) -> Option<(usize, &'static str)> {
    let podla = |d: &'static str| rezim_pre_film(rezimy, fps, video, vystup_4k).map(|i| (i, d));
    if volba == ObnovaFilmu::PodlaFilmu {
        return podla("podla_filmu");
    }
    if vystup_4k && video.1 > 1080 {
        return podla("vystup_4k");
    }
    // video nad Full HD: obvod obrazu číta celú snímku 4K pri každom obnovení (12,4 MB × 60 Hz ≈ 750 MB/s namiesto
    // ≈ 300 MB/s pri 23,976 Hz) – chladný systém, ostáva podľa filmu [H: teplo nezmerané]
    if video.1 > 1088 {
        return podla("video_4k");
    }
    let Some(f) = fps.filter(|f| f.is_finite() && *f > 1.0) else { return podla("fps_neznama") };
    let rodina_24 = (22.5..24.5).contains(&f);
    let rodina_30 = (29.0..31.0).contains(&f) || (58.0..62.0).contains(&f);
    let rodina_25 = (24.5..26.0).contains(&f) || (49.0..51.0).contains(&f);
    // cieľová obnova a pásmo režimov
    let (ciel, pasmo, dovod, chyba) = match volba {
        ObnovaFilmu::Hz60 if rodina_24 => (2.5 * f, 59.0..61.0, "60_3_2", "bez_60hz"),
        ObnovaFilmu::Hz60 if rodina_30 => (if f < 31.0 { 2.0 * f } else { f }, 59.0..61.0, "60", "bez_60hz"),
        // 25/50 sn./s na 50 Hz (2:2 / 1:1) – ako Domov krabičky; TV bez 50 Hz → podľa filmu
        ObnovaFilmu::Hz60 if rodina_25 => {
            (if f < 26.0 { 2.0 * f } else { f }, 49.0..51.0, "50_2_2", "bez_50hz")
        }
        ObnovaFilmu::Hz60 => return podla("film_ine"),
        ObnovaFilmu::Hz50 if rodina_30 => return podla("film_30_60"),
        ObnovaFilmu::Hz50 => (50.0, 49.0..51.0, "50", "bez_50hz"),
        ObnovaFilmu::PodlaFilmu => return podla("podla_filmu"),
    };
    let bezne = |r: &Rezim| !r.prekladany && r.obnova >= 23.0 && r.obnova <= 61.0 && r.vyska <= 1080;
    let Some(rozmer) = rozmer_pre_video(rezimy, &bezne) else { return podla(chyba) };
    rezimy
        .iter()
        .enumerate()
        .filter(|(_, r)| bezne(r) && (r.sirka, r.vyska) == rozmer && pasmo.contains(&r.obnova))
        .min_by(|a, b| (a.1.obnova - ciel).abs().total_cmp(&(b.1.obnova - ciel).abs()))
        .map(|(i, _)| (i, dovod))
        .or_else(|| podla(chyba))
}

/// Rozmer režimu pre video (A6): 1920 × 1080, potom 1280 × 720, potom najväčší do Full HD (spoločné pre
/// [`rezim_pre_video`] a [`rezim_filmu`]).
fn rozmer_pre_video(rezimy: &[Rezim], bezne: &dyn Fn(&Rezim) -> bool) -> Option<(u16, u16)> {
    [(1920u16, 1080u16), (1280, 720)]
        .into_iter()
        .find(|&(w, h)| rezimy.iter().any(|r| bezne(r) && r.sirka == w && r.vyska == h))
        .or_else(|| {
            rezimy
                .iter()
                .filter(|r| bezne(r))
                .max_by_key(|r| r.sirka as u32 * r.vyska as u32)
                .map(|r| (r.sirka, r.vyska))
        })
}

/// Výber obnovy medzi režimami rozmeru `rozmer`, ktoré spĺňajú `bezne` (spoločné pre [`rezim_pre_video`]
/// a [`rezim_pre_film`]).
fn rezim_s_rozmerom(
    rezimy: &[Rezim],
    fps: Option<f64>,
    rozmer: (u16, u16),
    bezne: &dyn Fn(&Rezim) -> bool,
) -> Option<usize> {
    let kandidati: Vec<(usize, &Rezim)> =
        rezimy.iter().enumerate().filter(|(_, r)| bezne(r) && (r.sirka, r.vyska) == rozmer).collect();
    // relatívna odchýlka obnovy od najbližšieho násobku fps (1000 ppm = 0,1 % – 24 vs 23,976 už nesedí)
    let zhoda = |r: &Rezim, f: f64| {
        let k = (r.obnova / f).round().max(1.0);
        ((r.obnova - k * f).abs() / (k * f) * 1e6, k)
    };
    if let Some(f) = fps.filter(|f| *f > 1.0) {
        let najlepsi = kandidati
            .iter()
            .filter_map(|&(i, r)| {
                let (ppm, k) = zhoda(r, f);
                (ppm < 300.0 && k <= 3.0).then_some((i, k, ppm))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.2.total_cmp(&b.2)));
        if let Some((i, _, _)) = najlepsi {
            return Some(i);
        }
    }
    kandidati
        .iter()
        .filter(|(_, r)| r.obnova >= 49.0)
        .min_by(|a, b| a.1.obnova.total_cmp(&b.1.obnova))
        .map(|&(i, _)| i)
        // H305: 2160p len do 30 Hz – bez zhody s fps najnižšia obnova toho rozmeru
        .or_else(|| {
            (rozmer.1 > 1080)
                .then(|| kandidati.iter().min_by(|a, b| a.1.obnova.total_cmp(&b.1.obnova)).map(|&(i, _)| i))
                .flatten()
        })
        .or_else(|| vyber_rezim(rezimy, Ciel::Chladny))
}

/// **H122 – stanice bez modesetu:** nastavený režim `r` ostane aj pre video s frekvenciou `fps`, keď má rovnaké
/// rozmery ako vybraný `ciel` a jeho obnova je celým násobkom snímkovej frekvencie (najviac 3×, odchýlka pod
/// 300 ppm – ako [`rezim_pre_video`]): stanica 25p po stanici 50p ostane na 50 Hz (každá snímka dve obnovenia) –
/// televízor sa nesynchronizuje odznova (1–2 s čierna) a posledná snímka predošlej stanice môže ostať na obrazovke.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn rezim_ostava(r: &Rezim, ciel: &Rezim, fps: Option<f64>) -> bool {
    let Some(f) = fps.filter(|f| *f > 1.0) else { return false };
    let k = (r.obnova / f).round();
    (r.sirka, r.vyska, r.prekladany) == (ciel.sirka, ciel.vyska, ciel.prekladany)
        && (1.0..=3.0).contains(&k)
        && (r.obnova - k * f).abs() / (k * f) * 1e6 < 300.0
}

/// Kam na obrazovke dať video (A6): celé video v strede so zachovaným pomerom strán (čierne pruhy), pomer podľa
/// rozmeru na zobrazenie z kontajnera (anamorfné video). Vráti (x, y, šírka, výška) v bodoch režimu, párne čísla
/// (NV12 má farbu na každom druhom bode).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn umiestnenie(
    video: (u32, u32),
    zobrazene: Option<(u32, u32)>,
    obrazovka: (u32, u32),
) -> (u32, u32, u32, u32) {
    let (vw, vh) = zobrazene.filter(|&(w, h)| w > 0 && h > 0).unwrap_or(video);
    let (ow, oh) = obrazovka;
    if vw == 0 || vh == 0 || ow == 0 || oh == 0 {
        return (0, 0, ow, oh);
    }
    // šírka pri plnej výške; ak sa nezmestí, plná šírka
    let w_pri_h = (oh as u64 * vw as u64 / vh as u64) as u32;
    let (w, h) = if w_pri_h <= ow { (w_pri_h, oh) } else { (ow, (ow as u64 * vh as u64 / vw as u64) as u32) };
    let (w, h) = (w & !1, h & !1);
    (((ow - w) / 2) & !1, ((oh - h) / 2) & !1, w, h)
}

#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
impl Kms {
    /// EDID pripojeného televízora (vlastnosť konektora) – A7: zvuk televízora (CTA-861).
    /// **H225:** po udalosti HDMI (hotplug) znova zistí monitor na výstupe – GETCONNECTOR s `count_modes` 0 (jadro
    /// zistí stav a prečíta EDID cez DDC, `drm_mode_getconnector` → `fill_modes`), potom vlastnosť EDID. Vráti
    /// (pripojený, EDID); chyba = (false, None).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn zisti_vystup(&self) -> (bool, Option<Vec<u8>>) {
        let mut kon = Konektor { connector_id: self.konektor, ..Konektor::default() };
        if sys::ioctl_struct(self.fd(), GETCONNECTOR, &mut kon).is_err() {
            return (false, None);
        }
        (kon.connection == 1, self.edid())
    }

    pub fn edid(&self) -> Option<Vec<u8>> {
        let id = self.vlastnosti(self.konektor, OBJ_CONNECTOR).ok()?.get("EDID")?.1 as u32;
        if id == 0 {
            return None;
        }
        let mut b = Blob { blob_id: id, ..Blob::default() };
        sys::ioctl_struct(self.fd(), GETPROPBLOB, &mut b).ok()?;
        let mut data = vec![0u8; b.length as usize];
        let mut b2 = Blob { blob_id: id, length: data.len() as u32, data: sys::adresa(&mut data) };
        sys::ioctl_struct(self.fd(), GETPROPBLOB, &mut b2).ok()?;
        data.truncate(b2.length as usize);
        Some(data)
    }

    /// Má karta rovinu videa NV12 so všetkými vlastnosťami?
    pub fn video_mozne(&self) -> bool {
        self.ids_videa.is_some()
    }

    /// Deskriptor karty na čakanie (poll – udalosti obnovenia a prepnutia).
    pub fn fd_udalosti(&self) -> i32 {
        self.fd()
    }

    /// Nastavený režim a jeho perióda obnovenia (ns).
    pub fn nastaveny_rezim(&self) -> Option<(Rezim, i64)> {
        self.rezim.map(|i| (Rezim::z(&self.rezimy[i]), perioda_ns(&self.rezimy[i])))
    }

    /// Dáva jadro časy udalostí v monotónnom čase (CLOCK_MONOTONIC)? Inak sa nedajú porovnať so zvukom.
    pub fn monotonne_casy(&self) -> bool {
        let mut c = Schopnost { schopnost: CAP_TIMESTAMP_MONOTONIC, hodnota: 0 };
        sys::ioctl_struct(self.fd(), GET_CAP, &mut c).is_ok() && c.hodnota == 1
    }

    /// Snímka NV12 z dekodéra ako buffer KMS: `roviny` = (dmabuf, posun, riadok v bajtoch) pre jas a farbu
    /// (dva dmabuf pri NV12M, jeden s posunom pri NV12). Nič sa nekopíruje.
    pub fn snimka_nv12(&self, roviny: [(i32, u32, u32); 2], sirka: u32, vyska: u32) -> io::Result<SnimkaKms> {
        let fd = self.fd();
        let mut rukovate: Vec<u32> = Vec::new();
        let mut h = [0u32; 2];
        for (i, &(dmabuf, _, _)) in roviny.iter().enumerate() {
            let mut p = PrimeRukovat { fd: dmabuf, ..PrimeRukovat::default() };
            if let Err(e) = sys::ioctl_struct(fd, PRIME_FD_TO_HANDLE, &mut p) {
                self.zavri_rukovate(&rukovate);
                return Err(e);
            }
            h[i] = p.handle;
            // ten istý dmabuf = tá istá rukoväť (zatvára sa raz)
            if !rukovate.contains(&p.handle) {
                rukovate.push(p.handle);
            }
        }
        let mut f = Snimka2 {
            width: sirka,
            height: vyska,
            pixel_format: NV12,
            handles: [h[0], h[1], 0, 0],
            pitches: [roviny[0].2, roviny[1].2, 0, 0],
            offsets: [roviny[0].1, roviny[1].1, 0, 0],
            ..Snimka2::default()
        };
        if let Err(e) = sys::ioctl_struct(fd, ADDFB2, &mut f) {
            self.zavri_rukovate(&rukovate);
            return Err(e);
        }
        Ok(SnimkaKms { fb: f.fb_id, rukovate })
    }

    fn zavri_rukovate(&self, rukovate: &[u32]) {
        for &r in rukovate {
            let _ = sys::ioctl_struct(self.fd(), GEM_CLOSE, &mut ZavriGem { handle: r, pad: 0 });
        }
    }

    /// Zruší snímku (až keď nie je na obrazovke ani v prepínaní).
    pub fn zrus_snimku(&self, s: SnimkaKms) {
        let _ = sys::ioctl_struct(self.fd(), RMFB, &mut Rukovat { handle: s.fb });
        self.zavri_rukovate(&s.rukovate);
    }

    /// Nastaví režim pre film (obnova podľa videa) s čiernou hlavnou rovinou; video príde snímkou. **H122:** rovina
    /// videa ukazuje snímku predošlého prehrávača ([`RIADOK_PONECHAJ_OBRAZ`]) a režim je ten istý → hlavná rovina
    /// sa nezačierni (Amlogic: je nad videom) – ostane, ako ju predošlý prehrávač nechal (vypnutá alebo priehľadná),
    /// kým prvá snímka ([`Kms::zobraz_snimku`]) nenastaví obe roviny; cudziu snímku potom jadro uvoľní samo.
    pub fn nastav_pre_video(&mut self, rezim: usize) -> io::Result<()> {
        let r = Rezim::z(self.rezimy.get(rezim).ok_or_else(|| io::Error::other("neznámy režim"))?);
        // malé čierne plátno – hlavná rovina pod videom (alebo vypnutá) sa takmer nečíta
        let k =
            Kreslenie { sirka: (r.sirka as u32).div_ceil(4), vyska: (r.vyska as u32).div_ceil(4), bitov: 16 };
        if self.drzana.is_none() && !self.video_zapnute && self.cudzia_snimka_videa() {
            let m = self.rezimy[rezim];
            let zaciatok = Instant::now();
            if self.aktivny_stav().is_ok_and(|st| bez_zmeny_rezimu(&st, self.crtc, &m).is_ok())
                && self.formaty.contains(&k.format())
                && let Ok(b) = self.novy_buffer(k)
            {
                if let Some(stary) = self.buffer.replace(b) {
                    self.zrus_buffer(stary);
                }
                self.rezim = Some(rezim);
                self.stav = StavObrazu::Zapnuty;
                let commit_us = zaciatok.elapsed().as_micros().min(u64::MAX as u128) as u64;
                self.posledne = Some(NastavenieObrazu { modeset: None, commit_us });
                self.video_docasne_vypnute = false;
                // H131: cudzia snímka najviac `LEHOTA_DRZANIA` (`lehota_drzania` v slučke prehrávača)
                self.cudzia_od = Some(zaciatok);
                return Ok(());
            }
        }
        // H122: iný režim (televízor sa synchronizuje odznova) – držaná snímka predošlej stanice preč
        if self.drzana.is_some() {
            let _ = self.vypni_video();
        }
        self.video_zapnute = false;
        self.video_docasne_vypnute = false;
        self.nastav(rezim, k)
    }

    /// Zobrazí snímku na rovine videa od najbližšieho obnovenia; `zdroj` = viditeľná časť snímky (šírka,
    /// výška), `ciel` = (x, y, šírka, výška) na obrazovke. Neblokuje – keď je prepnutie hotové, karta pošle
    /// udalosť (`udalosti`). Prvá snímka hlavnú rovinu vypne (alebo spriehľadní), ďalšie menia len snímku.
    pub fn zobraz_snimku(
        &mut self,
        fb: u32,
        zdroj: (u32, u32),
        ciel: (u32, u32, u32, u32),
    ) -> io::Result<()> {
        let v = self.ids_videa.ok_or_else(|| io::Error::other("karta nemá rovinu videa"))?;
        let video = self.video.unwrap_or(0);
        let rovina_videa = vec![
            (v.fb_id, fb as u64),
            (v.crtc_id, self.crtc as u64),
            (v.src[0], 0),
            (v.src[1], 0),
            (v.src[2], (zdroj.0 as u64) << 16),
            (v.src[3], (zdroj.1 as u64) << 16),
            (v.dst[0], ciel.0 as u64),
            (v.dst[1], ciel.1 as u64),
            (v.dst[2], ciel.2 as u64),
            (v.dst[3], ciel.3 as u64),
        ];
        if self.video_zapnute && (self.video_docasne_vypnute || self.drzana.is_some()) {
            // H74: po dočasnom vypnutí celá rovina videa znova (hlavná rovina – OSD – sa nemení); H122: aj prvá
            // snímka ďalšej stanice cez držanú snímku predošlej (iné rozmery – zdroj a cieľ znova)
            self.uplatni_s(&[(video, rovina_videa)], ATOMIC_NONBLOCK | PAGE_FLIP_EVENT)?;
            self.video_docasne_vypnute = false;
            self.video_fb = Some(fb);
            self.hlavna_pri_videu = "ostava";
            if let Some(d) = self.drzana.as_mut() {
                d.2 = true;
            }
            return Ok(());
        }
        if self.video_zapnute {
            self.uplatni_s(&[(video, vec![(v.fb_id, fb as u64)])], ATOMIC_NONBLOCK | PAGE_FLIP_EVENT)?;
            self.video_fb = Some(fb);
            return Ok(());
        }
        self.video_fb = Some(fb);
        let i = self.ids;
        let m = self.rezimy[self.rezim.ok_or_else(|| io::Error::other("režim nie je nastavený"))?];
        // 1. hlavná rovina vypnutá (Amlogic: rovina OSD je nad videom – musí zmiznúť)
        let bez_hlavnej =
            vec![(video, rovina_videa.clone()), (self.rovina, vec![(i.fb_id, 0), (i.crtc_id, 0)])];
        if self.vyskusaj(&bez_hlavnej) {
            self.uplatni_s(&bez_hlavnej, ATOMIC_NONBLOCK | PAGE_FLIP_EVENT)?;
            self.video_zapnute = true;
            self.hlavna_pri_videu = "vypnuta";
            return Ok(());
        }
        // 2. hlavná rovina priehľadná (ARGB8888, alfa 0, malý buffer zväčšený na celý režim)
        if self.formaty.contains(&ARGB8888) && self.priehladny.is_none() {
            let k = Kreslenie {
                sirka: (m.hdisplay as u32).div_ceil(4),
                vyska: (m.vdisplay as u32).div_ceil(4),
                bitov: 32,
            };
            self.priehladny = self.novy_buffer_f(k, ARGB8888).ok();
        }
        if let Some(p) = self.priehladny.as_ref() {
            let s_priehladnou = vec![(video, rovina_videa.clone()), (self.rovina, self.rovina_s(p, &m))];
            if self.vyskusaj(&s_priehladnou) {
                self.uplatni_s(&s_priehladnou, ATOMIC_NONBLOCK | PAGE_FLIP_EVENT)?;
                self.video_zapnute = true;
                self.hlavna_pri_videu = "priehladna";
                return Ok(());
            }
        }
        // 3. len rovina videa (Raspberry Pi: video je nad hlavnou rovinou)
        self.uplatni_s(&[(video, rovina_videa)], ATOMIC_NONBLOCK | PAGE_FLIP_EVENT)?;
        self.video_zapnute = true;
        self.hlavna_pri_videu = "pod_videom";
        Ok(())
    }

    /// **H127:** čo sa stalo s hlavnou rovinou pri poslednom zapnutí roviny videa (riadok `FILM_ZACIATOK_OBRAZU`):
    /// `vypnuta`, `priehladna`, `pod_videom`, `ostava` (H74/H122), `-` = video ešte nebolo.
    pub fn hlavna_pri_videu(&self) -> &'static str {
        self.hlavna_pri_videu
    }

    /// **H127:** je nad videom práve zapnutá rovina OSD (`zobraz_osd`, ešte nie `skry_osd`)?
    pub fn osd_zapnute(&self) -> bool {
        self.osd.as_ref().is_some_and(|o| o.zapnute)
    }

    /// **H127:** vlastnosti rovín videa a hlavnej, ktoré menia zloženie obrazu: `video:<…>/hlavna:<…>`, každá ako
    /// `zpos=<n>;alpha=<n>;blend=<n>;kod=<n>;rozsah=<n>` – len tie, ktoré rovina má (`-` = žiadna). Čísla podľa jadra
    /// (`drm_color_encoding`, `drm_color_range`, `DRM_MODE_BLEND_*`). Do riadku denníka raz za film.
    pub fn vlastnosti_rovin(&self) -> String {
        let popis = |p: Option<u32>| -> String {
            let Some(m) = p.and_then(|p| self.vlastnosti(p, OBJ_PLANE).ok()) else { return "-".into() };
            let casti: Vec<String> = [
                ("zpos", "zpos"),
                ("alpha", "alpha"),
                ("pixel blend mode", "blend"),
                ("COLOR_ENCODING", "kod"),
                ("COLOR_RANGE", "rozsah"),
            ]
            .iter()
            .filter_map(|&(meno, kratko)| m.get(meno).map(|v| format!("{kratko}={}", v.1)))
            .collect();
            if casti.is_empty() { "-".into() } else { casti.join(";") }
        };
        format!("video:{}/hlavna:{}", popis(self.video), popis(Some(self.rovina)))
    }

    /// A20 (prosba D): OSD nad videom je možné – video beží a karta má prekryvnú rovinu ARGB alebo hlavnú rovinu
    /// s ARGB8888. Či je rovina naozaj nad videom, zistí až `zobraz_osd` (skúška nanečisto podľa `zpos`).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn osd_mozne(&self) -> bool {
        self.video_zapnute && (!self.osd_kandidati.is_empty() || self.formaty.contains(&ARGB8888))
    }

    /// A20: zobrazí obraz OSD (ARGB8888 s predvynásobenou priehľadnosťou, riadok `sirka * 4` B) nad videom.
    /// Prvé volanie vytvorí buffer a vyberie rovinu (prekryvnú alebo hlavnú so `zpos` nad videom); ďalšie
    /// prepíšu len obdĺžnik `zmena` (x, y, šírka, výška) priamo v pamäti obrazu – bez atómového nastavenia.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn zobraz_osd(
        &mut self,
        argb: &[u8],
        sirka: u32,
        vyska: u32,
        zmena: (u32, u32, u32, u32),
    ) -> io::Result<()> {
        if argb.len() < (sirka as usize) * (vyska as usize) * 4 {
            return Err(io::Error::other("OSD: obraz je kratší ako šírka × výška × 4"));
        }
        let treba_novy = self.osd.as_ref().is_none_or(|o| o.buffer.sirka != sirka || o.buffer.vyska != vyska);
        // H325: v režime HDR jas rozhrania podľa krivky výstupu (inak by biela titulkov bola najvyšší jas TV)
        let tabulka = self.tabulka_osd();
        if treba_novy {
            self.skry_osd()?;
            if let Some(o) = self.osd.take() {
                self.zrus_buffer(o.buffer);
            }
            let k = Kreslenie { sirka, vyska, bitov: 32 };
            let mut buffer = self.novy_buffer_f(k, ARGB8888)?;
            kopiruj_obdlznik(argb, sirka, &mut buffer, (0, 0, sirka, vyska), tabulka.as_ref());
            let Some(rovina) = self.vyber_rovinu_osd(&buffer)? else {
                self.zrus_buffer(buffer);
                return Err(io::Error::other("OSD: karta nemá rovinu ARGB nad videom"));
            };
            self.uplatni_s(std::slice::from_ref(&rovina), 0)?;
            let mut riadky = vec![false; vyska as usize];
            obsad_riadky(&mut riadky, argb, sirka, 0, vyska);
            self.osd = Some(Osd {
                buffer,
                rovina,
                zapnute: true,
                riadky,
                pas: None,
                pas_nejde: !pas_osd_povoleny(),
            });
            self.uprav_pas_osd();
            return Ok(());
        }
        let o = self.osd.as_mut().expect("OSD buffer");
        kopiruj_obdlznik(argb, sirka, &mut o.buffer, zmena, tabulka.as_ref());
        obsad_riadky(&mut o.riadky, argb, sirka, zmena.1, zmena.1.saturating_add(zmena.3));
        if !o.zapnute {
            // H300: pri zapnutí celá rovina (ako pri prvom zobrazení); pás hneď potom
            let r = o.rovina.clone();
            o.zapnute = true;
            o.pas = None;
            self.uplatni_s(&[r], 0)?;
        } else {
            let snimka = o.buffer.snimka;
            self.oznam_zmenu(snimka, zmena);
        }
        self.uprav_pas_osd();
        Ok(())
    }

    /// **H300:** rovina OSD len ako pás okolo viditeľného obsahu (titulky, panel) – obvod roviny číta len okno
    /// roviny (napr. 2 riadky titulkov ~150 riadkov namiesto 1080). Pás sa vyskúša nanečisto; keď ho ovládač
    /// neprijme (meson-drm: hlavná rovina musí pokryť celú obrazovku – `can_position = false`), ostáva celá rovina
    /// ako doteraz a pás sa do konca procesu neskúša. Chyba nastavenia film nezastaví.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    fn uprav_pas_osd(&mut self) {
        let Some(m) = self.rezim.map(|r| self.rezimy[r]) else { return };
        let Some(o) = self.osd.as_ref().filter(|o| o.zapnute && !o.pas_nejde) else { return };
        let novy = pas_osd(&o.riadky, m.vdisplay as u32);
        if !zmenit_pas(o.pas, novy) {
            return;
        }
        let nastavenie = rovina_s_pasom(&o.rovina, novy, o.buffer.vyska, m.vdisplay as u32);
        let prvy = o.pas.is_none() && novy.is_some();
        if novy.is_some() && !self.vyskusaj(std::slice::from_ref(&nastavenie)) {
            println!(
                "FILM_OSD pas=odmietnuty ovladac={} – rovina OSD celá ako doteraz (H300)",
                self.ovladac().unwrap_or_else(|| "?".into())
            );
            if let Some(o) = self.osd.as_mut() {
                o.pas_nejde = true;
            }
            return;
        }
        match self.uplatni_s(&[nastavenie], 0) {
            Ok(()) => {
                if let Some(o) = self.osd.as_mut() {
                    o.pas = novy.map(|p| p.src);
                }
                if prvy && let Some(p) = novy {
                    println!(
                        "FILM_OSD pas=ano riadky={}+{} z {} rezim_riadky={}+{} z {} (H300)",
                        p.src.0,
                        p.src.1,
                        o_vyska(&self.osd),
                        p.crtc.0,
                        p.crtc.1,
                        m.vdisplay
                    );
                }
            }
            Err(e) => {
                println!("FILM_OSD pas=chyba {e} – rovina OSD celá ako doteraz (H300)");
                if let Some(o) = self.osd.as_mut() {
                    o.pas_nejde = true;
                }
            }
        }
    }

    /// A20: schová OSD – prekryvnú rovinu vypne, hlavnú vráti pod video (vypnutá alebo priehľadná).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn skry_osd(&mut self) -> io::Result<()> {
        let Some(o) = self.osd.as_ref().filter(|o| o.zapnute) else { return Ok(()) };
        let (rovina, _) = &o.rovina;
        let rovina = *rovina;
        let vlastnosti = self.vlastnosti(rovina, OBJ_PLANE)?;
        let id = |n: &str| vlastnosti.get(n).map(|v| v.0);
        let (Some(fb), Some(crtc)) = (id("FB_ID"), id("CRTC_ID")) else {
            return Err(io::Error::other("OSD: rovine chýba FB_ID alebo CRTC_ID"));
        };
        let vypnuta = (rovina, vec![(fb, 0), (crtc, 0)]);
        if rovina == self.rovina && self.zmensi_hlavnu_rovinu() {
            // H136: OSD na hlavnej rovine – namiesto vypnutia malý priehľadný buffer (jedno nastavenie ako doteraz;
            // vypnutá rovina G12A/SM1 by podľa hypotézy čítala celé OSD ďalej – pozri `zmensi_hlavnu_rovinu`).
            // H141 (nález H140 d3): pri videu je hlavná rovina odteraz priehľadná (riadok `FILM_SPANOK hlavna=`)
            if self.video_zapnute {
                self.hlavna_pri_videu = "priehladna";
            }
        } else if rovina != self.rovina || self.vyskusaj(std::slice::from_ref(&vypnuta)) {
            self.uplatni_s(&[vypnuta], 0)?;
        } else if let (Some(p), Some(m)) = (self.priehladny.as_ref(), self.rezim.map(|r| self.rezimy[r])) {
            self.uplatni_s(&[(rovina, self.rovina_s(p, &m))], 0)?;
        } else if let Some(o) = self.osd.as_mut() {
            // hlavná rovina sa vypnúť nedá a priehľadný buffer nie je – OSD sa vymaže (alfa 0)
            o.buffer.mapa.bajty().fill(0);
        }
        if let Some(o) = self.osd.as_mut() {
            o.zapnute = false;
        }
        Ok(())
    }

    /// **H136 – malá hlavná rovina namiesto veľkého OSD:** ovládač meson-drm pri vypnutí hlavnej roviny na G12A/SM1
    /// len odpojí OSD1 od zmiešania (`meson_plane_atomic_disable`: bit `VIU_OSD1_POSTBLD_SRC_OSD1` v
    /// `OSD1_BLEND_SRC_CTRL`); povolenie bloku OSD1 vo `VIU_OSD1_CTRL_STAT` a okno buffra ostávajú z posledného
    /// nastavenia → obvod OSD pravdepodobne číta posledný buffer ďalej (hypotéza – skryté OSD 1920 × 1080 ARGB pri
    /// 50 Hz ≈ 415 MB/s). Preto malý priehľadný buffer (štvrtina režimu, ARGB8888, roztiahnutý – ten istý ako
    /// „priehľadná“ hlavná rovina pri videu): obvod číta ~0,5 MB na obnovenie namiesto 8,3 MB. Nastavenie čaká na
    /// uplatnenie (registre OSD zapíše prerušenie pri obnovení). `false` = nedá sa (bez ARGB8888, skúška nanečisto
    /// zlyhala, chyba) – volajúci rovinu vypne ako doteraz.
    fn zmensi_hlavnu_rovinu(&mut self) -> bool {
        let Some(m) = self.rezim.map(|r| self.rezimy[r]) else { return false };
        if self.priehladny.is_none() && self.formaty.contains(&ARGB8888) {
            let k = Kreslenie {
                sirka: (m.hdisplay as u32).div_ceil(4),
                vyska: (m.vdisplay as u32).div_ceil(4),
                bitov: 32,
            };
            self.priehladny = self.novy_buffer_f(k, ARGB8888).ok();
        }
        let Some(p) = self.priehladny.as_ref() else { return false };
        let mala = (self.rovina, self.rovina_s(p, &m));
        self.vyskusaj(std::slice::from_ref(&mala)) && self.uplatni_s(&[mala], 0).is_ok()
    }

    /// Rovina pre OSD: prekryvné roviny ARGB, potom hlavná – každá so `zpos` nad videom (skúška nanečisto).
    #[allow(dead_code)]
    fn vyber_rovinu_osd(&self, b: &Buffer) -> io::Result<Option<NastavenieRoviny>> {
        let m = self.rezimy[self.rezim.ok_or_else(|| io::Error::other("režim nie je nastavený"))?];
        let zpos =
            |p: u32| -> Option<(u32, u64)> { self.vlastnosti(p, OBJ_PLANE).ok()?.get("zpos").copied() };
        let video_z = self.video.and_then(zpos).map(|v| v.1);
        let mut kandidati: Vec<(u32, Option<u64>, bool)> =
            self.osd_kandidati.iter().map(|&p| (p, zpos(p).map(|v| v.1), false)).collect();
        if self.formaty.contains(&ARGB8888) {
            kandidati.push((self.rovina, zpos(self.rovina).map(|v| v.1), true));
        }
        for (p, nastav_z) in poradie_osd(video_z, &kandidati) {
            let v = self.vlastnosti(p, OBJ_PLANE)?;
            let id = |n: &str| v.get(n).map(|x| x.0);
            let mut zmeny = Vec::new();
            for (n, h) in [
                ("FB_ID", b.snimka as u64),
                ("CRTC_ID", self.crtc as u64),
                ("SRC_X", 0),
                ("SRC_Y", 0),
                ("SRC_W", (b.sirka as u64) << 16),
                ("SRC_H", (b.vyska as u64) << 16),
                ("CRTC_X", 0),
                ("CRTC_Y", 0),
                ("CRTC_W", m.hdisplay as u64),
                ("CRTC_H", m.vdisplay as u64),
            ] {
                match id(n) {
                    Some(i) => zmeny.push((i, h)),
                    None => continue,
                }
            }
            if zmeny.len() != 10 {
                continue;
            }
            if let (Some(z), Some(i)) = (nastav_z, id("zpos")) {
                zmeny.push((i, z));
            }
            let pokus = (p, zmeny);
            if self.vyskusaj(std::slice::from_ref(&pokus)) {
                return Ok(Some(pokus));
            }
        }
        Ok(None)
    }

    /// Oznámi ovládaču zmenený obdĺžnik buffera (DIRTYFB) – ovládače s vlastnou kópiou obrazu ho potrebujú,
    /// ostatné ho ignorujú; chyba sa nehlási.
    #[allow(dead_code)]
    fn oznam_zmenu(&self, snimka: u32, (x, y, w, h): (u32, u32, u32, u32)) {
        let mut obdlznik = [ObdlznikZmeny {
            x1: x.min(u16::MAX as u32) as u16,
            y1: y.min(u16::MAX as u32) as u16,
            x2: (x + w).min(u16::MAX as u32) as u16,
            y2: (y + h).min(u16::MAX as u32) as u16,
        }];
        let mut z = ZmenaSnimky {
            fb_id: snimka,
            flags: 0,
            color: 0,
            num_clips: 1,
            clips_ptr: sys::adresa(&mut obdlznik),
        };
        let _ = sys::ioctl_struct(self.fd(), DIRTYFB, &mut z);
    }

    /// Vypne rovinu videa (koniec filmu) – snímky sa potom dajú zrušiť.
    pub fn vypni_video(&mut self) -> io::Result<()> {
        let (Some(v), Some(video)) = (self.ids_videa, self.video) else { return Ok(()) };
        self.cudzia_od = None;
        self.video_zapnute = false;
        self.video_docasne_vypnute = false;
        self.video_fb = None;
        let r = self.uplatni_s(&[(video, vec![(v.fb_id, 0), (v.crtc_id, 0)])], 0);
        // H122: rovina je vypnutá (nastavenie čakalo na jadro) – držanú snímku už obvod obrazu nečíta
        self.pust_drzanu();
        r
    }

    /// **H122 – prepnutie stanice bez čiernej:** snímka `s` (posledná zobrazená snímka končiacej stanice) ostane
    /// na rovine videa aj po zatvorení dekodéra (buffer drží karta – dmabuf), kým ďalšia stanica neukáže prvú
    /// snímku ([`Kms::zobraz_snimku`] – celá rovina znova, potom sa `s` zruší po prepnutí v [`Kms::udalosti`]).
    /// Najprv sa počká na rozpracované prepnutie (nastavenie bez `ATOMIC_NONBLOCK` s tou istou snímkou) a staré
    /// udalosti sa prečítajú – ďalšia stanica ich nesmie brať ako prepnutie svojej snímky. `s` musí byť snímka na
    /// rovine ([`Kms::zobrazena_snimka`]); inak (alebo pri chybe) sa rovina vypne a `s` zruší.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn drz_snimku(&mut self, s: SnimkaKms) {
        self.pust_drzanu();
        let ok = match (self.ids_videa, self.video) {
            (Some(v), Some(video)) if self.zobrazena_snimka() == Some(s.fb) => {
                self.uplatni_s(&[(video, vec![(v.fb_id, s.fb as u64)])], 0).is_ok()
            }
            _ => false,
        };
        if !ok {
            let _ = self.vypni_video();
            self.zrus_snimku(s);
            return;
        }
        // udalosti pred držaním (prepnutie poslednej snímky) – prečítať, nech ich ďalšia stanica neberie za svoje
        const POLLIN_KARTY: i16 = 1;
        while sys::cakaj_na_viac(&[(self.fd_udalosti(), POLLIN_KARTY)], 0)
            .is_ok_and(|r| r[0] & POLLIN_KARTY != 0)
        {
            if self.udalosti().is_err() {
                break;
            }
        }
        self.drzana = Some((s, Instant::now(), false));
        self.drzana_hotovo = None;
        self.drzana_lehota_od = None;
    }

    /// **H141 (nález H140):** ako [`Kms::drz_snimku`] pre kópiu snímky z pauzy (spiaci dekodér, H136 – rovina videa
    /// ukazuje [`SnimkaVPamati`], nie buffer dekodéra). Reštart prehrávača (`PONECHAJ_OBRAZ` – S3 iná zvuková stopa,
    /// titulky, nový plán HLS) alebo prepnutie stanice po spánku dekodéra predtým hľadal zobrazenú snímku len medzi
    /// snímkami dekodéra → nenašiel → čierna 1–4 s, kým nový prehrávač neukázal prvú. Teraz kópia ostane ako snímka
    /// dekodéra: mapovanie preč, framebuffer a rukoväť hlúpeho buffra prevezme držanie ([`SnimkaVPamati::na_snimku_kms`])
    /// – zrušenie RMFB + GEM_CLOSE, pri konci procesu po `PONECHAJ_OBRAZ` CLOSEFB + GEM_CLOSE ([`Kms::odovzdaj_snimku`],
    /// ako čierny buffer v `Drop`). Lehota držania (H131, 3 s; H135 – v pauze stojí lehota cudzej snímky v ďalšom
    /// prehrávači) platí pre kópiu rovnako. `k` musí byť z tejto karty a na rovine ([`Kms::zobrazena_snimka`]).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn drz_kopiu(&mut self, k: SnimkaVPamati) {
        self.drz_snimku(k.na_snimku_kms());
    }

    /// H122: snímka na rovine videa (posledná poslaná `zobraz_snimku`; `None` = rovina vypnutá).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn zobrazena_snimka(&self) -> Option<u32> {
        self.video_fb.filter(|_| self.video_zapnute && !self.video_docasne_vypnute)
    }

    /// **H171 (čistý začiatok stanice):** nová stanica dáva zatiaľ len sivé snímky dekodéra (prehrávač ich skrýva –
    /// `zaciatok_obrazu::CistyZaciatok`) – lehota držanej snímky predošlej stanice ([`LEHOTA_DRZANIA`]) beží znova
    /// od `teraz`, aby namiesto sivej nebola čierna. Celkový čas stráži volajúci (`NAJDLHSIE_SIVE`). Bez držanej
    /// snímky (alebo už nahradenej) nič.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn predlz_drzanie(&mut self, teraz: Instant) {
        if self.drzana.as_ref().is_some_and(|d| !d.2) {
            self.drzana_lehota_od = Some(teraz);
        }
    }

    /// **H176 D1, d5:** rovina videa ukazuje nenahradenú snímku predošlej stanice (`drz_snimku` a tento prehrávač
    /// ešte neukázal vlastnú) – čistý začiatok smie skrývať sivé snímky a upratanie stanice ju nesmie vypnúť.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn drzi_predoslu(&self) -> bool {
        self.drzana.as_ref().is_some_and(|d| !d.2)
    }

    /// H122: držaná snímka predošlej stanice sa práve uvoľnila po prvej snímke ďalšej – ako dlho bola na obrazovke
    /// (raz; ďalšie volanie `None`).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn drzana_nahradena(&mut self) -> Option<Duration> {
        self.drzana_hotovo.take()
    }

    /// **H131 (nález H129 D3):** lehota držania cudzej snímky ([`LEHOTA_DRZANIA`]) – snímka predošlej stanice
    /// (IPTV v tom istom procese, aj počas otvárania ďalšej) alebo predošlého prehrávača (`PONECHAJ_OBRAZ`), kým
    /// tento prehrávač neukáže vlastnú. Po lehote rovina videa preč (čierna) a riadok denníka `FILM_DRZANIE`;
    /// inak `None`. Volá sa v existujúcich kolách čakania (slučka prehrávača, čakanie na otvorenie stanice) – len
    /// porovnanie času, žiadne volanie jadra, kým lehota neuplynie. H135 (nález H134 d5): `pauza` = prehrávač je
    /// v pauze – lehota cudzej snímky predošlého prehrávača vtedy stojí ([`lehota_s_pauzou`]).
    pub fn lehota_drzania(&mut self, teraz: Instant, pauza: bool) -> Option<String> {
        if self.video_zapnute && self.drzana.is_none() {
            // vlastná snímka je na obrazovke – cudzia už nie
            self.cudzia_od = None;
        }
        let (cudzia_od, pauza_od, porovnat) =
            lehota_s_pauzou(self.cudzia_od, self.cudzia_pauza_od, pauza, teraz);
        self.cudzia_od = cudzia_od;
        self.cudzia_pauza_od = pauza_od;
        // H171: po predĺžení (sivé snímky novej stanice) lehota od predĺženia
        let drzana = self.drzana.as_ref().map(|d| (self.drzana_lehota_od.unwrap_or(d.1).max(d.1), d.2));
        let (druh, t) = vyprsane_drzanie(drzana, porovnat, self.video_zapnute, teraz)?;
        let vypnute = self.vypni_video().is_ok();
        self.cudzia_od = None;
        self.cudzia_pauza_od = None;
        Some(format!(
            "FILM_DRZANIE vyprsalo druh={druh} ms={} vypnute={}",
            t.as_millis(),
            if vypnute { "ano" } else { "nie" }
        ))
    }

    /// **H131 (nález H129 D3):** prehrávač len so zvukom po filme s obrazom (`PONECHAJ_OBRAZ`): rovina videa
    /// ukazuje snímku predošlého prehrávača a tento ju nikdy nenahradí – vypne ju (čierna). `true` = bola a vypla sa.
    pub fn vypni_cudziu_snimku(&mut self) -> bool {
        if self.video_zapnute || self.drzana.is_some() || !self.cudzia_snimka_videa() {
            return false;
        }
        let Some(v) = self.video else { return false };
        let zmeny: Vec<_> = self.vypnutie_roviny(v).into_iter().collect();
        !zmeny.is_empty() && self.uplatni(&zmeny, false).is_ok()
    }

    /// H122: rovina videa ukazuje snímku, ktorú tento proces nevytvoril (predošlý prehrávač ju nechal cez
    /// CLOSEFB po [`RIADOK_PONECHAJ_OBRAZ`]).
    fn cudzia_snimka_videa(&self) -> bool {
        let Some(v) = self.video else { return false };
        let mut g = Rovina { plane_id: v, ..Rovina::default() };
        sys::ioctl_struct(self.fd(), GETPLANE, &mut g).is_ok() && g.fb_id != 0 && g.crtc_id == self.crtc
    }

    /// **H122:** pri zatvorení karty po [`RIADOK_PONECHAJ_OBRAZ`]: držaná snímka ostane na rovine videa (CLOSEFB –
    /// zatvorenie karty ju neodstráni, buffer dekodéra drží karta), hlavná rovina (a OSD) preč – vypnutá, inak
    /// priehľadný buffer (tiež CLOSEFB). `false` = nedá sa (starší ovládač bez CLOSEFB, rovinu nedovolí) – potom
    /// čierna ako doteraz (H38).
    fn odovzdaj_snimku(&mut self) -> bool {
        let Some(fb) = self.drzana.as_ref().map(|d| d.0.fb) else { return false };
        let mut ostatne = Vec::new();
        if let Some(o) = self.osd.as_ref()
            && o.rovina.0 != self.rovina
            && Some(o.rovina.0) != self.video
        {
            ostatne.extend(self.vypnutie_roviny(o.rovina.0));
        }
        // H136: viditeľné OSD na hlavnej rovine – pred vypnutím malý priehľadný buffer (`zmensi_hlavnu_rovinu`)
        if self.osd.as_ref().is_some_and(|o| o.zapnute && o.rovina.0 == self.rovina) {
            let _ = self.zmensi_hlavnu_rovinu();
        }
        let mut bez_hlavnej = ostatne.clone();
        bez_hlavnej.extend(self.vypnutie_roviny(self.rovina));
        let ok = self.uplatni(&bez_hlavnej, false).is_ok()
            || match (self.priehladny.as_ref(), self.rezim) {
                (Some(p), Some(i)) => {
                    let m = self.rezimy[i];
                    ostatne.push((self.rovina, self.rovina_s(p, &m)));
                    let snimka = p.snimka;
                    self.uplatni(&ostatne, false).is_ok()
                        && sys::ioctl_struct(self.fd(), CLOSEFB, &mut ZatvorSnimku { fb_id: snimka, pad: 0 })
                            .is_ok()
                }
                _ => false,
            };
        if !ok || sys::ioctl_struct(self.fd(), CLOSEFB, &mut ZatvorSnimku { fb_id: fb, pad: 0 }).is_err() {
            return false;
        }
        // snímku drží rovina – len rukoväte tohto procesu preč
        if let Some((s, _, _)) = self.drzana.take() {
            self.zavri_rukovate(&s.rukovate);
        }
        true
    }

    /// H122: zruší držanú snímku (rovina ju už nečíta).
    fn pust_drzanu(&mut self) {
        if let Some((s, _, _)) = self.drzana.take() {
            self.zrus_snimku(s);
        }
    }

    /// H74: dočasne vypne len rovinu videa (posun pri meson-vdec: všetky snímky musia späť do dekodéra) – čaká,
    /// kým jadro nastavenie uplatní (bez `ATOMIC_NONBLOCK`; prípadné prebiehajúce prepnutie sa dokončí skôr), takže
    /// po návrate obvod obrazu žiadnu snímku dekodéra nečíta. Hlavná rovina (OSD nad videom) ostáva; ďalšia
    /// `zobraz_snimku` zapne rovinu videa celú.
    pub fn docasne_vypni_video(&mut self) -> io::Result<()> {
        let (Some(v), Some(video)) = (self.ids_videa, self.video) else { return Ok(()) };
        // H131 (nález H129 D3): vlastnú snímku ešte neukázal, ale rovina ukazuje cudziu (predošlý prehrávač) –
        // reštart dekodéra (posun, strážca obrazu) ju vypne; inak by ostala zamrznutá so zvukom
        if !self.video_zapnute && self.cudzia_od.is_some() {
            return self.vypni_video();
        }
        if !self.video_zapnute || self.video_docasne_vypnute {
            return Ok(());
        }
        self.uplatni_s(&[(video, vec![(v.fb_id, 0), (v.crtc_id, 0)])], 0)?;
        self.video_docasne_vypnute = true;
        self.pust_drzanu();
        Ok(())
    }

    /// **H136 – kópia snímky v pauze:** rovina videa ukáže snímku `fb` (rovnaký rozmer ako zobrazená – zdroj a cieľ
    /// sa nemenia) a **počká**, kým ju jadro uplatní (bez `ATOMIC_NONBLOCK`, bez udalosti) – po návrate obvod obrazu
    /// predošlú snímku dekodéra už nečíta a dekodér ju smie dostať späť. Len keď rovina videa práve ukazuje vlastnú
    /// snímku (nie dočasne vypnutá, nie držaná snímka predošlej stanice); inak chyba a nič sa nemení.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn zobraz_snimku_hned(&mut self, fb: u32) -> io::Result<()> {
        let (Some(v), Some(video)) = (self.ids_videa, self.video) else {
            return Err(io::Error::other("karta nemá rovinu videa"));
        };
        if !self.video_zapnute || self.video_docasne_vypnute || self.drzana.is_some() {
            return Err(io::Error::other("rovina videa neukazuje vlastnú snímku"));
        }
        self.uplatni_s(&[(video, vec![(v.fb_id, fb as u64)])], 0)?;
        self.video_fb = Some(fb);
        Ok(())
    }

    /// Požiada o udalosť pri najbližšom obnovení displeja (keď sa snímka nemení, iné hodiny prehrávanie nemá).
    pub fn cakaj_na_obnovu(&self) -> io::Result<()> {
        let typ =
            VBLANK_RELATIVE | VBLANK_EVENT | ((self.pipe << VBLANK_HIGH_CRTC_SHIFT) & VBLANK_HIGH_CRTC_MASK);
        let mut c = CakanieObnovy { typ, poradie: 1, ..CakanieObnovy::default() };
        sys::ioctl_struct(self.fd(), WAIT_VBLANK, &mut c)
    }

    /// **H497:** počká na začiatok obnovenia displeja (zatmenie), najviac `ms`; `false` = neprišlo.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn cakaj_zatmenie(&mut self, ms: u64) -> io::Result<bool> {
        self.cakaj_na_obnovu()?;
        if sys::cakaj_na_citanie(&[self.fd()], Some(ms))? != [true] {
            return Ok(false);
        }
        Ok(self.udalosti()?.iter().any(|u| !u.prepnutie))
    }

    /// Prečíta čakajúce udalosti (volať, keď poll hlási čítanie – inak by čítanie čakalo).
    pub fn udalosti(&mut self) -> io::Result<Vec<UdalostObrazu>> {
        use std::io::Read;
        let mut b = [0u8; 1024];
        let n = self.karta.read(&mut b)?;
        let u = rozober_udalosti(&b[..n]);
        // H122: prvá snímka ďalšej stanice je na obrazovke – držaná snímka predošlej preč
        if self.drzana.as_ref().is_some_and(|d| d.2) && u.iter().any(|x| x.prepnutie) {
            self.drzana_hotovo = self.drzana.as_ref().map(|d| d.1.elapsed());
            self.pust_drzanu();
        }
        Ok(u)
    }

    fn vyskusaj(&self, zmeny: &[(u32, Vec<(u32, u64)>)]) -> bool {
        self.atomicky(zmeny, ATOMIC_TEST_ONLY).is_ok()
    }

    /// Atómové nastavenie bez skúšky nanečisto (snímky videa – skúša sa len prvá).
    fn uplatni_s(&self, zmeny: &[(u32, Vec<(u32, u64)>)], priznaky: u32) -> io::Result<()> {
        self.atomicky(zmeny, priznaky)
    }

    fn atomicky(&self, zmeny: &[(u32, Vec<(u32, u64)>)], priznaky: u32) -> io::Result<()> {
        let mut objekty: Vec<u32> = zmeny.iter().map(|z| z.0).collect();
        let mut pocty: Vec<u32> = zmeny.iter().map(|z| z.1.len() as u32).collect();
        let mut ids: Vec<u32> = zmeny.iter().flat_map(|z| z.1.iter().map(|v| v.0)).collect();
        let mut hodnoty: Vec<u64> = zmeny.iter().flat_map(|z| z.1.iter().map(|v| v.1)).collect();
        let mut a = Atomicky {
            flags: priznaky,
            count_objs: objekty.len() as u32,
            objs_ptr: sys::adresa(&mut objekty),
            count_props_ptr: sys::adresa(&mut pocty),
            props_ptr: sys::adresa(&mut ids),
            prop_values_ptr: sys::adresa(&mut hodnoty),
            reserved: 0,
            user_data: 0,
        };
        sys::ioctl_struct(self.fd(), ATOMIC, &mut a)
    }
}

impl Drop for Kms {
    fn drop(&mut self) {
        // H38 (vlastník 6. 12. 2026, 02 X96: pred filmom S3 krátko text konzoly Linuxu): najprv čierna na
        // obrazovke – RMFB snímky, ktorá je na obrazovke, by vypol CRTC (televízor stratí signál) a zatvorenie
        // karty posledným procesom by vrátilo konzolu jadra (fbdev) so starým textom; to druhé zabráni strážca
        // karty správcu systému (`otvor_strazcu`)
        // H122: držaná snímka – po PONECHAJ_OBRAZ ostane na obrazovke pre ďalší prehrávač; inak najprv rovina videa
        // preč (čaká na jadro), potom snímka a čierna ako doteraz
        // H309: film HDR10 / HLG skončil – metadáta HDR preč (Domov v režime HDR by mal zlé farby a jas); pri
        // odovzdaní snímky ďalšiemu prehrávaču toho istého filmu (H122) ostávajú
        if self.hdr_blob != 0 && !ponechat_obraz() {
            let _ = self.nastav_hdr(None);
        }
        let odovzdana = self.drzana.is_some() && ponechat_obraz() && self.odovzdaj_snimku();
        if self.drzana.is_some() {
            let _ = self.vypni_video();
        }
        // H378: obraz hlavnej roviny ostáva (zatvor_s_obrazom) – nijaká čierna, ďalší proces ho len vymení
        let ponechana =
            if odovzdana || self.ponechana_hlavna.is_some() { None } else { self.odovzdaj_ciernu() };
        if let Some(o) = self.osd.take() {
            self.zrus_buffer(o.buffer);
        }
        if let Some(b) = self.priehladny.take() {
            self.zrus_buffer(b);
        }
        // H145: buffer šetriča – po čiernej (rovina ho už neukazuje) ako buffer Domova
        if let Some(b) = self.setric.take() {
            self.zrus_buffer(b);
        }
        if let Some(b) = self.buffer.take() {
            if Some(b.snimka) == self.ponechana_hlavna {
                // H378: snímka zatvorená cez CLOSEFB ostáva na rovine – len pamäť a rukoväť (buffer drží snímka)
                let rukovat = b.rukovat;
                drop(b.mapa);
                let _ = sys::ioctl_struct(self.fd(), DESTROY_DUMB, &mut Rukovat { handle: rukovat });
            } else {
                self.zrus_buffer(b);
            }
        }
        if let Some(b) = self.cierny.take() {
            if Some(b.snimka) == ponechana {
                // snímka zatvorená cez CLOSEFB ostáva na rovine – zatvorí sa len pamäť a rukoväť (buffer drží snímka)
                let rukovat = b.rukovat;
                drop(b.mapa);
                let _ = sys::ioctl_struct(self.fd(), DESTROY_DUMB, &mut Rukovat { handle: rukovat });
            } else {
                self.zrus_buffer(b);
            }
        }
    }
}

/// A20: OSD na rovine – buffer ARGB8888, nastavenie roviny (id, vlastnosti) a či je zapnutá.
struct Osd {
    buffer: Buffer,
    rovina: NastavenieRoviny,
    zapnute: bool,
    /// H300: ktoré riadky obrazu OSD majú niečo viditeľné (alfa > 0)
    riadky: Vec<bool>,
    /// H300: rovina práve ako pás (riadky buffra od, počet), `None` = celá
    pas: Option<(u32, u32)>,
    /// H300: ovládač pás neprijal (meson-drm: hlavná rovina musí pokryť celú obrazovku) alebo `osd_pas=nie`
    pas_nejde: bool,
}

/// **H300 – rovina OSD a titulkov len ako pás.** Okraj (riadky) nad a pod viditeľným obsahom a zarovnanie pásu.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const PAS_OKRAJ: u32 = 8;
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const PAS_ZAROVNANIE: u32 = 8;

/// Pás roviny OSD: riadky buffra `(src_y, src_h)` a riadky režimu TV `(crtc_y, crtc_h)`.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PasOsd {
    pub src: (u32, u32),
    pub crtc: (u32, u32),
}

/// **H300:** pás roviny OSD z obsadených riadkov buffra (`riadky[r]` = riadok má viditeľný bod) a výšky režimu TV
/// `rezim_v` (pás sa zobrazí v rovnakom pomere ako celá rovina – buffer výšky `riadky.len()` na celú výšku režimu;
/// nič napevno, platí pre každý režim). `None` = celá rovina: nič viditeľné alebo pás by bol aspoň 3/4 výšky.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn pas_osd(riadky: &[bool], rezim_v: u32) -> Option<PasOsd> {
    let vyska = riadky.len() as u32;
    let prvy = riadky.iter().position(|&r| r)? as u32;
    let posledny = riadky.iter().rposition(|&r| r)? as u32;
    let od = prvy.saturating_sub(PAS_OKRAJ) / PAS_ZAROVNANIE * PAS_ZAROVNANIE;
    let po = (posledny + 1 + PAS_OKRAJ).div_ceil(PAS_ZAROVNANIE).saturating_mul(PAS_ZAROVNANIE).min(vyska);
    if vyska == 0 || rezim_v == 0 || (po - od) * 4 >= vyska * 3 {
        return None;
    }
    let mapuj = |r: u32| (r as u64 * rezim_v as u64 / vyska as u64) as u32;
    let crtc_od = mapuj(od);
    let crtc_po = ((po as u64 * rezim_v as u64).div_ceil(vyska as u64) as u32).min(rezim_v);
    Some(PasOsd { src: (od, po - od), crtc: (crtc_od, crtc_po - crtc_od) })
}

/// **H300:** zmeniť pás? Rastie (nový obsah mimo pásu) vždy; zmenšuje sa až pri polovičnej výške (menej
/// nastavení roviny pri striedaní jedného a dvoch riadkov titulkov).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn zmenit_pas(teraz: Option<(u32, u32)>, novy: Option<PasOsd>) -> bool {
    match (teraz, novy.map(|p| p.src)) {
        (None, None) => false,
        (None, Some(_)) | (Some(_), None) => true,
        (Some((y, h)), Some((ny, nh))) => ny < y || ny + nh > y + h || nh * 2 <= h,
    }
}

/// H300: obsadené riadky (alfa > 0, bajt 3 bodu ARGB8888 little-endian) v riadkoch `od..po` obrazu `argb`.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
fn obsad_riadky(riadky: &mut [bool], argb: &[u8], sirka: u32, od: u32, po: u32) {
    let w = sirka as usize * 4;
    for r in od as usize..(po as usize).min(riadky.len()) {
        riadky[r] = argb.get(r * w..(r + 1) * w).is_some_and(|z| z.chunks_exact(4).any(|b| b[3] != 0));
    }
}

/// H300: nastavenie roviny OSD s pásom – vlastnosti v poradí z `vyber_rovinu_osd` (FB_ID, CRTC_ID, SRC_X, SRC_Y,
/// SRC_W, SRC_H, CRTC_X, CRTC_Y, CRTC_W, CRTC_H, zpos).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
fn rovina_s_pasom(
    r: &NastavenieRoviny,
    pas: Option<PasOsd>,
    buffer_v: u32,
    rezim_v: u32,
) -> NastavenieRoviny {
    let (src, crtc) = pas.map_or(((0, buffer_v), (0, rezim_v)), |p| (p.src, p.crtc));
    let mut v = r.1.clone();
    for (i, h) in
        [(3, (src.0 as u64) << 16), (5, (src.1 as u64) << 16), (7, crtc.0 as u64), (9, crtc.1 as u64)]
    {
        if let Some(x) = v.get_mut(i) {
            x.1 = h;
        }
    }
    (r.0, v)
}

/// H300: `osd_pas=nie` v SKLENIK.TXT vráti celú rovinu (raz za proces).
#[cfg(target_pointer_width = "64")]
fn pas_osd_povoleny() -> bool {
    static P: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *P.get_or_init(|| crate::tv_obrazovka::novinka_karty("osd_pas"))
}

#[cfg(not(target_pointer_width = "64"))]
#[allow(dead_code)]
fn pas_osd_povoleny() -> bool {
    false
}

/// H325: `hdr_osd=nie` v SKLENIK.TXT vráti rozhranie bez prevodu jasu pri výstupe HDR (raz za proces).
#[cfg(target_pointer_width = "64")]
fn jas_osd_povoleny() -> bool {
    static P: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *P.get_or_init(|| crate::tv_obrazovka::novinka_karty("hdr_osd"))
}

#[cfg(not(target_pointer_width = "64"))]
#[allow(dead_code)]
fn jas_osd_povoleny() -> bool {
    false
}

#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
fn o_vyska(o: &Option<Osd>) -> u32 {
    o.as_ref().map_or(0, |o| o.buffer.vyska)
}

/// Rovina a jej vlastnosti (id, hodnota) pre atómové nastavenie.
type NastavenieRoviny = (u32, Vec<(u32, u64)>);

/// `struct drm_clip_rect` (DIRTYFB).
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ObdlznikZmeny {
    x1: u16,
    y1: u16,
    x2: u16,
    y2: u16,
}

/// `struct drm_mode_fb_dirty_cmd`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ZmenaSnimky {
    fb_id: u32,
    flags: u32,
    color: u32,
    num_clips: u32,
    clips_ptr: u64,
}

const DIRTYFB: std::ffi::c_ulong = iowr(0xB1, size_of::<ZmenaSnimky>());

/// A20: poradie pokusov o rovinu OSD (rovina, `zpos` na nastavenie). Kandidáti: (rovina, jej `zpos`, hlavná?).
/// - známe `zpos` videa aj roviny: rovina už nad videom → bez zmeny, inak `zpos` = video + 1;
/// - neznáme `zpos`: prekryvná rovina sa skúsi bez zmeny, hlavná nie (Raspberry Pi ju má pod videom, Amlogic
///   nad ním – bez `zpos` sa to nedá zistiť).
fn poradie_osd(video_z: Option<u64>, kandidati: &[(u32, Option<u64>, bool)]) -> Vec<(u32, Option<u64>)> {
    let mut v = Vec::new();
    for &(p, z, hlavna) in kandidati {
        match (video_z, z) {
            (Some(vz), Some(z)) if z > vz => v.push((p, None)),
            (Some(vz), Some(_)) => v.push((p, Some(vz + 1))),
            _ if !hlavna => v.push((p, None)),
            _ => {}
        }
    }
    v
}

/// A20: skopíruje obdĺžnik (x, y, šírka, výška) z obrazu ARGB so šírkou `sirka` do buffera (riadok `b.riadok`);
/// obdĺžnik sa oreže na obraz aj buffer.
fn kopiruj_obdlznik(
    argb: &[u8],
    sirka: u32,
    b: &mut Buffer,
    zmena: (u32, u32, u32, u32),
    tabulka: Option<&[u8; 256]>,
) {
    let (riadok, bs, bv) = (b.riadok as usize, b.sirka, b.vyska);
    kopiruj_do(argb, sirka, b.mapa.bajty(), riadok, (bs, bv), zmena, tabulka);
}

fn kopiruj_do(
    argb: &[u8],
    sirka: u32,
    ciel: &mut [u8],
    riadok: usize,
    (bs, bv): (u32, u32),
    (x, y, w, h): (u32, u32, u32, u32),
    tabulka: Option<&[u8; 256]>,
) {
    let vyska = (argb.len() / (sirka as usize * 4).max(1)) as u32;
    let x2 = (x.saturating_add(w)).min(sirka).min(bs);
    let y2 = (y.saturating_add(h)).min(vyska).min(bv);
    if x >= x2 || y >= y2 {
        return;
    }
    let (od, po) = (x as usize * 4, x2 as usize * 4);
    for r in y as usize..y2 as usize {
        let z = r * sirka as usize * 4;
        let c = r * riadok;
        if c + po > ciel.len() {
            break;
        }
        match tabulka {
            None => ciel[c + od..c + po].copy_from_slice(&argb[z + od..z + po]),
            // H325: výstup HDR – každý viditeľný bod cez tabuľku jasu (priehľadné body sa len skopírujú)
            Some(t) => {
                for (von, bod) in
                    ciel[c + od..c + po].chunks_exact_mut(4).zip(argb[z + od..z + po].chunks_exact(4))
                {
                    von.copy_from_slice(&crate::hdr_vystup::bod_osd([bod[0], bod[1], bod[2], bod[3]], t));
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// H28 (žiadosť D) – snímka NV12 v pamäti obrazu pre softvérový dekodér HEVC (vlákno B, `orchidea-hevc-dekoder`)
// na krabičkách bez HEVC v hardvéri (03 RPi 3 B+ – vc4, neskôr 05 RPi 400). Dekodér zapíše snímku priamo do
// pamäte, ktorú číta obvod obrazu (CMA), a snímka ide na rovinu videa tou istou cestou ako dmabuf z dekodéra V4L2:
// `Kms::zobraz_snimku(fb, zdroj, ciel)`.
//
// Pamäť: jeden hlúpy buffer (DRM_IOCTL_MODE_CREATE_DUMB, bpp 8, výška × 3/2 – jas aj farba v jednom objekte GEM),
// z neho framebuffer NV12 s dvoma rovinami (DRM_IOCTL_MODE_ADDFB2: jas od posunu 0, farba od posunu krok × výška,
// obe s tým istým krokom), namapovaný cez DRM_IOCTL_MODE_MAP_DUMB + mmap. Zdroje (verejné hlavičky a zdrojové kódy
// jadra Linux, len prečítané – kód je vlastný):
// - include/uapi/drm/drm_mode.h (`struct drm_mode_create_dumb`, `drm_mode_map_dumb`, `drm_mode_fb_cmd2`) – jadro
//   samo vyplní `pitch` a `size`; žiadaný krok sa zadať nedá, preto sa zarovnáva šírka (pri bpp 8 = bajty riadka).
//   Hlavička píše, že hlúpe buffre sú určené na jednorovinné RGB; pri ovládačoch, kde je hlúpy buffer obyčajná
//   súvislá pamäť DMA/CMA (vc4, meson, vkms), sa NV12 z neho bežne zobrazuje – keby ho niektorý ovládač neprijal,
//   ADDFB2 vráti chybu a `snimka_nv12_v_pamati` ju ohlási (nič sa neskrýva).
// - drivers/gpu/drm/vc4/vc4_drv.c (`vc4_dumb_fixup_args`): pitch = šírka × bpp / 8, bez ďalšieho zarovnania;
//   vc4_plane.c pre lineárne NV12 krok nezarovnáva, posun farby berie z `offsets[1]`. RPi 5 (vc6, vc4_plane.c
//   `vc6_upm_size`) číta riadok po 32 B slovách – krok zarovnaný na 32 B je najvýhodnejší.
// - drivers/gpu/drm/meson/meson_drv.c (`meson_dumb_create`): „We need 64bytes aligned stride“ – S905X3 (X96, Odroid)
//   chce krok zarovnaný na 64 B; drivers/soc/amlogic/meson-canvas.c: adresa roviny v jednotkách 8 B.
// - drivers/gpu/drm/drm_framebuffer.c (`framebuffer_check`) a drm_gem_framebuffer_helper.c: rovina farby NV12 má
//   výšku ⌈výška / 2⌉, posun + (riadky − 1) × krok + šírka sa musí zmestiť do objektu.
// Zvolené bezpečné zarovnanie: **krok = násobok 64 B** (spĺňa meson, vc6 aj riadok vyrovnávacej pamäte Cortex-A53/A72),
// šírka a výška **párne** (farba NV12 je na každom druhom bode a riadku); začiatok farby = krok × párna výška je
// potom tiež násobkom 64 B.
//
// Teplo a rýchlosť: pamäť je CMA mapovaná bez vyrovnávacej pamäte procesora (write-combine) – zapisovať po riadkoch
// postupne, nikdy z nej nečítať (čítanie je mnohonásobne pomalšie; dekodér ju nesmie používať ako referenčnú snímku).
// ---------------------------------------------------------------------------------------------------------------

/// Zarovnanie kroku (bajty riadka) snímky NV12 v pamäti – meson_dumb_create chce 64 B, vc4 menej.
const ZAROVNANIE_KROKU_NV12: u32 = 64;
/// Najväčší rozmer snímky v pamäti (KMS bežne do 4096/8192 bodov; výpočty v u32 ostanú bez pretečenia).
const NAJVIAC_BODOV_NV12: u32 = 16384;

/// Rozloženie snímky NV12 v jednom hlúpom buffri: rozmer (párny), krok oboch rovín, posun roviny farby (UV)
/// a dĺžka, ktorú snímka zaberá (všetko v bajtoch).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RozlozenieNv12 {
    pub sirka: u32,
    pub vyska: u32,
    pub krok: u32,
    pub posun_uv: u32,
    pub dlzka: u32,
}

/// Žiadosť DRM_IOCTL_MODE_CREATE_DUMB pre snímku NV12 `sirka` × `vyska`: (šírka buffra, výška buffra, párna šírka,
/// párna výška). Šírka buffra = párna šírka zaokrúhlená na 64 (pri bpp 8 je to krok v bajtoch), výška buffra =
/// párna výška × 3/2 (jas + polovičná farba).
#[allow(dead_code)] // H28: rozhranie pre D – zapojí ho prehrávač so softvérovým dekodérom HEVC
fn ziadost_nv12(sirka: u32, vyska: u32) -> io::Result<(u32, u32, u32, u32)> {
    if sirka == 0 || vyska == 0 || sirka > NAJVIAC_BODOV_NV12 || vyska > NAJVIAC_BODOV_NV12 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("snímka NV12 v pamäti: rozmer {sirka}×{vyska} mimo 1–{NAJVIAC_BODOV_NV12}"),
        ));
    }
    let (w, h) = (sirka.next_multiple_of(2), vyska.next_multiple_of(2));
    Ok((w.next_multiple_of(ZAROVNANIE_KROKU_NV12), h / 2 * 3, w, h))
}

/// Rozloženie podľa toho, čo vrátil ovládač (`pitch`, `size` z CREATE_DUMB) pre párny rozmer `sirka` × `vyska`.
/// Chyba, keď krok nie je násobkom 64 B alebo je kratší ako riadok, alebo keď sa snímka do buffra nezmestí.
#[allow(dead_code)] // H28: rozhranie pre D
fn rozlozenie_nv12(sirka: u32, vyska: u32, pitch: u32, size: u64) -> io::Result<RozlozenieNv12> {
    if pitch < sirka || !pitch.is_multiple_of(ZAROVNANIE_KROKU_NV12) {
        return Err(io::Error::other(format!(
            "snímka NV12 v pamäti: ovládač dal krok {pitch} B (treba aspoň {sirka} B, násobok {ZAROVNANIE_KROKU_NV12} B)"
        )));
    }
    let posun_uv = pitch as u64 * vyska as u64;
    let dlzka = posun_uv + posun_uv / 2;
    if dlzka > size || dlzka > u32::MAX as u64 {
        return Err(io::Error::other(format!(
            "snímka NV12 v pamäti: treba {dlzka} B, ovládač dal buffer {size} B (krok {pitch} B)"
        )));
    }
    Ok(RozlozenieNv12 { sirka, vyska, krok: pitch, posun_uv: posun_uv as u32, dlzka: dlzka as u32 })
}

/// Snímka NV12 v pamäti obrazu (hlúpy buffer KMS) – softvérový dekodér do nej zapíše obraz, KMS ju zobrazí na
/// rovine videa tou istou cestou ako snímku dmabuf z hardvérového dekodéra.
///
/// Životný cyklus ako pri dmabuf (`SnimkaKms`): zapisovať len do snímky, ktorá **nie je na obrazovke ani
/// v prepínaní** (po `zobraz_snimku` je nahradená snímka voľná až po udalosti prepnutia z `Kms::udalosti`), preto
/// aspoň 3 snímky (na obrazovke, v prepínaní, v zápise). Na konci filmu najprv `Kms::vypni_video()`, potom snímky
/// zahodiť. `Drop` je bezpečný aj pre snímku na obrazovke: odmapuje pamäť, `RMFB` (jadro rovinu s touto snímkou
/// samo vypne – `drm_framebuffer_remove`) a `DESTROY_DUMB`; stav `Kms` však o tom nevie, preto potom
/// `vypni_video()` pred ďalším filmom. Snímka si drží vlastnú kópiu deskriptora karty (`dup`) – smie žiť aj
/// v inom vlákne (dekodér) a prežiť `Kms`.
///
/// Použitie (prehrávač D):
/// ```ignore
/// // pri zmene rozmeru videa: snímky v pamäti (CMA – 1080p ≈ 3,1 MB každá)
/// let mut snimky: Vec<SnimkaVPamati> =
///     (0..4).map(|_| obrazovka.snimka_nv12_v_pamati(w, h)).collect::<io::Result<_>>()?;
/// // dekódovaná snímka do voľnej snímky i (nie je na obrazovke ani v prepínaní)
/// let (y, krok_y, uv, krok_uv) = snimky[i].roviny();
/// obraz.zapis_nv12(y, krok_y, uv, krok_uv);
/// // zobrazenie – rovnako ako dmabuf
/// obrazovka.zobraz_snimku(snimky[i].fb(), (w, h), ciel)?;
/// // … udalosť prepnutia z obrazovka.udalosti() → predchádzajúca snímka je znova voľná
/// // koniec filmu
/// obrazovka.vypni_video()?;
/// drop(snimky);
/// ```
#[allow(dead_code)] // H28: rozhranie pre D
pub struct SnimkaVPamati {
    /// Kópia deskriptora karty (rukoväť GEM a framebuffer patria otvorenému súboru karty).
    karta: fs::File,
    fb: u32,
    rukovat: u32,
    /// Mapovanie celého buffra (Option – v `Drop` sa odmapuje ako prvé).
    mapa: Option<sys::Mapa>,
    rozlozenie: RozlozenieNv12,
}

impl std::fmt::Debug for SnimkaVPamati {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SnimkaVPamati")
            .field("fb", &self.fb)
            .field("rukovat", &self.rukovat)
            .field("rozlozenie", &self.rozlozenie)
            .finish()
    }
}

#[allow(dead_code)] // H28: rozhranie pre D
impl SnimkaVPamati {
    /// Číslo framebuffera pre `Kms::zobraz_snimku`.
    pub fn fb(&self) -> u32 {
        self.fb
    }

    /// Rozmer snímky (párny – nepárny rozmer videa sa zaokrúhli nahor; viditeľnú časť určí `zdroj` v
    /// `zobraz_snimku`).
    pub fn rozmer(&self) -> (u32, u32) {
        (self.rozlozenie.sirka, self.rozlozenie.vyska)
    }

    /// Rozloženie v pamäti (krok, posun farby, dĺžka).
    pub fn rozlozenie(&self) -> RozlozenieNv12 {
        self.rozlozenie
    }

    /// Roviny na zápis: (jas Y, krok Y, farba UV, krok UV) – presne argumenty `zapis_nv12`. Jas má krok × výška B,
    /// farba krok × výška / 2 B (páry U, V po bodoch).
    pub fn roviny(&mut self) -> (&mut [u8], usize, &mut [u8], usize) {
        let RozlozenieNv12 { posun_uv, dlzka, krok, .. } = self.rozlozenie;
        let bajty = match self.mapa.as_mut() {
            Some(m) => m.bajty(),
            None => &mut [],
        };
        let (y, uv) = bajty[..dlzka as usize].split_at_mut(posun_uv as usize);
        (y, krok as usize, uv, krok as usize)
    }

    /// Vyplní snímku čiernou (jas 16, farba 128 – obmedzený rozsah BT.601/BT.709). Nový buffer od jadra je nulový,
    /// čo je v NV12 zelená.
    pub fn vypln_ciernou(&mut self) {
        let (y, _, uv, _) = self.roviny();
        y.fill(16);
        uv.fill(128);
    }

    /// **H141 (nález H140):** framebuffer a rukoväť hlúpeho buffra ako [`SnimkaKms`] – snímka ostane na rovine videa
    /// ([`Kms::drz_kopiu`]); mapovanie a kópia deskriptora karty sa zatvoria, framebuffer ani buffer nie. Rukoväť
    /// patrí tomu istému otvorenému súboru karty (`dup`), takže ju zatvorí `GEM_CLOSE` cez `Kms` – v jadre to isté
    /// ako `DESTROY_DUMB` (oba `drm_gem_handle_delete`).
    pub fn na_snimku_kms(mut self) -> SnimkaKms {
        drop(self.mapa.take());
        let s = SnimkaKms { fb: self.fb, rukovate: vec![self.rukovat] };
        // `Drop` už nič nezruší (0 = prevzaté)
        self.fb = 0;
        self.rukovat = 0;
        s
    }
}

impl Drop for SnimkaVPamati {
    fn drop(&mut self) {
        // poradie: mmap preč, framebuffer preč (jadro vypne rovinu, ak ho ešte zobrazuje), potom rukoväť GEM –
        // pamäť uvoľní jadro, keď ju nedrží už nič (ani prebiehajúce prepnutie). H141: 0 = framebuffer a rukoväť
        // prevzala držaná snímka (`na_snimku_kms`)
        drop(self.mapa.take());
        let fd = self.karta.as_raw_fd();
        if self.fb != 0 {
            let _ = sys::ioctl_struct(fd, RMFB, &mut Rukovat { handle: self.fb });
        }
        if self.rukovat != 0 {
            let _ = sys::ioctl_struct(fd, DESTROY_DUMB, &mut Rukovat { handle: self.rukovat });
        }
    }
}

#[allow(dead_code)] // H28: rozhranie pre D
impl Kms {
    /// H28: nová snímka NV12 `sirka` × `vyska` v pamäti obrazu (hlúpy buffer tej istej karty KMS) pre softvérový
    /// dekodér – vyplnená čiernou. Zobrazí sa cez `zobraz_snimku(snimka.fb(), …)` ako snímka dmabuf. Chyba, keď
    /// karta nemá rovinu videa s NV12 (zoznam formátov z GETPLANE) alebo ovládač buffer/framebuffer neprijme.
    pub fn snimka_nv12_v_pamati(&self, sirka: u32, vyska: u32) -> io::Result<SnimkaVPamati> {
        if !self.video_mozne() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "snímka NV12 v pamäti: karta nemá rovinu videa s formátom NV12 (GETPLANE) a vlastnosťami",
            ));
        }
        let (w_buffra, h_buffra, w, h) = ziadost_nv12(sirka, vyska)?;
        let karta = self.karta.try_clone()?;
        let fd = karta.as_raw_fd();
        let mut d = HlupyBuffer { width: w_buffra, height: h_buffra, bpp: 8, ..HlupyBuffer::default() };
        sys::ioctl_struct(fd, CREATE_DUMB, &mut d).map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("snímka NV12 v pamäti: CREATE_DUMB {w_buffra}×{h_buffra} bpp 8: {e}"),
            )
        })?;
        let zrus = |e: io::Error| {
            let _ = sys::ioctl_struct(fd, DESTROY_DUMB, &mut Rukovat { handle: d.handle });
            e
        };
        let r = rozlozenie_nv12(w, h, d.pitch, d.size).map_err(zrus)?;
        let mut f = Snimka2 {
            width: w,
            height: h,
            pixel_format: NV12,
            handles: [d.handle, d.handle, 0, 0],
            pitches: [r.krok, r.krok, 0, 0],
            offsets: [0, r.posun_uv, 0, 0],
            ..Snimka2::default()
        };
        sys::ioctl_struct(fd, ADDFB2, &mut f)
            .map_err(|e| {
                io::Error::new(
                    e.kind(),
                    format!(
                        "snímka NV12 v pamäti: ADDFB2 NV12 {w}×{h}, krok {}, posun UV {}: {e}",
                        r.krok, r.posun_uv
                    ),
                )
            })
            .map_err(zrus)?;
        let mut m = MapovanieBuffra { handle: d.handle, ..MapovanieBuffra::default() };
        let mapa = sys::ioctl_struct(fd, MAP_DUMB, &mut m)
            .and_then(|_| sys::Mapa::otvor(fd, d.size as usize, m.offset))
            .map_err(|e| {
                let _ = sys::ioctl_struct(fd, RMFB, &mut Rukovat { handle: f.fb_id });
                zrus(io::Error::new(e.kind(), format!("snímka NV12 v pamäti: MAP_DUMB/mmap: {e}")))
            })?;
        let mut s = SnimkaVPamati { karta, fb: f.fb_id, rukovat: d.handle, mapa: Some(mapa), rozlozenie: r };
        s.vypln_ciernou();
        Ok(s)
    }
}

#[cfg(test)]
mod skusky {
    #[test]
    fn h300_pas_osd_z_riadkov_a_rezimu() {
        // dva riadky titulkov dole (riadky 930–1009 z 1080)
        let mut r = vec![false; 1080];
        r[930..1010].iter_mut().for_each(|x| *x = true);
        let p = pas_osd(&r, 1080).unwrap();
        assert_eq!(p, PasOsd { src: (920, 104), crtc: (920, 104) });
        // ten istý obraz na 4K TV a 720p – pomer ako celá rovina, nič napevno
        assert_eq!(pas_osd(&r, 2160).unwrap().crtc, (1840, 208));
        assert_eq!(pas_osd(&r, 720).unwrap().crtc, (613, 70));
        // pás pri hornom a dolnom okraji sa oreže na buffer
        let mut h = vec![false; 1080];
        h[0] = true;
        h[1079] = false;
        assert_eq!(pas_osd(&h, 1080).unwrap().src, (0, 16));
        let mut d = vec![false; 1080];
        d[1079] = true;
        assert_eq!(pas_osd(&d, 1080).unwrap().src, (1064, 16));
        // nič viditeľné alebo skoro celé OSD = celá rovina
        assert_eq!(pas_osd(&[false; 1080], 1080), None);
        let mut c = vec![false; 1080];
        c[100..950].iter_mut().for_each(|x| *x = true);
        assert_eq!(pas_osd(&c, 1080), None);
        assert_eq!(pas_osd(&[], 1080), None);
    }

    #[test]
    fn h300_zmena_pasu_s_odstupom() {
        let p = |y, h| Some(PasOsd { src: (y, h), crtc: (y, h) });
        assert!(!zmenit_pas(None, None));
        assert!(zmenit_pas(None, p(920, 104)));
        assert!(zmenit_pas(Some((920, 104)), None));
        // jeden riadok titulkov v pásme dvoch – bez nového nastavenia
        assert!(!zmenit_pas(Some((920, 104)), p(960, 64)));
        // rastie hore alebo dole – hneď
        assert!(zmenit_pas(Some((920, 104)), p(880, 144)));
        assert!(zmenit_pas(Some((920, 104)), p(920, 120)));
        // zmenší sa na polovicu – nové nastavenie
        assert!(zmenit_pas(Some((920, 104)), p(960, 48)));
    }

    #[test]
    fn h300_obsadene_riadky_a_nastavenie_roviny() {
        // 4 × 3 body, viditeľný len bod (2, 1) – alfa je bajt 3 (ARGB8888 little-endian)
        let mut argb = vec![0u8; 4 * 3 * 4];
        argb[(4 + 2) * 4..(4 + 2) * 4 + 4].copy_from_slice(&0x80FF_FFFFu32.to_le_bytes());
        let mut r = vec![true; 3];
        obsad_riadky(&mut r, &argb, 4, 0, 3);
        assert_eq!(r, [false, true, false]);
        // farba bez alfy (predvynásobená 0) nie je viditeľná
        argb[(4 + 2) * 4 + 3] = 0;
        obsad_riadky(&mut r, &argb, 4, 1, 2);
        assert_eq!(r, [false, false, false]);
        let rovina = (7, (1..=11).map(|i| (i, 0u64)).collect::<Vec<_>>());
        let p = PasOsd { src: (920, 104), crtc: (1840, 208) };
        let v = rovina_s_pasom(&rovina, Some(p), 1080, 2160).1;
        assert_eq!((v[3].1, v[5].1, v[7].1, v[9].1), (920 << 16, 104 << 16, 1840, 208));
        let v = rovina_s_pasom(&rovina, None, 1080, 2160).1;
        assert_eq!((v[3].1, v[5].1, v[7].1, v[9].1), (0, 1080 << 16, 0, 2160));
        assert_eq!(v[10], (11, 0), "zpos ostáva");
    }

    use super::*;

    #[test]
    fn h49_rovina_so_zvacsenim_a_ovladace() {
        // Úsporná pri 4K: snímka 1920 × 1080 → celý režim 3840 × 2160 (SRC v 16.16, CRTC v bodoch)
        assert_eq!(
            obdlznik_roviny((1920, 1080), (3840, 2160)),
            ([0, 0, 1920 << 16, 1080 << 16], [0, 0, 3840, 2160])
        );
        // Ostrá: bez zväčšenia
        assert_eq!(obdlznik_roviny((3840, 2160), (3840, 2160)).0[2], 3840 << 16);
        // meson-drm: zväčšenie najviac 5×, zmenšenie nie (meson_plane_atomic_check)
        assert_eq!(zvacsenie_roviny("meson-drm", (1920, 1080), (3840, 2160)), Some(true));
        assert_eq!(zvacsenie_roviny("meson-drm", (768, 432), (3840, 2160)), Some(true), "presne 5×");
        assert_eq!(zvacsenie_roviny("meson-drm", (640, 360), (3840, 2160)), Some(false), "6×");
        assert_eq!(zvacsenie_roviny("meson-drm", (3840, 2160), (1920, 1080)), Some(false), "zmenšenie");
        // vc4-drm: zväčšenie aj zmenšenie (vc4_plane_atomic_check, mierka 1 až INT_MAX)
        assert_eq!(zvacsenie_roviny("vc4-drm", (1920, 1080), (3840, 2160)), Some(true));
        assert_eq!(zvacsenie_roviny("vc4-drm", (3840, 2160), (1920, 1080)), Some(true));
        // neznámy ovládač – rozhodne skúška nanečisto; rovnaká veľkosť vždy
        assert_eq!(zvacsenie_roviny("sun4i-drm", (1920, 1080), (3840, 2160)), None);
        assert_eq!(zvacsenie_roviny("sun4i-drm", (3840, 2160), (3840, 2160)), Some(true));
        assert_eq!(zvacsenie_roviny("vc4-drm", (0, 1080), (3840, 2160)), Some(false));
    }

    /// H351: voľba režimu pri filme podľa `obnova_filmu=` – 60 Hz v Full HD (nikdy 2160p60), 25/50 ostáva na 50 Hz.
    #[test]
    fn h351_rezim_filmu_podla_volby() {
        let r = |sirka, vyska, obnova: f64, takt_khz| Rezim {
            sirka,
            vyska,
            obnova,
            takt_khz,
            prekladany: false,
            preferovany: false,
        };
        let tv = [
            r(3840, 2160, 60.0, 594_000),   // 0
            r(1920, 1080, 60.0, 148_500),   // 1
            r(1920, 1080, 59.94, 148_352),  // 2
            r(1920, 1080, 50.0, 148_500),   // 3
            r(1920, 1080, 23.976, 74_176),  // 4
            r(1920, 1080, 24.0, 74_250),    // 5
            r(1920, 1080, 25.0, 74_250),    // 6
            r(3840, 2160, 23.976, 296_703), // 7
        ];
        let fhd = (1920, 1080);
        use ObnovaFilmu::*;
        // podľa filmu ako doteraz
        assert_eq!(rezim_filmu(&tv, Some(23.976), fhd, false, PodlaFilmu), Some((4, "podla_filmu")));
        // 60: 23,976 → 59,94 (presne 3:2), 24 → 60,000; 30 → 60; 25 a 50 na 50 Hz (aj keď TV ponúka 1080p25)
        assert_eq!(rezim_filmu(&tv, Some(24000.0 / 1001.0), fhd, false, Hz60), Some((2, "60_3_2")));
        assert_eq!(rezim_filmu(&tv, Some(24.0), fhd, false, Hz60), Some((1, "60_3_2")));
        assert_eq!(rezim_filmu(&tv, Some(30.0), fhd, false, Hz60), Some((1, "60")));
        assert_eq!(rezim_filmu(&tv, Some(25.0), fhd, false, Hz60), Some((3, "50_2_2")));
        assert_eq!(rezim_filmu(&tv, Some(50.0), fhd, false, Hz60), Some((3, "50_2_2")));
        assert_eq!(rezim_filmu(&tv, Some(15.0), fhd, false, Hz60).map(|x| x.1), Some("film_ine"));
        assert_eq!(rezim_filmu(&tv, None, fhd, false, Hz60).map(|x| x.1), Some("fps_neznama"));
        // film 4K: podľa filmu (1080p23,976 – obvod obrazu by čítal 4K snímku 60× za s), nikdy 2160p60;
        // s `vystup_4k=ano` voľba vlastníka (2160p23,976)
        assert_eq!(rezim_filmu(&tv, Some(23.976), (3840, 2160), false, Hz60), Some((4, "video_4k")));
        assert_eq!(rezim_filmu(&tv, Some(23.976), (3840, 2160), true, Hz60), Some((7, "vystup_4k")));
        // 50: 23,976 aj 25 na 50 Hz, 30 podľa filmu
        assert_eq!(rezim_filmu(&tv, Some(23.976), fhd, false, Hz50), Some((3, "50")));
        assert_eq!(rezim_filmu(&tv, Some(25.0), fhd, false, Hz50), Some((3, "50")));
        assert_eq!(rezim_filmu(&tv, Some(30.0), fhd, false, Hz50).map(|x| x.1), Some("film_30_60"));
        // TV bez 60 Hz v Full HD → podľa filmu
        let bez60 = [r(1920, 1080, 23.976, 74_176), r(1920, 1080, 50.0, 148_500)];
        assert_eq!(rezim_filmu(&bez60, Some(23.976), fhd, false, Hz60), Some((0, "bez_60hz")));
    }

    /// H351: predvolenie – obraz u používateľa na Amlogic 60, inak podľa filmu; riadok v SKLENIK.TXT má prednosť.
    #[test]
    fn h351_volba_obnovy_podla_rezimu() {
        use ObnovaFilmu::*;
        assert_eq!(volba_obnovy(None, true, true), (Hz60, "pouzivatel_amlogic"));
        assert_eq!(
            volba_obnovy(None, true, false),
            (PodlaFilmu, "predvolene"),
            "RPi u používateľa bez zmeny"
        );
        assert_eq!(
            volba_obnovy(None, false, true),
            (PodlaFilmu, "predvolene"),
            "krabičky vlastníka bez zmeny"
        );
        assert_eq!(volba_obnovy(Some(PodlaFilmu), true, true), (PodlaFilmu, "nastavenie"));
        assert_eq!(volba_obnovy(Some(Hz60), false, true), (Hz60, "nastavenie"));
        assert_eq!(volba_obnovy(Some(Hz50), false, false), (Hz50, "nastavenie"));
    }

    /// H49: video pri 4K režime Domova – prehrávač si režim vyberie sám (`rezim_pre_video`, nikdy 4K) a cieľ
    /// obdĺžnika videa (`ciel=` v riadku FILM) počíta z nastaveného režimu; aj v 4K by sedel na celý obraz.
    #[test]
    fn h49_ciel_videa_pri_4k() {
        let r = |sirka, vyska, obnova: f64, takt_khz| Rezim {
            sirka,
            vyska,
            obnova,
            takt_khz,
            prekladany: false,
            preferovany: false,
        };
        let rezimy =
            [r(3840, 2160, 60.0, 594_000), r(3840, 2160, 23.976, 296_703), r(1920, 1080, 23.976, 74_176)];
        assert_eq!(rezim_pre_video(&rezimy, Some(23.976)), Some(2), "film ide v 1080p, nie v 4K");
        // H305: `vystup_4k=ano` a video 4K → 2160p23.976 (297 MHz); 2160p60 (594 MHz) nikdy; video 1080p ostáva 1080p
        assert_eq!(rezim_pre_film(&rezimy, Some(23.976), (3840, 2160), true), Some(1));
        assert_eq!(rezim_pre_film(&rezimy, Some(23.976), (3840, 2160), false), Some(2), "predvolene 1080p");
        assert_eq!(rezim_pre_film(&rezimy, Some(23.976), (1920, 1080), true), Some(2));
        assert_eq!(
            rezim_pre_film(&rezimy, Some(50.0), (3840, 2160), true),
            Some(2),
            "50p nie v 2160p30 – ostáva 1080p"
        );
        let len60 = [r(3840, 2160, 60.0, 594_000), r(1920, 1080, 23.976, 74_176)];
        assert_eq!(
            rezim_pre_film(&len60, Some(23.976), (3840, 2160), true),
            Some(1),
            "TV bez 2160p30 → 1080p"
        );
        // keby bol režim 4K: video Full HD na celú plochu, širokouhlé 2,39 : 1 s pruhmi, párne čísla
        assert_eq!(umiestnenie((1920, 1080), None, (3840, 2160)), (0, 0, 3840, 2160));
        assert_eq!(umiestnenie((1920, 804), None, (3840, 2160)), (0, 276, 3840, 1608));
        let (x, y, w, h) = umiestnenie((720, 576), Some((1024, 576)), (3840, 2160));
        assert_eq!((x, y, w, h), (0, 0, 3840, 2160));
    }

    #[test]
    fn a20_poradie_rovin_osd() {
        // Amlogic: video (VD1) zpos 0, hlavná (OSD1) zpos 1 – hlavná už je nad videom
        assert_eq!(poradie_osd(Some(0), &[(31, Some(1), true)]), vec![(31, None)]);
        // Raspberry Pi: hlavná 0, video 1, prekryvná 2 – prekryvná bez zmeny, hlavná so zpos 2
        assert_eq!(
            poradie_osd(Some(1), &[(40, Some(2), false), (30, Some(0), true)]),
            vec![(40, None), (30, Some(2))]
        );
        // prekryvná pod videom dostane zpos video + 1
        assert_eq!(poradie_osd(Some(3), &[(40, Some(1), false)]), vec![(40, Some(4))]);
        // bez zpos: prekryvná sa skúsi, hlavná nie
        assert_eq!(poradie_osd(None, &[(40, None, false), (30, None, true)]), vec![(40, None)]);
    }

    #[test]
    fn a20_kopia_obdlznika_osd() {
        // obraz 4 × 3 (bajt = číslo bodu), cieľ s riadkom 20 B (zarovnanie ovládača) a veľkosťou 4 × 3
        let obraz: Vec<u8> = (0..12u8).flat_map(|i| [i; 4]).collect();
        let mut ciel = vec![0xffu8; 20 * 3];
        kopiruj_do(&obraz, 4, &mut ciel, 20, (4, 3), (1, 1, 2, 5), None);
        assert_eq!(&ciel[20..40], &[[0xff; 4], [5; 4], [6; 4], [0xff; 4], [0xff; 4]].concat()[..]);
        assert_eq!(&ciel[40..60], &[[0xff; 4], [9; 4], [10; 4], [0xff; 4], [0xff; 4]].concat()[..]);
        assert!(ciel[..20].iter().all(|&x| x == 0xff), "riadok 0 nedotknutý");
        // obdĺžnik mimo obrazu – nič
        kopiruj_do(&obraz, 4, &mut ciel, 20, (4, 3), (4, 0, 3, 3), None);
        assert_eq!(&ciel[20..24], &[0xff; 4]);
        // H325: výstup HDR (PQ) – biela rozhrania 148 namiesto 255, priehľadnosť a priehľadné body bez zmeny
        let t = crate::hdr_vystup::tabulka_osd(2).expect("PQ");
        let obraz: Vec<u8> =
            [[255u8, 255, 255, 255], [0, 0, 0, 0], [128, 128, 128, 128], [0, 0, 0, 255]].concat();
        let mut ciel = vec![7u8; 16];
        kopiruj_do(&obraz, 4, &mut ciel, 16, (4, 1), (0, 0, 4, 1), Some(&t));
        assert_eq!(ciel, [[148u8, 148, 148, 255], [0, 0, 0, 0], [74, 74, 74, 128], [0, 0, 0, 255]].concat());
    }

    #[test]
    fn velkosti_struktur_ako_v_jadre() {
        assert_eq!(size_of::<Zdroje>(), 64);
        assert_eq!(size_of::<Konektor>(), 80);
        assert_eq!(size_of::<ModeInfo>(), 68);
        assert_eq!(size_of::<Koder>(), 20);
        assert_eq!(size_of::<ZdrojeRovin>(), 16);
        assert_eq!(size_of::<Rovina>(), 32);
        assert_eq!(size_of::<VlastnostiObjektu>(), 32);
        assert_eq!(size_of::<Vlastnost>(), 64);
        assert_eq!(size_of::<HlupyBuffer>(), 32);
        assert_eq!(size_of::<MapovanieBuffra>(), 16);
        assert_eq!(size_of::<Snimka2>(), 104);
        assert_eq!(size_of::<Atomicky>(), 56);
        assert_eq!(size_of::<NovyBlob>(), 16);
        // DRM_IOCTL_MODE_ATOMIC a DRM_IOCTL_MODE_ADDFB2 z hlavičky jadra
        assert_eq!(ATOMIC, 0xC038_64BC);
        assert_eq!(ADDFB2, 0xC068_64B8);
        assert_eq!(SET_CLIENT_CAP, 0x4010_640D);
        assert_eq!(RGB565, 0x3631_4752);
        assert_eq!(XRGB8888, 0x3432_5258);
    }

    fn r(w: u16, h: u16, hz: f64, takt: u32) -> Rezim {
        Rezim { sirka: w, vyska: h, obnova: hz, takt_khz: takt, prekladany: false, preferovany: false }
    }

    #[test]
    fn a6_struktury_a_volania_ako_v_jadre() {
        assert_eq!(size_of::<PrimeRukovat>(), 12);
        assert_eq!(size_of::<ZavriGem>(), 8);
        assert_eq!(size_of::<CakanieObnovy>(), 24);
        assert_eq!(size_of::<Blob>(), 16);
        assert_eq!(GETPROPBLOB, 0xC010_64AC);
        // DRM_IOCTL_PRIME_FD_TO_HANDLE, DRM_IOCTL_GEM_CLOSE, DRM_IOCTL_WAIT_VBLANK (64-bitové jadro)
        assert_eq!(PRIME_FD_TO_HANDLE, 0xC00C_642E);
        assert_eq!(GEM_CLOSE, 0x4008_6409);
        assert_eq!(WAIT_VBLANK, 0xC018_643A);
        assert_eq!(NV12, 0x3231_564E);
        assert_eq!(ARGB8888, 0x3432_5241);
    }

    #[test]
    fn a6_udalosti_displeja() {
        // dve udalosti za sebou: obnovenie (1) a dokončené prepnutie (2), po 32 B
        let mut b = Vec::new();
        for (typ, s, us, por) in [(1u32, 100u32, 500_000u32, 7u32), (2, 100, 541_708, 8)] {
            b.extend_from_slice(&typ.to_ne_bytes());
            b.extend_from_slice(&32u32.to_ne_bytes());
            b.extend_from_slice(&0u64.to_ne_bytes());
            b.extend_from_slice(&s.to_ne_bytes());
            b.extend_from_slice(&us.to_ne_bytes());
            b.extend_from_slice(&por.to_ne_bytes());
            b.extend_from_slice(&0u32.to_ne_bytes());
        }
        // neznáma udalosť (typ 0x8000_0000) sa preskočí, orezaný koniec nevadí
        b.extend_from_slice(&0x8000_0000u32.to_ne_bytes());
        b.extend_from_slice(&12u32.to_ne_bytes());
        b.extend_from_slice(&[0; 4]);
        b.extend_from_slice(&[1, 0, 0]);
        let u = rozober_udalosti(&b);
        assert_eq!(u.len(), 2);
        assert_eq!(u[0], UdalostObrazu { prepnutie: false, cas_ns: 100_500_000_000, poradie: 7 });
        assert_eq!(u[1], UdalostObrazu { prepnutie: true, cas_ns: 100_541_708_000, poradie: 8 });
        assert!(rozober_udalosti(&[]).is_empty());
    }

    #[test]
    fn a6_perioda_rezimu() {
        // CTA-861: 1080p24 = 74,25 MHz, 2750 × 1125; 1080p23,976 = 74,176 MHz; 1080p60 = 148,5 MHz, 2200 × 1125
        let m =
            |clock, htotal, vtotal| ModeInfo { clock, htotal, vtotal, vrefresh: 60, ..ModeInfo::default() };
        assert_eq!(perioda_ns(&m(74250, 2750, 1125)), 41_666_666);
        assert_eq!(perioda_ns(&m(74176, 2750, 1125)), 41_708_234);
        assert_eq!(perioda_ns(&m(148500, 2200, 1125)), 16_666_666);
        assert_eq!(perioda_ns(&m(0, 0, 0)), 16_666_666);
    }

    /// H131 (nález H129 D3): držaná snímka predošlej stanice a cudzia snímka predošlého prehrávača majú lehotu –
    /// bez novej snímky do `LEHOTA_DRZANIA` preč (čierna), s novou snímkou nie.
    #[test]
    fn h131_lehota_drzania_snimky() {
        let od = Instant::now();
        let po = |ms: u64| od + Duration::from_millis(ms);
        let lehota = LEHOTA_DRZANIA.as_millis() as u64;
        assert!((2000..=3000).contains(&lehota), "lehota 2–3 s");
        // IPTV: stanica sa otvára, nová snímka ešte nie
        assert_eq!(vyprsane_drzanie(Some((od, false)), None, true, po(lehota - 1)), None);
        assert_eq!(
            vyprsane_drzanie(Some((od, false)), None, true, po(lehota + 5)),
            Some(("stanica", Duration::from_millis(lehota + 5)))
        );
        // prvá snímka ďalšej stanice už ide na obrazovku – nič
        assert_eq!(vyprsane_drzanie(Some((od, true)), None, true, po(60_000)), None);
        // S3: cudzia snímka predošlého prehrávača (PONECHAJ_OBRAZ), vlastná ešte nie
        assert_eq!(vyprsane_drzanie(None, Some(od), false, po(lehota - 1)), None);
        assert_eq!(
            vyprsane_drzanie(None, Some(od), false, po(lehota)),
            Some(("prehravac", Duration::from_millis(lehota)))
        );
        // vlastná snímka je na obrazovke – cudzia už nie je
        assert_eq!(vyprsane_drzanie(None, Some(od), true, po(60_000)), None);
        // nič držané
        assert_eq!(vyprsane_drzanie(None, None, false, po(60_000)), None);
        // čas pred začiatkom (iné hodiny) – bez pretečenia
        assert_eq!(vyprsane_drzanie(Some((po(10), false)), None, true, od), None);
    }

    /// H135 (nález H134 d5): nový prehrávač S3 s ponechanou snímkou predošlého (zmena stopy) a pauza pred prvou
    /// vlastnou snímkou – lehota počas pauzy stojí (predtým po 3 s čierna), po pokračovaní beží ďalej od miesta
    /// pred pauzou; bez pauzy ako H131.
    #[test]
    fn h135_lehota_drzania_stoji_pocas_pauzy() {
        let od = Instant::now();
        let po = |ms: u64| od + Duration::from_millis(ms);
        let lehota = LEHOTA_DRZANIA.as_millis() as u64;
        // kolá slučky prehrávača po 20 ms: 500 ms prehrávania, potom 60 s pauza, potom prehrávanie
        let (mut cudzia, mut pauza_od) = (Some(od), None);
        let mut vyprsalo = None;
        let mut t = 0u64;
        while t <= 500 + 60_000 + lehota {
            let pauza = (500..500 + 60_000).contains(&t);
            let (c, p, porovnat) = lehota_s_pauzou(cudzia, pauza_od, pauza, po(t));
            (cudzia, pauza_od) = (c, p);
            if vyprsalo.is_none() && vyprsane_drzanie(None, porovnat, false, po(t)).is_some() {
                vyprsalo = Some(t);
            }
            t += 20;
        }
        // 500 ms pred pauzou + zvyšok lehoty po pauze (kolo 20 ms)
        let ocakavane = 500 + 60_000 + (lehota - 500);
        assert_eq!(vyprsalo, Some(ocakavane), "lehota len počas prehrávania");
        // bez pauzy: po lehote
        let (_, _, porovnat) = lehota_s_pauzou(Some(od), None, false, po(lehota));
        assert!(vyprsane_drzanie(None, porovnat, false, po(lehota)).is_some());
        // počas pauzy nikdy
        let (c, p, porovnat) = lehota_s_pauzou(Some(od), None, true, po(600_000));
        assert_eq!((c, p, porovnat), (Some(od), Some(po(600_000)), None));
        // nič cudzie – nič
        assert_eq!(lehota_s_pauzou(None, Some(od), false, po(10)), (None, None, None));
    }

    /// H122: stanica 25p po stanici 50p ostane na 50 Hz (bez modesetu); 50p na 25 Hz nie, iné rozmery nie,
    /// 23,976 na 50 Hz nie.
    #[test]
    fn h122_rezim_ostava_pri_nasobku() {
        let r50 = r(1920, 1080, 50.0, 148500);
        let r25 = r(1920, 1080, 25.0, 74250);
        assert!(rezim_ostava(&r50, &r25, Some(25.0)));
        assert!(rezim_ostava(&r50, &r50, Some(50.0)));
        assert!(!rezim_ostava(&r25, &r50, Some(50.0)), "50p na 25 Hz by strácalo snímky");
        assert!(!rezim_ostava(&r50, &r25, Some(24000.0 / 1001.0)));
        assert!(!rezim_ostava(&r(1280, 720, 50.0, 74250), &r25, Some(25.0)), "iné rozmery");
        assert!(!rezim_ostava(&r50, &r25, None));
    }

    #[test]
    fn a6_obnova_podla_videa() {
        let mut tv = vec![
            r(3840, 2160, 23.976, 296703),
            r(1920, 1080, 60.0, 148500),
            r(1920, 1080, 59.94, 148352),
            r(1920, 1080, 50.0, 148500),
            r(1920, 1080, 30.0, 74250),
            r(1920, 1080, 25.0, 74250),
            r(1920, 1080, 24.0, 74250),
            r(1920, 1080, 23.976, 74176),
            r(1280, 720, 60.0, 74250),
        ];
        tv[0].preferovany = true;
        let f = |c: f64, m: f64| Some(c / m);
        assert_eq!(
            rezim_pre_video(&tv, f(24000.0, 1001.0)),
            Some(7),
            "film 23,976 → 1080p23,976, nie 24 ani 4K"
        );
        assert_eq!(rezim_pre_video(&tv, Some(24.0)), Some(6));
        assert_eq!(rezim_pre_video(&tv, Some(25.0)), Some(5), "PAL 25 → 25 Hz, nie 50");
        assert_eq!(
            rezim_pre_video(&tv, f(30000.0, 1001.0)),
            Some(2),
            "29,97 → 59,94 (30 Hz je o 0,1 % inde)"
        );
        assert_eq!(rezim_pre_video(&tv, Some(50.0)), Some(3));
        assert_eq!(rezim_pre_video(&tv, f(60000.0, 1001.0)), Some(2));
        // bez frekvencie: najnižšia od 50 Hz
        assert_eq!(rezim_pre_video(&tv, None), Some(3));
        // televízor bez 23,976: 24 je o 0,1 % inde → nie; 2× ani 3× nie je → najnižšia od 50 Hz
        let bez = vec![r(1920, 1080, 60.0, 148500), r(1920, 1080, 24.0, 74250), r(1920, 1080, 50.0, 148500)];
        assert_eq!(rezim_pre_video(&bez, f(24000.0, 1001.0)), Some(2));
        // len 720p
        assert_eq!(
            rezim_pre_video(&[r(1280, 720, 50.0, 74250), r(1280, 720, 60.0, 74250)], Some(25.0)),
            Some(0)
        );
        assert_eq!(rezim_pre_video(&[], Some(25.0)), None);
    }

    #[test]
    fn a6_umiestnenie_videa() {
        assert_eq!(umiestnenie((1920, 1080), None, (1920, 1080)), (0, 0, 1920, 1080));
        // 2,39 : 1 film na 16 : 9 – pruhy hore a dole
        assert_eq!(umiestnenie((1920, 804), None, (1920, 1080)), (0, 138, 1920, 804));
        // 4 : 3 na 16 : 9 – pruhy vľavo a vpravo
        assert_eq!(umiestnenie((1440, 1080), None, (1920, 1080)), (240, 0, 1440, 1080));
        // anamorfné DVD 720 × 576 zobrazené ako 1024 × 576 na 1280 × 720
        assert_eq!(umiestnenie((720, 576), Some((1024, 576)), (1280, 720)), (0, 0, 1280, 720));
        // malé video sa zväčší na celú výšku
        assert_eq!(umiestnenie((320, 240), None, (1920, 1080)), (240, 0, 1440, 1080));
        assert_eq!(umiestnenie((0, 0), None, (1920, 1080)), (0, 0, 1920, 1080));
    }

    #[test]
    fn chladny_rezim_z_ponuky_televizora() {
        // typický 4K televízor: preferuje 4K, ponúka Full HD 24/25/30/50/60 aj 720p
        let mut tv = vec![
            r(3840, 2160, 60.0, 594000),
            r(1920, 1080, 60.0, 148500),
            r(1920, 1080, 59.94, 148352),
            r(1920, 1080, 50.0, 148500),
            r(1920, 1080, 30.0, 74250),
            r(1920, 1080, 24.0, 74250),
            r(1920, 1080, 23.976, 74176),
            r(1280, 720, 60.0, 74250),
        ];
        tv[0].preferovany = true;
        assert_eq!(vyber_rezim(&tv, Ciel::Chladny), Some(5), "1080p24 presne");
        assert_eq!(vyber_rezim(&tv, Ciel::Povodny), Some(1), "1080p60 ako doteraz");
        // televízor bez 24/30: Full HD 50
        let stary = vec![r(1920, 1080, 60.0, 148500), r(1920, 1080, 50.0, 148500), r(1280, 720, 50.0, 74250)];
        assert_eq!(vyber_rezim(&stary, Ciel::Chladny), Some(1));
        // monitor len 720p a 4K: nikdy 4K
        let mut m = vec![r(3840, 2160, 30.0, 297000), r(1280, 720, 60.0, 74250)];
        m[0].preferovany = true;
        assert_eq!(vyber_rezim(&m, Ciel::Chladny), Some(1));
        // prekladané režimy (1080i) sa nevyberú
        let mut i = vec![r(1920, 1080, 25.0, 74250), r(1920, 1080, 60.0, 148500)];
        i[0].prekladany = true;
        assert_eq!(vyber_rezim(&i, Ciel::Chladny), Some(1));
        assert_eq!(vyber_rezim(&[], Ciel::Chladny), None);
        // A8: Domov – Full HD 50 Hz (nie 24 Hz, nie 4K); bez 50/60 Hz v Full HD 720p50/60; inak chladný režim
        assert_eq!(vyber_rezim_domov(&tv), Some(3), "1080p50");
        assert_eq!(vyber_rezim_domov(&stary), Some(1));
        let len_hd = vec![r(1920, 1080, 24.0, 74250), r(1280, 720, 60.0, 74250)];
        assert_eq!(vyber_rezim_domov(&len_hd), Some(1), "720p60 pred 1080p24");
        let len_24 = vec![r(1920, 1080, 24.0, 74250), r(1920, 1080, 30.0, 74250)];
        assert_eq!(vyber_rezim_domov(&len_24), Some(0), "bez 50/60 Hz ako doteraz chladne");
        let presna =
            vec![r(1920, 1080, 49.95, 148352), r(1920, 1080, 50.0, 148500), r(1920, 1080, 60.0, 148500)];
        assert_eq!(vyber_rezim_domov(&presna), Some(1), "presných 50 Hz");
        assert_eq!(vyber_rezim_domov(&[]), None);
    }

    /// H135 (zvyšok H130): Domov širokého televízora (natívny režim EDID 21 : 9) – 2560 × 1080 s pravidlom obnovy
    /// Domova; televízor 16 : 9 bez zmeny, aj keď 2560 × 1080 ponúka; 3440 × 1440 nikdy sám.
    #[test]
    fn h135_domov_siroky_televizor() {
        let mut siroky = vec![
            r(2560, 1080, 60.0, 198000),
            r(2560, 1080, 50.0, 185625),
            r(1920, 1080, 60.0, 148500),
            r(1920, 1080, 50.0, 148500),
            r(1280, 720, 60.0, 74250),
        ];
        siroky[0].preferovany = true;
        assert_eq!(vyber_rezim_domov(&siroky), Some(1), "2560 × 1080 pri 50 Hz");
        // H139 (D5): záloha, keď sa 2560 × 1080 nenastaví – Full HD 50 Hz
        assert_eq!(zaloha_rezimu_domov(&siroky), Some(3), "záloha Full HD 50 Hz");
        // televízor 16 : 9 s 2560 × 1080 v zozname (pre počítače): Full HD 50 Hz ako doteraz
        let mut tv16 = siroky.clone();
        tv16[0].preferovany = false;
        tv16[2].preferovany = true;
        assert_eq!(vyber_rezim_domov(&tv16), Some(3), "16 : 9 bez zmeny");
        // natívny 3440 × 1440 (široký) s 2560 × 1080: 2560 × 1080, nie 3440 × 1440
        let mut uw =
            vec![r(3440, 1440, 60.0, 319750), r(2560, 1080, 60.0, 198000), r(1920, 1080, 60.0, 148500)];
        uw[0].preferovany = true;
        assert_eq!(vyber_rezim_domov(&uw), Some(1));
        // široký bez 2560 × 1080: Full HD ako doteraz
        let mut bez = vec![r(3840, 1600, 60.0, 397000), r(1920, 1080, 50.0, 148500)];
        bez[0].preferovany = true;
        assert!(siroky_televizor(&bez));
        assert_eq!(vyber_rezim_domov(&bez), Some(1));
        // široký s 2560 × 1080 len 24/30 Hz: Full HD 50 Hz (pravidlo obnovy Domova)
        let mut pomaly = vec![r(2560, 1080, 30.0, 99000), r(1920, 1080, 50.0, 148500)];
        pomaly[0].preferovany = true;
        assert_eq!(vyber_rezim_domov(&pomaly), Some(1));
    }

    /// **H445:** obrazovka štartu pred Domovom v snímke rozhrania Domova (32 b, plné rozlíšenie do 1080 riadkov,
    /// 4K úsporne 1920 × 1080) – nikdy chladné 960 × 540 × 16 b (rozmazaný stredný obraz pri štarte 25. 12.).
    #[test]
    fn h445_kreslenie_startu_ako_domov() {
        let fhd = r(1920, 1080, 60.0, 148500);
        let plne = Kreslenie { sirka: 1920, vyska: 1080, bitov: 32 };
        assert_eq!(Kreslenie::rozhrania_domova(&fhd), plne);
        assert_eq!(Kreslenie::rozhrania_domova(&r(1280, 720, 60.0, 74250)).sirka, 1280);
        assert_eq!(Kreslenie::rozhrania_domova(&r(3840, 2160, 60.0, 594000)), plne);
        assert_eq!(Kreslenie::rozhrania_domova(&r(2560, 1080, 60.0, 185625)).sirka, 2560);
        let chladne = Kreslenie::chladne(&fhd);
        // pred opravou (bez obrazovky štartu) ako doteraz
        assert_eq!(
            poradie_kreslenia(&fhd, Ciel::Chladny, false, false),
            vec![chladne, Kreslenie { bitov: 16, ..plne }, plne]
        );
        assert_eq!(
            poradie_kreslenia(&fhd, Ciel::Chladny, false, true),
            vec![plne, chladne, Kreslenie { bitov: 16, ..plne }]
        );
        assert_eq!(poradie_kreslenia(&fhd, Ciel::Povodny, false, true), vec![plne]);
    }

    #[test]
    fn chladne_kreslenie_cita_dvadsatkrat_menej() {
        let fhd24 = r(1920, 1080, 24.0, 74250);
        let fhd60 = r(1920, 1080, 60.0, 148500);
        let k = Kreslenie::chladne(&fhd24);
        assert_eq!(k, Kreslenie { sirka: 960, vyska: 540, bitov: 16 });
        let p = Kreslenie::povodne(&fhd60);
        let pomer = p.citanie_mb_s(60.0) / k.citanie_mb_s(24.0);
        assert!((pomer - 20.0).abs() < 0.01, "{pomer}");
        assert_eq!(Kreslenie::chladne(&r(1280, 720, 60.0, 74250)).sirka, 1280);
        assert_eq!(k.format(), RGB565);
        assert_eq!(
            Rezim::z(&ModeInfo {
                clock: 74250,
                hdisplay: 1920,
                htotal: 2750,
                vdisplay: 1080,
                vtotal: 1125,
                ..ModeInfo::default()
            })
            .popis(),
            "1920×1080 · 24 Hz"
        );
    }

    #[test]
    fn h28_volania_hlupeho_buffra_ako_v_jadre() {
        // DRM_IOCTL_MODE_CREATE_DUMB, MAP_DUMB, DESTROY_DUMB, RMFB z include/uapi/drm/drm.h (rovnaké na 32 aj 64 bitoch –
        // štruktúry majú polia u64 zarovnané na 8 B)
        assert_eq!(CREATE_DUMB, 0xC020_64B2);
        assert_eq!(MAP_DUMB, 0xC010_64B3);
        assert_eq!(DESTROY_DUMB, 0xC004_64B4);
        assert_eq!(RMFB, 0xC004_64AF);
        assert_eq!(std::mem::align_of::<HlupyBuffer>(), 8);
        assert_eq!(std::mem::offset_of!(HlupyBuffer, size), 24);
        assert_eq!(std::mem::offset_of!(MapovanieBuffra, offset), 8);
        assert_eq!(std::mem::offset_of!(Snimka2, modifier), 72);
    }

    #[test]
    fn h38_volania_odovzdania_ako_v_jadre() {
        // DRM_IOCTL_MODE_CLOSEFB = DRM_IOWR(0xD0, struct drm_mode_closefb) (jadro 6.8+), DRM_IOCTL_DROP_MASTER =
        // DRM_IO(0x1f) – include/uapi/drm/drm.h
        assert_eq!(CLOSEFB, 0xC008_64D0);
        assert_eq!(size_of::<ZatvorSnimku>(), 8);
        assert_eq!(DROP_MASTER, 0x641F);
    }

    #[test]
    fn h66_struktury_a_volania_ako_v_jadre() {
        // DRM_IOCTL_MODE_GETCRTC = DRM_IOWR(0xA1, struct drm_mode_crtc) – include/uapi/drm/drm.h, drm_mode.h; rozloženie
        // rovnaké na 32 aj 64 bitoch (u64 na začiatku, 104 B bez výplne)
        assert_eq!(GETCRTC, 0xC068_64A1);
        assert_eq!(size_of::<StavCrtc>(), 104);
        assert_eq!(std::mem::align_of::<StavCrtc>(), 8);
        assert_eq!(std::mem::offset_of!(StavCrtc, crtc_id), 12);
        assert_eq!(std::mem::offset_of!(StavCrtc, mode_valid), 32);
        assert_eq!(std::mem::offset_of!(StavCrtc, mode), 36);
        // DRM_MODE_FLAG_PIC_AR_MASK = 0x0F << 19 (include/uapi/drm/drm_mode.h)
        assert_eq!(MODE_FLAG_PIC_AR_MASK, 0x0078_0000);
    }

    /// CTA-861 1080p50 (148,5 MHz, 2640 × 1125), 1080p24 (74,25 MHz, 2750 × 1125) a 1080p23,976 (74,176 MHz).
    fn m(clock: u32, hsync: (u16, u16), htotal: u16) -> ModeInfo {
        ModeInfo {
            clock,
            hdisplay: 1920,
            hsync_start: hsync.0,
            hsync_end: hsync.1,
            htotal,
            vdisplay: 1080,
            vsync_start: 1084,
            vsync_end: 1089,
            vtotal: 1125,
            vrefresh: (clock as u64 * 1000 / (htotal as u64 * 1125)) as u32,
            flags: 0x1 | 0x4, // PHSYNC | PVSYNC
            typ: 0x40,        // DRIVER
            ..ModeInfo::default()
        }
    }

    #[test]
    fn h66_rovnaky_rezim_bez_modesetu() {
        let p50 = m(148_500, (2448, 2492), 2640);
        let p24 = m(74_250, (2558, 2602), 2750);
        let p23 = m(74_176, (2558, 2602), 2750);
        let stav = |rezim: Option<ModeInfo>, aktivny: bool, crtc_konektora: u32| AktivnyStav {
            rezim,
            aktivny,
            crtc_konektora,
        };
        // Domov → prehrávač → Domov: CRTC 41 beží v 1080p50, výstup na ňom – len rovina
        assert_eq!(bez_zmeny_rezimu(&stav(Some(p50), true, 41), 41, &p50), Ok(()));
        // pomer strán (Weston, konzola jadra), meno, typ a zaokrúhlená obnova sa neporovnávajú
        let mut od_westona = p50;
        od_westona.flags |= 2 << 19; // DRM_MODE_FLAG_PIC_AR_16_9
        od_westona.typ = 0x48;
        od_westona.name[..9].copy_from_slice(b"1920x1080");
        od_westona.vrefresh = 49;
        assert_eq!(bez_zmeny_rezimu(&stav(Some(od_westona), true, 41), 41, &p50), Ok(()));
        // iné časovanie: stavová obrazovka 24 Hz → Domov 50 Hz; film 23,976 Hz ≠ 24 Hz (len iný takt)
        assert_eq!(bez_zmeny_rezimu(&stav(Some(p24), true, 41), 41, &p50), Err(DovodModesetu::InyRezim));
        assert_eq!(bez_zmeny_rezimu(&stav(Some(p24), true, 41), 41, &p23), Err(DovodModesetu::InyRezim));
        let mut prekladany = p50;
        prekladany.flags |= MODE_FLAG_INTERLACE;
        assert_eq!(
            bez_zmeny_rezimu(&stav(Some(prekladany), true, 41), 41, &p50),
            Err(DovodModesetu::InyRezim)
        );
        let mut sikmy = p50;
        sikmy.hskew = 1;
        assert_eq!(bez_zmeny_rezimu(&stav(Some(sikmy), true, 41), 41, &p50), Err(DovodModesetu::InyRezim));
        // CRTC bez režimu, vypnutý obraz (ACTIVE 0), výstup nikde alebo na inom CRTC
        assert_eq!(bez_zmeny_rezimu(&stav(None, false, 0), 41, &p50), Err(DovodModesetu::BezRezimu));
        assert_eq!(bez_zmeny_rezimu(&stav(Some(p50), false, 41), 41, &p50), Err(DovodModesetu::Vypnuty));
        assert_eq!(bez_zmeny_rezimu(&stav(Some(p50), true, 0), 41, &p50), Err(DovodModesetu::InyVystup));
        assert_eq!(bez_zmeny_rezimu(&stav(Some(p50), true, 52), 41, &p50), Err(DovodModesetu::InyVystup));
        // riadky merania
        let bez = NastavenieObrazu { modeset: None, commit_us: 20_500 };
        assert_eq!(bez.popis(), "modeset nie · commit 21 ms");
        assert_eq!(bez.kluce(), "modeset=nie commit_ms=21");
        let s = NastavenieObrazu { modeset: Some(DovodModesetu::InyRezim), commit_us: 140_000 };
        assert_eq!(s.popis(), "modeset áno (iný režim) · commit 140 ms");
        assert_eq!(s.kluce(), "modeset=ano dovod=iny_rezim commit_ms=140");
    }

    /// **H378:** obrazovka KLÍČA pri štarte s Domovom v režime Domova a bežiaci vhodný režim (jadro 1080p60) ostáva
    /// – jadro → KLÍČ → Domov bez zmeny režimu; pri nevhodnom režime jadra najviac jedna zmena (KLÍČ). Bez Domova
    /// chladne ako doteraz (1080p24).
    #[test]
    fn h378_rezim_startu_jedna_zmena() {
        let p50 = m(148_500, (2448, 2492), 2640);
        let p24 = m(74_250, (2558, 2602), 2750);
        let p60 = m(148_500, (2008, 2052), 2200);
        let mut p1080i = p60;
        p1080i.flags |= MODE_FLAG_INTERLACE;
        let p720 = ModeInfo { hdisplay: 1280, vdisplay: 720, ..p60 };
        let mody = [p60, p24, p50, p1080i, p720];
        let rezimy: Vec<Rezim> = mody.iter().map(Rezim::z).collect();
        let (i60, i24, i50) = (Some(0), Some(1), Some(2));
        assert_eq!(vyber_rezim_startu(&rezimy, Ciel::Chladny, false, i60), i24, "bez Domova chladne 1080p24");
        assert_eq!(
            vyber_rezim_startu(&rezimy, Ciel::Chladny, true, None),
            i50,
            "CRTC bez režimu: Domov 1080p50"
        );
        assert_eq!(vyber_rezim_startu(&rezimy, Ciel::Chladny, true, i60), i60, "jadro 1080p60 ostáva");
        assert_eq!(vyber_rezim_startu(&rezimy, Ciel::Chladny, true, i50), i50);
        // nevhodný bežiaci režim (film 24 Hz, prekladaný, iný rozmer, mimo zoznamu) – režim Domova
        for b in [i24, Some(3), Some(4), Some(99)] {
            assert_eq!(rezim_domova_bez_zmeny(&rezimy, b), i50, "{b:?}");
        }
        assert_eq!(vyber_rezim_startu(&[], Ciel::Chladny, true, None), None);
        // televízor bez 50/60 Hz – ako doteraz chladne
        let len_24 = [Rezim::z(&p24)];
        assert_eq!(vyber_rezim_startu(&len_24, Ciel::Chladny, true, Some(0)), Some(0));
        let stav = |m: ModeInfo| AktivnyStav { rezim: Some(m), aktivny: true, crtc_konektora: 41 };
        let index = |m: ModeInfo| mody.iter().position(|x| rovnake_casovanie(x, &m));
        // počet zmien režimu od jadra po Domov (KLÍČ a Domov – každý `nastav` vyberá podľa bežiaceho režimu)
        let zmien = |jadro: ModeInfo, h378: bool| {
            let klic = if h378 {
                mody[vyber_rezim_startu(&rezimy, Ciel::Chladny, true, index(jadro)).unwrap()]
            } else {
                mody[vyber_rezim(&rezimy, Ciel::Chladny).unwrap()]
            };
            let domov = if h378 {
                mody[rezim_domova_bez_zmeny(&rezimy, index(klic)).unwrap()]
            } else {
                mody[vyber_rezim_domov(&rezimy).unwrap()]
            };
            [(jadro, klic), (klic, domov)]
                .iter()
                .filter(|(crtc, chce)| bez_zmeny_rezimu(&stav(*crtc), 41, chce).is_err())
                .count()
        };
        assert_eq!(zmien(p60, false), 2, "do H378: 60 → 24 → 50");
        assert_eq!(zmien(p60, true), 0, "H378: jadro 1080p60 → KLÍČ a Domov bez zmeny režimu");
        assert_eq!(zmien(p50, true), 0, "jadro v 1080p50 – bez zmeny režimu");
        assert_eq!(zmien(p24, true), 1, "nevhodný režim jadra – jediná zmena (KLÍČ), Domov bez nej");
        assert_eq!(Rezim::z(&p50).kratko(), "1920x1080@50");
        assert_eq!(r(1920, 1080, 23.976, 74_176).kratko(), "1920x1080@23.976");
    }

    /// H66: postup nastavenia na falošnom rozhraní jadra – zapisuje volania (príznaky, objekty) a odpovedá ako jadro.
    #[test]
    fn h66_postup_na_falosnom_rozhrani() {
        use std::cell::{Cell, RefCell};
        const CRTC: u32 = 41;
        const KON: u32 = 33;
        const ROVINA: u32 = 31;
        let rovina = [(ROVINA, vec![(16, 77u64), (20, CRTC as u64)])];
        type Volania = RefCell<Vec<(u32, Vec<u32>)>>;
        /// pôvodná cesta: blob MODE_ID (počíta sa) a zmeny CRTC, konektora a roviny
        fn s_rezimom(blobov: &Cell<u32>, ok: bool) -> impl FnOnce() -> io::Result<ZoznamZmien> + '_ {
            move || {
                blobov.set(blobov.get() + 1);
                if !ok {
                    return Err(io::Error::other("CREATEPROPBLOB"));
                }
                Ok(vec![
                    (CRTC, vec![(23, 99u64), (22, 1)]),
                    (KON, vec![(19, CRTC as u64)]),
                    (ROVINA, vec![(16, 77u64), (20, CRTC as u64)]),
                ])
            }
        }
        /// jadro: zapisuje volania (príznaky, objekty), `odpoved(príznaky)` rozhodne – nanečisto EINVAL, naostro EBUSY
        fn jadro(volania: &Volania, odpoved: fn(u32) -> bool) -> impl Fn(&Zmeny, u32) -> io::Result<()> + '_ {
            move |z: &Zmeny, p: u32| {
                volania.borrow_mut().push((p, z.iter().map(|o| o.0).collect()));
                match (odpoved(p), p & ATOMIC_TEST_ONLY != 0) {
                    (true, _) => Ok(()),
                    (false, true) => Err(io::Error::from_raw_os_error(22)),
                    (false, false) => Err(io::Error::from_raw_os_error(16)),
                }
            }
        }
        let cela = vec![CRTC, KON, ROVINA];
        let vsetko = |_: u32| true;

        // 1. rovnaký režim: len rovina, nanečisto a naostro, nikdy ALLOW_MODESET; blob sa nevytvorí
        let (v, b) = (RefCell::new(Vec::new()), Cell::new(0));
        let r = postup_nastavenia(Ok(()), &rovina, s_rezimom(&b, true), jadro(&v, vsetko)).unwrap();
        assert_eq!(r, None);
        assert_eq!(*v.borrow(), vec![(ATOMIC_TEST_ONLY, vec![ROVINA]), (0, vec![ROVINA])]);
        assert_eq!(b.get(), 0, "bez blobu MODE_ID");

        // 2. iný režim: pôvodná cesta – CRTC, konektor, rovina s ALLOW_MODESET (nanečisto, naostro)
        let (v, b) = (RefCell::new(Vec::new()), Cell::new(0));
        let r =
            postup_nastavenia(Err(DovodModesetu::InyRezim), &rovina, s_rezimom(&b, true), jadro(&v, vsetko));
        assert_eq!(r.unwrap(), Some(DovodModesetu::InyRezim));
        let s_modesetom = ATOMIC_TEST_ONLY | ATOMIC_ALLOW_MODESET;
        assert_eq!(*v.borrow(), vec![(s_modesetom, cela.clone()), (ATOMIC_ALLOW_MODESET, cela.clone())]);
        assert_eq!(b.get(), 1);

        // 3. rovnaký režim, ale jadro bez ALLOW_MODESET odmietne (ovládač chce modeset – „requires full modeset“):
        //    naostro bez modesetu sa nič nepošle, pôvodná cesta
        let (v, b) = (RefCell::new(Vec::new()), Cell::new(0));
        let len_s_modesetom = |p: u32| p & ATOMIC_ALLOW_MODESET != 0;
        let r = postup_nastavenia(Ok(()), &rovina, s_rezimom(&b, true), jadro(&v, len_s_modesetom));
        assert_eq!(r.unwrap(), Some(DovodModesetu::SkuskaZlyhala));
        assert_eq!(
            *v.borrow(),
            vec![
                (ATOMIC_TEST_ONLY, vec![ROVINA]),
                (s_modesetom, cela.clone()),
                (ATOMIC_ALLOW_MODESET, cela.clone())
            ]
        );

        // 4. nanečisto prešlo, naostro nie (EBUSY) – pôvodná cesta
        let (v, b) = (RefCell::new(Vec::new()), Cell::new(0));
        let naostro_bez_nie = |p: u32| p != 0;
        let r = postup_nastavenia(Ok(()), &rovina, s_rezimom(&b, true), jadro(&v, naostro_bez_nie));
        assert_eq!(r.unwrap(), Some(DovodModesetu::SkuskaZlyhala));
        assert_eq!(v.borrow().len(), 4);
        assert_eq!(v.borrow()[2], (s_modesetom, cela.clone()));

        // 5. ani pôvodná cesta nejde (nanečisto zlyhá) – chyba, naostro sa nič nepošle
        let (v, b) = (RefCell::new(Vec::new()), Cell::new(0));
        let nic = |_: u32| false;
        let r =
            postup_nastavenia(Err(DovodModesetu::BezRezimu), &rovina, s_rezimom(&b, true), jadro(&v, nic));
        assert_eq!(r.unwrap_err().raw_os_error(), Some(22));
        assert_eq!(*v.borrow(), vec![(s_modesetom, cela.clone())]);

        // 6. blob sa nevytvoril – chyba bez ďalšieho volania jadra
        let (v, b) = (RefCell::new(Vec::new()), Cell::new(0));
        let r = postup_nastavenia(
            Err(DovodModesetu::StavNeznamy),
            &rovina,
            s_rezimom(&b, false),
            jadro(&v, vsetko),
        );
        assert!(r.is_err());
        assert!(v.borrow().is_empty());
        assert_eq!(b.get(), 1);
    }

    /// H145: buffer šetriča pri zapnutom obraze len rovinou (bez ALLOW_MODESET), pri čiernom zapnutie CRTC bez zmeny
    /// režimu, pri vypnutom so zmenou režimu (ako doteraz pri zapnutí obrazu).
    #[test]
    fn h145_zapnutie_setrica_podla_stavu() {
        assert_eq!(zapnutie_setrica(StavObrazu::Zapnuty), (false, false));
        assert_eq!(zapnutie_setrica(StavObrazu::Cierny), (true, false));
        assert_eq!(zapnutie_setrica(StavObrazu::Vypnuty), (true, true));
    }

    /// H145: návrat hlavnej roviny na buffer Domova na falošnom rozhraní jadra – najprv nanečisto, potom naostro,
    /// obe bez ALLOW_MODESET; s ním až keď jadro rovinu bez neho odmietne.
    #[test]
    fn h145_navrat_roviny_na_falosnom_rozhrani() {
        use std::cell::RefCell;
        let rovina = [(31u32, vec![(16u32, 77u64), (20, 41)])];
        let s_modesetom = ATOMIC_TEST_ONLY | ATOMIC_ALLOW_MODESET;
        let skus = |odpoved: fn(u32) -> bool| {
            let volania = RefCell::new(Vec::new());
            let r = postup_navratu(&rovina, |z: &Zmeny, p: u32| {
                assert_eq!(z.len(), 1, "len hlavná rovina");
                volania.borrow_mut().push(p);
                if odpoved(p) { Ok(()) } else { Err(io::Error::from_raw_os_error(22)) }
            });
            (r.map_err(|e| e.raw_os_error()), volania.into_inner())
        };
        // 1. jadro rovinu prijme – nanečisto a naostro bez ALLOW_MODESET (televízor nezabliká)
        assert_eq!(skus(|_| true), (Ok(false), vec![ATOMIC_TEST_ONLY, 0]));
        // 2. bez ALLOW_MODESET nie – záloha s ním (nanečisto, naostro)
        assert_eq!(
            skus(|p| p & ATOMIC_ALLOW_MODESET != 0),
            (Ok(true), vec![ATOMIC_TEST_ONLY, s_modesetom, ATOMIC_ALLOW_MODESET])
        );
        // 3. nanečisto prešlo, naostro nie – záloha
        assert_eq!(
            skus(|p| p != 0),
            (Ok(true), vec![ATOMIC_TEST_ONLY, 0, s_modesetom, ATOMIC_ALLOW_MODESET])
        );
        // 4. nič nejde – chyba, naostro s ALLOW_MODESET sa nič nepošle
        assert_eq!(skus(|_| false), (Err(Some(22)), vec![ATOMIC_TEST_ONLY, s_modesetom]));
    }

    /// H145: šetrič na menšej rovine na virtuálnej obrazovke vkms (CI ako H66 – `SKLENIK_VKMS=1`): Domov XRGB8888
    /// v plnom rozlíšení, buffer šetriča (960 × 540 RGB565 so zväčšením; vkms zväčšenie nedovolí → RGB565 v plnom
    /// rozlíšení) nanečisto, na rovinu bez zmeny režimu a späť; čierny obraz počas šetriča vráti rovinu Domova.
    #[test]
    #[ignore]
    fn h145_setric_na_vkms() {
        if std::env::var_os("SKLENIK_VKMS").is_none() {
            println!("H145_VKMS preskočené: chýba SKLENIK_VKMS=1 (skúška mení obraz karty)");
            return;
        }
        let mut a = Kms::otvor().expect("karta KMS (vkms)");
        let rezimy = a.rezimy();
        let ri = rezimy.iter().position(|r| r.preferovany).unwrap_or(0);
        let r = rezimy[ri];
        a.nastav(ri, Kreslenie::povodne(&r)).expect("Domov");
        let (w, h) = (r.sirka as u32, r.vyska as u32);
        let kandidati = [
            Kreslenie { sirka: w / 2, vyska: h / 2, bitov: 16 },
            Kreslenie { sirka: w / 2, vyska: h / 2, bitov: 32 },
            Kreslenie { sirka: w, vyska: h, bitov: 16 },
        ];
        let Some(k) = kandidati.into_iter().find(|&k| match a.priprav_setric(k) {
            Ok(()) => true,
            Err(e) => {
                println!("H145_VKMS {}×{} ({} b) nanečisto odmietnuté: {e}", k.sirka, k.vyska, k.bitov);
                false
            }
        }) else {
            println!("H145_VKMS ovládač nedovolil žiadny buffer šetriča – šetrič ostane na buffri Domova");
            return;
        };
        assert!(!a.setric_na_rovine(), "nanečisto – rovina sa nezmenila");
        let (pamat, _, sw, sh, _) = a.pamat_setrica().expect("pamäť šetriča");
        assert_eq!((sw, sh), (k.sirka, k.vyska));
        pamat.fill(0x5A);
        a.ukaz_setric().expect("šetrič na rovinu");
        assert!(a.setric_na_rovine());
        assert_eq!(a.skry_setric().expect("späť na Domov"), Some(false), "návrat bez ALLOW_MODESET");
        assert!(!a.setric_na_rovine() && a.pamat_setrica().is_none());
        // čierny obraz počas šetriča: rovina už šetrič neukazuje, potom sa buffer len zruší
        a.priprav_setric(k).expect("znova");
        a.ukaz_setric().expect("znova na rovinu");
        a.stav_obrazu(StavObrazu::Cierny).expect("čierny");
        assert!(!a.setric_na_rovine());
        assert_eq!(a.skry_setric().expect("zrušenie"), None);
        // šetrič pri čiernom obraze – zapne obraz bez zmeny režimu
        a.priprav_setric(k).expect("pri čiernom");
        a.ukaz_setric().expect("na rovinu pri čiernom");
        assert_eq!(a.stav, StavObrazu::Zapnuty);
        a.stav_obrazu(StavObrazu::Zapnuty).expect("Zapnutý = späť na Domov");
        assert!(!a.setric_na_rovine());
        a.skry_setric().expect("zrušenie");
        println!(
            "H145_VKMS ✅ šetrič {}×{} ({} b) na rovine a späť bez ALLOW_MODESET",
            k.sirka, k.vyska, k.bitov
        );
    }

    /// **H378:** plynulé odovzdanie na vkms (CI – `SKLENIK_VKMS=1`): obrázok je v buffri pred ukázaním (`nastav_s`),
    /// `zatvor_s_obrazom` nechá snímku na hlavnej rovine aj po zatvorení karty a ďalší „proces“ ju vymení svojou bez
    /// zmeny režimu – žiadna čierna medzi nimi.
    #[test]
    #[ignore]
    fn h378_odovzdanie_s_obrazom_na_vkms() {
        if std::env::var_os("SKLENIK_VKMS").is_none() {
            println!("H378_VKMS preskočené: chýba SKLENIK_VKMS=1 (skúška mení obraz karty)");
            return;
        }
        let mut a = Kms::otvor().expect("karta KMS (vkms)");
        let rezimy = a.rezimy();
        let ri = rezimy.iter().position(|r| r.preferovany).unwrap_or(0);
        let r = rezimy[ri];
        let mut kreslene = 0;
        a.nastav_s(ri, Kreslenie::povodne(&r), &mut |pamat, _, _, _, f| {
            assert_eq!(f, XRGB8888);
            pamat.fill(0x5A);
            kreslene += 1;
        })
        .expect("nastavenie s obrázkom");
        assert_eq!(kreslene, 1, "kreslí sa raz, pred ukázaním");
        let (pamat, ..) = a.pamat().expect("pamäť");
        assert!(pamat.iter().all(|&b| b == 0x5A), "na rovine je buffer s obrázkom, nie nuly");
        let snimka = a.snimka_hlavnej_roviny().expect("hlavná rovina so snímkou");
        // strážca karty ako správca systému (H38) – inak by jadro po zatvorení obnovilo svoju konzolu fbdev
        let _strazca = a.otvor_strazcu().expect("strážca karty");
        match a.zatvor_s_obrazom() {
            Ok(()) => {}
            Err(e) => {
                println!("H378_VKMS CLOSEFB jadro nemá ({e}) – odovzdanie ako doteraz (čierna)");
                return;
            }
        }
        let mut b = Kms::otvor().expect("druhé otvorenie karty");
        assert_eq!(b.snimka_hlavnej_roviny(), Some(snimka), "obraz ostal na rovine po zatvorení karty");
        b.nastav_s(ri, Kreslenie::povodne(&r), &mut |pamat, _, _, _, _| pamat.fill(0x33)).expect("Domov");
        assert_eq!(b.posledne_nastavenie().and_then(|n| n.modeset), None, "Domov bez zmeny režimu");
        assert_ne!(b.snimka_hlavnej_roviny(), Some(snimka), "rovina ukazuje nový buffer");
        println!(
            "H378_VKMS ✅ obrázok pred ukázaním, obraz ostal po zatvorení karty, prevzatie bez zmeny režimu"
        );
    }

    /// H66: rovnaký režim bez zmeny režimu na virtuálnej obrazovke vkms (CI: ako H28 – `modprobe vkms`,
    /// `SKLENIK_VKMS=1`). Dve otvorenia karty za sebou (ako Domov → prehrávač): rovnaký režim ide bez ALLOW_MODESET,
    /// iný režim a vypnutý obraz s ním. Bez premennej sa preskočí.
    #[test]
    #[ignore]
    fn h66_rovnaky_rezim_na_vkms() {
        if std::env::var_os("SKLENIK_VKMS").is_none() {
            println!("H66_VKMS preskočené: chýba SKLENIK_VKMS=1 (skúška mení obraz karty)");
            return;
        }
        let mut a = Kms::otvor().expect("karta KMS (vkms)");
        let rezimy = a.rezimy();
        let ri = rezimy.iter().position(|r| r.preferovany).unwrap_or(0);
        let r = rezimy[ri];
        a.nastav(ri, Kreslenie::povodne(&r)).expect("prvé nastavenie");
        let n = a.posledne_nastavenie().expect("nastavenie");
        println!("H66_VKMS 1. otvorenie {}: {}", r.popis(), n.popis());
        a.nastav(ri, Kreslenie::povodne(&r)).expect("ten istý režim znova");
        let n = a.posledne_nastavenie().expect("nastavenie");
        println!("H66_VKMS ten istý proces, ten istý režim: {}", n.popis());
        assert_eq!(n.modeset, None, "ten istý režim v tom istom procese bez ALLOW_MODESET");
        // H38: zatvorenie nechá CRTC bežať (roviny vypnuté) – ďalší „proces“ režim len prevezme
        drop(a);
        let mut b = Kms::otvor().expect("druhé otvorenie karty");
        b.nastav(ri, Kreslenie::povodne(&r)).expect("druhé otvorenie, rovnaký režim");
        let n = b.posledne_nastavenie().expect("nastavenie");
        println!("H66_VKMS 2. otvorenie, rovnaký režim: {}", n.popis());
        assert_eq!(n.modeset, None, "druhé otvorenie karty v rovnakom režime bez ALLOW_MODESET");
        // iný režim: najmenší s iným rozmerom (malý buffer)
        let iny = rezimy
            .iter()
            .enumerate()
            .filter(|(_, x)| (x.sirka, x.vyska) != (r.sirka, r.vyska) && !x.prekladany)
            .min_by_key(|(_, x)| x.sirka as u32 * x.vyska as u32)
            .map(|(i, _)| i);
        if let Some(ji) = iny {
            b.nastav(ji, Kreslenie::povodne(&rezimy[ji])).expect("iný režim");
            let n = b.posledne_nastavenie().expect("nastavenie");
            println!("H66_VKMS iný režim {}: {}", rezimy[ji].popis(), n.popis());
            assert_eq!(n.modeset, Some(DovodModesetu::InyRezim));
            b.nastav(ri, Kreslenie::povodne(&r)).expect("späť");
            assert_eq!(b.posledne_nastavenie().expect("nastavenie").modeset, Some(DovodModesetu::InyRezim));
        }
        // vypnutý obraz (ACTIVE 0) – zapnutie len so zmenou režimu
        b.stav_obrazu(StavObrazu::Vypnuty).expect("vypnutý obraz");
        b.nastav(ri, Kreslenie::povodne(&r)).expect("zapnutie");
        let n = b.posledne_nastavenie().expect("nastavenie");
        println!("H66_VKMS po vypnutom obraze: {}", n.popis());
        assert_eq!(n.modeset, Some(DovodModesetu::Vypnuty));
        println!(
            "H66_VKMS ✅ rovnaký režim bez ALLOW_MODESET (aj v ďalšom otvorení karty), iný režim a zapnutie s ním"
        );
    }

    #[test]
    fn h38_poradie_krokov_odovzdania() {
        use KrokOdovzdania::*;
        // bežiaci obraz (Domov, film, stavová obrazovka): najprv čierna bez rovín, potom čierny buffer + CLOSEFB
        assert_eq!(plan_odovzdania(true, StavObrazu::Zapnuty, false), &[VypniRoviny, CiernyBuffer]);
        assert_eq!(plan_odovzdania(true, StavObrazu::Cierny, false), &[VypniRoviny, CiernyBuffer]);
        // ovládač rovinu vypnúť nedovolil – rovno čierny buffer
        assert_eq!(plan_odovzdania(true, StavObrazu::Zapnuty, true), &[CiernyBuffer]);
        assert_eq!(plan_odovzdania(true, StavObrazu::Cierny, true), &[CiernyBuffer]);
        // vypnutý CRTC alebo bez režimu – nič sa neodovzdáva (len zrušenie buffrov ako doteraz)
        assert!(plan_odovzdania(true, StavObrazu::Vypnuty, false).is_empty());
        assert!(plan_odovzdania(false, StavObrazu::Zapnuty, false).is_empty());
        assert!(plan_odovzdania(false, StavObrazu::Cierny, true).is_empty());
    }

    #[test]
    fn h28_rozlozenie_nv12_v_pamati() {
        // 1080p: krok 1920 (násobok 64), farba od 1920 × 1080, spolu 1,5 × jas
        assert_eq!(ziadost_nv12(1920, 1080).unwrap(), (1920, 1620, 1920, 1080));
        let r = rozlozenie_nv12(1920, 1080, 1920, 3_110_400).unwrap();
        assert_eq!(
            r,
            RozlozenieNv12 { sirka: 1920, vyska: 1080, krok: 1920, posun_uv: 2_073_600, dlzka: 3_110_400 }
        );
        // 1366 × 768: šírka buffra (= krok pri bpp 8) zaokrúhlená na 64
        assert_eq!(ziadost_nv12(1366, 768).unwrap(), (1408, 1152, 1366, 768));
        let r = rozlozenie_nv12(1366, 768, 1408, 1408 * 1152).unwrap();
        assert_eq!((r.krok, r.posun_uv, r.dlzka), (1408, 1408 * 768, 1408 * 1152));
        assert_eq!(r.posun_uv % 64, 0, "začiatok farby zarovnaný ako krok");
        // nepárny rozmer → párny (farba NV12 na každom druhom bode a riadku)
        assert_eq!(ziadost_nv12(721, 481).unwrap(), (768, 723, 722, 482));
        // meson zaokrúhli veľkosť na stránku, vc4 nie – obe stačia
        assert!(rozlozenie_nv12(1280, 720, 1280, 1280 * 1080).is_ok());
        assert!(rozlozenie_nv12(1280, 720, 1280, (1280 * 1080u64).next_multiple_of(4096)).is_ok());
        // ovládač dal väčší krok (násobok 64) – použije sa ten
        assert_eq!(rozlozenie_nv12(1280, 720, 1536, 1536 * 1080).unwrap().posun_uv, 1536 * 720);
        // chyby: krok nie je násobkom 64, krok kratší ako riadok, buffer menší, rozmer 0 alebo priveľký
        assert!(rozlozenie_nv12(1280, 720, 1300, 1300 * 1080).is_err());
        assert!(rozlozenie_nv12(1280, 720, 1216, 1216 * 1080).is_err());
        assert!(rozlozenie_nv12(1280, 720, 1280, 1280 * 1080 - 1).is_err());
        assert!(ziadost_nv12(0, 720).is_err());
        assert!(ziadost_nv12(1920, 0).is_err());
        assert!(ziadost_nv12(16385, 720).is_err());
        // najväčší povolený rozmer sa zmestí do u32 (16384 × 16384 × 1,5)
        let (w, h, pw, ph) = ziadost_nv12(16384, 16384).unwrap();
        assert!(rozlozenie_nv12(pw, ph, w, w as u64 * h as u64).is_ok());
    }

    /// H28: snímka NV12 v pamäti na virtuálnej obrazovke vkms (CI: `modprobe vkms enable_overlay=1`, práva na
    /// /dev/dri/card0, `SKLENIK_VKMS=1`). Bez premennej sa preskočí – na PC so skutočnou kartou nič nemení.
    /// vkms nezväčšuje (DRM_PLANE_NO_SCALING), preto hlavná rovina v plnom rozlíšení a video 1 : 1.
    #[test]
    #[ignore]
    fn h28_snimka_nv12_v_pamati_na_vkms() {
        if std::env::var_os("SKLENIK_VKMS").is_none() {
            println!("H28_VKMS preskočené: chýba SKLENIK_VKMS=1 (skúška mení obraz karty)");
            return;
        }
        let mut kms = Kms::otvor().expect("karta KMS (vkms)");
        let rezimy = kms.rezimy();
        let ri = rezimy.iter().position(|r| r.preferovany).unwrap_or(0);
        let rezim = rezimy[ri];
        println!(
            "H28_VKMS režim {} · rovina videa {:?} · video možné {}",
            rezim.popis(),
            kms.video,
            kms.video_mozne()
        );
        kms.nastav(ri, Kreslenie::povodne(&rezim)).expect("režim s hlavnou rovinou XRGB8888");
        let (w, h) = (640u32.min(rezim.sirka as u32), 360u32.min(rezim.vyska as u32));
        let mut a = kms.snimka_nv12_v_pamati(w, h).expect("snímka NV12 v pamäti");
        let r = a.rozlozenie();
        println!(
            "H28_VKMS snímka {}×{} krok {} posun_uv {} dĺžka {}",
            r.sirka, r.vyska, r.krok, r.posun_uv, r.dlzka
        );
        assert_eq!(r.krok % 64, 0);
        // vzor: jas podľa stĺpca, farba neutrálna
        let (y, krok_y, uv, krok_uv) = a.roviny();
        assert!(y.len() >= krok_y * h as usize && uv.len() >= krok_uv * h as usize / 2);
        for (i, riadok) in y.chunks_mut(krok_y).enumerate().take(h as usize) {
            for (x, b) in riadok.iter_mut().enumerate().take(w as usize) {
                *b = ((x + i) & 0xff) as u8;
            }
        }
        uv.fill(128);
        let cakaj_na_prepnutie = |kms: &mut Kms| {
            for _ in 0..20 {
                let r = sys::cakaj_na_viac(&[(kms.fd_udalosti(), 1)], 100).expect("poll");
                if r[0] & 1 != 0 && kms.udalosti().expect("udalosti").iter().any(|u| u.prepnutie) {
                    return true;
                }
            }
            false
        };
        kms.zobraz_snimku(a.fb(), (w, h), (16, 16, w, h)).expect("prvá snímka v pamäti na rovine videa");
        assert!(cakaj_na_prepnutie(&mut kms), "udalosť prepnutia po prvej snímke");
        // druhá snímka – len výmena FB_ID (ako ďalšie snímky filmu), potom zahodená ešte na obrazovke (RMFB rovinu vypne)
        let b = kms.snimka_nv12_v_pamati(w, h).expect("druhá snímka");
        kms.zobraz_snimku(b.fb(), (w, h), (16, 16, w, h)).expect("druhá snímka na rovine videa");
        assert!(cakaj_na_prepnutie(&mut kms), "udalosť prepnutia po druhej snímke");
        drop(b);
        kms.vypni_video().expect("vypnutie roviny videa po zahodení snímky na obrazovke");
        drop(a);
        println!(
            "H28_VKMS ✅ snímka NV12 v pamäti: CREATE_DUMB + ADDFB2 NV12 + MAP_DUMB, rovina videa, prepnutie, Drop"
        );
    }
}

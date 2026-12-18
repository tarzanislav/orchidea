//! R230: cesta zvuku na kartách ASoC s DPCM (Amlogic G12A/SM1 – Odroid C4, X96): vlastný klient ovládacích prvkov
//! ALSA (`/dev/snd/controlCN`) bez knižníc.
//!
//! Zvuková karta „axg-sound-card“ má prednú časť (FRDDR – čítanie z pamäte) a zadnú (TDM → TOHDMITX → HDMI)
//! spojené len cez prepínače v jadre. Kým ich nikto nenastaví, otvorenie PCM skončí „no backend DAIs enabled“
//! (EINVAL) – presne to ukázal Odroid C4 26. 11. Cestu KLÍČ odvodí z popisu hardvéru (`audio-routing`:
//! „TDMOUT_B IN 0“ ← „FRDDR_A OUT 1“) a nastaví: FRDDR_A SRC 1 EN, FRDDR_A SINK 1 SEL = OUT n, TDMOUT_x SRC SEL =
//! IN m, TOHDMITX I2S SRC = I2S x, TOHDMITX I2S OUT EN.

use std::ffi::{c_long, c_ulong};
use std::fs::OpenOptions;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

use crate::sys;

const fn io_u(smer: u32, nr: u32, velkost: usize) -> c_ulong {
    ((smer << 30) | ((velkost as u32) << 16) | ((b'U' as u32) << 8) | nr) as c_ulong
}

/// `struct snd_ctl_elem_id`
#[repr(C)]
#[derive(Clone, Copy)]
struct ElemId {
    numid: u32,
    iface: i32,
    device: u32,
    subdevice: u32,
    meno: [u8; 44],
    index: u32,
}

/// `struct snd_ctl_elem_list`
#[repr(C)]
#[derive(Clone, Copy)]
struct ElemList {
    offset: u32,
    space: u32,
    used: u32,
    count: u32,
    pids: *mut ElemId,
    _vyhradene: [u8; 50],
}

#[repr(C, align(8))]
#[derive(Clone, Copy)]
struct Unia128([u8; 128]);

/// `struct snd_ctl_elem_info`
#[repr(C)]
#[derive(Clone, Copy)]
struct ElemInfo {
    id: ElemId,
    typ: i32,
    access: u32,
    count: u32,
    owner: i32,
    hodnota: Unia128,
    _vyhradene: [u8; 64],
}

const HODNOTA_B: usize = 128 * size_of::<c_long>();

#[repr(C, align(8))]
#[derive(Clone, Copy)]
struct UniaHodnoty([u8; HODNOTA_B]);

/// `struct snd_ctl_elem_value`
#[repr(C)]
#[derive(Clone, Copy)]
struct ElemValue {
    id: ElemId,
    indirect: u32,
    hodnota: UniaHodnoty,
    _vyhradene: [u8; 128],
}

const _: () = assert!(size_of::<ElemId>() == 64);
const _: () = assert!(size_of::<ElemInfo>() == 272);
#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<ElemList>() == 80 && size_of::<ElemValue>() == 1224);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<ElemList>() == 72 && size_of::<ElemValue>() == 712);

const ELEM_LIST: c_ulong = io_u(3, 0x10, size_of::<ElemList>());
const ELEM_INFO: c_ulong = io_u(3, 0x11, size_of::<ElemInfo>());
const ELEM_WRITE: c_ulong = io_u(3, 0x13, size_of::<ElemValue>());
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H239: len prehrávač (64-bit)
const ELEM_READ: c_ulong = io_u(3, 0x12, size_of::<ElemValue>());

const TYP_BOOL: i32 = 1;
const TYP_CELE: i32 = 2;
const TYP_VYCET: i32 = 3;
/// `SNDRV_CTL_ELEM_TYPE_IEC958` – hodnota je `struct snd_aes_iec958` (stav kanála 24 bajtov na začiatku).
/// **14. 12.:** hodnota 5 podľa `include/uapi/sound/asound.h` (Linux 6.18.64); do 13. 12. tu chybne bolo 4
/// (`SNDRV_CTL_ELEM_TYPE_BYTES`) – na 02 X96 Max Plus preto „nečakaný typ 5“ a priechod cez I2S sa nespustil.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H239: len prehrávač (64-bit)
const TYP_IEC958: i32 = 5;

/// **H239:** prvok stavu kanála IEC 60958 ovládača HDMI (`hdmi-codec`, Linux 5.13+ – „IEC958 Playback Default“).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H239: len prehrávač (64-bit)
pub const PRVOK_STAVU_KANALA: &str = "IEC958 Playback Default";
/// IEC 60958-3, bajt 0 bit 1: údaje nie sú lineárne PCM (priechod IEC 61937).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H239: len prehrávač (64-bit)
pub const AES0_NIE_PCM: u8 = 0x02;

/// **H239:** predvolený stav kanála spotrebiteľský PCM (ako `snd_pcm_create_iec958_consumer_default` v jadre):
/// bez ochrany kopírovania, frekvencia a dĺžka slova „neuvedené“ – doplní ich jadro pri `hw_params` podľa prúdu.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H239: len prehrávač (64-bit)
pub fn stav_pcm_predvoleny() -> [u8; 24] {
    let mut s = [0u8; 24];
    s[0] = 0x04;
    s[3] = 0x01;
    s
}

/// **H239:** karta ALSA zo zariadenia PCM (`pcmC0D0p` → `0`).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H239: len prehrávač (64-bit)
pub fn karta_zariadenia(zariadenie: &str) -> Option<String> {
    let z = zariadenie.strip_prefix("pcmC")?;
    let (k, _) = z.split_once('D')?;
    (!k.is_empty() && k.bytes().all(|b| b.is_ascii_digit())).then(|| k.to_string())
}

/// **H239 – bit „nie PCM“ pri priechode cez I2S (Amlogic TOHDMITX):** ovládač HDMI dáva televízoru stav kanála
/// z prvku [`PRVOK_STAVU_KANALA`] (nie zo vzoriek ako vc4). `stav` = `Some` (priechod – stav z jadra prehrávania
/// s bitom „nie PCM“ a frekvenciou linky) sa zapíše pred otvorením PCM; `None` (PCM) – ak prvok ostal „nie PCM“
/// (predošlý priechod, pád prehrávača), vráti sa [`stav_pcm_predvoleny`]. Vráti popis do denníka; `None` = nič sa
/// nemenilo (PCM bez zvyšku priechodu). Karta bez prvku: `Some("… chýba")` len pri priechode. **H244:** druhá
/// hodnota `true` = stav sa zapísal do každého prvku (priechod sa smie spustiť len vtedy).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H239: len prehrávač (64-bit)
pub fn stav_kanala_hdmi(karta: &str, stav: Option<&[u8; 24]>) -> (Option<String>, bool) {
    let f = match OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(0o2000000)
        .open(format!("/dev/snd/controlC{karta}"))
    {
        Ok(f) => f,
        Err(e) => {
            return (stav.map(|_| format!("stav kanála: ovládanie karty sa nedá otvoriť ({e})")), false);
        }
    };
    let fd = f.as_raw_fd();
    let mut l =
        ElemList { offset: 0, space: 0, used: 0, count: 0, pids: std::ptr::null_mut(), _vyhradene: [0; 50] };
    if sys::ioctl_raz(fd, ELEM_LIST, &mut l).is_err() {
        return (stav.map(|_| "stav kanála: zoznam prvkov zlyhal".to_string()), false);
    }
    let mut idy = vec![prazdne_id(); l.count as usize];
    l.space = l.count;
    l.pids = idy.as_mut_ptr();
    if sys::ioctl_raz(fd, ELEM_LIST, &mut l).is_err() {
        return (stav.map(|_| "stav kanála: zoznam prvkov zlyhal".to_string()), false);
    }
    idy.truncate(l.used as usize);
    let prvky: Vec<ElemId> = idy.into_iter().filter(|i| meno(i) == PRVOK_STAVU_KANALA).collect();
    if prvky.is_empty() {
        let t = format!("stav kanála: prvok „{PRVOK_STAVU_KANALA}“ karta {karta} nemá – priechod nie (H244)");
        return (stav.map(|_| t), false);
    }
    let (mut casti, mut zlyhalo) = (Vec::new(), false);
    for id in &prvky {
        let mut v =
            ElemValue { id: *id, indirect: 0, hodnota: UniaHodnoty([0; HODNOTA_B]), _vyhradene: [0; 128] };
        let mut info = ElemInfo {
            id: *id,
            typ: 0,
            access: 0,
            count: 0,
            owner: 0,
            hodnota: Unia128([0; 128]),
            _vyhradene: [0; 64],
        };
        if sys::ioctl_raz(fd, ELEM_INFO, &mut info).is_err() || info.typ != TYP_IEC958 {
            casti.push(format!("zariadenie {}: nečakaný typ {}", id.device, info.typ));
            zlyhalo = true;
            continue;
        }
        let novy = match stav {
            Some(s) => *s,
            None => {
                // PCM: len keď prvok ostal „nie PCM“ (inak nič – stav nastavuje jadro ako doteraz)
                if sys::ioctl_raz(fd, ELEM_READ, &mut v).is_err() || v.hodnota.0[0] & AES0_NIE_PCM == 0 {
                    continue;
                }
                stav_pcm_predvoleny()
            }
        };
        v.hodnota.0[..24].copy_from_slice(&novy);
        casti.push(match sys::ioctl_raz(fd, ELEM_WRITE, &mut v) {
            Ok(_) => format!(
                "zariadenie {} = {} ({:02x} {:02x} {:02x} {:02x} {:02x})",
                id.device,
                if novy[0] & AES0_NIE_PCM != 0 { "nie PCM" } else { "PCM" },
                novy[0],
                novy[1],
                novy[2],
                novy[3],
                novy[4]
            ),
            Err(e) => {
                zlyhalo = true;
                format!("zariadenie {}: zápis zlyhal ({e})", id.device)
            }
        });
    }
    ((!casti.is_empty()).then(|| format!("stav kanála HDMI (H239): {}", casti.join(" · "))), !zlyhalo)
}

fn prazdne_id() -> ElemId {
    ElemId { numid: 0, iface: 0, device: 0, subdevice: 0, meno: [0; 44], index: 0 }
}

fn meno(id: &ElemId) -> String {
    let n = id.meno.iter().position(|&b| b == 0).unwrap_or(44);
    String::from_utf8_lossy(&id.meno[..n]).into_owned()
}

/// Požadovaná hodnota prvku.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hodnota {
    Zapnute,
    /// H274: prepínač vypnutý (zosilnenie TDMOUT pri priechode)
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    Vypnute,
    Polozka(String),
}

/// R230: cesta z popisu hardvéru – dvojice (cieľ, zdroj) z `audio-routing` (reťazce oddelené nulou).
pub fn dvojice_cesty(surove: &[u8]) -> Vec<(String, String)> {
    let r: Vec<String> = surove
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect();
    r.chunks_exact(2).map(|p| (p[0].clone(), p[1].clone())).collect()
}

/// R230: pravidlá pre prednú časť `predna` (napr. „FRDDR_A“) podľa cesty: zdroj „FRDDR_A OUT n“ → cieľ
/// „TDMOUT_x IN m“ → TOHDMITX „I2S x“.
pub fn pravidla(cesta: &[(String, String)], predna: &str) -> Vec<(String, Hodnota)> {
    let mut v = Vec::new();
    let predpona = format!("{predna} OUT ");
    let Some((ciel, zdroj)) =
        cesta.iter().find(|(c, z)| z.starts_with(&predpona) && c.starts_with("TDMOUT_"))
    else {
        return v;
    };
    let vystup = zdroj.trim_start_matches(&predpona).trim();
    let Some((tdm, vstup)) = ciel.split_once(' ') else { return v };
    let pismeno = tdm.trim_start_matches("TDMOUT_");
    v.push((format!("{predna} SRC 1 EN Switch"), Hodnota::Zapnute));
    v.push((format!("{predna} SINK 1 SEL"), Hodnota::Polozka(format!("OUT {vystup}"))));
    v.push((format!("{tdm} SRC SEL"), Hodnota::Polozka(vstup.trim().to_string())));
    v.push(("TOHDMITX I2S SRC".into(), Hodnota::Polozka(format!("I2S {pismeno}"))));
    v.push(("TOHDMITX I2S OUT EN Switch".into(), Hodnota::Zapnute));
    v
}

/// R230: nastaví cestu zvuku pre zariadenie `pcmCkDdp` (predná časť FRDDR_A/B/C podľa čísla zariadenia), ak karta
/// takú cestu má. Vráti popis do záznamu alebo None (karta bez prepínačov cesty, napr. vc4 na RPi).
pub fn nastav_cestu(karta: &str, zariadenie: u32) -> Option<String> {
    let surove = std::fs::read("/proc/device-tree/sound/audio-routing").ok()?;
    let predna = format!("FRDDR_{}", (b'A' + zariadenie.min(2) as u8) as char);
    let pravidla = pravidla(&dvojice_cesty(&surove), &predna);
    if pravidla.is_empty() {
        return Some(format!("cesta zvuku: popis hardvéru nemá cestu z {predna} do TDMOUT"));
    }
    let f = match OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(0o2000000)
        .open(format!("/dev/snd/controlC{karta}"))
    {
        Ok(f) => f,
        Err(e) => return Some(format!("cesta zvuku: ovládanie karty sa nedá otvoriť ({e})")),
    };
    let fd = f.as_raw_fd();
    // zoznam prvkov
    let mut l =
        ElemList { offset: 0, space: 0, used: 0, count: 0, pids: std::ptr::null_mut(), _vyhradene: [0; 50] };
    if let Err(e) = sys::ioctl_raz(fd, ELEM_LIST, &mut l) {
        return Some(format!("cesta zvuku: zoznam prvkov zlyhal ({e})"));
    }
    let mut idy = vec![prazdne_id(); l.count as usize];
    l.space = l.count;
    l.pids = idy.as_mut_ptr();
    if let Err(e) = sys::ioctl_raz(fd, ELEM_LIST, &mut l) {
        return Some(format!("cesta zvuku: zoznam prvkov zlyhal ({e})"));
    }
    idy.truncate(l.used as usize);
    let mut casti = Vec::new();
    for (nazov, chcem) in &pravidla {
        // X96 26. 11.: prepínač výstupu TOHDMITX sa volá „TOHDMITX Switch“ (nie „… I2S OUT EN Switch“) – bez
        // neho cesta nie je celá, zadná časť nedostane takt a zápis po 10 s skončí EIO
        let nahrady: &[&str] = if nazov == "TOHDMITX I2S OUT EN Switch" { &["TOHDMITX Switch"] } else { &[] };
        let Some(id) = idy
            .iter()
            .find(|i| meno(i) == *nazov)
            .or_else(|| nahrady.iter().find_map(|n| idy.iter().find(|i| meno(i) == *n)))
        else {
            casti.push(format!("{nazov}: chýba"));
            continue;
        };
        let skutocne = meno(id);
        casti.push(match nastav(fd, id, chcem) {
            Ok(t) => format!("{skutocne} = {t}"),
            Err(e) => format!("{skutocne}: {e}"),
        });
    }
    let chybaju = casti.iter().filter(|c| c.ends_with(": chýba")).count();
    let mut t = format!("cesta zvuku (R230): {}", casti.join(" · "));
    if chybaju > 0 {
        // pre rozbor: aké prvky karta má
        let mena: Vec<String> = idy.iter().map(meno).filter(|m| !m.is_empty()).take(40).collect();
        t += &format!(" · prvky karty: {}", mena.join(", "));
    }
    Some(t)
}

/// **H274 – prvky cesty zvuku do HDMI (Amlogic):** hodnoty prvkov karty, ktorých meno začína niektorou z `predpony`
/// (napr. „TDMOUT_B“, „TOHDMITX“) – „meno=hodnota“ (prepínač 0/1, číslo, položka zoznamu). Formátovač TDMOUT na
/// SM1 má zosilnenie („Gain Enable Switch“, „Lane N Volume“) – zapnuté by zmenilo každé slovo IEC 61937; pri
/// `vypni_zisk` sa zapnutý prepínač zosilnenia vypne (priechod musí byť bitovo presný). `None` = karta sa nedá otvoriť.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H274: len prehrávač (64-bit)
pub fn hodnoty_prvkov(karta: &str, predpony: &[&str], vypni_zisk: bool) -> Option<String> {
    let f = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(0o2000000)
        .open(format!("/dev/snd/controlC{karta}"))
        .ok()?;
    let fd = f.as_raw_fd();
    let mut l =
        ElemList { offset: 0, space: 0, used: 0, count: 0, pids: std::ptr::null_mut(), _vyhradene: [0; 50] };
    sys::ioctl_raz(fd, ELEM_LIST, &mut l).ok()?;
    let mut idy = vec![prazdne_id(); l.count as usize];
    l.space = l.count;
    l.pids = idy.as_mut_ptr();
    sys::ioctl_raz(fd, ELEM_LIST, &mut l).ok()?;
    idy.truncate(l.used as usize);
    let mut casti = Vec::new();
    for id in idy.iter().filter(|i| predpony.iter().any(|p| meno(i).starts_with(p))) {
        let m = meno(id).replace(' ', "_");
        let hodnota = match citaj(fd, id) {
            Ok(h) => h,
            Err(e) => {
                casti.push(format!("{m}=?({e})"));
                continue;
            }
        };
        let zisk = meno(id).ends_with("Gain Enable Switch");
        if vypni_zisk && zisk && hodnota != "0" {
            let vysledok = nastav(fd, id, &Hodnota::Vypnute).map_or_else(|e| e, |_| "vypnute".into());
            casti.push(format!("{m}={hodnota}→{vysledok}"));
        } else {
            casti.push(format!("{m}={hodnota}"));
        }
    }
    Some(casti.join(" "))
}

/// H274: hodnota prvku ako text (prepínač a číslo – hodnoty oddelené „/“, zoznam – meno položky).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H274: len prehrávač (64-bit)
fn citaj(fd: i32, id: &ElemId) -> Result<String, String> {
    let mut info = ElemInfo {
        id: *id,
        typ: 0,
        access: 0,
        count: 0,
        owner: 0,
        hodnota: Unia128([0; 128]),
        _vyhradene: [0; 64],
    };
    sys::ioctl_raz(fd, ELEM_INFO, &mut info).map_err(|e| format!("info {e}"))?;
    let mut v =
        ElemValue { id: *id, indirect: 0, hodnota: UniaHodnoty([0; HODNOTA_B]), _vyhradene: [0; 128] };
    sys::ioctl_raz(fd, ELEM_READ, &mut v).map_err(|e| format!("čítanie {e}"))?;
    let pocet = (info.count as usize).clamp(1, 8);
    match info.typ {
        TYP_BOOL | TYP_CELE => {
            let l = size_of::<c_long>();
            let h: Vec<String> = (0..pocet)
                .map(|i| {
                    let mut b = [0u8; 8];
                    b[..l].copy_from_slice(&v.hodnota.0[i * l..(i + 1) * l]);
                    c_long::from_ne_bytes(b[..l].try_into().unwrap_or([0; size_of::<c_long>()])).to_string()
                })
                .collect();
            Ok(h.join("/"))
        }
        TYP_VYCET => {
            let k = u32::from_ne_bytes(v.hodnota.0[0..4].try_into().unwrap_or([0; 4]));
            let mut i2 = info;
            i2.hodnota.0[4..8].copy_from_slice(&k.to_ne_bytes());
            sys::ioctl_raz(fd, ELEM_INFO, &mut i2).map_err(|e| format!("položka {e}"))?;
            let n = &i2.hodnota.0[8..72];
            let d = n.iter().position(|&b| b == 0).unwrap_or(64);
            Ok(String::from_utf8_lossy(&n[..d]).replace(' ', "_"))
        }
        t => Err(format!("typ {t}")),
    }
}

fn nastav(fd: i32, id: &ElemId, chcem: &Hodnota) -> Result<String, String> {
    let mut info = ElemInfo {
        id: *id,
        typ: 0,
        access: 0,
        count: 0,
        owner: 0,
        hodnota: Unia128([0; 128]),
        _vyhradene: [0; 64],
    };
    sys::ioctl_raz(fd, ELEM_INFO, &mut info).map_err(|e| format!("informácie zlyhali ({e})"))?;
    let mut v =
        ElemValue { id: *id, indirect: 0, hodnota: UniaHodnoty([0; HODNOTA_B]), _vyhradene: [0; 128] };
    let pocet = (info.count as usize).clamp(1, 128);
    let popis = match (info.typ, chcem) {
        (TYP_BOOL | TYP_CELE, Hodnota::Zapnute) => {
            let l = size_of::<c_long>();
            for i in 0..pocet {
                v.hodnota.0[i * l..(i + 1) * l].copy_from_slice(&(1 as c_long).to_ne_bytes());
            }
            "zapnuté".to_string()
        }
        (TYP_BOOL | TYP_CELE, Hodnota::Vypnute) => "vypnuté".to_string(),
        (TYP_VYCET, Hodnota::Polozka(text)) => {
            let poloziek = u32::from_ne_bytes(info.hodnota.0[0..4].try_into().unwrap_or([0; 4]));
            let mut najdena = None;
            let mut mena = Vec::new();
            for k in 0..poloziek.min(64) {
                let mut i2 = info;
                i2.hodnota.0[4..8].copy_from_slice(&k.to_ne_bytes());
                if sys::ioctl_raz(fd, ELEM_INFO, &mut i2).is_ok() {
                    let n = &i2.hodnota.0[8..72];
                    let d = n.iter().position(|&b| b == 0).unwrap_or(64);
                    let m = String::from_utf8_lossy(&n[..d]).into_owned();
                    if m == *text {
                        najdena = Some(k);
                    }
                    mena.push(m);
                }
            }
            let k = najdena.ok_or_else(|| format!("položka „{text}“ nie je (má {})", mena.join("/")))?;
            for i in 0..pocet {
                v.hodnota.0[i * 4..(i + 1) * 4].copy_from_slice(&k.to_ne_bytes());
            }
            text.clone()
        }
        (t, _) => return Err(format!("nečakaný typ prvku {t}")),
    };
    sys::ioctl_raz(fd, ELEM_WRITE, &mut v).map_err(|e| format!("zápis zlyhal ({e})"))?;
    Ok(popis)
}

/// **H271 – registre vysielača HDMI pre zvuk (dw-hdmi, Amlogic):** meno a adresa v mape registrov jadra
/// (`drivers/gpu/drm/bridge/synopsys/dw-hdmi.h`, Linux 6.18.64; Amlogic `meson_dw_hdmi` – posun 0).
///
/// **H310b:** poradie podľa dôležitosti – správa zo skúšky 17. 12. mala riadky skrátené na 260 znakov a N/CTS,
/// InfoFrame aj stav kanála ostali za hranicou (videli sa len ID a prvé 3 registre zvuku). Teraz najprv takt zvuku
/// (N, CTS), vzorkovač I2S a NLPCM, hlavička paketov a InfoFrame, stav kanála; verzia vysielača (nemení sa) na konci.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H271: len prehrávač (64-bit)
pub const REGISTRE_ZVUKU_HDMI: [(&str, u32); 36] = [
    // takt zvuku (ACR): N a CTS – pri automatickom CTS (CTS3 bit 4 = 0) vysielač CTS meria (H271: 140626)
    ("AUD_N1", 0x3200),
    ("AUD_N2", 0x3201),
    ("AUD_N3", 0x3202),
    ("AUD_CTS1", 0x3203),
    ("AUD_CTS2", 0x3204),
    ("AUD_CTS3", 0x3205),
    // vzorkovač I2S (šírka, NLPCM) a takt vstupu
    ("AUD_CONF0", 0x3100),
    ("AUD_CONF1", 0x3101),
    ("AUD_CONF2", 0x3103),
    ("AUD_INPUTCLKFS", 0x3206),
    // H274: stav vzorkovača zvuku (prerušenia FIFO – čítanie ich nemaže) a takt zvuku vo vysielači
    ("IH_AS_STAT0", 0x0103),
    ("AUD_INT", 0x3102),
    ("MC_CLKDIS", 0x4001),
    // hlavička paketov zvuku a InfoFrame zvuku (CTA-861: CC, CT, SF, CA)
    ("FC_AUDSCONF", 0x1063),
    ("FC_AUDICONF0", 0x1025),
    ("FC_AUDICONF1", 0x1026),
    ("FC_AUDICONF2", 0x1027),
    ("FC_AUDICONF3", 0x1028),
    ("FC_AUDSV", 0x1065),
    ("FC_AUDSU", 0x1066),
    ("FC_AUDSCHNLS0", 0x1067),
    ("FC_AUDSCHNLS1", 0x1068),
    ("FC_AUDSCHNLS2", 0x1069),
    ("FC_AUDSCHNLS3", 0x106A),
    ("FC_AUDSCHNLS4", 0x106B),
    ("FC_AUDSCHNLS7", 0x106E),
    ("FC_AUDSCHNLS8", 0x106F),
    ("FC_DATAUTO3", 0x10B7),
    // H274: verzia a výbava vysielača (DESIGN_ID 0x21 = 2.10a – od nej vkladanie PCUV; CONFIG0 bit 4 = I2S)
    ("DESIGN_ID", 0x0000),
    ("REVISION_ID", 0x0001),
    ("PRODUCT_ID0", 0x0002),
    ("PRODUCT_ID1", 0x0003),
    ("CONFIG0_ID", 0x0004),
    ("CONFIG1_ID", 0x0005),
    ("CONFIG2_ID", 0x0006),
    ("CONFIG3_ID", 0x0007),
];

/// **H310b:** N a CTS z bajtov registrov AUD_N1–3 a AUD_CTS1–3 (dw-hdmi: N 20 bitov, CTS 20 bitov, CTS3 bit 4 =
/// ručné CTS) – text `N=24576 CTS=74250 cts=auto|rucne` na začiatok riadku. HDMI 1.4b tab. 7-1 až 7-3: pri 74,25 MHz
/// 48 kHz N 6144 / CTS 74250, 192 kHz N 24576 / CTS 74250; pri 74,25/1,001 MHz 48 kHz N 11648 / CTS 140625.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H271: len prehrávač (64-bit)
pub fn n_a_cts(n: [u8; 3], cts: [u8; 3]) -> String {
    let nn = u32::from(n[2] & 0x0F) << 16 | u32::from(n[1]) << 8 | u32::from(n[0]);
    let cc = u32::from(cts[2] & 0x0F) << 16 | u32::from(cts[1]) << 8 | u32::from(cts[0]);
    format!("N={nn} CTS={cc} cts={}", if cts[2] & 0x10 != 0 { "rucne" } else { "auto" })
}

/// **H324:** frekvencia vzoriek z kódu v bajte 3 stavu kanála IEC 60958-3 (bity 24–27; register FC_AUDSCHNLS7 –
/// jadro doň zapisuje frekvenciu prúdu pri `hw_params`); `None` = neuvedená alebo neznáma.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H271: len prehrávač (64-bit)
pub fn frekvencia_z_kodu(kod: u8) -> Option<u32> {
    Some(match kod & 0x0F {
        0x0 => 44_100,
        0x2 => 48_000,
        0x3 => 32_000,
        0x8 => 88_200,
        0xA => 96_000,
        0xC => 176_400,
        0xE => 192_000,
        _ => return None,
    })
}

/// **H324 – kontrola taktu zvuku vysielača HDMI jedným pohľadom:** `fs=192000 tmds_khz=74251 nlpcm=1 sirka=24`.
/// Takt linky TMDS vypočítaný späť z N a zmeraného CTS (HDMI 1.4b, 7.2: `128 · fs = f_TMDS · N / CTS`, teda
/// `f_TMDS = CTS · 128 · fs / N`) – má sedieť s režimom obrazovky (1080p24: 74250, 1080p23,976: 74176, 1080p50/60:
/// 148500, 4K30: 297000 kHz; pri 4K60 4:2:0 297000). `tmds_khz=-` = CTS ešte nezmerané (prúd nebeží) alebo
/// frekvencia neuvedená. `nlpcm` = AUD_CONF2 bit 1 (priechod IEC 61937), `sirka` = šírka slova I2S (AUD_CONF1).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H271: len prehrávač (64-bit)
pub fn kontrola_taktu(n: [u8; 3], cts: [u8; 3], kod_fs: u8, conf1: u8, conf2: u8) -> String {
    let nn = u64::from(n[2] & 0x0F) << 16 | u64::from(n[1]) << 8 | u64::from(n[0]);
    let cc = u64::from(cts[2] & 0x0F) << 16 | u64::from(cts[1]) << 8 | u64::from(cts[0]);
    let fs = frekvencia_z_kodu(kod_fs);
    let tmds = match fs {
        Some(f) if nn > 0 && cc > 0 => ((cc * 128 * u64::from(f) + nn * 500) / (nn * 1000)).to_string(),
        _ => "-".into(),
    };
    format!(
        "fs={} tmds_khz={tmds} nlpcm={} sirka={}",
        fs.map_or("-".into(), |f| f.to_string()),
        (conf2 >> 1) & 1,
        conf1 & 0x1F
    )
}

/// **H324:** hodnota registra `meno` z textu [`registre_zvuku_hdmi`] (`… AUD_CONF2=02 …`).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H271: len prehrávač (64-bit)
pub fn register_z_textu(text: &str, meno: &str) -> Option<u8> {
    text.split_whitespace()
        .find_map(|c| c.strip_prefix(meno).and_then(|z| z.strip_prefix('=')))
        .and_then(|h| u8::from_str_radix(h, 16).ok())
}

/// **H324 – poistka proti šumu:** priechod cez I2S sa smie spustiť len vtedy, keď vysielač HDMI má po `hw_params`
/// zapnutý bit NLPCM (AUD_CONF2 bit 1). Bez neho by televízor dostal dávky IEC 61937 so stavom kanála „PCM“ a hral
/// ich ako **hlasný šum** ([F] 16. 12.: varianty bez NLPCM – „šum“). `registre` = text [`registre_zvuku_hdmi`]
/// prečítaný po otvorení a príprave zariadenia; `None` (debugfs nie je) alebo register chýba = nedá sa overiť → `Ok`.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H271: len prehrávač (64-bit)
pub fn over_nlpcm(registre: Option<&str>) -> Result<(), String> {
    match registre.and_then(|r| register_z_textu(r, "AUD_CONF2")) {
        Some(c) if c & 0x02 == 0 => Err(format!(
            "vysielač HDMI nemá zapnutý NLPCM (AUD_CONF2={c:02x}) – televízor by hral šum; priechod cez I2S nie (H324)"
        )),
        _ => Ok(()),
    }
}

/// **H271:** priečinok mapy registrov vysielača HDMI v debugfs (`…/regmap/<zariadenie>hdmi-tx…`); `None` – jadro
/// ho nemá (iná doska, debugfs nie je pripojený).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H271: len prehrávač (64-bit)
pub fn priecinok_registrov_hdmi(koren: &std::path::Path) -> Option<std::path::PathBuf> {
    let mut d: Vec<_> = std::fs::read_dir(koren.join("sys/kernel/debug/regmap"))
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.contains("hdmi-tx")))
        .filter(|p| p.join("registers").is_file())
        .collect();
    d.sort();
    d.into_iter().next()
}

/// **H271:** prečíta len vybrané registre z debugfs `registers` (riadky pevnej dĺžky „adresa: hodnota“). Jadro pri
/// posune v súbore prečíta z hardvéru iba požadovaný register (`regmap_read_debugfs` – začiatok podľa pozície),
/// ostatné registre (napr. FIFO zbernice DDC) sa nečítajú. Vráti „MENO=hh …“ alebo `None`.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H271: len prehrávač (64-bit)
pub fn registre_zvuku_hdmi(priecinok: &std::path::Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(priecinok.join("registers")).ok()?;
    // dĺžka riadku z prvého riadku (adresa 0)
    let mut prvy = [0u8; 32];
    let n = f.read(&mut prvy).ok()?;
    let dlzka = prvy[..n].iter().position(|&b| b == b'\n')? as u64 + 1;
    let mut casti = Vec::new();
    for (meno, adresa) in REGISTRE_ZVUKU_HDMI {
        f.seek(SeekFrom::Start(u64::from(adresa) * dlzka)).ok()?;
        let mut r = vec![0u8; dlzka as usize];
        f.read_exact(&mut r).ok()?;
        let t = std::str::from_utf8(&r).ok()?.trim_end();
        let (a, v) = t.split_once(": ")?;
        if u32::from_str_radix(a, 16).ok()? != adresa {
            return None;
        }
        casti.push(format!("{meno}={v}"));
    }
    // H310b: N a CTS dekódované na začiatok (prvých 6 registrov poľa je AUD_N1–3 a AUD_CTS1–3)
    let b = |i: usize| casti[i].rsplit('=').next().and_then(|h| u8::from_str_radix(h, 16).ok());
    let n = [b(0)?, b(1)?, b(2)?];
    let cts = [b(3)?, b(4)?, b(5)?];
    // H324: frekvencia, takt TMDS spätne z N/CTS, NLPCM a šírka I2S hneď za N a CTS
    let reg = |meno: &str| REGISTRE_ZVUKU_HDMI.iter().position(|(m, _)| *m == meno).and_then(b).unwrap_or(0);
    let kontrola = kontrola_taktu(n, cts, reg("FC_AUDSCHNLS7"), reg("AUD_CONF1"), reg("AUD_CONF2"));
    Some(format!("{} {kontrola} {}", n_a_cts(n, cts), casti.join(" ")))
}

/// **H272 – výstup HDMI cez I2S len v 32 bitoch** (Amlogic S905X3 – 02 X96 Max Plus, 01 ODROID C4; vysielač
/// dw-hdmi, vstup I2S): z formátov ovládača sa vyhodí S16Le, ak je S32Le a nejde o podrámce IEC 60958 (Raspberry Pi
/// – vc4). Platí pre priechod aj PCM (aj 16-bitový zdroj ide v 32-bitovom kontajneri bez zmeny hodnôt).
///
/// [F] skúška H271 na 02, 15. 12. 2026 21:32–21:33 (film 1080p23,976 – linka 74,176 MHz, zvuk 48 kHz, N 11648):
/// CTS vo vysielači HDMI pri 32 bitoch 140626 – norma HDMI (tab. 7-3, 74,25/1,001 MHz, 48 kHz) 140625; pri
/// 16 bitoch 389040 a 424333 – hodiny zvuku zlé a nestále (16-bitový tvar je na tejto ceste chybný). Každý film,
/// ktorý vlastník na 02 počul, hral v 32 bitoch. Priechod bol ticho v 16 aj v 32 bitoch (vlastník 21:52) – zlé CTS
/// teda nie je jediná príčina ticha priechodu. Pri treťom otvorení (16 bitov po 32) 02 stratila spojenie – bez
/// 16-bitového tvaru sa tento prechod už nestane.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // H272: len prehrávač (64-bit)
pub fn len_32_bitov_i2s(formaty: &mut Vec<orchidea_media::r5::FormatVzoriekHdmi>) -> bool {
    use orchidea_media::r5::FormatVzoriekHdmi as F;
    let i2s = formaty.contains(&F::S32Le) && !formaty.contains(&F::Iec958PodramecLe);
    let pred = formaty.len();
    if i2s {
        formaty.retain(|f| *f != F::S16Le);
    }
    formaty.len() != pred
}

#[cfg(test)]
mod testy {
    use super::*;

    /// **H239:** karta zo zariadenia PCM a predvolený stav kanála PCM (bez bitu „nie PCM“, frekvencia neuvedená).
    #[test]
    fn h239_karta_a_stav_pcm() {
        assert_eq!(karta_zariadenia("pcmC0D0p").as_deref(), Some("0"));
        assert_eq!(karta_zariadenia("pcmC12D3p").as_deref(), Some("12"));
        assert_eq!(karta_zariadenia("controlC0"), None);
        assert_eq!(karta_zariadenia("pcmCxD0p"), None);
        let s = stav_pcm_predvoleny();
        assert_eq!((s[0] & AES0_NIE_PCM, s[0], s[3] & 0x0F), (0, 0x04, 0x01));
        assert_eq!(size_of::<ElemValue>() % 8, 0);
    }

    /// **14. 12.:** typy prvkov podľa `include/uapi/sound/asound.h` (SNDRV_CTL_ELEM_TYPE_BOOLEAN 1, INTEGER 2,
    /// ENUMERATED 3, BYTES 4, IEC958 5) – prvok „IEC958 Playback Default“ ovládača `hdmi-codec` má typ 5.
    #[test]
    fn typy_prvkov_podla_asound_h() {
        assert_eq!((TYP_BOOL, TYP_CELE, TYP_VYCET, TYP_IEC958), (1, 2, 3, 5));
    }

    #[test]
    fn cesta_odroid_c4() {
        // audio-routing z meson-sm1-odroid.dtsi
        let mut s = Vec::new();
        for r in [
            "TDMOUT_B IN 0",
            "FRDDR_A OUT 1",
            "TDMOUT_B IN 1",
            "FRDDR_B OUT 1",
            "TDMOUT_B IN 2",
            "FRDDR_C OUT 1",
            "TDM_B Playback",
            "TDMOUT_B OUT",
        ] {
            s.extend_from_slice(r.as_bytes());
            s.push(0);
        }
        let c = dvojice_cesty(&s);
        assert_eq!(c.len(), 4);
        let p = pravidla(&c, "FRDDR_A");
        assert_eq!(
            p,
            vec![
                ("FRDDR_A SRC 1 EN Switch".to_string(), Hodnota::Zapnute),
                ("FRDDR_A SINK 1 SEL".to_string(), Hodnota::Polozka("OUT 1".into())),
                ("TDMOUT_B SRC SEL".to_string(), Hodnota::Polozka("IN 0".into())),
                ("TOHDMITX I2S SRC".to_string(), Hodnota::Polozka("I2S B".into())),
                ("TOHDMITX I2S OUT EN Switch".to_string(), Hodnota::Zapnute),
            ]
        );
        let p = pravidla(&c, "FRDDR_C");
        assert_eq!(p[2].1, Hodnota::Polozka("IN 2".into()));
        assert!(pravidla(&c, "FRDDR_D").is_empty());
    }

    /// H271: registre zvuku HDMI z debugfs – len vybrané riadky podľa pozície, kontrola adresy, chýbajúci priečinok.
    #[test]
    fn h271_registre_zvuku_hdmi_z_debugfs() {
        let k = std::env::temp_dir().join(format!("h271-{}", std::process::id()));
        let d = k.join("sys/kernel/debug/regmap/ff600000.hdmi-tx");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::create_dir_all(k.join("sys/kernel/debug/regmap/ff800000.i2c")).unwrap();
        let mut t = String::new();
        for a in 0..=0x4001u32 {
            let v = match a {
                0x3103 => 0x02,
                0x1067 => 0x01,
                0x1025 => 0x10,
                _ => (a & 0xff) as u8,
            };
            t.push_str(&format!("{a:05x}: {v:02x}\n"));
        }
        std::fs::write(d.join("registers"), &t).unwrap();
        assert_eq!(priecinok_registrov_hdmi(&k), Some(d.clone()));
        let r = registre_zvuku_hdmi(&d).unwrap();
        // H310b: najprv N a CTS (dekódované aj surové), vzorkovač, InfoFrame; verzia vysielača na konci
        // (AUD_N1–3 = 00 01 02 → N 0x020100; AUD_CTS1–3 = 03 04 05 → CTS 0x050403, bit 4 CTS3 = 0 → auto)
        assert!(
            r.starts_with(
                "N=131328 CTS=328707 cts=auto fs=192000 tmds_khz=61512 nlpcm=1 sirka=1 AUD_N1=00 AUD_N2=01 AUD_N3=02 AUD_CTS1=03 AUD_CTS2=04 \
                 AUD_CTS3=05 AUD_CONF0=00 AUD_CONF1=01 AUD_CONF2=02 AUD_INPUTCLKFS=06 IH_AS_STAT0=03 AUD_INT=02 \
                 MC_CLKDIS=01 FC_AUDSCONF=63 FC_AUDICONF0=10 "
            ),
            "{r}"
        );
        assert!(
            r.ends_with(
                " DESIGN_ID=00 REVISION_ID=01 PRODUCT_ID0=02 PRODUCT_ID1=03 CONFIG0_ID=04 CONFIG1_ID=05 \
             CONFIG2_ID=06 CONFIG3_ID=07"
            ),
            "{r}"
        );
        assert!(
            r.contains("FC_AUDICONF0=10") && r.contains("FC_AUDSCHNLS0=01") && r.contains("FC_DATAUTO3=b7"),
            "{r}"
        );
        // posunutý súbor (iná dĺžka riadku alebo chýbajúce registre) → nič, nie zlé hodnoty
        std::fs::write(d.join("registers"), "0: 00\n1: 01\n").unwrap();
        assert_eq!(registre_zvuku_hdmi(&d), None);
        assert_eq!(priecinok_registrov_hdmi(&k.join("nie")), None);
        let _ = std::fs::remove_dir_all(&k);
    }

    /// H310b: N a CTS podľa tabuliek HDMI 1.4b (74,25 MHz: 48 kHz 6144/74250, 192 kHz 24576/74250; 74,176 MHz
    /// 48 kHz 11648/140625), ručné CTS (CTS3 bit 4), horné bity N3 a CTS3 mimo čísla.
    #[test]
    fn h310b_n_a_cts() {
        assert_eq!(n_a_cts([0x00, 0x18, 0x00], [0x0A, 0x22, 0x01]), "N=6144 CTS=74250 cts=auto");
        assert_eq!(n_a_cts([0x00, 0x60, 0x00], [0x0A, 0x22, 0x01]), "N=24576 CTS=74250 cts=auto");
        assert_eq!(n_a_cts([0x80, 0x2D, 0xF0], [0x51, 0x25, 0x12]), "N=11648 CTS=140625 cts=rucne");
    }

    /// H324: takt TMDS spätne z N a CTS (skutočné hodnoty z 02, 17. 12.: AC-3 1080p23,976 N 11648 / CTS 140626,
    /// E-AC-3 1080p24 N 24576 / CTS 74251, E-AC-3 1080p50 CTS 148501), nezmerané CTS, neznáma frekvencia; hodnota
    /// registra z textu a poistka NLPCM.
    #[test]
    fn h324_kontrola_taktu_a_nlpcm() {
        assert_eq!(
            kontrola_taktu([0x80, 0x2D, 0x00], [0x52, 0x25, 0x02], 0x02, 0x18, 0x02),
            "fs=48000 tmds_khz=74176 nlpcm=1 sirka=24"
        );
        assert_eq!(
            kontrola_taktu([0x00, 0x60, 0x00], [0x0B, 0x22, 0x01], 0x0E, 0x18, 0x02),
            "fs=192000 tmds_khz=74251 nlpcm=1 sirka=24"
        );
        assert_eq!(
            kontrola_taktu([0x00, 0x60, 0x00], [0x15, 0x44, 0x02], 0x0E, 0x15, 0x02),
            "fs=192000 tmds_khz=148501 nlpcm=1 sirka=21"
        );
        assert_eq!(
            kontrola_taktu([0x00, 0x60, 0x00], [0, 0, 0], 0x0E, 0x18, 0x00),
            "fs=192000 tmds_khz=- nlpcm=0 sirka=24"
        );
        assert_eq!(
            kontrola_taktu([0, 0x18, 0], [0x0A, 0x22, 0x01], 0x01, 0x18, 0),
            "fs=- tmds_khz=- nlpcm=0 sirka=24"
        );
        assert_eq!(frekvencia_z_kodu(0x0C), Some(176_400));
        let r = "N=1 CTS=2 cts=auto AUD_CONF1=18 AUD_CONF2=02 FC_AUDSCHNLS7=0e";
        assert_eq!(register_z_textu(r, "AUD_CONF2"), Some(0x02));
        assert_eq!(register_z_textu(r, "AUD_CONF"), None);
        assert_eq!(register_z_textu(r, "FC_AUDSCHNLS7"), Some(0x0E));
        assert!(over_nlpcm(Some(r)).is_ok());
        assert!(over_nlpcm(None).is_ok() && over_nlpcm(Some("N=1")).is_ok());
        let e = over_nlpcm(Some("AUD_CONF1=18 AUD_CONF2=00")).unwrap_err();
        assert!(e.contains("AUD_CONF2=00") && e.contains("šum"), "{e}");
    }

    /// H272: I2S (S16Le + S32Le) → len S32Le; Raspberry Pi (podrámce IEC 60958) a ovládač len s S16Le bez zmeny.
    #[test]
    fn h272_len_32_bitov_i2s() {
        use orchidea_media::r5::FormatVzoriekHdmi as F;
        let mut f = vec![F::S16Le, F::S32Le];
        assert!(len_32_bitov_i2s(&mut f));
        assert_eq!(f, vec![F::S32Le]);
        let mut f = vec![F::S16Le, F::Iec958PodramecLe];
        assert!(!len_32_bitov_i2s(&mut f));
        assert_eq!(f, vec![F::S16Le, F::Iec958PodramecLe]);
        let mut f = vec![F::S16Le];
        assert!(!len_32_bitov_i2s(&mut f));
        assert_eq!(f, vec![F::S16Le]);
    }
}

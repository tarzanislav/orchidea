//! R226: zvuk cez HDMI – vlastný zápis do ALSA (rozhranie jadra `/dev/snd/pcmC*D*p`) bez knižníc.
//!
//! Prvý krok k prehrávaču LÝRA na krabičkách: KLÍČ pri štarte zahrá krátky tón (1 kHz, −20 dBFS, 1,5 s
//! s nábehom a dobehom) a do záznamu zapíše, čo zvuková karta prijala – formát, takt vzoriek, veľkosť buffra,
//! zapísané rámce, čas a podtečenia. Čas zápisu ≈ 1,5 s dokazuje, že zvuková karta naozaj odoberá vzorky
//! taktom 48 kHz (DMA beží); či tón počuť, potvrdí človek pri televízore. Vypína ho prepínač `zvuk_hdmi=nie`.
//!
//! Formáty podľa toho, čo ovládač dovolí: 16-bit, 32-bit alebo rámce IEC 60958 (`IEC958_SUBFRAME_LE` – vyžaduje
//! ho HDMI ovládač vc4 na RPi): 24-bit vzorka v bitoch 4–27, bit platnosti, používateľský bit, bit stavu kanála
//! a parita; stav kanála podľa IEC 60958-3 (spotrebiteľský formát, lineárne PCM, 48 kHz, 24 bitov), preambula
//! bloku na každom 192. rámci.

use std::ffi::c_ulong;
use std::fs::OpenOptions;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

use crate::sys;

const fn io(smer: u32, nr: u32, velkost: usize) -> c_ulong {
    ((smer << 30) | ((velkost as u32) << 16) | ((b'A' as u32) << 8) | nr) as c_ulong
}
const PIS: u32 = 1;
const CITAJ: u32 = 2;
const CITAJ_PIS: u32 = 3;

/// Maska parametra (256 bitov).
#[repr(C)]
#[derive(Clone, Copy)]
struct Maska {
    bity: [u32; 8],
}

/// Interval parametra; príznaky: openmin, openmax, integer, empty (bity 0–3).
#[repr(C)]
#[derive(Clone, Copy)]
struct Interval {
    min: u32,
    max: u32,
    priznaky: u32,
}

/// `struct snd_pcm_hw_params` (include/uapi/sound/asound.h).
#[repr(C)]
#[derive(Clone, Copy)]
struct HwParams {
    flags: u32,
    masky: [Maska; 3],
    _mres: [Maska; 5],
    intervaly: [Interval; 12],
    _ires: [Interval; 9],
    rmask: u32,
    cmask: u32,
    info: u32,
    msbits: u32,
    rate_num: u32,
    rate_den: u32,
    fifo_size: std::ffi::c_ulong,
    _vyhradene: [u8; 64],
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<HwParams>() == 608);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<HwParams>() == 604);

/// `struct snd_xferi`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Xferi {
    vysledok: std::ffi::c_long,
    buf: *mut std::ffi::c_void,
    ramcov: std::ffi::c_ulong,
}

/// `struct snd_pcm_sw_params` – R229: štart až pri plnom buffri (nie po prvom rámci).
#[repr(C)]
#[derive(Clone, Copy)]
struct SwParams {
    tstamp_mode: i32,
    period_step: u32,
    sleep_min: u32,
    avail_min: c_ulong,
    xfer_align: c_ulong,
    start_threshold: c_ulong,
    stop_threshold: c_ulong,
    silence_threshold: c_ulong,
    silence_size: c_ulong,
    boundary: c_ulong,
    proto: u32,
    tstamp_type: u32,
    _vyhradene: [u8; 56],
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<SwParams>() == 136);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<SwParams>() == 104);

const HW_PARAMS: c_ulong = io(CITAJ_PIS, 0x11, size_of::<HwParams>());
const SW_PARAMS: c_ulong = io(CITAJ_PIS, 0x13, size_of::<SwParams>());
const PREPARE: c_ulong = io(0, 0x40, 0);
const DRAIN: c_ulong = io(0, 0x44, 0);
const WRITEI: c_ulong = io(PIS, 0x50, size_of::<Xferi>());
const DELAY: c_ulong = io(CITAJ, 0x21, size_of::<std::ffi::c_long>());

// parametre (SNDRV_PCM_HW_PARAM_*)
const P_PRISTUP: usize = 0;
const P_FORMAT: usize = 1;
const P_PODFORMAT: usize = 2;
const P_PRVY_INTERVAL: usize = 8;
const P_KANALY: usize = 10;
const P_TAKT: usize = 11;
const P_PERIODA_CAS: usize = 12;
const P_PERIODA: usize = 13;
const P_BUFFER_CAS: usize = 16;
const P_BUFFER: usize = 17;

const PRISTUP_PREKLADANY: u32 = 3; // RW_INTERLEAVED
/// Formáty (SNDRV_PCM_FORMAT_*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    S16Le = 2,
    S32Le = 10,
    Iec958 = 18,
}

impl Format {
    fn bajtov(self) -> usize {
        match self {
            Format::S16Le => 2,
            _ => 4,
        }
    }
    fn popis(self) -> &'static str {
        match self {
            Format::S16Le => "16 bitov",
            Format::S32Le => "32 bitov",
            Format::Iec958 => "rámce IEC 60958",
        }
    }
}

pub const TAKT: u32 = 48_000;
const KANALY: u32 = 2;

/// Parametre zvukovej karty; `s_casom` = R229: perióda 10–50 ms a buffer 40–250 ms (inak vyberie ovládač –
/// pri vc4 to bola najmenšia perióda a hneď podtečenie).
fn hw_params(format: Format, s_casom: bool) -> HwParams {
    // perióda okolo 10 ms a buffer do 250 ms – dosť na plynulosť, málo na oneskorenie (µs)
    let casy = s_casom.then_some(((10_000, 50_000), (40_000, 250_000)));
    hw_params_s(format, KANALY, TAKT, casy)
}

/// Parametre zvukovej karty pre `format`, počet kanálov a takt; `casy` = rozsahy periódy a buffra v µs.
fn hw_params_s(format: Format, kanalov: u32, takt: u32, casy: Option<((u32, u32), (u32, u32))>) -> HwParams {
    let plna = Maska { bity: [u32::MAX; 8] };
    let mut p = HwParams {
        flags: 0,
        masky: [plna; 3],
        _mres: [plna; 5],
        intervaly: [Interval { min: 0, max: u32::MAX, priznaky: 0 }; 12],
        _ires: [Interval { min: 0, max: u32::MAX, priznaky: 0 }; 9],
        rmask: u32::MAX,
        cmask: 0,
        info: 0,
        msbits: 0,
        rate_num: 0,
        rate_den: 0,
        fifo_size: 0,
        _vyhradene: [0; 64],
    };
    let jedna = |bit: u32| {
        let mut m = Maska { bity: [0; 8] };
        m.bity[(bit / 32) as usize] = 1 << (bit % 32);
        m
    };
    p.masky[P_PRISTUP] = jedna(PRISTUP_PREKLADANY);
    p.masky[P_FORMAT] = jedna(format as u32);
    p.masky[P_PODFORMAT] = jedna(0);
    p.intervaly[P_KANALY - P_PRVY_INTERVAL] = Interval { min: kanalov, max: kanalov, priznaky: 0b100 };
    p.intervaly[P_TAKT - P_PRVY_INTERVAL] = Interval { min: takt, max: takt, priznaky: 0b100 };
    if let Some(((pmin, pmax), (bmin, bmax))) = casy {
        p.intervaly[P_PERIODA_CAS - P_PRVY_INTERVAL] = Interval { min: pmin, max: pmax, priznaky: 0 };
        p.intervaly[P_BUFFER_CAS - P_PRVY_INTERVAL] = Interval { min: bmin, max: bmax, priznaky: 0 };
    }
    p
}

/// R229: čo hlási jadro o prúde (`/proc/asound/cardN/pcmDp/sub0/status`, `hw_params`) – pri chybe do záznamu.
fn stav_prudu(zariadenie: &str) -> String {
    let Some((karta, dev)) =
        zariadenie.strip_prefix("pcmC").and_then(|z| z.strip_suffix('p')).and_then(|z| z.split_once('D'))
    else {
        return String::new();
    };
    let cesta = format!("/proc/asound/card{karta}/pcm{dev}p/sub0");
    let mut casti = Vec::new();
    for (subor, kluce) in [
        ("status", &["state", "hw_ptr", "appl_ptr", "avail", "delay"][..]),
        ("hw_params", &["format", "period_size", "buffer_size"][..]),
    ] {
        let t = std::fs::read_to_string(format!("{cesta}/{subor}")).unwrap_or_default();
        for r in t.lines() {
            if let Some((k, v)) = r.split_once(':')
                && kluce.contains(&k.trim())
            {
                casti.push(format!("{}={}", k.trim(), v.trim()));
            }
        }
    }
    casti.join(" ")
}

/// R229: nové hlásenia jadra o zvuku a HDMI počas skúšky (vlastné čítanie `/dev/kmsg` od konca).
struct HlaseniaJadra(Option<std::fs::File>);

impl HlaseniaJadra {
    fn od_teraz() -> Self {
        use std::io::Seek;
        let f = OpenOptions::new()
            .read(true)
            .custom_flags(0o4000) // O_NONBLOCK – na konci záznamu vráti EAGAIN
            .open("/dev/kmsg")
            .ok()
            .and_then(|mut f| f.seek(std::io::SeekFrom::End(0)).ok().map(|_| f));
        HlaseniaJadra(f)
    }

    fn nove(&mut self) -> Vec<String> {
        use std::io::Read;
        const KLUCE: [&str; 10] =
            ["hdmi", "vc4", "audio", "snd", "asoc", "dma", "tdm", "frddr", "i2s", "pcm"];
        let mut v = Vec::new();
        let Some(f) = self.0.as_mut() else { return v };
        let mut buf = [0u8; 8192];
        loop {
            match f.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let z = String::from_utf8_lossy(&buf[..n]);
                    let Some((_, text)) = z.split_once(';') else { continue };
                    let text = text.lines().next().unwrap_or("").trim();
                    let mala = text.to_lowercase();
                    // R245: vlastné hlásenia KLÍČA (napr. skúšky videa v tom istom čase) nie sú hlásenia zvuku
                    let klic = text.starts_with("KLÍČ") || text.starts_with("KL\\x");
                    if !klic && KLUCE.iter().any(|k| mala.contains(k)) && v.len() < 12 {
                        v.push(text.chars().take(160).collect());
                    }
                }
                Err(e) if e.raw_os_error() == Some(32) => continue,
                Err(_) => break,
            }
        }
        v
    }
}

/// Stav kanála IEC 60958-3 (spotrebiteľský): lineárne PCM, bez ochrany kopírovania, 48 kHz, 24-bit slovo.
pub fn stav_kanala() -> [u8; 24] {
    let mut c = [0u8; 24];
    c[0] = 0b0000_0100; // spotrebiteľský, zvuk (PCM), kopírovanie povolené, bez predzdôraznenia
    c[1] = 0; // kategória: všeobecná
    c[2] = 0; // zdroj a číslo kanála neuvedené
    c[3] = 0b0000_0010; // vzorkovanie 48 kHz, presnosť taktu úroveň II
    c[4] = 0b0000_1011; // dĺžka slova: najviac 24 bitov, 24 bitov
    c
}

/// Jeden podrámec IEC 60958 (formát ALSA IEC958_SUBFRAME_LE) zo 24-bit vzorky.
pub fn podramec(vzorka24: i32, ramec: usize, pravy: bool, stav: &[u8; 24]) -> u32 {
    let preambula: u32 = match (ramec.is_multiple_of(192), pravy) {
        (_, true) => 0x4,      // W (Y) – pravý kanál
        (true, false) => 0x8,  // B (Z) – začiatok bloku
        (false, false) => 0x2, // M (X)
    };
    let bit_stavu = ((stav[(ramec % 192) / 8] >> (ramec % 8)) & 1) as u32;
    let mut s = preambula | ((vzorka24 as u32 & 0x00FF_FFFF) << 4) | (bit_stavu << 30);
    // parita: bity 4–31 spolu párne
    if !(s >> 4).count_ones().is_multiple_of(2) {
        s |= 1 << 31;
    }
    s
}

/// Tón 1 kHz, −20 dBFS, s nábehom a dobehom 20 ms (bez cvaknutia), ako 24-bit vzorky (rovnaké v oboch kanáloch).
pub fn ton(ramcov: usize) -> Vec<i32> {
    let amplituda = 0.1 * 8_388_607.0; // −20 dBFS
    let nabeh = (TAKT as usize) / 50;
    (0..ramcov)
        .map(|i| {
            let obal = (i.min(ramcov - 1 - i) as f64 / nabeh as f64).min(1.0);
            let t = i as f64 / TAKT as f64;
            (amplituda * obal * (2.0 * std::f64::consts::PI * 1000.0 * t).sin()).round() as i32
        })
        .collect()
}

fn bajty(format: Format, vzorky: &[i32]) -> Vec<u8> {
    let stav = stav_kanala();
    let mut v = Vec::with_capacity(vzorky.len() * KANALY as usize * format.bajtov());
    for (i, &s) in vzorky.iter().enumerate() {
        for pravy in [false, true] {
            match format {
                Format::S16Le => v.extend_from_slice(&((s >> 8) as i16).to_le_bytes()),
                Format::S32Le => v.extend_from_slice(&(s << 8).to_le_bytes()),
                Format::Iec958 => v.extend_from_slice(&podramec(s, i, pravy, &stav).to_le_bytes()),
            }
        }
    }
    v
}

/// Výstupné zariadenia PCM (karty zvuku).
pub fn zariadenia() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = std::fs::read_dir("/dev/snd")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|z| {
            let m = z.file_name().to_string_lossy().to_string();
            let karta = m.strip_prefix("pcmC")?.split('D').next()?.to_string();
            m.ends_with('p').then_some((m.clone(), karta))
        })
        .map(|(m, karta)| {
            let meno = std::fs::read_to_string(format!("/proc/asound/card{karta}/id")).unwrap_or_default();
            (m, meno.trim().to_string())
        })
        .collect();
    v.sort();
    v
}

/// Zahrá skúšobný tón; vráti popis pre záznam (pri chybe aj stav prúdu a hlásenia jadra – R229).
pub fn skuska_tonu(zariadenie: &str) -> Result<String, String> {
    let mut jadro = HlaseniaJadra::od_teraz();
    let v = skuska_tonu_vnutro(zariadenie);
    let hlasenia = jadro.nove();
    let pridaj = |t: String| {
        if hlasenia.is_empty() { t } else { format!("{t} · jadro: {}", hlasenia.join(" | ")) }
    };
    v.map(pridaj).map_err(pridaj)
}

/// R261: najdlhší čas skúšky tónu (1,5 s tónu + buffer + rezerva). RPi 5 27. 11. bez rozpoznaného monitora: zvuková
/// karta HDMI dáta nebrala a blokujúci zápis čakal donekonečna – rýchla skúška tak čakala na záverečný záznam až
/// 15 min (R244). Teraz neblokujúci zápis s termínom: zariadenie, ktoré dáta neberie, skončí chybou.
const NAJDLHSIE_TONU: std::time::Duration = std::time::Duration::from_secs(6);

/// R261: chyba „skúsiť znova“ (EAGAIN) pri neblokujúcom zápise.
fn je_skus_znova(e: &std::io::Error) -> bool {
    e.raw_os_error() == Some(11)
}

fn skuska_tonu_vnutro(zariadenie: &str) -> Result<String, String> {
    // R261: neblokujúci režim s termínom – zvuková karta, ktorá dáta neberie (HDMI bez monitora), skúšku nezasekne
    let f = OpenOptions::new()
        .write(true)
        .custom_flags(0o2000000 | 0o4000) // O_CLOEXEC | O_NONBLOCK
        .open(format!("/dev/snd/{zariadenie}"))
        .map_err(|e| format!("{zariadenie} sa nedá otvoriť ({e})"))?;
    let fd = f.as_raw_fd();
    let mut zvoleny = None;
    let mut chyby = Vec::new();
    // najprv s časmi periódy a buffra (R229), potom bez nich – nech rozhodne ovládač
    'hladanie: for s_casom in [true, false] {
        for format in [Format::S16Le, Format::S32Le, Format::Iec958] {
            let mut p = hw_params(format, s_casom);
            match sys::ioctl_raz(fd, HW_PARAMS, &mut p) {
                Ok(()) => {
                    zvoleny = Some((format, p, s_casom));
                    break 'hladanie;
                }
                Err(e) => {
                    chyby.push(format!("{}{}: {e}", format.popis(), if s_casom { " s časmi" } else { "" }))
                }
            }
        }
    }
    let (format, p, s_casom) =
        zvoleny.ok_or_else(|| format!("ovládač neprijal formát ({})", chyby.join(", ")))?;
    let iv = |i: usize| p.intervaly[i - P_PRVY_INTERVAL].min;
    let buffer = iv(P_BUFFER);
    let perioda = iv(P_PERIODA);
    // R229: štart až pri plnom buffri, zastavenie až pri prázdnom
    let mut sw = SwParams {
        tstamp_mode: 0,
        period_step: 1,
        sleep_min: 0,
        avail_min: perioda.max(1) as c_ulong,
        xfer_align: 1,
        start_threshold: buffer as c_ulong,
        stop_threshold: buffer as c_ulong,
        silence_threshold: 0,
        silence_size: 0,
        boundary: 0,
        proto: 0,
        tstamp_type: 0,
        _vyhradene: [0; 56],
    };
    let sw_ok = sys::ioctl_raz(fd, SW_PARAMS, &mut sw).map_err(|e| e.to_string());
    let nastavenie = format!(
        "{} · {} Hz · 2 kanály · buffer {buffer} rámcov ({:.0} ms), perióda {perioda}{} · štart {}",
        format.popis(),
        TAKT,
        buffer as f64 * 1000.0 / TAKT as f64,
        if s_casom { "" } else { " (časy podľa ovládača)" },
        match &sw_ok {
            Ok(()) => "pri plnom buffri".to_string(),
            Err(e) => format!("po prvom rámci (sw_params: {e})"),
        }
    );
    let mut nic = 0u32;
    sys::ioctl_raz(fd, PREPARE, &mut nic).map_err(|e| format!("{nastavenie} · príprava zlyhala ({e})"))?;
    let ramcov = (TAKT as usize) * 3 / 2;
    let mut data = bajty(format, &ton(ramcov));
    let na_ramec = KANALY as usize * format.bajtov();
    let mut zapisanych = 0usize;
    let mut podtecenia = 0u32;
    let mut prve_podtecenie: Option<(u128, usize, String)> = None;
    // R5c: po každej perióde (čas, prehraté rámce = zapísané − oneskorenie v zariadení) → skutočný takt zvuku
    let mut body: Vec<(f64, f64)> = Vec::new();
    let mut oneskorenie_max = 0i64;
    let kus = (perioda as usize).clamp(64, 4096);
    let start = std::time::Instant::now();
    while zapisanych < ramcov {
        let zvysok = &mut data[zapisanych * na_ramec..];
        let mut x = Xferi {
            vysledok: 0,
            buf: zvysok.as_mut_ptr() as *mut std::ffi::c_void,
            ramcov: (ramcov - zapisanych).min(kus) as std::ffi::c_ulong,
        };
        if start.elapsed() > NAJDLHSIE_TONU {
            return Err(format!(
                "{nastavenie} · zariadenie neberie dáta – po {} s zapísaných len {zapisanych} z {ramcov} rámcov \
                 (monitor bez zvuku alebo nerozpoznaný?; stav prúdu: {})",
                NAJDLHSIE_TONU.as_secs(),
                stav_prudu(zariadenie)
            ));
        }
        match sys::ioctl_struct(fd, WRITEI, &mut x) {
            Err(e) if je_skus_znova(&e) => {
                // buffer plný – počkať asi štvrtinu periódy
                std::thread::sleep(std::time::Duration::from_micros(
                    (u64::from(perioda.max(64)) * 250_000 / u64::from(TAKT)).max(1000),
                ));
            }
            Ok(()) if x.vysledok > 0 => {
                zapisanych += x.vysledok as usize;
                let mut d: std::ffi::c_long = 0;
                if sys::ioctl_raz(fd, DELAY, &mut d).is_ok() && podtecenia == 0 {
                    let d = d as i64;
                    oneskorenie_max = oneskorenie_max.max(d);
                    body.push((start.elapsed().as_secs_f64(), zapisanych as f64 - d as f64));
                }
            }
            Ok(()) => break,
            Err(e) if e.raw_os_error() == Some(32) => {
                // EPIPE = podtečenie – pripraviť znova a pokračovať
                podtecenia += 1;
                if prve_podtecenie.is_none() {
                    prve_podtecenie = Some((start.elapsed().as_millis(), zapisanych, stav_prudu(zariadenie)));
                }
                let pripravene = sys::ioctl_raz(fd, PREPARE, &mut nic);
                if podtecenia > 5 {
                    let (ms, ram, stav) = prve_podtecenie.take().unwrap_or_default();
                    return Err(format!(
                        "{nastavenie} · opakované podtečenie po {zapisanych} rámcoch (prvé po {ms} ms a {ram} rámcoch; \
                         stav prúdu: {stav}; nová príprava: {}; teraz: {})",
                        pripravene.map_or_else(|e| format!("zlyhala ({e})"), |_| "ok".into()),
                        stav_prudu(zariadenie)
                    ));
                }
            }
            Err(e) => {
                return Err(format!(
                    "{nastavenie} · zápis zlyhal po {zapisanych} rámcoch ({e}; stav prúdu: {})",
                    stav_prudu(zariadenie)
                ));
            }
        }
    }
    // R261: dohranie bez blokovania – oneskorenie v zariadení klesá k nule (najdlhšie do termínu)
    let _ = sys::ioctl_raz(fd, DRAIN, &mut nic);
    loop {
        let mut d: std::ffi::c_long = 0;
        if sys::ioctl_raz(fd, DELAY, &mut d).is_err() || d <= 0 || start.elapsed() > NAJDLHSIE_TONU {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let takt = namerany_takt(&body)
        .map_or("takt nezmeraný".into(), |(t, n)| format!("nameraný takt {t:.0} Hz ({n} bodov)"));
    let prve = prve_podtecenie
        .map(|(ms, ram, stav)| format!(" (prvé po {ms} ms a {ram} rámcoch; {stav})"))
        .unwrap_or_default();
    Ok(format!(
        "tón 1 kHz −20 dBFS 1,5 s: {nastavenie} · zapísaných {zapisanych} rámcov za {} ms · podtečení \
         {podtecenia}{prve} · {takt} · oneskorenie v zariadení najviac {oneskorenie_max} rámcov ({:.0} ms)",
        start.elapsed().as_millis(),
        oneskorenie_max as f64 * 1000.0 / TAKT as f64
    ))
}

/// Takt zvuku zo smernice priamky (čas → prehraté rámce), metóda najmenších štvorcov; prvá štvrtina bodov
/// sa vynechá (rozbeh, plnenie buffra). Vráti (rámce/s, počet bodov).
pub fn namerany_takt(body: &[(f64, f64)]) -> Option<(f64, usize)> {
    let b = &body[body.len() / 4..];
    if b.len() < 8 {
        return None;
    }
    let n = b.len() as f64;
    let (st, sr) = b.iter().fold((0.0, 0.0), |(a, c), &(t, r)| (a + t, c + r));
    let (mt, mr) = (st / n, sr / n);
    let (cit, men) =
        b.iter().fold((0.0, 0.0), |(c, m), &(t, r)| (c + (t - mt) * (r - mr), m + (t - mt) * (t - mt)));
    (men > 0.0).then(|| (cit / men, b.len()))
}

// ---------------------------------------------------------------------------------------------------------------
// A7 – zvuk filmu cez HDMI: schopnosti televízora z EDID (CTA-861), výber výstupu ALSA, prúd zvuku bez blokovania
// s meraním oneskorenia pre hodiny prehrávania (R5b, R5c). Len 64-bitový systém (ako prehrávač, `prehravac.rs`).
// ---------------------------------------------------------------------------------------------------------------

#[cfg(target_pointer_width = "64")]
pub mod film {
    use super::*;
    use orchidea_media::r5::{FormatVzoriekHdmi, MeranieZvuku, NastavenieHdmi};

    const HW_REFINE: c_ulong = io(CITAJ_PIS, 0x10, size_of::<HwParams>());
    const DROP: c_ulong = io(0, 0x43, 0);
    const PAUSE: c_ulong = io(PIS, 0x45, size_of::<i32>());

    /// Zvuk televízora z EDID (CTA-861-G, 7.5.2 – krátke popisy zvuku; bez nich príznak „základný zvuk“ =
    /// 2 kanály LPCM 32, 44,1 a 48 kHz, 16 bitov).
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct ZvukEdid {
        pub lpcm_kanalov: u8,
        pub frekvencie: Vec<u32>,
        pub max_bitov: u8,
        pub ac3: bool,
        pub eac3: bool,
        /// Oneskorenie zvuku televízora (ms) z HDMI VSDB, ak ho udáva.
        pub oneskorenie_ms: Option<u32>,
        /// **H331:** rozmiestnenie reproduktorov (CTA-861 Speaker Allocation Data Block, 1. bajt: bit 0 FL/FR, 1 LFE,
        /// 2 FC, 3 RL/RR, 4 RC, 5 FLC/FRC, 6 RLC/RRC); `None` = blok v EDID chýba
        pub reproduktory: Option<u8>,
    }

    /// Rozoberie EDID (základný blok + rozšírenia CTA-861). `None` = televízor zvuk nemá (DVI, žiadny blok CTA).
    pub fn zvuk_z_edid(edid: &[u8]) -> Option<ZvukEdid> {
        const FREKVENCIE: [u32; 7] = [32_000, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000];
        let mut z = ZvukEdid::default();
        let mut cta = false;
        for blok in edid.chunks_exact(128).skip(1) {
            if blok[0] != 0x02 {
                continue;
            }
            cta = true;
            let zakladny = blok[3] & 0x40 != 0;
            let koniec = (blok[2] as usize).clamp(4, 127);
            let mut i = 4;
            let mut sad = false;
            while i < koniec {
                let (tag, dlzka) = (blok[i] >> 5, (blok[i] & 0x1F) as usize);
                let data = blok.get(i + 1..(i + 1 + dlzka).min(koniec)).unwrap_or(&[]);
                if tag == 1 {
                    for d in data.chunks_exact(3) {
                        sad = true;
                        match (d[0] >> 3) & 0x0F {
                            1 => {
                                z.lpcm_kanalov = z.lpcm_kanalov.max((d[0] & 7) + 1);
                                for (b, f) in FREKVENCIE.iter().enumerate() {
                                    if d[1] & (1 << b) != 0 && !z.frekvencie.contains(f) {
                                        z.frekvencie.push(*f);
                                    }
                                }
                                let bity = if d[2] & 4 != 0 {
                                    24
                                } else if d[2] & 2 != 0 {
                                    20
                                } else {
                                    16
                                };
                                z.max_bitov = z.max_bitov.max(bity);
                            }
                            2 => z.ac3 = true,
                            10 => z.eac3 = true,
                            _ => {}
                        }
                    }
                }
                // H331: Speaker Allocation Data Block (značka 4) – ktoré reproduktory zostava má
                if tag == 4 && !data.is_empty() {
                    z.reproduktory = Some(z.reproduktory.unwrap_or(0) | (data[0] & 0x7F));
                }
                // HDMI VSDB (OUI 00-0C-03): bajt 8 bit 7 = polia oneskorenia; zvuk = (hodnota − 1) × 2 ms
                if tag == 3 && data.len() >= 10 && data[..3] == [0x03, 0x0C, 0x00] && data[7] & 0x80 != 0 {
                    let a = data[9];
                    if (1..=251).contains(&a) {
                        z.oneskorenie_ms = Some((a as u32 - 1) * 2);
                    }
                }
                i += 1 + dlzka;
            }
            if !sad && zakladny && z.lpcm_kanalov == 0 {
                z.lpcm_kanalov = 2;
                z.frekvencie = vec![32_000, 44_100, 48_000];
                z.max_bitov = 16;
            }
        }
        z.frekvencie.sort_unstable();
        (cta && (z.lpcm_kanalov > 0 || z.ac3 || z.eac3)).then_some(z)
    }

    /// Výstup zvuku HDMI a čo prijme ovládač.
    #[derive(Debug, Clone, PartialEq)]
    pub struct VystupZvuku {
        pub zariadenie: String,
        pub meno: String,
        pub formaty: Vec<FormatVzoriekHdmi>,
        pub frekvencie: Vec<u32>,
        pub max_kanalov: u8,
    }

    fn format_alsa(f: FormatVzoriekHdmi) -> Format {
        match f {
            FormatVzoriekHdmi::S16Le => Format::S16Le,
            FormatVzoriekHdmi::S32Le => Format::S32Le,
            FormatVzoriekHdmi::Iec958PodramecLe => Format::Iec958,
        }
    }

    fn prijme(fd: i32, f: Format, kanalov: u32, takt: u32) -> bool {
        let mut p = hw_params_s(f, kanalov, takt, None);
        sys::ioctl_raz(fd, HW_REFINE, &mut p).is_ok()
    }

    /// H26 (5. 12. 2026): prednostná karta zvuku z Nastavení na TV (meno karty ALSA) v tomto procese.
    static PREDNOSTNY_VYSTUP: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

    /// H26: nastaví prednostnú kartu zvuku pre ďalšie prehrávanie v tomto procese (`None` = predvolené poradie).
    pub fn nastav_prednostny_vystup(meno: Option<String>) {
        *PREDNOSTNY_VYSTUP.lock().unwrap_or_else(|e| e.into_inner()) = meno;
    }

    /// Prednostná karta: nastavená v procese, inak z prostredia (proces prehrávača spustený z Domova).
    pub(crate) fn prednostny_vystup() -> Option<String> {
        PREDNOSTNY_VYSTUP
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .or_else(|| std::env::var(crate::nastavenia_tv::PREMENNA_VYSTUP).ok())
            .filter(|m| !m.is_empty())
    }

    /// Poradie skúšania kariet: prednostná z Nastavení (ak je), potom karty s „hdmi“ v mene, potom ostatné.
    pub fn zorad_zariadenia(zariadenia: &mut [(String, String)], prednostny: Option<&str>) {
        zariadenia.sort_by_key(|(_, meno)| {
            (Some(meno.as_str()) != prednostny, !meno.to_lowercase().contains("hdmi"))
        });
    }

    /// Nájde výstup zvuku: prednostná karta z Nastavení na TV (H26), inak karty s „hdmi“ v mene najprv; na Amlogicu
    /// nastaví cestu (R230), na RPi preskočí port bez monitora (R263). Vyskúša (bez prehrávania) formáty, frekvencie
    /// a kanály, ktoré ovládač prijme. Volať až keď beží obraz (vc4 inak zvuk neotvorí – R229).
    pub fn najdi_vystup() -> Result<VystupZvuku, String> {
        let mut zariadenia = zariadenia();
        zorad_zariadenia(&mut zariadenia, prednostny_vystup().as_deref());
        let mut karty = std::collections::BTreeSet::new();
        let mut chyby = Vec::new();
        for (z, meno) in zariadenia {
            let Some((karta, dev)) = z
                .strip_prefix("pcmC")
                .and_then(|x| x.strip_suffix('p'))
                .and_then(|x| x.split_once('D'))
                .map(|(k, d)| (k.to_string(), d.parse::<u32>().unwrap_or(0)))
            else {
                continue;
            };
            if !karty.insert(karta.clone()) {
                continue;
            }
            if crate::linux::stav_portu_hdmi_vc4(&meno).is_some_and(|s| s != "connected") {
                chyby.push(format!("{z} ({meno}): port bez monitora"));
                continue;
            }
            let _ = crate::zvuk_cesta::nastav_cestu(&karta, dev);
            let subor = match OpenOptions::new()
                .write(true)
                .custom_flags(0o2000000 | 0o4000)
                .open(format!("/dev/snd/{z}"))
            {
                Ok(f) => f,
                Err(e) => {
                    chyby.push(format!("{z} ({meno}): {e}"));
                    continue;
                }
            };
            let fd = subor.as_raw_fd();
            let formaty: Vec<FormatVzoriekHdmi> =
                [FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le, FormatVzoriekHdmi::Iec958PodramecLe]
                    .into_iter()
                    .filter(|&f| prijme(fd, format_alsa(f), 2, TAKT))
                    .collect();
            let Some(&prvy) = formaty.first() else {
                chyby.push(format!("{z} ({meno}): ovládač neprijal 48 kHz stereo v žiadnom formáte"));
                continue;
            };
            let frekvencie: Vec<u32> = [32_000, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000]
                .into_iter()
                .filter(|&t| prijme(fd, format_alsa(prvy), 2, t))
                .collect();
            // IEC 60958 (vc4): zatiaľ len 2 kanály – viackanálové podrámce HDMI ešte nie sú overené
            let max_kanalov = if prvy == FormatVzoriekHdmi::Iec958PodramecLe {
                2
            } else {
                [8u8, 6, 2].into_iter().find(|&k| prijme(fd, format_alsa(prvy), k as u32, TAKT)).unwrap_or(2)
            };
            return Ok(VystupZvuku { zariadenie: z, meno, formaty, frekvencie, max_kanalov });
        }
        Err(if chyby.is_empty() { "žiadny výstup zvuku".into() } else { chyby.join("; ") })
    }

    /// `SNDRV_PCM_INFO_PAUSE` v `snd_pcm_hw_params.info` – ovládač vie pauzu (`SNDRV_PCM_IOCTL_PAUSE`).
    const INFO_PAUZA: u32 = 0x0008_0000;
    /// Chybové kódy jadra: zariadenie v nesprávnom stave (EBADFD), podtečenie (EPIPE).
    const EBADFD: i32 = 77;
    const EPIPE: i32 = 32;
    /// H118: zariadenie, ktoré má čo hrať (aspoň periódu) a mimo pauzy toľko času nezahralo ani rámec, sa vyprázdni
    /// a pripraví znova – zvuk nesmie mlčať až do ďalšej pauzy.
    pub const ZASEKNUTIE_NS: i64 = 2_000_000_000;
    /// **H310b:** koľko zastavení prúdu počas priechodu ide do denníka jednotlivo (ďalšie len v súčte na konci).
    const HLASENYCH_ZASTAVENI: u32 = 8;
    /// **H310b:** po koľkých sekundách zahraného priechodu sa raz zapíšu registre vysielača HDMI.
    const SNIMOK_PO_S: u64 = 3;

    /// **H310b:** riadok denníka pri zastavení bežiaceho priechodu: `ZVUK_PRIECHOD_ZASTAVENIE n=1 dovod=pauza
    /// zapisanych=…` – na Amlogic (I2S) vtedy stoja takty do vysielača HDMI; po ďalšom štarte môže televízor mlčať.
    fn riadok_zastavenia(n: u32, dovod: &str, zapisanych: u64) -> String {
        format!("ZVUK_PRIECHOD_ZASTAVENIE n={n} dovod={dovod} zapisanych={zapisanych}")
    }

    /// **H324:** koľko otvorení zariadenia znova ide do denníka jednotlivo (ďalšie len v súčte na konci filmu).
    const HLASENYCH_OBNOV: u32 = 12;

    /// **H324:** riadok denníka po zastavení bežiaceho priechodu cez I2S: `ZVUK_PRIECHOD_OBNOVA n=1 dovod=pauza
    /// vysledok=ok ms=12` – zariadenie sa zavrelo a otvorilo znova (vysielač HDMI vynuloval FIFO zvuku), ďalší štart
    /// je ako prvý štart filmu; `vysledok=chyba(…)` = ostalo len PREPARE (ako pred H324).
    fn riadok_obnovy(n: u32, dovod: &str, vysledok: &str, ms: i64) -> String {
        format!("ZVUK_PRIECHOD_OBNOVA n={n} dovod={dovod} vysledok={vysledok} ms={ms}")
    }

    /// **H239 – poistka b:** koľkokrát poistka priechodu počká (na krabičke 60 ms) – zvukové hodiny sa musia pohnúť
    /// do 1 s od štartu, inak prehrávač prejde na náš dekodér a stereo.
    pub const KROKOV_OVERENIA: u32 = 16;
    /// **H239:** stlačenie hlasitosti počas priechodu (softvérová hlasitosť nejde – Domov úroveň nezmení) – OSD
    /// prehrávača ukáže „Hlasitosť nastavíte ovládačom TV“ ([`vezmi_hlasitost_tv`]).
    static HLASITOST_TV: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    /// **H239:** od posledného volania stlačil používateľ počas priechodu hlasitosť (OSD ukáže krátku správu).
    pub fn vezmi_hlasitost_tv() -> bool {
        HLASITOST_TV.swap(false, std::sync::atomic::Ordering::Relaxed)
    }

    /// **H239:** začiatok dávky IEC 61937 (Pa = 0xF872, Pb = 0x4E1F – IEC 61937-1, 6.1.7) v rámcoch `data`
    /// (S16LE: slovo v 16 bitoch, S32LE: v horných 16 bitoch – I2S na Amlogic; H244: podrámce IEC 60958 – RPi –
    /// v bitoch 12–27); bajtový posun rámca, `None` = dávka sa nezačína.
    #[cfg(test)]
    fn zaciatok_davky(data: &[u8], format: Format, na_ramec: usize) -> Option<usize> {
        zaciatok_davky_tvaru(data, format, na_ramec, None)
    }

    /// [`zaciatok_davky`] – **H274:** pri S32 so slovom v tvare pokusu ([`crate::pokus_priechodu::TvarI2s`]) sa slovo
    /// hľadá na jeho mieste (bity 26–11 alebo 23–8), nie v 31–16.
    fn zaciatok_davky_tvaru(
        data: &[u8],
        format: Format,
        na_ramec: usize,
        tvar: Option<crate::pokus_priechodu::TvarI2s>,
    ) -> Option<usize> {
        let (krok, posun) = match format {
            Format::S16Le => (2, 0),
            Format::S32Le => (4, tvar.map_or(16, |t| t.posun_udajov())),
            Format::Iec958 => (4, 12),
        };
        if na_ramec < 2 * krok {
            return None;
        }
        let w = |o: usize| {
            let mut b = [0u8; 4];
            b[..krok].copy_from_slice(&data[o..o + krok]);
            (u32::from_le_bytes(b) >> posun) as u16
        };
        (0..data.len() / na_ramec).map(|i| i * na_ramec).find(|&o| w(o) == 0xF872 && w(o + krok) == 0x4E1F)
    }
    /// **H126 (nález H125 bod 7):** po toľkých zaseknutiach za sebou (bez jediného zahraného rámca medzi nimi) sa
    /// odstup strážcu predlžuje a riadky denníka riedia.
    const ZASEKNUTI_BEZ_ODKLADU: u32 = 3;
    /// H126: najdlhší odstup strážcu pri trvalo stojacom zariadení (odpojené HDMI).
    const NAJDLHSIE_ZASEKNUTIE_NS: i64 = 60_000_000_000;

    /// **H126 (nález H125 bod 7):** po koľkých ns bez zahraného rámca strážca zasiahne, keď už `za_sebou`-krát za
    /// sebou zasiahol: 2 s, po [`ZASEKNUTI_BEZ_ODKLADU`] dvojnásobok (4, 8, 16, 32 s) až [`NAJDLHSIE_ZASEKNUTIE_NS`].
    /// Predtým trvalo stojaca DMA (odpojené HDMI) každé 2 s DROP, PREPARE a riadok denníka – bez konca.
    fn lehota_zaseknutia(za_sebou: u32) -> i64 {
        match za_sebou.checked_sub(ZASEKNUTI_BEZ_ODKLADU - 1) {
            None | Some(0) => ZASEKNUTIE_NS,
            Some(n) => ZASEKNUTIE_NS.saturating_mul(1i64 << n.min(8)).min(NAJDLHSIE_ZASEKNUTIE_NS),
        }
    }

    /// H126: riadok denníka pri `n`-tom zaseknutí za sebou – prvé [`ZASEKNUTI_BEZ_ODKLADU`], potom len 4., 8.,
    /// 16. … (pri odstupe 60 s ≈ riadok za 1, 2, 4 … hodiny).
    fn hlasit_zaseknutie(n: u32) -> bool {
        n <= ZASEKNUTI_BEZ_ODKLADU || n.is_power_of_two()
    }

    /// H118: zariadenie ALSA tak, ako ho používa [`PrudZvuku`] – skutočný súbor `/dev/snd/pcm…` ([`AlsaSubor`]),
    /// v skúškach falošné zariadenie (napr. bez pauzy).
    pub trait Alsa {
        fn fd(&self) -> i32;
        /// `SNDRV_PCM_IOCTL_PAUSE`: `push` = zastaviť, inak pustiť.
        fn pauza(&mut self, push: bool) -> std::io::Result<()>;
        /// `SNDRV_PCM_IOCTL_DELAY` – rámce, ktoré ešte nezazneli.
        fn oneskorenie(&self) -> std::io::Result<i64>;
        /// `SNDRV_PCM_IOCTL_DROP` – zahodí nezahrané rámce, zariadenie stojí.
        fn zastav(&mut self);
        /// `SNDRV_PCM_IOCTL_PREPARE`.
        fn priprav(&mut self) -> std::io::Result<()>;
        /// `SNDRV_PCM_IOCTL_WRITEI_FRAMES` bez blokovania (plné zariadenie = EAGAIN, podtečenie = EPIPE).
        fn zapis(&mut self, data: &[u8], ramcov: usize) -> std::io::Result<usize>;
        /// Monotónny čas merania (ns).
        fn cas_ns(&self) -> i64;
        /// **H324:** zavrie zariadenie a otvorí ho znova s tým istým nastavením (HW_PARAMS, SW_PARAMS, PREPARE) –
        /// pripravené na zápis ako po prvom otvorení. `Ok(false)` = zariadenie to nevie (nepamätá si nastavenie) –
        /// volajúci urobí len PREPARE.
        fn otvor_znova(&mut self) -> std::io::Result<bool> {
            Ok(false)
        }
    }

    /// **H324:** nastavenie, s ktorým sa zariadenie otvorilo – na otvorenie znova ([`Alsa::otvor_znova`]).
    #[derive(Clone)]
    struct Znova {
        cesta: String,
        format: Format,
        kanalov: u32,
        takt: u32,
        buffer: u32,
        perioda: u32,
    }

    /// H324: koľkokrát sa otvorenie znova skúsi (zariadenie sme práve sami zavreli – obsadené nemá byť).
    const POKUSOV_OTVORENIA: u32 = 3;

    /// Skutočné zariadenie ALSA (súbor `/dev/snd/pcmC*D*p`). H324: `subor` je `None` len medzi zavretím a otvorením
    /// znova (alebo keď otvorenie znova zlyhalo – volania potom vracajú chybu EBADF).
    pub struct AlsaSubor {
        subor: Option<std::fs::File>,
        znova: Option<Znova>,
    }

    /// H324: softvérové parametre prúdu filmu – dopĺňanie pri polovici buffra, štart po prvej perióde (R5d: zvuk sa
    /// spúšťa prvým blokom), zastavenie pri prázdnom zariadení.
    fn sw_params_filmu(buffer: u32, perioda: u32) -> SwParams {
        SwParams {
            tstamp_mode: 0,
            period_step: 1,
            sleep_min: 0,
            avail_min: (buffer / 2).max(perioda) as c_ulong,
            xfer_align: 1,
            start_threshold: perioda as c_ulong,
            stop_threshold: buffer as c_ulong,
            silence_threshold: 0,
            silence_size: 0,
            boundary: 0,
            proto: 0,
            tstamp_type: 0,
            _vyhradene: [0; 56],
        }
    }

    /// H324: otvorí zariadenie a nastaví ho presne ako pri prvom otvorení (ten istý buffer a perióda v rámcoch).
    fn otvor_s_nastavenim(z: &Znova) -> std::io::Result<std::fs::File> {
        let subor = OpenOptions::new().write(true).custom_flags(0o2000000 | 0o4000).open(&z.cesta)?;
        let fd = subor.as_raw_fd();
        let mut p = hw_params_s(z.format, z.kanalov, z.takt, None);
        p.intervaly[P_PERIODA - P_PRVY_INTERVAL] =
            Interval { min: z.perioda, max: z.perioda, priznaky: 0b100 };
        p.intervaly[P_BUFFER - P_PRVY_INTERVAL] = Interval { min: z.buffer, max: z.buffer, priznaky: 0b100 };
        sys::ioctl_raz(fd, HW_PARAMS, &mut p)?;
        let mut sw = sw_params_filmu(z.buffer, z.perioda);
        let _ = sys::ioctl_raz(fd, SW_PARAMS, &mut sw);
        let mut nic = 0u32;
        sys::ioctl_raz(fd, PREPARE, &mut nic)?;
        Ok(subor)
    }

    impl Alsa for AlsaSubor {
        fn fd(&self) -> i32 {
            self.subor.as_ref().map_or(-1, |s| s.as_raw_fd())
        }

        /// **H324:** najprv zavrieť (cesta DAPM sa vypne – kodek HDMI dostane `hw_free` a `shutdown`), potom otvoriť
        /// a pripraviť: pri PREPARE sa cesta zapne znova a ovládač vysielača HDMI (`dw_hdmi_i2s_hw_params`) vynuluje
        /// FIFO zvuku a vzorkovač I2S – to isté ako pri štarte filmu.
        fn otvor_znova(&mut self) -> std::io::Result<bool> {
            let Some(z) = self.znova.clone() else { return Ok(false) };
            self.subor = None;
            let mut chyba = None;
            for pokus in 0..POKUSOV_OTVORENIA {
                if pokus > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                match otvor_s_nastavenim(&z) {
                    Ok(s) => {
                        self.subor = Some(s);
                        return Ok(true);
                    }
                    Err(e) => chyba = Some(e),
                }
            }
            Err(chyba.unwrap_or_else(|| std::io::Error::from_raw_os_error(9)))
        }

        /// H118: **argument hodnotou** – jadro berie `arg` ioctl priamo ako `push` (`snd_pcm_common_ioctl`:
        /// `snd_pcm_pause_lock_irq(substream, (unsigned long)arg)`, ako alsa-lib `ioctl(fd, PAUSE, enable)`).
        /// Doteraz sa posielal ukazovateľ (nikdy 0) → aj „pustiť“ bolo „zastaviť“ a zariadenie po pauze ostalo
        /// stáť (X96 8. 12.: po pokračovaní bez zvuku).
        fn pauza(&mut self, push: bool) -> std::io::Result<()> {
            sys::ioctl_cislo(self.fd(), PAUSE, push as c_ulong).map(|_| ())
        }

        fn oneskorenie(&self) -> std::io::Result<i64> {
            let mut d: std::ffi::c_long = 0;
            sys::ioctl_raz(self.fd(), DELAY, &mut d).map(|_| d as i64)
        }

        fn zastav(&mut self) {
            let mut nic = 0u32;
            let _ = sys::ioctl_raz(self.fd(), DROP, &mut nic);
        }

        fn priprav(&mut self) -> std::io::Result<()> {
            let mut nic = 0u32;
            sys::ioctl_raz(self.fd(), PREPARE, &mut nic)
        }

        fn zapis(&mut self, data: &[u8], ramcov: usize) -> std::io::Result<usize> {
            let mut x = Xferi {
                vysledok: 0,
                buf: data.as_ptr() as *mut std::ffi::c_void,
                ramcov: ramcov as std::ffi::c_ulong,
            };
            sys::ioctl_raz(self.fd(), WRITEI, &mut x).map(|_| x.vysledok.max(0) as usize)
        }

        fn cas_ns(&self) -> i64 {
            sys::monotonny_ns()
        }
    }

    /// H118: pauza zvuku filmu.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum PauzaZvuku {
        /// Hrá.
        Nie,
        /// Zariadenie stojí (`SNDRV_PCM_IOCTL_PAUSE`), nezahraté rámce ostali v ňom.
        Zariadenie,
        /// Pauza programom (zariadenie pauzu nevie alebo nehralo): nezahraté rámce sú odložené, zariadenie je
        /// prázdne a zápis stojí; po pokračovaní idú odložené rámce prvé – bez posunu, bez reštartu dekodéra.
        Program,
    }

    /// Prúd zvuku filmu do HDMI: zápis bez blokovania (udalostná slučka prehrávača), buffer ~0,5 s s dopĺňaním pri
    /// polovici (≈ 4 budenia za sekundu – chladné, R306), meranie oneskorenia pre hodiny prehrávania (R5c).
    pub struct PrudZvuku<Z: Alsa = AlsaSubor> {
        zariadenie: Z,
        format: Format,
        kanalov: usize,
        takt: u32,
        stav_kanala: [u8; 24],
        /// Rámce zapísané do zariadenia od začiatku alebo posunu (pre R5c a pre preambulu bloku IEC 60958); bez
        /// rámcov, ktoré pauza programom vrátila (zapíšu sa znova).
        pub zapisanych: u64,
        /// H118: rámce zo súboru zapísané za celý film (`zapisanych` sa pri posune nuluje).
        pub ramcov_spolu: u64,
        pub podteceni: u32,
        pub buffer: u32,
        pub perioda: u32,
        prevod: Vec<u8>,
        /// H73: softvérová hlasitosť (keď hlasitosť nejde cez CEC – Domov mení spoločnú úroveň)
        hlasitost: crate::hlasitost::ZiskPrehravaca,
        zoslabene: Vec<u8>,
        /// H73: priechod (IEC 61937) – komprimovaný prúd sa zoslabiť nedá; hlásenie o tom už odišlo
        priechod: bool,
        priechod_hlaseny: bool,
        /// H118: ovládač hlási `SNDRV_PCM_INFO_PAUSE`
        vie_pauzu: bool,
        pauza: PauzaZvuku,
        /// H118: posledné zapísané bajty (najviac celý buffer) – len keď zariadenie pauzu nevie: z nich sa pri
        /// pauze programom vezmú nezahraté rámce
        historia: Option<std::collections::VecDeque<u8>>,
        /// H118: rámce na zápis pred ďalším zvukom (nezahraté pri pauze programom) a koľko bajtov z nich už išlo
        odlozene: Vec<u8>,
        odlozene_od: usize,
        /// H118: zahrané rámce pri poslednom meraní a odkedy sa nezmenili (strážca zaseknutého zariadenia)
        hrane: (u64, i64),
        pub pauz_zariadenim: u32,
        pub pauz_programom: u32,
        /// H118: `SNDRV_PCM_IOCTL_PAUSE` zlyhalo (zariadenie, ktoré pauzu hlási) – pauza išla programom
        pub chyb_pauzy: u32,
        /// H118: zariadenie mimo pauzy nehralo [`ZASEKNUTIE_NS`] – vyprázdnené a pripravené znova
        pub zaseknuti: u32,
        /// H126: zaseknutia za sebou bez zahraného rámca (odstup strážcu – [`lehota_zaseknutia`])
        zaseknuti_za_sebou: u32,
        /// **H239:** posuny (zahodené nezahraté rámce) – `FILM_ZVUK_PRIECHOD posunov=`
        pub posunov: u32,
        /// H239: tento prúd zapísal značku priechodu pre Domov (`hlasitost::SUBOR_PRIECHODU`) – pri konci ju zmaže
        znacka: bool,
        /// H239: stlačenia hlasitosti počas priechodu, ktoré Domov zapísal do značky (naposledy videné)
        pokusov_hlasitosti: u32,
        /// **H239:** karta, ktorej stav kanála HDMI priechod prepol na „nie PCM“ (I2S) – pri konci sa vráti na PCM
        pub obnov_stav_karty: Option<String>,
        /// **H274:** variant pokusu priechodu cez I2S – vzorky S32 (slovo IEC 61937 v bitoch 31–16) sa pri zápise
        /// prevedú na tvar variantu (B a bit C podľa poradia rámca v zariadení, ako podrámce IEC 60958)
        pub pokus: Option<crate::pokus_priechodu::Variant>,
        /// **H310b:** koľkokrát sa počas priechodu zastavil bežiaci prúd (DROP pri pauze, posune, strážcovi, poistke;
        /// podtečenie) – na Amlogic vtedy stoja takty I2S do vysielača HDMI a jeho FIFO sa pri ďalšom štarte
        /// nenuluje (`FILM_ZVUK_PRIECHOD zastaveni=`)
        pub zastaveni: u32,
        /// H310b: snímok registrov HDMI počas behu priechodu už bol (raz po každom otvorení zariadenia –
        /// [`PrudZvuku::cas_na_snimok`]; H324: po otvorení znova ešte raz)
        snimok: bool,
        /// H324: zahrané rámce, od ktorých sa ráta čas do snímku (`None` = prvé meranie po otvorení znova)
        snimok_od: Option<u64>,
        /// **H324:** koľkokrát sa zariadenie po zastavení priechodu cez I2S zavrelo a otvorilo znova
        /// ([`PrudZvuku::priprav_po_zastaveni`]) a koľkokrát sa to nepodarilo
        pub obnov: u32,
        pub chyb_obnovy: u32,
        /// H324: od otvorenia (alebo otvorenia znova) sa do zariadenia nezapísal ani rámec – takty I2S ešte nebežali,
        /// vzorkovač vysielača HDMI je vynulovaný
        cerstve: bool,
    }

    impl PrudZvuku {
        /// Otvorí zariadenie podľa nastavenia z jadra prehrávania (R5b).
        pub fn otvor(zariadenie: &str, n: &NastavenieHdmi) -> Result<PrudZvuku, String> {
            let subor = OpenOptions::new()
                .write(true)
                .custom_flags(0o2000000 | 0o4000)
                .open(format!("/dev/snd/{zariadenie}"))
                .map_err(|e| format!("{zariadenie} sa nedá otvoriť ({e})"))?;
            let fd = subor.as_raw_fd();
            let format = format_alsa(n.format);
            let (kanalov, takt) = (n.kanalov as u32, n.frekvencia);
            // buffer 0,4–1 s; H231 (H229): perióda 100–250 ms – jadro berie najkratšiu povolenú (pri 20 ms 50 prerušení
            // za sekundu počas celého filmu, pri 100 ms 10); ovládač, ktorý ju nedovolí, dostane 20–250 ms ako doteraz,
            // inak nech rozhodne ovládač
            let mut p = hw_params_s(format, kanalov, takt, Some(((100_000, 250_000), (400_000, 1_000_000))));
            if sys::ioctl_raz(fd, HW_PARAMS, &mut p).is_err() {
                p = hw_params_s(format, kanalov, takt, Some(((20_000, 250_000), (400_000, 1_000_000))));
                if sys::ioctl_raz(fd, HW_PARAMS, &mut p).is_err() {
                    p = hw_params_s(format, kanalov, takt, None);
                    sys::ioctl_raz(fd, HW_PARAMS, &mut p).map_err(|e| {
                        format!("{} {takt} Hz {kanalov} k.: ovládač neprijal ({e})", format.popis())
                    })?;
                }
            }
            let iv = |i: usize| p.intervaly[i - P_PRVY_INTERVAL].min;
            let (buffer, perioda) = (iv(P_BUFFER), iv(P_PERIODA).max(1));
            if (perioda as u64) * 10 < takt as u64 {
                println!(
                    "ZVUK perioda_ms={} buffer_ms={} – ovládač periódu 100 ms nedovolil (H231)",
                    perioda as u64 * 1000 / takt.max(1) as u64,
                    buffer as u64 * 1000 / takt.max(1) as u64
                );
            }
            let mut sw = sw_params_filmu(buffer, perioda);
            let _ = sys::ioctl_raz(fd, SW_PARAMS, &mut sw);
            let mut nic = 0u32;
            sys::ioctl_raz(fd, PREPARE, &mut nic).map_err(|e| format!("príprava zvuku zlyhala ({e})"))?;
            // H118: `info` (0 na vstupe) vyplní jadro schopnosťami ovládača (`fixup_unreferenced_params`)
            let vie_pauzu = p.info & INFO_PAUZA != 0;
            let znova =
                Znova { cesta: format!("/dev/snd/{zariadenie}"), format, kanalov, takt, buffer, perioda };
            let mut z = PrudZvuku::nad(
                AlsaSubor { subor: Some(subor), znova: Some(znova) },
                format,
                kanalov as usize,
                takt,
                (buffer, perioda),
                n,
                vie_pauzu,
            );
            // H239: priechod – Domov softvérovú hlasitosť nemení (nemá vplyv na tok), prehrávač o stlačení povie
            if z.priechod {
                let cesta = std::path::Path::new(crate::hlasitost::SUBOR_PRIECHODU);
                z.znacka = crate::hlasitost::znacka_priechodu(cesta, std::process::id()).is_ok();
            }
            Ok(z)
        }
    }

    impl<Z: Alsa> PrudZvuku<Z> {
        /// Prúd nad otvoreným a pripraveným zariadením (H118: aj falošným v skúškach).
        fn nad(
            zariadenie: Z,
            format: Format,
            kanalov: usize,
            takt: u32,
            (buffer, perioda): (u32, u32),
            n: &NastavenieHdmi,
            vie_pauzu: bool,
        ) -> PrudZvuku<Z> {
            let t = zariadenie.cas_ns();
            PrudZvuku {
                zariadenie,
                format,
                kanalov,
                takt,
                stav_kanala: n.stav_kanala,
                zapisanych: 0,
                ramcov_spolu: 0,
                podteceni: 0,
                buffer,
                perioda,
                prevod: Vec::new(),
                hlasitost: crate::hlasitost::ZiskPrehravaca::default(),
                zoslabene: Vec::new(),
                priechod: n.priechod.is_some(),
                priechod_hlaseny: false,
                vie_pauzu,
                pauza: PauzaZvuku::Nie,
                // H239: pri priechode aj so zariadením, ktoré pauzu vie – pauza ide programom (buffer sa zahodí)
                historia: (!vie_pauzu || n.priechod.is_some()).then(std::collections::VecDeque::new),
                odlozene: Vec::new(),
                odlozene_od: 0,
                hrane: (0, t),
                pauz_zariadenim: 0,
                pauz_programom: 0,
                chyb_pauzy: 0,
                zaseknuti: 0,
                zaseknuti_za_sebou: 0,
                posunov: 0,
                znacka: false,
                pokusov_hlasitosti: 0,
                obnov_stav_karty: None,
                pokus: None,
                zastaveni: 0,
                snimok: false,
                snimok_od: Some(0),
                obnov: 0,
                chyb_obnovy: 0,
                cerstve: true,
            }
        }

        /// H73: zisk softvérovej hlasitosti pre tento zápis (Q16); `None` = bez zmeny. Pri priechode nič – raz
        /// hlásenie, keď je softvérová hlasitosť nastavená.
        fn zisk_hlasitosti(&mut self) -> Option<u32> {
            let teraz = std::time::Instant::now();
            let zisk = self.hlasitost.zisk(teraz);
            if !self.priechod {
                return zisk;
            }
            // H239: Domov počas priechodu úroveň nemení, len zapíše stlačenie do značky – OSD to povie
            if self.znacka
                && let Some(n) = self.hlasitost.pokusov_priechodu(teraz)
                && n != self.pokusov_hlasitosti
            {
                self.pokusov_hlasitosti = n;
                HLASITOST_TV.store(true, std::sync::atomic::Ordering::Relaxed);
                println!(
                    "FILM_UPOZORNENIE hlasitosť: priechod do TV – hlasitosť nastavíte ovládačom TV (H239)"
                );
            }
            if zisk.is_some() && !self.priechod_hlaseny {
                self.priechod_hlaseny = true;
                println!(
                    "FILM_UPOZORNENIE hlasitosť: zvuk ide priechodom (IEC 61937) – softvérová hlasitosť nejde, len \
                     na televízore"
                );
            }
            None
        }

        pub fn fd(&self) -> i32 {
            self.zariadenie.fd()
        }

        pub fn takt(&self) -> u32 {
            self.takt
        }

        /// **H239:** prúd ide priechodom (IEC 61937 – AC-3, E-AC-3).
        pub fn priechod(&self) -> bool {
            self.priechod
        }

        /// **H239:** chyby zariadenia počas filmu, ktoré prehrávanie prežilo (zaseknutie, zlyhaná pauza).
        pub fn chyb(&self) -> u32 {
            self.zaseknuti + self.chyb_pauzy
        }

        /// Bajty jedného rámca na vstupe (od jadra prehrávania: S16Le 2 B, S32Le aj pre IEC 60958 4 B na kanál).
        pub fn bajtov_na_ramec(&self) -> usize {
            self.kanalov * if self.format == Format::S16Le { 2 } else { 4 }
        }

        pub fn popis(&self) -> String {
            format!(
                "{} · {} Hz · {} k. · buffer {} rámcov ({:.0} ms), perióda {}",
                self.format.popis(),
                self.takt,
                self.kanalov,
                self.buffer,
                self.buffer as f64 * 1000.0 / self.takt.max(1) as f64,
                self.perioda
            )
        }

        /// H118: pauza – ako stojí zvuk (skúšky).
        #[cfg(test)]
        pub fn stav_pauzy(&self) -> PauzaZvuku {
            self.pauza
        }

        /// H118: má zmysel čakať na miesto v zariadení (`poll` POLLOUT) – pri pauze programom nie: prázdne
        /// zariadenie má miesto stále a slučka by sa budila naprázdno.
        pub fn moze_zapisovat(&self) -> bool {
            self.pauza != PauzaZvuku::Program
        }

        /// Zapíše čo najviac celých rámcov z `data`; vráti počet zapísaných rámcov (0 = zariadenie je plné, alebo
        /// pauza programom). Podtečenie (EPIPE) sa započíta, zariadenie sa pripraví znova a zápis sa zopakuje.
        /// H118: po pauze programom idú najprv odložené (nezahraté) rámce – kým nie sú celé v zariadení, vráti 0.
        pub fn zapis(&mut self, data: &[u8]) -> std::io::Result<usize> {
            if self.pauza == PauzaZvuku::Program {
                return Ok(0);
            }
            if self.odlozene_od < self.odlozene.len() {
                let odlozene = std::mem::take(&mut self.odlozene);
                let r = self.zapis_zariadeniu(&odlozene[self.odlozene_od..]);
                self.odlozene = odlozene;
                self.odlozene_od += r? * self.bajtov_na_ramec();
                if self.odlozene_od + self.bajtov_na_ramec() <= self.odlozene.len() {
                    return Ok(0);
                }
                self.odlozene.clear();
                self.odlozene_od = 0;
            }
            let na_ramec = self.bajtov_na_ramec();
            let ramcov = data.len() / na_ramec;
            if ramcov == 0 {
                return Ok(0);
            }
            // H73: softvérová hlasitosť – vzorky sa zoslabia pred zápisom (0 dB: bez zmeny a bez kópie)
            let zisk = self.zisk_hlasitosti();
            // H310b: prevod (podrámce IEC 60958, slová B/P/C/U/V, zoslabenie) len pre rámce, ktoré sa do zariadenia
            // zmestia – slučka obrazu volá zápis pri každom kole a plné zariadenie (EAGAIN) prevod zahodilo
            let ramcov = if self.prevadza(zisk) {
                match self.volnych_ramcov() {
                    Some(0) => return Ok(0),
                    Some(v) => ramcov.min(v),
                    None => ramcov,
                }
            } else {
                ramcov
            };
            // IEC 60958: vzorky (24 bitov hore v 32-bitovom slove) → podrámce so stavom kanála; preambula bloku
            // podľa poradia rámca v zariadení – prevádza sa až pri zápise, od prvého nezapísaného rámca
            let prevod = if self.format == Format::Iec958 {
                let mut prevod = std::mem::take(&mut self.prevod);
                prevod.clear();
                for (i, ramec) in data[..ramcov * na_ramec].chunks_exact(na_ramec).enumerate() {
                    let r = (self.zapisanych as usize + i) % 192;
                    for (k, v) in ramec.chunks_exact(4).enumerate() {
                        let s = i32::from_le_bytes([v[0], v[1], v[2], v[3]]);
                        let s = zisk.map_or(s, |g| crate::hlasitost::zoslab_vzorku(s, g)) >> 8;
                        prevod
                            .extend_from_slice(&podramec(s, r, k % 2 == 1, &self.stav_kanala).to_le_bytes());
                    }
                }
                Some((prevod, false))
            } else if let Some(var) =
                self.pokus.filter(|v| v.tvar.ma_riadenie() && self.format == Format::S32Le)
            {
                // H274: slovo IEC 61937 do tvaru variantu (B, P, C, U, V nad údajmi) – od prvého nezapísaného rámca
                let mut prevod = std::mem::take(&mut self.prevod);
                prevod.clear();
                crate::pokus_priechodu::preved(
                    &data[..ramcov * na_ramec],
                    self.kanalov,
                    self.zapisanych,
                    &self.stav_kanala,
                    var,
                    &mut prevod,
                );
                Some((prevod, false))
            } else if let Some(g) = zisk {
                let s16 = self.format == Format::S16Le;
                let mut zoslabene = std::mem::take(&mut self.zoslabene);
                crate::hlasitost::zoslab_pcm(&data[..ramcov * na_ramec], s16, g, &mut zoslabene);
                Some((zoslabene, true))
            } else {
                None
            };
            let r = match prevod.as_ref() {
                Some((b, _)) => self.zapis_zariadeniu(b),
                None => self.zapis_zariadeniu(&data[..ramcov * na_ramec]),
            };
            match prevod {
                Some((b, false)) => self.prevod = b,
                Some((b, true)) => self.zoslabene = b,
                None => {}
            }
            let n = r?;
            self.ramcov_spolu += n as u64;
            Ok(n)
        }

        /// **H310b:** zápis prevádza vzorky (podrámce IEC 60958, tvar pokusu H274, softvérová hlasitosť `zisk`).
        fn prevadza(&self, zisk: Option<u32>) -> bool {
            self.format == Format::Iec958
                || self.pokus.is_some_and(|v| v.tvar.ma_riadenie() && self.format == Format::S32Le)
                || zisk.is_some()
        }

        /// **H310b:** voľné miesto v zariadení (rámce) podľa `SNDRV_PCM_IOCTL_DELAY` – buffer mínus rámce, ktoré
        /// ešte nezazneli (oneskorenie zahŕňa aj FIFO za bufferom, odhad je teda skôr menší); `None` = zariadenie
        /// stav nehlási (podtečenie, zastavené) – zápis to zistí sám.
        fn volnych_ramcov(&self) -> Option<usize> {
            let d = self.zariadenie.oneskorenie().ok()?;
            Some((self.buffer as i64 - d.max(0)).max(0) as usize)
        }

        /// **H310b:** zastaví bežiaci prúd (`SNDRV_PCM_IOCTL_DROP`); pri priechode sa zastavenie započíta a prvých
        /// [`HLASENYCH_ZASTAVENI`] ide do denníka (`ZVUK_PRIECHOD_ZASTAVENIE n=1 dovod=pauza|posun|strazca|poistka`).
        fn zastav_prud(&mut self, dovod: &str, bezal: bool) {
            // H324: čerstvo otvorené zariadenie (od otvorenia bez zápisu) nebežalo – nie je čo zastaviť
            if self.priechod && bezal && !self.cerstve {
                self.zastaveni += 1;
                if self.zastaveni <= HLASENYCH_ZASTAVENI {
                    println!("{}", riadok_zastavenia(self.zastaveni, dovod, self.zapisanych));
                }
            }
            self.zariadenie.zastav();
        }

        /// **H324:** priechod cez I2S v tvare B/P/C/U/V (Amlogic – vysielač HDMI dw-hdmi so vstupom I2S).
        fn i2s_priechod(&self) -> bool {
            self.priechod && self.format == Format::S32Le && self.pokus.is_some_and(|v| v.tvar.ma_riadenie())
        }

        /// **H324 – po zastavení prúdu (DROP pri pauze, posune, strážcovi; podtečenie) pripraví zariadenie na ďalší
        /// štart.** Priechod cez I2S: zastavenie vypne takty I2S do vysielača HDMI uprostred rámca a jeho FIFO sa
        /// nuluje len pri `hw_params` kodeku (zapnutie cesty DAPM – [F] zdroje jadra, H310b); samotné PREPARE cestu
        /// nevypne. Preto sa zariadenie **zavrie a otvorí znova** – ďalší štart je potom ten istý ako prvý štart
        /// filmu (H310b: bez START → DROP → START). Zariadenie, do ktorého sa od otvorenia nič nezapísalo, a iné
        /// cesty (PCM, podrámce IEC 60958) dostanú len PREPARE ako doteraz.
        fn priprav_po_zastaveni(&mut self, dovod: &str) -> std::io::Result<()> {
            if self.i2s_priechod() && !self.cerstve {
                let t = self.zariadenie.cas_ns();
                let vysledok = self.zariadenie.otvor_znova();
                let ms = self.zariadenie.cas_ns().saturating_sub(t) / 1_000_000;
                match vysledok {
                    Ok(true) => {
                        self.obnov += 1;
                        self.cerstve = true;
                        self.snimok = false;
                        self.snimok_od = None;
                        if self.obnov <= HLASENYCH_OBNOV {
                            println!("{}", riadok_obnovy(self.obnov, dovod, "ok", ms));
                        }
                        return Ok(());
                    }
                    Ok(false) => {}
                    Err(e) => {
                        self.chyb_obnovy += 1;
                        let v = format!("chyba({e})").replace(' ', "_");
                        println!("{}", riadok_obnovy(self.obnov + self.chyb_obnovy, dovod, &v, ms));
                    }
                }
            }
            self.zariadenie.priprav()
        }

        /// **H310b:** raz po otvorení zariadenia počas priechodu, keď zahralo aspoň [`SNIMOK_PO_S`] s – volajúci vtedy
        /// zapíše registre vysielača HDMI (`ZVUK_HDMI_REGISTRE cesta=priechod_beh`: zmerané CTS pri bežiacom I2S).
        /// **H324:** po každom otvorení znova (pauza, posun) ešte raz – registre po novom štarte.
        pub fn cas_na_snimok(&mut self) -> bool {
            if self.snimok || !self.priechod {
                return false;
            }
            // zariadenie, ktoré nehrá (pripravené, zastavené), oneskorenie nehlási – snímok až za behu
            let Ok(d) = self.zariadenie.oneskorenie() else { return false };
            let hrane = self.zapisanych.saturating_sub(d.max(0) as u64);
            // H324: po otvorení znova (pauza, posun) sa 3 s rátajú od prvého merania za behu; posun počet rámcov nuluje
            let od = self.snimok_od.filter(|&od| od <= hrane).unwrap_or(hrane);
            self.snimok_od = Some(od);
            self.snimok = hrane - od >= u64::from(self.takt) * SNIMOK_PO_S;
            self.snimok
        }

        /// Zapíše bajty (celé rámce, už v tvare pre zariadenie); podtečenie sa započíta a zariadenie pripraví.
        fn zapis_zariadeniu(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            let na_ramec = self.bajtov_na_ramec();
            let ramcov = buf.len() / na_ramec;
            if ramcov == 0 {
                return Ok(0);
            }
            for _ in 0..2 {
                match self.zariadenie.zapis(buf, ramcov) {
                    Ok(n) => {
                        let n = n.min(ramcov);
                        self.zapisanych += n as u64;
                        self.cerstve &= n == 0;
                        if let Some(h) = self.historia.as_mut() {
                            h.extend(&buf[..n * na_ramec]);
                            let najviac = self.buffer as usize * na_ramec;
                            if h.len() > najviac {
                                h.drain(..h.len() - najviac);
                            }
                        }
                        return Ok(n);
                    }
                    Err(e) if je_skus_znova(&e) => return Ok(0),
                    Err(e) if e.raw_os_error() == Some(EPIPE) => {
                        self.podteceni += 1;
                        // H310b: podtečenie zastavilo bežiaci prúd (jadro – stop_threshold)
                        if self.priechod {
                            self.zastaveni += 1;
                            if self.zastaveni <= HLASENYCH_ZASTAVENI {
                                println!(
                                    "{}",
                                    riadok_zastavenia(self.zastaveni, "podtecenie", self.zapisanych)
                                );
                            }
                        }
                        self.priprav_po_zastaveni("podtecenie")?;
                    }
                    Err(e) => return Err(e),
                }
            }
            Ok(0)
        }

        /// Pauza zariadenia (A8). H118: vráti vždy `true` – pauza sa vždy urobí bez posunu: zariadenie, ktoré
        /// pauzu vie, sa zastaví (`SNDRV_PCM_IOCTL_PAUSE`, argument hodnotou); inak pauza programom (nezahraté
        /// rámce sa odložia, zariadenie sa vyprázdni a zápis stojí). Pokračovanie pustí zariadenie, resp. zápis
        /// (odložené rámce prvé) – čas zvuku ostáva spojitý, dekodér obrazu sa nereštartuje.
        pub fn pauza(&mut self, zapni: bool) -> bool {
            let t = self.zariadenie.cas_ns();
            if zapni {
                if self.pauza != PauzaZvuku::Nie {
                    return true;
                }
                // H239: priechod – pauza programom (vyrovnávacia pamäť zariadenia sa zahodí, televízor nedostane
                // zastavené slovo dávky IEC 61937)
                if self.vie_pauzu && !self.priechod {
                    match self.zariadenie.pauza(true) {
                        Ok(()) => {
                            self.pauza = PauzaZvuku::Zariadenie;
                            self.pauz_zariadenim += 1;
                            return true;
                        }
                        // zariadenie nehrá (pred štartom, po podtečení) – nič v ňom neznie, stačí nezapisovať
                        Err(e) if e.raw_os_error() == Some(EBADFD) => {}
                        Err(_) => {
                            self.chyb_pauzy += 1;
                            self.odloz_nezahrate("pauza");
                        }
                    }
                } else {
                    self.odloz_nezahrate("pauza");
                }
                self.pauza = PauzaZvuku::Program;
                self.pauz_programom += 1;
            } else {
                if self.pauza == PauzaZvuku::Zariadenie && self.zariadenie.pauza(false).is_err() {
                    // zariadenie by ostalo stáť (zvuk by mlčal do ďalšej pauzy) – vyprázdniť a pripraviť znova
                    self.chyb_pauzy += 1;
                    self.odloz_nezahrate("pokracovanie");
                }
                self.pauza = PauzaZvuku::Nie;
                // strážca zaseknutia počíta od pokračovania
                self.hrane.1 = t;
            }
            true
        }

        /// H118: nezahraté rámce (posledné zapísané) sa odložia na zápis po pokračovaní, zariadenie sa vyprázdni
        /// a pripraví. Rámce, ktoré história nemá (zariadenie, ktoré pauzu hlási), sa stratia – ostávajú
        /// započítané, hodiny po pokračovaní poskočia o ne (obraz ich dobehne).
        fn odloz_nezahrate(&mut self, dovod: &str) {
            let na_ramec = self.bajtov_na_ramec();
            // H310b: DROP nižšie – `zapisanych` sa tu ešte zníži, zastavenie sa počíta, ak niečo hralo
            let hralo = self.zapisanych > 0;
            let d = self.zariadenie.oneskorenie().unwrap_or(0).clamp(0, self.zapisanych as i64) as usize;
            if let Some(h) = self.historia.as_mut() {
                let k = (d * na_ramec).min(h.len()) / na_ramec * na_ramec;
                let mut nove: Vec<u8> = h.range(h.len() - k..).copied().collect();
                // pred rámcami, ktoré čakali od predošlej pauzy (ešte neboli v zariadení)
                nove.extend_from_slice(&self.odlozene[self.odlozene_od.min(self.odlozene.len())..]);
                h.truncate(h.len() - k);
                // H239: priechod – rozbitá dávka pred prvou celou sa nahradí tichom IEC 61937 (nuly) – po pokračovaní
                // televízor dostane ticho a celé dávky, nie úlomok (praskanie)
                if self.priechod {
                    let tvar = self.pokus.map(|v| v.tvar);
                    let od = zaciatok_davky_tvaru(&nove, self.format, na_ramec, tvar)
                        .unwrap_or(nove.len() / na_ramec * na_ramec);
                    // H244: podrámce IEC 60958 – len údaje nula; preambula a bit stavu kanála („nie PCM“) ostanú,
                    // parita znova (nulový podrámec by televízoru dal stav kanála PCM)
                    if self.format == Format::Iec958 {
                        for p in nove[..od].chunks_exact_mut(4) {
                            let s = u32::from_le_bytes([p[0], p[1], p[2], p[3]]) & 0x7000_000F;
                            let s = s | (((s >> 4).count_ones() & 1) << 31);
                            p.copy_from_slice(&s.to_le_bytes());
                        }
                    } else if let Some(t) = tvar.filter(|t| t.ma_riadenie() && self.format == Format::S32Le) {
                        // H274: tvar s B/P/C/U/V – len údaje nula, blok stavu kanála pokračuje
                        for p in nove[..od].chunks_exact_mut(4) {
                            let w = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
                            p.copy_from_slice(&crate::pokus_priechodu::ticho_slova(t, w).to_le_bytes());
                        }
                    } else {
                        nove[..od].fill(0);
                    }
                }
                self.odlozene = nove;
                self.odlozene_od = 0;
                self.zapisanych -= (k / na_ramec) as u64;
            }
            self.zastav_prud(dovod, hralo);
            let _ = self.priprav_po_zastaveni(dovod);
        }

        /// Posun (A8): zahodí nezahraté rámce a pripraví zariadenie znova; ďalšie merania rátajú rámce od nuly (R5d).
        /// H118: posun počas pauzy – zariadenie je prázdne a zápis počká na pokračovanie (doteraz DROP zrušil pauzu
        /// zariadenia a zvuk spred cieľa hral počas pauzy).
        pub fn zahod(&mut self) {
            self.posunov += 1;
            self.vyprazdni("posun");
        }

        /// Zahodí nezahraté rámce (posun, koniec poistky) – bez počítania posunu.
        fn vyprazdni(&mut self, dovod: &str) {
            let bezal = self.zapisanych > 0;
            self.zastav_prud(dovod, bezal);
            let _ = self.priprav_po_zastaveni(dovod);
            self.zapisanych = 0;
            self.odlozene.clear();
            self.odlozene_od = 0;
            if let Some(h) = self.historia.as_mut() {
                h.clear();
            }
            if self.pauza != PauzaZvuku::Nie {
                self.pauza = PauzaZvuku::Program;
            }
            self.hrane = (0, self.zariadenie.cas_ns());
        }

        /// **H126 (nález H125 bod 2):** koniec príkazov ovládača v kole slučky prehrávača – `posunute` = slučka v tomto
        /// kole posunula (nezahraté rámce spred cieľa preč, [`PrudZvuku::zahod`]), `pokracuj` = v dávke bolo
        /// Pokračovať (pustenie pauzy, [`PrudZvuku::pauza`]). Najprv vyprázdniť, potom pustiť: OSD po pauze pošle
        /// v jednej dávke `[PosunNa, Pokracuj]` a zariadenie s pauzou (X96) pustené hneď pri Pokračovať hralo zvuk
        /// spred cieľa, kým slučka posúvala (posun kontajnera, dekodér odznova – 60 ms = 2880 rámcov pri 48 kHz).
        pub fn po_prikazoch(&mut self, posunute: bool, pokracuj: bool) {
            if posunute {
                self.zahod();
            }
            if pokracuj {
                self.pauza(false);
            }
        }

        /// **H229 – poistka priechodu a LPCM nad 2 kanály:** zapíše 100 ms ticha (nuly – pri IEC 61937 prázdne údaje,
        /// televízor nič neprehrá), `pockaj` (na krabičke 60 ms spánku, raz pri štarte filmu) a overí, že zariadenie
        /// hrá – rámcov v ňom ubudlo (alebo dohralo všetko). Potom ho vyprázdni ako po posune. `Err` = zvukové
        /// hodiny sa nehýbu (ovládač nastavenie prijal, ale nehrá) – prehrávač prejde na náš dekodér a stereo.
        ///
        /// **H239 – poistka b:** hodiny sa musia pohnúť do 1 s – `pockaj` sa zopakuje najviac [`KROKOV_OVERENIA`]×
        /// (16 × 60 ms), kým v zariadení rámcov neubudne; zariadenie, ktoré hrá, prejde hneď po prvom čakaní.
        pub fn over_pohyb(&mut self, mut pockaj: impl FnMut()) -> Result<(), String> {
            let ramcov = (self.takt as usize / 10).max(self.perioda as usize);
            let ticho = vec![0u8; ramcov * self.bajtov_na_ramec()];
            let zapisane = self.zapis(&ticho).map_err(|e| format!("zápis ticha: {e}"))?;
            let pred = self.oneskorenie();
            let mut po = pred;
            for _ in 0..KROKOV_OVERENIA {
                pockaj();
                po = self.oneskorenie();
                if !matches!((pred, po), (Some(a), Some(b)) if b >= a && a > 0) {
                    break;
                }
            }
            self.vyprazdni("poistka");
            match (zapisane, pred, po) {
                (0, _, _) => Err("zariadenie neprijalo ani rámec".into()),
                (_, Some(a), Some(b)) if b >= a && a > 0 => {
                    Err(format!("zariadenie nehrá (v ňom {a} → {b} rámcov)"))
                }
                _ => Ok(()),
            }
        }

        /// Rámce v zariadení, ktoré ešte nezazneli.
        pub fn oneskorenie(&self) -> Option<i64> {
            self.zariadenie.oneskorenie().ok()
        }

        /// Meranie pre hodiny prehrávania (R5c). H118: strážca – zariadenie mimo pauzy, ktoré má čo hrať a
        /// [`ZASEKNUTIE_NS`] nezahralo ani rámec, sa vyprázdni a pripraví znova (nezahraté rámce sa zapíšu znova,
        /// ak ich história má) a hlási `FILM_UPOZORNENIE zvuk: zariadenie stojí`.
        pub fn meranie(&mut self) -> Option<MeranieZvuku> {
            let d = self.oneskorenie()?.max(0) as u64;
            let t = self.zariadenie.cas_ns();
            let hrane = self.zapisanych.saturating_sub(d);
            if hrane != self.hrane.0 || self.pauza != PauzaZvuku::Nie || d < self.perioda as u64 {
                // H126: zariadenie znova hrá – odstup strážcu odznova
                if hrane > self.hrane.0 && self.zaseknuti_za_sebou > 0 {
                    if self.zaseknuti_za_sebou > ZASEKNUTI_BEZ_ODKLADU {
                        println!(
                            "FILM_UPOZORNENIE zvuk: zariadenie znova hrá (po {} zaseknutiach za sebou)",
                            self.zaseknuti_za_sebou
                        );
                    }
                    self.zaseknuti_za_sebou = 0;
                }
                self.hrane = (hrane, t);
            } else if t.saturating_sub(self.hrane.1) >= lehota_zaseknutia(self.zaseknuti_za_sebou) {
                self.zaseknuti += 1;
                self.zaseknuti_za_sebou += 1;
                if hlasit_zaseknutie(self.zaseknuti_za_sebou) {
                    println!(
                        "FILM_UPOZORNENIE zvuk: zariadenie stojí {} ms (v ňom {d} rámcov) – vyprázdnené a pripravené \
                         znova (zaseknuti={}, za sebou {}, ďalší zásah najskôr o {} s)",
                        t.saturating_sub(self.hrane.1) / 1_000_000,
                        self.zaseknuti,
                        self.zaseknuti_za_sebou,
                        lehota_zaseknutia(self.zaseknuti_za_sebou) / 1_000_000_000
                    );
                }
                self.odloz_nezahrate("strazca");
                self.hrane = (self.zapisanych, t);
                return None;
            }
            Some(MeranieZvuku { odovzdanych_ramcov: self.zapisanych, oneskorenie_ramcov: d, monotonny_ns: t })
        }

        /// H118: časť riadku `FILM_ZVUK` o pauze a celkovom zápise.
        pub fn riadok_pauzy(&self) -> String {
            format!(
                "ramcov_spolu={} pauza_zariadenia={} pauz_zariadenim={} pauz_programom={} chyb_pauzy={} zaseknuti={}",
                self.ramcov_spolu,
                if self.vie_pauzu { "ano" } else { "nie" },
                self.pauz_zariadenim,
                self.pauz_programom,
                self.chyb_pauzy,
                self.zaseknuti
            )
        }
    }

    impl<Z: Alsa> Drop for PrudZvuku<Z> {
        fn drop(&mut self) {
            self.zariadenie.zastav();
            // H324: súčet otvorení znova (jednotlivo ide do denníka len prvých HLASENYCH_OBNOV)
            if self.obnov + self.chyb_obnovy > 0 {
                println!("ZVUK_PRIECHOD_OBNOVA spolu={} chyb={}", self.obnov, self.chyb_obnovy);
            }
            // H239: priechod skončil – Domov znova mení softvérovú hlasitosť; stav kanála HDMI späť na PCM
            if self.znacka {
                let _ = std::fs::remove_file(crate::hlasitost::SUBOR_PRIECHODU);
            }
            if let Some(k) = self.obnov_stav_karty.take()
                && let Some(r) = crate::zvuk_cesta::stav_kanala_hdmi(&k, None).0
            {
                println!("FILM_ZVUK_STAV {r}");
            }
        }
    }

    #[cfg(test)]
    mod skusky {
        use super::*;

        #[test]
        fn poradie_kariet_s_prednostnou_h26() {
            let mut z: Vec<(String, String)> = [("pcmC0D0p", "Headphones"), ("pcmC1D0p", "vc4hdmi0")]
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect();
            zorad_zariadenia(&mut z, None);
            assert_eq!(z[0].1, "vc4hdmi0", "bez voľby HDMI najprv");
            zorad_zariadenia(&mut z, Some("Headphones"));
            assert_eq!(z[0].1, "Headphones");
            zorad_zariadenia(&mut z, Some("neexistuje"));
            assert_eq!(z[0].1, "vc4hdmi0");
        }

        /// EDID s blokom CTA-861: základný blok (128 B) + rozšírenie s dátovými blokmi.
        fn edid(bloky: &[&[u8]], priznaky: u8) -> Vec<u8> {
            let mut e = vec![0u8; 128];
            e[126] = 1;
            let mut x = vec![0x02, 0x03, 0, priznaky];
            for b in bloky {
                x.extend_from_slice(b);
            }
            x[2] = x.len() as u8;
            x.resize(128, 0);
            e.extend_from_slice(&x);
            e
        }

        #[test]
        fn zvuk_televizora_z_edid() {
            // LPCM 2 k. 32/44,1/48 kHz 16/20/24 b; LPCM 8 k. 48/96 kHz 24 b; AC-3 6 k.; E-AC-3; HDMI VSDB s latenciou
            let zvuk = [0x2C, 0x09, 0x07, 0x07, 0x0F, 0x14, 0x04, 0x15, 0x07, 0x50, 0x57, 0x06, 0x01];
            let vsdb = [0x6A, 0x03, 0x0C, 0x00, 0x10, 0x00, 0x00, 0x00, 0x80, 0x15, 0x0B];
            let z = zvuk_z_edid(&edid(&[&zvuk, &vsdb], 0x40)).unwrap();
            assert_eq!(z.lpcm_kanalov, 8);
            assert_eq!(z.frekvencie, vec![32_000, 44_100, 48_000, 96_000]);
            assert_eq!(z.max_bitov, 24);
            assert!(z.ac3 && z.eac3);
            assert_eq!(z.oneskorenie_ms, Some(20));
            // len príznak „základný zvuk“ bez krátkych popisov
            let z = zvuk_z_edid(&edid(&[], 0x40)).unwrap();
            assert_eq!((z.lpcm_kanalov, z.max_bitov), (2, 16));
            assert_eq!(z.frekvencie, vec![32_000, 44_100, 48_000]);
            // bez zvuku (monitor DVI, alebo CTA bez zvuku)
            assert_eq!(zvuk_z_edid(&[0u8; 128]), None);
            assert_eq!(zvuk_z_edid(&edid(&[], 0x00)), None);
            // poškodená dĺžka bloku nespôsobí pád
            assert_eq!(zvuk_z_edid(&edid(&[&[0x3F, 0x09]], 0)), None);
        }

        #[test]
        fn struktury_a_volania_ako_v_jadre() {
            assert_eq!(HW_REFINE, 0xC260_4110);
            assert_eq!(HW_PARAMS, 0xC260_4111);
            assert_eq!(WRITEI, 0x4018_4150);
            assert_eq!(DELAY, 0x8008_4121);
            assert_eq!(DROP, 0x0000_4143);
            assert_eq!(PAUSE, 0x4004_4145);
        }

        // -----------------------------------------------------------------------------------------------------
        // H118: pauza zvuku bez posunu – falošné zariadenie ALSA (stavy ako `sound/core/pcm_native.c`)
        // -----------------------------------------------------------------------------------------------------

        use std::cell::RefCell;
        use std::collections::VecDeque;
        use std::rc::Rc;

        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        enum StavF {
            Pripravene,
            Bezi,
            Pauza,
            Stoji,
        }

        /// Vnútro falošného zariadenia: rámce v ňom (číslo rámca), zahrané rámce, čas, argumenty PAUSE.
        struct Vnutro {
            vie_pauzu: bool,
            /// X96 pred opravou: „pustiť“ sa nepodarí (zariadenie ostane stáť)
            pustenie_zlyha: bool,
            /// zariadenie hrá len keď `true` (zaseknutá DMA)
            dma: bool,
            buffer: usize,
            start: usize,
            stav: StavF,
            fronta: VecDeque<i32>,
            zahrate: Vec<i32>,
            cas: i64,
            argumenty_pauzy: Vec<bool>,
            /// H324: zariadenie sa vie zavrieť a otvoriť znova (`None` = nevie, `Some(Err)` = otvorenie zlyhá)
            znova: Option<Result<(), i32>>,
            otvoreni_znova: u32,
            pripraveni: u32,
        }

        #[derive(Clone)]
        struct Falosne(Rc<RefCell<Vnutro>>);

        fn chyba(kod: i32) -> std::io::Error {
            std::io::Error::from_raw_os_error(kod)
        }

        impl Alsa for Falosne {
            fn fd(&self) -> i32 {
                -1
            }
            fn pauza(&mut self, push: bool) -> std::io::Result<()> {
                let mut v = self.0.borrow_mut();
                v.argumenty_pauzy.push(push);
                if !v.vie_pauzu {
                    return Err(chyba(38));
                }
                v.stav = match (push, v.stav) {
                    (true, StavF::Bezi) => StavF::Pauza,
                    (false, StavF::Pauza) if !v.pustenie_zlyha => StavF::Bezi,
                    _ => return Err(chyba(EBADFD)),
                };
                Ok(())
            }
            fn oneskorenie(&self) -> std::io::Result<i64> {
                let v = self.0.borrow();
                if v.stav == StavF::Stoji { Err(chyba(EBADFD)) } else { Ok(v.fronta.len() as i64) }
            }
            fn zastav(&mut self) {
                let mut v = self.0.borrow_mut();
                v.fronta.clear();
                v.stav = StavF::Stoji;
            }
            fn priprav(&mut self) -> std::io::Result<()> {
                let mut v = self.0.borrow_mut();
                v.stav = StavF::Pripravene;
                v.pripraveni += 1;
                Ok(())
            }
            fn otvor_znova(&mut self) -> std::io::Result<bool> {
                let mut v = self.0.borrow_mut();
                match v.znova {
                    None => Ok(false),
                    Some(Err(kod)) => Err(chyba(kod)),
                    Some(Ok(())) => {
                        v.fronta.clear();
                        v.stav = StavF::Pripravene;
                        v.otvoreni_znova += 1;
                        v.cas += 12_000_000;
                        Ok(true)
                    }
                }
            }
            fn zapis(&mut self, data: &[u8], ramcov: usize) -> std::io::Result<usize> {
                let mut v = self.0.borrow_mut();
                if v.stav == StavF::Stoji {
                    return Err(chyba(EBADFD));
                }
                let n = ramcov.min(v.buffer - v.fronta.len());
                if n == 0 {
                    return Err(chyba(11));
                }
                for k in 0..n {
                    let r = &data[k * 8..k * 8 + 4];
                    v.fronta.push_back(i32::from_le_bytes([r[0], r[1], r[2], r[3]]));
                }
                if v.stav == StavF::Pripravene && v.fronta.len() >= v.start {
                    v.stav = StavF::Bezi;
                }
                Ok(n)
            }
            fn cas_ns(&self) -> i64 {
                self.0.borrow().cas
            }
        }

        impl Falosne {
            fn nove(vie_pauzu: bool) -> Falosne {
                Falosne(Rc::new(RefCell::new(Vnutro {
                    vie_pauzu,
                    pustenie_zlyha: false,
                    dma: true,
                    buffer: 48_000,
                    start: 960,
                    stav: StavF::Pripravene,
                    fronta: VecDeque::new(),
                    zahrate: Vec::new(),
                    cas: 1_000_000_000,
                    argumenty_pauzy: Vec::new(),
                    znova: None,
                    otvoreni_znova: 0,
                    pripraveni: 0,
                })))
            }
            /// Uplynie `ms` – bežiace zariadenie zahrá 48 rámcov za ms.
            fn uplynie(&self, ms: i64) {
                let mut v = self.0.borrow_mut();
                v.cas += ms * 1_000_000;
                if v.stav == StavF::Bezi && v.dma {
                    for _ in 0..48 * ms {
                        let Some(k) = v.fronta.pop_front() else { break };
                        v.zahrate.push(k);
                    }
                }
            }
        }

        /// Prehrávač v malom: bloky po 1536 rámcoch (číslo rámca vo vzorke), dopĺňanie ako slučka prehrávača,
        /// hodiny jadra prehrávania z meraní, pauza a pokračovanie ako príkazy ovládača.
        struct Sim {
            f: Falosne,
            z: PrudZvuku<Falosne>,
            h: orchidea_media::hodiny::HodinyPrehravania,
            dalsi: i32,
            cakajuci: Option<(Vec<u8>, usize)>,
            najvacsia_odchylka_ns: i64,
        }

        impl Sim {
            fn nova(vie_pauzu: bool) -> Sim {
                let f = Falosne::nove(vie_pauzu);
                let n = NastavenieHdmi {
                    format: FormatVzoriekHdmi::S32Le,
                    frekvencia: 48_000,
                    kanalov: 2,
                    pridelenie_cta: 0,
                    stav_kanala: [0; 24],
                    priechod: None,
                };
                let z = PrudZvuku::nad(f.clone(), Format::S32Le, 2, 48_000, (48_000, 960), &n, vie_pauzu);
                let h = orchidea_media::hodiny::HodinyPrehravania::zo_zvuku(48_000, 0);
                Sim { f, z, h, dalsi: 0, cakajuci: None, najvacsia_odchylka_ns: 0 }
            }

            fn blok(&mut self) -> Vec<u8> {
                let mut b = Vec::with_capacity(1536 * 8);
                for k in self.dalsi..self.dalsi + 1536 {
                    b.extend_from_slice(&k.to_le_bytes());
                    b.extend_from_slice(&k.to_le_bytes());
                }
                self.dalsi += 1536;
                b
            }

            /// Jedno kolo slučky: dopĺňanie, meranie, kontrola A/V (čas hodín − čas práve hraného rámca).
            fn kolo(&mut self) {
                for _ in 0..64 {
                    if self.cakajuci.is_none() {
                        self.cakajuci = Some((self.blok(), 0));
                    }
                    let Some((data, od)) = self.cakajuci.as_mut() else { break };
                    let n = self.z.zapis(&data[*od..]).unwrap();
                    if n == 0 {
                        break;
                    }
                    *od += n * 8;
                    if *od >= data.len() {
                        self.cakajuci = None;
                    }
                }
                if let Some(m) = self.z.meranie() {
                    self.h.meranie(&m);
                }
                let v = self.f.0.borrow();
                if let (StavF::Bezi, Some(&k), Some(c)) = (v.stav, v.zahrate.last(), self.h.cas_ns(v.cas))
                    && self.z.stav_pauzy() == PauzaZvuku::Nie
                {
                    let zvuk = k as i64 * 1_000_000_000 / 48_000;
                    self.najvacsia_odchylka_ns = self.najvacsia_odchylka_ns.max((c - zvuk).abs());
                }
            }

            fn hraj(&mut self, ms: i64) {
                for _ in 0..ms / 10 {
                    self.f.uplynie(10);
                    self.kolo();
                }
            }

            fn pauza(&mut self) {
                let t = self.f.cas_ns();
                self.h.pauza(t);
                assert!(self.z.pauza(true), "H118: pauza vždy bez posunu");
            }

            fn pokracuj(&mut self) {
                let t = self.f.cas_ns();
                self.h.pokracuj(t);
                assert!(self.z.pauza(false));
            }

            fn zahrate(&self) -> Vec<i32> {
                self.f.0.borrow().zahrate.clone()
            }
        }

        /// Zahrané rámce idú za sebou bez diery a bez opakovania.
        fn bez_diery(z: &[i32]) {
            for (i, &k) in z.iter().enumerate() {
                assert_eq!(k, i as i32, "rámec {i}: zahraný {k} – diera alebo opakovanie");
            }
        }

        /// **H118:** zariadenie **bez pauzy** (falošné, `SNDRV_PCM_INFO_PAUSE` chýba): pauza programom – počas pauzy
        /// nič neznie, po Pokračovať sa zvuk zapisuje a hrá ďalej presne od miesta pauzy (nezahraté rámce sa
        /// zapíšu znova), A/V odchýlka do 100 ms; žiadne PAUSE ioctl, žiadny posun.
        #[test]
        fn h118_pauza_zariadenia_bez_pauzy() {
            let mut s = Sim::nova(false);
            s.hraj(5_000);
            let pred = s.zahrate().len();
            assert!(pred > 4 * 48_000, "hrá: {pred}");
            s.pauza();
            assert_eq!(s.z.stav_pauzy(), PauzaZvuku::Program);
            assert!(!s.z.moze_zapisovat(), "pri pauze programom sa na miesto nečaká (budenie naprázdno)");
            let stoji = s.h.cas_ns(s.f.cas_ns());
            s.hraj(7_000);
            assert_eq!(s.zahrate().len(), pred, "počas pauzy nič neznie");
            assert_eq!(s.h.cas_ns(s.f.cas_ns()), stoji, "hodiny stoja");
            s.pokracuj();
            let zapisanych_pred = s.z.ramcov_spolu;
            s.hraj(5_000);
            let po = s.zahrate().len();
            assert!(po >= pred + 4 * 48_000, "po pokračovaní hrá: {pred} → {po}");
            assert!(s.z.ramcov_spolu > zapisanych_pred, "bloky sa zapisujú do zariadenia");
            bez_diery(&s.zahrate());
            assert!(s.najvacsia_odchylka_ns <= 100_000_000, "A/V {} ms", s.najvacsia_odchylka_ns / 1_000_000);
            // druhá pauza hneď po pokračovaní (odložené ešte nie sú celé v zariadení) – tiež bez diery
            s.pauza();
            s.hraj(1_000);
            s.pokracuj();
            s.f.uplynie(5);
            s.pauza();
            s.hraj(500);
            s.pokracuj();
            s.hraj(3_000);
            bez_diery(&s.zahrate());
            assert!(s.najvacsia_odchylka_ns <= 100_000_000, "A/V {} ms", s.najvacsia_odchylka_ns / 1_000_000);
            assert_eq!(s.z.pauz_programom, 3);
            assert!(s.f.0.borrow().argumenty_pauzy.is_empty(), "zariadenie bez pauzy – PAUSE sa nevolá");
            assert_eq!((s.z.chyb_pauzy, s.z.zaseknuti, s.z.podteceni), (0, 0, 0));
        }

        /// **H118:** zariadenie **s pauzou** – PAUSE zastaviť a potom pustiť (argument hodnotou: `true`, `false`;
        /// doteraz ukazovateľ = vždy „zastaviť“ a zvuk po pokračovaní mlčal), bez diery, A/V do 100 ms.
        #[test]
        fn h118_pauza_zariadenim() {
            let mut s = Sim::nova(true);
            s.hraj(3_000);
            let pred = s.zahrate().len();
            s.pauza();
            assert_eq!(s.z.stav_pauzy(), PauzaZvuku::Zariadenie);
            s.hraj(4_000);
            assert_eq!(s.zahrate().len(), pred, "počas pauzy nič neznie");
            s.pokracuj();
            s.hraj(3_000);
            assert!(s.zahrate().len() >= pred + 2 * 48_000, "po pokračovaní hrá");
            bez_diery(&s.zahrate());
            assert!(s.najvacsia_odchylka_ns <= 100_000_000, "A/V {} ms", s.najvacsia_odchylka_ns / 1_000_000);
            assert_eq!(s.f.0.borrow().argumenty_pauzy, vec![true, false]);
            assert_eq!((s.z.pauz_zariadenim, s.z.pauz_programom, s.z.chyb_pauzy), (1, 0, 0));
        }

        /// **H118:** chyba X96 pred opravou – „pustiť“ sa nepodarí a zariadenie ostane stáť: prúd ho vyprázdni,
        /// pripraví a zvuk ide ďalej (stratí sa najviac buffer, hodiny ho dobehnú); zariadenie, ktoré mimo pauzy
        /// prestane hrať, strážca po 2 s vyprázdni a zvuk ide ďalej.
        #[test]
        fn h118_zariadenie_po_pauze_stoji() {
            let mut s = Sim::nova(true);
            s.f.0.borrow_mut().pustenie_zlyha = true;
            s.hraj(3_000);
            s.pauza();
            s.hraj(2_000);
            let pred = s.zahrate().len();
            s.pokracuj();
            s.hraj(3_000);
            assert!(s.zahrate().len() >= pred + 2 * 48_000, "zvuk ide ďalej");
            assert_eq!(s.z.chyb_pauzy, 1);
            // zaseknutá DMA mimo pauzy
            s.f.0.borrow_mut().dma = false;
            s.hraj(2_500);
            let pred = s.zahrate().len();
            s.f.0.borrow_mut().dma = true;
            s.hraj(1_000);
            assert_eq!(s.z.zaseknuti, 1);
            assert!(s.zahrate().len() > pred, "po strážcovi hrá");
        }

        /// **H126 (nález H125 bod 2):** pauza zariadením (X96), počas nej posun z OSD a OK – dávka
        /// `[PosunNa, Pokracuj]` v jednom kole slučky, posun (kontajner, dekodér odznova) trvá 60 ms. Staré poradie
        /// (pustiť pri Pokračovať, vyprázdniť až po posune) zahrá 2880 rámcov (60 ms) spred cieľa;
        /// [`PrudZvuku::po_prikazoch`] (vyprázdniť, potom pustiť) ani jeden a zvuk od cieľa ide bez diery.
        #[test]
        fn h126_pokracovanie_v_davke_s_posunom() {
            for nove in [false, true] {
                let mut s = Sim::nova(true);
                s.hraj(2_000);
                s.pauza();
                s.hraj(500);
                let stare = s.zahrate().len();
                // kolo slučky: Pokračovať (hodiny), posun na cieľ (nový zvuk od rámca 0) – 60 ms, potom zvuk
                let t = s.f.cas_ns();
                s.h.pokracuj(t);
                s.h.posun(0, t);
                if !nove {
                    assert!(s.z.pauza(false));
                }
                s.f.uplynie(60);
                if nove {
                    s.z.po_prikazoch(true, true);
                } else {
                    s.z.zahod();
                }
                s.cakajuci = None;
                s.dalsi = 0;
                let spred_ciela = s.zahrate().len() - stare;
                assert_eq!(
                    spred_ciela,
                    if nove { 0 } else { 2880 },
                    "rámce spred cieľa (nové poradie: {nove})"
                );
                if nove {
                    s.f.0.borrow_mut().zahrate.clear();
                    s.hraj(2_000);
                    assert!(s.zahrate().len() > 48_000, "po pokračovaní hrá od cieľa");
                    bez_diery(&s.zahrate());
                    assert_eq!(
                        s.f.0.borrow().argumenty_pauzy,
                        vec![true],
                        "pauza zariadenia sa zrušila vyprázdnením"
                    );
                }
            }
        }

        /// **H126 (nález H125 bod 7):** trvalo stojaca DMA (odpojené HDMI) 200 s – strážca zasiahne 2, 4, 6 s, potom
        /// s odstupom 4, 8, 16, 32, 60, 60 s: 9 zásahov (predtým každé 2 s = 100× DROP, PREPARE a riadok); riadky len
        /// pri 1.–4. a 8. Po návrate DMA zvuk hrá a odstup ide odznova (ďalšie zaseknutie po 2 s).
        #[test]
        fn h126_trvalo_stojace_zariadenie_s_odstupom() {
            let lehoty: Vec<i64> = (0..9).map(|n| lehota_zaseknutia(n) / 1_000_000_000).collect();
            assert_eq!(lehoty, [2, 2, 2, 4, 8, 16, 32, 60, 60]);
            assert_eq!(lehota_zaseknutia(u32::MAX), NAJDLHSIE_ZASEKNUTIE_NS);
            let hlasene: Vec<u32> = (1..=40).filter(|&n| hlasit_zaseknutie(n)).collect();
            assert_eq!(hlasene, [1, 2, 3, 4, 8, 16, 32]);
            let mut s = Sim::nova(true);
            s.hraj(1_000);
            s.f.0.borrow_mut().dma = false;
            s.hraj(200_000);
            assert_eq!(s.z.zaseknuti, 9, "zásahy s predlžovaným odstupom");
            s.f.0.borrow_mut().dma = true;
            let pred = s.zahrate().len();
            s.hraj(1_000);
            assert!(s.zahrate().len() > pred, "po návrate DMA hrá");
            assert_eq!(s.z.zaseknuti_za_sebou, 0, "odstup odznova");
            s.f.0.borrow_mut().dma = false;
            s.hraj(2_500);
            assert_eq!(s.z.zaseknuti, 10, "ďalšie zaseknutie znova po 2 s");
        }

        /// **H118:** posun počas pauzy – zariadenie ostane ticho až do Pokračovať (doteraz DROP zrušil pauzu
        /// zariadenia a zvuk hral počas pauzy).
        #[test]
        fn h118_posun_pocas_pauzy() {
            for vie in [true, false] {
                let mut s = Sim::nova(vie);
                s.hraj(2_000);
                s.pauza();
                s.z.zahod();
                s.h.posun(0, s.f.cas_ns());
                s.h.pauza(s.f.cas_ns());
                s.cakajuci = None;
                s.dalsi = 0;
                s.f.0.borrow_mut().zahrate.clear();
                s.hraj(2_000);
                assert!(s.zahrate().is_empty(), "posun počas pauzy: ticho (vie_pauzu={vie})");
                s.pokracuj();
                s.hraj(2_000);
                assert!(s.zahrate().len() > 48_000, "po pokračovaní hrá (vie_pauzu={vie})");
                bez_diery(&s.zahrate());
            }
        }

        /// **H229 – poistka:** zariadenie, ktoré hrá, prejde; zaseknutá DMA (zvukové hodiny stoja) → `Err`; potom
        /// je zariadenie prázdne (film začne od nuly).
        #[test]
        fn h229_over_pohyb() {
            let n = NastavenieHdmi {
                format: FormatVzoriekHdmi::S32Le,
                frekvencia: 48_000,
                kanalov: 2,
                pridelenie_cta: 0,
                stav_kanala: [0; 24],
                priechod: None,
            };
            let f = Falosne::nove(true);
            let mut z = PrudZvuku::nad(f.clone(), Format::S32Le, 2, 48_000, (48_000, 960), &n, true);
            assert_eq!(z.over_pohyb(|| f.uplynie(60)), Ok(()));
            assert!(f.0.borrow().fronta.is_empty() && z.zapisanych == 0, "po skúške prázdne");
            let f = Falosne::nove(true);
            f.0.borrow_mut().dma = false;
            let mut z = PrudZvuku::nad(f.clone(), Format::S32Le, 2, 48_000, (48_000, 960), &n, true);
            let e = z.over_pohyb(|| f.uplynie(60)).unwrap_err();
            assert!(e.contains("nehrá"), "{e}");
        }

        /// **H239 – poistka b:** zvukové hodiny sa musia pohnúť do 1 s – zariadenie, ktoré sa rozbehne po 240 ms,
        /// prejde (5. čakanie); zariadenie, ktoré nehrá ani po [`KROKOV_OVERENIA`] × 60 ms ≈ 1 s, nie.
        #[test]
        fn h239_over_pohyb_do_1_s() {
            let n = NastavenieHdmi {
                format: FormatVzoriekHdmi::S32Le,
                frekvencia: 48_000,
                kanalov: 2,
                pridelenie_cta: 0,
                stav_kanala: [0; 24],
                priechod: None,
            };
            let f = Falosne::nove(true);
            f.0.borrow_mut().dma = false;
            let mut z = PrudZvuku::nad(f.clone(), Format::S32Le, 2, 48_000, (48_000, 960), &n, true);
            let mut krokov = 0;
            let r = z.over_pohyb(|| {
                krokov += 1;
                if krokov == 5 {
                    f.0.borrow_mut().dma = true;
                }
                f.uplynie(60);
            });
            assert_eq!((r, krokov), (Ok(()), 5));
            assert!(
                f.0.borrow().fronta.is_empty() && z.zapisanych == 0 && z.posunov == 0,
                "skúška nie je posun"
            );
            let f = Falosne::nove(true);
            f.0.borrow_mut().dma = false;
            let mut z = PrudZvuku::nad(f.clone(), Format::S32Le, 2, 48_000, (48_000, 960), &n, true);
            let mut krokov = 0;
            let r = z.over_pohyb(|| {
                krokov += 1;
                f.uplynie(60);
            });
            assert!(r.is_err() && krokov == KROKOV_OVERENIA, "{r:?} {krokov}");
            assert!(KROKOV_OVERENIA as i64 * 60 <= 1_000, "do 1 s");
        }

        /// **H239 – pauza a posun pri priechode:** pauza ide programom aj na zariadení, ktoré pauzu vie (vyrovnávacia
        /// pamäť zariadenia sa zahodí – PAUSE sa nevolá); nezahraté rámce sa po pokračovaní zapíšu, úlomok dávky
        /// IEC 61937 pred prvou celou dávkou (Pa 0xF872, Pb 0x4E1F v horných 16 bitoch – I2S S32) je ticho (nuly).
        /// Posun zahodí všetko a ráta sa (`FILM_ZVUK_PRIECHOD posunov=`).
        #[test]
        fn h239_priechod_pauza_a_posun() {
            use orchidea_media::r5::DruhPriechodu;
            let n = NastavenieHdmi {
                format: FormatVzoriekHdmi::S32Le,
                frekvencia: 192_000,
                kanalov: 2,
                pridelenie_cta: 0,
                stav_kanala: [0; 24],
                priechod: Some(DruhPriechodu::Eac3),
            };
            let f = Falosne::nove(true);
            let mut z = PrudZvuku::nad(f.clone(), Format::S32Le, 2, 192_000, (48_000, 960), &n, true);
            assert!(z.priechod());
            let mut data = Vec::new();
            for i in 0..4800i32 {
                let (l, r) = if i == 3000 { (0xF872_0000u32 as i32, 0x4E1F_0000u32 as i32) } else { (i, 0) };
                data.extend_from_slice(&l.to_le_bytes());
                data.extend_from_slice(&r.to_le_bytes());
            }
            assert_eq!(z.zapis(&data).unwrap(), 4800);
            f.uplynie(10);
            assert!(z.pauza(true));
            assert_eq!(z.stav_pauzy(), PauzaZvuku::Program, "priechod – pauza programom");
            assert!(f.0.borrow().argumenty_pauzy.is_empty(), "PAUSE sa pri priechode nevolá");
            assert!(f.0.borrow().fronta.is_empty(), "vyrovnávacia pamäť zariadenia zahodená");
            z.pauza(false);
            assert_eq!(z.zapis(&[]).unwrap(), 0);
            let fr: Vec<i32> = f.0.borrow().fronta.iter().copied().collect();
            assert_eq!(fr.len(), 4320, "nezahraté rámce po pokračovaní");
            assert!(fr[..2520].iter().all(|&x| x == 0), "úlomok dávky → ticho IEC 61937");
            assert_eq!((fr[2520], fr[2521]), (0xF872_0000u32 as i32, 3001), "celá dávka od Pa");
            z.zahod();
            assert!(f.0.borrow().fronta.is_empty());
            assert_eq!((z.posunov, z.chyb(), z.podteceni), (1, 0, 0));
            // bez celej dávky v nezahratých rámcoch – všetko ticho
            let mut d2 = Vec::new();
            for i in 1..=2000i32 {
                d2.extend_from_slice(&i.to_le_bytes());
                d2.extend_from_slice(&0i32.to_le_bytes());
            }
            assert_eq!(z.zapis(&d2).unwrap(), 2000);
            z.pauza(true);
            z.pauza(false);
            z.zapis(&[]).unwrap();
            assert!(f.0.borrow().fronta.iter().all(|&x| x == 0));
            // zaciatok_davky: S16 (slovo v celých 16 bitoch) aj S32; podrámce IEC 60958 sa neprehľadávajú
            let s16 = [1u8, 2, 3, 4, 0x72, 0xF8, 0x1F, 0x4E];
            assert_eq!(zaciatok_davky(&s16, Format::S16Le, 4), Some(4));
            assert_eq!(zaciatok_davky(&s16, Format::Iec958, 4), None);
            assert_eq!(zaciatok_davky(&s16[..4], Format::S16Le, 4), None);
        }

        /// **H274 – priechod cez I2S v tvare pokusu (B, P, C, U, V nad 16 bitmi údajov):** prevod pri zápise podľa
        /// poradia rámca v zariadení (B len v ľavom podráme rámca 0 bloku, bit C zo stavu kanála); pri pauze je úlomok
        /// dávky ticho, ale B a C ostanú (blok stavu kanála pokračuje), parita sedí, dávka od Pa sa nájde na mieste
        /// údajov tvaru (bity 26–11).
        #[test]
        fn h274_priechod_tvar_pokusu() {
            use crate::pokus_priechodu::{TvarI2s, Variant};
            use orchidea_media::r5::DruhPriechodu;
            let mut stav = [0u8; 24];
            (stav[0], stav[3]) = (0x06, 0x02);
            let n = NastavenieHdmi {
                format: FormatVzoriekHdmi::S32Le,
                frekvencia: 48_000,
                kanalov: 2,
                pridelenie_cta: 0,
                stav_kanala: stav,
                priechod: Some(DruhPriechodu::Ac3),
            };
            let f = Falosne::nove(true);
            let mut z = PrudZvuku::nad(f.clone(), Format::S32Le, 2, 48_000, (48_000, 960), &n, true);
            z.pokus = Some(Variant { nlpcm: true, tvar: TvarI2s::BpcuvHore, v: false, b_oba: false });
            let mut data = Vec::new();
            for i in 0..4800i32 {
                let (l, r) =
                    if i == 3000 { (0xF872_0000u32 as i32, 0x4E1F_0000u32 as i32) } else { (i << 16, 0) };
                data.extend_from_slice(&l.to_le_bytes());
                data.extend_from_slice(&r.to_le_bytes());
            }
            assert_eq!(z.zapis(&data).unwrap(), 4800);
            {
                let fr: Vec<u32> = f.0.borrow().fronta.iter().map(|&x| x as u32).collect();
                // rámec 0: B, C = 0 (bit 0 stavu); rámec 1: C = 1; údaje na bitoch 26–11
                assert_eq!(
                    (fr[0] >> 31, (fr[0] >> 29) & 1, (fr[1] >> 31, (fr[1] >> 29) & 1)),
                    (1, 0, (0, 1))
                );
                assert_eq!(((fr[5] >> 11) & 0xFFFF, (fr[192] >> 31), (fr[193] >> 31)), (5, 1, 0));
            }
            f.uplynie(10);
            assert!(z.pauza(true));
            z.pauza(false);
            assert_eq!(z.zapis(&[]).unwrap(), 0);
            let fr: Vec<u32> = f.0.borrow().fronta.iter().map(|&x| x as u32).collect();
            assert_eq!(fr.len(), 4320, "nezahraté rámce po pokračovaní");
            assert!(fr.iter().all(|x| (x & 0x7FFF_FFFF).count_ones() % 2 == 0), "parita (bez B)");
            assert!(fr[..2520].iter().all(|x| (x >> 11) & 0xFFFF == 0), "úlomok dávky → ticho");
            // prvý nezahratý rámec je 480: rámec 576 = začiatok bloku (B), 577 = bit 1 „nie PCM“ – ostali v tichu
            assert_eq!((fr[96] >> 31, (fr[96] >> 29) & 1, fr[97] >> 31, (fr[97] >> 29) & 1), (1, 0, 0, 1));
            assert_eq!(
                ((fr[2520] >> 11) & 0xFFFF, (fr[2521] >> 11) & 0xFFFF),
                (0xF872, 3001),
                "celá dávka od Pa"
            );
            let d: Vec<u8> = [0u32, 0, 0xF872, 0x4E1F].iter().flat_map(|&w| (w << 8).to_le_bytes()).collect();
            assert_eq!(zaciatok_davky_tvaru(&d, Format::S32Le, 8, Some(TvarI2s::BpcuvDole)), Some(8));
            assert_eq!(zaciatok_davky_tvaru(&d, Format::S32Le, 8, None), None);
        }

        /// **H310b:** prevod do tvaru pokusu len pre rámce, ktoré sa zmestia (plné zariadenie = 0 bez prevodu);
        /// zastavenia bežiaceho priechodu (pauza, posun) sa počítajú, prázdne zariadenie nie; snímok registrov raz
        /// po 3 s zahraného zvuku.
        #[test]
        fn h310b_prevod_do_volneho_miesta_a_zastavenia() {
            use crate::pokus_priechodu::{TvarI2s, Variant};
            use orchidea_media::r5::DruhPriechodu;
            let n = NastavenieHdmi {
                format: FormatVzoriekHdmi::S32Le,
                frekvencia: 48_000,
                kanalov: 2,
                pridelenie_cta: 0,
                stav_kanala: [0; 24],
                priechod: Some(DruhPriechodu::Ac3),
            };
            let f = Falosne::nove(true);
            let mut z = PrudZvuku::nad(f.clone(), Format::S32Le, 2, 48_000, (48_000, 960), &n, true);
            z.pokus = Some(Variant { nlpcm: true, tvar: TvarI2s::BpcuvHore, v: false, b_oba: false });
            let data = |n: i32| -> Vec<u8> {
                (0..n).flat_map(|i| [(i << 16).to_le_bytes(), [0; 4]]).flatten().collect()
            };
            assert_eq!(z.zapis(&data(40_000)).unwrap(), 40_000);
            // voľných 8000 rámcov – prevedie sa len toľko (predtým celý zvyšok bloku)
            assert_eq!(z.zapis(&data(20_000)).unwrap(), 8_000);
            assert_eq!(z.prevod.len(), 8_000 * 8);
            // plné zariadenie: 0 a prevod sa nerobí
            assert_eq!(z.zapis(&data(12_000)).unwrap(), 0);
            assert_eq!(z.prevod.len(), 8_000 * 8, "plné zariadenie – bez prevodu");
            assert_eq!(f.0.borrow().fronta.len(), 48_000);
            assert!(!z.cas_na_snimok(), "ešte nič nezahralo");
            // 3 s zahrané (dopĺňanie po 1 s) → snímok registrov raz
            for _ in 0..3 {
                f.uplynie(1000);
                z.zapis(&data(48_000)).unwrap();
            }
            assert!(z.cas_na_snimok());
            assert!(!z.cas_na_snimok(), "len raz za film");
            // pauza a posun bežiaceho priechodu = 2 zastavenia; posun prázdneho zariadenia sa nepočíta
            f.uplynie(10);
            z.pauza(true);
            z.pauza(false);
            z.zapis(&[]).unwrap();
            z.zahod();
            z.zahod();
            assert_eq!((z.zastaveni, z.posunov), (2, 2));
            assert_eq!(
                riadok_zastavenia(1, "pauza", 144_480),
                "ZVUK_PRIECHOD_ZASTAVENIE n=1 dovod=pauza zapisanych=144480"
            );
        }

        /// **H324 – priechod cez I2S: po každom zastavení bežiaceho prúdu sa zariadenie zavrie a otvorí znova**
        /// (pauza, posun, strážca, podtečenie) – ďalší štart je ako prvý štart filmu (vysielač HDMI vynuluje FIFO
        /// zvuku pri `hw_params`); zariadenie, do ktorého sa od otvorenia nič nezapísalo, len PREPARE; nezahraté
        /// rámce po pauze ostávajú (blok stavu kanála pokračuje); zlyhané otvorenie → PREPARE a riadok denníka;
        /// PCM a zariadenie bez otvorenia znova ako doteraz; snímok registrov po otvorení znova ešte raz.
        #[test]
        fn h324_priechod_i2s_otvorenie_znova() {
            use crate::pokus_priechodu::{TvarI2s, Variant};
            use orchidea_media::r5::DruhPriechodu;
            let mut stav = [0u8; 24];
            (stav[0], stav[3]) = (0x06, 0x0E);
            let n = NastavenieHdmi {
                format: FormatVzoriekHdmi::S32Le,
                frekvencia: 48_000,
                kanalov: 2,
                pridelenie_cta: 0,
                stav_kanala: stav,
                priechod: Some(DruhPriechodu::Eac3),
            };
            let var = Variant { nlpcm: true, tvar: TvarI2s::BpcuvHore, v: false, b_oba: false };
            let data = |n: i32| -> Vec<u8> {
                (0..n).flat_map(|i| [(i << 16).to_le_bytes(), [0; 4]]).flatten().collect()
            };
            let f = Falosne::nove(true);
            f.0.borrow_mut().znova = Some(Ok(()));
            let mut z = PrudZvuku::nad(f.clone(), Format::S32Le, 2, 48_000, (48_000, 960), &n, true);
            z.pokus = Some(var);
            assert!(z.i2s_priechod());
            // posun pred prvým zápisom: takty I2S ešte nebežali – bez otvorenia znova
            z.zahod();
            assert_eq!((f.0.borrow().otvoreni_znova, f.0.borrow().pripraveni, z.obnov), (0, 1, 0));
            // pauza bežiaceho priechodu: DROP a otvorenie znova, nezahraté rámce po pokračovaní
            assert_eq!(z.zapis(&data(4800)).unwrap(), 4800);
            f.uplynie(10);
            z.pauza(true);
            assert_eq!((f.0.borrow().otvoreni_znova, z.obnov, z.zastaveni), (1, 1, 1));
            assert_eq!(f.0.borrow().pripraveni, 1, "otvorenie znova pripraví zariadenie samo");
            // druhá pauza a posun počas pauzy: zariadenie je čerstvo otvorené – nič sa nezatvára
            z.zahod();
            assert_eq!((f.0.borrow().otvoreni_znova, z.obnov), (1, 1));
            assert_eq!(z.zastaveni, 1, "čerstvo otvorené zariadenie nebežalo – zastavenie sa nepočíta");
            z.pauza(false);
            assert_eq!(z.zapis(&data(48_000)).unwrap(), 48_000);
            {
                let fr: Vec<u32> = f.0.borrow().fronta.iter().map(|&x| x as u32).collect();
                // po posune blok stavu kanála od začiatku: B v ľavom slove rámca 0, bit „nie PCM“ v rámci 1
                assert_eq!((fr[0] >> 31, fr[1] >> 31, (fr[1] >> 29) & 1, fr[192] >> 31), (1, 0, 1, 1));
            }
            // snímok registrov: po otvorení znova 3 s od prvého merania za behu
            assert!(!z.cas_na_snimok());
            for _ in 0..3 {
                f.uplynie(1000);
                z.zapis(&data(48_000)).unwrap();
            }
            assert!(z.cas_na_snimok() && !z.cas_na_snimok());
            // posun bežiaceho priechodu → otvorenie znova a snímok ešte raz
            z.zahod();
            assert_eq!((f.0.borrow().otvoreni_znova, z.obnov, z.posunov), (2, 2, 3));
            z.zapis(&data(48_000)).unwrap();
            assert!(!z.cas_na_snimok());
            for _ in 0..3 {
                f.uplynie(1000);
                z.zapis(&data(48_000)).unwrap();
            }
            assert!(z.cas_na_snimok());
            // strážca zaseknutého zariadenia (DMA stojí 2 s) → otvorenie znova, rámce sa zapíšu znova
            f.0.borrow_mut().dma = false;
            assert!(z.meranie().is_some());
            f.uplynie(2100);
            assert!(z.meranie().is_none());
            assert_eq!((z.zaseknuti, f.0.borrow().otvoreni_znova, z.obnov), (1, 3, 3));
            // otvorenie znova zlyhá → PREPARE ako pred H324, počíta sa chyba
            f.0.borrow_mut().dma = true;
            z.zapis(&[]).unwrap();
            f.uplynie(10);
            f.0.borrow_mut().znova = Some(Err(16));
            let pripraveni = f.0.borrow().pripraveni;
            z.zahod();
            assert_eq!((z.obnov, z.chyb_obnovy, f.0.borrow().pripraveni), (3, 1, pripraveni + 1));
            assert_eq!(
                riadok_obnovy(1, "pauza", "ok", 12),
                "ZVUK_PRIECHOD_OBNOVA n=1 dovod=pauza vysledok=ok ms=12"
            );
            // PCM (bez tvaru B/P/C/U/V) a zariadenie, ktoré otvorenie znova nevie: len PREPARE
            let pcm = NastavenieHdmi { priechod: None, ..n };
            let f2 = Falosne::nove(false);
            f2.0.borrow_mut().znova = Some(Ok(()));
            let mut z2 = PrudZvuku::nad(f2.clone(), Format::S32Le, 2, 48_000, (48_000, 960), &pcm, false);
            z2.zapis(&data(4800)).unwrap();
            f2.uplynie(10);
            z2.zahod();
            assert_eq!((f2.0.borrow().otvoreni_znova, z2.obnov), (0, 0));
            let f3 = Falosne::nove(true);
            let mut z3 = PrudZvuku::nad(f3.clone(), Format::S32Le, 2, 48_000, (48_000, 960), &n, true);
            z3.pokus = Some(var);
            z3.zapis(&data(4800)).unwrap();
            f3.uplynie(10);
            z3.zahod();
            assert_eq!((z3.obnov, z3.chyb_obnovy, f3.0.borrow().pripraveni), (0, 0, 1));
        }

        /// **H244 – pauza pri priechode na RPi (podrámce IEC 60958):** úlomok dávky pred prvou celou dávkou je ticho,
        /// ale podrámce si nechajú preambulu a bit stavu kanála „nie PCM“ (nulový podrámec by televízoru dal stav PCM);
        /// parita sedí, celá dávka od Pa ostane.
        #[test]
        fn h244_priechod_pauza_podramce_iec958() {
            use orchidea_media::r5::DruhPriechodu;
            let mut stav = [0u8; 24];
            (stav[0], stav[3]) = (0x06, 0x0E);
            let n = NastavenieHdmi {
                format: FormatVzoriekHdmi::Iec958PodramecLe,
                frekvencia: 192_000,
                kanalov: 2,
                pridelenie_cta: 0,
                stav_kanala: stav,
                priechod: Some(DruhPriechodu::Eac3),
            };
            let f = Falosne::nove(true);
            let mut z = PrudZvuku::nad(f.clone(), Format::Iec958, 2, 192_000, (48_000, 960), &n, true);
            let mut data = Vec::new();
            for i in 0..4800i32 {
                let (l, r) =
                    if i == 3000 { (0xF872_0000u32 as i32, 0x4E1F_0000u32 as i32) } else { (i << 16, 0) };
                data.extend_from_slice(&l.to_le_bytes());
                data.extend_from_slice(&r.to_le_bytes());
            }
            assert_eq!(z.zapis(&data).unwrap(), 4800);
            f.uplynie(10);
            assert!(z.pauza(true));
            z.pauza(false);
            assert_eq!(z.zapis(&[]).unwrap(), 0);
            let fr: Vec<u32> = f.0.borrow().fronta.iter().map(|&x| x as u32).collect();
            assert_eq!(fr.len(), 4320, "nezahraté rámce po pokračovaní");
            assert!(fr.iter().all(|x| (x >> 4).count_ones() % 2 == 0), "parita");
            assert!(fr[..2520].iter().all(|x| x & 0x0FFF_FFF0 == 0), "úlomok dávky → ticho");
            assert!(fr[..2520].iter().all(|x| x & 0xF != 0), "preambula ostala");
            // prvý nezahratý rámec je 480: rámec 576 = začiatok bloku (B, bit 0), 577 = bit 1 „nie PCM“ – ostal v tichu
            assert_eq!(
                ((fr[96] >> 30) & 1, fr[96] & 0xF, (fr[97] >> 30) & 1),
                (0, 0x8, 1),
                "stav kanála v tichu"
            );
            assert_eq!(
                ((fr[2520] >> 12) & 0xFFFF, (fr[2521] >> 12) & 0xFFFF),
                (0xF872, 3001),
                "celá dávka od Pa"
            );
            let d: Vec<u8> =
                [0u32, 0, 0xF872, 0x4E1F].iter().flat_map(|&w| (w << 12).to_le_bytes()).collect();
            assert_eq!(zaciatok_davky(&d, Format::Iec958, 8), Some(8));
            assert_eq!(zaciatok_davky(&d[..12], Format::Iec958, 8), None, "neúplný rámec");
        }

        /// **H229 – priechod E-AC-3 na RPi (vc4-hdmi prijíma len `IEC958_SUBFRAME_LE`):** dávka IEC 61937 z prevodníka
        /// médií ide do podrámcov IEC 60958, ktoré skladá KLÍČ – preambula B na začiatku bloku 192 rámcov, slová
        /// dávky (Pa 0xF872, Pb 0x4E1F, Pc 0x0015 = E-AC-3) v bitoch 12–27 a **stav kanála z prevodníka** po bite
        /// v bite 30: bit 1 „nie PCM“, frekvencia 192 kHz (bajt 3 = 0x0E). Softvérová hlasitosť priechod nemení.
        #[test]
        fn h229_priechod_eac3_podramce_iec958() {
            use orchidea_media::hdmi::{PrevodnikZvuku, VolbyZvuku};
            use orchidea_media::r5::SchopnostiHdmi;
            use orchidea_media::stopa::{Kodek, ParametreZvuku, Stopa};
            use orchidea_media::zvuk::RozlozenieKanalov;
            let zakladna = orchidea_media::cas::zakladna_z_frekvencie(48_000).unwrap();
            let mut s = Stopa::nova(1, Kodek::Eac3, zakladna);
            s.zvuk = Some(ParametreZvuku {
                frekvencia: 48_000,
                kanalov: 6,
                rozlozenie: RozlozenieKanalov::S5_1,
                bitov: None,
            });
            let tv = SchopnostiHdmi {
                formaty: vec![FormatVzoriekHdmi::Iec958PodramecLe],
                max_kanalov: 2,
                frekvencie: vec![48_000],
                max_bitov: 24,
                priechod_eac3: true,
                ..SchopnostiHdmi::default()
            };
            let mut p = PrevodnikZvuku::novy(&s, &tv, VolbyZvuku::default()).unwrap();
            let n = p.nastavenie().clone();
            assert_eq!(
                (n.format, n.frekvencia, n.kanalov),
                (FormatVzoriekHdmi::Iec958PodramecLe, 192_000, 2)
            );
            // rámec E-AC-3 so 6 blokmi (numblkscod 3), 5.1, 400 bajtov
            let mut r = vec![0x0B, 0x77, 0, 199, 0x30 | (7 << 1) | 1, 16 << 3, 0, 0];
            r.resize(400, 0x5A);
            let z = p
                .priechod(&orchidea_media::Paket {
                    data: r,
                    pts: Some(0),
                    ..orchidea_media::Paket::default()
                })
                .unwrap();
            assert_eq!(z.ramcov, 6144);
            let f = Falosne::nove(true);
            f.0.borrow_mut().buffer = 8192;
            let mut pz = PrudZvuku::nad(f.clone(), Format::Iec958, 2, 192_000, (8192, 1536), &n, true);
            assert_eq!(pz.zapis(&z.data).unwrap(), 6144);
            let lave: Vec<u32> = f.0.borrow().fronta.iter().map(|&x| x as u32).collect();
            assert_eq!(lave.len(), 6144);
            // ľavé podrámce (falošné zariadenie si pamätá ľavý kanál): Pa, Pc, prvé slovo rámca 0x0B77 (Pb a Pd vpravo)
            let lave_slova: Vec<u32> = lave.iter().map(|x| (x >> 12) & 0xFFFF).collect();
            assert_eq!(&lave_slova[..3], &[0xF872, 0x0015, 0x0B77]);
            assert_eq!(lave[0] & 0xF, 0x8, "preambula B – začiatok bloku");
            assert_eq!(lave[1] & 0xF, 0x2, "preambula M");
            // stav kanála po bite z rámcov 0–191 (bit 30) = bajty z prevodníka
            let mut stav = [0u8; 24];
            for (i, x) in lave[..192].iter().enumerate() {
                stav[i / 8] |= (((x >> 30) & 1) as u8) << (i % 8);
            }
            assert_eq!(stav, n.stav_kanala);
            assert_eq!(stav[0] & 0b10, 0b10, "nie PCM");
            assert_eq!(stav[3], 0x0E, "192 kHz");
            assert!(lave.iter().all(|x| (x >> 4).count_ones() % 2 == 0), "parita");
        }
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn podramec_iec60958() {
        let st = stav_kanala();
        // začiatok bloku: preambula B, prvý bit stavu kanála (spotrebiteľský = 0)
        let s = podramec(0, 0, false, &st);
        assert_eq!(s & 0xF, 0x8);
        assert_eq!((s >> 30) & 1, 0);
        // pravý kanál: preambula W
        assert_eq!(podramec(0, 0, true, &st) & 0xF, 0x4);
        assert_eq!(podramec(0, 1, false, &st) & 0xF, 0x2);
        // bit 2 stavu kanála (kopírovanie povolené) = 1 v rámci 2
        assert_eq!((podramec(0, 2, false, &st) >> 30) & 1, 1);
        // parita: bity 4–31 párne
        for v in [0, 1, -1, 0x7FFFFF, -0x800000, 12345] {
            for r in 0..200 {
                let s = podramec(v, r, r % 2 == 1, &st);
                assert_eq!((s >> 4).count_ones() % 2, 0, "{v} {r}");
                assert_eq!(((s >> 4) & 0xFF_FFFF) as i32, v & 0xFF_FFFF);
            }
        }
        // 48 kHz a 24 bitov v stave kanála
        assert_eq!(st[3] & 0x0F, 0b0010);
        assert_eq!(st[4] & 0x0F, 0b1011);
    }

    #[test]
    fn takt_zo_smernice() {
        // 48 kHz s periódami po 1024 rámcoch (prehraté skáču po perióde) a rozbehom na začiatku
        let mut body = vec![(0.001, 0.0), (0.002, 0.0)];
        for i in 1..70 {
            let t = i as f64 * 1024.0 / 48_000.0 + 0.0003;
            body.push((t, (i as f64 * 1024.0).floor()));
        }
        let (takt, n) = namerany_takt(&body).unwrap();
        assert!((takt - 48_000.0).abs() < 5.0, "{takt}");
        assert!(n > 40);
        assert_eq!(namerany_takt(&body[..6]), None);
    }

    #[test]
    fn ton_bez_cvaknutia() {
        let t = ton(TAKT as usize);
        assert_eq!(t[0], 0);
        assert!(t[t.len() - 1].abs() < 2000);
        let max = t.iter().map(|v| v.abs()).max().unwrap();
        // −20 dBFS z 24 bitov
        assert!((838_000..=838_861).contains(&max), "{max}");
        // 16-bit: horných 16 bitov
        let b = bajty(Format::S16Le, &t[..10]);
        assert_eq!(b.len(), 10 * 2 * 2);
    }
}

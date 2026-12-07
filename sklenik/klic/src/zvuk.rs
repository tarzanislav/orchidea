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

    /// Prúd zvuku filmu do HDMI: zápis bez blokovania (udalostná slučka prehrávača), buffer ~0,5 s s dopĺňaním pri
    /// polovici (≈ 4 budenia za sekundu – chladné, R306), meranie oneskorenia pre hodiny prehrávania (R5c).
    pub struct PrudZvuku {
        subor: std::fs::File,
        format: Format,
        kanalov: usize,
        takt: u32,
        stav_kanala: [u8; 24],
        /// Rámce zapísané do zariadenia (pre R5c a pre preambulu bloku IEC 60958).
        pub zapisanych: u64,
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
            // buffer 0,4–1 s, perióda 20–250 ms; inak nech rozhodne ovládač
            let mut p = hw_params_s(format, kanalov, takt, Some(((20_000, 250_000), (400_000, 1_000_000))));
            if sys::ioctl_raz(fd, HW_PARAMS, &mut p).is_err() {
                p = hw_params_s(format, kanalov, takt, None);
                sys::ioctl_raz(fd, HW_PARAMS, &mut p).map_err(|e| {
                    format!("{} {takt} Hz {kanalov} k.: ovládač neprijal ({e})", format.popis())
                })?;
            }
            let iv = |i: usize| p.intervaly[i - P_PRVY_INTERVAL].min;
            let (buffer, perioda) = (iv(P_BUFFER), iv(P_PERIODA).max(1));
            let mut sw = SwParams {
                tstamp_mode: 0,
                period_step: 1,
                sleep_min: 0,
                // dopĺňanie pri polovici buffra; štart po prvej perióde (R5d: zvuk sa spúšťa prvým blokom)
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
            };
            let _ = sys::ioctl_raz(fd, SW_PARAMS, &mut sw);
            let mut nic = 0u32;
            sys::ioctl_raz(fd, PREPARE, &mut nic).map_err(|e| format!("príprava zvuku zlyhala ({e})"))?;
            Ok(PrudZvuku {
                subor,
                format,
                kanalov: kanalov as usize,
                takt,
                stav_kanala: n.stav_kanala,
                zapisanych: 0,
                podteceni: 0,
                buffer,
                perioda,
                prevod: Vec::new(),
                hlasitost: crate::hlasitost::ZiskPrehravaca::default(),
                zoslabene: Vec::new(),
                priechod: n.priechod.is_some(),
                priechod_hlaseny: false,
            })
        }

        /// H73: zisk softvérovej hlasitosti pre tento zápis (Q16); `None` = bez zmeny. Pri priechode nič – raz
        /// hlásenie, keď je softvérová hlasitosť nastavená.
        fn zisk_hlasitosti(&mut self) -> Option<u32> {
            let zisk = self.hlasitost.zisk(std::time::Instant::now());
            if !self.priechod {
                return zisk;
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
            self.subor.as_raw_fd()
        }

        pub fn takt(&self) -> u32 {
            self.takt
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

        /// Zapíše čo najviac celých rámcov z `data`; vráti počet zapísaných rámcov (0 = zariadenie je plné).
        /// Podtečenie (EPIPE) sa započíta, zariadenie sa pripraví znova a zápis sa zopakuje.
        pub fn zapis(&mut self, data: &[u8]) -> std::io::Result<usize> {
            let na_ramec = self.bajtov_na_ramec();
            let ramcov = data.len() / na_ramec;
            if ramcov == 0 {
                return Ok(0);
            }
            // H73: softvérová hlasitosť – vzorky sa zoslabia pred zápisom (0 dB: bez zmeny a bez kópie)
            let zisk = self.zisk_hlasitosti();
            // IEC 60958: vzorky (24 bitov hore v 32-bitovom slove) → podrámce so stavom kanála; preambula bloku
            // podľa poradia rámca v zariadení – prevádza sa až pri zápise, od prvého nezapísaného rámca
            let buf: &[u8] = if self.format == Format::Iec958 {
                self.prevod.clear();
                for (i, ramec) in data[..ramcov * na_ramec].chunks_exact(na_ramec).enumerate() {
                    let r = (self.zapisanych as usize + i) % 192;
                    for (k, v) in ramec.chunks_exact(4).enumerate() {
                        let s = i32::from_le_bytes([v[0], v[1], v[2], v[3]]);
                        let s = zisk.map_or(s, |g| crate::hlasitost::zoslab_vzorku(s, g)) >> 8;
                        self.prevod
                            .extend_from_slice(&podramec(s, r, k % 2 == 1, &self.stav_kanala).to_le_bytes());
                    }
                }
                &self.prevod
            } else if let Some(g) = zisk {
                let s16 = self.format == Format::S16Le;
                crate::hlasitost::zoslab_pcm(&data[..ramcov * na_ramec], s16, g, &mut self.zoslabene);
                &self.zoslabene
            } else {
                &data[..ramcov * na_ramec]
            };
            let fd = self.subor.as_raw_fd();
            for _ in 0..2 {
                let mut x = Xferi {
                    vysledok: 0,
                    buf: buf.as_ptr() as *mut std::ffi::c_void,
                    ramcov: ramcov as std::ffi::c_ulong,
                };
                match sys::ioctl_raz(fd, WRITEI, &mut x) {
                    Ok(()) => {
                        let n = x.vysledok.max(0) as usize;
                        self.zapisanych += n as u64;
                        return Ok(n);
                    }
                    Err(e) if je_skus_znova(&e) => return Ok(0),
                    Err(e) if e.raw_os_error() == Some(32) => {
                        self.podteceni += 1;
                        let mut nic = 0u32;
                        sys::ioctl_raz(fd, PREPARE, &mut nic)?;
                    }
                    Err(e) => return Err(e),
                }
            }
            Ok(0)
        }

        /// Pauza zariadenia (A8); `false` = ovládač pauzu nevie (vtedy prehrávač po pauze posunie na to isté miesto).
        pub fn pauza(&mut self, zapni: bool) -> bool {
            let mut v: i32 = zapni as i32;
            sys::ioctl_raz(self.subor.as_raw_fd(), PAUSE, &mut v).is_ok()
        }

        /// Posun (A8): zahodí nezahraté rámce a pripraví zariadenie znova; ďalšie merania rátajú rámce od nuly (R5d).
        pub fn zahod(&mut self) {
            let fd = self.subor.as_raw_fd();
            let mut nic = 0u32;
            let _ = sys::ioctl_raz(fd, DROP, &mut nic);
            let _ = sys::ioctl_raz(fd, PREPARE, &mut nic);
            self.zapisanych = 0;
        }

        /// Rámce v zariadení, ktoré ešte nezazneli.
        pub fn oneskorenie(&self) -> Option<i64> {
            let mut d: std::ffi::c_long = 0;
            sys::ioctl_raz(self.subor.as_raw_fd(), DELAY, &mut d).ok().map(|_| d as i64)
        }

        /// Meranie pre hodiny prehrávania (R5c).
        pub fn meranie(&self) -> Option<MeranieZvuku> {
            let d = self.oneskorenie()?;
            Some(MeranieZvuku {
                odovzdanych_ramcov: self.zapisanych,
                oneskorenie_ramcov: d.max(0) as u64,
                monotonny_ns: sys::monotonny_ns(),
            })
        }
    }

    impl Drop for PrudZvuku {
        fn drop(&mut self) {
            let mut nic = 0u32;
            let _ = sys::ioctl_raz(self.subor.as_raw_fd(), DROP, &mut nic);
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

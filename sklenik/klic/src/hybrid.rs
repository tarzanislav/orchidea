//! # Spúšťač hybridného obrazu (vlákno F, úloha F3 – `claude/hybrid-s2.md` 3.6)
//!
//! Hybridný obraz = ORCHIDEA OS s pribaleným oddielom knižníc (Debian 13 arm64) pre cudzie aplikácie: rovnaké jadro,
//! správca systému (KLÍČ) ostáva procesom 1 a aplikáciu spúšťa sám. Tento modul je celý spúšťač:
//!
//! ```text
//! správca systému (KLÍČ, PID 1) ──rúry──▶ klic --hybrid-pomocnik (root; vlastný priestor pripojení, UTS, IPC)
//!    │ hlavná slučka beží ďalej          ├─ obraz squashfs (vlastný klient loop) + vrstvy + zmeny v tmpfs = overlay
//!    │ (strážca teploty, strážny        ├─ vlastné /dev, /sys len na čítanie, /run, /tmp, domov z dátového obrazu
//!    │  časovač, merania)                ├─ sprostredkovateľ DNS 127.0.0.1:53 (hlásenia pádov sa nepreložia)
//!    │                                   ├─ cgroup v2 `orchidea-hybrid` (limit pamäti)
//!    │                                   └─▶ klic --hybrid-relacia (proces 1 nového priestoru PID; koreň presunutý
//!    │                                        na „/“, uid 1000) → dbus-daemon → gnome-keyring → Weston kiosk → aplikácia
//!    └── správy: krok, pozor, beží, dns, pamäť, aplikácia, koniec
//! ```
//!
//! Rozhodnutia vlákna F (R400–R408, `claude/hybrid-s2.md` časť 6):
//! - **R400** spúšťač sú pomocné procesy samotného KLÍČA (`/proc/self/exe`) – KLÍČ nič nečaká, hlavná slučka beží
//!   ďalej; riadenie a stav idú dvoma rúrami (zatvorená rúra riadenia = koniec hybridu).
//! - **R401** vrstvy: obraz squashfs (súbor → zariadenie loop len na čítanie, AUTOCLEAR, priame čítanie bez
//!   dvojitej vyrovnávacej pamäte; oddiel → priamo; priečinok → bind), nad ním ďalšie vrstvy len na čítanie
//!   (súkromné doplnky – každý balík vo vlastnom priečinku `doplnky/` dátového obrazu, R419; skúšobná vrstva
//!   v CI), zmeny v tmpfs;
//!   všetko `nosuid`, `nodev`.
//! - **R402** izolácia: menné priestory pripojení, mien (meno `orchidea`), IPC a procesov; sieť zdieľaná; koreň
//!   presunutý na „/“ (R418);
//!   uid/gid 1000 a skupiny video, render, input, audio z obrazu; `no_new_privs`; **vlastné /dev** (tmpfs) len
//!   s grafikou, vstupmi, zvukom, dekodérmi videa a `dma_heap` – **žiadne karty, USB kľúče ani vnútorná pamäť X96**;
//!   vlastný /proc (len procesy hybridu), /sys len na čítanie.
//! - **R403** cgroup v2 `orchidea-hybrid`: `memory.high` 80 %, `memory.max` 90 % pamäte, `memory.oom.group`
//!   (pri nedostatku pamäti skončí celý hybrid naraz, KLÍČ nie) – hodnoty sú hypotéza, zmeria F7.
//! - **R404** nič von: sprostredkovateľ DNS beží v pomocníkovi; **bez neho sa hybrid nespustí**; `/etc/resolv.conf`
//!   → `127.0.0.1`; v zázname len zablokované domény hlásení pádov a počty (mená ostatných domén nie).
//! - **R405** súkromie: nové náhodné `/etc/machine-id` pri každom štarte; výstup aplikácie do tmpfs (nie do záznamu
//!   KLÍČA), heslo zväzku kľúčov v dátovom obraze mimo domova (root, 0600).
//! - **R406** reťaz: D-Bus (relácia) → gnome-keyring (len tajomstvá, odomknutý heslom zariadenia) → Weston
//!   v režime kiosku (DRM, `require-input=false`, výstup 1920×1080; v CI bez obrazovky) → aplikácia s aktuálnym
//!   priečinkom `/tmp/aplikacia` na tmpfs (lokálne hlásenia pádov sa zahodia).
//! - **R407** koniec: aplikácia skončí alebo KLÍČ požiada → SIGTERM aplikácii, po 5 s SIGKILL všetkým; pomocník po
//!   10 s zabije reláciu (jadro zruší celý priestor PID); odpojenie v opačnom poradí, cgroup sa zmaže.
//! - **R408** prvé zapojenie len cez `klic --hybrid …` (CI, ručná skúška) – hlavná slučka KLÍČA (pozastavenie
//!   meraní a kreslenia, KMS, zvuk, ponuka na domovskej obrazovke TV (Domov)) v ďalšom kroku s vláknom A.
//! - **R418** relácia má vlastný priestor pripojení a koreň hybridu presunie na „/“ (`mount --move` ako switch_root)
//!   namiesto chrootu – v chroote jadro nedovolí nový menný priestor používateľa a sandbox Chromia (Electron –
//!   IPTVnator) by nefungoval.
//! - **R419** súkromné doplnky (R416) po balíkoch: každý balík vo vlastnom priečinku `doplnky/<kľúč>` dátového
//!   obrazu (kľúč z mena, veľkosti a času – meno sa nikam nepíše), nový balík sa rozbalí sám, odobratý zmizne;
//!   pred rozbalením sa overí miesto (`Installed-Size`).
//! - **R420** `HYBRID/` (obraz, dátový obraz, doplnky) sa hľadá najprv na 2.–4. oddiele FAT32 spúšťacieho disku
//!   (prvý oddiel má 256 MiB, na nových kartách od A19 1 GiB), potom na prvom; `HYBRID.TXT` ostáva na prvom
//!   oddiele.
//! - **R421** `program=doplnok` v `HYBRID.TXT`: program aplikácie z riadka `Exec` súboru `.desktop` súkromného
//!   doplnku (pri viacerých doplnkoch `doplnok=<časť mena balíka>`) – vlastník cestu programu nemusí poznať.
//! - **R422** riadky hybridu aj do `HYBRID/zaznam.txt` na nosiči (čas od štartu a UTC) – skúška pri TV býva bez
//!   siete; bez mien a ciest (R405).
//! - **R423** v hybride len virtuálne vstupy: KLÍČ vytvorí klávesnicu a myš uinput (aj pre CEC), fyzické
//!   klávesnice, myši a IR chytí výhradne (EVIOCGRAB) a ich udalosti do nej prepošle (inotify na `/dev/input` –
//!   aj zariadenia zapojené za behu); /dev a databáza udev hybridu majú len virtuálne zariadenie.
//! - **R428** knižnice R426/R427 nesie aj balík aktualizácie KLÍČA (`/usr/lib/orchidea/lyra/libmpv.so.2`,
//!   `sledovanie.so.2` – zostavené z toho istého commitu ako KLÍČ): stačí riadok `prehravac=` v `HYBRID.TXT`,
//!   vlastník nič nekopíruje. Prednosť má kópia v systéme krabičky (vždy čerstvá), súbor na nosiči len keď v
//!   systéme chýba (starší KLÍČ z karty).
//! - **R427** `prehravac=sledovanie`: sledovacia libmpv (E1, D) ako R426, skutočná libmpv Debianu vo vrstve na
//!   `lyra-debian/libmpv.so.2`, záznam mien volaní po konci na nosič (`HYBRID/sledovanie-libmpv.txt`).
//! - **R426** knižnica prehrávača: `prehravac=lyra` → vrstva navrchu s `HYBRID/lyra/libmpv.so.2` (náš kód, F8) pod
//!   všetkými menami libmpv a `LIBMPV_LIBRARY_PATH` na ten istý súbor (v procese jediná libmpv); predvolene Debian.
//! - **R425** núdzové ukončenie nezávislé od aplikácie: Späť súvisle 3 s (pri písaní 6 s), Ctrl+Alt+Backspace na
//!   USB klávesnici; dôvod konca do riadka „hybrid skončil“, každý pokus Domov a súčet kódov CEC do záznamu.
//!   Dozor (F7 i): „aplikácia nereaguje“ (po stlačení 60 s bez práce procesora – len riadok), dekodér videa v práci.
//! - **R424** písanie číslicami ovládača TV ako SMS: Modré (F1) prepne režim, rovnaká číslica do 1 s mení znak
//!   (zmaže predošlý), Späť maže; len ASCII (rozloženie US) – prihlásenie v aplikácii bez USB klávesnice.
//! - **H37** (vlákno A, 6. 12.) dlaždica aplikácie na Domove: [`Riadenie::spusti_z_domova`] – tá istá príprava
//!   ako pri `HYBRID.TXT` (bez neho predvolené hodnoty a jazyk Domova), po konci hybridu späť na Domov; pomocník po
//!   rozbalení doplnkov uloží meno a ikonu aplikácie do `HYBRID/aplikacia/` (`aplikacia_hybridu.rs`).

use crate::sys;
use std::ffi::{c_int, c_ulong};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr};
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::fs::{
    DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt, chown, symlink,
};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// Pracovný priečinok pomocníka – pripojenia sú len v jeho priestore, v priestore KLÍČA ostane prázdny priečinok.
const ZAKLAD: &str = "/run/sklenik/hybrid";
const UID: u32 = 1000;
const POUZIVATEL: &str = "aplikacia";
const DOMOV: &str = "/home/aplikacia";
const BEH: &str = "/run/user/1000";
const WAYLAND: &str = "wayland-1";
const MENO: &str = "orchidea";
const CGROUP: &str = "orchidea-hybrid";
const ADRESA_DNS: &str = "127.0.0.1:53";
/// Aktuálny priečinok aplikácie (tmpfs) – databáza hlásení pádov sa po skončení zahodí (3.6, 3.9).
const PRIECINOK_APLIKACIE: &str = "/tmp/aplikacia";
/// R407: aplikácia dostane SIGTERM, po tomto čase všetko SIGKILL.
const CAS_NA_UKONCENIE: Duration = Duration::from_secs(5);
/// R407: pomocník po žiadosti o koniec počká na reláciu najviac toľko, potom ju zabije.
const CAS_NA_RELACIU: Duration = Duration::from_secs(10);
const MS_REMOUNT: c_ulong = 32;
const NAJVIAC_NASTAVENIA: usize = 64 * 1024;

// ---------------------------------------------------------------------------------------------------------------
// Nastavenie a správy
// ---------------------------------------------------------------------------------------------------------------

/// Obrazovka hybridu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Obrazovka {
    /// Weston na KMS (krabička) – výstup HDMI v tomto režime.
    Drm { sirka: u32, vyska: u32 },
    /// Weston bez obrazovky (CI) – kreslí do pamäte.
    BezObrazovky { sirka: u32, vyska: u32 },
}

impl Obrazovka {
    fn do_textu(self) -> String {
        match self {
            Obrazovka::Drm { sirka, vyska } => format!("drm {sirka}x{vyska}"),
            Obrazovka::BezObrazovky { sirka, vyska } => format!("bez {sirka}x{vyska}"),
        }
    }

    fn z_textu(t: &str) -> Option<Obrazovka> {
        let (druh, rozmer) = t.split_once(' ')?;
        let (sirka, vyska) = rozmer_z_textu(rozmer)?;
        match druh {
            "drm" => Some(Obrazovka::Drm { sirka, vyska }),
            "bez" => Some(Obrazovka::BezObrazovky { sirka, vyska }),
            _ => None,
        }
    }
}

/// „1920x1080“ → (1920, 1080); rozmer 64–8192.
pub fn rozmer_z_textu(t: &str) -> Option<(u32, u32)> {
    let (s, v) = t.split_once('x')?;
    let (s, v) = (s.parse::<u32>().ok()?, v.parse::<u32>().ok()?);
    ((64..=8192).contains(&s) && (64..=8192).contains(&v)).then_some((s, v))
}

/// Čo a ako spustiť (od volajúceho – hlavná slučka KLÍČA alebo `klic --hybrid`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nastavenie {
    /// obraz squashfs (súbor, oddiel alebo priečinok)
    pub obraz: PathBuf,
    /// ďalšie vrstvy len na čítanie nad obrazom (prvá je najvyššie)
    pub vrstvy: Vec<PathBuf>,
    /// dátový obraz ext4 (domov, nastavenia, súkromné doplnky – F5); `None` = domov len v pamäti
    pub data: Option<PathBuf>,
    /// R415: keď dátový obraz ešte nie je, vytvorí sa s touto veľkosťou (MiB)
    pub data_mb: Option<u32>,
    /// R416/R419: priečinok súkromných doplnkov (balíky .deb) – každý sa rozbalí do `doplnky/<kľúč>` dátového obrazu
    pub doplnky: Option<PathBuf>,
    /// R421: `program=doplnok` – ktorý doplnok (časť mena balíka .deb, bez ohľadu na veľké písmená), keď ich je viac
    pub doplnok: Option<String>,
    /// R423: vstupy hybridu len tieto `eventN` (virtuálne zariadenie s preposielaním); prázdne = všetky
    pub vstupy: Vec<String>,
    /// F7 (b): ďalšie argumenty Westonu (napr. `--drm-device=card0`, `--renderer=pixman`) – skúška v CI
    pub weston: Vec<String>,
    /// F7 (3), `hwdec=nie` v HYBRID.TXT: bez dekodérov videa (/dev/video*, /dev/media*) v hybride – prehrávač
    /// aplikácie dekóduje softvérom (porovnanie softvér a hardvér bez zmeny aplikácie)
    pub bez_hw_dekodera: bool,
    /// R426: knižnica prehrávača LÝRA (`libmpv.so.2`, náš kód – F8) namiesto libmpv z Debianu; HYBRID.TXT
    /// `prehravac=lyra` → `HYBRID/lyra/libmpv.so.2` na nosiči; `None` = Debian
    pub lyra: Option<PathBuf>,
    /// R427: `prehravac=sledovanie` – knižnica `lyra` je sledovacia libmpv (E1, vlákno D): skutočná libmpv Debianu
    /// ostane vo vrstve na `lyra-debian/libmpv.so.2`, záznam mien volaní po konci na nosič
    pub sledovanie: bool,
    /// R427/R428: kam po konci uložiť záznam sledovania – na nosič (`HYBRID/sledovanie-libmpv.txt`), nezávisle od toho,
    /// či je knižnica zo systému krabičky (R428) alebo z nosiča
    pub zaznam_sledovania: Option<PathBuf>,
    /// program aplikácie (cesta v hybride) a jeho argumenty
    pub program: Vec<String>,
    /// ďalšie premenné prostredia aplikácie
    pub prostredie: Vec<(String, String)>,
    pub obrazovka: Obrazovka,
    /// jazyk a znaková sada aplikácie (`LANG`)
    pub jazyk: String,
    /// číslo zvukovej karty HDMI (ALSA) – predvolené zariadenie aplikácie
    pub karta_zvuku: Option<u32>,
    /// výstup pomocníka, Westonu a aplikácie na chybový výstup (CI); inak sa zahodí (súkromie, R405)
    pub zaznam: bool,
}

impl Nastavenie {
    /// Predvolené: krabička (DRM 1920×1080), čeština (predvolený jazyk obrazovky TV), bez dátového obrazu.
    pub fn novy(obraz: impl Into<PathBuf>, program: Vec<String>) -> Nastavenie {
        Nastavenie {
            obraz: obraz.into(),
            vrstvy: Vec::new(),
            data: None,
            data_mb: None,
            doplnky: None,
            doplnok: None,
            vstupy: Vec::new(),
            weston: Vec::new(),
            bez_hw_dekodera: false,
            lyra: None,
            sledovanie: false,
            zaznam_sledovania: None,
            program,
            prostredie: Vec::new(),
            obrazovka: Obrazovka::Drm { sirka: 1920, vyska: 1080 },
            jazyk: "cs_CZ.UTF-8".into(),
            karta_zvuku: None,
            zaznam: false,
        }
    }

    fn do_textu(&self) -> io::Result<String> {
        let mut r: Vec<(&str, String)> = vec![("obraz", cesta_text(&self.obraz)?)];
        for v in &self.vrstvy {
            r.push(("vrstva", cesta_text(v)?));
        }
        if let Some(d) = &self.data {
            r.push(("data", cesta_text(d)?));
        }
        if let Some(mb) = self.data_mb {
            r.push(("data_mb", mb.to_string()));
        }
        if let Some(d) = &self.doplnky {
            r.push(("doplnky", cesta_text(d)?));
        }
        if let Some(d) = &self.doplnok {
            r.push(("doplnok", d.clone()));
        }
        for v in &self.vstupy {
            r.push(("vstup", v.clone()));
        }
        for w in &self.weston {
            r.push(("weston", w.clone()));
        }
        if self.bez_hw_dekodera {
            r.push(("bez_hwdec", "1".into()));
        }
        if let Some(l) = &self.lyra {
            r.push(("lyra", cesta_text(l)?));
        }
        if self.sledovanie {
            r.push(("sledovanie", "1".into()));
        }
        if let Some(z) = &self.zaznam_sledovania {
            r.push(("zaznam_sledovania", cesta_text(z)?));
        }
        for p in &self.program {
            r.push(("program", p.clone()));
        }
        for (k, v) in &self.prostredie {
            r.push(("env", format!("{k}={v}")));
        }
        r.push(("obrazovka", self.obrazovka.do_textu()));
        r.push(("jazyk", self.jazyk.clone()));
        if let Some(k) = self.karta_zvuku {
            r.push(("zvuk", k.to_string()));
        }
        if self.zaznam {
            r.push(("zaznam", "1".into()));
        }
        riadky_do_textu(&r)
    }

    fn z_textu(t: &str) -> Result<Nastavenie, String> {
        let mut n = Nastavenie::novy("", Vec::new());
        let mut obraz = None;
        for (k, v) in riadky_z_textu(t) {
            match k.as_str() {
                "obraz" => obraz = Some(PathBuf::from(v)),
                "vrstva" => n.vrstvy.push(v.into()),
                "data" => n.data = Some(v.into()),
                "data_mb" => {
                    n.data_mb = Some(v.parse().map_err(|_| format!("zlá veľkosť dátového obrazu „{v}“"))?)
                }
                "doplnky" => n.doplnky = Some(v.into()),
                "doplnok" => n.doplnok = Some(v),
                "vstup" => n.vstupy.push(v),
                "weston" => n.weston.push(v),
                "bez_hwdec" => n.bez_hw_dekodera = v == "1",
                "lyra" => n.lyra = Some(v.into()),
                "sledovanie" => n.sledovanie = v == "1",
                "zaznam_sledovania" => n.zaznam_sledovania = Some(v.into()),
                "program" => n.program.push(v),
                "env" => n.prostredie.push(premenna(&v)?),
                "obrazovka" => n.obrazovka = Obrazovka::z_textu(&v).ok_or(format!("zlá obrazovka „{v}“"))?,
                "jazyk" => n.jazyk = v,
                "zvuk" => n.karta_zvuku = Some(v.parse().map_err(|_| format!("zlá zvuková karta „{v}“"))?),
                "zaznam" => n.zaznam = v == "1",
                _ => return Err(format!("neznáma položka nastavenia „{k}“")),
            }
        }
        n.obraz = obraz.ok_or("chýba obraz")?;
        if n.program.is_empty() {
            return Err("chýba program aplikácie".into());
        }
        Ok(n)
    }
}

fn premenna(v: &str) -> Result<(String, String), String> {
    let (k, h) = v.split_once('=').ok_or(format!("premenná bez „=“: {v}"))?;
    if k.is_empty() || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err(format!("zlé meno premennej „{k}“"));
    }
    Ok((k.into(), h.into()))
}

fn cesta_text(p: &Path) -> io::Result<String> {
    p.to_str().map(str::to_string).ok_or_else(|| neplatne("cesta nie je v UTF-8"))
}

fn neplatne(co: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, co.to_string())
}

/// Riadky `kľúč=hodnota` a prázdny riadok na konci (koniec nastavenia v rúre). Hodnota nesmie mať nový riadok.
fn riadky_do_textu(r: &[(&str, String)]) -> io::Result<String> {
    let mut t = String::new();
    for (k, v) in r {
        if v.contains(['\n', '\r', '\0']) {
            return Err(neplatne("hodnota nastavenia obsahuje nový riadok alebo nulu"));
        }
        t.push_str(&format!("{k}={v}\n"));
    }
    t.push('\n');
    Ok(t)
}

fn riadky_z_textu(t: &str) -> Vec<(String, String)> {
    t.lines()
        .filter(|r| !r.is_empty())
        .map(|r| match r.split_once('=') {
            Some((k, v)) => (k.to_string(), v.to_string()),
            None => (r.to_string(), String::new()),
        })
        .collect()
}

/// Prečíta nastavenie z rúry po bajtoch až po prázdny riadok – nič za ním (riadenie) nezostane vo vyrovnávacej pamäti.
fn precitaj_nastavenie(f: &mut File) -> io::Result<String> {
    let mut b = Vec::new();
    let mut z = [0u8; 1];
    while !b.ends_with(b"\n\n") {
        if b.len() > NAJVIAC_NASTAVENIA {
            return Err(neplatne("nastavenie je príliš dlhé"));
        }
        if f.read(&mut z)? == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "nastavenie sa skončilo predčasne"));
        }
        if b.is_empty() && z[0] == b'\n' {
            continue;
        }
        b.push(z[0]);
    }
    String::from_utf8(b).map_err(|_| neplatne("nastavenie nie je v UTF-8"))
}

/// Správa od pomocníka a relácie (jeden riadok textu).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sprava {
    /// postup štartu (pre záznam)
    Krok(String),
    /// niečo nefunguje naplno, hybrid beží ďalej
    Pozor(String),
    /// aplikácia beží
    Bezi,
    /// zablokovaná otázka na doménu hlásení pádov (súkromný záznam – R404)
    ZablokovaneDns(String),
    /// súčty sprostredkovateľa DNS na konci
    Dns { zablokovane: u64, preposlane: u64, bez_odpovede: u64 },
    /// najviac použitej pamäti hybridu (bajty) a počet zásahov pri nedostatku pamäti
    Pamat { najviac: u64, oom: u64 },
    /// aplikácia skončila s kódom (128 + signál); `poziadane` = na žiadosť KLÍČA
    Aplikacia { kod: i32, poziadane: bool },
    /// pomocník skončil – po tejto správe už nič nepríde
    Koniec { kod: i32, dovod: String },
}

impl Sprava {
    fn do_riadka(&self) -> String {
        let jeden = |s: &str| s.replace(['\n', '\r'], " ");
        match self {
            Sprava::Krok(t) => format!("krok {}", jeden(t)),
            Sprava::Pozor(t) => format!("pozor {}", jeden(t)),
            Sprava::Bezi => "bezi".into(),
            Sprava::ZablokovaneDns(d) => format!("dns-blok {}", jeden(d)),
            Sprava::Dns { zablokovane, preposlane, bez_odpovede } => {
                format!("dns {zablokovane} {preposlane} {bez_odpovede}")
            }
            Sprava::Pamat { najviac, oom } => format!("pamat {najviac} {oom}"),
            Sprava::Aplikacia { kod, poziadane } => format!("aplikacia {kod} {}", u8::from(*poziadane)),
            Sprava::Koniec { kod, dovod } => format!("koniec {kod} {}", jeden(dovod)),
        }
    }

    fn z_riadka(r: &str) -> Option<Sprava> {
        let (druh, zvysok) = r.split_once(' ').unwrap_or((r, ""));
        let cisla: Vec<i64> = zvysok.split(' ').filter_map(|c| c.parse().ok()).collect();
        Some(match druh {
            "krok" => Sprava::Krok(zvysok.into()),
            "pozor" => Sprava::Pozor(zvysok.into()),
            "bezi" => Sprava::Bezi,
            "dns-blok" => Sprava::ZablokovaneDns(zvysok.into()),
            "dns" if cisla.len() == 3 => Sprava::Dns {
                zablokovane: cisla[0] as u64,
                preposlane: cisla[1] as u64,
                bez_odpovede: cisla[2] as u64,
            },
            "pamat" if cisla.len() == 2 => Sprava::Pamat { najviac: cisla[0] as u64, oom: cisla[1] as u64 },
            "aplikacia" if cisla.len() == 2 => {
                Sprava::Aplikacia { kod: cisla[0] as i32, poziadane: cisla[1] == 1 }
            }
            "koniec" => {
                let (kod, dovod) = zvysok.split_once(' ').unwrap_or((zvysok, ""));
                Sprava::Koniec { kod: kod.parse().ok()?, dovod: dovod.into() }
            }
            _ => return None,
        })
    }

    /// Text pre záznam správcu systému a pre CI.
    pub fn popis(&self) -> String {
        match self {
            Sprava::Krok(t) => t.clone(),
            Sprava::Pozor(t) => format!("POZOR: {t}"),
            Sprava::Bezi => "aplikácia beží".into(),
            Sprava::ZablokovaneDns(d) => format!("zablokované (hlásenia pádov): {d}"),
            Sprava::Dns { zablokovane, preposlane, bez_odpovede } => format!(
                "sprostredkovateľ DNS: zablokované {zablokovane}, preposlané {preposlane}, bez odpovede {bez_odpovede}"
            ),
            Sprava::Pamat { najviac, oom } => format!(
                "pamäť hybridu: najviac {} MB{}",
                najviac / (1024 * 1024),
                if *oom > 0 { format!(", nedostatok pamäti {oom}×") } else { String::new() }
            ),
            Sprava::Aplikacia { kod, poziadane } => {
                format!("aplikácia skončila kódom {kod}{}", if *poziadane { " (na žiadosť)" } else { "" })
            }
            Sprava::Koniec { kod, dovod } => format!("hybrid skončil (kód {kod}): {dovod}"),
        }
    }
}

fn posli(s: &Sprava) {
    // jeden riadok naraz – Stdout je LineWriter, zápis do rúry ≤ PIPE_BUF je celistvý
    let mut o = io::stdout().lock();
    let _ = writeln!(o, "{}", s.do_riadka());
    let _ = o.flush();
}

// ---------------------------------------------------------------------------------------------------------------
// Strana správcu systému (KLÍČ): spustenie, správy, koniec – nič neblokuje
// ---------------------------------------------------------------------------------------------------------------

/// Bežiaci hybrid. Zánik = žiadosť o koniec (zatvorí sa rúra riadenia).
#[derive(Debug)]
pub struct Beh {
    pomocnik: Child,
    riadenie: Option<ChildStdin>,
    spravy: mpsc::Receiver<Sprava>,
}

impl Beh {
    /// Spustí pomocníka (`/proc/self/exe --hybrid-pomocnik`) a odovzdá mu nastavenie. Vráti hneď.
    pub fn spusti(n: &Nastavenie) -> io::Result<Beh> {
        let text = n.do_textu()?;
        let mut pomocnik = Command::new("/proc/self/exe")
            .arg("--hybrid-pomocnik")
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(if n.zaznam { Stdio::inherit() } else { Stdio::null() })
            .spawn()?;
        let mut riadenie = pomocnik.stdin.take();
        if let Some(r) = riadenie.as_mut() {
            r.write_all(text.as_bytes())?;
            r.flush()?;
        }
        let vystup = pomocnik.stdout.take().ok_or_else(|| io::Error::other("bez výstupu pomocníka"))?;
        let (tx, spravy) = mpsc::channel();
        std::thread::Builder::new().name("hybrid-spravy".into()).spawn(move || {
            let mut koniec = false;
            for r in BufReader::new(vystup).lines() {
                let Ok(r) = r else { break };
                if let Some(s) = Sprava::z_riadka(&r) {
                    koniec |= matches!(s, Sprava::Koniec { .. });
                    if tx.send(s).is_err() {
                        return;
                    }
                }
            }
            if !koniec {
                let _ = tx.send(Sprava::Koniec { kod: -1, dovod: "pomocník skončil bez správy".into() });
            }
        })?;
        Ok(Beh { pomocnik, riadenie, spravy })
    }

    /// Nové správy bez čakania.
    pub fn spravy(&mut self) -> Vec<Sprava> {
        self.spravy.try_iter().collect()
    }

    /// Počká na ďalšiu správu najviac `cas`.
    pub fn cakaj(&mut self, cas: Duration) -> Option<Sprava> {
        self.spravy.recv_timeout(cas).ok()
    }

    /// Počká, kým pomocník naozaj skončí (len mimo PID 1 – tam ho zozbiera hlavná slučka).
    pub fn pockaj_na_pomocnika(&mut self) -> io::Result<std::process::ExitStatus> {
        self.riadenie.take();
        self.pomocnik.wait()
    }

    /// Požiada o koniec (R407): aplikácia dostane SIGTERM, po 5 s všetko SIGKILL; potom príde správa „koniec“.
    pub fn ukonci(&mut self) {
        if let Some(mut r) = self.riadenie.take() {
            let _ = r.write_all(b"koniec\n");
        }
    }
}

impl Drop for Beh {
    fn drop(&mut self) {
        self.ukonci();
        // ako PID 1 ho môže zozbierať aj hlavná slučka (zber procesov) – chyba ECHILD je tu v poriadku
        let _ = self.pomocnik.try_wait();
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Pomocník: priestory, pripojenia, DNS, cgroup, relácia, upratanie
// ---------------------------------------------------------------------------------------------------------------

/// `klic --hybrid-pomocnik` – nastavenie na štandardnom vstupe, správy na štandardný výstup.
pub fn pomocnik() -> i32 {
    let vysledok = (|| -> io::Result<i32> {
        let mut vstup = File::from(io::stdin().as_fd().try_clone_to_owned()?);
        let n = Nastavenie::z_textu(&precitaj_nastavenie(&mut vstup)?).map_err(|e| neplatne(&e))?;
        beh_pomocnika(&n, vstup)
    })();
    match vysledok {
        Ok(kod) => kod,
        Err(e) => {
            posli(&Sprava::Koniec { kod: -1, dovod: format!("hybrid sa nespustil: {e}") });
            1
        }
    }
}

fn beh_pomocnika(n: &Nastavenie, mut vstup: File) -> io::Result<i32> {
    if sys::ucinny_pouzivatel() != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "pomocník hybridu potrebuje práva roota",
        ));
    }
    let _ = sys::skonci_s_rodicom();
    over_jadro(n.data.is_some())?;
    // vlákno DNS ešte pred novým priestorom PID: po unshare(CLONE_NEWPID) jadro nové vlákna nedovolí (EINVAL –
    // vlákno by bolo v inom priestore PID než zvyšok procesu); vlákno ostáva v priestore pripojení KLÍČA, sieť je
    // spoločná
    let dns = Dns::spusti()?;
    // vlastné priestory pripojení, mien a IPC; nový priestor PID až tesne pred reláciou (pozri nižšie)
    sys::oddel_priestory(sys::CLONE_NEWNS | sys::CLONE_NEWUTS | sys::CLONE_NEWIPC)?;
    sys::nastav_meno(MENO)?;
    sys::pripoj_volby("none", "/", "", sys::MS_REC | sys::MS_PRIVATE, None)?;
    let vysledok = pripravene_a_spustene(n, &mut vstup, &dns);
    // správa „koniec“ až po odpojení – KLÍČ po nej smie hneď spustiť ďalší hybrid
    for p in odpoj_pod(ZAKLAD) {
        posli(&Sprava::Pozor(p));
    }
    let _ = fs::remove_dir(ZAKLAD);
    let (kod, dovod, v_poriadku) = vysledok?;
    posli(&Sprava::Koniec { kod, dovod });
    Ok(if v_poriadku { 0 } else { 1 })
}

fn over_jadro(data: bool) -> io::Result<()> {
    let fs_jadra = fs::read_to_string("/proc/filesystems").unwrap_or_default();
    let ma = |t: &str| fs_jadra.lines().any(|r| r.split_whitespace().last() == Some(t));
    let mut chyba: Vec<&str> =
        ["squashfs", "overlay", "tmpfs", "devpts"].into_iter().filter(|t| !ma(t)).collect();
    if data && !ma("ext4") {
        chyba.push("ext4");
    }
    if chyba.is_empty() {
        Ok(())
    } else {
        Err(io::Error::other(format!("jadro nemá súborové systémy {}", chyba.join(", "))))
    }
}

/// Pripojenia, koreň, cgroup, DNS, relácia a čakanie na ňu → (kód aplikácie, dôvod konca, v poriadku).
fn pripravene_a_spustene(n: &Nastavenie, vstup: &mut File, dns: &Dns) -> io::Result<(i32, String, bool)> {
    let pamat_kb = celkova_pamat_kb().unwrap_or(1024 * 1024);
    fs::DirBuilder::new().recursive(true).mode(0o755).create(ZAKLAD)?;
    sys::pripoj_volby("tmpfs", ZAKLAD, "tmpfs", sys::MS_NOSUID | sys::MS_NODEV, Some("mode=0755,size=40%"))?;
    let z = |s: &str| format!("{ZAKLAD}/{s}");
    for d in ["obraz", "zmeny/horna", "zmeny/praca", "koren", "data"] {
        fs::DirBuilder::new().recursive(true).mode(0o755).create(z(d))?;
    }
    let ro = sys::MS_RDONLY | sys::MS_NOSUID | sys::MS_NODEV;
    let mut nizsie = Vec::new();

    // dátový obraz (domov, heslo zväzku, súkromné doplnky v `doplnky/`)
    // obraz najprv – z neho je aj nástroj na vytvorenie dátového obrazu (R415)
    let kde = pripoj_obraz(&n.obraz, &z("obraz"), "squashfs", ro)?;
    posli(&Sprava::Krok(format!("obraz pripojený ({kde})")));
    let mut heslo = None;
    if let Some(d) = &n.data {
        if !d.exists()
            && let Some(mb) = n.data_mb
        {
            posli(&Sprava::Krok(format!("vytváram dátový obraz {mb} MiB (raz – prvý štart)")));
            let od = Instant::now();
            vytvor_datovy_obraz(d, mb, &z("obraz"), &|p| {
                posli(&Sprava::Krok(format!("dátový obraz: {p} %")))
            })?;
            posli(&Sprava::Krok(format!("dátový obraz vytvorený za {:.0} s", od.elapsed().as_secs_f64())));
        }
        let kde = pripoj_obraz(d, &z("data"), "ext4", sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOATIME)?;
        posli(&Sprava::Krok(format!("dátový obraz pripojený ({kde})")));
        fs::DirBuilder::new().mode(0o700).recursive(true).create(z("data/domov"))?;
        chown(z("data/domov"), Some(UID), Some(UID))?;
        fs::DirBuilder::new().mode(0o700).recursive(true).create(z("data/.orchidea"))?;
        heslo = Some(heslo_zvazku(Path::new(&z("data/.orchidea/heslo-zvazku")))?);
        if let Some(dp) = n.doplnky.as_ref().filter(|d| d.is_dir()) {
            match nainstaluj_doplnky(dp, &z("data"), &z("obraz")) {
                Ok((0, 0)) => posli(&Sprava::Krok("súkromné doplnky: bez zmeny".into())),
                Ok((r, o)) => {
                    posli(&Sprava::Krok(format!("súkromné doplnky: rozbalené {r}, odstránené {o} (R419)")))
                }
                Err(e) => posli(&Sprava::Pozor(format!("súkromné doplnky: {e} – ostávajú predošlé"))),
            }
            // H37: meno a ikona aplikácie pre dlaždicu Domova do vyrovnávacej pamäte na nosiči (bez mena v zázname)
            if let Some(r) = crate::aplikacia_hybridu::uloz_po_rozbaleni(dp, &z("data"), n.doplnok.as_deref())
            {
                posli(&Sprava::Krok(r));
            }
        }
        let doplnky = vrstvy_doplnkov(&z("data"));
        if !doplnky.is_empty() {
            posli(&Sprava::Krok(format!("súkromné doplnky z dátového obrazu: {} vrstiev", doplnky.len())));
            nizsie.extend(doplnky);
        }
    }
    for (i, v) in n.vrstvy.iter().enumerate() {
        let ciel = z(&format!("vrstva{i}"));
        fs::DirBuilder::new().mode(0o755).create(&ciel)?;
        let kde = pripoj_obraz(v, &ciel, "squashfs", ro)?;
        posli(&Sprava::Krok(format!("vrstva {} pripojená ({kde})", i + 1)));
        nizsie.push(ciel);
    }
    nizsie.push(z("obraz"));
    // R426: knižnica prehrávača – vrstva LÝRA navrchu (nad doplnkami aj obrazom), inak libmpv z Debianu
    let mut lyra_env: Vec<(String, String)> = Vec::new();
    match &n.lyra {
        Some(k) => match priprav_vrstvu_lyra(k, &z("obraz"), &z("lyra"), n.sledovanie) {
            Ok(l) => {
                let co = if n.sledovanie { "sledovanie" } else { "LÝRA" };
                posli(&Sprava::Krok(format!(
                    "prehrávač: {co} ({}) – {} → {}{} ({})",
                    l.verzia,
                    l.mena.join(", "),
                    l.cesta,
                    l.skutocna.as_ref().map(|c| format!("; skutočná libmpv Debianu {c}")).unwrap_or_default(),
                    if n.sledovanie { "R427" } else { "R426" }
                )));
                nizsie.insert(0, z("lyra"));
                lyra_env.push(("LIBMPV_LIBRARY_PATH".into(), l.cesta));
                if let Some(c) = l.skutocna {
                    lyra_env.push(("LYRA_SLEDOVANIE_KNIZNICA".into(), c));
                    lyra_env.push(("LYRA_SLEDOVANIE_ZAZNAM".into(), format!("{BEH}/{ZAZNAM_SLEDOVANIA}")));
                }
            }
            Err(e) => posli(&Sprava::Pozor(format!("prehrávač LÝRA: {e} – použije sa Debian (R426)"))),
        },
        None => posli(&Sprava::Krok("prehrávač: Debian (libmpv z obrazu)".into())),
    }
    let koren = z("koren");
    sys::pripoj_volby(
        "overlay",
        &koren,
        "overlay",
        sys::MS_NOSUID | sys::MS_NODEV,
        Some(&format!(
            "lowerdir={},upperdir={},workdir={}",
            nizsie.join(":"),
            z("zmeny/horna"),
            z("zmeny/praca")
        )),
    )?;
    let skupiny = priprav_koren(n, &koren)?;
    posli(&Sprava::Krok(format!(
        "koreň pripravený (vrstiev {}, /dev: {} zariadení, skupiny {:?})",
        nizsie.len(),
        skupiny.zariadeni,
        skupiny.doplnkove
    )));
    let vstupy: Vec<String> = skupiny.vstupy.iter().map(|(m, v)| format!("{m} {v}")).collect();
    posli(&Sprava::Krok(format!(
        "vstupy pre Weston (databáza udev): {}",
        if vstupy.is_empty() { "žiadne".into() } else { vstupy.join(", ") }
    )));

    // R421: program z doplnku – riadok Exec súboru .desktop (cesta sa nikam nepíše, R405)
    let program = if n.program.first().map(String::as_str) == Some(PROGRAM_Z_DOPLNKU) {
        let (c, mut p) = program_z_doplnku(&z("data"), n.doplnky.as_deref(), n.doplnok.as_deref(), &koren)
            .map_err(io::Error::other)?;
        posli(&Sprava::Krok(format!("program z doplnku č. {c} (súbor .desktop, R421)")));
        p.extend(n.program[1..].iter().cloned());
        p
    } else {
        n.program.clone()
    };
    let cgroup = priprav_cgroup(pamat_kb);
    let heslo = match heslo {
        Some(h) => h,
        None => nahodne_hex(32)?,
    };

    // nový priestor PID: prvý ďalší potomok je v ňom procesom 1 – preto až teraz a len relácia. Keby ním bol iný
    // program (napr. mke2fs pri vytváraní dátového obrazu) a skončil, jadro priestor zruší a ďalší potomok sa už
    // nevytvorí (ENOMEM – zistené pri skúške R415)
    sys::oddel_priestory(sys::CLONE_NEWPID)?;
    let mut relacia = Command::new("/proc/self/exe")
        .arg("--hybrid-relacia")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?;
    let mut do_relacie = relacia.stdin.take().ok_or_else(|| io::Error::other("bez vstupu relácie"))?;
    let mut r: Vec<(&str, String)> = vec![("koren", koren.clone()), ("gid", skupiny.gid.to_string())];
    if let Some(c) = &cgroup {
        r.push(("cgroup", c.clone()));
    }
    for s in &skupiny.doplnkove {
        r.push(("skupina", s.to_string()));
    }
    for p in &program {
        r.push(("program", p.clone()));
    }
    for (k, v) in &n.prostredie {
        r.push(("env", format!("{k}={v}")));
    }
    // R426: media_kit hľadá najprv LIBMPV_LIBRARY_PATH – ten istý súbor ako libmpv.so.2 (v procese jediná libmpv)
    for (k, v) in &lyra_env {
        r.push(("env", format!("{k}={v}")));
    }
    r.push(("obrazovka", n.obrazovka.do_textu()));
    for w in &n.weston {
        r.push(("weston", w.clone()));
    }
    r.push(("jazyk", n.jazyk.clone()));
    r.push(("zaznam", u8::from(n.zaznam).to_string()));
    r.push(("heslo", heslo));
    do_relacie.write_all(riadky_do_textu(&r)?.as_bytes())?;
    do_relacie.flush()?;

    // čakanie na správy relácie a na žiadosť o koniec – bez budenia, kým sa nič nedeje
    let mut od_relacie = relacia.stdout.take().ok_or_else(|| io::Error::other("bez výstupu relácie"))?;
    let mut do_relacie = Some(do_relacie);
    let mut riadenie_otvorene = true;
    let mut termin: Option<Instant> = None;
    let mut zvysok = Vec::new();
    let mut aplikacia: Option<(i32, bool)> = None;
    loop {
        let mut fds = vec![od_relacie.as_raw_fd()];
        if riadenie_otvorene {
            fds.push(vstup.as_raw_fd());
        }
        let cakanie = termin.map(|t| t.saturating_duration_since(Instant::now()).as_millis() as u64);
        let pripravene = sys::cakaj_na_citanie(&fds, cakanie)?;
        if pripravene.get(1) == Some(&true) {
            let mut b = [0u8; 256];
            let m = vstup.read(&mut b).unwrap_or(0);
            if m == 0 || b[..m].windows(6).any(|w| w == b"koniec") {
                riadenie_otvorene = false;
                if let Some(mut d) = do_relacie.take() {
                    let _ = d.write_all(b"koniec\n");
                }
                termin = Some(Instant::now() + CAS_NA_RELACIU);
            }
        }
        if pripravene[0] {
            let mut b = [0u8; 4096];
            let m = od_relacie.read(&mut b).unwrap_or(0);
            if m == 0 {
                break; // relácia skončila (alebo zavrela výstup)
            }
            zvysok.extend_from_slice(&b[..m]);
            while let Some(i) = zvysok.iter().position(|&c| c == b'\n') {
                let riadok: Vec<u8> = zvysok.drain(..=i).collect();
                let riadok = String::from_utf8_lossy(&riadok[..riadok.len() - 1]).into_owned();
                if let Some(s) = Sprava::z_riadka(&riadok) {
                    if let Sprava::Aplikacia { kod, poziadane } = s {
                        aplikacia = Some((kod, poziadane));
                    }
                    if !matches!(s, Sprava::Koniec { .. }) {
                        posli(&s);
                    }
                }
            }
        }
        if termin.is_some_and(|t| Instant::now() >= t) {
            posli(&Sprava::Pozor(format!("relácia neskončila do {} s – SIGKILL", CAS_NA_RELACIU.as_secs())));
            let _ = sys::posli_signal(relacia.id() as i32, sys::SIGKILL);
            termin = None;
        }
    }
    let stav = relacia.wait()?;
    drop(do_relacie);
    // R427: záznam sledovacej libmpv (len mená volaní – D) na nosič, súkromný ako R422; cieľ určí KLÍČ (R428 –
    // knižnica môže byť zo systému krabičky, záznam aj tak patrí na nosič)
    if n.sledovanie
        && let Some(ciel) = &n.zaznam_sledovania
    {
        posli(&match uloz_zaznam_sledovania(&format!("{koren}{BEH}/{ZAZNAM_SLEDOVANIA}"), ciel) {
            Ok(t) => Sprava::Krok(t),
            Err(e) => Sprava::Pozor(format!("záznam sledovania libmpv: {e}")),
        });
    }
    // F7 (e), (f): výstup aplikácie je súkromný (R405) – do záznamu len slovo hwdec prehrávača mpv; pri páde
    // (signál) koniec výstupu len do dátového obrazu (root 0600), nikam inam
    if let Ok(b) = fs::read(format!("{koren}{BEH}/aplikacia.log")) {
        let t = String::from_utf8_lossy(&b);
        if let Some(h) = hwdec_z_vystupu(&t) {
            posli(&Sprava::Krok(format!("prehrávač mpv: hwdec {h}")));
        }
        // F7 (2) 2. 12.: len počty riadkov o dekodéri a čakaní (nič z textu – R405)
        posli(&Sprava::Krok(pocty_vo_vystupe(&t)));
        // F8 (A7, 2. 12.): riadky výstupu zvuku našej knižnice LÝRA – náš kód, nie text aplikácie
        for r in riadky_zvuku_lyra(&t) {
            posli(&Sprava::Krok(format!("prehrávač LÝRA – {r}")));
        }
        if let Some((kod, false)) = aplikacia
            && kod >= 128
        {
            match zapis_pad(&z("data"), kod, &t) {
                Ok(()) => posli(&Sprava::Pozor(format!(
                    "aplikácia spadla ({}) – koniec jej výstupu súkromne v dátovom obraze (.orchidea/{PAD})",
                    popis_stavu(kod - 128)
                ))),
                Err(e) => posli(&Sprava::Pozor(format!("záznam pádu aplikácie sa nezapísal: {e}"))),
            }
        }
    }
    if let Some(c) = &cgroup {
        if let Some(p) = pamat_cgroup(c) {
            posli(&p);
        }
        zmaz_cgroup(c);
    }
    posli(&dns.sucty());
    let (kod, dovod) = match aplikacia {
        Some((kod, true)) => (kod, "ukončené na žiadosť".to_string()),
        Some((kod, false)) => (kod, "aplikácia skončila".to_string()),
        None => (-1, format!("relácia skončila bez aplikácie ({stav})")),
    };
    Ok((kod, dovod, kod == 0 || aplikacia.is_some_and(|a| a.1)))
}

/// R415 (F5): dátový obraz ext4 – raz, pri prvom štarte: súbor `mb` MiB (FAT nemá riedke súbory – jadro nový
/// priestor vynuluje) a súborový systém nástrojom `mke2fs` z obrazu Debianu (schválená výnimka hybridu), spusteným
/// zavádzačom z obrazu – ORCHIDEA OS knižnice glibc nemá. Dočasné meno, premenovanie až po úspechu.
fn vytvor_datovy_obraz(subor: &Path, mb: u32, obraz: &str, priebeh: &dyn Fn(u32)) -> io::Result<()> {
    let (trojica, zavadzac) = match std::env::consts::ARCH {
        "x86_64" => ("x86_64-linux-gnu", "ld-linux-x86-64.so.2"),
        _ => ("aarch64-linux-gnu", "ld-linux-aarch64.so.1"),
    };
    let subor_v_obraze = |kandidati: &[String]| {
        kandidati
            .iter()
            .map(|c| Path::new(obraz).join(c))
            .find(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_file()))
    };
    let zavadzac =
        subor_v_obraze(&[format!("usr/lib/{trojica}/{zavadzac}"), format!("lib/{trojica}/{zavadzac}")])
            .ok_or_else(|| io::Error::other(format!("v obraze chýba zavádzač {zavadzac}")))?;
    let mke2fs = subor_v_obraze(&["usr/sbin/mke2fs".into(), "sbin/mke2fs".into()])
        .ok_or_else(|| io::Error::other("v obraze chýba mke2fs (balík e2fsprogs)"))?;
    let docasny = subor.with_extension("novy");
    let vysledok = (|| -> io::Result<()> {
        // nuly po 16 MiB s priebehom (FAT nemá riedke súbory – rovnaký zápis by urobilo aj jadro, len bez priebehu)
        let mut f = File::create(&docasny)?;
        let kus = vec![0u8; 16 << 20];
        let kusov = mb.div_ceil(16);
        let mut posledne = 0;
        for i in 0..kusov {
            let zvysok = (u64::from(mb) << 20) - u64::from(i) * (16 << 20);
            f.write_all(&kus[..zvysok.min(16 << 20) as usize])?;
            let percent = (i + 1) * 100 / kusov;
            if percent >= posledne + 10 {
                posledne = percent - percent % 10;
                priebeh(posledne);
            }
        }
        f.sync_all()?;
        drop(f);
        let von = Command::new(&zavadzac)
            .arg("--library-path")
            .arg(format!("{obraz}/usr/lib/{trojica}:{obraz}/lib/{trojica}"))
            .arg(&mke2fs)
            .args(["-q", "-F", "-t", "ext4", "-L", "orchidea-data", "-m", "0"])
            .args(["-E", "lazy_itable_init=1,lazy_journal_init=1"])
            .arg(&docasny)
            .env_clear()
            .env("MKE2FS_CONFIG", format!("{obraz}/etc/mke2fs.conf"))
            .stdin(Stdio::null())
            .output();
        match von {
            Ok(v) if !v.status.success() => {
                return Err(io::Error::other(format!(
                    "mke2fs: {} {}",
                    v.status,
                    String::from_utf8_lossy(&v.stderr).trim()
                )));
            }
            Ok(_) => {}
            // správca systému ako PID 1 zbiera všetky ukončené procesy (zber procesov) – mke2fs mohol zozbierať
            // on; výsledok sa potom overí podľa superbloku ext4
            Err(e) if e.raw_os_error() == Some(10) => {}
            Err(e) => return Err(e),
        }
        if !je_ext4(&docasny) {
            return Err(io::Error::other("mke2fs: dátový obraz nemá superblok ext4"));
        }
        fs::rename(&docasny, subor)?;
        sys::zapis_vyrovnavacie();
        Ok(())
    })();
    if vysledok.is_err() {
        let _ = fs::remove_file(&docasny);
    }
    vysledok
}

/// Má súbor superblok ext4 (magické číslo 0xEF53 na posune 1024 + 56)?
fn je_ext4(subor: &Path) -> bool {
    use std::os::unix::fs::FileExt;
    let mut m = [0u8; 2];
    File::open(subor).and_then(|f| f.read_exact_at(&mut m, 1080)).is_ok() && m == [0x53, 0xEF]
}

/// R415 (vlákno A 29. 11.): veľkosť nového dátového obrazu (MiB) podľa voľného miesta na nosiči – predvolene 1 GiB,
/// pri menej ako 2 GiB voľného miesta polovica voľného, nikdy pod 256 MiB; 64 MiB ostáva voľných.
fn velkost_data_mb(volne_mb: u64, ziadane: Option<u32>) -> Result<u32, String> {
    const NAJMENEJ: u64 = 256;
    const REZERVA: u64 = 64;
    if volne_mb < NAJMENEJ + REZERVA {
        return Err(format!(
            "na nosiči je len {volne_mb} MiB voľného miesta – dátový obraz potrebuje aspoň {NAJMENEJ} MiB"
        ));
    }
    match ziadane {
        Some(m) if u64::from(m) + REZERVA > volne_mb => {
            Err(format!("data_mb={m} sa na nosič nezmestí (voľných {volne_mb} MiB)"))
        }
        Some(m) => Ok(m),
        None if volne_mb >= 2048 => Ok(DATA_MB),
        None => Ok((volne_mb / 2).clamp(NAJMENEJ, u64::from(DATA_MB)) as u32),
    }
}

/// Pripojí obraz: priečinok → bind len na čítanie, blokové zariadenie → priamo, súbor → zariadenie loop (R401).
fn pripoj_obraz(zdroj: &Path, ciel: &str, typ: &str, priznaky: c_ulong) -> io::Result<String> {
    let m = fs::metadata(zdroj).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", zdroj.display())))?;
    let ro = priznaky & sys::MS_RDONLY != 0;
    let zdroj_t = cesta_text(zdroj)?;
    if m.is_dir() {
        // bez MS_REC: vrstva je jeden súborový systém, pripojenia pod ňou do hybridu nepatria
        sys::pripoj_volby(&zdroj_t, ciel, "", sys::MS_BIND, None)?;
        sys::pripoj_volby("none", ciel, "", MS_REMOUNT | sys::MS_BIND | priznaky, None)?;
        Ok("priečinok".into())
    } else if m.file_type().is_block_device() {
        sys::pripoj_volby(&zdroj_t, ciel, typ, priznaky, None)?;
        Ok(format!("oddiel, {typ}"))
    } else {
        let zariadenie = pripoj_cez_loop(zdroj, ciel, typ, priznaky, ro)?;
        Ok(format!("{zariadenie}, {typ}"))
    }
}

/// `struct loop_info64` (linux/loop.h)
#[repr(C)]
#[derive(Clone, Copy)]
struct LoopInfo64 {
    device: u64,
    inode: u64,
    rdevice: u64,
    offset: u64,
    sizelimit: u64,
    number: u32,
    encrypt_type: u32,
    encrypt_key_size: u32,
    flags: u32,
    file_name: [u8; 64],
    crypt_name: [u8; 64],
    encrypt_key: [u8; 32],
    init: [u64; 2],
}

/// `struct loop_config` (linux/loop.h, LOOP_CONFIGURE od jadra 5.8 – pripojenie súboru jedným volaním)
#[repr(C)]
#[derive(Clone, Copy)]
struct LoopConfig {
    fd: u32,
    block_size: u32,
    info: LoopInfo64,
    reserved: [u64; 8],
}

const LOOP_CTL_GET_FREE: c_ulong = 0x4C82;
const LOOP_CONFIGURE: c_ulong = 0x4C0A;
const LO_FLAGS_READ_ONLY: u32 = 1;
const LO_FLAGS_AUTOCLEAR: u32 = 4;
const LO_FLAGS_DIRECT_IO: u32 = 16;

fn nastavenie_loop(fd: c_int, subor: &Path, ro: bool) -> LoopConfig {
    let mut meno = [0u8; 64];
    let m = subor.as_os_str().as_encoded_bytes();
    let m = &m[m.len().saturating_sub(63)..];
    meno[..m.len()].copy_from_slice(m);
    LoopConfig {
        fd: fd as u32,
        block_size: 0,
        info: LoopInfo64 {
            device: 0,
            inode: 0,
            rdevice: 0,
            offset: 0,
            sizelimit: 0,
            number: 0,
            encrypt_type: 0,
            encrypt_key_size: 0,
            // AUTOCLEAR: zariadenie zanikne pri poslednom odpojení; DIRECT_IO: bez druhej kópie v pamäti (1 GB RPi)
            flags: LO_FLAGS_AUTOCLEAR | LO_FLAGS_DIRECT_IO | if ro { LO_FLAGS_READ_ONLY } else { 0 },
            file_name: meno,
            crypt_name: [0; 64],
            encrypt_key: [0; 32],
            init: [0; 2],
        },
        reserved: [0; 8],
    }
}

/// Vlastný klient zariadenia loop (loop(4)): voľné zariadenie, LOOP_CONFIGURE, pripojenie. Kým je pripojené,
/// drží ho jadro; po odpojení zanikne samo (AUTOCLEAR).
fn pripoj_cez_loop(subor: &Path, ciel: &str, typ: &str, priznaky: c_ulong, ro: bool) -> io::Result<String> {
    let zaloha = OpenOptions::new().read(true).write(!ro).open(subor)?;
    let ovladac =
        OpenOptions::new().read(true).write(true).open("/dev/loop-control").map_err(|e| {
            io::Error::new(e.kind(), format!("/dev/loop-control (zariadenie loop v jadre): {e}"))
        })?;
    let mut posledna = io::Error::other("žiadne voľné zariadenie loop");
    for _ in 0..8 {
        let cislo = sys::ioctl_cislo(ovladac.as_raw_fd(), LOOP_CTL_GET_FREE, 0)?;
        let cesta = format!("/dev/loop{cislo}");
        let zariadenie = match OpenOptions::new().read(true).write(!ro).open(&cesta) {
            Ok(f) => f,
            Err(e) => {
                posledna = e;
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
        };
        let mut k = nastavenie_loop(zaloha.as_raw_fd(), subor, ro);
        match sys::ioctl_struct(zariadenie.as_raw_fd(), LOOP_CONFIGURE, &mut k) {
            Ok(()) => {
                // pripojiť, kým je zariadenie otvorené – inak by ho AUTOCLEAR hneď zrušil
                sys::pripoj_volby(&cesta, ciel, typ, priznaky, None)?;
                return Ok(format!("loop{cislo}"));
            }
            Err(e) if e.raw_os_error() == Some(16) => posledna = e, // EBUSY – medzitým ho vzal niekto iný
            Err(e) => return Err(io::Error::new(e.kind(), format!("LOOP_CONFIGURE {cesta}: {e}"))),
        }
    }
    Err(posledna)
}

#[derive(Debug)]
struct Skupiny {
    gid: u32,
    doplnkove: Vec<u32>,
    zariadeni: usize,
    /// vstupy v databáze udev: (meno, vlastnosti) – napr. ("event0", "ID_INPUT_KEYBOARD")
    vstupy: Vec<(String, String)>,
}

/// Súbory v /etc, /sys, vlastné /dev, /run, /tmp, domov, weston.ini a asound.conf v zlúčenom koreni.
fn priprav_koren(n: &Nastavenie, koren: &str) -> io::Result<Skupiny> {
    let k = |s: &str| format!("{koren}{s}");
    let skupiny_txt = fs::read_to_string(k("/etc/group")).unwrap_or_default();
    let gid = |meno: &str| gid_skupiny(&skupiny_txt, meno);
    let doplnkove: Vec<u32> = ["video", "render", "input", "audio"].iter().filter_map(|m| gid(m)).collect();

    // /etc – v hornej vrstve (tmpfs), obraz ostáva nedotknutý
    zapis_subor(&k("/etc/resolv.conf"), "nameserver 127.0.0.1\noptions timeout:2 attempts:2\n")?;
    zapis_subor(&k("/etc/hostname"), &format!("{MENO}\n"))?;
    zapis_subor(
        &k("/etc/hosts"),
        &format!("127.0.0.1\tlocalhost\n127.0.1.1\t{MENO}\n::1\tlocalhost ip6-localhost\n"),
    )?;
    zapis_subor(&k("/etc/machine-id"), &format!("{}\n", nahodne_hex(16)?))?;
    if let Some(karta) = n.karta_zvuku {
        zapis_subor(
            &k("/etc/asound.conf"),
            &format!("defaults.pcm.card {karta}\ndefaults.ctl.card {karta}\n"),
        )?;
    }

    let nosuid = sys::MS_NOSUID | sys::MS_NODEV;
    sys::pripoj_volby("sysfs", &k("/sys"), "sysfs", nosuid | sys::MS_NOEXEC | sys::MS_RDONLY, None)?;
    let zariadeni = priprav_dev(&k("/dev"), &skupiny_txt, &n.vstupy, n.bez_hw_dekodera)?;
    if n.bez_hw_dekodera {
        posli(&Sprava::Krok(
            "bez hardvérového dekodéra videa (hwdec=nie v HYBRID.TXT) – prehrávač aplikácie dekóduje softvérom".into(),
        ));
    }
    sys::pripoj_volby("tmpfs", &k("/run"), "tmpfs", nosuid, Some("mode=0755,size=10%"))?;
    fs::DirBuilder::new().recursive(true).mode(0o755).create(k("/run/user"))?;
    fs::DirBuilder::new().mode(0o700).create(k(BEH))?;
    chown(k(BEH), Some(UID), Some(UID))?;
    sys::pripoj_volby("tmpfs", &k("/tmp"), "tmpfs", nosuid, Some("mode=1777,size=25%"))?;
    let vstupy = zapis_udev_databazu(&k("/run/udev/data"), &n.vstupy);
    if n.data.is_some() {
        fs::DirBuilder::new().recursive(true).mode(0o700).create(k(DOMOV))?;
        sys::pripoj_volby(&format!("{ZAKLAD}/data/domov"), &k(DOMOV), "", sys::MS_BIND, None)?;
    }
    if let Obrazovka::Drm { sirka, vyska } = n.obrazovka {
        let ini = weston_ini(&pripojene_konektory(), sirka, vyska);
        zapis_subor(&k(&format!("{BEH}/weston.ini")), &ini)?;
        chown(k(&format!("{BEH}/weston.ini")), Some(UID), Some(UID))?;
    }
    Ok(Skupiny { gid: gid(POUZIVATEL).unwrap_or(UID), doplnkove, zariadeni, vstupy })
}

fn zapis_subor(cesta: &str, obsah: &str) -> io::Result<()> {
    // v obraze môže byť odkaz (napr. resolv.conf → /run/…) – nahradí sa obyčajným súborom
    if fs::symlink_metadata(cesta).is_ok() {
        fs::remove_file(cesta)?;
    }
    fs::write(cesta, obsah)?;
    fs::set_permissions(cesta, fs::Permissions::from_mode(0o644))
}

/// Číslo skupiny z `/etc/group`.
fn gid_skupiny(group: &str, meno: &str) -> Option<u32> {
    group.lines().find_map(|r| {
        let mut c = r.split(':');
        (c.next()? == meno).then_some(())?;
        c.nth(1)?.parse().ok()
    })
}

/// Ktoré zariadenia správcu systému dostane hybrid (R402) – skupina a práva; `None` = nie (karty, USB kľúče,
/// vnútorná pamäť, uinput a CEC patria len KLÍČU).
fn pravidlo_zariadenia(cesta: &str) -> Option<(&'static str, u32)> {
    let meno = cesta.rsplit('/').next().unwrap_or(cesta);
    match cesta.split_once('/').map_or(("", cesta), |(d, _)| (d, meno)) {
        ("", "null" | "zero" | "full" | "random" | "urandom" | "tty") => Some(("root", 0o666)),
        ("dri", m) if m.starts_with("card") => Some(("video", 0o660)),
        ("dri", m) if m.starts_with("renderD") => Some(("render", 0o660)),
        ("input", m) if m.starts_with("event") => Some(("input", 0o660)),
        ("snd", m) if m.starts_with("pcmC") || m.starts_with("controlC") || m == "timer" => {
            Some(("audio", 0o660))
        }
        ("dma_heap", _) => Some(("video", 0o660)),
        ("", m)
            if (m.starts_with("video") || m.starts_with("media"))
                && m[5..].bytes().all(|b| b.is_ascii_digit()) =>
        {
            Some(("video", 0o660))
        }
        _ => None,
    }
}

/// F7 (3): uzly V4L2 (`video*`, `media*`) – dekodéry a kodéry videa; `hwdec=nie` ich do hybridu nedá.
fn je_dekoder_videa(rel: &str) -> bool {
    !rel.contains('/') && (rel.starts_with("video") || rel.starts_with("media"))
}

/// Vlastné /dev hybridu: tmpfs, len vybrané znakové zariadenia (kópia čísel zo správcu systému), pts, shm, odkazy.
fn priprav_dev(dev: &str, group: &str, vstupy: &[String], bez_hw_dekodera: bool) -> io::Result<usize> {
    sys::pripoj_volby("tmpfs", dev, "tmpfs", sys::MS_NOSUID | sys::MS_NOEXEC, Some("mode=0755,size=1m"))?;
    let mut pocet = 0;
    let mut kandidati: Vec<String> = Vec::new();
    for priecinok in ["", "dri", "input", "snd", "dma_heap"] {
        let Ok(it) = fs::read_dir(Path::new("/dev").join(priecinok)) else { continue };
        for e in it.flatten() {
            let meno = e.file_name().to_string_lossy().into_owned();
            kandidati.push(if priecinok.is_empty() { meno } else { format!("{priecinok}/{meno}") });
        }
    }
    kandidati.sort();
    for rel in kandidati {
        let Some((skupina, rezim)) = pravidlo_zariadenia(&rel) else { continue };
        // F7 (3): hwdec=nie – dekodéry V4L2 (bcm2835-codec, meson-vdec) aplikácia nevidí → mpv dekóduje softvérom
        if bez_hw_dekodera && je_dekoder_videa(&rel) {
            continue;
        }
        // R423: s preposielaním len virtuálne zariadenie – fyzické vstupy má KLÍČ výhradne
        if let Some(e) = rel.strip_prefix("input/")
            && !vstupy.is_empty()
            && !vstupy.iter().any(|v| v == e)
        {
            continue;
        }
        let Ok(m) = fs::symlink_metadata(Path::new("/dev").join(&rel)) else { continue };
        if !m.file_type().is_char_device() {
            continue; // nikdy nie blokové zariadenia
        }
        let ciel = format!("{dev}/{rel}");
        if let Some(p) = Path::new(&ciel).parent() {
            fs::DirBuilder::new().recursive(true).mode(0o755).create(p)?;
        }
        sys::vytvor_zariadenie(&ciel, 0o020000 | rezim, m.rdev())?;
        let g = if skupina == "root" { Some(0) } else { gid_skupiny(group, skupina) };
        chown(&ciel, Some(0), g)?;
        fs::set_permissions(&ciel, fs::Permissions::from_mode(rezim))?;
        pocet += 1;
    }
    for (odkaz, ciel) in [
        ("fd", "/proc/self/fd"),
        ("stdin", "/proc/self/fd/0"),
        ("stdout", "/proc/self/fd/1"),
        ("stderr", "/proc/self/fd/2"),
        ("ptmx", "pts/ptmx"),
    ] {
        symlink(ciel, format!("{dev}/{odkaz}"))?;
    }
    for d in ["pts", "shm"] {
        fs::DirBuilder::new().mode(0o755).create(format!("{dev}/{d}"))?;
    }
    let tty = gid_skupiny(group, "tty").unwrap_or(5);
    sys::pripoj_volby(
        "devpts",
        &format!("{dev}/pts"),
        "devpts",
        sys::MS_NOSUID | sys::MS_NOEXEC,
        Some(&format!("newinstance,ptmxmode=0666,mode=0620,gid={tty}")),
    )?;
    sys::pripoj_volby(
        "tmpfs",
        &format!("{dev}/shm"),
        "tmpfs",
        sys::MS_NOSUID | sys::MS_NODEV,
        Some("mode=1777,size=10%"),
    )?;
    Ok(pocet)
}

/// Čo má jadro pre hybrid (riadok do záznamu): súborové systémy, loop, uinput, radič pamäti cgroup. H173: na konci
/// aj bežiace jadro a čas jeho zostavenia (`uname -r`, `uname -v`) – staré jadro na karte vidno hneď (aktualizácia R264
/// jadro nemení; 01 a 02 S905X3 hlásili 9. 12. `uinput ✗`, hoci jadro z CI ho má).
fn stav_jadra() -> String {
    let fs_jadra = fs::read_to_string("/proc/filesystems").unwrap_or_default();
    let cgroups = fs::read_to_string("/proc/cgroups").unwrap_or_default();
    let cmdline = fs::read_to_string("/proc/cmdline").unwrap_or_default();
    let stav = stav_jadra_z(
        &fs_jadra,
        &cgroups,
        &cmdline,
        Path::new("/dev/loop-control").exists(),
        Path::new("/dev/uinput").exists(),
        pamat_cgroup2(),
    );
    let release = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let version = fs::read_to_string("/proc/sys/kernel/version").unwrap_or_default();
    format!("{stav} · {}", verzia_jadra(&release, &version))
}

/// **H173:** „jadro 6.18.64-sklenik zostavené 9. 12. 2026 05:42 UTC“ (`uname -r`, čas z `uname -v`); bez času
/// zostavenia len vydanie.
fn verzia_jadra(release: &str, version: &str) -> String {
    let release = release.trim();
    let release = if release.is_empty() { "?" } else { release };
    match cas_zostavenia_jadra(version) {
        Some(c) => format!("jadro {release} zostavené {c}"),
        None => format!("jadro {release}"),
    }
}

/// **H173:** čas zostavenia z `uname -v` (`#1 SMP PREEMPT Tue Dec  9 05:42:00 UTC 2026` – výstup `date` pri
/// zostavení) → „9. 12. 2026 05:42 UTC“ (dátum ako všade v ORCHIDEI); iný tvar → `None`.
fn cas_zostavenia_jadra(v: &str) -> Option<String> {
    const MESIACE: [&str; 12] =
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let t: Vec<&str> = v.split_whitespace().collect();
    let i = t.iter().position(|x| MESIACE.contains(x))?;
    let mesiac = MESIACE.iter().position(|m| *m == t[i])? + 1;
    let den: u32 = t.get(i + 1)?.parse().ok().filter(|d| (1..=31).contains(d))?;
    let (h, zvysok) = t.get(i + 2)?.split_once(':')?;
    let m = zvysok.split(':').next()?;
    if h.len() != 2 || m.len() != 2 || !h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let rok = t[i + 3..].iter().find_map(|x| x.parse::<u32>().ok().filter(|r| (2000..3000).contains(r)))?;
    let pasmo = t
        .get(i + 3)
        .filter(|x| x.len() <= 5 && x.bytes().all(|b| b.is_ascii_uppercase()))
        .map_or(String::new(), |p| format!(" {p}"));
    Some(format!("{den}. {mesiac}. {rok} {h}:{m}{pasmo}"))
}

/// Radič pamäti v cgroup v2 (ten používa hybrid, R403): `memory` v `cgroup.controllers` koreňa. Od jadra 6.11
/// `/proc/cgroups` ukazuje len radiče pre cgroup v1 – bez `CONFIG_MEMCG_V1` tam pamäť vôbec nie je, hoci v2 ju má
/// (03 RPi 3 B+ kovový chladič 29. 11. 2026: „✗ (nie je)“ pri `cgroup_enable=memory`). KLÍČ cgroup v2 inak
/// nepripája – na chvíľu ho pripojí len na čítanie. `None` = cgroup v2 nie je.
fn pamat_cgroup2() -> Option<bool> {
    let citaj = |koren: &str| {
        fs::read_to_string(format!("{koren}/cgroup.controllers"))
            .ok()
            .map(|t| t.split_whitespace().any(|r| r == "memory"))
    };
    if let Some(b) = citaj("/sys/fs/cgroup") {
        return Some(b);
    }
    let bod = "/run/sklenik/cgroup-stav";
    fs::create_dir_all(bod).ok()?;
    let v = sys::pripoj_volby(
        "cgroup2",
        bod,
        "cgroup2",
        sys::MS_RDONLY | sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC,
        None,
    )
    .ok()
    .and_then(|_| {
        let v = citaj(bod);
        if sys::odpoj_s(bod, false).is_err() {
            let _ = sys::odpoj_s(bod, true);
        }
        v
    });
    let _ = fs::remove_dir(bod);
    v
}

fn stav_jadra_z(
    fs_jadra: &str,
    cgroups: &str,
    cmdline: &str,
    loop_ok: bool,
    uinput: bool,
    pamat_v2: Option<bool>,
) -> String {
    let ma = |t: &str| fs_jadra.lines().any(|r| r.split_whitespace().last() == Some(t));
    // cgroup v2 rozhoduje; inak /proc/cgroups (jadrá pred 6.11): „memory <hierarchia> <počet> <zapnutý>“
    let pamat = pamat_v2.or_else(|| {
        cgroups
            .lines()
            .find(|r| r.split_whitespace().next() == Some("memory"))
            .and_then(|r| r.split_whitespace().nth(3))
            .map(|z| z == "1")
    });
    let z = |b: bool| if b { "✓" } else { "✗" };
    format!(
        "hybrid – jadro: squashfs {} overlay {} ext4 {} loop {} uinput {} pamäť cgroup {}{}",
        z(ma("squashfs")),
        z(ma("overlay")),
        z(ma("ext4")),
        z(loop_ok),
        z(uinput),
        match pamat {
            Some(true) => "✓",
            Some(false) => "✗ (vypnutý)",
            None => "✗ (nie je)",
        },
        if cmdline.contains("cgroup_enable=memory") {
            " · cmdline cgroup_enable=memory (karta 2ddf4df+)"
        } else {
            ""
        }
    )
}

/// Bitová maska zo sysfs (`capabilities/key`: šestnástkové slová od najvyššieho, oddelené medzerou; slovo má šírku
/// `long` jadra) → je bit `cislo` nastavený?
fn bit_masky(maska: &str, sirka_slova: u32, cislo: u32) -> bool {
    let slova: Vec<&str> = maska.split_whitespace().collect();
    let (index, bit) = ((cislo / sirka_slova) as usize, cislo % sirka_slova);
    slova.len() > index
        && u64::from_str_radix(slova[slova.len() - 1 - index], 16).is_ok_and(|w| w >> bit & 1 == 1)
}

/// Vlastnosti udev vstupného zariadenia podľa jeho schopností (ako `input_id` systemd-udevd, len to, čo potrebuje
/// libinput): klávesnica = klávesy ESC … D (kódy 1–31), myš = relatívny pohyb X, Y a ľavé tlačidlo, ostatné
/// s klávesmi (diaľkový ovládač IR, CEC cez uinput) = klávesy. `None` = libinput ho nemá brať.
fn udev_vlastnosti(ev: &str, key: &str, rel: &str, sirka: u32) -> Option<Vec<&'static str>> {
    const EV_REL: u32 = 2;
    const BTN_LEFT: u32 = 0x110;
    const EV_KEY: u32 = 1;
    let ma_kluce = bit_masky(ev, sirka, EV_KEY);
    // R412: aj diaľkový ovládač (IR cez rc-core) so šípkami a Enter/OK je pre libinput klávesnica – inak by ho
    // Weston možno nevzal (udev ho označí len ID_INPUT_KEY)
    let sipky = [103, 105, 106, 108].iter().all(|&k| bit_masky(key, sirka, k));
    let potvrdenie = bit_masky(key, sirka, 28) || bit_masky(key, sirka, 352);
    let klavesnica = ma_kluce && ((1..32).all(|k| bit_masky(key, sirka, k)) || (sipky && potvrdenie));
    let mys = bit_masky(ev, sirka, EV_REL)
        && bit_masky(rel, sirka, 0)
        && bit_masky(rel, sirka, 1)
        && bit_masky(key, sirka, BTN_LEFT);
    let kluce = ma_kluce && (1..0x100).any(|k| bit_masky(key, sirka, k));
    let mut v = vec!["ID_INPUT"];
    if klavesnica {
        v.push("ID_INPUT_KEYBOARD");
    }
    if kluce {
        v.push("ID_INPUT_KEY");
    }
    if mys {
        v.push("ID_INPUT_MOUSE");
    }
    (v.len() > 1).then_some(v)
}

/// Databáza udev pre vstupy hybridu (F4 – ORCHIDEA OS nemá démona udev, libinput však berie len zariadenia
/// s `ID_INPUT`): pre každé `input/event*` v /dev hybridu súbor `c<hlavné>:<vedľajšie>` s vlastnosťami. Vráti
/// zapísané vstupy pre záznam.
fn zapis_udev_databazu(priecinok: &str, len: &[String]) -> Vec<(String, String)> {
    let mut zapisane = Vec::new();
    let Ok(it) = fs::read_dir("/sys/class/input") else { return zapisane };
    let mut mena: Vec<String> = it.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    mena.sort();
    for meno in mena.into_iter().filter(|m| m.starts_with("event") && (len.is_empty() || len.contains(m))) {
        let z = Path::new("/sys/class/input").join(&meno);
        let citaj = |s: &str| fs::read_to_string(z.join(s)).unwrap_or_default();
        let cislo = citaj("dev").trim().to_string();
        let (ev, key, rel) = (
            citaj("device/capabilities/ev"),
            citaj("device/capabilities/key"),
            citaj("device/capabilities/rel"),
        );
        let Some(vlastnosti) = udev_vlastnosti(&ev, &key, &rel, usize::BITS) else { continue };
        if cislo.split_once(':').is_none() || fs::create_dir_all(priecinok).is_err() {
            continue;
        }
        let mut t = String::from("I:1\n");
        for v in &vlastnosti {
            t.push_str(&format!("E:{v}=1\n"));
        }
        t.push_str("V:1\n");
        if fs::write(format!("{priecinok}/c{cislo}"), t).is_ok() {
            zapisane.push((meno, vlastnosti[1..].join("+")));
        }
    }
    zapisane
}

/// Pripojené konektory DRM (`card0-HDMI-A-1` → `HDMI-A-1`).
fn pripojene_konektory() -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let meno = e.file_name().to_string_lossy().into_owned();
            let konektor = meno.split_once('-').filter(|(k, _)| k.starts_with("card"))?.1.to_string();
            let stav = fs::read_to_string(e.path().join("status")).ok()?;
            (stav.trim() == "connected").then_some(konektor)
        })
        .collect();
    v.sort();
    v
}

/// weston.ini (R406): bez uspávania, bez povinného vstupu (krabička na falošnom monitore nemá klávesnicu),
/// výstup v danom režime na každom pripojenom konektore.
fn weston_ini(konektory: &[String], sirka: u32, vyska: u32) -> String {
    let mut t = String::from("[core]\nidle-time=0\nrequire-input=false\n");
    for k in konektory {
        t.push_str(&format!("\n[output]\nname={k}\nmode={sirka}x{vyska}\n"));
    }
    t
}

fn celkova_pamat_kb() -> Option<u64> {
    let t = fs::read_to_string("/proc/meminfo").ok()?;
    pamat_z_meminfo(&t)
}

fn pamat_z_meminfo(t: &str) -> Option<u64> {
    t.lines().find_map(|r| r.strip_prefix("MemTotal:")?.trim().strip_suffix("kB")?.trim().parse().ok())
}

/// R403: (memory.high, memory.max) v bajtoch – 80 % a 90 % pamäte (hypotéza, F7).
fn limity_pamate(pamat_kb: u64) -> (u64, u64) {
    let b = pamat_kb * 1024;
    (b / 10 * 8, b / 10 * 9)
}

/// cgroup v2 hybridu (R403). `None` = cgroup nie je k dispozícii (hybrid beží aj tak, s upozornením).
fn priprav_cgroup(pamat_kb: u64) -> Option<String> {
    let mut koren = "/sys/fs/cgroup".to_string();
    if !Path::new(&koren).join("cgroup.controllers").exists() {
        koren = format!("{ZAKLAD}/cg");
        let _ = fs::create_dir_all(&koren);
        if let Err(e) = sys::pripoj_volby(
            "cgroup2",
            &koren,
            "cgroup2",
            sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC,
            None,
        ) {
            posli(&Sprava::Pozor(format!("cgroup v2 nie je ({e}) – hybrid bez limitu pamäti")));
            return None;
        }
    }
    let c = format!("{koren}/{CGROUP}");
    let _ = fs::remove_dir(&c); // prázdna zo zrušeného behu
    if let Err(e) = fs::create_dir(&c) {
        posli(&Sprava::Pozor(format!("cgroup {CGROUP} sa nedá vytvoriť ({e}) – hybrid bez limitu pamäti")));
        return None;
    }
    let radice = fs::read_to_string(format!("{koren}/cgroup.subtree_control")).unwrap_or_default();
    if !radice.split_whitespace().any(|r| r == "memory")
        && let Err(e) = fs::write(format!("{koren}/cgroup.subtree_control"), "+memory")
    {
        let dostupne = fs::read_to_string(format!("{koren}/cgroup.controllers")).unwrap_or_default();
        posli(&Sprava::Pozor(format!(
            "radič pamäti cgroup sa nedá zapnúť ({e}; dostupné: {}) – hybrid bez limitu pamäti",
            dostupne.trim()
        )));
        return Some(c);
    }
    let (high, max) = limity_pamate(pamat_kb);
    for (subor, hodnota) in
        [("memory.high", high.to_string()), ("memory.max", max.to_string()), ("memory.oom.group", "1".into())]
    {
        if let Err(e) = fs::write(format!("{c}/{subor}"), &hodnota) {
            posli(&Sprava::Pozor(format!("cgroup {subor}: {e}")));
        }
    }
    posli(&Sprava::Krok(format!(
        "cgroup {CGROUP}: memory.high {} MB, memory.max {} MB",
        high / (1024 * 1024),
        max / (1024 * 1024)
    )));
    Some(c)
}

/// Najviac použitej pamäti a zásahy pri nedostatku pamäti (`None` bez radiča pamäti).
fn pamat_cgroup(c: &str) -> Option<Sprava> {
    let najviac = fs::read_to_string(format!("{c}/memory.peak")).ok()?.trim().parse().ok()?;
    let udalosti = fs::read_to_string(format!("{c}/memory.events")).unwrap_or_default();
    let oom = udalosti.lines().find_map(|r| r.strip_prefix("oom_kill ")?.trim().parse().ok()).unwrap_or(0);
    Some(Sprava::Pamat { najviac, oom })
}

fn zmaz_cgroup(c: &str) {
    // procesy sú preč (relácia bola v priestore PID procesom 1), jadro však cgroup uvoľňuje s malým oneskorením
    for _ in 0..40 {
        if fs::remove_dir(c).is_ok() || !Path::new(c).exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    posli(&Sprava::Pozor(format!("cgroup {CGROUP} sa nepodarilo zmazať")));
}

/// Heslo zväzku kľúčov zariadenia (R405): náhodné pri prvom štarte, v dátovom obraze mimo domova (root, 0600).
fn heslo_zvazku(subor: &Path) -> io::Result<String> {
    if let Ok(h) = fs::read_to_string(subor) {
        let h = h.trim();
        if h.len() >= 32 {
            return Ok(h.to_string());
        }
    }
    let h = nahodne_hex(32)?;
    let mut f = OpenOptions::new().write(true).create(true).truncate(true).open(subor)?;
    f.set_permissions(fs::Permissions::from_mode(0o600))?;
    f.write_all(h.as_bytes())?;
    f.sync_all()?;
    Ok(h)
}

fn nahodne_hex(bajtov: usize) -> io::Result<String> {
    let mut b = vec![0u8; bajtov];
    File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// Body pripojenia pod `predpona` v poradí pripojenia (/proc/self/mountinfo, pole 5, s escape `\040` …).
fn body_pod(mountinfo: &str, predpona: &str) -> Vec<String> {
    mountinfo
        .lines()
        .filter_map(|r| r.split(' ').nth(4))
        .map(odescapuj)
        .filter(|b| b == predpona || b.starts_with(&format!("{predpona}/")))
        .collect()
}

fn odescapuj(t: &str) -> String {
    let b = t.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() && b[i + 1..i + 4].iter().all(|c| (b'0'..=b'7').contains(c)) {
            v.push((b[i + 1] - b'0') * 64 + (b[i + 2] - b'0') * 8 + (b[i + 3] - b'0'));
            i += 4;
        } else {
            v.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&v).into_owned()
}

/// Odpojí všetko pod `predpona` v opačnom poradí pripojenia; vráti upozornenia.
fn odpoj_pod(predpona: &str) -> Vec<String> {
    let mut pozor = Vec::new();
    let body = body_pod(&fs::read_to_string("/proc/self/mountinfo").unwrap_or_default(), predpona);
    for b in body.iter().rev() {
        if let Err(e) = sys::odpoj_s(b, false)
            && sys::odpoj_s(b, true).is_err()
        {
            pozor.push(format!("odpojenie {b}: {e}"));
        }
    }
    pozor
}

/// Sprostredkovateľ DNS hybridu (R404) – vlákno pomocníka; počty pre súkromný záznam.
#[derive(Debug)]
struct Dns {
    zablokovane: Arc<AtomicU64>,
    preposlane: Arc<AtomicU64>,
    bez_odpovede: Arc<AtomicU64>,
}

impl Dns {
    fn spusti() -> io::Result<Dns> {
        use orchidea_siet::dns::BLOKOVANE_HLASENIA;
        use orchidea_siet::dns_sprostredkovatel::{Sprostredkovatel, Udalost};
        let horne = horne_servery(&fs::read_to_string("/etc/resolv.conf").unwrap_or_default());
        let adresa: SocketAddr = ADRESA_DNS.parse().map_err(|_| neplatne("adresa DNS"))?;
        let s = Sprostredkovatel::novy(adresa, horne.clone(), BLOKOVANE_HLASENIA).map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("sprostredkovateľ DNS {ADRESA_DNS} sa nespustil ({e}) – bez neho nič"),
            )
        })?;
        if horne.is_empty() {
            posli(&Sprava::Pozor("bez horného servera DNS (z DHCP) – preklad mien nebude fungovať".into()));
        }
        posli(&Sprava::Krok(format!(
            "sprostredkovateľ DNS {ADRESA_DNS} (horných serverov {}, blokované: {})",
            horne.len(),
            BLOKOVANE_HLASENIA.join(", ")
        )));
        let d = Dns { zablokovane: Arc::default(), preposlane: Arc::default(), bez_odpovede: Arc::default() };
        let (z, p, b) = (d.zablokovane.clone(), d.preposlane.clone(), d.bez_odpovede.clone());
        std::thread::Builder::new().name("hybrid-dns".into()).spawn(move || {
            loop {
                match s.obsluz_jednu() {
                    Ok(Udalost::Zablokovane(meno)) => {
                        z.fetch_add(1, Ordering::Relaxed);
                        posli(&Sprava::ZablokovaneDns(meno));
                    }
                    Ok(Udalost::Preposlane(_)) => {
                        p.fetch_add(1, Ordering::Relaxed);
                    }
                    Ok(Udalost::BezOdpovede(_)) => {
                        b.fetch_add(1, Ordering::Relaxed);
                    }
                    Ok(Udalost::ZlaOtazka) => {}
                    Err(_) => std::thread::sleep(Duration::from_millis(100)),
                }
            }
        })?;
        Ok(d)
    }

    fn sucty(&self) -> Sprava {
        Sprava::Dns {
            zablokovane: self.zablokovane.load(Ordering::Relaxed),
            preposlane: self.preposlane.load(Ordering::Relaxed),
            bez_odpovede: self.bez_odpovede.load(Ordering::Relaxed),
        }
    }
}

/// Horné servery DNS zo `/etc/resolv.conf` správcu systému (z DHCP) – bez vlastnej adresy 127.0.0.1 (slučka).
fn horne_servery(resolv: &str) -> Vec<SocketAddr> {
    resolv
        .lines()
        .filter_map(|r| r.trim().strip_prefix("nameserver"))
        .filter_map(|a| a.trim().parse::<IpAddr>().ok())
        .filter(|a| a.to_string() != "127.0.0.1" && !a.is_unspecified())
        .map(|a| SocketAddr::new(a, 53))
        .collect()
}

// ---------------------------------------------------------------------------------------------------------------
// Relácia: proces 1 nového priestoru PID – chroot, uid 1000, D-Bus, zväzok kľúčov, Weston, aplikácia
// ---------------------------------------------------------------------------------------------------------------

/// `klic --hybrid-relacia` – spúšťa ju len pomocník.
pub fn relacia() -> i32 {
    let vysledok = (|| -> io::Result<i32> {
        let mut vstup = File::from(io::stdin().as_fd().try_clone_to_owned()?);
        let text = precitaj_nastavenie(&mut vstup)?;
        beh_relacie(&riadky_z_textu(&text), vstup)
    })();
    match vysledok {
        Ok(kod) => kod,
        Err(e) => {
            posli(&Sprava::Pozor(format!("relácia: {e}")));
            posli(&Sprava::Aplikacia { kod: -1, poziadane: false });
            1
        }
    }
}

fn hodnota<'a>(r: &'a [(String, String)], k: &str) -> Option<&'a str> {
    r.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
}

fn hodnoty<'a>(r: &'a [(String, String)], k: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    r.iter().filter(move |(a, _)| a == k).map(|(_, v)| v.as_str())
}

/// Surový stav `waitpid` → kód ukončenia (signál = 128 + číslo).
fn kod_ukoncenia(stav: i32) -> i32 {
    let signal = stav & 0x7f;
    if signal == 0 {
        (stav >> 8) & 0xff
    } else if signal != 0x7f {
        128 + signal
    } else {
        -1
    }
}

fn beh_relacie(r: &[(String, String)], vstup: File) -> io::Result<i32> {
    let koren = hodnota(r, "koren").ok_or_else(|| neplatne("chýba koreň"))?.to_string();
    // ako prvé (ešte root): do cgroup hybridu – všetky ďalšie procesy budú v nej
    if let Some(c) = hodnota(r, "cgroup")
        && let Err(e) = fs::write(format!("{c}/cgroup.procs"), "0")
    {
        posli(&Sprava::Pozor(format!("presun do cgroup: {e}")));
    }
    // R418: vlastný priestor pripojení relácie (kópia priestoru pomocníka) a koreň hybridu presunutý na „/“
    // (`mount --move` + chroot „.“ ako switch_root) – nie len chroot: v chroote jadro nedovolí nový menný priestor
    // používateľa (EPERM) a sandbox Chromia/Electronu (IPTVnator, F6) by nefungoval. Pomocník svoje pripojenia
    // nevidí zmenené a upratuje ich vo svojom priestore; priestor relácie zanikne s jej posledným procesom.
    sys::oddel_priestory(sys::CLONE_NEWNS)?;
    sys::pripoj_volby("none", "/", "", sys::MS_REC | sys::MS_PRIVATE, None)?;
    sys::pripoj_volby(
        "proc",
        &format!("{koren}/proc"),
        "proc",
        sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC,
        None,
    )?;
    std::env::set_current_dir(&koren)?;
    sys::pripoj_volby(&koren, "/", "", sys::MS_MOVE, None)?;
    std::os::unix::fs::chroot(".")?;
    std::env::set_current_dir("/")?;
    let gid: u32 = hodnota(r, "gid").and_then(|g| g.parse().ok()).unwrap_or(UID);
    let skupiny: Vec<u32> = hodnoty(r, "skupina").filter_map(|s| s.parse().ok()).collect();
    sys::zniz_prava(UID, gid, &skupiny)?;
    let zaznam = hodnota(r, "zaznam") == Some("1");
    let obrazovka = hodnota(r, "obrazovka")
        .and_then(Obrazovka::z_textu)
        .unwrap_or(Obrazovka::Drm { sirka: 1920, vyska: 1080 });
    let program: Vec<&str> = hodnoty(r, "program").collect();
    let heslo = hodnota(r, "heslo").unwrap_or("").to_string();
    fs::DirBuilder::new().mode(0o700).create(PRIECINOK_APLIKACIE)?;

    let mut env: Vec<(String, String)> = vec![
        ("PATH".into(), "/usr/local/bin:/usr/bin:/bin".into()),
        ("HOME".into(), DOMOV.into()),
        ("USER".into(), POUZIVATEL.into()),
        ("LOGNAME".into(), POUZIVATEL.into()),
        ("LANG".into(), hodnota(r, "jazyk").unwrap_or("C.UTF-8").into()),
        ("XDG_RUNTIME_DIR".into(), BEH.into()),
        ("XDG_SESSION_TYPE".into(), "wayland".into()),
        ("WAYLAND_DISPLAY".into(), WAYLAND.into()),
        ("DBUS_SESSION_BUS_ADDRESS".into(), format!("unix:path={BEH}/bus")),
        ("GDK_BACKEND".into(), "wayland".into()),
        ("NO_AT_BRIDGE".into(), "1".into()),
        ("GSETTINGS_BACKEND".into(), "memory".into()),
    ];
    if matches!(obrazovka, Obrazovka::Drm { .. }) {
        // hypotéza 3.3: libseat bez správcu sedenia – Weston otvorí zariadenia sám (skupiny video, input)
        env.push(("LIBSEAT_BACKEND".into(), "noop".into()));
    }
    for p in hodnoty(r, "env") {
        if let Some((k, v)) = p.split_once('=') {
            env.retain(|(a, _)| a != k);
            env.push((k.into(), v.into()));
        }
    }
    // výstup procesu: CI → chybový výstup; krabička → súbor v tmpfs (zahodí sa, R405); nikdy nie rúra správ
    let zaznam_do = |meno: &str| -> io::Result<(Stdio, Stdio)> {
        let f = if zaznam {
            File::from(io::stderr().as_fd().try_clone_to_owned()?)
        } else {
            File::create(format!("{BEH}/{meno}.log"))?
        };
        Ok((Stdio::from(f.try_clone()?), Stdio::from(f)))
    };
    let spusti = |prog: &str, argumenty: &[&str], meno: &str| -> io::Result<Child> {
        let (von, chyby) = zaznam_do(meno)?;
        Command::new(prog)
            .args(argumenty)
            .env_clear()
            .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .current_dir(DOMOV)
            .stdin(Stdio::null())
            .stdout(von)
            .stderr(chyby)
            .spawn()
            .map_err(|e| io::Error::new(e.kind(), format!("{prog}: {e}")))
    };

    let bus = format!("--address=unix:path={BEH}/bus");
    let dbus = spusti("/usr/bin/dbus-daemon", &["--session", "--nofork", "--nopidfile", &bus], "dbus")?;
    if pockaj_na(&format!("{BEH}/bus"), Duration::from_secs(10)) {
        posli(&Sprava::Krok("D-Bus relácie pripravený".into()));
    } else {
        posli(&Sprava::Pozor("D-Bus relácie sa nespustil".into()));
    }
    let mut zvazok = Command::new("/usr/bin/gnome-keyring-daemon")
        .args(["--foreground", "--components=secrets", "--unlock"])
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .current_dir(DOMOV)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(zaznam_do("keyring")?.1)
        .spawn()
        .map_err(|e| io::Error::new(e.kind(), format!("gnome-keyring-daemon: {e}")))?;
    if let Some(mut s) = zvazok.stdin.take() {
        let _ = s.write_all(heslo.as_bytes()); // zatvorením vstupu je heslo celé
    }
    if pockaj_na(&format!("{BEH}/keyring/control"), Duration::from_secs(5)) {
        posli(&Sprava::Krok("zväzok kľúčov (Secret Service) pripravený".into()));
    } else {
        posli(&Sprava::Pozor("zväzok kľúčov sa nespustil – prihlásenia aplikácie sa neuložia".into()));
    }

    let mut weston_arg: Vec<String> = vec![
        "--shell=kiosk".into(),
        format!("--socket={WAYLAND}"),
        "--idle-time=0".into(),
        format!("--log={BEH}/weston.log"),
    ];
    match obrazovka {
        Obrazovka::Drm { .. } => {
            weston_arg.push("--backend=drm".into());
            weston_arg.push(format!("--config={BEH}/weston.ini"));
        }
        Obrazovka::BezObrazovky { sirka, vyska } => {
            weston_arg.extend(["--backend=headless".into(), "--renderer=gl".into(), "--no-config".into()]);
            weston_arg.extend([format!("--width={sirka}"), format!("--height={vyska}")]);
        }
    }
    // F7 (b): ďalšie argumenty (skúška DRM vo virtuálnej obrazovke vkms v CI) – len voľby začínajúce „--“
    weston_arg.extend(hodnoty(r, "weston").filter(|w| w.starts_with("--")).map(str::to_string));
    let weston_arg: Vec<&str> = weston_arg.iter().map(String::as_str).collect();
    let weston = spusti("/usr/bin/weston", &weston_arg, "weston-vystup")?;
    if !pockaj_na(&format!("{BEH}/{WAYLAND}"), Duration::from_secs(20)) {
        posli(&Sprava::Pozor(format!("Weston nenabehol: {}", koniec_zaznamu(&format!("{BEH}/weston.log")))));
        let _ = sys::posli_signal(-1, sys::SIGKILL);
        posli(&Sprava::Aplikacia { kod: -1, poziadane: false });
        return Ok(1);
    }
    posli(&Sprava::Krok("Weston v režime kiosku pripravený".into()));
    // F7 (f): čím kreslí Weston (vc4/v3d/panfrost alebo softvér llvmpipe) – z jeho záznamu, nie súkromné
    posli(&Sprava::Krok(format!(
        "Weston kreslí: {}",
        vykreslovac_westonu(&fs::read_to_string(format!("{BEH}/weston.log")).unwrap_or_default())
    )));

    let (prvy, ostatne) = program.split_first().ok_or_else(|| neplatne("chýba program"))?;
    let (von, chyby) = zaznam_do("aplikacia")?;
    let aplikacia = Command::new(prvy)
        .args(ostatne)
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .current_dir(PRIECINOK_APLIKACIE)
        .stdin(Stdio::null())
        .stdout(von)
        .stderr(chyby)
        .spawn();
    let aplikacia = match aplikacia {
        Ok(a) => a.id() as i32,
        Err(e) => {
            // cesta programu sa nepíše – súkromné aplikácie sa nikde nemenujú
            posli(&Sprava::Pozor(format!("aplikácia sa nespustila: {e}")));
            ukonci_vsetko();
            posli(&Sprava::Aplikacia { kod: 127, poziadane: false });
            return Ok(127);
        }
    };
    posli(&Sprava::Bezi);
    // F7 (i), (1): dozor aplikácie – dekodér videa a „aplikácia nereaguje“ (len riadky do záznamu)
    let vlastne = vec![std::process::id() as i32, dbus.id() as i32, zvazok.id() as i32, weston.id() as i32];
    let _ = std::thread::Builder::new()
        .name("hybrid-dozor".into())
        .spawn(move || dozor_aplikacie(aplikacia, &vlastne));
    // F7 (f): po 20 s – má aplikácia otvorené GPU (renderD/card)? Bez neho kreslí softvérovo (hypotéza: llvmpipe)
    let _ = std::thread::Builder::new().name("hybrid-gpu".into()).spawn(move || {
        std::thread::sleep(Duration::from_secs(20));
        let fd: Vec<String> = fs::read_dir(format!("/proc/{aplikacia}/fd"))
            .map(|d| {
                d.flatten()
                    .filter_map(|e| fs::read_link(e.path()).ok())
                    .map(|c| c.display().to_string())
                    .collect()
            })
            .unwrap_or_default();
        match gpu_v_deskriptoroch(&fd) {
            Some(z) => posli(&Sprava::Krok(format!("aplikácia po 20 s kreslí cez GPU ({z} otvorené)"))),
            None if !fd.is_empty() => posli(&Sprava::Pozor(
                "aplikácia po 20 s nemá otvorené GPU – kreslí softvérovo (hypotéza: llvmpipe)".into(),
            )),
            None => {} // aplikácia už nebeží
        }
    });

    // žiadosť o koniec (alebo zánik pomocníka = koniec vstupu) → SIGTERM aplikácii, po 5 s SIGKILL všetkým
    let poziadane = Arc::new(AtomicBool::new(false));
    let p = poziadane.clone();
    let mut vstup = vstup;
    std::thread::Builder::new().name("hybrid-riadenie".into()).spawn(move || {
        let mut b = [0u8; 64];
        let _ = vstup.read(&mut b);
        p.store(true, Ordering::SeqCst);
        let _ = sys::posli_signal(aplikacia, sys::SIGTERM);
        std::thread::sleep(CAS_NA_UKONCENIE);
        let _ = sys::posli_signal(-1, sys::SIGKILL);
    })?;
    let (dbus, weston) = (dbus.id() as i32, weston.id() as i32);
    let kod = loop {
        match sys::cakaj_na_potomka(true) {
            Ok(Some((pid, stav))) if pid == aplikacia => break kod_ukoncenia(stav),
            Ok(Some((pid, stav))) if pid == weston && !poziadane.load(Ordering::SeqCst) => {
                // F7 30. 11.: Weston skončil po kliknutí myšou a weston.log nič nepovedal – stav z waitpid (kód
                // alebo signál) a aj koniec jeho výstupu (sem píše knižnica C a obsluha pádu)
                // F7 (h) 2. 12.: koniec záznamu bol len zoznam schopností – z celého záznamu riadky o chybách
                // (assert, abort, signál, error …) a čas posledného zápisu, z výstupu aj posledné riadky
                let citaj = |m: &str| {
                    fs::read(format!("{BEH}/{m}")).map(|b| String::from_utf8_lossy(&b).into_owned())
                };
                posli(&Sprava::Pozor(format!(
                    "Weston skončil {}: záznam: {} · výstup: {}",
                    popis_stavu(stav),
                    vyber_zo_zaznamu(&citaj("weston.log").unwrap_or_default(), 3),
                    vyber_zo_zaznamu(&citaj("weston-vystup.log").unwrap_or_default(), 10)
                )));
                let _ = sys::posli_signal(aplikacia, sys::SIGTERM);
            }
            Ok(Some((pid, stav))) if pid == dbus && !poziadane.load(Ordering::SeqCst) => {
                posli(&Sprava::Pozor(format!("D-Bus relácie skončil {}", popis_stavu(stav))))
            }
            Ok(_) => {}
            Err(_) => break -1,
        }
    };
    posli(&Sprava::Aplikacia { kod, poziadane: poziadane.load(Ordering::SeqCst) });
    ukonci_vsetko();
    Ok(if kod < 0 { 1 } else { kod.min(255) })
}

/// F7 (i): dozor – krok, okno „nereaguje“, čas na odozvu po stlačení, hranica práce procesora, „znova pracuje“.
const DOZOR_KROK: Duration = Duration::from_secs(5);
const NEREAGUJE_PO: Duration = Duration::from_secs(60);
const ODOZVA: Duration = Duration::from_secs(5);
const NEREAGUJE_MS: u64 = 30;
const ZNOVA_PRACUJE_NS: u64 = 200_000_000;

/// Záznam dozoru: čas, čas procesora procesov aplikácie (ns) a stlačenia tlačidiel od predošlého záznamu.
type ZaznamDozoru = (Instant, u64, u32);

/// F7 (i), (1) 2. 12.: dozor aplikácie každých 5 s (len čítanie /proc – chladný systém):
/// - **dekodér videa** – aplikácia otvorila `/dev/video*` → prehrávač dekóduje hardvérom (mpv aplikácie nič
///   nevypisuje – libmpv má predvolene `terminal=no`, preto riadok „prehrávač mpv: hwdec“ 1. 12. chýbal);
/// - **„aplikácia nereaguje“** – po stlačení tlačidla 60 s takmer bez práce procesora (zamrznutie 1. 12. 22:00 na 03:
///   vyťaženie 0 %). Len riadok do záznamu, nič sa neukončuje. Bez stlačení sa nehlási nič (aplikácia v pokoji).
fn dozor_aplikacie(aplikacia: i32, vlastne: &[i32]) {
    // vstupy hybridu (s R423 len virtuálne zariadenie) – len čítanie bez výhradnosti, Weston ich dostane tiež
    let mut vstupy: Vec<File> = fs::read_dir("/dev/input")
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("event"))
                .filter_map(|e| OpenOptions::new().read(true).custom_flags(0o4000).open(e.path()).ok())
                .collect()
        })
        .unwrap_or_default();
    let mut okno: std::collections::VecDeque<ZaznamDozoru> = std::collections::VecDeque::new();
    let mut dekodery = std::collections::BTreeSet::new();
    let mut nereaguje_od: Option<Instant> = None;
    let mut buf = vec![0u8; UDALOST_B * 64];
    loop {
        std::thread::sleep(DOZOR_KROK);
        if !Path::new(&format!("/proc/{aplikacia}")).exists() {
            return;
        }
        let teraz = Instant::now();
        let procesy = procesy_aplikacie(vlastne);
        let cpu: u64 = procesy.iter().map(|p| cas_procesora_ns(*p)).sum();
        let stlacenia: u32 = vstupy.iter_mut().map(|f| stlacenia_v(f, &mut buf)).sum();
        for v in procesy.iter().flat_map(|p| dekodery_procesu(*p)) {
            if !dekodery.insert(v.clone()) {
                continue;
            }
            if let Some(pcm) = v.strip_prefix("snd/") {
                // 2. 12.: zvuk do karty (pcmCxDyp) – prehrávač naozaj hrá, nie virtuálny zvuk
                let karta = pcm.strip_prefix("pcmC").and_then(|x| x.split('D').next()).unwrap_or("?");
                let meno = fs::read_to_string(format!("/proc/asound/card{karta}/id"))
                    .map(|m| format!(" ({})", m.trim()))
                    .unwrap_or_default();
                posli(&Sprava::Krok(format!(
                    "aplikácia otvorila zvuk {pcm}{meno} – zvuk ide do zvukovej karty"
                )));
                continue;
            }
            let meno = fs::read_to_string(format!("/sys/class/video4linux/{v}/name"))
                .map(|m| format!(" ({})", m.trim()))
                .unwrap_or_default();
            posli(&Sprava::Krok(format!(
                "aplikácia otvorila dekodér videa {v}{meno} – prehrávač dekóduje hardvérom"
            )));
        }
        let predosly = okno.back().map(|z| z.1);
        okno.push_back((teraz, cpu, stlacenia));
        while okno.get(1).is_some_and(|z| teraz.duration_since(z.0) >= NEREAGUJE_PO) {
            okno.pop_front();
        }
        match (nereaguje(okno.make_contiguous(), teraz), nereaguje_od) {
            (Some(ms), None) => {
                nereaguje_od = Some(teraz);
                posli(&Sprava::Pozor(format!(
                    "aplikácia nereaguje: po stlačení tlačidla {} s takmer bez práce procesora ({ms} ms) – nič sa \
                     neukončuje; koniec: Domov 3×, Späť súvisle 3 s alebo Ctrl+Alt+Backspace",
                    NEREAGUJE_PO.as_secs()
                )));
            }
            (_, Some(od)) if predosly.is_some_and(|p| cpu.saturating_sub(p) >= ZNOVA_PRACUJE_NS) => {
                nereaguje_od = None;
                posli(&Sprava::Krok(format!(
                    "aplikácia znova pracuje (po {} s)",
                    teraz.duration_since(od).as_secs() + NEREAGUJE_PO.as_secs()
                )));
            }
            _ => {}
        }
    }
}

/// F7 (i): okno dozoru → `Some(ms práce procesora)`, keď v posledných 60 s bolo stlačenie (aspoň 5 s pred koncom
/// okna – aplikácia mala čas odpovedať) a procesy aplikácie spolu pracovali menej ako 30 ms.
fn nereaguje(okno: &[ZaznamDozoru], teraz: Instant) -> Option<u64> {
    let zac = okno.iter().rposition(|z| teraz.duration_since(z.0) >= NEREAGUJE_PO)?;
    let c0 = okno[zac].1;
    let stlacenia: u32 =
        okno[zac + 1..].iter().filter(|z| teraz.duration_since(z.0) >= ODOZVA).map(|z| z.2).sum();
    let ms = okno.last()?.1.saturating_sub(c0) / 1_000_000;
    (stlacenia > 0 && ms < NEREAGUJE_MS).then_some(ms)
}

/// Procesy hybridu okrem relácie, D-Bus, zväzku kľúčov a Westonu – aplikácia a jej podprocesy.
fn procesy_aplikacie(vlastne: &[i32]) -> Vec<i32> {
    fs::read_dir("/proc")
        .map(|d| {
            d.flatten()
                .filter_map(|e| e.file_name().to_str()?.parse::<i32>().ok())
                .filter(|p| !vlastne.contains(p))
                .collect()
        })
        .unwrap_or_default()
}

/// Čas procesora procesu v ns: súčet vlákien zo `schedstat` (presne), inak `utime + stime` zo `stat` (po 10 ms).
fn cas_procesora_ns(pid: i32) -> u64 {
    let vlakna: Vec<u64> = fs::read_dir(format!("/proc/{pid}/task"))
        .map(|d| {
            d.flatten()
                .filter_map(|e| fs::read_to_string(e.path().join("schedstat")).ok())
                .filter_map(|t| t.split_whitespace().next()?.parse().ok())
                .collect()
        })
        .unwrap_or_default();
    if !vlakna.is_empty() {
        return vlakna.iter().sum();
    }
    cas_zo_stat(&fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default())
}

/// `utime + stime` (polia 14 a 15 súboru `/proc/PID/stat`, tiky po 10 ms) v ns; meno procesu môže mať medzery.
fn cas_zo_stat(t: &str) -> u64 {
    let Some((_, zvysok)) = t.rsplit_once(')') else { return 0 };
    let polia: Vec<&str> = zvysok.split_whitespace().collect();
    let tik = |i: usize| polia.get(i).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
    (tik(11) + tik(12)) * 10_000_000
}

/// Otvorené uzly V4L2 (`video10` …) a prehrávania zvuku (`snd/pcmC0D0p`) procesu – dekodér videa a zvuk v práci.
fn dekodery_procesu(pid: i32) -> Vec<String> {
    fs::read_dir(format!("/proc/{pid}/fd"))
        .map(|d| {
            d.flatten()
                .filter_map(|e| fs::read_link(e.path()).ok())
                .filter_map(|c| c.to_str()?.strip_prefix("/dev/").map(str::to_string))
                .filter(|m| je_sledovane_zariadenie(m))
                .collect()
        })
        .unwrap_or_default()
}

/// `videoN` (V4L2) alebo `snd/pcmCxDyp` (prehrávanie zvuku, nie nahrávanie `…c`).
fn je_sledovane_zariadenie(m: &str) -> bool {
    if let Some(c) = m.strip_prefix("video") {
        return !c.is_empty() && c.bytes().all(|b| b.is_ascii_digit());
    }
    m.strip_prefix("snd/pcmC").is_some_and(|x| x.ends_with('p') && x.contains('D'))
}

/// Stlačenia (EV_KEY s hodnotou 1) prečítané zo vstupu bez čakania.
fn stlacenia_v(f: &mut File, buf: &mut [u8]) -> u32 {
    let w = usize::BITS as usize / 8;
    let mut n = 0;
    while let Ok(m) = f.read(buf) {
        if m == 0 {
            break;
        }
        for u in buf[..m - m % UDALOST_B].chunks_exact(UDALOST_B) {
            let typ = u16::from_ne_bytes([u[2 * w], u[2 * w + 1]]);
            let hodnota = i32::from_ne_bytes([u[2 * w + 4], u[2 * w + 5], u[2 * w + 6], u[2 * w + 7]]);
            if typ == EV_KEY && hodnota == 1 {
                n += 1;
            }
        }
    }
    n
}

/// Ostatné procesy hybridu: SIGTERM, najviac 5 s, potom SIGKILL a zozbierať všetko (R407).
fn ukonci_vsetko() {
    let _ = sys::posli_signal(-1, sys::SIGTERM);
    let od = Instant::now();
    loop {
        match sys::cakaj_na_potomka(false) {
            Ok(Some(_)) => continue,
            Ok(None) if od.elapsed() < CAS_NA_UKONCENIE => std::thread::sleep(Duration::from_millis(50)),
            Ok(None) => {
                let _ = sys::posli_signal(-1, sys::SIGKILL);
                while let Ok(Some(_)) = sys::cakaj_na_potomka(true) {}
                return;
            }
            Err(_) => return, // žiadny potomok
        }
    }
}

/// Počká, kým vznikne súbor alebo soket (len pri štarte, krátke kroky).
fn pockaj_na(cesta: &str, najviac: Duration) -> bool {
    let od = Instant::now();
    while od.elapsed() < najviac {
        if Path::new(cesta).exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

fn koniec_zaznamu(cesta: &str) -> String {
    koniec_zaznamu_n(cesta, 6)
}

/// F7 (e): súbor posledného pádu aplikácie v `.orchidea/` dátového obrazu (súkromný, root 0600).
const PAD: &str = "posledny-pad.txt";

/// F7 (e): pri páde aplikácie (kód ≥ 128 = signál) koniec jej výstupu – len do dátového obrazu (mimo domova, root
/// 0600), nikdy do záznamu ani zberaču (R405); A ho prečíta s vlastníkom.
fn zapis_pad(data: &str, kod: i32, vystup: &str) -> io::Result<()> {
    let riadky: Vec<&str> = vystup.lines().collect();
    let koniec = riadky[riadky.len().saturating_sub(40)..].join("\n");
    let cas = cas_zaznamu(
        fs::read_to_string("/proc/uptime").ok().and_then(|t| t.split('.').next()?.parse().ok()),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs()),
    );
    let text = format!(
        "ORCHIDEA hybrid – posledný pád aplikácie (súkromné – len v dátovom obraze)\nčas: {cas}\n\
         ukončenie: kódom {kod} = {}\nposledných 40 riadkov výstupu aplikácie:\n{koniec}\n",
        popis_stavu(kod - 128)
    );
    fs::DirBuilder::new().recursive(true).mode(0o700).create(format!("{data}/.orchidea"))?;
    let mut f = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(format!("{data}/.orchidea/{PAD}"))?;
    f.set_permissions(fs::Permissions::from_mode(0o600))?;
    f.write_all(text.as_bytes())?;
    f.sync_all()
}

/// F7 (f): zvolené hardvérové dekódovanie mpv z výstupu aplikácie – len slovo („v4l2m2m-copy“, „no“), nič iné.
fn hwdec_z_vystupu(t: &str) -> Option<String> {
    let hw = t.rmatch_indices("hardware decoding (").next().and_then(|(i, z)| {
        let zvysok = &t[i + z.len()..];
        let slovo = &zvysok[..zvysok.find(')')?];
        (!slovo.is_empty()
            && slovo.len() <= 32
            && slovo.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        .then(|| slovo.to_string())
    });
    let sw = t.rfind("software decoding");
    match (hw, sw) {
        (Some(h), Some(s)) if t.rfind("hardware decoding (").is_some_and(|i| i > s) => Some(h),
        (Some(_), Some(_)) | (None, Some(_)) => Some("no".into()),
        (Some(h), None) => Some(h),
        (None, None) => None,
    }
}

/// F8 (A7): riadky `[lyra-mpv] … ao: zvuk: …` z výstupu aplikácie – výstup zvuku našej knižnice LÝRA (zariadenie,
/// frekvencia, kanály alebo dôvod virtuálneho zvuku); bez opakovaní, najviac 6, každý najviac 200 znakov. Iné
/// riadky aplikácie nie (R405).
fn riadky_zvuku_lyra(t: &str) -> Vec<String> {
    let mut von: Vec<String> = Vec::new();
    for r in t.lines() {
        let Some(z) = r.trim().strip_prefix("[lyra-mpv] ") else { continue };
        if !z.contains(" ao: zvuk:") {
            continue;
        }
        let z: String = z.chars().take(200).collect();
        if !von.contains(&z) {
            von.push(z);
        }
        if von.len() >= 6 {
            break;
        }
    }
    von
}

/// F7 (2): počty riadkov výstupu aplikácie so slovami o dekodéri a čakaní (bez veľkých písmen) – len čísla.
fn pocty_vo_vystupe(t: &str) -> String {
    let mut p = [0usize; 4];
    let mut riadkov = 0;
    for r in t.lines() {
        riadkov += 1;
        let m = r.to_lowercase();
        let slova: [&[&str]; 4] = [
            &["v4l2"],
            &["hwdec", "hardware decoding", "software decoding"],
            &["eagain", "resource temporarily unavailable"],
            &["timeout", "timed out"],
        ];
        for (i, s) in slova.iter().enumerate() {
            if s.iter().any(|x| m.contains(x)) {
                p[i] += 1;
            }
        }
    }
    format!(
        "výstup aplikácie: {riadkov} riadkov · v4l2 {} · hwdec {} · EAGAIN {} · timeout {} (len počty, R405)",
        p[0], p[1], p[2], p[3]
    )
}

/// F7 (f): vykresľovač Westonu z jeho záznamu – riadky „GL renderer:“ a „GL version:“ (bez časovej značky).
fn vykreslovac_westonu(zaznam: &str) -> String {
    let hodnota = |kluc: &str| {
        zaznam.lines().rev().find_map(|r| r.find(kluc).map(|i| r[i + kluc.len()..].trim().to_string()))
    };
    match (hodnota("GL renderer:"), hodnota("GL version:")) {
        (Some(r), Some(v)) => format!("{r} · {v}"),
        (Some(r), None) => r,
        _ if zaznam.contains("pixman") => "softvér pixman (bez GL)".into(),
        _ => "nezistené (v záznamu Westonu chýba „GL renderer“)".into(),
    }
}

/// F7 (f): zariadenie GPU medzi otvorenými súbormi procesu (`/dev/dri/renderD*` alebo `card*`).
fn gpu_v_deskriptoroch(fd: &[String]) -> Option<String> {
    fd.iter()
        .filter_map(|c| c.strip_prefix("/dev/dri/"))
        .find(|m| m.starts_with("renderD") || m.starts_with("card"))
        .map(str::to_string)
}

/// F7 (h): riadky o chybách z celého záznamu (najviac 12) a posledných `n` riadkov, každý najviac 200 znakov, a čas
/// posledného riadka s časovou značkou Westonu („[HH:MM:SS.mmm]“) – jeden riadok správy.
fn vyber_zo_zaznamu(t: &str, n: usize) -> String {
    const CHYBY: [&str; 9] =
        ["assert", "abort", "signal", "fatal", "error", "fail", "warning", "backtrace", "segmentation"];
    let r: Vec<&str> = t.lines().map(str::trim_end).filter(|r| !r.trim().is_empty()).collect();
    if r.is_empty() {
        return "(prázdny)".into();
    }
    let mut vyber: Vec<usize> = r
        .iter()
        .enumerate()
        .filter(|(_, x)| {
            let m = x.to_lowercase();
            CHYBY.iter().any(|c| m.contains(c))
        })
        .map(|(i, _)| i)
        .collect();
    vyber.drain(..vyber.len().saturating_sub(12));
    vyber.extend(r.len().saturating_sub(n)..r.len());
    vyber.sort_unstable();
    vyber.dedup();
    let kratko = |x: &str| match x.char_indices().nth(200) {
        Some((i, _)) => format!("{}…", &x[..i]),
        None => x.to_string(),
    };
    let mut von: Vec<String> = Vec::new();
    for (j, i) in vyber.iter().enumerate() {
        if j > 0 && vyber[j - 1] + 1 != *i {
            von.push("…".into());
        }
        von.push(kratko(r[*i]));
    }
    let cas = r
        .iter()
        .rev()
        .find_map(|x| x.strip_prefix('[').and_then(|z| z.split_once(']')).map(|(c, _)| c.to_string()));
    let cas = cas.map(|c| format!(" (posledný zápis {c})")).unwrap_or_default();
    format!("{} riadkov{cas}: {}", r.len(), von.join(" | "))
}

/// Posledných `n` neprázdnych riadkov súboru (bez zalomenia – jeden riadok správy).
fn koniec_zaznamu_n(cesta: &str, n: usize) -> String {
    let t = fs::read(cesta).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let r: Vec<&str> = t.lines().map(str::trim_end).filter(|r| !r.trim().is_empty()).collect();
    if r.is_empty() {
        return "(prázdny)".into();
    }
    r[r.len().saturating_sub(n)..].join(" | ")
}

/// Stav z waitpid po slovensky: „kódom N“, „signálom 11 (SIGSEGV), výpis pamäte“ …
fn popis_stavu(stav: i32) -> String {
    let signal = stav & 0x7f;
    if signal == 0 {
        format!("kódom {}", (stav >> 8) & 0xff)
    } else if signal != 0x7f {
        let meno = match signal {
            1 => " (SIGHUP)",
            2 => " (SIGINT)",
            3 => " (SIGQUIT)",
            4 => " (SIGILL)",
            6 => " (SIGABRT)",
            7 => " (SIGBUS)",
            8 => " (SIGFPE)",
            9 => " (SIGKILL)",
            11 => " (SIGSEGV)",
            13 => " (SIGPIPE)",
            15 => " (SIGTERM)",
            _ => "",
        };
        format!("signálom {signal}{meno}{}", if stav & 0x80 != 0 { ", výpis pamäte" } else { "" })
    } else {
        "– zastavený".into()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Riadenie z hlavnej slučky správcu systému (R409–R411) – dočasne podľa súboru HYBRID.TXT na nosiči
// ---------------------------------------------------------------------------------------------------------------

/// Bod pripojenia prvého oddielu (FAT) spúšťacieho nosiča počas hybridu (len v priestore KLÍČA).
const NOSIC: &str = "/run/karta-hybrid";
/// R409: súbor na prvom oddiele nosiča, ktorý hybrid spúšťa (dočasne – kým v KLÍČI nie je domovská obrazovka TV).
pub const SUBOR_HYBRID: &str = "HYBRID.TXT";
/// R409: obraz a dátový obraz na prvom oddiele nosiča (na X96 na USB kľúči – vnútorná pamäť nedotknutá).
pub const OBRAZ_NA_NOSICI: &str = "HYBRID/debian13-arm64.sqfs";
pub const DATA_NA_NOSICI: &str = "HYBRID/data.img";
/// Obraz pripojený na chvíľu pri vytváraní dátového obrazu (v priestore KLÍČA).
const OBRAZ_BOD: &str = "/run/karta-hybrid-obraz";
/// R415: predvolená veľkosť nového dátového obrazu (MiB) – S2 ~40 MB, nastavenia, moduly a vyrovnávacia pamäť.
const DATA_MB: u32 = 1024;

/// Čo má hlavná slučka urobiť s obrazovkou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Krok {
    Nic,
    /// zavrieť vlastnú obrazovku (DRM master preberie Weston) – hybrid sa spustí v ďalšom kroku
    UvolniObrazovku,
    /// hybrid skončil – znova otvoriť obrazovku a prekresliť
    ObnovObrazovku,
}

#[derive(Debug, Default)]
enum Faza {
    #[default]
    Caka,
    Pripravuje(std::thread::JoinHandle<Result<Option<Nastavenie>, String>>),
    Spusta(Box<Nastavenie>),
    Bezi(Beh),
    Hotovo,
}

/// Riadenie hybridu z hlavnej slučky: raz za štart, až keď smie (R409, R410). Bez súboru HYBRID.TXT sa nestane nič.
#[derive(Debug, Default)]
pub struct Riadenie {
    faza: Faza,
    jadro_ohlasene: bool,
    priebeh: Priebeh,
    klavesnica: Option<Klavesnica>,
    /// R424: písanie číslicami ovládača TV (ako SMS) – prepína Modré tlačidlo (F1)
    pisanie: PisanieSms,
    domov: std::collections::VecDeque<Instant>,
    /// R413 (2. 12.): stlačenia Domov aktuálneho pokusu (medzery < 3 s) – každý pokus do záznamu
    domov_pokus: Vec<Instant>,
    /// R425: súvislé stláčanie alebo držanie Späť (začiatok, posledné stlačenie) – núdzové ukončenie
    spat: Option<(Instant, Instant)>,
    /// R425: prečo KLÍČ požiadal o koniec (Domov 3×, Späť, Ctrl+Alt+Backspace) – do riadka „hybrid skončil“
    dovod_konca: Option<String>,
    /// 2. 12.: počty prijatých kódov CEC (UI command) počas hybridu – súčet do záznamu na konci
    cec_kody: std::collections::BTreeMap<u8, u32>,
    hlasenia_cec: Vec<(String, bool)>,
    /// R422: riadky, ktoré ešte čakajú na zápis do `HYBRID/zaznam.txt` (nosič ešte nie je pripojený)
    na_nosic: Vec<String>,
    /// R423: preposielanie fyzických vstupov do virtuálnej klávesnice a myši počas hybridu
    preposielanie: Option<Preposielanie>,
    /// H30: modul grafického procesora V3D (RPi 4, 400, 5) – nahratý pred hybridom, uvoľnený po ňom
    grafika: crate::moduly_jadra::Grafika,
    /// H37: dlaždica aplikácie na Domove – žiadosť o spustenie (kód jazyka Domova); vybaví ju ďalší krok
    z_domova: Option<String>,
    /// H37: bežiaci hybrid je z Domova (riadky záznamu)
    spusteny_z_domova: bool,
}

impl Riadenie {
    pub fn nove() -> Riadenie {
        Riadenie::default()
    }

    /// A8: rozhodnutie o hybride je za nami (bez HYBRID.TXT, alebo hybrid skončil) – Domov TV môže začať.
    // Domov TV je len na 64-bitových krabičkách (linux.rs) – na 32-bitových sa nepoužíva
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn hotovo(&self) -> bool {
        matches!(self.faza, Faza::Hotovo) && self.z_domova.is_none()
    }

    /// H37: dlaždica aplikácie na Domove (OK) – spustiť hybrid rovnakou cestou ako pri HYBRID.TXT (R410: až keď
    /// smie); po jeho konci je fáza znova „hotovo“ a hlavná slučka spustí Domov. `jazyk` = kód jazyka Domova (`cs`,
    /// `sk`, `en`) – jazyk aplikácie, ak HYBRID.TXT nemá `jazyk=`.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    /// **H336** (A, 20. 12. 2026): na krabičke s Domovom sa `HYBRID.TXT` pri štarte nespúšťa sám.
    /// Hybrid predbehol Domov ešte pred jeho spustením (05 RPi 400, 20. 12. 08:11), posudok zdravia (H328) potom
    /// Domov nenašiel a vrátil dobrú verziu. S Domovom ide hybrid len z dlaždice ([`Riadenie::spusti_z_domova`]),
    /// a teda vždy na žiadosť človeka. `true` = prechod nastal teraz (raz za štart).
    pub fn bez_automatickeho_startu(&mut self) -> bool {
        if matches!(self.faza, Faza::Caka) {
            self.faza = Faza::Hotovo;
            true
        } else {
            false
        }
    }

    pub fn spusti_z_domova(&mut self, jazyk: &str) {
        if matches!(self.faza, Faza::Hotovo) {
            self.z_domova = Some(jazyk.to_string());
        }
    }

    /// Obrazovka a vstupy patria hybridu – hlavná slučka obrazovku neotvára, vstupy nesleduje a sieť nechá bdieť.
    pub fn bezi(&self) -> bool {
        matches!(self.faza, Faza::Spusta(_) | Faza::Bezi(_))
    }

    /// Jeden krok z hlavnej slučky. `smie` = proces 1, meranie dobehlo, skúšky nebežia, žiadny tepelný pokus, nie
    /// server zberača (R410); `spustaci` = zariadenie s nastavením karty. Vráti, čo urobiť s obrazovkou, a hlásenia
    /// (text, aj na obrazovku).
    pub fn krok(&mut self, smie: bool, spustaci: Option<&str>) -> (Krok, Vec<(String, bool)>) {
        let mut h: Vec<(String, bool)> = Vec::new();
        // nosič sa odpojí až na konci kroku – po zápise riadkov do HYBRID/zaznam.txt (R422)
        let mut odpojit = false;
        if !self.jadro_ohlasene {
            // raz za štart do záznamu: má jadro karty všetko pre hybrid? (F7 – overenie verzie karty bez nej)
            self.jadro_ohlasene = true;
            h.push((stav_jadra(), false));
        }
        let faza = std::mem::take(&mut self.faza);
        let (faza, krok) = match faza {
            Faza::Caka => match spustaci.filter(|_| smie).map(str::to_string) {
                // čítanie karty mimo hlavnej slučky (R215 – zaseknutá karta nezastaví strážny časovač)
                Some(z) => {
                    let p = self.priebeh.clone();
                    let vlakno = std::thread::Builder::new()
                        .name("hybrid-priprava".into())
                        .spawn(move || priprav_z_nosica(&z, &p));
                    match vlakno {
                        Ok(v) => (Faza::Pripravuje(v), Krok::Nic),
                        Err(_) => (Faza::Hotovo, Krok::Nic),
                    }
                }
                None => (Faza::Caka, Krok::Nic),
            },
            Faza::Pripravuje(v) if !v.is_finished() => (Faza::Pripravuje(v), Krok::Nic),
            Faza::Pripravuje(v) => match v.join() {
                Ok(Ok(None)) => (Faza::Hotovo, Krok::Nic), // bez HYBRID.TXT – krabička ako doteraz
                Ok(Ok(Some(_))) if !smie => {
                    odpojit = true;
                    h.push(("hybrid: nespustený – medzitým začalo meranie alebo skúška".to_string(), true));
                    (Faza::Hotovo, Krok::Nic)
                }
                Ok(Ok(Some(_))) if !crate::aktualizacia::hybrid_bezi(true) => {
                    odpojit = true;
                    h.push(("hybrid: nespustený – krabička reštartuje do novej verzie".to_string(), true));
                    (Faza::Hotovo, Krok::Nic)
                }
                Ok(Ok(Some(n))) => {
                    let odkial = if self.spusteny_z_domova { "z Domova" } else { "z HYBRID.TXT" };
                    h.push((format!("hybrid: spúšťam aplikáciu {odkial} (obrazovku preberá Weston)"), false));
                    (Faza::Spusta(Box::new(n)), Krok::UvolniObrazovku)
                }
                Ok(Err(e)) => {
                    h.push((format!("hybrid: nespustený – {e}"), true));
                    (Faza::Hotovo, Krok::Nic)
                }
                Err(_) => {
                    odpojit = true;
                    h.push(("hybrid: príprava zlyhala".into(), true));
                    (Faza::Hotovo, Krok::Nic)
                }
            },
            Faza::Spusta(mut n) => {
                // H30: GPU V3D (RPi 4/400/5) – modul pred pomocníkom, aby uzol renderD bol v /dev hybridu (R402)
                if let Some(t) = self.grafika.pred_hybridom() {
                    h.push((t, false));
                }
                // F4: klávesnica uinput pred pomocníkom – jej uzol musí byť v /dev pri kopírovaní do hybridu
                match Klavesnica::vytvor() {
                    Ok((k, e)) => {
                        h.push((format!("hybrid: ovládač TV (CEC) → klávesnica a myš {e}"), false));
                        // R423: fyzické vstupy preposiela KLÍČ – v hybride len toto zariadenie
                        match k.f.try_clone().and_then(|c| Preposielanie::spusti(c, e.clone())) {
                            Ok(p) => {
                                n.vstupy = vec![e];
                                self.preposielanie = Some(p);
                            }
                            Err(e) => h.push((
                                format!("hybrid: preposielanie vstupov sa nespustilo ({e}) – vstupy priamo"),
                                false,
                            )),
                        }
                        self.klavesnica = Some(k);
                    }
                    Err(e) => h.push((
                        format!("hybrid: klávesnica uinput sa nevytvorila ({e}) – ovládač TV nepôjde"),
                        true,
                    )),
                }
                match Beh::spusti(&n) {
                    Ok(b) => (Faza::Bezi(b), Krok::Nic),
                    Err(e) => {
                        self.preposielanie = None;
                        self.klavesnica = None;
                        odpojit = true;
                        crate::aktualizacia::hybrid_bezi(false);
                        h.push((format!("hybrid: pomocník sa nespustil – {e}"), true));
                        (Faza::Hotovo, Krok::ObnovObrazovku)
                    }
                }
            }
            Faza::Bezi(mut b) => {
                // R425: Ctrl+Alt+Backspace na USB klávesnici – KLÍČ ukončí hybrid sám (nezávisle od televízora)
                if self.dovod_konca.is_none() && self.preposielanie.as_ref().is_some_and(Preposielanie::nudza)
                {
                    self.dovod_konca = Some("Ctrl+Alt+Backspace".into());
                    h.push((
                        "hybrid: Ctrl+Alt+Backspace na klávesnici – núdzové ukončenie aplikácie (R425)"
                            .into(),
                        false,
                    ));
                    b.ukonci();
                }
                let mut koniec = None;
                for s in b.spravy() {
                    let mut t = s.popis();
                    if let Sprava::Koniec { .. } = &s {
                        if let Some(d) = self.dovod_konca.take() {
                            t = format!("{t} ({d})");
                        }
                        koniec = Some(t.clone());
                    }
                    h.push((format!("hybrid: {t}"), false));
                }
                match koniec {
                    Some(k) => {
                        drop(b);
                        self.preposielanie = None; // najprv pustiť fyzické vstupy, potom zrušiť virtuálne
                        self.klavesnica = None;
                        self.domov.clear();
                        if let Some(t) = self.pokus_domov() {
                            h.push((t, false));
                        }
                        self.spat = None;
                        if let Some(t) = sucet_cec(&std::mem::take(&mut self.cec_kody)) {
                            h.push((t, false));
                        }
                        self.pisanie = PisanieSms::default();
                        odpojit = true;
                        crate::aktualizacia::hybrid_bezi(false);
                        h.push((k, true));
                        (Faza::Hotovo, Krok::ObnovObrazovku)
                    }
                    None => (Faza::Bezi(b), Krok::Nic),
                }
            }
            // H37: dlaždica aplikácie na Domove – príprava ako pri HYBRID.TXT, bez neho s predvolenými hodnotami
            Faza::Hotovo => match (self.z_domova.take(), spustaci) {
                (Some(j), Some(z)) if smie => {
                    let (p, z) = (self.priebeh.clone(), z.to_string());
                    self.spusteny_z_domova = true;
                    let vlakno = std::thread::Builder::new()
                        .name("hybrid-priprava".into())
                        .spawn(move || priprav_pre_domov(&z, &j, &p).map(Some));
                    match vlakno {
                        Ok(v) => (Faza::Pripravuje(v), Krok::Nic),
                        Err(_) => (Faza::Hotovo, Krok::Nic),
                    }
                }
                (Some(_), _) => {
                    h.push((
                        "hybrid: z Domova nespustený – beží meranie alebo skúška (R410)".to_string(),
                        true,
                    ));
                    (Faza::Hotovo, Krok::Nic)
                }
                (None, _) => (Faza::Hotovo, Krok::Nic),
            },
        };
        self.faza = faza;
        // H30: mimo hybridu GPU nebeží – nahraté moduly sa uvoľnia (kým ich procesy hybridu držia, skúša sa ďalej)
        if !self.bezi()
            && let Some(t) = self.grafika.po_hybride()
        {
            h.push((t, false));
        }
        {
            let mut p = crate::posledna_sanca::zamkni(&self.priebeh);
            // priebeh prípravy (dátový obraz) na obrazovku – pred ostatnými hláseniami tohto kroku
            let mut pred: Vec<(String, bool)> = p.drain(..).map(|t| (t, true)).collect();
            pred.append(&mut h);
            h = pred;
        }
        // R413 (2. 12.): pokus Domov, ktorý sa nerozpoznal (po 3 s bez ďalšieho stlačenia), do záznamu
        if self.domov_pokus.last().is_some_and(|t| t.elapsed() > DOMOV_OKNO)
            && let Some(t) = self.pokus_domov()
        {
            h.push((t, false));
        }
        h.append(&mut self.hlasenia_cec);
        if let Some(p) = &self.preposielanie {
            h.extend(p.hlasenia().into_iter().map(|t| (format!("hybrid: {t}"), false)));
        }
        // hybrid beží po HOTOVÉ merania – do záznamu sa jeho riadky nedostanú, preto aj zberaču (denník servera,
        // `_prehlad.txt`; súkromná sieť domácnosti) – ako film A6. Jednotlivé zablokované otázky DNS nie, len súčet.
        for (t, _) in &h {
            if pre_zberaca(t) {
                crate::zber::hlasenie(t);
                self.na_nosic.push(t.clone());
            }
        }
        // R422: aj na kartu – skúška na TV býva bez siete a riadky by sa k zberaču nedostali
        if zapis_na_nosic(&self.na_nosic) {
            self.na_nosic.clear();
        } else if self.na_nosic.len() > ZAZNAM_CAKA_NAJVIAC {
            self.na_nosic.drain(..self.na_nosic.len() - ZAZNAM_CAKA_NAJVIAC);
        }
        if odpojit {
            odpoj_nosic();
        }
        (krok, h)
    }

    /// F4 (R412, R413): tlačidlo ovládača TV cez CEC počas hybridu – aplikácii ako kláves; Domov 3× do 3 s (aj
    /// podržaný) = koniec hybridu. Mimo hybridu nič.
    pub fn tlacidlo_cec(&mut self, kod: u8) {
        let Faza::Bezi(b) = &mut self.faza else { return };
        let teraz = Instant::now();
        *self.cec_kody.entry(kod).or_insert(0) += 1;
        if kod == CEC_DOMOV {
            // 2. 12. (A): prvý pokus Domov 3× sa 1. 12. nerozpoznal – každý pokus do záznamu (počet, medzery)
            if self.domov_pokus.last().is_some_and(|t| teraz.duration_since(*t) > DOMOV_OKNO)
                && let Some(t) = pokus_domov_text(&self.domov_pokus, false)
            {
                self.hlasenia_cec.push((t, false));
                self.domov_pokus.clear();
            }
            self.domov_pokus.push(teraz);
            self.domov.push_back(teraz);
            while self.domov.front().is_some_and(|t| teraz.duration_since(*t) > DOMOV_OKNO) {
                self.domov.pop_front();
            }
            if self.domov.len() >= DOMOV_STLACENI && self.dovod_konca.is_none() {
                self.domov.clear();
                if let Some(t) = pokus_domov_text(&self.domov_pokus, true) {
                    self.hlasenia_cec.push((t, false));
                }
                self.domov_pokus.clear();
                self.dovod_konca = Some("Domov 3×".into());
                b.ukonci();
                self.hlasenia_cec.push(("hybrid: tlačidlo Domov – ukončujem aplikáciu".into(), false));
            }
            return;
        }
        // R425: Späť súvisle (stláčané alebo podržané) 3 s, pri písaní číslicami 6 s = núdzové ukončenie – KLÍČ to
        // urobí sám, aj keď aplikácia zamrzla (1. 12.: Späť ani Esc nereagovali)
        if kod == CEC_SPAT {
            let potrebne = if self.pisanie.zapnute { SPAT_PRI_PISANI } else { SPAT_NUDZA };
            if nudzove_spat(&mut self.spat, teraz, potrebne) && self.dovod_konca.is_none() {
                self.dovod_konca = Some(format!("Späť {} s", potrebne.as_secs()));
                b.ukonci();
                self.hlasenia_cec.push((
                    format!(
                        "hybrid: Späť súvisle {} s – núdzové ukončenie aplikácie (R425)",
                        potrebne.as_secs()
                    ),
                    false,
                ));
                return;
            }
        } else {
            self.spat = None;
        }
        // R424: písanie číslicami ovládača – Modré (F1) prepína, v režime písania číslice píšu písmená
        if let Some(klavesy) = self.pisanie.tlacidlo(kod, Instant::now()) {
            if kod == CEC_MODRE {
                let t = if self.pisanie.zapnute { "zapnuté (Modré ho vypne)" } else { "vypnuté" };
                self.hlasenia_cec.push((format!("hybrid: písanie číslicami ovládača {t} (R424)"), false));
            }
            if let Some(kl) = self.klavesnica.as_mut() {
                for (k, shift) in klavesy {
                    if let Err(e) = kl.napis(k, shift) {
                        self.hlasenia_cec.push((format!("hybrid: kláves {k} sa neposlal ({e})"), false));
                    }
                }
            }
            return;
        }
        if let (Some(k), Some(kl)) = (kluc_z_cec(kod), self.klavesnica.as_mut())
            && let Err(e) = kl.stlac(k)
        {
            self.hlasenia_cec.push((format!("hybrid: kláves {k} sa neposlal ({e})"), false));
        }
    }

    /// R413 (2. 12.): pokus Domov aktuálny (nerozpoznaný) – text do záznamu a vyprázdnenie.
    fn pokus_domov(&mut self) -> Option<String> {
        let t = pokus_domov_text(&self.domov_pokus, false);
        self.domov_pokus.clear();
        t
    }

    /// R414: televízor zaspal (CEC) počas hybridu – aplikácii pauza (nie koniec; vlákno A 29. 11.).
    pub fn tv_spi(&mut self) {
        if matches!(self.faza, Faza::Bezi(_))
            && let Some(kl) = self.klavesnica.as_mut()
            && kl.stlac(KEY_PAUSECD).is_ok()
        {
            self.hlasenia_cec.push(("hybrid: televízor zaspal – aplikácii pauza".into(), false));
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// R424: písanie číslicami ovládača TV (ako SMS na tlačidlovom telefóne)
// ---------------------------------------------------------------------------------------------------------------

/// CEC UI command F1 (Blue) – HDMI-CEC 1.4, tabuľka „User Control Codes“.
const CEC_MODRE: u8 = 0x71;
const KEY_BACKSPACE: u16 = 14;
const KEY_LEFTSHIFT: u16 = 42;
/// Do koľkých ms ďalšie stlačenie tej istej číslice mení písmeno (inak je písmeno potvrdené a začína ďalšie).
const SMS_OKNO: Duration = Duration::from_millis(1000);

/// Znaky pod číslicami 0–9 (rozloženie ITU-T E.161, potom číslica a veľké písmená; len ASCII).
const SMS_ZNAKY: [&str; 10] = [
    " 0",
    ".,-_@/:!?1",
    "abc2ABC",
    "def3DEF",
    "ghi4GHI",
    "jkl5JKL",
    "mno6MNO",
    "pqrs7PQRS",
    "tuv8TUV",
    "wxyz9WXYZ",
];

/// R424: stav písania číslicami – zapnuté, posledná číslica a čas, poradie znaku v jej cykle.
#[derive(Debug, Default)]
struct PisanieSms {
    zapnute: bool,
    posledna: Option<(u8, Instant)>,
    index: usize,
}

impl PisanieSms {
    /// Tlačidlo CEC → klávesy na poslanie (kód, Shift), alebo `None` = bežné spracovanie (`kluc_z_cec`).
    /// Rovnaká číslica do 1 s: zmaže predošlý znak a napíše ďalší z cyklu (písmeno je hneď vidieť v aplikácii).
    fn tlacidlo(&mut self, kod: u8, teraz: Instant) -> Option<Vec<(u16, bool)>> {
        if kod == CEC_MODRE {
            self.zapnute = !self.zapnute;
            self.posledna = None;
            return Some(Vec::new());
        }
        if !self.zapnute {
            return None;
        }
        match kod {
            0x20..=0x29 => {
                let c = kod - 0x20;
                let znaky: Vec<char> = SMS_ZNAKY[usize::from(c)].chars().collect();
                let opakovanie =
                    self.posledna.is_some_and(|(p, t)| p == c && teraz.duration_since(t) < SMS_OKNO);
                let mut von = Vec::new();
                if opakovanie {
                    self.index = (self.index + 1) % znaky.len();
                    von.push((KEY_BACKSPACE, false));
                } else {
                    self.index = 0;
                }
                self.posledna = Some((c, teraz));
                von.extend(klaves_znaku(znaky[self.index]));
                Some(von)
            }
            // Exit / Späť – zmazať znak
            0x0D => {
                self.posledna = None;
                Some(vec![(KEY_BACKSPACE, false)])
            }
            _ => {
                self.posledna = None;
                None
            }
        }
    }
}

/// Znak ASCII → kláves Linuxu (input-event-codes.h) a Shift podľa rozloženia US (predvolené v xkb Westonu).
pub(crate) fn klaves_znaku(z: char) -> Option<(u16, bool)> {
    const PISMENA: [u16; 26] = [
        30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21,
        44,
    ];
    Some(match z {
        'a'..='z' => (PISMENA[(z as u8 - b'a') as usize], false),
        'A'..='Z' => (PISMENA[(z as u8 - b'A') as usize], true),
        '1'..='9' => (u16::from(z as u8 - b'1') + 2, false),
        '0' => (11, false),
        ' ' => (57, false),
        '.' => (52, false),
        ',' => (51, false),
        '-' => (12, false),
        '_' => (12, true),
        '@' => (3, true),
        '/' => (53, false),
        ':' => (39, true),
        '!' => (2, true),
        '?' => (53, true),
        _ => return None,
    })
}

// ---------------------------------------------------------------------------------------------------------------
// F5: súkromné doplnky – balíky z HYBRID/doplnky/ na nosiči do vrstvy dátového obrazu (R416)
// ---------------------------------------------------------------------------------------------------------------

/// Priečinok súkromných doplnkov na nosiči (vlastník ho naplní sám – nikdy cez GitHub).
pub const DOPLNKY_NA_NOSICI: &str = "HYBRID/doplnky";

// ---------------------------------------------------------------------------------------------------------------
// R426: knižnica prehrávača LÝRA (F8) – vrstva nad obrazom nahradí libmpv Debianu
// ---------------------------------------------------------------------------------------------------------------

/// Knižnica LÝRA na nosiči (náš kód, nie súkromné – neskôr aj z vydania).
pub const LYRA_NA_NOSICI: &str = "HYBRID/lyra/libmpv.so.2";
/// Značka verzie v knižnici: `ORCHIDEA-LYRA-VERZIA: <dátum čas (hash)>` ukončená nulou (dohoda s D).
const ZNACKA_VERZIE_LYRA: &[u8] = b"ORCHIDEA-LYRA-VERZIA: ";
/// Mená, pod ktorými programy hľadajú libmpv (media_kit: `libmpv.so` → `libmpv.so.2` → `libmpv.so.1`) – všetky
/// v hybride ukážu na tú istú knižnicu, aby v procese bola jediná (dve rôzne libmpv = pád).
const MENA_LIBMPV: [&str; 3] = ["libmpv.so.2", "libmpv.so", "libmpv.so.1"];

/// R426: pripravená vrstva LÝRA – cesta knižnice v hybride, mená z vrstvy, verzia.
#[derive(Debug)]
struct VrstvaLyra {
    cesta: String,
    mena: Vec<String>,
    verzia: String,
    /// R427: cesta skutočnej libmpv Debianu v hybride (len pri sledovaní)
    skutocna: Option<String>,
}

/// R427: sledovacia libmpv na nosiči (E1 – vlákno D, artefakt CI `lyra-sledovanie-aarch64`).
pub const SLEDOVANIE_NA_NOSICI: &str = "HYBRID/lyra/sledovanie.so.2";
/// R428: knižnica LÝRA v systéme krabičky (balík aktualizácie KLÍČA, `.github/workflows/sklenik.yml`).
pub const LYRA_V_SYSTEME: &str = "/usr/lib/orchidea/lyra/libmpv.so.2";
/// R428: sledovacia libmpv v systéme krabičky.
pub const SLEDOVANIE_V_SYSTEME: &str = "/usr/lib/orchidea/lyra/sledovanie.so.2";

/// R428: ktorú knižnicu prehrávača použiť – kópiu v systéme krabičky (z toho istého zostavenia ako KLÍČ), inak
/// súbor na nosiči; (cesta, odkiaľ – pre riadok na obrazovke). `None` = nie je ani jedna (použije sa Debian).
fn vyber_kniznicu_lyra(v_systeme: &Path, na_nosici: &Path) -> Option<(PathBuf, &'static str)> {
    if v_systeme.is_file() {
        Some((v_systeme.to_path_buf(), "zo systému krabičky"))
    } else if na_nosici.is_file() {
        Some((na_nosici.to_path_buf(), "z nosiča"))
    } else {
        None
    }
}
/// R427: záznam sledovania v hybride (v `/run/user/1000`) a na nosiči (`HYBRID/`, aj keď je knižnica zo systému).
const ZAZNAM_SLEDOVANIA: &str = "lyra-sledovanie.txt";
const ZAZNAM_SLEDOVANIA_NA_NOSICI: &str = "sledovanie-libmpv.txt";
pub const ZAZNAM_SLEDOVANIA_NA_NOSICI_CESTA: &str = "HYBRID/sledovanie-libmpv.txt";
/// R427: záznam sledovania má podľa D najviac 4 MiB – väčší sa nekopíruje celý.
const ZAZNAM_SLEDOVANIA_NAJVIAC: usize = 4 << 20;

/// R426: priečinok vrstvy `ciel` s `usr/lib/<trojica>/libmpv.so.2` (kópia knižnice z nosiča, 0644) a odkazmi
/// `libmpv.so`, `libmpv.so.1` a všetkými ďalšími `libmpv.so*` z obrazu (napr. `libmpv.so.2.5.0`) na ňu.
/// Knižnica musí byť zdieľaný objekt ELF 64-bit pre AArch64 (ako obraz).
fn priprav_vrstvu_lyra(kniznica: &Path, obraz: &str, ciel: &str, sledovanie: bool) -> io::Result<VrstvaLyra> {
    let data = fs::read(kniznica)?;
    over_elf_aarch64(&data).map_err(io::Error::other)?;
    // priečinok knižníc obrazu: ten, kde je libmpv Debianu (multiarch), inak aarch64-linux-gnu
    let trojica = fs::read_dir(format!("{obraz}/usr/lib"))
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|m| m.contains("-linux-gnu"))
                .find(|m| Path::new(&format!("{obraz}/usr/lib/{m}/libmpv.so.2")).exists())
        })
        .ok()
        .flatten()
        .unwrap_or_else(|| "aarch64-linux-gnu".into());
    let rel = format!("usr/lib/{trojica}");
    let priecinok = format!("{ciel}/{rel}");
    fs::DirBuilder::new().recursive(true).mode(0o755).create(&priecinok)?;
    let subor = format!("{priecinok}/{}", MENA_LIBMPV[0]);
    fs::write(&subor, &data)?;
    fs::set_permissions(&subor, fs::Permissions::from_mode(0o644))?;
    let mut mena: Vec<String> = MENA_LIBMPV.iter().map(|m| m.to_string()).collect();
    if let Ok(d) = fs::read_dir(format!("{obraz}/{rel}")) {
        for m in d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()) {
            if m.starts_with("libmpv.so") && !mena.contains(&m) {
                mena.push(m);
            }
        }
    }
    mena[1..].sort();
    for m in &mena[1..] {
        std::os::unix::fs::symlink(MENA_LIBMPV[0], format!("{priecinok}/{m}"))?;
    }
    // R427: sledovanie – skutočná libmpv Debianu (cieľ odkazu libmpv.so.2 v obraze) ako kópia na inej ceste; všetky
    // mená libmpv.so* vrstva prekryje, takže skutočný súbor inak nie je dostupný
    let skutocna = if sledovanie {
        let d = fs::read(skutocny_subor(&format!("{obraz}/{rel}"), MENA_LIBMPV[0])?)?;
        over_elf_aarch64(&d).map_err(|e| io::Error::other(format!("libmpv Debianu: {e}")))?;
        fs::DirBuilder::new().mode(0o755).create(format!("{priecinok}/lyra-debian"))?;
        let s = format!("{priecinok}/lyra-debian/{}", MENA_LIBMPV[0]);
        fs::write(&s, &d)?;
        fs::set_permissions(&s, fs::Permissions::from_mode(0o644))?;
        Some(format!("/{rel}/lyra-debian/{}", MENA_LIBMPV[0]))
    } else {
        None
    };
    Ok(VrstvaLyra { cesta: format!("/{rel}/{}", MENA_LIBMPV[0]), mena, verzia: verzia_lyra(&data), skutocna })
}

/// R427: skutočný súbor za menom v priečinku obrazu – odkazy len v rámci toho istého priečinka (relatívne mená bez
/// „/“, ako v balíkoch Debianu), najviac 8 krokov.
fn skutocny_subor(priecinok: &str, meno: &str) -> io::Result<String> {
    let mut m = meno.to_string();
    for _ in 0..8 {
        let c = format!("{priecinok}/{m}");
        match fs::read_link(&c) {
            Ok(dalej) => {
                let dalej = dalej.to_string_lossy().into_owned();
                if dalej.contains('/') {
                    return Err(io::Error::other(format!("{m}: odkaz mimo priečinka ({dalej})")));
                }
                m = dalej;
            }
            Err(e) if e.kind() == io::ErrorKind::InvalidInput => return Ok(c),
            Err(e) => return Err(io::Error::other(format!("libmpv Debianu {m}: {e}"))),
        }
    }
    Err(io::Error::other(format!("{meno}: priveľa odkazov")))
}

/// R427: záznam sledovania z hybridu do `ciel` (na nosiči `HYBRID/sledovanie-libmpv.txt`) a riadok pre záznam
/// hybridu s API skutočnej libmpv (prvý riadok záznamu: „skutočná libmpv: … (API x.y)“).
fn uloz_zaznam_sledovania(zdroj: &str, ciel: &Path) -> io::Result<String> {
    let mut d = fs::read(zdroj).map_err(|e| io::Error::other(format!("v hybride nie je ({e})")))?;
    d.truncate(ZAZNAM_SLEDOVANIA_NAJVIAC);
    fs::write(ciel, &d)?;
    let prvy = String::from_utf8_lossy(&d).lines().next().unwrap_or_default().to_string();
    let api = prvy.rfind("(API ").map(|i| prvy[i + 1..].trim_end_matches(')').to_string());
    Ok(format!(
        "prehrávač: sledovanie (libmpv Debianu {}) – záznam {} B na nosiči ({}, R427)",
        api.unwrap_or_else(|| "API ?".into()),
        d.len(),
        ZAZNAM_SLEDOVANIA_NA_NOSICI
    ))
}

/// R426: zdieľaný objekt ELF 64-bit little-endian pre AArch64 (e_type ET_DYN, e_machine EM_AARCH64 = 183).
fn over_elf_aarch64(d: &[u8]) -> Result<(), String> {
    if d.len() < 64 || &d[..4] != b"\x7fELF" {
        return Err("knižnica nie je súbor ELF".into());
    }
    if d[4] != 2 || d[5] != 1 {
        return Err("knižnica nie je 64-bitová little-endian (ELFCLASS64, ELFDATA2LSB)".into());
    }
    let (typ, stroj) = (u16::from_le_bytes([d[16], d[17]]), u16::from_le_bytes([d[18], d[19]]));
    if typ != 3 {
        return Err(format!("knižnica nie je zdieľaný objekt (e_type {typ})"));
    }
    if stroj != 183 {
        return Err(format!("knižnica nie je pre AArch64 (e_machine {stroj})"));
    }
    Ok(())
}

/// R426: verzia zo značky `ORCHIDEA-LYRA-VERZIA: …` (do nuly alebo konca riadka, len tlačiteľné, najviac 80 znakov),
/// inak „bez značky, FNV …“ (FNV-1a 64 obsahu – rozlíši dve rôzne knižnice).
fn verzia_lyra(d: &[u8]) -> String {
    if let Some(i) = d.windows(ZNACKA_VERZIE_LYRA.len()).position(|w| w == ZNACKA_VERZIE_LYRA) {
        let v: String = d[i + ZNACKA_VERZIE_LYRA.len()..]
            .iter()
            .take_while(|&&b| (0x20..0x7f).contains(&b))
            .take(80)
            .map(|&b| b as char)
            .collect();
        if !v.trim().is_empty() {
            return v.trim().to_string();
        }
    }
    let h =
        d.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("bez značky verzie, FNV {:016x}", h)
}

/// R421: `program=doplnok` v HYBRID.TXT – program sa vezme z riadka `Exec` súboru `.desktop` súkromného doplnku
/// (`usr/share/applications/*.desktop`), takže vlastník cestu programu nemusí poznať a nikde sa nepíše.
const PROGRAM_Z_DOPLNKU: &str = "doplnok";

/// R421: program a argumenty zo súboru .desktop v doplnkoch dátového obrazu. Doplnky z priečinka na nosiči (podľa
/// mena balíka, ak je zadané `doplnok=`), inak všetky vrstvy doplnkov. Vráti (poradové číslo doplnku, argv).
fn program_z_doplnku(
    data: &str,
    priecinok: Option<&Path>,
    vyber: Option<&str>,
    koren: &str,
) -> Result<(usize, Vec<String>), String> {
    let mut vrstvy: Vec<(usize, String)> = match priecinok.filter(|p| p.is_dir()) {
        Some(p) => doplnky_v_priecinku(p)
            .map_err(|e| format!("doplnky: {e}"))?
            .into_iter()
            .enumerate()
            .filter(|(_, (_, b))| {
                vyber.is_none_or(|v| {
                    b.file_name()
                        .is_some_and(|m| m.to_string_lossy().to_lowercase().contains(&v.to_lowercase()))
                })
            })
            .map(|(i, (k, _))| (i + 1, format!("{data}/doplnky/{k}")))
            .collect(),
        None => vrstvy_doplnkov(data).into_iter().enumerate().map(|(i, v)| (i + 1, v)).collect(),
    };
    vrstvy.retain(|(_, v)| Path::new(v).is_dir());
    let mut aplikacie = Vec::new();
    for (c, v) in &vrstvy {
        let mut subory: Vec<PathBuf> = fs::read_dir(format!("{v}/usr/share/applications"))
            .map(|d| {
                d.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x == "desktop"))
                    .collect()
            })
            .unwrap_or_default();
        subory.sort();
        if let Some(argv) =
            subory.iter().find_map(|f| fs::read_to_string(f).ok().and_then(|t| exec_z_desktop(&t)))
        {
            aplikacie.push((*c, argv));
        }
    }
    let (c, mut argv) = match aplikacie.len() {
        0 => {
            return Err(format!(
                "program=doplnok: v súkromných doplnkoch{} nie je aplikácia (súbor .desktop) – zadajte program=/cesta",
                if vyber.is_some() { " (podľa doplnok=)" } else { "" }
            ));
        }
        1 => aplikacie.remove(0),
        n => {
            return Err(format!(
                "program=doplnok: v súkromných doplnkoch je {n} aplikácií – doplňte do HYBRID.TXT riadok \
                 doplnok=<časť mena balíka>"
            ));
        }
    };
    // program bez cesty: hľadať v koreni hybridu (overlay so všetkými vrstvami)
    if !argv[0].starts_with('/') {
        let najdeny = ["/usr/local/bin", "/usr/bin", "/bin", "/usr/games"]
            .iter()
            .map(|d| format!("{d}/{}", argv[0]))
            .find(|p| Path::new(&format!("{koren}{p}")).is_file());
        argv[0] =
            najdeny.ok_or(format!("program z doplnku č. {c} sa v hybride nenašiel (Exec bez cesty)"))?;
    }
    if !Path::new(&format!("{koren}{}", argv[0])).is_file() {
        return Err(format!("program z doplnku č. {c} sa v hybride nenašiel – zadajte program=/cesta"));
    }
    Ok((c, argv))
}

/// R421: riadok `Exec` zo skupiny `[Desktop Entry]` (Desktop Entry Specification 1.5): len `Type=Application`,
/// nie `NoDisplay`/`Hidden`; najprv všeobecné úniky reťazca (`\s`, `\n`, `\t`, `\r`, `\\`), potom delenie na
/// argumenty s úvodzovkami (v nich `\"`, `` \` ``, `\$`, `\\`); kódy polí (`%f`, `%U` …) preč, `%%` → `%`.
pub(crate) fn exec_z_desktop(text: &str) -> Option<Vec<String>> {
    let mut v_skupine = false;
    let (mut exec, mut aplikacia, mut skryta) = (None, false, false);
    for r in text.lines() {
        let r = r.trim();
        if r.starts_with('[') {
            v_skupine = r == "[Desktop Entry]";
            continue;
        }
        if !v_skupine {
            continue;
        }
        let Some((k, h)) = r.split_once('=') else { continue };
        match k.trim() {
            "Exec" => exec = Some(h.trim().to_string()),
            "Type" => aplikacia = h.trim() == "Application",
            "NoDisplay" | "Hidden" => skryta |= h.trim() == "true",
            _ => {}
        }
    }
    let exec = exec.filter(|_| aplikacia && !skryta)?;
    // všeobecné úniky hodnoty typu reťazec
    let mut hodnota = String::new();
    let mut z = exec.chars();
    while let Some(c) = z.next() {
        if c == '\\' {
            match z.next() {
                Some('s') => hodnota.push(' '),
                Some('n') => hodnota.push('\n'),
                Some('t') => hodnota.push('\t'),
                Some('r') => hodnota.push('\r'),
                Some(d) => {
                    if d != '\\' {
                        hodnota.push('\\');
                    }
                    hodnota.push(d);
                }
                None => hodnota.push('\\'),
            }
        } else {
            hodnota.push(c);
        }
    }
    // argumenty
    let mut argv: Vec<String> = Vec::new();
    let mut a = String::new();
    let (mut v_uvodzovkach, mut je) = (false, false);
    let mut z = hodnota.chars().peekable();
    while let Some(c) = z.next() {
        match c {
            '"' => {
                v_uvodzovkach = !v_uvodzovkach;
                je = true;
            }
            '\\' if v_uvodzovkach && matches!(z.peek(), Some('"' | '`' | '$' | '\\')) => {
                a.push(z.next().unwrap_or('\\'));
            }
            ' ' | '\t' if !v_uvodzovkach => {
                if je {
                    argv.push(std::mem::take(&mut a));
                    je = false;
                }
            }
            _ => {
                a.push(c);
                je = true;
            }
        }
    }
    if v_uvodzovkach {
        return None;
    }
    if je {
        argv.push(a);
    }
    // kódy polí: samostatný kód preč, %% → %, iné kódy v argumente preč
    let argv: Vec<String> = argv
        .into_iter()
        .filter(|x| !(x.len() == 2 && x.starts_with('%') && x != "%%"))
        .map(|x| {
            let mut o = String::new();
            let mut z = x.chars();
            while let Some(c) = z.next() {
                if c == '%' {
                    if let Some(d) = z.next()
                        && d == '%'
                    {
                        o.push('%');
                    }
                } else {
                    o.push(c);
                }
            }
            o
        })
        .collect();
    (!argv.is_empty() && !argv[0].is_empty()).then_some(argv)
}

/// R419: kľúč balíka – FNV-1a 64 z riadka „meno\tveľkosť\tčas zmeny“ (16 číslic hex). Zmenený balík (iná veľkosť
/// alebo čas) dostane nový kľúč; meno balíka sa nikam nepíše (ani do dátového obrazu).
fn kluc_doplnku(meno: &str, velkost: u64, cas: i64) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in format!("{meno}\t{velkost}\t{cas}").bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// R416/R419: balíky `.deb` v priečinku doplnkov (zoradené podľa mena) s kľúčmi.
pub(crate) fn doplnky_v_priecinku(priecinok: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let mut balicky: Vec<PathBuf> = fs::read_dir(priecinok)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("deb")) && p.is_file())
        .collect();
    balicky.sort();
    let mut v = Vec::new();
    for b in balicky {
        let m = fs::metadata(&b)?;
        let meno = b.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default();
        v.push((kluc_doplnku(&meno, m.len(), m.mtime()), b));
    }
    Ok(v)
}

/// R419: vrstvy súkromných doplnkov v dátovom obraze – `doplnky/<kľúč>` (bez nedokončených `.novy`), zoradené;
/// a ak ešte ostal, starý spoločný priečinok `vrstva/` (R416).
fn vrstvy_doplnkov(data: &str) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(format!("{data}/doplnky"))
        .map(|d| {
            d.flatten()
                .filter(|e| e.path().is_dir())
                .filter_map(|e| e.file_name().to_str().map(str::to_string))
                .filter(|m| je_kluc_doplnku(m))
                .map(|m| format!("{data}/doplnky/{m}"))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    if Path::new(&format!("{data}/vrstva")).is_dir() {
        v.push(format!("{data}/vrstva"));
    }
    v
}

fn je_kluc_doplnku(m: &str) -> bool {
    m.len() == 16 && m.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Rezerva voľného miesta v dátovom obraze po rozbalení doplnku (nastavenia, moduly a zväzok kľúčov aplikácií).
const REZERVA_DOPLNKOV: u64 = 32 * 1024 * 1024;

/// R416/R419: zosúladí doplnky v dátovom obraze s priečinkom doplnkov na nosiči – nový alebo zmenený balík rozbalí
/// (`dpkg-deb -x` z obrazu Debianu v chroote obrazu – schválená výnimka hybridu) do vlastného priečinka
/// `doplnky/<kľúč>`, priečinky balíkov, ktoré na nosiči už nie sú, zmaže. Pred rozbalením overí miesto podľa
/// `Installed-Size`; balík, ktorý sa nezmestí alebo nerozbalí, preskočí s upozornením (ostatné pokračujú). Beží
/// v priestore pripojení pomocníka pred priestorom PID. Vráti (rozbalené, odstránené). Mená balíkov sa nikam nepíšu.
fn nainstaluj_doplnky(priecinok: &Path, data: &str, obraz: &str) -> io::Result<(usize, usize)> {
    let balicky = doplnky_v_priecinku(priecinok)?;
    let ciel = format!("{data}/doplnky");
    fs::DirBuilder::new().recursive(true).mode(0o755).create(&ciel)?;
    // R416 → R419: spoločná vrstva sa nahradí vrstvami po balíkoch (rozbalia sa nižšie znova)
    for stare in ["vrstva", "vrstva.novy", "vrstva.stara"] {
        let c = format!("{data}/{stare}");
        if Path::new(&c).exists() {
            fs::remove_dir_all(&c)?;
        }
    }
    let _ = fs::remove_file(format!("{data}/.orchidea/doplnky.txt"));
    let mut odstranene = 0;
    for e in fs::read_dir(&ciel)?.flatten() {
        let m = e.file_name().to_string_lossy().into_owned();
        if !balicky.iter().any(|(k, _)| *k == m) {
            if je_kluc_doplnku(&m) {
                odstranene += 1;
            }
            let p = e.path();
            if p.is_dir() { fs::remove_dir_all(&p)? } else { fs::remove_file(&p)? }
        }
    }
    let chybaju: Vec<(usize, &String, &PathBuf)> = balicky
        .iter()
        .enumerate()
        .filter(|(_, (k, _))| !Path::new(&format!("{ciel}/{k}")).is_dir())
        .map(|(i, (k, b))| (i + 1, k, b))
        .collect();
    if chybaju.is_empty() {
        if odstranene > 0 {
            sys::zapis_vyrovnavacie();
        }
        return Ok((0, odstranene));
    }
    // chroot obrazu: cieľ do /mnt, balíky do /media (len na čítanie), /tmp v pamäti, /dev zo správcu systému
    let pripojenia = [
        (ciel.clone(), format!("{obraz}/mnt"), sys::MS_BIND, None),
        (cesta_text(priecinok)?, format!("{obraz}/media"), sys::MS_BIND, None),
        ("tmpfs".into(), format!("{obraz}/tmp"), sys::MS_NOSUID | sys::MS_NODEV, Some("mode=1777,size=64m")),
        ("/dev".into(), format!("{obraz}/dev"), sys::MS_BIND | sys::MS_REC, None),
    ];
    let dpkg = |argumenty: &[&str]| -> io::Result<std::process::Output> {
        Command::new("/proc/self/exe")
            .args(["--hybrid-chroot", obraz, "--", "/usr/bin/dpkg-deb"])
            .args(argumenty)
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
    };
    let mut pripojene: Vec<String> = Vec::new();
    let mut rozbalene = 0;
    let vysledok = (|| -> io::Result<()> {
        for (zdroj, ciel_p, priznaky, volby) in &pripojenia {
            let typ = if zdroj == "tmpfs" { "tmpfs" } else { "" };
            sys::pripoj_volby(zdroj, ciel_p, typ, *priznaky, *volby)?;
            pripojene.push(ciel_p.clone());
        }
        sys::pripoj_volby(
            "none",
            &format!("{obraz}/media"),
            "",
            MS_REMOUNT | sys::MS_BIND | sys::MS_RDONLY,
            None,
        )?;
        for (c, k, b) in &chybaju {
            let meno = b.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default();
            let subor = format!("/media/{meno}");
            // miesto: Installed-Size (KiB) + 10 % na bloky súborového systému + rezerva
            let treba = dpkg(&["-f", &subor, "Installed-Size"])
                .ok()
                .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u64>().ok())
                .map(|kib| kib * 1024 / 10 * 11);
            if let (Some(t), Ok(volne)) = (treba, sys::volne_bajty(&ciel))
                && t + REZERVA_DOPLNKOV > volne
            {
                posli(&Sprava::Pozor(format!(
                    "súkromný doplnok č. {c}: treba ~{} MiB, v dátovom obraze voľných {} MiB – preskočený \
                     (väčší dátový obraz: data_mb= v HYBRID.TXT a zmazať HYBRID/data.img)",
                    (t + REZERVA_DOPLNKOV) >> 20,
                    volne >> 20
                )));
                continue;
            }
            let novy = format!("{ciel}/{k}.novy");
            fs::DirBuilder::new().mode(0o755).create(&novy)?;
            let ok = dpkg(&["-x", &subor, &format!("/mnt/{k}.novy")]).is_ok_and(|o| o.status.success());
            if ok {
                fs::rename(&novy, format!("{ciel}/{k}"))?;
                rozbalene += 1;
            } else {
                let _ = fs::remove_dir_all(&novy);
                posli(&Sprava::Pozor(format!("súkromný doplnok č. {c} sa nerozbalil – preskočený")));
            }
        }
        Ok(())
    })();
    for c in pripojene.iter().rev() {
        if sys::odpoj_s(c, false).is_err() {
            let _ = sys::odpoj_s(c, true);
        }
    }
    sys::zapis_vyrovnavacie();
    vysledok?;
    Ok((rozbalene, odstranene))
}

/// `klic --hybrid-chroot <koreň> -- program …` – pomocný proces: chroot do koreňa a nahradí sa programom (R416).
pub fn chroot_a_spusti(argumenty: &[String]) -> i32 {
    use std::os::unix::process::CommandExt;
    let Some(i) = argumenty.iter().position(|a| a == "--") else { return 2 };
    let (Some(koren), Some(program)) = (argumenty.get(2), argumenty.get(i + 1)) else { return 2 };
    if sys::ucinny_pouzivatel() != 0
        || std::os::unix::fs::chroot(koren).is_err()
        || std::env::set_current_dir("/").is_err()
    {
        return 125;
    }
    let e = Command::new(program).args(&argumenty[i + 2..]).exec();
    eprintln!("klic --hybrid-chroot: {program}: {e}");
    127
}

// ---------------------------------------------------------------------------------------------------------------
// F4: diaľkový ovládač televízora (CEC) → virtuálna klávesnica uinput pre aplikáciu (R412–R414)
// ---------------------------------------------------------------------------------------------------------------

/// Meno virtuálnej klávesnice (vidno ho v hybride v /proc/bus/input/devices).
pub const MENO_KLAVESNICE: &str = "ORCHIDEA ovladac TV";
const UI_SET_EVBIT: c_ulong = 0x4004_5564;
const UI_SET_KEYBIT: c_ulong = 0x4004_5565;
const UI_DEV_SETUP: c_ulong = 0x405C_5503;
const UI_DEV_CREATE: c_ulong = 0x5501;
const UI_DEV_DESTROY: c_ulong = 0x5502;
const UI_GET_SYSNAME_64: c_ulong = 0x8040_552C;
const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
pub const KEY_PAUSECD: u16 = 201;
const UI_SET_RELBIT: c_ulong = 0x4004_5566;
/// EVIOCGRAB – výhradné čítanie vstupného zariadenia (input.h, _IOW('E', 0x90, int)).
const EVIOCGRAB: c_ulong = 0x4004_4590;
/// R423: relatívne osi myši – X, Y, HWHEEL, WHEEL, WHEEL_HI_RES, HWHEEL_HI_RES (input-event-codes.h).
const OSI_MYSI: [u16; 6] = [0, 1, 6, 8, 11, 12];

/// R423: kláves, ktorý virtuálne zariadenie má a KLÍČ ho prepošle: klávesnica 1–255, tlačidlá myši 0x110–0x117
/// a „multimediálne“ klávesy diaľkových ovládačov 0x160–0x2bf (KEY_OK, KEY_INFO, kanály …). Nie tlačidlá
/// joystickov, tabletov a dotykových plôch (0x120–0x15f, 0x2c0–) – libinput by zariadenie zaradil inak.
fn je_kluc_preposielany(k: u16) -> bool {
    matches!(k, 1..=0xff | 0x110..=0x117 | 0x160..=0x2bf)
}

/// `struct uinput_setup` (linux/uinput.h)
#[repr(C)]
#[derive(Clone, Copy)]
struct UinputSetup {
    bustype: u16,
    vendor: u16,
    product: u16,
    version: u16,
    name: [u8; 80],
    ff_effects_max: u32,
}

/// R412: tlačidlo ovládača TV (kód „User Control“ z normy HDMI-CEC 1.4, tabuľka UI command) → kláves Linuxu
/// (`linux/input-event-codes.h`). Domov (Root Menu, 0x09) sa aplikácii neposiela – dlhé Domov ukončí hybrid (R413).
pub fn kluc_z_cec(kod: u8) -> Option<u16> {
    Some(match kod {
        0x00 => 28,                               // Select → Enter
        0x01 => 103,                              // hore
        0x02 => 108,                              // dole
        0x03 => 105,                              // vľavo
        0x04 => 106,                              // vpravo
        0x0D => 1,                                // Exit (Späť) → Escape
        0x20 => 11,                               // 0
        0x21..=0x29 => u16::from(kod - 0x20) + 1, // 1–9 → KEY_1 (2) … KEY_9 (10)
        0x30 => 104,                              // kanál hore → Page Up
        0x31 => 109,                              // kanál dole → Page Down
        0x41 => 115,                              // hlasitosť +
        0x42 => 114,                              // hlasitosť −
        0x43 => 113,                              // stlmiť
        0x44 => 200,                              // Play → KEY_PLAYCD
        0x45 => 166,                              // Stop → KEY_STOPCD
        0x46 => KEY_PAUSECD,                      // Pause
        0x48 => 168,                              // pretáčanie späť
        0x49 => 208,                              // pretáčanie dopredu
        0x4B => 163,                              // ďalší
        0x4C => 165,                              // predošlý
        0x61 => 164,                              // Play/Pause
        _ => return None,
    })
}

/// R413: Domov (Root Menu) 3× do 3 s – podržané tlačidlo televízor opakuje, preto to platí aj pre dlhé stlačenie –
/// ukončí aplikáciu (SIGTERM, po 5 s SIGKILL, R407).
const DOMOV_STLACENI: usize = 3;
const DOMOV_OKNO: Duration = Duration::from_secs(3);
/// CEC UI command Root Menu (tlačidlo Domov) a Exit (Späť) – HDMI-CEC 1.4, „User Control Codes“.
const CEC_DOMOV: u8 = 0x09;
const CEC_SPAT: u8 = 0x0D;
/// R425: Späť súvisle – najväčšia medzera medzi stlačeniami (televízor pri podržaní opakuje „User Control Pressed“,
/// podľa CEC 1.4 každých 200–500 ms) a ako dlho spolu
const SPAT_MEDZERA: Duration = Duration::from_millis(800);
const SPAT_NUDZA: Duration = Duration::from_secs(3);
/// R425: pri písaní číslicami Späť maže – dlhšie, aby zmazanie slova neukončilo aplikáciu
const SPAT_PRI_PISANI: Duration = Duration::from_secs(6);

/// R425: ďalšie stlačenie Späť; `true` = súvisle (medzery ≤ 0,8 s) aspoň `potrebne` – núdzové ukončenie.
fn nudzove_spat(rad: &mut Option<(Instant, Instant)>, teraz: Instant, potrebne: Duration) -> bool {
    let zaciatok = match *rad {
        Some((z, posledne)) if teraz.duration_since(posledne) <= SPAT_MEDZERA => z,
        _ => teraz,
    };
    if teraz.duration_since(zaciatok) >= potrebne {
        *rad = None;
        return true;
    }
    *rad = Some((zaciatok, teraz));
    false
}

/// R413 (2. 12.): pokus Domov po slovensky – počet stlačení, trvanie a medzery; `None` = žiadny pokus.
fn pokus_domov_text(stlacenia: &[Instant], rozpoznany: bool) -> Option<String> {
    let (prve, posledne) = (stlacenia.first()?, stlacenia.last()?);
    let s = |d: Duration| format!("{:.1}", d.as_secs_f64()).replace('.', ",");
    let medzery: Vec<String> = stlacenia.windows(2).map(|w| s(w[1].duration_since(w[0]))).collect();
    let medzery =
        if medzery.is_empty() { String::new() } else { format!(", medzery {} s", medzery.join(" · ")) };
    Some(format!(
        "hybrid: Domov {}× za {} s{medzery} – {}",
        stlacenia.len(),
        s(posledne.duration_since(*prve)),
        if rozpoznany { "koniec na žiadosť (R413)" } else { "nerozpoznané (treba 3× do 3 s)" }
    ))
}

/// 2. 12.: súčet prijatých kódov CEC počas hybridu (len čísla UI command, šestnástkovo) – čo televízor posiela.
fn sucet_cec(kody: &std::collections::BTreeMap<u8, u32>) -> Option<String> {
    if kody.is_empty() {
        return None;
    }
    let t: Vec<String> = kody.iter().map(|(k, n)| format!("{k:02x}×{n}")).collect();
    Some(format!("hybrid: tlačidlá CEC počas hybridu (kód×počet): {}", t.join(" ")))
}

/// Virtuálna klávesnica uinput (uinput(4) – vlastný klient): vzniká pred hybridom, aby jej `input/event*` bolo v /dev
/// hybridu aj v databáze udev; zánik = zariadenie zmizne.
#[derive(Debug)]
struct Klavesnica {
    f: File,
}

impl Klavesnica {
    /// Vytvorí klávesnicu ovládača TV a počká na jej `/dev/input/eventN`.
    fn vytvor() -> io::Result<(Klavesnica, String)> {
        Klavesnica::vytvor_s_menom(MENO_KLAVESNICE)
    }

    /// R423: klávesnica a myš v jednom (klávesy z `je_kluc_preposielany`, tlačidlá a osi myši) – libinput ju vezme
    /// ako klávesnicu aj ukazovateľ; doň KLÍČ preposiela aj fyzické vstupy. Iné meno = skúšobné zariadenie v CI.
    fn vytvor_s_menom(meno: &str) -> io::Result<(Klavesnica, String)> {
        let f = OpenOptions::new().write(true).open("/dev/uinput")?;
        let fd = f.as_raw_fd();
        sys::ioctl_cislo(fd, UI_SET_EVBIT, c_ulong::from(EV_KEY))?;
        for k in (1..=0x2ffu16).filter(|&k| je_kluc_preposielany(k)) {
            sys::ioctl_cislo(fd, UI_SET_KEYBIT, c_ulong::from(k))?;
        }
        sys::ioctl_cislo(fd, UI_SET_EVBIT, c_ulong::from(EV_REL))?;
        for o in OSI_MYSI {
            sys::ioctl_cislo(fd, UI_SET_RELBIT, c_ulong::from(o))?;
        }
        let mut nastavenie = UinputSetup {
            bustype: 0x06,   // BUS_VIRTUAL
            vendor: 0x4F52,  // „OR“
            product: 0x4344, // „CD“
            version: 1,
            name: [0; 80],
            ff_effects_max: 0,
        };
        let m = &meno.as_bytes()[..meno.len().min(79)];
        nastavenie.name[..m.len()].copy_from_slice(m);
        sys::ioctl_struct(fd, UI_DEV_SETUP, &mut nastavenie)?;
        sys::ioctl_cislo(fd, UI_DEV_CREATE, 0)?;
        let k = Klavesnica { f };
        let mut meno = [0u8; 64];
        sys::ioctl_struct(fd, UI_GET_SYSNAME_64, &mut meno)?;
        let vstup = String::from_utf8_lossy(meno.split(|&b| b == 0).next().unwrap_or(&[])).into_owned();
        // jadro vytvorí inputN/eventN a uzol v /dev asynchrónne – najviac 2 s
        let od = Instant::now();
        while od.elapsed() < Duration::from_secs(2) {
            let udalost = fs::read_dir(format!("/sys/devices/virtual/input/{vstup}"))
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .find(|m| m.starts_with("event"));
            if let Some(e) = udalost
                && Path::new("/dev/input").join(&e).exists()
            {
                return Ok((k, e));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Err(io::Error::other(format!("uinput {vstup}: /dev/input/event* sa neobjavil")))
    }

    /// R424: kláves, s Shiftom (veľké písmeno, @, _, :, !, ?) alebo bez.
    fn napis(&mut self, kluc: u16, shift: bool) -> io::Result<()> {
        let mut u = Vec::new();
        if shift {
            u.push((EV_KEY, KEY_LEFTSHIFT, 1));
        }
        u.extend([(EV_KEY, kluc, 1), (EV_SYN, 0, 0), (EV_KEY, kluc, 0)]);
        if shift {
            u.push((EV_KEY, KEY_LEFTSHIFT, 0));
        }
        u.push((EV_SYN, 0, 0));
        self.posli(&u)
    }

    /// Zapíše udalosti (typ, kód, hodnota) naraz – skúška myši v CI (F7 b).
    fn posli(&mut self, udalosti: &[(u16, u16, i32)]) -> io::Result<()> {
        let b: Vec<u8> = udalosti.iter().flat_map(|&(t, k, h)| udalost_vstupu(t, k, h)).collect();
        self.f.write_all(&b)
    }

    /// Stlačí a pustí kláves (CEC hlási len stlačenie).
    fn stlac(&mut self, kluc: u16) -> io::Result<()> {
        let mut b = Vec::with_capacity(96);
        for (typ, kod, hodnota) in [(EV_KEY, kluc, 1), (EV_SYN, 0, 0), (EV_KEY, kluc, 0), (EV_SYN, 0, 0)] {
            b.extend(udalost_vstupu(typ, kod, hodnota));
        }
        self.f.write_all(&b)
    }
}

impl Drop for Klavesnica {
    fn drop(&mut self) {
        let _ = sys::ioctl_cislo(self.f.as_raw_fd(), UI_DEV_DESTROY, 0);
    }
}

/// R423: v hybride len virtuálne vstupy – fyzické klávesnice, myši a IR KLÍČ chytí výhradne (EVIOCGRAB) a ich
/// udalosti prepošle do virtuálnej klávesnice a myši. Libinput v hybride vidí stále to isté zariadenie, preto
/// funguje aj zariadenie zapojené za behu (libinput bez démona udev o nových zariadeniach nevie). Vlákno čaká
/// v poll() – bez vstupov nič nerobí (chladný systém). Mená zariadení sa nepíšu (len eventN a druh).
#[derive(Debug)]
struct Preposielanie {
    stop: Option<std::io::PipeWriter>,
    vlakno: Option<std::thread::JoinHandle<()>>,
    hlasenia: Arc<Mutex<Vec<String>>>,
    /// R425: na niektorej klávesnici stlačené Ctrl+Alt+Backspace – KLÍČ ukončí hybrid
    nudza: Arc<AtomicBool>,
}

impl Preposielanie {
    /// `ciel` = zápis do virtuálneho zariadenia, `vlastny` = jeho eventN (nepreposiela sa sám do seba).
    fn spusti(ciel: File, vlastny: String) -> io::Result<Preposielanie> {
        const IN_ATTRIB: u32 = 0x4;
        const IN_CREATE: u32 = 0x100;
        const IN_DELETE: u32 = 0x200;
        let (citac, pisac) = std::io::pipe()?;
        let sledovanie = sys::sleduj_priecinok("/dev/input", IN_CREATE | IN_DELETE | IN_ATTRIB)?;
        let hlasenia = Arc::new(Mutex::new(Vec::new()));
        let nudza = Arc::new(AtomicBool::new(false));
        let (h, nz) = (hlasenia.clone(), nudza.clone());
        let vlakno = std::thread::Builder::new()
            .name("hybrid-vstupy".into())
            .spawn(move || preposielaj(ciel, &vlastny, citac, sledovanie, &h, &nz))?;
        Ok(Preposielanie { stop: Some(pisac), vlakno: Some(vlakno), hlasenia, nudza })
    }

    /// R425: bolo na fyzickej klávesnici stlačené Ctrl+Alt+Backspace?
    fn nudza(&self) -> bool {
        self.nudza.load(Ordering::SeqCst)
    }

    fn hlasenia(&self) -> Vec<String> {
        std::mem::take(&mut *crate::posledna_sanca::zamkni(&self.hlasenia))
    }
}

impl Drop for Preposielanie {
    fn drop(&mut self) {
        drop(self.stop.take()); // zatvorená rúra = koniec vlákna; zariadenia sa pustia (zatvorením)
        if let Some(v) = self.vlakno.take() {
            let _ = v.join();
        }
    }
}

/// Fyzické zariadenie, ktoré KLÍČ práve preposiela: eventN, otvorený súbor (výhradne) a stlačené klávesy (pri
/// vytiahnutí sa pustia, aby v aplikácii neostali „visieť“).
struct Fyzicke {
    meno: String,
    f: File,
    stlacene: std::collections::BTreeSet<u16>,
}

/// Veľkosť `struct input_event` (čas má šírku `long` jadra).
const UDALOST_B: usize = 2 * (usize::BITS as usize / 8) + 8;

fn preposielaj(
    mut ciel: File,
    vlastny: &str,
    stop: std::io::PipeReader,
    mut sledovanie: File,
    hlasenia: &Mutex<Vec<String>>,
    nudza: &AtomicBool,
) {
    let hlas = |t: String| {
        let mut h = crate::posledna_sanca::zamkni(hlasenia);
        h.push(t);
    };
    let mut zariadenia: Vec<Fyzicke> = Vec::new();
    let mut odmietnute: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut buf = vec![0u8; UDALOST_B * 64];
    let mut obnov = true;
    loop {
        if obnov {
            obnov = false;
            zosulad_vstupy(&mut zariadenia, &mut odmietnute, vlastny, &mut ciel, &hlas);
        }
        let mut fds = vec![stop.as_raw_fd(), sledovanie.as_raw_fd()];
        fds.extend(zariadenia.iter().map(|z| z.f.as_raw_fd()));
        let Ok(pripravene) = sys::cakaj_na_citanie(&fds, None) else { break };
        if pripravene[0] {
            break;
        }
        if pripravene[1] {
            while matches!(sledovanie.read(&mut buf), Ok(n) if n > 0) {}
            obnov = true;
        }
        let mut odpojene = Vec::new();
        for (i, z) in zariadenia.iter_mut().enumerate() {
            if !pripravene[2 + i] {
                continue;
            }
            match z.f.read(&mut buf) {
                Ok(0) => odpojene.push(i),
                Ok(n) => {
                    let von = filtruj_udalosti(&buf[..n - n % UDALOST_B], &mut z.stlacene);
                    if !von.is_empty() {
                        let _ = ciel.write_all(&von);
                    }
                    if je_nudzova_kombinacia(&z.stlacene) {
                        nudza.store(true, Ordering::SeqCst);
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(_) => odpojene.push(i), // ENODEV – zariadenie vytiahnuté
            }
        }
        for i in odpojene.into_iter().rev() {
            let z = zariadenia.remove(i);
            pusti_klavesy(&mut ciel, &z.stlacene);
            hlas(format!("vstup {} odpojený", z.meno));
            obnov = true;
        }
    }
    for z in &zariadenia {
        pusti_klavesy(&mut ciel, &z.stlacene);
    }
}

/// Zosúladí preposielané zariadenia s `/dev/input`: nové klávesnice, myši a ovládače chytí, zmiznuté odoberie.
fn zosulad_vstupy(
    zariadenia: &mut Vec<Fyzicke>,
    odmietnute: &mut std::collections::BTreeSet<String>,
    vlastny: &str,
    ciel: &mut File,
    hlas: &dyn Fn(String),
) {
    let mut mena: Vec<String> = fs::read_dir("/dev/input")
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|m| m.starts_with("event"))
                .collect()
        })
        .unwrap_or_default();
    mena.sort();
    zariadenia.retain(|z| {
        let je = mena.contains(&z.meno);
        if !je {
            pusti_klavesy(ciel, &z.stlacene);
            hlas(format!("vstup {} odpojený", z.meno));
        }
        je
    });
    odmietnute.retain(|m| mena.contains(m));
    for m in mena {
        if m == vlastny || odmietnute.contains(&m) || zariadenia.iter().any(|z| z.meno == m) {
            continue;
        }
        let sys_cesta = Path::new("/sys/class/input").join(&m).join("device/capabilities");
        let citaj = |s: &str| fs::read_to_string(sys_cesta.join(s)).unwrap_or_default();
        let Some(druh) = druh_vstupu(&citaj("ev"), &citaj("key"), &citaj("rel"), usize::BITS) else {
            odmietnute.insert(m);
            continue;
        };
        let f = OpenOptions::new()
            .read(true)
            .custom_flags(0o4000) // O_NONBLOCK
            .open(Path::new("/dev/input").join(&m));
        let Ok(f) = f else { continue }; // uzol ešte nemá práva – ďalšia udalosť inotify
        if sys::ioctl_cislo(f.as_raw_fd(), EVIOCGRAB, 1).is_err() {
            odmietnute.insert(m.clone());
            hlas(format!("vstup {m} ({druh}) má iný program výhradne – nepreposiela sa"));
            continue;
        }
        hlas(format!("vstup {m} ({druh}) → hybrid"));
        zariadenia.push(Fyzicke { meno: m, f, stlacene: std::collections::BTreeSet::new() });
    }
}

/// R425: Ctrl+Alt+Backspace (ľavé alebo pravé Ctrl a Alt) – núdzové ukončenie hybridu z USB klávesnice.
fn je_nudzova_kombinacia(stlacene: &std::collections::BTreeSet<u16>) -> bool {
    const CTRL: [u16; 2] = [29, 97];
    const ALT: [u16; 2] = [56, 100];
    stlacene.contains(&KEY_BACKSPACE)
        && CTRL.iter().any(|k| stlacene.contains(k))
        && ALT.iter().any(|k| stlacene.contains(k))
}

/// Druh vstupu, ktorý sa preposiela (klávesnica / myš / ovládač), alebo `None` (dotyková plocha, joystick, iné).
fn druh_vstupu(ev: &str, key: &str, rel: &str, sirka: u32) -> Option<&'static str> {
    let ma = |maska: &str, b: u32| bit_masky(maska, sirka, b);
    let mys = ma(ev, u32::from(EV_REL)) && ma(rel, 0) && ma(rel, 1);
    let kluce = ma(ev, u32::from(EV_KEY)) && (1..0x100).any(|k| ma(key, k));
    let absolutne = ma(ev, 3); // EV_ABS – dotyk, tablet, joystick: osi sa do myši nedajú previesť
    match (kluce, mys, absolutne) {
        (_, true, _) => Some(if kluce { "klávesnica a myš" } else { "myš" }),
        (true, false, false) => Some(if (1..32).all(|k| ma(key, k)) { "klávesnica" } else { "ovládač" }),
        _ => None,
    }
}

/// R423: z prečítaných udalostí nechá len klávesy a tlačidlá, ktoré virtuálne zariadenie má, relatívne osi myši
/// a SYN_REPORT za nimi; opakovanie klávesu (hodnota 2) zahodí – opakuje si ho Wayland sám. Sleduje stlačené.
fn filtruj_udalosti(b: &[u8], stlacene: &mut std::collections::BTreeSet<u16>) -> Vec<u8> {
    let w = usize::BITS as usize / 8;
    let mut von = Vec::new();
    let mut nieco = false;
    for u in b.chunks_exact(UDALOST_B) {
        let typ = u16::from_ne_bytes([u[2 * w], u[2 * w + 1]]);
        let kod = u16::from_ne_bytes([u[2 * w + 2], u[2 * w + 3]]);
        let hodnota = i32::from_ne_bytes([u[2 * w + 4], u[2 * w + 5], u[2 * w + 6], u[2 * w + 7]]);
        let nechat = match typ {
            EV_SYN => {
                let n = kod == 0 && nieco;
                if n {
                    nieco = false;
                }
                n
            }
            EV_KEY if je_kluc_preposielany(kod) && (hodnota == 0 || hodnota == 1) => {
                if hodnota == 1 {
                    stlacene.insert(kod);
                } else {
                    stlacene.remove(&kod);
                }
                nieco = true;
                true
            }
            EV_REL if OSI_MYSI.contains(&kod) => {
                nieco = true;
                true
            }
            _ => false,
        };
        if nechat {
            von.extend(udalost_vstupu(typ, kod, hodnota));
        }
    }
    von
}

/// Pustí stlačené klávesy (zariadenie vytiahnuté alebo koniec preposielania).
fn pusti_klavesy(ciel: &mut File, stlacene: &std::collections::BTreeSet<u16>) {
    if stlacene.is_empty() {
        return;
    }
    let mut b = Vec::new();
    for &k in stlacene {
        b.extend(udalost_vstupu(EV_KEY, k, 0));
    }
    b.extend(udalost_vstupu(EV_SYN, 0, 0));
    let _ = ciel.write_all(&b);
}

/// `struct input_event`: čas (jadro ho pri zápise do uinput nahradí vlastným) + typ, kód, hodnota; čas má šírku
/// `long` jadra (24 B na 64-bitovom, 16 B na 32-bitovom).
fn udalost_vstupu(typ: u16, kod: u16, hodnota: i32) -> Vec<u8> {
    let mut v = vec![0u8; 2 * (usize::BITS as usize / 8)];
    v.extend(typ.to_ne_bytes());
    v.extend(kod.to_ne_bytes());
    v.extend(hodnota.to_ne_bytes());
    v
}

fn odpoj_nosic() {
    if sys::odpoj(NOSIC).is_err() {
        let _ = sys::odpoj_s(NOSIC, true);
    }
    sys::zapis_vyrovnavacie();
}

/// R409: HYBRID.TXT – `program=` (cesta v hybride, povinné), `argument=` a `env=MENO=hodnota` (opakovateľné),
/// `obrazovka=ŠxV` (predvolené 1920x1080), `jazyk=`, `zvuk=` (číslo karty ALSA), `data_mb=` (veľkosť nového
/// dátového obrazu, predvolené 1024), `hwdec=nie` (bez hardvérového dekodéra videa, F7),
/// `prehravac=lyra|sledovanie|debian` (knižnica prehrávača, R426, R427; predvolene Debian); `#` = poznámka.
fn nastavenie_z_hybrid_txt(text: &str) -> Result<Nastavenie, String> {
    let mut n = Nastavenie::novy("", Vec::new());
    let mut program = None;
    let mut argumenty = Vec::new();
    for (i, r) in text.lines().enumerate() {
        let r = r.trim().trim_start_matches('\u{feff}');
        if r.is_empty() || r.starts_with('#') {
            continue;
        }
        let (k, v) = r.split_once('=').ok_or(format!("{SUBOR_HYBRID}, riadok {}: chýba „=“", i + 1))?;
        let (k, v) = (k.trim(), v.trim());
        match k {
            "program" if v.starts_with('/') || v == PROGRAM_Z_DOPLNKU => program = Some(v.to_string()),
            "doplnok" if !v.is_empty() => n.doplnok = Some(v.to_string()),
            "argument" => argumenty.push(v.to_string()),
            "env" => {
                n.prostredie.push(premenna(v).map_err(|e| format!("{SUBOR_HYBRID}, riadok {}: {e}", i + 1))?)
            }
            "obrazovka" => {
                let (sirka, vyska) =
                    rozmer_z_textu(v).ok_or(format!("{SUBOR_HYBRID}: zlá obrazovka „{v}“"))?;
                n.obrazovka = Obrazovka::Drm { sirka, vyska };
            }
            "jazyk" if !v.is_empty() => n.jazyk = v.to_string(),
            "prehravac" => {
                (n.lyra, n.sledovanie) = match v.to_lowercase().as_str() {
                    "lyra" | "lýra" => (Some(PathBuf::from(LYRA_NA_NOSICI)), false),
                    "sledovanie" => (Some(PathBuf::from(SLEDOVANIE_NA_NOSICI)), true),
                    "debian" => (None, false),
                    _ => {
                        return Err(format!(
                            "{SUBOR_HYBRID}: prehravac={v} – treba prehravac=lyra, sledovanie alebo debian"
                        ));
                    }
                }
            }
            "hwdec" => {
                n.bez_hw_dekodera = match v.to_lowercase().as_str() {
                    "nie" | "no" | "0" => true,
                    "ano" | "áno" | "auto" | "1" => false,
                    _ => return Err(format!("{SUBOR_HYBRID}: hwdec={v} – treba hwdec=nie alebo hwdec=ano")),
                }
            }
            "zvuk" => {
                n.karta_zvuku =
                    Some(v.parse().map_err(|_| format!("{SUBOR_HYBRID}: zlá zvuková karta „{v}“"))?)
            }
            "data_mb" => match v.parse::<u32>() {
                Ok(mb) if (64..=4000).contains(&mb) => n.data_mb = Some(mb),
                _ => {
                    return Err(format!(
                        "{SUBOR_HYBRID}: data_mb={v} – treba 64 až 4000 (FAT32 najviac 4 GiB)"
                    ));
                }
            },
            _ => return Err(format!("{SUBOR_HYBRID}, riadok {}: neznáme alebo zlé „{k}“", i + 1)),
        }
    }
    let p =
        program.ok_or(format!("{SUBOR_HYBRID}: chýba program=/cesta/v/hybride (alebo program=doplnok)"))?;
    n.program = std::iter::once(p).chain(argumenty).collect();
    n.do_textu().map_err(|e| format!("{SUBOR_HYBRID}: {e}"))?;
    Ok(n)
}

/// Príprava vo vlákne: HYBRID.TXT priamo z oddielu FAT (bez pripojenia – na kartu sa nič nezapíše, keď súbor nie je),
/// potom pripojenie prvého oddielu spúšťacieho nosiča na čítanie aj zápis (dátový obraz) a kontrola obrazu.
fn priprav_z_nosica(spustaci: &str, priebeh: &Priebeh) -> Result<Option<Nastavenie>, String> {
    let mut f = File::open(spustaci).map_err(|e| format!("{spustaci}: {e}"))?;
    let Ok(text) = sklenik_karta::citaj_subor(&mut f, SUBOR_HYBRID) else { return Ok(None) };
    drop(f);
    let n = nastavenie_z_hybrid_txt(&String::from_utf8_lossy(&text))?;
    priprav_na_nosici(spustaci, n, priebeh).map(Some)
}

/// H37: príprava pre dlaždicu aplikácie na Domove – nastavenie z HYBRID.TXT, ak je (bez `jazyk=` jazyk Domova),
/// inak predvolené: program z doplnku (R421), obrazovka 1920×1080, jazyk Domova, prehrávač Debian.
fn priprav_pre_domov(spustaci: &str, jazyk: &str, priebeh: &Priebeh) -> Result<Nastavenie, String> {
    let text = File::open(spustaci)
        .ok()
        .and_then(|mut f| sklenik_karta::citaj_subor(&mut f, SUBOR_HYBRID).ok())
        .map(|t| String::from_utf8_lossy(&t).into_owned());
    let n = nastavenie_pre_domov(text.as_deref(), jazyk)?;
    priprav_na_nosici(spustaci, n, priebeh)
}

/// H37: nastavenie hybridu pre spustenie z Domova (`text` = obsah HYBRID.TXT, ak je).
fn nastavenie_pre_domov(text: Option<&str>, jazyk: &str) -> Result<Nastavenie, String> {
    let jazyk_txt = text.is_some_and(|t| {
        t.lines().any(|r| {
            r.trim().trim_start_matches('\u{feff}').split_once('=').is_some_and(|(k, _)| k.trim() == "jazyk")
        })
    });
    let mut n = match text {
        Some(t) => nastavenie_z_hybrid_txt(t)?,
        None => Nastavenie::novy("", vec![PROGRAM_Z_DOPLNKU.to_string()]),
    };
    if !jazyk_txt {
        n.jazyk = format!("{}.UTF-8", crate::aplikacia_hybridu::locale_jazyka(jazyk));
    }
    Ok(n)
}

/// Pripojenie nosiča s `HYBRID/` (R420), dátový obraz (R415), doplnky (R416) a knižnica prehrávača (R426–R428).
fn priprav_na_nosici(spustaci: &str, mut n: Nastavenie, priebeh: &Priebeh) -> Result<Nastavenie, String> {
    let disk = spustaci.trim_start_matches("/dev/");
    // len spúšťací nosič (na X96 USB kľúč) – nikdy iný disk, napr. vnútorná pamäť TV krabičky
    let nosic = crate::zaznam::nosic_spustaciho(Some(disk))
        .ok_or(format!("prvý oddiel FAT spúšťacieho disku {disk} sa nenašiel"))?;
    fs::create_dir_all(NOSIC).map_err(|e| format!("{NOSIC}: {e}"))?;
    // R420: `HYBRID/` najprv na veľkom oddiele FAT32 za prvým (2.–4. oddiel toho istého disku – prvý oddiel má
    // 256 MiB, od A19 1 GiB, a obraz s dátovým obrazom sa naň nezmestí), potom na prvom oddiele (R409)
    let mut hladane = Vec::new();
    let mut najdene = None;
    // kontrola karty môže práve mazať značku nečistého odpojenia na oddiele (≈ 1 s) – počkať
    let zapis = crate::kontrola_karty::ZAPIS.lock().unwrap_or_else(|e| e.into_inner());
    for (oddiel, popis) in oddiely_pre_hybrid(disk, &nosic) {
        if sys::pripoj_s_volbami(
            &format!("/dev/{oddiel}"),
            NOSIC,
            "vfat",
            sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME,
            sys::VOLBY_FAT,
        )
        .is_err()
        {
            hladane.push(format!("{popis} (nepripojený)"));
            continue;
        }
        if Path::new(NOSIC).join(OBRAZ_NA_NOSICI).is_file() {
            najdene = Some(popis);
            break;
        }
        odpoj_nosic();
        hladane.push(popis);
    }
    drop(zapis);
    let Some(kde) = najdene else {
        return Err(format!("chýba {OBRAZ_NA_NOSICI} (hľadané: {})", hladane.join(", ")));
    };
    hlas_priebeh(priebeh, format!("hybrid: obraz na nosiči – {kde}"));
    n.obraz = Path::new(NOSIC).join(OBRAZ_NA_NOSICI);
    // R415: dátový obraz vždy; keď ešte nie je, vytvorí sa tu – obrazovka ešte patrí KLÍČU, takže ukáže priebeh
    let data = Path::new(NOSIC).join(DATA_NA_NOSICI);
    if !data.exists()
        && let Err(e) = vytvor_pred_hybridom(&n, &data, priebeh)
    {
        odpoj_nosic();
        return Err(e);
    }
    n.data = Some(data);
    n.data_mb = None;
    let doplnky = Path::new(NOSIC).join(DOPLNKY_NA_NOSICI);
    n.doplnky = doplnky.is_dir().then_some(doplnky);
    // R426, R427, R428: prehravac=lyra|sledovanie – knižnica zo systému krabičky, inak z nosiča; keď nie je ani
    // jedna, Debian (spúšťač to oznámi riadkom prehrávača)
    if let Some(rel) = n.lyra.take() {
        let v_systeme = Path::new(if n.sledovanie { SLEDOVANIE_V_SYSTEME } else { LYRA_V_SYSTEME });
        match vyber_kniznicu_lyra(v_systeme, &Path::new(NOSIC).join(&rel)) {
            Some((l, odkial)) => {
                hlas_priebeh(priebeh, format!("hybrid: knižnica prehrávača {odkial}"));
                n.lyra = Some(l);
                // záznam sledovania vždy na nosič – aj pri knižnici zo systému krabičky (R428)
                n.zaznam_sledovania =
                    n.sledovanie.then(|| Path::new(NOSIC).join(ZAZNAM_SLEDOVANIA_NA_NOSICI_CESTA));
            }
            None => {
                hlas_priebeh(
                    priebeh,
                    format!(
                        "hybrid: POZOR – prehravac=…, ale knižnica nie je v systéme krabičky ani na nosiči ({}) – \
                         použije sa Debian",
                        rel.display()
                    ),
                );
                n.sledovanie = false;
            }
        }
    }
    Ok(n)
}

/// R420: oddiely spúšťacieho disku, kde sa hľadá `HYBRID/` – (zariadenie, popis pre obrazovku). Najprv 2.–4.
/// oddiel so súborovým systémom FAT32 (veľký oddiel cez zvyšok karty, ktorý vlastník vidí vo Windows – zakladá ho
/// vlákno A ako oddiel meraní servera, R271), nakoniec prvý oddiel FAT (R409). Iné disky nikdy.
pub(crate) fn oddiely_pre_hybrid(disk: &str, prvy: &crate::zaznam::Nosic) -> Vec<(String, String)> {
    let mut v = Vec::new();
    for c in 2..=4 {
        let o = crate::oddiel_merani::meno_oddielu(disk, c);
        let fat32 = File::open(format!("/dev/{o}"))
            .and_then(|mut f| crate::oddiel_merani::citaj_sektor(&mut f, 0))
            .is_ok_and(|s| je_fat32(&s));
        if fat32 {
            v.push((o, format!("{}, {c}. oddiel", prvy.popis)));
        }
    }
    v.push((prvy.oddiel.clone(), format!("{}, 1. oddiel", prvy.popis)));
    v
}

/// Zavádzací sektor FAT32: podpis 0x55AA a typ „FAT32   “ v rozšírenom bloku parametrov (posun 82, fatgen103).
fn je_fat32(s: &[u8; 512]) -> bool {
    s[510] == 0x55 && s[511] == 0xAA && &s[82..90] == b"FAT32   "
}

/// Riadok hybridu aj pre zberača? Áno okrem jednotlivých zablokovaných otázok DNS (môže ich byť veľa – súčet príde
/// na konci v riadku sprostredkovateľa DNS).
fn pre_zberaca(t: &str) -> bool {
    !t.contains("zablokované (hlásenia pádov):")
}

/// R422: záznam hybridu aj na nosiči (druhý oddiel karty, R420) – čitateľný na počítači, keď krabička pri TV nemá
/// sieť. Bez mien a ciest (riadky ako pre zberača, R405).
const ZAZNAM_NA_NOSICI: &str = "HYBRID/zaznam.txt";
const ZAZNAM_STARY: &str = "HYBRID/zaznam-stary.txt";
const ZAZNAM_NAJVIAC_B: u64 = 1 << 20;
/// Koľko riadkov počká na pripojenie nosiča (pred prípravou hybridu; krabičky bez HYBRID.TXT ich nezapíšu nikdy).
const ZAZNAM_CAKA_NAJVIAC: usize = 64;

/// R422: pripíše riadky do `HYBRID/zaznam.txt`, ak je nosič hybridu pripojený (inak `false`). Nad 1 MiB sa súbor
/// premenuje na `zaznam-stary.txt`. Riadky končia CR LF (Poznámkový blok vo Windows).
fn zapis_na_nosic(riadky: &[String]) -> bool {
    if riadky.is_empty() {
        return true;
    }
    let nosic = Path::new(NOSIC);
    if !nosic.join("HYBRID").is_dir() {
        return false;
    }
    let subor = nosic.join(ZAZNAM_NA_NOSICI);
    if fs::metadata(&subor).is_ok_and(|m| m.len() > ZAZNAM_NAJVIAC_B) {
        let _ = fs::rename(&subor, nosic.join(ZAZNAM_STARY));
    }
    let cas = cas_zaznamu(
        fs::read_to_string("/proc/uptime").ok().and_then(|t| t.split('.').next()?.parse().ok()),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs()),
    );
    let text: String = riadky.iter().map(|r| format!("{cas}  {r}\r\n")).collect();
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&subor)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .is_ok()
}

/// Čas riadka záznamu: od štartu krabičky a UTC, ak hodiny bežia (SNTP; bez siete pri TV hodiny RPi nemajú čas –
/// potom len čas od štartu).
fn cas_zaznamu(od_startu_s: Option<u64>, unix_s: Option<u64>) -> String {
    let start = od_startu_s.map_or("?".into(), |s| format!("+{}", crate::samomeranie::cas(s)));
    match unix_s.filter(|&s| s >= 1_735_689_600) {
        // od 1. 1. 2025 – inak hodiny ešte nemajú čas
        Some(s) => {
            let (r, m, d) = datum_z_dni((s / 86_400) as i64);
            let t = s % 86_400;
            format!("{start} {r:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC", t / 3600, t / 60 % 60, t % 60)
        }
        None => start,
    }
}

/// Dátum (rok, mesiac, deň) z počtu dní od 1. 1. 1970 v gregoriánskom kalendári – výpočet cez 400-ročné cykly
/// (H. Hinnant, „chrono-Compatible Low-Level Date Algorithms“, algoritmus civil_from_days).
fn datum_z_dni(dni: i64) -> (i64, u32, u32) {
    let z = dni + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let r = yoe + era * 400 + i64::from(m <= 2);
    (r, m, d)
}

/// Priebeh prípravy pre obrazovku (vlákno prípravy → hlavná slučka).
type Priebeh = Arc<std::sync::Mutex<Vec<String>>>;

fn hlas_priebeh(p: &Priebeh, t: String) {
    {
        let mut v = crate::posledna_sanca::zamkni(p);
        v.push(t);
    }
}

/// Dátový obraz pred hybridom: veľkosť podľa voľného miesta, obraz squashfs na chvíľu pripojený (mke2fs je v ňom).
fn vytvor_pred_hybridom(n: &Nastavenie, data: &Path, priebeh: &Priebeh) -> Result<(), String> {
    let volne = sys::volne_bajty(NOSIC).map(|b| b >> 20).unwrap_or(u64::MAX);
    let mb = velkost_data_mb(volne, n.data_mb)?;
    hlas_priebeh(
        priebeh,
        format!("hybrid: pripravujem dátový obraz {mb} MiB (raz – prvý štart, chvíľu to potrvá)"),
    );
    fs::create_dir_all(OBRAZ_BOD).map_err(|e| format!("{OBRAZ_BOD}: {e}"))?;
    pripoj_cez_loop(&n.obraz, OBRAZ_BOD, "squashfs", sys::MS_RDONLY | sys::MS_NOSUID | sys::MS_NODEV, true)
        .map_err(|e| format!("obraz {OBRAZ_NA_NOSICI}: {e}"))?;
    let od = Instant::now();
    let v = vytvor_datovy_obraz(data, mb, OBRAZ_BOD, &|p| {
        hlas_priebeh(priebeh, format!("hybrid: pripravujem dátový obraz: {p} %"))
    });
    if sys::odpoj(OBRAZ_BOD).is_err() {
        let _ = sys::odpoj_s(OBRAZ_BOD, true);
    }
    v.map_err(|e| format!("dátový obraz sa nevytvoril: {e}"))?;
    hlas_priebeh(
        priebeh,
        format!("hybrid: dátový obraz {mb} MiB pripravený za {:.0} s", od.elapsed().as_secs_f64()),
    );
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// `klic --hybrid` – skúška v CI a ručné spustenie (R408)
// ---------------------------------------------------------------------------------------------------------------

/// `klic --hybrid --obraz <súbor> [--vrstva <súbor|priečinok>]… [--data <súbor> [--data-mb N] [--doplnky <priečinok>]] [--bez-obrazovky ŠxV |
/// --obrazovka ŠxV] [--jazyk L] [--zvuk N] [--env K=V]… [--zaznam] [--koniec-po S] [--najviac S] -- program …`
///
/// Vypíše správy hybridu a vráti 0, ak aplikácia skončila kódom 0 (pri `--koniec-po` aj po ukončení na žiadosť).
pub fn skuska(argumenty: &[String]) -> i32 {
    let mut n = Nastavenie::novy("", Vec::new());
    let mut koniec_po: Option<Duration> = None;
    let mut s_mysou = false;
    let mut s_sms = false;
    let mut nudza_po: Option<Duration> = None;
    let mut s_fyzickou = false;
    let mut s_klavesnicou = false;
    let mut najviac = Duration::from_secs(600);
    let mut i = argumenty.iter().position(|a| a == "--hybrid").map_or(argumenty.len(), |p| p + 1);
    let chyba = |t: &str| -> i32 {
        eprintln!("klic --hybrid: {t}");
        2
    };
    while i < argumenty.len() {
        let a = argumenty[i].as_str();
        let dalsi = argumenty.get(i + 1).cloned();
        let mut s_hodnotou = |f: &mut dyn FnMut(String) -> bool| -> bool {
            i += 1;
            dalsi.clone().is_some_and(f)
        };
        let ok = match a {
            "--" => {
                n.program = argumenty[i + 1..].to_vec();
                break;
            }
            "--obraz" => s_hodnotou(&mut |v| {
                n.obraz = v.into();
                true
            }),
            "--vrstva" => s_hodnotou(&mut |v| {
                n.vrstvy.push(v.into());
                true
            }),
            "--data" => s_hodnotou(&mut |v| {
                n.data = Some(v.into());
                true
            }),
            "--data-mb" => s_hodnotou(&mut |v| v.parse().map(|mb| n.data_mb = Some(mb)).is_ok()),
            "--doplnky" => s_hodnotou(&mut |v| {
                n.doplnky = Some(v.into());
                true
            }),
            "--lyra" => s_hodnotou(&mut |v| {
                n.lyra = Some(v.into());
                true
            }),
            "--sledovanie" => s_hodnotou(&mut |v| {
                // skúška: záznam vedľa priečinka knižnice, ako na nosiči (…/lyra/sledovanie.so.2 → …/sledovanie-libmpv.txt)
                let k = PathBuf::from(&v);
                n.zaznam_sledovania =
                    k.parent().and_then(Path::parent).map(|p| p.join(ZAZNAM_SLEDOVANIA_NA_NOSICI));
                n.lyra = Some(k);
                n.sledovanie = true;
                true
            }),
            "--bez-obrazovky" | "--obrazovka" => s_hodnotou(&mut |v| {
                let Some((sirka, vyska)) = rozmer_z_textu(&v) else { return false };
                n.obrazovka = if a == "--obrazovka" {
                    Obrazovka::Drm { sirka, vyska }
                } else {
                    Obrazovka::BezObrazovky { sirka, vyska }
                };
                true
            }),
            "--jazyk" => s_hodnotou(&mut |v| {
                n.jazyk = v;
                true
            }),
            "--zvuk" => s_hodnotou(&mut |v| v.parse().map(|k| n.karta_zvuku = Some(k)).is_ok()),
            "--env" => s_hodnotou(&mut |v| premenna(&v).map(|p| n.prostredie.push(p)).is_ok()),
            "--koniec-po" => {
                s_hodnotou(&mut |v| v.parse().map(|s| koniec_po = Some(Duration::from_secs(s))).is_ok())
            }
            "--najviac" => s_hodnotou(&mut |v| v.parse().map(|s| najviac = Duration::from_secs(s)).is_ok()),
            "--zaznam" => {
                n.zaznam = true;
                true
            }
            "--klavesnica" => {
                s_klavesnicou = true;
                true
            }
            "--fyzicka" => {
                s_fyzickou = true;
                true
            }
            "--mys" => {
                s_mysou = true;
                true
            }
            "--sms" => {
                s_mysou = true;
                s_sms = true;
                true
            }
            "--nudza-po" => s_hodnotou(&mut |v| {
                v.parse()
                    .map(|s| {
                        s_fyzickou = true;
                        nudza_po = Some(Duration::from_secs(s));
                    })
                    .is_ok()
            }),
            "--weston" => s_hodnotou(&mut |v| {
                n.weston.push(v);
                true
            }),
            _ => false,
        };
        if !ok {
            return chyba(&format!("zlý argument „{a}“"));
        }
        i += 1;
    }
    if n.obraz.as_os_str().is_empty() || n.program.is_empty() {
        return chyba("treba --obraz a program za „--“");
    }
    let od = Instant::now();
    // F4: klávesnica uinput ako pri ovládači TV; po „beží“ pošle každých 0,5 s šípku dole (skúška v hybride ju číta)
    let mut klavesnica = None;
    let mut preposielanie = None;
    if s_klavesnicou || s_fyzickou || s_mysou {
        match Klavesnica::vytvor() {
            Ok((k, e)) => {
                println!("[{:6.1} s] klávesnica uinput {e} ({MENO_KLAVESNICE})", od.elapsed().as_secs_f64());
                if s_fyzickou {
                    // R423: preposielanie ako v KLÍČI; skúšobná „fyzická“ klávesnica vznikne až za behu hybridu
                    match k.f.try_clone().and_then(|c| Preposielanie::spusti(c, e.clone())) {
                        Ok(p) => preposielanie = Some(p),
                        Err(e) => return chyba(&format!("preposielanie vstupov: {e}")),
                    }
                    n.vstupy = vec![e];
                }
                klavesnica = Some(k);
            }
            Err(e) => return chyba(&format!("klávesnica uinput: {e}")),
        }
    }
    let mut fyzicka: Option<Klavesnica> = None;
    let mut bezi_od: Option<Instant> = None;
    let mut posledny_kluc = Instant::now();
    let mut beh = match Beh::spusti(&n) {
        Ok(b) => b,
        Err(e) => return chyba(&format!("pomocník sa nespustil: {e}")),
    };
    let mut ziadost = false;
    let mut kliknutia = 0u32;
    loop {
        // F7 (b): myš – 5 s po štarte aplikácie posun do stredu obrazovky, klik a písmená; potom klik každé 2 s
        if s_mysou
            && let Some(k) = klavesnica.as_mut()
            && bezi_od
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(5) + Duration::from_secs(2) * kliknutia)
            && kliknutia < 8
        {
            if kliknutia == 0 {
                for _ in 0..20 {
                    let _ = k.posli(&[(EV_REL, 0, 25), (EV_REL, 1, 18), (EV_SYN, 0, 0)]);
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            let _ = k.posli(&[(EV_KEY, 0x110, 1), (EV_SYN, 0, 0)]);
            std::thread::sleep(Duration::from_millis(60));
            let _ = k.posli(&[(EV_KEY, 0x110, 0), (EV_SYN, 0, 0)]);
            if kliknutia == 0 {
                for kl in [30u16, 48, 28] {
                    let _ = k.stlac(kl); // a, b, Enter
                }
            }
            if kliknutia == 1 && s_sms {
                // R424: Modré, 5× 2 (a b c 2 A), po 1,2 s 3 (d), po 1,2 s 5× 1 (. , - _ @), Modré → „Ad@“
                let mut p = PisanieSms::default();
                let mut tlac = |k: &mut Klavesnica, kod: u8, pauza: u64| {
                    for (kl, shift) in p.tlacidlo(kod, Instant::now()).unwrap_or_default() {
                        let _ = k.napis(kl, shift);
                    }
                    std::thread::sleep(Duration::from_millis(pauza));
                };
                tlac(k, CEC_MODRE, 100);
                for _ in 0..5 {
                    tlac(k, 0x22, 150);
                }
                std::thread::sleep(Duration::from_millis(1100));
                tlac(k, 0x23, 1200);
                for _ in 0..5 {
                    tlac(k, 0x21, 150);
                }
                tlac(k, CEC_MODRE, 0);
                println!("[{:6.1} s] písanie číslicami ovládača: Ad@ (R424)", od.elapsed().as_secs_f64());
            }
            kliknutia += 1;
            println!("[{:6.1} s] myš: klik {kliknutia}", od.elapsed().as_secs_f64());
        }
        if s_fyzickou {
            // R423: zapojenie za behu – 3 s po štarte aplikácie nové zariadenie, potom z neho šípka dole každých 0,5 s
            if fyzicka.is_none() && bezi_od.is_some_and(|t| t.elapsed() >= Duration::from_secs(3)) {
                match Klavesnica::vytvor_s_menom("ORCHIDEA skuska fyzicka") {
                    Ok((k, e)) => {
                        println!(
                            "[{:6.1} s] skúšobná fyzická klávesnica {e} (za behu)",
                            od.elapsed().as_secs_f64()
                        );
                        fyzicka = Some(k);
                    }
                    Err(e) => return chyba(&format!("skúšobná klávesnica: {e}")),
                }
            }
            if let Some(k) = fyzicka.as_mut()
                && bezi_od.is_some_and(|t| t.elapsed() < Duration::from_secs(20))
                && posledny_kluc.elapsed() >= Duration::from_millis(500)
            {
                posledny_kluc = Instant::now();
                let _ = k.stlac(kluc_z_cec(0x02).unwrap_or(108));
            }
            // R425: po `--nudza-po` s skúšobná „fyzická“ klávesnica stlačí Ctrl+Alt+Backspace
            if let (Some(k), Some(po)) = (fyzicka.as_mut(), nudza_po)
                && bezi_od.is_some_and(|t| t.elapsed() >= po)
            {
                nudza_po = None;
                let _ = k.posli(&[
                    (EV_KEY, 29, 1),
                    (EV_SYN, 0, 0),
                    (EV_KEY, 56, 1),
                    (EV_SYN, 0, 0),
                    (EV_KEY, KEY_BACKSPACE, 1),
                    (EV_SYN, 0, 0),
                ]);
                std::thread::sleep(Duration::from_millis(80));
                let _ =
                    k.posli(&[(EV_KEY, KEY_BACKSPACE, 0), (EV_KEY, 56, 0), (EV_KEY, 29, 0), (EV_SYN, 0, 0)]);
                println!("[{:6.1} s] skúšobná klávesnica: Ctrl+Alt+Backspace", od.elapsed().as_secs_f64());
            }
            if let Some(p) = &preposielanie {
                for t in p.hlasenia() {
                    println!("[{:6.1} s] {t}", od.elapsed().as_secs_f64());
                }
                if !ziadost && p.nudza() {
                    println!(
                        "[{:6.1} s] hybrid: Ctrl+Alt+Backspace na klávesnici – núdzové ukončenie aplikácie (R425)",
                        od.elapsed().as_secs_f64()
                    );
                    ziadost = true;
                    koniec_po.get_or_insert(od.elapsed());
                    beh.ukonci();
                }
            }
        } else if let Some(k) = klavesnica.as_mut()
            && bezi_od.is_some_and(|t| t.elapsed() < Duration::from_secs(20))
            && posledny_kluc.elapsed() >= Duration::from_millis(500)
        {
            posledny_kluc = Instant::now();
            let _ = k.stlac(kluc_z_cec(0x02).unwrap_or(108));
        }
        if let Some(s) = beh.cakaj(Duration::from_millis(if klavesnica.is_some() { 100 } else { 500 })) {
            if s == Sprava::Bezi {
                bezi_od = Some(Instant::now());
            }
            println!("[{:6.1} s] {}", od.elapsed().as_secs_f64(), s.popis());
            if let Sprava::Koniec { kod, .. } = s {
                match beh.pockaj_na_pomocnika() {
                    Ok(st) => println!("[{:6.1} s] pomocník skončil ({st})", od.elapsed().as_secs_f64()),
                    Err(e) => println!("[{:6.1} s] pomocník: {e}", od.elapsed().as_secs_f64()),
                }
                break if kod == 0 || (ziadost && koniec_po.is_some()) { 0 } else { 1 };
            }
        }
        let cas = od.elapsed();
        if !ziadost && (koniec_po.is_some_and(|k| cas >= k) || cas >= najviac) {
            println!(
                "[{:6.1} s] žiadosť o koniec{}",
                cas.as_secs_f64(),
                if cas >= najviac { " (časový limit)" } else { "" }
            );
            ziadost = true;
            beh.ukonci();
            if cas >= najviac {
                koniec_po = None; // limit = chyba
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn nastavenie_tam_a_spat() {
        let mut n =
            Nastavenie::novy("/karta/HYBRID/debian13-arm64.sqfs", vec!["/usr/bin/app".into(), "-x".into()]);
        n.vrstvy = vec!["/tmp/vrstva".into()];
        n.data = Some("/karta/HYBRID/data.img".into());
        n.data_mb = Some(512);
        n.doplnky = Some("/karta/HYBRID/doplnky".into());
        n.prostredie = vec![("GDK_GL".into(), "gles".into()), ("A".into(), "b=c".into())];
        n.obrazovka = Obrazovka::BezObrazovky { sirka: 1280, vyska: 720 };
        n.karta_zvuku = Some(1);
        n.zaznam = true;
        let t = n.do_textu().unwrap();
        assert!(t.ends_with("\n\n"));
        assert_eq!(Nastavenie::z_textu(&t).unwrap(), n);
        let mut zle = n.clone();
        zle.program.push("a\nb".into());
        assert!(zle.do_textu().is_err(), "nový riadok v hodnote by rozbil rúru");
        assert!(Nastavenie::z_textu("program=/x\n\n").is_err(), "bez obrazu");
        assert!(Nastavenie::z_textu("obraz=/x\n\n").is_err(), "bez programu");
        assert!(Nastavenie::z_textu("obraz=/x\nprogram=/y\nnieco=1\n\n").is_err());
        assert!(Nastavenie::z_textu("obraz=/x\nprogram=/y\nenv=ZLE MENO=1\n\n").is_err());
    }

    #[test]
    fn citanie_nastavenia_po_bajtoch() {
        use std::os::unix::net::UnixStream;
        let (mut a, b) = UnixStream::pair().unwrap();
        a.write_all(b"obraz=/x\nprogram=/y\n\nkoniec\n").unwrap();
        let mut f = File::from(std::os::fd::OwnedFd::from(b));
        assert_eq!(precitaj_nastavenie(&mut f).unwrap(), "obraz=/x\nprogram=/y\n\n");
        let mut zvysok = [0u8; 7];
        f.read_exact(&mut zvysok).unwrap();
        assert_eq!(&zvysok, b"koniec\n", "riadenie za nastavením ostalo v rúre");
    }

    #[test]
    fn spravy_tam_a_spat() {
        for s in [
            Sprava::Krok("obraz pripojený (loop0, squashfs)".into()),
            Sprava::Pozor("cgroup".into()),
            Sprava::Bezi,
            Sprava::ZablokovaneDns("o1.ingest.de.sentry.io".into()),
            Sprava::Dns { zablokovane: 3, preposlane: 120, bez_odpovede: 1 },
            Sprava::Pamat { najviac: 512 << 20, oom: 0 },
            Sprava::Aplikacia { kod: 143, poziadane: true },
            Sprava::Koniec { kod: 0, dovod: "aplikácia skončila".into() },
            Sprava::Koniec { kod: -1, dovod: String::new() },
        ] {
            assert_eq!(Sprava::z_riadka(&s.do_riadka()), Some(s.clone()), "{s:?}");
        }
        assert_eq!(Sprava::z_riadka("nieco"), None);
        assert_eq!(Sprava::z_riadka("dns 1 2"), None);
        assert_eq!(Sprava::Krok("a\nb".into()).do_riadka(), "krok a b");
    }

    #[test]
    fn rozmery_a_obrazovka() {
        assert_eq!(rozmer_z_textu("1920x1080"), Some((1920, 1080)));
        assert_eq!(rozmer_z_textu("10x10"), None);
        assert_eq!(rozmer_z_textu("1920"), None);
        let o = Obrazovka::Drm { sirka: 1920, vyska: 1080 };
        assert_eq!(Obrazovka::z_textu(&o.do_textu()), Some(o));
        assert_eq!(Obrazovka::z_textu("vga 640x480"), None);
    }

    #[test]
    fn skupiny_z_etc_group() {
        let g =
            "root:x:0:\ntty:x:5:\nvideo:x:44:\naudio:x:29:\ninput:x:995:\nrender:x:994:\naplikacia:x:1000:\n";
        assert_eq!(gid_skupiny(g, "video"), Some(44));
        assert_eq!(gid_skupiny(g, "render"), Some(994));
        assert_eq!(gid_skupiny(g, "aplikacia"), Some(1000));
        assert_eq!(gid_skupiny(g, "vid"), None);
        assert_eq!(gid_skupiny("zle", "zle"), None);
    }

    #[test]
    fn zariadenia_hybridu() {
        assert_eq!(pravidlo_zariadenia("null"), Some(("root", 0o666)));
        assert_eq!(pravidlo_zariadenia("dri/card0"), Some(("video", 0o660)));
        assert_eq!(pravidlo_zariadenia("dri/renderD128"), Some(("render", 0o660)));
        assert_eq!(pravidlo_zariadenia("input/event3"), Some(("input", 0o660)));
        assert_eq!(pravidlo_zariadenia("snd/pcmC0D0p"), Some(("audio", 0o660)));
        assert_eq!(pravidlo_zariadenia("snd/controlC0"), Some(("audio", 0o660)));
        assert_eq!(pravidlo_zariadenia("video10"), Some(("video", 0o660)));
        assert_eq!(pravidlo_zariadenia("media0"), Some(("video", 0o660)));
        assert_eq!(pravidlo_zariadenia("dma_heap/linux,cma"), Some(("video", 0o660)));
        // R402: nikdy úložiská, uinput, CEC, konzola, pamäť
        for nie in [
            "mmcblk0",
            "mmcblk0p1",
            "mmcblk1boot0",
            "sda",
            "sda1",
            "loop0",
            "loop-control",
            "nvme0n1",
            "uinput",
            "cec0",
            "cec1",
            "mem",
            "kmsg",
            "tty1",
            "console",
            "fb0",
            "watchdog",
            "i2c-1",
            "input/mice",
            "videos",
            "mediax",
            "vchiq",
            "gpiochip0",
            "hidraw0",
            "snd/seq",
        ] {
            assert_eq!(pravidlo_zariadenia(nie), None, "{nie}");
        }
    }

    #[test]
    fn databaza_udev_pre_vstupy() {
        // 64-bitové jadro: klávesnica USB (EV_SYN, EV_KEY, EV_MSC, EV_LED, EV_REP = 0x120013)
        let klav = "1000000000007 ff9f207ac14057ff febeffdfffefffff fffffffffffffffe";
        let v = udev_vlastnosti("120013", klav, "0", 64).unwrap();
        assert_eq!(v, ["ID_INPUT", "ID_INPUT_KEYBOARD", "ID_INPUT_KEY"]);
        // myš: EV_KEY, EV_REL; REL_X, REL_Y, REL_WHEEL; BTN_LEFT, BTN_RIGHT, BTN_MIDDLE
        let v = udev_vlastnosti("17", "70000 0 0 0 0", "143", 64).unwrap();
        assert_eq!(v, ["ID_INPUT", "ID_INPUT_MOUSE"]);
        // diaľkový ovládač IR (rc-core): len niektoré klávesy – šípky (103, 105, 106, 108), OK (352), Späť (158)
        let mut slova = [0u64; 6];
        for k in [103u32, 105, 106, 108, 158, 352, 28] {
            slova[(k / 64) as usize] |= 1 << (k % 64);
        }
        let maska: Vec<String> = slova.iter().rev().map(|w| format!("{w:x}")).collect();
        let v = udev_vlastnosti("3", &maska.join(" "), "0", 64).unwrap();
        assert_eq!(v, ["ID_INPUT", "ID_INPUT_KEYBOARD", "ID_INPUT_KEY"], "R412: ovládač so šípkami a OK");
        // 32-bitové jadro: rovnaká klávesnica po 32 bitoch
        assert!(
            bit_masky("fffffffe 0", 32, 33) && !bit_masky("fffffffe 0", 32, 32) && !bit_masky("1", 32, 40)
        );
        // tlačidlo napájania bez klávesov z rozsahu 1–255 okrem KEY_POWER (116) → kláves; nič → None
        assert_eq!(udev_vlastnosti("3", "10000000000000 0", "0", 64).unwrap(), ["ID_INPUT", "ID_INPUT_KEY"]);
        assert_eq!(udev_vlastnosti("1", "0", "0", 64), None);
        assert_eq!(udev_vlastnosti("", "", "", 64), None);
    }

    #[test]
    fn subor_hybrid_txt() {
        let t = "\u{feff}# hybrid\nprogram=/opt/aplikacia/spust\nargument=--cela-obrazovka\nargument=x=y\n\
                 env=GDK_GL=gles\nobrazovka=1280x720\njazyk=sk_SK.UTF-8\nzvuk=1\n\n";
        let n = nastavenie_z_hybrid_txt(t).unwrap();
        assert_eq!(n.program, ["/opt/aplikacia/spust", "--cela-obrazovka", "x=y"]);
        assert_eq!(n.prostredie, [("GDK_GL".to_string(), "gles".to_string())]);
        assert_eq!(n.obrazovka, Obrazovka::Drm { sirka: 1280, vyska: 720 });
        assert_eq!((n.jazyk.as_str(), n.karta_zvuku, n.zaznam), ("sk_SK.UTF-8", Some(1), false));
        assert_eq!(n.data_mb, None, "R415: veľkosť podľa voľného miesta (velkost_data_mb)");
        assert_eq!(nastavenie_z_hybrid_txt("program=/a\ndata_mb=2048\n").unwrap().data_mb, Some(2048));
        let p = nastavenie_z_hybrid_txt("program=/a/b\r\n").unwrap();
        assert_eq!(
            (p.obrazovka, p.jazyk.as_str()),
            (Obrazovka::Drm { sirka: 1920, vyska: 1080 }, "cs_CZ.UTF-8")
        );
        for zle in [
            "",
            "# nic\n",
            "program=/a\ndata_mb=5000\n",
            "program=/a\ndata_mb=8\n",
            "program=relativna/cesta\n",
            "program=/a\nnieco=1\n",
            "program=/a\nzvuk=x\n",
            "program=/a\nobrazovka=velka\n",
            "program=/a\nenv=ZLE MENO=1\n",
            "program\n",
        ] {
            assert!(nastavenie_z_hybrid_txt(zle).is_err(), "{zle:?}");
        }
    }

    #[test]
    fn riadenie_bez_povolenia_nic_nerobi() {
        let mut r = Riadenie::nove();
        let (k, h) = r.krok(false, None);
        assert_eq!(k, Krok::Nic);
        assert!(
            h.len() == 1 && h[0].0.starts_with("hybrid – jadro:") && !h[0].1,
            "raz riadok o jadre: {h:?}"
        );
        for _ in 0..3 {
            assert_eq!(r.krok(false, Some("/dev/neexistuje")), (Krok::Nic, Vec::new()));
            assert_eq!(r.krok(true, None), (Krok::Nic, Vec::new()));
        }
        assert!(!r.bezi());
        // povolené, ale zariadenie nie je → príprava skončí chybou, obrazovka to povie, ďalej nič
        assert_eq!(r.krok(true, Some("/dev/neexistuje-hybrid")).0, Krok::Nic);
        let mut hlasenia = Vec::new();
        for _ in 0..200 {
            let (k, h) = r.krok(true, Some("/dev/neexistuje-hybrid"));
            assert_eq!(k, Krok::Nic);
            hlasenia.extend(h);
            if !hlasenia.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(hlasenia.iter().any(|(t, obr)| *obr && t.starts_with("hybrid: nespustený")), "{hlasenia:?}");
        assert!(!r.bezi());
        assert_eq!(r.krok(true, Some("/dev/neexistuje-hybrid")), (Krok::Nic, Vec::new()), "raz za štart");
    }

    /// Všetky krabičky bez HYBRID.TXT: z karty sa len prečíta adresár (nič sa nepripojí ani nezapíše) → nič.
    #[test]
    fn karta_bez_hybrid_txt() {
        let obraz = sklenik_karta::skusobny_obraz(40);
        let cesta = std::env::temp_dir().join(format!("hybrid-karta-{}.img", std::process::id()));
        fs::write(&cesta, &obraz).unwrap();
        let mut f = File::open(&cesta).unwrap();
        assert!(sklenik_karta::citaj_nastavenie(&mut f).is_ok(), "skúšobná karta má SKLENIK.TXT");
        assert_eq!(priprav_z_nosica(cesta.to_str().unwrap(), &Priebeh::default()), Ok(None));
        let mut r = Riadenie::nove();
        r.krok(false, None); // riadok o jadre
        let mut kroky = Vec::new();
        for _ in 0..400 {
            kroky.push(r.krok(true, cesta.to_str()));
            if matches!(r.faza, Faza::Hotovo) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(matches!(r.faza, Faza::Hotovo));
        assert!(kroky.iter().all(|(k, h)| *k == Krok::Nic && h.is_empty()), "{kroky:?}");
        let _ = fs::remove_file(&cesta);
    }

    /// H37: falošný bežiaci hybrid – pomocník je `true`, správy dodá skúška.
    fn falosny_beh() -> (Beh, mpsc::Sender<Sprava>) {
        let (tx, spravy) = mpsc::channel();
        let pomocnik = Command::new("true").stdin(Stdio::null()).spawn().unwrap();
        (Beh { pomocnik, riadenie: None, spravy }, tx)
    }

    /// H336: s Domovom sa HYBRID.TXT pri štarte nespustí sám (ani keď smie a nosič je), dlaždica ide ďalej.
    #[test]
    fn h336_s_domovom_bez_automatickeho_startu() {
        let mut r = Riadenie::nove();
        assert!(r.bez_automatickeho_startu(), "prvý krok po štarte – prechod nastal");
        assert!(!r.bez_automatickeho_startu(), "raz za štart");
        assert!(r.hotovo());
        let (k, h) = r.krok(true, Some("/dev/neexistuje-h336"));
        assert_eq!(k, Krok::Nic);
        assert!(r.hotovo() && !r.bezi(), "HYBRID.TXT sa nečítal – žiadna príprava: {h:?}");
        assert!(!h.iter().any(|(t, _)| t.contains("spúšťam aplikáciu")), "{h:?}");
        r.spusti_z_domova("sk");
        assert!(!r.hotovo(), "dlaždica na Domove funguje ďalej");
        // bežiaci hybrid sa neprepína (prechod len z čakania)
        let (b, _tx) = falosny_beh();
        r.faza = Faza::Bezi(b);
        assert!(!r.bez_automatickeho_startu() && r.bezi());
    }

    /// H37: Domov → hybrid → Domov – dlaždica aplikácie spúšťa hybrid len keď smie (R410), po konci (aj po chybe
    /// prípravy) je riadenie znova „hotovo“ a Domov sa spustí; bez skutočného hybridu (falošný `Beh`).
    #[test]
    fn domov_hybrid_domov() {
        let mut r = Riadenie::nove();
        r.krok(false, None); // riadok o jadre
        r.faza = Faza::Hotovo; // HYBRID.TXT nebol – beží Domov
        assert!(r.hotovo());
        // meranie alebo skúška – nespustí sa, Domov ostáva
        r.spusti_z_domova("sk");
        assert!(!r.hotovo(), "žiadosť čaká – Domov sa ešte nespúšťa");
        let (k, h) = r.krok(false, Some("/dev/neexistuje-h37"));
        assert_eq!(k, Krok::Nic);
        assert!(h.iter().any(|(t, obr)| *obr && t.contains("z Domova nespustený")), "{h:?}");
        assert!(r.hotovo());
        // smie, ale nosič nie je – príprava skončí chybou a riadenie je znova „hotovo“ (Domov sa vráti)
        r.spusti_z_domova("sk");
        assert_eq!(r.krok(true, Some("/dev/neexistuje-h37")).0, Krok::Nic);
        assert!(!r.hotovo() && !r.bezi());
        let mut hlasenia = Vec::new();
        for _ in 0..400 {
            hlasenia.extend(r.krok(true, Some("/dev/neexistuje-h37")).1);
            if r.hotovo() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(r.hotovo(), "{hlasenia:?}");
        assert!(hlasenia.iter().any(|(t, obr)| *obr && t.starts_with("hybrid: nespustený")), "{hlasenia:?}");
        // bežiaci hybrid (z Domova): žiadosť sa ignoruje, Domov sa nespúšťa; koniec → obnoviť obrazovku → hotovo
        let (b, tx) = falosny_beh();
        r.faza = Faza::Bezi(b);
        r.spusti_z_domova("cs");
        assert!(r.bezi() && !r.hotovo() && r.z_domova.is_none());
        assert_eq!(r.krok(true, None).0, Krok::Nic);
        r.tlacidlo_cec(CEC_DOMOV);
        tx.send(Sprava::Aplikacia { kod: 0, poziadane: false }).unwrap();
        tx.send(Sprava::Koniec { kod: 0, dovod: "aplikácia skončila".into() }).unwrap();
        let (k, h) = r.krok(true, None);
        assert_eq!(k, Krok::ObnovObrazovku);
        assert!(h.iter().any(|(t, obr)| *obr && t.starts_with("hybrid skončil")), "{h:?}");
        assert!(r.hotovo() && !r.bezi(), "Domov sa spustí znova");
        crate::aktualizacia::hybrid_bezi(false);
    }

    #[test]
    fn nastavenie_pre_domov_bez_a_s_hybrid_txt() {
        let n = nastavenie_pre_domov(None, "sk").unwrap();
        assert_eq!(n.program, [PROGRAM_Z_DOPLNKU]);
        assert_eq!((n.jazyk.as_str(), n.lyra.as_ref()), ("sk_SK.UTF-8", None));
        assert_eq!(n.obrazovka, Obrazovka::Drm { sirka: 1920, vyska: 1080 });
        assert_eq!(nastavenie_pre_domov(None, "en").unwrap().jazyk, "en_GB.UTF-8");
        // HYBRID.TXT: jeho nastavenia (prehrávač, obrazovka); jazyk z neho, ak ho má, inak jazyk Domova
        let n = nastavenie_pre_domov(Some("program=doplnok\nprehravac=lyra\nobrazovka=1280x720\n"), "sk")
            .unwrap();
        assert_eq!((n.jazyk.as_str(), n.lyra.as_deref()), ("sk_SK.UTF-8", Some(Path::new(LYRA_NA_NOSICI))));
        assert_eq!(n.obrazovka, Obrazovka::Drm { sirka: 1280, vyska: 720 });
        let n = nastavenie_pre_domov(Some("program=doplnok\njazyk=cs_CZ.UTF-8\n"), "sk").unwrap();
        assert_eq!(n.jazyk, "cs_CZ.UTF-8");
        assert!(nastavenie_pre_domov(Some("program=zla\n"), "sk").is_err());
    }

    #[test]
    fn tlacidla_cec_na_klavesy() {
        assert_eq!(kluc_z_cec(0x00), Some(28), "Select → Enter");
        assert_eq!(
            [0x01, 0x02, 0x03, 0x04].map(kluc_z_cec),
            [Some(103), Some(108), Some(105), Some(106)],
            "šípky"
        );
        assert_eq!(kluc_z_cec(0x0D), Some(1), "Exit (Späť) → Escape");
        assert_eq!(kluc_z_cec(0x20), Some(11), "0");
        assert_eq!(kluc_z_cec(0x21), Some(2), "1");
        assert_eq!(kluc_z_cec(0x29), Some(10), "9");
        assert_eq!(kluc_z_cec(0x46), Some(KEY_PAUSECD));
        assert_eq!(kluc_z_cec(0x09), None, "Domov sa aplikácii neposiela (R413)");
        assert_eq!(kluc_z_cec(0x7F), None);
        assert!(
            (0..=255u8).filter_map(kluc_z_cec).all(|k| (1..=255).contains(&k)),
            "všetky v rozsahu klávesnice"
        );
        assert_eq!(udalost_vstupu(EV_KEY, 108, 1).len(), if usize::BITS == 64 { 24 } else { 16 });
        assert_eq!(std::mem::size_of::<UinputSetup>(), 92);
    }

    #[test]
    fn velkost_noveho_datoveho_obrazu() {
        assert_eq!(velkost_data_mb(50_000, None), Ok(1024));
        assert_eq!(velkost_data_mb(2048, None), Ok(1024));
        assert_eq!(velkost_data_mb(1500, None), Ok(750), "menej ako 2 GiB → polovica");
        assert_eq!(velkost_data_mb(400, None), Ok(256), "nikdy pod 256 MiB");
        assert!(velkost_data_mb(300, None).is_err(), "256 + rezerva 64 sa nezmestí");
        assert_eq!(velkost_data_mb(50_000, Some(3000)), Ok(3000));
        assert!(velkost_data_mb(1000, Some(3000)).is_err());
        #[cfg(target_pointer_width = "64")]
        assert!(sys::volne_bajty("/").unwrap() > 0, "statvfs");
        assert!(sys::volne_bajty("/neexistuje-hybrid").is_err());
    }

    #[test]
    fn riadok_o_jadre() {
        let fsj = "nodev\tsysfs\nnodev\ttmpfs\n\text4\n\tsquashfs\nnodev\toverlay\n";
        let cg = "#subsys_name\thierarchy\tnum_cgroups\tenabled\ncpu\t0\t1\t1\nmemory\t0\t1\t0\n";
        let t = stav_jadra_z(fsj, cg, "console=tty1 rdinit=/init", true, false, None);
        assert_eq!(t, "hybrid – jadro: squashfs ✓ overlay ✓ ext4 ✓ loop ✓ uinput ✗ pamäť cgroup ✗ (vypnutý)");
        let t = stav_jadra_z("", "memory\t0\t1\t1\n", "panic=5 cgroup_enable=memory", false, true, None);
        assert!(
            t.contains("squashfs ✗") && t.contains("pamäť cgroup ✓") && t.ends_with("(karta 2ddf4df+)"),
            "{t}"
        );
        assert!(stav_jadra_z("", "", "", false, false, None).contains("pamäť cgroup ✗ (nie je)"));
        // H173: bežiace jadro a čas jeho zostavenia (staré jadro na karte vidno hneď)
        assert_eq!(
            verzia_jadra("6.18.64-sklenik\n", "#1 SMP PREEMPT Tue Dec  9 05:42:00 UTC 2026\n"),
            "jadro 6.18.64-sklenik zostavené 9. 12. 2026 05:42 UTC"
        );
        assert_eq!(
            verzia_jadra("6.12.47-sklenik", "#1 SMP PREEMPT Thu Nov 27 21:03:11 2025"),
            "jadro 6.12.47-sklenik zostavené 27. 11. 2025 21:03"
        );
        assert_eq!(verzia_jadra("6.1.0", "#1 SMP Debian"), "jadro 6.1.0");
        assert_eq!(verzia_jadra("", ""), "jadro ?");
        assert_eq!(cas_zostavenia_jadra("#1 Dec 99 05:42:00 UTC 2026"), None, "deň mimo rozsahu");
        assert_eq!(cas_zostavenia_jadra("#1 Dec 9 5:42:00 UTC 2026"), None);
        // jadro 6.11+ bez CONFIG_MEMCG_V1: /proc/cgroups pamäť nemá, cgroup v2 áno (03 RPi 3 B+ 29. 11.)
        let bez_v1 = "#subsys_name\thierarchy\tnum_cgroups\tenabled\ncpu\t0\t1\t1\n";
        assert!(stav_jadra_z("", bez_v1, "", true, true, Some(true)).contains("pamäť cgroup ✓"));
        assert!(stav_jadra_z("", cg, "", true, true, Some(false)).contains("pamäť cgroup ✗ (vypnutý)"));
    }

    #[test]
    fn weston_ini_pre_konektory() {
        let t = weston_ini(&["HDMI-A-1".into(), "HDMI-A-2".into()], 1920, 1080);
        assert!(t.starts_with("[core]\nidle-time=0\nrequire-input=false\n"));
        assert_eq!(t.matches("[output]").count(), 2);
        assert!(t.contains("name=HDMI-A-2\nmode=1920x1080\n"));
        assert_eq!(weston_ini(&[], 1280, 720).matches("[output]").count(), 0);
    }

    #[test]
    fn pamat_a_limity() {
        let m = "MemTotal:         927232 kB\nMemFree:          100 kB\n";
        assert_eq!(pamat_z_meminfo(m), Some(927232));
        assert_eq!(pamat_z_meminfo("nic"), None);
        let (h, x) = limity_pamate(1_000_000);
        assert_eq!((h, x), (819_200_000, 921_600_000));
        assert!(h < x);
    }

    #[test]
    fn horne_servery_bez_slucky() {
        let r = "# z DHCP\nnameserver 192.168.1.1\nnameserver 127.0.0.1\nnameserver 2001:db8::1\nnameserver fe80::1%eth0\n\
                 nameserver 127.0.0.53\nnameserver 0.0.0.0\nsearch lan\n";
        let h: Vec<String> = horne_servery(r).iter().map(|a| a.to_string()).collect();
        assert_eq!(h, ["192.168.1.1:53", "[2001:db8::1]:53", "127.0.0.53:53"]);
    }

    #[test]
    fn body_pripojenia() {
        let m = "22 1 0:21 / / rw - ext4 /dev/root rw\n\
                 40 22 0:40 / /run/sklenik/hybrid rw - tmpfs tmpfs rw\n\
                 41 40 7:0 / /run/sklenik/hybrid/obraz ro - squashfs /dev/loop0 ro\n\
                 42 40 0:41 / /run/sklenik/hybrid/koren rw - overlay overlay rw\n\
                 43 42 0:42 / /run/sklenik/hybrid/koren/home/m\\040n rw - ext4 /dev/loop1 rw\n\
                 44 22 0:43 / /run/sklenik/hybridx rw - tmpfs tmpfs rw\n";
        assert_eq!(
            body_pod(m, "/run/sklenik/hybrid"),
            [
                "/run/sklenik/hybrid",
                "/run/sklenik/hybrid/obraz",
                "/run/sklenik/hybrid/koren",
                "/run/sklenik/hybrid/koren/home/m n"
            ]
        );
        assert_eq!(odescapuj("a\\134b\\011"), "a\\b\t");
        assert_eq!(odescapuj("koniec\\04"), "koniec\\04");
    }

    #[test]
    fn kody_ukoncenia() {
        assert_eq!(kod_ukoncenia(0), 0);
        assert_eq!(kod_ukoncenia(3 << 8), 3);
        assert_eq!(kod_ukoncenia(15), 143, "SIGTERM");
        assert_eq!(kod_ukoncenia(9 | 0x80), 137, "SIGKILL s výpisom pamäte");
        assert_eq!(kod_ukoncenia(0x137f), -1, "zastavený");
    }

    #[test]
    fn struktura_loop_ako_v_jadre() {
        assert_eq!(std::mem::size_of::<LoopInfo64>(), 232);
        assert_eq!(std::mem::size_of::<LoopConfig>(), 304);
        let k = nastavenie_loop(7, Path::new("/karta/HYBRID/debian13-arm64.sqfs"), true);
        assert_eq!(k.fd, 7);
        assert_eq!(k.info.flags, LO_FLAGS_AUTOCLEAR | LO_FLAGS_DIRECT_IO | LO_FLAGS_READ_ONLY);
        assert!(k.info.file_name.starts_with(b"/karta/HYBRID/"));
        let dlhe = format!("/{}/obraz.sqfs", "a".repeat(100));
        let k = nastavenie_loop(3, Path::new(&dlhe), false);
        assert_eq!(k.info.file_name[63], 0, "meno ukončené nulou");
        assert_eq!(k.info.flags & LO_FLAGS_READ_ONLY, 0);
    }

    #[test]
    fn program_zo_suboru_desktop() {
        let d = |t: &str| exec_z_desktop(&format!("[Desktop Entry]\nType=Application\nName=X\n{t}\n"));
        assert_eq!(d("Exec=/opt/a/b %U").unwrap(), ["/opt/a/b"]);
        assert_eq!(d("Exec=\"/opt/A B/c\" --x=y %F").unwrap(), ["/opt/A B/c", "--x=y"]);
        assert_eq!(d("Exec=prog --pct=50%% -f %f").unwrap(), ["prog", "--pct=50%", "-f"]);
        // \s je všeobecný únik – medzera sa potom delí ako každá iná (špecifikácia: úniky pred úvodzovkami)
        assert_eq!(d(r#"Exec="/a/b\\"c" d\se"#).unwrap(), [r#"/a/b"c"#, "d", "e"]);
        assert!(d("Exec=\"/neuzavrete").is_none());
        assert!(d("Exec=").is_none());
        // iná skupina, iný typ, skrytá aplikácia
        assert!(exec_z_desktop("[Desktop Action nove]\nExec=/x\n").is_none());
        assert!(exec_z_desktop("[Desktop Entry]\nType=Link\nExec=/x\n").is_none());
        assert!(exec_z_desktop("[Desktop Entry]\nType=Application\nNoDisplay=true\nExec=/x\n").is_none());
        let t = "[Desktop Entry]\nType=Application\nExec=/hlavny\n[Desktop Action a]\nExec=/akcia\n";
        assert_eq!(exec_z_desktop(t).unwrap(), ["/hlavny"]);
        // HYBRID.TXT
        let n = nastavenie_z_hybrid_txt("program=doplnok\ndoplnok=balik\nargument=--x\n").unwrap();
        assert_eq!(n.program, ["doplnok", "--x"]);
        assert_eq!(n.doplnok.as_deref(), Some("balik"));
        assert!(nastavenie_z_hybrid_txt("program=iny\n").is_err());
    }

    #[test]
    fn vrstva_prehravaca_lyra() {
        // hlavička ELF 64-bit LE, ET_DYN, EM_AARCH64 + značka verzie
        let elf = |trieda: u8, typ: u16, stroj: u16| {
            let mut d = vec![0u8; 64];
            d[..4].copy_from_slice(b"\x7fELF");
            d[4] = trieda;
            d[5] = 1;
            d[16..18].copy_from_slice(&typ.to_le_bytes());
            d[18..20].copy_from_slice(&stroj.to_le_bytes());
            d
        };
        let mut k = elf(2, 3, 183);
        k.extend_from_slice(b"...ORCHIDEA-LYRA-VERZIA: 2. 12. 09:30 (abc1234)\0zvysok");
        assert_eq!(over_elf_aarch64(&k), Ok(()));
        assert!(over_elf_aarch64(b"#!/bin/sh").unwrap_err().contains("ELF"));
        assert!(over_elf_aarch64(&elf(1, 3, 40)).unwrap_err().contains("64-bitová"));
        assert!(over_elf_aarch64(&elf(2, 2, 183)).unwrap_err().contains("zdieľaný"));
        assert!(over_elf_aarch64(&elf(2, 3, 62)).unwrap_err().contains("AArch64"));
        assert_eq!(verzia_lyra(&k), "2. 12. 09:30 (abc1234)");
        let bez = verzia_lyra(&elf(2, 3, 183));
        assert!(bez.starts_with("bez značky verzie, FNV ") && bez.chars().count() == 39, "{bez}");
        assert_ne!(bez, verzia_lyra(&elf(2, 3, 184)));

        let d = std::env::temp_dir().join(format!("hybrid-lyra-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let lib = d.join("obraz/usr/lib/aarch64-linux-gnu");
        fs::create_dir_all(&lib).unwrap();
        fs::write(lib.join("libmpv.so.2.5.0"), b"debian").unwrap();
        std::os::unix::fs::symlink("libmpv.so.2.5.0", lib.join("libmpv.so.2")).unwrap();
        fs::write(d.join("libmpv.so.2"), &k).unwrap();
        let obraz = d.join("obraz").to_string_lossy().into_owned();
        let ciel = d.join("lyra").to_string_lossy().into_owned();
        let v = priprav_vrstvu_lyra(&d.join("libmpv.so.2"), &obraz, &ciel, false).unwrap();
        assert_eq!(v.cesta, "/usr/lib/aarch64-linux-gnu/libmpv.so.2");
        assert_eq!(v.mena, ["libmpv.so.2", "libmpv.so", "libmpv.so.1", "libmpv.so.2.5.0"]);
        assert_eq!(v.verzia, "2. 12. 09:30 (abc1234)");
        let vl = d.join("lyra/usr/lib/aarch64-linux-gnu");
        assert_eq!(fs::read(vl.join("libmpv.so.2")).unwrap(), k);
        assert_eq!(fs::metadata(vl.join("libmpv.so.2")).unwrap().permissions().mode() & 0o777, 0o644);
        for m in ["libmpv.so", "libmpv.so.1", "libmpv.so.2.5.0"] {
            assert_eq!(fs::read_link(vl.join(m)).unwrap(), Path::new("libmpv.so.2"), "{m}");
            assert_eq!(fs::read(vl.join(m)).unwrap(), k, "{m}");
        }
        // nie ELF → chyba, vrstva sa nepoužije
        fs::write(d.join("zla.so"), b"nie").unwrap();
        assert!(
            priprav_vrstvu_lyra(&d.join("zla.so"), &obraz, &d.join("lyra2").to_string_lossy(), false)
                .is_err()
        );
        let _ = fs::remove_dir_all(&d);

        // HYBRID.TXT prehravac=
        let n = nastavenie_z_hybrid_txt("program=/a\nprehravac=lyra\n").unwrap();
        assert_eq!(n.lyra.as_deref(), Some(Path::new(LYRA_NA_NOSICI)));
        assert_eq!(Nastavenie::z_textu(&n.do_textu().unwrap()).unwrap(), n);
        assert_eq!(nastavenie_z_hybrid_txt("program=/a\nprehravac=LÝRA\n").unwrap().lyra, n.lyra);
        assert_eq!(nastavenie_z_hybrid_txt("program=/a\nprehravac=debian\n").unwrap().lyra, None);
        assert_eq!(nastavenie_z_hybrid_txt("program=/a\n").unwrap().lyra, None);
        assert!(nastavenie_z_hybrid_txt("program=/a\nprehravac=vlc\n").is_err());
    }

    #[test]
    fn sledovanie_libmpv() {
        let elf = |znak: u8| {
            let mut d = vec![0u8; 64];
            d[..4].copy_from_slice(b"\x7fELF");
            d[4] = 2;
            d[5] = 1;
            d[16..18].copy_from_slice(&3u16.to_le_bytes());
            d[18..20].copy_from_slice(&183u16.to_le_bytes());
            d.push(znak);
            d
        };
        let d = std::env::temp_dir().join(format!("hybrid-sledovanie-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let lib = d.join("obraz/usr/lib/aarch64-linux-gnu");
        fs::create_dir_all(&lib).unwrap();
        fs::write(lib.join("libmpv.so.2.5.0"), elf(b'D')).unwrap();
        std::os::unix::fs::symlink("libmpv.so.2.5.0", lib.join("libmpv.so.2")).unwrap();
        fs::create_dir_all(d.join("HYBRID/lyra")).unwrap();
        let k = d.join("HYBRID/lyra/sledovanie.so.2");
        fs::write(&k, elf(b'S')).unwrap();
        let obraz = d.join("obraz").to_string_lossy().into_owned();
        let v = priprav_vrstvu_lyra(&k, &obraz, &d.join("lyra").to_string_lossy(), true).unwrap();
        assert_eq!(v.cesta, "/usr/lib/aarch64-linux-gnu/libmpv.so.2");
        assert_eq!(v.skutocna.as_deref(), Some("/usr/lib/aarch64-linux-gnu/lyra-debian/libmpv.so.2"));
        let vl = d.join("lyra/usr/lib/aarch64-linux-gnu");
        assert_eq!(fs::read(vl.join("libmpv.so.2")).unwrap(), elf(b'S'), "sledovanie pod menom libmpv.so.2");
        assert_eq!(fs::read(vl.join("libmpv.so.2.5.0")).unwrap(), elf(b'S'), "skutočné meno prekryté");
        assert_eq!(fs::read(vl.join("lyra-debian/libmpv.so.2")).unwrap(), elf(b'D'), "kópia libmpv Debianu");
        // bez sledovania kópia nie je
        let v = priprav_vrstvu_lyra(&k, &obraz, &d.join("lyra2").to_string_lossy(), false).unwrap();
        assert_eq!(v.skutocna, None);
        assert!(!d.join("lyra2/usr/lib/aarch64-linux-gnu/lyra-debian").exists());
        // odkaz mimo priečinka sa odmietne
        std::os::unix::fs::symlink("../x/libmpv.so", lib.join("libmpv.so.9")).unwrap();
        assert!(
            skutocny_subor(&lib.to_string_lossy(), "libmpv.so.9").unwrap_err().to_string().contains("mimo")
        );
        assert!(skutocny_subor(&lib.to_string_lossy(), "libmpv.so.2").unwrap().ends_with("/libmpv.so.2.5.0"));
        // záznam na nosič vedľa priečinka lyra/
        let z = d.join("zaznam.txt");
        fs::write(
            &z,
            "skutočná libmpv: /usr/lib/aarch64-linux-gnu/lyra-debian/libmpv.so.2 (API 2.5)\nmpv_create\n",
        )
        .unwrap();
        let t =
            uloz_zaznam_sledovania(&z.to_string_lossy(), &d.join("HYBRID/sledovanie-libmpv.txt")).unwrap();
        assert!(
            t.starts_with("prehrávač: sledovanie (libmpv Debianu API 2.5) – záznam 91 B na nosiči"),
            "{t}"
        );
        assert_eq!(fs::read(d.join("HYBRID/sledovanie-libmpv.txt")).unwrap(), fs::read(&z).unwrap());
        assert!(
            uloz_zaznam_sledovania(
                &d.join("nie.txt").to_string_lossy(),
                &d.join("HYBRID/sledovanie-libmpv.txt")
            )
            .is_err()
        );
        // R428: cieľ záznamu ide v nastavení do pomocníka
        let mut n = nastavenie_z_hybrid_txt("program=/a\nprehravac=sledovanie\n").unwrap();
        n.lyra = Some(SLEDOVANIE_V_SYSTEME.into());
        n.zaznam_sledovania = Some(d.join("HYBRID/sledovanie-libmpv.txt"));
        assert_eq!(Nastavenie::z_textu(&n.do_textu().unwrap()).unwrap(), n);
        let _ = fs::remove_dir_all(&d);
        // HYBRID.TXT
        let n = nastavenie_z_hybrid_txt("program=/a\nprehravac=sledovanie\n").unwrap();
        assert!(n.sledovanie);
        assert_eq!(n.lyra.as_deref(), Some(Path::new(SLEDOVANIE_NA_NOSICI)));
        assert_eq!(Nastavenie::z_textu(&n.do_textu().unwrap()).unwrap(), n);
        assert!(!nastavenie_z_hybrid_txt("program=/a\nprehravac=lyra\n").unwrap().sledovanie);
        // R428: kópia v systéme krabičky má prednosť pred nosičom
        let d = std::env::temp_dir().join(format!("r428-{}", std::process::id()));
        let (sys, nos) = (d.join("system.so.2"), d.join("nosic.so.2"));
        let _ = fs::create_dir_all(&d);
        assert_eq!(vyber_kniznicu_lyra(&sys, &nos), None);
        fs::write(&nos, b"n").unwrap();
        assert_eq!(vyber_kniznicu_lyra(&sys, &nos), Some((nos.clone(), "z nosiča")));
        fs::write(&sys, b"s").unwrap();
        assert_eq!(vyber_kniznicu_lyra(&sys, &nos), Some((sys.clone(), "zo systému krabičky")));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn nudzove_ukoncenie_a_pokusy_domov() {
        let t0 = Instant::now();
        let ms = |m: u64| t0 + Duration::from_millis(m);
        // R425: Späť súvisle 3 s (medzery ≤ 0,8 s); dlhšia medzera začína odznova
        let mut rad = None;
        for m in (0..3000).step_by(400) {
            assert!(!nudzove_spat(&mut rad, ms(m), SPAT_NUDZA), "{m}");
        }
        assert!(nudzove_spat(&mut rad, ms(3200), SPAT_NUDZA));
        assert_eq!(rad, None);
        assert!(!nudzove_spat(&mut rad, ms(4000), SPAT_NUDZA));
        assert!(!nudzove_spat(&mut rad, ms(5000), SPAT_NUDZA), "medzera 1 s – odznova");
        assert!(!nudzove_spat(&mut rad, ms(7500), SPAT_NUDZA));
        // pri písaní 6 s
        let mut rad = None;
        for m in (0..6000).step_by(500) {
            assert!(!nudzove_spat(&mut rad, ms(m), SPAT_PRI_PISANI), "{m}");
        }
        assert!(nudzove_spat(&mut rad, ms(6000), SPAT_PRI_PISANI));
        // Ctrl+Alt+Backspace
        let s = |k: &[u16]| k.iter().copied().collect::<std::collections::BTreeSet<u16>>();
        assert!(je_nudzova_kombinacia(&s(&[29, 56, 14])));
        assert!(je_nudzova_kombinacia(&s(&[97, 100, 14, 30])));
        assert!(!je_nudzova_kombinacia(&s(&[29, 14])));
        assert!(!je_nudzova_kombinacia(&s(&[29, 56])));
        // pokusy Domov a súčet CEC
        assert_eq!(pokus_domov_text(&[], false), None);
        assert_eq!(
            pokus_domov_text(&[ms(0), ms(1200)], false).unwrap(),
            "hybrid: Domov 2× za 1,2 s, medzery 1,2 s – nerozpoznané (treba 3× do 3 s)"
        );
        assert_eq!(
            pokus_domov_text(&[ms(0), ms(400), ms(900)], true).unwrap(),
            "hybrid: Domov 3× za 0,9 s, medzery 0,4 · 0,5 s – koniec na žiadosť (R413)"
        );
        assert_eq!(
            pokus_domov_text(&[ms(0)], false).unwrap(),
            "hybrid: Domov 1× za 0,0 s – nerozpoznané (treba 3× do 3 s)"
        );
        let mut k = std::collections::BTreeMap::new();
        assert_eq!(sucet_cec(&k), None);
        k.insert(0x0d, 4);
        k.insert(0x01, 12);
        k.insert(0x09, 3);
        assert_eq!(sucet_cec(&k).unwrap(), "hybrid: tlačidlá CEC počas hybridu (kód×počet): 01×12 09×3 0d×4");
    }

    #[test]
    fn dozor_aplikacie_a_zaznamy() {
        let t0 = Instant::now();
        let s = |x: u64| t0 + Duration::from_secs(x);
        let ms = 1_000_000u64;
        // zamrznutá: stlačenia v 10. a 20. s, procesor stojí → po 60 s „nereaguje“
        let mut okno: Vec<ZaznamDozoru> = (1..=13).map(|i| (s(i * 5), 900 * ms, 0)).collect();
        okno[1].2 = 2;
        okno[3].2 = 1;
        assert_eq!(nereaguje(&okno, s(65)), Some(0));
        assert_eq!(nereaguje(&okno, s(60)), None, "okno ešte nemá 60 s");
        // reaguje: po stlačení 50 ms práce
        let mut z = okno.clone();
        for (i, x) in z.iter_mut().enumerate().skip(4) {
            x.1 = 900 * ms + 50 * ms + i as u64;
        }
        assert_eq!(nereaguje(&z, s(65)), None);
        // bez stlačení (aplikácia v pokoji) – nič
        let pokoj: Vec<ZaznamDozoru> = (1..=13).map(|i| (s(i * 5), 900 * ms, 0)).collect();
        assert_eq!(nereaguje(&pokoj, s(65)), None);
        // stlačenie len v posledných 5 s – aplikácia ešte nemala čas
        let mut neskoro = pokoj.clone();
        neskoro[12].2 = 3;
        assert_eq!(nereaguje(&neskoro, s(65)), None);
        // /proc/PID/stat – meno s medzerou a zátvorkou
        assert_eq!(cas_zo_stat("42 (a b) c) S 1 42 42 0 -1 4194304 1 0 0 0 7 3 0 0 20 0"), 10 * 10_000_000);
        assert_eq!(cas_zo_stat(""), 0);
        // (h) záznam Westonu: chyby z celého záznamu, posledné riadky, čas posledného zápisu
        let mut z = String::from("Date: 2026-12-01 CET\n[21:30:01.100] weston 14.0.1\n");
        for i in 0..40 {
            z.push_str(&format!("[21:30:02.{i:03}]                EGL_EXT_schopnost_{i}\n"));
        }
        z.push_str(
            "[21:30:03.000] warning: no input devices found\n[21:31:00.500] Output HDMI-A-1 enabled\n",
        );
        let v = vyber_zo_zaznamu(&z, 3);
        assert!(v.starts_with("44 riadkov (posledný zápis 21:31:00.500): "), "{v}");
        assert!(v.contains("warning: no input devices found"), "{v}");
        assert!(v.contains("Output HDMI-A-1 enabled"), "{v}");
        assert!(!v.contains("schopnost_10"), "{v}");
        assert_eq!(vyber_zo_zaznamu("", 3), "(prázdny)");
        let dlhy = "x".repeat(500);
        assert!(vyber_zo_zaznamu(&dlhy, 1).ends_with("…"));
        assert_eq!(
            vyber_zo_zaznamu("a\nweston: ../libweston/x.c:12: f: Assertion `y' failed.\nb\nc\nd\n", 1),
            "5 riadkov: weston: ../libweston/x.c:12: f: Assertion `y' failed. | … | d"
        );
        // F8: riadky zvuku LÝRA z výstupu aplikácie, iné nie
        let v = "app: tajne\n[lyra-mpv] info ao: zvuk: ALSA pcmC0D0p (vc4hdmi), 48000 Hz, 2 kan.\n[lyra-mpv] info vd: nieco\n  [lyra-mpv] info ao: zvuk: ALSA pcmC0D0p (vc4hdmi), 48000 Hz, 2 kan.\n[lyra-mpv] error ao: zvuk: zápis zvuku zlyhal (EIO) – ďalej bez zvuku\n";
        assert_eq!(
            riadky_zvuku_lyra(v),
            [
                "info ao: zvuk: ALSA pcmC0D0p (vc4hdmi), 48000 Hz, 2 kan.",
                "error ao: zvuk: zápis zvuku zlyhal (EIO) – ďalej bez zvuku"
            ]
        );
        assert!(riadky_zvuku_lyra("app: zvuk: nič\n").is_empty());
        assert!(je_sledovane_zariadenie("video10") && je_sledovane_zariadenie("snd/pcmC0D0p"));
        assert!(!je_sledovane_zariadenie("snd/pcmC0D0c") && !je_sledovane_zariadenie("snd/controlC0"));
        assert!(!je_sledovane_zariadenie("video") && !je_sledovane_zariadenie("dri/card0"));
        // (2) počty vo výstupe aplikácie
        assert_eq!(
            pocty_vo_vystupe(
                "[ffmpeg] v4l2 EAGAIN\nUsing hardware decoding (v4l2m2m-copy)\nčaká: timed out\nnič\n"
            ),
            "výstup aplikácie: 4 riadkov · v4l2 2 · hwdec 1 · EAGAIN 1 · timeout 1 (len počty, R405)"
        );
        // (3) hwdec=nie – dekodéry V4L2 nie, ostatné zariadenia áno
        assert!(je_dekoder_videa("video10") && je_dekoder_videa("media0"));
        assert!(!je_dekoder_videa("dri/card0") && !je_dekoder_videa("input/event0"));
        let n = nastavenie_z_hybrid_txt("program=/a\nhwdec=nie\n").unwrap();
        assert!(n.bez_hw_dekodera);
        assert_eq!(Nastavenie::z_textu(&n.do_textu().unwrap()).unwrap(), n);
        assert!(!nastavenie_z_hybrid_txt("program=/a\nhwdec=Áno\n").unwrap().bez_hw_dekodera);
        assert!(nastavenie_z_hybrid_txt("program=/a\nhwdec=možno\n").is_err());
    }

    #[test]
    fn pisanie_cislicami_ovladaca() {
        let t0 = Instant::now();
        let ms = |m: u64| t0 + Duration::from_millis(m);
        let mut p = PisanieSms::default();
        // bez režimu písania sa číslice spracúvajú ako doteraz
        assert_eq!(p.tlacidlo(0x22, ms(0)), None);
        assert_eq!(p.tlacidlo(CEC_MODRE, ms(0)), Some(vec![]));
        assert!(p.zapnute);
        // 2 → a; 2 do 1 s → zmazať + b; 2 → c
        assert_eq!(p.tlacidlo(0x22, ms(100)), Some(vec![(30, false)]));
        assert_eq!(p.tlacidlo(0x22, ms(600)), Some(vec![(KEY_BACKSPACE, false), (48, false)]));
        assert_eq!(p.tlacidlo(0x22, ms(1200)), Some(vec![(KEY_BACKSPACE, false), (46, false)]));
        // po 1 s nové písmeno: 2 → a
        assert_eq!(p.tlacidlo(0x22, ms(2500)), Some(vec![(30, false)]));
        // iná číslica hneď: 3 → d
        assert_eq!(p.tlacidlo(0x23, ms(2600)), Some(vec![(32, false)]));
        // cyklus dokola: 0 → medzera, 0, medzera
        assert_eq!(p.tlacidlo(0x20, ms(4000)), Some(vec![(57, false)]));
        assert_eq!(p.tlacidlo(0x20, ms(4100)), Some(vec![(KEY_BACKSPACE, false), (11, false)]));
        assert_eq!(p.tlacidlo(0x20, ms(4200)), Some(vec![(KEY_BACKSPACE, false), (57, false)]));
        // veľké písmeno: 2× 4 r. – a, b, c, 2, A
        for (i, m) in [5000, 5100, 5200, 5300].iter().enumerate() {
            assert!(p.tlacidlo(0x22, ms(*m)).is_some(), "{i}");
        }
        assert_eq!(p.tlacidlo(0x22, ms(5400)), Some(vec![(KEY_BACKSPACE, false), (30, true)]));
        // Späť = zmazať; šípka = bežné spracovanie
        assert_eq!(p.tlacidlo(0x0D, ms(6000)), Some(vec![(KEY_BACKSPACE, false)]));
        assert_eq!(p.tlacidlo(0x01, ms(6100)), None);
        // Modré vypne
        assert_eq!(p.tlacidlo(CEC_MODRE, ms(7000)), Some(vec![]));
        assert_eq!(p.tlacidlo(0x22, ms(7100)), None);
        // každý znak v tabuľke má kláves
        for z in SMS_ZNAKY.iter().flat_map(|z| z.chars()) {
            assert!(klaves_znaku(z).is_some(), "{z}");
        }
        assert_eq!(klaves_znaku('@'), Some((3, true)));
        assert_eq!(klaves_znaku('9'), Some((10, false)));
        assert_eq!(klaves_znaku('z'), Some((44, false)));
        assert_eq!(klaves_znaku('š'), None);
    }

    #[test]
    fn preposielanie_vstupov() {
        // klávesy, ktoré virtuálne zariadenie má
        assert!(je_kluc_preposielany(1) && je_kluc_preposielany(28) && je_kluc_preposielany(0xff));
        assert!(je_kluc_preposielany(0x110) && je_kluc_preposielany(0x160)); // BTN_LEFT, KEY_OK
        assert!(!je_kluc_preposielany(0) && !je_kluc_preposielany(0x120) && !je_kluc_preposielany(0x14a));
        assert!(!je_kluc_preposielany(0x2c0) && !je_kluc_preposielany(0x300));
        // druh: maska z /sys (šestnástkové slová od najvyššieho), šírka 64 bitov
        let w = 64;
        let kl_key = "0 0 0 fffffffffffffffe"; // klávesy 1–63
        assert_eq!(druh_vstupu("120013", kl_key, "0", w), Some("klávesnica"));
        assert_eq!(druh_vstupu("17", "70000 0 0 0 0", "103", w), Some("myš")); // EV_KEY+REL, BTN_LEFT…, X Y WHEEL
        assert_eq!(druh_vstupu("17", kl_key, "3", w), Some("klávesnica a myš"));
        assert_eq!(druh_vstupu("3", "10000000 0", "0", w), Some("ovládač")); // len jeden kláves (92)
        assert_eq!(druh_vstupu("b", "400 0 0 0 0 0", "0", w), None); // dotyková plocha (EV_ABS, BTN_TOUCH)
        assert_eq!(druh_vstupu("1", "0", "0", w), None);
        // filter: kláves, opakovanie (2) preč, osi myši, SYN len po niečom; stlačené sa sledujú
        let mut v = Vec::new();
        for (t, k, h) in
            [(4, 4, 30), (1, 30, 1), (0, 0, 0), (1, 30, 2), (0, 0, 0), (2, 0, 5), (2, 9, 1), (0, 0, 0)]
        {
            v.extend(udalost_vstupu(t, k, h));
        }
        let mut stlacene = std::collections::BTreeSet::new();
        let von = filtruj_udalosti(&v, &mut stlacene);
        let mut cakane = Vec::new();
        for (t, k, h) in [(1, 30, 1), (0, 0, 0), (2, 0, 5), (0, 0, 0)] {
            cakane.extend(udalost_vstupu(t, k, h));
        }
        assert_eq!(von, cakane);
        assert_eq!(stlacene.iter().copied().collect::<Vec<_>>(), vec![30]);
        let pustene =
            filtruj_udalosti(&[udalost_vstupu(1, 30, 0), udalost_vstupu(0, 0, 0)].concat(), &mut stlacene);
        assert_eq!(pustene.len(), 2 * UDALOST_B);
        assert!(stlacene.is_empty());
    }

    #[test]
    fn vystup_aplikacie_a_westonu() {
        let w = "[21:05:12.3] Using rendering device: /dev/dri/renderD128\n[21:05:12.4] GL version: OpenGL ES 2.0 \
                 Mesa 25.0.7\n[21:05:12.4] GL vendor: Broadcom\n[21:05:12.4] GL renderer: VC4 V3D 2.1\n";
        assert_eq!(vykreslovac_westonu(w), "VC4 V3D 2.1 · OpenGL ES 2.0 Mesa 25.0.7");
        assert_eq!(vykreslovac_westonu("Using pixman renderer\n"), "softvér pixman (bez GL)");
        assert!(vykreslovac_westonu("").starts_with("nezistené"));
        assert_eq!(
            hwdec_z_vystupu("x\n[vd] Using hardware decoding (v4l2m2m-copy).\n"),
            Some("v4l2m2m-copy".into())
        );
        assert_eq!(hwdec_z_vystupu("[vd] Using software decoding.\n"), Some("no".into()));
        assert_eq!(
            hwdec_z_vystupu("Using software decoding.\nUsing hardware decoding (drm-copy).\n"),
            Some("drm-copy".into())
        );
        assert_eq!(hwdec_z_vystupu("Using hardware decoding (zlé meno / cesta).\n"), None);
        assert_eq!(hwdec_z_vystupu("nič\n"), None);
        let fd = ["/dev/null".to_string(), "socket:[123]".into(), "/dev/dri/renderD128".into()];
        assert_eq!(gpu_v_deskriptoroch(&fd), Some("renderD128".into()));
        assert_eq!(gpu_v_deskriptoroch(&fd[..2]), None);
        // pád: súkromný súbor 0600, posledných 40 riadkov
        let d = std::env::temp_dir().join(format!("hybrid-pad-{}", std::process::id()));
        let vystup: String = (1..=50).map(|i| format!("riadok {i}\n")).collect();
        zapis_pad(d.to_str().unwrap(), 139, &vystup).unwrap();
        let f = d.join(".orchidea").join(PAD);
        let t = fs::read_to_string(&f).unwrap();
        assert!(
            t.contains("kódom 139 = signálom 11 (SIGSEGV)")
                && t.contains("riadok 11\n")
                && !t.contains("riadok 10\n")
        );
        assert_eq!(fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn stav_procesu_po_slovensky() {
        assert_eq!(popis_stavu(0), "kódom 0");
        assert_eq!(popis_stavu(1 << 8), "kódom 1");
        assert_eq!(popis_stavu(11), "signálom 11 (SIGSEGV)");
        assert_eq!(popis_stavu(0x80 | 6), "signálom 6 (SIGABRT), výpis pamäte");
        assert_eq!(popis_stavu(9), "signálom 9 (SIGKILL)");
        assert_eq!(popis_stavu(0x137f), "– zastavený");
        let d = std::env::temp_dir().join(format!("hybrid-koniec-{}", std::process::id()));
        fs::write(&d, "a\n\nb\nc  \n").unwrap();
        assert_eq!(koniec_zaznamu_n(d.to_str().unwrap(), 2), "b | c");
        assert_eq!(koniec_zaznamu_n(d.to_str().unwrap(), 9), "a | b | c");
        fs::remove_file(&d).unwrap();
        assert_eq!(koniec_zaznamu_n(d.to_str().unwrap(), 2), "(prázdny)");
    }

    #[test]
    fn cas_v_zazname_na_nosici() {
        assert_eq!(datum_z_dni(0), (1970, 1, 1));
        assert_eq!(datum_z_dni(11_016), (2000, 2, 29));
        assert_eq!(datum_z_dni(20_422), (2025, 11, 30));
        assert_eq!(datum_z_dni(20_787), (2026, 11, 30));
        assert_eq!(datum_z_dni(-1), (1969, 12, 31));
        // 30. 11. 2026 17:31:05 UTC = 1 796 059 865
        assert_eq!(cas_zaznamu(Some(754), Some(1_796_059_865)), "+12:34 2026-11-30 17:31:05 UTC");
        // hodiny bez času (bez siete) a bez /proc/uptime
        assert_eq!(cas_zaznamu(Some(3_725), Some(86_400)), "+1:02:05");
        assert_eq!(cas_zaznamu(None, None), "?");
    }

    #[test]
    fn riadky_pre_zberaca() {
        assert!(pre_zberaca("hybrid: sprostredkovateľ DNS: zablokované 6, preposlané 1, bez odpovede 0"));
        assert!(pre_zberaca("hybrid: pamäť hybridu: najviac 338 MB"));
        assert!(!pre_zberaca(&format!("hybrid: {}", Sprava::ZablokovaneDns("sentry.io".into()).popis())));
    }

    #[test]
    fn oddiel_fat32_pre_hybrid() {
        let mut s = [0u8; 512];
        assert!(!je_fat32(&s));
        s[82..90].copy_from_slice(b"FAT32   ");
        assert!(!je_fat32(&s), "bez podpisu 0x55AA");
        s[510] = 0x55;
        s[511] = 0xAA;
        assert!(je_fat32(&s));
        s[82..90].copy_from_slice(b"FAT16   ");
        assert!(!je_fat32(&s));
    }

    #[test]
    fn doplnky_po_balikoch() {
        // R419: kľúč je stály, mení sa s veľkosťou aj časom, meno z neho nevidno
        let k = kluc_doplnku("balik.deb", 1234, 1_700_000_000);
        assert_eq!(k, kluc_doplnku("balik.deb", 1234, 1_700_000_000));
        assert_ne!(k, kluc_doplnku("balik.deb", 1235, 1_700_000_000));
        assert_ne!(k, kluc_doplnku("balik.deb", 1234, 1_700_000_001));
        assert_ne!(k, kluc_doplnku("iny.deb", 1234, 1_700_000_000));
        assert!(je_kluc_doplnku(&k) && !k.contains("balik"));
        assert!(!je_kluc_doplnku(&format!("{k}.novy")));
        assert!(!je_kluc_doplnku("vrstva"));
        // vrstvy z dátového obrazu: len hotové priečinky s kľúčom, zoradené; starý spoločný priečinok R416 na koniec
        let d = std::env::temp_dir().join(format!("hybrid-doplnky-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        for p in [
            "doplnky/ffffffffffffffff",
            "doplnky/0000000000000001",
            "doplnky/0000000000000002.novy",
            "vrstva",
        ] {
            fs::create_dir_all(d.join(p)).unwrap();
        }
        fs::write(d.join("doplnky/00000000000000aa"), b"subor").unwrap();
        let t = d.to_str().unwrap();
        assert_eq!(
            vrstvy_doplnkov(t),
            vec![
                format!("{t}/doplnky/0000000000000001"),
                format!("{t}/doplnky/ffffffffffffffff"),
                format!("{t}/vrstva")
            ]
        );
        fs::remove_dir_all(&d).unwrap();
        assert!(vrstvy_doplnkov(t).is_empty());
    }
}

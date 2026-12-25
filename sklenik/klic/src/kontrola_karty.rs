//! Kontrola karty pri štarte (1. 12. 2026, vlastník 22:31: „daj skontrolovať kartu … pri všetkých kartách“): po
//! dobehnutí merania, vo vlákne – oddiely FAT spúšťacieho nosiča (1.–4. oddiel): základná kontrola
//! ([`sklenik_korene::kontrola_fat`] – značky, kópie FAT, voľné miesto) a úplná podľa stromu priečinkov
//! ([`sklenik_korene::oprava_fat`] – reťaze súborov, stratené reťaze, krížové odkazy, slučky). Jeden riadok do
//! záznamu a zberaču. Server zberača ju robí raz za štart pred pripojením oddielov (2. 12. 2026,
//! [`crate::server_zberaca`]).
//!
//! **Čo smie krabička sama a čo len po otázke (H322, rozhodnutie vlastníka 18. 12. 2026; mapa rizík H326, bod 3):**
//! doteraz sa pri štarte sám opravoval každý nepripojený oddiel FAT vrátane systémového – v rozpore s pravidlom
//! Hýfy (`hyfa_oprava.rs`: systémová časť sa neopravuje, oprava len po potvrdení človekom). Nové pravidlo
//! ([`rozhodni`]):
//!
//! - **1. (systémový) oddiel sa nikdy neopravuje, len hlási** – nezapíše sa doň nič, ani značka;
//! - **sama smie krabička zmazať len značku nečistého odpojenia** (2.–4. oddiel, nepripojený, súborový systém
//!   bez chýb – [`kontrola_fat::oprav_znacky`]: jeden bit zavádzacieho sektora a jeden bit záznamu 1 kópií FAT);
//! - **skutočná oprava** ([`oprava_fat::oprav`] – ako `fsck.fat -a`: uvoľní stratené reťaze a chvosty, skráti
//!   veľkosti podľa reťazí, ukončí chybné reťaze, zjednotí kópie FAT; obsah súborov nemení) **len po otázke na TV**
//!   ([`OtazkaOpravy`], dialóg `otazka.rs` z H318, druh [`DRUH_OTAZKY`]) a odpovedi, ktorú dal **človek** (brána
//!   človeka – Hýfa nič nepotvrdí). Bez odpovede do [`LEHOTA_OTAZKY`], pri odmietnutí alebo bez Domova (server
//!   zberača) ostáva len hlásenie. Vstavaná pamäť (eMMC – napr. X96) sa neopravuje nikdy.
//!
//! Potvrdená oprava ([`oprav_potvrdeny`]): oddiel sa pred zápisom prečíta **dvakrát** (medzi čítaniami sa vyprázdni
//! vyrovnávacia pamäť jadra) – keď sa úplné kontroly líšia, karta číta nespoľahlivo a nezapíše sa nič. Pri
//! poškodenej štruktúre priečinkov alebo stratenom neprázdnom priečinku sa nezapíše nič – len hlásenie, oprava
//! v PC. Zariadenie sa otvára výlučne (`O_EXCL` – pripojený oddiel jadro nepustí), drží sa [`ZAPIS`] (hybrid
//! a ostatné pripájania nosiča počkajú – [`pred_pripojenim`]), po zápise fsync, vyprázdnenie vyrovnávacej pamäte
//! a nová kontrola priamo z karty. Riadok záznamu presne opíše, čo sa zmenilo.
//!
//! Pripojený oddiel na zápis má v zavádzacom sektore značku stavu nastavenú vždy (Linux ju nastaví pri pripojení
//! a zmaže pri odpojení) – vtedy rozhoduje hlásenie jadra pri pripojení „Volume was not properly unmounted“.
//! Pripojený oddiel sa len hlási, nikdy sa doň nezapisuje.

use sklenik_korene::kontrola_fat::{self, Vysledok};
use sklenik_korene::oprava_fat::{self, Analyza, Oprava};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

/// Zámok zápisu na oddiely nosiča: oprava ho drží počas výlučného otvorenia, kontroly a zápisu (~1–3 s), hybrid
/// pri pripájaní nosiča (R420) a ostatné pripájania cez [`pred_pripojenim`] – aby sa oddiel nepripojil uprostred
/// opravy.
pub static ZAPIS: Mutex<()> = Mutex::new(());

/// Najdlhšie čakanie pripojenia na koniec opravy (potom sa pripája aj tak – výlučne otvorený oddiel jadro
/// nepripojí, chyba sa ohlási ako doteraz). Krátko – pripája aj hlavná slučka.
const ZAPIS_CAKANIE: Duration = Duration::from_secs(5);

/// `O_EXCL` pre blokové zariadenie: otvorenie zlyhá (EBUSY), ak je oddiel pripojený.
const O_EXCL: i32 = 0o200;

thread_local! {
    /// **H396:** toto vlákno drží [`ZAPIS`] cez [`zamkni_zapis`] (zámok nie je opakovateľný).
    static DRZI_ZAPIS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// **H396:** [`ZAPIS`] pre volajúceho, ktorý pod ním pripája oddiel ([`pripoj_fat`]); uvoľnením príznak vlákna
/// zmizne.
pub struct ZamokZapisu {
    _g: MutexGuard<'static, ()>,
}

impl Drop for ZamokZapisu {
    fn drop(&mut self) {
        DRZI_ZAPIS.with(|d| d.set(false));
    }
}

/// **H396 (čierna skrinka X96 23. 12.: `START_FAZA faza=slucka_domov_hybrid_hyfa ms=5030–5200` pri každom
/// štarte):** zámok zápisu karty s príznakom vlákna. Doteraz `aktualizacia::znacka_na_karte` a ďalšie (dôvody
/// reštartov, odklad Hýfy, riadený reštart a vypnutie) držali [`ZAPIS`] a potom pripájali oddiel cez
/// [`pripoj_fat`] → [`pred_pripojenim`] čakal **na zámok, ktorý drží to isté vlákno**, celých [`ZAPIS_CAKANIE`]
/// (5 s) a potom pripojil aj tak. Hlavná slučka tak pri štarte (základ chladenia Hýfy) stála 5 s.
pub fn zamkni_zapis() -> ZamokZapisu {
    let g = ZAPIS.lock().unwrap_or_else(|e| e.into_inner());
    DRZI_ZAPIS.with(|d| d.set(true));
    ZamokZapisu { _g: g }
}

/// Pred pripojením oddielu nosiča: počká (najviac [`ZAPIS_CAKANIE`]), kým nebeží oprava karty. Zámok sa drží len
/// počas samotného pripojenia (potom ho oprava nedostane – výlučné otvorenie pripojeného oddielu zlyhá).
/// **H396:** keď [`ZAPIS`] drží už toto vlákno ([`zamkni_zapis`]), nečaká sa – oprava teraz bežať nemôže.
pub fn pred_pripojenim() -> Option<MutexGuard<'static, ()>> {
    if DRZI_ZAPIS.with(|d| d.get()) {
        return None;
    }
    let od = Instant::now();
    loop {
        match ZAPIS.try_lock() {
            Ok(z) => return Some(z),
            Err(TryLockError::Poisoned(e)) => return Some(e.into_inner()),
            Err(TryLockError::WouldBlock) if od.elapsed() < ZAPIS_CAKANIE => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(TryLockError::WouldBlock) => return None,
        }
    }
}

/// Pripojí oddiel FAT nosiča (`vfat`, [`crate::sys::VOLBY_FAT`]) až po prípadnej oprave karty – zámok sa drží len
/// počas samotného pripojenia.
pub fn pripoj_fat(zdroj: &str, ciel: &str, priznaky: std::ffi::c_ulong) -> std::io::Result<()> {
    let _z = pred_pripojenim();
    crate::sys::pripoj_s_volbami(zdroj, ciel, "vfat", priznaky, crate::sys::VOLBY_FAT)
}

/// Je `/dev/<oddiel>` pripojený na zápis? (`/proc/mounts`)
fn pripojeny_na_zapis(mounts: &str, oddiel: &str) -> bool {
    let zar = format!("/dev/{oddiel}");
    mounts.lines().any(|r| {
        let mut c = r.split_whitespace();
        c.next() == Some(zar.as_str()) && c.nth(2).is_some_and(|v| v.split(',').any(|x| x == "rw"))
    })
}

/// Hlásilo jadro pri pripojení `oddiel` nečisté odpojenie? (záznamy `/dev/kmsg`)
fn necisty_pri_pripojeni(kmsg: &str, oddiel: &str) -> bool {
    let hladane = format!("FAT-fs ({oddiel}): Volume was not properly unmounted");
    kmsg.lines().any(|r| r.contains(&hladane))
}

/// Všetky záznamy `/dev/kmsg` od štartu (neblokujúce čítanie).
pub fn kmsg_od_startu() -> String {
    use std::os::unix::fs::OpenOptionsExt;
    let mut text = String::new();
    let Ok(mut f) = fs::OpenOptions::new().read(true).custom_flags(0o4000).open("/dev/kmsg") else {
        return text;
    };
    let mut buf = vec![0u8; 8192];
    for _ in 0..20_000 {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                text.push_str(&String::from_utf8_lossy(&buf[..n]));
                text.push('\n');
            }
            // EPIPE = záznam sa medzitým prepísal – čítať ďalej; EAGAIN = koniec
            Err(e) if e.raw_os_error() == Some(32) => continue,
            Err(_) => break,
        }
    }
    text
}

/// Výsledok kontroly oddielu len čítaním: základná a úplná (`Err` – úplná sa nedala, napr. tabuľka FAT nad
/// 64 MiB alebo nejednoznačný typ FAT).
type Kontrola = (Vysledok, Result<Analyza, String>);

fn skontroluj_oddiel(oddiel: &str) -> Option<std::io::Result<Kontrola>> {
    let mut f = fs::File::open(format!("/dev/{oddiel}")).ok()?;
    let mut s = [0u8; 512];
    f.read_exact(&mut s).ok()?;
    // len oddiely FAT: podpis a typ v rozšírenom bloku parametrov (FAT32 posun 82, FAT12/16 posun 54)
    let fat = s[510..512] == [0x55, 0xAA] && (&s[82..85] == b"FAT" || &s[54..57] == b"FAT");
    fat.then(|| {
        let v = kontrola_fat::skontroluj(&mut f)?;
        let a = oprava_fat::analyzuj(&mut f).map_err(|e| e.to_string());
        Ok((v, a))
    })
}

/// Čo smie kontrola pri štarte s oddielom urobiť (H322).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zasah {
    /// len hlásenie – nič sa nezapíše
    Hlasenie(Dovod),
    /// sama: zmazať značku nečistého odpojenia (súborový systém bez chýb)
    Znacka,
    /// skutočná oprava – len po otázke na TV a odpovedi človeka
    Otazka,
}

/// Prečo sa oddiel len hlási.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dovod {
    /// nie je čo robiť
    VPoriadku,
    /// 1. (systémový) oddiel – nikdy sa doň nezapisuje
    Systemovy,
    /// vstavaná pamäť (eMMC)
    Vstavana,
    /// pripojený na zápis
    Pripojeny,
    /// poistka opravy (poškodený strom priečinkov, stratený neprázdny priečinok …)
    Poistka,
}

/// Stav oddielu po kontrole len čítaním (vstup rozhodnutia [`rozhodni`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StavOddielu {
    /// poradie oddielu na nosiči (1 = systémový)
    pub cislo: u32,
    /// pripojený na zápis
    pub rw: bool,
    /// vstavaná pamäť (eMMC)
    pub vstavana: bool,
    /// skutočná chyba súborového systému (základná alebo úplná kontrola)
    pub chyba: bool,
    /// značka nečistého odpojenia
    pub necisty: bool,
    /// oprava nemá poistku ([`Analyza::smie_opravit`])
    pub bez_poistky: bool,
}

/// **Pravidlo H322:** 1. oddiel, vstavaná pamäť a pripojený oddiel len hlásenie; pri skutočnej chybe otázka na TV
/// (ak oprava nemá poistku); bez chyby smie krabička sama zmazať len značku nečistého odpojenia.
pub fn rozhodni(s: StavOddielu) -> Zasah {
    if !s.chyba && !s.necisty {
        return Zasah::Hlasenie(Dovod::VPoriadku);
    }
    if s.cislo <= 1 {
        return Zasah::Hlasenie(Dovod::Systemovy);
    }
    if s.vstavana {
        return Zasah::Hlasenie(Dovod::Vstavana);
    }
    if s.rw {
        return Zasah::Hlasenie(Dovod::Pripojeny);
    }
    match (s.chyba, s.bez_poistky) {
        (true, true) => Zasah::Otazka,
        (true, false) => Zasah::Hlasenie(Dovod::Poistka),
        (false, _) => Zasah::Znacka,
    }
}

/// Číslo oddielu z mena (`mmcblk0p2` → 2, `sda3` → 3); `None` = meno bez čísla oddielu.
fn cislo_oddielu(oddiel: &str) -> Option<u32> {
    let bez = oddiel.trim_end_matches(|c: char| c.is_ascii_digit());
    if bez.len() == oddiel.len() || bez.is_empty() {
        return None;
    }
    // celý disk `mmcblk0`, `loop3`, `nvme0n1` končí číslicou, oddiel má pred číslom `p`
    let disk_s_cislom = ["mmcblk", "loop", "nvme"].iter().any(|p| oddiel.starts_with(p));
    if disk_s_cislom && !(bez.ends_with('p') && bez[..bez.len() - 1].ends_with(|c: char| c.is_ascii_digit()))
    {
        return None;
    }
    oddiel[bez.len()..].parse().ok()
}

/// Výlučné otvorenie nepripojeného oddielu na zápis – **nikdy 1. (systémový) oddiel** (druhá poistka pravidla H322
/// priamo pri otvorení zariadenia).
fn otvor_na_zapis(oddiel: &str) -> Result<fs::File, String> {
    use std::os::unix::fs::OpenOptionsExt;
    match cislo_oddielu(oddiel) {
        Some(c) if c >= 2 => {}
        _ => return Err("systémový oddiel sa neopravuje".into()),
    }
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(O_EXCL)
        .open(format!("/dev/{oddiel}"))
        .map_err(|e| format!("výlučné otvorenie: {e}"))
}

/// To jediné, čo smie krabička urobiť sama: zmaže značku nečistého odpojenia nepripojeného oddielu (2.–4.) pod
/// zámkom [`ZAPIS`], výlučne otvoreného – len keď je súborový systém bez chýb ([`kontrola_fat::oprav_znacky`]).
/// Vráti (zmazaná, základná kontrola po zápise, úplná kontrola po zápise).
fn zmaz_znacku(oddiel: &str) -> Result<(bool, Vysledok, Analyza), String> {
    let _z = ZAPIS.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = otvor_na_zapis(oddiel)?;
    let pred = oprava_fat::analyzuj(&mut f).map_err(|e| e.to_string())?;
    if pred.chyba() {
        return Err("súborový systém má chyby – značka ostáva".into());
    }
    let (zmazana, _) = kontrola_fat::oprav_znacky(&mut f).map_err(|e| format!("zápis značky: {e}"))?;
    if zmazana {
        f.sync_all().map_err(|e| format!("zápis na kartu: {e}"))?;
        crate::sys::zabudni_v_pamati(&f);
    }
    let v = kontrola_fat::skontroluj(&mut f).map_err(|e| format!("kontrola po zápise: {e}"))?;
    let a = oprava_fat::analyzuj(&mut f).map_err(|e| format!("kontrola po zápise: {e}"))?;
    Ok((zmazana, v, a))
}

/// Skutočná oprava nepripojeného oddielu (2.–4.) – **volá sa len po potvrdení človekom na TV** ([`OtazkaOpravy`]).
/// Pod zámkom [`ZAPIS`], výlučne otvorený; pred zápisom dve čítania (medzi nimi vyprázdnená vyrovnávacia pamäť) –
/// keď sa líšia, nezapíše sa nič; po zápise fsync, vyprázdnenie vyrovnávacej pamäte a nová kontrola priamo z karty.
fn oprav_oddiel(oddiel: &str) -> Result<(Oprava, Vysledok), String> {
    let _z = ZAPIS.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = otvor_na_zapis(oddiel)?;
    crate::sys::zabudni_v_pamati(&f);
    let prve = oprava_fat::analyzuj(&mut f).map_err(|e| e.to_string())?;
    crate::sys::zabudni_v_pamati(&f);
    let druhe = oprava_fat::analyzuj(&mut f).map_err(|e| e.to_string())?;
    if prve != druhe {
        return Err("dve čítania oddielu sa líšia – karta číta nespoľahlivo, nič sa nezapísalo".into());
    }
    let mut o = oprava_fat::oprav(&mut f).map_err(|e| e.to_string())?;
    if o.zapisanych_sektorov > 0 {
        f.sync_all().map_err(|e| format!("zápis na kartu: {e}"))?;
        crate::sys::zabudni_v_pamati(&f);
        o.po = oprava_fat::analyzuj(&mut f).map_err(|e| format!("kontrola po oprave: {e}"))?;
    }
    let v = kontrola_fat::skontroluj(&mut f).map_err(|e| format!("kontrola po oprave: {e}"))?;
    Ok((o, v))
}

/// Oprava oddielu, ktorú **potvrdil človek na TV** – riadok do záznamu a zberaču.
pub fn oprav_potvrdeny(oddiel: &str) -> String {
    let c = cislo_oddielu(oddiel).unwrap_or(0);
    match oprav_oddiel(oddiel) {
        Ok((op, po)) if op.uspesna() => format!(
            "kontrola karty – oprava potvrdená na TV: {c}. oddiel {} ({})",
            oprava_fat::popis(&po, &op.po, false, false),
            oprava_fat::popis_opravy(&op)
        ),
        Ok((op, po)) => {
            let dovod = if op.zapisanych_sektorov == 0 {
                format!("oprava sa nerobí: {}", oprava_fat::popis_prekazok(&op.pred))
            } else {
                format!("po oprave ostali chyby – {}", oprava_fat::popis_opravy(&op))
            };
            format!(
                "kontrola karty – oprava potvrdená na TV: {c}. oddiel {} ({dovod}) – POZOR: kartu vložiť do PC a vo \
                 Windows „Skenovať a opraviť“",
                oprava_fat::popis(&po, &op.po, false, false)
            )
        }
        Err(e) => format!(
            "kontrola karty – oprava potvrdená na TV: {c}. oddiel /dev/{oddiel} (oprava nešla: {e}) – POZOR: kartu \
             vložiť do PC a vo Windows „Skenovať a opraviť“"
        ),
    }
}

/// Oddiel so skutočnou chybou, ktorý čaká na otázku na TV ([`OtazkaOpravy`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cakajuci {
    /// meno oddielu (`mmcblk0p2`)
    pub oddiel: String,
    /// poradie oddielu na nosiči (2–4)
    pub cislo: u32,
    /// koľko zásahov by oprava urobila ([`Analyza::zasahov_spolu`]; najmenej 1)
    pub zasahov: u64,
}

/// Oddiely, ktoré kontrola pri štarte našla so skutočnou chybou a smú sa opraviť po potvrdení človekom – hlavná
/// slučka ich odovzdá automatu [`OtazkaOpravy`] ([`vezmi_cakajuce`]).
static CAKAJUCE: Mutex<Vec<Cakajuci>> = Mutex::new(Vec::new());

/// Oddiely čakajúce na otázku od posledného volania.
pub fn vezmi_cakajuce() -> Vec<Cakajuci> {
    std::mem::take(&mut *CAKAJUCE.lock().unwrap_or_else(|e| e.into_inner()))
}

/// **H418:** nosič oddielu pre texty otázky (`tv_obrazovka/otazka.rs`): `mmcblk…` = karta (SD), `sd…` = USB kľúč
/// (alebo USB disk), iné = neznámy (otázka povie neutrálne „úložisko“).
pub fn nosic_oddielu(oddiel: &str) -> &'static str {
    if oddiel.starts_with("mmcblk") {
        "karta"
    } else if oddiel.starts_with("sd") {
        "kluc"
    } else {
        "nezname"
    }
}

/// Druh otázky pre dialóg na obrazovke (`tv_obrazovka/otazka.rs`).
pub const DRUH_OTAZKY: &str = "oprava_karty";
/// Slovo tlačidla, ktoré opravu spustí.
pub const VOLBA_OPRAVIT: &str = "opravit";
/// Ako dlho čaká otázka na človeka; potom ostáva len hlásenie.
pub const LEHOTA_OTAZKY: Duration = Duration::from_secs(10 * 60);
/// Otázka sa Domovu opakuje (panel sa po štarte Domova alebo po inom paneli ukáže znova).
const OPAKOVANIE_OTAZKY: Duration = Duration::from_secs(15);
/// Čísla otázok kontroly karty – mimo čísel klonu karty (tie rastú od 1).
const PRVE_ID: u64 = 1_000_000_000;

/// Výstup automatu otázky pre hlavnú slučku.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vystup {
    /// riadok pre Domov (`OTAZKA …`, `OTAZKA_ZAVRI …`)
    Domovu(String),
    /// riadok do záznamu a zberaču
    Dennik(String),
    /// človek potvrdil – opraviť oddiel ([`oprav_potvrdeny`], vo vlákne)
    Oprav(String),
}

/// **Otázka na TV pred skutočnou opravou** (H322): po jednom oddiele; otázka sa ukáže, keď Domov môže (nie počas
/// filmu), opakuje sa každých [`OPAKOVANIE_OTAZKY`] a po [`LEHOTA_OTAZKY`] bez odpovede sa zavrie – ostáva len
/// hlásenie. Opravu spustí len odpoveď [`VOLBA_OPRAVIT`], ktorá prešla bránou človeka; odpoveď robota (Hýfa) sa
/// zahodí a otázka ostáva. Každý oddiel sa v jednom behu pýta najviac raz.
#[derive(Debug, Default)]
pub struct OtazkaOpravy {
    rad: std::collections::VecDeque<Cakajuci>,
    /// (číslo otázky, oddiel, kedy sa prvý raz ukázala, kedy sa naposledy poslala)
    otvorena: Option<(u64, Cakajuci, Instant, Instant)>,
    poradie: u64,
    /// oddiely, na ktoré sa už v tomto behu pýtalo
    pytane: Vec<String>,
}

impl OtazkaOpravy {
    pub fn nova() -> OtazkaOpravy {
        OtazkaOpravy::default()
    }

    /// Čaká otázka na obrazovke alebo v rade?
    #[cfg(test)]
    pub fn aktivna(&self) -> bool {
        self.otvorena.is_some() || !self.rad.is_empty()
    }

    /// Kontrola našla oddiel so skutočnou chybou (v jednom behu sa na oddiel pýta raz).
    pub fn pridaj(&mut self, c: Cakajuci) {
        if c.cislo >= 2 && !self.pytane.contains(&c.oddiel) {
            self.pytane.push(c.oddiel.clone());
            self.rad.push_back(c);
        }
    }

    fn riadok_otazky(id: u64, c: &Cakajuci) -> String {
        crate::otazka::Otazka::nova(id, DRUH_OTAZKY)
            .s("oddiel", c.cislo)
            .s("zasahov", c.zasahov)
            .s("nosic", nosic_oddielu(&c.oddiel))
            .riadok()
    }

    /// Krok hlavnej slučky: `domov_moze` = Domov beží a smie ukázať panel, `odpovede` = riadky `ODPOVED …` Domova,
    /// `od_cloveka` = posledný kláves pred odpoveďou stlačil človek (brána človeka).
    pub fn krok(
        &mut self,
        teraz: Instant,
        domov_moze: bool,
        odpovede: &[String],
        od_cloveka: bool,
    ) -> Vec<Vystup> {
        let mut v = Vec::new();
        for r in odpovede {
            let Some((id, volba)) = crate::otazka::odpoved_z_riadku(r) else { continue };
            let Some((oid, c, _, _)) = &self.otvorena else { continue };
            if *oid != id {
                continue;
            }
            let (c, opravit) = (c.clone(), volba == VOLBA_OPRAVIT);
            if opravit && !od_cloveka {
                v.push(Vystup::Dennik(format!(
                    "kontrola karty – odpoveď „{volba}“ na otázku opravy {}. oddielu bez klávesu človeka (robot?) – \
                     zahodená, nič sa nezapísalo",
                    c.cislo
                )));
                continue;
            }
            self.otvorena = None;
            v.push(Vystup::Domovu(crate::otazka::riadok_zavri(id)));
            if opravit {
                v.push(Vystup::Dennik(format!(
                    "kontrola karty – oprava {}. oddielu potvrdená človekom na TV",
                    c.cislo
                )));
                v.push(Vystup::Oprav(c.oddiel));
            } else {
                v.push(Vystup::Dennik(format!(
                    "kontrola karty – oprava {}. oddielu odmietnutá na TV („{volba}“) – nič sa nezapísalo, ostáva \
                     hlásenie",
                    c.cislo
                )));
            }
        }
        if let Some((id, c, od, poslana)) = &mut self.otvorena {
            if teraz.saturating_duration_since(*od) >= LEHOTA_OTAZKY {
                v.push(Vystup::Domovu(crate::otazka::riadok_zavri(*id)));
                v.push(Vystup::Dennik(format!(
                    "kontrola karty – otázka opravy {}. oddielu bez odpovede {} min – nič sa nezapísalo, ostáva \
                     hlásenie",
                    c.cislo,
                    LEHOTA_OTAZKY.as_secs() / 60
                )));
                self.otvorena = None;
            } else if domov_moze && teraz.saturating_duration_since(*poslana) >= OPAKOVANIE_OTAZKY {
                *poslana = teraz;
                v.push(Vystup::Domovu(Self::riadok_otazky(*id, c)));
            }
        }
        if self.otvorena.is_none()
            && domov_moze
            && let Some(c) = self.rad.pop_front()
        {
            let id = PRVE_ID + self.poradie;
            self.poradie += 1;
            v.push(Vystup::Dennik(format!(
                "kontrola karty – otázka na TV: opraviť {}. oddiel? (zásahov: {}; bez odpovede {} min len hlásenie)",
                c.cislo,
                c.zasahov,
                LEHOTA_OTAZKY.as_secs() / 60
            )));
            v.push(Vystup::Domovu(Self::riadok_otazky(id, &c)));
            self.otvorena = Some((id, c, teraz, teraz));
        }
        v
    }

    /// Kedy najneskôr treba ďalší krok (opakovanie otázky, lehota).
    pub fn termin(&self) -> Option<Instant> {
        self.otvorena
            .as_ref()
            .map(|(_, _, od, poslana)| (*od + LEHOTA_OTAZKY).min(*poslana + OPAKOVANIE_OTAZKY))
    }
}

/// Riadok kontroly nosiča `disk` (napr. `mmcblk0`, `sda`); `popis` – „SD karta“, „USB kľúč“, „vstavaná eMMC“.
/// Sama zmaže len značku nečistého odpojenia (2.–4. oddiel); oddiely so skutočnou chybou, ktoré sa smú opraviť po
/// potvrdení človekom, zapíše do [`vezmi_cakajuce`] – kto sa nepýta (server zberača bez TV), nechá len hlásenie.
pub fn riadok(disk: &str, popis: &str) -> String {
    let (r, cakajuce) = riadok_a_cakajuce(disk, popis);
    CAKAJUCE.lock().unwrap_or_else(|e| e.into_inner()).extend(cakajuce);
    r
}

/// Ako [`riadok`]; oddiely čakajúce na otázku vráti (nezapíše ich do spoločného zoznamu).
fn riadok_a_cakajuce(disk: &str, popis: &str) -> (String, Vec<Cakajuci>) {
    // nikdy nič nezapisovať do vstavanej pamäte (X96 – pokyny projektu)
    let vstavana = popis.contains("eMMC");
    let mounts = fs::read_to_string("/proc/mounts").unwrap_or_default();
    let kmsg = kmsg_od_startu();
    let mut casti = Vec::new();
    let mut cakajuce = Vec::new();
    let (mut chyba, mut necisty) = (false, false);
    let zle = |k: &Kontrola| k.0.chyba() || k.1.as_ref().is_ok_and(Analyza::chyba);
    for c in 1..=4u32 {
        let o = crate::oddiel_merani::meno_oddielu(disk, c);
        if !Path::new("/sys/class/block").join(&o).exists() {
            continue;
        }
        let rw = pripojeny_na_zapis(&mounts, &o);
        let mut v = skontroluj_oddiel(&o);
        // pripojený oddiel: chyba môže byť len zápis práve teraz – ešte raz o 5 s
        if rw && matches!(&v, Some(Ok(k)) if zle(k)) {
            std::thread::sleep(Duration::from_secs(5));
            v = skontroluj_oddiel(&o);
        }
        let (x, a) = match v {
            None => continue,
            Some(Err(e)) => {
                chyba = true;
                casti.push(format!("{c}. oddiel: POZOR – nedá sa prečítať ({e})"));
                continue;
            }
            Some(Ok(k)) => k,
        };
        let pri_pripojeni = necisty_pri_pripojeni(&kmsg, &o);
        let a = match a {
            Ok(a) => a,
            Err(e) => {
                // úplná kontrola sa nedala – len základná ako doteraz, nič sa neopravuje
                chyba |= x.chyba();
                necisty |= if rw { pri_pripojeni || x.fat_necisty } else { x.necisty() };
                casti.push(format!(
                    "{c}. oddiel {} (úplná kontrola: {e})",
                    kontrola_fat::popis(&x, rw, pri_pripojeni)
                ));
                continue;
            }
        };
        let je_chyba = a.chyba() || x.chyba();
        let je_necisty = if rw { pri_pripojeni || x.fat_necisty } else { x.necisty() || a.necisty };
        let zasah = rozhodni(StavOddielu {
            cislo: c,
            rw,
            vstavana,
            chyba: je_chyba,
            necisty: je_necisty,
            bez_poistky: a.smie_opravit(),
        });
        if zasah == Zasah::Znacka {
            // jediný zápis bez otázky: značka nečistého odpojenia pri bezchybnom súborovom systéme
            match zmaz_znacku(&o) {
                Ok((true, po, po_a)) => {
                    chyba |= po_a.chyba() || po.chyba();
                    necisty |= po.necisty() || po_a.necisty;
                    casti.push(format!(
                        "{c}. oddiel {} (zmazaná značka nečistého odpojenia)",
                        oprava_fat::popis(&po, &po_a, false, false)
                    ));
                }
                Ok((false, po, po_a)) => {
                    chyba |= po_a.chyba() || po.chyba();
                    necisty |= po.necisty() || po_a.necisty;
                    casti.push(format!(
                        "{c}. oddiel {} (značka ostáva – tabuľka FAT sa nedala overiť celá)",
                        oprava_fat::popis(&po, &po_a, false, false)
                    ));
                }
                Err(e) => {
                    necisty = true;
                    casti.push(format!(
                        "{c}. oddiel {} (značka ostáva: {e})",
                        oprava_fat::popis(&x, &a, false, false)
                    ));
                }
            }
            continue;
        }
        chyba |= je_chyba;
        necisty |= je_necisty;
        let mut t = format!("{c}. oddiel {}", oprava_fat::popis(&x, &a, rw, pri_pripojeni));
        match zasah {
            Zasah::Otazka => {
                t += " (neopravuje sa sám – oprava len po potvrdení na TV)";
                cakajuce.push(Cakajuci {
                    oddiel: o.clone(),
                    cislo: c,
                    zasahov: (a.zasahov_spolu as u64).max(1),
                });
            }
            Zasah::Hlasenie(Dovod::Systemovy) => t += " (systémový oddiel – neopravuje sa, len hlásenie)",
            Zasah::Hlasenie(Dovod::Pripojeny) if je_chyba => t += " (pripojený na zápis – neopravuje sa)",
            Zasah::Hlasenie(Dovod::Vstavana) if je_chyba => t += " (vstavaná pamäť – neopravuje sa)",
            Zasah::Hlasenie(Dovod::Poistka) => {
                t += &format!(" (oprava sa nerobí: {})", oprava_fat::popis_prekazok(&a));
            }
            _ => {}
        }
        casti.push(t);
    }
    let rada = if chyba {
        " – POZOR: kartu vložiť do PC a vo Windows „Skenovať a opraviť“"
    } else if necisty {
        " – nie je to naliehavé: pri najbližšom vložení do PC „Skenovať a opraviť“"
    } else {
        ""
    };
    let r = if casti.is_empty() {
        format!("kontrola karty – {popis}: žiadny oddiel FAT")
    } else {
        format!("kontrola karty – {popis}: {}{rada}", casti.join("; "))
    };
    (r, cakajuce)
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// **H418:** otázka opravy povie nosič – karta (mmcblk), USB kľúč (sd…), inak neutrálne.
    #[test]
    fn h418_nosic_otazky() {
        assert_eq!(nosic_oddielu("mmcblk0p2"), "karta");
        assert_eq!(nosic_oddielu("sda2"), "kluc");
        assert_eq!(nosic_oddielu("nvme0n1p2"), "nezname");
        let r = OtazkaOpravy::riadok_otazky(7, &Cakajuci { oddiel: "sda3".into(), cislo: 3, zasahov: 2 });
        assert!(r.contains("nosic=kluc") && r.contains("oddiel=3"), "{r}");
    }

    #[test]
    fn pripojenie_a_hlasenie_jadra() {
        let m =
            "/dev/mmcblk0p1 /boot vfat rw,relatime,fmask=0022 0 0\n/dev/mmcblk0p2 /x vfat ro,relatime 0 0\n";
        assert!(pripojeny_na_zapis(m, "mmcblk0p1"));
        assert!(!pripojeny_na_zapis(m, "mmcblk0p2"));
        assert!(!pripojeny_na_zapis(m, "mmcblk0p3"));
        let k =
            "4,512,1234,-;FAT-fs (mmcblk0p2): Volume was not properly unmounted. Some data may be corrupt.";
        assert!(necisty_pri_pripojeni(k, "mmcblk0p2"));
        assert!(!necisty_pri_pripojeni(k, "mmcblk0p1"));
    }

    /// Ignorovaná skúška pre CI: celý riadok kontroly na skutočnom blokovom zariadení s oddielmi
    /// (`SKLENIK_KARTA_DISK`, napr. `loop3` – slučka `losetup -P` s poškodenými obrazmi z KORENÍ). Riadok `KARTA`
    /// (kontrola pri štarte – nesmie zapísať nič okrem značky nečistého odpojenia), riadky `KARTA_CAKA` (oddiely pre
    /// otázku na TV) a s `SKLENIK_KARTA_POTVRD=1` aj `KARTA_OPRAVA` (oprava ako po potvrdení človekom). CI potom
    /// oddiely nezávisle skontroluje (`fsck.fat -n`) a porovná tie, ktoré sa meniť nesmeli.
    #[test]
    #[ignore]
    fn riadok_na_skutocnom_disku() {
        let disk = std::env::var("SKLENIK_KARTA_DISK").expect("SKLENIK_KARTA_DISK");
        let (r, cakajuce) = riadok_a_cakajuce(&disk, "SD karta");
        println!("KARTA {r}");
        for c in &cakajuce {
            println!("KARTA_CAKA cislo={} oddiel={} zasahov={}", c.cislo, c.oddiel, c.zasahov);
        }
        if std::env::var("SKLENIK_KARTA_POTVRD").is_ok_and(|v| v == "1") {
            for c in &cakajuce {
                println!("KARTA_OPRAVA {}", oprav_potvrdeny(&c.oddiel));
            }
            // systémový oddiel sa nedá opraviť ani priamym volaním
            println!("KARTA_OPRAVA {}", oprav_potvrdeny(&crate::oddiel_merani::meno_oddielu(&disk, 1)));
        }
    }

    fn stav(cislo: u32, chyba: bool, necisty: bool) -> StavOddielu {
        StavOddielu { cislo, rw: false, vstavana: false, chyba, necisty, bez_poistky: true }
    }

    /// **H322 (pravidlo vlastníka 18. 12., mapa rizík H326 bod 3):** sama smie krabička len značku nečistého
    /// odpojenia; skutočná oprava ide cez otázku; 1. (systémový) oddiel sa nikdy neopravuje – ani značka.
    #[test]
    fn h322_pravidlo_zasahu() {
        // 1. oddiel: vždy len hlásenie
        for (chyba, necisty) in [(true, false), (true, true), (false, true)] {
            assert_eq!(rozhodni(stav(1, chyba, necisty)), Zasah::Hlasenie(Dovod::Systemovy));
            assert_eq!(rozhodni(stav(0, chyba, necisty)), Zasah::Hlasenie(Dovod::Systemovy));
        }
        assert_eq!(rozhodni(stav(1, false, false)), Zasah::Hlasenie(Dovod::VPoriadku));
        for c in 2..=4 {
            assert_eq!(rozhodni(stav(c, false, false)), Zasah::Hlasenie(Dovod::VPoriadku));
            // len značka → sama; skutočná chyba (aj so značkou) → otázka, nikdy sama
            assert_eq!(rozhodni(stav(c, false, true)), Zasah::Znacka);
            assert_eq!(rozhodni(stav(c, true, false)), Zasah::Otazka);
            assert_eq!(rozhodni(stav(c, true, true)), Zasah::Otazka);
            // poistka opravy, pripojený oddiel a vstavaná pamäť: len hlásenie – ani značka
            assert_eq!(
                rozhodni(StavOddielu { bez_poistky: false, ..stav(c, true, true) }),
                Zasah::Hlasenie(Dovod::Poistka)
            );
            for (chyba, necisty) in [(true, false), (false, true)] {
                assert_eq!(
                    rozhodni(StavOddielu { rw: true, ..stav(c, chyba, necisty) }),
                    Zasah::Hlasenie(Dovod::Pripojeny)
                );
                assert_eq!(
                    rozhodni(StavOddielu { vstavana: true, ..stav(c, chyba, necisty) }),
                    Zasah::Hlasenie(Dovod::Vstavana)
                );
            }
        }
        // žiadny stav 1. oddielu ani vstavanej pamäte nevedie k zápisu
        for cislo in [0, 1] {
            for bity in 0..32u32 {
                let s = StavOddielu {
                    cislo,
                    rw: bity & 1 != 0,
                    vstavana: bity & 2 != 0,
                    chyba: bity & 4 != 0,
                    necisty: bity & 8 != 0,
                    bez_poistky: bity & 16 != 0,
                };
                assert!(matches!(rozhodni(s), Zasah::Hlasenie(_)), "{s:?}");
            }
        }
    }

    /// Číslo oddielu z mena; zápis na 1. oddiel a na celý disk odmietne už otvorenie (bez dotyku zariadenia).
    #[test]
    fn h322_systemovy_oddiel_sa_neotvori_na_zapis() {
        assert_eq!(cislo_oddielu("mmcblk0p1"), Some(1));
        assert_eq!(cislo_oddielu("mmcblk1p2"), Some(2));
        assert_eq!(cislo_oddielu("sda1"), Some(1));
        assert_eq!(cislo_oddielu("sdb3"), Some(3));
        assert_eq!(cislo_oddielu("loop3p4"), Some(4));
        assert_eq!(cislo_oddielu("nvme0n1p2"), Some(2));
        for cely in ["mmcblk0", "sda", "loop3", "nvme0n1", "", "2"] {
            assert_eq!(cislo_oddielu(cely), None, "{cely}");
        }
        for o in ["mmcblk0p1", "sda1", "loop3p1", "mmcblk0", "sda", "nvme0n1"] {
            assert_eq!(otvor_na_zapis(o).err().as_deref(), Some("systémový oddiel sa neopravuje"), "{o}");
            let r = oprav_potvrdeny(o);
            assert!(r.contains("oprava nešla: systémový oddiel sa neopravuje"), "{r}");
        }
        assert_eq!(zmaz_znacku("mmcblk0p1").err().as_deref(), Some("systémový oddiel sa neopravuje"));
    }

    fn caka(cislo: u32) -> Cakajuci {
        Cakajuci { oddiel: format!("mmcblk0p{cislo}"), cislo, zasahov: 3 }
    }

    fn odpoved(v: &[Vystup], volba: &str) -> Vec<String> {
        let id = v
            .iter()
            .find_map(|x| match x {
                Vystup::Domovu(r) => match crate::otazka::z_riadku(r) {
                    Some(crate::otazka::RiadokOtazky::Otazka(o)) => Some(o.id),
                    _ => None,
                },
                _ => None,
            })
            .expect("otázka");
        vec![crate::otazka::riadok_odpovede(id, volba)]
    }

    fn opravy(v: &[Vystup]) -> Vec<&str> {
        v.iter()
            .filter_map(|x| match x {
                Vystup::Oprav(o) => Some(o.as_str()),
                _ => None,
            })
            .collect()
    }

    /// **H322:** oprava sa spustí len po odpovedi „opravit“ od človeka; robot (Hýfa), odmietnutie, Späť ani
    /// mlčanie nič nespustia.
    #[test]
    fn h322_otazka_opravy_len_po_potvrdeni_clovekom() {
        let t0 = Instant::now();
        let mut q = OtazkaOpravy::nova();
        assert!(q.krok(t0, true, &[], false).is_empty() && !q.aktivna());
        // 1. oddiel sa do otázky nedostane ani omylom
        q.pridaj(caka(1));
        assert!(!q.aktivna());
        q.pridaj(caka(2));
        q.pridaj(caka(2));
        q.pridaj(caka(3));
        // Domov nemôže (film) – otázka čaká v rade, nič sa nespustí
        assert!(q.krok(t0, false, &[], true).is_empty() && q.aktivna());
        let v = q.krok(t0, true, &[], false);
        let Some(Vystup::Domovu(r)) = v.iter().find(|x| matches!(x, Vystup::Domovu(_))) else {
            panic!("{v:?}")
        };
        let Some(crate::otazka::RiadokOtazky::Otazka(o)) = crate::otazka::z_riadku(r) else { panic!("{r}") };
        assert_eq!((o.druh.as_str(), o.cislo("oddiel"), o.cislo("zasahov")), (DRUH_OTAZKY, Some(2), Some(3)));
        assert!(o.id >= PRVE_ID);
        assert!(opravy(&v).is_empty());
        // odpoveď robota: zahodená, otázka ostáva
        let od = odpoved(&v, VOLBA_OPRAVIT);
        let x = q.krok(t0 + Duration::from_secs(1), true, &od, false);
        assert!(
            opravy(&x).is_empty()
                && x.iter().any(|y| matches!(y, Vystup::Dennik(r) if r.contains("zahodená")))
        );
        assert!(q.otvorena.is_some());
        // odpoveď na cudzie číslo otázky (klon karty) nič
        let cudzia = vec![crate::otazka::riadok_odpovede(1, VOLBA_OPRAVIT)];
        assert!(opravy(&q.krok(t0 + Duration::from_secs(2), true, &cudzia, true)).is_empty());
        // opakovanie otázky po 15 s
        let x = q.krok(t0 + Duration::from_secs(16), true, &[], false);
        assert!(matches!(&x[..], [Vystup::Domovu(r)] if r.starts_with("OTAZKA id=")), "{x:?}");
        assert!(q.termin().is_some());
        // človek potvrdil: oprava práve tohto oddielu, potom otázka na ďalší
        let x = q.krok(t0 + Duration::from_secs(20), true, &od, true);
        assert_eq!(opravy(&x), ["mmcblk0p2"]);
        assert!(x.iter().any(|y| matches!(y, Vystup::Domovu(r) if r.starts_with("OTAZKA_ZAVRI "))));
        let Some(Vystup::Domovu(r)) = x.iter().rfind(|y| matches!(y, Vystup::Domovu(_))) else { panic!() };
        assert!(r.contains("oddiel=3"), "{r}");
        // odmietnutie („nie“, Späť) – ani s klávesom človeka sa nič nespustí
        let x2 = q.krok(t0 + Duration::from_secs(21), true, &odpoved(&x[2..], "nie"), true);
        assert!(
            opravy(&x2).is_empty()
                && x2.iter().any(|y| matches!(y, Vystup::Dennik(r) if r.contains("odmietnutá")))
        );
        assert!(!q.aktivna() && q.termin().is_none());
        // na ten istý oddiel sa v tomto behu už nepýta
        q.pridaj(caka(3));
        assert!(!q.aktivna());
        // mlčanie: po lehote sa otázka zavrie, nič sa nespustí; neskorá odpoveď už nič
        q.pridaj(caka(4));
        let v = q.krok(t0, true, &[], false);
        let od = odpoved(&v, VOLBA_OPRAVIT);
        let x = q.krok(t0 + LEHOTA_OTAZKY, true, &[], true);
        assert!(
            opravy(&x).is_empty()
                && x.iter().any(|y| matches!(y, Vystup::Dennik(r) if r.contains("bez odpovede")))
        );
        assert!(opravy(&q.krok(t0 + LEHOTA_OTAZKY + Duration::from_secs(1), true, &od, true)).is_empty());
        for volba in [crate::otazka::SPAT, "ok", "", "OPRAVIT"] {
            let mut q = OtazkaOpravy::nova();
            q.pridaj(caka(2));
            let v = q.krok(t0, true, &[], false);
            let id = PRVE_ID;
            let r = format!("ODPOVED id={id} volba={volba}");
            assert!(opravy(&q.krok(t0, true, &[r], true)).is_empty(), "{volba} {v:?}");
        }
    }

    /// Zoznam čakajúcich oddielov sa hlavnej slučke odovzdá raz.
    #[test]
    fn h322_cakajuce_sa_odovzdaju_raz() {
        CAKAJUCE.lock().unwrap().push(caka(2));
        assert_eq!(vezmi_cakajuce(), vec![caka(2)]);
        assert!(vezmi_cakajuce().is_empty());
    }

    #[test]
    fn pripojenie_pocka_na_opravu() {
        // oprava drží zámok ~0,3 s – pripojenie počká a potom ho dostane
        let z = ZAPIS.lock().unwrap();
        let h = std::thread::spawn(|| {
            let od = Instant::now();
            let g = pred_pripojenim();
            (g.is_some(), od.elapsed())
        });
        std::thread::sleep(Duration::from_millis(300));
        drop(z);
        let (dostal, cakal) = h.join().unwrap();
        assert!(dostal && cakal >= Duration::from_millis(200) && cakal < ZAPIS_CAKANIE, "{cakal:?}");
        assert!(pred_pripojenim().is_some());
    }

    /// **H396:** vlákno, ktoré samo drží zámok zápisu ([`zamkni_zapis`]), pri pripájaní nečaká 5 s samo na seba;
    /// po uvoľnení príznak zmizne a pripojenie zámok znova dostane. Iné vlákno na držiteľa počká ako doteraz.
    #[test]
    fn h396_pripojenie_necaka_samo_na_seba() {
        let z = zamkni_zapis();
        let od = Instant::now();
        assert!(pred_pripojenim().is_none(), "zámok drží toto vlákno – nič sa nečaká a nič sa nevracia");
        assert!(od.elapsed() < Duration::from_secs(1), "{:?}", od.elapsed());
        let h = std::thread::spawn(|| {
            let od = Instant::now();
            let g = pred_pripojenim();
            (g.is_some(), od.elapsed())
        });
        std::thread::sleep(Duration::from_millis(300));
        drop(z);
        let (dostal, cakal) = h.join().unwrap();
        assert!(dostal && cakal >= Duration::from_millis(200), "iné vlákno počká na držiteľa: {cakal:?}");
        assert!(!DRZI_ZAPIS.with(|d| d.get()));
        assert!(pred_pripojenim().is_some());
    }
}

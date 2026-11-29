//! A6 – prehrávač filmu v správcovi systému (KLÍČ): obraz filmu na KMS bez kopírovania.
//!
//! Cesta jedného súboru (plán do Vianoc, cieľ A „film na TV“):
//!
//! ```text
//! súbor (MKV, MP4, TS) ─▶ jadro prehrávania LÝRA (media::prehravanie, R5d) ─pakety R5a─▶ dekodér V4L2 (meson-vdec,
//!   bcm2835-codec) ─snímky NV12 ako dmabuf─▶ rovina videa KMS (bez kópie) ◀─obnovenie displeja (udalosti DRM)─┘
//! ```
//!
//! - **Obnova podľa videa** (`kms::rezim_pre_video`): film 23,976 snímok/s ide v režime 1080p 23,976 Hz – každá
//!   snímka trvá presne jedno obnovenie (bez trhania 3:2) a vysielač HDMI beží na polovičnom takte oproti 60 Hz
//!   (chladnejšie, R158).
//! - **Žiadna kópia obrazu:** procesor snímku nečíta ani nekopíruje – dekodér zapisuje do pamäte, ktorú číta obvod
//!   obrazu. Procesor len rozoberá kontajner a odovzdáva pakety (~1 MB/s pri bežnom filme).
//! - **Hodiny:** bez zvuku (A6) monotónne hodiny od prvej snímky z časov obnovenia DRM; so zvukom (A7) hodiny zo
//!   zvuku – rozhodne jadro prehrávania (R5d, L6).
//! - **Oddelený proces** (`klic --prehraj`, spúšťa ho KLÍČ cez `/proc/self/exe` ako hybrid, R400): chyba alebo pád
//!   pri cudzom súbore nikdy nezastaví správcu systému (proces 1) ani strážny časovač.
//!
//! Výstup na stdout – riadky v pevnom tvare (rozoberá ich KLÍČ a E v prehľade):
//! ```text
//! FILM verzia=1 subor=<meno> kontajner=<f> tok=<H264|HEVC> video=<š>x<v> fps=<x.xxx> dekoder=<ovládač> rezim=<š>x<v>@<hz> ciel=<x>,<y>,<š>x<v>
//! FILM_VYSLEDOK cas_s=<x.x> prvy_obraz_ms=<n> paketov=<n> dekodovanych=<n> zobrazenych=<n> vynechanych=<n> opakovanych=<n> skratenych=<n> odchylka_ms=<priemer>/<najviac> chybnych=<n> zmien_zdroja=<n> teplota=<od>-<do> stav=ok|chyba
//! FILM_CHYBA <text>
//! ```

use crate::kms::{self, Kms, SnimkaKms};
use crate::sys;
use crate::v4l2::{self, PrudDekodera, UdalostDekodera};
use orchidea_media::kontajner;
use orchidea_media::limity::Limity;
use orchidea_media::prehravanie::{Prehravanie, PrijatieSnimky, VolbyPrehravania};
use orchidea_media::r5::{Obnova, SchopnostiHdmi, TokVidea};
use orchidea_media::zdroj::SuborovyZdroj;
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

/// Skúšobný film v systéme v pamäti (CI: H.264 High 1080p 23,976 snímok/s so zvukom, `sklenik.yml`).
pub const SKUSOBNY_FILM: &str = "/usr/share/orchidea/film/film_a6.mkv";

const POLLIN: i16 = 1;
const POLLPRI: i16 = 2;
const POLLOUT: i16 = 4;
const POLLERR: i16 = 8;

/// Výsledok prehrávania (do riadku `FILM_VYSLEDOK`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Vysledok {
    pub cas_s: f64,
    pub prvy_obraz_ms: Option<u64>,
    pub paketov: u64,
    pub dekodovanych: u64,
    pub zobrazenych: u64,
    pub vynechanych: u64,
    pub opakovanych: u64,
    pub skratenych: u64,
    pub odchylka_priemer_ms: f64,
    pub odchylka_najviac_ms: f64,
    pub chybnych: u64,
    pub zmien_zdroja: u32,
    pub teplota: (Option<f64>, Option<f64>),
}

impl Vysledok {
    pub fn riadok(&self, stav: &str) -> String {
        let t = |x: Option<f64>| x.map_or("?".into(), |t| format!("{t:.1}"));
        format!(
            "FILM_VYSLEDOK cas_s={:.1} prvy_obraz_ms={} paketov={} dekodovanych={} zobrazenych={} vynechanych={} \
             opakovanych={} skratenych={} odchylka_ms={:.1}/{:.1} chybnych={} zmien_zdroja={} teplota={}-{} stav={stav}",
            self.cas_s,
            self.prvy_obraz_ms.map_or("-".into(), |m| m.to_string()),
            self.paketov,
            self.dekodovanych,
            self.zobrazenych,
            self.vynechanych,
            self.opakovanych,
            self.skratenych,
            self.odchylka_priemer_ms,
            self.odchylka_najviac_ms,
            self.chybnych,
            self.zmien_zdroja,
            t(self.teplota.0),
            t(self.teplota.1),
        )
    }
}

/// Štvorznak V4L2 pre tok R5a (stavové dekodéry vedia H.264 a HEVC; ostatné zatiaľ nie – B3, P3).
pub fn fourcc(tok: TokVidea) -> Option<u32> {
    match tok {
        TokVidea::H264 => Some(v4l2::H264),
        TokVidea::Hevc => Some(v4l2::HEVC),
        _ => None,
    }
}

/// Snímky dekodéra ako buffre KMS (podľa indexu CAPTURE).
struct Snimky {
    kms: Vec<Option<SnimkaKms>>,
}

impl Snimky {
    fn zrus(&mut self, k: &Kms) {
        for s in self.kms.drain(..).flatten() {
            k.zrus_snimku(s);
        }
    }
}

/// `klic --prehraj <súbor> [--sekund N]` – prehrá film na obrazovke (proces mimo správcu systému). Návratový kód:
/// 0 ok, 1 chyba prehrávania, 2 zlé argumenty.
pub fn prikaz(argumenty: &[String]) -> i32 {
    let Some(subor) = argumenty.get(2) else {
        eprintln!("použitie: klic --prehraj <súbor> [--sekund N]");
        return 2;
    };
    let najviac = argumenty
        .iter()
        .position(|a| a == "--sekund")
        .and_then(|i| argumenty.get(i + 1))
        .and_then(|s| s.parse::<u64>().ok())
        .map(Duration::from_secs);
    // R169: KLÍČ zväčšil toleranciu časovačov – prehrávač potrebuje presné budenie (obnovenie displeja)
    sys::tolerancia_casovacov(50_000);
    match prehraj(Path::new(subor), najviac, &|riadok| println!("{riadok}")) {
        (v, Ok(())) => {
            println!("{}", v.riadok("ok"));
            0
        }
        (v, Err(e)) => {
            println!("FILM_CHYBA {e}");
            println!("{}", v.riadok("chyba"));
            1
        }
    }
}

/// Prehrá súbor na obrazovke (najviac `najviac` času). `hlas` dostane riadok `FILM` hneď po otvorení. Výsledok
/// (čo sa stihlo) aj pri chybe.
pub fn prehraj(
    subor: &Path,
    najviac: Option<Duration>,
    hlas: &dyn Fn(&str),
) -> (Vysledok, Result<(), String>) {
    let start = Instant::now();
    let mut v = Vysledok { teplota: (crate::hevc_meranie::teplota(), None), ..Vysledok::default() };
    let r = prehraj_vnutro(subor, najviac, hlas, start, &mut v);
    v.cas_s = start.elapsed().as_secs_f64();
    v.teplota.1 = crate::hevc_meranie::teplota();
    (v, r)
}

fn prehraj_vnutro(
    subor: &Path,
    najviac: Option<Duration>,
    hlas: &dyn Fn(&str),
    start: Instant,
    v: &mut Vysledok,
) -> Result<(), String> {
    let zdroj = SuborovyZdroj::otvor(subor).map_err(|e| format!("súbor: {e}"))?;
    let k = kontajner::otvor(zdroj, Limity::default()).map_err(|e| format!("kontajner: {e}"))?;
    // A6: obraz bez zvuku (A7 doplní schopnosti HDMI z EDID a zapisovač ALSA) – jadro prehrávania potom ide
    // s monotónnymi hodinami od prvej snímky
    let schopnosti = SchopnostiHdmi {
        formaty: Vec::new(),
        max_kanalov: 0,
        frekvencie: Vec::new(),
        max_bitov: 0,
        priechod_ac3: false,
        priechod_eac3: false,
        oneskorenie_tv_ns: None,
    };
    let mut p =
        Prehravanie::otvor(k, &schopnosti, &VolbyPrehravania::default()).map_err(|e| e.to_string())?;
    let info = p.info().clone();
    let video = info.video.clone().ok_or_else(|| {
        format!(
            "súbor nemá video pre hardvérový dekodér ({})",
            info.chyba_videa.as_deref().unwrap_or("bez stopy")
        )
    })?;
    let fourcc =
        fourcc(video.tok).ok_or_else(|| format!("tok {:?} zatiaľ nejde (len H.264 a HEVC)", video.tok))?;
    let par = video.parametre.ok_or("video bez rozmerov")?;
    let (vw, vh) = (par.sirka, par.vyska);
    let zobrazene = par.zobrazena_sirka.zip(par.zobrazena_vyska);
    let fps = par.snimkova_frekvencia.map(|z| z.ako_f64());
    let dekoder = v4l2::najdi()
        .filter(|d| d.vie(fourcc))
        .ok_or_else(|| format!("hardvérový dekodér {} nie je", v4l2::nazov(fourcc)))?;

    let mut obrazovka = Kms::otvor().map_err(|e| format!("obrazovka (KMS): {e}"))?;
    if !obrazovka.video_mozne() {
        return Err("karta nemá rovinu videa NV12".into());
    }
    let rezimy = obrazovka.rezimy();
    let ri = kms::rezim_pre_video(&rezimy, fps).ok_or("televízor neponúka vhodný režim")?;
    obrazovka.nastav_pre_video(ri).map_err(|e| format!("režim {}: {e}", rezimy[ri].popis()))?;
    let (rezim, perioda) = obrazovka.nastaveny_rezim().ok_or("režim sa nenastavil")?;
    let ciel = kms::umiestnenie((vw, vh), zobrazene, (rezim.sirka as u32, rezim.vyska as u32));
    hlas(&format!(
        "FILM verzia=1 subor={} kontajner={} tok={} video={vw}x{vh} fps={} dekoder={} rezim={}x{}@{:.3} \
         ciel={},{},{}x{} monotonne={}",
        subor.file_name().map(|m| m.to_string_lossy()).unwrap_or_default(),
        info.format.meno(),
        v4l2::nazov(fourcc),
        fps.map_or("?".into(), |f| format!("{f:.3}")),
        dekoder.ovladac,
        rezim.sirka,
        rezim.vyska,
        rezim.obnova,
        ciel.0,
        ciel.1,
        ciel.2,
        ciel.3,
        if obrazovka.monotonne_casy() { "ano" } else { "nie" },
    ));

    let mut d = PrudDekodera::otvor(&dekoder.cesta, fourcc, vw, vh).map_err(|e| format!("dekodér: {e}"))?;
    let mut snimky = Snimky { kms: Vec::new() };
    let r = slucka(&mut p, &mut d, &mut obrazovka, &mut snimky, (vw, vh), ciel, perioda, najviac, start, v);
    // upratanie: rovina videa preč, až potom snímky (obvod obrazu ich nesmie čítať po zrušení)
    let _ = obrazovka.vypni_video();
    snimky.zrus(&obrazovka);
    drop(d);
    let st = p.stav(sys::monotonny_ns());
    v.zobrazenych = st.synchronizacia.zobrazenych;
    v.vynechanych = st.synchronizacia.vynechanych;
    v.opakovanych = st.synchronizacia.opakovanych;
    v.skratenych = st.synchronizacia.skratenych;
    v.odchylka_priemer_ms = st.synchronizacia.priemerna_odchylka_ns() as f64 / 1e6;
    v.odchylka_najviac_ms = st.synchronizacia.najvacsia_odchylka_ns as f64 / 1e6;
    r
}

#[allow(clippy::too_many_arguments)]
fn slucka(
    p: &mut Prehravanie,
    d: &mut PrudDekodera,
    obrazovka: &mut Kms,
    snimky: &mut Snimky,
    zdroj: (u32, u32),
    ciel: (u32, u32, u32, u32),
    perioda: i64,
    najviac: Option<Duration>,
    start: Instant,
    v: &mut Vysledok,
) -> Result<(), String> {
    // id snímky (časová značka paketu) → index buffra CAPTURE, kým ju drží jadro prehrávania alebo obrazovka
    let mut drzane: HashMap<u64, u32> = HashMap::new();
    // prepínaná snímka (id) a snímka, ktorú nahradí – uvoľní sa až po dokončení prepnutia
    let mut prepinana: Option<(u64, Option<u64>)> = None;
    let mut koniec_toku = false;
    let mut koniec_dekodera = false;
    obrazovka.cakaj_na_obnovu().map_err(|e| format!("čakanie na obnovenie: {e}"))?;
    let mut posledna_udalost = Instant::now();
    loop {
        if najviac.is_some_and(|m| start.elapsed() >= m) {
            return Ok(());
        }
        // 1. pakety do dekodéra – kým má voľné buffre
        while !koniec_toku && let Some((i, pamat)) = d.volny_vstup() {
            match p.dalsi_paket_videa() {
                Ok(Some(pv)) => {
                    if pv.data.len() > pamat.len() {
                        v.chybnych += 1;
                        continue;
                    }
                    pamat[..pv.data.len()].copy_from_slice(&pv.data);
                    d.posli(i, pv.data.len(), pv.id)
                        .map_err(|e| format!("dekodér (paket {}): {e}", pv.id))?;
                    v.paketov += 1;
                }
                Ok(None) => {
                    koniec_toku = p.stav(sys::monotonny_ns()).koniec_videa;
                    break;
                }
                // chybný paket (poškodený súbor) – preskočí sa, jadro prehrávania ho započíta
                Err(_) => v.chybnych += 1,
            }
        }
        if koniec_toku {
            d.koniec_toku();
        }
        // 2. dekodér
        for u in d.spracuj().map_err(|e| format!("dekodér: {e}"))? {
            match u {
                UdalostDekodera::ZmenaZdroja => {
                    // staré snímky preč z obrazovky aj z dekodéra, potom nové podľa toho, čo dekodér rozobral
                    let _ = obrazovka.vypni_video();
                    snimky.zrus(obrazovka);
                    drzane.clear();
                    prepinana = None;
                    d.priprav_snimky().map_err(|e| format!("snímky dekodéra: {e}"))?;
                    let s = d.snimky().ok_or("dekodér bez snímok")?;
                    if s.fourcc != v4l2::NV12M && s.fourcc != NV12_V4L2 {
                        return Err(format!("dekodér dáva {} – obrazovka chce NV12", v4l2::nazov(s.fourcc)));
                    }
                    for i in 0..s.pocet() {
                        let roviny = s.roviny_kms(i).ok_or("snímka bez pamäte")?;
                        let fb = obrazovka
                            .snimka_nv12(roviny, s.sirka, s.vyska)
                            .map_err(|e| format!("snímka {i} pre obrazovku (dmabuf): {e}"))?;
                        snimky.kms.push(Some(fb));
                    }
                    v.zmien_zdroja += 1;
                }
                UdalostDekodera::Snimka { index, id } => {
                    v.dekodovanych += 1;
                    match p.snimka(id) {
                        PrijatieSnimky::Caka => {
                            drzane.insert(id, index);
                        }
                        PrijatieSnimky::Zahod => d.vrat(index).map_err(|e| format!("dekodér: {e}"))?,
                    }
                }
                UdalostDekodera::Chybna => v.chybnych += 1,
                UdalostDekodera::Koniec => koniec_dekodera = true,
            }
        }
        // 3. obnovenie displeja – ktorá snímka ďalej (jadro prehrávania, L6)
        let mut udalosti = Vec::new();
        if sys::cakaj_na_viac(&[(obrazovka.fd_udalosti(), POLLIN)], 0).is_ok_and(|r| r[0] & POLLIN != 0) {
            udalosti = obrazovka.udalosti().map_err(|e| format!("udalosti obrazovky: {e}"))?;
        }
        if let Some(u) = udalosti.last() {
            posledna_udalost = Instant::now();
            if udalosti.iter().any(|u| u.prepnutie)
                && let Some((_, nahradena)) = prepinana.take()
            {
                v.prvy_obraz_ms.get_or_insert(start.elapsed().as_millis() as u64);
                if let Some(i) = nahradena.and_then(|n| drzane.remove(&n)) {
                    d.vrat(i).map_err(|e| format!("dekodér: {e}"))?;
                }
            }
            let o = Obnova { monotonny_ns: u.cas_ns + perioda, perioda_ns: perioda };
            let vyber = p.obnova(o);
            for id in vyber.vynechane {
                if let Some(i) = drzane.remove(&id) {
                    d.vrat(i).map_err(|e| format!("dekodér: {e}"))?;
                }
            }
            let fb = vyber
                .zobraz
                .and_then(|z| drzane.get(&z))
                .and_then(|&i| snimky.kms.get(i as usize))
                .and_then(|s| s.as_ref())
                .map(|s| s.fb);
            match (vyber.zobraz, fb) {
                (Some(z), Some(fb)) => match obrazovka.zobraz_snimku(fb, zdroj, ciel) {
                    Ok(()) => prepinana = Some((z, vyber.nahradena)),
                    Err(e) => {
                        v.chybnych += 1;
                        if v.prvy_obraz_ms.is_none() {
                            return Err(format!("snímka na rovinu videa: {e}"));
                        }
                        obrazovka.cakaj_na_obnovu().map_err(|e| format!("čakanie na obnovenie: {e}"))?;
                    }
                },
                _ => obrazovka.cakaj_na_obnovu().map_err(|e| format!("čakanie na obnovenie: {e}"))?,
            }
        } else if posledna_udalost.elapsed() > Duration::from_secs(2) {
            // obrazovka 2 s nehlási obnovenie (vypnutý výstup, zaseknuté prepnutie) – znova požiadať
            posledna_udalost = Instant::now();
            prepinana = None;
            obrazovka.cakaj_na_obnovu().map_err(|e| format!("obrazovka neodpovedá: {e}"))?;
        }
        // 4. koniec: dekodér vydal poslednú snímku a obrazovka už ukazuje poslednú (drží len ju)
        if koniec_dekodera && prepinana.is_none() && drzane.len() <= 1 {
            return Ok(());
        }
        // 5. čakanie na dekodér alebo obrazovku (najviac 100 ms – kontrola času)
        let r = sys::cakaj_na_viac(
            &[(d.fd(), POLLIN | POLLOUT | POLLPRI), (obrazovka.fd_udalosti(), POLLIN)],
            100,
        )
        .map_err(|e| format!("čakanie: {e}"))?;
        // dekodér bez snímok hlási chybu hneď (žiadny buffer v rade) – nečakať naprázdno v slučke
        if r[0] & POLLERR != 0 && r[1] == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Skúška prehrávania v hlavnej slučke správcu systému (KLÍČ): raz po štarte, keď meranie a skúšky dobehli –
// KLÍČ uvoľní obrazovku, spustí `klic --prehraj` so skúšobným filmom a po skončení obrazovku vezme späť. Riadky
// `FILM…` idú do záznamu (zberač meraní) – výsledok z každej krabičky bez človeka.
// ---------------------------------------------------------------------------------------------------------------

/// Ako dlho hrá skúšobný film (s.) a kedy KLÍČ prehrávač zastaví natvrdo.
const SKUSKA_S: u64 = 30;
const NAJDLHSIE: Duration = Duration::from_secs(SKUSKA_S + 30);

/// Čo má hlavná slučka urobiť s obrazovkou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Krok {
    Nic,
    /// Zavrieť `Displej` – obrazovku (DRM) preberá prehrávač.
    UvolniObrazovku,
    /// Prehrávač skončil – otvoriť obrazovku znova.
    ObnovObrazovku,
}

#[derive(Default)]
enum Faza {
    #[default]
    Caka,
    Uvolnena,
    Bezi {
        pid: u32,
        riadky: std::sync::mpsc::Receiver<String>,
        od: Instant,
    },
    /// Prehrávač skončil – obrazovka sa vezme späť o chvíľu (jadro ju uvoľní až po zavretí všetkých jeho súborov;
    /// koniec výstupu môže prísť skôr).
    Konci {
        od: Instant,
    },
    Hotovo,
}

/// Skúška prehrávania (A6) riadená z hlavnej slučky.
#[derive(Default)]
pub struct Riadenie {
    faza: Faza,
}

impl Riadenie {
    pub fn nove() -> Riadenie {
        Riadenie::default()
    }

    /// Obrazovka patrí prehrávaču – hlavná slučka ju neotvára a nekreslí.
    pub fn bezi(&self) -> bool {
        matches!(self.faza, Faza::Uvolnena | Faza::Bezi { .. } | Faza::Konci { .. })
    }

    /// Jeden krok z hlavnej slučky. `smie` = proces 1, TV krabička, meranie a skúšky dobehli, nie tepelný pokus,
    /// nie server zberača, nebeží hybrid. Vráti, čo urobiť s obrazovkou, a hlásenia do záznamu.
    pub fn krok(&mut self, smie: bool) -> (Krok, Vec<String>) {
        let mut h = Vec::new();
        let faza = std::mem::take(&mut self.faza);
        let (faza, krok) = match faza {
            Faza::Caka if !smie => (Faza::Caka, Krok::Nic),
            Faza::Caka => match pripravena_skuska() {
                Ok(()) if crate::aktualizacia::hybrid_bezi(true) => {
                    // obrazovka patrí inému procesu – krabička sa dovtedy nepýta na aktualizácie ani nereštartuje
                    h.push(format!(
                        "film (A6): skúška prehrávania {SKUSKA_S} s – obrazovku preberá prehrávač"
                    ));
                    (Faza::Uvolnena, Krok::UvolniObrazovku)
                }
                Ok(()) => (Faza::Hotovo, Krok::Nic),
                Err(e) => {
                    h.push(format!("film (A6): skúška prehrávania sa nespustí – {e}"));
                    (Faza::Hotovo, Krok::Nic)
                }
            },
            Faza::Uvolnena => match spusti_prehravac() {
                Ok((pid, riadky)) => (Faza::Bezi { pid, riadky, od: Instant::now() }, Krok::Nic),
                Err(e) => {
                    crate::aktualizacia::hybrid_bezi(false);
                    h.push(format!("film (A6): prehrávač sa nespustil – {e}"));
                    (Faza::Hotovo, Krok::ObnovObrazovku)
                }
            },
            Faza::Bezi { pid, riadky, od } => {
                let mut koniec = false;
                loop {
                    match riadky.try_recv() {
                        Ok(r) => h.push(format!("film (A6): {r}")),
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            koniec = true;
                            break;
                        }
                    }
                }
                if !koniec && od.elapsed() > NAJDLHSIE {
                    let _ = sys::posli_signal(pid as i32, sys::SIGKILL);
                    h.push(format!(
                        "film (A6): prehrávač neskončil do {} s – zastavený",
                        NAJDLHSIE.as_secs()
                    ));
                    koniec = true;
                }
                if koniec {
                    (Faza::Konci { od: Instant::now() }, Krok::Nic)
                } else {
                    (Faza::Bezi { pid, riadky, od }, Krok::Nic)
                }
            }
            Faza::Konci { od } if od.elapsed() < Duration::from_millis(500) => {
                (Faza::Konci { od }, Krok::Nic)
            }
            Faza::Konci { .. } => {
                crate::aktualizacia::hybrid_bezi(false);
                (Faza::Hotovo, Krok::ObnovObrazovku)
            }
            Faza::Hotovo => (Faza::Hotovo, Krok::Nic),
        };
        self.faza = faza;
        (krok, h)
    }
}

/// Je čím prehrávať? Skúšobný film v systéme v pamäti a dekodér pre jeho tok.
fn pripravena_skuska() -> Result<(), String> {
    if !Path::new(SKUSOBNY_FILM).is_file() {
        return Err(format!("chýba {SKUSOBNY_FILM}"));
    }
    match v4l2::najdi() {
        Some(d) if d.vie(v4l2::H264) => Ok(()),
        Some(d) => Err(format!("dekodér {} nevie H.264", d.ovladac)),
        None => Err("krabička nemá hardvérový dekodér videa (V4L2)".into()),
    }
}

/// Spustí `klic --prehraj` ako samostatný proces; riadky jeho výstupu chodia cez kanál (koniec = odpojený kanál).
fn spusti_prehravac() -> std::io::Result<(u32, std::sync::mpsc::Receiver<String>)> {
    use std::io::BufRead;
    use std::process::{Command, Stdio};
    let mut dieta = Command::new("/proc/self/exe")
        .args(["--prehraj", SKUSOBNY_FILM, "--sekund", &SKUSKA_S.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let pid = dieta.id();
    let vystup = dieta.stdout.take().ok_or_else(|| std::io::Error::other("bez výstupu"))?;
    let (tx, rx) = std::sync::mpsc::channel();
    // proces po skončení pozbiera zber procesov správcu systému (R154) – tu sa naň nečaká
    std::thread::Builder::new().name("prehravac-vystup".into()).spawn(move || {
        for r in std::io::BufReader::new(vystup).lines().map_while(Result::ok) {
            if tx.send(r).is_err() {
                break;
            }
        }
    })?;
    Ok((pid, rx))
}

/// Štvorznak NV12 v jednej rovine (bcm2835-codec).
const NV12_V4L2: u32 = v4l2::fourcc(b"NV12");

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn riadok_vysledku_v_pevnom_tvare() {
        let v = Vysledok {
            cas_s: 20.04,
            prvy_obraz_ms: Some(180),
            paketov: 480,
            dekodovanych: 480,
            zobrazenych: 479,
            vynechanych: 1,
            odchylka_priemer_ms: 0.4,
            odchylka_najviac_ms: 2.1,
            teplota: (Some(41.2), Some(43.0)),
            ..Vysledok::default()
        };
        assert_eq!(
            v.riadok("ok"),
            "FILM_VYSLEDOK cas_s=20.0 prvy_obraz_ms=180 paketov=480 dekodovanych=480 zobrazenych=479 vynechanych=1 \
             opakovanych=0 skratenych=0 odchylka_ms=0.4/2.1 chybnych=0 zmien_zdroja=0 teplota=41.2-43.0 stav=ok"
        );
        assert!(Vysledok::default().riadok("chyba").contains("prvy_obraz_ms=- "));
    }

    /// Skutočný súbor (CI: `SKLENIK_FILM=…/film_a6.mkv`) cez jadro prehrávania LÝRA so simulovaným dekodérom
    /// (4 buffre toku, výstup v poradí zobrazenia s oneskorením 3 snímok, najviac 8 snímok naraz ako CAPTURE)
    /// a displejom 1080p 23,976 Hz – overí kontajner, pakety R5a a výber snímok bez hardvéru.
    #[test]
    #[ignore]
    fn film_bez_hardveru() {
        use std::cmp::Reverse;
        use std::collections::{BinaryHeap, HashSet};
        let Ok(cesta) = std::env::var("SKLENIK_FILM") else { return };
        let k = kontajner::otvor(SuborovyZdroj::otvor(&cesta).unwrap(), Limity::default()).unwrap();
        let bez_zvuku = SchopnostiHdmi {
            formaty: Vec::new(),
            max_kanalov: 0,
            frekvencie: Vec::new(),
            max_bitov: 0,
            priechod_ac3: false,
            priechod_eac3: false,
            oneskorenie_tv_ns: None,
        };
        let mut p = Prehravanie::otvor(k, &bez_zvuku, &VolbyPrehravania::default()).unwrap();
        let info = p.info().clone();
        let video = info.video.clone().expect("video");
        assert_eq!(fourcc(video.tok), Some(v4l2::H264));
        let par = video.parametre.expect("rozmery");
        let fps = par.snimkova_frekvencia.map(|z| z.ako_f64()).expect("snímková frekvencia");
        // režim 1080p 23,976 z CTA-861 (74,176 MHz, 2750 × 1125)
        let perioda = 41_708_234;
        let mut t = 1_000_000_000i64;
        let (mut paketov, mut obnov) = (0u64, 0u64);
        let mut v_dekoderi: BinaryHeap<Reverse<(i64, u64)>> = BinaryHeap::new();
        let mut drzane: HashSet<u64> = HashSet::new();
        let mut koniec_toku = false;
        while obnov < 2000 {
            while !koniec_toku && v_dekoderi.len() < 4 {
                match p.dalsi_paket_videa().unwrap() {
                    Some(pv) => {
                        paketov += 1;
                        v_dekoderi.push(Reverse((pv.pts_ns.unwrap_or(0), pv.id)));
                    }
                    None => koniec_toku = p.stav(t).koniec_videa,
                }
                if !koniec_toku && v_dekoderi.len() < 4 && p.stav(t).koniec_videa {
                    koniec_toku = true;
                }
            }
            // dekodér: snímky v poradí zobrazenia, keď ich má aspoň 3 (alebo na konci toku), najviac 8 vonku
            while drzane.len() < 8 && (v_dekoderi.len() >= 3 || (koniec_toku && !v_dekoderi.is_empty())) {
                let Reverse((_, id)) = v_dekoderi.pop().unwrap();
                if p.snimka(id) == PrijatieSnimky::Caka {
                    drzane.insert(id);
                }
            }
            let vyber = p.obnova(Obnova { monotonny_ns: t + perioda, perioda_ns: perioda });
            for id in &vyber.vynechane {
                drzane.remove(id);
            }
            if let Some(n) = vyber.nahradena {
                drzane.remove(&n);
            }
            t += perioda;
            obnov += 1;
            if koniec_toku && v_dekoderi.is_empty() && drzane.len() <= 1 {
                break;
            }
        }
        let st = p.stav(t).synchronizacia;
        println!(
            "FILM_SIMULACIA fps={fps:.3} paketov={paketov} obnoveni={obnov} zobrazenych={} vynechanych={} \
             opakovanych={} skratenych={} odchylka_ms={:.2}/{:.2}",
            st.zobrazenych,
            st.vynechanych,
            st.opakovanych,
            st.skratenych,
            st.priemerna_odchylka_ns() as f64 / 1e6,
            st.najvacsia_odchylka_ns as f64 / 1e6,
        );
        assert!(paketov > 700, "{paketov} paketov");
        assert_eq!(st.vynechanych, 0, "pri obnove podľa videa sa nevynecháva");
        assert!(st.zobrazenych + 2 >= paketov, "zobrazených {} z {paketov}", st.zobrazenych);
        assert!(st.najvacsia_odchylka_ns < perioda / 2, "odchýlka nástupu pod pol periódy");
    }

    #[test]
    fn toky_pre_stavovy_dekoder() {
        assert_eq!(fourcc(TokVidea::H264), Some(v4l2::H264));
        assert_eq!(fourcc(TokVidea::Hevc), Some(v4l2::HEVC));
        assert_eq!(fourcc(TokVidea::Av1), None);
    }
}

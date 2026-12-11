//! **H195 – strážny časovač slučky prehrávača** (A, 10. 12. 2026).
//!
//! Skúška 10. 12. na 02 X96 (verzia 21d1bb6), film S3 (Matroska, H.264, meson-vdec): pretáčanie dozadu 17:39:05 –
//! `FILM_POSUN … snimok_znova=12`, `FILM_BRANA dovod=posun … restart_dekodera=ano`, `FILM_POSUN_OBRAZ po_ms=596` –
//! a potom z krabičky do reštartu napájaním (17:48) neprišiel **ani jeden** riadok [F]: ani `S3_PRIEBEH` (každých
//! 10 s z kola slučky), ani `FILM_TEPLO` (každých 30 s), ani `FILM_CHLAD` správcu systému. Film stál, Stop ani
//! Späť nič neurobili. Slučka prehrávača teda po posune neprešla ďalším kolom – zaseknuté volanie jadra (V4L2,
//! KMS) alebo kolo, ktoré neskončí [H]; kde presne, denník nepovie.
//!
//! Strážca je samostatné vlákno procesu prehrávača: slučka na začiatku každého kola ohlási pokrok
//! ([`StrazcaSlucky::pokrok`]) a pred každou časťou kola etapu ([`StrazcaSlucky::etapa`] – dve zápisy do atomických
//! premenných, žiadny zámok, žiadne volanie jadra). Vlákno sa zobudí raz za sekundu (chladný systém – nič viac):
//!
//! - kolo stojí [`HLASENIE`] → riadok `FILM_ZASEKNUTIE etapa=<časť kola> bez_pokroku_ms=<n> stav=stoji` (meranie –
//!   kde slučka stojí); keď sa slučka pohne, ona sama dopíše `… stav=pokracuje` s celým časom státia,
//! - kolo stojí [`KONIEC`] → `FILM_ZASEKNUTIE … stav=ukoncene` a `FILM_CHYBA …` (hostiteľ vráti detail filmu alebo
//!   zoznam staníc) a proces sa ukončí signálom SIGKILL – zaseknuté vlákno už nič nezdrží (ani držaný zámok
//!   výstupu, ani nekonečné kolo). Proces v stave D (volanie jadra, ktoré sa nevráti) skončí až po návrate z jadra –
//!   na to má hostiteľ vlastnú poistku (opustí ho, `tv_obrazovka::prehraj_s3`).
//!
//! Riadky píše strážca vlastným deskriptorom na ten istý výstup (`/proc/self/fd/1`) – nie cez zámok
//! `std::io::stdout`, ktorý by zaseknuté vlákno mohlo držať.

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Po takom čase bez nového kola riadok `FILM_ZASEKNUTIE … stav=stoji` (bežné kolo trvá ≤ 100 ms čakania a prácu;
/// najdlhšie zmerané kolo 10. 12. 536 ms – `kolo_najviac_ms`; dohrávanie zvuku na konci filmu ≤ 3 s s pokrokom).
pub const HLASENIE: Duration = Duration::from_secs(3);
/// Po takom čase bez nového kola strážca prehrávač ukončí (film sa zastaví, hostiteľ vráti obrazovku).
pub const KONIEC: Duration = Duration::from_secs(8);
/// **H196 D6:** film zo súboru (LÝRA, USB disk) – čítanie kontajnera je v slučke a blokuje: disk, ktorý zaspal, sa
/// roztáča 3–10 s, pri chybnom sektore jadro opakuje čítanie desiatky sekúnd. V častiach kola, ktoré čítajú súbor
/// (`pakety`, `posun`, `zvuk`), koniec až po tomto čase; volania V4L2 a KMS ostávajú na [`KONIEC`].
pub const KONIEC_CITANIA: Duration = Duration::from_secs(30);
/// Ako často sa strážca pozrie na pokrok.
const KONTROLA: Duration = Duration::from_secs(1);

/// Časť kola slučky prehrávača (slovo do riadku `FILM_ZASEKNUTIE etapa=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Etapa {
    /// hostiteľ kola (S3: priebeh, OSD, titulky), meranie
    Kolo = 0,
    /// príkazy ovládača a pretáčanie
    Prikazy,
    /// posun v kontajneri (jadro prehrávania)
    Posun,
    /// kópia poslednej snímky na rovinu videa (blokujúce nastavenie KMS)
    Kopia,
    /// dekodér odznova: STREAMOFF toku a snímok, vrátenie buffrov, STREAMON (V4L2)
    DekoderOdznova,
    /// pakety do dekodéra (čítanie kontajnera, QBUF toku)
    Pakety,
    /// snímky z dekodéra (DQBUF, udalosti, zmena zdroja)
    Dekoder,
    /// obnovenie displeja a prepnutie snímky (KMS)
    Obrazovka,
    /// zvuk do zariadenia
    Zvuk,
    /// spánok dekodéra v pauze
    Spanok,
    /// čakanie na dekodér, obrazovku a zvuk (poll)
    Cakanie,
    /// koniec filmu – dohrávanie zvuku
    Koniec,
}

impl Etapa {
    const VSETKY: [Etapa; 12] = [
        Etapa::Kolo,
        Etapa::Prikazy,
        Etapa::Posun,
        Etapa::Kopia,
        Etapa::DekoderOdznova,
        Etapa::Pakety,
        Etapa::Dekoder,
        Etapa::Obrazovka,
        Etapa::Zvuk,
        Etapa::Spanok,
        Etapa::Cakanie,
        Etapa::Koniec,
    ];

    /// Slovo do denníka.
    pub fn slovo(self) -> &'static str {
        match self {
            Etapa::Kolo => "kolo",
            Etapa::Prikazy => "prikazy",
            Etapa::Posun => "posun",
            Etapa::Kopia => "kopia",
            Etapa::DekoderOdznova => "dekoder_odznova",
            Etapa::Pakety => "pakety",
            Etapa::Dekoder => "dekoder",
            Etapa::Obrazovka => "obrazovka",
            Etapa::Zvuk => "zvuk",
            Etapa::Spanok => "spanok",
            Etapa::Cakanie => "cakanie",
            Etapa::Koniec => "koniec",
        }
    }

    fn z_cisla(n: u8) -> Etapa {
        Etapa::VSETKY.get(usize::from(n)).copied().unwrap_or(Etapa::Kolo)
    }
}

/// Čo má strážca urobiť.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zasah {
    Nic,
    /// riadok `FILM_ZASEKNUTIE … stav=stoji` (raz za státie)
    Hlas,
    /// prehrávač ukončiť
    Ukonci,
}

impl Etapa {
    /// **H196 D6:** časť kola, ktorá pri filme zo súboru číta súbor (jadro prehrávania číta kontajner v slučke).
    fn cita_subor(self) -> bool {
        matches!(self, Etapa::Pakety | Etapa::Posun | Etapa::Zvuk)
    }
}

/// Lehota konca pre časť kola `etapa`; `subor` = film zo súboru (nie zo siete – tam číta vlákno siete).
pub fn lehota_konca(etapa: Etapa, subor: bool) -> Duration {
    if subor && etapa.cita_subor() { KONIEC_CITANIA } else { KONIEC }
}

/// Rozhodnutie strážcu: slučka je `bez_pokroku` bez nového kola, `hlasene` = riadok o státí už išiel, `koniec` =
/// lehota konca pre časť kola, v ktorej slučka stojí ([`lehota_konca`]).
pub fn posud(bez_pokroku: Duration, hlasene: bool, koniec: Duration) -> Zasah {
    if bez_pokroku >= koniec {
        Zasah::Ukonci
    } else if bez_pokroku >= HLASENIE && !hlasene {
        Zasah::Hlas
    } else {
        Zasah::Nic
    }
}

/// Riadok denníka o státí slučky (`stav` = `stoji`, `pokracuje`, `ukoncene`).
pub fn riadok(etapa: Etapa, bez_pokroku: Duration, stav: &str) -> String {
    format!("FILM_ZASEKNUTIE etapa={} bez_pokroku_ms={} stav={stav}", etapa.slovo(), bez_pokroku.as_millis())
}

/// Riadok chyby, po ktorej hostiteľ film zastaví (`FILM_CHYBA` – `tv_obrazovka::chyba_prehravaca`).
pub fn riadok_chyby(etapa: Etapa, bez_pokroku: Duration) -> String {
    format!(
        "FILM_CHYBA prehrávač stojí {} s (etapa {}) – ukončený strážcom slučky (H195)",
        bez_pokroku.as_secs(),
        etapa.slovo()
    )
}

#[derive(Debug)]
struct Spolocne {
    zaciatok: Instant,
    /// ms od `zaciatok` pri poslednom pokroku
    pokrok_ms: AtomicU64,
    etapa: AtomicU8,
    /// riadok `stav=stoji` už išiel (slučka po pokroku dopíše `stav=pokracuje`)
    hlasene: AtomicBool,
    koniec: AtomicBool,
    /// H196 D6: film zo súboru – dlhšia lehota pri čítaní
    subor: bool,
}

impl Spolocne {
    fn bez_pokroku(&self, teraz: Instant) -> Duration {
        let pokrok = self.zaciatok + Duration::from_millis(self.pokrok_ms.load(Ordering::Relaxed));
        teraz.saturating_duration_since(pokrok)
    }
}

/// Strážca slučky – vlákno žije, kým žije táto hodnota (koniec slučky = koniec strážcu).
#[derive(Debug)]
pub struct StrazcaSlucky {
    s: Arc<Spolocne>,
    vlakno: Option<std::thread::JoinHandle<()>>,
}

impl StrazcaSlucky {
    /// Spustí vlákno strážcu (keď sa vlákno nespustí, slučka ide bez strážcu ako doteraz). `subor` = film zo súboru
    /// (čítanie kontajnera v slučke – [`KONIEC_CITANIA`]), nie zo siete.
    pub fn spusti(subor: bool) -> StrazcaSlucky {
        let s = Arc::new(Spolocne {
            zaciatok: Instant::now(),
            pokrok_ms: AtomicU64::new(0),
            etapa: AtomicU8::new(Etapa::Kolo as u8),
            hlasene: AtomicBool::new(false),
            koniec: AtomicBool::new(false),
            subor,
        });
        let s2 = Arc::clone(&s);
        let vlakno =
            std::thread::Builder::new().name("strazca-slucky".into()).spawn(move || vlakno(&s2)).ok();
        StrazcaSlucky { s, vlakno }
    }

    /// Slučka je v časti kola `e`.
    pub fn etapa(&self, e: Etapa) {
        self.s.etapa.store(e as u8, Ordering::Relaxed);
    }

    /// Nové kolo slučky. Keď strážca medzitým ohlásil státie, vráti riadok `FILM_ZASEKNUTIE … stav=pokracuje`
    /// s celým časom státia (do denníka – ako dlho a kde slučka stála).
    pub fn pokrok(&self) -> Option<String> {
        let teraz = Instant::now();
        let stalo = self.s.bez_pokroku(teraz);
        let etapa = Etapa::z_cisla(self.s.etapa.load(Ordering::Relaxed));
        let ms = teraz.saturating_duration_since(self.s.zaciatok).as_millis() as u64;
        self.s.pokrok_ms.store(ms, Ordering::Relaxed);
        self.s.etapa.store(Etapa::Kolo as u8, Ordering::Relaxed);
        self.s.hlasene.swap(false, Ordering::Relaxed).then(|| riadok(etapa, stalo, "pokracuje"))
    }
}

impl Drop for StrazcaSlucky {
    fn drop(&mut self) {
        self.s.koniec.store(true, Ordering::Relaxed);
        if let Some(v) = self.vlakno.take() {
            v.thread().unpark();
            let _ = v.join();
        }
    }
}

/// `O_NONBLOCK` (Linux – ARM, ARM64, x86-64: 0o4000).
const O_NONBLOCK: i32 = 0o4000;

/// Riadok na výstup prehrávača vlastným deskriptorom (nie cez zámok `stdout`); chyba = nič (nie je kam písať).
/// **H196 d1:** nový opis súboru s `O_NONBLOCK` – plná rúra (hostiteľ nečíta) strážcu nezablokuje, riadok sa vynechá
/// a SIGKILL príde aj tak (deskriptor 1 slučky ostáva blokujúci).
fn napis(r: &str) {
    use std::os::unix::fs::OpenOptionsExt;
    if let Ok(mut f) =
        std::fs::OpenOptions::new().write(true).custom_flags(O_NONBLOCK).open("/proc/self/fd/1")
    {
        // jeden zápis do rúry (≤ PIPE_BUF) sa s riadkom slučky nepremieša
        let _ = f.write_all(format!("{r}\n").as_bytes());
    }
}

fn vlakno(s: &Spolocne) {
    loop {
        std::thread::park_timeout(KONTROLA);
        if s.koniec.load(Ordering::Relaxed) {
            return;
        }
        let bez = s.bez_pokroku(Instant::now());
        let etapa = Etapa::z_cisla(s.etapa.load(Ordering::Relaxed));
        match posud(bez, s.hlasene.load(Ordering::Relaxed), lehota_konca(etapa, s.subor)) {
            Zasah::Nic => {}
            Zasah::Hlas => {
                s.hlasene.store(true, Ordering::Relaxed);
                napis(&riadok(etapa, bez, "stoji"));
            }
            Zasah::Ukonci => {
                napis(&riadok(etapa, bez, "ukoncene"));
                napis(&riadok_chyby(etapa, bez));
                // celý proces (aj zaseknuté vlákno) – hostiteľ dostane koniec výstupu a vráti obrazovku
                let _ = crate::sys::posli_signal(std::process::id() as i32, crate::sys::SIGKILL);
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// H195: rozhodnutie strážcu – pod 3 s nič, od 3 s raz riadok, od 8 s koniec (aj keď riadok už išiel).
    #[test]
    fn posudenie_statia() {
        assert_eq!(posud(Duration::from_millis(536), false, KONIEC), Zasah::Nic);
        assert_eq!(posud(Duration::from_millis(2999), false, KONIEC), Zasah::Nic);
        assert_eq!(posud(HLASENIE, false, KONIEC), Zasah::Hlas);
        assert_eq!(posud(Duration::from_secs(5), true, KONIEC), Zasah::Nic);
        assert_eq!(posud(KONIEC, true, KONIEC), Zasah::Ukonci);
        assert_eq!(posud(KONIEC, false, KONIEC), Zasah::Ukonci);
    }

    /// H196 D6: film zo súboru – čítanie (pakety, posun, zvuk) 30 s, V4L2 a KMS 8 s; zo siete všetko 8 s.
    #[test]
    fn lehota_citania_suboru() {
        for e in [Etapa::Pakety, Etapa::Posun, Etapa::Zvuk] {
            assert_eq!(lehota_konca(e, true), KONIEC_CITANIA, "{e:?}");
            assert_eq!(lehota_konca(e, false), KONIEC, "{e:?} zo siete");
        }
        for e in [Etapa::Kopia, Etapa::DekoderOdznova, Etapa::Dekoder, Etapa::Obrazovka, Etapa::Spanok] {
            assert_eq!(lehota_konca(e, true), KONIEC, "{e:?}");
        }
        // USB disk sa roztáča 10 s – riadok o státí áno, koniec nie
        let l = lehota_konca(Etapa::Pakety, true);
        assert_eq!(posud(Duration::from_secs(10), true, l), Zasah::Nic);
        assert_eq!(posud(Duration::from_secs(30), true, l), Zasah::Ukonci);
    }

    /// H195: riadky v pevnom tvare – `FILM_ZASEKNUTIE` (len slová a čísla) a `FILM_CHYBA` pre hostiteľa.
    #[test]
    fn riadky_strazcu() {
        assert_eq!(
            riadok(Etapa::DekoderOdznova, Duration::from_millis(3004), "stoji"),
            "FILM_ZASEKNUTIE etapa=dekoder_odznova bez_pokroku_ms=3004 stav=stoji"
        );
        let c = riadok_chyby(Etapa::Obrazovka, Duration::from_millis(8100));
        assert!(c.starts_with("FILM_CHYBA prehrávač stojí 8 s (etapa obrazovka)"), "{c}");
        for e in Etapa::VSETKY {
            assert_eq!(Etapa::z_cisla(e as u8), e);
            assert!(e.slovo().bytes().all(|b| b.is_ascii_lowercase() || b == b'_'), "{e:?}");
        }
        assert_eq!(Etapa::z_cisla(200), Etapa::Kolo);
    }

    /// H195: pokrok po ohlásenom státí vráti riadok `stav=pokracuje` s časom státia a etapou; bez státia nič.
    #[test]
    fn pokrok_po_stati() {
        let st = StrazcaSlucky::spusti(false);
        assert_eq!(st.pokrok(), None);
        st.etapa(Etapa::Kopia);
        // státie ohlásené (ako by to urobilo vlákno po 3 s)
        st.s.hlasene.store(true, Ordering::Relaxed);
        let r = st.pokrok().expect("riadok po státí");
        assert!(r.starts_with("FILM_ZASEKNUTIE etapa=kopia bez_pokroku_ms="), "{r}");
        assert!(r.ends_with(" stav=pokracuje"), "{r}");
        assert_eq!(st.pokrok(), None);
        // koniec strážcu nečaká na celú sekundu kontroly
        let t = Instant::now();
        drop(st);
        assert!(t.elapsed() < Duration::from_millis(900));
    }
}

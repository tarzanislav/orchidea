//! H50 (A, 7. 12. 2026): **softvérový dekodér HEVC v prehrávači filmu** – dosky bez hardvérového HEVC (03 RPi 3 B+,
//! 05 RPi 400 – bezstavový rpi-hevc-dec náš klient V4L2 nevie, 06 RPi 5).
//!
//! Cesta obrazu (z pohľadu slučky prehrávača rovnaká ako pri hardvéri V4L2 – pakety → snímky s časovou značkou →
//! zobrazenie, hodiny zo zvuku, posun, pauza, koniec):
//!
//! ```text
//! jadro prehrávania LÝRA ─pakety R5a (Annex B)─▶ vlákno „sw-hevc“: jednotky NAL → orchidea_hevc_dekoder (B, súbežne
//!   po obrazoch/WPP, N vlákien) → obraz v poradí zobrazenia → zapis_nv12 priamo do snímky NV12 v pamäti obrazu
//!   (H28, hlúpy buffer CMA, write-combine – len zápis po riadkoch) ─snímka + značka paketu─▶ slučka prehrávača →
//!   jadro prehrávania (L6) vyberie snímku k obnoveniu displeja → rovina videa KMS (`zobraz_snimku`, dmabuf)
//! ```
//!
//! - **Snímky v pamäti obrazu** ([`SNIMOK`] kusov) putujú medzi vláknami ako vlastníctvo (kanály): voľné → vlákno
//!   dekodéra (zápis), hotové → slučka (čaká / na obrazovke). Snímka sa vráti na zápis až po **udalosti prepnutia**
//!   (nahradená snímka), pri vynechaní alebo po posune – do snímky na obrazovke ani v prepínaní sa nikdy nezapisuje.
//! - **Posun:** nová generácia – vlákno zahodí rozpracované obrazy (`Dekoder::reset`, ďalší obraz až od IRAP),
//!   snímky starej generácie sa vrátia bez zobrazenia.
//! - **Chladný systém** ([`Chlad`]): tepelný strážca KLÍČA (proces 1) ostáva; prehrávač navyše pri vysokej teplote
//!   **uberie prácu** – najprv obrazy bez odkazov (B `preskakuj_nereferencne`), pri strope len kľúčové obrazy –
//!   radšej vynechané snímky ako prehriata krabička. To isté (obrazy bez odkazov), keď dekodér nestíha (jadro
//!   prehrávania vynecháva snímky – dekódovať snímky, ktoré sa aj tak nezobrazia, je len teplo).
//! - Riadky: `FILM … dekoder=sw-hevc vlakien=N` (v `prehravac.rs`) a priebežne každých [`HLASENIE_S`] s
//!   `FILM_SW obr/s=<x.x> vynechanych=<n> teplota=<t> uroven=<plna|bez_nereferencnych|len_klucove>
//!   zobrazenych=<n> dekodovanych=<n> chyb=<n> preskocene=<n> preskocene_nereferencne=<n>
//!   preskocene_len_irap=<n> nestiha=<n>` (H50b: chyby a preskočené obrazy z `Dekoder::statistika_teraz`, B 5877e66).
//!   Nové chyby dekodéra (poškodený tok – film hrá ďalej) ako `FILM_UPOZORNENIE sw-hevc: …` (H51b).

use crate::kms::{self, Kms, SnimkaVPamati, UdalostObrazu};
use crate::ovladac::Prikaz;
use crate::prehravac::{StatZvuku, Vysledok};
use crate::sys;
use crate::zvuk::film::PrudZvuku;
use orchidea_hevc_dekoder::{Dekoder, Vystup};
use orchidea_media::kontajner::Posun;
use orchidea_media::prehravanie::{Prehravanie, PrijatieSnimky};
use orchidea_media::r5::Obnova;
use std::collections::{HashMap, VecDeque};
use std::io::{self, Read, Write};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const POLLIN: i16 = 1;
const POLLOUT: i16 = 4;

/// Snímky NV12 v pamäti obrazu (H28: aspoň 3 – na obrazovke, v prepínaní, v zápise; štvrtá čaká na svoje
/// obnovenie). 1080p ≈ 3,1 MB CMA každá.
pub const SNIMOK: usize = 4;
/// Najviac paketov odoslaných vláknu dekodéra a ešte nespracovaných (spätný tlak – zvyšok čaká v jadre
/// prehrávania).
const PAKETOV_V_RADE: usize = 6;
/// Ako často `FILM_SW` (s).
pub const HLASENIE_S: u64 = 10;

// ---------------------------------------------------------------------------------------------------------------
// Snímka NV12, do ktorej dekodér zapisuje (v prehrávači snímka v pamäti obrazu H28, v skúškach obyčajná pamäť)
// ---------------------------------------------------------------------------------------------------------------

/// Snímka NV12 na zápis dekodérom: roviny presne ako argumenty `zapis_nv12`, rozmer (párny) a framebuffer KMS.
pub trait SnimkaNv12: Send + 'static {
    /// (jas Y, krok Y, farba UV, krok UV).
    fn roviny(&mut self) -> (&mut [u8], usize, &mut [u8], usize);
    /// Rozmer snímky (najväčší obraz, ktorý sa do nej zmestí).
    fn rozmer(&self) -> (u32, u32);
    /// Číslo framebuffera pre `zobraz_snimku`.
    fn fb(&self) -> u32;
}

impl SnimkaNv12 for SnimkaVPamati {
    fn roviny(&mut self) -> (&mut [u8], usize, &mut [u8], usize) {
        SnimkaVPamati::roviny(self)
    }
    fn rozmer(&self) -> (u32, u32) {
        SnimkaVPamati::rozmer(self)
    }
    fn fb(&self) -> u32 {
        SnimkaVPamati::fb(self)
    }
}

/// Zmestí sa orezaný obraz `w` × `h` do snímky?
fn zmesti(s: &impl SnimkaNv12, (w, h): (u32, u32)) -> bool {
    let (sw, sh) = s.rozmer();
    sw >= w && sh >= h
}

/// Orezaný rozmer obrazu (okno SPS) – to, čo `zapis_nv12` zapíše.
fn rozmer_obrazu(o: &Vystup) -> (u32, u32) {
    let [l, p, h, d] = o.okno();
    (o.sirka().saturating_sub(l + p) as u32, o.vyska().saturating_sub(h + d) as u32)
}

// ---------------------------------------------------------------------------------------------------------------
// Vlákno dekodéra
// ---------------------------------------------------------------------------------------------------------------

/// Správa slučky prehrávača vláknu dekodéra.
enum Sprava<S> {
    /// Paket R5a (Annex B). `prerusenie` = pred ním vydať obrazy predošlého toku (nespojitosť živého prúdu).
    Paket {
        data: Vec<u8>,
        id: u64,
        prerusenie: bool,
    },
    KoniecToku,
    /// Posun: nová generácia, zahodiť rozpracované.
    Reset(u64),
    /// Voľná snímka na zápis.
    Snimka(S),
    /// Nedekódovať obrazy bez odkazov (chlad, nestíha).
    Nereferencne(bool),
    /// H50b: najvyšší stupeň chladu – len obrazy IRAP (B `len_irap`).
    LenIrap(bool),
    /// H50b: priebežná štatistika dekodéra (`statistika_teraz`).
    Statistika,
}

/// Odpoveď vlákna dekodéra (s generáciou – po posune sa staré zahodia).
enum Odpoved<S> {
    Snimka {
        snimka: S,
        id: Option<u64>,
        rozmer: (u32, u32),
    },
    /// Jeden paket spracovaný (uvoľnilo sa miesto v rade).
    Spracovany,
    /// Obraz je väčší ako snímky – treba nové snímky tohto rozmeru.
    Rozmer((u32, u32)),
    /// Koniec toku: všetky obrazy sú vydané.
    Koniec,
    Chyba(String),
    Statistika(StatDekodera),
}

/// H50b: priebežná štatistika softvérového dekodéra (z `Dekoder::statistika_teraz`, B 5877e66).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatDekodera {
    /// chyby dekódovania (poškodený tok) a posledná z nich
    pub chyb: usize,
    pub posledna_chyba: Option<String>,
    /// RASL po náhodnom prístupe a obrazy pred prvým IRAP
    pub preskocene: usize,
    pub preskocene_nereferencne: usize,
    pub preskocene_len_irap: usize,
}

impl StatDekodera {
    fn z(s: &orchidea_hevc_dekoder::Statistika) -> StatDekodera {
        StatDekodera {
            chyb: s.chyby.len(),
            posledna_chyba: s.chyby.last().cloned(),
            preskocene: s.preskocene,
            preskocene_nereferencne: s.preskocene_nereferencne,
            preskocene_len_irap: s.preskocene_len_irap,
        }
    }
}

/// Udalosť softvérového dekodéra pre slučku prehrávača (už len aktuálnej generácie).
pub enum UdalostSw<S> {
    Snimka { snimka: S, id: Option<u64>, rozmer: (u32, u32) },
    Rozmer((u32, u32)),
    Koniec,
    Chyba(String),
    Statistika(StatDekodera),
}

/// Softvérový dekodér HEVC vo vlastnom vlákne – rozhranie pre slučku prehrávača (ako `PrudDekodera` pri V4L2):
/// [`SwHevc::posli`] paket, [`SwHevc::udalosti`] hotové snímky, [`SwHevc::vrat`] snímku po zobrazení,
/// [`SwHevc::reset`] pri posune, [`SwHevc::fd`] na čakanie (poll).
pub struct SwHevc<S: SnimkaNv12> {
    tx: Option<mpsc::Sender<(u64, Sprava<S>)>>,
    rx: mpsc::Receiver<(u64, Odpoved<S>)>,
    budic: UnixStream,
    vlakno: Option<std::thread::JoinHandle<Vec<String>>>,
    generacia: u64,
    v_rade: usize,
    koniec_poslany: bool,
    pub vlakien: usize,
    /// Chyby dekodéra z vlákna (po skončení).
    pub chyby: Vec<String>,
}

impl<S: SnimkaNv12> std::fmt::Debug for SwHevc<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SwHevc")
            .field("generacia", &self.generacia)
            .field("v_rade", &self.v_rade)
            .field("vlakien", &self.vlakien)
            .finish()
    }
}

impl<S: SnimkaNv12> SwHevc<S> {
    /// Spustí vlákno dekodéra s `vlakien` vláknami dekódovania a snímkami `snimky` na zápis.
    pub fn spusti(vlakien: usize, snimky: Vec<S>) -> io::Result<SwHevc<S>> {
        let (tx, rx_vlakna) = mpsc::channel::<(u64, Sprava<S>)>();
        let (tx_vlakna, rx) = mpsc::channel::<(u64, Odpoved<S>)>();
        let (budic, budic_vlakna) = UnixStream::pair()?;
        budic.set_nonblocking(true)?;
        budic_vlakna.set_nonblocking(true)?;
        for s in snimky {
            let _ = tx.send((0, Sprava::Snimka(s)));
        }
        let vlakno = std::thread::Builder::new()
            .name("sw-hevc".into())
            .spawn(move || vlakno_dekodera(vlakien, rx_vlakna, tx_vlakna, budic_vlakna))?;
        Ok(SwHevc {
            tx: Some(tx),
            rx,
            budic,
            vlakno: Some(vlakno),
            generacia: 0,
            v_rade: 0,
            koniec_poslany: false,
            vlakien,
            chyby: Vec::new(),
        })
    }

    fn posli_spravu(&self, s: Sprava<S>) -> Result<(), String> {
        match self.tx.as_ref() {
            Some(tx) => tx.send((self.generacia, s)).map_err(|_| "vlákno dekodéra HEVC skončilo".to_string()),
            None => Err("dekodér HEVC je zastavený".into()),
        }
    }

    /// Je miesto na ďalší paket?
    pub fn miesto(&self) -> bool {
        self.v_rade < PAKETOV_V_RADE && !self.koniec_poslany
    }

    pub fn posli(&mut self, data: Vec<u8>, id: u64, prerusenie: bool) -> Result<(), String> {
        self.posli_spravu(Sprava::Paket { data, id, prerusenie })?;
        self.v_rade += 1;
        Ok(())
    }

    /// Koniec toku (raz; po posune znova).
    pub fn koniec_toku(&mut self) -> Result<(), String> {
        if !self.koniec_poslany {
            self.posli_spravu(Sprava::KoniecToku)?;
            self.koniec_poslany = true;
        }
        Ok(())
    }

    /// Posun: rozpracované obrazy preč, snímky starej generácie sa vrátia samy.
    pub fn reset(&mut self) -> Result<(), String> {
        self.generacia += 1;
        self.v_rade = 0;
        self.koniec_poslany = false;
        self.posli_spravu(Sprava::Reset(self.generacia))
    }

    /// Snímka je znova voľná (vynechaná, nahradená po prepnutí, zahodená).
    pub fn vrat(&self, s: S) -> Result<(), String> {
        self.posli_spravu(Sprava::Snimka(s))
    }

    pub fn nereferencne(&self, ano: bool) -> Result<(), String> {
        self.posli_spravu(Sprava::Nereferencne(ano))
    }

    /// H50b: len obrazy IRAP (najvyšší stupeň chladu); po vypnutí dekodér čaká na ďalší IRAP.
    pub fn len_irap(&self, ano: bool) -> Result<(), String> {
        self.posli_spravu(Sprava::LenIrap(ano))
    }

    /// H50b: žiadosť o priebežnú štatistiku – príde ako [`UdalostSw::Statistika`].
    pub fn ziadaj_statistiku(&self) -> Result<(), String> {
        self.posli_spravu(Sprava::Statistika)
    }

    /// Deskriptor na čakanie (poll POLLIN – vlákno má odpoveď).
    pub fn fd(&self) -> i32 {
        self.budic.as_raw_fd()
    }

    /// Odpovede vlákna (bez čakania). Snímky starej generácie sa vrátia vláknu. Chyba, keď vlákno skončilo.
    pub fn udalosti(&mut self) -> Result<Vec<UdalostSw<S>>, String> {
        let mut b = [0u8; 64];
        while matches!((&self.budic).read(&mut b), Ok(n) if n > 0) {}
        let mut u = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok((g, o)) if g != self.generacia => {
                    if let Odpoved::Snimka { snimka, .. } = o {
                        self.vrat(snimka)?;
                    }
                }
                Ok((_, Odpoved::Spracovany)) => self.v_rade = self.v_rade.saturating_sub(1),
                Ok((_, Odpoved::Snimka { snimka, id, rozmer })) => {
                    u.push(UdalostSw::Snimka { snimka, id, rozmer })
                }
                Ok((_, Odpoved::Rozmer(r))) => u.push(UdalostSw::Rozmer(r)),
                Ok((_, Odpoved::Koniec)) => u.push(UdalostSw::Koniec),
                Ok((_, Odpoved::Chyba(e))) => u.push(UdalostSw::Chyba(e)),
                Ok((_, Odpoved::Statistika(s))) => u.push(UdalostSw::Statistika(s)),
                Err(mpsc::TryRecvError::Empty) => return Ok(u),
                Err(mpsc::TryRecvError::Disconnected) => {
                    if !u.is_empty() {
                        return Ok(u);
                    }
                    self.zastav();
                    return Err(format!("vlákno dekodéra HEVC skončilo {}", self.chyby.join("; ")));
                }
            }
        }
    }

    /// Zastaví vlákno (snímky vo vlákne sa zahodia – nie sú na obrazovke) a pozbiera chyby dekodéra.
    pub fn zastav(&mut self) {
        drop(self.tx.take());
        if let Some(v) = self.vlakno.take() {
            match v.join() {
                Ok(ch) => self.chyby.extend(ch),
                Err(_) => self.chyby.push("panika vo vlákne dekodéra".into()),
            }
        }
    }
}

impl<S: SnimkaNv12> Drop for SwHevc<S> {
    fn drop(&mut self) {
        self.zastav();
    }
}

/// Vlákno dekodéra: pakety → obrazy (v poradí zobrazenia) → zápis do voľných snímok. Nový paket sa dekóduje, až
/// keď sú všetky doterajšie obrazy zapísané (spätný tlak – dekodér nebeží dopredu naprázdno). Vráti chyby
/// dekodéra (najviac 16).
fn vlakno_dekodera<S: SnimkaNv12>(
    vlakien: usize,
    rx: mpsc::Receiver<(u64, Sprava<S>)>,
    tx: mpsc::Sender<(u64, Odpoved<S>)>,
    budic: UnixStream,
) -> Vec<String> {
    let mut dek = Dekoder::na_prehravanie().s_vlaknami(vlakien);
    let mut generacia = 0u64;
    let mut volne: Vec<S> = Vec::new();
    let mut vystupy: VecDeque<Vystup> = VecDeque::new();
    let mut pakety: VecDeque<(Vec<u8>, u64, bool)> = VecDeque::new();
    let mut koniec_toku = false;
    // posledné obrazy po konci toku sa zapisujú – `Koniec` až po nich
    let mut ohlasit_koniec = false;
    let mut ziadost_rozmeru: Option<(u32, u32)> = None;
    // rozmer naposledy prijatej snímky (všetky nové snímky majú rozmer z kontajnera alebo z poslednej žiadosti)
    let mut velkost_snimok: Option<(u32, u32)> = None;
    let posli = |g: u64, o: Odpoved<S>| {
        let ok = tx.send((g, o)).is_ok();
        let _ = (&budic).write(&[1]);
        ok
    };
    loop {
        // 1. hotové obrazy do voľných snímok (zapis_nv12 počká na nehotové riadky)
        while let Some(o) = vystupy.front() {
            let r = rozmer_obrazu(o);
            let Some(i) = volne.iter().position(|s| zmesti(s, r)) else {
                // snímky sú menšie ako obraz (iný rozmer ako v kontajneri) – malé preč, požiadať o nové; inak sú
                // všetky snímky na obrazovke alebo čakajú – počkať, kým sa niektorá vráti
                let male = velkost_snimok.is_some_and(|(w, h)| w < r.0 || h < r.1);
                if male && ziadost_rozmeru != Some(r) {
                    volne.retain(|s| zmesti(s, r));
                    ziadost_rozmeru = Some(r);
                    if !posli(generacia, Odpoved::Rozmer(r)) {
                        return dek.statistika.chyby;
                    }
                }
                break;
            };
            let mut s = volne.swap_remove(i);
            let (y, ky, uv, kuv) = s.roviny();
            let id = o.id_paketu();
            let zapis = o.zapis_nv12(y, ky, uv, kuv);
            vystupy.pop_front();
            let odpoved = match zapis {
                Ok(()) => Odpoved::Snimka { snimka: s, id, rozmer: r },
                Err(e) => {
                    volne.push(s);
                    Odpoved::Chyba(format!("zápis NV12: {e}"))
                }
            };
            if !posli(generacia, odpoved) {
                return dek.statistika.chyby;
            }
        }
        if vystupy.is_empty() {
            if std::mem::take(&mut ohlasit_koniec) && !posli(generacia, Odpoved::Koniec) {
                return dek.statistika.chyby;
            }
            // 2. ďalší paket (len keď je všetko zapísané)
            if let Some((data, id, prerusenie)) = pakety.pop_front() {
                if prerusenie {
                    vystupy.extend(dek.koniec());
                }
                for nal in orchidea_hevc::jednotky_annex_b(&data) {
                    vystupy.extend(dek.nal_s_id(nal, id));
                }
                if !posli(generacia, Odpoved::Spracovany) {
                    return dek.statistika.chyby;
                }
                continue;
            }
            // 3. koniec toku: posledné obrazy, po ich zapísaní Koniec
            if std::mem::take(&mut koniec_toku) {
                vystupy.extend(dek.koniec());
                ohlasit_koniec = true;
                continue;
            }
        }
        // 4. čakanie na správu (paket, voľnú snímku, posun)
        let Ok((g, sprava)) = rx.recv() else {
            let mut ch = dek.statistika.chyby;
            ch.truncate(16);
            return ch;
        };
        match sprava {
            Sprava::Snimka(s) => {
                if ziadost_rozmeru.is_none_or(|r| zmesti(&s, r)) {
                    velkost_snimok = Some(s.rozmer());
                    volne.push(s);
                }
            }
            Sprava::Reset(n) => {
                generacia = n;
                dek.reset();
                vystupy.clear();
                pakety.clear();
                koniec_toku = false;
                ohlasit_koniec = false;
            }
            // pakety a koniec staršej generácie (poslané pred posunom) sa zahodia
            _ if g != generacia => {}
            Sprava::Paket { data, id, prerusenie } => pakety.push_back((data, id, prerusenie)),
            Sprava::KoniecToku => koniec_toku = true,
            Sprava::Nereferencne(a) => dek.preskakuj_nereferencne(a),
            Sprava::LenIrap(a) => dek.len_irap(a),
            Sprava::Statistika => {
                if !posli(generacia, Odpoved::Statistika(StatDekodera::z(&dek.statistika_teraz()))) {
                    return dek.statistika.chyby;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Chladný systém
// ---------------------------------------------------------------------------------------------------------------

/// Koľko práce dekodér robí.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Uroven {
    /// Všetky obrazy.
    Plna,
    /// Obrazy bez odkazov sa nedekódujú (B `preskakuj_nereferencne`) – pri filme s obrazmi B zhruba tretina až
    /// polovica práce menej, obraz ostáva správny (žiadny iný obraz z nich nečíta).
    BezNereferencnych,
    /// Len obrazy IRAP (B `len_irap`, H50b) – obraz stojí do ďalšieho kľúčového, zvuk ide ďalej.
    LenKlucove,
}

impl Uroven {
    pub fn meno(self) -> &'static str {
        match self {
            Uroven::Plna => "plna",
            Uroven::BezNereferencnych => "bez_nereferencnych",
            Uroven::LenKlucove => "len_klucove",
        }
    }
}

/// Tepelná úroveň prehrávača (čistá logika). Prahy z profilu tepelného strážcu KLÍČA (`strazca::Profil`):
/// strážca drží dosku pri cieli (RPi 3: 60 °C) taktom a jadrami; keď je napriek tomu **cieľ + 3 °C**, prehrávač
/// prestane dekódovať obrazy bez odkazov, pri **strope − 2 °C** (RPi 3: 68 °C) len kľúčové obrazy. Späť o stupeň
/// až pod prah − 3 °C a po [`Chlad::DRZAT_S`] na stupni (bez kmitania). Hore hneď (bezpečnosť). **Hypotéza** –
/// prahy overí skúška na 03 (`FILM_SW … teplota= uroven=`).
#[derive(Debug, Clone)]
pub struct Chlad {
    ciel: f64,
    strop: f64,
    uroven: Uroven,
    od_s: f64,
}

impl Chlad {
    pub const DRZAT_S: f64 = 10.0;

    pub fn novy(profil: crate::strazca::Profil) -> Chlad {
        Chlad { ciel: profil.ciel, strop: profil.strop, uroven: Uroven::Plna, od_s: 0.0 }
    }

    fn prah(&self, u: Uroven) -> f64 {
        match u {
            Uroven::Plna => f64::NEG_INFINITY,
            Uroven::BezNereferencnych => self.ciel + 3.0,
            Uroven::LenKlucove => self.strop - 2.0,
        }
    }

    /// Nové meranie (`teplota` °C, čas `t_s`); vráti úroveň.
    pub fn krok(&mut self, teplota: Option<f64>, t_s: f64) -> Uroven {
        let Some(t) = teplota else { return self.uroven };
        let ciel = if t >= self.prah(Uroven::LenKlucove) {
            Uroven::LenKlucove
        } else if t >= self.prah(Uroven::BezNereferencnych) {
            Uroven::BezNereferencnych
        } else {
            Uroven::Plna
        };
        if ciel > self.uroven {
            self.uroven = ciel;
            self.od_s = t_s;
        } else if self.uroven > Uroven::Plna
            && t < self.prah(self.uroven) - 3.0
            && t_s - self.od_s >= Self::DRZAT_S
        {
            self.uroven =
                if self.uroven == Uroven::LenKlucove { Uroven::BezNereferencnych } else { Uroven::Plna };
            self.od_s = t_s;
        }
        self.uroven
    }
}

/// Profil tepelného strážcu pre túto dosku (model z device tree).
pub fn profil_dosky() -> crate::strazca::Profil {
    let model = std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
    crate::strazca::Profil::pre_model(model.trim_end_matches('\0'))
}

/// Počet vlákien dekódovania podľa B (`predvolene_vlakna`: 1,5 × jadrá, najviac 8 – RPi 3 B+: 6, zmerané 27. 11.).
pub fn vlakien() -> usize {
    orchidea_hevc_dekoder::b8::dekoder::predvolene_vlakna()
}

// ---------------------------------------------------------------------------------------------------------------
// Obrazovka pre slučku (KMS, v skúškach falošná)
// ---------------------------------------------------------------------------------------------------------------

/// Čo slučka so softvérovým dekodérom potrebuje od obrazovky (KMS – `Kms`; v skúškach falošná obrazovka).
pub trait ObrazovkaSw {
    type Snimka: SnimkaNv12;
    fn nova_snimka(&self, sirka: u32, vyska: u32) -> io::Result<Self::Snimka>;
    fn zobraz(&mut self, fb: u32, zdroj: (u32, u32), ciel: (u32, u32, u32, u32)) -> io::Result<()>;
    fn udalosti(&mut self) -> io::Result<Vec<UdalostObrazu>>;
    fn fd_udalosti(&self) -> i32;
    fn cakaj_na_obnovu(&self) -> io::Result<()>;
    fn vypni_video(&mut self) -> io::Result<()>;
    /// Skutočná obrazovka pre `kolo` hostiteľa (S3 OSD, IPTV).
    fn kms(&mut self) -> Option<&mut Kms>;
}

impl ObrazovkaSw for Kms {
    type Snimka = SnimkaVPamati;
    fn nova_snimka(&self, sirka: u32, vyska: u32) -> io::Result<SnimkaVPamati> {
        self.snimka_nv12_v_pamati(sirka, vyska)
    }
    fn zobraz(&mut self, fb: u32, zdroj: (u32, u32), ciel: (u32, u32, u32, u32)) -> io::Result<()> {
        self.zobraz_snimku(fb, zdroj, ciel)
    }
    fn udalosti(&mut self) -> io::Result<Vec<UdalostObrazu>> {
        Kms::udalosti(self)
    }
    fn fd_udalosti(&self) -> i32 {
        Kms::fd_udalosti(self)
    }
    fn cakaj_na_obnovu(&self) -> io::Result<()> {
        Kms::cakaj_na_obnovu(self)
    }
    fn vypni_video(&mut self) -> io::Result<()> {
        Kms::vypni_video(self)
    }
    fn kms(&mut self) -> Option<&mut Kms> {
        Some(self)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Slučka prehrávača so softvérovým dekodérom
// ---------------------------------------------------------------------------------------------------------------

/// Priebežná štatistika pre `FILM_SW` (a skúšky).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StatSw {
    /// H50b: posledná priebežná štatistika dekodéra (B `statistika_teraz`).
    pub dekoder: StatDekodera,
    /// Koľkokrát dekodér nestíhal (zapnuté vynechávanie obrazov bez odkazov).
    pub nestiha: u32,
    pub najvyssia_uroven: Option<Uroven>,
    pub hlaseni: u32,
    /// Snímky, ktoré po skončení ostali v slučke (na kontrolu, že sa každá vrátila).
    pub vratenych_na_konci: usize,
}

/// Snímka držaná slučkou (čaká na obnovenie alebo je na obrazovke): pamäť a rozmer obrazu v nej.
struct Drzana<S> {
    snimka: S,
    zdroj: (u32, u32),
}

/// Parametre obrazu pre slučku.
#[derive(Debug, Clone, Copy)]
pub struct ParametreObrazu {
    /// Rozmer videa z kontajnera (snímky sa vytvoria v ňom).
    pub video: (u32, u32),
    pub zobrazene: Option<(u32, u32)>,
    /// Rozmer režimu obrazovky.
    pub rezim: (u32, u32),
    pub perioda_ns: i64,
    /// Ako často `FILM_SW` (prehrávač [`HLASENIE_S`], skúšky kratšie).
    pub hlasenie: Duration,
}

/// Prehrá video softvérovým dekodérom: snímky v pamäti obrazu, vlákno dekodéra, slučka; na konci rovina videa
/// preč a potom snímky (obvod obrazu ich nesmie čítať po zrušení).
#[allow(clippy::too_many_arguments)]
pub fn prehraj<O: ObrazovkaSw>(
    p: &mut Prehravanie,
    obrazovka: &mut O,
    zvuk: &mut Option<PrudZvuku>,
    stat: &mut StatZvuku,
    prikazy: &mut dyn FnMut() -> Option<Prikaz>,
    kolo: &mut dyn FnMut(&mut Prehravanie, u64, Option<&mut Kms>),
    par: ParametreObrazu,
    vlakien: usize,
    najviac: Option<Duration>,
    start: Instant,
    v: &mut Vysledok,
    hlas: &dyn Fn(&str),
) -> (Result<(), String>, StatSw) {
    let mut sw = StatSw::default();
    let snimky: io::Result<Vec<O::Snimka>> =
        (0..SNIMOK).map(|_| obrazovka.nova_snimka(par.video.0, par.video.1)).collect();
    let snimky = match snimky {
        Ok(s) => s,
        Err(e) => return (Err(format!("snímky NV12 v pamäti obrazu (H28): {e}")), sw),
    };
    let mut d = match SwHevc::spusti(vlakien, snimky) {
        Ok(d) => d,
        Err(e) => return (Err(format!("vlákno dekodéra HEVC: {e}")), sw),
    };
    let mut drzane: HashMap<u64, Drzana<O::Snimka>> = HashMap::new();
    let r = slucka(
        p,
        &mut d,
        obrazovka,
        &mut drzane,
        zvuk,
        stat,
        prikazy,
        kolo,
        par,
        najviac,
        start,
        v,
        &mut sw,
        hlas,
    );
    // upratanie: rovina videa preč, až potom snímky; vlákno dekodéra skončí (jeho snímky nie sú na obrazovke)
    let _ = obrazovka.vypni_video();
    sw.vratenych_na_konci = drzane.len();
    drop(drzane);
    d.zastav();
    // H51b: chyby dekodéra film nezastavili – len upozornenie (tie, ktoré ešte neboli v priebežnom hlásení)
    if d.chyby.len() > sw.dekoder.chyb {
        hlas(&format!(
            "FILM_UPOZORNENIE sw-hevc: chyby dekodéra spolu {}, posledná: {}",
            d.chyby.len(),
            d.chyby[d.chyby.len() - 1]
        ));
    }
    (r, sw)
}

#[allow(clippy::too_many_arguments)]
fn slucka<O: ObrazovkaSw>(
    p: &mut Prehravanie,
    d: &mut SwHevc<O::Snimka>,
    obrazovka: &mut O,
    drzane: &mut HashMap<u64, Drzana<O::Snimka>>,
    zvuk: &mut Option<PrudZvuku>,
    stat: &mut StatZvuku,
    prikazy: &mut dyn FnMut() -> Option<Prikaz>,
    kolo: &mut dyn FnMut(&mut Prehravanie, u64, Option<&mut Kms>),
    par: ParametreObrazu,
    najviac: Option<Duration>,
    start: Instant,
    v: &mut Vysledok,
    sw: &mut StatSw,
    hlas: &dyn Fn(&str),
) -> Result<(), String> {
    let mut velkost = par.video;
    let mut ciel = kms::umiestnenie(par.video, par.zobrazene, par.rezim);
    let perioda = par.perioda_ns;
    let mut prepinana: Option<(u64, Option<u64>)> = None;
    let mut koniec_toku = false;
    let mut koniec_dekodera = false;
    let mut cakajuci: Option<(Vec<u8>, usize)> = None;
    let mut posledne_meranie = Instant::now();
    let mut pauza_bez_zvuku: Option<i64> = None;
    // chladný systém
    let mut chlad = Chlad::novy(profil_dosky());
    let mut uroven = Uroven::Plna;
    let mut nereferencne = false;
    let mut len_irap = false;
    // H50b: hlásenie FILM_SW čaká na štatistiku z vlákna dekodéra (obr./s, teplota, úroveň v čase hlásenia)
    let mut cakajuce_hlasenie: Option<(f64, Option<f64>, Uroven)> = None;
    let mut nestiha_do: Option<Instant> = None;
    let mut posledna_teplota: Option<f64> = None;
    let mut meranie_teploty: Option<Instant> = None;
    // okno nestíhania (od kedy, vynechaných jadrom prehrávania na začiatku) a dekódovaných pri poslednom hlásení
    let mut okno = (Instant::now(), 0u64);
    let mut dekodovanych_pri_hlaseni = v.dekodovanych;
    let mut hlasenie = Instant::now();
    // snímka zo slučky späť vláknu – menšia ako aktuálne snímky (po zmene rozmeru) sa zahodí
    let vrat = |d: &SwHevc<O::Snimka>, s: O::Snimka, velkost: (u32, u32)| -> Result<(), String> {
        if zmesti(&s, velkost) { d.vrat(s) } else { Ok(()) }
    };
    obrazovka.cakaj_na_obnovu().map_err(|e| format!("čakanie na obnovenie: {e}"))?;
    let mut posledna_udalost = Instant::now();
    loop {
        if najviac.is_some_and(|m| start.elapsed() >= m) {
            return Ok(());
        }
        kolo(p, u64::from(v.posunov), obrazovka.kms());
        // 0. príkazy ovládača (A8) – ako pri hardvérovom dekodéri
        while let Some(pr) = prikazy() {
            let t = sys::monotonny_ns();
            let st = p.stav(t);
            let pr = match pr {
                Prikaz::PauzaAleboPokracuj if st.pauza => Prikaz::Pokracuj,
                Prikaz::PauzaAleboPokracuj => Prikaz::Pauza,
                x => x,
            };
            let posun_na = match pr {
                Prikaz::Stop => return Ok(()),
                Prikaz::Pauza if !st.pauza => {
                    p.pauza(t);
                    v.pauz += 1;
                    if let Some(z) = zvuk.as_mut()
                        && !z.pauza(true)
                    {
                        pauza_bez_zvuku = st.cas_ns;
                    }
                    None
                }
                Prikaz::Pokracuj if st.pauza => {
                    p.pokracuj(t);
                    match pauza_bez_zvuku.take() {
                        Some(c) => Some(c),
                        None => {
                            if let Some(z) = zvuk.as_mut() {
                                z.pauza(false);
                            }
                            None
                        }
                    }
                }
                Prikaz::Posun(o) => st.cas_ns.map(|c| (c + o).max(0)),
                _ => None,
            };
            if let Some(ciel_ns) = posun_na {
                let r = p.posun(ciel_ns, Posun::Presny).map_err(|e| format!("posun: {e}"))?;
                v.posunov += 1;
                for id in r.uvolni {
                    if let Some(s) = drzane.remove(&id) {
                        vrat(d, s.snimka, velkost)?;
                    }
                }
                d.reset()?;
                // vynechané snímky okolo posunu nie sú nestíhanie dekodéra
                okno.0 = Instant::now();
                okno.1 = p.stav(t).synchronizacia.vynechanych;
                if let Some(z) = zvuk.as_mut() {
                    z.zahod();
                }
                cakajuci = None;
                koniec_toku = false;
                koniec_dekodera = false;
            }
        }
        // 1. pakety do vlákna dekodéra (najviac PAKETOV_V_RADE nespracovaných)
        while !koniec_toku && d.miesto() {
            match p.dalsi_paket_videa() {
                Ok(Some(pv)) => {
                    v.paketov += 1;
                    // H50b: aj pri najvyššom stupni chladu všetky pakety – iné ako IRAP zahodí dekodér po hlavičke
                    d.posli(pv.data, pv.id, pv.prerusenie)?;
                }
                Ok(None) => {
                    koniec_toku = p.stav(sys::monotonny_ns()).koniec_videa;
                    break;
                }
                Err(_) => v.chybnych += 1,
            }
        }
        if koniec_toku {
            d.koniec_toku()?;
        }
        // 2. hotové snímky z vlákna dekodéra
        for u in d.udalosti()? {
            match u {
                UdalostSw::Snimka { snimka, id, rozmer } => {
                    v.dekodovanych += 1;
                    let Some(id) = id else {
                        v.zahodenych += 1;
                        vrat(d, snimka, velkost)?;
                        continue;
                    };
                    match p.snimka(id) {
                        PrijatieSnimky::Caka => {
                            if let Some(stara) = drzane.insert(id, Drzana { snimka, zdroj: rozmer }) {
                                v.dvojitych += 1;
                                vrat(d, stara.snimka, velkost)?;
                            }
                        }
                        PrijatieSnimky::Zahod => {
                            v.zahodenych += 1;
                            if drzane.contains_key(&id) {
                                v.dvojitych += 1;
                            }
                            vrat(d, snimka, velkost)?;
                        }
                    }
                }
                UdalostSw::Rozmer(r) => {
                    // obraz väčší ako snímky z rozmeru kontajnera – nové snímky; staré sa po vrátení zahodia
                    println!("FILM_DEKODER zmena_zdroja={} sw-hevc {}x{}", v.zmien_zdroja + 1, r.0, r.1);
                    velkost = r;
                    ciel = kms::umiestnenie(r, None, par.rezim);
                    for _ in 0..SNIMOK {
                        let s = obrazovka
                            .nova_snimka(r.0, r.1)
                            .map_err(|e| format!("snímka {}x{} v pamäti obrazu (H28): {e}", r.0, r.1))?;
                        d.vrat(s)?;
                    }
                    v.zmien_zdroja += 1;
                }
                UdalostSw::Koniec => koniec_dekodera = true,
                UdalostSw::Chyba(e) => {
                    // H51b: snímka sa nezapísala, film hrá ďalej – upozornenie, nie FILM_CHYBA
                    v.chybnych += 1;
                    if v.chybnych <= 3 {
                        hlas(&format!("FILM_UPOZORNENIE sw-hevc: {e}"));
                    }
                }
                UdalostSw::Statistika(st) => {
                    // H50b: nové chyby dekodéra (poškodený tok) – film hrá ďalej (H51b)
                    if st.chyb > sw.dekoder.chyb {
                        hlas(&format!(
                            "FILM_UPOZORNENIE sw-hevc: chyby dekodéra +{} (spolu {}), posledná: {}",
                            st.chyb - sw.dekoder.chyb,
                            st.chyb,
                            st.posledna_chyba.as_deref().unwrap_or("-")
                        ));
                    }
                    sw.dekoder = st;
                    if let Some((obr_s, teplota, u)) = cakajuce_hlasenie.take() {
                        sw.hlaseni += 1;
                        hlas(&riadok_sw(obr_s, p, teplota, u, v, sw));
                    }
                }
            }
        }
        // 3. obnovenie displeja – ktorá snímka ďalej (jadro prehrávania, L6)
        let mut udalosti = Vec::new();
        if sys::cakaj_na_viac(&[(obrazovka.fd_udalosti(), POLLIN)], 0).is_ok_and(|r| r[0] & POLLIN != 0) {
            udalosti = obrazovka.udalosti().map_err(|e| format!("udalosti obrazovky: {e}"))?;
        }
        if let Some(u) = udalosti.last() {
            posledna_udalost = Instant::now();
            v.obnoveni += udalosti.len() as u64;
            if udalosti.iter().any(|u| u.prepnutie)
                && let Some((_, nahradena)) = prepinana.take()
            {
                v.prvy_obraz_ms.get_or_insert(start.elapsed().as_millis() as u64);
                // nahradená snímka už nie je na obrazovke ani v prepínaní – až teraz smie do nej dekodér písať
                if let Some(s) = nahradena.and_then(|n| drzane.remove(&n)) {
                    vrat(d, s.snimka, velkost)?;
                }
            }
            let o = Obnova { monotonny_ns: u.cas_ns + perioda, perioda_ns: perioda };
            let vyber = p.obnova(o);
            for id in &vyber.vynechane {
                if let Some(s) = drzane.remove(id) {
                    vrat(d, s.snimka, velkost)?;
                }
            }
            let fb = vyber.zobraz.and_then(|z| drzane.get(&z)).map(|s| (s.snimka.fb(), s.zdroj));
            match (vyber.zobraz, fb) {
                (Some(z), Some((fb, zdroj))) => match obrazovka.zobraz(fb, zdroj, ciel) {
                    Ok(()) => prepinana = Some((z, vyber.nahradena)),
                    Err(e) => {
                        v.chybnych += 1;
                        if p.vyber_neprijaty(&vyber) {
                            v.neprijatych += 1;
                        }
                        if v.prvy_obraz_ms.is_none() {
                            return Err(format!("snímka na rovinu videa: {e}"));
                        }
                        obrazovka.cakaj_na_obnovu().map_err(|e| format!("čakanie na obnovenie: {e}"))?;
                    }
                },
                (z, _) => {
                    v.bez_snimky += 1;
                    if z.is_some() && p.vyber_neprijaty(&vyber) {
                        v.neprijatych += 1;
                    }
                    obrazovka.cakaj_na_obnovu().map_err(|e| format!("čakanie na obnovenie: {e}"))?
                }
            }
        } else if posledna_udalost.elapsed() > Duration::from_secs(2) {
            posledna_udalost = Instant::now();
            prepinana = None;
            obrazovka.cakaj_na_obnovu().map_err(|e| format!("obrazovka neodpovedá: {e}"))?;
        }
        // 4. zvuk (A7) – ako pri hardvérovom dekodéri
        if let Some(z) = zvuk.as_mut() {
            let mut zapisane = false;
            for _ in 0..64 {
                if cakajuci.is_none() {
                    match p.dalsi_zvuk() {
                        Ok(Some(b)) => cakajuci = Some((b.data, 0)),
                        Ok(None) => break,
                        Err(_) => {
                            v.chybnych += 1;
                            continue;
                        }
                    }
                }
                let Some((data, od)) = cakajuci.as_mut() else { break };
                let n = z.zapis(&data[*od..]).map_err(|e| format!("zvuk: {e}"))?;
                if n == 0 {
                    break;
                }
                zapisane = true;
                *od += n * z.bajtov_na_ramec();
                if *od + z.bajtov_na_ramec() > data.len() {
                    cakajuci = None;
                }
            }
            if (zapisane || posledne_meranie.elapsed() >= Duration::from_millis(250))
                && let Some(m) = z.meranie()
            {
                stat.oneskorenie_max = stat.oneskorenie_max.max(m.oneskorenie_ramcov as i64);
                p.meranie_zvuku(m);
                posledne_meranie = Instant::now();
            }
        }
        // 5. chladný systém a nestíhanie: teplota raz za sekundu, okno vynechaných 2 s
        if meranie_teploty.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
            meranie_teploty = Some(Instant::now());
            posledna_teplota = crate::hevc_meranie::teplota();
            let vynechane = p.stav(sys::monotonny_ns()).synchronizacia.vynechanych;
            if okno.0.elapsed() >= Duration::from_secs(2) {
                // jadro prehrávania vynecháva snímky (dekodér nestíha) – obrazy bez odkazov preč na 30 s
                if vynechane.saturating_sub(okno.1) >= 4 && nestiha_do.is_none() {
                    sw.nestiha += 1;
                    nestiha_do = Some(Instant::now() + Duration::from_secs(30));
                }
                okno.1 = vynechane;
                okno.0 = Instant::now();
            }
            if nestiha_do.is_some_and(|t| Instant::now() >= t) {
                nestiha_do = None;
            }
            let tepelna = chlad.krok(posledna_teplota, start.elapsed().as_secs_f64());
            uroven = if nestiha_do.is_some() { tepelna.max(Uroven::BezNereferencnych) } else { tepelna };
            sw.najvyssia_uroven = sw.najvyssia_uroven.max(Some(uroven));
            let chce = uroven >= Uroven::BezNereferencnych;
            if chce != nereferencne {
                d.nereferencne(chce)?;
                nereferencne = chce;
            }
            // H50b: najvyšší stupeň – len obrazy IRAP (B `len_irap`); po návrate dekodér počká na ďalší IRAP
            let irap = uroven == Uroven::LenKlucove;
            if irap != len_irap {
                d.len_irap(irap)?;
                len_irap = irap;
            }
        }
        if hlasenie.elapsed() >= par.hlasenie {
            // H50b: riadok FILM_SW, keď vlákno pošle priebežnú štatistiku dekodéra
            let s = okno_hlasenia(&mut dekodovanych_pri_hlaseni, v.dekodovanych, hlasenie.elapsed());
            hlasenie = Instant::now();
            cakajuce_hlasenie = Some((s, posledna_teplota, uroven));
            d.ziadaj_statistiku()?;
        }
        // 6. koniec: dekodér vydal všetko, obrazovka ukazuje poslednú snímku a zvuk je odovzdaný
        let zvuk_hotovy = zvuk.is_none() || (cakajuci.is_none() && p.stav(sys::monotonny_ns()).koniec_zvuku);
        if koniec_dekodera && prepinana.is_none() && drzane.len() <= 1 && zvuk_hotovy {
            if let Some(z) = zvuk.as_ref() {
                let t = Instant::now();
                while z.oneskorenie().is_some_and(|d| d > 0) && t.elapsed() < Duration::from_secs(3) {
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            return Ok(());
        }
        // 7. čakanie na vlákno dekodéra, obrazovku alebo miesto vo zvuku (najviac 100 ms)
        let mut fds = vec![(d.fd(), POLLIN), (obrazovka.fd_udalosti(), POLLIN)];
        if let Some(z) = zvuk.as_ref().filter(|_| cakajuci.is_some()) {
            fds.push((z.fd(), POLLOUT));
        }
        sys::cakaj_na_viac(&fds, 100).map_err(|e| format!("čakanie: {e}"))?;
    }
}

/// Dekódované snímky za sekundu od posledného hlásenia.
fn okno_hlasenia(od: &mut u64, dekodovanych: u64, cas: Duration) -> f64 {
    let n = dekodovanych.saturating_sub(*od);
    *od = dekodovanych;
    n as f64 / cas.as_secs_f64().max(1e-3)
}

fn riadok_sw(
    obr_s: f64,
    p: &Prehravanie,
    teplota: Option<f64>,
    uroven: Uroven,
    v: &Vysledok,
    sw: &StatSw,
) -> String {
    let st = p.stav(sys::monotonny_ns()).synchronizacia;
    let d = &sw.dekoder;
    format!(
        "FILM_SW obr/s={obr_s:.1} vynechanych={} teplota={} uroven={} zobrazenych={} dekodovanych={} chyb={} \
         preskocene={} preskocene_nereferencne={} preskocene_len_irap={} nestiha={}",
        st.vynechanych,
        teplota.map_or("?".into(), |t| format!("{t:.1}")),
        uroven.meno(),
        st.zobrazenych,
        v.dekodovanych,
        d.chyb,
        d.preskocene,
        d.preskocene_nereferencne,
        d.preskocene_len_irap,
        sw.nestiha,
    )
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_hevc::odtlacok::{Md5, hex};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    /// Snímka v obyčajnej pamäti s krokom zarovnaným na 64 B (ako H28) a značkou „na obrazovke“ – zápis do
    /// snímky na obrazovke alebo v prepínaní sa započíta ako porušenie.
    struct Pamat {
        data: Vec<u8>,
        sirka: u32,
        vyska: u32,
        krok: usize,
        fb: u32,
        na_obrazovke: Arc<AtomicBool>,
        porusenia: Arc<AtomicUsize>,
    }

    impl Pamat {
        fn nova(sirka: u32, vyska: u32, fb: u32, porusenia: Arc<AtomicUsize>) -> Pamat {
            let (w, h) = (sirka.next_multiple_of(2), vyska.next_multiple_of(2));
            let krok = (w as usize).next_multiple_of(64);
            Pamat {
                data: vec![0; krok * h as usize * 3 / 2],
                sirka: w,
                vyska: h,
                krok,
                fb,
                na_obrazovke: Arc::new(AtomicBool::new(false)),
                porusenia,
            }
        }

        /// MD5 orezaného obrazu `w` × `h` ako I420 (Y, Cb, Cr) – rovnaké bajty ako `zapis_yuv` pri 8 bitoch.
        fn md5_i420(&self, rozmer: (u32, u32)) -> String {
            let (y, uv) = self.data.split_at(self.krok * self.vyska as usize);
            md5_nv12(y, self.krok, uv, self.krok, rozmer)
        }
    }

    /// MD5 obrazu NV12 s krokmi ako I420 (Y, potom Cb a Cr zvlášť).
    fn md5_nv12(y: &[u8], ky: usize, uv: &[u8], kuv: usize, (w, h): (u32, u32)) -> String {
        let (w, h) = (w as usize, h as usize);
        let (wc, hc) = (w.div_ceil(2), h.div_ceil(2));
        let mut m = Md5::novy();
        for j in 0..h {
            m.pridaj(&y[j * ky..][..w]);
        }
        for c in 0..2 {
            let r: Vec<u8> = (0..hc).flat_map(|j| (0..wc).map(move |i| uv[j * kuv + 2 * i + c])).collect();
            m.pridaj(&r);
        }
        hex(&m.vysledok())
    }

    impl SnimkaNv12 for Pamat {
        fn roviny(&mut self) -> (&mut [u8], usize, &mut [u8], usize) {
            if self.na_obrazovke.load(Ordering::SeqCst) {
                self.porusenia.fetch_add(1, Ordering::SeqCst);
            }
            let (y, uv) = self.data.split_at_mut(self.krok * self.vyska as usize);
            (y, self.krok, uv, self.krok)
        }
        fn rozmer(&self) -> (u32, u32) {
            (self.sirka, self.vyska)
        }
        fn fb(&self) -> u32 {
            self.fb
        }
    }

    /// Referencia B: `Dekoder::novy()` (overuje MD5 každého obrazu zo SEI – všetky sa musia zhodovať) a MD5 výstupu
    /// `zapis_yuv` (8 bitov) každého obrazu v poradí zobrazenia.
    fn referencia_b(tok: &[u8]) -> Vec<String> {
        let mut d = Dekoder::novy();
        let mut obrazy = Vec::new();
        for j in orchidea_hevc::jednotky_annex_b(tok) {
            obrazy.extend(d.nal(j));
        }
        obrazy.extend(d.koniec());
        let s = &d.statistika;
        assert!(s.nezhoda.is_empty() && s.chyby.is_empty(), "B: {s:?}");
        assert!(s.zhoda > 0 && s.zhoda == s.obrazov, "B: MD5 zo SEI pri každom obraze ({s:?})");
        obrazy
            .iter()
            .map(|o| {
                let (w, h) = rozmer_obrazu(o);
                let kuv = (w.div_ceil(2) * 2) as usize;
                let mut y = vec![0u8; (w * h) as usize];
                let mut uv = vec![0u8; kuv * h.div_ceil(2) as usize];
                o.zapis_nv12(&mut y, w as usize, &mut uv, kuv).unwrap();
                md5_nv12(&y, w as usize, &uv, kuv, (w, h))
            })
            .collect()
    }

    /// Tok cez vlákno dekodéra prehrávača: jednotky NAL po jednej ako „pakety“ (značka = poradie), [`SNIMOK`] snímok
    /// v pamäti, slučka vracia snímky hneď po prečítaní. Vráti MD5 snímok v poradí príchodu.
    fn cez_vlakno(tok: &[u8], vlakien: usize, rozmer: (u32, u32)) -> Vec<String> {
        cez_vlakno_s(tok, vlakien, rozmer, false).0
    }

    /// Ako [`cez_vlakno`], `len_irap` = najvyšší stupeň chladu (B `len_irap`); vráti aj štatistiku dekodéra na konci.
    fn cez_vlakno_s(
        tok: &[u8],
        vlakien: usize,
        rozmer: (u32, u32),
        len_irap: bool,
    ) -> (Vec<String>, StatDekodera) {
        let por = Arc::new(AtomicUsize::new(0));
        let snimky = (0..SNIMOK as u32).map(|i| Pamat::nova(rozmer.0, rozmer.1, i, por.clone())).collect();
        let mut d = SwHevc::spusti(vlakien, snimky).unwrap();
        d.len_irap(len_irap).unwrap();
        let mut pakety: VecDeque<&[u8]> = orchidea_hevc::jednotky_annex_b(tok).into();
        let mut id = 0u64;
        let mut md5 = Vec::new();
        let start = Instant::now();
        loop {
            assert!(start.elapsed() < Duration::from_secs(120), "vlákno dekodéra neodpovedá");
            while d.miesto()
                && let Some(n) = pakety.pop_front()
            {
                id += 1;
                let mut data = orchidea_media::r5::STARTOVACI_KOD.to_vec();
                data.extend_from_slice(n);
                d.posli(data, id, false).unwrap();
            }
            if pakety.is_empty() {
                d.koniec_toku().unwrap();
            }
            let mut koniec = false;
            for u in d.udalosti().unwrap() {
                match u {
                    UdalostSw::Snimka { snimka, id, rozmer } => {
                        assert!(id.is_some());
                        md5.push(snimka.md5_i420(rozmer));
                        d.vrat(snimka).unwrap();
                    }
                    UdalostSw::Rozmer(r) => {
                        for i in 0..SNIMOK as u32 {
                            d.vrat(Pamat::nova(r.0, r.1, 100 + i, por.clone())).unwrap();
                        }
                    }
                    UdalostSw::Koniec => koniec = true,
                    UdalostSw::Chyba(e) => panic!("{e}"),
                    UdalostSw::Statistika(_) => {}
                }
            }
            if koniec {
                break;
            }
            sys::cakaj_na_viac(&[(d.fd(), POLLIN)], 100).unwrap();
        }
        // priebežná štatistika (H50b) – vlákno ešte beží
        d.ziadaj_statistiku().unwrap();
        let stat = loop {
            assert!(start.elapsed() < Duration::from_secs(120), "štatistika neprišla");
            sys::cakaj_na_viac(&[(d.fd(), POLLIN)], 100).unwrap();
            if let Some(s) = d.udalosti().unwrap().into_iter().find_map(|u| match u {
                UdalostSw::Statistika(s) => Some(s),
                _ => None,
            }) {
                break s;
            }
        };
        d.zastav();
        assert!(d.chyby.is_empty(), "{:?}", d.chyby);
        assert_eq!(stat.chyb, 0);
        (md5, stat)
    }

    /// Bitová zhoda cesty prehrávača s referenciou B (MD5 každej snímky) pre toky HEVC z priečinka
    /// `SKLENIK_HEVC_TOKY` (CI: skúšobné médiá `hevc/*.hevc` – x265 s MD5 v SEI, aj Main 10 a 1080p s orezaním).
    /// Aj so snímkami menšími ako obraz (žiadosť o nový rozmer) a v jednom vlákne.
    #[test]
    #[ignore]
    fn h50_sw_hevc_md5_ako_b() {
        let Ok(priecinok) = std::env::var("SKLENIK_HEVC_TOKY") else { return };
        let mut toky: Vec<_> = std::fs::read_dir(&priecinok)
            .unwrap()
            .flatten()
            .map(|z| z.path())
            .filter(|p| p.extension().is_some_and(|e| e == "hevc"))
            .collect();
        toky.sort();
        assert!(!toky.is_empty(), "žiadny tok v {priecinok}");
        for (i, t) in toky.into_iter().enumerate() {
            let tok = std::fs::read(&t).unwrap();
            let r = referencia_b(&tok);
            let meno = t.file_name().unwrap().to_string_lossy().into_owned();
            let start = Instant::now();
            let n = vlakien();
            assert_eq!(cez_vlakno(&tok, n, (16, 16)), r, "{meno}: {n} vlákien, malé snímky");
            let cas = start.elapsed().as_secs_f64();
            // jedno vlákno a snímky väčšie ako obraz len pri prvom toku (čas CI)
            if i == 0 {
                assert_eq!(cez_vlakno(&tok, 1, (4096, 2304)), r, "{meno}: 1 vlákno, veľké snímky");
            }
            // H50b: najvyšší stupeň chladu – len obrazy IRAP: podmnožina referencie v poradí, ostatné preskočené
            let (irap, st) = cez_vlakno_s(&tok, n, (16, 16), true);
            assert!(!irap.is_empty(), "{meno}: aspoň prvý IRAP");
            let mut zvysok = r.iter();
            assert!(
                irap.iter().all(|m| zvysok.any(|x| x == m)),
                "{meno}: obrazy IRAP bitovo ako B a v poradí"
            );
            assert_eq!(st.preskocene_len_irap + irap.len(), r.len(), "{meno}: {st:?}");
            println!(
                "H50_IRAP tok={meno} irap={} preskocene_len_irap={}",
                irap.len(),
                st.preskocene_len_irap
            );
            println!(
                "H50_MD5 tok={meno} snimok={} zhoda=ano vlakien={n} obr/s={:.1} (x86/CI – len informatívne)",
                r.len(),
                r.len() as f64 / cas
            );
        }
    }

    #[test]
    fn chlad_hore_hned_dole_pomaly() {
        let mut c = Chlad::novy(crate::strazca::Profil::pre_model("Raspberry Pi 3 Model B Plus"));
        assert_eq!(c.krok(None, 0.0), Uroven::Plna);
        assert_eq!(c.krok(Some(62.9), 1.0), Uroven::Plna, "strážca drží 60 °C – prehrávač ešte nič");
        assert_eq!(c.krok(Some(63.0), 2.0), Uroven::BezNereferencnych);
        assert_eq!(c.krok(Some(68.0), 3.0), Uroven::LenKlucove, "hore hneď");
        assert_eq!(c.krok(Some(64.0), 5.0), Uroven::LenKlucove, "pod 65 °C až po 10 s");
        assert_eq!(c.krok(Some(64.9), 13.0), Uroven::BezNereferencnych);
        assert_eq!(c.krok(Some(59.0), 14.0), Uroven::BezNereferencnych, "na stupni aspoň 10 s");
        assert_eq!(c.krok(Some(60.5), 24.0), Uroven::BezNereferencnych, "hysteréza: pod 60 °C");
        assert_eq!(c.krok(Some(59.9), 25.0), Uroven::Plna);
        // TV krabička: prísnejší profil (cieľ 55, strop 65)
        let mut x = Chlad::novy(crate::strazca::Profil::pre_model("X96 Max Plus"));
        assert_eq!(x.krok(Some(58.0), 0.0), Uroven::BezNereferencnych);
        assert_eq!(x.krok(Some(63.0), 1.0), Uroven::LenKlucove);
    }

    // -----------------------------------------------------------------------------------------------------------
    // Falošná obrazovka: obnovenie každých `perioda` (časovač vo vlákne → bajt do páru socketov), prepnutie sa
    // dokončí pri ďalšom obnovení; MD5 každej zobrazenej snímky a kontrola, že sa nezapisuje do snímky na obrazovke.
    // -----------------------------------------------------------------------------------------------------------

    struct Falosna {
        perioda: Duration,
        citac: UnixStream,
        _tikac: std::thread::JoinHandle<()>,
        zobrazena: Option<(u32, Arc<AtomicBool>)>,
        prepinana: Option<(u32, Arc<AtomicBool>)>,
        /// fb → (značka na obrazovke, pamäť snímky) – falošná obrazovka „číta“ snímku cez zdieľaný odkaz
        snimky: std::cell::RefCell<HashMap<u32, ZaznamF>>,
        dalsi_fb: std::cell::Cell<u32>,
        porusenia: Arc<AtomicUsize>,
        zobrazene_md5: Vec<String>,
    }

    /// Čo falošná obrazovka vie o snímke: značka „na obrazovke“, pamäť (kópia pri `fb()`), krok a výška.
    struct ZaznamF {
        na_obrazovke: Arc<AtomicBool>,
        pamat: Arc<Mutex<Vec<u8>>>,
        krok: usize,
        vyska: u32,
    }

    /// Snímka falošnej obrazovky: pamäť zdieľaná s obrazovkou (tá ju pri zobrazení prečíta – MD5).
    struct SnimkaF {
        pamat: Pamat,
        zdielana: Arc<Mutex<Vec<u8>>>,
    }

    impl SnimkaNv12 for SnimkaF {
        fn roviny(&mut self) -> (&mut [u8], usize, &mut [u8], usize) {
            self.pamat.roviny()
        }
        fn rozmer(&self) -> (u32, u32) {
            self.pamat.rozmer()
        }
        fn fb(&self) -> u32 {
            // pred zobrazením sa obsah „odošle“ obrazovke (tá ho číta ako obvod obrazu z pamäte)
            *self.zdielana.lock().unwrap() = self.pamat.data.clone();
            self.pamat.fb
        }
    }

    impl Falosna {
        fn nova(perioda: Duration) -> Falosna {
            let (citac, zapis) = UnixStream::pair().unwrap();
            citac.set_nonblocking(true).unwrap();
            let tikac = std::thread::spawn(move || {
                loop {
                    std::thread::sleep(perioda);
                    if (&zapis).write(&[1]).is_err() {
                        break;
                    }
                }
            });
            Falosna {
                perioda,
                citac,
                _tikac: tikac,
                zobrazena: None,
                prepinana: None,
                snimky: std::cell::RefCell::new(HashMap::new()),
                dalsi_fb: std::cell::Cell::new(1),
                porusenia: Arc::new(AtomicUsize::new(0)),
                zobrazene_md5: Vec::new(),
            }
        }
    }

    impl ObrazovkaSw for Falosna {
        type Snimka = SnimkaF;
        fn nova_snimka(&self, sirka: u32, vyska: u32) -> io::Result<SnimkaF> {
            let fb = self.dalsi_fb.get();
            self.dalsi_fb.set(fb + 1);
            let pamat = Pamat::nova(sirka, vyska, fb, self.porusenia.clone());
            let zdielana = Arc::new(Mutex::new(Vec::new()));
            let z = ZaznamF {
                na_obrazovke: pamat.na_obrazovke.clone(),
                pamat: zdielana.clone(),
                krok: pamat.krok,
                vyska: pamat.vyska,
            };
            self.snimky.borrow_mut().insert(fb, z);
            Ok(SnimkaF { pamat, zdielana })
        }
        fn zobraz(&mut self, fb: u32, zdroj: (u32, u32), _ciel: (u32, u32, u32, u32)) -> io::Result<()> {
            if self.prepinana.is_some() {
                return Err(io::Error::other("predošlé prepnutie ešte beží (EBUSY)"));
            }
            let s = self.snimky.borrow();
            let z = s.get(&fb).ok_or_else(|| io::Error::other("neznámy fb"))?;
            z.na_obrazovke.store(true, Ordering::SeqCst);
            let data = z.pamat.lock().unwrap();
            let (y, uv) = data.split_at(z.krok * z.vyska as usize);
            self.zobrazene_md5.push(md5_nv12(y, z.krok, uv, z.krok, zdroj));
            drop(data);
            self.prepinana = Some((fb, z.na_obrazovke.clone()));
            Ok(())
        }
        fn udalosti(&mut self) -> io::Result<Vec<UdalostObrazu>> {
            let mut b = [0u8; 64];
            let n = (&self.citac).read(&mut b).unwrap_or(0);
            if n == 0 {
                return Ok(Vec::new());
            }
            let prepnutie = self.prepinana.is_some();
            if let Some(nova) = self.prepinana.take()
                && let Some((_, stara)) = self.zobrazena.replace(nova)
            {
                stara.store(false, Ordering::SeqCst);
            }
            Ok(vec![UdalostObrazu { prepnutie, cas_ns: sys::monotonny_ns(), poradie: 0 }])
        }
        fn fd_udalosti(&self) -> i32 {
            self.citac.as_raw_fd()
        }
        fn cakaj_na_obnovu(&self) -> io::Result<()> {
            Ok(())
        }
        fn vypni_video(&mut self) -> io::Result<()> {
            for (_, z) in self.zobrazena.take().into_iter().chain(self.prepinana.take()) {
                z.store(false, Ordering::SeqCst);
            }
            Ok(())
        }
        fn kms(&mut self) -> Option<&mut Kms> {
            None
        }
    }

    /// Slučka prehrávača so softvérovým dekodérom na skutočnom súbore (CI: `SKLENIK_FILM_HEVC` – Matroska HEVC
    /// 640 × 360, kľúčový obraz každú sekundu) s falošnou obrazovkou 1080p 23,976 Hz bez zvuku: zobrazené snímky sú
    /// bitovo presné (MD5 ∈ referencia B), do snímky na obrazovke sa nezapisuje, posun dopredu a koniec filmu,
    /// žiadna snímka sa nestratí.
    #[test]
    #[ignore]
    fn h50_slucka_sw_hevc_posun_a_koniec() {
        use orchidea_media::kontajner;
        use orchidea_media::limity::Limity;
        use orchidea_media::prehravanie::VolbyPrehravania;
        use orchidea_media::zdroj::SuborovyZdroj;
        let Ok(cesta) = std::env::var("SKLENIK_FILM_HEVC") else { return };
        // referencia B: všetky obrazy filmu (pakety kontajnera → jednotky NAL)
        let referencia: std::collections::HashSet<String> = {
            let k = kontajner::otvor(SuborovyZdroj::otvor(&cesta).unwrap(), Limity::default()).unwrap();
            let mut p = Prehravanie::otvor(k, &bez_zvuku(), &VolbyPrehravania::default()).unwrap();
            let mut tok = Vec::new();
            while let Some(pv) = p.dalsi_paket_videa().unwrap() {
                tok.extend_from_slice(&pv.data);
            }
            referencia_b(&tok).into_iter().collect()
        };
        let k = kontajner::otvor(SuborovyZdroj::otvor(&cesta).unwrap(), Limity::default()).unwrap();
        let mut p = Prehravanie::otvor(k, &bez_zvuku(), &VolbyPrehravania::default()).unwrap();
        let video = p.info().video.clone().unwrap().parametre.unwrap();
        let mut o = Falosna::nova(Duration::from_nanos(41_708_234));
        let par = ParametreObrazu {
            video: (video.sirka, video.vyska),
            zobrazene: None,
            rezim: (1920, 1080),
            perioda_ns: o.perioda.as_nanos() as i64,
            hlasenie: Duration::from_secs(2),
        };
        let start = Instant::now();
        let mut v = Vysledok::default();
        let mut posunute = false;
        let mut prikazy = || {
            // po 1,5 s posun o 3 s dopredu
            (!posunute && start.elapsed() > Duration::from_millis(1500)).then(|| {
                posunute = true;
                Prikaz::Posun(3_000_000_000)
            })
        };
        let riadky = Mutex::new(Vec::<String>::new());
        let hlas = |r: &str| riadky.lock().unwrap().push(r.to_string());
        let (r, sw) = prehraj(
            &mut p,
            &mut o,
            &mut None,
            &mut StatZvuku::default(),
            &mut prikazy,
            &mut |_, _, _| {},
            par,
            vlakien(),
            Some(Duration::from_secs(60)),
            start,
            &mut v,
            &hlas,
        );
        let st = p.stav(sys::monotonny_ns()).synchronizacia;
        println!(
            "H50_SLUCKA cas_s={:.1} paketov={} dekodovanych={} zobrazenych={} vynechanych={} zahodenych={} \
             posunov={} bez_snimky={} chybnych={} prvy_obraz_ms={:?} uroven={:?} hlaseni={}",
            start.elapsed().as_secs_f64(),
            v.paketov,
            v.dekodovanych,
            st.zobrazenych,
            st.vynechanych,
            v.zahodenych,
            v.posunov,
            v.bez_snimky,
            v.chybnych,
            v.prvy_obraz_ms,
            sw.najvyssia_uroven,
            sw.hlaseni
        );
        r.unwrap();
        let riadky = riadky.into_inner().unwrap();
        for l in &riadky {
            println!("{l}");
        }
        // H50b: FILM_SW každé 2 s so štatistikou dekodéra, žiadne upozornenie (tok je v poriadku)
        assert!(riadky.iter().any(|l| l.starts_with("FILM_SW ") && l.contains(" chyb=0 ")), "{riadky:?}");
        assert!(riadky.iter().all(|l| !l.starts_with("FILM_UPOZORNENIE") && !l.starts_with("FILM_CHYBA")));
        assert!(start.elapsed() < Duration::from_secs(55), "film skončil sám (koniec), nie po limite");
        assert_eq!(v.posunov, 1);
        assert_eq!(v.chybnych, 0);
        assert_eq!(o.porusenia.load(Ordering::SeqCst), 0, "zápis do snímky na obrazovke alebo v prepínaní");
        assert!(sw.vratenych_na_konci <= 1, "na konci drží slučka najviac poslednú zobrazenú snímku");
        assert!(!o.zobrazene_md5.is_empty());
        let zle = o.zobrazene_md5.iter().filter(|m| !referencia.contains(*m)).count();
        assert_eq!(zle, 0, "{zle} zobrazených snímok nie je bitovo presných (z {})", o.zobrazene_md5.len());
        // posun o 3 s preskočí ~72 snímok; zvyšok sa zobrazí (aspoň polovica – pomalý behúň smie vynechávať)
        let n = o.zobrazene_md5.len();
        assert!(2 * n >= referencia.len() - 72, "zobrazených {n} z {}", referencia.len());
        assert!(n + 50 <= referencia.len(), "posun preskočil časť filmu ({n} z {})", referencia.len());
    }

    fn bez_zvuku() -> orchidea_media::r5::SchopnostiHdmi {
        orchidea_media::r5::SchopnostiHdmi {
            formaty: Vec::new(),
            max_kanalov: 0,
            frekvencie: Vec::new(),
            max_bitov: 0,
            priechod_ac3: false,
            priechod_eac3: false,
            oneskorenie_tv_ns: None,
        }
    }
}

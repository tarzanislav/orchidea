//! **Softvérový dekodér videa** (H98, A 8. 12. 2026) – HEVC a H.264 vlastnými dekodérmi vlákna B
//! (`orchidea_hevc_dekoder`, `orchidea_h264_dekoder`) za rozhraním [`DekoderVidea`]: dosky bez hardvérového kodeku
//! (03/04 RPi 3 B+ – HEVC, 06 RPi 5 – H.264) prehrajú film aj v aplikácii nad `libmpv.so.2` (S2 v hybride).
//! Vzor je softvérová cesta prehrávača KLÍČA (`prehravac_sw`, H50 a H61) – tu nad slučkou prehrávača LÝRY.
//!
//! ```text
//! vlákno prehrávača ─posli: pakety R5a (Annex B), najviac PAKETOV_V_RADE─▶ vlákno „sw-hevc“ / „sw-h264“:
//!   jednotky NAL → dekodér B (súbežne N vlákien) → obraz v poradí zobrazenia → zapis_nv12 do pamäte snímky
//!   zo zásoby ─Arc<Snimka> + značka paketu─▶ prijmi → jadro prehrávania → schránka → kreslenie aplikácie
//!   snímka zanikne (nikto ju nedrží) ─pamäť späť─▶ zásoba vlákna dekodéra
//! ```
//!
//! - **Neblokuje:** [`DekoderVidea::posli`] vráti `Ok(false)`, keď vlákno má [`PAKETOV_V_RADE`] nespracovaných
//!   paketov; vlákno dekóduje ďalší paket až po zapísaní všetkých hotových obrazov (spätný tlak – nebeží dopredu).
//! - **Pamäť snímok:** zásoba NV12 v pamäti procesu – najviac [`ROZPOCET_PAMATE`] (4 až 12 snímok); keď sú všetky
//!   u prehrávača, vlákno počká (bez slučky – čaká na správu), kým sa niektorá vráti.
//! - **Posun** ([`DekoderVidea::vyprazdni`]): nová generácia – vlákno zahodí rozpracované obrazy (B `reset`, ďalší
//!   obraz až od IRAP, pri H.264 od vstupného bodu – IDR alebo obraz I); snímky starej generácie sa zahodia. Pri
//!   presnom posune ([`DekoderVidea::ciel_posunu`]) sa od kľúčového obrazu po cieľ nedekódujú obrazy bez odkazov
//!   (jadro prehrávania by ich aj tak zahodilo – na RPi 3 B+ pri dlhej skupine obrazov menej čakania aj tepla).
//! - **Chladný systém** ([`Chlad`]): teplota z `/sys/class/thermal/thermal_zone0/temp` raz za sekundu (bez súboru
//!   plná práca); prahy ako tepelný strážca KLÍČA – **cieľ + 3 °C** obrazy bez odkazov preč (B
//!   `preskakuj_nereferencne`), **strop − 2 °C** len kľúčové obrazy (HEVC `len_irap`, H.264 `len_klucove`). To isté
//!   (bez obrazov bez odkazov na 30 s), keď **nestíha** – prehrávač vynecháva snímky ([`DekoderVidea::vynechane`]).
//! - Záznam (štandardný chybový výstup): zmena stupňa chladu a chyby dekodéra vždy (varovanie), priebežne každých
//!   10 s `sw-hevc obr/s= vynechanych= teplota= uroven= …` s `LYRA_MPV_ZAZNAM=1`.
//! - Popis `sw-hevc vlakien=N` / `sw-h264 vlakien=N`; `hwdec-current` je `no` (mpv tak hlási softvér).

use crate::klient::{Uroven as UrovenZaznamu, na_vystup};
use crate::video::{DekoderVidea, Snimka, SnimkaDekodera};
use orchidea_media::r5::{PaketVidea, TokVidea};
use sklenik_kreslenie::farby::Norma;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

/// Najviac paketov odoslaných vláknu dekodéra a ešte nespracovaných (zvyšok čaká v jadre prehrávania).
pub const PAKETOV_V_RADE: usize = 6;
/// Pamäť snímok NV12 v zásobe (bajty): 1080p ≈ 3,1 MB → 12 snímok, 2160p ≈ 12,4 MB → 4 snímky.
pub const ROZPOCET_PAMATE: usize = 40 << 20;
const NAJMENEJ_SNIMOK: usize = 4;
const NAJVIAC_SNIMOK: usize = 12;
/// Ako často priebežný riadok `sw-… obr/s=` (s `LYRA_MPV_ZAZNAM=1`).
const HLASENIE: Duration = Duration::from_secs(10);
/// Ako často teplota (sysfs).
const MERANIE_TEPLOTY: Duration = Duration::from_secs(1);
/// Cieľ presného posunu platí, kým časy paketov neprejdú 2 s za neho.
const CIEL_PLATI_NS: i64 = 2_000_000_000;

// ---------------------------------------------------------------------------------------------- kodek

/// Ktorý vlastný softvérový dekodér (vlákno B) dekóduje video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kodek {
    /// `orchidea_hevc_dekoder` – Main a Main 10 (10 bitov sa pri zápise NV12 zníži na 8).
    Hevc,
    /// `orchidea_h264_dekoder` – Baseline (bez FMO/ASO), Main, High; 8 bitov 4:2:0.
    H264,
}

impl Kodek {
    /// Kodek toku, ak ho softvér vie.
    pub fn z_toku(tok: TokVidea) -> Option<Kodek> {
        match tok {
            TokVidea::Hevc => Some(Kodek::Hevc),
            TokVidea::H264 => Some(Kodek::H264),
            _ => None,
        }
    }

    /// Meno v popise dekodéra, v zázname a meno vlákna (ako `dekoder=` v riadkoch KLÍČA).
    pub fn meno(self) -> &'static str {
        match self {
            Kodek::Hevc => "sw-hevc",
            Kodek::H264 => "sw-h264",
        }
    }

    /// Počet vlákien dekódovania podľa jadier – ako KLÍČ (H50, H61): HEVC 1,5 × jadrá, najviac 8 (B
    /// `predvolene_vlakna`; RPi 3 B+: 6), H.264 toľko obrazov súbežne, koľko je jadier, najviac 4 (RPi 3 B+: 4).
    pub fn vlakien(self) -> usize {
        match self {
            Kodek::Hevc => orchidea_hevc_dekoder::b8::dekoder::predvolene_vlakna(),
            Kodek::H264 => std::thread::available_parallelism().map_or(1, |n| n.get()).min(4),
        }
    }

    /// Meno počtu obrazov preskočených pri najvyššom stupni chladu (ako v štatistike B).
    fn meno_len_klucovych(self) -> &'static str {
        match self {
            Kodek::Hevc => "preskocene_len_irap",
            Kodek::H264 => "preskocene_len_klucove",
        }
    }
}

/// Dekodér B vo vlákne dekodéra (prehrávacie rozhranie oboch je rovnaké).
enum Dek {
    Hevc(Box<orchidea_hevc_dekoder::Dekoder>),
    H264(Box<orchidea_h264_dekoder::Dekoder>),
}

/// Obraz na výstupe dekodéra B v poradí zobrazenia (čítanie vzoriek počká na nehotové riadky).
enum ObrazSw {
    Hevc(orchidea_hevc_dekoder::Vystup),
    H264(orchidea_h264_dekoder::Obraz),
}

impl Dek {
    fn novy(kodek: Kodek, vlakien: usize) -> Dek {
        match kodek {
            Kodek::Hevc => {
                Dek::Hevc(Box::new(orchidea_hevc_dekoder::Dekoder::na_prehravanie().s_vlaknami(vlakien)))
            }
            Kodek::H264 => {
                Dek::H264(Box::new(orchidea_h264_dekoder::Dekoder::na_prehravanie().s_vlaknami(vlakien)))
            }
        }
    }

    fn nal_s_id(&mut self, nal: &[u8], id: u64, v: &mut VecDeque<ObrazSw>) {
        match self {
            Dek::Hevc(d) => v.extend(d.nal_s_id(nal, id).into_iter().map(ObrazSw::Hevc)),
            Dek::H264(d) => v.extend(d.nal_s_id(nal, id).into_iter().map(ObrazSw::H264)),
        }
    }

    /// Koniec toku: všetky obrazy von.
    fn koniec(&mut self, v: &mut VecDeque<ObrazSw>) {
        match self {
            Dek::Hevc(d) => v.extend(d.koniec().into_iter().map(ObrazSw::Hevc)),
            Dek::H264(d) => v.extend(d.koniec().into_iter().map(ObrazSw::H264)),
        }
    }

    /// Nespojitosť (prvý paket po prerušení živého prúdu): obrazy predošlého toku von, ďalej od kľúčového obrazu.
    /// HEVC po `koniec` čaká na IRAP sám; H.264 by po `koniec` pokračoval v sekvencii – preto ešte `reset`.
    fn prerusenie(&mut self, v: &mut VecDeque<ObrazSw>) {
        self.koniec(v);
        if let Dek::H264(d) = self {
            d.reset();
        }
    }

    fn reset(&mut self) {
        match self {
            Dek::Hevc(d) => d.reset(),
            Dek::H264(d) => d.reset(),
        }
    }

    fn preskakuj_nereferencne(&mut self, ano: bool) {
        match self {
            Dek::Hevc(d) => d.preskakuj_nereferencne(ano),
            Dek::H264(d) => d.preskakuj_nereferencne(ano),
        }
    }

    /// Najvyšší stupeň chladu: HEVC `len_irap`, H.264 `len_klucove`.
    fn len_klucove(&mut self, ano: bool) {
        match self {
            Dek::Hevc(d) => d.len_irap(ano),
            Dek::H264(d) => d.len_klucove(ano),
        }
    }

    fn statistika(&self) -> StatDekodera {
        match self {
            Dek::Hevc(d) => {
                let s = d.statistika_teraz();
                StatDekodera {
                    obrazov: s.obrazov,
                    chyb: s.chyby.len(),
                    posledna_chyba: s.chyby.last().cloned(),
                    ukrytych_mb: 0,
                    preskocene: s.preskocene,
                    preskocene_nereferencne: s.preskocene_nereferencne,
                    preskocene_len_klucove: s.preskocene_len_irap,
                }
            }
            Dek::H264(d) => {
                let s = d.statistika_teraz();
                StatDekodera {
                    obrazov: s.obrazov,
                    chyb: usize::try_from(s.chyb).unwrap_or(usize::MAX),
                    posledna_chyba: s.posledna_chyba,
                    ukrytych_mb: s.ukrytych_mb,
                    preskocene: s.preskocene,
                    preskocene_nereferencne: s.preskocene_nereferencne,
                    preskocene_len_klucove: s.preskocene_len_klucove,
                }
            }
        }
    }
}

impl ObrazSw {
    /// Orezaný rozmer obrazu (okno SPS) – to, čo `zapis_nv12` zapíše.
    fn rozmer(&self) -> (u32, u32) {
        let (s, v, [l, p, h, d]) = match self {
            ObrazSw::Hevc(o) => (o.sirka(), o.vyska(), o.okno()),
            ObrazSw::H264(o) => (o.sirka(), o.vyska(), o.okno()),
        };
        (s.saturating_sub(l + p) as u32, v.saturating_sub(h + d) as u32)
    }

    fn id_paketu(&self) -> Option<u64> {
        match self {
            ObrazSw::Hevc(o) => o.id_paketu(),
            ObrazSw::H264(o) => o.id_paketu(),
        }
    }

    /// Norma farieb: matrix_coeffs z VUI (1 = BT.709; 5, 6 = BT.601), inak podľa výšky (ako dekodér V4L2).
    fn norma(&self, vyska: u32) -> Norma {
        let farby = match self {
            ObrazSw::Hevc(o) => o.popis().farby,
            ObrazSw::H264(o) => o.popis().farby,
        };
        match farby.map(|(_, _, matica)| matica) {
            Some(1) => Norma::Bt709,
            Some(5 | 6) => Norma::Bt601,
            _ => Norma::podla_vysky(vyska),
        }
    }

    fn zapis_nv12(&self, y: &mut [u8], ky: usize, uv: &mut [u8], kuv: usize) -> Result<(), String> {
        match self {
            ObrazSw::Hevc(o) => o.zapis_nv12(y, ky, uv, kuv),
            ObrazSw::H264(o) => o.zapis_nv12(y, ky, uv, kuv),
        }
    }
}

/// Priebežná štatistika softvérového dekodéra (B `statistika_teraz`) – počty ako v riadkoch `FILM_SW` KLÍČA.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatDekodera {
    /// začaté (dekódované) obrazy
    pub obrazov: usize,
    /// chyby dekódovania (poškodený tok – film hrá ďalej) a posledná z nich
    pub chyb: usize,
    pub posledna_chyba: Option<String>,
    /// H.264: makrobloky nahradené ukrývaním chýb (HEVC 0)
    pub ukrytych_mb: u64,
    /// obrazy pred prvým kľúčovým obrazom po štarte a po posune
    pub preskocene: usize,
    pub preskocene_nereferencne: usize,
    /// najvyšší stupeň chladu: HEVC `preskocene_len_irap`, H.264 `preskocene_len_klucove`
    pub preskocene_len_klucove: usize,
}

impl StatDekodera {
    /// Počty do záznamu – mená ako v štatistike B (HEVC bez `ukrytych_mb`).
    pub fn pocty(&self, kodek: Kodek) -> String {
        let ukryte = match kodek {
            Kodek::Hevc => String::new(),
            Kodek::H264 => format!(" ukrytych_mb={}", self.ukrytych_mb),
        };
        format!(
            "chyb={}{ukryte} preskocene={} preskocene_nereferencne={} {}={}",
            self.chyb,
            self.preskocene,
            self.preskocene_nereferencne,
            kodek.meno_len_klucovych(),
            self.preskocene_len_klucove
        )
    }
}

// ---------------------------------------------------------------------------------------------- chlad

/// Koľko práce dekodér robí.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Uroven {
    /// Všetky obrazy.
    Plna,
    /// Obrazy bez odkazov sa nedekódujú (B `preskakuj_nereferencne`) – obraz ostáva správny.
    BezNereferencnych,
    /// Len kľúčové obrazy (HEVC IRAP, H.264 IDR alebo obraz I) – obraz stojí do ďalšieho kľúčového, zvuk ide ďalej.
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

/// Tepelná úroveň dekodéra (čistá logika). Cieľ a strop ako profil tepelného strážcu KLÍČA (R81, R117, R118 –
/// `strazca::Profil`; lyra-mpv je vrstva 3 a KLÍČ 4, preto vlastná kópia prahov): TV krabičky 55/65 °C, RPi 4, 400
/// a 5 65/75 °C, ostatné (RPi 3, Odroid C4) 60/70 °C. Pri **cieli + 3 °C** bez obrazov bez odkazov, pri **strope
/// − 2 °C** len kľúčové obrazy. Hore hneď (bezpečnosť), späť o stupeň až pod prah − 3 °C a po [`Chlad::DRZAT_S`]
/// na stupni (bez kmitania). **Hypotéza** – prahy v hybride overí skúška na 03 (záznam `uroven=`).
#[derive(Debug, Clone)]
pub struct Chlad {
    ciel: f64,
    strop: f64,
    uroven: Uroven,
    od_s: f64,
}

impl Chlad {
    pub const DRZAT_S: f64 = 10.0;

    /// Profil podľa modelu dosky (text z `/proc/device-tree/model`).
    pub fn pre_model(model: &str) -> Chlad {
        let tv = ["X96", "Tanix", "TANIX", "TX68"].iter().any(|m| model.contains(m));
        let (ciel, strop) = if tv {
            (55.0, 65.0)
        } else if ["Raspberry Pi 4", "Raspberry Pi 5", "Raspberry Pi 400"].iter().any(|m| model.contains(m)) {
            (65.0, 75.0)
        } else {
            (60.0, 70.0)
        };
        Chlad { ciel, strop, uroven: Uroven::Plna, od_s: 0.0 }
    }

    fn prah(&self, u: Uroven) -> f64 {
        match u {
            Uroven::Plna => f64::NEG_INFINITY,
            Uroven::BezNereferencnych => self.ciel + 3.0,
            Uroven::LenKlucove => self.strop - 2.0,
        }
    }

    /// Nové meranie (`teplota` °C, čas `t_s`); vráti úroveň. Bez teploty ostáva doterajšia.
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

/// Teplota čipu (°C) zo sysfs; `None` = snímač nie je (plná práca).
pub fn teplota_cipu() -> Option<f64> {
    let t = std::fs::read_to_string("/sys/class/thermal/thermal_zone0/temp").ok()?;
    t.trim().parse::<f64>().ok().map(|m| m / 1000.0)
}

/// Nestíhanie: prehrávač vynechal v okne 2 s aspoň 4 snímky → obrazy bez odkazov preč na 30 s (dekódovať snímky,
/// ktoré sa aj tak nezobrazia, je len teplo). Vynechané okolo posunu sa nerátajú (nové okno).
#[derive(Debug, Clone)]
struct Nestiha {
    okno_od: Instant,
    zaklad: Option<u64>,
    do_: Option<Instant>,
    pocet: u32,
}

impl Nestiha {
    const OKNO: Duration = Duration::from_secs(2);
    const PRAH: u64 = 4;
    const TRVANIE: Duration = Duration::from_secs(30);

    fn nova(teraz: Instant) -> Nestiha {
        Nestiha { okno_od: teraz, zaklad: None, do_: None, pocet: 0 }
    }

    fn vynechane(&mut self, spolu: u64, teraz: Instant) {
        let zaklad = *self.zaklad.get_or_insert(spolu);
        if teraz.saturating_duration_since(self.okno_od) >= Self::OKNO {
            if spolu.saturating_sub(zaklad) >= Self::PRAH && self.do_.is_none() {
                self.pocet += 1;
                self.do_ = Some(teraz + Self::TRVANIE);
            }
            self.zaklad = Some(spolu);
            self.okno_od = teraz;
        }
    }

    fn aktivne(&mut self, teraz: Instant) -> bool {
        if self.do_.is_some_and(|t| teraz >= t) {
            self.do_ = None;
        }
        self.do_.is_some()
    }

    fn posun(&mut self, teraz: Instant) {
        self.zaklad = None;
        self.okno_od = teraz;
    }
}

// ---------------------------------------------------------------------------------------------- vlákno

/// Správa vláknu dekodéra (s generáciou – pakety a koniec staršej generácie sa po posune zahodia).
#[derive(Debug)]
enum Sprava {
    /// Paket R5a (Annex B). `prerusenie` = pred ním vydať obrazy predošlého toku; `pred_cielom` = čas zobrazenia
    /// je pred cieľom presného posunu (obraz bez odkazov netreba dekódovať).
    Paket {
        data: Vec<u8>,
        id: u64,
        prerusenie: bool,
        pred_cielom: bool,
    },
    KoniecToku,
    /// Posun: nová generácia (číslo v správe), zahodiť rozpracované.
    Reset,
    /// Pamäť snímky späť do zásoby (snímku už nikto nedrží).
    Pamat(Arc<[u8]>),
    Nereferencne(bool),
    LenKlucove(bool),
    Statistika,
    Stop,
}

/// Odpoveď vlákna dekodéra.
enum Odpoved {
    Snimka {
        snimka: Arc<Snimka>,
        id: Option<u64>,
    },
    /// Jeden paket spracovaný (miesto v rade).
    Spracovany,
    /// Koniec toku: všetky obrazy sú vydané.
    Koniec,
    Chyba(String),
    Statistika(StatDekodera),
}

/// Návrat pamäte snímky do zásoby vlákna dekodéra: drží druhý odkaz na pamäť; snímka (`video::Snimka`) zahodí
/// najprv svoj obsah a potom tento návrat – vlákno tak dostane jediný odkaz a môže do pamäte znova zapisovať.
#[derive(Debug)]
struct Vratka {
    pamat: Option<Arc<[u8]>>,
    tx: Sender<(u64, Sprava)>,
}

impl Drop for Vratka {
    fn drop(&mut self) {
        if let Some(p) = self.pamat.take() {
            let _ = self.tx.send((0, Sprava::Pamat(p)));
        }
    }
}

/// Bajtov snímky NV12 `w` × `h` (krok = šírka zarovnaná na párne – ako [`Snimka::v_pamati`]).
fn bajtov_nv12((w, h): (u32, u32)) -> usize {
    let krok = (w as usize).div_ceil(2) * 2;
    krok * h as usize + krok * (h as usize).div_ceil(2)
}

/// Koľko snímok zásoby pre snímku s `bajtov` (rozpočet pamäte, 4 až 12).
fn snimok_zasoby(bajtov: usize) -> usize {
    (ROZPOCET_PAMATE / bajtov.max(1)).clamp(NAJMENEJ_SNIMOK, NAJVIAC_SNIMOK)
}

/// Zásoba pamäte snímok jedného rozmeru (vo vlákne dekodéra).
struct Zasoba {
    bajtov: usize,
    volne: Vec<Arc<[u8]>>,
    /// živé kusy tohto rozmeru (voľné aj u prehrávača)
    zivych: usize,
    najviac: usize,
}

impl Zasoba {
    /// Voľná pamäť pre snímku s `bajtov` (pri inom rozmere nová zásoba); `None` = všetky sú u prehrávača.
    fn vezmi(&mut self, bajtov: usize) -> Option<Arc<[u8]>> {
        if bajtov != self.bajtov {
            *self = Zasoba { bajtov, volne: Vec::new(), zivych: 0, najviac: snimok_zasoby(bajtov) };
        }
        if let Some(p) = self.volne.pop() {
            return Some(p);
        }
        (self.zivych < self.najviac).then(|| {
            self.zivych += 1;
            Arc::from(vec![0u8; bajtov])
        })
    }

    /// Pamäť sa vrátila (snímku nikto nedrží): iný rozmer preč, inak späť medzi voľné.
    fn vrat(&mut self, mut p: Arc<[u8]>) {
        if p.len() != self.bajtov {
            return;
        }
        if Arc::get_mut(&mut p).is_some() {
            self.volne.push(p);
        } else {
            // niekto ešte drží odkaz (nemá) – nový kus namiesto neho
            self.zivych = self.zivych.saturating_sub(1);
        }
    }
}

/// Vlákno dekodéra: pakety → obrazy (v poradí zobrazenia) → zápis do pamäte zo zásoby → snímky prehrávaču.
/// Nový paket sa dekóduje, až keď sú všetky doterajšie obrazy zapísané.
fn vlakno_dekodera(
    mut dek: Dek,
    rx: Receiver<(u64, Sprava)>,
    tx: Sender<(u64, Odpoved)>,
    spat: Sender<(u64, Sprava)>,
) {
    let mut generacia = 0u64;
    let mut zasoba = Zasoba { bajtov: 0, volne: Vec::new(), zivych: 0, najviac: NAJMENEJ_SNIMOK };
    let mut vystupy: VecDeque<ObrazSw> = VecDeque::new();
    let mut pakety: VecDeque<(Vec<u8>, u64, bool, bool)> = VecDeque::new();
    // obrazy bez odkazov: chlad alebo nestíhanie (správa) a pred cieľom posunu (paket); naposledy nastavené v B
    let mut nereferencne = false;
    let mut nastavene = false;
    let mut koniec_toku = false;
    let mut ohlasit_koniec = false;
    let posli = |g: u64, o: Odpoved| tx.send((g, o)).is_ok();
    loop {
        // 1. hotové obrazy do pamäte zo zásoby (zapis_nv12 počká na nehotové riadky)
        while let Some(o) = vystupy.front() {
            let r = o.rozmer();
            let Some(mut pamat) = zasoba.vezmi(bajtov_nv12(r)) else { break };
            let o = vystupy.pop_front().expect("obraz je");
            let krok = (r.0 as usize).div_ceil(2) * 2;
            let odpoved = match Arc::get_mut(&mut pamat) {
                Some(b) => {
                    let (y, uv) = b.split_at_mut(krok * r.1 as usize);
                    match o.zapis_nv12(y, krok, uv, krok) {
                        Ok(()) => {
                            let vratka = Vratka { pamat: Some(pamat.clone()), tx: spat.clone() };
                            match Snimka::v_pamati_s_navratom(r.0, r.1, o.norma(r.1), pamat, Box::new(vratka))
                            {
                                Some(s) => Odpoved::Snimka { snimka: Arc::new(s), id: o.id_paketu() },
                                None => Odpoved::Chyba(format!("snímka {}x{}: krátka pamäť", r.0, r.1)),
                            }
                        }
                        Err(e) => {
                            zasoba.vrat(pamat);
                            Odpoved::Chyba(format!("zápis NV12: {e}"))
                        }
                    }
                }
                None => Odpoved::Chyba("pamäť snímky je zdieľaná".into()),
            };
            if !posli(generacia, odpoved) {
                return;
            }
        }
        if vystupy.is_empty() {
            if std::mem::take(&mut ohlasit_koniec) && !posli(generacia, Odpoved::Koniec) {
                return;
            }
            // 2. ďalší paket (len keď je všetko zapísané)
            if let Some((data, id, prerusenie, pred_cielom)) = pakety.pop_front() {
                if prerusenie {
                    dek.prerusenie(&mut vystupy);
                }
                if (nereferencne || pred_cielom) != nastavene {
                    nastavene = nereferencne || pred_cielom;
                    dek.preskakuj_nereferencne(nastavene);
                }
                // jednotky NAL z Annex B – rovnaké pre HEVC aj H.264 (štartovací kód 00 00 01)
                for nal in orchidea_hevc::jednotky_annex_b(&data) {
                    dek.nal_s_id(nal, id, &mut vystupy);
                }
                if !posli(generacia, Odpoved::Spracovany) {
                    return;
                }
                continue;
            }
            // 3. koniec toku: posledné obrazy, po ich zapísaní Koniec
            if std::mem::take(&mut koniec_toku) {
                dek.koniec(&mut vystupy);
                ohlasit_koniec = true;
                continue;
            }
        }
        // 4. čakanie na správu (paket, vrátená pamäť, posun) – bez slučky naprázdno
        let Ok((g, sprava)) = rx.recv() else { return };
        match sprava {
            Sprava::Stop => return,
            Sprava::Pamat(p) => zasoba.vrat(p),
            Sprava::Reset => {
                generacia = g;
                dek.reset();
                vystupy.clear();
                pakety.clear();
                koniec_toku = false;
                ohlasit_koniec = false;
            }
            Sprava::Nereferencne(a) => {
                nereferencne = a;
                nastavene = a;
                dek.preskakuj_nereferencne(a);
            }
            Sprava::LenKlucove(a) => dek.len_klucove(a),
            Sprava::Statistika => {
                if !posli(generacia, Odpoved::Statistika(dek.statistika())) {
                    return;
                }
            }
            // pakety a koniec staršej generácie (poslané pred posunom) sa zahodia
            _ if g != generacia => {}
            Sprava::Paket { data, id, prerusenie, pred_cielom } => {
                pakety.push_back((data, id, prerusenie, pred_cielom))
            }
            Sprava::KoniecToku => koniec_toku = true,
        }
    }
}

// ---------------------------------------------------------------------------------------------- dekodér

/// Softvérový dekodér HEVC alebo H.264 ([`Kodek`]) vo vlastnom vlákne za rozhraním [`DekoderVidea`].
pub struct SoftverovyDekoder {
    kodek: Kodek,
    vlakien: usize,
    tx: Sender<(u64, Sprava)>,
    rx: Receiver<(u64, Odpoved)>,
    vlakno: Option<std::thread::JoinHandle<()>>,
    generacia: u64,
    v_rade: usize,
    koniec_poslany: bool,
    koniec_prijaty: bool,
    /// vlákno dekodéra skončilo (panika) – nič viac nepríde
    skoncilo: bool,
    hotove: VecDeque<SnimkaDekodera>,
    chyby: VecDeque<String>,
    /// cieľ presného posunu (čas zobrazenia, ns) – pakety pred ním bez obrazov bez odkazov
    ciel_posunu: Option<i64>,
    // chladný systém
    teplota: fn() -> Option<f64>,
    chlad: Chlad,
    nestiha: Nestiha,
    uroven: Uroven,
    nereferencne: bool,
    len_klucove: bool,
    meranie_teploty: Option<Instant>,
    posledna_teplota: Option<f64>,
    vynechanych: u64,
    // štatistika
    start: Instant,
    hlasenie: Instant,
    dekodovanych: u64,
    pri_hlaseni: u64,
    ziada_statistiku: bool,
    stat: StatDekodera,
}

impl std::fmt::Debug for SoftverovyDekoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoftverovyDekoder")
            .field("kodek", &self.kodek)
            .field("vlakien", &self.vlakien)
            .field("generacia", &self.generacia)
            .field("v_rade", &self.v_rade)
            .field("uroven", &self.uroven)
            .finish_non_exhaustive()
    }
}

impl SoftverovyDekoder {
    /// Dekodér pre tok `tok` s počtom vlákien podľa jadier ([`Kodek::vlakien`]); chyba = kodek softvér nevie.
    pub fn otvor(tok: TokVidea) -> Result<SoftverovyDekoder, String> {
        let kodek =
            Kodek::z_toku(tok).ok_or_else(|| format!("kodek {tok:?} softvérový dekodér LÝRY nevie"))?;
        SoftverovyDekoder::novy(kodek, kodek.vlakien())
    }

    /// Spustí vlákno dekodéra `kodek` s `vlakien` vláknami dekódovania; chlad podľa teploty čipu a modelu dosky.
    pub fn novy(kodek: Kodek, vlakien: usize) -> Result<SoftverovyDekoder, String> {
        let model = std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
        SoftverovyDekoder::s_chladom(
            kodek,
            vlakien,
            teplota_cipu,
            Chlad::pre_model(model.trim_end_matches('\0')),
        )
    }

    /// Ako [`SoftverovyDekoder::novy`] s vlastným zdrojom teploty a profilom (skúšky).
    pub fn s_chladom(
        kodek: Kodek,
        vlakien: usize,
        teplota: fn() -> Option<f64>,
        chlad: Chlad,
    ) -> Result<SoftverovyDekoder, String> {
        let vlakien = vlakien.max(1);
        let (tx, rx_vlakna) = mpsc::channel::<(u64, Sprava)>();
        let (tx_vlakna, rx) = mpsc::channel::<(u64, Odpoved)>();
        let spat = tx.clone();
        let vlakno = std::thread::Builder::new()
            .name(kodek.meno().into())
            .spawn(move || vlakno_dekodera(Dek::novy(kodek, vlakien), rx_vlakna, tx_vlakna, spat))
            .map_err(|e| format!("vlákno dekodéra {}: {e}", kodek.meno()))?;
        let teraz = Instant::now();
        Ok(SoftverovyDekoder {
            kodek,
            vlakien,
            tx,
            rx,
            vlakno: Some(vlakno),
            generacia: 0,
            v_rade: 0,
            koniec_poslany: false,
            koniec_prijaty: false,
            skoncilo: false,
            hotove: VecDeque::new(),
            chyby: VecDeque::new(),
            ciel_posunu: None,
            teplota,
            chlad,
            nestiha: Nestiha::nova(teraz),
            uroven: Uroven::Plna,
            nereferencne: false,
            len_klucove: false,
            meranie_teploty: None,
            posledna_teplota: None,
            vynechanych: 0,
            start: teraz,
            hlasenie: teraz,
            dekodovanych: 0,
            pri_hlaseni: 0,
            ziada_statistiku: false,
            stat: StatDekodera::default(),
        })
    }

    pub fn kodek(&self) -> Kodek {
        self.kodek
    }

    /// Aktuálny stupeň chladu.
    pub fn uroven(&self) -> Uroven {
        self.uroven
    }

    /// Koľkokrát dekodér nestíhal (prehrávač vynechával snímky).
    pub fn nestiha(&self) -> u32 {
        self.nestiha.pocet
    }

    fn posli_spravu(&mut self, s: Sprava) -> bool {
        if self.tx.send((self.generacia, s)).is_err() {
            self.skoncilo = true;
        }
        !self.skoncilo
    }

    /// Odpovede vlákna (bez čakania).
    fn spracuj_odpovede(&mut self) {
        loop {
            match self.rx.try_recv() {
                // štatistika patrí celému filmu – aj odpoveď na žiadosť spred posunu (H102: inak by
                // `ziada_statistiku` ostalo do konca filmu a priebežné riadky ani nové chyby by už neprišli)
                Ok((_, Odpoved::Statistika(s))) => self.statistika(s),
                // staršia generácia (pred posunom) – snímka zanikne a pamäť sa vráti sama
                Ok((g, _)) if g != self.generacia => {}
                Ok((_, Odpoved::Spracovany)) => self.v_rade = self.v_rade.saturating_sub(1),
                Ok((_, Odpoved::Snimka { snimka, id })) => {
                    self.dekodovanych += 1;
                    // obraz bez značky paketu (nemal by byť) sa nezobrazí
                    if let Some(id) = id {
                        self.hotove.push_back(SnimkaDekodera { id, obraz: Some(snimka) });
                    }
                }
                Ok((_, Odpoved::Koniec)) => self.koniec_prijaty = true,
                Ok((_, Odpoved::Chyba(e))) => self.chyby.push_back(format!("{}: {e}", self.kodek.meno())),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    if !self.skoncilo {
                        self.skoncilo = true;
                        self.chyby.push_back(format!("vlákno dekodéra {} skončilo", self.kodek.meno()));
                    }
                    return;
                }
            }
        }
    }

    /// Priebežná štatistika z vlákna: nové chyby dekodéra (film hrá ďalej) a riadok záznamu.
    fn statistika(&mut self, s: StatDekodera) {
        self.ziada_statistiku = false;
        if s.chyb > self.stat.chyb {
            na_vystup(
                UrovenZaznamu::Varovanie,
                "vd",
                &format!(
                    "{}: chyby dekodéra +{} (spolu {}), posledná: {}",
                    self.kodek.meno(),
                    s.chyb - self.stat.chyb,
                    s.chyb,
                    s.posledna_chyba.as_deref().unwrap_or("-")
                ),
            );
        }
        let cas = self.hlasenie.elapsed().as_secs_f64().max(1e-3);
        let obr_s = self.dekodovanych.saturating_sub(self.pri_hlaseni) as f64 / cas;
        self.pri_hlaseni = self.dekodovanych;
        self.hlasenie = Instant::now();
        na_vystup(
            UrovenZaznamu::Info,
            "vd",
            &format!(
                "{} obr/s={obr_s:.1} vynechanych={} teplota={} uroven={} dekodovanych={} {} nestiha={}",
                self.kodek.meno(),
                self.vynechanych,
                self.posledna_teplota.map_or("?".into(), |t| format!("{t:.1}")),
                self.uroven.meno(),
                self.dekodovanych,
                s.pocty(self.kodek),
                self.nestiha.pocet
            ),
        );
        self.stat = s;
    }

    /// Chladný systém a nestíhanie: teplota raz za sekundu → stupeň → dekodér B.
    fn chlad(&mut self) {
        let teraz = Instant::now();
        if self.meranie_teploty.is_some_and(|t| teraz.saturating_duration_since(t) < MERANIE_TEPLOTY) {
            return;
        }
        self.meranie_teploty = Some(teraz);
        self.posledna_teplota = (self.teplota)();
        let tepelna = self.chlad.krok(self.posledna_teplota, self.start.elapsed().as_secs_f64());
        let uroven =
            if self.nestiha.aktivne(teraz) { tepelna.max(Uroven::BezNereferencnych) } else { tepelna };
        if uroven != self.uroven {
            na_vystup(
                UrovenZaznamu::Varovanie,
                "vd",
                &format!(
                    "{}: chlad uroven={} (teplota={}, nestiha={})",
                    self.kodek.meno(),
                    uroven.meno(),
                    self.posledna_teplota.map_or("?".into(), |t| format!("{t:.1}")),
                    self.nestiha.pocet
                ),
            );
            self.uroven = uroven;
        }
        let chce = uroven >= Uroven::BezNereferencnych;
        if chce != self.nereferencne && self.posli_spravu(Sprava::Nereferencne(chce)) {
            self.nereferencne = chce;
        }
        // najvyšší stupeň – len kľúčové obrazy; po návrate dekodér počká na ďalší kľúčový obraz
        let kluc = uroven == Uroven::LenKlucove;
        if kluc != self.len_klucove && self.posli_spravu(Sprava::LenKlucove(kluc)) {
            self.len_klucove = kluc;
        }
        if self.hlasenie.elapsed() >= HLASENIE
            && !self.ziada_statistiku
            && self.posli_spravu(Sprava::Statistika)
        {
            self.ziada_statistiku = true;
        }
    }
}

impl DekoderVidea for SoftverovyDekoder {
    fn popis(&self) -> String {
        format!("{} vlakien={}", self.kodek.meno(), self.vlakien)
    }

    fn posli(&mut self, p: &PaketVidea) -> Result<bool, String> {
        if self.skoncilo {
            return Err(format!("vlákno dekodéra {} skončilo", self.kodek.meno()));
        }
        if self.v_rade >= PAKETOV_V_RADE || self.koniec_poslany {
            return Ok(false);
        }
        // pred cieľom presného posunu (obrazy B mimo poradia – podľa času každého paketu); cieľ platí, kým časy
        // neprejdú 2 s za neho (dlhšie, než obrazy B v poradí dekódovania zaostávajú)
        let pred_cielom = match (self.ciel_posunu, p.pts_ns) {
            (Some(c), Some(t)) if t < c => true,
            (Some(c), Some(t)) if t > c.saturating_add(CIEL_PLATI_NS) => {
                self.ciel_posunu = None;
                false
            }
            _ => false,
        };
        let s = Sprava::Paket { data: p.data.clone(), id: p.id, prerusenie: p.prerusenie, pred_cielom };
        if !self.posli_spravu(s) {
            return Err(format!("vlákno dekodéra {} skončilo", self.kodek.meno()));
        }
        self.v_rade += 1;
        Ok(true)
    }

    fn prijmi(&mut self, najviac: usize) -> Result<Vec<SnimkaDekodera>, String> {
        self.spracuj_odpovede();
        self.chlad();
        if let Some(e) = self.chyby.pop_front() {
            return Err(e);
        }
        let n = najviac.min(self.hotove.len());
        Ok(self.hotove.drain(..n).collect())
    }

    fn koniec_toku(&mut self) {
        if !self.koniec_poslany && self.posli_spravu(Sprava::KoniecToku) {
            self.koniec_poslany = true;
        }
    }

    fn vycerpany(&self) -> bool {
        (self.koniec_prijaty || self.skoncilo) && self.hotove.is_empty()
    }

    fn vyprazdni(&mut self) {
        self.ciel_posunu = None;
        self.generacia += 1;
        self.v_rade = 0;
        self.koniec_poslany = false;
        self.koniec_prijaty = false;
        self.hotove.clear();
        self.nestiha.posun(Instant::now());
        self.posli_spravu(Sprava::Reset);
    }

    fn ma_obraz(&self) -> bool {
        true
    }

    fn ciel_posunu(&mut self, ciel_ns: Option<i64>) {
        self.ciel_posunu = ciel_ns;
    }

    fn vynechane(&mut self, spolu: u64) {
        self.vynechanych = spolu;
        self.nestiha.vynechane(spolu, Instant::now());
    }
}

impl Drop for SoftverovyDekoder {
    fn drop(&mut self) {
        let _ = self.tx.send((self.generacia, Sprava::Stop));
        if let Some(v) = self.vlakno.take() {
            let _ = v.join();
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_hevc::odtlacok::{Md5, hex};

    /// Malé toky B (`h264-dekoder/skusky`, x264 – výstup B overil FFmpeg): Baseline, Main s B a váhami, High,
    /// CABAC, otvorená skupina obrazov (viac vstupných bodov), MBAFF.
    const MINI_H264: [(&str, &[u8]); 9] = [
        ("mini_i", include_bytes!("../../../h264-dekoder/skusky/mini_i.264")),
        ("mini_p", include_bytes!("../../../h264-dekoder/skusky/mini_p.264")),
        ("mini_d", include_bytes!("../../../h264-dekoder/skusky/mini_d.264")),
        ("mini_b", include_bytes!("../../../h264-dekoder/skusky/mini_b.264")),
        ("mini_h", include_bytes!("../../../h264-dekoder/skusky/mini_h.264")),
        ("mini_c", include_bytes!("../../../h264-dekoder/skusky/mini_c.264")),
        ("mini_o", include_bytes!("../../../h264-dekoder/skusky/mini_o.264")),
        ("mini_m", include_bytes!("../../../h264-dekoder/skusky/mini_m.264")),
        ("mini_mb", include_bytes!("../../../h264-dekoder/skusky/mini_mb.264")),
    ];

    fn mini(meno: &str) -> &'static [u8] {
        MINI_H264.iter().find(|(m, _)| *m == meno).map(|(_, t)| *t).unwrap()
    }

    /// Typ jednotky NAL a prvý bit/bajt za hlavičkou (rez: začiatok obrazu?).
    fn zaciatok_obrazu(kodek: Kodek, nal: &[u8]) -> Option<bool> {
        match kodek {
            Kodek::H264 => {
                let t = nal.first()? & 0x1F;
                // first_mb_in_slice = 0 ⇔ ue(v) začína bitom 1
                matches!(t, 1 | 5).then(|| nal.get(1).is_some_and(|b| b & 0x80 != 0))
            }
            Kodek::Hevc => {
                let t = (nal.first()? >> 1) & 0x3F;
                (t <= 31).then(|| nal.get(2).is_some_and(|b| b & 0x80 != 0))
            }
        }
    }

    /// Jednotka NAL, ktorá otvára prístupovú jednotku pred rezom (sady parametrov, oddeľovač, SEI).
    fn pred_rezom(kodek: Kodek, nal: &[u8]) -> bool {
        match kodek {
            Kodek::H264 => matches!(nal.first().map(|b| b & 0x1F), Some(6..=9)),
            Kodek::Hevc => matches!(nal.first().map(|b| (b >> 1) & 0x3F), Some(32..=35 | 39)),
        }
    }

    /// Kľúčový obraz (vstupný bod): H.264 IDR alebo rez I (slice_type 2 alebo 7), HEVC IRAP.
    fn klucovy(kodek: Kodek, nal: &[u8]) -> bool {
        match kodek {
            Kodek::H264 => {
                let t = nal[0] & 0x1F;
                if t == 5 {
                    return true;
                }
                // ue(v) first_mb_in_slice (= 0, bit 1), potom ue(v) slice_type
                let mut bity = nal[1..].iter().flat_map(|b| (0..8).rev().map(move |i| (b >> i) & 1)).skip(1);
                let mut nul = 0;
                while bity.next() == Some(0) {
                    nul += 1;
                }
                let v = (0..nul).fold(0u32, |a, _| (a << 1) | u32::from(bity.next().unwrap_or(0)));
                matches!((1u32 << nul) - 1 + v, 2 | 7)
            }
            Kodek::Hevc => (16..=23).contains(&((nal[0] >> 1) & 0x3F)),
        }
    }

    /// Elementárny tok Annex B → pakety po prístupových jednotkách (ako R5a), značky od 1, čas = poradie dekódovania.
    fn pakety(kodek: Kodek, tok: &[u8]) -> Vec<(PaketVidea, bool)> {
        let tok_videa = match kodek {
            Kodek::Hevc => TokVidea::Hevc,
            Kodek::H264 => TokVidea::H264,
        };
        let mut v: Vec<(PaketVidea, bool)> = Vec::new();
        let mut ma_rez = false;
        for nal in orchidea_hevc::jednotky_annex_b(tok) {
            let novy_obraz = zaciatok_obrazu(kodek, nal) == Some(true);
            if v.is_empty() || (ma_rez && (novy_obraz || pred_rezom(kodek, nal))) {
                let id = v.len() as u64 + 1;
                let p = PaketVidea {
                    tok: tok_videa,
                    data: Vec::new(),
                    id,
                    pts_ns: Some(id as i64 * 40_000_000),
                    trvanie_ns: Some(40_000_000),
                    klucovy: false,
                    parametre: false,
                    prerusenie: false,
                };
                v.push((p, false));
                ma_rez = false;
            }
            let (p, kluc) = v.last_mut().unwrap();
            if zaciatok_obrazu(kodek, nal).is_some() {
                if !ma_rez && klucovy(kodek, nal) {
                    *kluc = true;
                    p.klucovy = true;
                }
                ma_rez = true;
            }
            p.data.extend_from_slice(&orchidea_media::r5::STARTOVACI_KOD);
            p.data.extend_from_slice(nal);
        }
        v
    }

    /// MD5 orezanej snímky NV12 (riadky jasu a farby bez výplne kroku).
    fn md5_nv12(y: &[u8], ky: usize, uv: &[u8], kuv: usize, (w, h): (u32, u32)) -> String {
        let (w, h) = (w as usize, h as usize);
        let wc = w.div_ceil(2) * 2;
        let mut m = Md5::novy();
        for j in 0..h {
            m.pridaj(&y[j * ky..][..w]);
        }
        for j in 0..h.div_ceil(2) {
            m.pridaj(&uv[j * kuv..][..wc]);
        }
        hex(&m.vysledok())
    }

    /// (značka paketu, rozmer, MD5) snímky z dekodéra.
    type Zaznam = (u64, (u32, u32), String);

    fn zaznam(s: &SnimkaDekodera) -> Zaznam {
        let o = s.obraz.as_ref().expect("softvérový dekodér má obraz");
        let md5 = o.pouzi(|n| md5_nv12(n.jas, n.krok_jas, n.farba, n.krok_farba, (n.sirka, n.vyska)));
        (s.id, (o.sirka, o.vyska), md5)
    }

    /// Referencia: ten istý dekodér B volaný priamo (jedno vlákno, bez vlákna prehrávača) – obrazy v poradí
    /// zobrazenia, zápis NV12 s krokom = šírka.
    fn referencia(kodek: Kodek, pakety: &[(PaketVidea, bool)]) -> Vec<Zaznam> {
        let mut obrazy = VecDeque::new();
        let mut d = Dek::novy(kodek, 1);
        for (p, _) in pakety {
            for nal in orchidea_hevc::jednotky_annex_b(&p.data) {
                d.nal_s_id(nal, p.id, &mut obrazy);
            }
        }
        d.koniec(&mut obrazy);
        assert_eq!(d.statistika().chyb, 0, "B: {:?}", d.statistika());
        obrazy
            .iter()
            .map(|o| {
                let r = o.rozmer();
                let k = (r.0 as usize).div_ceil(2) * 2;
                let mut y = vec![0u8; k * r.1 as usize];
                let mut uv = vec![0u8; k * (r.1 as usize).div_ceil(2)];
                o.zapis_nv12(&mut y, k, &mut uv, k).unwrap();
                (o.id_paketu().unwrap(), r, md5_nv12(&y, k, &uv, k, r))
            })
            .collect()
    }

    fn bez_teploty() -> Option<f64> {
        None
    }

    fn horuca() -> Option<f64> {
        Some(69.5)
    }

    fn dekoder(kodek: Kodek, vlakien: usize) -> SoftverovyDekoder {
        SoftverovyDekoder::s_chladom(kodek, vlakien, bez_teploty, Chlad::pre_model("")).unwrap()
    }

    /// Ako prehrávač: pakety, kým ich dekodér prijme (`Ok(false)` = plný front, skúsiť neskôr), snímky prijať;
    /// koniec toku, kým nie je vyčerpaný. Vráti snímky a koľkokrát bol front plný.
    fn prehraj(d: &mut SoftverovyDekoder, pakety: &[(PaketVidea, bool)]) -> (Vec<Zaznam>, usize) {
        let (mut v, mut plny, mut i) = (Vec::new(), 0, 0);
        let start = Instant::now();
        loop {
            assert!(start.elapsed() < Duration::from_secs(120), "dekodér neodpovedá");
            while let Some((p, _)) = pakety.get(i) {
                if d.posli(p).expect("posli bez chyby") {
                    i += 1;
                } else {
                    plny += 1;
                    break;
                }
            }
            if i == pakety.len() {
                assert!(!d.vycerpany() || v.is_empty() && pakety.is_empty());
                d.koniec_toku();
            }
            v.extend(d.prijmi(usize::MAX).expect("prijmi bez chyby").iter().map(zaznam));
            if d.vycerpany() {
                return (v, plny);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Je `a` podmnožina `b` v tom istom poradí?
    fn podmnozina(a: &[Zaznam], b: &[Zaznam]) -> bool {
        let mut zvysok = b.iter();
        a.iter().all(|x| zvysok.any(|y| y == x))
    }

    /// H98: softvérový dekodér H.264 za rozhraním prehrávača = dekodér B volaný priamo (MD5 každej snímky, rozmer,
    /// značka paketu, poradie zobrazenia) – vo vláknach podľa jadier aj v jednom; koniec toku vydá všetky snímky.
    #[test]
    fn h98_h264_mini_ako_b() {
        let n = Kodek::H264.vlakien();
        let mut plny = 0;
        for (meno, tok) in MINI_H264 {
            let p = pakety(Kodek::H264, tok);
            let r = referencia(Kodek::H264, &p);
            assert!(!r.is_empty(), "{meno}");
            let mut d = dekoder(Kodek::H264, n);
            assert_eq!(d.popis(), format!("sw-h264 vlakien={n}"));
            assert!(d.ma_obraz() && !d.vycerpany());
            let (v, f) = prehraj(&mut d, &p);
            assert_eq!(v, r, "{meno}: {n} vlákien");
            plny += f;
            let (v1, _) = prehraj(&mut dekoder(Kodek::H264, 1), &p);
            assert_eq!(v1, r, "{meno}: 1 vlákno");
            // poradie času zobrazenia: čas paketu, ktorý obraz začal, pri obrazoch B nie je stúpajúci – stúpa však
            // poradie zobrazenia B (= referencia) a každá značka je raz
            let mut id: Vec<u64> = v.iter().map(|x| x.0).collect();
            id.sort_unstable();
            id.dedup();
            assert_eq!(id.len(), v.len(), "{meno}: každá snímka raz");
        }
        assert!(plny > 0, "plný front (Ok(false)) aspoň raz");
    }

    /// H98: plný front nie je chyba – `posli` vráti `Ok(false)` po [`PAKETOV_V_RADE`] paketoch; dekodér, ktorého
    /// snímky prehrávač drží (celá zásoba pamäte je u neho), len čaká bez chyby; po vrátení vydá všetko a poradie
    /// ostáva.
    #[test]
    fn h98_plny_front_bez_chyby() {
        // 3 × mini_b (každý začína IDR) = 21 obrazov > zásoba 12 snímok
        let tok = [mini("mini_b"), mini("mini_b"), mini("mini_b")].concat();
        let p = pakety(Kodek::H264, &tok);
        let r = referencia(Kodek::H264, &p);
        assert!(r.len() > NAJVIAC_SNIMOK, "{}", r.len());
        let mut d = dekoder(Kodek::H264, 2);
        let mut poslanych = 0;
        while d.posli(&p[poslanych].0).unwrap() {
            poslanych += 1;
        }
        assert_eq!(poslanych, PAKETOV_V_RADE);
        assert!(!d.posli(&p[poslanych].0).unwrap(), "stále plný");
        // snímky sa držia (ako prehrávač, ktorý ich ešte nezobrazil) – dekodér sa zastaví na zásobe
        let mut drzane = Vec::new();
        let mut i = poslanych;
        let mut posledna_zmena = Instant::now();
        while posledna_zmena.elapsed() < Duration::from_millis(300) {
            while i < p.len() && d.posli(&p[i].0).unwrap() {
                i += 1;
            }
            if i == p.len() {
                d.koniec_toku();
            }
            let n = d.prijmi(usize::MAX).unwrap();
            if !n.is_empty() {
                posledna_zmena = Instant::now();
            }
            drzane.extend(n);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(drzane.len(), NAJVIAC_SNIMOK, "dekodér čaká na pamäť");
        assert!(!d.vycerpany());
        let v: Vec<Zaznam> = drzane.iter().map(zaznam).collect();
        // prehrávač snímky pustí – pamäť sa vráti a dekodér pokračuje
        drop(drzane);
        let (zvysok, _) = prehraj(&mut d, &p[i..]);
        assert_eq!([v, zvysok].concat(), r);
    }

    /// H98: posun uprostred toku – po `vyprazdni` sa zahodia rozpracované obrazy a ďalšia snímka je až z
    /// kľúčového obrazu (vstupného bodu) za miestom posunu; ďalej bitovo ako referencia.
    #[test]
    fn h98_posun_od_klucoveho_obrazu() {
        let p = pakety(Kodek::H264, mini("mini_o"));
        let r = referencia(Kodek::H264, &p);
        let kluce: Vec<u64> = p.iter().filter(|(_, k)| *k).map(|(p, _)| p.id).collect();
        assert!(kluce.len() >= 3, "mini_o má viac vstupných bodov: {kluce:?}");
        let mut d = dekoder(Kodek::H264, 2);
        // prvá polovica, nejaké snímky
        let polovica = p.len() / 2;
        let mut i = 0;
        let mut pred = Vec::new();
        let start = Instant::now();
        while pred.is_empty() || i < polovica {
            assert!(start.elapsed() < Duration::from_secs(60));
            while i < polovica && d.posli(&p[i].0).unwrap() {
                i += 1;
            }
            pred.extend(d.prijmi(usize::MAX).unwrap().iter().map(zaznam));
            std::thread::sleep(Duration::from_millis(1));
        }
        // posun: na paket za prvým kľúčovým obrazom (nie kľúčový) – prvý paket s prerušením
        d.vyprazdni();
        assert!(!d.vycerpany());
        let od = kluce[0] as usize; // index paketu za prvým kľúčovým (id = index + 1)
        assert!(!p[od].1);
        let mut zvysok: Vec<(PaketVidea, bool)> = p[od..].to_vec();
        zvysok[0].0.prerusenie = true;
        let (po, _) = prehraj(&mut d, &zvysok);
        let prvy_kluc = *kluce.iter().find(|&&k| k > od as u64).unwrap();
        assert!(!po.is_empty());
        assert!(po.iter().all(|x| x.0 >= prvy_kluc), "po posune len od kľúčového obrazu {prvy_kluc}: {po:?}");
        assert_eq!(po[0].0, prvy_kluc, "prvá snímka po posune je kľúčový obraz");
        assert!(podmnozina(&po, &r), "po posune bitovo ako B a v poradí");
        let od_kluca = r.iter().position(|x| x.0 == prvy_kluc).unwrap();
        assert!(po.len() + 2 >= r.len() - od_kluca, "po kľúčovom obraze (okrem vedúcich) všetky");
    }

    /// H98: presný posun – od kľúčového obrazu po cieľ sa nedekódujú obrazy bez odkazov (jadro by ich zahodilo);
    /// všetky ostatné snímky (aj tie pred cieľom, ktoré sú referenciou) bitovo ako B a v poradí.
    #[test]
    fn h98_presny_posun_bez_nereferencnych_pred_cielom() {
        let tok = [mini("mini_b"), mini("mini_b"), mini("mini_b")].concat();
        let mut p = pakety(Kodek::H264, &tok);
        let r = referencia(Kodek::H264, &p);
        // časy zobrazenia podľa poradia zobrazenia B (ako z kontajnera)
        for (k, x) in r.iter().enumerate() {
            p[(x.0 - 1) as usize].0.pts_ns = Some(k as i64 * 40_000_000);
        }
        let pts = |id: u64| p[(id - 1) as usize].0.pts_ns.unwrap();
        let nereferencny = |id: u64| {
            orchidea_hevc::jednotky_annex_b(&p[(id - 1) as usize].0.data)
                .into_iter()
                .find(|n| matches!(n[0] & 0x1F, 1 | 5))
                .is_some_and(|n| n[0] & 0x60 == 0)
        };
        let kluce: Vec<u64> = p.iter().filter(|(_, k)| *k).map(|(p, _)| p.id).collect();
        assert_eq!(kluce.len(), 3);
        // posun do druhej kópie: od jej IDR, cieľ = posledná snímka druhej kópie v poradí zobrazenia
        let druha: Vec<&Zaznam> = r.iter().filter(|x| x.0 >= kluce[1] && x.0 < kluce[2]).collect();
        let ciel = pts(druha.last().unwrap().0);
        let mut d = dekoder(Kodek::H264, 2);
        d.vyprazdni();
        d.ciel_posunu(Some(ciel));
        let mut zvysok: Vec<(PaketVidea, bool)> = p[(kluce[1] - 1) as usize..].to_vec();
        zvysok[0].0.prerusenie = true;
        let (v, _) = prehraj(&mut d, &zvysok);
        let od_kluca: Vec<Zaznam> = r.iter().filter(|x| x.0 >= kluce[1]).cloned().collect();
        let ocakavane: Vec<Zaznam> =
            od_kluca.iter().filter(|x| !(nereferencny(x.0) && pts(x.0) < ciel)).cloned().collect();
        assert!(ocakavane.len() < od_kluca.len(), "mini_b má obrazy bez odkazov");
        assert_eq!(v, ocakavane);
        // po cieli (tretia kópia) zase všetky – aj obrazy bez odkazov
        assert!(v.iter().any(|x| x.0 > kluce[2] && nereferencny(x.0)));
    }

    /// H98: najvyšší stupeň chladu (horúca doska) – len kľúčové obrazy, bitovo ako B; stupeň aj počty B.
    #[test]
    fn h98_horuca_doska_len_klucove() {
        let p = pakety(Kodek::H264, mini("mini_o"));
        let r = referencia(Kodek::H264, &p);
        let rpi3 = Chlad::pre_model("Raspberry Pi 3 Model B Plus Rev 1.3");
        let mut d = SoftverovyDekoder::s_chladom(Kodek::H264, 2, horuca, rpi3).unwrap();
        // prvé prijmi zmeria teplotu (pred prvým paketom)
        assert!(d.prijmi(1).unwrap().is_empty());
        assert_eq!(d.uroven(), Uroven::LenKlucove);
        let (v, _) = prehraj(&mut d, &p);
        let kluce: Vec<u64> = p.iter().filter(|(_, k)| *k).map(|(p, _)| p.id).collect();
        assert!(!v.is_empty());
        assert!(v.iter().all(|x| kluce.contains(&x.0)), "len kľúčové: {v:?}");
        assert!(podmnozina(&v, &r));
        assert!(v.len() < r.len());
    }

    #[test]
    fn h98_chlad_hore_hned_dole_pomaly() {
        let mut c = Chlad::pre_model("Raspberry Pi 3 Model B Plus Rev 1.3");
        assert_eq!(c.krok(None, 0.0), Uroven::Plna);
        assert_eq!(c.krok(Some(62.9), 1.0), Uroven::Plna);
        assert_eq!(c.krok(Some(63.0), 2.0), Uroven::BezNereferencnych);
        assert_eq!(c.krok(Some(68.0), 3.0), Uroven::LenKlucove, "hore hneď");
        assert_eq!(c.krok(Some(64.0), 5.0), Uroven::LenKlucove, "pod 65 °C až po 10 s");
        assert_eq!(c.krok(Some(64.9), 13.0), Uroven::BezNereferencnych);
        assert_eq!(c.krok(Some(59.0), 14.0), Uroven::BezNereferencnych, "na stupni aspoň 10 s");
        assert_eq!(c.krok(Some(60.5), 24.0), Uroven::BezNereferencnych, "hysteréza: pod 60 °C");
        assert_eq!(c.krok(Some(59.9), 25.0), Uroven::Plna);
        let mut x = Chlad::pre_model("X96 Max Plus");
        assert_eq!(x.krok(Some(58.0), 0.0), Uroven::BezNereferencnych);
        assert_eq!(x.krok(Some(63.0), 1.0), Uroven::LenKlucove);
        let mut p5 = Chlad::pre_model("Raspberry Pi 5 Model B Rev 1.0");
        assert_eq!(p5.krok(Some(67.9), 0.0), Uroven::Plna);
        assert_eq!(p5.krok(Some(73.0), 1.0), Uroven::LenKlucove);
    }

    #[test]
    fn h98_nestiha_podla_vynechanych() {
        let t0 = Instant::now();
        let s = |ms: u64| t0 + Duration::from_millis(ms);
        let mut n = Nestiha::nova(t0);
        n.vynechane(10, s(0));
        n.vynechane(13, s(1000));
        n.vynechane(13, s(2000));
        assert!(!n.aktivne(s(2000)), "3 vynechané za 2 s – ešte stíha");
        n.vynechane(17, s(3000));
        n.vynechane(17, s(4000));
        assert!(n.aktivne(s(4000)), "4 vynechané za 2 s – nestíha");
        assert_eq!(n.pocet, 1);
        assert!(n.aktivne(s(33_000)));
        assert!(!n.aktivne(s(34_001)), "po 30 s znova plná práca");
        // posun: vynechané okolo posunu sa nerátajú
        n.posun(s(40_000));
        n.vynechane(30, s(40_100));
        n.vynechane(31, s(42_200));
        assert!(!n.aktivne(s(42_200)));
        assert_eq!(n.pocet, 1);
    }

    /// Zásoba pamäte: najviac podľa rozpočtu, vrátená pamäť sa použije znova, iný rozmer = nová zásoba.
    #[test]
    fn h98_zasoba_pamate() {
        assert_eq!(snimok_zasoby(bajtov_nv12((1920, 1080))), 12);
        assert_eq!(snimok_zasoby(bajtov_nv12((3840, 2160))), 4);
        assert_eq!(bajtov_nv12((5, 3)), 6 * 3 + 6 * 2);
        let mut z = Zasoba { bajtov: 0, volne: Vec::new(), zivych: 0, najviac: 0 };
        let b = bajtov_nv12((64, 48));
        let kusy: Vec<_> = (0..12).map(|_| z.vezmi(b).unwrap()).collect();
        assert!(z.vezmi(b).is_none(), "zásoba je u prehrávača");
        let adresy: Vec<*const u8> = kusy.iter().map(|k| k.as_ptr()).collect();
        for k in kusy {
            z.vrat(k);
        }
        assert!(adresy.contains(&z.vezmi(b).unwrap().as_ptr()), "pamäť znova");
        assert_eq!(z.zivych, 12, "nič nové");
        assert!(z.vezmi(bajtov_nv12((32, 16))).is_some());
        assert_eq!((z.zivych, z.volne.len()), (1, 0), "iný rozmer – nová zásoba");
    }

    /// H102 (nález H100 bod 7): posun, kým vlákno odpovedá na žiadosť o štatistiku – odpoveď má ešte starú
    /// generáciu. Musí sa prijať aj tak: inak `ziada_statistiku` ostane do konca filmu a riadky `obr/s=` ani
    /// „chyby dekodéra +N“ už nepríde. Dve kolá – aj ďalšia žiadosť po prvej odpovedi odíde a vráti sa.
    #[test]
    fn h102_statistika_po_posune() {
        let mut d = dekoder(Kodek::H264, 1);
        for kolo in 0..2 {
            // čas na priebežný riadok aj na meranie teploty (chlad beží raz za sekundu)
            d.hlasenie = Instant::now().checked_sub(HLASENIE + Duration::from_millis(50)).unwrap();
            d.meranie_teploty = None;
            assert!(d.prijmi(1).unwrap().is_empty());
            assert!(d.ziada_statistiku, "kolo {kolo}: žiadosť o štatistiku odišla");
            // posun skôr, než prehrávač prečítal odpoveď vlákna
            d.vyprazdni();
            let start = Instant::now();
            while d.ziada_statistiku {
                assert!(
                    start.elapsed() < Duration::from_secs(5),
                    "kolo {kolo}: odpoveď na štatistiku sa po posune zahodila"
                );
                std::thread::sleep(Duration::from_millis(5));
                assert!(d.prijmi(1).unwrap().is_empty());
            }
            assert!(d.hlasenie.elapsed() < HLASENIE, "kolo {kolo}: priebežný riadok vyšiel");
        }
    }

    /// Toky z priečinka v premennej `prem` s príponou `pripona` (zoradené); `None` = premenná nie je.
    fn toky_z(prem: &str, pripona: &str) -> Option<Vec<std::path::PathBuf>> {
        let priecinok = std::env::var(prem).ok()?;
        let mut toky: Vec<_> = std::fs::read_dir(&priecinok)
            .unwrap()
            .flatten()
            .map(|z| z.path())
            .filter(|p| p.extension().is_some_and(|e| e == pripona))
            .collect();
        toky.sort();
        assert!(!toky.is_empty(), "žiadny tok .{pripona} v {priecinok}");
        Some(toky)
    }

    /// Každý tok cez cestu prehrávača = dekodér B priamo (MD5 každej snímky); riadok s rýchlosťou.
    fn toky_ako_b(kodek: Kodek, toky: Vec<std::path::PathBuf>) {
        let n = kodek.vlakien();
        for t in toky {
            let tok = std::fs::read(&t).unwrap();
            let meno = t.file_name().unwrap().to_string_lossy().into_owned();
            let p = pakety(kodek, &tok);
            let r = referencia(kodek, &p);
            let start = Instant::now();
            let (v, _) = prehraj(&mut dekoder(kodek, n), &p);
            let cas = start.elapsed().as_secs_f64();
            assert_eq!(v, r, "{meno}");
            println!(
                "H98_SW {} tok={meno} snimok={} rozmer={}x{} zhoda_b=ano vlakien={n} obr/s={:.1} (x86 – len \
                 informatívne)",
                kodek.meno(),
                v.len(),
                v[0].1.0,
                v[0].1.1,
                v.len() as f64 / cas
            );
        }
    }

    /// H98 (CI so skúšobnými médiami `nastroje/skusobne_media.sh`, `SKLENIK_HEVC_TOKY` – ako KLÍČ H50): HEVC za
    /// rozhraním prehrávača = dekodér B priamo; rýchlosť len informatívne (x86 ≠ RPi).
    #[test]
    #[ignore]
    fn h98_hevc_toky_ako_b() {
        if let Some(t) = toky_z("SKLENIK_HEVC_TOKY", "hevc") {
            toky_ako_b(Kodek::Hevc, t);
        }
    }

    /// H98: to isté pre toky x264 (`SKLENIK_H264_TOKY` – ako KLÍČ H61; bitovú zhodu B s FFmpeg overuje CI B).
    #[test]
    #[ignore]
    fn h98_h264_toky_ako_b() {
        if let Some(t) = toky_z("SKLENIK_H264_TOKY", "h264") {
            toky_ako_b(Kodek::H264, t);
        }
    }

    /// H98: výkon cesty prehrávača na jednom toku (`LYRA_SW_TOK` = súbor .hevc / .264, `LYRA_SW_VLAKIEN`) –
    /// snímky/s bez zobrazenia, len informatívne (x86 ≠ RPi).
    #[test]
    #[ignore]
    fn h98_vykon() {
        let Ok(cesta) = std::env::var("LYRA_SW_TOK") else { return };
        let kodek =
            if cesta.ends_with(".hevc") || cesta.ends_with(".265") { Kodek::Hevc } else { Kodek::H264 };
        let n = std::env::var("LYRA_SW_VLAKIEN").ok().and_then(|v| v.parse().ok()).unwrap_or(kodek.vlakien());
        let tok = std::fs::read(&cesta).unwrap();
        let p = pakety(kodek, &tok);
        for _ in 0..2 {
            // dekodér B priamo (bez vlákna prehrávača a zásoby): jednotky NAL → obraz → zápis NV12
            let start = Instant::now();
            let mut d = Dek::novy(kodek, n);
            let mut obrazy = VecDeque::new();
            let mut pamat = Vec::new();
            let mut zapis = |obrazy: &mut VecDeque<ObrazSw>| {
                while let Some(o) = obrazy.pop_front() {
                    let r = o.rozmer();
                    let k = (r.0 as usize).div_ceil(2) * 2;
                    pamat.resize(bajtov_nv12(r), 0);
                    let (y, uv) = pamat.split_at_mut(k * r.1 as usize);
                    o.zapis_nv12(y, k, uv, k).unwrap();
                }
            };
            let mut priamo = 0;
            for (pk, _) in &p {
                for nal in orchidea_hevc::jednotky_annex_b(&pk.data) {
                    d.nal_s_id(nal, pk.id, &mut obrazy);
                }
                priamo += obrazy.len();
                zapis(&mut obrazy);
            }
            d.koniec(&mut obrazy);
            priamo += obrazy.len();
            zapis(&mut obrazy);
            let cas_b = start.elapsed().as_secs_f64();
            let start = Instant::now();
            let (v, plny) = prehraj(&mut dekoder(kodek, n), &p);
            let cas = start.elapsed().as_secs_f64();
            assert_eq!(v.len(), priamo);
            println!(
                "H98_VYKON {} snimok={} rozmer={}x{} vlakien={n} obr/s={:.1} priamo_b_obr/s={:.1} plny_front={plny} \
                 (x86 – len informatívne)",
                kodek.meno(),
                v.len(),
                v[0].1.0,
                v[0].1.1,
                v.len() as f64 / cas,
                priamo as f64 / cas_b
            );
        }
        // stupne chladu (profil RPi 3: 64 °C bez obrazov bez odkazov, 69 °C len kľúčové) – čas na celý tok
        type ZdrojTeploty = fn() -> Option<f64>;
        let urovne: [(&str, ZdrojTeploty); 3] =
            [("plna", || None), ("bez_nereferencnych", || Some(64.0)), ("len_klucove", || Some(69.0))];
        let mut cas_plnej = None;
        for (meno, teplota) in urovne {
            let mut d = SoftverovyDekoder::s_chladom(
                kodek,
                n,
                teplota,
                Chlad::pre_model("Raspberry Pi 3 Model B Plus"),
            )
            .unwrap();
            assert!(d.prijmi(1).unwrap().is_empty());
            let start = Instant::now();
            let (v, _) = prehraj(&mut d, &p);
            let cas = start.elapsed().as_secs_f64();
            let plna = *cas_plnej.get_or_insert(cas);
            println!(
                "H98_CHLAD {} uroven={meno} snimok={} paketov={} cas_s={cas:.2} ({:.0} % času plnej práce – x86, len \
                 informatívne)",
                kodek.meno(),
                v.len(),
                p.len(),
                100.0 * cas / plna.max(1e-6)
            );
        }
    }
}

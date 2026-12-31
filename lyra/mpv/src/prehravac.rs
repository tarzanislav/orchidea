//! **Vlákno prehrávača** – jeden súbor nad jadrom prehrávania LÝRA (`orchidea_media::prehravanie`, R5d):
//! kontajner → pakety R5a → dekodér videa ([`crate::video::DekoderVidea`]) → výber snímky pri každom „obnovení“
//! → schránka snímok pre vykresľovanie aplikácie (render API) a vlastnosti (`time-pos`, `eof-reached` …) klientovi.
//!
//! Vlákno nikdy nečaká naprázdno (chladne): spí do ďalšieho kroku (perióda snímky videa, pri samotnom zvuku
//! 50 ms) alebo do žiadosti klienta; v pauze bez kroku úplne.
//!
//! **Zvuk (A7):** skutočný výstup ALSA (`lyra-zvuk`, Linux 64-bit – [`crate::zvuk`]) pre samotný zvuk aj pre
//! video: zariadenie sa dopĺňa v kroku prehrávača a jeho merania (R5c) idú do jadra – hodiny prehrávania idú podľa
//! zvuku a obraz za nimi (R5c/R306, ako KLÍČ). Čas jadra je vtedy monotónny čas systému (zdroj meraní), `speed`
//! ostáva 1× (bez prevzorkovania, R305). Bez výstupu (žiadna karta, `ao=null`, `aid=no`, `LYRA_ZVUK=virtualny`,
//! zvuk súboru nejde na výstup) ostáva doterajšia cesta: súbor s videom bez dekódovania zvuku s hodinami od prvej
//! snímky, samotný zvuk do virtuálneho zariadenia ([`VirtualnyZvuk`]), ktoré „hrá“ v reálnom čase a dáva jadru
//! merania – čas, posun aj koniec súboru sú tak správne, len bez zvuku.
//!
//! **Čas bez skutočného zvuku:** virtuálne hodiny ([`VirtualneHodiny`]) – monotónny čas systému × rýchlosť
//! (`speed`), v pauze stoja. Jadro prehrávania dostáva „obnovenia displeja“ v tomto čase, takže pauza aj rýchlosť
//! sú preň len iný čas.
//!
//! `time-pos` pri videu = čas zobrazenej snímky (ako mpv), pri zvuku = hodiny prehrávania.
//!
//! **Titulky** ([`crate::titulky`]): zvolenú stopu (`Ziadost::Titulky` od klienta) počíta každý krok v čase
//! `time-pos − sub-delay`; pakety stopy kontajnera odkladá jadro prehrávania. Výber stopy kontajnera počas
//! prehrávania urobí tichý posun na ten istý čas (pakety prečítané dopredu by inak chýbali).

use crate::hodnota::{Chyba, Hodnota, cas_z_textu};
use crate::klient::{DovodKonca, Klient, Udalost, Uroven};
use crate::titulky::{StavTitulkov, VyberTitulkov, vlastnosti_zmeny};
use crate::video::{DekoderVidea, PrazdnyDekoder, RozmerVidea, Snimka, SyntetickyDekoder, parametre_mapa};
use crate::zdroj::{self, StrazSiete, VolbySiete};
use crate::zvuk::{self, SkutocnyZvuk};
use orchidea_media::hdmi::CestaZvuku;
use orchidea_media::kontajner::Posun;
use orchidea_media::prehravanie::{Prehravanie, PrijatieSnimky, VolbyPrehravania};
use orchidea_media::r5::{FormatVzoriekHdmi, MeranieZvuku, Obnova, PaketVidea, SchopnostiHdmi, TokVidea};
use orchidea_media::stopa::{DruhStopy, Kodek, Stopa};
use sklenik_kreslenie::farby::Norma;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// Cieľ posunu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CielPosunu {
    /// Sekundy od začiatku (záporné = od konca).
    Cas(f64),
    Relativne(f64),
    Percenta(f64),
    RelativnePercenta(f64),
}

/// Žiadosť klienta prehrávaču.
#[derive(Debug)]
pub enum Ziadost {
    Nahraj {
        generacia: u64,
        id: i64,
        cesta: String,
        volby: Vec<(String, String)>,
    },
    Zastav {
        generacia: u64,
    },
    Pauza(bool),
    Posun {
        ciel: CielPosunu,
        presny: bool,
    },
    Rychlost(f64),
    /// Zmena `vid` počas prehrávania – nový dekodér od aktuálneho času.
    ZmenaStopy,
    /// Výber titulkov (`sid`, `secondary-sid`, `sub-add`) pre súbor generácie `generacia`.
    Titulky {
        generacia: u64,
        hlavne: VyberTitulkov,
        druhe: VyberTitulkov,
    },
    /// Prepočet titulkov (zmena `sub-delay` – aj v pauze).
    ObnovTitulky,
    Koniec,
}

pub(crate) fn spusti(k: Arc<Klient>, rx: Receiver<Ziadost>) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new().name("lyra-prehravac".into()).spawn(move || {
        let mut p = Prehravac { k, subor: None, pauza: false, rychlost: 1.0 };
        p.slucka(rx);
    })
}

/// Virtuálny čas prehrávania (ns): monotónny čas × rýchlosť, v pauze stojí.
#[derive(Debug)]
pub struct VirtualneHodiny {
    zaklad: Instant,
    zaklad_ns: i64,
    rychlost: f64,
    stoji: bool,
}

impl VirtualneHodiny {
    pub fn nove(stoji: bool, rychlost: f64) -> VirtualneHodiny {
        VirtualneHodiny { zaklad: Instant::now(), zaklad_ns: 1_000_000_000, rychlost, stoji }
    }

    pub fn teraz(&self) -> i64 {
        if self.stoji {
            return self.zaklad_ns;
        }
        self.zaklad_ns + (self.zaklad.elapsed().as_nanos() as f64 * self.rychlost) as i64
    }

    fn prestav(&mut self) {
        self.zaklad_ns = self.teraz();
        self.zaklad = Instant::now();
    }

    pub fn zastav(&mut self, stoji: bool) {
        self.prestav();
        self.stoji = stoji;
    }

    pub fn rychlost(&mut self, r: f64) {
        self.prestav();
        self.rychlost = r.clamp(0.01, 100.0);
    }
}

/// Virtuálne zvukové zariadenie (len hodiny): „hrá“ zapísané rámce v reálnom (virtuálnom) čase, buffer 0,5 s
/// dopĺňaný pri polovici (R306), merania po zápise (R5c).
#[derive(Debug)]
struct VirtualnyZvuk {
    frekvencia: u64,
    zapisanych: u64,
    zaciatok: Option<i64>,
    /// Čas prvého zapísaného bloku na osi média (po otvorení a po posune).
    pts0: Option<i64>,
}

impl VirtualnyZvuk {
    fn prehrane(&self, t: i64) -> u64 {
        self.zaciatok
            .map_or(0, |z| ((t - z).max(0) as u128 * self.frekvencia as u128 / 1_000_000_000) as u64)
            .min(self.zapisanych)
    }

    fn oneskorenie(&self, t: i64) -> u64 {
        self.zapisanych - self.prehrane(t)
    }

    /// Koniec zapísaných údajov na osi média (ns) – hodiny ho nesmú predbehnúť (neskorý krok na pomalom stroji).
    fn koniec_ns(&self) -> Option<i64> {
        self.pts0
            .map(|p| p + (self.zapisanych as u128 * 1_000_000_000 / self.frekvencia.max(1) as u128) as i64)
    }

    /// Doplní buffer z jadra prehrávania; vráti počet chybných blokov a čas prvého bloku (ak bol).
    fn dopln(&mut self, p: &mut Prehravanie, t: i64) -> (u32, Option<i64>) {
        let polovica = self.frekvencia / 4;
        let mut chyb = 0;
        let mut prvy = None;
        while self.oneskorenie(t) < polovica && chyb < 16 {
            match p.dalsi_zvuk() {
                Ok(Some(z)) => {
                    if self.zaciatok.is_none() {
                        prvy = z.pts_ns;
                        self.pts0 = z.pts_ns;
                    }
                    self.zaciatok.get_or_insert(t);
                    self.zapisanych += z.ramcov as u64;
                }
                Ok(None) => break,
                Err(_) => chyb += 1,
            }
        }
        if self.zaciatok.is_some() {
            p.meranie_zvuku(MeranieZvuku {
                odovzdanych_ramcov: self.zapisanych,
                oneskorenie_ramcov: self.oneskorenie(t),
                monotonny_ns: t,
            });
        }
        (chyb, prvy)
    }

    fn reset(&mut self) {
        self.zapisanych = 0;
        self.zaciatok = None;
        self.pts0 = None;
    }
}

/// Najviac snímok, ktoré prehrávač drží od dekodéra (čakajúce + zobrazená).
const NAJVIAC_DRZANYCH: usize = 10;
/// Krok pri samotnom zvuku (virtuálny čas).
const KROK_ZVUKU_NS: i64 = 50_000_000;

/// Otvorený súbor.
struct Subor {
    generacia: u64,
    id: i64,
    p: Prehravanie,
    dekoder: Option<Box<dyn DekoderVidea>>,
    zvuk: Option<VirtualnyZvuk>,
    /// Skutočný výstup zvuku (ALSA); vtedy `zvuk` je `None` a čas jadra je monotónny čas zariadenia.
    alsa: Option<SkutocnyZvuk>,
    /// Ovládač zvuku pauzu nevie: po pokračovaní posun na tento čas (s), ako KLÍČ (A8).
    posun_po_pauze: Option<f64>,
    hodiny: VirtualneHodiny,
    perioda_ns: i64,
    dalsi_krok: Instant,
    drzane: HashMap<u64, Option<Arc<Snimka>>>,
    casy: HashMap<u64, i64>,
    cakajuci: Option<PaketVidea>,
    koniec_toku: bool,
    zobrazena_pts: Option<i64>,
    posledna_zmena: i64,
    zobrazenych: i64,
    vynechanych: i64,
    /// Po načítaní a posune: čaká sa na prvú snímku (PLAYBACK_RESTART).
    caka_na_prvu: bool,
    ciel_s: f64,
    trvanie_s: Option<f64>,
    koniec_s: Option<f64>,
    fps: Option<f64>,
    eof: bool,
    video_nastavene: bool,
    chyb_videa: u64,
    /// Začiatok časovej osi súboru (ns): `time-pos` = čas − začiatok (ako mpv, `time-start` = 0). Kontajner ho
    /// zatiaľ neudáva (žiadosť D) – berie sa čas prvého paketu, ak je ≥ 1 s (MPEG-TS z FFmpeg začína na 1,4 s,
    /// živé prúdy na ľubovoľnom čase); menší sa považuje za oneskorenie B-snímok a ostáva 0.
    zaciatok_ns: i64,
    /// Začiatok už zistený (prvý paket videa alebo blok zvuku po otvorení – nie po posune).
    zaciatok_hotovy: bool,
    /// Kontajner bez snímkovej frekvencie (MP4, MPEG-TS): odhad z trvania alebo časov prvých paketov.
    odhad_pts: Vec<i64>,
    /// Stopy, zvolené video a zvuk, popis dekodéra (`track-list` po odhade frekvencie).
    stopy_suboru: (Vec<Stopa>, Option<usize>, Option<usize>, Option<String>),
    /// Hlavné a druhé titulky (`sid`, `secondary-sid`) a stopa kontajnera, ktorej pakety jadro odkladá.
    titulky: Option<StavTitulkov>,
    titulky2: Option<StavTitulkov>,
    stopa_titulkov: Option<usize>,
    _straz: Option<StrazSiete>,
}

impl std::fmt::Debug for Subor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Subor").field("id", &self.id).finish_non_exhaustive()
    }
}

impl Subor {
    /// Čas prehrávania (ns), v ktorom jadro dostáva obnovenia a merania: so skutočným zvukom monotónny čas systému
    /// (ten istý zdroj ako merania zariadenia – R5c), inak virtuálne hodiny (pauza a `speed`).
    fn teraz(&self) -> i64 {
        self.alsa.as_ref().map_or_else(|| self.hodiny.teraz(), SkutocnyZvuk::teraz)
    }

    fn potrebuje_krok(&self, pauza: bool) -> bool {
        (!pauza && !self.eof) || self.caka_na_prvu
    }

    fn perioda_skutocna(&self) -> Duration {
        Duration::from_nanos((self.perioda_ns as f64 / self.hodiny.rychlost.max(0.01)) as u64)
    }

    fn cas_s(&self) -> f64 {
        if self.caka_na_prvu {
            return self.ciel_s;
        }
        let ns = if self.dekoder.is_some() {
            self.zobrazena_pts
        } else {
            let cas = self.p.stav(self.teraz()).cas_ns;
            let koniec = match &self.alsa {
                Some(a) => a.koniec_ns(),
                None => self.zvuk.as_ref().and_then(VirtualnyZvuk::koniec_ns),
            };
            match (cas, koniec) {
                (Some(c), Some(k)) => Some(c.min(k)),
                (c, _) => c,
            }
        };
        // bez orezania na dĺžku – dĺžka z kontajnera môže byť kratšia ako zvuk (MPEG-TS: 2,86 s, zvuk do 3,03 s;
        // mpv tiež ukazuje čas za dĺžkou – zmerané 2. 12.)
        ns.map_or(self.ciel_s, |n| (n - self.zaciatok_ns).max(0) as f64 / 1e9)
    }
}

/// Schopnosti virtuálneho zvukového zariadenia (len hodiny): PCM 16/24 bitov, do 8 kanálov, bežné frekvencie.
fn virtualne_hdmi() -> SchopnostiHdmi {
    SchopnostiHdmi {
        formaty: vec![FormatVzoriekHdmi::S16Le],
        max_kanalov: 8,
        frekvencie: vec![32_000, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000],
        max_bitov: 24,
        priechod_ac3: false,
        priechod_eac3: false,
        oneskorenie_tv_ns: None,
    }
}

fn bez_zvuku() -> SchopnostiHdmi {
    SchopnostiHdmi {
        formaty: Vec::new(),
        max_kanalov: 0,
        frekvencie: Vec::new(),
        max_bitov: 0,
        ..Default::default()
    }
}

/// Záznam: `speed` ≠ 1 so skutočným zvukom – zvuk sa neprevzorkúva (R305), prehráva sa 1×.
fn rychlost_so_zvukom(r: f64) -> String {
    format!("rýchlosť {r} so skutočným zvukom zatiaľ nejde (bez prevzorkovania, R305) – prehráva sa 1×")
}

/// Meno kodeku ako v mpv (`track-list/N/codec`).
fn meno_kodeku(k: &Kodek) -> String {
    match k {
        Kodek::Pcm(p) => format!("pcm_s{}le", p.bitov),
        Kodek::Flac => "flac".into(),
        Kodek::Opus => "opus".into(),
        Kodek::MpegAudio { vrstva: 3 } => "mp3".into(),
        Kodek::MpegAudio { vrstva } => format!("mp{vrstva}"),
        Kodek::Ac3 => "ac3".into(),
        Kodek::Eac3 => "eac3".into(),
        Kodek::Aac => "aac".into(),
        Kodek::AacLatm => "aac_latm".into(),
        Kodek::Dts => "dts".into(),
        Kodek::TrueHd => "truehd".into(),
        Kodek::Vorbis => "vorbis".into(),
        Kodek::H264 => "h264".into(),
        Kodek::Hevc => "hevc".into(),
        Kodek::Av1 => "av1".into(),
        Kodek::Vp9 => "vp9".into(),
        Kodek::Vp8 => "vp8".into(),
        Kodek::Mpeg2Video => "mpeg2video".into(),
        Kodek::Mpeg4Cast2 => "mpeg4".into(),
        Kodek::Mjpeg => "mjpeg".into(),
        Kodek::Vc1 => "vc1".into(),
        Kodek::TextUtf8 => "subrip".into(),
        Kodek::Ass => "ass".into(),
        Kodek::Pgs => "hdmv_pgs_subtitle".into(),
        Kodek::VobSub => "dvd_subtitle".into(),
        Kodek::DvbTitulky => "dvb_subtitle".into(),
        Kodek::Neznamy(s) => s.to_ascii_lowercase(),
    }
}

fn kanaly(n: u8) -> String {
    match n {
        1 => "mono".into(),
        2 => "stereo".into(),
        3 => "2.1".into(),
        6 => "5.1".into(),
        8 => "7.1".into(),
        n => format!("{n}ch"),
    }
}

/// `track-list` (input.rst; typy podľa media_kit – inventár §3.3): id podľa druhu od 1.
fn zoznam_stop(
    stopy: &[Stopa],
    video: Option<usize>,
    zvuk: Option<usize>,
    popis_dekodera: Option<String>,
    odhad_fps: Option<f64>,
) -> Hodnota {
    let mut ids = [0i64; 3];
    let zvoleny_zvuk = zvuk.or_else(|| {
        let z: Vec<usize> = (0..stopy.len()).filter(|&i| stopy[i].druh == DruhStopy::Zvuk).collect();
        z.iter().copied().find(|&i| stopy[i].predvolena).or(z.first().copied())
    });
    let mut v = Vec::new();
    for (i, s) in stopy.iter().enumerate() {
        let (druh, k) = match s.druh {
            DruhStopy::Video => ("video", 0),
            DruhStopy::Zvuk => ("audio", 1),
            DruhStopy::Titulky => ("sub", 2),
            DruhStopy::Ine => continue,
        };
        ids[k] += 1;
        let zvolena = match k {
            0 => video == Some(i),
            1 => zvoleny_zvuk == Some(i),
            _ => false,
        };
        let mut m: Vec<(String, Hodnota)> = vec![
            ("id".into(), Hodnota::Cislo(ids[k])),
            ("type".into(), Hodnota::text(druh)),
            ("src-id".into(), Hodnota::Cislo(s.cislo as i64)),
            ("ff-index".into(), Hodnota::Cislo(i as i64)),
            ("codec".into(), Hodnota::text(meno_kodeku(&s.kodek))),
            ("default".into(), Hodnota::Priznak(s.predvolena)),
            ("forced".into(), Hodnota::Priznak(false)),
            ("external".into(), Hodnota::Priznak(false)),
            ("selected".into(), Hodnota::Priznak(zvolena)),
            ("image".into(), Hodnota::Priznak(false)),
            ("albumart".into(), Hodnota::Priznak(false)),
        ];
        if zvolena {
            m.push(("main-selection".into(), Hodnota::Cislo(0)));
        }
        if let Some(t) = &s.meno {
            m.push(("title".into(), Hodnota::text(t.clone())));
        }
        if let Some(j) = &s.jazyk {
            m.push(("lang".into(), Hodnota::text(j.clone())));
        }
        // snímková frekvencia z kontajnera, inak odhad z paketov (MP4, MPEG-TS) pre zvolené video
        let fps = s.video.and_then(|p| p.snimkova_frekvencia).map(|f| f.ako_f64());
        if let Some(f) = fps.or(odhad_fps.filter(|_| k == 0 && zvolena)) {
            m.push(("demux-fps".into(), Hodnota::Desatinne(f)));
        }
        if let Some(p) = s.video {
            m.push(("demux-w".into(), Hodnota::Cislo(p.sirka as i64)));
            m.push(("demux-h".into(), Hodnota::Cislo(p.vyska as i64)));
            if let (Some(dw), Some(dh)) = (p.zobrazena_sirka, p.zobrazena_vyska)
                && p.sirka > 0
                && dh > 0
            {
                m.push((
                    "demux-par".into(),
                    Hodnota::Desatinne((dw * p.vyska) as f64 / (dh * p.sirka) as f64),
                ));
            }
            if zvolena && let Some(d) = &popis_dekodera {
                m.push(("decoder-desc".into(), Hodnota::text(d.clone())));
            }
        }
        if let Some(z) = s.zvuk {
            m.push(("demux-channel-count".into(), Hodnota::Cislo(z.kanalov as i64)));
            m.push(("demux-channels".into(), Hodnota::text(kanaly(z.kanalov))));
            m.push(("demux-samplerate".into(), Hodnota::Cislo(z.frekvencia as i64)));
            m.push(("audio-channels".into(), Hodnota::Cislo(z.kanalov as i64)));
        }
        v.push(Hodnota::Mapa(m));
    }
    Hodnota::Pole(v)
}

/// Čas voľby `start`/`end`: sekundy, „+s“, „-s“ (od konca), „p%“; `None` = „none“ alebo neplatné.
fn cas_volby(t: &str, trvanie: Option<f64>) -> Option<f64> {
    let t = t.trim();
    if t.is_empty() || t == "none" {
        return None;
    }
    if let Some(p) = t.strip_suffix('%') {
        return Some(trvanie? * cas_z_textu(p)? / 100.0);
    }
    let x = cas_z_textu(t)?;
    if t.starts_with('-') { Some((trvanie? + x).max(0.0)) } else { Some(x) }
}

/// Snímková frekvencia z paketov, keď ju kontajner neudáva: trvanie paketu, inak najmenší kladný rozdiel časov
/// zobrazenia prvých 4 paketov (B-snímky prichádzajú mimo poradia); prichytí sa k typickej hodnote (23,976 …).
fn odhadni_fps(casy: &mut Vec<i64>, p: &PaketVidea) -> Option<f64> {
    let z_trvania =
        |t: i64| orchidea_media::cas::typicka_frekvencia(t).map(|z| z.ako_f64()).or(Some(1e9 / t as f64));
    if let Some(t) = p.trvanie_ns.filter(|&t| t > 1_000_000 && t < 1_000_000_000) {
        return z_trvania(t);
    }
    if let Some(t) = p.pts_ns {
        casy.push(t);
    }
    if casy.len() < 4 {
        return None;
    }
    let mut v = casy.clone();
    v.sort_unstable();
    let d = v.windows(2).map(|w| w[1] - w[0]).filter(|&d| d > 1_000_000).min()?;
    (d < 1_000_000_000).then(|| z_trvania(d)).flatten()
}

/// Zdroj dekodérov pre výber ([`vyber_dekoder`]): skutočný ([`SkutocneDekodery`] – V4L2 krabičky, vlastný softvér,
/// spánok vlákna) alebo v skúškach falošný V4L2 (krabička s kodekom aj bez, obsadené zariadenie) – H102.
trait ZdrojDekoderov {
    /// Vie hardvérový dekodér krabičky (V4L2) tok? `Err` = dôvod, prečo nie (kodek nie je – opakovanie nepomôže).
    fn v4l2_vie(&self, tok: TokVidea) -> Result<(), String>;
    /// Otvorí hardvérový dekodér – môže zlyhať aj dočasne (zariadenie ešte drží predošlý prehrávač).
    fn v4l2(&self, tok: TokVidea, rozmer: (u32, u32)) -> Result<Box<dyn DekoderVidea>, String>;
    /// H98: vlastný softvérový dekodér HEVC alebo H.264 (vlákno B) vo vlastnom vlákne.
    fn softver(&self, tok: TokVidea) -> Result<Box<dyn DekoderVidea>, String>;
    /// Odstup pred ďalším pokusom o V4L2.
    fn cakaj(&self, odstup: Duration);
}

/// Skutočné dekodéry (V4L2 a softvér len na Linuxe 64-bit ako KLÍČ); odstup = spánok vlákna prehrávača (nič
/// neťahá CPU).
struct SkutocneDekodery;

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
impl ZdrojDekoderov for SkutocneDekodery {
    fn v4l2_vie(&self, tok: TokVidea) -> Result<(), String> {
        crate::video::v4l2_vie(tok)
    }

    fn v4l2(&self, tok: TokVidea, rozmer: (u32, u32)) -> Result<Box<dyn DekoderVidea>, String> {
        crate::video::V4l2Dekoder::otvor(tok, rozmer.0, rozmer.1)
            .map(|d| Box::new(d) as Box<dyn DekoderVidea>)
    }

    fn softver(&self, tok: TokVidea) -> Result<Box<dyn DekoderVidea>, String> {
        crate::softver::SoftverovyDekoder::otvor(tok).map(|d| Box::new(d) as Box<dyn DekoderVidea>)
    }

    fn cakaj(&self, odstup: Duration) {
        std::thread::sleep(odstup);
    }
}

#[cfg(not(all(target_os = "linux", target_pointer_width = "64")))]
impl ZdrojDekoderov for SkutocneDekodery {
    fn v4l2_vie(&self, tok: TokVidea) -> Result<(), String> {
        Err(format!("hardvérový dekodér {tok:?} (V4L2) je len na Linuxe 64-bit"))
    }

    fn v4l2(&self, tok: TokVidea, _rozmer: (u32, u32)) -> Result<Box<dyn DekoderVidea>, String> {
        Err(format!("hardvérový dekodér {tok:?} (V4L2) je len na Linuxe 64-bit"))
    }

    fn softver(&self, tok: TokVidea) -> Result<Box<dyn DekoderVidea>, String> {
        Err(format!("softvérový dekodér {tok:?} je len na Linuxe 64-bit"))
    }

    fn cakaj(&self, odstup: Duration) {
        std::thread::sleep(odstup);
    }
}

/// H102: odstupy ďalších pokusov o V4L2, keď krabička kodek vie, ale otvorenie zlyhalo – zariadenie môže ešte
/// držať predošlý prehrávač (rýchla zmena filmu, EBUSY). Spolu najviac 1,05 s spánku vlákna prehrávača (bez
/// slučky); softvér až potom.
const OPAKOVANIE_V4L2: [Duration; 3] =
    [Duration::from_millis(200), Duration::from_millis(350), Duration::from_millis(500)];

/// Video bez obrazu (len čas) s riadkom záznamu.
fn bez_obrazu(e: &str, zaznam: &mut dyn FnMut(Uroven, &str)) -> Box<dyn DekoderVidea> {
    zaznam(Uroven::Chyba, &format!("{e} – video bez obrazu"));
    Box::new(PrazdnyDekoder::novy(None))
}

/// Otvorí V4L2; keď zlyhá, ešte [`OPAKOVANIE_V4L2`] pokusy s odstupom (pri každom riadok záznamu). `Err` = dôvod
/// po poslednom pokuse.
fn v4l2_s_opakovanim(
    tok: TokVidea,
    rozmer: (u32, u32),
    zdroj: &dyn ZdrojDekoderov,
    zaznam: &mut dyn FnMut(Uroven, &str),
) -> Result<Box<dyn DekoderVidea>, String> {
    let mut e = match zdroj.v4l2(tok, rozmer) {
        Ok(d) => return Ok(d),
        Err(e) => e,
    };
    for (i, &odstup) in OPAKOVANIE_V4L2.iter().enumerate() {
        zaznam(
            Uroven::Varovanie,
            &format!("{e} – nový pokus o {} ms ({}/{})", odstup.as_millis(), i + 1, OPAKOVANIE_V4L2.len()),
        );
        zdroj.cakaj(odstup);
        match zdroj.v4l2(tok, rozmer) {
            Ok(d) => {
                zaznam(
                    Uroven::Info,
                    &format!("hardvérový dekodér {} otvorený na {}. pokus", d.popis(), i + 2),
                );
                return Ok(d);
            }
            Err(x) => e = x,
        }
    }
    Err(format!("{e} (pokusov {})", OPAKOVANIE_V4L2.len() + 1))
}

/// Dekodér pre video podľa voľby `lyra-dekoder` (`volba`) a `hwdec=no` od aplikácie (`hwdec_no`); riadky záznamu
/// (prefix `vd`) cez `zaznam`.
/// - `auto` (predvolené): V4L2, keď ho krabička pre kodek má – **aj keď aplikácia nastaví `hwdec=no`** (chladný
///   systém, H102: softvér by na X96 dekódoval 1080p/4K HEVC na 4 jadrách); zlyhané otvorenie sa skúsi znova
///   ([`OPAKOVANIE_V4L2`]). Softvérový dekodér (HEVC, H.264 – H98) len keď kodek V4L2 nie je alebo zlyhali všetky
///   pokusy (riadok s dôvodom); inak len čas.
/// - `v4l2` len hardvér (s opakovaním), `sw` len softvér (výslovná voľba pre skúšky), `skuska` pruhy, `prazdny`
///   len čas.
fn vyber_dekoder(
    volba: &str,
    hwdec_no: bool,
    tok: TokVidea,
    rozmer: (u32, u32),
    zdroj: &dyn ZdrojDekoderov,
    zaznam: &mut dyn FnMut(Uroven, &str),
) -> Box<dyn DekoderVidea> {
    match volba {
        "skuska" => Box::new(SyntetickyDekoder::novy(Some(rozmer))),
        "prazdny" => Box::new(PrazdnyDekoder::novy(None)),
        "v4l2" => match zdroj.v4l2_vie(tok).and_then(|()| v4l2_s_opakovanim(tok, rozmer, zdroj, zaznam)) {
            Ok(d) => d,
            Err(e) => bez_obrazu(&e, zaznam),
        },
        "sw" => zdroj.softver(tok).unwrap_or_else(|e| bez_obrazu(&e, zaznam)),
        _ => {
            // softvér len keď kodek V4L2 naozaj nie je alebo zlyhali všetky pokusy – nie kvôli hwdec=no
            let dovod = match zdroj.v4l2_vie(tok) {
                Ok(()) => {
                    if hwdec_no {
                        zaznam(
                            Uroven::Info,
                            "hwdec=no od aplikácie – hardvérový dekodér ostáva (chladný systém)",
                        );
                    }
                    match v4l2_s_opakovanim(tok, rozmer, zdroj, zaznam) {
                        Ok(d) => return d,
                        Err(e) => e,
                    }
                }
                Err(e) => e,
            };
            match zdroj.softver(tok) {
                Ok(d) => {
                    zaznam(Uroven::Info, &format!("{dovod} – softvérový dekodér {}", d.popis()));
                    d
                }
                Err(e2) => bez_obrazu(&format!("{dovod}; {e2}"), zaznam),
            }
        }
    }
}

struct Prehravac {
    k: Arc<Klient>,
    subor: Option<Subor>,
    pauza: bool,
    rychlost: f64,
}

impl Prehravac {
    fn slucka(&mut self, rx: Receiver<Ziadost>) {
        loop {
            let cakanie = match &self.subor {
                Some(s) if s.potrebuje_krok(self.pauza) => {
                    s.dalsi_krok.saturating_duration_since(Instant::now())
                }
                _ => Duration::from_secs(3600),
            };
            match rx.recv_timeout(cakanie) {
                Ok(z) => {
                    if !self.vybav(z) {
                        break;
                    }
                    while let Ok(z) = rx.try_recv() {
                        if !self.vybav(z) {
                            self.zatvor(DovodKonca::Ukoncenie, 0);
                            return;
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            let krok = self
                .subor
                .as_ref()
                .is_some_and(|s| s.potrebuje_krok(self.pauza) && Instant::now() >= s.dalsi_krok);
            if krok {
                self.krok();
            }
        }
        self.zatvor(DovodKonca::Ukoncenie, 0);
    }

    /// Vybaví žiadosť; `false` = koniec vlákna.
    fn vybav(&mut self, z: Ziadost) -> bool {
        match z {
            Ziadost::Koniec => return false,
            Ziadost::Nahraj { generacia, id, cesta, volby } => self.nahraj(generacia, id, &cesta, &volby),
            Ziadost::Zastav { generacia } => {
                if self.subor.is_some() {
                    self.zatvor(DovodKonca::Zastavene, 0);
                }
                self.k.necinny(generacia);
            }
            Ziadost::Pauza(b) => self.nastav_pauzu(b),
            Ziadost::Posun { ciel, presny } => self.posun(ciel, presny),
            Ziadost::Rychlost(r) => {
                self.rychlost = r;
                if let Some(s) = self.subor.as_mut() {
                    if s.alsa.is_some() {
                        if (r - 1.0).abs() > 1e-9 {
                            self.k.zaznam(Uroven::Varovanie, "ao", &rychlost_so_zvukom(r));
                        }
                    } else {
                        s.hodiny.rychlost(r);
                        s.dalsi_krok = Instant::now();
                    }
                }
            }
            Ziadost::ZmenaStopy => self.zmen_video(),
            Ziadost::Titulky { generacia, hlavne, druhe } => self.vyber_titulky(generacia, hlavne, druhe),
            Ziadost::ObnovTitulky => self.obnov_titulky(),
        }
        true
    }

    /// Nový výber titulkov: stav stopy, pri stope kontajnera tichý posun na aktuálny čas.
    fn vyber_titulky(&mut self, generacia: u64, hlavne: VyberTitulkov, druhe: VyberTitulkov) {
        let Some(s) = self.subor.as_mut() else { return };
        if s.generacia != generacia {
            return;
        }
        let stopy = s.p.stopy().to_vec();
        let mut zaznamy = Vec::new();
        let mut stav = |v: &VyberTitulkov, druhe: bool| -> Option<StavTitulkov> {
            match v {
                VyberTitulkov::Ziadne => None,
                VyberTitulkov::Externa { titulky, .. } => Some(StavTitulkov::externe(titulky.clone())),
                // druhé titulky len z externého súboru (jadro odkladá pakety jednej stopy)
                VyberTitulkov::Vnutorna(_) if druhe => {
                    zaznamy.push("druhé titulky zo stopy kontajnera zatiaľ nejdú (len externé)".to_string());
                    None
                }
                VyberTitulkov::Vnutorna(i) => {
                    let st = StavTitulkov::zo_stopy(stopy.get(*i)?);
                    if !st.ma_dekoder() {
                        zaznamy.push(format!(
                            "titulky {} zatiaľ bez dekodéra – nezobrazia sa",
                            stopy[*i].kodek.meno()
                        ));
                    }
                    Some(st)
                }
            }
        };
        s.titulky = stav(&hlavne, false);
        s.titulky2 = stav(&druhe, true);
        // pakety len pre stopu s dekodérom (DVB, VobSub nie)
        let vnutorna = match hlavne {
            VyberTitulkov::Vnutorna(i) if s.titulky.as_ref().is_some_and(StavTitulkov::ma_dekoder) => Some(i),
            _ => None,
        };
        let posun = s.stopa_titulkov != vnutorna;
        if posun {
            s.p.vyber_titulky(vnutorna);
            s.stopa_titulkov = vnutorna;
        }
        let cas = s.cas_s();
        // živý prúd (bez dĺžky) sa neposúva – titulky naskočia s ďalšími paketmi
        let posuvatelny = s.trvanie_s.is_some();
        for z in zaznamy {
            self.k.zaznam(Uroven::Varovanie, "sub", &z);
        }
        let mut zmeny = vlastnosti_zmeny(
            &crate::titulky::ZmenaTitulkov { text: String::new(), od_do: None, obsah: None },
            false,
        );
        zmeny.push(("secondary-sub-text", Hodnota::text("")));
        self.k.zmena_titulkov(zmeny, Some(None));
        if posun && vnutorna.is_some() && posuvatelny {
            self.posun_vnutri(CielPosunu::Cas(cas), true, false);
        } else {
            self.obnov_titulky();
        }
    }

    /// Titulky v aktuálnom čase (`time-pos − sub-delay`): pakety stopy kontajnera, pri zmene vlastnosti a obsah.
    fn obnov_titulky(&mut self) {
        let Some(s) = self.subor.as_mut() else { return };
        let pakety = s.p.pakety_titulkov();
        if s.titulky.is_none() && s.titulky2.is_none() {
            return;
        }
        let oneskorenie = self.k.hodnota("sub-delay").ako_desatinne().unwrap_or(0.0);
        let t_ns = ((s.cas_s() - oneskorenie) * 1e9) as i64;
        let mut zmeny = Vec::new();
        let mut obsah = None;
        if let Some(t) = s.titulky.as_mut() {
            t.pakety(pakety, s.zaciatok_ns);
            if let Some(z) = t.v_case(t_ns) {
                zmeny.extend(vlastnosti_zmeny(&z, false));
                obsah = Some(z.obsah);
            }
        }
        if let Some(z) = s.titulky2.as_mut().and_then(|t| t.v_case(t_ns)) {
            zmeny.extend(vlastnosti_zmeny(&z, true));
        }
        if !zmeny.is_empty() || obsah.is_some() {
            self.k.zmena_titulkov(zmeny, obsah);
        }
    }

    fn nastav_pauzu(&mut self, b: bool) {
        self.pauza = b;
        let Some(s) = self.subor.as_mut() else { return };
        if !b && s.eof {
            // na konci súboru (keep-open) pokračovanie nič neprehrá – ostáva pauza (ako mpv)
            self.pauza = true;
            self.k.aktualizuj(vec![("pause", Hodnota::Priznak(true))]);
            return;
        }
        let t = s.teraz();
        if b {
            s.p.pauza(t);
            s.hodiny.zastav(true);
            // ovládač zvuku pauzu nevie (A8, ako KLÍČ): po pokračovaní posun na to isté miesto
            if s.alsa.as_mut().is_some_and(|a| !a.pauza(true)) {
                s.posun_po_pauze = Some(s.cas_s());
            }
        } else {
            s.hodiny.zastav(false);
            s.p.pokracuj(t);
            if let Some(a) = s.alsa.as_mut() {
                a.pauza(false);
            }
            s.dalsi_krok = Instant::now();
        }
        let necinny = b || s.caka_na_prvu || s.eof;
        let po_pauze = if b { None } else { s.posun_po_pauze.take() };
        self.k.aktualizuj(vec![("core-idle", Hodnota::Priznak(necinny))]);
        if let Some(c) = po_pauze {
            self.posun(CielPosunu::Cas(c), true);
        }
    }

    /// Dekodér pre video: `vid=no` len čas, inak [`vyber_dekoder`] podľa `lyra-dekoder` a `hwdec` aplikácie.
    fn dekoder(&self, tok: TokVidea, rozmer: (u32, u32)) -> Box<dyn DekoderVidea> {
        if self.k.hodnota("vid").ako_text() == Some("no") {
            return Box::new(PrazdnyDekoder::novy(None));
        }
        let volba = self.k.hodnota("lyra-dekoder");
        let hwdec_no = self.k.hwdec_aplikacie().as_deref() == Some("no");
        let k = &self.k;
        vyber_dekoder(
            volba.ako_text().unwrap_or("auto"),
            hwdec_no,
            tok,
            rozmer,
            &SkutocneDekodery,
            &mut |u, t| k.zaznam_vzdy(u, "vd", t),
        )
    }

    fn nahraj(&mut self, generacia: u64, id: i64, cesta: &str, volby: &[(String, String)]) {
        if self.subor.is_some() {
            self.zatvor(DovodKonca::Zastavene, 0);
        }
        // path a meno sú dostupné už v háčiku on_load (media_kit podľa path hľadá hlavičky HTTP – §3.6)
        let meno = cesta.rsplit(['/', '\\']).find(|c| !c.is_empty()).unwrap_or(cesta).to_string();
        self.k.aktualizuj(vec![
            ("path", Hodnota::text(cesta)),
            ("stream-open-filename", Hodnota::text(cesta)),
            ("filename", Hodnota::text(meno.clone())),
            ("media-title", Hodnota::text(meno)),
            ("eof-reached", Hodnota::Priznak(false)),
            ("core-idle", Hodnota::Priznak(true)),
            ("seeking", Hodnota::Priznak(false)),
        ]);
        self.k.zacal_subor(generacia, id);
        self.k.spusti_haky("on_load", Some(generacia));
        if !self.k.aktualna(generacia) {
            self.k.skoncil_subor(generacia, id, DovodKonca::Zastavene, 0);
            return;
        }
        let volba = |m: &str| -> Hodnota {
            volby
                .iter()
                .find(|(k, _)| k == m)
                .map_or_else(|| self.k.hodnota(m), |(_, v)| Hodnota::text(v.clone()))
        };
        // voľby siete: hlavičky „Kľúč: hodnota“ (media_kit: http-header-fields ako pole reťazcov), user-agent,
        // referrer, network-timeout
        let mut siet = VolbySiete::default();
        let polia = match volba("http-header-fields") {
            Hodnota::Pole(p) => p.iter().filter_map(|h| h.ako_text().map(String::from)).collect::<Vec<_>>(),
            Hodnota::Text(t) => t.split(',').map(String::from).collect(),
            _ => Vec::new(),
        };
        for p in polia {
            if let Some((k, v)) = p.split_once(':') {
                siet.hlavicky.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
        if let Some(ua) = volba("user-agent").ako_text().filter(|u| !u.is_empty())
            && !siet.hlavicky.iter().any(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
        {
            siet.hlavicky.push(("User-Agent".into(), ua.to_string()));
        }
        if let Some(r) = volba("referrer").ako_text().filter(|r| !r.is_empty()) {
            siet.hlavicky.push(("Referer".into(), r.to_string()));
        }
        siet.cakanie = volba("network-timeout")
            .ako_desatinne()
            .filter(|&s| s > 0.0)
            .map(|s| Duration::from_secs_f64(s.min(600.0)));
        let otvoreny = match zdroj::otvor(cesta, &siet) {
            Ok(o) => o,
            Err(e) => {
                let prefix = if cesta.contains("://") { "stream" } else { "file" };
                self.k.zaznam(Uroven::Chyba, prefix, &format!("nedá sa otvoriť {cesta}: {e}"));
                self.k.skoncil_subor(generacia, id, DovodKonca::Chyba, Chyba::NacitanieZlyhalo.kod());
                return;
            }
        };
        let zdroj::Otvoreny { mut kontajner, velkost, ziva, straz } = otvoreny;
        let stopy = kontajner.stopy().to_vec();
        let ma_video =
            stopy.iter().any(|s| s.druh == DruhStopy::Video && TokVidea::z_kodeku(&s.kodek).is_some());
        // A7: výstup zvuku – skutočný (ALSA), ak ho voľby dovolia a nájde sa; inak virtuálny ako doteraz
        let mut vystup = if stopy.iter().any(|s| s.druh == DruhStopy::Zvuk) {
            let prostredie = std::env::var("LYRA_ZVUK").ok();
            zvuk::volba_vystupu(volba("ao").ako_text(), volba("aid").ako_text(), prostredie.as_deref())
                .and_then(|()| zvuk::najdi_vystup(prostredie.as_deref()))
        } else {
            Err("súbor nemá stopu zvuku".to_string())
        };
        // AAC, ktoré vlastný dekodér (D4) nevie – HE-AAC, 64–96 kHz, CCE: dočasne dekodér FFmpeg z obrazu
        // (rozhodnutie vlastníka 2. 12., len v hybride – na krabičkách FFmpeg nie je); AAC-LC ide vlastným
        // (`iny_zvuk`); pri videu len so skutočným výstupom zvuku (virtuálny výstup pri videu zvuk nedekóduje)
        let aac = (0..stopy.len())
            .filter(|&i| matches!(stopy[i].kodek, Kodek::Aac | Kodek::AacLatm))
            .min_by_key(|&i| !stopy[i].predvolena);
        let iny_zvuk =
            stopy.iter().any(|s| s.druh == DruhStopy::Zvuk && orchidea_media::zvuk::dekoder_zvuku(s).is_ok());
        if let Some(i) = aac
            && (!ma_video || vystup.is_ok())
            && !iny_zvuk
            && volba("lyra-aac").ako_text() != Some("no")
        {
            match crate::aac::dekoder_aac(&stopy[i]) {
                Ok(d) => match crate::aac::PrevodAac::novy(kontajner, i, d) {
                    Ok(a) => {
                        self.k.zaznam(Uroven::Info, "ad", &format!("zvuk AAC: {} (dočasne)", a.popis()));
                        kontajner = Box::new(a);
                    }
                    Err(e) => {
                        self.k.zaznam(Uroven::Chyba, "ad", &format!("{cesta}: AAC: {e}"));
                        self.k.skoncil_subor(generacia, id, DovodKonca::Chyba, Chyba::NieJeCoPrehrat.kod());
                        return;
                    }
                },
                Err(e) => self.k.zaznam(Uroven::Varovanie, "ad", &format!("zvuk AAC sa neprehrá: {e}")),
            }
        }
        let format = kontajner.format().meno().to_string();
        // skutočný výstup: nastavenie stopy, ktorú jadro vyberie, a otvorenie zariadenia ešte pred jadrom – pri
        // chybe ostane virtuálny výstup bez druhého otvorenia súboru
        let mut zariadenie = None;
        let chyba_vystupu = match &vystup {
            Ok(v) => match zvuk::nastavenie_pre_vystup(kontajner.stopy(), &v.schopnosti)
                .and_then(|n| zvuk::otvor(v, &n).map(|z| (z, n)))
            {
                Ok(zn) => {
                    zariadenie = Some(zn);
                    None
                }
                Err(e) => Some(e),
            },
            Err(_) => None,
        };
        if let Some(e) = chyba_vystupu {
            vystup = Err(e);
        }
        let schopnosti = match &vystup {
            Ok(v) => v.schopnosti.clone(),
            Err(_) if ma_video => bez_zvuku(),
            Err(_) => virtualne_hdmi(),
        };
        let p = match Prehravanie::otvor(kontajner, &schopnosti, &VolbyPrehravania::default()) {
            Ok(p) => p,
            Err(e) => {
                self.k.zaznam(Uroven::Chyba, "cplayer", &format!("{cesta}: {e}"));
                self.k.skoncil_subor(generacia, id, DovodKonca::Chyba, Chyba::NieJeCoPrehrat.kod());
                return;
            }
        };
        let info = p.info().clone();
        let trvanie_s = info.trvanie_ns.map(|n| n as f64 / 1e9);
        let (dekoder, fps) = match &info.video {
            Some(v) => {
                let par = v.parametre.unwrap_or_default();
                let fps = par.snimkova_frekvencia.map(|z| z.ako_f64()).filter(|f| (1.0..=300.0).contains(f));
                (Some(self.dekoder(v.tok, (par.sirka.max(2), par.vyska.max(2)))), fps)
            }
            None => (None, None),
        };
        // skutočný zvuk: jadro vybralo tú istú stopu s tým istým nastavením (inak zariadenie znova s jeho nastavením)
        let mut alsa = None;
        let mut dovod = vystup.as_ref().err().cloned();
        match (zariadenie, info.zvuk.as_ref(), &vystup) {
            (Some((z, n)), Some(iz), Ok(v)) => {
                let z = if n == iz.nastavenie {
                    Ok(z)
                } else {
                    drop(z);
                    zvuk::otvor(v, &iz.nastavenie)
                };
                match z {
                    Ok(z) => alsa = Some(SkutocnyZvuk::novy(z, &iz.nastavenie)),
                    Err(e) => dovod = Some(e),
                }
            }
            (_, None, Ok(_)) => {
                dovod = Some(
                    info.chyba_zvuku.clone().unwrap_or_else(|| "jadro prehrávania nevybralo zvuk".into()),
                )
            }
            _ => {}
        }
        // virtuálne zariadenie: samotný zvuk bez skutočného výstupu (a zvuk, ktorý jadro vybralo pre skutočný
        // výstup, ak sa zariadenie nakoniec neotvorilo)
        let zvuk = match (&info.zvuk, &alsa) {
            (Some(z), None) => Some(VirtualnyZvuk {
                frekvencia: z.nastavenie.frekvencia.max(1) as u64,
                zapisanych: 0,
                zaciatok: None,
                pts0: None,
            }),
            _ => None,
        };
        match (&alsa, info.zvuk.as_ref(), &vystup) {
            (Some(a), Some(iz), Ok(v)) => self.k.zaznam_vzdy(
                Uroven::Info,
                "ao",
                &format!(
                    "zvuk: {}, {} Hz, {} kan. – {} · cesta {:?}",
                    v.nazov,
                    iz.nastavenie.frekvencia,
                    iz.nastavenie.kanalov,
                    a.popis(),
                    iz.cesta
                ),
            ),
            _ => self.k.zaznam_vzdy(
                Uroven::Info,
                "ao",
                &format!(
                    "zvuk: virtuálny – {}{}",
                    dovod.as_deref().unwrap_or("zariadenie sa neotvorilo"),
                    if zvuk.is_none() && info.video.is_some() { " (video bez zvuku)" } else { "" }
                ),
            ),
        }
        if let Some(e) = info.chyba_videa.as_ref().filter(|_| info.video.is_none()) {
            self.k.zaznam(Uroven::Varovanie, "vd", &format!("video sa neprehrá: {e}"));
        }
        let popis = dekoder.as_ref().map(|d| d.popis());
        let mut zmeny: Vec<(&str, Hodnota)> = vec![
            ("duration", trvanie_s.map_or(Hodnota::Nic, Hodnota::Desatinne)),
            ("file-format", Hodnota::text(format)),
            ("file-size", velkost.map_or(Hodnota::Nic, |v| Hodnota::Cislo(v as i64))),
            ("seekable", Hodnota::Priznak(!ziva)),
            ("partially-seekable", Hodnota::Priznak(!ziva)),
            (
                "track-list",
                zoznam_stop(
                    &stopy,
                    info.video.as_ref().map(|v| v.stopa),
                    info.zvuk.as_ref().map(|z| z.stopa),
                    popis.clone(),
                    None,
                ),
            ),
            ("chapters", Hodnota::Cislo(0)),
            (
                "metadata",
                Hodnota::Mapa(p.znacky().map_or_else(Vec::new, |z| {
                    z.polozky()
                        .iter()
                        .map(|(k, v)| (k.to_ascii_lowercase(), Hodnota::text(v.clone())))
                        .collect()
                })),
            ),
            ("time-pos", Hodnota::Desatinne(0.0)),
            ("demuxer-cache-time", trvanie_s.map_or(Hodnota::Nic, Hodnota::Desatinne)),
            ("demuxer-cache-duration", trvanie_s.map_or(Hodnota::Nic, Hodnota::Desatinne)),
            ("cache-buffering-state", Hodnota::Cislo(100)),
            ("sub-text", Hodnota::text("")),
            ("secondary-sub-text", Hodnota::text("")),
            (
                "hwdec-current",
                Hodnota::text(if popis.as_deref().is_some_and(|p| p.starts_with("v4l2")) {
                    "v4l2m2m"
                } else {
                    "no"
                }),
            ),
            (
                "estimated-frame-count",
                match (trvanie_s, fps) {
                    (Some(d), Some(f)) => Hodnota::Cislo((d * f).round() as i64),
                    _ => Hodnota::Nic,
                },
            ),
            ("container-fps", fps.map_or(Hodnota::Nic, Hodnota::Desatinne)),
            ("frame-drop-count", Hodnota::Cislo(0)),
            ("lyra-snimok", Hodnota::Cislo(0)),
        ];
        if let Some(v) = &info.video {
            let k = &stopy[v.stopa].kodek;
            zmeny.push(("video-codec", Hodnota::text(k.meno())));
            zmeny.push(("video-format", Hodnota::text(meno_kodeku(k))));
        }
        // zvuk zo stopy (aj keď sa pri videu nedekóduje – media_kit ukazuje parametre)
        let stopa_zvuku = info
            .zvuk
            .as_ref()
            .map(|z| z.stopa)
            .or_else(|| stopy.iter().position(|s| s.druh == DruhStopy::Zvuk));
        if let Some(sz) = stopa_zvuku.map(|i| &stopy[i]) {
            let z = sz.zvuk;
            let format = match (&sz.kodek, z.and_then(|z| z.bitov)) {
                (Kodek::Pcm(_) | Kodek::Flac, Some(b)) if b <= 16 => "s16",
                (Kodek::Pcm(_) | Kodek::Flac, Some(_)) => "s32",
                _ => "floatp",
            };
            zmeny.push(("audio-codec", Hodnota::text(sz.kodek.meno())));
            zmeny.push(("audio-codec-name", Hodnota::text(meno_kodeku(&sz.kodek))));
            if let Some(z) = z {
                zmeny.push((
                    "audio-params",
                    Hodnota::mapa([
                        ("format", Hodnota::text(format)),
                        ("samplerate", Hodnota::Cislo(z.frekvencia as i64)),
                        ("channels", Hodnota::text(kanaly(z.kanalov))),
                        ("channel-count", Hodnota::Cislo(z.kanalov as i64)),
                        ("hr-channels", Hodnota::text(kanaly(z.kanalov))),
                    ]),
                ));
            }
        }
        if let Some(zv) = info.zvuk.as_ref()
            && matches!(zv.cesta, CestaZvuku::Priechod(_))
        {
            self.k.zaznam(Uroven::Info, "ad", "zvuk priechodom – bez výstupu (LÝRA zatiaľ bez ALSA)");
        }
        self.k.aktualizuj(zmeny);
        self.k.udalost(Udalost::SuborNacitany);
        if stopa_zvuku.is_some() {
            self.k.udalost(Udalost::ZmenaZvuku);
        }
        self.pauza = self.k.hodnota("pause").ako_priznak().unwrap_or(false);
        self.rychlost = self.k.hodnota("speed").ako_desatinne().unwrap_or(1.0);
        if alsa.is_some() && (self.rychlost - 1.0).abs() > 1e-9 {
            self.k.zaznam(Uroven::Varovanie, "ao", &rychlost_so_zvukom(self.rychlost));
        }
        let rychlost = if alsa.is_some() { 1.0 } else { self.rychlost };
        let perioda_ns =
            if dekoder.is_some() { fps.map_or(40_000_000, |f| (1e9 / f) as i64) } else { KROK_ZVUKU_NS };
        let mut s = Subor {
            generacia,
            id,
            p,
            dekoder,
            zvuk,
            alsa,
            posun_po_pauze: None,
            hodiny: VirtualneHodiny::nove(self.pauza, rychlost),
            perioda_ns,
            dalsi_krok: Instant::now(),
            drzane: HashMap::new(),
            casy: HashMap::new(),
            cakajuci: None,
            koniec_toku: false,
            zobrazena_pts: None,
            posledna_zmena: 0,
            zobrazenych: 0,
            vynechanych: 0,
            caka_na_prvu: true,
            ciel_s: 0.0,
            trvanie_s,
            koniec_s: cas_volby(volba("end").ako_text().unwrap_or("none"), trvanie_s),
            fps,
            zaciatok_ns: 0,
            zaciatok_hotovy: false,
            odhad_pts: Vec::new(),
            stopy_suboru: (
                stopy,
                info.video.as_ref().map(|v| v.stopa),
                info.zvuk.as_ref().map(|z| z.stopa),
                popis,
            ),
            eof: false,
            video_nastavene: false,
            chyb_videa: 0,
            titulky: None,
            titulky2: None,
            stopa_titulkov: None,
            _straz: straz,
        };
        if self.pauza {
            let t = s.teraz();
            s.p.pauza(t);
        }
        // začiatok časovej osi z prvého paketu videa (paket ostane čakať na dekodér)
        if s.dekoder.is_some()
            && let Ok(Some(pv)) = s.p.dalsi_paket_videa()
        {
            if let Some(t) = pv.pts_ns.filter(|&t| t >= 1_000_000_000) {
                s.zaciatok_ns = t;
            }
            s.zaciatok_hotovy = true;
            s.cakajuci = Some(pv);
        }
        self.subor = Some(s);
        if let Some(start) =
            cas_volby(volba("start").ako_text().unwrap_or("none"), trvanie_s).filter(|&x| x > 0.0)
        {
            self.posun(CielPosunu::Cas(start), true);
        }
    }

    /// Zatvorí súbor: háčik `on_unload`, schránka prázdna, `END_FILE`.
    fn zatvor(&mut self, dovod: DovodKonca, chyba: i32) {
        let Some(s) = self.subor.take() else { return };
        self.k.spusti_haky("on_unload", None);
        self.k.titulky.zobraz(None);
        self.k.video.zobraz(None);
        self.k.video.nastav_rozmer(None);
        self.k
            .aktualizuj(vec![("vo-configured", Hodnota::Priznak(false)), ("video-out-params", Hodnota::Nic)]);
        let (g, id) = (s.generacia, s.id);
        drop(s);
        self.k.skoncil_subor(g, id, dovod, chyba);
    }

    fn zmen_video(&mut self) {
        let Some(s) = self.subor.as_ref() else { return };
        let Some(v) = s.p.info().video.clone() else { return };
        let par = v.parametre.unwrap_or_default();
        let cas = s.cas_s();
        // H102: starý dekodér preč skôr, než sa otvorí nový – inak by zariadenie V4L2 ešte držal (pokusy by
        // zbytočne čakali a skončili softvérom)
        if let Some(s) = self.subor.as_mut() {
            s.dekoder = None;
        }
        let d = self.dekoder(v.tok, (par.sirka.max(2), par.vyska.max(2)));
        if let Some(s) = self.subor.as_mut() {
            s.dekoder = Some(d);
            s.video_nastavene = false;
        }
        self.k.video.zobraz(None);
        self.k.video.nastav_rozmer(None);
        self.posun(CielPosunu::Cas(cas), true);
    }

    fn posun(&mut self, ciel: CielPosunu, presny: bool) {
        self.posun_vnutri(ciel, presny, true);
    }

    /// Posun; `oznam` = udalosť `SEEK` a `seeking` (tichý posun pri výbere stopy titulkov ich nemá).
    fn posun_vnutri(&mut self, ciel: CielPosunu, presny: bool, oznam: bool) {
        let Some(s) = self.subor.as_mut() else { return };
        let teraz = s.cas_s();
        let d = s.trvanie_s;
        let x = match ciel {
            CielPosunu::Cas(x) if x < 0.0 => d.map_or(0.0, |d| d + x),
            CielPosunu::Cas(x) => x,
            CielPosunu::Relativne(x) => teraz + x,
            CielPosunu::Percenta(p) => d.unwrap_or(0.0) * p / 100.0,
            CielPosunu::RelativnePercenta(p) => teraz + d.unwrap_or(0.0) * p / 100.0,
        };
        let x = match d {
            Some(d) => x.clamp(0.0, d),
            None => x.max(0.0),
        };
        let sposob = if presny { Posun::Presny } else { Posun::KlucovyPred };
        let ciel_ns = (x * 1e9) as i64 + s.zaciatok_ns;
        match s.p.posun(ciel_ns, sposob) {
            Ok(po) => {
                for id in po.uvolni {
                    s.drzane.remove(&id);
                }
            }
            Err(e) => {
                self.k.zaznam(Uroven::Chyba, "cplayer", &format!("posun na {x:.3} s: {e}"));
                return;
            }
        }
        if let Some(dek) = s.dekoder.as_mut() {
            dek.vyprazdni();
            // H98: snímky pred cieľom presného posunu jadro zahodí – softvér pred ním vynechá obrazy bez odkazov
            dek.ciel_posunu(presny.then_some(ciel_ns));
        }
        s.casy.clear();
        s.cakajuci = None;
        s.koniec_toku = false;
        if let Some(z) = s.zvuk.as_mut() {
            z.reset();
        }
        if let Some(a) = s.alsa.as_mut() {
            a.reset();
        }
        s.posun_po_pauze = None;
        s.eof = false;
        s.caka_na_prvu = true;
        s.ciel_s = x;
        s.zobrazena_pts = None;
        s.dalsi_krok = Instant::now();
        if let Some(t) = s.titulky.as_mut() {
            t.posun();
        }
        if !oznam {
            return;
        }
        self.k.aktualizuj(vec![
            ("eof-reached", Hodnota::Priznak(false)),
            ("seeking", Hodnota::Priznak(true)),
            ("core-idle", Hodnota::Priznak(true)),
            ("time-pos", Hodnota::Desatinne(x)),
        ]);
        self.k.udalost(Udalost::Posun);
    }

    /// Jeden krok prehrávania (perióda snímky alebo 50 ms pri zvuku).
    fn krok(&mut self) {
        let pauza = self.pauza;
        let Some(s) = self.subor.as_mut() else { return };
        let t = s.teraz();
        let mut zmeny: Vec<(&'static str, Hodnota)> = Vec::new();
        let mut udalosti = Vec::new();
        let mut zaznamy: Vec<String> = Vec::new();
        let mut zaznamy_zvuku: Vec<String> = Vec::new();
        if let Some(dek) = s.dekoder.as_mut() {
            // pakety do dekodéra, kým ich prijme
            let mut chyb = 0;
            loop {
                let pv = match s.cakajuci.take() {
                    Some(p) => p,
                    None => match s.p.dalsi_paket_videa() {
                        Ok(Some(p)) => p,
                        Ok(None) => {
                            if s.p.stav(t).koniec_videa && !s.koniec_toku {
                                dek.koniec_toku();
                                s.koniec_toku = true;
                            }
                            break;
                        }
                        Err(e) => {
                            s.chyb_videa += 1;
                            chyb += 1;
                            if s.chyb_videa <= 3 {
                                zaznamy.push(format!("chybný paket videa: {e}"));
                            }
                            if chyb >= 64 {
                                break;
                            }
                            continue;
                        }
                    },
                };
                match dek.posli(&pv) {
                    Ok(true) => {
                        s.casy.insert(pv.id, pv.pts_ns.unwrap_or(0));
                        if s.fps.is_none()
                            && let Some(f) = odhadni_fps(&mut s.odhad_pts, &pv)
                        {
                            s.fps = Some(f);
                            s.perioda_ns = (1e9 / f) as i64;
                            let (stopy, v, z, popis) = &s.stopy_suboru;
                            zmeny.push(("track-list", zoznam_stop(stopy, *v, *z, popis.clone(), Some(f))));
                            zmeny.push(("container-fps", Hodnota::Desatinne(f)));
                            if let Some(d) = s.trvanie_s {
                                zmeny.push(("estimated-frame-count", Hodnota::Cislo((d * f).round() as i64)));
                            }
                        }
                    }
                    Ok(false) => {
                        s.cakajuci = Some(pv);
                        break;
                    }
                    Err(e) => {
                        s.chyb_videa += 1;
                        if s.chyb_videa <= 3 {
                            zaznamy.push(e);
                        }
                        break;
                    }
                }
            }
            let volne = NAJVIAC_DRZANYCH.saturating_sub(s.drzane.len());
            match dek.prijmi(volne) {
                Ok(snimky) => {
                    for f in snimky {
                        if !s.video_nastavene
                            && let Some(o) = &f.obraz
                        {
                            s.video_nastavene = true;
                            let par = s.p.info().video.as_ref().and_then(|v| v.parametre).unwrap_or_default();
                            let (dw, dh) = match (par.zobrazena_sirka, par.zobrazena_vyska) {
                                (Some(a), Some(b)) if a > 0 && b > 0 => (a, b),
                                _ => (o.sirka, o.vyska),
                            };
                            self.k.video.nastav_rozmer(Some(RozmerVidea {
                                zdroj: (o.sirka, o.vyska),
                                zobrazeny: (dw, dh),
                                norma: o.norma,
                            }));
                            let mapa = parametre_mapa(
                                o.sirka as i64,
                                o.vyska as i64,
                                dw as i64,
                                dh as i64,
                                o.norma == Norma::Bt709,
                            );
                            zmeny.push(("video-params", mapa.clone()));
                            zmeny.push(("video-dec-params", mapa.clone()));
                            zmeny.push(("video-out-params", mapa));
                            zmeny.push(("width", Hodnota::Cislo(o.sirka as i64)));
                            zmeny.push(("height", Hodnota::Cislo(o.vyska as i64)));
                            zmeny.push(("dwidth", Hodnota::Cislo(dw as i64)));
                            zmeny.push(("dheight", Hodnota::Cislo(dh as i64)));
                            zmeny.push(("vo-configured", Hodnota::Priznak(true)));
                            zmeny.push(("estimated-vf-fps", s.fps.map_or(Hodnota::Nic, Hodnota::Desatinne)));
                            udalosti.push(Udalost::ZmenaVidea);
                        }
                        match s.p.snimka(f.id) {
                            PrijatieSnimky::Caka => {
                                s.drzane.insert(f.id, f.obraz);
                            }
                            PrijatieSnimky::Zahod => {
                                s.casy.remove(&f.id);
                            }
                        }
                    }
                }
                Err(e) => {
                    s.chyb_videa += 1;
                    if s.chyb_videa <= 3 {
                        zaznamy.push(e);
                    }
                }
            }
            // „obnovenie displeja“ – v pauze po posune sa ukáže prvá snímka (jadro ju v pauze nedá)
            let ukaz_v_pauze = pauza && s.caka_na_prvu;
            if ukaz_v_pauze {
                s.p.pokracuj(t);
            }
            let v = s.p.obnova(Obnova { monotonny_ns: t + s.perioda_ns, perioda_ns: s.perioda_ns });
            if ukaz_v_pauze {
                s.p.pauza(t);
            }
            for id in &v.vynechane {
                s.drzane.remove(id);
                s.casy.remove(id);
                s.vynechanych += 1;
            }
            // H98: softvérový dekodér podľa vynechaných zistí, že nestíha (uberie prácu – chladný systém)
            dek.vynechane(s.vynechanych.max(0) as u64);
            if let Some(n) = v.nahradena {
                s.drzane.remove(&n);
            }
            if let Some(id) = v.zobraz {
                let obraz = s.drzane.get(&id).cloned().flatten();
                if dek.ma_obraz() {
                    self.k.video.zobraz(obraz);
                }
                s.zobrazena_pts = s.casy.remove(&id).or(s.zobrazena_pts);
                s.zobrazenych += 1;
                s.posledna_zmena = t;
                if s.caka_na_prvu {
                    s.caka_na_prvu = false;
                    udalosti.push(Udalost::ZaciatokPrehravania);
                    zmeny.push(("seeking", Hodnota::Priznak(false)));
                    zmeny.push(("core-idle", Hodnota::Priznak(pauza)));
                }
                zmeny.push(("frame-drop-count", Hodnota::Cislo(s.vynechanych)));
                zmeny.push(("lyra-snimok", Hodnota::Cislo(s.zobrazenych)));
            }
            // poistka: video bez jedinej snímky (dekodér nič nevrátil) – po 2 s pokračuje čas zo stavu
            if s.caka_na_prvu && s.koniec_toku && dek.vycerpany() && s.drzane.is_empty() {
                s.caka_na_prvu = false;
                udalosti.push(Udalost::ZaciatokPrehravania);
                zmeny.push(("seeking", Hodnota::Priznak(false)));
            }
        }
        // zvuk (A7): skutočný výstup – dopĺňanie pri polovici buffra a merania (hodiny zo zvuku, aj pri videu);
        // inak virtuálne zariadenie ako doteraz
        let (chyb, prvy, zacal) = if let Some(a) = s.alsa.as_mut() {
            let koniec_zdroja = s.p.stav(t).koniec_zvuku;
            let g = zvuk::zisk(
                self.k.hodnota("volume").ako_desatinne().unwrap_or(100.0),
                self.k.hodnota("mute").ako_priznak().unwrap_or(false),
            );
            let d = match a.dopln(&mut s.p, pauza, koniec_zdroja, g) {
                Ok(d) => d,
                Err(e) => {
                    zaznamy_zvuku.push(format!("zvuk: {e} – ďalej bez zvuku"));
                    a.nahrad(zvuk::monotonny_ns);
                    zvuk::Doplnenie::default()
                }
            };
            (d.chyb, d.prvy, a.zacal() || koniec_zdroja)
        } else if let Some(z) = s.zvuk.as_mut() {
            let (chyb, prvy) = z.dopln(&mut s.p, t);
            (chyb, prvy, z.zaciatok.is_some() || s.p.stav(t).koniec_zvuku)
        } else {
            (0, None, false)
        };
        if s.alsa.is_some() || s.zvuk.is_some() {
            if !s.zaciatok_hotovy
                && let Some(p) = prvy
            {
                s.zaciatok_hotovy = true;
                if p >= 1_000_000_000 {
                    s.zaciatok_ns = p;
                }
            }
            if chyb > 0 {
                zaznamy.push(format!("{chyb} chybných blokov zvuku"));
            }
            // pri videu začiatok prehrávania určuje prvá snímka
            if s.dekoder.is_none() && s.caka_na_prvu && zacal {
                s.caka_na_prvu = false;
                udalosti.push(Udalost::ZaciatokPrehravania);
                zmeny.push(("seeking", Hodnota::Priznak(false)));
                zmeny.push(("core-idle", Hodnota::Priznak(pauza)));
            }
        }
        let cas = s.cas_s();
        zmeny.push(("time-pos", Hodnota::Desatinne(cas)));
        if let Some(f) = s.fps {
            zmeny.push(("estimated-frame-number", Hodnota::Cislo((cas * f).round() as i64)));
        }
        // koniec súboru: všetko zobrazené (posledná snímka trvala jednu periódu) alebo zvuk dohral; voľba `end`
        let st = s.p.stav(t);
        // skutočný zvuk sa na konci dohrá (aj keď je dlhší ako video – posledná snímka ostáva, ako mpv)
        let zvuk_dohral = s.alsa.as_mut().is_none_or(|a| a.dohral(st.koniec_zvuku));
        let koniec_dat = match (&s.dekoder, &s.zvuk) {
            (Some(d), _) => {
                s.koniec_toku
                    && d.vycerpany()
                    && s.cakajuci.is_none()
                    && st.koniec_videa
                    && s.drzane.len() <= 1
                    && !s.caka_na_prvu
                    && t - s.posledna_zmena >= s.perioda_ns
                    && zvuk_dohral
            }
            (None, Some(z)) => st.koniec_zvuku && z.oneskorenie(t) == 0 && !s.caka_na_prvu,
            (None, None) => s.alsa.is_none() || (zvuk_dohral && !s.caka_na_prvu),
        };
        let koniec = !s.eof && (koniec_dat || s.koniec_s.is_some_and(|k| cas >= k && !s.caka_na_prvu));
        // ďalší krok
        let p = s.perioda_skutocna();
        s.dalsi_krok += p;
        let teraz = Instant::now();
        if s.dalsi_krok + p < teraz {
            s.dalsi_krok = teraz + p;
        }
        for z in zaznamy {
            self.k.zaznam(Uroven::Chyba, "vd", &z);
        }
        for z in zaznamy_zvuku {
            self.k.zaznam_vzdy(Uroven::Chyba, "ao", &z);
        }
        self.k.aktualizuj(zmeny);
        for u in udalosti {
            self.k.udalost(u);
        }
        self.obnov_titulky();
        if koniec {
            self.na_konci();
        }
    }

    fn na_konci(&mut self) {
        let Some(s) = self.subor.as_mut() else { return };
        if self.k.drzat_na_konci(s.generacia) {
            // keep-open: pauza na poslednej snímke, eof-reached (media_kit tak zistí koniec – inventár §1 bod 5)
            s.eof = true;
            let t = s.teraz();
            s.p.pauza(t);
            s.hodiny.zastav(true);
            self.pauza = true;
            self.k.aktualizuj(vec![
                ("pause", Hodnota::Priznak(true)),
                ("eof-reached", Hodnota::Priznak(true)),
                ("core-idle", Hodnota::Priznak(true)),
            ]);
        } else {
            self.zatvor(DovodKonca::Koniec, 0);
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::video::SnimkaDekodera;
    use std::cell::{Cell, RefCell};

    /// Falošný dekodér (len popis) pre skúšky výberu dekodéra.
    #[derive(Debug)]
    struct Falosny(String);

    impl DekoderVidea for Falosny {
        fn popis(&self) -> String {
            self.0.clone()
        }

        fn posli(&mut self, _p: &PaketVidea) -> Result<bool, String> {
            Ok(true)
        }

        fn prijmi(&mut self, _najviac: usize) -> Result<Vec<SnimkaDekodera>, String> {
            Ok(Vec::new())
        }

        fn koniec_toku(&mut self) {}

        fn vycerpany(&self) -> bool {
            true
        }

        fn vyprazdni(&mut self) {}

        fn ma_obraz(&self) -> bool {
            true
        }
    }

    const HW: &str = "v4l2m2m (falošný)";
    const EBUSY: &str = "dekodér /dev/video0: Device or resource busy (os error 16)";

    /// Falošný V4L2 krabičky (H102): kodek vie (X96) alebo nie (RPi 3 B+ a HEVC); prvých `obsadene` otvorení zlyhá
    /// ako zariadenie, ktoré ešte drží predošlý prehrávač (EBUSY). Počíta pokusy, softvérové dekodéry a odstupy
    /// (bez skutočného spánku).
    #[derive(Default)]
    struct FalosnyV4l2 {
        vie: bool,
        obsadene: Cell<u32>,
        pokusov: Cell<u32>,
        softverov: Cell<u32>,
        odstupy: RefCell<Vec<Duration>>,
    }

    impl FalosnyV4l2 {
        fn x96(obsadene: u32) -> FalosnyV4l2 {
            FalosnyV4l2 { vie: true, obsadene: Cell::new(obsadene), ..Default::default() }
        }
    }

    impl ZdrojDekoderov for FalosnyV4l2 {
        fn v4l2_vie(&self, tok: TokVidea) -> Result<(), String> {
            if self.vie { Ok(()) } else { Err(format!("hardvérový dekodér {tok:?} nie je")) }
        }

        fn v4l2(&self, tok: TokVidea, _rozmer: (u32, u32)) -> Result<Box<dyn DekoderVidea>, String> {
            self.pokusov.set(self.pokusov.get() + 1);
            self.v4l2_vie(tok)?;
            if self.obsadene.get() > 0 {
                self.obsadene.set(self.obsadene.get() - 1);
                return Err(EBUSY.into());
            }
            Ok(Box::new(Falosny(HW.into())))
        }

        fn softver(&self, tok: TokVidea) -> Result<Box<dyn DekoderVidea>, String> {
            self.softverov.set(self.softverov.get() + 1);
            Ok(Box::new(Falosny(format!("sw-{tok:?} vlakien=4"))))
        }

        fn cakaj(&self, odstup: Duration) {
            self.odstupy.borrow_mut().push(odstup);
        }
    }

    /// Výber pre HEVC 1080p cez falošný V4L2: (popis dekodéra, riadky záznamu).
    fn vyber(volba: &str, hwdec_no: bool, z: &FalosnyV4l2) -> (String, Vec<String>) {
        let mut riadky = Vec::new();
        let d = vyber_dekoder(volba, hwdec_no, TokVidea::Hevc, (1920, 1080), z, &mut |_, t| {
            riadky.push(t.to_string())
        });
        (d.popis(), riadky)
    }

    /// H102 (nález H100 bod 4A): `hwdec=no` od aplikácie nepustí softvér, keď krabička kodek vie (X96: HEVC
    /// 1080p/4K na 4 jadrách = teplo) – hardvérový dekodér ostáva s riadkom záznamu; výslovná voľba
    /// `lyra-dekoder=sw` (skúšky) ostáva softvér; krabička bez kodeku V4L2 dostane softvér ako doteraz.
    #[test]
    fn h102_hwdec_no_chladny_system() {
        let x96 = FalosnyV4l2::x96(0);
        let (popis, riadky) = vyber("auto", true, &x96);
        assert_eq!(popis, HW, "{riadky:?}");
        assert_eq!(x96.softverov.get(), 0, "softvér sa ani neotvoril");
        assert_eq!(riadky, ["hwdec=no od aplikácie – hardvérový dekodér ostáva (chladný systém)"]);
        let (popis, riadky) = vyber("auto", false, &x96);
        assert_eq!(popis, HW);
        assert!(riadky.is_empty(), "{riadky:?}");
        // výslovná voľba pre skúšky
        let (popis, _) = vyber("sw", true, &x96);
        assert_eq!(popis, "sw-Hevc vlakien=4");
        assert_eq!((x96.pokusov.get(), x96.softverov.get()), (2, 1));
        // RPi 3 B+ (HEVC v V4L2 nie je): softvér hneď, bez pokusov a čakania
        for hwdec_no in [true, false] {
            let rpi3 = FalosnyV4l2::default();
            let (popis, riadky) = vyber("auto", hwdec_no, &rpi3);
            assert_eq!(popis, "sw-Hevc vlakien=4");
            assert!(rpi3.odstupy.borrow().is_empty());
            assert_eq!(riadky.len(), 1, "{riadky:?}");
            assert!(riadky[0].ends_with("softvérový dekodér sw-Hevc vlakien=4"), "{riadky:?}");
        }
    }

    /// H102 (nález H100 bod 4B): otvorenie V4L2 zlyhá dočasne (zariadenie drží predošlý prehrávač pri rýchlej
    /// zmene filmu) – ďalší pokus s odstupom 200–500 ms; softvér až keď zlyhajú všetky pokusy (riadok s dôvodom).
    #[test]
    fn h102_v4l2_obsadeny_opakovanie() {
        let z = FalosnyV4l2::x96(2);
        let (popis, riadky) = vyber("auto", false, &z);
        assert_eq!(popis, HW, "{riadky:?}");
        assert_eq!((z.pokusov.get(), z.softverov.get()), (3, 0));
        let odstupy = z.odstupy.borrow().clone();
        assert_eq!(odstupy.len(), 2);
        assert!(odstupy.iter().all(|o| (200..=500).contains(&o.as_millis())), "{odstupy:?}");
        assert!(riadky[0].starts_with(EBUSY) && riadky[0].contains("nový pokus"), "{riadky:?}");
        assert!(riadky.last().unwrap().contains("otvorený na 3. pokus"), "{riadky:?}");
        // to isté s hwdec=no a s výslovnou voľbou v4l2
        for (volba, hwdec_no) in [("auto", true), ("v4l2", false), ("v4l2", true)] {
            let z = FalosnyV4l2::x96(1);
            assert_eq!(vyber(volba, hwdec_no, &z).0, HW, "{volba} {hwdec_no}");
            assert_eq!((z.pokusov.get(), z.softverov.get()), (2, 0), "{volba} {hwdec_no}");
        }
        // stále obsadené: po všetkých pokusoch softvér s dôvodom (spolu najviac ~1 s čakania)
        for hwdec_no in [true, false] {
            let z = FalosnyV4l2::x96(100);
            let (popis, riadky) = vyber("auto", hwdec_no, &z);
            assert_eq!(popis, "sw-Hevc vlakien=4");
            assert_eq!(z.pokusov.get() as usize, OPAKOVANIE_V4L2.len() + 1);
            let spolu: Duration = z.odstupy.borrow().iter().sum();
            assert!(spolu <= Duration::from_millis(1500), "{spolu:?}");
            let posledny = riadky.last().unwrap();
            assert!(posledny.starts_with(EBUSY), "{riadky:?}");
            assert!(posledny.ends_with("– softvérový dekodér sw-Hevc vlakien=4"), "{riadky:?}");
        }
        // výslovná voľba v4l2: po všetkých pokusoch bez obrazu (softvér nie)
        let z = FalosnyV4l2::x96(100);
        let (popis, riadky) = vyber("v4l2", false, &z);
        assert_eq!(popis, "bez obrazu");
        assert_eq!(z.softverov.get(), 0);
        assert!(riadky.last().unwrap().ends_with("video bez obrazu"), "{riadky:?}");
    }

    #[test]
    fn casy_volieb_start_end() {
        assert_eq!(cas_volby("none", Some(10.0)), None);
        assert_eq!(cas_volby("12.500", Some(100.0)), Some(12.5));
        assert_eq!(cas_volby("-10", Some(100.0)), Some(90.0));
        assert_eq!(cas_volby("25%", Some(100.0)), Some(25.0));
        assert_eq!(cas_volby("25%", None), None);
        assert_eq!(cas_volby("1:30", None), Some(90.0));
    }

    #[test]
    fn virtualne_hodiny_pauza_a_rychlost() {
        let mut h = VirtualneHodiny::nove(true, 1.0);
        let a = h.teraz();
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(h.teraz(), a, "v pauze čas stojí");
        h.zastav(false);
        h.rychlost(4.0);
        std::thread::sleep(Duration::from_millis(20));
        assert!(h.teraz() - a >= 70_000_000, "4× rýchlejšie");
    }
}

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
//!   (chladnejšie, R158). **H351:** `obnova_filmu=60` (predvolene pri obraze u používateľa na Amlogic) – film
//!   23,976/24 snímok/s v 1080p 60 Hz (59,94 Hz) s rozvrhom 3:2 podľa hodín zvuku (`kms::rezim_filmu`).
//! - **Žiadna kópia obrazu:** procesor snímku nečíta ani nekopíruje – dekodér zapisuje do pamäte, ktorú číta obvod
//!   obrazu. Procesor len rozoberá kontajner a odovzdáva pakety (~1 MB/s pri bežnom filme).
//! - **Zvuk (A7):** schopnosti televízora z EDID (CTA-861) a výstupu ALSA → jadro prehrávania vyberie cestu (PCM,
//!   prevod na stereo); zápis bez blokovania, buffer ~0,5 s dopĺňaný pri polovici; na RPi podrámce IEC 60958.
//! - **Hodiny:** so zvukom hodiny zo zvuku (meranie oneskorenia zariadenia, R5c), bez zvuku monotónne hodiny od
//!   prvej snímky z časov obnovenia DRM – rozhodne jadro prehrávania (R5d, L6).
//! - **Oddelený proces** (`klic --prehraj`, spúšťa ho KLÍČ cez `/proc/self/exe` ako hybrid, R400): chyba alebo pád
//!   pri cudzom súbore nikdy nezastaví správcu systému (proces 1) ani strážny časovač.
//!
//! Výstup na stdout – riadky v pevnom tvare (rozoberá ich KLÍČ a E v prehľade):
//! ```text
//! FILM_OBRAZOVKA karta_ms=<n|-> modeset=ano|nie [dovod=<slovo>] commit_ms=<n|->   (H66: pred riadkom FILM)
//! FILM verzia=1 subor=<meno> kontajner=<f> tok=<H264|HEVC> video=<š>x<v> fps=<x.xxx> dekoder=<ovládač> rezim=<š>x<v>@<hz> ciel=<x>,<y>,<š>x<v> monotonne=ano|nie zvuk=<popis> zmiesanie=pred_bankou|po_banke|- zvuk_kodek=<eac3|ac3|aac …|-> kanaly=<n|-> dekoder_zvuku=vlastny|priechod|vonkajsi|-   (H146, H229)
//! FILM_ZVUK zariadenie=<pcm> nastavenie=<popis> ramcov=<n od posledného posunu> podteceni=<n> oneskorenie_ms=<najviac> ramcov_spolu=<n> pauza_zariadenia=ano|nie pauz_zariadenim=<n> pauz_programom=<n> chyb_pauzy=<n> zaseknuti=<n> obmedzenych=<n> zmiesanie=pred_bankou|po_banke|- dekoder=<kodek|priechod|vonkajsi> ms_na_s=<ms na 1 s zvuku> budeni_s=<dávok za 1 s> odmietnutych=<paketov zvuku> dialnorm=<1–31|-> zisk_db=<zosilnenie podľa dialnorm|->   (H118, H146, H229, H233, H332)
//! FILM_VYSLEDOK cas_s=<x.x> prvy_obraz_ms=<n> paketov=<n> dekodovanych=<n> zobrazenych=<n> vynechanych=<n> opakovanych=<n> skratenych=<n> odchylka_ms=<priemer>/<najviac> chybnych=<n> zmien_zdroja=<n> teplota=<od>-<do> zahodenych=<n> obnoveni=<n> bez_snimky=<n> dvojitych=<n> neznamych=<n> preskocenych=<n> priklady=<vrátená→najstaršia,…> neprijatych=<n> poradie_od=<n|-> stav=ok|chyba
//! FILM_REZIM obnova=<hz> rezim=<š>x<v> fps=<x.xxx|?> volba=podla_filmu|60|50 zdroj=nastavenie|pouzivatel_amlogic|predvolene dovod=<podla_filmu|60_3_2|60|50_2_2|50|film_ine|fps_neznama|video_4k|vystup_4k|bez_60hz|bez_50hz>   (H351)
//! FILM_PLYNULOST_USEK cas_s=<s> obnova=<Hz> vynechanych=<n> … cakajucich_min=<n|-> obnov_viac_udalosti=<n> skokov_hodin=<n> kolo_najviac_ms=<n>   (H351: každých 10 s – `plynulost`)
//! FILM_ZASOBA buffrov=<n> ziadane=<n> min=<n> navyse=<n> rozmer=<š>x<v> naspat=ano|nie   (H351: buffre snímok meson-vdec pri zmene zdroja)
//! FILM_PLYNULOST obnova=<hz> dovod=<…> zobrazenych=<n> vynechanych=<n> odlozenych=<n> vynechanych_promile=<‰>   (H351: pred FILM_VYSLEDOK)
//! FILM_CHYBA <text>              (prehrávanie skončilo – hostiteľ zastaví a vráti obrazovku)
//! FILM_UPOZORNENIE <text>        (H51b: prehrávanie pokračuje – len do záznamu: OSD, titulky, riadok od hostiteľa)
//! FILM_OTVARA najviac_s=<n>      (H51b: prúd – stanica sa otvára najviac n s; poistka KLÍČA počká)
//! FILM_SW obr/s=<x.x> vynechanych=<n> teplota=<t> uroven=<…> …   (H50, H61: softvérový HEVC a H.264, každých 10 s – `prehravac_sw`)
//! FILM_SIET opakovani=<n> dns_z_pamate=<n> dns_zastarane=<n> dns_chyb=<n> dns_vlastny=<n> dns_c=<n> dns_spolocne=<n> spojeni_nove=<n> spojeni_znova=<n> tls_chacha=<n> tls_aes=<n> aes_hw=0|1   (H52, H54, H55, H56: S3 a stanica, pred FILM_VYSLEDOK)
//! FILM_TEPLO cast=usek|celok cas_s=<s> teplota=… takt_mhz=<min>/<priemer>/<max> strop_mhz=… strazca=ano|nie cpu_pct=… …   (H81: `meranie_filmu`)
//! FILM_ZVUK_HLADUJE ms=<fronta zvuku prázdna> cas_ms=<poloha> diera=ano|nie   (H111: zariadenie dohralo, zvuk nejde – obraz ide ďalej)
//! FILM_ZVUK_OBNOVENY po_ms=<hladovanie> zahodene_ms=<zvuk pred hodinami> stalo_ms=<hodiny stáli – nebol ani obraz> odchylka_ms=<zvuk − hodiny pri prevzatí>   (H111)
//! FILM_SPANOK uspany=ano po_ms=<n> kopia_ms=<n|-> osd=ano|nie hlavna=<…> zdroj=siet|subor | uspany=nie dovod=<…> | prebudenie=pokracuj|posun spal_ms=<n> zdroj=siet|subor | obnova_ms=<n>   (H136: pauza – dekodér meson-vdec zastavený, `spanok_dekodera`; H497: po 10 min, horúca krabička skôr)
//! FILM_POKRACOVANIE pauza_s=<n> spanok=ano|nie obraz_ms=<n|-> zvuk_ms=<n|-> spat_ms=<n> budeni_za_s=<x.x> zdroj=siet|subor   (H497: od stlačenia po prvú novú snímku a prvú zahranú vzorku – `pokracovanie`)
//! FILM_DRZANIE upratanie snimka=dekoder|kopia|ziadna   (H141: koniec stanice alebo `PONECHAJ_OBRAZ` – čo ostane na rovine videa)
//! FILM_POSUN ciel_ms=<n> od_ms=<n|-> stlaceni=<n> snimok_znova=<n> kopia_ms=<n|->   (H148: kopia_ms – posledná snímka ostala na obrazovke namiesto čiernej)
//! FILM_POSUN_OBRAZ po_ms=<n>   (H148: kópia z posunu nahradená novou snímkou – ako dlho stál obraz po posune)
//! FILM_POSUN_KOPIA chyba=<slovo>   (H148: kópia sa nepodarila – po posune čierna ako predtým)
//! FILM_START otvorene_ms=<n> dekoder_ms=<n> zdroj_ms=<n|-> dekodovana_ms=<n|-> obraz_ms=<n> sive=<n>   (H171: rozpis štartu, raz)
//! FILM_CISTY_ZACIATOK skrytych=<n> ms=<n> dovod=cista|lehota|chyba   (H171: stanica – sivé snímky dekodéra skryté)
//! FILM_BRANA dovod=start|posun|nespojitost|bez_obrazu druh=idr|cra|bla|irap|recovery|i|kluc|poistka cakanie_na_idr_ms=<n> zahodenych=<n> vlozene_sady=ano|nie restart_dekodera=ano|nie restartov=<n> zdroj=index|segment|prud cakanie_na_udaje_ms=<n> kluc_po_ms=<n|->   (H74, H148: `brana_dekodera`)
//! ```
//!
//! H81 (A, 8. 12. 2026): `FILM_TEPLO` každých 30 s počas filmu (slučka hardvérového dekodéra) a `cast=celok` za celý
//! film pred `FILM_ZVUK` – takt jadier, strop strážcu, čas procesora, práca jadra prehrávania (čítanie kontajnera,
//! zvuk, zmiešanie), najdlhšie kolo slučky a OSD, zahodené snímky podľa dôvodu (posun, brána, plná fronta); do
//! `FILM_VYSLEDOK` pred `stav=` súhrn `takt_mhz=<min>/<priemer>/<max> strazca=ano|nie cpu_pct=<n>`.
//!
//! H52 (A, 7. 12. 2026): `FILM_SIET` – za film (S3, stanica IPTV) počet opakovaní po dočasnej chybe siete (preklad
//! mena, požiadavka, segment HLS, nové spojenie), prekladov z pamäte procesu, prekladov poslednou známou adresou
//! po zlyhaní servera DNS a neúspešných prekladov ([`riadok_siete`]); len čísla – nikdy mená serverov ani adresy.
//! H55: navyše preklady vlastným prekladačom (`dns_vlastny`), knižnicou C (`dns_c` – v KLÍČI len po neúspechu
//! vlastného) a platné preklady prevzaté zo spoločnej pamäte procesov od Domova (`dns_spolocne`).
//! H54: `spojeni_nove` / `spojeni_znova` – nové spojenia (TCP, pri `https://` s výmenou TLS) a požiadavky na znovu
//! použitom spojení z bazéna (`orchidea_siet::bazen`); pri HLS má `spojeni_znova` rásť so segmentmi a `spojeni_nove`
//! ostať malé.
//! H56: `tls_chacha` / `tls_aes` – nové spojenia TLS podľa sady, ktorú zvolil server (ChaCha20-Poly1305 alebo
//! AES-GCM); `aes_hw=1`, keď AES-GCM počítajú inštrukcie procesora (ARMv8 Crypto – X96, Odroid C4, RPi 5),
//! `aes_hw=0` softvér v konštantnom čase (RPi 3, RPi 4/400).
//!
//! H50 (A, 7. 12. 2026): HEVC na doske bez hardvérového HEVC (03, 05, 06) dekóduje vlastný softvérový dekodér
//! (vlákno B) – `dekoder=sw-hevc vlakien=<n>` v riadku `FILM`; výber v [`vyber_dekodera`], slučka v `prehravac_sw`.
//! H61 (A, 7. 12. 2026): to isté pre H.264 bez hardvérového H.264 (06 RPi 5) – `dekoder=sw-h264 vlakien=<n>`.
//!
//! H146 (A, 9. 12. 2026): `zmiesanie=` v riadkoch `FILM` (pri štarte) a `FILM_ZVUK` (na konci) – kde sa zvuk
//! zmiešava na stereo: `pred_bankou` (dekodér pred IMDCT – AC-3 H124 vždy, AAC 5.1 len na X96 podľa rozhodnutia
//! vlastníka 9. 12. – [`volby_prehravania`]), `po_banke` (prevodník HDMI po dekódovaní všetkých kanálov), `-`
//! (nezmiešava sa).
//!
//! H66 (A, 7. 12. 2026): film v režime, v ktorom CRTC už beží (Domov 1080p50 a video 50 snímok/s alebo bez známej
//! frekvencie – `rezim_pre_video` vyberie najnižšiu od 50 Hz), sa otvorí bez zmeny režimu – `Kms::nastav` nastaví
//! len rovinu; `FILM_OBRAZOVKA` hlási čas otvorenia karty a `modeset=ano dovod=…|nie` s časom commitu.

use crate::brana_dekodera::{Brana, StrazObrazu, ZDROJ_INDEX, ZDROJ_PRUD, ZDROJ_SEGMENT};
use crate::kms::{self, Kms, SnimkaKms};
use crate::ovladac::Prikaz;
use crate::pokracovanie;
use crate::pretacanie::{CasovaOs, PauzaBezZvuku, Pretacanie};
use crate::spanok_dekodera::{self, Prebudenie};
use crate::strazca_slucky::{Etapa, StrazcaSlucky};
use crate::sys;
use crate::v4l2::{self, PrudDekodera, UdalostDekodera};
use crate::zaciatok_obrazu::{self, ZaciatokObrazu};
use crate::zvuk::film::{PrudZvuku, VystupZvuku};
use orchidea_media::kontajner::{self, Kontajner, Posun};
use orchidea_media::limity::Limity;
use orchidea_media::prehravanie::{Posunute, Prehravanie, PrijatieSnimky, UdalostZvuku, VolbyPrehravania};
use orchidea_media::r5::{Obnova, SchopnostiHdmi, TokVidea};
use orchidea_media::stopa::DruhStopy;
use orchidea_media::zdroj::SuborovyZdroj;
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

/// Skúšobný film medzi skúšobnými médiami (CI: H.264 High 1080p 23,976 snímok/s so zvukom, `sklenik.yml`) – A18:
/// v systéme v pamäti (starší balík, systém z karty) alebo overená kópia z 2. oddielu karty ([`crate::media::priprav`]).
pub const SKUSOBNY_FILM: &str = "film/film_a6.mkv";

const POLLIN: i16 = 1;
const POLLPRI: i16 = 2;
const POLLOUT: i16 = 4;
const POLLERR: i16 = 8;

/// **H195:** najviac chybných paketov obrazu za jedno kolo slučky – zdroj, ktorý vracia len chyby, kolo nezasekne
/// (predtým `while` bez konca: žiadny výstup, žiadny príkaz, 100 % jadra).
const CHYB_V_KOLE: u32 = 64;
/// **H195:** chybné pakety obrazu po sebe bez jediného dobrého → film skončí chybou (hostiteľ vráti obrazovku).
const CHYB_PO_SEBE: u32 = 4096;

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
    /// A8: príkazy ovládača počas filmu.
    pub pauz: u32,
    pub posunov: u32,
    /// **B 25. 12.:** časy posunov za film (riadok `FILM_POSUN_SUHRN` – aj do čiernej skrinky u používateľa).
    pub suhrn_posunov: crate::suhrn_posunov::SuhrnPosunov,
    /// Rozbor A6 (X96 29. 11.: zobrazených 526 z ~700): snímky zahodené hneď pri príchode z dekodéra (plná fronta,
    /// pred cieľom posunu), udalosti obnovenia displeja, obnovenia bez novej snímky, chyby zápisu na rovinu.
    pub zahodenych: u64,
    pub obnoveni: u64,
    pub bez_snimky: u64,
    /// Z `zahodenych`: dekodér vrátil snímku s časovou značkou, ktorá už čaká alebo je na obrazovke (X96 30. 11.:
    /// zahodených ≈ obnovení bez snímky – hypotéza: meson-vdec opakuje značku, iná snímka potom chýba). Zmerané
    /// 30. 11. 10:02: 0 → hypotéza neplatí.
    pub dvojitych: u64,
    /// Snímky, ktoré dekodér vrátil so značkou, ktorá nepatrí žiadnemu paketu, za ktorý snímka ešte neprišla
    /// (už vrátená alebo neznáma) – priradené najstaršiemu takému paketu podľa času zobrazenia (stavový dekodér vracia
    /// snímky v poradí zobrazenia). **Oprava 1. 12. (A):** do 1. 12. zoznam paketov orezával najstaršie nad 64 – práve
    /// tie, ktoré mali prísť ďalej; preto `neznamych` ≈ všetky snímky aj na RPi 3 (689 zobrazených) a priradenie
    /// v df03d28 dávalo snímkam čas o ~64 paketov dopredu (zastavenie X96 na 38 snímkach). Rozbor X96 bol chybný.
    pub premapovanych: u64,
    /// Prvých 6 takých snímok „vrátená značka→priradený paket“ (vzor chyby dekodéra).
    pub priklady_neznamych: Vec<String>,
    /// Pakety, za ktoré dekodér snímku nevrátil (nad 512 v zozname čakajúcich).
    pub preskocenych: u64,
    /// Výbery jadra prehrávania, ktoré sa nepodarilo zobraziť (chyba prepnutia, snímka bez rámca) – stav jadra sa
    /// vrátil ako pred výberom (`Prehravanie::vyber_neprijaty`, D 30. 11.), nič sa nestratí.
    pub neprijatych: u64,
    /// Od ktorej vrátenej snímky (poradové číslo) sa značkám dekodéra neverí a každá snímka patrí najstaršiemu
    /// čakajúcemu paketu (X96 1. 12. 12:24, e43b2b1: od ~90. snímky vracia meson-vdec značky o 17–37 paketov staré;
    /// pre meson-vdec od 0).
    pub poradie_od: Option<u64>,
    /// H81: takt jadier, zásah strážcu a čas procesora za film (`meranie_filmu`) – polia pred `stav=`.
    pub zataz: Option<crate::meranie_filmu::SuhrnZataze>,
    /// H111: hladovania zvuku za film (riadky `FILM_ZVUK_HLADUJE` – najviac [`NAJVIAC_RIADKOV_HLADU`]).
    pub hladovani: u32,
    /// **H171:** časy štartu od začiatku prehrávania (ms) do riadku `FILM_START` – kontajner otvorený (stanica:
    /// zoznamy HLS a prvý segment), dekodér otvorený, prvá zmena zdroja (snímky dekodéra pripravené), prvá snímka
    /// z dekodéra
    pub start_otvorene_ms: Option<u64>,
    pub start_dekoder_ms: Option<u64>,
    pub start_zdroj_ms: Option<u64>,
    pub start_dekodovana_ms: Option<u64>,
}

impl Vysledok {
    /// **H171:** riadok rozpisu štartu (raz, pri prvej zobrazenej snímke):
    /// `FILM_START otvorene_ms=<n> dekoder_ms=<n> zdroj_ms=<n|-> dekodovana_ms=<n|-> obraz_ms=<n> sive=<n>` – kde sa
    /// míňa čas od žiadosti po prvý obraz (body 33, 34 skúšky 9. 12.: prepnutie stanice 1,3–1,9 s, číslom ~5 s).
    pub fn riadok_startu(&self, sive: u32) -> String {
        let ms = |x: Option<u64>| x.map_or("-".into(), |m| m.to_string());
        format!(
            "FILM_START otvorene_ms={} dekoder_ms={} zdroj_ms={} dekodovana_ms={} obraz_ms={} sive={sive}",
            ms(self.start_otvorene_ms),
            ms(self.start_dekoder_ms),
            ms(self.start_zdroj_ms),
            ms(self.start_dekodovana_ms),
            ms(self.prvy_obraz_ms)
        )
    }
}

/// H111: najviac hladovaní zvuku za film s riadkami `FILM_ZVUK_HLADUJE` / `FILM_ZVUK_OBNOVENY` (zvuk, ktorý ide len
/// po kúskoch, nezahltí denník).
pub const NAJVIAC_RIADKOV_HLADU: u32 = 20;

/// H111: riadok denníka pri prechode hladovania zvuku (jadro prehrávania – `Prehravanie::udalosti_zvuku`).
pub fn riadok_hladu(u: UdalostZvuku) -> String {
    let ms = |ns: i64| ns.div_euclid(1_000_000);
    match u {
        UdalostZvuku::Hladuje { prazdna_ns, cas_ns } => format!(
            "FILM_ZVUK_HLADUJE ms={} cas_ms={} diera={}",
            ms(prazdna_ns),
            ms(cas_ns),
            if prazdna_ns == 0 { "ano" } else { "nie" }
        ),
        UdalostZvuku::Obnoveny { po_ns, zahodene_ns, stalo_ns, odchylka_ns } => format!(
            "FILM_ZVUK_OBNOVENY po_ms={} zahodene_ms={} stalo_ms={} odchylka_ms={}",
            ms(po_ns),
            ms(zahodene_ns),
            ms(stalo_ns),
            ms(odchylka_ns)
        ),
    }
}

/// H111: riadky prechodov hladovania zvuku od posledného kola (slučka hardvérového aj softvérového dekodéra) – raz
/// na prechod, najviac [`NAJVIAC_RIADKOV_HLADU`] hladovaní za film.
pub(crate) fn hlas_hladu(p: &mut Prehravanie, v: &mut Vysledok) {
    for u in p.udalosti_zvuku() {
        if matches!(u, UdalostZvuku::Hladuje { .. }) {
            v.hladovani = v.hladovani.saturating_add(1);
        }
        if v.hladovani <= NAJVIAC_RIADKOV_HLADU {
            println!("{}", riadok_hladu(u));
        }
    }
}

impl Vysledok {
    pub fn riadok(&self, stav: &str) -> String {
        let t = |x: Option<f64>| x.map_or("?".into(), |t| format!("{t:.1}"));
        format!(
            "FILM_VYSLEDOK cas_s={:.1} prvy_obraz_ms={} paketov={} dekodovanych={} zobrazenych={} vynechanych={} \
             opakovanych={} skratenych={} odchylka_ms={:.1}/{:.1} chybnych={} zmien_zdroja={} teplota={}-{} \
             zahodenych={} obnoveni={} bez_snimky={} dvojitych={} neznamych={} preskocenych={} priklady={} \
             neprijatych={} poradie_od={}{} stav={stav}",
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
            self.zahodenych,
            self.obnoveni,
            self.bez_snimky,
            self.dvojitych,
            self.premapovanych,
            self.preskocenych,
            if self.priklady_neznamych.is_empty() {
                "-".to_string()
            } else {
                self.priklady_neznamych.join(",")
            },
            self.neprijatych,
            self.poradie_od.map_or("-".into(), |n| n.to_string()),
            self.zataz.map_or(String::new(), |z| z.polia()),
        )
    }
}

/// H81: počty filmu pre `FILM_TEPLO` (rozdiel za úsek) – zobrazené a vynechané z jadra prehrávania.
pub(crate) fn pocty_filmu(p: &Prehravanie, v: &Vysledok) -> crate::meranie_filmu::PoctyFilmu {
    let st = p.stav(sys::monotonny_ns());
    crate::meranie_filmu::PoctyFilmu {
        posunov: u64::from(v.posunov),
        dekodovanych: v.dekodovanych,
        zobrazenych: st.synchronizacia.zobrazenych,
        vynechanych: st.synchronizacia.vynechanych,
        bez_snimky: v.bez_snimky,
        zahodenych: v.zahodenych,
        // H141 (nález H140 D2): úsek s pauzou strážcu nezníži základ obnovení bez snímky
        pauz: u64::from(v.pauz),
        pauza: st.pauza,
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

/// Softvérový dekodér HEVC v prehrávači filmu. **H50 (A, 7. 12. 2026): zapojený** (`prehravac_sw`) – HEVC bez
/// hardvérového dekodéra (03, 05, 06) dekóduje vlastný dekodér B v prehrávači; profil S3 (R430, `s3::profil`) preto
/// hlási HEVC aj na doskách bez hardvérového HEVC podľa tabuľky dosiek v `s3`.
pub const SOFTVEROVY_HEVC: bool = true;

/// H61 (A, 7. 12. 2026): softvérový dekodér **H.264** (vlákno B, `orchidea_h264_dekoder`) v prehrávači filmu –
/// H.264 bez hardvérového H.264 (06 RPi 5; inde, keď dekodér V4L2 H.264 chýba) ide tou istou slučkou ako HEVC
/// (`prehravac_sw`); profil S3 hlási H.264 podľa tabuľky dosiek v `s3`, kde ho hardvér nedáva.
pub const SOFTVEROVY_H264: bool = true;

/// H50, H61: ktorým dekodérom pôjde video – hardvér V4L2 (tok ho vie), inak softvérom.
enum CestaVidea {
    Hw(sklenik_v4l2::Dekoder),
    /// H61: softvérový dekodér (HEVC alebo H.264) s počtom vlákien dekódovania.
    Sw(crate::prehravac_sw::Kodek, usize),
}

/// H61: kodek, ktorý prehrávač vie dekódovať softvérom ([`SOFTVEROVY_HEVC`], [`SOFTVEROVY_H264`]).
pub fn softverovy_kodek(tok: TokVidea) -> Option<crate::prehravac_sw::Kodek> {
    use crate::prehravac_sw::Kodek;
    match tok {
        TokVidea::Hevc if SOFTVEROVY_HEVC => Some(Kodek::Hevc),
        TokVidea::H264 if SOFTVEROVY_H264 => Some(Kodek::H264),
        _ => None,
    }
}

/// H50, H61: výber dekodéra pre tok – hardvér má prednosť (chladnejší); HEVC a H.264 bez hardvéru pre tento kodek
/// softvérom ([`softverovy_kodek`]); inak `None` (iné kodeky).
fn vyber_dekodera(tok: TokVidea, hw: Option<sklenik_v4l2::Dekoder>) -> Option<CestaVidea> {
    let f = fourcc(tok)?;
    match hw.filter(|d| d.vie(f)) {
        Some(d) => Some(CestaVidea::Hw(d)),
        None => softverovy_kodek(tok).map(|k| CestaVidea::Sw(k, k.vlakien())),
    }
}

/// **Jedno miesto:** štvorznaky V4L2, ktoré prehrávač filmu s týmto dekodérom naozaj prehrá – kodek musí mať
/// [`fourcc`] (tok R5a) a dekodér ho musí ponúkať, presne ako pri výbere stopy v [`prehraj_vnutro`]. Bez dekodéra
/// (`None` – staré jadro, ovládač chýba) nič. Profil S3 z toho skladá, čo krabička hlási serveru.
pub fn hardverove_kodeky(dekoder: Option<&sklenik_v4l2::Dekoder>) -> Vec<u32> {
    let Some(d) = dekoder else { return Vec::new() };
    [TokVidea::H264, TokVidea::Hevc].into_iter().filter_map(fourcc).filter(|&f| d.vie(f)).collect()
}

/// H66: riadok `FILM_OBRAZOVKA karta_ms=<n|-> modeset=ano|nie [dovod=<slovo>] commit_ms=<n|->` – otvorenie karty
/// (`-` = otvorená z predošlej stanice) a nastavenie režimu pre video (`modeset=nie` = len rovina, televízor sa
/// nesynchronizuje znova; `commit_ms=-` = ten istý režim v tom istom procese – nič sa nenastavovalo).
/// **H351:** snímok navyše pre zásobu pred zobrazením – meson-vdec drží referencie + 5 snímok (sklenik_h264.c,
/// `amvdec_src_change(…, referencie + 5)`), takže pri 1080p a strope 12 ostávali prehrávaču len 2 (zobrazená
/// a prepínaná) – žiadna čakajúca snímka vopred. Iné dekodéry (RPi) bez zmeny.
pub(crate) fn zasoba_snimok(ovladac: &str) -> u32 {
    if ovladac == "meson-vdec" { 4 } else { 0 }
}

/// **H351:** riadok `FILM_ZASOBA buffrov=<pridelené> ziadane=<n> min=<podľa dekodéra> navyse=<n> rozmer=<š>x<v>
/// naspat=ano|nie` – `naspat=ano`: jadro väčší počet odmietlo, ide doterajší.
pub(crate) fn riadok_zasoby(z: &sklenik_v4l2::Zasoba, sirka: u32, vyska: u32) -> String {
    format!(
        "FILM_ZASOBA buffrov={} ziadane={} min={} navyse={} rozmer={sirka}x{vyska} naspat={} (H351)",
        z.pridelene,
        z.ziadane,
        z.min,
        z.navyse,
        if z.naspat { "ano" } else { "nie" }
    )
}

/// **H351:** riadok `FILM_REZIM obnova=<Hz> fps=<x|?> volba=<podla_filmu|60|50> zdroj=<…> dovod=<…>`.
pub(crate) fn riadok_rezimu_filmu(
    r: &kms::Rezim,
    fps: Option<f64>,
    volba: sklenik_karta::ObnovaFilmu,
    zdroj: &str,
    dovod: &str,
) -> String {
    format!(
        "FILM_REZIM obnova={:.3} rezim={}x{} fps={} volba={} zdroj={zdroj} dovod={dovod} (H351)",
        r.obnova,
        r.sirka,
        r.vyska,
        fps.map_or("?".into(), |f| format!("{f:.3}")),
        volba.slovo()
    )
}

/// **H351:** riadok na konci filmu `FILM_PLYNULOST obnova=<Hz> dovod=<…> zobrazenych=<n> vynechanych=<n>
/// odlozenych=<n> vynechanych_promile=<‰>` – to isté `vynechanych=` ako FILM_VYSLEDOK, s obnovou vedľa.
pub(crate) fn riadok_plynulosti(
    r: &kms::Rezim,
    dovod: &str,
    s: &orchidea_media::hodiny::StatistikaSynchronizacie,
) -> String {
    let spolu = s.zobrazenych + s.vynechanych;
    let promile = if spolu == 0 { 0.0 } else { s.vynechanych as f64 * 1000.0 / spolu as f64 };
    format!(
        "FILM_PLYNULOST obnova={:.3} dovod={dovod} zobrazenych={} vynechanych={} odlozenych={} \
         vynechanych_promile={promile:.1} (H351)",
        r.obnova, s.zobrazenych, s.vynechanych, s.odlozenych
    )
}

fn riadok_obrazovky(karta: Option<Duration>, nastavenie: Option<kms::NastavenieObrazu>) -> String {
    let karta = karta.map_or_else(|| "-".to_string(), |k| k.as_millis().to_string());
    let nastavenie = nastavenie.map_or_else(|| "modeset=nie commit_ms=-".to_string(), |n| n.kluce());
    format!("FILM_OBRAZOVKA karta_ms={karta} {nastavenie}")
}

/// Schopnosti HDMI bez zvuku (televízor bez zvuku alebo výstup nejde) – jadro prehrávania potom ide len s obrazom
/// a s monotónnymi hodinami od prvej snímky.
fn bez_zvuku() -> SchopnostiHdmi {
    SchopnostiHdmi {
        formaty: Vec::new(),
        max_kanalov: 0,
        frekvencie: Vec::new(),
        max_bitov: 0,
        priechod_ac3: false,
        priechod_eac3: false,
        oneskorenie_tv_ns: None,
    }
}

/// **H305:** pri štarte filmu 4K nad toľkými °C sa odporučí ďalší film v 1080p (02 X96 bez chladiča: film 1080p
/// 58–61 °C, núdzový prah strážcu okolo 75 °C; 4K pridá teplo dekodéra a pamäte DDR – nezmerané [H]).
pub const PRAH_4K_C: f32 = 68.0;

/// **H309:** farby videa – z kontajnera (Matroska `Colour`, MP4 `colr`), a keď ich nehlási (2 = nevedno), zo SPS
/// v konfigurácii kodeku (VUI – `orchidea_media::sps`): (prenos, základné farby) podľa ITU-T H.273.
fn farby_videa(stopa: &orchidea_media::stopa::Stopa) -> (u8, u8) {
    let z_kontajnera = stopa.video.map(|p| p.farba).filter(|f| f.prenos != 2);
    let f = z_kontajnera
        .or_else(|| orchidea_media::sps::z_konfiguracie(&stopa.kodek, &stopa.konfiguracia).map(|p| p.farba));
    f.map_or((2, 2), |f| (f.prenos, f.zakladne))
}

/// **H309:** rozhodnutie o HDR na výstupe podľa EDID televízora ([`crate::hdr_vystup`]): (metadáta pre konektor,
/// riadok `FILM_HDR`); `None` = video SDR a nie 4K (bez riadkov). Riadok `EDID_HDR` hneď.
type HdrFilmu = Option<(Option<[u8; 32]>, String)>;

fn hdr_rozhodnutie(
    obrazovka: &Kms,
    stopa: &orchidea_media::stopa::Stopa,
    rezimy: &[kms::Rezim],
    uhd: bool,
    hlas: &dyn Fn(&str),
) -> HdrFilmu {
    use crate::hdr_vystup as h;
    let (prenos, zakladne) = farby_videa(stopa);
    if prenos != h::PRENOS_PQ && prenos != h::PRENOS_HLG && !uhd {
        return None;
    }
    let edid = obrazovka.edid().map(|e| h::edid_hdr(&e));
    let r2160: Vec<f64> = rezimy
        .iter()
        .filter(|r| (r.sirka, r.vyska) == (3840, 2160) && !r.prekladany)
        .map(|r| r.obnova)
        .collect();
    hlas(&edid.as_ref().map_or("EDID_HDR edid=nie (H309)".to_string(), |e| h::riadok_edid(e, &r2160)));
    let zapnute = crate::tv_obrazovka::novinka_karty("hdr");
    let (v, dovod) = h::rozhodni(prenos, edid.as_ref(), obrazovka.hdr_mozne(), zapnute);
    // H309b: statické metadáta zo SEI 137/144 v konfigurácii kontajnera (hvcC, Annex B) – inak všeobecné BT.2020
    let hevc = stopa.kodek == orchidea_media::stopa::Kodek::Hevc;
    let sei = if hevc {
        orchidea_hevc::hdr::MetadataSei::z_konfiguracie(&stopa.konfiguracia)
    } else {
        orchidea_hevc::hdr::MetadataSei::default()
    };
    if hevc && (prenos == h::PRENOS_PQ || prenos == h::PRENOS_HLG) {
        hlas(&orchidea_hevc::hdr::riadok_sei(&sei));
    }
    let meta = v.eotf().map(|e| {
        if sei.ma_staticke() {
            sei.deskriptor().blob(e)
        } else {
            h::blob_metadat(e, &h::StatickeMetadata::BT2020)
        }
    });
    // H309b: jadro s AVI BT.2020 pri HDR (`sklenik-hdmi-hdr.patch`) – „-“ = staré jadro
    // H325: jadro s maticou BT.2020 v prevode Y'CbCr → R'G'B' vysielača HDMI (bez nej majú farby HDR posunuté
    // odtiene – prevod maticou BT.709) – „-“ = jadro bez opravy
    let parameter = |meno: &str| {
        std::fs::read_to_string(format!("/sys/module/dw_hdmi/parameters/{meno}"))
            .map(|t| t.trim().to_string())
            .unwrap_or_else(|_| "-".into())
    };
    let (jadro, matica) = (parameter("sklenik_hdr_bt2020"), parameter("sklenik_hdr_matica"));
    let riadok = h::riadok_filmu(prenos, zakladne, edid.as_ref(), v, dovod).replace(
        " (H309)",
        &format!(
            " metadata={} jadro_bt2020={jadro} jadro_matica={matica} (H309)",
            if sei.ma_staticke() { "sei" } else { "vseobecne" }
        ),
    );
    Some((meta, riadok))
}

/// **H309:** metadáta HDR konektora podľa rozhodnutia (už nastavené so zmenou režimu = bez ďalšieho modesetu), film
/// SDR = metadáta preč; chyba jadra = obraz ako SDR, film beží ďalej.
fn hdr_vystupu(obrazovka: &mut Kms, hdr: HdrFilmu, hlas: &dyn Fn(&str)) {
    let (meta, riadok) = hdr.unwrap_or((None, String::new()));
    match obrazovka.nastav_hdr(meta.as_ref()) {
        Ok(_) if riadok.is_empty() => {}
        Ok(_) => hlas(&riadok),
        Err(e) if meta.is_some() => hlas(&format!("{riadok} udalost=chyba_jadra vystup_skutocny=sdr: {e}")),
        Err(e) => hlas(&format!("FILM_HDR vystup=sdr udalost=chyba_zrusenia: {e} (H309)")),
    }
}

/// **H305:** riadok denníka s odporúčaním nižšej kvality, keď film 4K štartuje nad [`PRAH_4K_C`]. Bežná núdzová
/// ochrana strážcu platí ďalej (film sa nepreruší).
pub fn odporucanie_4k(teplota: Option<f32>) -> Option<String> {
    let t = teplota.filter(|t| *t >= PRAH_4K_C)?;
    Some(format!(
        "FILM_4K_TEPLO teplota={t:.1} prah={PRAH_4K_C:.0} odporucanie=dalsi_film_1080p – krabička je teplá, ďalší \
         film radšej vo verzii 1080p (H305)"
    ))
}

/// A7: zvuk televízora (EDID) ∩ výstup ALSA. **H229:** cesta podľa EDID a voľby `zvuk_vystup`
/// ([`crate::cesta_zvuku`] – priechod, LPCM s viac kanálmi, stereo) a podklad pre dôvod v denníku.
fn schopnosti_zvuku(
    obrazovka: &Kms,
) -> (SchopnostiHdmi, Option<VystupZvuku>, String, crate::cesta_zvuku::Podklad) {
    schopnosti_zvuku_z_edid(obrazovka.edid())
}

/// EDID zapojeného výstupu HDMI zo sysfs (`/sys/class/drm/card*-HDMI-A-*/edid`) – bez obrazovky (len zvuk).
pub(crate) fn edid_zo_sysfs() -> Option<Vec<u8>> {
    let mut vystupy: Vec<_> = std::fs::read_dir("/sys/class/drm")
        .ok()?
        .flatten()
        .filter(|z| z.file_name().to_string_lossy().contains("-HDMI-A-"))
        .map(|z| z.path())
        .collect();
    vystupy.sort();
    vystupy.into_iter().find_map(|p| {
        let stav = std::fs::read_to_string(p.join("status")).ok()?;
        if stav.trim() != "connected" {
            return None;
        }
        std::fs::read(p.join("edid")).ok().filter(|e| e.len() >= 128)
    })
}

fn schopnosti_zvuku_z_edid(
    edid: Option<Vec<u8>>,
) -> (SchopnostiHdmi, Option<VystupZvuku>, String, crate::cesta_zvuku::Podklad) {
    let tv = edid.as_deref().and_then(crate::zvuk::film::zvuk_z_edid);
    // analógový (iný ako HDMI) výstup zvolený v Nastaveniach na TV (A, H26): EDID televízora sa ho netýka
    let analog = crate::zvuk::film::prednostny_vystup().filter(|m| !m.to_lowercase().contains("hdmi"));
    // H229: voľba `zvuk_vystup` z karty – raz za proces
    let volba = crate::cesta_zvuku::volba();
    // H239 (poistka c): priechod, ktorý na tomto televízore už zlyhal – karta sa číta len pri automatike
    // a televízore s AC-3 alebo E-AC-3
    let odtlacok = edid.as_deref().map(crate::cesta_zvuku::odtlacok_edid);
    let zlyhania = match (&odtlacok, volba) {
        (Some(o), sklenik_karta::ZvukVystup::Automaticky | sklenik_karta::ZvukVystup::Priechod)
            if crate::cesta_zvuku::tv_vie_priechod(tv.as_ref()) =>
        {
            zlyhania_priechodu(o)
        }
        _ => crate::cesta_zvuku::Zlyhania::default(),
    };
    // H274: variant pokusu bez NLPCM vypol prepínač jadra – pri štarte ďalšieho filmu späť, inak by automatika
    // priechod cez I2S nepovolila
    if let Some(r) = crate::pokus_priechodu::obnov_nlpcm(Path::new("/")) {
        println!("{r}");
    }
    // H261: úprava jadra NLPCM pre priechod cez I2S (S905X3) – jeden súbor sysfs pri štarte filmu
    let jadro_nlpcm = crate::cesta_zvuku::jadro_nlpcm();
    let mut podklad =
        crate::cesta_zvuku::Podklad { tv: tv.clone(), analog: false, volba, odtlacok, zlyhania, jadro_nlpcm };
    if tv.is_none() && analog.is_none() {
        return (bez_zvuku(), None, "nie(televízor nemá zvuk v EDID)".into(), podklad);
    }
    match crate::zvuk::film::najdi_vystup() {
        Ok(vy) => {
            podklad.analog = analog.as_deref() == Some(vy.meno.as_str());
            let povolenia = crate::cesta_zvuku::Povolenia::pre(volba, zlyhania, jadro_nlpcm);
            match schopnosti_vystupu(tv.as_ref(), &vy, analog.as_deref(), povolenia) {
                Some(mut s) => {
                    // H272: výstup HDMI cez I2S (S905X3) len v 32 bitoch – pri 16 bitoch zlé hodiny zvuku (CTS)
                    crate::zvuk_cesta::len_32_bitov_i2s(&mut s.formaty);
                    let popis = format!("{}({})", vy.zariadenie, vy.meno);
                    (s, Some(vy), popis, podklad)
                }
                None => (bez_zvuku(), None, "nie(televízor nemá zvuk v EDID)".into(), podklad),
            }
        }
        Err(e) => (bez_zvuku(), None, format!("nie({e})"), podklad),
    }
}

/// **H239 (poistka c):** priechod, ktorý na televízore s odtlačkom EDID `odtlacok` zlyhal (karta – `DOMOV/priechod`);
/// karta nejde = nič zapamätané (automatika skúsi priechod, poistky a, b ostávajú). Karta sa číta raz za proces
/// a televízor – stanice IPTV sa prepínajú v tom istom procese bez ďalšieho čítania ([`ZLYHANIA_PROCESU`]).
fn zlyhania_priechodu(odtlacok: &str) -> crate::cesta_zvuku::Zlyhania {
    let mut z = ZLYHANIA_PROCESU.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((o, x)) = z.as_ref()
        && o == odtlacok
    {
        return *x;
    }
    let x = crate::pocasie_domova::karta()
        .and_then(|k| crate::cesta_zvuku::citaj_zlyhania(&k, odtlacok).ok())
        .unwrap_or_default();
    *z = Some((odtlacok.to_string(), x));
    x
}

/// **H239:** zlyhania priechodu televízora (odtlačok EDID) v tomto procese – prečítané z karty a nové.
static ZLYHANIA_PROCESU: std::sync::Mutex<Option<(String, crate::cesta_zvuku::Zlyhania)>> =
    std::sync::Mutex::new(None);

/// **H239 (poistka c):** zapamätá zlyhanie priechodu `kodek` na tomto televízore – `vo_vlakne`: film sa spúšťa ďalej
/// (karta sa pripojí len na zápis slotu); inak hneď (prehrávač potom končí). **14. 12.:** dôvod `druh` = `alsa`
/// (nastavenie odmietol ovládač krabičky) sa televízoru nepripisuje – len do konca behu prehrávača, karta nie.
fn zapamataj_zlyhanie_priechodu(
    odtlacok: Option<&str>,
    kodek: &orchidea_media::Kodek,
    druh: &'static str,
    vo_vlakne: bool,
) {
    let (Some(o), k) = (odtlacok.map(str::to_string), kodek.clone()) else { return };
    // ďalšia stanica v tom istom procese už bez priechodu tohto formátu (bez čítania karty)
    {
        let mut z = ZLYHANIA_PROCESU.lock().unwrap_or_else(|e| e.into_inner());
        let mut x = z.as_ref().filter(|(p, _)| *p == o).map(|(_, x)| *x).unwrap_or_default();
        match k {
            orchidea_media::Kodek::Ac3 => x.ac3 = true,
            orchidea_media::Kodek::Eac3 => x.eac3 = true,
            _ => {}
        }
        *z = Some((o.clone(), x));
    }
    if !crate::cesta_zvuku::pripisat_televizoru(druh) {
        println!(
            "FILM_ZVUK_PAMAT priechod {} odmietol ovládač krabičky ({druh}) – do konca behu stereo, televízoru sa \
             nepripisuje",
            k.meno()
        );
        return;
    }
    let zapis = move || {
        let Some(karta) = crate::pocasie_domova::karta() else { return };
        match crate::cesta_zvuku::zapamataj_zlyhanie(&karta, &o, &k, druh) {
            Ok(true) => {
                println!("FILM_ZVUK_PAMAT priechod {} na tomto TV zlyhal – nabudúce stereo", k.meno())
            }
            Ok(false) => {}
            Err(e) => println!("FILM_UPOZORNENIE zvuk: zlyhanie priechodu sa nezapamätalo ({e})"),
        }
    };
    if vo_vlakne {
        let _ = std::thread::Builder::new().name("priechod-pamat".into()).spawn(zapis);
    } else {
        zapis();
    }
}

/// **H260 – takt VDEC_1 počas filmu:** druh obsahu a ochrana nižšieho taktu ([`crate::takt_dekodera::Strazca`]).
pub(crate) struct TaktFilmu {
    druh: String,
    strazca: crate::takt_dekodera::Strazca,
}

impl TaktFilmu {
    /// Ochrana zasiahla: parameter jadra späť na 666 MHz, druh do pamäte (proces hneď, karta vo vlákne), riadok
    /// denníka. H270: dekodér sa kvôli tomu počas filmu nereštartuje – takt platí od ďalšieho spustenia VDEC_1.
    /// **H323 (opatrenie 1b):** `nezhoda_fps` – vynechané snímky vysvetľuje frekvencia (časy paketov nesúhlasia
    /// s režimom, `FILM_FPS zhoda=nie`), nie dekodér: 666 MHz pre zvyšok filmu ostáva (poistka), ale do pamäte procesu
    /// ani karty sa nič nezapíše (17. 12. a 14. 12. tak vznikli falošné záznamy `h264_1920x1080@24`).
    fn vrat_plny(&mut self, n: &crate::takt_dekodera::Nestiha, nezhoda_fps: bool) {
        use crate::takt_dekodera as td;
        let zapis = td::zapis_parameter(0);
        let mhz = self.strazca.mhz();
        let chyba_zapisu = if zapis.is_err() { " chyba=zapis" } else { "" };
        if nezhoda_fps {
            println!("{} dovod_pamate=fps_nezhoda{chyba_zapisu}", td::riadok_nestiha(&self.druh, n, "nie"));
            return;
        }
        PAMAT_TAKTU.lock().unwrap_or_else(|e| e.into_inner()).push(self.druh.clone());
        let karta = crate::pocasie_domova::karta();
        println!(
            "{}{chyba_zapisu}",
            td::riadok_nestiha(&self.druh, n, if karta.is_some() { "karta" } else { "proces" }),
        );
        if let Some(k) = karta {
            let druh = self.druh.clone();
            let _ = std::thread::Builder::new().name("takt-pamat".into()).spawn(move || {
                if let Err(e) = td::zapamataj(&k, &druh, mhz) {
                    println!("FILM_UPOZORNENIE takt dekodéra: zlyhanie sa nezapamätalo na karte ({e})");
                }
            });
        }
    }
}

/// **H260:** druhy obsahu, pri ktorých nižší takt VDEC_1 v tomto procese nestíhal, a text pamäte z karty (prečítaný
/// raz za proces – stanice IPTV sa prepínajú v tom istom procese).
static PAMAT_TAKTU: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static PAMAT_TAKTU_KARTA: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// **H260 (zapnutie H136):** pred otvorením dekodéra meson-vdec pre H.264 (VDEC_1) zapíše takt podľa obsahu do
/// parametra jadra; iný dekodér alebo HEVC (vlastný obvod HEVC) nič. Vráti ochranu (len pri nižšom takte) a strážcu,
/// ktorý po filme vráti 666 MHz. Riadok `FILM_CHLAD vdec1_mhz=…` vždy pri meson-vdec H.264.
fn takt_vdec1_pred_dekoderom(
    ovladac: &str,
    tok: TokVidea,
    (sirka, vyska): (u32, u32),
    fps: Option<f64>,
    hlas: &dyn Fn(&str),
) -> (Option<TaktFilmu>, crate::takt_dekodera::PoFilme) {
    use crate::takt_dekodera as td;
    let mut po = td::PoFilme { zapisane: false };
    if ovladac != "meson-vdec" || tok != TokVidea::H264 {
        return (None, po);
    }
    let druh = td::druh("h264", sirka, vyska, fps);
    let zapnute = !std::path::Path::new(td::VYPNUTE).exists();
    let parameter = td::parameter_je();
    // H271: pamäť karty blokuje len takt, pri ktorom (alebo nad ktorým) druh nestíhal – zlyhanie pri 250 MHz (H260)
    // neblokuje 400 MHz (H270)
    let vypocet = td::takt_pre(sirka, vyska, fps);
    let zlyhalo = zapnute
        && parameter
        && (PAMAT_TAKTU.lock().unwrap_or_else(|e| e.into_inner()).contains(&druh)
            || (vypocet != 0
                && td::zlyhalo_pri_takte(
                    PAMAT_TAKTU_KARTA.get_or_init(|| {
                        // H323: falošné záznamy sa neuplatnia, ani keby ich štart KLÍČA z karty nezmazal
                        crate::pocasie_domova::karta()
                            .and_then(|k| td::citaj_pamat(&k).ok())
                            .map(|t| td::text_bez_falosnych(&t).map_or(t, |(cisty, _)| cisty))
                            .unwrap_or_default()
                    }),
                    &druh,
                    vypocet,
                )));
    let (mut mhz, mut dovod) = td::rozhodni(zapnute, parameter, zlyhalo, sirka, vyska, fps);
    if parameter {
        // aj 0 – predošlý prehrávač mohol skončiť bez upratania (pád, signál)
        match td::zapis_parameter(mhz) {
            Ok(()) => po.zapisane = mhz != 0,
            Err(_) => (mhz, dovod) = (0, "chyba_zapisu"),
        }
    }
    hlas(&td::riadok(mhz, &druh, dovod));
    let strazca = td::Strazca::novy(mhz, Instant::now());
    (Some(TaktFilmu { druh, strazca }), po)
}

/// Schopnosti výstupu: zvolená analógová karta (`analog` = jej meno z Nastavení) len podľa karty – stereo,
/// frekvencie a formáty, ktoré ovládač prijal (16 bitov, pri S32 24); inak HDMI s televízorom z EDID (`None`, ak
/// televízor zvuk nemá). **H229:** HDMI podľa automatiky ([`crate::cesta_zvuku::schopnosti_hdmi`] – priechod a LPCM
/// nad 2 kanály len s `povolenia`).
fn schopnosti_vystupu(
    tv: Option<&crate::zvuk::film::ZvukEdid>,
    vy: &VystupZvuku,
    analog: Option<&str>,
    povolenia: crate::cesta_zvuku::Povolenia,
) -> Option<SchopnostiHdmi> {
    if analog == Some(vy.meno.as_str()) {
        let s32 = vy.formaty.contains(&orchidea_media::r5::FormatVzoriekHdmi::S32Le);
        return Some(SchopnostiHdmi {
            formaty: vy.formaty.clone(),
            max_kanalov: vy.max_kanalov.min(2),
            frekvencie: vy.frekvencie.clone(),
            max_bitov: if s32 { 24 } else { 16 },
            priechod_ac3: false,
            priechod_eac3: false,
            oneskorenie_tv_ns: None,
        });
    }
    Some(crate::cesta_zvuku::schopnosti_hdmi(tv?, vy, povolenia))
}

/// **H229:** otvorí zariadenie zvuku pre cestu, ktorú zvolilo jadro prehrávania; pri ceste s poistkou (priechod,
/// LPCM nad 2 kanály) overí, že zariadenie hrá ([`PrudZvuku::over_pohyb`]). `Err((druh, chyba))` – `alsa`
/// (ovládač nastavenie odmietol: nie PCM, 192 kHz, viac kanálov) alebo `hodiny` (zvukové hodiny stoja).
fn otvor_zvuk(
    vy: &VystupZvuku,
    z: &orchidea_media::prehravanie::InfoZvuku,
) -> Result<PrudZvuku, (&'static str, String)> {
    // H239: bit „nie PCM“ pri priechode cez I2S (Amlogic – stav kanála dáva ovládač HDMI z prvku „IEC958 Playback
    // Default“) pred otvorením PCM; pri PCM sa zvyšok predošlého priechodu vráti na PCM
    let karta = crate::zvuk_cesta::karta_zariadenia(&vy.zariadenie);
    let i2s_priechod = z.nastavenie.priechod.is_some()
        && z.nastavenie.format != orchidea_media::r5::FormatVzoriekHdmi::Iec958PodramecLe;
    // H274: pokus – každý štart priechodu cez I2S (jadro s úpravou NLPCM) vezme ďalší variant tvaru slova a bitu
    // NLPCM; prepínač jadra sa zapíše pred otvorením PCM (jadro ho číta pri hw_params)
    let pokus = (i2s_priechod && crate::cesta_zvuku::jadro_nlpcm().is_some()).then(|| {
        let koren = Path::new("/");
        let (start, var) = crate::pokus_priechodu::dalsi_variant(koren);
        let zapis = match crate::pokus_priechodu::nastav_nlpcm(koren, var.nlpcm) {
            Ok(()) => "ok".to_string(),
            Err(e) => format!("chyba({e})").replace(' ', "_"),
        };
        println!(
            "{}",
            crate::pokus_priechodu::riadok(
                start,
                var,
                &meno_kodeku_zvuku(&z.kodek),
                z.nastavenie.frekvencia,
                &z.nastavenie.stav_kanala,
                &zapis
            )
        );
        var
    });
    let mut stav_ok = !i2s_priechod;
    if let Some(k) = karta.as_deref() {
        let (r, ok) =
            crate::zvuk_cesta::stav_kanala_hdmi(k, i2s_priechod.then_some(&z.nastavenie.stav_kanala));
        if let Some(r) = r {
            println!("FILM_ZVUK_STAV {r}");
        }
        stav_ok |= ok;
    }
    // H244: bez bitu „nie PCM“ by televízor dostal dávky IEC 61937 ako PCM (hlasný šum) – priechod sa nespustí,
    // poistka a) → náš dekodér a stereo
    if !stav_ok {
        return Err(("alsa", "stav kanála „nie PCM“ sa nezapísal – priechod cez I2S nie (H244)".into()));
    }
    let mut pz = PrudZvuku::otvor(&vy.zariadenie, &z.nastavenie).map_err(|e| ("alsa", e))?;
    pz.pokus = pokus;
    if i2s_priechod {
        // H274: prvky cesty TDMOUT_B → TOHDMITX (zosilnenie formátovača musí byť vypnuté – bitovo presný priechod)
        if let Some(r) = karta
            .as_deref()
            .and_then(|k| crate::zvuk_cesta::hodnoty_prvkov(k, &["TDMOUT_", "TOHDMITX"], true))
        {
            println!("ZVUK_CESTA_PRVKY {r}");
        }
        pz.obnov_stav_karty = karta;
    }
    // H271: registre zvuku vysielača HDMI (Amlogic dw-hdmi, debugfs) po nastavení PCM – stav kanála, NLPCM,
    // hlavička zvuku, N/CTS; porovnanie priechodu s PCM
    let registre = crate::zvuk_cesta::priecinok_registrov_hdmi(Path::new("/"))
        .and_then(|d| crate::zvuk_cesta::registre_zvuku_hdmi(&d));
    if let Some(r) = registre.as_deref() {
        println!("ZVUK_HDMI_REGISTRE cesta={} {r}", if i2s_priechod { "priechod" } else { "pcm" });
    }
    // H324: priechod cez I2S len so zapnutým bitom NLPCM vo vysielači – inak by televízor hral dávky IEC 61937 ako
    // PCM (hlasný šum); poistka a) → náš dekodér a stereo
    if i2s_priechod && pz.pokus.is_some_and(|v| v.nlpcm) {
        crate::zvuk_cesta::over_nlpcm(registre.as_deref()).map_err(|e| ("alsa", e))?;
    }
    if crate::cesta_zvuku::s_poistkou(z) {
        if pz.pokus.is_some_and(|v| v.tvar.ma_riadenie()) {
            // H310b: priechod cez I2S (Amlogic) bez poistky b – jej START → DROP → START zastaví takty I2S do
            // vysielača HDMI uprostred rámca a jeho FIFO sa pri druhom štarte nenuluje (len pri hw_params); prvý
            // START až s dávkami filmu, hneď po vynulovaní FIFO. Zaseknuté zariadenie stráži `PrudZvuku::meranie`.
            println!("{}", riadok_startu_priechodu());
        } else {
            pz.over_pohyb(|| std::thread::sleep(Duration::from_millis(60))).map_err(|e| ("hodiny", e))?;
        }
    }
    Ok(pz)
}

/// **H310b:** riadok denníka pri štarte priechodu cez I2S bez poistky b (prvý START až s dávkami filmu).
fn riadok_startu_priechodu() -> &'static str {
    "ZVUK_PRIECHOD_START poistka=bez_zastavenia dovod=i2s_fifo_hdmi (H310b)"
}

/// **H310b:** raz za film počas priechodu (po 3 s zahraného zvuku) registre vysielača HDMI – zmerané CTS pri
/// bežiacom I2S, InfoFrame a stav kanála (`ZVUK_HDMI_REGISTRE cesta=priechod_beh …`).
fn snimok_registrov_priechodu(z: &mut PrudZvuku) {
    if z.cas_na_snimok()
        && let Some(r) = crate::zvuk_cesta::priecinok_registrov_hdmi(Path::new("/"))
            .and_then(|d| crate::zvuk_cesta::registre_zvuku_hdmi(&d))
    {
        println!("ZVUK_HDMI_REGISTRE cesta=priechod_beh {r}");
    }
}

/// **H229:** meno kodeku zvuku ako v profile S3 a ffprobe (`aac`, `ac3`, `eac3`, `mp3` …) – pole `zvuk_kodek=`.
fn meno_kodeku_zvuku(k: &orchidea_media::Kodek) -> String {
    use orchidea_media::Kodek as K;
    match k {
        K::Aac | K::AacLatm => "aac".into(),
        K::Ac3 => "ac3".into(),
        K::Eac3 => "eac3".into(),
        K::Flac => "flac".into(),
        K::Opus => "opus".into(),
        K::MpegAudio { vrstva: 3 } => "mp3".into(),
        K::MpegAudio { vrstva: 2 } => "mp2".into(),
        K::MpegAudio { .. } => "mp1".into(),
        K::Pcm(_) => "pcm".into(),
        K::Dts => "dts".into(),
        K::TrueHd => "truehd".into(),
        K::Vorbis => "vorbis".into(),
        k => k.meno().to_lowercase().replace(' ', "_"),
    }
}

/// **H229:** riadok `FILM_ZVUK cesta=priechod|lpcm6|stereo dovod=edid:…|alsa:…|hodiny:… volba=…` pri štarte filmu
/// ([`crate::cesta_zvuku`]); `poistka` = dôvod, keď poistka prepla na stereo.
fn riadok_cesty_zvuku(
    p: &Prehravanie,
    podklad: &crate::cesta_zvuku::Podklad,
    vystup: Option<&VystupZvuku>,
    poistka: Option<&str>,
) -> Option<String> {
    let z = p.info().zvuk.as_ref()?;
    let cesta = crate::cesta_zvuku::cesta(z);
    let kanaly = p.stopy().get(z.stopa).and_then(|s| s.zvuk).map_or(2, |x| x.kanalov);
    let dovod = match poistka {
        Some(d) => d.to_string(),
        None => crate::cesta_zvuku::dovod(podklad, vystup, &z.kodek, kanaly, &cesta),
    };
    // H239: pri priechode formát a rýchlosť linky HDMI (E-AC-3 192 kHz, AC-3 48 kHz)
    let priechod = Some((&z.kodek, z.nastavenie.frekvencia));
    Some(crate::cesta_zvuku::riadok(&cesta, priechod, &dovod, podklad.volba))
}

/// **H229 (overenie na 02: server už neprekóduje):** polia riadku `FILM` o zvuku –
/// `zvuk_kodek=eac3 kanaly=6 dekoder_zvuku=vlastny|priechod|vonkajsi` (kanály stopy, nie výstupu); bez zvuku
/// `zvuk_kodek=- kanaly=- dekoder_zvuku=-`.
fn polia_kodeku_zvuku(p: &Prehravanie) -> String {
    match p.info().zvuk.as_ref() {
        Some(z) => format!(
            "zvuk_kodek={} kanaly={} dekoder_zvuku={}",
            meno_kodeku_zvuku(&z.kodek),
            p.stopy().get(z.stopa).and_then(|s| s.zvuk).map_or("-".into(), |x| x.kanalov.to_string()),
            z.dekoder()
        ),
        None => "zvuk_kodek=- kanaly=- dekoder_zvuku=-".into(),
    }
}

/// Snímky dekodéra ako buffre KMS (podľa indexu CAPTURE).
struct Snimky {
    kms: Vec<Option<SnimkaKms>>,
    /// **H136:** kópia poslednej snímky z pauzy (spiaci dekodér) na rovine videa, kým ju nenahradí nová snímka.
    kopia: Option<kms::SnimkaVPamati>,
}

impl Snimky {
    /// Zruší snímky aj kópiu z pauzy – rovina videa ich už nesmie ukazovať (volajúci ju najprv vypne).
    fn zrus(&mut self, k: &Kms) {
        for s in self.kms.drain(..).flatten() {
            k.zrus_snimku(s);
        }
        self.kopia = None;
    }

    /// H122: vyberie snímku s buffrom `fb` (ostatné sa potom zrušia).
    fn vezmi(&mut self, fb: u32) -> Option<SnimkaKms> {
        self.kms.iter_mut().find(|s| s.as_ref().is_some_and(|s| s.fb == fb))?.take()
    }

    /// **H141:** čo upratanie urobí so snímkou `zobrazena` na rovine videa ([`snimka_pri_upratani`]).
    fn pri_upratani(&self, zobrazena: Option<u32>, drzat: bool, predosla: bool) -> SnimkaPriUpratani {
        let dekoderove: Vec<u32> = self.kms.iter().flatten().map(|s| s.fb).collect();
        snimka_pri_upratani(zobrazena, &dekoderove, self.kopia.as_ref().map(|k| k.fb()), drzat, predosla)
    }
}

/// **H141 (nález H140):** čo sa pri upratovaní prehrávača stane so snímkou na rovine videa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SnimkaPriUpratani {
    /// snímka dekodéra (buffer `fb`) ostane na rovine – `Kms::drz_snimku` (H122)
    Dekoderova(u32),
    /// kópia snímky z pauzy (spiaci dekodér, H136) ostane na rovine – `Kms::drz_kopiu`
    Kopia,
    /// **H176 D1:** rovina ešte ukazuje nenahradenú snímku predošlej stanice (karta ju drží – tento prehrávač
    /// skrýval sivé snímky) – ostáva pre ďalšiu stanicu
    Predosla,
    /// rovina videa preč (čierna) – koniec filmu, alebo rovina neukazuje snímku tohto prehrávača
    Ziadna,
}

impl SnimkaPriUpratani {
    /// Hodnota poľa `snimka=` v riadku `FILM_DRZANIE upratanie`.
    fn slovo(self) -> &'static str {
        match self {
            SnimkaPriUpratani::Dekoderova(_) => "dekoder",
            SnimkaPriUpratani::Kopia => "kopia",
            SnimkaPriUpratani::Predosla => "predosla",
            SnimkaPriUpratani::Ziadna => "ziadna",
        }
    }
}

/// **H141 (nález H140):** rozhodnutie upratania – `zobrazena` = snímka na rovine videa (`Kms::zobrazena_snimka`),
/// `dekoderove` = buffre snímok dekodéra, `kopia` = kópia z pauzy, `drzat` = stanica IPTV alebo `PONECHAJ_OBRAZ`.
/// Predtým sa zobrazená snímka hľadala len medzi snímkami dekodéra – po spánku dekodéra (pauza > 10 s) rovina
/// ukazuje kópiu, takže reštart prehrávača S3 (iná stopa, titulky, nový plán HLS) dal čiernu na 1–4 s.
/// **H176 D1:** `predosla` = karta drží nenahradenú snímku predošlej stanice (`Kms::drzi_predoslu` – stanica ešte
/// neukázala vlastnú, skrývala sivé) → [`SnimkaPriUpratani::Predosla`], rovina ostáva.
fn snimka_pri_upratani(
    zobrazena: Option<u32>,
    dekoderove: &[u32],
    kopia: Option<u32>,
    drzat: bool,
    predosla: bool,
) -> SnimkaPriUpratani {
    match zobrazena.filter(|_| drzat) {
        Some(fb) if kopia == Some(fb) => SnimkaPriUpratani::Kopia,
        Some(fb) if dekoderove.contains(&fb) => SnimkaPriUpratani::Dekoderova(fb),
        _ if drzat && predosla => SnimkaPriUpratani::Predosla,
        _ => SnimkaPriUpratani::Ziadna,
    }
}

/// `klic --prehraj <súbor> [--sekund N]` – prehrá film na obrazovke (proces mimo správcu systému). Návratový kód:
/// 0 ok, 1 chyba prehrávania, 2 zlé argumenty.
pub fn prikaz(argumenty: &[String]) -> i32 {
    let Some(subor) = argumenty.get(2) else {
        eprintln!(
            "použitie: klic --prehraj <súbor> [--sekund N] | klic --prehraj --s3 | klic --prehraj --prud \
             (úloha na štandardnom vstupe)"
        );
        return 2;
    };
    // S3 (D, S3-2): úloha s podpísanou adresou len zo štandardného vstupu – nikdy z argumentov ani do záznamu
    let s3 = subor == "--s3";
    let uloha = if s3 {
        match lyra_prud::UlohaS3::citaj(&mut std::io::stdin().lock()) {
            Ok(u) => Some(u),
            Err(e) => {
                println!("FILM_CHYBA S3: {e}");
                return 2;
            }
        }
    } else {
        None
    };
    // I2 (D): živá stanica – úloha (adresa, hlavičky stanice) len zo štandardného vstupu; ďalšia úloha = prepnutie
    let uloha_prudu = if subor == "--prud" {
        match lyra_prud::UlohaPrudu::citaj(&mut std::io::stdin().lock()) {
            Ok(u) => Some(u),
            Err(e) => {
                println!("FILM_CHYBA prúd: {e}");
                return 2;
            }
        }
    } else {
        None
    };
    let najviac = argumenty
        .iter()
        .position(|a| a == "--sekund")
        .and_then(|i| argumenty.get(i + 1))
        .and_then(|s| s.parse::<u64>().ok())
        .map(Duration::from_secs);
    // R169: KLÍČ zväčšil toleranciu časovačov – prehrávač potrebuje presné budenie (obnovenie displeja)
    sys::tolerancia_casovacov(50_000);
    // H260: VPU na plný takt ešte pred kartou – v Domove môže byť na 333/500 MHz (rovina videa so zväčšovaním na
    // nižšom takte overená nie je, R175)
    if let Some(r) = crate::takt_dekodera::vpu_pre_film() {
        println!("{r}");
    }
    // A8: príkazy ovládača od správcu systému – riadky na štandardnom vstupe (`ovladac::riadok`)
    let (tx, rx) = std::sync::mpsc::channel();
    // S3: nová podpísaná adresa po vypršaní (riadok `S3_ADRESA`) ide zvlášť
    let (tx_adresy, rx_adresy) = std::sync::mpsc::channel();
    // I2: ďalšia úloha prúdu (prepnutie stanice) ide zvlášť
    let (tx_ulohy, rx_ulohy) = std::sync::mpsc::channel();
    // S3: klávesy ovládača pre OSD
    let (tx_tlacidla, rx_tlacidla) = std::sync::mpsc::channel();
    // S3: súbory titulkov (R446)
    let (tx_titulky, rx_titulky) = std::sync::mpsc::channel();
    // I4: rozpísané číslo stanice nad obrazom (riadok `PRUD_CISLO` od hostiteľa)
    let (tx_cisla, rx_cisla) = std::sync::mpsc::channel();
    // H80: prepnutie jazyka zvuku živej stanice (riadok `PRUD_ZVUK dalsi|predosly` od hostiteľa)
    let (tx_zvuk, rx_zvuk) = std::sync::mpsc::channel();
    // H202: panel stanice po prepnutí (riadok `PRUD_STANICA` a telo od hostiteľa)
    let (tx_stanice, rx_stanice) = std::sync::mpsc::channel();
    // H202: hostiteľ (zoznam staníc IPTV) drží obrazovku, kým si ju prehrávač nevypýta
    let (tx_obrazovky, rx_obrazovky) = std::sync::mpsc::channel();
    // H424: aj `--s3` – hudba LÝRY zo súboru hrá bez obrazovky (drží ju relácia LÝRY, ako zoznam staníc pri rádiu)
    if (subor == "--prud" || s3) && std::env::var_os(crate::prehravac_prud::PREMENNA_OBRAZOVKY).is_some() {
        crate::prehravac_prud::obrazovka_hostitela(rx_obrazovky);
    }
    let _ = std::thread::Builder::new().name("prikazy".into()).spawn(move || {
        use std::io::{BufRead, Read};
        let mut citac = lyra_prud::CitacUloh::default();
        let mut vstup = std::io::stdin().lock();
        let mut bajty = Vec::new();
        loop {
            // riadky bajtovo – za `S3_TITULKY_SUBOR` idú surové bajty súboru (nemusia byť UTF-8)
            bajty.clear();
            match (&mut vstup).take(1 << 16).read_until(b'\n', &mut bajty) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            // H136: po spracovaní riadku (aj pri `continue`) zobudiť slučku prehrávača v tichu pauzy
            let _budik = crate::spanok_dekodera::budik::PoRiadku;
            let r = String::from_utf8_lossy(&bajty).trim_end_matches(['\n', '\r']).to_string();
            let r = crate::pokracovanie::riadok_bez_casu(&r).to_string(); // H497: čas stlačenia pre meranie
            if r.starts_with("S3_TITULKY_SUBOR") {
                let Some((id, dlzka)) = lyra_prud::s3::titulky_z_riadku(&r) else {
                    // H51b: ostáva FILM_CHYBA (fatálna) – vstup príkazov končí, prehrávač by už Stop neprečítal
                    println!("FILM_CHYBA titulky: zlá hlavička súboru");
                    break; // dĺžka neznáma – zvyšok vstupu by sa čítal ako súbor
                };
                let mut subor = vec![0u8; dlzka];
                if vstup.read_exact(&mut subor).is_err() {
                    break;
                }
                // textové titulky alebo PGS zo súboru SUP (značka „PG“)
                match crate::prehravac_s3::obsah_suboru(&subor) {
                    Ok(obsah) => {
                        let _ = tx_titulky.send(crate::prehravac_s3::SuborTitulkov { id, obsah });
                    }
                    // H51b: zlý súbor titulkov – film hrá ďalej (predtým ho Domov po FILM_CHYBA zastavil)
                    Err(e) => println!("FILM_UPOZORNENIE titulky: {e}"),
                }
                continue;
            }
            // H122: hostiteľ reštartuje prehrávač (S3 – iný zvuk, titulky, ďalší diel) – posledná snímka ostane
            if r == crate::kms::RIADOK_PONECHAJ_OBRAZ {
                crate::kms::ponechaj_obraz();
                continue;
            }
            // H168 (kontrola H178 d4): nový prehrávač toho istého filmu – režim predošlého smie ostať
            if r == crate::kms::RIADOK_PONECHAJ_REZIM {
                crate::kms::ponechaj_rezim();
                continue;
            }
            if let Some(a) = lyra_prud::s3::adresa_z_riadku(&r) {
                let _ = tx_adresy.send(a.to_string());
                continue;
            }
            if let Some(k) = lyra_prud::volba_zvuku::ziadost_z_riadku(&r) {
                let _ = tx_zvuk.send(k);
                continue;
            }
            // H202: hostiteľ pustil obrazovku (odpoveď na `PRUD_OBRAZOVKA`); H205 d2: alebo ju nepustí (Stop)
            if let Some(o) = crate::prehravac_prud::odpoved_obrazovky(&r) {
                let _ = tx_obrazovky.send(o);
                continue;
            }
            // H202: panel stanice – hlavička a telo s dĺžkou (meno, relácia, logo)
            if r.starts_with(crate::prehravac_prud::RIADOK_STANICE) {
                // H205 d3: nečitateľná hlavička = dĺžka tela neznáma – zvyšok vstupu by sa čítal ako príkazy
                let Some((cislo, dlzka)) = crate::prehravac_prud::hlavicka_panela(&r) else {
                    println!("FILM_CHYBA prúd: zlý riadok PRUD_STANICA");
                    break;
                };
                // H205 d3: príliš dlhé telo prečítať a zahodiť (nie čítať ako príkazy)
                if !crate::prehravac_prud::telo_panela_v_limite(dlzka) {
                    println!("FILM_UPOZORNENIE prúd: panel stanice príliš dlhý ({dlzka} B) – zahodený");
                    let n = dlzka as u64;
                    if std::io::copy(&mut (&mut vstup).take(n), &mut std::io::sink()).ok() != Some(n) {
                        break;
                    }
                    continue;
                }
                let mut telo = vec![0u8; dlzka];
                if vstup.read_exact(&mut telo).is_err() {
                    break;
                }
                if let Some(p) = crate::prehravac_prud::panel_z_tela(cislo, &telo) {
                    let _ = tx_stanice.send(p);
                }
                continue;
            }
            if r.starts_with("PRUD_CISLO") {
                match lyra_prud::cislo_z_riadku(&r) {
                    Some(c) => {
                        let _ = tx_cisla.send(c);
                    }
                    None => println!("FILM_UPOZORNENIE prúd: zlý riadok PRUD_CISLO"), // H51b: stanica hrá ďalej
                }
                continue;
            }
            match citac.riadok(&r) {
                lyra_prud::RiadokUlohy::Iny => {}
                lyra_prud::RiadokUlohy::Cast => continue,
                lyra_prud::RiadokUlohy::Hotova(u) => {
                    let _ = tx_ulohy.send(u);
                    continue;
                }
                lyra_prud::RiadokUlohy::Chyba(e) => {
                    println!("FILM_UPOZORNENIE prúd: úloha: {e}"); // H51b: hrá doterajšia stanica
                    continue;
                }
            }
            // S3 s OSD: klávesy ovládača (`CEC`/`KLAVES`) idú filmu (OSD), inak hneď ako príkazy filmu
            if let Some(t) = crate::tv_obrazovka::tlacidlo_z_riadku(&r) {
                if s3 {
                    let _ = tx_tlacidla.send(t);
                } else if let Some(p) = crate::ovladac::prikaz_filmu(t)
                    && tx.send(p).is_err()
                {
                    break;
                }
                continue;
            }
            if let Some(p) = crate::ovladac::z_riadku(&r)
                && tx.send(p).is_err()
            {
                break;
            }
        }
    });
    if let Some(u) = uloha_prudu {
        return prehraj_stanice(u, &rx_ulohy, &rx, &rx_cisla, &rx_stanice, &rx_zvuk, najviac, &|riadok| {
            println!("{riadok}")
        });
    }
    // H52: počítadlá siete od začiatku filmu zo siete (S3)
    let siet_od = s3.then(orchidea_siet::odolnost::pocitadla);
    let mut prikazy = || rx.try_recv().ok();
    let vysledok = match uloha {
        Some(u) => match crate::prehravac_s3::FilmS3::novy(u, rx_adresy, rx_tlacidla, rx_titulky) {
            Ok(film) => {
                let mut prikazy = || loop {
                    let p = film.prikaz().or_else(|| {
                        let p = rx.try_recv().ok();
                        // H215: Stop od hostiteľa (Domov, nová úloha) – ďalší diel sám nie
                        if p == Some(crate::ovladac::Prikaz::Stop) {
                            film.oznac_zastavenie();
                        }
                        p
                    });
                    // H381: zdroj bez Range (niektoré filmy IPTV) – posun sa zahodí s hláškou, film hrá ďalej
                    if !film.odmietni_posun(p.as_ref()) {
                        return p;
                    }
                };
                let r = prehraj_s3(&film, najviac, &|riadok| println!("{riadok}"), &mut prikazy);
                film.koniec();
                // H215: prúd dielu skončil sám v závere (odpočet nezrušený) – ďalší diel
                if r.1.is_ok() && film.dalsi_po_konci() {
                    println!("{}", lyra_prud::s3::RIADOK_DALSI);
                }
                r
            }
            Err(e) => (Vysledok::default(), Err(e)),
        },
        None => prehraj(Path::new(subor), najviac, &|riadok| println!("{riadok}"), &mut prikazy),
    };
    let siet = || {
        if let Some(od) = &siet_od {
            println!("{}", riadok_siete(od));
        }
    };
    match vysledok {
        (v, Ok(())) => {
            siet();
            println!("{}", v.riadok("ok"));
            0
        }
        (v, Err(e)) => {
            println!("FILM_CHYBA {e}");
            siet();
            println!("{}", v.riadok("chyba"));
            1
        }
    }
}

/// H52: súhrn siete za film od stavu `od` – len počty (riadok ide do záznamu krabičky). Pred `FILM_VYSLEDOK`:
/// po ňom hostiteľ prehrávač stanice smie ukončiť.
fn riadok_siete(od: &orchidea_siet::odolnost::StavSiete) -> String {
    let d = orchidea_siet::odolnost::pocitadla().od(od);
    format!(
        "FILM_SIET opakovani={} dns_z_pamate={} dns_zastarane={} dns_chyb={} dns_vlastny={} dns_c={} dns_spolocne={} spojeni_nove={} spojeni_znova={} tls_chacha={} tls_aes={} aes_hw={}",
        d.opakovani,
        d.dns_z_pamate,
        d.dns_zastarane,
        d.dns_chyb,
        d.dns_vlastny,
        d.dns_c,
        d.dns_spolocne,
        d.spojenia.nove,
        d.spojenia.znova,
        d.tls_chacha,
        d.tls_aes,
        u8::from(orchidea_kryptografia::aes::Cesta::zistena().hardver())
    )
}

/// I2: stanice za sebou v jednom procese. Nová úloha na vstupe ukončí hranie stanice (príkaz `Stop`) a otvorí
/// novú. Koniec: `STOP` od hostiteľa, zavretý vstup alebo (H51) stanica skončila sama – chybou alebo koncom prúdu –
/// a ďalšia úloha nečaká. Fáza 2: obrazovka (KMS) ostáva otvorená medzi stanicami a režim sa nastaví znova len pri
/// inej frekvencii – televízor sa pri prepnutí nesynchronizuje odznova. **H122:** rovina videa sa medzi stanicami
/// nevypne – posledná snímka ostane na obrazovke, kým ďalšia stanica neukáže prvú (`Kms::drz_snimku`, riadok
/// `IPTV: prepnutie stanice – prvá snímka X ms (stará snímka držaná)`); režim s násobkom snímkovej frekvencie
/// ostáva (25p po 50p na 50 Hz – `kms::rezim_ostava`).
///
/// H51 (6. 12. 2026, 05 RPi 400): predtým proces po chybe alebo konci prúdu spal na kanáli úloh. Domov po chybe
/// posiela `STOP` – ten ide do kanála príkazov, ktorý spiaci proces nečítal (16:36:19 a 16:37:07: „neskončil do 3 s“,
/// zabila ho poistka Domova); po konci prúdu (16:39:30, `stav=ok`) Domov nečaká nič a ostal bez obrazovky, kým ho
/// po 20 s neobnovila poistka KLÍČA. Teraz proces skončí hneď a hostiteľ vráti zoznam staníc. `STOP` aj ďalšia úloha
/// prerušia aj otváranie stanice (DNS, prvé bajty – inak až 30 s, [`crate::prehravac_prud::PRERUSENE`]).
#[allow(clippy::too_many_arguments)]
fn prehraj_stanice(
    prva: lyra_prud::UlohaPrudu,
    ulohy: &std::sync::mpsc::Receiver<lyra_prud::UlohaPrudu>,
    prikazy: &std::sync::mpsc::Receiver<Prikaz>,
    cisla: &std::sync::mpsc::Receiver<Option<lyra_prud::CisloPrudu>>,
    stanice_osd: &std::sync::mpsc::Receiver<orchidea_tv::iptv::PanelStanice>,
    zvuky: &std::sync::mpsc::Receiver<isize>,
    najviac: Option<Duration>,
    vypis: &dyn Fn(&str),
) -> i32 {
    use std::cell::{Cell, RefCell};
    let mut u = prva;
    let mut obrazovka: Option<Kms> = None;
    let mut osd_cisla = crate::prehravac_prud::OsdCisla::nove();
    loop {
        // H51: ďalšia úloha a Stop pozerá kolo prehrávania aj čakanie na otvorenie stanice (preto Cell)
        let dalsia: RefCell<Option<lyra_prud::UlohaPrudu>> = RefCell::new(None);
        let zastavene = Cell::new(false);
        // H51: iný príkaz prijatý počas otvárania (pauza) – dostane ho prvé kolo prehrávania
        let odlozeny: Cell<Option<Prikaz>> = Cell::new(None);
        // H51b: znamenie pre poistku KLÍČA – otváranie stanice smie trvať až 30 s (pri prepnutí po FILM_VYSLEDOK)
        vypis(&crate::prehravac_prud::riadok_otvarania());
        // H202: čas panela stanice od prvej snímky tejto stanice
        osd_cisla.nova_stanica();
        let pokyn = || {
            let bez_dalsej = dalsia.borrow().is_none();
            if bez_dalsej && let Ok(n) = ulohy.try_recv() {
                dalsia.replace(Some(n));
            }
            if dalsia.borrow().is_some() || zastavene.get() {
                return Some(Prikaz::Stop);
            }
            let p = prikazy.try_recv().ok();
            if p == Some(Prikaz::Stop) {
                zastavene.set(true);
            }
            p
        };
        let siet_od = orchidea_siet::odolnost::pocitadla();
        let vysledok = match crate::prehravac_prud::StanicaPrudu::nova(u) {
            Ok(st) => {
                let prerusit = || match pokyn() {
                    Some(Prikaz::Stop) => true,
                    p => {
                        if p.is_some() {
                            odlozeny.set(p);
                        }
                        false
                    }
                };
                let mut p = || odlozeny.take().or_else(&pokyn);
                let r = prehraj_zdroj(
                    "prud",
                    true,
                    // H131: počas otvárania (až 30 s) lehota držania snímky predošlej stanice v kole čakania (20 ms)
                    &|cakanie| {
                        st.otvor(&|| {
                            cakanie();
                            prerusit()
                        })
                    },
                    &mut |pr, n, kms| {
                        // H80: jazyk zvuku – žiadosti hostiteľa; iný kodek = stanica znova s novým jazykom
                        for k in zvuky.try_iter() {
                            st.zvuk(k);
                        }
                        let bez_dalsej = dalsia.borrow().is_none();
                        if bez_dalsej && let Some(n) = st.znova_s_jazykom() {
                            dalsia.replace(Some(n));
                        }
                        st.kolo(pr, n);
                        if let Some(t) = st.osd_zvuku(osd_cisla.jazyk()) {
                            osd_cisla.zvuk(t);
                        }
                        // H239: hlasitosť počas priechodu – softvérová nejde, riadi ju televízor
                        if crate::zvuk::film::vezmi_hlasitost_tv() {
                            let j = osd_cisla.jazyk();
                            osd_cisla.zvuk(orchidea_tv::texty::text(j, "s3.osd.hlasitost_tv").into());
                        }
                        let mut kms = kms;
                        // H122: prvá snímka po prepnutí stanice nahradila držanú snímku predošlej
                        if let Some(d) = kms.as_deref_mut().and_then(Kms::drzana_nahradena) {
                            vypis(&crate::prehravac_prud::riadok_prepnutia(d));
                        }
                        // H202: panel stanice od hostiteľa; jeho čas beží od prvej zobrazenej snímky
                        for p in stanice_osd.try_iter() {
                            osd_cisla.stanica(p);
                        }
                        if osd_cisla.caka_na_obraz()
                            && pr.stav(sys::monotonny_ns()).synchronizacia.zobrazenych > 0
                        {
                            osd_cisla.obraz_bezi(Instant::now());
                        }
                        osd_cisla.kolo(cisla.try_iter().last(), kms);
                    },
                    najviac,
                    vypis,
                    &mut p,
                    &mut obrazovka,
                );
                st.zastav();
                r
            }
            Err(e) => (Vysledok::default(), Err(e)),
        };
        let kod = match vysledok {
            (v, Ok(())) => {
                vypis(&riadok_siete(&siet_od));
                vypis(&v.riadok("ok"));
                0
            }
            // H51: otváranie prerušil Stop alebo ďalšia stanica – nie chyba (Domov by po FILM_CHYBA zastavil aj ďalšiu)
            (v, Err(e)) if e == crate::prehravac_prud::PRERUSENE => {
                vypis(&riadok_siete(&siet_od));
                vypis(&v.riadok("ok"));
                0
            }
            (v, Err(e)) => {
                vypis(&format!("FILM_CHYBA {e}"));
                vypis(&riadok_siete(&siet_od));
                vypis(&v.riadok("chyba"));
                1
            }
        };
        // H51: Stop má prednosť; inak ďalšia úloha, ktorá už prišla (prepnutie). Stanica skončila sama a úloha
        // nečaká → koniec procesu (nespať na kanáli úloh – `STOP` by nikto nečítal).
        if zastavene.get() {
            return kod;
        }
        u = match dalsia.into_inner().or_else(|| ulohy.try_recv().ok()) {
            Some(n) => n,
            None => return kod,
        };
    }
}

/// **H168:** režim `r`, v ktorom CRTC beží, sa hodí aj pre video s neznámou snímkovou frekvenciou namiesto `ciel`:
/// rovnaké rozmery, neprekladaný, obnova 23–61 Hz (bežný video režim ako `kms::rezim_pre_video`).
fn rezim_pre_neznamu_frekvenciu(r: &kms::Rezim, ciel: &kms::Rezim) -> bool {
    (r.sirka, r.vyska) == (ciel.sirka, ciel.vyska) && !r.prekladany && (23.0..=61.0).contains(&r.obnova)
}

/// **H322, H331:** úpravy toku H.264 pred hardvérovým dekodérom – rozsah (SEI preč, tok mimo rozsahu ukončí film)
/// a obchádzky chýb dekodéra SM1 (rozbehová snímka, prepis `disable_deblocking_filter_idc`).
struct PredDekoderom<'a> {
    rozsah: &'a mut Option<crate::rozsah_h264::RozsahFilmu>,
    obchadzka: &'a mut Option<crate::obchadzka_h264::Obchadzka>,
}

/// **H322:** tok H.264 mimo rozsahu dekodéra (ITU-T H.264 (03/2005)) – riadky `FILM_H264_ROZSAH … vysledok=mimo`
/// (a pri filme S3 `S3_NEPODPOROVANE` pre vlákno S3 – okno s ponukou inej verzie); vráti text chyby filmu.
fn odmietni_rozsah(
    r: &mut crate::rozsah_h264::RozsahFilmu,
    m: &orchidea_h264::rozsah::Mimo,
    hlas: &dyn Fn(&str),
) -> String {
    let (riadky, chyba) = r.odmietnutie(m);
    for x in riadky {
        hlas(&x);
    }
    chyba
}

/// Prehrá súbor na obrazovke (najviac `najviac` času). `hlas` dostane riadok `FILM` hneď po otvorení. Výsledok
/// (čo sa stihlo) aj pri chybe.
pub fn prehraj(
    subor: &Path,
    najviac: Option<Duration>,
    hlas: &dyn Fn(&str),
    prikazy: &mut dyn FnMut() -> Option<Prikaz>,
) -> (Vysledok, Result<(), String>) {
    prehraj_s_kolom(subor, najviac, hlas, prikazy, &mut |_| {})
}

/// Ako [`prehraj`], `kolo` dostane v každom kole slučky stav prehrávania (napr. pre hlásenie pozretého).
pub fn prehraj_s_kolom(
    subor: &Path,
    najviac: Option<Duration>,
    hlas: &dyn Fn(&str),
    prikazy: &mut dyn FnMut() -> Option<Prikaz>,
    kolo: &mut dyn FnMut(&Prehravanie),
) -> (Vysledok, Result<(), String>) {
    let nazov = subor.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default();
    let otvor = |_: &dyn Fn()| -> Result<Box<dyn Kontajner>, String> {
        let zdroj = SuborovyZdroj::otvor(subor).map_err(|e| format!("súbor: {e}"))?;
        kontajner::otvor(zdroj, Limity::default()).map_err(|e| format!("kontajner: {e}"))
    };
    prehraj_zdroj(&nazov, false, &otvor, &mut |p, _, _| kolo(p), najviac, hlas, prikazy, &mut None)
}

/// Film zo servera médií S3 (D, S3-2): zdroj zo siete vo vlákne, hlásenie priebehu na výstup (len čísla). V riadku
/// `FILM` je `subor=s3` – adresa nikdy.
pub fn prehraj_s3(
    film: &crate::prehravac_s3::FilmS3,
    najviac: Option<Duration>,
    hlas: &dyn Fn(&str),
    prikazy: &mut dyn FnMut() -> Option<Prikaz>,
) -> (Vysledok, Result<(), String>) {
    prehraj_zdroj(
        "s3",
        film.hls(),
        &|_| film.otvor(),
        &mut |p, posunov, kms| film.kolo(p, posunov, kms),
        najviac,
        hlas,
        prikazy,
        &mut None,
    )
}

/// Spoločné pre súbor a S3: `otvor` otvorí kontajner (aj druhýkrát, keď sa zvuk nedá otvoriť), `kolo` sa volá
/// v každom kole slučky. H131: `otvor` dostane volanie pre kolá čakania na otvorenie ([`OtvorKontajner`]).
#[allow(clippy::too_many_arguments)]
fn prehraj_zdroj(
    nazov: &str,
    po_segmentoch: bool,
    otvor: &OtvorKontajner<'_>,
    kolo: &mut dyn FnMut(&mut Prehravanie, u64, Option<&mut Kms>),
    najviac: Option<Duration>,
    hlas: &dyn Fn(&str),
    prikazy: &mut dyn FnMut() -> Option<Prikaz>,
    obrazovka: &mut Option<Kms>,
) -> (Vysledok, Result<(), String>) {
    let start = Instant::now();
    let mut v = Vysledok { teplota: (crate::hevc_meranie::teplota(), None), ..Vysledok::default() };
    let r =
        prehraj_vnutro(nazov, po_segmentoch, otvor, kolo, najviac, hlas, prikazy, start, &mut v, obrazovka);
    v.cas_s = start.elapsed().as_secs_f64();
    v.teplota.1 = crate::hevc_meranie::teplota();
    (v, r)
}

/// **H131:** otvorenie kontajnera; argument = volanie v každom kole čakania na otvorenie (stanica IPTV: lehota
/// držania snímky predošlej stanice – `Kms::lehota_drzania`), súbor a S3 ho nepotrebujú.
type OtvorKontajner<'a> = dyn Fn(&dyn Fn()) -> Result<Box<dyn Kontajner>, String> + 'a;

#[allow(clippy::too_many_arguments)]
fn prehraj_vnutro(
    nazov: &str,
    po_segmentoch: bool,
    otvor_kontajner: &OtvorKontajner<'_>,
    kolo: &mut dyn FnMut(&mut Prehravanie, u64, Option<&mut Kms>),
    najviac: Option<Duration>,
    hlas: &dyn Fn(&str),
    prikazy: &mut dyn FnMut() -> Option<Prikaz>,
    start: Instant,
    v: &mut Vysledok,
    obrazovka: &mut Option<Kms>,
) -> Result<(), String> {
    // **H253 (vlastník 12. 12.: film S3 3–4 s čierna):** karta (KMS) sa otvára súbežne s kontajnerom (sieť S3:
    // 750–1500 ms) – predtým až po ňom (denník 12. 12.: `karta_ms=327–460`); len keď obrazovku nedrží hostiteľ
    // (zoznam staníc si ju odovzdáva sám – H202) a nie je otvorená z predošlej stanice
    let karta_vopred =
        (obrazovka.is_none() && !crate::prehravac_prud::obrazovku_drzi_hostitel()).then(|| {
            let t = Instant::now();
            std::thread::spawn(move || (Kms::otvor(), t.elapsed()))
        });
    // H131 (nález H129 D3): počas otvárania ďalšej stanice drží rovina videa poslednú snímku predošlej najviac
    // `kms::LEHOTA_DRZANIA` – potom čierna (otvorenie môže trvať až 30 s alebo zlyhať)
    let k = {
        let o = std::cell::RefCell::new(&mut *obrazovka);
        otvor_kontajner(&|| {
            if let Ok(mut o) = o.try_borrow_mut()
                && let Some(kms) = o.as_mut()
                && let Some(r) = kms.lehota_drzania(Instant::now(), false)
            {
                hlas(&r);
            }
        })
    };
    // H255: kontajner sa neotvoril – kartu otváranú súbežne počkať a zavrieť ešte tu (nie odpojené vlákno): ďalší
    // pokus v tom istom procese by inak mohol otvoriť kartu, kým ju toto vlákno drží (vlastník obrazu = prvé
    // otvorenie, ATOMIC len vlastník) [H]
    let k = match k {
        Ok(k) => k,
        Err(e) => {
            if let Some(h) = karta_vopred {
                let _ = h.join();
            }
            return Err(e);
        }
    };
    // H171: rozpis štartu – kontajner otvorený
    v.start_otvorene_ms = Some(start.elapsed().as_millis() as u64);
    // **H323 (posudok H320, opatrenie 1):** stopa videa pre hardvérový dekodér a časy jej prvých paketov ešte pred
    // voľbou režimu TV (súbežne s otváraním karty) – film 25 snímok/s, ktorý kontajner hlási ako 24, inak hrá na 24 Hz
    // a vynechá snímku každú sekundu; živá stanica nie (čakala by na vysielanie). Pakety ostávajú v `Predcitany`.
    let index_videa = k
        .stopy()
        .iter()
        .position(|s| s.druh == DruhStopy::Video && TokVidea::z_kodeku(&s.kodek).and_then(fourcc).is_some());
    let (k, predcitanie) = match index_videa {
        Some(i) if nazov != "prud" => {
            let (k, p) = crate::fps_paketov::predcitaj(k, i);
            (k, Some(p))
        }
        _ => (k, None),
    };
    // H253: karta otvorená súbežne – (výsledok, čas otvárania); vlákno, ktoré spadlo, = otvoriť ako doteraz
    let mut karta_vopred = karta_vopred.and_then(|h| h.join().ok());
    // prúd len so zvukom (rádio, I2): obrazovku drží hostiteľ – KMS sa neotvorí (otvorenú z predošlej stanice
    // prehrávač pustí), schopnosti zvuku z EDID v sysfs
    if !k.stopy().iter().any(|s| s.druh == DruhStopy::Video)
        && k.stopy().iter().any(|s| s.druh == DruhStopy::Zvuk)
    {
        // H131 (nález H129 D3): nový proces len so zvukom po filme s obrazom (`PONECHAJ_OBRAZ`) – snímku
        // predošlého prehrávača by nikto nenahradil (zamrznutý obraz so zvukom celý film) → rovina videa preč
        // H202: obrazovku drží hostiteľ (zoznam staníc) – cudzia snímka nie je a KMS sa neotvára
        if obrazovka.is_none()
            && !crate::prehravac_prud::obrazovku_drzi_hostitel()
            && let Ok(mut kms) = karta_vopred.take().map_or_else(Kms::otvor, |(r, _)| r)
            && kms.vypni_cudziu_snimku()
        {
            hlas("FILM_DRZANIE cudzia_snimka vypnute=ano dovod=len_zvuk");
        }
        *obrazovka = None;
        return prehraj_len_zvuk(nazov, k, kolo, najviac, hlas, prikazy, start, v);
    }
    // video z kontajnera (rozmery a frekvencia pre režim obrazovky) ešte pred jadrom prehrávania: zvuk na RPi sa dá
    // otvoriť až keď beží obraz (R229) a jadro prehrávania potrebuje schopnosti zvuku
    let stopa_videa = index_videa
        .and_then(|i| k.stopy().get(i))
        .cloned()
        .ok_or("súbor nemá video H.264 ani HEVC pre hardvérový dekodér")?;
    let tok = TokVidea::z_kodeku(&stopa_videa.kodek).ok_or("kodek videa")?;
    let fourcc = fourcc(tok).ok_or("kodek videa")?;
    let par = stopa_videa.video.ok_or("video bez rozmerov")?;
    let (vw, vh) = (par.sirka, par.vyska);
    let zobrazene = par.zobrazena_sirka.zip(par.zobrazena_vyska);
    let fps_kontajnera = par.snimkova_frekvencia.map(|z| z.ako_f64());
    // H323: frekvencia pre režim TV a takt VDEC_1 – kontajner, ak s ním časy prvých paketov súhlasia do 1 %, inak
    // z časov (riadok `FILM_FPS_START`)
    let fps = match &predcitanie {
        Some(p) => {
            let casy = crate::fps_paketov::fps_z_casov(&p.pts_ns);
            let (fps, zdroj) = crate::fps_paketov::rozhodni(fps_kontajnera, casy);
            hlas(&crate::fps_paketov::riadok(fps_kontajnera, casy, fps, zdroj, p));
            fps
        }
        None => fps_kontajnera,
    };
    // H322: „H.264 vydanie 2005“ – tok mimo rozsahu dekodéra (profil, 10 bitov, VUI PQ/HLG, SVC/MVC) sa rozhodne
    // z konfigurácie kodeku ešte pred obrazovkou a dekodérom; film S3 → vlákno S3 ponúkne inú verziu
    let mut rozsah = (tok == TokVidea::H264).then(|| crate::rozsah_h264::RozsahFilmu::novy(nazov == "s3"));
    // H331: obchádzky chýb hardvérového dekodéra H.264 na SM1 (meson-vdec) – vytvorí sa až pri známom dekodéri
    let mut obchadzka: Option<crate::obchadzka_h264::Obchadzka> = None;
    if let Some(r) = rozsah.as_mut() {
        match r.konfiguracia(&stopa_videa.konfiguracia) {
            Ok(Some(riadok)) => hlas(&riadok),
            Ok(None) => {}
            Err(m) => return Err(odmietni_rozsah(r, &m, hlas)),
        }
    }
    // H50, H61: hardvér V4L2, ak tok vie; HEVC a H.264 bez hardvéru softvérom (vlastné dekodéry B)
    let cesta = vyber_dekodera(tok, v4l2::najdi())
        .ok_or_else(|| format!("hardvérový dekodér {} nie je", v4l2::nazov(fourcc)))?;
    let popis_dekodera = match &cesta {
        CestaVidea::Hw(d) => d.ovladac.clone(),
        CestaVidea::Sw(k, n) => format!("{} vlakien={n}", k.meno()),
    };

    // obrazovka môže ostať otvorená z predošlej stanice (I2 fáza 2)
    let zaciatok_karty = Instant::now();
    let karta = if obrazovka.is_none() {
        // H202: zoznam staníc IPTV drží obrazovku, kým stanica nie je otvorená – teraz si ju vypýtať; H205 D1:
        // Stop a ďalšia stanica čakanie prerušia, bez odpovede sa karta naslepo neotvára
        match karta_vopred.take() {
            // H253: otvorená súbežne s kontajnerom – čas otvárania karty (nie čakania na ňu)
            Some((Ok(kms), trvanie)) => {
                *obrazovka = Some(kms);
                Some(trvanie)
            }
            _ => {
                crate::prehravac_prud::vypytaj_obrazovku(hlas, &mut || {
                    matches!(prikazy(), Some(Prikaz::Stop))
                })?;
                *obrazovka = Some(Kms::otvor().map_err(|e| format!("obrazovka (KMS): {e}"))?);
                Some(zaciatok_karty.elapsed())
            }
        }
    } else {
        None
    };
    let Some(obrazovka) = obrazovka.as_mut() else { return Err("obrazovka (KMS) sa neotvorila".into()) };
    if !obrazovka.video_mozne() {
        return Err("karta nemá rovinu videa NV12".into());
    }
    let rezimy = obrazovka.rezimy();
    // H305: film 4K ide v 1080p a obraz zmenší škálovač VPU; `vystup_4k=ano` → 2160p do 30 Hz, ak ho TV ponúka
    let vystup_4k = vh > 1080 && crate::tv_obrazovka::vystup_4k_karty();
    // H351: obnova pri filme podľa `obnova_filmu=` (obraz u používateľa na Amlogic predvolene 60 Hz s rozvrhom 3:2)
    let amlogic = obrazovka.ovladac().is_some_and(|o| o.starts_with("meson"));
    let (volba_obnovy, zdroj_volby, bez_zvuku_skuska) = crate::tv_obrazovka::obnova_filmu_karty(amlogic);
    let (ri, dovod_rezimu) = kms::rezim_filmu(&rezimy, fps, (vw, vh), vystup_4k, volba_obnovy)
        .ok_or("televízor neponúka vhodný režim")?;
    // pevná obnova (60/50 Hz namiesto snímkovej frekvencie) – režim predošlej stanice či Domova s „násobkom fps“
    // (H122, H168, H253) ju nesmie prebiť (23,976 Hz po predošlom filme je pre fps 23,976 „násobok“)
    let pevna_obnova = matches!(dovod_rezimu, "60_3_2" | "60" | "50" | "50_2_2");
    // odklad neskorej snímky len pri 60 Hz (25/50 sn./s na 50 Hz ostáva presne ako doteraz)
    let odklad_snimky = matches!(dovod_rezimu, "60_3_2" | "60");
    if vh > 1080 {
        // H305: teplota pri štarte filmu 4K (dekodér a pamäť DDR hrejú viac ako pri 1080p); nad prahom odporúčanie
        let teplota = crate::nastavenia_tv::teplota(std::path::Path::new("/"));
        hlas(&format!(
            "FILM_4K video={vw}x{vh} vystup={}x{}@{:.3} vystup_4k={} teplota={} (H305)",
            rezimy[ri].sirka,
            rezimy[ri].vyska,
            rezimy[ri].obnova,
            if vystup_4k { "ano" } else { "nie" },
            teplota.map_or("?".into(), |t| format!("{t:.1}"))
        ));
        if let Some(r) = odporucanie_4k(teplota) {
            hlas(&r);
        }
    }
    // H168 (vlastník 9. 12., bod 27: zmena zvuku epizódy S3 = najprv čierna): film S3 so snímkovou frekvenciou, ktorú
    // prúd nehlási (fMP4 z HLS – „fps=?“), a predošlý prehrávač toho istého filmu nechal snímku v režime rovnakých
    // rozmerov (nový prehrávač po zmene stopy, H122; hostiteľ to potvrdí riadkom `PONECHAJ_REZIM` – nie pri ďalšom
    // dieli, kontrola H178 d4) → ten režim ostáva, bez modesetu (21:30:17: 23,976 → 50 Hz)
    let ri = match obrazovka.rezim_predosleho_prehravaca() {
        Some(j)
            if nazov == "s3"
                && !pevna_obnova
                && crate::kms::ponechat_rezim()
                && fps.is_none()
                && j != ri
                && rezim_pre_neznamu_frekvenciu(&rezimy[j], &rezimy[ri]) =>
        {
            hlas(&format!(
                "FILM_REZIM ostava={}x{}@{:.3} namiesto={:.3} dovod=fps_neznama",
                rezimy[j].sirka, rezimy[j].vyska, rezimy[j].obnova, rezimy[ri].obnova
            ));
            j
        }
        _ => ri,
    };
    // **H253 (vlastník 12. 12.: film S3 3–4 s čierna, prvá stanica po otvorení Živej TV 3–4 s):** nový proces
    // prehrávača – televízor už beží v režime (Domov, zoznam staníc) s rovnakými rozmermi a obnovou, ktorá je celým
    // násobkom snímkovej frekvencie (25p na 50 Hz, 30p na 60 Hz – každá snímka dve obnovenia, ako H122 pri staniciach
    // v tom istom procese) → režim ostáva, bez modesetu: televízor sa nesynchronizuje odznova [H: 1–2 s čiernej na
    // TV] a odpadne commit so zmenou režimu (denník 12. 12.: `FILM_OBRAZOVKA modeset=ano dovod=iny_rezim
    // commit_ms=180–200`). 23,976p a 24p na 50 Hz nie sú násobok – tie zmenu režimu majú ako doteraz.
    let ri = match obrazovka.nastaveny_rezim().is_none().then(|| obrazovka.rezim_crtc()).flatten() {
        Some(j)
            if (nazov == "s3" || nazov == "prud")
                && !pevna_obnova
                && j != ri
                && kms::rezim_ostava(&rezimy[j], &rezimy[ri], fps) =>
        {
            hlas(&format!(
                "FILM_REZIM ostava={}x{}@{:.3} namiesto={:.3} dovod=nasobok_fps",
                rezimy[j].sirka, rezimy[j].vyska, rezimy[j].obnova, rezimy[ri].obnova
            ));
            j
        }
        _ => ri,
    };
    // rovnaký režim (rozmery a obnova) sa v tom istom procese nenastavuje znova – televízor by sa synchronizoval
    // odznova; H66: v novom procese to isté rozhodne `Kms::nastav` podľa režimu CRTC v jadre (len rovina, bez modesetu)
    let rovnaky = obrazovka.nastaveny_rezim().is_some_and(|(r, _)| {
        (r.sirka, r.vyska, r.obnova) == (rezimy[ri].sirka, rezimy[ri].vyska, rezimy[ri].obnova)
            // H122: stanica – doterajší režim s násobkom snímkovej frekvencie ostáva (25p na 50 Hz, bez čiernej)
            || (nazov == "prud" && !pevna_obnova && kms::rezim_ostava(&r, &rezimy[ri], fps))
    });
    // H351: riadok denníka – režim filmu, voľba a dôvod (zajtrajšie porovnanie s `vynechanych=` vo FILM_VYSLEDOK)
    hlas(&riadok_rezimu_filmu(&rezimy[ri], fps, volba_obnovy, zdroj_volby, dovod_rezimu));
    // H309: HDR10 / HLG do televízora len podľa EDID (blok HDR Static Metadata), inak obraz ako SDR; metadáta idú
    // s novým režimom (jeden modeset), bez zmeny režimu samostatne; riadky EDID_HDR (pri filme HDR a pri 4K)
    // a FILM_HDR (pri filme HDR)
    let hdr = hdr_rozhodnutie(obrazovka, &stopa_videa, &rezimy, vh > 1080, hlas);
    obrazovka.priprav_hdr(hdr.as_ref().and_then(|x| x.0));
    if !rovnaky {
        obrazovka.nastav_pre_video(ri).map_err(|e| format!("režim {}: {e}", rezimy[ri].popis()))?;
    }
    hdr_vystupu(obrazovka, hdr, hlas);
    hlas(&riadok_obrazovky(karta, (!rovnaky).then(|| obrazovka.posledne_nastavenie()).flatten()));
    let (rezim, perioda) = obrazovka.nastaveny_rezim().ok_or("režim sa nenastavil")?;
    let ciel = kms::umiestnenie((vw, vh), zobrazene, (rezim.sirka as u32, rezim.vyska as u32));

    // A7: zvuk – schopnosti televízora a výstupu, potom jadro prehrávania vyberie cestu
    let (schopnosti, vystup, mut popis_zvuku, podklad) = schopnosti_zvuku(obrazovka);
    // H351 (skúška C): `film_bez_zvuku=ano` – bez zvukovej stopy, monotónne hodiny (ako výstup, ktorý sa nedal otvoriť)
    let (schopnosti, vystup) = if bez_zvuku_skuska {
        popis_zvuku = "nie(film_bez_zvuku_H351)".into();
        (bez_zvuku(), None)
    } else {
        (schopnosti, vystup)
    };
    let volby = volby_prehravania();
    let mut p = Prehravanie::otvor(k, &schopnosti, &volby).map_err(|e| e.to_string())?;
    let mut zvuk = None;
    // H229: dôvod cesty zvuku, keď zasiahla poistka (`alsa:…`, `hodiny:…`)
    let mut poistka = None;
    match (p.info().zvuk.clone(), vystup.as_ref()) {
        (Some(z), Some(vy)) => {
            let mut pokus = otvor_zvuk(vy, &z);
            // H229 – poistka: priechod alebo LPCM nad 2 kanály, ktoré ovládač odmietol alebo nehrá → hneď náš
            // dekodér a stereo (nie bez zvuku)
            if let Err((druh, e)) = &pokus
                && crate::cesta_zvuku::s_poistkou(&z)
            {
                let cesta = crate::cesta_zvuku::cesta(&z);
                hlas(&format!(
                    "FILM_UPOZORNENIE zvuk: {cesta} nejde ({druh}: {e}) – náš dekodér a stereo (H229)"
                ));
                // H239: poistka a, b – `priechod_odmietnuty:alsa|hodiny:…`; poistka c – zapamätať na tento televízor
                poistka = Some(crate::cesta_zvuku::dovod_poistky(&cesta, druh, e));
                if cesta == "priechod" {
                    zapamataj_zlyhanie_priechodu(podklad.odtlacok.as_deref(), &z.kodek, druh, true);
                }
                let stereo = crate::cesta_zvuku::stereo(&schopnosti);
                p = Prehravanie::otvor(otvor_kontajner(&|| {})?, &stereo, &volby)
                    .map_err(|e| e.to_string())?;
                pokus = match p.info().zvuk.clone() {
                    Some(z) => otvor_zvuk(vy, &z),
                    None => Err(("stopa", p.info().chyba_zvuku.clone().unwrap_or_default())),
                };
            }
            match pokus {
                Ok(pz) => {
                    let cesta = p.info().zvuk.as_ref().map(|z| z.cesta);
                    popis_zvuku = format!("{popis_zvuku}:{:?}:{}", cesta.unwrap_or(z.cesta), pz.popis());
                    zvuk = Some(pz);
                }
                Err((_, e)) => {
                    // výstup sa nedal otvoriť – znova bez zvuku (jadro prehrávania by inak čakalo na hodiny zo zvuku)
                    popis_zvuku = format!("nie({e})");
                    p = Prehravanie::otvor(otvor_kontajner(&|| {})?, &bez_zvuku(), &volby)
                        .map_err(|e| e.to_string())?;
                }
            }
        }
        (None, Some(_)) => {
            popis_zvuku =
                format!("nie({})", p.info().chyba_zvuku.clone().unwrap_or_else(|| "súbor bez zvuku".into()));
        }
        _ => {}
    }
    // H229: cesta zvuku a dôvod (EDID, voľba, poistka) – `FILM_ZVUK cesta=… dovod=… volba=…`
    if zvuk.is_some()
        && let Some(r) = riadok_cesty_zvuku(&p, &podklad, vystup.as_ref(), poistka.as_deref())
    {
        hlas(&r);
    }
    if zvuk.is_some() {
        hlas_priechod(&p, podklad.jadro_nlpcm, hlas);
        crate::vyrovnanie_filmov::vloz(&mut p);
    }
    hlas(&format!(
        "FILM verzia=1 subor={} kontajner={} tok={} video={vw}x{vh} fps={} dekoder={} rezim={}x{}@{:.3} \
         ciel={},{},{}x{} monotonne={} zvuk={} zmiesanie={} {} prekladane={}",
        nazov,
        p.info().format.meno(),
        v4l2::nazov(fourcc),
        fps.map_or("?".into(), |f| format!("{f:.3}")),
        popis_dekodera,
        rezim.sirka,
        rezim.vyska,
        rezim.obnova,
        ciel.0,
        ciel.1,
        ciel.2,
        ciel.3,
        if obrazovka.monotonne_casy() { "ano" } else { "nie" },
        popis_zvuku.replace(' ', "_"),
        zmiesanie_zvuku(&p),
        polia_kodeku_zvuku(&p),
        // 14. 12.: prekladané video zo sady parametrov (H.264 PAFF/MBAFF) – pruhy na 02 pri filme „fps=?“
        par.prekladane.map_or("?", |p| if p { "ano" } else { "nie" }),
    ));

    // H81: takt jadier, zásah strážcu, čas procesora a práca jadra prehrávania – `FILM_TEPLO` každých 30 s (slučka
    // hardvérového dekodéra) a za celý film pred `FILM_VYSLEDOK`
    let mut meranie = crate::meranie_filmu::MeranieFilmu::nove(Instant::now(), p.praca(), pocty_filmu(&p, v));
    // H50, H61: softvérový HEVC a H.264 – vlastná slučka (`prehravac_sw`): snímky NV12 v pamäti obrazu (H28), vlákno
    // dekodéra, chladný systém; hlásenie zvuku a štatistika synchronizácie spoločné s hardvérovou cestou
    let dekoder = match cesta {
        CestaVidea::Hw(d) => d,
        CestaVidea::Sw(kodek, vlakien) => {
            let par_sw = crate::prehravac_sw::ParametreObrazu {
                video: (vw, vh),
                zobrazene,
                rezim: (rezim.sirka as u32, rezim.vyska as u32),
                perioda_ns: perioda,
                hlasenie: Duration::from_secs(crate::prehravac_sw::HLASENIE_S),
            };
            let mut stat = StatZvuku::default();
            // H87: softvérová slučka meria ako hardvérová (kolo, kolo hostiteľa – OSD, `FILM_TEPLO` každých 30 s)
            let m = &mut meranie;
            let (r, sw) = crate::prehravac_sw::prehraj(
                &mut p,
                obrazovka,
                &mut zvuk,
                &mut stat,
                prikazy,
                kolo,
                par_sw,
                kodek,
                vlakien,
                najviac,
                start,
                v,
                hlas,
                m,
                &mut rozsah,
            );
            let r = r.map_err(|e| format!("{e} H50: posunov={} pauz={}", v.posunov, v.pauz));
            hlas(&crate::prehravac_sw::riadok_konca(kodek, &sw));
            // H322: rozsah H.264 za film (koľko SEI sa do dekodéra neposlalo)
            if let Some(r) = &rozsah {
                hlas(&r.riadok_konca());
            }
            koniec_merania(&mut meranie, &p, v, hlas);
            stat.obmedzenych = p.obmedzenych_ramcov_zvuku();
            stat.zmiesanie = zmiesanie_zvuku(&p);
            riadok_zvuku(&p, zvuk.as_ref(), vystup.as_ref(), &stat, hlas);
            drop(zvuk);
            synchronizacia_do_vysledku(&p, v);
            return r;
        }
    };
    // H260: takt VDEC_1 podľa filmu pred otvorením dekodéra (jadro ho uplatní pri každom spustení VDEC_1); po filme
    // `_po_filme` vráti 666 MHz
    let (mut takt_filmu, _po_filme) = takt_vdec1_pred_dekoderom(&dekoder.ovladac, tok, (vw, vh), fps, hlas);
    // H310: rozbor toku (hlavičky H.264, fps z časov paketov, hlásenia meson-vdec z jadra) – pred otvorením dekodéra,
    // aby hlásenia jadra od jeho spustenia boli v počtoch
    let mut rozbor =
        crate::rozbor_toku::RozborToku::novy(fourcc == v4l2::H264, fps_kontajnera, fps, rezim.obnova);
    let mut d = PrudDekodera::otvor(&dekoder.cesta, fourcc, vw, vh).map_err(|e| format!("dekodér: {e}"))?;
    v.start_dekoder_ms = Some(start.elapsed().as_millis() as u64);
    // H351: meson-vdec (X96, Odroid C4) – zásoba snímok pred zobrazením (riadok FILM_ZASOBA pri príprave snímok)
    d.zasoba_navyse = zasoba_snimok(&dekoder.ovladac);
    // H351: pri pevnej obnove (60 Hz pre 23,976) neskorú snímku radšej o jedno obnovenie oneskoriť ako vynechať
    p.nastav_odklad(odklad_snimky);
    // H331: meson-vdec H.264 (SM1) – rozbehová snímka pred prvým IDR (zlý prvý obraz po spustení dekodéra) a prepis
    // disable_deblocking_filter_idc 1/2 → 0 (pruhy); rozbehovú snímku vie vypnúť samomeranie tejto krabičky
    if dekoder.ovladac == "meson-vdec" && tok == TokVidea::H264 {
        use crate::obchadzka_h264 as o;
        let nova = o::Obchadzka::nova(o::ROZBEH, o::PREPIS_IDC);
        obchadzka = Some(
            if o::ROZBEH && crate::pocasie_domova::karta().is_some_and(|k| o::vypnuta_samomeranim(&k)) {
                nova.bez_rozbehu_podla_samomerania()
            } else {
                nova
            },
        );
    }
    // meson-vdec (S905X3 – X96, Odroid C4): značkám snímok sa neverí od začiatku – 1. 12. 14:26 (65cacd4) vrátil
    // pred prvou neznámou značkou aj značku o ~157 paketov dopredu (preskocenych=157, dekodovanych 546 zo ~700)
    if dekoder.ovladac == "meson-vdec" {
        v.poradie_od = Some(0);
    }
    let mut snimky = Snimky { kms: Vec::new(), kopia: None };
    let mut stat = StatZvuku::default();
    // H74: brána pred dekodérom (až od bodu prístupu so sadami parametrov) a strážca obrazu
    let mut brana = Brana::nova(tok);
    let mut straz = StrazObrazu::nova(Instant::now());
    // H127: vzorky prvých snímok a stav rovín (sivý nádych na začiatku – body 13, 22 testu 8. 12.)
    let mut zaciatok = ZaciatokObrazu::nove(zaciatok_obrazu::popis_farby(&par.farba));
    // H171 (body 33, 34 skúšky 9. 12.): živá stanica – sivé snímky dekodéra na začiatku sa neukážu; H236 (skúška
    // 12. 12.: „sivá obrazovka 1,5–2 s na začiatku filmu“): aj film S3 – pod nimi je čierna (`nastav_pre_video`)
    let mut cisty = if nazov == "s3" {
        zaciatok_obrazu::CistyZaciatok::film(start)
    } else {
        zaciatok_obrazu::CistyZaciatok::novy(nazov == "prud", start)
    };
    let r = slucka(
        &mut p,
        &mut d,
        obrazovka,
        &mut snimky,
        &mut zvuk,
        &mut stat,
        prikazy,
        kolo,
        (vw, vh),
        ciel,
        perioda,
        najviac,
        start,
        v,
        (
            &mut brana,
            &mut straz,
            v4l2::snimky_v_poradi_indexov(&dekoder.ovladac),
            &mut zaciatok,
            &mut cisty,
            &mut takt_filmu,
            &mut rozbor,
            PredDekoderom { rozsah: &mut rozsah, obchadzka: &mut obchadzka },
        ),
        &mut meranie,
        // H141 (nález H140 D3): film zo siete (S3, stanica) – dekodér spí až po dlhšej pauze
        nazov == "s3" || nazov == "prud",
        // H148: posun HLS (S3 plán HLS, stanica) začína segmentom, súbor a priamy prúd S3 indexom kontajnera
        if po_segmentoch { ZDROJ_SEGMENT } else { ZDROJ_INDEX },
    );
    // H127: film (stanica) skončil skôr ako posledná vzorka – riadok s tým, čo je
    if let Some(r) = zaciatok.riadok() {
        hlas(&r);
    }
    // H176 d2: stanica skončila skôr, ako ukázala snímku (rýchle prepínanie počas skrývania sivých snímok) – čo sa
    // skrylo a rozpis štartu aj tak
    if let Some(r) = cisty.riadok(Instant::now(), true) {
        hlas(&r);
    }
    if v.prvy_obraz_ms.is_none() && v.start_dekoder_ms.is_some() {
        hlas(&v.riadok_startu(cisty.skrytych()));
    }
    hlas(&straz.suhrn(&brana));
    // H310: čo v toku bolo (profil, rezy, odblokovanie), fps z časov paketov a hlásenia dekodéra z jadra
    for r in rozbor.riadky() {
        hlas(&r);
    }
    // H322: rozsah H.264 za film (koľko SEI sa do dekodéra neposlalo)
    if let Some(r) = &rozsah {
        hlas(&r.riadok_konca());
    }
    // H331: obchádzky SM1 za film (rozbehové snímky, prepísané rezy)
    if let Some(r) = obchadzka.as_ref().and_then(|o| o.riadok()) {
        hlas(&r);
    }
    // B 25. 12.: súhrn posunov za film (časy do prvej novej snímky) – pred FILM_VYSLEDOK
    if let Some(r) = v.suhrn_posunov.riadok() {
        hlas(&r);
    }
    koniec_merania(&mut meranie, &p, v, hlas);
    // H351: plynulosť filmu – režim a vynechané/odložené snímky (porovnanie 23,976 Hz a 60 Hz)
    hlas(&riadok_plynulosti(&rezim, dovod_rezimu, &p.stav(sys::monotonny_ns()).synchronizacia));
    // H47 (A, 6. 12. 2026): `FILM_CHYBA` so stavom dekodéra (beží fronta toku, buffre, snímky v dekodéri) a počtom
    // posunov – meno volania jadra a buffer dá chyba sama (`sklenik_v4l2`), číslo paketu `paketov` vo FILM_VYSLEDOK
    let r = r.map_err(|e| format!("{e} H47: {} posunov={} pauz={}", d.stav(), v.posunov, v.pauz));
    if d.dvojitych_vrateni > 0 {
        hlas(&format!("FILM_DEKODER dvojitych_vrateni={}", d.dvojitych_vrateni));
    }
    stat.obmedzenych = p.obmedzenych_ramcov_zvuku();
    stat.zmiesanie = zmiesanie_zvuku(&p);
    riadok_zvuku(&p, zvuk.as_ref(), vystup.as_ref(), &stat, hlas);
    drop(zvuk);
    // upratanie: rovina videa preč, až potom snímky (obvod obrazu ich nesmie čítať po zrušení). H122: stanica (aj
    // po `PONECHAJ_OBRAZ` od hostiteľa) – posledná snímka ostane na rovine, kým ďalšia stanica alebo ďalší prehrávač
    // neukáže prvú (karta drží jej buffer aj po zatvorení dekodéra); pri konci procesu ju `Kms::drop` zruší, po
    // `PONECHAJ_OBRAZ` nechá na obrazovke (CLOSEFB). H141 (nález H140): po spánku dekodéra (pauza > 10 s) je na
    // rovine kópia snímky – drží sa rovnako (predtým čierna, kým nový prehrávač neukázal prvú)
    let drzat = nazov == "prud" || kms::ponechat_obraz();
    let rozhodnutie = snimky.pri_upratani(obrazovka.zobrazena_snimka(), drzat, obrazovka.drzi_predoslu());
    if drzat {
        hlas(&format!("FILM_DRZANIE upratanie snimka={}", rozhodnutie.slovo()));
    }
    let drzana = match rozhodnutie {
        SnimkaPriUpratani::Dekoderova(fb) => snimky.vezmi(fb).map(|s| obrazovka.drz_snimku(s)),
        SnimkaPriUpratani::Kopia => snimky.kopia.take().map(|k| obrazovka.drz_kopiu(k)),
        // H176 D1: stanica skončila počas skrývania sivých snímok – na rovine je ešte snímka predošlej stanice,
        // ostáva aj pre ďalšiu (predtým rovina preč → čierna)
        SnimkaPriUpratani::Predosla => Some(()),
        SnimkaPriUpratani::Ziadna => None,
    };
    if drzana.is_none() {
        let _ = obrazovka.vypni_video();
    }
    snimky.zrus(obrazovka);
    drop(d);
    synchronizacia_do_vysledku(&p, v);
    r
}

/// H261: štart priechodu – výstup (I2S: bit „nie PCM“ dáva ovládač HDMI s úpravou jadra NLPCM; podrámce IEC 60958:
/// bit je v dátach), stav úpravy jadra, kodek a takt linky HDMI.
fn hlas_priechod(p: &Prehravanie, jadro_nlpcm: Option<bool>, hlas: &dyn Fn(&str)) {
    let Some(z) = p.info().zvuk.as_ref().filter(|z| z.nastavenie.priechod.is_some()) else { return };
    let i2s = z.nastavenie.format != orchidea_media::r5::FormatVzoriekHdmi::Iec958PodramecLe;
    hlas(&crate::cesta_zvuku::riadok_priechodu(i2s, jadro_nlpcm, &z.kodek, z.nastavenie.frekvencia));
}

/// H81: `FILM_TEPLO cast=celok` za celý film a súhrn (takt, strážca, CPU) do `FILM_VYSLEDOK`.
fn koniec_merania(
    m: &mut crate::meranie_filmu::MeranieFilmu,
    p: &Prehravanie,
    v: &mut Vysledok,
    hlas: &dyn Fn(&str),
) {
    let (riadok, suhrn) = m.koniec(Instant::now(), p.praca(), pocty_filmu(p, v));
    hlas(&riadok);
    v.zataz = Some(suhrn);
    // H504: čo robilo vyrovnanie hlasitosti (raz za film, bez názvu)
    if let Some(r) = p.zaznam_upravy() {
        hlas(&r);
    }
}

/// **H146 (rozhodnutie vlastníka 9. 12. 2026, 08:53):** AAC 5.1 zmiešať na stereo pred bankou filtrov „iba pri
/// X96“ – TV krabička bez vetrania, ktorá sa pri filme prehrieva (02 X96 8. 12.: 66 °C, strop 65). Na RPi,
/// Odroid C4 a ostatných doskách sa neprehrieva – tam ostáva zmiešanie po banke (bitovo ako doteraz).
fn zmiesat_aac_pred_bankou(model: &str) -> bool {
    model.contains("X96")
}

/// Voľby jadra prehrávania pre film a prúd tohto procesu: H146 – AAC pred bankou len na X96 (model z device tree;
/// len pri výstupe stereo – o zmiešaní rozhodne prevodník HDMI podľa televízora).
fn volby_prehravania() -> VolbyPrehravania {
    let model = std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
    VolbyPrehravania {
        zvuk: orchidea_media::hdmi::VolbyZvuku {
            aac_pred_bankou: zmiesat_aac_pred_bankou(model.trim_end_matches('\0')),
            // H332: AC-3 a E-AC-3 ako stereo PCM – hlasitosť reči na úroveň televízneho vysielania
            hlasitost_tv: true,
            ..Default::default()
        },
        ..VolbyPrehravania::default()
    }
}

/// **H332:** polia `dialnorm=<1–31|-> zisk_db=<x.x|->` riadka `FILM_ZVUK` – hlasitosť reči podľa toku AC-3/E-AC-3
/// (posledný rámec) a zosilnenie, ktoré dekodér uplatnil (hlasitosť pre televízor).
fn hlasitost_zvuku(p: &Prehravanie) -> String {
    riadok_hlasitosti(p.hlasitost_toku_zvuku().map(|h| (h.dialnorm, h.zisk_db)))
}

fn riadok_hlasitosti(h: Option<(u8, f32)>) -> String {
    match h {
        Some((dialnorm, zisk)) => format!("dialnorm={dialnorm} zisk_db={zisk:.1}"),
        None => "dialnorm=- zisk_db=-".into(),
    }
}

/// H146: pole `zmiesanie=` riadkov `FILM` a `FILM_ZVUK` – `pred_bankou`, `po_banke` alebo `-` (zvuk sa nezmiešava
/// alebo ho niet).
fn zmiesanie_zvuku(p: &Prehravanie) -> &'static str {
    p.info().zvuk.as_ref().map_or("-", |z| z.zmiesanie())
}

/// Riadok `FILM_ZVUK` (H50: spoločný pre hardvérový aj softvérový dekodér). H229: na konci cena zvuku
/// ([`cena_zvuku`]).
fn riadok_zvuku(
    p: &Prehravanie,
    zvuk: Option<&PrudZvuku>,
    vystup: Option<&VystupZvuku>,
    stat: &StatZvuku,
    hlas: &dyn Fn(&str),
) {
    if let (Some(z), Some(vy)) = (zvuk, vystup) {
        hlas(&format!(
            "FILM_ZVUK zariadenie={} nastavenie={} ramcov={} podteceni={} oneskorenie_ms={:.0} {} obmedzenych={} \
             zmiesanie={} {} {}",
            vy.zariadenie,
            z.popis().replace(' ', "_"),
            z.zapisanych,
            z.podteceni,
            stat.oneskorenie_max as f64 * 1000.0 / z.takt().max(1) as f64,
            z.riadok_pauzy(),
            stat.obmedzenych,
            if stat.zmiesanie.is_empty() { "-" } else { stat.zmiesanie },
            cena_zvuku(p, z.ramcov_spolu, z.takt(), stat.budeni),
            hlasitost_zvuku(p)
        ));
        riadok_konca_priechodu(p, z, hlas);
    }
}

/// **H239:** koniec filmu s priechodom – `FILM_ZVUK_PRIECHOD format=… rychlost_hz=… podteceni=… chyb=… pauz=…
/// posunov=…`.
fn riadok_konca_priechodu(p: &Prehravanie, z: &PrudZvuku, hlas: &dyn Fn(&str)) {
    // H274: registre vysielača HDMI aj na konci filmu s pokusom – stav vzorkovača (IH_AS_STAT0) po prehrávaní
    if z.pokus.is_some()
        && let Some(r) = crate::zvuk_cesta::priecinok_registrov_hdmi(Path::new("/"))
            .and_then(|d| crate::zvuk_cesta::registre_zvuku_hdmi(&d))
    {
        hlas(&format!("ZVUK_HDMI_REGISTRE cesta=priechod_koniec {r}"));
    }
    if let Some(info) = p.info().zvuk.as_ref().filter(|_| z.priechod()) {
        hlas(&crate::cesta_zvuku::riadok_konca(
            &info.kodek,
            z.takt(),
            z.podteceni,
            z.chyb(),
            (z.pauz_zariadenim + z.pauz_programom, z.posunov, z.zastaveni),
        ));
    }
}

/// **H229 (vlastník 12. 12.: „úsporný, efektívny“ – koľko zvuk stojí na 02 X96):** polia `FILM_ZVUK`
/// `dekoder=<kodek|priechod|vonkajsi> ms_na_s=<čas dekódovania a prevodu do formátu ALSA na 1 s zvuku> budeni_s=<dávky
/// zápisu do zariadenia za 1 s zvuku>`. Čas zvuku = rámce zapísané za celý film / takt linky (pri priechode E-AC-3
/// 192 kHz – stále sekundy zvuku). Dekódovanie a prevod zo [`PracaJadra`](orchidea_media::prehravanie::PracaJadra).
fn cena_zvuku(p: &Prehravanie, ramcov_spolu: u64, takt: u32, budeni: u64) -> String {
    let dekoder = match p.info().zvuk.as_ref() {
        Some(z) if z.dekoder() == "vlastny" => meno_kodeku_zvuku(&z.kodek),
        Some(z) => z.dekoder().to_string(),
        None => "-".into(),
    };
    let praca = p.praca();
    let cena = riadok_ceny_zvuku(
        &dekoder,
        praca.dekodovanie_zvuku_ns + praca.prevod_zvuku_ns,
        ramcov_spolu,
        takt,
        budeni,
    );
    // H233: pakety zvuku, ktoré dekodér odmietol (AC-3/E-AC-3 – napr. ECPL – hrali ako ticho svojej dĺžky)
    format!("{cena} odmietnutych={}", p.stav(sys::monotonny_ns()).chybnych_paketov_zvuku)
}

/// H229: text polí [`cena_zvuku`] (bez zvuku `ms_na_s=- budeni_s=-`).
fn riadok_ceny_zvuku(dekoder: &str, praca_ns: u64, ramcov_spolu: u64, takt: u32, budeni: u64) -> String {
    let sekund = ramcov_spolu as f64 / takt.max(1) as f64;
    if sekund < 0.001 {
        return format!("dekoder={dekoder} ms_na_s=- budeni_s=-");
    }
    format!(
        "dekoder={dekoder} ms_na_s={:.2} budeni_s={:.2}",
        praca_ns as f64 / 1e6 / sekund,
        budeni as f64 / sekund
    )
}

/// Štatistika synchronizácie jadra prehrávania do výsledku (H50: spoločná pre obe cesty).
fn synchronizacia_do_vysledku(p: &Prehravanie, v: &mut Vysledok) {
    let st = p.stav(sys::monotonny_ns());
    v.zobrazenych = st.synchronizacia.zobrazenych;
    v.vynechanych = st.synchronizacia.vynechanych;
    v.opakovanych = st.synchronizacia.opakovanych;
    v.skratenych = st.synchronizacia.skratenych;
    v.odchylka_priemer_ms = st.synchronizacia.priemerna_odchylka_ns() as f64 / 1e6;
    v.odchylka_najviac_ms = st.synchronizacia.najvacsia_odchylka_ns as f64 / 1e6;
}

/// Prúd len so zvukom (rádio, I2): bez obrazovky. Riadok `PRUD_LEN_ZVUK` povie hostiteľovi, že obrazovka ostáva
/// jemu; potom `FILM` ako pri videu (bez polí obrazu).
#[allow(clippy::too_many_arguments)]
fn prehraj_len_zvuk(
    nazov: &str,
    k: Box<dyn Kontajner>,
    kolo: &mut dyn FnMut(&mut Prehravanie, u64, Option<&mut Kms>),
    najviac: Option<Duration>,
    hlas: &dyn Fn(&str),
    prikazy: &mut dyn FnMut() -> Option<Prikaz>,
    start: Instant,
    v: &mut Vysledok,
) -> Result<(), String> {
    hlas("PRUD_LEN_ZVUK");
    let (schopnosti, vystup, mut popis_zvuku, podklad) = schopnosti_zvuku_z_edid(edid_zo_sysfs());
    let vystup = vystup.ok_or_else(|| format!("zvuk: {popis_zvuku}"))?;
    let volby = volby_prehravania();
    let mut p = Prehravanie::otvor(k, &schopnosti, &volby).map_err(|e| e.to_string())?;
    // H433: ladenie 432 Hz a vyrovnanie hlasitosti – len hudba a rádiá, keď ich LÝRA zapla (inak nič)
    p.nastav_upravu_zvuku(lyra_ladenie::uprava::z_prostredia());
    let z = p.info().zvuk.clone().ok_or_else(|| {
        format!("zvuk: {}", p.info().chyba_zvuku.clone().unwrap_or_else(|| "prúd bez zvuku".into()))
    })?;
    // H229: aj tu poistka (priechod, LPCM nad 2 kanály) – prúd sa nedá otvoriť znova, preto len chyba do denníka;
    // H239: zlyhaný priechod sa zapamätá (ďalší prúd na tomto televízore pôjde stereo)
    let mut zvuk = otvor_zvuk(&vystup, &z).map_err(|(druh, e)| {
        if crate::cesta_zvuku::cesta(&z) == "priechod" {
            zapamataj_zlyhanie_priechodu(podklad.odtlacok.as_deref(), &z.kodek, druh, false);
        }
        format!("zvuk: {druh}: {e}")
    })?;
    popis_zvuku = format!("{popis_zvuku}:{:?}:{}", z.cesta, zvuk.popis());
    if let Some(r) = riadok_cesty_zvuku(&p, &podklad, Some(&vystup), None) {
        hlas(&r);
    }
    hlas(&format!(
        "FILM verzia=1 subor={} kontajner={} tok=- video=- fps=- dekoder=- rezim=- ciel=- monotonne=- zvuk={} \
         zmiesanie={} {}",
        nazov,
        p.info().format.meno(),
        popis_zvuku.replace(' ', "_"),
        zmiesanie_zvuku(&p),
        polia_kodeku_zvuku(&p),
    ));
    let mut stat = StatZvuku::default();
    let r = slucka_zvuku(&mut p, &mut zvuk, &mut stat, prikazy, kolo, najviac, start, v);
    hlas(&format!(
        "FILM_ZVUK zariadenie={} nastavenie={} ramcov={} podteceni={} oneskorenie_ms={:.0} {} obmedzenych={} \
         zmiesanie={} {} {}",
        vystup.zariadenie,
        zvuk.popis().replace(' ', "_"),
        zvuk.zapisanych,
        zvuk.podteceni,
        stat.oneskorenie_max as f64 * 1000.0 / zvuk.takt().max(1) as f64,
        zvuk.riadok_pauzy(),
        p.obmedzenych_ramcov_zvuku(),
        zmiesanie_zvuku(&p),
        cena_zvuku(&p, zvuk.ramcov_spolu, zvuk.takt(), stat.budeni),
        hlasitost_zvuku(&p)
    ));
    riadok_konca_priechodu(&p, &zvuk, hlas);
    r
}

/// Slučka len so zvukom: príkazy, kolo hostiteľa, dopĺňanie zariadenia a čakanie na miesto v ňom (bez obrazovky).
/// Keď jadro prehrávania zvuk ešte nemá (prúd zo siete), čaká sa 50 ms – nie naprázdno.
#[allow(clippy::too_many_arguments)]
fn slucka_zvuku(
    p: &mut Prehravanie,
    z: &mut PrudZvuku,
    stat: &mut StatZvuku,
    prikazy: &mut dyn FnMut() -> Option<Prikaz>,
    kolo: &mut dyn FnMut(&mut Prehravanie, u64, Option<&mut Kms>),
    najviac: Option<Duration>,
    start: Instant,
    v: &mut Vysledok,
) -> Result<(), String> {
    let mut cakajuci: Option<(Vec<u8>, usize)> = None;
    let mut posledne_meranie = Instant::now();
    // H109: pauza zariadenia zvuku, ktoré pauzu nevie – po pokračovaní posun na miesto pauzy (alebo na cieľ posunu
    // počas nej). H118: `PrudZvuku::pauza` pauzu urobí vždy (zariadením alebo programom) a vráti `true` – posun po
    // pauze sa už nerobí (X96 8. 12.: reštart dekodéra = 1 s čierna); ostáva len ako poistka
    let mut pauza_bez_zvuku = PauzaBezZvuku::default();
    loop {
        if najviac.is_some_and(|m| start.elapsed() >= m) {
            return Ok(());
        }
        kolo(p, u64::from(v.posunov), None);
        // H126: Pokračovať z dávky – zariadenie sa pustí až po posunoch dávky (aj pri poradí Pokračovať, posun);
        // H131: neskoršia Pauza tej istej dávky ho nepustí
        let mut pustit_zvuk = PustenieZvuku::default();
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
                    pustit_zvuk.pauza();
                    if !z.pauza(true) {
                        pauza_bez_zvuku.zacni(st.cas_ns);
                    }
                    None
                }
                Prikaz::Pokracuj if st.pauza => {
                    p.pokracuj(t);
                    let c = pauza_bez_zvuku.pokracuj(None);
                    if c.is_none() {
                        pustit_zvuk.pokracuj();
                    }
                    c
                }
                Prikaz::Posun(o) => st.cas_ns.map(|c| (c + o).max(0)),
                Prikaz::PosunNa(c) => Some(CasovaOs::z_info(p.info()).orez(c)),
                _ => None,
            };
            if let Some(ciel_ns) = posun_na {
                p.posun(ciel_ns, Posun::Presny).map_err(|e| format!("posun: {e}"))?;
                v.posunov += 1;
                // H109: posun počas pauzy bez zvuku – po Pokračovať od cieľa, nie späť na miesto pauzy
                pauza_bez_zvuku.posunute(ciel_ns);
                z.zahod();
                cakajuci = None;
            }
        }
        z.po_prikazoch(false, pustit_zvuk.pustit());
        let mut zapisane = false;
        let mut nema_zvuk = false;
        for _ in 0..64 {
            if cakajuci.is_none() {
                match p.dalsi_zvuk() {
                    Ok(Some(b)) => cakajuci = Some((b.data, 0)),
                    Ok(None) => {
                        nema_zvuk = true;
                        break;
                    }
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
        stat.budeni += zapisane as u64;
        if (zapisane || posledne_meranie.elapsed() >= Duration::from_millis(250))
            && let Some(m) = z.meranie()
        {
            stat.oneskorenie_max = stat.oneskorenie_max.max(m.oneskorenie_ramcov as i64);
            p.meranie_zvuku(m);
            posledne_meranie = Instant::now();
            snimok_registrov_priechodu(z);
        }
        if cakajuci.is_none() && p.stav(sys::monotonny_ns()).koniec_zvuku {
            let t = Instant::now();
            while z.oneskorenie().is_some_and(|d| d > 0) && t.elapsed() < Duration::from_secs(3) {
                std::thread::sleep(Duration::from_millis(20));
            }
            return Ok(());
        }
        // H118: pri pauze programom má prázdne zariadenie miesto stále – nečaká sa naň (slučka by sa budila naprázdno)
        if cakajuci.is_some() && z.moze_zapisovat() {
            sys::cakaj_na_viac(&[(z.fd(), POLLOUT)], 100).map_err(|e| format!("čakanie: {e}"))?;
        } else if nema_zvuk || cakajuci.is_some() {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// **H126/H131:** pustenie zariadenia zvuku po dávke príkazov kola slučky (`PrudZvuku::po_prikazoch` – až po
/// posunoch dávky). H131 (nález H129 d1): rozhoduje posledné z Pokračovať a Pauza – dávka `[Pokračovať, Pauza]`
/// (dvojklik OK, dávka z OSD alebo CEC počas pomalého kola) zariadenie nepustí: prehrávač stojí v pauze a zvuk
/// v zariadení nesmie dohrať (hodiny zvuku by po pokračovaní poskočili).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PustenieZvuku(bool);

impl PustenieZvuku {
    /// Pokračovať (bez posunu na miesto pauzy) – zariadenie pustiť po dávke.
    pub(crate) fn pokracuj(&mut self) {
        self.0 = true;
    }

    /// Pauza – zariadenie ostáva pozastavené (aj keď skôr v dávke bolo Pokračovať).
    pub(crate) fn pauza(&mut self) {
        self.0 = false;
    }

    /// Pustiť zariadenie po dávke?
    pub(crate) fn pustit(self) -> bool {
        self.0
    }
}

/// Štatistika zvuku počas prehrávania (H50: aj pre slučku softvérového dekodéra `prehravac_sw`).
#[derive(Default)]
pub(crate) struct StatZvuku {
    pub(crate) oneskorenie_max: i64,
    /// H118: rámce stlmené obmedzovačom zmiešania na stereo (`FILM_ZVUK obmedzenych=`)
    pub(crate) obmedzenych: u64,
    /// H146: kde sa zmiešava na stereo (`FILM_ZVUK zmiesanie=` – [`zmiesanie_zvuku`])
    pub(crate) zmiesanie: &'static str,
    /// **H229:** kolá slučky, v ktorých sa zvuk zapísal do zariadenia (dávka po prebudení – `FILM_ZVUK budeni_s=`)
    pub(crate) budeni: u64,
}

#[allow(clippy::too_many_arguments)]
fn slucka(
    p: &mut Prehravanie,
    d: &mut PrudDekodera,
    obrazovka: &mut Kms,
    snimky: &mut Snimky,
    zvuk: &mut Option<PrudZvuku>,
    stat: &mut StatZvuku,
    prikazy: &mut dyn FnMut() -> Option<Prikaz>,
    kolo: &mut dyn FnMut(&mut Prehravanie, u64, Option<&mut Kms>),
    zdroj: (u32, u32),
    ciel: (u32, u32, u32, u32),
    perioda: i64,
    najviac: Option<Duration>,
    start: Instant,
    v: &mut Vysledok,
    (brana, straz, poradie, zaciatok, cisty, takt_filmu, rozbor, PredDekoderom { rozsah, obchadzka }): (
        &mut Brana,
        &mut StrazObrazu,
        bool,
        &mut ZaciatokObrazu,
        &mut zaciatok_obrazu::CistyZaciatok,
        &mut Option<TaktFilmu>,
        &mut crate::rozbor_toku::RozborToku,
        PredDekoderom<'_>,
    ),
    meranie: &mut crate::meranie_filmu::MeranieFilmu,
    siet: bool,
    zdroj_posunu: &'static str,
) -> Result<(), String> {
    // H74: stlačenia pretáčania sa zbierajú, posun ide raz po krátkom pokoji
    let mut pret = Pretacanie::default();
    // id snímky (časová značka paketu) → index buffra CAPTURE, kým ju drží jadro prehrávania alebo obrazovka
    let mut drzane: HashMap<u64, u32> = HashMap::new();
    // pakety v dekodéri: (čas zobrazenia, id) a id → čas – na priradenie snímok s neznámou značkou (A6, X96)
    let mut v_dekoderi: std::collections::BTreeSet<(i64, u64)> = std::collections::BTreeSet::new();
    let mut cas_paketu: HashMap<u64, i64> = HashMap::new();
    // H331: paket filmu, pred ktorý išla rozbehová snímka (tá zabrala jeho buffer toku) – ide v ďalšom kroku
    let mut odlozeny: Option<orchidea_media::r5::PaketVidea> = None;
    let mut najviac_v_dekoderi = 64usize;
    let mut posledna_snimka = Instant::now();
    // prepínaná snímka (id) a snímka, ktorú nahradí – uvoľní sa až po dokončení prepnutia
    let mut prepinana: Option<(u64, Option<u64>)> = None;
    let mut koniec_toku = false;
    let mut koniec_dekodera = false;
    // blok zvuku, ktorý sa celý nezmestil do zariadenia (bajty a koľko z nich je už zapísaných)
    let mut cakajuci: Option<(Vec<u8>, usize)> = None;
    let mut posledne_meranie = Instant::now();
    obrazovka.cakaj_na_obnovu().map_err(|e| format!("čakanie na obnovenie: {e}"))?;
    let mut posledna_udalost = Instant::now();
    // pauza zariadenia zvuku, ktoré pauzu nevie: po pokračovaní posun na to isté miesto (H109: alebo na cieľ posunu
    // počas pauzy). H118: `PrudZvuku::pauza` pauzu urobí vždy bez posunu (vráti `true`) – ostáva len ako poistka
    let mut pauza_bez_zvuku = PauzaBezZvuku::default();
    // H136: chladná pauza – posledná činnosť (pauza, posun počas nej), posledná snímka z dekodéra, ticho slučky,
    // spánok dekodéra (od kedy, miesto pauzy); kópia poslednej snímky na rovine videa je `snimky.kopia`
    let mut cinnost = Instant::now();
    let mut snimka_od = Instant::now();
    let mut ticho = false;
    let mut spanok: Option<(Instant, i64)> = None;
    let mut spanok_zlyhal = false;
    // H497: meranie pokračovania od stlačenia a horúca krabička (dekodér zaspí skôr)
    let mut pokracovanie = pokracovanie::Pokracovanie::nove(siet);
    let mut horuco = pokracovanie::Horuco::default();
    let mut miesto_pauzy: Option<i64> = None;
    let mut prebudenie_od: Option<Instant> = None;
    // H148: od kedy je na rovine kópia snímky z posunu počas hrania (riadok FILM_POSUN_OBRAZ, nie FILM_SPANOK)
    let mut kopia_posunu: Option<Instant> = None;
    // H195: po posune s kópiou na rovine sa sivé snímky dekodéra nezobrazia (ostáva kópia) – `FILM_POSUN_CISTY`
    let mut cisty_posun: Option<zaciatok_obrazu::CistyZaciatok> = None;
    // H195: strážny časovač slučky – kolo, ktoré stojí 3 s, do denníka s časťou kola; po 8 s koniec prehrávača
    // (10. 12. 17:39 na 02 slučka po posune stála do reštartu napájaním)
    // H196 D6: film zo súboru – čítanie kontajnera v slučke (USB disk po spánku) má dlhšiu lehotu
    let straz_slucky = StrazcaSlucky::spusti(!siet);
    // H195: chybné pakety obrazu po sebe – kolo ich prečíta najviac `CHYB_V_KOLE` (inak nekonečné kolo bez výstupu)
    let mut chyb_po_sebe: u32 = 0;
    // H351: úseky plynulosti (riadok FILM_PLYNULOST_USEK každých 10 s)
    let pocty_plynulosti = |p: &Prehravanie, v: &Vysledok| {
        let st = p.stav(sys::monotonny_ns());
        (
            st.synchronizacia,
            crate::plynulost::Pocty {
                bez_snimky: v.bez_snimky,
                neprijatych: v.neprijatych,
                skokov_hodin: st.skokov_hodin,
            },
        )
    };
    let obnova_hz = if perioda > 0 { 1e9 / perioda as f64 } else { 0.0 };
    let mut plynulost = {
        let (s, c) = pocty_plynulosti(p, v);
        crate::plynulost::UsekPlynulosti::novy(Instant::now(), s, c)
    };
    loop {
        if let Some(r) = straz_slucky.pokrok() {
            println!("{r}");
        }
        // H81: čas kola mimo čakania a riadok `FILM_TEPLO` každých 30 s (vzorka taktu raz za sekundu)
        let kolo_od = Instant::now();
        pokracovanie.kolo();
        if let Some(r) = meranie.kolo(kolo_od, p.praca(), || pocty_filmu(p, v)) {
            println!("{r}");
        }
        {
            let (s, c) = pocty_plynulosti(p, v);
            if let Some(r) = plynulost.riadok(kolo_od, obnova_hz, &s, c) {
                println!("{r}");
            }
        }
        // H131 (nález H129 D3): cudzia snímka (predošlá stanica, predošlý prehrávač) bez vlastnej do lehoty → čierna
        // H135 (nález H134 d5): počas pauzy lehota cudzej snímky stojí
        if let Some(r) = obrazovka.lehota_drzania(kolo_od, p.stav(sys::monotonny_ns()).pauza) {
            println!("{r}");
        }
        if najviac.is_some_and(|m| start.elapsed() >= m) {
            return Ok(());
        }
        // S3 (D): hlásenie priebehu a obnova adresy – pri súbore nič
        let hostitel_od = Instant::now();
        kolo(p, u64::from(v.posunov), Some(&mut *obrazovka));
        meranie.hostitel(hostitel_od.elapsed());
        // 0. príkazy ovládača (A8); H74: posun (pretáčanie) cez `pret` – od poslednej známej polohy, aj keď hodiny
        // po predošlom posune ešte nebežia (predtým sa také stlačenie zahodilo)
        pret.poloha(p.stav(sys::monotonny_ns()).cas_ns);
        let mut posun_na: Option<(i64, u32)> = None;
        // H126 (nález H125 bod 2): Pokračovať z tejto dávky – zariadenie zvuku sa pustí až po posune tohto kola
        // (`PrudZvuku::po_prikazoch`: najprv vyprázdniť), inak zahrá zvuk spred cieľa; H131: Pauza po ňom nie
        let mut pustit_zvuk = PustenieZvuku::default();
        straz_slucky.etapa(Etapa::Prikazy);
        while let Some(pr) = prikazy() {
            let t = sys::monotonny_ns();
            let st = p.stav(t);
            let pr = match pr {
                Prikaz::PauzaAleboPokracuj if st.pauza => Prikaz::Pokracuj,
                Prikaz::PauzaAleboPokracuj => Prikaz::Pauza,
                x => x,
            };
            match pr {
                Prikaz::Stop => return Ok(()),
                Prikaz::Pauza if !st.pauza => {
                    p.pauza(t);
                    v.pauz += 1;
                    pustit_zvuk.pauza();
                    // H136: odtiaľ sa počíta ticho slučky a spánok dekodéra
                    cinnost = Instant::now();
                    spanok_zlyhal = false;
                    pokracovanie.pauza();
                    // H141 (nález H140 d7): tesne po posune hodiny čas nemajú – miesto pauzy je cieľ posunu (inak by sa
                    // táto pauza neuspala: `bez_obrazu`)
                    miesto_pauzy = st.cas_ns.or(pret.posledna_poloha());
                    if let Some(z) = zvuk.as_mut()
                        && !z.pauza(true)
                    {
                        pauza_bez_zvuku.zacni(st.cas_ns);
                    }
                }
                Prikaz::Pokracuj if st.pauza => {
                    p.pokracuj(t);
                    let hrane =
                        zvuk.as_mut().map(|z| z.meranie().map_or(z.zapisanych, |m| pokracovanie::hrane(&m)));
                    pokracovanie.zacni(cinnost.elapsed(), spanok.is_some(), hrane);
                    // H109: posun z tejto dávky príkazov (`PosunNa`) a pretáčanie, ktoré ešte čaká na pokoj, majú
                    // prednosť pred miestom pauzy
                    match pauza_bez_zvuku.pokracuj(posun_na.map(|(c, _)| c).or(pret.ciel())) {
                        Some(c) => {
                            pret.zrus();
                            let stlaceni = posun_na.map_or(0, |(_, n)| n);
                            posun_na = Some((c, stlaceni));
                        }
                        None => pustit_zvuk.pokracuj(),
                    }
                }
                // H105: pretáčanie sa zbiera, presný cieľ z OSD (`PosunNa`) ide hneď
                Prikaz::Posun(_) | Prikaz::PosunNa(_) => {
                    if let Some(x) = pret.prikaz(pr, Instant::now(), CasovaOs::z_info(p.info())) {
                        posun_na = Some(x);
                    }
                }
                _ => {}
            }
        }
        if posun_na.is_none() {
            posun_na = pret.hotovy(Instant::now());
        }
        // H136: spiaci dekodér sa zobudí pri Pokračovať (posun na miesto pauzy – presný, od predošlej kľúčovej
        // snímky) alebo pri posune počas pauzy; kópia snímky ostáva na rovine videa, kým ju nenahradí nová
        let mut prebudenie = None;
        if let Some((od, miesto)) = spanok {
            let pauza = p.stav(sys::monotonny_ns()).pauza;
            if posun_na.is_some() || !pauza {
                // H141 (nález H140 d1): Pokračovať, kým čaká zbierané pretáčanie – jeden posun rovno na jeho cieľ
                // (predtým na miesto pauzy a po pokoji druhý posun na cieľ: druhý reštart dekodéra s krátkou čiernou)
                if posun_na.is_none() {
                    posun_na = pret.hned();
                }
                let ako = if posun_na.is_some() { Prebudenie::Posun } else { Prebudenie::Pokracuj };
                posun_na.get_or_insert((miesto, 0));
                spanok = None;
                prebudenie = Some(ako);
                prebudenie_od = (!pauza).then(Instant::now);
                println!("{}", spanok_dekodera::riadok_prebudenia(ako, od.elapsed(), siet));
            }
        } else if prebudenie_od.is_none()
            && kopia_posunu.is_none()
            && snimky.kopia.is_some()
            && !p.stav(sys::monotonny_ns()).pauza
        {
            // posun počas spánku a Pokračovať neskôr – čas obnovy od Pokračovať
            prebudenie_od = Some(Instant::now());
        }
        let posunute = posun_na.is_some();
        if let Some((ciel_ns, stlaceni)) = posun_na {
            // B 25. 12.: začiatok posunu pre súhrn (do prvej novej snímky)
            let zaciatok_posunu = Instant::now();
            let od = p.stav(sys::monotonny_ns()).cas_ns;
            straz_slucky.etapa(Etapa::Posun);
            // H195: pretáčanie v súbore s indexom – na kľúčovú snímku do 1 s od cieľa (bez dekódovania naprázdno)
            let presne = prebudenie.is_some() || p.stav(sys::monotonny_ns()).pauza;
            let sposob = sposob_posunu(zdroj_posunu, presne, od, ciel_ns);
            let r = match p.posun(ciel_ns, sposob) {
                Ok(r) => r,
                // H136: posun po spánku zlyhal – obraz odznova od ďalšieho bodu prístupu (ako strážca obrazu)
                Err(e) if prebudenie.is_some() => {
                    println!("{}", spanok_dekodera::riadok_chyby_posunu(&e.to_string()));
                    Posunute { cas_ns: ciel_ns, uvolni: p.znova_obraz() }
                }
                Err(e) => return Err(format!("posun: {e}")),
            };
            // B 26. 12.: pretáčanie filmu zo siete – od kľúča, ktorý našiel kontajner
            let prah_siete = prah_siete_po_posune(p, siet, presne, od, ciel_ns, r.cas_ns);
            pokracovanie.posun();
            if prebudenie == Some(Prebudenie::Pokracuj) {
                p.nastav_prah_posunu(Some(pokracovanie.prebudeny(ciel_ns, r.cas_ns))); // H497: najviac 1 s späť
            }
            v.posunov += 1;
            pret.posunute(ciel_ns);
            // H109: posun počas pauzy bez zvuku – po Pokračovať od cieľa, nie späť na miesto pauzy
            pauza_bez_zvuku.posunute(ciel_ns);
            // H136: posun počas pauzy – ticho a spánok znova od neho, miesto pauzy = cieľ
            if p.stav(sys::monotonny_ns()).pauza {
                cinnost = Instant::now();
                miesto_pauzy = Some(ciel_ns);
                spanok_zlyhal = false;
            }
            // H141 (nález H140 d2): kópia len keď ju rovina naozaj ukazuje
            let mut na_rovine =
                kopia_na_rovine(snimky.kopia.as_ref().map(|k| k.fb()), obrazovka.zobrazena_snimka());
            // H148: meson-vdec vypína pri posune rovinu videa (čierna, kým nepríde nová snímka – zo siete aj
            // sekundy) – posledná zobrazená snímka sa skopíruje a ostane na obrazovke; chyba = čierna ako doteraz
            straz_slucky.etapa(Etapa::Kopia);
            let kopia = if !na_rovine && poradie {
                match kopia_zobrazenej(d, obrazovka, snimky, zdroj, true) {
                    Ok(t) => t,
                    Err(e) => {
                        println!("FILM_POSUN_KOPIA chyba={}", e.replace(' ', "_"));
                        None
                    }
                }
            } else {
                None
            };
            if kopia.is_some() {
                na_rovine =
                    kopia_na_rovine(snimky.kopia.as_ref().map(|k| k.fb()), obrazovka.zobrazena_snimka());
                kopia_posunu.get_or_insert_with(Instant::now);
            }
            // H195: kópia na rovine – sivé snímky po reštarte dekodéra sa skryjú (riadok predošlého posunu, ak
            // ešte nebol, ide teraz)
            if let Some(r) = cisty_posun.as_mut().and_then(|c| c.riadok(Instant::now(), true)) {
                println!("{r}");
            }
            cisty_posun =
                (na_rovine && poradie).then(|| zaciatok_obrazu::CistyZaciatok::po_posune(Instant::now()));
            straz_slucky.etapa(Etapa::DekoderOdznova);
            let zaradenych =
                dekoder_odznova(d, obrazovka, &mut drzane, &mut prepinana, r.uvolni, poradie, na_rovine)?;
            straz.zatvorena("posun", zdroj_posunu, true, brana, Instant::now());
            brana.novy_dekoder();
            // H331: po novom spustení dekodéra znova rozbehová snímka; odložený paket spred posunu neplatí
            odlozeny = None;
            if let Some(o) = obchadzka.as_mut() {
                o.novy_dekoder();
            }
            let posun = (ciel_ns, od, r.cas_ns, sposob, prah_siete);
            zapis_posun(v, zaciatok_posunu, posun, (stlaceni, zaradenych), kopia);
            v_dekoderi.clear();
            cas_paketu.clear();
            cakajuci = None;
            koniec_toku = false;
            koniec_dekodera = false;
        }
        // H126: zvuk po posune vyprázdniť a až potom pustiť pauzu
        if let Some(z) = zvuk.as_mut() {
            z.po_prikazoch(posunute, pustit_zvuk.pustit());
        }
        // H74: strážca – po (re)štarte bez obrazu a dekodér 3 s nič nevrátil, hoci pakety čaká → znova od ďalšieho
        // bodu prístupu (IPTV 7. 12. 21:36: 16,5 s čierna obrazovka so zvukom, dekodovanych=8 zobrazenych=0)
        // H260: ochrana nižšieho taktu VDEC_1 – dekodér nestíha (vynechané snímky dve okná po sebe) → 666 MHz a
        // zapamätať druh obsahu. H270 (02 X96 Max Plus 14. 12. [F]: po reštarte dekodéra pri zmene taktu 250 → 666 MHz
        // už nevrátil ani snímku – 3 reštarty „bez_obrazu“, čierna obrazovka): dekodér sa počas filmu **nereštartuje**;
        // jadro nový takt uplatní pri ďalšom spustení VDEC_1 (posun, prebudenie z pauzy, ďalší film)
        if let Some(t) = takt_filmu.as_mut().filter(|t| t.strazca.mhz() != 0) {
            let s = p.stav(sys::monotonny_ns());
            if let Some(n) = t.strazca.kolo(
                Instant::now(),
                s.synchronizacia.zobrazenych,
                s.synchronizacia.vynechanych,
                u64::from(v.posunov),
                s.pauza || spanok.is_some(),
            ) {
                // H323: frekvencia z časov paketov nesúhlasí s režimom → vynechávanie nie je od taktu
                t.vrat_plny(&n, rozbor.nezhoda_fps());
            }
        }
        if straz.treba_restart(Instant::now(), !v_dekoderi.is_empty(), p.stav(sys::monotonny_ns()).pauza) {
            println!(
                "FILM_BRANA dovod=bez_obrazu restart_dekodera=ano dekodovanych={} drzanych={} v_dekoderi={} {}",
                v.dekodovanych,
                drzane.len(),
                v_dekoderi.len(),
                d.stav()
            );
            let uvolni = p.znova_obraz();
            let na_rovine =
                kopia_na_rovine(snimky.kopia.as_ref().map(|k| k.fb()), obrazovka.zobrazena_snimka());
            straz_slucky.etapa(Etapa::DekoderOdznova);
            dekoder_odznova(d, obrazovka, &mut drzane, &mut prepinana, uvolni, poradie, na_rovine)?;
            // H152 (nález H150 D4): reštart po otvorení na obraze I po lehote – do konca prúdu len skutočný kľúč
            if brana.zlyhanie_dekodera(true) {
                println!("FILM_BRANA_LEHOTA_I vypnuta dovod=restart");
            }
            straz.zatvorena("bez_obrazu", ZDROJ_PRUD, true, brana, Instant::now());
            brana.novy_dekoder();
            odlozeny = None;
            if let Some(o) = obchadzka.as_mut() {
                o.novy_dekoder();
            }
            v_dekoderi.clear();
            cas_paketu.clear();
            koniec_dekodera = false;
        }
        // 1. pakety do dekodéra – kým má voľné buffre a čakajúcich je menej ako `najviac_v_dekoderi`
        // (X96 1. 12. 16:23: meson-vdec vráti buffer toku hneď po skopírovaní do vlastného kruhu → prehrávač mu
        // poslal skoro celý súbor naraz a zoznam čakajúcich nad 512 odhodil 156 najstarších paketov); keď dekodér
        // 0,5 s nič nevráti a čaká viac paketov, hranica sa zvýši (dekodér, ktorý ich na prvú snímku potrebuje viac)
        // H136: v tichu pauzy nie (dekodér stojí, lebo snímky drží prehrávač – ďalšie pakety by len pribúdali)
        if v_dekoderi.len() >= najviac_v_dekoderi
            && posledna_snimka.elapsed() > Duration::from_millis(500)
            && najviac_v_dekoderi < 512
            && !ticho
        {
            najviac_v_dekoderi += 16;
            posledna_snimka = Instant::now();
        }
        // H136: spiaci dekodér (fronta toku zastavená) nedostáva nič – prvý paket by ho znova zapol
        straz_slucky.etapa(Etapa::Pakety);
        let mut chyb_v_kole = 0u32;
        while spanok.is_none()
            && chyb_v_kole < CHYB_V_KOLE
            && !koniec_toku
            && v_dekoderi.len() < najviac_v_dekoderi
            && let Some((i, pamat)) = d.volny_vstup()
        {
            // H331: odložený paket (už posúdený rozsahom, obchádzkou aj bránou) ide pred ďalší zo zdroja
            let (dalsi, posudeny) = match odlozeny.take() {
                Some(pv) => (Ok(Some(pv)), true),
                None => (p.dalsi_paket_videa(), false),
            };
            match dalsi {
                Ok(Some(mut pv)) => {
                    chyb_po_sebe = 0;
                    if !posudeny {
                        // H322: H.264 – SEI do dekodéra nejde (obsah sa nečíta), tok mimo rozsahu ITU-T H.264
                        // (03/2005) film ukončí (S3: ponuka inej verzie) – ešte pred bránou
                        if let Some(r) = rozsah.as_mut() {
                            match r.paket(&mut pv.data) {
                                Ok(Some(riadok)) => println!("{riadok}"),
                                Ok(None) => {}
                                Err(m) => return Err(odmietni_rozsah(r, &m, &|x| println!("{x}"))),
                            }
                        }
                        // H331: SM1 – rezy s disable_deblocking_filter_idc 1 a 2 sa prepíšu na 0 (pruhy)
                        if let Some(r) = obchadzka.as_mut().and_then(|o| o.paket(&mut pv.data)) {
                            println!("{r}");
                        }
                        // H74: brána – do dekodéra až od bodu prístupu (po štarte, posune, nespojitosti)
                        let otvorena = brana.otvorena();
                        if otvorena && pv.prerusenie {
                            straz.zatvorena("nespojitost", ZDROJ_PRUD, false, brana, Instant::now());
                        }
                        // H148: prvý paket obrazu po zatvorení – čakanie na údaje oddelene od čakania na kľúč
                        if !otvorena || pv.prerusenie {
                            straz.paket(Instant::now(), pv.pts_ns);
                        }
                        if !brana.posud(&mut pv.data, pv.pts_ns, pv.klucovy, pv.prerusenie) {
                            continue;
                        }
                        if !otvorena || pv.prerusenie {
                            println!("{}", straz.otvorena(brana, Instant::now(), pv.pts_ns));
                            // B 26. 12.: prvý kľúč po posune – súhrn, prah zo siete najskôr od kľúča
                            kluc_po_posune(p, &mut v.suhrn_posunov, &mut pokracovanie, pv.pts_ns);
                        }
                        // H331: SM1 – pred prvý IDR po spustení dekodéra rozbehová snímka vo vlastnom buffri toku
                        // (značka ROZBEH_ID, čas pred všetkými paketmi – jej snímka príde prvá a zahodí sa); paket
                        // filmu ide v ďalšom kroku
                        if let Some((rozbeh, riadok)) = obchadzka.as_mut().and_then(|o| o.rozbeh(&pv.data))
                            && rozbeh.len() <= pamat.len()
                        {
                            if let Some(r) = riadok {
                                println!("{r}");
                            }
                            let id = crate::obchadzka_h264::ROZBEH_ID;
                            pamat[..rozbeh.len()].copy_from_slice(&rozbeh);
                            d.posli(i, rozbeh.len(), id)
                                .map_err(|e| format!("dekodér (rozbehová snímka): {e}"))?;
                            v_dekoderi.insert((i64::MIN, id));
                            cas_paketu.insert(id, i64::MIN);
                            odlozeny = Some(pv);
                            continue;
                        }
                    }
                    if pv.data.len() > pamat.len() {
                        v.chybnych += 1;
                        continue;
                    }
                    pamat[..pv.data.len()].copy_from_slice(&pv.data);
                    d.posli(i, pv.data.len(), pv.id)
                        .map_err(|e| format!("dekodér (paket {}): {e}", pv.id))?;
                    v.paketov += 1;
                    // H310: hlavičky toku a čas paketu (FILM_FPS hneď, keď je dosť časov)
                    if let Some(r) = rozbor.pridaj(&pv.data, pv.pts_ns) {
                        println!("{r}");
                    }
                    let pts = pv.pts_ns.unwrap_or(i64::MAX);
                    v_dekoderi.insert((pts, pv.id));
                    cas_paketu.insert(pv.id, pts);
                    while v_dekoderi.len() > 512 {
                        if let Some((_, i)) = v_dekoderi.pop_first() {
                            cas_paketu.remove(&i);
                            v.preskocenych += 1;
                        }
                    }
                }
                Ok(None) => {
                    koniec_toku = p.stav(sys::monotonny_ns()).koniec_videa;
                    break;
                }
                // chybný paket (poškodený súbor) – preskočí sa, jadro prehrávania ho započíta; H195: zdroj, ktorý
                // vracia len chyby, kolo nezasekne (najviac `CHYB_V_KOLE` za kolo) a po `CHYB_PO_SEBE` film skončí
                Err(e) => {
                    v.chybnych += 1;
                    chyb_v_kole += 1;
                    chyb_po_sebe += 1;
                    if chyb_po_sebe >= CHYB_PO_SEBE {
                        return Err(format!("zdroj obrazu: {chyb_po_sebe} chybných paketov po sebe ({e})"));
                    }
                }
            }
        }
        if koniec_toku && spanok.is_none() {
            d.koniec_toku();
        }
        // 2. dekodér (H136: spiaci nie)
        straz_slucky.etapa(Etapa::Dekoder);
        let hlasenia =
            if spanok.is_none() { d.spracuj().map_err(|e| format!("dekodér: {e}"))? } else { Vec::new() };
        for u in hlasenia {
            match u {
                UdalostDekodera::ZmenaZdroja => {
                    // staré snímky preč z obrazovky aj z dekodéra, potom nové podľa toho, čo dekodér rozobral; H122:
                    // prvá zmena (ešte bez snímok) rovinu nevypína – drží poslednú snímku predošlej stanice
                    if !snimky.kms.is_empty() {
                        let _ = obrazovka.vypni_video();
                    }
                    snimky.zrus(obrazovka);
                    drzane.clear();
                    prepinana = None;
                    d.priprav_snimky().map_err(|e| format!("snímky dekodéra: {e}"))?;
                    let s = d.snimky().ok_or("dekodér bez snímok")?;
                    println!("FILM_DEKODER zmena_zdroja={} {}", v.zmien_zdroja + 1, s.popis());
                    if let Some(z) = d.zasoba {
                        println!("{}", riadok_zasoby(&z, s.sirka, s.vyska));
                    }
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
                    v.start_zdroj_ms.get_or_insert(start.elapsed().as_millis() as u64);
                }
                UdalostDekodera::Snimka { index, id } => {
                    v.dekodovanych += 1;
                    if v.start_dekodovana_ms.is_none()
                        && let Some(s) = d.snimky()
                    {
                        // H252: pole prvej snímky (prekladané SD stanice) a rozloženie rovín ešte raz pri nej
                        println!(
                            "FILM_DEKODER prva_snimka pole={} {}x{} riadok={}/{} posun_uv={}",
                            s.pole_slovom(),
                            s.sirka,
                            s.vyska,
                            s.riadok[0],
                            s.riadok[1],
                            s.posun_uv
                        );
                    }
                    v.start_dekodovana_ms.get_or_insert(start.elapsed().as_millis() as u64);
                    posledna_snimka = Instant::now();
                    snimka_od = posledna_snimka;
                    straz.snimka(posledna_snimka);
                    // A6 (1. 12.): značka paketu, za ktorý snímka ešte neprišla → ten; inak (značka už vrátená alebo
                    // neznáma – X96: zahodených 166 z 703, RPi 3: 0) patrí snímka najstaršiemu čakajúcemu paketu podľa
                    // času zobrazenia (stavový dekodér vracia snímky v poradí zobrazenia, jeden paket = jedna snímka)
                    // X96 (1. 12. 12:24): po prvej neznámej značke sú ďalšie značky meson-vdec nespoľahlivé (aj tie,
                    // čo náhodou patria čakajúcemu paketu – čistenie podľa nich odhodilo 159 paketov) → odvtedy každá
                    // snímka najstaršiemu čakajúcemu paketu bez ohľadu na značku
                    let (id, pts) = match cas_paketu.get(&id).copied().filter(|_| v.poradie_od.is_none()) {
                        Some(pts) => {
                            // bez čistenia starších paketov podľa značky – zlá značka by ich odhodila (X96 1. 12.)
                            cas_paketu.remove(&id);
                            v_dekoderi.remove(&(pts, id));
                            (id, Some(pts))
                        }
                        None => match v_dekoderi.pop_first() {
                            Some((pts, najstarsi)) => {
                                cas_paketu.remove(&najstarsi);
                                v.poradie_od.get_or_insert(v.dekodovanych);
                                if najstarsi != id {
                                    v.premapovanych += 1;
                                    if v.priklady_neznamych.len() < 6 {
                                        v.priklady_neznamych.push(format!("{id}→{najstarsi}"));
                                    }
                                }
                                (najstarsi, Some(pts))
                            }
                            None => (id, None),
                        },
                    };
                    // H331: snímka rozbehovej jednotky (SM1) sa nezobrazí ani neráta – len tá, ktorá patrí čakajúcej
                    // rozbehovej jednotke (značka 0 bez nej je snímka s neznámou značkou, tá ide ďalej ako doteraz)
                    if id == crate::obchadzka_h264::ROZBEH_ID && pts == Some(i64::MIN) && obchadzka.is_some()
                    {
                        v.dekodovanych -= 1;
                        d.vrat(index).map_err(|e| format!("dekodér: {e}"))?;
                        continue;
                    }
                    // H74: vedúce obrazy otvoreného prístupu (H.264 obraz I bez IDR) sa dekódujú, ale nezobrazia
                    if pts.is_some_and(|t| brana.skryt(t)) {
                        v.zahodenych += 1;
                        d.vrat(index).map_err(|e| format!("dekodér: {e}"))?;
                        continue;
                    }
                    match p.snimka(id) {
                        PrijatieSnimky::Caka => {
                            drzane.insert(id, index);
                        }
                        PrijatieSnimky::Zahod => {
                            v.zahodenych += 1;
                            if drzane.contains_key(&id) {
                                v.dvojitych += 1;
                            }
                            d.vrat(index).map_err(|e| format!("dekodér: {e}"))?
                        }
                    }
                }
                UdalostDekodera::Chybna => {
                    v.chybnych += 1;
                    // H152 (nález H150 D4): chybná snímka za obrazom I po lehote – ďalej len skutočný kľúč
                    if brana.zlyhanie_dekodera(false) {
                        println!("FILM_BRANA_LEHOTA_I vypnuta dovod=chyba");
                    }
                }
                UdalostDekodera::Koniec => koniec_dekodera = true,
            }
        }
        // H136: ticho slučky v pauze – bez udalosti pri každom obnovení displeja (budí príkaz, dekodér alebo raz za
        // 250 ms); po tichu (Pokračovať, posun, nová snímka) sa o udalosť požiada hneď
        let ticho_ted = spanok_dekodera::ticho(
            p.stav(sys::monotonny_ns()).pauza,
            cinnost.elapsed(),
            snimka_od.elapsed(),
            prepinana.is_some(),
            pret.ciel().is_some(),
        );
        if ticho && !ticho_ted {
            posledna_udalost = Instant::now();
            obrazovka.cakaj_na_obnovu().map_err(|e| format!("čakanie na obnovenie: {e}"))?;
        }
        ticho = ticho_ted;
        // 3. obnovenie displeja – ktorá snímka ďalej (jadro prehrávania, L6)
        straz_slucky.etapa(Etapa::Obrazovka);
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
                if v.prvy_obraz_ms.is_none() {
                    v.prvy_obraz_ms = Some(start.elapsed().as_millis() as u64);
                    // H171: rozpis štartu (otvorenie, dekodér, snímky, sivé skryté)
                    println!("{}", v.riadok_startu(cisty.skrytych()));
                }
                straz.zobrazena();
                // B 25. 12.: prvá nová snímka po posune – čas do súhrnu posunov
                v.suhrn_posunov.snimka(Instant::now());
                pokracovanie.snimka();
                // H136: nová snímka nahradila kópiu z pauzy – kópia preč, čas obnovy po prebudení do denníka
                if snimky.kopia.as_ref().is_some_and(|k| obrazovka.zobrazena_snimka() != Some(k.fb())) {
                    snimky.kopia = None;
                    if let Some(t) = prebudenie_od.take() {
                        println!("{}", spanok_dekodera::riadok_obnovy(t.elapsed()));
                    }
                    // H148: ako dlho bola po posune na obrazovke kópia poslednej snímky (predtým čierna)
                    if let Some(t) = kopia_posunu.take() {
                        println!("FILM_POSUN_OBRAZ po_ms={}", t.elapsed().as_millis());
                    }
                }
                if let Some(i) = nahradena.and_then(|n| drzane.remove(&n)) {
                    d.vrat(i).map_err(|e| format!("dekodér: {e}"))?;
                }
            }
            let o = Obnova { monotonny_ns: u.cas_ns + perioda, perioda_ns: perioda };
            plynulost.obnova(p.cakajucich_snimok(), udalosti.len());
            let vyber = p.obnova(o);
            for id in &vyber.vynechane {
                if let Some(i) = drzane.remove(id) {
                    d.vrat(i).map_err(|e| format!("dekodér: {e}"))?;
                }
            }
            let fb = vyber
                .zobraz
                .and_then(|z| drzane.get(&z))
                .and_then(|&i| snimky.kms.get(i as usize))
                .and_then(|s| s.as_ref())
                .map(|s| s.fb);
            // H171: čistý začiatok stanice – sivá snímka dekodéra sa nezobrazí (ostáva snímka predošlej stanice)
            let skryt = match (vyber.zobraz, fb) {
                (Some(_), Some(_))
                    if cisty.treba() && !obrazovka.drzi_predoslu() && cisty.bez_drzania_otvori() =>
                {
                    // H176 d5: nič sa nedrží (prvá stanica po Domove, držanie vypršalo) – skrytá snímka by dala čiernu
                    // (H236: film S3 sem nejde – čierna je lepšia ako sivá)
                    cisty.bez_drzania(Instant::now());
                    false
                }
                (Some(z), Some(_)) if cisty.treba() => {
                    let teraz = Instant::now();
                    let roviny = drzane.get(&z).and_then(|&i| d.snimky()?.roviny_kms(i as usize));
                    let vzorka = match roviny {
                        Some(r) => {
                            zaciatok_obrazu::citaj_snimku(r, zdroj.0, zdroj.1).map_err(|e| e.to_string())
                        }
                        None => Err("snímka bez dmabuf".into()),
                    };
                    let skryt = !cisty.posud(teraz, &vzorka, teraz.elapsed());
                    if let Some(r) = cisty.riadok(teraz, false) {
                        println!("{r}");
                    }
                    if skryt {
                        // držaná snímka predošlej stanice ostáva – jej lehota znova od teraz (najviac NAJDLHSIE_SIVE)
                        obrazovka.predlz_drzanie(teraz);
                    }
                    skryt
                }
                // H195: po posune – kým rovina ukazuje kópiu poslednej snímky, sivá snímka dekodéra sa nezobrazí
                (Some(z), Some(_)) => match cisty_posun.as_mut().filter(|c| c.treba()) {
                    Some(c) => {
                        let teraz = Instant::now();
                        let skryt = if kopia_na_rovine(
                            snimky.kopia.as_ref().map(|k| k.fb()),
                            obrazovka.zobrazena_snimka(),
                        ) {
                            let roviny = drzane.get(&z).and_then(|&i| d.snimky()?.roviny_kms(i as usize));
                            let vzorka = match roviny {
                                Some(r) => zaciatok_obrazu::citaj_snimku(r, zdroj.0, zdroj.1)
                                    .map_err(|e| e.to_string()),
                                None => Err("snímka bez dmabuf".into()),
                            };
                            !c.posud(teraz, &vzorka, teraz.elapsed())
                        } else {
                            c.bez_drzania(teraz);
                            false
                        };
                        if let Some(r) = c.riadok(teraz, false) {
                            println!("{r}");
                        }
                        skryt
                    }
                    None => false,
                },
                _ => false,
            };
            if skryt {
                // jadro prehrávania má snímku `z` za zobrazenú; predošlá skrytá (nahradená) ide späť dekodéru hneď –
                // prepnutie roviny (a jeho udalosť) nebude
                if let Some(i) = vyber.nahradena.and_then(|n| drzane.remove(&n)) {
                    d.vrat(i).map_err(|e| format!("dekodér: {e}"))?;
                }
                v.bez_snimky += 1;
                obrazovka.cakaj_na_obnovu().map_err(|e| format!("čakanie na obnovenie: {e}"))?;
            } else {
                match (vyber.zobraz, fb) {
                    (Some(z), Some(fb)) => match obrazovka.zobraz_snimku(fb, zdroj, ciel) {
                        Ok(()) => {
                            prepinana = Some((z, vyber.nahradena));
                            // H127: vzorka snímky, ktorá ide na obrazovku (drží ju prehrávač – dekodér do nej nepíše)
                            let teraz = Instant::now();
                            if zaciatok.treba(teraz) {
                                vzorka_zaciatku(
                                    zaciatok,
                                    obrazovka,
                                    d,
                                    drzane.get(&z).copied(),
                                    zdroj,
                                    teraz,
                                );
                            }
                        }
                        Err(e) => {
                            v.chybnych += 1;
                            // jadro si myslí, že `z` je na obrazovke – vrátiť ho späť (inak by sa `nahradena` uvoľnila
                            // z obrazovky a `z` by ostal držaný naveky)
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
                        // H136: v tichu pauzy ďalšiu udalosť nežiadať
                        if !ticho {
                            obrazovka.cakaj_na_obnovu().map_err(|e| format!("čakanie na obnovenie: {e}"))?
                        }
                    }
                }
            }
        } else if !ticho && posledna_udalost.elapsed() > Duration::from_secs(2) {
            // obrazovka 2 s nehlási obnovenie (vypnutý výstup, zaseknuté prepnutie) – znova požiadať
            posledna_udalost = Instant::now();
            prepinana = None;
            obrazovka.cakaj_na_obnovu().map_err(|e| format!("obrazovka neodpovedá: {e}"))?;
        }
        // 4. zvuk (A7): dopĺňať, kým sa zmestí; meranie oneskorenia po zápise a aspoň 4× za sekundu (R5c)
        straz_slucky.etapa(Etapa::Zvuk);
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
                if *od + z.bajtov_na_ramec() > data.len()
                    && let Some((data, _)) = cakajuci.take()
                {
                    // H81: pamäť bloku späť jadru – ďalší blok bez alokácie
                    p.vrat_zvuk(data);
                }
            }
            stat.budeni += zapisane as u64;
            if (zapisane || posledne_meranie.elapsed() >= Duration::from_millis(250))
                && let Some(m) = z.meranie()
            {
                stat.oneskorenie_max = stat.oneskorenie_max.max(m.oneskorenie_ramcov as i64);
                pokracovanie.zvuk(&m, z.takt());
                p.meranie_zvuku(m);
                posledne_meranie = Instant::now();
                snimok_registrov_priechodu(z);
            }
            // H111: zvuk hladuje / znova ide – riadok denníka pri prechode (obraz ide ďalej, hodiny v jadre)
            hlas_hladu(p, v);
        }
        // 5. koniec: dekodér vydal poslednú snímku, obrazovka ukazuje poslednú (drží len ju) a zvuk je odovzdaný;
        // potom sa zvuk v zariadení dohrá (najviac 3 s)
        let zvuk_hotovy = zvuk.is_none() || (cakajuci.is_none() && p.stav(sys::monotonny_ns()).koniec_zvuku);
        if koniec_dekodera && prepinana.is_none() && drzane.len() <= 1 && zvuk_hotovy {
            if let Some(z) = zvuk.as_ref() {
                let t = Instant::now();
                while z.oneskorenie().is_some_and(|d| d > 0) && t.elapsed() < Duration::from_secs(3) {
                    // H195: dohrávanie je pokrok (najviac 3 s = lehota hlásenia strážcu); H196 d2: riadok po státí
                    if let Some(r) = straz_slucky.pokrok() {
                        println!("{r}");
                    }
                    straz_slucky.etapa(Etapa::Koniec);
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            return Ok(());
        }
        // H136: spánok dekodéra – v tichu pauzy po 10 min (H497), v horúcej krabičke skôr (meson-vdec, film s trvaním)
        if spanok.is_none() && ticho {
            straz_slucky.etapa(Etapa::Spanok);
            let miesto = p.stav(sys::monotonny_ns()).cas_ns.or(miesto_pauzy);
            let podmienky = spanok_dekodera::Podmienky {
                ticho,
                od_cinnosti: cinnost.elapsed(),
                od_snimky: snimka_od.elapsed(),
                meson: poradie,
                posunutelny: p.info().trvanie_ns.is_some(),
                siet,
                horuco: horuco.je(cinnost.elapsed(), siet),
                obraz_a_cas: v.prvy_obraz_ms.is_some() && miesto.is_some(),
                zlyhalo: spanok_zlyhal,
            };
            match uspi_v_pauze(d, obrazovka, snimky, zdroj, &podmienky, miesto) {
                Ok(uspany) => spanok = uspany,
                Err(()) => spanok_zlyhal = true,
            }
        }
        // 6. čakanie na dekodér, obrazovku alebo miesto vo zvuku (najviac 100 ms – kontrola času); zvuk len keď
        // čaká blok (inak by zariadenie s voľným miestom budilo naprázdno)
        // voľný buffer toku budí len vtedy, keď je čo poslať (inak by poll vracal hneď – zbytočné teplo)
        // H195: kolo skončilo pre chybné pakety – na voľný buffer toku nečakať (inak by poll vracal hneď)
        let tok = if koniec_toku || v_dekoderi.len() >= najviac_v_dekoderi || chyb_v_kole >= CHYB_V_KOLE {
            0
        } else {
            POLLOUT
        };
        // H136: spiaci dekodér sa nesleduje (deskriptor -1 – jadro ho preskočí; zastavená fronta toku by hlásila
        // POLLERR a čakanie by sa vracalo hneď)
        let fd_dekodera = if spanok.is_some() { -1 } else { d.fd() };
        let mut fds = vec![(fd_dekodera, POLLIN | POLLPRI | tok), (obrazovka.fd_udalosti(), POLLIN)];
        // H118: pri pauze programom nie (prázdne zariadenie má miesto stále)
        if let Some(z) = zvuk.as_ref().filter(|z| cakajuci.is_some() && z.moze_zapisovat()) {
            fds.push((z.fd(), POLLOUT));
        }
        // H136: budík príkazov (posledný) – v tichu zobudí slučku príkaz ovládača
        let budik = spanok_dekodera::budik::fd();
        if let Some(b) = budik {
            fds.push((b, POLLIN));
        }
        meranie.kolo_slucky(kolo_od.elapsed());
        plynulost.kolo(kolo_od.elapsed());
        straz_slucky.etapa(Etapa::Cakanie);
        let cakanie_ms = if ticho { spanok_dekodera::BUDENIE_V_TICHU_MS } else { 100 };
        let r = sys::cakaj_na_viac(&fds, cakanie_ms).map_err(|e| format!("čakanie: {e}"))?;
        if budik.is_some() && r.last().is_some_and(|&b| b & POLLIN != 0) {
            spanok_dekodera::budik::vyprazdni();
        }
        // dekodér bez snímok hlási chybu hneď (žiadny buffer v rade) – nečakať naprázdno v slučke
        if r[0] & POLLERR != 0 && r[1] == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// **H127:** vzorka práve zobrazovanej snímky (buffer `index` dekodéra) do [`ZaciatokObrazu`]; pri prvej aj stav
/// rovín z KMS. Keď sú všetky vzorky, riadok `FILM_ZACIATOK_OBRAZU` hneď do denníka.
fn vzorka_zaciatku(
    zaciatok: &mut ZaciatokObrazu,
    obrazovka: &Kms,
    d: &PrudDekodera,
    index: Option<u32>,
    zdroj: (u32, u32),
    teraz: Instant,
) {
    let roviny = index.and_then(|i| d.snimky()?.roviny_kms(i as usize));
    let vzorka = match roviny {
        Some(r) => zaciatok_obrazu::citaj_snimku(r, zdroj.0, zdroj.1).map_err(|e| e.to_string()),
        None => Err("snímka bez dmabuf".into()),
    };
    if zaciatok.treba_roviny() {
        zaciatok.roviny_pri_starte(obrazovka.hlavna_pri_videu(), obrazovka.vlastnosti_rovin());
    }
    zaciatok.pridaj(teraz, vzorka, obrazovka.osd_zapnute());
    if let Some(r) = zaciatok.riadok_hotovy() {
        println!("{r}");
    }
}

/// **H195:** od akého skoku sa pretáčanie posúva na blízku kľúčovú snímku (menší posun – zmena zvukovej stopy na
/// tom istom mieste, návrat po pauze – ostáva presný).
const SKOK_NA_KLUC_NS: i64 = 2_000_000_000;

/// **H195 (vlákno A 10. 12.: „posun cieliť na kľúčovú snímku z indexu, cieľ do 1 s“):** spôsob posunu – pretáčanie
/// (skok aspoň [`SKOK_NA_KLUC_NS`] od polohy `od`) v súbore s indexom (`zdroj` = [`ZDROJ_INDEX`]: Matroska `Cues`,
/// MP4 `stss`) ide na kľúčovú snímku najbližšiu cieľu do 1 s ([`Posun::KlucBlizko`]) – prvá snímka po posune je
/// kľúčová a zobrazí sa hneď, dekodér nedekóduje sekundy snímok, ktoré sa nezobrazia. `presne` (prebudenie po
/// pauze, posun počas pauzy), malý skok, HLS a neznáma poloha – [`Posun::Presny`] ako doteraz. **H196 d4:** aj
/// `PosunNa` z OSD (kapitola, „Preskočiť“) so skokom ≥ 2 s ide na blízky kľúč – pretáčanie S3 posiela tiež
/// `PosunNa`, rozlíšiť sa nedajú; kapitoly bývajú na kľúči, inak najviac 1 s od cieľa (H105 „presne“ tu do 1 s).
fn sposob_posunu(zdroj: &str, presne: bool, od: Option<i64>, ciel_ns: i64) -> Posun {
    if zdroj == ZDROJ_INDEX
        && !presne
        && od.is_some_and(|o| o.abs_diff(ciel_ns) >= SKOK_NA_KLUC_NS.unsigned_abs())
    {
        Posun::KlucBlizko
    } else {
        Posun::Presny
    }
}

/// **B 26. 12. 2026 – pretáčanie filmu zo siete** (vlastník: v Kinovni aj IPTV „ťažkopádne“, posun trval a obraz
/// stál; [F] čierna skrinka 02 25. 12.: presný posun IPTV 10,5 s): najmenší skok, od ktorého sa pretáča od kľúča.
const SKOK_ZO_SIETE_NS: i64 = 5_000_000_000;
/// B 26. 12.: najviac o toľko skôr ako cieľ sa po pretáčaní zo siete smie začať (segment HLS býva 2–10 s).
const TOLERANCIA_ZO_SIETE_NS: i64 = 10_000_000_000;
/// B 26. 12.: posun dopredu zo siete nezačne skôr ako o toľko za doterajšou polohou.
const VPRED_NAJMENEJ_NS: i64 = 1_000_000_000;

/// **B 26. 12. 2026:** prah posunu (od akého času sa zobrazujú snímky a hrá zvuk) pri **pretáčaní filmu zo siete**
/// (`siet` – S3 a prúd; skok aspoň [`SKOK_ZO_SIETE_NS`], nie počas pauzy a po spánku dekodéra = `presne`). Dnes HLS
/// a súbor zo siete s neznámym časom kľúča (H196 D5 – vlákno siete posun do 50 ms nestihne) idú **presne**: snímky
/// od kľúča po cieľ sa musia stiahnuť a dekódovať a nezobrazia sa – pri HLS až celý segment. Teraz sa zobrazí už
/// kľúč, ktorý našiel kontajner (HLS začiatok segmentu s cieľom, súbor kľúč z indexu), ak nie je viac ako
/// [`TOLERANCIA_ZO_SIETE_NS`] pred cieľom a pri posune dopredu aspoň [`VPRED_NAJMENEJ_NS`] za polohou `od` (nikdy
/// späť pri ▶). Známy čas kľúča (`kluc_ns`) prah zdvihne naň; neznámy sa zdvihne pri prvom kľúčovom pakete
/// (vedúce snímky otvorenej skupiny pred kľúčom sa nezobrazia – H196 D4). `None` = posun ako doteraz.
fn prah_zo_siete(
    siet: bool,
    presne: bool,
    od: Option<i64>,
    ciel_ns: i64,
    kluc_ns: Option<i64>,
) -> Option<i64> {
    let od = od.filter(|o| siet && !presne && o.abs_diff(ciel_ns) >= SKOK_ZO_SIETE_NS.unsigned_abs())?;
    let mut prah = ciel_ns.saturating_sub(TOLERANCIA_ZO_SIETE_NS);
    if ciel_ns > od {
        prah = prah.max(od.saturating_add(VPRED_NAJMENEJ_NS));
    }
    Some(kluc_ns.map_or(prah, |k| prah.max(k)))
}

/// **B 26. 12.:** po [`Prehravanie::posun`] – prah pretáčania zo siete ([`prah_zo_siete`]; H196 D5: čas kľúča je
/// známy, len keď vlákno siete posun stihlo, t. j. vrátený čas ≠ cieľ) hneď do jadra (pred ďalší paket a zvuk).
fn prah_siete_po_posune(
    p: &mut Prehravanie,
    siet: bool,
    presne: bool,
    od: Option<i64>,
    ciel_ns: i64,
    cas_ns: i64,
) -> Option<i64> {
    let prah = prah_zo_siete(siet, presne, od, ciel_ns, (cas_ns != ciel_ns).then_some(cas_ns));
    if prah.is_some() {
        p.nastav_prah_posunu(prah);
    }
    prah
}

/// **B 26. 12.:** prvý kľúčový paket obrazu po posune ide do dekodéra – čas do súhrnu posunov; pri pretáčaní zo
/// siete sa prah zdvihne na čas kľúča (vedúce snímky otvorenej skupiny pred kľúčom sa nezobrazia – H196 D4).
/// **H497:** aj po prebudení dekodéra z pauzy (najviac 1 s pred miestom pauzy – `pokracovanie`).
fn kluc_po_posune(
    p: &mut Prehravanie,
    suhrn: &mut crate::suhrn_posunov::SuhrnPosunov,
    pokracovanie: &mut pokracovanie::Pokracovanie,
    pts_ns: Option<i64>,
) {
    if let Some(prah) = pokracovanie.kluc(pts_ns, p.prah_posunu()) {
        p.nastav_prah_posunu(Some(prah));
    }
    if suhrn.kluc(Instant::now()) == Some(true)
        && let (Some(k), Some(prah)) = (pts_ns, p.prah_posunu())
        && k > prah
    {
        p.nastav_prah_posunu(Some(k));
    }
}

/// Posun pre riadok `FILM_POSUN` a súhrn: (cieľ, poloha pred posunom, čas z kontajnera, spôsob, prah zo siete).
type ZaznamPosunu = (i64, Option<i64>, i64, Posun, Option<i64>);

/// **B 26. 12.:** riadok `FILM_POSUN` (H195 spôsob, B prah zo siete `prah_siete_ms`) a posun do súhrnu za film –
/// mimo slučky (strážca veľkosti funkcie `slucka`).
fn zapis_posun(
    v: &mut Vysledok,
    zaciatok: Instant,
    (ciel_ns, od, cas_ns, sposob, prah_siete): ZaznamPosunu,
    (stlaceni, zaradenych): (u32, usize),
    kopia: Option<Duration>,
) {
    println!(
        "FILM_POSUN ciel_ms={} od_ms={} stlaceni={stlaceni} snimok_znova={zaradenych} kopia_ms={} {}{}",
        ciel_ns / 1_000_000,
        od.map_or("-".into(), |c| (c / 1_000_000).to_string()),
        kopia.map_or("-".into(), |t| t.as_millis().to_string()),
        pole_sposobu(sposob, ciel_ns, cas_ns),
        prah_siete.map_or(String::new(), |t| format!(" prah_siete_ms={}", t / 1_000_000)),
    );
    let klucova = matches!(sposob, Posun::KlucBlizko | Posun::KlucovyPred);
    let vpred = od.map(|o| ciel_ns >= o);
    v.suhrn_posunov.posun(zaciatok, vpred, klucova, stlaceni > 0, crate::pretacanie::POKOJ);
    if prah_siete.is_some() {
        v.suhrn_posunov.zo_siete();
    }
}

/// **H195:** pole riadku `FILM_POSUN`: `sposob=presny` alebo `sposob=kluc kluc_ms=<čas kľúča> blizko=ano|nie`
/// (`nie` = kľúč ďalej ako 1 s – zobrazí sa od 1 s pred cieľom). **H196 D5:** vlákno siete (S3), ktoré posun do
/// 50 ms nedokončí, vráti cieľ – čas kľúča nie je známy: `kluc_ms=- blizko=-` (nie cieľ vydávaný za kľúč).
fn pole_sposobu(sposob: Posun, ciel_ns: i64, cas_ns: i64) -> String {
    match sposob {
        Posun::KlucBlizko if cas_ns == ciel_ns => "sposob=kluc kluc_ms=- blizko=-".into(),
        Posun::KlucBlizko => format!(
            "sposob=kluc kluc_ms={} blizko={}",
            cas_ns / 1_000_000,
            if orchidea_media::kontajner::je_blizky_kluc(ciel_ns, cas_ns) { "ano" } else { "nie" }
        ),
        _ => "sposob=presny".into(),
    }
}

/// **H141 (nález H140 d2):** ukazuje rovina videa kópiu snímky z pauzy (`kopia` = jej buffer, `zobrazena` =
/// `Kms::zobrazena_snimka`)? Kópia sa ruší až pri udalosti prepnutia – medzi `zobraz_snimku` prvej novej snímky
/// a udalosťou (1–2 obnovenia) už rovina ukazuje snímku dekodéra a posun ju musí vypnúť (inak by dekodér dostal
/// späť aj zobrazovaný buffer – H74 „sivé plochy“). Predtým stačilo `kopia.is_some()`.
fn kopia_na_rovine(kopia: Option<u32>, zobrazena: Option<u32>) -> bool {
    kopia.is_some() && kopia == zobrazena
}

/// **H152 (nález H150 d4):** kópia snímky (`kopia`) ešte trvá, ale rovina už dostala snímku dekodéra (`zobrazena` je
/// jedna z `dekoderove`) – okno H141 medzi `zobraz_snimku` prvej novej snímky a udalosťou prepnutia. Posun vtedy
/// vráti na rovinu kópiu (predtým rovinu vypol – čierna, kým nepríde snímka po posune).
fn kopia_znova(kopia: Option<u32>, zobrazena: Option<u32>, dekoderove: &[u32]) -> bool {
    kopia.is_some() && zobrazena.is_some_and(|z| Some(z) != kopia && dekoderove.contains(&z))
}

/// H74 (A, 7. 12. 2026): dekodér odznova – posun alebo reštart strážcom obrazu. `uvolni` = snímky, ktoré jadro
/// prehrávania pustilo (čakajúce). `VIDIOC_STREAMOFF` na fronte toku (OUTPUT) – dev-decoder.rst, „Seek“.
///
/// meson-vdec (`poradie`, [`v4l2::snimky_v_poradi_indexov`]): `STREAMOFF` toku dekodér úplne zastaví (firmvér,
/// plátna) a pri novom štarte priradí plátna buffrom snímok **v poradí, v akom sú vo fronte** CAPTURE, kým
/// firmvér hlási voľné buffre indexom videobuf2 – chýbajúci (zobrazený) alebo prehádzaný buffer = firmvér píše do
/// zlých snímok (postreh vlastníka 7. 12. 21:10: po posune a po zmene zvuku „veľké sivšie plochy“). Preto:
/// rovina videa sa dočasne vypne (obvod obrazu nečíta žiadnu snímku, OSD ostáva), fronta snímok sa zastaví
/// (`STREAMOFF` CAPTURE zahodí aj hotové, ešte nevybrané snímky spred posunu – inak by ich prehrávač pri
/// priraďovaní podľa poradia ukázal ako nové), **všetky** buffre sa vrátia a zaradia v poradí indexov.
/// Vráti počet znova zaradených buffrov snímok. **H136:** `kopia_na_rovine` – rovina videa ukazuje kópiu snímky
/// z pauzy ([`uspi_dekoder`]), žiadny buffer dekodéra – netreba ju vypínať (bez čiernej po Pokračovať).
fn dekoder_odznova(
    d: &mut PrudDekodera,
    obrazovka: &mut Kms,
    drzane: &mut HashMap<u64, u32>,
    prepinana: &mut Option<(u64, Option<u64>)>,
    uvolni: Vec<u64>,
    poradie: bool,
    kopia_na_rovine: bool,
) -> Result<usize, String> {
    for id in uvolni {
        if let Some(i) = drzane.remove(&id) {
            d.vrat(i).map_err(|e| format!("dekodér: {e}"))?;
        }
    }
    d.vyprazdni().map_err(|e| format!("dekodér (posun): {e}"))?;
    if !poradie || d.snimky().is_none() {
        return Ok(0);
    }
    // H136: rovina videa ukazuje kópiu snímky z pauzy (nie buffer dekodéra) – ostáva, kým ju nenahradí nová snímka
    if !kopia_na_rovine {
        obrazovka.docasne_vypni_video().map_err(|e| format!("rovina videa (posun): {e}"))?;
    }
    *prepinana = None;
    d.zastav_snimky().map_err(|e| format!("dekodér (posun): {e}"))?;
    for (_, i) in drzane.drain() {
        d.vrat(i).map_err(|e| format!("dekodér: {e}"))?;
    }
    d.obnov_snimky().map_err(|e| format!("dekodér (posun): {e}"))
}

/// **H136:** spánok dekodéra v tichu pauzy – `Ok(Some)` = práve zaspal (kedy, miesto pauzy), `Ok(None)` = ešte nie,
/// `Err` = v tejto pauze sa už neskúša (dekodér beží ako doteraz, dôvod je v denníku raz).
fn uspi_v_pauze(
    d: &mut PrudDekodera,
    obrazovka: &mut Kms,
    snimky: &mut Snimky,
    zdroj: (u32, u32),
    podmienky: &spanok_dekodera::Podmienky,
    miesto: Option<i64>,
) -> Result<Option<(Instant, i64)>, ()> {
    let dovod = match (spanok_dekodera::uspat(podmienky), miesto) {
        (Ok(()), Some(miesto)) => match uspi_dekoder(d, obrazovka, snimky, zdroj) {
            Ok(kopia_trvala) => {
                println!(
                    "{}",
                    spanok_dekodera::riadok_uspania(
                        podmienky.od_cinnosti,
                        kopia_trvala,
                        obrazovka.osd_zapnute(),
                        obrazovka.hlavna_pri_videu(),
                        podmienky.siet
                    )
                );
                return Ok(Some((Instant::now(), miesto)));
            }
            Err(e) => e,
        },
        (Err("caka"), _) | (Ok(()), None) => return Ok(None),
        // prečo dekodér nespí (iný dekodér, živý prúd)
        (Err(dovod), _) => dovod.to_string(),
    };
    println!("{}", spanok_dekodera::riadok_bez_spanku(&dovod));
    Err(())
}

/// **H136 – spánok dekodéra v pauze:** snímka dekodéra, ktorú rovina videa práve ukazuje, sa skopíruje do vlastnej
/// snímky v pamäti obrazu (`snimky.kopia`) a rovina ju ukáže (čaká na uplatnenie – potom obvod obrazu buffer dekodéra
/// nečíta); potom `VIDIOC_STREAMOFF` toku – meson-vdec zastaví reláciu (`vdec_poweroff`: napájanie a takt obvodu
/// dekodéra vypnuté). Snímky, ktoré drží prehrávač, ostávajú jeho (fronta snímok beží ďalej, dekodér do nich
/// nepíše); Pokračovať ich vráti cez [`dekoder_odznova`]. Vráti čas kópie (`None` = netreba – rovina neukazuje
/// snímku dekodéra). Chyba = dekodér beží ďalej ako doteraz (kópia, ak je už na rovine, tam ostane).
fn uspi_dekoder(
    d: &mut PrudDekodera,
    obrazovka: &mut Kms,
    snimky: &mut Snimky,
    zdroj: (u32, u32),
) -> Result<Option<Duration>, String> {
    let trvala = kopia_zobrazenej(d, obrazovka, snimky, zdroj, false)?;
    d.vyprazdni().map_err(|e| format!("streamoff:{e}"))?;
    Ok(trvala)
}

/// H136: snímka dekodéra, ktorú rovina videa práve ukazuje, sa skopíruje do vlastnej snímky v pamäti obrazu
/// (`snimky.kopia`) a rovina ju ukáže (čaká na uplatnenie). Vráti čas kópie; `None` = rovina neukazuje snímku
/// dekodéra (alebo kópia už je). **H148:** aj pri posune počas hrania – namiesto čiernej (meson-vdec: rovina sa pri
/// posune vypína, kým nepríde nová snímka; S3 HLS 8. 12. až 8 s) ostane na obrazovke posledná snímka.
/// **H152 (nález H150 d4):** `posun` – keď kópia ešte trvá, ale rovina už dostala snímku dekodéra (okno H141 –
/// udalosť prepnutia ešte neprišla), na rovinu sa vráti kópia ([`kopia_znova`]) namiesto čiernej; pri posune
/// `dekoder_odznova` zruší rozpracované prepnutie (`prepinana`), takže kópia ostane, kým ju nenahradí nová snímka.
fn kopia_zobrazenej(
    d: &mut PrudDekodera,
    obrazovka: &mut Kms,
    snimky: &mut Snimky,
    zdroj: (u32, u32),
    posun: bool,
) -> Result<Option<Duration>, String> {
    let zobrazena = obrazovka.zobrazena_snimka();
    if posun {
        let dekoderove: Vec<u32> = snimky.kms.iter().flatten().map(|s| s.fb).collect();
        if let Some(k) = snimky.kopia.as_ref().filter(|k| kopia_znova(Some(k.fb()), zobrazena, &dekoderove)) {
            let t = Instant::now();
            obrazovka.zobraz_snimku_hned(k.fb()).map_err(|e| format!("kopia_znova_na_rovinu:{e}"))?;
            return Ok(Some(t.elapsed()));
        }
    }
    let index = zobrazena
        .filter(|_| snimky.kopia.is_none())
        .and_then(|fb| snimky.kms.iter().position(|s| s.as_ref().is_some_and(|s| s.fb == fb)));
    let Some(i) = index else { return Ok(None) };
    let t = Instant::now();
    let s = d.snimky().ok_or("kopia:dekoder_bez_snimok")?;
    let roviny = s.roviny_kms(i).ok_or("kopia:snimka_bez_dmabuf")?;
    let (w, h) = (zdroj.0.min(s.sirka), zdroj.1.min(s.vyska));
    let mut k = obrazovka.snimka_nv12_v_pamati(zdroj.0, zdroj.1).map_err(|e| format!("kopia:{e}"))?;
    spanok_dekodera::kopiruj_snimku(roviny, w, h, &mut k).map_err(|e| format!("kopia:{e}"))?;
    obrazovka.zobraz_snimku_hned(k.fb()).map_err(|e| format!("kopia_na_rovinu:{e}"))?;
    snimky.kopia = Some(k);
    Ok(Some(t.elapsed()))
}

// ---------------------------------------------------------------------------------------------------------------
// Skúška prehrávania v hlavnej slučke správcu systému (KLÍČ): raz po štarte, keď meranie a skúšky dobehli –
// KLÍČ uvoľní obrazovku, spustí `klic --prehraj` so skúšobným filmom a po skončení obrazovku vezme späť. Riadky
// `FILM…` idú do záznamu (zberač meraní) – výsledok z každej krabičky bez človeka.
// ---------------------------------------------------------------------------------------------------------------

/// Ako dlho hrá skúšobný film (s.) a kedy KLÍČ prehrávač zastaví natvrdo.
const SKUSKA_S: u64 = 30;
/// A18: najdlhšia príprava skúšobného filmu z 2. oddielu karty (kópia do pamäte vo vlákne, bežne pod 2 s).
const PRIPRAVA_FILMU: Duration = Duration::from_secs(60);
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
    /// A18: kópia skúšobného filmu z 2. oddielu karty sa robí vo vlákne (od kedy).
    Pripravuje {
        od: Instant,
    },
    Uvolnena,
    Bezi {
        pid: u32,
        riadky: std::sync::mpsc::Receiver<String>,
        od: Instant,
        /// A8: príkazy ovládača prehrávaču (riadky na jeho štandardný vstup).
        prikazy: Option<std::process::ChildStdin>,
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
    /// H67: skúšku prerušil kláves (krabička s Domovom) – po konci prehrávača znova čaká na nečinnosť
    opakovat: bool,
    /// H67: má krabička čím prehrávať (dekodér H.264) – zistí sa raz, keď je skúška na rade
    dekoder: std::cell::OnceCell<bool>,
}

impl Riadenie {
    pub fn nove() -> Riadenie {
        Riadenie::default()
    }

    /// Obrazovka patrí prehrávaču – hlavná slučka ju neotvára a nekreslí.
    pub fn bezi(&self) -> bool {
        // A18: aj príprava filmu z karty – Domov ani hybrid sa medzitým nespustia (film má prednosť ako doteraz)
        matches!(self.faza, Faza::Pripravuje { .. } | Faza::Uvolnena | Faza::Bezi { .. } | Faza::Konci { .. })
    }

    /// Jeden krok z hlavnej slučky. `smie` = proces 1, TV krabička, meranie a skúšky dobehli, nie tepelný pokus,
    /// nie server zberača, nebeží hybrid. Vráti, čo urobiť s obrazovkou, a hlásenia do záznamu.
    pub fn krok(&mut self, smie: bool) -> (Krok, Vec<String>) {
        let mut h = Vec::new();
        let faza = std::mem::take(&mut self.faza);
        let (faza, krok) = match faza {
            Faza::Caka if !smie => (Faza::Caka, Krok::Nic),
            Faza::Caka => match pripravena_skuska() {
                Ok(()) => film_pripraveny(Instant::now(), &mut h),
                Err(e) => {
                    h.push(format!("film (A6): skúška prehrávania sa nespustí – {e}"));
                    (Faza::Hotovo, Krok::Nic)
                }
            },
            // zaseknutá karta nesmie navždy zdržať Domov ani hybrid
            Faza::Pripravuje { od } if od.elapsed() > PRIPRAVA_FILMU => {
                crate::media::uvolni(SKUSOBNY_FILM);
                h.push(format!(
                    "film (A6): skúška prehrávania sa nespustí – kópia filmu z karty nedobehla do {} s",
                    PRIPRAVA_FILMU.as_secs()
                ));
                (Faza::Hotovo, Krok::Nic)
            }
            Faza::Pripravuje { od } if !smie => (Faza::Pripravuje { od }, Krok::Nic),
            Faza::Pripravuje { od } => film_pripraveny(od, &mut h),
            Faza::Uvolnena => match spusti_prehravac() {
                Ok((pid, riadky, prikazy)) => {
                    (Faza::Bezi { pid, riadky, od: Instant::now(), prikazy: Some(prikazy) }, Krok::Nic)
                }
                Err(e) => {
                    crate::aktualizacia::hybrid_bezi(false);
                    crate::media::uvolni(SKUSOBNY_FILM);
                    h.push(format!("film (A6): prehrávač sa nespustil – {e}"));
                    (Faza::Hotovo, Krok::ObnovObrazovku)
                }
            },
            Faza::Bezi { pid, riadky, od, prikazy } => {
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
                    (Faza::Bezi { pid, riadky, od, prikazy }, Krok::Nic)
                }
            }
            Faza::Konci { od } if od.elapsed() < KONIEC_PREHRAVACA => (Faza::Konci { od }, Krok::Nic),
            Faza::Konci { .. } => {
                crate::aktualizacia::hybrid_bezi(false);
                // A18: kópia filmu z karty v pamäti len počas skúšky
                crate::media::uvolni(SKUSOBNY_FILM);
                // H67: prerušená skúška sa zopakuje pri ďalšej nečinnosti
                let dalej = if std::mem::take(&mut self.opakovat) { Faza::Caka } else { Faza::Hotovo };
                (dalej, Krok::ObnovObrazovku)
            }
            Faza::Hotovo => (Faza::Hotovo, Krok::Nic),
        };
        self.faza = faza;
        (krok, h)
    }

    /// H67: skúška je za nami (prehrala sa, alebo sa nespustí – bez dekodéra, bez filmu).
    pub fn hotovo(&self) -> bool {
        matches!(self.faza, Faza::Hotovo)
    }

    /// H67: skúška čaká na spustenie a krabička má čím prehrávať – na spustenie treba obrazovku (Domov ju odovzdá).
    /// Bez dekodéra `false` – skúška sa vybaví hneď (riadok „nespustí sa“) a Domov ostáva.
    pub fn chce_obrazovku(&self) -> bool {
        matches!(self.faza, Faza::Caka) && *self.dekoder.get_or_init(|| pripravena_skuska().is_ok())
    }

    /// H67: kláves počas skúšky na krabičke s Domovom – prehrávač sa hneď zastaví (SIGKILL ako po `NAJDLHSIE`),
    /// obrazovka sa uvoľní a skúška sa zopakuje pri ďalšej nečinnosti. Vráti riadok do záznamu, ak niečo prerušila.
    pub fn prerus(&mut self) -> Option<String> {
        let (faza, riadok) = match std::mem::take(&mut self.faza) {
            Faza::Pripravuje { .. } => {
                crate::media::uvolni(SKUSOBNY_FILM);
                (
                    Faza::Caka,
                    Some("film (A6): príprava skúšky prerušená klávesom – zopakuje sa pri nečinnosti"),
                )
            }
            Faza::Uvolnena => {
                self.opakovat = true;
                (
                    Faza::Konci { od: Instant::now() },
                    Some("film (A6): skúška prerušená klávesom pred spustením – obrazovka späť Domovu"),
                )
            }
            Faza::Bezi { pid, .. } => {
                let _ = sys::posli_signal(pid as i32, sys::SIGKILL);
                self.opakovat = true;
                (
                    Faza::Konci { od: Instant::now() },
                    Some("film (A6): skúška prerušená klávesom – prehrávač zastavený, obrazovka späť Domovu"),
                )
            }
            Faza::Konci { od } => {
                self.opakovat = true;
                (Faza::Konci { od }, None)
            }
            f => (f, None),
        };
        self.faza = faza;
        riadok.map(str::to_string)
    }

    /// H67: kedy sa má hlavná slučka prebudiť (koniec prehrávača – obrazovka späť načas, nie až po kroku strážcu).
    pub fn termin(&self) -> Option<Instant> {
        match self.faza {
            Faza::Uvolnena => Some(Instant::now()),
            Faza::Konci { od } => Some(od + KONIEC_PREHRAVACA),
            _ => None,
        }
    }
}

/// Prehrávač skončil – obrazovka sa vezme späť po tejto chvíli (jadro ju uvoľní až po zavretí všetkých jeho súborov).
const KONIEC_PREHRAVACA: Duration = Duration::from_millis(500);

impl Riadenie {
    /// A8: tlačidlo ovládača televízora (CEC) počas filmu.
    pub fn tlacidlo_cec(&mut self, kod: u8) {
        if let Some(t) = crate::ovladac::z_cec(kod) {
            self.tlacidlo(t);
        }
    }

    /// A8: kláves diaľkového ovládača IR alebo klávesnice (`KEY_*`) počas filmu.
    pub fn klaves(&mut self, kod: u16) {
        if let Some(t) = crate::ovladac::z_klavesu(kod) {
            self.tlacidlo(t);
        }
    }

    fn tlacidlo(&mut self, t: crate::ovladac::Tlacidlo) {
        use std::io::Write;
        if let Faza::Bezi { prikazy: Some(v), .. } = &mut self.faza
            && let Some(p) = crate::ovladac::prikaz_filmu(t)
        {
            let _ = writeln!(v, "{}", crate::ovladac::riadok(p));
        }
    }
}

/// Je čím prehrávať? Dekodér pre tok skúšobného filmu (film pripraví [`film_pripraveny`]).
fn pripravena_skuska() -> Result<(), String> {
    match v4l2::najdi() {
        Some(d) if d.vie(v4l2::H264) => Ok(()),
        Some(d) => Err(format!("dekodér {} nevie H.264", d.ovladac)),
        None => Err("krabička nemá hardvérový dekodér videa (V4L2)".into()),
    }
}

/// A18: skúšobný film v pamäti (starší balík, systém z karty) alebo hotová overená kópia z 2. oddielu karty → skúška
/// začne; kópia sa ešte robí vo vlákne → čaká sa (hlavná slučka nikdy nečaká na kartu, R215); film nie je → vynechá sa.
fn film_pripraveny(od: Instant, h: &mut Vec<String>) -> (Faza, Krok) {
    match crate::media::priprav(SKUSOBNY_FILM) {
        crate::media::Priprava::Pripravuje => (Faza::Pripravuje { od }, Krok::Nic),
        crate::media::Priprava::Hotove(_) if crate::aktualizacia::hybrid_bezi(true) => {
            // obrazovka patrí inému procesu – krabička sa dovtedy nepýta na aktualizácie ani nereštartuje
            h.push(format!("film (A6): skúška prehrávania {SKUSKA_S} s – obrazovku preberá prehrávač"));
            (Faza::Uvolnena, Krok::UvolniObrazovku)
        }
        crate::media::Priprava::Hotove(_) => {
            crate::media::uvolni(SKUSOBNY_FILM);
            (Faza::Hotovo, Krok::Nic)
        }
        crate::media::Priprava::Nie(e) => {
            crate::media::uvolni(SKUSOBNY_FILM);
            h.push(format!("film (A6): skúška prehrávania sa nespustí – {e}"));
            (Faza::Hotovo, Krok::Nic)
        }
    }
}

/// Spustí `klic --prehraj` ako samostatný proces; riadky jeho výstupu chodia cez kanál (koniec = odpojený kanál).
type Prehravac = (u32, std::sync::mpsc::Receiver<String>, std::process::ChildStdin);

fn spusti_prehravac() -> std::io::Result<Prehravac> {
    use std::io::BufRead;
    use std::process::{Command, Stdio};
    let crate::media::Priprava::Hotove(film) = crate::media::priprav(SKUSOBNY_FILM) else {
        return Err(std::io::Error::other(format!("{SKUSOBNY_FILM} nie je pripravený")));
    };
    let mut dieta = Command::new("/proc/self/exe")
        .arg("--prehraj")
        .arg(&film)
        .args(["--sekund", &SKUSKA_S.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let pid = dieta.id();
    let vystup = dieta.stdout.take().ok_or_else(|| std::io::Error::other("bez výstupu"))?;
    let vstup = dieta.stdin.take().ok_or_else(|| std::io::Error::other("bez vstupu"))?;
    let (tx, rx) = std::sync::mpsc::channel();
    // proces po skončení pozbiera zber procesov správcu systému (R154) – tu sa naň nečaká
    std::thread::Builder::new().name("prehravac-vystup".into()).spawn(move || {
        for r in std::io::BufReader::new(vystup).lines().map_while(Result::ok) {
            if tx.send(r).is_err() {
                break;
            }
        }
    })?;
    Ok((pid, rx, vstup))
}

/// Štvorznak NV12 v jednej rovine (bcm2835-codec).
const NV12_V4L2: u32 = v4l2::NV12;

#[cfg(test)]
mod skusky {
    use super::*;

    /// **H351:** riadky FILM_REZIM, FILM_ZASOBA a FILM_PLYNULOST; zásoba len pre meson-vdec.
    #[test]
    fn h351_riadky_a_zasoba() {
        let r = kms::Rezim {
            sirka: 1920,
            vyska: 1080,
            obnova: 59.94,
            takt_khz: 148_352,
            prekladany: false,
            preferovany: false,
        };
        assert_eq!(
            riadok_rezimu_filmu(
                &r,
                Some(23.976),
                sklenik_karta::ObnovaFilmu::Hz60,
                "pouzivatel_amlogic",
                "60_3_2"
            ),
            "FILM_REZIM obnova=59.940 rezim=1920x1080 fps=23.976 volba=60 zdroj=pouzivatel_amlogic dovod=60_3_2 (H351)"
        );
        let s = orchidea_media::hodiny::StatistikaSynchronizacie {
            zobrazenych: 998,
            vynechanych: 2,
            odlozenych: 5,
            ..Default::default()
        };
        assert_eq!(
            riadok_plynulosti(&r, "60_3_2", &s),
            "FILM_PLYNULOST obnova=59.940 dovod=60_3_2 zobrazenych=998 vynechanych=2 odlozenych=5 \
             vynechanych_promile=2.0 (H351)"
        );
        let z = sklenik_v4l2::Zasoba { ziadane: 16, pridelene: 16, min: 10, navyse: 4, naspat: false };
        assert_eq!(
            riadok_zasoby(&z, 1920, 1088),
            "FILM_ZASOBA buffrov=16 ziadane=16 min=10 navyse=4 rozmer=1920x1088 naspat=nie (H351)"
        );
        assert_eq!(zasoba_snimok("meson-vdec"), 4);
        assert_eq!(zasoba_snimok("bcm2835-codec"), 0, "RPi bez zmeny");
    }

    /// **H305:** odporúčanie 1080p len nad prahom; bez teploty nič.
    #[test]
    fn h305_odporucanie_4k() {
        assert_eq!(odporucanie_4k(None), None);
        assert_eq!(odporucanie_4k(Some(61.0)), None);
        let r = odporucanie_4k(Some(69.4)).unwrap();
        assert!(r.starts_with("FILM_4K_TEPLO teplota=69.4 prah=68 odporucanie=dalsi_film_1080p"), "{r}");
    }

    /// **H168 (bod 27 – zmena zvuku epizódy S3 = čierna):** režim predošlého prehrávača ostáva pre video s neznámou
    /// frekvenciou len pri rovnakých rozmeroch a bežnom (neprekladanom) video režime.
    #[test]
    fn h168_rezim_pre_neznamu_frekvenciu() {
        let r = |sirka: u16, vyska: u16, obnova: f64, prekladany: bool| kms::Rezim {
            sirka,
            vyska,
            obnova,
            takt_khz: 148_500,
            prekladany,
            preferovany: false,
        };
        let ciel = r(1920, 1080, 50.0, false);
        assert!(rezim_pre_neznamu_frekvenciu(&r(1920, 1080, 23.976, false), &ciel));
        assert!(rezim_pre_neznamu_frekvenciu(&r(1920, 1080, 60.0, false), &ciel));
        assert!(!rezim_pre_neznamu_frekvenciu(&r(1280, 720, 50.0, false), &ciel), "iné rozmery");
        assert!(!rezim_pre_neznamu_frekvenciu(&r(1920, 1080, 25.0, true), &ciel), "prekladaný");
        assert!(!rezim_pre_neznamu_frekvenciu(&r(1920, 1080, 120.0, false), &ciel), "nie video režim");
    }

    /// **B 26. 12.:** pretáčanie filmu zo siete – od kľúča najviac 10 s pred cieľom, dopredu nikdy pred polohu + 1 s;
    /// známy kľúč prah zdvihne; pauza, spánok, malý skok, miestny súbor a neznáma poloha ako doteraz (`None`).
    #[test]
    fn b_prah_pretacania_zo_siete() {
        let s = 1_000_000_000i64;
        // ▶ o 10 s: od polohy + 1 s (segment HLS s cieľom začína za ňou → zobrazí sa hneď jeho kľúč)
        assert_eq!(prah_zo_siete(true, false, Some(100 * s), 110 * s, None), Some(101 * s));
        // ▶ o 5 min: najviac 10 s pred cieľom
        assert_eq!(prah_zo_siete(true, false, Some(100 * s), 400 * s, None), Some(390 * s));
        // ◀ o 10 s a o 1 min: 10 s pred cieľom (nie pred začiatok osi pod nulu)
        assert_eq!(prah_zo_siete(true, false, Some(100 * s), 90 * s, None), Some(80 * s));
        assert_eq!(prah_zo_siete(true, false, Some(30 * s), 5 * s, None), Some(-5 * s));
        // známy kľúč (vlákno posun stihlo): prah naň, aj za cieľom (H195 – kľúč do 1 s za cieľom)
        assert_eq!(prah_zo_siete(true, false, Some(100 * s), 400 * s, Some(396 * s)), Some(396 * s));
        assert_eq!(
            prah_zo_siete(true, false, Some(100 * s), 400 * s, Some(400 * s + s / 2)),
            Some(400 * s + s / 2)
        );
        assert_eq!(prah_zo_siete(true, false, Some(100 * s), 400 * s, Some(380 * s)), Some(390 * s));
        // ako doteraz: miestny súbor, pauza alebo spánok, skok pod 5 s, neznáma poloha
        assert_eq!(prah_zo_siete(false, false, Some(100 * s), 400 * s, None), None);
        assert_eq!(prah_zo_siete(true, true, Some(100 * s), 400 * s, None), None);
        assert_eq!(prah_zo_siete(true, false, Some(100 * s), 104 * s, None), None);
        assert_eq!(prah_zo_siete(true, false, None, 400 * s, None), None);
    }

    /// **H195:** pretáčanie (skok ≥ 2 s) v súbore s indexom ide na blízky kľúč; po pauze, malý skok (zmena zvuku na
    /// tom istom mieste), HLS po segmentoch, živý prúd a neznáma poloha presne. Pole riadku `FILM_POSUN`.
    #[test]
    fn h195_sposob_posunu_a_riadok() {
        let s = 1_000_000_000i64;
        assert_eq!(sposob_posunu(ZDROJ_INDEX, false, Some(290 * s), 279 * s), Posun::KlucBlizko);
        assert_eq!(sposob_posunu(ZDROJ_INDEX, false, Some(226 * s), 235 * s), Posun::KlucBlizko);
        assert_eq!(
            sposob_posunu(ZDROJ_INDEX, true, Some(290 * s), 279 * s),
            Posun::Presny,
            "pauza / prebudenie"
        );
        assert_eq!(sposob_posunu(ZDROJ_INDEX, false, Some(566_053_000_000), 566_040_000_000), Posun::Presny);
        assert_eq!(sposob_posunu(ZDROJ_SEGMENT, false, Some(100 * s), 400 * s), Posun::Presny, "HLS");
        assert_eq!(sposob_posunu(ZDROJ_PRUD, false, Some(100 * s), 400 * s), Posun::Presny);
        assert_eq!(
            sposob_posunu(ZDROJ_INDEX, false, None, 400 * s),
            Posun::Presny,
            "hodiny po posune ešte nebežia"
        );
        assert_eq!(pole_sposobu(Posun::Presny, 279 * s, 270 * s), "sposob=presny");
        assert_eq!(
            pole_sposobu(Posun::KlucBlizko, 279_410_000_000, 279_000_000_000),
            "sposob=kluc kluc_ms=279000 blizko=ano"
        );
        assert_eq!(
            pole_sposobu(Posun::KlucBlizko, 279_410_000_000, 275_000_000_000),
            "sposob=kluc kluc_ms=275000 blizko=nie"
        );
        // H196 D5: vlákno siete posun nedokončilo – vrátilo cieľ, čas kľúča neznámy
        assert_eq!(
            pole_sposobu(Posun::KlucBlizko, 279_410_000_000, 279_410_000_000),
            "sposob=kluc kluc_ms=- blizko=-"
        );
    }

    /// H141 (nález H140 d2): kópia z pauzy je na rovine len vtedy, keď ju rovina naozaj ukazuje.
    #[test]
    fn h141_kopia_na_rovine_len_ked_ju_rovina_ukazuje() {
        assert!(kopia_na_rovine(Some(77), Some(77)));
        assert!(!kopia_na_rovine(Some(77), Some(42)), "prvá nová snímka už ide na rovinu – posun ju vypne");
        assert!(!kopia_na_rovine(Some(77), None), "rovina vypnutá");
        assert!(!kopia_na_rovine(None, Some(42)) && !kopia_na_rovine(None, None));
    }

    /// **H152 (nález H150 d4):** posun v okne H141 (kópia trvá, rovina už dostala snímku dekodéra) – kópia späť na
    /// rovinu; inak nie (kópia už na rovine, rovina vypnutá, cudzia snímka, bez kópie).
    #[test]
    fn h152_kopia_znova_v_okne_prepnutia() {
        let dekoderove = [41, 42, 43];
        assert!(kopia_znova(Some(77), Some(42), &dekoderove));
        assert!(!kopia_znova(Some(77), Some(77), &dekoderove), "kópia je na rovine – netreba");
        assert!(!kopia_znova(Some(77), None, &dekoderove), "rovina vypnutá");
        assert!(!kopia_znova(Some(77), Some(9), &dekoderove), "cudzia snímka");
        assert!(!kopia_znova(None, Some(42), &dekoderove), "bez kópie – nová kópia (H148)");
    }

    /// H141 (nález H140): upratanie – zobrazená snímka dekodéra / kópia z pauzy / žiadna (rovina vypnutá alebo cudzia)
    /// × držať (stanica, `PONECHAJ_OBRAZ`) áno/nie. Kópia na rovine po spánku dekodéra sa drží ako snímka dekodéra
    /// (predtým čierna 1–4 s pri reštarte prehrávača S3 po pauze > 10 s).
    #[test]
    fn h141_upratanie_drzi_aj_kopiu_z_pauzy() {
        use SnimkaPriUpratani::*;
        let dekoderove = [41, 42, 43];
        // dekodérová snímka na rovine
        assert_eq!(snimka_pri_upratani(Some(42), &dekoderove, None, true, false), Dekoderova(42));
        assert_eq!(snimka_pri_upratani(Some(42), &dekoderove, None, false, false), Ziadna);
        // kópia z pauzy na rovine (dekodér spal) – nález H140: predtým `vezmi` → None → čierna
        assert_eq!(snimka_pri_upratani(Some(77), &dekoderove, Some(77), true, false), Kopia);
        assert_eq!(snimka_pri_upratani(Some(77), &dekoderove, Some(77), false, false), Ziadna);
        // kópia ešte existuje, ale na rovine už je nová snímka dekodéra (prepnutie po prebudení) – drží sa tá
        assert_eq!(snimka_pri_upratani(Some(43), &dekoderove, Some(77), true, false), Dekoderova(43));
        // rovina vypnutá (dočasne pri posune) alebo ukazuje snímku, ktorú tento prehrávač nemá
        for drzat in [true, false] {
            assert_eq!(snimka_pri_upratani(None, &dekoderove, Some(77), drzat, false), Ziadna);
            assert_eq!(snimka_pri_upratani(Some(99), &dekoderove, Some(77), drzat, false), Ziadna);
            assert_eq!(snimka_pri_upratani(Some(99), &[], None, drzat, false), Ziadna);
            // H176 D1: rovina ukazuje snímku, ktorú karta drží za predošlú stanicu – pri stanici (drzat) ostáva
            assert_eq!(
                snimka_pri_upratani(Some(99), &dekoderove, None, drzat, true),
                if drzat { Predosla } else { Ziadna }
            );
            assert_eq!(
                snimka_pri_upratani(None, &dekoderove, None, drzat, true),
                if drzat { Predosla } else { Ziadna }
            );
        }
        assert_eq!([Dekoderova(1).slovo(), Kopia.slovo(), Ziadna.slovo()], ["dekoder", "kopia", "ziadna"]);
    }

    /// H131 (nález H129 d1): dávka príkazov jedného kola – rozhoduje posledné z Pokračovať a Pauza; dávka
    /// `[Pokračovať, Pauza]` zariadenie zvuku nepustí (prehrávač ostáva v pauze), `[Pauza, Pokračovať]` áno.
    #[test]
    fn h131_davka_pokracuj_pauza_zvuk_nepusti() {
        let mut d = PustenieZvuku::default();
        assert!(!d.pustit(), "bez Pokračovať nič");
        d.pokracuj();
        d.pauza();
        assert!(!d.pustit(), "[Pokračovať, Pauza] – zvuk počas pauzy nie");
        d.pokracuj();
        assert!(d.pustit(), "[Pokračovať, Pauza, Pokračovať]");
        let mut d = PustenieZvuku::default();
        d.pauza();
        d.pokracuj();
        assert!(d.pustit());
    }

    /// H67: kláves preruší skúšku A6 (pred spustením aj počas nej) – obrazovka späť Domovu po uvoľnení (500 ms),
    /// skúška znova čaká na nečinnosť; bežný koniec prehrávača → hotovo.
    #[test]
    fn h67_prerusena_skuska_filmu_sa_zopakuje() {
        let Some(davno) = Instant::now().checked_sub(KONIEC_PREHRAVACA) else { return };
        let mut r = Riadenie { faza: Faza::Uvolnena, ..Riadenie::default() };
        assert!(r.prerus().is_some_and(|t| t.contains("prerušená klávesom")));
        assert!(r.bezi() && !r.hotovo() && r.termin().is_some(), "prehrávač končí – slučka sa prebudí načas");
        assert_eq!(r.krok(false).0, Krok::Nic, "obrazovka ešte nie je uvoľnená");
        r.faza = Faza::Konci { od: davno };
        assert_eq!(r.krok(false).0, Krok::ObnovObrazovku);
        assert!(matches!(r.faza, Faza::Caka) && !r.bezi() && !r.hotovo(), "čaká na ďalšiu nečinnosť");
        assert!(r.prerus().is_none() && r.termin().is_none(), "nič nebeží");
        r.faza = Faza::Pripravuje { od: Instant::now() };
        assert!(r.prerus().is_some() && matches!(r.faza, Faza::Caka), "príprava filmu z karty sa zruší");
        // bez klávesu: koniec prehrávača → skúška hotová
        r.faza = Faza::Konci { od: davno };
        assert_eq!(r.krok(false).0, Krok::ObnovObrazovku);
        assert!(r.hotovo() && !r.bezi());
    }

    /// H66: riadok `FILM_OBRAZOVKA` – nová karta s modesetom, bez neho, karta z predošlej stanice bez nastavenia.
    #[test]
    fn h66_riadok_obrazovky() {
        use kms::{DovodModesetu, NastavenieObrazu};
        let s = NastavenieObrazu { modeset: Some(DovodModesetu::InyRezim), commit_us: 139_200 };
        assert_eq!(
            riadok_obrazovky(Some(Duration::from_millis(85)), Some(s)),
            "FILM_OBRAZOVKA karta_ms=85 modeset=ano dovod=iny_rezim commit_ms=140"
        );
        let bez = NastavenieObrazu { modeset: None, commit_us: 20_000 };
        assert_eq!(
            riadok_obrazovky(Some(Duration::from_millis(7)), Some(bez)),
            "FILM_OBRAZOVKA karta_ms=7 modeset=nie commit_ms=20"
        );
        assert_eq!(riadok_obrazovky(None, None), "FILM_OBRAZOVKA karta_ms=- modeset=nie commit_ms=-");
    }

    /// Analógová karta zvolená v Nastaveniach: schopnosti len z karty (bez EDID), stereo; HDMI: prienik s EDID,
    /// bez zvuku v EDID nič.
    #[test]
    fn schopnosti_analog_a_hdmi() {
        use orchidea_media::r5::FormatVzoriekHdmi;
        let vy = |meno: &str, formaty: Vec<FormatVzoriekHdmi>| VystupZvuku {
            zariadenie: "pcmC1D0p".into(),
            meno: meno.into(),
            formaty,
            frekvencie: vec![44_100, 48_000],
            max_kanalov: 8,
        };
        let analog = vy("Headphones", vec![FormatVzoriekHdmi::S16Le]);
        let s = schopnosti_vystupu(None, &analog, Some("Headphones"), vsetko()).unwrap();
        assert_eq!((s.max_kanalov, s.max_bitov, s.frekvencie.clone()), (2, 16, vec![44_100, 48_000]));
        assert!(s.oneskorenie_tv_ns.is_none() && !s.priechod_ac3);
        let s32 = vy("Headphones", vec![FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le]);
        assert_eq!(schopnosti_vystupu(None, &s32, Some("Headphones"), vsetko()).unwrap().max_bitov, 24);
        // HDMI karta: bez EDID nič, s EDID prienik frekvencií a kanálov
        let hdmi = vy("vc4hdmi0", vec![FormatVzoriekHdmi::S16Le]);
        assert!(schopnosti_vystupu(None, &hdmi, Some("Headphones"), nic()).is_none());
        let tv = crate::zvuk::film::ZvukEdid {
            lpcm_kanalov: 2,
            frekvencie: vec![32_000, 48_000],
            max_bitov: 16,
            ..Default::default()
        };
        let s = schopnosti_vystupu(Some(&tv), &hdmi, None, nic()).unwrap();
        assert_eq!((s.max_kanalov, s.frekvencie), (2, vec![48_000]));
        assert!(!s.priechod_ac3 && !s.priechod_eac3);
    }

    /// H229: povolenia automatiky v skúškach – všetko (priechod aj LPCM nad 2 kanály) alebo nič (stereo).
    fn vsetko() -> crate::cesta_zvuku::Povolenia {
        crate::cesta_zvuku::Povolenia {
            priechod: true,
            viac_kanalov: true,
            zlyhania: crate::cesta_zvuku::Zlyhania::default(),
            jadro_nlpcm: None,
            eac3_i2s: true,
            vyslovny_priechod: false,
        }
    }

    fn nic() -> crate::cesta_zvuku::Povolenia {
        crate::cesta_zvuku::Povolenia {
            priechod: false,
            viac_kanalov: false,
            zlyhania: crate::cesta_zvuku::Zlyhania::default(),
            jadro_nlpcm: None,
            eac3_i2s: true,
            vyslovny_priechod: false,
        }
    }

    /// **H229:** priechod AC-3 / E-AC-3 do televízora len s povolením automatiky **a** formátom v EDID;
    /// E-AC-3 len keď ovládač prijme 192 kHz (linka 4 × 48 kHz); analógová karta nikdy.
    #[test]
    fn h229_priechod_podla_edid_a_volby() {
        use orchidea_media::r5::FormatVzoriekHdmi;
        let vy = |frekvencie: Vec<u32>| VystupZvuku {
            zariadenie: "pcmC0D0p".into(),
            meno: "vc4hdmi".into(),
            formaty: vec![FormatVzoriekHdmi::Iec958PodramecLe],
            frekvencie,
            max_kanalov: 2,
        };
        let vsetky = vy(vec![32_000, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000]);
        let tv = |ac3: bool, eac3: bool| crate::zvuk::film::ZvukEdid {
            lpcm_kanalov: 2,
            frekvencie: vec![32_000, 44_100, 48_000],
            max_bitov: 24,
            ac3,
            eac3,
            oneskorenie_ms: None,
            reproduktory: Some(0x0F),
        };
        let p = |t: &crate::zvuk::film::ZvukEdid, v: &VystupZvuku, zap: bool| {
            let s = schopnosti_vystupu(Some(t), v, None, if zap { vsetko() } else { nic() }).unwrap();
            (s.priechod_ac3, s.priechod_eac3)
        };
        assert_eq!(p(&tv(true, true), &vsetky, true), (true, true));
        assert_eq!(p(&tv(true, true), &vsetky, false), (false, false), "predvolene vypnutý");
        assert_eq!(p(&tv(true, false), &vsetky, true), (true, false), "televízor bez E-AC-3");
        assert_eq!(p(&tv(false, false), &vsetky, true), (false, false), "televízor bez AC-3 a E-AC-3");
        assert_eq!(p(&tv(true, true), &vy(vec![44_100, 48_000]), true), (true, false), "ovládač bez 192 kHz");
        // analógová karta (Nastavenia na TV) – priechod nikdy
        let analog = VystupZvuku { meno: "Headphones".into(), ..vsetky.clone() };
        let s = schopnosti_vystupu(Some(&tv(true, true)), &analog, Some("Headphones"), vsetko()).unwrap();
        assert!(!s.priechod_ac3 && !s.priechod_eac3);
        // H261: HDMI cez I2S (X96 – S16/S32, bez podrámcov) – priechod len s úpravou jadra NLPCM zapnutou
        let i2s = VystupZvuku {
            meno: "TOHDMITX".into(),
            formaty: vec![FormatVzoriekHdmi::S16Le, FormatVzoriekHdmi::S32Le],
            ..vsetky.clone()
        };
        for (jadro, ok) in [(None, false), (Some(false), false), (Some(true), true)] {
            let pov = crate::cesta_zvuku::Povolenia { jadro_nlpcm: jadro, ..vsetko() };
            let s = schopnosti_vystupu(Some(&tv(true, true)), &i2s, None, pov).unwrap();
            assert_eq!((s.priechod_ac3, s.priechod_eac3), (ok, ok), "I2S, jadro {jadro:?}");
        }
    }

    /// **H229:** cena zvuku v `FILM_ZVUK` – 30 s zvuku 48 kHz, dekódovanie 450 ms, 60 dávok → 15 ms na 1 s, 2 dávky
    /// za 1 s; priechod E-AC-3 (linka 192 kHz) – sekundy zvuku z taktu linky; bez zvuku pomlčky.
    #[test]
    fn h229_cena_zvuku() {
        assert_eq!(
            riadok_ceny_zvuku("eac3", 450_000_000, 30 * 48_000, 48_000, 60),
            "dekoder=eac3 ms_na_s=15.00 budeni_s=2.00"
        );
        assert_eq!(
            riadok_ceny_zvuku("priechod", 0, 30 * 192_000, 192_000, 60),
            "dekoder=priechod ms_na_s=0.00 budeni_s=2.00"
        );
        assert_eq!(riadok_ceny_zvuku("-", 0, 0, 48_000, 0), "dekoder=- ms_na_s=- budeni_s=-");
        // H332: hlasitosť podľa toku a zosilnenie
        assert_eq!(riadok_hlasitosti(Some((27, 4.0))), "dialnorm=27 zisk_db=4.0");
        assert_eq!(riadok_hlasitosti(None), "dialnorm=- zisk_db=-");
        assert!(volby_prehravania().zvuk.hlasitost_tv && !volby_prehravania().zvuk.kompresia_dynamiky);
    }

    /// **H229:** polia `zvuk_kodek=… kanaly=… dekoder_zvuku=…` riadku FILM – mená ako v profile S3.
    #[test]
    fn h229_meno_kodeku_zvuku() {
        use orchidea_media::Kodek as K;
        assert_eq!(meno_kodeku_zvuku(&K::Eac3), "eac3");
        assert_eq!(meno_kodeku_zvuku(&K::Ac3), "ac3");
        assert_eq!(meno_kodeku_zvuku(&K::AacLatm), "aac");
        assert_eq!(meno_kodeku_zvuku(&K::MpegAudio { vrstva: 3 }), "mp3");
        assert!(!meno_kodeku_zvuku(&K::Pgs).contains(' '));
    }

    /// H111: riadky prechodov hladovania zvuku – pevný tvar, ms celé (záporná odchýlka nadol).
    #[test]
    fn h111_riadky_hladu() {
        assert_eq!(
            riadok_hladu(UdalostZvuku::Hladuje { prazdna_ns: 512_300_000, cas_ns: 63_017_035_869 }),
            "FILM_ZVUK_HLADUJE ms=512 cas_ms=63017 diera=nie"
        );
        assert_eq!(
            riadok_hladu(UdalostZvuku::Hladuje { prazdna_ns: 0, cas_ns: 3_000_000_000 }),
            "FILM_ZVUK_HLADUJE ms=0 cas_ms=3000 diera=ano"
        );
        assert_eq!(
            riadok_hladu(UdalostZvuku::Obnoveny {
                po_ns: 3_184_524_206,
                zahodene_ns: 1_942_499_999,
                stalo_ns: 1_250_000_000,
                odchylka_ns: -14_606_281
            }),
            "FILM_ZVUK_OBNOVENY po_ms=3184 zahodene_ms=1942 stalo_ms=1250 odchylka_ms=-15"
        );
    }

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
             opakovanych=0 skratenych=0 odchylka_ms=0.4/2.1 chybnych=0 zmien_zdroja=0 teplota=41.2-43.0 \
             zahodenych=0 obnoveni=0 bez_snimky=0 dvojitych=0 neznamych=0 preskocenych=0 priklady=- neprijatych=0 poradie_od=- stav=ok"
        );
        assert!(Vysledok::default().riadok("chyba").contains("prvy_obraz_ms=- "));
        // H81: súhrn záťaže pred `stav=`
        let v = Vysledok {
            zataz: Some(crate::meranie_filmu::SuhrnZataze {
                takt_mhz: Some((1000, 1416, 1908)),
                strazca: Some(true),
                cpu_pct: Some(37.4),
            }),
            ..Vysledok::default()
        };
        assert!(
            v.riadok("ok").ends_with(" poradie_od=- takt_mhz=1000/1416/1908 strazca=ano cpu_pct=37 stav=ok"),
            "{}",
            v.riadok("ok")
        );
    }

    /// H61: výber dekodéra – hardvér V4L2 má prednosť (chladnejší); HEVC aj H.264 bez hardvéru pre ten kodek idú
    /// softvérom (06 RPi 5 – žiadny stavový dekodér V4L2), iné kodeky nie.
    #[test]
    fn h61_vyber_dekodera_hardver_ma_prednost() {
        use crate::prehravac_sw::Kodek;
        let dekoder = |f: &[u32]| sklenik_v4l2::Dekoder {
            cesta: "/dev/video10".into(),
            ovladac: "bcm2835-codec".into(),
            karta: String::new(),
            formaty: f
                .iter()
                .map(|&fourcc| sklenik_v4l2::FormatDekodera { fourcc, popis: String::new(), max: None })
                .collect(),
        };
        let sw = |c: Option<CestaVidea>| match c {
            Some(CestaVidea::Sw(k, n)) => Some((k, n)),
            _ => None,
        };
        let hw = |c: Option<CestaVidea>| matches!(c, Some(CestaVidea::Hw(_)));
        let n = Kodek::H264.vlakien();
        // 06 RPi 5: oba softvérom
        assert_eq!(sw(vyber_dekodera(TokVidea::H264, None)), Some((Kodek::H264, n)));
        assert_eq!(sw(vyber_dekodera(TokVidea::Hevc, None)), Some((Kodek::Hevc, Kodek::Hevc.vlakien())));
        // 03 (bcm2835-codec): H.264 hardvérom, HEVC softvérom
        assert!(hw(vyber_dekodera(TokVidea::H264, Some(dekoder(&[v4l2::H264])))));
        assert_eq!(
            sw(vyber_dekodera(TokVidea::Hevc, Some(dekoder(&[v4l2::H264])))).map(|x| x.0),
            Some(Kodek::Hevc)
        );
        // dekodér len s HEVC: H.264 softvérom; oba kodeky hardvérom (meson-vdec) – softvér nikdy
        assert_eq!(
            sw(vyber_dekodera(TokVidea::H264, Some(dekoder(&[v4l2::HEVC])))).map(|x| x.0),
            Some(Kodek::H264)
        );
        assert!(hw(vyber_dekodera(TokVidea::H264, Some(dekoder(&[v4l2::H264, v4l2::HEVC])))));
        assert!(hw(vyber_dekodera(TokVidea::Hevc, Some(dekoder(&[v4l2::H264, v4l2::HEVC])))));
        // iné kodeky ani softvérom
        assert!(vyber_dekodera(TokVidea::Vp9, None).is_none());
        assert_eq!(softverovy_kodek(TokVidea::Av1), None);
    }

    /// H52: riadok `FILM_SIET` – len počty od začiatku filmu (bez mien a adries).
    #[test]
    fn riadok_siete_len_pocty() {
        let od = orchidea_siet::odolnost::pocitadla();
        let r = riadok_siete(&od);
        assert!(r.starts_with("FILM_SIET opakovani="), "{r}");
        let polia: Vec<&str> = r.split(' ').skip(1).map(|p| p.split('=').next().unwrap()).collect();
        assert_eq!(
            polia,
            [
                "opakovani",
                "dns_z_pamate",
                "dns_zastarane",
                "dns_chyb",
                "dns_vlastny",
                "dns_c",
                "dns_spolocne",
                "spojeni_nove",
                "spojeni_znova",
                "tls_chacha",
                "tls_aes",
                "aes_hw"
            ]
        );
        assert!(r.split(' ').skip(1).all(|p| p.split('=').nth(1).is_some_and(|c| c.parse::<u64>().is_ok())));
        orchidea_siet::odolnost::zapocitaj_opakovanie();
        assert!(!riadok_siete(&od).contains("opakovani=0 "), "rozdiel od začiatku filmu");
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

    /// To isté so zvukom (FLAC 48 kHz stereo → PCM pre HDMI): simulované zariadenie ALSA – buffer 0,5 s s dopĺňaním
    /// pri polovici, takt 48 kHz o +120 ppm rýchlejší ako systém (skutočný kryštál), meranie oneskorenia po zápise.
    /// Hodiny prehrávania idú zo zvuku – overí, že obraz ide za zvukom bez vynechania a bez trhania.
    /// H146: AAC 5.1 → stereo pred bankou filtrov len na X96 (rozhodnutie vlastníka 9. 12.), na ostatných doskách
    /// po banke (bitovo ako doteraz); pole `zmiesanie=` podľa jadra prehrávania.
    #[test]
    fn h146_aac_pred_bankou_len_x96() {
        assert!(zmiesat_aac_pred_bankou("Amediatech X96 Max Plus"));
        for model in [
            "Hardkernel ODROID-C4",
            "Raspberry Pi 3 Model B Plus Rev 1.3",
            "Raspberry Pi 4 Model B Rev 1.4",
            "Raspberry Pi 5 Model B Rev 1.0",
            "Tanix TX68",
            "",
        ] {
            assert!(!zmiesat_aac_pred_bankou(model), "{model}");
        }
        // mimo krabičky (bez device tree) vypnuté
        let v = volby_prehravania();
        assert_eq!(
            v.zvuk.aac_pred_bankou,
            zmiesat_aac_pred_bankou(
                std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default().trim_end_matches('\0')
            )
        );
        assert!(v.zvuk.priechod && !v.zvuk.stereo, "ostatné voľby predvolené");
    }

    #[test]
    #[ignore]
    fn film_bez_hardveru_so_zvukom() {
        use orchidea_media::r5::{FormatVzoriekHdmi, MeranieZvuku};
        use std::cmp::Reverse;
        use std::collections::{BinaryHeap, HashSet};
        let Ok(cesta) = std::env::var("SKLENIK_FILM") else { return };
        let k = kontajner::otvor(SuborovyZdroj::otvor(&cesta).unwrap(), Limity::default()).unwrap();
        let hdmi = SchopnostiHdmi {
            formaty: vec![FormatVzoriekHdmi::Iec958PodramecLe],
            max_kanalov: 2,
            frekvencie: vec![32_000, 44_100, 48_000],
            max_bitov: 16,
            priechod_ac3: false,
            priechod_eac3: false,
            oneskorenie_tv_ns: None,
        };
        let mut p = Prehravanie::otvor(k, &hdmi, &VolbyPrehravania::default()).unwrap();
        let z = p.info().zvuk.clone().expect("zvuk");
        assert_eq!((z.nastavenie.frekvencia, z.nastavenie.kanalov), (48_000, 2));
        let na_ramec = 2 * 4;
        let perioda = 41_708_234i64;
        let (buffer, takt) = (24_000u64, 48_000.0 * (1.0 + 120e-6));
        let mut t = 1_000_000_000i64;
        let (mut zapisanych, mut zaciatok_zvuku): (u64, Option<i64>) = (0, None);
        let mut v_dekoderi: BinaryHeap<Reverse<(i64, u64)>> = BinaryHeap::new();
        let mut drzane: HashSet<u64> = HashSet::new();
        let (mut paketov, mut obnov, mut podteceni) = (0u64, 0u64, 0u64);
        let mut koniec_toku = false;
        let prehrane = |t: i64, z: Option<i64>| z.map_or(0, |z| ((t - z).max(0) as f64 * takt / 1e9) as u64);
        while obnov < 2000 {
            while !koniec_toku && v_dekoderi.len() < 4 {
                match p.dalsi_paket_videa().unwrap() {
                    Some(pv) => {
                        paketov += 1;
                        v_dekoderi.push(Reverse((pv.pts_ns.unwrap_or(0), pv.id)));
                    }
                    None => {
                        koniec_toku = p.stav(t).koniec_videa;
                        break;
                    }
                }
            }
            while drzane.len() < 8 && (v_dekoderi.len() >= 3 || (koniec_toku && !v_dekoderi.is_empty())) {
                let Reverse((_, id)) = v_dekoderi.pop().unwrap();
                if p.snimka(id) == PrijatieSnimky::Caka {
                    drzane.insert(id);
                }
            }
            // zariadenie zvuku: dopĺňanie, keď je voľná aspoň polovica buffra
            let hrane = prehrane(t, zaciatok_zvuku);
            if zaciatok_zvuku.is_some() && hrane > zapisanych {
                podteceni += 1;
            }
            if zapisanych.saturating_sub(hrane) <= buffer / 2 {
                while zapisanych.saturating_sub(prehrane(t, zaciatok_zvuku)) < buffer {
                    let Some(b) = p.dalsi_zvuk().unwrap() else { break };
                    assert_eq!(b.data.len() % na_ramec, 0);
                    zaciatok_zvuku.get_or_insert(t);
                    zapisanych += b.ramcov as u64;
                    let hrane = prehrane(t, zaciatok_zvuku);
                    p.meranie_zvuku(MeranieZvuku {
                        odovzdanych_ramcov: zapisanych,
                        oneskorenie_ramcov: zapisanych.saturating_sub(hrane),
                        monotonny_ns: t,
                    });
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
            let st = p.stav(t);
            if koniec_toku && v_dekoderi.is_empty() && drzane.len() <= 1 && st.koniec_zvuku {
                break;
            }
        }
        let st = p.stav(t);
        let s = st.synchronizacia;
        println!(
            "FILM_SIMULACIA_ZVUK paketov={paketov} obnoveni={obnov} zobrazenych={} vynechanych={} opakovanych={} \
             skratenych={} odchylka_ms={:.2}/{:.2} zvuk_ramcov={zapisanych} podteceni={podteceni} skokov_hodin={}",
            s.zobrazenych,
            s.vynechanych,
            s.opakovanych,
            s.skratenych,
            s.priemerna_odchylka_ns() as f64 / 1e6,
            s.najvacsia_odchylka_ns as f64 / 1e6,
            st.skokov_hodin,
        );
        assert!(zapisanych > 32 * 48_000 * 99 / 100, "celý zvuk: {zapisanych} rámcov");
        assert_eq!(podteceni, 0);
        assert!(s.zobrazenych + 2 >= paketov, "zobrazených {} z {paketov}", s.zobrazenych);
        assert!(s.vynechanych <= 1, "{} vynechaných", s.vynechanych);
        assert!(s.najvacsia_odchylka_ns < perioda, "odchýlka nástupu pod periódu");
    }

    #[test]
    fn toky_pre_stavovy_dekoder() {
        assert_eq!(fourcc(TokVidea::H264), Some(v4l2::H264));
        assert_eq!(fourcc(TokVidea::Hevc), Some(v4l2::HEVC));
        assert_eq!(fourcc(TokVidea::Av1), None);
    }

    use std::sync::mpsc::{Receiver, Sender, channel};

    /// H51: vstupy prehrávača staníc (úlohy, príkazy, čísla) a koniec (kód, riadky výstupu).
    type Stanice = (
        Sender<lyra_prud::UlohaPrudu>,
        Sender<Prikaz>,
        Sender<Option<lyra_prud::CisloPrudu>>,
        Receiver<(i32, Vec<String>)>,
    );

    /// H51: prehrávač staníc (`klic --prehraj --prud`) vo vlákne ako proces pod Domovom – kanály úloh a príkazov
    /// drží skúška otvorené (Domov drží vstup prehrávača). Výsledok: (kód, riadky výstupu), keď prehrávač skončí.
    fn stanice_vo_vlakne(prva: &str) -> Stanice {
        let (tu, ru) = channel();
        let (tp, rp) = channel();
        let (tc, rc) = channel();
        let (tv, rv) = channel();
        let prva = lyra_prud::UlohaPrudu::nova(prva, Vec::new());
        std::thread::spawn(move || {
            let riadky = std::cell::RefCell::new(Vec::new());
            let (_tz, rz) = channel();
            let (_ts, rs) = channel();
            let kod = prehraj_stanice(prva, &ru, &rp, &rc, &rs, &rz, None, &|r| {
                // H52: súhrn siete (`FILM_SIET`) skúšky H51 nepočítajú – overuje ho `riadok_siete_len_pocty`
                if !r.starts_with("FILM_SIET ") {
                    riadky.borrow_mut().push(r.to_string())
                }
            });
            let _ = tv.send((kod, riadky.into_inner()));
        });
        (tu, tp, tc, rv)
    }

    /// H51: stanica prijme spojenie a nikdy neodpovie (otváranie by čakalo až 30 s) – port.
    fn mlciaca_stanica() -> u16 {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let mut drzane = Vec::new();
            for s in l.incoming().flatten() {
                drzane.push(s);
            }
        });
        port
    }

    /// Stanica, ktorá sa hneď neotvorí (spojenie odmietnuté – zoznam HLS sa nenačíta).
    const ODMIETNUTA: &str = "http://127.0.0.1:1/stanica.m3u8";

    /// H51 (05 RPi 400, 6. 12. 16:37:05 – DNS „Try again“, 16:36:17 – chyba dekodéra): stanica skončila chybou
    /// a ďalšia úloha nečaká → prehrávač skončí sám. Predtým spal na kanáli úloh a `STOP` Domova nečítal – po 3 s
    /// ho zabila poistka Domova; po konci prúdu bez chyby (16:39:30) nečakal nikto a Domov obnovila až poistka KLÍČA.
    #[test]
    fn stanica_s_chybou_skonci_bez_cakania_na_ulohu() {
        let (_ulohy, _prikazy, _cisla, koniec) = stanice_vo_vlakne(ODMIETNUTA);
        let (kod, riadky) =
            koniec.recv_timeout(Duration::from_secs(20)).expect("prehrávač po chybe stanice skončil sám");
        assert_eq!(kod, 1);
        assert_eq!(riadky.len(), 3, "{riadky:?}");
        // H51b: znamenie otvárania pre poistku KLÍČA pred každou stanicou
        assert_eq!(riadky[0], "FILM_OTVARA najviac_s=30");
        assert!(riadky[1].starts_with("FILM_CHYBA prúd: "), "{riadky:?}");
        assert!(riadky[2].starts_with("FILM_VYSLEDOK ") && riadky[2].ends_with(" stav=chyba"), "{riadky:?}");
    }

    /// H51: `STOP` počas otvárania stanice (DNS, prvé bajty) ukončí prehrávač do 1 s – bez `FILM_CHYBA` (Domov by
    /// ju bral ako chybu stanice).
    #[test]
    fn stop_prerusi_otvaranie_stanice() {
        let port = mlciaca_stanica();
        let (_ulohy, prikazy, _cisla, koniec) =
            stanice_vo_vlakne(&format!("http://127.0.0.1:{port}/zivo.m3u8"));
        std::thread::sleep(Duration::from_millis(300));
        assert!(koniec.try_recv().is_err(), "stanica sa ešte otvára");
        let t = Instant::now();
        prikazy.send(Prikaz::Stop).unwrap();
        let (kod, riadky) = koniec.recv_timeout(Duration::from_secs(5)).expect("Stop prerušil otváranie");
        assert!(t.elapsed() < Duration::from_secs(1), "Stop → koniec {:?}", t.elapsed());
        assert_eq!(kod, 0);
        assert_eq!(riadky.len(), 2, "{riadky:?}");
        assert!(riadky[0].starts_with("FILM_OTVARA "), "{riadky:?}");
        assert!(riadky[1].starts_with("FILM_VYSLEDOK ") && riadky[1].ends_with(" stav=ok"), "{riadky:?}");
    }

    /// H51: prepnutie stanice (CH+) počas otvárania – prvá skončí bez `FILM_CHYBA`, hrá sa ďalšia; keď aj tá zlyhá
    /// a ďalšia úloha nečaká, prehrávač skončí.
    #[test]
    fn dalsia_stanica_prerusi_otvaranie() {
        let port = mlciaca_stanica();
        let (ulohy, _prikazy, _cisla, koniec) = stanice_vo_vlakne(&format!("http://127.0.0.1:{port}/a.m3u8"));
        std::thread::sleep(Duration::from_millis(300));
        ulohy.send(lyra_prud::UlohaPrudu::nova(ODMIETNUTA, Vec::new())).unwrap();
        let (kod, riadky) = koniec.recv_timeout(Duration::from_secs(20)).expect("prehrávač skončil");
        assert_eq!(kod, 1);
        assert_eq!(riadky.len(), 5, "{riadky:?}");
        assert!(riadky[0].starts_with("FILM_OTVARA "), "{riadky:?}");
        assert!(riadky[1].starts_with("FILM_VYSLEDOK ") && riadky[1].ends_with(" stav=ok"), "{riadky:?}");
        // H51b: po konci prvej stanice (prepnutie) znamenie otvárania ďalšej – poistka KLÍČA počká až 35 s
        assert!(riadky[2].starts_with("FILM_OTVARA "), "{riadky:?}");
        assert!(riadky[3].starts_with("FILM_CHYBA prúd: "), "{riadky:?}");
        assert!(riadky[4].ends_with(" stav=chyba"), "{riadky:?}");
    }
}

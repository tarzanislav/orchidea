//! **H301 – robot používateľ (syntetický používateľ)** – nápad vlastníka 16. 12. 2026 23:27: malý samostatný proces
//! `klic --robot` v krabičke používa Domov celý deň ako človek – hlavne server médií S3: Domov → S3 →
//! plagát → detail → film 20–60 min (pauza, posun, prepnutie zvukovej stopy, zastavenie), chvíľa v Domove, ďalší
//! film. Účel: presné údaje o teple a stabilite bez človeka pri TV (pre malé modely AI), bez kreditov.
//!
//! **Dohody s vlastníkom (16.–17. 12. 2026):**
//! - zapína sa **len** riadkom `robot=ano` v SKLENIK.TXT (v obraze predvolene vypnutý); robot **nič nikam neposiela**
//!   – len riadky `ROBOT …` do denníka krabičky (a zberaču, ako každý riadok denníka);
//! - beží ako samostatný proces, spúšťa a stráži ho KLÍČ ([`RiadenieRobota`]); pád robota nič iné nepokazí – KLÍČ ho
//!   po chvíli spustí znova (1, 2, 4 … najviac 15 min);
//! - klávesy idú **tou istou cestou ako ovládač televízora**: robot napíše `KLUC <meno>`, KLÍČ ich pošle Domovu ako
//!   riadok `CEC <kód>` (`RiadenieTv::tlacidlo_cec` – presne ako tlačidlo ovládača TV cez HDMI CEC); Domov ani
//!   prehrávač nepoznajú rozdiel. Žiadne uinput;
//! - **ustúpi človeku**: po každom skutočnom stlačení (ovládač, klávesnica, CEC) KLÍČ 30 min nepustí ani jeden kláves
//!   robota ([`PAUZA_PO_CLOVEKU`]); film, ktorý človek nechal bežať, robot nezastaví;
//! - **strážca tepla má prednosť**: v núdzi pod stropom robot film zastaví a čaká (potom ešte 10 min chladnutia);
//! - **nočný pokus 01:30–05:30** (H284): robot medzi **01:00 a 05:30** nič nestláča – pokus potrebuje 30 min
//!   nečinnosti pred začiatkom; film naplánuje tak, aby skončil do 00:55;
//! - na reálnom TV len po dohode s vlastníkom – to rieši koordinátor (vypnutím riadku), robot sám nič nezisťuje;
//! - **výpadok S3** (aktualizácia, reštart servera): robot ho pozná z riadkov S3 (`zlyhala`, `chyba` so sieťou),
//!   S3 zatvorí, čaká v Domove a skúša znova po 1, 2, 5, 15 min a potom každých 15 min; po návrate riadok
//!   `ROBOT s3_nedostupne od=HH:MM do=HH:MM pokusov=N`. Plagáty berie z domova S3 (prvé rady – pamäť plagátov
//!   na karte), do knižnice ani hľadania nechodí.
//!
//! **Ako robot vie, kde je** (cesty v ponuke z nášho kódu – `tv/src/domov.rs`, `tv/src/s3/domov.rs`, `detail.rs`,
//! `osd.rs`, `tv_obrazovka.rs`): KLÍČ mu posiela riadky Domova, ktoré už dnes idú do denníka ([`riadok_pre_robota`]):
//! `TV S3: otvorenie …` (S3 otvorené), `S3: detail z pamäte …` (detail), `S3: prehrať – žiadam plán`,
//! `PREHRAVANIE 1/0` (film), `FILM_OSD … po=…` (zameranie OSD prehrávača – H194), `TV S3: zatvorené` (H301) a riadok
//! H70 `TV Domov: kláves … na <prvok> – bez pohybu` (zameranie Domova – sonda: kláves Späť, ktorý na Domove nič
//! nerobí a inde vráti o úroveň). Pevné body ponuky: po štarte Domova, po
//! zatvorení S3 a po prebudení zo šetriča je zameraná dlaždica S3 (H236); v detaile je prvé tlačidlo Prehrať.
//! Id ani názvy filmov sa do riadkov nedostanú (S3 ich do denníka nepíše) – robot hlási len polohu plagátu (`volba=r1s3`).

use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Po poslednom skutočnom stlačení človeka robot toľko nestláča nič.
pub const PAUZA_PO_CLOVEKU: Duration = Duration::from_secs(30 * 60);
/// Tiché okno robota (minúty miestneho dňa): 01:00–05:30 – nočný pokus H284 (01:30–05:30) chce 30 min nečinnosti.
pub const NOC_OD_MIN: u32 = 60;
pub const NOC_DO_MIN: u32 = 5 * 60 + 30;
/// Film musí skončiť aspoň toľko minút pred tichým oknom.
const REZERVA_PRED_NOCOU_MIN: u32 = 5;
/// Najkratší a najdlhší film (min).
const FILM_OD_MIN: u32 = 20;
const FILM_DO_MIN: u32 = 60;
/// Chvíľa v Domove medzi filmami (min).
const DOMOV_OD_MIN: u32 = 2;
const DOMOV_DO_MIN: u32 = 10;
/// Odstup klávesov pri pohybe v ponuke (ako rýchly človek; KLÍČ ich doručí v kroku slučky – najviac 4 s).
const ODSTUP_KLAVESOV_MS: u64 = 1500;
/// Lehota odozvy Domova na kláves robota (riadok H70, `FILM_OSD`, zatvorenie S3): kláves aj riadok idú cez krok
/// hlavnej slučky KLÍČA (v pokoji po 4 s) – tam a späť najviac ~8 s.
const LEHOTA_ODOZVY_MS: u64 = 15_000;
/// Opakovanie pri výpadku S3 (min): 1, 2, 5, 15, potom každých 15.
const OPAKOVANIE_VYPADKU_MIN: [u64; 4] = [1, 2, 5, 15];
/// Po toľkých zlyhaniach za sebou (bez filmu) dlhá pauza.
const NAJVIAC_ZLYHANI: u32 = 5;
/// Po núdzi strážcu tepla ešte toľko chladnutia.
const CHLADNUTIE_PO_NUDZI_MIN: u64 = 10;
/// Riadok `ROBOT stav` raz za toľko minút.
const STAV_KAZDYCH_MIN: u64 = 30;

/// Kláves robota (podmnožina tlačidiel ovládača TV – kódy CEC podľa HDMI 1.4b, tabuľka 27).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kluc {
    Ok,
    Hore,
    Dole,
    Vlavo,
    Vpravo,
    Spat,
    Domov,
    Stop,
}

impl Kluc {
    const VSETKY: [Kluc; 8] =
        [Kluc::Ok, Kluc::Hore, Kluc::Dole, Kluc::Vlavo, Kluc::Vpravo, Kluc::Spat, Kluc::Domov, Kluc::Stop];

    pub fn meno(self) -> &'static str {
        match self {
            Kluc::Ok => "ok",
            Kluc::Hore => "hore",
            Kluc::Dole => "dole",
            Kluc::Vlavo => "vlavo",
            Kluc::Vpravo => "vpravo",
            Kluc::Spat => "spat",
            Kluc::Domov => "domov",
            Kluc::Stop => "stop",
        }
    }

    pub fn z_mena(t: &str) -> Option<Kluc> {
        Kluc::VSETKY.into_iter().find(|k| k.meno() == t.trim())
    }

    /// Kód CEC `<User Control Pressed>` – ten istý, aký pošle ovládač televízora (`ovladac::z_cec`).
    pub fn kod_cec(self) -> u8 {
        match self {
            Kluc::Ok => 0x00,
            Kluc::Hore => 0x01,
            Kluc::Dole => 0x02,
            Kluc::Vlavo => 0x03,
            Kluc::Vpravo => 0x04,
            Kluc::Domov => 0x09,
            Kluc::Spat => 0x0D,
            Kluc::Stop => 0x45,
        }
    }

    /// Kláves, ktorý KLÍČ pustí aj pri núdzi tepla, v noci a pred reštartom do novej verzie (koniec filmu).
    pub fn zastavuje(self) -> bool {
        matches!(self, Kluc::Stop | Kluc::Domov)
    }
}

// ------------------------------------------------------------------ riadky Domova → signály

/// Riadok Domova, ktorý KLÍČ pošle robotovi (to isté, čo ide do denníka; nič navyše).
pub fn riadok_pre_robota(r: &str) -> bool {
    let t = r.trim();
    t == "PREHRAVANIE 1"
        || t == "PREHRAVANIE 0"
        || t.contains("S3:")
        || t.contains("FILM_OSD ")
        || (t.contains("Domov: kláves ") && t.contains("bez pohybu"))
}

/// Značka nového procesu Domova (KLÍČ ju vloží medzi riadky Domova).
pub const DOMOV_START: &str = "DOMOV_START";

/// Čo robot z riadku Domova vyčíta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signal {
    Prehrava(bool),
    S3Otvorene,
    S3Zatvorene,
    Detail,
    ZiadaPlan,
    /// chyba S3; `vypadok` = sieť alebo server (S3 nedostupné)
    Chyba {
        vypadok: bool,
    },
    /// OK v detaile trafilo označenie (Pozreté a pod.) namiesto Prehrať
    Oznacene,
    /// S3 nemá zadaný server alebo tokeny – robot nemá čo robiť
    S3Nenastavene,
    /// zameranie OSD prehrávača po klávese (`FILM_OSD … po=…`)
    Osd(String),
    /// zameraný prvok Domova (riadok H70)
    Zameranie(String),
    DomovStart,
}

/// Chyba S3 zo siete alebo servera (výpadok S3), nie chyba titulu.
fn sietova(t: &str) -> bool {
    [
        "sieť",
        "čas vypršal",
        "odmietnut",
        "DNS",
        "TLS",
        "server 50",
        "neodpoved",
        "prerušen",
        "spojeni",
        "server nedostup",
    ]
    .iter()
    .any(|z| t.contains(z))
}

pub fn signal(r: &str) -> Option<Signal> {
    let t = r.trim();
    if t == DOMOV_START {
        return Some(Signal::DomovStart);
    }
    if t == "PREHRAVANIE 1" {
        return Some(Signal::Prehrava(true));
    }
    if t == "PREHRAVANIE 0" {
        return Some(Signal::Prehrava(false));
    }
    if let Some(po) = t.split_once("FILM_OSD ").and_then(|(_, z)| z.split(" po=").nth(1)) {
        return Some(Signal::Osd(po.split_whitespace().next().unwrap_or("").to_string()));
    }
    if t.contains("Domov: kláves ") && t.contains("bez pohybu") {
        let prvok = t.split_once(" na ").map(|(_, z)| z.split(" – ").next().unwrap_or(z).trim().to_string());
        return prvok.map(Signal::Zameranie);
    }
    if !t.contains("S3:") {
        return None;
    }
    if t.contains("S3: server nie je zadaný") || t.contains("S3: karta s tokenmi nedostupná") {
        return Some(Signal::S3Nenastavene);
    }
    if t.contains("S3: označ") {
        return Some(Signal::Oznacene);
    }
    if t.contains("zlyhal") || t.contains("– chyba") || t.contains("- chyba") {
        // „detail vopred“ beží na pozadí (nič nečaká) – nie je to chyba kroku robota
        if t.contains("S3: detail vopred") {
            return None;
        }
        return Some(Signal::Chyba { vypadok: sietova(t) });
    }
    if t.contains("S3: zatvorené") {
        return Some(Signal::S3Zatvorene);
    }
    if t.contains("TV S3: otvorenie ") || t.ends_with("S3: otvorené") {
        return Some(Signal::S3Otvorene);
    }
    if t.contains("S3: detail z pamäte") {
        return Some(Signal::Detail);
    }
    if t.contains("S3: prehrať") && t.contains("žiadam plán") {
        return Some(Signal::ZiadaPlan);
    }
    None
}

// ------------------------------------------------------------------ stav od KLÍČA

/// Riadok `STAV` od KLÍČA: smie stláčať, prečo nie, teplota, film, obraz zapnutý, miestny čas (minúta dňa).
#[derive(Debug, Clone, PartialEq)]
pub struct Stav {
    pub smie: bool,
    pub dovod: String,
    pub teplota: Option<f64>,
    pub film: bool,
    pub obraz: bool,
    pub minuta_dna: Option<u32>,
}

impl Default for Stav {
    fn default() -> Stav {
        Stav { smie: false, dovod: "start".into(), teplota: None, film: false, obraz: true, minuta_dna: None }
    }
}

impl Stav {
    pub fn riadok(&self) -> String {
        format!(
            "STAV smie={} dovod={} t={} film={} obraz={} cas={}",
            u8::from(self.smie),
            self.dovod,
            self.teplota.map_or("-".into(), |t| format!("{t:.1}")),
            u8::from(self.film),
            u8::from(self.obraz),
            self.minuta_dna.map_or("-".into(), |m| m.to_string())
        )
    }

    pub fn z_riadku(r: &str) -> Option<Stav> {
        let mut c = r.split_whitespace();
        if c.next()? != "STAV" {
            return None;
        }
        let mut s = Stav::default();
        for p in c {
            let (k, v) = p.split_once('=')?;
            match k {
                "smie" => s.smie = v == "1",
                "dovod" => s.dovod = v.to_string(),
                "t" => s.teplota = v.parse().ok(),
                "film" => s.film = v == "1",
                "obraz" => s.obraz = v == "1",
                "cas" => s.minuta_dna = v.parse().ok().filter(|m| *m < 1440),
                _ => {}
            }
        }
        Some(s)
    }
}

/// Minúta dňa je v tichom okne robota (01:00–05:30).
pub fn je_noc(minuta_dna: u32) -> bool {
    (NOC_OD_MIN..NOC_DO_MIN).contains(&minuta_dna)
}

/// Minút do tichého okna (01:00).
fn do_noci(minuta_dna: u32) -> u32 {
    (NOC_OD_MIN + 1440 - minuta_dna) % 1440
}

fn hhmm(m: Option<u32>) -> String {
    m.map_or("-".into(), |m| format!("{:02}:{:02}", m / 60, m % 60))
}

// ------------------------------------------------------------------ robot (čistá logika, čas v ms)

/// Náhodné čísla xorshift64* (Vigna 2016) – len na výber plagátu a časov, nič tajné.
#[derive(Debug, Clone)]
struct Nahoda(u64);

impl Nahoda {
    fn nova(semienko: u64) -> Nahoda {
        Nahoda(semienko | 1)
    }
    fn dalsie(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// celé číslo z [od, do]
    fn medzi(&mut self, od: u64, do_: u64) -> u64 {
        od + self.dalsie() % (do_.saturating_sub(od) + 1)
    }
}

/// Úkon počas filmu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ukon {
    Pauza,
    Pokracuj,
    PosunVpred,
    PosunVzad,
    Zvuk,
    Stop,
}

impl Ukon {
    fn meno(self) -> &'static str {
        match self {
            Ukon::Pauza => "pauza",
            Ukon::Pokracuj => "pokracuj",
            Ukon::PosunVpred => "posun_vpred",
            Ukon::PosunVzad => "posun_vzad",
            Ukon::Zvuk => "zvuk",
            Ukon::Stop => "stop",
        }
    }
}

/// Prepínanie zvukovej stopy v OSD prehrávača S3 (`tv/src/s3/osd.rs`): ▼ = pás tlačidiel (Prehrať/Pauza),
/// ▶ až po Zvuk, OK = zoznam stôp, ▼ (inak ▲) = iná stopa, OK = vybrať, Späť = skryť OSD.
#[derive(Debug, Clone, PartialEq, Eq)]
enum KrokZvuku {
    /// poslané ▼ – čaká na pás tlačidiel
    Pas,
    /// ▶ k tlačidlu Zvuk (počet stlačení)
    KZvuku(u8),
    /// OK na Zvuk – čaká na zoznam stôp
    Zoznam,
    /// iná stopa (▼, potom ▲); riadok pred pohybom
    Ina { riadok: String, hore: bool },
    /// OK na inej stope – čaká na návrat do pása
    Vyber,
}

/// Beh filmu.
#[derive(Debug, Clone, PartialEq)]
struct Film {
    volba: String,
    zaciatok: u64,
    plan_min: u32,
    ukony: VecDeque<(u64, Ukon)>,
    teploty: Vec<f64>,
    zvuk: Option<(KrokZvuku, u64)>,
    /// posledné zameranie OSD (`FILM_OSD po=`)
    osd: Option<String>,
}

impl Film {
    fn riadok_vysledku(&self, vysledok: &str, teraz: u64) -> String {
        let min = (teraz.saturating_sub(self.zaciatok)) as f64 / 60_000.0;
        let t = |x: Option<f64>| x.map_or("-".into(), |t| format!("{t:.1}"));
        let n = self.teploty.len();
        let (lo, hi) = self.teploty.iter().fold((None::<f64>, None::<f64>), |(a, b), &t| {
            (Some(a.map_or(t, |a| a.min(t))), Some(b.map_or(t, |b| b.max(t))))
        });
        let avg = (n > 0).then(|| self.teploty.iter().sum::<f64>() / n as f64);
        format!(
            "ROBOT film vysledok={vysledok} volba={} plan_min={} min={min:.1} t_min={} t_avg={} t_max={}",
            self.volba,
            self.plan_min,
            t(lo),
            t(avg),
            t(hi)
        )
    }
}

/// Fáza robota.
#[derive(Debug, Clone, PartialEq)]
enum Faza {
    /// čaká do `do_ms` (chvíľa v Domove, opakovanie, chladnutie); potom `potom`
    Pauza {
        do_ms: u64,
        potom: Potom,
    },
    /// zisťuje polohu v ponuke (po štarte, po človeku, po chybe)
    Hlada {
        krok: Hladanie,
        od: u64,
        pokus: u8,
    },
    /// človek nechal bežať film – robot ho nezastaví, čaká na koniec
    CudziFilm,
    /// na Domove so zameraním na dlaždici S3 (overené alebo pevný bod H236)
    Pripraveny,
    /// poslané OK na dlaždicu S3
    OtvaraS3 {
        od: u64,
    },
    /// pohyb po plagátoch domova S3 (klávesy čakajú), potom OK
    Vybera {
        klavesy: VecDeque<Kluc>,
        dalsi: u64,
        volba: String,
    },
    /// OK na plagáte – čaká na detail
    OtvaraDetail {
        od: u64,
        volba: String,
    },
    /// detail otvorený – „číta“ ho do `do_ms`, potom OK na Prehrať
    Cita {
        do_ms: u64,
        volba: String,
    },
    /// OK na Prehrať – čaká na film
    Spusta {
        od: u64,
        volba: String,
        plan: bool,
    },
    Film(Box<Film>),
    /// film skončil sám (`PREHRAVANIE 0`) – o chvíľu sa ukáže, či nejde ďalší diel
    PoFilme {
        od: u64,
        film: Box<Film>,
    },
    /// poslané Stop – čaká na koniec filmu
    Konci {
        od: u64,
        film: Box<Film>,
        vysledok: &'static str,
    },
    /// poslané Domov v S3 – čaká na zatvorenie S3
    ZatvaraS3 {
        od: u64,
        potom: Potom,
    },
    /// KLÍČ nepúšťa klávesy (človek, núdza, noc, Domov nebeží, aktualizácia)
    Ustupil {
        dovod: String,
        od: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Potom {
    /// ďalší film (z Domova so zameraním na S3)
    Film,
    /// zistiť polohu
    Hladat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hladanie {
    /// poslané Domov (zatvorí podokno) – o 3 s sonda
    Domov,
    /// poslané Späť (sonda) – čaká na riadok H70 so zameraním
    Sonda,
    /// zameranie nie je na S3 – čaká, kým obraz zhasne (šetrič); prebudenie dá zameranie na S3 (H236)
    Zhasnutie,
    /// poslané prebudenie – o 3 s pripravený
    Prebudenie,
}

/// Výstup robota pre KLÍČ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vystup {
    Kluc(Kluc),
    Riadok(String),
}

/// Robot používateľ – čistá logika (čas v ms od štartu procesu).
#[derive(Debug)]
pub struct Robot {
    faza: Faza,
    stav: Stav,
    nahoda: Nahoda,
    vystup: Vec<Vystup>,
    zlyhani: u32,
    filmov: u32,
    /// výpadok S3: (od – miestny čas, pokusov)
    vypadok: Option<(Option<u32>, u32)>,
    posledny_stav: u64,
    /// hlásené tiché okno pred nocou (raz)
    noc_hlasena: bool,
}

impl Robot {
    pub fn novy(semienko: u64) -> Robot {
        Robot {
            faza: Faza::Ustupil { dovod: "start".into(), od: 0 },
            stav: Stav::default(),
            nahoda: Nahoda::nova(semienko),
            vystup: vec![Vystup::Riadok("ROBOT start (H301) – čakám na stav od KLÍČA".into())],
            zlyhani: 0,
            filmov: 0,
            vypadok: None,
            posledny_stav: 0,
            noc_hlasena: false,
        }
    }

    fn kluc(&mut self, k: Kluc) {
        self.vystup.push(Vystup::Kluc(k));
    }

    fn riadok(&mut self, r: String) {
        self.vystup.push(Vystup::Riadok(r));
    }

    fn krok_riadok(&mut self, krok: &str, vysledok: &str, navyse: &str) {
        let t = self.stav.teplota.map_or("-".into(), |t| format!("{t:.1}"));
        let n = if navyse.is_empty() { String::new() } else { format!(" {navyse}") };
        self.riadok(format!("ROBOT scenar=s3_film krok={krok} vysledok={vysledok}{n} t={t}"));
    }

    fn chyba(&mut self, krok: &str, dovod: &str, teraz: u64) {
        self.zlyhani += 1;
        self.riadok(format!("ROBOT chyba krok={krok} dovod={dovod} za_sebou={}", self.zlyhani));
        if self.zlyhani >= NAJVIAC_ZLYHANI {
            self.zlyhani = 0;
            self.riadok("ROBOT chyba krok=- dovod=opakovane_zlyhania – pauza 30 min".into());
            self.faza = Faza::Pauza { do_ms: teraz + 30 * 60_000, potom: Potom::Hladat };
        } else {
            self.faza = Faza::Hlada { krok: Hladanie::Domov, od: teraz, pokus: 0 };
            self.kluc(Kluc::Domov);
        }
    }

    /// Vyberie čakajúci výstup.
    pub fn vezmi(&mut self) -> Vec<Vystup> {
        std::mem::take(&mut self.vystup)
    }

    /// Kedy treba ďalší krok (ms) – proces dovtedy spí (chladný systém).
    pub fn termin(&self, teraz: u64) -> u64 {
        let za = |ms: u64| teraz + ms;
        let t = match &self.faza {
            Faza::Pauza { do_ms, .. } | Faza::Cita { do_ms, .. } => *do_ms,
            Faza::Vybera { dalsi, .. } => *dalsi,
            Faza::Film(f) => f.ukony.front().map_or(za(30_000), |(t, _)| *t).min(za(30_000)),
            Faza::Ustupil { .. } | Faza::CudziFilm | Faza::Hlada { krok: Hladanie::Zhasnutie, .. } => {
                za(30_000)
            }
            _ => za(1000),
        };
        t.max(teraz).min(self.posledny_stav + STAV_KAZDYCH_MIN * 60_000)
    }

    /// Riadok od KLÍČA (`STAV …` alebo `DOMOV <riadok Domova>`).
    pub fn vstup(&mut self, r: &str, teraz: u64) {
        if let Some(s) = Stav::z_riadku(r) {
            self.novy_stav(s, teraz);
        } else if let Some(d) = r.strip_prefix("DOMOV ")
            && let Some(sig) = signal(d)
        {
            self.signal(sig, teraz);
        }
    }

    fn novy_stav(&mut self, s: Stav, teraz: u64) {
        let bol = std::mem::replace(&mut self.stav, s);
        if let (Faza::Film(f), Some(t)) = (&mut self.faza, self.stav.teplota) {
            f.teploty.push(t);
        }
        if self.stav.smie {
            if let Faza::Ustupil { dovod, od } = &self.faza {
                let (dovod, od) = (dovod.clone(), *od);
                let min = teraz.saturating_sub(od) / 60_000;
                self.riadok(format!("ROBOT pokracuje po={dovod} min={min}"));
                self.faza = if dovod == "nudza" {
                    Faza::Pauza { do_ms: teraz + CHLADNUTIE_PO_NUDZI_MIN * 60_000, potom: Potom::Hladat }
                } else {
                    Faza::Hlada { krok: Hladanie::Sonda, od: teraz, pokus: 0 }
                };
                if let Faza::Hlada { .. } = self.faza {
                    if self.stav.film {
                        self.faza = Faza::CudziFilm;
                    } else {
                        self.kluc(Kluc::Spat);
                    }
                }
            }
            return;
        }
        // KLÍČ nepúšťa klávesy – robot ustúpi (pri núdzi, v noci a pred reštartom zastaví svoj film)
        let dovod = self.stav.dovod.clone();
        let zmena = !matches!(&self.faza, Faza::Ustupil { dovod: d, .. } if *d == dovod);
        if !zmena {
            return;
        }
        let film = match std::mem::replace(&mut self.faza, Faza::Ustupil { dovod: dovod.clone(), od: teraz })
        {
            Faza::Film(f) | Faza::PoFilme { film: f, .. } | Faza::Konci { film: f, .. } => Some(f),
            _ => None,
        };
        let zastavi = dovod != "clovek" && dovod != "domov";
        if let Some(f) = film {
            let r = f.riadok_vysledku(&format!("prerusene_{dovod}"), teraz);
            self.riadok(r);
            if zastavi && self.stav.film {
                self.kluc(Kluc::Stop);
            }
        } else if zastavi && self.stav.film && bol.smie && dovod != "noc" {
            // film robota v štarte (ešte bez PREHRAVANIE 1) – zastaviť
            self.kluc(Kluc::Stop);
        }
        if dovod != "start" {
            self.riadok(format!("ROBOT ustupil dovod={dovod}"));
        }
    }

    fn signal(&mut self, s: Signal, teraz: u64) {
        if s == Signal::DomovStart {
            // nový Domov má zameranie na S3 (H236); film (ak bol) je preč
            let f = match std::mem::replace(&mut self.faza, Faza::Pripraveny) {
                Faza::Film(f) | Faza::PoFilme { film: f, .. } | Faza::Konci { film: f, .. } => Some(f),
                Faza::Ustupil { dovod, od } => {
                    self.faza = Faza::Ustupil { dovod, od };
                    None
                }
                _ => None,
            };
            if let Some(f) = f {
                let r = f.riadok_vysledku("domov_restart", teraz);
                self.riadok(r);
            }
            if matches!(self.faza, Faza::Pripraveny) {
                self.riadok("ROBOT udalost=domov_start".into());
                self.faza = Faza::Pauza { do_ms: teraz + 10_000, potom: Potom::Film };
            }
            return;
        }
        // výpadok S3 v ktoromkoľvek kroku S3 (nie počas filmu – ten dobehne alebo skončí sám)
        if let Signal::Chyba { vypadok: true } = s
            && matches!(
                self.faza,
                Faza::OtvaraS3 { .. }
                    | Faza::Vybera { .. }
                    | Faza::OtvaraDetail { .. }
                    | Faza::Cita { .. }
                    | Faza::Spusta { .. }
            )
        {
            self.vypadok_s3(teraz);
            return;
        }
        let faza = std::mem::replace(&mut self.faza, Faza::Pripraveny);
        self.faza = match (faza, s) {
            (Faza::Hlada { krok: Hladanie::Sonda, od, pokus }, Signal::Zameranie(z)) => {
                if z.contains("MedialnyServer") {
                    self.riadok("ROBOT poloha=domov_s3".into());
                    Faza::Pripraveny
                } else if z.contains("Lyra") && pokus < 8 {
                    // poradie Domova LÝRA → server médií (H242): S3 je vpravo (len raz)
                    self.kluc(Kluc::Vpravo);
                    self.sonda(teraz, 8)
                } else {
                    let _ = od;
                    self.riadok(format!(
                        "ROBOT poloha=domov zameranie={} – čakám na zhasnutie obrazu (prebudenie = S3, H236)",
                        z.split('(').next().unwrap_or("?")
                    ));
                    Faza::Hlada { krok: Hladanie::Zhasnutie, od: teraz, pokus }
                }
            }
            (Faza::OtvaraS3 { od }, Signal::S3Otvorene) => {
                self.krok_riadok("otvor_s3", "ok", &format!("ms={}", teraz - od));
                self.navrhni_vyber(teraz)
            }
            (Faza::OtvaraS3 { .. } | Faza::Vybera { .. }, Signal::S3Nenastavene) => {
                self.riadok("ROBOT chyba krok=otvor_s3 dovod=s3_nenastavene – pauza 60 min".into());
                self.kluc(Kluc::Domov);
                Faza::Pauza { do_ms: teraz + 60 * 60_000, potom: Potom::Hladat }
            }
            (Faza::OtvaraDetail { od, volba }, Signal::Detail) => {
                self.krok_riadok("detail", "ok", &format!("ms={} volba={volba}", teraz - od));
                Faza::Cita { do_ms: teraz + self.nahoda.medzi(3_000, 8_000), volba }
            }
            (Faza::OtvaraDetail { volba, .. } | Faza::Cita { volba, .. }, Signal::Chyba { .. }) => {
                self.krok_riadok("detail", "chyba", &format!("volba={volba}"));
                self.kluc(Kluc::Domov);
                Faza::ZatvaraS3 { od: teraz, potom: Potom::Film }
            }
            (Faza::Spusta { od, volba, .. }, Signal::ZiadaPlan) => Faza::Spusta { od, volba, plan: true },
            (Faza::Spusta { od, volba, .. }, Signal::Oznacene) => {
                // OK trafilo Pozreté (titul nie je dostupný) – vrátiť späť tým istým tlačidlom
                self.kluc(Kluc::Ok);
                self.krok_riadok("prehraj", "nedostupne", &format!("volba={volba} oznacenie=vratene"));
                let _ = od;
                self.kluc(Kluc::Domov);
                Faza::ZatvaraS3 { od: teraz, potom: Potom::Film }
            }
            (Faza::Spusta { volba, .. }, Signal::Chyba { vypadok: false }) => {
                self.krok_riadok("prehraj", "chyba_titulu", &format!("volba={volba}"));
                self.kluc(Kluc::Domov);
                Faza::ZatvaraS3 { od: teraz, potom: Potom::Film }
            }
            (Faza::Spusta { od, volba, .. }, Signal::Prehrava(true)) => {
                self.krok_riadok("prehraj", "ok", &format!("ms={} volba={volba}", teraz - od));
                self.zlyhani = 0;
                if let Some((od_cas, pokusov)) = self.vypadok.take() {
                    self.riadok(format!(
                        "ROBOT s3_nedostupne od={} do={} pokusov={pokusov}",
                        hhmm(od_cas),
                        hhmm(self.stav.minuta_dna)
                    ));
                }
                Faza::Film(Box::new(self.naplanuj_film(teraz, volba)))
            }
            (Faza::Film(mut f), Signal::Osd(po)) => {
                self.zvuk_osd(&mut f, Some(po), teraz);
                Faza::Film(f)
            }
            (Faza::Film(f), Signal::Prehrava(false)) => Faza::PoFilme { od: teraz, film: f },
            (Faza::PoFilme { film, .. }, Signal::Prehrava(true)) => {
                self.krok_riadok("dalsi_diel", "ok", "");
                Faza::Film(film)
            }
            (Faza::Konci { film, vysledok, .. }, Signal::Prehrava(false)) => {
                let r = film.riadok_vysledku(vysledok, teraz);
                self.riadok(r);
                self.filmov += 1;
                self.kluc(Kluc::Domov);
                Faza::ZatvaraS3 { od: teraz, potom: Potom::Film }
            }
            (Faza::ZatvaraS3 { potom, .. }, Signal::S3Zatvorene) => self.po_zatvoreni(potom, teraz),
            (Faza::CudziFilm, Signal::Prehrava(false)) => {
                self.riadok("ROBOT cudzi_film=skoncil".into());
                self.sonda(teraz, 0)
            }
            (f, _) => f,
        };
    }

    /// Po zatvorení S3 je Domov so zameraním na S3 (H236).
    fn po_zatvoreni(&mut self, potom: Potom, teraz: u64) -> Faza {
        match potom {
            Potom::Film => {
                let min = self.nahoda.medzi(u64::from(DOMOV_OD_MIN), u64::from(DOMOV_DO_MIN));
                let do_ms = match self.vypadok {
                    Some((_, n)) => teraz + 60_000 * opakovanie_vypadku_min(n),
                    None => teraz + min * 60_000,
                };
                Faza::Pauza { do_ms, potom: Potom::Film }
            }
            Potom::Hladat => self.sonda(teraz, 0),
        }
    }

    fn vypadok_s3(&mut self, teraz: u64) {
        let (od, n) = self.vypadok.unwrap_or((self.stav.minuta_dna, 0));
        let n = n + 1;
        self.vypadok = Some((od, n));
        let dalsi = opakovanie_vypadku_min(n);
        if n == 1 {
            self.riadok(format!("ROBOT s3_nedostupne od={} do=- – čakám v Domove", hhmm(od)));
        }
        self.riadok(format!("ROBOT s3_pokus={n} vysledok=nedostupne dalsi_o_min={dalsi}"));
        self.kluc(Kluc::Domov);
        self.faza = Faza::ZatvaraS3 { od: teraz, potom: Potom::Film };
    }

    /// Klávesy výberu plagátu: hore na prvý rad, potom 0–2 rady nadol a 0–5 plagátov vpravo (prvé rady domova S3 –
    /// plagáty sú v pamäti karty; ďalej robot nechodí).
    fn navrhni_vyber(&mut self, teraz: u64) -> Faza {
        let rad = self.nahoda.medzi(0, 2) as usize;
        let stlpec = self.nahoda.medzi(0, 5) as usize;
        let mut k: VecDeque<Kluc> = VecDeque::new();
        k.extend(std::iter::repeat_n(Kluc::Hore, 4));
        k.extend(std::iter::repeat_n(Kluc::Vlavo, 8));
        k.extend(std::iter::repeat_n(Kluc::Dole, rad));
        k.extend(std::iter::repeat_n(Kluc::Vpravo, stlpec));
        Faza::Vybera { klavesy: k, dalsi: teraz + 3_000, volba: format!("r{}s{}", rad + 1, stlpec + 1) }
    }

    fn naplanuj_film(&mut self, teraz: u64, volba: String) -> Film {
        let mut dlzka = self.nahoda.medzi(u64::from(FILM_OD_MIN), u64::from(FILM_DO_MIN)) as u32;
        if let Some(m) = self.stav.minuta_dna {
            dlzka = dlzka.min(do_noci(m).saturating_sub(REZERVA_PRED_NOCOU_MIN));
        }
        let dlzka = dlzka.max(1);
        let min = |m: u64| teraz + m * 60_000;
        let mut u: Vec<(u64, Ukon)> = Vec::new();
        let d = u64::from(dlzka);
        if d >= 8 {
            let p = self.nahoda.medzi(3, (d / 3).max(3));
            u.push((min(p), Ukon::Pauza));
            u.push((min(p) + self.nahoda.medzi(60_000, 180_000), Ukon::Pokracuj));
        }
        if d >= 12 {
            u.push((min(self.nahoda.medzi(d / 3 + 1, d / 2)), Ukon::PosunVpred));
        }
        if d >= 16 {
            u.push((min(self.nahoda.medzi(d / 2 + 1, d * 2 / 3)), Ukon::Zvuk));
            u.push((min(self.nahoda.medzi(d * 2 / 3 + 1, d - 2)), Ukon::PosunVzad));
        }
        u.push((min(d), Ukon::Stop));
        u.sort_by_key(|(t, _)| *t);
        self.riadok(format!("ROBOT film zaciatok volba={volba} plan_min={dlzka} ukonov={}", u.len() - 1));
        Film {
            volba,
            zaciatok: teraz,
            plan_min: dlzka,
            ukony: u.into(),
            teploty: self.stav.teplota.into_iter().collect(),
            zvuk: None,
            osd: None,
        }
    }

    /// Krok prepínania zvuku podľa zameranía OSD (`po`) alebo lehoty (`None`).
    fn zvuk_osd(&mut self, f: &mut Film, po: Option<String>, teraz: u64) {
        if let Some(p) = &po {
            f.osd = Some(p.clone());
        }
        let Some((krok, od)) = f.zvuk.clone() else { return };
        let vypis = |r: &mut Robot, v: &str| r.krok_riadok("zvuk", v, "");
        match (krok, po.as_deref()) {
            (_, None) if teraz.saturating_sub(od) >= LEHOTA_ODOZVY_MS => {
                vypis(self, "bez_odozvy");
                self.kluc(Kluc::Spat);
                self.kluc(Kluc::Spat);
                f.zvuk = None;
            }
            (_, None) => {}
            (KrokZvuku::Pas, Some(p)) | (KrokZvuku::KZvuku(_), Some(p)) if p == "tlacidla:zvuk" => {
                self.kluc(Kluc::Ok);
                f.zvuk = Some((KrokZvuku::Zoznam, teraz));
            }
            (KrokZvuku::Pas, Some(p)) if p.starts_with("tlacidla:") => {
                self.kluc(Kluc::Vpravo);
                f.zvuk = Some((KrokZvuku::KZvuku(1), teraz));
            }
            (KrokZvuku::KZvuku(n), Some(p)) if p.starts_with("tlacidla:") && n < 6 => {
                self.kluc(Kluc::Vpravo);
                f.zvuk = Some((KrokZvuku::KZvuku(n + 1), teraz));
            }
            (KrokZvuku::Zoznam, Some(p)) if p.starts_with("zvuk:") => {
                self.kluc(Kluc::Dole);
                f.zvuk = Some((KrokZvuku::Ina { riadok: p.to_string(), hore: false }, teraz));
            }
            (KrokZvuku::Ina { riadok, hore }, Some(p)) if p.starts_with("zvuk:") => {
                if p != riadok {
                    self.kluc(Kluc::Ok);
                    f.zvuk = Some((KrokZvuku::Vyber, teraz));
                } else if !hore {
                    self.kluc(Kluc::Hore);
                    f.zvuk = Some((KrokZvuku::Ina { riadok, hore: true }, teraz));
                } else {
                    vypis(self, "jedna_stopa");
                    self.kluc(Kluc::Spat);
                    self.kluc(Kluc::Spat);
                    f.zvuk = None;
                }
            }
            (KrokZvuku::Vyber, Some(p)) if p.starts_with("tlacidla:") => {
                vypis(self, "prepnute");
                self.kluc(Kluc::Spat);
                f.zvuk = None;
            }
            (k, Some(p)) => {
                // nečakané zameranie (napr. pás bez tlačidla Zvuk) – skryť OSD
                let v = if matches!(k, KrokZvuku::KZvuku(_)) { "bez_tlacidla" } else { "necakane" };
                let _ = p;
                vypis(self, v);
                self.kluc(Kluc::Spat);
                self.kluc(Kluc::Spat);
                f.zvuk = None;
            }
        }
    }

    /// Krok podľa času (lehoty, plán filmu, pauzy).
    pub fn tik(&mut self, teraz: u64) {
        if teraz >= self.posledny_stav + STAV_KAZDYCH_MIN * 60_000 || self.posledny_stav == 0 {
            self.posledny_stav = teraz.max(1);
            let t = self.stav.teplota.map_or("-".into(), |t| format!("{t:.1}"));
            let faza = format!("{:?}", self.faza);
            let faza = faza.split([' ', '(', '{']).next().unwrap_or("?").to_string();
            self.riadok(format!("ROBOT stav faza={faza} filmov={} t={t}", self.filmov));
        }
        let faza = std::mem::replace(&mut self.faza, Faza::Pripraveny);
        self.faza = match faza {
            // film človeka skončil (riadok PREHRAVANIE 0 mohol prísť skôr, než robot dostal slovo)
            Faza::CudziFilm if !self.stav.film && self.stav.smie => self.sonda(teraz, 0),
            Faza::Ustupil { .. } | Faza::CudziFilm => faza,
            Faza::Pauza { do_ms, potom } if teraz < do_ms => Faza::Pauza { do_ms, potom },
            Faza::Pauza { potom: Potom::Film, .. } => Faza::Pripraveny,
            Faza::Pauza { potom: Potom::Hladat, .. } => {
                if self.stav.film {
                    Faza::CudziFilm
                } else {
                    self.sonda(teraz, 0)
                }
            }
            Faza::Hlada { krok: Hladanie::Domov, od, pokus } if teraz >= od + 3_000 => {
                self.sonda(teraz, pokus)
            }
            Faza::Hlada { krok: Hladanie::Sonda, od, pokus } if teraz >= od + LEHOTA_ODOZVY_MS => {
                // bez riadku H70 – Domov nebol navrchu (Späť vrátilo o úroveň: detail → S3 → Domov) alebo obraz
                // spal (prvé tlačidlo len prebudí); znova Späť, potom raz Domov
                if pokus < 3 {
                    self.sonda(teraz, pokus + 1)
                } else if pokus == 3 {
                    self.kluc(Kluc::Domov);
                    Faza::Hlada { krok: Hladanie::Domov, od: teraz, pokus: pokus + 1 }
                } else {
                    self.riadok("ROBOT poloha=neznama – čakám na zhasnutie obrazu".into());
                    Faza::Hlada { krok: Hladanie::Zhasnutie, od: teraz, pokus }
                }
            }
            Faza::Hlada { krok: Hladanie::Zhasnutie, od, pokus } => {
                if !self.stav.obraz {
                    self.kluc(Kluc::Spat);
                    Faza::Hlada { krok: Hladanie::Prebudenie, od: teraz, pokus }
                } else if teraz >= od + 60 * 60_000 {
                    self.riadok(
                        "ROBOT chyba krok=hladanie dovod=obraz_nezhasol_60_min – pauza 30 min".into(),
                    );
                    Faza::Pauza { do_ms: teraz + 30 * 60_000, potom: Potom::Hladat }
                } else {
                    Faza::Hlada { krok: Hladanie::Zhasnutie, od, pokus }
                }
            }
            Faza::Hlada { krok: Hladanie::Prebudenie, od, .. } if teraz >= od + 5_000 => Faza::Pripraveny,
            Faza::Hlada { .. } => faza,
            Faza::Pripraveny => self.zacni_film(teraz),
            Faza::OtvaraS3 { od } if teraz >= od + 15_000 => {
                self.chyba("otvor_s3", "bez_odozvy", teraz);
                return;
            }
            Faza::Vybera { mut klavesy, dalsi, volba } if teraz >= dalsi => match klavesy.pop_front() {
                Some(k) => {
                    self.kluc(k);
                    Faza::Vybera { klavesy, dalsi: teraz + ODSTUP_KLAVESOV_MS, volba }
                }
                None => {
                    self.kluc(Kluc::Ok);
                    Faza::OtvaraDetail { od: teraz, volba }
                }
            },
            Faza::OtvaraDetail { od, volba } if teraz >= od + 15_000 => {
                // napr. karta „Zobraziť všetko“ (mriežka) – S3 zavrieť a skúsiť iný plagát
                self.krok_riadok("detail", "bez_odozvy", &format!("volba={volba}"));
                self.zlyhani += 1;
                self.kluc(Kluc::Domov);
                Faza::ZatvaraS3 { od: teraz, potom: Potom::Film }
            }
            Faza::Cita { do_ms, volba } if teraz >= do_ms => {
                self.kluc(Kluc::Ok);
                Faza::Spusta { od: teraz, volba, plan: false }
            }
            Faza::Spusta { od, volba, plan }
                if teraz >= od + if plan { 60_000 } else { LEHOTA_ODOZVY_MS } =>
            {
                self.krok_riadok(
                    "prehraj",
                    "bez_odozvy",
                    &format!("volba={volba} plan={}", if plan { "ano" } else { "nie" }),
                );
                self.zlyhani += 1;
                self.kluc(Kluc::Domov);
                Faza::ZatvaraS3 { od: teraz, potom: Potom::Film }
            }
            Faza::Film(mut f) => {
                self.zvuk_osd(&mut f, None, teraz);
                if f.zvuk.is_none()
                    && let Some(&(t, u)) = f.ukony.front()
                    && teraz >= t
                {
                    f.ukony.pop_front();
                    if u == Ukon::Stop {
                        self.kluc(Kluc::Stop);
                        return self.nastav(Faza::Konci { od: teraz, film: f, vysledok: "ok" });
                    }
                    self.ukon(&mut f, u, teraz);
                }
                Faza::Film(f)
            }
            Faza::PoFilme { od, film } if teraz >= od + 10_000 => {
                if self.stav.film {
                    Faza::Film(film)
                } else {
                    let r = film.riadok_vysledku("koniec_sam", teraz);
                    self.riadok(r);
                    self.filmov += 1;
                    self.kluc(Kluc::Domov);
                    Faza::ZatvaraS3 { od: teraz, potom: Potom::Film }
                }
            }
            Faza::Konci { od, film, .. } if teraz >= od + 20_000 => {
                let r = film.riadok_vysledku("chyba_stop", teraz);
                self.riadok(r);
                self.chyba("stop", "bez_odozvy", teraz);
                return;
            }
            Faza::ZatvaraS3 { od, .. } if teraz >= od + LEHOTA_ODOZVY_MS => {
                // S3 už bolo zatvorené (alebo riadok neprišiel) – poloha neistá
                self.sonda(teraz, 0)
            }
            f => f,
        };
    }

    /// Sonda polohy: Späť – na Domove nič nerobí, len vypíše riadok H70 so zameraným prvkom; inde vráti o úroveň
    /// (detail → domov S3 → Domov so zameraním na S3, H236); pri spiacom obraze ho len prebudí.
    fn sonda(&mut self, teraz: u64, pokus: u8) -> Faza {
        self.kluc(Kluc::Spat);
        Faza::Hlada { krok: Hladanie::Sonda, od: teraz, pokus }
    }

    fn nastav(&mut self, f: Faza) {
        self.faza = f;
    }

    fn ukon(&mut self, f: &mut Film, u: Ukon, teraz: u64) {
        match u {
            Ukon::Pauza | Ukon::Pokracuj => self.kluc(Kluc::Ok),
            Ukon::PosunVpred => {
                for _ in 0..3 {
                    self.kluc(Kluc::Vpravo);
                }
            }
            Ukon::PosunVzad => {
                for _ in 0..2 {
                    self.kluc(Kluc::Vlavo);
                }
            }
            Ukon::Zvuk => {
                self.kluc(Kluc::Dole);
                f.zvuk = Some((KrokZvuku::Pas, teraz));
                return;
            }
            Ukon::Stop => self.kluc(Kluc::Stop),
        }
        self.krok_riadok(u.meno(), "ok", "");
    }

    /// Z Domova (zameranie na S3) ďalší film – ak to čas dovolí.
    fn zacni_film(&mut self, teraz: u64) -> Faza {
        if let Some(m) = self.stav.minuta_dna
            && do_noci(m) < FILM_OD_MIN.min(15) + REZERVA_PRED_NOCOU_MIN
        {
            if !self.noc_hlasena {
                self.noc_hlasena = true;
                self.riadok(format!(
                    "ROBOT noc – nový film už nie (o {} min tiché okno 01:00–05:30)",
                    do_noci(m)
                ));
            }
            return Faza::Pauza { do_ms: teraz + 5 * 60_000, potom: Potom::Film };
        }
        self.noc_hlasena = false;
        if !self.stav.obraz {
            // obraz spí – prvé tlačidlo ho len prebudí (zameranie na S3, H236)
            self.kluc(Kluc::Spat);
            return Faza::Hlada { krok: Hladanie::Prebudenie, od: teraz, pokus: 0 };
        }
        if self.vypadok.is_some() {
            let n = self.vypadok.map_or(0, |v| v.1);
            self.riadok(format!("ROBOT s3_skusam pokus={}", n + 1));
        }
        self.kluc(Kluc::Ok);
        Faza::OtvaraS3 { od: teraz }
    }
}

fn opakovanie_vypadku_min(pokus: u32) -> u64 {
    OPAKOVANIE_VYPADKU_MIN.get(pokus.saturating_sub(1) as usize).copied().unwrap_or(15)
}

// ------------------------------------------------------------------ proces `klic --robot`

/// `klic --robot` – riadky od KLÍČA na štandardnom vstupe, klávesy a riadky `ROBOT` na výstupe. Koniec vstupu =
/// koniec robota.
pub fn prikaz() -> i32 {
    let (tx, rx) = mpsc::channel::<String>();
    let _ = std::thread::Builder::new().name("robot-vstup".into()).spawn(move || {
        for r in std::io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(r).is_err() {
                return;
            }
        }
    });
    let start = Instant::now();
    let semienko =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64)
            ^ u64::from(std::process::id());
    let mut robot = Robot::novy(semienko);
    let mut out = std::io::stdout().lock();
    loop {
        let teraz = start.elapsed().as_millis() as u64;
        robot.tik(teraz);
        for v in robot.vezmi() {
            let r = match v {
                Vystup::Kluc(k) => format!("KLUC {}", k.meno()),
                Vystup::Riadok(r) => r,
            };
            if writeln!(out, "{r}").and_then(|()| out.flush()).is_err() {
                return 0;
            }
        }
        let teraz = start.elapsed().as_millis() as u64;
        let cakat = robot.termin(teraz).saturating_sub(teraz).clamp(50, 30_000);
        match rx.recv_timeout(Duration::from_millis(cakat)) {
            Ok(r) => {
                robot.vstup(&r, start.elapsed().as_millis() as u64);
                // ďalšie čakajúce riadky naraz
                while let Ok(r) = rx.try_recv() {
                    robot.vstup(&r, start.elapsed().as_millis() as u64);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return 0,
        }
    }
}

// ------------------------------------------------------------------ strana KLÍČA

/// Stav KLÍČA pre bránu robota.
#[derive(Debug, Clone, Copy)]
pub struct StavKlica {
    /// Domov beží a má obrazovku (nie hybrid, meranie, obnova)
    pub domov_bezi: bool,
    pub film: bool,
    pub obraz_zapnuty: bool,
    /// núdza strážcu tepla pod stropom
    pub nudza: bool,
    pub teplota: Option<f64>,
    /// miestny čas (s od 1970, SEČ/SELČ) – len s hodinami zo siete
    pub miestne_s: Option<i64>,
    /// pripravená nová verzia čaká na nečinnosť (reštart)
    pub aktualizacia: bool,
}

/// Brána klávesov robota: (smie, dôvod, smie aspoň zastaviť film).
pub fn brana(s: &StavKlica, od_cloveka: Option<Duration>) -> (bool, &'static str, bool) {
    if !s.domov_bezi {
        return (false, "domov", false);
    }
    if od_cloveka.is_some_and(|d| d < PAUZA_PO_CLOVEKU) {
        return (false, "clovek", false);
    }
    if s.nudza {
        return (false, "nudza", true);
    }
    if s.miestne_s.is_some_and(|m| je_noc((m.rem_euclid(86_400) / 60) as u32)) {
        return (false, "noc", true);
    }
    if s.aktualizacia {
        return (false, "aktualizacia", true);
    }
    (true, "-", true)
}

/// Bežiaci proces robota.
#[derive(Debug)]
struct Proces {
    dieta: std::process::Child,
    vstup: std::process::ChildStdin,
    riadky: mpsc::Receiver<String>,
}

/// Výsledok kroku pre hlavnú slučku KLÍČA.
#[derive(Debug, Default)]
pub struct KrokRobota {
    /// kódy CEC pre Domov (pustené bránou)
    pub cec: Vec<u8>,
    /// riadky do denníka (a zberaču)
    pub riadky: Vec<String>,
}

/// KLÍČ: spúšťa a stráži proces robota, posiela mu stav a riadky Domova, púšťa jeho klávesy cez bránu.
#[derive(Debug, Default)]
pub struct RiadenieRobota {
    proces: Option<Proces>,
    dalsi_start: Option<Instant>,
    padov: u32,
    clovek: Option<Instant>,
    posledny_stav: Option<(String, Instant)>,
}

/// Najviac riadkov robota za jeden krok KLÍČA (obrana proti zaplaveniu denníka).
const NAJVIAC_RIADKOV_ZA_KROK: usize = 20;

impl RiadenieRobota {
    pub fn nove() -> RiadenieRobota {
        RiadenieRobota::default()
    }

    /// Človek stlačil skutočný ovládač, klávesnicu alebo tlačidlo TV (CEC).
    pub fn clovek(&mut self, t: Instant) {
        self.clovek = Some(t);
    }

    fn spusti(&mut self) -> std::io::Result<()> {
        use std::os::unix::process::CommandExt;
        use std::process::{Command, Stdio};
        let mut dieta = Command::new("/proc/self/exe")
            .arg("--robot")
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let vystup = dieta.stdout.take().ok_or_else(|| std::io::Error::other("bez výstupu"))?;
        let vstup = dieta.stdin.take().ok_or_else(|| std::io::Error::other("bez vstupu"))?;
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("robot-vystup".into()).spawn(move || {
            for r in std::io::BufReader::new(vystup).lines().map_while(Result::ok) {
                if tx.send(r).is_err() {
                    break;
                }
            }
        })?;
        self.proces = Some(Proces { dieta, vstup, riadky: rx });
        Ok(())
    }

    /// Jeden krok (hlavná slučka KLÍČA): `zapnuty` = `robot=ano`, `domov_riadky` = nové riadky Domova pre robota.
    pub fn krok(
        &mut self,
        teraz: Instant,
        zapnuty: bool,
        s: &StavKlica,
        domov_riadky: Vec<String>,
    ) -> KrokRobota {
        let mut k = KrokRobota::default();
        if !zapnuty {
            if let Some(mut p) = self.proces.take() {
                let _ = p.dieta.kill();
                let _ = p.dieta.wait();
                k.riadky.push("ROBOT vypnutý (robot= v SKLENIK.TXT)".into());
            }
            return k;
        }
        if self.proces.is_none() {
            if self.dalsi_start.is_some_and(|t| teraz < t) {
                return k;
            }
            match self.spusti() {
                Ok(()) => k.riadky.push(format!("ROBOT proces spustený (H301, štart č. {})", self.padov + 1)),
                Err(e) => {
                    k.riadky.push(format!("ROBOT proces sa nespustil – {e}"));
                    self.po_pade(teraz, &mut k);
                    return k;
                }
            }
        }
        let od_cloveka = self.clovek.map(|t| teraz.saturating_duration_since(t));
        let (smie, dovod, smie_stop) = brana(s, od_cloveka);
        let stav = Stav {
            smie,
            dovod: dovod.into(),
            teplota: s.teplota,
            film: s.film,
            obraz: s.obraz_zapnuty,
            minuta_dna: s.miestne_s.map(|m| (m.rem_euclid(86_400) / 60) as u32),
        };
        let mut riadok = stav.riadok();
        let poslat = match &self.posledny_stav {
            // teplota sa mení stále – stav znova najviac raz za 30 s, inak len pri zmene brány, filmu, obrazu, minúty
            Some((r, kedy)) => {
                let bez_t =
                    |x: &str| x.split(' ').filter(|p| !p.starts_with("t=")).collect::<Vec<_>>().join(" ");
                bez_t(r) != bez_t(&riadok)
                    || teraz.saturating_duration_since(*kedy) >= Duration::from_secs(30)
            }
            None => true,
        };
        let Some(p) = self.proces.as_mut() else { return k };
        // rúra robota je bez čakania (O_NONBLOCK) – zaseknutý robot nikdy nezastaví KLÍČ; plná rúra = riadok preč
        let zapis = |p: &mut Proces, r: &str| match p.vstup.write_all(format!("{r}\n").as_bytes()) {
            Ok(()) => true,
            Err(e) => e.kind() == std::io::ErrorKind::WouldBlock,
        };
        let mut zije = true;
        for r in domov_riadky {
            zije &= zapis(p, &format!("DOMOV {r}"));
        }
        if poslat {
            zije &= zapis(p, &riadok);
            self.posledny_stav = Some((std::mem::take(&mut riadok), teraz));
        }
        loop {
            match p.riadky.try_recv() {
                Ok(r) => {
                    if let Some(kl) = r.strip_prefix("KLUC ").and_then(Kluc::z_mena) {
                        // kláves mimo brány sa zahodí (robot to vie zo stavu – ustúpil)
                        if smie || (smie_stop && kl.zastavuje()) {
                            k.cec.push(kl.kod_cec());
                        }
                    } else if r.starts_with("ROBOT ") && k.riadky.len() < NAJVIAC_RIADKOV_ZA_KROK {
                        k.riadky.push(r.chars().take(300).collect());
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    zije = false;
                    break;
                }
            }
        }
        if !zije {
            if let Some(mut p) = self.proces.take() {
                let _ = p.dieta.kill();
                let _ = p.dieta.wait();
            }
            self.po_pade(teraz, &mut k);
        } else if self.padov > 0
            && let Some(p) = self.proces.as_mut()
            && p.dieta.try_wait().ok().flatten().is_none()
            && self
                .dalsi_start
                .is_some_and(|t| teraz.saturating_duration_since(t) > Duration::from_secs(3600))
        {
            // hodinu bez pádu – počítadlo odznova
            self.padov = 0;
        }
        k
    }

    fn po_pade(&mut self, teraz: Instant, k: &mut KrokRobota) {
        self.padov += 1;
        let s = (60u64 << self.padov.min(4).saturating_sub(1)).min(15 * 60);
        self.dalsi_start = Some(teraz + Duration::from_secs(s));
        self.posledny_stav = None;
        k.riadky.push(format!("ROBOT proces skončil – znova o {} min (pádov {})", s / 60, self.padov));
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn stav(smie: bool, dovod: &str) -> String {
        Stav {
            smie,
            dovod: dovod.into(),
            teplota: Some(50.0),
            film: false,
            obraz: true,
            minuta_dna: Some(14 * 60),
        }
        .riadok()
    }

    fn klavesy(r: &mut Robot) -> Vec<Kluc> {
        r.vezmi()
            .into_iter()
            .filter_map(|v| match v {
                Vystup::Kluc(k) => Some(k),
                Vystup::Riadok(_) => None,
            })
            .collect()
    }

    fn riadky(v: &[Vystup]) -> Vec<String> {
        v.iter()
            .filter_map(|v| match v {
                Vystup::Riadok(r) => Some(r.clone()),
                Vystup::Kluc(_) => None,
            })
            .collect()
    }

    /// Robot na Domove so zameraním na S3 (sonda potvrdila).
    fn pripraveny() -> (Robot, u64) {
        let mut r = Robot::novy(7);
        r.vstup(&stav(true, "-"), 1000);
        assert_eq!(klavesy(&mut r), vec![Kluc::Spat], "po štarte sonda polohy (Späť)");
        r.vstup("DOMOV TV Domov: kláves Spat na Aplikacia(MedialnyServer) – bez pohybu (H70)", 5000);
        assert_eq!(r.faza, Faza::Pripraveny);
        (r, 5000)
    }

    #[test]
    fn signaly_z_riadkov_domova() {
        assert_eq!(signal("PREHRAVANIE 1"), Some(Signal::Prehrava(true)));
        assert_eq!(
            signal("TV S3: otvorenie z pamäte 120 ms (vlákno z pozadia 1 ms)"),
            Some(Signal::S3Otvorene)
        );
        assert_eq!(signal("TV S3: zatvorené"), Some(Signal::S3Zatvorene));
        assert_eq!(
            signal("TV S3: detail z pamäte 80 ms · doplnené zo servera 480 ms (zo súhrnu, zmena)"),
            Some(Signal::Detail)
        );
        assert_eq!(
            signal("TV S3: detail z pamäte 80 ms · doplnenie zo servera zlyhalo (sieť nedostupná; x)"),
            Some(Signal::Chyba { vypadok: true })
        );
        assert_eq!(
            signal("TV S3: prehrať – plán – chyba (server 422, not_playable)"),
            Some(Signal::Chyba { vypadok: false })
        );
        assert_eq!(
            signal(
                "TV S3: otvorenie z pamäte 90 ms · obnova zo servera zlyhala po 3000 ms (čas vypršal (server neodpovedá))"
            ),
            Some(Signal::Chyba { vypadok: true })
        );
        assert_eq!(signal("TV S3: prehrať – žiadam plán"), Some(Signal::ZiadaPlan));
        assert_eq!(
            signal("TV FILM_OSD kluc=dole pred=skryte po=tlacidla:prehratpauza"),
            Some(Signal::Osd("tlacidla:prehratpauza".into()))
        );
        assert_eq!(
            signal("TV Domov: kláves Spat na Pokracovat(0) – bez pohybu (H70)"),
            Some(Signal::Zameranie("Pokracovat(0)".into()))
        );
        assert_eq!(signal("TV S3: detail vopred – chyba (sieť)"), None, "na pozadí – nie krok robota");
        assert_eq!(signal("TV plagáty: dávka 12"), None);
        assert!(riadok_pre_robota("TV S3: zatvorené") && riadok_pre_robota("PREHRAVANIE 0"));
        assert!(!riadok_pre_robota("TV (A8): šetrič po 5 min"));
    }

    #[test]
    fn stav_tam_a_spat() {
        let s = Stav {
            smie: true,
            dovod: "-".into(),
            teplota: Some(51.25),
            film: true,
            obraz: false,
            minuta_dna: Some(61),
        };
        let z = Stav::z_riadku(&s.riadok()).unwrap();
        assert_eq!((z.smie, z.film, z.obraz, z.minuta_dna), (true, true, false, Some(61)));
        assert!((z.teplota.unwrap() - 51.2).abs() < 0.11);
        assert!(je_noc(60) && je_noc(329) && !je_noc(330) && !je_noc(59));
        assert_eq!(do_noci(23 * 60), 120);
        assert_eq!(do_noci(6 * 60), 19 * 60);
    }

    #[test]
    fn klavesy_ako_ovladac_tv() {
        for k in Kluc::VSETKY {
            assert_eq!(Kluc::z_mena(k.meno()), Some(k));
        }
        // ten istý kód, aký pošle ovládač televízora (HDMI CEC) – Domov nepozná rozdiel
        use crate::ovladac::{Tlacidlo, z_cec};
        assert_eq!(z_cec(Kluc::Ok.kod_cec()), Some(Tlacidlo::Ok));
        assert_eq!(z_cec(Kluc::Domov.kod_cec()), Some(Tlacidlo::Domov));
        assert_eq!(z_cec(Kluc::Stop.kod_cec()), Some(Tlacidlo::Stop));
        assert_eq!(z_cec(Kluc::Spat.kod_cec()), Some(Tlacidlo::Spat));
    }

    /// Celý scenár: Domov → S3 → plagát → detail → film s úkonmi → Stop → Domov → chvíľa → ďalší film.
    #[test]
    fn scenar_film_s3() {
        let (mut r, mut t) = pripraveny();
        r.tik(t);
        assert_eq!(klavesy(&mut r), vec![Kluc::Ok], "OK na dlaždicu S3");
        t += 1500;
        r.vstup(
            "DOMOV TV S3: otvorenie z pamäte 300 ms (vlákno z pozadia 1 ms, relácia 2 ms, obraz 290 ms)",
            t,
        );
        let mut vyber = Vec::new();
        for _ in 0..40 {
            t += 1600;
            r.tik(t);
            vyber.extend(klavesy(&mut r));
            if matches!(r.faza, Faza::OtvaraDetail { .. }) {
                break;
            }
        }
        assert_eq!(vyber.last(), Some(&Kluc::Ok), "OK na plagáte");
        assert!(vyber[..4].iter().all(|k| *k == Kluc::Hore), "najprv na prvý rad");
        assert!(!vyber.contains(&Kluc::Domov) && !vyber.contains(&Kluc::Spat));
        t += 2000;
        r.vstup("DOMOV TV S3: detail z pamäte 90 ms · doplnené zo servera 400 ms (x, bez zmeny)", t);
        t += 9000;
        r.tik(t);
        assert_eq!(klavesy(&mut r), vec![Kluc::Ok], "Prehrať");
        r.vstup("DOMOV TV S3: prehrať – žiadam plán", t + 100);
        r.vstup("DOMOV PREHRAVANIE 1", t + 4000);
        t += 4000;
        let Faza::Film(f) = &r.faza else { panic!("{:?}", r.faza) };
        let koniec = f.ukony.back().unwrap().0;
        assert!(f.plan_min >= FILM_OD_MIN && f.plan_min <= FILM_DO_MIN);
        let mut pocas = Vec::new();
        while t < koniec {
            t += 5000;
            r.vstup(&stav(true, "-"), t);
            r.tik(t);
            let k = klavesy(&mut r);
            // OSD zvuku: pás → zvuk → zoznam → iná stopa → výber
            if k.contains(&Kluc::Dole)
                && matches!(&r.faza, Faza::Film(f) if f.zvuk == Some((KrokZvuku::Pas, t)))
            {
                r.vstup("DOMOV TV FILM_OSD kluc=dole pred=skryte po=tlacidla:prehratpauza", t + 500);
                r.vstup(
                    "DOMOV TV FILM_OSD kluc=vpravo pred=tlacidla:prehratpauza po=tlacidla:dopredu10",
                    t + 900,
                );
                r.vstup("DOMOV TV FILM_OSD kluc=vpravo pred=tlacidla:dopredu10 po=tlacidla:zvuk", t + 1300);
                r.vstup("DOMOV TV FILM_OSD kluc=ok pred=tlacidla:zvuk po=zvuk:0", t + 1700);
                r.vstup("DOMOV TV FILM_OSD kluc=dole pred=zvuk:0 po=zvuk:1", t + 2100);
                r.vstup("DOMOV TV FILM_OSD kluc=ok pred=zvuk:1 po=tlacidla:zvuk", t + 2500);
            }
            pocas.extend(k);
            pocas.extend(klavesy(&mut r));
        }
        assert!(pocas.contains(&Kluc::Ok), "pauza a pokračovanie");
        assert!(pocas.contains(&Kluc::Vpravo) && pocas.contains(&Kluc::Vlavo), "posun");
        assert_eq!(pocas.last(), Some(&Kluc::Stop));
        let Faza::Konci { .. } = r.faza else { panic!("{:?}", r.faza) };
        r.vstup("DOMOV PREHRAVANIE 0", t + 2000);
        let v = r.vezmi();
        let rr = riadky(&v);
        assert!(
            rr.iter().any(|x| x.starts_with("ROBOT film vysledok=ok ") && x.contains("t_max=50.0")),
            "{rr:?}"
        );
        assert!(v.contains(&Vystup::Kluc(Kluc::Domov)), "S3 zavrieť");
        r.vstup("DOMOV TV S3: zatvorené", t + 3000);
        let Faza::Pauza { do_ms, potom: Potom::Film } = r.faza else { panic!("{:?}", r.faza) };
        assert!(do_ms >= t + 3000 + 2 * 60_000 && do_ms <= t + 3000 + 10 * 60_000, "chvíľa v Domove");
        r.tik(do_ms);
        r.tik(do_ms + 1);
        assert_eq!(klavesy(&mut r), vec![Kluc::Ok], "ďalší film – OK na S3");
        assert_eq!(r.filmov, 1);
    }

    /// Človek stlačí ovládač – robot hneď ustúpi, svoj film nechá človeku; po návrate hľadá polohu.
    #[test]
    fn ustupi_cloveku() {
        let (mut r, t) = pripraveny();
        r.tik(t);
        r.vstup("DOMOV TV S3: otvorenie z pamäte 300 ms", t + 1000);
        let _ = r.vezmi();
        r.vstup(&stav(false, "clovek"), t + 2000);
        let v = r.vezmi();
        assert!(riadky(&v).iter().any(|x| x == "ROBOT ustupil dovod=clovek"));
        assert!(!v.iter().any(|x| matches!(x, Vystup::Kluc(_))), "pri človeku ani kláves");
        for i in 0..100 {
            r.tik(t + 3000 + i * 30_000);
        }
        assert!(klavesy(&mut r).is_empty(), "kým KLÍČ nepustí, ticho");
        r.vstup(&stav(true, "-"), t + 31 * 60_000);
        let v = r.vezmi();
        assert!(riadky(&v).iter().any(|x| x.starts_with("ROBOT pokracuje po=clovek")));
        assert!(v.contains(&Vystup::Kluc(Kluc::Spat)), "poloha neistá – sonda Späť");
    }

    /// Strážca tepla má prednosť: v núdzi robot zastaví film, čaká a potom chladne 10 min.
    #[test]
    fn nudza_zastavi_film() {
        let (mut r, mut t) = pripraveny();
        r.tik(t);
        r.vstup("DOMOV TV S3: otvorenie z pamäte 300 ms", t);
        while !matches!(r.faza, Faza::Cita { .. }) {
            t += 1600;
            r.tik(t);
            if matches!(r.faza, Faza::OtvaraDetail { .. }) {
                r.vstup("DOMOV TV S3: detail z pamäte 90 ms · bez otázky na server (vopred)", t);
            }
        }
        t += 10_000;
        r.tik(t);
        r.vstup("DOMOV PREHRAVANIE 1", t + 1000);
        let _ = r.vezmi();
        let mut s = Stav::z_riadku(&stav(false, "nudza")).unwrap();
        s.film = true;
        r.vstup(&s.riadok(), t + 60_000);
        let v = r.vezmi();
        assert!(v.contains(&Vystup::Kluc(Kluc::Stop)), "{v:?}");
        assert!(riadky(&v).iter().any(|x| x.starts_with("ROBOT film vysledok=prerusene_nudza")));
        r.vstup(&stav(true, "-"), t + 5 * 60_000);
        let Faza::Pauza { do_ms, potom: Potom::Hladat } = r.faza else { panic!("{:?}", r.faza) };
        assert_eq!(do_ms, t + 5 * 60_000 + CHLADNUTIE_PO_NUDZI_MIN * 60_000);
    }

    /// Výpadok S3: S3 zavrieť, opakovanie po 1, 2, 5, 15, 15 min; po návrate riadok od–do.
    #[test]
    fn vypadok_s3() {
        let (mut r, mut t) = pripraveny();
        let mut cakania = Vec::new();
        for _ in 0..5 {
            r.tik(t);
            assert_eq!(klavesy(&mut r), vec![Kluc::Ok]);
            r.vstup(
                "DOMOV TV S3: otvorenie z pamäte 90 ms · obnova zo servera zlyhala po 3000 ms (sieť nedostupná)",
                t + 500,
            );
            assert_eq!(klavesy(&mut r), vec![Kluc::Domov], "S3 zavrieť");
            r.vstup("DOMOV TV S3: zatvorené", t + 1000);
            let Faza::Pauza { do_ms, .. } = r.faza else { panic!("{:?}", r.faza) };
            cakania.push((do_ms - (t + 1000)) / 60_000);
            t = do_ms;
            r.tik(t);
            let _ = r.vezmi();
            t += 1;
        }
        assert_eq!(cakania, vec![1, 2, 5, 15, 15]);
        // S3 je späť – film ide, riadok od–do
        r.tik(t);
        r.vstup("DOMOV TV S3: otvorenie z pamäte 90 ms", t + 100);
        while !matches!(r.faza, Faza::Cita { .. }) {
            t += 1600;
            r.tik(t);
            if matches!(r.faza, Faza::OtvaraDetail { .. }) {
                r.vstup("DOMOV TV S3: detail z pamäte 90 ms · doplnené zo servera 300 ms (x, bez zmeny)", t);
            }
        }
        t += 10_000;
        r.tik(t);
        let _ = r.vezmi();
        r.vstup("DOMOV PREHRAVANIE 1", t + 1000);
        let rr = riadky(&r.vezmi());
        assert!(
            rr.iter().any(|x| x.starts_with("ROBOT s3_nedostupne od=14:00 do=14:00 pokusov=5")),
            "{rr:?}"
        );
    }

    /// Pred nocou robot nový film nezačne; film skončí 5 min pred 01:00.
    #[test]
    fn noc() {
        let (mut r, t) = pripraveny();
        let mut s = Stav::z_riadku(&stav(true, "-")).unwrap();
        s.minuta_dna = Some(50);
        r.vstup(&s.riadok(), t);
        r.tik(t);
        let v = r.vezmi();
        assert!(!v.contains(&Vystup::Kluc(Kluc::Ok)), "o 00:50 už nie");
        s.minuta_dna = Some(0);
        r.vstup(&s.riadok(), t + 3);
        for _ in 0..50 {
            let f = r.naplanuj_film(t, "r1s1".into());
            assert!(f.plan_min <= 55, "o 00:00 najviac 55 min (koniec 00:55)");
        }
        s.minuta_dna = Some(30);
        r.vstup(&s.riadok(), t + 4);
        assert!(r.naplanuj_film(t, "r1s1".into()).plan_min <= 25);
    }

    /// Sonda: zameranie na LÝRE → vpravo; iné zameranie → čaká na zhasnutie, prebudenie = S3.
    #[test]
    fn hladanie_polohy() {
        let mut r = Robot::novy(3);
        r.vstup(&stav(true, "-"), 0);
        assert_eq!(klavesy(&mut r), vec![Kluc::Spat]);
        // bez odpovede (podokno) – Späť ešte 3×, potom Domov
        let mut k = Vec::new();
        for i in 1..=4 {
            r.tik(i * LEHOTA_ODOZVY_MS);
            k.extend(klavesy(&mut r));
        }
        assert_eq!(k, vec![Kluc::Spat, Kluc::Spat, Kluc::Spat, Kluc::Domov]);
        r.tik(4 * LEHOTA_ODOZVY_MS + 3_000);
        assert_eq!(klavesy(&mut r), vec![Kluc::Spat]);
        r.vstup("DOMOV TV Domov: kláves Spat na Aplikacia(Lyra) – bez pohybu (H70)", 64_000);
        assert_eq!(klavesy(&mut r), vec![Kluc::Vpravo, Kluc::Spat]);
        r.vstup("DOMOV TV Domov: kláves Spat na Pokracovat(0) – bez pohybu (H70)", 65_000);
        assert!(matches!(r.faza, Faza::Hlada { krok: Hladanie::Zhasnutie, .. }));
        r.tik(60_000);
        assert!(klavesy(&mut r).is_empty(), "kým obraz svieti, nič");
        let mut s = Stav::z_riadku(&stav(true, "-")).unwrap();
        s.obraz = false;
        r.vstup(&s.riadok(), 200_000);
        r.tik(200_000);
        assert_eq!(klavesy(&mut r), vec![Kluc::Spat], "prebudenie");
        r.tik(205_000);
        assert_eq!(r.faza, Faza::Pripraveny);
    }

    /// OK v detaile trafí Pozreté (titul nedostupný) – robot ho hneď vráti a ide inam.
    #[test]
    fn oznacenie_sa_vrati() {
        let (mut r, mut t) = pripraveny();
        r.tik(t);
        r.vstup("DOMOV TV S3: otvorenie z pamäte 90 ms", t);
        while !matches!(r.faza, Faza::Cita { .. }) {
            t += 1600;
            r.tik(t);
            if matches!(r.faza, Faza::OtvaraDetail { .. }) {
                r.vstup("DOMOV TV S3: detail z pamäte 90 ms · bez otázky na server (vopred)", t);
            }
        }
        t += 10_000;
        r.tik(t);
        let _ = r.vezmi();
        r.vstup("DOMOV TV S3: označené ako pozreté", t + 500);
        assert_eq!(klavesy(&mut r), vec![Kluc::Ok, Kluc::Domov]);
    }

    #[test]
    fn brana_klavesov() {
        let s = StavKlica {
            domov_bezi: true,
            film: false,
            obraz_zapnuty: true,
            nudza: false,
            teplota: Some(50.0),
            miestne_s: Some(14 * 3600),
            aktualizacia: false,
        };
        assert_eq!(brana(&s, None), (true, "-", true));
        assert_eq!(brana(&s, Some(Duration::from_secs(29 * 60))), (false, "clovek", false));
        assert_eq!(brana(&s, Some(Duration::from_secs(31 * 60))), (true, "-", true));
        assert_eq!(brana(&StavKlica { nudza: true, ..s }, None), (false, "nudza", true));
        assert_eq!(brana(&StavKlica { miestne_s: Some(3600 + 120), ..s }, None), (false, "noc", true));
        assert_eq!(brana(&StavKlica { aktualizacia: true, ..s }, None), (false, "aktualizacia", true));
        assert_eq!(brana(&StavKlica { domov_bezi: false, ..s }, None), (false, "domov", false));
        // človek má prednosť aj pred núdzou (jeho film robot nezastaví)
        assert_eq!(
            brana(&StavKlica { nudza: true, ..s }, Some(Duration::from_secs(60))),
            (false, "clovek", false)
        );
    }
}

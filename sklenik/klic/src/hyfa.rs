//! **H308 – Hýfa, AI agent v krabičke** (vznikla z robota používateľa H301). Samostatný proces s menom `hyfa`
//! (ten istý binárny súbor ako KLÍČ, `argv[0]` = `hyfa`, argument `--hyfa`; starý `--robot` platí ďalej) používa
//! Domov celý deň ako človek – hlavne server médií S3: Domov → S3 → plagát → detail → film 20–60 min (pauza, posun,
//! prepnutie zvukovej stopy, zastavenie), chvíľa v Domove, ďalší film. Účel: presné údaje o teple a stabilite bez
//! človeka pri TV (pre malé modely AI), bez kreditov. Riadky denníka začínajú `HYFA …`, zberač ich ukladá do súborov
//! `HYFA_*` (`sklenik/zberac/src/robot.rs`).
//!
//! **Dohody s vlastníkom (16.–17. 12. 2026):**
//! - zapína sa riadkom `hyfa=ano` (alebo starým `robot=ano`) v SKLENIK.TXT, **H334:** alebo na diaľku riadkom
//!   `hyfa_krabicky=` v `HYFA.TXT` vlastníka (len cez zberač v domácej sieti); v obraze je **predvolene
//!   vypnutá** a do šablóny sa nepíše – verejné obrazy nič neposielajú. Hýfa **nič nikam neposiela** – len riadky
//!   `HYFA …` do denníka krabičky (a zberaču v domácej sieti, ako každý riadok denníka);
//! - **správca systému (KLÍČ) ostáva prvým procesom** – Hýfu spúšťa a stráži ([`RiadenieHyfy`]) a dáva jej gombíky
//!   s hranicami (brána klávesov [`brana`], okno domácnosti [`NastavenieHyfy`]); pád Hýfy nič iné nepokazí – KLÍČ ju
//!   po chvíli spustí znova (1, 2, 4 … najviac 15 min) a zapíše to (`HYFA stav_hyfy udalost=…`);
//! - klávesy idú **tou istou cestou ako ovládač televízora**: Hýfa napíše `KLUC <meno>`, KLÍČ ich pošle Domovu ako
//!   riadok `CEC <kód>` (`RiadenieTv::tlacidlo_cec` – presne ako tlačidlo ovládača TV cez HDMI CEC); Domov ani
//!   prehrávač nepoznajú rozdiel. Žiadne uinput;
//! - **človek má prednosť**: po každom skutočnom stlačení (ovládač, klávesnica, CEC) KLÍČ 30 min nepustí ani jeden
//!   kláves Hýfy ([`PAUZA_PO_CLOVEKU`]); film, ktorý človek nechal bežať, Hýfa nezastaví;
//! - **teplo má prednosť**: v núdzi pod stropom Hýfa film zastaví a čaká (potom ešte 10 min chladnutia);
//! - **H308: beží 24 h** (na dummy adaptéri) – nočné ticho 01:00–05:30 z H301 je zrušené;
//! - **H308: okno prednosti domácnosti 17:00–23:00** (predvolené): v ňom hrá film **najviac jedna krabička** – tá,
//!   ktorej to dovolí zberač ([`NastavenieHyfy::vecer_smie_film`], bez zberača žiadna), a to bez 4K a bez gigabitu
//!   (film, ktorý by gigabit potreboval, Hýfa zastaví);
//! - **H306: pokyn zberača** ([`nastavenie`], raz za 2 min cez proces 1): `HYFA.TXT` vlastníka (okno prednosti,
//!   `filmy_naraz_najviac`, `bez_4k_v_case_prednosti`, príkazy vyššej sily), **koordinácia filmov** (koľko krabičiek
//!   smie hrať naraz podľa kapacity internetu, rezervy domácnosti a filmov iných krabičiek – dôvod brány
//!   `koordinacia`) a **okná meraní internetu** (krabičky nesťahujú – dôvod `meranie_internetu`; Hýfa film skončí
//!   5 min pred meraním). Pokyn starší ako 10 min neplatí – predvolené hodnoty;
//! - **H334: Hýfa na diaľku** (vlastník 19. 12. 2026: „automatizovane – jednoducho rozpošleš“): riadok
//!   `hyfa_krabicky=02,03:sledovanie,…` v `HYFA.TXT` – zberač z čísla krabičky (zoznam zariadení) pošle v pokyne
//!   režim `plna|sledovanie|vypnuta`; KLÍČ do ~10 min Hýfu spustí alebo zastaví bez reštartu krabičky
//!   ([`ucinny_rezim`], riadok `HYFA rezim zmena=… dovod=…`). `hyfa=ano` na karte platí ďalej, **`hyfa=nie` na karte
//!   má vždy prednosť**. **Sledovanie** = Hýfa beží a hlási, ale brána nepustí ani jeden kláves (dôvod
//!   `sledovanie`) – žiadny skúšobný film ani scenár; servis aktualizácií, záloha a odomykanie zdrojov len pri plnej
//!   Hýfe. **Krabička bez obrazu** (bez televízora aj umelého monitora – výstup bez EDID – 5 min za sebou, alebo bez
//!   Domova) Hýfu automaticky len sleduje ([`StrazObrazu`]). **Bez platného pokynu zberača žiadny film** (dôvod
//!   `bez_zberaca` – pri viacerých krabičkách s Hýfou radšej film nepustiť). Každá TV krabička sa zberača pýta na
//!   pokyn (aj bez Hýfy) a hlási `film_clovek` – film človeka zaberá miesto v koordinácii prvý;
//! - **nič bez informácie**: každé rozhodnutie Hýfy je riadok `HYFA rozhodnutie co=… preco=… udaje=… vysledok=…`,
//!   stav samotnej Hýfy `HYFA stav_hyfy …` a neobvyklé správanie, ktoré ešte nevieme zaradiť,
//!   `HYFA anomalia nezaradene co=… udaje=…`. Keď zberač neodpovedá, KLÍČ riadky odloží ([`Odklad`]) a po návrate
//!   ich pošle (s časom vzniku `cas_vzniku=`); pred reštartom strážcom siete ich zapíše na kartu (`MERANIA/HYFA_ODKLAD.TXT`);
//! - **výpadok S3** (aktualizácia, reštart servera): Hýfa ho pozná z riadkov S3 (`zlyhala`, `chyba` so sieťou),
//!   S3 zatvorí, čaká v Domove a skúša znova po 1, 2, 5, 15 min a potom každých 15 min; po návrate riadok
//!   `HYFA s3_nedostupne od=HH:MM do=HH:MM pokusov=N`. Plagáty berie z domova S3 (prvé rady – pamäť plagátov
//!   na karte), do knižnice ani hľadania nechodí.
//!
//! **Ako Hýfa vie, kde je** (cesty v ponuke z nášho kódu – `tv/src/domov.rs`, `tv/src/s3/domov.rs`, `detail.rs`,
//! `osd.rs`, `tv_obrazovka.rs`): KLÍČ jej posiela riadky Domova, ktoré už dnes idú do denníka ([`riadok_pre_hyfu`]):
//! `TV S3: otvorenie …` (S3 otvorené), `S3: detail z pamäte …` (detail), `S3: prehrať – žiadam plán`,
//! `PREHRAVANIE 1/0` (film), `FILM_OSD … po=…` (zameranie OSD prehrávača – H194), `TV S3: zatvorené` (H301) a riadok
//! H70 `TV Domov: kláves … na <prvok> – bez pohybu` (zameranie Domova – sonda: kláves Späť, ktorý na Domove nič
//! nerobí a inde vráti o úroveň). Pevné body ponuky: po štarte Domova, po
//! zatvorení S3 a po prebudení zo šetriča je zameraná dlaždica S3 (H236); v detaile je prvé tlačidlo Prehrať.
//! Id ani názvy filmov sa do riadkov nedostanú (S3 ich do denníka nepíše) – Hýfa hlási len polohu plagátu (`volba=r1s3`).

use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Po poslednom skutočnom stlačení človeka robot toľko nestláča nič.
pub const PAUZA_PO_CLOVEKU: Duration = Duration::from_secs(30 * 60);
/// **H308:** okno prednosti domácnosti (minúty miestneho dňa) – predvolené 17:00–23:00.
pub const DOMACNOST_OD_MIN: u32 = 17 * 60;
pub const DOMACNOST_DO_MIN: u32 = 23 * 60;
/// Film musí skončiť aspoň toľko minút pred oknom, v ktorom Hýfa nesmie hrať.
const REZERVA_PRED_OKNOM_MIN: u32 = 5;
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
/// Riadok `HYFA stav` raz za toľko minút.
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
    /// **H462:** číslica ovládača (písanie v Hľadať ako SMS) – len robot na meranie
    Cislica(u8),
    /// **H462:** tlačidlo napájania (ponuka vypnutia ako z Nastavení) – len robot na meranie, KLÍČ ho Domovu nepošle
    Napajanie,
    /// **H462:** prebudenie z pohotovosti – len robot na meranie, KLÍČ ho Domovu nepošle
    Prebud,
}

/// **H462:** mená číslic pre riadok `KLUC c0` … `KLUC c9`.
const MENA_CISLIC: [&str; 10] = ["c0", "c1", "c2", "c3", "c4", "c5", "c6", "c7", "c8", "c9"];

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
            Kluc::Cislica(c) => MENA_CISLIC[usize::from(c.min(9))],
            Kluc::Napajanie => "napajanie",
            Kluc::Prebud => "prebud",
        }
    }

    pub fn z_mena(t: &str) -> Option<Kluc> {
        let t = t.trim();
        let c = MENA_CISLIC.iter().position(|m| *m == t).map(|c| Kluc::Cislica(c as u8));
        let r = match t {
            "napajanie" => Some(Kluc::Napajanie),
            "prebud" => Some(Kluc::Prebud),
            _ => None,
        };
        c.or(r).or_else(|| Kluc::VSETKY.into_iter().find(|k| k.meno() == t))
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
            Kluc::Cislica(c) => 0x20 + c.min(9),
            // KLÍČ ich Domovu neposiela (H462 – [`crate::robot_meranie::kluc_klica`])
            Kluc::Napajanie => 0x40,
            Kluc::Prebud => 0x6D,
        }
    }

    /// Kláves, ktorý KLÍČ pustí aj pri núdzi tepla, v noci a pred reštartom do novej verzie (koniec filmu).
    pub fn zastavuje(self) -> bool {
        matches!(self, Kluc::Stop | Kluc::Domov)
    }
}

// ------------------------------------------------------------------ riadky Domova → signály

/// Riadok Domova, ktorý KLÍČ pošle robotovi (to isté, čo ide do denníka; nič navyše).
pub fn riadok_pre_hyfu(r: &str) -> bool {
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

/// Riadok `STAV` od KLÍČA: smie stláčať, prečo nie, teplota, film, obraz zapnutý, miestny čas (minúta dňa) a okno
/// (minúty dňa od–do), v ktorom Hýfa nesmie hrať film (H308: prednosť domácnosti).
#[derive(Debug, Clone, PartialEq)]
pub struct Stav {
    pub smie: bool,
    pub dovod: String,
    pub teplota: Option<f64>,
    pub film: bool,
    pub obraz: bool,
    pub minuta_dna: Option<u32>,
    pub okno: Option<(u32, u32)>,
    /// **H306:** druh okna (`domacnosti`, `merania_internetu`)
    pub okno_druh: String,
}

impl Default for Stav {
    fn default() -> Stav {
        Stav {
            smie: false,
            dovod: "start".into(),
            teplota: None,
            film: false,
            obraz: true,
            minuta_dna: None,
            okno: None,
            okno_druh: "domacnosti".into(),
        }
    }
}

impl Stav {
    pub fn riadok(&self) -> String {
        format!(
            "STAV smie={} dovod={} t={} film={} obraz={} cas={} okno={} okno_druh={}",
            u8::from(self.smie),
            self.dovod,
            self.teplota.map_or("-".into(), |t| format!("{t:.1}")),
            u8::from(self.film),
            u8::from(self.obraz),
            self.minuta_dna.map_or("-".into(), |m| m.to_string()),
            self.okno.map_or("-".into(), |(od, d)| format!("{od}-{d}")),
            self.okno_druh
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
                "okno_druh" => s.okno_druh = v.chars().take(24).collect(),
                "okno" => {
                    s.okno = v
                        .split_once('-')
                        .and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)))
                        .filter(|(a, b)| *a < 1440 && *b <= 1440 && a != b)
                }
                _ => {}
            }
        }
        Some(s)
    }
}

/// Minúta dňa je v okne od–do (aj cez polnoc, napr. 22:00–02:00).
pub fn v_okne(minuta_dna: u32, (od, do_): (u32, u32)) -> bool {
    if od <= do_ { (od..do_).contains(&minuta_dna) } else { minuta_dna >= od || minuta_dna < do_ }
}

/// Minút do začiatku okna (v okne 0).
fn do_okna(minuta_dna: u32, okno: (u32, u32)) -> u32 {
    if v_okne(minuta_dna, okno) { 0 } else { (okno.0 + 1440 - minuta_dna) % 1440 }
}

/// **H308:** gombíky Hýfy, ktoré jej dáva KLÍČ (hranice). **H306:** z pokynu zberača ([`nastavenie`]) – `HYFA.TXT`
/// vlastníka, koordinácia filmov a okná meraní internetu; bez zberača predvolené hodnoty (večer nehrá žiadna).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NastavenieHyfy {
    /// okno prednosti domácnosti (minúty dňa od–do) – predvolené 17:00–23:00
    pub domacnost: (u32, u32),
    /// táto krabička smie v okne domácnosti hrať film (v domácnosti najviac jedna, bez 4K a bez gigabitu);
    /// predvolene nie – večer nehrá žiadna krabička. H306: rozhoduje zberač (koordinácia)
    pub vecer_smie_film: bool,
    /// **H306:** koordinácia zberača – táto krabička smie hrať film práve teraz (kapacita linky, príkaz vlastníka,
    /// filmy iných krabičiek); predvolene áno (bez zberača platí len okno domácnosti)
    pub smie_film: bool,
    /// **H306:** v okne domácnosti bez gigabitu (film 4K s vysokým tokom) – `bez_4k_v_case_prednosti`
    pub bez_4k: bool,
    /// **H306:** okná meraní internetu (minúty dňa od–do) – krabička vtedy nesťahuje (Hýfa nehrá)
    pub merania: [Option<(u32, u32)>; 12],
    /// **H306:** pokyn prišiel od zberača (nie predvolené)
    pub zo_zberaca: bool,
    /// **H334:** režim Hýfy na diaľku z posledného pokynu (aj staršieho ako [`POKYN_PLATI`] – pokyn je v `/run` do
    /// reštartu; výpadok zberača Hýfu nevypne, len zastaví filmy cez [`brana`]); `None` = bez pokynu alebo bez
    /// riadku `hyfa_krabicky=` v HYFA.TXT
    pub dialka: Option<sklenik_korene::hyfa::RezimHyfy>,
}

impl Default for NastavenieHyfy {
    fn default() -> NastavenieHyfy {
        let mut merania = [None; 12];
        for (i, o) in sklenik_korene::hyfa::Pokyn::default().okna_merani().into_iter().take(12).enumerate() {
            merania[i] = Some(o);
        }
        NastavenieHyfy {
            domacnost: (DOMACNOST_OD_MIN, DOMACNOST_DO_MIN),
            vecer_smie_film: false,
            smie_film: true,
            bez_4k: true,
            merania,
            zo_zberaca: false,
            dialka: None,
        }
    }
}

impl NastavenieHyfy {
    /// Okno domácnosti, v ktorom Hýfa na tejto krabičke nesmie hrať film (`None` – smie celý deň).
    pub fn okno_bez_filmu(&self) -> Option<(u32, u32)> {
        (!self.vecer_smie_film).then_some(self.domacnost)
    }

    /// **H306:** je práve okno merania internetu?
    pub fn meranie(&self, minuta_dna: u32) -> bool {
        self.merania.iter().flatten().any(|o| v_okne(minuta_dna, *o))
    }

    /// **H306:** najbližšie okno bez filmu pre Hýfu (aktuálne alebo nasledujúce) a jeho druh – okno domácnosti
    /// (ak krabička večer nesmie) alebo meranie internetu. Hýfa podľa neho skráti film a nový nezačne.
    pub fn okno_pre_hyfu(&self, minuta_dna: Option<u32>) -> Option<((u32, u32), &'static str)> {
        let kandidati = self
            .okno_bez_filmu()
            .map(|o| (o, "domacnosti"))
            .into_iter()
            .chain(self.merania.iter().flatten().map(|o| (*o, "merania_internetu")));
        match minuta_dna {
            Some(m) => kandidati.min_by_key(|(o, _)| do_okna(m, *o)),
            None => self.okno_bez_filmu().map(|o| (o, "domacnosti")),
        }
    }

    /// **H306:** nastavenie z pokynu zberača.
    pub fn z_pokynu(p: &sklenik_korene::hyfa::Pokyn) -> NastavenieHyfy {
        let mut merania = [None; 12];
        for (i, o) in p.okna_merani().into_iter().take(12).enumerate() {
            merania[i] = Some(o);
        }
        NastavenieHyfy {
            domacnost: p.prednost,
            vecer_smie_film: p.vecer_smie_film,
            smie_film: p.smie_film,
            bez_4k: p.bez_4k,
            merania,
            zo_zberaca: true,
            dialka: p.hyfa_rezim,
        }
    }
}

/// **H306:** pokyn zberača pre Hýfu (proces 1 ho dostáva raz za 2 min – `domov_zberaca`).
pub const POKYN_PRIECINOK: &str = "/run/sklenik/hyfa";
pub const POKYN_SUBOR: &str = "pokyn.txt";
/// Pokyn starší ako toto (zberač neodpovedá) neplatí – predvolené hodnoty: večer nehrá žiadna krabička a H334 ani
/// cez deň (brána `bez_zberaca` – pri výpadku zberača radšej film nepustiť).
pub const POKYN_PLATI: Duration = Duration::from_secs(10 * 60);
/// **H306:** stav pre otázku zberača (proces 1, vlákno `domov-zberac`): film beží, **H334:** film pustil človek
/// (nie Hýfa), účinný režim Hýfy ([`REZIM_PLNA`] …) a TV krabička (pýta sa každá, aj bez Hýfy).
pub static FILM_BEZI: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static FILM_CLOVEK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static REZIM: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(REZIM_VYPNUTA);
pub static KRABICKA_TV: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Hodnoty [`REZIM`].
pub const REZIM_VYPNUTA: u8 = 0;
pub const REZIM_SLEDOVANIE: u8 = 1;
pub const REZIM_PLNA: u8 = 2;

/// **H334:** režim ↔ číslo pre [`REZIM`].
pub fn rezim_do_cisla(r: sklenik_korene::hyfa::RezimHyfy) -> u8 {
    use sklenik_korene::hyfa::RezimHyfy as R;
    match r {
        R::Vypnuta => REZIM_VYPNUTA,
        R::Sledovanie => REZIM_SLEDOVANIE,
        // H488: robot na meranie je na krabičke plná Hýfa ([`crate::robot_meranie::rezim`])
        R::Plna | R::Robot | R::RobotSkuska => REZIM_PLNA,
    }
}

pub fn rezim_z_cisla(c: u8) -> sklenik_korene::hyfa::RezimHyfy {
    use sklenik_korene::hyfa::RezimHyfy as R;
    match c {
        REZIM_PLNA => R::Plna,
        REZIM_SLEDOVANIE => R::Sledovanie,
        _ => R::Vypnuta,
    }
}

/// **H334 – účinný režim Hýfy** na krabičke (čistá logika): `karta` = `hyfa=` (`robot=`) v SKLENIK.TXT, `dialka` =
/// režim z pokynu zberača (`hyfa_krabicky=` v HYFA.TXT), `tv` = TV krabička (KLÍČ ako proces 1), `obraz` = má
/// televízor alebo umelý monitor a Domov ([`StrazObrazu`]). Pravidlá: `hyfa=nie` na karte má vždy prednosť (miestne
/// veto); `hyfa=ano` platí ďalej (diaľka ju môže len stíšiť na sledovanie); bez karty rozhoduje diaľka; krabička bez
/// obrazu Hýfu len sleduje. Vráti (režim, dôvod do denníka).
pub fn ucinny_rezim(
    karta: Option<bool>,
    dialka: Option<sklenik_korene::hyfa::RezimHyfy>,
    tv: bool,
    obraz: bool,
) -> (sklenik_korene::hyfa::RezimHyfy, &'static str) {
    use sklenik_korene::hyfa::RezimHyfy as R;
    let (r, dovod) = match (karta, dialka) {
        (Some(false), _) => return (R::Vypnuta, "karta_hyfa_nie"),
        _ if !tv => return (R::Vypnuta, "nie_je_tv_krabicka"),
        (Some(true), Some(R::Sledovanie | R::Robot | R::RobotSkuska)) => {
            (R::Sledovanie, "karta_ano_dialka_sledovanie")
        }
        (Some(true), _) => (R::Plna, "karta_hyfa_ano"),
        (None, Some(R::Plna)) => (R::Plna, "dialka_hyfa_krabicky"),
        // H488: robot, ktorého karta nedovolí, len sleduje
        (None, Some(R::Sledovanie | R::Robot | R::RobotSkuska)) => (R::Sledovanie, "dialka_hyfa_krabicky"),
        (None, Some(R::Vypnuta)) => return (R::Vypnuta, "dialka_nie_je_v_zozname"),
        (None, None) => return (R::Vypnuta, "bez_karty_aj_dialky"),
    };
    if r == R::Plna && !obraz { (R::Sledovanie, "bez_obrazu_len_sleduje") } else { (r, dovod) }
}

/// **H340 – účinný režim Hýfy v obraze u používateľa** (`rezim=pouzivatel` v SKLENIK.TXT – kľúč rodiny kamaráta, bez
/// zberača): Hýfa **len sleduje** (stav, koordinácia, žiadny skúšobný film ani kláves – brána `sledovanie`), aj bez
/// pokynu zberača a bez obrazu; `hyfa=nie` na karte ju vypne (miestne veto ako [`ucinny_rezim`]), `hyfa=ano` plnú
/// Hýfu nezapne. Vráti (režim, dôvod do denníka).
pub fn ucinny_rezim_pouzivatela(
    karta: Option<bool>,
    tv: bool,
) -> (sklenik_korene::hyfa::RezimHyfy, &'static str) {
    use sklenik_korene::hyfa::RezimHyfy as R;
    match karta {
        Some(false) => (R::Vypnuta, "karta_hyfa_nie"),
        _ if !tv => (R::Vypnuta, "nie_je_tv_krabicka"),
        _ => (R::Sledovanie, "obraz_u_pouzivatela"),
    }
}

/// **H334:** zmena účinného režimu do denníka – riadok `HYFA rezim …` len pri zmene režimu alebo dôvodu.
#[derive(Debug, Default)]
pub struct ZmenaRezimu {
    posledny: Option<(sklenik_korene::hyfa::RezimHyfy, &'static str)>,
}

impl ZmenaRezimu {
    pub fn krok(
        &mut self,
        (r, dovod): (sklenik_korene::hyfa::RezimHyfy, &'static str),
        karta: Option<bool>,
        dialka: Option<sklenik_korene::hyfa::RezimHyfy>,
        obraz: bool,
    ) -> Option<String> {
        if self.posledny == Some((r, dovod)) {
            return None;
        }
        let pred = self.posledny.map_or("-", |(p, _)| p.meno());
        self.posledny = Some((r, dovod));
        Some(format!(
            "HYFA rezim zmena={} z={pred} na={} dovod={dovod} karta={} dialka={} obraz={} (H334)",
            if pred == r.meno() { "dovod" } else { "rezim" },
            r.meno(),
            match karta {
                Some(true) => "ano",
                Some(false) => "nie",
                None => "-",
            },
            dialka.map_or("-", sklenik_korene::hyfa::RezimHyfy::meno),
            if obraz { "ano" } else { "nie" }
        ))
    }
}

/// **H334:** je pripojený televízor alebo umelý monitor (výstup DRM `connected` a s popisom monitora EDID)?
/// `None` = nedá sa zistiť (žiadny výstup DRM) – KLÍČ vtedy nič nemení. Firmvér RPi s `hdmi_force_hotplug` hlási
/// výstup ako pripojený aj bez monitora – preto EDID. Len čítanie súborov jadra (stav je v pamäti jadra, nič sa
/// nebudí).
pub fn obraz_pripojeny(koren: &std::path::Path) -> Option<bool> {
    let drm = koren.join("sys/class/drm");
    let mut vystupov = 0;
    for z in std::fs::read_dir(&drm).ok()?.flatten() {
        let meno = z.file_name().to_string_lossy().to_string();
        if !meno.starts_with("card") || !meno.contains('-') {
            continue;
        }
        let Ok(stav) = std::fs::read_to_string(z.path().join("status")) else { continue };
        vystupov += 1;
        if stav.trim() == "connected" && std::fs::metadata(z.path().join("edid")).is_ok() {
            // sysfs hlási veľkosť 0 – treba prečítať (najviac 32 KiB blob v pamäti jadra)
            let mut b = Vec::new();
            use std::io::Read;
            if std::fs::File::open(z.path().join("edid"))
                .and_then(|f| f.take(32 << 10).read_to_end(&mut b))
                .is_ok_and(|n| n >= 128)
            {
                return Some(true);
            }
        }
    }
    (vystupov > 0).then_some(false)
}

/// **H334:** strážca obrazu pre režim Hýfy – bez obrazu až po [`BEZ_OBRAZU_KONTROL`] kontrolách za sebou (raz za
/// minútu; televízor v pohotovosti, prepínanie vstupov), obraz späť hneď.
#[derive(Debug)]
pub struct StrazObrazu {
    obraz: bool,
    bez_za_sebou: u32,
    dalsia: Option<Instant>,
}

/// Toľko kontrol bez obrazu za sebou (po 1 min) = krabička bez obrazu.
pub const BEZ_OBRAZU_KONTROL: u32 = 5;
const KONTROLA_OBRAZU: Duration = Duration::from_secs(60);

impl Default for StrazObrazu {
    fn default() -> StrazObrazu {
        StrazObrazu { obraz: true, bez_za_sebou: 0, dalsia: None }
    }
}

impl StrazObrazu {
    /// Výsledok jednej kontroly (`None` = nedá sa zistiť – bez zmeny).
    pub fn kontrola(&mut self, pripojeny: Option<bool>) -> bool {
        match pripojeny {
            Some(true) => {
                self.bez_za_sebou = 0;
                self.obraz = true;
            }
            Some(false) => {
                self.bez_za_sebou = self.bez_za_sebou.saturating_add(1);
                if self.bez_za_sebou >= BEZ_OBRAZU_KONTROL {
                    self.obraz = false;
                }
            }
            None => {}
        }
        self.obraz
    }

    /// Hlavná slučka KLÍČA: kontrola najviac raz za minútu; `domov` = Domov zapnutý na karte (bez neho obraz nie).
    pub fn krok(&mut self, teraz: Instant, domov: bool) -> bool {
        if self.dalsia.is_none_or(|t| teraz >= t) {
            self.dalsia = Some(teraz + KONTROLA_OBRAZU);
            let p = obraz_pripojeny(std::path::Path::new("/"));
            self.kontrola(p);
        }
        domov && self.obraz
    }
}

/// Pokyn zo súboru a jeho vek.
pub fn pokyn_zo_suboru(p: &std::path::Path) -> Option<(sklenik_korene::hyfa::Pokyn, Duration)> {
    let m = std::fs::metadata(p).ok()?.modified().ok()?;
    let vek = std::time::SystemTime::now().duration_since(m).unwrap_or_default();
    let t = std::fs::read_to_string(p).ok()?;
    Some((sklenik_korene::hyfa::Pokyn::z_textu(&t)?, vek))
}

/// Nastavenie z pokynu (čistá logika): platný pokyn → z neho, inak predvolené.
pub fn nastavenie_z(pokyn: Option<(sklenik_korene::hyfa::Pokyn, Duration)>) -> NastavenieHyfy {
    match pokyn {
        Some((p, vek)) if vek < POKYN_PLATI => NastavenieHyfy::z_pokynu(&p),
        // H334: starý pokyn neplatí, režim na diaľku ostáva (výpadok zberača Hýfu nevypína – len filmy)
        Some((p, _)) => NastavenieHyfy { dialka: p.hyfa_rezim, ..NastavenieHyfy::default() },
        None => NastavenieHyfy::default(),
    }
}

/// **H308/H306:** nastavenie Hýfy – pokyn zberača z `/run` (HYFA.TXT vlastníka + koordinácia); súbor sa číta
/// najviac raz za 20 s (hlavná slučka KLÍČA volá každé 4 s).
pub fn nastavenie() -> NastavenieHyfy {
    static PAMAT: std::sync::Mutex<Option<(Instant, NastavenieHyfy)>> = std::sync::Mutex::new(None);
    let mut p = crate::posledna_sanca::zamkni(&PAMAT);
    if let Some((kedy, n)) = *p
        && kedy.elapsed() < Duration::from_secs(20)
    {
        return n;
    }
    let n = nastavenie_z(pokyn_zo_suboru(&std::path::Path::new(POKYN_PRIECINOK).join(POKYN_SUBOR)));
    *p = Some((Instant::now(), n));
    n
}

fn hhmm(m: Option<u32>) -> String {
    m.map_or("-".into(), |m| format!("{:02}:{:02}", m / 60, m % 60))
}

// ------------------------------------------------------------------ Hýfa (čistá logika, čas v ms)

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
            "HYFA film vysledok={vysledok} volba={} plan_min={} min={min:.1} t_min={} t_avg={} t_max={}",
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

/// Krátke meno fázy pre riadky denníka.
fn meno_fazy(f: &Faza) -> String {
    let t = format!("{f:?}");
    t.split([' ', '(', '{']).next().unwrap_or("?").to_string()
}

/// Hýfa – čistá logika (čas v ms od štartu procesu).
#[derive(Debug)]
pub struct Hyfa {
    faza: Faza,
    stav: Stav,
    nahoda: Nahoda,
    vystup: Vec<Vystup>,
    zlyhani: u32,
    filmov: u32,
    /// výpadok S3: (od – miestny čas, pokusov)
    vypadok: Option<(Option<u32>, u32)>,
    posledny_stav: u64,
    /// hlásené okno bez filmu (raz za okno)
    okno_hlasene: bool,
}

impl Hyfa {
    pub fn novy(semienko: u64) -> Hyfa {
        Hyfa {
            faza: Faza::Ustupil { dovod: "start".into(), od: 0 },
            stav: Stav::default(),
            nahoda: Nahoda::nova(semienko),
            vystup: vec![Vystup::Riadok(
                "HYFA stav_hyfy udalost=start_procesu (H308) – čakám na stav od KLÍČA".into(),
            )],
            zlyhani: 0,
            filmov: 0,
            vypadok: None,
            posledny_stav: 0,
            okno_hlasene: false,
        }
    }

    fn kluc(&mut self, k: Kluc) {
        self.vystup.push(Vystup::Kluc(k));
    }

    /// **H338 (denník 01, 06 20. 12.: Hýfa zastavila film pre koordináciu a nechala otvorený detail S3 – párovanie
    /// verejných zoznamov, ktoré pri otvorenom detaile čaká, stálo do zásahu človeka):** po Stop aj Domov, nech
    /// krabička ostane na domovskej obrazovke. Obidva klávesy KLÍČ púšťa aj pri zatvorenej bráne
    /// ([`Kluc::zastavuje`]).
    fn zastav_a_domov(&mut self) {
        self.kluc(Kluc::Stop);
        self.kluc(Kluc::Domov);
    }

    fn riadok(&mut self, r: String) {
        self.vystup.push(Vystup::Riadok(r));
    }

    /// Údaje, z ktorých Hýfa rozhoduje (bez medzier – jedno pole riadku).
    fn udaje(&self) -> String {
        format!(
            "t:{},cas:{},film:{},obraz:{},brana:{},faza:{}",
            self.stav.teplota.map_or("-".into(), |t| format!("{t:.1}")),
            hhmm(self.stav.minuta_dna),
            u8::from(self.stav.film),
            u8::from(self.stav.obraz),
            if self.stav.smie { "-" } else { self.stav.dovod.as_str() },
            meno_fazy(&self.faza)
        )
    }

    /// **H308 – nič bez informácie:** rozhodnutie Hýfy (čo, prečo, z akých údajov, výsledok).
    fn rozhodnutie(&mut self, co: &str, preco: &str, vysledok: &str) {
        let u = self.udaje();
        self.riadok(format!("HYFA rozhodnutie co={co} preco={preco} udaje={u} vysledok={vysledok}"));
    }

    /// **H308:** neobvyklé správanie, ktoré ešte nevieme zaradiť (chyba, alebo niečo, čo nepoznáme).
    fn anomalia(&mut self, co: &str, navyse: &str) {
        let u = self.udaje();
        let n = if navyse.is_empty() { String::new() } else { format!(" {navyse}") };
        self.riadok(format!("HYFA anomalia nezaradene co={co} udaje={u}{n}"));
    }

    fn krok_riadok(&mut self, krok: &str, vysledok: &str, navyse: &str) {
        let t = self.stav.teplota.map_or("-".into(), |t| format!("{t:.1}"));
        let n = if navyse.is_empty() { String::new() } else { format!(" {navyse}") };
        self.riadok(format!("HYFA scenar=s3_film krok={krok} vysledok={vysledok}{n} t={t}"));
    }

    fn chyba(&mut self, krok: &str, dovod: &str, teraz: u64) {
        self.zlyhani += 1;
        self.riadok(format!("HYFA chyba krok={krok} dovod={dovod} za_sebou={}", self.zlyhani));
        if self.zlyhani >= NAJVIAC_ZLYHANI {
            self.zlyhani = 0;
            self.riadok("HYFA chyba krok=- dovod=opakovane_zlyhania – pauza 30 min".into());
            self.rozhodnutie(
                "pauza_30_min",
                &format!("{NAJVIAC_ZLYHANI}_zlyhani_za_sebou_posledne_{krok}"),
                "pauza",
            );
            self.faza = Faza::Pauza { do_ms: teraz + 30 * 60_000, potom: Potom::Hladat };
        } else {
            self.rozhodnutie("hladat_polohu", &format!("chyba_{krok}_{dovod}"), "kluc_domov");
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
                self.riadok(format!("HYFA pokracuje po={dovod} min={min}"));
                self.faza = if dovod == "nudza" {
                    Faza::Pauza { do_ms: teraz + CHLADNUTIE_PO_NUDZI_MIN * 60_000, potom: Potom::Hladat }
                } else {
                    Faza::Hlada { krok: Hladanie::Sonda, od: teraz, pokus: 0 }
                };
                let vysledok = if let Faza::Hlada { .. } = self.faza {
                    if self.stav.film {
                        self.faza = Faza::CudziFilm;
                        "caka_na_koniec_cudzieho_filmu"
                    } else {
                        self.kluc(Kluc::Spat);
                        "sonda_polohy"
                    }
                } else {
                    "chladnutie_10_min"
                };
                self.rozhodnutie("pokracovat", &format!("brana_otvorena_po_{dovod}_{min}_min"), vysledok);
            }
            return;
        }
        // KLÍČ nepúšťa klávesy – robot ustúpi (pri núdzi, v noci a pred reštartom zastaví svoj film)
        let dovod = self.stav.dovod.clone();
        let zmena = !matches!(&self.faza, Faza::Ustupil { dovod: d, .. } if *d == dovod);
        if !zmena {
            return;
        }
        let stara = std::mem::replace(&mut self.faza, Faza::Ustupil { dovod: dovod.clone(), od: teraz });
        // H334: zastaviť smie len film, ktorý pustila Hýfa (OK na Prehrať) – nikdy film človeka (`CudziFilm`)
        let spustala = matches!(stara, Faza::Spusta { .. });
        let film = match stara {
            Faza::Film(f) | Faza::PoFilme { film: f, .. } | Faza::Konci { film: f, .. } => Some(f),
            _ => None,
        };
        let zastavi = dovod != "clovek" && dovod != "domov";
        let mut vysledok = "caka";
        if let Some(f) = film {
            let r = f.riadok_vysledku(&format!("prerusene_{dovod}"), teraz);
            self.riadok(r);
            if zastavi && self.stav.film {
                self.zastav_a_domov();
                vysledok = "stop_filmu_a_caka";
            } else {
                vysledok = "film_necha_a_caka";
            }
        } else if zastavi && self.stav.film && bol.smie && spustala {
            // film Hýfy v štarte (ešte bez PREHRAVANIE 1) – zastaviť
            self.zastav_a_domov();
            vysledok = "stop_filmu_a_caka";
        }
        if dovod != "start" {
            self.riadok(format!("HYFA ustupil dovod={dovod}"));
            self.rozhodnutie("ustupit", &format!("brana_zatvorena_{dovod}"), vysledok);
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
                self.anomalia("domov_novy_proces_pocas_filmu_hyfy", "");
            }
            if matches!(self.faza, Faza::Pripraveny) {
                self.riadok("HYFA udalost=domov_start".into());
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
                    self.riadok("HYFA poloha=domov_s3".into());
                    Faza::Pripraveny
                } else if z.contains("Lyra") && pokus < 8 {
                    // poradie Domova LÝRA → server médií (H242): S3 je vpravo (len raz)
                    self.kluc(Kluc::Vpravo);
                    self.sonda(teraz, 8)
                } else {
                    let _ = od;
                    self.riadok(format!(
                        "HYFA poloha=domov zameranie={} – čakám na zhasnutie obrazu (prebudenie = S3, H236)",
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
                self.riadok("HYFA chyba krok=otvor_s3 dovod=s3_nenastavene – pauza 60 min".into());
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
                        "HYFA s3_nedostupne od={} do={} pokusov={pokusov}",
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
            // film začal bez klávesu Hýfy (človek bez stlačenia, ďalší diel, Domov sám) – Hýfa ho nechá a čaká
            (
                f @ (Faza::Pripraveny | Faza::Pauza { .. } | Faza::Hlada { .. } | Faza::OtvaraS3 { .. }),
                Signal::Prehrava(true),
            ) => {
                let co = format!("film_zacal_bez_hyfy_vo_faze_{}", meno_fazy(&f));
                self.anomalia(&co, "");
                self.rozhodnutie("necha_film", "film_nezacala_hyfa", "caka_na_koniec");
                Faza::CudziFilm
            }
            (Faza::CudziFilm, Signal::Prehrava(false)) => {
                self.riadok("HYFA cudzi_film=skoncil".into());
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
            self.riadok(format!("HYFA s3_nedostupne od={} do=- – čakám v Domove", hhmm(od)));
        }
        self.riadok(format!("HYFA s3_pokus={n} vysledok=nedostupne dalsi_o_min={dalsi}"));
        self.rozhodnutie(
            "cakat_v_domove",
            "s3_nedostupne_siet_alebo_server",
            &format!("dalsi_pokus_o_{dalsi}_min"),
        );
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
        let pred = dlzka;
        if let (Some(m), Some(o)) = (self.stav.minuta_dna, self.stav.okno) {
            dlzka = dlzka.min(do_okna(m, o).saturating_sub(REZERVA_PRED_OKNOM_MIN));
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
        self.riadok(format!("HYFA film zaciatok volba={volba} plan_min={dlzka} ukonov={}", u.len() - 1));
        let preco = if dlzka < pred { "nahodna_dlzka_skratena_pred_oknom" } else { "nahodna_dlzka" };
        self.rozhodnutie("film", preco, &format!("plan_min={dlzka}"));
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
        let vypis = |r: &mut Hyfa, v: &str| r.krok_riadok("zvuk", v, "");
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
                vypis(self, v);
                if v == "necakane" {
                    self.anomalia("osd_necakane_zameranie", &format!("krok={k:?} po={p}").replace(' ', ""));
                }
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
            let faza = meno_fazy(&self.faza);
            self.riadok(format!("HYFA stav faza={faza} filmov={} t={t}", self.filmov));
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
                    self.riadok("HYFA poloha=neznama – čakám na zhasnutie obrazu".into());
                    Faza::Hlada { krok: Hladanie::Zhasnutie, od: teraz, pokus }
                }
            }
            Faza::Hlada { krok: Hladanie::Zhasnutie, od, pokus } => {
                if !self.stav.obraz {
                    self.kluc(Kluc::Spat);
                    Faza::Hlada { krok: Hladanie::Prebudenie, od: teraz, pokus }
                } else if teraz >= od + 60 * 60_000 {
                    self.riadok("HYFA chyba krok=hladanie dovod=obraz_nezhasol_60_min – pauza 30 min".into());
                    self.anomalia("obraz_nezhasol_60_min", "");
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
                self.anomalia("film_sa_nezastavil_20_s_po_stop", "");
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
        if let (Some(m), Some(o)) = (self.stav.minuta_dna, self.stav.okno)
            && do_okna(m, o) < FILM_OD_MIN.min(15) + REZERVA_PRED_OKNOM_MIN
        {
            if !self.okno_hlasene {
                self.okno_hlasene = true;
                let preco = format!(
                    "o_{}_min_okno_{}_{}-{}",
                    do_okna(m, o),
                    self.stav.okno_druh,
                    hhmm(Some(o.0)),
                    hhmm(Some(o.1 % 1440))
                );
                self.rozhodnutie("novy_film_nie", &preco, "caka_v_domove_kontrola_o_5_min");
            }
            return Faza::Pauza { do_ms: teraz + 5 * 60_000, potom: Potom::Film };
        }
        self.okno_hlasene = false;
        if !self.stav.obraz {
            // obraz spí – prvé tlačidlo ho len prebudí (zameranie na S3, H236)
            self.kluc(Kluc::Spat);
            return Faza::Hlada { krok: Hladanie::Prebudenie, od: teraz, pokus: 0 };
        }
        if self.vypadok.is_some() {
            let n = self.vypadok.map_or(0, |v| v.1);
            self.riadok(format!("HYFA s3_skusam pokus={}", n + 1));
        }
        self.kluc(Kluc::Ok);
        Faza::OtvaraS3 { od: teraz }
    }
}

fn opakovanie_vypadku_min(pokus: u32) -> u64 {
    OPAKOVANIE_VYPADKU_MIN.get(pokus.saturating_sub(1) as usize).copied().unwrap_or(15)
}

// ------------------------------------------------------------------ proces `hyfa`

/// Proces `hyfa` (`argv[0]` = `hyfa`, `klic --hyfa`, starý `klic --robot`) – riadky od KLÍČA na štandardnom vstupe,
/// klávesy a riadky `HYFA` na výstupe. Koniec vstupu = koniec Hýfy.
pub fn prikaz() -> i32 {
    crate::sys::nastav_meno_procesu("hyfa");
    // H462: robot „typický deň“ (meranie požiadaviek) – ten istý proces, iný scenár
    if let Some(r) = std::env::args().nth(2).and_then(|a| a.strip_prefix("--meranie=").map(String::from)) {
        return crate::robot_meranie::prikaz(&r);
    }
    let (tx, rx) = mpsc::channel::<String>();
    let _ = std::thread::Builder::new().name("hyfa-vstup".into()).spawn(move || {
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
    let mut hyfa = Hyfa::novy(semienko);
    let mut out = std::io::stdout().lock();
    loop {
        let teraz = start.elapsed().as_millis() as u64;
        hyfa.tik(teraz);
        for v in hyfa.vezmi() {
            let r = match v {
                Vystup::Kluc(k) => format!("KLUC {}", k.meno()),
                Vystup::Riadok(r) => r,
            };
            if writeln!(out, "{r}").and_then(|()| out.flush()).is_err() {
                return 0;
            }
        }
        let teraz = start.elapsed().as_millis() as u64;
        let cakat = hyfa.termin(teraz).saturating_sub(teraz).clamp(50, 30_000);
        match rx.recv_timeout(Duration::from_millis(cakat)) {
            Ok(r) => {
                hyfa.vstup(&r, start.elapsed().as_millis() as u64);
                // ďalšie čakajúce riadky naraz
                while let Ok(r) = rx.try_recv() {
                    hyfa.vstup(&r, start.elapsed().as_millis() as u64);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return 0,
        }
    }
}

// ------------------------------------------------------------------ strana KLÍČA

/// Stav KLÍČA pre bránu Hýfy.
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
    /// pripravená nová verzia čaká na nečinnosť (reštart); **H334:** aj verzia, ktorú zberač práve ponúka
    /// ([`crate::aktualizacia::nova_verzia_caka`]) – inak by skúšobné filmy aktualizáciu odkladali donekonečna
    pub aktualizacia: bool,
    /// **H308:** film má gigabit (H303 – film 4K s vysokým tokom alebo poistka zásobníka)
    pub gigabit: bool,
    /// **H334:** Hýfa len sleduje ([`ucinny_rezim`] – sledovanie na diaľku alebo krabička bez obrazu): žiadny kláves
    pub sledovanie: bool,
    /// **H338 (vlastník 20. 12.: „na žiadnej krabičke nie sú všeobecné zoznamy v S3“):** vlákno S3 práve prvý raz
    /// páruje verejné zoznamy s knižnicou ([`crate::s3_krajiny::priprava_s3`]) – párovanie beží len bez filmu
    /// a v pokoji, skúšobné filmy Hýfy ho na novej krabičke odkladali celé hodiny
    pub s3_priprava: bool,
}

/// Brána klávesov Hýfy: (smie, dôvod, smie aspoň zastaviť film). Poradie = prednosť: človek, teplo, domácnosť.
pub fn brana(s: &StavKlica, od_cloveka: Option<Duration>, n: &NastavenieHyfy) -> (bool, &'static str, bool) {
    if !s.domov_bezi {
        return (false, "domov", false);
    }
    if od_cloveka.is_some_and(|d| d < PAUZA_PO_CLOVEKU) {
        return (false, "clovek", false);
    }
    // H334: Hýfa len sleduje – žiadny skúšobný film ani scenár (svoj film, ak bežal, zastaví)
    if s.sledovanie {
        return (false, "sledovanie", true);
    }
    if s.nudza {
        return (false, "nudza", true);
    }
    // H301, H334: nová verzia čaká (pripravená alebo ponúknutá zberačom) – Hýfa nezačne film a svoj ukončí, aby
    // krabička bola nečinná (meranie, reštart); pred oknom domácnosti a koordináciou, nech je v denníku pravý dôvod
    if s.aktualizacia {
        return (false, "aktualizacia", true);
    }
    // H338: prvé párovanie verejných zoznamov S3 má prednosť pred skúšobným filmom (človek uvidí zoznamy skôr)
    if s.s3_priprava {
        return (false, "s3_priprava", true);
    }
    // H308: okno prednosti domácnosti – film len na krabičke, ktorá smie, a bez gigabitu
    if let Some(m) = s.miestne_s.map(|m| (m.rem_euclid(86_400) / 60) as u32)
        && v_okne(m, n.domacnost)
    {
        if !n.vecer_smie_film {
            return (false, "domacnost", true);
        }
        if s.gigabit && n.bez_4k {
            return (false, "domacnost_gigabit", true);
        }
    }
    // H306: meranie internetu (krabičky nesťahujú) a koordinácia zberača (kapacita, filmy iných krabičiek, príkaz)
    if let Some(m) = s.miestne_s.map(|m| (m.rem_euclid(86_400) / 60) as u32)
        && n.meranie(m)
    {
        return (false, "meranie_internetu", true);
    }
    // H334: bez platného pokynu zberača (výpadok, viac krabičiek s Hýfou) radšej film nepustiť
    if !n.zo_zberaca {
        return (false, "bez_zberaca", true);
    }
    if !n.smie_film {
        return (false, "koordinacia", true);
    }
    (true, "-", true)
}

/// Bežiaci proces Hýfy.
#[derive(Debug)]
struct Proces {
    dieta: std::process::Child,
    vstup: std::process::ChildStdin,
    riadky: mpsc::Receiver<String>,
    od: Instant,
}

/// Výsledok kroku pre hlavnú slučku KLÍČA.
#[derive(Debug, Default)]
pub struct KrokHyfy {
    /// kódy CEC pre Domov (pustené bránou)
    pub cec: Vec<u8>,
    /// riadky do denníka (a zberaču – cez [`Odklad`], keď zberač neodpovedá)
    pub riadky: Vec<String>,
}

/// KLÍČ: spúšťa a stráži proces Hýfy, posiela jej stav a riadky Domova, púšťa jej klávesy cez bránu.
#[derive(Debug, Default)]
pub struct RiadenieHyfy {
    proces: Option<Proces>,
    dalsi_start: Option<Instant>,
    padov: u32,
    startov: u32,
    clovek: Option<Instant>,
    posledny_stav: Option<(String, Instant)>,
    /// hardvérový strážny časovač KLÍČA (R99) – do riadku štartu Hýfy
    strazny_casovac: Option<bool>,
    /// zahodené riadky Hýfy (zaplavenie) od posledného hlásenia
    zahodenych: u32,
    /// **H334:** beží film Hýfy (`HYFA film zaciatok` … `HYFA film vysledok=`) – iný film je film človeka
    film_hyfy: bool,
    /// **H462:** bežiaci proces je robot na meranie (rozvrh) – zmena voľby proces vymení
    meranie: Option<String>,
}

/// Najviac riadkov Hýfy za jeden krok KLÍČA (obrana proti zaplaveniu denníka).
const NAJVIAC_RIADKOV_ZA_KROK: usize = 20;

/// Popis konca procesu (kód alebo signál).
fn popis_konca(s: std::process::ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    match (s.code(), s.signal()) {
        (Some(k), _) => format!("kod={k}"),
        (None, Some(sig)) => format!("signal={sig}"),
        _ => "neznamy".into(),
    }
}

impl RiadenieHyfy {
    pub fn nove() -> RiadenieHyfy {
        RiadenieHyfy::default()
    }

    /// Človek stlačil skutočný ovládač, klávesnicu alebo tlačidlo TV (CEC).
    pub fn clovek(&mut self, t: Instant) {
        self.clovek = Some(t);
        // H460: kláves človeka ruší značku robota – požiadavky S3 znova ako akcia človeka
        crate::s3_strazca::zrus_znacku_robota();
        // H462: človek – CEC televízoru znova ako doteraz, ponuka vypnutia len od neho
        crate::robot_meranie::clovek();
    }

    /// Má KLÍČ hardvérový strážny časovač (R99)? Ak KLÍČ zamrzne, krabička sa sama reštartuje.
    pub fn strazny_casovac(&mut self, je: bool) {
        self.strazny_casovac = Some(je);
    }

    fn spusti(&mut self, teraz: Instant) -> std::io::Result<u32> {
        use std::os::unix::process::CommandExt;
        use std::process::{Command, Stdio};
        // H462: robot na meranie dostane rozvrh v argumente (proces sa vymení pri zmene voľby)
        self.meranie = crate::robot_meranie::argument();
        let mut dieta = Command::new("/proc/self/exe")
            .arg0("hyfa")
            .arg("--hyfa")
            .args(self.meranie.iter())
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let vystup = dieta.stdout.take().ok_or_else(|| std::io::Error::other("bez výstupu"))?;
        let vstup = dieta.stdin.take().ok_or_else(|| std::io::Error::other("bez vstupu"))?;
        {
            use std::os::fd::AsRawFd;
            // H205 D2: rúra bez čakania – zaseknutá Hýfa nikdy nezastaví KLÍČ
            let _ = crate::sys::bez_cakania(vstup.as_raw_fd());
        }
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("hyfa-vystup".into()).spawn(move || {
            for r in std::io::BufReader::new(vystup).lines().map_while(Result::ok) {
                if tx.send(r).is_err() {
                    break;
                }
            }
        })?;
        let pid = dieta.id();
        self.proces = Some(Proces { dieta, vstup, riadky: rx, od: teraz });
        Ok(pid)
    }

    /// Jeden krok (hlavná slučka KLÍČA): `zapnuty` = `hyfa=ano` (`robot=ano`), `domov_riadky` = nové riadky Domova.
    pub fn krok(
        &mut self,
        teraz: Instant,
        zapnuty: bool,
        s: &StavKlica,
        n: &NastavenieHyfy,
        domov_riadky: Vec<String>,
    ) -> KrokHyfy {
        let mut k = KrokHyfy::default();
        // H334: film a či ho pustil človek – pre koordináciu zberača aj bez Hýfy (pýta sa každá TV krabička)
        if self.proces.is_none() || !s.film {
            self.film_hyfy = false;
        }
        FILM_BEZI.store(s.film, std::sync::atomic::Ordering::Relaxed);
        FILM_CLOVEK.store(s.film && !self.film_hyfy, std::sync::atomic::Ordering::Relaxed);
        let iny_rezim = self.proces.is_some() && self.meranie != crate::robot_meranie::argument();
        if !zapnuty || iny_rezim {
            if let Some(mut p) = self.proces.take() {
                let _ = p.dieta.kill();
                let _ = p.dieta.wait();
                self.film_hyfy = false;
                k.riadky.push(if iny_rezim {
                    "HYFA stav_hyfy udalost=vypnuta dovod=robot_meranie_zmena (H462) – proces sa vymení".into()
                } else {
                    "HYFA stav_hyfy udalost=vypnuta dovod=rezim_vypnuta (karta hyfa=/robot= alebo hyfa_krabicky= \
                     v HYFA.TXT – riadok HYFA rezim) – proces ukončený"
                        .into()
                });
            }
            return k;
        }
        if self.proces.is_none() {
            if self.dalsi_start.is_some_and(|t| teraz < t) {
                return k;
            }
            match self.spusti(teraz) {
                Ok(pid) => {
                    self.startov += 1;
                    let udalost = if self.startov == 1 { "start" } else { "restart_klicom" };
                    k.riadky.push(format!(
                        "HYFA stav_hyfy udalost={udalost} pid={pid} start_c={} padov={} strazny_casovac={} \
                         okno_domacnosti={}-{} vecer_film={} (H308)",
                        self.startov,
                        self.padov,
                        match self.strazny_casovac {
                            Some(true) => "ano",
                            Some(false) => "nie",
                            None => "?",
                        },
                        hhmm(Some(n.domacnost.0)),
                        hhmm(Some(n.domacnost.1 % 1440)),
                        if n.vecer_smie_film { "ano" } else { "nie" }
                    ));
                }
                Err(e) => {
                    k.riadky.push(format!("HYFA stav_hyfy udalost=nespustila_sa chyba={e}"));
                    self.po_pade(teraz, &mut k, "nespustila_sa".into());
                    return k;
                }
            }
        }
        let od_cloveka = self.clovek.map(|t| teraz.saturating_duration_since(t));
        let (smie, dovod, smie_stop) = match self.meranie {
            Some(_) => crate::robot_meranie::brana(s, od_cloveka),
            None => brana(s, od_cloveka, n),
        };
        let stav = Stav {
            smie,
            dovod: dovod.into(),
            teplota: s.teplota,
            film: s.film,
            obraz: s.obraz_zapnuty,
            minuta_dna: s.miestne_s.map(|m| (m.rem_euclid(86_400) / 60) as u32),
            okno: None,
            okno_druh: "domacnosti".into(),
        };
        // H306: najbližšie okno bez filmu – domácnosť (krabička večer nesmie) alebo meranie internetu
        let stav = match n.okno_pre_hyfu(stav.minuta_dna) {
            Some((o, druh)) => Stav { okno: Some(o), okno_druh: druh.into(), ..stav },
            None => stav,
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
        // rúra Hýfy je bez čakania (O_NONBLOCK) – zaseknutá Hýfa nikdy nezastaví KLÍČ; plná rúra = riadok preč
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
        let mut nezname = 0u32;
        loop {
            match p.riadky.try_recv() {
                Ok(r) => {
                    if let Some(kl) = r.strip_prefix("KLUC ").and_then(Kluc::z_mena) {
                        // H462: napájanie a prebudenie robota na meranie vybaví KLÍČ sám (nie Domov)
                        if crate::robot_meranie::kluc_klica(kl, self.meranie.is_some(), smie) {
                            continue;
                        }
                        // kláves mimo brány sa zahodí (Hýfa to vie zo stavu – ustúpila)
                        if smie || (smie_stop && kl.zastavuje()) {
                            if self.meranie.is_some() {
                                crate::robot_meranie::robot_klaves();
                            }
                            k.cec.push(kl.kod_cec());
                        }
                    } else if r.starts_with("HYFA ") {
                        // H334: film Hýfy (začiatok a výsledok píše Hýfa pri každom svojom filme)
                        if r.starts_with("HYFA film zaciatok") {
                            self.film_hyfy = true;
                        } else if r.starts_with("HYFA film vysledok=") {
                            self.film_hyfy = false;
                        }
                        if k.riadky.len() < NAJVIAC_RIADKOV_ZA_KROK {
                            k.riadky.push(r.chars().take(300).collect());
                        } else {
                            self.zahodenych += 1;
                        }
                    } else {
                        nezname += 1;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    zije = false;
                    break;
                }
            }
        }
        if nezname > 0 {
            k.riadky
                .push(format!("HYFA anomalia nezaradene co=nezname_riadky_procesu pocet={nezname} (KLÍČ)"));
        }
        if self.zahodenych > 0 && k.riadky.len() < NAJVIAC_RIADKOV_ZA_KROK {
            k.riadky.push(format!(
                "HYFA anomalia nezaradene co=zaplavenie_dennika zahodenych={} najviac_za_krok={NAJVIAC_RIADKOV_ZA_KROK} \
                 (KLÍČ)",
                self.zahodenych
            ));
            self.zahodenych = 0;
        }
        if !zije {
            let mut koniec = "nezname".to_string();
            if let Some(mut p) = self.proces.take() {
                koniec = match p.dieta.try_wait() {
                    Ok(Some(st)) => popis_konca(st),
                    _ => {
                        // rúra je preč, proces ešte žije – zaseknutá Hýfa; KLÍČ ju ukončí
                        let _ = p.dieta.kill();
                        match p.dieta.wait() {
                            Ok(st) => format!("zaseknuta_ukoncena_klicom {}", popis_konca(st)),
                            Err(_) => "zaseknuta_ukoncena_klicom".into(),
                        }
                    }
                };
                koniec =
                    format!("{koniec} bezala_min={}", teraz.saturating_duration_since(p.od).as_secs() / 60);
            }
            self.po_pade(teraz, &mut k, koniec);
        } else if self.padov > 0
            && let Some(p) = self.proces.as_mut()
            && p.dieta.try_wait().ok().flatten().is_none()
            && self
                .dalsi_start
                .is_some_and(|t| teraz.saturating_duration_since(t) > Duration::from_secs(3600))
        {
            // hodinu bez pádu – počítadlo odznova
            self.padov = 0;
            k.riadky.push("HYFA stav_hyfy udalost=stabilna_1_h pocitadlo_padov=0".into());
        }
        k
    }

    fn po_pade(&mut self, teraz: Instant, k: &mut KrokHyfy, koniec: String) {
        self.padov += 1;
        let s = (60u64 << self.padov.min(4).saturating_sub(1)).min(15 * 60);
        self.dalsi_start = Some(teraz + Duration::from_secs(s));
        self.posledny_stav = None;
        k.riadky.push(format!(
            "HYFA stav_hyfy udalost=pad {koniec} restart_klicom_o_min={} padov={}",
            s / 60,
            self.padov
        ));
    }
}

// ------------------------------------------------------------------ odklad riadkov počas výpadku zberača

/// Najviac odložených riadkov v pamäti (~300 B → ~1,5 MB); pri dlhšom výpadku sa najstaršie zahodia a počet sa ohlási.
pub const NAJVIAC_ODLOZENYCH: usize = 5000;
/// Najviac odložených riadkov poslaných zberaču za jeden krok KLÍČA (rad zberača má 64 miest).
pub const ODOSLAT_ZA_KROK: usize = 16;
/// Súbor odkladu na karte (`MERANIA/`) – zapíše sa pred reštartom strážcom siete; nič sa z neho nemaže.
pub const SUBOR_ODKLADU: &str = "HYFA_ODKLAD.TXT";
/// Značka: koľko riadkov [`SUBOR_ODKLADU`] už odišlo zberaču.
pub const ZNACKA_ODKLADU: &str = "HYFA_ODKLAD_ODOSLANE.TXT";

/// **H308:** riadky Hýfy, ktoré nemohli odísť zberaču (výpadok siete alebo zberača) – po návrate odídu s časom vzniku.
#[derive(Debug, Default)]
pub struct Odklad {
    rad: VecDeque<String>,
    zahodenych: u64,
    odlozenych: u64,
}

impl Odklad {
    pub const fn novy() -> Odklad {
        Odklad { rad: VecDeque::new(), zahodenych: 0, odlozenych: 0 }
    }

    /// Odloží riadok (`cas` = miestny čas vzniku HH:MM:SS).
    pub fn pridaj(&mut self, r: &str, cas: &str) {
        if self.rad.len() >= NAJVIAC_ODLOZENYCH {
            self.rad.pop_front();
            self.zahodenych += 1;
        }
        self.odlozenych += 1;
        self.rad.push_back(format!("{r} cas_vzniku={cas}"));
    }

    pub fn je_prazdny(&self) -> bool {
        self.rad.is_empty()
    }

    /// Najviac `n` najstarších riadkov na odoslanie; keď sa rad vyprázdni, pridá riadok súhrnu odkladu.
    pub fn vyber(&mut self, n: usize) -> Vec<String> {
        let mut v: Vec<String> = (0..n).map_while(|_| self.rad.pop_front()).collect();
        if self.rad.is_empty() && self.odlozenych > 0 {
            v.push(format!(
                "HYFA odklad odoslany riadkov={} zahodenych={} (výpadok zberača – H308)",
                self.odlozenych, self.zahodenych
            ));
            self.odlozenych = 0;
            self.zahodenych = 0;
        }
        v
    }

    /// Všetko na kartu (pred reštartom) – rad sa vyprázdni.
    pub fn vsetko(&mut self) -> Vec<String> {
        self.odlozenych = 0;
        self.rad.drain(..).collect()
    }
}

/// Odklad Hýfy v procese 1 (hlavná slučka pridáva a posiela, strážca siete ho pred reštartom zapíše na kartu).
pub static ODKLAD: std::sync::Mutex<Odklad> = std::sync::Mutex::new(Odklad::novy());

/// **H308:** pred reštartom (strážca siete) – odložené riadky Hýfy na kartu `MERANIA/HYFA_ODKLAD.TXT`; po štarte
/// ich pošle [`odklad_z_karty`]. Proces 1, jedno pripojenie karty.
pub fn odklad_na_kartu() -> String {
    let v = crate::posledna_sanca::zamkni(&ODKLAD).vsetko();
    if v.is_empty() {
        return "HYFA odklad na_kartu riadkov=0".into();
    }
    match crate::aktualizacia::subor_merani_na_karte(SUBOR_ODKLADU, Some(&v.join("\r\n"))) {
        Ok(_) => format!("HYFA odklad na_kartu riadkov={} subor=MERANIA/{SUBOR_ODKLADU}", v.len()),
        Err(e) => format!("HYFA anomalia nezaradene co=odklad_na_kartu_zlyhal riadkov={} chyba={e}", v.len()),
    }
}

static ODKLAD_Z_KARTY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// **H308:** raz za štart, keď zberač odpovedá: riadky z `MERANIA/HYFA_ODKLAD.TXT`, ktoré ešte neodišli (podľa
/// značky `HYFA_ODKLAD_ODOSLANE.TXT`), pošle zberaču po dávkach (rad zberača má 64 miest). Vlastné vlákno.
pub fn odklad_z_karty(hlas: fn(&str)) {
    use std::sync::atomic::Ordering;
    if ODKLAD_Z_KARTY.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new().name("hyfa-odklad".into()).spawn(move || {
        let _ = crate::sys::nizka_priorita();
        let Ok(Some(obsah)) = crate::aktualizacia::subor_merani_na_karte(SUBOR_ODKLADU, None) else { return };
        let znacka = crate::aktualizacia::znacka_na_karte(ZNACKA_ODKLADU, None).ok().flatten();
        let (riadky, vsetkych) = neodoslane_z_karty(&obsah, znacka.as_deref());
        if riadky.is_empty() {
            return;
        }
        for d in riadky.chunks(ODOSLAT_ZA_KROK) {
            for r in d {
                crate::zber::hlasenie(r);
            }
            let od = Instant::now();
            while !crate::zber::rad_prazdny() && od.elapsed() < Duration::from_secs(120) {
                std::thread::sleep(Duration::from_secs(2));
            }
        }
        let t = format!("HYFA odklad z_karty odoslany riadkov={} (MERANIA/{SUBOR_ODKLADU})", riadky.len());
        hlas(&t);
        crate::zber::hlasenie(&t);
        if let Err(e) = crate::aktualizacia::znacka_na_karte(ZNACKA_ODKLADU, Some(&vsetkych.to_string())) {
            hlas(&format!("HYFA anomalia nezaradene co=znacka_odkladu_sa_nezapisala chyba={e}"));
        }
    });
}

/// Riadky z odkladu na karte, ktoré ešte neodišli: (riadky, nová hodnota značky).
pub fn neodoslane_z_karty(obsah: &str, znacka: Option<&str>) -> (Vec<String>, usize) {
    let riadky: Vec<&str> = obsah.lines().map(str::trim_end).filter(|r| r.starts_with("HYFA ")).collect();
    let odoslane = znacka.and_then(|z| z.trim().parse::<usize>().ok()).unwrap_or(0).min(riadky.len());
    (riadky[odoslane..].iter().map(|r| r.to_string()).collect(), riadky.len())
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
            okno: Some((DOMACNOST_OD_MIN, DOMACNOST_DO_MIN)),
            okno_druh: "domacnosti".into(),
        }
        .riadok()
    }

    fn klavesy(r: &mut Hyfa) -> Vec<Kluc> {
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

    /// Hyfa na Domove so zameraním na S3 (sonda potvrdila).
    fn pripraveny() -> (Hyfa, u64) {
        let mut r = Hyfa::novy(7);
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
        assert!(riadok_pre_hyfu("TV S3: zatvorené") && riadok_pre_hyfu("PREHRAVANIE 0"));
        assert!(!riadok_pre_hyfu("TV (A8): šetrič po 5 min"));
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
            okno: Some((1020, 1380)),
            okno_druh: "domacnosti".into(),
        };
        let z = Stav::z_riadku(&s.riadok()).unwrap();
        assert_eq!((z.smie, z.film, z.obraz, z.minuta_dna), (true, true, false, Some(61)));
        assert_eq!(z.okno, Some((1020, 1380)));
        assert!((z.teplota.unwrap() - 51.2).abs() < 0.11);
        assert_eq!(Stav::z_riadku("STAV smie=1 okno=-").unwrap().okno, None, "večer smie hrať");
        // H308: okno domácnosti 17:00–23:00, aj cez polnoc
        let o = (1020, 1380);
        assert!(v_okne(1020, o) && v_okne(1379, o) && !v_okne(1380, o) && !v_okne(1019, o));
        assert!(!v_okne(60, o), "nočné ticho 01:00–05:30 (H301) je zrušené");
        assert!(
            v_okne(23 * 60, (22 * 60, 120)) && v_okne(60, (22 * 60, 120)) && !v_okne(180, (22 * 60, 120))
        );
        assert_eq!(do_okna(15 * 60, o), 120);
        assert_eq!(do_okna(23 * 60 + 30, o), 17 * 60 + 30);
        assert_eq!(do_okna(18 * 60, o), 0);
        assert_eq!(nastavenie().okno_bez_filmu(), Some(o), "predvolene večer nehrá žiadna krabička");
        assert_eq!(NastavenieHyfy { vecer_smie_film: true, ..nastavenie() }.okno_bez_filmu(), None);
    }

    /// **H306:** pokyn zberača – okná meraní internetu, koordinácia, bez 4K v okne; starý pokyn neplatí; najbližšie
    /// okno pre Hýfu (domácnosť alebo meranie) s druhom.
    #[test]
    fn h306_pokyn_meranie_koordinacia() {
        use sklenik_korene::hyfa::Pokyn;
        let d = NastavenieHyfy::default();
        assert!(d.meranie(90) && d.meranie(89) && d.meranie(92) && !d.meranie(93) && !d.meranie(600));
        assert_eq!(d.okno_pre_hyfu(Some(16 * 60)), Some(((1020, 1380), "domacnosti")));
        assert_eq!(d.okno_pre_hyfu(Some(10 * 60)), Some(((629, 633), "merania_internetu")));
        let p = Pokyn { smie_film: false, vecer_smie_film: true, bez_4k: false, ..Pokyn::default() };
        let n = nastavenie_z(Some((p.clone(), Duration::from_secs(60))));
        assert!(n.zo_zberaca && !n.smie_film && n.vecer_smie_film && !n.bez_4k);
        assert_eq!(n.okno_pre_hyfu(Some(16 * 60)), Some(((1289, 1293), "merania_internetu")), "večer smie");
        assert_eq!(nastavenie_z(Some((p, POKYN_PLATI))), NastavenieHyfy::default(), "starý pokyn neplatí");
        let s = StavKlica {
            domov_bezi: true,
            film: false,
            obraz_zapnuty: true,
            nudza: false,
            teplota: Some(50.0),
            miestne_s: Some(14 * 3600),
            aktualizacia: false,
            gigabit: false,
            sledovanie: false,
            s3_priprava: false,
        };
        assert_eq!(brana(&s, None, &n), (false, "koordinacia", true));
        assert_eq!(
            brana(&StavKlica { miestne_s: Some(10 * 3600 + 31 * 60), ..s }, None, &n),
            (false, "meranie_internetu", true)
        );
        let smie = NastavenieHyfy { smie_film: true, ..n };
        let vecer = StavKlica { miestne_s: Some(18 * 3600), gigabit: true, ..s };
        assert_eq!(brana(&vecer, None, &smie), (true, "-", true), "bez_4k=nie – gigabit v okne smie");
        let z = Stav::z_riadku(&Stav { okno_druh: "merania_internetu".into(), ..Stav::default() }.riadok())
            .unwrap();
        assert_eq!(z.okno_druh, "merania_internetu");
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
            rr.iter().any(|x| x.starts_with("HYFA film vysledok=ok ") && x.contains("t_max=50.0")),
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
        assert!(riadky(&v).iter().any(|x| x == "HYFA ustupil dovod=clovek"));
        assert!(!v.iter().any(|x| matches!(x, Vystup::Kluc(_))), "pri človeku ani kláves");
        for i in 0..100 {
            r.tik(t + 3000 + i * 30_000);
        }
        assert!(klavesy(&mut r).is_empty(), "kým KLÍČ nepustí, ticho");
        r.vstup(&stav(true, "-"), t + 31 * 60_000);
        let v = r.vezmi();
        assert!(riadky(&v).iter().any(|x| x.starts_with("HYFA pokracuje po=clovek")));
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
        assert!(riadky(&v).iter().any(|x| x.starts_with("HYFA film vysledok=prerusene_nudza")));
        r.vstup(&stav(true, "-"), t + 5 * 60_000);
        let Faza::Pauza { do_ms, potom: Potom::Hladat } = r.faza else { panic!("{:?}", r.faza) };
        assert_eq!(do_ms, t + 5 * 60_000 + CHLADNUTIE_PO_NUDZI_MIN * 60_000);
    }

    /// **H334:** nová verzia čaká – Hýfa svoj film ukončí („ustúpila aktualizácii“) a nový nezačne; aktualizácia má
    /// prednosť aj pred oknom domácnosti a koordináciou (pravý dôvod v denníku), človek pred ňou.
    #[test]
    fn h334_aktualizacia_ma_prednost_pred_filmom_hyfy() {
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
        assert!(matches!(r.faza, Faza::Film(_)));
        let _ = r.vezmi();
        let mut s = Stav::z_riadku(&stav(false, "aktualizacia")).unwrap();
        s.film = true;
        r.vstup(&s.riadok(), t + 60_000);
        let v = r.vezmi();
        assert!(v.contains(&Vystup::Kluc(Kluc::Stop)), "{v:?}");
        let k: Vec<&Vystup> = v.iter().filter(|x| matches!(x, Vystup::Kluc(_))).collect();
        assert_eq!(k, [&Vystup::Kluc(Kluc::Stop), &Vystup::Kluc(Kluc::Domov)], "H338: po Stop aj Domov");
        let rr = riadky(&v);
        assert!(rr.iter().any(|x| x.starts_with("HYFA film vysledok=prerusene_aktualizacia")), "{rr:?}");
        assert!(rr.iter().any(|x| x == "HYFA ustupil dovod=aktualizacia"), "{rr:?}");
        // film skončil, nová verzia stále čaká – žiadny ďalší kláves ani film
        r.vstup("DOMOV PREHRAVANIE 0", t + 61_000);
        for k in 0..30 {
            r.tik(t + 62_000 + k * 60_000);
        }
        assert!(klavesy(&mut r).is_empty());
        assert!(matches!(r.faza, Faza::Ustupil { .. }), "{:?}", r.faza);
        // brána KLÍČA: aktualizácia pred oknom domácnosti, koordináciou aj bez pokynu; človek a sledovanie pred ňou
        let k = StavKlica {
            domov_bezi: true,
            film: true,
            obraz_zapnuty: true,
            nudza: false,
            teplota: Some(50.0),
            miestne_s: Some(18 * 3600),
            aktualizacia: true,
            gigabit: false,
            sledovanie: false,
            s3_priprava: false,
        };
        let n = NastavenieHyfy { zo_zberaca: true, smie_film: false, ..NastavenieHyfy::default() };
        assert_eq!(brana(&k, None, &n), (false, "aktualizacia", true));
        assert_eq!(brana(&k, None, &NastavenieHyfy::default()), (false, "aktualizacia", true));
        assert_eq!(brana(&k, Some(Duration::from_secs(60)), &n), (false, "clovek", false));
        assert_eq!(brana(&StavKlica { nudza: true, ..k }, None, &n), (false, "nudza", true));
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
        assert!(rr.iter().any(|x| x.starts_with("HYFA s3_nedostupne od=14:00 do=14:00 pokusov=5")), "{rr:?}");
    }

    /// H308: pred oknom domácnosti (17:00) Hýfa nový film nezačne a film skončí 5 min pred ním; v noci hrá (ticho
    /// 01:00–05:30 je zrušené). Každé rozhodnutie má riadok s údajmi.
    #[test]
    fn okno_domacnosti() {
        let (mut r, t) = pripraveny();
        let mut s = Stav::z_riadku(&stav(true, "-")).unwrap();
        s.minuta_dna = Some(16 * 60 + 50);
        r.vstup(&s.riadok(), t);
        r.tik(t);
        let v = r.vezmi();
        assert!(!v.contains(&Vystup::Kluc(Kluc::Ok)), "o 16:50 už nie");
        let rr = riadky(&v);
        assert!(
            rr.iter().any(|x| x.starts_with("HYFA rozhodnutie co=novy_film_nie preco=o_10_min_okno_domacnosti_17:00-23:00 udaje=t:50.0,cas:16:50,")),
            "{rr:?}"
        );
        s.minuta_dna = Some(16 * 60);
        r.vstup(&s.riadok(), t + 3);
        for _ in 0..50 {
            let f = r.naplanuj_film(t, "r1s1".into());
            assert!(f.plan_min <= 55, "o 16:00 najviac 55 min (koniec 16:55)");
        }
        let rr = riadky(&r.vezmi());
        assert!(rr.iter().any(|x| x.contains("co=film preco=nahodna_dlzka_skratena_pred_oknom")), "{rr:?}");
        // v noci (01:30) normálne – celý film
        s.minuta_dna = Some(90);
        r.vstup(&s.riadok(), t + 4);
        let (mut a, mut b) = (u32::MAX, 0);
        for _ in 0..50 {
            let f = r.naplanuj_film(t, "r1s1".into());
            a = a.min(f.plan_min);
            b = b.max(f.plan_min);
        }
        assert!(a >= FILM_OD_MIN && b > 55, "noc bez ticha: {a}–{b}");
        // krabička, ktorá smie večer hrať (okno=-), film neskracuje
        s.okno = None;
        s.minuta_dna = Some(18 * 60);
        r.vstup(&s.riadok(), t + 5);
        assert!((0..50).any(|_| r.naplanuj_film(t, "r1s1".into()).plan_min > 55));
    }

    /// **H334:** film človeka, ktorý Hýfa nechala bežať (brána sa medzitým otvorila), nezastaví ani pri zatvorení
    /// brány (okno domácnosti, koordinácia, sledovanie) – zastaví len svoj film v štarte (OK na Prehrať).
    #[test]
    fn h334_film_cloveka_nikdy_nezastavi() {
        let film = |smie: bool, dovod: &str| {
            Stav {
                smie,
                dovod: dovod.into(),
                teplota: Some(50.0),
                film: true,
                obraz: true,
                minuta_dna: Some(16 * 60),
                okno: None,
                okno_druh: "domacnosti".into(),
            }
            .riadok()
        };
        for dovod in ["domacnost", "koordinacia", "sledovanie", "bez_zberaca", "nudza"] {
            let (mut r, t) = pripraveny();
            r.vstup("DOMOV PREHRAVANIE 1", t + 100);
            r.vstup(&film(true, "-"), t + 200);
            let _ = r.vezmi();
            assert_eq!(r.faza, Faza::CudziFilm, "{dovod}");
            r.vstup(&film(false, dovod), t + 300);
            let v = r.vezmi();
            assert!(!v.iter().any(|x| matches!(x, Vystup::Kluc(Kluc::Stop))), "{dovod}: {v:?}");
            assert!(riadky(&v).iter().any(|x| x.contains(&format!("HYFA ustupil dovod={dovod}"))), "{dovod}");
        }
        // vlastný film v štarte (Spusta – OK na Prehrať, film už beží) Hýfa zastaví
        let (mut r, t) = pripraveny();
        r.faza = Faza::Spusta { od: t, volba: "r1s1".into(), plan: true };
        r.vstup(&film(true, "-"), t + 100);
        let _ = r.vezmi();
        r.vstup(&film(false, "sledovanie"), t + 200);
        assert_eq!(
            klavesy(&mut r),
            vec![Kluc::Stop, Kluc::Domov],
            "H338: po Stop aj Domov (detail S3 zavretý)"
        );
    }

    /// **H334:** účinný režim Hýfy – karta, diaľka (`hyfa_krabicky=`), TV krabička a obraz; riadok pri zmene.
    #[test]
    fn h334_ucinny_rezim_a_obraz() {
        use sklenik_korene::hyfa::RezimHyfy as R;
        let u = |k, d, o| ucinny_rezim(k, d, true, o).0;
        // miestne veto
        assert_eq!(u(Some(false), Some(R::Plna), true), R::Vypnuta);
        assert_eq!(ucinny_rezim(Some(false), Some(R::Plna), true, true).1, "karta_hyfa_nie");
        // karta áno platí ďalej (diaľka ju môže len stíšiť na sledovanie)
        assert_eq!(u(Some(true), None, true), R::Plna);
        assert_eq!(u(Some(true), Some(R::Vypnuta), true), R::Plna);
        assert_eq!(u(Some(true), Some(R::Sledovanie), true), R::Sledovanie);
        // bez karty rozhoduje diaľka
        assert_eq!(u(None, None, true), R::Vypnuta);
        assert_eq!(u(None, Some(R::Vypnuta), true), R::Vypnuta);
        assert_eq!(u(None, Some(R::Sledovanie), true), R::Sledovanie);
        assert_eq!(u(None, Some(R::Plna), true), R::Plna);
        // bez obrazu len sledovanie; bez TV krabičky nič
        assert_eq!(ucinny_rezim(None, Some(R::Plna), true, false), (R::Sledovanie, "bez_obrazu_len_sleduje"));
        assert_eq!(u(Some(true), None, false), R::Sledovanie);
        assert_eq!(u(None, Some(R::Sledovanie), false), R::Sledovanie);
        assert_eq!(ucinny_rezim(Some(true), Some(R::Plna), false, true).0, R::Vypnuta);
        // H340: obraz u používateľa – vždy len sledovanie (aj `hyfa=ano`), `hyfa=nie` vypne, nie TV krabička nie
        assert_eq!(ucinny_rezim_pouzivatela(None, true), (R::Sledovanie, "obraz_u_pouzivatela"));
        assert_eq!(ucinny_rezim_pouzivatela(Some(true), true).0, R::Sledovanie);
        assert_eq!(ucinny_rezim_pouzivatela(Some(false), true), (R::Vypnuta, "karta_hyfa_nie"));
        assert_eq!(ucinny_rezim_pouzivatela(None, false).0, R::Vypnuta);
        for r in [R::Vypnuta, R::Sledovanie, R::Plna] {
            assert_eq!(rezim_z_cisla(rezim_do_cisla(r)), r);
        }
        // riadok len pri zmene
        let mut z = ZmenaRezimu::default();
        let r = z.krok(ucinny_rezim(None, Some(R::Plna), true, true), None, Some(R::Plna), true).unwrap();
        assert_eq!(
            r,
            "HYFA rezim zmena=rezim z=- na=plna dovod=dialka_hyfa_krabicky karta=- dialka=plna obraz=ano (H334)"
        );
        assert_eq!(z.krok(ucinny_rezim(None, Some(R::Plna), true, true), None, Some(R::Plna), true), None);
        let r = z.krok(ucinny_rezim(None, Some(R::Plna), true, false), None, Some(R::Plna), false).unwrap();
        assert!(r.contains("zmena=rezim z=plna na=sledovanie dovod=bez_obrazu_len_sleduje"), "{r}");
        // strážca obrazu: bez obrazu až po 5 kontrolách za sebou, späť hneď; nezistiteľné nič nemení
        let mut o = StrazObrazu::default();
        for _ in 0..BEZ_OBRAZU_KONTROL - 1 {
            assert!(o.kontrola(Some(false)));
        }
        assert!(o.kontrola(None));
        assert!(!o.kontrola(Some(false)));
        assert!(!o.kontrola(None));
        assert!(o.kontrola(Some(true)));
        // výstupy DRM: pripojený s EDID = obraz; pripojený bez EDID (hdmi_force_hotplug) = nie; bez DRM = nevieme
        let d = std::env::temp_dir().join(format!("h334-drm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let drm = d.join("sys/class/drm");
        assert_eq!(obraz_pripojeny(&d), None);
        for (meno, stav, edid) in
            [("card0", "", 0), ("card0-HDMI-A-1", "connected", 0), ("card0-HDMI-A-2", "disconnected", 0)]
        {
            std::fs::create_dir_all(drm.join(meno)).unwrap();
            if !stav.is_empty() {
                std::fs::write(drm.join(meno).join("status"), format!("{stav}\n")).unwrap();
                std::fs::write(drm.join(meno).join("edid"), vec![0u8; edid]).unwrap();
            }
        }
        assert_eq!(obraz_pripojeny(&d), Some(false), "pripojený bez EDID = bez monitora");
        std::fs::write(drm.join("card0-HDMI-A-2/status"), "connected\n").unwrap();
        std::fs::write(drm.join("card0-HDMI-A-2/edid"), vec![0u8; 256]).unwrap();
        assert_eq!(obraz_pripojeny(&d), Some(true), "umelý monitor na HDMI-A-2");
        let _ = std::fs::remove_dir_all(&d);
        // starý pokyn: filmy nie, režim na diaľku ostáva
        let p = sklenik_korene::hyfa::Pokyn { hyfa_rezim: Some(R::Plna), ..Default::default() };
        let n = nastavenie_z(Some((p, POKYN_PLATI)));
        assert!(!n.zo_zberaca && n.dialka == Some(R::Plna));
    }

    /// H308: film, ktorý začal bez Hýfy, je anomália – Hýfa ho nechá a nič nestlačí.
    #[test]
    fn cudzi_film_je_anomalia() {
        let (mut r, t) = pripraveny();
        r.vstup("DOMOV PREHRAVANIE 1", t + 100);
        let v = r.vezmi();
        let rr = riadky(&v);
        assert!(
            rr.iter()
                .any(|x| x.starts_with("HYFA anomalia nezaradene co=film_zacal_bez_hyfy_vo_faze_Pripraveny")),
            "{rr:?}"
        );
        assert!(rr.iter().any(|x| x.starts_with("HYFA rozhodnutie co=necha_film")));
        assert!(!v.iter().any(|x| matches!(x, Vystup::Kluc(_))));
        assert_eq!(r.faza, Faza::CudziFilm);
    }

    /// H308: odklad riadkov počas výpadku zberača – čas vzniku, strop, súhrn po odoslaní; odklad z karty od značky.
    #[test]
    fn odklad_pocas_vypadku() {
        let mut o = Odklad::novy();
        o.pridaj("HYFA ustupil dovod=clovek", "18:01:02");
        o.pridaj("HYFA stav faza=Pauza filmov=1 t=50.0", "18:31:02");
        assert_eq!(o.rad.len(), 2);
        assert_eq!(o.vyber(1), vec!["HYFA ustupil dovod=clovek cas_vzniku=18:01:02".to_string()]);
        let z = o.vyber(16);
        assert_eq!(z.len(), 2);
        assert!(z[1].starts_with("HYFA odklad odoslany riadkov=2 zahodenych=0"), "{z:?}");
        assert!(o.je_prazdny() && o.vyber(16).is_empty());
        for i in 0..NAJVIAC_ODLOZENYCH + 3 {
            o.pridaj(&format!("HYFA x={i}"), "00:00:00");
        }
        assert_eq!(o.rad.len(), NAJVIAC_ODLOZENYCH);
        let v = o.vsetko();
        assert!(v[0].starts_with("HYFA x=3 "));
        let karta = "HYFA a cas_vzniku=1
HYFA b cas_vzniku=2
HYFA c cas_vzniku=3
";
        assert_eq!(
            neodoslane_z_karty(karta, None),
            (
                vec![
                    "HYFA a cas_vzniku=1".into(),
                    "HYFA b cas_vzniku=2".into(),
                    "HYFA c cas_vzniku=3".into()
                ],
                3
            )
        );
        assert_eq!(
            neodoslane_z_karty(
                karta,
                Some(
                    "2
"
                )
            ),
            (vec!["HYFA c cas_vzniku=3".into()], 3)
        );
        assert_eq!(neodoslane_z_karty(karta, Some("9")).0.len(), 0);
    }

    /// Sonda: zameranie na LÝRE → vpravo; iné zameranie → čaká na zhasnutie, prebudenie = S3.
    #[test]
    fn hladanie_polohy() {
        let mut r = Hyfa::novy(3);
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
            gigabit: false,
            sledovanie: false,
            s3_priprava: false,
        };
        // H334: bez platného pokynu zberača žiadny film (bezpečná strana pri viacerých krabičkách s Hýfou)
        assert_eq!(brana(&s, None, &NastavenieHyfy::default()), (false, "bez_zberaca", true));
        assert_eq!(
            brana(&StavKlica { miestne_s: None, ..s }, None, &NastavenieHyfy::default()).1,
            "bez_zberaca"
        );
        let n = NastavenieHyfy { zo_zberaca: true, ..NastavenieHyfy::default() };
        assert_eq!(brana(&s, None, &n), (true, "-", true));
        // H334: sledovanie – žiadny kláves okrem zastavenia vlastného filmu; človek má prednosť aj tu
        assert_eq!(brana(&StavKlica { sledovanie: true, ..s }, None, &n), (false, "sledovanie", true));
        assert_eq!(
            brana(&StavKlica { sledovanie: true, ..s }, Some(Duration::from_secs(60)), &n),
            (false, "clovek", false)
        );
        assert_eq!(
            brana(&StavKlica { sledovanie: true, domov_bezi: false, ..s }, None, &n),
            (false, "domov", false)
        );
        assert_eq!(brana(&s, Some(Duration::from_secs(29 * 60)), &n), (false, "clovek", false));
        assert_eq!(brana(&s, Some(Duration::from_secs(31 * 60)), &n), (true, "-", true));
        assert_eq!(brana(&StavKlica { nudza: true, ..s }, None, &n), (false, "nudza", true));
        // H308: noc bez ticha (24 h), okno domácnosti 17:00–23:00
        assert_eq!(brana(&StavKlica { miestne_s: Some(3600 + 120), ..s }, None, &n), (true, "-", true));
        let vecer = StavKlica { miestne_s: Some(18 * 3600), ..s };
        assert_eq!(brana(&vecer, None, &n), (false, "domacnost", true));
        let smie = NastavenieHyfy { vecer_smie_film: true, ..n };
        assert_eq!(brana(&vecer, None, &smie), (true, "-", true));
        assert_eq!(
            brana(&StavKlica { gigabit: true, ..vecer }, None, &smie),
            (false, "domacnost_gigabit", true)
        );
        assert_eq!(
            brana(&StavKlica { gigabit: true, ..s }, None, &smie),
            (true, "-", true),
            "mimo okna gigabit smie"
        );
        assert_eq!(brana(&StavKlica { miestne_s: Some(23 * 3600), ..s }, None, &n), (true, "-", true));
        assert_eq!(brana(&StavKlica { aktualizacia: true, ..s }, None, &n), (false, "aktualizacia", true));
        // H338: prvé párovanie zoznamov S3 – film nie (svoj Hýfa ukončí); človek a teplo majú prednosť
        assert_eq!(brana(&StavKlica { s3_priprava: true, ..s }, None, &n), (false, "s3_priprava", true));
        assert_eq!(
            brana(&StavKlica { s3_priprava: true, nudza: true, ..s }, None, &n),
            (false, "nudza", true)
        );
        assert_eq!(brana(&StavKlica { domov_bezi: false, ..s }, None, &n), (false, "domov", false));
        // človek má prednosť aj pred núdzou a domácnosťou (jeho film Hýfa nezastaví)
        assert_eq!(
            brana(&StavKlica { nudza: true, ..s }, Some(Duration::from_secs(60)), &n),
            (false, "clovek", false)
        );
        assert_eq!(brana(&vecer, Some(Duration::from_secs(60)), &n), (false, "clovek", false));
    }
}

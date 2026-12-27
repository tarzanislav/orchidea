//! Udalosti od správcu systému (KLÍČ) pre obrazovku TV a akcie, ktoré obrazovka vráti.

use crate::navigacia::Obdlznik;
use orchidea_vzhlad::ikony_aplikacii::Aplikacia;

/// Kláves diaľkového ovládača. Prevod z CEC (príkazy User Control Pressed) a z IR robí KLÍČ (úloha A8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kluc {
    Hore,
    Dole,
    Vlavo,
    Vpravo,
    /// potvrdiť (OK, Select)
    Ok,
    /// späť (návrat na predošlú obrazovku)
    Spat,
    /// domov (domovská obrazovka TV)
    Domov,
    /// ponuka (Menu)
    Ponuka,
    /// o stranu vyššie / nižšie v zozname (CH+ / CH−, Page Up / Page Down)
    StranaHore,
    StranaDole,
    /// prvá / posledná položka zoznamu alebo mriežky (Home / End na klávesnici; H41)
    Zaciatok,
    Koniec,
    /// číslica 0–9 na ovládači (v zoznamoch skok na písmeno ako na klávesnici telefónu: 2 = a b c …)
    Cislica(u8),
    /// napísaný znak (USB klávesnica; H437: číslice ovládača prídu ako `Cislica` – písanie ako na telefóne robí pole,
    /// `crate::pisanie`); len v poliach
    /// s textom
    Znak(char),
    /// zmazať posledný znak (Backspace)
    Zmaz,
    /// **H420:** hostiteľ prepol rozloženie klávesnice (ľavý Alt + ľavý Shift na USB klávesnici – spoločný stav
    /// [`crate::klavesnica`]); pole s obrazovkovou klávesnicou ju prekreslí (skratka na medzerníku, QWERTZ/QWERTY)
    Rozlozenie,
    /// **H440:** ▶ Prehrať (aj ⏯) – len Domov: na plagáte Kinovne prehrávanie hneď (Pokračovať v sledovaní od uloženej
    /// polohy, Novo pridané od začiatku), inde ako OK. Ostatné obrazovky dostávajú ▶ ako [`Kluc::Ok`] (hostiteľ –
    /// `kluc_domova`)
    Prehraj,
    /// **H440:** tlačidlo Info – len Domov: na plagáte Kinovne detail titulu (ako ☰), inde nič
    Info,
}

/// Udalosť myši na obrazovke TV (súradnice v bodoch 1920 × 1080, pri 4K prepočíta hostiteľ) – KLÍČ ju prepošle
/// z evdev (A, H39) obrazovke, ktorá ju vie spracovať (zatiaľ Moje zoznamy servera médií).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mys {
    /// kurzor sa pohol – prvok pod ním dostane zameranie (pri ťahaní posuvníka posun)
    Pohyb { x: f32, y: f32 },
    /// ľavé tlačidlo stlačené (na prvku = OK, na posuvníku = začiatok ťahania)
    Stlacenie { x: f32, y: f32 },
    /// ľavé tlačidlo pustené (koniec ťahania)
    Pustenie { x: f32, y: f32 },
    /// koliesko – kladné nadol, v riadkoch (jeden zárez = 1)
    Koliesko { riadky: i32 },
}

/// Miestny čas (z hodín systému, SNTP).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cas {
    pub hodina: u8,
    pub minuta: u8,
}

/// Dátum; `den_v_tyzdni` 1 = pondelok … 7 = nedeľa (ISO 8601).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Datum {
    pub rok: u16,
    pub mesiac: u8,
    pub den: u8,
    pub den_v_tyzdni: u8,
}

/// Stav počasia (zjednodušený z kódu služby – prevod robí A14).
pub use orchidea_vzhlad::prvky_tv::StavPocasia;

/// Meniny jednej krajiny – kód krajiny („CZ“, „SK“) a mená v poradí kalendára (v pôvodnom tvare, bez prekladu).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meniny {
    pub krajina: String,
    pub mena: Vec<String>,
}

/// Jeden deň predpovede.
#[derive(Debug, Clone, PartialEq)]
pub struct DenPredpovede {
    pub den_v_tyzdni: u8,
    pub stav: StavPocasia,
    pub max_c: i16,
    pub min_c: i16,
    /// **H383:** kód WMO dňa (ikona z 29 druhov – `vzhlad::ikony_pocasia`); `None` = ikona podľa `stav`
    pub kod: Option<u8>,
}

/// **H238:** jedna hodina predpovede (miestny čas) – najbližšie hodiny na Domove vyberie obrazovka podľa času.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HodinaPredpovede {
    /// miestny dátum (rok, mesiac, deň) a hodina (0–23) – porovnáva sa ako n-tica
    pub datum: (u16, u8, u8),
    pub hodina: u8,
    pub stav: StavPocasia,
    pub teplota_c: i16,
}

/// Počasie pre zvolenú obec (len ak používateľ zadal miesto – inak sa nič neposiela).
#[derive(Debug, Clone, PartialEq)]
pub struct Pocasie {
    pub obec: String,
    pub teplota_c: i16,
    pub stav: StavPocasia,
    pub predpoved: Vec<DenPredpovede>,
    /// **H238:** pocitová teplota, vietor (km/h) a zrážky teraz (mm) – `None`, keď ich služba neposlala
    pub pocitova_c: Option<i16>,
    pub vietor_kmh: Option<u16>,
    pub zrazky_mm: Option<f32>,
    /// **H238:** hodiny predpovede od polnoci dňa otázky (najviac 48)
    pub hodiny: Vec<HodinaPredpovede>,
    /// **H383:** kód WMO teraz a deň či noc (`is_day`) – ikona z 29 druhov; `None` = podľa `stav` (deň)
    pub kod: Option<u8>,
    pub je_den: Option<bool>,
    /// **H383:** východ a západ slnka dnes („07:43“), ak ich služba poslala
    pub vychod: Option<String>,
    pub zapad: Option<String>,
}

/// **H394** (vlastník 23. 12. 20:04 a 21:40): titul servera médií S3 (Kinovne) na Domove – malý plagát v rade
/// „Pokračovať v sledovaní“ (rozpozerané filmy; seriál ako jedna dlaždica – rozpozeraný diel) alebo „Novo pridané“
/// (filmy a celé seriály). Len texty a čísla (lacné porovnanie a kópia
/// pri každých údajoch Domova); plagát dá hostiteľ zvlášť ([`crate::Domov::nastav_plagat`]). Texty z údajov servera
/// sa zobrazia tak, ako prišli – do denníka nejdú.
#[derive(Debug, Clone, PartialEq)]
pub struct TitulDomova {
    /// identifikátor položky servera – OK otvorí jej detail (film, seriál; pri dlaždici seriálu v Pokračovať
    /// rozpozeraný diel)
    pub id: String,
    /// názov filmu či seriálu (pri dieli názov seriálu)
    pub nazov: String,
    /// druhý riadok pod názvom: rok filmu alebo označenie dielu „S01E02“
    pub podnazov: Option<String>,
    /// pozretá časť 0–1 (pásik na plagáte); `None` = bez pásika
    pub priebeh: Option<f32>,
    /// rodičovský zámok – plagát rozmazaný (ako v Kinovni)
    pub zamknute: bool,
    /// súbor je na serveri (chýbajúci = tlmená karta)
    pub dostupne: bool,
}

/// Zdroj médií.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhZdroja {
    /// USB zariadenie – kľúč alebo pevný disk (H242: text „USB zariadenie“)
    UsbKluc,
    Karta,
    DomacaSiet,
    Stiahnute,
}

impl DruhZdroja {
    /// Zdroje na Domove. Domáca sieť (server médií) má vlastnú dlaždicu a riadok v Nastaveniach – v Zdrojoch už
    /// nie je (jedna cesta, vlastník 6. 12.; F d6581ce); variant ostáva pre hostiteľa.
    pub const VSETKY: [DruhZdroja; 3] = [DruhZdroja::UsbKluc, DruhZdroja::Karta, DruhZdroja::Stiahnute];

    /// Ikona zdroja.
    pub fn ikona(self) -> Aplikacia {
        match self {
            DruhZdroja::UsbKluc => Aplikacia::UsbKluc,
            DruhZdroja::Karta => Aplikacia::Karta,
            DruhZdroja::DomacaSiet => Aplikacia::DomacaSiet,
            DruhZdroja::Stiahnute => Aplikacia::Stiahnute,
        }
    }
}

/// Údaje Domova od systému (A14). Mená v meninách dodá kalendár mien (A); jazyk textov rieši lokalizácia (R9).
/// Texty z údajov (názvy filmov, obec, mená) sa zobrazia tak, ako prišli.
#[derive(Debug, Clone, PartialEq)]
pub struct UdajeDomova {
    pub cas: Cas,
    pub datum: Datum,
    /// meniny v poradí podľa voľby kalendára mien (lokalizácia, R9) – prvá skupina sa zobrazí bez krajiny
    pub meniny: Vec<Meniny>,
    /// počasie: bez miesta (výzva „Počasie – nastaviť“), čaká na údaje alebo údaje
    pub pocasie: PocasieDomova,
    /// **H394:** rozpozerané filmy a diely z Kinovne (S3) v poradí jej radu „Pokračovať v sledovaní“; prázdne = rad
    /// sa nezobrazí (S3 nespárované, nič rozpozerané)
    pub pokracovanie: Vec<TitulDomova>,
    /// **H394:** novo pridané filmy a celé seriály z Kinovne v poradí pridania (rad „Novo pridané“); prázdne = rad sa
    /// nezobrazí
    pub novinky: Vec<TitulDomova>,
    /// pripojené zdroje (nepripojené sa zobrazia tlmene a nedajú sa otvoriť)
    pub zdroje: Vec<(DruhZdroja, bool)>,
    /// nainštalované aplikácie v poradí na Domove (bez „Všetky“ – tú pridá obrazovka)
    pub aplikacie: Vec<Aplikacia>,
}

/// Počasie na Domove.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum PocasieDomova {
    /// miesto nie je zadané → výzva „Počasie – nastaviť“ (OK otvorí výber miesta)
    #[default]
    Bez,
    /// miesto (obec) je zadané, údaje ešte nie sú – bez siete alebo bez času; OK otvorí výber miesta
    Caka(String),
    Udaje(Pocasie),
}

impl PocasieDomova {
    /// Údaje, ak sú.
    pub fn udaje(&self) -> Option<&Pocasie> {
        match self {
            PocasieDomova::Udaje(p) => Some(p),
            _ => None,
        }
    }
}

/// Udalosť pre obrazovku TV.
#[derive(Debug, Clone, PartialEq)]
pub enum Udalost {
    Kluc(Kluc),
    /// nová minúta (KLÍČ posiela raz za minútu – obrazovka nemá vlastný časovač)
    Minuta(Cas, Datum),
    /// nové údaje Domova (počasie, pokračovanie, zdroje, aplikácie)
    Udaje(Box<UdajeDomova>),
    /// nová stupnica TV – iný televízor (EDID) alebo voľba „veľkosť písma“; nad mierkou 1,2 usporiadanie po radoch
    Obrazovka(orchidea_vzhlad::miery::StupnicaTv),
}

/// Čo má systém urobiť po udalosti.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Akcia {
    /// nič sa nezmenilo – neprekresľovať (chladný systém)
    Nic,
    /// prekresliť oblasť obrazovky (body 1920 × 1080; pri 4K × 2)
    Prekresli(Obdlznik),
    /// spustiť aplikáciu (LÝRA, živá TV, fotografie, … aj Nastavenia, Stav krabičky, Aktualizácie)
    Spusti(Aplikacia),
    /// **H394:** plagát `i` z `UdajeDomova::pokracovanie` – hostiteľ otvorí detail titulu v Kinovni (zameraný
    /// „Pokračovať“; Späť → Domov). **H440:** len ☰ a Info na plagáte (OK a ▶ = [`Akcia::PokracujHned`])
    Pokracuj(usize),
    /// **H440 (posudok Fable 25. 12., bod 1 – pokračovanie na 1 stlačenie):** plagát `i` z
    /// `UdajeDomova::pokracovanie`, OK alebo ▶ – hostiteľ hneď pokračuje v prehrávaní od uloženej polohy (detail
    /// Kinovne je pod filmom; po filme detail, Späť → Domov). Zamknutý či chýbajúci titul – len detail
    PokracujHned(usize),
    /// **H394:** plagát `i` z `UdajeDomova::novinky` – detail filmu či seriálu v Kinovni (Späť → Domov)
    OtvorNovinku(usize),
    /// **H440:** plagát `i` z `UdajeDomova::novinky`, ▶ – prehrať od začiatku (seriál: diel vyberie server ako
    /// Prehrať v detaile seriálu); zamknutý či chýbajúci titul – len detail
    PrehrajNovinku(usize),
    /// **H440 (posudok Fable 25. 12., bod 3):** číslica na Domove – Živá TV so stanicou: 1–9 = 1.–9. obľúbená stanica
    /// (bez obľúbených, či keď ich je menej, stanica s tým číslom), 0 = posledná pozeraná stanica
    ZivaStanica(u8),
    /// **H440 (posudok Fable 25. 12., bod 4 – jedno okno vypnutia):** dlaždica Vypnúť pod správcom systému –
    /// hostiteľ požiada správcu o tú istú ponuku ako tlačidlo napájania a Nastavenia → Vypnúť krabičku (Vypnúť =
    /// pohotovosť · Reštartovať · Vypnúť obraz · Späť); bez správcu systému okno Domova ako doteraz
    PonukaVypnutia,
    OtvorZdroj(DruhZdroja),
    /// zoznam všetkých aplikácií
    VsetkyAplikacie,
    /// výber miesta pre počasie (prvé spustenie) alebo podrobnosti počasia
    Pocasie,
    PridatModul,
    /// vypnúť – **už potvrdené** v okne Domova („Vypnúť? Vypnúť / Zrušiť“); KLÍČ vypne obraz a TV dá do
    /// pohotovosti cez CEC
    Vypnut,
}

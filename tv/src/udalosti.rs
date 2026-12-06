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
    /// číslica 0–9 na ovládači (v zoznamoch skok na písmeno ako na klávesnici telefónu: 2 = a b c …)
    Cislica(u8),
    /// napísaný znak (USB klávesnica, číslice ovládača písané ako v SMS – prevod robí hostiteľ); len v poliach
    /// s textom
    Znak(char),
    /// zmazať posledný znak (Backspace)
    Zmaz,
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
}

/// Počasie pre zvolenú obec (len ak používateľ zadal miesto – inak sa nič neposiela).
#[derive(Debug, Clone, PartialEq)]
pub struct Pocasie {
    pub obec: String,
    pub teplota_c: i16,
    pub stav: StavPocasia,
    pub predpoved: Vec<DenPredpovede>,
}

/// Rozpozeraný film alebo diel – karta „Pokračovať v pozeraní“.
#[derive(Debug, Clone, PartialEq)]
pub struct Pokracovanie {
    pub nazov: String,
    /// pozretá časť 0–1
    pub postup: f32,
    /// zostávajúci čas v sekundách
    pub zostava_s: u32,
    /// náhľad – snímka z videa (0xRRGGBB, šírka, výška); `None` = náhľad ešte nie je
    pub nahlad: Option<(Vec<u32>, usize, usize)>,
}

/// Zdroj médií.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhZdroja {
    UsbKluc,
    Karta,
    DomacaSiet,
    Stiahnute,
}

impl DruhZdroja {
    pub const VSETKY: [DruhZdroja; 4] =
        [DruhZdroja::UsbKluc, DruhZdroja::Karta, DruhZdroja::DomacaSiet, DruhZdroja::Stiahnute];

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
    pub pokracovanie: Vec<Pokracovanie>,
    /// pripojené zdroje (nepripojené sa zobrazia tlmene a nedajú sa otvoriť)
    pub zdroje: Vec<(DruhZdroja, bool)>,
    /// nainštalované aplikácie v poradí na Domove (bez „Všetky“ – tú pridá obrazovka)
    pub aplikacie: Vec<Aplikacia>,
    /// H37 (A, 6. 12. 2026): aplikácia hybridného obrazu – dlaždica [`Aplikacia::Doplnok`] (súkromný doplnok
    /// vlastníka S2) s menom a ikonou z jej balíka na karte; `Some` práve vtedy, keď je dlaždica v `aplikacie`
    pub aplikacia_hybridu: Option<AplikaciaHybridu>,
}

/// H37 (A, 6. 12. 2026): meno a ikona aplikácie hybridného obrazu pre dlaždicu [`Aplikacia::Doplnok`] – KLÍČ ich
/// berie len z balíka aplikácie na karte (súbor `.desktop`: `Name`/`Name[jazyk]`, `Icon` → PNG podľa Icon Theme
/// Specification). **Súkromné:** meno ani ikona nejdú do záznamu (`{:?}` ukáže len áno/nie a rozmer ikony).
/// `OK` na dlaždici vráti `Akcia::Spusti(Aplikacia::Doplnok)`.
#[derive(Clone, PartialEq, Default)]
pub struct AplikaciaHybridu {
    /// meno aplikácie v jazyku Domova; `None` = ešte nie je známe (balík sa ešte nerozbalil) – všeobecné meno
    pub meno: Option<String>,
    /// ikona: body 0xAARRGGBB po riadkoch (alfa nenásobená farbou), šírka, výška – najviac 256 × 256;
    /// `None` = všeobecná ikona doplnku
    pub ikona: Option<(Vec<u32>, usize, usize)>,
}

impl std::fmt::Debug for AplikaciaHybridu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ikona = self.ikona.as_ref().map(|(_, w, h)| format!("{w}×{h}"));
        write!(f, "AplikaciaHybridu {{ meno: {}, ikona: {ikona:?} }}", self.meno.is_some())
    }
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
    /// pokračovať v pozeraní položky `i` z `UdajeDomova::pokracovanie`
    Pokracuj(usize),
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

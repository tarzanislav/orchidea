//! # Rozloženie fyzickej klávesnice (H414) – vrstva prekladu klávesov
//!
//! USB klávesnica pripojená ku krabičke (RPi, X96) posiela kódy klávesov jadra Linux (evdev). Táto vrstva ich
//! podľa zvoleného rozloženia ([`Rozlozenie`]: slovenské QWERTZ, české QWERTZ, anglické US QWERTY) preloží na
//! napísaný znak alebo akciu ([`Udalost`]):
//!
//! - **Shift, Caps Lock** – veľké písmená; Caps Lock na rade číslic SK/CZ dá veľké písmeno (Ľ Š Č …),
//!   Shift tam dá číslicu;
//! - **AltGr** (pravý Alt, alebo ľavý Ctrl + ľavý Alt) – symboly `@ { } [ ] \ | € # & < > $ ~` …;
//! - **mŕtve klávesy** ([`Mrtvy`]) – mäkčeň ˇ a dĺžeň ´ (kláves vpravo od „=“ / „´“), cez AltGr aj
//!   ¨ ^ ° ˘ ˛ ˙ ˝ ¸: znamienko + písmeno = zložený znak (ˇ + c = č), znamienko + medzera = samotné
//!   znamienko, znamienko + iný znak = oba znaky;
//! - **prepnutie rozloženia** – ľavý Alt + ľavý Shift → ďalšie rozloženie zo zoznamu povolených
//!   ([`Udalost::PrepniRozlozenie`]);
//! - **akcie** ([`Akcia`]) – Backspace, Enter, Esc, šípky, Delete, Home, End, Tab, Page Up/Down.
//!
//! Vrstva nemá vstup ani výstup – dostane (kód, hodnota) z udalosti `EV_KEY` a vráti udalosť. Pripojenie
//! k poliam textu a k nastaveniam opisuje `docs/klavesnica-rozlozenia.md`. Vlastný kód, bez `unsafe`.

pub mod kody;
mod mrtve;
mod tabulky;

#[cfg(test)]
mod skusky;

pub use mrtve::Mrtvy;
pub use tabulky::{Klaves, Symbol};

use crate::Jazyk;

/// Rozloženie fyzickej klávesnice. Ďalšie rozloženia sa pridajú ako nový variant a tabuľka v `tabulky.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rozlozenie {
    /// slovenské QWERTZ
    Sk,
    /// české QWERTZ
    Cz,
    /// anglické US QWERTY
    En,
}

impl Rozlozenie {
    /// Všetky rozloženia v poradí ponuky.
    pub const VSETKY: [Rozlozenie; 3] = [Rozlozenie::Sk, Rozlozenie::Cz, Rozlozenie::En];

    /// Kód do nastavenia (`sk`, `cz`, `en`).
    pub fn kod(self) -> &'static str {
        match self {
            Rozlozenie::Sk => "sk",
            Rozlozenie::Cz => "cz",
            Rozlozenie::En => "en",
        }
    }

    /// Rozloženie z kódu bez ohľadu na veľkosť písmen; prijme aj `cs` (čeština) a `us`.
    pub fn z_kodu(kod: &str) -> Option<Rozlozenie> {
        match kod.trim().to_ascii_lowercase().as_str() {
            "sk" => Some(Rozlozenie::Sk),
            "cz" | "cs" => Some(Rozlozenie::Cz),
            "en" | "us" => Some(Rozlozenie::En),
            _ => None,
        }
    }

    /// Skratka na medzerník a kláves 🌐 obrazovkovej klávesnice (`SK`, `CZ`, `EN`).
    pub fn skratka(self) -> &'static str {
        match self {
            Rozlozenie::Sk => "SK",
            Rozlozenie::Cz => "CZ",
            Rozlozenie::En => "EN",
        }
    }

    /// Meno rozloženia v jazyku prostredia (do nastavení).
    pub fn nazov(self, jazyk: Jazyk) -> &'static str {
        match (self, jazyk) {
            (Rozlozenie::Sk, Jazyk::Sk) => "slovenské (QWERTZ)",
            (Rozlozenie::Sk, Jazyk::Cs) => "slovenské (QWERTZ)",
            (Rozlozenie::Sk, Jazyk::En) => "Slovak (QWERTZ)",
            (Rozlozenie::Cz, Jazyk::Sk) => "české (QWERTZ)",
            (Rozlozenie::Cz, Jazyk::Cs) => "české (QWERTZ)",
            (Rozlozenie::Cz, Jazyk::En) => "Czech (QWERTZ)",
            (Rozlozenie::En, Jazyk::Sk) => "anglické (US QWERTY)",
            (Rozlozenie::En, Jazyk::Cs) => "anglické (US QWERTY)",
            (Rozlozenie::En, Jazyk::En) => "English (US QWERTY)",
        }
    }

    /// Predvolené povolené rozloženia podľa jazyka prostredia: rozloženie jazyka a angličtina na prepnutie.
    pub fn predvolene(jazyk: Jazyk) -> Vec<Rozlozenie> {
        match jazyk {
            Jazyk::Sk => vec![Rozlozenie::Sk, Rozlozenie::En],
            Jazyk::Cs => vec![Rozlozenie::Cz, Rozlozenie::En],
            Jazyk::En => vec![Rozlozenie::En],
        }
    }

    /// Zoznam z nastavenia (`sk,en`): neznáme kódy a opakovania vynechá; prázdny výsledok = `None`.
    pub fn zoznam_z_textu(text: &str) -> Option<Vec<Rozlozenie>> {
        let mut v = Vec::new();
        for r in text.split([',', ' ', ';']).filter_map(Rozlozenie::z_kodu) {
            if !v.contains(&r) {
                v.push(r);
            }
        }
        (!v.is_empty()).then_some(v)
    }

    /// Zoznam do nastavenia (`sk,en`).
    pub fn zoznam_na_text(zoznam: &[Rozlozenie]) -> String {
        zoznam.iter().map(|r| r.kod()).collect::<Vec<_>>().join(",")
    }

    /// Úrovne klávesu (bez modifikátora, Shift, AltGr) – aj na popisy obrazovkovej klávesnice.
    pub fn klaves(self, kod: u16) -> Option<Klaves> {
        tabulky::klaves(self, kod)
    }
}

/// Akcia klávesu, ktorý nepíše znak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Akcia {
    /// zmazať znak pred kurzorom
    Backspace,
    /// zmazať znak za kurzorom
    Delete,
    /// potvrdiť (Enter aj Enter na klávesnici čísel)
    Enter,
    /// zrušiť, späť
    Esc,
    /// ďalšie pole
    Tab,
    /// predošlé pole (Shift + Tab)
    TabSpat,
    Vlavo,
    Vpravo,
    Hore,
    Dole,
    /// začiatok riadku
    Home,
    /// koniec riadku
    End,
    StranaHore,
    StranaDole,
}

/// Výsledok stlačenia klávesu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Udalost {
    /// napísaný znak
    Znak(char),
    /// dva znaky naraz – mŕtvy kláves, ktorý sa s ďalším znakom nespojil (`ˇ` + `1` = `ˇ1`)
    DvaZnaky(char, char),
    /// mŕtvy kláves čaká na písmeno (pole môže ukázať znamienko ako nápovedu; nič sa nepíše)
    Mrtvy(Mrtvy),
    /// akcia (Backspace, Enter, šípky …)
    Akcia(Akcia),
    /// ľavý Alt + ľavý Shift: prepnuté na toto rozloženie (ďalšie v zozname povolených)
    PrepniRozlozenie(Rozlozenie),
}

impl Udalost {
    /// Napísaný text udalosti (`None` pri akcii, čakajúcom mŕtvom klávese a prepnutí).
    pub fn text(&self) -> Option<String> {
        match *self {
            Udalost::Znak(c) => Some(c.to_string()),
            Udalost::DvaZnaky(a, b) => Some([a, b].iter().collect()),
            _ => None,
        }
    }
}

/// **H420:** stav modifikátorov a Caps Locku v jednom bajte – správca systému (KLÍČ) ho sleduje zo všetkých
/// udalostí `EV_KEY` (stlačenie aj pustenie, [`Modifikatory::udalost`]) a posiela ho obrazovke spolu s každým
/// stlačením; obrazovka ním pred [`Klavesnica::spracuj`] nastaví [`Klavesnica::nastav_modifikatory`]. Stav ide
/// v správe, takže sa nestratí ani nezasekne, keď kláves pustíte na inej obrazovke alebo počas kreslenia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Modifikatory(pub u8);

impl Modifikatory {
    pub const SHIFT_L: u8 = 1;
    pub const SHIFT_R: u8 = 2;
    pub const CTRL_L: u8 = 4;
    pub const CTRL_R: u8 = 8;
    pub const ALT_L: u8 = 16;
    /// pravý Alt
    pub const ALTGR: u8 = 32;
    pub const CAPS: u8 = 64;
    /// Všetky platné bity.
    pub const VSETKY: u8 = 127;

    /// Bit modifikátora klávesu (`None` – kláves nie je modifikátor; Caps Lock je prepínač, nie modifikátor).
    pub fn bit(kod: u16) -> Option<u8> {
        Some(match kod {
            kody::LEFTSHIFT => Self::SHIFT_L,
            kody::RIGHTSHIFT => Self::SHIFT_R,
            kody::LEFTCTRL => Self::CTRL_L,
            kody::RIGHTCTRL => Self::CTRL_R,
            kody::LEFTALT => Self::ALT_L,
            kody::RIGHTALT => Self::ALTGR,
            _ => return None,
        })
    }

    /// Je kláves modifikátor alebo Caps Lock (nepíše, len mení stav)?
    pub fn je_modifikator(kod: u16) -> bool {
        Self::bit(kod).is_some() || kod == kody::CAPSLOCK
    }

    /// Zmena stavu udalosťou `EV_KEY` (hodnota 0 = pustený, 1 = stlačený, 2 = opakovanie – nemení nič).
    pub fn udalost(&mut self, kod: u16, hodnota: i32) {
        if let Some(b) = Self::bit(kod) {
            match hodnota {
                kody::STLACENY => self.0 |= b,
                kody::PUSTENY => self.0 &= !b,
                _ => {}
            }
        } else if kod == kody::CAPSLOCK && hodnota == kody::STLACENY {
            self.0 ^= Self::CAPS;
        }
    }

    pub fn ma(self, bit: u8) -> bool {
        self.0 & bit != 0
    }
}

/// Stav klávesnice: povolené rozloženia, modifikátory, Caps Lock a čakajúci mŕtvy kláves.
#[derive(Debug, Clone)]
pub struct Klavesnica {
    povolene: Vec<Rozlozenie>,
    aktualne: usize,
    shift_l: bool,
    shift_r: bool,
    ctrl_l: bool,
    ctrl_r: bool,
    alt_l: bool,
    altgr: bool,
    caps: bool,
    mrtvy: Option<Mrtvy>,
}

impl Klavesnica {
    /// Klávesnica so zoznamom povolených rozložení (prvé je aktívne). Prázdny zoznam = len anglické.
    pub fn new(povolene: &[Rozlozenie]) -> Klavesnica {
        let mut v: Vec<Rozlozenie> = Vec::new();
        for &r in povolene {
            if !v.contains(&r) {
                v.push(r);
            }
        }
        if v.is_empty() {
            v.push(Rozlozenie::En);
        }
        Klavesnica {
            povolene: v,
            aktualne: 0,
            shift_l: false,
            shift_r: false,
            ctrl_l: false,
            ctrl_r: false,
            alt_l: false,
            altgr: false,
            caps: false,
            mrtvy: None,
        }
    }

    /// Aktívne rozloženie.
    pub fn rozlozenie(&self) -> Rozlozenie {
        self.povolene[self.aktualne]
    }

    /// Povolené rozloženia v poradí prepínania.
    pub fn povolene(&self) -> &[Rozlozenie] {
        &self.povolene
    }

    /// Nastaví aktívne rozloženie (napr. kláves 🌐 alebo ponuka); ak nebolo povolené, pridá sa na koniec.
    pub fn nastav_rozlozenie(&mut self, r: Rozlozenie) {
        self.mrtvy = None;
        if let Some(i) = self.povolene.iter().position(|&p| p == r) {
            self.aktualne = i;
        } else {
            self.povolene.push(r);
            self.aktualne = self.povolene.len() - 1;
        }
    }

    /// Prepne na ďalšie povolené rozloženie (dookola) a vráti ho.
    pub fn dalsie_rozlozenie(&mut self) -> Rozlozenie {
        self.mrtvy = None;
        self.aktualne = (self.aktualne + 1) % self.povolene.len();
        self.rozlozenie()
    }

    /// Je zapnutý Caps Lock (napr. pre kontrolku na klávesnici).
    pub fn caps_lock(&self) -> bool {
        self.caps
    }

    /// Čakajúci mŕtvy kláves (znamienko, ktoré sa spojí s ďalším písmenom).
    pub fn cakajuci_mrtvy(&self) -> Option<Mrtvy> {
        self.mrtvy
    }

    /// Zabudne stlačené modifikátory a čakajúci mŕtvy kláves (odpojenie klávesnice, strata zamerania poľa).
    /// Caps Lock ostane.
    pub fn zrus(&mut self) {
        let (caps, aktualne) = (self.caps, self.aktualne);
        // poradie povolených ostáva, aktívne rozloženie tiež
        *self = Klavesnica { caps, aktualne, ..Klavesnica::new(&self.povolene) };
    }

    /// **H420:** stav modifikátorov a Caps Locku.
    pub fn modifikatory(&self) -> Modifikatory {
        let mut m = 0;
        for (b, bit) in [
            (self.shift_l, Modifikatory::SHIFT_L),
            (self.shift_r, Modifikatory::SHIFT_R),
            (self.ctrl_l, Modifikatory::CTRL_L),
            (self.ctrl_r, Modifikatory::CTRL_R),
            (self.alt_l, Modifikatory::ALT_L),
            (self.altgr, Modifikatory::ALTGR),
            (self.caps, Modifikatory::CAPS),
        ] {
            if b {
                m |= bit;
            }
        }
        Modifikatory(m)
    }

    /// **H420:** nastaví modifikátory a Caps Lock zo stavu, ktorý poslal správca systému pred stlačením klávesu.
    /// Prepnutie rozloženia (ľavý Alt + ľavý Shift) to nespustí – to len stlačenie modifikátora v [`Self::spracuj`].
    pub fn nastav_modifikatory(&mut self, m: Modifikatory) {
        self.shift_l = m.ma(Modifikatory::SHIFT_L);
        self.shift_r = m.ma(Modifikatory::SHIFT_R);
        self.ctrl_l = m.ma(Modifikatory::CTRL_L);
        self.ctrl_r = m.ma(Modifikatory::CTRL_R);
        self.alt_l = m.ma(Modifikatory::ALT_L);
        self.altgr = m.ma(Modifikatory::ALTGR);
        self.caps = m.ma(Modifikatory::CAPS);
    }

    /// **H420:** stlačenie klávesu so stavom modifikátorov **pred** ním (ako ho poslal správca systému):
    /// [`Self::nastav_modifikatory`] a [`Self::spracuj`] s hodnotou 1. Caps Lock sa tu neprepína – jeho stav je
    /// už v `m` (správca systému ho prepne sám).
    pub fn stlac(&mut self, kod: u16, m: Modifikatory) -> Option<Udalost> {
        self.nastav_modifikatory(m);
        if kod == kody::CAPSLOCK {
            self.caps = !m.ma(Modifikatory::CAPS);
            return None;
        }
        self.spracuj(kod, kody::STLACENY)
    }

    fn shift(&self) -> bool {
        self.shift_l || self.shift_r
    }

    /// AltGr: pravý Alt alebo ľavý Ctrl + ľavý Alt (klávesnice bez AltGr).
    fn altgr_drzany(&self) -> bool {
        self.altgr || (self.ctrl_l && self.alt_l)
    }

    /// Spracuje udalosť `EV_KEY` (kód klávesu evdev, hodnota 0 = pustený, 1 = stlačený, 2 = opakovanie).
    pub fn spracuj(&mut self, kod: u16, hodnota: i32) -> Option<Udalost> {
        let stlaceny = hodnota != kody::PUSTENY;
        // modifikátory – menia stav pri stlačení a pustení, opakovanie ignorujú
        let modifikator = match kod {
            kody::LEFTSHIFT => Some(&mut self.shift_l),
            kody::RIGHTSHIFT => Some(&mut self.shift_r),
            kody::LEFTCTRL => Some(&mut self.ctrl_l),
            kody::RIGHTCTRL => Some(&mut self.ctrl_r),
            kody::LEFTALT => Some(&mut self.alt_l),
            kody::RIGHTALT => Some(&mut self.altgr),
            _ => None,
        };
        if let Some(stav) = modifikator {
            let nove = hodnota == kody::STLACENY && !*stav;
            *stav = stlaceny;
            // ľavý Alt + ľavý Shift: prepnutie pri stlačení druhého z nich (bez Ctrl – to je AltGr)
            let par = (kod == kody::LEFTSHIFT && self.alt_l) || (kod == kody::LEFTALT && self.shift_l);
            if nove && par && !self.ctrl_l && !self.ctrl_r && self.povolene.len() > 1 {
                return Some(Udalost::PrepniRozlozenie(self.dalsie_rozlozenie()));
            }
            return None;
        }
        if hodnota == kody::PUSTENY {
            return None;
        }
        if kod == kody::CAPSLOCK {
            if hodnota == kody::STLACENY {
                self.caps = !self.caps;
            }
            return None;
        }
        if let Some(a) = self.akcia(kod) {
            // Backspace a Esc pri čakajúcom mŕtvom klávese len zrušia znamienko
            if self.mrtvy.take().is_some() && matches!(a, Akcia::Backspace | Akcia::Esc) {
                return None;
            }
            return Some(Udalost::Akcia(a));
        }
        let altgr = self.altgr_drzany();
        // Ctrl alebo ľavý Alt (bez AltGr) – skratka, nie písanie
        if !altgr && (self.ctrl_l || self.ctrl_r || self.alt_l) {
            return None;
        }
        let r = self.rozlozenie();
        let symbol = if let Some(c) = tabulky::klavesnica_cisel(r, kod) {
            Symbol::Znak(c)
        } else {
            vyber_uroven(&tabulky::klaves(r, kod)?, self.shift(), altgr, self.caps)?
        };
        Some(self.napis(symbol))
    }

    fn akcia(&self, kod: u16) -> Option<Akcia> {
        Some(match kod {
            kody::BACKSPACE => Akcia::Backspace,
            kody::DELETE => Akcia::Delete,
            kody::ENTER | kody::KPENTER => Akcia::Enter,
            kody::ESC => Akcia::Esc,
            kody::TAB if self.shift() => Akcia::TabSpat,
            kody::TAB => Akcia::Tab,
            kody::LEFT => Akcia::Vlavo,
            kody::RIGHT => Akcia::Vpravo,
            kody::UP => Akcia::Hore,
            kody::DOWN => Akcia::Dole,
            kody::HOME => Akcia::Home,
            kody::END => Akcia::End,
            kody::PAGEUP => Akcia::StranaHore,
            kody::PAGEDOWN => Akcia::StranaDole,
            _ => return None,
        })
    }

    /// Spojí symbol s čakajúcim mŕtvym klávesom.
    fn napis(&mut self, s: Symbol) -> Udalost {
        match (self.mrtvy.take(), s) {
            (None, Symbol::Znak(c)) => Udalost::Znak(c),
            (None, Symbol::Mrtvy(m)) => {
                self.mrtvy = Some(m);
                Udalost::Mrtvy(m)
            }
            // rovnaké znamienko dvakrát = samotné znamienko; iné = prvé sa napíše, druhé čaká
            (Some(p), Symbol::Mrtvy(m)) => {
                if p != m {
                    self.mrtvy = Some(m);
                }
                Udalost::Znak(p.znak())
            }
            (Some(p), Symbol::Znak(' ')) => Udalost::Znak(p.znak()),
            (Some(p), Symbol::Znak(c)) => match p.zloz(c) {
                Some(z) => Udalost::Znak(z),
                None => Udalost::DvaZnaky(p.znak(), c),
            },
        }
    }
}

/// Úroveň klávesu podľa Shiftu, AltGr a Caps Locku.
///
/// Caps Lock pôsobí len na klávesy, ktorých základný znak je malé písmeno: pri písmenovom klávese (so Shiftom
/// veľké to isté písmeno) Caps Lock obráti Shift; pri klávese radu číslic SK/CZ (`ľ`/`2`) dá Caps Lock veľké
/// písmeno (`Ľ`) a Shift ostane číslicou. AltGr Caps Lock nemení.
fn vyber_uroven(k: &Klaves, shift: bool, altgr: bool, caps: bool) -> Option<Symbol> {
    if altgr {
        return k.altgr;
    }
    if caps
        && let Symbol::Znak(z) = k.zakladny
        && z.is_lowercase()
    {
        let velke = Symbol::Znak(mrtve::velke(z));
        if k.shift == velke {
            return Some(if shift { k.zakladny } else { velke });
        }
        if !shift {
            return Some(velke);
        }
    }
    Some(if shift { k.shift } else { k.zakladny })
}

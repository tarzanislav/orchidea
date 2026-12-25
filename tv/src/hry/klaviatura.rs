//! **Klaviatúra** (H435, návrh `docs/lyra-hra-klaviatura.md`) – prvá hra na spoločnom rámci: model obrazovky
//! a kreslenie. Zvuk (syntéza klavíra, sprievod) robí hudobný stroj `lyra-klaviatura` u hostiteľa: obrazovka mu
//! posiela [`PrikazKlaviatury`] (stlač, pusti) a hostiteľ jej posiela klávesy USB klávesnice (kód evdev, stlačený
//! alebo pustený), klávesy ovládača a tiky času počas hry v rytme a ukážky.
//!
//! - **Štýl Maják** (kap. 4.3) – nič nepadá; svieti kláves, ktorý je na rade (pokojná žiara a veľký tvar nad ním),
//!   ďalší slabšie; prekreslí sa len pri zmene (pri čakaní 0 snímok/s). Predvolený pre Pokojné tempo.
//! - **Tón má farbu aj tvar** (WCAG 1.4.1 – farba nikdy sama): tvar podľa mena tónu (c kruh, d štvorec, e trojuholník,
//!   f kosoštvorec, g päťuholník, a šesťuholník, h hviezda), farba podľa výšky (12 odtieňov, vlastný výpočet HSL).
//! - Mená tónov podľa zvyklostí SR a ČR (H, B = h znížené), voliteľne.
//! - **Pochvala bez trestu:** chybný kláves zahrá tichšie, nota čaká ďalej; výsledok vždy pozitívny (nikdy „chyba“).
//! - Ovládač: šípky ◀ ▶ vyberú kláves, OK ho zahrá; s voľbou „jedno tlačidlo“ OK zahrá ďalší tón piesne.

use std::collections::BTreeSet;

use super::profil::Profil;
use super::ramec::{Faza, Odozva, Ramec};
use crate::kreslenie::Vzhlad;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use lyra_klaviatura::abc::{Nota, Skladba};
use lyra_klaviatura::hra::{self, HraVRytme, NotaCaka, Odpoved, OknaPresnosti, Zasah};
use lyra_klaviatura::klavesy::{Klavesnica, Udalost as UdalostKlavesu};
use orchidea_pismo::{DOLE, Farba, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::rozstup_riadkov;

const H: f32 = 1080.0;
/// Sila úderu USB klávesnice (bez snímača sily) a tichší chybný tón.
pub const SILA: u8 = 90;
pub const SILA_INAK: u8 = 55;
/// Najmenej bielych klávesov na obraze (dve oktávy) a najviac (štyri).
const NAJMENEJ_BIELYCH: usize = 15;
const NAJVIAC_BIELYCH: usize = 29;

/// Obrazový štýl.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Styl {
    /// svietiaci kláves, bez pohybu (predvolený pre Pokojné tempo)
    #[default]
    Majak,
    /// padajúce noty – pás s dĺžkou noty padá ku klaviatúre (predvolený pre ostatné profily)
    DazdNot,
}

/// Dážď nôt: koľko ms dopredu je vidieť (výška pásma).
pub const NAHLAD_MS: f64 = 2_500.0;

/// Režim hry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rezim {
    /// nota čaká na správny kláves, bez času
    NotaCaka,
    /// noty idú v rytme, hodnotenie Perfektne / Dobre / Vedľa
    VRytme,
}

/// Príkaz pre hostiteľa (zvuk).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrikazKlaviatury {
    Stlac { nota: u8, sila: u8 },
    Pusti { nota: u8 },
}

/// Odozva obrazovky na vstup.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct OdozvaKlaviatury {
    pub zvuk: Vec<PrikazKlaviatury>,
    /// prekresliť obrazovku
    pub prekreslit: bool,
    /// hra skončila – späť do záložky Hry
    pub odchod: bool,
}

/// Tvar tónu podľa mena (trieda výšky 0–11; posuvky majú tvar základného tónu).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tvar {
    Kruh,
    Stvorec,
    Trojuholnik,
    Kosostvorec,
    Patuholnik,
    Sestuholnik,
    Hviezda,
}

/// Biela trieda výšky (0–11) → poradie písmena c d e f g a h.
fn pismeno(pc: u8) -> usize {
    [0, 0, 1, 1, 2, 3, 3, 4, 4, 5, 5, 6][(pc % 12) as usize]
}

pub fn tvar(nota: u8) -> Tvar {
    [
        Tvar::Kruh,
        Tvar::Stvorec,
        Tvar::Trojuholnik,
        Tvar::Kosostvorec,
        Tvar::Patuholnik,
        Tvar::Sestuholnik,
        Tvar::Hviezda,
    ][pismeno(nota % 12)]
}

/// Je kláves čierny?
pub fn cierny(nota: u8) -> bool {
    matches!(nota % 12, 1 | 3 | 6 | 8 | 10)
}

/// Meno tónu podľa zvyklostí SR a ČR (c, cis, d … b, h) – na klávesy veľkým písmenom.
pub fn meno(nota: u8) -> &'static str {
    ["C", "Cis", "D", "Dis", "E", "F", "Fis", "G", "Gis", "A", "B", "H"][(nota % 12) as usize]
}

/// Farba tónu: odtieň po 30° podľa triedy výšky (HSL, sýtosť 0,55, svetlosť 0,66 – tlmené, nie sýta červená).
pub fn farba(nota: u8) -> Farba {
    let h = f32::from(nota % 12) * 30.0;
    let (s, l) = (0.55f32, 0.66f32);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let k = |v: f32| (((v + m) * 255.0).round() as u32).min(255);
    (k(r) << 16) | (k(g) << 8) | k(b)
}

/// Nakreslí tvar so stredom (cx, cy) a polomerom r.
pub fn kresli_tvar(k: &mut Kreslic, t: Tvar, cx: f32, cy: f32, r: f32, f: Farba) {
    let mnohouholnik = |k: &mut Kreslic, n: usize, r: f32, otocenie: f32| {
        let body: Vec<(f32, f32)> = (0..n)
            .map(|i| {
                let u = otocenie + i as f32 * std::f32::consts::TAU / n as f32;
                (cx + r * u.sin(), cy - r * u.cos())
            })
            .collect();
        k.mnohouholnik(&body, f);
    };
    match t {
        Tvar::Kruh => k.kruh(cx, cy, r, f),
        Tvar::Stvorec => k.obdlznik(cx - 0.8 * r, cy - 0.8 * r, 1.6 * r, 1.6 * r, 0.0, f),
        Tvar::Trojuholnik => mnohouholnik(k, 3, 1.1 * r, 0.0),
        Tvar::Kosostvorec => mnohouholnik(k, 4, 1.05 * r, 0.0),
        Tvar::Patuholnik => mnohouholnik(k, 5, r, 0.0),
        Tvar::Sestuholnik => mnohouholnik(k, 6, r, std::f32::consts::FRAC_PI_6),
        Tvar::Hviezda => {
            let body: Vec<(f32, f32)> = (0..10)
                .map(|i| {
                    let u = i as f32 * std::f32::consts::TAU / 10.0;
                    let rr = if i % 2 == 0 { 1.15 * r } else { 0.5 * r };
                    (cx + rr * u.sin(), cy - rr * u.cos())
                })
                .collect();
            k.mnohouholnik(&body, f);
        }
    }
}

/// Rozsah klaviatúry na obraze: od c pod najnižším tónom, aspoň dve oktávy, najviac štyri.
pub fn rozsah(melodia: &[Nota]) -> (u8, u8) {
    let (mut od, mut po) = melodia.iter().fold((60u8, 60u8), |(a, b), n| (a.min(n.nota), b.max(n.nota)));
    if melodia.is_empty() {
        po = 83;
    }
    od = od - od % 12;
    let biele = |od: u8, po: u8| (od..=po).filter(|n| !cierny(*n)).count();
    while biele(od, po) < NAJMENEJ_BIELYCH {
        po += 1;
    }
    while cierny(po) {
        po += 1;
    }
    while biele(od, po) > NAJVIAC_BIELYCH && po > od {
        po -= 1;
    }
    (od, po)
}

/// Riadok úvodu (voľby pred hrou).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RiadokUvodu {
    Skladba,
    Profil,
    Styl,
    Rychlost,
    MenaTonov,
    Zacat,
}

impl RiadokUvodu {
    pub const VSETKY: [RiadokUvodu; 6] = [
        RiadokUvodu::Skladba,
        RiadokUvodu::Profil,
        RiadokUvodu::Styl,
        RiadokUvodu::Rychlost,
        RiadokUvodu::MenaTonov,
        RiadokUvodu::Zacat,
    ];
}

/// Obrazovka Klaviatúry.
#[derive(Clone, Debug)]
pub struct Klaviatura {
    stupnica: StupnicaTv,
    ramec: Ramec,
    skladby: Vec<Skladba>,
    vyber_skladby: usize,
    profil: Profil,
    profil_zamknuty: bool,
    rychlost: u8,
    riadok: RiadokUvodu,
    rezim: Rezim,
    styl: Styl,
    jedno_tlacidlo: bool,
    mena_tonov: bool,
    skladba: Skladba,
    melodia: Vec<Nota>,
    ms_na_tik: f64,
    rozsah: (u8, u8),
    klavesnica: Klavesnica,
    stlacene: BTreeSet<u8>,
    vyber: u8,
    drzana_ovladacom: Option<u8>,
    nota_caka: NotaCaka,
    rytmus: HraVRytme,
    cas_ms: f64,
    posledny_zasah: Option<Zasah>,
}

impl Klaviatura {
    /// Hra so zoznamom skladieb (vyberie sa na úvode); režim a štýl podľa profilu (Pokojné tempo = nota čaká
    /// a Maják). `rychlost` v percentách sa obmedzí na rozsah profilu.
    pub fn nova(st: StupnicaTv, skladby: Vec<Skladba>, profil: Profil, rychlost: u8) -> Klaviatura {
        let mut skladby = skladby;
        if skladby.is_empty() {
            skladby.push(Skladba::default());
        }
        let mut h = Klaviatura {
            stupnica: st,
            ramec: Ramec::novy(st),
            skladba: skladby[0].clone(),
            skladby,
            vyber_skladby: 0,
            profil,
            profil_zamknuty: false,
            rychlost,
            riadok: RiadokUvodu::Zacat,
            rezim: Rezim::NotaCaka,
            styl: if profil.nota_caka() { Styl::Majak } else { Styl::DazdNot },
            jedno_tlacidlo: false,
            mena_tonov: true,
            melodia: Vec::new(),
            ms_na_tik: 1.0,
            rozsah: (60, 84),
            klavesnica: Klavesnica::default(),
            stlacene: BTreeSet::new(),
            vyber: 60,
            drzana_ovladacom: None,
            nota_caka: NotaCaka::nova(&[], false),
            rytmus: HraVRytme::nova(&[], 1.0, OknaPresnosti::ZS, 0.0),
            cas_ms: 0.0,
            posledny_zasah: None,
        };
        h.priprav();
        h
    }

    /// Pripraví hru podľa volieb úvodu (skladba, profil, rýchlosť).
    fn priprav(&mut self) {
        self.skladba = self.skladby[self.vyber_skladby.min(self.skladby.len() - 1)].clone();
        self.melodia = hra::melodia(&self.skladba.noty);
        let (od, po) = self.profil.tempo_percent();
        self.rychlost = self.rychlost.clamp(od, po);
        self.ms_na_tik = hra::ms_na_tik(self.skladba.tempo, f64::from(self.rychlost) / 100.0);
        let okna = if matches!(self.profil, Profil::Zaklad) { OknaPresnosti::ZS } else { OknaPresnosti::SS };
        self.rezim = if self.profil.nota_caka() { Rezim::NotaCaka } else { Rezim::VRytme };
        self.nota_caka = NotaCaka::nova(&self.melodia, false);
        self.rytmus = HraVRytme::nova(&self.melodia, self.ms_na_tik, okna, 0.0);
        self.rozsah = rozsah(&self.melodia);
        self.vyber = self.melodia.first().map_or(60, |n| n.nota);
        self.stlacene.clear();
        self.drzana_ovladacom = None;
        self.cas_ms = 0.0;
        self.posledny_zasah = None;
    }

    /// Učiteľ alebo rodič zamkol profil (riadok profilu sa nedá meniť).
    pub fn zamkni_profil(&mut self, zamknuty: bool) {
        self.profil_zamknuty = zamknuty;
    }

    pub fn profil(&self) -> Profil {
        self.profil
    }

    pub fn rychlost(&self) -> u8 {
        self.rychlost
    }

    pub fn riadok(&self) -> RiadokUvodu {
        self.riadok
    }

    /// Názov vybranej skladby.
    pub fn nazov_skladby(&self) -> &str {
        &self.skladby[self.vyber_skladby].nazov
    }

    /// Text riadku úvodu.
    pub fn text_riadku(&self, r: RiadokUvodu, j: Jazyk) -> String {
        match r {
            RiadokUvodu::Skladba => {
                texty::text(j, "hry.klaviatura.skladba").replace("{nazov}", self.nazov_skladby())
            }
            RiadokUvodu::Profil => texty::text(j, "hry.klaviatura.profil")
                .replace("{profil}", texty::text(j, self.profil.kluc_textu())),
            RiadokUvodu::Styl => texty::text(j, "hry.klaviatura.styl").replace(
                "{styl}",
                texty::text(
                    j,
                    match self.styl {
                        Styl::Majak => "hry.klaviatura.styl_majak",
                        Styl::DazdNot => "hry.klaviatura.styl_dazd",
                    },
                ),
            ),
            RiadokUvodu::Rychlost => texty::text(j, "hry.klaviatura.rychlost").replace(
                "{p}",
                &self
                    .rychlost
                    .clamp(self.profil.tempo_percent().0, self.profil.tempo_percent().1)
                    .to_string(),
            ),
            RiadokUvodu::MenaTonov => texty::text(j, "hry.klaviatura.mena")
                .replace("{ano}", texty::text(j, if self.mena_tonov { "hry.ano" } else { "hry.nie" })),
            RiadokUvodu::Zacat => texty::text(j, "hry.klaviatura.zacat").to_string(),
        }
    }

    /// Zmena hodnoty riadku úvodu šípkou (`vpravo` = ďalšia).
    fn zmen(&mut self, vpravo: bool) -> bool {
        let krok = |i: usize, n: usize| if vpravo { (i + 1) % n } else { (i + n - 1) % n };
        match self.riadok {
            RiadokUvodu::Skladba => {
                let n = self.skladby.len();
                self.vyber_skladby = krok(self.vyber_skladby, n);
                n > 1
            }
            RiadokUvodu::Profil if !self.profil_zamknuty => {
                let v = Profil::VSETKY;
                let i = v.iter().position(|&p| p == self.profil).unwrap_or(1);
                self.profil = v[krok(i, v.len())];
                self.styl = if self.profil.nota_caka() { Styl::Majak } else { Styl::DazdNot };
                let (od, po) = self.profil.tempo_percent();
                self.rychlost = self.rychlost.clamp(od, po);
                true
            }
            RiadokUvodu::Styl => {
                self.styl = if self.styl == Styl::Majak { Styl::DazdNot } else { Styl::Majak };
                true
            }
            RiadokUvodu::Rychlost => {
                let (od, po) = self.profil.tempo_percent();
                let nova =
                    if vpravo { self.rychlost.saturating_add(10) } else { self.rychlost.saturating_sub(10) };
                let nova = nova.clamp(od, po);
                let zmena = nova != self.rychlost;
                self.rychlost = nova;
                zmena
            }
            RiadokUvodu::MenaTonov => {
                self.mena_tonov = !self.mena_tonov;
                true
            }
            RiadokUvodu::Profil | RiadokUvodu::Zacat => false,
        }
    }

    pub fn faza(&self) -> Faza {
        self.ramec.faza()
    }

    pub fn rezim(&self) -> Rezim {
        self.rezim
    }

    pub fn rozsah(&self) -> (u8, u8) {
        self.rozsah
    }

    /// Beží čas (hostiteľ posiela tiky)? Len v rytme počas kola a mimo pauzy.
    pub fn potrebuje_tiky(&self) -> bool {
        self.rezim == Rezim::VRytme && self.ramec.faza() == Faza::Kolo && !self.ramec.v_pauze()
    }

    pub fn styl(&self) -> Styl {
        self.styl
    }

    pub fn nastav_styl(&mut self, s: Styl) {
        self.styl = s;
    }

    /// Ovládanie jedným tlačidlom (každé OK zahrá ďalší tón piesne).
    pub fn nastav_jedno_tlacidlo(&mut self, zap: bool) {
        self.jedno_tlacidlo = zap;
    }

    pub fn nastav_mena_tonov(&mut self, zap: bool) {
        self.mena_tonov = zap;
    }

    /// Tón, ktorý je na rade (Maják), a tón za ním.
    pub fn na_rade(&self) -> (Option<u8>, Option<u8>) {
        match self.rezim {
            Rezim::NotaCaka => {
                let (i, _) = self.nota_caka.pozicia();
                (self.melodia.get(i).map(|n| n.nota), self.melodia.get(i + 1).map(|n| n.nota))
            }
            Rezim::VRytme => {
                let okno = 120.0;
                let i = self
                    .melodia
                    .iter()
                    .position(|n| n.zaciatok as f64 * self.ms_na_tik + okno >= self.cas_ms);
                match i {
                    Some(i) => (Some(self.melodia[i].nota), self.melodia.get(i + 1).map(|n| n.nota)),
                    None => (None, None),
                }
            }
        }
    }

    /// Poradie tónu, ktorý je na rade, a počet tónov.
    pub fn pozicia(&self) -> (usize, usize) {
        match self.rezim {
            Rezim::NotaCaka => self.nota_caka.pozicia(),
            Rezim::VRytme => {
                let n = self.melodia.len();
                let i = self
                    .melodia
                    .iter()
                    .position(|x| x.zaciatok as f64 * self.ms_na_tik + 120.0 >= self.cas_ms);
                (i.unwrap_or(n), n)
            }
        }
    }

    fn zacni(&mut self) {
        self.ramec.nastav_fazu(Faza::Kolo);
        self.cas_ms = 0.0;
    }

    fn koniec(&mut self, o: &mut OdozvaKlaviatury) {
        for n in std::mem::take(&mut self.stlacene) {
            o.zvuk.push(PrikazKlaviatury::Pusti { nota: n });
        }
        if let Some(n) = self.drzana_ovladacom.take() {
            o.zvuk.push(PrikazKlaviatury::Pusti { nota: n });
        }
        self.ramec.nastav_fazu(Faza::Vysledok);
        o.prekreslit = true;
    }

    /// Zahraný tón (USB klávesnica alebo ovládač) – zvuk a hodnotenie.
    fn zahraj(&mut self, nota: u8, o: &mut OdozvaKlaviatury) {
        if self.ramec.faza() != Faza::Kolo {
            o.zvuk.push(PrikazKlaviatury::Stlac { nota, sila: SILA });
            return;
        }
        match self.rezim {
            Rezim::NotaCaka => {
                let odp = self.nota_caka.stlac(nota);
                let sila = if odp == Odpoved::Inak { SILA_INAK } else { SILA };
                o.zvuk.push(PrikazKlaviatury::Stlac { nota, sila });
                o.prekreslit = true;
                if odp == Odpoved::Koniec {
                    self.koniec(o);
                }
            }
            Rezim::VRytme => {
                o.zvuk.push(PrikazKlaviatury::Stlac { nota, sila: SILA });
                self.posledny_zasah = Some(self.rytmus.stlac(self.cas_ms, nota));
                o.prekreslit = true;
            }
        }
    }

    /// Kláves USB klávesnice (kód evdev); `stlaceny` = stlačenie, inak pustenie.
    pub fn klaves(&mut self, kod: u16, stlaceny: bool) -> OdozvaKlaviatury {
        let mut o = OdozvaKlaviatury::default();
        if self.ramec.v_pauze() {
            return o;
        }
        if stlaceny {
            match self.klavesnica.stlac(kod) {
                Some(UdalostKlavesu::Ton(n)) => {
                    if self.stlacene.insert(n) {
                        self.zahraj(n, &mut o);
                        o.prekreslit = true;
                    }
                }
                Some(UdalostKlavesu::Oktava(_)) => o.prekreslit = true,
                None => {}
            }
        } else if let Some(n) = self.klavesnica.ton(kod)
            && self.stlacene.remove(&n)
        {
            o.zvuk.push(PrikazKlaviatury::Pusti { nota: n });
            o.prekreslit = true;
        }
        o
    }

    /// Kláves ovládača.
    pub fn kluc(&mut self, k: Kluc, j: Jazyk) -> OdozvaKlaviatury {
        let mut o = OdozvaKlaviatury::default();
        match self.ramec.kluc(k, j) {
            Odozva::Skonci => {
                self.koniec(&mut o);
                o.odchod = true;
            }
            Odozva::Pauza => {
                // pauza: všetko stíchne
                for n in std::mem::take(&mut self.stlacene) {
                    o.zvuk.push(PrikazKlaviatury::Pusti { nota: n });
                }
                if let Some(n) = self.drzana_ovladacom.take() {
                    o.zvuk.push(PrikazKlaviatury::Pusti { nota: n });
                }
                o.prekreslit = true;
            }
            Odozva::Pohyb | Odozva::Pokracuj => o.prekreslit = true,
            Odozva::Nic => {}
            Odozva::Hra(k) => match (self.ramec.faza(), k) {
                (Faza::Uvod, Kluc::Ok) | (Faza::Vysledok, Kluc::Ok) => {
                    // začať (z ktoréhokoľvek riadku úvodu) alebo znova s tými istými voľbami
                    self.priprav();
                    self.zacni();
                    o.prekreslit = true;
                }
                (Faza::Uvod, Kluc::Hore | Kluc::Dole) => {
                    let v = RiadokUvodu::VSETKY;
                    let i = v.iter().position(|&r| r == self.riadok).unwrap_or(0);
                    let nove = if k == Kluc::Hore { i.saturating_sub(1) } else { (i + 1).min(v.len() - 1) };
                    o.prekreslit = nove != i;
                    self.riadok = v[nove];
                }
                (Faza::Uvod, Kluc::Vlavo | Kluc::Vpravo) => o.prekreslit = self.zmen(k == Kluc::Vpravo),
                (Faza::Kolo, Kluc::Vlavo | Kluc::Vpravo) => {
                    let (od, po) = self.rozsah;
                    self.vyber = if k == Kluc::Vlavo {
                        self.vyber.saturating_sub(1).max(od)
                    } else {
                        (self.vyber + 1).min(po)
                    };
                    o.prekreslit = true;
                }
                (Faza::Kolo, Kluc::Ok) => {
                    if let Some(n) = self.drzana_ovladacom.take() {
                        o.zvuk.push(PrikazKlaviatury::Pusti { nota: n });
                    }
                    let nota = if self.jedno_tlacidlo { self.na_rade().0 } else { Some(self.vyber) };
                    if let Some(n) = nota {
                        self.drzana_ovladacom = Some(n);
                        self.zahraj(n, &mut o);
                        if self.jedno_tlacidlo {
                            self.vyber = n;
                        }
                    }
                }
                _ => {}
            },
        }
        o
    }

    /// Tik času (ms) počas hry v rytme: zmeškané noty, posun Majáku, koniec skladby.
    pub fn tik(&mut self, ms: f64) -> OdozvaKlaviatury {
        let mut o = OdozvaKlaviatury::default();
        if !self.potrebuje_tiky() {
            return o;
        }
        let pred = self.na_rade();
        self.cas_ms += ms.max(0.0);
        if self.rytmus.cas(self.cas_ms) > 0 {
            self.posledny_zasah = Some(Zasah::Vedla);
            o.prekreslit = true;
        }
        if self.na_rade() != pred {
            o.prekreslit = true;
        }
        let koniec_ms = self.skladba.dlzka as f64 * self.ms_na_tik;
        if self.rytmus.hotovo() && self.cas_ms >= koniec_ms {
            self.koniec(&mut o);
        }
        o
    }

    /// Text výsledku: pochvala podľa hviezdičiek (nikdy „chyba“).
    pub fn pochvala(&self, j: Jazyk) -> &'static str {
        let hviezdicky = match self.rezim {
            Rezim::NotaCaka => 3,
            Rezim::VRytme => self.rytmus.zhrnutie().hviezdicky,
        };
        texty::text(
            j,
            match hviezdicky {
                3 => "hry.klaviatura.pochvala3",
                2 => "hry.klaviatura.pochvala2",
                1 => "hry.klaviatura.pochvala1",
                _ => "hry.klaviatura.pochvala0",
            },
        )
    }

    /// Riadky výsledku (body, séria alebo počet zahraných tónov).
    pub fn texty_vysledku(&self, j: Jazyk) -> Vec<String> {
        match self.rezim {
            Rezim::NotaCaka => {
                let (spravne, _) = self.nota_caka.pocty();
                vec![texty::text(j, "hry.klaviatura.zahrane").replace("{n}", &spravne.to_string())]
            }
            Rezim::VRytme => {
                let z = self.rytmus.zhrnutie();
                vec![
                    texty::text(j, "hry.klaviatura.body").replace("{body}", &z.body.to_string()),
                    texty::text(j, "hry.klaviatura.seria").replace("{n}", &z.najdlhsia_seria.to_string()),
                ]
            }
        }
    }

    /// Nakreslí obrazovku (pauzu kreslí rámec zvlášť – [`Self::kresli_pauzu`]).
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let w = st.sirka_plochy;
        let pozadie = zmiesaj(0x000000, t.okolie, 90);
        let mut k = Kreslic::novy(w, H, mierka, pozadie);
        let text = zmiesaj(pozadie, 0xFFFFFF, 225);
        let druhy = zmiesaj(pozadie, 0xFFFFFF, 160);
        let x = st.okraj_x();
        let sirka = w - 2.0 * x;
        let zakladna = |y: f32, rez: orchidea_vzhlad::miery::Rez| y + HORE * rez.velkost;
        let z_napovedy = H - st.okraj_y() + DOLE * st.popis.velkost;
        let napoveda_kluc = match self.ramec.faza() {
            Faza::Uvod => "hry.klaviatura.napoveda_uvod",
            Faza::Kolo | Faza::Vyhodnotenie => "hry.klaviatura.napoveda_kolo",
            Faza::Vysledok => "hry.klaviatura.napoveda_vysledok",
        };
        let napoveda = skrat(&k, texty::text(j, napoveda_kluc), sirka, st.popis);
        k.text_v_strede(&napoveda, x, sirka, z_napovedy, st.popis, druhy);
        let dole = z_napovedy - HORE * st.popis.velkost - r(24.0);
        let mut y = st.okraj_y();
        // hlavička: názov skladby, vpravo poradie alebo body
        let vpravo = match (self.ramec.faza(), self.rezim) {
            (Faza::Kolo, Rezim::NotaCaka) => {
                let (i, n) = self.pozicia();
                format!("{} / {n}", (i + 1).min(n))
            }
            (Faza::Kolo, Rezim::VRytme) => texty::text(j, "hry.klaviatura.body")
                .replace("{body}", &self.rytmus.zhrnutie().body.to_string()),
            _ => texty::text(j, self.profil.kluc_textu()).to_string(),
        };
        let w_vpravo = k.sirka(&vpravo, st.popis) + r(32.0);
        let nazov = skrat(&k, &self.skladba.nazov, sirka - w_vpravo, st.text);
        k.text(&nazov, x, zakladna(y, st.text), st.text, text);
        k.text_vpravo(&vpravo, x + sirka, zakladna(y, st.text), st.popis, druhy);
        y += rozstup_riadkov(st.text) + r(24.0);
        match self.ramec.faza() {
            Faza::Uvod => {
                let nadpis = skrat(&k, texty::text(j, "hry.klaviatura.nazov"), sirka, st.nadpis);
                k.text(&nadpis, x, zakladna(y, st.nadpis), st.nadpis, text);
                y += rozstup_riadkov(st.nadpis) + r(8.0);
                // voľby: riadky s rámikom zamerania; pravidlá nad nimi, ak sa zmestia
                let v_riadku = rozstup_riadkov(st.text) + r(16.0);
                let v_volieb = RiadokUvodu::VSETKY.len() as f32 * v_riadku;
                let pravidla = orchidea_vzhlad::prvky_tv::zalom(
                    &k,
                    texty::text(j, "hry.klaviatura.pravidla"),
                    sirka,
                    st.popis,
                );
                if y + pravidla.len() as f32 * rozstup_riadkov(st.popis) + r(16.0) + v_volieb <= dole {
                    for veta in &pravidla {
                        k.text(veta, x, zakladna(y, st.popis), st.popis, druhy);
                        y += rozstup_riadkov(st.popis);
                    }
                    y += r(16.0);
                }
                for riadok in RiadokUvodu::VSETKY {
                    if y + v_riadku > dole + r(16.0) {
                        break;
                    }
                    let zamerany = riadok == self.riadok;
                    let zamknuty = riadok == RiadokUvodu::Profil && self.profil_zamknuty;
                    if zamerany {
                        k.ram(x, y, sirka, v_riadku - r(8.0), r(10.0), r(3.0), t.akcent_v_texte);
                    }
                    let s = skrat(&k, &self.text_riadku(riadok, j), sirka - r(48.0), st.text);
                    let farba = if zamerany && !zamknuty { text } else { druhy };
                    k.text(&s, x + r(24.0), zakladna(y + r(4.0), st.text), st.text, farba);
                    y += v_riadku;
                }
            }
            Faza::Vysledok => {
                let p = skrat(&k, self.pochvala(j), sirka, st.nadpis);
                k.text(&p, x, zakladna(y, st.nadpis), st.nadpis, text);
                y += rozstup_riadkov(st.nadpis) + r(16.0);
                for riadok in self.texty_vysledku(j) {
                    if y + rozstup_riadkov(st.text) > dole {
                        break;
                    }
                    let s = skrat(&k, &riadok, sirka, st.text);
                    k.text(&s, x, zakladna(y, st.text), st.text, druhy);
                    y += rozstup_riadkov(st.text);
                }
            }
            Faza::Kolo | Faza::Vyhodnotenie => self.kresli_kolo(&mut k, v, y, dole),
        }
        k
    }

    /// Kolo v štýle Maják: veľký tvar nad klávesom na rade, klaviatúra dole.
    fn kresli_kolo(&self, k: &mut Kreslic, v: &Vzhlad, hore: f32, dole: f32) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let x = st.okraj_x();
        let sirka = st.sirka_plochy - 2.0 * x;
        let pozadie = zmiesaj(0x000000, t.okolie, 90);
        let druhy = zmiesaj(pozadie, 0xFFFFFF, 160);
        // klaviatúra: spodná tretina voľnej výšky, mená tónov pod bielymi klávesmi
        let s_menami = self.mena_tonov;
        let v_mien = if s_menami { rozstup_riadkov(st.popis) + r(8.0) } else { 0.0 };
        let v_klaves = ((dole - hore) * 0.42).min(r(320.0));
        let y_klaves = dole - v_mien - v_klaves;
        let (od, po) = self.rozsah;
        let biele: Vec<u8> = (od..=po).filter(|n| !cierny(*n)).collect();
        let wb = sirka / biele.len() as f32;
        let x_bieleho = |n: u8| x + biele.iter().position(|&b| b == n).unwrap_or(0) as f32 * wb;
        let (na_rade, dalsi) = self.na_rade();
        let vybrany = if self.jedno_tlacidlo { None } else { Some(self.vyber) };
        let farba_klavesu = |n: u8, zakladna: Farba| -> Farba {
            if self.stlacene.contains(&n) || self.drzana_ovladacom == Some(n) {
                zmiesaj(zakladna, farba(n), 200)
            } else if na_rade == Some(n) {
                zmiesaj(zakladna, farba(n), 150)
            } else if dalsi == Some(n) {
                zmiesaj(zakladna, farba(n), 60)
            } else {
                zakladna
            }
        };
        for &n in &biele {
            let xb = x_bieleho(n);
            let f = farba_klavesu(n, zmiesaj(pozadie, 0xFFFFFF, 205));
            k.obdlznik(xb + r(2.0), y_klaves, wb - r(4.0), v_klaves, r(6.0), f);
            if vybrany == Some(n) {
                k.ram(xb + r(2.0), y_klaves, wb - r(4.0), v_klaves, r(6.0), r(4.0), t.akcent_v_texte);
            }
            if s_menami {
                let m = meno(n);
                let w = k.sirka(m, st.popis);
                if w <= wb {
                    k.text(
                        m,
                        xb + (wb - w) / 2.0,
                        y_klaves + v_klaves + r(8.0) + HORE * st.popis.velkost,
                        st.popis,
                        druhy,
                    );
                }
            }
        }
        let wc = wb * 0.6;
        for n in (od..=po).filter(|n| cierny(*n)) {
            let xc = x_bieleho(n - 1) + wb - wc / 2.0;
            let f = farba_klavesu(n, zmiesaj(pozadie, 0x000000, 160));
            k.obdlznik(xc, y_klaves, wc, v_klaves * 0.62, r(4.0), f);
            if vybrany == Some(n) {
                k.ram(xc, y_klaves, wc, v_klaves * 0.62, r(4.0), r(4.0), t.akcent_v_texte);
            }
        }
        // Maják: veľký tvar nad klávesom na rade, menší nad ďalším
        let stred = |n: u8| if cierny(n) { x_bieleho(n - 1) + wb } else { x_bieleho(n) + wb / 2.0 };
        if self.styl == Styl::DazdNot {
            // v rytme je nad pásmom riadok hodnotenia (pásy pod textom by zhoršili kontrast)
            let hore_pasma =
                if self.rezim == Rezim::VRytme { hore + rozstup_riadkov(st.text) + r(8.0) } else { hore };
            self.kresli_dazd(k, v, hore_pasma, y_klaves, wb, &x_bieleho);
        } else {
            // výška: žiara (1,6 polomeru nad aj pod stredom) + menší tvar ďalšieho tónu nad klaviatúrou
            let volne = y_klaves - hore - r(24.0);
            let polomer = (volne / 4.6).min(wb * 1.2).max(r(10.0));
            let maly = polomer * 0.45;
            if let Some(n) = dalsi
                && Some(n) != na_rade
            {
                kresli_tvar(
                    k,
                    tvar(n),
                    stred(n),
                    y_klaves - r(16.0) - maly * 1.2,
                    maly,
                    zmiesaj(pozadie, farba(n), 110),
                );
            }
            if let Some(n) = na_rade {
                let cy = hore + 1.6 * polomer;
                // pokojná žiara: dva mäkké kruhy pod tvarom (bez blikania)
                k.kruh(stred(n), cy, polomer * 1.6, zmiesaj(pozadie, farba(n), 40));
                k.kruh(stred(n), cy, polomer * 1.25, zmiesaj(pozadie, farba(n), 70));
                kresli_tvar(k, tvar(n), stred(n), cy, polomer, farba(n));
            }
        }
        // hodnotenie posledného zásahu v rytme (stály text, nebliká)
        if self.rezim == Rezim::VRytme
            && let Some(z) = self.posledny_zasah
        {
            let kluc = match z {
                Zasah::Perfektne => "hry.klaviatura.perfektne",
                Zasah::Dobre => "hry.klaviatura.dobre",
                Zasah::Vedla => "hry.klaviatura.vedla",
            };
            let s = skrat(k, texty::text(j, kluc), sirka / 3.0, st.text);
            k.text(&s, x, hore + HORE * st.text.velkost, st.text, druhy);
        }
    }

    /// Čas obrazu Dažďa nôt (ms): v rytme čas hry, pri „nota čaká“ začiatok noty, ktorá je na rade (pásy stoja).
    fn cas_obrazu(&self) -> f64 {
        match self.rezim {
            Rezim::VRytme => self.cas_ms,
            Rezim::NotaCaka => {
                let (i, _) = self.nota_caka.pozicia();
                self.melodia
                    .get(i)
                    .or(self.melodia.last())
                    .map_or(0.0, |n| n.zaciatok as f64 * self.ms_na_tik)
            }
        }
    }

    /// Dážď nôt: pásy s dĺžkou noty padajú k čiare zásahu nad klaviatúrou; na páse tvar tónu.
    fn kresli_dazd(
        &self,
        k: &mut Kreslic,
        v: &Vzhlad,
        hore: f32,
        y_klaves: f32,
        wb: f32,
        x_bieleho: &dyn Fn(u8) -> f32,
    ) {
        let (t, st) = (v.tema, &self.stupnica);
        let r = |b: f32| st.rozmer(b);
        let pozadie = zmiesaj(0x000000, t.okolie, 90);
        let x = st.okraj_x();
        let sirka = st.sirka_plochy - 2.0 * x;
        let y_ciary = y_klaves - r(8.0);
        let vyska = y_ciary - hore;
        if vyska < r(40.0) {
            return;
        }
        let px_na_ms = f64::from(vyska) / NAHLAD_MS;
        let cas = self.cas_obrazu();
        let (od, po) = self.rozsah;
        for n in &self.melodia {
            if n.nota < od || n.nota > po {
                continue;
            }
            let zaciatok = n.zaciatok as f64 * self.ms_na_tik;
            let koniec = (n.zaciatok + n.dlzka) as f64 * self.ms_na_tik;
            if koniec < cas || zaciatok > cas + NAHLAD_MS {
                continue;
            }
            let y_dole = (y_ciary - ((zaciatok - cas) * px_na_ms) as f32).min(y_ciary);
            let y_hore = (y_ciary - ((koniec - cas) * px_na_ms) as f32).max(hore);
            let h = y_dole - y_hore - r(4.0);
            if h < r(4.0) {
                continue;
            }
            let (xp, wp) = if cierny(n.nota) {
                (x_bieleho(n.nota - 1) + wb * 0.7, wb * 0.6)
            } else {
                (x_bieleho(n.nota) + wb * 0.1, wb * 0.8)
            };
            let f = zmiesaj(pozadie, farba(n.nota), 200);
            k.obdlznik(xp, y_hore, wp, h, r(8.0).min(wp / 3.0), f);
            let polomer = (wp * 0.28).min(h * 0.35);
            if polomer >= r(6.0) {
                kresli_tvar(
                    k,
                    tvar(n.nota),
                    xp + wp / 2.0,
                    y_dole - r(4.0) - polomer * 1.3,
                    polomer,
                    zmiesaj(f, 0x000000, 140),
                );
            }
        }
        // čiara zásahu
        k.obdlznik(x, y_ciary, sirka, r(3.0), 0.0, zmiesaj(pozadie, 0xFFFFFF, 140));
    }

    /// Oblasť, ktorá sa v Daždi nôt hýbe (body návrhu): hostiteľ pri tiku prekreslí len ju.
    pub fn oblast_pohybu(&self) -> (f32, f32, f32, f32) {
        let st = &self.stupnica;
        let hore = st.okraj_y() + rozstup_riadkov(st.text) + st.rozmer(24.0);
        (0.0, hore, st.sirka_plochy, H - hore)
    }

    /// Panel pauzy nad obrazom, ak je otvorená.
    pub fn kresli_pauzu(&self, v: &Vzhlad, mierka: f32) -> Option<Kreslic> {
        self.ramec.kresli_pauzu(v, mierka)
    }
}

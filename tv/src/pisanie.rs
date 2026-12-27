//! **H437 – obrazovková klávesnica a písanie číslicami** (vlastník 25. 12. 4:12: „pre mňa je dôležité, aby tam bola
//! aj diakritika aj špeciálne znaky… Urob to najefektívnejšie, aby bolo treba menej klikať, ale aby to bolo aj
//! intuitívne“). **Jedna klávesnica všade** – hľadanie v Kinovni ([`Druh::Hladanie`]), polia `tv::zadanie` (mená
//! zoznamov, hľadanie staníc a filmov IPTV, doplnky, heslá – [`Druh::Text`]) a adresa ([`Druh::Adresa`] – vlastná
//! varianta s „http://“). Obrazovky si kreslia vlastné rozmiestnenie, ale rady klávesov, pohyb zamerania, písanie
//! číslicami ovládača a kresbu klávesu majú odtiaľto.
//!
//! - **Rozloženie** ([`Usporiadanie`]): predvolene QWERTZ (SK, CZ) / QWERTY (EN) podľa zvoleného rozloženia
//!   klávesnice (`crate::klavesnica`, kláves 🌐), voľba Nastavení **„Abecedná klávesnica“** dá A – Z v radoch po
//!   desiatich ([`nastav_abecednu`]).
//! - **Skupiny**: písmená, „áč“ (diakritika: á ä č ď é ě í ĺ ľ ň ó ô ŕ ř š ť ú ů ý ž ö ü ß ñ ç à è) a „?123“ (číslice
//!   a znaky); kláves 🌐 a medzerník so skratkou rozloženia.
//! - **Pohyb** ([`pohyb`]): **dookola na okrajoch** (◀ na začiatku radu skočí na jeho koniec, ▼ v poslednom rade do
//!   prvého …; obrazovka s ľavým menu – Kinovňa, Živá TV, filmy IPTV, Doplnky – nechá ◀ na začiatku radu otvoriť menu,
//!   ako chcel vlastník 7. 12. – H70) a **zameranie drží stĺpec** pri prechode medzi radmi – aj cez široký kláves (medzerník) sa ▲ vráti
//!   do toho istého stĺpca, z ktorého ▼ prišla.
//! - **Písanie číslicami** ([`T9`]): 2 = a b c á ä č 2 … ako na starom telefóne (viacnásobné stlačenie do
//!   [`OKNO_T9`]; poradie diakritiky podľa rozloženia), 0 = medzera, 1 = interpunkcia; v hľadaní voliteľne
//!   **prediktívne** ([`Predikcia`]) – jedno stlačenie na písmeno, návrhy zo [`Slovnik`] titulov alebo staníc
//!   (lokálne v krabičke, nič nejde von).
//!
//! **Zrýchlenie pri podržaní šípky** tu nie je: opakovanie podržanej šípky robí hostiteľ (KLÍČ) a obrazovke posiela
//! rovnaké `Hore`/`Dole` bez príznaku podržania (`tv::zoznam`). V rade s desiatimi klávesmi s pohybom dookola je
//! každý kláves najviac 5 krokov ďaleko, zrýchlenie by skôr preskakovalo cieľ **\[H\]**.
//!
//! Stav volieb (abecedná, prediktívne) drží vlákno obrazovky ako `crate::klavesnica` (`thread_local`); hostiteľ ich
//! nastaví z karty pri štarte a po zmene v Nastaveniach.

use crate::navigacia::Obdlznik;
use crate::texty::Jazyk;
use orchidea_lokalizacia::klavesnica::Rozlozenie;
use orchidea_pismo::{DOLE, Farba, zmiesaj};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{Rez, StupnicaTv};
use orchidea_vzhlad::prvky_tv;
use orchidea_vzhlad::tema::Tema;
use std::cell::Cell;
use std::time::{Duration, Instant};

/// Stĺpcov (jednotiek šírky) v každom rade – ako desať písmen radu QWERTZ.
pub const STLPCOV: usize = 10;

/// Rovnaká číslica do tohto času = ďalší znak jej skupiny (ako na telefóne a v SMS hostiteľa – R424).
pub const OKNO_T9: Duration = Duration::from_millis(1000);

// ---------------------------------------------------------------------------------------------------------------
// Voľby (Nastavenia → Jazyk a oblasť)
// ---------------------------------------------------------------------------------------------------------------

thread_local! {
    static ABECEDNA: Cell<bool> = const { Cell::new(false) };
    static PREDIKTIVNE: Cell<bool> = const { Cell::new(false) };
}

/// **Abecedná klávesnica** (voľba Nastavení) – A – Z namiesto QWERTZ/QWERTY. Hostiteľ ju nastaví z karty.
pub fn nastav_abecednu(ano: bool) {
    ABECEDNA.with(|c| c.set(ano));
}

pub fn abecedna() -> bool {
    ABECEDNA.with(Cell::get)
}

/// **Písanie číslicami prediktívne** (voľba Nastavení) – v hľadaní s návrhmi zo zoznamu titulov alebo staníc
/// jedno stlačenie na písmeno; inak (a v ostatných poliach) viacnásobné stlačenie.
pub fn nastav_prediktivne(ano: bool) {
    PREDIKTIVNE.with(|c| c.set(ano));
}

pub fn prediktivne() -> bool {
    PREDIKTIVNE.with(Cell::get)
}

// ---------------------------------------------------------------------------------------------------------------
// Rady klávesov
// ---------------------------------------------------------------------------------------------------------------

/// Poradie písmen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Usporiadanie {
    /// slovenská a česká klávesnica (Z a Y vymenené)
    Qwertz,
    /// anglická klávesnica
    Qwerty,
    /// A – Z v radoch po desiatich (voľba „Abecedná klávesnica“)
    Abecedne,
}

impl Usporiadanie {
    pub fn podla(r: Rozlozenie, abecedne: bool) -> Usporiadanie {
        if abecedne {
            Usporiadanie::Abecedne
        } else if crate::klavesnica::qwerty(r) {
            Usporiadanie::Qwerty
        } else {
            Usporiadanie::Qwertz
        }
    }
}

/// Usporiadanie podľa aktívneho rozloženia klávesnice a voľby „Abecedná klávesnica“.
pub fn usporiadanie(jazyk: Jazyk) -> Usporiadanie {
    Usporiadanie::podla(crate::klavesnica::rozlozenie(jazyk), abecedna())
}

/// Druh poľa – podľa neho sú rady klávesov a znaky číslic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    /// hľadanie v Kinovni: 4 rady, bez veľkých písmen (hľadanie ich nerozlišuje), kurzor ◀ ▶ a Hľadať
    Hladanie,
    /// text (mená, hľadanie, heslá): 5 radov – číslice hore, veľké písmená (⇧), Hotovo
    Text,
    /// adresa: číslice, malé písmená bez diakritiky, `: . / -`, „http://“, „https://“ (vždy QWERTY)
    Adresa,
}

/// Skupina klávesov (písmená, „áč“, „?123“).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Strana {
    #[default]
    Pismena,
    Diakritika,
    Znaky,
}

/// Veľké písmená (kláves ⇧ v poli textu): raz = jedno veľké písmeno (ako na telefóne), znova = stále, znova = nie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Shift {
    #[default]
    Nie,
    Raz,
    Stale,
}

impl Shift {
    pub fn dalsi(self) -> Shift {
        match self {
            Shift::Nie => Shift::Raz,
            Shift::Raz => Shift::Stale,
            Shift::Stale => Shift::Nie,
        }
    }

    pub fn velke(self) -> bool {
        self != Shift::Nie
    }

    /// Po napísanom písmene: „raz“ sa vypne.
    pub fn po_pismene(self) -> Shift {
        if self == Shift::Raz { Shift::Nie } else { self }
    }
}

/// Kláves obrazovkovej klávesnice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Klavesa {
    Znak(char),
    /// vloží celý text („http://“)
    Vloz(&'static str),
    /// medzerník (so skratkou rozloženia)
    Medzera,
    /// zmazať znak pred kurzorom (⌫)
    Zmaz,
    /// prepnúť skupinu
    Strana(Strana),
    /// ⇧ veľké písmená ([`Shift`])
    Velke,
    /// kurzor v texte o znak doľava / doprava
    KurzorVlavo,
    KurzorVpravo,
    /// 🌐 ďalšie povolené rozloženie klávesnice
    Rozlozenie,
    /// potvrdiť – Hľadať (lupa) alebo Hotovo / Ďalej / Uložiť
    Potvrd,
}

/// Rad: kláves a počet stĺpcov, ktoré zaberá (súčet je vždy [`STLPCOV`]).
pub type Rad = Vec<(Klavesa, usize)>;

fn velke_pismeno(c: char) -> char {
    let mut u = c.to_uppercase();
    match (u.next(), u.next()) {
        (Some(x), None) => x,
        _ => c,
    }
}

/// Rady klávesov poľa `druh` na strane `strana` (`velke` – písmená veľké).
pub fn rady(druh: Druh, strana: Strana, velke: bool, u: Usporiadanie) -> Vec<Rad> {
    let znaky = |t: &str| {
        t.chars().map(|c| (Klavesa::Znak(if velke { velke_pismeno(c) } else { c }), 1)).collect::<Rad>()
    };
    let presne = |t: &str| t.chars().map(|c| (Klavesa::Znak(c), 1)).collect::<Rad>();
    let prepni_diakritiku =
        Klavesa::Strana(if strana == Strana::Diakritika { Strana::Pismena } else { Strana::Diakritika });
    let prepni_znaky = Klavesa::Strana(if strana == Strana::Znaky { Strana::Pismena } else { Strana::Znaky });
    let s_okrajmi = |stred: Rad| {
        let mut v = vec![(prepni_diakritiku, 1)];
        v.extend(stred);
        v.push((Klavesa::Zmaz, 1));
        v
    };
    let pismena: [&str; 3] = match (druh, u) {
        (Druh::Hladanie, Usporiadanie::Qwertz) => ["qwertzuiop", "asdfghjkl'", "yxcvbnm."],
        (Druh::Hladanie, Usporiadanie::Qwerty) => ["qwertyuiop", "asdfghjkl'", "zxcvbnm."],
        (Druh::Hladanie, Usporiadanie::Abecedne) => ["abcdefghij", "klmnopqrst", "uvwxyz'."],
        (_, Usporiadanie::Qwertz) => ["qwertzuiop", "asdfghjkl-", "yxcvbnm."],
        (_, Usporiadanie::Qwerty) => ["qwertyuiop", "asdfghjkl-", "zxcvbnm."],
        (_, Usporiadanie::Abecedne) => ["abcdefghij", "klmnopqrst", "uvwxyz-."],
    };
    let diakritika = ["áäčďéěíĺľň", "óôŕřšťúůýž", "öüßñçàè,"];
    match druh {
        Druh::Adresa => vec![
            presne("1234567890"),
            presne("qwertyuiop"),
            presne("asdfghjkl:"),
            presne("zxcvbnm./-"),
            vec![
                (Klavesa::Vloz("http://"), 3),
                (Klavesa::Vloz("https://"), 3),
                (Klavesa::Zmaz, 2),
                (Klavesa::Potvrd, 2),
            ],
        ],
        Druh::Hladanie => {
            let [a, b, c] = match strana {
                Strana::Pismena => pismena,
                Strana::Diakritika => diakritika,
                Strana::Znaky => ["1234567890", ":/\\'\"!?&()", "@#%+=*;,"],
            };
            vec![
                znaky(a),
                znaky(b),
                s_okrajmi(znaky(c)),
                vec![
                    (prepni_znaky, 1),
                    (Klavesa::KurzorVlavo, 1),
                    (Klavesa::KurzorVpravo, 1),
                    (Klavesa::Rozlozenie, 1),
                    (Klavesa::Medzera, 2),
                    (Klavesa::Znak('-'), 1),
                    (Klavesa::Znak(':'), 1),
                    (Klavesa::Potvrd, 2),
                ],
            ]
        }
        Druh::Text => {
            let [a, b, c] = match strana {
                Strana::Pismena => pismena,
                Strana::Diakritika => diakritika,
                Strana::Znaky => [":/\\'\"!?&()", "@#%+=*;,.-", "_~[]<>$|"],
            };
            vec![
                presne("1234567890"),
                znaky(a),
                znaky(b),
                s_okrajmi(znaky(c)),
                // „?123“ cez dva stĺpce – v poli textu je kláves užší ako v Kinovni a popis musí ostať čitateľný
                vec![
                    (prepni_znaky, 2),
                    (Klavesa::Velke, 1),
                    (Klavesa::Rozlozenie, 1),
                    (Klavesa::Medzera, 3),
                    (Klavesa::Potvrd, 3),
                ],
            ]
        }
    }
}

/// Kláves, ktorý v rade pokrýva stĺpec `s`: (poradie, prvý stĺpec, stĺpcov).
pub fn klaves_v_stlpci(rad: &[(Klavesa, usize)], s: usize) -> Option<(usize, usize, usize)> {
    let mut od = 0;
    for (i, &(_, n)) in rad.iter().enumerate() {
        if (od..od + n).contains(&s) {
            return Some((i, od, n));
        }
        od += n;
    }
    None
}

/// Prvý stĺpec a šírka `i`-teho klávesu radu.
pub fn stlpce_klavesu(rad: &[(Klavesa, usize)], i: usize) -> Option<(usize, usize)> {
    let n = rad.get(i)?.1;
    Some((rad[..i].iter().map(|k| k.1).sum(), n))
}

/// Zameranie: rad, prvý stĺpec zameraného klávesu a **cieľový stĺpec** – ten drží ▲ ▼ (aj cez široký kláves).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Zameranie {
    pub rad: usize,
    pub stlpec: usize,
    pub ciel: usize,
}

impl Zameranie {
    pub fn na(rad: usize, stlpec: usize) -> Zameranie {
        Zameranie { rad, stlpec, ciel: stlpec }
    }

    /// Poradie zameraného klávesu v rade.
    pub fn poradie(&self, rady: &[Rad]) -> usize {
        rady.get(self.rad).and_then(|r| klaves_v_stlpci(r, self.stlpec)).map_or(0, |k| k.0)
    }
}

/// Smer šípky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Smer {
    Vlavo,
    Vpravo,
    Hore,
    Dole,
}

impl Smer {
    pub fn z_klucu(k: crate::udalosti::Kluc) -> Option<Smer> {
        use crate::udalosti::Kluc;
        Some(match k {
            Kluc::Vlavo => Smer::Vlavo,
            Kluc::Vpravo => Smer::Vpravo,
            Kluc::Hore => Smer::Hore,
            Kluc::Dole => Smer::Dole,
            _ => return None,
        })
    }
}

/// Ktoré okraje vedú dookola (inak `pohyb` vráti `None` a obrazovka rozhodne – napr. ▲ z prvého radu do poľa).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Okraje {
    pub vlavo: bool,
    pub vpravo: bool,
    pub hore: bool,
    pub dole: bool,
}

impl Okraje {
    pub const VSETKY: Okraje = Okraje { vlavo: true, vpravo: true, hore: true, dole: true };
    pub const ZIADNE: Okraje = Okraje { vlavo: false, vpravo: false, hore: false, dole: false };
}

/// Ďalšie zameranie po šípke; `None` = okraj, ktorý nevedie dookola.
pub fn pohyb(rady: &[Rad], z: Zameranie, smer: Smer, dookola: Okraje) -> Option<Zameranie> {
    let rad = rady.get(z.rad)?;
    let (_, od, n) = klaves_v_stlpci(rad, z.stlpec)?;
    let sirka: usize = rad.iter().map(|k| k.1).sum();
    let vodorovne = |s: usize| {
        let (_, od, n) = klaves_v_stlpci(rad, s)?;
        Some(Zameranie { rad: z.rad, stlpec: od, ciel: od + (n - 1) / 2 })
    };
    let zvisle = |r: usize| {
        let nr = rady.get(r)?;
        let sirka: usize = nr.iter().map(|k| k.1).sum();
        let (_, od, _) = klaves_v_stlpci(nr, z.ciel.min(sirka.saturating_sub(1)))?;
        Some(Zameranie { rad: r, stlpec: od, ciel: z.ciel })
    };
    match smer {
        Smer::Vlavo if od > 0 => vodorovne(od - 1),
        Smer::Vlavo if dookola.vlavo => vodorovne(sirka - 1),
        Smer::Vpravo if od + n < sirka => vodorovne(od + n),
        Smer::Vpravo if dookola.vpravo => vodorovne(0),
        Smer::Hore if z.rad > 0 => zvisle(z.rad - 1),
        Smer::Hore if dookola.hore => zvisle(rady.len() - 1),
        Smer::Dole if z.rad + 1 < rady.len() => zvisle(z.rad + 1),
        Smer::Dole if dookola.dole => zvisle(0),
        _ => None,
    }
}

/// Zameranie klávesu `ciel` v radoch (prvý výskyt) – napr. Hotovo po písaní z USB klávesnice.
pub fn najdi(rady: &[Rad], ciel: Klavesa) -> Option<Zameranie> {
    rady.iter().enumerate().find_map(|(r, rad)| {
        let i = rad.iter().position(|k| k.0 == ciel)?;
        let (od, _) = stlpce_klavesu(rad, i)?;
        Some(Zameranie::na(r, od))
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Písanie číslicami (T9 – viacnásobné stlačenie)
// ---------------------------------------------------------------------------------------------------------------

/// Znaky číslice ovládača v poradí stlačení. Text a hľadanie: najprv písmená (ITU-T E.161), potom diakritika
/// jazyka rozloženia (SK: ä ĺ ľ ô ŕ, CZ: ě ř ů), nakoniec číslica; 0 = medzera, 1 = interpunkcia. Adresa: najprv
/// číslica (adresy IP), potom písmená a `. : / - _` (ako doteraz SMS hostiteľa).
pub fn znaky_cislice(d: u8, druh: Druh, r: Rozlozenie) -> &'static str {
    if druh == Druh::Adresa {
        return ["0", "1.:/-_", "2abc", "3def", "4ghi", "5jkl", "6mno", "7pqrs", "8tuv", "9wxyz"]
            .get(usize::from(d))
            .copied()
            .unwrap_or("");
    }
    let sk = ["abcáäč2", "defďé3", "ghií4", "jklĺľ5", "mnoňóô6", "pqrsŕš7", "tuvťú8", "wxyzýž9"];
    let cz = ["abcáč2", "defďéě3", "ghií4", "jkl5", "mnoňó6", "pqrsřš7", "tuvťúů8", "wxyzýž9"];
    let en = ["abc2", "def3", "ghi4", "jkl5", "mno6", "pqrs7", "tuv8", "wxyz9"];
    match d {
        0 => " 0",
        1 => ".,?!-':&1",
        2..=9 => {
            let t = match r {
                Rozlozenie::Sk => sk,
                Rozlozenie::Cz => cz,
                Rozlozenie::En => en,
            };
            t[usize::from(d - 2)]
        }
        _ => "",
    }
}

/// Výsledok stlačenia číslice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZnakT9 {
    /// nový znak za text
    Pridaj(char),
    /// nahradiť posledný znak (ďalšie stlačenie tej istej číslice do [`OKNO_T9`])
    Nahrad(char),
}

/// Viacnásobné stlačenie číslice. Bez časovača (chladný systém): okno sa posúdi až pri ďalšom stlačení; obrazovka
/// ukazuje znaky čakajúcej číslice ([`T9::caka`]) do ďalšieho klávesu.
#[derive(Debug, Clone, Default)]
pub struct T9 {
    posledna: Option<(u8, Instant)>,
    index: usize,
}

impl T9 {
    /// Číslica `d` so znakmi `znaky` ([`znaky_cislice`]) v čase `teraz`.
    pub fn stlac(&mut self, d: u8, znaky: &str, teraz: Instant) -> Option<ZnakT9> {
        let z: Vec<char> = znaky.chars().collect();
        if z.is_empty() {
            self.zabudni();
            return None;
        }
        let opakovanie =
            self.posledna.is_some_and(|(p, t)| p == d && teraz.saturating_duration_since(t) < OKNO_T9);
        self.posledna = Some((d, teraz));
        if opakovanie && z.len() > 1 {
            self.index = (self.index + 1) % z.len();
            Some(ZnakT9::Nahrad(z[self.index]))
        } else {
            self.index = 0;
            Some(ZnakT9::Pridaj(z[0]))
        }
    }

    /// Iný kláves – ďalšia číslica začne nový znak.
    pub fn zabudni(&mut self) {
        self.posledna = None;
        self.index = 0;
    }

    /// Čakajúca číslica a poradie jej znaku (na pás „a b **c** á ä č 2“ pri poli).
    pub fn caka(&self) -> Option<(u8, usize)> {
        self.posledna.map(|(d, _)| (d, self.index))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Prediktívne písanie (jedno stlačenie na písmeno, návrhy zo zoznamu titulov alebo staníc)
// ---------------------------------------------------------------------------------------------------------------

/// Číslica písmena na klávesnici telefónu (aj s diakritikou: č → 2); číslice 2 – 9 samy sebou; iné `None`.
pub fn cislica_znaku(c: char) -> Option<u8> {
    let z = crate::zoznam::zaklad(c);
    if let Some(d) = z.to_digit(10) {
        return u8::try_from(d).ok().filter(|d| *d >= 2);
    }
    (2..=9u8).find(|&d| crate::zoznam::pismena_cislice(d).contains(z))
}

/// Slovo slovníka: tvar (malými písmenami, s diakritikou), číslice a počet výskytov.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Slovo {
    tvar: String,
    cislice: String,
    pocet: u32,
}

/// Slová z mien titulov alebo staníc (lokálne – nič nejde von).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Slovnik {
    slova: Vec<Slovo>,
    /// tvar → poradie v `slova`
    index: std::collections::HashMap<String, usize>,
}

/// Najviac slov slovníka (pamäť – knižnica s tisíckami titulov má desaťtisíce slov).
pub const NAJVIAC_SLOV: usize = 20_000;

impl Slovnik {
    pub fn novy<'a>(mena: impl IntoIterator<Item = &'a str>) -> Slovnik {
        let mut s = Slovnik::default();
        for m in mena {
            s.pridaj(m);
        }
        s
    }

    /// Pridá slová mena (oddelené medzerou a interpunkciou).
    pub fn pridaj(&mut self, meno: &str) {
        for w in meno.split(|c: char| !c.is_alphanumeric()) {
            let tvar: String = w.chars().flat_map(char::to_lowercase).collect();
            let cislice: Option<String> =
                tvar.chars().map(|c| cislica_znaku(c).map(|d| char::from(b'0' + d))).collect();
            let Some(cislice) = cislice.filter(|c| !c.is_empty()) else { continue };
            match self.index.get(&tvar) {
                Some(&i) => self.slova[i].pocet += 1,
                None if self.slova.len() < NAJVIAC_SLOV => {
                    self.index.insert(tvar.clone(), self.slova.len());
                    self.slova.push(Slovo { tvar, cislice, pocet: 1 });
                }
                None => {}
            }
        }
    }

    pub fn je_prazdny(&self) -> bool {
        self.slova.is_empty()
    }

    pub fn pocet(&self) -> usize {
        self.slova.len()
    }

    /// Slová, ktorých číslice začínajú `cislice` – najprv rovnako dlhé (celé slovo), potom častejšie, kratšie,
    /// podľa abecedy.
    pub fn navrhy(&self, cislice: &str) -> Vec<&str> {
        let mut v: Vec<&Slovo> = self.slova.iter().filter(|s| s.cislice.starts_with(cislice)).collect();
        v.sort_by(|a, b| {
            (b.cislice.len() == cislice.len())
                .cmp(&(a.cislice.len() == cislice.len()))
                .then(b.pocet.cmp(&a.pocet))
                .then(a.tvar.chars().count().cmp(&b.tvar.chars().count()))
                .then(a.tvar.cmp(&b.tvar))
        });
        // rovnaký začiatok (prefix dĺžky `cislice`) len raz – ďalší návrh má dať iné písmená
        let n = cislice.chars().count();
        let mut zaciatky: Vec<String> = Vec::new();
        let mut von = Vec::new();
        for s in v {
            let z: String = s.tvar.chars().take(n).collect();
            if !zaciatky.contains(&z) {
                zaciatky.push(z);
                von.push(s.tvar.as_str());
            }
        }
        von
    }
}

/// Zmena textu: zmazať `zmaz` znakov pred kurzorom a vložiť `vloz`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uprava {
    pub zmaz: usize,
    pub vloz: String,
}

/// Prediktívne písanie rozpísaného slova.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Predikcia {
    cislice: String,
    volba: usize,
    /// znakov slova v texte (napísalo ich toto písanie)
    v_texte: usize,
}

impl Predikcia {
    fn slovo(&self, s: &Slovnik, pred: Option<&str>) -> String {
        let n = self.cislice.chars().count();
        let navrhy = s.navrhy(&self.cislice);
        match navrhy.get(self.volba % navrhy.len().max(1)) {
            Some(w) => w.chars().take(n).collect(),
            // slovo slovník nepozná: prvé písmeno číslice (ako viacnásobné stlačenie raz)
            None => {
                let mut t = pred.unwrap_or_default().to_string();
                if let Some(c) = self.cislice.chars().last().and_then(|d| {
                    crate::zoznam::pismena_cislice(d.to_digit(10).unwrap_or(0) as u8).chars().next()
                }) {
                    t.push(c);
                }
                t
            }
        }
    }

    /// Číslica 2 – 9 rozpíše slovo (`pred` – doterajší tvar slova v texte, ak ho slovník nepozná).
    pub fn cislica(&mut self, d: u8, s: &Slovnik, pred: Option<&str>) -> Option<Uprava> {
        if !(2..=9).contains(&d) {
            return None;
        }
        self.cislice.push(char::from(b'0' + d));
        self.volba = 0;
        let slovo = self.slovo(s, pred);
        let u = Uprava { zmaz: self.v_texte, vloz: slovo };
        self.v_texte = u.vloz.chars().count();
        Some(u)
    }

    /// Ďalší návrh rozpísaného slova (číslica 1); `None` = nie je slovo alebo iný návrh.
    pub fn dalsi(&mut self, s: &Slovnik) -> Option<Uprava> {
        if self.cislice.is_empty() || s.navrhy(&self.cislice).len() < 2 {
            return None;
        }
        self.volba += 1;
        let slovo = self.slovo(s, None);
        let u = Uprava { zmaz: self.v_texte, vloz: slovo };
        self.v_texte = u.vloz.chars().count();
        Some(u)
    }

    /// Slovo skončilo (medzera, iný kláves).
    pub fn koniec(&mut self) {
        *self = Predikcia::default();
    }

    pub fn pise_slovo(&self) -> bool {
        !self.cislice.is_empty()
    }

    /// Celé navrhované slovo (na zobrazenie pri poli), ak ho slovník pozná.
    pub fn navrh<'a>(&self, s: &'a Slovnik) -> Option<&'a str> {
        let navrhy = s.navrhy(&self.cislice);
        navrhy.get(self.volba % navrhy.len().max(1)).copied().filter(|_| self.pise_slovo())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Kresba klávesu (jednotná pre všetky obrazovky)
// ---------------------------------------------------------------------------------------------------------------

/// **H411:** ikona mazania doľava (⌫) – obrys šípky doľava s krížikom vo vnútri, ťah ako ikony `vzhlad`
/// (`TAH_IKONY` pri veľkosti 20); `s` – veľkosť štvorca ikony.
pub(crate) fn ikona_zmaz(k: &mut Kreslic, x: f32, y: f32, s: f32, f: Farba) {
    let u = s / 20.0;
    let h = orchidea_vzhlad::miery::TAH_IKONY * u;
    let b = |px: f32, py: f32| (x + px * u, y + py * u);
    let obrys = [b(2.5, 10.0), b(7.5, 4.5), b(17.5, 4.5), b(17.5, 15.5), b(7.5, 15.5), b(2.5, 10.0)];
    for w in obrys.windows(2) {
        k.ciara(w[0], w[1], h, f);
    }
    k.ciara(b(9.5, 7.5), b(14.5, 12.5), h, f);
    k.ciara(b(14.5, 7.5), b(9.5, 12.5), h, f);
}

/// **H411:** ikona medzerníka (␣) – podstavec: vodorovná čiara s krátkymi zvislými koncami; `w` – šírka ikony.
pub(crate) fn ikona_medzery(k: &mut Kreslic, x: f32, y: f32, w: f32, s: f32, f: Farba) {
    let u = s / 20.0;
    let h = orchidea_vzhlad::miery::TAH_IKONY * u;
    let (x0, x1, hore, dole) = (x, x + w, y + 9.0 * u, y + 14.0 * u);
    k.ciara((x0, hore), (x0, dole), h, f);
    k.ciara((x0, dole), (x1, dole), h, f);
    k.ciara((x1, dole), (x1, hore), h, f);
}

/// **H420:** ikona 🌐 (zemeguľa – kláves rozloženia klávesnice): kruh, poludník (elipsa), rovník a dve rovnobežky,
/// ťah ako ikony `vzhlad` – vlastná kresba (písmo znak 🌐 nemá); `s` – veľkosť štvorca ikony.
pub(crate) fn ikona_globusu(k: &mut Kreslic, x: f32, y: f32, s: f32, f: Farba) {
    let u = s / 20.0;
    let h = orchidea_vzhlad::miery::TAH_IKONY * u;
    let (cx, cy, r) = (x + 10.0 * u, y + 10.0 * u, 8.0 * u);
    let elipsa = |rx: f32| {
        (0..=32)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 32.0;
                (cx + rx * a.cos(), cy + r * a.sin())
            })
            .collect::<Vec<_>>()
    };
    for rx in [r, r * 0.42] {
        for w in elipsa(rx).windows(2) {
            k.ciara(w[0], w[1], h, f);
        }
    }
    k.ciara((cx, cy - r), (cx, cy + r), h, f);
    k.ciara((cx - r, cy), (cx + r, cy), h, f);
    // rovnobežky v polovici polomeru: polovica tetivy = r · √(1 − 0,5²)
    let t = r * 0.866;
    for dy in [-0.5 * r, 0.5 * r] {
        k.ciara((cx - t, cy + dy), (cx + t, cy + dy), h, f);
    }
}

/// **H437:** ikona ⇧ (veľké písmená) – obrys šípky nahor; pri „stále“ (`stale`) s čiarou pod ňou (ako Caps Lock).
pub(crate) fn ikona_shift(k: &mut Kreslic, x: f32, y: f32, s: f32, stale: bool, f: Farba) {
    let u = s / 20.0;
    let h = orchidea_vzhlad::miery::TAH_IKONY * u;
    let b = |px: f32, py: f32| (x + px * u, y + py * u);
    let obrys = [
        b(10.0, 2.5),
        b(17.5, 10.0),
        b(13.5, 10.0),
        b(13.5, 15.0),
        b(6.5, 15.0),
        b(6.5, 10.0),
        b(2.5, 10.0),
        b(10.0, 2.5),
    ];
    for w in obrys.windows(2) {
        k.ciara(w[0], w[1], h, f);
    }
    if stale {
        k.ciara(b(6.5, 18.0), b(13.5, 18.0), h, f);
    }
}

/// Ako vyzerá kláves.
#[derive(Debug, Clone, Copy)]
pub struct VzhladKlavesu<'a> {
    pub zamerany: bool,
    /// popis klávesu Potvrd (Hotovo, Ďalej …); `None` = lupa (Hľadať)
    pub potvrd: Option<&'a str>,
    /// skratka rozloženia na medzerníku (SK, CZ, EN)
    pub skratka: &'a str,
    /// stav ⇧
    pub shift: Shift,
    /// ovládací kláves (dolný rad, ⌫, „áč“) – o odtieň tmavší ako znaky
    pub ovladaci: bool,
}

/// Popis klávesu skupiny.
pub fn popis_strany(s: Strana) -> &'static str {
    match s {
        Strana::Pismena => "abc",
        Strana::Diakritika => "áč",
        Strana::Znaky => "?123",
    }
}

/// Nakreslí kláves `kl` do obdĺžnika `o` (podklad, ikona alebo popis, rámik zamerania). Popis je písmom textu, keď
/// sa nezmestí, písmom popisu a nakoniec zmenšený – nikdy prázdny kláves.
pub fn kresli_klaves(
    k: &mut Kreslic,
    t: &Tema,
    st: &StupnicaTv,
    o: Obdlznik,
    kl: Klavesa,
    v: VzhladKlavesu<'_>,
) {
    let r = |b: f32| st.rozmer(b);
    let hlavny = kl == Klavesa::Potvrd;
    let aktivny = kl == Klavesa::Velke && v.shift.velke();
    let fill = if v.zamerany {
        zmiesaj(t.plocha_vyssia, t.akcent, 70)
    } else if hlavny || aktivny {
        zmiesaj(t.plocha_vyssia, t.akcent, 30)
    } else if v.ovladaci {
        zmiesaj(t.plocha_vyssia, t.okolie, 96)
    } else {
        t.plocha_vyssia
    };
    let rk = r(12.0);
    k.obdlznik(o.x, o.y, o.w, o.h, rk, fill);
    // ikona: štvorec podľa výšky klávesu (ako ikony v menu), v strede klávesu
    let is = (o.h * 0.62).min(o.w * 0.8).min(r(40.0).max(o.h * 0.5));
    let (ix, iy) = (o.x + (o.w - is) / 2.0, o.y + (o.h - is) / 2.0);
    let popis = match kl {
        Klavesa::Znak(c) => c.to_string(),
        Klavesa::Vloz(s) => s.to_string(),
        Klavesa::Strana(s) => popis_strany(s).to_string(),
        Klavesa::Zmaz => {
            ikona_zmaz(k, ix, iy, is, t.text);
            String::new()
        }
        Klavesa::Velke => {
            ikona_shift(k, ix, iy, is, v.shift == Shift::Stale, t.text);
            String::new()
        }
        // H420: medzerník so skratkou rozloženia (SK, CZ, EN) nad podstavcom ␣
        Klavesa::Medzera => {
            let rez = st.popis;
            let zakladna = zakladna_v_strede(o.y, o.h * 0.78, rez);
            k.text_v_strede(v.skratka, o.x, o.w, zakladna, rez, t.text);
            let (iw, is2) = ((o.w * 0.4).max(is), is * 0.7);
            let iy2 = (zakladna + r(4.0) - 9.0 * is2 / 20.0).min(o.y + o.h - r(4.0) - 14.0 * is2 / 20.0);
            ikona_medzery(k, o.x + (o.w - iw) / 2.0, iy2, iw, is2, t.text);
            String::new()
        }
        Klavesa::Rozlozenie => {
            ikona_globusu(k, ix, iy, is, t.text);
            String::new()
        }
        Klavesa::Potvrd => match v.potvrd {
            Some(p) => p.to_string(),
            None => {
                k.ikona(Ikona::Hladat, ix, iy, is, t.text);
                String::new()
            }
        },
        // H411: posun kurzora – plný trojuholník (ako šípky v zoznamoch)
        Klavesa::KurzorVlavo | Klavesa::KurzorVpravo => {
            let (cx, cy, d) = (o.x + o.w / 2.0, o.y + o.h / 2.0, is * 0.28);
            let smer = if kl == Klavesa::KurzorVlavo { -1.0 } else { 1.0 };
            k.mnohouholnik(
                &[(cx + smer * d, cy), (cx - smer * d * 0.8, cy - d), (cx - smer * d * 0.8, cy + d)],
                t.text,
            );
            String::new()
        }
    };
    if !popis.is_empty() {
        let vyska_ok = |rz: Rez| rz.velkost * (1.0 - 2.0 * DOLE) <= o.h - r(8.0);
        let rez =
            if k.sirka(&popis, st.text) <= o.w - r(16.0) && vyska_ok(st.text) { st.text } else { st.popis };
        let rez = if k.sirka(&popis, rez) <= o.w - r(8.0) {
            rez
        } else {
            Rez { velkost: rez.velkost * (o.w - r(8.0)) / k.sirka(&popis, rez).max(1.0), ..rez }
        };
        k.text_v_strede(&popis, o.x, o.w, zakladna_v_strede(o.y, o.h, rez), rez, t.text);
    }
    if v.zamerany {
        prvky_tv::zameranie(k, t, o.x, o.y, o.w, o.h, rk);
    }
}

/// Je kláves ovládací (kreslí sa tmavšie)? Dolný rad a všetko okrem znakov.
pub fn ovladaci(rady: &[Rad], rad: usize, kl: Klavesa) -> bool {
    rad + 1 == rady.len() || !matches!(kl, Klavesa::Znak(_) | Klavesa::Vloz(_))
}

/// Pás znakov čakajúcej číslice pri poli („a b c á ä č 2“, zvolený zvýraznený) – text a index zvoleného znaku.
pub fn pas_t9(d: u8, druh: Druh, r: Rozlozenie, index: usize) -> (Vec<char>, usize) {
    let z: Vec<char> = znaky_cislice(d, druh, r).chars().map(|c| if c == ' ' { '␣' } else { c }).collect();
    let i = index.min(z.len().saturating_sub(1));
    (z, i)
}

// ---------------------------------------------------------------------------------------------------------------
// Meranie: najkratšia cesta (počet stlačení) – skúška H437 a porovnanie rozložení
// ---------------------------------------------------------------------------------------------------------------

/// Najmenej stlačení (šípky a OK) na napísanie `text` obrazovkovou klávesnicou od zamerania `start` – hľadanie do
/// šírky cez stavy (strana, ⇧, zameranie). `None` = znak sa na klávesnici nedá napísať.
pub fn najmenej_stlaceni(
    druh: Druh,
    u: Usporiadanie,
    okraje: Okraje,
    start: Zameranie,
    text: &str,
) -> Option<usize> {
    use std::collections::{HashMap, VecDeque};
    let ciel: Vec<char> = text.chars().collect();
    type Stav = (usize, Strana, Shift, Zameranie);
    let mut rady_cache: HashMap<(Strana, bool), Vec<Rad>> = HashMap::new();
    let mut rady_pre =
        |s: Strana, v: bool| rady_cache.entry((s, v)).or_insert_with(|| rady(druh, s, v, u)).clone();
    let mut videne: HashMap<Stav, usize> = HashMap::new();
    let mut fronta: VecDeque<Stav> = VecDeque::new();
    let s0: Stav = (0, Strana::Pismena, Shift::Nie, start);
    videne.insert(s0, 0);
    fronta.push_back(s0);
    while let Some(s) = fronta.pop_front() {
        let d = videne[&s];
        let (pos, strana, shift, z) = s;
        if pos == ciel.len() {
            return Some(d);
        }
        let rr = rady_pre(strana, shift.velke());
        let mut dalsie: Vec<Stav> = Vec::new();
        for smer in [Smer::Vlavo, Smer::Vpravo, Smer::Hore, Smer::Dole] {
            if let Some(nz) = pohyb(&rr, z, smer, okraje) {
                dalsie.push((pos, strana, shift, nz));
            }
        }
        let kl = rr.get(z.rad).and_then(|r| klaves_v_stlpci(r, z.stlpec)).map(|x| rr[z.rad][x.0].0);
        match kl {
            Some(Klavesa::Znak(c)) => {
                let sedi = if druh == Druh::Hladanie {
                    c.to_lowercase().eq(ciel[pos].to_lowercase())
                } else {
                    c == ciel[pos]
                };
                if sedi {
                    let ns = if c.is_alphabetic() { shift.po_pismene() } else { shift };
                    dalsie.push((pos + 1, strana, ns, z));
                }
            }
            Some(Klavesa::Medzera) if ciel[pos] == ' ' => dalsie.push((pos + 1, strana, shift, z)),
            Some(Klavesa::Strana(ns)) => dalsie.push((pos, ns, shift, z)),
            Some(Klavesa::Velke) => dalsie.push((pos, strana, shift.dalsi(), z)),
            _ => {}
        }
        for n in dalsie {
            if let std::collections::hash_map::Entry::Vacant(e) = videne.entry(n) {
                e.insert(d + 1);
                fronta.push_back(n);
            }
        }
    }
    None
}

/// Stlačenia číslic pri viacnásobnom stlačení: (stlačení, čakaní – rovnaká číslica za sebou musí počkať
/// [`OKNO_T9`], alebo ľubovoľná šípka). `None` = znak číslice nemajú.
pub fn stlacenia_t9(text: &str, druh: Druh, r: Rozlozenie) -> Option<(usize, usize)> {
    let (mut n, mut cakania, mut predosla) = (0, 0, None);
    for c in text.chars().flat_map(char::to_lowercase) {
        let (d, i) =
            (0..=9u8).find_map(|d| znaky_cislice(d, druh, r).chars().position(|x| x == c).map(|i| (d, i)))?;
        if predosla == Some(d) {
            cakania += 1;
        }
        n += i + 1;
        predosla = Some(d);
    }
    Some((n, cakania))
}

/// Stlačenia číslic pri prediktívnom písaní so slovníkom `s`: každé písmeno jedna číslica, medzera 0, a koľkokrát
/// treba 1 (ďalší návrh), kým slovo nie je správne. `None` = slovo slovník nepozná.
pub fn stlacenia_prediktivne(text: &str, s: &Slovnik) -> Option<usize> {
    let mut n = 0;
    for (i, slovo) in text.split(' ').enumerate() {
        if i > 0 {
            n += 1;
        }
        let slovo: String = slovo.chars().flat_map(char::to_lowercase).collect();
        let cislice: Option<String> =
            slovo.chars().map(|c| cislica_znaku(c).map(|d| char::from(b'0' + d))).collect();
        let cislice = cislice?;
        n += cislice.len();
        let navrhy = s.navrhy(&cislice);
        let k = navrhy.iter().position(|w| *w == slovo)?;
        n += k;
    }
    Some(n)
}

#[cfg(test)]
mod skusky {
    use super::*;

    const VSETKY_U: [Usporiadanie; 3] = [Usporiadanie::Qwertz, Usporiadanie::Qwerty, Usporiadanie::Abecedne];
    const STRANY: [Strana; 3] = [Strana::Pismena, Strana::Diakritika, Strana::Znaky];

    #[test]
    fn rady_maju_desat_stlpcov_a_rovnake_sirky_na_stranach() {
        for druh in [Druh::Hladanie, Druh::Text, Druh::Adresa] {
            for u in VSETKY_U {
                let vzor = rady(druh, Strana::Pismena, false, u);
                for s in STRANY {
                    for v in [false, true] {
                        let rr = rady(druh, s, v, u);
                        assert_eq!(rr.len(), vzor.len(), "{druh:?} {u:?} {s:?}");
                        for (r, rad) in rr.iter().enumerate() {
                            assert_eq!(
                                rad.iter().map(|k| k.1).sum::<usize>(),
                                STLPCOV,
                                "{druh:?} {u:?} {s:?} {r}"
                            );
                            // šírky klávesov rovnaké na všetkých stranách – zameranie pri prepnutí ostane na mieste
                            let sirky: Vec<usize> = rad.iter().map(|k| k.1).collect();
                            let vz: Vec<usize> = vzor[r].iter().map(|k| k.1).collect();
                            assert_eq!(sirky, vz, "{druh:?} {u:?} {s:?} {r}");
                        }
                    }
                }
            }
        }
    }

    /// Všetky písmená a – z, celá slovenská a česká diakritika a bežné znaky sa dajú napísať v každom
    /// usporiadaní (hľadanie aj text) – a z každého klávesu sa dá dostať na každý.
    #[test]
    fn dosiahnutelnost_diakritika_a_znaky() {
        let povinne = "abcdefghijklmnopqrstuvwxyzáäčďéěíĺľňóôŕřšťúůýž0123456789.,-':!?&()/@#%+=*;\"";
        for druh in [Druh::Hladanie, Druh::Text] {
            for u in VSETKY_U {
                let mut vsetky = String::new();
                for s in STRANY {
                    for rad in rady(druh, s, false, u) {
                        for (k, _) in rad {
                            if let Klavesa::Znak(c) = k {
                                vsetky.push(c);
                            }
                        }
                    }
                }
                for c in povinne.chars() {
                    assert!(vsetky.contains(c), "{druh:?} {u:?}: chýba „{c}“");
                }
                for c in ['Á', 'Č', 'Ž', 'Q'] {
                    if druh == Druh::Text {
                        assert!(
                            najmenej_stlaceni(druh, u, Okraje::VSETKY, Zameranie::na(1, 0), &c.to_string())
                                .is_some(),
                            "{u:?}: veľké „{c}“"
                        );
                    }
                }
            }
        }
        // text so všetkým naraz sa dá napísať (aj meranie to potvrdí)
        let n = najmenej_stlaceni(
            Druh::Text,
            Usporiadanie::Qwertz,
            Okraje::VSETKY,
            Zameranie::na(1, 0),
            "Ťažký Ôsmy kôň!",
        );
        assert!(n.is_some());
    }

    #[test]
    fn pohyb_dookola_a_drzanie_stlpca() {
        let rr = rady(Druh::Text, Strana::Pismena, false, Usporiadanie::Qwertz);
        // ◀ na začiatku radu → koniec radu; ▶ na konci → začiatok
        let z = Zameranie::na(1, 0);
        assert_eq!(pohyb(&rr, z, Smer::Vlavo, Okraje::VSETKY), Some(Zameranie::na(1, 9)));
        assert_eq!(pohyb(&rr, Zameranie::na(1, 9), Smer::Vpravo, Okraje::VSETKY), Some(Zameranie::na(1, 0)));
        assert_eq!(pohyb(&rr, z, Smer::Vlavo, Okraje::ZIADNE), None);
        // ▲ z prvého radu → posledný; ▼ z posledného → prvý
        let hore = pohyb(&rr, Zameranie::na(0, 2), Smer::Hore, Okraje::VSETKY).unwrap();
        assert_eq!(hore.rad, 4);
        assert_eq!(pohyb(&rr, hore, Smer::Dole, Okraje::VSETKY).unwrap(), Zameranie::na(0, 2));
        // stĺpec drží aj cez široký medzerník: „m“ (rad 3, stĺpec 7) ▼ Hotovo ▲ „m“; „b“ (stĺpec 5) ▼ medzera ▲ „b“
        let m = Zameranie::na(3, 7);
        let d = pohyb(&rr, m, Smer::Dole, Okraje::VSETKY).unwrap();
        assert_eq!(rr[4][d.poradie(&rr)].0, Klavesa::Potvrd);
        assert_eq!(pohyb(&rr, d, Smer::Hore, Okraje::VSETKY).unwrap(), m);
        let v = Zameranie::na(3, 5);
        let d = pohyb(&rr, v, Smer::Dole, Okraje::VSETKY).unwrap();
        assert_eq!(rr[4][d.poradie(&rr)].0, Klavesa::Medzera);
        assert_eq!(pohyb(&rr, d, Smer::Hore, Okraje::VSETKY).unwrap(), v);
        // vodorovne na široký kláves: cieľ je jeho stred
        let sp = pohyb(&rr, Zameranie::na(4, 3), Smer::Vpravo, Okraje::VSETKY).unwrap();
        assert_eq!((sp.stlpec, sp.ciel), (4, 5));
        assert_eq!(najdi(&rr, Klavesa::Potvrd), Some(Zameranie::na(4, 7)));
    }

    #[test]
    fn t9_viacnasobne_s_diakritikou_a_oknom() {
        let t0 = Instant::now();
        let ms = |m: u64| t0 + Duration::from_millis(m);
        let z = znaky_cislice(2, Druh::Text, Rozlozenie::Sk);
        assert_eq!(z, "abcáäč2");
        let mut t = T9::default();
        assert_eq!(t.stlac(2, z, ms(0)), Some(ZnakT9::Pridaj('a')));
        assert_eq!(t.stlac(2, z, ms(400)), Some(ZnakT9::Nahrad('b')));
        assert_eq!(t.stlac(2, z, ms(800)), Some(ZnakT9::Nahrad('c')));
        assert_eq!(t.stlac(2, z, ms(1200)), Some(ZnakT9::Nahrad('á')));
        assert_eq!(t.caka(), Some((2, 3)));
        // po okne nový znak
        assert_eq!(t.stlac(2, z, ms(2300)), Some(ZnakT9::Pridaj('a')));
        // dookola: 7 znakov → ôsme stlačenie zasa „a“
        let mut t = T9::default();
        let mut posledny = None;
        for i in 0..8 {
            posledny = t.stlac(2, z, ms(i * 100));
        }
        assert_eq!(posledny, Some(ZnakT9::Nahrad('a')));
        // iná číslica = nový znak hneď; zabudni = nový znak
        let mut t = T9::default();
        t.stlac(5, znaky_cislice(5, Druh::Text, Rozlozenie::Sk), ms(0));
        assert_eq!(
            t.stlac(6, znaky_cislice(6, Druh::Text, Rozlozenie::Sk), ms(100)),
            Some(ZnakT9::Pridaj('m'))
        );
        t.zabudni();
        assert_eq!(
            t.stlac(6, znaky_cislice(6, Druh::Text, Rozlozenie::Sk), ms(150)),
            Some(ZnakT9::Pridaj('m'))
        );
        // 0 = medzera, 1 = interpunkcia, adresa číslica najprv
        assert!(znaky_cislice(0, Druh::Text, Rozlozenie::Cz).starts_with(' '));
        assert!(znaky_cislice(1, Druh::Hladanie, Rozlozenie::En).starts_with('.'));
        assert_eq!(znaky_cislice(2, Druh::Adresa, Rozlozenie::Sk), "2abc");
        // každé písmeno slovenskej a českej abecedy je na niektorej číslici svojho jazyka
        for (r, abeceda) in [
            (Rozlozenie::Sk, "aáäbcčdďeéfghiíjklĺľmnňoóôpqrŕsštťuúvwxyýzž"),
            (Rozlozenie::Cz, "aábcčdďeéěfghiíjklmnňoópqrřsštťuúůvwxyýzž"),
        ] {
            for c in abeceda.chars() {
                assert!((0..=9).any(|d| znaky_cislice(d, Druh::Text, r).contains(c)), "{r:?} {c}");
            }
        }
    }

    #[test]
    fn prediktivne_podla_slovnika() {
        let s =
            Slovnik::novy(["Marhuľa", "Lipka", "Pán prstov", "Mrázny deň", "Matica", "Mama Lia!", "Nová"]);
        let mut p = Predikcia::default();
        // 6 → „m“ (Mama / Marhuľa / Matica / Mrázny); 2 → „ma“; 7 → „mar“ (Marhuľa)
        let u = p.cislica(6, &s, None).unwrap();
        assert_eq!(u.zmaz, 0);
        let u = p.cislica(2, &s, None).unwrap();
        assert_eq!((u.zmaz, u.vloz.as_str()), (1, "ma"));
        let u = p.cislica(7, &s, None).unwrap();
        assert_eq!(u.vloz, "mar");
        assert_eq!(p.navrh(&s), Some("marhuľa"));
        // 6-2-8 = „mat“ (Matica)
        let mut p = Predikcia::default();
        let mut posledna = None;
        for d in [6, 2, 8] {
            posledna = p.cislica(d, &s, None);
        }
        assert_eq!(posledna.unwrap().vloz, "mat");
        // 6-6-8 „nov“ (Nová) aj „mot“? slovník pozná len Nová – ďalší návrh nie je
        let mut p = Predikcia::default();
        for d in [6, 6, 8] {
            p.cislica(d, &s, None);
        }
        assert_eq!(p.navrh(&s), Some("nová"));
        assert_eq!(p.dalsi(&s), None);
        // 6-2 má viac návrhov s rôznym začiatkom? „ma“ – všetky začínajú „ma“, preto 1 nedá iný
        let mut p = Predikcia::default();
        p.cislica(6, &s, None);
        // „m“ vs „n“ (Nová) – 1 prepne na „n“
        let u = p.dalsi(&s).unwrap();
        assert_eq!((u.zmaz, u.vloz.as_str()), (1, "n"));
        // neznáme slovo: prvé písmená číslic
        let mut p = Predikcia::default();
        let u = p.cislica(9, &s, None).unwrap();
        assert_eq!(u.vloz, "w");
        let u = p.cislica(9, &s, Some("w")).unwrap();
        assert_eq!((u.zmaz, u.vloz.as_str()), (1, "ww"));
        assert_eq!(cislica_znaku('č'), Some(2));
        assert_eq!(cislica_znaku('Ž'), Some(9));
        assert_eq!(cislica_znaku('1'), None);
    }

    /// **Meranie H437** (správa vlákna A): najmenej stlačení pre „marhula“, „lipka“, „pan prstov“, „Mrázny deň“ –
    /// QWERTZ bez a s pohybom dookola, abecedná, viacnásobné stlačenie číslic a prediktívne. Vypíše tabuľku
    /// (`cargo test -p orchidea-tv meranie_h437 -- --nocapture`) a overí, že dookola nie je horšie a T9 je
    /// najkratšie.
    #[test]
    fn meranie_h437() {
        let slova = ["marhula", "lipka", "pan prstov", "Mrázny deň"];
        let s = Slovnik::novy([
            "Marhuľa",
            "Lipka",
            "Čajka",
            "Pán prstov",
            "Mrázny deň",
            "Matica",
            "Mama Lia!",
            "Juh",
            "Prameň",
            "Novina",
            "Panoráma",
            "Panická izba",
            "Mrazivé ráno",
        ]);
        let start_h = Zameranie::na(0, 0);
        let start_t = Zameranie::na(1, 0);
        // Kinovňa: ◀ na začiatku radu otvorí ľavé menu (H70), ▶ dookola len bez výsledkov, ▲ z prvého radu do poľa
        let kinovna = Okraje { vlavo: false, vpravo: true, hore: false, dole: true };
        println!(
            "| text | QWERTZ bez dookola (H420) | Kinovňa H437 | QWERTZ dookola | abecedná dookola | pole textu QWERTZ dookola | T9 viacnásobné (stlačení + čakaní) | T9 prediktívne |"
        );
        for w in slova {
            let hladanie = w.to_lowercase();
            let a =
                najmenej_stlaceni(Druh::Hladanie, Usporiadanie::Qwertz, Okraje::ZIADNE, start_h, &hladanie)
                    .unwrap();
            let b =
                najmenej_stlaceni(Druh::Hladanie, Usporiadanie::Qwertz, Okraje::VSETKY, start_h, &hladanie)
                    .unwrap();
            let k =
                najmenej_stlaceni(Druh::Hladanie, Usporiadanie::Qwertz, kinovna, start_h, &hladanie).unwrap();
            let c =
                najmenej_stlaceni(Druh::Hladanie, Usporiadanie::Abecedne, Okraje::VSETKY, start_h, &hladanie)
                    .unwrap();
            let d = najmenej_stlaceni(Druh::Text, Usporiadanie::Qwertz, Okraje::VSETKY, start_t, w).unwrap();
            let (e, ce) = stlacenia_t9(w, Druh::Text, Rozlozenie::Sk).unwrap();
            let slovnikove = match w {
                "marhula" => "marhuľa",
                "pan prstov" => "pán prstov",
                "Mrázny deň" => "mrázny deň",
                x => x,
            };
            let f = stlacenia_prediktivne(slovnikove, &s).unwrap();
            println!("| {w} | {a} | {k} | {b} | {c} | {d} | {e} + {ce} | {f} |");
            assert!(b <= k && k <= a, "{w}: Kinovňa medzi");
            assert!(b <= a, "{w}: dookola nesmie byť horšie");
            assert!(f < e && f < b, "{w}: prediktívne najkratšie");
        }
    }
}

//! **Robot na mriežke** (H436, kap. 2.11) – základy algoritmov: hráč skladá robotovi **program z príkazov**
//! (krok, otoč vľavo, otoč vpravo, **opakuj N×** … koniec), OK ho spustí a robot ide krok za krokom (tik od
//! hostiteľa; OK počas behu = ďalší krok hneď). Pri náraze alebo keď robot nedôjde, program ostane – hľadanie
//! a oprava chyby. Úrovne „najkratší program“ (najviac príkazov) a „nájdi chybu v hotovom programe“ (Expert).
//!
//! **Ovládanie:** hore = krok, vľavo / vpravo = otoč, číslica 2–9 = opakuj N× (príkazy za ním sú vnútri),
//! dole = koniec opakovania, 0 alebo Zmaž = zmaž príkaz pred kurzorom, CH− / CH+ = kurzor, OK = spusti,
//! Ponuka = preskočiť úroveň. **Pokojné tempo:** len krok a otočenia, krátke dráhy, bodky ukazujú, kam robot
//! pôjde, ešte pred spustením.
//!
//! Úrovne sú vlastné (inšpirácia súťažou Bobor / Bobřík informatiky – nič neprevzaté); každá má overené riešenie
//! (skúšky). **Teplo:** pohyb je krokový – prekreslenie raz za krok (0,6–0,9 s), bez behu žiadne tiky.

use super::kviz::{OdozvaKvizu, ZvukKvizu};
use super::profil::Profil;
use super::ramec::{Faza, Odozva, Ramec};
use super::skore::Skore;
use crate::kreslenie::Vzhlad;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, Farba, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{Rez, StupnicaTv};
use orchidea_vzhlad::prvky_tv::{rozstup_riadkov, zalom};

const H: f32 = 1080.0;
/// Najviac príkazov v programe a najviac vykonaných krokov (nekonečné opakovanie nie je, ale 9 × 9 × 9 áno).
pub const NAJVIAC_PRIKAZOV: usize = 40;
const NAJVIAC_KROKOV: usize = 400;

/// Príkaz programu (ako ho hráč vidí – opakovanie má začiatok a koniec).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prikaz {
    Krok,
    Vlavo,
    Vpravo,
    /// opakuj N× – príkazy až po [`Prikaz::Koniec`] (chýbajúci koniec = do konca programu)
    Opakuj(u8),
    Koniec,
}

/// Úroveň: mapa (`#` stena, `.` voľno, `C` cieľ, `*` hviezda, robot `^ > v <` so smerom), overené riešenie
/// (zápis K krok, L vľavo, P vpravo, `n(` … `)` opakuj), najviac príkazov, hotový program s chybou.
#[derive(Clone, Copy, Debug)]
pub struct Uroven {
    pub mapa: &'static [&'static str],
    pub riesenie: &'static str,
    pub najviac: Option<usize>,
    pub s_chybou: Option<&'static str>,
}

const fn u(mapa: &'static [&'static str], riesenie: &'static str) -> Uroven {
    Uroven { mapa, riesenie, najviac: None, s_chybou: None }
}

const SCHODY5: &[&str] = &["v#####", "..####", "#..###", "##..##", "###..#", "####.C"];
const SCHODY7: &[&str] =
    &["v#######", "..######", "#..#####", "##..####", "###..###", "####..##", "#####..#", "######.C"];
const OBDLZNIK: &[&str] = &[">....", "####.", "C###.", ".###.", "....."];
const ROHY: &[&str] = &[">...*", "C###.", ".###.", ".###.", "*...*"];
const HAD: &[&str] = &[">.....", "#####.", "......", ".#####", ".....C"];
const SCHODY_MALE: &[&str] = &["###.C", "##..#", "#..##", ">.###"];

/// Pokojné tempo: krátke dráhy, len krok a otočenia.
pub const UROVNE_POKOJNE: &[Uroven] = &[
    u(&[".....", ">...C", "....."], "KKKK"),
    u(&["....C", ".....", ">...."], "KKKKLKK"),
    u(&[".....", ">.#.C", "....."], "KLKPKKKPK"),
    u(&["#####", ">.*.C", "#####"], "KKKK"),
    u(&[">...#", "###.#", "C...#"], "KKKPKKPKKK"),
    u(&["v###C", ".###.", "..*.."], "KKLKKKKLKK"),
];

/// Základ: otočenia a prvé opakovanie.
pub const UROVNE_ZAKLAD: &[Uroven] = &[
    u(&["#########", ">.......C", "#########"], "8(K)"),
    u(SCHODY_MALE, "K3(LKPK)"),
    u(&[".....", ".###.", ".#C#.", ".#.#.", ">...."], "KKLKK"),
    u(&["#######", ">*.*.*C", "#######"], "6(K)"),
    u(SCHODY5, "K4(LKPK)LK"),
    u(&[">..#C", "...#.", "....."], "KKPKKLKKLKK"),
];

/// Pokročilé: najkratší program (opakovanie v opakovaní).
pub const UROVNE_POKROCILE: &[Uroven] = &[
    Uroven { mapa: OBDLZNIK, riesenie: "3(4(K)P)KK", najviac: Some(7), s_chybou: None },
    Uroven { mapa: ROHY, riesenie: "3(4(K)P)3(K)", najviac: Some(6), s_chybou: None },
    Uroven { mapa: HAD, riesenie: "5(K)P2(K)P5(K)L2(K)L5(K)", najviac: Some(14), s_chybou: None },
    Uroven { mapa: SCHODY7, riesenie: "K6(LKPK)LK", najviac: Some(8), s_chybou: None },
];

/// Expert: nájdi chybu v hotovom programe (a nepresiahni najviac príkazov).
pub const UROVNE_EXPERT: &[Uroven] = &[
    Uroven { mapa: OBDLZNIK, riesenie: "3(4(K)P)KK", najviac: Some(6), s_chybou: Some("3(4(K)L)KK") },
    Uroven { mapa: SCHODY_MALE, riesenie: "K3(LKPK)", najviac: Some(6), s_chybou: Some("K3(LKKP)") },
    Uroven { mapa: ROHY, riesenie: "3(4(K)P)3(K)", najviac: Some(6), s_chybou: Some("3(3(K)P)3(K)") },
    Uroven {
        mapa: HAD,
        riesenie: "5(K)P2(K)P5(K)L2(K)L5(K)",
        najviac: Some(14),
        s_chybou: Some("5(K)P2(K)P5(K)P2(K)L5(K)"),
    },
    Uroven { mapa: SCHODY7, riesenie: "K6(LKPK)LK", najviac: Some(8), s_chybou: Some("K5(LKPK)LK") },
];

pub fn urovne(p: Profil) -> &'static [Uroven] {
    match p {
        Profil::PokojneTempo => UROVNE_POKOJNE,
        Profil::Zaklad => UROVNE_ZAKLAD,
        Profil::Pokrocile => UROVNE_POKROCILE,
        Profil::Expert => UROVNE_EXPERT,
    }
}

/// Program zo zápisu úrovne (K, L, P, `n(` … `)`; iné znaky sa preskočia).
pub fn citaj_program(t: &str) -> Vec<Prikaz> {
    let mut v = Vec::new();
    let mut z = t.chars().peekable();
    while let Some(c) = z.next() {
        match c {
            'K' => v.push(Prikaz::Krok),
            'L' => v.push(Prikaz::Vlavo),
            'P' => v.push(Prikaz::Vpravo),
            ')' => v.push(Prikaz::Koniec),
            '2'..='9' => {
                if z.peek() == Some(&'(') {
                    z.next();
                }
                v.push(Prikaz::Opakuj(c as u8 - b'0'));
            }
            _ => {}
        }
    }
    v
}

/// Počet príkazov (koniec opakovania sa nepočíta – je to zátvorka).
pub fn pocet_prikazov(p: &[Prikaz]) -> usize {
    p.iter().filter(|&&x| x != Prikaz::Koniec).count()
}

/// Rozvinutý program: jednoduché príkazy s indexom príkazu v programe (na zvýraznenie). Chýbajúci koniec
/// opakovania = do konca programu, koniec navyše sa preskočí; najviac [`NAJVIAC_KROKOV`].
pub fn rozvin(p: &[Prikaz]) -> Vec<(Prikaz, usize)> {
    fn blok(p: &[Prikaz], mut i: usize, v: &mut Vec<(Prikaz, usize)>) -> usize {
        while i < p.len() {
            match p[i] {
                Prikaz::Koniec => return i + 1,
                Prikaz::Opakuj(n) => {
                    let mut za = i + 1;
                    for _ in 0..n {
                        za = blok(p, i + 1, v);
                        if v.len() > NAJVIAC_KROKOV {
                            break;
                        }
                    }
                    i = za;
                }
                x => {
                    v.push((x, i));
                    i += 1;
                }
            }
            if v.len() > NAJVIAC_KROKOV {
                break;
            }
        }
        i
    }
    let mut v = Vec::new();
    let mut i = 0;
    while i < p.len() {
        i = blok(p, i, &mut v);
        if v.len() > NAJVIAC_KROKOV {
            break;
        }
    }
    v.truncate(NAJVIAC_KROKOV);
    v
}

/// Smer: 0 sever, 1 východ, 2 juh, 3 západ.
const POSUN: [(i32, i32); 4] = [(-1, 0), (0, 1), (1, 0), (0, -1)];

/// Svet úrovne.
#[derive(Clone, Debug, PartialEq)]
pub struct Svet {
    pub sirka: usize,
    pub vyska: usize,
    steny: Vec<bool>,
    pub ciel: (usize, usize),
    pub hviezdy: Vec<(usize, usize)>,
    pub start: (usize, usize, u8),
}

impl Svet {
    pub fn z_mapy(m: &[&str]) -> Svet {
        let vyska = m.len();
        let sirka = m.iter().map(|r| r.chars().count()).max().unwrap_or(0);
        let mut s = Svet {
            sirka,
            vyska,
            steny: vec![false; sirka * vyska],
            ciel: (0, 0),
            hviezdy: Vec::new(),
            start: (0, 0, 1),
        };
        for (r, riadok) in m.iter().enumerate() {
            for (c, z) in riadok.chars().enumerate() {
                match z {
                    '#' => s.steny[r * sirka + c] = true,
                    'C' => s.ciel = (r, c),
                    '*' => s.hviezdy.push((r, c)),
                    '^' | '>' | 'v' | '<' => {
                        s.start = (r, c, "^>v<".chars().position(|x| x == z).unwrap_or(1) as u8)
                    }
                    _ => {}
                }
            }
        }
        s
    }

    pub fn stena(&self, r: usize, c: usize) -> bool {
        self.steny.get(r * self.sirka + c).copied().unwrap_or(true)
    }
}

/// Stav robota počas behu.
#[derive(Clone, Debug, PartialEq)]
pub struct StavRobota {
    pub r: usize,
    pub c: usize,
    pub smer: u8,
    pub zobrate: Vec<bool>,
}

/// Výsledok jedného kroku.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Krok {
    Dalej,
    /// v cieli so všetkými hviezdami
    Ciel,
    /// narazil do steny alebo okraja
    Naraz,
}

impl StavRobota {
    pub fn novy(s: &Svet) -> StavRobota {
        StavRobota { r: s.start.0, c: s.start.1, smer: s.start.2, zobrate: vec![false; s.hviezdy.len()] }
    }

    pub fn vykonaj(&mut self, s: &Svet, p: Prikaz) -> Krok {
        match p {
            Prikaz::Vlavo => self.smer = (self.smer + 3) % 4,
            Prikaz::Vpravo => self.smer = (self.smer + 1) % 4,
            Prikaz::Krok => {
                let (dr, dc) = POSUN[usize::from(self.smer % 4)];
                let (r, c) = (self.r as i32 + dr, self.c as i32 + dc);
                if r < 0
                    || c < 0
                    || r as usize >= s.vyska
                    || c as usize >= s.sirka
                    || s.stena(r as usize, c as usize)
                {
                    return Krok::Naraz;
                }
                (self.r, self.c) = (r as usize, c as usize);
                if let Some(i) = s.hviezdy.iter().position(|&h| h == (self.r, self.c)) {
                    self.zobrate[i] = true;
                }
                if (self.r, self.c) == s.ciel && self.zobrate.iter().all(|&z| z) {
                    return Krok::Ciel;
                }
            }
            Prikaz::Opakuj(_) | Prikaz::Koniec => {}
        }
        Krok::Dalej
    }
}

/// Celý beh programu bez obrazovky: (výsledok, počet vykonaných krokov, stav na konci). `None` = program
/// skončil a robot nie je v cieli.
pub fn spusti_cely(s: &Svet, p: &[Prikaz]) -> (Option<Krok>, usize, StavRobota) {
    let mut st = StavRobota::novy(s);
    for (i, (x, _)) in rozvin(p).into_iter().enumerate() {
        match st.vykonaj(s, x) {
            Krok::Dalej => {}
            k => return (Some(k), i + 1, st),
        }
    }
    (None, 0, st)
}

/// Čo sa práve deje v kole.
#[derive(Clone, Debug, PartialEq)]
enum Rezim {
    Uprava,
    /// beh: rozvinutý program, ďalší krok, stav, nazbieraný čas tiku
    Beh {
        kroky: Vec<(Prikaz, usize)>,
        dalsi: usize,
        stav: StavRobota,
        cas_ms: u32,
    },
}

/// Správa pod mriežkou.
#[derive(Clone, Debug, PartialEq)]
enum Sprava {
    Ziadna,
    /// náraz pri príkaze (index v programe) – robot ostane, kde narazil
    Naraz(usize, StavRobota),
    Nedosiel(StavRobota),
    Hviezdy(StavRobota),
    Vela(usize, usize),
    Ciel {
        prikazov: usize,
        najkratsie: usize,
        body: u64,
    },
}

/// Hra Robot na mriežke.
#[derive(Clone, Debug)]
pub struct Robot {
    stupnica: StupnicaTv,
    ramec: Ramec,
    profil: Profil,
    urovne: &'static [Uroven],
    poradie: usize,
    svet: Svet,
    program: Vec<Prikaz>,
    kurzor: usize,
    rezim: Rezim,
    sprava: Sprava,
    pokusy: u32,
    skore: Skore,
}

impl Robot {
    pub fn nova(st: StupnicaTv, profil: Profil) -> Robot {
        let urovne = urovne(profil);
        let mut r = Robot {
            stupnica: st,
            ramec: Ramec::novy(st),
            profil,
            urovne,
            poradie: 0,
            svet: Svet::z_mapy(urovne[0].mapa),
            program: Vec::new(),
            kurzor: 0,
            rezim: Rezim::Uprava,
            sprava: Sprava::Ziadna,
            pokusy: 0,
            skore: Skore::default(),
        };
        r.priprav_uroven();
        r
    }

    pub fn faza(&self) -> Faza {
        self.ramec.faza()
    }

    pub fn skore(&self) -> &Skore {
        &self.skore
    }

    pub fn program(&self) -> &[Prikaz] {
        &self.program
    }

    pub fn svet(&self) -> &Svet {
        &self.svet
    }

    /// (poradie úrovne od 0, počet úrovní)
    pub fn pozicia(&self) -> (usize, usize) {
        (self.poradie, self.urovne.len())
    }

    pub fn bezi(&self) -> bool {
        matches!(self.rezim, Rezim::Beh { .. })
    }

    /// Tiky len počas behu robota (nie pri úprave, pauze ani vyhodnotení).
    pub fn potrebuje_tiky(&self) -> bool {
        self.ramec.faza() == Faza::Kolo && !self.ramec.v_pauze() && self.bezi()
    }

    fn uroven(&self) -> &Uroven {
        &self.urovne[self.poradie.min(self.urovne.len() - 1)]
    }

    fn priprav_uroven(&mut self) {
        let u = *self.uroven();
        self.svet = Svet::z_mapy(u.mapa);
        self.program = u.s_chybou.map(citaj_program).unwrap_or_default();
        self.kurzor = self.program.len();
        self.rezim = Rezim::Uprava;
        self.sprava = Sprava::Ziadna;
        self.pokusy = 0;
    }

    fn krok_ms(&self) -> u32 {
        if self.profil == Profil::PokojneTempo { 900 } else { 600 }
    }

    /// Smie profil opakovanie?
    fn opakovanie(&self) -> bool {
        self.profil != Profil::PokojneTempo
    }

    fn vloz(&mut self, p: Prikaz) {
        if pocet_prikazov(&self.program) >= NAJVIAC_PRIKAZOV && p != Prikaz::Koniec {
            return;
        }
        self.program.insert(self.kurzor, p);
        self.kurzor += 1;
        self.sprava = Sprava::Ziadna;
    }

    /// Je kurzor vnútri neukončeného opakovania?
    fn v_opakovani(&self) -> bool {
        let mut hlbka = 0i32;
        for &p in &self.program[..self.kurzor] {
            match p {
                Prikaz::Opakuj(_) => hlbka += 1,
                Prikaz::Koniec => hlbka = (hlbka - 1).max(0),
                _ => {}
            }
        }
        hlbka > 0
    }

    fn spusti(&mut self) {
        // prázdny program (alebo len opakovanie bez príkazov) sa nespúšťa a nepočíta sa ako pokus
        if rozvin(&self.program).is_empty() {
            return;
        }
        let n = pocet_prikazov(&self.program);
        if let Some(max) = self.uroven().najviac
            && n > max
        {
            self.sprava = Sprava::Vela(n, max);
            return;
        }
        self.pokusy += 1;
        self.sprava = Sprava::Ziadna;
        self.rezim = Rezim::Beh {
            kroky: rozvin(&self.program),
            dalsi: 0,
            stav: StavRobota::novy(&self.svet),
            cas_ms: 0,
        };
    }

    /// Jeden krok behu; po konci nastaví správu (a pri cieli vyhodnotenie).
    fn krok_behu(&mut self, o: &mut OdozvaKvizu) {
        let Rezim::Beh { kroky, dalsi, stav, cas_ms } = &mut self.rezim else { return };
        *cas_ms = 0;
        o.prekreslit = true;
        let Some(&(p, i)) = kroky.get(*dalsi) else {
            let stav = stav.clone();
            let v_cieli = (stav.r, stav.c) == self.svet.ciel;
            self.sprava = if v_cieli { Sprava::Hviezdy(stav) } else { Sprava::Nedosiel(stav) };
            self.rezim = Rezim::Uprava;
            o.zvuk = Some(ZvukKvizu::Nespravne);
            return;
        };
        *dalsi += 1;
        match stav.vykonaj(&self.svet, p) {
            Krok::Dalej => {}
            Krok::Naraz => {
                self.sprava = Sprava::Naraz(i, stav.clone());
                self.rezim = Rezim::Uprava;
                o.zvuk = Some(ZvukKvizu::Nespravne);
            }
            Krok::Ciel => {
                let prikazov = pocet_prikazov(&self.program);
                let najkratsie = pocet_prikazov(&citaj_program(self.uroven().riesenie));
                let zaklad = if self.profil == Profil::PokojneTempo {
                    100
                } else {
                    let za_pokusy =
                        100u64.saturating_sub(20 * u64::from(self.pokusy.saturating_sub(1))).max(40);
                    za_pokusy + if prikazov <= najkratsie { 50 } else { 0 }
                };
                let body = self.skore.spravne(zaklad, self.profil);
                self.sprava = Sprava::Ciel { prikazov, najkratsie, body };
                self.ramec.nastav_fazu(Faza::Vyhodnotenie);
                o.zvuk = Some(ZvukKvizu::Spravne);
            }
        }
    }

    fn dalsia_uroven(&mut self, o: &mut OdozvaKvizu) {
        self.poradie += 1;
        if self.poradie >= self.urovne.len() {
            self.ramec.nastav_fazu(Faza::Vysledok);
            o.zvuk = Some(ZvukKvizu::Koniec);
        } else {
            self.priprav_uroven();
            self.ramec.nastav_fazu(Faza::Kolo);
        }
        o.prekreslit = true;
    }

    pub fn kluc(&mut self, k: Kluc, j: Jazyk) -> OdozvaKvizu {
        let mut o = OdozvaKvizu::default();
        match self.ramec.kluc(k, j) {
            Odozva::Skonci => o.odchod = true,
            Odozva::Pauza | Odozva::Pokracuj | Odozva::Pohyb => o.prekreslit = true,
            Odozva::Nic => {}
            Odozva::Hra(k) => match (self.ramec.faza(), k) {
                (Faza::Uvod, Kluc::Ok) => {
                    self.ramec.nastav_fazu(Faza::Kolo);
                    o.prekreslit = true;
                }
                (Faza::Kolo, Kluc::Ok) if self.bezi() => self.krok_behu(&mut o),
                (Faza::Kolo, _) if self.bezi() => {}
                (Faza::Kolo, Kluc::Ok) => {
                    self.spusti();
                    o.prekreslit = true;
                }
                (Faza::Kolo, Kluc::Hore) => {
                    self.vloz(Prikaz::Krok);
                    o.prekreslit = true;
                }
                (Faza::Kolo, Kluc::Vlavo) => {
                    self.vloz(Prikaz::Vlavo);
                    o.prekreslit = true;
                }
                (Faza::Kolo, Kluc::Vpravo) => {
                    self.vloz(Prikaz::Vpravo);
                    o.prekreslit = true;
                }
                (Faza::Kolo, Kluc::Cislica(n)) if (2..=9).contains(&n) && self.opakovanie() => {
                    self.vloz(Prikaz::Opakuj(n));
                    o.prekreslit = true;
                }
                (Faza::Kolo, Kluc::Dole) if self.v_opakovani() => {
                    self.vloz(Prikaz::Koniec);
                    o.prekreslit = true;
                }
                (Faza::Kolo, Kluc::Zmaz | Kluc::Cislica(0)) if self.kurzor > 0 => {
                    self.kurzor -= 1;
                    self.program.remove(self.kurzor);
                    self.sprava = Sprava::Ziadna;
                    o.prekreslit = true;
                }
                (Faza::Kolo, Kluc::StranaDole) if self.kurzor > 0 => {
                    self.kurzor -= 1;
                    o.prekreslit = true;
                }
                (Faza::Kolo, Kluc::StranaHore) if self.kurzor < self.program.len() => {
                    self.kurzor += 1;
                    o.prekreslit = true;
                }
                (Faza::Kolo, Kluc::Ponuka) => {
                    // preskočiť úroveň (nikdy sa nezasekne) – bez bodov
                    self.skore.nespravne();
                    self.dalsia_uroven(&mut o);
                }
                (Faza::Vyhodnotenie, Kluc::Ok) => self.dalsia_uroven(&mut o),
                (Faza::Vysledok, Kluc::Ok) => {
                    self.poradie = 0;
                    self.skore = Skore::default();
                    self.priprav_uroven();
                    self.ramec.nastav_fazu(Faza::Kolo);
                    o.prekreslit = true;
                }
                _ => {}
            },
        }
        o
    }

    /// Tik behu: krok robota každých 0,6 s (Pokojné tempo 0,9 s).
    pub fn tik(&mut self, ms: u32) -> OdozvaKvizu {
        let mut o = OdozvaKvizu::default();
        if !self.potrebuje_tiky() {
            return o;
        }
        let krok = self.krok_ms();
        if let Rezim::Beh { cas_ms, .. } = &mut self.rezim {
            *cas_ms = cas_ms.saturating_add(ms);
            if *cas_ms >= krok {
                self.krok_behu(&mut o);
            }
        }
        o
    }

    pub fn kresli_pauzu(&self, v: &Vzhlad, mierka: f32) -> Option<Kreslic> {
        self.ramec.kresli_pauzu(v, mierka)
    }

    /// Text príkazu na obrazovke.
    fn text_prikazu(p: Prikaz, j: Jazyk) -> String {
        match p {
            Prikaz::Krok => texty::text(j, "hry.robot.krok").to_string(),
            Prikaz::Vlavo => texty::text(j, "hry.robot.vlavo").to_string(),
            Prikaz::Vpravo => texty::text(j, "hry.robot.vpravo").to_string(),
            Prikaz::Opakuj(n) => texty::text(j, "hry.robot.opakuj").replace("{n}", &n.to_string()),
            Prikaz::Koniec => ")".to_string(),
        }
    }

    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let w = st.sirka_plochy;
        let pozadie = zmiesaj(0x000000, t.okolie, 120);
        let mut k = Kreslic::novy(w, H, mierka, pozadie);
        let text = zmiesaj(pozadie, 0xFFFFFF, 225);
        let druhy = zmiesaj(pozadie, 0xFFFFFF, 160);
        let x = st.okraj_x();
        let sirka = w - 2.0 * x;
        let zakladna = |y: f32, rez: Rez| y + HORE * rez.velkost;
        let faza = self.ramec.faza();
        let z_napovedy = H - st.okraj_y() + DOLE * st.popis.velkost;
        let napoveda_kluc = match faza {
            Faza::Uvod => "hry.kviz.napoveda_uvod",
            Faza::Kolo if self.bezi() => "hry.robot.napoveda_beh",
            Faza::Kolo => "hry.robot.napoveda_kolo",
            Faza::Vyhodnotenie => "hry.kviz.napoveda_vyhodnotenie",
            Faza::Vysledok => "hry.kviz.napoveda_vysledok",
        };
        let napoveda = skrat(&k, texty::text(j, napoveda_kluc), sirka, st.popis);
        k.text_v_strede(&napoveda, x, sirka, z_napovedy, st.popis, druhy);
        let dole = z_napovedy - HORE * st.popis.velkost - r(24.0);
        let mut y = st.okraj_y();
        let (i, n) = self.pozicia();
        let vpravo = match faza {
            Faza::Kolo | Faza::Vyhodnotenie => format!(
                "{} / {n} · {}",
                (i + 1).min(n),
                texty::text(j, "hry.kviz.body").replace("{body}", &self.skore.body.to_string())
            ),
            _ => texty::text(j, self.profil.kluc_textu()).to_string(),
        };
        let w_vpravo = k.sirka(&vpravo, st.popis) + r(32.0);
        let nazov = skrat(&k, texty::text(j, "hry.robot.nazov"), sirka - w_vpravo, st.text);
        k.text(&nazov, x, zakladna(y, st.text), st.text, text);
        k.text_vpravo(&vpravo, x + sirka, zakladna(y, st.text), st.popis, druhy);
        y += rozstup_riadkov(st.text) + r(24.0);
        match faza {
            Faza::Uvod => {
                let pravidla =
                    if self.opakovanie() { "hry.robot.pravidla" } else { "hry.robot.pravidla_pokojne" };
                for riadok in zalom(&k, texty::text(j, pravidla), sirka, st.text) {
                    if y + rozstup_riadkov(st.text) > dole {
                        break;
                    }
                    k.text(&riadok, x, zakladna(y, st.text), st.text, text);
                    y += rozstup_riadkov(st.text);
                }
            }
            Faza::Kolo | Faza::Vyhodnotenie => self.kresli_kolo(&mut k, v, (x, y, sirka, dole - y), pozadie),
            Faza::Vysledok => {
                let hv = self.skore.hviezdicky();
                let pochvala = texty::text(
                    j,
                    ["hry.kviz.pochvala0", "hry.kviz.pochvala1", "hry.kviz.pochvala2", "hry.kviz.pochvala3"]
                        [usize::from(hv.min(3))],
                );
                let p = skrat(&k, pochvala, sirka, st.nadpis);
                k.text(&p, x, zakladna(y, st.nadpis), st.nadpis, text);
                y += rozstup_riadkov(st.nadpis) + r(16.0);
                for riadok in [
                    texty::text(j, "hry.kviz.spravne")
                        .replace("{n}", &self.skore.spravne.to_string())
                        .replace("{spolu}", &n.to_string()),
                    texty::text(j, "hry.kviz.body").replace("{body}", &self.skore.body.to_string()),
                ] {
                    if y + rozstup_riadkov(st.text) > dole {
                        break;
                    }
                    let s = skrat(&k, &riadok, sirka, st.text);
                    k.text(&s, x, zakladna(y, st.text), st.text, druhy);
                    y += rozstup_riadkov(st.text);
                }
                let rr = r(28.0);
                if y + 2.5 * rr < dole {
                    for s in 0..3u8 {
                        let f = if s < hv { t.hviezda } else { zmiesaj(pozadie, 0xFFFFFF, 50) };
                        super::klaviatura::kresli_tvar(
                            &mut k,
                            super::klaviatura::Tvar::Hviezda,
                            x + rr * 1.3 + f32::from(s) * rr * 3.0,
                            y + rr * 1.3,
                            rr,
                            f,
                        );
                    }
                }
            }
        }
        k
    }

    /// Kolo: vľavo mriežka so správou pod ňou, vpravo program a legenda.
    fn kresli_kolo(&self, k: &mut Kreslic, v: &Vzhlad, obl: (f32, f32, f32, f32), pozadie: Farba) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let (x, y, sirka, vyska) = obl;
        let text = zmiesaj(pozadie, 0xFFFFFF, 225);
        let druhy = zmiesaj(pozadie, 0xFFFFFF, 160);
        let zakladna = |y: f32, rez: Rez| y + HORE * rez.velkost;
        let w_mriezky = sirka * 0.52;
        let (x_prog, w_prog) = (x + w_mriezky + r(40.0), sirka - w_mriezky - r(40.0));
        // správa pod mriežkou (najviac 2 riadky)
        let sprava = self.text_spravy(j);
        let riadky_spravy: Vec<String> = if sprava.is_empty() {
            Vec::new()
        } else {
            zalom(k, &sprava, w_mriezky, st.text).into_iter().take(2).collect()
        };
        let h_spravy = riadky_spravy.len() as f32 * rozstup_riadkov(st.text);
        let farba_spravy = match self.sprava {
            Sprava::Ciel { .. } => zmiesaj(pozadie, t.uspech, 235),
            Sprava::Ziadna => druhy,
            _ => zmiesaj(pozadie, t.chyba, 235),
        };
        let mut ys = y + vyska - h_spravy;
        for riadok in &riadky_spravy {
            k.text(riadok, x, zakladna(ys, st.text), st.text, farba_spravy);
            ys += rozstup_riadkov(st.text);
        }
        // mriežka
        let s = &self.svet;
        let h_mriezky = vyska - h_spravy - if h_spravy > 0.0 { r(16.0) } else { 0.0 };
        let b = (w_mriezky / s.sirka as f32).min(h_mriezky / s.vyska as f32).max(1.0);
        let (mx, my) =
            (x + (w_mriezky - b * s.sirka as f32) / 2.0, y + (h_mriezky - b * s.vyska as f32) / 2.0);
        let medzera = (b * 0.06).max(1.0);
        let volne = zmiesaj(pozadie, 0xFFFFFF, 28);
        let stena = zmiesaj(pozadie, 0xFFFFFF, 120);
        for rr in 0..s.vyska {
            for cc in 0..s.sirka {
                let (px, py) = (mx + cc as f32 * b, my + rr as f32 * b);
                let f = if s.stena(rr, cc) { stena } else { volne };
                k.obdlznik(px + medzera, py + medzera, b - 2.0 * medzera, b - 2.0 * medzera, b * 0.12, f);
            }
        }
        let stred = |rr: usize, cc: usize| (mx + (cc as f32 + 0.5) * b, my + (rr as f32 + 0.5) * b);
        // cieľ: rámik a štvorec (tvar, nie farba sama)
        let (cx, cy) = stred(s.ciel.0, s.ciel.1);
        k.ram(cx - b * 0.38, cy - b * 0.38, b * 0.76, b * 0.76, b * 0.1, (b * 0.08).max(1.0), t.uspech);
        k.obdlznik(cx - b * 0.16, cy - b * 0.16, b * 0.32, b * 0.32, b * 0.04, t.uspech);
        // stav robota: počas behu aktuálny, po náraze / konci tam, kde zastal, inak štart
        let stav = match (&self.rezim, &self.sprava) {
            (Rezim::Beh { stav, .. }, _) => stav.clone(),
            (_, Sprava::Naraz(_, st) | Sprava::Nedosiel(st) | Sprava::Hviezdy(st)) => st.clone(),
            _ => StavRobota::novy(s),
        };
        for (h, &(hr, hc)) in s.hviezdy.iter().enumerate() {
            if !stav.zobrate.get(h).copied().unwrap_or(false) {
                let (hx, hy) = stred(hr, hc);
                super::klaviatura::kresli_tvar(
                    k,
                    super::klaviatura::Tvar::Hviezda,
                    hx,
                    hy,
                    b * 0.3,
                    t.hviezda,
                );
            }
        }
        // Pokojné tempo: bodky, kam robot pôjde (pred spustením)
        if !self.opakovanie() && !self.bezi() {
            let mut p = StavRobota::novy(s);
            for (x, _) in rozvin(&self.program) {
                let v = p.vykonaj(s, x);
                if v == Krok::Naraz {
                    break;
                }
                let (bx, by) = stred(p.r, p.c);
                k.kruh(bx, by, b * 0.08, zmiesaj(pozadie, t.zameranie, 200));
                if v == Krok::Ciel {
                    break;
                }
            }
        }
        // robot: trojuholník v smere pohybu s tmavým lemom
        let (rx, ry) = stred(stav.r, stav.c);
        let uhol = f32::from(stav.smer) * std::f32::consts::FRAC_PI_2;
        let bod = |a: f32, d: f32| (rx + d * (uhol + a).sin(), ry - d * (uhol + a).cos());
        let tmava = zmiesaj(0x000000, pozadie, 60);
        let tvar = |d: f32| [bod(0.0, d), bod(2.4, d * 0.85), bod(-2.4, d * 0.85)];
        k.mnohouholnik(&tvar(b * 0.42), tmava);
        k.mnohouholnik(&tvar(b * 0.34), t.akcent_v_texte);
        // program vpravo
        let mut yp = y;
        let u = self.uroven();
        let pocet = pocet_prikazov(&self.program);
        let hlavicka = match u.najviac {
            Some(m) => texty::text(j, "hry.robot.prikazov_najviac")
                .replace("{n}", &pocet.to_string())
                .replace("{max}", &m.to_string()),
            None => texty::text(j, "hry.robot.prikazov").replace("{n}", &pocet.to_string()),
        };
        let f_hlavicky =
            if u.najviac.is_some_and(|m| pocet > m) { zmiesaj(pozadie, t.chyba, 235) } else { druhy };
        let hs = skrat(k, &hlavicka, w_prog, st.popis);
        k.text(&hs, x_prog, zakladna(yp, st.popis), st.popis, f_hlavicky);
        yp += rozstup_riadkov(st.popis) + r(8.0);
        if u.s_chybou.is_some() {
            for riadok in
                zalom(k, texty::text(j, "hry.robot.najdi_chybu"), w_prog, st.popis).into_iter().take(2)
            {
                k.text(
                    &riadok,
                    x_prog,
                    zakladna(yp, st.popis),
                    st.popis,
                    zmiesaj(pozadie, t.akcent_v_texte, 230),
                );
                yp += rozstup_riadkov(st.popis);
            }
            yp += r(8.0);
        }
        // legenda dole v paneli
        let legenda =
            texty::text(j, if self.opakovanie() { "hry.robot.legenda" } else { "hry.robot.legenda_pokojne" });
        let riadky_legendy: Vec<String> = zalom(k, legenda, w_prog, st.popis).into_iter().take(4).collect();
        let y_legendy = y + vyska - riadky_legendy.len() as f32 * rozstup_riadkov(st.popis);
        let mut yl = y_legendy;
        for riadok in &riadky_legendy {
            k.text(riadok, x_prog, zakladna(yl, st.popis), st.popis, druhy);
            yl += rozstup_riadkov(st.popis);
        }
        // príkazy ako dlaždice v riadkoch; zvýraznený vykonávaný alebo ten, pri ktorom robot narazil
        let rez = st.text;
        let h_dl = rozstup_riadkov(rez) + r(8.0);
        let aktivny = match (&self.rezim, &self.sprava) {
            (Rezim::Beh { kroky, dalsi, .. }, _) => {
                dalsi.checked_sub(1).and_then(|d| kroky.get(d)).map(|&(_, i)| i)
            }
            (_, Sprava::Naraz(i, _)) => Some(*i),
            _ => None,
        };
        let (mut px, mut py) = (x_prog, yp);
        let dno = y_legendy - r(16.0);
        let mut hlbka = 0usize;
        let kurzor_v = |k: &mut Kreslic, px: f32, py: f32| {
            k.obdlznik(px - r(5.0), py, r(4.0), h_dl, r(2.0), t.zameranie);
        };
        for (idx, &p) in self.program.iter().enumerate() {
            if p == Prikaz::Koniec {
                hlbka = hlbka.saturating_sub(1);
            }
            let tx = Self::text_prikazu(p, j);
            let wd = k.sirka(&tx, rez) + r(24.0);
            if px + wd > x_prog + w_prog && px > x_prog {
                px = x_prog + r(24.0) * hlbka.min(3) as f32;
                py += h_dl + r(8.0);
            }
            if py + h_dl > dno {
                let s = "…";
                k.text(s, px, zakladna(py.min(dno - h_dl), rez), rez, druhy);
                break;
            }
            if !self.bezi() && idx == self.kurzor && faza_kola(self) {
                kurzor_v(k, px, py);
            }
            let (f_dl, f_tx) = match aktivny {
                Some(a) if a == idx && matches!(self.sprava, Sprava::Naraz(..)) => {
                    (zmiesaj(pozadie, t.chyba, 170), 0xFFFFFF)
                }
                Some(a) if a == idx => (zmiesaj(pozadie, t.akcent_v_texte, 170), 0xFFFFFF),
                _ => (zmiesaj(pozadie, 0xFFFFFF, 40), text),
            };
            k.obdlznik(px, py, wd, h_dl, r(10.0), f_dl);
            k.text(&tx, px + r(12.0), zakladna(py + r(4.0), rez), rez, f_tx);
            px += wd + r(12.0);
            if matches!(p, Prikaz::Opakuj(_)) {
                hlbka += 1;
            }
        }
        if !self.bezi() && self.kurzor == self.program.len() && faza_kola(self) && py + h_dl <= dno {
            kurzor_v(k, px, py);
        }
    }

    fn text_spravy(&self, j: Jazyk) -> String {
        match &self.sprava {
            Sprava::Ziadna => String::new(),
            Sprava::Naraz(i, _) => {
                let n = self.program[..(*i).min(self.program.len())]
                    .iter()
                    .filter(|&&p| p != Prikaz::Koniec)
                    .count()
                    + 1;
                texty::text(j, "hry.robot.naraz").replace("{n}", &n.to_string())
            }
            Sprava::Nedosiel(_) => texty::text(j, "hry.robot.nedosiel").to_string(),
            Sprava::Hviezdy(_) => texty::text(j, "hry.robot.hviezdy").to_string(),
            Sprava::Vela(n, m) => texty::text(j, "hry.robot.vela")
                .replace("{n}", &n.to_string())
                .replace("{max}", &m.to_string()),
            Sprava::Ciel { prikazov, najkratsie, body } => texty::text(j, "hry.robot.ciel")
                .replace("{n}", &prikazov.to_string())
                .replace("{min}", &najkratsie.to_string())
                .replace("{body}", &body.to_string()),
        }
    }
}

fn faza_kola(r: &Robot) -> bool {
    r.ramec.faza() == Faza::Kolo
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};

    fn st() -> StupnicaTv {
        StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne))
    }

    #[test]
    fn zapis_programu_a_rozvinutie() {
        let p = citaj_program("K3(LKPK)");
        assert_eq!(p.len(), 7);
        assert_eq!(pocet_prikazov(&p), 6);
        assert_eq!(rozvin(&p).len(), 13);
        // opakovanie v opakovaní a indexy príkazov
        let p = citaj_program("2(3(K)P)");
        let r = rozvin(&p);
        assert_eq!(r.len(), 8);
        assert_eq!(r[0], (Prikaz::Krok, 2));
        assert_eq!(r[3], (Prikaz::Vpravo, 4));
        // chýbajúci koniec = do konca programu, koniec navyše sa preskočí
        assert_eq!(rozvin(&citaj_program("3(KP")).len(), 6);
        assert_eq!(rozvin(&citaj_program("K)K")).len(), 2);
        // strop krokov
        assert_eq!(rozvin(&citaj_program("9(9(9(9(K))))")).len(), NAJVIAC_KROKOV);
    }

    #[test]
    fn kazda_uroven_ma_overene_riesenie() {
        for p in Profil::VSETKY {
            for (i, u) in urovne(p).iter().enumerate() {
                let s = Svet::z_mapy(u.mapa);
                assert!(
                    u.mapa.iter().all(|r| r.chars().count() == s.sirka),
                    "{p:?} {i}: riadky rovnako dlhé"
                );
                let riesenie = citaj_program(u.riesenie);
                assert_eq!(
                    spusti_cely(&s, &riesenie).0,
                    Some(Krok::Ciel),
                    "{p:?} {i}: riešenie dôjde do cieľa"
                );
                if let Some(m) = u.najviac {
                    assert!(pocet_prikazov(&riesenie) <= m, "{p:?} {i}: riešenie v limite");
                }
                if let Some(ch) = u.s_chybou {
                    assert_ne!(
                        spusti_cely(&s, &citaj_program(ch)).0,
                        Some(Krok::Ciel),
                        "{p:?} {i}: program má chybu"
                    );
                }
                if p == Profil::PokojneTempo {
                    assert!(
                        !riesenie.iter().any(|x| matches!(x, Prikaz::Opakuj(_))),
                        "Pokojné tempo bez opakovania"
                    );
                }
                // prázdny program nedôjde
                assert_eq!(spusti_cely(&s, &[]).0, None);
            }
        }
    }

    #[test]
    fn naraz_hviezdy_a_ciel() {
        let s = Svet::z_mapy(&[">.*C", "#..."]);
        assert_eq!(spusti_cely(&s, &citaj_program("KKK")).0, Some(Krok::Ciel));
        assert_eq!(
            spusti_cely(&s, &citaj_program("KKKK")).0,
            Some(Krok::Ciel),
            "zvyšok sa po cieli nevykoná"
        );
        assert_eq!(spusti_cely(&s, &citaj_program("PK")).0, Some(Krok::Naraz), "stena");
        assert_eq!(spusti_cely(&s, &citaj_program("LK")).0, Some(Krok::Naraz), "okraj");
        // bez hviezdy cieľ nestačí
        let s = Svet::z_mapy(&[">.C", ".*."]);
        let (v, _, st) = spusti_cely(&s, &citaj_program("KK"));
        assert_eq!(v, None);
        assert_eq!((st.r, st.c), s.ciel);
        assert_eq!(spusti_cely(&s, &citaj_program("PKLKKLK")).0, Some(Krok::Ciel));
        assert_eq!(spusti_cely(&s, &citaj_program("PKLKK")).0, None, "hviezda zobratá, cieľ nie");
        assert_eq!(spusti_cely(&s, &citaj_program("PKLKLKPK")).0, Some(Krok::Ciel));
    }

    /// Napíše program klávesmi ako hráč (zápis úrovne).
    fn napis(h: &mut Robot, t: &str) {
        for c in t.chars() {
            let k = match c {
                'K' => Kluc::Hore,
                'L' => Kluc::Vlavo,
                'P' => Kluc::Vpravo,
                ')' => Kluc::Dole,
                '2'..='9' => Kluc::Cislica(c as u8 - b'0'),
                _ => continue,
            };
            h.kluc(k, Jazyk::Sk);
        }
    }

    fn dobehni(h: &mut Robot) {
        for _ in 0..500 {
            if !h.bezi() {
                break;
            }
            h.tik(700);
        }
    }

    #[test]
    fn hra_klavesmi_od_uvodu_po_vysledok() {
        let mut h = Robot::nova(st(), Profil::Zaklad);
        assert!(!h.potrebuje_tiky());
        h.kluc(Kluc::Ok, Jazyk::Sk);
        assert_eq!(h.faza(), Faza::Kolo);
        assert!(!h.potrebuje_tiky(), "pri úprave bez tikov");
        // zlý program: náraz do steny pri 2. príkaze, program ostane na opravu
        napis(&mut h, "PKK");
        h.kluc(Kluc::Ok, Jazyk::Sk);
        assert!(h.bezi() && h.potrebuje_tiky());
        dobehni(&mut h);
        assert!(matches!(h.sprava, Sprava::Naraz(1, _)), "{:?}", h.sprava);
        assert!(h.text_spravy(Jazyk::Sk).contains("2. príkaz"), "{}", h.text_spravy(Jazyk::Sk));
        assert_eq!(h.program().len(), 3);
        // oprava: zmaž (0 aj Zmaž) a opakovanie
        h.kluc(Kluc::Zmaz, Jazyk::Sk);
        for _ in 0..2 {
            h.kluc(Kluc::Cislica(0), Jazyk::Sk);
        }
        assert!(h.program().is_empty());
        napis(&mut h, "8(K)");
        assert_eq!(h.program(), [Prikaz::Opakuj(8), Prikaz::Krok, Prikaz::Koniec]);
        h.kluc(Kluc::Ok, Jazyk::Sk);
        // OK počas behu = ďalší krok hneď
        for _ in 0..8 {
            h.kluc(Kluc::Ok, Jazyk::Sk);
        }
        assert_eq!(h.faza(), Faza::Vyhodnotenie);
        // 2. pokus: 100 − 20 + 50 za najkratší program
        assert_eq!(h.skore().body, 130);
        h.kluc(Kluc::Ok, Jazyk::Sk);
        assert_eq!(h.pozicia().0, 1);
        // zvyšné úrovne riešeniami
        while h.faza() != Faza::Vysledok {
            let u = h.uroven().riesenie;
            napis(&mut h, u);
            h.kluc(Kluc::Ok, Jazyk::Sk);
            dobehni(&mut h);
            assert_eq!(h.faza(), Faza::Vyhodnotenie, "úroveň {}", h.pozicia().0);
            h.kluc(Kluc::Ok, Jazyk::Sk);
        }
        assert_eq!(h.skore().spravne, UROVNE_ZAKLAD.len() as u32);
        assert_eq!(h.skore().hviezdicky(), 3);
        h.kluc(Kluc::Ok, Jazyk::Sk);
        assert_eq!((h.faza(), h.pozicia().0, h.skore().body), (Faza::Kolo, 0, 0), "znova");
    }

    #[test]
    fn kurzor_vkladanie_limit_a_preskocenie() {
        let mut h = Robot::nova(st(), Profil::Pokrocile);
        h.kluc(Kluc::Ok, Jazyk::Sk);
        h.kluc(Kluc::Ok, Jazyk::Sk);
        assert!(!h.bezi() && h.pokusy == 0, "prázdny program sa nespustí");
        napis(&mut h, "KK");
        h.kluc(Kluc::StranaDole, Jazyk::Sk);
        h.kluc(Kluc::Vpravo, Jazyk::Sk);
        assert_eq!(h.program(), [Prikaz::Krok, Prikaz::Vpravo, Prikaz::Krok], "vloženie pred kurzor");
        h.kluc(Kluc::StranaHore, Jazyk::Sk);
        h.kluc(Kluc::Dole, Jazyk::Sk);
        assert_eq!(h.program().len(), 3, "dole mimo opakovania nič");
        // nad limit (7) sa program nespustí
        napis(&mut h, "KKKKK");
        h.kluc(Kluc::Ok, Jazyk::Sk);
        assert!(!h.bezi());
        assert!(matches!(h.sprava, Sprava::Vela(8, 7)));
        // Ponuka preskočí úroveň bez bodov
        h.kluc(Kluc::Ponuka, Jazyk::Sk);
        assert_eq!((h.pozicia().0, h.skore().nespravne, h.skore().body), (1, 1, 0));
        assert!(h.program().is_empty());
    }

    #[test]
    fn expert_dostane_program_s_chybou_pokojne_bez_opakovania() {
        let mut h = Robot::nova(st(), Profil::Expert);
        assert_eq!(h.program(), citaj_program(UROVNE_EXPERT[0].s_chybou.unwrap()));
        h.kluc(Kluc::Ok, Jazyk::Sk);
        h.kluc(Kluc::Ok, Jazyk::Sk);
        dobehni(&mut h);
        assert!(matches!(h.sprava, Sprava::Naraz(..)));
        let mut p = Robot::nova(st(), Profil::PokojneTempo);
        p.kluc(Kluc::Ok, Jazyk::Sk);
        p.kluc(Kluc::Cislica(3), Jazyk::Sk);
        assert!(p.program().is_empty(), "Pokojné tempo bez opakovania");
        napis(&mut p, "KKKK");
        p.kluc(Kluc::Ok, Jazyk::Sk);
        assert!(p.potrebuje_tiky());
        p.tik(600);
        assert!(p.bezi(), "Pokojné tempo – krok po 0,9 s");
        dobehni(&mut p);
        assert_eq!(p.faza(), Faza::Vyhodnotenie);
        assert_eq!(p.skore().body, 100);
    }

    #[test]
    fn pauza_zastavi_beh() {
        let mut h = Robot::nova(st(), Profil::Zaklad);
        h.kluc(Kluc::Ok, Jazyk::Sk);
        napis(&mut h, "8(K)");
        h.kluc(Kluc::Ok, Jazyk::Sk);
        h.kluc(Kluc::Spat, Jazyk::Sk);
        assert!(!h.potrebuje_tiky());
        h.kluc(Kluc::Ok, Jazyk::Sk);
        assert!(h.potrebuje_tiky());
        assert!(h.kluc(Kluc::Domov, Jazyk::Sk).odchod);
    }

    #[test]
    fn kreslenie_vsetkych_faz_profilov_a_jazykov() {
        let tema = &orchidea_vzhlad::tema::NOC;
        for j in [Jazyk::Sk, Jazyk::Cs, Jazyk::En] {
            let v = Vzhlad { tema, pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne, jazyk: j };
            for p in Profil::VSETKY {
                let mut h = Robot::nova(st(), p);
                h.kresli(&v, 0.5);
                h.kluc(Kluc::Ok, j);
                napis(&mut h, "KK3(KPK)L");
                h.kresli(&v, 0.5);
                h.kluc(Kluc::Ok, j);
                h.kresli(&v, 0.5);
                dobehni(&mut h);
                let k = h.kresli(&v, 0.5);
                assert_eq!(k.p.sirka, (st().sirka_plochy * 0.5).round() as usize);
            }
        }
    }
}

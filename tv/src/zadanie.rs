//! Zadanie textu ovládačom: pole s textom a klávesnica na obrazovke – stačí ovládač so šípkami a OK. Hostiteľ môže
//! posielať aj znaky priamo (`Kluc::Znak` z USB klávesnice), **H437:** číslice ovládača (`Kluc::Cislica` – písanie ako na
//! telefóne, `crate::pisanie::T9`, v hľadaní voliteľne prediktívne)
//! a `Kluc::Zmaz`. Používa ho zadanie adresy servera médií S3 aj pridanie zdroja IPTV.
//!
//! Dve klávesnice (**H437:** spoločná klávesnica `crate::pisanie` – dookola na okrajoch, ▲ ▼ drží stĺpec):
//! **adresa** (číslice, malé písmená, `: . / -`, „http://“, „https://“) a **text** (QWERTZ/QWERTY alebo abecedná,
//! ⇧ veľké písmená, „áč“ diakritika, „?123“ znaky, 🌐 rozloženie, medzera – pre mená, hľadanie a heslá). **Skryté pole** (heslo) ukáže body a len naposledy napísaný znak
//! (do ďalšieho stlačenia – bez časovača, chladný systém).
//!
//! **Text poľa sa nikde nezapisuje do záznamu:** `Debug` ho nevypíše.

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::pisanie::{
    self, Druh, Klavesa, Okraje, Predikcia, Rad, Shift, Slovnik, Strana, T9, Zameranie, ZnakT9,
};
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{Rez, StupnicaTv};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};
use std::fmt;

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Najdlhší text (znaky).
pub const NAJDLHSIA: usize = 200;

/// Klávesnica na obrazovke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhKlavesnice {
    /// adresa: číslice, malé písmená, `: . / -`, „http://“, „https://“
    Adresa,
    /// text: malé a veľké písmená, znaky, medzera
    Text,
}

/// Čo pole znamená (texty sú kľúče katalógu `texty`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pole {
    pub nadpis: &'static str,
    /// návod pod nadpisom (pri veľkom písme sa vynechá)
    pub navod: Option<&'static str>,
    /// nápoveda v prázdnom poli
    pub napoveda: Option<&'static str>,
    pub klavesnica: DruhKlavesnice,
    /// heslo – ukážu sa body
    pub skryte: bool,
    /// prázdne pole sa nedá potvrdiť
    pub povinne: bool,
    /// **H455 (posudok Fable 25. 12. – regresia T9 H437):** pole údajov (adresa, meno, heslo, kľúč) – číslica
    /// ovládača píše najprv číslicu (znaky ako pri adrese); T9 písmená prvé ostávajú pre hľadanie a voľný text
    pub udaje: bool,
    /// popis klávesu potvrdenia (Hotovo, Ďalej, Uložiť)
    pub potvrdit: &'static str,
    /// riadok pod klávesnicou (Späť – zrušiť, Späť – predchádzajúci krok)
    pub spat: &'static str,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UdalostZadania {
    Kluc(Kluc),
    /// hostiteľ text neprijal – ukáže sa hlásenie (kľúč textu), text ostane na úpravu
    Chyba(&'static str),
}

/// Odozva zadania.
#[derive(Clone, PartialEq)]
pub enum OdozvaZadania {
    Nic,
    Prekresli(Obdlznik),
    /// potvrdený text (adresa bez medzier na krajoch, ostatné presne)
    Hotovo(String),
    /// Späť – zrušiť alebo krok späť (rozhodne volajúci)
    Spat,
}

impl fmt::Debug for OdozvaZadania {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OdozvaZadania::Nic => write!(f, "Nic"),
            OdozvaZadania::Prekresli(o) => write!(f, "Prekresli({o:?})"),
            OdozvaZadania::Hotovo(_) => write!(f, "Hotovo(…)"),
            OdozvaZadania::Spat => write!(f, "Spat"),
        }
    }
}

impl Pole {
    /// **H455:** znaky číslic ovládača – v poli adresy, v skrytom poli (heslo) a v poli údajov najprv číslica
    /// ([`Druh::Adresa`]: „2abc“), inak T9 písmená prvé (hľadanie, voľný text).
    pub fn druh_cislic(&self) -> Druh {
        if self.skryte || self.udaje { Druh::Adresa } else { self.klavesnica.druh_pisania() }
    }
}

impl DruhKlavesnice {
    /// **H437:** druh spoločnej klávesnice (`crate::pisanie`).
    pub fn druh_pisania(self) -> Druh {
        match self {
            DruhKlavesnice::Adresa => Druh::Adresa,
            DruhKlavesnice::Text => Druh::Text,
        }
    }
}

/// Rady klávesnice – **H437:** spoločná klávesnica `crate::pisanie` (rad má 10 stĺpcov, šírky klávesov sú na
/// všetkých stranách rovnaké, aby zameranie pri zmene strany ostalo na mieste). Text: číslice, QWERTZ/QWERTY
/// podľa rozloženia klávesnice alebo abecedná (voľba Nastavení), „áč“ a ⌫ v treťom rade písmen, dole ?123, ⇧, 🌐,
/// medzerník a potvrdenie. Adresa ostáva QWERTY (adresy sú latinkou bez diakritiky, rad „http://“).
fn rady(druh: DruhKlavesnice, strana: Strana, velke: bool) -> Vec<Rad> {
    pisanie::rady(druh.druh_pisania(), strana, velke, pisanie::usporiadanie(Jazyk::default()))
}

/// Rozloženie (závisí len od stupnice, nie od jazyka ani od klávesnice – obe majú 5 radov po 10 jednotiek).
#[derive(Debug, Clone, PartialEq)]
struct Rozlozenie {
    panel: Obdlznik,
    p: f32,
    nadpis: f32,
    /// účarie prvého riadku návodu (návod sa pri veľkom písme vynechá)
    navod: Option<f32>,
    pole: Obdlznik,
    chyba: f32,
    klavesnica: Obdlznik,
    jednotka: f32,
    medzera: f32,
    klaves_h: f32,
    /// účarie riadku „Späť – zrušiť“ (pri veľkom písme sa vynechá)
    spat: Option<f32>,
}

fn rozloz(st: &StupnicaTv) -> Rozlozenie {
    let r = |b: f32| st.rozmer(b);
    let (u, g) = (r(76.0), r(12.0));
    let sirka = 10.0 * u + 9.0 * g;
    let p = r(40.0).min(56.0);
    let dostupne = H - 2.0 * st.okraj_y();
    let navod_h = st.text.velkost + rozstup_riadkov(st.text) - orchidea_pismo::DOLE * st.text.velkost;
    let pole_h = st.text.velkost + r(40.0);
    let chyba_h = rozstup_riadkov(st.text);
    let spat_h = r(24.0) + st.popis.velkost;
    let pevne = |navod: bool, spat: bool| {
        p + st.nadpis.velkost
            + if navod { r(24.0) + navod_h } else { 0.0 }
            + r(28.0)
            + pole_h
            + r(12.0)
            + chyba_h
            + r(16.0)
            + if spat { spat_h } else { 0.0 }
            + p
    };
    let klavesnica = |kh: f32| 5.0 * kh + 4.0 * g;
    let mut kh = r(72.0);
    let (navod, spat) = if pevne(true, true) + klavesnica(kh) <= dostupne {
        (true, true)
    } else if pevne(false, true) + klavesnica(kh) <= dostupne {
        (false, true)
    } else {
        (false, false)
    };
    let volne = dostupne - pevne(navod, spat);
    kh = kh.min((volne - 4.0 * g) / 5.0).max(st.text.velkost + r(12.0));
    let h = pevne(navod, spat) + klavesnica(kh);
    let w = sirka + 2.0 * p;
    let panel = Obdlznik::novy((W - w) / 2.0, ((H - h) / 2.0).max(st.okraj_y()), w, h);
    let x = panel.x + p;
    let nadpis = panel.y + p + st.nadpis.velkost;
    let mut y = nadpis;
    let navod_z = navod.then(|| {
        let z = y - orchidea_pismo::DOLE * st.nadpis.velkost
            + r(24.0)
            + (orchidea_pismo::HORE - 1.0) * st.text.velkost
            + st.text.velkost;
        y = z + rozstup_riadkov(st.text);
        z
    });
    let pole_y = y - orchidea_pismo::DOLE * if navod { st.text.velkost } else { st.nadpis.velkost } + r(28.0);
    let pole = Obdlznik::novy(x, pole_y, sirka, pole_h);
    let chyba = pole.y + pole.h + r(12.0) + (orchidea_pismo::HORE - 1.0) * st.text.velkost + st.text.velkost;
    let kl_y = pole.y + pole.h + r(12.0) + chyba_h + r(16.0);
    let klavesnica = Obdlznik::novy(x, kl_y, sirka, klavesnica(kh));
    let spat = spat.then(|| klavesnica.y + klavesnica.h + r(24.0) + st.popis.velkost);
    Rozlozenie {
        panel,
        p,
        nadpis,
        navod: navod_z,
        pole,
        chyba,
        klavesnica,
        jednotka: u,
        medzera: g,
        klaves_h: kh,
        spat,
    }
}

/// **H437:** stav písania číslicami poľa.
#[derive(Clone, Default)]
struct PisanieCislicami {
    /// viacnásobné stlačenie (2 = a b c á ä č 2 …)
    t9: T9,
    /// T9: znak čakajúcej číslice bol veľký (ďalšie stlačenie ho nahradí tiež veľkým)
    t9_velke: bool,
    /// prediktívne písanie (hľadanie staníc a filmov) – slovník mien a rozpísané slovo
    slovnik: Option<std::sync::Arc<Slovnik>>,
    predikcia: Predikcia,
}

/// Zadanie jedného textu (pole a klávesnica).
#[derive(Clone)]
pub struct ZadanieTextu {
    stupnica: StupnicaTv,
    pole_def: Pole,
    /// rozloženie (v krabici – H437: obrazovky s poľom ostanú malé)
    roz: Box<Rozlozenie>,
    text: String,
    /// kľúč hlásenia chyby
    chyba: Option<&'static str>,
    /// zameraný kláves (rad, stĺpec, cieľový stĺpec – H437 drží ho ▲ ▼)
    zameranie: Zameranie,
    strana: Strana,
    /// **H437:** ⇧ veľké písmená (raz / stále)
    shift: Shift,
    /// **H437:** písanie číslicami ovládača (viacnásobné stlačenie, prediktívne) – v krabici, aby obrazovky s poľom
    /// ostali malé
    cislice: Box<PisanieCislicami>,
    /// **H437:** posledný kláves bola číslica – pri poli je pás jej znakov (do ďalšieho klávesu, bez časovača)
    ukaz_t9: bool,
    /// **H437:** okraje klávesnice, ktoré vedú dookola (predvolene všetky; vľavo od poľa môže byť menu – H70)
    okraje: Okraje,
    /// skryté pole: posledný znak je vidno do ďalšieho stlačenia
    posledny_viditelny: bool,
    /// „krok N z M“ vpravo od nadpisu
    krok: Option<(u8, u8)>,
    /// H68: najviac znakov (predvolene [`NAJDLHSIA`]; kľúč TMDB a token služby sú dlhšie)
    najdlhsia: usize,
}

impl fmt::Debug for ZadanieTextu {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ZadanieTextu")
            .field("pole", &self.pole_def.nadpis)
            .field("znakov", &self.text.chars().count())
            .field("chyba", &self.chyba)
            .field("zameranie", &self.zameranie)
            .finish()
    }
}

impl ZadanieTextu {
    /// Nové zadanie; `povodny` = text na úpravu (inak prázdne pole). Zameraný je kláves „1“ (adresa), pri texte
    /// prvé písmeno (H437 – písmená sú bližšie).
    pub fn nove(st: StupnicaTv, pole: Pole, povodny: Option<&str>) -> ZadanieTextu {
        let text: String = povodny
            .unwrap_or_default()
            .chars()
            .filter(|&c| povolene(pole.klavesnica, c))
            .take(NAJDLHSIA)
            .collect();
        ZadanieTextu {
            stupnica: st,
            pole_def: pole,
            roz: Box::new(rozloz(&st)),
            text,
            chyba: None,
            zameranie: Zameranie::na(usize::from(pole.klavesnica == DruhKlavesnice::Text), 0),
            strana: Strana::Pismena,
            shift: Shift::Nie,
            cislice: Box::default(),
            ukaz_t9: false,
            okraje: Okraje::VSETKY,
            posledny_viditelny: false,
            krok: None,
            najdlhsia: NAJDLHSIA,
        }
    }

    /// H68: dlhšie pole (kľúč TMDB, token služby – najviac `n` znakov); text na úpravu sa skráti na `n`.
    pub fn s_najdlhsou(mut self, n: usize) -> ZadanieTextu {
        self.najdlhsia = n.max(1);
        self.text = self.text.chars().take(self.najdlhsia).collect();
        self
    }

    /// **H437:** slovník mien (stanice, filmy) – pri voľbe „Písanie číslicami: prediktívne“ píšu číslice ovládača
    /// jedným stlačením na písmeno podľa neho (lokálne, nič nejde von).
    pub fn so_slovnikom(mut self, s: std::sync::Arc<Slovnik>) -> ZadanieTextu {
        self.cislice.slovnik = Some(s).filter(|s| !s.je_prazdny());
        self
    }

    /// **H437 + H70:** ◀ na ľavom okraji klávesnice nejde dookola, ale vráti `Nic` – obrazovka s ľavým menu (Živá
    /// TV, filmy IPTV) tak hľadanie zavrie a zameria menu (vlastník 7. 12.); ostatné okraje ostávajú dookola.
    pub fn s_vychodom_vlavo(mut self) -> ZadanieTextu {
        self.okraje.vlavo = false;
        self
    }

    /// Píšu číslice prediktívne (voľba a slovník)?
    pub fn prediktivne(&self) -> bool {
        self.cislice.slovnik.is_some()
            && pisanie::prediktivne()
            && self.pole_def.klavesnica == DruhKlavesnice::Text
            && self.pole_def.druh_cislic() != Druh::Adresa
    }

    /// Ukáže „N / M“ vpravo od nadpisu (keď sa zmestí).
    pub fn s_krokom(mut self, n: u8, z: u8) -> ZadanieTextu {
        self.krok = Some((n, z));
        self
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    pub fn pole(&self) -> &Pole {
        &self.pole_def
    }

    /// Počet znakov v poli (text sám sa navonok neukazuje okrem obrazovky a odozvy Hotovo).
    pub fn dlzka(&self) -> usize {
        self.text.chars().count()
    }

    pub fn ukazuje_chybu(&self) -> bool {
        self.chyba.is_some()
    }

    /// Text poľa (len pre obrazovky balíka – navonok ide len cez odozvu Hotovo).
    pub(crate) fn hodnota(&self) -> &str {
        &self.text
    }

    /// Sú na klávesnici veľké písmená (⇧ raz alebo stále)?
    pub fn velke_pismena(&self) -> bool {
        self.shift.velke()
    }

    /// Je na klávesnici strana diakritiky („áč“)?
    pub fn strana_diakritiky(&self) -> bool {
        self.strana == Strana::Diakritika
    }

    /// Je na klávesnici strana znakov?
    pub fn strana_znakov(&self) -> bool {
        self.strana == Strana::Znaky
    }

    /// Text, ako je v poli na obrazovke (skryté pole: body a posledný znak).
    pub fn zobrazeny_text(&self) -> String {
        if !self.pole_def.skryte {
            return self.text.clone();
        }
        let n = self.text.chars().count();
        let mut s: String = "•".repeat(n.saturating_sub(usize::from(self.posledny_viditelny)));
        if self.posledny_viditelny
            && let Some(c) = self.text.chars().last()
        {
            s.push(c);
        }
        s
    }

    fn rady(&self) -> Vec<Rad> {
        // H420: zvolené rozloženie klávesnice (hostiteľ ho nastaví pri štarte – jazyk je len náhradný)
        rady(self.pole_def.klavesnica, self.strana, self.shift.velke())
    }

    /// Obdĺžnik klávesu `(rad, poradie)` na obrazovke.
    pub fn klaves(&self, rad: usize, i: usize) -> Option<Obdlznik> {
        self.klaves_v(&self.rady(), rad, i)
    }

    /// Obdĺžnik klávesu `(rad, poradie)` v radoch `rady` (H458: rady sa pri kreslení tvoria raz, nie pri každom klávese).
    fn klaves_v(&self, rady: &[Rad], rad: usize, i: usize) -> Option<Obdlznik> {
        let (od, s) = pisanie::stlpce_klavesu(rady.get(rad)?, i)?;
        let ro = &self.roz;
        let s = s as f32;
        let x = ro.klavesnica.x + od as f32 * (ro.jednotka + ro.medzera);
        let y = ro.klavesnica.y + rad as f32 * (ro.klaves_h + ro.medzera);
        Some(Obdlznik::novy(x, y, s * ro.jednotka + (s - 1.0) * ro.medzera, ro.klaves_h))
    }

    /// Zameraný kláves (rad, poradie).
    pub fn zameranie(&self) -> (usize, usize) {
        (self.zameranie.rad, self.zameranie.poradie(&self.rady()))
    }

    /// Popis zameraného klávesu (skúšky: znak, „áč“, „?123“ …).
    pub fn zamerany_klaves(&self) -> Option<Klavesa> {
        let rady = self.rady();
        let (r, i) = self.zameranie();
        rady.get(r)?.get(i).map(|k| k.0)
    }

    /// Počet klávesov v radoch (na práve ukázanej strane).
    pub fn pocty_klaves(&self) -> Vec<usize> {
        self.rady().iter().map(|r| r.len()).collect()
    }

    fn oblast_pola(&self) -> Obdlznik {
        let ro = &self.roz;
        let d = 16.0;
        Obdlznik::novy(
            ro.pole.x - d,
            ro.pole.y - d,
            ro.pole.w + 2.0 * d,
            ro.chyba + 24.0 - ro.pole.y + 2.0 * d,
        )
    }

    fn oblast_klavesu(&self, z: Zameranie) -> Obdlznik {
        let o = self.klaves(z.rad, z.poradie(&self.rady())).unwrap_or(self.roz.klavesnica);
        let d = 16.0;
        Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, o.h + 2.0 * d)
    }

    fn oblast_klavesnice(&self) -> Obdlznik {
        let o = self.roz.klavesnica;
        let d = 16.0;
        Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, o.h + 2.0 * d)
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostZadania) -> OdozvaZadania {
        match u {
            UdalostZadania::Chyba(kl) => {
                if self.chyba == Some(kl) {
                    return OdozvaZadania::Nic;
                }
                self.chyba = Some(kl);
                OdozvaZadania::Prekresli(self.oblast_pola())
            }
            UdalostZadania::Kluc(k) => {
                // skrytý posledný znak sa skryje pri ďalšom stlačení; H437: aj pás znakov číslice
                let skry = self.posledny_viditelny || self.ukaz_t9;
                self.posledny_viditelny = false;
                self.ukaz_t9 = false;
                if !matches!(k, Kluc::Cislica(_)) {
                    self.cislice.t9.zabudni();
                    self.cislice.predikcia.koniec();
                }
                let o = self.kluc(k);
                // H70: ◀ na ľavom okraji ostáva Nic – obrazovka s ľavým menu podľa toho zavrie hľadanie
                let do_menu = o == OdozvaZadania::Nic && k == Kluc::Vlavo && !self.okraje.vlavo;
                if skry && !do_menu { spoj(o, OdozvaZadania::Prekresli(self.oblast_pola())) } else { o }
            }
        }
    }

    /// Zmena textu: prekreslí sa pole (a riadok chyby, ktorý sa zmaže).
    fn zmen(&mut self, f: impl FnOnce(&mut String) -> bool) -> OdozvaZadania {
        if !f(&mut self.text) {
            return OdozvaZadania::Nic;
        }
        self.chyba = None;
        OdozvaZadania::Prekresli(self.oblast_pola())
    }

    fn pridaj(&mut self, s: &str) -> OdozvaZadania {
        let druh = self.pole_def.klavesnica;
        let najdlhsia = self.najdlhsia;
        let o = self.zmen(|t| {
            let pred = t.chars().count();
            t.extend(s.chars().filter(|&c| povolene(druh, c)).take(najdlhsia.saturating_sub(pred)));
            t.chars().count() != pred
        });
        if o != OdozvaZadania::Nic && self.pole_def.skryte {
            self.posledny_viditelny = true;
        }
        o
    }

    fn zmaz(&mut self) -> OdozvaZadania {
        self.zmen(|t| t.pop().is_some())
    }

    /// **H437:** zmaže `n` posledných znakov a pridá `s` (T9: nahradenie znaku, prediktívne slovo).
    fn nahrad(&mut self, n: usize, s: &str) -> OdozvaZadania {
        let druh = self.pole_def.klavesnica;
        let najdlhsia = self.najdlhsia;
        let o = self.zmen(|t| {
            let pred = t.clone();
            for _ in 0..n {
                t.pop();
            }
            let dlzka = t.chars().count();
            t.extend(s.chars().filter(|&c| povolene(druh, c)).take(najdlhsia.saturating_sub(dlzka)));
            *t != pred
        });
        if o != OdozvaZadania::Nic && self.pole_def.skryte {
            self.posledny_viditelny = true;
        }
        o
    }

    /// Prekreslí celú klávesnicu (strana, ⇧, rozloženie).
    fn prekresli_klavesnicu(&self) -> OdozvaZadania {
        OdozvaZadania::Prekresli(self.oblast_klavesnice())
    }

    /// **H437:** číslica ovládača – prediktívne (slovník) alebo viacnásobné stlačenie; pri poli pás znakov.
    fn cislica(&mut self, d: u8) -> OdozvaZadania {
        self.ukaz_t9 = true;
        let pole = OdozvaZadania::Prekresli(self.oblast_pola());
        if self.prediktivne()
            && let Some(s) = self.cislice.slovnik.clone()
        {
            let uprava = match d {
                2..=9 => {
                    let slovo: String = self
                        .text
                        .rsplit(' ')
                        .next()
                        .filter(|_| self.cislice.predikcia.pise_slovo())
                        .unwrap_or_default()
                        .to_string();
                    self.cislice.predikcia.cislica(d, &s, Some(&slovo))
                }
                1 => self.cislice.predikcia.dalsi(&s),
                _ => None,
            };
            if let Some(u) = uprava {
                self.cislice.t9.zabudni();
                let o = self.nahrad(u.zmaz, &u.vloz);
                return spoj(o, pole);
            }
            self.cislice.predikcia.koniec();
        }
        let druh = self.pole_def.druh_cislic();
        let r = crate::klavesnica::rozlozenie(Jazyk::default());
        let znaky = pisanie::znaky_cislice(d, druh, r);
        let o = match self.cislice.t9.stlac(d, znaky, std::time::Instant::now()) {
            Some(ZnakT9::Pridaj(c)) => {
                self.cislice.t9_velke = self.shift.velke() && c.is_alphabetic();
                let c = if self.cislice.t9_velke { c.to_uppercase().next().unwrap_or(c) } else { c };
                let o = self.pridaj(&c.to_string());
                if c.is_alphabetic() && self.shift != self.shift.po_pismene() {
                    self.shift = self.shift.po_pismene();
                    spoj(o, self.prekresli_klavesnicu())
                } else {
                    o
                }
            }
            Some(ZnakT9::Nahrad(c)) => {
                let c = if self.cislice.t9_velke { c.to_uppercase().next().unwrap_or(c) } else { c };
                self.nahrad(1, &c.to_string())
            }
            None => OdozvaZadania::Nic,
        };
        spoj(o, pole)
    }

    fn presun(&mut self, nove: Zameranie) -> OdozvaZadania {
        let stara = self.oblast_klavesu(self.zameranie);
        self.zameranie = nove;
        OdozvaZadania::Prekresli(stara.spoj(&self.oblast_klavesu(nove)))
    }

    fn hotovo(&self) -> OdozvaZadania {
        let t =
            if self.pole_def.klavesnica == DruhKlavesnice::Adresa { self.text.trim() } else { &self.text };
        // H190 D3: povinné pole len z medzier sa nepotvrdí (meno zoznamu)
        if t.trim().is_empty() && self.pole_def.povinne {
            OdozvaZadania::Nic
        } else {
            OdozvaZadania::Hotovo(t.to_string())
        }
    }

    fn kluc(&mut self, k: Kluc) -> OdozvaZadania {
        let rady = self.rady();
        let z = self.zameranie;
        if let Some(smer) = pisanie::Smer::z_klucu(k) {
            // H437: dookola na všetkých okrajoch, ▲ ▼ drží stĺpec
            return match pisanie::pohyb(&rady, z, smer, self.okraje) {
                Some(n) if n != z => self.presun(n),
                Some(n) => {
                    self.zameranie = n;
                    OdozvaZadania::Nic
                }
                None => OdozvaZadania::Nic,
            };
        }
        let kl =
            rady.get(z.rad).and_then(|r| pisanie::klaves_v_stlpci(r, z.stlpec)).map(|x| rady[z.rad][x.0].0);
        match k {
            // H420: ľavý Alt + Shift na USB klávesnici – textová klávesnica prekreslí QWERTZ/QWERTY
            Kluc::Rozlozenie if self.pole_def.klavesnica == DruhKlavesnice::Text => {
                self.prekresli_klavesnicu()
            }
            // H437: Home / End – prvý kláves, potvrdenie
            Kluc::Zaciatok => self.presun(Zameranie::na(0, 0)),
            Kluc::Koniec => match pisanie::najdi(&rady, Klavesa::Potvrd) {
                Some(n) => self.presun(n),
                None => OdozvaZadania::Nic,
            },
            Kluc::Ok => match kl {
                Some(Klavesa::Znak(c)) => {
                    let o = self.pridaj(&c.to_string());
                    // ⇧ raz platí na jedno písmeno
                    if c.is_alphabetic() && self.shift != self.shift.po_pismene() {
                        self.shift = self.shift.po_pismene();
                        return spoj(o, self.prekresli_klavesnicu());
                    }
                    o
                }
                Some(Klavesa::Vloz(s)) => self.pridaj(s),
                Some(Klavesa::Medzera) => self.pridaj(" "),
                Some(Klavesa::Zmaz) => self.zmaz(),
                Some(Klavesa::Potvrd) => self.hotovo(),
                Some(Klavesa::Velke) => {
                    self.shift = self.shift.dalsi();
                    self.prekresli_klavesnicu()
                }
                // H420: 🌐 – ďalšie povolené rozloženie (spoločné s USB klávesnicou)
                Some(Klavesa::Rozlozenie) => {
                    crate::klavesnica::dalsie_rozlozenie(Jazyk::default());
                    self.prekresli_klavesnicu()
                }
                Some(Klavesa::Strana(s)) => {
                    // zameranie ostane (šírky klávesov sú na každej strane rovnaké)
                    self.strana = s;
                    self.prekresli_klavesnicu()
                }
                Some(Klavesa::KurzorVlavo | Klavesa::KurzorVpravo) | None => OdozvaZadania::Nic,
            },
            Kluc::Znak(c) => {
                // písanie z klávesnice: zameranie skočí na potvrdenie (Enter = OK potvrdí)
                let a = self.pridaj(&c.to_string());
                if a == OdozvaZadania::Nic {
                    return a;
                }
                match pisanie::najdi(&rady, Klavesa::Potvrd) {
                    Some(h) if h != self.zameranie => {
                        let b = self.presun(h);
                        spoj(a, b)
                    }
                    _ => a,
                }
            }
            // H437: číslice ovládača ako na telefóne (T9) – viacnásobné stlačenie, v hľadaní voliteľne prediktívne
            // (zameranie skočí na potvrdenie ako pri písaní z klávesnice – OK potom potvrdí)
            Kluc::Cislica(d) if d <= 9 => {
                let a = self.cislica(d);
                match pisanie::najdi(&rady, Klavesa::Potvrd) {
                    Some(h) if h != self.zameranie && a != OdozvaZadania::Nic => {
                        let b = self.presun(h);
                        spoj(a, b)
                    }
                    _ => a,
                }
            }
            Kluc::Zmaz => self.zmaz(),
            Kluc::Spat => OdozvaZadania::Spat,
            _ => OdozvaZadania::Nic,
        }
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let mut k = Kreslic::novy(W, H, mierka, v.tema.okolie);
        self.kresli_do(&mut k, v, None);
        k
    }

    /// Rozmer plátna obrazovky v bodoch (1920 × 1080) – kreslič pre [`Self::kresli_do`] musí mať tento rozmer.
    pub const ROZMER: (f32, f32) = (W, H);

    /// **H458:** obrazovka hľadania v obrazovke, ktorá ju ukazuje namiesto seba (Živá TV, filmy IPTV, Doplnky) –
    /// do kresliča rozmeru [`Self::ROZMER`] kreslí priamo ([`Self::kresli_do`] – len `oblast`), iný rozmer (iná
    /// šírka plochy) dostane nový kreslič ako doteraz.
    pub fn kresli_namiesto(&self, k: &mut Kreslic, v: &Vzhlad, oblast: Option<&[Obdlznik]>) {
        let (pw, ph) = ((W * k.mierka).round() as usize, (H * k.mierka).round() as usize);
        if (k.p.sirka, k.p.vyska) == (pw, ph) {
            self.kresli_do(k, v, oblast);
        } else {
            *k = self.kresli(v, k.mierka);
        }
    }

    /// **H458 (vlastník 25. 12. na 02: „v IPTV to zamŕza už počas cesty k písmenku“):** nakreslí obrazovku do
    /// kresliča `k` (rozmer [`Self::ROZMER`] v jeho mierke – plátno a pamäť znakov sa znova použijú, predtým sa pri
    /// každom klávese tvoril nový kreslič s novým písmom). `oblast` = kreslia sa len klávesy, ktoré do nej
    /// zasahujú (pozadie, panel a pole kreslí kreslič len v orezaní – `Kreslic::nastav_orez`); body vnútri oblasti
    /// sú bod po bode rovnaké ako z [`Self::kresli`].
    pub fn kresli_do(&self, k: &mut Kreslic, v: &Vzhlad, oblast: Option<&[Obdlznik]>) {
        let dnu = |o: Obdlznik| oblast.is_none_or(|x| x.iter().any(|x| x.prekryva(&o)));
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let pd = &self.pole_def;
        prvky_tv::pozadie_domova(k, t, PozadieDomova::Farebne, None, st.okraje);
        let pn = ro.panel;
        prvky_tv::panel(k, t, pn.x, pn.y, pn.w, pn.h, None, st.text);
        let x = pn.x + ro.p;
        let sirka = ro.pole.w;
        let nadpis = texty::text(j, pd.nadpis);
        k.text(nadpis, x, ro.nadpis, st.nadpis, t.text);
        if let Some((n, z)) = self.krok {
            let kr = format!("{n} / {z}");
            let wk = k.sirka(&kr, st.text);
            if k.sirka(nadpis, st.nadpis) + r(32.0) + wk <= sirka {
                k.text(&kr, x + sirka - wk, ro.nadpis, st.text, t.text_druhy);
            }
        }
        if let (Some(z), Some(navod)) = (ro.navod, pd.navod) {
            // návod: dva riadky textu, inak menším písmom; keď sa nezmestí ani tak, vynechá sa
            let navod = texty::text(j, navod);
            for rez in [st.text, st.popis] {
                let riadky = prvky_tv::zalom(k, navod, sirka, rez);
                if riadky.len() <= 2 {
                    let mut y = z;
                    for riadok in riadky {
                        k.text(&riadok, x, y, rez, t.text_druhy);
                        y += rozstup_riadkov(rez);
                    }
                    break;
                }
            }
        }
        // pole: okraj, text (pri dlhom koniec s výpustkou na začiatku), kurzor
        let po = ro.pole;
        let rp = r(12.0);
        k.obdlznik(po.x, po.y, po.w, po.h, rp, if self.chyba.is_some() { t.chyba } else { t.okraj_silny });
        k.obdlznik(po.x + 2.0, po.y + 2.0, po.w - 4.0, po.h - 4.0, rp - 2.0, t.plocha);
        let vnutri = po.w - 2.0 * r(20.0) - r(8.0);
        let z = zakladna_v_strede(po.y, po.h, st.text);
        let tx = po.x + r(20.0);
        if self.text.is_empty() {
            k.obdlznik(tx, z - st.text.velkost * 1.1, 3.0, st.text.velkost * 1.3, 0.0, t.akcent);
            if let Some(n) = pd.napoveda {
                k.text(texty::text(j, n), tx + r(10.0), z, st.text, t.text_druhy);
            }
        } else {
            let zobraz = koniec_textu(k, &self.zobrazeny_text(), vnutri, st.text);
            let w = k.sirka(&zobraz, st.text);
            k.text(&zobraz, tx, z, st.text, t.text);
            k.obdlznik(tx + w + r(4.0), z - st.text.velkost * 1.1, 3.0, st.text.velkost * 1.3, 0.0, t.akcent);
        }
        if let Some(ch) = self.chyba {
            // hlásenie v šírke poľa: textom, inak menším písmom
            let h = texty::text(j, ch);
            if let Some(rez) = [st.text, st.popis].into_iter().find(|&rz| k.sirka(h, rz) <= sirka) {
                k.text(h, x, ro.chyba, rez, t.chyba);
            }
        }
        if self.chyba.is_none() && self.ukaz_t9 {
            self.kresli_pas_t9(k, v, x, sirka);
        }
        // klávesnica (H437: spoločná kresba klávesu – ikony ⌫ ⇧ 🌐, medzerník so skratkou rozloženia)
        let rady = self.rady();
        let skratka = crate::klavesnica::rozlozenie(Jazyk::default()).skratka();
        let potvrd = texty::text(j, pd.potvrdit);
        let zamerane = (self.zameranie.rad, self.zameranie.poradie(&rady));
        for (ri, rad) in rady.iter().enumerate() {
            for (i, (kl, _)) in rad.iter().enumerate() {
                let Some(o) = self.klaves_v(&rady, ri, i) else { continue };
                // H458: kláves mimo oblasti sa nekreslí (zameraný kreslí najviac 16 bodov za svoj obdĺžnik –
                // ako oblasť jeho prekreslenia `oblast_klavesu`)
                if !dnu(Obdlznik::novy(o.x - 16.0, o.y - 16.0, o.w + 32.0, o.h + 32.0)) {
                    continue;
                }
                let vk = pisanie::VzhladKlavesu {
                    zamerany: zamerane == (ri, i),
                    potvrd: Some(potvrd),
                    skratka,
                    shift: self.shift,
                    ovladaci: pisanie::ovladaci(&rady, ri, *kl),
                };
                pisanie::kresli_klaves(k, t, st, o, *kl, vk);
            }
        }
        if let Some(z) = ro.spat {
            k.text_v_strede(texty::text(j, pd.spat), x, sirka, z, st.popis, t.text_druhy);
        }
    }
}

impl ZadanieTextu {
    /// **H437:** pod poľom (riadok hlásenia) znaky čakajúcej číslice „a b c á ä č 2“ so zvoleným v rámiku, pri
    /// prediktívnom písaní celé navrhované slovo.
    fn kresli_pas_t9(&self, k: &mut Kreslic, v: &Vzhlad, x: f32, sirka: f32) {
        let (t, st) = (v.tema, &self.stupnica);
        let r = |b: f32| st.rozmer(b);
        let y = self.roz.chyba;
        let rez = st.text;
        if let Some(n) = self.cislice.slovnik.as_deref().and_then(|s| self.cislice.predikcia.navrh(s)) {
            let txt = format!("T9: {n}");
            if k.sirka(&txt, rez) <= sirka {
                k.text(&txt, x, y, rez, t.text_druhy);
            }
            return;
        }
        let Some((d, i)) = self.cislice.t9.caka() else { return };
        let druh = self.pole_def.druh_cislic();
        let (znaky, zvoleny) = pisanie::pas_t9(d, druh, crate::klavesnica::rozlozenie(Jazyk::default()), i);
        let mut cx = x;
        let medzera = r(14.0);
        let celkom: f32 = znaky.iter().map(|c| k.sirka(&c.to_string(), rez) + medzera).sum::<f32>()
            + k.sirka(&format!("{d}: "), rez);
        if celkom > sirka {
            return;
        }
        let uvod = format!("{d}: ");
        k.text(&uvod, cx, y, rez, t.text_druhy);
        cx += k.sirka(&uvod, rez);
        for (j, c) in znaky.iter().enumerate() {
            let c = c.to_string();
            let w = k.sirka(&c, rez);
            if j == zvoleny {
                let (px, h) = (r(6.0), rez.velkost * 1.25);
                k.obdlznik(cx - px, y - rez.velkost * 0.95, w + 2.0 * px, h, r(6.0), t.akcent);
                k.text(&c, cx, y, rez, t.plocha);
            } else {
                k.text(&c, cx, y, rez, t.text);
            }
            cx += w + medzera;
        }
    }
}

/// Počet klávesov v radoch klávesnice (prvá strana).
pub(crate) fn pocty_klaves(druh: DruhKlavesnice) -> Vec<usize> {
    rady(druh, Strana::Pismena, false).iter().map(|r| r.len()).collect()
}

/// Povolený znak: adresa – tlačiteľný ASCII bez medzery; text – všetko okrem riadiacich znakov.
fn povolene(druh: DruhKlavesnice, c: char) -> bool {
    match druh {
        DruhKlavesnice::Adresa => c.is_ascii_graphic(),
        DruhKlavesnice::Text => !c.is_control(),
    }
}

/// Koniec textu, ktorý sa zmestí do šírky `w` (s výpustkou na začiatku, keď sa nezmestí celý).
fn koniec_textu(k: &Kreslic, t: &str, w: f32, rez: Rez) -> String {
    if k.sirka(t, rez) <= w {
        return t.to_string();
    }
    let znaky: Vec<char> = t.chars().collect();
    for od in 1..znaky.len() {
        let s: String = std::iter::once('…').chain(znaky[od..].iter().copied()).collect();
        if k.sirka(&s, rez) <= w {
            return s;
        }
    }
    "…".into()
}

/// Spojí dve odozvy prekreslenia.
fn spoj(a: OdozvaZadania, b: OdozvaZadania) -> OdozvaZadania {
    match (a, b) {
        (OdozvaZadania::Prekresli(x), OdozvaZadania::Prekresli(y)) => OdozvaZadania::Prekresli(x.spoj(&y)),
        (OdozvaZadania::Nic, b) => b,
        (a, _) => a,
    }
}

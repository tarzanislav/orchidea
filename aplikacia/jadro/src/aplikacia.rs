//! **Jadro aplikácie Orchidea** – model celej aplikácie nezávislý od systému okien. Hostiteľ (okno Windows, neskôr
//! Android) podáva [`Vstup`]y (kláves, znak, myš v obrazových bodoch okna, rozmer, časovač, výsledok pracovníka),
//! posiela [`Uloha`]y pracovníkovi ([`Aplikacia::vezmi_ulohy`]) a keď [`Aplikacia::vstup`] vráti `true`, nakreslí
//! obraz ([`Aplikacia::vykresli`]) a ukáže ho.
//!
//! **Chladné:** jadro nemá časovač ani vlákno; prekresľuje sa len po zmene. Hostiteľ spustí časovač len vtedy, keď
//! ho jadro chce: pokoj ľavého menu ([`Aplikacia::casovac_pokoja`], 300 ms po pohybe) a minúta počas párovania
//! ([`Aplikacia::potrebuje_minutu`] – odpočet platnosti kódu).
//!
//! Ovládanie ako na TV: šípky, Enter = OK, Esc = Späť, Backspace = Späť (pri písaní zmaže znak), Page Up/Down,
//! Home/End; myš – kurzor zameria, klik otvorí, koliesko posúva. Obrazovky na celú obrazovku (zadanie adresy,
//! párovanie, pridanie zdroja) sú zatiaľ len z klávesnice (klávesnica na obrazovke aj písanie).

use crate::iptv::{CastIptv, OdozvaIptv};
use crate::nastavenia::Nastavenia;
use crate::obrazovky::{
    self, Cast, Domov, InfoPanel, ObrazovkaNastaveni, OdozvaObsahu, RIADKY, RiadokNastaveni, UdajeNastaveni,
};
use crate::plocha::{Plocha, SIRKA_BODOV};
use crate::praca::{Uloha, Vysledok, nacitaj_zdroj_iptv};
use crate::prehravanie::StavPrehravania;
use crate::s3::{CastS3, OdozvaS3, StavS3};
use crate::texty::text;
use crate::ulozisko::{SUBOR_ADRESY_S3, SUBOR_NASTAVENI, SUBOR_ZDROJOV_IPTV, Tajomstva};
use orchidea_lokalizacia::Jazyk;
use orchidea_pismo::Platno;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::lave_menu::{LaveMenu, OdozvaMenu, PrikazMenu, UdalostMenu};
use orchidea_tv::udalosti::{Kluc, Mys};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, Tema};
use std::time::Instant;

/// Myš v obrazových bodoch plochy okna.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MysOkna {
    Pohyb {
        x: f32,
        y: f32,
    },
    Stlacenie {
        x: f32,
        y: f32,
    },
    Pustenie {
        x: f32,
        y: f32,
    },
    /// kladné nadol, v zárezoch kolieska
    Koliesko {
        riadky: i32,
    },
}

/// Vstup od hostiteľa.
#[derive(Debug, Clone)]
pub enum Vstup {
    Kluc(Kluc),
    /// napísaný znak (len pri písaní do poľa – inak sa ignoruje)
    Znak(char),
    Mys(MysOkna),
    /// nový rozmer plochy okna (obrazové body)
    Velkost {
        sirka: usize,
        vyska: usize,
    },
    /// časovač pokoja menu ([`Aplikacia::casovac_pokoja`]) vypršal
    Pokoj,
    /// minútový časovač ([`Aplikacia::potrebuje_minutu`])
    Minuta,
    Vysledok(Vysledok),
}

/// Jadro aplikácie.
pub struct Aplikacia {
    tajomstva: Tajomstva,
    nastavenia: Nastavenia,
    tema: &'static Tema,
    plocha: Plocha,
    st: StupnicaTv,
    menu: LaveMenu<Cast>,
    cast: Cast,
    domov: Domov,
    s3: CastS3,
    iptv: CastIptv,
    obr_nastaveni: ObrazovkaNastaveni,
    prehravanie: StavPrehravania,
    ulohy: Vec<Uloha>,
    beziace: usize,
    /// posledná poloha myši (body) – koliesko ide tomu, čo je pod kurzorom
    mys: (f32, f32),
    start: Instant,
    /// verzia na obrazovku nastavení (od hostiteľa – napr. čas zostavenia)
    pub verzia: String,
    /// počet kreslení (skúšky, samotest)
    pub vykreslene: u64,
    /// v poli sa naposledy chodilo šípkami po klávesnici na obrazovke (Enter stlačí zameraný kláves); inak Enter
    /// pole potvrdí – aj prázdne (písanie z klávesnice počítača)
    sipky_v_poli: bool,
}

impl std::fmt::Debug for Aplikacia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Aplikacia").field("cast", &self.cast).field("v_menu", &self.menu.v_menu()).finish()
    }
}

impl Aplikacia {
    /// Aplikácia s uloženými nastaveniami a tajomstvami; plocha okna `sirka × vyska` obrazových bodov.
    pub fn nova(tajomstva: Tajomstva, sirka: usize, vyska: usize) -> Aplikacia {
        let nastavenia = tajomstva
            .ulozisko
            .citaj(SUBOR_NASTAVENI)
            .ok()
            .flatten()
            .map(|b| Nastavenia::rozober(&String::from_utf8_lossy(&b)))
            .unwrap_or_default();
        let st = StupnicaTv::REFERENCNA;
        let mut ulohy = Vec::new();
        let adresa = tajomstva.citaj_text(SUBOR_ADRESY_S3).ok().flatten().filter(|a| !a.trim().is_empty());
        let s3 = CastS3::nova(st, adresa, &mut ulohy);
        let iptv = CastIptv::nova(st, nacitaj_zdroj_iptv(&tajomstva).map(|z| z.menovka));
        let mut menu = obrazovky::menu(st, Cast::Domov, nastavenia.menu_s_nazvami);
        menu.zameraj(true);
        let mut a = Aplikacia {
            tajomstva,
            nastavenia,
            tema: &NOC,
            plocha: Plocha::nova(sirka, vyska),
            st,
            menu,
            cast: Cast::Domov,
            domov: Domov::default(),
            s3,
            iptv,
            obr_nastaveni: ObrazovkaNastaveni::default(),
            prehravanie: StavPrehravania::Nic,
            ulohy,
            beziace: 0,
            mys: (0.0, 0.0),
            start: Instant::now(),
            verzia: env!("CARGO_PKG_VERSION").to_string(),
            vykreslene: 0,
            sipky_v_poli: false,
        };
        a.prepocitaj_plochu();
        a
    }

    // ------------------------------------------------------------------------------------------ stav navonok

    pub fn cast(&self) -> Cast {
        self.cast
    }

    /// Zameranie je v ľavom menu.
    pub fn v_menu(&self) -> bool {
        self.menu.v_menu()
    }

    pub fn jazyk(&self) -> Jazyk {
        self.nastavenia.jazyk
    }

    pub fn nastavenia(&self) -> &Nastavenia {
        &self.nastavenia
    }

    pub fn s3(&self) -> &CastS3 {
        &self.s3
    }

    pub fn iptv(&self) -> &CastIptv {
        &self.iptv
    }

    pub fn prehravanie(&self) -> &StavPrehravania {
        &self.prehravanie
    }

    pub fn menu(&self) -> &LaveMenu<Cast> {
        &self.menu
    }

    /// Úlohy pre pracovníka (od posledného volania); rátajú sa ako bežiace, kým nepríde výsledok.
    pub fn vezmi_ulohy(&mut self) -> Vec<Uloha> {
        self.beziace += self.ulohy.len();
        std::mem::take(&mut self.ulohy)
    }

    /// Počet úloh, ktorých výsledok ešte neprišiel.
    pub fn beziace(&self) -> usize {
        self.beziace
    }

    /// Hostiteľ má po toľkých ms bez ďalšieho vstupu poslať [`Vstup::Pokoj`] (menu bez OK – náhľad časti).
    pub fn casovac_pokoja(&self) -> Option<u32> {
        if self.cela_obrazovka() { None } else { self.menu.potrebny_pokoj() }
    }

    /// Hostiteľ má raz za minútu poslať [`Vstup::Minuta`] (odpočet platnosti kódu párovania).
    pub fn potrebuje_minutu(&self) -> bool {
        self.cast == Cast::S3 && self.s3.paruje()
    }

    /// Titulok okna.
    pub fn titulok(&self) -> String {
        let j = self.jazyk();
        let cast = match self.cast {
            Cast::Domov => return text(j, "app.nazov").to_string(),
            Cast::S3 => text(j, "domov.s3"),
            Cast::Iptv => text(j, "domov.iptv"),
            Cast::Nastavenia => text(j, "domov.nastavenia"),
        };
        format!("{} – {cast}", text(j, "app.nazov"))
    }

    /// Píše sa do poľa – znaky z klávesnice idú obrazovke (Backspace zmaže znak).
    pub fn pise(&self) -> bool {
        match self.cast {
            Cast::S3 => self.s3.pise() && (self.s3.na_celu_obrazovku() || !self.menu.v_menu()),
            Cast::Iptv => self.iptv.pise(),
            _ => false,
        }
    }

    /// Obrazovka na celú obrazovku (bez ľavého menu).
    fn cela_obrazovka(&self) -> bool {
        self.prehravanie != StavPrehravania::Nic
            || match self.cast {
                Cast::S3 => self.s3.na_celu_obrazovku(),
                Cast::Iptv => self.iptv.na_celu_obrazovku(),
                _ => false,
            }
    }

    // ---------------------------------------------------------------------------------------------- vstupy

    /// Spracuje vstup; `true` = prekresliť.
    pub fn vstup(&mut self, v: Vstup) -> bool {
        match v {
            Vstup::Kluc(Kluc::Zmaz) if !self.pise() => self.kluc(Kluc::Spat),
            Vstup::Kluc(k) => self.kluc(k),
            Vstup::Znak(c) if self.pise() && !c.is_control() => self.kluc(Kluc::Znak(c)),
            Vstup::Znak(_) => false,
            Vstup::Mys(m) => self.mys(m),
            Vstup::Velkost { sirka, vyska } => {
                let p = Plocha::nova(sirka, vyska);
                if p == self.plocha {
                    return false;
                }
                self.plocha = p;
                self.prepocitaj_plochu();
                true
            }
            Vstup::Pokoj => {
                if self.cela_obrazovka() {
                    return false;
                }
                let o = self.menu.udalost(UdalostMenu::Pokoj);
                self.prikaz_menu(o)
            }
            Vstup::Minuta => {
                let t = self.teraz_ms();
                let o = self.s3.cas(t);
                self.po_s3(o)
            }
            Vstup::Vysledok(v) => self.vysledok(v),
        }
    }

    fn teraz_ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    fn prepocitaj_plochu(&mut self) {
        let lavy = self.menu.sirka();
        self.s3.nastav_plochu(lavy, self.plocha.mierka());
        self.iptv.nastav_plochu(lavy);
    }

    fn uloz_nastavenia(&self) {
        let _ = self.tajomstva.ulozisko.zapis(SUBOR_NASTAVENI, self.nastavenia.zapis().as_bytes());
    }

    /// Otvorí časť (obsah vpravo od menu); zameranie ostáva, kde bolo.
    fn otvor(&mut self, c: Cast) {
        self.cast = c;
        self.menu.nastav_aktivnu(c);
        if c == Cast::Iptv {
            self.iptv.pri_otvoreni(&mut self.ulohy);
        }
    }

    fn do_menu(&mut self) {
        self.menu.zameraj(true);
        self.s3.do_menu();
    }

    fn do_obsahu(&mut self) {
        self.menu.zameraj(false);
        if self.cast == Cast::S3 {
            self.s3.vstup_z_menu();
        }
    }

    fn prikaz_menu(&mut self, o: OdozvaMenu<Cast>) -> bool {
        let mut z = o.prekresli.is_some();
        match o.prikaz {
            Some(PrikazMenu::Otvor(c)) => {
                self.otvor(c);
                self.do_obsahu();
                z = true;
            }
            Some(PrikazMenu::DoObsahu) => {
                self.do_obsahu();
                z = true;
            }
            Some(PrikazMenu::Nahlad(c)) => {
                self.otvor(c);
                z = true;
            }
            Some(PrikazMenu::Rozbalene(b)) => {
                self.nastavenia.menu_s_nazvami = b;
                self.uloz_nastavenia();
                self.prepocitaj_plochu();
                z = true;
            }
            Some(PrikazMenu::Spat) | None => {}
        }
        z
    }

    fn kluc(&mut self, k: Kluc) -> bool {
        if self.prehravanie != StavPrehravania::Nic {
            if matches!(k, Kluc::Ok | Kluc::Spat) {
                self.prehravanie = StavPrehravania::Nic;
                return true;
            }
            return false;
        }
        let j = self.jazyk();
        if self.cela_obrazovka() && self.pise() {
            match k {
                Kluc::Hore | Kluc::Dole | Kluc::Vlavo | Kluc::Vpravo => self.sipky_v_poli = true,
                Kluc::Znak(_) | Kluc::Zmaz => self.sipky_v_poli = false,
                Kluc::Ok if !self.sipky_v_poli => {
                    // Enter z klávesnice počítača potvrdí pole: znak a jeho zmazanie presunú zameranie na Hotovo
                    // (obrazovka TV: „písanie z klávesnice – zameranie skočí na potvrdenie“), text ostane
                    self.kluc_obsahu(j, Kluc::Znak('a'));
                    self.kluc_obsahu(j, Kluc::Zmaz);
                }
                _ => {}
            }
        }
        if k == Kluc::Ok {
            self.sipky_v_poli = false;
        }
        if !self.cela_obrazovka() {
            if k == Kluc::Domov {
                self.otvor(Cast::Domov);
                self.do_menu();
                return true;
            }
            if self.menu.v_menu() {
                let o = self.menu.udalost(UdalostMenu::Kluc(k));
                return self.prikaz_menu(o);
            }
        }
        self.kluc_obsahu(j, k)
    }

    /// Kláves obsahu časti (alebo obrazovky na celú obrazovku).
    fn kluc_obsahu(&mut self, j: Jazyk, k: Kluc) -> bool {
        match self.cast {
            Cast::Domov => {
                let o = self.domov.kluc(k);
                self.po_obsahu(o)
            }
            Cast::S3 => {
                let o = self.s3.kluc(j, k, &mut self.ulohy);
                self.po_s3(o)
            }
            Cast::Iptv => {
                let o = self.iptv.kluc(j, k, &mut self.ulohy);
                self.po_iptv(o)
            }
            Cast::Nastavenia => {
                let o = self.obr_nastaveni.kluc(k);
                self.po_obsahu(o)
            }
        }
    }

    fn po_obsahu(&mut self, o: OdozvaObsahu) -> bool {
        match o {
            OdozvaObsahu::Nic => false,
            OdozvaObsahu::Prekresli => true,
            OdozvaObsahu::DoMenu => {
                self.do_menu();
                true
            }
            OdozvaObsahu::Otvor(c) => {
                self.otvor(c);
                self.do_obsahu();
                true
            }
            OdozvaObsahu::Akcia(i) if self.cast == Cast::Nastavenia => {
                self.akcia_nastaveni(RIADKY[i]);
                true
            }
            OdozvaObsahu::Akcia(_) => false,
        }
    }

    fn po_s3(&mut self, o: OdozvaS3) -> bool {
        let vidno = self.cast == Cast::S3;
        match o {
            OdozvaS3::Nic => false,
            OdozvaS3::Prekresli => vidno,
            OdozvaS3::DoMenu => {
                if vidno {
                    self.do_menu();
                }
                vidno
            }
            OdozvaS3::UlozAdresu(a) => {
                let _ = self.tajomstva.zapis(SUBOR_ADRESY_S3, a.as_bytes());
                vidno
            }
            OdozvaS3::Titul(id) => {
                if vidno {
                    self.prehravanie = StavPrehravania::Pripravujem { id };
                }
                vidno
            }
        }
    }

    fn po_iptv(&mut self, o: OdozvaIptv) -> bool {
        let vidno = self.cast == Cast::Iptv;
        match o {
            OdozvaIptv::Nic => false,
            OdozvaIptv::Prekresli => vidno,
            OdozvaIptv::DoMenu => {
                if vidno {
                    self.do_menu();
                }
                vidno
            }
            OdozvaIptv::Uloz(z) => {
                let _ = self.tajomstva.zapis(SUBOR_ZDROJOV_IPTV, z.0.as_bytes());
                if vidno {
                    self.do_menu();
                }
                vidno
            }
        }
    }

    fn akcia_nastaveni(&mut self, r: RiadokNastaveni) {
        match r {
            RiadokNastaveni::Jazyk => {
                let i = Jazyk::VSETKY.iter().position(|j| *j == self.nastavenia.jazyk).unwrap_or(0);
                self.nastavenia.jazyk = Jazyk::VSETKY[(i + 1) % Jazyk::VSETKY.len()];
                if let StavS3::Kniznica(k) = &mut self.s3.stav {
                    k.nastav_jazyk(self.nastavenia.jazyk);
                }
                self.uloz_nastavenia();
            }
            RiadokNastaveni::Menu => {
                let b = !self.nastavenia.menu_s_nazvami;
                self.nastavenia.menu_s_nazvami = b;
                let v_menu = self.menu.v_menu();
                self.menu = obrazovky::menu(self.st, self.cast, b);
                self.menu.zameraj(v_menu);
                self.prepocitaj_plochu();
                self.uloz_nastavenia();
            }
            RiadokNastaveni::S3 => {
                if self.s3.nastaveny() {
                    self.s3.zabudni(&mut self.ulohy);
                    let _ = self.tajomstva.zmaz(SUBOR_ADRESY_S3);
                }
            }
            RiadokNastaveni::Iptv => {
                if self.iptv.menovka().is_some() {
                    self.iptv.zabudni();
                    let _ = self.tajomstva.zmaz(SUBOR_ZDROJOV_IPTV);
                }
            }
            RiadokNastaveni::Verzia => {}
        }
    }

    fn mys(&mut self, m: MysOkna) -> bool {
        let (x, y) = match m {
            MysOkna::Pohyb { x, y } | MysOkna::Stlacenie { x, y } | MysOkna::Pustenie { x, y } => {
                let b = self.plocha.na_body(x, y);
                self.mys = b;
                b
            }
            MysOkna::Koliesko { .. } => self.mys,
        };
        let tm = match m {
            MysOkna::Pohyb { .. } => Mys::Pohyb { x, y },
            MysOkna::Stlacenie { .. } => Mys::Stlacenie { x, y },
            MysOkna::Pustenie { .. } => Mys::Pustenie { x, y },
            MysOkna::Koliesko { riadky } => Mys::Koliesko { riadky },
        };
        if self.prehravanie != StavPrehravania::Nic {
            if matches!(tm, Mys::Stlacenie { .. }) {
                self.prehravanie = StavPrehravania::Nic;
                return true;
            }
            return false;
        }
        // obrazovky na celú obrazovku – zatiaľ len klávesnica (ďalší krok: myš na klávesnici obrazovky)
        if self.cela_obrazovka() {
            return false;
        }
        if x < self.menu.sirka() {
            let pred = self.menu.v_menu();
            let o = self.menu.udalost(UdalostMenu::Mys(tm));
            if self.menu.v_menu() && !pred {
                self.s3.do_menu();
            }
            return self.prikaz_menu(o);
        }
        // obsah: kurzor nad prvkom obsahu ho zameria (zameranie odíde z menu)
        let (st, lavy) = (self.st, self.menu.sirka());
        let nad_prvkom = match self.cast {
            Cast::Domov => Domov::na_bode(&st, lavy, x, y),
            Cast::Nastavenia => ObrazovkaNastaveni::na_bode(&st, lavy, x, y),
            _ => true,
        };
        let mut z = false;
        if self.menu.v_menu() && nad_prvkom && matches!(tm, Mys::Pohyb { .. } | Mys::Stlacenie { .. }) {
            self.menu.zameraj(false);
            if let StavS3::Kniznica(k) = &mut self.s3.stav {
                k.nastav_aktivny(true);
            }
            z = true;
        }
        let o = match self.cast {
            Cast::Domov => {
                let o = self.domov.mys(tm, &st, lavy);
                self.po_obsahu(o)
            }
            Cast::Nastavenia => {
                let o = self.obr_nastaveni.mys(tm, &st, lavy);
                self.po_obsahu(o)
            }
            Cast::S3 => {
                let o = self.s3.mys(tm, &mut self.ulohy);
                self.po_s3(o)
            }
            Cast::Iptv => {
                let o = self.iptv.mys(tm, &mut self.ulohy);
                self.po_iptv(o)
            }
        };
        z || o
    }

    fn vysledok(&mut self, v: Vysledok) -> bool {
        self.beziace = self.beziace.saturating_sub(1);
        let t = self.teraz_ms();
        match v {
            Vysledok::IptvOverene { .. }
            | Vysledok::IptvChyba(_)
            | Vysledok::IptvStanice { .. }
            | Vysledok::IptvChybaStanic => {
                let o = self.iptv.vysledok(v);
                self.po_iptv(o)
            }
            v => {
                let o = self.s3.vysledok(v, t, &mut self.ulohy);
                self.po_s3(o)
            }
        }
    }

    // ------------------------------------------------------------------------------------------- kreslenie

    fn udaje_nastaveni(&self) -> UdajeNastaveni {
        UdajeNastaveni {
            jazyk: self.nastavenia.jazyk,
            menu_s_nazvami: self.nastavenia.menu_s_nazvami,
            s3: self.s3.nastaveny(),
            iptv: self.iptv.menovka().map(String::from),
            verzia: self.verzia.clone(),
        }
    }

    /// Obraz obrazovky (1920 × 1080 bodov v mierke plochy).
    pub fn kresli(&mut self) -> Kreslic {
        let m = self.plocha.mierka();
        let j = self.jazyk();
        let v = Vzhlad { tema: self.tema, pozadie: PozadieDomova::Farebne, jazyk: j };
        let (st, lavy) = (self.st, self.menu.sirka());
        let aktivny = !self.menu.v_menu();
        // celá obrazovka – obrazovky TV
        if self.prehravanie == StavPrehravania::Nic {
            match self.cast {
                Cast::S3 => match &self.s3.stav {
                    StavS3::Adresa(o) => return o.kresli(&v, m),
                    StavS3::Parovanie(p) => return p.kresli(&v, m),
                    _ => {}
                },
                Cast::Iptv => {
                    if let Some(p) = self.iptv.pridanie() {
                        return p.kresli(&v, m);
                    }
                }
                _ => {}
            }
        }
        let mut k = match (self.cast, &self.s3.stav) {
            (Cast::S3, StavS3::Kniznica(kn)) => kn.kresli(&v, m),
            _ => obrazovky::pozadie(&v, &st, m),
        };
        match self.cast {
            Cast::Domov => self.domov.kresli_do(&mut k, &v, &st, lavy, aktivny),
            Cast::S3 => {
                if let Some(p) = self.s3.panel(j) {
                    self.s3.riadkov_panela = p.kresli_do(&mut k, &v, &st, lavy, aktivny);
                }
            }
            Cast::Iptv => {
                if let Some(p) = self.iptv.panel(j) {
                    self.iptv.riadkov_panela = p.kresli_do(&mut k, &v, &st, lavy, aktivny);
                }
            }
            Cast::Nastavenia => {
                let u = self.udaje_nastaveni();
                self.obr_nastaveni.kresli_do(&mut k, &v, &st, lavy, aktivny, &u);
            }
        }
        self.menu.kresli_na(&mut k, &v);
        if self.prehravanie != StavPrehravania::Nic {
            // oznam v strede nad obrazovkou
            let p = InfoPanel::z_klucov(j, "prehravanie.nadpis", "prehravanie.text", Some("info.ok"));
            let lavy = (SIRKA_BODOV - st.rozmer(1100.0)) / 2.0 - st.rozmer(48.0);
            p.kresli_do(&mut k, &v, &st, lavy, true);
        }
        k
    }

    /// Nakreslí obraz do plátna okna (rozmer plochy; pruhy okolo vo farbe okolia témy).
    pub fn vykresli(&mut self, platno: &mut Platno) {
        let k = self.kresli();
        self.vykreslene += 1;
        let (w, h) = (self.plocha.sirka, self.plocha.vyska);
        let (ox, oy) = self.plocha.posun();
        let zdroj = &k.p;
        if (platno.sirka, platno.vyska) != (w, h) {
            *platno = Platno::nove(w, h, self.tema.okolie);
        }
        if (zdroj.sirka, zdroj.vyska, ox, oy) == (w, h, 0, 0) {
            platno.body.copy_from_slice(&zdroj.body);
            return;
        }
        platno.body.fill(self.tema.okolie);
        let sirka = zdroj.sirka.min(w.saturating_sub(ox));
        for r in 0..zdroj.vyska.min(h.saturating_sub(oy)) {
            let ciel = (oy + r) * w + ox;
            platno.body[ciel..ciel + sirka]
                .copy_from_slice(&zdroj.body[r * zdroj.sirka..r * zdroj.sirka + sirka]);
        }
    }
}

//! Časť **Server médií (S3)**: adresa servera → klient → párovanie kódom (tokeny do trezora) → knižnica (Filmy).
//! Obrazovky sú z `orchidea_tv::s3` (rovnaké ako na TV): zadanie adresy [`ObrazovkaAdresy`] a párovanie
//! [`ObrazovkaParovania`] na celú obrazovku, knižnica [`KniznicaS3`] vedľa ľavého menu. Kým nie je čo ukázať,
//! obsah je informačný panel s jedným tlačidlom („Zadať adresu“, „Spárovať“, „Skúsiť znova“).
//!
//! Sieť robí pracovník ([`crate::praca`]); táto časť len vráti úlohy a prijme výsledky. Adresa servera ide do
//! trezora (nikdy do záznamu ani na obrazovku – v textoch je „server médií“).

use crate::obrazovky::{InfoPanel, OdozvaObsahu, kluc_panela};
use crate::praca::{Uloha, Vysledok};
use lyra_s3::typy::StavParovania;
use orchidea_lokalizacia::Jazyk;
use orchidea_tv::s3::{
    AkciaS3, KniznicaS3, ObrazovkaAdresy, ObrazovkaParovania, StavObrazovkyParovania, UdalostAdresy,
    UdalostKniznice, UdalostParovania, Zalozka,
};
use orchidea_tv::udalosti::{Kluc, Mys};
use orchidea_vzhlad::miery::StupnicaTv;

/// Stav časti S3.
#[derive(Debug)]
pub enum StavS3 {
    /// adresa servera nie je – panel „Zadať adresu“
    Nenastaveny,
    /// zadanie adresy (celá obrazovka)
    Adresa(Box<ObrazovkaAdresy>),
    /// čaká sa na klienta (adresa prišla)
    Pripajam,
    /// klient je, tokeny nie – panel „Spárovať“
    Nesparovane,
    /// párovanie kódom (celá obrazovka)
    Parovanie(Box<ObrazovkaParovania>),
    /// knižnica (Filmy) vedľa menu
    Kniznica(Box<KniznicaS3>),
    /// server neodpovedá / trezor sa nedá prečítať – panel „Skúsiť znova“
    Chyba,
}

/// Čo má jadro aplikácie urobiť po udalosti časti.
#[derive(Debug, Clone, PartialEq)]
pub enum OdozvaS3 {
    Nic,
    Prekresli,
    DoMenu,
    /// klient adresu prijal – uložiť ju do trezora
    UlozAdresu(String),
    /// otvoriť titul (detail a prehrávanie – ďalší krok)
    Titul(String),
}

/// Časť S3.
#[derive(Debug)]
pub struct CastS3 {
    pub stav: StavS3,
    st: StupnicaTv,
    /// poradie obrazovky párovania – výsledky staršej sa zahodia
    poradie: u64,
    /// ľavý okraj obsahu (šírka menu)
    lavy: f32,
    /// mierka kreslenia (šírka plagátov v obrazových bodoch)
    mierka: f32,
    /// počet riadkov textu panela (myš – tlačidlo)
    pub riadkov_panela: usize,
    /// odstup otázok na párovanie zo servera (s)
    interval_s: u64,
    /// zadaná adresa, kým ju klient neprijme – do trezora až potom (neplatná sa neuloží)
    nova_adresa: Option<String>,
}

impl CastS3 {
    /// `adresa` z trezora: je → pripájam (úloha [`Uloha::S3Pripoj`]), nie je → panel.
    pub fn nova(st: StupnicaTv, adresa: Option<String>, ulohy: &mut Vec<Uloha>) -> CastS3 {
        let stav = match adresa {
            Some(adresa) => {
                ulohy.push(Uloha::S3Pripoj { adresa });
                StavS3::Pripajam
            }
            None => StavS3::Nenastaveny,
        };
        CastS3 {
            stav,
            st,
            poradie: 0,
            lavy: 0.0,
            mierka: 1.0,
            riadkov_panela: 1,
            interval_s: 5,
            nova_adresa: None,
        }
    }

    /// Obrazovka na celú obrazovku (bez ľavého menu).
    pub fn na_celu_obrazovku(&self) -> bool {
        matches!(self.stav, StavS3::Adresa(_) | StavS3::Parovanie(_))
    }

    /// Píše sa text (znaky z klávesnice idú obrazovke).
    pub fn pise(&self) -> bool {
        match &self.stav {
            StavS3::Adresa(_) => true,
            StavS3::Kniznica(k) => k.klavesnica_vidno() || k.zalozka() == Zalozka::Hladat,
            _ => false,
        }
    }

    /// Čaká sa na schválenie párovania (hostiteľ posiela raz za minútu čas – odpočet platnosti kódu).
    pub fn paruje(&self) -> bool {
        matches!(&self.stav, StavS3::Parovanie(p) if matches!(p.stav(), StavObrazovkyParovania::Kod { .. }))
    }

    /// Informačný panel stavu (obsah vedľa menu); `None` = obrazovka TV.
    pub fn panel(&self, j: Jazyk) -> Option<InfoPanel> {
        Some(match &self.stav {
            StavS3::Nenastaveny => InfoPanel::z_klucov(
                j,
                "s3.nenastaveny.nadpis",
                "s3.nenastaveny.text",
                Some("s3.nenastaveny.tlacidlo"),
            ),
            StavS3::Pripajam => InfoPanel::z_klucov(j, "s3.nenastaveny.nadpis", "s3.pripajam", None),
            StavS3::Nesparovane => InfoPanel::z_klucov(
                j,
                "s3.nenastaveny.nadpis",
                "s3.nesparovane.text",
                Some("s3.nesparovane.tlacidlo"),
            ),
            StavS3::Chyba => {
                InfoPanel::z_klucov(j, "s3.nenastaveny.nadpis", "s3.chyba.text", Some("s3.chyba.tlacidlo"))
            }
            _ => return None,
        })
    }

    /// Nová mierka a šírka menu (zmena okna alebo menu).
    pub fn nastav_plochu(&mut self, lavy: f32, mierka: f32) {
        self.lavy = lavy;
        self.mierka = mierka;
        if let StavS3::Kniznica(k) = &mut self.stav {
            k.nastav_lavy_okraj(lavy);
        }
    }

    /// Zameranie prišlo z ľavého menu (▶ alebo OK na položke).
    pub fn vstup_z_menu(&mut self) -> bool {
        match &mut self.stav {
            StavS3::Kniznica(k) => {
                let a = k.nastav_aktivny(true);
                k.vstup_z_menu() || a
            }
            _ => true,
        }
    }

    /// Zameranie odišlo do menu.
    pub fn do_menu(&mut self) {
        if let StavS3::Kniznica(k) = &mut self.stav {
            k.nastav_aktivny(false);
        }
    }

    fn otvor_kniznicu(&mut self, ulohy: &mut Vec<Uloha>, aktivny: bool) {
        let mut k = KniznicaS3::nova(self.st, Zalozka::Filmy);
        k.nastav_lavy_okraj(self.lavy);
        k.nastav_aktivny(aktivny);
        if aktivny {
            // zameranie v obsahu (po párovaní): prvý titul, keď prídu (H194 – ako vstup z menu)
            k.vstup_z_menu();
        }
        self.stav = StavS3::Kniznica(Box::new(k));
        self.ziadosti(ulohy);
    }

    fn zacni_parovanie(&mut self, ulohy: &mut Vec<Uloha>) {
        self.poradie += 1;
        let (p, a) = ObrazovkaParovania::nova(self.st);
        if a == AkciaS3::NovyKod {
            ulohy.push(Uloha::S3ZacniParovanie { poradie: self.poradie });
        }
        self.stav = StavS3::Parovanie(Box::new(p));
    }

    /// Žiadosti knižnice (strana, plagáty) po každej udalosti.
    fn ziadosti(&mut self, ulohy: &mut Vec<Uloha>) {
        if let StavS3::Kniznica(k) = &mut self.stav {
            if let Some(f) = k.potrebna_strana() {
                ulohy.push(Uloha::S3Strana { filter: Box::new(f) });
            }
            for z in k.potrebne_obrazky() {
                ulohy.push(Uloha::S3Obrazok { ziadost: z, mierka: self.mierka });
            }
        }
    }

    /// Akcia obrazovky TV → odozva časti.
    fn akcia(&mut self, a: AkciaS3, k: Option<Kluc>, ulohy: &mut Vec<Uloha>) -> OdozvaS3 {
        match a {
            AkciaS3::Nic if k == Some(Kluc::Vlavo) && matches!(self.stav, StavS3::Kniznica(_)) => {
                OdozvaS3::DoMenu
            }
            AkciaS3::Nic => OdozvaS3::Nic,
            AkciaS3::Prekresli(_) => OdozvaS3::Prekresli,
            AkciaS3::NovyKod => {
                self.poradie += 1;
                ulohy.push(Uloha::S3ZacniParovanie { poradie: self.poradie });
                OdozvaS3::Prekresli
            }
            AkciaS3::Prihlaseny => {
                self.otvor_kniznicu(ulohy, true);
                OdozvaS3::Prekresli
            }
            AkciaS3::Adresa(a) => {
                let a = a.do_textu();
                self.stav = StavS3::Pripajam;
                ulohy.push(Uloha::S3Pripoj { adresa: a.clone() });
                self.nova_adresa = Some(a);
                OdozvaS3::Prekresli
            }
            AkciaS3::Zavriet => {
                match self.stav {
                    // Späť zo zadania adresy alebo z párovania – panel stavu, zameranie do menu
                    StavS3::Adresa(_) => self.stav = StavS3::Nenastaveny,
                    StavS3::Parovanie(_) => {
                        self.poradie += 1;
                        self.stav = StavS3::Nesparovane;
                    }
                    _ => {}
                }
                OdozvaS3::DoMenu
            }
            AkciaS3::Otvor(id) | AkciaS3::Prehraj { id, .. } | AkciaS3::PrehrajVolbu { id, .. } => {
                OdozvaS3::Titul(id)
            }
            // ďalšie akcie knižnice (filtre zo servera, zoznamy, náhodný výber) – ďalší krok
            _ => OdozvaS3::Prekresli,
        }
    }

    /// Kláves (zameranie v obsahu alebo obrazovka na celú obrazovku).
    pub fn kluc(&mut self, j: Jazyk, k: Kluc, ulohy: &mut Vec<Uloha>) -> OdozvaS3 {
        let a = match &mut self.stav {
            StavS3::Adresa(o) => o.udalost(UdalostAdresy::Kluc(k)),
            StavS3::Parovanie(p) => p.udalost(UdalostParovania::Kluc(k)),
            StavS3::Kniznica(kn) => {
                if k == Kluc::Spat && kn.spat_do_menu() {
                    return OdozvaS3::DoMenu;
                }
                kn.udalost(UdalostKniznice::Kluc(k))
            }
            _ => {
                let Some(p) = self.panel(j) else { return OdozvaS3::Nic };
                return match kluc_panela(&p, k) {
                    OdozvaObsahu::Akcia(_) => self.tlacidlo(ulohy),
                    OdozvaObsahu::DoMenu => OdozvaS3::DoMenu,
                    _ => OdozvaS3::Nic,
                };
            }
        };
        let o = self.akcia(a, Some(k), ulohy);
        self.ziadosti(ulohy);
        o
    }

    /// Tlačidlo informačného panela.
    pub fn tlacidlo(&mut self, ulohy: &mut Vec<Uloha>) -> OdozvaS3 {
        match self.stav {
            StavS3::Nenastaveny => self.stav = StavS3::Adresa(Box::new(ObrazovkaAdresy::nova(self.st, None))),
            StavS3::Nesparovane => self.zacni_parovanie(ulohy),
            // chyba: znova adresa (s pôvodnou ju jadro nepozná – zadá sa znova; tokeny ostali v trezore)
            StavS3::Chyba => self.stav = StavS3::Adresa(Box::new(ObrazovkaAdresy::nova(self.st, None))),
            _ => return OdozvaS3::Nic,
        }
        OdozvaS3::Prekresli
    }

    /// Myš v obsahu (body 1920 × 1080).
    pub fn mys(&mut self, m: Mys, ulohy: &mut Vec<Uloha>) -> OdozvaS3 {
        match &mut self.stav {
            StavS3::Kniznica(k) => {
                let a = k.udalost(UdalostKniznice::Mys(m));
                let o = self.akcia(a, None, ulohy);
                self.ziadosti(ulohy);
                o
            }
            StavS3::Nenastaveny | StavS3::Nesparovane | StavS3::Chyba => {
                let t = InfoPanel::tlacidlo(&self.st, self.lavy, self.riadkov_panela);
                match m {
                    Mys::Stlacenie { x, y } if x >= t.x && x < t.x + t.w && y >= t.y && y < t.y + t.h => {
                        self.tlacidlo(ulohy)
                    }
                    _ => OdozvaS3::Nic,
                }
            }
            _ => OdozvaS3::Nic,
        }
    }

    /// Čas hostiteľa (ms, monotónny) – odpočet platnosti kódu párovania.
    pub fn cas(&mut self, teraz_ms: u64) -> OdozvaS3 {
        if let StavS3::Parovanie(p) = &mut self.stav {
            let mut u = Vec::new();
            let a = p.udalost(UdalostParovania::Cas(teraz_ms));
            let o = self.akcia(a, None, &mut u);
            debug_assert!(u.len() <= 1);
            return o;
        }
        OdozvaS3::Nic
    }

    /// Výsledok pracovníka.
    pub fn vysledok(&mut self, v: Vysledok, teraz_ms: u64, ulohy: &mut Vec<Uloha>) -> OdozvaS3 {
        let o = match v {
            Vysledok::S3Pripojene { sparovane } => {
                if !matches!(self.stav, StavS3::Pripajam) {
                    return OdozvaS3::Nic;
                }
                if sparovane {
                    self.otvor_kniznicu(ulohy, false);
                } else {
                    self.stav = StavS3::Nesparovane;
                }
                match self.nova_adresa.take() {
                    Some(a) => OdozvaS3::UlozAdresu(a),
                    None => OdozvaS3::Prekresli,
                }
            }
            Vysledok::S3ZlaAdresa => {
                self.nova_adresa = None;
                // neplatná adresa: späť na zadanie s chybou (text ostane – jadro ho nepozná, zadá sa znova)
                let mut o = ObrazovkaAdresy::nova(self.st, None);
                o.udalost(UdalostAdresy::Neplatna);
                self.stav = StavS3::Adresa(Box::new(o));
                OdozvaS3::Prekresli
            }
            Vysledok::S3ChybaTokenov => {
                self.stav = StavS3::Chyba;
                OdozvaS3::Prekresli
            }
            Vysledok::S3Kod { parovanie, poradie } if poradie == self.poradie => {
                let StavS3::Parovanie(p) = &mut self.stav else { return OdozvaS3::Nic };
                let (kod, interval_s) = (parovanie.kod.clone(), parovanie.interval_s);
                self.interval_s = interval_s;
                let a = p.udalost(UdalostParovania::Kod(parovanie, teraz_ms));
                ulohy.push(Uloha::S3CakajParovanie { kod, interval_s, poradie });
                self.akcia(a, None, ulohy)
            }
            Vysledok::S3StavParovania { stav, poradie } if poradie == self.poradie => {
                let StavS3::Parovanie(p) = &mut self.stav else { return OdozvaS3::Nic };
                let caka = stav == StavParovania::Caka;
                let a = p.udalost(UdalostParovania::Stav(stav));
                if caka && let StavObrazovkyParovania::Kod { kod, .. } = p.stav() {
                    // ďalšia otázka po intervale servera
                    ulohy.push(Uloha::S3CakajParovanie {
                        kod: kod.clone(),
                        interval_s: self.interval_s,
                        poradie,
                    });
                }
                self.akcia(a, None, ulohy)
            }
            Vysledok::S3ChybaParovania { poradie } if poradie == self.poradie => {
                let StavS3::Parovanie(p) = &mut self.stav else { return OdozvaS3::Nic };
                let a = p.udalost(UdalostParovania::Chyba);
                self.akcia(a, None, ulohy)
            }
            Vysledok::S3Strana { filter, strana } => {
                let StavS3::Kniznica(k) = &mut self.stav else { return OdozvaS3::Nic };
                let a = k.udalost(UdalostKniznice::Strana(filter, strana));
                self.akcia(a, None, ulohy)
            }
            Vysledok::S3ChybaStrany { filter, odhlasene } => {
                if odhlasene {
                    // server zariadenie odhlásil (tokeny odmietnuté) – znova párovať
                    self.stav = StavS3::Nesparovane;
                    return OdozvaS3::Prekresli;
                }
                let StavS3::Kniznica(k) = &mut self.stav else { return OdozvaS3::Nic };
                let a = k.udalost(UdalostKniznice::Chyba(filter));
                self.akcia(a, None, ulohy)
            }
            Vysledok::S3Obrazok { id, plagat } => {
                let StavS3::Kniznica(k) = &mut self.stav else { return OdozvaS3::Nic };
                let a = k.udalost(UdalostKniznice::Obrazok(id, plagat));
                self.akcia(a, None, ulohy)
            }
            Vysledok::S3Odhlasene => {
                self.poradie += 1;
                self.stav = StavS3::Nenastaveny;
                OdozvaS3::Prekresli
            }
            _ => return OdozvaS3::Nic,
        };
        self.ziadosti(ulohy);
        o
    }

    /// Zabudnúť server (nastavenia): odhlásiť zariadenie a späť na „nenastavený“.
    pub fn zabudni(&mut self, ulohy: &mut Vec<Uloha>) {
        self.poradie += 1;
        ulohy.push(Uloha::S3Odhlas);
        self.stav = StavS3::Nenastaveny;
    }

    /// Server je nastavený (adresa je).
    pub fn nastaveny(&self) -> bool {
        !matches!(self.stav, StavS3::Nenastaveny | StavS3::Adresa(_))
    }
}

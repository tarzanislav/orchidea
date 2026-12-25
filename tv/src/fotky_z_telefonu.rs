//! **H429 – Fotorámik z mobilu: obrazovka „Poslať fotky, hudbu a videá z telefónu alebo PC“** (vlákno A,
//! 25. 12. 2026; tvorivý nápad z posudku Fable, vlastník 25. 12. 4:14–4:26). Na TV **veľký kód QR** s adresou
//! krabičky v domácej sieti a jednorazovým 6-miestnym kódom; telefón alebo PC v tej istej sieti otvorí stránku
//! krabičky a pošle súbory a celé priečinky do `ORCHIDEA/FOTKY`, `HUDBA`, `VIDEA` (fotorámik = šetrič Album).
//! Server, stránku a zápis na kartu má hostiteľ (KLÍČ, `prenos_z_telefonu.rs`, `albumy.rs`).
//! Obrazovka ukazuje aj **prehľad pred prenosom** (koľko súborov a bajtov, voľné miesto) a výsledky (prijaté,
//! zmazané) – len súhrnné čísla.
//!
//! - Kód QR = adresa + `#k=<kód>` – časť za `#` prehliadač **nikdy nepošle** na server ani nezapíše do denníka;
//!   stránka si kód vyplní sama (laik nemusí nič písať). Kód je na TV aj čitateľne pre ručné zadanie.
//! - Hostiteľ posiela stav (čaká, nesprávny kód, vypršal, …), počty prijatých fotiek a raz za minútu zostávajúce
//!   minúty – obrazovka nemá časovač (chladný systém). Server beží len kým je obrazovka otvorená.
//! - Obrazovka nikdy nedostane meno ani obsah fotky – len počty.
//!
//! Vzhľad doladí vlákno C (zmeny `H429`); rozloženie je ako pri prepojení služby (kód vľavo, QR vpravo).

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::detail::skrat;
use crate::texty;
use crate::udalosti::Kluc;
use orchidea_formaty::qr::{KodQr, Uroven, zakoduj};
use orchidea_pismo::zmiesaj;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{Rez, StupnicaTv};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Stav obrazovky od hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StavFotiek {
    /// server sa spúšťa (ešte bez adresy a kódu)
    Spustam,
    /// server beží – čaká na fotky
    Caka,
    /// nesprávny kód z telefónu – zostáva pokusov
    ZlyKod(u32),
    /// kód vypršal (10 min bez fotky) – OK = nový kód
    Vyprsal,
    /// priveľa nesprávnych kódov – OK = nový kód
    Zablokovane,
    /// krabička nemá adresu v domácej sieti – OK = skúsiť znova
    BezSiete,
    /// Album na karte sa nedá otvoriť na zápis (karta bez 2. oddielu) – OK = skúsiť znova
    BezKarty,
}

/// Počty súborov prijatých počas otvorenej obrazovky (len čísla – nikdy mená).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PoctyFotiek {
    /// nové súbory na karte
    pub pridanych: u32,
    /// bajty nových súborov
    pub bajtov: u64,
    /// tá istá fotka už v Albume bola
    pub rovnakych: u32,
    /// neprijaté (iný formát, priveľké, plná karta)
    pub odmietnutych: u32,
}

/// **Prehľad pred prenosom** od stránky (súhrn výberu) a voľné miesto podľa krabičky.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PrehladPrenosu {
    pub suborov: u64,
    pub bajtov: u64,
    /// už prenesené (rovnaké meno a veľkosť) – preskočia sa
    pub preskocit: u64,
    /// nepodporovaný formát – odmietnu sa
    pub odmietnut: u64,
    /// voľné na karte po odpočítaní rezervy (`None` = nevedno)
    pub volne: Option<u64>,
}

/// Veľkosť v bajtoch na obrazovku: „812 MB“, „2,8 GB“ (desatinná čiarka v cs/sk).
pub fn velkost(j: texty::Jazyk, b: u64) -> String {
    let (h, jednotka) = match b {
        b if b >= 1 << 30 => (b as f64 / (1u64 << 30) as f64, "GB"),
        b if b >= 1 << 20 => (b as f64 / (1u64 << 20) as f64, "MB"),
        b => (b as f64 / 1024.0, "kB"),
    };
    let t = if h < 10.0 && jednotka != "kB" { format!("{h:.1}") } else { format!("{h:.0}") };
    let t = if j == texty::Jazyk::En { t } else { t.replace('.', ",") };
    format!("{t}\u{a0}{jednotka}")
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UdalostFotiek {
    /// server beží: adresa (`http://192.168.1.5`), kód (`123 456`) a platnosť v minútach
    Kod {
        adresa: String,
        kod: String,
        minut: u32,
    },
    Stav(StavFotiek),
    /// nové počty (po každom súbore)
    Pocty(PoctyFotiek),
    /// prehľad výberu pred prenosom
    Prehlad(PrehladPrenosu),
    /// zmazané na stránke (súbory, bajty)
    Zmazane(u64, u64),
    /// zostávajúce minúty (raz za minútu)
    Minut(u32),
    Kluc(Kluc),
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrikazFotiek {
    /// nový kód (server znova)
    NovyKod,
    /// zavrieť (server sa vypne)
    Zavriet,
}

/// Odozva obrazovky.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OdozvaFotiek {
    pub prikaz: Option<PrikazFotiek>,
    pub prekresli: Option<Obdlznik>,
}

/// Obsah kódu QR: adresa a kód za `#` (prehliadač ho na server nepošle). `None` pri prázdnej adrese.
pub fn obsah_qr(adresa: &str, kod: &str) -> Option<String> {
    let cislice: String = kod.chars().filter(|c| c.is_ascii_digit()).collect();
    if adresa.is_empty() || cislice.is_empty() {
        return None;
    }
    Some(format!("{}/#k={cislice}", adresa.trim_end_matches('/')))
}

/// Rozloženie (body 1920 × 1080).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RozlozenieFotiek {
    pub panel: Obdlznik,
    /// ľavý stĺpec (kroky, kód, adresa, stav)
    pub stlpec: Obdlznik,
    /// štvorec kódu QR vrátane tichej zóny
    pub qr: Obdlznik,
    /// riadok stavu (počty, platnosť) – prekreslí sa sám pri odpočte
    pub stav: Obdlznik,
    pub tlacidlo: Obdlznik,
}

fn okraj(st: &StupnicaTv) -> f32 {
    st.rozmer(56.0).min(64.0)
}

/// Rozloženie pre stupnicu `st`: texty a kód vľavo, kód QR vpravo (pri veľkom písme menší).
pub fn rozlozenie(st: &StupnicaTv) -> RozlozenieFotiek {
    let r = |b: f32| st.rozmer(b);
    let w = r(1560.0).min(W - 2.0 * st.okraj_x());
    let h = r(860.0).min(H - 2.0 * st.okraj_y());
    let panel = Obdlznik::novy((W - w) / 2.0, (H - h) / 2.0, w, h);
    let p = okraj(st);
    let hore = panel.y + p + 1.32 * st.nadpis.velkost + r(24.0);
    let tlacidlo_h = r(72.0).max(1.32 * st.text.velkost + r(16.0));
    let dole = panel.y + panel.h - p - tlacidlo_h - r(24.0);
    let q = r(460.0).min((w - 2.0 * p) * 0.38).min(dole - hore);
    let qr = Obdlznik::novy(panel.x + w - p - q, hore, q, q);
    let stlpec = Obdlznik::novy(panel.x + p, hore, qr.x - r(48.0) - (panel.x + p), dole - hore);
    let stav_h = 2.0 * rozstup_riadkov(st.popis) + r(8.0);
    let stav = Obdlznik::novy(stlpec.x, dole - stav_h, stlpec.w, stav_h);
    let tw = r(360.0).min(stlpec.w);
    let tlacidlo = Obdlznik::novy(stlpec.x, panel.y + panel.h - p - tlacidlo_h, tw, tlacidlo_h);
    RozlozenieFotiek { panel, stlpec, qr, stav, tlacidlo }
}

/// Obrazovka **Poslať fotky z telefónu**.
#[derive(Debug, Clone)]
pub struct ObrazovkaFotiek {
    stupnica: StupnicaTv,
    roz: RozlozenieFotiek,
    adresa: Option<String>,
    kod: Option<String>,
    qr: Option<KodQr>,
    minut: u32,
    stav: StavFotiek,
    pocty: PoctyFotiek,
    prehlad: Option<PrehladPrenosu>,
    zmazane: Option<(u64, u64)>,
}

impl ObrazovkaFotiek {
    /// Nová obrazovka – kým hostiteľ nepošle kód, ukazuje „Pripravujem adresu a kód…“.
    pub fn nova(st: StupnicaTv) -> ObrazovkaFotiek {
        ObrazovkaFotiek {
            stupnica: st,
            roz: rozlozenie(&st),
            adresa: None,
            kod: None,
            qr: None,
            minut: 0,
            stav: StavFotiek::Spustam,
            pocty: PoctyFotiek::default(),
            prehlad: None,
            zmazane: None,
        }
    }

    pub fn stav(&self) -> StavFotiek {
        self.stav
    }

    pub fn pocty(&self) -> PoctyFotiek {
        self.pocty
    }

    /// Kód na obrazovke (skúšky).
    pub fn kod(&self) -> Option<&str> {
        self.kod.as_deref()
    }

    /// Kód QR na obrazovke (skúšky).
    pub fn qr(&self) -> Option<&KodQr> {
        self.qr.as_ref()
    }

    fn cela() -> Option<Obdlznik> {
        Some(Obdlznik::novy(0.0, 0.0, W, H))
    }

    fn tlacidlo(&self) -> &'static str {
        match self.stav {
            StavFotiek::Vyprsal | StavFotiek::Zablokovane => "nastavenia.api.novy_kod",
            StavFotiek::BezSiete | StavFotiek::BezKarty => "nastavenia.api.znova",
            _ if self.pocty.pridanych + self.pocty.rovnakych > 0 => "nastavenia.api.hotovo",
            _ => "nastavenia.api.zavriet",
        }
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostFotiek) -> OdozvaFotiek {
        let nic = OdozvaFotiek::default();
        let cela = OdozvaFotiek { prikaz: None, prekresli: Self::cela() };
        match u {
            UdalostFotiek::Kod { adresa, kod, minut } => {
                // úroveň M (15 % poškodenia) – adresa s kódom je verzia 3 (29 × 29 modulov), na TV ľahko čitateľná
                self.qr = obsah_qr(&adresa, &kod).and_then(|t| zakoduj(t.as_bytes(), Uroven::M).ok());
                self.adresa = Some(adresa);
                self.kod = Some(kod);
                self.minut = minut;
                self.stav = StavFotiek::Caka;
                cela
            }
            UdalostFotiek::Stav(s) => {
                if s == self.stav {
                    return nic;
                }
                self.stav = s;
                if matches!(s, StavFotiek::BezSiete | StavFotiek::BezKarty | StavFotiek::Spustam) {
                    self.adresa = None;
                    self.kod = None;
                    self.qr = None;
                }
                cela
            }
            UdalostFotiek::Pocty(p) => {
                if p == self.pocty {
                    return nic;
                }
                // tlačidlo sa mení zo „Zavrieť“ na „Hotovo“ – celá obrazovka (len raz, inak riadok stavu)
                let prva = self.pocty.pridanych + self.pocty.rovnakych == 0 && p.pridanych + p.rovnakych > 0;
                self.pocty = p;
                if matches!(self.stav, StavFotiek::ZlyKod(_)) {
                    self.stav = StavFotiek::Caka;
                    return cela;
                }
                if prva { cela } else { OdozvaFotiek { prikaz: None, prekresli: Some(self.roz.stav) } }
            }
            UdalostFotiek::Prehlad(p) => {
                if self.prehlad == Some(p) {
                    return nic;
                }
                self.prehlad = Some(p);
                OdozvaFotiek { prikaz: None, prekresli: Some(self.roz.stav) }
            }
            UdalostFotiek::Zmazane(s, b) => {
                self.zmazane = Some((s, b));
                OdozvaFotiek { prikaz: None, prekresli: Some(self.roz.stav) }
            }
            UdalostFotiek::Minut(m) => {
                let zmena = m != self.minut;
                self.minut = m;
                if !zmena || self.kod.is_none() {
                    return nic;
                }
                OdozvaFotiek { prikaz: None, prekresli: Some(self.roz.stav) }
            }
            UdalostFotiek::Kluc(Kluc::Spat) => {
                OdozvaFotiek { prikaz: Some(PrikazFotiek::Zavriet), prekresli: None }
            }
            UdalostFotiek::Kluc(Kluc::Ok) => {
                let prikaz = match self.stav {
                    StavFotiek::Vyprsal
                    | StavFotiek::Zablokovane
                    | StavFotiek::BezSiete
                    | StavFotiek::BezKarty => PrikazFotiek::NovyKod,
                    _ => PrikazFotiek::Zavriet,
                };
                OdozvaFotiek { prikaz: Some(prikaz), prekresli: None }
            }
            UdalostFotiek::Kluc(_) => nic,
        }
    }

    /// Text prehľadu pred prenosom: „Vybrané: 412 súborov, 2,8 GB · voľné 11,4 GB · ostane 8,6 GB“.
    fn text_prehladu(&self, j: texty::Jazyk) -> String {
        let Some(p) = self.prehlad else { return String::new() };
        let mut casti = vec![texty::text_s(
            j,
            "fotky_tel.vybrane",
            &[("n", &p.suborov.to_string()), ("velkost", &velkost(j, p.bajtov))],
        )];
        if p.preskocit > 0 {
            casti.push(texty::text_s(j, "fotky_tel.preskoci", &[("n", &p.preskocit.to_string())]));
        }
        if let Some(v) = p.volne {
            casti.push(texty::text_s(j, "fotky_tel.volne", &[("velkost", &velkost(j, v))]));
            match v.checked_sub(p.bajtov) {
                Some(o) => casti.push(texty::text_s(j, "fotky_tel.ostane", &[("velkost", &velkost(j, o))])),
                None => casti.push(texty::text(j, "fotky_tel.nezmesti").to_string()),
            }
        }
        casti.join(" · ")
    }

    /// Text riadka počtov (prázdny, kým neprišiel súbor).
    fn text_poctov(&self, j: texty::Jazyk) -> String {
        let p = self.pocty;
        let mut casti = Vec::new();
        if p.pridanych > 0 || p.rovnakych > 0 {
            casti.push(texty::text_s(
                j,
                "fotky_tel.prijate",
                &[("n", &p.pridanych.to_string()), ("velkost", &velkost(j, p.bajtov))],
            ));
        }
        if p.rovnakych > 0 {
            casti.push(texty::text_s(j, "fotky_tel.rovnake", &[("n", &p.rovnakych.to_string())]));
        }
        if p.odmietnutych > 0 {
            casti.push(texty::text_s(j, "fotky_tel.odmietnute", &[("n", &p.odmietnutych.to_string())]));
        }
        if let Some((s, b)) = self.zmazane {
            casti.push(texty::text_s(
                j,
                "fotky_tel.zmazane",
                &[("n", &s.to_string()), ("velkost", &velkost(j, b))],
            ));
        }
        casti.join(" · ")
    }

    /// Nakreslí obrazovku v mierke `mierka` (1 = 1920 × 1080, 2 = 4K).
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        let pn = ro.panel;
        let p = okraj(st);
        prvky_tv::panel(&mut k, t, pn.x, pn.y, pn.w, pn.h, None, st.text);
        let z = pn.y + p + st.nadpis.velkost;
        let nadpis = texty::text(j, "fotky_tel.nadpis");
        k.text(&skrat(&k, nadpis, pn.w - 2.0 * p, st.nadpis), pn.x + p, z, st.nadpis, t.text);
        let s = ro.stlpec;
        // zalomený text najviac `najviac` riadkov, nie pod hranicu `dole`; vráti ďalšie y (účarie)
        let pis = |k: &mut Kreslic, text: &str, y0: f32, rez: Rez, farba, najviac: usize, dole: f32| -> f32 {
            let mut y = y0;
            for riadok in prvky_tv::zalom(k, text, s.w, rez).into_iter().take(najviac) {
                if y > dole {
                    break;
                }
                let riadok = skrat(k, &riadok, s.w, rez);
                k.text(&riadok, s.x, y, rez, farba);
                y += rozstup_riadkov(rez);
            }
            y
        };
        let dole = ro.stav.y - r(8.0);
        match (&self.adresa, &self.kod) {
            (Some(adresa), Some(kod))
                if !matches!(self.stav, StavFotiek::Vyprsal | StavFotiek::Zablokovane) =>
            {
                let mut y = s.y + st.text.velkost;
                y = pis(&mut k, texty::text(j, "fotky_tel.krok1"), y, st.text, t.text, 2, dole);
                y = pis(&mut k, texty::text(j, "fotky_tel.krok2"), y + r(8.0), st.text, t.text, 2, dole);
                // dlaždice kódu (pri veľkom písme nižšie)
                let kod_h = if st.mierka > crate::domov::MIERKA_RIADKOV { r(96.0) } else { r(128.0) };
                let ko = Obdlznik::novy(s.x, y - st.text.velkost + r(16.0), s.w.min(r(720.0)), kod_h);
                if ko.y + ko.h < dole {
                    crate::s3::parovanie::dlazdice_kodu(&mut k, v, st, kod, ko);
                    y = ko.y + ko.h + r(16.0) + st.text.velkost;
                }
                if y <= dole {
                    k.text(&skrat(&k, adresa, s.w, st.text), s.x, y, st.text, t.akcent_v_texte);
                    y += rozstup_riadkov(st.text) + r(8.0);
                }
                pis(&mut k, texty::text(j, "fotky_tel.krok3"), y, st.popis, t.text_druhy, 2, dole);
                if let Some(q) = &self.qr {
                    crate::s3::prepojenie::kresli_qr(&mut k, q, ro.qr, mierka);
                    let pod = texty::text(j, "s3.prepojenie.qr");
                    let zq = ro.qr.y + ro.qr.h + r(16.0) + st.popis.velkost;
                    if zq <= pn.y + pn.h - p {
                        k.text_v_strede(
                            &skrat(&k, pod, ro.qr.w, st.popis),
                            ro.qr.x,
                            ro.qr.w,
                            zq,
                            st.popis,
                            t.text_druhy,
                        );
                    }
                }
            }
            _ => {
                let kluc = match self.stav {
                    StavFotiek::BezSiete => "nastavenia.api.bez_siete",
                    StavFotiek::BezKarty => "fotky_tel.bez_karty",
                    StavFotiek::Vyprsal => "nastavenia.api.vyprsal",
                    StavFotiek::Zablokovane => "nastavenia.api.zablokovane",
                    _ => "nastavenia.api.spustam",
                };
                let farba = if matches!(self.stav, StavFotiek::Zablokovane) { t.chyba } else { t.text };
                pis(&mut k, texty::text(j, kluc), s.y + st.text.velkost, st.text, farba, 4, dole);
            }
        }
        // riadok stavu: prehľad pred prenosom (kým neprišiel súbor), počty (úspech) a platnosť / nesprávny kód
        let so = ro.stav;
        let pocty = self.text_poctov(j);
        let mut y = so.y + st.popis.velkost;
        if !pocty.is_empty() {
            k.text(&skrat(&k, &pocty, so.w, st.popis), so.x, y, st.popis, t.uspech);
        } else {
            let p = self.text_prehladu(j);
            k.text(&skrat(&k, &p, so.w, st.popis), so.x, y, st.popis, t.text);
        }
        y += rozstup_riadkov(st.popis);
        let platnost = match self.stav {
            StavFotiek::ZlyKod(n) => {
                Some((texty::text_s(j, "nastavenia.api.zly_kod", &[("n", &n.to_string())]), t.chyba))
            }
            StavFotiek::Caka if self.kod.is_some() && self.minut > 1 => Some((
                texty::text_s(j, "nastavenia.api.plati_min", &[("min", &self.minut.to_string())]),
                t.text_druhy,
            )),
            StavFotiek::Caka if self.kod.is_some() => {
                Some((texty::text(j, "nastavenia.api.plati_menej").to_string(), t.text_druhy))
            }
            _ => None,
        };
        if let Some((text, farba)) = platnost {
            k.text(&skrat(&k, &text, so.w, st.popis), so.x, y, st.popis, farba);
        }
        // jediné tlačidlo (zamerané)
        let b = ro.tlacidlo;
        k.obdlznik(b.x, b.y, b.w, b.h, b.h / 2.0, zmiesaj(t.plocha_vyssia, t.akcent, 70));
        let popis = texty::text(j, self.tlacidlo());
        k.text_v_strede(
            &skrat(&k, popis, b.w - r(24.0), st.text),
            b.x,
            b.w,
            zakladna_v_strede(b.y, b.h, st.text),
            st.text,
            t.text,
        );
        prvky_tv::zameranie(&mut k, t, b.x, b.y, b.w, b.h, b.h / 2.0);
        k
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::texty::Jazyk;

    fn s_kodom() -> ObrazovkaFotiek {
        let mut o = ObrazovkaFotiek::nova(StupnicaTv::REFERENCNA);
        o.udalost(UdalostFotiek::Kod {
            adresa: "http://192.168.1.5".into(),
            kod: "123 456".into(),
            minut: 10,
        });
        o
    }

    #[test]
    fn h429_obsah_qr_s_kodom_za_mriezkou() {
        assert_eq!(
            obsah_qr("http://192.168.1.5", "123 456").as_deref(),
            Some("http://192.168.1.5/#k=123456")
        );
        assert_eq!(
            obsah_qr("http://10.0.0.7:8080/", "000-111").as_deref(),
            Some("http://10.0.0.7:8080/#k=000111")
        );
        assert_eq!(obsah_qr("", "123456"), None);
        let o = s_kodom();
        assert_eq!(o.kod(), Some("123 456"));
        let q = o.qr().expect("kód QR");
        assert!(q.verzia <= 4, "malá verzia – veľké moduly na TV: {}", q.verzia);
    }

    #[test]
    fn h429_prehlad_a_velkosti() {
        assert_eq!(velkost(Jazyk::Sk, 812 << 20), "812\u{a0}MB");
        assert_eq!(velkost(Jazyk::Sk, (28 << 30) / 10), "2,8\u{a0}GB");
        assert_eq!(velkost(Jazyk::En, (28 << 30) / 10), "2.8\u{a0}GB");
        let mut o = s_kodom();
        let p = PrehladPrenosu {
            suborov: 412,
            bajtov: 3 << 30,
            preskocit: 5,
            odmietnut: 0,
            volne: Some(11 << 30),
        };
        assert_eq!(o.udalost(UdalostFotiek::Prehlad(p)).prekresli, Some(o.roz.stav));
        assert_eq!(
            o.text_prehladu(Jazyk::Sk),
            "Vybrané: 412 súborov, 3,0\u{a0}GB · preskočí sa: 5 · voľné 11\u{a0}GB · ostane 8,0\u{a0}GB"
        );
        o.udalost(UdalostFotiek::Prehlad(PrehladPrenosu { volne: Some(1 << 30), ..p }));
        assert!(o.text_prehladu(Jazyk::Sk).ends_with("nezmestí sa celé"));
    }

    #[test]
    fn h429_stavy_pocty_a_prikazy() {
        let mut o = ObrazovkaFotiek::nova(StupnicaTv::REFERENCNA);
        assert_eq!(o.stav(), StavFotiek::Spustam);
        assert_eq!(o.udalost(UdalostFotiek::Kluc(Kluc::Ok)).prikaz, Some(PrikazFotiek::Zavriet));
        let mut o = s_kodom();
        assert_eq!(o.stav(), StavFotiek::Caka);
        // odpočet: rovnaká minúta nič, inak len riadok stavu
        assert_eq!(o.udalost(UdalostFotiek::Minut(10)).prekresli, None);
        assert_eq!(o.udalost(UdalostFotiek::Minut(9)).prekresli, Some(o.roz.stav));
        // prvá fotka – celá obrazovka (tlačidlo Hotovo), ďalšie len riadok stavu
        let p1 = PoctyFotiek { pridanych: 1, ..Default::default() };
        assert_eq!(o.udalost(UdalostFotiek::Pocty(p1)).prekresli, ObrazovkaFotiek::cela());
        assert_eq!(o.tlacidlo(), "nastavenia.api.hotovo");
        let p2 = PoctyFotiek { pridanych: 2, bajtov: 3 << 20, rovnakych: 1, odmietnutych: 1 };
        assert_eq!(o.udalost(UdalostFotiek::Pocty(p2)).prekresli, Some(o.roz.stav));
        assert_eq!(o.udalost(UdalostFotiek::Pocty(p2)).prekresli, None);
        assert_eq!(o.text_poctov(Jazyk::Sk), "Prijaté: 2 (3,0\u{a0}MB) · už na karte: 1 · neprijaté: 1");
        // nesprávny kód, potom fotka (iný telefón so správnym kódom) – späť na čakanie
        o.udalost(UdalostFotiek::Stav(StavFotiek::ZlyKod(4)));
        o.udalost(UdalostFotiek::Pocty(PoctyFotiek { pridanych: 3, ..p2 }));
        assert_eq!(o.stav(), StavFotiek::Caka);
        assert_eq!(o.udalost(UdalostFotiek::Kluc(Kluc::Dole)), OdozvaFotiek::default());
        assert_eq!(o.udalost(UdalostFotiek::Kluc(Kluc::Ok)).prikaz, Some(PrikazFotiek::Zavriet));
        assert_eq!(o.udalost(UdalostFotiek::Kluc(Kluc::Spat)).prikaz, Some(PrikazFotiek::Zavriet));
        for s in [StavFotiek::Vyprsal, StavFotiek::Zablokovane, StavFotiek::BezSiete, StavFotiek::BezKarty] {
            let mut o = s_kodom();
            o.udalost(UdalostFotiek::Stav(s));
            assert_eq!(o.udalost(UdalostFotiek::Kluc(Kluc::Ok)).prikaz, Some(PrikazFotiek::NovyKod), "{s:?}");
        }
        let mut o = s_kodom();
        o.udalost(UdalostFotiek::Stav(StavFotiek::BezSiete));
        assert_eq!(o.kod(), None);
        assert!(o.qr().is_none());
    }

    /// Kreslenie vo všetkých stavoch a jazykoch, aj pri veľkom písme (bez paniky, texty z katalógu).
    #[test]
    fn h429_kreslenie_vsetkych_stavov() {
        use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};
        for j in [Jazyk::Cs, Jazyk::Sk, Jazyk::En] {
            let v = Vzhlad { tema: &orchidea_vzhlad::tema::NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
            let mut stupnice = vec![StupnicaTv::REFERENCNA];
            stupnice.extend(
                VelkostPisma::VSETKY
                    .iter()
                    .map(|&vp| StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, vp))),
            );
            for st in stupnice {
                let mut o = ObrazovkaFotiek::nova(st);
                let _ = o.kresli(&v, 1.0);
                o.udalost(UdalostFotiek::Kod {
                    adresa: "http://192.168.100.200:8080".into(),
                    kod: "123 456".into(),
                    minut: 10,
                });
                o.udalost(UdalostFotiek::Prehlad(PrehladPrenosu {
                    suborov: 412,
                    bajtov: 3 << 30,
                    preskocit: 2,
                    odmietnut: 1,
                    volne: Some(11 << 30),
                }));
                let _ = o.kresli(&v, 1.0);
                o.udalost(UdalostFotiek::Pocty(PoctyFotiek {
                    pridanych: 12,
                    bajtov: 1 << 30,
                    rovnakych: 2,
                    odmietnutych: 1,
                }));
                o.udalost(UdalostFotiek::Zmazane(124, 812 << 20));
                let _ = o.kresli(&v, 1.0);
                for s in [
                    StavFotiek::ZlyKod(3),
                    StavFotiek::Vyprsal,
                    StavFotiek::Zablokovane,
                    StavFotiek::BezKarty,
                    StavFotiek::BezSiete,
                ] {
                    o.udalost(UdalostFotiek::Stav(s));
                    let _ = o.kresli(&v, 1.0);
                }
            }
        }
    }
}

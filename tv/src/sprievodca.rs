//! **Sprievodca prvým štartom** (fronta C bod 2; posudok Fable 25. 12.: „chýba krátky sprievodca – tri obrazovky:
//! Vidíte tento riadok dobre? (veľkosť písma), Vidíte celý rámik? (okraje TV – voľba existuje, len je skrytá),
//! Toto je Domov, toto Späť“).
//!
//! - **Krok 1 – veľkosť písma:** ◀ ▶ menia veľkosť písma naživo (hostiteľ prepočíta stupnicu a nakreslí znova –
//!   [`AkciaSprievodcu::VelkostPisma`]), OK ďalej.
//! - **Krok 2 – okraje TV:** rámik po okraji obrazu so zvýraznenými rohmi (ako kalibrácia v Nastaveniach, H208);
//!   šípky ho posúvajú, 0 alebo Ponuka vráti automatické okraje, OK ďalej, Späť na krok 1.
//! - **Krok 3 – ovládač v skratke:** OK, Späť, Domov, šípky, Ponuka; OK = hotovo ([`AkciaSprievodcu::Hotovo`] –
//!   hostiteľ uloží okraje, ak sa zmenili), Späť na krok 2.
//!
//! Sprievodca nič neukladá ani neposiela – voľby uloží hostiteľ (ako z Nastavení). Kreslí sa len po klávese.

use crate::kreslenie::Vzhlad;
use crate::napoveda::{self, Tlacidlo};
use crate::navigacia::Obdlznik;
use crate::texty;
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{OkrajeTv, R_VELKE, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv;

/// Výška plochy obrazovky TV v bodoch návrhu.
const H: f32 = 1080.0;
/// Hrúbka rámika okrajov (ako v kalibrácii Nastavení).
const HRUBKA_RAMIKA: f32 = 6.0;
/// Počet krokov.
pub const KROKOV: usize = 3;

/// Texty sprievodcu (cs/sk/en).
pub const KATALOG: &[(&str, &str, &str, &str)] = &[
    ("sprievodca.krok", "Krok {n} z {z}", "Krok {n} z {z}", "Step {n} of {z}"),
    (
        "sprievodca.pismo.nadpis",
        "Čtete tento text pohodlně?",
        "Čítate tento text pohodlne?",
        "Is this text easy to read?",
    ),
    (
        "sprievodca.pismo.navod",
        "Šipkami doleva a doprava zvolte velikost písma, která se vám z gauče čte pohodlně.",
        "Šípkami doľava a doprava zvoľte veľkosť písma, ktorá sa vám z gauča číta pohodlne.",
        "Use the left and right arrows to pick a text size that is comfortable to read from your sofa.",
    ),
    (
        "sprievodca.pismo.ukazka",
        "Takto budou vypadat nápisy na celé obrazovce.",
        "Takto budú vyzerať nápisy na celej obrazovke.",
        "This is how text will look on every screen.",
    ),
    (
        "sprievodca.okraje.nadpis",
        "Vidíte celý rámeček?",
        "Vidíte celý rámik?",
        "Can you see the whole frame?",
    ),
    (
        "sprievodca.okraje.navod",
        "Všechny čtyři rohy mají být vidět u okraje obrazovky. Když některý chybí, posuňte rámeček šipkami.",
        "Všetky štyri rohy majú byť vidieť pri okraji obrazovky. Ak niektorý chýba, posuňte rámik šípkami.",
        "All four corners should be visible at the edge of the screen. If one is missing, move the frame with the arrows.",
    ),
    (
        "sprievodca.okraje.auto",
        "Nula nebo Nabídka vrátí automatické okraje.",
        "Nula alebo Ponuka vráti automatické okraje.",
        "Zero or Menu restores automatic edges.",
    ),
    ("sprievodca.ovladac.nadpis", "Ovladač ve zkratce", "Ovládač v skratke", "The remote in brief"),
    ("sprievodca.ovladac.ok", "otevřít, potvrdit", "otvoriť, potvrdiť", "open, confirm"),
    ("sprievodca.ovladac.spat", "o krok zpět", "o krok späť", "one step back"),
    (
        "sprievodca.ovladac.domov",
        "kdykoli zpět na Domov",
        "kedykoľvek späť na Domov",
        "back Home at any time",
    ),
    ("sprievodca.ovladac.sipky", "pohyb po obrazovce", "pohyb po obrazovke", "move around the screen"),
    ("sprievodca.ovladac.ponuka", "oblíbené", "obľúbené", "favourites"),
    (
        "sprievodca.ovladac.zaver",
        "Písmo a okraje změníte kdykoli v Nastaveních.",
        "Písmo a okraje zmeníte kedykoľvek v Nastaveniach.",
        "You can change text size and edges any time in Settings.",
    ),
];

/// Krok sprievodcu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KrokSprievodcu {
    Pismo,
    Okraje,
    Ovladac,
}

impl KrokSprievodcu {
    /// Poradie od 1.
    pub fn cislo(self) -> usize {
        match self {
            KrokSprievodcu::Pismo => 1,
            KrokSprievodcu::Okraje => 2,
            KrokSprievodcu::Ovladac => 3,
        }
    }
}

/// Čo má hostiteľ urobiť po klávese.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AkciaSprievodcu {
    Nic,
    /// nakresliť znova (iný krok, posunutý rámik)
    Prekresli,
    /// iná veľkosť písma – prepočítať stupnicu, uložiť a nakresliť znova
    VelkostPisma(VelkostPisma),
    /// sprievodca skončil – okraje uložiť, ak sa zmenili ([`Sprievodca::okraje_zmenene`])
    Hotovo,
}

/// Sprievodca prvým štartom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sprievodca {
    krok: KrokSprievodcu,
    velkost: VelkostPisma,
    okraje: OkrajeTv,
    automaticke: OkrajeTv,
    okraje_zmenene: bool,
}

impl Sprievodca {
    /// `velkost` a `okraje` – terajšie (okraje podľa EDID alebo kalibrácie); 0 alebo Ponuka vráti `okraje`.
    pub fn novy(velkost: VelkostPisma, okraje: OkrajeTv) -> Sprievodca {
        Sprievodca {
            krok: KrokSprievodcu::Pismo,
            velkost,
            okraje,
            automaticke: okraje,
            okraje_zmenene: false,
        }
    }

    pub fn krok(&self) -> KrokSprievodcu {
        self.krok
    }

    pub fn velkost(&self) -> VelkostPisma {
        self.velkost
    }

    pub fn okraje(&self) -> OkrajeTv {
        self.okraje
    }

    /// Okraje sa v kroku 2 zmenili (hostiteľ ich uloží ako kalibráciu z Nastavení).
    pub fn okraje_zmenene(&self) -> bool {
        self.okraje_zmenene
    }

    pub fn kluc(&mut self, k: Kluc) -> AkciaSprievodcu {
        match self.krok {
            KrokSprievodcu::Pismo => {
                let i = VelkostPisma::VSETKY.iter().position(|v| *v == self.velkost).unwrap_or(1);
                let n = match k {
                    Kluc::Vlavo | Kluc::Hore => i.checked_sub(1),
                    Kluc::Vpravo | Kluc::Dole => (i + 1 < VelkostPisma::VSETKY.len()).then_some(i + 1),
                    Kluc::Ok => {
                        self.krok = KrokSprievodcu::Okraje;
                        return AkciaSprievodcu::Prekresli;
                    }
                    _ => None,
                };
                match n {
                    Some(n) => {
                        self.velkost = VelkostPisma::VSETKY[n];
                        AkciaSprievodcu::VelkostPisma(self.velkost)
                    }
                    None => AkciaSprievodcu::Nic,
                }
            }
            KrokSprievodcu::Okraje => {
                let (o, krok) = (self.okraje, OkrajeTv::KROK);
                // ako kalibrácia v Nastaveniach (H208): ▶ ◀ rámik širší / užší, ▲ ▼ vyšší / nižší
                let nove = match k {
                    Kluc::Vpravo => OkrajeTv { x: o.x.saturating_sub(krok), ..o },
                    Kluc::Vlavo => OkrajeTv { x: o.x + krok, ..o }.obmedz(),
                    Kluc::Hore => OkrajeTv { y: o.y.saturating_sub(krok), ..o },
                    Kluc::Dole => OkrajeTv { y: o.y + krok, ..o }.obmedz(),
                    Kluc::Cislica(0) | Kluc::Ponuka => self.automaticke,
                    Kluc::Ok => {
                        self.krok = KrokSprievodcu::Ovladac;
                        return AkciaSprievodcu::Prekresli;
                    }
                    Kluc::Spat => {
                        self.krok = KrokSprievodcu::Pismo;
                        return AkciaSprievodcu::Prekresli;
                    }
                    _ => return AkciaSprievodcu::Nic,
                };
                if nove == o {
                    return AkciaSprievodcu::Nic;
                }
                self.okraje = nove;
                self.okraje_zmenene = nove != self.automaticke;
                AkciaSprievodcu::Prekresli
            }
            KrokSprievodcu::Ovladac => match k {
                Kluc::Ok => AkciaSprievodcu::Hotovo,
                Kluc::Spat => {
                    self.krok = KrokSprievodcu::Okraje;
                    AkciaSprievodcu::Prekresli
                }
                _ => AkciaSprievodcu::Nic,
            },
        }
    }

    /// Riadok nápovedy podľa kroku.
    pub fn riadok_napovedy(&self) -> Vec<(Tlacidlo, &'static str)> {
        match self.krok {
            KrokSprievodcu::Pismo => {
                vec![(Tlacidlo::VlavoVpravo, "napoveda.zmenit"), (Tlacidlo::Ok, "napoveda.dalej")]
            }
            KrokSprievodcu::Okraje => vec![
                (Tlacidlo::Sipky, "napoveda.posunut"),
                (Tlacidlo::Ok, "napoveda.dalej"),
                (Tlacidlo::Spat, "napoveda.spat"),
            ],
            KrokSprievodcu::Ovladac => {
                vec![(Tlacidlo::Ok, "napoveda.hotovo"), (Tlacidlo::Spat, "napoveda.spat")]
            }
        }
    }

    /// Karta kroku (v strede plochy `sirka` × 1080).
    pub fn oblast(&self, st: &StupnicaTv, sirka: f32) -> Obdlznik {
        let r = |b: f32| st.rozmer(b);
        let w = r(1320.0).max(1100.0).min(sirka - 2.0 * st.okraj_x());
        let h = (H - 2.0 * st.okraj_y()).min(r(820.0).max(H * 0.65));
        let (mut x, mut y) = ((sirka - w) / 2.0, (H - h) / 2.0);
        if self.krok == KrokSprievodcu::Okraje {
            // karta vnútri rámika (aj pri najväčšom orezaní)
            let d = HRUBKA_RAMIKA + 64.0 + 24.0;
            let (ox, oy) = (self.okraje.x as f32 + d, self.okraje.y as f32 + d);
            let (w2, h2) = (w.min(sirka - 2.0 * ox), h.min(H - 2.0 * oy));
            x = (sirka - w2) / 2.0;
            y = (H - h2) / 2.0;
            return Obdlznik { x, y, w: w2, h: h2 };
        }
        x = x.max(0.0);
        y = y.max(0.0);
        Obdlznik { x, y, w, h }
    }

    /// Celá obrazovka kroku na plátne plochy `sirka` × 1080.
    pub fn kresli(&self, k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, sirka: f32) {
        let (t, j) = (v.tema, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        k.obdlznik(0.0, 0.0, sirka, H, 0.0, t.okolie);
        if self.krok == KrokSprievodcu::Okraje {
            kresli_ramik(k, t.akcent, self.okraje, sirka);
        }
        let o = self.oblast(st, sirka);
        k.tien(o.x, o.y, o.w, o.h, R_VELKE, 32.0, t.tien.max(6));
        k.obdlznik(o.x, o.y, o.w, o.h, R_VELKE, t.plocha_vyssia);
        let p = r(48.0);
        let (x0, x1) = (o.x + p, o.x + o.w - p);
        let w = x1 - x0;
        // krok (popis) nad nadpisom, nápoveda vpravo v riadku nadpisu
        let zk = o.y + p + HORE * st.popis.velkost;
        let krok = texty::text_s(
            j,
            "sprievodca.krok",
            &[("n", &self.krok.cislo().to_string()), ("z", &KROKOV.to_string())],
        );
        k.text(&krok, x0, zk, st.popis, t.text_druhy);
        let zn = zk - DOLE * st.popis.velkost + r(8.0) + HORE * st.nadpis.velkost;
        let kl_nadpisu = match self.krok {
            KrokSprievodcu::Pismo => "sprievodca.pismo.nadpis",
            KrokSprievodcu::Okraje => "sprievodca.okraje.nadpis",
            KrokSprievodcu::Ovladac => "sprievodca.ovladac.nadpis",
        };
        let polozky = self.riadok_napovedy();
        let wn = napoveda::sirka_riadku_pri_nadpise(k, j, st, &polozky);
        let text_nadpisu = texty::text(j, kl_nadpisu);
        let mut dno = o.y + o.h - p;
        // nápoveda vpravo v riadku nadpisu; keď sa nadpis s ňou nezmestí, nápoveda ide na spodok karty
        let pri_nadpise = k.sirka(text_nadpisu, st.nadpis) + r(32.0) + wn <= w;
        // nadpis celý – pri úzkej karte a veľkom písme zalomený
        let riadky_nadpisu = prvky_tv::zalom(k, text_nadpisu, w, st.nadpis);
        let mut zn = zn;
        for (i, riadok) in riadky_nadpisu.iter().enumerate() {
            if i > 0 {
                zn += prvky_tv::rozstup_riadkov(st.nadpis);
            }
            k.text(riadok, x0, zn, st.nadpis, t.text);
        }
        if pri_nadpise {
            let x_nap = x0 + k.sirka(text_nadpisu, st.nadpis) + r(32.0);
            napoveda::kresli_pri_nadpise(k, v, st, x_nap, x1, zn, st.nadpis, &polozky);
        } else {
            let p: Vec<orchidea_vzhlad::napoveda::Polozka> = polozky
                .iter()
                .map(|(tl, kl)| orchidea_vzhlad::napoveda::Polozka::nova(*tl, texty::text(j, kl)))
                .collect();
            let z = orchidea_vzhlad::napoveda::zakladna_v_pase(st, dno);
            orchidea_vzhlad::napoveda::kresli(
                k,
                t,
                st,
                x0,
                x1,
                z,
                &p,
                orchidea_vzhlad::napoveda::Zarovnanie::Vpravo,
            );
            dno -= napoveda::vyska_pasu(st) + r(16.0);
        }
        let mut y = zn - DOLE * st.nadpis.velkost + r(32.0);
        match self.krok {
            KrokSprievodcu::Pismo => self.kresli_pismo(k, v, st, (x0, w), &mut y, dno),
            KrokSprievodcu::Okraje => {
                for kl in ["sprievodca.okraje.navod", "sprievodca.okraje.auto"] {
                    odsek(k, texty::text(j, kl), (x0, w), &mut y, dno, st.text, t.text);
                    y += r(16.0);
                }
                let hodnoty = texty::text_s(
                    j,
                    "nastavenia.okraje.hodnoty",
                    &[("x", &self.okraje.x.to_string()), ("y", &self.okraje.y.to_string())],
                );
                odsek(k, &hodnoty, (x0, w), &mut y, dno, st.popis, t.text_druhy);
            }
            KrokSprievodcu::Ovladac => {
                use orchidea_vzhlad::napoveda as vn;
                let klavesy = [
                    (Tlacidlo::Ok, "sprievodca.ovladac.ok"),
                    (Tlacidlo::Spat, "sprievodca.ovladac.spat"),
                    (Tlacidlo::Domov, "sprievodca.ovladac.domov"),
                    (Tlacidlo::Sipky, "sprievodca.ovladac.sipky"),
                    (Tlacidlo::Ponuka, "sprievodca.ovladac.ponuka"),
                ];
                // klávesy v stĺpci, texty zarovnané za nimi; pri nedostatku miesta tesnejšie, potom v dvoch stĺpcoch
                let kh = vn::vyska_klavesy(st);
                let kw = klavesy.iter().map(|(tl, _)| vn::sirka_klavesy(k, st, *tl)).fold(0.0, f32::max);
                let zakladny = kh.max(prvky_tv::rozstup_riadkov(st.text));
                let n = klavesy.len() as f32;
                let (stlpcov, rh) = if y + n * (zakladny + r(20.0)) <= dno + 0.5 {
                    (1, zakladny + r(20.0))
                } else if y + n * (zakladny + r(4.0)) <= dno + 0.5 {
                    (1, zakladny + r(4.0))
                } else {
                    (2, zakladny + r(12.0))
                };
                let radov = klavesy.len().div_ceil(stlpcov);
                let medzera = r(32.0);
                let ws = (w - (stlpcov - 1) as f32 * medzera) / stlpcov as f32;
                for (i, (tl, kl)) in klavesy.iter().enumerate() {
                    let (c, rad) = (i / radov, i % radov);
                    let yy = y + rad as f32 * rh;
                    if yy + rh > dno + 0.5 {
                        continue;
                    }
                    let xs = x0 + c as f32 * (ws + medzera);
                    let kwi = vn::sirka_klavesy(k, st, *tl);
                    vn::klavesa(k, t, st, *tl, xs + (kw - kwi) / 2.0, yy + (rh - kh) / 2.0, kwi, kh);
                    let tx = xs + kw + r(24.0);
                    let text = prvky_tv::skrat_na(k, texty::text(j, kl), xs + ws - tx, st.text);
                    k.text(&text, tx, zakladna_v_strede(yy, rh, st.text), st.text, t.text);
                }
                y += radov as f32 * rh;
                y += r(16.0);
                odsek(
                    k,
                    texty::text(j, "sprievodca.ovladac.zaver"),
                    (x0, w),
                    &mut y,
                    dno,
                    st.popis,
                    t.text_druhy,
                );
            }
        }
    }

    /// Krok 1: návod, ukážka a voľby veľkosti (štyri pilulky v rade, pri väčšom písme 2 × 2).
    fn kresli_pismo(
        &self,
        k: &mut Kreslic,
        v: &Vzhlad,
        st: &StupnicaTv,
        (x0, w): (f32, f32),
        y: &mut f32,
        dno: f32,
    ) {
        let (t, j) = (v.tema, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let mena: Vec<&str> =
            VelkostPisma::VSETKY.iter().map(|v| texty::text(j, kluc_velkosti(*v))).collect();
        let najsirsie = mena.iter().map(|m| k.sirka(m, st.text)).fold(0.0, f32::max);
        let medzera = r(20.0);
        // štyri v rade, kým sa mená zmestia s malým odsadením; inak 2 × 2
        let stlpcov = if 4.0 * (najsirsie + 2.0 * r(16.0)) + 3.0 * medzera <= w { 4 } else { 2 };
        let ws = ((w - (stlpcov - 1) as f32 * medzera) / stlpcov as f32).min(najsirsie + 2.0 * r(40.0));
        let hp = (HORE - DOLE) * st.text.velkost + r(28.0);
        let vyska_volieb = (4 / stlpcov) as f32 * (hp + medzera);
        // návod len celý a len keď pod ním ostane miesto na voľby (malý TV, najväčšie písmo – voľby majú prednosť)
        let navod = prvky_tv::zalom(k, texty::text(j, "sprievodca.pismo.navod"), w, st.text);
        let vyska_navodu = navod.len() as f32 * prvky_tv::rozstup_riadkov(st.text) + r(32.0);
        if *y + vyska_navodu + vyska_volieb <= dno + 0.5 {
            odsek(k, texty::text(j, "sprievodca.pismo.navod"), (x0, w), y, dno, st.text, t.text);
            *y += r(32.0);
        }
        let vyber = zmiesaj(t.plocha_vyssia, t.akcent, 70);
        for (i, (velkost, meno)) in VelkostPisma::VSETKY.iter().zip(&mena).enumerate() {
            let (c, rad) = (i % stlpcov, i / stlpcov);
            let (x, yy) = (x0 + c as f32 * (ws + medzera), *y + rad as f32 * (hp + medzera));
            if yy + hp > dno + 0.5 {
                continue;
            }
            let zvolena = *velkost == self.velkost;
            k.obdlznik(x, yy, ws, hp, hp / 2.0, if zvolena { vyber } else { t.plocha });
            let m = prvky_tv::skrat_na(k, meno, ws - 2.0 * r(16.0), st.text);
            let mx = x + (ws - k.sirka(&m, st.text)) / 2.0;
            k.text(&m, mx, zakladna_v_strede(yy, hp, st.text), st.text, t.text);
            if zvolena {
                prvky_tv::zameranie(k, t, x, yy, ws, hp, hp / 2.0);
            }
        }
        *y += (4 / stlpcov) as f32 * (hp + medzera) + r(16.0);
        // ukážka až pod voľbami (pri najväčšom písme sa nemusí zmestiť – voľby sú dôležitejšie)
        odsek(k, texty::text(j, "sprievodca.pismo.ukazka"), (x0, w), y, dno, st.text, t.text);
    }
}

/// Kľúč krátkeho mena veľkosti písma (katalóg Nastavení).
fn kluc_velkosti(v: VelkostPisma) -> &'static str {
    match v {
        VelkostPisma::Mensie => "nastavenia.pismo.mensie",
        VelkostPisma::Bezne => "nastavenia.pismo.bezne",
        VelkostPisma::Vacsie => "nastavenia.pismo.vacsie",
        VelkostPisma::Najvacsie => "nastavenia.pismo.najvacsie",
    }
}

/// Zalomený odsek od `y` (posunie `y`); riadky, ktoré by prešli `dno`, sa nekreslia.
fn odsek(
    k: &mut Kreslic,
    text: &str,
    (x0, w): (f32, f32),
    y: &mut f32,
    dno: f32,
    rez: orchidea_vzhlad::miery::Rez,
    farba: u32,
) {
    let rh = prvky_tv::rozstup_riadkov(rez);
    for riadok in prvky_tv::zalom(k, text, w, rez) {
        if *y + rh > dno + 0.5 {
            return;
        }
        k.text(&riadok, x0, *y + HORE * rez.velkost, rez, farba);
        *y += rh;
    }
}

/// Rámik po hranici orezania so zvýraznenými rohmi (ako kalibrácia okrajov v Nastaveniach – H208).
fn kresli_ramik(k: &mut Kreslic, farba: u32, o: OkrajeTv, sirka: f32) {
    let (ox, oy) = (o.x as f32, o.y as f32);
    k.ram_dnu(ox, oy, sirka - 2.0 * ox, H - 2.0 * oy, 0.0, HRUBKA_RAMIKA, farba);
    let (a, hr) = (64.0, 2.0 * HRUBKA_RAMIKA);
    for (x0, y0, sx, sy) in [
        (ox, oy, 1.0, 1.0),
        (sirka - ox, oy, -1.0, 1.0),
        (ox, H - oy, 1.0, -1.0),
        (sirka - ox, H - oy, -1.0, -1.0),
    ] {
        let x = if sx > 0.0 { x0 } else { x0 - a };
        let y = if sy > 0.0 { y0 } else { y0 - hr };
        k.obdlznik(x, y, a, hr, 0.0, farba);
        let x = if sx > 0.0 { x0 } else { x0 - hr };
        let y = if sy > 0.0 { y0 } else { y0 - a };
        k.obdlznik(x, y, hr, a, 0.0, farba);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c2_kroky_a_klavesy() {
        let mut s = Sprievodca::novy(VelkostPisma::Bezne, OkrajeTv::ZIADNE);
        assert_eq!(s.krok(), KrokSprievodcu::Pismo);
        assert_eq!(s.kluc(Kluc::Vpravo), AkciaSprievodcu::VelkostPisma(VelkostPisma::Vacsie));
        assert_eq!(s.kluc(Kluc::Vpravo), AkciaSprievodcu::VelkostPisma(VelkostPisma::Najvacsie));
        assert_eq!(s.kluc(Kluc::Vpravo), AkciaSprievodcu::Nic, "na konci nič");
        assert_eq!(s.kluc(Kluc::Spat), AkciaSprievodcu::Nic, "z prvého kroku Späť nikam");
        assert_eq!(s.kluc(Kluc::Ok), AkciaSprievodcu::Prekresli);
        assert_eq!(s.krok(), KrokSprievodcu::Okraje);
        // rámik: ◀ užší (orezanie +4), ▶ späť; 0 vráti automatické
        assert_eq!(s.kluc(Kluc::Vlavo), AkciaSprievodcu::Prekresli);
        assert_eq!(s.okraje(), OkrajeTv { x: 4, y: 0 });
        assert!(s.okraje_zmenene());
        assert_eq!(s.kluc(Kluc::Vpravo), AkciaSprievodcu::Prekresli);
        assert!(!s.okraje_zmenene(), "späť na automatické");
        assert_eq!(s.kluc(Kluc::Vpravo), AkciaSprievodcu::Nic, "širší ako obraz nie");
        s.kluc(Kluc::Dole);
        s.kluc(Kluc::Dole);
        assert_eq!(s.okraje(), OkrajeTv { x: 0, y: 8 });
        assert_eq!(s.kluc(Kluc::Cislica(0)), AkciaSprievodcu::Prekresli);
        assert_eq!(s.okraje(), OkrajeTv::ZIADNE);
        s.kluc(Kluc::Hore);
        assert_eq!(s.kluc(Kluc::Spat), AkciaSprievodcu::Prekresli);
        assert_eq!(s.krok(), KrokSprievodcu::Pismo);
        s.kluc(Kluc::Ok);
        s.kluc(Kluc::Dole);
        s.kluc(Kluc::Ok);
        assert_eq!(s.krok(), KrokSprievodcu::Ovladac);
        assert_eq!(s.kluc(Kluc::Vlavo), AkciaSprievodcu::Nic);
        assert_eq!(s.kluc(Kluc::Ok), AkciaSprievodcu::Hotovo);
        assert!(s.okraje_zmenene() && s.okraje() == OkrajeTv { x: 0, y: 4 });
        assert_eq!(s.velkost(), VelkostPisma::Najvacsie);
    }

    #[test]
    fn c2_ramik_nepresiahne_najvacsie_orezanie() {
        let mut s = Sprievodca::novy(VelkostPisma::Bezne, OkrajeTv::NAJVIAC);
        s.kluc(Kluc::Ok);
        assert_eq!(s.kluc(Kluc::Vlavo), AkciaSprievodcu::Nic, "užší ako najväčšie orezanie nie");
        assert_eq!(s.kluc(Kluc::Dole), AkciaSprievodcu::Nic);
    }
}

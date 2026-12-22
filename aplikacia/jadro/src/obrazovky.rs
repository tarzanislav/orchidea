//! Obrazovky, ktoré má aplikácia navyše oproti TV: **časti ľavého menu** ([`Cast`], menu `orchidea_tv::lave_menu`),
//! **Domov aplikácie** (dlaždice Server médií, Živá TV, Nastavenia), **informačný panel** (stav časti s jedným
//! tlačidlom – „Zadať adresu“, „Spárovať“, „Pridať zdroj“) a **nastavenia aplikácie**. Kreslia sa prvkami TV
//! (`orchidea_vzhlad::prvky_tv`) v bodoch 1920 × 1080; obsah začína za ľavým menu (`lavy`).
//!
//! Každá obrazovka má model (zameranie, odozva na kláves a myš) oddelený od kreslenia – skúša sa bez okna.

use crate::texty::{text, text_s};
use orchidea_lokalizacia::Jazyk;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::lave_menu::{LaveMenu, PolozkaMenu};
use orchidea_tv::navigacia::Obdlznik;
use orchidea_tv::udalosti::{Kluc, Mys};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::ikony_aplikacii::Aplikacia;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{R_VELKE, StupnicaTv};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};

const W: f32 = crate::plocha::SIRKA_BODOV;
const H: f32 = crate::plocha::VYSKA_BODOV;

/// Časť aplikácie – položka ľavého menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cast {
    Domov,
    /// server médií S3
    S3,
    /// živá TV (IPTV)
    Iptv,
    Nastavenia,
}

impl Cast {
    pub const VSETKY: [Cast; 4] = [Cast::Domov, Cast::S3, Cast::Iptv, Cast::Nastavenia];
}

/// Ľavé menu aplikácie ako na TV: Domov | Server médií, Živá TV | Nastavenia dole (texty z katalógu TV).
pub fn menu(st: StupnicaTv, aktivna: Cast, s_nazvami: bool) -> LaveMenu<Cast> {
    let p = |id, ikona, kluc, skupina, dole| PolozkaMenu { id, ikona, kluc, skupina, dole };
    LaveMenu::nove(
        st,
        vec![
            p(Cast::Domov, Ikona::Domov, "menu.domov", 0, false),
            p(Cast::S3, Ikona::Film, "s3.domov.nadpis", 1, false),
            p(Cast::Iptv, Ikona::ZivaTv, "menu.ziva_tv", 1, false),
            p(Cast::Nastavenia, Ikona::Nastavenia, "menu.nastavenia", 2, true),
        ],
        aktivna,
        s_nazvami,
    )
}

/// Odozva obsahu (Domov, informačný panel, nastavenia).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdozvaObsahu {
    /// nič sa nezmenilo
    Nic,
    Prekresli,
    /// otvoriť časť (dlaždica Domova)
    Otvor(Cast),
    /// zameranie späť do ľavého menu (◀ na ľavom okraji, Späť)
    DoMenu,
    /// stlačené tlačidlo / riadok `i`
    Akcia(usize),
}

fn v_obdlzniku(o: Obdlznik, x: f32, y: f32) -> bool {
    x >= o.x && x < o.x + o.w && y >= o.y && y < o.y + o.h
}

/// Pozadie obrazovky s ľavým menu (menu sa kreslí navrch – `LaveMenu::kresli_na`).
pub fn pozadie(v: &Vzhlad, st: &StupnicaTv, mierka: f32) -> Kreslic {
    let mut k = Kreslic::novy(W, H, mierka, v.tema.okolie);
    prvky_tv::pozadie_domova(&mut k, v.tema, PozadieDomova::Farebne, None, st.okraje);
    k
}

/// Ľavý okraj obsahu za menu (body).
pub fn okraj_obsahu(st: &StupnicaTv, menu: f32) -> f32 {
    menu + st.rozmer(48.0)
}

// ------------------------------------------------------------------------------------------------- Domov

/// Dlaždice Domova: ikona, časť, kľúč textu.
pub const DLAZDICE: [(Aplikacia, Cast, &str); 3] = [
    (Aplikacia::MedialnyServer, Cast::S3, "domov.s3"),
    (Aplikacia::ZivaTv, Cast::Iptv, "domov.iptv"),
    (Aplikacia::Nastavenia, Cast::Nastavenia, "domov.nastavenia"),
];

/// Domov aplikácie.
#[derive(Debug, Clone, Default)]
pub struct Domov {
    zamerana: usize,
}

impl Domov {
    pub fn zamerana(&self) -> usize {
        self.zamerana
    }

    /// Ikony dlaždíc (štvorec ikony; popis je pod ním).
    pub fn dlazdice(st: &StupnicaTv, lavy: f32) -> [Obdlznik; 3] {
        let s = st.rozmer(176.0);
        let bunka = s + st.rozmer(96.0);
        let x0 = okraj_obsahu(st, lavy);
        let y = (H - s) / 2.0 + st.rozmer(40.0);
        std::array::from_fn(|i| Obdlznik::novy(x0 + i as f32 * bunka + (bunka - s) / 2.0, y, s, s))
    }

    pub fn kluc(&mut self, k: Kluc) -> OdozvaObsahu {
        match k {
            Kluc::Vlavo if self.zamerana > 0 => self.zamerana -= 1,
            Kluc::Vpravo if self.zamerana + 1 < DLAZDICE.len() => self.zamerana += 1,
            Kluc::Vlavo | Kluc::Spat => return OdozvaObsahu::DoMenu,
            Kluc::Zaciatok => self.zamerana = 0,
            Kluc::Koniec => self.zamerana = DLAZDICE.len() - 1,
            Kluc::Ok => return OdozvaObsahu::Otvor(DLAZDICE[self.zamerana].1),
            _ => return OdozvaObsahu::Nic,
        }
        OdozvaObsahu::Prekresli
    }

    pub fn mys(&mut self, m: Mys, st: &StupnicaTv, lavy: f32) -> OdozvaObsahu {
        let d = Self::dlazdice(st, lavy);
        let na = |x, y| d.iter().position(|o| v_obdlzniku(*o, x, y));
        match m {
            Mys::Pohyb { x, y } => match na(x, y) {
                Some(i) if i != self.zamerana => {
                    self.zamerana = i;
                    OdozvaObsahu::Prekresli
                }
                _ => OdozvaObsahu::Nic,
            },
            Mys::Stlacenie { x, y } => match na(x, y) {
                Some(i) => {
                    self.zamerana = i;
                    OdozvaObsahu::Otvor(DLAZDICE[i].1)
                }
                None => OdozvaObsahu::Nic,
            },
            _ => OdozvaObsahu::Nic,
        }
    }

    /// Je bod nad dlaždicou (myš zameria obsah).
    pub fn na_bode(st: &StupnicaTv, lavy: f32, x: f32, y: f32) -> bool {
        Self::dlazdice(st, lavy).iter().any(|o| v_obdlzniku(*o, x, y))
    }

    pub fn kresli_do(&self, k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, lavy: f32, aktivny: bool) {
        let (t, j) = (v.tema, v.jazyk);
        let x = okraj_obsahu(st, lavy);
        let titul = st.akcia_y() + st.rozmer(120.0) + st.titul.velkost;
        k.text(text(j, "domov.vitaj"), x, titul, st.titul, t.text);
        let sirka = W - x - st.akcia_x();
        for (i, r) in prvky_tv::zalom(k, text(j, "domov.navod"), sirka, st.text).iter().take(2).enumerate() {
            let z = titul + st.rozmer(40.0) + st.text.velkost + i as f32 * rozstup_riadkov(st.text);
            k.text(r, x, z, st.text, t.text_druhy);
        }
        let d = Self::dlazdice(st, lavy);
        let bunka = d[1].x - d[0].x;
        for (i, (a, _, kl)) in DLAZDICE.iter().enumerate() {
            let o = d[i];
            let z = aktivny && i == self.zamerana;
            prvky_tv::aplikacia(k, t, *a, text(j, kl), o.x, o.y, o.w, bunka, st.text, z, None);
        }
    }
}

// --------------------------------------------------------------------------------------- informačný panel

/// Stav časti v paneli s nadpisom, textom a najviac jedným tlačidlom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoPanel {
    pub nadpis: String,
    pub riadky: Vec<String>,
    pub tlacidlo: Option<String>,
}

impl InfoPanel {
    /// Panel z kľúčov textov aplikácie.
    pub fn z_klucov(j: Jazyk, nadpis: &str, text_kl: &str, tlacidlo: Option<&str>) -> InfoPanel {
        InfoPanel {
            nadpis: text(j, nadpis).to_string(),
            riadky: vec![text(j, text_kl).to_string()],
            tlacidlo: tlacidlo.map(|t| text(j, t).to_string()),
        }
    }

    fn rozloz(st: &StupnicaTv, lavy: f32, riadkov: usize) -> (Obdlznik, Obdlznik, f32) {
        let x = okraj_obsahu(st, lavy);
        let w = st.rozmer(1100.0).min(W - x - st.akcia_x()).max(st.rozmer(400.0));
        let p = st.rozmer(48.0);
        let th = st.text.velkost + st.rozmer(40.0);
        let h = 2.0 * p
            + st.nadpis.velkost
            + st.rozmer(32.0)
            + riadkov as f32 * rozstup_riadkov(st.text)
            + st.rozmer(40.0)
            + th;
        let panel = Obdlznik::novy(x, ((H - h) / 2.0).max(st.akcia_y()), w, h);
        let tw = st.rozmer(420.0).min(w - 2.0 * p);
        let tlacidlo = Obdlznik::novy(x + p, panel.y + h - p - th, tw, th);
        (panel, tlacidlo, p)
    }

    /// Najviac riadkov textu (zalomené na šírku panela).
    fn zalomene(&self, k: &Kreslic, st: &StupnicaTv, lavy: f32) -> Vec<String> {
        let (panel, _, p) = Self::rozloz(st, lavy, 1);
        self.riadky.iter().flat_map(|r| prvky_tv::zalom(k, r, panel.w - 2.0 * p, st.text)).take(8).collect()
    }

    /// Obdĺžnik tlačidla (myš) – počet riadkov textu odhadne hostiteľ z posledného kreslenia ([`Self::kresli_do`]
    /// vracia počet).
    pub fn tlacidlo(st: &StupnicaTv, lavy: f32, riadkov: usize) -> Obdlznik {
        Self::rozloz(st, lavy, riadkov).1
    }

    /// Nakreslí panel; vráti počet riadkov textu (pre [`Self::tlacidlo`]).
    pub fn kresli_do(&self, k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, lavy: f32, aktivny: bool) -> usize {
        let t = v.tema;
        let riadky = self.zalomene(k, st, lavy);
        let (pn, tl, p) = Self::rozloz(st, lavy, riadky.len());
        prvky_tv::panel(k, t, pn.x, pn.y, pn.w, pn.h, None, st.text);
        let nadpis = pn.y + p + st.nadpis.velkost;
        k.text(&self.nadpis, pn.x + p, nadpis, st.nadpis, t.text);
        for (i, r) in riadky.iter().enumerate() {
            let z = nadpis + st.rozmer(32.0) + st.text.velkost + i as f32 * rozstup_riadkov(st.text);
            k.text(r, pn.x + p, z, st.text, t.text_druhy);
        }
        if let Some(n) = &self.tlacidlo {
            let f = if aktivny { t.akcent } else { t.prvok };
            k.obdlznik(tl.x, tl.y, tl.w, tl.h, R_VELKE, f);
            let tf = if aktivny { t.akcent_text } else { t.text };
            let sirka = k.sirka(n, st.text);
            k.text(n, tl.x + (tl.w - sirka) / 2.0, zakladna_v_strede(tl.y, tl.h, st.text), st.text, tf);
            if aktivny {
                prvky_tv::zameranie(k, t, tl.x, tl.y, tl.w, tl.h, R_VELKE);
            }
        }
        riadky.len()
    }
}

/// Odozva panela na kláves: OK = tlačidlo (ak je), ◀ a Späť = menu.
pub fn kluc_panela(p: &InfoPanel, k: Kluc) -> OdozvaObsahu {
    match k {
        Kluc::Ok if p.tlacidlo.is_some() => OdozvaObsahu::Akcia(0),
        Kluc::Vlavo | Kluc::Spat => OdozvaObsahu::DoMenu,
        _ => OdozvaObsahu::Nic,
    }
}

// ----------------------------------------------------------------------------------------------- nastavenia

/// Riadok nastavení aplikácie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiadokNastaveni {
    Jazyk,
    Menu,
    S3,
    Iptv,
    Verzia,
}

/// Riadky v poradí zhora.
pub const RIADKY: [RiadokNastaveni; 5] = [
    RiadokNastaveni::Jazyk,
    RiadokNastaveni::Menu,
    RiadokNastaveni::S3,
    RiadokNastaveni::Iptv,
    RiadokNastaveni::Verzia,
];

/// Hodnoty riadkov na obrazovku (od jadra aplikácie).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UdajeNastaveni {
    pub jazyk: Jazyk,
    pub menu_s_nazvami: bool,
    /// server médií nastavený (adresu obrazovka nikdy nepíše)
    pub s3: bool,
    /// menovka zdroja IPTV
    pub iptv: Option<String>,
    pub verzia: String,
}

/// Obrazovka nastavení aplikácie: riadky s hodnotou vpravo, OK zmení hodnotu alebo vykoná akciu.
#[derive(Debug, Clone, Default)]
pub struct ObrazovkaNastaveni {
    zamerany: usize,
}

impl ObrazovkaNastaveni {
    pub fn zamerany(&self) -> RiadokNastaveni {
        RIADKY[self.zamerany]
    }

    fn riadky(st: &StupnicaTv, lavy: f32) -> (Obdlznik, [Obdlznik; 5]) {
        let x = okraj_obsahu(st, lavy);
        let w = st.rozmer(1200.0).min(W - x - st.akcia_x());
        let rh = st.text.velkost + st.rozmer(48.0);
        let y0 = st.akcia_y() + st.rozmer(40.0) + st.nadpis.velkost + st.rozmer(48.0);
        let medzera = st.rozmer(12.0);
        (
            Obdlznik::novy(x, st.akcia_y(), w, H - 2.0 * st.akcia_y()),
            std::array::from_fn(|i| Obdlznik::novy(x, y0 + i as f32 * (rh + medzera), w, rh)),
        )
    }

    pub fn kluc(&mut self, k: Kluc) -> OdozvaObsahu {
        match k {
            Kluc::Hore if self.zamerany > 0 => self.zamerany -= 1,
            Kluc::Dole if self.zamerany + 1 < RIADKY.len() => self.zamerany += 1,
            Kluc::Zaciatok => self.zamerany = 0,
            Kluc::Koniec => self.zamerany = RIADKY.len() - 1,
            Kluc::Ok => return OdozvaObsahu::Akcia(self.zamerany),
            Kluc::Vlavo | Kluc::Spat => return OdozvaObsahu::DoMenu,
            _ => return OdozvaObsahu::Nic,
        }
        OdozvaObsahu::Prekresli
    }

    pub fn mys(&mut self, m: Mys, st: &StupnicaTv, lavy: f32) -> OdozvaObsahu {
        let (_, r) = Self::riadky(st, lavy);
        let na = |x, y| r.iter().position(|o| v_obdlzniku(*o, x, y));
        match m {
            Mys::Pohyb { x, y } => match na(x, y) {
                Some(i) if i != self.zamerany => {
                    self.zamerany = i;
                    OdozvaObsahu::Prekresli
                }
                _ => OdozvaObsahu::Nic,
            },
            Mys::Stlacenie { x, y } => match na(x, y) {
                Some(i) => {
                    self.zamerany = i;
                    OdozvaObsahu::Akcia(i)
                }
                None => OdozvaObsahu::Nic,
            },
            _ => OdozvaObsahu::Nic,
        }
    }

    pub fn na_bode(st: &StupnicaTv, lavy: f32, x: f32, y: f32) -> bool {
        Self::riadky(st, lavy).1.iter().any(|o| v_obdlzniku(*o, x, y))
    }

    fn hodnota(j: Jazyk, r: RiadokNastaveni, u: &UdajeNastaveni) -> String {
        match r {
            RiadokNastaveni::Jazyk => u.jazyk.nazov().to_string(),
            RiadokNastaveni::Menu => {
                text(j, if u.menu_s_nazvami { "nastavenia.ano" } else { "nastavenia.nie" }).into()
            }
            RiadokNastaveni::S3 if u.s3 => text(j, "nastavenia.s3_zabudni").into(),
            RiadokNastaveni::Iptv if u.iptv.is_some() => {
                format!("{} · {}", u.iptv.as_deref().unwrap_or_default(), text(j, "nastavenia.iptv_odober"))
            }
            RiadokNastaveni::S3 | RiadokNastaveni::Iptv => text(j, "nastavenia.nenastavene").into(),
            RiadokNastaveni::Verzia => u.verzia.clone(),
        }
    }

    fn nazov(j: Jazyk, r: RiadokNastaveni) -> &'static str {
        match r {
            RiadokNastaveni::Jazyk => text(j, "nastavenia.jazyk"),
            RiadokNastaveni::Menu => text(j, "nastavenia.menu"),
            RiadokNastaveni::S3 => text(j, "nastavenia.s3"),
            RiadokNastaveni::Iptv => text(j, "nastavenia.iptv"),
            RiadokNastaveni::Verzia => text(j, "nastavenia.verzia"),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn kresli_do(
        &self,
        k: &mut Kreslic,
        v: &Vzhlad,
        st: &StupnicaTv,
        lavy: f32,
        aktivny: bool,
        u: &UdajeNastaveni,
    ) {
        let (t, j) = (v.tema, v.jazyk);
        let (plocha, riadky) = Self::riadky(st, lavy);
        k.text(
            text(j, "nastavenia.nadpis"),
            plocha.x,
            plocha.y + st.rozmer(40.0) + st.nadpis.velkost,
            st.nadpis,
            t.text,
        );
        let p = st.rozmer(28.0);
        for (i, (r, o)) in RIADKY.iter().zip(riadky).enumerate() {
            let z = aktivny && i == self.zamerany;
            k.obdlznik(o.x, o.y, o.w, o.h, R_VELKE, if z { t.akcent } else { t.prvok });
            let (f1, f2) = if z { (t.akcent_text, t.akcent_text) } else { (t.text, t.text_druhy) };
            let zakladna = zakladna_v_strede(o.y, o.h, st.text);
            k.text(Self::nazov(j, *r), o.x + p, zakladna, st.text, f1);
            let h = Self::hodnota(j, *r, u);
            let h = prvky_tv::skrat_na(k, &h, o.w / 2.0 - p, st.text);
            let hw = k.sirka(&h, st.text);
            k.text(&h, o.x + o.w - p - hw, zakladna, st.text, f2);
            if z {
                prvky_tv::zameranie(k, t, o.x, o.y, o.w, o.h, R_VELKE);
            }
        }
        // poznámka o šifrovaní pod riadkami
        let posledny = riadky[RIADKY.len() - 1];
        let pozn = text_s(j, "nastavenia.ulozenie", &[]);
        k.text(
            &pozn,
            plocha.x,
            posledny.y + posledny.h + st.rozmer(40.0) + st.popis.velkost,
            st.popis,
            t.text_druhy,
        );
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn domov_klavesy_a_mys() {
        let st = StupnicaTv::REFERENCNA;
        let mut d = Domov::default();
        assert_eq!(d.kluc(Kluc::Vlavo), OdozvaObsahu::DoMenu);
        assert_eq!(d.kluc(Kluc::Vpravo), OdozvaObsahu::Prekresli);
        assert_eq!(d.kluc(Kluc::Ok), OdozvaObsahu::Otvor(Cast::Iptv));
        assert_eq!(d.kluc(Kluc::Koniec), OdozvaObsahu::Prekresli);
        assert_eq!(d.kluc(Kluc::Vpravo), OdozvaObsahu::Nic);
        let o = Domov::dlazdice(&st, 300.0)[0];
        assert_eq!(d.mys(Mys::Pohyb { x: o.x + 1.0, y: o.y + 1.0 }, &st, 300.0), OdozvaObsahu::Prekresli);
        assert_eq!(
            d.mys(Mys::Stlacenie { x: o.x + 1.0, y: o.y + 1.0 }, &st, 300.0),
            OdozvaObsahu::Otvor(Cast::S3)
        );
        // dlaždice v bezpečnej ploche aj pri najväčšom menu
        for o in Domov::dlazdice(&st, 600.0) {
            assert!(o.x + o.w <= W - st.akcia_x() && o.y + o.h <= H - st.akcia_y(), "{o:?}");
        }
    }

    #[test]
    fn nastavenia_riadky() {
        let st = StupnicaTv::REFERENCNA;
        let mut n = ObrazovkaNastaveni::default();
        assert_eq!(n.kluc(Kluc::Hore), OdozvaObsahu::Nic);
        assert_eq!(n.kluc(Kluc::Dole), OdozvaObsahu::Prekresli);
        assert_eq!(n.zamerany(), RiadokNastaveni::Menu);
        assert_eq!(n.kluc(Kluc::Ok), OdozvaObsahu::Akcia(1));
        let (_, r) = ObrazovkaNastaveni::riadky(&st, 300.0);
        assert!(r[4].y + r[4].h < H - st.akcia_y());
        assert_eq!(
            n.mys(Mys::Stlacenie { x: r[2].x + 5.0, y: r[2].y + 5.0 }, &st, 300.0),
            OdozvaObsahu::Akcia(2)
        );
    }
}

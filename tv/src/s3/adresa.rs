//! Zadanie adresy servera médií S3 (pred párovaním). Pole s textom a klávesnica na obrazovke (číslice, písmená,
//! `: . / -`, „http://“, „https://“, Zmazať, Hotovo) – stačí ovládač so šípkami a OK. Hostiteľ môže posielať aj
//! znaky priamo (`Kluc::Znak` z USB klávesnice alebo z číslic ovládača písaných ako v SMS) a `Kluc::Zmaz`.
//!
//! **Text poľa sa nikde nezapisuje do záznamu:** `Debug` obrazovky aj [`AdresaServera`] ho nevypíše.
//! Platnosť adresy overuje hostiteľ; neplatnú vráti udalosťou [`UdalostAdresy::Neplatna`].

use super::AkciaS3;
use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::texty;
use crate::udalosti::Kluc;
use orchidea_pismo::zmiesaj;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{Rez, StupnicaTv, TV_OKRAJ_Y};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};
use std::fmt;

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Najdlhšia adresa (znaky).
pub const NAJDLHSIA: usize = 200;

/// Adresa servera z poľa – `Debug` ju nevypíše (nepatrí do záznamu).
#[derive(Clone, PartialEq, Eq)]
pub struct AdresaServera(String);

impl AdresaServera {
    pub fn ako_text(&self) -> &str {
        &self.0
    }

    pub fn do_textu(self) -> String {
        self.0
    }
}

impl fmt::Debug for AdresaServera {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AdresaServera(…)")
    }
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UdalostAdresy {
    Kluc(Kluc),
    /// hostiteľ adresu neprijal (neplatná, server neodpovedá) – ukáže sa chyba, text ostane na úpravu
    Neplatna,
}

/// Kláves klávesnice na obrazovke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Klavesa {
    Znak(char),
    Vloz(&'static str),
    Zmaz,
    Hotovo,
}

/// Rady klávesnice: kláves a jeho šírka v jednotkách (rad má 10 jednotiek).
fn rady() -> Vec<Vec<(Klavesa, usize)>> {
    let znaky = |s: &str| s.chars().map(|c| (Klavesa::Znak(c), 1)).collect::<Vec<_>>();
    vec![
        znaky("1234567890"),
        znaky("qwertyuiop"),
        znaky("asdfghjkl:"),
        znaky("zxcvbnm./-"),
        vec![
            (Klavesa::Vloz("http://"), 3),
            (Klavesa::Vloz("https://"), 3),
            (Klavesa::Zmaz, 2),
            (Klavesa::Hotovo, 2),
        ],
    ]
}

/// Rozloženie (závisí len od stupnice, nie od jazyka).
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
    let dostupne = H - 2.0 * TV_OKRAJ_Y;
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
    let panel = Obdlznik::novy((W - w) / 2.0, ((H - h) / 2.0).max(TV_OKRAJ_Y), w, h);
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

/// Obrazovka zadania adresy servera médií.
#[derive(Clone)]
pub struct ObrazovkaAdresy {
    stupnica: StupnicaTv,
    roz: Rozlozenie,
    text: String,
    chyba: bool,
    /// zameraný rad a kláves v ňom
    zameranie: (usize, usize),
}

impl fmt::Debug for ObrazovkaAdresy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ObrazovkaAdresy")
            .field("znakov", &self.text.chars().count())
            .field("chyba", &self.chyba)
            .field("zameranie", &self.zameranie)
            .finish()
    }
}

impl ObrazovkaAdresy {
    /// Nová obrazovka; `povodna` = uložená adresa na úpravu (inak prázdne pole). Zameraný je kláves „1“.
    pub fn nova(st: StupnicaTv, povodna: Option<&str>) -> ObrazovkaAdresy {
        let text: String =
            povodna.unwrap_or_default().chars().filter(|&c| povolene(c)).take(NAJDLHSIA).collect();
        ObrazovkaAdresy { stupnica: st, roz: rozloz(&st), text, chyba: false, zameranie: (0, 0) }
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    /// Počet znakov v poli (text sám sa navonok neukazuje okrem obrazovky a akcie Hotovo).
    pub fn dlzka(&self) -> usize {
        self.text.chars().count()
    }

    pub fn ukazuje_chybu(&self) -> bool {
        self.chyba
    }

    /// Obdĺžnik klávesu `(rad, poradie)` na obrazovke.
    pub fn klaves(&self, rad: usize, i: usize) -> Option<Obdlznik> {
        let rady = rady();
        let r = rady.get(rad)?;
        r.get(i)?;
        let ro = &self.roz;
        let od: usize = r[..i].iter().map(|(_, s)| s).sum();
        let s = r[i].1 as f32;
        let x = ro.klavesnica.x + od as f32 * (ro.jednotka + ro.medzera);
        let y = ro.klavesnica.y + rad as f32 * (ro.klaves_h + ro.medzera);
        Some(Obdlznik::novy(x, y, s * ro.jednotka + (s - 1.0) * ro.medzera, ro.klaves_h))
    }

    /// Zameraný kláves (rad, poradie).
    pub fn zameranie(&self) -> (usize, usize) {
        self.zameranie
    }

    /// Počet klávesov v radoch.
    pub fn pocty_klaves() -> Vec<usize> {
        rady().iter().map(|r| r.len()).collect()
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

    fn oblast_klavesu(&self, z: (usize, usize)) -> Obdlznik {
        let o = self.klaves(z.0, z.1).unwrap_or(self.roz.klavesnica);
        let d = 16.0;
        Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, o.h + 2.0 * d)
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostAdresy) -> AkciaS3 {
        match u {
            UdalostAdresy::Neplatna => {
                if self.chyba {
                    return AkciaS3::Nic;
                }
                self.chyba = true;
                AkciaS3::Prekresli(self.oblast_pola())
            }
            UdalostAdresy::Kluc(k) => self.kluc(k),
        }
    }

    /// Zmena textu: prekreslí sa pole (a riadok chyby, ktorý sa zmaže).
    fn zmen(&mut self, f: impl FnOnce(&mut String) -> bool) -> AkciaS3 {
        if !f(&mut self.text) {
            return AkciaS3::Nic;
        }
        self.chyba = false;
        AkciaS3::Prekresli(self.oblast_pola())
    }

    fn pridaj(&mut self, s: &str) -> AkciaS3 {
        self.zmen(|t| {
            let pred = t.chars().count();
            t.extend(s.chars().filter(|&c| povolene(c)).take(NAJDLHSIA.saturating_sub(pred)));
            t.chars().count() != pred
        })
    }

    fn zmaz(&mut self) -> AkciaS3 {
        self.zmen(|t| t.pop().is_some())
    }

    fn kluc(&mut self, k: Kluc) -> AkciaS3 {
        let rady = rady();
        let (r, i) = self.zameranie;
        let presun = |s: &mut Self, nove: (usize, usize)| {
            let stara = s.oblast_klavesu(s.zameranie);
            s.zameranie = nove;
            AkciaS3::Prekresli(stara.spoj(&s.oblast_klavesu(nove)))
        };
        match k {
            Kluc::Vlavo if i > 0 => presun(self, (r, i - 1)),
            Kluc::Vpravo if i + 1 < rady[r].len() => presun(self, (r, i + 1)),
            Kluc::Hore | Kluc::Dole => {
                let nr =
                    if k == Kluc::Hore { r.checked_sub(1) } else { Some(r + 1).filter(|&x| x < rady.len()) };
                let Some(nr) = nr else { return AkciaS3::Nic };
                // kláves najbližší stredu zameraného
                let stred = self.klaves(r, i).map_or(0.0, |o| o.x + o.w / 2.0);
                let ni = (0..rady[nr].len())
                    .min_by(|&a, &b| {
                        let d = |j: usize| {
                            self.klaves(nr, j).map_or(f32::MAX, |o| (o.x + o.w / 2.0 - stred).abs())
                        };
                        d(a).total_cmp(&d(b))
                    })
                    .unwrap_or(0);
                presun(self, (nr, ni))
            }
            Kluc::Ok => match rady[r][i].0 {
                Klavesa::Znak(c) => self.pridaj(&c.to_string()),
                Klavesa::Vloz(s) => self.pridaj(s),
                Klavesa::Zmaz => self.zmaz(),
                Klavesa::Hotovo => {
                    let t = self.text.trim();
                    if t.is_empty() { AkciaS3::Nic } else { AkciaS3::Adresa(AdresaServera(t.to_string())) }
                }
            },
            Kluc::Znak(c) => {
                // písanie z klávesnice alebo číslic ovládača: zameranie skočí na Hotovo (Enter = OK potvrdí)
                let a = self.pridaj(&c.to_string());
                if a == AkciaS3::Nic {
                    return a;
                }
                let hotovo = (rady.len() - 1, rady[rady.len() - 1].len() - 1);
                if self.zameranie != hotovo {
                    let b = presun(self, hotovo);
                    return spoj(a, b);
                }
                a
            }
            Kluc::Cislica(d) if d <= 9 => self.pridaj(&char::from(b'0' + d).to_string()),
            Kluc::Zmaz => self.zmaz(),
            Kluc::Spat => AkciaS3::Zavriet,
            _ => AkciaS3::Nic,
        }
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None);
        let pn = ro.panel;
        prvky_tv::panel(&mut k, t, pn.x, pn.y, pn.w, pn.h, None, st.text);
        let x = pn.x + ro.p;
        let sirka = ro.pole.w;
        k.text(texty::text(j, "s3.adresa.nadpis"), x, ro.nadpis, st.nadpis, t.text);
        if let Some(z) = ro.navod {
            // návod: dva riadky textu, inak menším písmom; keď sa nezmestí ani tak, vynechá sa
            let navod = texty::text(j, "s3.adresa.navod");
            for rez in [st.text, st.popis] {
                let riadky = prvky_tv::zalom(&k, navod, sirka, rez);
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
        k.obdlznik(po.x, po.y, po.w, po.h, rp, if self.chyba { t.chyba } else { t.okraj_silny });
        k.obdlznik(po.x + 2.0, po.y + 2.0, po.w - 4.0, po.h - 4.0, rp - 2.0, t.plocha);
        let vnutri = po.w - 2.0 * r(20.0) - r(8.0);
        let z = zakladna_v_strede(po.y, po.h, st.text);
        let tx = po.x + r(20.0);
        if self.text.is_empty() {
            k.obdlznik(tx, z - st.text.velkost * 1.1, 3.0, st.text.velkost * 1.3, 0.0, t.akcent);
            k.text("http://…", tx + r(10.0), z, st.text, t.text_druhy);
        } else {
            let zobraz = koniec_textu(&k, &self.text, vnutri, st.text);
            let w = k.sirka(&zobraz, st.text);
            k.text(&zobraz, tx, z, st.text, t.text);
            k.obdlznik(tx + w + r(4.0), z - st.text.velkost * 1.1, 3.0, st.text.velkost * 1.3, 0.0, t.akcent);
        }
        if self.chyba {
            // hlásenie v šírke poľa: textom, inak menším písmom
            let h = texty::text(j, "s3.adresa.neplatna");
            if let Some(rez) = [st.text, st.popis].into_iter().find(|&rz| k.sirka(h, rz) <= sirka) {
                k.text(h, x, ro.chyba, rez, t.chyba);
            }
        }
        // klávesnica
        for (ri, rad) in rady().iter().enumerate() {
            for (i, (kl, _)) in rad.iter().enumerate() {
                let Some(o) = self.klaves(ri, i) else { continue };
                let zamerany = self.zameranie == (ri, i);
                let hlavny = *kl == Klavesa::Hotovo;
                let fill = if zamerany {
                    zmiesaj(t.plocha_vyssia, t.akcent, 70)
                } else if hlavny {
                    zmiesaj(t.plocha_vyssia, t.akcent, 30)
                } else {
                    t.plocha_vyssia
                };
                let rk = r(12.0);
                k.obdlznik(o.x, o.y, o.w, o.h, rk, fill);
                let popis = match kl {
                    Klavesa::Znak(c) => c.to_string(),
                    Klavesa::Vloz(s) => s.to_string(),
                    Klavesa::Zmaz => texty::text(j, "s3.adresa.zmazat").to_string(),
                    Klavesa::Hotovo => texty::text(j, "s3.adresa.hotovo").to_string(),
                };
                // popis klávesu: text, keď sa nezmestí (na šírku, alebo dolný ťah písmena na výšku), menším písmom
                let vyska_ok = |rz: Rez| rz.velkost * (1.0 - 2.0 * orchidea_pismo::DOLE) <= o.h - r(8.0);
                let rez = if k.sirka(&popis, st.text) <= o.w - r(16.0) && vyska_ok(st.text) {
                    st.text
                } else {
                    st.popis
                };
                if k.sirka(&popis, rez) <= o.w - r(8.0) {
                    k.text_v_strede(&popis, o.x, o.w, zakladna_v_strede(o.y, o.h, rez), rez, t.text);
                }
                if zamerany {
                    prvky_tv::zameranie(&mut k, t, o.x, o.y, o.w, o.h, rk);
                }
            }
        }
        if let Some(z) = ro.spat {
            k.text_v_strede(texty::text(j, "s3.spat_zrusit"), x, sirka, z, st.popis, t.text_druhy);
        }
        k
    }
}

/// Povolený znak adresy: tlačiteľný ASCII bez medzery.
fn povolene(c: char) -> bool {
    c.is_ascii_graphic()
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

/// Spojí dve akcie prekreslenia.
fn spoj(a: AkciaS3, b: AkciaS3) -> AkciaS3 {
    match (a, b) {
        (AkciaS3::Prekresli(x), AkciaS3::Prekresli(y)) => AkciaS3::Prekresli(x.spoj(&y)),
        (AkciaS3::Nic, b) => b,
        (a, _) => a,
    }
}

//! Nastavenia LÝRY pre server médií S3: **Prehrávanie** (predvolený jazyk zvuku a titulkov, veľkosť titulkov),
//! **Prepojené služby** (zo servera – prepojenie kódom otvorí [`super::ObrazovkaPrepojenia`]) a **Server médií**
//! (zmena adresy, odhlásenie televízora s potvrdením).
//!
//! Obrazovka nič neukladá ani neposiela: vráti príkaz ([`PrikazNastaveni`]) a hostiteľ ho vybaví (predvoľby stôp
//! na serveri `PUT /me/track-preferences`, veľkosť titulkov v krabičke, odhlásenie `POST /auth/logout`) a pošle nové
//! údaje ([`UdalostNastaveni::Udaje`]). Výstup je vlastný ([`OdozvaNastaveni`]) – `AkciaS3` sa nemení.
//!
//! **H193 (vlastník 10. 12. 18:51):** jazyk zvuku aj titulkov má prvú možnosť „Inteligentný výber“ (v krabičke
//! predvolený): zvuk CZ → SK → EN → pôvodný; titulky k cudziemu zvuku plné CZ/SK, k domácemu len vynútené a pri
//! zmene zvuku počas filmu sa prepnú. Zapnutý ukáže pod riadkami jazykov jeden riadok popisu malým písmom.
//!
//! **H206 (vlastník 10. 12. 19:34–19:42):** riadok **Tematické zoznamy** v skupine Server médií (zapnuté / vypnuté,
//! koľko je práve v menu) s krátkym popisom; OK otvorí vpravo panel so zaškrtávacími políčkami: celý blok v ľavom menu
//! a jednotlivé zoznamy (stav: v menu, mimo obdobia, nie je v knižnici, bez termínov, hľadá sa – H214: verejné
//! zoznamy ORCHIDEA spárované s knižnicou krabičky). Obrazovka na 02 ostáva bez posúvania (jeden riadok a popis, bez
//! nadpisu skupiny).
//!
//! Pohyb: hore a dole po riadkoch (obrazovka sa posúva, aby bol zameraný riadok celý viditeľný), OK otvorí výber
//! vpravo (šípky, OK vyberie, Späť zavrie) alebo vykoná akciu; Späť zavrie nastavenia.

use super::detail::skrat;
use super::meno_jazyka;
use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{R_VELKE, StupnicaTv, TV_ZAMERANIE_HRUBKA, TV_ZAMERANIE_ODSTUP};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova};

// H206: panel tematických zoznamov – fajka v políčku a tučné nadpisy
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::miery::{Rez, TUCNE_MENU};

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Jazyky v ponuke (ISO 639-1); server dostane kód, obrazovka ukáže vlastné meno jazyka.
pub const JAZYKY: [&str; 8] = ["sk", "cs", "en", "de", "hu", "pl", "it", "fr"];

/// Veľkosť titulkov (násobok rezu titulkov).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VelkostTitulkov {
    Male,
    #[default]
    Stredne,
    Velke,
}

impl VelkostTitulkov {
    pub const VSETKY: [VelkostTitulkov; 3] =
        [VelkostTitulkov::Male, VelkostTitulkov::Stredne, VelkostTitulkov::Velke];

    /// Násobok rezu titulkov.
    pub fn nasobok(self) -> f32 {
        match self {
            VelkostTitulkov::Male => 0.8,
            VelkostTitulkov::Stredne => 1.0,
            VelkostTitulkov::Velke => 1.25,
        }
    }

    fn kluc(self) -> &'static str {
        match self {
            VelkostTitulkov::Male => "s3.nastavenia.male",
            VelkostTitulkov::Stredne => "s3.nastavenia.stredne",
            VelkostTitulkov::Velke => "s3.nastavenia.velke",
        }
    }
}

/// Služba zo servera (`GET /me/integrations`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SluzbaNastaveni {
    pub id: String,
    /// meno zo servera (bez neho id)
    pub nazov: String,
    /// služba sa prepája kódom (`account_link`) – inak sa nastavuje na webe servera
    pub prepojenie_kodom: bool,
    /// `None` = stav sa ešte nezistil
    pub prepojena: Option<bool>,
}

/// **H206:** stav tematického zoznamu v Nastaveniach.
pub use super::tematicke::StavPravidla;

/// **H206:** tematický zoznam v Nastaveniach (pravidlo): nadpis, zapnutý, stav. `Debug` bez nadpisu.
#[derive(Clone, PartialEq)]
pub struct TematickyRiadok {
    pub nadpis: String,
    pub zapnuty: bool,
    pub stav: StavPravidla,
}

impl std::fmt::Debug for TematickyRiadok {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TematickyRiadok(zapnutý {}, {:?})", self.zapnuty, self.stav)
    }
}

/// **H206:** tematické zoznamy v Nastaveniach S3 – celý blok a pravidlá v ich poradí.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TematickeNastavenia {
    /// blok v ľavom menu
    pub blok: bool,
    pub zoznamy: Vec<TematickyRiadok>,
}

impl TematickeNastavenia {
    /// Koľko zoznamov je práve v menu (zapnuté a s platným obdobím).
    pub fn v_menu(&self) -> usize {
        if !self.blok {
            return 0;
        }
        self.zoznamy
            .iter()
            .filter(|z| z.zapnuty && z.stav == StavPravidla::Teraz)
            .count()
            .min(super::tematicke::NAJVIAC_V_MENU)
    }
}

/// Údaje nastavení od hostiteľa.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UdajeNastaveni {
    /// predvolený jazyk zvuku; `None` = pôvodný
    pub jazyk_zvuku: Option<String>,
    /// predvolený jazyk titulkov; `None` = vypnuté
    pub jazyk_titulkov: Option<String>,
    /// **H193 (vlastník 10. 12. 18:51):** „Inteligentný výber“ zvuku (CZ → SK → EN → pôvodný) – má prednosť pred
    /// `jazyk_zvuku`; v krabičke predvolený
    pub inteligentny_zvuk: bool,
    /// **H193:** „Inteligentný výber“ titulkov (k cudziemu zvuku plné CZ/SK, k domácemu len vynútené, prepnutie
    /// zvuku prepne titulky) – má prednosť pred `jazyk_titulkov`; v krabičke predvolený
    pub inteligentne_titulky: bool,
    pub velkost_titulkov: VelkostTitulkov,
    pub sluzby: Vec<SluzbaNastaveni>,
    /// **H206:** tematické zoznamy (doplní relácia – pravidlá, voľby a Moje zoznamy); `None` = skupina sa neukáže
    pub tematicke: Option<TematickeNastavenia>,
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum PrikazNastaveni {
    JazykZvuku(Option<String>),
    JazykTitulkov(Option<String>),
    /// **H193:** zapnúť „Inteligentný výber“ zvuku (`zvuk`) alebo titulkov; voľba jazyka ho vypne
    Inteligentny {
        zvuk: bool,
    },
    VelkostTitulkov(VelkostTitulkov),
    /// **H206:** tematické zoznamy – celý blok v ľavom menu zapnúť či vypnúť
    TematickyBlok(bool),
    /// **H206:** tematický zoznam (index pravidla) zapnúť či vypnúť
    TematickyZoznam {
        index: usize,
        zapnut: bool,
    },
    /// otvoriť prepojenie služby `id` kódom
    Prepoj(String),
    /// otvoriť zadanie adresy servera
    Adresa,
    /// odhlásiť televízor zo servera (potvrdené)
    Odhlasit,
    Zavriet,
}

/// Odozva na udalosť.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaNastaveni {
    pub prikaz: Option<PrikazNastaveni>,
    pub prekresli: Option<Obdlznik>,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostNastaveni {
    Udaje(Box<UdajeNastaveni>),
    Kluc(Kluc),
}

/// Riadok zoznamu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiadokNastaveni {
    JazykZvuku,
    JazykTitulkov,
    VelkostTitulkov,
    /// **H206:** tematické zoznamy (OK = panel volieb)
    Tematicke,
    Sluzba(usize),
    Adresa,
    Odhlasit,
}

/// Prvok na obrazovke: nadpis skupiny, riadok alebo popis (jeden riadok malým písmom).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Prvok {
    Nadpis(&'static str),
    Riadok(RiadokNastaveni),
    /// **H193:** krátky popis voľby (kľúč textu) pod riadkami
    Popis(&'static str),
}

/// Čo je otvorené nad zoznamom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OknoNastaveni {
    Ziadne,
    /// výber hodnoty riadku; zameraná možnosť
    Vyber(RiadokNastaveni, usize),
    /// potvrdenie odhlásenia; `true` = zameraný Odhlásiť
    Odhlasenie(bool),
    /// **H206:** panel tematických zoznamov; zameraná položka (0 = blok v menu, 1 … = zoznamy)
    Tematicke(usize),
}

/// Obrazovka nastavení.
#[derive(Debug, Clone)]
pub struct NastaveniaS3 {
    /// H62: verzia obrazu – nová pri každej zmene, ktorá môže zmeniť obraz ([`NastaveniaS3::verzia_obrazu`])
    verzia: u64,
    stupnica: StupnicaTv,
    udaje: UdajeNastaveni,
    prvky: Vec<Prvok>,
    /// index zameraného prvku (vždy riadok)
    zamerany: usize,
    okno: OknoNastaveni,
    posun_y: f32,
}

impl NastaveniaS3 {
    /// H62 (A 7488953200): verzia obrazu – mení sa pri každej udalosti a nastavení, ktoré môžu zmeniť obraz.
    /// Hostiteľ si pri odchode do zásobníka uloží obraz s verziou; pri návrate s rovnakou verziou ho len prenesie.
    pub fn verzia_obrazu(&self) -> u64 {
        self.verzia
    }

    /// **H194 (vlastník 10. 12. 18:53 na 02 – „menšie písmo, tak ako inde“):** obrazovka sa kreslí v hustej
    /// stupnici ako Nastavenia systému (H170 – [`StupnicaTv::husta`]: písmo a rozloženie × 2/3) s rytmom riadkov
    /// H174 (riadok 64 bodov, okraj textu 12).
    pub fn nove(st: StupnicaTv, u: UdajeNastaveni) -> NastaveniaS3 {
        let mut n = NastaveniaS3 {
            verzia: crate::domov::nova_verzia(),
            stupnica: st.husta(),
            udaje: u,
            prvky: Vec::new(),
            zamerany: 0,
            okno: OknoNastaveni::Ziadne,
            posun_y: 0.0,
        };
        n.zostav(None);
        n
    }

    pub fn zameranie(&self) -> Option<RiadokNastaveni> {
        match self.prvky.get(self.zamerany) {
            Some(Prvok::Riadok(r)) => Some(*r),
            _ => None,
        }
    }

    pub fn okno(&self) -> OknoNastaveni {
        self.okno
    }

    fn zostav(&mut self, predtym: Option<RiadokNastaveni>) {
        let mut p = vec![
            Prvok::Nadpis("s3.nastavenia.prehravanie"),
            Prvok::Riadok(RiadokNastaveni::JazykZvuku),
            Prvok::Riadok(RiadokNastaveni::JazykTitulkov),
        ];
        // H193: čo robí inteligentný výber – jeden riadok malým písmom, len keď je zvolený
        if self.udaje.inteligentny_zvuk || self.udaje.inteligentne_titulky {
            p.push(Prvok::Popis("s3.nastavenia.inteligentny_popis"));
        }
        p.push(Prvok::Riadok(RiadokNastaveni::VelkostTitulkov));
        // H194 (vlastník 10. 12. 18:55): len služby, ktoré sa dajú prepojiť z televízora (prepojenie účtu kódom –
        // `account_link`) so stavom; ostatné rozšírenia servera sa nastavujú na webe servera – namiesto nich jeden
        // malý riadok
        let kodom: Vec<usize> =
            (0..self.udaje.sluzby.len()).filter(|&i| self.udaje.sluzby[i].prepojenie_kodom).collect();
        let na_webe = self.udaje.sluzby.iter().any(|s| !s.prepojenie_kodom);
        if !kodom.is_empty() || na_webe {
            p.push(Prvok::Nadpis("s3.nastavenia.sluzby"));
            p.extend(kodom.into_iter().map(|i| Prvok::Riadok(RiadokNastaveni::Sluzba(i))));
            if na_webe {
                p.push(Prvok::Nadpis("s3.nastavenia.dalsie_na_webe"));
            }
        }
        p.push(Prvok::Nadpis("s3.domov.nadpis"));
        // H206: tematické zoznamy – jeden riadok s popisom v skupine Server médií (bez vlastného nadpisu – 02 bez
        // posúvania aj pri najväčšom písme); voľby v paneli vpravo
        if self.udaje.tematicke.is_some() {
            p.push(Prvok::Riadok(RiadokNastaveni::Tematicke));
            p.push(Prvok::Popis("s3.tematicke.popis"));
        }
        p.push(Prvok::Riadok(RiadokNastaveni::Adresa));
        p.push(Prvok::Riadok(RiadokNastaveni::Odhlasit));
        self.prvky = p;
        // H206 (kontrola H210 D3): 02 bez posúvania aj pri najväčšom písme – keď sa zoznam nezmestí, postupne bez popisu
        // tematických zoznamov, bez riadka „ďalšie služby na webe“ a bez nadpisu skupiny Server médií
        for zbytocny in [
            Prvok::Popis("s3.tematicke.popis"),
            Prvok::Nadpis("s3.nastavenia.dalsie_na_webe"),
            Prvok::Nadpis("s3.domov.nadpis"),
        ] {
            // spodok zoznamu ako pri posune (okraj obrazovky − 8 bodov) – z plochy výberu, ktorá má ten istý okraj
            let o = self.oblast_vyberu();
            let koniec = self.prvok(self.prvky.len() - 1);
            if koniec.y + koniec.h <= o.y + o.h - 16.0 {
                break;
            }
            self.prvky.retain(|x| *x != zbytocny);
        }
        self.zamerany = predtym
            .and_then(|r| self.prvky.iter().position(|x| *x == Prvok::Riadok(r)))
            .or_else(|| self.prvky.iter().position(|x| matches!(x, Prvok::Riadok(_))))
            .unwrap_or(0);
        self.posun();
    }

    // ------------------------------------------------------------------------------------------ rozloženie

    /// H194: stupnica, v ktorej sa obrazovka kreslí (hustá – ako Nastavenia systému).
    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    /// H194: rytmus riadkov ako Nastavenia systému (H174) – riadok 64 bodov, okraj okolo textu 12.
    fn vyska_riadku(&self) -> f32 {
        let st = &self.stupnica;
        st.rozmer(64.0).max((HORE - DOLE) * st.text.velkost + st.rozmer(12.0))
    }

    /// H194: nadpis skupiny – nad textom 14 bodov, pod ním aspoň rámik zamerania riadka pod ním (ako systém).
    fn vyska_nadpisu(&self) -> f32 {
        let st = &self.stupnica;
        (HORE - DOLE) * st.popis.velkost + st.rozmer(14.0) + self.pod_nadpisom()
    }

    /// H194: medzera pod textom nadpisu skupiny (text sa kreslí 12 bodov nad spodkom) – aspoň rámik zamerania.
    fn pod_nadpisom(&self) -> f32 {
        self.stupnica.rozmer(12.0).max(TV_ZAMERANIE_ODSTUP + TV_ZAMERANIE_HRUBKA + 4.0)
    }

    /// H194: medzera pod riadkom – rámik zamerania (nemení sa so stupnicou) a 4 body.
    fn medzera_riadkov(&self) -> f32 {
        self.stupnica.rozmer(8.0).max(TV_ZAMERANIE_ODSTUP + TV_ZAMERANIE_HRUBKA + 4.0)
    }

    /// H193: výška popisu voľby (jeden riadok malým písmom).
    fn vyska_popisu(&self) -> f32 {
        let st = &self.stupnica;
        (HORE - DOLE) * st.popis.velkost + st.rozmer(4.0)
    }

    /// Horný okraj zoznamu (pod nadpisom obrazovky).
    fn hore(&self) -> f32 {
        self.stupnica.okraj_y() + (HORE - DOLE) * self.stupnica.nadpis.velkost + self.stupnica.rozmer(24.0)
    }

    /// Šírka zoznamu (vľavo; vpravo ostane miesto pre výber).
    fn sirka(&self) -> f32 {
        self.stupnica.rozmer(1000.0).min(W - 2.0 * self.stupnica.okraj_x())
    }

    /// Prvok `i` na stránke (pred posunom).
    fn prvok(&self, i: usize) -> Obdlznik {
        let mut y = self.hore();
        for (j, p) in self.prvky.iter().enumerate() {
            let h = match p {
                Prvok::Nadpis(_) => self.vyska_nadpisu(),
                Prvok::Riadok(_) => self.vyska_riadku(),
                Prvok::Popis(_) => self.vyska_popisu(),
            };
            if j == i {
                return Obdlznik::novy(self.stupnica.okraj_x(), y, self.sirka(), h);
            }
            y += h + match p {
                Prvok::Riadok(_) => self.medzera_riadkov(),
                Prvok::Popis(_) => self.stupnica.rozmer(8.0),
                Prvok::Nadpis(_) => 0.0,
            };
        }
        Obdlznik::novy(self.stupnica.okraj_x(), y, self.sirka(), 0.0)
    }

    fn na_obrazovke(&self, i: usize) -> Obdlznik {
        let o = self.prvok(i);
        Obdlznik::novy(o.x, o.y - self.posun_y, o.w, o.h)
    }

    /// Posun, aby bol zameraný riadok (s nadpisom skupiny nad ním, ak je) celý v bezpečnej ploche.
    fn posun(&mut self) {
        let o = self.prvok(self.zamerany);
        let hore = if self.zamerany > 0 && matches!(self.prvky[self.zamerany - 1], Prvok::Nadpis(_)) {
            self.prvok(self.zamerany - 1).y
        } else {
            o.y
        };
        let dole = H - self.stupnica.okraj_y() - 8.0;
        if hore - self.posun_y < self.hore() {
            self.posun_y = (hore - self.hore()).max(0.0);
        } else if o.y + o.h - self.posun_y > dole {
            self.posun_y = o.y + o.h - dole;
        }
    }

    /// Možnosti výberu riadku (texty) a vybraná.
    /// H193: jazyky majú na začiatku „Inteligentný výber“ (index 0), potom pôvodný / vypnuté (1) a jazyky (2 …).
    fn moznosti(&self, j: Jazyk, r: RiadokNastaveni) -> (Vec<String>, usize) {
        let jazyky = |prazdny: &str, vybrany: &Option<String>, inteligentny: bool| {
            let mut v = vec![
                texty::text(j, "s3.nastavenia.inteligentny").to_string(),
                texty::text(j, prazdny).to_string(),
            ];
            v.extend(JAZYKY.iter().map(|k| meno_jazyka(j, k)));
            let i = if inteligentny {
                0
            } else {
                vybrany.as_deref().and_then(|k| JAZYKY.iter().position(|x| *x == k)).map_or(1, |i| i + 2)
            };
            (v, i)
        };
        match r {
            RiadokNastaveni::JazykZvuku => {
                jazyky("s3.nastavenia.povodny", &self.udaje.jazyk_zvuku, self.udaje.inteligentny_zvuk)
            }
            RiadokNastaveni::JazykTitulkov => {
                jazyky("s3.osd.vypnute", &self.udaje.jazyk_titulkov, self.udaje.inteligentne_titulky)
            }
            RiadokNastaveni::VelkostTitulkov => (
                VelkostTitulkov::VSETKY.iter().map(|v| texty::text(j, v.kluc()).to_string()).collect(),
                VelkostTitulkov::VSETKY.iter().position(|v| *v == self.udaje.velkost_titulkov).unwrap_or(1),
            ),
            _ => (Vec::new(), 0),
        }
    }

    /// Hodnota riadku vpravo.
    fn hodnota(&self, j: Jazyk, r: RiadokNastaveni) -> Option<String> {
        match r {
            RiadokNastaveni::JazykZvuku
            | RiadokNastaveni::JazykTitulkov
            | RiadokNastaveni::VelkostTitulkov => {
                let (m, i) = self.moznosti(j, r);
                m.into_iter().nth(i)
            }
            RiadokNastaveni::Tematicke => {
                let t = self.udaje.tematicke.as_ref()?;
                Some(if t.blok {
                    texty::text_s(j, "s3.tematicke.zapnute", &[("pocet", &t.v_menu().to_string())])
                } else {
                    texty::text(j, "s3.tematicke.vypnute").to_string()
                })
            }
            RiadokNastaveni::Sluzba(i) => {
                let s = &self.udaje.sluzby[i];
                Some(
                    texty::text(
                        j,
                        match (s.prepojenie_kodom, s.prepojena) {
                            (false, _) => "s3.nastavenia.na_webe",
                            (true, Some(true)) => "s3.nastavenia.prepojena",
                            (true, Some(false)) => "s3.nastavenia.neprepojena",
                            (true, None) => "s3.detail.nacitavam",
                        },
                    )
                    .to_string(),
                )
            }
            _ => None,
        }
    }

    /// Riadok sa dá vybrať (služba bez prepojenia kódom sa nastavuje na webe servera).
    fn aktivny(&self, r: RiadokNastaveni) -> bool {
        !matches!(r, RiadokNastaveni::Sluzba(i) if !self.udaje.sluzby[i].prepojenie_kodom)
    }

    fn oblast_vyberu(&self) -> Obdlznik {
        let x = self.stupnica.okraj_x() + self.sirka() + self.stupnica.rozmer(32.0);
        let w = (W - self.stupnica.okraj_x() - x).max(self.stupnica.rozmer(400.0));
        let x = (W - self.stupnica.okraj_x() - w).min(x);
        Obdlznik::novy(
            x - 8.0,
            self.stupnica.okraj_y() - 8.0,
            w + 16.0,
            H - 2.0 * self.stupnica.okraj_y() + 16.0,
        )
    }

    fn cela() -> Option<Obdlznik> {
        Some(Obdlznik::novy(0.0, 0.0, W, H))
    }

    // ------------------------------------------------------------------------------------------ udalosti

    pub fn udalost(&mut self, u: UdalostNastaveni) -> OdozvaNastaveni {
        self.verzia = crate::domov::nova_verzia();
        match u {
            UdalostNastaveni::Udaje(u) => {
                let predtym = self.zameranie();
                self.udaje = *u;
                // otvorený výber ostane, ak riadok stále je
                if let OknoNastaveni::Vyber(RiadokNastaveni::Sluzba(i), _) = self.okno
                    && i >= self.udaje.sluzby.len()
                {
                    self.okno = OknoNastaveni::Ziadne;
                }
                // H206: panel tematických zoznamov ostane, kým sú tematické zoznamy (zameranie v rozsahu)
                if let OknoNastaveni::Tematicke(i) = self.okno {
                    self.okno = match &self.udaje.tematicke {
                        Some(t) => OknoNastaveni::Tematicke(i.min(t.zoznamy.len())),
                        None => OknoNastaveni::Ziadne,
                    };
                }
                self.zostav(predtym);
                OdozvaNastaveni { prikaz: None, prekresli: Self::cela() }
            }
            UdalostNastaveni::Kluc(k) => self.kluc(k),
        }
    }

    fn kluc(&mut self, k: Kluc) -> OdozvaNastaveni {
        let nic = OdozvaNastaveni::default();
        match self.okno {
            OknoNastaveni::Tematicke(i) => self.kluc_tematickych(k, i),
            OknoNastaveni::Vyber(r, i) => {
                let n = self.moznosti(Jazyk::Sk, r).0.len();
                match k {
                    Kluc::Hore if i > 0 => self.okno = OknoNastaveni::Vyber(r, i - 1),
                    Kluc::Dole if i + 1 < n => self.okno = OknoNastaveni::Vyber(r, i + 1),
                    Kluc::Ok => {
                        // H193: 0 = Inteligentný výber, 1 = pôvodný / vypnuté, 2 … jazyky
                        let jazyk = |i: usize| i.checked_sub(2).map(|i| JAZYKY[i].to_string());
                        let prikaz = match r {
                            RiadokNastaveni::JazykZvuku if i == 0 => {
                                self.udaje.inteligentny_zvuk = true;
                                PrikazNastaveni::Inteligentny { zvuk: true }
                            }
                            RiadokNastaveni::JazykTitulkov if i == 0 => {
                                self.udaje.inteligentne_titulky = true;
                                PrikazNastaveni::Inteligentny { zvuk: false }
                            }
                            RiadokNastaveni::JazykZvuku => {
                                self.udaje.inteligentny_zvuk = false;
                                self.udaje.jazyk_zvuku = jazyk(i);
                                PrikazNastaveni::JazykZvuku(jazyk(i))
                            }
                            RiadokNastaveni::JazykTitulkov => {
                                self.udaje.inteligentne_titulky = false;
                                self.udaje.jazyk_titulkov = jazyk(i);
                                PrikazNastaveni::JazykTitulkov(jazyk(i))
                            }
                            _ => {
                                let v = VelkostTitulkov::VSETKY[i.min(2)];
                                self.udaje.velkost_titulkov = v;
                                PrikazNastaveni::VelkostTitulkov(v)
                            }
                        };
                        self.okno = OknoNastaveni::Ziadne;
                        // H193: popis inteligentného výberu sa ukáže alebo skryje
                        self.zostav(Some(r));
                        return OdozvaNastaveni { prikaz: Some(prikaz), prekresli: Self::cela() };
                    }
                    Kluc::Spat | Kluc::Vlavo => {
                        self.okno = OknoNastaveni::Ziadne;
                        return OdozvaNastaveni { prikaz: None, prekresli: Self::cela() };
                    }
                    _ => return nic,
                }
                OdozvaNastaveni { prikaz: None, prekresli: Some(self.oblast_vyberu()) }
            }
            OknoNastaveni::Odhlasenie(ano) => match k {
                Kluc::Vlavo | Kluc::Vpravo => {
                    self.okno = OknoNastaveni::Odhlasenie(!ano);
                    OdozvaNastaveni { prikaz: None, prekresli: Self::cela() }
                }
                Kluc::Ok => {
                    self.okno = OknoNastaveni::Ziadne;
                    OdozvaNastaveni {
                        prikaz: ano.then_some(PrikazNastaveni::Odhlasit),
                        prekresli: Self::cela(),
                    }
                }
                Kluc::Spat => {
                    self.okno = OknoNastaveni::Ziadne;
                    OdozvaNastaveni { prikaz: None, prekresli: Self::cela() }
                }
                _ => nic,
            },
            OknoNastaveni::Ziadne => {
                let stary = (self.zamerany, self.posun_y);
                match k {
                    Kluc::Hore | Kluc::Dole => {
                        let smer: isize = if k == Kluc::Hore { -1 } else { 1 };
                        let mut i = self.zamerany as isize + smer;
                        while i >= 0 && (i as usize) < self.prvky.len() {
                            if matches!(self.prvky[i as usize], Prvok::Riadok(_)) {
                                self.zamerany = i as usize;
                                break;
                            }
                            i += smer;
                        }
                        self.posun();
                    }
                    Kluc::Ok => {
                        let Some(r) = self.zameranie() else { return nic };
                        if !self.aktivny(r) {
                            return nic;
                        }
                        return match r {
                            RiadokNastaveni::Sluzba(i) => OdozvaNastaveni {
                                prikaz: Some(PrikazNastaveni::Prepoj(self.udaje.sluzby[i].id.clone())),
                                prekresli: None,
                            },
                            RiadokNastaveni::Adresa => {
                                OdozvaNastaveni { prikaz: Some(PrikazNastaveni::Adresa), prekresli: None }
                            }
                            RiadokNastaveni::Odhlasit => {
                                self.okno = OknoNastaveni::Odhlasenie(false);
                                OdozvaNastaveni { prikaz: None, prekresli: Self::cela() }
                            }
                            // H206: panel tematických zoznamov vpravo (prvá položka – blok v menu)
                            RiadokNastaveni::Tematicke => {
                                self.okno = OknoNastaveni::Tematicke(0);
                                OdozvaNastaveni { prikaz: None, prekresli: Self::cela() }
                            }
                            _ => {
                                let (_, i) = self.moznosti(Jazyk::Sk, r);
                                self.okno = OknoNastaveni::Vyber(r, i);
                                // riadok stratí rámik a dostane zvýraznenie, vpravo sa otvorí výber
                                let o = self.na_obrazovke(self.zamerany);
                                let riadok = Obdlznik::novy(o.x - 12.0, o.y - 12.0, o.w + 24.0, o.h + 24.0);
                                OdozvaNastaveni {
                                    prikaz: None,
                                    prekresli: Some(riadok.spoj(&self.oblast_vyberu())),
                                }
                            }
                        };
                    }
                    Kluc::Spat => {
                        return OdozvaNastaveni { prikaz: Some(PrikazNastaveni::Zavriet), prekresli: None };
                    }
                    _ => return nic,
                }
                if (self.zamerany, self.posun_y) == stary {
                    return nic;
                }
                if self.posun_y != stary.1 {
                    return OdozvaNastaveni { prikaz: None, prekresli: Self::cela() };
                }
                let a = self.na_obrazovke(stary.0);
                let b = self.na_obrazovke(self.zamerany);
                let d = 12.0;
                let o = a.spoj(&b);
                OdozvaNastaveni {
                    prikaz: None,
                    prekresli: Some(Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, o.h + 2.0 * d)),
                }
            }
        }
    }

    // ------------------------------------------------------------------------------------------ kreslenie

    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        k.text(
            texty::text(j, "s3.nastavenia.nadpis"),
            st.okraj_x(),
            st.okraj_y() + HORE * st.nadpis.velkost,
            st.nadpis,
            t.text,
        );
        let hore = self.hore();
        let sirka = self.sirka();
        let p = r(28.0);
        for (i, prvok) in self.prvky.iter().enumerate() {
            let o = self.na_obrazovke(i);
            // len celé prvky v bezpečnej ploche pod nadpisom
            if o.y < hore - 0.5 || o.y + o.h > H - st.okraj_y() + 0.5 {
                continue;
            }
            match prvok {
                Prvok::Nadpis(kl) => {
                    // nadpis skupiny len s jej prvým riadkom (nie osamotený dole)
                    let dalsi = self.na_obrazovke(i + 1);
                    if dalsi.y + dalsi.h > H - st.okraj_y() + 0.5 {
                        continue;
                    }
                    let z = o.y + o.h - self.pod_nadpisom() + DOLE * st.popis.velkost;
                    k.text(&skrat(&k, texty::text(j, kl), sirka, st.popis), o.x, z, st.popis, t.text_druhy);
                }
                Prvok::Popis(kl) => {
                    // H193: jeden riadok malým písmom pod riadkami jazykov (skrátený do šírky zoznamu)
                    let z = o.y + o.h - r(4.0) + DOLE * st.popis.velkost;
                    k.text(
                        &skrat(&k, texty::text(j, kl), sirka, st.popis),
                        o.x + p,
                        z,
                        st.popis,
                        t.text_druhy,
                    );
                }
                Prvok::Riadok(rd) => {
                    let zamerany = i == self.zamerany && self.okno == OknoNastaveni::Ziadne;
                    let vybrany = matches!(self.okno, OknoNastaveni::Vyber(x, _) if x == *rd)
                        || (*rd == RiadokNastaveni::Tematicke
                            && matches!(self.okno, OknoNastaveni::Tematicke(_)));
                    let fill = if zamerany {
                        zmiesaj(t.plocha_vyssia, t.akcent, 70)
                    } else if vybrany {
                        zmiesaj(t.plocha_vyssia, t.akcent, 30)
                    } else {
                        t.plocha_vyssia
                    };
                    k.obdlznik(o.x, o.y, o.w, o.h, R_VELKE, fill);
                    let nazov = match rd {
                        RiadokNastaveni::JazykZvuku => {
                            texty::text(j, "s3.nastavenia.jazyk_zvuku").to_string()
                        }
                        RiadokNastaveni::JazykTitulkov => {
                            texty::text(j, "s3.nastavenia.jazyk_titulkov").to_string()
                        }
                        RiadokNastaveni::VelkostTitulkov => {
                            texty::text(j, "s3.nastavenia.velkost_titulkov").to_string()
                        }
                        RiadokNastaveni::Sluzba(s) => self.udaje.sluzby[*s].nazov.clone(),
                        RiadokNastaveni::Tematicke => texty::text(j, "s3.tematicke.nadpis").to_string(),
                        RiadokNastaveni::Adresa => texty::text(j, "s3.nastavenia.adresa").to_string(),
                        RiadokNastaveni::Odhlasit => texty::text(j, "s3.nastavenia.odhlasit").to_string(),
                    };
                    let z = zakladna_v_strede(o.y, o.h, st.text);
                    let farba = if self.aktivny(*rd) { t.text } else { t.text_druhy };
                    // hodnota vpravo dostane najviac 45 % šírky, názov zvyšok
                    let hodnota =
                        self.hodnota(j, *rd).map(|h| skrat(&k, &h, (o.w - 2.0 * p) * 0.45, st.text));
                    let w_h = hodnota.as_ref().map_or(0.0, |h| k.sirka(h, st.text) + r(24.0));
                    k.text(&skrat(&k, &nazov, o.w - 2.0 * p - w_h, st.text), o.x + p, z, st.text, farba);
                    if let Some(h) = hodnota {
                        // na ploche riadku má sivý text malý kontrast – hodnota v plnej farbe textu
                        k.text_vpravo(&h, o.x + o.w - p, z, st.text, t.text);
                    }
                    if zamerany {
                        prvky_tv::zameranie(&mut k, t, o.x, o.y, o.w, o.h, R_VELKE);
                    }
                }
            }
        }
        // posuvník vpravo od zoznamu – zoznam pokračuje (vlastník 5. 12.)
        let dole = H - st.okraj_y() - 8.0;
        let koniec = self.prvky.len().checked_sub(1).map_or(hore, |i| {
            let o = self.prvok(i);
            o.y + o.h
        });
        prvky_tv::posuvnik(
            &mut k,
            t,
            st.okraj_x() + self.sirka() + r(16.0),
            hore,
            r(prvky_tv::SIRKA_POSUVNIKA),
            dole - hore,
            self.posun_y,
            dole - hore,
            koniec - hore,
        );
        match self.okno {
            OknoNastaveni::Vyber(rd, zam) => self.kresli_vyber(&mut k, v, rd, zam),
            OknoNastaveni::Odhlasenie(ano) => self.kresli_odhlasenie(&mut k, v, ano),
            OknoNastaveni::Tematicke(zam) => self.kresli_tematicke(&mut k, v, zam),
            OknoNastaveni::Ziadne => {}
        }
        k
    }

    fn kresli_vyber(&self, k: &mut Kreslic, v: &Vzhlad, rd: RiadokNastaveni, zam: usize) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let (moznosti, vybrana) = self.moznosti(j, rd);
        let o = self.oblast_vyberu();
        let (x, y0, w, h) = (o.x + 8.0, o.y + 8.0, o.w - 16.0, o.h - 16.0);
        let p = r(24.0);
        let rh = (HORE - DOLE) * st.text.velkost + r(24.0);
        let vidno = (((h - 2.0 * p) / rh).floor() as usize).max(1);
        let n = moznosti.len();
        let pocet = n.min(vidno);
        let od = zam.saturating_sub(pocet - 1).min(n - pocet);
        let vyska = pocet as f32 * rh + 2.0 * p;
        let y = y0 + (h - vyska).max(0.0) / 2.0;
        k.obdlznik(x, y, w, vyska, R_VELKE, t.okolie);
        k.ram_dnu(x, y, w, vyska, R_VELKE, 2.0, t.okraj_silny);
        let vyber = zmiesaj(t.plocha_vyssia, t.akcent, 70);
        for (i, text) in moznosti.iter().enumerate().skip(od).take(pocet) {
            let ry = y + p + (i - od) as f32 * rh;
            let (rx, rw) = (x + p / 2.0, w - p);
            let zamerany = i == zam;
            if zamerany {
                k.obdlznik(rx, ry, rw, rh - r(6.0), r(12.0), vyber);
            }
            let rk = (st.text.velkost * 0.42).round();
            let (cx, cy) = (rx + p / 2.0 + rk, ry + (rh - r(6.0)) / 2.0);
            if i == vybrana {
                k.kruh(cx, cy, rk, t.text);
            } else {
                let hr = r(4.0).max(3.0);
                k.ram(
                    cx - rk + hr / 2.0,
                    cy - rk + hr / 2.0,
                    2.0 * rk - hr,
                    2.0 * rk - hr,
                    rk - hr / 2.0,
                    hr,
                    t.text,
                );
            }
            let tx = cx + rk + r(16.0);
            k.text(
                &skrat(k, text, rx + rw - p / 2.0 - tx, st.text),
                tx,
                zakladna_v_strede(ry, rh - r(6.0), st.text),
                st.text,
                t.text,
            );
            if zamerany {
                prvky_tv::zameranie(k, t, rx, ry, rw, rh - r(6.0), r(12.0));
            }
        }
    }

    /// **H206:** klávesy v paneli tematických zoznamov: hore a dole, OK prepne políčko (panel ostane), Späť
    /// alebo ◀ zavrie.
    fn kluc_tematickych(&mut self, k: Kluc, i: usize) -> OdozvaNastaveni {
        let Some(t) = self.udaje.tematicke.as_mut() else {
            self.okno = OknoNastaveni::Ziadne;
            return OdozvaNastaveni { prikaz: None, prekresli: Self::cela() };
        };
        let n = t.zoznamy.len() + 1;
        let prikaz = match k {
            Kluc::Hore if i > 0 => {
                self.okno = OknoNastaveni::Tematicke(i - 1);
                None
            }
            Kluc::Dole if i + 1 < n => {
                self.okno = OknoNastaveni::Tematicke(i + 1);
                None
            }
            Kluc::Ok if i == 0 => {
                t.blok = !t.blok;
                Some(PrikazNastaveni::TematickyBlok(t.blok))
            }
            Kluc::Ok => {
                let z = &mut t.zoznamy[i - 1];
                z.zapnuty = !z.zapnuty;
                Some(PrikazNastaveni::TematickyZoznam { index: i - 1, zapnut: z.zapnuty })
            }
            Kluc::Spat | Kluc::Vlavo => {
                self.okno = OknoNastaveni::Ziadne;
                None
            }
            _ => return OdozvaNastaveni::default(),
        };
        // riadok vľavo (počet v menu) aj panel – celá obrazovka
        OdozvaNastaveni { prikaz, prekresli: Self::cela() }
    }

    /// **H206:** panel tematických zoznamov vpravo: zaškrtávacie políčka (blok v menu, zoznamy – nadpis tučne,
    /// stav vpravo malým písmom), dole kde sa pravidlá menia.
    fn kresli_tematicke(&self, k: &mut Kreslic, v: &Vzhlad, zam: usize) {
        let Some(tm) = &self.udaje.tematicke else { return };
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let o = self.oblast_vyberu();
        let (x, y0, w, h) = (o.x + 8.0, o.y + 8.0, o.w - 16.0, o.h - 16.0);
        let p = r(24.0);
        let rh = (HORE - DOLE) * st.text.velkost + r(24.0);
        let pomoc = prvky_tv::zalom(k, texty::text(j, "s3.tematicke.subor"), w - 2.0 * p, st.popis);
        let pomoc = &pomoc[..pomoc.len().min(2)];
        let vyska_pomoci = pomoc.len() as f32 * prvky_tv::rozstup_riadkov(st.popis) + r(12.0);
        let n = tm.zoznamy.len() + 1;
        let vidno = (((h - 2.0 * p - vyska_pomoci) / rh).floor() as usize).max(1);
        let pocet = n.min(vidno);
        let od = zam.saturating_sub(pocet - 1).min(n - pocet);
        let vyska = pocet as f32 * rh + 2.0 * p + vyska_pomoci;
        let y = y0 + (h - vyska).max(0.0) / 2.0;
        k.obdlznik(x, y, w, vyska, R_VELKE, t.okolie);
        k.ram_dnu(x, y, w, vyska, R_VELKE, 2.0, t.okraj_silny);
        let vyber = zmiesaj(t.plocha_vyssia, t.akcent, 70);
        let tucne = Rez { hrubka: st.text.hrubka * TUCNE_MENU, ..st.text };
        for i in od..od + pocet {
            let ry = y + p + (i - od) as f32 * rh;
            let (rx, rw, rv) = (x + p / 2.0, w - p, rh - r(6.0));
            if i == zam {
                k.obdlznik(rx, ry, rw, rv, r(12.0), vyber);
            }
            let (zvoleny, text, stav, rez) = match i {
                0 => (tm.blok, texty::text(j, "s3.tematicke.blok").to_string(), None, st.text),
                i => {
                    let z = &tm.zoznamy[i - 1];
                    (z.zapnuty, z.nadpis.clone(), Some(z.stav), tucne)
                }
            };
            // políčko: zvolené plné s fajkou, ostatné obrys (stav tvarom – ako filtre knižnice); vo výške veľkého
            // písmena (hustá stupnica – menšie by fajku nebolo vidno)
            let rk = (st.text.velkost * 0.5).round();
            let (x0, yk) = (rx + p / 2.0, ry + rv / 2.0 - rk);
            // vypnutý blok: zoznamy stlmené (voľby ostávajú)
            let farba = if i > 0 && !tm.blok && i != zam { t.text_druhy } else { t.text };
            if zvoleny {
                k.obdlznik(x0, yk, 2.0 * rk, 2.0 * rk, r(6.0), farba);
                k.ikona(Ikona::Fajka, x0 + rk * 0.25, yk + rk * 0.25, rk * 1.5, t.plocha);
            } else {
                let hr = r(4.0).max(3.0);
                k.ram(x0 + hr / 2.0, yk + hr / 2.0, 2.0 * rk - hr, 2.0 * rk - hr, r(6.0), hr, farba);
            }
            let tx = x0 + 2.0 * rk + r(16.0);
            let stav_text = stav.map(|s| {
                texty::text(
                    j,
                    match s {
                        StavPravidla::Teraz => "s3.tematicke.teraz",
                        StavPravidla::MimoObdobia => "s3.tematicke.mimo",
                        StavPravidla::BezZoznamu => "s3.tematicke.bez_zoznamu",
                        StavPravidla::BezTerminov => "s3.tematicke.bez_terminov",
                        StavPravidla::Hlada => "s3.tematicke.hlada",
                    },
                )
            });
            let w_stav = stav_text.map_or(0.0, |s| k.sirka(s, st.popis) + r(16.0));
            let zaklad = zakladna_v_strede(ry, rv, rez);
            k.text(&skrat(k, &text, rx + rw - p / 2.0 - w_stav - tx, rez), tx, zaklad, rez, farba);
            if let Some(s) = stav_text {
                // stav malým písmom, v menu výraznejšie (akcent v texte)
                // na zameranom riadku (akcentová plocha) plná farba textu – kontrast
                let f = match stav {
                    _ if i == zam => t.text,
                    Some(StavPravidla::Teraz) => t.akcent_v_texte,
                    _ => t.text_druhy,
                };
                k.text_vpravo(s, rx + rw - p / 2.0, zaklad, st.popis, f);
            }
            if i == zam {
                prvky_tv::zameranie(k, t, rx, ry, rw, rv, r(12.0));
            }
        }
        let mut z = y + p + pocet as f32 * rh + r(12.0) + HORE * st.popis.velkost;
        for riadok in pomoc {
            k.text(riadok, x + p, z, st.popis, t.text_druhy);
            z += prvky_tv::rozstup_riadkov(st.popis);
        }
    }

    fn kresli_odhlasenie(&self, k: &mut Kreslic, v: &Vzhlad, ano: bool) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        k.obdlznik_a(0.0, 0.0, W, H, 0.0, 0x000000, 140.0);
        let w = r(1000.0).min(W - 2.0 * st.okraj_x());
        let p = r(48.0);
        let riadky =
            prvky_tv::zalom(k, texty::text(j, "s3.nastavenia.odhlasit_otazka"), w - 2.0 * p, st.text);
        let rh = prvky_tv::rozstup_riadkov(st.text);
        let th = r(72.0).max((HORE - DOLE) * st.text.velkost + r(16.0));
        let h = (2.0 * p + riadky.len() as f32 * rh + r(32.0) + th).min(H - 2.0 * st.okraj_y());
        let (x, y) = ((W - w) / 2.0, (H - h) / 2.0);
        // nepriehľadný panel – sklo nad stmaveným obrazom by text stlmilo
        k.obdlznik(x, y, w, h, R_VELKE, t.plocha);
        k.ram_dnu(x, y, w, h, R_VELKE, 2.0, t.okraj_silny);
        let mut z = y + p + HORE * st.text.velkost;
        for riadok in &riadky {
            k.text(riadok, x + p, z, st.text, t.text);
            z += rh;
        }
        let ty = y + h - p - th;
        let mut tx = x + p;
        for (i, kl) in ["s3.nastavenia.odhlasit", "s3.nastavenia.zrusit"].iter().enumerate() {
            let s = texty::text(j, kl);
            let tw = k.sirka(s, st.text) + r(64.0);
            let zamerany = (i == 0) == ano;
            let fill = if zamerany { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
            k.obdlznik(tx, ty, tw, th, th / 2.0, fill);
            k.text_v_strede(s, tx, tw, zakladna_v_strede(ty, th, st.text), st.text, t.text);
            if zamerany {
                prvky_tv::zameranie(k, t, tx, ty, tw, th, th / 2.0);
            }
            tx += tw + r(24.0);
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};

    /// Spodok posledného prvku zoznamu (bez posunu) – zoznam je na jednej obrazovke, keď je nad okrajom.
    fn spodok(st: StupnicaTv, sluzieb: usize, inteligentny: bool) -> f32 {
        let u = UdajeNastaveni {
            inteligentny_zvuk: inteligentny,
            inteligentne_titulky: inteligentny,
            sluzby: (0..sluzieb)
                .map(|i| SluzbaNastaveni {
                    id: format!("s{i}"),
                    nazov: "Služba".into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let n = NastaveniaS3::nove(st, u);
        let o = n.prvok(n.prvky.len() - 1);
        o.y + o.h
    }

    /// **H193 (A: „Nastavenia na 02 musia ostať na jednej obrazovke“):** popis inteligentného výberu (jeden riadok
    /// malým písmom) pridá len svoju výšku; pri dvoch službách a bežnom písme sa zoznam zmestí bez posunu.
    #[test]
    fn h193_popis_inteligentneho_vyberu_na_jednej_obrazovke() {
        for (meno, st) in [
            ("referenčná", StupnicaTv::REFERENCNA),
            ("95 × 54 cm, bežné", StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne))),
        ] {
            let dole = H - st.okraj_y() - 8.0;
            for sluzieb in 0..=2 {
                let (bez, s) = (spodok(st, sluzieb, false), spodok(st, sluzieb, true));
                println!(
                    "H193 nastavenia {meno}, služieb {sluzieb}: spodok {bez:.0} → {s:.0} (okraj {dole:.0})"
                );
                assert!(s <= dole, "{meno}, služieb {sluzieb}: {s} > {dole}");
            }
            // popis sa zmestí celý (bez skrátenia) do šírky zoznamu v každom jazyku
            // (H199: Nastavenia S3 sa po H194 kreslia v hustej stupnici – meria sa jej písmom)
            let n = NastaveniaS3::nove(st, UdajeNastaveni::default());
            let sn = *n.stupnica();
            let k = Kreslic::novy(W, H, 1.0, 0);
            for j in [Jazyk::Cs, Jazyk::Sk, Jazyk::En] {
                let t = texty::text(j, "s3.nastavenia.inteligentny_popis");
                let w = k.sirka(t, sn.popis);
                println!("H193 popis {meno} {j:?}: {w:.0} z {:.0}", n.sirka() - sn.rozmer(28.0));
                assert!(w <= n.sirka() - sn.rozmer(28.0), "{meno} {j:?}: popis {w} je širší ako zoznam");
            }
        }
    }
}

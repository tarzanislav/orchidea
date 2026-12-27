//! Pridanie zdroja IPTV (I3): výber druhu – **zoznam M3U** (adresa) alebo **Xtream Codes** (server, meno, heslo) –
//! a polia po krokoch, každé so spoločným [`ZadanieTextu`] (heslo skryté). Posledný krok vráti
//! [`PrikazZdroja::Uloz`]; hostiteľ zdroj overí (A, I1) a obrazovku zavrie, alebo pošle chybu – obrazovka sa vráti
//! na krok, ktorého sa chyba týka, s hlásením pod poľom.
//!
//! **Adresa, meno ani heslo sa nezapisujú do záznamu:** `Debug` obrazovky aj [`ZadanyZdroj`] ich nevypíše.

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::texty;
use crate::udalosti::Kluc;
use crate::zadanie::{DruhKlavesnice, OdozvaZadania, Pole, UdalostZadania, ZadanieTextu};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};
use std::fmt;

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Druh zdroja IPTV.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhZdroja {
    /// zoznam staníc M3U (adresa)
    M3u,
    /// server Xtream Codes (server, meno, heslo)
    Xtream,
}

/// Zadaný zdroj – `Debug` nevypíše adresu, meno ani heslo.
#[derive(Clone, PartialEq, Eq)]
pub enum ZadanyZdroj {
    M3u {
        adresa: String,
        /// prázdny = hostiteľ dá meno podľa adresy
        nazov: String,
    },
    Xtream {
        server: String,
        meno: String,
        heslo: String,
        nazov: String,
    },
}

impl fmt::Debug for ZadanyZdroj {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ZadanyZdroj::M3u { .. } => write!(f, "ZadanyZdroj::M3u(…)"),
            ZadanyZdroj::Xtream { .. } => write!(f, "ZadanyZdroj::Xtream(…)"),
        }
    }
}

/// Chyba overenia zdroja od hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChybaZdroja {
    /// adresa nie je platná alebo server neodpovedá → krok adresy (servera)
    Adresa,
    /// server odmietol meno alebo heslo → krok mena
    Prihlasenie,
    /// zoznam staníc sa nepodarilo prečítať → krok adresy
    Zoznam,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UdalostZdroja {
    Kluc(Kluc),
    Chyba(ChybaZdroja),
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrikazZdroja {
    /// overiť a uložiť zdroj (počas overovania obrazovka ukazuje „Overujem…“)
    Uloz(ZadanyZdroj),
    /// Späť počas overovania – výsledok zahodiť
    ZrusOverenie,
    /// zavrieť obrazovku bez uloženia
    Zavriet,
}

/// Odozva obrazovky: príkaz a oblasť na prekreslenie.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaZdroja {
    pub prikaz: Option<PrikazZdroja>,
    pub prekresli: Option<Obdlznik>,
}

/// Pole formulára.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoleZdroja {
    Adresa,
    Server,
    Meno,
    Heslo,
    Nazov,
}

impl PoleZdroja {
    fn definicia(self, posledne: bool) -> Pole {
        let potvrdit = if posledne { "iptv.zdroj.ulozit" } else { "iptv.zdroj.dalej" };
        let (nadpis, navod, napoveda, klavesnica, skryte, povinne) = match self {
            PoleZdroja::Adresa => (
                "iptv.zdroj.adresa",
                "iptv.zdroj.adresa_navod",
                Some("zadanie.napoveda_adresy"),
                DruhKlavesnice::Text,
                false,
                true,
            ),
            PoleZdroja::Server => (
                "iptv.zdroj.server",
                "iptv.zdroj.server_navod",
                Some("zadanie.napoveda_adresy"),
                DruhKlavesnice::Adresa,
                false,
                true,
            ),
            PoleZdroja::Meno => {
                ("iptv.zdroj.meno", "iptv.zdroj.meno_navod", None, DruhKlavesnice::Text, false, true)
            }
            PoleZdroja::Heslo => {
                ("iptv.zdroj.heslo", "iptv.zdroj.heslo_navod", None, DruhKlavesnice::Text, true, true)
            }
            PoleZdroja::Nazov => {
                ("iptv.zdroj.nazov", "iptv.zdroj.nazov_navod", None, DruhKlavesnice::Text, false, false)
            }
        };
        Pole {
            nadpis,
            navod: Some(navod),
            napoveda,
            klavesnica,
            skryte,
            povinne,
            // H455: adresa, meno a heslo zdroja – číslica píše číslicu prvú; názov je voľný text (T9 písmená)
            udaje: self != PoleZdroja::Nazov,
            potvrdit,
            spat: "iptv.zdroj.spat_krok",
        }
    }
}

fn polia(d: DruhZdroja) -> &'static [PoleZdroja] {
    match d {
        DruhZdroja::M3u => &[PoleZdroja::Adresa, PoleZdroja::Nazov],
        DruhZdroja::Xtream => &[PoleZdroja::Server, PoleZdroja::Meno, PoleZdroja::Heslo, PoleZdroja::Nazov],
    }
}

/// Krok obrazovky.
#[derive(Clone)]
enum Krok {
    /// výber druhu; zameraná voľba 0 = M3U, 1 = Xtream
    Druh(usize),
    /// pole `i` z `polia(druh)`
    Pole(usize, Box<ZadanieTextu>),
    Overujem,
}

/// Rozloženie okna výberu druhu a okna „Overujem“.
#[derive(Debug, Clone, PartialEq)]
struct Rozlozenie {
    panel: Obdlznik,
    p: f32,
    nadpis: f32,
    /// účarie prvého riadku návodu (pri veľkom písme sa vynechá)
    navod: Option<f32>,
    volby: [Obdlznik; 2],
    /// účarie riadku „Späť“ (pri veľkom písme sa vynechá)
    spat: Option<f32>,
}

fn rozloz(st: &StupnicaTv) -> Rozlozenie {
    let r = |b: f32| st.rozmer(b);
    let p = r(40.0).min(56.0);
    let w = r(960.0).min(W - 2.0 * st.okraj_x());
    let vnutri = w - 2.0 * p;
    // voľba: nadpis voľby a popis pod ním
    let volba_h = r(28.0) + st.text.velkost + rozstup_riadkov(st.text)
        - orchidea_pismo::DOLE * st.popis.velkost
        + r(28.0);
    let navod_h = r(24.0) + 2.0 * rozstup_riadkov(st.text);
    let spat_h = r(24.0) + st.popis.velkost;
    let vyska = |navod: bool, spat: bool| {
        p + st.nadpis.velkost - orchidea_pismo::DOLE * st.nadpis.velkost
            + if navod { navod_h } else { 0.0 }
            + r(24.0)
            + 2.0 * volba_h
            + r(16.0)
            + if spat { spat_h } else { 0.0 }
            + p
    };
    // pri veľkom písme sa najprv vynechá návod, potom riadok „Späť“
    let dostupne = H - 2.0 * st.okraj_y();
    let (navod, spat) = [(true, true), (false, true), (false, false)]
        .into_iter()
        .find(|&(n, s)| vyska(n, s) <= dostupne)
        .unwrap_or((false, false));
    let h = vyska(navod, spat);
    let panel = Obdlznik::novy((W - w) / 2.0, ((H - h) / 2.0).max(st.okraj_y()), w, h);
    let x = panel.x + p;
    let nadpis = panel.y + p + st.nadpis.velkost;
    let pod_nadpisom = nadpis - orchidea_pismo::DOLE * st.nadpis.velkost;
    let navod_z = navod
        .then(|| pod_nadpisom + r(24.0) + (orchidea_pismo::HORE - 1.0) * st.text.velkost + st.text.velkost);
    let y0 = pod_nadpisom + if navod { navod_h } else { 0.0 } + r(24.0);
    let volby =
        [Obdlznik::novy(x, y0, vnutri, volba_h), Obdlznik::novy(x, y0 + volba_h + r(16.0), vnutri, volba_h)];
    let spat = spat.then(|| volby[1].y + volba_h + r(24.0) + st.popis.velkost);
    Rozlozenie { panel, p, nadpis, navod: navod_z, volby, spat }
}

/// Obrazovka pridania zdroja IPTV.
#[derive(Clone)]
pub struct PridanieZdroja {
    stupnica: StupnicaTv,
    roz: Rozlozenie,
    druh: DruhZdroja,
    /// zadané hodnoty polí v poradí `polia(druh)`
    hodnoty: Vec<String>,
    krok: Krok,
}

impl fmt::Debug for PridanieZdroja {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PridanieZdroja").field("druh", &self.druh).field("krok", &self.stav()).finish()
    }
}

/// Stav obrazovky navonok (bez textov).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StavZdroja {
    Druh { zamerany: DruhZdroja },
    Pole(PoleZdroja),
    Overujem,
}

impl PridanieZdroja {
    /// Nová obrazovka na výbere druhu (zameraný zoznam M3U).
    pub fn nova(st: StupnicaTv) -> PridanieZdroja {
        PridanieZdroja {
            stupnica: st,
            roz: rozloz(&st),
            druh: DruhZdroja::M3u,
            hodnoty: Vec::new(),
            krok: Krok::Druh(0),
        }
    }

    pub fn stav(&self) -> StavZdroja {
        match &self.krok {
            Krok::Druh(i) => {
                StavZdroja::Druh { zamerany: if *i == 0 { DruhZdroja::M3u } else { DruhZdroja::Xtream } }
            }
            Krok::Pole(i, _) => StavZdroja::Pole(polia(self.druh)[*i]),
            Krok::Overujem => StavZdroja::Overujem,
        }
    }

    /// Zadanie práve ukázaného poľa (na skúšky a pre hostiteľa – napr. počet znakov).
    pub fn zadanie(&self) -> Option<&ZadanieTextu> {
        match &self.krok {
            Krok::Pole(_, z) => Some(z),
            _ => None,
        }
    }

    /// Obdĺžnik voľby druhu (0 = M3U, 1 = Xtream).
    pub fn volba(&self, i: usize) -> Option<Obdlznik> {
        self.roz.volby.get(i).copied()
    }

    fn cela() -> Option<Obdlznik> {
        Some(Obdlznik::novy(0.0, 0.0, W, H))
    }

    /// Otvorí pole `i` (s doteraz zadanou hodnotou na úpravu).
    fn otvor(&mut self, i: usize, chyba: Option<&'static str>) {
        let p = polia(self.druh);
        let mut z = ZadanieTextu::nove(
            self.stupnica,
            p[i].definicia(i + 1 == p.len()),
            self.hodnoty.get(i).map(String::as_str),
        )
        .s_krokom(i as u8 + 2, p.len() as u8 + 1);
        if let Some(ch) = chyba {
            z.udalost(UdalostZadania::Chyba(ch));
        }
        self.krok = Krok::Pole(i, Box::new(z));
    }

    fn zadany(&self) -> ZadanyZdroj {
        let h = |i: usize| self.hodnoty.get(i).cloned().unwrap_or_default();
        match self.druh {
            DruhZdroja::M3u => ZadanyZdroj::M3u { adresa: h(0), nazov: h(1) },
            DruhZdroja::Xtream => ZadanyZdroj::Xtream { server: h(0), meno: h(1), heslo: h(2), nazov: h(3) },
        }
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostZdroja) -> OdozvaZdroja {
        let nic = OdozvaZdroja::default();
        match u {
            UdalostZdroja::Chyba(ch) => {
                if !matches!(self.krok, Krok::Overujem) {
                    return nic;
                }
                let (pole, text) = match ch {
                    ChybaZdroja::Adresa => (0, "iptv.chyba.adresa"),
                    ChybaZdroja::Zoznam => (0, "iptv.chyba.zoznam"),
                    ChybaZdroja::Prihlasenie if self.druh == DruhZdroja::Xtream => {
                        (1, "iptv.chyba.prihlasenie")
                    }
                    ChybaZdroja::Prihlasenie => (0, "iptv.chyba.prihlasenie"),
                };
                self.otvor(pole, Some(text));
                OdozvaZdroja { prikaz: None, prekresli: Self::cela() }
            }
            UdalostZdroja::Kluc(k) => match &mut self.krok {
                Krok::Druh(i) => {
                    let i = *i;
                    match k {
                        Kluc::Hore | Kluc::Vlavo if i == 1 => {
                            self.krok = Krok::Druh(0);
                            OdozvaZdroja { prikaz: None, prekresli: self.oblast_volieb() }
                        }
                        Kluc::Dole | Kluc::Vpravo if i == 0 => {
                            self.krok = Krok::Druh(1);
                            OdozvaZdroja { prikaz: None, prekresli: self.oblast_volieb() }
                        }
                        Kluc::Ok => {
                            let druh = if i == 0 { DruhZdroja::M3u } else { DruhZdroja::Xtream };
                            if druh != self.druh {
                                self.hodnoty.clear();
                            }
                            self.druh = druh;
                            self.otvor(0, None);
                            OdozvaZdroja { prikaz: None, prekresli: Self::cela() }
                        }
                        Kluc::Spat => OdozvaZdroja { prikaz: Some(PrikazZdroja::Zavriet), prekresli: None },
                        _ => nic,
                    }
                }
                Krok::Pole(i, z) => {
                    let i = *i;
                    match z.udalost(UdalostZadania::Kluc(k)) {
                        OdozvaZadania::Nic => nic,
                        OdozvaZadania::Prekresli(o) => OdozvaZdroja { prikaz: None, prekresli: Some(o) },
                        OdozvaZadania::Hotovo(t) => {
                            if self.hodnoty.len() <= i {
                                self.hodnoty.resize(i + 1, String::new());
                            }
                            self.hodnoty[i] = t;
                            if i + 1 < polia(self.druh).len() {
                                self.otvor(i + 1, None);
                                OdozvaZdroja { prikaz: None, prekresli: Self::cela() }
                            } else {
                                self.krok = Krok::Overujem;
                                OdozvaZdroja {
                                    prikaz: Some(PrikazZdroja::Uloz(self.zadany())),
                                    prekresli: Self::cela(),
                                }
                            }
                        }
                        OdozvaZadania::Spat => {
                            // krok späť; rozpísaný text poľa sa nestratí
                            let text = z.hodnota().to_string();
                            if self.hodnoty.len() <= i {
                                self.hodnoty.resize(i + 1, String::new());
                            }
                            self.hodnoty[i] = text;
                            if i == 0 {
                                self.krok = Krok::Druh(if self.druh == DruhZdroja::M3u { 0 } else { 1 });
                            } else {
                                self.otvor(i - 1, None);
                            }
                            OdozvaZdroja { prikaz: None, prekresli: Self::cela() }
                        }
                    }
                }
                Krok::Overujem => match k {
                    Kluc::Spat => {
                        let n = polia(self.druh).len();
                        self.otvor(n - 1, None);
                        OdozvaZdroja { prikaz: Some(PrikazZdroja::ZrusOverenie), prekresli: Self::cela() }
                    }
                    _ => nic,
                },
            },
        }
    }

    fn oblast_volieb(&self) -> Option<Obdlznik> {
        let [a, b] = self.roz.volby;
        let d = 16.0;
        Some(Obdlznik::novy(a.x - d, a.y - d, a.w + 2.0 * d, b.y + b.h - a.y + 2.0 * d))
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        if let Krok::Pole(_, z) = &self.krok {
            return z.kresli(v, mierka);
        }
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        let pn = ro.panel;
        prvky_tv::panel(&mut k, t, pn.x, pn.y, pn.w, pn.h, None, st.text);
        let x = pn.x + ro.p;
        let sirka = pn.w - 2.0 * ro.p;
        k.text(texty::text(j, "iptv.zdroj.nadpis"), x, ro.nadpis, st.nadpis, t.text);
        let pis_navod = |k: &mut Kreslic, kluc: &str| {
            let Some(zn) = ro.navod else { return };
            let navod = texty::text(j, kluc);
            for rez in [st.text, st.popis] {
                let riadky = prvky_tv::zalom(k, navod, sirka, rez);
                if riadky.len() <= 2 {
                    let mut y = zn;
                    for riadok in riadky {
                        k.text(&riadok, x, y, rez, t.text_druhy);
                        y += rozstup_riadkov(rez);
                    }
                    break;
                }
            }
        };
        match &self.krok {
            Krok::Druh(zamerana) => {
                pis_navod(&mut k, "iptv.zdroj.navod");
                let volby = [
                    ("iptv.zdroj.m3u", "iptv.zdroj.m3u_popis"),
                    ("iptv.zdroj.xtream", "iptv.zdroj.xtream_popis"),
                ];
                for (i, (o, (nazov, popis))) in ro.volby.iter().zip(volby).enumerate() {
                    let rk = r(12.0);
                    let zamerany = *zamerana == i;
                    let fill = if zamerany {
                        orchidea_pismo::zmiesaj(t.plocha_vyssia, t.akcent, 70)
                    } else {
                        t.plocha_vyssia
                    };
                    k.obdlznik(o.x, o.y, o.w, o.h, rk, fill);
                    let tx = o.x + r(28.0);
                    let zn = o.y + r(28.0) + st.text.velkost;
                    k.text(texty::text(j, nazov), tx, zn, st.text, t.text);
                    let popis = texty::text(j, popis);
                    if k.sirka(popis, st.popis) <= o.w - 2.0 * r(28.0) {
                        k.text(popis, tx, zn + rozstup_riadkov(st.text), st.popis, t.text);
                    }
                    if zamerany {
                        prvky_tv::zameranie(&mut k, t, o.x, o.y, o.w, o.h, rk);
                    }
                }
                if let Some(z) = ro.spat {
                    k.text_v_strede(texty::text(j, "s3.spat_zrusit"), x, sirka, z, st.popis, t.text_druhy);
                }
            }
            Krok::Overujem => {
                let o = ro.volby[0];
                k.text(
                    texty::text(j, "iptv.zdroj.overujem"),
                    x,
                    zakladna_v_strede(o.y, o.h, st.text),
                    st.text,
                    t.text,
                );
                if let Some(z) = ro.spat {
                    k.text_v_strede(
                        texty::text(j, "iptv.zdroj.spat_upravit"),
                        x,
                        sirka,
                        z,
                        st.popis,
                        t.text_druhy,
                    );
                }
            }
            Krok::Pole(..) => unreachable!(),
        }
        k
    }
}

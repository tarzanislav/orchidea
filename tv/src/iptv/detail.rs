//! Detail filmu alebo seriálu IPTV (VOD, I3): vľavo názov, údaje (rok · dĺžka · žáner · hodnotenie), popis, réžia
//! a herci, vpravo plagát. Film má tlačidlo **Prehrať**; seriál má **sezóny ako záložky** a **zoznam dielov**
//! (OK na diele = prehrať). Pri veľkom písme bez plagátu (text má celú šírku).
//!
//! Údaje pripraví hostiteľ z `lyra_iptv::xtream::{DetailFilmu, DetailSerialu}` (F); adresy obrazovka nedostane –
//! diel je len jeho id. Plagát si obrazovka vypýta raz (`potrebny_plagat`).
//!
//! **H441 – pamäť polohy IPTV** (vlastník 25. 12. 4:12): hostiteľ dá stav pozerania filmu a dielov
//! ([`DetailVod::nastav_stav`] – vlastná pamäť IPTV, nie Pokračovať servera médií). Rozpozeraný titul má pod
//! tlačidlom alebo v riadku dielu pásik priebehu, dopozeraný ✓. OK na rozpozeranom otvorí **okno s voľbou**
//! „Pokračovať od 42:10“ (zamerané) / „Od začiatku“; Späť okno zavrie.
//!
//! **H469 – Stiahnuť** (aplikácia ORCHIDEA IPTV pre Windows; na krabičke vypnuté, kým hostiteľ nezavolá
//! [`DetailVod::so_stiahnutim`]): film má vedľa Prehrať tlačidlo **Stiahnuť** (◀ ▶), seriál za záložkami sezón
//! **Stiahnuť sezónu** (▶ za poslednou sezónou) a v zameranom riadku dielu **Stiahnuť** (▶). Bez prehrávania
//! (`bez_prehratia`) je Stiahnuť jediné tlačidlo filmu a OK na dieli diel rovno stiahne.

use crate::domov::MIERKA_RIADKOV;
use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::Plagat;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{Rez, StupnicaTv};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Diel seriálu.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DielVod {
    /// id dielu u zdroja (adresu zostaví hostiteľ)
    pub id: String,
    pub sezona: u32,
    pub cislo: Option<u32>,
    pub meno: String,
    pub trvanie_min: Option<u32>,
}

/// Údaje detailu od hostiteľa.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UdajeDetailuVod {
    pub nazov: String,
    pub rok: Option<u32>,
    pub trvanie_min: Option<u32>,
    pub zaner: Option<String>,
    /// hodnotenie 0–10
    pub hodnotenie: Option<f32>,
    pub popis: Option<String>,
    pub reziser: Option<String>,
    pub herci: Option<String>,
    /// zdroj má plagát
    pub plagat: bool,
    /// seriál: čísla sezón v poradí (prázdne = film); diely všetkých sezón
    pub sezony: Vec<u32>,
    pub diely: Vec<DielVod>,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostDetailuVod {
    Kluc(Kluc),
    Plagat(Plagat),
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrikazDetailuVod {
    /// prehrať film
    Prehraj,
    /// prehrať diel seriálu (id)
    PrehrajDiel(String),
    /// **H202:** ☰ (Ponuka) – titul pridaný do Obľúbených filmov a seriálov (`true`) alebo odobratý
    Oblubeny(bool),
    /// **H441:** pokračovať od zapamätanej polohy – film (`None`) alebo diel (id); polohu vie hostiteľ
    Pokracuj(Option<String>),
    /// **H469:** stiahnuť film (`None`) alebo diel (id) – len pri [`DetailVod::so_stiahnutim`]
    Stiahni(Option<String>),
    /// **H469:** stiahnuť všetky diely sezóny (číslo sezóny)
    StiahniSeriu(u32),
    Zavriet,
}

/// **H441:** stav pozerania titulu z pamäte polohy IPTV (dáva hostiteľ).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StavPozeraniaVod {
    /// zastavené na `ms`; dĺžka, ak ju zdroj uvádza (pásik priebehu)
    Rozpozerane { ms: u64, dlzka_ms: Option<u64> },
    /// dopozerané (posledných 5 %) – ✓, spustí sa od začiatku
    Dopozerane,
}

impl StavPozeraniaVod {
    /// Podiel pozretého 0–1 pre pásik priebehu (len rozpozerané so známou dĺžkou).
    fn podiel(self) -> Option<f32> {
        match self {
            StavPozeraniaVod::Rozpozerane { ms, dlzka_ms: Some(d) } if d > 0 => {
                Some((ms as f64 / d as f64).clamp(0.0, 1.0) as f32)
            }
            _ => None,
        }
    }
}

/// **H441:** čas pre okno pokračovania: `42:10`, od hodiny `1:02:05`.
pub fn text_casu(ms: u64) -> String {
    let s = ms / 1000;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// H441: otvorené okno s voľbou Pokračovať / Od začiatku.
#[derive(Debug, Clone, PartialEq)]
struct OknoPokracovania {
    /// diel (id) alebo film (`None`)
    diel: Option<String>,
    ms: u64,
    dlzka_ms: Option<u64>,
    /// zamerané „Pokračovať“ (inak „Od začiatku“)
    pokracovat: bool,
}

/// H469: čo urobí kláves s tlačidlami Stiahnuť.
#[derive(Debug, Clone, PartialEq)]
enum KrokStiahnutia {
    Prikaz(PrikazDetailuVod),
    /// zameranie na tlačidlo Stiahnuť (`true`) alebo späť
    Zameraj(bool),
    /// zo Stiahnuť sezónu do dielov
    DoDielov,
    /// kláves sa spotrebuje bez zmeny
    Nic,
}

/// Odozva obrazovky.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaDetailuVod {
    pub prikaz: Option<PrikazDetailuVod>,
    pub prekresli: Option<Obdlznik>,
}

/// Časť so zameraním.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZonaDetailuVod {
    /// film: tlačidlo Prehrať
    Prehrat,
    Sezony,
    Diely,
}

#[derive(Debug, Clone, PartialEq)]
struct Rozlozenie {
    /// plagát vpravo (pri veľkom písme žiadny)
    plagat: Option<Obdlznik>,
    /// šírka textov vľavo
    sirka: f32,
    /// riadkov popisu
    popis: usize,
    /// horný okraj sezón (seriál) alebo tlačidla (film)
    dole_y: f32,
    riadok_dielu: f32,
}

fn rozloz(st: &StupnicaTv, serial: bool) -> Rozlozenie {
    let r = |b: f32| st.rozmer(b);
    let (x0, x1) = (st.okraj_x(), W - st.okraj_x());
    let plagat = (st.mierka <= MIERKA_RIADKOV).then(|| {
        let w = r(340.0);
        Obdlznik::novy(x1 - w, st.okraj_y(), w, w * 1.5)
    });
    let sirka = plagat.map_or(x1 - x0, |p| p.x - r(48.0) - x0);
    let riadok_dielu = st.text.velkost * (HORE - DOLE) + r(24.0);
    // seriál: dole sezóny a aspoň tri diely; film: tlačidlo
    let dole_h = if serial {
        let sezony = st.text.velkost * (1.0 - 2.0 * DOLE) + r(20.0);
        sezony + r(20.0) + 3.0 * riadok_dielu
    } else {
        st.text.velkost + r(40.0)
    };
    let dole_y = H - st.okraj_y() - dole_h;
    let popis = if serial { 2 } else { 4 };
    Rozlozenie { plagat, sirka, popis, dole_y, riadok_dielu }
}

/// Údaj v riadku pod názvom, ktorý dáva iná obrazovka (detail doplnku): text od zdroja alebo hodnotenie 0–10.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Udaj {
    Text(String),
    Hodnotenie(f32),
}

/// Detail filmu alebo seriálu IPTV.
#[derive(Debug, Clone)]
pub struct DetailVod {
    /// H62: verzia obrazu – nová pri každej zmene, ktorá môže zmeniť obraz ([`DetailVod::verzia_obrazu`])
    verzia: u64,
    stupnica: StupnicaTv,
    roz: Rozlozenie,
    u: UdajeDetailuVod,
    /// riadok údajov namiesto roka, dĺžky, žánru a hodnotenia z `u` (detail doplnku – roky a dĺžka textom)
    udaje: Option<Vec<Udaj>>,
    /// diely bez čísla série – záložka „Diely“ namiesto „Špeciály“
    bez_serii: bool,
    plagat: Option<Plagat>,
    plagat_ziadany: bool,
    zona: ZonaDetailuVod,
    sezona_i: usize,
    diel_i: usize,
    prvy_diel: usize,
    /// **H202:** titul v Obľúbených filmoch a seriáloch (`None` = hostiteľ obľúbené nevedie – detail doplnku)
    oblubeny: Option<bool>,
    /// **H441:** stav pozerania filmu a dielov (id) z pamäte polohy IPTV a otvorené okno pokračovania
    stav_filmu: Option<StavPozeraniaVod>,
    stav_dielov: Vec<(String, StavPozeraniaVod)>,
    okno: Option<OknoPokracovania>,
    /// **H469:** tlačidlá Stiahnuť (`Some(bez_prehratia)`); `None` = ako doteraz (krabička)
    stiahnutie: Option<bool>,
    /// H469: zameranie je na tlačidle Stiahnuť (film), Stiahnuť sezónu (sezóny) alebo Stiahnuť v riadku dielu
    na_stiahnuti: bool,
}

impl DetailVod {
    /// H62 (A 7488953200): verzia obrazu – mení sa pri každej udalosti a nastavení, ktoré môžu zmeniť obraz.
    /// Hostiteľ si pri odchode do zásobníka uloží obraz s verziou; pri návrate s rovnakou verziou ho len prenesie.
    pub fn verzia_obrazu(&self) -> u64 {
        self.verzia
    }

    /// Nový detail; seriál je zameraný na prvom diele prvej sezóny, film na tlačidle Prehrať.
    pub fn novy(st: StupnicaTv, u: UdajeDetailuVod) -> DetailVod {
        let serial = !u.sezony.is_empty();
        DetailVod {
            verzia: crate::domov::nova_verzia(),
            stupnica: st,
            roz: rozloz(&st, serial),
            u,
            udaje: None,
            bez_serii: false,
            plagat: None,
            plagat_ziadany: false,
            zona: if serial { ZonaDetailuVod::Diely } else { ZonaDetailuVod::Prehrat },
            sezona_i: 0,
            diel_i: 0,
            prvy_diel: 0,
            oblubeny: None,
            stav_filmu: None,
            stav_dielov: Vec::new(),
            okno: None,
            stiahnutie: None,
            na_stiahnuti: false,
        }
    }

    /// **H469:** zapne tlačidlá Stiahnuť; `bez_prehratia` = hostiteľ neprehráva (Windows, verzia 1) – film má len
    /// Stiahnuť a OK na dieli ho stiahne.
    pub fn so_stiahnutim(mut self, bez_prehratia: bool) -> DetailVod {
        self.stiahnutie = Some(bez_prehratia);
        self.na_stiahnuti = bez_prehratia && !self.je_serial();
        self
    }

    /// H469: je zameranie na tlačidle Stiahnuť (filmu, sezóny alebo dielu)?
    pub fn na_stiahnuti(&self) -> bool {
        self.na_stiahnuti
    }

    fn bez_prehratia(&self) -> bool {
        self.stiahnutie == Some(true)
    }

    /// **H441:** stav pozerania filmu a dielov z pamäte polohy IPTV (hostiteľ; prázdne = nič zapamätané alebo
    /// voľba „Pamätať polohu IPTV“ vypnutá).
    pub fn nastav_stav(&mut self, film: Option<StavPozeraniaVod>, diely: Vec<(String, StavPozeraniaVod)>) {
        self.verzia = crate::domov::nova_verzia();
        self.stav_filmu = film;
        self.stav_dielov = diely;
    }

    /// H441: stav pozerania filmu.
    pub fn stav_filmu(&self) -> Option<StavPozeraniaVod> {
        self.stav_filmu
    }

    /// H441: stav pozerania dielu (id).
    pub fn stav_dielu(&self, id: &str) -> Option<StavPozeraniaVod> {
        self.stav_dielov.iter().find(|(d, _)| d == id).map(|x| x.1)
    }

    /// **H441 – ďalší diel:** zameranie na diel `id` (jeho sezóna, zoznam posunutý, aby ho bolo vidno); `false` =
    /// taký diel nie je.
    pub fn zamer_diel(&mut self, id: &str) -> bool {
        let Some(s) = self.u.diely.iter().find(|d| d.id == id).map(|d| d.sezona) else { return false };
        let Some(si) = self.u.sezony.iter().position(|&x| x == s) else { return false };
        self.sezona_i = si;
        self.diel_i = self.diely().iter().position(|d| d.id == id).unwrap_or(0);
        self.zona = ZonaDetailuVod::Diely;
        self.posun();
        self.verzia = crate::domov::nova_verzia();
        true
    }

    /// H441: otvorené okno pokračovania – diel (`None` = film), poloha (ms) a či je zamerané „Pokračovať“.
    pub fn okno_pokracovania(&self) -> Option<(Option<&str>, u64, bool)> {
        self.okno.as_ref().map(|o| (o.diel.as_deref(), o.ms, o.pokracovat))
    }

    /// **H202:** je titul v Obľúbených (hostiteľ to vie z karty)? `None` = ☰ nič nerobí a ★ sa nekreslí.
    pub fn nastav_oblubeny(&mut self, ano: Option<bool>) {
        if ano != self.oblubeny {
            self.verzia = crate::domov::nova_verzia();
            self.oblubeny = ano;
        }
    }

    /// H202: titul v Obľúbených?
    pub fn oblubeny(&self) -> Option<bool> {
        self.oblubeny
    }

    /// Riadok údajov a záložka dielov pre detail doplnku (`tv::doplnky::DetailDoplnku`).
    pub(crate) fn pre_doplnok(mut self, udaje: Vec<Udaj>, bez_serii: bool) -> DetailVod {
        self.udaje = Some(udaje);
        self.bez_serii = bez_serii;
        self
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    pub fn je_serial(&self) -> bool {
        !self.u.sezony.is_empty()
    }

    /// Zameraná časť, sezóna a diel (id).
    pub fn zameranie(&self) -> (ZonaDetailuVod, Option<u32>, Option<&str>) {
        let sezona = self.u.sezony.get(self.sezona_i).copied();
        let diel = self.diely().get(self.diel_i).map(|d| d.id.as_str());
        (self.zona, sezona, diel)
    }

    /// Diely vybranej sezóny.
    pub fn diely(&self) -> Vec<&DielVod> {
        let Some(&s) = self.u.sezony.get(self.sezona_i) else { return Vec::new() };
        self.u.diely.iter().filter(|d| d.sezona == s).collect()
    }

    /// Plagát treba (raz).
    /// Šírka plagátu v bodoch (hostiteľ ho pýta v tejto šírke × mierka režimu); `None` – plagát sa nekreslí
    /// (veľké písmo).
    pub fn sirka_plagatu(&self) -> Option<u32> {
        self.roz.plagat.map(|o| o.w.ceil() as u32)
    }

    pub fn potrebny_plagat(&mut self) -> bool {
        self.verzia = crate::domov::nova_verzia();
        if !self.u.plagat || self.plagat.is_some() || self.plagat_ziadany || self.roz.plagat.is_none() {
            return false;
        }
        self.plagat_ziadany = true;
        true
    }

    fn dielov_na_obrazovke(&self) -> usize {
        let y = self.diely_y();
        (((H - self.stupnica.okraj_y() - y) / self.roz.riadok_dielu).floor() as usize).max(1)
    }

    fn sezony_obdlznik(&self) -> Obdlznik {
        let st = &self.stupnica;
        let h = st.text.velkost * (1.0 - 2.0 * DOLE) + st.rozmer(20.0);
        Obdlznik::novy(st.okraj_x(), self.roz.dole_y, W - 2.0 * st.okraj_x(), h)
    }

    fn diely_y(&self) -> f32 {
        let s = self.sezony_obdlznik();
        s.y + s.h + self.stupnica.rozmer(20.0)
    }

    fn oblast_dole(&self) -> Option<Obdlznik> {
        let y = self.roz.dole_y - 24.0;
        Some(Obdlznik::novy(0.0, y, W, H - y))
    }

    fn posun(&mut self) {
        let n = self.dielov_na_obrazovke();
        if self.diel_i < self.prvy_diel {
            self.prvy_diel = self.diel_i;
        } else if self.diel_i >= self.prvy_diel + n {
            self.prvy_diel = self.diel_i + 1 - n;
        }
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostDetailuVod) -> OdozvaDetailuVod {
        self.verzia = crate::domov::nova_verzia();
        let nic = OdozvaDetailuVod::default();
        match u {
            UdalostDetailuVod::Plagat(p) => {
                self.plagat = Some(p);
                OdozvaDetailuVod {
                    prikaz: None,
                    prekresli: self
                        .roz
                        .plagat
                        .map(|o| Obdlznik::novy(o.x - 8.0, o.y - 8.0, o.w + 16.0, o.h + 16.0)),
                }
            }
            UdalostDetailuVod::Kluc(k) if self.okno.is_some() => self.kluc_okna(k),
            UdalostDetailuVod::Kluc(k) => match (self.zona, k) {
                // H469: tlačidlá Stiahnuť (len keď ich hostiteľ zapol); `stiahnutie_kluc` = kláves ich mení
                (_, k) if self.stiahnutie.is_some() && self.krok_stiahnutia(k).is_some() => {
                    self.kluc_stiahnutia(k)
                }
                (_, Kluc::Spat) => {
                    OdozvaDetailuVod { prikaz: Some(PrikazDetailuVod::Zavriet), prekresli: None }
                }
                // H202 (vlastník 10. 12. 19:59): ☰ – titul do Obľúbených filmov a seriálov alebo z nich, ★ hneď
                (_, Kluc::Ponuka) if self.oblubeny.is_some() => {
                    let ano = self.oblubeny != Some(true);
                    self.oblubeny = Some(ano);
                    OdozvaDetailuVod {
                        prikaz: Some(PrikazDetailuVod::Oblubeny(ano)),
                        prekresli: Some(Obdlznik::novy(0.0, 0.0, W, H)),
                    }
                }
                (ZonaDetailuVod::Prehrat, Kluc::Ok) => self.prehraj_alebo_okno(None),
                (ZonaDetailuVod::Sezony, Kluc::Vlavo) if self.sezona_i > 0 => {
                    self.vyber_sezonu(self.sezona_i - 1)
                }
                (ZonaDetailuVod::Sezony, Kluc::Vpravo) if self.sezona_i + 1 < self.u.sezony.len() => {
                    self.vyber_sezonu(self.sezona_i + 1)
                }
                (ZonaDetailuVod::Sezony, Kluc::Dole | Kluc::Ok) if !self.diely().is_empty() => {
                    self.zona = ZonaDetailuVod::Diely;
                    OdozvaDetailuVod { prikaz: None, prekresli: self.oblast_dole() }
                }
                (ZonaDetailuVod::Diely, Kluc::Hore) if self.diel_i == 0 => {
                    self.zona = ZonaDetailuVod::Sezony;
                    self.na_stiahnuti = false;
                    OdozvaDetailuVod { prikaz: None, prekresli: self.oblast_dole() }
                }
                (ZonaDetailuVod::Diely, Kluc::Hore) => {
                    self.diel_i -= 1;
                    self.posun();
                    OdozvaDetailuVod { prikaz: None, prekresli: self.oblast_dole() }
                }
                (ZonaDetailuVod::Diely, Kluc::Dole) if self.diel_i + 1 < self.diely().len() => {
                    self.diel_i += 1;
                    self.posun();
                    OdozvaDetailuVod { prikaz: None, prekresli: self.oblast_dole() }
                }
                // H41: o stranu (CH±, Page Up / Page Down – diely na obrazovke) a prvý / posledný diel
                // (Home / End) – `tv::zoznam`
                (ZonaDetailuVod::Diely, k) if crate::zoznam::je_presun(k) => {
                    let n = self.diely().len();
                    match crate::zoznam::presun(k, self.diel_i, n, self.dielov_na_obrazovke()) {
                        Some(i) if i != self.diel_i => {
                            self.diel_i = i;
                            self.posun();
                            OdozvaDetailuVod { prikaz: None, prekresli: self.oblast_dole() }
                        }
                        _ => nic,
                    }
                }
                (ZonaDetailuVod::Diely, Kluc::Ok) => match self.diely().get(self.diel_i) {
                    Some(d) => {
                        let id = d.id.clone();
                        self.prehraj_alebo_okno(Some(id))
                    }
                    None => nic,
                },
                _ => nic,
            },
        }
    }

    /// **H469:** čo kláves urobí s tlačidlami Stiahnuť (len pri [`Self::so_stiahnutim`]); `None` = kláves ide ďalej
    /// (Prehrať, sezóny a diely ako doteraz). Len rozhodne – vykoná [`Self::kluc_stiahnutia`].
    fn krok_stiahnutia(&self, k: Kluc) -> Option<KrokStiahnutia> {
        let bez = self.bez_prehratia();
        let posledna = self.sezona_i + 1 >= self.u.sezony.len();
        let diel = || self.diely().get(self.diel_i).map(|d| d.id.clone());
        Some(match (self.zona, k, self.na_stiahnuti) {
            // film: ◀ ▶ medzi Prehrať a Stiahnuť (bez prehrávania je Stiahnuť jediné)
            (ZonaDetailuVod::Prehrat, Kluc::Vpravo, false) => KrokStiahnutia::Zameraj(true),
            (ZonaDetailuVod::Prehrat, Kluc::Vlavo, true) if !bez => KrokStiahnutia::Zameraj(false),
            (ZonaDetailuVod::Prehrat, Kluc::Ok, n) if n || bez => {
                KrokStiahnutia::Prikaz(PrikazDetailuVod::Stiahni(None))
            }
            // sezóny: ▶ za poslednou sezónou = Stiahnuť sezónu, ▼ z neho do dielov
            (ZonaDetailuVod::Sezony, Kluc::Vpravo, false) if posledna => KrokStiahnutia::Zameraj(true),
            (ZonaDetailuVod::Sezony, Kluc::Vlavo, true) => KrokStiahnutia::Zameraj(false),
            (ZonaDetailuVod::Sezony, Kluc::Vpravo, true) => KrokStiahnutia::Nic,
            (ZonaDetailuVod::Sezony, Kluc::Ok, true) => {
                KrokStiahnutia::Prikaz(PrikazDetailuVod::StiahniSeriu(*self.u.sezony.get(self.sezona_i)?))
            }
            (ZonaDetailuVod::Sezony, Kluc::Dole, true) if !self.diely().is_empty() => {
                KrokStiahnutia::DoDielov
            }
            // diely: ▶ = Stiahnuť v riadku, OK tam (alebo bez prehrávania OK kdekoľvek) stiahne diel
            (ZonaDetailuVod::Diely, Kluc::Vpravo, false) if !self.diely().is_empty() => {
                KrokStiahnutia::Zameraj(true)
            }
            (ZonaDetailuVod::Diely, Kluc::Vlavo, true) => KrokStiahnutia::Zameraj(false),
            (ZonaDetailuVod::Diely, Kluc::Ok, n) if n || bez => {
                KrokStiahnutia::Prikaz(PrikazDetailuVod::Stiahni(Some(diel()?)))
            }
            _ => return None,
        })
    }

    /// H469: vykoná [`Self::krok_stiahnutia`].
    fn kluc_stiahnutia(&mut self, k: Kluc) -> OdozvaDetailuVod {
        let cela = Some(Obdlznik::novy(0.0, 0.0, W, H));
        match self.krok_stiahnutia(k) {
            Some(KrokStiahnutia::Prikaz(p)) => OdozvaDetailuVod { prikaz: Some(p), prekresli: None },
            Some(KrokStiahnutia::Zameraj(ano)) => {
                self.na_stiahnuti = ano;
                OdozvaDetailuVod { prikaz: None, prekresli: cela }
            }
            Some(KrokStiahnutia::DoDielov) => {
                self.na_stiahnuti = false;
                self.zona = ZonaDetailuVod::Diely;
                OdozvaDetailuVod { prikaz: None, prekresli: cela }
            }
            Some(KrokStiahnutia::Nic) | None => OdozvaDetailuVod::default(),
        }
    }

    /// **H441:** OK na filme (`None`) alebo dieli – rozpozeraný otvorí okno pokračovania (zamerané Pokračovať),
    /// inak prehrať od začiatku hneď.
    fn prehraj_alebo_okno(&mut self, diel: Option<String>) -> OdozvaDetailuVod {
        let stav = match &diel {
            Some(id) => self.stav_dielu(id),
            None => self.stav_filmu,
        };
        if let Some(StavPozeraniaVod::Rozpozerane { ms, dlzka_ms }) = stav {
            self.okno = Some(OknoPokracovania { diel, ms, dlzka_ms, pokracovat: true });
            return OdozvaDetailuVod { prikaz: None, prekresli: Some(Obdlznik::novy(0.0, 0.0, W, H)) };
        }
        let prikaz = match diel {
            Some(d) => PrikazDetailuVod::PrehrajDiel(d),
            None => PrikazDetailuVod::Prehraj,
        };
        OdozvaDetailuVod { prikaz: Some(prikaz), prekresli: None }
    }

    /// **H441:** klávesy okna pokračovania: Hore / Dole prepínajú Pokračovať a Od začiatku, OK vyberie, Späť
    /// zavrie (ostatné nič – ani ☰).
    fn kluc_okna(&mut self, k: Kluc) -> OdozvaDetailuVod {
        let cela = Some(Obdlznik::novy(0.0, 0.0, W, H));
        let Some(o) = self.okno.as_mut() else { return OdozvaDetailuVod::default() };
        match k {
            Kluc::Hore | Kluc::Dole if o.pokracovat != (k == Kluc::Hore) => {
                o.pokracovat = k == Kluc::Hore;
                OdozvaDetailuVod { prikaz: None, prekresli: cela }
            }
            Kluc::Ok => {
                let o = self.okno.take().expect("okno je otvorené");
                let prikaz = match (o.pokracovat, o.diel) {
                    (true, d) => PrikazDetailuVod::Pokracuj(d),
                    (false, Some(d)) => PrikazDetailuVod::PrehrajDiel(d),
                    (false, None) => PrikazDetailuVod::Prehraj,
                };
                OdozvaDetailuVod { prikaz: Some(prikaz), prekresli: cela }
            }
            Kluc::Spat => {
                self.okno = None;
                OdozvaDetailuVod { prikaz: None, prekresli: cela }
            }
            _ => OdozvaDetailuVod::default(),
        }
    }

    /// Výber sezóny (zameranie ostane na sezónach, diely od prvého).
    fn vyber_sezonu(&mut self, i: usize) -> OdozvaDetailuVod {
        self.sezona_i = i;
        self.diel_i = 0;
        self.prvy_diel = 0;
        OdozvaDetailuVod { prikaz: None, prekresli: self.oblast_dole() }
    }

    fn text_sezony(&self, j: Jazyk, s: u32) -> String {
        if s == 0 && self.bez_serii {
            texty::text(j, "doplnky.detail.diely").to_string()
        } else if s == 0 {
            texty::text(j, "s3.detail.specialy").to_string()
        } else {
            texty::text_s(j, "s3.detail.sezona", &[("n", &s.to_string())])
        }
    }

    fn dlzka(j: Jazyk, m: u32) -> String {
        if m >= 60 {
            texty::text_s(
                j,
                "s3.detail.dlzka_h",
                &[("h", &(m / 60).to_string()), ("m", &(m % 60).to_string())],
            )
        } else {
            texty::text_s(j, "s3.detail.dlzka_m", &[("m", &m.to_string())])
        }
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        let x = st.okraj_x();
        // plagát vpravo
        if let Some(o) = ro.plagat {
            match &self.plagat {
                Some(p) => {
                    let ob = p.obrazok();
                    k.obraz(ob.body, ob.w, ob.h, o.x, o.y, o.w, o.h, r(16.0));
                }
                None => k.obdlznik_s_prechodom(
                    o.x,
                    o.y,
                    o.w,
                    o.h,
                    r(16.0),
                    zmiesaj(t.plocha_vyssia, t.akcent, 30),
                    t.plocha,
                ),
            }
        }
        // texty vľavo zhora: názov (najviac dva riadky nadpisu), údaje, popis, réžia, herci
        let mut y = st.okraj_y() + HORE * st.nadpis.velkost;
        let mut riadky_nazvu = prvky_tv::zalom(&k, &self.u.nazov, ro.sirka, st.nadpis);
        if riadky_nazvu.len() > 2 {
            riadky_nazvu.truncate(2);
            riadky_nazvu[1] = skrat(&k, &format!("{}…", riadky_nazvu[1]), ro.sirka, st.nadpis);
        }
        for riadok in &riadky_nazvu {
            k.text(riadok, x, y, st.nadpis, t.text);
            y += rozstup_riadkov(st.nadpis);
        }
        y += r(4.0) - rozstup_riadkov(st.nadpis)
            + (-DOLE * st.nadpis.velkost)
            + HORE * st.text.velkost
            + r(12.0);
        let mut udaje: Vec<String> = Vec::new();
        for u in self.udaje.iter().flatten() {
            match u {
                Udaj::Text(t) if !t.trim().is_empty() => udaje.push(t.trim().to_string()),
                Udaj::Text(_) => {}
                Udaj::Hodnotenie(h) => {
                    udaje.push(format!("{}/10", orchidea_lokalizacia::cislo(f64::from(*h), 1, j)))
                }
            }
        }
        if let (None, Some(rok)) = (&self.udaje, self.u.rok) {
            udaje.push(rok.to_string());
        }
        if let Some(m) = self.u.trvanie_min.filter(|&m| m > 0) {
            udaje.push(Self::dlzka(j, m));
        }
        if let Some(z) = self.u.zaner.as_deref().filter(|z| !z.trim().is_empty()) {
            udaje.push(z.trim().to_string());
        }
        if let Some(h) = self.u.hodnotenie.filter(|h| *h > 0.0) {
            udaje.push(format!("{}/10", orchidea_lokalizacia::cislo(f64::from(h), 1, j)));
        }
        let dolny = ro.dole_y - r(24.0);
        let pis = |k: &mut Kreslic, y: &mut f32, text: &str, rez: Rez, farba: u32, najviac: usize| {
            let mut riadky = prvky_tv::zalom(k, text, ro.sirka, rez);
            // len riadky, ktoré sa zmestia nad dolnú časť
            let miesto =
                (((dolny - (*y - HORE * rez.velkost)) / rozstup_riadkov(rez)).floor().max(0.0)) as usize;
            let n = najviac.min(miesto);
            if n == 0 {
                return;
            }
            if riadky.len() > n {
                riadky.truncate(n);
                riadky[n - 1] = skrat(k, &format!("{}…", riadky[n - 1]), ro.sirka, rez);
            }
            for riadok in riadky {
                k.text(&riadok, x, *y, rez, farba);
                *y += rozstup_riadkov(rez);
            }
            *y += r(8.0);
        };
        if self.oblubeny == Some(true) {
            // H202: ★ obľúbeného titulu pred riadkom údajov
            let si = (st.text.velkost * 1.1).round();
            k.ikona(Ikona::Hviezda, x, y - si * 0.85, si, t.hviezda);
            let tx = x + si + r(12.0);
            let txt = skrat(&k, &udaje.join(" · "), ro.sirka - (tx - x), st.text);
            k.text(&txt, tx, y, st.text, t.text_druhy);
            y += rozstup_riadkov(st.text) + r(8.0);
        } else if !udaje.is_empty() {
            pis(&mut k, &mut y, &udaje.join(" · "), st.text, t.text_druhy, 1);
        }
        if let Some(p) = self.u.popis.as_deref().filter(|p| !p.trim().is_empty()) {
            pis(&mut k, &mut y, p.trim(), st.text, t.text, ro.popis);
        }
        if let Some(rz) = self.u.reziser.as_deref().filter(|r| !r.trim().is_empty()) {
            let txt = texty::text_s(j, "iptv.detail.rezia", &[("meno", rz.trim())]);
            pis(&mut k, &mut y, &txt, st.popis, t.text_druhy, 1);
        }
        if let Some(h) = self.u.herci.as_deref().filter(|h| !h.trim().is_empty()) {
            let txt = texty::text_s(j, "iptv.detail.herci", &[("mena", h.trim())]);
            pis(&mut k, &mut y, &txt, st.popis, t.text_druhy, 1);
        }
        if self.je_serial() {
            self.kresli_serial(&mut k, v);
            if let Some(o) = &self.okno {
                self.kresli_okno(&mut k, v, o);
            }
        } else {
            // tlačidlo Prehrať (H469: bez prehrávania nie je; zamerané, keď nie je zamerané Stiahnuť)
            let (by, bh) = (ro.dole_y, st.text.velkost + r(40.0));
            let bez = self.bez_prehratia();
            let mut bx = x;
            let mut podiel = None;
            if !bez {
                let popis = texty::text(j, "s3.detail.prehrat");
                let w = k.sirka(popis, st.text) + 2.0 * r(40.0);
                let zam = !self.na_stiahnuti;
                let fill = if zam { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
                k.obdlznik(x, by, w, bh, r(12.0), fill);
                k.text_v_strede(popis, x, w, zakladna_v_strede(by, bh, st.text), st.text, t.text);
                if zam {
                    prvky_tv::zameranie(&mut k, t, x, by, w, bh, r(12.0));
                }
                podiel = self.stav_filmu.and_then(StavPozeraniaVod::podiel).map(|p| (p, w));
                bx = x + w + r(24.0);
            }
            // H441: rozpozeraný film – pásik priebehu na spodku tlačidla; dopozeraný – ✓ vedľa tlačidla
            let mut nx = bx + r(8.0);
            // H469: tlačidlo Stiahnuť vedľa Prehrať
            if self.stiahnutie.is_some() {
                let popis = texty::text(j, "iptv.detail.stiahnut");
                let w = k.sirka(popis, st.text) + 2.0 * r(40.0);
                let zam = self.na_stiahnuti || bez;
                let fill = if zam { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
                k.obdlznik(bx, by, w, bh, r(12.0), fill);
                k.text_v_strede(popis, bx, w, zakladna_v_strede(by, bh, st.text), st.text, t.text);
                if zam {
                    prvky_tv::zameranie(&mut k, t, bx, by, w, bh, r(12.0));
                }
                nx = bx + w + r(32.0);
            }
            if let Some((p, w)) = podiel {
                let (px, pw, ph) = (x + r(16.0), w - r(32.0), r(4.0));
                k.obdlznik(px, by + bh - r(8.0), pw, ph, ph / 2.0, zmiesaj(t.plocha, t.text, 60));
                k.obdlznik(px, by + bh - r(8.0), (pw * p).max(ph), ph, ph / 2.0, t.text);
            } else if self.stav_filmu == Some(StavPozeraniaVod::Dopozerane) && !bez {
                let si = st.text.velkost.round();
                k.ikona(Ikona::Fajka, nx, zakladna_v_strede(by, bh, st.text) - si * 0.85, si, t.akcent);
                nx += si + r(24.0);
            }
            // H202: nápoveda – ☰ pridá do Obľúbených (alebo odoberie)
            if let Some(ano) = self.oblubeny {
                let kl = if ano { "iptv.detail.ponuka_odobrat" } else { "iptv.detail.ponuka_pridat" };
                let txt = skrat(&k, texty::text(j, kl), ro.sirka - (nx - x), st.popis);
                k.text(&txt, nx, zakladna_v_strede(by, bh, st.popis), st.popis, t.text_druhy);
            }
            if let Some(o) = &self.okno {
                self.kresli_okno(&mut k, v, o);
            }
        }
        k
    }

    /// **H441:** okno pokračovania nad stlmeným detailom – názov (film alebo „S1 E3 · diel“), kde sa zastavilo
    /// a dve tlačidlá pod sebou: „Pokračovať od 42:10“ a „Od začiatku“.
    fn kresli_okno(&self, k: &mut Kreslic, v: &Vzhlad, o: &OknoPokracovania) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let nadpis = match o.diel.as_deref().and_then(|id| self.u.diely.iter().find(|d| d.id == id)) {
            Some(d) => match d.cislo {
                Some(c) => format!("S{} E{c} · {}", d.sezona, d.meno),
                None => format!("S{} · {}", d.sezona, d.meno),
            },
            None => self.u.nazov.clone(),
        };
        let cas = text_casu(o.ms);
        let text = match o.dlzka_ms.filter(|&d| d > o.ms) {
            Some(d) => {
                texty::text_s(j, "iptv.detail.zastavene_z", &[("cas", &cas), ("dlzka", &text_casu(d))])
            }
            None => texty::text_s(j, "iptv.detail.zastavene", &[("cas", &cas)]),
        };
        let tlacidla = [
            texty::text_s(j, "iptv.detail.pokracovat_od", &[("cas", &cas)]),
            texty::text(j, "iptv.detail.od_zaciatku").to_string(),
        ];
        let p = r(40.0).clamp(28.0, 56.0);
        let w = r(1000.0).min(W - 2.0 * st.okraj_x());
        let vnutri = w - 2.0 * p;
        let th = st.text.velkost + r(40.0);
        let g = r(16.0);
        let h = 2.0 * p
            + (HORE - DOLE) * st.nadpis.velkost
            + r(20.0)
            + rozstup_riadkov(st.text)
            + r(24.0)
            + 2.0 * th
            + g;
        let (ox, oy) = ((W - w) / 2.0, ((H - h) / 2.0).max(st.okraj_y()));
        k.clona(0.0, 0.0, W, H, 0x000000, if t.tmava { 150 } else { 110 });
        // nepriehľadný podklad – text okna nesmie splývať s detailom pod ním
        k.obdlznik(ox, oy, w, h, 24.0, zmiesaj(t.okolie, t.plocha, 200));
        prvky_tv::panel(k, t, ox, oy, w, h, None, st.text);
        let x = ox + p;
        let mut y = oy + p + HORE * st.nadpis.velkost;
        k.text(&skrat(k, &nadpis, vnutri, st.nadpis), x, y, st.nadpis, t.text);
        y += -DOLE * st.nadpis.velkost + r(20.0) + HORE * st.text.velkost;
        k.text(&skrat(k, &text, vnutri, st.text), x, y, st.text, t.text_druhy);
        let mut ty = oy + h - p - 2.0 * th - g;
        for (i, tl) in tlacidla.iter().enumerate() {
            let zam = (i == 0) == o.pokracovat;
            let fill = if zam { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
            k.obdlznik(x, ty, vnutri, th, r(12.0), fill);
            let txt = skrat(k, tl, vnutri - r(32.0), st.text);
            k.text_v_strede(&txt, x, vnutri, zakladna_v_strede(ty, th, st.text), st.text, t.text);
            if zam {
                prvky_tv::zameranie(k, t, x, ty, vnutri, th, r(12.0));
            }
            ty += th + g;
        }
    }

    fn kresli_serial(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        // sezóny ako záložky (posúvajú sa, aby zameraná bola vidno)
        let so = self.sezony_obdlznik();
        // H469: Stiahnuť sezónu vpravo za záložkami sezón (záložky majú o to menej miesta)
        let mut limit = so.x + so.w;
        if self.stiahnutie.is_some()
            && let Some(&s) = self.u.sezony.get(self.sezona_i)
        {
            let txt = texty::text_s(j, "iptv.detail.stiahnut_seriu", &[("n", &s.to_string())]);
            let bw = k.sirka(&txt, st.text) + 2.0 * r(24.0);
            let bx = so.x + so.w - bw;
            let zam = self.zona == ZonaDetailuVod::Sezony && self.na_stiahnuti;
            let fill = if zam { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
            k.obdlznik(bx, so.y, bw, so.h, r(12.0), fill);
            k.text_v_strede(&txt, bx, bw, zakladna_v_strede(so.y, so.h, st.text), st.text, t.text);
            if zam {
                prvky_tv::zameranie(k, t, bx, so.y, bw, so.h, r(12.0));
            }
            limit = bx - r(12.0);
        }
        let mut x = so.x;
        let mut od = 0;
        // zameraná sezóna musí byť celá v šírke: posun od začiatku
        loop {
            let mut sx = so.x;
            let mut vidno = false;
            for i in od..self.u.sezony.len() {
                let w = k.sirka(&self.text_sezony(j, self.u.sezony[i]), st.text) + 2.0 * r(24.0);
                if sx + w > limit {
                    break;
                }
                if i == self.sezona_i {
                    vidno = true;
                }
                sx += w + r(12.0);
            }
            if vidno || od >= self.sezona_i {
                break;
            }
            od += 1;
        }
        for i in od..self.u.sezony.len() {
            let txt = self.text_sezony(j, self.u.sezony[i]);
            let w = k.sirka(&txt, st.text) + 2.0 * r(24.0);
            if x + w > limit {
                break;
            }
            let zamerana = self.zona == ZonaDetailuVod::Sezony && i == self.sezona_i && !self.na_stiahnuti;
            if zamerana {
                k.obdlznik(x, so.y, w, so.h, r(12.0), zmiesaj(t.plocha_vyssia, t.akcent, 70));
            }
            k.text_v_strede(&txt, x, w, zakladna_v_strede(so.y, so.h, st.text), st.text, t.text);
            if i == self.sezona_i {
                let tw = k.sirka(&txt, st.text);
                k.obdlznik(x + (w - tw) / 2.0, so.y + so.h - r(8.0), tw, r(4.0), r(2.0), t.akcent);
            }
            if zamerana {
                prvky_tv::zameranie(k, t, x, so.y, w, so.h, r(12.0));
            }
            x += w + r(12.0);
        }
        // diely
        let diely = self.diely();
        let y0 = self.diely_y();
        if diely.is_empty() {
            k.text(
                texty::text(j, "s3.detail.ziadne_diely"),
                so.x,
                y0 + HORE * st.text.velkost,
                st.text,
                t.text_druhy,
            );
            return;
        }
        let n = self.dielov_na_obrazovke();
        // vpravo miesto na posuvník (náznak, že diely pokračujú – vlastník 5. 12.)
        let pw = r(prvky_tv::SIRKA_POSUVNIKA);
        let sw = so.w - pw - r(16.0);
        prvky_tv::posuvnik(
            k,
            t,
            so.x + so.w - pw,
            y0,
            pw,
            n as f32 * ro.riadok_dielu - r(6.0),
            self.prvy_diel as f32,
            n as f32,
            diely.len() as f32,
        );
        for (riadok, (i, d)) in diely.iter().enumerate().skip(self.prvy_diel).take(n).enumerate() {
            let y = y0 + riadok as f32 * ro.riadok_dielu;
            let h = ro.riadok_dielu - r(6.0);
            let zamerany = self.zona == ZonaDetailuVod::Diely && i == self.diel_i;
            let fill = if zamerany { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha };
            k.obdlznik(so.x, y, sw, h, r(12.0), fill);
            let z = zakladna_v_strede(y, h, st.text);
            let mut vpravo = so.x + sw - r(24.0);
            // H469: v zameranom riadku tlačidlo Stiahnuť vpravo (▶; bez prehrávania stiahne aj OK na riadku)
            let mut ram_dielu = zamerany;
            if zamerany && self.stiahnutie.is_some() {
                let txt = texty::text(j, "iptv.detail.stiahnut");
                let bw = k.sirka(txt, st.popis) + 2.0 * r(20.0);
                let (bx, bh) = (so.x + sw - bw - r(8.0), h - r(12.0));
                let zam = self.na_stiahnuti;
                let fill = if zam { zmiesaj(t.plocha_vyssia, t.akcent, 110) } else { t.plocha };
                k.obdlznik(bx, y + r(6.0), bw, bh, r(10.0), fill);
                k.text_v_strede(txt, bx, bw, zakladna_v_strede(y + r(6.0), bh, st.popis), st.popis, t.text);
                if zam {
                    prvky_tv::zameranie(k, t, bx, y + r(6.0), bw, bh, r(10.0));
                    ram_dielu = false;
                }
                vpravo = bx - r(24.0);
            }
            let mut koniec = vpravo;
            if let Some(m) = d.trvanie_min.filter(|&m| m > 0) {
                let dl = Self::dlzka(j, m);
                let druhy = if zamerany { t.text } else { t.text_druhy };
                k.text_vpravo(&dl, vpravo, z, st.text, druhy);
                koniec -= k.sirka(&dl, st.text) + r(24.0);
            }
            // H441: dopozeraný diel ✓ pred dĺžkou; rozpozeraný – pásik priebehu na spodku riadka
            match self.stav_dielu(&d.id) {
                Some(StavPozeraniaVod::Dopozerane) => {
                    let si = st.text.velkost.round();
                    k.ikona(Ikona::Fajka, koniec - si, z - si * 0.85, si, t.akcent);
                    koniec -= si + r(24.0);
                }
                Some(s) => {
                    if let Some(p) = s.podiel() {
                        let (px, pw, ph) = (so.x + r(24.0), sw - r(48.0), r(4.0));
                        k.obdlznik(px, y + h - r(6.0), pw, ph, ph / 2.0, zmiesaj(fill, t.text, 50));
                        k.obdlznik(px, y + h - r(6.0), (pw * p).max(ph), ph, ph / 2.0, t.akcent);
                    }
                }
                None => {}
            }
            let cislo = d.cislo.map_or(String::new(), |c| format!("{c}. "));
            let txt = skrat(k, &format!("{cislo}{}", d.meno), koniec - so.x - r(24.0), st.text);
            k.text(&txt, so.x + r(24.0), z, st.text, t.text);
            if ram_dielu {
                prvky_tv::zameranie(k, t, so.x, y, sw, h, r(12.0));
            }
        }
    }
}

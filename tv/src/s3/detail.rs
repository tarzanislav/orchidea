//! Detail položky servera S3 (`GET /items/{id}`): vľavo stĺpec s názvom, údajmi (rok, dĺžka, veková hranica,
//! hodnotenie), žánrami, štítkami a popisom deja; pod ním tlačidlá Prehrať, prípadne Pokračovať a Od začiatku.
//! Seriál má pod tlačidlami **sezóny** (záložky) a **diely** vybranej sezóny (karty 16 : 9 s priebehom).
//!
//! Pozadie (`backdrop`) je vpravo hore a plynulo zaniká doľava a nadol – pod textom stĺpca a pod dielmi nie je
//! nič z obrázka, kontrast textu preto nezávisí od obrázka. Pozadie s obrázkom sa skladá raz a pamätá
//! (chladný systém); kreslí sa znova len po zmene témy, mierky, obrázka alebo posunu.
//!
//! Údaje si obrazovka pýta: [`DetailS3::potrebne_deti`] (sezóny seriálu, diely vybranej sezóny) a
//! [`DetailS3::potrebne_obrazky`]; hostiteľ ich pošle späť ([`UdalostDetailuS3::Deti`], [`UdalostDetailuS3::Obrazok`]).

use super::plagat::{Plagat, rozmaz};
use super::{AkciaS3, ZiadostObrazka};
use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use lyra_s3::typy::{DetailPolozky, DruhPolozky, SuhrnPolozky};
use orchidea_pismo::zmiesaj;
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{Rez, StupnicaTv, TV_OKRAJ_X, TV_OKRAJ_Y};
use orchidea_vzhlad::prvky_tv::{self, KartaPlagatu, Obrazok, PozadieDomova, rozstup_riadkov};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Najviac riadkov popisu deja (seriál má pod tlačidlami ešte sezóny a diely – menej, aby sa pri bežnom písme
/// zmestilo všetko bez posunu).
const RIADKOV_POPISU: usize = 3;
const RIADKOV_POPISU_SERIALU: usize = 2;

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostDetailuS3 {
    /// detail položky (aj obnovený po prehrávaní – zameranie ostane)
    Udaje(Box<DetailPolozky>),
    /// deti položky `rodič` (`GET /items/{id}/children`): sezóny seriálu alebo diely sezóny
    Deti(String, Vec<SuhrnPolozky>),
    /// stiahnutý a dekódovaný obrázok: pozadie detailu (identifikátor detailu) alebo záber dielu
    Obrazok(String, Plagat),
    Kluc(Kluc),
}

/// Časť obrazovky so zameraním.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zona {
    Tlacidla,
    Sezony,
    Diely,
}

/// Rozloženie na stránke (body, pred posunom nadol).
#[derive(Debug, Clone, Default, PartialEq)]
struct Rozlozenie {
    stlpec: f32,
    /// riadok nad názvom (diel: seriál · S2 · D3) – účarie
    nadtitul: Option<f32>,
    /// riadky názvu: text, účarie, rez
    titul: Vec<(String, f32, Rez)>,
    /// účarie riadku údajov
    udaje: f32,
    zanre: Option<f32>,
    /// horný okraj riadku štítkov
    stitky: Option<f32>,
    popis: Vec<(String, f32)>,
    tlacidla_y: f32,
    tlacidla_h: f32,
    sezony_y: f32,
    sezony_h: f32,
    karty_y: f32,
    karta_w: f32,
    karta_h: f32,
    diely_dole: f32,
}

/// Od čoho závisí zložené pozadie.
#[derive(Debug, Clone, Copy, PartialEq)]
struct KlucPozadia {
    tema: &'static str,
    pozadie: PozadieDomova,
    mierka: f32,
    verzia: u32,
    xa: f32,
    yb: f32,
}

/// Tlačidlo: text, ikona a čo urobí.
#[derive(Debug, Clone, PartialEq)]
struct Tlacidlo {
    text: String,
    ikona: Ikona,
    akcia: AkciaS3,
}

/// Detail položky servera S3 – stav a rozloženie.
#[derive(Debug, Clone)]
pub struct DetailS3 {
    detail: Box<DetailPolozky>,
    stupnica: StupnicaTv,
    roz: Rozlozenie,
    sezony: Option<Vec<SuhrnPolozky>>,
    diely: BTreeMap<String, Vec<SuhrnPolozky>>,
    zona: Zona,
    tlacidlo: usize,
    sezona: usize,
    diel: usize,
    posun_tabov: f32,
    posun_dielov: f32,
    posun_y: f32,
    pozadie: Option<Plagat>,
    verzia_pozadia: u32,
    obrazky: BTreeMap<String, Plagat>,
    ziadane: BTreeSet<String>,
    ziadane_deti: BTreeSet<String>,
    zlozene: RefCell<Option<(KlucPozadia, Vec<u32>)>>,
}

fn hladko(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}

/// Text skrátený výpustkou, aby sa zmestil do šírky `w`.
pub(crate) fn skrat(k: &Kreslic, t: &str, w: f32, rez: Rez) -> String {
    if k.sirka(t, rez) <= w {
        return t.to_string();
    }
    let mut c: Vec<char> = t.chars().collect();
    while !c.is_empty() {
        c.pop();
        while c.last() == Some(&' ') {
            c.pop();
        }
        let s: String = c.iter().collect::<String>() + "…";
        if k.sirka(&s, rez) <= w {
            return s;
        }
    }
    "…".into()
}

/// Účarie riadku s rezom `rez` pod riadkom s účarím `pred` a rezom `rez_pred`, s medzerou `medzera` medzi
/// dolným ťahom predošlého a diakritikou ďalšieho.
fn pod(pred: f32, rez_pred: Rez, medzera: f32, rez: Rez) -> f32 {
    pred - orchidea_pismo::DOLE * rez_pred.velkost
        + medzera
        + (orchidea_pismo::HORE - 1.0) * rez.velkost
        + rez.velkost
}

/// Dolný okraj riadku (dolný ťah) s účarím `z`.
fn spodok(z: f32, rez: Rez) -> f32 {
    z - orchidea_pismo::DOLE * rez.velkost
}

impl DetailS3 {
    pub fn novy(detail: DetailPolozky, st: StupnicaTv) -> DetailS3 {
        let mut d = DetailS3 {
            detail: Box::new(detail),
            stupnica: st,
            roz: Rozlozenie::default(),
            sezony: None,
            diely: BTreeMap::new(),
            zona: Zona::Tlacidla,
            tlacidlo: 0,
            sezona: 0,
            diel: 0,
            posun_tabov: 0.0,
            posun_dielov: 0.0,
            posun_y: 0.0,
            pozadie: None,
            verzia_pozadia: 0,
            obrazky: BTreeMap::new(),
            ziadane: BTreeSet::new(),
            ziadane_deti: BTreeSet::new(),
            zlozene: RefCell::new(None),
        };
        d.rozloz();
        if d.pocet_tlacidiel() == 0 && d.je_serial() {
            d.zona = Zona::Sezony;
        }
        d
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    fn je_serial(&self) -> bool {
        self.detail.suhrn.druh == DruhPolozky::Serial
    }

    /// Zameraná časť a poradie v nej (tlačidlo, sezóna alebo diel); `None`, keď niet čo zamerať.
    pub fn zameranie(&self) -> Option<(Zona, usize)> {
        match self.zona {
            Zona::Tlacidla if self.pocet_tlacidiel() > 0 => Some((Zona::Tlacidla, self.tlacidlo)),
            Zona::Sezony if self.pocet_sezon() > 0 => Some((Zona::Sezony, self.sezona)),
            Zona::Diely if !self.diely_sezony().is_empty() => Some((Zona::Diely, self.diel)),
            _ => None,
        }
    }

    /// Identifikátor vybranej sezóny (seriál, keď sú sezóny načítané).
    pub fn vybrana_sezona(&self) -> Option<&str> {
        self.sezony.as_ref()?.get(self.sezona).map(|s| s.id.as_str())
    }

    fn pocet_sezon(&self) -> usize {
        self.sezony.as_ref().map_or(0, |s| s.len())
    }

    /// Diely vybranej sezóny (prázdne, kým neprišli).
    fn diely_sezony(&self) -> &[SuhrnPolozky] {
        self.sezony
            .as_ref()
            .and_then(|s| s.get(self.sezona))
            .and_then(|s| self.diely.get(&s.id))
            .map_or(&[], |v| v.as_slice())
    }

    /// Rozloží stránku (polohy riadkov nezávisia od jazyka; text tlačidiel a štítkov sa meria pri kreslení).
    fn rozloz(&mut self) {
        let st = self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let m = Kreslic::novy(1.0, 1.0, 1.0, 0);
        let s = &self.detail.suhrn;
        let stlpec = r(880.0).min(W - 2.0 * TV_OKRAJ_X - r(160.0));
        let mut ro = Rozlozenie { stlpec, ..Default::default() };
        let (mut z, mut rez) = (TV_OKRAJ_Y, None::<Rez>);
        let mut dalsi = |medzera: f32, nr: Rez| -> f32 {
            let n = match rez {
                None => TV_OKRAJ_Y + nr.velkost,
                Some(pr) => pod(z, pr, medzera, nr),
            };
            z = n;
            rez = Some(nr);
            n
        };
        if s.druh == DruhPolozky::Diel && (s.serial_nazov.is_some() || s.cislo_dielu.is_some()) {
            ro.nadtitul = Some(dalsi(0.0, st.text));
        }
        let titul: Vec<(String, Rez)> = if m.sirka(&s.nazov, st.titul) <= stlpec {
            vec![(s.nazov.clone(), st.titul)]
        } else {
            let mut v = prvky_tv::dva_riadky(&m, &s.nazov, stlpec, st.nadpis);
            v.truncate(2);
            v.into_iter().map(|t| (skrat(&m, &t, stlpec, st.nadpis), st.nadpis)).collect()
        };
        for (i, (t, rz)) in titul.into_iter().enumerate() {
            // ďalší riadok názvu o rozstup_riadkov pod predošlým (medzera = hrúbka ťahu)
            let y = if i == 0 { dalsi(r(4.0), rz) } else { dalsi(rz.hrubka, rz) };
            ro.titul.push((t, y, rz));
        }
        ro.udaje = dalsi(r(16.0), st.text);
        if !self.detail.zanre.is_empty() {
            ro.zanre = Some(dalsi(r(4.0), st.popis));
        }
        let mut dole = spodok(z, rez.unwrap_or(st.text));
        let ma_stitky = s.zamknute || !s.dostupne || !s.odznaky.is_empty() || self.stitok_verzie().is_some();
        if ma_stitky {
            let y = dole + r(20.0);
            ro.stitky = Some(y);
            dole = y + st.popis.velkost + r(16.0);
        }
        if let Some(p) = s.popis.as_deref().filter(|p| !p.trim().is_empty()) {
            let mut riadky = prvky_tv::zalom(&m, p, stlpec, st.text);
            let n = if self.detail.suhrn.druh == DruhPolozky::Serial {
                RIADKOV_POPISU_SERIALU
            } else {
                RIADKOV_POPISU
            };
            if riadky.len() > n {
                riadky.truncate(n);
                let posledny = riadky[n - 1].clone() + "…";
                riadky[n - 1] = skrat(&m, &posledny, stlpec, st.text);
            }
            let mut y = dole + r(24.0) + orchidea_pismo::HORE * st.text.velkost;
            for t in riadky {
                ro.popis.push((t, y));
                y += rozstup_riadkov(st.text);
            }
            dole = spodok(y - rozstup_riadkov(st.text), st.text);
        }
        ro.tlacidla_y = dole + r(32.0);
        ro.tlacidla_h = st.text.velkost + r(40.0);
        dole = ro.tlacidla_y + ro.tlacidla_h;
        if self.je_serial() {
            ro.sezony_y = dole + r(28.0);
            ro.sezony_h = st.popis.velkost + r(28.0);
            ro.karta_w = r(320.0);
            ro.karta_h = r(180.0);
            ro.karty_y = ro.sezony_y + ro.sezony_h + r(20.0) + ro.karta_h * 0.025 + 12.0;
            let pod =
                28.0 + ro.karta_h * 0.03 + 1.35 * st.popis.velkost + 2.0 * rozstup_riadkov(st.popis) + 4.0;
            ro.diely_dole = ro.karty_y + ro.karta_h + pod;
        }
        self.roz = ro;
        self.posun_y = self.posun_y_pre(self.zona);
    }

    /// Štítok verzie súboru (preferovanej, inak prvej), napr. „4K HDR“.
    fn stitok_verzie(&self) -> Option<&str> {
        let d = &self.detail;
        let v = d
            .preferovana_verzia
            .as_ref()
            .and_then(|id| d.verzie.iter().find(|v| &v.id == id))
            .or_else(|| d.verzie.first())?;
        v.stitok.as_deref().filter(|s| !s.trim().is_empty())
    }

    fn posun_y_pre(&self, z: Zona) -> f32 {
        let spodok = H - TV_OKRAJ_Y;
        let ro = &self.roz;
        let dole = match z {
            Zona::Tlacidla => ro.tlacidla_y + ro.tlacidla_h + 12.0,
            Zona::Sezony | Zona::Diely => ro.diely_dole,
        };
        (dole - spodok).max(0.0)
    }

    fn pocet_tlacidiel(&self) -> usize {
        let s = &self.detail.suhrn;
        if self.je_serial() {
            1
        } else if !s.dostupne {
            0
        } else if self.da_sa_pokracovat() {
            2
        } else {
            1
        }
    }

    fn da_sa_pokracovat(&self) -> bool {
        let u = &self.detail.suhrn.pouzivatel;
        !u.pozrete && u.priebeh.is_some_and(|p| p > 0.0 && p < 1.0)
    }

    /// Zostávajúce minúty (zaokrúhlené nahor), ak sa dajú zistiť.
    fn zostava_min(&self) -> Option<u64> {
        let d = &self.detail;
        let u = &d.suhrn.pouzivatel;
        let dlzka_ms = d
            .verzie
            .iter()
            .find(|v| Some(&v.id) == d.preferovana_verzia.as_ref())
            .or_else(|| d.verzie.first())
            .and_then(|v| v.dlzka_ms)
            .or(d.dlzka_min.map(|m| m as u64 * 60_000))?;
        let zostava = match (u.pozicia_ms, u.priebeh) {
            (Some(p), _) => dlzka_ms.saturating_sub(p),
            (None, Some(pr)) => (dlzka_ms as f64 * (1.0 - pr)) as u64,
            _ => return None,
        };
        Some(zostava.div_ceil(60_000)).filter(|&m| m > 0)
    }

    /// Diel v načítaných sezónach.
    fn najdi_diel(&self, id: &str) -> Option<&SuhrnPolozky> {
        self.diely.values().flatten().find(|d| d.id == id)
    }

    fn tlacidla(&self, j: Jazyk) -> Vec<Tlacidlo> {
        let s = &self.detail.suhrn;
        let prehraj = |id: &str, od_zaciatku: bool| AkciaS3::Prehraj { id: id.to_string(), od_zaciatku };
        if self.je_serial() {
            let ciel = self.detail.dalsia_polozka.clone().unwrap_or_else(|| s.id.clone());
            let text = match self.najdi_diel(&ciel) {
                Some(d) => {
                    let oznacenie = oznacenie_dielu(j, d).unwrap_or_default();
                    let rozpozerany = !d.pouzivatel.pozrete && d.pouzivatel.priebeh.is_some_and(|p| p > 0.0);
                    let kluc =
                        if rozpozerany { "s3.detail.pokracovat_diel" } else { "s3.detail.prehrat_diel" };
                    texty::text_s(j, kluc, &[("diel", &oznacenie)])
                }
                None => texty::text(j, "s3.detail.prehrat").to_string(),
            };
            return vec![Tlacidlo { text, ikona: Ikona::Prehrat, akcia: prehraj(&ciel, false) }];
        }
        if !s.dostupne {
            return Vec::new();
        }
        if self.da_sa_pokracovat() {
            let text = match self.zostava_min() {
                Some(m) => texty::text_s(j, "s3.detail.pokracovat_zostava", &[("min", &m.to_string())]),
                None => texty::text(j, "s3.detail.pokracovat").to_string(),
            };
            vec![
                Tlacidlo { text, ikona: Ikona::Prehrat, akcia: prehraj(&s.id, false) },
                Tlacidlo {
                    text: texty::text(j, "s3.detail.od_zaciatku").to_string(),
                    ikona: Ikona::Vratit,
                    akcia: prehraj(&s.id, true),
                },
            ]
        } else {
            vec![Tlacidlo {
                text: texty::text(j, "s3.detail.prehrat").to_string(),
                ikona: Ikona::Prehrat,
                akcia: prehraj(&s.id, false),
            }]
        }
    }

    // ------------------------------------------------------------------------------------- polohy

    fn sirka_tabu(&self) -> f32 {
        self.stupnica.rozmer(220.0)
    }

    fn medzera(&self) -> f32 {
        self.stupnica.rozmer(24.0)
    }

    /// Záložka sezóny `i` na obrazovke.
    fn tab(&self, i: usize) -> Obdlznik {
        let g = self.stupnica.rozmer(16.0);
        let x = TV_OKRAJ_X + i as f32 * (self.sirka_tabu() + g) - self.posun_tabov;
        Obdlznik::novy(x, self.roz.sezony_y - self.posun_y, self.sirka_tabu(), self.roz.sezony_h)
    }

    /// Karta dielu `c` na obrazovke.
    fn karta(&self, c: usize) -> Obdlznik {
        let ro = &self.roz;
        let x = TV_OKRAJ_X + c as f32 * (ro.karta_w + self.medzera()) - self.posun_dielov;
        Obdlznik::novy(x, ro.karty_y - self.posun_y, ro.karta_w, ro.karta_h)
    }

    /// Zameraný prvok s pevnou polohou (záložka sezóny alebo karta dielu) – pre skúšky a hostiteľa.
    pub fn zamerany_prvok(&self) -> Option<Obdlznik> {
        match self.zameranie()? {
            (Zona::Sezony, i) => Some(self.tab(i)),
            (Zona::Diely, c) => Some(self.karta(c)),
            (Zona::Tlacidla, _) => None,
        }
    }

    /// Posun radu, aby bol prvok `i` (šírky `w`, krok `krok`) celý v bezpečnej ploche.
    fn posun_radu(posun: f32, i: usize, w: f32, krok: f32) -> f32 {
        let sirka = W - 2.0 * TV_OKRAJ_X;
        let x = i as f32 * krok;
        if x < posun {
            x
        } else if x + w > posun + sirka {
            let vidno = ((sirka + krok - w) / krok).floor().max(1.0);
            (i as f32 + 1.0 - vidno).max(0.0) * krok
        } else {
            posun
        }
    }

    fn pas_tlacidiel(&self) -> Obdlznik {
        let ro = &self.roz;
        Obdlznik::novy(0.0, ro.tlacidla_y - self.posun_y - 32.0, W, ro.tlacidla_h + 64.0)
    }

    fn pas_sezon_a_dielov(&self) -> Obdlznik {
        let ro = &self.roz;
        Obdlznik::novy(0.0, ro.sezony_y - self.posun_y - 32.0, W, ro.diely_dole - ro.sezony_y + 64.0)
    }

    fn rozsah_karty(&self, c: usize) -> Obdlznik {
        let o = self.karta(c);
        let d = 56.0;
        Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, self.roz.diely_dole - self.roz.karty_y + 2.0 * d)
    }

    fn cela() -> AkciaS3 {
        AkciaS3::Prekresli(Obdlznik::novy(0.0, 0.0, W, H))
    }

    // ------------------------------------------------------------------------------------- udalosti

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostDetailuS3) -> AkciaS3 {
        match u {
            UdalostDetailuS3::Udaje(d) => {
                if *d == *self.detail {
                    return AkciaS3::Nic;
                }
                if d.suhrn.id != self.detail.suhrn.id {
                    *self = DetailS3::novy(*d, self.stupnica);
                } else {
                    self.detail = d;
                    self.rozloz();
                    self.tlacidlo = self.tlacidlo.min(self.pocet_tlacidiel().saturating_sub(1));
                }
                Self::cela()
            }
            UdalostDetailuS3::Deti(rodic, mut deti) => self.deti(rodic, &mut deti),
            UdalostDetailuS3::Obrazok(id, p) => {
                if id == self.detail.suhrn.id {
                    let p = if self.detail.suhrn.zamknute { rozmaz(&p) } else { p };
                    self.pozadie = Some(p);
                    self.verzia_pozadia += 1;
                    return Self::cela();
                }
                let Some(zamknute) = self.najdi_diel(&id).map(|d| d.zamknute) else { return AkciaS3::Nic };
                self.obrazky.insert(id.clone(), if zamknute { rozmaz(&p) } else { p });
                match self.diely_sezony().iter().position(|d| d.id == id) {
                    Some(c) => AkciaS3::Prekresli(self.rozsah_karty(c)),
                    None => AkciaS3::Nic,
                }
            }
            UdalostDetailuS3::Kluc(k) => self.kluc(k),
        }
    }

    fn deti(&mut self, rodic: String, deti: &mut Vec<SuhrnPolozky>) -> AkciaS3 {
        if rodic == self.detail.suhrn.id {
            if !self.je_serial() {
                return AkciaS3::Nic;
            }
            // sezóny: 1, 2, … a špeciály (0) na koniec
            deti.sort_by_key(|s| match s.cislo_sezony {
                Some(0) => (1, 0),
                Some(n) => (0, n),
                None => (2, 0),
            });
            let zvolena = self.sezony.as_ref().and_then(|s| s.get(self.sezona)).map(|s| s.id.clone());
            self.sezona = zvolena
                .and_then(|id| deti.iter().position(|s| s.id == id))
                .or_else(|| deti.iter().position(|s| s.pouzivatel.nepozretych.is_some_and(|n| n > 0)))
                .unwrap_or(0);
            self.sezony = Some(std::mem::take(deti));
            self.posun_tabov = Self::posun_radu(0.0, self.sezona, self.sirka_tabu(), self.krok_tabov());
            if self.zameranie().is_none() && self.zona == Zona::Tlacidla && self.pocet_tlacidiel() == 0 {
                self.zona = Zona::Sezony;
            }
            return Self::cela();
        }
        let je_sezona = self.sezony.as_ref().is_some_and(|s| s.iter().any(|s| s.id == rodic));
        if !je_sezona {
            return AkciaS3::Nic;
        }
        deti.sort_by_key(|d| (d.cislo_dielu.unwrap_or(u32::MAX), d.nazov.clone()));
        self.diely.insert(rodic, std::mem::take(deti));
        // tlačidlo seriálu môže teraz poznať diel (Pokračovať S2 · D3)
        Self::cela()
    }

    fn krok_tabov(&self) -> f32 {
        self.sirka_tabu() + self.stupnica.rozmer(16.0)
    }

    fn krok_dielov(&self) -> f32 {
        self.roz.karta_w + self.medzera()
    }

    fn kluc(&mut self, k: Kluc) -> AkciaS3 {
        let Some((zona, i)) = self.zameranie() else {
            return if k == Kluc::Spat { AkciaS3::Zavriet } else { AkciaS3::Nic };
        };
        match (zona, k) {
            (Zona::Tlacidla, Kluc::Spat) => AkciaS3::Zavriet,
            (_, Kluc::Spat) => self.do_zony(Zona::Tlacidla).unwrap_or(AkciaS3::Zavriet),
            (Zona::Tlacidla, Kluc::Vlavo | Kluc::Vpravo) => {
                let n = self.pocet_tlacidiel();
                let nove = if k == Kluc::Vlavo { i.checked_sub(1) } else { Some(i + 1).filter(|&x| x < n) };
                match nove {
                    Some(x) => {
                        self.tlacidlo = x;
                        AkciaS3::Prekresli(self.pas_tlacidiel())
                    }
                    None => AkciaS3::Nic,
                }
            }
            (Zona::Tlacidla, Kluc::Ok) => {
                // texty tlačidiel nezávisia od akcie – stačí ľubovoľný jazyk
                self.tlacidla(Jazyk::Sk).swap_remove(i).akcia
            }
            (Zona::Tlacidla, Kluc::Dole) => self.do_zony(Zona::Sezony).unwrap_or(AkciaS3::Nic),
            (Zona::Sezony, Kluc::Hore) => self.do_zony(Zona::Tlacidla).unwrap_or(AkciaS3::Nic),
            (Zona::Sezony, Kluc::Dole | Kluc::Ok) => self.do_zony(Zona::Diely).unwrap_or(AkciaS3::Nic),
            (Zona::Sezony, Kluc::Vlavo | Kluc::Vpravo) => {
                let n = self.pocet_sezon();
                let nove = if k == Kluc::Vlavo { i.checked_sub(1) } else { Some(i + 1).filter(|&x| x < n) };
                let Some(x) = nove else { return AkciaS3::Nic };
                self.sezona = x;
                self.diel = 0;
                self.posun_dielov = 0.0;
                self.posun_tabov =
                    Self::posun_radu(self.posun_tabov, x, self.sirka_tabu(), self.krok_tabov());
                AkciaS3::Prekresli(self.pas_sezon_a_dielov())
            }
            (Zona::Diely, Kluc::Hore) => self.do_zony(Zona::Sezony).unwrap_or(AkciaS3::Nic),
            (Zona::Diely, Kluc::Vlavo | Kluc::Vpravo) => {
                let n = self.diely_sezony().len();
                let nove = if k == Kluc::Vlavo { i.checked_sub(1) } else { Some(i + 1).filter(|&x| x < n) };
                let Some(x) = nove else { return AkciaS3::Nic };
                let stara = self.rozsah_karty(i);
                self.diel = x;
                let posun = Self::posun_radu(self.posun_dielov, x, self.roz.karta_w, self.krok_dielov());
                if posun != self.posun_dielov {
                    self.posun_dielov = posun;
                    return AkciaS3::Prekresli(self.pas_sezon_a_dielov());
                }
                AkciaS3::Prekresli(stara.spoj(&self.rozsah_karty(x)))
            }
            // H41: v rade dielov o stranu (CH±, Page Up / Page Down – karty na obrazovke) a prvý / posledný diel
            // (Home / End) – `tv::zoznam`
            (Zona::Diely, k) if crate::zoznam::je_presun(k) => {
                let n = self.diely_sezony().len();
                let (w, krok) = (self.roz.karta_w, self.krok_dielov());
                let vidno = ((W - 2.0 * TV_OKRAJ_X + krok - w) / krok).floor().max(1.0) as usize;
                let Some(x) = crate::zoznam::presun(k, i, n, vidno).filter(|&x| x != i) else {
                    return AkciaS3::Nic;
                };
                let stara = self.rozsah_karty(i);
                self.diel = x;
                let posun = Self::posun_radu(self.posun_dielov, x, w, krok);
                if posun != self.posun_dielov {
                    self.posun_dielov = posun;
                    return AkciaS3::Prekresli(self.pas_sezon_a_dielov());
                }
                AkciaS3::Prekresli(stara.spoj(&self.rozsah_karty(x)))
            }
            (Zona::Diely, Kluc::Ok) => {
                let d = &self.diely_sezony()[i];
                if d.dostupne {
                    AkciaS3::Prehraj { id: d.id.clone(), od_zaciatku: false }
                } else {
                    AkciaS3::Nic
                }
            }
            _ => AkciaS3::Nic,
        }
    }

    /// Presun zamerania do zóny `z` (ak v nej niečo je); `None` = nedá sa.
    fn do_zony(&mut self, z: Zona) -> Option<AkciaS3> {
        let ma = match z {
            Zona::Tlacidla => self.pocet_tlacidiel() > 0,
            Zona::Sezony => self.pocet_sezon() > 0,
            Zona::Diely => !self.diely_sezony().is_empty(),
        };
        if !ma {
            return None;
        }
        let stara = self.zona;
        self.zona = z;
        let posun = self.posun_y_pre(z);
        if posun != self.posun_y {
            self.posun_y = posun;
            return Some(Self::cela());
        }
        let pas = |s: &Self, z: Zona| match z {
            Zona::Tlacidla => s.pas_tlacidiel(),
            _ => s.pas_sezon_a_dielov(),
        };
        Some(AkciaS3::Prekresli(pas(self, stara).spoj(&pas(self, z))))
    }

    /// Obrázky, ktoré ešte chýbajú (pozadie, zábery viditeľných dielov a dvoch za okrajom); každý raz.
    pub fn potrebne_obrazky(&mut self) -> Vec<ZiadostObrazka> {
        let mut v = Vec::new();
        let s = &self.detail.suhrn;
        if self.pozadie.is_none() && !self.ziadane.contains(&s.id) {
            let o = &s.obrazky;
            let odkaz = match s.druh {
                DruhPolozky::Diel => o.zaber.clone().or_else(|| o.pozadie.clone()),
                _ => o.pozadie.clone(),
            };
            if let Some(odkaz) = odkaz.or_else(|| o.plagat.clone()) {
                v.push(ZiadostObrazka { id: s.id.clone(), odkaz, sirka: W as u32 });
            }
        }
        let krok = self.krok_dielov();
        if krok > 0.0 {
            let od = (self.posun_dielov / krok).floor() as usize;
            let kariet = ((W - 2.0 * TV_OKRAJ_X) / krok).ceil() as usize + 2;
            for d in self.diely_sezony().iter().skip(od).take(kariet) {
                if self.obrazky.contains_key(&d.id) || self.ziadane.contains(&d.id) {
                    continue;
                }
                if let Some(odkaz) = d.obrazky.zaber.clone().or_else(|| d.obrazky.pozadie.clone()) {
                    v.push(ZiadostObrazka { id: d.id.clone(), odkaz, sirka: self.roz.karta_w.ceil() as u32 });
                }
            }
        }
        for z in &v {
            self.ziadane.insert(z.id.clone());
        }
        v
    }

    /// Deti, ktoré treba načítať (`GET /items/{id}/children`): sezóny seriálu, potom diely vybranej sezóny; každé raz.
    pub fn potrebne_deti(&mut self) -> Vec<String> {
        if !self.je_serial() {
            return Vec::new();
        }
        let id = match &self.sezony {
            None => self.detail.suhrn.id.clone(),
            Some(s) => match s.get(self.sezona) {
                Some(sez) if !self.diely.contains_key(&sez.id) => sez.id.clone(),
                _ => return Vec::new(),
            },
        };
        if self.ziadane_deti.insert(id.clone()) { vec![id] } else { Vec::new() }
    }

    // ------------------------------------------------------------------------------------- kreslenie

    /// Pozadie stránky s obrázkom vpravo hore – zložené raz a zapamätané.
    fn podklad(&self, k: &mut Kreslic, v: &Vzhlad, mierka: f32) {
        let st = &self.stupnica;
        let xa = TV_OKRAJ_X + self.roz.stlpec + st.rozmer(24.0);
        let yb = if self.je_serial() { self.roz.sezony_y - self.posun_y - st.rozmer(16.0) } else { H };
        let kluc = KlucPozadia {
            tema: v.tema.meno,
            pozadie: v.pozadie,
            mierka,
            verzia: self.verzia_pozadia,
            xa,
            yb,
        };
        if let Some((kl, body)) = self.zlozene.borrow().as_ref()
            && *kl == kluc
            && body.len() == k.p.body.len()
        {
            k.p.body.copy_from_slice(body);
            return;
        }
        prvky_tv::pozadie_domova(k, v.tema, v.pozadie, None);
        if let Some(p) = &self.pozadie {
            pozadie_s_maskou(k, p.obrazok(), xa, st.rozmer(480.0), yb, st.rozmer(240.0));
        }
        *self.zlozene.borrow_mut() = Some((kluc, k.p.body.clone()));
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        self.podklad(&mut k, v, mierka);
        let ro = &self.roz;
        let py = self.posun_y;
        let (yh, yd) = (TV_OKRAJ_Y - 0.5, H - TV_OKRAJ_Y + 0.5);
        let vidno = |z: f32, rez: Rez| z - rez.velkost - py >= yh && z - py <= yd;
        let s = &self.detail.suhrn;
        let x = TV_OKRAJ_X;
        // hlavička
        if let Some(z) = ro.nadtitul
            && vidno(z, st.text)
        {
            let mut casti = Vec::new();
            if let Some(n) = &s.serial_nazov {
                casti.push(n.clone());
            }
            if let Some(o) = oznacenie_dielu(j, s) {
                casti.push(o);
            }
            k.text(&skrat(&k, &casti.join(" · "), ro.stlpec, st.text), x, z - py, st.text, t.text_druhy);
        }
        for (txt, z, rez) in &ro.titul {
            if vidno(*z, *rez) {
                k.text(txt, x, z - py, *rez, t.text);
            }
        }
        if vidno(ro.udaje, st.text) {
            self.udaje(&mut k, v, ro.udaje - py);
        }
        if let Some(z) = ro.zanre
            && vidno(z, st.popis)
        {
            let zanre = skrat(&k, &self.detail.zanre.join(" · "), ro.stlpec, st.popis);
            k.text(&zanre, x, z - py, st.popis, t.text_druhy);
        }
        if let Some(y) = ro.stitky
            && y - py >= yh
            && y + st.popis.velkost + r(16.0) - py <= yd
        {
            self.stitky(&mut k, v, y - py);
        }
        for (txt, z) in &ro.popis {
            if vidno(*z, st.text) {
                k.text(txt, x, z - py, st.text, t.text);
            }
        }
        // tlačidlá
        let ty = ro.tlacidla_y - py;
        if ty >= yh && ty + ro.tlacidla_h <= yd {
            let mut bx = x;
            let h = ro.tlacidla_h;
            for (i, tl) in self.tlacidla(j).iter().enumerate() {
                let s_ikony = st.text.velkost * 1.25;
                let tw = k.sirka(&tl.text, st.text);
                let w = r(28.0) + s_ikony + r(14.0) + tw + r(32.0);
                if bx + w > W - TV_OKRAJ_X {
                    break;
                }
                let zamerane = self.zameranie() == Some((Zona::Tlacidla, i));
                let fill = if zamerane { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
                k.obdlznik(bx, ty, w, h, h / 2.0, fill);
                k.ikona(tl.ikona, bx + r(28.0), ty + (h - s_ikony) / 2.0, s_ikony, t.text);
                k.text(
                    &tl.text,
                    bx + r(28.0) + s_ikony + r(14.0),
                    zakladna_v_strede(ty, h, st.text),
                    st.text,
                    t.text,
                );
                if zamerane {
                    prvky_tv::zameranie(&mut k, t, bx, ty, w, h, h / 2.0);
                }
                bx += w + r(20.0);
            }
        }
        if self.je_serial() {
            self.sezony_a_diely(&mut k, v);
        }
        k
    }

    /// Riadok údajov: rok · dĺžka · veková hranica · ★ hodnotenie (len to, čo sa zmestí do stĺpca).
    fn udaje(&self, k: &mut Kreslic, v: &Vzhlad, z: f32) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let d = &self.detail;
        let mut casti: Vec<String> = Vec::new();
        if let Some(r) = d.suhrn.rok {
            casti.push(r.to_string());
        }
        let dlzka = d
            .dlzka_min
            .or_else(|| d.verzie.first().and_then(|v| v.dlzka_ms).map(|ms| ((ms + 30_000) / 60_000) as u32));
        if let Some(m) = dlzka.filter(|&m| m > 0) {
            casti.push(if m >= 60 {
                texty::text_s(
                    j,
                    "s3.detail.dlzka_h",
                    &[("h", &(m / 60).to_string()), ("m", &(m % 60).to_string())],
                )
            } else {
                texty::text_s(j, "s3.detail.dlzka_m", &[("m", &m.to_string())])
            });
        }
        if let Some(vh) = d.vekova_hranica.as_ref().filter(|v| !v.trim().is_empty()) {
            casti.push(vh.clone());
        }
        let koniec = TV_OKRAJ_X + self.roz.stlpec;
        let mut x = TV_OKRAJ_X;
        let bodka = " · ";
        for (i, c) in casti.iter().enumerate() {
            let txt = if i == 0 { c.clone() } else { format!("{bodka}{c}") };
            let w = k.sirka(&txt, st.text);
            if x + w > koniec {
                return;
            }
            x = k.text(&txt, x, z, st.text, t.text_druhy).max(x + w);
        }
        if let Some(h) = d.suhrn.hodnotenie.filter(|h| *h > 0.0) {
            let cislo = format!("{h:.1}");
            let cislo = if j == Jazyk::En { cislo } else { cislo.replace('.', ",") };
            let s_ikony = st.text.velkost * 1.2;
            let pred = if casti.is_empty() { String::new() } else { bodka.to_string() };
            let medzera = st.rozmer(8.0);
            let w = k.sirka(&pred, st.text) + s_ikony + medzera + k.sirka(&cislo, st.text);
            if x + w > koniec {
                return;
            }
            if !pred.is_empty() {
                x = k.text(&pred, x, z, st.text, t.text_druhy).max(x + k.sirka(&pred, st.text));
            }
            k.ikona(Ikona::Hviezda, x, z - st.text.velkost / 2.0 - s_ikony / 2.0, s_ikony, t.hviezda);
            k.text(&cislo, x + s_ikony + medzera, z, st.text, t.text_druhy);
        }
    }

    /// Štítky: zamknuté, chýba, verzia súboru a odznaky servera (bez opakovania), kým sa zmestia do stĺpca.
    fn stitky(&self, k: &mut Kreslic, v: &Vzhlad, y: f32) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let s = &self.detail.suhrn;
        let mut stitky: Vec<String> = Vec::new();
        if s.zamknute {
            stitky.push(texty::text(j, "s3.polozka.zamknute").to_string());
        }
        if !s.dostupne {
            stitky.push(texty::text(j, "s3.polozka.chyba").to_string());
        }
        if let Some(v) = self.stitok_verzie() {
            stitky.push(v.to_string());
        }
        for o in &s.odznaky {
            let uz = stitky.iter().any(|x| x.split_whitespace().any(|w| w.eq_ignore_ascii_case(o)) || x == o);
            if !uz {
                stitky.push(o.clone());
            }
        }
        let h = st.popis.velkost + r(16.0);
        let koniec = TV_OKRAJ_X + self.roz.stlpec;
        let mut x = TV_OKRAJ_X;
        for s in &stitky {
            let w = k.sirka(s, st.popis) + r(28.0);
            if x + w > koniec {
                break;
            }
            k.obdlznik(x, y, w, h, h / 2.0, t.plocha_vyssia);
            k.text(s, x + r(14.0), zakladna_v_strede(y, h, st.popis), st.popis, t.text);
            x += w + r(12.0);
        }
    }

    /// Záložky sezón a karty dielov vybranej sezóny.
    fn sezony_a_diely(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let ro = &self.roz;
        let (yh, yd) = (TV_OKRAJ_Y - 0.5, H - TV_OKRAJ_Y + 0.5);
        let (xl, xp) = (TV_OKRAJ_X - 0.5, W - TV_OKRAJ_X + 0.5);
        let zam = self.zameranie();
        let Some(sezony) = &self.sezony else {
            self.stav_dielov(k, v, "s3.detail.nacitavam");
            return;
        };
        for (i, s) in sezony.iter().enumerate() {
            let o = self.tab(i);
            if o.x < xl || o.x + o.w > xp || o.y < yh || o.y + o.h > yd {
                continue;
            }
            let zvolena = i == self.sezona;
            let nazov = match s.cislo_sezony {
                Some(0) => texty::text(j, "s3.detail.specialy").to_string(),
                Some(n) => texty::text_s(j, "s3.detail.sezona", &[("n", &n.to_string())]),
                None => s.nazov.clone(),
            };
            let nazov = skrat(k, &nazov, o.w - st.rozmer(24.0), st.popis);
            if zvolena {
                k.obdlznik(o.x, o.y, o.w, o.h, o.h / 2.0, zmiesaj(t.plocha_vyssia, t.akcent, 70));
            }
            let farba = if zvolena { t.text } else { t.text_druhy };
            k.text_v_strede(&nazov, o.x, o.w, zakladna_v_strede(o.y, o.h, st.popis), st.popis, farba);
            if zam == Some((Zona::Sezony, i)) {
                prvky_tv::zameranie(k, t, o.x, o.y, o.w, o.h, o.h / 2.0);
            }
        }
        let diely = self.diely_sezony();
        let nacitane = sezony.get(self.sezona).is_some_and(|s| self.diely.contains_key(&s.id));
        if !nacitane {
            self.stav_dielov(k, v, "s3.detail.nacitavam");
            return;
        }
        if diely.is_empty() {
            self.stav_dielov(k, v, "s3.detail.ziadne_diely");
            return;
        }
        let (dh, dd) = (ro.karty_y - self.posun_y, ro.diely_dole - self.posun_y);
        let cely_rad = dh - ro.karta_h * 0.025 - 12.0 >= yh && dd <= yd;
        for (c, d) in diely.iter().enumerate() {
            let o = self.karta(c);
            if o.x + o.w < 0.0 || o.x > W {
                continue;
            }
            let cela = cely_rad && o.x >= xl && o.x + o.w <= xp;
            let mut stitky: Vec<String> = Vec::new();
            if d.zamknute {
                stitky.push(texty::text(j, "s3.polozka.zamknute").to_string());
            }
            if !d.dostupne {
                stitky.push(texty::text(j, "s3.polozka.chyba").to_string());
            }
            let cislo = match (d.cislo_dielu, d.cislo_dielu_do) {
                (Some(a), Some(b)) if b > a => format!("{a}–{b}. "),
                (Some(a), _) => format!("{a}. "),
                _ => String::new(),
            };
            let nazov = format!("{cislo}{}", d.nazov);
            let karta = KartaPlagatu {
                obraz: self.obrazky.get(&d.id).map(|p| p.obrazok()),
                nazov: &nazov,
                podnazov: d.pouzivatel.pozrete.then(|| texty::text(j, "s3.polozka.pozrete")),
                priebeh: if d.pouzivatel.pozrete { None } else { d.pouzivatel.priebeh.map(|p| p as f32) },
                stitky: [stitky.first().map(|s| s.as_str()), stitky.get(1).map(|s| s.as_str())],
                tlmena: !d.dostupne,
            };
            let z = zam == Some((Zona::Diely, c));
            prvky_tv::karta_plagatu(k, t, &karta, o.x, o.y, o.w, o.h, st.popis, z, !cela);
        }
    }

    /// Text v mieste dielov (načítavam, žiadne diely).
    fn stav_dielov(&self, k: &mut Kreslic, v: &Vzhlad, kluc: &str) {
        let (t, st) = (v.tema, &self.stupnica);
        let z = self.roz.karty_y - self.posun_y + self.roz.karta_h / 2.0 + st.text.velkost / 2.0;
        if z - st.text.velkost >= TV_OKRAJ_Y && z <= H - TV_OKRAJ_Y {
            k.text(texty::text(v.jazyk, kluc), TV_OKRAJ_X, z, st.text, t.text_druhy);
        }
    }
}

/// „S2 · D3“ (dvojdiel „S1 · D5–6“), ak má položka čísla sezóny a dielu.
fn oznacenie_dielu(j: Jazyk, p: &SuhrnPolozky) -> Option<String> {
    let (s, d) = (p.cislo_sezony?, p.cislo_dielu?);
    let d = match p.cislo_dielu_do {
        Some(e) if e > d => format!("{d}–{e}"),
        _ => d.to_string(),
    };
    Some(texty::text_s(j, "s3.polozka.diel", &[("sezona", &s.to_string()), ("diel", &d)]))
}

/// Obrázok na celú obrazovku (vyplní ju, stred ostane v strede) zmiešaný do plátna s krytím: 0 vľavo od `xa`,
/// plné od `xa + fx`; 0 pod `yb`, plné nad `yb − fy` (body). Bilineárne vzorkovanie.
fn pozadie_s_maskou(k: &mut Kreslic, o: Obrazok, xa: f32, fx: f32, yb: f32, fy: f32) {
    if o.w == 0 || o.h == 0 {
        return;
    }
    let m = k.mierka;
    let (pw, ph) = (k.p.sirka, k.p.vyska);
    let s = (pw as f32 / o.w as f32).max(ph as f32 / o.h as f32);
    let (ox, oy) = ((pw as f32 - o.w as f32 * s) / 2.0, (ph as f32 - o.h as f32 * s) / 2.0);
    let x0 = ((xa * m).floor().max(0.0) as usize).min(pw);
    let y1 = ((yb * m).ceil().max(0.0) as usize).min(ph);
    let vzorka = |x: usize, y: usize| o.body[y.min(o.h - 1) * o.w + x.min(o.w - 1)];
    for py in 0..y1 {
        let ay = hladko((yb - (py as f32 + 0.5) / m) / fy);
        if ay <= 0.0 {
            continue;
        }
        let sy = ((py as f32 + 0.5 - oy) / s - 0.5).clamp(0.0, o.h as f32 - 1.0);
        let (iy, fyy) = (sy as usize, sy.fract());
        for px in x0..pw {
            let a = ay * hladko(((px as f32 + 0.5) / m - xa) / fx);
            if a <= 0.0 {
                continue;
            }
            let sx = ((px as f32 + 0.5 - ox) / s - 0.5).clamp(0.0, o.w as f32 - 1.0);
            let (ix, fxx) = (sx as usize, sx.fract());
            let hore = zmiesaj(vzorka(ix, iy), vzorka(ix + 1, iy), (fxx * 255.0).round() as u8);
            let dole = zmiesaj(vzorka(ix, iy + 1), vzorka(ix + 1, iy + 1), (fxx * 255.0).round() as u8);
            let f = zmiesaj(hore, dole, (fyy * 255.0).round() as u8);
            let i = py * pw + px;
            k.p.body[i] = zmiesaj(k.p.body[i], f, (a * 255.0).round() as u8);
        }
    }
}

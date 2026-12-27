//! Zoznam staníc IPTV (I3): vľavo skupiny (Hľadať, Obľúbené, Všetky, skupiny zdroja s počtami), vpravo stanice –
//! číslo, logo, meno, práve bežiaca relácia s časom a priebehom; pod zoznamom „ďalej“ pre zameranú stanicu.
//! Pri veľkom písme (mierka nad 1,2) jeden stĺpec: ◀ otvorí zoznam skupín namiesto staníc.
//!
//! **Údaje dodáva hostiteľ** (KLÍČ – F, typy `lyra-iptv` – A) ako [`UdajeStanic`] – stanica je index v jeho zozname.
//! Obrazovka si **pýta** program a logá len pre viditeľné stanice (`potrebny_program`, `potrebne_loga`), každé raz;
//! program znova, až keď relácia skončí. Hľadanie robí hostiteľ (`ZoznamIptv::hladaj` – bez ohľadu na diakritiku).
//! **Chladný systém:** bez časovača – čas posiela hostiteľ (raz za minútu), prekreslí sa len zoznam staníc.
//!
//! **Filmy a seriály (I4):** pri zdroji s VOD (Xtream – `UdajeStanic::vod`) je v hlavičke namiesto nadpisu záložka
//! **Živé · Filmy · Seriály**; ▲ z prvej skupiny alebo stanice ju zameria, ◀▶ prechádza, OK na Filmy a Seriály
//! vydá [`PrikazStanic::Vod`] (hostiteľ otvorí knižnicu VOD), ▼ vráti zameranie do zoznamu. Pri M3U len nadpis.

use super::vod::DruhVod;
use crate::domov::MIERKA_RIADKOV;
use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::Plagat;
use crate::s3::detail::skrat;
use crate::texty;
use crate::udalosti::Kluc;
use crate::zadanie::{DruhKlavesnice, OdozvaZadania, Pole, UdalostZadania, ZadanieTextu};
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};
use std::collections::{BTreeMap, BTreeSet};

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Stanica v zozname (z `lyra_iptv::StanicaIptv` – adresu obrazovka nedostane).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StanicaZoznamu {
    pub cislo: u32,
    pub meno: String,
    /// meno skupiny (`Skupina::meno`)
    pub skupina: Option<String>,
    /// zdroj má logo (obrazovka si ho vypýta)
    pub logo: bool,
    /// stanica má archív (spätné prehrávanie) – ikona na karte Živej TV
    pub archiv: bool,
}

/// Skupina zdroja (z `lyra_iptv::Skupina`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SkupinaZoznamu {
    pub meno: String,
    pub pocet: usize,
}

/// Údaje obrazovky od hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UdajeStanic {
    /// meno zdroja (ako ho zadal používateľ)
    pub zdroj: String,
    pub skupiny: Vec<SkupinaZoznamu>,
    pub stanice: Vec<StanicaZoznamu>,
    /// obľúbené stanice (indexy v `stanice`, v poradí pridania)
    pub oblubene: Vec<usize>,
    /// naposledy pozeraná (zameria sa)
    pub posledna: Option<usize>,
    /// zdroj má filmy a seriály (Xtream) – v hlavičke záložky Živé · Filmy · Seriály
    pub vod: bool,
    /// ľavé menu Živej TV s názvami (uložená voľba – [`PrikazStanic::MenuRozbalene`])
    pub menu_rozbalene: bool,
    /// naposledy pozerané stanice (indexy v `stanice`, najnovšia prvá) – kategória História v Živej TV
    pub historia: Vec<usize>,
    /// **H202:** obľúbené filmy a seriály zdroja (druh, id v poradí pridania) – Obľúbené filmy a seriály v Živej TV
    pub oblubene_vod: Vec<(DruhVod, u64)>,
}

/// Relácia z programu (XMLTV alebo krátky program Xtream).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelaciaZoznamu {
    pub nazov: String,
    /// začiatok a koniec v sekundách od 1970 (UTC)
    pub od: i64,
    pub koniec: Option<i64>,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostStanic {
    Kluc(Kluc),
    /// čas v sekundách od 1970 (UTC) a posun miestneho času v sekundách – raz za minútu
    Cas {
        teraz: i64,
        posun_s: i32,
    },
    /// teraz a ďalej pre stanicu (oboje `None` = stanica program nemá)
    Program {
        stanica: usize,
        teraz: Option<RelaciaZoznamu>,
        dalej: Option<RelaciaZoznamu>,
    },
    Logo(usize, Plagat),
    /// výsledky hľadania (indexy staníc)
    Vysledky(Vec<usize>),
    /// rozpísané číslo stanice z ovládača (číslo, počet číslic) – zbiera a vyberá hostiteľ; `None` = skryť
    Cislo(Option<(u32, u8)>),
    /// **H171 (A):** hlásenie o stanici v paneli čísla – číslo stanice a text (napr. „Javor 1 – Nedostupná (server
    /// odmietol)“, jazyk pripraví hostiteľ); `None` = skryť. Skryje ho aj ďalšie [`UdalostStanic::Cislo`]
    Hlasenie(Option<(u32, String)>),
    /// menu bez OK: pokoj po pohybe v ľavom menu ([`super::ZivaTv::potrebny_pokoj`])
    Pokoj,
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrikazStanic {
    Prehraj(usize),
    /// pridať (`true`) alebo odobrať z obľúbených
    Oblubena(usize, bool),
    /// hľadať text v menách staníc → [`UdalostStanic::Vysledky`]
    Hladaj(String),
    /// otvoriť knižnicu filmov alebo seriálov (záložka v hlavičke; len pri `UdajeStanic::vod`). H120: Živá TV ho
    /// pošle, keď ukazuje Filmy alebo Seriály a kategórie VOD ešte nemá – hostiteľ ich načíta
    /// (`ZivaTv::nastav_vod_udaje`)
    Vod(DruhVod),
    /// H120: Filmy a Seriály v Živej TV – otvoriť detail filmu alebo seriálu (id zdroja)
    VodDetail(DruhVod, u64),
    /// H120: hľadať text v menách filmov alebo seriálov → `UdalostVod::Vysledky` (`ZivaTv::vod_udalost`)
    VodHladaj(DruhVod, String),
    /// **H202:** titul pridaný (`true`) do Obľúbených filmov a seriálov alebo odobratý – hostiteľ ho uloží na kartu
    VodOblubeny(DruhVod, u64, bool),
    /// Živá TV – ľavé menu: história pozerania. **Od 6. 12. sa neposiela** – História je kategória
    /// obrazovky z [`UdajeStanic::historia`]; variant ostáva kvôli hostiteľovi.
    Historia,
    /// Živá TV – ľavé menu: zdroje IPTV (správa zdrojov)
    Zdroje,
    /// **H469:** Živá TV – ľavé menu: Návrh k stiahnutiu, Sťahovanie, Nastavenia (len
    /// [`super::ZivaTv::so_stahovanim`])
    Navrh,
    Stahovanie,
    Nastavenia,
    /// **H473:** Živá TV – ľavé menu: TV program (len [`super::ZivaTv::so_stahovanim`])
    TvProgram,
    /// Živá TV – prepínač ľavého menu: `true` = ikony s názvami; hostiteľ voľbu uloží
    MenuRozbalene(bool),
    Zavriet,
}

/// Odozva obrazovky.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaStanic {
    pub prikaz: Option<PrikazStanic>,
    pub prekresli: Option<Obdlznik>,
}

/// Položka zoznamu skupín.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolozkaSkupin {
    Hladat,
    Vysledky,
    Oblubene,
    Vsetky,
    Skupina(usize),
}

/// Časť so zameraním.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZonaStanic {
    /// záložky Živé · Filmy · Seriály v hlavičke (len pri VOD)
    Zalozky,
    Skupiny,
    Stanice,
}

/// Záložky hlavičky pri zdroji s VOD (`None` = Živé – táto obrazovka).
const ZALOZKY: [(Option<DruhVod>, &str); 3] = [
    (None, "iptv.stanice.zive"),
    (Some(DruhVod::Filmy), "iptv.vod.filmy"),
    (Some(DruhVod::Serialy), "iptv.vod.serialy"),
];

#[derive(Debug, Clone, PartialEq)]
struct Rozlozenie {
    dva_stlpce: bool,
    nadpis: f32,
    skupiny: Obdlznik,
    stanice: Obdlznik,
    riadok_skupiny: f32,
    riadok_stanice: f32,
    medzera: f32,
    /// účarie riadku „ďalej“ a nápovedy (nápoveda sa pri veľkom písme môže vynechať)
    dalej: f32,
    napoveda: f32,
}

fn rozloz(st: &StupnicaTv) -> Rozlozenie {
    let r = |b: f32| st.rozmer(b);
    let dva_stlpce = st.mierka <= MIERKA_RIADKOV;
    let (x0, x1) = (st.okraj_x(), W - st.okraj_x());
    let (y0, y1) = (st.okraj_y(), H - st.okraj_y());
    let nadpis = y0 + HORE * st.nadpis.velkost;
    let hore = nadpis - DOLE * st.nadpis.velkost + r(24.0);
    let napoveda = y1 + DOLE * st.popis.velkost;
    let dalej = napoveda - rozstup_riadkov(st.popis) - r(8.0);
    let dole = dalej - HORE * st.text.velkost - r(16.0);
    let riadok_skupiny = st.text.velkost * (HORE - DOLE) + r(28.0);
    let riadok_stanice = r(8.0) + HORE * st.text.velkost + riadok2(st) + (-DOLE * st.popis.velkost) + r(10.0);
    let medzera = r(6.0);
    let sirka_skupin = if dva_stlpce { r(420.0) } else { 0.0 };
    let skupiny = Obdlznik::novy(x0, hore, if dva_stlpce { sirka_skupin } else { x1 - x0 }, dole - hore);
    let sx = if dva_stlpce { x0 + sirka_skupin + r(24.0) } else { x0 };
    // vpravo miesto na posuvník (náznak, že zoznam pokračuje – vlastník 5. 12.)
    let stanice = Obdlznik::novy(sx, hore, x1 - sx - r(prvky_tv::SIRKA_POSUVNIKA + 16.0), dole - hore);
    Rozlozenie {
        dva_stlpce,
        nadpis,
        skupiny,
        stanice,
        riadok_skupiny,
        riadok_stanice,
        medzera,
        dalej,
        napoveda,
    }
}

/// Vzdialenosť účarí mena a relácie v riadku stanice (dolný ťah mena a diakritika relácie sa nedotknú).
fn riadok2(st: &StupnicaTv) -> f32 {
    -DOLE * st.text.velkost + HORE * st.popis.velkost + st.rozmer(4.0)
}

/// Program stanice: teraz, ďalej.
type ProgramStanice = (Option<RelaciaZoznamu>, Option<RelaciaZoznamu>);

/// Zoznam staníc IPTV.
#[derive(Debug, Clone)]
pub struct ZoznamStanic {
    stupnica: StupnicaTv,
    roz: Rozlozenie,
    u: UdajeStanic,
    oblubene: Vec<usize>,
    /// položky zoznamu skupín
    polozky: Vec<PolozkaSkupin>,
    aktivna: PolozkaSkupin,
    /// stanice aktívnej skupiny (indexy)
    filter: Vec<usize>,
    /// výsledky hľadania (`None` = čaká sa)
    vysledky: Option<Vec<usize>>,
    zona: ZonaStanic,
    skupina_i: usize,
    prva_skupina: usize,
    stanica_i: usize,
    prva_stanica: usize,
    teraz: i64,
    posun_s: i32,
    program: BTreeMap<usize, ProgramStanice>,
    vyziadany_program: BTreeSet<usize>,
    loga: BTreeMap<usize, Plagat>,
    vyziadane_loga: BTreeSet<usize>,
    /// hľadanie – zadanie textu cez celú obrazovku
    hladanie: Option<Box<ZadanieTextu>>,
    /// zameraná záložka hlavičky a časť, kam sa vráti ▼
    zalozka_i: usize,
    zona_pod: ZonaStanic,
    /// rozpísané číslo stanice (panel vpravo hore)
    cislo: Option<super::cislo::RozpisaneCislo>,
}

const POLE_HLADANIA: Pole = Pole {
    nadpis: "iptv.stanice.hladat_nadpis",
    navod: Some("iptv.stanice.hladat_navod"),
    napoveda: None,
    klavesnica: DruhKlavesnice::Text,
    skryte: false,
    povinne: true,
    udaje: false,
    potvrdit: "iptv.stanice.hladat",
    spat: "s3.spat_zrusit",
};

impl ZoznamStanic {
    /// Nová obrazovka: aktívne Obľúbené (ak nejaké sú), inak Všetky; zameraná posledná pozeraná stanica.
    pub fn nova(st: StupnicaTv, u: UdajeStanic) -> ZoznamStanic {
        let n = u.stanice.len();
        let oblubene: Vec<usize> = u.oblubene.iter().copied().filter(|&i| i < n).collect();
        let aktivna = if oblubene.is_empty() { PolozkaSkupin::Vsetky } else { PolozkaSkupin::Oblubene };
        let mut z = ZoznamStanic {
            stupnica: st,
            roz: rozloz(&st),
            oblubene,
            u,
            polozky: Vec::new(),
            aktivna,
            filter: Vec::new(),
            vysledky: None,
            zona: ZonaStanic::Stanice,
            skupina_i: 0,
            prva_skupina: 0,
            stanica_i: 0,
            prva_stanica: 0,
            teraz: 0,
            posun_s: 0,
            program: BTreeMap::new(),
            vyziadany_program: BTreeSet::new(),
            loga: BTreeMap::new(),
            vyziadane_loga: BTreeSet::new(),
            hladanie: None,
            zalozka_i: 0,
            zona_pod: ZonaStanic::Stanice,
            cislo: None,
        };
        z.obnov_polozky();
        z.obnov_filter();
        if let Some(p) = z.u.posledna.and_then(|p| z.filter.iter().position(|&i| i == p)) {
            z.stanica_i = p;
        }
        if z.filter.is_empty() {
            z.zona = ZonaStanic::Skupiny;
        }
        z.skupina_i = z.polozky.iter().position(|&p| p == z.aktivna).unwrap_or(0);
        z.posun_do_pohladu();
        z
    }

    fn obnov_polozky(&mut self) {
        let mut p = vec![PolozkaSkupin::Hladat];
        if self.vysledky.is_some() || self.aktivna == PolozkaSkupin::Vysledky {
            p.push(PolozkaSkupin::Vysledky);
        }
        p.extend([PolozkaSkupin::Oblubene, PolozkaSkupin::Vsetky]);
        p.extend((0..self.u.skupiny.len()).map(PolozkaSkupin::Skupina));
        self.polozky = p;
    }

    fn obnov_filter(&mut self) {
        self.filter = match self.aktivna {
            PolozkaSkupin::Hladat => Vec::new(),
            PolozkaSkupin::Vysledky => self.vysledky.clone().unwrap_or_default(),
            // H202: obľúbené stanice podľa čísla (ako Živá TV)
            PolozkaSkupin::Oblubene => {
                let mut v = self.oblubene.clone();
                v.sort_by_key(|&i| (self.u.stanice[i].cislo, i));
                v
            }
            PolozkaSkupin::Vsetky => (0..self.u.stanice.len()).collect(),
            PolozkaSkupin::Skupina(s) => {
                let meno = &self.u.skupiny[s].meno;
                (0..self.u.stanice.len())
                    .filter(|&i| self.u.stanice[i].skupina.as_ref() == Some(meno))
                    .collect()
            }
        };
        self.stanica_i = self.stanica_i.min(self.filter.len().saturating_sub(1));
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    /// Zameraná časť a zameraná položka (skupina, alebo index stanice v zozname hostiteľa).
    pub fn zameranie(&self) -> (ZonaStanic, Option<PolozkaSkupin>, Option<usize>) {
        (self.zona, self.polozky.get(self.skupina_i).copied(), self.filter.get(self.stanica_i).copied())
    }

    pub fn aktivna_skupina(&self) -> PolozkaSkupin {
        self.aktivna
    }

    /// Stanice aktívnej skupiny (indexy).
    pub fn stanice(&self) -> &[usize] {
        &self.filter
    }

    pub fn polozky_skupin(&self) -> &[PolozkaSkupin] {
        &self.polozky
    }

    pub fn dva_stlpce(&self) -> bool {
        self.roz.dva_stlpce
    }

    /// Je otvorené hľadanie (zadanie textu)?
    pub fn hladanie(&self) -> Option<&ZadanieTextu> {
        self.hladanie.as_deref()
    }

    /// Zameraná záložka hlavičky (0 Živé, 1 Filmy, 2 Seriály).
    pub fn zalozka(&self) -> usize {
        self.zalozka_i
    }

    /// Časť pod hlavičkou, ktorá je vidieť (pri zameraných záložkách tá, odkiaľ sa prišlo).
    fn zona_zoznamu(&self) -> ZonaStanic {
        if self.zona == ZonaStanic::Zalozky { self.zona_pod } else { self.zona }
    }

    fn vidno_stanice(&self) -> bool {
        self.roz.dva_stlpce || self.zona_zoznamu() == ZonaStanic::Stanice
    }

    fn vidno_skupiny(&self) -> bool {
        self.roz.dva_stlpce || self.zona_zoznamu() == ZonaStanic::Skupiny
    }

    /// Zameria záložky hlavičky (z prvej skupiny alebo stanice).
    fn na_zalozky(&mut self) -> OdozvaStanic {
        self.zona_pod = self.zona;
        self.zona = ZonaStanic::Zalozky;
        self.zalozka_i = 0;
        OdozvaStanic { prikaz: None, prekresli: Self::cela() }
    }

    /// Obdĺžniky záložiek hlavičky (na výšku nadpisu, pod nimi ostane medzera k zoznamu).
    fn zalozky(&self, k: &Kreslic, j: texty::Jazyk) -> [Obdlznik; 3] {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let (y, h) = (st.okraj_y() - r(4.0), (HORE - DOLE) * st.nadpis.velkost + r(8.0));
        let mut x = st.okraj_x();
        ZALOZKY.map(|(_, kl)| {
            let w = k.sirka(texty::text(j, kl), st.text) + 2.0 * r(24.0);
            let o = Obdlznik::novy(x, y, w, h);
            x += w + r(12.0);
            o
        })
    }

    fn oblast_zaloziek(&self) -> Option<Obdlznik> {
        let st = &self.stupnica;
        let h = (HORE - DOLE) * st.nadpis.velkost + st.rozmer(8.0);
        Some(Obdlznik::novy(0.0, st.okraj_y() - st.rozmer(4.0) - 24.0, W, h + 48.0))
    }

    fn pocet_riadkov_stanic(&self) -> usize {
        let ro = &self.roz;
        (((ro.stanice.h + ro.medzera) / (ro.riadok_stanice + ro.medzera)).floor() as usize).max(1)
    }

    fn pocet_riadkov_skupin(&self) -> usize {
        let ro = &self.roz;
        ((ro.skupiny.h / ro.riadok_skupiny).floor() as usize).max(1)
    }

    /// Viditeľné stanice (indexy v zozname hostiteľa).
    pub fn viditelne(&self) -> Vec<usize> {
        if !self.vidno_stanice() {
            return Vec::new();
        }
        self.filter.iter().skip(self.prva_stanica).take(self.pocet_riadkov_stanic()).copied().collect()
    }

    /// Stanice, ktorým treba program (viditeľné bez programu alebo s reláciou, ktorá skončila) – každá raz.
    pub fn potrebny_program(&mut self) -> Vec<usize> {
        let v: Vec<usize> = self
            .viditelne()
            .into_iter()
            .filter(|i| !self.vyziadany_program.contains(i))
            .filter(|i| match self.program.get(i) {
                None => true,
                Some((Some(t), _)) => t.koniec.is_some_and(|k| k <= self.teraz),
                Some((None, Some(d))) => d.od <= self.teraz,
                Some((None, None)) => false,
            })
            .collect();
        self.vyziadany_program.extend(&v);
        v
    }

    /// Stanice s logom, ktoré treba (viditeľné, ešte nie sú) – každá raz.
    pub fn potrebne_loga(&mut self) -> Vec<usize> {
        let v: Vec<usize> = self
            .viditelne()
            .into_iter()
            .filter(|&i| {
                self.u.stanice[i].logo && !self.loga.contains_key(&i) && !self.vyziadane_loga.contains(&i)
            })
            .collect();
        self.vyziadane_loga.extend(&v);
        v
    }

    /// H45 (A): zabudne, ktoré logá si už vypýtala – ďalšie [`potrebne_loga`](Self::potrebne_loga) vráti **všetky**
    /// chýbajúce viditeľné v poradí obrazovky; hostiteľ (služba plagátov KLÍČA) tak dostane celý zoznam s prioritou
    /// a zruší, čo po posune už nie je potrebné. Logá, ktoré už má, ostanú.
    pub fn zabudni_ziadosti_log(&mut self) {
        self.vyziadane_loga.clear();
    }

    /// H45 (A): stanice s logom, ktoré ešte nie je, na strane **pod** a **nad** viditeľnou (v tomto poradí) – hostiteľ
    /// ich načíta za viditeľnými, aby pri rýchlom pohybe boli hotové. Nič neoznačí ako vypýtané.
    pub fn loga_okolia(&self) -> Vec<usize> {
        if !self.vidno_stanice() {
            return Vec::new();
        }
        let n = self.pocet_riadkov_stanic();
        let (od, po) = (self.prva_stanica, (self.prva_stanica + n).min(self.filter.len()));
        let pod = self.filter.iter().skip(po).take(n);
        let od = od.min(self.filter.len());
        let nad = self.filter[od.saturating_sub(n)..od].iter().rev();
        pod.chain(nad).copied().filter(|&i| self.u.stanice[i].logo && !self.loga.contains_key(&i)).collect()
    }

    /// H45 (A): obdĺžnik loga v riadku stanice (body 1920 × 1080: šírka, výška) – logo 16 : 9 na výšku riadka.
    /// Hostiteľ pýta logá tejto veľkosti (krát mierka), kreslenie ich už nezmenšuje.
    pub fn rozmer_loga(&self) -> (f32, f32) {
        let lh = self.roz.riadok_stanice - 2.0 * self.stupnica.rozmer(12.0);
        (lh * 16.0 / 9.0, lh)
    }

    fn posun_do_pohladu(&mut self) {
        let n = self.pocet_riadkov_stanic();
        if self.stanica_i < self.prva_stanica {
            self.prva_stanica = self.stanica_i;
        } else if self.stanica_i >= self.prva_stanica + n {
            self.prva_stanica = self.stanica_i + 1 - n;
        }
        self.prva_stanica = self.prva_stanica.min(self.filter.len().saturating_sub(n));
        let m = self.pocet_riadkov_skupin();
        if self.skupina_i < self.prva_skupina {
            self.prva_skupina = self.skupina_i;
        } else if self.skupina_i >= self.prva_skupina + m {
            self.prva_skupina = self.skupina_i + 1 - m;
        }
        self.prva_skupina = self.prva_skupina.min(self.polozky.len().saturating_sub(m));
    }

    fn cela() -> Option<Obdlznik> {
        Some(Obdlznik::novy(0.0, 0.0, W, H))
    }

    fn rozsir(o: Obdlznik) -> Obdlznik {
        let d = 16.0;
        Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, o.h + 2.0 * d)
    }

    /// Oblasť staníc, ich posuvníka a riadku „ďalej“ (mení sa s reláciami, časom a zameraním stanice).
    fn oblast_stanic(&self) -> Option<Obdlznik> {
        let ro = &self.roz;
        let s = Self::rozsir(ro.stanice).spoj(&Self::rozsir(self.posuvnik_stanic()));
        let dolu = ro.dalej + (-DOLE * self.stupnica.text.velkost) + 8.0;
        Some(Obdlznik::novy(s.x, s.y, s.w, dolu - s.y))
    }

    /// Posuvník staníc pri pravom okraji bezpečnej plochy.
    fn posuvnik_stanic(&self) -> Obdlznik {
        let o = self.roz.stanice;
        let w = self.stupnica.rozmer(prvky_tv::SIRKA_POSUVNIKA);
        Obdlznik::novy(W - self.stupnica.okraj_x() - w, o.y, w, o.h)
    }

    fn oblast_skupin(&self) -> Option<Obdlznik> {
        Some(Self::rozsir(self.roz.skupiny))
    }

    fn spoj(a: Option<Obdlznik>, b: Option<Obdlznik>) -> Option<Obdlznik> {
        match (a, b) {
            (Some(a), Some(b)) => Some(a.spoj(&b)),
            (a, None) => a,
            (None, b) => b,
        }
    }

    fn otvor_skupinu(&mut self, p: PolozkaSkupin) -> OdozvaStanic {
        if p == PolozkaSkupin::Hladat {
            // H437: slovník mien staníc – číslice ovládača píšu prediktívne (voľba Nastavení)
            let slovnik = crate::pisanie::Slovnik::novy(self.u.stanice.iter().map(|s| s.meno.as_str()));
            let z = ZadanieTextu::nove(self.stupnica, POLE_HLADANIA, None)
                .so_slovnikom(std::sync::Arc::new(slovnik));
            self.hladanie = Some(Box::new(z));
            return OdozvaStanic { prikaz: None, prekresli: Self::cela() };
        }
        if p != self.aktivna {
            self.aktivna = p;
            self.stanica_i = 0;
            self.prva_stanica = 0;
            self.obnov_filter();
        }
        // prázdna skupina: zameranie ostane v skupinách (hlásenie je v zozname, pri jednom stĺpci pod skupinami)
        if !self.filter.is_empty() {
            self.zona = ZonaStanic::Stanice;
        }
        self.posun_do_pohladu();
        OdozvaStanic { prikaz: None, prekresli: Self::cela() }
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostStanic) -> OdozvaStanic {
        let nic = OdozvaStanic::default();
        match u {
            // starý zoznam staníc nemá ľavé menu
            UdalostStanic::Pokoj => nic,
            UdalostStanic::Kluc(k) if self.hladanie.is_some() => {
                let z = self.hladanie.as_mut().expect("hľadanie");
                match z.udalost(UdalostZadania::Kluc(k)) {
                    OdozvaZadania::Nic => nic,
                    OdozvaZadania::Prekresli(o) => OdozvaStanic { prikaz: None, prekresli: Some(o) },
                    OdozvaZadania::Hotovo(t) => {
                        self.hladanie = None;
                        self.vysledky = None;
                        self.aktivna = PolozkaSkupin::Vysledky;
                        self.obnov_polozky();
                        self.obnov_filter();
                        self.skupina_i =
                            self.polozky.iter().position(|&p| p == PolozkaSkupin::Vysledky).unwrap_or(0);
                        self.stanica_i = 0;
                        self.prva_stanica = 0;
                        self.zona = ZonaStanic::Skupiny;
                        self.posun_do_pohladu();
                        OdozvaStanic { prikaz: Some(PrikazStanic::Hladaj(t)), prekresli: Self::cela() }
                    }
                    OdozvaZadania::Spat => {
                        self.hladanie = None;
                        OdozvaStanic { prikaz: None, prekresli: Self::cela() }
                    }
                }
            }
            UdalostStanic::Kluc(k) => self.kluc(k),
            UdalostStanic::Cas { teraz, posun_s } => {
                let minuta = |t: i64| (t + i64::from(posun_s)).div_euclid(60);
                let zmena = minuta(teraz) != minuta(self.teraz) || posun_s != self.posun_s;
                self.teraz = teraz;
                self.posun_s = posun_s;
                // skončené relácie si obrazovka vypýta znova
                let skoncene: Vec<usize> = self
                    .program
                    .iter()
                    .filter(|(_, (t, d))| match (t, d) {
                        (Some(t), _) => t.koniec.is_some_and(|k| k <= teraz),
                        (None, Some(d)) => d.od <= teraz,
                        _ => false,
                    })
                    .map(|(&i, _)| i)
                    .collect();
                for i in skoncene {
                    self.vyziadany_program.remove(&i);
                }
                if zmena && self.vidno_stanice() && self.hladanie.is_none() {
                    OdozvaStanic { prikaz: None, prekresli: self.oblast_stanic() }
                } else {
                    nic
                }
            }
            UdalostStanic::Program { stanica, teraz, dalej } => {
                self.vyziadany_program.remove(&stanica);
                let novy = (teraz, dalej);
                if self.program.get(&stanica) == Some(&novy) {
                    return nic;
                }
                self.program.insert(stanica, novy);
                if self.viditelne().contains(&stanica) && self.hladanie.is_none() {
                    OdozvaStanic { prikaz: None, prekresli: self.oblast_stanic() }
                } else {
                    nic
                }
            }
            UdalostStanic::Logo(i, p) => {
                self.vyziadane_loga.remove(&i);
                self.loga.insert(i, p);
                if self.viditelne().contains(&i) && self.hladanie.is_none() {
                    OdozvaStanic { prikaz: None, prekresli: self.oblast_stanic() }
                } else {
                    nic
                }
            }
            UdalostStanic::Vysledky(v) => {
                let n = self.u.stanice.len();
                self.vysledky = Some(v.into_iter().filter(|&i| i < n).collect());
                if self.aktivna != PolozkaSkupin::Vysledky {
                    return nic;
                }
                self.obnov_filter();
                self.posun_do_pohladu();
                if self.hladanie.is_some() {
                    nic
                } else {
                    OdozvaStanic { prikaz: None, prekresli: Self::cela() }
                }
            }
            UdalostStanic::Cislo(c) => {
                let nove = c.map(|(cislo, cislic)| super::cislo::RozpisaneCislo {
                    cislo,
                    cislic,
                    meno: self.u.stanice.iter().find(|s| s.cislo == cislo).map(|s| s.meno.clone()),
                });
                if nove == self.cislo {
                    return nic;
                }
                self.cislo = nove;
                if self.hladanie.is_some() {
                    return nic;
                }
                // číslo je v hlavičke vpravo (namiesto zdroja) – prekreslí sa hlavička
                OdozvaStanic { prikaz: None, prekresli: self.oblast_zaloziek() }
            }
            UdalostStanic::Hlasenie(h) => {
                let nove = h.map(|(cislo, text)| super::cislo::RozpisaneCislo {
                    cislo,
                    // H176 d1: hotové číslo – bez núl na začiatku a bez podčiarkovníka
                    cislic: 0,
                    meno: Some(text),
                });
                if nove == self.cislo {
                    return nic;
                }
                self.cislo = nove;
                if self.hladanie.is_some() {
                    return nic;
                }
                OdozvaStanic { prikaz: None, prekresli: self.oblast_zaloziek() }
            }
        }
    }

    /// Rozpísané číslo stanice (na skúšky).
    pub fn cislo(&self) -> Option<&super::cislo::RozpisaneCislo> {
        self.cislo.as_ref()
    }

    fn kluc(&mut self, k: Kluc) -> OdozvaStanic {
        let nic = OdozvaStanic::default();
        match self.zona {
            ZonaStanic::Zalozky => match k {
                Kluc::Vlavo if self.zalozka_i > 0 => {
                    self.zalozka_i -= 1;
                    OdozvaStanic { prikaz: None, prekresli: self.oblast_zaloziek() }
                }
                Kluc::Vpravo if self.zalozka_i + 1 < ZALOZKY.len() => {
                    self.zalozka_i += 1;
                    OdozvaStanic { prikaz: None, prekresli: self.oblast_zaloziek() }
                }
                Kluc::Ok if ZALOZKY[self.zalozka_i].0.is_some() => {
                    OdozvaStanic { prikaz: ZALOZKY[self.zalozka_i].0.map(PrikazStanic::Vod), prekresli: None }
                }
                Kluc::Ok | Kluc::Dole => {
                    // späť do zoznamu; prázdna skupina = zameranie v skupinách
                    self.zona = if self.zona_pod == ZonaStanic::Stanice && !self.filter.is_empty() {
                        ZonaStanic::Stanice
                    } else {
                        ZonaStanic::Skupiny
                    };
                    self.zalozka_i = 0;
                    OdozvaStanic { prikaz: None, prekresli: Self::cela() }
                }
                Kluc::Spat => OdozvaStanic { prikaz: Some(PrikazStanic::Zavriet), prekresli: None },
                _ => nic,
            },
            ZonaStanic::Skupiny => {
                let n = self.polozky.len();
                match k {
                    Kluc::Hore if self.skupina_i > 0 => {
                        self.skupina_i -= 1;
                        self.posun_do_pohladu();
                        OdozvaStanic { prikaz: None, prekresli: self.oblast_skupin() }
                    }
                    Kluc::Hore if self.u.vod => self.na_zalozky(),
                    Kluc::Dole if self.skupina_i + 1 < n => {
                        self.skupina_i += 1;
                        self.posun_do_pohladu();
                        OdozvaStanic { prikaz: None, prekresli: self.oblast_skupin() }
                    }
                    // H41: o stranu (CH±, Page Up / Page Down) a prvá / posledná skupina (Home / End)
                    k if crate::zoznam::je_presun(k) => {
                        match crate::zoznam::presun(k, self.skupina_i, n, self.pocet_riadkov_skupin()) {
                            Some(i) if i != self.skupina_i => {
                                self.skupina_i = i;
                                self.posun_do_pohladu();
                                OdozvaStanic { prikaz: None, prekresli: self.oblast_skupin() }
                            }
                            _ => nic,
                        }
                    }
                    Kluc::Vpravo if !self.filter.is_empty() => {
                        self.zona = ZonaStanic::Stanice;
                        let o = if self.roz.dva_stlpce {
                            Self::spoj(self.oblast_skupin(), self.oblast_stanic())
                        } else {
                            Self::cela()
                        };
                        OdozvaStanic { prikaz: None, prekresli: o }
                    }
                    Kluc::Ok => self.otvor_skupinu(self.polozky[self.skupina_i]),
                    Kluc::Spat if !self.roz.dva_stlpce && !self.filter.is_empty() => {
                        self.zona = ZonaStanic::Stanice;
                        OdozvaStanic { prikaz: None, prekresli: Self::cela() }
                    }
                    Kluc::Spat => OdozvaStanic { prikaz: Some(PrikazStanic::Zavriet), prekresli: None },
                    _ => nic,
                }
            }
            ZonaStanic::Stanice => {
                let n = self.filter.len();
                match k {
                    Kluc::Hore if self.stanica_i > 0 => {
                        self.stanica_i -= 1;
                        self.posun_do_pohladu();
                        OdozvaStanic { prikaz: None, prekresli: self.oblast_stanic() }
                    }
                    Kluc::Hore if self.u.vod => self.na_zalozky(),
                    Kluc::Dole if self.stanica_i + 1 < n => {
                        self.stanica_i += 1;
                        self.posun_do_pohladu();
                        OdozvaStanic { prikaz: None, prekresli: self.oblast_stanic() }
                    }
                    // H41: o stranu (CH±, Page Up / Page Down – viditeľné riadky) a prvá / posledná stanica
                    // (Home / End) – `tv::zoznam`
                    k if crate::zoznam::je_presun(k) => {
                        match crate::zoznam::presun(k, self.stanica_i, n, self.pocet_riadkov_stanic()) {
                            Some(i) if i != self.stanica_i => {
                                self.stanica_i = i;
                                self.posun_do_pohladu();
                                OdozvaStanic { prikaz: None, prekresli: self.oblast_stanic() }
                            }
                            _ => nic,
                        }
                    }
                    Kluc::Vlavo => {
                        self.zona = ZonaStanic::Skupiny;
                        self.skupina_i = self.polozky.iter().position(|&p| p == self.aktivna).unwrap_or(0);
                        self.posun_do_pohladu();
                        let o = if self.roz.dva_stlpce {
                            Self::spoj(self.oblast_skupin(), self.oblast_stanic())
                        } else {
                            Self::cela()
                        };
                        OdozvaStanic { prikaz: None, prekresli: o }
                    }
                    Kluc::Ok if n > 0 => OdozvaStanic {
                        prikaz: Some(PrikazStanic::Prehraj(self.filter[self.stanica_i])),
                        prekresli: None,
                    },
                    Kluc::Ponuka if n > 0 => {
                        let i = self.filter[self.stanica_i];
                        let pridat = !self.oblubene.contains(&i);
                        if pridat {
                            self.oblubene.push(i);
                        } else {
                            self.oblubene.retain(|&x| x != i);
                        }
                        if self.aktivna == PolozkaSkupin::Oblubene {
                            self.obnov_filter();
                            self.posun_do_pohladu();
                            if self.filter.is_empty() {
                                self.zona = ZonaStanic::Skupiny;
                                self.skupina_i =
                                    self.polozky.iter().position(|&p| p == self.aktivna).unwrap_or(0);
                                self.posun_do_pohladu();
                            }
                        }
                        OdozvaStanic {
                            prikaz: Some(PrikazStanic::Oblubena(i, pridat)),
                            prekresli: Self::cela(),
                        }
                    }
                    // napísané písmeno skočí na ďalšiu stanicu, ktorá ním začína (vlastník 6. 12., `tv::zoznam`);
                    // číslice sú číslo stanice (`UdalostStanic::Cislo`), nie skok
                    Kluc::Znak(c) if c.is_alphabetic() && n > 0 => {
                        let mena = self.filter.iter().map(|&i| self.u.stanice[i].meno.as_str());
                        match crate::zoznam::skok(mena, self.stanica_i, k) {
                            Some(i) if i != self.stanica_i => {
                                self.stanica_i = i;
                                self.posun_do_pohladu();
                                OdozvaStanic { prikaz: None, prekresli: self.oblast_stanic() }
                            }
                            _ => nic,
                        }
                    }
                    Kluc::Spat => OdozvaStanic { prikaz: Some(PrikazStanic::Zavriet), prekresli: None },
                    _ => nic,
                }
            }
        }
    }

    /// Kľúč hlásenia pri prázdnej aktívnej skupine.
    fn text_prazdneho(&self) -> &'static str {
        match self.aktivna {
            PolozkaSkupin::Oblubene => "iptv.stanice.ziadne_oblubene",
            PolozkaSkupin::Vysledky if self.vysledky.is_none() => "iptv.stanice.hladam",
            _ => "iptv.stanice.nic",
        }
    }

    fn cas(&self, t: i64) -> String {
        let s = (t + i64::from(self.posun_s)).rem_euclid(86_400);
        format!("{}:{:02}", s / 3600, s / 60 % 60)
    }

    fn text_skupiny(&self, j: texty::Jazyk, p: PolozkaSkupin) -> String {
        match p {
            PolozkaSkupin::Hladat => texty::text(j, "iptv.stanice.hladat").to_string(),
            PolozkaSkupin::Vysledky => match &self.vysledky {
                Some(v) => format!("{} ({})", texty::text(j, "iptv.stanice.vysledky"), v.len()),
                None => texty::text(j, "iptv.stanice.vysledky").to_string(),
            },
            PolozkaSkupin::Oblubene => {
                format!("{} ({})", texty::text(j, "iptv.stanice.oblubene"), self.oblubene.len())
            }
            PolozkaSkupin::Vsetky => {
                format!("{} ({})", texty::text(j, "iptv.stanice.vsetky"), self.u.stanice.len())
            }
            PolozkaSkupin::Skupina(s) => {
                let g = &self.u.skupiny[s];
                format!("{} ({})", g.meno, g.pocet)
            }
        }
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        if let Some(z) = &self.hladanie {
            return z.kresli(v, mierka);
        }
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        let (x0, x1) = (st.okraj_x(), W - st.okraj_x());
        // hlavička: Živá TV (pri VOD záložky Živé · Filmy · Seriály) · vpravo zdroj a aktívna skupina (čo sa zmestí)
        let koniec_hlavicky = if self.u.vod {
            let zal = self.zalozky(&k, j);
            for (i, (o, (druh, kl))) in zal.iter().zip(ZALOZKY).enumerate() {
                let zamerana = self.zona == ZonaStanic::Zalozky && i == self.zalozka_i;
                if zamerana {
                    k.obdlznik(o.x, o.y, o.w, o.h, r(12.0), zmiesaj(t.plocha_vyssia, t.akcent, 70));
                }
                let z = zakladna_v_strede(o.y, o.h, st.text);
                k.text_v_strede(texty::text(j, kl), o.x, o.w, z, st.text, t.text);
                if druh.is_none() {
                    // vybraná záložka (táto obrazovka): pásik pod textom
                    let w = k.sirka(texty::text(j, kl), st.text);
                    k.obdlznik(o.x + (o.w - w) / 2.0, o.y + o.h - r(8.0), w, r(4.0), r(2.0), t.akcent);
                }
                if zamerana {
                    prvky_tv::zameranie(&mut k, t, o.x, o.y, o.w, o.h, r(12.0));
                }
            }
            zal[2].x + zal[2].w
        } else {
            let nadpis = texty::text(j, "iptv.stanice.nadpis");
            k.text(nadpis, x0, ro.nadpis, st.nadpis, t.text)
        };
        let volne = x1 - koniec_hlavicky - r(48.0);
        let z = if self.u.vod {
            let h = (HORE - DOLE) * st.nadpis.velkost + r(8.0);
            zakladna_v_strede(st.okraj_y() - r(4.0), h, st.text)
        } else {
            ro.nadpis
        };
        if let Some(c) = &self.cislo {
            // rozpísané číslo stanice v hlavičke vpravo namiesto zdroja: „12_“ veľko, meno stanice (čo sa zmestí)
            let text = c.text();
            let cw = k.sirka_cisel(&text, st.nadpis);
            let meno = c.meno.clone().unwrap_or_else(|| texty::text(j, "iptv.cislo.nie_je").to_string());
            let mw = (volne - cw - r(24.0)).max(0.0);
            let meno = skrat(&k, &meno, mw, st.text);
            let f = if c.meno.is_some() { t.text } else { t.text_druhy };
            let mx = x1 - k.sirka(&meno, st.text);
            if !meno.is_empty() {
                k.text(&meno, mx, z, st.text, f);
            }
            k.cisla(&text, mx - r(24.0) - cw, z, st.nadpis, t.akcent_v_texte);
        } else {
            let skupina = self.text_skupiny(j, self.aktivna);
            // H452: zdroj bez menovky (adresa servera sa na TV neukazuje) – len skupina, bez „ · “ na začiatku
            let so_zdrojom = if self.u.zdroj.is_empty() {
                String::new()
            } else {
                format!("{} · {skupina}", self.u.zdroj)
            };
            let vpravo = [so_zdrojom, skupina, self.u.zdroj.clone()]
                .into_iter()
                .find(|s| !s.is_empty() && k.sirka(s, st.text) <= volne);
            if let Some(s) = vpravo {
                k.text_vpravo(&s, x1, z, st.text, t.text_druhy);
            }
        }
        if self.vidno_skupiny() {
            self.kresli_skupiny(&mut k, v);
        }
        if self.vidno_stanice() {
            self.kresli_stanice(&mut k, v);
        } else if self.filter.is_empty() && self.aktivna != PolozkaSkupin::Hladat {
            // jeden stĺpec, prázdna aktívna skupina: hlásenie pod skupinami
            let h = skrat(&k, texty::text(j, self.text_prazdneho()), x1 - x0, st.text);
            k.text(&h, x0, ro.dalej, st.text, t.text_druhy);
        }
        // nápoveda (keď sa zmestí)
        let napoveda = texty::text(j, "iptv.stanice.napoveda");
        if k.sirka(napoveda, st.popis) <= x1 - x0 {
            k.text(napoveda, x0, ro.napoveda, st.popis, t.text_druhy);
        }
        k
    }

    fn kresli_skupiny(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let o = ro.skupiny;
        k.obdlznik(o.x, o.y, o.w, o.h, r(16.0), zmiesaj(t.okolie, t.plocha, 80));
        let pod = r(12.0);
        for (n, (i, &p)) in self
            .polozky
            .iter()
            .enumerate()
            .skip(self.prva_skupina)
            .take(self.pocet_riadkov_skupin())
            .enumerate()
        {
            let y = o.y + n as f32 * ro.riadok_skupiny;
            let (x, w, h) = (o.x + pod, o.w - 2.0 * pod, ro.riadok_skupiny - r(6.0));
            let zamerana = self.zona == ZonaStanic::Skupiny && i == self.skupina_i;
            if zamerana {
                k.obdlznik(x, y, w, h, r(12.0), zmiesaj(t.plocha_vyssia, t.akcent, 70));
            }
            if p == self.aktivna {
                // aktívna skupina: pásik vľavo
                k.obdlznik(x, y + h * 0.2, r(5.0), h * 0.6, r(2.0), t.akcent);
            }
            let txt = skrat(k, &self.text_skupiny(j, p), w - r(40.0), st.text);
            k.text(&txt, x + r(20.0), zakladna_v_strede(y, h, st.text), st.text, t.text);
            if zamerana {
                prvky_tv::zameranie(k, t, x, y, w, h, r(12.0));
            }
        }
        // posuvník v okraji panela vpravo od riadkov
        let pw = r(prvky_tv::SIRKA_POSUVNIKA).min(pod - 2.0);
        let n = self.pocet_riadkov_skupin();
        prvky_tv::posuvnik(
            k,
            t,
            o.x + o.w - pod + (pod - pw) / 2.0,
            o.y,
            pw,
            n as f32 * ro.riadok_skupiny - r(6.0),
            self.prva_skupina as f32,
            n as f32,
            self.polozky.len() as f32,
        );
    }

    fn kresli_stanice(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let o = ro.stanice;
        if self.filter.is_empty() {
            let kluc = self.text_prazdneho();
            let mut y = o.y + HORE * st.text.velkost + r(12.0);
            for riadok in prvky_tv::zalom(k, texty::text(j, kluc), o.w, st.text) {
                k.text(&riadok, o.x, y, st.text, t.text_druhy);
                y += rozstup_riadkov(st.text);
            }
            return;
        }
        let sirka_cisla = k.sirka("0000", st.text);
        for (n, &i) in self.viditelne().iter().enumerate() {
            let s = &self.u.stanice[i];
            let y = o.y + n as f32 * (ro.riadok_stanice + ro.medzera);
            let h = ro.riadok_stanice;
            let zamerana = self.zona == ZonaStanic::Stanice && self.filter.get(self.stanica_i) == Some(&i);
            let fill = if zamerana { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha };
            // na zameranom riadku (akcentová plocha) aj druhý text plnou farbou – sivý by nemal kontrast 4,5 : 1
            let druhy = if zamerana { t.text } else { t.text_druhy };
            k.obdlznik(o.x, y, o.w, h, r(12.0), fill);
            let mut x = o.x + r(20.0);
            let z1 = y + r(8.0) + HORE * st.text.velkost;
            let z2 = z1 + riadok2(st);
            // číslo vpravo zarovnané v stĺpci
            k.text_vpravo(&s.cislo.to_string(), x + sirka_cisla, z1, st.text, druhy);
            x += sirka_cisla + r(20.0);
            // logo 16 : 9 (alebo prázdna plocha)
            let lh = h - 2.0 * r(12.0);
            let lw = lh * 16.0 / 9.0;
            let ly = y + r(12.0);
            k.obdlznik(x, ly, lw, lh, r(8.0), zmiesaj(t.plocha_vyssia, t.okolie, 40));
            if let Some(p) = self.loga.get(&i) {
                let m = (lw / p.w as f32).min(lh / p.h as f32);
                let (pw, ph) = (p.w as f32 * m, p.h as f32 * m);
                // H45 (A): logo s priehľadnosťou zložené na podklad (inak by priehľadné miesta boli čierne)
                let p = crate::s3::na_podklad(p, zmiesaj(t.plocha_vyssia, t.okolie, 40));
                k.obraz(&p.body, p.w, p.h, x + (lw - pw) / 2.0, ly + (lh - ph) / 2.0, pw, ph, 0.0);
            }
            x += lw + r(20.0);
            let vpravo = o.x + o.w - r(20.0);
            // obľúbená: hviezda vpravo hore
            let mut koniec_mena = vpravo;
            if self.oblubene.contains(&i) {
                let s_ikony = st.text.velkost * 1.1;
                k.ikona(
                    Ikona::Hviezda,
                    vpravo - s_ikony,
                    z1 - st.text.velkost / 2.0 - s_ikony / 2.0,
                    s_ikony,
                    t.hviezda,
                );
                koniec_mena -= s_ikony + r(16.0);
            }
            let meno = skrat(k, &s.meno, koniec_mena - x, st.text);
            k.text(&meno, x, z1, st.text, t.text);
            // teraz: názov, čas a priebeh
            match self.program.get(&i) {
                Some((Some(rel), _)) => {
                    let cas = match rel.koniec {
                        Some(kn) => format!("{}–{}", self.cas(rel.od), self.cas(kn)),
                        None => self.cas(rel.od),
                    };
                    let wc = k.sirka(&cas, st.popis);
                    k.text_vpravo(&cas, vpravo, z2, st.popis, druhy);
                    let nazov = skrat(k, &rel.nazov, vpravo - wc - r(24.0) - x, st.popis);
                    k.text(&nazov, x, z2, st.popis, druhy);
                    if let Some(kn) = rel.koniec.filter(|&kn| kn > rel.od) {
                        // priebeh po minútach (prekresľuje sa raz za minútu)
                        let minuta = self.teraz - (self.teraz + i64::from(self.posun_s)).rem_euclid(60);
                        let podiel = ((minuta - rel.od) as f32 / (kn - rel.od) as f32).clamp(0.0, 1.0);
                        let by = z2 - DOLE * st.popis.velkost + r(3.0);
                        let bw = vpravo - x;
                        k.obdlznik(x, by, bw, r(4.0), r(2.0), zmiesaj(fill, t.text, 30));
                        k.obdlznik(x, by, bw * podiel, r(4.0), r(2.0), t.text);
                    }
                }
                Some((None, None)) => {
                    k.text(texty::text(j, "iptv.stanice.bez_programu"), x, z2, st.popis, druhy);
                }
                _ => {}
            }
            if zamerana {
                prvky_tv::zameranie(k, t, o.x, y, o.w, h, r(12.0));
            }
        }
        let p = self.posuvnik_stanic();
        let n = self.pocet_riadkov_stanic();
        let vyska = n as f32 * (ro.riadok_stanice + ro.medzera) - ro.medzera;
        prvky_tv::posuvnik(
            k,
            t,
            p.x,
            p.y,
            p.w,
            vyska.min(p.h),
            self.prva_stanica as f32,
            n as f32,
            self.filter.len() as f32,
        );
        // ďalej pre zameranú stanicu
        if let Some(&i) = self.filter.get(self.stanica_i)
            && let Some((_, Some(d))) = self.program.get(&i)
        {
            let txt =
                texty::text_s(j, "iptv.stanice.dalej", &[("cas", &self.cas(d.od)), ("nazov", &d.nazov)]);
            let txt = skrat(k, &txt, o.w, st.text);
            k.text(&txt, o.x, ro.dalej, st.text, t.text_druhy);
        }
    }
}

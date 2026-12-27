//! Správa doplnkov LÝRY (`claude/lyra-doplnky.md`, časť 4 – C): zoznam doplnkov (meno, verzia, označenie =
//! hostiteľ + odtlačok, zapnutý, upozornenia **P2P – neprehrá sa**, **pre dospelých**, **nezabezpečený (HTTP)**),
//! akcie zameraného doplnku v okne (zapnúť/vypnúť, posunúť vyššie/nižšie, obnoviť, odobrať s potvrdením)
//! a pridanie doplnku adresou (spoločné zadanie textu). Poškodený zoznam: hlásenie a **Začať odznova**.
//!
//! Celú adresu doplnku obrazovka ukáže len pri písaní; v zozname len označenie. Meno protokolu ani aplikácie sa
//! nikde nepíše (pravidlo S2). Mená a texty od doplnku sú pred kreslením bez riadiacich znakov.

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::detail::skrat;
use crate::texty;
use crate::udalosti::Kluc;
use crate::zadanie::{DruhKlavesnice, OdozvaZadania, Pole, UdalostZadania, ZadanieTextu};
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};

const H: f32 = 1080.0;

/// Doplnok v zozname (z `lyra_doplnky::Doplnok` – adresa len ako označenie).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DoplnokZoznamu {
    pub meno: String,
    pub verzia: String,
    /// `AdresaDoplnku::oznacenie()` – hostiteľ + odtlačok
    pub oznacenie: String,
    pub zapnuty: bool,
    /// ponúka P2P (torrenty) – LÝRA ich neprehrá
    pub p2p: bool,
    pub dospely: bool,
    /// adresa https (`zabezpecena()`)
    pub zabezpeceny: bool,
}

/// Chyba od hostiteľa (z `lyra_doplnky::Chyba`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChybaDoplnku {
    /// neplatná adresa (nie https, bez /manifest.json)
    Adresa,
    /// sieť, doplnok neodpovedá
    Siet,
    /// neplatná odpoveď alebo manifest
    Odpoved,
    /// doplnok už je v zozname
    Uz,
    /// priveľa doplnkov
    Vela,
    /// doplnok neponúka nič prehrateľné
    Nepodporovany,
    /// zoznam sa nepodarilo uložiť
    Ulozenie,
}

impl ChybaDoplnku {
    fn kluc(self) -> &'static str {
        match self {
            ChybaDoplnku::Adresa => "doplnky.chyba.adresa",
            ChybaDoplnku::Siet => "doplnky.chyba.siet",
            ChybaDoplnku::Odpoved => "doplnky.chyba.odpoved",
            ChybaDoplnku::Uz => "doplnky.chyba.uz",
            ChybaDoplnku::Vela => "doplnky.chyba.vela",
            ChybaDoplnku::Nepodporovany => "doplnky.chyba.nic",
            ChybaDoplnku::Ulozenie => "doplnky.chyba.ulozenie",
        }
    }
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostDoplnkov {
    Kluc(Kluc),
    /// nový stav zoznamu (po pridaní, obnovení, načítaní)
    Zoznam(Vec<DoplnokZoznamu>),
    /// chyba posledného príkazu (pri pridávaní sa vráti do poľa adresy)
    Chyba(ChybaDoplnku),
    /// uložený zoznam je poškodený – ponúknuť začať odznova
    Poskodeny,
}

/// Príkaz pre hostiteľa (index = poradie v zozname).
#[derive(Clone, PartialEq, Eq)]
pub enum PrikazDoplnkov {
    /// pridať doplnok s adresou (celá adresa – nikdy do záznamu; `Debug` ju nevypíše)
    Pridaj(String),
    Zapni(usize, bool),
    /// presunúť z indexu na index
    Presun(usize, usize),
    Obnov(usize),
    Odober(usize),
    /// poškodený zoznam: začať s prázdnym
    ZacatOdznova,
    Zavriet,
}

impl std::fmt::Debug for PrikazDoplnkov {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PrikazDoplnkov::Pridaj(_) => write!(f, "Pridaj(…)"),
            PrikazDoplnkov::Zapni(i, z) => write!(f, "Zapni({i}, {z})"),
            PrikazDoplnkov::Presun(a, b) => write!(f, "Presun({a}, {b})"),
            PrikazDoplnkov::Obnov(i) => write!(f, "Obnov({i})"),
            PrikazDoplnkov::Odober(i) => write!(f, "Odober({i})"),
            PrikazDoplnkov::ZacatOdznova => write!(f, "ZacatOdznova"),
            PrikazDoplnkov::Zavriet => write!(f, "Zavriet"),
        }
    }
}

/// Odozva obrazovky.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaDoplnkov {
    pub prikaz: Option<PrikazDoplnkov>,
    pub prekresli: Option<Obdlznik>,
}

/// Akcia v okne zameraného doplnku.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AkciaDoplnku {
    ZapnutVypnut,
    Vyssie,
    Nizsie,
    Obnovit,
    Odobrat,
}

/// Stav obrazovky navonok.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StavDoplnkov {
    /// zoznam; zameraný riadok (0 = Pridať doplnok)
    Zoznam(usize),
    /// okno akcií doplnku `i`, zameraná akcia
    Akcie(usize, AkciaDoplnku),
    /// potvrdenie odobratia doplnku `i` (zamerané Odobrať = `true`)
    Odobrat(usize, bool),
    Pridanie,
    Pridavam,
    Poskodeny,
}

#[derive(Clone)]
enum Stav {
    Zoznam,
    Akcie(usize, usize),
    Odobrat(usize, bool),
    Pridanie(Box<ZadanieTextu>),
    Pridavam(String),
    Poskodeny,
}

const POLE_ADRESY: Pole = Pole {
    nadpis: "doplnky.adresa",
    navod: Some("doplnky.adresa_navod"),
    napoveda: Some("zadanie.napoveda_adresy"),
    klavesnica: DruhKlavesnice::Text,
    skryte: false,
    povinne: true,
    // H455: adresa doplnku – číslica píše číslicu prvú
    udaje: true,
    potvrdit: "doplnky.pridat_kratko",
    spat: "s3.spat_zrusit",
};

/// Text od doplnku bez riadiacich znakov.
fn bez_riadiacich(t: &str) -> String {
    t.chars().filter(|c| !c.is_control()).collect()
}

/// Správa doplnkov.
#[derive(Clone)]
pub struct SpravaDoplnkov {
    /// H62: verzia obrazu – nová pri každej zmene, ktorá môže zmeniť obraz ([`SpravaDoplnkov::verzia_obrazu`])
    verzia: u64,
    stupnica: StupnicaTv,
    doplnky: Vec<DoplnokZoznamu>,
    stav: Stav,
    riadok: usize,
    prvy: usize,
    /// hlásenie pod zoznamom (chyba obnovy, uloženia)
    hlasenie: Option<ChybaDoplnku>,
    /// ľavý okraj obsahu (za ľavým menu – `nastav_lavy_okraj`)
    lavy: f32,
    /// zameranie v obsahu (nie v ľavom menu) – [`Self::nastav_aktivny`]
    aktivny: bool,
}

impl std::fmt::Debug for SpravaDoplnkov {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpravaDoplnkov")
            .field("doplnkov", &self.doplnky.len())
            .field("stav", &self.stav())
            .finish()
    }
}

impl SpravaDoplnkov {
    /// H62 (A 7488953200): verzia obrazu – mení sa pri každej udalosti a nastavení, ktoré môžu zmeniť obraz.
    /// Hostiteľ si pri odchode do zásobníka uloží obraz s verziou; pri návrate s rovnakou verziou ho len prenesie.
    pub fn verzia_obrazu(&self) -> u64 {
        self.verzia
    }

    /// Nová obrazovka so zoznamom od hostiteľa (zameraný prvý doplnok, inak Pridať doplnok).
    pub fn nova(st: StupnicaTv, doplnky: Vec<DoplnokZoznamu>) -> SpravaDoplnkov {
        let riadok = usize::from(!doplnky.is_empty());
        SpravaDoplnkov {
            verzia: crate::domov::nova_verzia(),
            stupnica: st,
            doplnky: Self::ocisti(doplnky),
            stav: Stav::Zoznam,
            riadok,
            prvy: 0,
            hlasenie: None,
            lavy: st.okraj_x(),
            aktivny: true,
        }
    }

    fn ocisti(v: Vec<DoplnokZoznamu>) -> Vec<DoplnokZoznamu> {
        v.into_iter()
            .map(|d| DoplnokZoznamu {
                meno: bez_riadiacich(&d.meno),
                verzia: bez_riadiacich(&d.verzia),
                oznacenie: bez_riadiacich(&d.oznacenie),
                ..d
            })
            .collect()
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    pub fn doplnky(&self) -> &[DoplnokZoznamu] {
        &self.doplnky
    }

    pub fn stav(&self) -> StavDoplnkov {
        match &self.stav {
            Stav::Zoznam => StavDoplnkov::Zoznam(self.riadok),
            Stav::Akcie(i, a) => StavDoplnkov::Akcie(*i, self.akcie(*i)[*a]),
            Stav::Odobrat(i, b) => StavDoplnkov::Odobrat(*i, *b),
            Stav::Pridanie(_) => StavDoplnkov::Pridanie,
            Stav::Pridavam(_) => StavDoplnkov::Pridavam,
            Stav::Poskodeny => StavDoplnkov::Poskodeny,
        }
    }

    /// Zadanie adresy (pri pridávaní).
    pub fn zadanie(&self) -> Option<&ZadanieTextu> {
        match &self.stav {
            Stav::Pridanie(z) => Some(z),
            _ => None,
        }
    }

    /// Akcie doplnku `i` (vyššie len nie prvý, nižšie len nie posledný).
    fn akcie(&self, i: usize) -> Vec<AkciaDoplnku> {
        let mut v = vec![AkciaDoplnku::ZapnutVypnut];
        if i > 0 {
            v.push(AkciaDoplnku::Vyssie);
        }
        if i + 1 < self.doplnky.len() {
            v.push(AkciaDoplnku::Nizsie);
        }
        v.extend([AkciaDoplnku::Obnovit, AkciaDoplnku::Odobrat]);
        v
    }

    fn cela(&self) -> Option<Obdlznik> {
        Some(Obdlznik::novy(0.0, 0.0, self.stupnica.sirka_plochy, H))
    }

    // ------------------------------------------------------------------------------------------- rozloženie

    fn riadok_h(&self) -> f32 {
        let st = &self.stupnica;
        st.rozmer(12.0) + HORE * st.text.velkost - DOLE * st.text.velkost
            + HORE * st.popis.velkost
            + st.rozmer(4.0)
            - DOLE * st.popis.velkost
            + st.rozmer(14.0)
    }

    /// Horný okraj zoznamu, spodný okraj (nad hlásením a nápovedou) a účarie návodu (pri veľkom písme žiadne).
    fn zoznam_y(&self) -> (f32, f32, Option<f32>) {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let nadpis = st.akcia_y() + HORE * st.nadpis.velkost;
        let pod_nadpisom = nadpis - DOLE * st.nadpis.velkost;
        let dole = H - st.akcia_y() - rozstup_riadkov(st.text) - r(12.0);
        // návod jeden riadok, keď ostane aspoň 3 riadky zoznamu
        let s_navodom = pod_nadpisom + r(16.0) + rozstup_riadkov(st.text) + r(20.0);
        if (dole - s_navodom) / (self.riadok_h() + r(8.0)) >= 3.0 {
            (s_navodom, dole, Some(pod_nadpisom + r(16.0) + HORE * st.text.velkost))
        } else {
            (pod_nadpisom + r(24.0), dole, None)
        }
    }

    fn riadkov_na_obrazovke(&self) -> usize {
        let (hore, dole, _) = self.zoznam_y();
        (((dole - hore + self.stupnica.rozmer(8.0)) / (self.riadok_h() + self.stupnica.rozmer(8.0))).floor()
            as usize)
            .max(1)
    }

    fn posun(&mut self) {
        let n = self.riadkov_na_obrazovke();
        if self.riadok < self.prvy {
            self.prvy = self.riadok;
        } else if self.riadok >= self.prvy + n {
            self.prvy = self.riadok + 1 - n;
        }
    }

    fn oblast_zoznamu(&self) -> Option<Obdlznik> {
        let (hore, _, _) = self.zoznam_y();
        Some(Obdlznik::novy(0.0, hore - 24.0, self.stupnica.sirka_plochy, H - hore + 24.0))
    }

    // ------------------------------------------------------------------------------------------- udalosti

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostDoplnkov) -> OdozvaDoplnkov {
        self.verzia = crate::domov::nova_verzia();
        let nic = OdozvaDoplnkov::default();
        match u {
            UdalostDoplnkov::Zoznam(v) => {
                let novy = matches!(self.stav, Stav::Pridavam(_));
                self.doplnky = Self::ocisti(v);
                if novy {
                    // pridaný doplnok je na konci – zamerať ho
                    self.stav = Stav::Zoznam;
                    self.riadok = self.doplnky.len();
                } else if !matches!(self.stav, Stav::Pridanie(_)) {
                    self.stav = Stav::Zoznam;
                }
                self.riadok = self.riadok.min(self.doplnky.len());
                self.hlasenie = None;
                self.posun();
                OdozvaDoplnkov { prikaz: None, prekresli: self.cela() }
            }
            UdalostDoplnkov::Chyba(ch) => {
                if let Stav::Pridavam(adresa) = &self.stav {
                    let mut z = ZadanieTextu::nove(self.stupnica, POLE_ADRESY, Some(adresa));
                    z.udalost(UdalostZadania::Chyba(ch.kluc()));
                    self.stav = Stav::Pridanie(Box::new(z));
                } else {
                    self.hlasenie = Some(ch);
                }
                OdozvaDoplnkov { prikaz: None, prekresli: self.cela() }
            }
            UdalostDoplnkov::Poskodeny => {
                self.stav = Stav::Poskodeny;
                OdozvaDoplnkov { prikaz: None, prekresli: self.cela() }
            }
            UdalostDoplnkov::Kluc(k) => self.kluc(k).unwrap_or(nic),
        }
    }

    fn kluc(&mut self, k: Kluc) -> Option<OdozvaDoplnkov> {
        let s = |prikaz: Option<PrikazDoplnkov>, prekresli: Option<Obdlznik>| {
            Some(OdozvaDoplnkov { prikaz, prekresli })
        };
        match &mut self.stav {
            Stav::Pridanie(z) => match z.udalost(UdalostZadania::Kluc(k)) {
                OdozvaZadania::Nic => None,
                OdozvaZadania::Prekresli(o) => s(None, Some(o)),
                OdozvaZadania::Hotovo(t) => {
                    let t = t.trim().to_string();
                    self.stav = Stav::Pridavam(t.clone());
                    s(Some(PrikazDoplnkov::Pridaj(t)), self.cela())
                }
                OdozvaZadania::Spat => {
                    self.stav = Stav::Zoznam;
                    s(None, self.cela())
                }
            },
            Stav::Pridavam(_) => None,
            Stav::Poskodeny => match k {
                Kluc::Ok => {
                    self.stav = Stav::Zoznam;
                    self.doplnky.clear();
                    self.riadok = 0;
                    s(Some(PrikazDoplnkov::ZacatOdznova), self.cela())
                }
                Kluc::Spat => s(Some(PrikazDoplnkov::Zavriet), None),
                _ => None,
            },
            Stav::Odobrat(i, ano) => {
                let i = *i;
                match k {
                    Kluc::Vlavo | Kluc::Vpravo | Kluc::Hore | Kluc::Dole => {
                        *ano = !*ano;
                        s(None, self.cela())
                    }
                    Kluc::Ok if *ano => {
                        self.doplnky.remove(i);
                        self.stav = Stav::Zoznam;
                        self.riadok = i.min(self.doplnky.len()).max(usize::from(!self.doplnky.is_empty()));
                        self.posun();
                        s(Some(PrikazDoplnkov::Odober(i)), self.cela())
                    }
                    Kluc::Ok | Kluc::Spat => {
                        self.stav = Stav::Akcie(i, self.akcie(i).len() - 1);
                        s(None, self.cela())
                    }
                    _ => None,
                }
            }
            Stav::Akcie(i, a) => {
                let (i, a) = (*i, *a);
                let akcie = self.akcie(i);
                match k {
                    Kluc::Hore if a > 0 => {
                        self.stav = Stav::Akcie(i, a - 1);
                        s(None, self.cela())
                    }
                    Kluc::Dole if a + 1 < akcie.len() => {
                        self.stav = Stav::Akcie(i, a + 1);
                        s(None, self.cela())
                    }
                    Kluc::Spat => {
                        self.stav = Stav::Zoznam;
                        s(None, self.cela())
                    }
                    Kluc::Ok => match akcie[a] {
                        AkciaDoplnku::ZapnutVypnut => {
                            let z = !self.doplnky[i].zapnuty;
                            self.doplnky[i].zapnuty = z;
                            self.stav = Stav::Zoznam;
                            s(Some(PrikazDoplnkov::Zapni(i, z)), self.cela())
                        }
                        AkciaDoplnku::Vyssie | AkciaDoplnku::Nizsie => {
                            let j = if akcie[a] == AkciaDoplnku::Vyssie { i - 1 } else { i + 1 };
                            let d = self.doplnky.remove(i);
                            self.doplnky.insert(j, d);
                            self.riadok = j + 1;
                            self.posun();
                            // okno ostane otvorené pri presunutom doplnku (ďalší posun jedným OK)
                            let nove = self.akcie(j);
                            let na = nove.iter().position(|x| *x == akcie[a]).unwrap_or(0);
                            self.stav = Stav::Akcie(j, na);
                            s(Some(PrikazDoplnkov::Presun(i, j)), self.cela())
                        }
                        AkciaDoplnku::Obnovit => {
                            self.stav = Stav::Zoznam;
                            s(Some(PrikazDoplnkov::Obnov(i)), self.cela())
                        }
                        AkciaDoplnku::Odobrat => {
                            self.stav = Stav::Odobrat(i, false);
                            s(None, self.cela())
                        }
                    },
                    _ => None,
                }
            }
            Stav::Zoznam => {
                let n = self.doplnky.len() + 1;
                match k {
                    Kluc::Hore if self.riadok > 0 => {
                        self.riadok -= 1;
                        self.posun();
                        s(None, self.oblast_zoznamu())
                    }
                    Kluc::Dole if self.riadok + 1 < n => {
                        self.riadok += 1;
                        self.posun();
                        s(None, self.oblast_zoznamu())
                    }
                    // H41: o stranu (CH±, Page Up / Page Down – riadky na obrazovke) a prvý / posledný riadok
                    // (Home / End; prvý je Pridať doplnok) – `tv::zoznam`
                    k if crate::zoznam::je_presun(k) => {
                        match crate::zoznam::presun(k, self.riadok, n, self.riadkov_na_obrazovke()) {
                            Some(i) if i != self.riadok => {
                                self.riadok = i;
                                self.posun();
                                s(None, self.oblast_zoznamu())
                            }
                            _ => None,
                        }
                    }
                    Kluc::Ok if self.riadok == 0 => {
                        self.hlasenie = None;
                        self.stav =
                            Stav::Pridanie(Box::new(ZadanieTextu::nove(self.stupnica, POLE_ADRESY, None)));
                        s(None, self.cela())
                    }
                    Kluc::Ok | Kluc::Ponuka => {
                        if self.riadok == 0 {
                            return None;
                        }
                        self.stav = Stav::Akcie(self.riadok - 1, 0);
                        s(None, self.cela())
                    }
                    Kluc::Spat => s(Some(PrikazDoplnkov::Zavriet), None),
                    // napísané písmeno skočí na ďalší doplnok, ktorý ním začína (vlastník 6. 12., `tv::zoznam`);
                    // riadok 0 je Pridať doplnok
                    k if crate::zoznam::je_skok(k) && !self.doplnky.is_empty() => {
                        let od = self.riadok.checked_sub(1).unwrap_or(self.doplnky.len() - 1);
                        match crate::zoznam::skok(self.doplnky.iter().map(|d| d.meno.as_str()), od, k) {
                            Some(i) if i + 1 != self.riadok => {
                                self.riadok = i + 1;
                                self.posun();
                                s(None, self.oblast_zoznamu())
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                }
            }
        }
    }

    // ------------------------------------------------------------------------------------------- kreslenie

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        if let Stav::Pridanie(z) = &self.stav {
            return z.kresli(v, mierka);
        }
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let mut k = Kreslic::novy(self.stupnica.sirka_plochy, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        let (x0, x1) = (self.lavy, crate::s3::kniznica::pravy(&self.stupnica));
        let sirka = x1 - x0;
        // okno (akcie, potvrdenie, pridávam, poškodený zoznam) stojí samo – zoznam ani nadpis sa pod ním nekreslia
        let okno = !matches!(self.stav, Stav::Zoznam);
        let (hore, dole, navod) = self.zoznam_y();
        if !okno {
            k.text(
                texty::text(j, "doplnky.nadpis"),
                x0,
                st.akcia_y() + HORE * st.nadpis.velkost,
                st.nadpis,
                t.text,
            );
            if let Some(z) = navod {
                let n = texty::text(j, "doplnky.navod");
                if let Some(rez) = [st.text, st.popis].into_iter().find(|&rz| k.sirka(n, rz) <= sirka) {
                    k.text(n, x0, z, rez, t.text_druhy);
                }
            }
        }
        // zoznam: Pridať doplnok a doplnky
        let rh = self.riadok_h();
        let g = r(8.0);
        let zoznam_zamerany = self.aktivny && matches!(self.stav, Stav::Zoznam);
        let viditelne = if okno { 0 } else { self.riadkov_na_obrazovke() };
        // vpravo miesto na posuvník (náznak, že zoznam pokračuje – vlastník 5. 12.)
        let pw = r(prvky_tv::SIRKA_POSUVNIKA);
        let sirka_r = sirka - pw - r(16.0);
        for (n, i) in (self.prvy..=self.doplnky.len()).take(viditelne).enumerate() {
            let y = hore + n as f32 * (rh + g);
            let zamerany = zoznam_zamerany && i == self.riadok;
            let fill = if zamerany { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha };
            k.obdlznik(x0, y, sirka_r, rh, r(12.0), fill);
            let tx = x0 + r(24.0);
            let vpravo = x0 + sirka_r - r(24.0);
            let z1 = y + r(12.0) + HORE * st.text.velkost;
            if i == 0 {
                let z = zakladna_v_strede(y, rh, st.text);
                k.text(texty::text(j, "doplnky.pridat"), tx, z, st.text, t.text);
            } else {
                let d = &self.doplnky[i - 1];
                let druhy = if zamerany { t.text } else { t.text_druhy };
                // vpravo stav
                let stav = texty::text(j, if d.zapnuty { "doplnky.zapnuty" } else { "doplnky.vypnuty" });
                k.text_vpravo(stav, vpravo, z1, st.text, if d.zapnuty { t.text } else { druhy });
                let koniec = vpravo - k.sirka(stav, st.text) - r(32.0);
                let meno = skrat(&k, &d.meno, koniec - tx, st.text);
                k.text(&meno, tx, z1, st.text, t.text);
                // druhý riadok: verzia · označenie · upozornenia
                let z2 = z1 - DOLE * st.text.velkost + HORE * st.popis.velkost + r(4.0);
                let mut casti =
                    vec![texty::text_s(j, "doplnky.verzia", &[("v", &d.verzia)]), d.oznacenie.clone()];
                if !d.zabezpeceny {
                    casti.push(texty::text(j, "doplnky.nezabezpeceny").to_string());
                }
                if d.p2p {
                    casti.push(texty::text(j, "doplnky.p2p").to_string());
                }
                if d.dospely {
                    casti.push(texty::text(j, "doplnky.dospely").to_string());
                }
                let riadok = skrat(&k, &casti.join(" · "), vpravo - tx, st.popis);
                k.text(&riadok, tx, z2, st.popis, druhy);
            }
            if zamerany {
                prvky_tv::zameranie(&mut k, t, x0, y, sirka_r, rh, r(12.0));
            }
        }
        if !okno {
            prvky_tv::posuvnik(
                &mut k,
                t,
                x1 - pw,
                hore,
                pw,
                viditelne as f32 * (rh + g) - g,
                self.prvy as f32,
                viditelne as f32,
                (self.doplnky.len() + 1) as f32,
            );
        }
        if self.doplnky.is_empty() && !okno {
            let y = hore + rh + g + HORE * st.text.velkost + r(8.0);
            if y < dole {
                k.text(texty::text(j, "doplnky.ziadne"), x0, y, st.text, t.text_druhy);
            }
        }
        // hlásenie (chyba) dole
        if let Some(ch) = self.hlasenie.filter(|_| !okno) {
            let h = skrat(&k, texty::text(j, ch.kluc()), sirka, st.text);
            k.text(&h, x0, H - st.akcia_y() + DOLE * st.text.velkost, st.text, t.chyba);
        }
        // okná
        match &self.stav {
            Stav::Akcie(i, a) => self.kresli_akcie(&mut k, v, *i, *a),
            Stav::Odobrat(i, ano) => self.kresli_odobrat(&mut k, v, *i, *ano),
            Stav::Pridavam(_) => self.kresli_okno(&mut k, v, texty::text(j, "doplnky.pridavam"), &[]),
            Stav::Poskodeny => {
                let tl = [texty::text(j, "doplnky.odznova")];
                self.kresli_okno(&mut k, v, texty::text(j, "doplnky.poskodeny"), &tl)
            }
            _ => {}
        }
        k
    }

    /// Zameranie je v obsahu. Hostiteľ dá `false`, keď je zamerané ľavé menu – obsah sa potom kreslí bez rámika
    /// a akcentovej plochy zamerania (na obrazovke je len jedno zameranie, v menu – žiadosť A 7. 12., H53). Vracia,
    /// či sa stav zmenil (vtedy prekresliť celý obsah).
    pub fn nastav_aktivny(&mut self, aktivny: bool) -> bool {
        self.verzia = crate::domov::nova_verzia();
        let zmena = self.aktivny != aktivny;
        self.aktivny = aktivny;
        zmena
    }

    /// Ľavý okraj obsahu – za ľavým menu (`LaveMenu::sirka`); predvolene okraj bezpečnej plochy.
    pub fn nastav_lavy_okraj(&mut self, x: f32) {
        // rovnaký okraj: obraz aj verzia ostanú (hostiteľ ho volá po každej zmene obrazovky – F 7490904498)
        let x = x.max(self.stupnica.okraj_x());
        if x == self.lavy {
            return;
        }
        self.verzia = crate::domov::nova_verzia();
        self.lavy = x;
    }

    /// Okno v strede: text (najviac 3 riadky) a tlačidlá pod sebou (prvé zamerané, `zamerane` = index).
    fn okno(&self, k: &Kreslic, text: &str, tlacidiel: usize) -> (Obdlznik, Vec<String>, f32, f32) {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let w = r(900.0).min(self.stupnica.sirka_plochy - 2.0 * st.okraj_x());
        let p = r(40.0).min(56.0);
        let riadky = prvky_tv::zalom(k, text, w - 2.0 * p, st.text);
        let th = st.text.velkost + r(36.0);
        let g = r(12.0);
        let text_h = riadky.len().min(3) as f32 * rozstup_riadkov(st.text);
        let h =
            (p + text_h + if tlacidiel > 0 { r(16.0) + tlacidiel as f32 * (th + g) - g } else { 0.0 } + p)
                .min(H - 2.0 * st.akcia_y());
        (
            Obdlznik::novy((self.stupnica.sirka_plochy - w) / 2.0, ((H - h) / 2.0).max(st.akcia_y()), w, h),
            riadky,
            th,
            g,
        )
    }

    fn kresli_okno(&self, k: &mut Kreslic, v: &Vzhlad, text: &str, tlacidla: &[&str]) {
        self.kresli_okno_so_zameranim(k, v, text, tlacidla, 0);
    }

    fn kresli_okno_so_zameranim(
        &self,
        k: &mut Kreslic,
        v: &Vzhlad,
        text: &str,
        tlacidla: &[&str],
        zamerane: usize,
    ) {
        let (t, st) = (v.tema, &self.stupnica);
        let r = |b: f32| st.rozmer(b);
        let (o, mut riadky, th, g) = self.okno(k, text, tlacidla.len());
        prvky_tv::panel(k, t, o.x, o.y, o.w, o.h, None, st.text);
        let p = r(40.0).min(56.0);
        let mut y = o.y + p + HORE * st.text.velkost;
        if riadky.len() > 3 {
            riadky.truncate(3);
            riadky[2] = skrat(k, &format!("{}…", riadky[2]), o.w - 2.0 * p, st.text);
        }
        for riadok in &riadky {
            k.text(riadok, o.x + p, y, st.text, t.text);
            y += rozstup_riadkov(st.text);
        }
        let mut ty = o.y + o.h - p - tlacidla.len() as f32 * (th + g) + g;
        for (i, tl) in tlacidla.iter().enumerate() {
            let zam = i == zamerane;
            let fill = if zam { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
            let (bx, bw) = (o.x + p, o.w - 2.0 * p);
            k.obdlznik(bx, ty, bw, th, r(12.0), fill);
            let txt = skrat(k, tl, bw - r(32.0), st.text);
            k.text_v_strede(&txt, bx, bw, zakladna_v_strede(ty, th, st.text), st.text, t.text);
            if zam {
                prvky_tv::zameranie(k, t, bx, ty, bw, th, r(12.0));
            }
            ty += th + g;
        }
    }

    fn kresli_akcie(&self, k: &mut Kreslic, v: &Vzhlad, i: usize, a: usize) {
        let j = v.jazyk;
        let d = &self.doplnky[i];
        let popisy: Vec<&str> = self
            .akcie(i)
            .iter()
            .map(|x| match x {
                AkciaDoplnku::ZapnutVypnut => {
                    texty::text(j, if d.zapnuty { "doplnky.akcia.vypnut" } else { "doplnky.akcia.zapnut" })
                }
                AkciaDoplnku::Vyssie => texty::text(j, "doplnky.akcia.vyssie"),
                AkciaDoplnku::Nizsie => texty::text(j, "doplnky.akcia.nizsie"),
                AkciaDoplnku::Obnovit => texty::text(j, "doplnky.akcia.obnovit"),
                AkciaDoplnku::Odobrat => texty::text(j, "doplnky.akcia.odobrat"),
            })
            .collect();
        self.kresli_okno_so_zameranim(k, v, &d.meno, &popisy, a);
    }

    fn kresli_odobrat(&self, k: &mut Kreslic, v: &Vzhlad, i: usize, ano: bool) {
        let j = v.jazyk;
        let otazka = texty::text_s(j, "doplnky.odobrat_otazka", &[("meno", &self.doplnky[i].meno)]);
        let tl = [texty::text(j, "doplnky.akcia.zrusit"), texty::text(j, "doplnky.akcia.odobrat")];
        self.kresli_okno_so_zameranim(k, v, &otazka, &tl, usize::from(ano));
    }
}

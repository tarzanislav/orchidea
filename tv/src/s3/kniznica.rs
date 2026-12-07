//! Knižnica a hľadanie servera S3 (`GET /items`): záložky **Filmy · Seriály · Hľadať**, triedenie (podľa názvu,
//! pridané, rok, hodnotenie) a **mriežka plagátov** 2 : 3. Ďalšie strany sa pýtajú cez kurzor servera, keď sa
//! zameranie blíži ku koncu načítaných; odpoveď na starú žiadosť (iná záložka, iné hľadanie) sa zahodí.
//!
//! **Hľadanie:** pole a klávesnica na obrazovke vľavo, výsledky vpravo; znaky aj z USB klávesnice a ovládača ako
//! v SMS (`Kluc::Znak`, prevod robí KLÍČ). Žiadosť sa pripraví po každej zmene textu – hostiteľ ju pošle, keď sa
//! písanie na chvíľu zastaví (napr. 0,6 s), a tak sa server nezaťaží pri každom písmene.
//!
//! Pohyb ovládačom: šípky v mriežke (obrazovka sa posúva po radoch), hore z prvého radu na záložky; OK na karte
//! otvorí detail ([`AkciaS3::Otvor`]); Späť z mriežky na záložky, zo záložiek zavrie knižnicu.
//!
//! **Chladný systém:** bez časovača; prekreslí sa len zmenená oblasť (zameranie – stará a nová karta, záložky –
//! pás záložiek); obrázky len viditeľné a najbližší rad, každý raz.

use super::detail::skrat;
use super::domov::{nazov_a_podnazov, stitky};
use super::plagat::{Plagat, karta_na_body, rozmaz};
use super::{AkciaS3, ZiadostObrazka};
use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::texty;
use crate::udalosti::Kluc;
use lyra_s3::typy::{DruhPolozky, StranaPoloziek, SuhrnPolozky};
use lyra_s3::ziadosti::FilterPoloziek;
use orchidea_pismo::{DOLE, Platno, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{Rez, StupnicaTv, TV_OKRAJ_X, TV_OKRAJ_Y};
use orchidea_vzhlad::prvky_tv::{self, KartaPlagatu, PozadieDomova};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Položiek na jednu stranu servera.
pub const NA_STRANU: u32 = 60;
/// Najdlhší hľadaný text (znakov).
pub const NAJDLHSIE_HLADANIE: usize = 60;

/// Záložka knižnice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zalozka {
    Filmy,
    Serialy,
    Hladat,
}

/// Triedenie mriežky (pri hľadaní rozhoduje server).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Triedenie {
    Nazov,
    Pridane,
    Rok,
    Hodnotenie,
}

impl Triedenie {
    fn dalsie(self) -> Triedenie {
        match self {
            Triedenie::Nazov => Triedenie::Pridane,
            Triedenie::Pridane => Triedenie::Rok,
            Triedenie::Rok => Triedenie::Hodnotenie,
            Triedenie::Hodnotenie => Triedenie::Nazov,
        }
    }

    /// `sort` a `order` pre server.
    fn parametre(self) -> (&'static str, &'static str) {
        match self {
            Triedenie::Nazov => ("title", "asc"),
            Triedenie::Pridane => ("added", "desc"),
            Triedenie::Rok => ("year", "desc"),
            Triedenie::Hodnotenie => ("rating", "desc"),
        }
    }

    fn kluc(self) -> &'static str {
        match self {
            Triedenie::Nazov => "s3.kniznica.podla_nazvu",
            Triedenie::Pridane => "s3.kniznica.pridane",
            Triedenie::Rok => "s3.kniznica.podla_roku",
            Triedenie::Hodnotenie => "s3.kniznica.podla_hodnotenia",
        }
    }
}

/// Časť obrazovky so zameraním.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZonaKniznice {
    /// záložky a triedenie (index prvku)
    Hlavicka(usize),
    /// kláves (rad, stĺpec)
    Klavesnica(usize, usize),
    /// karta (index položky)
    Mriezka(usize),
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostKniznice {
    /// odpoveď servera na žiadosť z [`KniznicaS3::potrebna_strana`]
    Strana(Box<FilterPoloziek>, Box<StranaPoloziek>),
    /// žiadosť zlyhala
    Chyba(Box<FilterPoloziek>),
    /// stiahnutý a dekódovaný obrázok položky `id`
    Obrazok(String, Plagat),
    Kluc(Kluc),
    /// myš (KLÍČ, H39): kurzor nad kartou = zameranie, klik = otvoriť, koliesko = posun po radoch
    Mys(crate::udalosti::Mys),
}

/// Kláves klávesnice hľadania.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Klavesa {
    Znak(char),
    Medzera,
    Zmaz,
}

/// Rady klávesnice: písmená a číslice po šiestich, dole Medzera a Zmazať (každý cez tri stĺpce).
const RADY_ZNAKOV: [&str; 6] = ["abcdef", "ghijkl", "mnopqr", "stuvwx", "yz1234", "567890"];
const STLPCOV_KLAVESNICE: usize = 6;

fn klavesa(rad: usize, s: usize) -> Option<Klavesa> {
    match RADY_ZNAKOV.get(rad) {
        Some(r) => r.chars().nth(s).map(Klavesa::Znak),
        None if rad == RADY_ZNAKOV.len() => Some(if s < 3 { Klavesa::Medzera } else { Klavesa::Zmaz }),
        None => None,
    }
}

/// Rozloženie obrazovky (body).
#[derive(Debug, Clone, PartialEq)]
struct Rozlozenie {
    /// pás záložiek: horný okraj a výška tlačidiel
    hlavicka_y: f32,
    hlavicka_h: f32,
    /// pole hľadania a kláves (len pri hľadaní)
    pole: Obdlznik,
    klaves: (f32, f32),
    /// medzera medzi klávesmi a odstup klávesnice od poľa
    klaves_mg: f32,
    klaves_odstup: f32,
    /// oblasť mriežky na obrazovke
    mriezka: Obdlznik,
    stlpcov: usize,
    karta_w: f32,
    karta_h: f32,
    /// výška radu s textami pod kartou a medzerou
    rad_h: f32,
}

/// Knižnica servera S3.
#[derive(Debug, Clone)]
pub struct KniznicaS3 {
    /// H62: verzia obrazu – nová pri každej zmene, ktorá môže zmeniť obraz ([`KniznicaS3::verzia_obrazu`])
    verzia: u64,
    stupnica: StupnicaTv,
    zalozka: Zalozka,
    /// ľavý okraj obsahu (za ľavým menu – `nastav_lavy_okraj`)
    lavy: f32,
    /// zameranie v obsahu (nie v ľavom menu) – [`Self::nastav_aktivny`]
    aktivny: bool,
    /// H57: časti poslednej oblasti `Prekresli` (prázdne = celá oblasť) – [`KniznicaS3::casti_prekreslenia`]
    casti: Vec<Obdlznik>,
    triedenie: Triedenie,
    hladaj: String,
    polozky: Vec<SuhrnPolozky>,
    kurzor: Option<String>,
    koniec: bool,
    chyba: bool,
    /// žiadosť, na ktorú sa čaká (hostiteľ ju už dostal)
    caka: Option<FilterPoloziek>,
    /// žiadosť pripravená pre hostiteľa
    pripravena: Option<FilterPoloziek>,
    zona: ZonaKniznice,
    /// prvý rad mriežky na obrazovke
    prvy_rad: usize,
    /// plagáty; pri kreslení sa pripravia na presný rozmer karty (`na_rozmer`) a pôvodný sa nahradí
    obrazky: RefCell<BTreeMap<String, Plagat>>,
    ziadane: BTreeSet<String>,
    roz: Rozlozenie,
    /// tituly zoznamu (id, meno) – v hlavičke meno namiesto záložiek, bez triedenia a hľadania (Moje zoznamy)
    zoznam: Option<(String, String)>,
}

/// Mriežka plagátov 2 : 3 v obdĺžniku `mriezka` (knižnica S3 aj knižnica VOD IPTV): stĺpce, šírka a výška karty
/// a výška radu s textami. Karta okolo r(130); keď sa nezmestia dva celé rady, o stĺpec viac (najviac o štyri, karta
/// nie užšia ako šesť až sedem znakov), inak aspoň jeden celý rad.
pub(crate) fn mriezka_plagatov(st: &StupnicaTv, mriezka: Obdlznik) -> (usize, f32, f32, f32) {
    let r = |b: f32| st.rozmer(b);
    let g = medzera(st);
    let rozmery = |stlpcov: usize| {
        let karta_w = ((mriezka.w - (stlpcov - 1) as f32 * g) / stlpcov as f32).floor();
        let karta_h = (karta_w * 1.5).floor();
        // miesto pre zväčšenie a rámik pri zameraní, texty pod kartou (názov v jednom riadku a rok)
        let pod = 28.0 + karta_h * 0.03 + 1.35 * st.popis.velkost + prvky_tv::rozstup_riadkov(st.popis) + 4.0;
        (karta_w, karta_h, karta_h * 1.025 + 12.0 + pod + r(16.0))
    };
    let zaklad = (((mriezka.w + g) / (r(KARTA_PLAGATU) + g)).floor() as usize).max(2);
    // karta aspoň na šesť až sedem znakov názvu
    let siroka = |n: usize| rozmery(n).0 >= 4.5 * st.popis.velkost;
    let stlpcov = (zaklad..=zaklad + 4)
        .find(|&n| siroka(n) && rozmery(n).2 * 2.0 <= mriezka.h)
        .or_else(|| (zaklad..=zaklad + 4).find(|&n| siroka(n) && rozmery(n).2 <= mriezka.h))
        .or_else(|| (zaklad..=zaklad + 8).find(|&n| rozmery(n).2 <= mriezka.h))
        .unwrap_or(zaklad + 8);
    let (karta_w, karta_h, rad_h) = rozmery(stlpcov);
    (stlpcov, karta_w, karta_h, rad_h)
}

/// Hlavička knižnice (záložky, triedenie): `(y, výška)` – spoločné pre rozloženie a [`sirka_karty_kniznice`].
fn hlavicka(st: &StupnicaTv) -> (f32, f32) {
    let r = |b: f32| st.rozmer(b);
    (TV_OKRAJ_Y, r(64.0).max(st.text.velkost * (1.0 - 2.0 * DOLE) + r(16.0)))
}

/// Mriežka plagátov knižnice bez klávesnice (Filmy, Seriály, tituly Mojich zoznamov) od ľavého okraja `x0`
/// a hornej hrany `hore`; vpravo miesto na posuvník (náznak, že zoznam pokračuje – vlastník 5. 12.).
fn obdlznik_mriezky(st: &StupnicaTv, x0: f32, hore: f32) -> Obdlznik {
    let dole = H - TV_OKRAJ_Y;
    Obdlznik::novy(x0, hore, W - TV_OKRAJ_X - x0 - st.rozmer(prvky_tv::SIRKA_POSUVNIKA + 16.0), dole - hore)
}

/// H60 (A 7484329507): šírka karty plagátu knižnice (Filmy, Seriály, Moje zoznamy) pri ľavom okraji `lavy` (za
/// menu). Domov S3 má karty plagátov v tejto šírke – ten istý titul na domove, v knižnici aj v Mojich zoznamoch
/// má plagát v jednej šírke: pamäť plagátov hostiteľa ho má presne (bez zmenšenia či zväčšenia) a kreslí sa 1 : 1.
pub(crate) fn sirka_karty_kniznice(st: &StupnicaTv, lavy: f32) -> f32 {
    let (y, h) = hlavicka(st);
    mriezka_plagatov(st, obdlznik_mriezky(st, lavy, y + h + st.rozmer(32.0))).1
}

pub(crate) fn medzera(st: &StupnicaTv) -> f32 {
    st.rozmer(18.0)
}

/// Základná šírka plagátu v mriežke (bodov × mierka) – kompaktná podľa zásady vlastníka 6. 12. 16:46
/// (predtým 200); väčšie písmo zväčší všetko.
const KARTA_PLAGATU: f32 = 130.0;

impl KniznicaS3 {
    /// H62 (A 7488953200): verzia obrazu – mení sa pri každej udalosti a nastavení, ktoré môžu zmeniť obraz.
    /// Hostiteľ si pri odchode do zásobníka uloží obraz s verziou; pri návrate s rovnakou verziou ho len prenesie.
    pub fn verzia_obrazu(&self) -> u64 {
        self.verzia
    }

    /// Knižnica na záložke `zalozka` (Filmy alebo Seriály z Domova TV, Hľadať z tlačidla hľadania).
    pub fn nova(st: StupnicaTv, zalozka: Zalozka) -> KniznicaS3 {
        let mut k = KniznicaS3 {
            verzia: crate::domov::nova_verzia(),
            stupnica: st,
            zalozka,
            lavy: TV_OKRAJ_X,
            aktivny: true,
            casti: Vec::new(),
            triedenie: Triedenie::Nazov,
            hladaj: String::new(),
            polozky: Vec::new(),
            kurzor: None,
            koniec: false,
            chyba: false,
            caka: None,
            pripravena: None,
            zona: ZonaKniznice::Hlavicka(0),
            prvy_rad: 0,
            obrazky: RefCell::new(BTreeMap::new()),
            ziadane: BTreeSet::new(),
            roz: Rozlozenie {
                hlavicka_y: 0.0,
                hlavicka_h: 0.0,
                pole: Obdlznik::novy(0.0, 0.0, 0.0, 0.0),
                klaves: (0.0, 0.0),
                klaves_mg: 0.0,
                klaves_odstup: 0.0,
                mriezka: Obdlznik::novy(0.0, 0.0, 0.0, 0.0),
                stlpcov: 1,
                karta_w: 0.0,
                karta_h: 0.0,
                rad_h: 0.0,
            },
            zoznam: None,
        };
        k.zona = if zalozka == Zalozka::Hladat {
            ZonaKniznice::Klavesnica(0, 0)
        } else {
            ZonaKniznice::Hlavicka(k.prvky_hlavicky().iter().position(|p| *p == Some(zalozka)).unwrap_or(0))
        };
        k.rozloz();
        k.nova_ziadost();
        k
    }

    /// Knižnica `zalozka` s triedením `triedenie` už pri prvej žiadosti (Zobraziť všetko pri „Novo pridané“ –
    /// F 7456956623).
    pub fn s_triedenim(st: StupnicaTv, zalozka: Zalozka, triedenie: Triedenie) -> KniznicaS3 {
        let mut k = KniznicaS3::nova(st, zalozka);
        if k.triedenie != triedenie {
            k.triedenie = triedenie;
            k.nova_ziadost();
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
        let x = x.max(TV_OKRAJ_X);
        if x == self.lavy {
            return;
        }
        self.verzia = crate::domov::nova_verzia();
        self.lavy = x;
        self.rozloz();
        if let ZonaKniznice::Mriezka(i) = self.zona {
            self.zameraj_kartu(i);
        }
    }

    /// Triedenie (vpravo v hlavičke).
    pub fn triedenie(&self) -> Triedenie {
        self.triedenie
    }

    /// **Tituly zoznamu** (Moje zoznamy – A 7455961189): mriežka plagátov ako knižnica, v hlavičke meno zoznamu,
    /// bez záložiek, triedenia a hľadania. Žiadosť z [`KniznicaS3::potrebna_strana`] je tu len žetón strany
    /// (kurzor, limit) – hostiteľ pýta položky zoznamu [`KniznicaS3::zoznam`] a odpoveď pošle s tým istým žetónom.
    pub fn zoznamu(st: StupnicaTv, id: &str, meno: &str) -> KniznicaS3 {
        let mut k = KniznicaS3::nova(st, Zalozka::Filmy);
        let meno: String = meno.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        k.zoznam = Some((id.to_string(), meno.split_whitespace().collect::<Vec<_>>().join(" ")));
        k.zona = ZonaKniznice::Hlavicka(0);
        k.nova_ziadost();
        k
    }

    /// Identifikátor zoznamu (len pri titulov zoznamu).
    pub fn zoznam(&self) -> Option<&str> {
        self.zoznam.as_ref().map(|z| z.0.as_str())
    }

    /// Mriežka plagátov: (stĺpcov, celých radov na obrazovke) – skúšky hustoty.
    pub fn rozmer_mriezky(&self) -> (usize, usize) {
        let ro = &self.roz;
        let medzi = ro.rad_h - ro.karta_h;
        (ro.stlpcov, (((ro.mriezka.h + medzi * 0.5) / ro.rad_h).floor() as usize).max(1))
    }

    pub fn zalozka(&self) -> Zalozka {
        self.zalozka
    }

    pub fn zameranie(&self) -> ZonaKniznice {
        self.zona
    }

    pub fn hladany_text(&self) -> &str {
        &self.hladaj
    }

    /// Počet načítaných položiek.
    pub fn pocet(&self) -> usize {
        self.polozky.len()
    }

    /// Prvky hlavičky: záložky (`Some`) a triedenie (`None`, nie pri hľadaní).
    fn prvky_hlavicky(&self) -> Vec<Option<Zalozka>> {
        if self.zoznam.is_some() {
            return Vec::new();
        }
        let mut v = vec![Some(Zalozka::Filmy), Some(Zalozka::Serialy), Some(Zalozka::Hladat)];
        if self.zalozka != Zalozka::Hladat {
            v.push(None);
        }
        v
    }

    fn rozloz(&mut self) {
        let st = self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let (hlavicka_y, hlavicka_h) = hlavicka(&st);
        let mut hore = hlavicka_y + hlavicka_h + r(32.0);
        let dole = H - TV_OKRAJ_Y;
        let (pole, klaves, klaves_mg, klaves_odstup, x0) = if self.zalozka == Zalozka::Hladat {
            let pole_h = r(72.0).max(st.text.velkost * (1.0 - 2.0 * DOLE) + r(24.0));
            let rady = RADY_ZNAKOV.len() + 1;
            // kláves: štvorec r(64), pri veľkom písme menší, ale aspoň na popis s dolným ťahom; keď sa ani tak
            // nezmestí, užšie medzery
            let najmenej = st.popis.velkost * (1.0 - 2.0 * DOLE) + r(8.0);
            let mut vysledok = None;
            for (g_hore, g_pole, mg) in [(r(32.0), r(24.0), r(8.0)), (r(16.0), r(12.0), r(4.0))] {
                let h0 = hlavicka_y + hlavicka_h + g_hore;
                let najviac_h = (dole - (h0 + pole_h + g_pole) - (rady - 1) as f32 * mg) / rady as f32;
                vysledok = Some((h0, g_pole, mg, r(64.0).min(najviac_h).max(najmenej)));
                if najviac_h >= najmenej {
                    break;
                }
            }
            let (h0, g_pole, mg, kh) = vysledok.expect("aspoň jedna možnosť");
            hore = h0;
            let kw = r(64.0).max(kh);
            let w = STLPCOV_KLAVESNICE as f32 * kw + (STLPCOV_KLAVESNICE - 1) as f32 * mg;
            let pole = Obdlznik::novy(self.lavy, hore, w, pole_h);
            (pole, (kw, kh), mg, g_pole, self.lavy + w + r(48.0))
        } else {
            (Obdlznik::novy(0.0, 0.0, 0.0, 0.0), (0.0, 0.0), 0.0, 0.0, self.lavy)
        };
        let mriezka = obdlznik_mriezky(&st, x0, hore);
        let (stlpcov, karta_w, karta_h, rad_h) = mriezka_plagatov(&st, mriezka);
        self.roz = Rozlozenie {
            hlavicka_y,
            hlavicka_h,
            pole,
            klaves,
            klaves_mg,
            klaves_odstup,
            mriezka,
            stlpcov,
            karta_w,
            karta_h,
            rad_h,
        };
    }

    /// Mriežka so zväčšením a rámikom zameranej karty, naznačeným radom až po spodok obrazovky a posuvníkom.
    fn oblast_mriezky(&self) -> Obdlznik {
        let m = self.roz.mriezka;
        let d = 24.0;
        Obdlznik::novy(m.x - d, m.y - d, W - TV_OKRAJ_X - m.x + 2.0 * d, H - (m.y - d))
    }

    /// Radov celých na obrazovke.
    fn radov_na_obrazovke(&self) -> usize {
        ((self.roz.mriezka.h / self.roz.rad_h).floor() as usize).max(1)
    }

    /// Karta položky `i` na obrazovke (bez zväčšenia).
    fn karta(&self, i: usize) -> Obdlznik {
        let ro = &self.roz;
        let (rad, s) = (i / ro.stlpcov, i % ro.stlpcov);
        let g = medzera(&self.stupnica);
        let y = ro.mriezka.y + (rad as f32 - self.prvy_rad as f32) * ro.rad_h + ro.karta_h * 0.025 + 12.0;
        Obdlznik::novy(ro.mriezka.x + s as f32 * (ro.karta_w + g), y, ro.karta_w, ro.karta_h)
    }

    /// Rozsah karty s rámikom, zväčšením a textami.
    fn rozsah_karty(&self, i: usize) -> Obdlznik {
        let o = self.karta(i);
        let d = 56.0;
        Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, self.roz.rad_h + 2.0 * d)
    }

    /// Kláves (rad, stĺpec) na obrazovke.
    pub fn klaves(&self, rad: usize, s: usize) -> Option<Obdlznik> {
        let k = klavesa(rad, s)?;
        let ro = &self.roz;
        let (kw, kh) = ro.klaves;
        let mg = ro.klaves_mg;
        let y = ro.pole.y + ro.pole.h + ro.klaves_odstup + rad as f32 * (kh + mg);
        Some(match k {
            Klavesa::Znak(_) => Obdlznik::novy(ro.pole.x + s as f32 * (kw + mg), y, kw, kh),
            _ => {
                let w = 3.0 * kw + 2.0 * mg;
                let x = ro.pole.x + if s < 3 { 0.0 } else { w + mg };
                Obdlznik::novy(x, y, w, kh)
            }
        })
    }

    fn pas_hlavicky(&self) -> Obdlznik {
        Obdlznik::novy(0.0, self.roz.hlavicka_y - 16.0, W, self.roz.hlavicka_h + 32.0)
    }

    fn oblast_klavesnice(&self) -> Obdlznik {
        let ro = &self.roz;
        Obdlznik::novy(
            ro.pole.x - 16.0,
            ro.pole.y - 16.0,
            ro.pole.w + 32.0,
            ro.mriezka.y + ro.mriezka.h - ro.pole.y + 32.0,
        )
    }

    fn cela() -> AkciaS3 {
        AkciaS3::Prekresli(Obdlznik::novy(0.0, 0.0, W, H))
    }

    // ----------------------------------------------------------------------------------- údaje zo servera

    fn filter(&self, kurzor: Option<String>) -> FilterPoloziek {
        let mut f = FilterPoloziek { limit: Some(NA_STRANU), kurzor, ..Default::default() };
        if self.zoznam.is_some() {
            // žetón strany zoznamu – položky vyberá hostiteľ podľa `zoznam()`
            return f;
        }
        match self.zalozka {
            Zalozka::Hladat => f.hladaj = Some(self.hladaj.trim().to_string()),
            z => {
                f.druh = Some(
                    if z == Zalozka::Filmy { DruhPolozky::Film } else { DruhPolozky::Serial }.text().into(),
                );
                let (sort, order) = self.triedenie.parametre();
                f.triedenie = Some(sort.into());
                f.poradie = Some(order.into());
            }
        }
        f
    }

    /// Zahodí položky a pripraví prvú stranu (pri hľadaní len s neprázdnym textom).
    fn nova_ziadost(&mut self) {
        self.polozky.clear();
        self.kurzor = None;
        self.koniec = false;
        self.chyba = false;
        self.caka = None;
        self.prvy_rad = 0;
        self.ziadane.clear();
        self.obrazky.borrow_mut().clear();
        self.pripravena = if self.zalozka == Zalozka::Hladat && self.hladaj.trim().is_empty() {
            None
        } else {
            Some(self.filter(None))
        };
        if self.pripravena.is_none() {
            self.koniec = true;
        }
    }

    /// Žiadosť pre server (`Klient::polozky`), ak treba prvú alebo ďalšiu stranu; každá sa vráti raz. Pri hľadaní
    /// ju hostiteľ pošle, keď sa písanie na chvíľu zastaví (staršiu nahradí novšia).
    pub fn potrebna_strana(&mut self) -> Option<FilterPoloziek> {
        self.verzia = crate::domov::nova_verzia();
        if self.pripravena.is_none() && self.caka.is_none() && !self.koniec && !self.chyba {
            // ďalšia strana, keď je zameranie v posledných dvoch radoch načítaných
            let posledny = self.polozky.len().saturating_sub(1) / self.roz.stlpcov;
            let rad = match self.zona {
                ZonaKniznice::Mriezka(i) => i / self.roz.stlpcov,
                _ => self.prvy_rad,
            };
            let vidno = self.prvy_rad + self.radov_na_obrazovke();
            if (rad + 2 >= posledny || vidno > posledny) && self.kurzor.is_some() {
                self.pripravena = Some(self.filter(self.kurzor.clone()));
            }
        }
        let f = self.pripravena.take()?;
        self.caka = Some(f.clone());
        Some(f)
    }

    /// Obrázky, ktoré ešte chýbajú: karty na obrazovke a rad pod nimi; každý sa pýta raz. `sirka` je v bodoch.
    pub fn potrebne_obrazky(&mut self) -> Vec<ZiadostObrazka> {
        self.verzia = crate::domov::nova_verzia();
        let n = self.roz.stlpcov;
        let od = self.prvy_rad * n;
        let po = ((self.prvy_rad + self.radov_na_obrazovke() + 1) * n).min(self.polozky.len());
        let mut v = Vec::new();
        for p in self.polozky.get(od..po).unwrap_or(&[]) {
            if self.obrazky.borrow().contains_key(&p.id) || self.ziadane.contains(&p.id) {
                continue;
            }
            if let Some(odkaz) = p.obrazky.plagat.clone() {
                v.push(ZiadostObrazka { id: p.id.clone(), odkaz, sirka: self.roz.karta_w.ceil() as u32 });
            }
        }
        for z in &v {
            self.ziadane.insert(z.id.clone());
        }
        v
    }

    /// H42 (A): zabudne, ktoré obrázky si už vypýtala – ďalšie `potrebne_*` vráti **všetky** chýbajúce viditeľné
    /// (a najbližšie) v poradí obrazovky; hostiteľ (služba plagátov KLÍČA) tak dostane celý zoznam s prioritou
    /// a zruší, čo už nie je potrebné. Obrázky, ktoré už má, ostanú.
    pub fn zabudni_ziadosti(&mut self) {
        self.verzia = crate::domov::nova_verzia();
        self.ziadane.clear();
    }

    /// H58 (A): obrázky na **predčítanie** (nižšia priorita, len do pamäte hostiteľa) – ďalšia obrazovka radov
    /// pod tými z [`Self::potrebne_obrazky`], potom rad nad obrazovkou; H65 (A 7491027490 – ďalšie hostiteľ berie
    /// len z karty do RAM): potom druhá obrazovka pod a druhý rad nad. Bez tých, čo už sú alebo sú vypýtané.
    pub fn predcitanie_obrazkov(&self) -> Vec<ZiadostObrazka> {
        let (n, radov, p) = (self.roz.stlpcov, self.radov_na_obrazovke(), self.prvy_rad);
        let dalej = (p + radov + 1) * n..(p + 2 * radov + 1) * n;
        let nad = p.saturating_sub(1) * n..p * n;
        let dalej2 = (p + 2 * radov + 1) * n..(p + 3 * radov + 1) * n;
        let nad2 = p.saturating_sub(2) * n..p.saturating_sub(1) * n;
        let obrazky = self.obrazky.borrow();
        dalej
            .chain(nad)
            .chain(dalej2)
            .chain(nad2)
            .filter_map(|i| self.polozky.get(i))
            .filter(|p| !obrazky.contains_key(&p.id) && !self.ziadane.contains(&p.id))
            .filter_map(|p| {
                let odkaz = p.obrazky.plagat.clone()?;
                Some(ZiadostObrazka { id: p.id.clone(), odkaz, sirka: self.roz.karta_w.ceil() as u32 })
            })
            .collect()
    }

    /// Karty na obrazovke (id a obdĺžnik) – pre skúšky a hostiteľa.
    pub fn karty_na_obrazovke(&self) -> Vec<(String, Obdlznik)> {
        let n = self.roz.stlpcov;
        let od = self.prvy_rad * n;
        let po = ((self.prvy_rad + self.radov_na_obrazovke()) * n).min(self.polozky.len());
        (od..po).map(|i| (self.polozky[i].id.clone(), self.karta(i))).collect()
    }

    // ------------------------------------------------------------------------------------------ udalosti

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostKniznice) -> AkciaS3 {
        self.verzia = crate::domov::nova_verzia();
        self.casti.clear();
        match u {
            UdalostKniznice::Strana(f, s) => {
                if self.caka.as_ref() != Some(&*f) {
                    return AkciaS3::Nic; // stará žiadosť
                }
                self.caka = None;
                let prva = f.kurzor.is_none();
                if prva {
                    self.polozky.clear();
                }
                let znamych: BTreeSet<String> = self.polozky.iter().map(|p| p.id.clone()).collect();
                self.polozky.extend(s.polozky.into_iter().filter(|p| !znamych.contains(&p.id)));
                self.koniec = s.dalsi_kurzor.is_none();
                self.kurzor = s.dalsi_kurzor;
                // tituly zoznamu nemajú hlavičku na zameranie – zameranie na prvú kartu
                if self.zoznam.is_some()
                    && matches!(self.zona, ZonaKniznice::Hlavicka(_))
                    && !self.polozky.is_empty()
                {
                    self.zameraj_kartu(0);
                }
                if prva { Self::cela() } else { AkciaS3::Prekresli(self.roz.mriezka) }
            }
            UdalostKniznice::Chyba(f) => {
                if self.caka.as_ref() != Some(&*f) {
                    return AkciaS3::Nic;
                }
                self.caka = None;
                self.chyba = true;
                AkciaS3::Prekresli(self.roz.mriezka)
            }
            UdalostKniznice::Obrazok(id, p) => {
                let Some(i) = self.polozky.iter().position(|x| x.id == id) else { return AkciaS3::Nic };
                let p = if self.polozky[i].zamknute { rozmaz(&p) } else { p };
                self.obrazky.borrow_mut().insert(id, p);
                let n = self.roz.stlpcov;
                // H72 (A; vlastník 7. 12.: „v poslednom riadku sa nenačítali, až keď som stlačil tlačidlo“): aj
                // naznačený rad pod celými – kreslí sa (`kresli_s_do`, `vidno + 1` radov) a jeho plagáty sa pýtajú
                // (`potrebne_obrazky`); bez prekreslenia čakal jeho plagát na ďalší kláves
                if i / n >= self.prvy_rad && i / n <= self.prvy_rad + self.radov_na_obrazovke() {
                    AkciaS3::Prekresli(self.rozsah_karty(i))
                } else {
                    AkciaS3::Nic
                }
            }
            UdalostKniznice::Kluc(k) => self.kluc(k),
            UdalostKniznice::Mys(m) => self.mys(m),
        }
    }

    /// Myš: kurzor nad kartou ju zameria, klik ju otvorí, koliesko posunie mriežku (zameranie ostane viditeľné).
    fn mys(&mut self, m: crate::udalosti::Mys) -> AkciaS3 {
        use crate::udalosti::Mys;
        let (stara, prvy) = (self.zona, self.prvy_rad);
        let na_bode = |s: &Self, x: f32, y: f32| {
            let n = s.roz.stlpcov;
            let od = s.prvy_rad * n;
            let po = ((s.prvy_rad + s.radov_na_obrazovke()) * n).min(s.polozky.len());
            (od..po).find(|&i| {
                let k = s.karta(i);
                x >= k.x && x <= k.x + k.w && y >= k.y && y <= k.y + k.h
            })
        };
        match m {
            Mys::Pohyb { x, y } => match na_bode(self, x, y) {
                Some(i) if self.zona != ZonaKniznice::Mriezka(i) => self.zona = ZonaKniznice::Mriezka(i),
                _ => return AkciaS3::Nic,
            },
            Mys::Stlacenie { x, y } => match na_bode(self, x, y) {
                Some(i) => return AkciaS3::Otvor(self.polozky[i].id.clone()),
                None => return AkciaS3::Nic,
            },
            Mys::Pustenie { .. } => return AkciaS3::Nic,
            Mys::Koliesko { riadky } => {
                let n = self.roz.stlpcov;
                let radov = self.polozky.len().div_ceil(n.max(1));
                let najviac = radov.saturating_sub(self.radov_na_obrazovke());
                self.prvy_rad = ((self.prvy_rad as i64 + i64::from(riadky)).max(0) as usize).min(najviac);
                if let ZonaKniznice::Mriezka(i) = self.zona {
                    let vidno = self.radov_na_obrazovke();
                    let r = (i / n).clamp(self.prvy_rad, self.prvy_rad + vidno - 1);
                    self.zona =
                        ZonaKniznice::Mriezka((r * n + i % n).min(self.polozky.len().saturating_sub(1)));
                }
                if self.prvy_rad == prvy && self.zona == stara {
                    return AkciaS3::Nic;
                }
            }
        }
        self.presun(stara, prvy)
    }

    /// Prekreslenie po presune zameranie z `stara` (posun mriežky = celá obrazovka).
    fn presun(&mut self, stara: ZonaKniznice, prvy_rad: usize) -> AkciaS3 {
        if prvy_rad != self.prvy_rad {
            // posun mriežky: len mriežka a jej posuvník (hlavička a klávesnica ostanú – A 7444298962); pri prechode
            // z hlavičky alebo klávesnice aj ich oblasť
            // v hlavičke je aj celý názov zameranej karty – jej pás sa prekreslí vždy
            let m = self.oblast_mriezky().spoj(&self.pas_hlavicky());
            return AkciaS3::Prekresli(match stara {
                ZonaKniznice::Klavesnica(..) => m.spoj(&self.oblast_klavesnice()),
                _ => m,
            });
        }
        // karta v mriežke: aj pás hlavičky s celým názvom zameranej karty
        let oblast = |z: ZonaKniznice| match z {
            ZonaKniznice::Hlavicka(_) => self.pas_hlavicky(),
            ZonaKniznice::Klavesnica(..) => self.oblast_klavesnice(),
            ZonaKniznice::Mriezka(i) => self.rozsah_karty(i).spoj(&self.pas_hlavicky()),
        };
        // H57: časti – karty (s rezervou), pás hlavičky, klávesnica (nie spoločný obdĺžnik cez celú mriežku)
        let mut casti: Vec<Obdlznik> = Vec::new();
        for z in [stara, self.zona] {
            let c = match z {
                ZonaKniznice::Hlavicka(_) => vec![self.pas_hlavicky()],
                ZonaKniznice::Klavesnica(..) => vec![self.oblast_klavesnice()],
                ZonaKniznice::Mriezka(i) => vec![self.rozsah_karty(i), self.pas_hlavicky()],
            };
            for o in c {
                if !casti.contains(&o) {
                    casti.push(o);
                }
            }
        }
        let spolu = oblast(stara).spoj(&oblast(self.zona));
        self.casti = casti;
        AkciaS3::Prekresli(spolu)
    }

    /// H57: časti poslednej oblasti `Prekresli` – zmenené body ležia len v nich (pri pohybe stará a nová karta
    /// a pás hlavičky). Prázdne = celá oblasť. Platí do ďalšej udalosti.
    pub fn casti_prekreslenia(&self) -> &[Obdlznik] {
        &self.casti
    }

    /// H57 (A 7483156962 bod 3): nakreslí len oblasť `o` – výrez bod po bode rovnaký ako ten istý kus z
    /// [`Self::kresli`] (vráti skutočný obdĺžnik na celých obrazových bodoch a obraz).
    pub fn kresli_oblast(&self, v: &Vzhlad, mierka: f32, o: Obdlznik) -> (Obdlznik, Platno) {
        let k = self.kresli_s(v, mierka, Some(&[o]));
        crate::kreslenie::vyrez(&k, o)
    }

    /// H57: nakreslí naraz len časti `casti` a vráti výrez každej (ako [`Self::kresli_oblast`]).
    pub fn kresli_casti(&self, v: &Vzhlad, mierka: f32, casti: &[Obdlznik]) -> Vec<(Obdlznik, Platno)> {
        let k = self.kresli_s(v, mierka, Some(casti));
        casti.iter().map(|&o| crate::kreslenie::vyrez(&k, o)).collect()
    }

    /// Zameria kartu `i` a posunie mriežku, aby bol jej rad celý na obrazovke.
    fn zameraj_kartu(&mut self, i: usize) {
        self.zona = ZonaKniznice::Mriezka(i);
        let rad = i / self.roz.stlpcov;
        let vidno = self.radov_na_obrazovke();
        if rad < self.prvy_rad {
            self.prvy_rad = rad;
        } else if rad >= self.prvy_rad + vidno {
            self.prvy_rad = rad + 1 - vidno;
        }
    }

    fn pis(&mut self, c: char) -> AkciaS3 {
        if self.zalozka != Zalozka::Hladat
            || self.hladaj.chars().count() >= NAJDLHSIE_HLADANIE
            || c.is_control()
        {
            return AkciaS3::Nic;
        }
        if c == ' ' && (self.hladaj.is_empty() || self.hladaj.ends_with(' ')) {
            return AkciaS3::Nic;
        }
        self.hladaj.push(c);
        self.nova_ziadost();
        Self::cela()
    }

    fn zmaz(&mut self) -> AkciaS3 {
        if self.zalozka != Zalozka::Hladat || self.hladaj.pop().is_none() {
            return AkciaS3::Nic;
        }
        self.nova_ziadost();
        Self::cela()
    }

    fn prepni(&mut self, z: Zalozka) -> AkciaS3 {
        if z == self.zalozka {
            // OK na vybranej záložke po chybe servera = skúsiť znova
            if !self.chyba {
                return AkciaS3::Nic;
            }
            if self.polozky.is_empty() {
                self.nova_ziadost();
            } else {
                self.chyba = false;
            }
            return Self::cela();
        }
        self.zalozka = z;
        self.rozloz();
        let i = self.prvky_hlavicky().iter().position(|p| *p == Some(z)).unwrap_or(0);
        self.zona =
            if z == Zalozka::Hladat { ZonaKniznice::Klavesnica(0, 0) } else { ZonaKniznice::Hlavicka(i) };
        self.nova_ziadost();
        Self::cela()
    }

    fn kluc(&mut self, k: Kluc) -> AkciaS3 {
        let (stara, prvy) = (self.zona, self.prvy_rad);
        let n = self.roz.stlpcov;
        match (self.zona, k) {
            // tituly zoznamu: hlavička je len meno zoznamu – Späť zavrie, Dole do mriežky, Hore z prvého radu nič
            (ZonaKniznice::Hlavicka(_), k) if self.zoznam.is_some() => match k {
                Kluc::Dole if !self.polozky.is_empty() => self.zameraj_kartu(self.prvy_rad * n),
                Kluc::Spat => return AkciaS3::Zavriet,
                _ => return AkciaS3::Nic,
            },
            (ZonaKniznice::Mriezka(i), Kluc::Hore | Kluc::Spat) if self.zoznam.is_some() && i < n => {
                return if k == Kluc::Spat { AkciaS3::Zavriet } else { AkciaS3::Nic };
            }
            (ZonaKniznice::Mriezka(_), Kluc::Spat) if self.zoznam.is_some() => return AkciaS3::Zavriet,
            // Filmy a Seriály: napísané písmeno (alebo číslica ako na telefóne) skočí na ďalší titul, ktorý ním
            // začína (vlastník 6. 12., `tv::zoznam`); v Hľadať sa znaky píšu do poľa
            (z, k) if self.zalozka != Zalozka::Hladat && crate::zoznam::je_skok(k) => {
                let od = match z {
                    ZonaKniznice::Mriezka(i) => i,
                    _ => self.polozky.len().saturating_sub(1),
                };
                match crate::zoznam::skok(self.polozky.iter().map(|p| p.nazov.as_str()), od, k) {
                    Some(i) if self.zona != ZonaKniznice::Mriezka(i) => self.zameraj_kartu(i),
                    _ => return AkciaS3::Nic,
                }
            }
            // H41: v mriežke o stranu (CH±, Page Up / Page Down – rady na obrazovke × stĺpce) a prvý / posledný
            // titul (Home / End) – `tv::zoznam`
            (ZonaKniznice::Mriezka(i), k) if crate::zoznam::je_presun(k) => {
                let strana = self.radov_na_obrazovke() * n;
                match crate::zoznam::presun(k, i, self.polozky.len(), strana) {
                    Some(ni) if ni != i => self.zameraj_kartu(ni),
                    _ => return AkciaS3::Nic,
                }
            }
            (_, Kluc::Znak(c)) => return self.pis(c.to_lowercase().next().unwrap_or(c)),
            (_, Kluc::Zmaz) => return self.zmaz(),
            (ZonaKniznice::Hlavicka(i), k) => {
                let prvky = self.prvky_hlavicky();
                match k {
                    Kluc::Vlavo if i > 0 => self.zona = ZonaKniznice::Hlavicka(i - 1),
                    Kluc::Vpravo if i + 1 < prvky.len() => self.zona = ZonaKniznice::Hlavicka(i + 1),
                    Kluc::Dole if self.zalozka == Zalozka::Hladat => {
                        self.zona = ZonaKniznice::Klavesnica(0, 0)
                    }
                    Kluc::Dole if !self.polozky.is_empty() => self.zameraj_kartu(self.prvy_rad * n),
                    Kluc::Ok => match prvky[i] {
                        Some(z) => return self.prepni(z),
                        None => {
                            self.triedenie = self.triedenie.dalsie();
                            self.nova_ziadost();
                            return Self::cela();
                        }
                    },
                    Kluc::Spat => return AkciaS3::Zavriet,
                    _ => return AkciaS3::Nic,
                }
            }
            (ZonaKniznice::Klavesnica(rad, s), k) => {
                let posledny_rad = RADY_ZNAKOV.len();
                match k {
                    Kluc::Vlavo if s > 0 => {
                        self.zona = ZonaKniznice::Klavesnica(rad, if rad == posledny_rad { 0 } else { s - 1 })
                    }
                    Kluc::Vpravo if rad == posledny_rad && s < 3 => {
                        self.zona = ZonaKniznice::Klavesnica(rad, 3)
                    }
                    Kluc::Vpravo if rad < posledny_rad && s + 1 < STLPCOV_KLAVESNICE => {
                        self.zona = ZonaKniznice::Klavesnica(rad, s + 1)
                    }
                    Kluc::Vpravo if !self.polozky.is_empty() => {
                        // do mriežky: rad karty najbližší výške klávesu
                        let ky = self.klaves(rad, s).map_or(0.0, |o| o.y + o.h / 2.0);
                        let r = (((ky - self.roz.mriezka.y) / self.roz.rad_h).floor() as usize)
                            .min(self.radov_na_obrazovke() - 1);
                        let i = ((self.prvy_rad + r) * n).min(self.polozky.len() - 1);
                        self.zameraj_kartu(i / n * n);
                    }
                    Kluc::Hore if rad > 0 => {
                        self.zona =
                            ZonaKniznice::Klavesnica(rad - 1, if rad == posledny_rad { s.min(5) } else { s })
                    }
                    Kluc::Hore => self.zona = ZonaKniznice::Hlavicka(2),
                    Kluc::Dole if rad < posledny_rad => {
                        self.zona = ZonaKniznice::Klavesnica(
                            rad + 1,
                            if rad + 1 == posledny_rad { if s < 3 { 0 } else { 3 } } else { s },
                        )
                    }
                    Kluc::Ok => {
                        return match klavesa(rad, s) {
                            Some(Klavesa::Znak(c)) => self.pis(c),
                            Some(Klavesa::Medzera) => self.pis(' '),
                            Some(Klavesa::Zmaz) => self.zmaz(),
                            None => AkciaS3::Nic,
                        };
                    }
                    Kluc::Spat => self.zona = ZonaKniznice::Hlavicka(2),
                    _ => return AkciaS3::Nic,
                }
            }
            (ZonaKniznice::Mriezka(i), k) => {
                let pocet = self.polozky.len();
                match k {
                    Kluc::Vlavo if i % n > 0 => self.zameraj_kartu(i - 1),
                    Kluc::Vlavo if self.zalozka == Zalozka::Hladat => {
                        // späť na klávesnicu: rad klávesu vo výške karty
                        let ky = self.karta(i).y + self.roz.karta_h / 2.0;
                        let rad = (0..=RADY_ZNAKOV.len())
                            .min_by_key(|&r| {
                                self.klaves(r, 0).map_or(i32::MAX, |o| (o.y + o.h / 2.0 - ky).abs() as i32)
                            })
                            .unwrap_or(0);
                        self.zona = ZonaKniznice::Klavesnica(
                            rad,
                            if rad == RADY_ZNAKOV.len() { 3 } else { STLPCOV_KLAVESNICE - 1 },
                        );
                    }
                    Kluc::Vpravo if i % n + 1 < n && i + 1 < pocet => self.zameraj_kartu(i + 1),
                    Kluc::Hore if i >= n => self.zameraj_kartu(i - n),
                    Kluc::Hore => {
                        self.zona = ZonaKniznice::Hlavicka(
                            self.prvky_hlavicky().iter().position(|p| *p == Some(self.zalozka)).unwrap_or(0),
                        );
                        self.prvy_rad = 0;
                    }
                    Kluc::Dole if i + n < pocet => self.zameraj_kartu(i + n),
                    // posledný neúplný rad: na poslednú kartu
                    Kluc::Dole if i / n < (pocet - 1) / n => self.zameraj_kartu(pocet - 1),
                    Kluc::Ok => return AkciaS3::Otvor(self.polozky[i].id.clone()),
                    Kluc::Spat => {
                        self.zona = if self.zalozka == Zalozka::Hladat {
                            ZonaKniznice::Klavesnica(0, 0)
                        } else {
                            ZonaKniznice::Hlavicka(
                                self.prvky_hlavicky()
                                    .iter()
                                    .position(|p| *p == Some(self.zalozka))
                                    .unwrap_or(0),
                            )
                        };
                        self.prvy_rad = 0;
                    }
                    _ => return AkciaS3::Nic,
                }
            }
        }
        if self.zona == stara && self.prvy_rad == prvy {
            return AkciaS3::Nic;
        }
        self.presun(stara, prvy)
    }

    // ------------------------------------------------------------------------------------------ kreslenie

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        self.kresli_s(v, mierka, None)
    }

    fn kresli_s(&self, v: &Vzhlad, mierka: f32, oblast: Option<&[Obdlznik]>) -> Kreslic {
        let mut k = Kreslic::novy(W, H, mierka, v.tema.okolie);
        self.kresli_s_do(&mut k, v, oblast);
        k
    }

    /// H57 (A 7483156962 bod 6): nakreslí obrazovku do kresliča `k` (jeho mierka) – plátno a písmo (pamäť znakov) sa
    /// znova použijú, nová pamäť len pri inom rozmere. Bod po bode ako [`Self::kresli`].
    pub fn kresli_do(&self, k: &mut Kreslic, v: &Vzhlad) {
        k.priprav(W, H, v.tema.okolie);
        self.kresli_s_do(k, v, None);
    }

    /// H57: ako [`Self::kresli_casti`], ale do kresliča `k` (bez novej pamäte).
    pub fn kresli_casti_do(
        &self,
        k: &mut Kreslic,
        v: &Vzhlad,
        casti: &[Obdlznik],
    ) -> Vec<(Obdlznik, Platno)> {
        k.priprav(W, H, v.tema.okolie);
        self.kresli_s_do(k, v, Some(casti));
        casti.iter().map(|&o| crate::kreslenie::vyrez(k, o)).collect()
    }

    /// `oblast` = kresliť len prvky, ktoré do nej zasahujú (zvyšok plátna je len pozadie).
    fn kresli_s_do(&self, k: &mut Kreslic, v: &Vzhlad, oblast: Option<&[Obdlznik]>) {
        let mierka = k.mierka;
        let dnu = |r: Obdlznik| oblast.is_none_or(|o| o.iter().any(|o| o.prekryva(&r)));
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        prvky_tv::pozadie_domova(k, t, PozadieDomova::Farebne, None);
        if dnu(self.pas_hlavicky()) {
            self.kresli_hlavicku(k, v);
        }
        if self.zalozka == Zalozka::Hladat && dnu(self.oblast_klavesnice()) {
            self.kresli_klavesnicu(k, v);
        }
        // mriežka
        let n = ro.stlpcov;
        let od = self.prvy_rad * n;
        let vidno = self.radov_na_obrazovke();
        let mut obrazky = self.obrazky.borrow_mut();
        for i in od..((self.prvy_rad + vidno + 1) * n).min(self.polozky.len()) {
            let cely = i / n < self.prvy_rad + vidno;
            let zamerana = cely && self.aktivny && self.zona == ZonaKniznice::Mriezka(i);
            // kam karta naozaj kreslí: zameraná so zväčšením, tieňom a textami, inak karta a texty pod ňou
            let kresba = if zamerana {
                self.rozsah_karty(i)
            } else {
                let o = self.karta(i);
                Obdlznik::novy(o.x - 4.0, o.y - 4.0, o.w + 8.0, self.roz.rad_h + 8.0)
            };
            if !dnu(kresba) {
                continue;
            }
            // karta na celé obrazové body a plagát presne na jej rozmer – vnútro sa len kopíruje
            let o = karta_na_body(&mut obrazky, &self.polozky[i].id, self.karta(i), mierka);
            let p = &self.polozky[i];
            let st_ = stitky(j, p);
            let (nazov, podnazov) = nazov_a_podnazov(k, j, p, o.w, st.popis);
            // v mriežke názov v jednom riadku (dva celé rady na obrazovke)
            let nazov = skrat(k, &nazov, o.w, st.popis);
            let karta = KartaPlagatu {
                obraz: obrazky.get(&p.id).map(|p| p.obrazok()),
                nazov: &nazov,
                podnazov: podnazov.as_deref(),
                priebeh: if p.pouzivatel.pozrete { None } else { p.pouzivatel.priebeh.map(|x| x as f32) },
                stitky: [st_.first().map(|s| s.as_str()), st_.get(1).map(|s| s.as_str())],
                tlmena: !p.dostupne,
            };
            if !cely && o.y > H - TV_OKRAJ_Y {
                continue;
            }
            prvky_tv::karta_plagatu(k, t, &karta, o.x, o.y, o.w, o.h, st.popis, zamerana, !cely);
        }
        // posuvník: načítané rady (a jeden navyše, keď server má ďalšiu stranu)
        let w = r(prvky_tv::SIRKA_POSUVNIKA);
        let radov = self.polozky.len().div_ceil(n) + usize::from(self.kurzor.is_some());
        let vyska = (vidno as f32 * ro.rad_h).min(ro.mriezka.h);
        if dnu(Obdlznik::novy(W - TV_OKRAJ_X - w - 4.0, ro.mriezka.y - 4.0, w + 8.0, vyska + 8.0)) {
            prvky_tv::posuvnik(
                k,
                t,
                W - TV_OKRAJ_X - w,
                ro.mriezka.y,
                w,
                vyska,
                self.prvy_rad as f32,
                vidno as f32,
                radov as f32,
            );
        }
        // stav mriežky: načítava sa, nič, chyba, napíšte
        if self.polozky.is_empty() && dnu(self.oblast_mriezky()) {
            let kluc = if self.chyba {
                "s3.kniznica.chyba"
            } else if self.zalozka == Zalozka::Hladat && self.hladaj.trim().is_empty() {
                "s3.kniznica.napiste"
            } else if self.caka.is_some() || self.pripravena.is_some() {
                "s3.detail.nacitavam"
            } else {
                "s3.kniznica.nic"
            };
            let text = texty::text(j, kluc);
            for riadok in prvky_tv::zalom(k, text, ro.mriezka.w, st.text).iter().take(2).enumerate() {
                k.text(
                    riadok.1,
                    ro.mriezka.x,
                    ro.mriezka.y
                        + st.text.velkost
                        + riadok.0 as f32 * prvky_tv::rozstup_riadkov(st.text)
                        + r(8.0),
                    st.text,
                    t.text_druhy,
                );
            }
        }
    }

    fn kresli_hlavicku(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let h = ro.hlavicka_h;
        let y = ro.hlavicka_y;
        if let Some((_, meno)) = &self.zoznam {
            // tituly zoznamu: meno zoznamu ako nadpis (najviac polovica šírky – vpravo celý názov zameranej karty)
            let meno = skrat(k, meno, (W - TV_OKRAJ_X - self.lavy) * 0.5, st.nadpis);
            k.text(&meno, self.lavy, zakladna_v_strede(y, h, st.nadpis), st.nadpis, t.text);
            let x0 = self.lavy + k.sirka(&meno, st.nadpis) + r(32.0);
            self.kresli_nazov_zameranej(k, v, x0, W - TV_OKRAJ_X);
            return;
        }
        let mut x = self.lavy;
        let mut triedenie_x = W - TV_OKRAJ_X;
        let prvky = self.prvky_hlavicky();
        for (i, p) in prvky.iter().enumerate() {
            let text = match p {
                Some(Zalozka::Filmy) => texty::text(j, "s3.kniznica.filmy").to_string(),
                Some(Zalozka::Serialy) => texty::text(j, "s3.kniznica.serialy").to_string(),
                Some(Zalozka::Hladat) => texty::text(j, "s3.kniznica.hladat").to_string(),
                None => texty::text(j, self.triedenie.kluc()).to_string(),
            };
            let w = k.sirka(&text, st.text) + r(56.0);
            // triedenie vpravo
            let xi = if p.is_none() { W - TV_OKRAJ_X - w } else { x };
            if p.is_none() {
                triedenie_x = xi;
            }
            let vybrana = *p == Some(self.zalozka);
            let zamerany = self.aktivny && self.zona == ZonaKniznice::Hlavicka(i);
            let fill = if zamerany {
                zmiesaj(t.plocha_vyssia, t.akcent, 70)
            } else if vybrana {
                t.plocha_vyssia
            } else {
                zmiesaj(t.plocha_vyssia, t.okolie, 128)
            };
            k.obdlznik(xi, y, w, h, h / 2.0, fill);
            let farba = if vybrana || zamerany { t.text } else { t.text_druhy };
            k.text_v_strede(&text, xi, w, zakladna_v_strede(y, h, st.text), st.text, farba);
            if vybrana && !zamerany {
                // vybraná záložka: pásik pod textom (stav tvarom, nie len farbou)
                k.obdlznik(xi + h / 2.0, y + h - r(10.0), w - h, r(4.0), r(2.0), t.text);
            }
            if zamerany {
                prvky_tv::zameranie(k, t, xi, y, w, h, h / 2.0);
            }
            if p.is_some() {
                x = xi + w + r(16.0);
            }
        }
        self.kresli_nazov_zameranej(k, v, x + r(16.0), triedenie_x - r(24.0));
    }

    /// Celý názov a rok zameranej karty v hlavičke medzi `x0` a `x1` (pod kompaktnými plagátmi býva skrátený –
    /// zásada vlastníka 6. 12. 16:46, ako riadok zameranej stanice v Živej TV).
    fn kresli_nazov_zameranej(&self, k: &mut Kreslic, v: &Vzhlad, x0: f32, x1: f32) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let ZonaKniznice::Mriezka(i) = self.zona else { return };
        if !self.aktivny {
            return;
        }
        let Some(p) = self.polozky.get(i) else { return };
        if x1 - x0 < 4.0 * st.text.velkost {
            return;
        }
        let (nazov, podnazov) = nazov_a_podnazov(k, j, p, f32::MAX, st.text);
        let txt = match podnazov {
            Some(d) => format!("{nazov} · {d}"),
            None => nazov,
        };
        let txt = skrat(k, &txt, x1 - x0, st.text);
        let ro = &self.roz;
        k.text(&txt, x0, zakladna_v_strede(ro.hlavicka_y, ro.hlavicka_h, st.text), st.text, t.text_druhy);
    }

    fn kresli_klavesnicu(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let po = self.roz.pole;
        let rp = r(12.0);
        k.obdlznik(po.x, po.y, po.w, po.h, rp, t.okraj_silny);
        k.obdlznik(po.x + 2.0, po.y + 2.0, po.w - 4.0, po.h - 4.0, rp - 2.0, t.plocha);
        let z = zakladna_v_strede(po.y, po.h, st.text);
        let tx = po.x + r(20.0);
        let vnutri = po.w - 2.0 * r(20.0) - r(8.0);
        let w = if self.hladaj.is_empty() {
            k.text(
                &skrat(k, texty::text(j, "s3.kniznica.nazov"), vnutri, st.text),
                tx + r(10.0),
                z,
                st.text,
                t.text_druhy,
            );
            0.0
        } else {
            // dlhý text: koniec s výpustkou na začiatku
            let mut zobraz = self.hladaj.clone();
            while k.sirka(&zobraz, st.text) > vnutri && !zobraz.is_empty() {
                zobraz = std::iter::once('…').chain(zobraz.chars().skip(2)).collect();
            }
            k.text(&zobraz, tx, z, st.text, t.text);
            k.sirka(&zobraz, st.text) + r(4.0)
        };
        k.obdlznik(tx + w, z - st.text.velkost * 1.1, 3.0, st.text.velkost * 1.3, 0.0, t.akcent);
        for rad in 0..=RADY_ZNAKOV.len() {
            for s in 0..STLPCOV_KLAVESNICE {
                let (Some(kl), Some(o)) = (klavesa(rad, s), self.klaves(rad, s)) else { continue };
                if rad == RADY_ZNAKOV.len() && s % 3 != 0 {
                    continue;
                }
                let zamerany = self.aktivny && self.zona == ZonaKniznice::Klavesnica(rad, s);
                let fill = if zamerany { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
                let rk = r(12.0);
                k.obdlznik(o.x, o.y, o.w, o.h, rk, fill);
                let popis = match kl {
                    Klavesa::Znak(c) => c.to_string(),
                    Klavesa::Medzera => texty::text(j, "s3.kniznica.medzera").to_string(),
                    Klavesa::Zmaz => texty::text(j, "s3.adresa.zmazat").to_string(),
                };
                let vyska_ok = |rz: Rez| rz.velkost * (1.0 - 2.0 * DOLE) <= o.h - r(8.0);
                let rez = if k.sirka(&popis, st.text) <= o.w - r(16.0) && vyska_ok(st.text) {
                    st.text
                } else {
                    st.popis
                };
                if k.sirka(&popis, rez) <= o.w - r(8.0) {
                    k.text_v_strede(&popis, o.x, o.w, zakladna_v_strede(o.y, o.h, rez), rez, t.text);
                }
                if zamerany {
                    prvky_tv::zameranie(k, t, o.x, o.y, o.w, o.h, rk);
                }
            }
        }
    }
}

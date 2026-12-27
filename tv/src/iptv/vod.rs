//! Knižnica filmov a seriálov IPTV (VOD, I3): záložky **Filmy · Seriály**, vľavo kategórie zdroja (Hľadať,
//! Výsledky, Všetky, kategórie), vpravo mriežka plagátov ako v knižnici S3 (spoločný výpočet
//! [`mriezka_plagatov`]). Pri veľkom písme jeden stĺpec – ◀ otvorí kategórie namiesto mriežky.
//!
//! **Údaje dodáva hostiteľ** (KLÍČ – F, `lyra-iptv` – A: `xtream_kategorie`, `xtream_filmy`, `xtream_serialy`):
//! obrazovka si pýta položky kategórie (`potrebne_polozky`, každú raz) a plagáty len viditeľných kariet
//! (`potrebne_plagaty`); pamäť plagátov je ohraničená. Hľadanie robí hostiteľ. Adresy obrazovka nedostane.

use crate::domov::MIERKA_RIADKOV;
use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::Plagat;
use crate::s3::detail::skrat;
use crate::s3::kniznica::{MriezkaPlagatov, medzera, mriezka_plagatov, texty_karty};
use crate::texty;
use crate::udalosti::Kluc;
use crate::zadanie::{DruhKlavesnice, OdozvaZadania, Pole, UdalostZadania, ZadanieTextu};
use orchidea_pismo::{DOLE, HORE, Platno, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, KartaPlagatu, PozadieDomova, rozstup_riadkov};
use std::collections::{BTreeMap, BTreeSet};

const H: f32 = 1080.0;
/// Najviac plagátov v pamäti (≈ 240 kB na plagát) – nad tým sa zahodia neviditeľné.
const NAJVIAC_PLAGATOV: usize = 60;

/// Filmy alebo seriály.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DruhVod {
    Filmy,
    Serialy,
}

impl DruhVod {
    fn index(self) -> usize {
        match self {
            DruhVod::Filmy => 0,
            DruhVod::Serialy => 1,
        }
    }
}

/// Kategória zdroja (`category_id`, meno).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KategoriaVod {
    pub id: String,
    pub meno: String,
}

/// Údaje obrazovky od hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UdajeVod {
    /// meno zdroja, ako ho zadal používateľ
    pub zdroj: String,
    pub kategorie_filmov: Vec<KategoriaVod>,
    pub kategorie_serialov: Vec<KategoriaVod>,
}

/// Film alebo seriál v mriežke.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PolozkaVod {
    /// `stream_id` filmu alebo `series_id` seriálu
    pub id: u64,
    pub meno: String,
    pub rok: Option<u32>,
    /// zdroj má plagát (obrazovka si ho vypýta)
    pub plagat: bool,
}

/// **H202 (vlastník 10. 12. 19:59: obľúbené živé stanice a filmy či seriály zvlášť):** kategória žiadosti
/// [`ZiadostVod`] so zoznamom obľúbených titulov – hostiteľ vráti tituly druhu, ktoré má vlastník v Obľúbených
/// (identifikátor kategórie Xtream je číslo, tento text sa s ním nezmieša).
pub const KATEGORIA_OBLUBENYCH: &str = "*oblubene";

/// Žiadosť o položky: druh a kategória (`None` = všetky).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ZiadostVod {
    pub druh: DruhVod,
    pub kategoria: Option<String>,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostVod {
    Kluc(Kluc),
    Polozky {
        ziadost: ZiadostVod,
        polozky: Vec<PolozkaVod>,
    },
    /// položky sa nepodarilo načítať
    Chyba(ZiadostVod),
    Plagat(DruhVod, u64, Plagat),
    /// výsledky hľadania pre druh
    Vysledky(DruhVod, Vec<PolozkaVod>),
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrikazVod {
    /// otvoriť detail filmu alebo seriálu
    Otvor(DruhVod, u64),
    /// hľadať text v menách → [`UdalostVod::Vysledky`]
    Hladaj(DruhVod, String),
    /// **H202:** pridať (`true`) alebo odobrať titul z Obľúbených filmov a seriálov (☰ na plagáte) – obrazovka ★
    /// ukáže hneď, hostiteľ zmenu uloží na kartu
    Oblubeny(DruhVod, u64, bool),
    Zavriet,
}

/// Odozva obrazovky.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaVod {
    pub prikaz: Option<PrikazVod>,
    pub prekresli: Option<Obdlznik>,
}

/// Položka zoznamu kategórií.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolozkaKategorii {
    Hladat,
    Vysledky,
    Vsetky,
    Kategoria(usize),
    /// **H202:** Obľúbené filmy alebo seriály (len v zobrazení Obľúbené filmy a seriály – [`KniznicaVod::len_oblubene`])
    Oblubene(DruhVod),
}

/// Časť so zameraním.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZonaVod {
    Zalozky,
    Kategorie,
    Mriezka,
}

#[derive(Debug, Clone, PartialEq)]
struct Rozlozenie {
    dva_stlpce: bool,
    /// horný okraj a výška záložiek
    zalozky_y: f32,
    zalozky_h: f32,
    kategorie: Obdlznik,
    riadok_kategorie: f32,
    mriezka: Obdlznik,
    stlpcov: usize,
    karta_w: f32,
    karta_h: f32,
    /// H116: šírka stĺpca (plagát v strede, názov v celej šírke)
    stlpec_w: f32,
    rad_h: f32,
}

fn rozloz(st: &StupnicaTv) -> Rozlozenie {
    let r = |b: f32| st.rozmer(b);
    let dva_stlpce = st.mierka <= MIERKA_RIADKOV;
    // H116 (vlastník 8. 12.: „nevyužité pásy vľavo a vpravo“): po bezpečnú plochu akcie (3,5 %) ako knižnica S3
    let (x0, x1) = (st.akcia_x(), st.sirka_plochy - st.akcia_x());
    let zalozky_y = st.akcia_y();
    let zalozky_h = r(64.0).max(st.text.velkost * (1.0 - 2.0 * DOLE) + r(16.0));
    let hore = zalozky_y + zalozky_h + r(28.0);
    let dole = H - st.akcia_y();
    // H116: stĺpec kategórií o 1/3 užší a s písmom o 1/3 menším (ako stĺpec kategórií Živej TV)
    let sirka_kat = if dva_stlpce { r(254.0) } else { x1 - x0 };
    let kategorie = Obdlznik::novy(x0, hore, sirka_kat, dole - hore);
    let mx = if dva_stlpce { x0 + sirka_kat + r(32.0) } else { x0 };
    // vpravo miesto na posuvník (náznak, že zoznam pokračuje – vlastník 5. 12.)
    let mriezka = Obdlznik::novy(mx, hore, x1 - mx - r(prvky_tv::SIRKA_POSUVNIKA + 16.0), dole - hore);
    let MriezkaPlagatov { stlpcov, karta_w, karta_h, stlpec_w, rad_h } = mriezka_plagatov(st, mriezka);
    Rozlozenie {
        dva_stlpce,
        zalozky_y,
        zalozky_h,
        kategorie,
        riadok_kategorie: st.kategoria().velkost * (HORE - DOLE) + r(20.0),
        mriezka,
        stlpcov,
        karta_w,
        karta_h,
        stlpec_w,
        rad_h,
    }
}

const ZALOZKY: [(Option<DruhVod>, &str); 3] = [
    (None, "iptv.stanice.zive"),
    (Some(DruhVod::Filmy), "iptv.vod.filmy"),
    (Some(DruhVod::Serialy), "iptv.vod.serialy"),
];

/// H202: žiadosť o obľúbené tituly druhu `d` ([`KATEGORIA_OBLUBENYCH`]).
pub fn ziadost_oblubenych(d: DruhVod) -> ZiadostVod {
    ZiadostVod { druh: d, kategoria: Some(KATEGORIA_OBLUBENYCH.to_string()) }
}

/// Položky kategórie: načítané, alebo chyba.
type Nacitane = Result<Vec<PolozkaVod>, ()>;

/// Knižnica filmov a seriálov IPTV.
#[derive(Debug, Clone)]
pub struct KniznicaVod {
    /// H62: verzia obrazu – nová pri každej zmene, ktorá môže zmeniť obraz ([`KniznicaVod::verzia_obrazu`])
    verzia: u64,
    stupnica: StupnicaTv,
    roz: Rozlozenie,
    u: UdajeVod,
    druh: DruhVod,
    /// aktívna kategória pre filmy a pre seriály
    aktivna: [PolozkaKategorii; 2],
    zona: ZonaVod,
    /// zameraná záložka (index v `ZALOZKY`; Živé len pri `so_zivymi`)
    zalozka_i: usize,
    /// záložka Živé vľavo (návrat do zoznamu staníc)
    zive: bool,
    kat_i: usize,
    prva_kat: usize,
    polozka_i: usize,
    prvy_rad: usize,
    nacitane: BTreeMap<ZiadostVod, Nacitane>,
    ziadane: BTreeSet<ZiadostVod>,
    /// výsledky hľadania pre filmy a seriály (`Some(None)` = čaká sa)
    vysledky: [Option<Option<Vec<PolozkaVod>>>; 2],
    plagaty: BTreeMap<(DruhVod, u64), Plagat>,
    ziadane_plagaty: BTreeSet<(DruhVod, u64)>,
    hladanie: Option<Box<ZadanieTextu>>,
    /// H57: časti poslednej oblasti `prekresli` (prázdne = celá oblasť) – [`KniznicaVod::casti_prekreslenia`]
    casti: Vec<Obdlznik>,
    /// H120: vložená do Živej TV ([`KniznicaVod::vlozena`]) – bez záložiek a vlastného zoznamu kategórií
    vlozena: bool,
    /// **H202:** obľúbené tituly (id filmov a id seriálov, v poradí pridania) – ★ na plagáte
    oblubene: [Vec<u64>; 2],
    /// **H202:** zobrazenie Obľúbené filmy a seriály – v stĺpci len Obľúbené filmy a Obľúbené seriály
    len_oblubene: bool,
}

impl KniznicaVod {
    /// H62 (A 7488953200): verzia obrazu – mení sa pri každej udalosti a nastavení, ktoré môžu zmeniť obraz.
    /// Hostiteľ si pri odchode do zásobníka uloží obraz s verziou; pri návrate s rovnakou verziou ho len prenesie.
    pub fn verzia_obrazu(&self) -> u64 {
        self.verzia
    }

    /// Nová knižnica na záložke `druh`, kategória Všetky, zameraná prvá karta.
    pub fn nova(st: StupnicaTv, u: UdajeVod, druh: DruhVod) -> KniznicaVod {
        KniznicaVod {
            verzia: crate::domov::nova_verzia(),
            stupnica: st,
            roz: rozloz(&st),
            u,
            druh,
            aktivna: [PolozkaKategorii::Vsetky; 2],
            zona: ZonaVod::Mriezka,
            zalozka_i: druh.index() + 1,
            zive: false,
            kat_i: 1,
            prva_kat: 0,
            polozka_i: 0,
            prvy_rad: 0,
            nacitane: BTreeMap::new(),
            ziadane: BTreeSet::new(),
            vysledky: [None, None],
            plagaty: BTreeMap::new(),
            ziadane_plagaty: BTreeSet::new(),
            hladanie: None,
            casti: Vec::new(),
            vlozena: false,
            oblubene: [Vec::new(), Vec::new()],
            len_oblubene: false,
        }
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    pub fn druh(&self) -> DruhVod {
        self.druh
    }

    pub fn dva_stlpce(&self) -> bool {
        self.roz.dva_stlpce
    }

    pub fn aktivna_kategoria(&self) -> PolozkaKategorii {
        // H202: v zobrazení Obľúbené filmy a seriály vždy obľúbené aktuálneho druhu (voľba kategórie vo Filmoch
        // a Seriáloch ostáva)
        if self.len_oblubene {
            return PolozkaKategorii::Oblubene(self.druh);
        }
        self.aktivna[self.druh.index()]
    }

    /// Zoznam kategórií aktuálneho druhu.
    pub fn polozky_kategorii(&self) -> Vec<PolozkaKategorii> {
        if self.len_oblubene {
            return vec![
                PolozkaKategorii::Oblubene(DruhVod::Filmy),
                PolozkaKategorii::Oblubene(DruhVod::Serialy),
            ];
        }
        let mut v = vec![PolozkaKategorii::Hladat];
        if self.vysledky[self.druh.index()].is_some() {
            v.push(PolozkaKategorii::Vysledky);
        }
        v.push(PolozkaKategorii::Vsetky);
        v.extend((0..self.kategorie().len()).map(PolozkaKategorii::Kategoria));
        v
    }

    fn kategorie(&self) -> &[KategoriaVod] {
        match self.druh {
            DruhVod::Filmy => &self.u.kategorie_filmov,
            DruhVod::Serialy => &self.u.kategorie_serialov,
        }
    }

    /// Zameraná časť, zameraná kategória a zameraná karta (id).
    pub fn zameranie(&self) -> (ZonaVod, Option<PolozkaKategorii>, Option<u64>) {
        let kat = self.polozky_kategorii().get(self.kat_i).copied();
        let karta = self.polozky().and_then(|p| p.get(self.polozka_i)).map(|p| p.id);
        (self.zona, kat, karta)
    }

    /// Plagátov v pamäti (ohraničené na [`NAJVIAC_PLAGATOV`] okrem viditeľných).
    /// Stĺpcov mriežky plagátov (skúšky).
    pub fn stlpcov(&self) -> usize {
        self.roz.stlpcov
    }

    /// Šírka karty plagátu v bodoch (F 6. 12.: hostiteľ pýta plagáty v tejto šírke × mierka režimu – po zhustení
    /// mriežky menej bodov na stiahnutie a dekódovanie). Mení sa s rozložením (veľkosť písma, ľavý okraj).
    pub fn sirka_karty(&self) -> u32 {
        self.roz.karta_w.ceil() as u32
    }

    pub fn pocet_plagatov(&self) -> usize {
        self.plagaty.len()
    }

    pub fn hladanie(&self) -> Option<&ZadanieTextu> {
        self.hladanie.as_deref()
    }

    fn ziadost(&self, p: PolozkaKategorii) -> Option<ZiadostVod> {
        match p {
            PolozkaKategorii::Vsetky => Some(ZiadostVod { druh: self.druh, kategoria: None }),
            PolozkaKategorii::Kategoria(i) => {
                Some(ZiadostVod { druh: self.druh, kategoria: Some(self.kategorie().get(i)?.id.clone()) })
            }
            PolozkaKategorii::Oblubene(d) => Some(ziadost_oblubenych(d)),
            _ => None,
        }
    }

    /// Položky aktívnej kategórie (`None` = načítava sa alebo chyba).
    pub fn polozky(&self) -> Option<&[PolozkaVod]> {
        match self.aktivna_kategoria() {
            PolozkaKategorii::Vysledky => self.vysledky[self.druh.index()].as_ref()?.as_deref(),
            p => self.nacitane.get(&self.ziadost(p)?)?.as_deref().ok(),
        }
    }

    fn pocet(&self) -> usize {
        self.polozky().map_or(0, <[PolozkaVod]>::len)
    }

    /// **H237:** položky aktívnej kategórie ešte nie sú ani vypýtané ([`Self::potrebne_polozky`] by ich dal) – nič
    /// nemení.
    pub fn caka_na_polozky(&self) -> bool {
        self.ziadost(self.aktivna_kategoria())
            .is_some_and(|z| !self.nacitane.contains_key(&z) && !self.ziadane.contains(&z))
    }

    /// Položky, ktoré treba načítať (aktívna kategória) – každá raz.
    pub fn potrebne_polozky(&mut self) -> Option<ZiadostVod> {
        self.verzia = crate::domov::nova_verzia();
        let z = self.ziadost(self.aktivna_kategoria())?;
        if self.nacitane.contains_key(&z) || self.ziadane.contains(&z) {
            return None;
        }
        self.ziadane.insert(z.clone());
        Some(z)
    }

    fn radov_na_obrazovke(&self) -> usize {
        ((self.roz.mriezka.h / self.roz.rad_h).floor() as usize).max(1)
    }

    fn vidno_mriezku(&self) -> bool {
        self.roz.dva_stlpce || self.zona != ZonaVod::Kategorie
    }

    /// Indexy viditeľných kariet (celé rady a naznačený rad pod nimi).
    fn viditelne_indexy(&self) -> std::ops::Range<usize> {
        if !self.vidno_mriezku() {
            return 0..0;
        }
        let n = self.roz.stlpcov;
        let od = self.prvy_rad * n;
        od.min(self.pocet())..((self.prvy_rad + self.radov_na_obrazovke() + 1) * n).min(self.pocet())
    }

    /// H42 (A): zabudne, ktoré obrázky si už vypýtala – ďalšie `potrebne_*` vráti **všetky** chýbajúce viditeľné
    /// (a najbližšie) v poradí obrazovky; hostiteľ (služba plagátov KLÍČA) tak dostane celý zoznam s prioritou
    /// a zruší, čo už nie je potrebné. Obrázky, ktoré už má, ostanú.
    pub fn zabudni_ziadosti(&mut self) {
        self.verzia = crate::domov::nova_verzia();
        self.ziadane_plagaty.clear();
    }

    /// H58 (A): plagáty na **predčítanie** (nižšia priorita, len do pamäte hostiteľa) – ďalšia obrazovka radov pod
    /// viditeľnými, potom rad nad nimi; H65 (A 7491027490 – ďalšie hostiteľ berie len z karty do RAM): potom druhá
    /// obrazovka pod a druhý rad nad. Bez tých, čo už sú alebo sú vypýtané; nič nemení.
    pub fn predcitanie_plagatov(&self) -> Vec<(DruhVod, u64)> {
        let Some(p) = self.polozky() else { return Vec::new() };
        let viditelne = self.viditelne_indexy();
        if viditelne.is_empty() {
            return Vec::new();
        }
        let (n, radov) = (self.roz.stlpcov, self.radov_na_obrazovke());
        let (od, po) = (viditelne.start, viditelne.end);
        let dalej = po..(po + radov * n).min(p.len());
        let nad = od.saturating_sub(n)..od;
        let dalej2 = (po + radov * n).min(p.len())..(po + 2 * radov * n).min(p.len());
        let nad2 = od.saturating_sub(2 * n)..od.saturating_sub(n);
        dalej
            .chain(nad)
            .chain(dalej2)
            .chain(nad2)
            .map(|i| &p[i])
            .filter(|x| x.plagat)
            .map(|x| (self.druh, x.id))
            .filter(|k| !self.plagaty.contains_key(k) && !self.ziadane_plagaty.contains(k))
            .collect()
    }

    /// Plagáty viditeľných kariet, ktoré ešte nie sú – každý raz.
    pub fn potrebne_plagaty(&mut self) -> Vec<(DruhVod, u64)> {
        self.verzia = crate::domov::nova_verzia();
        let Some(p) = self.polozky() else { return Vec::new() };
        let v: Vec<(DruhVod, u64)> = p[self.viditelne_indexy()]
            .iter()
            .filter(|p| p.plagat)
            .map(|p| (self.druh, p.id))
            .filter(|k| !self.plagaty.contains_key(k) && !self.ziadane_plagaty.contains(k))
            .collect();
        self.ziadane_plagaty.extend(v.iter().copied());
        v
    }

    fn karta(&self, i: usize) -> Obdlznik {
        let ro = &self.roz;
        let s = self.stlpec(i);
        Obdlznik::novy((s.x + (s.w - ro.karta_w) / 2.0).round(), s.y, ro.karta_w, ro.karta_h)
    }

    /// H116: stĺpec karty `i` (plagát v jeho strede, názov v celej šírke).
    fn stlpec(&self, i: usize) -> Obdlznik {
        let ro = &self.roz;
        let (rad, s) = (i / ro.stlpcov, i % ro.stlpcov);
        let g = medzera(&self.stupnica);
        let y = ro.mriezka.y + (rad as f32 - self.prvy_rad as f32) * ro.rad_h + ro.karta_h * 0.025 + 12.0;
        Obdlznik::novy(ro.mriezka.x + s as f32 * (ro.stlpec_w + g), y, ro.stlpec_w, ro.karta_h)
    }

    /// Kam karta `i` naozaj kreslí (s textami pod ňou v celom stĺpci): zameraná so zväčšením, rámikom a tieňom.
    fn kresba_karty(&self, i: usize, zamerana: bool) -> Obdlznik {
        let o = self.stlpec(i);
        let d = if zamerana { 56.0 } else { 4.0 };
        Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, self.roz.rad_h + 2.0 * d)
    }

    /// H57: časti poslednej oblasti `prekresli` – zmenené body ležia len v nich (pri pohybe v mriežke stará
    /// a nová karta). Prázdne = celá oblasť. Platí do ďalšej udalosti.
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

    fn posun_do_pohladu(&mut self) {
        let n = self.roz.stlpcov;
        let rad = self.polozka_i / n;
        let radov = self.radov_na_obrazovke();
        if rad < self.prvy_rad {
            self.prvy_rad = rad;
        } else if rad >= self.prvy_rad + radov {
            self.prvy_rad = rad + 1 - radov;
        }
        let m = ((self.roz.kategorie.h / self.roz.riadok_kategorie).floor() as usize).max(1);
        if self.kat_i < self.prva_kat {
            self.prva_kat = self.kat_i;
        } else if self.kat_i >= self.prva_kat + m {
            self.prva_kat = self.kat_i + 1 - m;
        }
    }

    fn cela(&self) -> Option<Obdlznik> {
        Some(Obdlznik::novy(0.0, 0.0, self.stupnica.sirka_plochy, H))
    }

    fn rozsir(o: Obdlznik) -> Obdlznik {
        let d = 56.0;
        Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, o.h + 2.0 * d)
    }

    /// Mriežka s rámikom a zväčšením zameranej karty až po spodok obrazovky (naznačený rad za okrajom).
    fn oblast_mriezky(&self) -> Option<Obdlznik> {
        let o = Self::rozsir(self.roz.mriezka);
        Some(Obdlznik::novy(o.x, o.y, o.w, H - o.y))
    }

    fn oblast_kategorii(&self) -> Option<Obdlznik> {
        let o = self.roz.kategorie;
        Some(Obdlznik::novy(o.x - 16.0, o.y - 16.0, o.w + 32.0, o.h + 32.0))
    }

    fn oblast_zaloziek(&self) -> Option<Obdlznik> {
        let ro = &self.roz;
        Some(Obdlznik::novy(0.0, ro.zalozky_y - 24.0, self.stupnica.sirka_plochy, ro.zalozky_h + 48.0))
    }

    fn spoj(a: Option<Obdlznik>, b: Option<Obdlznik>) -> Option<Obdlznik> {
        match (a, b) {
            (Some(a), Some(b)) => Some(a.spoj(&b)),
            (a, None) => a,
            (None, b) => b,
        }
    }

    fn pole_hladania(&self) -> Pole {
        Pole {
            nadpis: if self.druh == DruhVod::Filmy {
                "iptv.vod.hladat_film"
            } else {
                "iptv.vod.hladat_serial"
            },
            navod: Some("iptv.stanice.hladat_navod"),
            napoveda: None,
            klavesnica: DruhKlavesnice::Text,
            skryte: false,
            povinne: true,
            udaje: false,
            potvrdit: "iptv.stanice.hladat",
            spat: "s3.spat_zrusit",
        }
    }

    fn otvor_kategoriu(&mut self, p: PolozkaKategorii) -> OdozvaVod {
        if p == PolozkaKategorii::Hladat {
            // H437: slovník mien načítaných filmov a seriálov – číslice ovládača píšu prediktívne (voľba)
            let slovnik = crate::pisanie::Slovnik::novy(
                self.nacitane.values().filter_map(|n| n.as_ref().ok()).flatten().map(|p| p.meno.as_str()),
            );
            self.hladanie = Some(Box::new(
                ZadanieTextu::nove(self.stupnica, self.pole_hladania(), None)
                    .so_slovnikom(std::sync::Arc::new(slovnik))
                    .s_vychodom_vlavo(),
            ));
            return OdozvaVod { prikaz: None, prekresli: self.cela() };
        }
        // chyba: znova otvorená kategória sa načíta znova
        if let Some(z) = self.ziadost(p)
            && matches!(self.nacitane.get(&z), Some(Err(())))
        {
            self.nacitane.remove(&z);
            self.ziadane.remove(&z);
        }
        if let PolozkaKategorii::Oblubene(d) = p {
            // H202: Obľúbené filmy · Obľúbené seriály – iný druh (kategórie Filmov a Seriálov ostávajú)
            if d != self.druh {
                self.druh = d;
                self.zalozka_i = d.index() + 1;
                self.polozka_i = 0;
                self.prvy_rad = 0;
            }
        } else if p != self.aktivna_kategoria() {
            self.aktivna[self.druh.index()] = p;
            self.polozka_i = 0;
            self.prvy_rad = 0;
        }
        if self.pocet() > 0 {
            self.zona = ZonaVod::Mriezka;
        }
        self.posun_do_pohladu();
        OdozvaVod { prikaz: None, prekresli: self.cela() }
    }

    fn zamer_aktivnu(&mut self) {
        let a = self.aktivna_kategoria();
        self.kat_i = self.polozky_kategorii().iter().position(|&p| p == a).unwrap_or(0);
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostVod) -> OdozvaVod {
        self.verzia = crate::domov::nova_verzia();
        self.casti.clear();
        let nic = OdozvaVod::default();
        match u {
            UdalostVod::Kluc(k) if self.hladanie.is_some() => {
                let z = self.hladanie.as_mut().expect("hľadanie");
                match z.udalost(UdalostZadania::Kluc(k)) {
                    // H70 (vlastník 7. 12. 21:01): ◀ na ľavom okraji klávesnice zavrie hľadanie – zameranie na Hľadať
                    // v stĺpci kategórií (vľavo od obsahu)
                    OdozvaZadania::Nic if k == Kluc::Vlavo => {
                        self.hladanie = None;
                        self.zona = ZonaVod::Kategorie;
                        if let Some(i) =
                            self.polozky_kategorii().iter().position(|&p| p == PolozkaKategorii::Hladat)
                        {
                            self.kat_i = i;
                        }
                        self.posun_do_pohladu();
                        OdozvaVod { prikaz: None, prekresli: self.cela() }
                    }
                    OdozvaZadania::Nic => nic,
                    OdozvaZadania::Prekresli(o) => OdozvaVod { prikaz: None, prekresli: Some(o) },
                    OdozvaZadania::Hotovo(t) => {
                        self.hladanie = None;
                        self.vysledky[self.druh.index()] = Some(None);
                        self.aktivna[self.druh.index()] = PolozkaKategorii::Vysledky;
                        self.polozka_i = 0;
                        self.prvy_rad = 0;
                        self.zona = ZonaVod::Kategorie;
                        self.zamer_aktivnu();
                        self.posun_do_pohladu();
                        OdozvaVod { prikaz: Some(PrikazVod::Hladaj(self.druh, t)), prekresli: self.cela() }
                    }
                    OdozvaZadania::Spat => {
                        self.hladanie = None;
                        OdozvaVod { prikaz: None, prekresli: self.cela() }
                    }
                }
            }
            UdalostVod::Kluc(k) => self.kluc(k),
            UdalostVod::Polozky { ziadost, polozky } => {
                self.ziadane.remove(&ziadost);
                let aktivna = self.ziadost(self.aktivna_kategoria()) == Some(ziadost.clone());
                self.nacitane.insert(ziadost, Ok(polozky));
                if !aktivna {
                    return nic;
                }
                self.polozka_i = self.polozka_i.min(self.pocet().saturating_sub(1));
                self.posun_do_pohladu();
                self.prekresli_obsah()
            }
            UdalostVod::Chyba(ziadost) => {
                self.ziadane.remove(&ziadost);
                let aktivna = self.ziadost(self.aktivna_kategoria()) == Some(ziadost.clone());
                self.nacitane.insert(ziadost, Err(()));
                if aktivna { self.prekresli_obsah() } else { nic }
            }
            UdalostVod::Plagat(druh, id, p) => {
                self.ziadane_plagaty.remove(&(druh, id));
                self.plagaty.insert((druh, id), p);
                let viditelne: BTreeSet<(DruhVod, u64)> = self
                    .polozky()
                    .map(|p| p[self.viditelne_indexy()].iter().map(|p| (self.druh, p.id)).collect())
                    .unwrap_or_default();
                if self.plagaty.len() > NAJVIAC_PLAGATOV {
                    self.plagaty.retain(|k, _| viditelne.contains(k));
                }
                if viditelne.contains(&(druh, id)) && self.hladanie.is_none() {
                    OdozvaVod { prikaz: None, prekresli: self.oblast_mriezky() }
                } else {
                    nic
                }
            }
            UdalostVod::Vysledky(druh, v) => {
                self.vysledky[druh.index()] = Some(Some(v));
                if druh != self.druh || self.aktivna_kategoria() != PolozkaKategorii::Vysledky {
                    return nic;
                }
                self.polozka_i = 0;
                self.prvy_rad = 0;
                self.prekresli_obsah()
            }
        }
    }

    /// Prekreslenie po nových údajoch: mriežka a zoznam kategórií (počty, hlásenie pri jednom stĺpci).
    fn prekresli_obsah(&self) -> OdozvaVod {
        if self.hladanie.is_some() {
            return OdozvaVod::default();
        }
        OdozvaVod { prikaz: None, prekresli: self.cela() }
    }

    fn kluc(&mut self, k: Kluc) -> OdozvaVod {
        let nic = OdozvaVod::default();
        let n = self.roz.stlpcov;
        match self.zona {
            ZonaVod::Zalozky => match k {
                Kluc::Vlavo if self.zalozka_i > self.prva_zalozka() => {
                    self.zalozka_i -= 1;
                    OdozvaVod { prikaz: None, prekresli: self.oblast_zaloziek() }
                }
                Kluc::Vpravo if self.zalozka_i + 1 < ZALOZKY.len() => {
                    self.zalozka_i += 1;
                    OdozvaVod { prikaz: None, prekresli: self.oblast_zaloziek() }
                }
                // Živé: späť do zoznamu staníc (hostiteľ zavrie knižnicu)
                Kluc::Ok if ZALOZKY[self.zalozka_i].0.is_none() => {
                    OdozvaVod { prikaz: Some(PrikazVod::Zavriet), prekresli: None }
                }
                Kluc::Ok if ZALOZKY[self.zalozka_i].0 != Some(self.druh) => {
                    self.druh = ZALOZKY[self.zalozka_i].0.unwrap_or(self.druh);
                    self.polozka_i = 0;
                    self.prvy_rad = 0;
                    self.prva_kat = 0;
                    self.zamer_aktivnu();
                    self.posun_do_pohladu();
                    OdozvaVod { prikaz: None, prekresli: self.cela() }
                }
                Kluc::Dole => {
                    self.zona = if self.pocet() > 0 { ZonaVod::Mriezka } else { ZonaVod::Kategorie };
                    if self.zona == ZonaVod::Kategorie {
                        self.zamer_aktivnu();
                    }
                    OdozvaVod { prikaz: None, prekresli: self.cela() }
                }
                Kluc::Spat => OdozvaVod { prikaz: Some(PrikazVod::Zavriet), prekresli: None },
                _ => nic,
            },
            ZonaVod::Kategorie => {
                let pk = self.polozky_kategorii();
                match k {
                    Kluc::Hore if self.kat_i == 0 => {
                        self.zona = ZonaVod::Zalozky;
                        self.zalozka_i = self.druh.index() + 1;
                        OdozvaVod {
                            prikaz: None,
                            prekresli: Self::spoj(self.oblast_zaloziek(), self.oblast_kategorii()),
                        }
                    }
                    Kluc::Hore => {
                        self.kat_i -= 1;
                        self.posun_do_pohladu();
                        OdozvaVod { prikaz: None, prekresli: self.oblast_kategorii() }
                    }
                    Kluc::Dole if self.kat_i + 1 < pk.len() => {
                        self.kat_i += 1;
                        self.posun_do_pohladu();
                        OdozvaVod { prikaz: None, prekresli: self.oblast_kategorii() }
                    }
                    Kluc::Vpravo if self.roz.dva_stlpce && self.pocet() > 0 => {
                        self.zona = ZonaVod::Mriezka;
                        OdozvaVod {
                            prikaz: None,
                            prekresli: Self::spoj(self.oblast_kategorii(), self.oblast_mriezky()),
                        }
                    }
                    Kluc::Ok => self.otvor_kategoriu(pk[self.kat_i]),
                    Kluc::Spat if !self.roz.dva_stlpce && self.pocet() > 0 => {
                        self.zona = ZonaVod::Mriezka;
                        OdozvaVod { prikaz: None, prekresli: self.cela() }
                    }
                    Kluc::Spat => OdozvaVod { prikaz: Some(PrikazVod::Zavriet), prekresli: None },
                    _ => nic,
                }
            }
            ZonaVod::Mriezka => {
                let pocet = self.pocet();
                let i = self.polozka_i;
                let presun = |s: &mut Self, ni: usize| {
                    let (stara, prvy) = (s.polozka_i, s.prvy_rad);
                    s.polozka_i = ni;
                    s.posun_do_pohladu();
                    if s.prvy_rad != prvy {
                        return OdozvaVod { prikaz: None, prekresli: s.oblast_mriezky() };
                    }
                    // H57: bez posunu len stará a nová karta (s rezervou na zväčšenie, tieň a texty)
                    let (a, b) = (s.kresba_karty(stara, true), s.kresba_karty(ni, true));
                    s.casti = vec![a, b];
                    OdozvaVod { prikaz: None, prekresli: Some(a.spoj(&b)) }
                };
                match k {
                    Kluc::Vpravo if i + 1 < pocet && !(i + 1).is_multiple_of(n) => presun(self, i + 1),
                    Kluc::Vlavo if !i.is_multiple_of(n) => presun(self, i - 1),
                    Kluc::Vlavo => {
                        self.zona = ZonaVod::Kategorie;
                        self.zamer_aktivnu();
                        self.posun_do_pohladu();
                        let o = if self.roz.dva_stlpce {
                            Self::spoj(self.oblast_kategorii(), self.oblast_mriezky())
                        } else {
                            self.cela()
                        };
                        OdozvaVod { prikaz: None, prekresli: o }
                    }
                    Kluc::Dole if i + n < pocet => presun(self, i + n),
                    // posledný rad nie je plný: na poslednú kartu
                    Kluc::Dole if i / n < (pocet.saturating_sub(1)) / n => presun(self, pocet - 1),
                    Kluc::Hore if i >= n => presun(self, i - n),
                    Kluc::Hore => {
                        self.zona = ZonaVod::Zalozky;
                        self.zalozka_i = self.druh.index() + 1;
                        OdozvaVod {
                            prikaz: None,
                            prekresli: Self::spoj(self.oblast_zaloziek(), self.oblast_mriezky()),
                        }
                    }
                    Kluc::Ok if pocet > 0 => OdozvaVod {
                        prikaz: Some(PrikazVod::Otvor(self.druh, self.polozky().expect("položky")[i].id)),
                        prekresli: None,
                    },
                    // H202 (vlastník 10. 12. 19:59): ☰ (Ponuka) pridá titul do Obľúbených alebo ho z nich odoberie
                    Kluc::Ponuka if pocet > 0 => self.prepni_oblubeny(i),
                    // napísané písmeno (alebo číslica ako na telefóne) skočí na ďalší titul, ktorý ním začína
                    // (vlastník 6. 12., `tv::zoznam`)
                    k if pocet > 0 && crate::zoznam::je_skok(k) => {
                        let mena = self.polozky().unwrap_or_default().iter().map(|p| p.meno.as_str());
                        match crate::zoznam::skok(mena, i, k) {
                            Some(ni) if ni != i => presun(self, ni),
                            _ => nic,
                        }
                    }
                    // H41: o stranu (CH±, Page Up / Page Down – rady na obrazovke × stĺpce) a prvý / posledný
                    // titul (Home / End) – `tv::zoznam`
                    k if crate::zoznam::je_presun(k) => {
                        match crate::zoznam::presun(k, i, pocet, self.radov_na_obrazovke() * n) {
                            Some(ni) if ni != i => presun(self, ni),
                            _ => nic,
                        }
                    }
                    Kluc::Spat => OdozvaVod { prikaz: Some(PrikazVod::Zavriet), prekresli: None },
                    _ => nic,
                }
            }
        }
    }

    fn text_kategorie(&self, j: texty::Jazyk, p: PolozkaKategorii) -> String {
        match p {
            PolozkaKategorii::Hladat => texty::text(j, "iptv.stanice.hladat").to_string(),
            PolozkaKategorii::Vysledky => match &self.vysledky[self.druh.index()] {
                Some(Some(v)) => format!("{} ({})", texty::text(j, "iptv.stanice.vysledky"), v.len()),
                _ => texty::text(j, "iptv.stanice.vysledky").to_string(),
            },
            PolozkaKategorii::Vsetky => texty::text(j, "iptv.stanice.vsetky").to_string(),
            PolozkaKategorii::Kategoria(i) => self.kategorie()[i].meno.clone(),
            // H202: v stĺpci (pod menu Obľúbené filmy a seriály) krátko – Filmy · Seriály; nadpis celý
            // ([`KniznicaVod::nadpis_kategorie`])
            PolozkaKategorii::Oblubene(DruhVod::Filmy) => texty::text(j, "iptv.vod.filmy").to_string(),
            PolozkaKategorii::Oblubene(DruhVod::Serialy) => texty::text(j, "iptv.vod.serialy").to_string(),
        }
    }

    /// Hlásenie pri prázdnej mriežke.
    fn text_prazdnej(&self) -> &'static str {
        match self.aktivna_kategoria() {
            PolozkaKategorii::Vysledky => match &self.vysledky[self.druh.index()] {
                Some(Some(_)) => "iptv.stanice.nic",
                _ => "iptv.stanice.hladam",
            },
            // H202: prázdne Obľúbené – ako ich pridať
            PolozkaKategorii::Oblubene(_) if matches!(self.polozky(), Some([])) => "iptv.vod.ziadne_oblubene",
            p => match self.ziadost(p).and_then(|z| self.nacitane.get(&z)) {
                Some(Ok(_)) => "iptv.stanice.nic",
                Some(Err(())) => "iptv.vod.chyba",
                None => "s3.detail.nacitavam",
            },
        }
    }

    /// Obdĺžniky záložiek (podľa šírky textov v jazyku `j`).
    /// Prvá záložka (Živé len pri `so_zivymi`).
    fn prva_zalozka(&self) -> usize {
        if self.zive { 0 } else { 1 }
    }

    /// Obdĺžniky záložiek (index v `ZALOZKY`, obdĺžnik); Živé len pri `so_zivymi`.
    fn zalozky(&self, k: &Kreslic, j: texty::Jazyk) -> Vec<(usize, Obdlznik)> {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let mut x = self.stupnica.akcia_x();
        (self.prva_zalozka()..ZALOZKY.len())
            .map(|i| {
                let w = k.sirka(texty::text(j, ZALOZKY[i].1), st.text) + 2.0 * r(28.0);
                let o = Obdlznik::novy(x, ro.zalozky_y, w, ro.zalozky_h);
                x += w + r(16.0);
                (i, o)
            })
            .collect()
    }

    /// Záložka Živé vľavo od Filmov a Seriálov (vstup zo zoznamu staníc, I4): OK na nej = [`PrikazVod::Zavriet`].
    pub fn so_zivymi(mut self) -> KniznicaVod {
        self.zive = true;
        self
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        self.kresli_s(v, mierka, None)
    }

    fn kresli_s(&self, v: &Vzhlad, mierka: f32, oblast: Option<&[Obdlznik]>) -> Kreslic {
        let mut k = Kreslic::novy(self.stupnica.sirka_plochy, H, mierka, v.tema.okolie);
        self.kresli_s_do(&mut k, v, oblast);
        k
    }

    /// H57 (A 7483156962 bod 6): nakreslí obrazovku do kresliča `k` (jeho mierka) – plátno a písmo (pamäť znakov) sa
    /// znova použijú, nová pamäť len pri inom rozmere. Bod po bode ako [`Self::kresli`].
    pub fn kresli_do(&self, k: &mut Kreslic, v: &Vzhlad) {
        k.priprav(self.stupnica.sirka_plochy, H, v.tema.okolie);
        self.kresli_s_do(k, v, None);
    }

    /// H57: ako [`Self::kresli_casti`], ale do kresliča `k` (bez novej pamäte).
    pub fn kresli_casti_do(
        &self,
        k: &mut Kreslic,
        v: &Vzhlad,
        casti: &[Obdlznik],
    ) -> Vec<(Obdlznik, Platno)> {
        k.priprav(self.stupnica.sirka_plochy, H, v.tema.okolie);
        self.kresli_s_do(k, v, Some(casti));
        casti.iter().map(|&o| crate::kreslenie::vyrez(k, o)).collect()
    }

    /// `oblast` = kresliť len prvky, ktoré do nej zasahujú (zvyšok plátna je len pozadie).
    fn kresli_s_do(&self, k: &mut Kreslic, v: &Vzhlad, oblast: Option<&[Obdlznik]>) {
        if let Some(z) = &self.hladanie {
            z.kresli_namiesto(k, v, oblast);
            return;
        }
        let dnu = |r: Obdlznik| oblast.is_none_or(|o| o.iter().any(|o| o.prekryva(&r)));
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        prvky_tv::pozadie_domova(k, t, PozadieDomova::Farebne, None, st.okraje);
        // záložky: vybraná s pásikom pod textom, zameraná s akcentovou výplňou a rámikom
        let zal = self.zalozky(k, j);
        let v_zalozkach = self.oblast_zaloziek().is_some_and(dnu);
        for &(i, o) in zal.iter().filter(|_| v_zalozkach) {
            let (druh, kl) = ZALOZKY[i];
            let zamerana = self.zona == ZonaVod::Zalozky && i == self.zalozka_i;
            if zamerana {
                k.obdlznik(o.x, o.y, o.w, o.h, r(12.0), zmiesaj(t.plocha_vyssia, t.akcent, 70));
            }
            let z = zakladna_v_strede(o.y, o.h, st.text);
            k.text_v_strede(texty::text(j, kl), o.x, o.w, z, st.text, t.text);
            if druh == Some(self.druh) {
                let w = k.sirka(texty::text(j, kl), st.text);
                k.obdlznik(o.x + (o.w - w) / 2.0, o.y + o.h - r(10.0), w, r(4.0), r(2.0), t.akcent);
            }
            if zamerana {
                prvky_tv::zameranie(k, t, o.x, o.y, o.w, o.h, r(12.0));
            }
        }
        // vpravo meno zdroja a aktívna kategória (čo sa zmestí)
        let x1 = self.stupnica.sirka_plochy - self.stupnica.akcia_x();
        let posledna = zal.last().map_or(self.stupnica.akcia_x(), |(_, o)| o.x + o.w);
        let volne = x1 - posledna - r(48.0);
        let kat = self.nadpis_kategorie(j);
        // H452: zdroj bez menovky (adresa servera sa na TV neukazuje) – len kat, bez „ · “ na začiatku
        let so_zdrojom =
            if self.u.zdroj.is_empty() { String::new() } else { format!("{} · {kat}", self.u.zdroj) };
        let vpravo = [so_zdrojom, kat, self.u.zdroj.clone()]
            .into_iter()
            .find(|s| !s.is_empty() && k.sirka(s, st.text) <= volne);
        if let Some(s) = vpravo.filter(|_| v_zalozkach) {
            k.text_vpravo(
                &s,
                x1,
                zakladna_v_strede(ro.zalozky_y, ro.zalozky_h, st.text),
                st.text,
                t.text_druhy,
            );
        }
        if (ro.dva_stlpce || self.zona == ZonaVod::Kategorie) && self.oblast_kategorii().is_some_and(dnu) {
            self.kresli_kategorie(k, v);
        }
        if self.vidno_mriezku() {
            self.kresli_mriezku(k, v, &dnu);
        } else if self.pocet() == 0
            && self.aktivna_kategoria() != PolozkaKategorii::Hladat
            && dnu(Obdlznik::novy(
                0.0,
                H - st.akcia_y() - 2.0 * st.text.velkost,
                self.stupnica.sirka_plochy,
                2.0 * st.text.velkost + st.akcia_y(),
            ))
        {
            // jeden stĺpec: hlásenie pod kategóriami
            let h = skrat(k, texty::text(j, self.text_prazdnej()), x1 - self.stupnica.akcia_x(), st.text);
            k.text(
                &h,
                self.stupnica.akcia_x(),
                H - st.akcia_y() + DOLE * st.text.velkost,
                st.text,
                t.text_druhy,
            );
        }
    }

    fn kresli_kategorie(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let mut o = ro.kategorie;
        if !ro.dva_stlpce {
            // pri jednom stĺpci miesto pre hlásenie pod zoznamom
            o.h -= rozstup_riadkov(st.text) + r(16.0);
        }
        k.obdlznik(o.x, o.y, o.w, o.h, r(16.0), zmiesaj(t.okolie, t.plocha, 80));
        let pod = r(10.0);
        let rez = st.kategoria();
        let m = ((o.h / ro.riadok_kategorie).floor() as usize).max(1);
        let aktivna = self.aktivna_kategoria();
        for (n, (i, p)) in
            self.polozky_kategorii().into_iter().enumerate().skip(self.prva_kat).take(m).enumerate()
        {
            let y = o.y + n as f32 * ro.riadok_kategorie;
            let (x, w, h) = (o.x + pod, o.w - 2.0 * pod, ro.riadok_kategorie - r(4.0));
            let zamerana = self.zona == ZonaVod::Kategorie && i == self.kat_i;
            if zamerana {
                k.obdlznik(x, y, w, h, r(12.0), zmiesaj(t.plocha_vyssia, t.akcent, 70));
            }
            if p == aktivna {
                k.obdlznik(x, y + h * 0.2, r(5.0), h * 0.6, r(2.0), t.akcent);
            }
            let txt = skrat(k, &self.text_kategorie(j, p), w - r(32.0), rez);
            k.text(&txt, x + r(16.0), zakladna_v_strede(y, h, rez), rez, t.text);
            if zamerana {
                prvky_tv::zameranie(k, t, x, y, w, h, r(12.0));
            }
        }
    }

    fn kresli_mriezku(&self, k: &mut Kreslic, v: &Vzhlad, dnu: &dyn Fn(Obdlznik) -> bool) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let ro = &self.roz;
        let Some(polozky) = self.polozky().filter(|p| !p.is_empty()) else {
            if !self.oblast_mriezky().is_some_and(dnu) {
                return;
            }
            let mut y = ro.mriezka.y + HORE * st.text.velkost + st.rozmer(12.0);
            for riadok in
                prvky_tv::zalom(k, texty::text(j, self.text_prazdnej()), ro.mriezka.w, st.text).iter().take(2)
            {
                k.text(riadok, ro.mriezka.x, y, st.text, t.text_druhy);
                y += rozstup_riadkov(st.text);
            }
            return;
        };
        let n = ro.stlpcov;
        let vidno = self.radov_na_obrazovke();
        for i in self.viditelne_indexy() {
            let o = self.karta(i);
            let cely = i / n < self.prvy_rad + vidno;
            if !cely && o.y > H - st.akcia_y() {
                continue;
            }
            if !dnu(self.kresba_karty(i, cely && self.zona == ZonaVod::Mriezka && i == self.polozka_i)) {
                continue;
            }
            let p = &polozky[i];
            let rok = p.rok.map(|r| r.to_string());
            let karta = KartaPlagatu {
                obraz: self.plagaty.get(&(self.druh, p.id)).map(|p| p.obrazok()),
                nazov: &p.meno,
                podnazov: rok.as_deref(),
                priebeh: None,
                stitky: [None, None],
                tlmena: false,
            };
            let zamerana = cely && self.zona == ZonaVod::Mriezka && i == self.polozka_i;
            // H116: názov (najviac dva riadky) a rok v celej šírke stĺpca
            let s = self.stlpec(i);
            prvky_tv::karta_plagatu_v_stlpci(
                k,
                t,
                &karta,
                (o.x, o.y, o.w, o.h),
                st.popis,
                texty_karty(st, s.x, s.w),
                zamerana,
                !cely,
            );
            // H202: ★ obľúbeného titulu (ako v knižnici S3 – H190 D2)
            if self.oblubene[self.druh.index()].contains(&p.id) {
                crate::s3::plagat::hviezda_oblubenych(k, t, st, (o.x, o.y, o.w, o.h), zamerana);
            }
        }
        let w = st.rozmer(prvky_tv::SIRKA_POSUVNIKA);
        let vyska = (vidno as f32 * ro.rad_h).min(ro.mriezka.h);
        if dnu(Obdlznik::novy(
            self.stupnica.sirka_plochy - self.stupnica.akcia_x() - w - 4.0,
            ro.mriezka.y - 4.0,
            w + 8.0,
            vyska + 8.0,
        )) {
            prvky_tv::posuvnik(
                k,
                t,
                self.stupnica.sirka_plochy - self.stupnica.akcia_x() - w,
                ro.mriezka.y,
                w,
                vyska,
                self.prvy_rad as f32,
                vidno as f32,
                self.pocet().div_ceil(n) as f32,
            );
        }
    }
}

/// H120: rozloženie vloženej knižnice – mriežka plagátov v obdĺžniku hostiteľa (Živá TV), bez záložiek a zoznamu
/// kategórií (mriežka je vždy viditeľná).
fn rozloz_vlozenu(st: &StupnicaTv, mriezka: Obdlznik) -> Rozlozenie {
    let mut ro = rozloz(st);
    let MriezkaPlagatov { stlpcov, karta_w, karta_h, stlpec_w, rad_h } = mriezka_plagatov(st, mriezka);
    ro.dva_stlpce = true;
    ro.mriezka = mriezka;
    ro.stlpcov = stlpcov;
    ro.karta_w = karta_w;
    ro.karta_h = karta_h;
    ro.stlpec_w = stlpec_w;
    ro.rad_h = rad_h;
    ro
}

/// **H120 (vlastník 8. 12., bod 20): knižnica vložená do Živej TV.** Filmy a Seriály sa ukážu v tej istej obrazovke
/// ako stanice – ľavé menu a stĺpec kategórií (kategórie VOD) kreslí a vybavuje Živá TV ([`super::ZivaTv`]), knižnica
/// len mriežku plagátov vpravo, pohyb v nej, položky a plagáty. ◀ v prvom stĺpci, ▲ v prvom rade a Späť vybaví Živá
/// TV skôr (do stĺpca kategórií), preto ich knižnica nedostane.
impl KniznicaVod {
    /// Vložená knižnica s mriežkou v obdĺžniku `mriezka` (body); zameraná mriežka až po
    /// [`KniznicaVod::zameraj_mriezku`].
    pub fn vlozena(mut self, mriezka: Obdlznik) -> KniznicaVod {
        self.vlozena = true;
        self.zona = ZonaVod::Kategorie;
        self.umiestni_vlozenu(mriezka);
        self
    }

    pub fn je_vlozena(&self) -> bool {
        self.vlozena
    }

    /// Nový obdĺžnik mriežky (menu Živej TV s názvami alebo len ikony) – zameraná karta ostane viditeľná.
    pub fn umiestni_vlozenu(&mut self, mriezka: Obdlznik) {
        self.verzia = crate::domov::nova_verzia();
        self.roz = rozloz_vlozenu(&self.stupnica, mriezka);
        self.posun_do_pohladu();
    }

    /// Zameraná karta (index v mriežke) a počet stĺpcov.
    pub fn poloha(&self) -> (usize, usize) {
        (self.polozka_i, self.roz.stlpcov)
    }

    /// Je zameraná mriežka (karta s rámikom)?
    pub fn mriezka_zamerana(&self) -> bool {
        self.zona == ZonaVod::Mriezka
    }

    /// Zameranie do mriežky (`true`, len keď sú položky) alebo z nej (zameranie v menu alebo stĺpci Živej TV);
    /// `true` = zmena.
    pub fn zameraj_mriezku(&mut self, ano: bool) -> bool {
        let z = if ano && self.pocet() > 0 { ZonaVod::Mriezka } else { ZonaVod::Kategorie };
        if z == self.zona {
            return false;
        }
        self.verzia = crate::domov::nova_verzia();
        self.zona = z;
        true
    }

    /// Druh (Filmy, Seriály) – každý druh má svoju aktívnu kategóriu; prvá karta.
    pub fn nastav_druh(&mut self, d: DruhVod) {
        if d == self.druh {
            return;
        }
        self.verzia = crate::domov::nova_verzia();
        self.druh = d;
        self.zalozka_i = d.index() + 1;
        self.polozka_i = 0;
        self.prvy_rad = 0;
        self.prva_kat = 0;
        self.zamer_aktivnu();
        self.posun_do_pohladu();
    }

    /// Kategórie od hostiteľa (z pamäte, potom zo siete): aktívna kategória ostane podľa id, inak Všetky.
    pub fn nastav_udaje(&mut self, u: UdajeVod) {
        if u == self.u {
            return;
        }
        self.verzia = crate::domov::nova_verzia();
        for d in [DruhVod::Filmy, DruhVod::Serialy] {
            if let PolozkaKategorii::Kategoria(i) = self.aktivna[d.index()] {
                let stare = match d {
                    DruhVod::Filmy => &self.u.kategorie_filmov,
                    DruhVod::Serialy => &self.u.kategorie_serialov,
                };
                let nove = match d {
                    DruhVod::Filmy => &u.kategorie_filmov,
                    DruhVod::Serialy => &u.kategorie_serialov,
                };
                let id = stare.get(i).map(|k| k.id.as_str());
                self.aktivna[d.index()] = nove
                    .iter()
                    .position(|k| Some(k.id.as_str()) == id)
                    .map_or(PolozkaKategorii::Vsetky, PolozkaKategorii::Kategoria);
            }
        }
        self.u = u;
        self.zamer_aktivnu();
    }

    /// Kategória vybraná v stĺpci Živej TV (ako OK v zozname kategórií); Hľadať otvorí klávesnicu.
    pub fn vyber_kategoriu(&mut self, p: PolozkaKategorii) -> OdozvaVod {
        self.verzia = crate::domov::nova_verzia();
        self.casti.clear();
        let o = self.otvor_kategoriu(p);
        self.zamer_aktivnu();
        o
    }

    /// Text položky stĺpca kategórií v jazyku `j`.
    pub fn text_polozky(&self, j: texty::Jazyk, p: PolozkaKategorii) -> String {
        self.text_kategorie(j, p)
    }

    /// Nadpis aktívnej kategórie (hlavička Živej TV) – **H202:** pri obľúbených „Obľúbené filmy“ / „Obľúbené
    /// seriály“, inak ako v stĺpci.
    pub fn nadpis_kategorie(&self, j: texty::Jazyk) -> String {
        match self.aktivna_kategoria() {
            PolozkaKategorii::Oblubene(DruhVod::Filmy) => {
                texty::text(j, "iptv.vod.oblubene_filmy").to_string()
            }
            PolozkaKategorii::Oblubene(DruhVod::Serialy) => {
                texty::text(j, "iptv.vod.oblubene_serialy").to_string()
            }
            p => self.text_kategorie(j, p),
        }
    }

    /// Počet titulov kategórie, ak je načítaná (Hľadať nemá).
    pub fn pocet_polozky(&self, p: PolozkaKategorii) -> Option<u32> {
        let n = match p {
            PolozkaKategorii::Hladat => return None,
            // H202: počet obľúbených je známy hneď (aj pred načítaním titulov)
            PolozkaKategorii::Oblubene(d) => self
                .nacitane
                .get(&ziadost_oblubenych(d))
                .and_then(|x| x.as_ref().ok())
                .map_or(self.oblubene[d.index()].len(), Vec::len),
            PolozkaKategorii::Vysledky => self.vysledky[self.druh.index()].as_ref()?.as_ref()?.len(),
            p => self.nacitane.get(&self.ziadost(p)?)?.as_ref().ok()?.len(),
        };
        u32::try_from(n).ok()
    }

    /// Počet titulov aktívnej kategórie (`None` = načítava sa alebo chyba).
    pub fn pocet_titulov(&self) -> Option<usize> {
        self.polozky().map(<[PolozkaVod]>::len)
    }

    /// Meno zdroja (hlavička Živej TV).
    pub fn zdroj(&self) -> &str {
        &self.u.zdroj
    }

    /// **H202:** obľúbené tituly od hostiteľa (druh, id v poradí pridania; z karty). Načítané zoznamy obľúbených sa
    /// pri zmene vypýtajú znova.
    pub fn nastav_oblubene(&mut self, v: &[(DruhVod, u64)]) {
        let mut nove: [Vec<u64>; 2] = [Vec::new(), Vec::new()];
        for &(d, id) in v {
            if !nove[d.index()].contains(&id) {
                nove[d.index()].push(id);
            }
        }
        if nove == self.oblubene {
            return;
        }
        self.verzia = crate::domov::nova_verzia();
        for d in [DruhVod::Filmy, DruhVod::Serialy] {
            if nove[d.index()] != self.oblubene[d.index()] {
                let z = ziadost_oblubenych(d);
                self.nacitane.remove(&z);
                self.ziadane.remove(&z);
            }
        }
        self.oblubene = nove;
    }

    /// H202: je titul v Obľúbených?
    pub fn je_oblubeny(&self, d: DruhVod, id: u64) -> bool {
        self.oblubene[d.index()].contains(&id)
    }

    /// H202: počet obľúbených titulov druhu `d`.
    pub fn pocet_oblubenych(&self, d: DruhVod) -> usize {
        self.oblubene[d.index()].len()
    }

    /// H202: zobrazenie Obľúbené filmy a seriály (ľavé menu IPTV)?
    pub fn len_oblubene(&self) -> bool {
        self.len_oblubene
    }

    /// H202: zobrazenie Obľúbené filmy a seriály (`true`) alebo Filmy či Seriály s kategóriami zdroja; prvá karta.
    pub fn nastav_len_oblubene(&mut self, ano: bool) {
        if ano == self.len_oblubene {
            return;
        }
        self.verzia = crate::domov::nova_verzia();
        self.len_oblubene = ano;
        self.hladanie = None;
        self.polozka_i = 0;
        self.prvy_rad = 0;
        self.prva_kat = 0;
        self.zamer_aktivnu();
        self.posun_do_pohladu();
    }

    /// H202: ☰ na plagáte `i` – titul do Obľúbených alebo preč. V zobrazení obľúbených odobratý titul hneď zmizne;
    /// pridaný sa v ňom ukáže pri ďalšom otvorení (zoznam sa vypýta znova). Inak sa prekreslí len karta (★).
    fn prepni_oblubeny(&mut self, i: usize) -> OdozvaVod {
        let Some(id) = self.polozky().and_then(|p| p.get(i)).map(|p| p.id) else {
            return OdozvaVod::default();
        };
        let d = self.druh;
        let v = &mut self.oblubene[d.index()];
        let pridat = !v.contains(&id);
        if pridat {
            v.push(id);
        } else {
            v.retain(|&x| x != id);
        }
        let z = ziadost_oblubenych(d);
        let prikaz = Some(PrikazVod::Oblubeny(d, id, pridat));
        if pridat {
            self.nacitane.remove(&z);
            self.ziadane.remove(&z);
            return OdozvaVod { prikaz, prekresli: Some(self.kresba_karty(i, true)) };
        }
        if let Some(Ok(p)) = self.nacitane.get_mut(&z) {
            p.retain(|x| x.id != id);
        }
        if self.aktivna_kategoria() != PolozkaKategorii::Oblubene(d) {
            return OdozvaVod { prikaz, prekresli: Some(self.kresba_karty(i, true)) };
        }
        self.polozka_i = self.polozka_i.min(self.pocet().saturating_sub(1));
        self.posun_do_pohladu();
        OdozvaVod { prikaz, prekresli: self.cela() }
    }

    /// Oblasť mriežky s rámikom a zväčšením zameranej karty (prekreslenie obsahu).
    pub fn oblast_vlozenej(&self) -> Obdlznik {
        self.oblast_mriezky().unwrap_or_else(|| Obdlznik::novy(0.0, 0.0, self.stupnica.sirka_plochy, H))
    }

    /// Nakreslí len mriežku plagátov (s posuvníkom a hlásením prázdnej kategórie) – prvky, ktoré zasahujú do
    /// `dnu`; pozadie, menu, stĺpec a hlavičku kreslí Živá TV.
    pub fn kresli_vlozenu(&self, k: &mut Kreslic, v: &Vzhlad, dnu: &dyn Fn(Obdlznik) -> bool) {
        if self.hladanie.is_none() {
            self.kresli_mriezku(k, v, dnu);
        }
    }
}

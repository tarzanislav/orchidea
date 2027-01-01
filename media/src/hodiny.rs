//! **Hodiny prehrávania a synchronizácia obrazu** (R305, etapa L6).
//!
//! **Zdroj času je zvukové zariadenie** – zvuk hrá svojím kryštálom bez prevzorkovania a obraz sa mu prispôsobí
//! opakovaním alebo vynechaním snímky.
//!
//! [`HodinyPrehravania`]: z meraní zariadenia ([`MeranieZvuku`] – odovzdané rámce `n`, ešte nezahrané `d`,
//! monotónny čas `t`) vychádza čas média `z = začiatok + (n − d) · 10⁹ / f` (presne v `i128`). Priamka `z(t)` sa
//! odhaduje **váženými najmenšími štvorcami s exponenciálnym zabúdaním (τ = 120 s)**; sklon (pomer kryštálu zvuku
//! a monotónnych hodín) je ohraničený na 1 ± 500 ppm. Dlhé okno je nutné: pri chvení časových značiek ±10 ms by
//! okno 8 s dalo šum sklonu ≈ ±450 ppm (simulácia L6), τ = 120 s dá ≈ ±8 ppm a chybu času pod 2 ms. Náhlu
//! **zmenu posunu** (8 po sebe idúcich odchýlok rovnakého znamienka, priemer nad 15 ms) zachytí posun priamky.
//! **Zverejnený čas je spojitý a monotónny:** rozdiel medzi zverejnenou priamkou a odhadom sa dorovná zmenou
//! sklonu najviac o 0,5 % (≈ 5 ms za sekundu); skokom len pri dvoch po sebe idúcich odchýlkach nad 100 ms
//! (podtečenie, chyba) s hlásením – jedno odľahlé meranie sa zahodí. Pauza čas zastaví; bez zvuku bežia monotónne
//! hodiny.
//!
//! **H111 – hladovanie zvuku:** keď zariadenie dohrá všetko, čo dostalo, a ďalší zvuk nie je (živý prúd, výpadok
//! zvuku), jadro prehrávania prepne hodiny na monotónne od zverejneného času ([`HodinyPrehravania::zacni_hlad`]) –
//! merania zariadenia sa nepoužijú (stojace zariadenie by čas zastavilo, po podtečení by ho počítadlo rámcov vrátilo
//! späť o celý výpadok). Keď zvuk príde, dostane novú kotvu ([`HodinyPrehravania::znova_zvuk`]: čas média prvého
//! nového rámca a počet rámcov zariadenia pred ním) a hodiny ho **prevezmú** pri prvom meraní, v ktorom zariadenie
//! už hrá nové rámce – dovtedy bežia monotónne ďalej.
//!
//! [`Synchronizacia`]: pri každom obnovení displeja ([`Obnova`]) je cieľ `c = hodiny(t_v) + oneskorenie obrazu`;
//! zobrazí sa snímka s najväčším `pts ≤ c + P/2`, staršie sa vynechajú, inak ostáva predošlá. **Hysterézia ±P/8**
//! platí len proti udalosti opačnej k poslednej (po opakovaní treba na skrátenie či vynechanie rezervu +P/8, po
//! skrátení sa opakovanie odvráti už pri rezerve −P/8) – kadencia pri hranici nebliká a okno fázy ostáva súmerné,
//! priemerná odchýlka ≈ 0 (súmerná hysterézia pri pomalom posune fázy posúva priemer o P/8 – zistené simuláciou).
//! Odchýlka nástupu snímky voči zvuku je najviac P/2 + P/8 + chyba hodín.

use crate::r5::{MeranieZvuku, Obnova};
use std::collections::VecDeque;

/// Časová konštanta zabúdania pri odhade priamky.
pub const TAU_NS: f64 = 120e9;
/// Zmena posunu: počet odchýlok rovnakého znamienka a najmenší priemer.
pub const ZMENA_MERANI: usize = 8;
pub const ZMENA_NS: f64 = 15e6;
/// Najväčšia odchýlka sklonu od 1 (kryštály bývajú ±50–100 ppm).
pub const NAJVIAC_PPM: f64 = 500.0;
/// Najväčšia zmena sklonu pri dorovnávaní (0,5 %).
pub const DOROVNANIE: f64 = 0.005;
/// Rozdiel, nad ktorým sa čas nastaví skokom.
pub const SKOK_NS: i64 = 100_000_000;

/// Režim hodín prehrávania.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RezimHodin {
    /// Čaká sa na prvé meranie zvuku.
    Caka,
    /// Čas podľa zvuku.
    Zvuk,
    /// Bez zvuku: monotónne hodiny.
    Monotonne,
    /// H111: zvuk hladuje (zariadenie dohralo, čo dostalo) – monotónne hodiny, merania sa nepoužijú.
    Hlad,
    /// H111: zvuk sa po hladovaní vrátil (nová kotva) – monotónne hodiny, kým zariadenie nezačne hrať nové rámce.
    Prevzatie,
}

use RezimHodin as Rezim;

/// Hodiny prehrávania (iné meno ako `jadro::Hodiny` denníka zmien).
#[derive(Debug, Clone)]
pub struct HodinyPrehravania {
    frekvencia: u32,
    zaciatok_ns: i64,
    /// H111: rámce zariadenia pred rámcom s časom `zaciatok_ns` (po hladovaní; inak 0).
    kotva_ramcov: u64,
    rezim: Rezim,
    /// Odhad priamky: kotva (t, z) prvého merania, vážený počet, priemery a kovariancie voči kotve.
    kotva: (i64, i64),
    vaha: f64,
    priemer_t: f64,
    priemer_z: f64,
    ctt: f64,
    ctz: f64,
    posledne_t: i64,
    /// Odchýlky posledných meraní od priamky (zmena posunu) a čakajúci skok.
    odchylky: VecDeque<f64>,
    cakajuci_skok: Option<f64>,
    /// Zverejnená priamka: v čase `ref_t` hodnota `ref_m`, sklon `sklon`.
    ref_t: i64,
    ref_m: i64,
    sklon: f64,
    /// Odhadnutý pomer kryštálov (sklon priamky meraní).
    pomer: f64,
    /// Pauza: zastavený čas média.
    zastavene: Option<i64>,
    skokov: u64,
    /// H111: odchýlka času zvuku od monotónnych hodín pri poslednom prevzatí (ns), kým si ju nikto nevezme.
    prevzatie: Option<i64>,
}

impl HodinyPrehravania {
    /// Hodiny podľa zvukového zariadenia s frekvenciou `frekvencia`; `zaciatok_ns` = čas média prvého rámca, ktorý
    /// sa zariadeniu odovzdal (po posune nový začiatok cez [`HodinyPrehravania::posun`]).
    pub fn zo_zvuku(frekvencia: u32, zaciatok_ns: i64) -> HodinyPrehravania {
        HodinyPrehravania {
            frekvencia: frekvencia.max(1),
            zaciatok_ns,
            kotva_ramcov: 0,
            rezim: Rezim::Caka,
            kotva: (0, 0),
            vaha: 0.0,
            priemer_t: 0.0,
            priemer_z: 0.0,
            ctt: 0.0,
            ctz: 0.0,
            posledne_t: 0,
            odchylky: VecDeque::new(),
            cakajuci_skok: None,
            ref_t: 0,
            ref_m: zaciatok_ns,
            sklon: 1.0,
            pomer: 1.0,
            zastavene: None,
            skokov: 0,
            prevzatie: None,
        }
    }

    /// Hodiny bez zvuku: čas média `zaciatok_ns` v monotónnom čase `t`, ďalej rýchlosťou 1.
    pub fn monotonne(zaciatok_ns: i64, t: i64) -> HodinyPrehravania {
        let mut h = HodinyPrehravania::zo_zvuku(1, zaciatok_ns);
        h.rezim = Rezim::Monotonne;
        h.ref_t = t;
        h
    }

    /// Nový začiatok po posune v súbore (počítadlo rámcov zariadenia začína znova od 0).
    pub fn posun(&mut self, zaciatok_ns: i64, t: i64) {
        self.zaciatok_ns = zaciatok_ns;
        self.kotva_ramcov = 0;
        self.vaha = 0.0;
        self.ref_t = t;
        self.ref_m = zaciatok_ns;
        self.sklon = 1.0;
        if self.zastavene.is_some() {
            self.zastavene = Some(zaciatok_ns);
        }
        if matches!(self.rezim, Rezim::Zvuk | Rezim::Hlad | Rezim::Prevzatie) {
            self.rezim = Rezim::Caka;
        }
    }

    /// Čas média z merania zariadenia.
    pub fn cas_merania(&self, m: &MeranieZvuku) -> i64 {
        let hrane =
            m.odovzdanych_ramcov.saturating_sub(m.oneskorenie_ramcov) as i128 - self.kotva_ramcov as i128;
        self.cas_ramca(hrane)
    }

    /// Čas média rámca `r` (počítaného od kotvy) – zaokrúhlené na ns.
    fn cas_ramca(&self, r: i128) -> i64 {
        let f = self.frekvencia as i128;
        (self.zaciatok_ns as i128 + (r * 1_000_000_000 + f / 2).div_euclid(f))
            .clamp(i64::MIN as i128, i64::MAX as i128) as i64
    }

    /// H111: čas média konca rámcov, ktoré zariadenie dostalo (`odovzdanych` od začiatku alebo posunu, ako
    /// v [`MeranieZvuku::odovzdanych_ramcov`]). Keď ho hodiny dobehnú, zariadenie už nemá čo hrať.
    pub fn koniec_ns(&self, odovzdanych: u64) -> i64 {
        self.cas_ramca(odovzdanych as i128 - self.kotva_ramcov as i128)
    }

    /// Režim hodín.
    pub fn rezim(&self) -> RezimHodin {
        self.rezim
    }

    /// H111: zvuk hladuje – od času `t` monotónne hodiny od zverejneného času (rýchlosťou 1), merania zariadenia sa
    /// nepoužijú, kým zvuk nedostane novú kotvu ([`HodinyPrehravania::znova_zvuk`]). Vráti `false` (nič sa nezmení),
    /// ak hodiny nebežia podľa zvuku (čakajú, bez zvuku, už hladujú) alebo stoja v pauze.
    pub fn zacni_hlad(&mut self, t: i64) -> bool {
        if !matches!(self.rezim, Rezim::Zvuk | Rezim::Prevzatie) || self.zastavene.is_some() {
            return false;
        }
        let teraz = self.zverejneny(t);
        self.ref_t = t;
        self.ref_m = teraz;
        self.sklon = 1.0;
        self.rezim = Rezim::Hlad;
        self.cakajuci_skok = None;
        true
    }

    /// H111: zvuk po hladovaní znova ide – rámec zariadenia číslo `kotva_ramcov` (počítané ako
    /// [`MeranieZvuku::odovzdanych_ramcov`]) má čas média `zaciatok_ns`. Hodiny bežia monotónne ďalej a zvuk
    /// prevezmú pri prvom meraní, keď zariadenie hrá nové rámce. Mimo hladovania len nová kotva (nespojitosť).
    pub fn znova_zvuk(&mut self, zaciatok_ns: i64, kotva_ramcov: u64) {
        self.zaciatok_ns = zaciatok_ns;
        self.kotva_ramcov = kotva_ramcov;
        if self.rezim == Rezim::Hlad {
            self.rezim = Rezim::Prevzatie;
        }
    }

    /// Zvuk zaznie o `o` ns inak než doteraz (úprava zvuku s oneskorením sa zapla alebo vypla): čas rámcov sa posunie
    /// a hodiny ho dorovnajú spojito, bez skoku.
    pub fn posun_zvuk(&mut self, o: i64) {
        self.zaciatok_ns = self.zaciatok_ns.saturating_add(o);
        // odhad priamky rovno s novým časom; inak by ho malý posun menil desiatky sekúnd
        self.kotva.1 = self.kotva.1.saturating_add(o);
    }

    /// Čas stojí (pauza; H111: pri hladovaní aj vtedy, keď ani obraz nemá čo ukázať).
    pub fn stoji(&self) -> bool {
        self.zastavene.is_some()
    }

    /// H111: odchýlka času zvuku od monotónnych hodín pri poslednom prevzatí (ns; kladná = zvuk vpredu) – raz.
    pub fn vezmi_prevzatie(&mut self) -> Option<i64> {
        self.prevzatie.take()
    }

    /// Začne odhad priamky od merania (t, z); pomer kryštálov ostáva ako počiatočný odhad.
    fn zacni_odhad(&mut self, t: i64, z: i64) {
        self.kotva = (t, z);
        self.vaha = 1.0;
        self.priemer_t = 0.0;
        self.priemer_z = 0.0;
        self.ctt = 0.0;
        self.ctz = 0.0;
        self.posledne_t = t;
        self.odchylky.clear();
        self.cakajuci_skok = None;
    }

    /// Odhad času média v čase `t` z priamky.
    fn odhad(&self, t: i64) -> f64 {
        self.kotva.1 as f64
            + self.priemer_z
            + self.pomer * (t.saturating_sub(self.kotva.0) as f64 - self.priemer_t)
    }

    /// Spracuje meranie zvukového zariadenia; vráti veľkosť skoku (ns), ak sa čas musel nastaviť skokom.
    pub fn meranie(&mut self, m: &MeranieZvuku) -> Option<i64> {
        if self.zastavene.is_some() || matches!(self.rezim, Rezim::Monotonne | Rezim::Hlad) {
            return None;
        }
        let t = m.monotonny_ns;
        let z = self.cas_merania(m);
        if self.rezim == Rezim::Prevzatie {
            // H111: zariadenie ešte nehrá nové rámce (štartuje, alebo dohráva staré) – hodiny ostávajú monotónne
            if m.odovzdanych_ramcov.saturating_sub(m.oneskorenie_ramcov) <= self.kotva_ramcov {
                return None;
            }
            self.prevzatie = Some(z.saturating_sub(self.zverejneny(t)));
        }
        if matches!(self.rezim, Rezim::Caka | Rezim::Prevzatie) || self.vaha == 0.0 {
            self.rezim = Rezim::Zvuk;
            self.zacni_odhad(t, z);
            self.ref_t = t;
            self.ref_m = z;
            self.sklon = self.pomer;
            return None;
        }
        if t <= self.posledne_t {
            return None; // meranie mimo poradia
        }
        let odchylka = z as f64 - self.odhad(t);
        if odchylka.abs() > SKOK_NS as f64 {
            // skok len pri dvoch po sebe idúcich odchýlkach s rovnakým posunom (±20 ms), inak odľahlé meranie
            match self.cakajuci_skok {
                Some(o) if (o - odchylka).abs() < 20e6 => {
                    let teraz = self.zverejneny(t);
                    self.skokov += 1;
                    self.zacni_odhad(t, z);
                    self.ref_t = t;
                    self.ref_m = z;
                    self.sklon = self.pomer;
                    return Some(z.saturating_sub(teraz));
                }
                _ => {
                    self.cakajuci_skok = Some(odchylka);
                    return None;
                }
            }
        }
        self.cakajuci_skok = None;
        // vážené najmenšie štvorce s exponenciálnym zabúdaním (numericky stabilná priebežná aktualizácia)
        let x = t.saturating_sub(self.kotva.0) as f64;
        let y = z.saturating_sub(self.kotva.1) as f64;
        let lambda = (-(t.saturating_sub(self.posledne_t) as f64) / TAU_NS).exp();
        self.posledne_t = t;
        self.vaha = lambda * self.vaha + 1.0;
        let dx = x - self.priemer_t;
        let dy = y - self.priemer_z;
        self.priemer_t += dx / self.vaha;
        self.priemer_z += dy / self.vaha;
        self.ctt = lambda * self.ctt + dx * (x - self.priemer_t);
        self.ctz = lambda * self.ctz + dx * (y - self.priemer_z);
        // sklon až z rozpätia aspoň 1 s (smerodajná odchýlka času meraní)
        let r = self.ctz / self.ctt;
        if self.vaha >= 3.0 && self.ctt / self.vaha >= 1e18 && r.is_finite() {
            self.pomer = r.clamp(1.0 - NAJVIAC_PPM * 1e-6, 1.0 + NAJVIAC_PPM * 1e-6);
        }
        // zmena posunu: posledné odchýlky rovnakého znamienka s veľkým priemerom → posun priamky
        self.odchylky.push_back(odchylka);
        if self.odchylky.len() > ZMENA_MERANI {
            self.odchylky.pop_front();
        }
        if self.odchylky.len() == ZMENA_MERANI {
            let priemer = self.odchylky.iter().sum::<f64>() / ZMENA_MERANI as f64;
            let rovnake = self.odchylky.iter().all(|o| o.signum() == priemer.signum());
            if rovnake && priemer.abs() > ZMENA_NS {
                self.priemer_z += priemer;
                self.odchylky.clear();
            }
        }
        let odhad = self.odhad(t).round() as i64;
        let teraz = self.zverejneny(t);
        // spojité dorovnanie: rozdiel sa vyrovná za ≈ 1 s, sklon sa zmení najviac o 0,5 %
        self.ref_t = t;
        self.ref_m = teraz;
        self.sklon = self.pomer + (odhad.saturating_sub(teraz) as f64 / 1e9).clamp(-DOROVNANIE, DOROVNANIE);
        None
    }

    fn zverejneny(&self, t: i64) -> i64 {
        self.ref_m.saturating_add((self.sklon * t.saturating_sub(self.ref_t) as f64).round() as i64)
    }

    /// Čas média v monotónnom čase `t` (`None`, kým nepríde prvé meranie zvuku).
    pub fn cas_ns(&self, t: i64) -> Option<i64> {
        if let Some(z) = self.zastavene {
            return Some(z);
        }
        match self.rezim {
            Rezim::Caka => None,
            Rezim::Monotonne => Some(self.ref_m.saturating_add(t.saturating_sub(self.ref_t))),
            // H111: pri hladovaní a prevzatí je sklon 1 (monotónne od zverejneného času)
            Rezim::Zvuk | Rezim::Hlad | Rezim::Prevzatie => Some(self.zverejneny(t)),
        }
    }

    /// Pauza v monotónnom čase `t`: čas média stojí (zariadenie sa zastaví tiež).
    pub fn pauza(&mut self, t: i64) {
        if self.zastavene.is_none() {
            self.zastavene = Some(self.cas_ns(t).unwrap_or(self.zaciatok_ns));
        }
    }

    /// Pokračovanie po pauze: čas ide ďalej od zastavenej hodnoty; okno meraní sa začne znova (pomer ostáva).
    pub fn pokracuj(&mut self, t: i64) {
        if let Some(z) = self.zastavene.take() {
            self.ref_t = t;
            self.ref_m = z;
            let monotonne = matches!(self.rezim, Rezim::Monotonne | Rezim::Hlad | Rezim::Prevzatie);
            self.sklon = if monotonne { 1.0 } else { self.pomer };
            // odhad začne znova pri ďalšom meraní (zariadenie stálo; pomer kryštálov ostáva)
            self.vaha = 0.0;
        }
    }

    /// Odhadnutý pomer kryštálu zvuku a monotónnych hodín (1 + ppm · 10⁻⁶).
    pub fn pomer(&self) -> f64 {
        self.pomer
    }

    /// Počet skokov času (podtečenie zvuku, chyba).
    pub fn skokov(&self) -> u64 {
        self.skokov
    }
}

/// Rozhodnutie pri obnovení displeja (indexy do frontu čakajúcich snímok).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rozhodnutie {
    /// Zobraziť snímku `fronta[i]`; `None` = ostáva predošlá.
    pub zobraz: Option<usize>,
    /// Snímky `fronta[..vynechat]` sa uvoľnia bez zobrazenia.
    pub vynechat: usize,
}

/// Štatistika synchronizácie.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StatistikaSynchronizacie {
    pub obnoveni: u64,
    pub zobrazenych: u64,
    /// Snímky uvoľnené bez zobrazenia.
    pub vynechanych: u64,
    /// Snímky zobrazené kratšie ako ich trvanie − P/2 (vrátane vynechaných).
    pub skratenych: u64,
    /// Snímky zobrazené dlhšie ako ich trvanie + P/2 (opakovanie navyše).
    pub opakovanych: u64,
    /// **H351:** neskoré snímky, ktoré sa namiesto vynechania ukázali o jedno obnovenie (ďalšia snímka prišla
    /// o jedno obnovenie neskôr) – len s [`Synchronizacia::nastav_odklad`].
    pub odlozenych: u64,
    /// Odchýlka nástupu snímky voči hodinám (pts − c): súčet, najväčšia absolútna.
    pub sucet_odchylok_ns: i128,
    pub najvacsia_odchylka_ns: i64,
}

impl StatistikaSynchronizacie {
    pub fn priemerna_odchylka_ns(&self) -> i64 {
        if self.zobrazenych == 0 { 0 } else { (self.sucet_odchylok_ns / self.zobrazenych as i128) as i64 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Strana {
    Nevie,
    /// Posledná udalosť bola skrátenie alebo vynechanie (obraz dobiehal zvuk).
    Skoro,
    /// Posledná udalosť bolo opakovanie (obraz čakal na zvuk).
    Neskoro,
}

/// Výber snímky pri každom obnovení displeja.
#[derive(Debug, Clone)]
pub struct Synchronizacia {
    /// Oneskorenie obrazu voči zvuku na výstupe (latencia obrazu − latencia zvuku televízora a roviny), ns.
    pub oneskorenie_obrazu_ns: i64,
    strana: Strana,
    zobrazena: Option<i64>,
    zobrazeni: u32,
    statistika: StatistikaSynchronizacie,
    /// H351: neskorú snímku radšej o obnovenie oneskoriť ako vynechať (len pri obnove ≥ 2× snímkovej frekvencie).
    odklad: bool,
}

impl Synchronizacia {
    pub fn nova(oneskorenie_obrazu_ns: i64) -> Synchronizacia {
        Synchronizacia {
            oneskorenie_obrazu_ns,
            strana: Strana::Nevie,
            zobrazena: None,
            zobrazeni: 0,
            statistika: StatistikaSynchronizacie::default(),
            odklad: false,
        }
    }

    /// **H351 (film 23,976 sn./s na 60 Hz, rozvrh 3:2):** neskorá snímka – prišla až v obnovení, keď je na rade už
    /// ďalšia – sa neuvoľní bez zobrazenia, ale ukáže sa jedno obnovenie a ďalšia snímka príde o jedno obnovenie
    /// neskôr (odchýlka voči zvuku najviac 1 obnovenie, pri 60 Hz 16,7 ms). Len keď (a) by sa vynechala jediná
    /// snímka, (b) ďalšia snímka trvá aspoň 2 obnovenia (pri 23,976 na 23,976 Hz nikdy – tam by sa posunul celý
    /// rozvrh) a (c) ďalšia snímka je na rade až v tomto obnovení (nie už dávnejšie – inak by odklad rástol).
    pub fn nastav_odklad(&mut self, zapnuty: bool) {
        self.odklad = zapnuty;
    }

    /// Po posune: zabudne zobrazenú snímku a stranu hysterézie.
    pub fn prerusenie(&mut self) {
        self.strana = Strana::Nevie;
        self.zobrazena = None;
        self.zobrazeni = 0;
    }

    pub fn statistika(&self) -> &StatistikaSynchronizacie {
        &self.statistika
    }

    /// Rozhodne pri obnovení `o`: `fronta` = PTS (ns) čakajúcich snímok vzostupne (bez zobrazenej).
    pub fn obnova(&mut self, hodiny: &HodinyPrehravania, o: Obnova, fronta: &[i64]) -> Rozhodnutie {
        self.statistika.obnoveni += 1;
        let p = o.perioda_ns.max(1);
        let Some(h) = hodiny.cas_ns(o.monotonny_ns) else { return Rozhodnutie::default() };
        let c = h.saturating_add(self.oneskorenie_obrazu_ns);
        // rezerva snímky: c + P/2 − pts; zobrazí sa najneskoršia s rezervou ≥ 0
        let rezerva = |pts: i64| c.saturating_add(p / 2).saturating_sub(pts);
        let posledna_s = |prah: i64| fronta.iter().rposition(|&pts| rezerva(pts) >= prah);
        // udalosti kadencie: zobrazená snímka by ostala dlhšie ako F + 3/4 P (opakovanie), alebo by skončila
        // skôr ako F − 3/4 P či by sa vynechala snímka, ktorá mala dostať obnovenie (skrátenie)
        // v i128 – hodnoty zo súboru nesmú pretiecť
        let q = p as i128;
        let trvanie = fronta.first().zip(self.zobrazena).map(|(&a, z)| a as i128 - z as i128);
        let opakovanie = |zobrazeni: u32| trvanie.is_some_and(|f| 4 * zobrazeni as i128 * q > 4 * f + 3 * q);
        let skratenie = |i: usize| {
            trvanie.is_some_and(|f| 4 * self.zobrazeni as i128 * q < 4 * f - 3 * q)
                || (i > 0 && 4 * (fronta[i] as i128 - fronta[0] as i128) > 3 * q * i as i128)
        };
        let mut vybrana = posledna_s(0);
        // hysterézia ±P/8 len proti opačnej udalosti, než bola posledná – kadencia pri hranici nebliká a okno
        // fázy ostáva súmerné (priemerná odchýlka ≈ 0)
        match (vybrana, self.strana) {
            (Some(i), Strana::Neskoro) if skratenie(i) => {
                vybrana = posledna_s(p / 8).filter(|&j| j <= i);
            }
            (None, Strana::Skoro) if opakovanie(self.zobrazeni + 1) => {
                vybrana = posledna_s(-p / 8).filter(|&j| j == 0);
            }
            _ => {}
        }
        // H351: odklad neskorej snímky o jedno obnovenie namiesto vynechania (podmienky pri `nastav_odklad`)
        let mut odlozena = false;
        if self.odklad
            && vybrana == Some(1)
            && fronta.len() >= 2
            && (fronta[1] as i128 - fronta[0] as i128) >= 2 * q
            && rezerva(fronta[1]) < p
        {
            vybrana = Some(0);
            odlozena = true;
        }
        match vybrana {
            Some(i) if skratenie(i) || odlozena => self.strana = Strana::Skoro,
            None if opakovanie(self.zobrazeni + 1) => self.strana = Strana::Neskoro,
            _ => {}
        }
        match vybrana {
            Some(i) => {
                let s = &mut self.statistika;
                // predošlá snímka končí: porovnanie počtu obnovení s jej trvaním (do ďalšej snímky)
                // udalosť = počet obnovení mimo F/P ± 3/4 (kadencia 3:2 má 2 alebo 3 pri F/P = 2,5)
                if let Some(f) = trvanie {
                    let zobrazena = 4 * self.zobrazeni as i128 * q;
                    s.opakovanych += (zobrazena > 4 * f + 3 * q) as u64;
                    s.skratenych += (zobrazena < 4 * f - 3 * q) as u64;
                }
                s.vynechanych += i as u64;
                s.odlozenych += odlozena as u64;
                // vynechaná snímka je skrátená, ak mala dostať aspoň jedno obnovenie (F > 3/4 P)
                if 4 * (fronta[i] as i128 - fronta[0] as i128) > 3 * q * i as i128 {
                    s.skratenych += i as u64;
                }
                // odchýlka nástupu len v ustálenom stave (prvá snímka po začiatku alebo posune ide hneď)
                if self.zobrazena.is_some() {
                    let odchylka = fronta[i].saturating_sub(c);
                    s.zobrazenych += 1;
                    s.sucet_odchylok_ns += odchylka as i128;
                    s.najvacsia_odchylka_ns = s.najvacsia_odchylka_ns.max(odchylka.saturating_abs());
                }
                self.zobrazena = Some(fronta[i]);
                self.zobrazeni = 1;
                Rozhodnutie { zobraz: Some(i), vynechat: i }
            }
            None => {
                self.zobrazeni = self.zobrazeni.saturating_add(1);
                Rozhodnutie::default()
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn meranie(n: u64, d: u64, t: i64) -> MeranieZvuku {
        MeranieZvuku { odovzdanych_ramcov: n, oneskorenie_ramcov: d, monotonny_ns: t }
    }

    #[test]
    fn cas_z_merania_a_pauza() {
        let mut h = HodinyPrehravania::zo_zvuku(48_000, 1_000_000_000);
        assert_eq!(h.cas_ns(0), None);
        assert_eq!(h.cas_merania(&meranie(48_000 + 4800, 4800, 0)), 2_000_000_000);
        h.meranie(&meranie(4800, 4800, 5_000_000));
        assert_eq!(h.cas_ns(5_000_000), Some(1_000_000_000));
        assert_eq!(h.cas_ns(505_000_000), Some(1_500_000_000));
        h.pauza(505_000_000);
        assert_eq!(h.cas_ns(9_000_000_000), Some(1_500_000_000));
        h.pokracuj(9_000_000_000);
        assert_eq!(h.cas_ns(9_100_000_000), Some(1_600_000_000));
        // bez zvuku
        let h = HodinyPrehravania::monotonne(7, 100);
        assert_eq!(h.cas_ns(1100), Some(1007));
    }

    /// Úprava zvuku s oneskorením sa uprostred filmu zapne: hodiny sa o 5 ms posunú spojito a bez hláseného skoku.
    #[test]
    fn oneskoreny_zvuk_hodiny_dorovnaju() {
        let mut h = HodinyPrehravania::zo_zvuku(48_000, 0);
        let (stvrt, o) = (250_000_000i64, 5_000_000i64);
        let mut pred = 0;
        for k in 0..60u64 {
            if k == 20 {
                h.posun_zvuk(-o);
            }
            let t = k as i64 * stvrt;
            h.meranie(&meranie(k * 12_000 + 2000, 2000, t));
            for c in (0..10).map(|i| h.cas_ns(t + i * 25_000_000).unwrap()) {
                let krok = c - pred;
                assert!(c == 0 || (24_500_000..25_500_000).contains(&krok), "{k}: {krok}");
                pred = c;
            }
        }
        let t = 60 * stvrt;
        let rozdiel = h.cas_ns(t).unwrap() - t;
        assert!((rozdiel + o).abs() < 300_000, "{rozdiel}");
        assert_eq!(h.koniec_ns(48_000), 1_000_000_000 - o);
        assert_eq!(h.skokov(), 0);
    }

    #[test]
    fn podtecenie_je_skok_s_hlasenim() {
        let mut h = HodinyPrehravania::zo_zvuku(48_000, 0);
        for k in 0..20u64 {
            assert_eq!(h.meranie(&meranie(k * 12_000 + 2000, 2000, k as i64 * 250_000_000)), None);
        }
        // jedno odľahlé meranie sa zahodí
        assert_eq!(h.meranie(&meranie(20 * 12_000 + 2000 + 48_000, 2000, 20 * 250_000_000)), None);
        assert_eq!(h.skokov(), 0);
        // zvuk 0,5 s nehral (podtečenie): dve merania po sebe zaostávajú → skok −0,5 s
        for k in 21..23u64 {
            let r = h.meranie(&meranie(k * 12_000 + 2000 - 24_000, 2000, k as i64 * 250_000_000));
            if k == 22 {
                let s = r.unwrap();
                assert!((s + 500_000_000).abs() < 1_000_000, "skok {s}");
            } else {
                assert_eq!(r, None);
            }
        }
        assert_eq!(h.skokov(), 1);
        // po skoku čas pokračuje spojito od nového stavu
        let t = h.cas_ns(23 * 250_000_000).unwrap();
        assert!((t - (23 * 250_000_000 - 500_000_000)).abs() < 1_000_000);
    }

    /// H111: hladovanie – monotónne hodiny, merania sa nepoužijú; nová kotva, prevzatie až keď zariadenie hrá nové
    /// rámce; pauza počas hladovania čas zastaví.
    #[test]
    fn hlad_a_prevzatie() {
        let s = 1_000_000_000i64;
        let mut h = HodinyPrehravania::zo_zvuku(48_000, 0);
        assert!(!h.zacni_hlad(0), "bez merania (čaká) sa hladovať nedá");
        for k in 0..12u64 {
            h.meranie(&meranie(k * 12_000 + 24_000, 24_000, k as i64 * s / 4));
        }
        // dostal 3 s zvuku, zariadenie dohralo v čase 3 s
        assert_eq!(h.koniec_ns(144_000), 3 * s);
        assert!(h.zacni_hlad(3 * s));
        assert_eq!(h.rezim(), RezimHodin::Hlad);
        assert!(!h.zacni_hlad(3 * s), "už hladuje");
        // stojace zariadenie (rovnaký počet zahraných rámcov) čas nezastaví ani nevráti
        assert_eq!(h.meranie(&meranie(144_000, 0, 4 * s)), None);
        assert_eq!(h.meranie(&meranie(144_000, 0, 4 * s + s / 4)), None);
        let c = h.cas_ns(5 * s).unwrap();
        assert!((c - 5 * s).abs() < 1_000_000, "{c}");
        // pauza počas hladovania
        h.pauza(5 * s);
        assert_eq!(h.cas_ns(6 * s), Some(c));
        h.pokracuj(6 * s);
        assert_eq!(h.cas_ns(7 * s), Some(c + s));
        // zvuk sa vrátil s časom média 6,05 s od rámca 144 000; prvé meranie: zariadenie ešte nehrá nové rámce
        h.znova_zvuk(6 * s + 50_000_000, 144_000);
        assert_eq!(h.rezim(), RezimHodin::Prevzatie);
        assert_eq!(h.meranie(&meranie(144_000 + 4800, 4800, 7 * s)), None);
        assert_eq!(h.rezim(), RezimHodin::Prevzatie);
        assert_eq!(h.cas_ns(7 * s), Some(c + s));
        assert_eq!(h.vezmi_prevzatie(), None);
        // hrá 0,1 s nových rámcov → prevzatie (zvuk o 50 ms + 100 ms vpredu), ďalej podľa zvuku
        h.meranie(&meranie(144_000 + 9600, 4800, 7 * s + s / 10));
        assert_eq!(h.rezim(), RezimHodin::Zvuk);
        let odchylka = h.vezmi_prevzatie().unwrap();
        assert!((odchylka - (6 * s + 150_000_000 - (c + s + s / 10))).abs() < 1_000_000, "{odchylka}");
        assert_eq!(h.vezmi_prevzatie(), None, "raz");
        assert_eq!(h.cas_ns(7 * s + s / 10), Some(6 * s + 150_000_000));
        assert_eq!(h.koniec_ns(144_000 + 9600), 6 * s + 250_000_000);
        assert_eq!(h.skokov(), 0);
        // posun: kotva od nuly
        h.posun(s, 8 * s);
        assert_eq!(h.rezim(), RezimHodin::Caka);
        assert_eq!(h.koniec_ns(48_000), 2 * s);
    }

    #[test]
    fn hysterezia_bez_blikania() {
        // snímky po P, hodiny presne na hranici a chvenie ±P/16: bez hysterézie by sa striedalo opakovanie a vynechanie
        let p = 41_666_667i64;
        let mut s = Synchronizacia::nova(0);
        let mut zobrazena = -1i64;
        let mut x = 12345u32;
        for k in 0..2000i64 {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            let chvenie = (x % (p as u32 / 8)) as i64 - p / 16;
            let h = HodinyPrehravania::monotonne(k * p - p / 2 + chvenie, 0);
            let fronta: Vec<i64> = (zobrazena + 1..zobrazena + 4).map(|j| j * p).collect();
            let r = s.obnova(&h, Obnova { monotonny_ns: 0, perioda_ns: p }, &fronta);
            if let Some(i) = r.zobraz {
                zobrazena += 1 + i as i64;
            }
        }
        let st = s.statistika();
        assert!(st.opakovanych + st.skratenych <= 1, "{st:?}");
    }

    /// H351: simulácia prehrávania – snímky s trvaním `f` ns, obnova `p` ns, snímka `j` je k dispozícii od času
    /// `prichod(j)` (udalosť obnovenia pred jej zobrazením). Vráti (štatistika, počty obnovení zobrazených snímok,
    /// najväčšia |pts − c| v ns okrem snímok, pre ktoré `neskora(j)`).
    fn simuluj(
        f: i64,
        p: i64,
        obnoveni: i64,
        odklad: bool,
        prichod: &dyn Fn(i64) -> i64,
        neskora: &dyn Fn(i64) -> bool,
    ) -> (StatistikaSynchronizacie, Vec<u32>, i64) {
        let mut s = Synchronizacia::nova(0);
        s.nastav_odklad(odklad);
        let h = HodinyPrehravania::monotonne(0, 0);
        let mut dalsia = 0i64; // prvá ešte nezobrazená snímka
        let mut pocty: Vec<u32> = Vec::new();
        let mut najviac = 0i64;
        for k in 0..obnoveni {
            let udalost = k * p;
            let o = Obnova { monotonny_ns: udalost + p, perioda_ns: p };
            let fronta: Vec<i64> =
                (dalsia..dalsia + 4).filter(|&j| prichod(j) <= udalost).map(|j| j * f).collect();
            let r = s.obnova(&h, o, &fronta);
            match r.zobraz {
                Some(i) => {
                    let pts = fronta[i];
                    if dalsia > 0 && !neskora(pts / f) {
                        najviac = najviac.max((pts - (udalost + p)).abs());
                    }
                    dalsia = pts / f + 1;
                    pocty.push(1);
                }
                None => {
                    if let Some(x) = pocty.last_mut() {
                        *x += 1;
                    }
                }
            }
        }
        (*s.statistika(), pocty, najviac)
    }

    const F_23976: i64 = 41_708_333; // 1001/24000 s

    /// H351: 23,976 sn./s na 60 Hz (aj 59,94 Hz) pri ideálnom prívode – rozvrh 3:2, žiadna snímka sa nevynechá,
    /// odchýlka nástupu najviac 1 obnovenie.
    #[test]
    fn h351_rozvrh_3_2_bez_vynechania() {
        for p in [16_666_667i64, 16_683_333] {
            for odklad in [false, true] {
                let (st, pocty, najviac) =
                    simuluj(F_23976, p, 6000, odklad, &|j| j * F_23976 - 3 * F_23976, &|_| false);
                assert_eq!(st.vynechanych, 0, "p={p} {st:?}");
                assert_eq!(st.odlozenych, 0, "ideálny prívod – bez odkladu");
                assert!(najviac <= p, "odchýlka {najviac} > obnova {p}");
                // každá snímka 2 alebo 3 obnovenia (posledná môže byť neúplná)
                let telo = &pocty[1..pocty.len() - 1];
                assert!(telo.iter().all(|&n| n == 2 || n == 3), "p={p} {telo:?}");
                let dvojok = telo.iter().filter(|&&n| n == 2).count();
                let trojok = telo.len() - dvojok;
                assert!(
                    (dvojok as i64 - trojok as i64).abs() <= 2 + telo.len() as i64 / 200,
                    "{dvojok}/{trojok}"
                );
            }
        }
    }

    /// H351: neskorá snímka (každá 20. príde až v obnovení, keď je na rade ďalšia) – s odkladom sa nevynechá
    /// (ukáže sa o obnovenie neskôr, odchýlka ≤ 1 obnovenie + chvenie 3:2), bez odkladu sa vynechá.
    #[test]
    fn h351_neskora_snimka_odklad_namiesto_vynechania() {
        let p = 16_666_667i64;
        // snímka j % 20 == 10 príde až tesne pred udalosťou, keď je na rade snímka j + 1
        let neskora = |j: i64| j % 20 == 10;
        let prichod =
            |j: i64| if j % 20 == 10 { (j + 1) * F_23976 - p - p / 4 } else { j * F_23976 - 3 * F_23976 };
        let (bez, _, _) = simuluj(F_23976, p, 6000, false, &prichod, &neskora);
        assert!(bez.vynechanych >= 90, "bez odkladu sa neskoré vynechajú: {bez:?}");
        let (s, _, najviac) = simuluj(F_23976, p, 6000, true, &prichod, &neskora);
        assert_eq!(s.vynechanych, 0, "{s:?}");
        assert!(s.odlozenych >= 90, "{s:?}");
        // ostatné snímky (aj tá za neskorou) najviac 1 obnovenie za ideálnym rozvrhom 3:2 (ten má ≤ 1 obnovenie)
        assert!(najviac <= 2 * p, "odchýlka {najviac}");
        // obnova = snímková frekvencia (23,976 Hz): odklad sa neuplatní (posunul by celý rozvrh)
        let prichod24 =
            |j: i64| if j % 20 == 10 { (j + 1) * F_23976 - F_23976 - 1 } else { (j - 3) * F_23976 };
        let (a, _, _) = simuluj(F_23976, F_23976, 2400, false, &prichod24, &neskora);
        let (b, _, _) = simuluj(F_23976, F_23976, 2400, true, &prichod24, &neskora);
        assert_eq!(a, b, "pri 23,976 Hz bez zmeny");
        assert_eq!(b.odlozenych, 0);
    }

    /// H351: 25 sn./s na 50 Hz bez odkladu ako doteraz – každá snímka 2 obnovenia, nič sa nevynechá.
    #[test]
    fn h351_25_na_50_bez_zmeny() {
        let (st, pocty, _) =
            simuluj(40_000_000, 20_000_000, 3000, false, &|j| (j - 3) * 40_000_000, &|_| false);
        assert_eq!(st.vynechanych, 0);
        assert!(pocty[1..pocty.len() - 1].iter().all(|&n| n == 2), "{pocty:?}");
    }
}

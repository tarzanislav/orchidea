//! **H460 – strážca požiadaviek na server S3** (sťažnosť autora servera 26. 12. 2026: za 24 h z krabičky na
//! `/items` 18 528 z ~20 000 požiadaviek servera, všetci ostatní klienti spolu ~1 500; vlastník: „nikdy nepreťažovať,
//! minimum požiadaviek – požiadavka má byť akurát vtedy, keď si chcem pozrieť film“).
//!
//! Jeden **spoločný obmedzovač pre celý proces** – každý klient S3 z [`crate::s3::klient_siete`] posiela cez
//! [`PrenosSoStrazcom`] (najbližšie k sieti, teda aj opakovanie po chybe siete sa ráta), takže žiadna časť KLÍČA
//! (Domov, Knižnica, párovanie zoznamov, filter krajiny, Náhodný výber, Hľadať …) ho nemôže obísť:
//!
//! - **zoznam titulov** (`GET /items`, aj hľadanie `q=`) a **detail** (`GET /items/{id}`, `/children`) majú tvrdý
//!   strop podľa účelu ([`Ucel`]): na pozadí najviac 1 za [`ODSTUP_POZADIA`] a [`POZADIE_ZA_HODINU`] za hodinu,
//!   na akciu človeka zoznam najviac 1 za sekundu a [`ZOZNAM_CLOVEK_ZA_HODINU`] za hodinu, prvé načítanie celej
//!   knižnice najviac 1 strana za [`ODSTUP_PRVEHO`] a [`PRVE_ZA_DEN`] strán za deň; navyše všetko spolu najviac
//!   [`ITEMS_ZA_DEN`] za deň (posledná poistka);
//! - nad strop sa **nič nepošle** – volajúci dostane [`lyra_s3::Chyba::Odlozene`] (čas do voľného miesta) a skúsi to
//!   neskôr (žiadne opakovanie v slučke); čakať sa smie len krátko na akciu človeka ([`NAJDLHSIE_CAKANIE`]);
//! - **429 / 503** na `/items` → odstup pre všetky `/items` požiadavky: od [`PRVY_ODSTUP`] dvojnásobok až
//!   [`NAJDLHSI_ODSTUP`] (dlhší `Retry-After` servera platí), úspech zdvojovanie nuluje;
//! - do denníka a čiernej skrinky raz za hodinu riadok **`S3_POZIADAVKY`** – len počty podľa druhu ([`Druh`]),
//!   nikdy tituly ani adresy.
//!
//! Účel je vlastnosť vlákna ([`s_ucelom`]): vlákno S3 vykonáva príkazy relácie ako [`Ucel::Clovek`], všetko ostatné
//! (párovanie, zber, krajiny, predohrev) je [`Ucel::Pozadie`].

use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use orchidea_siet::http::{Metoda, Url};

/// Druh požiadavky (počítadlá riadku `S3_POZIADAVKY`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    /// `GET /items` bez hľadaného textu – strana zoznamu titulov
    Zoznam,
    /// `GET /items?q=` – hľadanie
    Hladanie,
    /// `GET /items/{id}` a `/items/{id}/children`
    Detail,
    /// `/images/…` – plagáty a obrázky
    Plagat,
    /// plán, priebeh, HLS, prúd, titulky
    Prehravanie,
    /// ostatné (domov, zoznamy, tokeny, nastavenia …)
    Ine,
}

const DRUHY: [(Druh, &str); 6] = [
    (Druh::Zoznam, "zoznam"),
    (Druh::Hladanie, "hladanie"),
    (Druh::Detail, "detail"),
    (Druh::Plagat, "plagat"),
    (Druh::Prehravanie, "prehravanie"),
    (Druh::Ine, "ine"),
];

impl Druh {
    fn index(self) -> usize {
        self as usize
    }

    /// Požiadavka na `/items` (zoznam, hľadanie, detail) – podlieha stropu.
    pub fn items(self) -> bool {
        matches!(self, Druh::Zoznam | Druh::Hladanie | Druh::Detail)
    }
}

/// Druh podľa metódy a cesty (s predponou rozhrania alebo bez nej).
pub fn druh(metoda: Metoda, cesta: &str) -> Druh {
    let c = cesta.strip_prefix(lyra_s3::PREDPONA).unwrap_or(cesta);
    let (c, otazka) = c.split_once('?').unwrap_or((c, ""));
    let useky: Vec<&str> = c.split('/').filter(|s| !s.is_empty()).collect();
    match (metoda, useky.as_slice()) {
        (Metoda::Get, ["items"]) => {
            let hlada = otazka.split('&').any(|p| p.strip_prefix("q=").is_some_and(|v| !v.is_empty()));
            if hlada { Druh::Hladanie } else { Druh::Zoznam }
        }
        (Metoda::Get, ["items", _] | ["items", _, "children"]) => Druh::Detail,
        (_, ["images", ..]) => Druh::Plagat,
        (_, ["playback", ..] | ["hls", ..] | ["stream", ..] | ["subtitles", ..]) => Druh::Prehravanie,
        _ => Druh::Ine,
    }
}

/// Kto požiadavku chce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ucel {
    /// práca bez človeka (párovanie, zber, kontrola noviniek) – najprísnejší strop
    Pozadie,
    /// akcia človeka (otvorenie obrazovky, detail, film, hľadanie)
    Clovek,
    /// prvé načítanie celej knižnice (raz po spárovaní) – pomaly, s denným stropom
    Prve,
    /// klávesy robota Hýfy (príkazy relácie, keď KLÍČ práve púšťa klávesy robota – [`znacka_robota`]) – vlastný
    /// denný strop
    Robot,
}

thread_local! {
    static UCEL: Cell<Ucel> = const { Cell::new(Ucel::Pozadie) };
}

/// Účel požiadaviek tohto vlákna.
pub fn ucel() -> Ucel {
    UCEL.with(Cell::get)
}

/// Vykoná `f` s účelom `u` (potom sa vráti predošlý – aj pri panike).
pub fn s_ucelom<R>(u: Ucel, f: impl FnOnce() -> R) -> R {
    struct Vrat(Ucel);
    impl Drop for Vrat {
        fn drop(&mut self) {
            UCEL.with(|c| c.set(self.0));
        }
    }
    let _vrat = Vrat(UCEL.with(|c| c.replace(u)));
    f()
}

/// Účel príkazu relácie: príprava vopred (detail a Náhodný výber vopred, obnova otvoreného verejného zoznamu,
/// predohrev domova) je [`Ucel::Pozadie`], ostatné príkazy sú akcia človeka.
pub fn ucel_prikazu(p: &crate::s3::PrikazS3) -> Ucel {
    use crate::s3::PrikazS3 as P;
    match p {
        // domov: `/home` strop nemá; jeho doplnky (Novo pridané, súhrny seriálov dielov) sú práca bez človeka
        P::DetailVopred(_)
        | P::NahodneVopred(_)
        | P::DoplnVerejny { .. }
        | P::Predohrev
        | P::Teplo4kFilmu
        | P::Domov => Ucel::Pozadie,
        _ => Ucel::Clovek,
    }
}

/// Najkratší odstup dvoch požiadaviek na `/items` na pozadí.
pub const ODSTUP_POZADIA: Duration = Duration::from_secs(5);
/// Najviac požiadaviek na `/items` na pozadí za hodinu (zoznam aj detail spolu).
pub const POZADIE_ZA_HODINU: usize = 20;
/// Najkratší odstup dvoch strán zoznamu na akciu človeka.
pub const ODSTUP_CLOVEKA: Duration = Duration::from_secs(1);
/// Najviac strán zoznamu a hľadaní na akciu človeka za hodinu.
pub const ZOZNAM_CLOVEK_ZA_HODINU: usize = 60;
/// Najviac detailov na akciu človeka za hodinu (otvorenie detailu, karta vopred).
pub const DETAIL_CLOVEK_ZA_HODINU: usize = 240;
/// Najkratší odstup strán pri prvom načítaní celej knižnice.
pub const ODSTUP_PRVEHO: Duration = Duration::from_secs(3);
/// Najviac strán prvého načítania za deň (knižnica ~20 000 titulov = 100 strán po 200).
pub const PRVE_ZA_DEN: usize = 150;
/// Robot Hýfa: najviac toľko požiadaviek na `/items` za deň (Knižnicu ani Hľadať neprechádza – domov, detail, film).
pub const ROBOT_ZA_DEN: usize = 30;
/// Robot Hýfa: najkratší odstup dvoch požiadaviek na `/items`.
pub const ODSTUP_ROBOTA: Duration = Duration::from_secs(5);
/// **Posudok D1, H460 minimum:** požiadavky bez človeka (pozadie a robot; prvé načítanie má vlastný strop
/// [`PRVE_ZA_DEN`]) spolu najviac toľko za deň – zvyšok dennej poistky [`ITEMS_ZA_DEN`] ostáva človeku.
pub const AUTO_ZA_DEN: usize = 50;
/// Posledná poistka: všetky požiadavky na `/items` spolu za deň.
pub const ITEMS_ZA_DEN: usize = 300;
/// Akcia človeka smie na voľné miesto počkať najviac toľko (dlhšie → „odložené“).
pub const NAJDLHSIE_CAKANIE: Duration = Duration::from_secs(2);
/// Prvý odstup po 429/503 na `/items`.
pub const PRVY_ODSTUP: Duration = Duration::from_secs(60);
/// Najdlhší odstup po 429/503 na `/items`.
pub const NAJDLHSI_ODSTUP: Duration = Duration::from_secs(6 * 3600);
/// Riadok `S3_POZIADAVKY` raz za toľko.
pub const RIADOK_KAZDYCH: Duration = Duration::from_secs(3600);

const HODINA: Duration = Duration::from_secs(3600);
const DEN: Duration = Duration::from_secs(24 * 3600);

/// Pravidlo jednej triedy: odstup a najviac `n` v okne `okno`.
#[derive(Debug, Clone, Copy)]
struct Pravidlo {
    odstup: Duration,
    n: usize,
    okno: Duration,
}

/// Trieda stropu podľa druhu a účelu.
fn trieda(d: Druh, u: Ucel) -> usize {
    match (u, d) {
        (Ucel::Pozadie, _) => 0,
        (Ucel::Clovek, Druh::Detail) => 2,
        (Ucel::Clovek, _) => 1,
        (Ucel::Prve, Druh::Detail) => 0,
        (Ucel::Prve, _) => 3,
        (Ucel::Robot, _) => 4,
    }
}

const PRAVIDLA: [Pravidlo; 5] = [
    Pravidlo { odstup: ODSTUP_POZADIA, n: POZADIE_ZA_HODINU, okno: HODINA },
    Pravidlo { odstup: ODSTUP_CLOVEKA, n: ZOZNAM_CLOVEK_ZA_HODINU, okno: HODINA },
    Pravidlo { odstup: Duration::ZERO, n: DETAIL_CLOVEK_ZA_HODINU, okno: HODINA },
    Pravidlo { odstup: ODSTUP_PRVEHO, n: PRVE_ZA_DEN, okno: DEN },
    Pravidlo { odstup: ODSTUP_ROBOTA, n: ROBOT_ZA_DEN, okno: DEN },
];

/// Stav strážcu (čistý – čas dáva volajúci).
#[derive(Debug, Default)]
pub struct Strazca {
    /// časy požiadaviek v okne – podľa triedy
    okna: [VecDeque<Instant>; 5],
    /// všetky `/items` za posledný deň
    den: VecDeque<Instant>,
    /// požiadavky bez človeka za posledný deň (posudok D1)
    auto: VecDeque<Instant>,
    /// odstup po 429/503 – nič na `/items` pred týmto časom
    odstup_do: Option<Instant>,
    /// ďalší odstup bez `Retry-After` (zdvojuje sa)
    dalsi_odstup: Option<Duration>,
    /// počty odoslaných podľa druhu od posledného riadku
    pocty: [u64; 6],
    /// nad strop alebo počas odstupu – neodoslané
    odlozene: u64,
    /// odpovede 429/503 na `/items`
    odmietnute: u64,
    /// posledný riadok `S3_POZIADAVKY`
    riadok_od: Option<Instant>,
    /// **H462:** požiadavky počas klávesov robota Hýfy od posledného riadku (pole `robot=`)
    robot: u64,
    /// **H462:** počty dňa pre riadok `S3_POZIADAVKY_DEN`
    pub za_den: crate::s3_poziadavky_den::PoctyDna,
    /// **H489:** stav z karty (spred reštartu krabičky) je už pripočítaný – kým nie je, karta sa neprepíše
    s_kartou: bool,
}

impl Strazca {
    /// Smie ísť požiadavka? `Ok(čakanie)` = pošli po čakaní (miesto je rezervované), `Err(d)` = nič neposielať,
    /// znova najskôr o `d`. Požiadavky mimo `/items` idú vždy (len sa rátajú).
    pub fn povol(&mut self, d: Druh, u: Ucel, teraz: Instant) -> Result<Duration, Duration> {
        if !d.items() {
            // H460 D7: odstup po 429/503 platí pre všetky požiadavky na server (film, ktorý už hrá, sa nepreruší)
            if d != Druh::Prehravanie
                && let Some(o) = self.odstup_do.filter(|&o| o > teraz)
            {
                self.odloz();
                return Err(o - teraz);
            }
            self.zarataj(d);
            return Ok(Duration::ZERO);
        }
        let t = trieda(d, u);
        let p = PRAVIDLA[t];
        let okno = &mut self.okna[t];
        while okno.front().is_some_and(|&x| teraz.saturating_duration_since(x) >= p.okno) {
            okno.pop_front();
        }
        for d in [&mut self.den, &mut self.auto] {
            while d.front().is_some_and(|&x| teraz.saturating_duration_since(x) >= DEN) {
                d.pop_front();
            }
        }
        let mut cakaj = Duration::ZERO;
        if let Some(o) = self.odstup_do.filter(|&o| o > teraz) {
            cakaj = o - teraz;
        }
        // miesto sa uvoľní, keď z okna vypadne toľko požiadaviek, aby ostalo n − 1 (aj rezervované do budúcna)
        if okno.len() >= p.n
            && let Some(&x) = okno.get(okno.len() - p.n)
        {
            cakaj = cakaj.max((x + p.okno).saturating_duration_since(teraz));
        }
        if matches!(u, Ucel::Pozadie | Ucel::Robot)
            && self.auto.len() >= AUTO_ZA_DEN
            && let Some(&x) = self.auto.get(self.auto.len() - AUTO_ZA_DEN)
        {
            cakaj = cakaj.max((x + DEN).saturating_duration_since(teraz));
        }
        if self.den.len() >= ITEMS_ZA_DEN
            && let Some(&x) = self.den.get(self.den.len() - ITEMS_ZA_DEN)
        {
            cakaj = cakaj.max((x + DEN).saturating_duration_since(teraz));
        }
        if let Some(&posledna) = okno.back() {
            cakaj = cakaj.max((posledna + p.odstup).saturating_duration_since(teraz));
        }
        let smie_cakat = if u == Ucel::Clovek { NAJDLHSIE_CAKANIE } else { Duration::ZERO };
        if cakaj > smie_cakat {
            self.odloz();
            return Err(cakaj);
        }
        okno.push_back(teraz + cakaj);
        self.den.push_back(teraz + cakaj);
        if matches!(u, Ucel::Pozadie | Ucel::Robot) {
            self.auto.push_back(teraz + cakaj);
        }
        self.zarataj(d);
        Ok(cakaj)
    }

    /// Odpoveď na `/items`: 429/503 → odstup (dvojnásobok od [`PRVY_ODSTUP`] po [`NAJDLHSI_ODSTUP`], dlhší
    /// `Retry-After` platí), iný stav → zdvojovanie od začiatku. Vráti nastavený odstup.
    pub fn odpoved(&mut self, stav: u16, retry_after: Option<Duration>, teraz: Instant) -> Option<Duration> {
        if !matches!(stav, 429 | 503) {
            if stav < 500 {
                self.dalsi_odstup = None;
            }
            return None;
        }
        self.odmietnute += 1;
        self.za_den.pridaj(crate::s3_poziadavky_den::ODMIETNUTE);
        let zaklad = self.dalsi_odstup.unwrap_or(PRVY_ODSTUP);
        self.dalsi_odstup = Some((zaklad * 2).min(NAJDLHSI_ODSTUP));
        let d = zaklad.max(retry_after.unwrap_or_default()).min(NAJDLHSI_ODSTUP);
        let do_ = teraz + d;
        self.odstup_do = Some(self.odstup_do.map_or(do_, |x| x.max(do_)));
        Some(d)
    }

    /// Riadok `S3_POZIADAVKY` (len čísla), ak od posledného prešla [`RIADOK_KAZDYCH`] a niečo sa poslalo; počty sa
    /// potom nulujú. Prvé volanie len začne meranie.
    #[cfg(test)]
    pub fn riadok(&mut self, teraz: Instant) -> Option<String> {
        self.riadok_s(teraz, || false)
    }

    /// Ako [`Self::riadok`]; `aj_nuly` = riadok aj bez požiadaviek (**H462:** robot na meranie – prestávky vidno).
    pub fn riadok_s(&mut self, teraz: Instant, aj_nuly: impl FnOnce() -> bool) -> Option<String> {
        let od = *self.riadok_od.get_or_insert(teraz);
        if teraz.saturating_duration_since(od) < RIADOK_KAZDYCH {
            return None;
        }
        self.riadok_od = Some(teraz);
        if self.pocty.iter().all(|&n| n == 0) && self.odlozene == 0 && self.odmietnute == 0 && !aj_nuly() {
            return None;
        }
        let robot = std::mem::take(&mut self.robot);
        let mut r = format!("S3_POZIADAVKY za_min={}", teraz.saturating_duration_since(od).as_secs() / 60);
        for (d, meno) in DRUHY {
            r += &format!(" {meno}={}", self.pocty[d.index()]);
        }
        r += &format!(" odlozene={} odmietnute_429={} robot={robot}", self.odlozene, self.odmietnute);
        self.pocty = [0; 6];
        self.odlozene = 0;
        self.odmietnute = 0;
        Some(r)
    }
}

impl Strazca {
    /// Odoslaná požiadavka – do počtov hodiny aj dňa (H462).
    fn zarataj(&mut self, d: Druh) {
        self.pocty[d.index()] += 1;
        self.za_den.pridaj(d.index());
    }

    fn odloz(&mut self) {
        self.odlozene += 1;
        self.za_den.pridaj(crate::s3_poziadavky_den::ODLOZENE);
    }

    /// **H462:** požiadavka počas klávesov robota (pole `robot=` hodiny aj dňa).
    pub fn robota(&mut self) {
        self.robot += 1;
        self.za_den.pridaj(crate::s3_poziadavky_den::ROBOT);
    }
}

/// Značka zápisu stavu strážcu.
const ZNACKA_STAVU: &str = "s3-strazca-1";
/// **Posudok B1:** stav strážcu v RAM medzi procesmi (prežije reštart procesu TV, nie krabičky). **H489:** aj
/// rozpracovaná hodina riadku `S3_POZIADAVKY`; časy podľa hodín od štartu krabičky (netreba čas zo siete).
pub const SUBOR_RUN: &str = "/run/sklenik/s3-strazca.txt";
/// Slot stavu strážcu na karte (prežije reštart krabičky) a ako často sa zapíše.
pub const SLOT_KARTY: &str = "strazca-s3";
pub const NA_KARTU_KAZDYCH: Duration = Duration::from_secs(600);
/// H489: požiadavky mimo `/items` sa do [`SUBOR_RUN`] zapíšu najviac raz za toľko (a na konci procesu).
const DO_RUN_KAZDYCH: Duration = Duration::from_secs(5);
/// H489: bez času zo siete sa stav z karty skúsi znova o toľko.
const ZNOVA_BEZ_CASU: Duration = Duration::from_secs(15);

/// Sekundy UNIX, keď hodiny majú čas zo siete (inak `None` – stav sa na kartu neukladá ani z nej nečíta).
pub fn unix_teraz() -> Option<i64> {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
    (s >= crate::nocny_pokus::NAJSKORSI_CAS_S).then_some(s)
}

/// H489: sekundy od štartu krabičky – spoločné všetkým procesom, známe aj bez času zo siete.
fn od_startu_s() -> i64 {
    crate::sys::monotonny_ns().div_euclid(1_000_000_000)
}

impl Strazca {
    /// **Posudok B1:** stav na uloženie – časy požiadaviek v oknách a odstup po 429/503 v sekundách hodín, ktoré
    /// ukazujú `unix` v čase `teraz` (karta: UNIX, `/run`: od štartu krabičky).
    pub fn na_text(&self, teraz: Instant, unix: i64) -> String {
        let na_unix = |x: &Instant| na_sekundy(*x, teraz, unix);
        let riadok = |meno: &str, d: &VecDeque<Instant>| {
            format!("{meno}={}\n", d.iter().map(|x| na_unix(x).to_string()).collect::<Vec<_>>().join(","))
        };
        let mut t = format!(
            "{ZNACKA_STAVU}\nodstup_do={}\ndalsi_odstup={}\n",
            self.odstup_do.map_or(0, |x| na_unix(&x)),
            self.dalsi_odstup.map_or(0, |d| d.as_secs())
        );
        for (i, o) in self.okna.iter().enumerate() {
            t += &riadok(&format!("t{i}"), o);
        }
        t += &riadok("den", &self.den);
        t += &riadok("auto", &self.auto);
        t
    }

    /// **H489:** stav pre [`SUBOR_RUN`] – navyše rozpracovaná hodina riadku `S3_POZIADAVKY` (na kartu nejde: staršia
    /// verzia KLÍČA by neznáme polia odmietla a strop by po návrate k nej začal od nuly).
    pub fn text_do_run(&self, teraz: Instant, unix: i64) -> String {
        let mut t = self.na_text(teraz, unix);
        if let Some(od) = self.riadok_od {
            t += &format!("hodina_od={}\n", na_sekundy(od, teraz, unix));
        }
        let pocty: Vec<String> = self.pocty.iter().map(u64::to_string).collect();
        t + &format!(
            "pocty={}\nodlozene={}\nodmietnute={}\nrobot={}\ns_kartou={}\n",
            pocty.join(","),
            self.odlozene,
            self.odmietnute,
            self.robot,
            u8::from(self.s_kartou)
        )
    }

    /// Stav z uloženia (iná značka alebo poškodené → nič); časy staršie ako okná vypadnú pri ďalšej požiadavke.
    pub fn z_textu(t: &str, teraz: Instant, unix: i64) -> Option<Strazca> {
        let mut r = t.lines();
        if r.next()? != ZNACKA_STAVU {
            return None;
        }
        let na_instant = |u: i64| {
            if u >= unix {
                teraz + Duration::from_secs((u - unix) as u64)
            } else {
                teraz.checked_sub(Duration::from_secs((unix - u) as u64)).unwrap_or(teraz)
            }
        };
        let mut s = Strazca::default();
        for l in r {
            let (k, v) = l.split_once('=')?;
            let casy = || -> VecDeque<Instant> {
                v.split(',')
                    .filter_map(|x| x.parse::<i64>().ok())
                    .filter(|&u| u > unix - 86_400)
                    .map(na_instant)
                    .collect()
            };
            let cislo = || v.parse::<u64>().unwrap_or(0);
            match k {
                "odstup_do" => s.odstup_do = v.parse::<i64>().ok().filter(|&u| u > unix).map(na_instant),
                "dalsi_odstup" => s.dalsi_odstup = Some(cislo()).filter(|&d| d > 0).map(Duration::from_secs),
                "den" => s.den = casy(),
                "auto" => s.auto = casy(),
                "hodina_od" => s.riadok_od = v.parse().ok().map(na_instant),
                "pocty" => {
                    for (a, b) in s.pocty.iter_mut().zip(v.split(',')) {
                        *a = b.parse().unwrap_or(0);
                    }
                }
                "odlozene" => s.odlozene = cislo(),
                "odmietnute" => s.odmietnute = cislo(),
                "robot" => s.robot = cislo(),
                "s_kartou" => s.s_kartou = cislo() == 1,
                _ => {
                    let i: usize = k.strip_prefix('t')?.parse().ok()?;
                    *s.okna.get_mut(i)? = casy();
                }
            }
        }
        Some(s)
    }

    /// **H489:** uložený stav `u` (starší) sa pripočíta k tomu, čo sa narátalo od štartu procesu – strop platí na
    /// súčet, nič sa nestratí.
    pub fn pripocitaj(&mut self, u: Strazca) {
        let spoj = |a: &mut VecDeque<Instant>, b: VecDeque<Instant>| {
            a.extend(b);
            a.make_contiguous().sort_unstable();
        };
        for (a, b) in self.okna.iter_mut().zip(u.okna) {
            spoj(a, b);
        }
        spoj(&mut self.den, u.den);
        spoj(&mut self.auto, u.auto);
        self.odstup_do = self.odstup_do.max(u.odstup_do);
        self.dalsi_odstup = self.dalsi_odstup.max(u.dalsi_odstup);
    }
}

/// Čas `x` v sekundách hodín, ktoré v čase `teraz` ukazujú `s`.
fn na_sekundy(x: Instant, teraz: Instant, s: i64) -> i64 {
    match x.checked_duration_since(teraz) {
        Some(d) => s + d.as_secs() as i64,
        None => s - teraz.saturating_duration_since(x).as_secs() as i64,
    }
}

/// Spoločný strážca procesu (pri prvom použití stav z [`SUBOR_RUN`] – reštart procesu strop nezruší).
pub fn spolocny() -> Arc<Mutex<Strazca>> {
    static S: OnceLock<Arc<Mutex<Strazca>>> = OnceLock::new();
    Arc::clone(S.get_or_init(|| {
        let z_run =
            || Strazca::z_textu(&std::fs::read_to_string(SUBOR_RUN).ok()?, Instant::now(), od_startu_s());
        let s = if cfg!(test) { None } else { z_run() };
        Arc::new(Mutex::new(s.unwrap_or_default()))
    }))
}

/// **H489:** stav spoločného strážcu do [`SUBOR_RUN`] (atomicky – zabitý proces nenechá polovicu). Po požiadavke na
/// `/items` a po 429/503 hneď, inak najviac raz za [`DO_RUN_KAZDYCH`]; koniec procesu [`uloz_do_run`].
fn do_run(hned: bool) {
    static ZAPISANE: Mutex<Option<Instant>> = Mutex::new(None);
    // zámok zápisu drží aj zostavenie textu – starší stav neprepíše novší
    let mut z = ZAPISANE.lock().unwrap_or_else(|e| e.into_inner());
    if cfg!(test) || (!hned && z.is_some_and(|t| t.elapsed() < DO_RUN_KAZDYCH)) {
        return;
    }
    let t = spolocny().lock().unwrap_or_else(|e| e.into_inner()).text_do_run(Instant::now(), od_startu_s());
    let p = std::path::Path::new(SUBOR_RUN);
    if let (Some(d), Some(m)) = (p.parent(), p.file_name().and_then(|m| m.to_str())) {
        let _ = crate::s3_krajiny::zapis_run(d, m, t.as_bytes());
    }
    *z = Some(Instant::now());
}

/// H489: koniec procesu Domova – počty hodiny aj dňa do `/run`, ďalší Domov na ne nadviaže.
pub fn uloz_do_run() {
    do_run(true);
    crate::s3_poziadavky_den::uloz_do_run();
}

/// **Posudok B1:** stav stropu na karte – po reštarte krabičky sa raz pripočíta, potom sa raz za
/// [`NA_KARTU_KAZDYCH`] zapíše. **H489:** kým sa karta neprečítala (zaneprázdnená, bez času zo siete), nezapíše sa nič
/// – predtým by desať minút po neúspešnom čítaní nový stav prepísal starý a strop 300 za deň by začal od nuly.
#[derive(Debug, Default)]
pub struct NaKarte {
    dalej: Option<Instant>,
    pokusov: usize,
}

impl NaKarte {
    /// Vlákno S3 každú chvíľu; vráti riadok do záznamu po načítaní.
    pub fn krok(
        &mut self,
        citaj: impl FnOnce() -> std::io::Result<Option<String>>,
        zapis: impl FnOnce(&str),
    ) -> Option<&'static str> {
        self.krok_s(&spolocny(), Instant::now(), unix_teraz(), citaj, zapis)
    }

    fn krok_s(
        &mut self,
        s: &Mutex<Strazca>,
        teraz: Instant,
        unix: Option<i64>,
        citaj: impl FnOnce() -> std::io::Result<Option<String>>,
        zapis: impl FnOnce(&str),
    ) -> Option<&'static str> {
        if self.dalej.is_some_and(|t| teraz < t) {
            return None;
        }
        let Some(unix) = unix else {
            self.dalej = Some(teraz + ZNOVA_BEZ_CASU);
            return None;
        };
        let s = || s.lock().unwrap_or_else(|e| e.into_inner());
        if s().s_kartou {
            // prvé volanie po štarte Domova: `/run` kartu už obsahuje, zápis až o interval
            if self.dalej.is_some() {
                zapis(&s().na_text(teraz, unix));
            }
            self.dalej = Some(teraz + NA_KARTU_KAZDYCH);
            return None;
        }
        let Ok(t) = citaj() else {
            self.dalej = Some(teraz + crate::karta_pripojenie::dalsi_pokus(self.pokusov));
            self.pokusov += 1;
            return None;
        };
        self.dalej = Some(teraz + NA_KARTU_KAZDYCH);
        let u = t.and_then(|t| Strazca::z_textu(&t, teraz, unix));
        let mut g = s();
        g.s_kartou = true;
        g.pripocitaj(u?);
        Some("S3: strop požiadaviek – stav z karty (reštart krabičky)")
    }
}

/// Riadok `S3_POZIADAVKY` spoločného strážcu (raz za hodinu – inak `None`).
pub fn riadok_hodiny() -> Option<String> {
    // H462: pri robotovi na meranie aj nulový riadok (pohotovosť, prestávky)
    spolocny()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .riadok_s(Instant::now(), crate::robot_meranie::zapnute_v_tv)
}

/// Značka „KLÍČ práve púšťa klávesy robota Hýfa“ (proces 1 → proces TV, RAM).
pub const ZNACKA_ROBOTA: &str = "/run/sklenik/s3-robot";
/// Značka platí toľko po poslednom klávese robota.
pub const ROBOT_PLATI: Duration = Duration::from_secs(90);
const ZNACKA_ROBOTA_KAZDYCH: Duration = Duration::from_secs(10);

/// Proces 1 (KLÍČ) pustil kláves robota Hýfa – obnoví značku (najviac raz za 30 s; chyba sa ignoruje).
pub fn znacka_robota() {
    static POSLEDNA: Mutex<Option<Instant>> = Mutex::new(None);
    let mut g = POSLEDNA.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_some_and(|t| t.elapsed() < ZNACKA_ROBOTA_KAZDYCH) {
        return;
    }
    *g = Some(Instant::now());
    if !cfg!(test) {
        // H462: robot na meranie (`robot_meranie=ano`) – požiadavky pod stropom človeka
        let obsah: &[u8] = if crate::robot_meranie::zapnute() { ZNACKA_MERANIA } else { b"1\n" };
        let _ = std::fs::write(ZNACKA_ROBOTA, obsah);
    }
}

/// Kláves človeka (KLÍČ): značka robota preč – ďalšie požiadavky sú znova akcia človeka.
pub fn zrus_znacku_robota() {
    if !cfg!(test) {
        let _ = std::fs::remove_file(ZNACKA_ROBOTA);
    }
}

/// **H462:** obsah značky robota pri meraní (robot „typický deň“ sa ráta ako človek).
pub const ZNACKA_MERANIA: &[u8] = b"meranie\n";

/// **H462:** proces TV – posledné klávesy sú od robota na meranie (značka bez ohľadu na vek, bez pamäte – stav
/// obrazovky pre robota sa zapisuje len vtedy).
pub fn robot_merania() -> bool {
    !cfg!(test) && std::fs::read(ZNACKA_ROBOTA).is_ok_and(|b| b == ZNACKA_MERANIA)
}

/// Proces TV: je značka robota čerstvá? `Some(true)` = robot na meranie (strop človeka), `Some(false)` = robot
/// Hýfy (vlastný strop), `None` = nie (súbor sa pozrie najviac raz za 10 s; v skúškach nie).
fn robot_aktivny() -> Option<bool> {
    static STAV: Mutex<Option<(Instant, Option<bool>)>> = Mutex::new(None);
    if cfg!(test) {
        return None;
    }
    let mut g = STAV.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, a)) = *g
        && t.elapsed() < ZNACKA_ROBOTA_KAZDYCH
    {
        return a;
    }
    let cerstva = std::fs::metadata(ZNACKA_ROBOTA)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|m| m.elapsed().ok())
        .is_some_and(|v| v < ROBOT_PLATI);
    let a = cerstva.then(|| std::fs::read(ZNACKA_ROBOTA).is_ok_and(|b| b == ZNACKA_MERANIA));
    *g = Some((Instant::now(), a));
    a
}

/// **H460 D7:** služba plagátov (vlastná sieť) pred požiadavkou na obrázok servera S3 (`/api/v1/images/`): počas
/// odstupu po 429/503 nič (`Err`), inak sa zaráta. Iné adresy (TMDB …) sa netýka.
pub fn cudzia_pred(cesta: &str) -> Result<(), Duration> {
    if !cesta.starts_with("/api/v1/images/") {
        return Ok(());
    }
    let s = spolocny();
    let mut g = s.lock().unwrap_or_else(|e| e.into_inner());
    let r = g.povol(Druh::Plagat, ucel(), Instant::now()).map(|_| ());
    // H462: plagát počas klávesov robota – pole `robot=`
    if r.is_ok() && robot_aktivny().is_some() {
        g.robota();
    }
    drop(g);
    do_run(false);
    r
}

/// **H460 D7:** odpoveď servera S3 službe plagátov – 429/503 nastaví odstup pre všetky požiadavky.
pub fn cudzia_po(cesta: &str, stav: u16, retry_after: Option<Duration>) {
    if cesta.starts_with("/api/v1/images/") {
        let odstup =
            spolocny().lock().unwrap_or_else(|e| e.into_inner()).odpoved(stav, retry_after, Instant::now());
        if odstup.is_some() {
            do_run(true); // H489
        }
    }
}

/// **H460:** prístupový token pre obrázky servera S3 bez podpisu (služba plagátov): hostiteľ, port a pole
/// `Authorization`. Len v pamäti procesu – nikdy do denníka.
static TOKEN_OBRAZKOV: Mutex<Option<(String, u16, String)>> = Mutex::new(None);

/// Vlákno S3: server a pole `Authorization` pre obrázky bez podpisu (`None` = zabudnúť).
pub fn nastav_token_obrazkov(hostitel: &str, port: u16, hlavicka: Option<String>) {
    *TOKEN_OBRAZKOV.lock().unwrap_or_else(|e| e.into_inner()) =
        hlavicka.map(|h| (hostitel.to_string(), port, h));
}

/// Vlákno S3: token pre obrázky bez podpisu podľa klienta (server a jeho prístupový token).
pub fn obnov_token_obrazkov(k: &mut lyra_s3::Klient) {
    if let Ok(u) = k.adresa_obrazka("/api/v1/images/x", None) {
        nastav_token_obrazkov(&u.hostitel, u.port, k.hlavicka_obrazka());
    }
}

/// Obrázok servera S3: bez podpisu (súhrn z uloženej knižnice – relatívna adresa bez `sig=`) s prístupovým
/// tokenom, inak podpísaná adresa ako doteraz.
pub fn otvor_obrazok(
    k: &mut lyra_s3::Klient,
    url: &Url,
    odkaz: &str,
) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
    if !odkaz.contains("sig=") && !odkaz.contains("://") {
        k.otvor_s_tokenom(url)
    } else {
        k.otvor(url, Metoda::Get, None)
    }
}

/// Pole `Authorization` pre obrázok – **len** server S3 (hostiteľ a port), cesta `/api/v1/images/` a adresa bez
/// podpisu (`sig=`); inak `None` (TMDB, iné servery, podpísané adresy token nikdy nedostanú).
pub fn token_obrazka(url: &Url) -> Option<String> {
    if !url.cesta.starts_with("/api/v1/images/") || url.cesta.contains("sig=") {
        return None;
    }
    let g = TOKEN_OBRAZKOV.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().filter(|(h, p, _)| *h == url.hostitel && *p == url.port).map(|(_, _, t)| t.clone())
}

/// Prenos S3 so strážcom (najbližšie k sieti).
pub struct PrenosSoStrazcom<P> {
    pub vnutri: P,
    pub strazca: Arc<Mutex<Strazca>>,
    /// spánok vlákna (skúšky – bez čakania)
    pub spi: fn(Duration),
    /// stav po požiadavke do [`SUBOR_RUN`] (len spoločný strážca v prevádzke)
    pub do_run: bool,
}

impl<P> PrenosSoStrazcom<P> {
    /// So spoločným strážcom procesu.
    pub fn novy(vnutri: P) -> Self {
        PrenosSoStrazcom { vnutri, strazca: spolocny(), spi: std::thread::sleep, do_run: !cfg!(test) }
    }
}

impl<P: lyra_s3::Prenos> lyra_s3::Prenos for PrenosSoStrazcom<P> {
    fn posli(
        &mut self,
        metoda: Metoda,
        url: &Url,
        polia: &[(&str, &str)],
        telo: Option<&[u8]>,
    ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
        let d = druh(metoda, &url.cesta);
        // H462: klávesy robota – pri meraní (`robot_meranie=ano`) strop človeka, inak vlastný strop robota
        let robot = ucel() == Ucel::Clovek && robot_aktivny().is_some();
        let u = match ucel() {
            Ucel::Clovek if d.items() && robot_aktivny() == Some(false) => Ucel::Robot,
            u => u,
        };
        // obnova a párovanie tokenov (`/auth/…`) nikdy neodložiť – klient by odmietnutie bral ako stratenú odpoveď
        // a zabudol tokeny (odstup po 429 rieši sám)
        let povolene = if url.cesta.contains("/auth/") {
            self.strazca.lock().unwrap_or_else(|e| e.into_inner()).zarataj(Druh::Ine);
            Ok(Duration::ZERO)
        } else {
            self.strazca.lock().unwrap_or_else(|e| e.into_inner()).povol(d, u, Instant::now())
        };
        if robot && povolene.is_ok() {
            self.strazca.lock().unwrap_or_else(|e| e.into_inner()).robota();
        }
        match povolene {
            Err(za) => return Err(lyra_s3::Chyba::Odlozene(za)),
            Ok(c) if !c.is_zero() => (self.spi)(c),
            Ok(_) => {}
        }
        // posudok B1: stav do /run (tmpfs) – reštart procesu strop nezruší; H489: aj počty hodiny
        if self.do_run {
            do_run(d.items());
        }
        let r = self.vnutri.posli(metoda, url, polia, telo);
        // H460 D7: 429/503 na čokoľvek → odstup pre všetko
        if let Ok(o) = &r {
            let ra = o.hlavicka.pole("retry-after").and_then(lyra_s3::typy::rozober_retry_after);
            let odstup = self.strazca.lock().unwrap_or_else(|e| e.into_inner()).odpoved(
                o.stav(),
                ra.map(Duration::from_secs),
                Instant::now(),
            );
            // H489: odstup po 429/503 hneď do /run – počas neho sa nič nepošle, inak by reštart Domova odstup zrušil
            if odstup.is_some() && self.do_run {
                do_run(true);
            }
        }
        r
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn druh_podla_cesty() {
        assert_eq!(druh(Metoda::Get, "/api/v1/items?kind=movie&limit=200&cursor=200"), Druh::Zoznam);
        assert_eq!(druh(Metoda::Get, "/items"), Druh::Zoznam);
        assert_eq!(druh(Metoda::Get, "/api/v1/items?kind=movie&q=mat"), Druh::Hladanie);
        assert_eq!(druh(Metoda::Get, "/api/v1/items?q=&kind=movie"), Druh::Zoznam);
        assert_eq!(druh(Metoda::Get, "/api/v1/items/abc"), Druh::Detail);
        assert_eq!(druh(Metoda::Get, "/api/v1/items/abc/children"), Druh::Detail);
        assert_eq!(druh(Metoda::Put, "/api/v1/items/abc/watched"), Druh::Ine);
        assert_eq!(druh(Metoda::Get, "/api/v1/images/abc?w=342&sig=x"), Druh::Plagat);
        assert_eq!(druh(Metoda::Post, "/api/v1/playback/plan"), Druh::Prehravanie);
        assert_eq!(druh(Metoda::Get, "/api/v1/hls/r/seg1.m4s"), Druh::Prehravanie);
        assert_eq!(druh(Metoda::Get, "/api/v1/home"), Druh::Ine);
    }

    #[test]
    fn pozadie_najviac_20_za_hodinu_a_odstup_5_s() {
        let mut s = Strazca::default();
        let t0 = Instant::now();
        let mut poslane = 0;
        // pokus každú sekundu počas 2 hodín – ako slučka, ktorá by sa pýtala stále
        for i in 0..7200u64 {
            if s.povol(Druh::Zoznam, Ucel::Pozadie, t0 + Duration::from_secs(i)).is_ok() {
                poslane += 1;
            }
        }
        assert_eq!(poslane, 2 * POZADIE_ZA_HODINU, "2 h → najviac 2 × 20");
        let mut s = Strazca::default();
        assert!(s.povol(Druh::Zoznam, Ucel::Pozadie, t0).is_ok());
        let e = s.povol(Druh::Detail, Ucel::Pozadie, t0 + Duration::from_secs(1)).unwrap_err();
        assert_eq!(e, Duration::from_secs(4), "odstup 5 s aj medzi zoznamom a detailom");
    }

    #[test]
    fn clovek_kratko_caka_inak_odlozene_a_denna_poistka() {
        let mut s = Strazca::default();
        let t0 = Instant::now();
        assert_eq!(s.povol(Druh::Zoznam, Ucel::Clovek, t0), Ok(Duration::ZERO));
        assert_eq!(s.povol(Druh::Zoznam, Ucel::Clovek, t0), Ok(ODSTUP_CLOVEKA), "krátke čakanie");
        // časy odoslania (aj rezervované do budúcna): v žiadnom okne hodiny viac ako strop
        let mut casy = vec![0u64, 1];
        for i in 0..7200u64 {
            let t = 2 + i;
            if let Ok(c) = s.povol(Druh::Hladanie, Ucel::Clovek, t0 + Duration::from_secs(t)) {
                casy.push(t + c.as_secs());
            }
        }
        assert!(casy.len() >= 2 * ZOZNAM_CLOVEK_ZA_HODINU, "{}", casy.len());
        for (i, &a) in casy.iter().enumerate() {
            let v_okne = casy[i..].iter().take_while(|&&b| b < a + 3600).count();
            assert!(v_okne <= ZOZNAM_CLOVEK_ZA_HODINU, "okno od {a}: {v_okne}");
        }
        // denná poistka všetkých /items
        let mut s = Strazca::default();
        let mut n = 0;
        for i in 0..(24 * 3600u64) {
            let u = [Ucel::Clovek, Ucel::Prve, Ucel::Pozadie][(i % 3) as usize];
            let d = [Druh::Zoznam, Druh::Detail][(i % 2) as usize];
            n += usize::from(s.povol(d, u, t0 + Duration::from_secs(i)).is_ok());
        }
        assert!(n <= ITEMS_ZA_DEN, "{n}");
    }

    #[test]
    fn prve_nacitanie_pomaly_a_s_dennym_stropom() {
        let mut s = Strazca::default();
        let t0 = Instant::now();
        let mut casy = Vec::new();
        for i in 0..(3600u64 * 24) {
            let t = t0 + Duration::from_secs(i);
            if s.povol(Druh::Zoznam, Ucel::Prve, t).is_ok() {
                casy.push(i);
            }
        }
        assert_eq!(casy.len(), PRVE_ZA_DEN);
        assert!(casy.windows(2).all(|w| w[1] - w[0] >= ODSTUP_PRVEHO.as_secs()));
    }

    #[test]
    fn rezerva_cloveka_a_strop_po_restarte() {
        let mut s = Strazca::default();
        let t0 = Instant::now();
        let u0 = 1_800_000_000i64;
        // celý deň pozadie, prvé načítanie a robot – spolu najviac AUTO_ZA_DEN
        let mut auto = 0;
        for i in 0..(24 * 3600u64) {
            let u = [Ucel::Pozadie, Ucel::Robot][(i % 2) as usize];
            auto += usize::from(s.povol(Druh::Zoznam, u, t0 + Duration::from_secs(i)).is_ok());
        }
        assert!(auto <= AUTO_ZA_DEN, "{auto}");
        // človeku ostáva rezerva
        let t1 = t0 + Duration::from_secs(24 * 3600 - 1);
        assert!(s.povol(Druh::Detail, Ucel::Clovek, t1).is_ok(), "rezerva človeka");
        // reštart procesu: stav cez text – strop platí ďalej, odstup po 429 tiež
        s.odpoved(429, None, t1);
        let t = s.na_text(t1, u0);
        let mut s2 = Strazca::z_textu(&t, t1, u0).unwrap();
        assert!(s2.povol(Druh::Zoznam, Ucel::Pozadie, t1).is_err(), "odstup po 429 prežil reštart");
        let t2 = t1 + Duration::from_secs(7 * 3600);
        let mut s3 = Strazca::z_textu(&t, t2, u0 + 7 * 3600).unwrap();
        let mut n = 0;
        for i in 0..3600u64 {
            n += usize::from(s3.povol(Druh::Zoznam, Ucel::Pozadie, t2 + Duration::from_secs(i)).is_ok());
        }
        assert!(n <= POZADIE_ZA_HODINU && auto + n <= AUTO_ZA_DEN + POZADIE_ZA_HODINU, "{n}");
        assert!(Strazca::z_textu("iny\n", t1, u0).is_none());
    }

    /// **H489:** nové spustenie Domova (po meraní pri nečinnosti, po hybride) hodinové počítadlo nevynuluje – riadok
    /// príde hodinu po prvej požiadavke a má počty oboch behov.
    #[test]
    fn h489_hodinove_pocitadlo_prezije_restart_domova() {
        let (t0, u0) = (Instant::now(), 1_800_000_000i64);
        let mut s = Strazca::default();
        assert_eq!(s.riadok(t0), None);
        s.povol(Druh::Zoznam, Ucel::Clovek, t0).unwrap();
        s.povol(Druh::Ine, Ucel::Clovek, t0).unwrap();
        s.robota();
        assert!(s.povol(Druh::Detail, Ucel::Pozadie, t0).is_ok());
        assert!(s.povol(Druh::Detail, Ucel::Pozadie, t0).is_err());
        let t = s.text_do_run(t0 + Duration::from_secs(1500), u0 + 1500);
        // nový proces o 10 s
        let t1 = t0 + Duration::from_secs(1510);
        let mut n = Strazca::z_textu(&t, t1, u0 + 1510).unwrap();
        assert_eq!(n.riadok(t1), None);
        n.povol(Druh::Plagat, Ucel::Clovek, t1).unwrap();
        let r = n.riadok(t0 + Duration::from_secs(3601)).expect("riadok po hodine");
        assert_eq!(
            r,
            "S3_POZIADAVKY za_min=60 zoznam=1 hladanie=0 detail=1 plagat=1 prehravanie=0 ine=1 odlozene=1 \
             odmietnute_429=0 robot=1"
        );
    }

    /// **H489:** strop 300 za deň prežije nové spustenie aj vtedy, keď sa proces spustil bez času zo siete: stav
    /// z karty sa pripočíta k tomu, čo sa medzitým poslalo (nič sa nestratí ani nezdvojí).
    #[test]
    fn h489_denny_strop_po_restarte_krabicky_spocita_oba_behy() {
        let (t0, u0) = (Instant::now(), 1_800_000_000i64);
        let mut s = Strazca::default();
        for i in 0..200u64 {
            s.povol(Druh::Detail, Ucel::Clovek, t0 + Duration::from_secs(i * 20)).unwrap();
        }
        let t1 = t0 + Duration::from_secs(4000);
        let t = s.na_text(t1, u0 + 4000);
        let mut n = Strazca::default();
        for i in 0..90u64 {
            n.povol(Druh::Detail, Ucel::Clovek, t1 + Duration::from_secs(i)).unwrap();
        }
        let t2 = t1 + Duration::from_secs(100);
        n.pripocitaj(Strazca::z_textu(&t, t2, u0 + 4100).unwrap());
        let dalsich = (0..60u64)
            .filter(|&i| n.povol(Druh::Zoznam, Ucel::Clovek, t2 + Duration::from_secs(i * 2)).is_ok())
            .count();
        assert_eq!(dalsich, ITEMS_ZA_DEN - 290, "200 + 90 poslaných, do 300 ostáva 10");
    }

    /// **H489:** karta zaneprázdnená (alebo čas zo siete ešte nie je) pri prvom kroku po reštarte krabičky: stav na karte
    /// sa neprepíše, po uvoľnení sa pripočíta a až potom sa zapisuje. Po reštarte len Domova platí `/run`.
    #[test]
    fn h489_stav_stropu_na_karte_sa_neprepise_kym_sa_neprecita() {
        let (t0, u0) = (Instant::now(), 1_800_000_000i64);
        let mut stary = Strazca::default();
        for i in 0..240u64 {
            stary.povol(Druh::Detail, Ucel::Clovek, t0 + Duration::from_secs(i)).unwrap();
        }
        let na_karte = std::cell::RefCell::new(stary.na_text(t0 + Duration::from_secs(300), u0 + 300));
        let s = Mutex::new(Strazca::default());
        let mut k = NaKarte::default();
        let zapis = |t: &str| *na_karte.borrow_mut() = t.to_string();
        let cas = |i: u64| (t0 + Duration::from_secs(i), Some(u0 + i as i64));
        let busy = || Err(std::io::Error::from_raw_os_error(16));
        assert_eq!(k.krok_s(&s, cas(400).0, None, busy, zapis), None, "bez času zo siete");
        for i in [500, 1200, 2400] {
            assert_eq!(k.krok_s(&s, cas(i).0, cas(i).1, busy, zapis), None);
        }
        s.lock().unwrap().povol(Druh::Zoznam, Ucel::Clovek, cas(2500).0).unwrap();
        let citaj = || Ok(Some(na_karte.borrow().clone()));
        assert!(k.krok_s(&s, cas(3500).0, cas(3500).1, citaj, zapis).is_some(), "načítané");
        assert_eq!(s.lock().unwrap().den.len(), 241);
        // zápis o interval – súčet oboch
        assert_eq!(k.krok_s(&s, cas(4200).0, cas(4200).1, || panic!("znova sa nečíta"), zapis), None);
        let z = Strazca::z_textu(&na_karte.borrow(), cas(4200).0, u0 + 4200).unwrap();
        assert_eq!(z.den.len(), 241);
        // nový Domov: stav z /run už kartu obsahuje – nečíta sa ani nezdvojí; odstup po 429 prežije
        s.lock().unwrap().odpoved(429, None, cas(4200).0);
        let t = s.lock().unwrap().text_do_run(cas(4200).0, 77);
        let s2 = Mutex::new(Strazca::z_textu(&t, cas(4210).0, 87).unwrap());
        assert!(s2.lock().unwrap().povol(Druh::Ine, Ucel::Clovek, cas(4211).0).is_err(), "odstup po 429");
        let mut k2 = NaKarte::default();
        k2.krok_s(&s2, cas(4220).0, cas(4220).1, || panic!("karta je už v /run"), |_| panic!("ešte nie"));
        assert_eq!(s2.lock().unwrap().den.len(), 241);
    }

    #[test]
    fn token_obrazka_len_pre_server_s3_bez_podpisu() {
        let url = |h: &str, p: u16, c: &str| Url {
            zabezpecene: false,
            hostitel: h.into(),
            port: p,
            cesta: c.into(),
        };
        nastav_token_obrazkov("10.0.0.5", 8096, Some("Bearer t".into()));
        assert_eq!(token_obrazka(&url("10.0.0.5", 8096, "/api/v1/images/abc")).as_deref(), Some("Bearer t"));
        assert_eq!(
            token_obrazka(&url("10.0.0.5", 8096, "/api/v1/images/abc?w=342")).as_deref(),
            Some("Bearer t")
        );
        for (h, p, c) in [
            ("10.0.0.5", 8096, "/api/v1/images/abc?uid=u&exp=1&sig=s"),
            ("image.tmdb.org", 443, "/api/v1/images/abc"),
            ("10.0.0.5", 9000, "/api/v1/images/abc"),
            ("10.0.0.5", 8096, "/api/v1/items/abc"),
        ] {
            assert_eq!(token_obrazka(&url(h, p, c)), None, "{h}:{p}{c}");
        }
        nastav_token_obrazkov("10.0.0.5", 8096, None);
        assert_eq!(token_obrazka(&url("10.0.0.5", 8096, "/api/v1/images/abc")), None);
    }

    #[test]
    fn robot_vlastny_denny_strop() {
        let mut s = Strazca::default();
        let t0 = Instant::now();
        let n = (0..24 * 3600u64)
            .filter(|&i| s.povol(Druh::Detail, Ucel::Robot, t0 + Duration::from_secs(i)).is_ok())
            .count();
        assert_eq!(n, ROBOT_ZA_DEN);
    }

    #[test]
    fn odmietnutie_429_zdvojuje_odstup_do_6_h() {
        let mut s = Strazca::default();
        let t0 = Instant::now();
        let mut d = Vec::new();
        for _ in 0..12 {
            d.push(s.odpoved(429, None, t0).unwrap().as_secs());
        }
        assert_eq!(&d[..4], &[60, 120, 240, 480]);
        assert_eq!(*d.last().unwrap(), NAJDLHSI_ODSTUP.as_secs());
        // počas odstupu nejde nič na /items – ani akcia človeka; iné požiadavky áno
        assert!(s.povol(Druh::Detail, Ucel::Clovek, t0 + Duration::from_secs(10)).is_err());
        assert!(s.povol(Druh::Ine, Ucel::Clovek, t0 + Duration::from_secs(10)).is_err(), "D7: aj /home");
        assert!(s.povol(Druh::Plagat, Ucel::Clovek, t0 + Duration::from_secs(10)).is_err(), "D7: aj plagát");
        assert!(s.povol(Druh::Prehravanie, Ucel::Clovek, t0 + Duration::from_secs(10)).is_ok(), "film nie");
        // Retry-After dlhší ako zdvojovanie platí; úspech zdvojovanie nuluje
        let mut s = Strazca::default();
        assert_eq!(s.odpoved(503, Some(Duration::from_secs(900)), t0), Some(Duration::from_secs(900)));
        s.odpoved(200, None, t0);
        assert_eq!(s.odpoved(429, None, t0), Some(PRVY_ODSTUP));
    }

    #[test]
    fn riadok_raz_za_hodinu_len_cisla() {
        let mut s = Strazca::default();
        let t0 = Instant::now();
        assert_eq!(s.riadok(t0), None);
        s.povol(Druh::Zoznam, Ucel::Clovek, t0).unwrap();
        s.povol(Druh::Plagat, Ucel::Clovek, t0).unwrap();
        s.povol(Druh::Zoznam, Ucel::Pozadie, t0).unwrap();
        assert!(s.povol(Druh::Zoznam, Ucel::Pozadie, t0).is_err());
        assert_eq!(s.riadok(t0 + Duration::from_secs(60)), None);
        let r = s.riadok(t0 + RIADOK_KAZDYCH).unwrap();
        assert_eq!(
            r,
            "S3_POZIADAVKY za_min=60 zoznam=2 hladanie=0 detail=0 plagat=1 prehravanie=0 ine=0 odlozene=1 \
             odmietnute_429=0 robot=0"
        );
        // H462: požiadavky robota – pole robot= hodiny aj dňa
        s.robota();
        s.povol(Druh::Detail, Ucel::Clovek, t0 + RIADOK_KAZDYCH).unwrap();
        let r = s.riadok(t0 + RIADOK_KAZDYCH * 2).unwrap();
        assert!(
            r.ends_with("detail=1 plagat=0 prehravanie=0 ine=0 odlozene=0 odmietnute_429=0 robot=1"),
            "{r}"
        );
        assert_eq!(s.za_den.pocty, [2, 0, 1, 1, 0, 0, 1, 0, 1]);
        assert_eq!(s.riadok(t0 + RIADOK_KAZDYCH * 2), None, "nič nové – bez riadku");
    }

    /// Simulovaný server, ktorý počíta požiadavky: slučka, ktorá by stále sťahovala celú knižnicu, cez prenos so
    /// strážcom pošle za hodinu najviac strop pozadia.
    #[test]
    fn prenos_so_strazcom_zastavi_slucku() {
        struct Pocitadlo(Arc<Mutex<usize>>);
        impl lyra_s3::Prenos for Pocitadlo {
            fn posli(
                &mut self,
                _: Metoda,
                _: &Url,
                _: &[(&str, &str)],
                _: Option<&[u8]>,
            ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
                *self.0.lock().unwrap() += 1;
                Ok(lyra_s3::Odpoved {
                    hlavicka: orchidea_siet::http::Hlavicka {
                        stav: 200,
                        dovod: "OK".into(),
                        polia: Vec::new(),
                    },
                    telo: Box::new(std::io::empty()),
                })
            }
        }
        let n = Arc::new(Mutex::new(0));
        let mut p = PrenosSoStrazcom {
            vnutri: Pocitadlo(Arc::clone(&n)),
            strazca: Arc::new(Mutex::new(Strazca::default())),
            spi: |_| {},
            do_run: false,
        };
        let url = |c: &str| Url { zabezpecene: false, hostitel: "s".into(), port: 80, cesta: c.into() };
        use lyra_s3::Prenos as _;
        let mut odlozene = 0;
        for i in 0..1000 {
            let c = format!("/api/v1/items?kind=movie&limit=200&cursor={}", i * 200);
            if matches!(p.posli(Metoda::Get, &url(&c), &[], None), Err(lyra_s3::Chyba::Odlozene(_))) {
                odlozene += 1;
            }
        }
        assert_eq!(*n.lock().unwrap(), 1, "na pozadí naraz len jedna strana (odstup 5 s)");
        assert_eq!(odlozene, 999);
        // po 429 sa nič nepošle – okrem obnovy tokenov
        p.strazca.lock().unwrap().odpoved(429, None, Instant::now());
        assert!(matches!(
            p.posli(Metoda::Get, &url("/api/v1/home"), &[], None),
            Err(lyra_s3::Chyba::Odlozene(_))
        ));
        assert!(
            p.posli(Metoda::Post, &url("/api/v1/auth/refresh"), &[], None).is_ok(),
            "tokeny nikdy neodložiť"
        );
        *p.strazca.lock().unwrap() = Strazca::default();
        *n.lock().unwrap() = 1;
        // plagáty a prehrávanie strop nemajú
        for _ in 0..10 {
            p.posli(Metoda::Get, &url("/api/v1/images/x?w=342"), &[], None).unwrap();
        }
        assert_eq!(*n.lock().unwrap(), 11);
        // akcia človeka: krátke čakanie (spánok) namiesto odmietnutia
        let r = s_ucelom(Ucel::Clovek, || p.posli(Metoda::Get, &url("/api/v1/items?q=mat"), &[], None));
        assert!(r.is_ok());
        assert_eq!(ucel(), Ucel::Pozadie, "účel sa vrátil");
    }
}

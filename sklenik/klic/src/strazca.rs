//! Tepelný strážca SKLENÍKA – zariadenie s pasívnym chladením (alebo bez chladiča) sa nesmie prehriať.
//!
//! Strážca drží teplotu pri **cieli** (napr. 60 °C na Raspberry Pi 3) a **strop** (70 °C) nikdy
//! neprekročí: podľa teploty a rýchlosti jej rastu volí **úroveň výkonu** – kombináciu najvyššieho taktu
//! a počtu pracujúcich jadier. Úrovne sú zoradené podľa odhadovaného príkonu a ponechané sú len tie, ktoré
//! za daný príkon dajú najviac práce. Znižuje rýchlo (bezpečnosť), zvyšuje pomaly (bez kmitania).
//!
//! Regulátor je čistá logika bez hardvéru – overuje sa na fyzikálnom modeli ohrevu (skúšky nižšie).
//!
//! H86 (A, 8. 12. 2026): **chladné prehrávanie** ([`ChladnePrehravanie`]) – počas filmu s hardvérovým dekodérom
//! proaktívne nižší strop taktu a najviac 2 jadrá, adaptívne podľa riadkov prehrávača `FILM_TEPLO`.

use std::path::Path;
use std::time::{Duration, Instant};

/// Úroveň výkonu: koľko jadier smie pracovať a najvyšší takt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Uroven {
    pub jadra: u32,
    pub takt_khz: u32,
    /// Odhad príkonu procesora pri plnej záťaži (pomerne, najvyššia úroveň = 1).
    pub prikon: f64,
    /// Odhad množstva práce za sekundu (pomerne, najvyššia úroveň = 1).
    pub vykon: f64,
}

/// Teplotný profil zariadenia (°C).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Profil {
    /// Teplota, pri ktorej sa má zariadenie dlhodobo držať aj pri plnej práci.
    pub ciel: f64,
    /// Teplota, ktorá sa nesmie prekročiť nikdy.
    pub strop: f64,
}

impl Profil {
    /// Profil podľa modelu (text z `/proc/device-tree/model`). Schválené R81: RPi 3 – strop 70 °C,
    /// RPi 4 a 5 – 75 °C; cieľ je o 10 °C nižšie (vlastník: minimalizovať teplotu).
    /// Teplotný profil podľa modelu. Odroid C4 (Amlogic S905X3, 12 nm) má rovnaký opatrný profil ako
    /// RPi 3 – na doske bez chladiča je to bezpečná voľba, kým sa nezmeria na skutočnom zariadení.
    /// TV krabičky (X96 Max Plus, Tanix TX68 – R117, R118) sú v uzavretej plastovej krabičke bez vetrania
    /// a známe prehrievaním (vlastník: „zvlášť X96“) – o 5 °C prísnejší profil.
    ///
    /// **H347 (vlastník 21. 12.: „mám príliš prísne pravidlá, treba ubrať – brzdiť s tým brzdením“; „reálny pohľad
    /// na teplotné prirodzené vlastnosti X96“):** S905X3 (X96 Max Plus, Odroid C4) – cieľ 60 °C, strop
    /// [`STROP_S905X3`] (72 °C, núdza 69 °C). Výskum H346 [F]: Android výrobcu X96 brzdí až od ~75 °C; X96 pri
    /// filme brzdila 62 % času (1000 MHz, 2 jadrá). Tanix TX68 a RPi bez zmeny.
    pub fn pre_model(model: &str) -> Profil {
        if je_s905x3(model) {
            Profil { ciel: CIEL_S905X3, strop: STROP_S905X3 }
        } else if je_tv_krabicka(model) {
            Profil { ciel: 55.0, strop: 65.0 }
        } else if model.contains("Raspberry Pi 4")
            || model.contains("Raspberry Pi 5")
            || model.contains("Raspberry Pi 400")
        {
            Profil { ciel: 65.0, strop: 75.0 }
        } else {
            Profil { ciel: 60.0, strop: 70.0 }
        }
    }
}

/// **H347:** cieľ profilu S905X3 (X96 Max Plus, Odroid C4) – predtým X96 55 °C, Odroid 60 °C.
pub const CIEL_S905X3: f64 = 60.0;
/// **H347:** strop profilu S905X3 – predtým X96 65 °C, Odroid 70 °C; núdza = strop − 3 = 69 °C.
pub const STROP_S905X3: f64 = 72.0;

/// **H353 – teplotné hranice S905X3 v režime používateľa** (`rezim=pouzivatel`, H340 – krabička u človeka bez
/// chladiacej podložky). ADB meranie vlastníka 21. 12. na 02 [F]: Android výrobcu pri filme ustáli čip ~90 °C, pamäť
/// DDR 92–96 °C, brzdí až na 2 jadrá a 1000 MHz a film ide plynulo; prahy výrobcu 60/75 °C passive, 85 °C hot,
/// 110 °C critical. Cieľ 65 °C, strop 82 °C – dnešnými vzťahmi brzdenie filmu od 78 °C (strop −
/// [`BRZDENIE_POD_STROPOM`]), núdza od 79 °C (strop − 3 °C) a návrat dna 1608 MHz pod 76 °C (− [`NAVRAT_DNA_C`]).
/// Vývojové krabičky (bez `rezim=pouzivatel`) ostávajú na [`CIEL_S905X3`] a [`STROP_S905X3`].
pub const CIEL_S905X3_POUZIVATEL: f64 = 65.0;
/// **H353:** strop profilu S905X3 v režime používateľa.
pub const STROP_S905X3_POUZIVATEL: f64 = 82.0;

impl Profil {
    /// **H353:** profil podľa modelu a režimu – S905X3 v režime používateľa [`CIEL_S905X3_POUZIVATEL`] /
    /// [`STROP_S905X3_POUZIVATEL`], inak presne [`Profil::pre_model`].
    pub fn pre_model_v_rezime(model: &str, pouzivatel: bool) -> Profil {
        if pouzivatel && je_s905x3(model) {
            Profil { ciel: CIEL_S905X3_POUZIVATEL, strop: STROP_S905X3_POUZIVATEL }
        } else {
            Profil::pre_model(model)
        }
    }
}

/// **H353:** riadiaca teplota v režime používateľa – vyššia z čipu a pamäte DDR (pamäť býva pri filme teplejšia,
/// 02: DDR 92–96 °C pri čipe ~90 °C); bez snímača pamäte len čip, bez čipu nič (bezpečný režim strážcu).
pub fn riadiaca_teplota(cip: Option<f64>, ddr: Option<f64>) -> Option<f64> {
    let c = cip?;
    Some(ddr.map_or(c, |d| c.max(d)))
}

/// **H353:** odkiaľ je riadiaca teplota – `"ddr"`, keď je pamäť teplejšia ako čip, inak `"cip"`.
pub fn zdroj_riadenia(cip: Option<f64>, ddr: Option<f64>) -> &'static str {
    match (cip, ddr) {
        (Some(c), Some(d)) if d > c => "ddr",
        _ => "cip",
    }
}

/// **H353:** poistka horúčavy v režime používateľa – riadiaca teplota aspoň toľko °C …
pub const POISTKA_HORUCAVY_C: f64 = 90.0;
/// **H353:** … dlhšie ako toľko sekúnd počas filmu človeka → film na pauzu a oznam na TV.
pub const POISTKA_HORUCAVY_S: f64 = 60.0;
/// **H353:** odpočet poistky sa zruší až pod týmto prahom (°C) – jeden pokles snímača o pol stupňa ho nezruší.
pub const POISTKA_HORUCAVY_ZRUS_C: f64 = 88.0;

/// **H353:** druh oznamu poistky horúčavy pre Domov (`OTAZKA id=… druh=teplo_horuce`, panel s tlačidlom OK).
pub const DRUH_OZNAMU_HORUCAVY: &str = "teplo_horuce";

/// **H353:** poistka horúčavy (len režim používateľa na S905X3). Kritický bod jadra (110 °C) ostáva nad ňou.
/// Po zásahu sa odpočet začne znova – keď človek film pustí a krabička je stále nad [`POISTKA_HORUCAVY_C`],
/// po ďalších [`POISTKA_HORUCAVY_S`] sa film pozastaví znova.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PoistkaHorucavy {
    /// od kedy (s, čas volajúceho) je teplota nad prahom
    od_s: Option<f64>,
}

impl PoistkaHorucavy {
    /// Krok: `teraz_s` – monotónny čas v sekundách. Vráti `true`, keď treba film pozastaviť (raz za odpočet).
    pub fn krok(&mut self, teplota: Option<f64>, film_cloveka: bool, teraz_s: f64) -> bool {
        let Some(t) = teplota.filter(|_| film_cloveka) else {
            self.od_s = None;
            return false;
        };
        if t < POISTKA_HORUCAVY_ZRUS_C || (t < POISTKA_HORUCAVY_C && self.od_s.is_none()) {
            self.od_s = None;
            return false;
        }
        let od = *self.od_s.get_or_insert(teraz_s);
        if teraz_s - od > POISTKA_HORUCAVY_S {
            self.od_s = None;
            return true;
        }
        false
    }

    /// Sekundy nad prahom (pre denník), ak odpočet beží.
    pub fn nad_prahom_s(&self, teraz_s: f64) -> Option<f64> {
        self.od_s.map(|od| teraz_s - od)
    }
}

/// **H357:** toľký zásah poistky [`PoistkaHorucavy`] v okne [`BRZDA_OKNO_S`] film **zastaví** (nie pauza) – inak by
/// sa film pozastavoval a púšťal donekonečna.
pub const BRZDA_ZASAHOV: usize = 3;
/// **H357:** okno počítania zásahov poistky (s) – 30 min.
pub const BRZDA_OKNO_S: f64 = 30.0 * 60.0;
/// **H357:** riadiaca teplota aspoň toľko °C počas filmu človeka ([`BRZDA_CITANI`] krokov po sebe) → film hneď stop.
pub const BRZDA_HNED_C: f64 = 100.0;
/// **H357:** po zastavení filmu toľko sekúnd chladenia – dno filmu neplatí, nový film sa nespustí, Domov ukáže oznam.
pub const BRZDA_CHLADENIE_S: f64 = 10.0 * 60.0;
/// **H357:** riadiaca teplota aspoň toľko °C ([`BRZDA_CITANI`] krokov po sebe, aj bez filmu) → riadené vypnutie
/// krabičky KLÍČOM; kritický bod jadra (110 °C, `cpu-critical` a `ddr-critical` v dtb) je posledná záchrana.
pub const VYPNUTIE_HORUCAVOU_C: f64 = 105.0;
/// **H357:** toľko čítaní snímača po sebe nad prahom – jeden zlý údaj snímača nezastaví film ani nevypne krabičku.
pub const BRZDA_CITANI: u32 = 2;
/// **H357:** film spustený počas chladenia sa znova zastaví najskôr po toľkých sekundách (Domov film končí chvíľu).
pub const BRZDA_OPAKOVANIE_STOPU_S: f64 = 10.0;
/// **H357:** druh oznamu chladenia pre Domov (`OTAZKA id=… druh=teplo_chladi minut=<n>`, panel s tlačidlom OK).
pub const DRUH_OZNAMU_CHLADENIA: &str = "teplo_chladi";

/// **H357:** prečo tvrdá brzda film zastavila.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DovodStopu {
    /// [`BRZDA_ZASAHOV`]. zásah poistky za [`BRZDA_OKNO_S`]
    TretiZasah,
    /// riadiaca teplota aspoň [`BRZDA_HNED_C`]
    Nad100,
    /// človek pustil film počas chladenia
    PocasChladenia,
}

impl DovodStopu {
    /// Slovo do denníka (`TEPLO_BRZDA dovod=…`).
    pub fn slovo(self) -> &'static str {
        match self {
            DovodStopu::TretiZasah => "treti_zasah_za_30_min",
            DovodStopu::Nad100 => "nad_100C",
            DovodStopu::PocasChladenia => "film_pocas_chladenia",
        }
    }
}

/// **H357:** čo má správca urobiť po kroku tvrdej brzdy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZasahHorucavy {
    /// nič
    Nic,
    /// film na pauzu (poistka H353 – 1. a 2. zásah za 30 min)
    Pauza,
    /// film zastaviť (Stop) a začať (alebo držať) chladenie
    Stop(DovodStopu),
    /// chladenie skončilo – normál
    KoniecChladenia,
    /// riadené vypnutie krabičky
    Vypnut,
}

/// **H357 – tvrdá brzda tepelnej poistky** (režim používateľa na S905X3). Nad poistkou H353 (90 °C / 60 s → pauza):
/// - **3. zásah za 30 min** alebo **≥ 100 °C** počas filmu → film **stop** a [`BRZDA_CHLADENIE_S`] chladenia (dno filmu
///   neplatí, strážca smie na minimum; film pustený v tom čase sa znova zastaví, Domov ukáže oznam), potom normál;
/// - **≥ 105 °C** (aj bez filmu) → riadené vypnutie s riadkom do denníka.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BrzdaHorucavy {
    poistka: PoistkaHorucavy,
    /// časy zásahov poistky (s) v okne [`BRZDA_OKNO_S`]
    zasahy_s: Vec<f64>,
    /// chladenie do (s)
    chladi_do_s: Option<f64>,
    /// posledný stop (s) – opakovanie stopu počas chladenia najskôr po [`BRZDA_OPAKOVANIE_STOPU_S`]
    posledny_stop_s: Option<f64>,
    nad_100: u32,
    nad_105: u32,
    vypnut_hlasene: bool,
}

impl BrzdaHorucavy {
    /// Krok strážcu: `teplota` riadiaca (max čip, DDR), `film_cloveka` = Domov prehráva, `teraz_s` monotónne.
    pub fn krok(&mut self, teplota: Option<f64>, film_cloveka: bool, teraz_s: f64) -> ZasahHorucavy {
        // riadené vypnutie – aj bez filmu, len raz
        self.nad_105 = if teplota.is_some_and(|t| t >= VYPNUTIE_HORUCAVOU_C) { self.nad_105 + 1 } else { 0 };
        if self.nad_105 >= BRZDA_CITANI && !self.vypnut_hlasene {
            self.vypnut_hlasene = true;
            return ZasahHorucavy::Vypnut;
        }
        self.nad_100 =
            if film_cloveka && teplota.is_some_and(|t| t >= BRZDA_HNED_C) { self.nad_100 + 1 } else { 0 };
        if let Some(do_s) = self.chladi_do_s {
            if teraz_s >= do_s {
                self.chladi_do_s = None;
                self.posledny_stop_s = None;
                self.poistka = PoistkaHorucavy::default();
                return ZasahHorucavy::KoniecChladenia;
            }
            self.poistka = PoistkaHorucavy::default();
            if film_cloveka && self.posledny_stop_s.is_none_or(|p| teraz_s - p >= BRZDA_OPAKOVANIE_STOPU_S) {
                self.posledny_stop_s = Some(teraz_s);
                return ZasahHorucavy::Stop(DovodStopu::PocasChladenia);
            }
            return ZasahHorucavy::Nic;
        }
        if self.nad_100 >= BRZDA_CITANI {
            return self.zastav(DovodStopu::Nad100, teraz_s);
        }
        if self.poistka.krok(teplota, film_cloveka, teraz_s) {
            self.zasahy_s.retain(|&z| teraz_s - z < BRZDA_OKNO_S);
            self.zasahy_s.push(teraz_s);
            if self.zasahy_s.len() >= BRZDA_ZASAHOV {
                return self.zastav(DovodStopu::TretiZasah, teraz_s);
            }
            return ZasahHorucavy::Pauza;
        }
        ZasahHorucavy::Nic
    }

    fn zastav(&mut self, d: DovodStopu, teraz_s: f64) -> ZasahHorucavy {
        self.zasahy_s.clear();
        self.nad_100 = 0;
        self.poistka = PoistkaHorucavy::default();
        self.chladi_do_s = Some(teraz_s + BRZDA_CHLADENIE_S);
        self.posledny_stop_s = Some(teraz_s);
        ZasahHorucavy::Stop(d)
    }

    /// Beží chladenie (dno filmu neplatí, nový film sa nespustí)?
    pub fn chladi(&self, teraz_s: f64) -> bool {
        self.chladi_do_s.is_some_and(|d| teraz_s < d)
    }

    /// Zostávajúce celé minúty chladenia (zaokrúhlené nahor), ak chladenie beží.
    pub fn zostava_min(&self, teraz_s: f64) -> Option<u64> {
        self.chladi_do_s.filter(|&d| teraz_s < d).map(|d| ((d - teraz_s) / 60.0).ceil().max(1.0) as u64)
    }

    /// Zásahy poistky v okne [`BRZDA_OKNO_S`].
    pub fn zasahov_v_okne(&self, teraz_s: f64) -> usize {
        self.zasahy_s.iter().filter(|&&z| teraz_s - z < BRZDA_OKNO_S).count()
    }

    /// Sekundy nad prahom poistky (pre denník), ak odpočet beží.
    pub fn nad_prahom_s(&self, teraz_s: f64) -> Option<f64> {
        self.poistka.nad_prahom_s(teraz_s)
    }
}

/// **H357:** kritické body teplotných zón jadra (`/sys/class/thermal/thermal_zone*/trip_point_*`, typ `critical`) –
/// `(zóna, °C)`. Prázdne = jadro kritický bod nemá (krabičku pri prehriatí nevypne).
pub fn kriticke_body(koren: &std::path::Path) -> Vec<(String, f64)> {
    let mut v = Vec::new();
    let Ok(zony) = std::fs::read_dir(koren) else { return v };
    let mut zony: Vec<_> = zony.flatten().map(|z| z.path()).collect();
    zony.sort();
    for z in zony {
        let meno = z.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default();
        if !meno.starts_with("thermal_zone") {
            continue;
        }
        let typ_zony = std::fs::read_to_string(z.join("type")).map(|t| t.trim().to_string()).unwrap_or(meno);
        for i in 0..16 {
            let Ok(typ) = std::fs::read_to_string(z.join(format!("trip_point_{i}_type"))) else { break };
            if typ.trim() == "critical"
                && let Some(t) = std::fs::read_to_string(z.join(format!("trip_point_{i}_temp")))
                    .ok()
                    .and_then(|t| t.trim().parse::<f64>().ok())
            {
                v.push((typ_zony.clone(), t / 1000.0));
            }
        }
    }
    v
}

/// **H347:** doska s Amlogic S905X3 – X96 Max Plus (TV krabička) alebo Odroid C4 (podľa mena modelu).
pub fn je_s905x3(model: &str) -> bool {
    model.contains("X96") || model.contains("ODROID-C4")
}

/// TV krabička (podľa mena modelu v popise hardvéru, ktoré dáva SKLENÍK na karte).
pub fn je_tv_krabicka(model: &str) -> bool {
    ["X96", "Tanix", "TANIX", "TX68"].iter().any(|m| model.contains(m))
}

/// R188, R190: dosky s chladnými ovládačmi KLÍČA (R158–R191: vlastný obraz cez KMS, USB spí, sieť v troch
/// stupňoch, takt VPU, CEC, strážca HDMI, odpojené radiče, spánok jadier, tepelný pokus) – TV krabičky,
/// Odroid C4 (ten istý čip Amlogic S905X3 ako X96 Max Plus) a Raspberry Pi (obraz cez KMS – jadro vc4).
/// Časti, ktoré doska nemá (takt VPU, spánok jadier), sa vynechajú samy.
pub fn ma_chladnu_sadu(model: &str) -> bool {
    je_tv_krabicka(model) || model.contains("ODROID-C4") || model.contains("Raspberry Pi")
}

/// R194: smú sa jadrá vypínať (CPU hotplug)? RPi 5: firmvér jadro po vypnutí už nespustí („CPU3: failed to
/// come online“, potom „psci: failed to boot CPU3 (-22)“ – 2. kolo meraní 24. 11.). RPi 1–3 a Zero 2 W
/// štartujú jadrá cez „spin-table“ – vypnúť sa nedajú vôbec. Inde (RPi 4, Amlogic, Allwinner) áno.
pub fn smie_parkovat(model: &str) -> bool {
    !model.contains("Raspberry Pi 5")
        && !model.contains("Raspberry Pi 500")
        && !model.contains("Compute Module 5")
}

/// Úrovne výkonu z dostupných taktov a počtu jadier. Napätie rastie s taktom, takže príkon jadra sa
/// odhaduje ako f · V², V ≈ 0,8 + 0,2 · f/fmax. Zostanú len úrovne, ktoré pri vyššom príkone dajú aj viac
/// práce (Paretova hranica).
pub fn urovne(takty_khz: &[u32], jadier: u32) -> Vec<Uroven> {
    let mut takty: Vec<u32> = takty_khz.iter().copied().filter(|t| *t > 0).collect();
    takty.sort_unstable();
    takty.dedup();
    let jadier = jadier.max(1);
    let fmax = *takty.last().unwrap_or(&1) as f64;
    let mut vsetky: Vec<Uroven> = Vec::new();
    for &t in &takty {
        let f = t as f64 / fmax;
        let v = 0.8 + 0.2 * f;
        for j in 1..=jadier {
            vsetky.push(Uroven {
                jadra: j,
                takt_khz: t,
                prikon: j as f64 * f * v * v / jadier as f64,
                vykon: j as f64 * f / jadier as f64,
            });
        }
    }
    if vsetky.is_empty() {
        vsetky = (1..=jadier)
            .map(|j| Uroven {
                jadra: j,
                takt_khz: 0,
                prikon: j as f64 / jadier as f64,
                vykon: j as f64 / jadier as f64,
            })
            .collect();
    }
    vsetky.sort_by(|a, b| a.prikon.total_cmp(&b.prikon).then(b.vykon.total_cmp(&a.vykon)));
    let mut hranica: Vec<Uroven> = Vec::new();
    for u in vsetky {
        if hranica.last().is_none_or(|p| u.vykon > p.vykon + 1e-9) {
            hranica.push(u);
        }
    }
    hranica
}

/// Regulátor teploty.
#[derive(Debug, Clone)]
pub struct Regulator {
    urovne: Vec<Uroven>,
    profil: Profil,
    index: usize,
    posledna: Option<f64>,
    /// Vyhladená rýchlosť zmeny teploty (°C/s).
    sklon: f64,
    od_zmeny: f64,
    /// Predpoveď z modelu okolia (R125): kam sa teplota pri terajšej záťaži ustáli.
    ustalena: Option<f64>,
    /// Úspora v nečinnosti pri horúcom okolí (R126): v nečinnosti najviac úsporná úroveň.
    uspora: bool,
    /// Parkovanie jadier v pokoji (R161, TV krabičky).
    parkovanie: bool,
    necinny_s: f64,
    /// Úroveň pred zaparkovaním – keď príde práca, vráti sa na ňu hneď.
    pred_parkovanim: Option<usize>,
    /// R248: skúšky bežia (video, meranie HEVC) – všetky jadrá a plný takt, kým to teplota dovolí.
    naplno: bool,
}

/// Po koľkých sekundách nečinnosti sa jadrá zaparkujú.
const PARKOVANIE_PO_S: f64 = 20.0;

/// Ako ďaleko dopredu (s) regulátor predpovedá teplotu.
const HORIZONT_S: f64 = 30.0;
/// Rezerva pod stropom, pri ktorej sa okamžite prejde na najnižšiu úroveň.
const NUDZA_POD_STROPOM: f64 = 3.0;
/// Vyťaženie, pod ktorým je procesor nečinný (strážca KLÍČ a obrazovka spotrebujú okolo 1 %).
pub const NECINNOST: f64 = 0.15;

impl Regulator {
    /// Začína opatrne – na najvyššej úrovni s príkonom najviac polovičným; teplotu si najprv overí.
    pub fn novy(urovne: Vec<Uroven>, profil: Profil) -> Regulator {
        assert!(!urovne.is_empty(), "aspoň jedna úroveň výkonu");
        let index = urovne.iter().rposition(|u| u.prikon <= 0.5).unwrap_or(0);
        Regulator {
            urovne,
            profil,
            index,
            posledna: None,
            sklon: 0.0,
            od_zmeny: 0.0,
            ustalena: None,
            uspora: false,
            parkovanie: false,
            necinny_s: 0.0,
            pred_parkovanim: None,
            naplno: false,
        }
    }

    /// R248: počas skúšok (video, meranie dekodéra HEVC) **naplno** – všetky jadrá, najvyššia úroveň, bez
    /// parkovania – kým je teplota aspoň 2 °C pod cieľom; teplejšie sa reguluje ako obvykle. Odroid C4 27. 11.
    /// (rýchla skúška R244): meranie HEVC začalo pri zaparkovaných jadrách – len 1 vlákno a takt 1000–1608 MHz.
    pub fn nastav_naplno(&mut self, naplno: bool) {
        if naplno && !self.naplno && self.posledna.is_none_or(|t| t < self.profil.ciel - 2.0) {
            self.pred_parkovanim = None;
            self.necinny_s = 0.0;
            self.nastav(self.urovne.len() - 1);
        }
        self.naplno = naplno;
    }

    /// R161: parkovanie jadier v pokoji (TV krabičky). Nečinné, ale zapnuté jadrá stále žerú prúd únikom
    /// (rastie s teplotou exponenciálne); vypnuté jadro odpojí firmvér (PSCI CPU_OFF) od napájania. Po 20 s
    /// nečinnosti ostane jedno jadro na najnižšom takte; keď príde práca, strážca sa **hneď** vráti na
    /// predošlú úroveň (nie po krokoch) – odozva ostáva, teplo v pokoji klesne.
    pub fn nastav_parkovanie(&mut self, parkovanie: bool) {
        self.parkovanie = parkovanie;
        self.necinny_s = 0.0;
        if !parkovanie && let Some(p) = self.pred_parkovanim.take() {
            self.nastav(p.min(self.urovne.len() - 1));
        }
    }

    pub fn zaparkovane(&self) -> bool {
        self.pred_parkovanim.is_some()
    }

    /// R126: pri horúcom okolí sa aj nečinnosť šetrí – každý watt navyše zostáva v doske (poučenie z vrtov
    /// a Venuše: keď je okolie horúce, jediná páka je vlastný ohrev). V nečinnosti strážca klesne na úspornú
    /// úroveň (najviac polovičný príkon); keď príde práca, zvyšuje ako obvykle.
    pub fn nastav_usporu(&mut self, uspora: bool) {
        self.uspora = uspora;
    }

    /// Najvyššia úsporná úroveň (príkon najviac polovičný).
    fn usporna(&self) -> usize {
        self.urovne.iter().rposition(|u| u.prikon <= 0.5).unwrap_or(0)
    }

    /// Predpoveď ustálenej teploty z modelu okolia (R125, `okolie.rs`): teplota + sklon · τ z minútových
    /// priemerov. Strážca podľa nej zníži výkon skôr, než teplota cieľ prekročí, a nezvýši ho, ak by sa
    /// teplota ustálila nad cieľom (poučenie z automobilov a prediktívneho riadenia MPC).
    pub fn nastav_predpoved(&mut self, ustalena: Option<f64>) {
        self.ustalena = ustalena;
    }

    pub fn profil(&self) -> Profil {
        self.profil
    }

    pub fn uroven(&self) -> Uroven {
        self.urovne[self.index]
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn pocet_urovni(&self) -> usize {
        self.urovne.len()
    }

    /// H86: núdza pod stropom – teplota je pri strope (strop − 3 °C; regulátor ide hneď na najnižšiu úroveň) alebo
    /// ešte nie je známa (aj bezpečný režim bez snímača). Vtedy nič (ani dno chladného prehrávania) nesmie držať
    /// výkon vyššie. Predpoveď z rastu sa nepočíta: jeden skok snímača o 0,5 °C dá predpoveď o ~4,5 °C vyššie
    /// a dno by pri filme len blikalo.
    pub fn nudza(&self) -> bool {
        self.posledna.is_none_or(|t| t >= self.profil.strop - NUDZA_POD_STROPOM)
    }

    /// Teplota o 30 s pri terajšom raste (pre tepelný rozpočet programov – R127).
    pub fn predpoved_30s(&self) -> Option<f64> {
        self.posledna.map(|t| t + self.sklon.max(0.0) * HORIZONT_S)
    }

    /// Jeden krok regulácie: aktuálna teplota a čas od posledného kroku. Vráti zvolenú úroveň.
    /// Vyťaženie procesora nie je známe – strážca sa správa opatrne, akoby procesor pracoval.
    pub fn krok(&mut self, teplota: f64, dt_s: f64) -> Uroven {
        self.krok_s_vytazenim(teplota, dt_s, None)
    }

    /// Krok regulácie s vyťažením procesora (R110): podiel času, keď povolené jadrá pracovali (0–1).
    ///
    /// Zníženie výkonu chladí len vtedy, keď procesor pracuje. V nečinnosti (napr. RPi 3 v plastovej
    /// krabičke, ktorá sa sama od seba ustáli okolo 60 °C) by znižovanie nič neochladilo, len by zobralo výkon
    /// pre prácu, ktorá príde – strážca preto v nečinnosti výkon drží a postupne vracia. Pri strope a pri
    /// rýchlom raste teploty znižuje vždy (bezpečnosť má prednosť).
    pub fn krok_s_vytazenim(&mut self, teplota: f64, dt_s: f64, vytazenie: Option<f64>) -> Uroven {
        let dt = dt_s.max(1e-3);
        if let Some(p) = self.posledna {
            self.sklon = 0.7 * self.sklon + 0.3 * (teplota - p) / dt;
        }
        self.posledna = Some(teplota);
        self.od_zmeny += dt;
        let Profil { ciel, strop } = self.profil;
        let predikcia = teplota + self.sklon.max(0.0) * HORIZONT_S;
        let necinny = vytazenie.is_some_and(|v| v < NECINNOST);
        // R125: pri práci sa teplota ustáli nad cieľom – znížiť už teraz (pomalšie, raz za 20 s)
        let ustali_sa_nad = !necinny && self.ustalena.is_some_and(|u| u > ciel + 2.0) && teplota > ciel - 8.0;
        let ustali_sa_pod = self.ustalena.is_none_or(|u| u < ciel - 1.0);
        if teplota >= strop - NUDZA_POD_STROPOM {
            self.pred_parkovanim = None;
            self.nastav(0);
            return self.uroven();
        }
        // R248: skúšky – naplno, kým to teplota dovolí
        if self.naplno && teplota < ciel - 2.0 && predikcia < strop - NUDZA_POD_STROPOM {
            self.pred_parkovanim = None;
            self.necinny_s = 0.0;
            self.nastav(self.urovne.len() - 1);
            return self.uroven();
        }
        if self.parkovanie
            && !self.naplno
            && let Some(v) = vytazenie
        {
            if v < NECINNOST {
                self.necinny_s += dt;
                if self.necinny_s >= PARKOVANIE_PO_S && self.pred_parkovanim.is_none() && self.index > 0 {
                    self.pred_parkovanim = Some(self.index);
                    self.nastav(0);
                }
                if self.pred_parkovanim.is_some() {
                    return self.uroven();
                }
            } else {
                self.necinny_s = 0.0;
                if let Some(p) = self.pred_parkovanim.take() {
                    // práca prišla – späť hneď, ak to teplota dovolí (inak bežné zvyšovanie po krokoch)
                    if predikcia < ciel {
                        self.nastav(p.min(self.urovne.len() - 1));
                    }
                    return self.uroven();
                }
            }
        }
        if self.uspora && necinny && self.index > self.usporna() && self.od_zmeny >= 5.0 {
            self.nastav(self.index - 1);
        } else if ((predikcia > strop - NUDZA_POD_STROPOM || (teplota > ciel && !necinny))
            && self.od_zmeny >= 2.0)
            || (ustali_sa_nad && self.od_zmeny >= 20.0)
        {
            self.nastav(self.index.saturating_sub(1));
        } else if self.od_zmeny >= 5.0
            && ((teplota < ciel - 4.0 && predikcia < ciel && (necinny || ustali_sa_pod))
                || (necinny && teplota <= ciel + 2.0 && self.sklon <= 0.005))
            && !(self.uspora && necinny && self.index >= self.usporna())
        {
            self.nastav((self.index + 1).min(self.urovne.len() - 1));
        }
        self.uroven()
    }

    fn nastav(&mut self, index: usize) {
        if index != self.index {
            self.index = index;
            self.od_zmeny = 0.0;
        }
    }
}

/// Krivka ventilátora (ak zariadenie nejaký má, napr. skrinka Pironman 5 alebo oficiálny chladič RPi 5).
/// Šetrí energiu a predlžuje životnosť: pod `ciel − 5 °C` je ventilátor vypnutý, potom sa po krokoch
/// zrýchľuje až po plný výkon 5 °C pod stropom. Vypína sa až o 4 °C nižšie, než sa zapol (bez cvakania).
/// Vráti stupeň 0..=`najvyssi`.
pub fn stupen_ventilatora(teplota: f64, profil: Profil, najvyssi: u32, terajsi: u32) -> u32 {
    if najvyssi == 0 {
        return 0;
    }
    let zaciatok = profil.ciel - 5.0;
    let plny = profil.strop - 5.0;
    let ziadany = |t: f64| -> u32 {
        if t < zaciatok {
            0
        } else if t >= plny {
            najvyssi
        } else {
            1 + ((t - zaciatok) / (plny - zaciatok) * (najvyssi - 1) as f64).floor() as u32
        }
    };
    let novy = ziadany(teplota);
    if novy >= terajsi { novy } else { ziadany(teplota + 4.0).min(terajsi) }
}

/// Rozhranie hardvéru, ktorý strážca riadi.
pub trait Hardver {
    /// Najvyššia teplota zo všetkých snímačov (°C), ak nejaký je.
    fn teplota(&mut self) -> Option<f64>;
    /// Dostupné takty (kHz); prázdne, ak sa takt nedá riadiť.
    fn takty(&self) -> Vec<u32>;
    fn jadier(&self) -> u32;
    /// Uplatní úroveň (najvyšší takt, počet jadier). Čo sa nedá, ticho preskočí.
    fn uplatni(&mut self, uroven: &Uroven);
}

/// Dostupné takty skupiny jadier (kHz) zo súborov cpufreq (`…/cpufreq/policy0`): `scaling_available_frequencies`,
/// inak aspoň `cpuinfo_min_freq` a `cpuinfo_max_freq`; prázdne, ak sa takt nedá riadiť.
pub fn takty_politiky(politika: &Path) -> Vec<u32> {
    let citaj = |meno: &str| std::fs::read_to_string(politika.join(meno)).ok();
    let mut takty: Vec<u32> = citaj("scaling_available_frequencies")
        .map(|s| s.split_whitespace().filter_map(|x| x.parse().ok()).collect())
        .unwrap_or_default();
    if takty.is_empty() {
        takty = ["cpuinfo_min_freq", "cpuinfo_max_freq"]
            .iter()
            .filter_map(|f| citaj(f)?.trim().parse().ok())
            .collect();
    }
    takty
}

// ---------------------------------------------------------------- H86: chladné prehrávanie

/// H86: ovládače hardvérových dekodérov videa (V4L2), pri ktorých procesor počas filmu len rozoberá kontajner,
/// dekóduje zvuk a odovzdáva pakety (meson-vdec – S905X3: X96, Odroid C4; bcm2835-codec – Raspberry Pi). Softvérový
/// dekodér (`sw-hevc`, `sw-h264` – `prehravac_sw`) potrebuje plný výkon, chladné prehrávanie ho nepoužíva.
pub const HW_DEKODERY: [&str; 2] = ["meson-vdec", "bcm2835-codec"];

/// H86: súbor stavu chladného prehrávania (tmpfs, ako `/run/sklenik/hlasitost`) – cesta od koreňa. Zapisuje KLÍČ
/// (`<úroveň>/<najvyššia>` počas chladného prehrávania, inak súbor nie je), číta prehrávač do `FILM_TEPLO … chladne=`.
pub const SUBOR_CHLADNEHO: &str = "run/sklenik/chladne";

/// Stupne chladného prehrávania – podiely najvyššieho taktu (dno, začiatok, medzistupeň); nad nimi je normál.
const PODIELY_STUPNOV: [f64; 3] = [0.4, 0.6, 0.8];
/// Ktorý z [`PODIELY_STUPNOV`] je začiatok filmu (~60 % najvyššieho taktu – S905X3: 1200 z 1908 MHz).
const STUPEN_ZACIATKU: usize = 1;
/// Najviac jadier počas chladného prehrávania (len kde sa jadrá dajú vypnúť – R194).
pub const JADIER_PRI_FILME: u32 = 2;
/// Poistka: bez znamenia prehrávača (`FILM verzia=`, `FILM_TEPLO` každých 30 s) dlhšie → normál.
pub const LEHOTA_ZIVOTA: Duration = Duration::from_secs(75);
/// Kratší úsek (koniec filmu, prvé sekundy) sa nehodnotí.
const NAJKRATSI_USEK_S: f64 = 10.0;
/// Pri pokoji sa strop zníži, keď je teplota vyššia než cieľ − 3 °C.
const POD_CIELOM_C: f64 = 3.0;
/// Vyťaženie blízko stropu (% jedného jadra): hlavné vlákno slučky alebo celý proces na povolené jadro.
const CPU_BLIZKO_STROPU: f64 = 70.0;
/// Najmenej vynechaných snímok (alebo 0,5 % zobrazených) v úseku bez posunu = zhoršenie.
const PRAH_VYNECHANYCH: u64 = 3;
/// H133: jadrá na dne chladného prehrávania (najnižší stupeň), kde sa jadrá dajú vypnúť. 02 X96 8. 12. [F]: IPTV
/// 1080p25 H.264 aj S3 HEVC 1080p pri 1000 MHz a 1 jadre – 750/750 a 720/720 snímok za 30 s, 0 vynechaných,
/// `cpu_pct` 5–14 % jedného jadra (vyššie stupne ostávajú na [`JADIER_PRI_FILME`]).
pub const JADIER_NA_DNE: u32 = 1;
/// H133: časová konštanta dosky v krabičke (s) – 02 X96 8. 12. (dvojuzlový model nad 99 bodmi `FILM_TEPLO`
/// a `plagáty`, 19:55–21:31): doska 840 s (rozsah s podobnou chybou 600–1200 s), čip nad doskou ~20 s.
pub const TAU_TV_KRABICKY_S: f64 = 840.0;
/// H133: časová konštanta ostatných dosiek, kým ju okolie (R123) nezmeria – RPi 3 v plastovej krabičke 610 s.
pub const TAU_DOSKY_S: f64 = 600.0;
/// H133: ako ďaleko dopredu predpoveď filmu pozerá (s) – 10 min, kratšie než τ dosky.
pub const HORIZONT_FILMU_S: f64 = 600.0;
/// H133: rezerva predpovede pod stropom (°C) – keď by teplota o [`HORIZONT_FILMU_S`] prekročila strop − rezerva,
/// strážca ide na dno hneď (nie po stupni za 30 s) a nezvyšuje pre dlhé kolo ani vyťaženie – len pre chýbajúce snímky.
pub const REZERVA_PREDPOVEDE_C: f64 = 1.0;
/// H133: obnovenia bez dát z kontajnera v úseku, od ktorých sú vynechané snímky hladovaním siete (nie výkonom).
/// H139 (D2): 10 → 30 (a najmenej 5 % zobrazených snímok) – 02 X96 8. 12. 20:24:22 rozbeh na 1 jadre `bez_udajov=14`
/// pri `cpu_pct=38` (výkon, nie sieť), skutočné hladovanie siete 20:28:24 `bez_udajov=753`.
const PRAH_HLADOVANIA: u64 = 30;
/// H139 (D2): vyťaženie (% jedného jadra – hlavné vlákno, alebo proces na povolené jadro), od ktorého prázdna fronta
/// kontajnera nie je hladovanie siete, ale následok nedostatku výkonu (sieťové vlákno súperí so slučkou) – úsek sa
/// na snímky hodnotí.
const CPU_ZATAZ_HLADOVANIA: f64 = 80.0;
/// H139 (D1): proces prehrávača (% jedného jadra), pod ktorým smie dno po úseku bez vynechaných snímok prejsť z
/// rozbehu na [`JADIER_NA_DNE`] (8. 12.: ustálené prehrávanie na 1 jadre 5–22 %, rozbeh na 1 jadre 38–44 % so 7 a 12
/// vynechanými snímkami).
const CPU_NA_JEDNO_JADRO: f64 = 50.0;
/// H133: riadok `FILM_CHLAD` počas filmu najviac raz za minútu.
pub const RIADOK_STAVU: Duration = Duration::from_secs(60);
/// **H171:** po zvýšení úrovne pre vynechané snímky sa účinok meria na toľkých ďalších hodnotených úsekoch (30 s).
const USEKOV_OVERENIA: u32 = 2;
/// H133: vzorka teploty pre predpoveď každých 10 s, posledných 5 min (regresná priamka cez 30 bodov).
const VZORKA_VYHLADU_S: f64 = 10.0;
const OKNO_VYHLADU_S: f64 = 300.0;
/// H133: predpoveď až po 90 s filmu – rýchly uzol čipu (τ ~20 s) sa po štarte dekodéra ustáli za ~3 τ; skorší sklon
/// by predpovedal ustálenú teplotu o desiatky °C vyššie.
const VYHLAD_OD_S: f64 = 90.0;

/// H133: **predpoveď teploty podľa sklonu krivky** (Newtonov zákon ochladzovania, jednoduchý RC model dosky):
/// dT/dt = (T∞ − T)/τ ⇒ T∞ = T + τ·dT/dt a T(t + H) = T∞ + (T − T∞)·e^(−H/τ). Sklon je regresná priamka
/// (najmenšie štvorce) cez vzorky posledných 5 min – jeden skok snímača o 0,5 °C ju takmer nepohne.
#[derive(Debug, Clone, Default)]
pub struct VyhladTeploty {
    zaciatok: Option<Instant>,
    /// (s od začiatku, °C)
    body: Vec<(f64, f64)>,
}

/// H133: predpoveď – sklon (°C/s), ustálená teplota a teplota o horizont.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Predpoved {
    pub teplota: f64,
    pub sklon: f64,
    pub ustalena: f64,
    pub o_horizont: f64,
}

impl VyhladTeploty {
    /// Vzorka teploty (volá sa v každom kroku strážcu; uloží sa najviac raz za 10 s).
    pub fn vzorka(&mut self, teraz: Instant, t: f64) {
        // H139 (d1): NaN alebo nekonečno by v `predpoved` dalo NaN hranice `clamp` (panika v PID 1)
        if !t.is_finite() {
            return;
        }
        let z = *self.zaciatok.get_or_insert(teraz);
        let s = teraz.saturating_duration_since(z).as_secs_f64();
        if self.body.last().is_some_and(|(p, _)| s - p < VZORKA_VYHLADU_S) {
            return;
        }
        self.body.push((s, t));
        let od = s - OKNO_VYHLADU_S;
        self.body.retain(|(x, _)| *x >= od);
    }

    /// Predpoveď s časovou konštantou `tau_s` o `horizont_s`; `None` prvých 90 s alebo pri malom počte vzoriek.
    pub fn predpoved(&self, tau_s: f64, horizont_s: f64) -> Option<Predpoved> {
        let (posledny, _) = *self.body.last()?;
        if posledny < VYHLAD_OD_S || self.body.len() < 6 {
            return None;
        }
        // regresná priamka len cez vzorky po ustálení čipu (od 60 s)
        let b: Vec<(f64, f64)> = self.body.iter().copied().filter(|(s, _)| *s >= 60.0).collect();
        if b.len() < 3 {
            return None;
        }
        let n = b.len() as f64;
        let sx: f64 = b.iter().map(|p| p.0).sum();
        let sy: f64 = b.iter().map(|p| p.1).sum();
        let sxx: f64 = b.iter().map(|p| p.0 * p.0).sum();
        let sxy: f64 = b.iter().map(|p| p.0 * p.1).sum();
        let d = n * sxx - sx * sx;
        if d.abs() < 1e-9 {
            return None;
        }
        let sklon = (n * sxy - sx * sy) / d;
        let teplota = (sy - sklon * sx) / n + sklon * posledny;
        let tau = tau_s.clamp(60.0, 7200.0);
        // ustálená teplota najviac 40 °C nad terajšou (ochrana proti šumu pri krátkom okne)
        let ustalena = (teplota + tau * sklon).clamp(teplota - 40.0, teplota + 40.0);
        let o_horizont = ustalena + (teplota - ustalena) * (-horizont_s / tau).exp();
        Some(Predpoved { teplota, sklon, ustalena, o_horizont })
    }
}

/// H86: je ovládač dekodéra hardvérový ([`HW_DEKODERY`])?
pub fn hw_dekoder(ovladac: &str) -> bool {
    HW_DEKODERY.contains(&ovladac)
}

/// H86: stupne chladného prehrávania z dostupných taktov – spomedzi taktov nižších než najvyšší takt najbližší
/// k 40, 60 a 80 % najvyššieho (pri zhode nižší), bez opakovania. Vráti (stupne vzostupne, index začiatku ~60 %);
/// `None`, keď nižší takt nie je (takt sa nedá riadiť). S905X3 (100–1908 MHz): 667, **1200**, 1512 MHz; RPi 3 B+
/// (H369: `raspberrypi-cpufreq` 600–1400 MHz po 100 MHz): 600, **800**, 1100 MHz – pod 60 °C ich ruší
/// [`VolnoChladnejRpi3`].
pub fn stupne_prehravania(takty_khz: &[u32]) -> Option<(Vec<u32>, usize)> {
    let mut takty: Vec<u32> = takty_khz.iter().copied().filter(|t| *t > 0).collect();
    takty.sort_unstable();
    takty.dedup();
    let fmax = takty.pop()?;
    if takty.is_empty() {
        return None;
    }
    let najblizsi = |podiel: f64| -> u32 {
        let ciel = podiel * fmax as f64;
        let vzdialenost = |t: u32| (t as f64 - ciel).abs();
        takty
            .iter()
            .copied()
            .min_by(|a, b| vzdialenost(*a).total_cmp(&vzdialenost(*b)).then(a.cmp(b)))
            .unwrap_or(fmax)
    };
    let vybrane: Vec<u32> = PODIELY_STUPNOV.iter().map(|p| najblizsi(*p)).collect();
    let zaciatok = vybrane[STUPEN_ZACIATKU];
    let mut stupne = vybrane;
    stupne.sort_unstable();
    stupne.dedup();
    let i = stupne.iter().position(|t| *t == zaciatok)?;
    Some((stupne, i))
}

/// H86: úsek filmu z riadku `FILM_TEPLO cast=usek` (H81, `meranie_filmu`) – rozdiely za ~30 s.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct UsekFilmu {
    pub cas_s: f64,
    pub posunov: u64,
    pub zobrazenych: u64,
    pub vynechanych: u64,
    pub bez_snimky: u64,
    pub kolo_najviac_ms: Option<u64>,
    /// proces prehrávača (všetky vlákna) na jedno jadro
    pub cpu_pct: Option<f64>,
    /// hlavné vlákno slučky
    pub hlavne_pct: Option<f64>,
    /// H133: v úseku ani jedna dekódovaná ani zobrazená snímka (pauza, alebo prúd stojí) – polia v riadku sú a sú 0
    pub bez_obrazu: bool,
    /// H133: najdlhšie kolo hostiteľa (OSD po klávese) – z najdlhšieho kola sa odpočíta
    pub osd_najviac_ms: Option<u64>,
    /// H133: čítania kontajnera bez dát (hladovanie siete)
    pub bez_udajov: u64,
    /// **H141 (nález H140 D2):** v úseku bola pauza (`pauza=ano` – začala, trvala alebo skončila) – od H136 slučka
    /// v tichu pauzy nežiada udalosti obnovenia, `bez_snimky` je nižšie ako pri hraní
    pub pauza: bool,
    /// **H171:** najvyšší zmeraný takt v úseku (`takt_mhz=<min>/<priemer>/<max>`, vzorky raz za sekundu) – do
    /// riadku „zvýšenie nepomohlo“ ako dôkaz, či procesor vyšší strop vôbec použil
    pub takt_najviac_mhz: Option<u64>,
}

/// **H176 D3:** obnovenia bez snímky v úseku nad základom filmu (`zaklad` za sekundu; bez základu 0).
fn bez_nad_zakladom(u: &UsekFilmu, zaklad: Option<f64>) -> u64 {
    zaklad.map_or(0, |z| (u.bez_snimky as f64 - z * u.cas_s).max(0.0) as u64)
}

/// Hodnota poľa `kluc=` v riadku (polia oddelené medzerou).
fn pole_riadku<'a>(r: &'a str, kluc: &str) -> Option<&'a str> {
    r.split_whitespace().find_map(|x| x.strip_prefix(kluc)?.strip_prefix('='))
}

impl UsekFilmu {
    /// Rozbor riadku (aj s predponou hostiteľa – `TV (A8): TV FILM_TEPLO …`, `film (A6): FILM_TEPLO …`); celok
    /// filmu (`cast=celok`) nie.
    pub fn z_riadku(r: &str) -> Option<UsekFilmu> {
        let r = &r[r.find("FILM_TEPLO cast=usek ")?..];
        let cislo = |k: &str| pole_riadku(r, k).and_then(|v| v.parse::<u64>().ok());
        let pct = |k: &str| pole_riadku(r, k).and_then(|v| v.parse::<f64>().ok());
        Some(UsekFilmu {
            cas_s: pct("cas_s")?,
            posunov: cislo("posunov").unwrap_or(0),
            zobrazenych: cislo("zobrazenych").unwrap_or(0),
            vynechanych: cislo("vynechanych").unwrap_or(0),
            bez_snimky: cislo("bez_snimky").unwrap_or(0),
            kolo_najviac_ms: cislo("kolo_najviac_ms"),
            cpu_pct: pct("cpu_pct"),
            hlavne_pct: pct("hlavne_pct"),
            bez_obrazu: cislo("dekodovanych") == Some(0) && cislo("zobrazenych") == Some(0),
            osd_najviac_ms: cislo("osd_najviac_ms"),
            bez_udajov: cislo("bez_udajov").unwrap_or(0),
            pauza: pole_riadku(r, "pauza") == Some("ano"),
            takt_najviac_mhz: pole_riadku(r, "takt_mhz")
                .and_then(|t| t.rsplit('/').next())
                .and_then(|t| t.parse::<u64>().ok()),
        })
    }
}

/// **H141 (H139 otvorené):** ďalší film toho istého prehrávania (prepnutie stanice IPTV, reštart prehrávača S3 – iná
/// stopa, nový plán HLS, ďalší diel) prevezme naučený stav predošlého, ak jeho riadok `FILM` príde najneskôr toľko
/// po konci predošlého – otvorenie stanice trvá najviac 30 s (`prehravac_prud::OTVORENIE`) a rezerva.
const PLATNOST_NAUCENEHO: Duration = Duration::from_secs(40);

/// **H141 (H139 otvorené):** druh filmu pre chladné prehrávanie z riadku `FILM` – ovládač dekodéra, tok (H.264,
/// HEVC – iné jadro dekodéra), rozmer videa a snímková frekvencia. Rovnaký druh = rovnaká práca procesora
/// a dekodéra → naučený stav (úroveň, dno, jadrá) platí aj pre ďalší film; iný druh = nový rozbeh.
#[derive(Debug, Clone, PartialEq)]
struct DruhFilmu {
    dekoder: String,
    tok: String,
    video: String,
    fps: Option<f64>,
    /// **H276:** zvuk dekóduje procesor (`dekoder_zvuku=vlastny|vonkajsi` – E-AC-3, AC-3, AAC, FLAC so zmiešaním do
    /// sterea); nie je súčasť druhu ([`DruhFilmu::rovnaky`]) – mení sa s každým riadkom `FILM` (zmena stopy)
    zvuk_softverom: bool,
    /// **H276:** režim obrazovky filmu (`rezim=<š>x<v>@<hz>`) – takt VPU pri filme ([`ChladnePrehravanie::rezim_filmu`]);
    /// nie je súčasť druhu
    rezim: Option<(u32, u32, f64)>,
}

/// **H276:** zvuk filmu dekóduje procesor – pole `dekoder_zvuku=` riadku `FILM` (H229): `vlastny` (vlastný dekodér
/// LÝRY) alebo `vonkajsi`; `priechod` (zvuk ide do TV nedotknutý) a `-` (bez zvuku) nie.
fn zvuk_softverom(film: &str) -> bool {
    matches!(pole_riadku(film, "dekoder_zvuku"), Some("vlastny" | "vonkajsi"))
}

/// **H305:** pole `video=3840x2160` riadku `FILM` – video nad 1080 riadkov (4K)?
fn video_nad_1080(video: &str) -> bool {
    video.split_once('x').and_then(|(_, h)| h.parse::<u32>().ok()).is_some_and(|h| h > 1080)
}

/// **H276:** režim obrazovky z poľa `rezim=1920x1080@23.976` riadku `FILM` – (šírka, výška, obnova Hz).
fn rezim_z_riadku(film: &str) -> Option<(u32, u32, f64)> {
    let (wh, hz) = pole_riadku(film, "rezim")?.split_once('@')?;
    let (w, h) = wh.split_once('x')?;
    let hz = hz.parse::<f64>().ok().filter(|f| f.is_finite() && *f > 0.0)?;
    Some((w.parse().ok()?, h.parse().ok()?, hz))
}

impl DruhFilmu {
    /// Z riadku `FILM verzia=…` (polia `dekoder`, `tok`, `video`, `fps`; chýbajúce = `-`; H276: `dekoder_zvuku`,
    /// `rezim`).
    fn z_riadku(film: &str) -> DruhFilmu {
        let pole = |k: &str| pole_riadku(film, k).unwrap_or("-").to_string();
        DruhFilmu {
            dekoder: pole("dekoder"),
            tok: pole("tok"),
            video: pole("video"),
            fps: pole_riadku(film, "fps").and_then(|f| f.parse::<f64>().ok()).filter(|f| f.is_finite()),
            zvuk_softverom: zvuk_softverom(film),
            rezim: rezim_z_riadku(film),
        }
    }

    /// Rovnaký druh? Snímková frekvencia s toleranciou 0,01 (zápis `25.000` × `25`).
    fn rovnaky(&self, o: &DruhFilmu) -> bool {
        let fps = match (self.fps, o.fps) {
            (Some(a), Some(b)) => (a - b).abs() < 0.01,
            (a, b) => a.is_none() && b.is_none(),
        };
        (&self.dekoder, &self.tok, &self.video) == (&o.dekoder, &o.tok, &o.video) && fps
    }
}

/// Stav jedného filmu s hardvérovým dekodérom.
#[derive(Debug, Clone)]
struct FilmChladu {
    /// H141: druh filmu (prepnutie stanice rovnakého druhu naučený stav ponechá)
    druh: DruhFilmu,
    /// 0..=stupne.len(); `stupne.len()` = normál (bez obmedzenia)
    uroven: usize,
    /// najnižšia povolená úroveň – po zhoršení sa zdvihne nad úroveň, kde sa zhoršilo (bez kmitania)
    dno: usize,
    perioda_ms: f64,
    /// posledné znamenie prehrávača
    zivot: Instant,
    usekov: u32,
    /// najmenej obnovení bez snímky za sekundu v pokojných úsekoch bez posunu (pri 50 Hz a 25 snímkach/s je každé
    /// druhé obnovenie bez novej snímky – to nie je zhoršenie)
    bez_snimky_zaklad: Option<f64>,
    /// H133: predpoveď teploty počas filmu (sklon krivky od začiatku filmu)
    vyhlad: VyhladTeploty,
    /// H133: posledné rozhodnutie (krátko, do `FILM_CHLAD rozhodnutie=`)
    rozhodnutie: &'static str,
    /// H133: kedy naposledy riadok `FILM_CHLAD`
    posledny_stav: Option<Instant>,
    /// H139 (D1): na dne jadrá chladného prehrávania (2), nie [`JADIER_NA_DNE`] – teplý štart, kým úsek na dne nie je
    /// bez vynechaných snímok (D2: aj po hladovaní s vynechanými snímkami na jednom jadre)
    dno_dve_jadra: bool,
    /// H139: prvý úsek teplého štartu pod stropom – aj v núdzi regulátora (strop − 3 °C) jadrá rozbehu, takt rozhoduje
    /// regulátor (8. 12. 20:29:25 štart filmu pri 63 °C v núdzi na 1 jadre: 12 vynechaných snímok, kolo 283 ms)
    rozbeh_v_nudzi: bool,
    /// H139 (d6): úseky s vynechanými snímkami v rozbehu a pri hladovaní siete (do `FILM_CHLAD`)
    rozbeh_vynechanych: u32,
    hladovanie_vynechanych: u32,
    /// **H171:** úseky s vynechanými snímkami, ktoré vysvetlilo dlhé kolo OSD (do `FILM_CHLAD osd_vyn=`)
    osd_vynechanych: u32,
    /// **H171:** zvýšenie úrovne pre vynechané snímky čaká na overenie účinku ([`USEKOV_OVERENIA`] úsekov)
    skuska: Option<SkuskaZvysenia>,
    /// **H171:** zvýšenie pre vynechané snímky nepomohlo – vynechané snímky úroveň nad túto už nezvýšia (film; ďalší
    /// film rovnakého druhu ju preberie ako naučené)
    strop_ucinku: Option<usize>,
}

/// **H171:** zvýšenie úrovne pre vynechané snímky – stav pred ním a vynechané snímky po ňom (overenie účinku).
#[derive(Debug, Clone, Copy, PartialEq)]
struct SkuskaZvysenia {
    /// úroveň a dno pred zvýšením (návrat, keď nepomohlo)
    pred: usize,
    dno_pred: usize,
    /// takt stropu pred zvýšením (kHz) – do riadku denníka
    takt_pred_khz: u32,
    /// vynechané snímky v úseku, ktorý zvýšenie spustil
    vynechanych: u64,
    /// **H176 D3:** obnovenia bez snímky nad základom v úseku, ktorý zvýšenie spustil (0 = dôvod nebol „bez snímky“)
    bez_nad: u64,
    /// hodnotené úseky po zvýšení, ich vynechané snímky, obnovenia bez snímky nad základom a najvyšší zmeraný takt
    usekov: u32,
    vynechanych_po: u64,
    bez_nad_po: u64,
    takt_po_mhz: Option<u64>,
}

impl SkuskaZvysenia {
    /// **H176 D3:** zvýšenie nepomohlo? Procesor vyšší strop **nepoužil** (najvyšší zmeraný takt po ≤ strop pred –
    /// 9. 12.: 1000 MHz aj na 3/3) → stačí, že chýbajúcich snímok neubudlo aspoň o polovicu; **použil** ho → vráti sa
    /// až pri zlepšení pod pätinu (zvýšenie, ktoré pomohlo o 30–49 %, ostáva). Zvýšenie pre „bez snímky“ pomohlo aj
    /// vtedy, keď ubudli obnovenia bez snímky nad základom.
    fn nepomohlo(&self) -> bool {
        let vyuzity = self.takt_po_mhz.is_some_and(|t| t * 1000 > u64::from(self.takt_pred_khz));
        // po / úsek ≥ pred × (1 − potrebné zlepšenie)
        let (krat_po, krat_pred) = if vyuzity { (5, 4) } else { (2, 1) };
        let n = u64::from(self.usekov);
        let bez_zlepsenia = |po: u64, pred: u64| po * krat_po >= pred * krat_pred * n;
        bez_zlepsenia(self.vynechanych_po, self.vynechanych)
            && (self.bez_nad == 0 || bez_zlepsenia(self.bez_nad_po, self.bez_nad))
    }
}

/// H133: voľby politiky chladného prehrávania (predvolene všetky zapnuté; skúška modelu porovná pôvodnú politiku H86).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VolbyChladu {
    /// teplá krabička (teplota ≥ cieľ − 3 °C) začína film na dne, nie na ~60 % taktu
    pub teply_start: bool,
    /// na dne len [`JADIER_NA_DNE`] jadro
    pub jadro_na_dne: bool,
    /// predpoveď podľa sklonu krivky (RC model) – na dno hneď, keď by teplota o 10 min prekročila strop − 1 °C
    pub predpoved: bool,
}

impl Default for VolbyChladu {
    fn default() -> VolbyChladu {
        VolbyChladu { teply_start: true, jadro_na_dne: true, predpoved: true }
    }
}

/// H86: **chladné prehrávanie** – počas filmu s hardvérovým dekodérom strážca proaktívne drží strop taktu (~60 %
/// najvyššieho) a najviac 2 jadrá, nie až keď teplota prekročí cieľ. 02 X96 7. 12.: pri prehrávaní 57–61 °C, film
/// MKV 5.1 až 64,5 °C (cieľ 55 °C, strop 65 °C), hoci video dekóduje hardvér a procesor má málo práce. Vyťaženie pod
/// 15 % regulátor považuje za nečinnosť (R110) a výkon neberie (kód); hypotéza: špičky taktu (rozoberanie kontajnera,
/// zvuk) idú až na najvyšší takt s najvyšším napätím a všetky 4 jadrá unikajú prúd – overí `FILM_TEPLO takt_mhz`.
///
/// - **Začiatok:** riadok `FILM verzia=… dekoder=meson-vdec|bcm2835-codec` → stupeň ~60 % ([`stupne_prehravania`]);
///   H133: teplá krabička (≥ cieľ − 3 °C) hneď dno. Softvérový dekodér režim nepoužíva.
/// - **Adaptívne** podľa `FILM_TEPLO cast=usek` (každých 30 s): zhoršenie v úseku bez posunu – vynechané snímky,
///   obnovenia bez snímky nad základom filmu, najdlhšie kolo slučky nad periódu snímky, procesor blízko stropu →
///   o stupeň vyššie (najviac normál); pri chýbajúcich snímkach sa zdvihne aj dno (na zlú úroveň sa film nevráti);
///   pokoj a teplota nad cieľom − 3 °C → o stupeň nižšie, ak odhad po znížení (vyťaženie a kolo × pomer taktov)
///   ostane pod hranicami – bez kmitania.
/// - H133 (02 X96 8. 12.): úsek **bez obrazu** (pauza – `dekodovanych=0 zobrazenych=0`) sa nehodnotí – 4 zo 4
///   „zhoršení bez snímky“ v ten večer boli pauzy a zdvihli strop až na normál (1908 MHz, 4 jadrá); obnovenia bez
///   snímky sú zhoršenie len spolu s vynechanými snímkami; prvý úsek (rozbeh) a úsek s **hladovaním siete**
///   (`bez_udajov` ≥ 10) vynechané snímky nehodnotia (výkon procesora by nepomohol); z najdlhšieho kola sa odpočíta
///   kolo OSD (kláves); **predpoveď** ([`VyhladTeploty`]) – keď by teplota o 10 min prekročila strop − 1 °C, hneď
///   dno a zvyšuje sa len pre chýbajúce snímky; na dne 1 jadro ([`JADIER_NA_DNE`]).
/// - H139 (D1, D2 kontroly H138): teplý štart na takte dna, ale **s 2 jadrami**, kým úsek na dne nie je bez
///   vynechaných snímok (a procesor pod [`CPU_NA_JEDNO_JADRO`]); rozbeh na dne vynechané snímky hodnotí – úroveň hneď
///   o stupeň vyššie (dno nie), nie až po 60 s; hladovanie len pri rezerve procesora (pod [`CPU_ZATAZ_HLADOVANIA`])
///   a od [`PRAH_HLADOVANIA`] obnovení; hladovanie s vynechanými snímkami na 1 jadre vráti druhé jadro (takt nie).
/// - **Koniec** (`FILM_VYSLEDOK`, `FILM_CHYBA`), koniec prehrávania u hostiteľa alebo poistka – prehrávač mlčí
///   [`LEHOTA_ZIVOTA`] → normál.
/// - H141 (H139 otvorené): ďalší film **rovnakého druhu** ([`DruhFilmu`] – dekodér, tok, rozmer, snímková frekvencia)
///   v tom istom prehrávaní (prepnutie stanice IPTV, reštart prehrávača S3) – do [`PLATNOST_NAUCENEHO`] po konci
///   predošlého alebo bez neho – ponechá naučený stav (úroveň, takt dna, základ, predpoveď); prvý úsek je rozbeh
///   na 2 jadrách ako teplý štart (A 8:16); iný druh = nový rozbeh od začiatku.
/// - **H171 (skúška 9. 12. [F]: 16 zvýšení, vynechané snímky neubudli ani raz, zmeraný takt aj na 3/3 1000 MHz;
///   02 X96 až 72,6 °C):** vynechané snímky pri **dlhom kole OSD** (`osd_najviac_ms` nad periódou snímky, proces aj
///   slučka pod [`CPU_NA_JEDNO_JADRO`]) úroveň nezvyšujú (`rozhodnutie=osd`, `osd_vyn=`); každé zvýšenie pre
///   vynechané snímky sa **overí** na [`USEKOV_OVERENIA`] ďalších hodnotených úsekoch – vynechaných neubudlo aspoň
///   o polovicu (H176 D3: procesor vyšší strop nepoužil; keď ho použil, aspoň o pätinu; pri „bez snímky“ aj podľa
///   obnovení bez snímky nad základom) → úroveň aj dno späť (`zvýšenie nepomohlo`) a vynechané snímky ju v tomto filme (a ďalšom filme
///   rovnakého druhu) nad ňu už nezvýšia (`strop_ucinku=`). Vyťaženie procesora a dlhé kolo bez OSD zvyšujú ďalej.
///
/// Čistá logika bez hardvéru: uplatní sa na úroveň regulátora ([`ChladnePrehravanie::obmedz`]) – strop taktu
/// a jadier a pod ním dno filmu (regulátor by pri vyťažení nad 15 % a teplote nad cieľom film zadusil); v núdzi
/// pod stropom ([`Regulator::nudza`]) len strop – bezpečnosť regulátora ostáva nad všetkým.
#[derive(Debug, Clone)]
pub struct ChladnePrehravanie {
    /// takty stupňov (kHz), vzostupne; všetky nižšie než najvyšší
    stupne: Vec<u32>,
    zaciatok: usize,
    fmax: u32,
    jadier: u32,
    /// jadrá počas chladného prehrávania (všetky, kde sa jadrá nedajú vypnúť)
    jadier_chlad: u32,
    /// H133: jadrá na dne (najnižší stupeň)
    jadier_dno: u32,
    /// **H276:** platforma vie vypnúť jadrá (R194) – len vtedy drží zvuk dekódovaný procesorom 2 jadrá
    vypinatelne: bool,
    film: Option<FilmChladu>,
    /// **H141:** naučený stav skončeného filmu (`FILM_VYSLEDOK`, `FILM_CHYBA`) a kedy skončil – pre ďalší film
    /// rovnakého druhu v tom istom prehrávaní; zahodí ho koniec prehrávania u hostiteľa ([`ChladnePrehravanie::poistka`])
    naucene: Option<(FilmChladu, Instant)>,
    /// H133: časová konštanta dosky pre predpoveď (s)
    tau_s: f64,
    volby: VolbyChladu,
}

impl ChladnePrehravanie {
    /// **H317:** Hýfa odomkla 4 jadrá pri filme (lepšie chladenie, `hyfa_odomykanie=ano`) – `false` vráti
    /// [`JADIER_PRI_FILME`]. Len kde sa jadrá dajú vypnúť; dno ([`JADIER_NA_DNE`]) ostáva.
    pub fn nastav_vsetky_jadra(&mut self, vsetky: bool) {
        if self.vypinatelne {
            self.jadier_chlad = if vsetky { self.jadier } else { self.jadier.min(JADIER_PRI_FILME) };
        }
    }

    /// Z dostupných taktov a počtu jadier; `vypinatelne` = platforma vie vypnúť jadrá (R194). `None`, keď sa takt
    /// nedá znížiť.
    pub fn nove(takty_khz: &[u32], jadier: u32, vypinatelne: bool) -> Option<ChladnePrehravanie> {
        ChladnePrehravanie::s_volbami(takty_khz, jadier, vypinatelne, VolbyChladu::default())
    }

    /// H133: s voľbami politiky (skúšky porovnajú pôvodnú politiku H86 s novou).
    pub fn s_volbami(
        takty_khz: &[u32],
        jadier: u32,
        vypinatelne: bool,
        volby: VolbyChladu,
    ) -> Option<ChladnePrehravanie> {
        let (stupne, zaciatok) = stupne_prehravania(takty_khz)?;
        let fmax = takty_khz.iter().copied().max()?;
        let jadier = jadier.max(1);
        let jadier_chlad = if vypinatelne { jadier.min(JADIER_PRI_FILME) } else { jadier };
        let jadier_dno =
            if vypinatelne && volby.jadro_na_dne { jadier.min(JADIER_NA_DNE) } else { jadier_chlad };
        Some(ChladnePrehravanie {
            stupne,
            zaciatok,
            fmax,
            jadier,
            jadier_chlad,
            jadier_dno,
            vypinatelne,
            film: None,
            naucene: None,
            tau_s: TAU_DOSKY_S,
            volby,
        })
    }

    /// H133: časová konštanta dosky pre predpoveď (TV krabička [`TAU_TV_KRABICKY_S`], inak [`TAU_DOSKY_S`]; zmeraná
    /// okolím R123, ak je rozumná – 5 až 60 min).
    pub fn nastav_tau(&mut self, predvolena_s: f64, zmerana_s: Option<f64>) {
        self.tau_s = zmerana_s.filter(|t| (300.0..=3600.0).contains(t)).unwrap_or(predvolena_s);
    }

    /// Najvyššia úroveň = normál (bez obmedzenia).
    pub fn normal(&self) -> usize {
        self.stupne.len()
    }

    /// Takty stupňov (kHz), index začiatku a jadrá chladného prehrávania (na dne [`ChladnePrehravanie::jadier_dno`]).
    pub fn stupne(&self) -> (&[u32], usize, u32) {
        (&self.stupne, self.zaciatok, self.jadier_chlad)
    }

    /// H133: jadrá na dne chladného prehrávania.
    pub fn jadier_dno(&self) -> u32 {
        self.jadier_dno
    }

    /// Beží chladné prehrávanie (film s hardvérovým dekodérom)? **H369:** aj mimo skúšok – voľno chladnej RPi 3
    /// ([`VolnoChladnejRpi3`]) platí len počas neho.
    pub fn aktivne(&self) -> bool {
        self.film.is_some()
    }

    /// Terajšia úroveň (0 = dno, [`ChladnePrehravanie::normal`] = normál), ak beží.
    #[cfg(test)]
    pub fn uroven(&self) -> Option<usize> {
        self.film.as_ref().map(|f| f.uroven)
    }

    /// Strop (jadrá, takt kHz) na úrovni; normál = bez obmedzenia.
    fn strop_urovne(&self, uroven: usize) -> (u32, u32) {
        match self.stupne.get(uroven) {
            Some(&t) if uroven == 0 => (self.jadra_dna(), t),
            Some(&t) => (self.jadier_chlad, t),
            None => (self.jadier, self.fmax),
        }
    }

    /// H139 (D1): jadrá na dne teraz – počas rozbehu teplého štartu (a po hladovaní s vynechanými snímkami na jednom
    /// jadre) jadrá chladného prehrávania, inak [`ChladnePrehravanie::jadier_dno`]. **H276:** keď zvuk dekóduje
    /// procesor, vždy jadrá chladného prehrávania (2) – aj na dne a v núdzi ([`ChladnePrehravanie::obmedz`]).
    fn jadra_dna(&self) -> u32 {
        if self.film.as_ref().is_some_and(|f| f.dno_dve_jadra || self.zvuk_drzi_jadra(f)) {
            self.jadier_chlad
        } else {
            self.jadier_dno
        }
    }

    /// **H276:** zvuk filmu dekóduje procesor a platforma vie vypnúť jadrá – dno aj núdza ostávajú na jadrách
    /// chladného prehrávania (2).
    fn zvuk_drzi_jadra(&self, f: &FilmChladu) -> bool {
        self.vypinatelne && f.druh.zvuk_softverom
    }

    /// **H276:** režim obrazovky bežiaceho filmu (šírka, výška, obnova Hz) z riadku `FILM` – pre takt VPU pri filme
    /// (`takt_obrazu::takt_vpu`); `None` bez filmu alebo bez poľa `rezim`.
    ///
    /// **H305:** video nad 1080 riadkov (4K) → `None` (takt VPU 666 MHz): rovina videa číta 3840 bodov na riadok
    /// a škálovač VPU zmenšuje 2 : 1 – rezerva 500 MHz overená len pri zdroji do Full HD.
    pub fn rezim_filmu(&self) -> Option<(u32, u32, f64)> {
        let f = self.film.as_ref()?;
        if video_nad_1080(&f.druh.video) {
            return None;
        }
        f.druh.rezim
    }

    /// Úroveň regulátora počas filmu: **strop** chladného prehrávania a pod ním **dno** – na chladnom stupni presne
    /// ten stupeň, pri normáli najvyšší chladný stupeň. Bez filmu nezmenená.
    ///
    /// Prečo dno: pri nižšom takte a menej jadrách rastie vyťaženie; nad prahom nečinnosti (15 %, R110) by regulátor
    /// pri teplote nad cieľom znižoval každé 2 s až po 1 jadro a najnižší takt a späť by išiel až pod cieľ − 4 °C –
    /// film by sa zadusil, hoci procesor pri hardvérovom dekodéri hreje málo. Teplo pri filme rieši chladné
    /// prehrávanie samo (pokoj a teplo → nižší stupeň až po dno). `nudza` ([`Regulator::nudza`] – teplota pri
    /// strope − 3 °C alebo neznáma): bezpečnosť má prednosť – strop chladného prehrávania len znižuje úroveň
    /// regulátora, dno neplatí.
    pub fn obmedz(&self, u: Uroven, nudza: bool) -> Uroven {
        let Some(f) = &self.film else { return u };
        let (jadra_strop, takt_strop) = self.strop_urovne(f.uroven);
        let (jadra_dno, takt_dno) = if nudza {
            // H139: rozbeh v núdzi (prvý úsek, štart pod stropom) – jadrá rozbehu, takt regulátora; únik jadra ~35 mW
            // na ~30 s je pri τ dosky ~840 s tepelne zanedbateľný (< 0,1 °C)
            // H276 (02 X96 14. 12. 20:13–20:14 [F]: film E-AC-3 → stereo vlastným dekodérom v núdzi na 1 jadre
            // 1000 MHz – 66 vynechaných snímok, odchýlka obrazu a zvuku až 204 ms, teplota aj tak 65,7–67,9 °C): keď
            // zvuk dekóduje procesor, v núdzi ostávajú 2 jadrá a takt regulátora (najnižší) – teplo filmu je mimo
            // procesora (model H133), druhé jadro je ~40 mW (≈ +0,6 °C ustálene), plynulosť je istá
            (if f.rozbeh_v_nudzi || self.zvuk_drzi_jadra(f) { self.jadra_dna() } else { 1 }, 0)
        } else {
            self.strop_urovne(f.uroven.min(self.normal().saturating_sub(1)))
        };
        let jadra = u.jadra.clamp(jadra_dno.min(jadra_strop), jadra_strop);
        let takt_khz =
            if u.takt_khz > 0 { u.takt_khz.clamp(takt_dno.min(takt_strop), takt_strop) } else { 0 };
        if (jadra, takt_khz) == (u.jadra, u.takt_khz) {
            return u;
        }
        // príkon a výkon rovnako ako v [`urovne`]
        let f_ = if takt_khz > 0 { takt_khz as f64 / self.fmax as f64 } else { 1.0 };
        let v = 0.8 + 0.2 * f_;
        let podiel = jadra as f64 / self.jadier as f64;
        Uroven { jadra, takt_khz, prikon: podiel * f_ * v * v, vykon: podiel * f_ }
    }

    /// Text pre prehrávač (`FILM_TEPLO … chladne=`): `<úroveň>/<normál>`; `None` = chladné prehrávanie nebeží.
    pub fn stav_pre_prehravac(&self) -> Option<String> {
        self.film.as_ref().map(|f| format!("{}/{}", f.uroven, self.normal()))
    }

    fn riadok_zmeny(&self, dovod: &str) -> String {
        let (jadra, takt) = self.strop_urovne(self.film.as_ref().map_or(self.normal(), |f| f.uroven));
        format!("strážca: chladné prehrávanie – strop {} MHz, jadrá {jadra} ({dovod})", takt / 1000)
    }

    /// Začiatok filmu s dekodérom `dekoder` (ovládač z riadku `FILM`) a snímkovou frekvenciou. Vráti riadok denníka.
    #[cfg(test)]
    pub fn zacni(&mut self, dekoder: &str, fps: Option<f64>, teraz: Instant) -> Option<String> {
        let druh = DruhFilmu {
            dekoder: dekoder.to_string(),
            tok: "-".into(),
            video: "-".into(),
            fps,
            zvuk_softverom: false,
            rezim: None,
        };
        self.zacni_druh(druh, None, None, teraz)
    }

    /// Začiatok filmu druhu `druh` (riadok `FILM`). H133: s teplotou – teplá krabička (teplota ≥ cieľ − 3 °C) začína
    /// na dne (02 X96 8. 12. pred filmom 55–57 °C v Domove; od 20:26 film aj tak išiel na 1000 MHz a 1 jadre –
    /// plynulo). **H141:** ďalší film rovnakého druhu v tom istom prehrávaní naučený stav ponechá
    /// ([`ChladnePrehravanie::pokracuj_film`]); iný druh (dekodér, tok, rozmer, snímková frekvencia) = nový rozbeh.
    fn zacni_druh(
        &mut self,
        druh: DruhFilmu,
        teplota: Option<f64>,
        profil: Option<Profil>,
        teraz: Instant,
    ) -> Option<String> {
        let dekoder = druh.dekoder.as_str();
        let fps = druh.fps;
        if !hw_dekoder(dekoder) {
            // softvérový dekodér potrebuje výkon; zvuk bez videa (`dekoder=-`) nič nemení
            self.naucene = None;
            let mut r = None;
            if self.film.is_some() {
                r = self.skonci(&format!("dekodér {dekoder} – normál"));
            } else if dekoder.starts_with("sw-") {
                r = Some(format!(
                    "strážca: chladné prehrávanie sa nepoužije – softvérový dekodér {dekoder} potrebuje výkon"
                ));
            }
            return r;
        }
        if let Some(r) = self.pokracuj_film(&druh, teplota, profil, teraz) {
            return Some(r);
        }
        self.naucene = None;
        let perioda_ms = fps.filter(|f| *f > 1.0 && *f < 300.0).map_or(40.0, |f| 1000.0 / f);
        // H139: aj zmena jadier na tej istej úrovni (prepnutie stanice IPTV z dna s 1 jadrom na rozbeh s 2 jadrami)
        let predtym = self.film.as_ref().map(|f| self.strop_urovne(f.uroven));
        let teply =
            self.volby.teply_start && teplota.zip(profil).is_some_and(|(t, p)| t >= p.ciel - POD_CIELOM_C);
        let start = if teply { 0 } else { self.zaciatok };
        // H139 (D1): teplý štart na takte dna, ale s jadrami chladného prehrávania, kým úsek nie je bez vynechaných
        // snímok – 8. 12. rozbeh na 1 jadre a 1000 MHz 7 a 12 vynechaných snímok, kolo 380 a 283 ms
        let dno_dve_jadra = start == 0 && self.jadier_dno < self.jadier_chlad;
        let dekoder = druh.dekoder.clone();
        let zvuk_sw = druh.zvuk_softverom && self.vypinatelne && self.jadier_chlad > 1;
        self.film = Some(FilmChladu {
            druh,
            uroven: start,
            dno: 0,
            perioda_ms,
            zivot: teraz,
            usekov: 0,
            bez_snimky_zaklad: None,
            vyhlad: VyhladTeploty::default(),
            rozhodnutie: if teply { "zaciatok_teply" } else { "zaciatok" },
            posledny_stav: Some(teraz),
            dno_dve_jadra,
            rozbeh_v_nudzi: dno_dve_jadra && teplota.zip(profil).is_some_and(|(t, p)| t < p.strop),
            rozbeh_vynechanych: 0,
            hladovanie_vynechanych: 0,
            osd_vynechanych: 0,
            skuska: None,
            strop_ucinku: None,
        });
        if let (Some(t), Some(f)) = (teplota, self.film.as_mut()) {
            f.vyhlad.vzorka(teraz, t);
        }
        (predtym != Some(self.strop_urovne(start))).then(|| {
            let teplo = match teplota {
                Some(t) if teply => format!(", teplá krabička {t:.1} °C"),
                _ => String::new(),
            };
            let rozbeh = if zvuk_sw {
                // H276: zvuk dekóduje procesor – dno 1 jadro sa nepoužije
                format!(", zvuk dekóduje procesor – najmenej {} jadrá aj v núdzi (H276)", self.jadier_chlad)
            } else if dno_dve_jadra {
                format!(", na dne {} jadro až po úseku bez vynechaných snímok", self.jadier_dno)
            } else {
                String::new()
            };
            self.riadok_zmeny(&format!(
                "začiatok filmu, {dekoder}, úroveň {start}/{}{teplo}{rozbeh}",
                self.normal()
            ))
        })
    }

    /// Koniec filmu, chyba alebo poistka – normál. Vráti riadok denníka, ak chladné prehrávanie bežalo. H141: naučený
    /// stav sa zahodí (ďalší film začne rozbehom).
    pub fn skonci(&mut self, dovod: &str) -> Option<String> {
        self.naucene = None;
        self.film.take()?;
        Some(self.riadok_zmeny(dovod))
    }

    /// **H141:** koniec filmu od prehrávača (`FILM_VYSLEDOK`, `FILM_CHYBA`) – normál, naučený stav ostane pre ďalší
    /// film rovnakého druhu v tom istom prehrávaní (prepnutie stanice IPTV píše `FILM_VYSLEDOK` pred ďalšou stanicou).
    fn skonci_s_pamatou(&mut self, dovod: &str, teraz: Instant) -> Option<String> {
        let f = self.film.take()?;
        self.naucene = Some((f, teraz));
        Some(self.riadok_zmeny(dovod))
    }

    /// **H141 (H139 otvorené):** ďalší film rovnakého druhu ([`DruhFilmu`]) v tom istom prehrávaní – nový riadok
    /// `FILM`, kým film beží (bez konca predošlého), alebo najneskôr [`PLATNOST_NAUCENEHO`] po jeho konci a hostiteľ
    /// medzitým neprestal prehrávať (poistka naučené zahodí). Naučený stav ostáva: úroveň, dno (takt dna), základ
    /// obnovení bez snímky a predpoveď teploty. Prvý úsek je **rozbeh na jadrách chladného prehrávania (2)** ako teplý
    /// štart H139 – otvorenie dekodéra a plnenie vyrovnávacej pamäte sú náročnejšie ako ustálené hranie (8. 12. štarty
    /// stanice na 1 jadre: 7 a 12 vynechaných snímok); na 1 jadro až po úseku na dne bez vynechaných snímok, v núdzi
    /// pod stropom rozbeh tiež na 2 jadrách (H139). Prvý úsek sa hodnotí ako rozbeh (vynechané snímky na dne zvýšia
    /// úroveň, dno nie). `None` = nový film.
    fn pokracuj_film(
        &mut self,
        druh: &DruhFilmu,
        teplota: Option<f64>,
        profil: Option<Profil>,
        teraz: Instant,
    ) -> Option<String> {
        let ako = if self.film.as_ref().is_some_and(|f| f.druh.rovnaky(druh)) {
            "bez konca predošlého"
        } else if self.film.is_none()
            && let Some((f, koniec)) = self.naucene.take()
            && f.druh.rovnaky(druh)
            && teraz.saturating_duration_since(koniec) <= PLATNOST_NAUCENEHO
        {
            self.film = Some(f);
            "po konci predošlého"
        } else {
            return None;
        };
        self.naucene = None;
        let normal = self.normal();
        // A 8:16 (8. 12. [F] štarty stanice na 1 jadre: 7 a 12 vynechaných snímok): rozbeh na jadrách chladného
        // prehrávania ako teplý štart H139 – na dne 1 jadro až po úseku bez vynechaných snímok
        let rozbeh_dve_jadra = self.jadier_dno < self.jadier_chlad;
        let jadier_chlad = self.jadier_chlad;
        let f = self.film.as_mut()?;
        // H276: zvuk a režim patria riadku `FILM` (zmena stopy E-AC-3 priechod → vlastný dekodér), nie druhu
        f.druh.zvuk_softverom = druh.zvuk_softverom;
        f.druh.rezim = druh.rezim;
        let zvuk_sw = druh.zvuk_softverom && self.vypinatelne && jadier_chlad > 1;
        f.zivot = teraz;
        f.usekov = 0;
        f.dno_dve_jadra = rozbeh_dve_jadra;
        f.rozbeh_v_nudzi = rozbeh_dve_jadra && teplota.zip(profil).is_some_and(|(t, p)| t < p.strop);
        f.rozhodnutie = "dalsi_film";
        // A 9. 12. (nález H143 D1): dno a základ „bez snímky“ patria filmu (stanici), nie celej relácii – inak by
        // dno cez stanice IPTV len rástlo (po 3 staniciach normál, chladné prehrávanie vypnuté); úroveň ostáva
        f.dno = 0;
        f.bez_snimky_zaklad = None;
        // H171: overenie zvýšenia patrí filmu (stanici); strop účinku ostáva ako naučené (rovnaký druh filmu)
        f.skuska = None;
        if let Some(t) = teplota {
            f.vyhlad.vzorka(teraz, t);
        }
        let (uroven, dno) = (f.uroven, f.dno);
        let rozbeh = if zvuk_sw {
            format!(", zvuk dekóduje procesor – najmenej {jadier_chlad} jadrá aj v núdzi (H276)")
        } else if rozbeh_dve_jadra {
            format!(", rozbeh na {jadier_chlad} jadrách")
        } else {
            String::new()
        };
        Some(self.riadok_zmeny(&format!(
            "ďalší film rovnakého druhu {ako}, {} – naučené ostáva, úroveň {uroven}/{normal}, dno {dno}{rozbeh}",
            druh.dekoder
        )))
    }

    /// Poistka v každom kroku strážcu: `prehrava` = hostiteľ prehráva (Domov `PREHRAVANIE 1`, skúška A6). Koniec
    /// prehrávania alebo prehrávač bez znamenia [`LEHOTA_ZIVOTA`] (zaseknutý, pád bez konca hostiteľa) → normál.
    pub fn poistka(&mut self, prehrava: bool, teraz: Instant) -> Option<String> {
        // H141: hostiteľ neprehráva – ďalší film je nové prehrávanie (naučené preč)
        if !prehrava {
            self.naucene = None;
        }
        let f = self.film.as_ref()?;
        if !prehrava {
            return self.skonci("prehrávanie skončilo – normál");
        }
        let ticho = teraz.saturating_duration_since(f.zivot);
        if ticho > LEHOTA_ZIVOTA {
            return self.skonci(&format!("prehrávač mlčí {} s – poistka, normál", ticho.as_secs()));
        }
        None
    }

    /// H133: teplota v každom kroku strážcu (počas filmu vzorka pre predpoveď, raz za 10 s).
    pub fn teplota(&mut self, t: f64, teraz: Instant) {
        if let Some(f) = self.film.as_mut() {
            f.vyhlad.vzorka(teraz, t);
        }
    }

    /// H133: predpoveď teploty filmu (o [`HORIZONT_FILMU_S`]); `None` bez filmu alebo prvých 90 s.
    pub fn predpoved(&self) -> Option<Predpoved> {
        self.film.as_ref()?.vyhlad.predpoved(self.tau_s, HORIZONT_FILMU_S)
    }

    /// Úsek filmu (`FILM_TEPLO cast=usek`) a teplota teraz: zhoršenie → o stupeň vyššie, pokoj a teplo → nižšie;
    /// H133: predpoveď nad strop − 1 °C → dno hneď.
    pub fn usek(
        &mut self,
        u: &UsekFilmu,
        teplota: Option<f64>,
        profil: Profil,
        teraz: Instant,
    ) -> Option<String> {
        let normal = self.normal();
        let predpoved = if self.volby.predpoved { self.predpoved() } else { None };
        let horuco = predpoved.is_some_and(|p| p.o_horizont > profil.strop - REZERVA_PREDPOVEDE_C);
        let (jadra_teraz, takt_teraz) = {
            let f = self.film.as_ref()?;
            self.strop_urovne(f.uroven)
        };
        let f = self.film.as_mut()?;
        f.zivot = teraz;
        f.usekov += 1;
        // H139: prvý úsek (rozbeh) skončil – v núdzi ďalej rozhoduje regulátor
        f.rozbeh_v_nudzi = false;
        if u.cas_s < NAJKRATSI_USEK_S || u.posunov > 0 {
            // pretáčanie zahadzuje snímky a predlžuje kolá – úsek sa nehodnotí
            f.rozhodnutie = "posun";
            return None;
        }
        if u.bez_obrazu {
            // H133: pauza (alebo prúd stojí) – obnovenia bez snímky nie sú zhoršenie, procesor stojí
            f.rozhodnutie = "pauza";
            return None;
        }
        let rozbeh = f.usekov <= 1;
        // H139 (D2): prázdna fronta kontajnera pri plnom procesore je následok nedostatku výkonu (na 1 jadre súperí
        // sieťové vlákno so slučkou, zvukom a hostiteľom), nie hladovanie siete – taký úsek sa hodnotí
        let zataz = u.hlavne_pct.is_some_and(|p| p >= CPU_ZATAZ_HLADOVANIA)
            || u.cpu_pct.is_some_and(|p| p >= CPU_ZATAZ_HLADOVANIA * jadra_teraz as f64);
        let hladovanie = !zataz && u.bez_udajov >= PRAH_HLADOVANIA.max(u.zobrazenych / 20);
        let mut zhorsenie: Vec<String> = Vec::new();
        let prah = PRAH_VYNECHANYCH.max(u.zobrazenych / 200);
        let vynechane = u.vynechanych >= prah;
        if vynechane && rozbeh {
            f.rozbeh_vynechanych += 1;
        }
        if vynechane && hladovanie {
            f.hladovanie_vynechanych += 1;
        }
        // H171 (skúška 9. 12. [F]): dlhé kolo OSD (titulky, správa o zvuku, časová os – `osd_najviac_ms` nad periódou
        // snímky) pri nízkom vyťažení – vynechané snímky robí kreslenie OSD v slučke, nie strop taktu: 39 úsekov
        // s kolom OSD 34–76 ms malo 222 vynechaných snímok, 29 úsekov bez neho 65; kolo OSD pri úrovni 3/3 (1908 MHz,
        // 4 jadrá) 41–76 ms ako pri 1000 MHz – vyšší strop ho neskrátil (zmeraný takt stále 1000 MHz)
        let osd_dlhe = u.osd_najviac_ms.is_some_and(|o| o as f64 > f.perioda_ms)
            && u.cpu_pct.is_none_or(|p| p < CPU_NA_JEDNO_JADRO)
            && u.hlavne_pct.is_none_or(|p| p < CPU_NA_JEDNO_JADRO);
        if vynechane && osd_dlhe {
            f.osd_vynechanych += 1;
        }
        // prvý úsek obsahuje rozbeh (prvé snímky, nastavenie obrazovky), hladovanie siete výkon nerieši;
        // H139 (D1): rozbeh na dne sa hodnotí – chýbajúce snímky zvýšia úroveň hneď (dno nie), nie až po 60 s
        let rozbeh_na_dne = rozbeh && f.uroven == 0;
        let snimky_hodnotit = (!rozbeh || rozbeh_na_dne) && !hladovanie && !osd_dlhe;
        // H171: overenie účinku posledného zvýšenia pre vynechané snímky – po [`USEKOV_OVERENIA`] hodnotených úsekoch
        // (nie rozbeh, hladovanie, OSD, posun, pauza): vynechaných neubudlo aspoň o polovicu → späť a v tomto filme
        // už nie vyššie (9. 12.: 16 zvýšení, ani jedno vynechané snímky neznížilo; film 7 na 3/3 1908 MHz/4 jadrá
        // od 21:08:53 do konca, 70–72 °C)
        // vyťažený procesor (proces alebo slučka nad [`CPU_NA_JEDNO_JADRO`]) = vynechané snímky môžu byť výkonom –
        // overenie sa zruší (zvýšenie ostáva)
        let vytazeny = u.cpu_pct.is_some_and(|p| p >= CPU_NA_JEDNO_JADRO)
            || u.hlavne_pct.is_some_and(|p| p >= CPU_NA_JEDNO_JADRO);
        if let Some(mut sk) = f.skuska.take()
            && !vytazeny
        {
            if snimky_hodnotit && !rozbeh {
                sk.usekov += 1;
                sk.vynechanych_po += u.vynechanych;
                sk.bez_nad_po += bez_nad_zakladom(u, f.bez_snimky_zaklad);
                sk.takt_po_mhz = sk.takt_po_mhz.max(u.takt_najviac_mhz);
            }
            if sk.usekov < USEKOV_OVERENIA {
                f.skuska = Some(sk);
            } else if sk.nepomohlo() {
                f.uroven = sk.pred;
                f.dno = sk.dno_pred.min(sk.pred);
                f.strop_ucinku = Some(sk.pred);
                f.rozhodnutie = "zvysenie_nepomohlo";
                let takt = sk.takt_po_mhz.map_or("-".into(), |t| t.to_string());
                return Some(self.riadok_zmeny(&format!(
                    "zvýšenie nepomohlo – vynechaných pred {}, po {} za {} úseky, takt najviac {takt} MHz \
                     (strop pred {} MHz) – späť na úroveň {}/{normal}, pre vynechané snímky v tomto filme už nie vyššie",
                    sk.vynechanych,
                    sk.vynechanych_po,
                    sk.usekov,
                    sk.takt_pred_khz / 1000,
                    sk.pred
                )));
            }
        }
        // H171: kým sa zvýšenie overuje, alebo nad úrovňou, kde zvýšenie nepomohlo, vynechané snímky úroveň nezvýšia
        let nad_ucinkom = f.strop_ucinku.is_some_and(|m| f.uroven >= m);
        let snimky_zvysia = snimky_hodnotit && f.skuska.is_none() && !nad_ucinkom;
        if snimky_hodnotit && vynechane && !snimky_zvysia {
            f.rozhodnutie = if nad_ucinkom { "bez_ucinku" } else { "overuje" };
        }
        if snimky_zvysia && vynechane {
            let v_rozbehu = if rozbeh { " v rozbehu" } else { "" };
            zhorsenie.push(format!("vynechaných {}{v_rozbehu}", u.vynechanych));
        }
        // H141 (nález H140 D2): úsek s pauzou – obnovenia bez snímky sa nehodnotia (ticho H136 ich v pauze nehlási)
        let mut bez_nad = 0;
        if snimky_zvysia
            && !u.pauza
            && u.vynechanych > 0
            && let Some(z) = f.bez_snimky_zaklad
            && u.bez_snimky as f64 > z * u.cas_s + prah as f64
        {
            zhorsenie.push(format!("bez snímky {} (základ {:.0})", u.bez_snimky, z * u.cas_s));
            bez_nad = bez_nad_zakladom(u, f.bez_snimky_zaklad);
        }
        // snímky chýbali – úroveň, kde sa to stalo, je pre tento film zlá (dno sa zdvihne); kolo a vyťaženie stráži
        // pri znižovaní odhad (× pomer taktov), preto po nich dno ostáva (OSD po klávese nezdvihne strop na celý film)
        let snimky_chybali = !zhorsenie.is_empty();
        // H133: v horúcave (predpoveď nad strop − 1 °C) zvyšuje len chýbajúca snímka – dlhé kolo a vyťaženie nie
        let kolo = u.kolo_najviac_ms.map(|k| k.saturating_sub(u.osd_najviac_ms.unwrap_or(0)));
        if !horuco
            && !rozbeh
            && let Some(k) = kolo
            && k as f64 > f.perioda_ms
        {
            zhorsenie.push(format!("najdlhšie kolo {k} ms > snímka {:.0} ms", f.perioda_ms));
        }
        let strop_procesu = CPU_BLIZKO_STROPU * jadra_teraz as f64;
        if !horuco
            && (u.hlavne_pct.is_some_and(|p| p >= CPU_BLIZKO_STROPU)
                || u.cpu_pct.is_some_and(|p| p >= strop_procesu))
        {
            zhorsenie.push(format!(
                "procesor {}/{} %",
                u.cpu_pct.map_or("-".into(), |p| format!("{p:.0}")),
                u.hlavne_pct.map_or("-".into(), |p| format!("{p:.0}"))
            ));
        }
        if !zhorsenie.is_empty() {
            if f.uroven >= normal {
                f.rozhodnutie = "zhorsenie_normal";
                return None;
            }
            // H171: zvýšenie pre chýbajúce snímky sa overí na ďalších úsekoch; zvýšenie pre vyťaženie alebo dlhé kolo
            // overenie predošlého zruší (úroveň sa zmenila z iného dôvodu)
            f.skuska = None;
            if snimky_chybali {
                f.skuska = Some(SkuskaZvysenia {
                    pred: f.uroven,
                    dno_pred: f.dno,
                    takt_pred_khz: takt_teraz,
                    vynechanych: u.vynechanych,
                    bez_nad,
                    usekov: 0,
                    vynechanych_po: 0,
                    bez_nad_po: 0,
                    takt_po_mhz: None,
                });
            }
            f.uroven += 1;
            f.rozhodnutie = if rozbeh { "zhorsenie_rozbeh" } else { "zhorsenie" };
            // H139: rozbeh dno nezdvihne – snímky môže zahodiť aj otvorenie a nastavenie obrazovky
            if snimky_chybali && !rozbeh {
                f.dno = f.dno.max(f.uroven);
            }
            let uroven = f.uroven;
            return Some(
                self.riadok_zmeny(&format!("zhoršenie: {}, úroveň {uroven}/{normal}", zhorsenie.join(", "))),
            );
        }
        // H141 (nález H140 D2): úsek s pauzou základ neznižuje – ticho H136 v pauze nehlási obnovenia (predtým pauza
        // `bez_snimky` zvyšovala a `min` ju ignoroval; od H136 by základ klesol a 1 vynechaná snímka neskôr zdvihla
        // úroveň aj dno do konca filmu)
        let za_s = u.bez_snimky as f64 / u.cas_s;
        if !u.pauza {
            f.bez_snimky_zaklad = Some(f.bez_snimky_zaklad.map_or(za_s, |z| z.min(za_s)));
        }
        f.rozhodnutie = if rozbeh {
            "rozbeh"
        } else if hladovanie {
            "hladovanie"
        } else if vynechane && osd_dlhe {
            // H171: vynechané snímky pri dlhom kole OSD – úroveň sa nemení
            "osd"
        } else if vynechane && f.skuska.is_some() {
            "overuje"
        } else if vynechane && nad_ucinkom {
            "bez_ucinku"
        } else {
            "drzi"
        };
        // H276: keď zvuk dekóduje procesor, dno ostáva na 2 jadrách ([`ChladnePrehravanie::jadra_dna`]) – prechod na
        // 1 jadro (H139 D1) ani druhé jadro pre hladovanie sa nerieši
        if f.uroven == 0
            && self.jadier_dno < self.jadier_chlad
            && !(self.vypinatelne && f.druh.zvuk_softverom)
        {
            if hladovanie && vynechane && !f.dno_dve_jadra {
                // H139 (D2): na 1 jadre súperí sieťové vlákno (TLS, HTTP, HLS) so slučkou – druhé jadro, takt ostáva
                // (únik jadra ~35 mW – model H133)
                f.dno_dve_jadra = true;
                f.rozhodnutie = "hladovanie_2_jadra";
                return Some(self.riadok_zmeny(&format!(
                    "hladovanie siete (bez dát {}) a vynechaných {} na dne – druhé jadro, takt ostáva",
                    u.bez_udajov, u.vynechanych
                )));
            }
            let rezerva = u.cpu_pct.is_none_or(|p| p < CPU_NA_JEDNO_JADRO)
                && u.hlavne_pct.is_none_or(|p| p < CPU_NA_JEDNO_JADRO);
            if f.dno_dve_jadra && u.vynechanych == 0 && !hladovanie && rezerva {
                // H139 (D1): úsek na dne bez vynechaných snímok a s rezervou procesora – až teraz 1 jadro (H133)
                f.dno_dve_jadra = false;
                f.rozhodnutie = "dno_1_jadro";
                let cpu = u.cpu_pct.map_or("-".into(), |p| format!("{p:.0}"));
                return Some(self.riadok_zmeny(&format!(
                    "úsek na dne bez vynechaných snímok, procesor {cpu} % – na dne {} jadro",
                    self.jadier_dno
                )));
            }
        }
        let t = teplota?;
        if (t <= profil.ciel - POD_CIELOM_C && !horuco) || f.uroven <= f.dno {
            return None;
        }
        // odhad po znížení: vyťaženie a najdlhšie kolo rastú s pomerom taktov (a pri menej jadrách proces na jadro);
        // H133: v horúcave rovno na dno, ak to odhad dovolí, inak o stupeň
        let usekov = f.usekov;
        let perioda_ms = f.perioda_ms;
        let vydrzi = |ciel: usize| -> bool {
            let (jadra_nizsie, takt_nizsi) = self.strop_urovne(ciel);
            let pomer = takt_teraz as f64 / takt_nizsi.max(1) as f64;
            u.hlavne_pct.is_none_or(|p| p * pomer < CPU_BLIZKO_STROPU)
                && u.cpu_pct.is_none_or(|p| p * pomer < CPU_BLIZKO_STROPU * jadra_nizsie as f64)
                && kolo.is_none_or(|k| usekov <= 1 || k as f64 * pomer <= perioda_ms)
        };
        let (dno, uroven) = {
            let f = self.film.as_ref()?;
            (f.dno, f.uroven)
        };
        let nizsia = if horuco && vydrzi(dno) {
            dno
        } else if vydrzi(uroven - 1) {
            uroven - 1
        } else {
            return None;
        };
        let f = self.film.as_mut()?;
        f.uroven = nizsia;
        // H171: zníženie (pokoj, predpoveď) – overenie zvýšenia už neplatí
        f.skuska = None;
        let dovod = if horuco {
            f.rozhodnutie = "predpoved";
            let p = predpoved?;
            format!(
                "predpoveď {:.1} °C o {:.0} min (sklon {:+.2} °C/min, ustáli sa pri {:.1} °C) nad stropom − {:.0} °C, \
                 úroveň {nizsia}/{normal}",
                p.o_horizont,
                HORIZONT_FILMU_S / 60.0,
                p.sklon * 60.0,
                p.ustalena,
                REZERVA_PREDPOVEDE_C
            )
        } else {
            f.rozhodnutie = "pokoj";
            format!("pokoj, {t:.1} °C nad cieľom − {POD_CIELOM_C:.0} °C, úroveň {nizsia}/{normal}")
        };
        Some(self.riadok_zmeny(&dovod))
    }

    /// Riadok prehrávača od hostiteľa (Domov `TV (A8): TV FILM …`, skúška `film (A6): FILM …`): začiatok filmu,
    /// úsek `FILM_TEPLO`, koniec alebo chyba. Vráti riadok denníka pri zmene.
    pub fn riadok(
        &mut self,
        r: &str,
        teplota: Option<f64>,
        profil: Profil,
        teraz: Instant,
    ) -> Option<String> {
        if let Some(i) = r.find("FILM verzia=") {
            self.zacni_druh(DruhFilmu::z_riadku(&r[i..]), teplota, Some(profil), teraz)
        } else if r.contains("FILM_TEPLO cast=usek ") {
            let u = UsekFilmu::z_riadku(r)?;
            self.usek(&u, teplota, profil, teraz)
        } else if r.contains("FILM_VYSLEDOK ") {
            self.skonci_s_pamatou("koniec filmu – normál", teraz)
        } else if r.contains("FILM_CHYBA") {
            self.skonci_s_pamatou("chyba prehrávača – normál", teraz)
        } else {
            None
        }
    }

    /// H133: riadok rozhodnutí politiky počas filmu – najviac raz za [`RIADOK_STAVU`] (60 s), len kým beží chladné
    /// prehrávanie. `uplatnena` = úroveň zapísaná do cpufreq a hotplug (po regulátore a obmedzení filmu),
    /// `regulator` = (index, počet úrovní), `merane` = takty zmerané v čipe (volá sa len, keď je riadok na rade).
    ///
    /// ```text
    /// FILM_CHLAD teplota=66.3 sklon=+0.42 ustali=72.1 o10min=69.0 tau_s=840 uroven=0/3 dno=0 strop_mhz=1000 jadra=1
    ///   regulator=0/23 nudza=ano rozhodnutie=predpoved dno_jadier=1 rozbeh_vyn=0 hladovanie_vyn=0 osd_vyn=0
    ///   strop_ucinku=- zvuk_sw=nie
    ///   merane_mhz=cpu:1000,vdec:667,hevcf:0,vpu:666
    /// ```
    #[allow(clippy::too_many_arguments)]
    pub fn riadok_stavu(
        &mut self,
        teraz: Instant,
        teplota: Option<f64>,
        uplatnena: &Uroven,
        regulator: (usize, usize),
        nudza: bool,
        merane: impl FnOnce() -> Option<String>,
    ) -> Option<String> {
        let normal = self.normal();
        let tau = self.tau_s;
        // H139 (d3): predpoveď (regresia) len keď je riadok na rade
        if self
            .film
            .as_ref()?
            .posledny_stav
            .is_some_and(|s| teraz.saturating_duration_since(s) < RIADOK_STAVU)
        {
            return None;
        }
        let p = self.predpoved();
        let jadra_dna = self.jadra_dna();
        let f = self.film.as_mut()?;
        f.posledny_stav = Some(teraz);
        let c = |x: Option<f64>| x.map_or("-".to_string(), |v| format!("{v:.1}"));
        // H139 (d6): jadrá dna a úseky s vynechanými snímkami, ktoré rozbeh alebo hladovanie siete vysvetlili
        let mut r = format!(
            "FILM_CHLAD teplota={} sklon={} ustali={} o10min={} tau_s={tau:.0} uroven={}/{normal} dno={} strop_mhz={} \
             jadra={} regulator={}/{} nudza={} rozhodnutie={} dno_jadier={jadra_dna} rozbeh_vyn={} hladovanie_vyn={} \
             osd_vyn={} strop_ucinku={} zvuk_sw={}",
            c(teplota),
            p.map_or("-".to_string(), |p| format!("{:+.2}", p.sklon * 60.0)),
            c(p.map(|p| p.ustalena)),
            c(p.map(|p| p.o_horizont)),
            f.uroven,
            f.dno,
            uplatnena.takt_khz / 1000,
            uplatnena.jadra,
            regulator.0,
            regulator.1,
            if nudza { "ano" } else { "nie" },
            f.rozhodnutie,
            f.rozbeh_vynechanych,
            f.hladovanie_vynechanych,
            f.osd_vynechanych,
            f.strop_ucinku.map_or("-".to_string(), |m| m.to_string()),
            // H276: zvuk dekóduje procesor – dno a núdza na 2 jadrách
            if self.vypinatelne && f.druh.zvuk_softverom { "ano" } else { "nie" }
        );
        if let Some(m) = merane() {
            r += &format!(" merane_mhz={m}");
        }
        Some(r)
    }
}

/// **H281 (návrh dvojice H282+H283 #1, A 16. 12. 2026) – strop na energeticky najúčinnejšom takte.** Napätie
/// procesora S905X3 (`meson-sm1.dtsi`, tabuľka OPP) rastie nad 1608 MHz prudko: 1000–1608 MHz 770–810 mV, 1704 MHz
/// 850 mV, 1800 MHz 900 mV, 1908 MHz 950 mV [F]. Energeticky najúčinnejší takt (najlepší pomer výkonu a spotreby –
/// nad ním treba neúmerne vyššie napätie) je teda 1608 MHz: operácia stojí (810/950)² ≈ 0,73 energie pri 1908 MHz
/// a príkon pri plnom vyťažení ~0,61 (1608/1908 · 0,73) za cenu ~19 % dlhšieho času [H – dynamická zložka, únik bez
/// zmeny]. Domov medzi filmami (plagáty, obnovy S3) bežal na 4 jadrách až do 1908 MHz a krabičku zohrieval pred
/// ďalším filmom (H276 [F]: 58,1 → 61,2 °C za 29 s v menu).
///
/// Preto TV krabička nad [`NAJUCINNEJSI_TAKT_KHZ`] nejde, **okrem odozvy na kláves**: [`ODOZVA_PLNY_TAKT_S`] po
/// stlačení smie strážca plný takt (Domov reaguje rýchlo ako doteraz). Strop len **znižuje** – keď regulátor
/// (teplota) chce menej, platí jeho úroveň. Počet jadier sa nemení. Prepínač SKLENIK.TXT `najucinnejsi_takt=nie`.
pub const NAJUCINNEJSI_TAKT_KHZ: u32 = 1_608_000;
/// Ako dlho po stlačení klávesu smie procesor nad energeticky najúčinnejší takt (s) – vykreslenie odozvy Domova
/// trvá desatiny sekundy.
pub const ODOZVA_PLNY_TAKT_S: f64 = 2.0;

/// Úroveň obmedzená na energeticky najúčinnejší takt: najvyšší takt z `takty_khz` ≤ [`NAJUCINNEJSI_TAKT_KHZ`]; príkon a výkon ako v
/// [`urovne`]. `od_klavesu_s` = čas od posledného stlačenia; `takt_khz == 0` (doska bez DVFS) sa nemení.
pub fn strop_najucinnejsieho_taktu(u: Uroven, takty_khz: &[u32], jadier: u32, od_klavesu_s: f64) -> Uroven {
    if u.takt_khz <= NAJUCINNEJSI_TAKT_KHZ || od_klavesu_s < ODOZVA_PLNY_TAKT_S || jadier == 0 {
        return u;
    }
    let Some(strop) = takty_khz.iter().copied().filter(|&t| t > 0 && t <= NAJUCINNEJSI_TAKT_KHZ).max() else {
        return u;
    };
    let fmax = takty_khz.iter().copied().max().unwrap_or(strop).max(1);
    let f_ = strop as f64 / fmax as f64;
    let v = 0.8 + 0.2 * f_;
    let podiel = u.jadra as f64 / jadier as f64;
    Uroven { jadra: u.jadra, takt_khz: strop, prikon: podiel * f_ * v * v, vykon: podiel * f_ }
}

/// **H347 – dno taktu pri filme človeka (S905X3).** Výskum H346 [F]: X96 pri filme brzdila 62 % času (1000 MHz,
/// 2 jadrá), napätie pri 1000 MHz 0,77 V a pri 1608 MHz 0,81 V – 1608 MHz stojí v napätí len o 5 % viac. Kým je
/// teplota pod začiatkom brzdenia (strop − [`BRZDENIE_POD_STROPOM`] = 68 °C), film človeka (Domov prehráva) beží
/// aspoň na [`DNO_FILMU_KHZ`]; nad ním rozhoduje regulátor a chladné prehrávanie (návrat dna až pod 68 − 2 °C –
/// bez kmitania). **Nikdy menej ako [`JADIER_FILMU_CLOVEKA`] jadrá** – ani v núdzi, ani na dne chladného prehrávania
/// (H276 [F]: 1 jadro = 66 vynechaných snímok). Strop H281 (1608 MHz mimo odozvy klávesu) ostáva.
pub const DNO_FILMU_KHZ: u32 = 1_608_000;
/// **H347:** jadrá pri filme človeka najmenej.
pub const JADIER_FILMU_CLOVEKA: u32 = 2;
/// **H347:** začiatok brzdenia pod stropom (°C) – pod ním platí dno taktu [`DNO_FILMU_KHZ`].
pub const BRZDENIE_POD_STROPOM: f64 = 4.0;
/// **H347:** dno taktu sa vráti až toľko (°C) pod začiatkom brzdenia.
pub const NAVRAT_DNA_C: f64 = 2.0;

/// **H347:** stav dna filmu človeka (či teplota dosiahla začiatok brzdenia).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DnoFilmuCloveka {
    brzdi: bool,
    /// **H353:** dno taktu aj počas brzdenia (kHz, 0 = žiadne) – režim používateľa [`DNO_BRZDENIA_POUZIVATEL_KHZ`].
    dno_brzdenia_khz: u32,
}

/// **H353:** v režime používateľa ani pri brzdení (nad 78 °C, aj v núdzi) film človeka nejde pod 1000 MHz – Android
/// výrobcu brzdí na 2 jadrá a 1000 MHz a film ide plynulo [F]; bezpečnosť drží [`PoistkaHorucavy`] a jadro (110 °C).
pub const DNO_BRZDENIA_POUZIVATEL_KHZ: u32 = 1_000_000;

impl DnoFilmuCloveka {
    /// **H353:** dno pre režim používateľa – navyše pri brzdení najmenej [`DNO_BRZDENIA_POUZIVATEL_KHZ`].
    pub fn pre_pouzivatela() -> DnoFilmuCloveka {
        DnoFilmuCloveka { brzdi: false, dno_brzdenia_khz: DNO_BRZDENIA_POUZIVATEL_KHZ }
    }

    /// Brzdí sa (dno taktu neplatí)?
    pub fn brzdi(&self) -> bool {
        self.brzdi
    }

    /// Úroveň po dne filmu človeka: jadrá aspoň [`JADIER_FILMU_CLOVEKA`] vždy, takt aspoň [`DNO_FILMU_KHZ`] (najvyšší
    /// dostupný ≤ ňom) pod začiatkom brzdenia. Neznáma teplota = brzdí (bezpečnosť). Bez filmu nezmenená.
    pub fn obmedz(
        &mut self,
        u: Uroven,
        takty_khz: &[u32],
        jadier: u32,
        teplota: Option<f64>,
        profil: Profil,
        film_cloveka: bool,
    ) -> Uroven {
        if !film_cloveka || jadier == 0 {
            self.brzdi = false;
            return u;
        }
        let zaciatok = profil.strop - BRZDENIE_POD_STROPOM;
        self.brzdi = match teplota {
            None => true,
            Some(t) if t >= zaciatok => true,
            Some(t) if t < zaciatok - NAVRAT_DNA_C => false,
            Some(_) => self.brzdi,
        };
        let jadra = u.jadra.max(JADIER_FILMU_CLOVEKA.min(jadier));
        let dno = takty_khz.iter().copied().filter(|&t| t > 0 && t <= DNO_FILMU_KHZ).max();
        // H353: dno pri brzdení (režim používateľa) – len pri známej teplote (neznáma = bezpečný režim)
        let dno_brzdenia = takty_khz
            .iter()
            .copied()
            .filter(|&t| t > 0 && t <= self.dno_brzdenia_khz && teplota.is_some())
            .max();
        let takt_khz = match (dno, dno_brzdenia) {
            (Some(d), _) if !self.brzdi && u.takt_khz > 0 => u.takt_khz.max(d),
            (_, Some(d)) if self.brzdi && u.takt_khz > 0 => u.takt_khz.max(d),
            _ => u.takt_khz,
        };
        if (jadra, takt_khz) == (u.jadra, u.takt_khz) {
            return u;
        }
        let fmax = takty_khz.iter().copied().max().unwrap_or(takt_khz).max(1);
        let f_ = if takt_khz > 0 { takt_khz as f64 / fmax as f64 } else { 1.0 };
        let v = 0.8 + 0.2 * f_;
        let podiel = jadra as f64 / jadier as f64;
        Uroven { jadra, takt_khz, prikon: podiel * f_ * v * v, vykon: podiel * f_ }
    }
}

// ---------------------------------------------------------------- H369: voľno chladnej RPi 3

/// **H369 – voľno chladnej Raspberry Pi 3** (Hýfa 21. 12.: 03 kovový chladič a 04 plastová krabička pri filme
/// 37–49 °C, strážca aj tak strop 800 MHz). Príčina [F – kód a zdroj jadra]: ovládač taktu `raspberrypi-cpufreq`
/// (`CONFIG_ARM_RASPBERRYPI_CPUFREQ=y`, `RASPBERRYPI_FREQ_INTERVAL` 100 MHz) ponúka takty od najnižšieho po najvyšší
/// po 100 MHz – RPi 3 B+ 600, 700 … 1400 MHz. Chladné prehrávanie (H86, [`stupne_prehravania`]) z nich vyberie
/// stupne 600, **800** (~60 % z 1400 MHz = začiatok filmu) a 1100 MHz, takže film s hardvérovým dekodérom
/// (`bcm2835-codec`) začína na 800 MHz **bez ohľadu na teplotu** a vyššie ide len pri zhoršení (vynechané snímky);
/// zvýšenie, ktoré „nepomohlo“ (H171), sa vráti. Firmvér to nie je (`temp_soft_limit=60` – 1,4 → 1,2 GHz až od
/// 60 °C, `temp_limit=75`), podpätie strážca nečíta do stropu vôbec.
///
/// Oprava: na RPi 3 počas chladného prehrávania **pod cieľom profilu** (60 °C – zároveň mäkký tepelný limit
/// firmvéru) strop chladného prehrávania neplatí – platí úroveň regulátora (teplota, rast, predpoveď okolia R125)
/// a takt aspoň [`DNO_CHLADNEJ_RPI3_KHZ`]. Od cieľa brzdí chladné prehrávanie ako doteraz; voľno sa vráti až pod
/// cieľ − [`NAVRAT_VOLNA_RPI3_C`] (bez kmitania). Neznáma teplota a núdza regulátora (strop − 3 °C) = brzdenie.
/// Napätie jadra RPi 3 je od 600 po 1400 MHz rovnaké (1,2 V – `pokoj.rs`), pri hardvérovom dekodéri procesor väčšinu
/// času spí – vyšší strop pridá málo tepla [H – overí `FILM_TEPLO` na 03/04]. Ostatné dosky sa nemenia.
pub const DNO_CHLADNEJ_RPI3_KHZ: u32 = 1_200_000;
/// **H369:** voľno sa po brzdení vráti až toľko °C pod cieľom (RPi 3: pod 57 °C).
pub const NAVRAT_VOLNA_RPI3_C: f64 = 3.0;

/// **H369:** Raspberry Pi 3 (3 B, 3 B+, 3 A+ – BCM2837) podľa mena modelu.
pub fn je_rpi3(model: &str) -> bool {
    model.contains("Raspberry Pi 3")
}

/// **H369:** prečo platí terajší strop taktu počas filmu (riadok `TEPLO_STROP dovod=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DovodStropuTaktu {
    /// film bez chladného prehrávania (softvérový dekodér, žiadny film) – rozhoduje regulátor
    Regulator,
    /// chladná doska – strop chladného prehrávania neplatí (regulátor, dno 1200 MHz)
    ChladnaDoska,
    /// teplota od cieľa (a kým neklesne pod cieľ − 3 °C) – strop chladného prehrávania
    Teplo,
    /// núdza regulátora (strop − 3 °C) – strop chladného prehrávania a najnižšia úroveň
    Nudza,
    /// teplota sa nedá prečítať – bezpečný režim
    BezTeploty,
}

impl DovodStropuTaktu {
    /// Slovo do denníka.
    pub fn slovo(self) -> &'static str {
        match self {
            DovodStropuTaktu::Regulator => "regulator",
            DovodStropuTaktu::ChladnaDoska => "chladna_doska",
            DovodStropuTaktu::Teplo => "teplo",
            DovodStropuTaktu::Nudza => "nudza",
            DovodStropuTaktu::BezTeploty => "bez_teploty",
        }
    }
}

/// **H369:** stav voľna chladnej RPi 3 (či teplota dosiahla cieľ a ešte neklesla pod návrat).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct VolnoChladnejRpi3 {
    brzdi: bool,
}

impl VolnoChladnejRpi3 {
    /// Brzdí sa teplom (strop chladného prehrávania platí)?
    #[cfg(test)]
    pub fn brzdi(&self) -> bool {
        self.brzdi
    }

    /// Úroveň po voľne: `regulator` = úroveň regulátora pred chladným prehrávaním, `chladne` = po ňom
    /// ([`ChladnePrehravanie::obmedz`]), `film` = chladné prehrávanie beží. Pod cieľom (a po brzdení pod cieľ − 3 °C)
    /// takt aj jadrá najmenej ako regulátor a chladné prehrávanie, takt aspoň [`DNO_CHLADNEJ_RPI3_KHZ`]; inak
    /// `chladne` bez zmeny. Vráti aj dôvod stropu.
    #[allow(clippy::too_many_arguments)]
    pub fn obmedz(
        &mut self,
        regulator: Uroven,
        chladne: Uroven,
        takty_khz: &[u32],
        jadier: u32,
        teplota: Option<f64>,
        profil: Profil,
        film: bool,
        nudza: bool,
    ) -> (Uroven, DovodStropuTaktu) {
        self.brzdi = match teplota {
            None => true,
            Some(t) if !t.is_finite() || t >= profil.ciel => true,
            Some(t) if t < profil.ciel - NAVRAT_VOLNA_RPI3_C => false,
            Some(_) => self.brzdi,
        };
        if !film {
            return (chladne, DovodStropuTaktu::Regulator);
        }
        if teplota.is_none() {
            return (chladne, DovodStropuTaktu::BezTeploty);
        }
        if nudza {
            return (chladne, DovodStropuTaktu::Nudza);
        }
        if self.brzdi || jadier == 0 {
            return (chladne, DovodStropuTaktu::Teplo);
        }
        let jadra = regulator.jadra.max(chladne.jadra).min(jadier);
        let dno = takty_khz.iter().copied().filter(|&t| t > 0 && t <= DNO_CHLADNEJ_RPI3_KHZ).max();
        let takt_khz = if regulator.takt_khz > 0 {
            regulator.takt_khz.max(chladne.takt_khz).max(dno.unwrap_or(0))
        } else {
            0
        };
        if (jadra, takt_khz) == (chladne.jadra, chladne.takt_khz) {
            return (chladne, DovodStropuTaktu::ChladnaDoska);
        }
        let fmax = takty_khz.iter().copied().max().unwrap_or(takt_khz).max(1);
        let f_ = if takt_khz > 0 { takt_khz as f64 / fmax as f64 } else { 1.0 };
        let v = 0.8 + 0.2 * f_;
        let podiel = jadra as f64 / jadier as f64;
        (
            Uroven { jadra, takt_khz, prikon: podiel * f_ * v * v, vykon: podiel * f_ },
            DovodStropuTaktu::ChladnaDoska,
        )
    }
}

/// **H369:** napájanie podľa snímača firmvéru (`rpi_volt`, `in0_lcrit_alarm` – lepkavý príznak podpätia, ovládač ho
/// číta a nuluje každé 2 s):
/// `Some(true)` podpätie, `Some(false)` v poriadku, `None` bez snímača.
fn slovo_podpatia(podpatie: Option<bool>) -> &'static str {
    match podpatie {
        Some(true) => "ano",
        Some(false) => "nie",
        None => "-",
    }
}

/// **H369:** riadok `TEPLO_STROP` – dôvod stropu taktu počas filmu (na RPi 3 pri každej zmene dôvodu).
#[allow(clippy::too_many_arguments)]
pub fn riadok_teplo_stropu(
    dovod: DovodStropuTaktu,
    teplota: Option<f64>,
    uplatnena: &Uroven,
    regulator: &Uroven,
    chladne: &Uroven,
    profil: Profil,
    podpatie: Option<bool>,
    podpatie_bolo: bool,
) -> String {
    format!(
        "TEPLO_STROP dovod={} teplota={} strop_mhz={} jadra={} regulator_mhz={} chladne_mhz={} volno_pod_c={:.0} \
         navrat_pod_c={:.0} dno_mhz={} podpatie={} podpatie_bolo={} (H369)",
        dovod.slovo(),
        teplota.map_or("-".to_string(), |t| format!("{t:.1}")),
        uplatnena.takt_khz / 1000,
        uplatnena.jadra,
        regulator.takt_khz / 1000,
        chladne.takt_khz / 1000,
        profil.ciel,
        profil.ciel - NAVRAT_VOLNA_RPI3_C,
        DNO_CHLADNEJ_RPI3_KHZ / 1000,
        slovo_podpatia(podpatie),
        if podpatie_bolo { "ano" } else { "nie" },
    )
}

/// **H369:** riadok `NAPAJANIE` (RPi 3 – pri štarte a pri každej zmene snímača podpätia). Podpätie brzdenie strážcu
/// nemení – firmvér pri ňom znižuje takt sám; riadok povie vlastníkovi, že treba lepší zdroj.
pub fn riadok_napajania(podpatie: Option<bool>, podpatie_bolo: bool) -> String {
    let rada = match (podpatie, podpatie_bolo) {
        (Some(true), _) => {
            "podpätie teraz – firmvér brzdí takt sám; treba zdroj 5,1 V / 2,5 A a krátky hrubší kábel"
        }
        (_, true) => "podpätie bolo od štartu – treba zdroj 5,1 V / 2,5 A a krátky hrubší kábel",
        (Some(false), false) => "v poriadku",
        (None, false) => "bez snímača",
    };
    format!(
        "NAPAJANIE podpatie={} podpatie_bolo={} snimac=rpi_volt ({rada}; H369)",
        slovo_podpatia(podpatie),
        if podpatie_bolo { "ano" } else { "nie" }
    )
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// **H369:** takty RPi 3 B+ z ovládača `raspberrypi-cpufreq` (600 … 1400 MHz po 100 MHz).
    fn takty_rpi3() -> Vec<u32> {
        (6..=14).map(|x| x * 100_000).collect()
    }

    fn plna_rpi3() -> Uroven {
        *urovne(&takty_rpi3(), 4).last().unwrap()
    }

    /// **H369 [F]:** príčina stropu 800 MHz – chladné prehrávanie začína film na ~60 % z 1400 MHz = 800 MHz aj na
    /// studenej doske; RPi 3 jadrá nevypína (spin-table), takže 4 jadrá.
    #[test]
    fn h369_pricina_strop_800_mhz() {
        let t = takty_rpi3();
        assert_eq!(stupne_prehravania(&t), Some((vec![600_000, 800_000, 1_100_000], 1)));
        let mut c = ChladnePrehravanie::nove(&t, 4, false).unwrap();
        let teraz = Instant::now();
        c.zacni("bcm2835-codec", Some(25.0), teraz);
        assert!(c.aktivne());
        let u = c.obmedz(plna_rpi3(), false);
        assert_eq!((u.jadra, u.takt_khz), (4, 800_000), "strop chladného prehrávania bez ohľadu na teplotu");
    }

    /// **H369:** pod cieľom (60 °C) voľno – úroveň regulátora (1400 MHz), takt aspoň 1200 MHz; od 60 °C strop
    /// chladného prehrávania, voľno späť až pod 57 °C; núdza a neznáma teplota brzdia.
    #[test]
    fn h369_volno_chladnej_rpi3() {
        let t = takty_rpi3();
        let p = Profil::pre_model("Raspberry Pi 3 Model B Plus Rev 1.3");
        assert_eq!(p, Profil { ciel: 60.0, strop: 70.0 }, "profil RPi 3 bez zmeny");
        let mut c = ChladnePrehravanie::nove(&t, 4, false).unwrap();
        c.zacni("bcm2835-codec", Some(25.0), Instant::now());
        let plna = plna_rpi3();
        let chladne = c.obmedz(plna, false);
        let mut v = VolnoChladnejRpi3::default();
        let (u, d) = v.obmedz(plna, chladne, &t, 4, Some(41.0), p, true, false);
        assert_eq!((u.jadra, u.takt_khz, d), (4, 1_400_000, DovodStropuTaktu::ChladnaDoska));
        assert!(u.prikon > chladne.prikon && u.vykon > chladne.vykon);
        // regulátor nižšie (napr. rozbeh po štarte) – dno 1200 MHz
        let nizka = urovne(&t, 4).into_iter().find(|x| x.takt_khz == 700_000 && x.jadra == 4).unwrap();
        let ch = c.obmedz(nizka, false);
        let (u, _) = v.obmedz(nizka, ch, &t, 4, Some(49.0), p, true, false);
        assert_eq!((u.jadra, u.takt_khz), (4, 1_200_000));
        // 59,9 °C ešte voľno
        assert_eq!(v.obmedz(plna, chladne, &t, 4, Some(59.9), p, true, false).0.takt_khz, 1_400_000);
        // od cieľa brzdí chladné prehrávanie
        let (u, d) = v.obmedz(plna, chladne, &t, 4, Some(60.0), p, true, false);
        assert_eq!((u.takt_khz, d), (800_000, DovodStropuTaktu::Teplo));
        assert!(v.brzdi());
        // hysterézia: 58 °C ešte brzdí, pod 57 °C voľno
        assert_eq!(v.obmedz(plna, chladne, &t, 4, Some(58.0), p, true, false).1, DovodStropuTaktu::Teplo);
        assert_eq!(v.obmedz(plna, chladne, &t, 4, Some(57.0), p, true, false).1, DovodStropuTaktu::Teplo);
        let (u, d) = v.obmedz(plna, chladne, &t, 4, Some(56.9), p, true, false);
        assert_eq!((u.takt_khz, d), (1_400_000, DovodStropuTaktu::ChladnaDoska));
        // núdza regulátora a neznáma teplota – strop chladného prehrávania (bezpečnosť)
        let (u, d) = v.obmedz(plna, chladne, &t, 4, Some(45.0), p, true, true);
        assert_eq!((u, d), (chladne, DovodStropuTaktu::Nudza));
        let (u, d) = v.obmedz(plna, chladne, &t, 4, None, p, true, false);
        assert_eq!((u, d), (chladne, DovodStropuTaktu::BezTeploty));
        assert!(v.brzdi(), "neznáma teplota = brzdí aj potom");
        assert_eq!(v.obmedz(plna, chladne, &t, 4, Some(58.0), p, true, false).1, DovodStropuTaktu::Teplo);
        assert_eq!(v.obmedz(plna, chladne, &t, 4, Some(f64::NAN), p, true, false).1, DovodStropuTaktu::Teplo);
        // bez chladného prehrávania (softvérový dekodér) nič nemení
        let (u, d) = v.obmedz(nizka, nizka, &t, 4, Some(40.0), p, false, false);
        assert_eq!((u, d), (nizka, DovodStropuTaktu::Regulator));
    }

    /// **H369:** voľno nikdy neznižuje pod chladné prehrávanie (dno chladného stupňa) a pri regulátore bez taktu
    /// (doska bez DVFS) takt nemení.
    #[test]
    fn h369_volno_neznizuje() {
        let t = takty_rpi3();
        let p = Profil::pre_model("Raspberry Pi 3 Model B Rev 1.2");
        let mut v = VolnoChladnejRpi3::default();
        let reg = Uroven { jadra: 2, takt_khz: 600_000, prikon: 0.1, vykon: 0.1 };
        let ch = Uroven { jadra: 4, takt_khz: 1_100_000, prikon: 0.5, vykon: 0.5 };
        let (u, _) = v.obmedz(reg, ch, &t, 4, Some(40.0), p, true, false);
        assert_eq!((u.jadra, u.takt_khz), (4, 1_200_000));
        let bez = Uroven { jadra: 4, takt_khz: 0, prikon: 1.0, vykon: 1.0 };
        let (u, _) = v.obmedz(bez, bez, &[], 4, Some(40.0), p, true, false);
        assert_eq!(u, bez);
    }

    /// **H369:** ostatné dosky sa nemenia – voľno len pre RPi 3; firmvér RPi 3 B+ nemá vlastný strop taktu
    /// (žiadne `arm_freq`), mäkký tepelný limit = cieľ profilu (60 °C).
    #[test]
    fn h369_len_rpi3_a_firmver() {
        assert!(je_rpi3("Raspberry Pi 3 Model B Plus Rev 1.3"));
        assert!(je_rpi3("Raspberry Pi 3 Model B Rev 1.2"));
        for m in [
            "Raspberry Pi 4 Model B Rev 1.4",
            "Raspberry Pi 400 Rev 1.0",
            "Raspberry Pi 5 Model B Rev 1.0",
            "Amediatech X96 Max Plus",
            "Hardkernel ODROID-C4",
            "Tanix TX68",
        ] {
            assert!(!je_rpi3(m), "{m}");
        }
        let cfg = include_str!("../../boot/config.txt");
        assert!(!cfg.lines().any(|r| r.trim_start().starts_with("arm_freq")), "bez arm_freq");
        let pi3p = cfg.split("[pi3+]").nth(1).unwrap();
        let mlimit = pi3p.lines().find_map(|r| r.strip_prefix("temp_soft_limit=")).unwrap();
        assert_eq!(
            mlimit.trim().parse::<f64>().unwrap(),
            Profil::pre_model("Raspberry Pi 3 Model B Plus").ciel
        );
    }

    /// **H369:** riadky `TEPLO_STROP` a `NAPAJANIE`.
    #[test]
    fn h369_riadky_dennika() {
        let p = Profil::pre_model("Raspberry Pi 3 Model B Plus Rev 1.3");
        let u = |t: u32| Uroven { jadra: 4, takt_khz: t, prikon: 0.5, vykon: 0.5 };
        let r = riadok_teplo_stropu(
            DovodStropuTaktu::ChladnaDoska,
            Some(41.3),
            &u(1_400_000),
            &u(1_400_000),
            &u(800_000),
            p,
            Some(false),
            false,
        );
        assert_eq!(
            r,
            "TEPLO_STROP dovod=chladna_doska teplota=41.3 strop_mhz=1400 jadra=4 regulator_mhz=1400 chladne_mhz=800 \
             volno_pod_c=60 navrat_pod_c=57 dno_mhz=1200 podpatie=nie podpatie_bolo=nie (H369)"
        );
        let r = riadok_teplo_stropu(
            DovodStropuTaktu::Teplo,
            None,
            &u(800_000),
            &u(1_400_000),
            &u(800_000),
            p,
            None,
            true,
        );
        assert!(
            r.starts_with("TEPLO_STROP dovod=teplo teplota=- strop_mhz=800 ")
                && r.contains("podpatie=- podpatie_bolo=ano")
        );
        let n = riadok_napajania(Some(true), true);
        assert!(
            n.starts_with("NAPAJANIE podpatie=ano podpatie_bolo=ano snimac=rpi_volt")
                && n.contains("5,1 V / 2,5 A")
        );
        assert!(riadok_napajania(Some(false), false).contains("v poriadku"));
        assert!(riadok_napajania(Some(false), true).contains("bolo od štartu"));
        assert!(riadok_napajania(None, false).starts_with("NAPAJANIE podpatie=- "));
    }

    /// **H347:** dno filmu človeka – 2 jadrá vždy, 1608 MHz pod 68 °C (X96 strop 72), návrat dna pod 66 °C.
    #[test]
    fn h347_dno_filmu_cloveka() {
        const T: [u32; 8] =
            [1_000_000, 1_200_000, 1_404_000, 1_500_000, 1_608_000, 1_704_000, 1_800_000, 1_908_000];
        let p = Profil::pre_model("Amediatech X96 Max Plus");
        let u = |j: u32, t: u32| Uroven { jadra: j, takt_khz: t, prikon: 0.1, vykon: 0.1 };
        let mut d = DnoFilmuCloveka::default();
        // bez filmu nič
        assert_eq!(d.obmedz(u(1, 1_000_000), &T, 4, Some(50.0), p, false), u(1, 1_000_000));
        // film, chladno: 1 jadro 1000 MHz → 2 jadrá 1608 MHz
        let k = d.obmedz(u(1, 1_000_000), &T, 4, Some(60.0), p, true);
        assert_eq!((k.jadra, k.takt_khz), (2, 1_608_000));
        assert!((k.vykon - 2.0 / 4.0 * 1_608_000.0 / 1_908_000.0).abs() < 1e-9);
        // vyššia úroveň sa nemení (dno len zdvíha)
        assert_eq!(d.obmedz(u(4, 1_908_000), &T, 4, Some(60.0), p, true), u(4, 1_908_000));
        // 68 °C = začiatok brzdenia: takt regulátora, jadrá aspoň 2 (aj v núdzi)
        let k = d.obmedz(u(1, 1_000_000), &T, 4, Some(68.0), p, true);
        assert_eq!((k.jadra, k.takt_khz), (2, 1_000_000));
        assert!(d.brzdi());
        // hysterézia: 67 °C ešte brzdí, pod 66 °C dno späť
        assert_eq!(d.obmedz(u(1, 1_000_000), &T, 4, Some(67.0), p, true).takt_khz, 1_000_000);
        assert_eq!(d.obmedz(u(1, 1_000_000), &T, 4, Some(65.9), p, true).takt_khz, 1_608_000);
        // neznáma teplota – brzdí, jadrá 2
        let k = d.obmedz(u(1, 1_000_000), &T, 4, None, p, true);
        assert_eq!((k.jadra, k.takt_khz), (2, 1_000_000));
        // doska s jedným jadrom a bez DVFS
        assert_eq!(d.obmedz(u(1, 0), &[], 1, Some(40.0), p, true), u(1, 0));
    }

    const TAKTY_S905X3: [u32; 12] = [
        100_000, 250_000, 500_000, 667_000, 1_000_000, 1_200_000, 1_398_000, 1_512_000, 1_608_000, 1_704_000,
        1_800_000, 1_908_000,
    ];

    /// **H353:** hranice S905X3 v režime používateľa (65/82 → brzdenie 78, núdza 79, návrat dna pod 76) a vo
    /// vývojovom režime presne ako H347 (60/72); iné dosky režim nemení.
    #[test]
    fn h353_hranice_pouzivatel_vs_vyvoj() {
        for model in ["Amediatech X96 Max Plus", "Hardkernel ODROID-C4"] {
            let p = Profil::pre_model_v_rezime(model, true);
            assert_eq!(p, Profil { ciel: 65.0, strop: 82.0 }, "{model}");
            assert_eq!(p.strop - BRZDENIE_POD_STROPOM, 78.0, "začiatok brzdenia");
            assert_eq!(p.strop - NUDZA_POD_STROPOM, 79.0, "núdza");
            assert_eq!(p.strop - BRZDENIE_POD_STROPOM - NAVRAT_DNA_C, 76.0, "návrat dna");
            // vývojový režim nezmenený
            let v = Profil::pre_model_v_rezime(model, false);
            assert_eq!(v, Profil::pre_model(model));
            assert_eq!(v, Profil { ciel: 60.0, strop: 72.0 });
        }
        for model in ["Tanix TX68", "Raspberry Pi 4 Model B", "Raspberry Pi 3 Model B Plus"] {
            assert_eq!(Profil::pre_model_v_rezime(model, true), Profil::pre_model(model), "{model}");
        }
        // regulátor: núdza pri 79 °C, nie pri 78,9 °C
        let mut r =
            Regulator::novy(urovne(&TAKTY_S905X3, 4), Profil::pre_model_v_rezime("X96 Max Plus", true));
        r.krok(78.9, 1.0);
        assert!(!r.nudza());
        r.krok(79.0, 1.0);
        assert!(r.nudza());
        assert_eq!(r.index(), 0, "pri núdzi najnižšia úroveň regulátora");
        // vývoj: núdza už pri 69 °C
        let mut r =
            Regulator::novy(urovne(&TAKTY_S905X3, 4), Profil::pre_model_v_rezime("X96 Max Plus", false));
        r.krok(69.0, 1.0);
        assert!(r.nudza());
    }

    /// **H353:** riadiaca teplota = max(čip, DDR); bez DDR len čip; bez čipu nič.
    #[test]
    fn h353_max_cip_ddr() {
        assert_eq!(riadiaca_teplota(Some(88.0), Some(93.5)), Some(93.5));
        assert_eq!(zdroj_riadenia(Some(88.0), Some(93.5)), "ddr");
        assert_eq!(riadiaca_teplota(Some(70.0), Some(65.0)), Some(70.0));
        assert_eq!(zdroj_riadenia(Some(70.0), Some(65.0)), "cip");
        assert_eq!(zdroj_riadenia(Some(70.0), Some(70.0)), "cip");
        assert_eq!(riadiaca_teplota(Some(70.0), None), Some(70.0));
        assert_eq!(zdroj_riadenia(Some(70.0), None), "cip");
        assert_eq!(riadiaca_teplota(None, Some(70.0)), None);
    }

    /// **H353:** dno filmu človeka v režime používateľa – 2 jadrá vždy, 1608 MHz pod 78 °C, nad tým (aj v núdzi)
    /// nikdy pod 1000 MHz; návrat 1608 MHz pod 76 °C. Vývojové dno pri brzdení takt nedrží.
    #[test]
    fn h353_dno_1000_mhz_a_2_jadra() {
        let p = Profil::pre_model_v_rezime("Amediatech X96 Max Plus", true);
        let u = |j: u32, t: u32| Uroven { jadra: j, takt_khz: t, prikon: 0.1, vykon: 0.1 };
        let mut d = DnoFilmuCloveka::pre_pouzivatela();
        let k = d.obmedz(u(1, 100_000), &TAKTY_S905X3, 4, Some(70.0), p, true);
        assert_eq!((k.jadra, k.takt_khz), (2, 1_608_000));
        let k = d.obmedz(u(1, 100_000), &TAKTY_S905X3, 4, Some(77.9), p, true);
        assert_eq!((k.jadra, k.takt_khz), (2, 1_608_000), "pod 78 °C ešte dno 1608");
        // 78 °C – brzdí, ale nie pod 1000 MHz a 2 jadrá
        let k = d.obmedz(u(1, 100_000), &TAKTY_S905X3, 4, Some(78.0), p, true);
        assert!(d.brzdi());
        assert_eq!((k.jadra, k.takt_khz), (2, 1_000_000));
        // núdza (79 °C a viac, regulátor na najnižšej úrovni) – stále 2 jadrá a 1000 MHz
        for t in [79.0, 85.0, 95.0] {
            let k = d.obmedz(u(1, 100_000), &TAKTY_S905X3, 4, Some(t), p, true);
            assert_eq!((k.jadra, k.takt_khz), (2, 1_000_000), "{t} °C");
        }
        // vyššia úroveň regulátora sa pri brzdení nemení
        assert_eq!(d.obmedz(u(2, 1_200_000), &TAKTY_S905X3, 4, Some(80.0), p, true), u(2, 1_200_000));
        // hysterézia: 76,5 °C ešte brzdí (1000), pod 76 °C späť 1608
        assert_eq!(d.obmedz(u(1, 100_000), &TAKTY_S905X3, 4, Some(76.5), p, true).takt_khz, 1_000_000);
        assert_eq!(d.obmedz(u(1, 100_000), &TAKTY_S905X3, 4, Some(75.9), p, true).takt_khz, 1_608_000);
        // neznáma teplota – bezpečný režim: takt regulátora, len 2 jadrá
        let k = d.obmedz(u(1, 100_000), &TAKTY_S905X3, 4, None, p, true);
        assert_eq!((k.jadra, k.takt_khz), (2, 100_000));
        // bez filmu nič
        assert_eq!(d.obmedz(u(1, 100_000), &TAKTY_S905X3, 4, Some(80.0), p, false), u(1, 100_000));
        // vývojový režim: pri brzdení takt regulátora (H347 bez zmeny)
        let pv = Profil::pre_model("Amediatech X96 Max Plus");
        let mut v = DnoFilmuCloveka::default();
        let k = v.obmedz(u(1, 100_000), &TAKTY_S905X3, 4, Some(70.0), pv, true);
        assert_eq!((k.jadra, k.takt_khz), (2, 100_000));
        let k = v.obmedz(u(1, 100_000), &TAKTY_S905X3, 4, Some(60.0), pv, true);
        assert_eq!((k.jadra, k.takt_khz), (2, 1_608_000));
    }

    /// **H353:** poistka 90 °C dlhšie ako 60 s počas filmu človeka → pauza (raz za odpočet); pokles pod 88 °C
    /// alebo koniec filmu odpočet zruší.
    #[test]
    fn h353_poistka_90_c_60_s() {
        let mut p = PoistkaHorucavy::default();
        // 89,9 °C nezačne
        assert!(!p.krok(Some(89.9), true, 0.0));
        assert_eq!(p.nad_prahom_s(0.0), None);
        // 90 °C od t = 10 s; 60 s ešte nie, po 60 s áno
        assert!(!p.krok(Some(90.0), true, 10.0));
        assert!(!p.krok(Some(89.0), true, 40.0), "pokles na 89 °C odpočet nezruší");
        assert!(!p.krok(Some(91.0), true, 70.0));
        assert_eq!(p.nad_prahom_s(70.0), Some(60.0));
        assert!(p.krok(Some(91.0), true, 70.5), "dlhšie ako 60 s → pauza");
        // po zásahu nový odpočet – ďalšia pauza až po ďalších 60 s
        assert!(!p.krok(Some(91.0), true, 71.0));
        assert!(!p.krok(Some(91.0), true, 131.0));
        assert!(p.krok(Some(91.0), true, 132.0));
        // pod 88 °C zrušené
        assert!(!p.krok(Some(92.0), true, 200.0));
        assert!(!p.krok(Some(87.9), true, 230.0));
        assert!(!p.krok(Some(92.0), true, 240.0));
        assert!(!p.krok(Some(92.0), true, 290.0), "odpočet od 240 s");
        // koniec filmu zruší
        assert!(!p.krok(Some(92.0), false, 320.0));
        assert_eq!(p.nad_prahom_s(320.0), None);
        // neznáma teplota – poistka nerozhoduje (bezpečný režim strážcu)
        assert!(!p.krok(None, true, 400.0));
    }

    /// Prejde `od..=po` s krokom 1 s pri teplote `t` a vráti zásahy (okrem `Nic`) s časom.
    fn brzda_beh(b: &mut BrzdaHorucavy, t: f64, film: bool, od: u32, po: u32) -> Vec<(u32, ZasahHorucavy)> {
        (od..=po)
            .map(|s| (s, b.krok(Some(t), film, s as f64)))
            .filter(|(_, z)| *z != ZasahHorucavy::Nic)
            .collect()
    }

    /// **H357:** 1. a 2. zásah za 30 min = pauza, 3. = stop a 10 min chladenia; film pustený v chladení sa znova
    /// zastaví (najviac raz za 10 s); po chladení normál (nové okno zásahov).
    #[test]
    fn h357_treti_zasah_stop_a_chladenie() {
        let mut b = BrzdaHorucavy::default();
        let z = brzda_beh(&mut b, 92.0, true, 0, 185);
        assert_eq!(
            z,
            vec![
                (61, ZasahHorucavy::Pauza),
                (123, ZasahHorucavy::Pauza),
                (185, ZasahHorucavy::Stop(DovodStopu::TretiZasah))
            ]
        );
        assert!(b.chladi(186.0));
        assert_eq!(b.zostava_min(186.0), Some(10));
        assert_eq!(b.zostava_min(185.0 + 541.0), Some(1));
        // Domov film ešte končí – ďalší stop až po 10 s
        let z = brzda_beh(&mut b, 92.0, true, 186, 196);
        assert_eq!(z, vec![(195, ZasahHorucavy::Stop(DovodStopu::PocasChladenia))]);
        // bez filmu nič, ani poistka
        assert!(brzda_beh(&mut b, 95.0, false, 197, 784).is_empty());
        assert!(b.chladi(784.0));
        // koniec chladenia raz
        assert_eq!(b.krok(Some(70.0), false, 785.0), ZasahHorucavy::KoniecChladenia);
        assert!(!b.chladi(785.0) && b.zostava_min(785.0).is_none());
        assert_eq!(b.zasahov_v_okne(785.0), 0, "po chladení nové okno");
        assert_eq!(brzda_beh(&mut b, 92.0, true, 786, 900), vec![(847, ZasahHorucavy::Pauza)]);
    }

    /// **H357:** zásahy staršie ako 30 min sa nepočítajú – 3 pauzy rozložené v čase film nezastavia.
    #[test]
    fn h357_okno_30_min() {
        let mut b = BrzdaHorucavy::default();
        assert_eq!(brzda_beh(&mut b, 92.0, true, 0, 61), vec![(61, ZasahHorucavy::Pauza)]);
        assert!(brzda_beh(&mut b, 80.0, true, 62, 1000).is_empty());
        assert_eq!(brzda_beh(&mut b, 92.0, true, 1001, 1062), vec![(1062, ZasahHorucavy::Pauza)]);
        assert!(brzda_beh(&mut b, 80.0, true, 1063, 1900).is_empty());
        // 1. zásah (61 s) je už mimo okna (1901 − 61 > 1800)
        assert_eq!(brzda_beh(&mut b, 92.0, true, 1901, 1962), vec![(1962, ZasahHorucavy::Pauza)]);
        assert_eq!(b.zasahov_v_okne(1962.0), 2);
    }

    /// **H357:** ≥ 100 °C počas filmu dve čítania po sebe → stop hneď; jedno čítanie (chyba snímača) nie; bez filmu nie.
    #[test]
    fn h357_nad_100_stop_hned() {
        let mut b = BrzdaHorucavy::default();
        assert_eq!(b.krok(Some(100.5), true, 0.0), ZasahHorucavy::Nic);
        assert_eq!(b.krok(Some(85.0), true, 1.0), ZasahHorucavy::Nic);
        assert_eq!(b.krok(Some(100.0), false, 2.0), ZasahHorucavy::Nic);
        assert_eq!(b.krok(Some(100.0), false, 3.0), ZasahHorucavy::Nic);
        assert_eq!(b.krok(Some(100.0), true, 4.0), ZasahHorucavy::Nic);
        assert_eq!(b.krok(Some(101.0), true, 5.0), ZasahHorucavy::Stop(DovodStopu::Nad100));
        assert!(b.chladi(5.0 + BRZDA_CHLADENIE_S - 0.5));
        assert_eq!(b.krok(None, false, 5.0 + BRZDA_CHLADENIE_S), ZasahHorucavy::KoniecChladenia);
    }

    /// **H357:** ≥ 105 °C dve čítania po sebe (aj bez filmu, aj počas chladenia) → riadené vypnutie raz.
    #[test]
    fn h357_vypnutie_105() {
        let mut b = BrzdaHorucavy::default();
        assert_eq!(b.krok(Some(105.0), false, 0.0), ZasahHorucavy::Nic);
        assert_eq!(b.krok(Some(104.9), false, 1.0), ZasahHorucavy::Nic);
        assert_eq!(b.krok(Some(105.0), false, 2.0), ZasahHorucavy::Nic);
        assert_eq!(b.krok(Some(106.0), false, 3.0), ZasahHorucavy::Vypnut);
        assert_ne!(b.krok(Some(106.0), false, 4.0), ZasahHorucavy::Vypnut, "len raz");
        let mut c = BrzdaHorucavy::default();
        assert_eq!(c.krok(Some(101.0), true, 0.0), ZasahHorucavy::Nic);
        assert_eq!(c.krok(Some(101.0), true, 1.0), ZasahHorucavy::Stop(DovodStopu::Nad100));
        assert_eq!(c.krok(Some(105.0), false, 2.0), ZasahHorucavy::Nic);
        assert_eq!(c.krok(Some(105.0), false, 3.0), ZasahHorucavy::Vypnut, "aj počas chladenia");
    }

    /// **H357:** kritické body zón jadra zo sysfs (typ `critical`).
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h357_kriticke_body() {
        let k = std::env::temp_dir().join(format!("h357-zony-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&k);
        for (z, typ, body) in [
            (
                "thermal_zone0",
                "cpu-thermal",
                [("passive", "85000"), ("hot", "95000"), ("critical", "110000")],
            ),
            (
                "thermal_zone1",
                "ddr-thermal",
                [("passive", "85000"), ("critical", "110000"), ("hot", "100000")],
            ),
        ] {
            let d = k.join(z);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("type"), format!("{typ}\n")).unwrap();
            for (i, (t, c)) in body.iter().enumerate() {
                std::fs::write(d.join(format!("trip_point_{i}_type")), format!("{t}\n")).unwrap();
                std::fs::write(d.join(format!("trip_point_{i}_temp")), format!("{c}\n")).unwrap();
            }
        }
        assert_eq!(
            kriticke_body(&k),
            vec![("cpu-thermal".to_string(), 110.0), ("ddr-thermal".to_string(), 110.0)]
        );
        assert!(kriticke_body(&k.join("nie")).is_empty());
        let _ = std::fs::remove_dir_all(&k);
    }

    /// Fyzikálny model dosky: doska (veľká tepelná kapacita) a čip nad ňou (snímač je v čipe).
    /// Doska: dT/dt = (P − (T − T_okolia)/R) / C. Čip je o príkon procesora × R_čipu teplejší než doska
    /// a nasleduje ho s oneskorením niekoľkých sekúnd – pri náraze práce teplota v čipe vyskočí hneď.
    struct Doska {
        t: f64,
        cip: f64,
        okolie: f64,
        r: f64,
        c: f64,
        r_cipu: f64,
        nezatazena_w: f64,
        procesor_max_w: f64,
    }

    impl Doska {
        /// RPi 3 B+ s chladičom alebo voľne na stole: v nečinnosti okolo 45 °C pri 25 °C v miestnosti,
        /// pri plnej práci bez obmedzenia by vystúpila na ~80 °C (tam firmvér začína škrtiť). Pôvodná
        /// kalibrácia – čip bez vlastného ohrevu nad doskou.
        fn rpi3(okolie: f64) -> Doska {
            Doska {
                t: okolie,
                cip: okolie,
                okolie,
                r: 18.0,
                c: 8.0,
                r_cipu: 0.0,
                nezatazena_w: 1.2,
                procesor_max_w: 1.8,
            }
        }

        /// RPi 3 B+ v plastovej krabičke bez chladiča – zmerané 21. 11. 2026 (R102, SKLENÍK 0dd8e61):
        /// v nečinnosti 40,8 °C po 2:16, 47,2 °C po 6:01, 55,3 °C po 16:15 a 59,6 °C po 33:03 min.
        /// Preložená krivka: ustálená teplota 60,5 °C, časová konštanta 610 s; izba okolo 22 °C.
        fn rpi3_plast(okolie: f64) -> Doska {
            let r = 20.0;
            Doska {
                t: 36.1,
                cip: 36.1,
                okolie,
                r,
                c: 610.0 / r,
                r_cipu: 3.0,
                nezatazena_w: (60.5 - 22.0) / r,
                procesor_max_w: 1.8,
            }
        }

        /// Krok simulácie; `zataz` 0..1 = podiel času, keď majú povolené jadrá prácu.
        fn krok(&mut self, u: &Uroven, zataz: f64, dt: f64) {
            let procesor = self.procesor_max_w * u.prikon * zataz;
            let p = self.nezatazena_w + procesor;
            self.t += (p - (self.t - self.okolie) / self.r) / self.c * dt;
            // čip dobieha dosku s časovou konštantou 3 s
            self.cip += (self.t + procesor * self.r_cipu - self.cip) * (dt / 3.0).min(1.0);
        }
    }

    fn simuluj_dosku(mut d: Doska, zataz: impl Fn(f64) -> f64, sekund: u32) -> (f64, f64, Regulator, u32) {
        let mut r = Regulator::novy(
            urovne(&[600_000, 1_400_000], 4),
            Profil::pre_model("Raspberry Pi 3 Model B Plus"),
        );
        let (mut maximum, mut zmeny, mut posledny) = (d.cip, 0u32, r.index());
        let mut prace = 0.0;
        for s in 0..sekund {
            let z = zataz(s as f64);
            let u = r.krok_s_vytazenim(d.cip, 1.0, Some(z));
            if r.index() != posledny && s > sekund / 2 {
                zmeny += 1;
            }
            posledny = r.index();
            prace += u.vykon * z;
            d.krok(&u, z, 1.0);
            maximum = maximum.max(d.cip);
        }
        (maximum, prace / sekund as f64, r, zmeny)
    }

    fn simuluj(okolie: f64, zataz: impl Fn(f64) -> f64, sekund: u32) -> (f64, f64, Regulator, u32) {
        simuluj_dosku(Doska::rpi3(okolie), zataz, sekund)
    }

    #[test]
    fn r248_naplno_pocas_skusok() {
        let mut r = Regulator::novy(urovne(&[1_000_000, 1_908_000], 4), Profil { ciel: 60.0, strop: 70.0 });
        r.nastav_parkovanie(true);
        // nečinnosť 30 s → zaparkované
        for _ in 0..30 {
            r.krok_s_vytazenim(35.0, 1.0, Some(0.01));
        }
        assert!(r.zaparkovane());
        r.nastav_naplno(true);
        assert!(!r.zaparkovane());
        assert_eq!(r.index(), r.pocet_urovni() - 1, "hneď naplno");
        // aj pri nečinnosti medzi behmi sa nezaparkuje
        for _ in 0..30 {
            r.krok_s_vytazenim(36.0, 1.0, Some(0.01));
        }
        assert_eq!(r.index(), r.pocet_urovni() - 1);
        // teplo nad cieľom – bežná regulácia (zníži)
        for _ in 0..10 {
            r.krok_s_vytazenim(63.0, 2.0, Some(1.0));
        }
        assert!(r.index() < r.pocet_urovni() - 1);
        r.nastav_naplno(false);
    }

    #[test]
    fn h86_nudza_pod_stropom() {
        let mut r = Regulator::novy(urovne(&[1_000_000, 1_908_000], 4), Profil { ciel: 55.0, strop: 65.0 });
        assert!(r.nudza(), "teplota ešte neznáma");
        r.krok_s_vytazenim(58.0, 1.0, Some(0.1));
        assert!(!r.nudza());
        r.krok_s_vytazenim(58.0, 1.0, Some(0.1));
        assert!(!r.nudza(), "nad cieľom, ale ďaleko od stropu");
        // rýchly rast 58 → 60 °C (predpoveď o 30 s nad 62 °C) ešte nie je núdza – regulátor sám znižuje po krokoch
        r.krok_s_vytazenim(60.0, 1.0, Some(0.1));
        assert!(!r.nudza());
        // bezpečný režim bez snímača (KLÍČ: krok so stropom + 5 °C)
        r.krok(70.0, 1.0);
        assert!(r.nudza());
        let mut r = Regulator::novy(urovne(&[1_000_000, 1_908_000], 4), Profil { ciel: 55.0, strop: 65.0 });
        r.krok_s_vytazenim(62.0, 1.0, Some(0.1));
        assert!(r.nudza(), "strop − 3 °C");
    }

    #[test]
    fn urovne_su_paretova_hranica() {
        let u = urovne(&[600_000, 1_400_000], 4);
        assert!(u.windows(2).all(|w| w[0].prikon < w[1].prikon && w[0].vykon < w[1].vykon), "{u:?}");
        assert_eq!(u.last().map(|x| (x.jadra, x.takt_khz)), Some((4, 1_400_000)));
        assert_eq!(u[0].jadra, 1);
        assert!(urovne(&[], 4).len() == 4, "bez riadenia taktu zostanú len jadrá");
    }

    #[test]
    fn plna_praca_pri_25_stupnoch_drzi_ciel_a_nikdy_neprekroci_strop() {
        let (maximum, vykon, r, zmeny) = simuluj(25.0, |_| 1.0, 3 * 3600);
        eprintln!("plná práca, 25 °C: maximum {maximum:.1} °C, výkon {vykon:.2}, zmeny {zmeny}");
        assert!(maximum < r.profil().strop, "maximum {maximum:.1} °C");
        assert!(maximum < r.profil().ciel + 3.0, "teplota má zostať pri cieli, maximum {maximum:.1} °C");
        assert!(vykon > 0.35, "pri cieli 60 °C má zostať rozumný výkon, je {vykon:.2}");
        assert!(zmeny <= 120, "regulátor kmitá: {zmeny} zmien za 1,5 h");
    }

    #[test]
    fn horuca_miestnost_40_stupnov_strop_neprekroci() {
        let (maximum, vykon, r, _) = simuluj(40.0, |_| 1.0, 3 * 3600);
        eprintln!("plná práca, 40 °C: maximum {maximum:.1} °C, výkon {vykon:.2}");
        assert!(maximum < r.profil().strop, "maximum {maximum:.1} °C");
    }

    #[test]
    fn narazova_praca_vyuzije_plny_vykon_kym_je_chladno() {
        // 20 s práca, 40 s ticho – typická interaktívna práca (úprava, náhľad, export malého súboru)
        let (maximum, vykon, r, _) = simuluj(25.0, |s| if s % 60.0 < 20.0 { 1.0 } else { 0.0 }, 3600);
        eprintln!("nárazová práca, 25 °C: maximum {maximum:.1} °C, výkon {vykon:.2} z 0,33");
        assert!(maximum < r.profil().ciel + 1.0, "maximum {maximum:.1} °C");
        assert!(vykon > 0.25, "nárazová práca má dostať takmer plný výkon, priemer {vykon:.2} z 0,33");
    }

    /// Strážca s modelom okolia (R123, R125): 40 min nečinnosti po studenom štarte (model sa naučí τ
    /// a vlastný ohrev), potom práca. Vráti (maximum, priemerný výkon a priemerná teplota pri práci, stav
    /// okolia).
    fn s_okolim(
        doska: fn(f64) -> Doska,
        okolie: impl Fn(f64) -> f64,
        zataz: impl Fn(f64) -> f64,
        sekund: u32,
        predpoved: bool,
    ) -> (f64, f64, f64, orchidea_teplo::okolie::StavOkolia) {
        let mut d = doska(okolie(0.0));
        (d.t, d.cip) = (okolie(0.0), okolie(0.0));
        let mut r = Regulator::novy(
            urovne(&[600_000, 1_400_000], 4),
            Profil::pre_model("Raspberry Pi 3 Model B Plus"),
        );
        let mut o = orchidea_teplo::okolie::Okolie::nove();
        let (mut maximum, mut prace, mut pracovnych, mut sucet_t) = (0.0f64, 0.0, 0u32, 0.0);
        for s in 0..sekund {
            let sf = s as f64;
            let z = if sf < 2400.0 { 0.01 } else { zataz(sf) };
            // snímač s rozlíšením 0,5 °C
            let t = (d.cip * 2.0).round() / 2.0;
            o.krok(sf + 2.0, t, Some(z));
            if predpoved {
                r.nastav_predpoved(o.stav().ustalena);
            }
            let u = r.krok_s_vytazenim(t, 1.0, Some(z));
            d.okolie = okolie(sf);
            d.krok(&u, z, 1.0);
            if sf >= 2400.0 {
                maximum = maximum.max(d.cip);
                prace += u.vykon * z;
                pracovnych += 1;
                sucet_t += d.cip;
            }
        }
        let n = pracovnych.max(1) as f64;
        (maximum, prace / n, sucet_t / n, o.stav())
    }

    #[test]
    fn predpoved_z_modelu_okolia_znizi_prekmit_a_drzi_vykon() {
        // R125: po 40 min nečinnosti 2 h plnej práce pri 22 °C – doska s chladičom aj plastová krabička
        // (v plaste je už nečinnosť nad cieľom – fyzika, nie softvér; predpoveď tam nesmie nič pokaziť)
        for (meno, doska) in [("chladič", Doska::rpi3 as fn(f64) -> Doska), ("plast", Doska::rpi3_plast)] {
            let (max_bez, vykon_bez, t_bez, _) = s_okolim(doska, |_| 22.0, |_| 1.0, 2400 + 7200, false);
            let (max_s, vykon_s, t_s, stav) = s_okolim(doska, |_| 22.0, |_| 1.0, 2400 + 7200, true);
            eprintln!(
                "{meno}: bez predpovede max {max_bez:.1} °C, priemer {t_bez:.1} °C, výkon {vykon_bez:.2}; s predpoveďou max {max_s:.1} °C, priemer {t_s:.1} °C, výkon {vykon_s:.2}; τ {:?}, vlastný ohrev {:?}",
                stav.tau_s, stav.samohrev
            );
            // chlad je dominanta: s predpoveďou je doska pri práci chladnejšia (ak je čo chladiť)
            assert!(t_s <= t_bez + 0.05, "{meno}: priemer {t_s:.1} °C oproti {t_bez:.1} °C");
            if meno == "chladič" {
                assert!(t_s < t_bez - 1.0, "{meno}: predpoveď má dosku pri práci ochladiť");
            }
            let p = Profil::pre_model("Raspberry Pi 3 Model B Plus");
            assert!(stav.tau_s.is_some(), "{meno}: model sa naučil τ: {stav:?}");
            assert!(max_s <= max_bez + 0.05, "{meno}: predpoveď nesmie zvýšiť maximum");
            assert!(max_s < p.strop, "{meno}: maximum {max_s:.1} °C");
            assert!(vykon_s > 0.8 * vykon_bez, "{meno}: výkon {vykon_s:.2} oproti {vykon_bez:.2}");
        }
    }

    #[test]
    fn radiator_pri_praci_strop_neprekroci() {
        // pri práci sa vedľa zapne radiátor: okolie 22 → 40 °C za 20 minút
        let okolie = |s: f64| 22.0 + ((s - 3000.0) / 1200.0).clamp(0.0, 1.0) * 18.0;
        let (maximum, vykon, _, stav) = s_okolim(Doska::rpi3, okolie, |_| 1.0, 2400 + 3 * 3600, true);
        let p = Profil::pre_model("Raspberry Pi 3 Model B Plus");
        eprintln!("radiátor pri práci: maximum {maximum:.1} °C, výkon {vykon:.2}, {stav:?}");
        // pri 40 °C je už nečinnosť nad cieľom (40 + 22 °C vlastného ohrevu) – strážca drží strop s rezervou
        assert!(maximum < p.strop - NUDZA_POD_STROPOM, "maximum {maximum:.1} °C");
        assert!(vykon > 0.1, "výkon {vykon:.2}");
    }

    #[test]
    fn uspora_v_necinnosti_pri_horucom_okoli() {
        // R126: v nečinnosti úsporná úroveň, pri práci znova vyššia
        let mut r = Regulator::novy(
            urovne(&[600_000, 1_400_000], 4),
            Profil::pre_model("Raspberry Pi 3 Model B Plus"),
        );
        r.nastav_usporu(true);
        for _ in 0..120 {
            r.krok_s_vytazenim(45.0, 1.0, Some(0.02));
        }
        assert!(r.uroven().prikon <= 0.5, "{:?}", r.uroven());
        for _ in 0..120 {
            r.krok_s_vytazenim(45.0, 1.0, Some(0.9));
        }
        assert!(r.uroven().prikon > 0.5, "pri práci a chlade sa výkon vráti: {:?}", r.uroven());
        r.nastav_usporu(false);
        for _ in 0..120 {
            r.krok_s_vytazenim(45.0, 1.0, Some(0.02));
        }
        assert_eq!(r.index(), r.pocet_urovni() - 1, "bez úspory nečinnosť výkon neberie (R110)");
    }

    #[test]
    fn necinnost_je_chladna() {
        let (maximum, _, _, _) = simuluj(25.0, |_| 0.0, 3600);
        eprintln!("nečinnosť, 25 °C: maximum {maximum:.1} °C");
        assert!(maximum < 48.0, "v nečinnosti {maximum:.1} °C");
    }

    #[test]
    fn ventilator_setri_energiu_a_necvaka() {
        let p = Profil::pre_model("Raspberry Pi 5 Model B");
        assert_eq!(stupen_ventilatora(50.0, p, 4, 0), 0, "v pokoji vypnutý");
        assert_eq!(stupen_ventilatora(61.0, p, 4, 0), 1);
        assert_eq!(stupen_ventilatora(70.0, p, 4, 1), 4, "5 °C pod stropom naplno");
        // zapol sa pri 61 °C, pri 59 °C ešte beží, pod 56 °C sa vypne
        assert_eq!(stupen_ventilatora(59.0, p, 4, 1), 1);
        assert_eq!(stupen_ventilatora(55.5, p, 4, 1), 0);
        assert_eq!(stupen_ventilatora(80.0, p, 0, 0), 0, "bez ventilátora nič");
    }

    #[test]
    fn model_plastovej_krabicky_sedi_s_meranim() {
        // R102: model musí zopakovať skutočné meranie RPi 3 B+ v nečinnosti (±1,5 °C)
        let mut d = Doska::rpi3_plast(22.0);
        let u = urovne(&[600_000, 1_400_000], 4)[0];
        let mut namerane = vec![(136, 40.8), (361, 47.2), (975, 55.3), (1983, 59.6)].into_iter().peekable();
        for s in 0..=1983 {
            if let Some(&(cas, t)) = namerane.peek()
                && cas == s
            {
                assert!((d.cip - t).abs() < 1.5, "po {s} s model {:.1} °C, namerané {t} °C", d.cip);
                namerane.next();
            }
            d.krok(&u, 0.0, 1.0);
        }
        assert!(namerane.next().is_none());
    }

    #[test]
    fn necinnost_v_plaste_neberie_vykon() {
        // R110: RPi 3 v plaste sa sám od seba ustáli nad cieľom 60 °C – znižovanie by nič neochladilo,
        // preto má strážca v nečinnosti nechať plný výkon pre prácu, ktorá príde
        let (maximum, _, r, _) = simuluj_dosku(Doska::rpi3_plast(22.0), |_| 0.01, 2 * 3600);
        eprintln!(
            "nečinnosť v plaste: maximum {maximum:.1} °C, úroveň {}/{}",
            r.index() + 1,
            r.pocet_urovni()
        );
        assert_eq!(r.index(), r.pocet_urovni() - 1, "v nečinnosti plný výkon");
        assert!(maximum < r.profil().strop);
    }

    #[test]
    fn plna_praca_v_plaste_pri_22_stupnoch_nikdy_neprekroci_strop() {
        let (maximum, vykon, r, zmeny) = simuluj_dosku(Doska::rpi3_plast(22.0), |_| 1.0, 3 * 3600);
        eprintln!("plná práca v plaste, 22 °C: maximum {maximum:.1} °C, výkon {vykon:.2}, zmeny {zmeny}");
        assert!(maximum < r.profil().strop, "maximum {maximum:.1} °C");
        assert!(zmeny <= 200, "regulátor kmitá: {zmeny} zmien");
    }

    #[test]
    fn plast_v_teplej_miestnosti_je_za_hranicou_softveru() {
        // Pri 30 °C v miestnosti má RPi 3 v plaste už v nečinnosti ~68 °C (zmerané 38,5 °C nad izbou) –
        // strážca dá najnižší výkon, viac softvér nezmôže; treba chladič alebo kovovú/vetranú krabičku.
        // Poistka firmvéru (temp_limit=75) zostáva nad tým.
        let (maximum, vykon, r, _) = simuluj_dosku(Doska::rpi3_plast(30.0), |_| 1.0, 3 * 3600);
        eprintln!("plná práca v plaste, 30 °C: maximum {maximum:.1} °C, výkon {vykon:.2}");
        assert_eq!(r.index(), 0, "najnižší výkon");
        assert!(maximum < r.profil().strop + 3.0, "maximum {maximum:.1} °C");
    }

    #[test]
    fn narazova_praca_v_plaste_dostane_vykon_a_strop_neprekroci() {
        // 20 s práca, 40 s ticho; po skončení práce sa výkon vráti (R110)
        let (maximum, vykon, r, _) =
            simuluj_dosku(Doska::rpi3_plast(22.0), |s| if s % 60.0 < 20.0 { 1.0 } else { 0.01 }, 2 * 3600);
        eprintln!("nárazová práca v plaste: maximum {maximum:.1} °C, výkon {vykon:.2} z 0,33");
        assert!(maximum < r.profil().strop - NUDZA_POD_STROPOM, "maximum {maximum:.1} °C");
        assert!(vykon > 0.05, "priemer {vykon:.2}");
    }

    #[test]
    fn bez_vytazenia_sa_strazca_sprava_opatrne() {
        // neznáme vyťaženie = ako pri práci: nad cieľom znižuje
        let mut r = Regulator::novy(urovne(&[600_000, 1_400_000], 4), Profil::pre_model("Raspberry Pi 3"));
        let zaciatok = r.index();
        for _ in 0..10 {
            r.krok(62.0, 1.0);
        }
        assert!(r.index() < zaciatok);
        let mut n = Regulator::novy(urovne(&[600_000, 1_400_000], 4), Profil::pre_model("Raspberry Pi 3"));
        for _ in 0..10 {
            n.krok_s_vytazenim(62.0, 1.0, Some(0.01));
        }
        assert!(n.index() >= zaciatok, "v nečinnosti pri 62 °C bez zníženia");
    }

    #[test]
    fn profily_modelov() {
        assert_eq!(Profil::pre_model("Raspberry Pi 3 Model B Plus Rev 1.3").strop, 70.0);
        assert_eq!(Profil::pre_model("Raspberry Pi 5 Model B Rev 1.0").strop, 75.0);
        assert_eq!(Profil::pre_model("niečo iné").strop, 70.0);
        // H347: S905X3 (X96 Max Plus, Odroid C4) – cieľ 60 °C, strop 72 °C (núdza 69 °C)
        let c4 = Profil::pre_model("Hardkernel ODROID-C4");
        assert_eq!((c4.ciel, c4.strop), (60.0, 72.0));
        let x96 = Profil::pre_model("Amediatech X96 Max Plus");
        assert_eq!((x96.ciel, x96.strop), (60.0, 72.0));
        assert_eq!(x96.strop - NUDZA_POD_STROPOM, 69.0);
        let tanix = Profil::pre_model("Tanix TX68");
        assert_eq!((tanix.ciel, tanix.strop), (55.0, 65.0));
    }

    #[test]
    fn parkovanie_jadier_v_pokoji_a_hned_spat_pri_praci() {
        let mut r =
            Regulator::novy(urovne(&[100_000, 1_000_000, 1_908_000], 4), Profil { ciel: 55.0, strop: 65.0 });
        r.nastav_parkovanie(true);
        let horna = r.pocet_urovni() - 1;
        r.index = horna;
        // 19 s pokoja – ešte nie
        for _ in 0..19 {
            r.krok_s_vytazenim(45.0, 1.0, Some(0.02));
        }
        assert_eq!(r.index(), horna);
        r.krok_s_vytazenim(45.0, 1.0, Some(0.02));
        assert_eq!(r.index(), 0, "zaparkované");
        assert!(r.zaparkovane());
        assert_eq!(r.uroven().jadra, 1);
        // dlhý pokoj – ostáva zaparkované (nezvyšuje sa)
        for _ in 0..100 {
            r.krok_s_vytazenim(44.0, 4.0, Some(0.01));
        }
        assert_eq!(r.index(), 0);
        // práca – hneď späť na pôvodnú úroveň
        r.krok_s_vytazenim(45.0, 1.0, Some(0.9));
        assert_eq!(r.index(), horna);
        assert!(!r.zaparkovane());
        // pri strope sa parkovanie zruší a ide sa na najnižšiu úroveň
        for _ in 0..25 {
            r.krok_s_vytazenim(45.0, 1.0, Some(0.0));
        }
        assert!(r.zaparkovane());
        r.krok_s_vytazenim(63.0, 1.0, Some(0.0));
        assert!(!r.zaparkovane());
        // vypnutie parkovania vráti úroveň
        let mut r2 = Regulator::novy(urovne(&[100_000, 1_908_000], 4), Profil { ciel: 55.0, strop: 65.0 });
        r2.nastav_parkovanie(true);
        let p = r2.index();
        for _ in 0..21 {
            r2.krok_s_vytazenim(40.0, 1.0, Some(0.0));
        }
        assert_eq!(r2.index(), 0);
        r2.nastav_parkovanie(false);
        // vráti sa na úroveň pred zaparkovaním (v pokoji ju strážca medzitým zvyšoval)
        assert!(r2.index() >= p && r2.index() > 0);
    }
}

/// H86: skúšky chladného prehrávania nad simulovanými riadkami prehrávača a vzorovými súbormi sysfs.
#[cfg(test)]
mod skusky_prehravania {
    use super::*;

    /// Takty S905X3 (X96 Max Plus, Odroid C4) – `scaling_available_frequencies`.
    const S905X3: [u32; 12] = [
        100_000, 250_000, 500_000, 667_000, 1_000_000, 1_200_000, 1_398_000, 1_512_000, 1_608_000, 1_704_000,
        1_800_000, 1_908_000,
    ];
    /// Profil 02 X96 v čase meraní (8.–17. 12., pred H347 – teraz `Profil::pre_model` 60/72 °C); skúška overuje
    /// logiku pri týchto číslach.
    const X96: Profil = Profil { ciel: 55.0, strop: 65.0 };

    fn x96() -> ChladnePrehravanie {
        ChladnePrehravanie::nove(&S905X3, 4, true).expect("takt sa dá znížiť")
    }

    fn plna() -> Uroven {
        *urovne(&S905X3, 4).last().unwrap()
    }

    /// Riadok `FILM_TEPLO cast=usek` v tvare H81 (`meranie_filmu`) s predponou Domova.
    fn teplo(posunov: u64, vynechanych: u64, bez_snimky: u64, kolo_ms: u64, cpu: u64, hlavne: u64) -> String {
        format!(
            "TV (A8): TV FILM_TEPLO cast=usek cas_s=30 teplota=57.0-58.5 takt_mhz=667/900/1200 strop_mhz=1200/1908 \
             jadier=2/4 strazca=ano cpu_pct={cpu} hlavne_pct={hlavne} system_pct=12 cpu_ms=3000/600 demux_ms=200 \
             demux_najviac_ms=3 bez_udajov=0 dekod_zvuku_ms=900 zmiesanie_ms=40 blokov_zvuku=900 kol=4000 \
             praca_ms=2500 kolo_najviac_ms={kolo_ms} osd_ms=0 osd_najviac_ms=0 posunov={posunov} dekodovanych=719 \
             zobrazenych=719 vynechanych={vynechanych} bez_snimky={bez_snimky} zahodenych=0 zahodenych_posun=0 \
             zahodenych_plna=0 zahodenych_dvojitych=0 zahodenych_neznamych=0 zahodenych_brana=0 chladne=1/3"
        )
    }

    const FILM_HW: &str = "TV (A8): TV FILM verzia=1 subor=s3 kontajner=mkv tok=H264 video=1920x1080 fps=23.976 \
        dekoder=meson-vdec rezim=1920x1080@23.976 ciel=0,0,1920x1080 monotonne=ano zvuk=ac3";

    #[test]
    fn stupne_z_dostupnych_taktov() {
        // ~60 % z 1908 MHz = 1145 MHz → najbližší nižší takt čipu 1200 MHz (zadanie: ~1,2 GHz pri S905X3)
        assert_eq!(stupne_prehravania(&S905X3), Some((vec![667_000, 1_200_000, 1_512_000], 1)));
        // RPi 3 B+: len 600 a 1400 MHz → jediný stupeň 600 MHz
        assert_eq!(stupne_prehravania(&[600_000, 1_400_000]), Some((vec![600_000], 0)));
        // RPi 4 (600–1500 MHz po 100)
        let rpi4: Vec<u32> = (6..=15).map(|x| x * 100_000).collect();
        assert_eq!(stupne_prehravania(&rpi4), Some((vec![600_000, 900_000, 1_200_000], 1)));
        // takt sa nedá znížiť
        assert_eq!(stupne_prehravania(&[1_500_000]), None);
        assert_eq!(stupne_prehravania(&[]), None);
        assert!(ChladnePrehravanie::nove(&[0, 1_200_000], 4, true).is_none());
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn takty_zo_vzorovych_suborov_sysfs() {
        let k = std::env::temp_dir().join(format!("h86-politika-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&k);
        std::fs::create_dir_all(&k).unwrap();
        // bez súborov – takt sa nedá riadiť
        assert!(takty_politiky(&k).is_empty());
        // len najnižší a najvyšší takt (cpufreq bez tabuľky)
        std::fs::write(k.join("cpuinfo_min_freq"), "100000\n").unwrap();
        std::fs::write(k.join("cpuinfo_max_freq"), "1908000\n").unwrap();
        assert_eq!(takty_politiky(&k), vec![100_000, 1_908_000]);
        // tabuľka X96 (medzera na konci riadku ako v jadre)
        std::fs::write(
            k.join("scaling_available_frequencies"),
            "100000 250000 500000 667000 1000000 1200000 1398000 1512000 1608000 1704000 1800000 1908000 \n",
        )
        .unwrap();
        let t = takty_politiky(&k);
        assert_eq!(t, S905X3.to_vec());
        let c = ChladnePrehravanie::nove(&t, 4, true).unwrap();
        assert_eq!(c.stupne(), (&[667_000, 1_200_000, 1_512_000][..], 1, 2));
        let _ = std::fs::remove_dir_all(&k);
    }

    #[test]
    fn hw_dekoder_zacne_chladne_prehravanie_a_obmedzi_regulator() {
        let mut c = x96();
        let t0 = Instant::now();
        assert!(!c.aktivne());
        assert_eq!(c.obmedz(plna(), false), plna(), "bez filmu bez obmedzenia");
        let r = c.riadok(FILM_HW, Some(50.0), X96, t0).expect("riadok denníka");
        assert_eq!(
            r,
            "strážca: chladné prehrávanie – strop 1200 MHz, jadrá 2 (začiatok filmu, meson-vdec, úroveň 1/3)"
        );
        assert_eq!(c.stav_pre_prehravac().as_deref(), Some("1/3"));
        let u = c.obmedz(plna(), false);
        assert_eq!((u.jadra, u.takt_khz), (2, 1_200_000));
        assert!(u.prikon < 0.3 && u.vykon < plna().vykon);
        // regulátor nižšie (nad cieľom pri vyťažení nad 15 %) – dno chladného prehrávania drží stupeň filmu
        let nizka = Uroven { jadra: 1, takt_khz: 500_000, prikon: 0.05, vykon: 0.07 };
        let u = c.obmedz(nizka, false);
        assert_eq!((u.jadra, u.takt_khz), (2, 1_200_000));
        // núdza pod stropom – bezpečnosť má prednosť, len zníženie
        assert_eq!(c.obmedz(nizka, true), nizka);
        let u = c.obmedz(plna(), true);
        assert_eq!((u.jadra, u.takt_khz), (2, 1_200_000));
        // Raspberry Pi 3: jadrá sa vypnúť nedajú (R194) – len takt
        let mut rpi3 = ChladnePrehravanie::nove(&[600_000, 1_400_000], 4, false).unwrap();
        rpi3.zacni("bcm2835-codec", Some(25.0), t0);
        let u = rpi3.obmedz(*urovne(&[600_000, 1_400_000], 4).last().unwrap(), false);
        assert_eq!((u.jadra, u.takt_khz), (4, 600_000));
    }

    #[test]
    fn regulator_nad_cielom_film_nezadusi_nudza_ma_prednost() {
        // X96 pri 58 °C (nad cieľom 55 °C), vyťaženie pri 1200 MHz a 2 jadrách 30 % (nad prahom nečinnosti 15 %):
        // regulátor sám znižuje každé 2 s až po najnižšiu úroveň – film drží dno chladného prehrávania
        let mut r = Regulator::novy(urovne(&S905X3, 4), X96);
        let mut c = x96();
        let t0 = Instant::now();
        c.riadok(FILM_HW, Some(50.0), X96, t0);
        let mut vystup = plna();
        for _ in 0..120 {
            let u = r.krok_s_vytazenim(58.0, 1.0, Some(0.3));
            vystup = c.obmedz(u, r.nudza());
        }
        assert_eq!(r.index(), 0, "regulátor sám na najnižšej úrovni");
        assert_eq!((vystup.jadra, vystup.takt_khz), (2, 1_200_000), "film na stupni chladného prehrávania");
        // núdza pod stropom (62 °C) – najnižšia úroveň regulátora
        let u = r.krok_s_vytazenim(62.0, 1.0, Some(0.3));
        assert!(r.nudza());
        assert_eq!(c.obmedz(u, r.nudza()), r.uroven());
        // koniec filmu – regulátor sám
        c.riadok("TV (A8): TV FILM_VYSLEDOK cas_s=125.0 stav=ok", Some(62.0), X96, t0);
        let u = r.krok_s_vytazenim(58.0, 1.0, Some(0.3));
        assert_eq!(c.obmedz(u, r.nudza()), u);
    }

    #[test]
    fn softverovy_dekoder_bez_zmeny() {
        let mut c = x96();
        let t0 = Instant::now();
        let sw = FILM_HW.replace("dekoder=meson-vdec", "dekoder=sw-hevc vlakien=4");
        let r = c.riadok(&sw, Some(60.0), X96, t0).unwrap();
        assert!(r.contains("nepoužije") && r.contains("sw-hevc"), "{r}");
        assert!(!c.aktivne());
        assert_eq!(c.obmedz(plna(), false), plna());
        // úseky ani koniec nič nemenia
        assert_eq!(c.riadok(&teplo(0, 50, 0, 90, 99, 95), Some(60.0), X96, t0), None);
        assert_eq!(c.riadok("TV (A8): TV FILM_VYSLEDOK cas_s=30.0 stav=ok", Some(60.0), X96, t0), None);
        // softvérový dekodér počas chladného prehrávania (ďalšia stanica) → normál
        c.riadok(FILM_HW, Some(56.0), X96, t0);
        let r = c.riadok(&sw, Some(56.0), X96, t0).unwrap();
        assert!(r.contains("strop 1908 MHz, jadrá 4") && r.contains("sw-hevc"), "{r}");
        assert_eq!(c.obmedz(plna(), false), plna());
        // zvuk bez videa – nič
        let radio = FILM_HW.replace("dekoder=meson-vdec", "dekoder=-");
        assert_eq!(c.riadok(&radio, Some(56.0), X96, t0), None);
        assert!(!c.aktivne());
    }

    #[test]
    fn zhorsenie_o_stupen_vyssie_najviac_normal() {
        let mut c = x96();
        let t0 = Instant::now();
        c.riadok(FILM_HW, Some(50.0), X96, t0);
        // prvý úsek (rozbeh) sa na zhoršenie nehodnotí
        assert_eq!(c.riadok(&teplo(0, 12, 0, 8, 25, 18), Some(50.0), X96, t0), None);
        assert_eq!(c.uroven(), Some(1));
        // vynechané snímky v úseku bez posunu → 1512 MHz
        let r = c.riadok(&teplo(0, 12, 0, 8, 25, 18), Some(58.0), X96, t0).unwrap();
        assert!(
            r.starts_with(
                "strážca: chladné prehrávanie – strop 1512 MHz, jadrá 2 (zhoršenie: vynechaných 12"
            ),
            "{r}"
        );
        assert_eq!(c.uroven(), Some(2));
        // procesor blízko stropu (hlavné vlákno) → normál
        let r = c.riadok(&teplo(0, 0, 0, 8, 90, 75), Some(58.0), X96, t0).unwrap();
        assert!(r.contains("strop 1908 MHz, jadrá 4") && r.contains("procesor 90/75 %"), "{r}");
        assert_eq!(c.uroven(), Some(c.normal()));
        assert_eq!(c.obmedz(plna(), false), plna(), "normál = bez stropu");
        // pri normáli regulátor voľne medzi najvyšším chladným stupňom (dno) a plným výkonom
        let stredna = Uroven { jadra: 4, takt_khz: 1_608_000, prikon: 0.8, vykon: 0.84 };
        assert_eq!(c.obmedz(stredna, false), stredna);
        let u = c.obmedz(Uroven { jadra: 1, takt_khz: 100_000, prikon: 0.01, vykon: 0.01 }, false);
        assert_eq!((u.jadra, u.takt_khz), (2, 1_512_000));
        // ďalšie zhoršenie – vyššie už nie je
        assert_eq!(c.riadok(&teplo(0, 30, 0, 8, 90, 75), Some(58.0), X96, t0), None);
        // pokoj a teplo pri normáli: hlavné vlákno 60 % × 1908/1512 = 76 % – odhad zníženie nedovolí
        assert_eq!(c.riadok(&teplo(0, 0, 0, 8, 70, 60), Some(60.0), X96, t0), None);
        assert_eq!(c.uroven(), Some(c.normal()));
        // keby procesor zľahčil (iná scéna), späť na 1512 MHz – nižšie nie: tam chýbali snímky (dno)
        assert!(c.riadok(&teplo(0, 0, 0, 8, 20, 15), Some(60.0), X96, t0).is_some());
        assert_eq!(c.uroven(), Some(2));
        assert_eq!(c.riadok(&teplo(0, 0, 0, 8, 20, 15), Some(60.0), X96, t0), None);
        assert_eq!(c.uroven(), Some(2));
    }

    #[test]
    fn najdlhsie_kolo_a_bez_snimky_nad_zakladom() {
        let mut c = x96();
        let t0 = Instant::now();
        c.riadok(FILM_HW, Some(50.0), X96, t0);
        // prvý úsek (rozbeh): dlhé kolo sa nehodnotí; bez snímky 360 (50 Hz pri 25 snímkach/s) = základ
        assert_eq!(c.riadok(&teplo(0, 0, 360, 120, 20, 15), Some(50.0), X96, t0), None);
        assert_eq!(c.uroven(), Some(1));
        // to isté bez snímky – nie zhoršenie
        assert_eq!(c.riadok(&teplo(0, 0, 362, 10, 20, 15), Some(50.0), X96, t0), None);
        // kolo 55 ms > snímka 41,7 ms (23,976 snímok/s) → vyššie
        let r = c.riadok(&teplo(0, 0, 361, 55, 20, 15), Some(50.0), X96, t0).unwrap();
        assert!(r.contains("najdlhšie kolo 55 ms > snímka 42 ms"), "{r}");
        assert_eq!(c.uroven(), Some(2));
        // obnovenia bez snímky nad základom bez vynechanej snímky (pauza v časti úseku) – nie zhoršenie (H133)
        assert_eq!(c.riadok(&teplo(0, 0, 420, 10, 20, 15), Some(50.0), X96, t0), None);
        assert_eq!(c.uroven(), Some(2));
        // obnovenia bez snímky nad základom a aspoň jedna vynechaná → normál
        let r = c.riadok(&teplo(0, 1, 420, 10, 20, 15), Some(50.0), X96, t0).unwrap();
        assert!(r.contains("bez snímky 420 (základ 360)"), "{r}");
        assert_eq!(c.uroven(), Some(3));
    }

    #[test]
    fn dlhe_kolo_bez_chybajucich_snimok_dno_nezdvihne() {
        let mut c = x96();
        let t0 = Instant::now();
        c.riadok(FILM_HW, Some(50.0), X96, t0);
        c.riadok(&teplo(0, 0, 0, 8, 20, 15), Some(50.0), X96, t0);
        // jedno dlhé kolo (OSD po klávese) → vyššie
        assert!(c.riadok(&teplo(0, 0, 0, 60, 22, 16), Some(56.0), X96, t0).is_some());
        assert_eq!(c.uroven(), Some(2));
        // pokoj a teplo – späť (snímky nechýbali, odhad vydrží: kolo 8 ms × 1,26)
        let r = c.riadok(&teplo(0, 0, 0, 8, 20, 15), Some(56.0), X96, t0).unwrap();
        assert!(r.contains("strop 1200 MHz") && r.contains("pokoj"), "{r}");
        assert_eq!(c.uroven(), Some(1));
        // procesor blízko stropu → vyššie; v pokoji odhad (60 % × 1512/1200 = 76 %) zníženie nedovolí
        assert!(c.riadok(&teplo(0, 0, 0, 8, 80, 72), Some(56.0), X96, t0).is_some());
        assert_eq!(c.uroven(), Some(2));
        assert_eq!(c.riadok(&teplo(0, 0, 0, 8, 70, 60), Some(58.0), X96, t0), None);
        assert_eq!(c.uroven(), Some(2));
    }

    #[test]
    fn posun_v_useku_sa_nehodnoti() {
        let mut c = x96();
        let t0 = Instant::now();
        c.riadok(FILM_HW, Some(50.0), X96, t0);
        // pretáčanie: vynechané aj dlhé kolá – nie zhoršenie, ani pokoj
        assert_eq!(c.riadok(&teplo(2, 40, 500, 300, 60, 50), Some(58.0), X96, t0), None);
        assert_eq!(c.uroven(), Some(1));
    }

    #[test]
    fn pokoj_a_teplo_o_stupen_nizsie_pokoj_a_chlad_bez_zmeny() {
        let mut c = x96();
        let t0 = Instant::now();
        c.riadok(FILM_HW, Some(50.0), X96, t0);
        // pokoj, 51 °C (pod cieľom − 3 °C) – bez zmeny
        assert_eq!(c.riadok(&teplo(0, 0, 0, 8, 20, 15), Some(51.0), X96, t0), None);
        assert_eq!(c.uroven(), Some(1));
        // pokoj, 53 °C → 667 MHz (odhad: hlavné 15 % × 1,8 = 27 % – vydrží)
        let r = c.riadok(&teplo(0, 0, 0, 8, 20, 15), Some(53.0), X96, t0).unwrap();
        assert_eq!(
            r,
            "strážca: chladné prehrávanie – strop 667 MHz, jadrá 1 (pokoj, 53.0 °C nad cieľom − 3 °C, úroveň 0/3)"
        );
        assert_eq!(c.stav_pre_prehravac().as_deref(), Some("0/3"));
        // na dne ostáva
        assert_eq!(c.riadok(&teplo(0, 0, 0, 8, 20, 15), Some(58.0), X96, t0), None);
        assert_eq!(c.uroven(), Some(0));
        let u = c.obmedz(plna(), false);
        assert_eq!((u.jadra, u.takt_khz), (1, 667_000), "H133: na dne 1 jadro");
    }

    #[test]
    fn pokoj_ale_po_znizeni_by_procesor_nestacil() {
        let mut c = x96();
        let t0 = Instant::now();
        c.riadok(FILM_HW, Some(50.0), X96, t0);
        // hlavné vlákno 45 % pri 1200 MHz → pri 667 MHz ~81 % (nad 70 %) – nezníži, hoci je teplo
        assert_eq!(c.riadok(&teplo(0, 0, 0, 8, 60, 45), Some(60.0), X96, t0), None);
        assert_eq!(c.uroven(), Some(1));
        // najdlhšie kolo 30 ms × 1,8 = 54 ms > snímka 41,7 ms – tiež nie
        assert_eq!(c.riadok(&teplo(0, 0, 0, 30, 20, 15), Some(60.0), X96, t0), None);
        assert_eq!(c.uroven(), Some(1));
    }

    #[test]
    fn zhorsenie_na_dne_zdvihne_dno_bez_kmitania() {
        let mut c = x96();
        let t0 = Instant::now();
        c.riadok(FILM_HW, Some(50.0), X96, t0);
        c.riadok(&teplo(0, 0, 0, 8, 20, 15), Some(58.0), X96, t0);
        assert_eq!(c.uroven(), Some(0));
        // na 667 MHz sa zhoršilo → 1200 MHz a dno 1
        assert!(c.riadok(&teplo(0, 9, 0, 8, 30, 25), Some(58.0), X96, t0).is_some());
        assert_eq!(c.uroven(), Some(1));
        // pokoj a teplo – späť na 667 MHz už nie (v tomto filme)
        for _ in 0..5 {
            assert_eq!(c.riadok(&teplo(0, 0, 0, 8, 20, 15), Some(60.0), X96, t0), None);
        }
        assert_eq!(c.uroven(), Some(1));
        // ďalší film začína odznova (H141: po konci prehrávania u hostiteľa – v tom istom prehrávaní by rovnaký druh
        // naučené ponechal, skúška h141_*)
        c.riadok("TV (A8): TV FILM_VYSLEDOK cas_s=600.0 stav=ok", Some(58.0), X96, t0);
        assert_eq!(c.poistka(false, t0), None);
        c.riadok(FILM_HW, Some(58.0), X96, t0);
        c.riadok(&teplo(0, 0, 0, 8, 20, 15), Some(58.0), X96, t0);
        assert_eq!(c.uroven(), Some(0));
    }

    #[test]
    fn koniec_filmu_chyba_a_poistka_normal() {
        let t0 = Instant::now();
        // koniec filmu
        let mut c = x96();
        c.riadok(FILM_HW, Some(56.0), X96, t0);
        let r = c.riadok("TV (A8): TV FILM_VYSLEDOK cas_s=1800.0 stav=ok", Some(56.0), X96, t0).unwrap();
        assert_eq!(r, "strážca: chladné prehrávanie – strop 1908 MHz, jadrá 4 (koniec filmu – normál)");
        assert!(!c.aktivne() && c.stav_pre_prehravac().is_none());
        assert_eq!(c.obmedz(plna(), false), plna());
        // chyba prehrávača (skúška A6)
        c.riadok(&FILM_HW.replace("TV (A8): TV ", "film (A6): "), Some(56.0), X96, t0);
        assert!(c.aktivne());
        let r =
            c.riadok("film (A6): FILM_CHYBA dekodér: Invalid argument (os error 22)", None, X96, t0).unwrap();
        assert!(r.contains("chyba prehrávača"), "{r}");
        assert_eq!(c.obmedz(plna(), false), plna());
        // hostiteľ už neprehráva (Domov `PREHRAVANIE 0`, pád Domova)
        c.riadok(FILM_HW, Some(56.0), X96, t0);
        assert_eq!(c.poistka(true, t0 + Duration::from_secs(10)), None);
        let r = c.poistka(false, t0 + Duration::from_secs(11)).unwrap();
        assert!(r.contains("prehrávanie skončilo"), "{r}");
        assert_eq!(c.obmedz(plna(), false), plna());
        // prehrávač mlčí (zaseknutý, pád bez konca hostiteľa): úsek každých 30 s drží režim, ticho 75 s → normál
        c.riadok(FILM_HW, Some(56.0), X96, t0);
        c.usek(
            &UsekFilmu::z_riadku(&teplo(0, 0, 0, 8, 20, 15)).unwrap(),
            Some(54.0),
            X96,
            t0 + Duration::from_secs(30),
        );
        assert_eq!(c.poistka(true, t0 + Duration::from_secs(100)), None);
        let r = c.poistka(true, t0 + Duration::from_secs(106)).unwrap();
        assert!(r.contains("prehrávač mlčí 76 s"), "{r}");
        assert!(!c.aktivne());
        // bez filmu poistka nič nehlási
        assert_eq!(c.poistka(false, t0), None);
    }

    #[test]
    fn rozbor_useku_z_riadku() {
        let u = UsekFilmu::z_riadku(&teplo(1, 2, 3, 44, 55, 33)).unwrap();
        assert_eq!(
            u,
            UsekFilmu {
                cas_s: 30.0,
                posunov: 1,
                zobrazenych: 719,
                vynechanych: 2,
                bez_snimky: 3,
                kolo_najviac_ms: Some(44),
                cpu_pct: Some(55.0),
                hlavne_pct: Some(33.0),
                bez_obrazu: false,
                osd_najviac_ms: Some(0),
                takt_najviac_mhz: Some(1200),
                bez_udajov: 0,
                pauza: false,
            }
        );
        // celok filmu nie; pomlčky (bez /proc) = nevedno
        assert!(UsekFilmu::z_riadku(&teplo(0, 0, 0, 1, 1, 1).replace("cast=usek", "cast=celok")).is_none());
        let p = UsekFilmu::z_riadku("FILM_TEPLO cast=usek cas_s=30 cpu_pct=- hlavne_pct=- kolo_najviac_ms=0")
            .unwrap();
        assert_eq!((p.cpu_pct, p.hlavne_pct, p.kolo_najviac_ms), (None, None, Some(0)));
    }

    /// H171: úsek s kolom OSD `osd` ms (titulky, správa o zvuku), `vyn` vynechanými snímkami, procesorom `cpu` %
    /// a najvyšším zmeraným taktom `takt` MHz (tvar 02 X96 9. 12., film 7).
    fn teplo_osd(vyn: u64, osd: u64, cpu: u64, takt: u64) -> String {
        format!(
            "TV (A8): TV FILM_TEPLO cast=usek cas_s=30 teplota=69.1-69.5 takt_mhz=1000/1000/{takt} \
             strop_mhz=1000/1908 jadier=1/4 strazca=ano cpu_pct={cpu} hlavne_pct={} system_pct=8 cpu_ms=1460/160 \
             demux_ms=3 demux_najviac_ms=0 bez_udajov=0 dekod_zvuku_ms=1058 zmiesanie_ms=155 blokov_zvuku=939 \
             kol=1235 praca_ms=1968 kolo_najviac_ms={} osd_ms={} osd_najviac_ms={osd} posunov=0 dekodovanych=722 \
             zobrazenych={} vynechanych={vyn} bez_snimky=0 pauza=nie zahodenych=0 chladne=0/3",
            cpu.min(5),
            osd + 4,
            osd * 5,
            722 - vyn
        )
    }

    /// **H171 (skúška 9. 12., 02 X96 [F]):** (a) vynechané snímky pri dlhom kole OSD (film 7 s titulkami: kolo OSD
    /// 60–76 ms pri 24 snímkach/s, procesor 5 %) úroveň nezvyšujú – predtým 1000 → 1200 → 1500 → 1908 MHz/4 jadrá
    /// a vynechaných ostalo rovnako; (b) zvýšenie pre vynechané snímky bez OSD (film 1: 5, 5 vynechaných pri 1000
    /// aj 1200 MHz) sa po 2 úsekoch bez účinku vráti a v tomto filme sa pre vynechané snímky už nezvýši; vyťaženie
    /// procesora zvyšuje ďalej; (c) zvýšenie, ktoré pomohlo, ostáva.
    #[test]
    fn h171_osd_a_overenie_zvysenia() {
        // (a) film 7: teplá krabička – dno; rozbeh a ďalšie úseky s dlhým kolom OSD
        let mut c = x96();
        let t0 = Instant::now();
        c.riadok(FILM_HW, Some(68.9), X96, t0);
        assert_eq!(c.uroven(), Some(0));
        for (vyn, osd) in [(6, 67), (5, 60), (8, 63), (9, 64), (13, 76)] {
            let r = c.riadok(&teplo_osd(vyn, osd, 5, 1000), Some(66.0), X96, t0);
            assert!(r.as_ref().is_none_or(|r| !r.contains("zhoršenie")), "{r:?}");
            assert_eq!(c.uroven(), Some(0), "OSD {osd} ms, vynechaných {vyn}");
        }
        assert_eq!(c.film.as_ref().map(|f| (f.osd_vynechanych, f.rozhodnutie)), Some((5, "osd")));
        // ten istý film bez OSD a s vynechanými snímkami – zvýšenie áno (snímky chýbajú inak)
        let r = c.riadok(&teplo_osd(5, 0, 5, 1000), Some(52.0), X96, t0).unwrap();
        assert!(r.contains("zhoršenie: vynechaných 5"), "{r}");

        // (b) film 1: chladná krabička – začiatok na stupni 1 (1200 MHz)
        let mut c = x96();
        c.riadok(FILM_HW, Some(50.0), X96, t0);
        assert_eq!(c.uroven(), Some(1));
        assert_eq!(c.riadok(&teplo_osd(0, 0, 5, 1200), Some(50.0), X96, t0), None, "rozbeh");
        let r = c.riadok(&teplo_osd(5, 0, 5, 1200), Some(50.0), X96, t0).unwrap();
        assert!(r.contains("strop 1512 MHz") && r.contains("zhoršenie: vynechaných 5"), "{r}");
        assert_eq!(c.uroven(), Some(2));
        // overenie: prvý úsek po zvýšení – ešte nič, ani ďalšie zvýšenie
        assert_eq!(c.riadok(&teplo_osd(5, 0, 5, 1500), Some(50.0), X96, t0), None);
        assert_eq!(c.uroven(), Some(2));
        let r = c.riadok(&teplo_osd(4, 0, 5, 1500), Some(50.0), X96, t0).unwrap();
        assert!(
            r.starts_with(
                "strážca: chladné prehrávanie – strop 1200 MHz, jadrá 2 (zvýšenie nepomohlo – vynechaných pred 5, \
                 po 9 za 2 úseky, takt najviac 1500 MHz (strop pred 1200 MHz) – späť na úroveň 1/3"
            ),
            "{r}"
        );
        assert_eq!(c.uroven(), Some(1));
        // vynechané snímky už úroveň nezvýšia (nad stropom účinku)
        for _ in 0..3 {
            assert_eq!(c.riadok(&teplo_osd(6, 0, 5, 1200), Some(50.0), X96, t0), None);
            assert_eq!(c.uroven(), Some(1));
        }
        assert_eq!(c.film.as_ref().map(|f| (f.strop_ucinku, f.rozhodnutie)), Some((Some(1), "bez_ucinku")));
        // vyťažený procesor zvyšuje ďalej
        let r = c.riadok(&teplo(0, 0, 0, 8, 90, 75), Some(50.0), X96, t0).unwrap();
        assert!(r.contains("procesor 90/75 %"), "{r}");
        assert_eq!(c.uroven(), Some(2));

        // (c) zvýšenie pomohlo (5 → 0, 1) – ostáva; ďalšie vynechané snímky zvýšia znova
        let mut c = x96();
        c.riadok(FILM_HW, Some(50.0), X96, t0);
        c.riadok(&teplo_osd(0, 0, 5, 1200), Some(50.0), X96, t0);
        assert!(c.riadok(&teplo_osd(5, 0, 5, 1200), Some(50.0), X96, t0).is_some());
        assert_eq!(c.riadok(&teplo_osd(0, 0, 5, 1500), Some(50.0), X96, t0), None);
        assert_eq!(c.riadok(&teplo_osd(1, 0, 5, 1500), Some(50.0), X96, t0), None);
        assert_eq!(c.uroven(), Some(2));
        assert!(c.film.as_ref().is_some_and(|f| f.skuska.is_none() && f.strop_ucinku.is_none()));
        let r = c.riadok(&teplo_osd(7, 0, 5, 1500), Some(50.0), X96, t0).unwrap();
        assert!(r.contains("strop 1908 MHz") && r.contains("zhoršenie: vynechaných 7"), "{r}");
    }

    /// **H176 D3:** prah overenia podľa taktu – vynechaných ubudlo o 40 % (5 → 3, 3): procesor vyšší strop použil
    /// (1500 MHz > 1200) → zvýšenie ostáva; nepoužil (1200 MHz) → späť. Zvýšenie pre „bez snímky“ pomohlo, keď ubudli
    /// obnovenia bez snímky nad základom, aj keď 1 vynechaná snímka ostala.
    #[test]
    fn h176_overenie_podla_taktu_a_bez_snimky() {
        let t0 = Instant::now();
        for (takt_po, ostava) in [(1500, true), (1200, false)] {
            let mut c = x96();
            c.riadok(FILM_HW, Some(50.0), X96, t0);
            c.riadok(&teplo_osd(0, 0, 5, 1200), Some(50.0), X96, t0);
            assert!(c.riadok(&teplo_osd(5, 0, 5, 1200), Some(50.0), X96, t0).is_some());
            assert_eq!(c.uroven(), Some(2));
            c.riadok(&teplo_osd(3, 0, 5, takt_po), Some(50.0), X96, t0);
            let r = c.riadok(&teplo_osd(3, 0, 5, takt_po), Some(50.0), X96, t0);
            // ostáva (a vynechaných je stále nad prahom → o stupeň vyššie), alebo späť na 1
            assert_eq!(c.uroven() == Some(1), !ostava, "takt po {takt_po}: {r:?}");
            assert_eq!(r.is_some_and(|r| r.contains("zvýšenie nepomohlo")), !ostava);
        }
        // „bez snímky“: základ 360 (rozbeh), potom 1 vynechaná a 500 bez snímky → zvýšenie; po ňom 1 vynechaná, 360
        let mut c = x96();
        c.riadok(FILM_HW, Some(50.0), X96, t0);
        c.riadok(&teplo(0, 0, 360, 8, 20, 15), Some(50.0), X96, t0);
        c.riadok(&teplo(0, 0, 360, 8, 20, 15), Some(50.0), X96, t0);
        let r = c.riadok(&teplo(0, 1, 500, 8, 20, 15), Some(50.0), X96, t0).unwrap();
        assert!(r.contains("bez snímky 500"), "{r}");
        assert_eq!(c.uroven(), Some(2));
        assert!(c.riadok(&teplo(0, 1, 360, 8, 20, 15), Some(50.0), X96, t0).is_none());
        assert!(c.riadok(&teplo(0, 1, 360, 8, 20, 15), Some(50.0), X96, t0).is_none());
        assert_eq!(c.uroven(), Some(2), "obnovenia bez snímky ubudli – zvýšenie pomohlo");
        assert!(c.film.as_ref().is_some_and(|f| f.skuska.is_none() && f.strop_ucinku.is_none()));
    }

    /// H133: riadok `FILM_TEPLO cast=usek` 02 X96 8. 12. (tvar H81, hodnoty zo skutočného úseku) – pauza, rozbeh,
    /// hladovanie siete a OSD.
    #[allow(clippy::too_many_arguments)]
    fn teplo_02(
        dekodovanych: u64,
        zobrazenych: u64,
        vynechanych: u64,
        bez_snimky: u64,
        bez_udajov: u64,
        kolo_ms: u64,
        osd_ms: u64,
        cpu: u64,
    ) -> String {
        format!(
            "TV (A8): TV FILM_TEPLO cast=usek cas_s=30 teplota=65.7-66.1 takt_mhz=1000/1000/1000 strop_mhz=1000/1908 \
             jadier=1/4 strazca=ano cpu_pct={cpu} hlavne_pct={cpu} system_pct=14 cpu_ms=4010/110 demux_ms=2 \
             demux_najviac_ms=0 bez_udajov={bez_udajov} dekod_zvuku_ms=300 zmiesanie_ms=40 blokov_zvuku=900 kol=1500 \
             praca_ms=700 kolo_najviac_ms={kolo_ms} osd_ms=0 osd_najviac_ms={osd_ms} posunov=0 \
             dekodovanych={dekodovanych} zobrazenych={zobrazenych} vynechanych={vynechanych} bez_snimky={bez_snimky} \
             zahodenych=0 zahodenych_posun=0 zahodenych_plna=0 zahodenych_dvojitych=0 zahodenych_neznamych=0 \
             zahodenych_brana=0 chladne=1/3"
        )
    }

    #[test]
    fn pauza_nie_je_zhorsenie_02_x96_8_12() {
        // 02 X96 8. 12. 20:39:31 pauza → 20:39:38 „zhoršenie: bez snímky 997 (základ 780)“, 20:40:08 a 20:40:46
        // „bez snímky 1501“ → strop až 1908 MHz a 4 jadrá; vyššie len pre núdzu pod stropom nešiel
        let mut c = x96();
        let t0 = Instant::now();
        c.riadok(FILM_HW, Some(50.0), X96, t0);
        assert_eq!(c.riadok(&teplo_02(720, 720, 0, 780, 0, 14, 0, 14), Some(50.0), X96, t0), None);
        assert_eq!(c.riadok(&teplo_02(750, 750, 0, 780, 0, 14, 0, 14), Some(50.0), X96, t0), None);
        // pauza v časti úseku: menej snímok, viac obnovení bez snímky, žiadna vynechaná – nie zhoršenie
        assert_eq!(c.riadok(&teplo_02(500, 502, 0, 997, 0, 20, 0, 16), Some(50.0), X96, t0), None);
        // celý úsek v pauze
        assert_eq!(c.riadok(&teplo_02(0, 0, 0, 1501, 0, 0, 0, 0), Some(50.0), X96, t0), None);
        assert_eq!(c.riadok(&teplo_02(0, 0, 0, 1500, 0, 0, 0, 0), Some(50.0), X96, t0), None);
        assert_eq!(c.uroven(), Some(1), "pauza strop nezdvihne");
        // pauza nezníži základ obnovení bez snímky (ani ho nezvýši)
        assert_eq!(c.riadok(&teplo_02(750, 750, 1, 780, 0, 14, 0, 14), Some(50.0), X96, t0), None);
        let r = c.riadok(&teplo_02(750, 700, 2, 900, 0, 14, 0, 14), Some(50.0), X96, t0).unwrap();
        assert!(r.contains("bez snímky 900 (základ 780)"), "{r}");
    }

    #[test]
    fn rozbeh_a_hladovanie_siete_strop_nezdvihnu() {
        let mut c = x96();
        let t0 = Instant::now();
        c.riadok(FILM_HW, Some(50.0), X96, t0);
        // 20:24:22 prvý úsek: vynechaných 7, bez dát 14 – rozbeh
        assert_eq!(c.riadok(&teplo_02(711, 704, 7, 800, 14, 30, 0, 38), Some(50.0), X96, t0), None);
        // 20:27:53: vynechaných 9, bez dát 32 – hladovanie siete
        assert_eq!(c.riadok(&teplo_02(530, 517, 9, 900, 32, 30, 0, 40), Some(50.0), X96, t0), None);
        assert_eq!(c.uroven(), Some(1));
        // 20:28:53: vynechaných 20 bez hladovania – zhoršenie (snímky chýbali, dno sa zdvihne)
        let r = c.riadok(&teplo_02(560, 547, 20, 900, 0, 30, 0, 35), Some(50.0), X96, t0).unwrap();
        assert!(r.contains("vynechaných 20"), "{r}");
        assert_eq!(c.uroven(), Some(2));
    }

    #[test]
    fn dlhe_kolo_od_osd_sa_odpocita() {
        let mut c = x96();
        let t0 = Instant::now();
        c.riadok(FILM_HW, Some(50.0), X96, t0);
        c.riadok(&teplo_02(750, 750, 0, 750, 0, 14, 0, 14), Some(50.0), X96, t0);
        // 20:30:56: najdlhšie kolo 102 ms, z toho OSD 100 ms (kláves) – slučka sama 2 ms
        assert_eq!(c.riadok(&teplo_02(750, 750, 0, 750, 0, 102, 100, 14), Some(50.0), X96, t0), None);
        assert_eq!(c.uroven(), Some(1));
        // slučka bez OSD 48 ms > 40 ms – zhoršenie
        let r = c.riadok(&teplo_02(750, 750, 0, 750, 0, 48, 0, 14), Some(50.0), X96, t0).unwrap();
        assert!(r.contains("najdlhšie kolo 48 ms > snímka 42 ms"), "{r}");
    }

    #[test]
    fn tepla_krabicka_zacina_na_dne_rozbeh_na_dvoch_jadrach() {
        let mut c = x96();
        let t0 = Instant::now();
        // 02 X96 8. 12. 20:23:52: Domov 56 °C (cieľ 55, cieľ − 3 = 52) → hneď dno; H139 (D1): rozbeh s 2 jadrami
        let r = c.riadok(FILM_HW, Some(56.0), X96, t0).unwrap();
        assert_eq!(
            r,
            "strážca: chladné prehrávanie – strop 667 MHz, jadrá 2 (začiatok filmu, meson-vdec, úroveň 0/3, \
             teplá krabička 56.0 °C, na dne 1 jadro až po úseku bez vynechaných snímok)"
        );
        let u = c.obmedz(plna(), false);
        assert_eq!((u.jadra, u.takt_khz), (2, 667_000));
        assert_eq!(c.jadier_dno(), 1);
        // úsek bez vynechaných snímok, procesor 14 % – až teraz 1 jadro
        let r = c.riadok(&teplo_02(750, 750, 0, 780, 0, 14, 0, 14), Some(56.5), X96, t0).unwrap();
        assert_eq!(
            r,
            "strážca: chladné prehrávanie – strop 667 MHz, jadrá 1 (úsek na dne bez vynechaných snímok, procesor 14 % \
             – na dne 1 jadro)"
        );
        let u = c.obmedz(plna(), false);
        assert_eq!((u.jadra, u.takt_khz), (1, 667_000));
        // pôvodná politika H86: ~60 % a 2 jadrá
        let mut p = ChladnePrehravanie::s_volbami(
            &S905X3,
            4,
            true,
            VolbyChladu { teply_start: false, jadro_na_dne: false, predpoved: false },
        )
        .unwrap();
        let r = p.riadok(FILM_HW, Some(56.0), X96, t0).unwrap();
        assert!(r.contains("strop 1200 MHz, jadrá 2") && r.contains("úroveň 1/3"), "{r}");
        // doska, kde sa jadrá vypnúť nedajú (RPi 3): na dne všetky jadrá
        let rpi3 = ChladnePrehravanie::nove(&[600_000, 1_400_000], 4, false).unwrap();
        assert_eq!(rpi3.jadier_dno(), 4);
    }

    /// Ustálenie dosky podľa RC modelu: T(t) = T∞ + (T₀ − T∞)·e^(−t/τ).
    fn rc(t0: f64, t_inf: f64, tau: f64, s: f64) -> f64 {
        t_inf + (t0 - t_inf) * (-s / tau).exp()
    }

    #[test]
    fn predpoved_podla_sklonu_krivky_rc_model() {
        let mut v = VyhladTeploty::default();
        let z = Instant::now();
        // film od 56 °C, ustáli sa pri 72 °C, τ 840 s (02 X96 8. 12.); vzorky každú sekundu, šum snímača ±0,2 °C
        for s in 0..=300u64 {
            let sum = if s % 3 == 0 { 0.2 } else { -0.1 };
            v.vzorka(z + Duration::from_secs(s), rc(56.0, 72.0, 840.0, s as f64) + sum);
            if s < 90 {
                assert!(v.predpoved(840.0, 600.0).is_none(), "prvých 90 s bez predpovede");
            }
        }
        let p = v.predpoved(840.0, 600.0).unwrap();
        let skutocna = rc(56.0, 72.0, 840.0, 900.0);
        assert!((p.ustalena - 72.0).abs() < 2.0, "{p:?}");
        assert!((p.o_horizont - skutocna).abs() < 1.0, "{p:?} vs {skutocna}");
        assert!(p.sklon > 0.0 && p.o_horizont > p.teplota);
        // chladnutie: predpoveď pod terajšou teplotou
        let mut v = VyhladTeploty::default();
        for s in 0..=200u64 {
            v.vzorka(z + Duration::from_secs(s), rc(68.0, 58.0, 840.0, s as f64));
        }
        let p = v.predpoved(840.0, 600.0).unwrap();
        assert!(p.sklon < 0.0 && p.o_horizont < p.teplota, "{p:?}");
    }

    #[test]
    fn predpoved_nad_stropom_rovno_na_dno_a_dlhe_kolo_nezvysi() {
        let mut c = x96();
        let t0 = Instant::now();
        // chladný štart (50 °C) – ~60 % taktu
        c.riadok(FILM_HW, Some(50.0), X96, t0);
        assert_eq!(c.uroven(), Some(1));
        // teplota rastie ~4 °C za minútu, ešte pod cieľom − 3 °C (τ 600 s pre dosku bez merania)
        let mut posledna = 50.0;
        for s in 0..=150u64 {
            posledna = rc(40.0, 90.0, 600.0, s as f64);
            c.teplota(posledna, t0 + Duration::from_secs(s));
        }
        let p = c.predpoved().expect("predpoveď po 90 s");
        assert!(p.o_horizont > X96.strop - REZERVA_PREDPOVEDE_C, "{p:?}");
        // pokoj pod cieľom − 3 °C, ale predpoveď nad stropom − 1 °C → rovno dno
        assert!(posledna < X96.ciel - 3.0);
        let r = c
            .usek(
                &UsekFilmu::z_riadku(&teplo(0, 0, 0, 8, 20, 15)).unwrap(),
                Some(posledna),
                X96,
                t0 + Duration::from_secs(150),
            )
            .unwrap();
        assert!(r.contains("strop 667 MHz, jadrá 1 (predpoveď") && r.contains("úroveň 0/3"), "{r}");
        // v horúcave dlhé kolo ani vyťaženie nezvýšia
        let u = UsekFilmu::z_riadku(&teplo(0, 0, 0, 60, 90, 75)).unwrap();
        assert_eq!(c.usek(&u, Some(posledna), X96, t0 + Duration::from_secs(151)), None);
        assert_eq!(c.uroven(), Some(0));
        // chýbajúce snímky áno – film musí ísť plynulo
        let u = UsekFilmu::z_riadku(&teplo(0, 9, 0, 8, 30, 25)).unwrap();
        assert!(c.usek(&u, Some(posledna), X96, t0 + Duration::from_secs(152)).is_some());
        assert_eq!(c.uroven(), Some(1));
        // bez predpovede (pôvodná politika) by pri 51 °C ostal na 1200 MHz
        let mut p = ChladnePrehravanie::s_volbami(
            &S905X3,
            4,
            true,
            VolbyChladu { teply_start: false, jadro_na_dne: false, predpoved: false },
        )
        .unwrap();
        p.riadok(FILM_HW, Some(50.0), X96, t0);
        for s in 0..=150u64 {
            p.teplota(rc(40.0, 90.0, 600.0, s as f64), t0 + Duration::from_secs(s));
        }
        let u = UsekFilmu::z_riadku(&teplo(0, 0, 0, 8, 20, 15)).unwrap();
        assert_eq!(p.usek(&u, Some(posledna), X96, t0 + Duration::from_secs(150)), None);
        assert_eq!(p.uroven(), Some(1));
    }

    #[test]
    fn riadok_film_chlad_raz_za_minutu() {
        let mut c = x96();
        let t0 = Instant::now();
        let u = Uroven { jadra: 1, takt_khz: 1_000_000, prikon: 0.1, vykon: 0.1 };
        let mut merane = 0;
        // bez filmu nič
        assert_eq!(c.riadok_stavu(t0, Some(60.0), &u, (0, 23), false, || None), None);
        c.riadok(FILM_HW, Some(56.0), X96, t0);
        assert_eq!(
            c.riadok_stavu(t0 + Duration::from_secs(30), Some(60.0), &u, (0, 23), false, || None),
            None
        );
        for s in 0..=120u64 {
            c.teplota(rc(56.0, 72.0, 840.0, s as f64), t0 + Duration::from_secs(s));
        }
        let r = c
            .riadok_stavu(t0 + Duration::from_secs(120), Some(60.3), &u, (0, 23), true, || {
                merane += 1;
                Some("cpu:1000,vdec:667".into())
            })
            .unwrap();
        assert!(r.starts_with("FILM_CHLAD teplota=60.3 sklon=+"), "{r}");
        assert!(
            r.contains(" tau_s=600 uroven=0/3 dno=0 strop_mhz=1000 jadra=1 regulator=0/23 nudza=ano rozhodnutie=zaciatok_teply dno_jadier=2 rozbeh_vyn=0 hladovanie_vyn=0 osd_vyn=0 strop_ucinku=- zvuk_sw=nie merane_mhz=cpu:1000,vdec:667"),
            "{r}"
        );
        assert_eq!(merane, 1);
        // o 30 s znova nie (merač sa nevolá)
        assert_eq!(
            c.riadok_stavu(t0 + Duration::from_secs(150), Some(60.5), &u, (0, 23), true, || {
                merane += 1;
                None
            }),
            None
        );
        assert_eq!(merane, 1);
        // TV krabička: τ 840 s, zmeraná τ mimo 5–60 min sa neberie
        c.nastav_tau(TAU_TV_KRABICKY_S, Some(90.0));
        let r = c.riadok_stavu(t0 + Duration::from_secs(181), None, &u, (0, 23), false, || None).unwrap();
        assert!(r.starts_with("FILM_CHLAD teplota=- ") && r.contains(" tau_s=840 "), "{r}");
        c.nastav_tau(TAU_TV_KRABICKY_S, Some(1200.0));
        let r = c.riadok_stavu(t0 + Duration::from_secs(242), None, &u, (0, 23), false, || None).unwrap();
        assert!(r.contains(" tau_s=1200 "), "{r}");
    }
}

/// H133: **simulácia 2 h filmu na 02 X96 Max Plus** – dvojuzlový tepelný model krabičky zmeraný z denníka 8. 12. a
/// skutočný regulátor s chladným prehrávaním (pôvodná politika H86 proti H133). Tabuľka: `cargo test -p sklenik-klic
/// simulacia_2h -- --nocapture`.
///
/// Model [F – preložený na 99 bodov `FILM_TEPLO` a `plagáty` 19:55–21:31, chyba RMS 1,3 °C]: izba 22 °C (predpoklad –
/// teplomer v ten deň nebol), Domov sa ustáli pri 57,5 °C (doska 35,5 °C nad izbou), film s hardvérovým dekodérom
/// pridá 15 °C (z toho rýchly uzol čipu ~1 °C, τ ~20 s), τ dosky 840 s; pauza hreje ako prehrávanie.
/// Procesor [H – odhad, nie zmerané]: dynamický príkon jadra 0,4 W pri 1908 MHz a plnej práci (∝ f·V²), únik 35 mW na
/// zapnuté jadro pri 60 °C (2× na 20 °C), film potrebuje 14 % jedného jadra pri 1000 MHz (`cpu_pct` 8. 12.).
#[cfg(test)]
mod simulacia_02 {
    use super::*;

    /// Takty 02 X96 (najnižší 1000 MHz – denník 8. 12.: takt nikdy pod 1000 MHz, dno chladného prehrávania 1000 MHz).
    const TAKTY_02: [u32; 8] =
        [1_000_000, 1_200_000, 1_404_000, 1_500_000, 1_608_000, 1_704_000, 1_800_000, 1_908_000];
    /// Profil 02 X96 v čase meraní (8.–17. 12., pred H347 – teraz `Profil::pre_model` 60/72 °C); skúška overuje
    /// logiku pri týchto číslach.
    const X96: Profil = Profil { ciel: 55.0, strop: 65.0 };
    const IZBA: f64 = 22.0;
    /// R dosky (K/W): Domov ~2,6 W [H] a 35,5 °C nad izbou [F] → 13,65 K/W; τ = R·C = 840 s.
    const R_DOSKY: f64 = 13.65;
    const TAU_DOSKY: f64 = 840.0;
    const R_CIPU: f64 = 1.0;
    const TAU_CIPU: f64 = 20.0;
    const P_DOMOV: f64 = 35.5 / R_DOSKY;
    /// práca filmu (jadro-sekundy za sekundu pri 1000 MHz)
    const PRACA_FILMU: f64 = 0.14;

    fn napatie(takt_khz: u32) -> f64 {
        0.8 + 0.2 * takt_khz as f64 / 1_908_000.0
    }

    /// Príkon procesora (W): zapnuté jadrá unikajú, práca filmu pri priemernom takte (schedutil pri malej práci drží
    /// najnižší takt, špičky do stropu – 8. 12. priemer ≈ najnižší + 30 % rozdielu do stropu).
    fn prikon_cpu(jadra: u32, strop_khz: u32, teplota: f64) -> (f64, f64) {
        let takt = 1_000_000.0 + 0.3 * (strop_khz.max(1_000_000) as f64 - 1_000_000.0);
        let v = napatie(takt as u32);
        let unik =
            jadra as f64 * 0.035 * (v / napatie(1_000_000)).powi(2) * 2f64.powf((teplota - 60.0) / 20.0);
        let vytazenie = PRACA_FILMU * 1_000_000.0 / takt;
        let dyn_ = 0.4 * (takt / 1_908_000.0) * v * v * vytazenie;
        (unik + dyn_, vytazenie)
    }

    /// Film navyše mimo procesora (dekodér, pamäť, rovina videa, sieť) – aby film pri 1 jadre a 1000 MHz pridal
    /// 15 °C nad Domov (8. 12.).
    fn p_filmu(nasobok: f64) -> f64 {
        let (cpu_dno, _) = prikon_cpu(1, 1_000_000, 68.0);
        (15.0 / (R_DOSKY + R_CIPU) - cpu_dno) * nasobok
    }

    #[derive(Debug, Default)]
    struct Vysledok {
        maximum: f64,
        nad_60_min: f64,
        nad_65_min: f64,
        takt_mhz_priemer: f64,
        jadier_priemer: f64,
        cpu_wh: f64,
        najviac_vytazenie_jadra: f64,
    }

    /// 2 h filmu od Domova ustáleného pri 57,5 °C; `volby` = politika, `teplo_filmu` = násobok tepla filmu mimo
    /// procesora (1 = 8. 12.).
    fn simuluj(volby: VolbyChladu, teplo_filmu: f64) -> Vysledok {
        simuluj_film(
            volby,
            teplo_filmu,
            "TV (A8): TV FILM verzia=1 subor=s3 kontajner=MP4 tok=H264 video=1920x800 fps=25.000 \
             dekoder=meson-vdec rezim=1920x1080@50.000",
        )
    }

    /// Ako [`simuluj`], s riadkom `FILM` (H276: `dekoder_zvuku=vlastny` – zvuk dekóduje procesor).
    fn simuluj_film(volby: VolbyChladu, teplo_filmu: f64, film_hw: &str) -> Vysledok {
        let mut regulator = Regulator::novy(urovne(&TAKTY_02, 4), X96);
        let mut c = ChladnePrehravanie::s_volbami(&TAKTY_02, 4, true, volby).unwrap();
        c.nastav_tau(TAU_TV_KRABICKY_S, None);
        let z = Instant::now();
        let mut doska = IZBA + 35.5;
        let mut nad_dosku = 0.0;
        let p_film = p_filmu(teplo_filmu);
        let mut v = Vysledok::default();
        let mut u_apl = regulator.uroven();
        let mut teplota = doska;
        let sekund = 2 * 3600;
        c.riadok(film_hw, Some(teplota), X96, z);
        for s in 0..sekund {
            let teraz = z + Duration::from_secs(s);
            let (p_cpu, vytazenie) = prikon_cpu(u_apl.jadra, u_apl.takt_khz, teplota);
            let vytazenie_jadier = vytazenie / u_apl.jadra as f64;
            v.najviac_vytazenie_jadra = v.najviac_vytazenie_jadra.max(vytazenie_jadier.min(1.0));
            let u = regulator.krok_s_vytazenim(teplota, 1.0, Some(vytazenie_jadier));
            c.teplota(teplota, teraz);
            u_apl = c.obmedz(u, regulator.nudza());
            if s > 0 && s % 30 == 0 {
                let pct = vytazenie * 100.0;
                let usek = UsekFilmu {
                    cas_s: 30.0,
                    posunov: 0,
                    zobrazenych: 750,
                    vynechanych: 0,
                    bez_snimky: 750,
                    kolo_najviac_ms: Some(14),
                    cpu_pct: Some(pct),
                    hlavne_pct: Some(pct),
                    bez_obrazu: false,
                    osd_najviac_ms: Some(0),
                    takt_najviac_mhz: None,
                    bez_udajov: 0,
                    pauza: false,
                };
                c.usek(&usek, Some(teplota), X96, teraz);
            }
            // dvojuzlový model: doska (pomaly), čip nad doskou (rýchlo)
            let p = P_DOMOV + p_film + p_cpu;
            doska += (IZBA + p * R_DOSKY - doska) / TAU_DOSKY;
            nad_dosku += ((p_film + p_cpu) * R_CIPU - nad_dosku) / TAU_CIPU;
            teplota = doska + nad_dosku;
            v.maximum = v.maximum.max(teplota);
            if teplota > 60.0 {
                v.nad_60_min += 1.0 / 60.0;
            }
            if teplota > 65.0 {
                v.nad_65_min += 1.0 / 60.0;
            }
            let takt = 1_000_000.0 + 0.3 * (u_apl.takt_khz.max(1_000_000) as f64 - 1_000_000.0);
            v.takt_mhz_priemer += takt / 1000.0 / sekund as f64;
            v.jadier_priemer += u_apl.jadra as f64 / sekund as f64;
            v.cpu_wh += p_cpu / 3600.0;
        }
        v
    }

    #[test]
    fn simulacia_2h_filmu_pred_po() {
        let povodna = VolbyChladu { teply_start: false, jadro_na_dne: false, predpoved: false };
        let pred = simuluj(povodna, 1.0);
        let po = simuluj(VolbyChladu::default(), 1.0);
        // potrebné zníženie tepla filmu mimo procesora, aby film ostal ≤ 64,5 °C (rezerva 0,5 °C pod stropom)
        let mut nasobok = 1.0;
        while nasobok > 0.0 && simuluj(VolbyChladu::default(), nasobok).maximum > 64.5 {
            nasobok -= 0.05;
        }
        let ciel = simuluj(VolbyChladu::default(), nasobok);
        let riadok = |n: &str, v: &Vysledok| {
            format!(
                "{n:<44} | {:>5.1} °C | {:>5.0} min | {:>5.0} min | {:>5.0} MHz | {:>4.2} | {:>5.3} Wh | {:>3.0} %",
                v.maximum,
                v.nad_60_min,
                v.nad_65_min,
                v.takt_mhz_priemer,
                v.jadier_priemer,
                v.cpu_wh,
                v.najviac_vytazenie_jadra * 100.0
            )
        };
        eprintln!(
            "H133 simulácia 2 h filmu, 02 X96, izba 22 °C (model 8. 12.)\n\
             {:<44} | maximum   | nad 60 °C | nad 65 °C | takt      | jadrá | CPU energia | jadro najviac\n{}\n{}\n{}",
            "politika",
            riadok("pred (H86: ~60 % taktu, 2 jadrá, bez predpovede)", &pred),
            riadok("po (H133: dno, 1 jadro, predpoveď, pauza)", &po),
            riadok(&format!("po + teplo filmu mimo CPU × {nasobok:.2}"), &ciel),
        );
        eprintln!(
            "teplo filmu mimo procesora 8. 12. ≈ {:.2} W, procesor na dne ≈ {:.3} W; na ≤ 64,5 °C treba mimo procesora \
             najviac {:.2} W (−{:.0} %)",
            p_filmu(1.0),
            prikon_cpu(1, 1_000_000, 64.0).0,
            p_filmu(nasobok),
            (1.0 - nasobok) * 100.0
        );
        // H133 nie je horšia: nižšie alebo rovnaké maximum a menej času nad 60 °C, menej energie procesora
        assert!(po.maximum <= pred.maximum + 0.05, "{po:?} vs {pred:?}");
        assert!(po.nad_60_min <= pred.nad_60_min + 0.5, "{po:?} vs {pred:?}");
        assert!(po.cpu_wh < pred.cpu_wh, "{po:?} vs {pred:?}");
        // film má výkonu dosť (jedno jadro na 1000 MHz najviac ~14 % – 8. 12. plynulo)
        assert!(po.najviac_vytazenie_jadra < 0.5, "{po:?}");
        // [F z modelu]: samotný procesor na dne strop 65 °C neudrží – teplo filmu je mimo procesora
        assert!(po.maximum > 65.0, "model 8. 12.: film pri 1000 MHz a 1 jadre sa ustáli nad 65 °C – {po:?}");
        assert!(nasobok < 0.7 && ciel.maximum <= 64.5, "{nasobok} {ciel:?}");
    }

    /// **H276:** cena druhého jadra pri zvuku dekódovanom procesorom – 2 h filmu, model 8. 12.: dno a núdza na 2
    /// jadrách (takt najnižší) proti 1 jadru pri priechode. [H – model]: únik jadra ~35–45 mW pri 60–66 °C → ustálene
    /// ≈ +0,6 °C; samotný procesor strop 65 °C neudrží ani s 1 jadrom (teplo filmu je mimo procesora).
    #[test]
    fn h276_druhe_jadro_pri_zvuku_procesorom_stoji_menej_ako_1_stupen() {
        let priechod = "TV (A8): TV FILM verzia=1 subor=s3 kontajner=Matroska tok=H264 video=1920x1080 fps=24.000 \
            dekoder=meson-vdec rezim=1920x1080@24.000 zvuk_kodek=eac3 kanaly=6 dekoder_zvuku=priechod";
        let vlastny = priechod.replace("dekoder_zvuku=priechod", "dekoder_zvuku=vlastny");
        let p = simuluj_film(VolbyChladu::default(), 1.0, priechod);
        let v = simuluj_film(VolbyChladu::default(), 1.0, &vlastny);
        eprintln!(
            "H276 2 h filmu, 02 X96: priechod max {:.2} °C, jadier priemer {:.2} · zvuk procesorom max {:.2} °C, \
             jadier priemer {:.2} · rozdiel {:+.2} °C",
            p.maximum,
            p.jadier_priemer,
            v.maximum,
            v.jadier_priemer,
            v.maximum - p.maximum
        );
        assert!(p.jadier_priemer < 1.2, "priechod: dno 1 jadro – {p:?}");
        assert!(v.jadier_priemer > 1.95, "zvuk procesorom: 2 jadrá celý film – {v:?}");
        let rozdiel = v.maximum - p.maximum;
        assert!((0.0..1.0).contains(&rozdiel), "druhé jadro stojí {rozdiel:.2} °C");
    }

    #[test]
    fn model_sedi_s_dennikom_8_12() {
        // 8. 12. S3 film od 56,0 °C: po 7,5 min 66,4 °C (20:23:52 → 20:31:26; prvé 3 min 2 jadrá a 1200–1500 MHz,
        // rozbeh – model bez nich, preto širšia tolerancia); IPTV od 62,0 °C: po 11 min 69,8 °C (1 jadro, 1000 MHz)
        let krivka = |od: f64, minut: f64| {
            let p = P_DOMOV + p_filmu(1.0) + prikon_cpu(1, 1_000_000, 64.0).0;
            let mut doska = od;
            let mut nad = 0.0;
            for _ in 0..(minut * 60.0) as u32 {
                doska += (IZBA + p * R_DOSKY - doska) / TAU_DOSKY;
                nad += ((p - P_DOMOV) * R_CIPU - nad) / TAU_CIPU;
            }
            doska + nad
        };
        let s3 = krivka(56.0, 7.5);
        let iptv = krivka(62.0, 11.0);
        assert!((s3 - 66.4).abs() < 3.5, "S3 {s3:.1}");
        assert!((iptv - 69.8).abs() < 2.0, "IPTV {iptv:.1}");
    }
}

/// H138 (kontrola nočných zlúčení) – skúšky D1, D2, d1 prevzaté ako regresné (H139); D1 po oprave: prvé zvýšenie
/// po 30 s (rozbeh na dne sa hodnotí), nie po 60 s.
#[cfg(test)]
mod skusky_h138 {
    use super::*;
    const TAKTY_02: [u32; 8] =
        [1_000_000, 1_200_000, 1_404_000, 1_500_000, 1_608_000, 1_704_000, 1_800_000, 1_908_000];
    /// Profil 02 X96 v čase meraní (8.–17. 12., pred H347 – teraz `Profil::pre_model` 60/72 °C); skúška overuje
    /// logiku pri týchto číslach.
    const X96: Profil = Profil { ciel: 55.0, strop: 65.0 };
    const FILM: &str = "TV (A8): TV FILM verzia=1 subor=s3 kontajner=MP4 tok=HEVC video=3840x2160 fps=23.976 \
        dekoder=meson-vdec rezim=1920x1080@50.000";
    fn usek(vynechanych: u64, bez_udajov: u64, cpu: f64) -> UsekFilmu {
        UsekFilmu {
            cas_s: 30.0,
            posunov: 0,
            zobrazenych: 650,
            vynechanych,
            bez_snimky: 900,
            kolo_najviac_ms: Some(250),
            cpu_pct: Some(cpu),
            hlavne_pct: Some(cpu * 0.6),
            bez_obrazu: false,
            osd_najviac_ms: Some(0),
            takt_najviac_mhz: None,
            bez_udajov,
            pauza: false,
        }
    }
    #[test]
    fn h138_horuco_hladovanie_neskor_vo_filme_nezvysi() {
        let mut c = ChladnePrehravanie::nove(&TAKTY_02, 4, true).unwrap();
        c.nastav_tau(TAU_TV_KRABICKY_S, None);
        let t0 = Instant::now();
        c.riadok(FILM, Some(57.0), X96, t0);
        for s in 1..=1200u64 {
            let t = (57.0 + 0.02 * s as f64).min(66.0);
            let teraz = t0 + Duration::from_secs(s);
            c.teplota(t, teraz);
            if s % 30 == 0 {
                let u = if s <= 300 {
                    UsekFilmu { vynechanych: 0, kolo_najviac_ms: Some(12), ..usek(0, 0, 15.0) }
                } else {
                    usek(25, 12, 95.0)
                };
                c.usek(&u, Some(t), X96, teraz);
            }
        }
        assert!(c.uroven() != Some(0), "15 min sekania na 1 jadre – strážca nezvýšil (hladovanie + horúco)");
    }
    #[test]
    fn h138_rozbeh_na_dne_kolko_trva_zvysenie() {
        let mut c = ChladnePrehravanie::nove(&TAKTY_02, 4, true).unwrap();
        let t0 = Instant::now();
        c.riadok(FILM, Some(57.0), X96, t0);
        let mut prve = None;
        for s in (30..=120u64).step_by(30) {
            let teraz = t0 + Duration::from_secs(s);
            c.teplota(57.5, teraz);
            if c.usek(&usek(40, 0, 50.0), Some(57.5), X96, teraz).is_some() && prve.is_none() {
                prve = Some(s);
            }
        }
        // H138: 60 s (rozbeh na 1 jadre sa nehodnotil); H139: hneď prvý úsek
        assert_eq!(prve, Some(30));
    }
    #[test]
    fn h138_predpoved_nan() {
        let mut v = VyhladTeploty::default();
        let z = Instant::now();
        for s in (0..=200u64).step_by(10) {
            v.vzorka(z + Duration::from_secs(s), if s == 150 { f64::NAN } else { 60.0 });
        }
        assert!(std::panic::catch_unwind(|| v.predpoved(840.0, 600.0)).is_ok(), "panika pri NaN");
    }
}

/// H139: teplý štart s 2 jadrami v rozbehu (D1), hladovanie len pri rezerve procesora (D2), Odroid C4 (dno 667 MHz).
#[cfg(test)]
mod skusky_h139 {
    use super::*;
    /// S905X3 (X96 Max Plus bez obmedzenia politiky, Odroid C4): stupne 667/1200/1512 MHz.
    const S905X3: [u32; 12] = [
        100_000, 250_000, 500_000, 667_000, 1_000_000, 1_200_000, 1_398_000, 1_512_000, 1_608_000, 1_704_000,
        1_800_000, 1_908_000,
    ];
    const TAKTY_02: [u32; 8] =
        [1_000_000, 1_200_000, 1_404_000, 1_500_000, 1_608_000, 1_704_000, 1_800_000, 1_908_000];
    /// Profil 02 X96 v čase meraní (8.–17. 12., pred H347 – teraz `Profil::pre_model` 60/72 °C); skúška overuje
    /// logiku pri týchto číslach.
    const X96: Profil = Profil { ciel: 55.0, strop: 65.0 };
    /// Odroid C4 – [`Profil::pre_model`] (ostatné dosky): cieľ 60, strop 70 °C.
    const ODROID: Profil = Profil { ciel: 60.0, strop: 70.0 };
    const FILM: &str = "TV (A8): TV FILM verzia=1 subor=iptv kontajner=TS tok=H264 video=1920x1080 fps=25.000 \
        dekoder=meson-vdec rezim=1920x1080@50.000";

    fn usek(vynechanych: u64, bez_udajov: u64, cpu: f64, kolo: u64) -> UsekFilmu {
        UsekFilmu {
            cas_s: 30.0,
            posunov: 0,
            zobrazenych: 750 - vynechanych,
            vynechanych,
            bez_snimky: 750,
            kolo_najviac_ms: Some(kolo),
            cpu_pct: Some(cpu),
            hlavne_pct: Some(cpu * 0.6),
            bez_obrazu: false,
            osd_najviac_ms: Some(0),
            takt_najviac_mhz: None,
            bez_udajov,
            pauza: false,
        }
    }

    /// Uplatnená úroveň do riadku `FILM_CHLAD` (skúška ju len vypíše).
    const DNO_02: Uroven = Uroven { jadra: 1, takt_khz: 1_000_000, prikon: 0.1, vykon: 0.1 };

    fn jadra_takt(c: &ChladnePrehravanie) -> (u32, u32) {
        let plna = *urovne(&S905X3, 4).last().unwrap();
        let u = c.obmedz(plna, false);
        (u.jadra, u.takt_khz)
    }

    #[test]
    fn h139_teply_start_rozbeh_na_dvoch_jadrach_02_x96() {
        let mut c = ChladnePrehravanie::nove(&TAKTY_02, 4, true).unwrap();
        let t0 = Instant::now();
        // Domov 56 °C – teplá krabička: dno 1000 MHz, ale 2 jadrá
        let r = c.riadok(FILM, Some(56.0), X96, t0).unwrap();
        assert!(r.contains("strop 1000 MHz, jadrá 2") && r.contains("na dne 1 jadro až po úseku"), "{r}");
        assert_eq!(jadra_takt(&c), (2, 1_000_000));
        // rozbeh bez vynechaných snímok, procesor 38 % – 1 jadro
        let r = c.usek(&usek(0, 0, 38.0, 30), Some(56.5), X96, t0 + Duration::from_secs(30)).unwrap();
        assert!(r.contains("jadrá 1 (úsek na dne bez vynechaných snímok, procesor 38 %"), "{r}");
        assert_eq!(jadra_takt(&c), (1, 1_000_000));
        // prepnutie na stanicu iného druhu (720p – H141: rovnaký druh naučené ponechá) – rozbeh znova na 2 jadrách
        let film_720 = FILM.replace("video=1920x1080", "video=1280x720");
        let r = c.riadok(&film_720, Some(57.0), X96, t0 + Duration::from_secs(40)).unwrap();
        assert!(r.contains("strop 1000 MHz, jadrá 2 (začiatok filmu"), "{r}");
        assert_eq!(jadra_takt(&c), (2, 1_000_000));
        // úsek s vynechanými snímkami pod prahom (1) – 2 jadrá ostávajú; s vysokým procesorom tiež
        assert_eq!(c.usek(&usek(1, 0, 20.0, 20), Some(57.0), X96, t0 + Duration::from_secs(70)), None);
        assert_eq!(c.usek(&usek(0, 0, 60.0, 20), Some(57.0), X96, t0 + Duration::from_secs(100)), None);
        assert_eq!(jadra_takt(&c), (2, 1_000_000));
        assert!(c.usek(&usek(0, 0, 20.0, 20), Some(57.0), X96, t0 + Duration::from_secs(130)).is_some());
        assert_eq!(jadra_takt(&c), (1, 1_000_000));
    }

    #[test]
    fn h139_rozbeh_na_dne_s_vynechanymi_hned_vyssie_dno_nie() {
        let mut c = ChladnePrehravanie::nove(&TAKTY_02, 4, true).unwrap();
        let t0 = Instant::now();
        c.riadok(FILM, Some(56.0), X96, t0);
        // 8. 12. 20:24:22 (na 1 jadre): vynechaných 7, bez dát 14, procesor 38 % – teraz hneď vyššie (nie hladovanie)
        let r = c.usek(&usek(7, 14, 38.0, 380), Some(57.0), X96, t0 + Duration::from_secs(30)).unwrap();
        assert!(r.contains("strop 1200 MHz, jadrá 2 (zhoršenie: vynechaných 7 v rozbehu, úroveň 1/"), "{r}");
        // dno sa nezdvihlo: pokoj a teplo → späť na dno, stále 2 jadrá (dno ešte neoverené)
        let r = c.usek(&usek(0, 0, 14.0, 9), Some(57.5), X96, t0 + Duration::from_secs(60)).unwrap();
        assert!(r.contains("strop 1000 MHz, jadrá 2 (pokoj"), "{r}");
        // ďalší čistý úsek na dne – 1 jadro
        let r = c.usek(&usek(0, 0, 14.0, 9), Some(58.0), X96, t0 + Duration::from_secs(90)).unwrap();
        assert!(r.contains("jadrá 1 (úsek na dne bez vynechaných snímok"), "{r}");
        let s = c.riadok_stavu(t0 + Duration::from_secs(91), Some(58.0), &DNO_02, (0, 23), false, || None);
        assert!(s.unwrap().contains(" dno_jadier=1 rozbeh_vyn=1 hladovanie_vyn=0"));
    }

    #[test]
    fn h139_odroid_c4_dno_667_mhz_nesekne_dlhsie_nez_usek() {
        // Odroid C4 (S905X3, dno 667 MHz), teplá doska 58 °C (cieľ 60 − 3): rozbeh na 667 MHz a 2 jadrách
        let mut c = ChladnePrehravanie::nove(&S905X3, 4, true).unwrap();
        let t0 = Instant::now();
        let r = c.riadok(FILM, Some(58.0), ODROID, t0).unwrap();
        assert!(r.contains("strop 667 MHz, jadrá 2"), "{r}");
        // a) 1080p: rozbeh na 667 MHz zahodí snímky → hneď 1200 MHz; potom plynulo → späť na dno (2 jadrá), potom 1
        let mut cas = 30;
        let mut krok = |c: &mut ChladnePrehravanie, u: UsekFilmu| {
            let r = c.usek(&u, Some(58.5), ODROID, t0 + Duration::from_secs(cas));
            cas += 30;
            (r, jadra_takt(c))
        };
        assert_eq!(krok(&mut c, usek(12, 0, 44.0, 283)).1, (2, 1_200_000));
        assert_eq!(krok(&mut c, usek(0, 0, 10.0, 8)).1, (2, 667_000));
        assert_eq!(krok(&mut c, usek(0, 0, 21.0, 12)).1, (1, 667_000));
        for _ in 0..10 {
            assert_eq!(krok(&mut c, usek(0, 0, 21.0, 12)), (None, (1, 667_000)));
        }
        // b) náročný tok (667 MHz nestačí ani na 2 jadrách): každý úsek so snímkami chýbajúcimi → o stupeň za úsek
        let mut c = ChladnePrehravanie::nove(&S905X3, 4, true).unwrap();
        c.riadok(FILM, Some(58.0), ODROID, t0);
        let krok = |c: &mut ChladnePrehravanie, s: u64| {
            c.usek(&usek(20, 0, 60.0, 60), Some(59.0), ODROID, t0 + Duration::from_secs(s));
            c.uroven()
        };
        assert_eq!(krok(&mut c, 30), Some(1), "po prvom úseku (30 s), nie po 60 s");
        assert_eq!(krok(&mut c, 60), Some(2));
        assert_eq!(krok(&mut c, 90), Some(3), "normál po 90 s");
        // aj na 1512 MHz chýbali snímky – v tomto filme normál ostáva (dno sa zdvihlo, bez kmitania)
        for s in 4..12u64 {
            c.usek(&usek(0, 0, 15.0, 8), Some(62.0), ODROID, t0 + Duration::from_secs(30 * s));
        }
        assert_eq!(c.uroven(), Some(3));
    }

    #[test]
    fn h139_rozbeh_v_nudzi_dve_jadra_len_prvy_usek_pod_stropom() {
        let t0 = Instant::now();
        let mut r = Regulator::novy(urovne(&TAKTY_02, 4), X96);
        // 63 °C – núdza regulátora (strop − 3 °C): regulátor na najnižšej úrovni (1 jadro, 1000 MHz)
        let u = r.krok_s_vytazenim(63.0, 1.0, Some(0.3));
        assert!(r.nudza());
        assert_eq!((u.jadra, u.takt_khz), (1, 1_000_000));
        let mut c = ChladnePrehravanie::nove(&TAKTY_02, 4, true).unwrap();
        c.riadok(FILM, Some(63.0), X96, t0);
        let o = c.obmedz(u, true);
        assert_eq!((o.jadra, o.takt_khz), (2, 1_000_000), "rozbeh v núdzi na 2 jadrách, takt regulátora");
        // po prvom úseku rozhoduje regulátor (1 jadro), aj keď dno ešte nie je overené
        c.usek(&usek(4, 0, 40.0, 200), Some(63.5), X96, t0 + Duration::from_secs(30));
        assert_eq!(c.obmedz(u, true), u);
        // štart pri strope alebo nad ním – len regulátor
        let mut c = ChladnePrehravanie::nove(&TAKTY_02, 4, true).unwrap();
        c.riadok(FILM, Some(65.0), X96, t0);
        assert_eq!(c.obmedz(u, true), u);
        // bez teploty (neznáma = núdza) – len regulátor
        let mut c = ChladnePrehravanie::nove(&TAKTY_02, 4, true).unwrap();
        c.riadok(FILM, None, X96, t0);
        assert_eq!(c.obmedz(u, true), u);
    }

    #[test]
    fn h139_hladovanie_len_pri_rezerve_procesora() {
        let t0 = Instant::now();
        let na_jednom_jadre = || {
            let mut c = ChladnePrehravanie::nove(&TAKTY_02, 4, true).unwrap();
            c.riadok(FILM, Some(57.0), X96, t0);
            c.usek(&usek(0, 0, 15.0, 12), Some(57.0), X96, t0 + Duration::from_secs(30)).unwrap();
            assert_eq!(jadra_takt(&c), (1, 1_000_000));
            c
        };
        // procesor plný (95 % jedného jadra) a fronta prázdna 200× – výkon, nie sieť: hodnotí sa, vyššie
        let mut c = na_jednom_jadre();
        let r = c.usek(&usek(25, 200, 95.0, 250), Some(58.0), X96, t0 + Duration::from_secs(60)).unwrap();
        assert!(r.contains("zhoršenie: vynechaných 25") && r.contains("úroveň 1/"), "{r}");
        // 8. 12. rozbeh: bez dát 14 pri procesore 38 % – pod prahom hladovania, hodnotí sa
        let mut c = na_jednom_jadre();
        assert!(c.usek(&usek(7, 14, 38.0, 30), Some(58.0), X96, t0 + Duration::from_secs(60)).is_some());
        assert_eq!(c.uroven(), Some(1));
        // skutočné hladovanie siete (procesor 15 %) s vynechanými snímkami: úroveň nie, ale druhé jadro (takt ostáva)
        let mut c = na_jednom_jadre();
        let r = c.usek(&usek(25, 200, 15.0, 30), Some(58.0), X96, t0 + Duration::from_secs(60)).unwrap();
        assert!(r.contains("jadrá 2 (hladovanie siete (bez dát 200) a vynechaných 25 na dne"), "{r}");
        assert_eq!((c.uroven(), jadra_takt(&c)), (Some(0), (2, 1_000_000)));
        // hladovanie trvá – nič ďalšie; potom čistý úsek – znova 1 jadro
        assert_eq!(c.usek(&usek(25, 300, 15.0, 30), Some(58.0), X96, t0 + Duration::from_secs(90)), None);
        assert!(c.usek(&usek(0, 0, 15.0, 12), Some(58.0), X96, t0 + Duration::from_secs(120)).is_some());
        assert_eq!(jadra_takt(&c), (1, 1_000_000));
        let s = c.riadok_stavu(t0 + Duration::from_secs(121), None, &DNO_02, (0, 23), false, || None);
        assert!(s.unwrap().contains(" rozbeh_vyn=0 hladovanie_vyn=2"));
        // horúco (predpoveď nad strop − 1 °C) a 1 jadro nestíha: hladovanie pri plnom procesore sa hodnotí
        let mut c = na_jednom_jadre();
        c.nastav_tau(TAU_TV_KRABICKY_S, None);
        for s in 30..=400u64 {
            c.teplota(57.0 + 0.02 * s as f64, t0 + Duration::from_secs(s));
        }
        assert!(c.predpoved().is_some_and(|p| p.o_horizont > X96.strop - REZERVA_PREDPOVEDE_C));
        let r = c.usek(&usek(25, 40, 92.0, 250), Some(65.0), X96, t0 + Duration::from_secs(400)).unwrap();
        assert!(r.contains("vynechaných 25"), "{r}");
    }
}

/// H140 (kontrola nočných zlúčení, D2) – prevzaté ako regresné (H141): krátka pauza (1–10 s) v tichu H136 znížila
/// `bez_snimky` úseku → nižší základ → neskôr jedna vynechaná snímka = „zhoršenie: bez snímky“ a dno hore do konca
/// filmu. Oprava: úsek s pauzou (`pauza=ano` v `FILM_TEPLO`) základ neznižuje a „bez snímky“ v ňom nehodnotí.
#[cfg(test)]
mod skusky_h140 {
    use super::*;
    const TAKTY_02: [u32; 8] =
        [1_000_000, 1_200_000, 1_404_000, 1_500_000, 1_608_000, 1_704_000, 1_800_000, 1_908_000];
    /// Profil 02 X96 v čase meraní (8.–17. 12., pred H347 – teraz `Profil::pre_model` 60/72 °C); skúška overuje
    /// logiku pri týchto číslach.
    const X96: Profil = Profil { ciel: 55.0, strop: 65.0 };
    const FILM: &str = "TV (A8): TV FILM verzia=1 subor=s3 kontajner=MP4 tok=H264 video=1920x800 fps=23.976 \
        dekoder=meson-vdec rezim=1920x1080@50.000";
    fn u(zobrazenych: u64, vynechanych: u64, bez_snimky: u64, pauza: bool) -> UsekFilmu {
        UsekFilmu {
            cas_s: 30.0,
            posunov: 0,
            zobrazenych,
            vynechanych,
            bez_snimky,
            kolo_najviac_ms: Some(12),
            cpu_pct: Some(14.0),
            hlavne_pct: Some(8.0),
            bez_obrazu: false,
            osd_najviac_ms: Some(0),
            takt_najviac_mhz: None,
            bez_udajov: 0,
            pauza,
        }
    }
    fn beh(usky: &[UsekFilmu]) -> (Option<usize>, Vec<String>) {
        let mut c = ChladnePrehravanie::nove(&TAKTY_02, 4, true).unwrap();
        let t0 = Instant::now();
        c.riadok(FILM, Some(56.0), X96, t0);
        let mut riadky = Vec::new();
        for (i, x) in usky.iter().enumerate() {
            let teraz = t0 + Duration::from_secs(30 * (i as u64 + 1));
            c.teplota(56.0, teraz);
            if let Some(r) = c.usek(x, Some(56.0), X96, teraz) {
                riadky.push(r);
            }
        }
        (c.uroven(), riadky)
    }
    #[test]
    fn h140_kratka_pauza_v_tichu_nezvysi_uroven() {
        // 23,976 snímky/s pri 50 Hz: ~26 obnovení bez novej snímky za sekundu
        let (bez, rb) = beh(&[u(719, 0, 781, false), u(719, 0, 781, false), u(718, 1, 782, false)]);
        // 21 s hrá (546 bez snímky), 9 s pauza: 1 s pred tichom 50 obnovení, potom ticho bez udalostí
        let (s, rs) = beh(&[u(719, 0, 781, false), u(503, 0, 546 + 50, true), u(718, 1, 782, false)]);
        assert_eq!(bez, s, "krátka pauza v úseku zmenila úroveň strážcu: {rs:?} (bez pauzy {rb:?})");
        assert_eq!(s, Some(0));
        // pauza cez hranicu úsekov: úsek, v ktorom skončila (začal v pauze, 25 s hrá), tiež základ nezníži
        let (d, rd) = beh(&[
            u(719, 0, 781, false),
            u(240, 0, 260 + 50, true),
            u(599, 0, 651, true),
            u(718, 1, 782, false),
        ]);
        assert_eq!(d, Some(0), "{rd:?}");
        // bez opravy (úsek s pauzou ako hranie) by 1 vynechaná snímka zdvihla úroveň – skúška zmyslu
        let (z, rz) = beh(&[u(719, 0, 781, false), u(503, 0, 596, false), u(718, 1, 782, false)]);
        assert_eq!(z, Some(1), "{rz:?}");
        assert!(rz.iter().any(|r| r.contains("bez snímky 782")), "{rz:?}");
        // riadok `FILM_TEPLO … pauza=ano` (meranie_filmu)
        let r = "TV (A8): TV FILM_TEPLO cast=usek cas_s=30 dekodovanych=503 zobrazenych=503 bez_snimky=596 pauza=ano";
        assert!(UsekFilmu::z_riadku(r).is_some_and(|x| x.pauza));
        assert!(UsekFilmu::z_riadku(&r.replace("pauza=ano", "pauza=nie")).is_some_and(|x| !x.pauza));
    }
}

/// H141 (H139 otvorené): prepnutie stanice IPTV rovnakého druhu (dekodér, tok, rozmer, snímková frekvencia) ponechá
/// naučený stav chladného prehrávania (úroveň, dno, jadrá) – bez konca predošlého aj po `FILM_VYSLEDOK` (prehrávač ho
/// pri prepnutí píše pred ďalšou stanicou); iný druh, koniec prehrávania u hostiteľa alebo dlhá prestávka = rozbeh.
#[cfg(test)]
mod skusky_h141 {
    use super::*;
    const TAKTY_02: [u32; 8] =
        [1_000_000, 1_200_000, 1_404_000, 1_500_000, 1_608_000, 1_704_000, 1_800_000, 1_908_000];
    /// Profil 02 X96 v čase meraní (8.–17. 12., pred H347 – teraz `Profil::pre_model` 60/72 °C); skúška overuje
    /// logiku pri týchto číslach.
    const X96: Profil = Profil { ciel: 55.0, strop: 65.0 };
    const FILM: &str = "TV FILM verzia=1 subor=prud kontajner=TS tok=H264 video=1920x1080 fps=25.000 \
        dekoder=meson-vdec rezim=1920x1080@50.000 ciel=0,0,1920x1080 monotonne=ano zvuk=aac";
    const VYSLEDOK: &str = "TV FILM_VYSLEDOK cas_s=40.0 prvy_obraz_ms=1302 stav=ok";

    fn usek(vynechanych: u64, cpu: f64) -> UsekFilmu {
        UsekFilmu {
            cas_s: 30.0,
            posunov: 0,
            zobrazenych: 750 - vynechanych,
            vynechanych,
            bez_snimky: 750,
            kolo_najviac_ms: Some(12),
            cpu_pct: Some(cpu),
            hlavne_pct: Some(cpu * 0.6),
            bez_obrazu: false,
            osd_najviac_ms: Some(0),
            takt_najviac_mhz: None,
            bez_udajov: 0,
            pauza: false,
        }
    }

    fn jadra_takt(c: &ChladnePrehravanie) -> (u32, u32) {
        let plna = *urovne(&TAKTY_02, 4).last().unwrap();
        let u = c.obmedz(plna, false);
        (u.jadra, u.takt_khz)
    }

    /// Teplá krabička: rozbeh na 2 jadrách, po čistom úseku dno s 1 jadrom (naučené).
    fn naucena(t0: Instant) -> ChladnePrehravanie {
        let mut c = ChladnePrehravanie::nove(&TAKTY_02, 4, true).unwrap();
        c.riadok(FILM, Some(57.0), X96, t0).unwrap();
        assert_eq!(jadra_takt(&c), (2, 1_000_000));
        c.usek(&usek(0, 20.0), Some(57.0), X96, t0 + Duration::from_secs(30)).unwrap();
        assert_eq!(jadra_takt(&c), (1, 1_000_000));
        c
    }

    #[test]
    fn h141_prepnutie_stanice_rovnakeho_druhu_ponecha_naucene() {
        let t0 = Instant::now();
        let s = Duration::from_secs;
        // a) skutočné poradie riadkov pri prepnutí: FILM_VYSLEDOK, FILM_OTVARA, FILM (o 1,5 s)
        let mut c = naucena(t0);
        let r = c.riadok(VYSLEDOK, Some(57.0), X96, t0 + s(40)).unwrap();
        assert!(r.contains("koniec filmu – normál"), "{r}");
        assert!(c.poistka(true, t0 + s(41)).is_none(), "hostiteľ prehráva ďalej (stanica sa otvára)");
        assert_eq!(c.riadok("TV FILM_OTVARA najviac_s=30", Some(57.0), X96, t0 + s(40)), None);
        let r = c.riadok(FILM, Some(57.5), X96, t0 + s(42)).unwrap();
        assert!(
            r.contains("strop 1000 MHz, jadrá 2 (ďalší film rovnakého druhu po konci predošlého, meson-vdec"),
            "{r}"
        );
        assert!(r.contains("naučené ostáva, úroveň 0/3, dno 0, rozbeh na 2 jadrách)"), "{r}");
        assert_eq!(jadra_takt(&c), (2, 1_000_000), "takt dna naučený, rozbeh na 2 jadrách (A 8:16)");
        let st = c.riadok_stavu(t0 + s(61), Some(57.5), &urovne(&TAKTY_02, 4)[0], (0, 23), false, || None);
        assert!(st.unwrap().contains(" rozhodnutie=dalsi_film "));
        // prvý úsek po prepnutí je rozbeh: vynechané snímky (otvorenie) zvýšia úroveň, dno nie
        let r = c.usek(&usek(8, 30.0), Some(57.5), X96, t0 + s(72)).unwrap();
        assert!(r.contains("vynechaných 8 v rozbehu, úroveň 1/3"), "{r}");
        c.usek(&usek(0, 10.0), Some(58.0), X96, t0 + s(102)).unwrap();
        assert_eq!(c.uroven(), Some(0), "dno sa rozbehom nezdvihlo – pokoj späť na dno");
        assert_eq!(jadra_takt(&c), (2, 1_000_000), "na dne 2 jadrá, kým úsek na dne nie je bez vynechaných");
        let r = c.usek(&usek(0, 10.0), Some(58.0), X96, t0 + s(132)).unwrap();
        assert!(r.contains("jadrá 1 (úsek na dne bez vynechaných snímok"), "{r}");

        // b) bez konca predošlého (nový riadok FILM, kým film beží)
        let mut c = naucena(t0);
        let r = c.riadok(FILM, Some(57.0), X96, t0 + s(40)).unwrap();
        assert!(
            r.contains("strop 1000 MHz, jadrá 2 (ďalší film rovnakého druhu bez konca predošlého"),
            "{r}"
        );
        assert_eq!(jadra_takt(&c), (2, 1_000_000));
        // čistý rozbeh (bez vynechaných snímok, procesor pod 50 %) – hneď po prvom úseku 1 jadro
        let r = c.usek(&usek(0, 20.0), Some(57.0), X96, t0 + s(70)).unwrap();
        assert!(r.contains("jadrá 1 (úsek na dne bez vynechaných snímok"), "{r}");
        assert_eq!(jadra_takt(&c), (1, 1_000_000));

        // d) v núdzi regulátora pod stropom (63 °C) – rozbeh tiež na 2 jadrách, takt regulátora (H139)
        let mut c = naucena(t0);
        c.riadok(VYSLEDOK, Some(63.0), X96, t0 + s(40));
        c.riadok(FILM, Some(63.0), X96, t0 + s(42)).unwrap();
        let najnizsia = urovne(&TAKTY_02, 4)[0];
        assert_eq!((najnizsia.jadra, najnizsia.takt_khz), (1, 1_000_000));
        let o = c.obmedz(najnizsia, true);
        assert_eq!((o.jadra, o.takt_khz), (2, 1_000_000));
        c.usek(&usek(0, 20.0), Some(63.0), X96, t0 + s(72));
        assert_eq!(c.obmedz(najnizsia, true), najnizsia, "po prvom úseku v núdzi rozhoduje regulátor");

        // c) naučená zdvihnutá úroveň (vynechané snímky mimo rozbehu) prepnutie nezabudne; dno patrí stanici (H143)
        let mut c = naucena(t0);
        c.usek(&usek(20, 30.0), Some(58.0), X96, t0 + s(60)).unwrap();
        assert_eq!(c.uroven(), Some(1));
        c.riadok(VYSLEDOK, Some(58.0), X96, t0 + s(70));
        let r = c.riadok(FILM, Some(58.0), X96, t0 + s(72)).unwrap();
        assert!(r.contains("úroveň 1/3, dno 0"), "{r}");
        assert_eq!(jadra_takt(&c), (2, 1_200_000));
    }

    /// A 9. 12. (nález H143 D1): dno sa cez stanice IPTV nenačíta – po 3 staniciach s vynechanými snímkami a pokoji
    /// nie je chladné prehrávanie na normáli (pred opravou dno 3/3 = 1908 MHz, 4 jadrá do konca relácie).
    #[test]
    fn h143_dno_sa_cez_stanice_nenacitava() {
        let t0 = Instant::now();
        let s = Duration::from_secs;
        let mut c = naucena(t0);
        let mut t = 30;
        for _ in 0..3 {
            t += 30;
            c.usek(&usek(20, 30.0), Some(58.0), X96, t0 + s(t));
            t += 10;
            c.riadok(VYSLEDOK, Some(58.0), X96, t0 + s(t));
            t += 2;
            c.riadok(FILM, Some(58.0), X96, t0 + s(t)).unwrap();
            t += 30;
            c.usek(&usek(0, 20.0), Some(58.0), X96, t0 + s(t));
        }
        for _ in 0..10 {
            t += 30;
            c.usek(&usek(0, 10.0), Some(58.0), X96, t0 + s(t));
        }
        assert_eq!(c.uroven(), Some(0), "po pokoji späť na dno stanice");
        assert_eq!(jadra_takt(&c), (1, 1_000_000));
    }

    #[test]
    fn h141_iny_druh_alebo_koniec_prehravania_novy_rozbeh() {
        let t0 = Instant::now();
        let s = Duration::from_secs;
        let rozbeh = |c: &mut ChladnePrehravanie, film: &str, t: Instant| {
            let r = c.riadok(film, Some(57.0), X96, t).unwrap();
            assert!(r.contains("začiatok filmu, meson-vdec, úroveň 0/3") && r.contains("jadrá 2"), "{r}");
            assert_eq!(jadra_takt(c), (2, 1_000_000));
        };
        // iný rozmer, iná snímková frekvencia, iný tok – nový rozbeh (aj bez konca predošlého)
        for iny in [
            FILM.replace("video=1920x1080", "video=1280x720"),
            FILM.replace("fps=25.000", "fps=50.000"),
            FILM.replace("tok=H264", "tok=HEVC"),
        ] {
            let mut c = naucena(t0);
            c.riadok(VYSLEDOK, Some(57.0), X96, t0 + s(40));
            rozbeh(&mut c, &iny, t0 + s(42));
            let mut c = naucena(t0);
            rozbeh(&mut c, &iny, t0 + s(40));
        }
        // rovnaký zápis frekvencie inak (25 × 25.000) je ten istý druh
        let mut c = naucena(t0);
        c.riadok(VYSLEDOK, Some(57.0), X96, t0 + s(40));
        let r = c.riadok(&FILM.replace("fps=25.000", "fps=25"), Some(57.0), X96, t0 + s(42)).unwrap();
        assert!(r.contains("naučené ostáva"), "{r}");
        // hostiteľ medzitým prestal prehrávať (nový proces prehrávača zo zoznamu staníc) – rozbeh
        let mut c = naucena(t0);
        c.riadok(VYSLEDOK, Some(57.0), X96, t0 + s(40));
        assert!(c.poistka(false, t0 + s(41)).is_none());
        rozbeh(&mut c, FILM, t0 + s(45));
        // dlhšie ako PLATNOST_NAUCENEHO po konci – rozbeh
        let mut c = naucena(t0);
        c.riadok(VYSLEDOK, Some(57.0), X96, t0 + s(40));
        rozbeh(&mut c, FILM, t0 + s(40) + PLATNOST_NAUCENEHO + s(1));
        // softvérový film medzi nimi naučené zahodí
        let mut c = naucena(t0);
        c.riadok(VYSLEDOK, Some(57.0), X96, t0 + s(40));
        c.riadok(
            &FILM.replace("dekoder=meson-vdec", "dekoder=sw-hevc vlakien=4"),
            Some(57.0),
            X96,
            t0 + s(41),
        );
        rozbeh(&mut c, FILM, t0 + s(42));
        // druh z riadku
        let d = DruhFilmu::z_riadku(&FILM[FILM.find("FILM verzia=").unwrap()..]);
        assert_eq!(
            (d.dekoder.as_str(), d.tok.as_str(), d.video.as_str(), d.fps),
            ("meson-vdec", "H264", "1920x1080", Some(25.0))
        );
    }
}

/// **H276 – zvuk dekódovaný procesorom nikdy na 1 jadre** (02 X96 Max Plus 14. 12. 20:13:07 [F]: film E-AC-3 5.1 →
/// stereo vlastným dekodérom začal pri 68,5 °C – núdza regulátora (strop − 3 °C), 1 jadro, 1000 MHz; úseky
/// `vynechanych=22` a `37`, `FILM_VYSLEDOK vynechanych=66 odchylka_ms=0.5/204.1`, teplota aj tak 65,7–67,9 °C).
#[cfg(test)]
mod skusky_h276 {
    use super::*;
    const TAKTY_02: [u32; 8] =
        [1_000_000, 1_200_000, 1_404_000, 1_500_000, 1_608_000, 1_704_000, 1_800_000, 1_908_000];
    /// Profil 02 X96 v čase meraní (8.–17. 12., pred H347 – teraz `Profil::pre_model` 60/72 °C); skúška overuje
    /// logiku pri týchto číslach.
    const X96: Profil = Profil { ciel: 55.0, strop: 65.0 };
    /// Riadok `FILM` 02 X96 14. 12. 20:13:07 (skrátený o pole `zvuk=`).
    const FILM_EAC3_VLASTNY: &str = "TV (A8): TV FILM verzia=1 subor=s3 kontajner=Matroska tok=H264 video=1920x1080 \
        fps=24.000 dekoder=meson-vdec rezim=1920x1080@24.000 ciel=0,0,1920x1080 monotonne=ano zmiesanie=pred_bankou \
        zvuk_kodek=eac3 kanaly=6 dekoder_zvuku=vlastny prekladane=nie";

    fn priechod() -> String {
        FILM_EAC3_VLASTNY
            .replace("dekoder_zvuku=vlastny", "dekoder_zvuku=priechod")
            .replace("pred_bankou", "-")
    }

    fn usek(vynechanych: u64, cpu: f64) -> UsekFilmu {
        UsekFilmu {
            cas_s: 30.0,
            posunov: 0,
            zobrazenych: 720 - vynechanych,
            vynechanych,
            bez_snimky: 0,
            kolo_najviac_ms: Some(30),
            cpu_pct: Some(cpu),
            hlavne_pct: Some(4.0),
            bez_obrazu: false,
            osd_najviac_ms: Some(0),
            takt_najviac_mhz: Some(1000),
            bez_udajov: 0,
            pauza: false,
        }
    }

    /// Úroveň regulátora v núdzi (najnižšia: 1 jadro, 1000 MHz) a mimo nej (plná) po obmedzení filmom.
    fn jadra_takt(c: &ChladnePrehravanie, nudza: bool) -> (u32, u32) {
        let u = urovne(&TAKTY_02, 4);
        let u = c.obmedz(if nudza { u[0] } else { *u.last().unwrap() }, nudza);
        (u.jadra, u.takt_khz)
    }

    #[test]
    fn h276_zvuk_procesorom_v_nudzi_dve_jadra_najnizsi_takt() {
        let mut c = ChladnePrehravanie::nove(&TAKTY_02, 4, true).unwrap();
        let t0 = Instant::now();
        // štart nad stropom (68,5 °C) – predtým rozbeh v núdzi nie (len pod stropom) → 1 jadro
        let r = c.riadok(FILM_EAC3_VLASTNY, Some(68.5), X96, t0).unwrap();
        assert!(
            r.contains("strop 1000 MHz, jadrá 2") && r.contains("zvuk dekóduje procesor – najmenej 2 jadrá"),
            "{r}"
        );
        assert_eq!(jadra_takt(&c, true), (2, 1_000_000), "núdza: 2 jadrá, takt regulátora najnižší (DVFS)");
        assert_eq!(jadra_takt(&c, false), (2, 1_000_000));
        // úseky na dne bez vynechaných snímok a s malým vyťažením – H139 by prešiel na 1 jadro, H276 nie
        for i in 1..=6u64 {
            let r = c.usek(&usek(0, 5.0), Some(66.5), X96, t0 + Duration::from_secs(30 * i));
            assert!(r.as_ref().is_none_or(|r| !r.contains("jadrá 1")), "{r:?}");
            assert_eq!(jadra_takt(&c, true), (2, 1_000_000), "úsek {i}");
        }
        let s = c.riadok_stavu(
            t0 + Duration::from_secs(200),
            Some(66.5),
            &urovne(&TAKTY_02, 4)[0],
            (0, 22),
            true,
            || None,
        );
        assert!(s.is_some_and(|s| s.contains(" dno_jadier=2 ") && s.contains(" zvuk_sw=ano")));
        // koniec filmu – normál (4 jadrá, plný takt)
        assert!(
            c.riadok("TV (A8): TV FILM_VYSLEDOK cas_s=69.3", Some(66.0), X96, t0 + Duration::from_secs(210))
                .is_some()
        );
        assert_eq!(jadra_takt(&c, false), (4, 1_908_000));
    }

    #[test]
    fn h276_priechod_bez_zmeny_dno_1_jadro() {
        // zvuk ide do TV nedotknutý (02 X96 14. 12. 20:09:38 – 20:10:38 „na dne 1 jadro“, plynulo 0 vynechaných)
        let mut c = ChladnePrehravanie::nove(&TAKTY_02, 4, true).unwrap();
        let t0 = Instant::now();
        let r = c.riadok(&priechod(), Some(63.8), X96, t0).unwrap();
        assert!(r.contains("na dne 1 jadro až po úseku"), "{r}");
        // v núdzi a pod stropom: rozbeh na 2 jadrách len v 1. úseku (H139)
        assert_eq!(jadra_takt(&c, true), (2, 1_000_000));
        let r = c.usek(&usek(0, 3.0), Some(64.9), X96, t0 + Duration::from_secs(30)).unwrap();
        assert!(r.contains("jadrá 1 (úsek na dne bez vynechaných snímok, procesor 3 %"), "{r}");
        assert_eq!(jadra_takt(&c, true), (1, 1_000_000));
    }

    #[test]
    fn h276_zmena_stopy_priechod_a_vlastny_dekoder() {
        // S3: zmena stopy = nový prehrávač, ten istý druh filmu (H141 – naučené ostáva); zvuk patrí riadku FILM
        let mut c = ChladnePrehravanie::nove(&TAKTY_02, 4, true).unwrap();
        let t0 = Instant::now();
        c.riadok(&priechod(), Some(63.0), X96, t0);
        c.usek(&usek(0, 3.0), Some(63.5), X96, t0 + Duration::from_secs(30));
        assert_eq!(jadra_takt(&c, true), (1, 1_000_000));
        c.riadok("TV (A8): TV FILM_VYSLEDOK cas_s=40", Some(63.5), X96, t0 + Duration::from_secs(40));
        let r = c.riadok(FILM_EAC3_VLASTNY, Some(63.6), X96, t0 + Duration::from_secs(41)).unwrap();
        assert!(r.contains("ďalší film rovnakého druhu") && r.contains("zvuk dekóduje procesor"), "{r}");
        assert_eq!(jadra_takt(&c, true), (2, 1_000_000));
        c.usek(&usek(0, 6.0), Some(63.8), X96, t0 + Duration::from_secs(71));
        c.usek(&usek(0, 6.0), Some(63.9), X96, t0 + Duration::from_secs(101));
        assert_eq!(jadra_takt(&c, true), (2, 1_000_000));
        // späť na priechod – po rozbehu znova 1 jadro na dne
        c.riadok("TV (A8): TV FILM_VYSLEDOK cas_s=70", Some(64.0), X96, t0 + Duration::from_secs(110));
        c.riadok(&priechod(), Some(64.0), X96, t0 + Duration::from_secs(111));
        c.usek(&usek(0, 3.0), Some(64.0), X96, t0 + Duration::from_secs(141));
        assert_eq!(jadra_takt(&c, true), (1, 1_000_000));
    }

    #[test]
    fn h276_zvuk_a_rezim_z_riadku_film() {
        assert!(zvuk_softverom(FILM_EAC3_VLASTNY));
        assert!(zvuk_softverom("FILM verzia=1 dekoder_zvuku=vonkajsi"));
        assert!(!zvuk_softverom(&priechod()));
        assert!(!zvuk_softverom("FILM verzia=1 zvuk_kodek=- kanaly=- dekoder_zvuku=-"));
        assert!(!zvuk_softverom("FILM verzia=1 dekoder=meson-vdec"));
        assert_eq!(rezim_z_riadku(FILM_EAC3_VLASTNY), Some((1920, 1080, 24.0)));
        assert_eq!(rezim_z_riadku("FILM rezim=1920x1080@23.976"), Some((1920, 1080, 23.976)));
        assert_eq!(rezim_z_riadku("FILM rezim=1920x1080@50.000"), Some((1920, 1080, 50.0)));
        assert_eq!(rezim_z_riadku("FILM rezim=-"), None);
        assert_eq!(rezim_z_riadku("FILM rezim=1920x1080@x"), None);
        assert_eq!(rezim_z_riadku("FILM dekoder=meson-vdec"), None);
        // H305: video 4K – takt VPU ostáva plný (rezim_filmu None)
        assert!(video_nad_1080("3840x2160") && !video_nad_1080("1920x1080") && !video_nad_1080("-"));
        // režim bežiaceho filmu pre takt VPU; po konci filmu nie
        let mut c = ChladnePrehravanie::nove(&TAKTY_02, 4, true).unwrap();
        let t0 = Instant::now();
        assert_eq!(c.rezim_filmu(), None);
        c.riadok(FILM_EAC3_VLASTNY, Some(55.0), X96, t0);
        assert_eq!(c.rezim_filmu(), Some((1920, 1080, 24.0)));
        let film_50 = priechod().replace("rezim=1920x1080@24.000", "rezim=1920x1080@50.000");
        c.riadok(&film_50, Some(55.0), X96, t0 + Duration::from_secs(5));
        assert_eq!(c.rezim_filmu(), Some((1920, 1080, 50.0)));
        c.riadok("film (A6): FILM_VYSLEDOK cas_s=30", Some(55.0), X96, t0 + Duration::from_secs(30));
        assert_eq!(c.rezim_filmu(), None);
    }

    #[test]
    fn h276_doska_bez_vypinania_jadier_bez_zmeny() {
        // RPi 3 (jadrá sa vypnúť nedajú – R194): chladné prehrávanie má všetky jadrá, zvuk procesorom nič nemení
        let mut c = ChladnePrehravanie::nove(&[600_000, 1_400_000], 4, false).unwrap();
        let r = c.riadok(
            FILM_EAC3_VLASTNY.replace("meson-vdec", "bcm2835-codec").as_str(),
            Some(58.0),
            X96,
            Instant::now(),
        );
        assert!(r.is_some_and(|r| !r.contains("zvuk dekóduje procesor")));
        let u = c.obmedz(urovne(&[600_000, 1_400_000], 4)[0], true);
        assert_eq!(u.jadra, 1, "núdza na doske bez vypínania: regulátor rozhoduje sám");
    }
}

/// H281: strop na energeticky najúčinnejšom takte.
#[cfg(test)]
mod skusky_najucinnejsieho_taktu {
    use super::*;

    const S905X3: [u32; 8] =
        [1_000_000, 1_200_000, 1_404_000, 1_500_000, 1_608_000, 1_704_000, 1_800_000, 1_908_000];

    fn u(jadra: u32, takt_khz: u32) -> Uroven {
        Uroven { jadra, takt_khz, prikon: 1.0, vykon: 1.0 }
    }

    #[test]
    fn h281_najucinnejsi_takt_1608_mimo_odozvy() {
        // Domov na pozadí (plagáty): 4 jadrá 1908 MHz → 1608 MHz, jadrá ostávajú
        let k = strop_najucinnejsieho_taktu(u(4, 1_908_000), &S905X3, 4, 30.0);
        assert_eq!((k.jadra, k.takt_khz), (4, 1_608_000));
        // príkon podľa modelu úrovní (napätie 0,8 + 0,2 · f) – nižší ako na 1908 MHz
        assert!(k.prikon < 0.8 && k.prikon > 0.75, "{}", k.prikon);
        assert!((k.vykon - 1_608_000.0 / 1_908_000.0).abs() < 1e-9);
        // odozva na kláves: 2 s plný takt
        assert_eq!(strop_najucinnejsieho_taktu(u(4, 1_908_000), &S905X3, 4, 0.5).takt_khz, 1_908_000);
        assert_eq!(strop_najucinnejsieho_taktu(u(4, 1_908_000), &S905X3, 4, 2.0).takt_khz, 1_608_000);
        // regulátor chce menej → jeho úroveň platí
        assert_eq!(strop_najucinnejsieho_taktu(u(2, 1_200_000), &S905X3, 4, 99.0), u(2, 1_200_000));
        assert_eq!(strop_najucinnejsieho_taktu(u(1, 1_608_000), &S905X3, 4, 99.0), u(1, 1_608_000));
        // doska bez DVFS, neznáme takty
        assert_eq!(strop_najucinnejsieho_taktu(u(4, 0), &S905X3, 4, 99.0), u(4, 0));
        assert_eq!(strop_najucinnejsieho_taktu(u(4, 1_908_000), &[], 4, 99.0), u(4, 1_908_000));
        assert_eq!(
            strop_najucinnejsieho_taktu(u(4, 1_908_000), &[1_800_000, 1_908_000], 4, 99.0),
            u(4, 1_908_000)
        );
        // 1704 a 1800 MHz tiež na 1608 MHz
        assert_eq!(strop_najucinnejsieho_taktu(u(3, 1_800_000), &S905X3, 4, 10.0).takt_khz, 1_608_000);
    }
}

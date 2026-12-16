//! **H287 – plánovanie práce podľa tepla (predchladenie)** – vlákno A, 16. 12. 2026 (vlastník 12:36: „spusť nového
//! pomocníka na predchladenie“; návrh dvojice H282 + H283, opatrenie 1 celostnej analýzy tepla).
//!
//! **Prečo [F]:** krabička má tepelnú pamäť ~14 min (τ ≈ 840 s, H133). Dňa 14. 12. na 02 X96 Max Plus pri 5 filmoch
//! za 13 min štartoval každý ďalší film teplejší: 52,6 → 56,9 → 61,2 → 63,8 → 68,5 °C; strážca potom pustil 1 jadro
//! a vypadlo 66 snímok (H276). **Príčina je v Domove medzi filmami, následok v prehrávači.**
//!
//! **Čo robí** (biológia: predvídavá termoregulácia; sonda Mars 2020: práca a odpočinok podľa tepla – H283):
//! - **po skončení filmu** sa práca Domova na pozadí, ktorú používateľ nevidí (S3: výťah verejných zoznamov, zber
//!   Náhodného výberu, párovanie s knižnicou; plagáty: predčítanie a „z karty vopred“), **odloží** – kým čip
//!   nevychladne na [`PRAH_NAD_CIELOM`] nad cieľ strážcu alebo neuplynie [`LEHOTA_CHLADENIA`]; potom ide **v dávkach**
//!   ([`DAVKA_PRACA`] práca, [`DAVKA_ODPOCINOK`] odpočinok, spolu [`DAVKY_TRVANIE`]) a dávka sa otvorí, len kým
//!   teplota nie je o [`DAVKY_NAD_STARTOM`] vyššie ako na začiatku dávok;
//! - **pri otvorení detailu filmu** (človek sa chystá pustiť film) sa práca na pozadí hneď zastaví na
//!   [`DETAIL_LEHOTA`] (alebo do štartu filmu) – film štartuje z čo najchladnejšieho stavu;
//! - počas filmu práca na pozadí stojí (ako doteraz – S3 aj plagáty ju vo filme nerobia);
//! - **nič, čo človek vidí, sa neodkladá**: plagáty na obrazovke, otvorenie S3, detail, Prehrať, mazanie Obľúbených,
//!   denník pre zberač (vlastník ho číta naživo) – a **takt procesora sa nemení** (strážca H281 – 1608 MHz okrem 2 s
//!   po klávese – ostáva, nič sa nezvyšuje).
//!
//! **Ako sa to dozvie Domov** (samostatný proces `klic --tv`): správca systému (proces 1 – vidí film z Domova, z USB
//! kľúča aj hybrid, teplotu strážcu a píše denník) zapíše súbor [`SUBOR`] v pamäti RAM (`drz <epizóda>`), kým má práca
//! na pozadí čakať, a zmaže ho, keď smie ísť (ako „umelý hormón“ celostnej analýzy – spoločná tepelná rezerva v
//! `/run`). Domov ho číta najviac raz za [`OBNOVA_CITANIA`] ([`drzi`]); odloženie práce a otvorenie detailu ohlási
//! riadkom na štandardný výstup ([`riadok_odkladu`], [`RIADOK_DETAIL`]) – správca ich započíta do denníka.
//!
//! **Denník** (riadky `PREDCHLADENIE …`, [`Predchladenie::krok`]): začiatok po filme, uvoľnenie (dávky), koniec
//! (teplota na začiatku a na konci, koľko a čo sa odložilo, ako dlho) a **pri štarte každého filmu** teplota štartu
//! a čas od konca predošlého filmu – **aj pri `predchladenie=nie`** (porovnanie A/B dvoch večerov).
//!
//! **Prepínač:** `predchladenie=nie` v SKLENIK.TXT (novinka bez šablóny, predvolene zapnutá).
//!
//! **Model [H]:** 1 W ≈ 15–16 °C, τ ≈ 840 s (H133). Dávka 30 s ≪ τ: krátka špička krabičku neohreje (+0,5 W počas
//! 30 s ≈ +0,3 °C na doske), dlhá práca áno; dávky 1 : 2 znížia priemerný príkon práce na pozadí na tretinu.

use std::path::Path;
use std::time::{Duration, Instant};

/// Súbor v pamäti RAM: existuje = práca Domova na pozadí čaká (obsah `drz <epizóda>`).
pub const SUBOR: &str = "/run/sklenik/predchladenie";
/// Po konci filmu sa drží najviac toľko (≈ 0,7 τ – doska za ten čas stratí asi polovicu rozdielu oproti Domovu [H]).
pub const LEHOTA_CHLADENIA: Duration = Duration::from_secs(600);
/// Skôr sa pustí, keď je čip na cieli strážcu + toľko °C alebo nižšie (02 X96: 57 °C; 01 C4: 62 °C).
pub const PRAH_NAD_CIELOM: f64 = 2.0;
/// Dávky: práca toľko …
pub const DAVKA_PRACA: Duration = Duration::from_secs(30);
/// … potom odpočinok toľko (pomer 1 : 2).
pub const DAVKA_ODPOCINOK: Duration = Duration::from_secs(60);
/// Dávky trvajú toľko, potom práca na pozadí ide ako doteraz (jej vlastné brzdy – teplo, pokoj, film – platia ďalej).
pub const DAVKY_TRVANIE: Duration = Duration::from_secs(600);
/// Dávka sa otvorí len pri teplote najviac o toľko °C vyššej ako na začiatku dávok (práca nesmie krabičku ohriať).
pub const DAVKY_NAD_STARTOM: f64 = 1.0;
/// Po otvorení detailu filmu sa drží toľko (alebo do štartu filmu).
pub const DETAIL_LEHOTA: Duration = Duration::from_secs(180);
/// Domov číta [`SUBOR`] najviac raz za toľko (jeden malý súbor v RAM).
pub const OBNOVA_CITANIA: Duration = Duration::from_secs(1);
/// Vlákno S3 sa pri odložení znova pozrie o toľko (budenie len pri čakajúcej práci).
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
pub const ZNOVA_O: Duration = Duration::from_secs(10);

/// Riadok Domova pre správcu: otvorený detail filmu.
pub const RIADOK_DETAIL: &str = "PREDCHLADENIE detail";
/// Začiatok riadku Domova: odložená práca (`PREDCHLADENIE odklad <druh>`).
const RIADOK_ODKLAD: &str = "PREDCHLADENIE odklad ";

/// Druh odloženej práce na pozadí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    /// H212: výťah verejných tematických zoznamov S3
    Vytah,
    /// H172: zber Náhodného výberu S3 (zásobník na pozadí)
    Zber,
    /// H214: párovanie verejných zoznamov s knižnicou
    Parovanie,
    /// H58/H65: plagáty – predčítanie a z karty do RAM vopred
    Plagaty,
}

const DRUHY: [Druh; 4] = [Druh::Vytah, Druh::Zber, Druh::Parovanie, Druh::Plagaty];

impl Druh {
    pub fn slovo(self) -> &'static str {
        match self {
            Druh::Vytah => "vytah",
            Druh::Zber => "zber",
            Druh::Parovanie => "parovanie",
            Druh::Plagaty => "plagaty",
        }
    }

    fn bit(self) -> u8 {
        1 << (self as u8)
    }

    fn zo_slova(s: &str) -> Option<Druh> {
        DRUHY.into_iter().find(|d| d.slovo() == s)
    }
}

/// Udalosť z Domova (riadok štandardného výstupu procesu `klic --tv`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Udalost {
    /// otvorený detail filmu
    Detail,
    /// práca na pozadí sa odložila (raz za epizódu a druh)
    Odklad(Druh),
}

/// Riadok Domova → udalosť (iný riadok `None`).
pub fn udalost_z_riadku(r: &str) -> Option<Udalost> {
    let r = r.trim();
    if r == RIADOK_DETAIL {
        return Some(Udalost::Detail);
    }
    r.strip_prefix(RIADOK_ODKLAD).and_then(|d| Druh::zo_slova(d.trim())).map(Udalost::Odklad)
}

/// Riadok Domova pre odloženú prácu.
pub fn riadok_odkladu(d: Druh) -> String {
    format!("{RIADOK_ODKLAD}{}", d.slovo())
}

// ---------------------------------------------------------------- Domov (proces `klic --tv`)

/// Obsah [`SUBOR`] → epizóda držania (`None` = nedrží sa).
pub fn epizoda_v(cesta: &Path) -> Option<u32> {
    let t = std::fs::read_to_string(cesta).ok()?;
    t.trim().strip_prefix("drz").map(|n| n.trim().parse().unwrap_or(0))
}

/// Posledné čítanie [`SUBOR`] (čas, epizóda) a ohlásené odklady (epizóda, bity druhov).
struct Pamat {
    citane: Option<(Instant, Option<u32>)>,
    ohlasene: Ohlasene,
}

static PAMAT: std::sync::Mutex<Pamat> =
    std::sync::Mutex::new(Pamat { citane: None, ohlasene: Ohlasene { epizoda: None, bity: 0 } });

/// **Domov:** má práca na pozadí čakať? Najviac jedno čítanie súboru za [`OBNOVA_CITANIA`].
pub fn drzi() -> bool {
    epizoda().is_some()
}

fn epizoda() -> Option<u32> {
    let mut p = PAMAT.lock().unwrap_or_else(|e| e.into_inner());
    let teraz = Instant::now();
    match p.citane {
        Some((kedy, e)) if teraz.saturating_duration_since(kedy) < OBNOVA_CITANIA => e,
        _ => {
            let e = epizoda_v(Path::new(SUBOR));
            p.citane = Some((teraz, e));
            e
        }
    }
}

/// Ktoré odklady už Domov v epizóde ohlásil (riadok raz za epizódu a druh).
#[derive(Debug, Default)]
struct Ohlasene {
    epizoda: Option<u32>,
    bity: u8,
}

impl Ohlasene {
    /// `true` = v tejto epizóde prvý odklad tohto druhu (ohlásiť).
    fn prvy(&mut self, epizoda: u32, d: Druh) -> bool {
        if self.epizoda != Some(epizoda) {
            self.epizoda = Some(epizoda);
            self.bity = 0;
        }
        let novy = self.bity & d.bit() == 0;
        self.bity |= d.bit();
        novy
    }
}

/// **Domov:** práca `d` sa práve odložila – riadok správcovi raz za epizódu a druh (do denníka ho zapíše správca).
pub fn nahlas_odklad(d: Druh) {
    let Some(e) = epizoda() else { return };
    let novy = PAMAT.lock().unwrap_or_else(|e| e.into_inner()).ohlasene.prvy(e, d);
    if novy && !cfg!(test) {
        println!("{}", riadok_odkladu(d));
    }
}

/// **Domov:** otvoril sa detail filmu – riadok správcovi (zastaví prácu na pozadí na [`DETAIL_LEHOTA`]).
pub fn nahlas_detail() {
    if !cfg!(test) {
        println!("{RIADOK_DETAIL}");
    }
}

// ---------------------------------------------------------------- správca systému (proces 1)

/// **Správca:** zapíše (`Some(epizóda)`) alebo zmaže (`None`) súbor držania. Chyba = nedrží sa (práca ide ako doteraz).
pub fn zapis_v(cesta: &Path, drz: Option<u32>) -> std::io::Result<()> {
    match drz {
        Some(e) => {
            if let Some(d) = cesta.parent() {
                std::fs::create_dir_all(d)?;
            }
            std::fs::write(cesta, format!("drz {e}\n"))
        }
        None => match std::fs::remove_file(cesta) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

/// Fáza automatu.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Faza {
    /// bez obmedzenia
    Volno,
    /// film beží (práca na pozadí stojí)
    Film,
    /// po filme – drží sa, kým čip nevychladne alebo neuplynie lehota
    Chladenie { od: Instant },
    /// práca v dávkach (práca – odpočinok)
    Davky { od: Instant, teplota: Option<f64> },
}

/// Štatistika od konca filmu (do denníka).
#[derive(Debug, Clone, Default)]
struct Cyklus {
    /// koniec filmu (čas, teplota)
    koniec_filmu: Option<(Instant, Option<f64>)>,
    /// uvoľnenie do dávok (čas, teplota, dôvod)
    uvolnene: Option<(Instant, Option<f64>, &'static str)>,
    /// posledný otvorený detail (čas, teplota)
    detail: Option<(Instant, Option<f64>)>,
    /// odložené druhy (bity [`Druh`]) a počet odkladov (druh × epizóda)
    druhy: u8,
    odkladov: u32,
    /// čas, keď práca na pozadí stála (mimo filmu)
    drzane: Duration,
}

impl Cyklus {
    fn odlozene(&self) -> String {
        let v: Vec<&str> = DRUHY.into_iter().filter(|d| self.druhy & d.bit() != 0).map(Druh::slovo).collect();
        if v.is_empty() { "-".into() } else { v.join(",") }
    }
}

/// Výsledok kroku: držať prácu na pozadí (`Some(epizóda)`) a riadky do denníka.
#[derive(Debug, Default, PartialEq)]
pub struct Krok {
    pub drzat: Option<u32>,
    pub riadky: Vec<String>,
}

/// **Správca:** automat predchladenia (čas zvonka – skúšky s falošnými hodinami).
#[derive(Debug)]
pub struct Predchladenie {
    /// cieľ strážcu (°C) – prah = cieľ + [`PRAH_NAD_CIELOM`]
    ciel: f64,
    faza: Faza,
    film: bool,
    cyklus: Cyklus,
    /// posledné otvorenie detailu (držanie [`DETAIL_LEHOTA`])
    detail: Option<Instant>,
    /// číslo epizódy držania (rastie pri každom začiatku držania)
    epizoda: u32,
    drzi: bool,
    posledny: Option<Instant>,
    /// posledná známa teplota
    teplota: Option<f64>,
}

fn c(t: Option<f64>) -> String {
    t.map_or("-".into(), |t| format!("{t:.1}"))
}

fn s(d: Duration) -> u64 {
    d.as_secs()
}

impl Predchladenie {
    pub fn nove(ciel: f64) -> Predchladenie {
        Predchladenie {
            ciel,
            faza: Faza::Volno,
            film: false,
            cyklus: Cyklus::default(),
            detail: None,
            epizoda: 0,
            drzi: false,
            posledny: None,
            teplota: None,
        }
    }

    /// Prah skoršieho uvoľnenia (°C).
    pub fn prah(&self) -> f64 {
        self.ciel + PRAH_NAD_CIELOM
    }

    /// Udalosť z Domova (detail, odklad).
    pub fn udalost(&mut self, u: Udalost, teraz: Instant) {
        match u {
            Udalost::Detail => {
                self.detail = Some(teraz);
                self.cyklus.detail = Some((teraz, self.teplota));
            }
            Udalost::Odklad(d) => {
                self.cyklus.druhy |= d.bit();
                self.cyklus.odkladov += 1;
            }
        }
    }

    /// Riadok konca predchladenia (súhrn).
    fn riadok_konca(&self, teraz: Instant, dovod: &str) -> String {
        let k = &self.cyklus;
        let (od, t0) = k.koniec_filmu.unwrap_or((teraz, None));
        let (uvolnene, t_uvol) = match k.uvolnene {
            Some((_, t, d)) => (d, t),
            None => ("-", None),
        };
        format!(
            "PREDCHLADENIE koniec dovod={dovod} teplota_zaciatok={} teplota_uvolnenia={} teplota_koniec={} \
             zmena_c={} drzane_s={} trvanie_s={} uvolnene={uvolnene} odlozene={} odkladov={}",
            c(t0),
            c(t_uvol),
            c(self.teplota),
            match (t0, self.teplota) {
                (Some(a), Some(b)) => format!("{:+.1}", b - a),
                _ => "-".into(),
            },
            s(k.drzane),
            s(teraz.saturating_duration_since(od)),
            k.odlozene(),
            k.odkladov,
        )
    }

    /// Krok správcu (každý krok strážcu): teplota čipu, beží film (Domov, USB, hybrid), prepínač.
    pub fn krok(&mut self, teraz: Instant, teplota: Option<f64>, film: bool, zapnute: bool) -> Krok {
        let mut riadky = Vec::new();
        if teplota.is_some() {
            self.teplota = teplota;
        }
        if self.drzi
            && !self.film
            && let Some(p) = self.posledny
        {
            self.cyklus.drzane += teraz.saturating_duration_since(p);
        }
        self.posledny = Some(teraz);
        let po_filme = matches!(self.faza, Faza::Chladenie { .. } | Faza::Davky { .. });

        // štart filmu: súhrn predošlého predchladenia a teplota štartu (aj pri vypnutom – porovnanie A/B)
        if film && !self.film {
            if po_filme {
                riadky.push(self.riadok_konca(teraz, "film"));
            }
            let k = &self.cyklus;
            let (od_konca, t_konca) = match k.koniec_filmu {
                Some((t, tep)) => (s(teraz.saturating_duration_since(t)).to_string(), tep),
                None => ("-".into(), None),
            };
            let (detail_s, t_detail) = match k.detail {
                Some((t, tep)) => (s(teraz.saturating_duration_since(t)).to_string(), tep),
                None => ("-".into(), None),
            };
            riadky.push(format!(
                "PREDCHLADENIE film teplota={} predchladenie={} od_konca_filmu_s={od_konca} teplota_konca_filmu={} \
                 zmena_c={} drzane_s={} odlozene={} odkladov={} detail_pred_s={detail_s} teplota_detail={}",
                c(self.teplota),
                if zapnute { "ano" } else { "nie" },
                c(t_konca),
                match (t_konca, self.teplota) {
                    (Some(a), Some(b)) => format!("{:+.1}", b - a),
                    _ => "-".into(),
                },
                s(k.drzane),
                k.odlozene(),
                k.odkladov,
                c(t_detail),
            ));
            self.faza = Faza::Film;
            self.detail = None;
        }
        // koniec filmu: nový cyklus (štatistika do ďalšieho štartu)
        if !film && self.film {
            self.cyklus = Cyklus { koniec_filmu: Some((teraz, self.teplota)), ..Cyklus::default() };
            self.detail = None;
            if zapnute {
                self.faza = Faza::Chladenie { od: teraz };
                riadky.push(format!(
                    "PREDCHLADENIE zaciatok teplota={} prah={:.1} lehota_s={} davky={}+{}s davky_s={}",
                    c(self.teplota),
                    self.prah(),
                    s(LEHOTA_CHLADENIA),
                    s(DAVKA_PRACA),
                    s(DAVKA_ODPOCINOK),
                    s(DAVKY_TRVANIE),
                ));
            } else {
                self.faza = Faza::Volno;
            }
        }
        self.film = film;

        // prepínač vypnutý počas predchladenia
        if !zapnute && matches!(self.faza, Faza::Chladenie { .. } | Faza::Davky { .. }) {
            riadky.push(self.riadok_konca(teraz, "vypnute"));
            self.faza = Faza::Volno;
        }
        // chladenie → dávky (prah alebo lehota)
        if let Faza::Chladenie { od } = self.faza {
            let dovod = if self.teplota.is_some_and(|t| t <= self.prah()) {
                Some("prah")
            } else if teraz.saturating_duration_since(od) >= LEHOTA_CHLADENIA {
                Some("lehota")
            } else {
                None
            };
            if let Some(d) = dovod {
                self.cyklus.uvolnene = Some((teraz, self.teplota, d));
                self.faza = Faza::Davky { od: teraz, teplota: self.teplota };
                riadky.push(format!(
                    "PREDCHLADENIE davky dovod={d} teplota={} po_s={} odlozene={} odkladov={}",
                    c(self.teplota),
                    s(teraz.saturating_duration_since(od)),
                    self.cyklus.odlozene(),
                    self.cyklus.odkladov,
                ));
            }
        }
        // dávky → koniec
        if let Faza::Davky { od, .. } = self.faza
            && teraz.saturating_duration_since(od) >= DAVKY_TRVANIE
        {
            riadky.push(self.riadok_konca(teraz, "hotovo"));
            self.faza = Faza::Volno;
        }

        let drzat = zapnute && (self.drzi_faza(teraz) || self.drzi_detail(teraz));
        if drzat && !self.drzi {
            self.epizoda = self.epizoda.wrapping_add(1);
        }
        self.drzi = drzat;
        Krok { drzat: drzat.then_some(self.epizoda), riadky }
    }

    fn drzi_detail(&self, teraz: Instant) -> bool {
        self.detail.is_some_and(|d| teraz.saturating_duration_since(d) < DETAIL_LEHOTA)
    }

    fn drzi_faza(&self, teraz: Instant) -> bool {
        match self.faza {
            Faza::Volno => false,
            Faza::Film | Faza::Chladenie { .. } => true,
            Faza::Davky { od, teplota } => {
                let cyklus = DAVKA_PRACA + DAVKA_ODPOCINOK;
                let v_cykle = teraz.saturating_duration_since(od).as_millis() % cyklus.as_millis();
                let praca = v_cykle < DAVKA_PRACA.as_millis();
                let teplo =
                    matches!((teplota, self.teplota), (Some(a), Some(b)) if b > a + DAVKY_NAD_STARTOM);
                !praca || teplo
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const CIEL: f64 = 55.0;

    fn sek(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    /// Film → koniec pri 66,8 °C → drží sa; prah (57 °C) skôr ako lehota → dávky 30 s práca / 60 s odpočinok.
    #[test]
    fn h287_po_filme_drzi_do_prahu_potom_davky() {
        let t0 = Instant::now();
        let mut p = Predchladenie::nove(CIEL);
        assert_eq!(p.krok(t0, Some(60.0), false, true).drzat, None, "bez filmu nič");
        let k = p.krok(t0 + sek(1), Some(60.0), true, true);
        assert!(k.drzat.is_some(), "počas filmu práca na pozadí stojí");
        assert!(
            k.riadky[0].starts_with("PREDCHLADENIE film teplota=60.0 predchladenie=ano od_konca_filmu_s=-")
        );
        let k = p.krok(t0 + sek(100), Some(66.8), false, true);
        assert!(k.drzat.is_some());
        assert!(
            k.riadky[0].starts_with("PREDCHLADENIE zaciatok teplota=66.8 prah=57.0 lehota_s=600"),
            "{k:?}"
        );
        // Domov odložil výťah a plagáty
        p.udalost(Udalost::Odklad(Druh::Vytah), t0 + sek(150));
        p.udalost(Udalost::Odklad(Druh::Plagaty), t0 + sek(160));
        assert!(p.krok(t0 + sek(300), Some(60.0), false, true).drzat.is_some(), "nad prahom drží");
        let k = p.krok(t0 + sek(400), Some(57.0), false, true);
        assert_eq!(k.riadky.len(), 1, "{k:?}");
        assert_eq!(
            k.riadky[0],
            "PREDCHLADENIE davky dovod=prah teplota=57.0 po_s=300 odlozene=vytah,plagaty odkladov=2"
        );
        assert_eq!(k.drzat, None, "dávka práce hneď");
        assert_eq!(p.krok(t0 + sek(429), Some(57.2), false, true).drzat, None, "práca 30 s");
        assert!(p.krok(t0 + sek(431), Some(57.2), false, true).drzat.is_some(), "odpočinok");
        assert!(p.krok(t0 + sek(489), Some(57.2), false, true).drzat.is_some(), "odpočinok 60 s");
        assert_eq!(p.krok(t0 + sek(491), Some(57.2), false, true).drzat, None, "ďalšia dávka");
    }

    /// Lehota: X96 pri TV pod 57 °C nevychladne – po 10 min dávky aj tak (práca nesmie čakať naveky).
    #[test]
    fn h287_lehota_a_koniec_davok() {
        let t0 = Instant::now();
        let mut p = Predchladenie::nove(CIEL);
        p.krok(t0, Some(66.0), true, true);
        p.krok(t0 + sek(10), Some(67.0), false, true);
        assert!(p.krok(t0 + sek(609), Some(61.0), false, true).drzat.is_some());
        let k = p.krok(t0 + sek(610), Some(61.0), false, true);
        assert!(k.riadky[0].starts_with("PREDCHLADENIE davky dovod=lehota teplota=61.0 po_s=600"), "{k:?}");
        assert_eq!(k.drzat, None);
        // dávka sa neotvorí, keď je o viac ako 1 °C teplejšie ako na začiatku dávok
        assert!(p.krok(t0 + sek(700), Some(62.1), false, true).drzat.is_some(), "teplo – odpočinok");
        assert_eq!(p.krok(t0 + sek(701), Some(61.9), false, true).drzat, None, "späť pod – práca");
        // koniec dávok po 10 min → voľno, súhrn
        let k = p.krok(t0 + sek(1210), Some(58.5), false, true);
        assert_eq!(k.drzat, None);
        assert_eq!(
            k.riadky,
            vec![
                "PREDCHLADENIE koniec dovod=hotovo teplota_zaciatok=67.0 teplota_uvolnenia=61.0 teplota_koniec=58.5 \
                 zmena_c=-8.5 drzane_s=601 trvanie_s=1200 uvolnene=lehota odlozene=- odkladov=0"
                    .to_string()
            ]
        );
        assert_eq!(p.krok(t0 + sek(1300), Some(58.0), false, true).drzat, None, "voľno");
    }

    /// Detail filmu zastaví prácu hneď (aj vo voľne), najviac 3 min; štart filmu – riadok s teplotou štartu.
    #[test]
    fn h287_detail_a_dalsi_film() {
        let t0 = Instant::now();
        let mut p = Predchladenie::nove(CIEL);
        p.krok(t0, Some(66.0), true, true);
        p.krok(t0 + sek(1), Some(66.0), false, true);
        // po lehote a dávkach voľno
        p.krok(t0 + sek(601), Some(60.0), false, true);
        p.krok(t0 + sek(1201), Some(59.0), false, true);
        assert_eq!(p.krok(t0 + sek(1300), Some(59.0), false, true).drzat, None);
        p.udalost(Udalost::Detail, t0 + sek(1301));
        let e = p.krok(t0 + sek(1302), Some(58.8), false, true).drzat;
        assert!(e.is_some(), "detail – drží hneď");
        assert_eq!(p.krok(t0 + sek(1480), Some(58.8), false, true).drzat, e, "tá istá epizóda");
        assert_eq!(p.krok(t0 + sek(1482), Some(58.8), false, true).drzat, None, "po 3 min bez filmu voľno");
        p.udalost(Udalost::Detail, t0 + sek(1500));
        let k = p.krok(t0 + sek(1525), Some(58.6), true, true);
        assert!(k.drzat.is_some_and(|n| n > e.unwrap()), "nová epizóda");
        assert_eq!(
            k.riadky,
            vec![
                "PREDCHLADENIE film teplota=58.6 predchladenie=ano od_konca_filmu_s=1524 teplota_konca_filmu=66.0 \
                 zmena_c=-7.4 drzane_s=780 odlozene=- odkladov=0 detail_pred_s=25 teplota_detail=58.8"
                    .to_string()
            ]
        );
    }

    /// Séria filmov: ďalší film počas chladenia – súhrn `dovod=film` a riadok štartu.
    #[test]
    fn h287_dalsi_film_pocas_chladenia() {
        let t0 = Instant::now();
        let mut p = Predchladenie::nove(CIEL);
        p.krok(t0, Some(60.0), true, true);
        p.krok(t0 + sek(120), Some(64.0), false, true);
        p.udalost(Udalost::Odklad(Druh::Zber), t0 + sek(130));
        let k = p.krok(t0 + sek(300), Some(61.5), true, true);
        assert_eq!(k.riadky.len(), 2, "{k:?}");
        assert!(k.riadky[0].starts_with(
            "PREDCHLADENIE koniec dovod=film teplota_zaciatok=64.0 teplota_uvolnenia=- teplota_koniec=61.5 \
             zmena_c=-2.5 drzane_s=180 trvanie_s=180 uvolnene=- odlozene=zber odkladov=1"
        ));
        assert!(
            k.riadky[1].starts_with("PREDCHLADENIE film teplota=61.5 predchladenie=ano od_konca_filmu_s=180")
        );
        assert!(k.drzat.is_some(), "film – stojí");
    }

    /// `predchladenie=nie`: nikdy nedrží, ale riadok štartu filmu ostáva (porovnanie A/B); vypnutie počas chladenia.
    #[test]
    fn h287_vypnute() {
        let t0 = Instant::now();
        let mut p = Predchladenie::nove(CIEL);
        assert_eq!(p.krok(t0, Some(60.0), true, false).drzat, None);
        let k = p.krok(t0 + sek(60), Some(66.0), false, false);
        assert_eq!(k, Krok::default(), "bez začiatku");
        p.udalost(Udalost::Detail, t0 + sek(100));
        assert_eq!(p.krok(t0 + sek(101), Some(64.0), false, false).drzat, None, "ani detail");
        let k = p.krok(t0 + sek(400), Some(62.0), true, false);
        assert!(k.riadky[0].starts_with(
            "PREDCHLADENIE film teplota=62.0 predchladenie=nie od_konca_filmu_s=340 teplota_konca_filmu=66.0 zmena_c=-4.0"
        ));
        // zapnuté → vypnuté uprostred chladenia
        p.krok(t0 + sek(500), Some(66.0), false, true);
        let k = p.krok(t0 + sek(520), Some(65.0), false, false);
        assert!(k.riadky[0].starts_with("PREDCHLADENIE koniec dovod=vypnute"), "{k:?}");
        assert_eq!(k.drzat, None);
    }

    /// Riadky Domova ↔ udalosti; odklad sa ohlási raz za epizódu a druh.
    #[test]
    fn h287_riadky_domova_a_ohlasenie() {
        assert_eq!(udalost_z_riadku("PREDCHLADENIE detail\r"), Some(Udalost::Detail));
        assert_eq!(
            udalost_z_riadku(&riadok_odkladu(Druh::Parovanie)),
            Some(Udalost::Odklad(Druh::Parovanie))
        );
        assert_eq!(udalost_z_riadku("PREDCHLADENIE odklad nieco"), None);
        assert_eq!(udalost_z_riadku("PREDCHLADENIE koniec dovod=film"), None);
        let mut o = Ohlasene::default();
        assert!(o.prvy(1, Druh::Vytah));
        assert!(!o.prvy(1, Druh::Vytah), "druhýkrát nie");
        assert!(o.prvy(1, Druh::Plagaty), "iný druh áno");
        assert!(o.prvy(2, Druh::Vytah), "nová epizóda áno");
    }

    /// Súbor držania: zápis `drz N`, čítanie epizódy, zmazanie (aj keď nie je).
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h287_subor_drzania() {
        let d = std::env::temp_dir().join(format!("h287-predchladenie-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let c = d.join("sklenik").join("predchladenie");
        assert_eq!(epizoda_v(&c), None);
        zapis_v(&c, Some(7)).unwrap();
        assert_eq!(epizoda_v(&c), Some(7));
        zapis_v(&c, None).unwrap();
        assert_eq!(epizoda_v(&c), None);
        zapis_v(&c, None).unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }
}

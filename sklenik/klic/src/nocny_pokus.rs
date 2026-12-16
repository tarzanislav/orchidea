//! **H284 (A, 16. 12. 2026): NOČNÝ TEPELNÝ POKUS** – návrh H281 (kap. 7 správy `h281-chlad.md`) na rámci tepelného
//! pokusu R160 (`chlad::odhad_ustalenej`). TV krabička v noci, keď ju nikto nepoužíva, porovná **jedno opatrenie**
//! (stav B) s pôvodným stavom (A) a ráno je v zberači **zmeraný** účinok v °C – merania rozhodnú, čo ostane.
//!
//! - **Okno 01:30–05:30 miestneho času** (SEČ/SELČ podľa smernice EÚ 2000/84/ES – `orchidea_lokalizacia::kalendar`),
//!   fázy **A B B A A B B A** po 30 min. Poradie ABBA má rovnaký stredný čas fáz A aj B – lineárny posun teploty
//!   izby sa odčíta sám (klasický vyvážený návrh pokusu; H281 kap. 7).
//! - Z každej fázy sa **prvých 10 min zahodí** (čip τ ≈ 1 min, doska τ ≈ 14 min – H133); z posledných 20 min sa
//!   počíta priemer, z celej fázy odhad ustálenej teploty modelom ohrevu (R160).
//! - **Účinok = B − A** metódou najmenších štvorcov s lineárnym posunom (T = c + d·i + δ·B, i = poradie fázy);
//!   neistota (jedna smerodajná odchýlka δ) zo zvyškov modelu. Pri ABBA je δ zhodou rozdiel priemerov B a A.
//! - Riadky: každú minútu `NOCNY_POKUS faza=3/8 …`, na konci `NOCNY_POKUS_VYSLEDOK … ucinok_c=-0.42±0.08 …`.
//! - **Bezpečnosť:** kláves aj CEC (nečinnosť pod 30 min), film, hybrid, prebudený obraz, iné meranie, núdza strážcu,
//!   neznáma teplota, teplota ≥ cieľ + 3 °C (58 °C) alebo porucha zásahu → **hneď stav A (pôvodný) a koniec**
//!   (`rusene=1 dovod=…`). Tá istá noc sa už nezopakuje.
//!
//! Čistá logika (čas, teplota a stav krabičky prichádzajú zvonka) – skúša sa na každom systéme. Zásahy do hardvéru
//! (len pevný zoznam, vždy s návratom pôvodného stavu) sú v `nocny_zasah.rs` (Linux).

use crate::chlad::odhad_ustalenej;

/// Opatrenie, ktoré nočný pokus meria (jedno za noc). Čo je A a B – [`Opatrenie::popis`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opatrenie {
    /// Ethernet: A = 100 Mb/s, B = 1000 Mb/s – kábel zapojený, čip siete bdie po celý pokus.
    Siet,
    /// Strop procesora: A = 1608 MHz, B = 1908 MHz pri riadenej záťaži dvoch vlákien (meria H281 ab83a8e4).
    TaktCpu,
    /// Pamäť DDR: kopírovanie 300 MB/s jedným vláknom pri 1000 MHz – A v medzipamäti, B cez DDR.
    Ddr,
    /// Pamäte SRAM nepoužitých blokov VPU (ovládač `sklenik_vpu`, H281 bed98731): A = zapnuté, B = vypnuté.
    PamatVpu,
}

impl Opatrenie {
    pub const VSETKY: [Opatrenie; 4] =
        [Opatrenie::Siet, Opatrenie::TaktCpu, Opatrenie::Ddr, Opatrenie::PamatVpu];

    /// Kód v SKLENIK.TXT (`nocny_pokus=`) a v riadkoch.
    pub fn kod(self) -> &'static str {
        match self {
            Opatrenie::Siet => "siet",
            Opatrenie::TaktCpu => "takt_cpu",
            Opatrenie::Ddr => "ddr",
            Opatrenie::PamatVpu => "pamat_vpu",
        }
    }

    pub fn z_textu(t: &str) -> Option<Opatrenie> {
        let t = t.trim().to_ascii_lowercase();
        Opatrenie::VSETKY.into_iter().find(|o| o.kod() == t)
    }

    /// Čo je stav A a B (riadok pri začiatku a v denníku).
    pub fn popis(self) -> &'static str {
        match self {
            Opatrenie::Siet => {
                "Ethernet A = 100 Mb/s, B = 1000 Mb/s (kábel, čip siete bdie, sieť podľa potreby počas pokusu stojí)"
            }
            Opatrenie::TaktCpu => {
                "strop procesora A = 1608 MHz, B = 1908 MHz, 2 jadrá, riadená záťaž 2 vlákien (dávka raz za sekundu)"
            }
            Opatrenie::Ddr => {
                "1 jadro na najnižšom takte, kopírovanie 300 MB/s: A v medzipamäti procesora, B cez pamäť DDR"
            }
            Opatrenie::PamatVpu => {
                "pamäte SRAM nepoužitých blokov VPU: A = zapnuté (pamat_vypnuta=0), B = vypnuté (1)"
            }
        }
    }

    /// Veličina, ktorú zásah meria v oboch stavoch (riadky minúty a výsledok) – overenie, že zásah naozaj platí.
    pub fn metrika(self) -> &'static str {
        match self {
            Opatrenie::Siet => "linka_mbs",
            Opatrenie::TaktCpu => "prace_ms",
            Opatrenie::Ddr => "ddr_mb_s",
            Opatrenie::PamatVpu => "pamat",
        }
    }
}

/// Stav fázy: A = pôvodný, B = s opatrením.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stav {
    A,
    B,
}

impl Stav {
    pub fn pismeno(self) -> char {
        match self {
            Stav::A => 'A',
            Stav::B => 'B',
        }
    }
}

/// Začiatok okna – sekunda miestneho dňa (01:30).
pub const ZACIATOK_OKNA_S: u32 = 90 * 60;
/// Dĺžka fázy.
pub const FAZA_S: u32 = 30 * 60;
/// Poradie fáz – vyvážené ABBA ABBA (H281 kap. 7).
pub const PORADIE: [Stav; 8] = [Stav::A, Stav::B, Stav::B, Stav::A, Stav::A, Stav::B, Stav::B, Stav::A];
/// Dĺžka okna (4 h).
pub const OKNO_S: u32 = FAZA_S * PORADIE.len() as u32;
/// Začiatok každej fázy, ktorý sa do priemeru nepočíta (ohrev/chladnutie dosky); pokus smie začať najneskôr toľko
/// po začiatku okna (zahodí sa aj tak).
pub const ZAHODIT_S: u32 = 10 * 60;
/// Nikto nestlačil nič aspoň toľko (kláves aj CEC posúvajú čas poslednej činnosti).
pub const NECINNOST_S: u64 = 30 * 60;
/// Prerušenie pri teplote cieľ strážcu + toľko (55 + 3 = 58 °C – ďaleko pod núdzou 62 a stropom 65 °C).
pub const NAD_CIELOM_C: f64 = 3.0;
/// Hodiny poskočili oproti monotónnemu času viac ako toľko (SNTP, letný čas) – fázy by nesedeli, pokus končí.
pub const SKOK_HODIN_S: f64 = 120.0;
/// Fáza platí, keď má aspoň toľko nerušených minút z 20 meraných.
pub const NAJMENEJ_MINUT: usize = 10;
/// Hodiny pred týmto časom (1. 12. 2026 0:00 UTC) nie sú nastavené zo siete – miestny čas nie je známy.
pub const NAJSKORSI_CAS_S: i64 = 1_796_083_200;
/// Prevod príkonu na teplotu podľa modelu H133 (film +15 °C pri ~0,95 W) – **[H]**, len orientačný odhad mW.
pub const MODEL_C_NA_W: f64 = 16.0;

/// Kde v okne pokusu je daný miestny čas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Poloha {
    /// Poradie noci (deň začiatku okna v miestnom čase) – každá noc sa vybaví raz.
    pub noc: i64,
    /// Fáza 0–7.
    pub faza: usize,
    /// Sekundy od začiatku fázy.
    pub v_faze_s: u32,
    /// Sekundy od začiatku okna.
    pub od_zaciatku_s: u32,
}

/// Poloha v okne: `miestne_s` = miestny čas v s od 1. 1. 1970 (SEČ/SELČ), `zaciatok_s` = sekunda dňa začiatku okna.
/// Okno môže prechádzať polnocou (noc sa ráta od dňa začiatku okna). Mimo okna `None`.
pub fn poloha(miestne_s: i64, zaciatok_s: u32) -> Option<Poloha> {
    let od = miestne_s - i64::from(zaciatok_s);
    let v_okne = od.rem_euclid(86_400) as u32;
    (v_okne < OKNO_S).then(|| Poloha {
        noc: od.div_euclid(86_400),
        faza: (v_okne / FAZA_S) as usize,
        v_faze_s: v_okne % FAZA_S,
        od_zaciatku_s: v_okne,
    })
}

/// Voľba z SKLENIK.TXT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Volba {
    Vypnuty,
    /// Opatrenie a či je predvolené (riadok `nocny_pokus=` chýba).
    Opatrenie(Opatrenie, bool),
    Neplatna(String),
}

/// **Predvolené:** na X96 Max Plus (krabička 02, S905X3) bez riadku `nocny_pokus=` beží každú noc opatrenie `siet`
/// (najmenej rušivé: mení len rýchlosť linky, nič na čipe); inde nič. `nie` vypne, `ano` = predvolené opatrenie
/// (`siet`), inak kód opatrenia.
pub fn volba(nastavenie: Option<&str>, x96: bool) -> Volba {
    match nastavenie.map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        None | Some("") if x96 => Volba::Opatrenie(Opatrenie::Siet, true),
        None | Some("") => Volba::Vypnuty,
        Some("nie" | "0" | "no" | "off") => Volba::Vypnuty,
        Some("ano" | "áno" | "1" | "yes" | "on") => Volba::Opatrenie(Opatrenie::Siet, false),
        Some(t) => Opatrenie::z_textu(t)
            .map_or_else(|| Volba::Neplatna(t.to_string()), |o| Volba::Opatrenie(o, false)),
    }
}

/// Riadok do denníka pri štarte (a pri zmene voľby).
pub fn riadok_volby(v: &Volba) -> String {
    let okno = format!(
        "okno {}–{}, A B B A A B B A po 30 min",
        hhmm(ZACIATOK_OKNA_S),
        hhmm(ZACIATOK_OKNA_S + OKNO_S)
    );
    match v {
        Volba::Vypnuty => "nočný tepelný pokus (H284): vypnutý (nocny_pokus=nie alebo nie je X96)".into(),
        Volba::Opatrenie(o, predvolene) => format!(
            "nočný tepelný pokus (H284): opatrenie {}{} – {}; {okno}; vypne nocny_pokus=nie",
            o.kod(),
            if *predvolene { " (predvolené na X96)" } else { "" },
            o.popis()
        ),
        Volba::Neplatna(t) => format!(
            "nočný tepelný pokus (H284): neznáme opatrenie „{t}“ – nebeží (siet, takt_cpu, ddr, pamat_vpu alebo nie)"
        ),
    }
}

fn hhmm(s: u32) -> String {
    let s = s % 86_400;
    format!("{:02}:{:02}", s / 3600, s / 60 % 60)
}

/// Stav krabičky v jednom kroku hlavnej slučky.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vstup {
    /// Miestny čas v s od 1970 (SEČ/SELČ); `None` = hodiny nie sú nastavené zo siete.
    pub miestne_s: Option<i64>,
    /// Monotónny čas v s (kontrola skoku hodín).
    pub mono_s: f64,
    /// Posledná teplota čipu (°C).
    pub teplota: Option<f64>,
    /// Strážca práve meral – teplota (a metrika) je nový bod krivky.
    pub nova_teplota: bool,
    /// Sekundy od posledného stlačenia (ovládač, klávesnica, CEC, film).
    pub necinnost_s: u64,
    /// Film, hybrid alebo prehrávanie v Domove.
    pub film: bool,
    /// Obraz vypnutý alebo čierny bez šetriča (nič sa nekreslí).
    pub obraz_tmavy: bool,
    /// Domov pracuje na pozadí (žiada sieť) – minúta sa nepočíta.
    pub domov_praca: bool,
    /// Iné meranie (skúšky, tepelný pokus R160, záťaž dlhého testu) – pokus nezačne / skončí.
    pub ine_meranie: bool,
    /// Strážca je v núdzi.
    pub nudza: bool,
    /// Cieľ strážcu (°C) – 55 na TV krabičke.
    pub ciel_c: f64,
    /// Zásah je pripravený (pred začiatkom) alebo bez poruchy (počas behu); inak dôvod.
    pub pripravene: Result<(), &'static str>,
    /// Veličina zásahu pri novom bode ([`Opatrenie::metrika`]).
    pub metrika: Option<f64>,
}

/// Uzavretá minúta pokusu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Minuta {
    pub faza: usize,
    pub stav: Stav,
    /// Priemerná teplota minúty.
    pub teplota: Option<f64>,
    pub metrika: Option<f64>,
    /// Domov pracoval na pozadí – minúta sa do výsledku nepočíta.
    pub rusena: bool,
}

/// Výsledok kroku.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Krok {
    /// Čo má zásah nastaviť; `None` = pokus nebeží – všetko pôvodné (zásah obnoví, čo zmenil).
    pub stav: Option<Stav>,
    /// Riadky do denníka a zberaču (začiatok, fáza, výsledok, nezačatý).
    pub riadky: Vec<String>,
    /// Uzavretá minúta – riadok `NOCNY_POKUS` doplní volajúci okamihom hardvéru ([`riadok_minuty`]).
    pub minuta: Option<Minuta>,
    /// Riadok výsledku (aj v `riadky`) – na kartu.
    pub vysledok: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ZaznamMinuty {
    faza: usize,
    /// Minúta vo fáze (0–29).
    v_faze_min: u32,
    teplota: f64,
    metrika: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
struct Priebeh {
    noc: i64,
    start_mono: f64,
    start_miestne: i64,
    faza: usize,
    /// Minúta od začiatku okna, ktorá sa práve zbiera.
    minuta: u32,
    sucet: f64,
    pocet: u32,
    metrika_sucet: f64,
    metrika_pocet: u32,
    rusena: bool,
    minuty: Vec<ZaznamMinuty>,
    rusenych: u32,
}

impl Priebeh {
    /// Uzavrie zbieranú minútu – zapamätá ju (nerušenú s teplotou) a vráti ju na riadok.
    fn uzavri_minutu(&mut self) -> Minuta {
        let teplota = (self.pocet > 0).then(|| self.sucet / f64::from(self.pocet));
        let metrika = (self.metrika_pocet > 0).then(|| self.metrika_sucet / f64::from(self.metrika_pocet));
        let faza = (self.minuta / (FAZA_S / 60)) as usize;
        let m = Minuta {
            faza,
            stav: PORADIE[faza.min(PORADIE.len() - 1)],
            teplota,
            metrika,
            rusena: self.rusena,
        };
        if self.rusena {
            self.rusenych += 1;
        } else if let Some(t) = teplota {
            self.minuty.push(ZaznamMinuty {
                faza,
                v_faze_min: self.minuta % (FAZA_S / 60),
                teplota: t,
                metrika,
            });
        }
        (self.sucet, self.pocet, self.metrika_sucet, self.metrika_pocet, self.rusena) =
            (0.0, 0, 0.0, 0, false);
        m
    }
}

/// Nočný tepelný pokus jedného opatrenia – stavový automat (čas a stav krabičky zvonka).
#[derive(Debug, Clone, PartialEq)]
pub struct NocnyPokus {
    pub opatrenie: Opatrenie,
    zaciatok_s: u32,
    /// Noc, ktorá je vybavená (hotová, prerušená alebo nezačatá) – nezopakuje sa.
    vybavena_noc: Option<i64>,
    /// Prečo pokus v tomto okne ešte nezačal (riadok `NOCNY_POKUS_NEZACATY`).
    dovod_cakania: Option<&'static str>,
    beh: Option<Priebeh>,
}

impl NocnyPokus {
    pub fn novy(opatrenie: Opatrenie) -> NocnyPokus {
        NocnyPokus::s_oknom(opatrenie, ZACIATOK_OKNA_S)
    }

    /// Pokus s iným začiatkom okna (sekunda dňa) – skúšky prechodu polnocou.
    pub fn s_oknom(opatrenie: Opatrenie, zaciatok_s: u32) -> NocnyPokus {
        NocnyPokus { opatrenie, zaciatok_s, vybavena_noc: None, dovod_cakania: None, beh: None }
    }

    pub fn bezi(&self) -> bool {
        self.beh.is_some()
    }

    /// Treba krok s plným vstupom (beží, alebo je okno a noc ešte nie je vybavená)? Inak sa nič nečíta.
    pub fn treba_krok(&self, miestne_s: Option<i64>) -> bool {
        self.bezi()
            || miestne_s
                .and_then(|s| poloha(s, self.zaciatok_s))
                .is_some_and(|p| self.vybavena_noc != Some(p.noc))
    }

    /// Prečo pokus teraz nesmie bežať (začať ani pokračovať) – spoločné pravidlá.
    fn bezpecnost(v: &Vstup) -> Option<&'static str> {
        let t = match v.teplota {
            None => return Some("bez_teploty"),
            Some(t) => t,
        };
        if v.necinnost_s < NECINNOST_S {
            Some("klaves")
        } else if v.film {
            Some("film")
        } else if !v.obraz_tmavy {
            Some("obraz")
        } else if v.ine_meranie {
            Some("ine_meranie")
        } else if v.nudza {
            Some("nudza")
        } else if t >= v.ciel_c + NAD_CIELOM_C {
            Some("teplota")
        } else {
            v.pripravene.err()
        }
    }

    /// Krok automatu – volá sa v každom prechode hlavnej slučky, keď [`NocnyPokus::treba_krok`].
    pub fn krok(&mut self, v: &Vstup) -> Krok {
        let mut k = Krok::default();
        let poloha = v.miestne_s.and_then(|s| poloha(s, self.zaciatok_s));
        if let Some(mut p) = self.beh.take() {
            // hodiny: neznáme alebo poskočené (SNTP, letný čas) – fázy by nesedeli
            let skok = v.miestne_s.is_none_or(|s| {
                ((s - p.start_miestne) as f64 - (v.mono_s - p.start_mono)).abs() > SKOK_HODIN_S
            });
            let dovod = if skok { Some("cas") } else { NocnyPokus::bezpecnost(v) };
            let (Some(q), None) = (poloha.filter(|q| q.noc == p.noc), dovod) else {
                // koniec – prerušený (dovod) alebo celé okno; rozpracovaná minúta sa pri prerušení nepočíta
                if dovod.is_none() {
                    k.minuta = Some(p.uzavri_minutu());
                }
                let r = riadok_vysledku(self.opatrenie, &p, dovod);
                k.riadky.push(r.clone());
                k.vysledok = Some(r);
                self.vybavena_noc = Some(p.noc);
                return k;
            };
            let minuta = q.od_zaciatku_s / 60;
            if minuta != p.minuta {
                k.minuta = Some(p.uzavri_minutu());
                p.minuta = minuta;
            }
            if v.nova_teplota {
                if let Some(t) = v.teplota {
                    p.sucet += t;
                    p.pocet += 1;
                }
                if let Some(x) = v.metrika {
                    p.metrika_sucet += x;
                    p.metrika_pocet += 1;
                }
                p.rusena |= v.domov_praca;
            }
            if q.faza != p.faza {
                p.faza = q.faza;
                k.riadky.push(format!(
                    "NOCNY_POKUS_FAZA faza={}/{} opatrenie={} stav={}",
                    q.faza + 1,
                    PORADIE.len(),
                    self.opatrenie.kod(),
                    PORADIE[q.faza].pismeno()
                ));
            }
            k.stav = Some(PORADIE[q.faza]);
            self.beh = Some(p);
            return k;
        }
        let Some(q) = poloha else {
            self.dovod_cakania = None;
            return k;
        };
        if self.vybavena_noc == Some(q.noc) {
            return k;
        }
        if q.od_zaciatku_s >= ZAHODIT_S {
            // podmienky neplatili ani 10 min po začiatku okna (alebo krabička naštartovala neskôr) – táto noc nie
            self.vybavena_noc = Some(q.noc);
            k.riadky.push(format!(
                "NOCNY_POKUS_NEZACATY opatrenie={} dovod={}",
                self.opatrenie.kod(),
                self.dovod_cakania.take().unwrap_or("start_po_zaciatku_okna")
            ));
            return k;
        }
        // na začiatku: nad cieľom nie (pri behu až cieľ + 3 °C)
        let dovod = NocnyPokus::bezpecnost(v)
            .or_else(|| v.teplota.is_some_and(|t| t > v.ciel_c).then_some("teplo"))
            .or_else(|| v.miestne_s.is_none().then_some("cas"));
        if let Some(d) = dovod {
            self.dovod_cakania = Some(d);
            return k;
        }
        let (Some(miestne), Some(t)) = (v.miestne_s, v.teplota) else { return k };
        self.dovod_cakania = None;
        self.beh = Some(Priebeh {
            noc: q.noc,
            start_mono: v.mono_s,
            start_miestne: miestne,
            faza: q.faza,
            minuta: q.od_zaciatku_s / 60,
            sucet: 0.0,
            pocet: 0,
            metrika_sucet: 0.0,
            metrika_pocet: 0,
            rusena: false,
            minuty: Vec::new(),
            rusenych: 0,
        });
        k.riadky.push(format!(
            "NOCNY_POKUS_ZACIATOK opatrenie={} okno={}-{} poradie={} faza_min={} zahodit_min={} teplota={t:.2} \
             necinnost_min={} – {}",
            self.opatrenie.kod(),
            hhmm(self.zaciatok_s),
            hhmm(self.zaciatok_s + OKNO_S),
            PORADIE.iter().map(|s| s.pismeno()).collect::<String>(),
            FAZA_S / 60,
            ZAHODIT_S / 60,
            v.necinnost_s / 60,
            self.opatrenie.popis()
        ));
        k.stav = Some(PORADIE[q.faza]);
        k
    }
}

/// Okamih hardvéru do riadku minúty (číta ho volajúci).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Okamih {
    pub takt_mhz: Option<u32>,
    pub jadra: Option<usize>,
    pub vpu_mhz: Option<u32>,
    pub siet_mbs: Option<u32>,
}

fn alebo_pomlcka<T: std::fmt::Display>(x: Option<T>) -> String {
    x.map_or_else(|| "-".to_string(), |v| v.to_string())
}

/// Riadok minúty: `NOCNY_POKUS faza=3/8 opatrenie=siet stav=B teplota=48.62 takt=1000 jadra=1 vpu=51 siet_mbs=1000 …`.
pub fn riadok_minuty(o: Opatrenie, m: &Minuta, h: &Okamih) -> String {
    let mut r = format!(
        "NOCNY_POKUS faza={}/{} opatrenie={} stav={} teplota={} takt={} jadra={} vpu={} siet_mbs={}",
        m.faza + 1,
        PORADIE.len(),
        o.kod(),
        m.stav.pismeno(),
        m.teplota.map_or_else(|| "-".to_string(), |t| format!("{t:.2}")),
        alebo_pomlcka(h.takt_mhz),
        alebo_pomlcka(h.jadra),
        alebo_pomlcka(h.vpu_mhz),
        alebo_pomlcka(h.siet_mbs),
    );
    if o != Opatrenie::Siet {
        r +=
            &format!(" {}={}", o.metrika(), m.metrika.map_or_else(|| "-".to_string(), |x| format!("{x:.1}")));
    }
    r += &format!(" rusena={}", u8::from(m.rusena));
    r
}

/// Výsledok porovnania A a B.
#[derive(Debug, Clone, PartialEq)]
pub struct Vysledok {
    /// Priemer posledných 20 min každej fázy (`None` = málo nerušených minút).
    pub fazy: Vec<Option<f64>>,
    /// Odhad ustálenej teploty každej fázy (model ohrevu R160 z celej fázy).
    pub ustalene: Vec<Option<f64>>,
    pub a: Option<f64>,
    pub b: Option<f64>,
    /// B − A (°C) a jeho neistota (jedna smerodajná odchýlka; `None` = málo fáz).
    pub ucinok: Option<(f64, Option<f64>)>,
    /// B − A z ustálených teplôt.
    pub ucinok_ustaleny: Option<f64>,
    pub metrika_a: Option<f64>,
    pub metrika_b: Option<f64>,
}

/// Najmenšie štvorce T = c + d·i + δ·b (i = poradie fázy, b = 1 pre B): (δ, neistota δ). Pri menej ako 4 fázach
/// alebo bez fázy A či B len rozdiel priemerov bez neistoty.
pub fn ucinok(body: &[(f64, Stav, f64)]) -> Option<(f64, Option<f64>)> {
    let priemer = |s: Stav| {
        let v: Vec<f64> = body.iter().filter(|b| b.1 == s).map(|b| b.2).collect();
        (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
    };
    let (a, b) = (priemer(Stav::A)?, priemer(Stav::B)?);
    if body.len() < 4 {
        return Some((b - a, None));
    }
    // normálne rovnice XᵀX β = Xᵀy, X = [1, i, b]
    let mut m = [[0.0f64; 3]; 3];
    let mut y = [0.0f64; 3];
    for &(i, s, t) in body {
        let x = [1.0, i, if s == Stav::B { 1.0 } else { 0.0 }];
        for r in 0..3 {
            for c in 0..3 {
                m[r][c] += x[r] * x[c];
            }
            y[r] += x[r] * t;
        }
    }
    let Some(inv) = inverzia_3x3(&m) else { return Some((b - a, None)) };
    let beta: Vec<f64> = (0..3).map(|r| (0..3).map(|c| inv[r][c] * y[c]).sum()).collect();
    let rss: f64 = body
        .iter()
        .map(|&(i, s, t)| {
            (t - beta[0] - beta[1] * i - beta[2] * if s == Stav::B { 1.0 } else { 0.0 }).powi(2)
        })
        .sum();
    let sigma2 = rss / (body.len() - 3) as f64;
    Some((beta[2], Some((sigma2 * inv[2][2]).max(0.0).sqrt())))
}

fn inverzia_3x3(m: &[[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    if det.abs() < 1e-9 {
        return None;
    }
    let mut inv = [[0.0f64; 3]; 3];
    for (r, riadok) in inv.iter_mut().enumerate() {
        for (c, x) in riadok.iter_mut().enumerate() {
            // adjungovaná matica (transponovaná matica doplnkov), matica je symetrická
            let (r1, r2) = ((c + 1) % 3, (c + 2) % 3);
            let (c1, c2) = ((r + 1) % 3, (r + 2) % 3);
            *x = (m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1]) / det;
        }
    }
    Some(inv)
}

fn vysledok(p: &Priebeh) -> Vysledok {
    let n = PORADIE.len();
    let zahodit_min = ZAHODIT_S / 60;
    let mut fazy = vec![None; n];
    let mut ustalene = vec![None; n];
    let (mut met_a, mut met_b) = (Vec::new(), Vec::new());
    for (i, f) in fazy.iter_mut().enumerate() {
        let vsetky: Vec<&ZaznamMinuty> = p.minuty.iter().filter(|m| m.faza == i).collect();
        let merane: Vec<&ZaznamMinuty> =
            vsetky.iter().copied().filter(|m| m.v_faze_min >= zahodit_min).collect();
        if merane.len() < NAJMENEJ_MINUT {
            continue;
        }
        *f = Some(merane.iter().map(|m| m.teplota).sum::<f64>() / merane.len() as f64);
        let body: Vec<(f64, f64)> =
            vsetky.iter().map(|m| (f64::from(m.v_faze_min) * 60.0 + 30.0, m.teplota)).collect();
        ustalene[i] = odhad_ustalenej(&body).map(|o| o.ustalena);
        let met = if PORADIE[i] == Stav::A { &mut met_a } else { &mut met_b };
        met.extend(merane.iter().filter_map(|m| m.metrika));
    }
    let body = |hodnoty: &[Option<f64>]| -> Vec<(f64, Stav, f64)> {
        hodnoty.iter().enumerate().filter_map(|(i, t)| Some((i as f64, PORADIE[i], (*t)?))).collect()
    };
    let priemer_stavu = |s: Stav| {
        let v: Vec<f64> =
            fazy.iter().enumerate().filter(|(i, _)| PORADIE[*i] == s).filter_map(|(_, t)| *t).collect();
        (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
    };
    let priemer = |v: &[f64]| (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64);
    // ustálené len zo fáz, ktoré majú aj platný priemer (inak by sa miešali rôzne fázy)
    let ustalene_platne: Vec<Option<f64>> = ustalene.iter().zip(&fazy).map(|(u, f)| f.and(*u)).collect();
    Vysledok {
        a: priemer_stavu(Stav::A),
        b: priemer_stavu(Stav::B),
        ucinok: ucinok(&body(&fazy)),
        ucinok_ustaleny: ucinok(&body(&ustalene_platne)).map(|u| u.0),
        metrika_a: priemer(&met_a),
        metrika_b: priemer(&met_b),
        fazy,
        ustalene,
    }
}

fn so_znamienkom(x: f64) -> String {
    format!("{}{x:.2}", if x >= 0.0 { "+" } else { "" })
}

/// `NOCNY_POKUS_VYSLEDOK opatrenie=… ucinok_c=-0.42±0.08 A=… B=… faz=8 rusene=0 …` (dovod = prerušenie).
fn riadok_vysledku(o: Opatrenie, p: &Priebeh, dovod: Option<&str>) -> String {
    let v = vysledok(p);
    let c = |x: Option<f64>| x.map_or_else(|| "-".to_string(), |t| format!("{t:.2}"));
    let mut r = format!(
        "NOCNY_POKUS_VYSLEDOK opatrenie={} ucinok_c={} ustaleny_c={} A={} B={} faz={} rusene={}",
        o.kod(),
        match v.ucinok {
            Some((d, Some(s))) => format!("{}±{s:.2}", so_znamienkom(d)),
            Some((d, None)) => format!("{}±?", so_znamienkom(d)),
            None => "-".into(),
        },
        v.ucinok_ustaleny.map_or_else(|| "-".to_string(), so_znamienkom),
        c(v.a),
        c(v.b),
        v.fazy.iter().filter(|f| f.is_some()).count(),
        u8::from(dovod.is_some()),
    );
    if let Some(d) = dovod {
        r += &format!(" dovod={d}");
    }
    r += &format!(
        " rusenych_minut={} fazy={} ustalene={} {m}_A={} {m}_B={}",
        p.rusenych,
        v.fazy.iter().map(|f| c(*f)).collect::<Vec<_>>().join(","),
        v.ustalene.iter().zip(&v.fazy).map(|(u, f)| c(f.and(*u))).collect::<Vec<_>>().join(","),
        v.metrika_a.map_or_else(|| "-".to_string(), |x| format!("{x:.1}")),
        v.metrika_b.map_or_else(|| "-".to_string(), |x| format!("{x:.1}")),
        m = o.metrika(),
    );
    if let Some((d, _)) = v.ucinok {
        r += &format!(" odhad_mw={:+.0} model_c_na_w={MODEL_C_NA_W:.0}", d / MODEL_C_NA_W * 1000.0);
    }
    r
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// 16. 12. 2026 0:00 miestneho času (SEČ = UTC + 1) v miestnych sekundách od 1970.
    const POLNOC: i64 = 1_797_379_200;

    fn vstup(miestne: i64, mono: f64, t: f64) -> Vstup {
        Vstup {
            miestne_s: Some(miestne),
            mono_s: mono,
            teplota: Some(t),
            nova_teplota: true,
            necinnost_s: 3 * 3600,
            film: false,
            obraz_tmavy: true,
            domov_praca: false,
            ine_meranie: false,
            nudza: false,
            ciel_c: 55.0,
            pripravene: Ok(()),
            metrika: Some(100.0),
        }
    }

    #[test]
    fn h284_poloha_podla_casu_dna() {
        let z = ZACIATOK_OKNA_S;
        assert_eq!(poloha(POLNOC + 90 * 60 - 1, z), None, "01:29:59");
        let p = poloha(POLNOC + 90 * 60, z).expect("01:30");
        assert_eq!((p.faza, p.v_faze_s, p.od_zaciatku_s), (0, 0, 0));
        assert_eq!(poloha(POLNOC + 2 * 3600, z).map(|p| p.faza), Some(1), "02:00 = fáza 2");
        assert_eq!(poloha(POLNOC + 4 * 3600 + 45 * 60, z).map(|p| (p.faza, p.v_faze_s)), Some((6, 15 * 60)));
        assert_eq!(poloha(POLNOC + 5 * 3600 + 30 * 60 - 1, z).map(|p| p.faza), Some(7), "05:29:59");
        assert_eq!(poloha(POLNOC + 5 * 3600 + 30 * 60, z), None, "05:30");
        // ďalšia noc má iné poradie
        assert_eq!(poloha(POLNOC + 86_400 + 90 * 60, z).map(|p| p.noc), Some(p.noc + 1));
        assert_eq!(PORADIE.iter().map(|s| s.pismeno()).collect::<String>(), "ABBAABBA");
    }

    #[test]
    fn h284_okno_cez_polnoc() {
        // okno 23:30–03:30: noc sa ráta od dňa začiatku, fázy idú cez polnoc ďalej
        let z = 23 * 3600 + 30 * 60;
        let pred = poloha(POLNOC - 15 * 60, z).expect("23:45");
        let po = poloha(POLNOC + 5 * 60, z).expect("00:05");
        assert_eq!((pred.faza, po.faza, pred.noc), (0, 1, po.noc));
        assert_eq!(po.od_zaciatku_s, 35 * 60);
        assert_eq!(poloha(POLNOC + 3 * 3600 + 29 * 60, z).map(|p| (p.faza, p.noc)), Some((7, pred.noc)));
        assert_eq!(poloha(POLNOC + 3 * 3600 + 30 * 60, z), None);
        assert_eq!(poloha(POLNOC - 31 * 60, z), None, "22:59 – pred oknom");
        // celý pokus cez polnoc
        let mut p = NocnyPokus::s_oknom(Opatrenie::Siet, z);
        let start = POLNOC - 30 * 60;
        let mut vysledok = None;
        for s in (0..=OKNO_S as i64 + 60).step_by(4) {
            let k = p.krok(&vstup(start + s, s as f64, 45.0));
            vysledok = vysledok.or(k.vysledok);
        }
        let r = vysledok.expect("výsledok po 03:30");
        assert!(r.contains("faz=8 rusene=0"), "{r}");
    }

    #[test]
    fn h284_volba_a_predvolene() {
        assert_eq!(volba(None, true), Volba::Opatrenie(Opatrenie::Siet, true));
        assert_eq!(volba(Some(""), true), Volba::Opatrenie(Opatrenie::Siet, true));
        assert_eq!(volba(None, false), Volba::Vypnuty);
        assert_eq!(volba(Some("nie"), true), Volba::Vypnuty);
        assert_eq!(volba(Some("ano"), false), Volba::Opatrenie(Opatrenie::Siet, false));
        for o in Opatrenie::VSETKY {
            assert_eq!(volba(Some(o.kod()), false), Volba::Opatrenie(o, false));
            assert_eq!(Opatrenie::z_textu(&o.kod().to_uppercase()), Some(o));
        }
        assert_eq!(volba(Some("vddee"), true), Volba::Neplatna("vddee".into()));
        assert!(riadok_volby(&volba(None, true)).contains("predvolené na X96"));
    }

    /// Celá noc: B o 0,40 °C teplejšie, izba sa pomaly ochladzuje (−0,5 °C/h) – ABBA posun odčíta.
    #[test]
    fn h284_cela_noc_ucinok_s_posunom() {
        let mut p = NocnyPokus::novy(Opatrenie::TaktCpu);
        let start = POLNOC + 90 * 60 - 120;
        let (mut riadky, mut minut, mut stavy) = (Vec::new(), 0, Vec::new());
        let mut t_b = 0.0f64; // teplota blíži sa k cieľu stavu (τ = 3 min)
        for s in (0..OKNO_S as i64 + 300).step_by(4) {
            let teraz = start + s;
            let hod = s as f64 / 3600.0;
            let ciel = if p.bezi() && p.beh.as_ref().is_some_and(|b| PORADIE[b.faza] == Stav::B) {
                0.4
            } else {
                0.0
            };
            t_b += (ciel - t_b) * (4.0 / 180.0);
            let mut v = vstup(teraz, s as f64, 48.0 - 0.5 * hod + t_b);
            v.metrika = Some(if ciel > 0.0 { 250.0 } else { 300.0 });
            let k = p.krok(&v);
            minut += usize::from(k.minuta.is_some());
            if let Some(st) = k.stav
                && stavy.last() != Some(&st)
            {
                stavy.push(st);
            }
            riadky.extend(k.riadky);
        }
        assert!(
            riadky[0]
                .starts_with("NOCNY_POKUS_ZACIATOK opatrenie=takt_cpu okno=01:30-05:30 poradie=ABBAABBA")
        );
        assert_eq!(stavy, [Stav::A, Stav::B, Stav::A, Stav::B, Stav::A]);
        assert_eq!(minut, 240, "riadok každú minútu");
        assert_eq!(riadky.iter().filter(|r| r.starts_with("NOCNY_POKUS_FAZA")).count(), 7);
        let r = riadky.last().expect("výsledok");
        assert!(r.starts_with("NOCNY_POKUS_VYSLEDOK opatrenie=takt_cpu ucinok_c=+0.4"), "{r}");
        assert!(r.contains("faz=8 rusene=0") && r.contains("prace_ms_A=300.0 prace_ms_B=250.0"), "{r}");
        assert!(!p.bezi() && !p.treba_krok(Some(start + 3 * 3600)), "noc vybavená");
        // nasledujúca noc znova
        assert!(p.treba_krok(Some(start + 86_400 + 600)));
    }

    #[test]
    fn h284_ucinok_najmensie_stvorce() {
        // presne lineárny posun + δ = −0,3: odhad presný, neistota ~0
        let body: Vec<(f64, Stav, f64)> = (0..8)
            .map(|i| {
                (i as f64, PORADIE[i], 50.0 + 0.2 * i as f64 - if PORADIE[i] == Stav::B { 0.3 } else { 0.0 })
            })
            .collect();
        let (d, s) = ucinok(&body).expect("účinok");
        assert!((d + 0.3).abs() < 1e-9 && s.expect("neistota") < 1e-6, "{d} {s:?}");
        // šum ±0,05 – neistota kladná a malá
        let sum = [0.05, -0.05, 0.05, -0.05, -0.05, 0.05, -0.05, 0.05];
        let body: Vec<(f64, Stav, f64)> = body.iter().zip(sum).map(|(b, e)| (b.0, b.1, b.2 + e)).collect();
        let (d, s) = ucinok(&body).expect("účinok");
        let s = s.expect("neistota");
        assert!((d + 0.3).abs() < 0.11 && s > 0.0 && s < 0.1, "{d} {s}");
        // málo fáz – rozdiel priemerov bez neistoty; bez fázy B nič
        assert_eq!(ucinok(&[(0.0, Stav::A, 50.0), (1.0, Stav::B, 50.5)]), Some((0.5, None)));
        assert_eq!(ucinok(&[(0.0, Stav::A, 50.0)]), None);
    }

    /// Kláves (aj CEC) uprostred fázy B → hneď stav None (zásah vráti A) a výsledok s `rusene=1 dovod=klaves`;
    /// tá istá noc sa už nezačne.
    #[test]
    fn h284_prerusenie_klavesom_a_teplotou() {
        for (dovod, zmen) in [
            ("klaves", (|v: &mut Vstup| v.necinnost_s = 5) as fn(&mut Vstup)),
            ("teplota", |v: &mut Vstup| v.teplota = Some(58.0)),
            ("film", |v: &mut Vstup| v.film = true),
            ("obraz", |v: &mut Vstup| v.obraz_tmavy = false),
            ("nudza", |v: &mut Vstup| v.nudza = true),
            ("bez_teploty", |v: &mut Vstup| v.teplota = None),
            ("bez_kabla", |v: &mut Vstup| v.pripravene = Err("bez_kabla")),
        ] {
            let mut p = NocnyPokus::novy(Opatrenie::Siet);
            let start = POLNOC + 90 * 60;
            let mut posledny = None;
            for s in (0..50 * 60).step_by(4) {
                posledny = p.krok(&vstup(start + s, s as f64, 47.0)).stav;
            }
            assert_eq!(posledny, Some(Stav::B), "50. minúta = fáza 2 (B)");
            let mut v = vstup(start + 50 * 60, 3000.0, 47.0);
            zmen(&mut v);
            let k = p.krok(&v);
            assert_eq!(k.stav, None, "{dovod}: hneď pôvodný stav");
            let r = k.vysledok.expect("výsledok");
            assert!(r.contains("rusene=1") && r.contains(&format!("dovod={dovod}")), "{r}");
            assert!(r.contains("faz=1 "), "fáza 1 (A) celá: {r}");
            // tá istá noc už nie, ani keď je zase pokoj
            let k = p.krok(&vstup(start + 51 * 60, 3060.0, 47.0));
            assert_eq!((k.stav, k.riadky.len()), (None, 0));
            assert!(!p.treba_krok(Some(start + 52 * 60)));
        }
    }

    #[test]
    fn h284_skok_hodin_prerusi() {
        let mut p = NocnyPokus::novy(Opatrenie::Ddr);
        let start = POLNOC + 90 * 60;
        assert_eq!(p.krok(&vstup(start, 0.0, 47.0)).stav, Some(Stav::A));
        // hodiny poskočili o hodinu (letný čas / SNTP), monotónny čas o 4 s
        let k = p.krok(&vstup(start + 3604, 4.0, 47.0));
        assert!(k.vysledok.expect("výsledok").contains("dovod=cas"));
    }

    #[test]
    fn h284_podmienky_zaciatku() {
        let start = POLNOC + 90 * 60;
        // obraz svieti do 01:35 – pokus začne v 01:35 (do 10. minúty okna)
        let mut p = NocnyPokus::novy(Opatrenie::PamatVpu);
        for s in (0..5 * 60).step_by(4) {
            let mut v = vstup(start + s, s as f64, 47.0);
            v.obraz_tmavy = false;
            assert_eq!(p.krok(&v).stav, None);
        }
        let k = p.krok(&vstup(start + 300, 300.0, 47.0));
        assert_eq!(k.stav, Some(Stav::A));
        assert!(k.riadky[0].starts_with("NOCNY_POKUS_ZACIATOK opatrenie=pamat_vpu"));
        // teplo nad cieľom do 01:40 – nezačatý s dôvodom, raz
        let mut p = NocnyPokus::novy(Opatrenie::Siet);
        let mut riadky = Vec::new();
        for s in (0..15 * 60).step_by(4) {
            let k = p.krok(&vstup(start + s, s as f64, 55.5));
            assert_eq!(k.stav, None);
            riadky.extend(k.riadky);
        }
        assert_eq!(riadky, ["NOCNY_POKUS_NEZACATY opatrenie=siet dovod=teplo"]);
        // krabička naštartovala o 3:00 – nezačne, jeden riadok
        let mut p = NocnyPokus::novy(Opatrenie::Siet);
        let k = p.krok(&vstup(POLNOC + 3 * 3600, 0.0, 45.0));
        assert_eq!(k.riadky, ["NOCNY_POKUS_NEZACATY opatrenie=siet dovod=start_po_zaciatku_okna"]);
        // pred oknom a bez hodín nič
        let mut p = NocnyPokus::novy(Opatrenie::Siet);
        assert!(!p.treba_krok(Some(POLNOC + 3600)) && !p.treba_krok(None));
        let mut v = vstup(start, 0.0, 45.0);
        v.miestne_s = None;
        assert_eq!(p.krok(&v), Krok::default());
    }

    /// Domov pracuje na pozadí – minúta sa nepočíta, pokus beží ďalej (riadok `rusena=1`).
    #[test]
    fn h284_rusena_minuta_a_riadok() {
        let mut p = NocnyPokus::novy(Opatrenie::Ddr);
        let start = POLNOC + 90 * 60;
        let mut rusene = 0;
        let mut prvy = None;
        for s in (0..30 * 60).step_by(4) {
            let mut v = vstup(start + s, s as f64, 46.0);
            v.domov_praca = (12 * 60..13 * 60).contains(&s);
            if let Some(m) = p.krok(&v).minuta {
                rusene += usize::from(m.rusena);
                prvy = prvy.or(Some(m));
            }
        }
        assert_eq!(rusene, 1);
        let m = prvy.expect("minúta");
        let h = Okamih { takt_mhz: Some(1000), jadra: Some(1), vpu_mhz: Some(51), siet_mbs: Some(100) };
        assert_eq!(
            riadok_minuty(Opatrenie::Ddr, &m, &h),
            "NOCNY_POKUS faza=1/8 opatrenie=ddr stav=A teplota=46.00 takt=1000 jadra=1 vpu=51 siet_mbs=100 \
             ddr_mb_s=100.0 rusena=0"
        );
        assert_eq!(
            riadok_minuty(Opatrenie::Siet, &m, &Okamih::default()),
            "NOCNY_POKUS faza=1/8 opatrenie=siet stav=A teplota=46.00 takt=- jadra=- vpu=- siet_mbs=- rusena=0"
        );
        assert_eq!(p.beh.as_ref().map(|b| b.rusenych), Some(1));
    }
}

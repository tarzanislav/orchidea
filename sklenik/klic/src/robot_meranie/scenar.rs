//! **H462 – úkony „typického dňa“** ako postupnosť krokov. Cesty podľa skutočného kódu `tv/src/s3` a **stavu
//! obrazovky** ([`super::obrazovka`]): položka ľavého menu a rad domova Kinovne **menom** (`core.continue`,
//! `core.latest_movies`, tematický zoznam podľa nadpisu), výsledky hľadania a mriežka podľa zamerania, panel filtrov
//! náhodného výberu podľa riadku (Druh, Žáner, Krajina, Jazyk originálu, Jazyk zvuku, Jazyk titulkov, Počet,
//! Zobraziť návrhy; v možnostiach žánru prvá „Všetky (zrušiť)“), štvrtina filmu z dĺžky v detaile. Keď stav
//! nesedí, krok sa vynechá.
//!
//! **Nikdy:** kláves Ponuka (na karte S3 = Obľúbené – zmena na serveri); OK v menu len na overenej položke.

use super::klavesy_pismena;
use crate::hyfa::Kluc;

/// Riadok Domova, na ktorý robot čaká.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ciel {
    /// Domov so zameraním na dlaždici Kinovne (sonda Späť – riadok H70)
    ZameranieS3,
    S3Otvorene,
    S3Zatvorene,
    /// návrhy náhodného výberu (`S3: náhodný výber – …`)
    Nahodne,
}

/// Podmienka na stav obrazovky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Podm {
    Obrazovka(&'static str),
    Zalozka(&'static str),
    /// zameraná karta mriežky
    Mriezka,
    /// panel (začiatok druhu, napr. `nahodne`, `moznosti_nahodne:Zaner`)
    Panel(&'static str),
    /// výsledky hľadania (aspoň jedna položka)
    Polozky,
    /// ľavé menu otvorené / zatvorené
    Menu(bool),
    /// zameraná položka menu (index)
    MenuIndex(usize),
    /// zameraný rad domova Kinovne (index)
    Rad(usize),
    /// stĺpec v rade domova aspoň
    StlpecAspon(usize),
    /// karta mriežky aspoň
    MriezkaAspon(usize),
    /// zameraný riadok panela
    PanelIndex(usize),
}

/// Cieľ v paneli.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CielPanela {
    Riadok(usize),
    Posledny,
    /// možnosť podľa semienka (1 … n−1 – „Všetky“ je 0)
    Moznost(usize),
}

/// Dĺžka sledovania.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dlzka {
    /// toľko minút, potom Stop
    Min(u32),
    /// do konca (najviac toľko minút, potom Stop)
    DoKonca(u32),
    /// štvrtina dĺžky z detailu (bez dĺžky sa úkon vynechá)
    Stvrtina,
}

/// Plán filmu (z detailu – OK na Prehrať).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanFilmu {
    pub dlzka: Dlzka,
    pub pauza_min: Option<u32>,
    pub posuny: u8,
    /// po konci epizódy pozrie ďalší diel toľko minút
    pub dalsi_diel_min: Option<u32>,
}

impl PlanFilmu {
    pub const fn kratko(min: u32) -> PlanFilmu {
        PlanFilmu { dlzka: Dlzka::Min(min), pauza_min: None, posuny: 0, dalsi_diel_min: None }
    }
    pub const fn cely(najviac_min: u32, posuny: u8) -> PlanFilmu {
        PlanFilmu { dlzka: Dlzka::DoKonca(najviac_min), pauza_min: None, posuny, dalsi_diel_min: None }
    }
}

/// Krok úkonu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Krok {
    /// klávesy naraz (rýchly pohyb ako človek, ktorý pozná ponuku), potom pauza 1–3 s
    Klavesy(Vec<Kluc>),
    /// „rozmýšľanie“ – náhodne od–do ms
    Pauza(u64, u64),
    /// riadok Domova do lehoty (ms), inak sa úkon vynechá
    Cakaj(Ciel, u64),
    /// ako `Cakaj`, ale bez riadku ide ďalej
    Mozno(Ciel, u64),
    /// stav obrazovky do lehoty (ms), inak sa úkon vynechá
    Stav(Podm, u64),
    /// spiaci obraz – prvý kláves ho len prebudí
    Zobud,
    /// obraz zapnutý / vypnutý do lehoty (pohotovosť)
    Obraz(bool, u64),
    /// ľavé menu otvoriť (◀ podľa zamerania)
    OtvorMenu,
    /// na položku menu menom (`Filmy`, `Tematicky:rozpravky`)
    MenuNa(&'static [&'static str]),
    /// na rad domova Kinovne podľa id
    RadNa(&'static [&'static str]),
    /// ▶ za karty radu viditeľné po otvorení
    ZaViditelne,
    /// o obrazovku nižšie v mriežke (▼ toľkokrát, koľko radov je na obrazovke)
    DruhaObrazovka,
    /// do mriežky (z menu, hlavičky alebo klávesnice Hľadať)
    DoMriezky,
    /// v paneli na riadok / možnosť
    PanelNa(CielPanela),
    /// OK na Prehrať a sledovanie
    Film(PlanFilmu),
    /// po OK na Reštartovať: proces má do lehoty skončiť
    Restart(u64),
}

/// Úkon (meno do denníka a kroky).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ukon {
    pub meno: &'static str,
    pub kroky: Vec<Krok>,
}

/// Pojmy hľadania (bežné slová, nie názvy; dve po sebe idúce písmená nikdy na tej istej číslici). Podľa dátumu.
pub const POJMY: [&str; 8] = ["voda", "cesta", "zima", "hora", "laska", "vojna", "zivot", "sneh"];

/// Rady domova Kinovne (`tv/src/s3/domov.rs` – rad KLÍČa, inak rad servera).
pub const RAD_POKRACOVAT: &[&str] = &["orchidea:pokracovat", "core.continue"];
pub const RAD_NOVO: &[&str] = &["orchidea:novo-filmy", "core.latest_movies"];
/// Tematické zoznamy menom (kľúč mena bez diakritiky – `s3/robot_obrazovka.rs`).
pub const ROZPRAVKY: &[&str] = &["Tematicky:rozpravky", "Tematicky:pohadky"];
pub const ZLATY_FOND: &[&str] = &["Tematicky:zlatyfond"];

fn k(v: &[Kluc]) -> Krok {
    Krok::Klavesy(v.to_vec())
}

fn p(od: u64, do_: u64) -> Krok {
    Krok::Pauza(od, do_)
}

/// Kinovňa z Domova: zatvoriť, čo je otvorené, sonda polohy (Späť → riadok H70 s dlaždicou Kinovne), OK, domov
/// Kinovne.
fn otvor() -> Vec<Krok> {
    vec![
        Krok::Zobud,
        k(&[Kluc::Domov]),
        p(3_000, 4_000),
        k(&[Kluc::Spat]),
        Krok::Cakaj(Ciel::ZameranieS3, 15_000),
        k(&[Kluc::Ok]),
        Krok::Cakaj(Ciel::S3Otvorene, 20_000),
        Krok::Stav(Podm::Obrazovka("domov"), 15_000),
        p(3_000, 6_000),
    ]
}

fn zatvor() -> Vec<Krok> {
    vec![k(&[Kluc::Domov]), Krok::Mozno(Ciel::S3Zatvorene, 15_000)]
}

/// Položka ľavého menu menom (menu sa otvorí podľa zamerania).
fn menu(polozka: &'static [&'static str]) -> Vec<Krok> {
    vec![Krok::OtvorMenu, p(1_000, 2_000), Krok::MenuNa(polozka), p(1_500, 3_000)]
}

/// Detail zameranej karty (OK) a chvíľa čítania.
fn detail() -> Vec<Krok> {
    vec![k(&[Kluc::Ok]), Krok::Stav(Podm::Obrazovka("detail"), 15_000), p(4_000, 9_000)]
}

/// Z detailu späť do mriežky a na ďalšiu kartu.
fn spat_a_dalsia() -> Vec<Krok> {
    vec![
        k(&[Kluc::Spat]),
        Krok::Stav(Podm::Mriezka, 8_000),
        p(1_500, 3_000),
        k(&[Kluc::Vpravo]),
        p(1_500, 3_000),
    ]
}

/// Písanie pojmu číslicami (každé písmeno naraz, medzi písmenami 1,5–2,5 s).
fn pis(t: &str) -> Vec<Krok> {
    t.chars().filter_map(klavesy_pismena).flat_map(|v| [Krok::Klavesy(v), p(1_500, 2_500)]).collect()
}

/// Filtre náhodného výberu (z obrazovky Náhodný výber, menu otvorené): Filtre → Žáner → „Všetky“ → `zaner`
/// (`None` = len zrušiť) → späť na riadky.
fn zaner_nahodneho(zaner: Option<usize>) -> Vec<Krok> {
    let mut v = vec![
        Krok::MenuNa(&["FiltreNahodneho"]),
        p(1_000, 2_000),
        k(&[Kluc::Ok]),
        Krok::Stav(Podm::Panel("nahodne"), 6_000),
        p(1_500, 3_000),
        Krok::PanelNa(CielPanela::Riadok(1)),
        p(1_000, 2_000),
        k(&[Kluc::Ok]),
        Krok::Stav(Podm::Panel("moznosti_nahodne:Zaner"), 8_000),
        p(2_000, 4_000),
        Krok::PanelNa(CielPanela::Riadok(0)),
        p(1_000, 2_000),
        k(&[Kluc::Ok]),
        p(1_500, 2_500),
    ];
    if let Some(z) = zaner {
        v.extend([Krok::PanelNa(CielPanela::Moznost(z)), p(1_500, 3_000), k(&[Kluc::Ok]), p(1_500, 2_500)]);
    }
    v.extend([k(&[Kluc::Spat]), Krok::Stav(Podm::Panel("nahodne"), 6_000), p(1_500, 2_500)]);
    v
}

fn spoj(casti: Vec<Vec<Krok>>) -> Vec<Krok> {
    casti.into_iter().flatten().collect()
}

/// Pohotovosť ako človek: Domov, tlačidlo napájania → ponuka (kurzor na Vypnúť) → OK; obraz zhasne.
pub fn pohotovost() -> Ukon {
    Ukon {
        meno: "pohotovost",
        kroky: vec![
            Krok::Zobud,
            k(&[Kluc::Domov]),
            p(3_000, 5_000),
            k(&[Kluc::Napajanie]),
            p(3_000, 5_000),
            k(&[Kluc::Ok]),
            Krok::Obraz(false, 30_000),
        ],
    }
}

/// Prebudenie z pohotovosti (vlastná cesta robota – bez televízora); bez pohotovosti nič nerobí.
pub fn prebud() -> Ukon {
    Ukon { meno: "prebud", kroky: vec![k(&[Kluc::Prebud]), p(5_000, 6_000)] }
}

/// Bezpečný reštart z ponuky ako človek (napájanie → Reštartovať → OK).
pub fn restart() -> Ukon {
    Ukon {
        meno: "restart",
        kroky: vec![
            k(&[Kluc::Prebud]),
            p(5_000, 6_000),
            Krok::Zobud,
            k(&[Kluc::Domov]),
            p(3_000, 5_000),
            k(&[Kluc::Napajanie]),
            p(3_000, 5_000),
            k(&[Kluc::Dole]),
            p(1_000, 2_000),
            k(&[Kluc::Ok]),
            Krok::Restart(180_000),
        ],
    }
}

/// **H488:** všetky úkony domácnosti za sebou, z každého filmu len 2 min (cesty a požiadavky tie isté).
fn kratka_skuska(den: i64) -> Vec<Ukon> {
    let mut v: Vec<Ukon> = (0..super::BLOK_RESTART).flat_map(|b| ukony(b, den)).collect();
    v.retain(|u| !matches!(u.meno, "prebud" | "pohotovost"));
    for k in v.iter_mut().flat_map(|u| &mut u.kroky) {
        if let Krok::Film(p) = k {
            *p = PlanFilmu::kratko(2);
        }
    }
    v
}

/// Úkony bloku `blok` (index [`super::BLOKY`]) v deň `den` (dni od 1970 – pojem a žáner sa striedajú). Bloky dňa
/// začínajú prebudením a končia pohotovosťou.
pub fn ukony(blok: usize, den: i64) -> Vec<Ukon> {
    let d = den.rem_euclid(1 << 20) as usize;
    let stvrtina = PlanFilmu { dlzka: Dlzka::Stvrtina, pauza_min: None, posuny: 1, dalsi_diel_min: None };
    let mut v = match blok {
        0 => vec![Ukon {
            meno: "pokracovat",
            kroky: spoj(vec![
                otvor(),
                vec![Krok::RadNa(RAD_POKRACOVAT), p(2_000, 4_000)],
                detail(),
                vec![Krok::Film(PlanFilmu::kratko(10))],
                zatvor(),
            ]),
        }],
        1 => vec![
            Ukon {
                meno: "serial_dalsi_diel",
                kroky: spoj(vec![
                    otvor(),
                    menu(&["Serialy"]),
                    vec![Krok::Stav(Podm::Zalozka("Serialy"), 8_000), Krok::DoMriezky, p(2_000, 4_000)],
                    detail(),
                    vec![Krok::Film(PlanFilmu { dalsi_diel_min: Some(3), ..PlanFilmu::cely(75, 1) })],
                    zatvor(),
                ]),
            },
            Ukon {
                meno: "zlaty_fond",
                kroky: spoj(vec![
                    otvor(),
                    menu(ZLATY_FOND),
                    vec![
                        Krok::DoMriezky,
                        p(2_000, 4_000),
                        k(&[Kluc::Dole]),
                        p(2_000, 4_000),
                        k(&[Kluc::Vpravo]),
                        p(1_500, 3_000),
                        k(&[Kluc::Vpravo]),
                        p(4_000, 8_000),
                    ],
                    zatvor(),
                ]),
            },
            Ukon {
                meno: "nove_prechadzanie",
                kroky: spoj(vec![
                    otvor(),
                    vec![Krok::RadNa(RAD_NOVO), p(2_000, 4_000)],
                    (0..6).flat_map(|_| [k(&[Kluc::Vpravo]), p(1_000, 2_500)]).collect(),
                    vec![p(3_000, 6_000)],
                    zatvor(),
                ]),
            },
        ],
        2 => vec![Ukon {
            meno: "rozpravky",
            kroky: spoj(vec![
                otvor(),
                menu(ROZPRAVKY),
                vec![Krok::DoMriezky, p(2_000, 4_000)],
                detail(),
                spat_a_dalsia(),
                detail(),
                spat_a_dalsia(),
                detail(),
                spat_a_dalsia(),
                detail(),
                vec![Krok::Film(PlanFilmu::cely(120, 0))],
                zatvor(),
            ]),
        }],
        3 => vec![
            Ukon {
                meno: "filmy_druha_obrazovka",
                kroky: spoj(vec![
                    otvor(),
                    menu(&["Filmy"]),
                    vec![
                        Krok::Stav(Podm::Zalozka("Filmy"), 8_000),
                        Krok::DoMriezky,
                        p(2_000, 4_000),
                        Krok::DruhaObrazovka,
                        p(3_000, 6_000),
                    ],
                    detail(),
                    vec![Krok::Film(PlanFilmu::kratko(2))],
                    spat_a_dalsia(),
                    detail(),
                    vec![Krok::Film(PlanFilmu::kratko(2))],
                    spat_a_dalsia(),
                    detail(),
                    vec![Krok::Film(PlanFilmu { pauza_min: Some(10), ..PlanFilmu::cely(180, 4) })],
                    zatvor(),
                ]),
            },
            Ukon {
                meno: "hladanie",
                kroky: spoj(vec![
                    otvor(),
                    menu(&["Hladat"]),
                    vec![k(&[Kluc::Ok]), Krok::Stav(Podm::Zalozka("Hladat"), 6_000), p(2_000, 4_000)],
                    pis(POJMY[d % POJMY.len()]),
                    vec![
                        p(5_000, 8_000),
                        Krok::Stav(Podm::Polozky, 15_000),
                        Krok::DoMriezky,
                        p(2_000, 4_000),
                    ],
                    detail(),
                    vec![Krok::Film(stvrtina)],
                    zatvor(),
                ]),
            },
            Ukon {
                meno: "nahodny_vyber",
                kroky: spoj(vec![
                    otvor(),
                    menu(&["NahodnyVyber"]),
                    vec![Krok::Stav(Podm::Obrazovka("nahodny"), 10_000), p(4_000, 8_000), Krok::OtvorMenu],
                    zaner_nahodneho(Some(d)),
                    // Zobraziť návrhy (posledný riadok panela) = 1. raz
                    vec![
                        Krok::PanelNa(CielPanela::Posledny),
                        p(1_500, 2_500),
                        k(&[Kluc::Ok]),
                        Krok::Cakaj(Ciel::Nahodne, 15_000),
                        p(6_000, 12_000),
                    ],
                    // OK na Náhodnom výbere v menu = ďalšie návrhy (2. a 3. raz)
                    (0..2)
                        .flat_map(|_| {
                            [
                                Krok::OtvorMenu,
                                Krok::MenuNa(&["NahodnyVyber"]),
                                p(1_000, 2_000),
                                k(&[Kluc::Ok]),
                                Krok::Cakaj(Ciel::Nahodne, 15_000),
                                p(6_000, 12_000),
                            ]
                        })
                        .collect(),
                    vec![Krok::DoMriezky, p(2_000, 4_000)],
                    detail(),
                    vec![Krok::Film(PlanFilmu::cely(180, 2))],
                    zatvor(),
                ]),
            },
            // filtre späť na „Všetky“ (domácnosť si robotí žáner nenechá) – samostatne, aj keď úkon zlyhal
            Ukon {
                meno: "nahodny_filtre_spat",
                kroky: spoj(vec![
                    otvor(),
                    menu(&["NahodnyVyber"]),
                    vec![Krok::Stav(Podm::Obrazovka("nahodny"), 10_000), p(3_000, 5_000), Krok::OtvorMenu],
                    zaner_nahodneho(None),
                    vec![k(&[Kluc::Spat]), p(2_000, 4_000)],
                    zatvor(),
                ]),
            },
            Ukon {
                meno: "nove_nezobrazeny",
                kroky: spoj(vec![
                    otvor(),
                    vec![Krok::RadNa(RAD_NOVO), p(2_000, 4_000), Krok::ZaViditelne],
                    detail(),
                    vec![Krok::Film(PlanFilmu::kratko(2))],
                    zatvor(),
                ]),
            },
        ],
        super::BLOK_RESTART => return vec![restart()],
        super::BLOK_NOC => return vec![pohotovost()],
        super::BLOK_SKUSKA => kratka_skuska(den),
        _ => return Vec::new(),
    };
    v.insert(0, prebud());
    v.push(pohotovost());
    v
}

//! **H462 – úkony „typického dňa“** ako postupnosť krokov (klávesy, pauzy, čakanie na riadok Domova, film).
//! Cesty v ponuke z nášho kódu: ľavé menu S3 (`tv/src/s3/navigacia.rs` – `POLOZKY_MENU`: Domov, Filmy, Seriály,
//! Moje zoznamy, Obľúbené, Náhodný výber, Filtre, Hľadať, tematické zoznamy, Nastavenia, Odhlásiť, prepínač),
//! menu bez OK (náhľad po pokoji 300 ms – riadok `S3: náhľad menu – …`), panel filtrov náhodného výberu
//! (`kniznica.rs` – riadky Druh, Žáner, Krajina, Jazyk originálu, Jazyk zvuku, Jazyk titulkov, Počet, Zobraziť
//! návrhy; v možnostiach žánru prvá „Všetky (zrušiť)“), písanie v Hľadať číslicami ako SMS (T9).
//!
//! **Nikdy:** kláves Ponuka (na karte S3 = Obľúbené – zmena na serveri), OK na Odhlásiť, Nastaveniach alebo
//! prepínači menu – pred OK v dolnej časti menu sa vždy overí náhľad tematického zoznamu.

use super::klavesy_pismena;
use crate::hyfa::Kluc;

/// Na čo robot čaká (riadok Domova, ktorý KLÍČ posiela Hýfe).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ciel {
    /// Domov so zameraním na dlaždici Kinovne (sonda Späť – riadok H70)
    ZameranieS3,
    S3Otvorene,
    S3Zatvorene,
    /// náhľad položky ľavého menu S3 (`S3: náhľad menu – <text>`)
    Nahlad(&'static str),
    /// otvorená položka panela (`S3: panel – <text>`)
    Panel(&'static str),
    /// detail titulu (z pamäte alebo zo servera)
    Detail,
    /// návrhy náhodného výberu (`S3: náhodný výber – …`)
    Nahodne,
}

/// Dĺžka sledovania.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dlzka {
    /// toľko minút, potom Stop
    Min(u32),
    /// do konca (najviac toľko minút, potom Stop)
    DoKonca(u32),
}

/// Plán filmu (z detailu – OK na Prehrať).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanFilmu {
    pub dlzka: Dlzka,
    /// pauza (min) – raz počas filmu, potom pokračovanie
    pub pauza_min: Option<u32>,
    /// posuny (striedavo vpred a vzad)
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
    /// čakanie na riadok Domova; bez neho do lehoty (ms) sa úkon vynechá
    Cakaj(Ciel, u64),
    /// ako `Cakaj`, ale bez riadku ide ďalej (napr. zatvorenie Kinovne)
    Mozno(Ciel, u64),
    /// spiaci obraz – prvý kláves ho len prebudí
    Zobud,
    /// OK na Prehrať a sledovanie
    Film(PlanFilmu),
}

/// Úkon (meno do denníka a kroky).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ukon {
    pub meno: &'static str,
    pub kroky: Vec<Krok>,
}

/// Pojmy hľadania (bežné slová, nie názvy; dve po sebe idúce písmená nikdy na tej istej číslici – písanie T9
/// nezávisí od rýchlosti doručenia klávesov). Strieda sa podľa dátumu.
pub const POJMY: [&str; 8] = ["voda", "cesta", "zima", "hora", "laska", "vojna", "zivot", "sneh"];

fn k(v: &[Kluc]) -> Krok {
    Krok::Klavesy(v.to_vec())
}

fn n(kl: Kluc, n: usize) -> Krok {
    Krok::Klavesy(vec![kl; n])
}

fn p(od: u64, do_: u64) -> Krok {
    Krok::Pauza(od, do_)
}

/// Kinovňa z Domova: zatvoriť, čo je otvorené (Domov), sonda polohy (Späť → riadok H70 s dlaždicou Kinovne), OK.
fn otvor() -> Vec<Krok> {
    vec![
        Krok::Zobud,
        k(&[Kluc::Domov]),
        p(3_000, 4_000),
        k(&[Kluc::Spat]),
        Krok::Cakaj(Ciel::ZameranieS3, 15_000),
        k(&[Kluc::Ok]),
        Krok::Cakaj(Ciel::S3Otvorene, 20_000),
        p(3_000, 6_000),
    ]
}

fn zatvor() -> Vec<Krok> {
    vec![k(&[Kluc::Domov]), Krok::Mozno(Ciel::S3Zatvorene, 15_000)]
}

/// Ľavé menu z domova Kinovne (zameraná prvá karta – ◀ otvorí menu na položke Domov), `dole` položiek nižšie.
fn menu(dole: usize, nahlad: &'static str) -> Vec<Krok> {
    vec![k(&[Kluc::Vlavo]), p(1_000, 2_000), n(Kluc::Dole, dole), Krok::Cakaj(Ciel::Nahlad(nahlad), 6_000)]
}

/// Detail zameranej karty (OK) a chvíľa čítania.
fn detail() -> Vec<Krok> {
    vec![k(&[Kluc::Ok]), Krok::Cakaj(Ciel::Detail, 15_000), p(4_000, 9_000)]
}

fn spat_a_dalsia() -> Vec<Krok> {
    vec![k(&[Kluc::Spat]), p(2_000, 4_000), k(&[Kluc::Vpravo]), p(1_500, 3_000)]
}

/// Tematický zoznam: na koniec menu (prepínač), potom hore – `hore` = 3 posledný zoznam (ROZPRÁVKY), 4 predposledný
/// (ZLATÝ FOND; stále zoznamy sú na konci bloku – `tematicke.rs`); náhľad overí, že je to tematický zoznam.
fn tematicky(hore: usize) -> Vec<Krok> {
    vec![
        k(&[Kluc::Vlavo]),
        p(1_000, 2_000),
        n(Kluc::Dole, 24),
        p(800, 1_200),
        n(Kluc::Hore, hore),
        Krok::Cakaj(Ciel::Nahlad("Tematicky"), 8_000),
        p(3_000, 6_000),
        k(&[Kluc::Vpravo]),
        p(2_000, 4_000),
    ]
}

/// Písanie pojmu číslicami (každé písmeno naraz, medzi písmenami 1,5–2,5 s).
fn pis(t: &str) -> Vec<Krok> {
    t.chars().filter_map(klavesy_pismena).flat_map(|v| [Krok::Klavesy(v), p(1_500, 2_500)]).collect()
}

/// Žáner náhodného výberu (z obrazovky Náhodný výber, zameranie v menu na Náhodnom výbere): Filtre → Žáner →
/// „Všetky“ (zrušiť) → `zaner`-tá možnosť (0 = len zrušiť) → späť na riadky (zameranie na Žánri).
fn zaner_nahodneho(zaner: usize) -> Vec<Krok> {
    let mut v = vec![
        k(&[Kluc::Dole]),
        p(1_500, 2_500),
        k(&[Kluc::Ok]),
        p(2_000, 4_000),
        k(&[Kluc::Dole]),
        p(1_500, 2_500),
        k(&[Kluc::Ok]),
        p(3_000, 5_000),
        n(Kluc::Hore, 40),
        p(1_000, 2_000),
        k(&[Kluc::Ok]),
        p(1_500, 2_500),
    ];
    if zaner > 0 {
        v.extend([n(Kluc::Dole, zaner), p(1_500, 3_000), k(&[Kluc::Ok]), p(1_500, 2_500)]);
    }
    v.extend([k(&[Kluc::Spat]), p(1_500, 2_500)]);
    v
}

fn spoj(casti: Vec<Vec<Krok>>) -> Vec<Krok> {
    casti.into_iter().flatten().collect()
}

/// Úkony bloku `blok` (index [`super::BLOKY`]) v deň `den` (dni od 1970 – pojem a žáner sa striedajú).
pub fn ukony(blok: usize, den: i64) -> Vec<Ukon> {
    let d = den.rem_euclid(1 << 20) as usize;
    match blok {
        0 => vec![Ukon {
            meno: "pokracovat",
            kroky: spoj(vec![otvor(), detail(), vec![Krok::Film(PlanFilmu::kratko(10))], zatvor()]),
        }],
        1 => vec![
            Ukon {
                meno: "serial_dalsi_diel",
                kroky: spoj(vec![
                    otvor(),
                    menu(2, "Serialy"),
                    vec![p(2_000, 4_000), k(&[Kluc::Vpravo]), p(2_000, 4_000)],
                    detail(),
                    vec![Krok::Film(PlanFilmu { dalsi_diel_min: Some(3), ..PlanFilmu::cely(75, 1) })],
                    zatvor(),
                ]),
            },
            Ukon {
                meno: "zlaty_fond",
                kroky: spoj(vec![
                    otvor(),
                    tematicky(4),
                    vec![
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
                    vec![k(&[Kluc::Dole]), p(2_000, 4_000)],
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
                tematicky(3),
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
        3 => {
            let zaner = 1 + d % 5;
            vec![
                Ukon {
                    meno: "filmy_druha_obrazovka",
                    kroky: spoj(vec![
                        otvor(),
                        menu(1, "Filmy"),
                        vec![p(2_000, 4_000), k(&[Kluc::Vpravo]), p(2_000, 4_000)],
                        (0..3).flat_map(|_| [k(&[Kluc::Dole]), p(1_500, 3_000)]).collect(),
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
                        vec![
                            k(&[Kluc::Vlavo]),
                            p(1_000, 2_000),
                            n(Kluc::Dole, 7),
                            p(1_000, 2_000),
                            k(&[Kluc::Ok]),
                            Krok::Cakaj(Ciel::Panel("Hladat"), 6_000),
                            p(2_000, 4_000),
                        ],
                        pis(POJMY[d % POJMY.len()]),
                        vec![p(6_000, 9_000), k(&[Kluc::Dole]), p(2_000, 4_000)],
                        detail(),
                        vec![Krok::Film(PlanFilmu { posuny: 1, ..PlanFilmu::kratko(25) })],
                        zatvor(),
                    ]),
                },
                Ukon {
                    meno: "nahodny_vyber",
                    kroky: spoj(vec![
                        otvor(),
                        menu(5, "NahodnyVyber"),
                        vec![p(4_000, 8_000)],
                        zaner_nahodneho(zaner),
                        // z riadku Žáner na Zobraziť návrhy (posledný)
                        vec![
                            n(Kluc::Dole, 6),
                            p(1_500, 2_500),
                            k(&[Kluc::Ok]),
                            Krok::Cakaj(Ciel::Nahodne, 15_000),
                            p(6_000, 12_000),
                        ],
                        // ďalšie návrhy dvakrát (OK na Náhodnom výbere v menu), tretí raz do návrhov
                        (0..2)
                            .flat_map(|_| {
                                [
                                    n(Kluc::Vlavo, 8),
                                    p(1_500, 2_500),
                                    k(&[Kluc::Ok]),
                                    Krok::Cakaj(Ciel::Nahodne, 15_000),
                                    p(6_000, 12_000),
                                ]
                            })
                            .collect(),
                        vec![k(&[Kluc::Vpravo]), p(2_000, 4_000)],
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
                        menu(5, "NahodnyVyber"),
                        vec![p(3_000, 5_000)],
                        zaner_nahodneho(0),
                        vec![k(&[Kluc::Spat]), p(2_000, 4_000)],
                        zatvor(),
                    ]),
                },
                Ukon {
                    meno: "nove_nezobrazeny",
                    kroky: spoj(vec![
                        otvor(),
                        vec![k(&[Kluc::Dole]), p(2_000, 4_000)],
                        (0..10).flat_map(|_| [k(&[Kluc::Vpravo]), p(1_000, 2_500)]).collect(),
                        detail(),
                        vec![Krok::Film(PlanFilmu::kratko(2))],
                        zatvor(),
                    ]),
                },
            ]
        }
        _ => Vec::new(),
    }
}

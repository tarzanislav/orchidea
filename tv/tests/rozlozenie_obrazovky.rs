//! H116 (vlastník 8. 12. na 02, 43″): dynamické rozloženie obrazoviek s mriežkou plagátov pre typické televízory –
//! knižnica S3 s ľavým menu s názvami: plagát sa nezväčší, stĺpec je širší (názov pod plagátom), stĺpcov podľa
//! plochy, plocha po bezpečnú plochu akcie; domov S3 má plagát a stĺpec ako knižnica. Tabuľka:
//! `cargo test -p orchidea-tv --test rozlozenie_obrazovky -- --nocapture`.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::s3::{DomovS3, KniznicaS3, PolozkaNavigacie, UdalostKniznice, Zalozka, menu_s3};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{MeraniaObrazovky, Rez, StupnicaTv, TV_AKCIA_X, VelkostPisma};

/// Typické televízory: meno, šírka a výška obrazu v cm (EDID, 16 : 9).
const TELEVIZORY: [(&str, u8, u8); 6] = [
    ("32″", 71, 40),
    ("43″", 95, 54),
    ("55″", 122, 68),
    ("65″", 144, 81),
    ("75″", 166, 93),
    ("85″", 188, 106),
];

/// Bežný názov (14 znakov) – na 43″ pri bežnom písme v jednom riadku.
const BEZNY_NAZOV: &str = "Ohnivá krajina";

fn kniznica(st: StupnicaTv, lavy: f32) -> KniznicaS3 {
    let mut s = KniznicaS3::nova(st, Zalozka::Filmy);
    s.nastav_lavy_okraj(lavy);
    let f = s.potrebna_strana().expect("žiadosť");
    s.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3("film", 0, 60, None))));
    s
}

/// Koľko znakov vzorového názvu sa zmestí do šírky `w`.
fn znakov(k: &Kreslic, w: f32, rez: Rez) -> usize {
    let vzor = "Ohnivá krajina v zime nad jazerom";
    (0..=vzor.chars().count())
        .rev()
        .find(|&n| k.sirka(&vzor.chars().take(n).collect::<String>(), rez) <= w)
        .unwrap_or(0)
}

/// Rozloženie knižnice: stĺpce, rady, plagát w × h, stĺpec, vpravo prázdne.
struct Mriezka {
    stlpcov: usize,
    radov: usize,
    plagat: (f32, f32),
    stlpec: f32,
    vpravo: f32,
}

fn mriezka(st: &StupnicaTv, lavy: f32) -> Mriezka {
    let s = kniznica(*st, lavy);
    let karty = s.karty_na_obrazovke();
    let (stlpcov, radov) = s.rozmer_mriezky();
    let prva = karty[0].1;
    let g = st.rozmer(18.0);
    // stĺpec = krok susedných kariet bez medzery
    let stlpec = if stlpcov > 1 { karty[1].1.x - prva.x - g } else { prva.w };
    let posledna = karty[stlpcov - 1].1;
    let koniec = posledna.x + posledna.w + (stlpec - posledna.w) / 2.0;
    Mriezka { stlpcov, radov, plagat: (prva.w, prva.h), stlpec, vpravo: 1920.0 - koniec }
}

fn stupnica(sw: u8, sh: u8, vp: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp))
}

#[test]
fn tabulka_rozlozenia() {
    let k = Kreslic::novy(1.0, 1.0, 1.0, 0);
    println!(
        "TV | písmo | mierka | text | názov karty (% výšky) | rok | menu po | stĺpcov × radov | plagát | stĺpec | znakov názvu | vľavo | vpravo"
    );
    for vp in VelkostPisma::VSETKY {
        for (meno, sw, sh) in TELEVIZORY {
            let st = stupnica(sw, sh, vp);
            let menu = menu_s3(st, PolozkaNavigacie::Filmy, true);
            let m = mriezka(&st, menu.sirka());
            let n = st.nazov_karty();
            println!(
                "{meno} | {} | {:.3} | {} | {} ({:.1} %) | {} | {:.0}{} | {} × {} | {:.0} × {:.0} | {:.0} | {} | {:.0} ({:.1} %) | {:.0} ({:.1} %)",
                vp.text(),
                st.mierka,
                st.text.velkost,
                n.velkost,
                n.velkost / 10.8,
                st.rok_karty().velkost,
                menu.sirka(),
                if menu.sirka() < menu.sirka_s_nazvami() { " (úzke)" } else { "" },
                m.stlpcov,
                m.radov,
                m.plagat.0,
                m.plagat.1,
                m.stlpec,
                znakov(&k, m.stlpec, n),
                TV_AKCIA_X,
                TV_AKCIA_X / 19.2,
                m.vpravo,
                m.vpravo / 19.2,
            );
        }
    }
}

/// Stĺpec aspoň ako plagát; plocha až po bezpečnú plochu akcie (vpravo len posuvník); na 43″ pri bežnom písme
/// sa bežný názov zmestí do riadku; väčší televízor ⇒ aspoň toľko stĺpcov; plagát domova S3 = plagát knižnice.
#[test]
fn dynamicke_rozlozenie_pre_kazdy_televizor() {
    let k = Kreslic::novy(1.0, 1.0, 1.0, 0);
    for vp in VelkostPisma::VSETKY {
        // stĺpce menšieho televízora pri rovnakom menu (s názvami, len ikony – pri málo miesta aj s názvami)
        let mut predtym = std::collections::BTreeMap::new();
        for (meno, sw, sh) in TELEVIZORY {
            let st = stupnica(sw, sh, vp);
            for rozbalene in [true, false] {
                let menu = menu_s3(st, PolozkaNavigacie::Filmy, rozbalene);
                let m = mriezka(&st, menu.sirka());
                let co = format!("{meno} {} menu {rozbalene}", vp.text());
                assert!(m.stlpcov >= 2 && m.radov >= 1, "{co}: {} × {}", m.stlpcov, m.radov);
                assert!(m.stlpec + 0.5 >= m.plagat.0, "{co}: stĺpec {} < plagát {}", m.stlpec, m.plagat.0);
                // vpravo len posuvník s medzerou (a zaokrúhlenie stĺpcov na celé body)
                let posuvnik = st.rozmer(8.0 + 16.0);
                assert!(
                    m.vpravo >= TV_AKCIA_X + posuvnik - 0.5
                        && m.vpravo <= TV_AKCIA_X + posuvnik + m.stlpcov as f32 + 0.5,
                    "{co}: vpravo {}",
                    m.vpravo
                );
                let druh_menu = (rozbalene, menu.sirka() < menu.sirka_s_nazvami());
                let p = predtym.insert(druh_menu, m.stlpcov).unwrap_or(0);
                assert!(m.stlpcov >= p, "{co}: {} stĺpcov, menší televízor {p}", m.stlpcov);
                // domov S3: rovnaký plagát (pamäť plagátov 1 : 1)
                let mut d = DomovS3::novy(ukazka::domov_s3(), st);
                d.nastav_lavy_okraj(menu.sirka());
                let karty = d.karty_na_obrazovke();
                let plagat = karty
                    .iter()
                    .map(|(_, o)| o)
                    .find(|o| (o.h - (o.w * 1.5).floor()).abs() < 0.5)
                    .expect("plagát na domove");
                assert_eq!(plagat.w, m.plagat.0, "{co}: plagát domova S3 ≠ knižnice");
            }
            if (sw, sh) == (95, 54) && vp == VelkostPisma::Bezne {
                let menu = menu_s3(st, PolozkaNavigacie::Filmy, true);
                let m = mriezka(&st, menu.sirka());
                let w = k.sirka(BEZNY_NAZOV, st.nazov_karty());
                assert!(w <= m.stlpec, "43″: „{BEZNY_NAZOV}“ {w} > stĺpec {}", m.stlpec);
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------------------------
// H116 – IPTV a celok: všetky televízory × režimy obrazu × veľkosti písma × jazyky

use orchidea_tv::doplnky::{
    CastDoplnkov, KartaDoplnku, PrehladDoplnkov, RiadokKatalogu, TvarKarty, UdalostPrehladu, menu_doplnkov,
};
use orchidea_tv::iptv::{
    DruhVod, KniznicaVod, PolozkaVod, RelaciaZoznamu, StanicaZoznamu, UdajeStanic, UdajeVod, UdalostStanic,
    UdalostVod, ZivaTv,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::lave_menu::UdalostMenu;
use orchidea_tv::stlpec_kategorii::StlpecKategorii;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::TV_OKRAJ_Y;
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

/// Televízory celej skúšky: meno, šírka a výška obrazu v cm (EDID) a režimy obrazu (meno, mierka kresliča).
/// Plocha obrazoviek je vždy 1920 × 1080 bodov; 720p kreslí v mierke 2/3, 4K v mierke 2. Široké televízory 21 : 9
/// (2560 × 1080, 3840 × 1600) dostanú od KLÍČa dnes režim 16 : 9 (`vhodny_rezim` púšťa len 16 : 9 a 3840 × 2160) –
/// kreslí sa v mierke 1, stupnicu určí ich výška obrazu z EDID.
type Rezimy = &'static [(&'static str, f32)];
const P720: (&str, f32) = ("1280×720", 2.0 / 3.0);
const P1080: (&str, f32) = ("1920×1080", 1.0);
const P4K: (&str, f32) = ("3840×2160", 2.0);
const VSETKY_TV: [(&str, u8, u8, Rezimy); 9] = [
    ("32″", 71, 40, &[P720, P1080]),
    ("43″", 95, 54, &[P720, P1080, P4K]),
    ("55″", 122, 68, &[P1080, P4K]),
    ("65″", 144, 81, &[P1080, P4K]),
    ("75″", 166, 93, &[P4K]),
    ("85″", 188, 106, &[P4K]),
    ("34″ 21:9 2560×1080", 80, 34, &[("2560×1080 (režim 1920×1080)", 1.0)]),
    ("58″ 21:9 2560×1080", 136, 58, &[("2560×1080 (režim 1920×1080)", 1.0)]),
    ("38″ 21:9 3840×1600", 89, 37, &[("3840×1600 (režim 1920×1080)", 1.0)]),
];

const TERAZ: i64 = 1_796_416_200;

/// Mená staníc: bežné (do 14 znakov), dlhšie (dva riadky) a veľmi dlhé (skrátené „…“).
const MENA_STANIC: [&str; 8] = [
    "ČT1 HD",
    "Nova Cinema HD",
    "Markíza Krimi",
    "Discovery Channel HD",
    "National Geographic Wild HD",
    "JOJ Family",
    "Eurosport 2 HD",
    "Stanica s veľmi dlhým menom, ktoré sa nezmestí ani do dvoch riadkov karty",
];

fn udaje_stanic(menu_rozbalene: bool) -> UdajeStanic {
    let stanice: Vec<StanicaZoznamu> = (0..48)
        .map(|i| StanicaZoznamu {
            cislo: i as u32 + 1,
            meno: MENA_STANIC[i % MENA_STANIC.len()].into(),
            skupina: Some(
                ["Správy", "Šport", "Filmy a seriály", "Dokumenty a príroda z celého sveta"][i % 4].into(),
            ),
            logo: i % 3 != 2,
            archiv: i % 4 == 0,
        })
        .collect();
    UdajeStanic {
        zdroj: "Domáca IPTV".into(),
        skupiny: ["Správy", "Šport", "Filmy a seriály", "Dokumenty a príroda z celého sveta"]
            .iter()
            .map(|s| orchidea_tv::iptv::SkupinaZoznamu { meno: (*s).into(), pocet: 12 })
            .collect(),
        stanice,
        // bez obľúbených – Živá TV sa otvorí v kategórii Všetky (všetky mená staníc na obrazovke)
        oblubene: Vec::new(),
        posledna: Some(1),
        vod: true,
        menu_rozbalene,
        historia: Vec::new(),
    }
}

/// Program a logá pre všetko, čo Živá TV pýta (relácie s dlhými názvami – EPG).
fn odpovedz_zivej(o: &mut ZivaTv) {
    let rel = |n: &str, od: i64, ko: i64| RelaciaZoznamu { nazov: n.into(), od, koniec: Some(ko) };
    o.udalost(UdalostStanic::Cas { teraz: TERAZ, posun_s: 3600 });
    for i in o.potrebny_program() {
        let (teraz, dalej) = match i % 3 {
            0 => (None, None),
            1 => (
                Some(rel("Večerné správy, šport a počasie", TERAZ - 900, TERAZ + 1800)),
                Some(rel("Najlepšie filmy storočia: Ohnivá krajina", TERAZ + 1800, TERAZ + 7200)),
            ),
            _ => {
                (Some(rel("Film", TERAZ - 3000, TERAZ + 2400)), Some(rel("Noc", TERAZ + 2400, TERAZ + 9000)))
            }
        };
        o.udalost(UdalostStanic::Program { stanica: i, teraz, dalej });
    }
    for i in o.potrebne_loga() {
        let (w, h) = if i % 2 == 0 { (160, 90) } else { (64, 64) };
        let body = (0..w * h).map(|p| if (p / w + p % w) % 16 < 8 { 0xE04040 } else { 0xF0F0F0 }).collect();
        o.udalost(UdalostStanic::Logo(i, orchidea_tv::s3::Plagat { body, w, h }));
    }
}

fn ziva(st: StupnicaTv, rozbalene: bool, riadky: bool) -> ZivaTv {
    let mut o = ZivaTv::nova(st, udaje_stanic(rozbalene));
    o.nastav_riadky(riadky);
    odpovedz_zivej(&mut o);
    o
}

fn vod(st: StupnicaTv) -> KniznicaVod {
    let mut v = KniznicaVod::nova(
        st,
        UdajeVod { zdroj: "Domáca IPTV".into(), ..UdajeVod::default() },
        DruhVod::Filmy,
    );
    while let Some(z) = v.potrebne_polozky() {
        let polozky = (0..40)
            .map(|i| PolozkaVod {
                id: i,
                meno: ["Ohnivá krajina", "Vianoce v horách nad jazerom", "Le Mans '66", "Dune"]
                    [i as usize % 4]
                    .into(),
                rok: Some(2000 + i as u32),
                plagat: true,
            })
            .collect();
        v.udalost(UdalostVod::Polozky { ziadost: z, polozky });
    }
    v.udalost(UdalostVod::Kluc(orchidea_tv::Kluc::Vpravo));
    v.udalost(UdalostVod::Kluc(orchidea_tv::Kluc::Vpravo));
    for (d, id) in v.potrebne_plagaty() {
        v.udalost(UdalostVod::Plagat(d, id, ukazka::obrazok_s3(id as usize, 200, 300)));
    }
    v
}

fn doplnky(st: StupnicaTv) -> (PrehladDoplnkov, orchidea_tv::lave_menu::LaveMenu<CastDoplnkov>) {
    let menu = menu_doplnkov(st, CastDoplnkov::Domov, true);
    let r = |n: &str, t: TvarKarty| RiadokKatalogu {
        nazov: n.into(),
        tvar: t,
        zanre: vec![],
        strankovany: false,
    };
    let mut dp = PrehladDoplnkov::novy(
        st,
        vec![
            r("Populárne filmy", TvarKarty::Plagat),
            r("Kanály", TvarKarty::Stvorec),
            r("Novinky", TvarKarty::Siroky),
        ],
    );
    dp.nastav_lavy_okraj(menu.sirka());
    for _ in 0..3 {
        for z in dp.potrebne_riadky() {
            let polozky = (0..12)
                .map(|i| KartaDoplnku {
                    id: format!("{}-{i}", z.riadok),
                    nazov: ["Ohnivá krajina", "Vianoce v horách nad jazerom", "Dune"][i % 3].into(),
                    rok: Some(format!("{}", 2010 + i)),
                    plagat: true,
                })
                .collect();
            dp.udalost(UdalostPrehladu::Polozky { ziadost: z, polozky, koniec: true });
        }
    }
    (dp, menu)
}

/// Obrazovky s menu (kreslí ho hostiteľ nad obsah): meno a kreslenie v mierke a jazyku.
type Kreslenie = Box<dyn Fn(f32, Jazyk) -> Kreslic>;

fn obrazovky(st: StupnicaTv) -> Vec<(&'static str, Kreslenie)> {
    let vz = |j: Jazyk| Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
    let mut v: Vec<(&'static str, Kreslenie)> = Vec::new();
    // knižnica S3 s menu s názvami
    let menu = menu_s3(st, PolozkaNavigacie::Filmy, true);
    let mut kn = kniznica(st, menu.sirka());
    for (i, z) in kn.potrebne_obrazky().into_iter().enumerate() {
        kn.udalost(UdalostKniznice::Obrazok(z.id, ukazka::obrazok_s3(i + 1, 210, 315)));
    }
    let m1 = menu.clone();
    v.push((
        "knižnica S3",
        Box::new(move |m, j| {
            let mut k = kn.kresli(&vz(j), m);
            m1.kresli_na(&mut k, &vz(j));
            k
        }),
    ));
    // H121: knižnica S3 – panel filtrov náhodného výberu (krajiny známe), ľavé menu zamerané na podpoložku Filtre
    // pod Náhodným výberom; pri málo miesta je menu s názvami nad obsahom – kreslí sa samo (obsah pod ním je
    // stlmený a jeho texty by sa „prekrývali“ len zdanlivo)
    let mut menu = menu_s3(st, PolozkaNavigacie::Filmy, true);
    let mut kn = kniznica(st, menu.sirka());
    for (i, z) in kn.potrebne_obrazky().into_iter().enumerate() {
        kn.udalost(UdalostKniznice::Obrazok(z.id, ukazka::obrazok_s3(i + 1, 210, 315)));
    }
    kn.udalost(UdalostKniznice::Krajiny(vec!["Spojené kráľovstvo".into(), "Česko".into()]));
    kn.otvor_filtre_nahodneho("v1;g=Dobrodružný a rodinný animovaný film;zv=cs");
    kn.nastav_aktivny(false);
    menu.zameraj(true);
    while menu.zamerana() != Some(PolozkaNavigacie::FiltreNahodneho) {
        menu.udalost(UdalostMenu::Kluc(orchidea_tv::Kluc::Dole));
    }
    v.push((
        "knižnica S3 – filtre náhodného výberu, menu",
        Box::new(move |m, j| {
            let mut k = if menu.nad_obsahom() {
                Kreslic::novy(1920.0, 1080.0, m, NOC.okolie)
            } else {
                kn.kresli(&vz(j), m)
            };
            menu.kresli_na(&mut k, &vz(j));
            k
        }),
    ));
    // domov S3 s menu s názvami
    let menu = menu_s3(st, PolozkaNavigacie::Domov, true);
    let d = ukazka::domov_s3();
    let obr = ukazka::obrazky_s3(&d);
    let mut ds = DomovS3::novy(d, st);
    ds.nastav_lavy_okraj(menu.sirka());
    for (id, p) in obr {
        ds.udalost(orchidea_tv::s3::UdalostDomovaS3::Obrazok(id, p));
    }
    v.push((
        "domov S3",
        Box::new(move |m, j| {
            let mut k = ds.kresli(&vz(j), m);
            menu.kresli_na(&mut k, &vz(j));
            k
        }),
    ));
    // Živá TV: mriežka (menu s názvami) a riadky (menu s ikonami)
    let zm = ziva(st, true, false);
    v.push(("Živá TV mriežka", Box::new(move |m, j| zm.kresli(&vz(j), m))));
    let zr = ziva(st, false, true);
    v.push(("Živá TV riadky", Box::new(move |m, j| zr.kresli(&vz(j), m))));
    // knižnica VOD
    let vd = vod(st);
    v.push(("knižnica VOD", Box::new(move |m, j| vd.kresli(&vz(j), m))));
    // prehľad Doplnkov s menu s názvami
    let (dp, menu) = doplnky(st);
    v.push((
        "Doplnky",
        Box::new(move |m, j| {
            let mut k = dp.kresli(&vz(j), m);
            menu.kresli_na(&mut k, &vz(j));
            k
        }),
    ));
    v
}

/// Texty obrazovky (bez ikon a prázdnych): kreslenie s meraním textov.
fn texty(kresli: &Kreslenie, m: f32, j: Jazyk) -> Vec<Meranie> {
    merat_kontrast(true);
    let mut k = kresli(m, j);
    merat_kontrast(false);
    assert_eq!(
        (k.p.sirka, k.p.vyska),
        ((1920.0 * m).round() as usize, (1080.0 * m).round() as usize),
        "rozmer obrazu"
    );
    k.merania.take().unwrap_or_default().into_iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect()
}

/// Bezpečná plocha akcie vodorovne (3,5 %), zvislo 5 % (H116).
fn v_ploche(m: &Meranie) -> bool {
    m.x >= TV_AKCIA_X - 0.5
        && m.x + m.w <= 1920.0 - TV_AKCIA_X + 0.5
        && m.y >= TV_OKRAJ_Y - 0.5
        && m.y + m.h <= 1080.0 - TV_OKRAJ_Y + 0.5
}

/// H116: každý televízor (32″–85″, 21 : 9) × veľkosť písma × jazyk (cs, sk, en) – knižnica a domov S3 s menu,
/// Živá TV (mriežka, riadky), knižnica VOD a Doplnky s menu: všetky texty v bezpečnej ploche akcie, žiadne dva texty
/// sa neprekrývajú, nič menšie ako rok pod plagátom; režimy 720p a 4K majú rovnaké rozloženie ako 1080p (texty na
/// rovnakom mieste v bodoch). Rovnaké stupnice (napr. 65″–85″ pri Bežnom písme) sa skúšajú raz.
#[test]
fn kazdy_televizor_rezim_pismo_a_jazyk() {
    if !cfg!(target_arch = "x86_64") {
        return;
    }
    let mut chyby = Vec::new();
    let mut skusane: Vec<StupnicaTv> = Vec::new();
    for vp in VelkostPisma::VSETKY {
        for (tv, sw, sh, rezimy) in VSETKY_TV {
            let st = stupnica(sw, sh, vp);
            let nova = !skusane.contains(&st);
            skusane.push(st);
            // režimy 720p / 4K len pri Bežnom písme (rozloženie v bodoch nezávisí od režimu)
            let rezimy: Vec<(&str, f32)> =
                rezimy.iter().copied().filter(|&(_, m)| m != 1.0 && vp == VelkostPisma::Bezne).collect();
            if !nova && rezimy.is_empty() {
                continue;
            }
            let najmensi = st.rok_karty().velkost;
            for (meno, kresli) in obrazovky(st) {
                for j in Jazyk::VSETKY {
                    if !nova && j != Jazyk::Sk {
                        continue;
                    }
                    let n = format!("{tv} {} {} {meno}", vp.text(), j.kod());
                    let t = texty(&kresli, 1.0, j);
                    if t.len() < 4 {
                        chyby.push(format!("{n}: málo textov ({})", t.len()));
                    }
                    for m in &t {
                        if !v_ploche(m) {
                            chyby.push(format!(
                                "{n}: „{}“ mimo bezpečnej plochy ({:.0}, {:.0}, {:.0} × {:.0})",
                                m.co, m.x, m.y, m.w, m.h
                            ));
                        }
                        if m.velkost + 1e-3 < najmensi {
                            chyby.push(format!("{n}: „{}“ {} < {najmensi}", m.co, m.velkost));
                        }
                    }
                    for (i, a) in t.iter().enumerate() {
                        for b in &t[i + 1..] {
                            let d = 0.5;
                            if a.x + d < b.x + b.w
                                && a.x + a.w > b.x + d
                                && a.y + d < b.y + b.h
                                && a.y + a.h > b.y + d
                            {
                                chyby.push(format!("{n}: „{}“ cez „{}“", a.co, b.co));
                            }
                        }
                    }
                    // iné režimy: texty na rovnakom mieste v bodoch
                    if j == Jazyk::Sk {
                        for &(rezim, mr) in &rezimy {
                            // karty a texty na celých obrazových bodoch: pri 720p je bod obrazu 1,5 bodu plochy
                            let tol = 0.5 + 1.0 / mr;
                            let tr = texty(&kresli, mr, j);
                            if tr.len() != t.len() {
                                chyby.push(format!(
                                    "{n} {rezim}: {} textov, pri 1920×1080 {}",
                                    tr.len(),
                                    t.len()
                                ));
                            } else if let Some((a, b)) = tr.iter().zip(&t).find(|(a, b)| {
                                a.co != b.co || (a.x - b.x).abs() > tol || (a.y - b.y).abs() > tol
                            }) {
                                chyby.push(format!(
                                    "{n} {rezim}: „{}“ ({:.1}, {:.1}) – pri 1920×1080 „{}“ ({:.1}, {:.1})",
                                    a.co, a.x, a.y, b.co, b.x, b.y
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    chyby.dedup();
    assert!(
        chyby.is_empty(),
        "{} chýb:\n{}",
        chyby.len(),
        chyby.iter().take(60).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// H116 IPTV: väčší televízor ⇒ aspoň toľko stĺpcov staníc; na 43″ pri Bežnom písme bežné meno stanice (do 14 znakov)
/// v jednom riadku karty, dlhšie celé v dvoch; stĺpec kategórií o 1/3 užší (268 bodov × mierka) a písmo
/// v ňom o 1/3 menšie ako TV text; ľavé menu s názvami: najdlhší názov celý vnútri položky.
#[test]
fn iptv_stlpce_mena_a_kategorie() {
    for vp in VelkostPisma::VSETKY {
        let mut predtym = [0usize; 2];
        for (tv, sw, sh) in TELEVIZORY {
            let st = stupnica(sw, sh, vp);
            for (i, rozbalene) in [false, true].into_iter().enumerate() {
                let o = ziva(st, rozbalene, false);
                let (s, r) = o.rozmer_mriezky();
                assert!(s >= 3 && r >= 2, "{tv} {} menu {rozbalene}: {s} × {r}", vp.text());
                assert!(s >= predtym[i], "{tv} {}: {s} stĺpcov, menší televízor {}", vp.text(), predtym[i]);
                predtym[i] = s;
            }
            let kat = st.kategoria();
            assert!(kat.velkost < st.text.velkost);
            assert!((StlpecKategorii::odporucana_sirka(&st) - st.rozmer(268.0).min(365.0)).abs() < 0.5);
        }
    }
    // 43″ Bežné: meno do 14 znakov celé v jednom riadku karty, „Discovery Channel HD“ v dvoch riadkoch celé
    let st = stupnica(95, 54, VelkostPisma::Bezne);
    let o = ziva(st, true, false);
    merat_kontrast(true);
    let mut kr = o.kresli(&Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }, 1.0);
    merat_kontrast(false);
    let t: Vec<String> = kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect();
    for meno in ["Nova Cinema HD", "Eurosport 2 HD", "Markíza Krimi"] {
        assert!(t.iter().any(|c| c == meno), "43″: „{meno}“ nie je celé v riadku: {t:?}");
    }
    let cele = t.iter().any(|c| c == "Discovery Channel HD")
        || (t.iter().any(|c| c == "Discovery") && t.iter().any(|c| c == "Channel HD"));
    assert!(cele, "43″: „Discovery Channel HD“ nie je celé v dvoch riadkoch: {t:?}");
    // menu s názvami: najdlhší názov celý (bez „…“) vo všetkých jazykoch
    for j in Jazyk::VSETKY {
        let mut m = orchidea_tv::iptv::menu_iptv(st, orchidea_tv::iptv::CastIptv::ZivaTv, true);
        m.zameraj(true);
        merat_kontrast(true);
        let mut kr = Kreslic::novy(1920.0, 1080.0, 1.0, 0);
        m.kresli_na(&mut kr, &Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j });
        merat_kontrast(false);
        for mm in kr.merania.take().unwrap_or_default().iter().filter(|m| !m.ikona) {
            assert!(!mm.co.ends_with('…'), "{j:?}: „{}“ skrátené v menu", mm.co);
        }
    }
}

/// Tabuľka IPTV (Živá TV): `cargo test -p orchidea-tv --test rozlozenie_obrazovky tabulka_iptv -- --nocapture`.
#[test]
fn tabulka_iptv() {
    let k = Kreslic::novy(1.0, 1.0, 1.0, 0);
    println!(
        "TV | písmo | menu (rámček) | kategórie (stĺpec, písmo) | mriežka stĺpce × rady | karta | meno (rez, znakov v riadku) | riadky: radov, meno, relácia"
    );
    for vp in VelkostPisma::VSETKY {
        for (tv, sw, sh) in TELEVIZORY {
            let st = stupnica(sw, sh, vp);
            let o = ziva(st, true, false);
            let menu = o.menu();
            let ramcek = menu.sirka() - TV_AKCIA_X - st.rozmer(20.0);
            let (s, r) = o.rozmer_mriezky();
            let karta = o.zamerana_karta().map(|o| o.w).unwrap_or(0.0);
            let n = st.nazov_karty();
            let zn = znakov(&k, karta - 2.0 * st.rozmer(10.0), n);
            let riadky = ziva(st, true, true);
            println!(
                "{tv} | {} | {ramcek:.0} | {:.0}, {} | {s} × {r} | {karta:.0} | {}, {zn} | {}, {}, {}",
                vp.text(),
                StlpecKategorii::odporucana_sirka(&st),
                st.kategoria().velkost,
                n.velkost,
                riadky.rozmer_mriezky().1,
                n.velkost,
                n.velkost,
            );
        }
    }
}

/// Stav PRED H116 (main 89b1c64) pre 43″ (95 × 54 cm) pri Bežnom písme – vzorce vtedajšieho kódu: stupnica s plným
/// vplyvom fyzickej veľkosti (mierka 1,009), menu s názvami (najdlhší text všetkých jazykov vrátane „Zobraziť
/// názvy“, TV text), stĺpec kategórií 400 bodov × mierka (TV text), karta stanice ≥ 186 × mierka, okraj 5 %.
#[test]
fn tabulka_iptv_pred_43() {
    use orchidea_pismo::{DOLE, HORE};
    let k = Kreslic::novy(1.0, 1.0, 1.0, 0);
    let q = orchidea_vzhlad::miery::vyska_obrazu_16_9(orchidea_vzhlad::miery::TV_UHLOPRIECKA_PALCE) / 0.54;
    let st = StupnicaTv::pre(&MeraniaObrazovky {
        sirka_cm: Some(95),
        vyska_cm: Some(54),
        vzdialenost_m: VelkostPisma::Bezne.vzdialenost_m() * q.sqrt(),
    });
    let r = |b: f32| st.rozmer(b);
    let (text, popis) = (st.text, st.popis);
    let h = text.velkost * (1.0 - 2.0 * DOLE) + r(28.0);
    let kluce = [
        "menu.hladat",
        "menu.oblubene",
        "menu.historia",
        "menu.ziva_tv",
        "menu.filmy",
        "menu.serialy",
        "menu.zdroje",
        "menu.rozbalit",
        "menu.zbalit",
    ];
    let najdlhsi = Jazyk::VSETKY
        .iter()
        .flat_map(|&j| kluce.iter().map(move |kl| orchidea_tv::texty::text(j, kl)))
        .map(|t| k.sirka(t, text))
        .fold(0.0, f32::max);
    let sirka_mien = (r(12.0) + h * 0.5 + r(12.0) + najdlhsi + r(14.0)).min(576.0);
    let ramcek = sirka_mien + 2.0 * r(10.0);
    let menu = 96.0 + sirka_mien + r(10.0) + r(20.0);
    let kat = r(400.0).min(537.6);
    let x = menu + kat + r(20.0);
    let w = 1920.0 - 96.0 - x - r(8.0 + 16.0);
    let g = r(10.0);
    let stlpcov = ((w + g) / (r(186.0) + g)).floor();
    let karta = (w - (stlpcov - 1.0) * g) / stlpcov;
    let nadpis_z = 56.0 + r(8.0) + HORE * text.velkost - text.velkost * 0.3;
    let y = nadpis_z - DOLE * text.velkost + r(16.0) + 12.0;
    let dalej_z = 1080.0 - 56.0 + DOLE * text.velkost;
    let dole = dalej_z - HORE * text.velkost - r(10.0);
    let karta_h = karta * 0.5 + r(4.0) + (HORE - DOLE) * popis.velkost + r(4.0);
    let radov = ((dole - y + g) / (karta_h + g)).floor();
    let riadok_h = r(12.0) + (HORE - DOLE) * text.velkost + r(8.0) + (HORE - DOLE) * popis.velkost + r(18.0);
    let riadkov = ((dole - y + r(8.0)) / (riadok_h + r(8.0))).floor();
    println!(
        "PRED 43″ bežné: mierka {:.3} | menu rámček {ramcek:.0} (najdlhší text {najdlhsi:.0}) | kategórie {kat:.0}, {} | mriežka {stlpcov} × {radov} | karta {karta:.0} | meno {}, {} znakov | riadky {riadkov}, meno {}, relácia {}",
        st.mierka,
        text.velkost,
        popis.velkost,
        znakov(&k, karta - 2.0 * r(10.0), popis),
        text.velkost,
        popis.velkost
    );
}

/// Snímky obrazoviek H116 na posúdenie očami (len ručne): `H116_SNIMKY=/tmp/snimky cargo test -p orchidea-tv --test
/// rozlozenie_obrazovky snimky -- --ignored` – 43″ a 65″ pri Bežnom písme, slovensky.
#[test]
#[ignore]
fn snimky() {
    let Some(priecinok) = std::env::var_os("H116_SNIMKY") else { return };
    let priecinok = std::path::PathBuf::from(priecinok);
    std::fs::create_dir_all(&priecinok).expect("priečinok");
    for (tv, sw, sh) in [("43", 95u8, 54u8), ("65", 144, 81)] {
        let st = stupnica(sw, sh, VelkostPisma::Bezne);
        for (meno, kresli) in obrazovky(st) {
            let k = kresli(1.0, Jazyk::Sk);
            let subor = format!("{tv}-{}.png", meno.replace(' ', "-"));
            std::fs::write(priecinok.join(subor), k.p.png()).expect("zápis");
        }
    }
}

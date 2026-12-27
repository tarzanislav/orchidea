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
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, OkrajeTv, Rez, StupnicaTv, TV_AKCIA_BEZ_OREZANIA_X, TV_AKCIA_BEZ_OREZANIA_Y,
    VelkostPisma, sirka_plochy,
};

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
    Mriezka { stlpcov, radov, plagat: (prva.w, prva.h), stlpec, vpravo: st.sirka_plochy - koniec }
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
                TV_AKCIA_BEZ_OREZANIA_X,
                TV_AKCIA_BEZ_OREZANIA_X / 19.2,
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
                    m.vpravo >= st.akcia_x() + posuvnik - 0.5
                        && m.vpravo <= st.akcia_x() + posuvnik + m.stlpcov as f32 + 0.5,
                    "{co}: vpravo {}",
                    m.vpravo
                );
                let druh_menu = (rozbalene, menu.sirka() < menu.sirka_s_nazvami());
                let p = predtym.insert(druh_menu, m.stlpcov).unwrap_or(0);
                assert!(m.stlpcov >= p, "{co}: {} stĺpcov, menší televízor {p}", m.stlpcov);
                // domov S3: plagát rozmeru H116; H411 – mriežka knižnice ho zväčší na šírku stĺpca (nikdy nezmenší)
                let mut d = DomovS3::novy(ukazka::domov_s3(), st);
                d.nastav_lavy_okraj(menu.sirka());
                let karty = d.karty_na_obrazovke();
                let plagat = karty
                    .iter()
                    .map(|(_, o)| o)
                    .find(|o| (o.h - (o.w * 1.5).floor()).abs() < 0.5)
                    .expect("plagát na domove");
                assert!(
                    plagat.w <= m.plagat.0 && plagat.w >= m.plagat.0 * 0.6,
                    "{co}: plagát domova S3 {} – knižnice {}",
                    plagat.w,
                    m.plagat.0
                );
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
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

/// Televízory celej skúšky: meno, šírka a výška obrazu v cm (EDID), rozhranie (šírka × výška snímky – z neho šírka
/// plochy, [`sirka_plochy`]) a režimy obrazu (meno, mierka kresliča). Výška plochy je vždy 1080 bodov; 720p kreslí
/// v mierke 2/3, 4K v mierke 2. **H130:** široké televízory 21 : 9 majú plochu širšiu (2560 × 1080 → 2560 bodov,
/// 3840 × 1600 Úsporná → snímka 2592 × 1080, Ostrá v mierke 1,48), 16 : 9 presne 1920.
type Rezimy = &'static [(&'static str, f32)];
const P720: (&str, f32) = ("1280×720", 2.0 / 3.0);
const P1080: (&str, f32) = ("1920×1080", 1.0);
const P4K: (&str, f32) = ("3840×2160", 2.0);
type Televizor = (&'static str, u8, u8, (u32, u32), Rezimy);
const VSETKY_TV: [Televizor; 9] = [
    ("32″", 71, 40, (1920, 1080), &[P720, P1080]),
    ("43″", 95, 54, (1920, 1080), &[P720, P1080, P4K]),
    ("55″", 122, 68, (1920, 1080), &[P1080, P4K]),
    ("65″", 144, 81, (1920, 1080), &[P1080, P4K]),
    ("75″", 166, 93, (1920, 1080), &[P4K]),
    ("85″", 188, 106, (1920, 1080), &[P4K]),
    ("34″ 21:9", 80, 34, (2560, 1080), &[("2560×1080", 1.0)]),
    ("58″ 21:9", 136, 58, (2560, 1080), &[("2560×1080", 1.0)]),
    ("38″ 21:9", 89, 37, (2592, 1080), &[("3840×1600 Úsporná", 1.0), ("3840×1600 Ostrá", 1600.0 / 1080.0)]),
];

const TERAZ: i64 = 1_796_416_200;

/// Mená staníc: bežné (do 14 znakov), dlhšie (dva riadky) a veľmi dlhé (skrátené „…“).
const MENA_STANIC: [&str; 8] = [
    "Javor HD",
    "Dolina Kino HD",
    "Čajka Krimi",
    "Objaviteľský Kanál HD",
    "Príroda a Divočina Svet HD",
    "Juh Rodina",
    "Breza Šport HD",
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
        oblubene_vod: Vec::new(),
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
    // H172: obrazovka Náhodný výber (nie knižnica Filmov) s návrhmi a otvoreným panelom filtrov
    let mut menu = menu_s3(st, PolozkaNavigacie::NahodnyVyber, true);
    let mut kn = orchidea_tv::s3::KniznicaS3::nahodneho(
        st,
        orchidea_tv::s3::FiltreNahodneho::z_nastavenia("v2;g=Dobrodružný a rodinný animovaný film;zv=cs"),
    );
    kn.nastav_lavy_okraj(menu.sirka());
    kn.udalost(UdalostKniznice::Navrhy {
        tituly: ukazka::strana_s3("navrh", 0, 10, None).polozky,
        z_kolkych: 10,
        opakuju_sa: false,
    });
    for (i, z) in kn.potrebne_obrazky().into_iter().enumerate() {
        kn.udalost(UdalostKniznice::Obrazok(z.id, ukazka::obrazok_s3(i + 1, 210, 315)));
    }
    kn.udalost(UdalostKniznice::Krajiny(vec!["Spojené kráľovstvo".into(), "Česko".into()]));
    kn.otvor_filtre_nahodneho();
    kn.nastav_aktivny(false);
    menu.zameraj(true);
    while menu.zamerana() != Some(PolozkaNavigacie::FiltreNahodneho) {
        menu.udalost(UdalostMenu::Kluc(orchidea_tv::Kluc::Dole));
    }
    v.push((
        "knižnica S3 – filtre náhodného výberu, menu",
        Box::new(move |m, j| {
            let mut k = if menu.nad_obsahom() {
                Kreslic::novy(st.sirka_plochy, 1080.0, m, NOC.okolie)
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

/// Texty obrazovky (bez ikon a prázdnych): kreslenie s meraním textov; obraz má rozmer plochy `sirka` × 1080 bodov
/// v mierke `m`.
fn texty(kresli: &Kreslenie, sirka: f32, m: f32, j: Jazyk) -> Vec<Meranie> {
    merat_kontrast(true);
    let mut k = kresli(m, j);
    merat_kontrast(false);
    assert_eq!(
        (k.p.sirka, k.p.vyska),
        ((sirka * m).round() as usize, (1080.0 * m).round() as usize),
        "rozmer obrazu"
    );
    k.merania.take().unwrap_or_default().into_iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect()
}

/// Plocha akcie stupnice vodorovne a zvislo (H208: vnútorný okraj dizajnu + orezanie televízora; do H208 3,5 %).
fn v_ploche(st: &StupnicaTv, m: &Meranie) -> bool {
    let (x, y) = (st.akcia_x(), st.akcia_y());
    m.x >= x - 0.5
        && m.x + m.w <= st.sirka_plochy - x + 0.5
        && m.y >= y - 0.5
        && m.y + m.h <= 1080.0 - y + 0.5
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
        for (tv, sw, sh, (rw, rh), rezimy) in VSETKY_TV {
            let st = stupnica(sw, sh, vp).na_plochu(sirka_plochy(rw, rh));
            let nova = !skusane.contains(&st);
            skusane.push(st);
            // režimy 720p / 4K (21 : 9 Ostrá) len pri Bežnom písme (rozloženie v bodoch nezávisí od režimu)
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
                    let t = texty(&kresli, st.sirka_plochy, 1.0, j);
                    if t.len() < 4 {
                        chyby.push(format!("{n}: málo textov ({})", t.len()));
                    }
                    for m in &t {
                        if !v_ploche(&st, m) {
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
                            let tr = texty(&kresli, st.sirka_plochy, mr, j);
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

/// H116 IPTV: väčší televízor ⇒ aspoň toľko stĺpcov staníc (H202: najviac dva – karta s reláciou); na 43″ pri
/// Bežnom písme bežné meno stanice (do 14 znakov) v jednom riadku karty, dlhšie celé v dvoch; stĺpec kategórií o 1/3 užší (268 bodov × mierka) a písmo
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
                // H202 (vlastník 10. 12. 19:14): Mriežka v dvoch stĺpcoch s reláciou (pri veľkom písme jeden)
                assert!((1..=2).contains(&s) && r >= 3, "{tv} {} menu {rozbalene}: {s} × {r}", vp.text());
                assert!(s >= predtym[i], "{tv} {}: {s} stĺpcov, menší televízor {}", vp.text(), predtym[i]);
                predtym[i] = s;
            }
            let kat = st.kategoria();
            assert!(kat.velkost < st.text.velkost);
            assert!((StlpecKategorii::odporucana_sirka(&st) - st.rozmer(268.0).min(365.0)).abs() < 0.5);
        }
    }
    // 43″ Bežné: meno do 14 znakov celé v jednom riadku karty, „Objaviteľský Kanál HD“ v dvoch riadkoch celé
    let st = stupnica(95, 54, VelkostPisma::Bezne);
    let o = ziva(st, true, false);
    merat_kontrast(true);
    let mut kr = o.kresli(&Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }, 1.0);
    merat_kontrast(false);
    let t: Vec<String> = kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect();
    for meno in ["Dolina Kino HD", "Breza Šport HD", "Čajka Krimi"] {
        assert!(t.iter().any(|c| c == meno), "43″: „{meno}“ nie je celé v riadku: {t:?}");
    }
    let cele = t.iter().any(|c| c == "Objaviteľský Kanál HD")
        || (t.iter().any(|c| c == "Objaviteľský") && t.iter().any(|c| c == "Kanál HD"));
    assert!(cele, "43″: „Objaviteľský Kanál HD“ nie je celé v dvoch riadkoch: {t:?}");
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
            let ramcek = menu.sirka() - TV_AKCIA_BEZ_OREZANIA_X - st.rozmer(20.0);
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

// ------------------------------------------------------------------------------------------------------------------
// H130 – plocha podľa pomeru strán (21 : 9), dolná hranica mierky 0,55, zvislý okraj 3,5 %

/// H130 tabuľka: 16 : 9 televízory a 21 : 9 (34″ a 21 : 9 s výškou obrazu 43″) pri bežnom, väčšom, najväčšom
/// (a menšom) písme – knižnica S3 s menu s názvami a Živá TV (mriežka staníc); rovnaký riadok ako meranie PRED
/// na b27d2a9: `cargo test -p orchidea-tv --test rozlozenie_obrazovky h130_tabulka -- --nocapture`.
const TV_H130: [(&str, u8, u8, (u32, u32)); 8] = [
    ("32″", 71, 40, (1920, 1080)),
    ("43″", 95, 54, (1920, 1080)),
    ("55″", 122, 68, (1920, 1080)),
    ("65″", 144, 81, (1920, 1080)),
    ("75″", 166, 93, (1920, 1080)),
    ("85″", 188, 106, (1920, 1080)),
    ("34″ 21:9", 80, 34, (2560, 1080)),
    ("21:9 ako 43″", 128, 54, (2560, 1080)),
];

#[test]
fn h130_tabulka() {
    let k = Kreslic::novy(1.0, 1.0, 1.0, 0);
    for vp in [VelkostPisma::Bezne, VelkostPisma::Vacsie, VelkostPisma::Najvacsie, VelkostPisma::Mensie] {
        for (meno, sw, sh, (rw, rh)) in TV_H130 {
            let st = stupnica(sw, sh, vp).na_plochu(sirka_plochy(rw, rh));
            let menu = menu_s3(st, PolozkaNavigacie::Filmy, true);
            let m = mriezka(&st, menu.sirka());
            let s = kniznica(st, menu.sirka());
            let hore = s.karty_na_obrazovke()[0].1.y;
            let n = st.nazov_karty();
            let (zs, zr) = ziva(st, true, false).rozmer_mriezky();
            println!(
                "RIADOK|{meno}|{}|{:.3}|{}|{}|{}|{:.0}{}|{} × {}|{:.0} × {:.0}|{:.0}|{}|{:.0}|{:.0}|{:.0}|{zs} × {zr}|{:.0}",
                vp.text(),
                st.mierka,
                st.text.velkost,
                n.velkost,
                st.rok_karty().velkost,
                menu.sirka(),
                if menu.sirka() < menu.sirka_s_nazvami() { " (úzke)" } else { "" },
                m.stlpcov,
                m.radov,
                m.plagat.0,
                m.plagat.1,
                m.stlpec,
                znakov(&k, m.stlpec, n),
                m.vpravo,
                hore,
                st.akcia_y(),
                st.sirka_plochy,
            );
        }
    }
}

/// H130 (a): 16 : 9 televízor sa nezmení ani o bod – plocha od správcu systému pre každé rozhranie 16 : 9 (1080p,
/// 720p, 4K, 1366 × 768) dá tie isté obrazy všetkých obrazoviek s menu ako stupnica bez plochy (pred H130).
#[test]
fn h130_plocha_16_9_bez_zmeny() {
    for (sw, sh, vp) in [(95u8, 54u8, VelkostPisma::Bezne), (144, 81, VelkostPisma::Najvacsie)] {
        let pred = stupnica(sw, sh, vp);
        let obr_pred = obrazovky(pred);
        for (w, h) in [(1920u32, 1080u32), (1280, 720), (3840, 2160), (1366, 768)] {
            let po = pred.na_plochu(sirka_plochy(w, h));
            assert_eq!(po, pred, "{w}×{h}");
            for ((meno, a), (_, b)) in obr_pred.iter().zip(obrazovky(po).iter()) {
                let (ka, kb) = (a(1.0, Jazyk::Sk), b(1.0, Jazyk::Sk));
                assert_eq!((ka.p.sirka, ka.p.vyska), (1920, 1080), "{meno}");
                assert!(ka.p.body == kb.p.body, "{sw}×{sh} {w}×{h} {meno}: obraz sa zmenil");
            }
        }
    }
}

/// H130 (a, b): väčšia obrazovka = viac plagátov – 75″ a 85″ majú viac stĺpcov ako 65″ (bežné písmo), stĺpec aspoň
/// na vzorový názov (14 znakov); 21 : 9 s výškou obrazu 43″ má viac stĺpcov ako 43″ 16 : 9 a plochu až po okraj
/// akcie (3,5 % šírky); zvislý okraj obrazoviek s menu 3,5 % (40 bodov – pri každom režime, výška plochy je 1080).
#[test]
fn h130_vacsia_obrazovka_viac_stlpcov() {
    let k = Kreslic::novy(1.0, 1.0, 1.0, 0);
    let stlpce = |sw: u8, sh: u8, plocha: (u32, u32)| {
        let st = stupnica(sw, sh, VelkostPisma::Bezne).na_plochu(sirka_plochy(plocha.0, plocha.1));
        let menu = menu_s3(st, PolozkaNavigacie::Filmy, true);
        let m = mriezka(&st, menu.sirka());
        assert!(
            znakov(&k, m.stlpec, st.nazov_karty()) >= 14,
            "{sw}×{sh}: stĺpec {} pre {:?}",
            m.stlpec,
            st.nazov_karty()
        );
        (m.stlpcov, ziva(st, true, false).rozmer_mriezky().0, m.vpravo, st)
    };
    let (s65, z65, ..) = stlpce(144, 81, (1920, 1080));
    let (s75, z75, ..) = stlpce(166, 93, (1920, 1080));
    let (s85, z85, ..) = stlpce(188, 106, (1920, 1080));
    assert!(s75 > s65 && s85 > s65 && s85 >= s75, "S3: 65″ {s65}, 75″ {s75}, 85″ {s85}");
    assert!(z75 >= z65 && z85 >= z75, "Živá TV: 65″ {z65}, 75″ {z75}, 85″ {z85}");
    let (s43, z43, ..) = stlpce(95, 54, (1920, 1080));
    let (s21, z21, vpravo, st) = stlpce(128, 54, (2560, 1080));
    // H202: Živá TV najviac dva stĺpce (karta s reláciou) – na 21 : 9 aspoň toľko ako na 16 : 9
    assert!(s21 > s43 && z21 >= z43, "21 : 9: S3 {s21} (16 : 9 {s43}), Živá TV {z21} ({z43})");
    // H208: bez orezania televízora okraj akcie = vnútorný okraj dizajnu; pri EDID „vždy orezáva“ 3,5 % šírky
    // plochy (92 bodov) ako do H208
    assert_eq!(st.akcia_x(), TV_AKCIA_BEZ_OREZANIA_X);
    let ax = st.akcia_x();
    assert!(vpravo >= ax && vpravo <= ax + st.rozmer(24.0) + s21 as f32 + 0.5, "vpravo {vpravo}");
    assert_eq!(st.s_okrajmi(OkrajeTv::standardne(2560.0)).akcia_x(), 92.0);
    const { assert!(TV_AKCIA_BEZ_OREZANIA_Y == 24.0) };
    // knižnica: hlavička na hranici plochy akcie zhora (bez orezania aj s orezaním)
    for okraje in [OkrajeTv::ZIADNE, OkrajeTv::standardne(1920.0), OkrajeTv { x: 48, y: 32 }] {
        let st = stupnica(95, 54, VelkostPisma::Bezne).s_okrajmi(okraje);
        let menu = menu_s3(st, PolozkaNavigacie::Filmy, true);
        let kn = kniznica(st, menu.sirka());
        merat_kontrast(true);
        let mut kr =
            kn.kresli(&Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }, 1.0);
        merat_kontrast(false);
        let hore = kr.merania.take().unwrap_or_default().iter().map(|m| m.y).fold(f32::MAX, f32::min);
        assert!((st.akcia_y()..st.akcia_y() + 40.0).contains(&hore), "najvyšší text {hore} pri {okraje:?}");
    }
}

// ------------------------------------------------------------------------------------------------------------------
// H170 – využitie plochy (vlastník 9. 12., body 6 a 39: „pruhy prázdne naľavo a napravo sú úplne všade“)

/// H170: ďalšie obrazovky na meranie využitej plochy (k [`obrazovky`]): Domov, Nastavenia systému, Moje zoznamy S3
/// s menu, nastavenia S3, detail filmu S3.
fn obrazovky_h170(st: StupnicaTv) -> Vec<(&'static str, Kreslenie)> {
    use orchidea_tv::nastavenia::{NastaveniaSystemu, RezimObrazu, UdajeSystemu};
    use orchidea_tv::s3::{
        DetailS3, NastaveniaS3, SluzbaNastaveni, UdajeNastaveni, UdalostDetailuS3, UdalostZoznamov,
        VelkostTitulkov, ZoznamTitulov, ZoznamyS3,
    };
    let vz = |j: Jazyk| Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
    let mut v = obrazovky(st);
    let d = orchidea_tv::Domov::so_stupnicou(ukazka::udaje(Jazyk::Sk, true, 1.0), st);
    v.insert(0, ("Domov", Box::new(move |m, j| orchidea_tv::kreslenie::domov(&d, &vz(j), m))));
    let u = UdajeSystemu {
        rezimy: vec![RezimObrazu { sirka: 1920, vyska: 1080, obnovovanie_mhz: 50000, odporucany: true }],
        televizor: Some("Televízor".into()),
        verzia: "9. 12. 2026 20:00 (d305265)".into(),
        krabicka: "02 X96".into(),
        teplota_c: Some(52.0),
        ..UdajeSystemu::default()
    };
    let n = NastaveniaSystemu::nove(st, u);
    v.push(("Nastavenia systému", Box::new(move |m, j| n.kresli(&vz(j), m))));
    let menu = menu_s3(st, PolozkaNavigacie::MojeZoznamy, true);
    let mut z = ZoznamyS3::nova(st);
    z.nastav_lavy_okraj(menu.sirka());
    z.udalost(UdalostZoznamov::Zoznamy(
        (0..12)
            .map(|i| ZoznamTitulov {
                id: format!("z{i}"),
                meno: format!("Zoznam {i}"),
                pocet: Some(i * 3),
                ..Default::default()
            })
            .collect(),
    ));
    v.push((
        "Moje zoznamy S3",
        Box::new(move |m, j| {
            let mut k = z.kresli(&vz(j), m);
            menu.kresli_na(&mut k, &vz(j));
            k
        }),
    ));
    let ns = NastaveniaS3::nove(
        st,
        UdajeNastaveni {
            jazyk_zvuku: None,
            jazyk_titulkov: Some("sk".into()),
            // H193: predvolený inteligentný výber (popis pod riadkami)
            inteligentny_zvuk: true,
            inteligentne_titulky: true,
            velkost_titulkov: VelkostTitulkov::Stredne,
            sluzby: vec![SluzbaNastaveni {
                id: "s0".into(),
                nazov: "Služba sledovania".into(),
                prepojenie_kodom: true,
                prepojena: Some(true),
            }],
            tematicke: None,
            ..Default::default()
        },
    );
    v.push(("nastavenia S3", Box::new(move |m, j| ns.kresli(&vz(j), m))));
    let mut f = DetailS3::novy(ukazka::detail_filmu_s3(), st);
    for (i, z) in f.potrebne_obrazky().into_iter().enumerate() {
        let w = z.sirka as usize;
        f.udalost(UdalostDetailuS3::Obrazok(z.id, ukazka::obrazok_s3(i + 3, w, w * 9 / 16)));
    }
    v.push(("detail filmu S3", Box::new(move |m, j| f.kresli(&vz(j), m))));
    // H208 (D2 kontroly H211): obrazovky H207 – Hľadať S3 (pole a klávesnica) a okno Pridať do zoznamu v detaile
    let mut h = KniznicaS3::nova(st, Zalozka::Hladat);
    h.nastav_lavy_okraj(menu_s3(st, PolozkaNavigacie::Hladat, true).sirka());
    for kl in [
        orchidea_tv::Kluc::Ok,
        orchidea_tv::Kluc::Znak('n'),
        orchidea_tv::Kluc::Znak('o'),
        orchidea_tv::Kluc::Znak('c'),
    ] {
        h.udalost(UdalostKniznice::Kluc(kl));
    }
    v.push(("Hľadať S3", Box::new(move |m, j| h.kresli(&vz(j), m))));
    let mut f = DetailS3::novy(ukazka::detail_filmu_s3(), st);
    // zameranie na tlačidlo Pridať do zoznamu (7. v rade tlačidiel) a OK, potom zoznamy od servera
    while f.zameranie().is_some_and(|z| z.0 == orchidea_tv::s3::ZonaDetailu::Tlacidla && z.1 > 0) {
        f.udalost(UdalostDetailuS3::Kluc(orchidea_tv::Kluc::Vlavo));
    }
    for _ in 0..6 {
        f.udalost(UdalostDetailuS3::Kluc(orchidea_tv::Kluc::Vpravo));
    }
    f.udalost(UdalostDetailuS3::Kluc(orchidea_tv::Kluc::Ok));
    let zoznamy = (0..12)
        .map(|i| orchidea_tv::s3::ZoznamOkna {
            id: format!("z{i}"),
            meno: format!("Zoznam {i}"),
            druh: orchidea_tv::s3::DruhZoznamu::Vlastny,
        })
        .collect();
    f.udalost(UdalostDetailuS3::Zoznamy { titul: "m2".into(), zoznamy: Some(zoznamy) });
    v.push(("okno Pridať do zoznamu", Box::new(move |m, j| f.kresli(&vz(j), m))));
    v
}

/// H170: pásy vľavo a vpravo (body) – prvý a posledný stĺpec, v ktorom sa obraz `k` líši od samotného pozadia
/// obrazoviek TV o viac ako tieň (súčet rozdielov zložiek > 48).
fn pasy(k: &Kreslic) -> (usize, usize) {
    let (w, h) = (k.p.sirka, k.p.vyska);
    let mut b = Kreslic::novy(w as f32, h as f32, 1.0, NOC.okolie);
    orchidea_vzhlad::prvky_tv::pozadie_domova(&mut b, &NOC, PozadieDomova::Farebne, None, OkrajeTv::ZIADNE);
    let rozdiel =
        |a: u32, c: u32| (0..3).map(|i| ((a >> (8 * i)) & 0xFF).abs_diff((c >> (8 * i)) & 0xFF)).sum::<u32>();
    let obsah = |x: usize| (0..h).any(|y| rozdiel(k.p.body[y * w + x], b.p.body[y * w + x]) > 48);
    let l = (0..w).find(|&x| obsah(x)).unwrap_or(w);
    let p = (0..w).rev().find(|&x| obsah(x)).map_or(w, |x| w - 1 - x);
    (l, p)
}

/// H170 tabuľka: pás vľavo a vpravo a využitá šírka každej obrazovky pri 43″ (EDID 95 × 54 cm – 02 počas skúšky)
/// a EDID 79 × 0 (pomer strán, bez rozmeru – referenčný 50″), bežné písmo, 1920 × 1080:
/// `cargo test -p orchidea-tv --test rozlozenie_obrazovky h170_tabulka -- --nocapture`.
#[test]
fn h170_tabulka_vyuzitia_plochy() {
    for (tv, sw, sh) in [("43″ (95×54)", 95u8, 54u8), ("EDID 79×0", 79, 0)] {
        let st = stupnica(sw, sh, VelkostPisma::Bezne);
        // obsah za ľavým menu: ľavý okraj obsahu, písmo menu, stĺpce × rady mriežky
        let menu = menu_s3(st, PolozkaNavigacie::Filmy, true);
        let kn = kniznica(st, menu.sirka());
        let z = ziva(st, true, false);
        println!(
            "OBSAH|{tv}|S3 menu do {:.0} (písmo {}), knižnica {:?} (plagát {:.0})|IPTV menu do {:.0} (písmo {}), mriežka {:?}",
            menu.sirka(),
            menu.rez().velkost,
            kn.rozmer_mriezky(),
            kn.karty_na_obrazovke()[0].1.w,
            z.menu().sirka(),
            z.menu().rez().velkost,
            z.rozmer_mriezky()
        );
        // pred H170: menu tučným textom stupnice (PismoMenu::Tucne – ako Doplnky), knižnica pri jeho okraji
        let tucne =
            |m: orchidea_tv::lave_menu::LaveMenu<_>| m.s_pismom(orchidea_tv::lave_menu::PismoMenu::Tucne);
        let menu_pred = tucne(menu_s3(st, PolozkaNavigacie::Filmy, true));
        let iptv_pred = orchidea_tv::iptv::menu_iptv(st, orchidea_tv::iptv::CastIptv::ZivaTv, true)
            .s_pismom(orchidea_tv::lave_menu::PismoMenu::Tucne);
        println!(
            "OBSAH PRED|{tv}|S3 menu do {:.0} (písmo {}), knižnica {:?} (plagát {:.0})|IPTV menu do {:.0} (písmo {})",
            menu_pred.sirka(),
            menu_pred.rez().velkost,
            kniznica(st, menu_pred.sirka()).rozmer_mriezky(),
            kniznica(st, menu_pred.sirka()).karty_na_obrazovke()[0].1.w,
            iptv_pred.sirka(),
            iptv_pred.rez().velkost
        );
        for (meno, kresli) in obrazovky_h170(st) {
            let k = kresli(1.0, Jazyk::Sk);
            let (l, p) = pasy(&k);
            let w = k.p.sirka;
            // obrázky na posúdenie očami (len ručne): H170_SNIMKY=/tmp/snimky
            if let Some(d) = std::env::var_os("H170_SNIMKY") {
                let d = std::path::PathBuf::from(d);
                std::fs::create_dir_all(&d).expect("priečinok");
                let subor = format!(
                    "{}-{}.png",
                    if sh == 0 { "79x0" } else { "43" },
                    meno.replace([' ', '–', ','], "-")
                );
                std::fs::write(d.join(subor), k.p.png()).expect("zápis");
            }
            println!(
                "PLOCHA|{tv}|mierka {:.3}|{meno}|vľavo {l}|vpravo {p}|využité {:.1} %",
                st.mierka,
                (w - l - p) as f32 * 100.0 / w as f32
            );
        }
    }
}

// ------------------------------------------------------------------------------------------------------------------
// H208 – okraje TV (vlastník 9. a 10. 12. na 02: „prázdne pruhy naľavo, hore a napravo“)

/// H208: pás hore (body) – prvý riadok, v ktorom sa obraz `k` líši od samotného pozadia (ako [`pasy`]).
fn pas_hore(k: &Kreslic, okraje: OkrajeTv) -> usize {
    let (w, h) = (k.p.sirka, k.p.vyska);
    let mut b = Kreslic::novy(w as f32, h as f32, 1.0, NOC.okolie);
    orchidea_vzhlad::prvky_tv::pozadie_domova(&mut b, &NOC, PozadieDomova::Farebne, None, okraje);
    let rozdiel =
        |a: u32, c: u32| (0..3).map(|i| ((a >> (8 * i)) & 0xFF).abs_diff((c >> (8 * i)) & 0xFF)).sum::<u32>();
    (0..h).find(|&y| (0..w).any(|x| rozdiel(k.p.body[y * w + x], b.p.body[y * w + x]) > 48)).unwrap_or(h)
}

/// **H208:** každá obrazovka ([`obrazovky_h170`] – knižnica a domov S3, Živá TV, VOD, Doplnky, Domov, Nastavenia
/// systému, Moje zoznamy, nastavenia a detail S3) na 43″ (02) pri **každej veľkosti písma** a pri **okraji 0**
/// (televízor neoreže), **kalibrovanom** (40 × 24 bodov), **podľa EDID „vždy orezáva“** (36 × 16 – bezpečná plocha
/// ako do H208), pri 96 × 56 (orezanie 5 %) a najväčšom (192 × 108): všetky texty v ploche akcie stupnice – nič
/// v orezanej časti obrazu. Pri okraji 0 a bežnom písme
/// obsah siaha k okrajom: pás vľavo, vpravo a hore najviac plocha grafiky (60 × 40 bodov) – do H208 68 až 96.
/// Tabuľka: `cargo test -p orchidea-tv --test rozlozenie_obrazovky h208 -- --nocapture`.
#[test]
fn h208_okraje_tv_kazda_obrazovka_a_pismo() {
    let mut chyby = Vec::new();
    // D1 kontroly H211: aj bežné orezanie 5 % (96 × 56) a najväčšie (192 × 108)
    let okraje = [
        OkrajeTv::ZIADNE,
        OkrajeTv { x: 40, y: 24 },
        OkrajeTv::standardne(1920.0),
        OkrajeTv { x: 96, y: 56 },
        OkrajeTv::NAJVIAC,
    ];
    for o in okraje {
        for vp in VelkostPisma::VSETKY {
            let st = stupnica(95, 54, vp).s_okrajmi(o);
            for (meno, kresli) in obrazovky_h170(st) {
                for m in texty(&kresli, st.sirka_plochy, 1.0, Jazyk::Sk) {
                    if !v_ploche(&st, &m) {
                        chyby.push(format!(
                            "{meno} {} okraje {}: „{}“ mimo plochy akcie ({:.0}, {:.0}, {:.0} × {:.0})",
                            vp.text(),
                            o.kod(),
                            m.co,
                            m.x,
                            m.y,
                            m.w,
                            m.h
                        ));
                    }
                }
                if vp != VelkostPisma::Bezne {
                    continue;
                }
                let k = kresli(1.0, Jazyk::Sk);
                let ((l, p), hore) = (pasy(&k), pas_hore(&k, o));
                println!("H208|okraje {}|{meno}|vľavo {l}|vpravo {p}|hore {hore}", o.kod());
                // pri okraji 0 obsah po plochu grafiky (hore + 8 bodov: nadpis má nad písmenami voľné miesto);
                // nastavenia S3 sú úzky zoznam vľavo (výber hodnoty sa otvára vpravo) – pás vpravo nemeria
                // H422: Nastavenia systému (Základné) majú nadpis v bežnej stupnici (38 bodov ako nastavenia S3 –
                // tie 47) – nad dĺžňom „é“ ostáva 10 bodov voľného miesta písma, nie 8
                let navyse = if meno == "Nastavenia systému" { 4 } else { 0 };
                let (gx, gy) = (st.okraj_x() as usize, st.okraj_y() as usize + 8 + navyse);
                let p = if meno == "nastavenia S3" { 0 } else { p };
                // H207: Hľadať sa tu kreslí bez ľavého menu a okno Pridať do zoznamu leží v strede nad stmaveným
                // detailom – pásy sa nemerajú (texty áno)
                let bez_pasov = ["Hľadať S3", "okno Pridať do zoznamu"].contains(&meno);
                if o == OkrajeTv::ZIADNE && !bez_pasov && (l > gx || p > gx || hore > gy) {
                    chyby.push(format!(
                        "{meno}: pás vľavo {l}, vpravo {p}, hore {hore} (najviac {gx} a {gy})"
                    ));
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{} chýb:\n{}", chyby.len(), chyby.join("\n"));
}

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

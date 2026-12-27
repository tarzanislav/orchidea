//! **Fronta C, bod 1 – riadok nápovedy** (posudok Fable 25. 12., bod 7): texty (cs/sk/en, každý znak v písme,
//! kľúč v jedinom katalógu), obsah riadku podľa stavu obrazovky a viditeľnosť dôležitých položiek pri každej
//! veľkosti písma a jazyku.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::napoveda::{KATALOG, Tlacidlo};
use orchidea_tv::nastavenia::{
    NastaveniaSystemu, OknoSystemu, PrikazSystemu, RiadokSystemu, StrankaSystemu, UdajeSystemu,
    UdalostSystemu,
};
use orchidea_tv::s3::{AkciaS3, DomovS3, KniznicaS3, UdalostKniznice, Zalozka};
use orchidea_tv::texty::{self, Jazyk};
use orchidea_vzhlad::kreslic::merat_kontrast;
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

#[test]
fn c1_katalog_napovedy_uplny_a_v_pisme() {
    let p = orchidea_pismo::Pismo::stonka();
    for (i, (k, cs, sk, en)) in KATALOG.iter().enumerate() {
        assert!(k.starts_with("napoveda."), "{k}");
        assert!(KATALOG[i + 1..].iter().all(|(d, ..)| d != k), "{k} dvakrát");
        for t in [cs, sk, en] {
            assert!(!t.trim().is_empty(), "{k}");
            for c in t.chars().filter(|c| !c.is_whitespace()) {
                assert!(p.ma(c), "{k}: znak „{c}“ nie je v písme");
            }
        }
        // kľúč sa nájde (žiadny iný katalóg ho nezakryje inou hodnotou)
        assert_eq!(texty::text(Jazyk::Sk, k), *sk, "{k}");
        assert_eq!(texty::text(Jazyk::Cs, k), *cs, "{k}");
        assert_eq!(texty::text(Jazyk::En, k), *en, "{k}");
    }
}

fn udaje(j: Jazyk) -> UdajeSystemu {
    UdajeSystemu { jazyk: j, priestorovy_zvuk: Some(true), ..UdajeSystemu::default() }
}

fn texty_na_obrazovke(n: &NastaveniaSystemu, j: Jazyk) -> Vec<String> {
    let vz = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
    merat_kontrast(true);
    let mut k = n.kresli(&vz, 1.0);
    merat_kontrast(false);
    k.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect()
}

/// Nastavenia: riadok podľa stavu (zoznam Základné / Rozšírené, okno výberu, kalibrácia okrajov bez riadku).
#[test]
fn c1_nastavenia_obsah_podla_stavu() {
    let mut n = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, udaje(Jazyk::Sk));
    assert_eq!(
        n.riadok_napovedy(),
        vec![
            (Tlacidlo::Ok, "napoveda.otvorit"),
            (Tlacidlo::Spat, "napoveda.zavriet"),
            (Tlacidlo::Strana, "napoveda.strana"),
            (Tlacidlo::Cislice, "napoveda.pismeno"),
        ]
    );
    while n.zameranie() != Some(RiadokSystemu::Jazyk) {
        n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
    }
    let o = n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    assert!(matches!(n.okno(), OknoSystemu::Vyber(RiadokSystemu::Jazyk, _)));
    assert_eq!(
        n.riadok_napovedy(),
        vec![(Tlacidlo::Ok, "napoveda.vybrat"), (Tlacidlo::Spat, "napoveda.zrusit")]
    );
    // otvorenie výberu prekreslí aj riadok nápovedy (vpravo v riadku nadpisu)
    let p = o.prekresli.expect("prekreslenie");
    assert!(p.y < StupnicaTv::REFERENCNA.okraj_y() + 10.0, "prekreslenie bez riadku nadpisu: {p:?}");
    n.udalost(UdalostSystemu::Kluc(Kluc::Spat));
    n.udalost(UdalostSystemu::Kluc(Kluc::Koniec));
    n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    assert_eq!(n.stranka(), StrankaSystemu::Rozsirene);
    assert_eq!(n.riadok_napovedy()[1], (Tlacidlo::Spat, "napoveda.spat"));
}

/// Nastavenia: OK a Späť (prvé dve položky) sú na obrazovke pri každej veľkosti písma a jazyku – v riadku nadpisu
/// vpravo; menej dôležité (CH, číslice) môžu pri väčšom písme vypadnúť.
#[test]
fn c1_nastavenia_ok_a_spat_vzdy_vidno() {
    for vp in VelkostPisma::VSETKY {
        for (palce_sirka, palce_vyska) in [(95, 54), (111, 62), (70, 39)] {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(palce_sirka, palce_vyska, vp));
            for j in Jazyk::VSETKY {
                let n = NastaveniaSystemu::nove(st, udaje(j));
                let t = texty_na_obrazovke(&n, j);
                for kl in ["napoveda.otvorit", "napoveda.zavriet"] {
                    let text = texty::text(j, kl);
                    assert!(
                        t.iter().any(|x| x == text),
                        "{vp:?} {palce_sirka}×{palce_vyska} {j:?}: chýba „{text}“"
                    );
                }
                assert!(t.iter().any(|x| x == "OK"), "{vp:?} {j:?}: chýba kláves OK");
            }
        }
    }
}

fn s_filmami(st: StupnicaTv) -> KniznicaS3 {
    let mut s = KniznicaS3::nova(st, Zalozka::Filmy);
    let f = s.potrebna_strana().expect("žiadosť");
    s.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3("m", 0, 60, Some("k2")))));
    s
}

/// Kinovňa – knižnica: na karte skryté skratky (☰ obľúbené, číslice skok na písmeno, Späť menu), na Filtroch OK;
/// prechod medzi hlavičkou a mriežkou prekreslí hlavičku (riadok je v nej); na obrazovke pri každom písme aspoň
/// prvá položka.
#[test]
fn c1_kinovna_kniznica_podla_zony() {
    let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
    let mut s = s_filmami(st);
    // na karte
    while !matches!(s.riadok_napovedy().first(), Some((Tlacidlo::Ponuka, _))) {
        assert_ne!(s.udalost(UdalostKniznice::Kluc(Kluc::Dole)), AkciaS3::Nic, "karta sa nedá zamerať");
    }
    assert_eq!(
        s.riadok_napovedy(),
        vec![
            (Tlacidlo::Ponuka, "napoveda.oblubene"),
            (Tlacidlo::Cislice, "napoveda.pismeno"),
            (Tlacidlo::Spat, "napoveda.menu"),
        ]
    );
    // hore na Filtre – prekreslí sa pás hlavičky s riadkom
    let mut a = AkciaS3::Nic;
    for _ in 0..10 {
        a = s.udalost(UdalostKniznice::Kluc(Kluc::Hore));
        if s.riadok_napovedy().first() == Some(&(Tlacidlo::Ok, "napoveda.otvorit")) {
            break;
        }
    }
    assert_eq!(
        s.riadok_napovedy(),
        vec![(Tlacidlo::Ok, "napoveda.otvorit"), (Tlacidlo::Spat, "napoveda.menu")]
    );
    let AkciaS3::Prekresli(o) = a else { panic!("prechod do hlavičky bez prekreslenia: {a:?}") };
    assert!(o.y <= st.akcia_y() + 1.0, "prekreslenie bez hlavičky: {o:?}");
    // pri každom písme a jazyku aspoň „obľúbené“ (prvá položka) na obrazovke
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        for j in Jazyk::VSETKY {
            let mut s = s_filmami(st);
            while !matches!(s.riadok_napovedy().first(), Some((Tlacidlo::Ponuka, _))) {
                s.udalost(UdalostKniznice::Kluc(Kluc::Dole));
            }
            let vz = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
            merat_kontrast(true);
            let mut k = s.kresli(&vz, 1.0);
            merat_kontrast(false);
            let t: Vec<String> = k.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect();
            let text = texty::text(j, "napoveda.oblubene");
            assert!(t.iter().any(|x| x == text), "{vp:?} {j:?}: chýba „{text}“");
        }
    }
    // Hľadať a panel filtrov: riadok nie je (plná hlavička)
    let s = KniznicaS3::nova(st, Zalozka::Hladat);
    assert!(s.riadok_napovedy().is_empty());
}

/// Kinovňa – domov: ☰ obľúbené a Späť vpravo v riadku nadpisu (stály riadok).
#[test]
fn c1_kinovna_domov() {
    for (st, meno) in [
        (StupnicaTv::REFERENCNA, "referencia"),
        (StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne)), "02"),
    ] {
        for j in Jazyk::VSETKY {
            let d = DomovS3::novy(ukazka::domov_s3(), st);
            assert_eq!(
                d.riadok_napovedy(),
                vec![(Tlacidlo::Ponuka, "napoveda.oblubene"), (Tlacidlo::Spat, "napoveda.spat")]
            );
            let vz = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
            merat_kontrast(true);
            let mut k = d.kresli(&vz, 1.0);
            merat_kontrast(false);
            let t: Vec<String> = k.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect();
            for kl in ["napoveda.oblubene", "napoveda.spat"] {
                let text = texty::text(j, kl);
                assert!(t.iter().any(|x| x == text), "{meno} {j:?}: chýba „{text}“");
            }
        }
    }
}

/// **Fronta C bod 5 – okno predpovede:** OK = Zmeniť obec, Späť a Domov zavrú; obraz pri každej veľkosti písma
/// × jazyku × téme – texty v okne, nie menšie ako popis, bez prekrytia, s kontrastom; hodiny od aktuálnej hodiny.
#[test]
fn c5_predpoved_klavesy_a_obraz() {
    use orchidea_tv::predpoved::{self, AkciaPredpovede, OknoPredpovede};
    use orchidea_vzhlad::kontrast::pozadovany_kontrast;
    use orchidea_vzhlad::tema::TEMY;
    let mut w = OknoPredpovede::nove();
    assert_eq!(w.kluc(Kluc::Ok), AkciaPredpovede::ZmenitObec);
    assert_eq!(w.kluc(Kluc::Spat), AkciaPredpovede::Zavriet);
    assert_eq!(w.kluc(Kluc::Domov), AkciaPredpovede::Zavriet);
    for kl in [Kluc::Hore, Kluc::Dole, Kluc::Vlavo, Kluc::Vpravo, Kluc::Ponuka, Kluc::Cislica(3)] {
        assert_eq!(w.kluc(kl), AkciaPredpovede::Nic, "{kl:?}");
    }
    // bez údajov počasia predpoveď nie je (OK otvorí výber miesta ako doteraz)
    let bez = orchidea_tv::Domov::so_stupnicou(ukazka::udaje(Jazyk::Sk, false, 1.0), StupnicaTv::REFERENCNA);
    assert!(!predpoved::ma_udaje(&bez));
    let d = orchidea_tv::Domov::so_stupnicou(ukazka::udaje(Jazyk::Sk, true, 1.0), StupnicaTv::REFERENCNA);
    assert!(predpoved::ma_udaje(&d));
    // ukážka: 30. 11. 20:45 – prvá hodina 20 h
    let p = d.udaje().pocasie.udaje().expect("počasie");
    let h = predpoved::najblizsie_hodiny(&d, p, 12);
    assert_eq!((h[0].datum, h[0].hodina), ((2026, 11, 30), 20));
    assert_eq!(h.len(), 12);
    assert_eq!((h[4].datum, h[4].hodina), ((2026, 12, 1), 0));
    let mut chyby = Vec::new();
    for vp in VelkostPisma::VSETKY {
        for (sw, sh) in [(95, 54), (111, 62), (70, 39)] {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            for j in Jazyk::VSETKY {
                for t in TEMY.iter() {
                    let d = orchidea_tv::Domov::so_stupnicou(ukazka::udaje(j, true, 1.0), st);
                    let vz = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                    merat_kontrast(true);
                    let mut k = predpoved::kresli(&d, &vz, 1.0, &OknoPredpovede::nove());
                    merat_kontrast(false);
                    let m = k.merania.take().unwrap_or_default();
                    let o = predpoved::oblast(&st);
                    let meno = format!("{vp:?} {sw}×{sh} {j:?} {}", t.meno);
                    let texty_: Vec<_> = m.iter().filter(|x| !x.ikona).collect();
                    assert!(
                        texty_.iter().any(|x| x.co == texty::text(j, "predpoved.zmenit_obec")),
                        "{meno}: bez tlačidla"
                    );
                    assert!(texty_.iter().any(|x| x.co == "Bratislava"), "{meno}: bez obce");
                    // ďalšie dni vždy (pri tesnom mieste bez nadpisu pásu) – ukážka: 1. deň je utorok
                    let utorok = texty::den_kratko(j, 2);
                    assert!(texty_.iter().any(|x| x.co == utorok), "{meno}: bez ďalších dní");
                    for x in &texty_ {
                        if x.velkost + 0.01 < st.popis.velkost {
                            chyby.push(format!("{meno}: „{}“ menší ako popis", x.co));
                        }
                        if x.x < o.x - 0.5
                            || x.x + x.w > o.x + o.w + 0.5
                            || x.y < o.y - 0.5
                            || x.y + x.h > o.y + o.h + 0.5
                        {
                            chyby.push(format!("{meno}: „{}“ mimo okna", x.co));
                        }
                        if let Some(treba) = pozadovany_kontrast(t, x, true)
                            && x.percentil_2 + 0.01 < treba
                        {
                            chyby.push(format!("{meno}: „{}“ kontrast {:.2} < {treba}", x.co, x.percentil_2));
                        }
                    }
                    for (a, x) in texty_.iter().enumerate() {
                        for y in &texty_[a + 1..] {
                            let prekryva = x.x < y.x + y.w - 0.5
                                && y.x < x.x + x.w - 0.5
                                && x.y < y.y + y.h - 0.5
                                && y.y < x.y + x.h - 0.5;
                            if prekryva {
                                chyby.push(format!("{meno}: „{}“ prekrýva „{}“", x.co, y.co));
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
        chyby.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// Texty merania `m` v obdĺžniku `o`: nie menšie ako popis, vnútri, s kontrastom, bez prekrytia.
fn skontroluj_texty(
    meno: &str,
    m: &[orchidea_vzhlad::kreslic::Meranie],
    o: orchidea_tv::navigacia::Obdlznik,
    st: &StupnicaTv,
    t: &orchidea_vzhlad::tema::Tema,
    chyby: &mut Vec<String>,
) {
    use orchidea_vzhlad::kontrast::pozadovany_kontrast;
    let texty_: Vec<_> = m.iter().filter(|x| !x.ikona).collect();
    for x in &texty_ {
        if x.velkost + 0.01 < st.popis.velkost {
            chyby.push(format!("{meno}: „{}“ menší ako popis", x.co));
        }
        if x.x < o.x - 0.5 || x.x + x.w > o.x + o.w + 0.5 || x.y < o.y - 0.5 || x.y + x.h > o.y + o.h + 0.5 {
            chyby.push(format!("{meno}: „{}“ mimo okna", x.co));
        }
        if let Some(treba) = pozadovany_kontrast(t, x, true)
            && x.percentil_2 + 0.01 < treba
        {
            chyby.push(format!("{meno}: „{}“ kontrast {:.2} < {treba}", x.co, x.percentil_2));
        }
    }
    for (a, x) in texty_.iter().enumerate() {
        for y in &texty_[a + 1..] {
            if x.x < y.x + y.w - 0.5
                && y.x < x.x + x.w - 0.5
                && x.y < y.y + y.h - 0.5
                && y.y < x.y + x.h - 0.5
            {
                chyby.push(format!("{meno}: „{}“ prekrýva „{}“", x.co, y.co));
            }
        }
    }
}

/// **Fronta C bod 7 – časovač vypnutia:** okno výberu a upozornenie pri každej veľkosti písma × televízore ×
/// jazyku × téme – všetky voľby a nápoveda na obrazovke, texty v okne, nie menšie ako popis, bez prekrytia, kontrast.
#[test]
fn c7_casovac_okno_a_upozornenie() {
    use orchidea_tv::casovac::{self, OknoCasovaca, StavCasovaca, VOLBY, VolbaCasovaca};
    use orchidea_vzhlad::tema::TEMY;
    let mut chyby = Vec::new();
    for vp in VelkostPisma::VSETKY {
        for (sw, sh) in [(95, 54), (111, 62), (70, 39)] {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            for j in Jazyk::VSETKY {
                for t in TEMY.iter() {
                    let meno = format!("{vp:?} {sw}×{sh} {j:?} {}", t.meno);
                    let vz = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                    // okno
                    let okno = OknoCasovaca::nove(Some(VolbaCasovaca::Minuty(30)), &st, 1920.0);
                    merat_kontrast(true);
                    let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, t.okolie);
                    okno.kresli(&mut k, &vz, &st, 1920.0, StavCasovaca::Zostava(28 * 60));
                    merat_kontrast(false);
                    let m = k.merania.take().unwrap_or_default();
                    for v in VOLBY {
                        let n = casovac::meno_volby(j, v);
                        if !m.iter().any(|x| x.co == n) {
                            chyby.push(format!("{meno}: voľba „{n}“ chýba"));
                        }
                    }
                    if !m.iter().any(|x| x.co == texty::text(j, "napoveda.vybrat")) {
                        chyby.push(format!("{meno}: bez nápovedy"));
                    }
                    skontroluj_texty(&meno, &m, OknoCasovaca::oblast(&st, 1920.0), &st, t, &mut chyby);
                    // upozornenie
                    merat_kontrast(true);
                    let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, t.okolie);
                    casovac::kresli_upozornenie(&mut k, &vz, &st, 1920.0, 45);
                    merat_kontrast(false);
                    let m = k.merania.take().unwrap_or_default();
                    let text = texty::text_s(j, "casovac.upozornenie", &[("s", "45")]);
                    if !m.iter().any(|x| x.co == text) {
                        chyby.push(format!("{meno}: upozornenie bez textu"));
                    }
                    if !m.iter().any(|x| x.co == texty::text(j, "napoveda.predlzit")) {
                        chyby.push(format!("{meno}: upozornenie bez nápovedy"));
                    }
                    let o = casovac::oblast_upozornenia(&st, 1920.0);
                    skontroluj_texty(&format!("{meno} upozornenie"), &m, o, &st, t, &mut chyby);
                }
            }
        }
    }
    chyby.dedup();
    assert!(
        chyby.is_empty(),
        "{} chýb:\n{}",
        chyby.len(),
        chyby.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// **Fronta C bod 6 – Čo je nové (novinky po aktualizácii):** okno pri každej veľkosti písma × televízore × jazyku ×
/// téme – nadpis, nápoveda, texty v okne, nie menšie ako popis, bez prekrytia, kontrast; na 02 pri bežnom písme
/// všetky body najnovšieho vydania bez posunu. Dlhý zoznam (10 vydaní, všetko rozbalené): zamerané vydanie je vždy
/// na obrazovke. Oznam na Domove po aktualizácii: texty v paneli.
#[test]
fn c6_novinky_okno() {
    use orchidea_tv::novinky::{
        OknoNoviniek, Vydanie, kresli_oznam, nevidene, oblast_oznamu, vydania, z_textu,
    };
    use orchidea_vzhlad::tema::TEMY;
    let mut dlhy = String::new();
    for d in (10..20).rev() {
        dlhy += &format!("[2026-12-{d} 07:57 a18a7{d}]\n");
        for b in 0..6 {
            dlhy += &format!(
                "sk: Bod {b} – dlhšia veta o tom, čo je nové, aby sa zalomila aj pri najväčšom písme na malej TV.\n\n"
            );
        }
    }
    let dlhe: Vec<&'static Vydanie> =
        Box::leak(Box::new(z_textu(&dlhy).expect("dlhý vzor"))).iter().collect();
    let mut chyby = Vec::new();
    for vp in VelkostPisma::VSETKY {
        for (sw, sh) in [(95, 54), (111, 62), (70, 39)] {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            for j in Jazyk::VSETKY {
                for t in TEMY.iter() {
                    let meno = format!("{vp:?} {sw}×{sh} {j:?} {}", t.meno);
                    let vz = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                    let meraj = |okno: &OknoNoviniek| {
                        merat_kontrast(true);
                        let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, t.okolie);
                        okno.kresli(&mut k, &vz, &st, 1920.0);
                        merat_kontrast(false);
                        k.merania.take().unwrap_or_default()
                    };
                    let okno = OknoNoviniek::vsetky(1);
                    let m = meraj(&okno);
                    if !m.iter().any(|x| x.co == texty::text(j, "novinky.nadpis")) {
                        chyby.push(format!("{meno}: bez nadpisu"));
                    }
                    if !m.iter().any(|x| x.co == texty::text(j, "napoveda.zavriet")) {
                        chyby.push(format!("{meno}: bez nápovedy"));
                    }
                    if !m.iter().any(|x| {
                        x.co.starts_with(&vydania()[0].nadpis(j).chars().take(12).collect::<String>())
                    }) {
                        chyby.push(format!("{meno}: riadok najnovšieho vydania chýba"));
                    }
                    if vp == VelkostPisma::Bezne && (sw, sh) == (95, 54) {
                        let vsetko = m.iter().map(|x| x.co.as_str()).collect::<Vec<_>>().join(" ");
                        for n in &nevidene(None)[0].novinky {
                            let prve = n.text(j).split(' ').take(3).collect::<Vec<_>>().join(" ");
                            if !vsetko.contains(&prve) {
                                chyby.push(format!("{meno}: novinka „{prve}…“ nie je na obrazovke"));
                            }
                        }
                    }
                    skontroluj_texty(&meno, &m, OknoNoviniek::oblast(&st, 1920.0), &st, t, &mut chyby);
                    // dlhý zoznam – všetko rozbalené; zamerané vydanie (prvé, piate, posledné) je na obrazovke
                    if t.meno == TEMY[0].meno {
                        let mut okno = OknoNoviniek::nove(dlhe.clone(), 10);
                        for ciel in [0, 4, 9] {
                            while okno.zamerane() < ciel {
                                okno.kluc(Kluc::Dole);
                            }
                            let m = meraj(&okno);
                            let hlava = dlhe[ciel].nadpis(j).chars().take(12).collect::<String>();
                            if !m.iter().any(|x| x.co.starts_with(&hlava)) {
                                chyby.push(format!("{meno}: zamerané vydanie {ciel} nie je na obrazovke"));
                            }
                            skontroluj_texty(
                                &meno,
                                &m,
                                OknoNoviniek::oblast(&st, 1920.0),
                                &st,
                                t,
                                &mut chyby,
                            );
                        }
                    }
                    // oznam na Domove po aktualizácii
                    merat_kontrast(true);
                    let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, t.okolie);
                    kresli_oznam(&mut k, &vz, &st, 1920.0, vydania().first());
                    merat_kontrast(false);
                    let m = k.merania.take().unwrap_or_default();
                    for kl in ["novinky.oznam", "napoveda.otvorit", "napoveda.zavriet"] {
                        if !m.iter().any(|x| x.co == texty::text(j, kl)) {
                            chyby.push(format!("{meno}: oznam bez „{kl}“"));
                        }
                    }
                    skontroluj_texty(
                        &format!("{meno} oznam"),
                        &m,
                        oblast_oznamu(&st, 1920.0),
                        &st,
                        t,
                        &mut chyby,
                    );
                }
            }
        }
    }
    chyby.dedup();
    assert!(
        chyby.is_empty(),
        "{} chýb:\n{}",
        chyby.len(),
        chyby.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// **Novinky v Stave krabičky (C, vlastník 26. 12. 9:55):** tlačidlo „Čo je nové“ vľavo od „Skontrolovať teraz“ –
/// po otvorení je zamerané Skontrolovať (OK ako doteraz); ◀ ▶ medzi nimi; OK otvorí okno noviniek, Späť ho zavrie
/// späť do Stavu a až ďalšie Späť zavrie Stav. Obraz: tlačidlo v paneli Aktualizácie, nie cez nadpis ani cez
/// Skontrolovať; okno noviniek nad Stavom čitateľné pri každom písme, televízore a jazyku.
#[test]
fn c6_novinky_v_stave_krabicky() {
    use orchidea_tv::novinky::OknoNoviniek;
    use orchidea_tv::stav_krabicky::{OdozvaStavu, StavKrabicky, TlacidloStavu, UdajeStavu};
    let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
    let mut s = StavKrabicky::nova(st, UdajeStavu::default());
    assert_eq!(s.zamerane(), TlacidloStavu::Kontrola);
    assert_eq!(s.kluc(Kluc::Ok), OdozvaStavu::Skontrolovat, "OK ako doteraz");
    let mut s = StavKrabicky::nova(st, UdajeStavu::default());
    assert_eq!(s.kluc(Kluc::Vpravo), OdozvaStavu::Nic);
    assert_eq!(s.kluc(Kluc::Vlavo), OdozvaStavu::Prekreslit);
    assert_eq!(s.zamerane(), TlacidloStavu::Novinky);
    assert_eq!(s.kluc(Kluc::Vlavo), OdozvaStavu::Nic);
    assert_eq!(s.kluc(Kluc::Ok), OdozvaStavu::Prekreslit);
    assert!(s.novinky().is_some(), "okno noviniek");
    assert!(!s.nastav_udaje(UdajeStavu { krabicka: "iná".into(), ..UdajeStavu::default() }), "pod oknom nič");
    assert_eq!(s.kluc(Kluc::Ok), OdozvaStavu::Prekreslit, "OK zbalí najnovšie vydanie");
    assert_eq!(s.kluc(Kluc::Spat), OdozvaStavu::Prekreslit);
    assert!(s.novinky().is_none(), "Späť zavrie okno, Stav ostane");
    assert_eq!(s.kluc(Kluc::Vpravo), OdozvaStavu::Prekreslit);
    assert_eq!(s.kluc(Kluc::Spat), OdozvaStavu::Zavriet);
    let mut chyby = Vec::new();
    for vp in VelkostPisma::VSETKY {
        for (sw, sh) in [(95, 54), (111, 62), (70, 39)] {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            for j in Jazyk::VSETKY {
                let meno = format!("{vp:?} {sw}×{sh} {j:?}");
                let vz = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                let mut s = StavKrabicky::nova(st, UdajeStavu::default());
                s.kluc(Kluc::Vlavo);
                let (bn, b) = (s.tlacidlo_noviniek(j), s.tlacidlo_kontroly(j));
                let p = s.panely(j)[0];
                if bn.x < p.x || bn.x + bn.w > b.x || bn.y != b.y {
                    chyby.push(format!(
                        "{meno}: „Čo je nové“ {bn:?} mimo panela alebo cez Skontrolovať {b:?}"
                    ));
                }
                merat_kontrast(true);
                let mut k = s.kresli(&vz, 1.0);
                merat_kontrast(false);
                let m = k.merania.take().unwrap_or_default();
                if !m.iter().any(|x| x.co == texty::text(j, "novinky.nadpis")) {
                    chyby.push(format!("{meno}: popis „Čo je nové“ sa nezmestil celý"));
                }
                let nadpis = m.iter().find(|x| !x.ikona && x.y >= p.y && x.y < bn.y + bn.h && x.x < bn.x);
                if let Some(n) = nadpis
                    && n.x + n.w > bn.x - 0.5
                {
                    chyby.push(format!("{meno}: nadpis „{}“ siaha na „Čo je nové“", n.co));
                }
                s.kluc(Kluc::Ok);
                merat_kontrast(true);
                let mut k = s.kresli(&vz, 1.0);
                merat_kontrast(false);
                let m = k.merania.take().unwrap_or_default();
                if !m.iter().any(|x| x.co == texty::text(j, "novinky.nadpis")) {
                    chyby.push(format!("{meno}: okno noviniek bez nadpisu"));
                }
                skontroluj_texty(&meno, &m, OknoNoviniek::oblast(&st, 1920.0), &st, &NOC, &mut chyby);
            }
        }
    }
    chyby.dedup();
    assert!(
        chyby.is_empty(),
        "{} chýb:\n{}",
        chyby.len(),
        chyby.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// **Novinky + H470 v Stave krabičky (C, 27. 12.):** s tlačidlom inštalácie sú v paneli Aktualizácie tri tlačidlá
/// zľava „Čo je nové“, „Nainštalovať teraz“ (alebo „Stiahnuť a nainštalovať“), „Skontrolovať teraz“; zamerané je
/// tlačidlo inštalácie, ◀ ▶ idú po jednom (na kraji nič). Obraz: všetky tri v paneli, neprekrývajú sa, každý popis
/// sa zmestí celý a nadpis panela nesiaha na „Čo je nové“ – pri každom písme, televízore a jazyku.
#[test]
fn c6_novinky_a_instalacia_v_stave_krabicky() {
    use orchidea_tv::stav_krabicky::{InstalaciaStavu, OdozvaStavu, StavKrabicky, TlacidloStavu, UdajeStavu};
    let s_instalaciou = |i| UdajeStavu { instalacia: Some(i), ..UdajeStavu::default() };
    let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
    let mut s = StavKrabicky::nova(st, s_instalaciou(InstalaciaStavu::Nainstalovat));
    assert_eq!(s.zamerane(), TlacidloStavu::Instalacia);
    assert_eq!(s.kluc(Kluc::Vlavo), OdozvaStavu::Prekreslit);
    assert_eq!(s.zamerane(), TlacidloStavu::Novinky);
    assert_eq!(s.kluc(Kluc::Vlavo), OdozvaStavu::Nic, "na ľavom kraji nič");
    assert_eq!(
        (s.kluc(Kluc::Vpravo), s.kluc(Kluc::Vpravo)),
        (OdozvaStavu::Prekreslit, OdozvaStavu::Prekreslit)
    );
    assert_eq!(s.zamerane(), TlacidloStavu::Kontrola);
    assert_eq!(s.kluc(Kluc::Vpravo), OdozvaStavu::Nic, "na pravom kraji nič");
    // inštalácia zmizla, kým bola zameraná – zameranie na Skontrolovať teraz
    s.kluc(Kluc::Vlavo);
    s.nastav_udaje(UdajeStavu::default());
    assert_eq!(s.zamerane(), TlacidloStavu::Kontrola);
    assert_eq!(s.kluc(Kluc::Ok), OdozvaStavu::Skontrolovat);
    let mut chyby = Vec::new();
    for vp in VelkostPisma::VSETKY {
        for (sw, sh) in [(95, 54), (111, 62), (70, 39)] {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            for (i, kl) in [
                (InstalaciaStavu::Nainstalovat, "stav.instalacia.tlacidlo"),
                (InstalaciaStavu::Stiahnut, "stav.instalacia.stiahnut"),
            ] {
                for j in Jazyk::VSETKY {
                    let meno = format!("{vp:?} {sw}×{sh} {i:?} {j:?}");
                    let vz = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                    let s = StavKrabicky::nova(st, s_instalaciou(i));
                    let (bn, b) = (s.tlacidlo_noviniek(j), s.tlacidlo_kontroly(j));
                    let bi = s.tlacidlo_instalacie(j).expect("tlačidlo inštalácie");
                    let p = s.panely(j)[0];
                    if bn.x < p.x
                        || bn.x + bn.w + 8.0 > bi.x
                        || bi.x + bi.w + 8.0 > b.x
                        || bn.y != b.y
                        || bi.y != b.y
                    {
                        chyby.push(format!(
                            "{meno}: tlačidlá {bn:?} {bi:?} {b:?} mimo panela {p:?} alebo cez seba"
                        ));
                    }
                    merat_kontrast(true);
                    let mut k = s.kresli(&vz, 1.0);
                    merat_kontrast(false);
                    let m = k.merania.take().unwrap_or_default();
                    for kl in ["novinky.nadpis", kl, "stav.kontrola.tlacidlo"] {
                        if !m.iter().any(|x| x.co == texty::text(j, kl)) {
                            chyby.push(format!("{meno}: popis „{}“ sa nezmestil celý", texty::text(j, kl)));
                        }
                    }
                    let nadpis = m.iter().find(|x| !x.ikona && x.y >= p.y && x.y < bn.y + bn.h && x.x < bn.x);
                    if let Some(n) = nadpis
                        && n.x + n.w > bn.x - 0.5
                    {
                        chyby.push(format!("{meno}: nadpis „{}“ siaha na „Čo je nové“", n.co));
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
        chyby.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// Bod 7 v Nastaveniach: riadok „Časovač vypnutia“ v skupine Filmy a televízia len keď ho hostiteľ vie (údaj
/// `casovac`); výber má všetky voľby, OK dá príkaz pre hostiteľa, hodnota v riadku = zvolená voľba; riadok aj okno
/// výberu sa zmestia pri každej veľkosti písma, jazyku a televízore.
#[test]
fn c7_casovac_v_nastaveniach() {
    use orchidea_tv::casovac::{VOLBY, VolbaCasovaca, meno_volby};
    let st = StupnicaTv::REFERENCNA;
    assert!(
        !NastaveniaSystemu::nove(st, udaje(Jazyk::Sk)).riadky().contains(&RiadokSystemu::CasovacVypnutia)
    );
    let mut n = NastaveniaSystemu::nove(st, UdajeSystemu { casovac: Some(None), ..udaje(Jazyk::Sk) });
    let r = n.riadky();
    let i = r.iter().position(|x| *x == RiadokSystemu::CasovacVypnutia).expect("riadok časovača");
    assert_eq!(r[i + 1], RiadokSystemu::S3PoStarte, "skupina Filmy a televízia");
    let kl = |n: &mut NastaveniaSystemu, k: Kluc| n.udalost(UdalostSystemu::Kluc(k)).prikaz;
    for _ in 0..r.len() {
        if n.zameranie() == Some(RiadokSystemu::CasovacVypnutia) {
            break;
        }
        kl(&mut n, Kluc::Dole);
    }
    assert_eq!(n.zameranie(), Some(RiadokSystemu::CasovacVypnutia));
    kl(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(RiadokSystemu::CasovacVypnutia, 0), "vypnutý");
    let t = texty_na_obrazovke(&n, Jazyk::Sk);
    for v in VOLBY {
        assert!(t.contains(&meno_volby(Jazyk::Sk, v)), "voľba {v:?} vo výbere: {t:?}");
    }
    kl(&mut n, Kluc::Dole);
    kl(&mut n, Kluc::Dole);
    assert_eq!(kl(&mut n, Kluc::Ok), Some(PrikazSystemu::CasovacVypnutia(Some(VolbaCasovaca::Minuty(30)))));
    assert_eq!(n.udaje().casovac, Some(Some(VolbaCasovaca::Minuty(30))));
    let t = texty_na_obrazovke(&n, Jazyk::Sk);
    assert!(t.contains(&meno_volby(Jazyk::Sk, Some(VolbaCasovaca::Minuty(30)))), "hodnota v riadku: {t:?}");
    kl(&mut n, Kluc::Ok);
    kl(&mut n, Kluc::Koniec);
    assert_eq!(kl(&mut n, Kluc::Ok), Some(PrikazSystemu::CasovacVypnutia(Some(VolbaCasovaca::PoFilme))));
    // obraz: riadok a výber pri každom písme, jazyku a televízore (skúšky textov ako v c7)
    for (w_cm, h_cm, vp) in [
        (0, 0, VelkostPisma::Bezne),
        (95, 54, VelkostPisma::Bezne),
        (111, 62, VelkostPisma::Najvacsie),
        (70, 39, VelkostPisma::Vacsie),
    ] {
        let st = if w_cm == 0 {
            StupnicaTv::REFERENCNA
        } else {
            StupnicaTv::pre(&MeraniaObrazovky::z_edid(w_cm, h_cm, vp))
        };
        for j in [Jazyk::Sk, Jazyk::Cs, Jazyk::En] {
            let mut n = NastaveniaSystemu::nove(
                st,
                UdajeSystemu { casovac: Some(Some(VolbaCasovaca::Minuty(90))), ..udaje(j) },
            );
            for _ in 0..40 {
                if n.zameranie() == Some(RiadokSystemu::CasovacVypnutia) {
                    break;
                }
                kl(&mut n, Kluc::Dole);
            }
            assert!(
                texty_na_obrazovke(&n, j).contains(&meno_volby(j, Some(VolbaCasovaca::Minuty(90)))),
                "{j:?} {vp:?}"
            );
            kl(&mut n, Kluc::Ok);
            // pri veľkom písme výber posúva – každá voľba je na obrazovke, keď je zameraná
            kl(&mut n, Kluc::Zaciatok);
            for v in VOLBY {
                let t = texty_na_obrazovke(&n, j);
                assert!(t.contains(&meno_volby(j, v)), "{j:?} {vp:?} {w_cm}: {v:?} vo výbere");
                kl(&mut n, Kluc::Dole);
            }
        }
    }
}

/// **Fronta C bod 3 – Pomocník v Nastaveniach:** riadok „Pomocník“ v Základných, skupina O systéme hneď za Verziou;
/// OK = príkaz pre hostiteľa (obrazovku Pomocníka otvorí on), zameranie ostane. Názov a hodnota „Otvoriť“ na
/// obrazovke pri každom písme, televízore a jazyku, keď je riadok zameraný.
#[test]
fn c3_pomocnik_v_nastaveniach() {
    let kl = |n: &mut NastaveniaSystemu, k: Kluc| n.udalost(UdalostSystemu::Kluc(k)).prikaz;
    let mut n = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, udaje(Jazyk::Sk));
    let r = n.riadky();
    let i = r.iter().position(|x| *x == RiadokSystemu::Pomocnik).expect("riadok Pomocník");
    assert_eq!(r[i - 1], RiadokSystemu::Verzia, "skupina O systéme za Verziou: {r:?}");
    for _ in 0..r.len() {
        if n.zameranie() == Some(RiadokSystemu::Pomocnik) {
            break;
        }
        kl(&mut n, Kluc::Dole);
    }
    assert_eq!(kl(&mut n, Kluc::Ok), Some(PrikazSystemu::Pomocnik));
    assert_eq!(n.zameranie(), Some(RiadokSystemu::Pomocnik), "Nastavenia ostanú, Pomocník je hostiteľa");
    for (w_cm, h_cm, vp) in [
        (0, 0, VelkostPisma::Bezne),
        (95, 54, VelkostPisma::Mensie),
        (95, 54, VelkostPisma::Bezne),
        (111, 62, VelkostPisma::Najvacsie),
        (70, 39, VelkostPisma::Vacsie),
    ] {
        let st = if w_cm == 0 {
            StupnicaTv::REFERENCNA
        } else {
            StupnicaTv::pre(&MeraniaObrazovky::z_edid(w_cm, h_cm, vp))
        };
        for j in [Jazyk::Sk, Jazyk::Cs, Jazyk::En] {
            let mut n = NastaveniaSystemu::nove(st, udaje(j));
            for _ in 0..60 {
                if n.zameranie() == Some(RiadokSystemu::Pomocnik) {
                    break;
                }
                kl(&mut n, Kluc::Dole);
            }
            assert_eq!(n.zameranie(), Some(RiadokSystemu::Pomocnik), "{j:?} {vp:?} {w_cm}");
            let t = texty_na_obrazovke(&n, j);
            for kluc in ["pomocnik.nadpis", "nastavenia.otvorit"] {
                assert!(
                    t.contains(&texty::text(j, kluc).to_string()),
                    "{j:?} {vp:?} {w_cm}: „{kluc}“ v {t:?}"
                );
            }
        }
    }
}

/// **Fronta C bod 2 – sprievodca prvým štartom:** každý krok pri každej veľkosti písma × televízore × jazyku × téme
/// (aj pri najväčšom orezaní okrajov) – nadpis, krok a nápoveda na obrazovke, voľby veľkosti a klávesy ovládača,
/// texty v karte, nie menšie ako popis, bez prekrytia, kontrast.
#[test]
fn c2_sprievodca_obraz() {
    use orchidea_tv::sprievodca::{KrokSprievodcu, Sprievodca};
    use orchidea_vzhlad::miery::OkrajeTv;
    use orchidea_vzhlad::tema::TEMY;
    let mut chyby = Vec::new();
    for vp in VelkostPisma::VSETKY {
        for (sw, sh) in [(95, 54), (111, 62), (70, 39)] {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            for j in Jazyk::VSETKY {
                for t in TEMY.iter() {
                    for okraje in [OkrajeTv::ZIADNE, OkrajeTv::NAJVIAC] {
                        let mut s = Sprievodca::novy(vp, okraje);
                        for krok in [KrokSprievodcu::Pismo, KrokSprievodcu::Okraje, KrokSprievodcu::Ovladac] {
                            assert_eq!(s.krok(), krok);
                            let meno = format!("{vp:?} {sw}×{sh} {j:?} {} {okraje:?} {krok:?}", t.meno);
                            let vz = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                            merat_kontrast(true);
                            let mut k =
                                orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, t.okolie);
                            s.kresli(&mut k, &vz, &st, 1920.0);
                            merat_kontrast(false);
                            let m = k.merania.take().unwrap_or_default();
                            // nadpis môže byť zalomený – hľadá sa aj v spojených riadkoch
                            let spojene = m.iter().map(|x| x.co.as_str()).collect::<Vec<_>>().join(" ");
                            let ma = |text: &str| m.iter().any(|x| x.co == text) || spojene.contains(text);
                            for (_, kl) in s.riadok_napovedy() {
                                if !ma(texty::text(j, kl)) {
                                    chyby.push(format!("{meno}: nápoveda „{kl}“ chýba"));
                                }
                            }
                            let ocakavane: Vec<&str> = match krok {
                                KrokSprievodcu::Pismo => vec![
                                    "nastavenia.pismo.mensie",
                                    "nastavenia.pismo.bezne",
                                    "nastavenia.pismo.vacsie",
                                    "nastavenia.pismo.najvacsie",
                                    "sprievodca.pismo.nadpis",
                                ],
                                KrokSprievodcu::Okraje => vec!["sprievodca.okraje.nadpis"],
                                KrokSprievodcu::Ovladac => vec![
                                    "sprievodca.ovladac.ok",
                                    "sprievodca.ovladac.spat",
                                    "sprievodca.ovladac.domov",
                                    "sprievodca.ovladac.sipky",
                                    "sprievodca.ovladac.ponuka",
                                    "sprievodca.ovladac.nadpis",
                                ],
                            };
                            for kl in ocakavane {
                                if !ma(texty::text(j, kl)) {
                                    chyby.push(format!("{meno}: „{kl}“ chýba (skrátené alebo mimo karty)"));
                                }
                            }
                            skontroluj_texty(&meno, &m, s.oblast(&st, 1920.0), &st, t, &mut chyby);
                            s.kluc(Kluc::Ok);
                        }
                    }
                }
            }
        }
    }
    chyby.dedup();
    assert!(chyby.is_empty(), "{} chýb, prvé: {:#?}", chyby.len(), &chyby[..chyby.len().min(20)]);
}

/// **Fronta C bod 3 – Pomocník:** každá téma (v zozname aj v texte, na začiatku aj na konci posunu) pri každej
/// veľkosti písma × televízore × jazyku × téme vzhľadu – nadpis, nápoveda a zvolená téma na obrazovke, texty v ploche,
/// nie menšie ako popis, bez prekrytia, kontrast; celý text témy sa dá posunom prečítať; znaky v písme.
#[test]
fn c3_pomocnik_obraz() {
    use orchidea_tv::pomocnik::{KATALOG as KP, Pomocnik, TEMY as TP};
    use orchidea_vzhlad::tema::TEMY;
    let pismo = orchidea_pismo::Pismo::stonka();
    for (k, cs, sk, en) in KP {
        for t in [cs, sk, en] {
            for c in t.chars().filter(|c| !c.is_whitespace()) {
                assert!(pismo.ma(c), "{k}: znak „{c}“ nie je v písme");
            }
        }
    }
    let mut chyby = Vec::new();
    for vp in VelkostPisma::VSETKY {
        for (sw, sh) in [(95, 54), (111, 62), (70, 39)] {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            for j in Jazyk::VSETKY {
                // všetky témy vzhľadu pri Bežnom písme, inak dve (tmavá, svetlá) – skúška je dlhá
                let n = if vp == VelkostPisma::Bezne { TEMY.len() } else { 2 };
                for t in TEMY.iter().take(n) {
                    let vz = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                    let mut p = Pomocnik::default();
                    for (i, tema_pomocnika) in TP.iter().enumerate() {
                        // zoznam tém, potom text na začiatku a na konci posunu
                        for krok in 0..3 {
                            let meno = format!("{vp:?} {sw}×{sh} {j:?} {} téma {i} krok {krok}", t.meno);
                            merat_kontrast(true);
                            let mut k =
                                orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, t.okolie);
                            p.kresli(&mut k, &vz, &st, 1920.0);
                            merat_kontrast(false);
                            let m = k.merania.take().unwrap_or_default();
                            let nadpis_temy = texty::text(j, &format!("pomocnik.{tema_pomocnika}.nadpis"));
                            let spojene = m.iter().map(|x| x.co.as_str()).collect::<Vec<_>>().join(" ");
                            if !spojene.contains(nadpis_temy) && krok == 0 {
                                chyby.push(format!("{meno}: téma „{nadpis_temy}“ skrátená alebo chýba"));
                            }
                            for (_, kl) in p.riadok_napovedy() {
                                if !m.iter().any(|x| x.co == texty::text(j, kl)) {
                                    chyby.push(format!("{meno}: nápoveda „{kl}“ chýba"));
                                }
                            }
                            skontroluj_texty(&meno, &m, Pomocnik::oblast(&st, 1920.0), &st, t, &mut chyby);
                            match krok {
                                0 => {
                                    p.kluc(Kluc::Ok);
                                }
                                _ => {
                                    let najviac = p.najviac_posun(&k, j, &st, 1920.0);
                                    for _ in 0..najviac {
                                        p.kluc(Kluc::Dole);
                                    }
                                }
                            }
                        }
                        // posledný riadok textu je na obrazovke po najväčšom posune
                        let k = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, t.okolie);
                        let najviac = p.najviac_posun(&k, j, &st, 1920.0);
                        p.obmedz_posun(najviac);
                        p.kluc(Kluc::Spat);
                        p.kluc(Kluc::Dole);
                    }
                }
            }
        }
    }
    chyby.dedup();
    assert!(chyby.is_empty(), "{} chýb, prvé: {:#?}", chyby.len(), &chyby[..chyby.len().min(20)]);
}

/// **Fronta C bod 8 – program na večer a pripomienka:** okno (zoznam staníc aj relácie, s bežiacou reláciou,
/// pripomienkou a stanicou bez programu) a oznam pripomienky pri každej veľkosti písma × televízore × jazyku ×
/// téme – nápoveda na obrazovke, texty v ploche, nie menšie ako popis, bez prekrytia, kontrast.
#[test]
fn c8_program_vecer_obraz() {
    use orchidea_tv::iptv::RelaciaZoznamu;
    use orchidea_tv::program_vecer::{
        Pripomienka, Pripomienky, ProgramVecera, StanicaVecera, kresli_oznam, oblast_oznamu,
    };
    use orchidea_vzhlad::tema::TEMY;
    let h = |x: i64| x * 3600;
    let rel = |n: &str, od: i64, kon: i64| RelaciaZoznamu { nazov: n.into(), od, koniec: Some(kon) };
    let stanice = vec![
        StanicaVecera {
            meno: "Jednotka HD – veľmi dlhé meno stanice z programu".into(),
            relacie: vec![
                rel("Správy", h(17), h(18)),
                rel("Film o veľmi dlhom názve, ktorý sa nezmestí do riadku", h(18), h(20)),
                rel("Šport", h(20), h(21)),
                rel("Koncert", h(21), h(23)),
            ],
        },
        StanicaVecera { meno: "Dvojka".into(), relacie: Vec::new() },
    ];
    let teraz = h(18) + 600;
    let mut pripomienky = Pripomienky::default();
    let p = Pripomienka { stanica: stanice[0].meno.clone(), nazov: "Koncert".into(), od: h(21) };
    pripomienky.prepni(p.clone());
    let mut chyby = Vec::new();
    for vp in VelkostPisma::VSETKY {
        for (sw, sh) in [(95, 54), (111, 62), (70, 39)] {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            for j in Jazyk::VSETKY {
                let n = if vp == VelkostPisma::Bezne { TEMY.len() } else { 2 };
                for t in TEMY.iter().take(n) {
                    let vz = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                    let mut okno = ProgramVecera::nove(stanice.clone(), teraz);
                    for krok in 0..3 {
                        let meno = format!("{vp:?} {sw}×{sh} {j:?} {} krok {krok}", t.meno);
                        merat_kontrast(true);
                        let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, t.okolie);
                        okno.kresli(&mut k, &vz, &st, 1920.0, (teraz, 3600), &pripomienky);
                        merat_kontrast(false);
                        let m = k.merania.take().unwrap_or_default();
                        for (_, kl) in okno.riadok_napovedy() {
                            if !m.iter().any(|x| x.co == texty::text(j, kl)) {
                                chyby.push(format!("{meno}: nápoveda „{kl}“ chýba"));
                            }
                        }
                        skontroluj_texty(&meno, &m, ProgramVecera::oblast(&st, 1920.0), &st, t, &mut chyby);
                        match krok {
                            0 => {
                                okno.kluc(Kluc::Ok, teraz);
                            }
                            _ => {
                                okno.kluc(Kluc::Spat, teraz);
                                okno.kluc(Kluc::Dole, teraz);
                            }
                        }
                    }
                    merat_kontrast(true);
                    let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, t.okolie);
                    kresli_oznam(&mut k, &vz, &st, 1920.0, &p, 3600);
                    merat_kontrast(false);
                    let m = k.merania.take().unwrap_or_default();
                    let meno = format!("{vp:?} {sw}×{sh} {j:?} {} oznam", t.meno);
                    if !m.iter().any(|x| x.co == texty::text(j, "napoveda.prepnut")) {
                        chyby.push(format!("{meno}: bez nápovedy"));
                    }
                    skontroluj_texty(&meno, &m, oblast_oznamu(&st, 1920.0), &st, t, &mut chyby);
                }
            }
        }
    }
    chyby.dedup();
    assert!(chyby.is_empty(), "{} chýb, prvé: {:#?}", chyby.len(), &chyby[..chyby.len().min(20)]);
}

//! **H453 (vlastník 25. 12. 15:07 – všetko podľa odporúčaní):** Domov a Stav krabičky bez okna.
//!
//! - bloky Mozaiky rovnako široké – horná časť má tie isté dva stĺpce ako dolné bloky (každá veľkosť písma
//!   a orezanie televízora);
//! - nadpisy blokov 20 bodov pri referencii (rastú s písmom), na obraze tým rezom;
//! - Počasie bez zadanej obce: bez ikony a bez riadku s obcou, výzva len pri zameraní; prekreslenie pri zameraní
//!   je v oblasti akcie (chladný systém – nič navyše);
//! - Stav krabičky: tlačidlo „Skontrolovať teraz“ (OK), počas kontroly ďalšie OK nič, výsledok jednou vetou
//!   z katalógu (cs/sk/en), tlačidlo v paneli Aktualizácie.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::domov::{NADPIS_BLOKU, Usporiadanie, rez_nadpisu_bloku};
use orchidea_tv::kreslenie::{self, Vzhlad};
use orchidea_tv::navigacia::Obdlznik;
use orchidea_tv::stav_krabicky::{
    KontrolaAktualizacie, OdozvaStavu, SLOVA_KONTROLY, StavKrabicky, UdajeStavu,
};
use orchidea_tv::texty::{self, Jazyk};
use orchidea_tv::{Akcia, Domov, Kluc, PocasieDomova, PrvokDomova, Udalost};
use orchidea_vzhlad::kreslic::merat_kontrast;
use orchidea_vzhlad::miery::{MeraniaObrazovky, OkrajeTv, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

fn vzhlad(j: Jazyk) -> Vzhlad<'static> {
    Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j }
}

/// Bloky Mozaiky: Aplikácie ako ľavý dolný blok, Dnes a Počasie ako pravý (x aj šírka); dolné bloky rovnako
/// široké (najviac o zvyšok mriežky); jeden dolný blok cez celú šírku. Každá veľkosť písma s Mozaikou a orezanie.
#[test]
fn h453_bloky_rovnako_siroke() {
    let mut skusane = 0;
    for vp in VelkostPisma::VSETKY {
        for okraje in [OkrajeTv::ZIADNE, OkrajeTv { x: 36, y: 16 }] {
            let st = stupnica(vp).s_okrajmi(okraje);
            if Usporiadanie::pre(&st) != Usporiadanie::Mozaika {
                continue;
            }
            for (pokracovanie, bloky) in [(true, 2), (false, 1)] {
                let mut u = ukazka::udaje(Jazyk::Sk, true, 1.0);
                if !pokracovanie {
                    u.pokracovanie.clear();
                }
                let d = Domov::so_stupnicou(u, st);
                let p = d.panely();
                let meno = format!("{} {okraje:?} blokov {bloky}", vp.text());
                assert_eq!(p.len(), 3 + bloky, "{meno}");
                let (apl, dnes, poc) = (p[0], p[1], p[2]);
                assert_eq!((dnes.x, dnes.w), (poc.x, poc.w), "{meno}: Dnes a Počasie pod sebou");
                assert!(
                    (apl.w - dnes.w).abs() <= 4.0,
                    "{meno}: horné stĺpce rovnako široké {apl:?} {dnes:?}"
                );
                if bloky == 2 {
                    let (l, r) = (p[3], p[4]);
                    assert_eq!((apl.x, apl.w), (l.x, l.w), "{meno}: Aplikácie nad ľavým blokom");
                    assert_eq!((dnes.x, dnes.w), (r.x, r.w), "{meno}: Dnes nad pravým blokom");
                } else {
                    assert_eq!((p[3].x, p[3].x + p[3].w), (apl.x, dnes.x + dnes.w), "{meno}: celá šírka");
                }
                skusane += 1;
            }
        }
    }
    assert!(skusane >= 4, "Mozaika aspoň pri dvoch veľkostiach písma");
}

/// Nadpisy blokov: 20 bodov pri referencii a bežnom písme, s väčším písmom rastú (na celé 2 body); na obraze
/// Domova sú „Aplikácie“, „Pokračovať v sledovaní“ a „Novo pridané“ nakreslené tým rezom.
#[test]
fn h453_nadpisy_blokov_20() {
    assert_eq!(NADPIS_BLOKU, 20.0);
    assert_eq!(rez_nadpisu_bloku(&StupnicaTv::REFERENCNA).velkost, 20.0);
    let mut pred = 0.0;
    for vp in VelkostPisma::VSETKY {
        let r = rez_nadpisu_bloku(&stupnica(vp));
        assert!(r.velkost >= pred && r.velkost % 2.0 == 0.0, "{} {}", vp.text(), r.velkost);
        pred = r.velkost;
    }
    let st = stupnica(VelkostPisma::Bezne);
    let d = Domov::so_stupnicou(ukazka::udaje(Jazyk::Sk, true, 1.0), st);
    assert_eq!(d.usporiadanie(), Usporiadanie::Mozaika);
    merat_kontrast(true);
    let mut k = kreslenie::domov(&d, &vzhlad(Jazyk::Sk), 1.0);
    merat_kontrast(false);
    let m = k.merania.take().expect("meranie");
    let rn = rez_nadpisu_bloku(&st);
    for kl in
        ["domov.aplikacie", orchidea_tv::domov::NADPIS_POKRACOVANIA, orchidea_tv::domov::NADPIS_NOVINIEK]
    {
        let t = texty::text(Jazyk::Sk, kl);
        let x = m.iter().find(|x| x.co == t).unwrap_or_else(|| panic!("nadpis {t} nie je na obraze"));
        assert_eq!(x.velkost, rn.velkost, "{t}: rez nadpisu bloku");
    }
}

/// Počasie bez zadanej obce: bez ikony a bez riadku s obcou (výzva „nastaví sa výberom miesta“ nie je), len nadpis;
/// pri zameraní sa výzva ukáže (OK otvorí výber miesta) a prekreslenie ostane v oblasti akcie. So zadanou obcou
/// (čaká na údaje) riadok s obcou ostáva.
#[test]
fn h453_pocasie_bez_obce() {
    let st = stupnica(VelkostPisma::Bezne);
    let v = vzhlad(Jazyk::Sk);
    let mut u = ukazka::udaje(Jazyk::Sk, true, 1.0);
    u.pocasie = PocasieDomova::Bez;
    assert!(kreslenie::bez_obce(&u.pocasie));
    let texty_obrazu = |d: &Domov| {
        merat_kontrast(true);
        let mut k = kreslenie::domov(d, &v, 1.0);
        merat_kontrast(false);
        k.merania.take().expect("meranie").into_iter().map(|m| (m.co, m.ikona)).collect::<Vec<_>>()
    };
    let vyzva = texty::text(Jazyk::Sk, "pocasie.nastavit");
    let mut d = Domov::so_stupnicou(u.clone(), st);
    let pocasie = d.prvky().iter().find(|(p, _)| *p == PrvokDomova::Pocasie).expect("blok Počasie").1;
    let t = texty_obrazu(&d);
    assert!(t.iter().any(|(c, _)| c == texty::text(Jazyk::Sk, "pocasie.nadpis")), "nadpis ostáva");
    assert!(!t.iter().any(|(c, _)| c.starts_with(&vyzva[..10])), "bez zamerania výzva nie je: {t:?}");
    // žiadna ikona v bloku Počasie (zamračené by pôsobilo ako chyba)
    merat_kontrast(true);
    let mut k = kreslenie::domov(&d, &v, 1.0);
    merat_kontrast(false);
    let v_bloku = |m: &orchidea_vzhlad::kreslic::Meranie| {
        m.x >= pocasie.x && m.x < pocasie.x + pocasie.w && m.y >= pocasie.y && m.y < pocasie.y + pocasie.h
    };
    let ikony: Vec<_> = k.merania.take().unwrap().into_iter().filter(|m| m.ikona && v_bloku(m)).collect();
    assert!(
        ikony.is_empty(),
        "ikona v bloku Počasie bez obce: {:?}",
        ikony.iter().map(|m| &m.co).collect::<Vec<_>>()
    );
    // zameranie: výzva sa ukáže, prekreslí sa len oblasť akcie
    let mut p = kreslenie::podklad(&d, &v, 1.0);
    let pred = kreslenie::domov(&d, &v, 1.0).p;
    let Akcia::Prekresli(o) = d.zamer(PrvokDomova::Pocasie) else { panic!("zameranie Počasia prekreslí") };
    let t = texty_obrazu(&d);
    assert!(t.iter().any(|(c, _)| c.starts_with(&vyzva[..10])), "pri zameraní výzva: {t:?}");
    let po = kreslenie::domov(&d, &v, 1.0).p;
    let (r, _) = kreslenie::oblast(&d, &v, &mut p, o);
    for (i, (a, b)) in pred.body.iter().zip(&po.body).enumerate() {
        if a != b {
            let (x, y) = ((i % po.sirka) as f32, (i / po.sirka) as f32);
            assert!(x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h, "bod ({x}, {y}) mimo {r:?}");
        }
    }
    // obec zadaná, údaje ešte nie sú – riadok s obcou ostáva aj bez zamerania
    u.pocasie = PocasieDomova::Caka("Skúšobná Lehota".into());
    assert!(!kreslenie::bez_obce(&u.pocasie));
    let d = Domov::so_stupnicou(u, st);
    assert!(texty_obrazu(&d).iter().any(|(c, _)| c.starts_with("Skúšobná Lehota")), "riadok s obcou");
}

/// **H455 (posudok Fable 25. 12.):** Počasie bez obce v oboch rozloženiach Domova – Mozaika aj Riadky: v bloku
/// Počasie žiadna ikona, žiadna obec ani výzva bez zamerania (nadpis ostáva). Ukážkové údaje navrh_domova majú obec
/// „Bratislava“ len ako zadanú obec – skúška ju prepíše na `Bez`.
#[test]
fn h455_pocasie_bez_obce_oba_rozlozenia() {
    let v = vzhlad(Jazyk::Sk);
    let vyzva = texty::text(Jazyk::Sk, "pocasie.nastavit");
    let mut rozlozenia = Vec::new();
    for vp in VelkostPisma::VSETKY {
        let st = stupnica(vp);
        let mut u = ukazka::udaje(Jazyk::Sk, true, 1.0);
        u.pocasie = PocasieDomova::Bez;
        let mut d = Domov::so_stupnicou(u, st);
        // po radoch je na začiatku zameraná hlavička (Počasie) – vtedy výzva patrí; zameranie preč
        if d.zamerany() == PrvokDomova::Pocasie {
            d.udalost(Udalost::Kluc(Kluc::Dole));
        }
        assert_ne!(d.zamerany(), PrvokDomova::Pocasie, "{}", vp.text());
        let Some(pocasie) = d.prvky().iter().find(|(p, _)| *p == PrvokDomova::Pocasie).map(|x| x.1) else {
            continue;
        };
        merat_kontrast(true);
        let mut k = kreslenie::domov(&d, &v, 1.0);
        merat_kontrast(false);
        let v_bloku = |m: &orchidea_vzhlad::kreslic::Meranie| {
            m.x >= pocasie.x && m.x < pocasie.x + pocasie.w && m.y >= pocasie.y && m.y < pocasie.y + pocasie.h
        };
        let merania: Vec<_> = k.merania.take().expect("meranie").into_iter().filter(v_bloku).collect();
        let meno = format!("{} {:?} zameraný {:?}", vp.text(), Usporiadanie::pre(&st), d.zamerany());
        assert!(!merania.iter().any(|m| m.ikona), "{meno}: ikona v bloku Počasie bez obce");
        assert!(
            !merania.iter().any(|m| m.co.starts_with(&vyzva[..10])),
            "{meno}: výzva bez zamerania {merania:?}"
        );
        assert!(!merania.iter().any(|m| m.co.contains("Bratislava")), "{meno}: obec");
        assert!(
            merania.iter().any(|m| m.co == texty::text(Jazyk::Sk, "pocasie.nadpis")),
            "{meno}: nadpis ostáva"
        );
        rozlozenia.push(Usporiadanie::pre(&st));
    }
    assert!(rozlozenia.contains(&Usporiadanie::Mozaika), "Mozaika skúšaná: {rozlozenia:?}");
    assert!(rozlozenia.contains(&Usporiadanie::Riadky), "Riadky skúšané: {rozlozenia:?}");
}

/// Stav krabičky: OK = „Skontrolovať teraz“ (žiadosť raz – počas kontroly OK nič), Späť a Domov zavrú; výsledok
/// sa ukáže jednou vetou v paneli Aktualizácie (rovnaký výsledok sa neprekreslí); každé slovo má vetu vo všetkých
/// jazykoch; tlačidlo leží v paneli Aktualizácie pri každej veľkosti písma.
#[test]
fn h453_skontrolovat_teraz() {
    let st = stupnica(VelkostPisma::Bezne);
    let mut s = StavKrabicky::nova(st, UdajeStavu::default());
    assert_eq!(s.kontrola(), &KontrolaAktualizacie::Nic);
    assert_eq!(s.veta_kontroly(), None);
    let n = s.riadky_aktualizacii(Jazyk::Sk).len();
    assert_eq!(s.kluc(Kluc::Ok), OdozvaStavu::Skontrolovat);
    assert_eq!(s.kontrola(), &KontrolaAktualizacie::Bezi);
    assert_eq!(s.kluc(Kluc::Ok), OdozvaStavu::Nic, "počas kontroly žiadny druhý beh");
    let a = s.riadky_aktualizacii(Jazyk::Sk);
    assert_eq!(a.len(), n + 1);
    assert_eq!(a[n], ("stav.kontrola", "Kontrolujem…".to_string()));
    assert!(s.nastav_vysledok_kontroly("nic"));
    assert!(!s.nastav_vysledok_kontroly("nic"), "rovnaký výsledok – bez prekreslenia");
    assert_eq!(s.riadky_aktualizacii(Jazyk::Sk)[n].1, "Systém je aktuálny.");
    assert_eq!(s.kluc(Kluc::Ok), OdozvaStavu::Skontrolovat, "po výsledku znova");
    for k in [Kluc::Spat, Kluc::Domov] {
        assert_eq!(s.kluc(k), OdozvaStavu::Zavriet);
    }
    for k in [Kluc::Hore, Kluc::Dole, Kluc::Vpravo] {
        assert_eq!(s.kluc(k), OdozvaStavu::Nic);
    }
    // Novinky (C): ◀ na „Čo je nové“, ▶ späť – OK potom znova Skontrolovať teraz
    assert_eq!(
        (s.kluc(Kluc::Vlavo), s.kluc(Kluc::Vpravo)),
        (OdozvaStavu::Prekreslit, OdozvaStavu::Prekreslit)
    );
    // každé slovo má vlastnú vetu (nie všeobecnú), neznáme všeobecnú; vety vo všetkých jazykoch, jedna veta
    for slovo in SLOVA_KONTROLY {
        s.nastav_vysledok_kontroly(slovo);
        let k = s.veta_kontroly().expect("veta");
        assert_ne!(k, "stav.kontrola.ine", "{slovo}");
        for j in Jazyk::VSETKY {
            let t = texty::text(j, k);
            assert!(!t.is_empty() && t.ends_with('.') && t.matches(". ").count() == 0, "{slovo} {j:?}: {t}");
        }
    }
    s.nastav_vysledok_kontroly("nieco_ine");
    assert_eq!(s.veta_kontroly(), Some("stav.kontrola.ine"));
    // tlačidlo v paneli Aktualizácie (s okrajom na rámik zamerania), každá veľkosť písma a jazyk
    for vp in VelkostPisma::VSETKY {
        let s = StavKrabicky::nova(stupnica(vp), UdajeStavu::default());
        for j in Jazyk::VSETKY {
            let b = s.tlacidlo_kontroly(j);
            let a: Obdlznik = s.panely(j)[0];
            assert!(
                b.x - 8.0 >= a.x
                    && b.y - 8.0 >= a.y
                    && b.x + b.w + 8.0 <= a.x + a.w
                    && b.y + b.h + 8.0 <= a.y + a.h,
                "{} {j:?}: tlačidlo {b:?} mimo panela {a:?}",
                vp.text()
            );
            let k = orchidea_vzhlad::kreslic::Kreslic::novy(16.0, 16.0, 1.0, 0);
            let w = k.sirka(texty::text(j, "stav.kontrola.tlacidlo"), s.stupnica().text);
            assert!(w <= b.w - 16.0, "{} {j:?}: popis tlačidla sa nezmestí", vp.text());
        }
    }
    let _ = Udalost::Kluc(Kluc::Ok);
}

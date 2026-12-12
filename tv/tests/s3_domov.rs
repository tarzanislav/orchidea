//! Domov servera S3 – model aj nakreslený obraz: každá karta je dosiahnuteľná ovládačom a po pohybe celá
//! v bezpečnej ploche; OK otvorí detail; obrázky sa pýtajú raz; zamknutý plagát je rozmazaný; text v bezpečnej
//! ploche, nie menší ako popis, bez prekrytia, kontrast; práve jeden rámik zamerania; prekreslí sa len zmenená
//! oblasť (zmenené body ležia v `AkciaS3::Prekresli`).

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{AkciaS3, DomovS3, UdalostDomovaS3};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, OkrajeTv, StupnicaTv, TV_AKCIA_BEZ_OREZANIA_X, TV_AKCIA_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};
use std::collections::BTreeSet;

const PLNE: bool = cfg!(target_arch = "x86_64");

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

fn s_obrazkami(st: StupnicaTv) -> DomovS3 {
    let d = ukazka::domov_s3();
    let obr = ukazka::obrazky_s3(&d);
    let mut s = DomovS3::novy(d, st);
    for (id, p) in obr {
        s.udalost(UdalostDomovaS3::Obrazok(id, p));
    }
    s
}

/// H116: vodorovne bezpečná plocha akcie (3,5 %), zvislo 5 %.
fn v_bezpecnej_ploche(o: (f32, f32, f32, f32)) -> bool {
    o.0 >= TV_AKCIA_BEZ_OREZANIA_X - 0.5
        && o.0 + o.2 <= 1920.0 - TV_AKCIA_BEZ_OREZANIA_X + 0.5
        && o.1 >= TV_AKCIA_BEZ_OREZANIA_Y - 0.5
        && o.1 + o.3 <= 1080.0 - TV_AKCIA_BEZ_OREZANIA_Y + 0.5
}

#[test]
fn kazda_karta_dosiahnutelna_a_cela_viditelna() {
    for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        let d0 = DomovS3::novy(ukazka::domov_s3(), stupnica(vp));
        let vsetky: BTreeSet<String> = d0.karty_na_obrazovke().into_iter().map(|(id, _)| id).collect();
        // prehľadávanie stavov klávesmi (každý stav = zameraná položka)
        let mut videne = BTreeSet::new();
        let mut stavy = BTreeSet::new();
        let mut front = vec![d0];
        let mut vsetko = 0;
        while let Some(d) = front.pop() {
            if !stavy.insert(d.zameranie().unwrap()) {
                continue;
            }
            // karta „Zobraziť všetko“ na konci radu nemá položku – OK dá ZobrazVsetko(id bloku)
            let id = match d.zamerana() {
                Some(id) => id.to_string(),
                None => {
                    vsetko += 1;
                    let mut d2 = d.clone();
                    assert!(
                        matches!(d2.udalost(UdalostDomovaS3::Kluc(Kluc::Ok)), AkciaS3::ZobrazVsetko(_)),
                        "{}: OK na „Zobraziť všetko“",
                        vp.text()
                    );
                    "vsetko".to_string()
                }
            };
            if id != "vsetko" {
                videne.insert(id.clone());
            }
            let o = d.zamerana_karta().unwrap();
            assert!(
                v_bezpecnej_ploche((o.x, o.y, o.w, o.h)),
                "{} {id}: karta {o:?} mimo bezpečnej plochy",
                vp.text()
            );
            for k in [Kluc::Hore, Kluc::Dole, Kluc::Vlavo, Kluc::Vpravo] {
                let mut d2 = d.clone();
                d2.udalost(UdalostDomovaS3::Kluc(k));
                front.push(d2);
            }
        }
        assert_eq!(videne, vsetky, "{}: nedosiahnuteľné karty", vp.text());
        assert!(vsetko >= 1, "{}: karta „Zobraziť všetko“ na konci radov", vp.text());
    }
}

/// Záchranné rady (skúška na 02, 6. 12.): server dal položky, ale bloky sa na ne nenamapovali (alebo žiadne
/// nie sú) – obrazovka ukáže položky po druhoch (Filmy, Seriály, …), dá sa vybrať a otvoriť; texty v bezpečnej
/// ploche a bez prekrytia.
#[test]
fn zachranne_rady_ked_bloky_nedaju_karty() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut bez_zhody = ukazka::domov_s3();
    for b in &mut bez_zhody.bloky {
        b.polozky = vec!["neznáme-id".into()];
    }
    let mut bez_blokov = ukazka::domov_s3();
    bez_blokov.bloky.clear();
    for (meno, d) in [("bez zhody", bez_zhody), ("bez blokov", bez_blokov)] {
        for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
            let mut s = DomovS3::novy(d.clone(), stupnica(vp));
            let id = s.zamerana().map(str::to_string);
            assert!(id.is_some(), "{meno} {}: nič nie je zamerané", vp.text());
            merat_kontrast(true);
            let mut kr = s.kresli(&v, 1.0);
            merat_kontrast(false);
            let m: Vec<Meranie> = kr.merania.take().unwrap_or_default();
            let texty: Vec<&Meranie> = m.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
            assert!(texty.iter().any(|m| m.co == "Filmy"), "{meno} {}: rad Filmy chýba", vp.text());
            for t in &texty {
                assert!(v_bezpecnej_ploche((t.x, t.y, t.w, t.h)), "{meno} {}: „{}“ mimo", vp.text(), t.co);
            }
            for (i, a) in texty.iter().enumerate() {
                for b in &texty[i + 1..] {
                    let prekryv = a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                    assert!(!prekryv, "{meno} {}: „{}“ cez „{}“", vp.text(), a.co, b.co);
                }
            }
            assert_eq!(s.udalost(UdalostDomovaS3::Kluc(Kluc::Ok)), AkciaS3::Otvor(id.unwrap()));
        }
    }
}

/// Rady, ktoré zostaví KLÍČ (id `orchidea:…`, bez nadpisu zo servera – F 7456956623): nadpis z katalógu textov
/// v každom jazyku; nadpis zo servera má prednosť.
#[test]
fn nadpisy_radov_klica_z_katalogu() {
    let mut d = ukazka::domov_s3();
    // len rady (banner by posunul ďalšie rady pod okraj obrazovky)
    d.bloky.retain(|b| b.druh == lyra_s3::typy::DruhBloku::Riadok);
    d.bloky[0].id = "orchidea:pokracovat".into();
    d.bloky[0].nazov = None;
    d.bloky[1].id = "orchidea:novo-filmy".into();
    d.bloky[1].nazov = None;
    d.bloky[2].id = "orchidea:novo-serialy".into();
    for (j, ocakavane) in [
        (Jazyk::Sk, ["Pokračovať v sledovaní", "Novo pridané filmy"]),
        (Jazyk::Cs, ["Pokračovat ve sledování", "Nově přidané filmy"]),
        (Jazyk::En, ["Continue watching", "Recently added movies"]),
    ] {
        let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
        let mut s = DomovS3::novy(d.clone(), stupnica(VelkostPisma::Bezne));
        // rad pod prvým je naznačený (plagáty bez textu), ale nadpis má hneď (postreh vlastníka 13:39)
        merat_kontrast(true);
        let mut kr = s.kresli(&v, 1.0);
        merat_kontrast(false);
        let m0: Vec<Meranie> = kr.merania.take().unwrap_or_default();
        assert!(m0.iter().any(|m| m.co == ocakavane[1]), "{j:?}: nadpis naznačeného radu chýba");
        // ďalšie rady po posune nadol
        let mut m: Vec<Meranie> = Vec::new();
        for _ in 0..3 {
            merat_kontrast(true);
            let mut kr = s.kresli(&v, 1.0);
            merat_kontrast(false);
            m.extend(kr.merania.take().unwrap_or_default());
            s.udalost(UdalostDomovaS3::Kluc(Kluc::Dole));
        }
        for o in ocakavane {
            assert!(m.iter().any(|m| m.co == o), "{j:?}: nadpis „{o}“ chýba");
        }
        assert!(m.iter().any(|m| m.co == "Seriály"), "{j:?}: nadpis zo servera má prednosť");
    }
}

#[test]
fn ok_obrazky_a_zamok() {
    let mut d = DomovS3::novy(ukazka::domov_s3(), StupnicaTv::REFERENCNA);
    assert_eq!(d.udalost(UdalostDomovaS3::Kluc(Kluc::Ok)), AkciaS3::Otvor("e1".into()));
    assert_eq!(d.udalost(UdalostDomovaS3::Kluc(Kluc::Spat)), AkciaS3::Zavriet);
    let ziadosti = d.potrebne_obrazky();
    assert!(ziadosti.iter().any(|z| z.id == "e1" && z.odkaz == "/s/e1"), "{ziadosti:?}");
    assert!(ziadosti.iter().any(|z| z.id == "m2" && z.odkaz == "/b/m2"), "banner pýta pozadie");
    assert!(d.potrebne_obrazky().is_empty(), "každý obrázok sa pýta raz");
    // zamknutý plagát sa uloží rozmazaný
    let plagat = orchidea_tv::s3::Plagat {
        body: (0..200 * 300).map(|i| if (i % 200 / 4) % 2 == 0 { 0xFFFFFF } else { 0 }).collect(),
        w: 200,
        h: 300,
    };
    assert!(matches!(
        d.udalost(UdalostDomovaS3::Obrazok("m3".into(), plagat.clone())),
        AkciaS3::Prekresli(_)
    ));
    let mut v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Cs };
    v.jazyk = Jazyk::Sk;
    let _ = d.kresli(&v, 1.0);
    assert_eq!(d.udalost(UdalostDomovaS3::Obrazok("nikto".into(), plagat)), AkciaS3::Nic);
}

#[test]
fn obraz_citatelny_pri_kazdej_velkosti_a_jazyku() {
    let velkosti = if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    // televízor pri 05 (95 × 54 cm) vo všetkých jazykoch a témach; 32″ a 55″ (zásada vlastníka 6. 12. 16:46 –
    // kompozícia pri každej veľkosti písma a viacerých televízoroch) v češtine a téme Noc
    let televizory: &[(u8, u8)] = if PLNE { &[(95, 54), (71, 40), (121, 68)] } else { &[(95, 54)] };
    let mut chyby = Vec::new();
    for &(sw, sh) in televizory {
        for &vp in &velkosti {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            let hlavny = (sw, sh) == (95, 54);
            let jazyky = if hlavny && matches!(vp, VelkostPisma::Bezne | VelkostPisma::Najvacsie) {
                Jazyk::VSETKY.to_vec()
            } else {
                vec![Jazyk::Cs]
            };
            let temy: Vec<&Tema> = if PLNE && hlavny && vp == VelkostPisma::Bezne {
                TEMY.iter().copied().filter(|t| t.tmava).collect()
            } else {
                vec![&NOC]
            };
            for j in jazyky {
                for t in &temy {
                    // stavy: začiatok a zameranie v poslednom riadku (obrazovka posunutá)
                    let mut d = s_obrazkami(st);
                    let mut stavy = vec![d.clone()];
                    for _ in 0..6 {
                        d.udalost(UdalostDomovaS3::Kluc(Kluc::Dole));
                    }
                    d.udalost(UdalostDomovaS3::Kluc(Kluc::Vpravo));
                    stavy.push(d);
                    // zameraná karta „Zobraziť všetko“ na konci prvého radu kariet
                    let mut v = s_obrazkami(st);
                    for _ in 0..6 {
                        for _ in 0..40 {
                            v.udalost(UdalostDomovaS3::Kluc(Kluc::Vpravo));
                        }
                        if v.zamerana().is_none() {
                            break;
                        }
                        v.udalost(UdalostDomovaS3::Kluc(Kluc::Dole));
                    }
                    assert!(v.zamerana().is_none(), "karta „Zobraziť všetko“ dosiahnuteľná");
                    stavy.push(v);
                    for (n, d) in stavy.iter().enumerate() {
                        let meno = format!("TV {sw}×{sh} {} {} {} stav {n}", vp.text(), j.kod(), t.meno);
                        merat_kontrast(true);
                        let mut k =
                            d.kresli(&Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j }, 1.0);
                        merat_kontrast(false);
                        let merania: Vec<Meranie> = k.merania.take().unwrap_or_default();
                        for m in &merania {
                            if let Some(min) = pozadovany_kontrast(t, m, true)
                                && m.najmensi + 1e-6 < min
                            {
                                chyby.push(format!(
                                    "{meno}: „{}“ {:.2} : 1, treba {min} ({:.0}, {:.0})",
                                    m.co, m.najmensi, m.x, m.y
                                ));
                            }
                        }
                        let texty: Vec<&Meranie> =
                            merania.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
                        assert!(texty.len() >= 4, "{meno}: málo textov ({})", texty.len());
                        for m in &texty {
                            assert!(
                                v_bezpecnej_ploche((m.x, m.y, m.w, m.h)),
                                "{meno}: „{}“ mimo bezpečnej plochy",
                                m.co
                            );
                            // H116: pod plagátom názov (2/3 popisu) a rok – najmenší rez obrazovky
                            assert!(
                                m.velkost + 1e-3 >= st.rok_karty().velkost,
                                "{meno}: „{}“ menší ako rok karty",
                                m.co
                            );
                        }
                        for (i, a) in texty.iter().enumerate() {
                            for b in &texty[i + 1..] {
                                let prekryv =
                                    a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                                assert!(!prekryv, "{meno}: „{}“ sa prekrýva s „{}“", a.co, b.co);
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// Súvislé oblasti bodov presne farby `f` väčšie ako 40 × 40 (rámiky zamerania).
fn ramiky(p: &orchidea_pismo::Platno, f: u32) -> usize {
    let (w, h) = (p.sirka, p.vyska);
    let mut videny = vec![false; w * h];
    let mut pocet = 0;
    for start in 0..w * h {
        if videny[start] || p.body[start] != f {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        let mut z = vec![start];
        videny[start] = true;
        while let Some(i) = z.pop() {
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            for j in [i.wrapping_sub(1), i + 1, i.wrapping_sub(w), i + w] {
                if j < w * h && (j / w == y || j % w == x) && !videny[j] && p.body[j] == f {
                    videny[j] = true;
                    z.push(j);
                }
            }
        }
        if x1 - x0 >= 40 && y1 - y0 >= 40 {
            pocet += 1;
        }
    }
    pocet
}

#[test]
fn jeden_ramik_a_prekreslenie_len_zmien() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Cs };
    let mut d = s_obrazkami(StupnicaTv::REFERENCNA);
    let mut pred = d.kresli(&v, 1.0).p;
    assert_eq!(ramiky(&pred, NOC.zameranie), 1);
    let kroky = if PLNE {
        vec![
            Kluc::Vpravo,
            Kluc::Vpravo,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Vpravo,
            Kluc::Vpravo,
            Kluc::Vpravo,
            Kluc::Vpravo,
            Kluc::Hore,
        ]
    } else {
        vec![Kluc::Vpravo, Kluc::Dole]
    };
    for (n, k) in kroky.into_iter().enumerate() {
        let a = d.udalost(UdalostDomovaS3::Kluc(k));
        let po = d.kresli(&v, 1.0).p;
        assert_eq!(ramiky(&po, NOC.zameranie), 1, "krok {n} {k:?}: rámikov zamerania");
        match a {
            AkciaS3::Nic => assert!(pred == po, "krok {n}: Nic, ale obraz sa zmenil"),
            AkciaS3::Prekresli(o) => {
                for (i, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
                    if x != y {
                        let (bx, by) = ((i % po.sirka) as f32, (i / po.sirka) as f32);
                        assert!(
                            bx >= o.x.floor()
                                && bx < (o.x + o.w).ceil()
                                && by >= o.y.floor()
                                && by < (o.y + o.h).ceil(),
                            "krok {n} {k:?}: zmenený bod ({bx}, {by}) mimo oblasti {o:?}"
                        );
                    }
                }
            }
            iny => panic!("krok {n}: {iny:?}"),
        }
        pred = po;
    }
}

/// H116 (vlastník 8. 12.: „netreba ho tam písať, názov je na posteri“): názov zameranej karty nie je v pase
/// nadpisu radu – je pod plagátom (stĺpec ako v knižnici, dva riadky, rok menším rezom); pri pohybe v rade sa pás
/// nadpisu neprekreslí.
#[test]
fn nazov_zameranej_karty_len_pod_plagatom() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut d = s_obrazkami(StupnicaTv::REFERENCNA);
    let st = StupnicaTv::REFERENCNA;
    let merania = |d: &DomovS3| {
        merat_kontrast(true);
        let mut kr = d.kresli(&v, 1.0);
        merat_kontrast(false);
        kr.merania.take().unwrap_or_default()
    };
    let pred = merania(&d);
    // v pase nadpisu (výška textu) len nadpisy radov – nič vpravo pri okraji
    assert!(
        !pred.iter().any(|m| !m.ikona && m.velkost == st.text.velkost && m.x > 1000.0),
        "vpravo v pase nadpisu nič: {:?}",
        pred.iter()
            .filter(|m| m.x > 1000.0 && m.velkost == st.text.velkost)
            .map(|m| &m.co)
            .collect::<Vec<_>>()
    );
    // názvy pod plagátmi rezom názvu karty, roky menším
    assert!(pred.iter().any(|m| m.velkost == st.nazov_karty().velkost));
    assert!(pred.iter().any(|m| m.velkost == st.rok_karty().velkost), "rok či diel pod názvom menším rezom");
    let a = d.udalost(UdalostDomovaS3::Kluc(Kluc::Vpravo));
    let AkciaS3::Prekresli(o) = a else { panic!("{a:?}") };
    assert!(o.x > 0.0 && o.w < 1920.0, "prekreslenie len kariet, nie pásu nadpisu: {o:?}");
}

/// H57: obrázok banneru sa pripraví na rozmer v obrazových bodoch raz a potom sa len kopíruje – opakované kreslenie
/// a kreslenie po pohybe zamerania (banner zameraný aj nezameraný) dajú bod po bode ten istý obraz ako obrazovka
/// bez pamäte v rovnakom stave (pri 720p, 1080p aj 4K).
#[test]
fn banner_z_pamate_rovnaky_obraz() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mierky: &[f32] = if PLNE { &[2.0 / 3.0, 1.0, 2.0] } else { &[1.0] };
    for &m in mierky {
        let mut d = s_obrazkami(StupnicaTv::REFERENCNA);
        let prve = d.kresli(&v, m).p;
        assert!(d.kresli(&v, m).p == prve, "mierka {m}: druhé kreslenie z pamäte iné");
        let mut kroky = Vec::new();
        for k in [Kluc::Dole, Kluc::Hore, Kluc::Dole, Kluc::Vpravo, Kluc::Hore] {
            d.udalost(UdalostDomovaS3::Kluc(k));
            kroky.push(k);
            let s_pamatou = d.kresli(&v, m).p;
            let mut nova = s_obrazkami(StupnicaTv::REFERENCNA);
            for &k in &kroky {
                nova.udalost(UdalostDomovaS3::Kluc(k));
            }
            assert!(nova.kresli(&v, m).p == s_pamatou, "mierka {m}, kroky {kroky:?}: s pamäťou iný obraz");
        }
    }
}

/// H57 bod 3: pri pohybe sa menia len časti (stará a nová karta, pásy nadpisov radov); `kresli_casti`
/// a `kresli_oblast` dajú výrezy bod po bode rovnaké ako tie isté kusy z celého kreslenia (720p a 1080p).
#[test]
fn kresli_casti_ako_kusy_celeho() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mierky: &[f32] = if PLNE { &[2.0 / 3.0, 1.0] } else { &[1.0] };
    let kroky = [
        Kluc::Dole,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Dole,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Vlavo,
        Kluc::Hore,
        Kluc::Hore,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Dole,
    ];
    for &m in mierky {
        let mut d = s_obrazkami(StupnicaTv::REFERENCNA);
        let mut pred = d.kresli(&v, m).p;
        let mut male = 0;
        for (n, &kl) in kroky.iter().enumerate() {
            let a = d.udalost(UdalostDomovaS3::Kluc(kl));
            let cele = d.kresli(&v, m);
            let AkciaS3::Prekresli(oblast) = a else {
                assert!(cele.p == pred, "krok {n} {kl:?}: bez prekreslenia, ale obraz sa zmenil");
                continue;
            };
            let casti = if d.casti_prekreslenia().is_empty() {
                vec![oblast]
            } else {
                d.casti_prekreslenia().to_vec()
            };
            if casti.iter().map(|c| c.w * c.h).sum::<f32>() < oblast.w * oblast.h * 0.8 {
                male += 1;
            }
            for (i, (x, y)) in pred.body.iter().zip(&cele.p.body).enumerate() {
                if x != y {
                    let (bx, by) = ((i % cele.p.sirka) as f32, (i / cele.p.sirka) as f32);
                    assert!(
                        casti.iter().any(|c| bx >= (c.x * m).floor()
                            && bx < ((c.x + c.w) * m).ceil()
                            && by >= (c.y * m).floor()
                            && by < ((c.y + c.h) * m).ceil()),
                        "krok {n} {kl:?} (mierka {m}): zmenený bod ({bx}, {by}) mimo {casti:?}"
                    );
                }
            }
            let (sk, vy) = d.kresli_oblast(&v, m, oblast);
            let (sk2, vz) = orchidea_tv::kreslenie::vyrez(&cele, oblast);
            assert!(sk == sk2 && vy == vz, "krok {n} {kl:?} (mierka {m}): výrez oblasti iný");
            for ((sk, vy), c) in d.kresli_casti(&v, m, &casti).into_iter().zip(&casti) {
                let (sk2, vz) = orchidea_tv::kreslenie::vyrez(&cele, *c);
                assert!(sk == sk2 && vy == vz, "krok {n} {kl:?} (mierka {m}): časť {c:?} iná");
            }
            pred = cele.p;
        }
        assert!(male >= 3, "časti menšie ako oblasť ({male}×)");
    }
}

/// H71 (A): obnova údajov domova na pozadí (domov z pamäte, čerstvé údaje zo servera) – rovnaký obsah s novým
/// podpisom adries nič nekreslí (nové adresy sa len prevezmú), zmenená karta len svoje časti (výrezy bod po bode
/// ako celé kreslenie, zmenené body len v nich), nová položka v rade celú obrazovku; zameranie ostane.
#[test]
fn obnova_udajov_len_zmenene_h71() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let m = 1.0;
    let mut d = s_obrazkami(StupnicaTv::REFERENCNA);
    d.udalost(UdalostDomovaS3::Kluc(Kluc::Vpravo));
    let zamerana = d.zamerana().map(str::to_string);
    let pred = d.kresli(&v, m).p;
    let povodne = ukazka::domov_s3();
    // rovnaký obsah – nič
    assert_eq!(d.obnov_udaje(povodne.clone()), AkciaS3::Nic);
    // iný podpis adries obrázkov (tá istá cesta) – nič, obrázky ostanú, nové adresy platia
    let mut podpis = povodne.clone();
    for p in podpis.polozky.values_mut() {
        if let Some(x) = p.obrazky.plagat.as_mut() {
            x.push_str("?sig=novy");
        }
    }
    assert_eq!(d.obnov_udaje(podpis.clone()), AkciaS3::Nic);
    assert_eq!(d.zmien_pri_obnove(), 0, "nový podpis nie je zmena");
    assert!(d.kresli(&v, m).p == pred, "obraz sa nezmenil");
    // zmenený názov a priebeh jednej viditeľnej karty – len jej časti
    let mut zmena = podpis.clone();
    let id = zamerana.clone().unwrap();
    zmena.polozky.get_mut(&id).unwrap().nazov = "Celkom iný názov".into();
    zmena.polozky.get_mut(&id).unwrap().pouzivatel.priebeh = Some(0.5);
    let a = d.obnov_udaje(zmena.clone());
    let AkciaS3::Prekresli(oblast) = a else { panic!("zmenená karta → časti, nie {a:?}") };
    assert_eq!(d.zmien_pri_obnove(), 1);
    let casti = d.casti_prekreslenia().to_vec();
    assert!(
        !casti.is_empty() && casti.iter().map(|c| c.w * c.h).sum::<f32>() < 1920.0 * 1080.0 * 0.5,
        "{casti:?}"
    );
    assert!(oblast.w * oblast.h < 1920.0 * 1080.0);
    assert_eq!(d.zamerana(), zamerana.as_deref(), "zameranie ostane");
    let cele = d.kresli(&v, m);
    for (i, (x, y)) in pred.body.iter().zip(&cele.p.body).enumerate() {
        if x != y {
            let (bx, by) = ((i % cele.p.sirka) as f32, (i / cele.p.sirka) as f32);
            assert!(
                casti.iter().any(|c| bx >= c.x.floor()
                    && bx < (c.x + c.w).ceil()
                    && by >= c.y.floor()
                    && by < (c.y + c.h).ceil()),
                "zmenený bod ({bx}, {by}) mimo {casti:?}"
            );
        }
    }
    for ((sk, vy), c) in d.kresli_casti(&v, m, &casti).into_iter().zip(&casti) {
        let (sk2, vz) = orchidea_tv::kreslenie::vyrez(&cele, *c);
        assert!(sk == sk2 && vy == vz, "časť {c:?} iná ako v celom kreslení");
    }
    // nový plagát (iná cesta) – obrázok sa vypýta znova
    let mut plagat = zmena.clone();
    plagat.polozky.get_mut(&id).unwrap().obrazky.plagat = Some("/p/iny".into());
    assert!(matches!(d.obnov_udaje(plagat.clone()), AkciaS3::Prekresli(_)));
    d.zabudni_ziadosti();
    assert!(d.potrebne_obrazky().iter().any(|z| z.id == id), "obrázok s inou cestou sa vypýta znova");
    // nová položka v rade – celá obrazovka, zameranie na tej istej položke
    let mut nova = plagat.clone();
    let mut s = nova.polozky[&id].clone();
    s.id = "novy-film".into();
    nova.polozky.insert(s.id.clone(), s);
    let b = nova.bloky.iter_mut().find(|b| b.polozky.contains(&id)).unwrap();
    b.polozky.insert(0, "novy-film".into());
    assert_eq!(
        d.obnov_udaje(nova),
        AkciaS3::Prekresli(orchidea_tv::navigacia::Obdlznik::novy(0.0, 0.0, 1920.0, 1080.0))
    );
    assert_eq!(d.zmien_pri_obnove(), 1, "jedna nová položka");
    assert_eq!(d.zamerana(), zamerana.as_deref(), "zameranie ostane na tej istej položke");
}

/// Postreh vlastníka 7. 12. 20:48: pohyb nadol medzi radmi, ktoré sú celé na obrazovke, stránku neposúva (presunie
/// sa len zameranie a prekreslia sa len časti); rad pod okrajom posunie stránku o celé rady. Zameraná karta je vždy
/// celá v bezpečnej ploche; späť nahor k viditeľnému radu bez posunu.
#[test]
fn stranka_stoji_kym_je_rad_viditelny() {
    let mut d = ukazka::domov_s3();
    d.bloky.retain(|b| b.druh == lyra_s3::typy::DruhBloku::Riadok);
    let kopie = d.bloky.clone();
    for i in 0..3 {
        for b in &kopie {
            let mut b = b.clone();
            b.id = format!("{}-{i}", b.id);
            d.bloky.push(b);
        }
    }
    let cela = |a: &AkciaS3| matches!(a, AkciaS3::Prekresli(o) if o.w >= 1920.0 && o.h >= 1080.0);
    for vp in [VelkostPisma::Mensie, VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        let mut s = DomovS3::novy(d.clone(), stupnica(vp));
        let hore = |s: &DomovS3| s.karty_na_obrazovke()[0].1.y;
        let (mut bez_posunu, mut s_posunom) = (0, 0);
        for _ in 0..d.bloky.len() + 2 {
            let pred = hore(&s);
            let a = s.udalost(UdalostDomovaS3::Kluc(Kluc::Dole));
            let z = s.zamerana_karta().unwrap();
            assert!(
                z.y >= TV_AKCIA_BEZ_OREZANIA_Y - 0.5 && z.y + z.h <= 1080.0 - TV_AKCIA_BEZ_OREZANIA_Y + 0.5,
                "{vp:?}: karta {z:?}"
            );
            if hore(&s) == pred {
                assert!(!cela(&a), "{vp:?}: bez posunu stránky sa kreslia len časti");
                if matches!(a, AkciaS3::Prekresli(_)) {
                    bez_posunu += 1;
                }
            } else {
                assert!(hore(&s) < pred, "{vp:?}: nadol");
                s_posunom += 1;
            }
        }
        assert!(s_posunom >= 1, "{vp:?}: posledné rady sú pod okrajom");
        if vp != VelkostPisma::Najvacsie {
            assert!(bez_posunu >= 1, "{vp:?}: aspoň jeden pohyb bez posunu stránky");
        }
        // späť nahor: rady nad zameraným sú na obrazovke celé – stránka stojí (predtým prišiel každý rad hore)
        let mut hore_bez_posunu = 0;
        for _ in 0..3 {
            let pred = hore(&s);
            let a = s.udalost(UdalostDomovaS3::Kluc(Kluc::Hore));
            if hore(&s) == pred {
                assert!(!cela(&a), "{vp:?}: nahor bez posunu len časti");
                hore_bez_posunu += 1;
            }
            let z = s.zamerana_karta().unwrap();
            assert!(
                z.y >= TV_AKCIA_BEZ_OREZANIA_Y - 0.5 && z.y + z.h <= 1080.0 - TV_AKCIA_BEZ_OREZANIA_Y + 0.5,
                "{vp:?}: hore {z:?}"
            );
        }
        if vp != VelkostPisma::Najvacsie {
            assert!(hore_bez_posunu >= 1, "{vp:?}: nahor k viditeľnému radu stránka stojí");
        }
    }
}

/// **H170** (vlastník 9. 12. 21:27, bod 23): pri posune radu doprava plagáty nezaliezajú pod ľavé menu – vľavo od
/// pravého okraja podložky menu (ľavý okraj obsahu − r(20)) je len pozadie, aj keď sú rady posunuté; vpravo od neho
/// sa kreslia.
#[test]
fn h170_rady_neprekryvaju_lave_menu() {
    use orchidea_tv::s3::{PolozkaNavigacie, menu_s3};
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        let st = stupnica(vp);
        let menu = menu_s3(st, PolozkaNavigacie::Domov, true);
        let mut s = s_obrazkami(st);
        s.nastav_lavy_okraj(menu.sirka());
        // každý rad posunúť doprava (zameranie ďaleko vpravo), potom na prvý rad
        for _ in 0..4 {
            for _ in 0..12 {
                s.udalost(UdalostDomovaS3::Kluc(Kluc::Vpravo));
            }
            s.udalost(UdalostDomovaS3::Kluc(Kluc::Dole));
        }
        let k = s.kresli(&v, 1.0);
        let mut pozadie = orchidea_vzhlad::kreslic::Kreslic::novy(st.sirka_plochy, 1080.0, 1.0, NOC.okolie);
        orchidea_vzhlad::prvky_tv::pozadie_domova(
            &mut pozadie,
            &NOC,
            PozadieDomova::Farebne,
            None,
            OkrajeTv::ZIADNE,
        );
        let x0 = (menu.sirka() - st.rozmer(20.0)).floor() as usize;
        let w = k.p.sirka;
        let pod_menu = (0..k.p.vyska).flat_map(|y| (0..x0).map(move |x| y * w + x));
        let zlych = pod_menu.filter(|&i| k.p.body[i] != pozadie.p.body[i]).count();
        assert_eq!(zlych, 0, "{}: {zlych} bodov radov pod ľavým menu (x < {x0})", vp.text());
        let vpravo = (0..k.p.vyska).flat_map(|y| (x0..w).map(move |x| y * w + x));
        assert!(vpravo.filter(|&i| k.p.body[i] != pozadie.p.body[i]).count() > 10_000, "rady sa kreslia");
    }
}

/// **H194** (vlastník 10. 12. 17:33 na 02 – „DV P8“, „AAC 2.0“, „EAC3 5.1“ na plagátoch filmov a na všetkých
/// epizódach v rade Ďalšia epizóda: „všetko odstrániť, na plagátoch nič“): žiadna karta ani banner domova S3
/// nekreslí odznak kvality servera (zvuk, HDR / DV, rozlíšenie) – v žiadnom rade, zameranom ani nezameranom.
#[test]
fn h194_karty_bez_stitkov_kvality() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut d = s_obrazkami(StupnicaTv::REFERENCNA);
    let mut texty: Vec<String> = Vec::new();
    for krok in 0..8 {
        merat_kontrast(true);
        let mut kr = d.kresli(&v, 1.0);
        merat_kontrast(false);
        texty.extend(kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co));
        d.udalost(UdalostDomovaS3::Kluc(if krok % 2 == 0 { Kluc::Dole } else { Kluc::Vpravo }));
    }
    assert!(texty.iter().any(|t| t.contains("Horská stanica")), "rad dielov nakreslený: {texty:?}");
    for o in ["4K", "HDR", "DV P8", "AAC 2.0", "EAC3 5.1", "Atmos", "1080p"] {
        assert!(!texty.iter().any(|t| t.contains(o)), "{o} na karte: {texty:?}");
    }
}

/// **H215 (vlastník 10. 12. 18:59, bod 6):** riadky Domova S3 z Nastavení S3 – poradie a vypnuté riadky: najprv
/// uvedené vo voľbe (vypnuté preč), potom nové bloky servera v jeho poradí; zoznam pre Nastavenia obsahuje aj
/// vypnuté (nadpis servera alebo prázdny pre rady KLÍČA). Zmena = nové rozloženie, zameraná položka ostáva.
#[test]
fn h215_riadky_domova_poradie_a_vypnute() {
    use orchidea_tv::s3::{poradie_blokov, riadky_domova};
    let mut d = ukazka::domov_s3();
    d.bloky.retain(|b| b.druh == lyra_s3::typy::DruhBloku::Riadok);
    assert!(d.bloky.len() >= 3, "ukážka má aspoň tri rady");
    d.bloky[0].id = "orchidea:pokracovat".into();
    d.bloky[0].nazov = None;
    let ids: Vec<String> = d.bloky.iter().map(|b| b.id.clone()).collect();
    assert_eq!(poradie_blokov(&d.bloky, &[]), (0..ids.len()).collect::<Vec<_>>(), "bez voľby ako server");
    let volba = vec![(ids[2].clone(), true), (ids[0].clone(), false), ("zmazany".to_string(), true)];
    let p = poradie_blokov(&d.bloky, &volba);
    assert_eq!(p[0], 2, "tretí rad prvý");
    assert!(!p.contains(&0), "vypnutý nie je");
    assert_eq!(
        p[1..],
        (1..ids.len()).filter(|&i| i != 2).collect::<Vec<_>>()[..],
        "ostatné v poradí servera"
    );
    let r = riadky_domova(&d, &volba);
    assert_eq!(r.len(), ids.len(), "aj vypnutý, bez neznámeho id");
    assert_eq!((r[0].id.as_str(), r[0].zapnuty), (ids[2].as_str(), true));
    assert_eq!((r[1].id.as_str(), r[1].zapnuty, r[1].nadpis.as_str()), (ids[0].as_str(), false, ""));
    // obrazovka: vypnutý rad zmizne, nadpis tretieho radu je hore
    let st = stupnica(VelkostPisma::Bezne);
    let mut s = DomovS3::novy(d.clone(), st);
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let texty = |s: &DomovS3| {
        merat_kontrast(true);
        let mut kr = s.kresli(&v, 1.0);
        merat_kontrast(false);
        kr.merania.take().unwrap_or_default()
    };
    assert!(texty(&s).iter().any(|m| m.co == "Pokračovať v sledovaní"));
    let verzia = s.verzia_obrazu();
    assert!(s.nastav_riadky(volba.clone()));
    assert_ne!(s.verzia_obrazu(), verzia, "nový obraz");
    assert!(!s.nastav_riadky(volba), "rovnaká voľba – nič");
    let m = texty(&s);
    assert!(!m.iter().any(|m| m.co == "Pokračovať v sledovaní"), "vypnutý rad nie je");
    let prvy = d.bloky[2].nazov.clone().unwrap_or_default();
    assert!(m.iter().any(|x| x.co == prvy), "tretí rad hore: {prvy}");
    assert_eq!(s.riadky_nastaveni().len(), ids.len());
}

/// **H222 (nález H221 N1):** oznam servera ostane na svojom mieste od začiatku aj po zmene v podokne Domov S3 (to
/// posiela len rady a bannery): oznam hore ostane prvý, oznam medzi radmi ostane po toľkých radoch ako u servera;
/// nový rad servera ide na koniec; oznam vypnutý cez API (`!id`) nie je.
#[test]
fn h222_oznam_servera_ostane_na_mieste() {
    use lyra_s3::typy::DruhBloku;
    use orchidea_tv::s3::{poradie_blokov, riadky_domova};
    let mut d = ukazka::domov_s3();
    let i = d.bloky.iter().position(|b| b.druh == DruhBloku::Oznam).expect("ukážka má oznam");
    let oznam = d.bloky.remove(i);
    d.bloky.insert(0, oznam);
    let ids: Vec<String> = d.bloky.iter().map(|b| b.id.clone()).collect();
    // podokno: posledný rad prvý, druhý vypnutý (len rady a bannery)
    let mut volba: Vec<(String, bool)> = riadky_domova(&d, &[]).into_iter().map(|r| (r.id, true)).collect();
    assert!(volba.len() >= 3 && !volba.iter().any(|(id, _)| *id == ids[0]), "podokno oznam nevidí");
    volba.rotate_right(1);
    volba[1].1 = false;
    let p = poradie_blokov(&d.bloky, &volba);
    assert_eq!(p[0], 0, "oznam prvý po zmene poradia: {p:?}");
    assert_eq!(ids[p[1]], volba[0].0, "potom rady v poradí podokna");
    assert!(!p.iter().any(|&j| ids[j] == volba[1].0), "vypnutý rad nie je");
    assert_eq!(p.len(), ids.len() - 1);
    // oznam medzi radmi (ako u servera po dvoch blokoch): po zmene poradia znova po dvoch radoch
    let mut d2 = d.clone();
    let oznam = d2.bloky.remove(0);
    d2.bloky.insert(2, oznam);
    let mut volba2: Vec<(String, bool)> = riadky_domova(&d2, &[]).into_iter().map(|r| (r.id, true)).collect();
    volba2.reverse();
    let p2 = poradie_blokov(&d2.bloky, &volba2);
    assert_eq!(d2.bloky[p2[2]].druh, DruhBloku::Oznam, "oznam tretí: {p2:?}");
    // nový rad servera (voľba ho nepozná) ide na koniec, oznam ostane prvý
    let mut d3 = d.clone();
    let mut novy = d3.bloky[1].clone();
    novy.id = "novy-rad".into();
    d3.bloky.insert(1, novy);
    let p3 = poradie_blokov(&d3.bloky, &volba);
    assert_eq!(p3[0], 0);
    assert_eq!(d3.bloky[*p3.last().unwrap()].id, "novy-rad");
    // oznam vypnutý cez API
    let mut volba4 = volba.clone();
    volba4.push((ids[0].clone(), false));
    assert!(!poradie_blokov(&d.bloky, &volba4).contains(&0));
    // obrazovka: text oznamu je nad nadpisom prvého radu
    let st = stupnica(VelkostPisma::Bezne);
    let mut s = DomovS3::novy(d.clone(), st);
    assert!(s.nastav_riadky(volba.clone()));
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    merat_kontrast(true);
    let mut kr = s.kresli(&v, 1.0);
    merat_kontrast(false);
    let m = kr.merania.take().unwrap_or_default();
    let nadpis =
        d.bloky.iter().find(|b| b.id == volba[0].0).and_then(|b| b.nazov.clone()).unwrap_or_default();
    let yo = m.iter().find(|x| x.co.contains("Údržba servera")).map(|x| x.y);
    let yr = m.iter().find(|x| x.co == nadpis).map(|x| x.y);
    assert!(yo.is_some() && yr.is_some() && yo < yr, "oznam {yo:?} nad prvým radom {nadpis} {yr:?}");
}

/// **H224 (vlastník 11. 12.: diel bez obrázka na Domove S3):** karta dielu bez vlastného obrázka pýta obrázok
/// seriálu – na šírku najprv pozadie seriálu, potom plagát; na výšku najprv plagát seriálu. Diel s vlastným
/// záberom ho pýta prvý, obrázky seriálu sú zálohy (záber sa nedá načítať). Seriál len v `items{}` (nie v bloku)
/// kartu nemá.
#[test]
fn h224_diel_bez_obrazka_obrazok_serialu() {
    let d = lyra_s3::typy::rozober_domov(
        br#"{"blocks":[
            {"id":"r1","type":"row","heading":"Dalsia epizoda","entries":["e1","e2","e4"]},
            {"id":"r2","type":"row","heading":"Pokracovat","entries":["m1","e3"]}],
          "items":{
            "e1":{"id":"e1","kind":"episode","title":"Diel 1","series_id":"s1"},
            "e2":{"id":"e2","kind":"episode","title":"Diel 2","series_id":"s1","images":{"still":"/z/e2"}},
            "e4":{"id":"e4","kind":"episode","title":"Diel 4","series_id":"s9"},
            "e3":{"id":"e3","kind":"episode","title":"Diel 3","series_id":"s1"},
            "m1":{"id":"m1","kind":"movie","title":"Film","images":{"poster":"/p/m1"}},
            "s1":{"id":"s1","kind":"series","title":"Serial","images":{"poster":"/p/s1","backdrop":"/b/s1"}}}}"#,
    )
    .unwrap();
    let mut s = DomovS3::novy(d, StupnicaTv::REFERENCNA);
    let z = s.potrebne_obrazky();
    let najdi = |id: &str| z.iter().find(|x| x.id == id).cloned();
    let e1 = najdi("e1").expect("diel bez obrázka pýta obrázok seriálu");
    assert_eq!((e1.odkaz.as_str(), e1.zalohy.clone()), ("/b/s1", vec!["/p/s1".to_string()]), "na šírku");
    let e2 = najdi("e2").unwrap();
    assert_eq!((e2.odkaz.as_str(), e2.zalohy.clone()), ("/z/e2", vec!["/b/s1".into(), "/p/s1".into()]));
    assert_eq!(najdi("e4"), None, "seriál nie je v údajoch – náhradná karta");
    let e3 = najdi("e3").unwrap();
    assert_eq!((e3.odkaz.as_str(), e3.zalohy.clone()), ("/p/s1", vec!["/b/s1".to_string()]), "na výšku");
    let m1 = najdi("m1").unwrap();
    assert_eq!((m1.odkaz.as_str(), m1.zalohy.len()), ("/p/m1", 0), "film bez záloh");
    assert!(!s.karty_na_obrazovke().iter().any(|(id, _)| id == "s1"), "seriál len v items{{}} – bez karty");
    // obrázok seriálu prišiel pod id dielu – karta dielu sa prekreslí
    let body = (0..32 * 18).map(|i| if i % 2 == 0 { 0x336699 } else { 0x6699CC }).collect();
    let p = orchidea_tv::s3::Plagat { body, w: 32, h: 18 };
    assert!(matches!(s.udalost(UdalostDomovaS3::Obrazok("e1".into(), p)), AkciaS3::Prekresli(_)));
    // H253: vlastný záber dielu prišiel prázdny (jednofarebný sivý) – karta ho neukáže, obrazovka si raz vypýta len
    // obrázky seriálu; druhý prázdny sa už prijme (bez opakovania dookola)
    let sivy = || orchidea_tv::s3::Plagat { body: vec![0x808080; 32 * 18], w: 32, h: 18 };
    assert_eq!(s.udalost(UdalostDomovaS3::Obrazok("e2".into(), sivy())), AkciaS3::Nic);
    assert!(s.znova_ziadosti() && !s.znova_ziadosti(), "raz");
    s.zabudni_ziadosti();
    let z = s.potrebne_obrazky();
    let e2 = z.iter().find(|x| x.id == "e2").expect("e2 znova");
    assert_eq!((e2.odkaz.as_str(), e2.zalohy.clone()), ("/b/s1", vec!["/p/s1".to_string()]), "len seriál");
    assert!(matches!(s.udalost(UdalostDomovaS3::Obrazok("e2".into(), sivy())), AkciaS3::Prekresli(_)));
    assert!(!s.znova_ziadosti());
}

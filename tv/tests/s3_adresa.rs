//! Zadanie adresy servera médií S3 – písanie klávesnicou na obrazovke aj znakmi od hostiteľa, Hotovo, chyba,
//! súkromie (text nie je v `Debug`); každý kláves dosiahnuteľný ovládačom a v bezpečnej ploche; text v bezpečnej
//! ploche, nie menší ako popis, bez prekrytia, kontrast; jeden rámik; prekreslenie len zmenenej oblasti.

use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{AkciaS3, ObrazovkaAdresy, UdalostAdresy};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};
use std::collections::BTreeSet;

const PLNE: bool = cfg!(target_arch = "x86_64");

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

fn k(o: &mut ObrazovkaAdresy, kl: Kluc) -> AkciaS3 {
    o.udalost(UdalostAdresy::Kluc(kl))
}

fn v_bezpecnej_ploche(x: f32, y: f32, w: f32, h: f32) -> bool {
    x >= TV_OKRAJ_BEZ_OREZANIA_X - 0.5
        && x + w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X + 0.5
        && y >= TV_OKRAJ_BEZ_OREZANIA_Y - 0.5
        && y + h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y + 0.5
}

/// Presunie zameranie na kláves `(rad, i)` šípkami (vľavo hore je „1“).
fn na(o: &mut ObrazovkaAdresy, rad: usize, i: usize) {
    // H437: klávesnica ide dookola – na prvý kláves Home (Kluc::Zaciatok)
    k(o, Kluc::Zaciatok);
    for _ in 0..rad {
        k(o, Kluc::Dole);
    }
    for _ in 0..i {
        k(o, Kluc::Vpravo);
    }
    assert_eq!(o.zameranie(), (rad, i));
}

#[test]
fn pisanie_hotovo_chyba_a_sukromie() {
    let mut o = ObrazovkaAdresy::nova(StupnicaTv::REFERENCNA, None);
    assert!(matches!(k(&mut o, Kluc::Ok), AkciaS3::Prekresli(_)), "OK na „1“ pridá znak");
    assert_eq!(o.dlzka(), 1);
    // „http://“ (rad 4, kláves 0), potom znaky od hostiteľa
    k(&mut o, Kluc::Zmaz);
    assert_eq!(o.dlzka(), 0);
    na(&mut o, 4, 0);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.dlzka(), 7);
    for c in "192.168.1.20".chars() {
        assert!(matches!(k(&mut o, Kluc::Znak(c)), AkciaS3::Prekresli(_)));
    }
    assert_eq!(o.zameranie(), (4, 3), "po znaku z klávesnice je zameraný Hotovo");
    assert_eq!(k(&mut o, Kluc::Znak(' ')), AkciaS3::Nic, "medzera nie je v adrese");
    assert_eq!(k(&mut o, Kluc::Znak('č')), AkciaS3::Nic, "len ASCII");
    let a = k(&mut o, Kluc::Ok);
    let AkciaS3::Adresa(adr) = &a else { panic!("{a:?}") };
    assert_eq!(adr.ako_text(), "http://192.168.1.20");
    // súkromie: Debug neukáže adresu
    assert!(!format!("{a:?} {o:?}").contains("192.168"), "{a:?} {o:?}");
    // neplatná: chyba, úprava ju zruší
    assert!(matches!(o.udalost(UdalostAdresy::Neplatna), AkciaS3::Prekresli(_)));
    assert!(o.ukazuje_chybu());
    assert_eq!(o.udalost(UdalostAdresy::Neplatna), AkciaS3::Nic);
    k(&mut o, Kluc::Zmaz);
    assert!(!o.ukazuje_chybu());
    // prázdne Hotovo nič; dĺžka obmedzená; Späť
    let mut p = ObrazovkaAdresy::nova(StupnicaTv::REFERENCNA, None);
    na(&mut p, 4, 3);
    assert_eq!(k(&mut p, Kluc::Ok), AkciaS3::Nic);
    for _ in 0..300 {
        k(&mut p, Kluc::Znak('a'));
    }
    assert_eq!(p.dlzka(), orchidea_tv::s3::adresa::NAJDLHSIA);
    assert_eq!(k(&mut p, Kluc::Spat), AkciaS3::Zavriet);
    // uložená adresa na úpravu
    let q = ObrazovkaAdresy::nova(StupnicaTv::REFERENCNA, Some("http://server.local"));
    assert_eq!(q.dlzka(), 19);
}

#[test]
fn kazdy_klaves_dosiahnutelny_a_v_bezpecnej_ploche() {
    for vp in VelkostPisma::VSETKY {
        let o0 = ObrazovkaAdresy::nova(stupnica(vp), None);
        let mut videne = BTreeSet::new();
        let mut front = vec![o0];
        while let Some(o) = front.pop() {
            if !videne.insert(o.zameranie()) {
                continue;
            }
            let (r, i) = o.zameranie();
            let kl = o.klaves(r, i).unwrap();
            assert!(v_bezpecnej_ploche(kl.x, kl.y, kl.w, kl.h), "{} kláves {r},{i}: {kl:?}", vp.text());
            for kk in [Kluc::Hore, Kluc::Dole, Kluc::Vlavo, Kluc::Vpravo] {
                let mut o2 = o.clone();
                k(&mut o2, kk);
                front.push(o2);
            }
        }
        let spolu: usize = ObrazovkaAdresy::pocty_klaves().iter().sum();
        assert_eq!(videne.len(), spolu, "{}", vp.text());
    }
}

#[test]
fn obraz_citatelny_pri_kazdej_velkosti_a_jazyku() {
    let velkosti = if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    let mut chyby = Vec::new();
    for vp in velkosti {
        let st = stupnica(vp);
        let temy: Vec<&Tema> = if PLNE && vp == VelkostPisma::Bezne {
            TEMY.iter().copied().filter(|t| t.tmava).collect()
        } else {
            vec![&NOC]
        };
        // stavy: prázdne pole; dlhá adresa s chybou a zameraným Hotovo
        let prazdne = ObrazovkaAdresy::nova(st, None);
        let mut dlha = ObrazovkaAdresy::nova(
            st,
            Some("https://media-server.domaca-siet.local:8443/cesta/k/serveru/medii"),
        );
        k(&mut dlha, Kluc::Znak('x'));
        dlha.udalost(UdalostAdresy::Neplatna);
        for j in Jazyk::VSETKY {
            for t in &temy {
                for (n, o) in [&prazdne, &dlha].into_iter().enumerate() {
                    let meno = format!("{} {} {} stav {n}", vp.text(), j.kod(), t.meno);
                    merat_kontrast(true);
                    let mut kr =
                        o.kresli(&Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j }, 1.0);
                    merat_kontrast(false);
                    let merania: Vec<Meranie> = kr.merania.take().unwrap_or_default();
                    for m in &merania {
                        if let Some(min) = pozadovany_kontrast(t, m, true)
                            && m.najmensi + 1e-6 < min
                        {
                            chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", m.co, m.najmensi));
                        }
                    }
                    let texty: Vec<&Meranie> =
                        merania.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
                    // nadpis, pole a 44 klávesov (H437: ⌫ je kreslená ikona bez textu)
                    assert!(texty.len() >= 45, "{meno}: málo textov ({})", texty.len());
                    for m in &texty {
                        assert!(
                            v_bezpecnej_ploche(m.x, m.y, m.w, m.h),
                            "{meno}: „{}“ mimo bezpečnej plochy",
                            m.co
                        );
                        assert!(m.velkost + 1e-3 >= st.popis.velkost, "{meno}: „{}“ menší ako popis", m.co);
                    }
                    for (i, a) in texty.iter().enumerate() {
                        for b in &texty[i + 1..] {
                            let prekryv =
                                a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                            assert!(!prekryv, "{meno}: „{}“ sa prekrýva s „{}“", a.co, b.co);
                        }
                    }
                    // popisy všetkých klávesov sa zmestili (40 znakov a 4 slová)
                    let klavesy = texty.iter().filter(|m| m.co.chars().count() == 1).count();
                    assert_eq!(klavesy, 40, "{meno}: popisy klávesov so znakom");
                    for slovo in ["http://", "https://"] {
                        assert!(texty.iter().any(|m| m.co == slovo), "{meno}: kláves {slovo}");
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
    let mut o = ObrazovkaAdresy::nova(StupnicaTv::REFERENCNA, None);
    let mut pred = o.kresli(&v, 1.0).p;
    assert_eq!(ramiky(&pred, NOC.zameranie), 1);
    let kroky: Vec<UdalostAdresy> = [
        Kluc::Ok,
        Kluc::Vpravo,
        Kluc::Dole,
        Kluc::Ok,
        Kluc::Znak('.'),
        Kluc::Znak('x'),
        Kluc::Hore,
        Kluc::Zmaz,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Vlavo,
    ]
    .into_iter()
    .map(UdalostAdresy::Kluc)
    .chain([UdalostAdresy::Neplatna, UdalostAdresy::Kluc(Kluc::Znak('1'))])
    .collect();
    let kroky = if PLNE { kroky } else { kroky[..3].to_vec() };
    for (n, u) in kroky.into_iter().enumerate() {
        let a = o.udalost(u);
        let po = o.kresli(&v, 1.0).p;
        assert_eq!(ramiky(&po, NOC.zameranie), 1, "krok {n} {u:?}: rámikov zamerania");
        match a {
            AkciaS3::Nic => assert!(pred == po, "krok {n}: Nic, ale obraz sa zmenil"),
            AkciaS3::Prekresli(ob) => {
                for (i, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
                    if x != y {
                        let (bx, by) = ((i % po.sirka) as f32, (i / po.sirka) as f32);
                        assert!(
                            bx >= ob.x.floor()
                                && bx < (ob.x + ob.w).ceil()
                                && by >= ob.y.floor()
                                && by < (ob.y + ob.h).ceil(),
                            "krok {n} {u:?}: zmenený bod ({bx}, {by}) mimo oblasti {ob:?}"
                        );
                    }
                }
            }
            iny => panic!("krok {n}: {iny:?}"),
        }
        pred = po;
    }
}

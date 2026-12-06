//! Detail položky servera S3 – model aj nakreslený obraz: tlačidlá a ich akcie, sezóny a diely (hostiteľ dodáva
//! deti a obrázky na požiadanie), každý prvok dosiahnuteľný ovládačom a celý v bezpečnej ploche; text v bezpečnej
//! ploche, nie menší ako popis, bez prekrytia, kontrast; práve jeden rámik zamerania; prekreslí sa len zmenená
//! oblasť.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{AkciaS3, DetailS3, UdalostDetailuS3, ZonaDetailu};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, TV_OKRAJ_X, TV_OKRAJ_Y, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};
use std::collections::BTreeSet;

const PLNE: bool = cfg!(target_arch = "x86_64");

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

/// Hostiteľ: dodá deti a obrázky, o ktoré obrazovka požiada.
fn obsluz(d: &mut DetailS3) {
    loop {
        let deti = d.potrebne_deti();
        let obr = d.potrebne_obrazky();
        if deti.is_empty() && obr.is_empty() {
            return;
        }
        for id in deti {
            let v = if id == "s1" { ukazka::sezony_s3() } else { ukazka::diely_s3(&id) };
            d.udalost(UdalostDetailuS3::Deti(id, v));
        }
        for (i, z) in obr.into_iter().enumerate() {
            let w = z.sirka as usize;
            d.udalost(UdalostDetailuS3::Obrazok(z.id, ukazka::obrazok_s3(i + 3, w, w * 9 / 16)));
        }
    }
}

fn serial(st: StupnicaTv) -> DetailS3 {
    let mut d = DetailS3::novy(ukazka::detail_serialu_s3(), st);
    obsluz(&mut d);
    d
}

fn film(st: StupnicaTv) -> DetailS3 {
    let mut d = DetailS3::novy(ukazka::detail_filmu_s3(), st);
    obsluz(&mut d);
    d
}

fn kluc(d: &mut DetailS3, k: Kluc) -> AkciaS3 {
    let a = d.udalost(UdalostDetailuS3::Kluc(k));
    obsluz(d);
    a
}

fn v_bezpecnej_ploche(x: f32, y: f32, w: f32, h: f32) -> bool {
    x >= TV_OKRAJ_X - 0.5
        && x + w <= 1920.0 - TV_OKRAJ_X + 0.5
        && y >= TV_OKRAJ_Y - 0.5
        && y + h <= 1080.0 - TV_OKRAJ_Y + 0.5
}

#[test]
fn film_tlacidla_a_akcie() {
    let mut d = film(StupnicaTv::REFERENCNA);
    assert_eq!(d.zameranie(), Some((ZonaDetailu::Tlacidla, 0)));
    assert_eq!(kluc(&mut d, Kluc::Ok), AkciaS3::Prehraj { id: "m2".into(), od_zaciatku: false });
    assert!(matches!(kluc(&mut d, Kluc::Vpravo), AkciaS3::Prekresli(_)));
    assert_eq!(kluc(&mut d, Kluc::Vpravo), AkciaS3::Nic);
    assert_eq!(kluc(&mut d, Kluc::Ok), AkciaS3::Prehraj { id: "m2".into(), od_zaciatku: true });
    assert_eq!(kluc(&mut d, Kluc::Dole), AkciaS3::Nic, "film nemá sezóny");
    assert_eq!(kluc(&mut d, Kluc::Spat), AkciaS3::Zavriet);
    assert!(d.potrebne_deti().is_empty());
    // pozretý film: len Prehrať; chýbajúci súbor: žiadne tlačidlo
    let mut f = ukazka::detail_filmu_s3();
    f.suhrn.pouzivatel.pozrete = true;
    let mut d = DetailS3::novy(f.clone(), StupnicaTv::REFERENCNA);
    assert_eq!(kluc(&mut d, Kluc::Vpravo), AkciaS3::Nic);
    f.suhrn.dostupne = false;
    let mut d = DetailS3::novy(f, StupnicaTv::REFERENCNA);
    assert_eq!(d.zameranie(), None);
    assert_eq!(kluc(&mut d, Kluc::Ok), AkciaS3::Nic);
    assert_eq!(kluc(&mut d, Kluc::Spat), AkciaS3::Zavriet);
}

#[test]
fn serial_sezony_a_diely() {
    let mut d = DetailS3::novy(ukazka::detail_serialu_s3(), StupnicaTv::REFERENCNA);
    assert_eq!(d.potrebne_deti(), vec!["s1".to_string()]);
    assert!(d.potrebne_deti().is_empty(), "každé deti sa pýtajú raz");
    d.udalost(UdalostDetailuS3::Deti("s1".into(), ukazka::sezony_s3()));
    // vybraná je prvá sezóna s nepozretými dielmi (S2), špeciály sú na konci
    assert_eq!(d.potrebne_deti(), vec!["s1x2".to_string()]);
    d.udalost(UdalostDetailuS3::Deti("s1x2".into(), ukazka::diely_s3("s1x2")));
    assert!(d.potrebne_obrazky().iter().any(|z| z.id == "e1" && z.odkaz == "/s/e1"));
    // tlačidlo seriálu: ďalší diel (e1 = S2 · D3)
    assert_eq!(kluc(&mut d, Kluc::Ok), AkciaS3::Prehraj { id: "e1".into(), od_zaciatku: false });
    assert!(matches!(kluc(&mut d, Kluc::Dole), AkciaS3::Prekresli(_)));
    assert_eq!(d.zameranie(), Some((ZonaDetailu::Sezony, 1)));
    kluc(&mut d, Kluc::Dole);
    assert_eq!(d.zameranie(), Some((ZonaDetailu::Diely, 0)));
    kluc(&mut d, Kluc::Vpravo);
    kluc(&mut d, Kluc::Vpravo);
    assert_eq!(kluc(&mut d, Kluc::Ok), AkciaS3::Prehraj { id: "e1".into(), od_zaciatku: false });
    kluc(&mut d, Kluc::Vpravo);
    assert_eq!(kluc(&mut d, Kluc::Ok), AkciaS3::Nic, "chýbajúci diel sa neprehrá");
    // Späť: najprv na tlačidlá, potom zavrieť
    assert!(matches!(kluc(&mut d, Kluc::Spat), AkciaS3::Prekresli(_)));
    assert_eq!(d.zameranie(), Some((ZonaDetailu::Tlacidla, 0)));
    assert_eq!(kluc(&mut d, Kluc::Spat), AkciaS3::Zavriet);
    // iná sezóna: diely sa vypýtajú
    kluc(&mut d, Kluc::Dole);
    d.udalost(UdalostDetailuS3::Kluc(Kluc::Vlavo));
    assert_eq!(d.potrebne_deti(), vec!["s1x1".to_string()]);
}

/// H41 (vlastník 6. 12.): v rade dielov Home / End = prvý / posledný diel (zameraný celý na obrazovke), Page Up /
/// Page Down (CH±) o karty na obrazovke.
#[test]
fn diely_zaciatok_koniec_strana() {
    for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        let mut d = DetailS3::novy(ukazka::detail_serialu_s3(), stupnica(vp));
        d.potrebne_deti();
        d.udalost(UdalostDetailuS3::Deti("s1".into(), ukazka::sezony_s3()));
        d.potrebne_deti();
        d.udalost(UdalostDetailuS3::Deti("s1x2".into(), ukazka::diely_s3("s1x2")));
        kluc(&mut d, Kluc::Dole);
        kluc(&mut d, Kluc::Dole);
        assert_eq!(d.zameranie(), Some((ZonaDetailu::Diely, 0)));
        assert!(matches!(kluc(&mut d, Kluc::Koniec), AkciaS3::Prekresli(_)));
        assert_eq!(d.zameranie(), Some((ZonaDetailu::Diely, 6)), "S2 má 7 dielov");
        let o = d.zamerany_prvok().unwrap();
        assert!(v_bezpecnej_ploche(o.x, o.y, o.w, o.h), "{}: posledný diel viditeľný", vp.text());
        assert_eq!(kluc(&mut d, Kluc::Koniec), AkciaS3::Nic);
        assert_eq!(kluc(&mut d, Kluc::StranaDole), AkciaS3::Nic);
        kluc(&mut d, Kluc::Zaciatok);
        assert_eq!(d.zameranie(), Some((ZonaDetailu::Diely, 0)));
        let o = d.zamerany_prvok().unwrap();
        assert!(v_bezpecnej_ploche(o.x, o.y, o.w, o.h));
        kluc(&mut d, Kluc::StranaDole);
        let Some((ZonaDetailu::Diely, j)) = d.zameranie() else { panic!("diely") };
        assert!(j > 1, "{}: o stranu – {j}", vp.text());
        kluc(&mut d, Kluc::StranaHore);
        assert_eq!(d.zameranie(), Some((ZonaDetailu::Diely, 0)));
    }
}

#[test]
fn kazdy_prvok_dosiahnutelny_a_cely_viditelny() {
    for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        let d0 = serial(stupnica(vp));
        let mut videne = BTreeSet::new();
        let mut front = vec![d0];
        while let Some(d) = front.pop() {
            let Some(z) = d.zameranie() else { continue };
            let sezona = d.vybrana_sezona().unwrap_or_default().to_string();
            if !videne.insert((format!("{z:?}"), sezona)) {
                continue;
            }
            if let Some(o) = d.zamerany_prvok() {
                assert!(
                    v_bezpecnej_ploche(o.x, o.y, o.w, o.h),
                    "{} {z:?}: {o:?} mimo bezpečnej plochy",
                    vp.text()
                );
            }
            for k in [Kluc::Hore, Kluc::Dole, Kluc::Vlavo, Kluc::Vpravo] {
                let mut d2 = d.clone();
                kluc(&mut d2, k);
                front.push(d2);
            }
        }
        // 1 tlačidlo, 3 sezóny, diely: S1 5, S2 7, špeciály 2
        let pocet = |zona: &str| videne.iter().filter(|(z, _)| z.contains(zona)).count();
        assert_eq!(pocet("Tlacidla"), 3, "{}: tlačidlo pri každej sezóne", vp.text());
        assert_eq!(pocet("Sezony"), 3, "{}", vp.text());
        assert_eq!(pocet("Diely"), 5 + 7 + 2, "{}", vp.text());
    }
}

#[test]
fn obraz_citatelny_pri_kazdej_velkosti_a_jazyku() {
    let velkosti = if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    let mut chyby = Vec::new();
    for vp in velkosti {
        let st = stupnica(vp);
        let jazyky = if matches!(vp, VelkostPisma::Bezne | VelkostPisma::Najvacsie) {
            Jazyk::VSETKY.to_vec()
        } else {
            vec![Jazyk::Cs]
        };
        let temy: Vec<&Tema> = if PLNE && vp == VelkostPisma::Bezne {
            TEMY.iter().copied().filter(|t| t.tmava).collect()
        } else {
            vec![&NOC]
        };
        // stavy: film, seriál (tlačidlá), seriál (diely, obrazovka posunutá)
        let mut s2 = serial(st);
        kluc(&mut s2, Kluc::Dole);
        kluc(&mut s2, Kluc::Dole);
        kluc(&mut s2, Kluc::Vpravo);
        let stavy = [film(st), serial(st), s2];
        for j in jazyky {
            for t in &temy {
                for (n, d) in stavy.iter().enumerate() {
                    let meno = format!("{} {} {} stav {n}", vp.text(), j.kod(), t.meno);
                    merat_kontrast(true);
                    let mut k = d.kresli(&Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j }, 1.0);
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
    for (nazov, mut d) in [("film", film(StupnicaTv::REFERENCNA)), ("seriál", serial(StupnicaTv::REFERENCNA))]
    {
        let mut pred = d.kresli(&v, 1.0).p;
        assert_eq!(ramiky(&pred, NOC.zameranie), 1, "{nazov}");
        let kroky = if PLNE {
            vec![
                Kluc::Vpravo,
                Kluc::Vlavo,
                Kluc::Dole,
                Kluc::Vlavo,
                Kluc::Vpravo,
                Kluc::Dole,
                Kluc::Vpravo,
                Kluc::Vpravo,
                Kluc::Vpravo,
                Kluc::Vpravo,
                Kluc::Vpravo,
                Kluc::Hore,
                Kluc::Spat,
            ]
        } else {
            vec![Kluc::Vpravo, Kluc::Dole]
        };
        for (n, k) in kroky.into_iter().enumerate() {
            let a = d.udalost(UdalostDetailuS3::Kluc(k));
            let po = d.kresli(&v, 1.0).p;
            assert_eq!(ramiky(&po, NOC.zameranie), 1, "{nazov} krok {n} {k:?}: rámikov zamerania");
            match a {
                AkciaS3::Nic => assert!(pred == po, "{nazov} krok {n}: Nic, ale obraz sa zmenil"),
                AkciaS3::Prekresli(o) => {
                    for (i, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
                        if x != y {
                            let (bx, by) = ((i % po.sirka) as f32, (i / po.sirka) as f32);
                            assert!(
                                bx >= o.x.floor()
                                    && bx < (o.x + o.w).ceil()
                                    && by >= o.y.floor()
                                    && by < (o.y + o.h).ceil(),
                                "{nazov} krok {n} {k:?}: zmenený bod ({bx}, {by}) mimo oblasti {o:?}"
                            );
                        }
                    }
                }
                AkciaS3::Zavriet | AkciaS3::Prehraj { .. } => {}
                iny => panic!("{nazov} krok {n}: {iny:?}"),
            }
            // hostiteľ dodá, o čo obrazovka požiadala (diely inej sezóny, zábery) – potom celé znova
            obsluz(&mut d);
            pred = d.kresli(&v, 1.0).p;
        }
    }
}

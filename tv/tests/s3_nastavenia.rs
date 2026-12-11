//! Nastavenia LÝRY pre server médií S3: pohyb po riadkoch (nadpisy skupín sa preskakujú, obrazovka sa posúva),
//! výber hodnoty, príkazy pre hostiteľa, služby zo servera, odhlásenie s potvrdením; nakreslený obraz pri každej
//! veľkosti písma × 3 jazyky (text v bezpečnej ploche, nie menší ako popis, bez prekrytia, kontrast, jeden rámik);
//! prekreslenie len zmien; veľkosť titulkov sa prejaví v titulkoch.

use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{
    NastaveniaS3, OknoNastaveni, PrikazNastaveni, RiadokNastaveni, SluzbaNastaveni, TitulkyS3,
    UdajeNastaveni, UdalostNastaveni, UdalostTitulkov, VelkostTitulkov,
};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

fn udaje(sluzieb: usize) -> UdajeNastaveni {
    UdajeNastaveni {
        jazyk_zvuku: None,
        jazyk_titulkov: Some("sk".into()),
        inteligentny_zvuk: false,
        inteligentne_titulky: false,
        velkost_titulkov: VelkostTitulkov::Stredne,
        sluzby: (0..sluzieb)
            .map(|i| SluzbaNastaveni {
                id: format!("s{i}"),
                nazov: format!("Služba sledovania pozretého č. {}", i + 1),
                prepojenie_kodom: i != 1,
                prepojena: [Some(true), None, Some(false)].get(i % 3).copied().flatten(),
            })
            .collect(),
        tematicke: None,
    }
}

fn k(n: &mut NastaveniaS3, kl: Kluc) -> Option<PrikazNastaveni> {
    n.udalost(UdalostNastaveni::Kluc(kl)).prikaz
}

#[test]
fn pohyb_vyber_a_prikazy() {
    let mut n = NastaveniaS3::nove(StupnicaTv::REFERENCNA, udaje(3));
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::JazykZvuku));
    // jazyk zvuku: výber začína na vybranej (Pôvodný – H193: za Inteligentným výberom), dole na slovenčinu
    assert_eq!(k(&mut n, Kluc::Ok), None);
    assert_eq!(n.okno(), OknoNastaveni::Vyber(RiadokNastaveni::JazykZvuku, 1));
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::JazykZvuku(Some("sk".into()))));
    assert_eq!(n.okno(), OknoNastaveni::Ziadne);
    // titulky: vybraná slovenčina (index 2); hore na Vypnuté
    k(&mut n, Kluc::Dole);
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoNastaveni::Vyber(RiadokNastaveni::JazykTitulkov, 2));
    k(&mut n, Kluc::Hore);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::JazykTitulkov(None)));
    // veľkosť titulkov; Späť zavrie výber bez zmeny
    k(&mut n, Kluc::Dole);
    k(&mut n, Kluc::Ok);
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Spat), None);
    assert_eq!(n.okno(), OknoNastaveni::Ziadne);
    k(&mut n, Kluc::Ok);
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::VelkostTitulkov(VelkostTitulkov::Velke)));
    // služby: nadpis skupiny sa preskočí; H194: služba bez prepojenia kódom (nastavuje sa na webe servera) nie je
    // v zozname – namiesto nej malý riadok
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::Sluzba(0)));
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::Prepoj("s0".into())));
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::Sluzba(2)), "služba 1 len na webe – nie je");
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::Prepoj("s2".into())));
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::Adresa));
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::Adresa));
    // odhlásenie: predvolene Zrušiť, až po prepnutí Odhlásiť
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), None);
    assert_eq!(n.okno(), OknoNastaveni::Odhlasenie(false));
    assert_eq!(k(&mut n, Kluc::Ok), None);
    k(&mut n, Kluc::Ok);
    k(&mut n, Kluc::Vlavo);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::Odhlasit));
    assert_eq!(k(&mut n, Kluc::Dole), None, "na konci zoznamu");
    assert_eq!(k(&mut n, Kluc::Spat), Some(PrikazNastaveni::Zavriet));
    // nové údaje: zameranie ostane na tom istom riadku
    n.udalost(UdalostNastaveni::Udaje(Box::new(udaje(5))));
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::Odhlasit));
}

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
fn obraz_citatelny_pri_kazdej_velkosti_a_jazyku() {
    let velkosti = if cfg!(target_arch = "x86_64") {
        VelkostPisma::VSETKY.to_vec()
    } else {
        vec![VelkostPisma::Najvacsie]
    };
    let mut chyby = Vec::new();
    for vp in velkosti {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        let temy: Vec<&Tema> = if vp == VelkostPisma::Bezne {
            TEMY.iter().copied().filter(|t| t.tmava).collect()
        } else {
            vec![&NOC]
        };
        let mut stavy: Vec<(&str, NastaveniaS3)> = Vec::new();
        let mut a = NastaveniaS3::nove(st, udaje(6));
        for _ in 0..6 {
            k(&mut a, Kluc::Dole);
        }
        stavy.push(("zoznam dole", a.clone()));
        let mut b = NastaveniaS3::nove(st, udaje(2));
        k(&mut b, Kluc::Dole);
        k(&mut b, Kluc::Ok);
        stavy.push(("výber", b));
        let mut c = a.clone();
        for _ in 0..10 {
            k(&mut c, Kluc::Dole);
        }
        k(&mut c, Kluc::Ok);
        stavy.push(("odhlásenie", c));
        stavy.push(("bez služieb", NastaveniaS3::nove(st, udaje(0))));
        // H193: popis inteligentného výberu (jeden riadok malým písmom)
        let u = UdajeNastaveni { inteligentny_zvuk: true, inteligentne_titulky: true, ..udaje(2) };
        stavy.push(("inteligentný výber", NastaveniaS3::nove(st, u)));
        for j in Jazyk::VSETKY {
            for t in &temy {
                let v = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                for (meno_stavu, s) in &stavy {
                    let meno = format!("{} {} {} {meno_stavu}", vp.text(), j.kod(), t.meno);
                    merat_kontrast(true);
                    let mut kr = s.kresli(&v, 1.0);
                    merat_kontrast(false);
                    let m: Vec<Meranie> = kr.merania.take().unwrap_or_default();
                    for x in &m {
                        if let Some(min) = pozadovany_kontrast(t, x, true)
                            && x.najmensi + 1e-6 < min
                        {
                            chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", x.co, x.najmensi));
                        }
                        let v_ploche = x.x >= TV_OKRAJ_BEZ_OREZANIA_X - 0.5
                            && x.x + x.w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X + 0.5
                            && x.y >= TV_OKRAJ_BEZ_OREZANIA_Y - 0.5
                            && x.y + x.h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y + 0.5;
                        if !v_ploche {
                            chyby.push(format!("{meno}: „{}“ mimo bezpečnej plochy", x.co));
                        }
                        // H194: obrazovka v hustej stupnici (ako Nastavenia systému) – popis tej stupnice
                        if x.velkost + 1e-3 < s.stupnica().popis.velkost {
                            chyby.push(format!("{meno}: „{}“ menší ako popis", x.co));
                        }
                    }
                    // pri otvorenom okne je zoznam pod ním – prekrytie sa hľadá len medzi textami okna a zoznamu zvlášť
                    let okno = !matches!(s.okno(), OknoNastaveni::Ziadne);
                    if !okno {
                        for (i, a) in m.iter().enumerate() {
                            for b in &m[i + 1..] {
                                if a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y {
                                    chyby.push(format!("{meno}: „{}“ sa prekrýva s „{}“", a.co, b.co));
                                }
                            }
                        }
                    }
                    let r = ramiky(&kr.p, t.zameranie);
                    if r != 1 {
                        chyby.push(format!("{meno}: rámikov {r}"));
                    }
                }
            }
        }
    }
    chyby.sort();
    chyby.dedup();
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

#[test]
fn prekreslenie_len_zmien() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        let mut n = NastaveniaS3::nove(st, udaje(6));
        let mut pred = n.kresli(&v, 1.0).p;
        let kroky = [
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Ok,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Ok,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Ok,
            Kluc::Vlavo,
            Kluc::Spat,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Hore,
        ];
        for (i, kl) in kroky.into_iter().enumerate() {
            let o = n.udalost(UdalostNastaveni::Kluc(kl));
            let po = n.kresli(&v, 1.0).p;
            for (b, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
                if x != y {
                    let (bx, by) = ((b % 1920) as f32 + 0.5, (b / 1920) as f32 + 0.5);
                    let r = o
                        .prekresli
                        .unwrap_or_else(|| panic!("{} krok {i} {kl:?}: zmena bez prekreslenia", vp.text()));
                    assert!(
                        bx >= r.x && bx <= r.x + r.w && by >= r.y && by <= r.y + r.h,
                        "{} krok {i} {kl:?}: {bx},{by} mimo {r:?}",
                        vp.text()
                    );
                }
            }
            pred = po;
        }
    }
}

#[test]
fn velkost_titulkov() {
    let vtt = "WEBVTT\n\n00:00:01.000 --> 00:00:03.000\nSnežilo celú noc.\n";
    let mut t = TitulkyS3::nove(StupnicaTv::REFERENCNA);
    t.udalost(UdalostTitulkov::Nove(Some(Box::new(
        orchidea_media::titulky::rozober(vtt.as_bytes()).unwrap(),
    ))));
    t.udalost(UdalostTitulkov::Cas(1500));
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let velkost = |t: &TitulkyS3| {
        merat_kontrast(true);
        let mut k = t.kresli(&v, 1.0, 0);
        merat_kontrast(false);
        k.merania.take().unwrap_or_default()[0].velkost
    };
    let stredne = velkost(&t);
    assert!(t.udalost(UdalostTitulkov::Velkost(VelkostTitulkov::Velke)).is_some());
    assert!(velkost(&t) > stredne * 1.2);
    assert_eq!(t.udalost(UdalostTitulkov::Velkost(VelkostTitulkov::Velke)), None);
    t.udalost(UdalostTitulkov::Velkost(VelkostTitulkov::Male));
    assert!(velkost(&t) < stredne);
}

/// **H193 (vlastník 10. 12. 18:51):** „Inteligentný výber“ jazyka zvuku aj titulkov – prvá možnosť, predvolená
/// (hostiteľ ju pošle zapnutú), voľba jazyka ho vypne; zapnutý ukáže pod riadkami jeden riadok popisu.
#[test]
fn h193_inteligentny_vyber() {
    let u = UdajeNastaveni { inteligentny_zvuk: true, inteligentne_titulky: true, ..udaje(2) };
    let mut n = NastaveniaS3::nove(StupnicaTv::REFERENCNA, u);
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoNastaveni::Vyber(RiadokNastaveni::JazykZvuku, 0), "zvolený Inteligentný");
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::JazykZvuku(None)), "Pôvodný");
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoNastaveni::Vyber(RiadokNastaveni::JazykZvuku, 1));
    k(&mut n, Kluc::Hore);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::Inteligentny { zvuk: true }));
    // titulky: Inteligentný → Vypnuté → späť Inteligentný
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::JazykTitulkov));
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoNastaveni::Vyber(RiadokNastaveni::JazykTitulkov, 0));
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::JazykTitulkov(None)));
    k(&mut n, Kluc::Ok);
    k(&mut n, Kluc::Hore);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::Inteligentny { zvuk: false }));
    // popis sa preskakuje pri pohybe: z titulkov rovno na veľkosť titulkov
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::VelkostTitulkov));
    // obraz s popisom: text popisu je nakreslený (jeden riadok)
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    merat_kontrast(true);
    let mut kr = n.kresli(&v, 1.0);
    merat_kontrast(false);
    let m: Vec<Meranie> = kr.merania.take().unwrap_or_default();
    assert!(m.iter().any(|x| x.co.starts_with("Zvuk CZ, SK, EN; k cudziemu")), "popis voľby");
}

/// **H194 (vlastník 10. 12. 18:53 na 02 – „menšie písmo, tak ako inde“):** Nastavenia S3 v hustej stupnici ako
/// Nastavenia systému (písmo × 2/3) – texty riadkov rezom textu hustej stupnice, menším ako text TV.
#[test]
fn h194_mensie_pismo_ako_nastavenia_systemu() {
    let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
    let n = NastaveniaS3::nove(st, udaje(2));
    assert_eq!(*n.stupnica(), st.husta());
    assert!(n.stupnica().text.velkost < st.text.velkost);
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    merat_kontrast(true);
    let mut kr = n.kresli(&v, 1.0);
    merat_kontrast(false);
    let m: Vec<Meranie> = kr.merania.take().unwrap_or_default();
    assert!(m.iter().filter(|x| !x.ikona).all(|x| x.velkost <= st.husta().nadpis.velkost + 1e-3), "{m:?}");
    assert!(m.iter().any(|x| x.velkost == st.husta().text.velkost));
}

/// **H194 (vlastník 10. 12. 18:55):** v Prepojených službách len služby prepojiteľné z televízora (kódom) so stavom
/// (Prepojené / Neprepojené); ostatné rozšírenia servera nie – namiesto nich jeden malý riadok „Ďalšie služby
/// servera nastavíte na webe servera“; len webové = skupina len s týmto riadkom; bez služieb nič.
#[test]
fn h194_len_sluzby_prepojitelne_z_tv() {
    let st = StupnicaTv::REFERENCNA;
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let texty = |n: &NastaveniaS3| {
        merat_kontrast(true);
        let mut kr = n.kresli(&v, 1.0);
        merat_kontrast(false);
        kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect::<Vec<_>>()
    };
    let poznamka = "Ďalšie služby servera nastavíte na webe servera";
    let t = texty(&NastaveniaS3::nove(st, udaje(3)));
    assert!(t.iter().any(|x| x.contains("č. 1")) && t.iter().any(|x| x.contains("č. 3")), "{t:?}");
    assert!(!t.iter().any(|x| x.contains("č. 2")), "webová služba nie: {t:?}");
    assert!(t.iter().any(|x| x == "Prepojené") && t.iter().any(|x| x == "Neprepojené"), "{t:?}");
    assert!(t.iter().any(|x| x == poznamka) && !t.iter().any(|x| x == "Na webe servera"), "{t:?}");
    // len webové služby
    let mut u = udaje(3);
    for s in &mut u.sluzby {
        s.prepojenie_kodom = false;
    }
    let t = texty(&NastaveniaS3::nove(st, u));
    assert!(t.iter().any(|x| x == poznamka) && !t.iter().any(|x| x.contains("Služba")), "{t:?}");
    // len prepojiteľné: bez poznámky; bez služieb: bez skupiny
    let mut u = udaje(3);
    u.sluzby.remove(1);
    assert!(!texty(&NastaveniaS3::nove(st, u)).iter().any(|x| x == poznamka));
    assert!(!texty(&NastaveniaS3::nove(st, udaje(0))).iter().any(|x| x == "Prepojené služby"));
}

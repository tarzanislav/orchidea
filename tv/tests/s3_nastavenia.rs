//! Nastavenia LÝRY pre server médií S3: pohyb po riadkoch (nadpisy skupín sa preskakujú, obrazovka sa posúva),
//! výber hodnoty, príkazy pre hostiteľa, služby zo servera, odhlásenie s potvrdením; nakreslený obraz pri každej
//! veľkosti písma × 3 jazyky (text v bezpečnej ploche, nie menší ako popis, bez prekrytia, kontrast, jeden rámik);
//! prekreslenie len zmien; veľkosť titulkov sa prejaví v titulkoch.

use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{
    NastaveniaS3, OknoNastaveni, PrikazNastaveni, RiadokDomova, RiadokNastaveni, SluzbaNastaveni, TitulkyS3,
    UdajeNastaveni, UdalostNastaveni, UdalostTitulkov, VelkostTitulkov, VolbaSerialov, VolbaVerzie,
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
        ..Default::default()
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
    // H215: verzia filmu a seriály (H238: rozbaľovacia ponuka)
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::VerziaFilmu));
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::Serialy));
    // služby: nadpis skupiny sa preskočí; H194: služba bez prepojenia kódom (nastavuje sa na webe servera) nie je
    // v zozname – namiesto nej malý riadok
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::Sluzba(0)));
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::Prepoj("s0".into())));
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::Sluzba(2)), "služba 1 len na webe – nie je");
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::Prepoj("s2".into())));
    // H238: Moje zoznamy (stĺpce) v skupine Server médií
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::MojeZoznamy));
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
        // H215: podokno Domov S3 (zameraný riadok a presúvaný riadok), seriály vypnuté a pevná verzia
        let mut d = NastaveniaS3::nove(st, s_domovom(udaje(1)));
        while d.zameranie() != Some(RiadokNastaveni::DomovS3) {
            k(&mut d, Kluc::Dole);
        }
        k(&mut d, Kluc::Ok);
        k(&mut d, Kluc::Dole);
        stavy.push(("domov S3", d.clone()));
        k(&mut d, Kluc::Vpravo);
        stavy.push(("domov S3 presun", d));
        let u = UdajeNastaveni {
            verzia: VolbaVerzie::Uhd,
            serialy: VolbaSerialov::Vypnute,
            ..s_domovom(udaje(2))
        };
        stavy.push(("verzia 4K, seriály vypnuté", NastaveniaS3::nove(st, u)));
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

/// **H215:** riadky Domova S3 ako ich pošle relácia (prvé dva bez nadpisu servera – z katalógu textov).
fn s_domovom(u: UdajeNastaveni) -> UdajeNastaveni {
    let r = |id: &str, nadpis: &str, zapnuty| RiadokDomova { id: id.into(), nadpis: nadpis.into(), zapnuty };
    UdajeNastaveni {
        domov: Some(vec![
            r("orchidea:pokracovat", "", true),
            r("orchidea:dalsi-diel", "", true),
            r("recent", "Novo pridané", true),
            r("favorites", "Obľúbené", false),
            r("watchlist", "Chcem vidieť", true),
        ]),
        ..u
    }
}

/// **H215 (vlastník 10. 12. 18:59, 11. 12. 09:10):** tri nové riadky – Verzia filmu, Seriály (**H238:** obe ako
/// rozbaľovacia ponuka ako Jazyk zvuku – OK alebo ▶ otvorí, šípky, OK vyberie, Späť zavrie bez zmeny) a Domov S3
/// (H238: „S3 – menu“; jediné podokno: OK zapne či vypne, posledný zapnutý ostáva, ▶ vezme riadok, ▲ ▼ ho
/// presúvajú, OK pustí – celé poradie hostiteľovi). Popis pod riadkom sa mení s hodnotou.
#[test]
fn h215_verzia_serialy_a_domov_s3() {
    let mut n = NastaveniaS3::nove(StupnicaTv::REFERENCNA, s_domovom(udaje(1)));
    let texty = |n: &NastaveniaS3| {
        let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
        merat_kontrast(true);
        let mut kr = n.kresli(&v, 1.0);
        merat_kontrast(false);
        kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect::<Vec<_>>()
    };
    let t = texty(&n);
    for s in ["Verzia filmu", "Inteligentná", "Seriály", "Inteligentne", "S3 – menu", "4 z 5", "3 stĺpce"]
    {
        assert!(t.iter().any(|x| x == s), "{s}: {t:?}");
    }
    assert!(t.iter().any(|x| x.starts_with("Dabing CZ, SK")), "popis verzie: {t:?}");
    assert!(t.iter().any(|x| x.starts_with("Ďalší diel sám po 10 s")), "popis seriálov: {t:?}");
    for _ in 0..3 {
        k(&mut n, Kluc::Dole);
    }
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::VerziaFilmu));
    // H238: rozbaľovacia ponuka (kurzor na zvolenej), šípky, OK vyberie
    assert_eq!(k(&mut n, Kluc::Ok), None);
    assert_eq!(n.okno(), OknoNastaveni::Vyber(RiadokNastaveni::VerziaFilmu, 0));
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::VerziaFilmu(VolbaVerzie::Fhd)));
    assert_eq!(n.okno(), OknoNastaveni::Ziadne);
    assert_eq!(k(&mut n, Kluc::Vpravo), None, "▶ otvorí ponuku");
    assert_eq!(n.okno(), OknoNastaveni::Vyber(RiadokNastaveni::VerziaFilmu, 1));
    k(&mut n, Kluc::Dole);
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Dole), None, "na konci ponuky");
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::VerziaFilmu(VolbaVerzie::Uhd)));
    k(&mut n, Kluc::Ok);
    assert_eq!(k(&mut n, Kluc::Spat), None, "Späť bez zmeny");
    assert_eq!(n.okno(), OknoNastaveni::Ziadne);
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::VerziaFilmu), "zameranie ostáva");
    assert!(
        texty(&n).iter().any(|x| x == "4K") && texty(&n).iter().any(|x| x.starts_with("Zvolené rozlíšenie"))
    );
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::Serialy), "popis sa preskočí");
    // H222: tri hodnoty – Inteligentne, Bez prestávky, Vypnuté (H238: v rozbaľovacej ponuke)
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoNastaveni::Vyber(RiadokNastaveni::Serialy, 0));
    let t = texty(&n);
    for s in ["Inteligentne", "Bez prestávky", "Vypnuté"] {
        assert!(t.iter().any(|x| x == s), "ponuka: {s} {t:?}");
    }
    k(&mut n, Kluc::Dole);
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::Serialy(VolbaSerialov::Vypnute)));
    assert!(texty(&n).iter().any(|x| x == "Vypnuté"));
    k(&mut n, Kluc::Vpravo);
    k(&mut n, Kluc::Hore);
    k(&mut n, Kluc::Hore);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::Serialy(VolbaSerialov::Inteligentne)));
    // služba, potom Domov S3 (skupina Server médií)
    k(&mut n, Kluc::Dole);
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::DomovS3));
    assert_eq!(k(&mut n, Kluc::Ok), None);
    assert_eq!(n.okno(), OknoNastaveni::Domov { zam: 0, presun: false });
    let poradie = |v: &[(&str, bool)]| {
        Some(PrikazNastaveni::RiadkyDomova(v.iter().map(|(i, z)| (i.to_string(), *z)).collect()))
    };
    // Obľúbené zapnúť
    for _ in 0..3 {
        k(&mut n, Kluc::Dole);
    }
    assert_eq!(
        k(&mut n, Kluc::Ok),
        poradie(&[
            ("orchidea:pokracovat", true),
            ("orchidea:dalsi-diel", true),
            ("recent", true),
            ("favorites", true),
            ("watchlist", true)
        ])
    );
    // Obľúbené vziať a presunúť na začiatok – poradie ide až po pustení
    assert_eq!(k(&mut n, Kluc::Vpravo), None);
    assert_eq!(n.okno(), OknoNastaveni::Domov { zam: 3, presun: true });
    for _ in 0..5 {
        assert_eq!(k(&mut n, Kluc::Hore), None);
    }
    assert_eq!(n.okno(), OknoNastaveni::Domov { zam: 0, presun: true });
    assert_eq!(
        k(&mut n, Kluc::Ok),
        poradie(&[
            ("favorites", true),
            ("orchidea:pokracovat", true),
            ("orchidea:dalsi-diel", true),
            ("recent", true),
            ("watchlist", true)
        ])
    );
    assert_eq!(n.okno(), OknoNastaveni::Domov { zam: 0, presun: false });
    // nadpis z katalógu textov (rad KLÍČA bez nadpisu servera) v podokne
    assert!(texty(&n).iter().any(|x| x == "Pokračovať v sledovaní"), "{:?}", texty(&n));
    // vypnúť všetky okrem jedného – posledný zapnutý ostáva
    for i in 0..5 {
        if i > 0 {
            k(&mut n, Kluc::Dole);
        }
        k(&mut n, Kluc::Ok);
    }
    let OknoNastaveni::Domov { .. } = n.okno() else { panic!("podokno") };
    assert_eq!(k(&mut n, Kluc::Ok), None, "posledný zapnutý ostáva");
    assert!(texty(&n).iter().any(|x| x == "1 z 5"), "{:?}", texty(&n));
    // Späť zavrie podokno, zameranie na riadku
    assert_eq!(k(&mut n, Kluc::Spat), None);
    assert_eq!(n.okno(), OknoNastaveni::Ziadne);
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::DomovS3));
    // ▶ otvorí podokno ako OK; bez domova riadok nie je
    k(&mut n, Kluc::Vpravo);
    assert!(matches!(n.okno(), OknoNastaveni::Domov { .. }));
    let mut videne = Vec::new();
    let mut bez = NastaveniaS3::nove(StupnicaTv::REFERENCNA, udaje(1));
    for _ in 0..12 {
        videne.push(bez.zameranie());
        k(&mut bez, Kluc::Dole);
    }
    assert!(!videne.contains(&Some(RiadokNastaveni::DomovS3)), "bez domova riadok Domov S3 nie je");
}

/// **H215 (vlastník 11. 12. 09:10, bod 4):** Nastavenia S3 na 02 bez posúvania aj s tromi novými riadkami pri
/// každom písme a 0–2 službách – Odhlásiť aj nové riadky celé na obrazovke; pri bežnom písme aj popisy nových riadkov.
#[test]
fn h215_na_02_bez_posuvania() {
    let mut chyby = Vec::new();
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        for sluzieb in 0..=2 {
            let u = UdajeNastaveni {
                inteligentny_zvuk: true,
                inteligentne_titulky: true,
                tematicke: Some(Default::default()),
                ..s_domovom(udaje(sluzieb))
            };
            let n = NastaveniaS3::nove(st, u);
            for j in Jazyk::VSETKY {
                let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                merat_kontrast(true);
                let mut kr = n.kresli(&v, 1.0);
                merat_kontrast(false);
                let t: Vec<String> =
                    kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect();
                let mut kluce = vec![
                    "s3.nastavenia.verzia",
                    "s3.nastavenia.serialy",
                    "s3.nastavenia.domov",
                    "s3.tematicke.nadpis",
                    "s3.nastavenia.odhlasit",
                ];
                if vp == VelkostPisma::Bezne {
                    kluce.extend(["s3.nastavenia.verzia_popis", "s3.nastavenia.serialy_popis"]);
                }
                for kl in kluce {
                    let s = orchidea_tv::texty::text(j, kl);
                    if !t.iter().any(|x| x == s) {
                        chyby.push(format!("{} služieb {sluzieb} {j:?}: „{s}“ nie je celý", vp.text()));
                    }
                }
                if j == Jazyk::Sk {
                    println!(
                        "H215 nastavenia {} služieb {sluzieb}: popisy verzia {}, seriály {}, domov {}",
                        vp.text(),
                        t.iter().any(|x| x.starts_with("Dabing")),
                        t.iter().any(|x| x.starts_with("Ďalší diel")),
                        t.iter().any(|x| x.starts_with("Riadky Domova"))
                    );
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// **H222 (vlastník 11. 12. 14:41):** Seriály – ten istý jeden riadok, hodnoty Inteligentne, Bez prestávky, Vypnuté
/// (H238: z rozbaľovacej ponuky – OK alebo ▶); popis jeden riadok podľa hodnoty. Na 02 bez posúvania pri každej hodnote,
/// písme, jazyku a 0–2 službách (ako H215): riadky aj Odhlásiť celé, pri bežnom písme aj celý popis seriálov.
#[test]
fn h222_serialy_tri_hodnoty_na_02() {
    let mut n = NastaveniaS3::nove(StupnicaTv::REFERENCNA, s_domovom(udaje(1)));
    while n.zameranie() != Some(RiadokNastaveni::Serialy) {
        k(&mut n, Kluc::Dole);
    }
    let texty = |n: &NastaveniaS3| {
        let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
        merat_kontrast(true);
        let mut kr = n.kresli(&v, 1.0);
        merat_kontrast(false);
        kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect::<Vec<_>>()
    };
    assert!(texty(&n).iter().any(|x| x == "Ďalší diel sám po 10 s, po 5 dieloch otázka"), "{:?}", texty(&n));
    let vyber = |n: &mut NastaveniaS3, i: usize| {
        assert_eq!(k(n, Kluc::Vpravo), None, "▶ otvorí ponuku");
        while let OknoNastaveni::Vyber(_, c) = n.okno()
            && c != i
        {
            k(n, if c < i { Kluc::Dole } else { Kluc::Hore });
        }
        k(n, Kluc::Ok)
    };
    assert_eq!(vyber(&mut n, 1), Some(PrikazNastaveni::Serialy(VolbaSerialov::BezPrestavky)));
    let t = texty(&n);
    assert!(t.iter().any(|x| x == "Bez prestávky"), "{t:?}");
    assert!(t.iter().any(|x| x == "Ďalší diel sám po 10 s aj celú noc"), "{t:?}");
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::Serialy), "zameranie ostáva");
    assert_eq!(vyber(&mut n, 2), Some(PrikazNastaveni::Serialy(VolbaSerialov::Vypnute)));
    assert_eq!(vyber(&mut n, 0), Some(PrikazNastaveni::Serialy(VolbaSerialov::Inteligentne)));
    assert_eq!(vyber(&mut n, 1), Some(PrikazNastaveni::Serialy(VolbaSerialov::BezPrestavky)));
    // 02 bez posúvania
    let hodnota = |v: VolbaSerialov| match v {
        VolbaSerialov::Inteligentne => ("s3.nastavenia.serialy_inteligentne", "s3.nastavenia.serialy_popis"),
        VolbaSerialov::BezPrestavky => {
            ("s3.nastavenia.serialy_bez_prestavky", "s3.nastavenia.serialy_popis_bez_prestavky")
        }
        VolbaSerialov::Vypnute => ("s3.nastavenia.serialy_vypnute", "s3.nastavenia.serialy_popis_vypnute"),
    };
    let mut chyby = Vec::new();
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        for sluzieb in 0..=2 {
            for hod in VolbaSerialov::VSETKY {
                let u = UdajeNastaveni {
                    inteligentny_zvuk: true,
                    inteligentne_titulky: true,
                    tematicke: Some(Default::default()),
                    serialy: hod,
                    ..s_domovom(udaje(sluzieb))
                };
                let n = NastaveniaS3::nove(st, u);
                for j in Jazyk::VSETKY {
                    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                    merat_kontrast(true);
                    let mut kr = n.kresli(&v, 1.0);
                    merat_kontrast(false);
                    let t: Vec<String> =
                        kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect();
                    let (kh, kp) = hodnota(hod);
                    let mut kluce = vec![
                        "s3.nastavenia.verzia",
                        "s3.nastavenia.serialy",
                        kh,
                        "s3.nastavenia.domov",
                        "s3.tematicke.nadpis",
                        "s3.nastavenia.odhlasit",
                    ];
                    if vp == VelkostPisma::Bezne {
                        kluce.push(kp);
                    }
                    for kl in kluce {
                        let s = orchidea_tv::texty::text(j, kl);
                        if !t.iter().any(|x| x == s) {
                            chyby.push(format!(
                                "{} služieb {sluzieb} {hod:?} {j:?}: „{s}“ nie je celý",
                                vp.text()
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// **H238 (vlastník 11. 12.):** riadok **Moje zoznamy** (3 stĺpce / 4 stĺpce, predvolené 3) – rozbaľovacia ponuka ako
/// Jazyk zvuku; riadok Domova S3 má meno „<meno S3 z dlaždice> – menu“ (bez mena „S3 – menu“), počet riadkov ostáva.
#[test]
fn h238_moje_zoznamy_a_meno_menu() {
    use orchidea_tv::s3::{StlpceZoznamov, nadpis_menu};
    let mut n = NastaveniaS3::nove(StupnicaTv::REFERENCNA, s_domovom(udaje(1)));
    while n.zameranie() != Some(RiadokNastaveni::MojeZoznamy) {
        assert!(k(&mut n, Kluc::Dole).is_none());
    }
    assert_eq!(k(&mut n, Kluc::Ok), None);
    assert_eq!(n.okno(), OknoNastaveni::Vyber(RiadokNastaveni::MojeZoznamy, 0), "predvolené 3 stĺpce");
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazNastaveni::StlpceZoznamov(StlpceZoznamov::Styri)));
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Cs };
    merat_kontrast(true);
    let mut kr = n.kresli(&v, 1.0);
    merat_kontrast(false);
    let t: Vec<String> = kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect();
    assert!(t.iter().any(|x| x == "Moje seznamy") && t.iter().any(|x| x == "4 sloupce"), "{t:?}");
    assert!(t.iter().any(|x| x == "S3 – menu") && t.iter().any(|x| x == "4 z 5"), "{t:?}");
    assert_eq!(nadpis_menu(Jazyk::Sk, Some("  Kino\u{7}  doma ")), "Kino doma – menu");
    assert_eq!(nadpis_menu(Jazyk::En, None), "S3 – menu");
    assert_eq!(nadpis_menu(Jazyk::Cs, Some("   ")), "S3 – menu");
}

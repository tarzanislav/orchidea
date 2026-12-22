//! **H206 – Tematické zoznamy S3** (vlastník 10. 12. 19:34–19:44): v ľavom menu S3 pod blokom Hľadať samostatný
//! orámovaný blok s nadpismi tematických zoznamov **tučne**; zameranie / OK → vpravo tituly zoznamu. Nastavenia S3 →
//! Tematické zoznamy: blok a jednotlivé zoznamy (panel so zaškrtávacími políčkami), na 02 bez posúvania.
//!
//! Skúšky: na 02 (95 × 54 cm) pri každej veľkosti písma × 3 jazyky, menu s názvami aj len ikony, s 3 aj 5 nadpismi
//! – položky v bezpečnej ploche, bez prekrytia, blok samostatný, texty v páse menu, nadpisy hrubším ťahom, kontrast
//! v téme Noc aj v sezónnych výzdobách; nadpisy celé (šírka pásu s nimi ráta), režim menu sa nemení; pohyb.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::lave_menu::{PrikazMenu, UdalostMenu};
use orchidea_tv::s3::nastavenia::StavPravidla;
use orchidea_tv::s3::{
    NastaveniaS3, OknoNastaveni, PolozkaNavigacie as P, PrikazNastaveni, RiadokNastaveni,
    TematickeNastavenia, TematickyRiadok, UdajeNastaveni, UdalostNastaveni, menu_s3, menu_s3_s_tematickymi,
    menu_s3_so_stalymi,
};
use orchidea_tv::texty::{self, Jazyk};
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Kreslic, Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema, Vyzdoba, s_vyzdobou};

/// 02: televízor 95 × 54 cm.
fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

fn nadpisy(n: usize) -> Vec<String> {
    ["Vianoce CZ/SK", "Vianoce", "Jarné prázdniny", "Veľká noc", "Zima"][..n]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// Texty menu nakreslené na prázdne plátno (meranie kontrastu zapnuté).
fn texty_menu(m: &orchidea_tv::lave_menu::LaveMenu<P>, t: &'static Tema, j: Jazyk) -> Vec<Meranie> {
    let v = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
    merat_kontrast(true);
    let mut k = Kreslic::novy(1920.0, 1080.0, 1.0, t.okolie);
    m.kresli_na(&mut k, &v);
    merat_kontrast(false);
    k.merania.take().unwrap_or_default()
}

#[test]
fn h206_blok_tematickych_zoznamov_v_menu() {
    for vp in VelkostPisma::VSETKY {
        let st = stupnica(vp);
        for n in [3usize, 5] {
            for rozbalene in [true, false] {
                let co = format!("{} nadpisov {n} názvy {rozbalene}", vp.text());
                let bez = menu_s3(st, P::Filmy, rozbalene);
                let mut m = menu_s3_s_tematickymi(st, P::Filmy, rozbalene, &nadpisy(n));
                // šírka pásu ráta s nadpismi (tučne) – nadpis sa nekráti; menu s názvami ostáva s názvami
                if vp == VelkostPisma::Bezne {
                    println!("H206 {co}: šírka menu {:.1} → {:.1}", bez.sirka(), m.sirka());
                }
                // režim málo miesta (pás len s ikonami, názvy nad obsahom) sa blokom nemení
                let uzke = |x: &orchidea_tv::lave_menu::LaveMenu<P>| x.sirka() + 1.0 < x.sirka_s_nazvami();
                assert_eq!(uzke(&m), uzke(&bez), "{co}: režim menu sa nemení");
                // H206: najväčšie písmo na 02 – len toľko zoznamov, koľko sa zmestí nad Nastavenia
                let n_max = n;
                let n = (0..m.pocet()).filter(|&i| matches!(m.id(i), Some(P::Tematicky(_)))).count();
                println!("H206 {co}: v menu {n} z {n_max}");
                assert!(n >= 1, "{co}: aspoň jeden tematický zoznam");
                if matches!(vp, VelkostPisma::Mensie | VelkostPisma::Bezne) {
                    assert_eq!(n, n_max, "{co}: pri bežnom písme všetky");
                }
                assert_eq!(m.pocet(), bez.pocet() + n, "{co}: počet položiek");
                let o: Vec<_> = (0..m.pocet()).map(|i| m.polozka(i)).collect();
                for (i, a) in o.iter().enumerate() {
                    assert!(
                        a.y >= st.akcia_y() - 0.5 && a.y + a.h <= 1080.0 - st.akcia_y() + 0.5,
                        "{co}: položka {i} mimo bezpečnej plochy"
                    );
                    assert!(a.x >= st.akcia_x() - 0.5, "{co}: položka {i} vľavo");
                    if let Some(b) = o.get(i + 1) {
                        assert!(a.y + a.h <= b.y + 0.5, "{co}: položka {i} cez {}", i + 1);
                    }
                }
                // blok: Hľadať (7), tematické 8 … 8 + n − 1, potom Nastavenia (dole)
                let medzera = |i: usize| o[i + 1].y - (o[i].y + o[i].h);
                // medzera v bloku Domov · Filmy (0) je menšia ako medzi blokmi
                assert!(medzera(7) > medzera(0) + 1.0, "{co}: blok oddelený od Hľadať");
                assert!(medzera(8 + n - 1) > medzera(0) + 1.0, "{co}: blok oddelený od Nastavení");
                if n > 1 {
                    assert!(medzera(8) < medzera(7), "{co}: zoznamy v jednom bloku");
                }
                // pohyb: z Hľadať dole na prvý tematický zoznam – náhľad po pokoji, OK otvorí
                m.zameraj(true);
                while m.zamerana() != Some(P::Hladat) {
                    m.udalost(UdalostMenu::Kluc(Kluc::Dole));
                }
                m.udalost(UdalostMenu::Kluc(Kluc::Dole));
                assert_eq!(m.zamerana(), Some(P::Tematicky(0)), "{co}");
                assert!(m.potrebny_pokoj().is_some(), "{co}: náhľad po pokoji");
                assert_eq!(m.udalost(UdalostMenu::Pokoj).prikaz, Some(PrikazMenu::Nahlad(P::Tematicky(0))));
                assert_eq!(
                    m.udalost(UdalostMenu::Kluc(Kluc::Ok)).prikaz,
                    Some(PrikazMenu::Otvor(P::Tematicky(0)))
                );
                assert_eq!(m.aktivna(), P::Tematicky(0));
                for _ in 1..n {
                    m.udalost(UdalostMenu::Kluc(Kluc::Dole));
                }
                assert_eq!(m.zamerana(), Some(P::Tematicky(n as u8 - 1)), "{co}: posledný zoznam bloku");
                m.udalost(UdalostMenu::Kluc(Kluc::Dole));
                assert_eq!(m.zamerana(), Some(P::Nastavenia), "{co}: pod blokom Nastavenia");
                // skok na písmeno podľa nadpisu (V – Vianoce CZ/SK)
                m.udalost(UdalostMenu::Kluc(Kluc::Znak('v')));
                assert_eq!(m.zamerana(), Some(P::Tematicky(0)), "{co}: skok na písmeno");
                m.zameraj(rozbalene);
                for j in Jazyk::VSETKY {
                    let t = texty_menu(&m, &NOC, j);
                    let t: Vec<&Meranie> = t.iter().filter(|x| !x.ikona && !x.co.trim().is_empty()).collect();
                    if !rozbalene {
                        assert!(t.is_empty(), "{co}: len ikony");
                        continue;
                    }
                    // nadpisy sú v menu (celé alebo skrátené „…“) a v páse menu
                    for (i, nd) in nadpisy(n).iter().enumerate() {
                        // celý nadpis (nekráti sa)
                        let x = t
                            .iter()
                            .find(|x| x.co == *nd)
                            .unwrap_or_else(|| panic!("{co} {j:?}: nadpis {i} celý"));
                        assert!(x.x + x.w <= m.sirka_s_nazvami() + 0.5, "{co} {j:?}: „{}“ v páse", x.co);
                        let p = m.polozka(8 + i);
                        assert!(x.y >= p.y - 0.5 && x.y + x.h <= p.y + p.h + 0.5, "{co} {j:?}: v riadku {i}");
                    }
                    for (i, a) in t.iter().enumerate() {
                        for b in &t[i + 1..] {
                            let d = 0.5;
                            assert!(
                                !(a.x + d < b.x + b.w
                                    && a.x + a.w > b.x + d
                                    && a.y + d < b.y + b.h
                                    && a.y + a.h > b.y + d),
                                "{co} {j:?}: „{}“ cez „{}“",
                                a.co,
                                b.co
                            );
                        }
                    }
                }
            }
        }
    }
}

/// Nadpisy tučne: hrubší ťah (viac tmavých bodov) ako rovnaký text bežnej položky.
#[test]
fn h206_nadpisy_tucne() {
    let st = stupnica(VelkostPisma::Bezne);
    // ten istý text ako bežná položka (Hľadať) a ako tematický nadpis – tučný má viac bodov textu
    let hladat = texty::text(Jazyk::Sk, "s3.kniznica.hladat").to_string();
    let m = menu_s3_s_tematickymi(st, P::Domov, true, std::slice::from_ref(&hladat));
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut k = Kreslic::novy(1920.0, 1080.0, 1.0, 0);
    m.kresli_polozky(&mut k, &v);
    let svetle = |i: usize| {
        let o = m.polozka(i);
        let mut n = 0usize;
        for y in o.y as usize..(o.y + o.h) as usize {
            for x in (o.x + o.h) as usize..(o.x + o.w) as usize {
                let b = k.p.body[y * k.p.sirka + x];
                if (b >> 16 & 0xFF) + (b >> 8 & 0xFF) + (b & 0xFF) > 300 {
                    n += 1;
                }
            }
        }
        n
    };
    let (bezne, tucne) = (svetle(7), svetle(8));
    println!("H206 body textu Hľadať: bežne {bezne}, tučne {tucne}");
    assert!(tucne as f32 > bezne as f32 * 1.15, "nadpis tematického zoznamu tučne: {tucne} ≤ {bezne}");
}

/// Kontrast textov menu s blokom v téme Noc a v každej výzdobe (zima, Vianoce, jar …) a všetkých témach.
#[test]
fn h206_kontrast_vo_vyzdobach() {
    let st = stupnica(VelkostPisma::Bezne);
    let mut chyby = Vec::new();
    let mut m = menu_s3_s_tematickymi(st, P::Tematicky(1), true, &nadpisy(3));
    m.zameraj(true);
    m.udalost(UdalostMenu::Kluc(Kluc::Dole));
    for zaklad in TEMY.iter() {
        for vyzdoba in std::iter::once(Vyzdoba::Ziadna).chain(Vyzdoba::S_OZDOBAMI) {
            let t = s_vyzdobou(zaklad, vyzdoba);
            for x in texty_menu(&m, t, Jazyk::Sk) {
                if let Some(min) = pozadovany_kontrast(t, &x, true)
                    && x.najmensi + 1e-6 < min
                {
                    chyby.push(format!(
                        "{} {}: „{}“ {:.2} : 1, treba {min}",
                        zaklad.meno,
                        vyzdoba.kod(),
                        x.co,
                        x.najmensi
                    ));
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

// ------------------------------------------------------------------------------------------ Nastavenia S3

fn tematicke() -> TematickeNastavenia {
    let r =
        |nadpis: &str, zapnuty, stav| TematickyRiadok { nadpis: nadpis.into(), zapnuty, stav, stale: false };
    TematickeNastavenia {
        blok: true,
        zoznamy: vec![
            r("Vianoce CZ/SK", true, StavPravidla::Teraz),
            r("Vianoce", true, StavPravidla::Teraz),
            r("Valentín", true, StavPravidla::BezZoznamu),
            r("Jarné prázdniny", true, StavPravidla::BezTerminov),
            r("MDŽ", false, StavPravidla::BezZoznamu),
            r("Veľká noc", true, StavPravidla::Hlada),
            r("SNP", true, StavPravidla::BezZoznamu),
            r("Zima", true, StavPravidla::Teraz),
            r("Jar", true, StavPravidla::MimoObdobia),
            r("Leto", true, StavPravidla::BezZoznamu),
            r("Jeseň", true, StavPravidla::MimoObdobia),
        ],
    }
}

fn udaje(sluzieb: usize) -> UdajeNastaveni {
    UdajeNastaveni {
        inteligentny_zvuk: true,
        inteligentne_titulky: true,
        sluzby: (0..sluzieb)
            .map(|i| orchidea_tv::s3::SluzbaNastaveni {
                id: format!("s{i}"),
                nazov: "Služba sledovania".into(),
                prepojenie_kodom: true,
                prepojena: Some(true),
            })
            .collect(),
        tematicke: Some(tematicke()),
        ..Default::default()
    }
}

fn kl(n: &mut NastaveniaS3, k: Kluc) -> Option<PrikazNastaveni> {
    n.udalost(UdalostNastaveni::Kluc(k)).prikaz
}

#[test]
fn h206_nastavenia_riadok_a_panel() {
    let mut n = NastaveniaS3::nove(StupnicaTv::REFERENCNA, udaje(1));
    // jazyk zvuku, titulkov, veľkosť titulkov, verzia filmu, seriály (H215), služba, tematické zoznamy
    for _ in 0..6 {
        kl(&mut n, Kluc::Dole);
    }
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::Tematicke));
    assert_eq!(kl(&mut n, Kluc::Ok), None);
    assert_eq!(n.okno(), OknoNastaveni::Tematicke(0));
    // blok vypnúť a zapnúť – panel ostáva otvorený
    assert_eq!(kl(&mut n, Kluc::Ok), Some(PrikazNastaveni::TematickyBlok(false)));
    assert_eq!(kl(&mut n, Kluc::Ok), Some(PrikazNastaveni::TematickyBlok(true)));
    assert_eq!(n.okno(), OknoNastaveni::Tematicke(0));
    // druhý zoznam (Vianoce) vypnúť, MDŽ (vypnuté) zapnúť
    kl(&mut n, Kluc::Dole);
    kl(&mut n, Kluc::Dole);
    assert_eq!(kl(&mut n, Kluc::Ok), Some(PrikazNastaveni::TematickyZoznam { index: 1, zapnut: false }));
    for _ in 0..3 {
        kl(&mut n, Kluc::Dole);
    }
    assert_eq!(kl(&mut n, Kluc::Ok), Some(PrikazNastaveni::TematickyZoznam { index: 4, zapnut: true }));
    // dole najviac na posledný; Späť zavrie, zameranie ostáva na riadku
    for _ in 0..20 {
        kl(&mut n, Kluc::Dole);
    }
    assert_eq!(n.okno(), OknoNastaveni::Tematicke(11));
    assert_eq!(kl(&mut n, Kluc::Spat), None);
    assert_eq!(n.okno(), OknoNastaveni::Ziadne);
    assert_eq!(n.zameranie(), Some(RiadokNastaveni::Tematicke));
    // ◀ tiež zavrie
    kl(&mut n, Kluc::Ok);
    kl(&mut n, Kluc::Vlavo);
    assert_eq!(n.okno(), OknoNastaveni::Ziadne);
    // bez tematických zoznamov (starší hostiteľ) skupina nie je
    let mut bez = NastaveniaS3::nove(StupnicaTv::REFERENCNA, UdajeNastaveni { tematicke: None, ..udaje(1) });
    for _ in 0..6 {
        kl(&mut bez, Kluc::Dole);
    }
    // H238: riadok Moje zoznamy (stĺpce) pred adresou servera
    assert_eq!(bez.zameranie(), Some(RiadokNastaveni::MojeZoznamy));
    kl(&mut bez, Kluc::Dole);
    assert_eq!(bez.zameranie(), Some(RiadokNastaveni::Adresa));
}

/// Nastavenia S3 na 02 bez posúvania aj s riadkom Tematické zoznamy pri každom písme a 0–2 službách (H210 D3 – pri
/// najväčšom písme bez popisu a nadpisu skupiny); panel: texty v ňom, bez prekrytia, kontrast.
#[test]
fn h206_nastavenia_na_02_bez_posuvania_a_panel_citatelny() {
    let mut chyby = Vec::new();
    for vp in [VelkostPisma::Bezne, VelkostPisma::Vacsie, VelkostPisma::Najvacsie] {
        let st = stupnica(vp);
        for sluzieb in 0..=2 {
            let n = NastaveniaS3::nove(st, udaje(sluzieb));
            for j in Jazyk::VSETKY {
                let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                merat_kontrast(true);
                let mut k = n.kresli(&v, 1.0);
                merat_kontrast(false);
                let t: Vec<Meranie> = k.merania.take().unwrap_or_default();
                // všetky riadky nakreslené (nič nie je pod spodkom – kreslia sa len celé prvky)
                // bez skupiny (pred H206) – na porovnanie: čo sa nezmestilo ani predtým, nie je chyba H206
                merat_kontrast(true);
                let mut bez = NastaveniaS3::nove(st, UdajeNastaveni { tematicke: None, ..udaje(sluzieb) })
                    .kresli(&v, 1.0);
                merat_kontrast(false);
                let pred = bez.merania.take().unwrap_or_default();
                let odhlasit = texty::text(j, "s3.nastavenia.odhlasit");
                let predtym = pred.iter().any(|x| x.co == odhlasit);
                if j == Jazyk::Sk {
                    println!(
                        "H206 nastavenia {} služieb {sluzieb}: bez posúvania pred {predtym}, teraz {}",
                        vp.text(),
                        t.iter().any(|x| x.co == odhlasit)
                    );
                }
                // popis tematických zoznamov len keď sa zmestí (najväčšie písmo so službami bez neho)
                let kluce: &[&str] = if vp == VelkostPisma::Najvacsie {
                    &["s3.tematicke.nadpis", "s3.nastavenia.odhlasit"]
                } else {
                    &["s3.tematicke.nadpis", "s3.tematicke.popis", "s3.nastavenia.odhlasit"]
                };
                for kl in kluce {
                    let s = texty::text(j, kl);
                    let celé = t.iter().any(|x| x.co == s);
                    if !celé && predtym {
                        chyby.push(format!(
                            "{} služieb {sluzieb} {j:?}: „{s}“ nie je celý na obrazovke",
                            vp.text()
                        ));
                    }
                }
            }
        }
        // panel otvorený: zameraný posledný zoznam
        let mut n = NastaveniaS3::nove(st, udaje(1));
        for _ in 0..6 {
            kl(&mut n, Kluc::Dole);
        }
        assert_eq!(n.zameranie(), Some(RiadokNastaveni::Tematicke));
        kl(&mut n, Kluc::Ok);
        for _ in 0..11 {
            kl(&mut n, Kluc::Dole);
        }
        for j in Jazyk::VSETKY {
            let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
            merat_kontrast(true);
            let mut k = n.kresli(&v, 1.0);
            merat_kontrast(false);
            let vsetky: Vec<Meranie> = k.merania.take().unwrap_or_default();
            // panel vpravo: od ľavého okraja nadpisu zameraného (posledného) zoznamu – je len v paneli
            let x0 = vsetky.iter().find(|x| x.co == "Jeseň").map_or(1920.0, |x| x.x) - 0.5;
            let t: Vec<&Meranie> =
                vsetky.iter().filter(|x| !x.ikona && x.x >= x0 && !x.co.trim().is_empty()).collect();
            let co = format!("{} {j:?} panel", vp.text());
            assert!(
                t.iter().any(|x| x.co == "Jeseň"),
                "{co}: posledný zoznam viditeľný: {:?}",
                t.iter().map(|x| x.co.as_str()).collect::<Vec<_>>()
            );
            for x in &t {
                assert!(
                    x.y >= st.okraj_y() - 0.5
                        && x.y + x.h <= 1080.0 - st.okraj_y() + 0.5
                        && x.x + x.w <= 1920.0,
                    "{co}: „{}“ mimo",
                    x.co
                );
            }
            for (i, a) in t.iter().enumerate() {
                for b in &t[i + 1..] {
                    let d = 0.5;
                    assert!(
                        !(a.x + d < b.x + b.w
                            && a.x + a.w > b.x + d
                            && a.y + d < b.y + b.h
                            && a.y + a.h > b.y + d),
                        "{co}: „{}“ cez „{}“",
                        a.co,
                        b.co
                    );
                }
            }
            for x in &t {
                if let Some(min) = pozadovany_kontrast(&NOC, x, true)
                    && x.najmensi + 1e-6 < min
                {
                    chyby.push(format!("{co}: „{}“ {:.2} : 1, treba {min}", x.co, x.najmensi));
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// **H359 (vlastník 22. 12. 2026):** stále zoznamy (posledné nadpisy) ostanú v menu pri každej veľkosti písma –
/// keď sa blok nezmestí, ubúdajú najprv sezónne; položka `Tematicky(i)` má index nadpisu, nie poradie v menu.
#[test]
fn h359_stale_ostanu_v_menu() {
    let mut n: Vec<String> = nadpisy(5);
    n.extend(["ZLATÝ FOND CZ/SK".to_string(), "ROZPRÁVKY".to_string()]);
    for vp in VelkostPisma::VSETKY {
        let st = stupnica(vp);
        for rozbalene in [true, false] {
            let co = format!("{} názvy {rozbalene}", vp.text());
            let m = menu_s3_so_stalymi(st, P::Tematicky(6), rozbalene, &n, 2);
            let t: Vec<u8> = (0..m.pocet())
                .filter_map(|i| match m.id(i) {
                    Some(P::Tematicky(k)) => Some(k),
                    _ => None,
                })
                .collect();
            println!("H359 {co}: v menu {t:?}");
            assert!(!t.is_empty() && t.len() <= 5, "{co}: strop menu");
            if t.len() >= 2 {
                assert!(t.ends_with(&[5, 6]), "{co}: oba stále zoznamy na konci bloku");
                assert!(t[..t.len() - 2].iter().all(|&k| k < 5), "{co}: pred nimi sezónne");
                assert_eq!(m.aktivna(), P::Tematicky(6), "{co}: aktívny stály zoznam");
            } else {
                // [F] H206: pri najväčšom písme sa nad Nastavenia zmestí len jeden zoznam – ostane stály
                assert_eq!(t, [5], "{co}: jediné miesto má stály zoznam");
            }
            if !matches!(vp, VelkostPisma::Najvacsie) {
                assert_eq!(t, [0, 1, 2, 5, 6], "{co}: 3 sezónne + 2 stále");
            }
        }
    }
    // bez stálych ako doteraz
    let st = stupnica(VelkostPisma::Bezne);
    let m = menu_s3_so_stalymi(st, P::Filmy, true, &nadpisy(5), 0);
    let s = menu_s3_s_tematickymi(st, P::Filmy, true, &nadpisy(5));
    assert_eq!(m.pocet(), s.pocet());
}

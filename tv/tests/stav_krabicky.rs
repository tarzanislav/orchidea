//! **H242 – Stav krabičky a oznam S2:** model (riadky, zatvorenie, rovnaké údaje = bez prekreslenia), kreslenie pri
//! režimoch 1280 × 720, 1920 × 1080, 3840 × 2160, každej veľkosti písma a televízore malom aj veľkom: rozmer obrazu,
//! text v bezpečnej ploche a nie menší ako popis hustej stupnice, text (okrem nadpisu) v paneli, bez prekrytia
//! textov, kontrast; graf (prázdny, jeden bod, plný 24 h, hodnoty mimo rozsahu, medzery).

use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::navigacia::Obdlznik;
use orchidea_tv::oznam::{DruhOznamu, Oznam};
use orchidea_tv::stav_krabicky::{
    Aktualizacia, CestaZvuku, DruhUloziska, InstalaciaStavu, NAJKRATSI_USEK_MIN, NAJVIAC_VZORIEK, ObrazStavu,
    OdozvaStavu, SietStavu, StavKrabicky, UdajeStavu, Ulozisko, bajty, body_grafu, rozsah_teploty, trvanie,
};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Kreslic, Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

const PLNE: bool = cfg!(target_arch = "x86_64");

/// Plné údaje: 24 h vzoriek s medzerou a hodnotami mimo rozsahu snímača.
fn udaje_plne() -> UdajeStavu {
    let teploty: Vec<Option<f32>> = (0..NAJVIAC_VZORIEK + 30)
        .map(|i| match i {
            100..=104 => None,
            200 => Some(500.0),
            201 => Some(f32::NAN),
            _ => Some(45.0 + 8.0 * ((i as f32) / 90.0).sin()),
        })
        .collect();
    let vytazenia = (0..NAJVIAC_VZORIEK).map(|i| Some(((i % 97) as f32) / 96.0)).collect();
    UdajeStavu {
        krabicka: "02 X96 Max Plus".into(),
        doska: "Amlogic S905X3 · 4 jadrá".into(),
        verzia: "12. 12. 2026 11:07 · abcdef1".into(),
        od_startu_s: Some(2 * 86_400 + 3 * 3600 + 60),
        teplota_c: Some(52.4),
        ciel_c: Some(55.0),
        vytazenie: Some(0.234),
        takt_mhz: Some(1200),
        ram: Some((1_234_000_000, 3_800_000_000)),
        uloziska: vec![
            Ulozisko { druh: DruhUloziska::Karta, volne: 12_300_000_000, celkom: 29_700_000_000 },
            Ulozisko { druh: DruhUloziska::Usb, volne: 1_863_000_000_000, celkom: 2_000_000_000_000 },
        ],
        siet: Some(SietStavu {
            wifi: false,
            rychlost_mbs: Some(1000),
            pripojene: true,
            adresa: Some("192.168.100.200".into()),
        }),
        obraz: Some(ObrazStavu { sirka: 3840, vyska: 2160, mhz: 59_940, palcov: Some(55) }),
        zvuk: Some(CestaZvuku::Automaticky),
        aktualizacia: Aktualizacia::NaSkuske("abcdef1".into()),
        instalacia: None,
        teploty,
        vytazenia,
    }
}

#[test]
fn model_riadky_zatvorenie_a_zmena_udajov() {
    let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
    let mut s = StavKrabicky::nova(st, UdajeStavu::default());
    // bez údajov žiadne štatistiky; H410: posledná aktualizácia (riadok je vždy) hore v paneli Aktualizácie
    let r = s.riadky(Jazyk::Sk);
    assert!(r.is_empty(), "{r:?}");
    let a = s.riadky_aktualizacii(Jazyk::Sk);
    assert_eq!(a.len(), 1, "{a:?}");
    assert_eq!(a[0].0, "stav.aktualizacia");
    assert!(s.nastav_udaje(udaje_plne()));
    assert!(!s.nastav_udaje(udaje_plne()), "rovnaké údaje – bez prekreslenia");
    let r = s.riadky(Jazyk::Sk);
    let hodnota = |k: &str| r.iter().find(|(x, _)| *x == k).map(|(_, h)| h.clone()).unwrap_or_default();
    assert_eq!(hodnota("stav.krabicka"), "02 X96 Max Plus");
    assert_eq!(hodnota("stav.teplota"), "52\u{a0}°C · cieľ 55\u{a0}°C");
    assert_eq!(hodnota("stav.procesor"), "23\u{a0}% · 1\u{a0}200\u{a0}MHz");
    assert_eq!(hodnota("stav.pamat"), "1,2\u{a0}GB z 3,8\u{a0}GB");
    assert_eq!(hodnota("stav.karta"), "voľné 12,3\u{a0}GB z 29,7\u{a0}GB");
    assert_eq!(hodnota("stav.usb"), "voľné 1\u{a0}863\u{a0}GB z 2\u{a0}000\u{a0}GB");
    assert_eq!(hodnota("stav.od_startu"), "2\u{a0}d 3\u{a0}h");
    assert_eq!(hodnota("stav.siet"), "kábel · 1\u{a0}000\u{a0}Mb/s · pripojené · 192.168.100.200");
    assert_eq!(hodnota("stav.obraz"), "3840\u{a0}×\u{a0}2160 · 59,94\u{a0}Hz · TV 55 palcov");
    // H410: verzia a aktualizácia v paneli Aktualizácie, nie v štatistikách (bez duplicity)
    assert_eq!(hodnota("stav.aktualizacia"), "");
    assert_eq!(hodnota("stav.verzia"), "");
    let a = s.riadky_aktualizacii(Jazyk::Sk);
    assert_eq!(a[0], ("stav.verzia", "12. 12. 2026 11:07 · abcdef1".to_string()));
    assert_eq!(
        a[1],
        (
            "stav.aktualizacia",
            "abcdef1 – overuje sa sama na pozadí, krabičku normálne používajte".to_string()
        )
    );
    // nepripojená sieť bez adresy; teplota mimo rozsahu snímača sa vynechá
    let mut u = udaje_plne();
    u.siet =
        Some(SietStavu { wifi: true, rychlost_mbs: Some(72), pripojene: false, adresa: Some("x".into()) });
    u.teplota_c = Some(400.0);
    u.obraz = Some(ObrazStavu { sirka: 1920, vyska: 1080, mhz: 60_000, palcov: None });
    s.nastav_udaje(u);
    let r = s.riadky(Jazyk::En);
    assert!(r.iter().all(|(k, _)| *k != "stav.teplota"));
    let siet = &r.iter().find(|(k, _)| *k == "stav.siet").unwrap().1;
    assert_eq!(siet, "Wi-Fi · not connected");
    let obraz = &r.iter().find(|(k, _)| *k == "stav.obraz").unwrap().1;
    assert_eq!(obraz, "1920\u{a0}×\u{a0}1080 · 60\u{a0}Hz");
    // Späť, Domov zavrú (H453: OK = Skontrolovať teraz – tests/domov_h453.rs); šípky nič
    for k in [Kluc::Spat, Kluc::Domov] {
        assert_eq!(s.kluc(k), OdozvaStavu::Zavriet);
    }
    for k in [Kluc::Hore, Kluc::Dole, Kluc::Vpravo] {
        assert_eq!(s.kluc(k), OdozvaStavu::Nic);
    }
    // Novinky (C): ◀ na „Čo je nové“ a ▶ späť na „Skontrolovať teraz“ (napoveda_c1 – c6_novinky_v_stave_krabicky)
    assert_eq!(
        (s.kluc(Kluc::Vlavo), s.kluc(Kluc::Vpravo)),
        (OdozvaStavu::Prekreslit, OdozvaStavu::Prekreslit)
    );
    assert_eq!(trvanie(59), "0\u{a0}min");
    assert_eq!(trvanie(3 * 3600 + 12 * 60), "3\u{a0}h 12\u{a0}min");
    assert_eq!(bajty(512_000_000, Jazyk::En), "512\u{a0}MB");
}

#[test]
fn graf_prazdny_jeden_bod_plny_a_mimo_rozsahu() {
    let o = Obdlznik::novy(100.0, 200.0, 800.0, 300.0);
    // prázdny
    assert!(body_grafu(&[], (30.0, 60.0), o).is_empty());
    assert!(body_grafu(&[None, None], (30.0, 60.0), o).is_empty());
    // jeden bod – pri pravom okraji („teraz“), v strede výšky
    let u = body_grafu(&[Some(45.0)], (30.0, 60.0), o);
    assert_eq!(u.len(), 1);
    assert_eq!(u[0].len(), 1);
    let (x, y) = u[0][0];
    assert!((x - 900.0).abs() < 0.01 && (y - 350.0).abs() < 0.01, "{x} {y}");
    // krátky beh (10 min) začína vpravo – úsek je najmenej 60 min
    let u = body_grafu(&[Some(40.0); 10], (30.0, 60.0), o);
    let x0 = u[0][0].0;
    assert!(x0 > 100.0 + 800.0 * (NAJKRATSI_USEK_MIN - 12) as f32 / NAJKRATSI_USEK_MIN as f32, "{x0}");
    // plný (24 h aj viac) – najviac w/2 bodov, celá šírka, všetko v obdĺžniku
    let plne: Vec<Option<f32>> = (0..NAJVIAC_VZORIEK + 500).map(|i| Some(30.0 + (i % 31) as f32)).collect();
    let u = body_grafu(&plne, (30.0, 60.0), o);
    assert_eq!(u.len(), 1);
    assert!(u[0].len() <= 400 && u[0].len() >= 300, "{}", u[0].len());
    assert!((u[0][0].0 - 100.0).abs() < 0.01 && (u[0].last().unwrap().0 - 900.0).abs() < 0.01);
    // mimo rozsahu osi – prilepené na okraj; NaN a None = medzera (dva úseky)
    let mut v = vec![Some(1000.0); 30];
    v.extend(vec![None; 10]);
    v.push(Some(f32::NAN));
    v.extend(vec![Some(-1000.0); 30]);
    let u = body_grafu(&v, (30.0, 60.0), o);
    assert_eq!(u.len(), 2, "{u:?}");
    for (x, y) in u.iter().flatten() {
        assert!(*x >= 100.0 && *x <= 900.0 && *y >= 200.0 && *y <= 500.0, "{x} {y}");
    }
    assert!(u[0].iter().all(|(_, y)| (*y - 200.0).abs() < 0.01));
    assert!(u[1].iter().all(|(_, y)| (*y - 500.0).abs() < 0.01));
    // rozsah osi: násobky 5, najmenej 10 °C, aj cieľ; bez údajov rozumný rozsah
    assert_eq!(rozsah_teploty(&[Some(51.0), Some(53.0)], Some(55.0)), (50.0, 60.0));
    assert_eq!(rozsah_teploty(&[Some(41.0), Some(68.0), Some(900.0), None], None), (40.0, 70.0));
    assert_eq!(rozsah_teploty(&[], None), (30.0, 60.0));
}

fn texty_v_ploche(
    n: &str,
    k: &mut Kreslic,
    m: f32,
    popis: f32,
    panely: &[Obdlznik],
    nadpis: &str,
    chyby: &mut Vec<String>,
) {
    assert_eq!((k.p.sirka, k.p.vyska), ((1920.0 * m).round() as usize, (1080.0 * m).round() as usize), "{n}");
    let merania: Vec<Meranie> = k.merania.take().unwrap_or_default();
    let texty: Vec<&Meranie> = merania.iter().filter(|x| !x.ikona && !x.co.trim().is_empty()).collect();
    if texty.len() < 3 {
        chyby.push(format!("{n}: len {} textov", texty.len()));
    }
    for x in &texty {
        let v_ploche = x.x >= TV_OKRAJ_BEZ_OREZANIA_X - 0.5
            && x.x + x.w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X + 0.5
            && x.y >= TV_OKRAJ_BEZ_OREZANIA_Y - 0.5
            && x.y + x.h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y + 0.5;
        if !v_ploche {
            chyby.push(format!("{n}: „{}“ mimo bezpečnej plochy {:?}", x.co, (x.x, x.y, x.w, x.h)));
        }
        if x.velkost + 1e-3 < popis {
            chyby.push(format!("{n}: „{}“ menší ako popis", x.co));
        }
        if x.co != nadpis
            && !panely.iter().any(|p| {
                x.x >= p.x - 0.5
                    && x.x + x.w <= p.x + p.w + 0.5
                    && x.y >= p.y - 0.5
                    && x.y + x.h <= p.y + p.h + 0.5
            })
        {
            chyby.push(format!("{n}: „{}“ presahuje panel {:?}", x.co, (x.x, x.y, x.w, x.h)));
        }
        if let Some(min) = pozadovany_kontrast(&NOC, x, true)
            && x.najmensi + 1e-6 < min
        {
            chyby.push(format!("{n}: „{}“ {:.2} : 1, treba {min}", x.co, x.najmensi));
        }
    }
    for (i, a) in texty.iter().enumerate() {
        for b in &texty[i + 1..] {
            if a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y {
                chyby.push(format!("{n}: „{}“ sa prekrýva s „{}“", a.co, b.co));
            }
        }
    }
}

#[test]
fn kreslenie_pri_kazdej_velkosti_pisma_a_rezime() {
    let rezimy: Vec<(&str, f32)> = if PLNE {
        vec![("1280×720", 2.0 / 3.0), ("1920×1080", 1.0), ("3840×2160", 2.0)]
    } else {
        vec![("1920×1080", 1.0)]
    };
    let televizory: &[(u8, u8)] = if PLNE { &[(70, 39), (95, 54), (143, 80)] } else { &[(95, 54)] };
    let mut chyby = Vec::new();
    let mut s_dvoma = 0;
    for &(sw, sh) in televizory {
        for vp in VelkostPisma::VSETKY {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            // H453: aj s výsledkom ručnej kontroly aktualizácie (najdlhšia veta) pod tlačidlom Skontrolovať teraz
            // H470: aj s tlačidlom Nainštalovať teraz (Stiahnuť a nainštalovať je dlhší popis) a otázkou pred inštaláciou
            let s_instalaciou = |i| UdajeStavu { instalacia: Some(i), ..udaje_plne() };
            for (druh, u) in [
                ("plné", udaje_plne()),
                ("prázdne", UdajeStavu::default()),
                ("kontrola", udaje_plne()),
                ("inštalácia", s_instalaciou(InstalaciaStavu::Nainstalovat)),
                ("stiahnuť", s_instalaciou(InstalaciaStavu::Stiahnut)),
            ] {
                let mut s = StavKrabicky::nova(st, u);
                if druh == "kontrola" || druh == "stiahnuť" {
                    s.kluc(Kluc::Vpravo);
                    s.kluc(Kluc::Ok);
                    s.nastav_vysledok_kontroly("stiahnuta");
                }
                let popis = s.stupnica().popis.velkost;
                for (rezim, m) in &rezimy {
                    let jazyky: &[Jazyk] = if *m == 1.0 { &Jazyk::VSETKY } else { &[Jazyk::Sk] };
                    for &j in jazyky {
                        let n = format!("{sw}×{sh} {} {druh} {rezim} {}", vp.text(), j.kod());
                        let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                        merat_kontrast(true);
                        let mut k = s.kresli(&v, *m);
                        merat_kontrast(false);
                        let panely = s.panely(j);
                        if s.grafy(j).1 {
                            s_dvoma += 1;
                        }
                        if druh == "plné" && !s.grafy(j).0 {
                            chyby.push(format!("{n}: graf teploty sa nezmestil"));
                        }
                        let nadpis = orchidea_tv::texty::text(j, "stav.nadpis");
                        texty_v_ploche(&n, &mut k, *m, popis, &panely, nadpis, &mut chyby);
                    }
                }
            }
        }
    }
    assert!(s_dvoma > 0, "graf vyťaženia sa nezmestil nikdy");
    chyby.sort();
    chyby.dedup();
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

#[test]
fn oznam_s2_pri_kazdej_velkosti_pisma() {
    let mut chyby = Vec::new();
    // H410: aj oznamy dlaždíc LÝRA, Všetky, Pridať modul
    for (vp, druh) in VelkostPisma::VSETKY.iter().flat_map(|v| DruhOznamu::VSETKY.map(|d| (*v, d))) {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        let mut o = Oznam::novy(st, druh);
        for j in Jazyk::VSETKY {
            let n = format!("oznam {druh:?} {} {}", vp.text(), j.kod());
            let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
            merat_kontrast(true);
            let mut k = o.kresli(&v, 1.0);
            merat_kontrast(false);
            let cela = [Obdlznik::novy(0.0, 0.0, 1920.0, 1080.0)];
            texty_v_ploche(&n, &mut k, 1.0, st.popis.velkost, &cela, "", &mut chyby);
        }
        assert!(o.kluc(Kluc::Ok) && o.kluc(Kluc::Spat) && o.kluc(Kluc::Domov) && !o.kluc(Kluc::Dole));
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

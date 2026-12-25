//! Skúšky relácie S3: knižnica a hľadanie – písanie čaká na pauzu (R440, H209 Enter hneď, **H458** klávesnica na
//! obrazovke a pohyb po nej).

use super::*;

#[test]
fn relacia_kniznica_a_hladanie() {
    use orchidea_tv::Kluc;
    use orchidea_tv::s3::{UdalostDetailuS3, UdalostDomovaS3, UdalostKniznice, Zalozka};
    let st = stupnica();
    let (mut r, _) = RelaciaS3::nova(st, 1.0);
    let domov = lyra_s3::typy::rozober_domov(
        br#"{"blocks":[{"id":"b1","type":"row","layout":"poster","item_ids":["m1"]}],
            "items":{"m1":{"id":"m1","kind":"movie","title":"A","images":{"poster":"/i/1"}}}}"#,
    )
    .unwrap();
    r.sprava(SpravaS3::Domov(UdalostDomovaS3::Udaje(Box::new(domov))));
    // ◀ na domove → bočný panel (H190: Ponuka na karte = Obľúbené); ▼ na Filmy, OK → knižnica Filmy a hneď žiadosť o prvú stranu
    let v = r.kluc(Kluc::Vlavo);
    assert_eq!(v.krok, KrokS3::Kresli);
    assert!(r.menu.v_menu() && v.prikazy.is_empty());
    // H57: pohyb v menu = len pás menu
    assert_eq!(r.kluc(Kluc::Dole).krok, KrokS3::KresliMenu);
    let v = r.kluc(Kluc::Ok);
    assert!(!r.menu.v_menu());
    assert_eq!(v.krok, KrokS3::Kresli);
    // (H42: plagáty domova, ktoré ešte neprišli, sa zrušia – prázdny zoznam; H95: najprv žánre pre filtre)
    let f = match v.prikazy.as_slice() {
        [PrikazS3::Zanre, PrikazS3::Polozky(f), PrikazS3::Obrazky { ziadosti, .. }]
            if ziadosti.is_empty() =>
        {
            f.clone()
        }
        x => panic!("{x:?}"),
    };
    assert_eq!(f.druh.as_deref(), Some("movie"));
    assert!(!r.pise_text() && r.najblizsi_termin().is_none());
    // strana prišla → plagáty
    let strana = lyra_s3::typy::rozober_stranu(
        br#"{"items":[{"id":"k1","kind":"movie","title":"K","images":{"poster":"/i/k1"}}],"next_cursor":null}"#,
    )
    .unwrap();
    let v = r.sprava(SpravaS3::Kniznica(UdalostKniznice::Strana(f, Box::new(strana))));
    assert!(
        v.prikazy.iter().any(
            |p| matches!(p, PrikazS3::Obrazky { ziadosti, .. } if ziadosti.iter().any(|z| z.id == "k1"))
        ),
        "{:?}",
        v.prikazy
    );
    // OK na karte → detail nad knižnicou; Späť → knižnica; Späť → domov servera (relácia ostáva)
    // zameranie začína na záložkách – dole do mriežky
    r.kluc(Kluc::Dole);
    // H117: detail hneď zo súhrnu karty knižnice, server ho doplní
    let v = r.kluc(Kluc::Ok);
    assert!(v.prikazy.contains(&PrikazS3::Polozka("k1".into())), "{:?}", v.prikazy);
    assert!(matches!(r.obrazovka, ObrazovkaS3::Detail(_)));
    let d = lyra_s3::typy::rozober_detail(br#"{"id":"k1","kind":"movie","title":"K"}"#).unwrap();
    assert_eq!(r.sprava(SpravaS3::Detail(UdalostDetailuS3::Udaje(Box::new(d)))).krok, KrokS3::Kresli);
    assert!(matches!(r.obrazovka, ObrazovkaS3::Detail(_)) && r.spat.len() == 2);
    // (H42: knižnica znova vypýta plagát, ktorý ešte nemá – zoznam pre službu plagátov)
    let v = r.kluc(Kluc::Spat);
    assert_eq!(v.krok, KrokS3::Kresli);
    assert!(v.prikazy.iter().all(|p| matches!(p, PrikazS3::Obrazky { .. })), "{:?}", v.prikazy);
    assert!(matches!(r.obrazovka, ObrazovkaS3::Kniznica(_)));
    // 13. 12.: Späť z mriežky ide do ľavého menu na časť knižnice, Späť v menu na Domov S3
    for _ in 0..3 {
        if matches!(r.obrazovka, ObrazovkaS3::Domov(_)) {
            break;
        }
        // H57-3: na záložky len oblasť, zatvorenie knižnice celé
        assert!(matches!(r.kluc(Kluc::Spat).krok, KrokS3::Kresli | KrokS3::KresliOblast { .. }));
    }
    assert!(matches!(r.obrazovka, ObrazovkaS3::Domov(_)) && r.spat.is_empty());
    // hľadanie: písanie čaká na pauzu 0,6 s, potom jedna žiadosť s posledným textom
    r.otvor(
        ObrazovkaS3::Kniznica(Box::new(orchidea_tv::s3::KniznicaS3::nova(st, Zalozka::Hladat))),
        &mut VysledokS3::nic(),
    );
    assert!(r.pise_text());
    r.ziadosti(&mut VysledokS3::nic(), false);
    for c in ['m', 'a', 't'] {
        let v = r.kluc(Kluc::Znak(c));
        assert!(!v.prikazy.iter().any(|p| matches!(p, PrikazS3::Polozky(_))), "{:?}", v.prikazy);
    }
    let t = r.najblizsi_termin().expect("čakajúce hľadanie");
    assert!(r.termin(t - Duration::from_millis(1)).prikazy.is_empty());
    let v = r.termin(t);
    match v.prikazy.as_slice() {
        [PrikazS3::Polozky(f)] => assert_eq!(f.hladaj.as_deref(), Some("mat")),
        x => panic!("{x:?}"),
    }
    assert!(r.najblizsi_termin().is_none());
    // Domov zavrie celú reláciu
    let v = r.kluc(Kluc::Domov);
    assert_eq!(v.krok, KrokS3::Zavriet);
    assert!(r.spat.is_empty() && !r.kresli_sa());
}

/// **H209 d10:** Hľadať – Enter (OK na poli) po písaní z USB klávesnice pošle čakajúcu žiadosť hneď, nie až po
/// pauze písania.
#[test]
fn h209_hladat_enter_posle_hned() {
    use orchidea_tv::Kluc;
    use orchidea_tv::s3::Zalozka;
    let (mut r, _) = RelaciaS3::nova(stupnica(), 1.0);
    r.otvor(
        ObrazovkaS3::Kniznica(Box::new(orchidea_tv::s3::KniznicaS3::nova(stupnica(), Zalozka::Hladat))),
        &mut VysledokS3::nic(),
    );
    for c in ['m', 'a', 't'] {
        let v = r.kluc(Kluc::Znak(c));
        assert!(!v.prikazy.iter().any(|p| matches!(p, PrikazS3::Polozky(_))));
    }
    assert!(r.najblizsi_termin().is_some(), "čaká na pauzu");
    let v = r.kluc(Kluc::Ok);
    let f = v.prikazy.iter().find_map(|p| match p {
        PrikazS3::Polozky(f) => Some(f.hladaj.clone()),
        _ => None,
    });
    assert_eq!(f, Some(Some("mat".to_string())), "{:?}", v.prikazy);
    assert!(r.najblizsi_termin().is_none());
}

/// **H458 (vlastník 25. 12. na 02: „v hľadaní, keď klikám na písmenká, niečo strašne zdržiava písanie“):**
/// písmeno z klávesnice na obrazovke (OK na klávese) aj pohyb po nej – žiadne hľadanie na server hneď ani celé
/// kreslenie (len časti: pole, kláves); hľadanie s posledným textom až po pauze, pohyb po klávesnici ju odloží.
#[test]
fn h458_klavesnica_na_obrazovke_caka_na_pauzu() {
    use orchidea_tv::Kluc;
    use orchidea_tv::s3::Zalozka;
    let (mut r, _) = RelaciaS3::nova(stupnica(), 1.0);
    r.otvor(
        ObrazovkaS3::Kniznica(Box::new(orchidea_tv::s3::KniznicaS3::nova(stupnica(), Zalozka::Hladat))),
        &mut VysledokS3::nic(),
    );
    r.ziadosti(&mut VysledokS3::nic(), false);
    let hladanie = |v: &VysledokS3| v.prikazy.iter().any(|p| matches!(p, PrikazS3::Polozky(_)));
    // OK na poli – klávesnica (zameraný „q“)
    r.kluc(Kluc::Ok);
    assert!(matches!(&r.obrazovka, ObrazovkaS3::Kniznica(k) if k.klavesnica_vidno()));
    let v = r.kluc(Kluc::Ok);
    assert!(!hladanie(&v), "písmeno – hľadanie nejde hneď: {:?}", v.prikazy);
    assert!(matches!(v.krok, KrokS3::KresliOblast { .. }), "písmeno – len časti: {:?}", v.krok);
    let t1 = r.najblizsi_termin().expect("čaká na pauzu");
    std::thread::sleep(Duration::from_millis(2));
    let v = r.kluc(Kluc::Vpravo);
    assert!(!hladanie(&v) && matches!(v.krok, KrokS3::KresliOblast { .. }), "pohyb: {:?}", v.krok);
    let t2 = r.najblizsi_termin().expect("stále čaká");
    assert!(t2 > t1, "pohyb po klávesnici pauzu odloží");
    assert!(r.termin(t1).prikazy.is_empty(), "pôvodný termín už neplatí");
    let v = r.kluc(Kluc::Ok);
    assert!(!hladanie(&v) && matches!(v.krok, KrokS3::KresliOblast { .. }), "{:?}", v.krok);
    let t = r.najblizsi_termin().expect("čaká na pauzu");
    assert!(t <= Instant::now() + PAUZA_HLADANIA);
    match r.termin(t).prikazy.as_slice() {
        [PrikazS3::Polozky(f)] => assert_eq!(f.hladaj.as_deref(), Some("qw")),
        x => panic!("{x:?}"),
    }
    assert!(r.najblizsi_termin().is_none(), "po hľadaní žiadny termín (chladný systém)");
    // pohyb bez čakajúceho hľadania termín nevytvorí
    r.kluc(Kluc::Vlavo);
    assert!(r.najblizsi_termin().is_none());
}

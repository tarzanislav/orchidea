//! **H440:** skúšky relácie S3 otvorenej plagátom Domova TV s prehrávaním hneď (`s3/domov_tv.rs`).

use super::*;

/// **H440:** plagát Kinovne na Domove TV, OK či ▶ – detail z pamäte a hneď plán prehrávania: film od uloženej
/// polohy (Pokračovať) či od začiatku (Novo pridané), seriál cez výber dielu; okno prípravy; film prehrá hostiteľ
/// (detail na obrazovke); po filme detail, Späť → Domov TV. Bez detailu v pamäti (čaká na server) a počas
/// rozpísaného plánu ostane len detail (žiadny plán navyše).
#[test]
fn h440_prehraj_z_domova_tv() {
    use orchidea_tv::Kluc;
    let d = lyra_s3::typy::rozober_domov(domov_vlastnika("x", "Prvý film").as_bytes()).unwrap();
    let nova = || {
        let u = UlozenyDomov { domov: d.clone(), obsah: 0, od: Instant::now(), zdroj: ZdrojDomova::Karta };
        RelaciaS3::nova_z_pamate(stupnica(), 1.0, Some(u), None).0
    };
    for od_zaciatku in [false, true] {
        let mut r = nova();
        let v = r.prehraj_z_domova_tv("m3".into(), od_zaciatku, d.polozky.get("m3").cloned());
        assert_eq!(v.krok, KrokS3::Kresli);
        assert!(v.prikazy.contains(&PrikazS3::Plan { polozka: "m3".into(), od_zaciatku }), "{:?}", v.prikazy);
        assert!(matches!(&r.obrazovka, ObrazovkaS3::Detail(dt) if dt.id() == "m3"));
        assert_eq!(r.film.as_deref(), Some("m3"));
        // druhé stlačenie počas plánu – nič navyše
        let mut v = VysledokS3::nic();
        r.akcia(orchidea_tv::s3::AkciaS3::Prehraj { id: "m3".into(), od_zaciatku }, &mut v);
        assert!(!v.prikazy.iter().any(|p| matches!(p, PrikazS3::Plan { .. })), "{:?}", v.prikazy);
        // film príde – hostiteľ ho prehrá (detail je na obrazovke); po filme detail, Späť → Domov TV
        let u = lyra_prud::UlohaS3 {
            adresa: "http://s/api/v1/stream/x?sig=abc".into(),
            hls: false,
            dlzka_ms: Some(3000),
            pokracovat_ms: None,
            posun_prudu_ms: None,
            useky: Vec::new(),
            dalsi_diel: false,
            popis: Default::default(),
            velkost_titulkov: 1,
            inteligentne_titulky: true,
            dalsi_automaticky: true,
            pozeras_este: false,
            predosly_diel: false,
            adresa_suboru: None,
            bez_servera: false,
            vyber: lyra_prud::VyberBezServera::default(),
        };
        assert_eq!(r.sprava(SpravaS3::Film(u.clone())).krok, KrokS3::Prehraj(Box::new(u)));
        let _ = r.po_filme();
        assert!(matches!(&r.obrazovka, ObrazovkaS3::Detail(dt) if dt.id() == "m3"));
        assert_eq!(r.kluc(Kluc::Spat).krok, KrokS3::Zavriet);
    }
    // seriál (Novo pridané) – diel vyberie vlákno
    let mut r = nova();
    let serial =
        lyra_s3::typy::rozober_detail(br#"{"id":"s9","kind":"series","title":"Serial"}"#).unwrap().suhrn;
    let v = r.prehraj_z_domova_tv("s9".into(), true, Some(serial));
    assert!(v.prikazy.contains(&PrikazS3::PlanSerialu { serial: "s9".into() }), "{:?}", v.prikazy);
    // detail v pamäti nie je – len detail (čaká na server), žiadny plán
    let mut r = nova();
    let v = r.prehraj_z_domova_tv("neznamy".into(), false, None);
    assert!(!v.prikazy.iter().any(|p| matches!(p, PrikazS3::Plan { .. } | PrikazS3::PlanSerialu { .. })));
    assert!(r.film.is_none());
}

/// **H498 (vlastník 31. 12. 12:07 – „okamžite mi skočilo na ten film, čo som spustil z hlavného Domova“):** po filme
/// sa údaje titulu pýtajú znova; keď človek medzitým odišiel (Domov TV → Kinovna, alebo Späť do knižnice), odpoveď
/// detail **neotvorí**. Otvorí sa len titul, na ktorý dal človek OK – a nie skoršia odpoveď iného titulu.
#[test]
fn h498_detail_po_filme_sa_sam_neotvori() {
    use orchidea_tv::Kluc;
    use orchidea_tv::s3::UdalostDetailuS3 as U;
    let d = lyra_s3::typy::rozober_domov(domov_vlastnika("x", "Prvý film").as_bytes()).unwrap();
    let nova = |odlozeny| {
        let u = UlozenyDomov { domov: d.clone(), obsah: 0, od: Instant::now(), zdroj: ZdrojDomova::Karta };
        RelaciaS3::nova_z_pamate(stupnica(), 1.0, Some(u), odlozeny).0
    };
    let udaje = |id: &str| {
        let t = format!(r#"{{"id":"{id}","kind":"movie","title":"A","runtime_minutes":95}}"#);
        SpravaS3::Detail(U::Udaje(Box::new(lyra_s3::typy::rozober_detail(t.as_bytes()).unwrap())))
    };
    // film z Domova TV, po ňom Späť → Domov TV; údaje filmu sú ešte na ceste
    let mut r = nova(None);
    r.prehraj_z_domova_tv("m3".into(), false, d.polozky.get("m3").cloned());
    assert!(r.po_filme().prikazy.contains(&PrikazS3::Polozka("m3".into())));
    assert_eq!(r.kluc(Kluc::Spat).krok, KrokS3::Zavriet);
    // Kinovna znova: Domov v ľavom menu, doprava na plagáty – a odpoveď príde až teraz
    let mut r = nova(r.odloz());
    r.kluc(Kluc::Vpravo);
    let v = r.sprava(udaje("m3"));
    assert!(matches!(r.obrazovka, ObrazovkaS3::Domov(_)), "detail sa otvoril sám");
    assert!(v.krok == KrokS3::Nic && r.spat.is_empty());
    // OK na titul mimo pamäte – otvorí sa len on, stará odpoveď filmu nie
    crate::s3_detail::zamkni(&r.detail_hned.pamat).suhrny.zabudni();
    let mut v = VysledokS3::nic();
    r.akcia(orchidea_tv::s3::AkciaS3::Otvor("iny".into()), &mut v);
    r.sprava(udaje("m3"));
    assert!(matches!(r.obrazovka, ObrazovkaS3::Domov(_)));
    r.sprava(udaje("iny"));
    assert!(matches!(&r.obrazovka, ObrazovkaS3::Detail(x) if x.id() == "iny"));
    // odišiel hneď po filme do Kinovne bez zatvorenia – rovnako
    r.film = Some("iny".into());
    let _ = r.po_filme();
    r.kluc(Kluc::Spat);
    r.sprava(udaje("iny"));
    assert!(matches!(r.obrazovka, ObrazovkaS3::Domov(_)));
}

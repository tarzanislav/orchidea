//! Detail položky servera S3 – model aj nakreslený obraz: tlačidlá a ich akcie, sezóny a diely (hostiteľ dodáva
//! deti a obrázky na požiadanie), každý prvok dosiahnuteľný ovládačom a celý v bezpečnej ploche; text v bezpečnej
//! ploche, nie menší ako popis, bez prekrytia, kontrast; práve jeden rámik zamerania; prekreslí sa len zmenená
//! oblasť.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{
    AkciaS3, DetailS3, DruhZoznamu, OknoDetailu, Oznacenie, StopaTitulkov, UdalostDetailuS3, ZonaDetailu,
    ZoznamOkna,
};
use orchidea_tv::texty::Jazyk;
use orchidea_tv::{Kluc, Mys};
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
    x >= TV_OKRAJ_BEZ_OREZANIA_X - 0.5
        && x + w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X + 0.5
        && y >= TV_OKRAJ_BEZ_OREZANIA_Y - 0.5
        && y + h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y + 0.5
}

/// Tlačidlo hlavnej časti podľa poradia (film: Pokračovať, Od začiatku, Verzia, Pozreté, Obľúbené, Chcem vidieť,
/// Do zoznamu).
fn na_tlacidlo(d: &mut DetailS3, i: usize) {
    if d.zameranie().map(|z| z.0) != Some(ZonaDetailu::Tlacidla) {
        kluc(d, Kluc::Spat);
    }
    while d.zameranie().is_some_and(|z| z.1 > 0) {
        kluc(d, Kluc::Vlavo);
    }
    for _ in 0..i {
        kluc(d, Kluc::Vpravo);
    }
    assert_eq!(d.zameranie(), Some((ZonaDetailu::Tlacidla, i)));
}

#[test]
fn film_tlacidla_a_akcie() {
    let mut d = film(StupnicaTv::REFERENCNA);
    assert_eq!(d.zameranie(), Some((ZonaDetailu::Tlacidla, 0)));
    assert_eq!(kluc(&mut d, Kluc::Ok), AkciaS3::Prehraj { id: "m2".into(), od_zaciatku: false });
    assert!(matches!(kluc(&mut d, Kluc::Vpravo), AkciaS3::Prekresli(_)));
    assert_eq!(kluc(&mut d, Kluc::Ok), AkciaS3::Prehraj { id: "m2".into(), od_zaciatku: true });
    // okrúhle tlačidlá: stav sa ukáže hneď, hostiteľ dostane príkaz
    na_tlacidlo(&mut d, 4);
    assert_eq!(
        kluc(&mut d, Kluc::Ok),
        AkciaS3::Oznac { id: "m2".into(), co: Oznacenie::Oblubene, zapnut: true }
    );
    assert_eq!(
        kluc(&mut d, Kluc::Ok),
        AkciaS3::Oznac { id: "m2".into(), co: Oznacenie::Oblubene, zapnut: false }
    );
    na_tlacidlo(&mut d, 5);
    assert_eq!(
        kluc(&mut d, Kluc::Ok),
        AkciaS3::Oznac { id: "m2".into(), co: Oznacenie::ChcemVidiet, zapnut: true }
    );
    na_tlacidlo(&mut d, 6);
    assert_eq!(kluc(&mut d, Kluc::Ok), AkciaS3::DoZoznamu("m2".into()));
    // H207: okno Pridať do zoznamu – Späť ho zavrie
    assert_eq!(d.okno(), OknoDetailu::Zoznamy(0));
    kluc(&mut d, Kluc::Spat);
    assert_eq!(d.okno(), OknoDetailu::Ziadne);
    // výber verzie: okno, druhá verzia → Prehrať s verziou
    na_tlacidlo(&mut d, 2);
    kluc(&mut d, Kluc::Ok);
    assert_eq!(d.okno(), OknoDetailu::Verzia(0));
    kluc(&mut d, Kluc::Dole);
    kluc(&mut d, Kluc::Dole);
    kluc(&mut d, Kluc::Ok);
    assert_eq!(d.okno(), OknoDetailu::Ziadne);
    na_tlacidlo(&mut d, 0);
    assert_eq!(
        kluc(&mut d, Kluc::Ok),
        AkciaS3::PrehrajVolbu {
            id: "m2".into(),
            od_zaciatku: false,
            verzia: Some("v2".into()),
            zvuk: None,
            titulky: None
        }
    );
    // pozreté: zmizne Od začiatku, zameranie ostane na Pozreté
    na_tlacidlo(&mut d, 3);
    assert_eq!(
        kluc(&mut d, Kluc::Ok),
        AkciaS3::Oznac { id: "m2".into(), co: Oznacenie::Pozrete, zapnut: true }
    );
    assert_eq!(d.zameranie(), Some((ZonaDetailu::Tlacidla, 2)));
    assert_eq!(kluc(&mut d, Kluc::Spat), AkciaS3::Zavriet);
    assert!(d.potrebne_deti().is_empty());
    // chýbajúci súbor: bez Prehrať, okrúhle tlačidlá ostanú
    let mut f = ukazka::detail_filmu_s3();
    f.suhrn.dostupne = false;
    let mut d = DetailS3::novy(f, StupnicaTv::REFERENCNA);
    assert_eq!(
        kluc(&mut d, Kluc::Ok),
        AkciaS3::Oznac { id: "m2".into(), co: Oznacenie::Pozrete, zapnut: true }
    );
    assert_eq!(kluc(&mut d, Kluc::Spat), AkciaS3::Zavriet);
}

/// Tvorcovia, herci (fotky sa pýtajú raz), verzie a okno Stopy: Prehrať verziu so zvolenou zvukovou stopou
/// a titulkami.
/// Postreh vlastníka 6. 12. 16:30: v ponuke Verzia pri každej verzii aj zvukové stopy a titulky.
#[test]
fn okno_verzie_so_zvukom_a_titulkami() {
    let mut d = film(StupnicaTv::REFERENCNA);
    na_tlacidlo(&mut d, 2);
    kluc(&mut d, Kluc::Ok);
    assert_eq!(d.okno(), OknoDetailu::Verzia(0));
    merat_kontrast(true);
    let mut k = d.kresli(&Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }, 1.0);
    merat_kontrast(false);
    let texty: Vec<String> = k.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect();
    for ocak in [
        "Verzia: automaticky",
        "4K HDR – SK DD+ 5.1, EN DTS-HD MA 7.1",
        "titulky SK, CS, EN",
        "1080p – SK AAC 2.0",
        "titulky SK",
    ] {
        assert!(texty.iter().any(|t| t == ocak), "v okne verzie chýba „{ocak}“: {texty:?}");
    }
    // komentár sa v ponuke nevypisuje
    assert!(!texty.iter().any(|t| t.contains("AAC 2.0") && t.starts_with("4K")));
}

#[test]
fn film_tvorcovia_herci_verzie_a_stopy() {
    let mut d = DetailS3::novy(ukazka::detail_filmu_s3(), StupnicaTv::REFERENCNA);
    let z = d.potrebne_obrazky();
    assert!(z.iter().any(|z| z.id == "m2" && z.odkaz == "/b/m2"), "pozadie");
    assert!(z.iter().any(|z| z.id == "m2#plagat" && z.odkaz == "/p/m2"), "plagát");
    assert!(z.iter().any(|z| z.id == "m2#herec#0" && z.odkaz == "/o/1"), "fotka herca");
    assert!(!z.iter().any(|z| z.id == "m2#herec#3"), "herec bez fotky");
    assert!(d.potrebne_obrazky().is_empty(), "každý obrázok raz");
    obsluz(&mut d);
    // dole: tvorcovia (H238: tlačidlá v jednom riadku, tvorcovia v stĺpci pod nimi), verzie, herci (13. 12.:
    // vlastník – „pri filmoch presunúť fotografie hercov pod verzie“)
    kluc(&mut d, Kluc::Dole);
    assert_eq!(d.zameranie(), Some((ZonaDetailu::Tvorcovia, 0)));
    kluc(&mut d, Kluc::Vpravo);
    kluc(&mut d, Kluc::Vpravo);
    kluc(&mut d, Kluc::Vpravo);
    assert_eq!(kluc(&mut d, Kluc::Vpravo), AkciaS3::Nic, "štyria tvorcovia");
    kluc(&mut d, Kluc::Dole);
    assert_eq!(d.zameranie(), Some((ZonaDetailu::Verzie, 0)));
    // herci až pod verziami
    let mut h = d.clone();
    let mut zony = Vec::new();
    for _ in 0..12 {
        kluc(&mut h, Kluc::Dole);
        zony.push(h.zameranie().unwrap().0);
    }
    let prvy_herec = zony.iter().position(|z| *z == ZonaDetailu::Herci).expect("herci pod verziami");
    assert!(zony[..prvy_herec].iter().all(|z| *z == ZonaDetailu::Verzie), "{zony:?}");
    assert_eq!(h.zameranie(), Some((ZonaDetailu::Herci, 0)));
    for _ in 0..7 {
        kluc(&mut h, Kluc::Vpravo);
    }
    assert_eq!(h.zameranie(), Some((ZonaDetailu::Herci, 7)));
    let (verzie, herci) = (d.zamerany_prvok().unwrap(), h.zamerany_prvok().unwrap());
    assert!(herci.y > verzie.y, "fotky hercov pod verziami: {verzie:?} {herci:?}");
    // Stopy prvej verzie: zvuk 2 (angličtina DTS-HD MA), titulky češtiny (vynútené)
    kluc(&mut d, Kluc::Vpravo);
    kluc(&mut d, Kluc::Ok);
    assert_eq!(d.okno(), OknoDetailu::Stopy { verzia: 0, stlpec: 0, kurzor: 0 });
    kluc(&mut d, Kluc::Dole);
    kluc(&mut d, Kluc::Ok);
    kluc(&mut d, Kluc::Vpravo);
    kluc(&mut d, Kluc::Dole);
    kluc(&mut d, Kluc::Dole);
    kluc(&mut d, Kluc::Ok);
    kluc(&mut d, Kluc::Spat);
    assert_eq!(d.okno(), OknoDetailu::Ziadne);
    kluc(&mut d, Kluc::Vlavo);
    assert_eq!(
        kluc(&mut d, Kluc::Ok),
        AkciaS3::PrehrajVolbu {
            id: "m2".into(),
            od_zaciatku: false,
            verzia: Some("v1".into()),
            zvuk: Some(2),
            titulky: Some(StopaTitulkov::Prud(5))
        }
    );
    // druhá verzia
    kluc(&mut d, Kluc::Dole);
    assert_eq!(d.zameranie(), Some((ZonaDetailu::Verzie, 2)));
    // 13. 12.: pod poslednou verziou sú herci
    kluc(&mut d, Kluc::Dole);
    assert_eq!(d.zameranie().map(|z| z.0), Some(ZonaDetailu::Herci), "pod poslednou verziou herci");
    // Prehrať hore použije zvolené stopy preferovanej verzie
    kluc(&mut d, Kluc::Spat);
    assert_eq!(d.zameranie(), Some((ZonaDetailu::Tlacidla, 0)));
    na_tlacidlo(&mut d, 0);
    assert!(matches!(kluc(&mut d, Kluc::Ok), AkciaS3::PrehrajVolbu { zvuk: Some(2), .. }));
}

/// Myš: pohyb zameria prvok pod kurzorom, stlačenie = OK, koliesko = ďalšia časť stránky.
#[test]
fn mys_zameria_stlaci_a_posunie() {
    let mut d = film(StupnicaTv::REFERENCNA);
    kluc(&mut d, Kluc::Vpravo);
    let o = {
        let mut d2 = d.clone();
        kluc(&mut d2, Kluc::Vlavo);
        d2.zamerany_prvok().unwrap()
    };
    let (cx, cy) = (o.x + o.w / 2.0, o.y + o.h / 2.0);
    assert!(matches!(d.udalost(UdalostDetailuS3::Mys(Mys::Pohyb { x: cx, y: cy })), AkciaS3::Prekresli(_)));
    assert_eq!(d.zameranie(), Some((ZonaDetailu::Tlacidla, 0)));
    assert_eq!(d.udalost(UdalostDetailuS3::Mys(Mys::Pohyb { x: cx, y: cy })), AkciaS3::Nic);
    assert_eq!(
        d.udalost(UdalostDetailuS3::Mys(Mys::Stlacenie { x: cx, y: cy })),
        AkciaS3::Prehraj { id: "m2".into(), od_zaciatku: false }
    );
    d.udalost(UdalostDetailuS3::Mys(Mys::Koliesko { riadky: 1 }));
    assert_eq!(d.zameranie().map(|z| z.0), Some(ZonaDetailu::Tvorcovia));
    d.udalost(UdalostDetailuS3::Mys(Mys::Koliesko { riadky: 1 }));
    assert_eq!(d.zameranie().map(|z| z.0), Some(ZonaDetailu::Verzie), "13. 12.: verzie nad hercami");
    for _ in 0..12 {
        if d.zameranie().map(|z| z.0) == Some(ZonaDetailu::Herci) {
            break;
        }
        d.udalost(UdalostDetailuS3::Mys(Mys::Koliesko { riadky: 1 }));
    }
    assert_eq!(d.zameranie().map(|z| z.0), Some(ZonaDetailu::Herci));
    let o = d.zamerany_prvok().unwrap();
    d.udalost(UdalostDetailuS3::Mys(Mys::Pohyb { x: o.x + o.w * 1.5 + 30.0, y: o.y + o.h / 2.0 }));
    assert_eq!(d.zameranie(), Some((ZonaDetailu::Herci, 1)));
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
    // len deti (sezóny, diely), bez obrázkov – klony s obrázkami by na ARMv6 s 512 MB minuli pamäť
    let deti = |d: &mut DetailS3| loop {
        let v = d.potrebne_deti();
        if v.is_empty() {
            return;
        }
        for id in v {
            let x = if id == "s1" { ukazka::sezony_s3() } else { ukazka::diely_s3(&id) };
            d.udalost(UdalostDetailuS3::Deti(id, x));
        }
    };
    for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        let mut d0 = DetailS3::novy(ukazka::detail_serialu_s3(), stupnica(vp));
        deti(&mut d0);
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
                d2.udalost(UdalostDetailuS3::Kluc(k));
                deti(&mut d2);
                front.push(d2);
            }
        }
        // 5 tlačidiel, 3 sezóny, diely: S1 5, S2 7, špeciály 2
        let pocet = |zona: &str| videne.iter().filter(|(z, _)| z.contains(zona)).count();
        assert_eq!(pocet("Tlacidla"), 5 * 3, "{}: 5 tlačidiel pri každej sezóne", vp.text());
        assert_eq!(pocet("Sezony"), 3, "{}", vp.text());
        assert_eq!(pocet("Diely"), 5 + 7 + 2, "{}", vp.text());
    }
}

/// Film: každé tlačidlo, tvorca, herec a tlačidlo verzie je dosiahnuteľné a po presune celé v bezpečnej ploche.
#[test]
fn film_kazdy_prvok_dosiahnutelny_a_cely_viditelny() {
    for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        let mut videne = BTreeSet::new();
        // bez obrázkov (dosiahnuteľnosť od nich nezávisí; klony s pozadím 1920 × 1080 by na ARMv6 s 512 MB
        // minuli pamäť – CI a93badd)
        let mut front = vec![DetailS3::novy(ukazka::detail_filmu_s3(), stupnica(vp))];
        while let Some(d) = front.pop() {
            let Some(z) = d.zameranie() else { continue };
            if !videne.insert(format!("{z:?}")) {
                continue;
            }
            let o = d.zamerany_prvok().unwrap();
            assert!(
                v_bezpecnej_ploche(o.x, o.y, o.w, o.h),
                "{} {z:?}: {o:?} mimo bezpečnej plochy",
                vp.text()
            );
            for k in [Kluc::Hore, Kluc::Dole, Kluc::Vlavo, Kluc::Vpravo] {
                let mut d2 = d.clone();
                d2.udalost(UdalostDetailuS3::Kluc(k));
                front.push(d2);
            }
        }
        let pocet = |zona: &str| videne.iter().filter(|z| z.contains(zona)).count();
        assert_eq!(pocet("Tlacidla"), 7, "{}", vp.text());
        assert_eq!(pocet("Tvorcovia"), 4, "{}", vp.text());
        assert_eq!(pocet("Herci"), 8, "{}", vp.text());
        assert_eq!(pocet("Verzie"), 4, "{}", vp.text());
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
        // film posunutý k tvorcom, hercom a verziám; okno verzie a okno Stopy
        let posun = |kroky: &[Kluc]| {
            let mut d = film(st);
            for k in kroky {
                kluc(&mut d, *k);
            }
            d
        };
        use Kluc::{Dole as D, Ok as O, Vpravo as P};
        let stavy = [
            film(st),
            serial(st),
            s2,
            posun(&[D, D]),
            posun(&[D, D, D, P, P]),
            posun(&[D, D, D, D]),
            posun(&[D, D, D, D, D, P]),
            posun(&[P, P, O, D]),
            posun(&[D, D, D, D, P, O, D, O, P]),
        ];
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
                    assert!(texty.len() >= 3, "{meno}: málo textov ({})", texty.len());
                    for m in &texty {
                        assert!(
                            v_bezpecnej_ploche(m.x, m.y, m.w, m.h),
                            "{meno}: „{}“ mimo bezpečnej plochy",
                            m.co
                        );
                        // H238: polovičné písmo detailu – najmenší rez je popis stupnice detailu
                        let popis = d.stupnica().popis.velkost;
                        assert!(m.velkost + 1e-3 >= popis, "{meno}: „{}“ menší ako popis", m.co);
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

/// **H168 (vlastník 9. 12., body 14 a 16):** „Verzia: automaticky“ pri viacerých verziách = FHD (1080p), nie 4K HDR,
/// ktorú server uvádza ako preferovanú (4K len zvolená); po výbere verzie v okne skočí zameranie na Prehrať
/// (Pokračovať) – predtým ostalo na tlačidle Verzia.
#[test]
fn h168_verzia_automaticky_fhd_a_zameranie_na_prehrat() {
    let detail = ukazka::detail_filmu_s3();
    assert_eq!(detail.preferovana_verzia.as_deref(), Some("v1"), "server preferuje 4K HDR");
    assert_eq!(orchidea_tv::s3::verzia_automaticky(&detail), Some(1), "automaticky = 1080p (v2)");
    let mut d = film(StupnicaTv::REFERENCNA);
    na_tlacidlo(&mut d, 2);
    kluc(&mut d, Kluc::Ok);
    assert!(matches!(d.okno(), OknoDetailu::Verzia(_)));
    // 4K zvolená vlastníkom
    kluc(&mut d, Kluc::Dole);
    kluc(&mut d, Kluc::Ok);
    assert_eq!(d.okno(), OknoDetailu::Ziadne);
    assert_eq!(d.zameranie(), Some((ZonaDetailu::Tlacidla, 0)), "zameranie na Prehrať (Pokračovať)");
    assert!(matches!(kluc(&mut d, Kluc::Ok), AkciaS3::PrehrajVolbu { verzia: Some(v), .. } if v == "v1"));
}

/// **H168 (kontrola H178 D2):** poradie verzií podľa schopností krabičky – HEVC a 10 b, ktoré krabička nedekóduje,
/// až za verzie, ktoré prehrá (FHD H.264 8 b, potom HD); bez schopností (obrazovka detailu) FHD 8 b pred FHD 10 b.
#[test]
fn h168_poradie_verzii_podla_schopnosti() {
    let d = lyra_s3::typy::rozober_detail(
        br#"{"id":"ver1","kind":"movie","title":"Verzie","preferred_version_id":"v4k","versions":[
          {"id":"v4k","resolution_class":"4k","streams":[{"index":0,"kind":"video","codec":"hevc",
            "width":3840,"height":2160,"bit_depth":10}]},
          {"id":"vfhd10","resolution_class":"1080p","streams":[{"index":0,"kind":"video","codec":"hevc",
            "width":1920,"height":1080,"bit_depth":10}]},
          {"id":"vfhd8","resolution_class":"1080p","streams":[{"index":0,"kind":"video","codec":"h264",
            "width":1920,"height":1080,"bit_depth":8}]},
          {"id":"vhd","resolution_class":"720p","streams":[{"index":0,"kind":"video","codec":"h264",
            "width":1280,"height":720,"bit_depth":8}]}]}"#,
    )
    .unwrap();
    let h264 = lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8);
    assert_eq!(orchidea_tv::s3::poradie_verzii(&d, Some(&h264)), [2, 3, 1, 0]);
    let hevc8 = lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8).video("hevc", 1920, 1080, 8);
    assert_eq!(orchidea_tv::s3::poradie_verzii(&d, Some(&hevc8)), [2, 3, 1, 0], "HEVC len 8 b");
    let hevc10 = lyra_s3::Schopnosti::nove().video("hevc", 3840, 2160, 10);
    assert_eq!(
        orchidea_tv::s3::poradie_verzii(&d, Some(&hevc10)),
        [1, 0, 2, 3],
        "HEVC 10 b a 4K – H.264 nie"
    );
    assert_eq!(orchidea_tv::s3::verzia_automaticky(&d), Some(2));
    assert!(!orchidea_tv::s3::verzia_hratelna(&d.verzie[1], &hevc8));
}

/// **H309 (vlastník 17. 12.: 4K HDR10, 4K Dolby Vision – tlačidlo „nerobí nič“):** hrateľnosť 4K HDR podľa
/// profilu – HDR10, HDR10+, HLG a Dolby Vision 7/8 (základná vrstva) áno, keď krabička hlási HDR; DV profil 5 nikdy
/// (bez základnej vrstvy); dôvod je kľúč textu okna. Okno detailu: Prehrať 4K → hostiteľ pošle `Nehratelne` →
/// okno s dôvodom a „Pustiť verziu FHD“ → OK prehrá FHD; Späť okno zavrie.
#[test]
fn h309_4k_hdr_dv_a_okno_nehratelne() {
    let d = lyra_s3::typy::rozober_detail(
        br#"{"id":"uhd1","kind":"movie","title":"4K","versions":[
          {"id":"vhdr10","resolution_class":"4k","hdr_formats":["hdr10"],"streams":[{"index":0,"kind":"video",
            "codec":"hevc","width":3840,"height":1600,"bit_depth":10,"hdr_formats":["hdr10"]}]},
          {"id":"vdv8","resolution_class":"4k","hdr_formats":["dv","hdr10"],"streams":[{"index":0,"kind":"video",
            "codec":"hevc","width":3840,"height":2160,"bit_depth":10,"hdr_formats":["dv","hdr10"],"dv_profile":8}]},
          {"id":"vdv5","resolution_class":"4k","hdr_formats":["dv"],"streams":[{"index":0,"kind":"video",
            "codec":"hevc","width":3840,"height":2160,"bit_depth":10,"hdr_formats":["dv"],"dv_profile":5}]},
          {"id":"vhdr8","resolution_class":"4k","hdr_formats":["hdr10plus"],"streams":[{"index":0,"kind":"video",
            "codec":"hevc","width":3840,"height":1444,"bit_depth":8,"hdr_formats":["hdr10plus"]}]},
          {"id":"vfhd","resolution_class":"1080p","streams":[{"index":0,"kind":"video","codec":"hevc",
            "width":1920,"height":1080,"bit_depth":8}]}]}"#,
    )
    .unwrap();
    use orchidea_tv::s3::dovod_nehratelnej as dovod;
    let bez_hdr = lyra_s3::Schopnosti::nove().video("hevc", 3840, 2160, 10);
    let s_hdr =
        lyra_s3::Schopnosti::nove().video("hevc", 3840, 2160, 10).hdr("hevc", &["hdr10", "hdr10plus", "hlg"]);
    let v = &d.verzie;
    // 17. 12. večer (profil bez HDR): všetky tri 4K filmy neprehrateľné – dôvod HDR / DV
    assert_eq!(dovod(&v[0], &bez_hdr), Some("s3.nehratelne.hdr"));
    assert_eq!(dovod(&v[1], &bez_hdr), Some("s3.nehratelne.dv"));
    assert_eq!(dovod(&v[3], &bez_hdr), Some("s3.nehratelne.hdr"), "8 b HDR10+ tiež");
    assert_eq!(dovod(&v[4], &bez_hdr), None, "FHD SDR áno");
    // H309: profil s HDR – HDR10, HDR10+ (8 b), DV 8 áno; DV 5 nie
    assert_eq!(dovod(&v[0], &s_hdr), None);
    assert_eq!(dovod(&v[1], &s_hdr), None, "DV 8 = základná vrstva HDR10");
    assert_eq!(dovod(&v[2], &s_hdr), Some("s3.nehratelne.dv5"));
    assert_eq!(dovod(&v[3], &s_hdr), None);
    let mut dv5 = lyra_s3::Schopnosti::nove().video("hevc", 3840, 2160, 10);
    dv5.video[0].dv_profily = vec![5];
    assert_eq!(dovod(&v[2], &dv5), None, "natívny DV 5 (iná krabička) áno");
    let hd = lyra_s3::Schopnosti::nove().video("hevc", 1920, 1080, 10).hdr("hevc", &["hdr10"]);
    assert_eq!(dovod(&v[0], &hd), Some("s3.nehratelne.rozlisenie"));
    assert_eq!(
        dovod(&v[0], &lyra_s3::Schopnosti::nove().video("h264", 3840, 2160, 10)),
        Some("s3.nehratelne.kodek")
    );
    // okno detailu
    let mut o = DetailS3::novy(d.clone(), StupnicaTv::REFERENCNA);
    let a = o.udalost(UdalostDetailuS3::Nehratelne {
        titul: "iny".into(),
        dovod: "s3.nehratelne.dv5",
        nahrada: Some("vfhd".into()),
    });
    assert!(matches!(a, AkciaS3::Nic) && o.okno() == OknoDetailu::Ziadne, "iný titul – nič");
    o.udalost(UdalostDetailuS3::Nehratelne {
        titul: "uhd1".into(),
        dovod: "s3.nehratelne.dv5",
        nahrada: Some("vfhd".into()),
    });
    assert_eq!(o.okno(), OknoDetailu::Nehratelne(0));
    assert_eq!(o.nehratelne(), Some("s3.nehratelne.dv5"));
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let _ = o.kresli(&v, 1.0);
    assert!(matches!(kluc(&mut o, Kluc::Ok), AkciaS3::PrehrajVolbu { verzia: Some(x), .. } if x == "vfhd"));
    assert_eq!(o.okno(), OknoDetailu::Ziadne);
    // H309 (rozhodnutie 18. 12.): TV bez HDR a FHD nie je – „Pustiť aj tak“ pustí tú istú verziu 4K
    o.udalost(UdalostDetailuS3::Nehratelne {
        titul: "uhd1".into(),
        dovod: "s3.nehratelne.tv_sdr",
        nahrada: Some("vhdr10".into()),
    });
    let _ = o.kresli(&v, 1.0);
    assert!(matches!(kluc(&mut o, Kluc::Ok), AkciaS3::PrehrajVolbu { verzia: Some(x), .. } if x == "vhdr10"));
    // bez náhrady len Zavrieť; Späť zavrie
    o.udalost(UdalostDetailuS3::Nehratelne {
        titul: "uhd1".into(),
        dovod: "s3.nehratelne.siet",
        nahrada: None,
    });
    assert_eq!(o.nehratelne(), Some("s3.nehratelne.siet"));
    let _ = o.kresli(&v, 1.0);
    assert!(matches!(kluc(&mut o, Kluc::Dole), AkciaS3::Nic), "jediná voľba");
    kluc(&mut o, Kluc::Spat);
    assert_eq!((o.okno(), o.nehratelne()), (OknoDetailu::Ziadne, None));
}

/// **H325 (vlastník 17. 12.: Prehrať pri 4K – „TV nič neukázala“, server odpovedal až po 31 s):** hostiteľ po
/// Prehrať pošle `Pripravuje` → okno „Pripravujem film…“ hneď; klávesy v ňom nič (ďalšie Prehrať sa nepošle), Späť
/// ho skryje; `Nehratelne` ho nahradí oknom s dôvodom; `Pripravuje { ano: false }` (film prišiel) ho zavrie.
/// Okno tepelnej brzdy (`teplo_film`) ponúkne verziu FHD.
#[test]
fn h325_okno_pripravujem_film() {
    let d = lyra_s3::typy::rozober_detail(
        br#"{"id":"uhd1","kind":"movie","title":"4K","versions":[
          {"id":"vhdr10","resolution_class":"4k","hdr_formats":["hdr10"],"streams":[{"index":0,"kind":"video",
            "codec":"hevc","width":3840,"height":1600,"bit_depth":10,"hdr_formats":["hdr10"]}]},
          {"id":"vfhd","resolution_class":"1080p","streams":[{"index":0,"kind":"video","codec":"hevc",
            "width":1920,"height":1080,"bit_depth":8}]}]}"#,
    )
    .unwrap();
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let o_kopia = d.clone();
    let mut o = DetailS3::novy(d, StupnicaTv::REFERENCNA);
    let pripravuje = |ano: bool, titul: &str| UdalostDetailuS3::Pripravuje { titul: titul.into(), ano };
    assert!(matches!(o.udalost(pripravuje(true, "iny")), AkciaS3::Nic), "iný titul – nič");
    assert!(matches!(o.udalost(pripravuje(false, "uhd1")), AkciaS3::Nic), "okno nie je – nič");
    assert!(!matches!(o.udalost(pripravuje(true, "uhd1")), AkciaS3::Nic), "prekresliť");
    assert_eq!(o.okno(), OknoDetailu::Pripravuje);
    // H387: čakanie sa nekreslí – obraz je rovnaký ako bez okna
    let bez = DetailS3::novy(o_kopia.clone(), StupnicaTv::REFERENCNA).kresli(&v, 1.0);
    assert!(o.kresli(&v, 1.0).p.body == bez.p.body, "H387: „Pripravujem film…“ sa nekreslí");
    // klávesy v okne nič – ďalšie Prehrať sa neposiela (17. 12.: 7 žiadostí za 15 s)
    for k in [Kluc::Ok, Kluc::Hore, Kluc::Dole, Kluc::Vlavo, Kluc::Vpravo] {
        assert!(matches!(kluc(&mut o, k), AkciaS3::Nic), "{k:?}");
        assert_eq!(o.okno(), OknoDetailu::Pripravuje);
    }
    // server verziu odmietol – okno s dôvodom nahradí čakanie
    o.udalost(UdalostDetailuS3::Nehratelne {
        titul: "uhd1".into(),
        dovod: "s3.nehratelne.server",
        nahrada: Some("vfhd".into()),
    });
    assert_eq!((o.okno(), o.nehratelne()), (OknoDetailu::Nehratelne(0), Some("s3.nehratelne.server")));
    assert!(matches!(o.udalost(pripravuje(false, "uhd1")), AkciaS3::Nic), "okno s dôvodom ostáva");
    assert!(matches!(o.udalost(pripravuje(true, "uhd1")), AkciaS3::Nic), "cez iné okno sa čakanie neukáže");
    kluc(&mut o, Kluc::Spat);
    // film prišiel – okno preč; Späť ho skryje tiež
    o.udalost(pripravuje(true, "uhd1"));
    assert!(!matches!(o.udalost(pripravuje(false, "uhd1")), AkciaS3::Nic));
    assert_eq!(o.okno(), OknoDetailu::Ziadne);
    o.udalost(pripravuje(true, "uhd1"));
    assert!(!matches!(kluc(&mut o, Kluc::Spat), AkciaS3::Nic));
    assert_eq!(o.okno(), OknoDetailu::Ziadne);
    // tepelná brzda počas filmu 4K: okno s dôvodom a „Pustiť verziu FHD“
    o.udalost(UdalostDetailuS3::Nehratelne {
        titul: "uhd1".into(),
        dovod: "s3.nehratelne.teplo_film",
        nahrada: Some("vfhd".into()),
    });
    let _ = o.kresli(&v, 1.0);
    assert_eq!(o.nehratelne(), Some("s3.nehratelne.teplo_film"));
    assert!(matches!(kluc(&mut o, Kluc::Ok), AkciaS3::PrehrajVolbu { verzia: Some(x), .. } if x == "vfhd"));
    // texty okien sú vo všetkých jazykoch
    for j in [Jazyk::Cs, Jazyk::Sk, Jazyk::En] {
        for k in ["s3.priprava.nadpis", "s3.priprava.text", "s3.nehratelne.teplo_film"] {
            assert!(orchidea_tv::texty::text(j, k).len() > 10, "{k}");
        }
    }
}

/// **H194 (rozhodnutie vlastníka 10. 12. 17:35 na 02):** „Verzia: automaticky“ najprv hľadá dabing **CZ, potom
/// SK** (poradie jazykov zvuku), až medzi nimi FHD → HD → nižšia → 4K; hrateľnosť na krabičke rozhoduje pred
/// jazykom (nehrateľná CZ verzia až za hrateľnými); komentár nie je dabing; jazyk aj z mena stopy; poradie jazykov
/// SK → CZ prehodí skupiny.
#[test]
fn h194_verzia_automaticky_dabing_cz_sk() {
    let d = lyra_s3::typy::rozober_detail(
        br#"{"id":"dab1","kind":"movie","title":"Verzie","versions":[
          {"id":"vfhd_en","resolution_class":"1080p","streams":[{"index":0,"kind":"video","codec":"h264",
            "width":1920,"height":1080},{"index":1,"kind":"audio","codec":"eac3","channels":6,"language":"eng"},
            {"index":2,"kind":"audio","codec":"aac","channels":2,"language":"ces","is_commentary":true}]},
          {"id":"vhd_sk","resolution_class":"720p","streams":[{"index":0,"kind":"video","codec":"h264",
            "width":1280,"height":720},{"index":1,"kind":"audio","codec":"ac3","channels":6,"language":"slk"}]},
          {"id":"v4k_cz","resolution_class":"4k","streams":[{"index":0,"kind":"video","codec":"h264",
            "width":3840,"height":2160},{"index":1,"kind":"audio","codec":"ac3","channels":6,"language":"cze"}]},
          {"id":"vfhd_sk10","resolution_class":"1080p","streams":[{"index":0,"kind":"video","codec":"hevc",
            "width":1920,"height":1080,"bit_depth":10},{"index":1,"kind":"audio","codec":"aac","channels":2,
            "language":"sk"}]},
          {"id":"vsd_cz","resolution_class":"sd","streams":[{"index":0,"kind":"video","codec":"h264",
            "width":720,"height":576},{"index":1,"kind":"audio","codec":"mp2","channels":2,"title":"Czech"}]}]}"#,
    )
    .unwrap();
    let id = |p: Vec<usize>| p.iter().map(|&i| d.verzie[i].id.clone()).collect::<Vec<_>>();
    // bez schopností (obrazovka detailu): CZ (SD pred 4K), SK (FHD pred HD), ostatné; komentár CZ nie je dabing
    assert_eq!(
        id(orchidea_tv::s3::poradie_verzii(&d, None)),
        ["vsd_cz", "v4k_cz", "vfhd_sk10", "vhd_sk", "vfhd_en"]
    );
    assert_eq!(orchidea_tv::s3::verzia_automaticky(&d), Some(4), "automaticky = CZ (dabing pred FHD)");
    // krabička H.264 do 1080p 8 b: hrateľné najprv (CZ SD, SK HD, EN FHD), potom nehrateľné podľa jazyka
    let h264 = lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8);
    assert_eq!(
        id(orchidea_tv::s3::poradie_verzii(&d, Some(&h264))),
        ["vsd_cz", "vhd_sk", "vfhd_en", "v4k_cz", "vfhd_sk10"]
    );
    // poradie jazykov zvuku SK → CZ (vlastník ho môže prehodiť)
    assert_eq!(
        id(orchidea_tv::s3::poradie_verzii_jazykov(&d, Some(&h264), &["sk", "cs"])),
        ["vhd_sk", "vsd_cz", "vfhd_en", "vfhd_sk10", "v4k_cz"]
    );
    // bez dabingu (len EN): poradie H168 bez zmeny
    assert_eq!(id(orchidea_tv::s3::poradie_verzii_jazykov(&d, None, &[]))[0], "vfhd_en");
}

/// **H194 (vlastník 10. 12. 18:26 na 02):** okrúhle tlačidlá ukážu nový stav hneď po OK (C ho prepne, hostiteľ
/// kreslí hneď – skúška KLÍČa `h194_oznacenie_hned_a_chyba_spat`); **Chcem vidieť** v zozname má vyplnenú záložku
/// (ako plnú hviezdu pri Obľúbených), mimo zoznamu obrys.
#[test]
fn h194_chcem_vidiet_vyplnena_zalozka() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let ikony = |d: &DetailS3| {
        merat_kontrast(true);
        let mut kr = d.kresli(&v, 1.0);
        merat_kontrast(false);
        kr.merania
            .take()
            .unwrap_or_default()
            .into_iter()
            .filter(|m| m.ikona)
            .map(|m| m.co)
            .collect::<Vec<_>>()
    };
    let mut d = film(StupnicaTv::REFERENCNA);
    let plna = orchidea_vzhlad::ikony::Ikona::ZalozkaPlna.meno();
    let obrys = orchidea_vzhlad::ikony::Ikona::Zalozka.meno();
    let pred = ikony(&d);
    assert!(pred.iter().any(|m| m == obrys) && !pred.iter().any(|m| m == plna), "{pred:?}");
    na_tlacidlo(&mut d, 5);
    assert!(matches!(
        kluc(&mut d, Kluc::Ok),
        AkciaS3::Oznac { co: Oznacenie::ChcemVidiet, zapnut: true, .. }
    ));
    assert!(d.chcem_vidiet(), "stav hneď po OK");
    let po = ikony(&d);
    assert!(po.iter().any(|m| m == plna), "vyplnená záložka: {po:?}");
    // server odmietol – hostiteľ vráti stav
    assert!(d.nastav_oznacenie("m2", Oznacenie::ChcemVidiet, false));
    assert!(!d.chcem_vidiet() && ikony(&d).iter().any(|m| m == obrys));
}

/// H207: zoznamy okna Pridať do zoznamu (vymyslené mená).
fn zoznamy_okna(vlastnych: usize) -> Vec<ZoznamOkna> {
    let mut v = vec![
        ZoznamOkna { id: "f".into(), meno: "Obľúbené".into(), druh: DruhZoznamu::Oblubene },
        ZoznamOkna { id: "w".into(), meno: "Chcem vidieť".into(), druh: DruhZoznamu::ChcemVidiet },
    ];
    let mena = ["Na víkend", "Pre deti", "Severské krimi", "Klasika", "Zimné večery"];
    for i in 0..vlastnych {
        let meno = format!("{} {}", mena[i % mena.len()], i / mena.len() + 1);
        v.push(ZoznamOkna { id: format!("z{i}"), meno, druh: DruhZoznamu::Vlastny });
    }
    v
}

/// **H207 (vlastník 10. 12. 18:27):** Pridať do zoznamu – okno so zoznamami, ✓ pri tých, kde titul je, OK pridá či
/// odoberie hneď (server na pozadí, pri chybe späť a hlásenie), na konci „+ Nový zoznam“; Obľúbené a Chcem vidieť
/// ako ich tlačidlá; myš; dlhý zoznam sa posúva; nové údaje detailu nepotvrdenú zmenu neprepíšu.
#[test]
fn h207_pridat_do_zoznamu() {
    let mut f = ukazka::detail_filmu_s3();
    f.suhrn.pouzivatel.zoznamy = vec!["z1".into()];
    let mut d = DetailS3::novy(f.clone(), StupnicaTv::REFERENCNA);
    obsluz(&mut d);
    na_tlacidlo(&mut d, 6);
    assert_eq!(kluc(&mut d, Kluc::Ok), AkciaS3::DoZoznamu("m2".into()));
    assert_eq!(d.okno(), OknoDetailu::Zoznamy(0));
    assert_eq!(d.zoznamy_okna(), None, "kým neprídu – Načítavam…");
    assert_eq!(kluc(&mut d, Kluc::Ok), AkciaS3::Nic);
    // zoznamy iného titulu sa nevezmú
    let iny = UdalostDetailuS3::Zoznamy { titul: "x".into(), zoznamy: Some(zoznamy_okna(3)) };
    assert_eq!(d.udalost(iny), AkciaS3::Nic);
    let u = UdalostDetailuS3::Zoznamy { titul: "m2".into(), zoznamy: Some(zoznamy_okna(3)) };
    assert!(matches!(d.udalost(u), AkciaS3::Prekresli(_)));
    let stav = |d: &DetailS3| d.zoznamy_okna().unwrap().iter().map(|x| x.1).collect::<Vec<_>>();
    assert_eq!(stav(&d), [false, false, false, true, false]);
    // Obľúbené ako tlačidlo
    assert_eq!(
        kluc(&mut d, Kluc::Ok),
        AkciaS3::Oznac { id: "m2".into(), co: Oznacenie::Oblubene, zapnut: true }
    );
    assert!(d.oblubene());
    // vlastný zoznam: ✓ hneď, príkaz hostiteľovi
    kluc(&mut d, Kluc::Dole);
    kluc(&mut d, Kluc::Dole);
    assert_eq!(
        kluc(&mut d, Kluc::Ok),
        AkciaS3::ZoznamPolozka { zoznam: "z0".into(), id: "m2".into(), pridat: true }
    );
    assert!(d.v_zozname("z0"));
    // nové údaje detailu zo servera (ešte bez zmeny) nepotvrdenú zmenu neprepíšu
    d.udalost(UdalostDetailuS3::Udaje(Box::new(f.clone())));
    assert!(d.v_zozname("z0") && d.okno() == OknoDetailu::Zoznamy(2));
    // potvrdené
    d.udalost(UdalostDetailuS3::VZozname {
        titul: "m2".into(),
        zoznam: "z0".into(),
        pridane: true,
        ok: true,
    });
    assert!(d.v_zozname("z0") && d.hlasenie_okna().is_none());
    // odobratie, server odmietol → ✓ späť a hlásenie do ďalšieho klávesu
    kluc(&mut d, Kluc::Dole);
    assert_eq!(
        kluc(&mut d, Kluc::Ok),
        AkciaS3::ZoznamPolozka { zoznam: "z1".into(), id: "m2".into(), pridat: false }
    );
    assert!(!d.v_zozname("z1"));
    d.udalost(UdalostDetailuS3::VZozname {
        titul: "m2".into(),
        zoznam: "z1".into(),
        pridane: false,
        ok: false,
    });
    assert!(d.v_zozname("z1"));
    assert_eq!(d.hlasenie_okna(), Some("s3.oznacenie.chyba"));
    assert!(matches!(kluc(&mut d, Kluc::Hore), AkciaS3::Prekresli(_)));
    assert_eq!(d.hlasenie_okna(), None);
    // na konci „+ Nový zoznam“ (Koniec) – hostiteľ sa spýta na meno
    kluc(&mut d, Kluc::Koniec);
    assert_eq!(d.okno(), OknoDetailu::Zoznamy(5));
    assert_eq!(kluc(&mut d, Kluc::Ok), AkciaS3::NovyZoznamPreTitul("m2".into()));
    // nový zoznam vytvorený: prídu zoznamy aj výsledok pridania
    let mut z = zoznamy_okna(3);
    z.push(ZoznamOkna { id: "n".into(), meno: "Nový".into(), druh: DruhZoznamu::Vlastny });
    d.udalost(UdalostDetailuS3::Zoznamy { titul: "m2".into(), zoznamy: Some(z) });
    d.udalost(UdalostDetailuS3::VZozname { titul: "m2".into(), zoznam: "n".into(), pridane: true, ok: true });
    // Obľúbené prepísali staré údaje detailu vyššie (stav Obľúbených v celej relácii drží hostiteľ – H190)
    assert_eq!(stav(&d), [false, false, true, true, false, true]);
    // písmeno skočí na zoznam (S → Severské krimi)
    kluc(&mut d, Kluc::Znak('s'));
    assert_eq!(d.okno(), OknoDetailu::Zoznamy(4));
    // server neodpovedá – Skúsiť znova (nové otvorenie bez zoznamov)
    let mut e = film(StupnicaTv::REFERENCNA);
    na_tlacidlo(&mut e, 6);
    kluc(&mut e, Kluc::Ok);
    e.udalost(UdalostDetailuS3::Zoznamy { titul: "m2".into(), zoznamy: None });
    assert_eq!(kluc(&mut e, Kluc::Ok), AkciaS3::DoZoznamu("m2".into()));
    // Späť zavrie okno, ✓ ostane
    kluc(&mut d, Kluc::Spat);
    assert_eq!(d.okno(), OknoDetailu::Ziadne);
    assert!(d.v_zozname("n"));
}

/// H207: myš v okne a dlhý zoznam – posun s kurzorom, všetko v bezpečnej ploche, čitateľné, jeden rámik.
#[test]
fn h207_okno_zoznamov_mys_posun_a_obraz() {
    for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        let st = stupnica(vp);
        let mut d = film(st);
        na_tlacidlo(&mut d, 6);
        kluc(&mut d, Kluc::Ok);
        d.udalost(UdalostDetailuS3::Zoznamy { titul: "m2".into(), zoznamy: Some(zoznamy_okna(30)) });
        for j in Jazyk::VSETKY {
            for koniec in [false, true] {
                let mut d = d.clone();
                if koniec {
                    kluc(&mut d, Kluc::Koniec);
                    assert_eq!(d.okno(), OknoDetailu::Zoznamy(32));
                }
                let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                merat_kontrast(true);
                let mut k = d.kresli(&v, 1.0);
                merat_kontrast(false);
                let merania: Vec<Meranie> = k.merania.take().unwrap_or_default();
                let texty: Vec<&Meranie> =
                    merania.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
                let meno = format!("{} {} koniec {koniec}", vp.text(), j.kod());
                assert!(texty.len() >= 5, "{meno}: {}", texty.len());
                // posledný riadok („+ Nový zoznam“) na obrazovke po Koniec, prvý (Obľúbené) na začiatku
                let hladany = if koniec { "+ " } else { "Obľúbené" };
                assert!(texty.iter().any(|m| m.co.starts_with(hladany)), "{meno}: {hladany} chýba");
                for m in &merania {
                    assert!(v_bezpecnej_ploche(m.x, m.y, m.w, m.h), "{meno}: „{}“ mimo plochy", m.co);
                    if let Some(min) = pozadovany_kontrast(&NOC, m, true) {
                        assert!(m.najmensi + 1e-6 >= min, "{meno}: „{}“ kontrast {:.2}", m.co, m.najmensi);
                    }
                }
                // H238: písmo detailu (aj okna) je polovičné – najmenší rez je popis stupnice detailu
                for m in &texty {
                    let popis = d.stupnica().popis.velkost;
                    assert!(m.velkost + 1e-3 >= popis, "{meno}: „{}“ menší ako popis", m.co);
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
        // myš: kurzor nad riadkom zameria, klik = OK (druhý riadok – Chcem vidieť)
        let x = 960.0;
        let mut y = None;
        for yy in (300..800).step_by(4) {
            let mut e = d.clone();
            e.udalost(UdalostDetailuS3::Mys(Mys::Pohyb { x, y: yy as f32 }));
            if e.okno() == OknoDetailu::Zoznamy(1) {
                y = Some(yy as f32);
                break;
            }
        }
        let y = y.expect("riadok Chcem vidieť pod myšou");
        assert_eq!(
            d.udalost(UdalostDetailuS3::Mys(Mys::Stlacenie { x, y })),
            AkciaS3::Oznac { id: "m2".into(), co: Oznacenie::ChcemVidiet, zapnut: true }
        );
        assert_eq!(d.okno(), OknoDetailu::Zoznamy(1));
        // koliesko posunie kurzor
        d.udalost(UdalostDetailuS3::Mys(Mys::Koliesko { riadky: 1 }));
        assert_eq!(d.okno(), OknoDetailu::Zoznamy(2));
    }
}

/// **H209 D1:** rýchle OK, OK v okne zoznamov a obe odpovede servera chybou – ✓ ako pred prvým OK (stav
/// potvrdený serverom), nie opak poslednej zmeny; aj iné poradia. **d3:** chyba po zatvorení okna – hlásenie pod
/// tlačidlami do ďalšieho klávesu. **d8:** obnovené zoznamy – kurzor na tom istom zozname.
#[test]
fn h209_rychle_ok_ok_a_hlasenie() {
    let vz = |d: &mut DetailS3, z: &str, pridane: bool, ok: bool| {
        d.udalost(UdalostDetailuS3::VZozname { titul: "m2".into(), zoznam: z.into(), pridane, ok });
    };
    let otvor = |pred: bool| {
        let mut f = ukazka::detail_filmu_s3();
        if pred {
            f.suhrn.pouzivatel.zoznamy = vec!["z0".into()];
        }
        let mut d = DetailS3::novy(f, StupnicaTv::REFERENCNA);
        obsluz(&mut d);
        na_tlacidlo(&mut d, 6);
        kluc(&mut d, Kluc::Ok);
        d.udalost(UdalostDetailuS3::Zoznamy { titul: "m2".into(), zoznamy: Some(zoznamy_okna(3)) });
        kluc(&mut d, Kluc::Dole);
        kluc(&mut d, Kluc::Dole);
        d
    };
    for pred in [false, true] {
        // OK, OK – obe chyby → stav pred prvým OK
        let mut d = otvor(pred);
        kluc(&mut d, Kluc::Ok);
        kluc(&mut d, Kluc::Ok);
        assert_eq!(d.v_zozname("z0"), pred);
        vz(&mut d, "z0", !pred, false);
        assert_eq!(d.v_zozname("z0"), pred, "druhá zmena ešte čaká");
        vz(&mut d, "z0", pred, false);
        assert_eq!(d.v_zozname("z0"), pred, "obe chyby – potvrdený stav ({pred})");
        // OK, OK – prvá prešla, druhá chyba → stav po prvej
        let mut d = otvor(pred);
        kluc(&mut d, Kluc::Ok);
        kluc(&mut d, Kluc::Ok);
        vz(&mut d, "z0", !pred, true);
        vz(&mut d, "z0", pred, false);
        assert_eq!(d.v_zozname("z0"), !pred, "potvrdená prvá zmena");
        // OK – chyba po zatvorení okna: hlásenie pod tlačidlami do ďalšieho klávesu
        let mut d = otvor(pred);
        kluc(&mut d, Kluc::Ok);
        kluc(&mut d, Kluc::Spat);
        assert_eq!(d.okno(), OknoDetailu::Ziadne);
        assert!(matches!(
            d.udalost(UdalostDetailuS3::VZozname {
                titul: "m2".into(),
                zoznam: "z0".into(),
                pridane: !pred,
                ok: false
            }),
            AkciaS3::Prekresli(_)
        ));
        assert_eq!(d.v_zozname("z0"), pred);
        assert_eq!(d.hlasenie_okna(), Some("s3.oznacenie.chyba"));
        let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
        merat_kontrast(true);
        let mut k = d.kresli(&v, 1.0);
        merat_kontrast(false);
        let texty: Vec<String> = k.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect();
        assert!(texty.iter().any(|t| t.starts_with("Nepodarilo sa")), "{texty:?}");
        assert!(matches!(kluc(&mut d, Kluc::Vlavo), AkciaS3::Prekresli(_)));
        assert_eq!(d.hlasenie_okna(), None);
    }
    // d8: zoznam pribudol pred zameraným – kurzor ostane na ňom
    let mut d = otvor(false);
    assert_eq!(d.okno(), OknoDetailu::Zoznamy(2));
    let mut z = zoznamy_okna(3);
    z.insert(2, ZoznamOkna { id: "nove".into(), meno: "Nový".into(), druh: DruhZoznamu::Vlastny });
    d.udalost(UdalostDetailuS3::Zoznamy { titul: "m2".into(), zoznamy: Some(z) });
    assert_eq!(d.okno(), OknoDetailu::Zoznamy(3), "ten istý zoznam z0");
}

/// **H215 (vlastník 10. 12. 18:59 – Verzia filmu):** Inteligentná = doterajšie poradie (H168, H194); FHD, HD, 4K =
/// najprv hrateľné, potom najbližšie zvolenému rozlíšeniu (pri rovnakej vzdialenosti pred 4K nižšie, inak vyššie),
/// medzi rovnako veľkými poradie Inteligentnej (dabing CZ, SK).
#[test]
fn h215_verzia_podla_volby() {
    use orchidea_tv::s3::{JAZYKY_DABINGU, VolbaVerzie as V, poradie_verzii_volby};
    let d = lyra_s3::typy::rozober_detail(
        br#"{"id":"vol1","kind":"movie","title":"Verzie","versions":[
          {"id":"v4k","resolution_class":"4k","streams":[{"index":0,"kind":"video","codec":"h264",
            "width":3840,"height":2160}]},
          {"id":"vfhd","resolution_class":"1080p","streams":[{"index":0,"kind":"video","codec":"h264",
            "width":1920,"height":1080}]},
          {"id":"vhd_cz","resolution_class":"720p","streams":[{"index":0,"kind":"video","codec":"h264",
            "width":1280,"height":720},{"index":1,"kind":"audio","codec":"ac3","channels":6,"language":"cze"}]},
          {"id":"vsd","resolution_class":"sd","streams":[{"index":0,"kind":"video","codec":"h264",
            "width":720,"height":576}]}]}"#,
    )
    .unwrap();
    let id = |p: Vec<usize>| p.iter().map(|&i| d.verzie[i].id.clone()).collect::<Vec<_>>();
    let p = |v: V, s: Option<&lyra_s3::Schopnosti>| id(poradie_verzii_volby(&d, s, &JAZYKY_DABINGU, v));
    assert_eq!(p(V::Inteligentna, None), id(orchidea_tv::s3::poradie_verzii(&d, None)), "ako doteraz");
    assert_eq!(p(V::Inteligentna, None)[0], "vhd_cz", "dabing CZ");
    assert_eq!(p(V::Fhd, None), ["vfhd", "vhd_cz", "v4k", "vsd"], "FHD, potom HD pred 4K");
    assert_eq!(p(V::Hd, None), ["vhd_cz", "vfhd", "vsd", "v4k"], "HD, potom FHD (vyššie) pred SD");
    assert_eq!(p(V::Uhd, None), ["v4k", "vfhd", "vhd_cz", "vsd"]);
    // 4K, ktoré krabička neprehrá – najbližšia hrateľná
    let h264 = lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8);
    assert_eq!(p(V::Uhd, Some(&h264))[0], "vfhd");
    // kódy pre kartu, /api/nastavenia a Zapisovač
    for v in V::VSETKY {
        assert_eq!(V::z_kodu(v.kod()), Some(v));
    }
    assert_eq!(V::z_kodu(" Inteligentná "), Some(V::Inteligentna));
    assert_eq!(V::z_kodu("1080p"), Some(V::Fhd));
    assert_eq!(V::z_kodu("UHD"), Some(V::Uhd));
    assert_eq!(V::z_kodu("8k"), None);
    use orchidea_tv::s3::VolbaSerialov as S;
    assert_eq!(S::z_kodu("Vypnuté"), Some(S::Vypnute));
    assert_eq!(S::z_kodu("inteligentne"), Some(S::Inteligentne));
    assert_eq!(S::z_kodu("možno"), None);
}

/// **A247 (vlastník 12. 12. 11:41):** diel bez vlastného záberu aj pozadia ukáže obrázok celého seriálu – jedna
/// spoločná žiadosť (pozadie seriálu, záloha plagát), nie žiadosť za každý diel; diel s vlastným záberom má obrázok
/// seriálu ako zálohu, keď sa jeho záber nestiahne.
#[test]
fn a247_diel_bez_obrazka_ukaze_obrazok_serialu() {
    let mut d = DetailS3::novy(ukazka::detail_serialu_s3(), StupnicaTv::REFERENCNA);
    d.udalost(UdalostDetailuS3::Deti("s1".into(), ukazka::sezony_s3()));
    let json = r#"[{"id":"x1","kind":"episode","title":"Bez obrázka","series_id":"s1","season_number":2,
        "episode_number":1},{"id":"x2","kind":"episode","title":"Prázdny","series_id":"s1","season_number":2,
        "episode_number":2,"images":{"still":" "}},{"id":"x3","kind":"episode","title":"Vlastný","series_id":"s1",
        "season_number":2,"episode_number":3,"images":{"still":"/s/x3"}}]"#;
    let diely = lyra_s3::typy::rozober_deti(json.as_bytes()).expect("diely");
    assert_eq!(d.potrebne_deti(), vec!["s1x2".to_string()]);
    d.udalost(UdalostDetailuS3::Deti("s1x2".into(), diely));
    let z = d.potrebne_obrazky();
    let spolocne: Vec<_> = z.iter().filter(|z| z.id == "s1#diel-bez-obrazka").collect();
    assert_eq!(spolocne.len(), 1, "jedna spoločná žiadosť pre oba diely bez obrázka: {z:?}");
    assert_eq!(spolocne[0].odkaz, "/b/s1", "najprv pozadie seriálu (karta dielu je na šírku)");
    assert_eq!(spolocne[0].zalohy, vec!["/p/s1".to_string()], "potom plagát seriálu");
    assert!(!z.iter().any(|z| z.id == "x1" || z.id == "x2"), "diel bez obrázka sa sám nepýta");
    let x3 = z.iter().find(|z| z.id == "x3").expect("diel s vlastným záberom");
    assert_eq!(x3.odkaz, "/s/x3");
    assert_eq!(x3.zalohy, vec!["/b/s1".to_string(), "/p/s1".to_string()], "záloha – obrázok seriálu");
    assert!(d.potrebne_obrazky().is_empty(), "každý obrázok raz");
    // obrázok seriálu prišiel → diely bez obrázka sa prekreslia (karty ho ukážu)
    let akcia =
        d.udalost(UdalostDetailuS3::Obrazok("s1#diel-bez-obrazka".into(), ukazka::obrazok_s3(1, 320, 180)));
    assert!(matches!(akcia, AkciaS3::Prekresli(_)), "{akcia:?}");
    // H253: záber x3 prišiel prázdny (jednofarebný sivý) – karta ukáže spoločný obrázok seriálu, hostiteľ si
    // obrázky vypýta znova (raz)
    let sivy = orchidea_tv::s3::Plagat { body: vec![0x7F7F7F; 320 * 180], w: 320, h: 180 };
    assert!(
        orchidea_tv::s3::je_prazdny(&sivy) && !orchidea_tv::s3::je_prazdny(&ukazka::obrazok_s3(1, 320, 180))
    );
    let akcia = d.udalost(UdalostDetailuS3::Obrazok("x3".into(), sivy));
    assert!(matches!(akcia, AkciaS3::Prekresli(_)), "{akcia:?}");
    assert!(d.znova_ziadosti() && !d.znova_ziadosti(), "raz");
    d.zabudni_ziadosti();
    assert!(!d.potrebne_obrazky().iter().any(|z| z.id == "x3"), "prázdny záber sa nepýta znova");
}

/// **H238 (vlastník 11. 12.: „vo vnútri filmu musí byť vidieť na jednej obrazovke všetko, aby som nemusel rolovať
/// dole“):** detail filmu aj seriálu na 1080p **bez posúvania** pri bežnom písme – na referenčnom 50″ aj na 43″ (02)
/// vrátane radu verzií; každý prvok dosiahnuteľný ovládačom bez posunu stránky. Písmo detailu je polovičné, plagát
/// vľavo ostáva veľký, fotky hercov majú veľkosť plagátu Domova S3.
#[test]
fn h238_detail_na_jednu_obrazovku() {
    let dno = 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y;
    for (meno, st) in [("50″", StupnicaTv::REFERENCNA), ("43″ (02)", stupnica(VelkostPisma::Bezne))] {
        for (druh, d0) in [("film", film(st)), ("seriál", serial(st))] {
            println!(
                "H238|{meno}|{druh}|spodok {:.0}|text {}|popis {}|titul {}",
                d0.spodok_stranky(),
                d0.stupnica().text.velkost,
                d0.stupnica().popis.velkost,
                d0.stupnica().titul.velkost
            );
            assert!(
                d0.spodok_stranky() <= dno + 0.5,
                "{meno} {druh}: spodok {} > {dno}",
                d0.spodok_stranky()
            );
            assert_eq!(d0.posun_stranky(), 0.0);
            // polovičné písmo (na celé 2 body)
            assert!(d0.stupnica().text.velkost <= (st.text.velkost / 2.0 / 2.0).round() * 2.0 + 1e-3);
            assert!(d0.stupnica().titul.velkost <= (st.titul.velkost / 2.0 / 2.0).round() * 2.0 + 1e-3);
            let mut videne = BTreeSet::new();
            // v zásobníku len postupnosti klávesov, nie kópie detailu s obrázkami (pozadie 1920 × 1080, plagát,
            // fotky hercov) – kópie pre každý stav vzali na x86-64 517 MB a proces na ARMv6 s 512 MB skončil bez
            // hlásenia (CI 748545d, f47fe1b); stav sa zopakuje z `d0` v rovnakom poradí, skúša sa to isté
            let mut front: Vec<Vec<Kluc>> = vec![Vec::new()];
            while let Some(cesta) = front.pop() {
                let mut d = d0.clone();
                for &k in &cesta {
                    kluc(&mut d, k);
                }
                let Some(z) = d.zameranie() else { continue };
                if !videne.insert(format!("{z:?} {}", d.vybrana_sezona().unwrap_or_default())) {
                    continue;
                }
                assert_eq!(d.posun_stranky(), 0.0, "{meno} {druh} {z:?}: stránka sa posunula");
                let o = d.zamerany_prvok().unwrap();
                assert!(v_bezpecnej_ploche(o.x, o.y, o.w, o.h), "{meno} {druh} {z:?}: {o:?}");
                for k in [Kluc::Hore, Kluc::Dole, Kluc::Vlavo, Kluc::Vpravo] {
                    let mut c2 = cesta.clone();
                    c2.push(k);
                    front.push(c2);
                }
            }
            if druh == "film" {
                assert!(videne.iter().any(|z| z.contains("Verzie")), "{meno}: rad verzií");
            }
        }
    }
}

/// **H238:** pri najväčšom písme sa vynechá najmenej dôležité – opis sa skráti (aj celý), stránka sa posunie len
/// vtedy, keď sa nezmestí ani bez opisu; tlačidlá sú vždy na prvej obrazovke.
#[test]
fn h238_najvacsie_pismo_skrati_opis() {
    let st = stupnica(VelkostPisma::Najvacsie);
    for d in [film(st), serial(st)] {
        println!(
            "H238|najväčšie|spodok {:.0}|{:?}|{:?}",
            d.spodok_stranky(),
            d.zameranie(),
            d.zamerany_prvok()
        );
        assert_eq!(d.posun_stranky(), 0.0);
        let o = d.zamerany_prvok().unwrap();
        assert!(v_bezpecnej_ploche(o.x, o.y, o.w, o.h));
    }
}

/// Hostiteľ s obrázkom podľa id (nie podľa poradia žiadosti) – rovnaké obrázky aj po opätovnej žiadosti.
fn obsluz_podla_id(d: &mut DetailS3) {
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
        for z in obr {
            let w = z.sirka as usize;
            let n = z.id.bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize)) % 97;
            d.udalost(UdalostDetailuS3::Obrazok(z.id, ukazka::obrazok_s3(n, w, w * 9 / 16)));
        }
    }
}

/// **Pamäť (vlastník 13. 12.):** detail hlboko v zásobníku Späť zahodí obrázky; po návrate si ich vypýta znova a obraz
/// je bod po bode ako pred uvoľnením (zameranie, sezóna a posuny ostávajú).
#[test]
fn uvolni_obrazky_a_po_navrate_rovnaky_obraz() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let st = stupnica(VelkostPisma::Bezne);
    for (druh, polozka) in [("film", ukazka::detail_filmu_s3()), ("seriál", ukazka::detail_serialu_s3())] {
        let mut d = DetailS3::novy(polozka, st);
        obsluz_podla_id(&mut d);
        // rad dielov / hercov – aj ich obrázky
        for k in [Kluc::Dole, Kluc::Dole, Kluc::Vpravo] {
            d.udalost(UdalostDetailuS3::Kluc(k));
            obsluz_podla_id(&mut d);
        }
        let pred = d.kresli(&v, 1.0).p;
        let bajty = d.bajty_obrazkov();
        let zameranie = d.zameranie();
        assert!(bajty > 8 << 20, "{druh}: pozadie a zložené pozadie 1080p ({bajty} B)");
        d.uvolni_obrazky();
        assert_eq!(d.bajty_obrazkov(), 0, "{druh}");
        assert_eq!(d.zameranie(), zameranie, "{druh}: zameranie ostáva");
        d.uvolni_obrazky();
        assert_eq!(d.bajty_obrazkov(), 0, "{druh}: druhé uvoľnenie nič nemení");
        obsluz_podla_id(&mut d);
        let po = d.kresli(&v, 1.0).p;
        assert!(pred == po, "{druh}: obraz po opätovnom načítaní iný");
        assert_eq!(d.bajty_obrazkov(), bajty, "{druh}");
    }
}

/// **H322 („H.264 vydanie 2005“):** verzia H.264 s profilom mimo Baseline, Main a High (High 10, High 4:2:2, Stereo
/// High …, aj číslom 110) alebo s HDR je na krabičke neprehrateľná s dôvodom `s3.nehratelne.h264` (okno ponúkne inú
/// verziu); High (aj „High@L4.1“), Main, Constrained Baseline a neznáme meno áno (rozhodne prehrávač podľa SPS).
/// Automatický výber dá hrateľnú verziu FHD pred verziou mimo rozsahu.
#[test]
fn h322_h264_mimo_rozsahu_dovod() {
    let verzia = |id: &str, profil: &str, hdr: &str| {
        format!(
            r#"{{"id":"{id}","resolution_class":"1080p","streams":[{{"index":0,"kind":"video","codec":"h264",
              "profile":"{profil}","width":1920,"height":1080,"bit_depth":8,"hdr_formats":[{hdr}]}}]}}"#
        )
    };
    let verzie = [
        verzia("v10", "High 10", ""),
        verzia("v3d", "Stereo High", ""),
        verzia("v422", "High 4:2:2", ""),
        verzia("vcislo", "110", ""),
        verzia("vpq", "High", r#""hdr10""#),
        verzia("vhigh", "High@L4.1", ""),
        verzia("vmain", "Main", r#""sdr""#),
        verzia("vcb", "Constrained Baseline", ""),
        verzia("vnezname", "AVC Profil X", ""),
    ];
    let d = lyra_s3::typy::rozober_detail(
        format!(r#"{{"id":"f1","kind":"movie","title":"F","versions":[{}]}}"#, verzie.join(",")).as_bytes(),
    )
    .unwrap();
    let s = lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8);
    let dovod = |i: usize| orchidea_tv::s3::dovod_nehratelnej(&d.verzie[i], &s);
    for i in 0..5 {
        assert_eq!(dovod(i), Some("s3.nehratelne.h264"), "{}", d.verzie[i].id);
    }
    for i in 5..9 {
        assert_eq!(dovod(i), None, "{}", d.verzie[i].id);
    }
    let a = orchidea_tv::s3::verzia_automaticky(&d);
    assert!(a.is_some());
    let poradie = orchidea_tv::s3::poradie_verzii(&d, Some(&s));
    assert!(poradie[0] >= 5, "najprv hrateľná verzia: {:?}", d.verzie[poradie[0]].id);
    assert!(!orchidea_tv::texty::text(Jazyk::Sk, "s3.nehratelne.h264").is_empty());
}

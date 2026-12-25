//! H202 (skúška vlastníka 10. 12. 2026 na 02 X96, 19:14–20:03): **Mriežka v dvoch stĺpcoch** s názvom práve
//! vysielanej relácie; **Obľúbené stanice a Obľúbené filmy a seriály zvlášť** v ľavom menu IPTV (☰ = Ponuka pridá
//! a odoberie, ★ hneď, obľúbené stanice podľa čísla); **panel stanice po prepnutí** (číslo, meno, logo, relácia –
//! čitateľný v každej téme, rozpísané číslo má prednosť). Mená staníc a titulov sú vymyslené.

use orchidea_tv::Kluc;
use orchidea_tv::iptv::{
    CastIptv, CisloStanice, DetailVod, DruhVod, KATEGORIA_OBLUBENYCH, KategoriaStanic, KategoriaVod,
    OdozvaStanic, PanelStanice, PolozkaKategorii, PolozkaVod, PrikazDetailuVod, PrikazStanic, RelaciaZoznamu,
    RozpisaneCislo, SkupinaZoznamu, StanicaZoznamu, UdajeDetailuVod, UdajeStanic, UdajeVod,
    UdalostDetailuVod, UdalostStanic, UdalostVod, ZalozkaOblubenych, ZiadostVod, ZivaTv, ZonaZivej,
    ziadost_oblubenych,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::Plagat;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Kreslic, Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, VIANOCNE};

const TERAZ: i64 = 1_796_416_200;

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

fn udaje() -> UdajeStanic {
    UdajeStanic {
        zdroj: "Domáca IPTV".into(),
        skupiny: vec![SkupinaZoznamu { meno: "Všetko".into(), pocet: 40 }],
        stanice: (0..40)
            .map(|i| StanicaZoznamu {
                cislo: 100 - i as u32,
                meno: format!("Lúka {}", i + 1),
                skupina: Some("Všetko".into()),
                logo: true,
                archiv: false,
            })
            .collect(),
        // pridané v poradí 5, 1, 20 – čísla 95, 99, 80
        oblubene: vec![5, 1, 20],
        posledna: None,
        vod: true,
        menu_rozbalene: false,
        historia: Vec::new(),
        oblubene_vod: vec![(DruhVod::Serialy, 7), (DruhVod::Filmy, 102)],
    }
}

fn udaje_vod() -> UdajeVod {
    UdajeVod {
        zdroj: "Domáca IPTV".into(),
        kategorie_filmov: vec![KategoriaVod { id: "1".into(), meno: "Rozprávky".into() }],
        kategorie_serialov: vec![KategoriaVod { id: "2".into(), meno: "Detektívky".into() }],
    }
}

fn k(o: &mut ZivaTv, kl: Kluc) -> OdozvaStanic {
    o.udalost(UdalostStanic::Kluc(kl))
}

fn do_menu_na(o: &mut ZivaTv, c: CastIptv) {
    for _ in 0..20 {
        if o.zameranie().0 == ZonaZivej::Menu {
            break;
        }
        k(o, Kluc::Vlavo);
    }
    k(o, Kluc::Zaciatok);
    while o.menu().zamerana() != Some(c) {
        assert!(o.menu().zamerana().is_some(), "{c:?} v menu nie je");
        k(o, Kluc::Dole);
    }
}

fn vzhlad() -> Vzhlad<'static> {
    Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }
}

fn polozky(druh: DruhVod) -> Vec<PolozkaVod> {
    let (p, z) = if druh == DruhVod::Filmy { ("Film", 100) } else { ("Seriál", 5) };
    (0..6)
        .map(|i| PolozkaVod { id: z + i, meno: format!("{p} {i}"), rok: Some(2020), plagat: false })
        .collect()
}

/// Vlastník 10. 12. 19:14: „zobrazenie Mriežka: stanice v 2 stĺpcoch; pri súčasnom písme vojde aj názov práve
/// vysielaného programu“. Riadky ostávajú v jednom stĺpci; pohyb ◀ ▶ medzi stĺpcami, ◀ v prvom do kategórií.
#[test]
fn mriezka_v_dvoch_stlpcoch_s_reláciou() {
    let mut o = ZivaTv::nova(stupnica(VelkostPisma::Bezne), UdajeStanic { oblubene: vec![], ..udaje() });
    let (s, r) = o.rozmer_mriezky();
    assert!(s == 2 && r >= 8, "Mriežka pri Bežnom písme: {s} × {r}");
    o.udalost(UdalostStanic::Cas { teraz: TERAZ, posun_s: 3600 });
    for i in o.potrebny_program() {
        let teraz =
            RelaciaZoznamu { nazov: format!("Večerník {i}"), od: TERAZ - 600, koniec: Some(TERAZ + 600) };
        o.udalost(UdalostStanic::Program { stanica: i, teraz: Some(teraz), dalej: None });
    }
    merat_kontrast(true);
    let mut kr = o.kresli(&vzhlad(), 1.0);
    merat_kontrast(false);
    let m: Vec<Meranie> = kr.merania.take().unwrap_or_default();
    // názov relácie pri stanici v ľavom aj v pravom stĺpci (bez času – ten je v Riadkoch)
    for i in [0, 1] {
        assert!(m.iter().any(|x| x.co == format!("Večerník {i}")), "relácia stanice {i} na karte");
    }
    let x0 = m.iter().find(|x| x.co == "Večerník 0").unwrap().x;
    let x1 = m.iter().find(|x| x.co == "Večerník 1").unwrap().x;
    assert!(x1 > x0 + 300.0, "druhý stĺpec vpravo: {x0} {x1}");
    // pohyb: ▶ do druhého stĺpca, ▼ o rad (2 stanice), ◀ späť, ◀ v prvom stĺpci do kategórií
    k(&mut o, Kluc::Zaciatok);
    k(&mut o, Kluc::Vpravo);
    assert_eq!(o.zameranie().1, Some(1));
    k(&mut o, Kluc::Dole);
    assert_eq!(o.zameranie().1, Some(3));
    k(&mut o, Kluc::Vlavo);
    k(&mut o, Kluc::Vlavo);
    assert_eq!(o.zameranie().0, ZonaZivej::Kategorie);
    // Riadky: jeden stĺpec
    o.nastav_riadky(true);
    assert_eq!(o.rozmer_mriezky().0, 1);
    // pri každej veľkosti písma aspoň jeden stĺpec a tri rady; logo 2 : 1 vo výške karty
    for vp in VelkostPisma::VSETKY {
        let o = ZivaTv::nova(stupnica(vp), udaje());
        let (s, r) = o.rozmer_mriezky();
        assert!((1..=2).contains(&s) && r >= 3, "{}: {s} × {r}", vp.text());
        let (lw, lh) = o.rozmer_loga();
        assert!((lw - 2.0 * lh).abs() < 0.01 && lh > 30.0, "{}: logo {lw} × {lh}", vp.text());
    }
}

/// Vlastník 10. 12. 19:59: živé stanice a filmy či seriály v Obľúbených zvlášť – v menu Obľúbené stanice a Obľúbené
/// filmy a seriály (vzhľad a poradie blokov ostávajú: Živá TV · Filmy · Seriály | Hľadať · … · História | Zdroje).
/// Obľúbené stanice podľa čísla (CH± v nich ide po číslach); ☰ pridá a odoberie, ★ hneď.
#[test]
fn oblubene_stanice_zvlast_podla_cisla() {
    let mut o = ZivaTv::nova(stupnica(VelkostPisma::Bezne), udaje());
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Oblubene);
    assert_eq!(o.stanice(), [20, 5, 1], "podľa čísla: 80, 95, 99 (pridané 95, 99, 80)");
    do_menu_na(&mut o, CastIptv::ZivaTv);
    let mut poradie = Vec::new();
    k(&mut o, Kluc::Zaciatok);
    while let Some(c) = o.menu().zamerana() {
        if poradie.last() == Some(&c) {
            break;
        }
        poradie.push(c);
        k(&mut o, Kluc::Dole);
    }
    assert_eq!(
        poradie,
        [
            CastIptv::ZivaTv,
            CastIptv::Filmy,
            CastIptv::Serialy,
            CastIptv::Hladat,
            CastIptv::Oblubene,
            CastIptv::Historia,
            CastIptv::Zdroje
        ]
    );
    // ☰ na stanici v mriežke Všetky: pridá (★ hneď – prekreslenie), v Obľúbených podľa čísla
    do_menu_na(&mut o, CastIptv::ZivaTv);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Vsetky);
    k(&mut o, Kluc::Vpravo);
    k(&mut o, Kluc::Vpravo);
    k(&mut o, Kluc::Zaciatok);
    k(&mut o, Kluc::Dole);
    let z = o.zameranie().1.unwrap();
    assert_eq!(z, 2);
    let od = k(&mut o, Kluc::Ponuka);
    assert_eq!(od.prikaz, Some(PrikazStanic::Oblubena(2, true)));
    assert!(od.prekresli.is_some(), "★ hneď");
    assert_eq!(o.casti_prekreslenia().len(), 2, "H205 d10: len karta a stĺpec kategórií");
    // výrezy bod po bode ako celé kreslenie
    let v = vzhlad();
    let cela = o.kresli(&v, 1.0).p;
    for (c, p) in o.kresli_casti(&v, 1.0, o.casti_prekreslenia(), true) {
        let (x0, y0) = (c.x.round() as usize, c.y.round() as usize);
        for y in 0..p.vyska {
            for x in 0..p.sirka {
                assert_eq!(p.body[y * p.sirka + x], cela.body[(y0 + y) * cela.sirka + x0 + x], "bod {x},{y}");
            }
        }
    }
    // H452: Obľúbené – záložky Filmy · Seriály · TV (obľúbený film a seriál sú – otvorí sa Filmy), TV tretia
    do_menu_na(&mut o, CastIptv::Oblubene);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.zalozka_oblubenych(), Some(ZalozkaOblubenych::Filmy));
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.zalozka_oblubenych(), Some(ZalozkaOblubenych::Tv));
    assert_eq!(o.stanice(), [20, 5, 2, 1], "98 medzi 95 a 99");
}

/// Obľúbené filmy a seriály: ☰ na plagáte (Filmy) pridá, v Obľúbených filmoch a seriáloch v stĺpci len Obľúbené
/// filmy · Obľúbené seriály; zoznam sa pýta hostiteľa ([`KATEGORIA_OBLUBENYCH`]); odobratý titul hneď zmizne.
#[test]
fn oblubene_filmy_a_serialy_zvlast() {
    let mut o = ZivaTv::nova(stupnica(VelkostPisma::Bezne), udaje());
    o.nastav_vod_udaje(udaje_vod());
    // Filmy, Všetky: ☰ pridá film 101 (★ na karte), druhé ☰ ho odoberie
    do_menu_na(&mut o, CastIptv::Filmy);
    k(&mut o, Kluc::Ok);
    let z = o.vod_mut().unwrap().potrebne_polozky().unwrap();
    assert_eq!(z, ZiadostVod { druh: DruhVod::Filmy, kategoria: None });
    o.vod_udalost(UdalostVod::Polozky { ziadost: z, polozky: polozky(DruhVod::Filmy) });
    k(&mut o, Kluc::Vpravo);
    assert_eq!(o.zameranie().0, ZonaZivej::Mriezka);
    k(&mut o, Kluc::Vpravo);
    let od = k(&mut o, Kluc::Ponuka);
    assert_eq!(od.prikaz, Some(PrikazStanic::VodOblubeny(DruhVod::Filmy, 101, true)));
    assert!(od.prekresli.is_some());
    assert!(o.vod().unwrap().je_oblubeny(DruhVod::Filmy, 101));
    assert_eq!(o.oblubene_vod(), [(DruhVod::Serialy, 7), (DruhVod::Filmy, 102), (DruhVod::Filmy, 101)]);
    // H452: Obľúbené – v stĺpci záložky Filmy · Seriály · TV, filmy pýta hostiteľa
    do_menu_na(&mut o, CastIptv::Oblubene);
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, None, "kategórie VOD už sú");
    assert_eq!(o.menu().aktivna(), CastIptv::Oblubene);
    assert_eq!(
        o.zalozky_oblubenych(),
        [ZalozkaOblubenych::Filmy, ZalozkaOblubenych::Serialy, ZalozkaOblubenych::Tv]
    );
    assert_eq!(o.zalozka_oblubenych(), Some(ZalozkaOblubenych::Filmy));
    assert!(o.vod().unwrap().len_oblubene());
    let kn = o.vod_mut().unwrap();
    assert_eq!(kn.pocet_polozky(PolozkaKategorii::Oblubene(DruhVod::Filmy)), Some(2));
    assert_eq!(kn.pocet_polozky(PolozkaKategorii::Oblubene(DruhVod::Serialy)), Some(1));
    let z = kn.potrebne_polozky().unwrap();
    assert_eq!(z, ziadost_oblubenych(DruhVod::Filmy));
    assert_eq!(z.kategoria.as_deref(), Some(KATEGORIA_OBLUBENYCH));
    let fav: Vec<PolozkaVod> =
        polozky(DruhVod::Filmy).into_iter().filter(|p| [101, 102].contains(&p.id)).collect();
    o.vod_udalost(UdalostVod::Polozky { ziadost: z, polozky: fav });
    assert_eq!(o.vod().unwrap().pocet_titulov(), Some(2));
    // ☰ v Obľúbených odoberie – titul hneď zmizne, počet v stĺpci sa zmení
    k(&mut o, Kluc::Vpravo);
    assert_eq!(o.zameranie().0, ZonaZivej::Mriezka);
    let od = k(&mut o, Kluc::Ponuka);
    assert!(matches!(od.prikaz, Some(PrikazStanic::VodOblubeny(DruhVod::Filmy, _, false))));
    assert_eq!(o.vod().unwrap().pocet_titulov(), Some(1));
    k(&mut o, Kluc::Ponuka);
    assert_eq!(o.vod().unwrap().pocet_titulov(), Some(0));
    assert_eq!(o.zameranie().0, ZonaZivej::Kategorie, "prázdne obľúbené – zameranie do stĺpca");
    // Obľúbené seriály v stĺpci: iný druh, žiadosť o obľúbené seriály
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.vod().unwrap().druh(), DruhVod::Serialy);
    assert_eq!(o.vod_mut().unwrap().potrebne_polozky(), Some(ziadost_oblubenych(DruhVod::Serialy)));
    // Filmy z menu: kategórie zdroja (Hľadať, Všetky, …) – bez obľúbených v stĺpci
    do_menu_na(&mut o, CastIptv::Filmy);
    k(&mut o, Kluc::Ok);
    assert!(!o.vod().unwrap().len_oblubene());
    assert!(!o.vod_kategorie().iter().any(|p| matches!(p, PolozkaKategorii::Oblubene(_))));
    // hostiteľ (nový zoznam z karty) – ★ podľa neho
    assert!(o.nastav_oblubene_vod(vec![(DruhVod::Filmy, 104)]).is_some());
    assert!(o.vod().unwrap().je_oblubeny(DruhVod::Filmy, 104));
    assert!(!o.vod().unwrap().je_oblubeny(DruhVod::Filmy, 101));
}

fn panel(logo: bool, relacia: bool) -> PanelStanice {
    PanelStanice {
        cislo: 61,
        meno: "Lúka jedna HD".into(),
        relacia: relacia.then(|| "Večerné správy a počasie".into()),
        logo: logo.then(|| Plagat { body: vec![0xFFFFFFFF; 120 * 60], w: 120, h: 60 }),
    }
}

/// Vlastník 10. 12. 19:59: po prepnutí na chvíľu číslo a meno stanice (zladené s logom, ako v iných programoch
/// IPTV) – vpravo hore v bezpečnej ploche, kontrast textu v každej téme; písané číslo má prednosť.
#[test]
fn panel_stanice_po_prepnuti() {
    let st = StupnicaTv::REFERENCNA;
    let mut c = CisloStanice::nove(st);
    let o = c.nastav_stanicu(Some(panel(true, true))).expect("panel sa ukáže");
    assert!(o.x + o.w <= 1920.0 && o.y >= 0.0 && o.x > 960.0 - 60.0, "vpravo hore: {o:?}");
    assert_eq!(c.nastav_stanicu(Some(panel(true, true))), None, "bez zmeny nič");
    // písané číslo má prednosť; panel stanice pod ním nič neprekreslí
    assert!(c.nastav(Some(RozpisaneCislo { cislo: 6, cislic: 1, meno: None })).is_some());
    assert_eq!(c.nastav_stanicu(Some(panel(false, true))), None);
    assert!(c.nastav(None).is_some(), "po čísle zasa panel stanice");
    assert!(c.nastav_stanicu(None).is_some());
    assert_eq!(c.oblast(), None);
    for (logo, relacia) in [(true, true), (true, false), (false, true), (false, false)] {
        // aj vianočný vzhľad (vlastník: kontrast „aj vo vianočnej téme“)
        for tema in TEMY.iter().chain(VIANOCNE.iter()) {
            let v = Vzhlad { tema, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
            let mut c = CisloStanice::nove(st);
            c.nastav_stanicu(Some(panel(logo, relacia)));
            merat_kontrast(true);
            let mut kr = Kreslic::novy(1920.0, 1080.0, 1.0, 0);
            c.kresli_do(&mut kr, &v);
            merat_kontrast(false);
            let m: Vec<Meranie> = kr.merania.take().unwrap_or_default();
            let hlavny = m.iter().find(|x| x.co == "61 · Lúka jedna HD").expect("číslo a meno");
            assert!(
                hlavny.x >= TV_OKRAJ_BEZ_OREZANIA_X && hlavny.y >= TV_OKRAJ_BEZ_OREZANIA_Y - 1.0,
                "{}: v bezpečnej ploche",
                tema.meno
            );
            assert_eq!(m.iter().any(|x| x.co == "Večerné správy a počasie"), relacia);
            // H237: relácia jemne menšia ako meno stanice (TV 20 a 28 bodov)
            if let Some(r) = m.iter().find(|x| x.co == "Večerné správy a počasie") {
                assert!(
                    r.velkost < hlavny.velkost && r.velkost >= hlavny.velkost * 0.6,
                    "{} {}",
                    r.velkost,
                    hlavny.velkost
                );
                assert_eq!(r.velkost, orchidea_tv::iptv::rez_relacie(&st).velkost);
            }
            for x in m.iter().filter(|x| !x.co.trim().is_empty()) {
                if let Some(min) = pozadovany_kontrast(tema, x, true) {
                    assert!(x.najmensi + 1e-6 >= min, "{}: „{}“ kontrast {:.2}", tema.meno, x.co, x.najmensi);
                }
            }
        }
    }
}

/// Detail filmu: ☰ pridá do Obľúbených filmov a seriálov a odoberie (★ pred riadkom údajov, nápoveda pri Prehrať);
/// bez údaja od hostiteľa (detail doplnku) ☰ nič nerobí.
#[test]
fn oblubeny_v_detaile() {
    let u = UdajeDetailuVod { nazov: "Prvý sneh".into(), rok: Some(2020), ..UdajeDetailuVod::default() };
    let mut d = DetailVod::novy(StupnicaTv::REFERENCNA, u);
    let ponuka = |d: &mut DetailVod| d.udalost(UdalostDetailuVod::Kluc(Kluc::Ponuka));
    assert_eq!(ponuka(&mut d).prikaz, None, "hostiteľ obľúbené nevedie");
    d.nastav_oblubeny(Some(false));
    let o = ponuka(&mut d);
    assert_eq!(o.prikaz, Some(PrikazDetailuVod::Oblubeny(true)));
    assert!(o.prekresli.is_some(), "★ hneď");
    assert_eq!(d.oblubeny(), Some(true));
    merat_kontrast(true);
    let mut kr = d.kresli(&vzhlad(), 1.0);
    merat_kontrast(false);
    let m: Vec<Meranie> = kr.merania.take().unwrap_or_default();
    assert!(m.iter().any(|x| x.ikona), "★ pri obľúbenom");
    for x in &m {
        if let Some(min) = pozadovany_kontrast(&NOC, x, true) {
            assert!(x.najmensi + 1e-6 >= min, "„{}“ kontrast {:.2}", x.co, x.najmensi);
        }
    }
    assert!(m.iter().any(|x| x.co == "V Obľúbených – Ponuka (tri čiarky) odoberie"), "nápoveda");
    assert_eq!(ponuka(&mut d).prikaz, Some(PrikazDetailuVod::Oblubeny(false)));
}

/// **H452** (vlastník 25. 12., 02 X96: „stredný pruh s podkategóriami orezáva názvy“): v ľavom menu jedna položka
/// Obľúbené, v stĺpci záložky Filmy · Seriály · TV; náhľad záložky po pokoji, Späť v záložke Filmy len do menu,
/// iná časť menu vráti kategórie; zdroj bez VOD má len TV; menu s názvami je užšie a stĺpec kategórií širší.
#[test]
fn h452_oblubene_so_zalozkami() {
    let st = stupnica(VelkostPisma::Bezne);
    let mut o = ZivaTv::nova(st, udaje());
    o.nastav_vod_udaje(udaje_vod());
    // štart: Živá TV s kategóriou Obľúbené v stĺpci (kategória patrí Živej TV, časť Obľúbené so záložkami nie)
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Oblubene);
    assert_eq!(o.zalozka_oblubenych(), None);
    assert_eq!(o.menu().aktivna(), CastIptv::ZivaTv);
    do_menu_na(&mut o, CastIptv::Oblubene);
    // náhľad z menu (pokoj): Obľúbené na obrazovke, zameranie ostane v menu
    o.udalost(UdalostStanic::Pokoj);
    assert_eq!(
        o.zalozka_oblubenych(),
        Some(ZalozkaOblubenych::Filmy),
        "prvá neprázdna v poradí Filmy · Seriály · TV"
    );
    assert_eq!(o.zameranie().0, ZonaZivej::Menu);
    assert_eq!(o.menu().aktivna(), CastIptv::Oblubene);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.zameranie().0, ZonaZivej::Kategorie);
    // šípka na TV a pokoj – obľúbené stanice hneď, zameranie v stĺpci
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Dole);
    assert!(o.potrebny_pokoj().is_some());
    o.udalost(UdalostStanic::Pokoj);
    assert_eq!(o.zalozka_oblubenych(), Some(ZalozkaOblubenych::Tv));
    assert_eq!(o.stanice(), [20, 5, 1]);
    assert_eq!(o.zameranie().0, ZonaZivej::Kategorie);
    assert_eq!(o.potrebny_pokoj(), None);
    // Seriály cez OK – knižnica len s obľúbenými seriálmi
    k(&mut o, Kluc::Hore);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.zalozka_oblubenych(), Some(ZalozkaOblubenych::Serialy));
    assert!(o.vod().unwrap().len_oblubene());
    // Späť – do menu, obsah ostane; Obľúbené sa znova otvoria na naposledy vybranej záložke
    k(&mut o, Kluc::Spat);
    assert_eq!(o.zameranie().0, ZonaZivej::Menu);
    assert_eq!(o.zalozka_oblubenych(), Some(ZalozkaOblubenych::Serialy));
    // iná časť menu – stĺpec s kategóriami staníc, Obľúbené preč
    do_menu_na(&mut o, CastIptv::ZivaTv);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.zalozka_oblubenych(), None);
    assert!(o.kategorie().contains(&KategoriaStanic::Vsetky));
    do_menu_na(&mut o, CastIptv::Oblubene);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.zalozka_oblubenych(), Some(ZalozkaOblubenych::Serialy), "naposledy vybraná");
    // nový zoznam staníc (obnova zo siete) Obľúbené nechá
    o.vymen_udaje(udaje());
    assert_eq!(o.zalozka_oblubenych(), Some(ZalozkaOblubenych::Serialy));
    // zdroj bez VOD (zoznam M3U): len TV
    let mut m3u = ZivaTv::nova(st, UdajeStanic { vod: false, oblubene_vod: Vec::new(), ..udaje() });
    assert_eq!(m3u.zalozky_oblubenych(), [ZalozkaOblubenych::Tv]);
    do_menu_na(&mut m3u, CastIptv::Oblubene);
    k(&mut m3u, Kluc::Ok);
    assert_eq!(m3u.zalozka_oblubenych(), Some(ZalozkaOblubenych::Tv));
    assert_eq!(m3u.aktivna_kategoria(), KategoriaStanic::Oblubene);
    // užšie menu s názvami, širší stĺpec kategórií
    let menu = orchidea_tv::iptv::menu_iptv(st, CastIptv::ZivaTv, true);
    assert!(
        ZivaTv::sirka_stlpca(&st) > orchidea_tv::stlpec_kategorii::StlpecKategorii::odporucana_sirka(&st)
    );
    assert!(menu.sirka_s_nazvami() < 1920.0 * 0.3);
}

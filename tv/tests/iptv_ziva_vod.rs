//! H120 (vlastník 8. 12. 2026 na 02 X96, body 20 a 24): **Filmy a Seriály v Živej TV bez OK a bez prechodu do inej
//! obrazovky** – náhľad z ľavého menu nechá tú istú obrazovku, stĺpec kategórií sa hneď zmení na kategórie VOD
//! (z pamäte hostiteľa), vpravo mriežka plagátov; náhľad späť na Živú TV aj po Obľúbených; kratší pokoj; logo a
//! program prekreslia len kartu stanice; čas kroku v zozname 400 staníc s logami a programom.

use orchidea_tv::Kluc;
use orchidea_tv::iptv::{
    CastIptv, DruhVod, KategoriaStanic, KategoriaVod, OdozvaStanic, PolozkaKategorii, PolozkaVod,
    PrikazStanic, RelaciaZoznamu, SkupinaZoznamu, StanicaZoznamu, UdajeStanic, UdajeVod, UdalostStanic,
    UdalostVod, ZiadostVod, ZivaTv, ZonaZivej,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::navigacia::Obdlznik;
use orchidea_tv::s3::Plagat;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

const TERAZ: i64 = 1_796_416_200;

fn stupnica() -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne))
}

fn udaje(n: usize) -> UdajeStanic {
    let skupiny = ["Správy", "Šport", "Filmy", "Deti"];
    UdajeStanic {
        zdroj: "Domáca IPTV".into(),
        skupiny: skupiny.iter().map(|s| SkupinaZoznamu { meno: (*s).into(), pocet: n / 4 }).collect(),
        stanice: (0..n)
            .map(|i| StanicaZoznamu {
                cislo: i as u32 + 1,
                meno: format!("Stanica {}", i + 1),
                skupina: Some(skupiny[i % 4].into()),
                logo: true,
                archiv: i % 5 == 0,
            })
            .collect(),
        oblubene: vec![3, 10],
        posledna: Some(10),
        vod: true,
        menu_rozbalene: false,
        historia: vec![2, 5],
        oblubene_vod: Vec::new(),
    }
}

/// Kategórie VOD ako pri zdroji Xtream zo skúšky vlastníka: 29 filmových, 32 seriálových.
fn udaje_vod() -> UdajeVod {
    let kat = |p: &str, n: usize| {
        (0..n).map(|i| KategoriaVod { id: format!("{p}{i}"), meno: format!("{p} kategória {i}") }).collect()
    };
    UdajeVod {
        zdroj: "Domáca IPTV".into(), kategorie_filmov: kat("F", 29), kategorie_serialov: kat("S", 32)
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
    assert_eq!(o.zameranie().0, ZonaZivej::Menu);
    for _ in 0..10 {
        if o.menu().zamerana() == Some(c) {
            return;
        }
        k(o, Kluc::Zaciatok);
        while o.menu().zamerana() != Some(c) && o.menu().zamerana().is_some() {
            k(o, Kluc::Dole);
        }
    }
    assert_eq!(o.menu().zamerana(), Some(c));
}

fn vzhlad() -> Vzhlad<'static> {
    Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }
}

fn logo(i: usize) -> Plagat {
    let (w, h) = if i.is_multiple_of(2) { (160, 80) } else { (64, 64) };
    Plagat {
        body: (0..w * h).map(|p| if (p / w + p % w) % 16 < 8 { 0xE04040 } else { 0xF0F0F0 }).collect(),
        w,
        h,
    }
}

/// Odpovie programom a logami na všetko, čo obrazovka pýta (ako hostiteľ).
fn odpovedz(o: &mut ZivaTv) {
    o.udalost(UdalostStanic::Cas { teraz: TERAZ, posun_s: 3600 });
    for i in o.potrebny_program() {
        let teraz = Some(RelaciaZoznamu {
            nazov: format!("Relácia {i}"),
            od: TERAZ - 900,
            koniec: Some(TERAZ + 1800),
        });
        o.udalost(UdalostStanic::Program { stanica: i, teraz, dalej: None });
    }
    for i in o.potrebne_loga() {
        o.udalost(UdalostStanic::Logo(i, logo(i)));
    }
}

fn polozky(n: u64) -> Vec<PolozkaVod> {
    (0..n)
        .map(|i| PolozkaVod {
            id: 100 + i,
            meno: format!("Film {i}"),
            rok: Some(2000 + i as u32),
            plagat: true,
        })
        .collect()
}

/// Bod 20: náhľad Filmov a Seriálov – tá istá obrazovka, v stĺpci hneď kategórie VOD z pamäte (bez príkazu
/// hostiteľovi), zameranie ostáva v menu, aktívna časť menu = Filmy; späť na Živú TV náhľadom.
#[test]
fn h120_filmy_a_serialy_v_druhom_menu_bez_ok() {
    let mut o = ZivaTv::nova(stupnica(), udaje(60));
    o.nastav_vod_udaje(udaje_vod());
    assert!(o.vod().is_none(), "kategórie VOD sú len v pamäti obrazovky");
    do_menu_na(&mut o, CastIptv::Filmy);
    let ms = o.potrebny_pokoj().expect("náhľad Filmov bez OK");
    assert!(ms <= 200, "kratší pokoj ({ms} ms)");
    let r = o.udalost(UdalostStanic::Pokoj);
    assert_eq!(r.prikaz, None, "kategórie sú v pamäti – hostiteľ nič nenačítava");
    assert!(r.prekresli.is_some());
    assert_eq!(o.zameranie().0, ZonaZivej::Menu, "zameranie ostáva v menu");
    assert_eq!(o.menu().aktivna(), CastIptv::Filmy);
    let kn = o.vod().expect("Filmy v Živej TV");
    assert_eq!(kn.druh(), DruhVod::Filmy);
    // Hľadať, Všetky a 29 kategórií filmov v stĺpci
    assert_eq!(o.vod_kategorie().len(), 31);
    assert_eq!(o.vod_kategorie()[1], PolozkaKategorii::Vsetky);
    // obsah: hostiteľ si pýta položky aktívnej kategórie (Všetky)
    assert_eq!(
        o.vod_mut().unwrap().potrebne_polozky(),
        Some(ZiadostVod { druh: DruhVod::Filmy, kategoria: None })
    );
    assert!(o.viditelne().is_empty(), "stanice nie sú na obrazovke – program ani logá sa nepýtajú");
    // Seriály: 32 kategórií
    k(&mut o, Kluc::Dole);
    assert_eq!(o.menu().zamerana(), Some(CastIptv::Serialy));
    assert!(o.udalost(UdalostStanic::Pokoj).prekresli.is_some());
    assert_eq!(o.vod().unwrap().druh(), DruhVod::Serialy);
    assert_eq!(o.vod_kategorie().len(), 34);
    assert_eq!(o.menu().aktivna(), CastIptv::Serialy);
    // späť na Živú TV (náhľad) – stĺpec so skupinami staníc
    k(&mut o, Kluc::Hore);
    k(&mut o, Kluc::Hore);
    assert_eq!(o.menu().zamerana(), Some(CastIptv::ZivaTv));
    assert!(o.potrebny_pokoj().is_some());
    o.udalost(UdalostStanic::Pokoj);
    assert!(o.vod().is_none() && o.vod_kategorie().is_empty());
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Vsetky);
    assert!(o.kategorie().contains(&KategoriaStanic::Skupina(0)));
    assert_eq!(o.menu().aktivna(), CastIptv::ZivaTv);
    assert!(!o.viditelne().is_empty());
    // znova Filmy: knižnica z pamäte (položky ostali), bez príkazu
    k(&mut o, Kluc::Dole);
    assert_eq!(o.udalost(UdalostStanic::Pokoj).prikaz, None);
    assert_eq!(o.vod().unwrap().druh(), DruhVod::Filmy);
}

/// Bod 20 – „nefunguje všade“: po náhľade Obľúbených ostávala aktívna Živá TV a náhľad späť na Živú TV menu
/// nepýtalo. Teraz je aktívna časť tá, ktorú obsah ukazuje.
#[test]
fn h120_nahlad_spat_na_zivu_tv_po_oblubenych() {
    // bez obľúbených – na začiatku Všetky (Živá TV)
    let mut o = ZivaTv::nova(stupnica(), UdajeStanic { oblubene: Vec::new(), ..udaje(60) });
    assert_eq!(o.menu().aktivna(), CastIptv::ZivaTv);
    do_menu_na(&mut o, CastIptv::Oblubene);
    assert!(o.potrebny_pokoj().is_some());
    o.udalost(UdalostStanic::Pokoj);
    // H452: Obľúbené so záložkami – nič obľúbené, prvá záložka (Filmy)
    assert_eq!(o.zalozka_oblubenych(), Some(orchidea_tv::iptv::ZalozkaOblubenych::Filmy));
    assert_eq!(o.menu().aktivna(), CastIptv::Oblubene);
    // H170 (bod 30): Živá TV je prvá položka (blok Živá TV · Filmy · Seriály nad Hľadať · Obľúbené · História)
    k(&mut o, Kluc::Zaciatok);
    assert_eq!(o.menu().zamerana(), Some(CastIptv::ZivaTv));
    assert!(o.potrebny_pokoj().is_some(), "náhľad späť na Živú TV");
    o.udalost(UdalostStanic::Pokoj);
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Vsetky);
    // kategória vybraná v stĺpci – menu ukáže jej časť
    k(&mut o, Kluc::Vpravo);
    assert_eq!(o.zameranie().0, ZonaZivej::Kategorie);
    k(&mut o, Kluc::Zaciatok);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Oblubene);
    // H452: kategória Obľúbené v stĺpci patrí Živej TV
    assert_eq!(o.menu().aktivna(), CastIptv::ZivaTv);
}

/// Bez kategórií VOD v pamäti: Filmy sa ukážu hneď (Hľadať, Všetky), hostiteľ dostane príkaz na kategórie;
/// po nich sa stĺpec doplní.
#[test]
fn h120_filmy_bez_kategorii_v_pamati() {
    let mut o = ZivaTv::nova(stupnica(), udaje(60));
    do_menu_na(&mut o, CastIptv::Filmy);
    assert_eq!(o.udalost(UdalostStanic::Pokoj).prikaz, Some(PrikazStanic::Vod(DruhVod::Filmy)));
    assert!(o.vod().is_some());
    assert_eq!(o.vod_kategorie().len(), 2);
    assert!(o.nastav_vod_udaje(udaje_vod()).is_some(), "Filmy na obrazovke – prekresliť");
    assert_eq!(o.vod_kategorie().len(), 31);
}

/// OK na Filmy: zameranie do stĺpca; kategória OK → mriežka plagátov; pohyb v mriežke len časťami; OK = detail;
/// ◀ v prvom stĺpci do stĺpca, Späť na stanice (zameranie v menu na Živej TV). Výrezy bod po bode ako celé.
#[test]
fn h120_mriezka_plagatov_v_zivej_tv() {
    let v = vzhlad();
    let mut o = ZivaTv::nova(stupnica(), udaje(60));
    odpovedz(&mut o);
    o.nastav_vod_udaje(udaje_vod());
    do_menu_na(&mut o, CastIptv::Filmy);
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, None);
    assert_eq!(o.zameranie().0, ZonaZivej::Kategorie);
    // položky Všetkých (hostiteľ) a plagát
    let z = o.vod_mut().unwrap().potrebne_polozky().expect("žiadosť");
    assert!(o.vod_udalost(UdalostVod::Polozky { ziadost: z, polozky: polozky(40) }).prekresli.is_some());
    let plagaty = o.vod_mut().unwrap().potrebne_plagaty();
    assert!(!plagaty.is_empty());
    let p0 = Plagat { body: vec![0x406080; 100 * 150], w: 100, h: 150 };
    let r = o.vod_udalost(UdalostVod::Plagat(DruhVod::Filmy, plagaty[0].1, p0));
    let oblast = r.prekresli.expect("plagát prekreslí mriežku");
    assert!(oblast.x > o.menu().sirka(), "plagát len v mriežke, nie celá obrazovka");
    // ▶ do mriežky
    k(&mut o, Kluc::Vpravo);
    assert_eq!(o.zameranie().0, ZonaZivej::Mriezka);
    let mut tv = o.kresli(&v, 1.0).p;
    let mut s_castami = 0;
    for kl in [Kluc::Vpravo, Kluc::Vpravo, Kluc::Dole, Kluc::Vlavo, Kluc::Hore] {
        let r = k(&mut o, kl);
        let p = r.prekresli.expect("pohyb prekreslí");
        let casti: Vec<Obdlznik> =
            if o.casti_prekreslenia().is_empty() { vec![p] } else { o.casti_prekreslenia().to_vec() };
        if !o.casti_prekreslenia().is_empty() {
            s_castami += 1;
        }
        for (c, (r, vyrez)) in casti.iter().zip(o.kresli_casti(&v, 1.0, &casti, true)) {
            let _ = c;
            for y in 0..vyrez.vyska {
                let i = (r.y as usize + y) * 1920 + r.x as usize;
                tv.body[i..i + vyrez.sirka]
                    .copy_from_slice(&vyrez.body[y * vyrez.sirka..(y + 1) * vyrez.sirka]);
            }
        }
        let cele = o.kresli(&v, 1.0).p;
        let rozdiel = tv.body.iter().zip(&cele.body).filter(|(a, b)| a != b).count();
        assert_eq!(rozdiel, 0, "{kl:?}: výrezy ≠ celé kreslenie");
    }
    assert!(s_castami >= 4, "pohyb v mriežke plagátov len časťami ({s_castami})");
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazStanic::VodDetail(DruhVod::Filmy, 101)));
    // ◀ v prvom stĺpci → stĺpec kategórií
    k(&mut o, Kluc::Vlavo);
    assert_eq!(o.zameranie().0, ZonaZivej::Mriezka);
    k(&mut o, Kluc::Vlavo);
    assert_eq!(o.zameranie().0, ZonaZivej::Kategorie);
    // Späť → stanice, zameranie v menu
    k(&mut o, Kluc::Spat);
    assert!(o.vod().is_none());
    assert_eq!(o.zameranie().0, ZonaZivej::Menu);
    assert_eq!(
        o.menu().aktivna(),
        CastIptv::ZivaTv,
        "obsah – kategória Obľúbené Živej TV ako pred Filmami (H452)"
    );
    assert!(o.kategorie().contains(&KategoriaStanic::Vsetky));
}

/// Nový zoznam staníc z obnovy zo siete počas Filmov – Filmy ostanú na obrazovke.
#[test]
fn h120_obnova_staníc_počas_filmov() {
    let mut o = ZivaTv::nova(stupnica(), udaje(60));
    o.nastav_vod_udaje(udaje_vod());
    do_menu_na(&mut o, CastIptv::Filmy);
    o.udalost(UdalostStanic::Pokoj);
    o.vymen_udaje(udaje(61));
    assert!(o.vod().is_some() && o.vod_kategorie().len() == 31);
    assert!(o.ma_vod_udaje());
}

/// Bod 24: logo a program viditeľnej stanice prekreslia len jej kartu (a riadok pod mriežkou pri zameranej) –
/// výrez bod po bode ako celé kreslenie.
#[test]
fn h120_logo_a_program_len_karta() {
    let v = vzhlad();
    let mut o = ZivaTv::nova(stupnica(), UdajeStanic { oblubene: Vec::new(), ..udaje(60) });
    o.udalost(UdalostStanic::Cas { teraz: TERAZ, posun_s: 3600 });
    let program = o.potrebny_program();
    let loga = o.potrebne_loga();
    assert!(loga.len() > 4);
    let mut tv = o.kresli(&v, 1.0).p;
    for (n, &i) in loga.iter().enumerate() {
        let r = o.udalost(UdalostStanic::Logo(i, logo(i)));
        assert!(r.prekresli.is_some(), "viditeľné logo");
        let casti = o.casti_prekreslenia().to_vec();
        let plocha: f32 = casti.iter().map(|c| c.w * c.h).sum();
        assert!(!casti.is_empty() && plocha < 1920.0 * 1080.0 / 8.0, "logo {n}: len karta ({casti:?})");
        for (r, vyrez) in o.kresli_casti(&v, 1.0, &casti, true) {
            for y in 0..vyrez.vyska {
                let i = (r.y as usize + y) * 1920 + r.x as usize;
                tv.body[i..i + vyrez.sirka]
                    .copy_from_slice(&vyrez.body[y * vyrez.sirka..(y + 1) * vyrez.sirka]);
            }
        }
    }
    for &i in program.iter().take(6) {
        let teraz =
            Some(RelaciaZoznamu { nazov: "Správy".into(), od: TERAZ - 600, koniec: Some(TERAZ + 600) });
        let r = o.udalost(UdalostStanic::Program { stanica: i, teraz, dalej: None });
        let casti = match r.prekresli {
            Some(p) if o.casti_prekreslenia().is_empty() => vec![p],
            Some(_) => o.casti_prekreslenia().to_vec(),
            None => continue,
        };
        for (r, vyrez) in o.kresli_casti(&v, 1.0, &casti, true) {
            for y in 0..vyrez.vyska {
                let i = (r.y as usize + y) * 1920 + r.x as usize;
                tv.body[i..i + vyrez.sirka]
                    .copy_from_slice(&vyrez.body[y * vyrez.sirka..(y + 1) * vyrez.sirka]);
            }
        }
    }
    let cele = o.kresli(&v, 1.0).p;
    let rozdiel = tv.body.iter().zip(&cele.body).filter(|(a, b)| a != b).count();
    assert_eq!(rozdiel, 0, "výrezy log a programu ≠ celé kreslenie");
}

/// Bod 24 – čas kroku v zozname 400 staníc s logami a programom: pohyb bez posunu mriežky kreslí len dve karty
/// a riadok pod mriežkou (malá plocha), s posunom obsah bez menu. Časy (ladiace zostavenie tohto stroja – len
/// pomer, krabička je iná) do výstupu skúšky.
#[test]
fn h120_cas_kroku_v_zozname_400_stanic() {
    let v = vzhlad();
    for riadky in [false, true] {
        let mut o = ZivaTv::nova(stupnica(), UdajeStanic { oblubene: Vec::new(), ..udaje(400) });
        o.nastav_riadky(riadky);
        odpovedz(&mut o);
        let mut kr = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, 0);
        // prvé kreslenie pripraví podklad a písmo (pamäť) – meria sa druhé
        o.kresli_do(&mut kr, &v, true);
        let t = std::time::Instant::now();
        o.kresli_do(&mut kr, &v, true);
        let cele_ms = t.elapsed().as_secs_f64() * 1000.0;
        let (mut male, mut posun, mut ms_male, mut ms_posun) = (0, 0, 0.0, 0.0);
        let kroky: Vec<Kluc> = if riadky {
            // od prvej stanice: najprv pohyb v strane, potom posun
            std::iter::once(Kluc::Zaciatok).chain(std::iter::repeat_n(Kluc::Dole, 30)).collect()
        } else {
            [
                Kluc::Vpravo,
                Kluc::Vpravo,
                Kluc::Vpravo,
                Kluc::Dole,
                Kluc::Vlavo,
                Kluc::Dole,
                Kluc::Dole,
                Kluc::Dole,
            ]
            .into_iter()
            .chain(std::iter::repeat_n(Kluc::Dole, 10))
            .collect()
        };
        for kl in kroky {
            let r = k(&mut o, kl);
            // časti klávesu = pohyb bez posunu (dve karty či riadky a riadok pod mriežkou); bez nich celá oblasť
            // obsahu = posun (odpoveď s programom a logami má vlastné časti)
            let casti_klavesu = o.casti_prekreslenia().to_vec();
            odpovedz(&mut o);
            let Some(p) = r.prekresli else { continue };
            let bez_posunu = !casti_klavesu.is_empty();
            let casti = if bez_posunu { casti_klavesu } else { vec![p] };
            let plocha: f32 = casti.iter().map(|c| c.w * c.h).sum();
            let t = std::time::Instant::now();
            let _ = o.kresli_casti_do(&mut kr, &v, &casti, false);
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            if bez_posunu {
                assert!(plocha < 1920.0 * 1080.0 / 3.0, "{kl:?}: krok bez posunu – malá plocha ({plocha})");
                male += 1;
                ms_male += ms;
            } else {
                posun += 1;
                ms_posun += ms;
            }
        }
        eprintln!(
            "H120 400 staníc ({}): celé {cele_ms:.1} ms; krok bez posunu {male}× priemer {:.1} ms; s posunom {posun}× \
             priemer {:.1} ms",
            if riadky { "riadky" } else { "mriežka" },
            ms_male / male.max(1) as f64,
            ms_posun / posun.max(1) as f64
        );
        assert!(male >= 3, "pohyb bez posunu len malou plochou ({male}×)");
    }
}

/// **H225** (skúška vlastníka 11. 12. na 02: „Všetky sa načítajú automaticky, ale keď zájdem šípkou nižšie na inú
/// kategóriu, musím kliknúť OK – zobraziť ihneď“): v stĺpci kategórií Filmov a Seriálov sa po krátkom pokoji
/// (300 ms – rýchle prechádzanie nežiada každú kategóriu) ukáže obsah zameranej kategórie bez OK; zameranie ostáva
/// v stĺpci; načítané kategórie sa pamätajú (návrat bez novej žiadosti); Hľadať len OK (klávesnica).
#[test]
fn h225_kategoria_vod_bez_ok() {
    let mut o = ZivaTv::nova(stupnica(), udaje(60));
    o.nastav_vod_udaje(udaje_vod());
    do_menu_na(&mut o, CastIptv::Filmy);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.zameranie().0, ZonaZivej::Kategorie);
    let vsetky = o.vod_mut().unwrap().potrebne_polozky().expect("Všetky");
    o.vod_udalost(UdalostVod::Polozky { ziadost: vsetky, polozky: polozky(40) });
    assert_eq!(o.potrebny_pokoj(), None, "zameraná je ukázaná kategória");
    // ▼ na prvú kategóriu filmov – po pokoji jej obsah, zameranie ostáva v stĺpci
    k(&mut o, Kluc::Dole);
    assert_eq!(o.potrebny_pokoj(), Some(300));
    let r = o.udalost(UdalostStanic::Pokoj);
    assert_eq!(r.prikaz, None);
    assert!(r.prekresli.is_some());
    assert_eq!(o.zameranie().0, ZonaZivej::Kategorie, "zameranie ostáva v stĺpci");
    assert_eq!(o.vod().unwrap().aktivna_kategoria(), PolozkaKategorii::Kategoria(0));
    assert_eq!(
        o.vod_mut().unwrap().potrebne_polozky(),
        Some(ZiadostVod { druh: DruhVod::Filmy, kategoria: Some("F0".into()) })
    );
    o.vod_udalost(UdalostVod::Polozky {
        ziadost: ZiadostVod { druh: DruhVod::Filmy, kategoria: Some("F0".into()) },
        polozky: polozky(7),
    });
    assert_eq!(o.potrebny_pokoj(), None, "po náhľade nič ďalšie");
    // rýchlo ▼▼ – jedna žiadosť (len posledná zameraná), F1 sa nepýta
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Dole);
    assert!(o.potrebny_pokoj().is_some());
    o.udalost(UdalostStanic::Pokoj);
    assert_eq!(o.vod().unwrap().aktivna_kategoria(), PolozkaKategorii::Kategoria(2));
    assert_eq!(
        o.vod_mut().unwrap().potrebne_polozky(),
        Some(ZiadostVod { druh: DruhVod::Filmy, kategoria: Some("F2".into()) })
    );
    // späť na F0 – z pamäte, bez žiadosti
    k(&mut o, Kluc::Hore);
    k(&mut o, Kluc::Hore);
    o.udalost(UdalostStanic::Pokoj);
    assert_eq!(o.vod().unwrap().aktivna_kategoria(), PolozkaKategorii::Kategoria(0));
    assert_eq!(o.vod_mut().unwrap().potrebne_polozky(), None, "načítaná kategória ostáva v pamäti");
    assert_eq!(o.vod().unwrap().polozky().map(<[PolozkaVod]>::len), Some(7));
    // Všetky z pamäte; Hľadať po pokoji nič (klávesnica len na OK)
    k(&mut o, Kluc::Hore);
    o.udalost(UdalostStanic::Pokoj);
    assert_eq!(o.vod().unwrap().aktivna_kategoria(), PolozkaKategorii::Vsetky);
    assert_eq!(o.vod_mut().unwrap().potrebne_polozky(), None);
    k(&mut o, Kluc::Hore);
    assert_eq!(o.vod_kategorie()[0], PolozkaKategorii::Hladat);
    assert_eq!(o.potrebny_pokoj(), None, "Hľadať len OK");
    assert!(o.vod().unwrap().hladanie().is_none());
    // OK a ▶ ako doteraz: OK vyberie kategóriu (zameranie v stĺpci), ▶ do mriežky
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.vod().unwrap().aktivna_kategoria(), PolozkaKategorii::Kategoria(0));
    assert_eq!(o.potrebny_pokoj(), None);
    k(&mut o, Kluc::Vpravo);
    assert_eq!(o.zameranie().0, ZonaZivej::Mriezka);
}

/// Hostiteľ (KLÍČ `ziadosti_vod`): položky VOD sa pýtajú, len keď zameranie nie je v ľavom menu (H237: alebo po
/// druhom pokoji na Filmoch či Seriáloch v menu).
fn ziadost_hostitela(o: &mut ZivaTv) -> Option<ZiadostVod> {
    if o.menu().v_menu() && !o.polozky_vod_v_menu() {
        return None;
    }
    o.vod_mut()?.potrebne_polozky()
}

/// **H237** (vlastník 12. 12.: „Všetky sa načíta nesmierne dlho – kým sa kurzorom nepresuniem na inú položku a potom
/// nevrátim, tak ich ani nenačíta“; denník 02: Seriály 09:06:08 náhľad, prvý pohyb v stĺpci až 09:06:54): Filmy
/// (Všetky, kategória, späť), potom Seriály – po vstupe do stĺpca hostiteľ hneď vypýta Všetky seriálov; po príchode
/// sú na obrazovke bez pohybu. Príčina: v náhľade z menu sa položky nepýtali vôbec (H131) – mriežka ukazovala
/// „Načítavam…“, kým zameranie neprešlo do stĺpca; teraz ich po ďalšom pokoji v menu hostiteľ vypýta.
#[test]
fn h237_vsetky_serialov_po_filmoch() {
    let mut o = ZivaTv::nova(stupnica(), udaje(60));
    o.nastav_vod_udaje(udaje_vod());
    do_menu_na(&mut o, CastIptv::Filmy);
    if o.potrebny_pokoj().is_some() {
        o.udalost(UdalostStanic::Pokoj);
    }
    assert_eq!(ziadost_hostitela(&mut o), None, "náhľad v menu nič");
    k(&mut o, Kluc::Vpravo);
    let vsetky_f = ZiadostVod { druh: DruhVod::Filmy, kategoria: None };
    assert_eq!(ziadost_hostitela(&mut o), Some(vsetky_f.clone()));
    o.vod_udalost(UdalostVod::Polozky { ziadost: vsetky_f, polozky: polozky(40) });
    k(&mut o, Kluc::Dole);
    o.udalost(UdalostStanic::Pokoj);
    let f0 = ziadost_hostitela(&mut o).expect("F0");
    o.vod_udalost(UdalostVod::Polozky { ziadost: f0, polozky: polozky(7) });
    k(&mut o, Kluc::Hore);
    o.udalost(UdalostStanic::Pokoj);
    assert_eq!(ziadost_hostitela(&mut o), None, "Všetky filmov z pamäte");
    // Seriály: späť do menu, ▼, náhľad, ▶ (aj OK) – hneď žiadosť o Všetky seriálov
    for vstup in [Kluc::Vpravo, Kluc::Ok] {
        let mut o = o.clone();
        do_menu_na(&mut o, CastIptv::Serialy);
        if o.potrebny_pokoj().is_some() {
            o.udalost(UdalostStanic::Pokoj);
        }
        assert_eq!(ziadost_hostitela(&mut o), None, "náhľad Seriálov v menu nič");
        k(&mut o, vstup);
        assert_ne!(o.zameranie().0, ZonaZivej::Menu, "{vstup:?}");
        let vsetky_s = ZiadostVod { druh: DruhVod::Serialy, kategoria: None };
        assert_eq!(o.vod().unwrap().aktivna_kategoria(), PolozkaKategorii::Vsetky, "{vstup:?}");
        assert_eq!(ziadost_hostitela(&mut o), Some(vsetky_s.clone()), "{vstup:?}: Všetky seriálov hneď");
        assert_eq!(o.potrebny_pokoj(), None, "{vstup:?}: v stĺpci na Všetkých nič ďalšie");
        let r = o.vod_udalost(UdalostVod::Polozky { ziadost: vsetky_s, polozky: polozky(30) });
        assert!(r.prekresli.is_some(), "{vstup:?}: po príchode prekresliť");
        assert_eq!(o.vod().unwrap().polozky().map(<[PolozkaVod]>::len), Some(30), "{vstup:?}");
    }
    // zameranie ostáva v menu na Seriáloch: po ďalšom pokoji Všetky seriálov (bez ▶); po príchode na obrazovke
    do_menu_na(&mut o, CastIptv::Serialy);
    o.udalost(UdalostStanic::Pokoj);
    assert_eq!(o.potrebny_pokoj(), Some(orchidea_tv::iptv::ziva::POKOJ_POLOZIEK_V_MENU_MS));
    o.udalost(UdalostStanic::Pokoj);
    assert_eq!(o.zameranie().0, ZonaZivej::Menu);
    let vsetky_s = ZiadostVod { druh: DruhVod::Serialy, kategoria: None };
    assert_eq!(ziadost_hostitela(&mut o), Some(vsetky_s.clone()));
    assert_eq!(o.potrebny_pokoj(), None);
    let r = o.vod_udalost(UdalostVod::Polozky { ziadost: vsetky_s, polozky: polozky(12) });
    assert!(r.prekresli.is_some());
    assert_eq!(o.vod().unwrap().polozky().map(<[PolozkaVod]>::len), Some(12));
}

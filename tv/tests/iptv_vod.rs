//! Knižnica filmov a seriálov IPTV – záložky, kategórie, mriežka, otvorenie, chyba a nové načítanie, hľadanie cez
//! hostiteľa, plagáty len viditeľných a ohraničená pamäť; obraz pri každej veľkosti písma a v troch jazykoch
//! (bezpečná plocha, popis, prekrytie, kontrast, jeden rámik), prekreslenie len zmien.

use orchidea_tv::Kluc;
use orchidea_tv::iptv::{
    DruhVod, KategoriaVod, KniznicaVod, OdozvaVod, PolozkaKategorii, PolozkaVod, PrikazVod, UdajeVod,
    UdalostVod, ZiadostVod, ZonaVod,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::Plagat;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_AKCIA_X_BEZ_OREZANIA, TV_AKCIA_Y_BEZ_OREZANIA, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

const PLNE: bool = cfg!(target_arch = "x86_64");

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

fn udaje() -> UdajeVod {
    let kat = |id: &str, meno: &str| KategoriaVod { id: id.into(), meno: meno.into() };
    UdajeVod {
        zdroj: "Domáca IPTV".into(),
        kategorie_filmov: vec![
            kat("1", "Akčné"),
            kat("2", "Komédie"),
            kat("3", "Dokumentárne filmy o prírode a cestovaní z celého sveta"),
            kat("4", "Rodinné"),
        ],
        kategorie_serialov: vec![kat("10", "Krimi"), kat("11", "Sci-fi")],
    }
}

fn polozky(z: &ZiadostVod) -> Vec<PolozkaVod> {
    let n = match z.kategoria.as_deref() {
        None => 37,
        Some("3") => 0,
        _ => 9,
    };
    (0..n)
        .map(|i| PolozkaVod {
            id: 1000 * (z.druh == DruhVod::Serialy) as u64 + i,
            meno: if i == 4 {
                "Film s veľmi dlhým názvom, ktorý sa pod kartu nezmestí".into()
            } else {
                format!("Titul {}", i + 1)
            },
            rok: (i % 3 != 0).then_some(1990 + i as u32),
            plagat: i % 4 != 3,
        })
        .collect()
}

fn plagat(id: u64) -> Plagat {
    let (w, h) = (60usize, 90usize);
    let f = [0x3D7BD9, 0x2FA36B, 0xC9563C, 0xE0A63A][id as usize % 4];
    Plagat { body: (0..w * h).map(|p| if (p / w) % 30 < 15 { f } else { 0x202124 }).collect(), w, h }
}

/// Odpovie na všetko, čo obrazovka pýta.
fn odpovedz(o: &mut KniznicaVod) {
    while let Some(z) = o.potrebne_polozky() {
        let p = polozky(&z);
        o.udalost(UdalostVod::Polozky { ziadost: z, polozky: p });
    }
    for (d, id) in o.potrebne_plagaty() {
        o.udalost(UdalostVod::Plagat(d, id, plagat(id)));
    }
}

fn k(o: &mut KniznicaVod, kl: Kluc) -> OdozvaVod {
    o.udalost(UdalostVod::Kluc(kl))
}

#[test]
fn zalozky_kategorie_mriezka_a_otvorenie() {
    let mut o = KniznicaVod::nova(StupnicaTv::REFERENCNA, udaje(), DruhVod::Filmy);
    assert!(o.dva_stlpce());
    assert_eq!(o.potrebne_polozky(), Some(ZiadostVod { druh: DruhVod::Filmy, kategoria: None }));
    assert_eq!(o.potrebne_polozky(), None, "každá raz");
    o.udalost(UdalostVod::Polozky {
        ziadost: ZiadostVod { druh: DruhVod::Filmy, kategoria: None },
        polozky: polozky(&ZiadostVod { druh: DruhVod::Filmy, kategoria: None }),
    });
    assert_eq!(o.zameranie(), (ZonaVod::Mriezka, Some(PolozkaKategorii::Vsetky), Some(0)));
    k(&mut o, Kluc::Vpravo);
    k(&mut o, Kluc::Dole);
    let (_, _, id) = o.zameranie();
    assert!(id.unwrap() > 1, "druhý rad");
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazVod::Otvor(DruhVod::Filmy, id.unwrap())));
    // nadol až na koniec – posledný rad nie je plný (z druhého stĺpca: o rad, z predposledného radu na posledný
    // titul)
    for _ in 0..20 {
        k(&mut o, Kluc::Dole);
    }
    let (n, c) = (37usize, o.stlpcov());
    let mut ocak = 1;
    loop {
        if ocak + c < n {
            ocak += c;
        } else if ocak / c < (n - 1) / c {
            ocak = n - 1;
        } else {
            break;
        }
    }
    assert_eq!(o.zameranie().2, Some(ocak as u64));
    // hore až na záložky, Seriály
    for _ in 0..20 {
        k(&mut o, Kluc::Hore);
    }
    assert_eq!(o.zameranie().0, ZonaVod::Zalozky);
    k(&mut o, Kluc::Vpravo);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.druh(), DruhVod::Serialy);
    assert_eq!(o.potrebne_polozky(), Some(ZiadostVod { druh: DruhVod::Serialy, kategoria: None }));
    // seriály majú vlastné kategórie
    assert_eq!(o.polozky_kategorii().len(), 2 + 2);
    // späť na filmy: položky ostali, kategória Komédie
    k(&mut o, Kluc::Vlavo);
    k(&mut o, Kluc::Ok);
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Vlavo);
    assert_eq!(o.zameranie().0, ZonaVod::Kategorie);
    assert_eq!(o.zameranie().1, Some(PolozkaKategorii::Vsetky));
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.aktivna_kategoria(), PolozkaKategorii::Kategoria(1));
    assert_eq!(o.potrebne_polozky(), Some(ZiadostVod { druh: DruhVod::Filmy, kategoria: Some("2".into()) }));
    assert_eq!(o.zameranie().0, ZonaVod::Kategorie, "kým sa nenačíta, zameranie ostane");
    assert_eq!(k(&mut o, Kluc::Spat).prikaz, Some(PrikazVod::Zavriet));
}

/// H41 (vlastník 6. 12.): v mriežke VOD Page Up / Page Down (CH±) o rady na obrazovke, Home / End = prvý /
/// posledný titul; na kraji nič.
#[test]
fn strana_zaciatok_koniec_v_mriezke() {
    let mut o = KniznicaVod::nova(StupnicaTv::REFERENCNA, udaje(), DruhVod::Filmy);
    odpovedz(&mut o);
    let id = |o: &KniznicaVod| o.zameranie().2.unwrap();
    k(&mut o, Kluc::Dole);
    let stlpcov = id(&o);
    k(&mut o, Kluc::Hore);
    assert_eq!(id(&o), 0);
    assert!(k(&mut o, Kluc::StranaDole).prekresli.is_some());
    assert!(id(&o) > stlpcov && id(&o) % stlpcov == 0, "o stranu: {} ({stlpcov} stĺpcov)", id(&o));
    k(&mut o, Kluc::StranaHore);
    assert_eq!(id(&o), 0);
    assert_eq!(k(&mut o, Kluc::StranaHore), OdozvaVod::default());
    k(&mut o, Kluc::Koniec);
    assert_eq!(id(&o), 36);
    assert_eq!(k(&mut o, Kluc::Koniec), OdozvaVod::default());
    k(&mut o, Kluc::Zaciatok);
    assert_eq!(id(&o), 0);
}

/// Skok na písmeno v mriežke VOD (vlastník 6. 12.): F → „Film s veľmi…“, t → ďalší „Titul“.
#[test]
fn skok_na_pismeno_v_mriezke() {
    let mut o = KniznicaVod::nova(StupnicaTv::REFERENCNA, udaje(), DruhVod::Filmy);
    odpovedz(&mut o);
    let id = |o: &KniznicaVod| o.zameranie().2;
    assert_eq!(id(&o), Some(0));
    k(&mut o, Kluc::Znak('f'));
    assert_eq!(id(&o), Some(4));
    k(&mut o, Kluc::Znak('T'));
    assert_eq!(id(&o), Some(5));
    k(&mut o, Kluc::Cislica(8));
    assert_eq!(id(&o), Some(6), "8 = t u v");
    assert_eq!(k(&mut o, Kluc::Znak('x')), OdozvaVod::default());
}

/// H70 (vlastník 7. 12. 21:01): v hľadaní VOD ◀ na ľavom okraji klávesnice zavrie hľadanie – zameranie na Hľadať
/// v stĺpci kategórií.
#[test]
fn h70_hladanie_vlavo_do_kategorii() {
    let mut o = KniznicaVod::nova(StupnicaTv::REFERENCNA, udaje(), DruhVod::Filmy);
    k(&mut o, Kluc::Vlavo);
    while o.zameranie().1 != Some(PolozkaKategorii::Hladat) {
        k(&mut o, Kluc::Hore);
    }
    k(&mut o, Kluc::Ok);
    assert!(o.hladanie().is_some());
    k(&mut o, Kluc::Znak('t'));
    let mut n = 0;
    while o.hladanie().is_some() && n < 20 {
        k(&mut o, Kluc::Vlavo);
        n += 1;
    }
    assert!(o.hladanie().is_none());
    let (zona, kat, _) = o.zameranie();
    assert_eq!((zona, kat), (ZonaVod::Kategorie, Some(PolozkaKategorii::Hladat)));
}

#[test]
fn chyba_a_nove_nacitanie_hladanie() {
    let mut o = KniznicaVod::nova(StupnicaTv::REFERENCNA, udaje(), DruhVod::Filmy);
    let z = o.potrebne_polozky().unwrap();
    o.udalost(UdalostVod::Chyba(z.clone()));
    assert_eq!(o.potrebne_polozky(), None, "po chybe nie hneď znova");
    // otvorenie kategórie znova → nové načítanie
    k(&mut o, Kluc::Vlavo);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.potrebne_polozky(), Some(z));
    // hľadanie
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zameranie().1, Some(PolozkaKategorii::Hladat));
    k(&mut o, Kluc::Ok);
    assert!(o.hladanie().is_some());
    for c in "titul".chars() {
        k(&mut o, Kluc::Znak(c));
    }
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazVod::Hladaj(DruhVod::Filmy, "titul".into())));
    assert_eq!(o.aktivna_kategoria(), PolozkaKategorii::Vysledky);
    assert_eq!(o.zameranie().0, ZonaVod::Kategorie);
    o.udalost(UdalostVod::Vysledky(
        DruhVod::Filmy,
        polozky(&ZiadostVod { druh: DruhVod::Filmy, kategoria: Some("1".into()) }),
    ));
    k(&mut o, Kluc::Vpravo);
    assert_eq!(o.zameranie(), (ZonaVod::Mriezka, Some(PolozkaKategorii::Vysledky), Some(0)));
}

#[test]
fn plagaty_len_viditelne_a_ohranicena_pamat() {
    let mut o = KniznicaVod::nova(StupnicaTv::REFERENCNA, udaje(), DruhVod::Filmy);
    odpovedz(&mut o);
    let n = o.pocet_plagatov();
    assert!(n > 0 && n < 37, "len viditeľné: {n}");
    assert!(o.potrebne_plagaty().is_empty(), "každý raz");
    // veľa plagátov: pamäť ohraničená
    for id in 0..200 {
        o.udalost(UdalostVod::Plagat(DruhVod::Filmy, 5000 + id, plagat(id)));
    }
    assert!(o.pocet_plagatov() <= 61, "plagátov {}", o.pocet_plagatov());
}

/// H116: vodorovne bezpečná plocha akcie (3,5 %, ako knižnica S3), zvislo 5 %.
fn v_bezpecnej_ploche(x: f32, y: f32, w: f32, h: f32) -> bool {
    x >= TV_AKCIA_X_BEZ_OREZANIA - 0.5
        && x + w <= 1920.0 - TV_AKCIA_X_BEZ_OREZANIA + 0.5
        && y >= TV_AKCIA_Y_BEZ_OREZANIA - 0.5
        && y + h <= 1080.0 - TV_AKCIA_Y_BEZ_OREZANIA + 0.5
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

/// Stavy: mriežka s plagátmi (zameraná karta s dlhým názvom), záložky, kategórie (dlhá), prázdna kategória,
/// načítava sa, chyba, hľadanie.
fn stavy(st: StupnicaTv) -> Vec<(&'static str, KniznicaVod)> {
    let mut mriezka = KniznicaVod::nova(st, udaje(), DruhVod::Filmy);
    odpovedz(&mut mriezka);
    for _ in 0..4 {
        k(&mut mriezka, Kluc::Vpravo);
    }
    odpovedz(&mut mriezka);
    let mut zalozky = mriezka.clone();
    for _ in 0..10 {
        k(&mut zalozky, Kluc::Hore);
    }
    k(&mut zalozky, Kluc::Vpravo);
    // so záložkou Živé (vstup zo zoznamu staníc), zameraná Živé
    let mut zive = mriezka.clone().so_zivymi();
    for _ in 0..10 {
        k(&mut zive, Kluc::Hore);
    }
    k(&mut zive, Kluc::Vlavo);
    let mut kategorie = mriezka.clone();
    for _ in 0..8 {
        k(&mut kategorie, Kluc::Vlavo);
    }
    while kategorie.zameranie().1 != Some(PolozkaKategorii::Kategoria(2)) {
        k(&mut kategorie, Kluc::Dole);
    }
    let mut prazdna = kategorie.clone();
    k(&mut prazdna, Kluc::Ok);
    odpovedz(&mut prazdna);
    let mut nacitava = kategorie.clone();
    k(&mut nacitava, Kluc::Hore);
    k(&mut nacitava, Kluc::Ok);
    let mut chyba = nacitava.clone();
    let z = chyba.potrebne_polozky().unwrap();
    chyba.udalost(UdalostVod::Chyba(z));
    let mut hladanie = kategorie.clone();
    while hladanie.zameranie().1 != Some(PolozkaKategorii::Hladat) {
        k(&mut hladanie, Kluc::Hore);
    }
    k(&mut hladanie, Kluc::Ok);
    vec![
        ("mriežka", mriezka),
        ("záložky", zalozky),
        ("záložka Živé", zive),
        ("kategórie", kategorie),
        ("prázdna", prazdna),
        ("načítava", nacitava),
        ("chyba", chyba),
        ("hľadanie", hladanie),
    ]
}

#[test]
fn obraz_citatelny_pri_kazdej_velkosti_a_jazyku() {
    let velkosti = if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    let mut chyby = Vec::new();
    for vp in velkosti {
        let st = stupnica(vp);
        let temy: Vec<&Tema> = if PLNE && vp == VelkostPisma::Bezne {
            TEMY.iter().copied().filter(|t| t.tmava).collect()
        } else {
            vec![&NOC]
        };
        let stavy = stavy(st);
        for j in Jazyk::VSETKY {
            for t in &temy {
                for (n, o) in &stavy {
                    let meno = format!("{} {} {} {n}", vp.text(), j.kod(), t.meno);
                    let v = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                    merat_kontrast(true);
                    let mut kr = o.kresli(&v, 1.0);
                    merat_kontrast(false);
                    let merania: Vec<Meranie> = kr.merania.take().unwrap_or_default();
                    for m in &merania {
                        if let Some(min) = pozadovany_kontrast(t, m, true)
                            && m.najmensi + 1e-6 < min
                        {
                            chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", m.co, m.najmensi));
                        }
                    }
                    let texty: Vec<&Meranie> =
                        merania.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
                    assert!(texty.len() >= 3, "{meno}: málo textov");
                    for m in &texty {
                        assert!(
                            v_bezpecnej_ploche(m.x, m.y, m.w, m.h),
                            "{meno}: „{}“ mimo bezpečnej plochy ({:.0}, {:.0}, {:.0} × {:.0})",
                            m.co,
                            m.x,
                            m.y,
                            m.w,
                            m.h
                        );
                        // H116: pod plagátom názov (2/3 popisu) a rok – najmenší rez obrazovky
                        assert!(
                            m.velkost + 1e-3 >= st.rok_karty().velkost,
                            "{meno}: „{}“ menší ako rok karty",
                            m.co
                        );
                    }
                    for (i, a) in texty.iter().enumerate() {
                        for b in &texty[i + 1..] {
                            let prekryv =
                                a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                            assert!(!prekryv, "{meno}: „{}“ sa prekrýva s „{}“", a.co, b.co);
                        }
                    }
                    if PLNE && t.meno == NOC.meno && j == Jazyk::Sk {
                        assert_eq!(ramiky(&kr.p, t.zameranie), 1, "{meno}: rámikov zamerania");
                    }
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

#[test]
fn prekreslenie_len_zmien() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Cs };
    let mut o = KniznicaVod::nova(StupnicaTv::REFERENCNA, udaje(), DruhVod::Filmy);
    odpovedz(&mut o);
    let kluce = [
        Kluc::Vpravo,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Vlavo,
        Kluc::Vlavo,
        Kluc::Vlavo,
        Kluc::Vlavo,
        Kluc::Dole,
        Kluc::Vpravo,
        Kluc::Hore,
        Kluc::Hore,
        Kluc::Hore,
        Kluc::Hore,
        Kluc::Vpravo,
    ];
    let kluce: &[Kluc] = if PLNE { &kluce } else { &kluce[..3] };
    let mut pred = o.kresli(&v, 1.0).p;
    for (n, &kl) in kluce.iter().enumerate() {
        let a = k(&mut o, kl);
        let po = o.kresli(&v, 1.0).p;
        match a.prekresli {
            None => assert!(pred == po, "krok {n} {kl:?}: bez prekreslenia, ale obraz sa zmenil"),
            Some(ob) => {
                for (i, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
                    if x != y {
                        let (bx, by) = ((i % po.sirka) as f32, (i / po.sirka) as f32);
                        assert!(
                            bx >= ob.x.floor()
                                && bx < (ob.x + ob.w).ceil()
                                && by >= ob.y.floor()
                                && by < (ob.y + ob.h).ceil(),
                            "krok {n} {kl:?}: zmenený bod ({bx}, {by}) mimo oblasti {ob:?}"
                        );
                    }
                }
            }
        }
        // nové plagáty po posune sa vypýtajú a prídu – nový základ na porovnanie
        odpovedz(&mut o);
        pred = o.kresli(&v, 1.0).p;
    }
}

/// **H72** (A; vlastník 7. 12.: v S3 sa plagáty posledného radu nenačítali bez klávesu – overenie aj pre VOD):
/// každý plagát doručený **bez klávesu**, ktorý zmení obraz, si vyžiada prekreslenie oblasti so všetkými zmenenými
/// bodmi – aj v naznačenom rade pod celými; pri každej veľkosti písma, na začiatku aj po posune mriežky.
#[test]
fn h72_dorucenie_plagatu_prekresli_aj_naznaceny_rad() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Cs };
    let velkosti: &[VelkostPisma] = if PLNE { &VelkostPisma::VSETKY } else { &[VelkostPisma::Bezne] };
    let polozky_bez_plagatov = |o: &mut KniznicaVod| {
        while let Some(z) = o.potrebne_polozky() {
            let p = polozky(&z);
            o.udalost(UdalostVod::Polozky { ziadost: z, polozky: p });
        }
    };
    let mut zmien = 0;
    for &vp in velkosti {
        for posun in [0, 4] {
            let mut o = KniznicaVod::nova(stupnica(vp), udaje(), DruhVod::Filmy);
            polozky_bez_plagatov(&mut o);
            k(&mut o, Kluc::Vpravo);
            for _ in 0..posun {
                k(&mut o, Kluc::Dole);
            }
            polozky_bez_plagatov(&mut o);
            o.zabudni_ziadosti();
            let mut pred = o.kresli(&v, 1.0).p;
            for (d, id) in o.potrebne_plagaty() {
                let a = o.udalost(UdalostVod::Plagat(d, id, plagat(id)));
                let po = o.kresli(&v, 1.0).p;
                if po.body == pred.body {
                    continue;
                }
                zmien += 1;
                let Some(ob) = a.prekresli else {
                    panic!("{} posun {posun}: plagát {id} bez prekreslenia", vp.text())
                };
                for (i, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
                    if x != y {
                        let (bx, by) = ((i % po.sirka) as f32, (i / po.sirka) as f32);
                        assert!(
                            bx >= ob.x.floor()
                                && bx < (ob.x + ob.w).ceil()
                                && by >= ob.y.floor()
                                && by < (ob.y + ob.h).ceil(),
                            "{} posun {posun}: plagát {id} – bod ({bx}, {by}) mimo {ob:?}",
                            vp.text()
                        );
                    }
                }
                pred = po;
            }
        }
    }
    assert!(zmien > 0);
}

/// Záložka Živé (vstup zo zoznamu staníc, I4): ◀ z Filmov ju zameria, OK = Zavrieť; bez nej ◀ ostane na Filmoch.
#[test]
fn zalozka_zive_vrati_do_stanic() {
    let mut o = KniznicaVod::nova(StupnicaTv::REFERENCNA, udaje(), DruhVod::Filmy).so_zivymi();
    odpovedz(&mut o);
    for _ in 0..10 {
        k(&mut o, Kluc::Hore);
    }
    assert_eq!(o.zameranie().0, ZonaVod::Zalozky);
    k(&mut o, Kluc::Vlavo);
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazVod::Zavriet));
    k(&mut o, Kluc::Vpravo);
    k(&mut o, Kluc::Vpravo);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.druh(), DruhVod::Serialy);
    let mut b = KniznicaVod::nova(StupnicaTv::REFERENCNA, udaje(), DruhVod::Filmy);
    odpovedz(&mut b);
    for _ in 0..10 {
        k(&mut b, Kluc::Hore);
    }
    k(&mut b, Kluc::Vlavo);
    assert_eq!(k(&mut b, Kluc::Ok).prikaz, None);
    assert_eq!(b.druh(), DruhVod::Filmy);
}

/// F 6. 12.: šírka karty pre hostiteľa (plagáty v presnom rozmere × mierka) – zodpovedá kreslenej karte.
#[test]
fn sirka_karty_pre_hostitela() {
    for vp in VelkostPisma::VSETKY {
        let o = KniznicaVod::nova(stupnica(vp), udaje(), DruhVod::Filmy);
        let w = o.sirka_karty();
        assert!(
            w > 0 && (w as f32) < 1920.0 / o.stlpcov() as f32,
            "{}: {w} pri {} stĺpcoch",
            vp.text(),
            o.stlpcov()
        );
    }
}

/// H57 bod 3: pri pohybe v mriežke (bez posunu) sa menia len stará a nová karta; `kresli_casti` a `kresli_oblast`
/// dajú výrezy bod po bode rovnaké ako tie isté kusy z celého kreslenia (720p a 1080p).
#[test]
fn kresli_casti_ako_kusy_celeho() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mierky: &[f32] = if PLNE { &[2.0 / 3.0, 1.0] } else { &[1.0] };
    let kroky = [
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Dole,
        Kluc::Vpravo,
        Kluc::Vlavo,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Hore,
        Kluc::Hore,
        Kluc::Hore,
        Kluc::Hore,
        Kluc::Hore,
    ];
    for &m in mierky {
        let mut o = KniznicaVod::nova(StupnicaTv::REFERENCNA, udaje(), DruhVod::Filmy);
        odpovedz(&mut o);
        let mut pred = o.kresli(&v, m).p;
        let mut male = 0;
        for (n, &kl) in kroky.iter().enumerate() {
            let a = k(&mut o, kl);
            let casti = o.casti_prekreslenia().to_vec();
            odpovedz(&mut o);
            let cele = o.kresli(&v, m);
            let Some(oblast) = a.prekresli else {
                pred = cele.p;
                continue;
            };
            let casti = if casti.is_empty() { vec![oblast] } else { casti };
            if casti.iter().map(|c| c.w * c.h).sum::<f32>() < oblast.w * oblast.h * 0.8 || casti.len() == 2 {
                male += 1;
            }
            let (sk, vy) = o.kresli_oblast(&v, m, oblast);
            let (sk2, vz) = orchidea_tv::kreslenie::vyrez(&cele, oblast);
            assert!(sk == sk2 && vy == vz, "krok {n} {kl:?} (mierka {m}): výrez oblasti iný");
            for ((sk, vy), c) in o.kresli_casti(&v, m, &casti).into_iter().zip(&casti) {
                let (sk2, vz) = orchidea_tv::kreslenie::vyrez(&cele, *c);
                assert!(sk == sk2 && vy == vz, "krok {n} {kl:?} (mierka {m}): časť {c:?} iná");
            }
            for (i, (x, y)) in pred.body.iter().zip(&cele.p.body).enumerate() {
                if x != y {
                    let (bx, by) = ((i % cele.p.sirka) as f32, (i / cele.p.sirka) as f32);
                    assert!(
                        casti.iter().any(|c| bx >= (c.x * m).floor()
                            && bx < ((c.x + c.w) * m).ceil()
                            && by >= (c.y * m).floor()
                            && by < ((c.y + c.h) * m).ceil()),
                        "krok {n} {kl:?} (mierka {m}): zmenený bod ({bx}, {by}) mimo {casti:?}"
                    );
                }
            }
            pred = cele.p;
        }
        assert!(male >= 3, "pohyb v mriežke prekreslí len časti ({male}×)");
    }
}

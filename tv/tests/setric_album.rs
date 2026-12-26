//! Šetrič obrazovky – rodinný album (vlastník 7. 12.): fotka na celú plochu s rozmazaným pozadím, hodiny a dátum
//! fotky čitateľné nad každou fotkou (clona dopočítaná z fotky), v bezpečnej ploche; prelínanie len keď je zapnuté
//! a len počas neho snímky; bez fotky čierna plocha; v 4K fotka 1 : 1. H191: popis obrázka vpravo dole – čitateľný,
//! v bezpečnej ploche, nekryje hodiny, skrátený; bez popisu nič navyše.

use orchidea_tv::album::{DIEL_SIRKY_POPISU, FotkaAlbumu, RIADKOV_POPISU, SetricAlbum, UdalostAlbumu};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::nastavenia::{DruhSetrica, NastaveniaSetrica};
use orchidea_tv::s3::Plagat;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, OkrajeTv, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

fn nastavenia(prelinanie: bool) -> NastaveniaSetrica {
    NastaveniaSetrica { druh: DruhSetrica::Album, prelinanie, ..Default::default() }
}

/// Fotka `w × h`: farebný prechod, `jas` 0 (tmavá) … 255 (svetlá).
fn fotka(w: usize, h: usize, jas: u32) -> FotkaAlbumu {
    let body = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as u32, (i / w) as u32);
            let r = (x * 255 / w as u32 + jas) / 2;
            let g = (y * 255 / h as u32 + jas) / 2;
            (r << 16) | (g << 8) | jas
        })
        .collect();
    FotkaAlbumu { obraz: Plagat { body, w, h }, datum: Some((2025, 12, 24)), popis: Vec::new(), film: None }
}

fn v(j: Jazyk) -> Vzhlad<'static> {
    Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j }
}

#[test]
fn bez_fotky_cierna_plocha() {
    let s = SetricAlbum::novy(StupnicaTv::REFERENCNA, nastavenia(false));
    assert!(!s.ma_fotku());
    assert!(s.kresli(&v(Jazyk::Sk), 1.0).p.body.iter().all(|&b| b == 0));
    assert_eq!(s.potrebny_snimok(), None);
}

#[test]
fn fotka_na_celu_plochu_s_rozmazanym_pozadim() {
    let mut s =
        SetricAlbum::novy(StupnicaTv::REFERENCNA, NastaveniaSetrica { hodiny: false, ..nastavenia(false) });
    // 4 : 3 na 16 : 9 – po stranách pozadie z tej istej fotky (nie čierne, ale tmavšie ako fotka)
    let f = fotka(1440, 1080, 200);
    assert!(s.udalost(UdalostAlbumu::Fotka(Box::new(f.clone()))));
    let p = s.kresli(&v(Jazyk::Sk), 1.0).p;
    let bod = |x: usize, y: usize| p.body[y * p.sirka + x];
    let jas = |b: u32| ((b >> 16) & 0xFF) + ((b >> 8) & 0xFF) + (b & 0xFF);
    let okraj = bod(20, 540);
    assert!(okraj != 0 && jas(okraj) < jas(f.obraz.body[540 * 1440]), "okraj {okraj:06x}");
    // stred: fotka 1 : 1 (s posunom proti vypáleniu najviac 8 bodov)
    let stred = bod(960, 540);
    let najblizsi = (952..=968)
        .flat_map(|x| (532..=548).map(move |y| (x, y)))
        .map(|(x, y)| f.obraz.body[(y) * 1440 + (x - 240)])
        .any(|b| b == stred);
    assert!(najblizsi, "stred {stred:06x}");
    // 4K: fotka v obrazových bodoch obrazovky (3840 na šírku) – kreslí sa 1 : 1
    let mut s4 =
        SetricAlbum::novy(StupnicaTv::REFERENCNA, NastaveniaSetrica { hodiny: false, ..nastavenia(false) });
    s4.udalost(UdalostAlbumu::Fotka(Box::new(fotka(3840, 2160, 90))));
    let p4 = s4.kresli(&v(Jazyk::Sk), 2.0).p;
    assert_eq!((p4.sirka, p4.vyska), (3840, 2160));
}

#[test]
fn hodiny_a_datum_citatelne_nad_kazdou_fotkou() {
    let mut chyby = Vec::new();
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        for j in Jazyk::VSETKY {
            for jas in [0, 128, 255] {
                let mut s = SetricAlbum::novy(st, nastavenia(false));
                s.udalost(UdalostAlbumu::Fotka(Box::new(fotka(1920, 1080, jas))));
                assert!(s.udalost(UdalostAlbumu::Cas { hodina: 21, minuta: 5 }));
                assert!(!s.udalost(UdalostAlbumu::Cas { hodina: 21, minuta: 5 }), "tá istá minúta nič");
                merat_kontrast(true);
                let mut k = s.kresli(&v(j), 1.0);
                merat_kontrast(false);
                let merania: Vec<Meranie> = k.merania.take().unwrap_or_default();
                assert!(merania.len() >= 2, "hodiny aj dátum");
                for m in &merania {
                    let meno = format!("{} {} jas {jas}: „{}“", vp.text(), j.kod(), m.co);
                    if m.najmensi + 1e-6 < 4.5 {
                        chyby.push(format!("{meno} {:.2} : 1", m.najmensi));
                    }
                    if m.x < TV_OKRAJ_BEZ_OREZANIA_X - 0.5
                        || m.x + m.w > 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X + 0.5
                        || m.y < TV_OKRAJ_BEZ_OREZANIA_Y - 0.5
                        || m.y + m.h > 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y + 0.5
                    {
                        chyby.push(format!("{meno} mimo bezpečnej plochy"));
                    }
                    if m.velkost + 1e-3 < st.popis.velkost {
                        chyby.push(format!("{meno} menší ako popis"));
                    }
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

#[test]
fn prelinanie_len_ked_je_zapnute() {
    let vz = v(Jazyk::Sk);
    // vypnuté: nová fotka hneď, žiadne snímky
    let mut s = SetricAlbum::novy(StupnicaTv::REFERENCNA, nastavenia(false));
    s.udalost(UdalostAlbumu::Fotka(Box::new(fotka(1920, 1080, 0))));
    s.udalost(UdalostAlbumu::Fotka(Box::new(fotka(1920, 1080, 255))));
    assert_eq!(s.potrebny_snimok(), None);
    assert!(!s.udalost(UdalostAlbumu::Snimok));
    // zapnuté: snímky po 80 ms, obraz medzi starou a novou, na konci len nová
    let mut s =
        SetricAlbum::novy(StupnicaTv::REFERENCNA, NastaveniaSetrica { hodiny: false, ..nastavenia(true) });
    s.udalost(UdalostAlbumu::Fotka(Box::new(fotka(1920, 1080, 0))));
    assert_eq!(s.potrebny_snimok(), None, "prvá fotka bez prelínania");
    let stara = s.kresli(&vz, 0.5).p.body[270 * 960 + 480];
    s.udalost(UdalostAlbumu::Fotka(Box::new(fotka(1920, 1080, 255))));
    assert_eq!(s.potrebny_snimok(), Some(80));
    let prva = s.kresli(&vz, 0.5).p.body[270 * 960 + 480];
    let mut snimok = 0;
    while s.potrebny_snimok().is_some() {
        assert!(s.udalost(UdalostAlbumu::Snimok));
        snimok += 1;
        assert!(snimok < 20);
    }
    let nova = s.kresli(&vz, 0.5).p.body[270 * 960 + 480];
    assert_eq!(snimok, 9);
    let modra = |b: u32| b & 0xFF;
    assert!(modra(stara) < modra(prva) && modra(prva) < modra(nova), "{stara:06x} {prva:06x} {nova:06x}");
}

/// **H164 (kontrola šetriča, bod 6):** hodiny a dátum fotky ostávajú **presne v bezpečnej ploche** (bez tolerancie)
/// pri všetkých 9 polohách posunu proti vypáleniu (každá nová fotka – aj tá istá jediná – posun o ±8 bodov), pri
/// každej veľkosti písma a v každom jazyku.
#[test]
fn h164_hodiny_albumu_v_bezpecnej_ploche_pri_kazdom_posune() {
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        for j in Jazyk::VSETKY {
            let mut s = SetricAlbum::novy(st, nastavenia(false));
            s.udalost(UdalostAlbumu::Cas { hodina: 23, minuta: 59 });
            for poradie in 1..=9 {
                s.udalost(UdalostAlbumu::Fotka(Box::new(fotka(1920, 1080, 200))));
                merat_kontrast(true);
                let mut k = s.kresli(&v(j), 1.0);
                merat_kontrast(false);
                let merania: Vec<Meranie> = k.merania.take().unwrap_or_default();
                assert!(merania.len() >= 2, "hodiny aj dátum");
                for m in &merania {
                    assert!(
                        m.x >= TV_OKRAJ_BEZ_OREZANIA_X
                            && m.x + m.w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X
                            && m.y >= TV_OKRAJ_BEZ_OREZANIA_Y
                            && m.y + m.h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y,
                        "{} {} fotka {poradie}: „{}“ mimo bezpečnej plochy ({:.0}, {:.0}, {:.0} × {:.0})",
                        vp.text(),
                        j.kod(),
                        m.co,
                        m.x,
                        m.y,
                        m.w,
                        m.h
                    );
                }
            }
        }
    }
}

/// Kontrola šetriča H164: hodiny albumu majú ten istý tvar ako Domov a Nočná orchidea – „09:05“ (nula na začiatku,
/// `orchidea_lokalizacia::datum::cas`), nie „9:05“.
#[test]
fn hodiny_albumu_s_nulou_ako_nocna_orchidea() {
    let mut s = SetricAlbum::novy(StupnicaTv::REFERENCNA, nastavenia(false));
    s.udalost(UdalostAlbumu::Fotka(Box::new(fotka(1920, 1080, 128))));
    s.udalost(UdalostAlbumu::Cas { hodina: 9, minuta: 5 });
    merat_kontrast(true);
    let mut k = s.kresli(&v(Jazyk::Sk), 1.0);
    merat_kontrast(false);
    let merania: Vec<Meranie> = k.merania.take().unwrap_or_default();
    let texty: Vec<&str> = merania.iter().map(|m| m.co.as_str()).collect();
    assert!(texty.contains(&"09:05"), "hodiny albumu: {texty:?}");
    assert!(!texty.contains(&"9:05"), "hodiny albumu bez nuly: {texty:?}");
}

/// Vymyslený popis tematického obrázka (miesto; autor, licencia a zdroj) – nikdy skutočné meno.
fn popis(dlhy: bool) -> Vec<String> {
    let mut p = vec![
        "Hrad na skale nad riekou".to_string(),
        "Foto: Autor ukážky · CC BY-SA 4.0 · Wikimedia Commons".to_string(),
    ];
    if dlhy {
        p[0] =
            "Veľmi dlhý názov miesta s hradom, zámkom, kostolom, mostom, riekou a horami v pozadí – a ešte \
                ďalšie slová, ktoré sa nezmestia"
                .to_string();
    }
    p
}

/// Obdĺžniky sa prekrývajú.
fn prekryv(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// **H191 (krok 1 návrhu H185 §6):** popis obrázka vpravo dole – malé písmo (popis stupnice), biele na clone
/// dopočítanej z obrázka (≥ 4,5 : 1 na tmavej, strednej aj svetlej fotke), **presne v bezpečnej ploche** pri všetkých
/// 9 polohách posunu proti vypáleniu, nikdy cez hodiny a dátum vľavo, najviac polovica bezpečnej plochy (dlhý riadok
/// sa skráti výpustkou), najviac 2 riadky – pri každej veľkosti písma a v každom jazyku.
#[test]
fn h191_popis_citatelny_v_rohu_nekryje_hodiny() {
    let mut chyby = Vec::new();
    // H208: aj televízor, ktorý orezáva (okraje zo stupnice)
    for (vp, okraje) in VelkostPisma::VSETKY
        .into_iter()
        .flat_map(|vp| [(vp, OkrajeTv::ZIADNE), (vp, OkrajeTv::standardne(1920.0))])
    {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp)).s_okrajmi(okraje);
        for j in Jazyk::VSETKY {
            for (jas, dlhy) in [(0, false), (128, true), (255, true), (255, false)] {
                let mut s = SetricAlbum::novy(st, nastavenia(false));
                s.udalost(UdalostAlbumu::Cas { hodina: 23, minuta: 59 });
                for poradie in 1..=9 {
                    let mut f = fotka(1920, 1080, jas);
                    f.popis = popis(dlhy);
                    f.popis.push("tretí riadok sa neukáže".into());
                    s.udalost(UdalostAlbumu::Fotka(Box::new(f)));
                    merat_kontrast(true);
                    let mut k = s.kresli(&v(j), 1.0);
                    merat_kontrast(false);
                    let merania: Vec<Meranie> = k.merania.take().unwrap_or_default();
                    let meno = format!(
                        "{} {} okraje {} jas {jas} fotka {poradie}",
                        vp.text(),
                        j.kod(),
                        okraje.kod()
                    );
                    let (o, riadky) = s.obdlznik_popisu(&k, &v(j)).expect("popis");
                    assert_eq!(riadky.len(), RIADKOV_POPISU, "{meno}");
                    let hodiny = s.obdlznik_hodin(&k, &v(j)).expect("hodiny");
                    if prekryv(o, hodiny) {
                        chyby.push(format!("{meno}: popis {o:?} cez hodiny {hodiny:?}"));
                    }
                    if o.2 > DIEL_SIRKY_POPISU * (1920.0 - 2.0 * st.okraj_x()) + 0.5 {
                        chyby.push(format!("{meno}: popis široký {:.0}", o.2));
                    }
                    if dlhy != riadky[0].ends_with('…') {
                        chyby.push(format!("{meno}: skrátenie „{}“", riadky[0]));
                    }
                    let texty_popisu: Vec<&Meranie> =
                        merania.iter().filter(|m| riadky.contains(&m.co)).collect();
                    if texty_popisu.len() != RIADKOV_POPISU || merania.iter().any(|m| m.co.contains("tretí"))
                    {
                        chyby.push(format!("{meno}: riadky popisu na obrazovke {}", texty_popisu.len()));
                    }
                    for m in texty_popisu {
                        if m.najmensi + 1e-6 < 4.5 {
                            chyby.push(format!("{meno}: „{}“ {:.2} : 1", m.co, m.najmensi));
                        }
                        if m.x < st.okraj_x()
                            || m.x + m.w > 1920.0 - st.okraj_x()
                            || m.y < st.okraj_y()
                            || m.y + m.h > 1080.0 - st.okraj_y()
                        {
                            chyby.push(format!("{meno}: „{}“ mimo bezpečnej plochy", m.co));
                        }
                        if (m.velkost - st.popis.velkost).abs() > 1e-3 {
                            chyby.push(format!(
                                "{meno}: „{}“ písmo {} (popis {})",
                                m.co, m.velkost, st.popis.velkost
                            ));
                        }
                        // vpravo dole: v pravej polovici a v dolnej štvrtine
                        if m.x < 960.0 || m.y < 810.0 {
                            chyby.push(format!(
                                "{meno}: „{}“ nie je vpravo dole ({:.0}, {:.0})",
                                m.co, m.x, m.y
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// **H191:** bez popisu (rodinný album) sa nekreslí nič navyše – obraz po bode ten istý ako fotka bez poľa popisu
/// (prázdne riadky a medzery sa neberú); pri prelínaní len popis novej fotky.
#[test]
fn h191_bez_popisu_nic_navyse_a_pri_prelinani_jeden() {
    let vz = v(Jazyk::Sk);
    let mut s = SetricAlbum::novy(StupnicaTv::REFERENCNA, nastavenia(false));
    s.udalost(UdalostAlbumu::Fotka(Box::new(fotka(1920, 1080, 200))));
    s.udalost(UdalostAlbumu::Cas { hodina: 9, minuta: 5 });
    let bez = s.kresli(&vz, 0.5).p.body;
    assert!(s.obdlznik_popisu(&s.kresli(&vz, 0.5), &vz).is_none());
    let mut t = SetricAlbum::novy(StupnicaTv::REFERENCNA, nastavenia(false));
    let mut f = fotka(1920, 1080, 200);
    f.popis = vec![String::new(), "   ".into()];
    t.udalost(UdalostAlbumu::Fotka(Box::new(f)));
    t.udalost(UdalostAlbumu::Cas { hodina: 9, minuta: 5 });
    assert_eq!(t.kresli(&vz, 0.5).p.body, bez, "prázdny popis – ten istý obraz");
    // s popisom sa zmení len pravý dolný roh
    let mut u = SetricAlbum::novy(StupnicaTv::REFERENCNA, nastavenia(false));
    let mut f = fotka(1920, 1080, 200);
    f.popis = popis(false);
    u.udalost(UdalostAlbumu::Fotka(Box::new(f)));
    u.udalost(UdalostAlbumu::Cas { hodina: 9, minuta: 5 });
    let s_popisom = u.kresli(&vz, 0.5).p.body;
    let (o, _) = u.obdlznik_popisu(&u.kresli(&vz, 0.5), &vz).unwrap();
    for (i, (a, b)) in bez.iter().zip(&s_popisom).enumerate() {
        let (x, y) = ((i % 960) as f32 * 2.0, (i / 960) as f32 * 2.0);
        if a != b {
            assert!(
                x + 2.0 >= o.0 && x <= o.0 + o.2 && y + 2.0 >= o.1 && y <= o.1 + o.3,
                "bod ({x}, {y}) mimo popisu {o:?}"
            );
        }
    }
    // prelínanie: stará fotka s iným popisom – na obrazovke len popis novej
    let mut p = SetricAlbum::novy(StupnicaTv::REFERENCNA, nastavenia(true));
    let mut stara = fotka(1920, 1080, 0);
    stara.popis = vec!["Stará fotka".into()];
    p.udalost(UdalostAlbumu::Fotka(Box::new(stara)));
    let mut nova = fotka(1920, 1080, 255);
    nova.popis = vec!["Nová fotka".into()];
    p.udalost(UdalostAlbumu::Fotka(Box::new(nova)));
    assert!(p.potrebny_snimok().is_some());
    merat_kontrast(true);
    let mut k = p.kresli(&vz, 1.0);
    merat_kontrast(false);
    let texty: Vec<String> = k.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect();
    assert!(
        texty.contains(&"Nová fotka".to_string()) && !texty.contains(&"Stará fotka".to_string()),
        "{texty:?}"
    );
}

/// **H191:** meranie kreslenia šetriča album bez popisu a s popisom (mierka 0,5 – menšia rovina H145 – a 1) – len
/// ručne (`cargo test -p orchidea-tv --release --test setric_album h191_meranie -- --ignored --nocapture`).
#[test]
#[ignore = "meranie – len ručne"]
fn h191_meranie_kreslenia_albumu() {
    let vz = v(Jazyk::Sk);
    for mierka in [0.5f32, 1.0] {
        for s_popisom in [false, true] {
            let mut s = SetricAlbum::novy(StupnicaTv::REFERENCNA, nastavenia(false));
            let mut f = fotka((1920.0 * mierka) as usize, (1080.0 * mierka) as usize, 128);
            if s_popisom {
                f.popis = popis(false);
            }
            s.udalost(UdalostAlbumu::Fotka(Box::new(f)));
            s.udalost(UdalostAlbumu::Cas { hodina: 21, minuta: 5 });
            let _ = s.kresli(&vz, mierka);
            let mut casy = Vec::new();
            for _ in 0..20 {
                let t = std::time::Instant::now();
                let k = s.kresli(&vz, mierka);
                casy.push(t.elapsed().as_secs_f64() * 1000.0);
                assert!(k.p.body.iter().any(|b| *b != 0));
            }
            casy.sort_by(f64::total_cmp);
            println!(
                "H191 meranie: album mierka {mierka} popis {s_popisom}: medián {:.2} ms, najmenej {:.2} ms",
                casy[casy.len() / 2],
                casy[0]
            );
        }
    }
}

/// **H238 (vlastník 11. 12.):** šetrič Filmy – hodiny vpravo hore (polovičné oproti albumu), pod nimi dnešný dátum
/// (H253: polovičný oproti hodinám, najmenej popis), názov vľavo dole podľa jazyka (cs a sk názov servera, en pôvodný). Pri každom písme,
/// jazyku a posune proti vypáleniu: v bezpečnej ploche, čitateľné (≥ 4,5 : 1), bez prekrytia. Dátum sa prekreslí len
/// s hodinami (pri filme a zapnutých hodinách), album ostáva ako doteraz (hodiny vľavo dole).
#[test]
fn h238_setric_filmy_hodiny_vpravo_hore_nazov_vlavo_dole() {
    use orchidea_tv::album::NazovFilmu;
    use orchidea_tv::udalosti::Datum;
    let film = |jas: u32| FotkaAlbumu {
        film: Some(NazovFilmu {
            id: None,
            nazov: "Vymyšlený film".into(),
            povodny: Some("Imaginary Film".into()),
            rok: Some(2024),
        }),
        datum: None,
        ..fotka(1920, 1080, jas)
    };
    let dnes = Datum { rok: 2026, mesiac: 12, den: 12, den_v_tyzdni: 5 };
    let filmy = NastaveniaSetrica { druh: DruhSetrica::FilmyS3, ..Default::default() };
    let mut chyby = Vec::new();
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        for j in Jazyk::VSETKY {
            let mut s = SetricAlbum::novy(st, filmy);
            assert!(!s.udalost(UdalostAlbumu::Den(dnes)), "bez obrázka nič");
            s.udalost(UdalostAlbumu::Cas { hodina: 21, minuta: 5 });
            for jas in [240, 20, 128, 200] {
                s.udalost(UdalostAlbumu::Fotka(Box::new(film(jas))));
                assert!(s.je_film());
                merat_kontrast(true);
                let mut k = s.kresli(&v(j), 1.0);
                merat_kontrast(false);
                let m: Vec<Meranie> = k.merania.take().unwrap_or_default();
                let meno = format!("{} {} jas {jas}", vp.text(), j.kod());
                let nazov = if j == Jazyk::En { "Imaginary Film (2024)" } else { "Vymyšlený film (2024)" };
                let (Some(h), Some(n)) =
                    (m.iter().find(|x| x.co == "21:05"), m.iter().find(|x| x.co == nazov))
                else {
                    chyby.push(format!(
                        "{meno}: hodiny alebo názov chýbajú: {:?}",
                        m.iter().map(|x| &x.co).collect::<Vec<_>>()
                    ));
                    continue;
                };
                let Some(d) = m.iter().find(|x| x.co != "21:05" && x.co != nazov && x.co.contains("12"))
                else {
                    chyby.push(format!("{meno}: dátum chýba"));
                    continue;
                };
                if h.x + h.w < 1920.0 * 0.6 || h.y > 1080.0 * 0.3 {
                    chyby.push(format!("{meno}: hodiny nie vpravo hore ({:.0}, {:.0})", h.x, h.y));
                }
                // H253 (vlastník 12. 12.: „dátum na polovicu“): polovica hodín – pri bežnom písme ho drží najmenší
                // povolený rez (popis), preto najviac 0,72 a najmenej 0,35 veľkosti hodín
                if d.y < h.y + h.h || d.velkost > h.velkost * 0.72 || d.velkost < h.velkost * 0.35 {
                    chyby.push(format!(
                        "{meno}: dátum pod hodinami, polovičný ({} / {})",
                        d.velkost, h.velkost
                    ));
                }
                if n.x > 1920.0 * 0.3 || n.y < 1080.0 * 0.7 {
                    chyby.push(format!("{meno}: názov nie vľavo dole ({:.0}, {:.0})", n.x, n.y));
                }
                let album = orchidea_vzhlad::prvky_tv::rez_hodin(&st, 1.4).velkost;
                if (h.velkost - album / 2.0).abs() > 2.0 {
                    chyby.push(format!("{meno}: hodiny {} – polovica albumu {album}", h.velkost));
                }
                for x in &m {
                    let v_ploche = x.x >= TV_OKRAJ_BEZ_OREZANIA_X
                        && x.x + x.w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X
                        && x.y >= TV_OKRAJ_BEZ_OREZANIA_Y
                        && x.y + x.h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y;
                    if !v_ploche {
                        chyby.push(format!("{meno}: „{}“ mimo bezpečnej plochy", x.co));
                    }
                    if !x.ikona && x.najmensi + 1e-6 < 4.5 {
                        chyby.push(format!("{meno}: „{}“ kontrast {:.2}", x.co, x.najmensi));
                    }
                }
                for (i, a) in m.iter().enumerate() {
                    for b in &m[i + 1..] {
                        if a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y {
                            chyby.push(format!("{meno}: „{}“ cez „{}“", a.co, b.co));
                        }
                    }
                }
            }
            // dátum: nový deň prekreslí (s hodinami), ten istý nie
            assert!(!s.udalost(UdalostAlbumu::Den(dnes)));
            assert!(s.udalost(UdalostAlbumu::Den(Datum { den: 13, den_v_tyzdni: 6, ..dnes })));
        }
    }
    // bez hodín: ani dátum, len názov
    let mut s = SetricAlbum::novy(StupnicaTv::REFERENCNA, NastaveniaSetrica { hodiny: false, ..filmy });
    s.udalost(UdalostAlbumu::Fotka(Box::new(film(128))));
    assert!(!s.udalost(UdalostAlbumu::Den(dnes)));
    assert!(s.obdlznik_hodin(&s.kresli(&v(Jazyk::Sk), 0.5), &v(Jazyk::Sk)).is_none());
    // album: hodiny ostávajú vľavo dole
    let mut a = SetricAlbum::novy(StupnicaTv::REFERENCNA, nastavenia(false));
    a.udalost(UdalostAlbumu::Fotka(Box::new(fotka(1920, 1080, 128))));
    a.udalost(UdalostAlbumu::Cas { hodina: 21, minuta: 5 });
    assert!(!a.udalost(UdalostAlbumu::Den(dnes)), "album dnešný dátum neukazuje");
    let k = a.kresli(&v(Jazyk::Sk), 0.5);
    let (x, y, _, _) = a.obdlznik_hodin(&k, &v(Jazyk::Sk)).unwrap();
    assert!(x < 300.0 && y > 700.0, "album: hodiny vľavo dole ({x}, {y})");
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// **H466 (vlastník 26. 12.):** šetrič Filmy pozná id ukázaného titulu (OK na šetriči otvorí jeho detail); album bez
/// filmu ani film bez id nič; po ďalšom obrázku id nového titulu.
#[test]
fn h466_setric_filmy_id_ukazaneho_titulu() {
    use orchidea_tv::album::NazovFilmu;
    let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::VSETKY[0]));
    let filmy = NastaveniaSetrica { druh: DruhSetrica::FilmyS3, ..Default::default() };
    let mut s = SetricAlbum::novy(st, filmy);
    assert_eq!(s.id_titulu(), None, "bez obrázka nič");
    s.udalost(UdalostAlbumu::Fotka(Box::new(fotka(1920, 1080, 128))));
    assert_eq!(s.id_titulu(), None, "obrázok bez filmu (album) – OK len zavrie");
    let film = |id: Option<&str>| FotkaAlbumu {
        film: Some(NazovFilmu { id: id.map(str::to_owned), nazov: "Film".into(), ..Default::default() }),
        ..fotka(1920, 1080, 128)
    };
    s.udalost(UdalostAlbumu::Fotka(Box::new(film(None))));
    assert_eq!(s.id_titulu(), None, "film bez id – OK len zavrie");
    s.udalost(UdalostAlbumu::Fotka(Box::new(film(Some("t1")))));
    assert_eq!(s.id_titulu(), Some("t1"));
    s.udalost(UdalostAlbumu::Fotka(Box::new(film(Some("t2")))));
    assert_eq!(s.id_titulu(), Some("t2"), "id nového obrázka (aj počas prelínania)");
}

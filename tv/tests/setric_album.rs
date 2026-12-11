//! Šetrič obrazovky – rodinný album (vlastník 7. 12.): fotka na celú plochu s rozmazaným pozadím, hodiny a dátum
//! fotky čitateľné nad každou fotkou (clona dopočítaná z fotky), v bezpečnej ploche; prelínanie len keď je zapnuté
//! a len počas neho snímky; bez fotky čierna plocha; v 4K fotka 1 : 1.

use orchidea_tv::album::{FotkaAlbumu, SetricAlbum, UdalostAlbumu};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::nastavenia::{DruhSetrica, NastaveniaSetrica};
use orchidea_tv::s3::Plagat;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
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
    FotkaAlbumu { obraz: Plagat { body, w, h }, datum: Some((2025, 12, 24)) }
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

//! **H383 (vlastník 23. 12. 2026):** panel Počasie na Domove – rozloženie 3, 5 a 7 dní v 1920 × 1080 aj
//! 1280 × 720, slovensky, česky a anglicky, bez prekrytia a všetko vo vnútri panela; ikona pre každý kód WMO;
//! kontrast textu na karte; počet dní na Domove.

use orchidea_tv::domov::{DNI_POCASIA, Usporiadanie, panely, platne_dni_pocasia};
use orchidea_tv::kreslenie::{self, Vzhlad, farby_karty_pocasia, rozlozenie_pocasia};
use orchidea_tv::navigacia::Obdlznik;
use orchidea_tv::texty::Jazyk;
use orchidea_tv::udalosti::{Cas, Datum, DenPredpovede, Pocasie, StavPocasia, UdajeDomova};
use orchidea_tv::{Domov, PocasieDomova};
use orchidea_vzhlad::ikony_pocasia::IkonaPocasia;
use orchidea_vzhlad::kontrast::pomer;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{MeraniaObrazovky, OkrajeTv, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::TEMY;

/// Počasie s 7 dňami – široké teploty (mráz −25 °C), dlhá obec a východ a západ slnka.
fn pocasie(obec: &str) -> Pocasie {
    let kody = [0u8, 2, 61, 73, 45, 95, 82];
    Pocasie {
        obec: obec.into(),
        teplota_c: -12,
        stav: StavPocasia::Sneh,
        predpoved: (0..7)
            .map(|i| DenPredpovede {
                den_v_tyzdni: (i % 7 + 1) as u8,
                stav: StavPocasia::Dazd,
                max_c: [-12, 4, 25, -1, 3, 9, -10][i],
                min_c: [-25, 1, 19, -6, -2, 4, -14][i],
                kod: Some(kody[i]),
            })
            .collect(),
        pocitova_c: Some(-19),
        vietor_kmh: Some(104),
        zrazky_mm: Some(12.4),
        hodiny: Vec::new(),
        kod: Some(75),
        je_den: Some(true),
        vychod: Some("07:43".into()),
        zapad: Some("16:02".into()),
    }
}

fn prekryva(a: Obdlznik, b: Obdlznik) -> bool {
    a.w > 0.0
        && b.w > 0.0
        && a.x < b.x + b.w - 0.5
        && b.x < a.x + a.w - 0.5
        && a.y < b.y + b.h - 0.5
        && b.y < a.y + a.h - 0.5
}

fn vnutri(a: Obdlznik, b: Obdlznik) -> bool {
    a.x >= b.x - 0.5 && a.y >= b.y - 0.5 && a.x + a.w <= b.x + b.w + 0.5 && a.y + a.h <= b.y + b.h + 0.5
}

/// Časti rozloženia sú vo vnútri panela (s okrajom textu 12 bodov), neprekrývajú sa, dni sú pod deliacou čiarou
/// a ich ikony majú aspoň 36 bodov, dnešok je nad čiarou.
fn skontroluj(ro: &kreslenie::RozlozeniePocasia, po: Obdlznik, meno: &str, chyby: &mut Vec<String>) {
    let mut casti: Vec<(String, Obdlznik)> = vec![
        ("obec".into(), ro.obec),
        ("ikona dnes".into(), ro.ikona_dnes),
        ("teplota".into(), ro.teplota),
        ("text dnes".into(), ro.text_dnes),
        ("zdroj".into(), ro.zdroj),
    ];
    if let Some(s) = ro.slnko {
        casti.push(("slnko".into(), s));
    }
    for (i, (_, ik, tep)) in ro.dni.iter().enumerate() {
        casti.push((format!("ikona dňa {i}"), *ik));
        casti.push((format!("teploty dňa {i}"), *tep));
        if ik.y < ro.ciara_y || tep.y < ro.ciara_y {
            chyby.push(format!("{meno}: deň {i} nad deliacou čiarou"));
        }
        if ik.w < 35.9 {
            chyby.push(format!("{meno}: ikona dňa {i} {:.0} bodov", ik.w));
        }
    }
    if ro.ikona_dnes.y + ro.ikona_dnes.h > ro.ciara_y || ro.text_dnes.y + ro.text_dnes.h > ro.ciara_y {
        chyby.push(format!("{meno}: dnes zasahuje pod deliacu čiaru"));
    }
    // ikona dnes smie siahať o 8 bodov do ľavého okraja (opticky – priehľadný okraj ikony)
    let panel = Obdlznik::novy(po.x + 12.0, po.y + 12.0, po.w - 24.0, po.h - 24.0);
    for (m, o) in &casti {
        if !vnutri(*o, panel) {
            chyby.push(format!("{meno}: {m} mimo panela {o:?}"));
        }
    }
    for (i, (ma, a)) in casti.iter().enumerate() {
        for (mb, b) in &casti[i + 1..] {
            if prekryva(*a, *b) {
                chyby.push(format!("{meno}: {ma} a {mb} sa prekrývajú"));
            }
        }
    }
}

/// Rozloženie 3 / 5 / 7 dní pri každom písme Mozaiky, v 1080p aj 720p a v troch jazykoch: všetko vo vnútri panela,
/// nič sa neprekrýva, dni pod deliacou čiarou a nad riadkom zdroja, ikony nie menšie ako 36 bodov (pri 3 dňoch
/// väčšie ako pri 7).
#[test]
fn h383_rozlozenie_bez_prekrytia() {
    let mut chyby = Vec::new();
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        if Usporiadanie::pre(&st) != Usporiadanie::Mozaika {
            continue;
        }
        let po = panely(&st)[2];
        for mierka in [1.0, 2.0 / 3.0] {
            let k = Kreslic::novy(1920.0, 1080.0, mierka, 0);
            for obec in ["Bratislava", "Nová Ves nad Žitavou pri Vrábľoch"] {
                let p = pocasie(obec);
                let mut ikona_dna = Vec::new();
                for n in DNI_POCASIA {
                    let ro = rozlozenie_pocasia(&k, &st, &p, po, usize::from(n));
                    let meno = format!("{vp:?} mierka {mierka:.2} {n} dní {obec}");
                    if ro.dni.len() != usize::from(n) {
                        chyby.push(format!("{meno}: {} dní", ro.dni.len()));
                    }
                    skontroluj(&ro, po, &meno, &mut chyby);
                    ikona_dna.push(ro.dni.first().map_or(0.0, |d| d.1.w));
                }
                if ikona_dna[0] <= ikona_dna[2] {
                    chyby.push(format!(
                        "{vp:?} {obec}: ikony pri 3 dňoch ({:.0}) nie sú väčšie ako pri 7 ({:.0})",
                        ikona_dna[0], ikona_dna[2]
                    ));
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// **H412 (meranie H409):** rozloženie aj pri orezaní televízora (okraje 36 × 16) – každé písmo, každý televízor
/// od 50 po 200 cm, pri ktorom je Domov v Mozaike, 3, 5 aj 7 dní, 1080p aj 720p: všetko vo vnútri panela, nad
/// riadkom zdroja a bez prekrytia (pri väčšom písme a orezaní úsporný variant, prípadne menej dní). Pred H412 tu
/// pri písme Väčšie 105 cm a Najväčšie 140 cm siahali teploty dní cez riadok zdroja pod okraj panela.
#[test]
fn h412_rozlozenie_pri_orezani() {
    let mut chyby = Vec::new();
    let mut rozlozeni = 0;
    for vp in VelkostPisma::VSETKY {
        for okraje in [OkrajeTv::ZIADNE, OkrajeTv::standardne(1920.0)] {
            for sw in (50u8..=200).step_by(5) {
                let sh = (u32::from(sw) * 9 / 16) as u8;
                let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp)).s_okrajmi(okraje);
                if Usporiadanie::pre(&st) != Usporiadanie::Mozaika {
                    continue;
                }
                let po = panely(&st)[2];
                for mierka in [1.0, 2.0 / 3.0] {
                    let k = Kreslic::novy(1920.0, 1080.0, mierka, 0);
                    for obec in ["Bratislava", "Nová Ves nad Žitavou pri Vrábľoch"] {
                        let p = pocasie(obec);
                        for n in DNI_POCASIA {
                            let ro = rozlozenie_pocasia(&k, &st, &p, po, usize::from(n));
                            rozlozeni += 1;
                            let meno = format!(
                                "{vp:?} {sw} cm okraje {} mierka {mierka:.2} {n} dní {obec}",
                                okraje.kod()
                            );
                            if ro.dni.is_empty() || ro.dni.len() > usize::from(n) {
                                chyby.push(format!("{meno}: {} dní", ro.dni.len()));
                            }
                            skontroluj(&ro, po, &meno, &mut chyby);
                        }
                    }
                }
            }
        }
    }
    assert!(rozlozeni > 100, "len {rozlozeni} rozložení");
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

fn udaje(p: Pocasie) -> UdajeDomova {
    UdajeDomova {
        cas: Cas { hodina: 20, minuta: 45 },
        datum: Datum { rok: 2026, mesiac: 12, den: 23, den_v_tyzdni: 3 },
        meniny: Vec::new(),
        pocasie: PocasieDomova::Udaje(p),
        pokracovanie: Vec::new(),
        novinky: Vec::new(),
        zdroje: Vec::new(),
        aplikacie: Vec::new(),
    }
}

/// Domov sa nakreslí s 3, 5 aj 7 dňami (1080p aj 720p, každá téma, tri jazyky) a mimo panela Počasie je obraz
/// rovnaký pri každom počte dní (panel nič nepresahuje).
#[test]
fn h383_domov_kresli_3_5_7_dni() {
    for t in TEMY {
        for (j, mierka) in [(Jazyk::Sk, 1.0), (Jazyk::Cs, 2.0 / 3.0), (Jazyk::En, 1.0)] {
            let v = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
            let po = panely(&StupnicaTv::REFERENCNA)[2];
            let mut obrazy = Vec::new();
            for n in DNI_POCASIA {
                let mut d = Domov::novy(udaje(pocasie("Bratislava")));
                d.nastav_dni_pocasia(n);
                obrazy.push(kreslenie::domov(&d, &v, mierka).p);
            }
            let p0 = &obrazy[0];
            // okraj panela s rezervou na tieň (12 + 30 bodov)
            let r = 44.0;
            let (x0, y0) = (((po.x - r) * mierka) as usize, ((po.y - r) * mierka) as usize);
            let (x1, y1) = (((po.x + po.w + r) * mierka) as usize, ((po.y + po.h + r) * mierka) as usize);
            for p in &obrazy[1..] {
                let mut rozdiel = 0;
                for y in 0..p.vyska {
                    for x in 0..p.sirka {
                        let v_paneli = (x0..x1).contains(&x) && (y0..y1).contains(&y);
                        if !v_paneli && p.body[y * p.sirka + x] != p0.body[y * p0.sirka + x] {
                            rozdiel += 1;
                        }
                    }
                }
                assert_eq!(rozdiel, 0, "{}: {rozdiel} bodov mimo panela Počasie sa zmenilo", t.meno);
            }
        }
    }
}

/// Text na karte Počasie má voči jej ploche aspoň 4,5 : 1 (WCAG 1.4.3) v každej téme – aj mätový akcent a teploty.
#[test]
fn h383_kontrast_karty() {
    for t in TEMY {
        let f = farby_karty_pocasia(t);
        let plochy: Vec<u32> = match f.podklad {
            Some((a, b)) => vec![a, b],
            None => vec![f.plocha],
        };
        for pl in plochy {
            for (m, c) in [("text", f.text), ("druhý text", f.text_druhy), ("akcent", f.akcent)] {
                let r = pomer(c, pl);
                assert!(r >= 4.5, "{}: {m} {c:06X} na {pl:06X} len {r:.2} : 1", t.meno);
            }
            for c in [-12i16, 4, 30] {
                let ft = orchidea_vzhlad::prvky_tv::farba_teploty(t, c, f.plocha);
                assert!(pomer(ft, pl) >= 4.5, "{}: teplota {c} °C {ft:06X} na {pl:06X}", t.meno);
            }
        }
    }
}

/// Počet dní na Domove: len 3, 5, 7 (iné = 3); zmena = nová verzia počasia (uložené kusy panela neplatia).
#[test]
fn h383_pocet_dni_na_domove() {
    let mut d = Domov::novy(udaje(pocasie("Bratislava")));
    assert_eq!(d.dni_pocasia(), 3);
    let v = d.verzia_pocasia();
    assert!(!d.nastav_dni_pocasia(3));
    assert!(d.nastav_dni_pocasia(7));
    assert_ne!(d.verzia_pocasia(), v);
    assert_eq!(d.dni_pocasia(), 7);
    assert!(d.nastav_dni_pocasia(4), "neplatné → predvolené 3");
    assert_eq!(d.dni_pocasia(), 3);
    assert_eq!((platne_dni_pocasia(5), platne_dni_pocasia(0), platne_dni_pocasia(9)), (5, 3, 3));
}

/// Každý kód WMO, ktorý posiela Open-Meteo, má popis v troch jazykoch (nie prázdny).
#[test]
fn h383_popis_kazdej_ikony() {
    for kod in [
        0u8, 1, 2, 3, 45, 48, 51, 53, 55, 56, 57, 61, 63, 65, 66, 67, 71, 73, 75, 77, 80, 81, 82, 85, 86, 95,
        96, 99,
    ] {
        for den in [true, false] {
            let i = IkonaPocasia::z_wmo(kod, den);
            for j in Jazyk::VSETKY {
                assert!(!orchidea_tv::texty::popis_ikony(j, i).is_empty(), "kód {kod} {i:?} {j:?}");
            }
        }
    }
}

//! **H435 – Klaviatúra na hernom rámci H436:** rozsah klaviatúry, tvary a farby tónov, hra „nota čaká“ USB
//! klávesnicou (chybný tón tichšie, nota čaká), ovládač (výber klávesu, jedno tlačidlo, pauza stíši všetko), hra
//! v rytme s tikmi až po výsledok; čitateľnosť úvodu, kola a výsledku pri 3 televízoroch × 4 veľkostiach písma
//! × 3 jazykoch (bezpečná plocha, nie menšie ako popis, bez prekrytia, kontrast).

use lyra_klaviatura::abc::citaj;
use lyra_klaviatura::klavesy::Klavesnica;
use orchidea_tv::Kluc;
use orchidea_tv::hry::klaviatura::{
    Klaviatura, PrikazKlaviatury, Rezim, RiadokUvodu, SILA, SILA_INAK, Styl, Tvar, cierny, farba, meno,
    rozsah, tvar,
};
use orchidea_tv::hry::profil::Profil;
use orchidea_tv::hry::ramec::Faza;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

const PLNE: bool = cfg!(target_arch = "x86_64");
const J: Jazyk = Jazyk::Sk;

fn st(sw: u8, sh: u8, vp: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp))
}

fn bezna() -> StupnicaTv {
    st(95, 54, VelkostPisma::Bezne)
}

fn oda() -> lyra_klaviatura::abc::Skladba {
    let (_, t) = lyra_klaviatura::SKLADBY.iter().find(|(m, _)| *m == "oda-na-radost").unwrap();
    citaj(t).unwrap()
}

/// Kód evdev, ktorý pri oktáve 0 hrá tón `nota`.
fn kod(nota: u8) -> u16 {
    let k = Klavesnica::default();
    (0u16..120).find(|&c| k.ton(c) == Some(nota)).unwrap_or_else(|| panic!("tón {nota} nie je na klávesnici"))
}

/// Zahrá tón USB klávesnicou (posunie oktávu klávesmi − a =, ak treba) a pustí ho; vráti zvuk stlačenia.
fn zahraj(h: &mut Klaviatura, oktava: &mut i32, nota: u8) -> Vec<PrikazKlaviatury> {
    let treba = (i32::from(nota) - 60).div_euclid(12).max((i32::from(nota) - 60 - 18 + 11).div_euclid(12));
    while *oktava > treba {
        h.klaves(12, true);
        h.klaves(12, false);
        *oktava -= 1;
    }
    while *oktava < treba {
        h.klaves(13, true);
        h.klaves(13, false);
        *oktava += 1;
    }
    let c = kod((i32::from(nota) - 12 * *oktava) as u8);
    let o = h.klaves(c, true).zvuk;
    h.klaves(c, false);
    o
}

#[test]
fn rozsah_tvary_farby_a_mena() {
    let s = citaj("L:1/4\nK:C\nC D E F G|\n").unwrap();
    assert_eq!(rozsah(&s.noty), (60, 84), "dve oktávy od c¹");
    let s = citaj("L:1/4\nK:C\nG, c' |\n").unwrap();
    let (od, po) = rozsah(&s.noty);
    assert!(od == 48 && po >= 84 && !cierny(po), "{od}–{po}");
    assert_eq!(
        (tvar(60), tvar(61), tvar(64), tvar(71)),
        (Tvar::Kruh, Tvar::Kruh, Tvar::Trojuholnik, Tvar::Hviezda)
    );
    assert_eq!((meno(70), meno(71), meno(66)), ("B", "H", "Fis"));
    let farby: std::collections::BTreeSet<u32> = (60..72).map(farba).collect();
    assert_eq!(farby.len(), 12, "12 odtieňov");
    assert_eq!(farba(60), farba(72), "farba podľa triedy výšky");
}

#[test]
fn nota_caka_usb_klavesnicou_az_po_vysledok() {
    let mut h = Klaviatura::nova(bezna(), vec![oda()], Profil::PokojneTempo, 100);
    assert_eq!(h.rezim(), Rezim::NotaCaka);
    assert_eq!(h.faza(), Faza::Uvod);
    // na úvode kláves len zaznie (voľná hra)
    let o = h.klaves(kod(60), true);
    assert_eq!(o.zvuk, [PrikazKlaviatury::Stlac { nota: 60, sila: SILA }]);
    assert_eq!(h.klaves(kod(60), false).zvuk, [PrikazKlaviatury::Pusti { nota: 60 }]);
    assert!(h.kluc(Kluc::Ok, J).prekreslit);
    assert_eq!(h.faza(), Faza::Kolo);
    assert_eq!(h.na_rade().0, Some(64));
    // chybný tón: tichšie, nota čaká
    let o = h.klaves(kod(62), true);
    assert_eq!(o.zvuk, [PrikazKlaviatury::Stlac { nota: 62, sila: SILA_INAK }]);
    h.klaves(kod(62), false);
    assert_eq!(h.na_rade().0, Some(64));
    // celá melódia (aj g pod c¹ – posun oktávy)
    let tony: Vec<u8> = oda().noty.iter().map(|n| n.nota).collect();
    let mut oktava = 0;
    for (i, n) in tony.iter().enumerate() {
        assert_eq!(h.na_rade().0, Some(*n), "tón {i}");
        let o = zahraj(&mut h, &mut oktava, *n);
        assert!(o.contains(&PrikazKlaviatury::Stlac { nota: *n, sila: SILA }), "{i}: {o:?}");
    }
    assert_eq!(h.faza(), Faza::Vysledok);
    assert_eq!(h.pochvala(J), "Výborne!");
    assert_eq!(h.texty_vysledku(J), [format!("Zahrané tóny: {}", tony.len())]);
    // znova
    h.kluc(Kluc::Ok, J);
    assert_eq!((h.faza(), h.pozicia().0), (Faza::Kolo, 0));
}

#[test]
fn ovladac_vyber_jedno_tlacidlo_a_pauza() {
    let mut h = Klaviatura::nova(bezna(), vec![oda()], Profil::PokojneTempo, 100);
    h.kluc(Kluc::Ok, J);
    // výber klávesu šípkami: začína na prvom tóne (e¹)
    h.kluc(Kluc::Vlavo, J);
    h.kluc(Kluc::Vpravo, J);
    let o = h.kluc(Kluc::Ok, J);
    assert_eq!(o.zvuk, [PrikazKlaviatury::Stlac { nota: 64, sila: SILA }]);
    assert_eq!(h.pozicia().0, 1);
    let o = h.kluc(Kluc::Ok, J);
    assert_eq!(
        o.zvuk,
        [PrikazKlaviatury::Pusti { nota: 64 }, PrikazKlaviatury::Stlac { nota: 64, sila: SILA }]
    );
    // jedno tlačidlo: každé OK zahrá ďalší tón piesne
    h.nastav_jedno_tlacidlo(true);
    let o = h.kluc(Kluc::Ok, J);
    assert_eq!(o.zvuk[1], PrikazKlaviatury::Stlac { nota: 65, sila: SILA });
    assert_eq!(h.pozicia().0, 3);
    // pauza: stíši držané tóny, klávesy klávesnice idú do prázdna
    h.klaves(kod(67), true);
    let o = h.kluc(Kluc::Spat, J);
    assert!(
        o.zvuk.contains(&PrikazKlaviatury::Pusti { nota: 67 })
            && o.zvuk.contains(&PrikazKlaviatury::Pusti { nota: 65 })
    );
    assert!(h.klaves(kod(60), true).zvuk.is_empty());
    assert!(h.kresli_pauzu(&Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: J }, 1.0).is_some());
    h.kluc(Kluc::Ok, J);
    assert_eq!(h.faza(), Faza::Kolo, "Pokračovať");
    h.kluc(Kluc::Spat, J);
    h.kluc(Kluc::Vpravo, J);
    let o = h.kluc(Kluc::Ok, J);
    assert!(o.odchod, "Skončiť");
}

#[test]
fn v_rytme_s_tikmi_az_po_vysledok() {
    let mut h = Klaviatura::nova(bezna(), vec![oda()], Profil::Zaklad, 100);
    assert_eq!(h.rezim(), Rezim::VRytme);
    assert!(!h.potrebuje_tiky(), "na úvode čas nebeží");
    h.kluc(Kluc::Ok, J);
    assert!(h.potrebuje_tiky());
    let s = oda();
    let mt = 60_000.0 / (s.tempo * 480.0);
    let mut cas = 0.0;
    let mut oktava = 0;
    for n in &s.noty {
        let t = n.zaciatok as f64 * mt;
        h.tik(t - cas);
        cas = t;
        zahraj(&mut h, &mut oktava, n.nota);
    }
    let mut kroky = 0;
    while h.faza() == Faza::Kolo && kroky < 1000 {
        h.tik(40.0);
        kroky += 1;
    }
    assert_eq!(h.faza(), Faza::Vysledok);
    assert!(!h.potrebuje_tiky());
    assert_eq!(h.pochvala(J), "Výborne!");
    let v = h.texty_vysledku(J);
    assert!(v[1].ends_with(&s.noty.len().to_string()), "séria cez celú skladbu: {v:?}");
    // zmeškané noty bez stlačenia: koniec príde aj tak a pochvala ostane pozitívna
    let mut nic = Klaviatura::nova(bezna(), vec![oda()], Profil::Expert, 120);
    nic.kluc(Kluc::Ok, J);
    for _ in 0..2_000 {
        nic.tik(50.0);
    }
    assert_eq!(nic.faza(), Faza::Vysledok);
    assert_eq!(nic.pochvala(J), "Skvelý začiatok!");
}

#[test]
fn obrazovky_citatelne_pri_kazdej_velkosti_televizore_a_jazyku() {
    let televizory: &[(u8, u8)] = if PLNE { &[(70, 39), (95, 54), (143, 80)] } else { &[(95, 54)] };
    let okraj = (TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y);
    let mut chyby = Vec::new();
    for &(sw, sh) in televizory {
        for vp in VelkostPisma::VSETKY {
            let stup = st(sw, sh, vp);
            let mut stavy: Vec<(&str, Klaviatura)> = Vec::new();
            let uvod = Klaviatura::nova(stup, vec![oda()], Profil::Zaklad, 100);
            let mut kolo = Klaviatura::nova(stup, vec![oda()], Profil::PokojneTempo, 100);
            kolo.kluc(Kluc::Ok, J);
            let mut rytmus = Klaviatura::nova(stup, vec![oda()], Profil::Pokrocile, 100);
            rytmus.kluc(Kluc::Ok, J);
            rytmus.tik(10.0);
            rytmus.klaves(kod(62), true);
            let mut vysledok = Klaviatura::nova(stup, vec![oda()], Profil::Expert, 120);
            vysledok.kluc(Kluc::Ok, J);
            for _ in 0..2_000 {
                vysledok.tik(50.0);
            }
            let mut dazd = Klaviatura::nova(stup, vec![oda()], Profil::Zaklad, 100);
            dazd.kluc(Kluc::Ok, J);
            dazd.tik(1_200.0);
            dazd.klaves(kod(64), true);
            let mut dazd_caka = Klaviatura::nova(stup, vec![oda()], Profil::PokojneTempo, 100);
            dazd_caka.nastav_styl(Styl::DazdNot);
            dazd_caka.kluc(Kluc::Ok, J);
            stavy.extend([
                ("úvod", uvod),
                ("kolo", kolo),
                ("v rytme", rytmus),
                ("dážď nôt", dazd),
                ("dážď nôt – nota čaká", dazd_caka),
                ("výsledok", vysledok),
            ]);
            for (meno_stavu, h) in &stavy {
                for j in Jazyk::VSETKY {
                    let n = format!("{sw}×{sh} {} {meno_stavu} {}", vp.text(), j.kod());
                    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                    merat_kontrast(true);
                    let mut k = h.kresli(&v, 1.0);
                    merat_kontrast(false);
                    let merania: Vec<Meranie> = k.merania.take().unwrap_or_default();
                    for x in &merania {
                        if let Some(min) = pozadovany_kontrast(&NOC, x, true)
                            && x.najmensi + 1e-6 < min
                        {
                            chyby.push(format!("{n}: „{}“ {:.2} : 1, treba {min}", x.co, x.najmensi));
                        }
                    }
                    let texty: Vec<&Meranie> =
                        merania.iter().filter(|x| !x.ikona && !x.co.trim().is_empty()).collect();
                    if texty.len() < 3 {
                        chyby.push(format!("{n}: len {} textov", texty.len()));
                    }
                    for x in &texty {
                        let v_ploche = x.x >= okraj.0 - 0.5
                            && x.x + x.w <= stup.sirka_plochy - okraj.0 + 0.5
                            && x.y >= okraj.1 - 0.5
                            && x.y + x.h <= 1080.0 - okraj.1 + 0.5;
                        if !v_ploche {
                            chyby.push(format!(
                                "{n}: „{}“ mimo bezpečnej plochy {:?}",
                                x.co,
                                (x.x, x.y, x.w, x.h)
                            ));
                        }
                        if x.velkost + 1e-3 < stup.popis.velkost {
                            chyby.push(format!("{n}: „{}“ menší ako popis", x.co));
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
            }
        }
    }
    chyby.sort();
    chyby.dedup();
    assert!(chyby.is_empty(), "{} chýb:\n{}", chyby.len(), chyby.join("\n"));
}

#[test]
fn dazd_not_pada_v_rytme_a_stoji_pri_nota_caka() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: J };
    let mut h = Klaviatura::nova(bezna(), vec![oda()], Profil::Zaklad, 100);
    assert_eq!(h.styl(), Styl::DazdNot, "predvolený mimo Pokojného tempa");
    h.kluc(Kluc::Ok, J);
    let (_, y, _, vyska) = h.oblast_pohybu();
    let pasmo = |k: &orchidea_vzhlad::kreslic::Kreslic| -> Vec<u32> {
        let (w, y0, y1) = (k.p.sirka, y as usize, (y + vyska * 0.5) as usize);
        k.p.body[y0 * w..y1 * w].to_vec()
    };
    let a = pasmo(&h.kresli(&v, 1.0));
    h.tik(100.0);
    let b = pasmo(&h.kresli(&v, 1.0));
    assert_ne!(a, b, "pásy sa po tiku posunú");
    // nota čaká: bez tikov sa nič nehýbe, po správnom tóne sa posunie
    let mut c = Klaviatura::nova(bezna(), vec![oda()], Profil::PokojneTempo, 100);
    c.nastav_styl(Styl::DazdNot);
    c.kluc(Kluc::Ok, J);
    assert!(!c.potrebuje_tiky());
    let p1 = pasmo(&c.kresli(&v, 1.0));
    c.tik(500.0);
    assert_eq!(p1, pasmo(&c.kresli(&v, 1.0)), "pri čakaní stojí");
    c.klaves(kod(64), true);
    c.klaves(kod(64), false);
    assert_ne!(p1, pasmo(&c.kresli(&v, 1.0)), "po správnom tóne ďalšia nota");
    // znova zachová štýl
    let mut d = Klaviatura::nova(bezna(), vec![oda()], Profil::Expert, 120);
    d.nastav_styl(Styl::Majak);
    d.kluc(Kluc::Ok, J);
    for _ in 0..2_000 {
        d.tik(50.0);
    }
    assert_eq!(d.faza(), Faza::Vysledok);
    d.kluc(Kluc::Ok, J);
    assert_eq!((d.faza(), d.styl()), (Faza::Kolo, Styl::Majak));
}

#[test]
fn uvod_vyber_skladby_profilu_stylu_a_rychlosti() {
    let skladby: Vec<_> = lyra_klaviatura::SKLADBY.iter().map(|(_, t)| citaj(t).unwrap()).collect();
    let mut h = Klaviatura::nova(bezna(), skladby, Profil::Zaklad, 100);
    assert_eq!(h.riadok(), RiadokUvodu::Zacat, "OK hneď začne");
    for _ in 0..10 {
        h.kluc(Kluc::Hore, J);
    }
    assert_eq!(h.riadok(), RiadokUvodu::Skladba);
    assert_eq!(h.nazov_skladby(), "Tichá noc");
    assert!(h.kluc(Kluc::Vpravo, J).prekreslit);
    assert_eq!(h.nazov_skladby(), "Óda na radosť");
    h.kluc(Kluc::Vlavo, J);
    h.kluc(Kluc::Vlavo, J);
    assert_eq!(h.nazov_skladby(), "Kánon D", "dokola");
    assert_eq!(h.text_riadku(RiadokUvodu::Skladba, J), "Skladba: Kánon D");
    // profil: Pokojné tempo prepne štýl na Maják a rýchlosť ostane v rozsahu
    h.kluc(Kluc::Dole, J);
    h.kluc(Kluc::Vlavo, J);
    assert_eq!((h.profil(), h.styl()), (Profil::PokojneTempo, Styl::Majak));
    assert_eq!(h.text_riadku(RiadokUvodu::Profil, J), "Profil: Pokojné tempo");
    h.kluc(Kluc::Dole, J);
    h.kluc(Kluc::Vpravo, J);
    assert_eq!(h.styl(), Styl::DazdNot);
    h.kluc(Kluc::Dole, J);
    for _ in 0..3 {
        h.kluc(Kluc::Vlavo, J);
    }
    assert_eq!(h.rychlost(), 70);
    assert_eq!(h.text_riadku(RiadokUvodu::Rychlost, J), "Rýchlosť: 70 %");
    h.kluc(Kluc::Dole, J);
    h.kluc(Kluc::Vpravo, J);
    assert_eq!(h.text_riadku(RiadokUvodu::MenaTonov, J), "Mená tónov: nie");
    // zamknutý profil sa nezmení
    h.zamkni_profil(true);
    for _ in 0..3 {
        h.kluc(Kluc::Hore, J);
    }
    assert_eq!(h.riadok(), RiadokUvodu::Profil);
    assert!(!h.kluc(Kluc::Vpravo, J).prekreslit);
    assert_eq!(h.profil(), Profil::PokojneTempo);
    // začať z ktoréhokoľvek riadku: Kánon D, nota čaká, Dážď nôt
    h.kluc(Kluc::Ok, J);
    assert_eq!((h.faza(), h.rezim(), h.styl()), (Faza::Kolo, Rezim::NotaCaka, Styl::DazdNot));
    assert_eq!(h.na_rade().0, Some(78), "Kánon D začína fis²");
}

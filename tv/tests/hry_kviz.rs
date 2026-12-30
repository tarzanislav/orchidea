//! **H436 – kvízové kolo a Rýchlopočty:** priebeh hry (úvod, odpoveď číslicou aj šípkami a OK, vyhodnotenie,
//! výsledok, znova s novými príkladmi), čas kola (vyprší = nesprávne, pri pauze stojí, Pokojné tempo bez času),
//! pohyb v mriežke 2 × 2 a pod sebou; čitateľnosť úvodu, kola, vyhodnotenia a výsledku pri 3 televízoroch ×
//! 4 veľkostiach písma × 3 jazykoch (bezpečná plocha, nie menšie ako popis, bez prekrytia, kontrast).

use orchidea_tv::Kluc;
use orchidea_tv::hry::casovac::VolbaCasu;
use orchidea_tv::hry::kviz::ZvukKvizu;
use orchidea_tv::hry::profil::Profil;
use orchidea_tv::hry::ramec::Faza;
use orchidea_tv::hry::rychlopocty::{PRIKLADOV, Rychlopocty};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::texty::{self, Jazyk};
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

#[test]
fn hra_od_uvodu_po_vysledok_a_znova() {
    let mut h = Rychlopocty::nova(bezna(), Profil::Zaklad, 7, VolbaCasu::Normalny, J);
    assert_eq!(h.kviz().faza(), Faza::Uvod);
    assert!(!h.potrebuje_tiky());
    h.kluc(Kluc::Ok, J);
    assert_eq!(h.kviz().faza(), Faza::Kolo);
    assert!(h.potrebuje_tiky(), "Základ s bežným časom");
    let zadanie_prve = h.kviz().uloha().unwrap().zadanie.clone();
    for i in 0..PRIKLADOV {
        let u = h.kviz().uloha().unwrap().clone();
        // párne správne (číslicou), nepárne zle (šípkami a OK)
        let o = if i % 2 == 0 {
            h.kluc(Kluc::Cislica(u.spravna as u8 + 1), J)
        } else {
            let zla = (u.spravna + 1) % 4;
            while h.kviz().zamerana() != zla {
                let z = h.kviz().zamerana();
                let k = if z / 2 < zla / 2 {
                    Kluc::Dole
                } else if z / 2 > zla / 2 {
                    Kluc::Hore
                } else if z < zla {
                    Kluc::Vpravo
                } else {
                    Kluc::Vlavo
                };
                assert!(h.kluc(k, J).prekreslit);
            }
            h.kluc(Kluc::Ok, J)
        };
        assert_eq!(o.zvuk, Some(if i % 2 == 0 { ZvukKvizu::Spravne } else { ZvukKvizu::Nespravne }), "{i}");
        assert_eq!(h.kviz().faza(), Faza::Vyhodnotenie);
        assert!(!h.potrebuje_tiky(), "pri vyhodnotení čas stojí");
        let o = h.kluc(Kluc::Ok, J);
        if i + 1 == PRIKLADOV {
            assert_eq!(o.zvuk, Some(ZvukKvizu::Koniec));
        }
    }
    assert_eq!(h.kviz().faza(), Faza::Vysledok);
    let s = h.kviz().skore();
    assert_eq!((s.spravne, s.nespravne, s.body, s.hviezdicky()), (5, 5, 500, 1));
    // znova: nové príklady, skóre od nuly
    h.kluc(Kluc::Ok, J);
    assert_eq!(h.kviz().faza(), Faza::Kolo);
    assert_eq!(h.kviz().pozicia(), (0, PRIKLADOV));
    assert_eq!(h.kviz().skore().body, 0);
    assert_ne!(h.kviz().uloha().unwrap().zadanie, zadanie_prve);
    // Späť na výsledku a Domov hru opustia
    let mut d = Rychlopocty::nova(bezna(), Profil::Zaklad, 7, VolbaCasu::Normalny, J);
    assert!(d.kluc(Kluc::Domov, J).odchod);
}

#[test]
fn cas_kola_pauza_a_pokojne_tempo() {
    let mut h = Rychlopocty::nova(bezna(), Profil::Pokrocile, 3, VolbaCasu::Dvojnasobny, J);
    h.kluc(Kluc::Ok, J);
    assert!(h.tik(10_000).zvuk.is_none());
    // pauza: čas stojí
    h.kluc(Kluc::Spat, J);
    assert!(!h.potrebuje_tiky());
    assert!(h.tik(60_000).zvuk.is_none());
    h.kluc(Kluc::Ok, J);
    assert!(h.potrebuje_tiky());
    let o = h.tik(20_000);
    assert_eq!(o.zvuk, Some(ZvukKvizu::Nespravne), "30 s (dvojnásobok 15 s) vypršalo");
    assert_eq!(h.kviz().faza(), Faza::Vyhodnotenie);
    assert_eq!(h.kviz().skore().nespravne, 1);
    // Pokojné tempo: 3 možnosti pod sebou, bez času
    let mut p = Rychlopocty::nova(bezna(), Profil::PokojneTempo, 3, VolbaCasu::Normalny, J);
    p.kluc(Kluc::Ok, J);
    assert!(!p.potrebuje_tiky());
    assert_eq!(p.kviz().uloha().unwrap().moznosti.len(), 3);
    assert!(!p.kluc(Kluc::Vpravo, J).prekreslit, "pod sebou sa ide len ▲ ▼");
    p.kluc(Kluc::Dole, J);
    p.kluc(Kluc::Dole, J);
    assert_eq!(p.kviz().zamerana(), 2);
    assert!(!p.kluc(Kluc::Dole, J).prekreslit);
    assert!(p.kluc(Kluc::Cislica(4), J).zvuk.is_none(), "štvrtá možnosť neexistuje");
}

#[test]
fn obrazovky_kvizu_citatelne_pri_kazdej_velkosti_televizore_a_jazyku() {
    let televizory: &[(u8, u8)] = if PLNE { &[(70, 39), (95, 54), (143, 80)] } else { &[(95, 54)] };
    let okraj = (TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y);
    let mut chyby = Vec::new();
    for &(sw, sh) in televizory {
        for vp in VelkostPisma::VSETKY {
            let stup = st(sw, sh, vp);
            for j in Jazyk::VSETKY {
                let mut stavy: Vec<(&str, Rychlopocty)> = Vec::new();
                for p in [Profil::PokojneTempo, Profil::Expert] {
                    let uvod = Rychlopocty::nova(stup, p, 11, VolbaCasu::Normalny, j);
                    let mut kolo = uvod.clone();
                    kolo.kluc(Kluc::Ok, j);
                    kolo.tik(4_000);
                    let mut vyhodnotenie = kolo.clone();
                    let zla = (vyhodnotenie.kviz().uloha().unwrap().spravna + 1) % p.moznosti();
                    vyhodnotenie.kluc(Kluc::Cislica(zla as u8 + 1), j);
                    let mut vysledok = kolo.clone();
                    for _ in 0..PRIKLADOV {
                        let s = vysledok.kviz().uloha().unwrap().spravna;
                        vysledok.kluc(Kluc::Cislica(s as u8 + 1), j);
                        vysledok.kluc(Kluc::Ok, j);
                    }
                    assert_eq!(vysledok.kviz().faza(), Faza::Vysledok);
                    stavy.extend([
                        ("úvod", uvod),
                        ("kolo", kolo),
                        ("vyhodnotenie", vyhodnotenie),
                        ("výsledok", vysledok),
                    ]);
                }
                for (meno, h) in &stavy {
                    let n = format!("{sw}×{sh} {} {meno} {}", vp.text(), j.kod());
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
fn kyberbezpecnost_cela_hra_a_citatelnost_kazdej_otazky() {
    use orchidea_tv::hry::kviz_sady::{KvizSady, OTAZOK};
    use orchidea_tv::hry::obsah::kyberbezpecnost;
    // celá hra správnymi odpoveďami: 3 hviezdičky, znova = iné poradie
    let mut h = KvizSady::nova(bezna(), kyberbezpecnost(J), Profil::Zaklad, 1, VolbaCasu::Vypnuty, J);
    h.kluc(Kluc::Ok, J);
    assert!(!h.potrebuje_tiky(), "voľba Bez času");
    let prva = h.kviz().uloha().unwrap().zadanie.clone();
    for _ in 0..OTAZOK {
        let s = h.kviz().uloha().unwrap().spravna;
        assert_eq!(h.kluc(Kluc::Cislica(s as u8 + 1), J).zvuk, Some(ZvukKvizu::Spravne));
        h.kluc(Kluc::Ok, J);
    }
    assert_eq!((h.kviz().faza(), h.kviz().skore().hviezdicky()), (Faza::Vysledok, 3));
    h.kluc(Kluc::Ok, J);
    assert_ne!(h.kviz().uloha().unwrap().zadanie, prva, "znova – nové poradie");
    // každá otázka v každom jazyku: kolo aj vyhodnotenie čitateľné (dlhé otázky a odpovede sa nesmú orezať
    // mimo plochy ani prekrývať)
    let televizory: &[(u8, u8)] = if PLNE { &[(70, 39), (95, 54), (143, 80)] } else { &[(95, 54)] };
    let velkosti: &[VelkostPisma] = if PLNE { &VelkostPisma::VSETKY } else { &[VelkostPisma::Najvacsie] };
    let okraj = (TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y);
    let mut chyby = Vec::new();
    for &(sw, sh) in televizory {
        for &vp in velkosti {
            let stup = st(sw, sh, vp);
            for j in Jazyk::VSETKY {
                let sada = kyberbezpecnost(j);
                let pocet = sada.otazky.len();
                let mut h = KvizSady::nova(stup, sada, Profil::Expert, 0, VolbaCasu::Normalny, j);
                h.kluc(Kluc::Ok, j);
                let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                for i in 0..pocet.min(OTAZOK) {
                    for faza in ["kolo", "vyhodnotenie"] {
                        if faza == "vyhodnotenie" {
                            let zla = (h.kviz().uloha().unwrap().spravna + 1)
                                % h.kviz().uloha().unwrap().moznosti.len();
                            h.kluc(Kluc::Cislica(zla as u8 + 1), j);
                        }
                        let n = format!("{sw}×{sh} {} {} otázka {i} {faza}", vp.text(), j.kod());
                        merat_kontrast(true);
                        let mut k = h.kresli(&v, 1.0);
                        merat_kontrast(false);
                        let merania: Vec<Meranie> = k.merania.take().unwrap_or_default();
                        let texty: Vec<&Meranie> =
                            merania.iter().filter(|x| !x.ikona && !x.co.trim().is_empty()).collect();
                        for x in &texty {
                            if let Some(min) = pozadovany_kontrast(&NOC, x, true)
                                && x.najmensi + 1e-6 < min
                            {
                                chyby.push(format!("{n}: „{}“ {:.2} : 1", x.co, x.najmensi));
                            }
                            let v_ploche = x.x >= okraj.0 - 0.5
                                && x.x + x.w <= stup.sirka_plochy - okraj.0 + 0.5
                                && x.y >= okraj.1 - 0.5
                                && x.y + x.h <= 1080.0 - okraj.1 + 0.5;
                            if !v_ploche {
                                chyby.push(format!("{n}: „{}“ mimo plochy", x.co));
                            }
                            if x.co.ends_with('…')
                                && !x.co.starts_with(
                                    texty::text(j, "hry.kviz.napoveda_kolo").get(..3).unwrap_or(""),
                                )
                            {
                                chyby.push(format!("{n}: orezané „{}“", x.co));
                            }
                        }
                        for (a_i, a) in texty.iter().enumerate() {
                            for b in &texty[a_i + 1..] {
                                if a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y {
                                    chyby.push(format!("{n}: „{}“ sa prekrýva s „{}“", a.co, b.co));
                                }
                            }
                        }
                    }
                    h.kluc(Kluc::Ok, j);
                }
            }
        }
    }
    chyby.sort();
    chyby.dedup();
    assert!(
        chyby.is_empty(),
        "{} chýb:\n{}",
        chyby.len(),
        chyby.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}

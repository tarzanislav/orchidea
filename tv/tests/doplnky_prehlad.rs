//! Prehľad katalógov doplnkov – riadky, ďalšia strana, žánre, hľadanie a výsledky, plagáty a pamäť; obraz pri
//! každej veľkosti písma a v troch jazykoch (bezpečná plocha, popis, prekrytie, kontrast, jeden rámik).

use orchidea_tv::Kluc;
use orchidea_tv::doplnky::{
    KartaDoplnku, PrehladDoplnkov, PrikazPrehladu, RiadokKatalogu, TvarKarty, UdalostPrehladu,
    ZameraniePrehladu, ZiadostRiadku,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::Plagat;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_AKCIA_BEZ_OREZANIA_X, TV_AKCIA_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

const PLNE: bool = cfg!(target_arch = "x86_64");

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

fn katalogy() -> Vec<RiadokKatalogu> {
    let r = |n: &str, t: TvarKarty, z: &[&str], s: bool| RiadokKatalogu {
        nazov: n.into(),
        tvar: t,
        zanre: z.iter().map(|x| (*x).into()).collect(),
        strankovany: s,
    };
    vec![
        r(
            "Populárne filmy · Verejné filmy",
            TvarKarty::Plagat,
            &["Akčné", "Komédia", "Dráma s veľmi dlhým menom žánru, ktoré sa skráti"],
            true,
        ),
        r("Kanály · Domáci server", TvarKarty::Stvorec, &[], false),
        r("Novinky · Verejné filmy", TvarKarty::Siroky, &[], false),
        r(
            "Katalóg s veľmi dlhým názvom, ktorý sa do riadku nezmestí · Doplnok s dlhým menom",
            TvarKarty::Plagat,
            &[],
            false,
        ),
    ]
}

fn karty(z: &ZiadostRiadku) -> (Vec<KartaDoplnku>, bool) {
    let n = if z.riadok == 0 { 20 } else { 9 };
    let v = (z.od..z.od + n)
        .map(|i| KartaDoplnku {
            id: format!("{}-{}-{i}", z.riadok, z.zaner.as_deref().unwrap_or("")),
            nazov: if i == 1 {
                "Titul s veľmi dlhým názvom pod kartou".into()
            } else {
                format!("Titul {i}")
            },
            rok: (i % 2 == 0).then(|| format!("{}", 2000 + i)),
            plagat: i % 3 != 2,
        })
        .collect();
    (v, z.riadok != 0 || z.od >= 20)
}

fn odpovedz(o: &mut PrehladDoplnkov) {
    loop {
        let z = o.potrebne_riadky();
        if z.is_empty() {
            break;
        }
        for z in z {
            let (polozky, koniec) = karty(&z);
            o.udalost(UdalostPrehladu::Polozky { ziadost: z, polozky, koniec });
        }
    }
    for (vysledky, riadok, id) in o.potrebne_plagaty() {
        let (w, h) = (40usize, 60usize);
        o.udalost(UdalostPrehladu::Plagat {
            vysledky,
            riadok,
            id,
            plagat: Plagat {
                body: (0..w * h).map(|p| if p % 9 < 4 { 0x2FA36B } else { 0x1E1F22 }).collect(),
                w,
                h,
            },
        });
    }
}

fn k(o: &mut PrehladDoplnkov, kl: Kluc) {
    o.udalost(UdalostPrehladu::Kluc(kl));
}

#[test]
fn riadky_strana_zaner_hladanie() {
    let mut o = PrehladDoplnkov::novy(StupnicaTv::REFERENCNA, katalogy());
    let z = o.potrebne_riadky();
    assert!(z.len() >= 2 && z.len() < 4, "len viditeľné riadky: {z:?}");
    assert!(o.potrebne_riadky().is_empty(), "každý raz");
    for z in z {
        let (polozky, koniec) = karty(&z);
        o.udalost(UdalostPrehladu::Polozky { ziadost: z, polozky, koniec });
    }
    odpovedz(&mut o);
    assert_eq!(o.zameranie(), ZameraniePrehladu::Karta(0, Some("0--0".into())));
    // ďalšia strana pri konci riadku
    for _ in 0..17 {
        k(&mut o, Kluc::Vpravo);
    }
    let z = o.potrebne_riadky();
    assert_eq!(z, vec![ZiadostRiadku { riadok: 0, zaner: None, od: 20 }]);
    let (p, koniec) = karty(&z[0]);
    o.udalost(UdalostPrehladu::Polozky { ziadost: z[0].clone(), polozky: p, koniec });
    for _ in 0..30 {
        k(&mut o, Kluc::Vpravo);
    }
    assert_eq!(o.zameranie(), ZameraniePrehladu::Karta(0, Some("0--39".into())));
    assert!(o.potrebne_riadky().is_empty(), "koniec katalógu");
    // žáner cez Ponuku
    o.udalost(UdalostPrehladu::Kluc(Kluc::Ponuka));
    assert_eq!(o.zameranie(), ZameraniePrehladu::Zanre(0, None));
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.potrebne_riadky()[0], ZiadostRiadku { riadok: 0, zaner: Some("Akčné".into()), od: 0 });
    // riadok bez žánrov: Ponuka nič
    k(&mut o, Kluc::Dole);
    o.udalost(UdalostPrehladu::Kluc(Kluc::Ponuka));
    assert!(matches!(o.zameranie(), ZameraniePrehladu::Karta(1, _)));
    // hore na hlavičku, Spravovať
    k(&mut o, Kluc::Hore);
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zameranie(), ZameraniePrehladu::Hlavicka(0));
    k(&mut o, Kluc::Vpravo);
    assert_eq!(o.udalost(UdalostPrehladu::Kluc(Kluc::Ok)).prikaz, Some(PrikazPrehladu::Sprava));
    // hľadanie
    k(&mut o, Kluc::Vlavo);
    k(&mut o, Kluc::Ok);
    assert!(o.hladanie().is_some());
    for c in "hory".chars() {
        k(&mut o, Kluc::Znak(c));
    }
    assert_eq!(
        o.udalost(UdalostPrehladu::Kluc(Kluc::Ok)).prikaz,
        Some(PrikazPrehladu::Hladaj("hory".into()))
    );
    assert!(o.vysledky());
    let r = katalogy().remove(0);
    let (p, _) = karty(&ZiadostRiadku { riadok: 0, zaner: None, od: 0 });
    o.udalost(UdalostPrehladu::Vysledky(vec![(r, p)]));
    assert_eq!(
        o.udalost(UdalostPrehladu::Kluc(Kluc::Ok)).prikaz,
        Some(PrikazPrehladu::Otvor { vysledky: true, riadok: 0, id: "0--0".into() })
    );
    // Späť: z výsledkov na katalógy, potom zavrieť
    assert_eq!(o.udalost(UdalostPrehladu::Kluc(Kluc::Spat)).prikaz, None);
    assert!(!o.vysledky());
    assert_eq!(o.udalost(UdalostPrehladu::Kluc(Kluc::Spat)).prikaz, Some(PrikazPrehladu::Zavriet));
}

/// H41 (vlastník 6. 12.): v riadku katalógu End = posledný načítaný titul (vypýta ďalšiu stranu), Home = prvý,
/// Page Up / Page Down (CH±) o karty na obrazovke.
#[test]
fn riadok_zaciatok_koniec_strana() {
    let mut o = PrehladDoplnkov::novy(StupnicaTv::REFERENCNA, katalogy());
    odpovedz(&mut o);
    let i = |o: &PrehladDoplnkov| match o.zameranie() {
        ZameraniePrehladu::Karta(0, Some(id)) => id.rsplit('-').next().unwrap().parse::<usize>().unwrap(),
        z => panic!("{z:?}"),
    };
    assert_eq!(i(&o), 0);
    k(&mut o, Kluc::Koniec);
    assert_eq!(i(&o), 19);
    assert_eq!(o.potrebne_riadky(), vec![ZiadostRiadku { riadok: 0, zaner: None, od: 20 }]);
    k(&mut o, Kluc::Zaciatok);
    assert_eq!(i(&o), 0);
    k(&mut o, Kluc::StranaDole);
    assert!(i(&o) > 1, "o stranu: {}", i(&o));
    k(&mut o, Kluc::StranaHore);
    assert_eq!(i(&o), 0);
}

#[test]
fn plagaty_raz_a_ohranicena_pamat() {
    let mut o = PrehladDoplnkov::novy(StupnicaTv::REFERENCNA, katalogy());
    odpovedz(&mut o);
    assert!(o.pocet_plagatov() > 0);
    assert!(o.potrebne_plagaty().is_empty());
    for i in 0..200 {
        o.udalost(UdalostPrehladu::Plagat {
            vysledky: false,
            riadok: 0,
            id: format!("x{i}"),
            plagat: Plagat { body: vec![0; 4], w: 2, h: 2 },
        });
    }
    assert!(o.pocet_plagatov() <= 61, "{}", o.pocet_plagatov());
}

/// H65 (A 7491027490): predčítanie plagátov – ďalšie karty viditeľných riadkov (v poradí blízkosti), bez tých,
/// čo už sú alebo sú vypýtané, každý raz; nič nemení. Po posune riadka doprava sú predčítané karty viditeľné
/// a pýtajú sa obyčajne (už nie ako predčítanie).
#[test]
fn predcitanie_plagatov_dalsie_karty() {
    let mut o = PrehladDoplnkov::novy(StupnicaTv::REFERENCNA, katalogy());
    odpovedz(&mut o);
    let p = o.predcitanie_plagatov();
    assert!(!p.is_empty(), "riadok 0 má 20 kariet – ďalšie sa predčítajú");
    let ids: std::collections::BTreeSet<_> = p.iter().cloned().collect();
    assert_eq!(ids.len(), p.len(), "každý raz");
    assert_eq!(o.predcitanie_plagatov(), p, "nič nemení");
    assert!(o.potrebne_plagaty().is_empty(), "viditeľné už sú – predčítanie ich neobsahuje");
    assert!(p.iter().any(|x| x.1 == 0), "aj ďalšie karty prvého riadka");
    // plagát, ktorý prišiel, sa už nepredčítava
    let prvy = p[0].clone();
    o.udalost(UdalostPrehladu::Plagat {
        vysledky: prvy.0,
        riadok: prvy.1,
        id: prvy.2.clone(),
        plagat: Plagat { body: vec![0; 4], w: 2, h: 2 },
    });
    assert!(!o.predcitanie_plagatov().contains(&prvy));
    // posun v prvom riadku doprava: predčítané karty sa stanú viditeľnými a pýtajú sa obyčajne
    for _ in 0..12 {
        k(&mut o, Kluc::Vpravo);
    }
    let viditelne = o.potrebne_plagaty();
    assert!(viditelne.iter().any(|x| p.contains(x)), "predčítané sú teraz viditeľné");
    assert!(o.predcitanie_plagatov().iter().all(|x| !viditelne.contains(x)), "vypýtané sa nepredčítavajú");
}

/// Tvar kariet riadku podľa položiek (žiadosť A 7454126555): zmena prekreslí celú obrazovku, rovnaký tvar nič;
/// riadok výsledkov sa nemení udalosťou pre katalógy.
#[test]
fn tvar_riadku_podla_poloziek() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut o = PrehladDoplnkov::novy(stupnica(VelkostPisma::Bezne), katalogy());
    odpovedz(&mut o);
    let pred = o.kresli(&v, 1.0).p;
    let tvar = |riadok, tvar| UdalostPrehladu::TvarRiadku { vysledky: false, riadok, tvar };
    assert!(o.udalost(tvar(0, TvarKarty::Plagat)).prekresli.is_none(), "rovnaký tvar");
    assert!(
        o.udalost(UdalostPrehladu::TvarRiadku { vysledky: true, riadok: 0, tvar: TvarKarty::Siroky })
            .prekresli
            .is_none()
    );
    assert!(o.udalost(tvar(99, TvarKarty::Siroky)).prekresli.is_none(), "neexistujúci riadok");
    let a = o.udalost(tvar(0, TvarKarty::Siroky));
    assert!(a.prekresli.is_some_and(|ob| ob.w >= 1920.0 && ob.h >= 1080.0), "celá obrazovka");
    let po = o.kresli(&v, 1.0).p;
    assert!(pred != po, "iný tvar kariet");
    // zameranie ostane na zameranej karte prvého riadku
    assert!(matches!(o.zameranie(), ZameraniePrehladu::Karta(0, _)), "{:?}", o.zameranie());
}

/// Pod viditeľnými riadkami vykuká ďalší katalóg – nadpis a vrch kariet bez textov (náznak, že zoznam pokračuje,
/// vlastník 5. 12.); údaje sa pýtajú aj preň.
#[test]
fn dalsi_riadok_vykuka_pri_kazdej_velkosti() {
    let mena = ["Populárne", "Kanály", "Novinky", "Seriály", "Hudba", "Rádiá"];
    let tvary = [TvarKarty::Plagat, TvarKarty::Stvorec, TvarKarty::Siroky];
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    for vp in VelkostPisma::VSETKY {
        let katalogy = mena
            .iter()
            .enumerate()
            .map(|(i, n)| RiadokKatalogu {
                nazov: (*n).into(),
                tvar: tvary[i % 3],
                zanre: Vec::new(),
                strankovany: false,
            })
            .collect();
        let mut o = PrehladDoplnkov::novy(stupnica(vp), katalogy);
        let ziadane = o.potrebne_riadky().len();
        odpovedz(&mut o);
        merat_kontrast(true);
        let mut kr = o.kresli(&v, 1.0);
        merat_kontrast(false);
        let m: Vec<Meranie> = kr.merania.take().unwrap_or_default();
        let nadpisy: Vec<&Meranie> = m.iter().filter(|m| mena.contains(&m.co.as_str())).collect();
        let pod_kartami = m.iter().filter(|m| m.co.starts_with("Titul")).map(|m| m.y).fold(0.0, f32::max);
        let posledny = nadpisy.iter().map(|m| m.y).fold(0.0, f32::max);
        assert!(
            nadpisy.len() >= 2 && nadpisy.len() < mena.len(),
            "{}: nadpisov {}",
            vp.text(),
            nadpisy.len()
        );
        assert!(posledny > pod_kartami, "{}: ďalší riadok nevykuká pod kartami", vp.text());
        // údaje pre každý nakreslený riadok; naznačený riadok, ktorého nadpis sa do bezpečnej plochy nezmestí,
        // ukáže len vrch kariet (kompaktné karty od 6. 12.) – aj preň sa údaje pýtajú
        assert!(
            ziadane == nadpisy.len() || ziadane == nadpisy.len() + 1,
            "{}: údaje pre každý nakreslený riadok – {ziadane} pre {} nadpisov",
            vp.text(),
            nadpisy.len()
        );
    }
}

/// H116: vodorovne bezpečná plocha akcie (3,5 %) – prehľad Doplnkov ju s ľavým menu využije, zvislo 5 %.
fn v_bezpecnej_ploche(x: f32, y: f32, w: f32, h: f32) -> bool {
    x >= TV_AKCIA_BEZ_OREZANIA_X - 0.5
        && x + w <= 1920.0 - TV_AKCIA_BEZ_OREZANIA_X + 0.5
        && y >= TV_AKCIA_BEZ_OREZANIA_Y - 0.5
        && y + h <= 1080.0 - TV_AKCIA_BEZ_OREZANIA_Y + 0.5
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

fn stavy(st: StupnicaTv) -> Vec<(&'static str, PrehladDoplnkov)> {
    let nacitava = PrehladDoplnkov::novy(st, katalogy());
    let mut riadky = nacitava.clone();
    odpovedz(&mut riadky);
    k(&mut riadky, Kluc::Vpravo);
    let mut dolu = riadky.clone();
    for _ in 0..3 {
        k(&mut dolu, Kluc::Dole);
        odpovedz(&mut dolu);
    }
    let mut zanre = riadky.clone();
    k(&mut zanre, Kluc::Ponuka);
    k(&mut zanre, Kluc::Dole);
    k(&mut zanre, Kluc::Dole);
    k(&mut zanre, Kluc::Dole);
    let mut chyba = PrehladDoplnkov::novy(st, katalogy());
    for z in chyba.potrebne_riadky() {
        chyba.udalost(UdalostPrehladu::Chyba(z));
    }
    let mut hlavicka = riadky.clone();
    k(&mut hlavicka, Kluc::Hore);
    k(&mut hlavicka, Kluc::Vpravo);
    let mut hladam = hlavicka.clone();
    k(&mut hladam, Kluc::Vlavo);
    k(&mut hladam, Kluc::Ok);
    k(&mut hladam, Kluc::Znak('x'));
    k(&mut hladam, Kluc::Ok);
    let prazdny = PrehladDoplnkov::novy(st, Vec::new());
    vec![
        ("načítava", nacitava),
        ("riadky", riadky),
        ("dolu", dolu),
        ("žánre", zanre),
        ("chyba", chyba),
        ("hlavička", hlavicka),
        ("hľadám", hladam),
        ("prázdny", prazdny),
    ]
}

#[test]
fn obraz_citatelny_pri_kazdej_velkosti_a_jazyku() {
    let velkosti = if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    // televízor pri 05 (95 × 54 cm) vo všetkých jazykoch a témach; 32″ a 55″ (zásada vlastníka 6. 12. 16:46 –
    // kompozícia pri každej veľkosti písma a viacerých televízoroch) v češtine a téme Noc
    let televizory: &[(u8, u8)] = if PLNE { &[(95, 54), (71, 40), (121, 68)] } else { &[(95, 54)] };
    let mut chyby = Vec::new();
    for &(sw, sh) in televizory {
        for &vp in &velkosti {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            let hlavny = (sw, sh) == (95, 54);
            let temy: Vec<&Tema> = if PLNE && hlavny && vp == VelkostPisma::Bezne {
                TEMY.iter().copied().filter(|t| t.tmava).collect()
            } else {
                vec![&NOC]
            };
            let stavy = stavy(st);
            for j in if hlavny { Jazyk::VSETKY.to_vec() } else { vec![Jazyk::Cs] } {
                for t in &temy {
                    for (n, o) in &stavy {
                        let meno = format!("TV {sw}×{sh} {} {} {} {n}", vp.text(), j.kod(), t.meno);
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
                        assert!(texty.len() >= 2, "{meno}: málo textov");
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
                            // H116: pod kartou názov (2/3 popisu) a rok – najmenší rez obrazovky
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
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// S ľavým menu Doplnkov (vlastník 6. 12. 14:08): obsah za menu – žiadny text pod menu, bezpečná plocha, popis,
/// prekrytie, kontrast; menu len s ikonami aj s názvami, bežné aj najväčšie písmo.
#[test]
fn s_lavym_menu() {
    use orchidea_tv::doplnky::{CastDoplnkov, menu_doplnkov};
    let mut chyby = Vec::new();
    for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        let st = stupnica(vp);
        for rozbalene in [false, true] {
            let m = menu_doplnkov(st, CastDoplnkov::Domov, rozbalene);
            let mut o = PrehladDoplnkov::novy(st, katalogy());
            o.nastav_lavy_okraj(m.sirka());
            odpovedz(&mut o);
            for j in Jazyk::VSETKY {
                let meno = format!("{} {} názvy {rozbalene}", vp.text(), j.kod());
                let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                merat_kontrast(true);
                let mut kr = o.kresli(&v, 1.0);
                let obsah: Vec<Meranie> = kr.merania.replace(Vec::new()).unwrap_or_default();
                m.kresli_na(&mut kr, &v);
                merat_kontrast(false);
                let texty: Vec<&Meranie> =
                    obsah.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
                for t in &texty {
                    assert!(t.x >= m.sirka() - 0.5, "{meno}: „{}“ pod menu", t.co);
                    assert!(
                        t.x + t.w <= 1920.0 - TV_AKCIA_BEZ_OREZANIA_X + 0.5
                            && t.y >= TV_AKCIA_BEZ_OREZANIA_Y - 0.5
                            && t.y + t.h <= 1080.0 - TV_AKCIA_BEZ_OREZANIA_Y + 0.5,
                        "{meno}: „{}“ mimo",
                        t.co
                    );
                }
                for (i, a) in texty.iter().enumerate() {
                    for b in &texty[i + 1..] {
                        let prekryv =
                            a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                        assert!(!prekryv, "{meno}: „{}“ cez „{}“", a.co, b.co);
                    }
                }
                for mm in obsah.iter().chain(kr.merania.take().unwrap_or_default().iter()) {
                    if let Some(min) = pozadovany_kontrast(&NOC, mm, true)
                        && mm.najmensi + 1e-6 < min
                    {
                        chyby.push(format!("{meno}: „{}“ {:.2} : 1", mm.co, mm.najmensi));
                    }
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// H116 (vlastník 8. 12.: „netreba ho tam písať, názov je na posteri“): názov zameranej karty nie je v nadpise
/// riadku – je pod kartou v stĺpci širšom ako karta (bežný v jednom riadku, dlhý v dvoch so „…“), rok menším rezom.
#[test]
fn nazov_zameranej_karty_len_pod_kartou() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut o = PrehladDoplnkov::novy(StupnicaTv::REFERENCNA, katalogy());
    odpovedz(&mut o);
    let texty = |o: &PrehladDoplnkov| {
        merat_kontrast(true);
        let mut kr = o.kresli(&v, 1.0);
        merat_kontrast(false);
        kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect::<Vec<_>>()
    };
    assert!(!texty(&o).iter().any(|t| t.contains(" · 2000")), "{:?}", texty(&o));
    k(&mut o, Kluc::Vpravo);
    let t = texty(&o);
    assert!(!t.iter().any(|t| t.contains("dlhým názvom pod kartou")), "{t:?}");
    assert!(t.windows(2).any(|w| w[0] == "Titul s veľmi" && w[1].starts_with("dlhým")), "dva riadky: {t:?}");
}

/// Žiadosti A 7. 12. (H53): s ľavým menu (`nastav_tlacidla_hlavicky(false)`) hlavička bez Hľadať · Spravovať (sú
/// v menu), hľadanie otvorí menu
/// (`otvor_hladanie`, po zrušení zameranie v obsahu ako predtým), ▲ z prvého riadku nikam; pri zameranom menu
/// obsah bez zamerania.
#[test]
fn s_lavym_menu_hlavicka_hladanie_a_jedno_zameranie() {
    use orchidea_tv::doplnky::{CastDoplnkov, menu_doplnkov};
    let st = StupnicaTv::REFERENCNA;
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut m = menu_doplnkov(st, CastDoplnkov::Domov, false);
    let mut o = PrehladDoplnkov::novy(st, katalogy());
    o.nastav_lavy_okraj(m.sirka());
    o.nastav_tlacidla_hlavicky(false);
    odpovedz(&mut o);
    let texty = |o: &PrehladDoplnkov| {
        merat_kontrast(true);
        let mut kr = o.kresli(&v, 1.0);
        merat_kontrast(false);
        kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect::<Vec<_>>()
    };
    let t = texty(&o);
    assert!(!t.iter().any(|t| t == "Hľadať" || t == "Spravovať doplnky"), "{t:?}");
    let pred = o.zameranie();
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zameranie(), pred, "▲ z prvého riadku nikam (hlavička nemá tlačidlá)");
    // hľadanie z menu a zrušenie
    o.otvor_hladanie();
    assert!(o.kresli(&v, 1.0).merania.is_none());
    k(&mut o, Kluc::Spat);
    assert_eq!(o.zameranie(), pred, "po zrušení hľadania zameranie ako predtým");
    // jedno zameranie: pri zameranom menu obsah bez rámika
    m.zameraj(true);
    o.nastav_aktivny(false);
    let mut kr = o.kresli(&v, 1.0);
    assert_eq!(ramiky(&kr.p, NOC.zameranie), 0, "obsah bez zamerania");
    m.kresli_na(&mut kr, &v);
    assert_eq!(ramiky(&kr.p, NOC.zameranie), 1, "len rámik v menu");
    // bez menu ostáva hlavička s tlačidlami
    let mut b = PrehladDoplnkov::novy(st, katalogy());
    odpovedz(&mut b);
    assert!(texty(&b).iter().any(|t| t == "Hľadať"));
}

/// H57 bod 3: pri pohybe v riadkoch bez posunu sa menia len stará a nová karta a pásy nadpisov ich riadkov;
/// `kresli_casti` a `kresli_oblast` dajú výrezy bod po bode rovnaké ako tie isté kusy z celého kreslenia.
#[test]
fn kresli_casti_ako_kusy_celeho() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mierky: &[f32] = if PLNE { &[2.0 / 3.0, 1.0] } else { &[1.0] };
    let kroky = [
        Kluc::Dole,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Dole,
        Kluc::Vlavo,
        Kluc::Hore,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Dole,
    ];
    for &m in mierky {
        let mut o = PrehladDoplnkov::novy(StupnicaTv::REFERENCNA, katalogy());
        odpovedz(&mut o);
        let mut pred = o.kresli(&v, m).p;
        let mut male = 0;
        for (n, &kl) in kroky.iter().enumerate() {
            let a = o.udalost(UdalostPrehladu::Kluc(kl));
            let casti = o.casti_prekreslenia().to_vec();
            let cele = o.kresli(&v, m);
            let Some(oblast) = a.prekresli else {
                pred = cele.p;
                continue;
            };
            let casti = if casti.is_empty() { vec![oblast] } else { casti };
            if casti.len() > 1 {
                male += 1;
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
            let (sk, vy) = o.kresli_oblast(&v, m, oblast);
            let (sk2, vz) = orchidea_tv::kreslenie::vyrez(&cele, oblast);
            assert!(sk == sk2 && vy == vz, "krok {n} {kl:?} (mierka {m}): výrez oblasti iný");
            for ((sk, vy), c) in o.kresli_casti(&v, m, &casti).into_iter().zip(&casti) {
                let (sk2, vz) = orchidea_tv::kreslenie::vyrez(&cele, *c);
                assert!(sk == sk2 && vy == vz, "krok {n} {kl:?} (mierka {m}): časť {c:?} iná");
            }
            odpovedz(&mut o);
            pred = o.kresli(&v, m).p;
        }
        assert!(male >= 3, "pohyb v riadkoch prekreslí len časti ({male}×)");
    }
}

//! Správa doplnkov – zoznam, akcie (zapnúť, poradie, obnoviť, odobrať s potvrdením), pridanie s chybou, poškodený
//! zoznam; súkromie (`Debug` bez adresy); obraz pri každej veľkosti písma a v troch jazykoch (bezpečná plocha,
//! popis, prekrytie, kontrast, jeden rámik), prekreslenie len zmien.

use orchidea_tv::Kluc;
use orchidea_tv::doplnky::{
    AkciaDoplnku, ChybaDoplnku, DoplnokZoznamu, OdozvaDoplnkov, PrikazDoplnkov, SpravaDoplnkov, StavDoplnkov,
    UdalostDoplnkov,
};
use orchidea_tv::kreslenie::Vzhlad;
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

fn doplnky() -> Vec<DoplnokZoznamu> {
    let d =
        |meno: &str, verzia: &str, ozn: &str, zap: bool, p2p: bool, dosp: bool, zab: bool| DoplnokZoznamu {
            meno: meno.into(),
            verzia: verzia.into(),
            oznacenie: ozn.into(),
            zapnuty: zap,
            p2p,
            dospely: dosp,
            zabezpeceny: zab,
        };
    vec![
        d("Verejné filmy", "1.2.0", "filmy.priklad.sk · 3fa9c21b", true, false, false, true),
        d(
            "Titulky\u{7} celého sveta s veľmi dlhým menom doplnku, ktoré sa nezmestí",
            "0.9",
            "titulky.priklad.org · 81aa0c3d",
            true,
            false,
            false,
            true,
        ),
        d("Domáci server", "2.0.1", "192.168.1.20 · 0c7e55aa", false, true, true, false),
    ]
}

fn k(o: &mut SpravaDoplnkov, kl: Kluc) -> OdozvaDoplnkov {
    o.udalost(UdalostDoplnkov::Kluc(kl))
}

/// Skok na písmeno v zozname doplnkov (vlastník 6. 12.): D → Domáci server, t → Titulky…; Pridať doplnok sa
/// preskočí.
#[test]
fn skok_na_pismeno() {
    let mut o = SpravaDoplnkov::nova(StupnicaTv::REFERENCNA, doplnky());
    assert!(k(&mut o, Kluc::Znak('d')).prekresli.is_some());
    assert_eq!(o.stav(), StavDoplnkov::Zoznam(3));
    k(&mut o, Kluc::Znak('t'));
    assert_eq!(o.stav(), StavDoplnkov::Zoznam(2));
    k(&mut o, Kluc::Znak('V'));
    assert_eq!(o.stav(), StavDoplnkov::Zoznam(1));
    assert_eq!(k(&mut o, Kluc::Znak('x')), OdozvaDoplnkov::default());
}

/// H41 (vlastník 6. 12.): Home / End = Pridať doplnok / posledný doplnok, Page Up / Page Down (CH±) o stranu.
#[test]
fn zaciatok_koniec_strana() {
    let mut o = SpravaDoplnkov::nova(StupnicaTv::REFERENCNA, doplnky());
    assert_eq!(o.stav(), StavDoplnkov::Zoznam(1), "zameraný prvý doplnok");
    assert!(k(&mut o, Kluc::Koniec).prekresli.is_some());
    assert_eq!(o.stav(), StavDoplnkov::Zoznam(3));
    assert_eq!(k(&mut o, Kluc::Koniec), OdozvaDoplnkov::default());
    assert_eq!(k(&mut o, Kluc::StranaDole), OdozvaDoplnkov::default());
    k(&mut o, Kluc::Zaciatok);
    assert_eq!(o.stav(), StavDoplnkov::Zoznam(0));
    // krátky zoznam (4 riadky sa zmestia) – strana nadol skončí na poslednom
    k(&mut o, Kluc::StranaDole);
    assert_eq!(o.stav(), StavDoplnkov::Zoznam(3));
    k(&mut o, Kluc::StranaHore);
    assert_eq!(o.stav(), StavDoplnkov::Zoznam(0));
}

#[test]
fn akcie_poradie_odobratie() {
    let mut o = SpravaDoplnkov::nova(StupnicaTv::REFERENCNA, doplnky());
    assert_eq!(o.stav(), StavDoplnkov::Zoznam(1));
    assert!(!o.doplnky()[1].meno.contains('\u{7}'), "riadiace znaky preč");
    // akcie prvého: Zapnúť/Vypnúť, Nižšie, Obnoviť, Odobrať (bez Vyššie)
    k(&mut o, Kluc::Ok);
    assert_eq!(o.stav(), StavDoplnkov::Akcie(0, AkciaDoplnku::ZapnutVypnut));
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazDoplnkov::Zapni(0, false)));
    assert!(!o.doplnky()[0].zapnuty);
    // nižšie: okno ostane pri presunutom doplnku
    k(&mut o, Kluc::Ok);
    k(&mut o, Kluc::Dole);
    assert_eq!(o.stav(), StavDoplnkov::Akcie(0, AkciaDoplnku::Nizsie));
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazDoplnkov::Presun(0, 1)));
    assert_eq!(o.stav(), StavDoplnkov::Akcie(1, AkciaDoplnku::Nizsie));
    assert_eq!(o.doplnky()[1].meno, "Verejné filmy");
    // odobrať: potvrdenie, Zrušiť je predvolené
    for _ in 0..5 {
        k(&mut o, Kluc::Dole);
    }
    assert_eq!(o.stav(), StavDoplnkov::Akcie(1, AkciaDoplnku::Odobrat));
    k(&mut o, Kluc::Ok);
    assert_eq!(o.stav(), StavDoplnkov::Odobrat(1, false));
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, None, "Zrušiť");
    assert_eq!(o.stav(), StavDoplnkov::Akcie(1, AkciaDoplnku::Odobrat));
    k(&mut o, Kluc::Ok);
    k(&mut o, Kluc::Dole);
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazDoplnkov::Odober(1)));
    assert_eq!(o.doplnky().len(), 2);
    assert!(matches!(o.stav(), StavDoplnkov::Zoznam(_)));
    // obnoviť a chyba obnovy → hlásenie
    k(&mut o, Kluc::Ok);
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Dole);
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazDoplnkov::Obnov(0)));
    o.udalost(UdalostDoplnkov::Chyba(ChybaDoplnku::Siet));
    assert_eq!(k(&mut o, Kluc::Spat).prikaz, Some(PrikazDoplnkov::Zavriet));
}

#[test]
fn pridanie_chyba_a_sukromie_poskodeny_zoznam() {
    let mut o = SpravaDoplnkov::nova(StupnicaTv::REFERENCNA, Vec::new());
    assert_eq!(o.stav(), StavDoplnkov::Zoznam(0));
    k(&mut o, Kluc::Ok);
    assert_eq!(o.stav(), StavDoplnkov::Pridanie);
    let adresa = "https://doplnok.priklad.sk/tajny-token-ABC/manifest.json";
    for c in adresa.chars() {
        k(&mut o, Kluc::Znak(c));
    }
    let od = k(&mut o, Kluc::Ok);
    assert_eq!(od.prikaz, Some(PrikazDoplnkov::Pridaj(adresa.into())));
    assert!(!format!("{:?}", od.prikaz).contains("tajny"), "Debug bez adresy");
    assert!(!format!("{o:?}").contains("tajny"));
    assert_eq!(o.stav(), StavDoplnkov::Pridavam);
    // chyba: späť do poľa s adresou a hlásením
    o.udalost(UdalostDoplnkov::Chyba(ChybaDoplnku::Odpoved));
    assert_eq!(o.stav(), StavDoplnkov::Pridanie);
    let z = o.zadanie().unwrap();
    assert!(z.ukazuje_chybu());
    assert_eq!(z.dlzka(), adresa.len());
    // úspech: zoznam od hostiteľa, zameraný pridaný (posledný)
    for _ in 0..4 {
        k(&mut o, Kluc::Dole);
    }
    k(&mut o, Kluc::Vpravo);
    k(&mut o, Kluc::Vpravo);
    k(&mut o, Kluc::Vpravo);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.stav(), StavDoplnkov::Pridavam);
    o.udalost(UdalostDoplnkov::Zoznam(doplnky()));
    assert_eq!(o.stav(), StavDoplnkov::Zoznam(3));
    // poškodený zoznam
    o.udalost(UdalostDoplnkov::Poskodeny);
    assert_eq!(o.stav(), StavDoplnkov::Poskodeny);
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazDoplnkov::ZacatOdznova));
    assert!(o.doplnky().is_empty());
}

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

fn stavy(st: StupnicaTv) -> Vec<(&'static str, SpravaDoplnkov, usize)> {
    let zoznam = SpravaDoplnkov::nova(st, doplnky());
    let mut treti = zoznam.clone();
    k(&mut treti, Kluc::Dole);
    k(&mut treti, Kluc::Dole);
    let mut akcie = zoznam.clone();
    k(&mut akcie, Kluc::Dole);
    k(&mut akcie, Kluc::Ok);
    let mut odobrat = akcie.clone();
    for _ in 0..5 {
        k(&mut odobrat, Kluc::Dole);
    }
    k(&mut odobrat, Kluc::Ok);
    let mut chyba = zoznam.clone();
    chyba.udalost(UdalostDoplnkov::Chyba(ChybaDoplnku::Ulozenie));
    let prazdny = SpravaDoplnkov::nova(st, Vec::new());
    let mut pridavam = prazdny.clone();
    k(&mut pridavam, Kluc::Ok);
    let mut pridanie = pridavam.clone();
    for c in "https://doplnok.priklad.sk/manifest.json".chars() {
        k(&mut pridavam, Kluc::Znak(c));
    }
    k(&mut pridavam, Kluc::Ok);
    let mut chyba_pridania = pridavam.clone();
    chyba_pridania.udalost(UdalostDoplnkov::Chyba(ChybaDoplnku::Adresa));
    k(&mut pridanie, Kluc::Znak('h'));
    let mut poskodeny = zoznam.clone();
    poskodeny.udalost(UdalostDoplnkov::Poskodeny);
    vec![
        ("zoznam", zoznam, 1),
        ("tretí (upozornenia)", treti, 1),
        ("akcie", akcie, 1),
        ("odobrať", odobrat, 1),
        ("chyba uloženia", chyba, 1),
        ("prázdny", prazdny, 1),
        ("pridanie", pridanie, 1),
        ("pridávam", pridavam, 0),
        ("chyba pridania", chyba_pridania, 1),
        ("poškodený", poskodeny, 1),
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
                    for (n, o, ramikov) in &stavy {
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
                        assert!(!texty.is_empty(), "{meno}: žiadny text");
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
                            assert!(
                                m.velkost + 1e-3 >= st.popis.velkost,
                                "{meno}: „{}“ menší ako popis",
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
                            assert_eq!(ramiky(&kr.p, t.zameranie), *ramikov, "{meno}: rámikov zamerania");
                        }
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
    for st in [StupnicaTv::REFERENCNA, stupnica(VelkostPisma::Najvacsie)] {
        let mut o = SpravaDoplnkov::nova(st, doplnky());
        let kluce = [
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Dole,
            Kluc::Ok,
            Kluc::Dole,
            Kluc::Spat,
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
            pred = po;
        }
    }
}

/// S ľavým menu Doplnkov: zoznam doplnkov za menu – žiadny text pod menu, bezpečná plocha, prekrytie.
#[test]
fn s_lavym_menu() {
    use orchidea_tv::doplnky::{CastDoplnkov, menu_doplnkov};
    for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        let st = stupnica(vp);
        for rozbalene in [false, true] {
            let m = menu_doplnkov(st, CastDoplnkov::Spravovat, rozbalene);
            let mut o = SpravaDoplnkov::nova(st, doplnky());
            o.nastav_lavy_okraj(m.sirka());
            for j in Jazyk::VSETKY {
                let meno = format!("{} {} názvy {rozbalene}", vp.text(), j.kod());
                let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                merat_kontrast(true);
                let mut kr = o.kresli(&v, 1.0);
                merat_kontrast(false);
                let obsah: Vec<Meranie> = kr.merania.take().unwrap_or_default();
                let texty: Vec<&Meranie> =
                    obsah.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
                assert!(texty.len() >= 3, "{meno}");
                for t in &texty {
                    assert!(t.x >= m.sirka() - 0.5, "{meno}: „{}“ pod menu", t.co);
                    assert!(t.x + t.w <= 1920.0 - TV_AKCIA_X_BEZ_OREZANIA + 0.5, "{meno}: „{}“ mimo", t.co);
                }
                for (i, a) in texty.iter().enumerate() {
                    for b in &texty[i + 1..] {
                        let prekryv =
                            a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                        assert!(!prekryv, "{meno}: „{}“ cez „{}“", a.co, b.co);
                    }
                }
                m.kresli_na(&mut kr, &v);
            }
        }
    }
}

/// Žiadosť A 7. 12. (H53): pri zameranom ľavom menu správa doplnkov bez zamerania (jedno zameranie – v menu).
#[test]
fn bez_zamerania_pri_zameranom_menu() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut o = SpravaDoplnkov::nova(StupnicaTv::REFERENCNA, doplnky());
    assert_eq!(ramiky(&o.kresli(&v, 1.0).p, NOC.zameranie), 1);
    assert!(o.nastav_aktivny(false));
    assert_eq!(ramiky(&o.kresli(&v, 1.0).p, NOC.zameranie), 0);
    assert!(!o.nastav_aktivny(false), "bez zmeny");
}

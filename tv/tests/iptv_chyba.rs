//! Obrazovka chyby IPTV – tlačidlá a príkazy, pri veľkom písme pod sebou; obraz pri každej veľkosti písma a v troch
//! jazykoch (bezpečná plocha, popis, prekrytie, kontrast, jeden rámik, celé hlásenie), prekreslenie len zmien.

use orchidea_tv::Kluc;
use orchidea_tv::iptv::{ChybaIptv, DruhChybyIptv, PrikazChybyIptv};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

const PLNE: bool = cfg!(target_arch = "x86_64");

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

#[test]
fn tlacidla_a_prikazy() {
    let mut o = ChybaIptv::nova(StupnicaTv::REFERENCNA, DruhChybyIptv::Siet, "Domáca IPTV");
    assert!(!o.pod_sebou());
    assert_eq!(o.zamerane(), PrikazChybyIptv::SkusitZnova);
    assert_eq!(o.kluc(Kluc::Ok).prikaz, Some(PrikazChybyIptv::SkusitZnova));
    assert!(o.kluc(Kluc::Vlavo).prekresli.is_none(), "na kraji sa nič nemení");
    o.kluc(Kluc::Vpravo);
    assert_eq!(o.kluc(Kluc::Ok).prikaz, Some(PrikazChybyIptv::PridatZdroj));
    o.kluc(Kluc::Vpravo);
    assert_eq!(o.zamerane(), PrikazChybyIptv::Spat);
    assert!(o.kluc(Kluc::Vpravo).prekresli.is_none());
    assert_eq!(o.kluc(Kluc::Spat).prikaz, Some(PrikazChybyIptv::Spat));
    // najväčšie písmo pri hornej hranici mierky (H116: 43″ pri Najväčšom už pod ňou – 32″): pod sebou, šípky hore
    // a dole
    // H208: s orezaním televízora (bezpečná plocha ako do H208) – bez orezania sa tlačidlá zmestia vedľa seba
    let najvacsia = StupnicaTv::pre(&MeraniaObrazovky::z_edid(71, 40, VelkostPisma::Najvacsie))
        .s_okrajmi(orchidea_vzhlad::miery::OkrajeTv::standardne(1920.0));
    assert_eq!(najvacsia.mierka, StupnicaTv::NAJVACSIA_MIERKA);
    let mut o = ChybaIptv::nova(najvacsia, DruhChybyIptv::Zoznam, "");
    assert!(o.pod_sebou());
    o.kluc(Kluc::Dole);
    assert_eq!(o.zamerane(), PrikazChybyIptv::PridatZdroj);
    o.kluc(Kluc::Vpravo);
    assert_eq!(o.zamerane(), PrikazChybyIptv::PridatZdroj, "vpravo pri tlačidlách pod sebou nič");
}

fn v_bezpecnej_ploche(x: f32, y: f32, w: f32, h: f32) -> bool {
    x >= TV_OKRAJ_BEZ_OREZANIA_X - 0.5
        && x + w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X + 0.5
        && y >= TV_OKRAJ_BEZ_OREZANIA_Y - 0.5
        && y + h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y + 0.5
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
        let zdroj = "Moja IPTV od poskytovateľa s veľmi dlhým menom";
        let stavy = [
            ("sieť", ChybaIptv::nova(st, DruhChybyIptv::Siet, zdroj)),
            ("prihlásenie", ChybaIptv::nova(st, DruhChybyIptv::Prihlasenie, zdroj)),
            ("zoznam bez mena", ChybaIptv::nova(st, DruhChybyIptv::Zoznam, "")),
        ];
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
                    // nadpis, hlásenie (aspoň 2 riadky) a tri tlačidlá
                    assert!(texty.len() >= 6, "{meno}: chýba hlásenie alebo tlačidlo ({})", texty.len());
                    for m in &texty {
                        assert!(
                            v_bezpecnej_ploche(m.x, m.y, m.w, m.h),
                            "{meno}: „{}“ mimo bezpečnej plochy",
                            m.co
                        );
                        assert!(m.velkost + 1e-3 >= st.popis.velkost, "{meno}: „{}“ menší ako popis", m.co);
                    }
                    for (i, a) in texty.iter().enumerate() {
                        for b in &texty[i + 1..] {
                            let prekryv =
                                a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                            assert!(!prekryv, "{meno}: „{}“ sa prekrýva s „{}“", a.co, b.co);
                        }
                    }
                    // hlásenie nie je skrátené: aspoň jedna veta celá (riadok končí bodkou)
                    assert!(texty.iter().any(|m| m.co.ends_with('.')), "{meno}: skrátené hlásenie");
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
    for st in [StupnicaTv::REFERENCNA, stupnica(VelkostPisma::Najvacsie)] {
        let mut o = ChybaIptv::nova(st, DruhChybyIptv::Siet, "Domáca IPTV");
        let kluce: &[Kluc] = if o.pod_sebou() {
            &[Kluc::Dole, Kluc::Dole, Kluc::Hore]
        } else {
            &[Kluc::Vpravo, Kluc::Vpravo, Kluc::Vlavo]
        };
        let mut pred = o.kresli(&v, 1.0).p;
        for &kl in kluce {
            let ob = o.kluc(kl).prekresli.expect("posun zamerania");
            let po = o.kresli(&v, 1.0).p;
            for (i, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
                if x != y {
                    let (bx, by) = ((i % po.sirka) as f32, (i / po.sirka) as f32);
                    assert!(
                        bx >= ob.x.floor()
                            && bx < (ob.x + ob.w).ceil()
                            && by >= ob.y.floor()
                            && by < (ob.y + ob.h).ceil(),
                        "{kl:?}: bod ({bx}, {by}) mimo {ob:?}"
                    );
                }
            }
            pred = po;
        }
    }
}

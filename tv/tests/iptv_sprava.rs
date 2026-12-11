//! Správa zdrojov IPTV: pohyb po zdrojoch a Pridať zdroj, OK otvorí, Ponuka odoberie s potvrdením (predvolene
//! Zrušiť), nový zoznam po odobratí; nakreslený obraz pri každej veľkosti písma × 3 jazyky (text v bezpečnej
//! ploche, nie menší ako popis, bez prekrytia, kontrast, jeden rámik); prekreslenie len zmien.

use orchidea_tv::Kluc;
use orchidea_tv::iptv::{
    DruhZdroja, OknoSpravyZdrojov, PrikazSpravyZdrojov, SpravaZdrojov, UdalostSpravyZdrojov, ZdrojZoznamu,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

fn zdroje(n: usize) -> Vec<ZdrojZoznamu> {
    let mena =
        ["Doma", "Chata na horách s veľmi dlhým menom zdroja", "Športové stanice", "Rodičia", "Skúška"];
    (0..n)
        .map(|i| ZdrojZoznamu {
            menovka: mena[i % mena.len()].to_string(),
            druh: if i % 2 == 0 { DruhZdroja::Xtream } else { DruhZdroja::M3u },
            aktivny: i == 1,
        })
        .collect()
}

fn k(s: &mut SpravaZdrojov, kl: Kluc) -> Option<PrikazSpravyZdrojov> {
    s.udalost(UdalostSpravyZdrojov::Kluc(kl)).prikaz
}

#[test]
fn pohyb_otvorenie_pridanie_a_odobratie() {
    let mut s = SpravaZdrojov::nova(StupnicaTv::REFERENCNA, zdroje(3));
    // zameraný je otvorený zdroj
    assert_eq!(s.zameranie(), Some(1));
    assert_eq!(k(&mut s, Kluc::Ok), Some(PrikazSpravyZdrojov::Otvor(1)));
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Dole);
    assert_eq!(s.zameranie(), None, "Pridať zdroj");
    assert_eq!(k(&mut s, Kluc::Dole), None, "na konci zoznamu");
    assert_eq!(k(&mut s, Kluc::Ponuka), None, "Pridať zdroj sa neodoberá");
    assert_eq!(s.okno(), OknoSpravyZdrojov::Ziadne);
    assert_eq!(k(&mut s, Kluc::Ok), Some(PrikazSpravyZdrojov::Pridaj));
    // odobratie: predvolene Zrušiť, OK nič neodoberie; ◀ na Odobrať, OK odoberie
    k(&mut s, Kluc::Hore);
    assert_eq!(k(&mut s, Kluc::Ponuka), None);
    assert_eq!(s.okno(), OknoSpravyZdrojov::Odobratie(2, false));
    assert_eq!(k(&mut s, Kluc::Ok), None);
    assert_eq!(s.okno(), OknoSpravyZdrojov::Ziadne);
    k(&mut s, Kluc::Ponuka);
    k(&mut s, Kluc::Vlavo);
    assert_eq!(s.okno(), OknoSpravyZdrojov::Odobratie(2, true));
    assert_eq!(k(&mut s, Kluc::Ok), Some(PrikazSpravyZdrojov::Odober(2)));
    k(&mut s, Kluc::Ponuka);
    assert_eq!(k(&mut s, Kluc::Spat), None, "Späť zavrie potvrdenie");
    assert_eq!(s.okno(), OknoSpravyZdrojov::Ziadne);
    // nový zoznam po odobratí posledného: zameranie na nový posledný zdroj
    s.udalost(UdalostSpravyZdrojov::Zdroje(zdroje(2)));
    assert_eq!(s.zameranie(), Some(1));
    assert_eq!(k(&mut s, Kluc::Spat), Some(PrikazSpravyZdrojov::Zavriet));
    // prázdny zoznam: len Pridať zdroj
    s.udalost(UdalostSpravyZdrojov::Zdroje(Vec::new()));
    assert_eq!(s.zameranie(), None);
    assert_eq!(k(&mut s, Kluc::Hore), None);
    assert_eq!(k(&mut s, Kluc::Ok), Some(PrikazSpravyZdrojov::Pridaj));
}

/// H41 (vlastník 6. 12.): Home / End = prvý zdroj / Pridať zdroj, Page Up / Page Down (CH±) o stranu (nie o 1).
#[test]
fn zaciatok_koniec_strana() {
    let mut s = SpravaZdrojov::nova(StupnicaTv::REFERENCNA, zdroje(30));
    assert_eq!(s.zameranie(), Some(1), "aktívny zdroj");
    assert!(s.udalost(UdalostSpravyZdrojov::Kluc(Kluc::Koniec)).prekresli.is_some());
    assert_eq!(s.zameranie(), None, "posledný riadok je Pridať zdroj");
    assert_eq!(s.udalost(UdalostSpravyZdrojov::Kluc(Kluc::Koniec)).prekresli, None);
    k(&mut s, Kluc::Zaciatok);
    assert_eq!(s.zameranie(), Some(0));
    assert_eq!(s.udalost(UdalostSpravyZdrojov::Kluc(Kluc::StranaHore)).prekresli, None);
    k(&mut s, Kluc::StranaDole);
    let j = s.zameranie().unwrap();
    assert!(j > 1, "o stranu: {j}");
    k(&mut s, Kluc::StranaHore);
    assert_eq!(s.zameranie(), Some(0));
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
    let velkosti = if cfg!(target_arch = "x86_64") {
        VelkostPisma::VSETKY.to_vec()
    } else {
        vec![VelkostPisma::Najvacsie]
    };
    let mut chyby = Vec::new();
    for vp in velkosti {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        let temy: Vec<&Tema> = if vp == VelkostPisma::Bezne {
            TEMY.iter().copied().filter(|t| t.tmava).collect()
        } else {
            vec![&NOC]
        };
        let mut stavy: Vec<(&str, SpravaZdrojov)> = Vec::new();
        stavy.push(("tri zdroje", SpravaZdrojov::nova(st, zdroje(3))));
        let mut a = SpravaZdrojov::nova(st, zdroje(12));
        for _ in 0..12 {
            k(&mut a, Kluc::Dole);
        }
        stavy.push(("dlhý zoznam dole", a));
        stavy.push(("prázdny", SpravaZdrojov::nova(st, Vec::new())));
        let mut b = SpravaZdrojov::nova(st, zdroje(3));
        k(&mut b, Kluc::Ponuka);
        stavy.push(("odobratie", b));
        for j in Jazyk::VSETKY {
            for t in &temy {
                let v = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                for (meno_stavu, s) in &stavy {
                    let meno = format!("{} {} {} {meno_stavu}", vp.text(), j.kod(), t.meno);
                    merat_kontrast(true);
                    let mut kr = s.kresli(&v, 1.0);
                    merat_kontrast(false);
                    let m: Vec<Meranie> = kr.merania.take().unwrap_or_default();
                    for x in &m {
                        if let Some(min) = pozadovany_kontrast(t, x, true)
                            && x.najmensi + 1e-6 < min
                        {
                            chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", x.co, x.najmensi));
                        }
                        let v_ploche = x.x >= TV_OKRAJ_BEZ_OREZANIA_X - 0.5
                            && x.x + x.w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X + 0.5
                            && x.y >= TV_OKRAJ_BEZ_OREZANIA_Y - 0.5
                            && x.y + x.h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y + 0.5;
                        if !v_ploche {
                            chyby.push(format!("{meno}: „{}“ mimo bezpečnej plochy", x.co));
                        }
                        if x.velkost + 1e-3 < st.popis.velkost {
                            chyby.push(format!("{meno}: „{}“ menší ako popis", x.co));
                        }
                    }
                    if s.okno() == OknoSpravyZdrojov::Ziadne {
                        for (i, a) in m.iter().enumerate() {
                            for b in &m[i + 1..] {
                                if a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y {
                                    chyby.push(format!("{meno}: „{}“ sa prekrýva s „{}“", a.co, b.co));
                                }
                            }
                        }
                    }
                    let r = ramiky(&kr.p, t.zameranie);
                    if r != 1 {
                        chyby.push(format!("{meno}: rámikov {r}"));
                    }
                }
            }
        }
    }
    chyby.sort();
    chyby.dedup();
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

#[test]
fn prekreslenie_len_zmien() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        let mut s = SpravaZdrojov::nova(st, zdroje(9));
        let mut pred = s.kresli(&v, 1.0).p;
        let mut kroky = vec![Kluc::Hore, Kluc::Dole, Kluc::Ponuka, Kluc::Vlavo, Kluc::Spat];
        kroky.extend([Kluc::Dole; 10]);
        kroky.extend([Kluc::Hore; 10]);
        for (i, kl) in kroky.into_iter().enumerate() {
            let o = s.udalost(UdalostSpravyZdrojov::Kluc(kl));
            let po = s.kresli(&v, 1.0).p;
            for (b, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
                if x != y {
                    let (bx, by) = ((b % 1920) as f32 + 0.5, (b / 1920) as f32 + 0.5);
                    let r = o
                        .prekresli
                        .unwrap_or_else(|| panic!("{} krok {i} {kl:?}: zmena bez prekreslenia", vp.text()));
                    assert!(
                        bx >= r.x && bx <= r.x + r.w && by >= r.y && by <= r.y + r.h,
                        "{} krok {i} {kl:?}: {bx},{by} mimo {r:?}",
                        vp.text()
                    );
                }
            }
            pred = po;
        }
    }
}

//! **H68 – API tokeny v krabičke:** obrazovka **Zadať z telefónu alebo PC** (adresa, kód, stav) a **zadanie ovládačom**
//! (kľúč TMDB, služba sledovania) pri režimoch 1280 × 720, 1920 × 1080 a 3840 × 2160 a každej veľkosti písma:
//! rozmer obrazu podľa režimu, text v bezpečnej ploche a nie menší ako popis, kontrast, bez prekrytia textov na
//! obrazovke spárovania, práve jeden rámik zamerania (počas overovania žiadny); celý kľúč nie je v obraze.

use orchidea_tv::Kluc;
use orchidea_tv::api_tokeny::{
    DruhApi, ObrazovkaSparovania, StavSparovania, UdalostApi, UdalostSparovania, ZadanieApi,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Kreslic, Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_X_BEZ_OREZANIA, TV_OKRAJ_Y_BEZ_OREZANIA, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

const KLUC: &str = "0123456789abcdef0123456789abcdef";

fn ramiky(p: &orchidea_pismo::Platno, f: u32, min: usize) -> usize {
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
        if x1 - x0 >= min && y1 - y0 >= min {
            pocet += 1;
        }
    }
    pocet
}

fn sparovanie(st: StupnicaTv, stav: Option<StavSparovania>, s_kodom: bool) -> ObrazovkaSparovania {
    let mut o = ObrazovkaSparovania::nova(st);
    if s_kodom {
        o.udalost(UdalostSparovania::Kod {
            adresa: "http://192.168.100.200:8080".into(),
            kod: "482 913".into(),
            minut: 10,
        });
    }
    if let Some(s) = stav {
        o.udalost(UdalostSparovania::Stav(s));
    }
    o
}

/// Obrazovky na skúšku: meno, kreslenie v mierke, počet rámikov zamerania a či sa kontroluje prekrytie textov.
type Obrazovka = (String, Box<dyn Fn(&Vzhlad, f32) -> Kreslic>, usize, bool);

fn obrazovky(st: StupnicaTv) -> Vec<Obrazovka> {
    let mut v: Vec<Obrazovka> = Vec::new();
    for (meno, stav, kod) in [
        ("spárovanie – kód", None, true),
        ("spárovanie – pripravujem", None, false),
        ("spárovanie – zlý kód", Some(StavSparovania::ZlyKod(3)), true),
        ("spárovanie – overuje", Some(StavSparovania::Overuje), true),
        ("spárovanie – uložené", Some(StavSparovania::Ulozene), true),
        ("spárovanie – vypršal", Some(StavSparovania::Vyprsal), true),
        ("spárovanie – priveľa", Some(StavSparovania::Zablokovane), true),
        ("spárovanie – bez siete", Some(StavSparovania::BezSiete), false),
    ] {
        let o = sparovanie(st, stav, kod);
        v.push((meno.into(), Box::new(move |vz, m| o.kresli(vz, m)), 1, true));
    }
    let mut t = ZadanieApi::nove(st, DruhApi::Tmdb);
    for c in KLUC.chars() {
        t.udalost(UdalostApi::Kluc(Kluc::Znak(c)));
    }
    v.push(("TMDB – písanie".into(), Box::new(move |vz, m| t.kresli(vz, m)), 1, false));
    let mut t2 = ZadanieApi::nove(st, DruhApi::Tmdb);
    for c in KLUC.chars() {
        t2.udalost(UdalostApi::Kluc(Kluc::Znak(c)));
    }
    t2.udalost(UdalostApi::Kluc(Kluc::Ok));
    let mut t3 = t2.clone();
    t2.udalost(UdalostApi::Chyba(0, "nastavenia.api.chyba.neplatne"));
    v.push(("TMDB – chyba".into(), Box::new(move |vz, m| t2.kresli(vz, m)), 1, false));
    t3.udalost(UdalostApi::Kluc(Kluc::Hore));
    v.push(("TMDB – overujem".into(), Box::new(move |vz, m| t3.kresli(vz, m)), 0, true));
    let mut s = ZadanieApi::nove(st, DruhApi::Sledovanie);
    for c in "sluzba.example".chars() {
        s.udalost(UdalostApi::Kluc(Kluc::Znak(c)));
    }
    s.udalost(UdalostApi::Kluc(Kluc::Ok));
    v.push(("služba – token".into(), Box::new(move |vz, m| s.kresli(vz, m)), 1, false));
    v
}

#[test]
fn obrazovky_pri_720p_1080p_4k_a_kazdej_velkosti_pisma() {
    let rezimy: Vec<(&str, f32)> = if cfg!(target_arch = "x86_64") {
        vec![("1280×720", 2.0 / 3.0), ("1920×1080", 1.0), ("3840×2160", 2.0)]
    } else {
        vec![("1920×1080", 1.0)]
    };
    let mut chyby = Vec::new();
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        let popis = st.popis.velkost;
        for (meno, kresli, ramikov, prekrytie) in obrazovky(st) {
            for (rezim, m) in &rezimy {
                // všetky jazyky v 1080p, ostatné režimy po slovensky (čas skúšky)
                let jazyky: &[Jazyk] = if *m == 1.0 { &Jazyk::VSETKY } else { &[Jazyk::Sk] };
                for &j in jazyky {
                    let n = format!("{meno} {} {rezim} {}", vp.text(), j.kod());
                    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                    merat_kontrast(true);
                    let mut k = kresli(&v, *m);
                    merat_kontrast(false);
                    assert_eq!(
                        (k.p.sirka, k.p.vyska),
                        ((1920.0 * m).round() as usize, (1080.0 * m).round() as usize),
                        "{n}: rozmer"
                    );
                    let r = ramiky(&k.p, NOC.zameranie, (40.0 * m) as usize);
                    if r != ramikov {
                        chyby.push(format!("{n}: rámikov {r}, má byť {ramikov}"));
                    }
                    let merania: Vec<Meranie> = k.merania.take().unwrap_or_default();
                    for x in merania.iter().filter(|x| !x.ikona && !x.co.trim().is_empty()) {
                        let v_ploche = x.x >= TV_OKRAJ_X_BEZ_OREZANIA - 0.5
                            && x.x + x.w <= 1920.0 - TV_OKRAJ_X_BEZ_OREZANIA + 0.5
                            && x.y >= TV_OKRAJ_Y_BEZ_OREZANIA - 0.5
                            && x.y + x.h <= 1080.0 - TV_OKRAJ_Y_BEZ_OREZANIA + 0.5;
                        if !v_ploche {
                            chyby.push(format!("{n}: „{}“ mimo bezpečnej plochy", x.co));
                        }
                        if x.velkost + 1e-3 < popis {
                            chyby.push(format!("{n}: „{}“ menší ako popis", x.co));
                        }
                        if x.co.contains("0123") {
                            chyby.push(format!("{n}: kľúč v obraze"));
                        }
                        if let Some(min) = pozadovany_kontrast(&NOC, x, true)
                            && x.najmensi + 1e-6 < min
                        {
                            chyby.push(format!("{n}: „{}“ {:.2} : 1, treba {min}", x.co, x.najmensi));
                        }
                    }
                    if prekrytie {
                        for (i, a) in merania.iter().enumerate() {
                            for b in &merania[i + 1..] {
                                if a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y {
                                    chyby.push(format!("{n}: „{}“ sa prekrýva s „{}“", a.co, b.co));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    chyby.sort();
    chyby.dedup();
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

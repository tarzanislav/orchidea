//! Rozloženie grafu (čiary, stĺpce) spoločné pre SVG (HTML) a PDF: os y s „peknými“ hodnotami, recesívna mriežka,
//! legenda pri dvoch a viac radoch, popisy osi x (pri nedostatku miesta len každý k-tý), stĺpce so zaobleným
//! koncom, čiary 2 j. so zaoblenými spojmi, body s prstencom farby povrchu, vodorovné čiary (cieľ, strop)
//! prerušovane s popisom. Kreslič ([`Kreslic`]) dostane len obdĺžniky, čiary, body a texty v súradniciach s osou y
//! nadol; farby sú úlohy ([`Atrament`]), ktoré si preloží na svoj vzhľad (svetlý, tmavý, tlač).

use super::{DruhGrafu, Graf, Rgb, cislo_sk};

/// Úloha farby v grafe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Atrament {
    Text,
    Text2,
    Mriezka,
    Os,
    Povrch,
    Rad(Rgb),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Zarovnanie {
    Vlavo,
    Stred,
    Vpravo,
}

/// Kus obrysu plochy (os y nadol).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Kus {
    Presun(f64, f64),
    Usecka(f64, f64),
    /// Bézierova krivka: dva riadiace body a koncový bod.
    Krivka(f64, f64, f64, f64, f64, f64),
}

/// Riadiaci bod štvrťkruhu Bézierovou krivkou: 4/3 · (√2 − 1).
pub(super) const KAPPA: f64 = 0.552_284_749_8;

/// Obrys stĺpca od základne `y0` po hodnotu `y1` so zaoblenými rohmi na konci údaja (polomer `r`).
pub(super) fn obrys_stlpca(x: f64, w: f64, y0: f64, y1: f64, r: f64) -> Vec<Kus> {
    let s = if y1 <= y0 { 1.0 } else { -1.0 };
    let r = r.min((y0 - y1).abs()).min(w / 2.0).max(0.0);
    let k = r * (1.0 - KAPPA);
    vec![
        Kus::Presun(x, y0),
        Kus::Usecka(x, y1 + s * r),
        Kus::Krivka(x, y1 + s * k, x + k, y1, x + r, y1),
        Kus::Usecka(x + w - r, y1),
        Kus::Krivka(x + w - k, y1, x + w, y1 + s * k, x + w, y1 + s * r),
        Kus::Usecka(x + w, y0),
    ]
}

/// Kruh štyrmi Bézierovými krivkami.
pub(super) fn obrys_kruhu(x: f64, y: f64, r: f64) -> Vec<Kus> {
    let k = r * KAPPA;
    vec![
        Kus::Presun(x + r, y),
        Kus::Krivka(x + r, y + k, x + k, y + r, x, y + r),
        Kus::Krivka(x - k, y + r, x - r, y + k, x - r, y),
        Kus::Krivka(x - r, y - k, x - k, y - r, x, y - r),
        Kus::Krivka(x + k, y - r, x + r, y - k, x + r, y),
    ]
}

/// Kreslič grafu (SVG, PDF).
pub(super) trait Kreslic {
    /// Vyplnená plocha (uzavretý obrys); `popis` je bublina pri ukázaní myšou (SVG).
    fn plocha(&mut self, obrys: &[Kus], farba: Atrament, popis: &str);
    /// Lomená čiara so zaoblenými koncami a spojmi.
    fn ciara(&mut self, body: &[(f64, f64)], farba: Atrament, hrubka: f64, prerusovana: bool);
    /// Text so základnou čiarou v `y`.
    fn text(&mut self, x: f64, y: f64, t: &str, velkost: f64, farba: Atrament, zarovnanie: Zarovnanie);
    /// Šírka textu.
    fn sirka(&self, t: &str, velkost: f64) -> f64;
}

/// Pekný krok osi: 1, 2, 2,5 alebo 5 × 10ⁿ, najbližší vyšší k `x`.
pub(super) fn pekny_krok(x: f64) -> f64 {
    if x.is_nan() || x <= 0.0 || !x.is_finite() {
        return 1.0;
    }
    let rad = 10f64.powf(x.log10().floor());
    let f = x / rad;
    let n = if f <= 1.0 {
        1.0
    } else if f <= 2.0 {
        2.0
    } else if f <= 2.5 {
        2.5
    } else if f <= 5.0 {
        5.0
    } else {
        10.0
    };
    n * rad
}

/// Hodnoty osi y: (spodok, vrch, krok, desatinných miest).
pub(super) fn os_y(g: &Graf) -> Option<(f64, f64, f64, usize)> {
    let hodnoty: Vec<f64> = g
        .rady
        .iter()
        .flat_map(|r| r.hodnoty.iter().flatten().copied())
        .chain(g.ciary.iter().map(|c| c.0))
        .filter(|v| v.is_finite())
        .collect();
    if hodnoty.is_empty() || g.os_x.is_empty() {
        return None;
    }
    let (mut lo, mut hi) = hodnoty.iter().fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    if g.druh == DruhGrafu::Stlpce {
        lo = lo.min(0.0);
        hi = hi.max(0.0);
    }
    if hi - lo < 1e-9 {
        lo -= 1.0;
        hi += 1.0;
    }
    let krok = pekny_krok((hi - lo) / 5.0);
    let (lo, hi) = ((lo / krok).floor() * krok, (hi / krok).ceil() * krok);
    // desatinných miest toľko, koľko má krok (2,5 → 1; 0,25 → 2)
    let mut desatinne = 0;
    while desatinne < 6 && {
        let x = krok * 10f64.powi(desatinne as i32);
        (x - x.round()).abs() > 1e-6 * x.max(1.0)
    } {
        desatinne += 1;
    }
    Some((lo, hi, krok, desatinne))
}

/// Skráti text na šírku `max` (koniec „…“).
fn skrat(k: &dyn Kreslic, t: &str, velkost: f64, max: f64) -> String {
    if k.sirka(t, velkost) <= max {
        return t.into();
    }
    let mut s = String::new();
    for c in t.chars() {
        if k.sirka(&format!("{s}{c}…"), velkost) > max {
            break;
        }
        s.push(c);
    }
    s.trim_end().to_string() + "…"
}

/// Nakreslí graf do obdĺžnika (`x0`, `y0`, `w`, `h`); `m` je mierka (1 = body obrazovky, PDF ≈ 0,75).
#[allow(clippy::too_many_arguments)]
pub(super) fn kresli(k: &mut dyn Kreslic, g: &Graf, x0: f64, y0: f64, w: f64, h: f64, m: f64) {
    let (ts, ts2) = (12.0 * m, 11.0 * m);
    let mut y = y0;
    // legenda – pri dvoch a viac radoch (jeden rad pomenuje nadpis)
    if g.rady.len() >= 2 {
        let mut x = x0;
        let riadok = ts * 1.7;
        for r in g.rady {
            let s = 14.0 * m + k.sirka(&r.nazov, ts2) + 18.0 * m;
            if x + s > x0 + w && x > x0 {
                x = x0;
                y += riadok;
            }
            let (sx, sy) = (x, y + ts * 0.95 - 10.0 * m);
            let obrys = obrys_stlpca(sx, 10.0 * m, sy + 10.0 * m, sy, 2.0 * m);
            k.plocha(&obrys, Atrament::Rad(r.farba), &r.nazov);
            k.text(x + 14.0 * m, y + ts * 0.95, &r.nazov, ts2, Atrament::Text, Zarovnanie::Vlavo);
            x += s;
        }
        y += riadok + 2.0 * m;
    }
    let Some((lo, hi, krok, desatinne)) = os_y(g) else {
        k.text(x0 + w / 2.0, y0 + h / 2.0, "bez údajov", ts, Atrament::Text2, Zarovnanie::Stred);
        return;
    };
    let popis_y = |v: f64| format!("{v:.desatinne$}").replace('.', ",").replace("-0", "0");
    let mut znacky = Vec::new();
    let mut v = lo;
    while v <= hi + krok * 1e-6 {
        znacky.push(v);
        v += krok;
    }
    let lavy = znacky.iter().map(|&v| k.sirka(&popis_y(v), ts2)).fold(0.0, f64::max) + 8.0 * m;
    if !g.jednotka.is_empty() {
        k.text(x0, y + ts, g.jednotka, ts2, Atrament::Text2, Zarovnanie::Vlavo);
        y += ts * 1.2;
    }
    // vodorovné čiary majú popis vpravo vedľa grafu (nezrazí sa so stĺpcami ani s bodmi)
    let ts3 = ts2 * 0.9;
    let pravy = g.ciary.iter().map(|c| k.sirka(&c.1, ts3) + 10.0 * m).fold(4.0 * m, f64::max);
    let (px0, px1) = (x0 + lavy, x0 + w - pravy);
    let (py0, py1) = (y + 8.0 * m, y0 + h - ts * 2.0);
    let ys = |v: f64| py1 - (v - lo) / (hi - lo) * (py1 - py0);
    for &v in &znacky {
        let yy = ys(v);
        k.ciara(&[(px0, yy), (px1, yy)], Atrament::Mriezka, m, false);
        k.text(px0 - 6.0 * m, yy + ts2 * 0.35, &popis_y(v), ts2, Atrament::Text2, Zarovnanie::Vpravo);
    }
    let zakladna = if lo <= 0.0 && 0.0 <= hi { ys(0.0) } else { py1 };
    let n = g.os_x.len();
    let pasmo = (px1 - px0) / n as f64;
    // popisy osi x: pri nedostatku miesta len každý k-tý
    let najsirsi = g.os_x.iter().map(|t| k.sirka(t, ts2)).fold(0.0, f64::max);
    let kazdy = ((najsirsi + 8.0 * m) / pasmo).ceil().max(1.0) as usize;
    let kazdy = if kazdy > 1 && g.druh == DruhGrafu::Stlpce { 1 } else { kazdy };
    for (i, t) in g.os_x.iter().enumerate() {
        if i % kazdy == 0 {
            let t = skrat(k, t, ts2, pasmo * kazdy as f64 - 4.0 * m);
            let x = px0 + pasmo * (i as f64 + 0.5);
            k.text(x, py1 + ts * 1.4, &t, ts2, Atrament::Text2, Zarovnanie::Stred);
        }
    }
    let jednotka = if g.jednotka.is_empty() { String::new() } else { format!(" {}", g.jednotka) };
    match g.druh {
        DruhGrafu::Stlpce => {
            let pocet = g.rady.len().max(1);
            let medzera = 2.0 * m;
            let skupina = pasmo * 0.72;
            let sirka = ((skupina - medzera * (pocet - 1) as f64) / pocet as f64).clamp(m, 24.0 * m);
            let spolu = sirka * pocet as f64 + medzera * (pocet - 1) as f64;
            let stlpcov = g.rady.iter().flat_map(|r| r.hodnoty.iter().flatten()).count();
            for i in 0..n {
                let xs = px0 + pasmo * (i as f64 + 0.5) - spolu / 2.0;
                for (j, r) in g.rady.iter().enumerate() {
                    let Some(v) = r.hodnoty.get(i).copied().flatten().filter(|v| v.is_finite()) else {
                        continue;
                    };
                    let x = xs + j as f64 * (sirka + medzera);
                    let popis = format!("{} · {}: {}{jednotka}", r.nazov, g.os_x[i], cislo_sk(v));
                    k.plocha(
                        &obrys_stlpca(x, sirka, zakladna, ys(v), 4.0 * m),
                        Atrament::Rad(r.farba),
                        &popis,
                    );
                    // hodnota na konci stĺpca, ak sa zmestí (a stĺpcov nie je priveľa)
                    let t = cislo_sk(v);
                    if stlpcov <= 16
                        && k.sirka(&t, ts2 * 0.9) <= sirka + medzera + pasmo * 0.28 / pocet as f64
                    {
                        let ty = if v >= 0.0 { ys(v) - 4.0 * m } else { ys(v) + ts2 };
                        k.text(x + sirka / 2.0, ty, &t, ts2 * 0.9, Atrament::Text, Zarovnanie::Stred);
                    }
                }
            }
        }
        DruhGrafu::Ciary => {
            for r in g.rady {
                let body: Vec<Option<(f64, f64)>> = (0..n)
                    .map(|i| {
                        let v = r.hodnoty.get(i).copied().flatten().filter(|v| v.is_finite())?;
                        Some((px0 + pasmo * (i as f64 + 0.5), ys(v)))
                    })
                    .collect();
                // súvislé úseky (chýbajúca hodnota čiaru preruší)
                let mut usek = Vec::new();
                for b in body.iter().chain([&None]) {
                    match b {
                        Some(p) => usek.push(*p),
                        None => {
                            if usek.len() >= 2 {
                                k.ciara(&usek, Atrament::Rad(r.farba), 2.0 * m, false);
                            }
                            usek.clear();
                        }
                    }
                }
                for (i, b) in body.iter().enumerate() {
                    let Some((x, yy)) = *b else { continue };
                    let osamely = i.checked_sub(1).is_none_or(|j| body[j].is_none())
                        && body.get(i + 1).is_none_or(Option::is_none);
                    if n <= 16 || osamely {
                        let v = r.hodnoty[i].unwrap_or(0.0);
                        let popis = format!("{} · {}: {}{jednotka}", r.nazov, g.os_x[i], cislo_sk(v));
                        k.plocha(&obrys_kruhu(x, yy, 6.0 * m), Atrament::Povrch, &popis);
                        k.plocha(&obrys_kruhu(x, yy, 4.0 * m), Atrament::Rad(r.farba), &popis);
                    }
                }
            }
        }
    }
    k.ciara(&[(px0, zakladna), (px1, zakladna)], Atrament::Os, m, false);
    // vodorovné čiary navrchu; popisy zhora nadol aspoň o riadok od seba
    let mut popisy: Vec<(f64, &str)> = Vec::new();
    for (v, popis) in g.ciary {
        if *v < lo || *v > hi {
            continue;
        }
        let yy = ys(*v);
        k.ciara(&[(px0, yy), (px1, yy)], Atrament::Text2, m, true);
        popisy.push((yy + ts3 * 0.35, popis));
    }
    popisy.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut posledny = f64::MIN;
    for (y, popis) in popisy {
        let y = y.max(posledny + ts3 * 1.15);
        k.text(px1 + 6.0 * m, y, popis, ts3, Atrament::Text2, Zarovnanie::Vlavo);
        posledny = y;
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::export::Rad;

    /// Kreslič, ktorý si len zapamätá, čo dostal.
    #[derive(Default)]
    struct Zapis {
        plochy: Vec<(Atrament, String)>,
        ciary: Vec<(Atrament, bool, usize)>,
        texty: Vec<String>,
    }

    impl Kreslic for Zapis {
        fn plocha(&mut self, _: &[Kus], farba: Atrament, popis: &str) {
            self.plochy.push((farba, popis.into()));
        }
        fn ciara(&mut self, body: &[(f64, f64)], farba: Atrament, _: f64, prerusovana: bool) {
            self.ciary.push((farba, prerusovana, body.len()));
        }
        fn text(&mut self, _: f64, _: f64, t: &str, _: f64, _: Atrament, _: Zarovnanie) {
            self.texty.push(t.into());
        }
        fn sirka(&self, t: &str, velkost: f64) -> f64 {
            t.chars().count() as f64 * velkost * 0.55
        }
    }

    #[test]
    fn pekne_kroky_a_os() {
        assert_eq!(
            (pekny_krok(7.0), pekny_krok(1.3), pekny_krok(0.22), pekny_krok(420.0)),
            (10.0, 2.0, 0.25, 500.0)
        );
        assert_eq!(pekny_krok(0.0), 1.0);
        let os = ["a".to_string(), "b".to_string()];
        let rady = [Rad { nazov: "r".into(), farba: [1, 2, 3], hodnoty: vec![Some(41.0), Some(57.5)] }];
        let ciary = [(60.0, "cieľ".to_string())];
        let g = Graf { druh: DruhGrafu::Ciary, os_x: &os, rady: &rady, jednotka: "°C", ciary: &ciary };
        assert_eq!(os_y(&g), Some((40.0, 60.0, 5.0, 0)));
        let g = Graf { druh: DruhGrafu::Stlpce, ..g };
        assert_eq!(os_y(&g), Some((0.0, 60.0, 20.0, 0)), "stĺpce od nuly");
        let r2 = [Rad { nazov: "r".into(), farba: [1, 2, 3], hodnoty: vec![Some(48.0), Some(59.0)] }];
        let g2 = Graf { druh: DruhGrafu::Ciary, rady: &r2, ciary: &[], ..g };
        assert_eq!(os_y(&g2), Some((47.5, 60.0, 2.5, 1)), "krok 2,5 – jedno desatinné miesto");
        let r3 = [Rad { nazov: "r".into(), farba: [1, 2, 3], hodnoty: vec![Some(0.1), Some(1.2)] }];
        assert_eq!(os_y(&Graf { rady: &r3, ..g2 }).map(|o| (o.2, o.3)), Some((0.25, 2)));
        let g = Graf { rady: &[], ciary: &[], ..g };
        assert_eq!(os_y(&g), None);
    }

    #[test]
    fn graf_ciar_preruseny_a_osamely_bod() {
        let os: Vec<String> = (1..=5).map(|i| format!("{i}. 11.")).collect();
        let rady = [
            Rad {
                nazov: "A".into(),
                farba: [1, 2, 3],
                hodnoty: vec![Some(1.0), Some(2.0), None, Some(3.0), Some(4.0)],
            },
            Rad { nazov: "B".into(), farba: [4, 5, 6], hodnoty: vec![None, None, Some(2.5), None, None] },
        ];
        let ciary = [(3.5, "cieľ".to_string())];
        let g = Graf { druh: DruhGrafu::Ciary, os_x: &os, rady: &rady, jednotka: "°C", ciary: &ciary };
        let mut z = Zapis::default();
        kresli(&mut z, &g, 0.0, 0.0, 600.0, 300.0, 1.0);
        let ciary_radov: Vec<usize> =
            z.ciary.iter().filter(|c| matches!(c.0, Atrament::Rad(_))).map(|c| c.2).collect();
        assert_eq!(ciary_radov, vec![2, 2], "rad A v dvoch úsekoch, rad B bez čiary");
        assert_eq!(
            z.plochy.iter().filter(|p| p.0 == Atrament::Rad([4, 5, 6])).count(),
            2,
            "legenda + osamelý bod B"
        );
        assert!(z.ciary.iter().any(|c| c.0 == Atrament::Text2 && c.1), "vodorovná čiara prerušovane");
        assert!(z.texty.contains(&"cieľ".to_string()) && z.texty.contains(&"°C".to_string()));
        assert!(z.plochy.iter().any(|p| p.1 == "A · 4. 11.: 3 °C"));
    }

    #[test]
    fn graf_stlpcov_a_prazdny() {
        let os = ["01".to_string(), "02".to_string()];
        let rady = [Rad { nazov: "x".into(), farba: [1, 2, 3], hodnoty: vec![Some(-2.0), None] }];
        let g = Graf { druh: DruhGrafu::Stlpce, os_x: &os, rady: &rady, jednotka: "", ciary: &[] };
        let mut z = Zapis::default();
        kresli(&mut z, &g, 0.0, 0.0, 400.0, 200.0, 1.0);
        assert_eq!(z.plochy.len(), 1, "jeden rad bez legendy, jeden stĺpec");
        assert!(z.texty.contains(&"-2".to_string()));
        let g = Graf { os_x: &[], rady: &[], ..g };
        let mut z = Zapis::default();
        kresli(&mut z, &g, 0.0, 0.0, 400.0, 200.0, 1.0);
        assert_eq!(z.texty, vec!["bez údajov"]);
        // zaoblený koniec stĺpca nahor aj nadol
        let o = obrys_stlpca(0.0, 10.0, 100.0, 50.0, 4.0);
        assert_eq!((o[1], o[3]), (Kus::Usecka(0.0, 54.0), Kus::Usecka(6.0, 50.0)));
        let o = obrys_stlpca(0.0, 10.0, 100.0, 150.0, 4.0);
        assert_eq!(o[1], Kus::Usecka(0.0, 146.0));
    }
}

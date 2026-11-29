//! HTML – jedna stránka bez cudzích súborov: svetlý alebo tmavý vzhľad podľa `prefers-color-scheme` (farby buniek
//! a radov majú vlastné tmavé odtiene), tabuľky s farbami, grafy ako vložené SVG s bublinou pri ukázaní myšou
//! a s tabuľkou údajov pod grafom. Pri tlači svetlý vzhľad.

use super::graf::{self, Atrament, Kreslic, Kus, Zarovnanie};
use super::{
    AKCENT, Bunka, Cast, FARBY_RADOV, FARBY_RADOV_TMAVE, HLAVICKA, Rgb, TEXT, Zostava, graf_ako_tabulka, jas,
    kontrastna, xml, zmes,
};
use orchidea_pismo::Pismo;

/// Povrch tmavého vzhľadu a svetlý text naň.
const TMAVY_POVRCH: Rgb = [0x19, 0x19, 0x19];
const TMAVY_TEXT: Rgb = [0xEF, 0xEF, 0xEF];

fn css(f: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", f[0], f[1], f[2])
}

/// Tmavý odtieň farby textu: tmavé farby sa zosvetlia, aby boli čitateľné na tmavom povrchu.
fn text_tmavy(f: Rgb) -> Rgb {
    if jas(f) < 0.18 { zmes(f, TMAVY_TEXT, 0.55) } else { f }
}

/// Tmavý odtieň farby radu (z overenej palety, inak rovnaká farba).
fn rad_tmavy(f: Rgb) -> Rgb {
    FARBY_RADOV.iter().position(|x| *x == f).map_or(f, |i| FARBY_RADOV_TMAVE[i])
}

/// Triedy farieb: bunky (pozadie, text) a rady grafov – každá kombinácia raz.
#[derive(Debug, Default)]
struct Triedy {
    bunky: Vec<(Option<Rgb>, Option<Rgb>)>,
    rady: Vec<Rgb>,
}

impl Triedy {
    fn bunka(&self, b: &Bunka) -> Option<usize> {
        let k = (b.farba_pozadia, b.farba_textu);
        if k == (None, None) {
            return None;
        }
        self.bunky.iter().position(|x| *x == k)
    }

    fn pridaj_bunku(&mut self, b: &Bunka) {
        let k = (b.farba_pozadia, b.farba_textu);
        if k != (None, None) && !self.bunky.contains(&k) {
            self.bunky.push(k);
        }
    }

    fn rad(&self, f: Rgb) -> usize {
        self.rady.iter().position(|x| *x == f).unwrap_or(0)
    }

    fn z_zostavy(z: &Zostava) -> Triedy {
        let mut t = Triedy::default();
        for c in &z.casti {
            match c {
                Cast::Tabulka { riadky, .. } => riadky.iter().flatten().for_each(|b| t.pridaj_bunku(b)),
                Cast::Graf { rady, .. } => {
                    for r in rady {
                        if !t.rady.contains(&r.farba) {
                            t.rady.push(r.farba);
                        }
                    }
                    if let Some(g) = c.graf() {
                        graf_ako_tabulka(&g).1.iter().flatten().for_each(|b| t.pridaj_bunku(b));
                    }
                }
                Cast::Odsek(_) => {}
            }
        }
        t
    }

    /// Pravidlá CSS: svetlý vzhľad a tmavý vzhľad (v `@media`).
    fn css(&self, tmavy: bool) -> String {
        let mut v = String::new();
        for (i, (pozadie, text)) in self.bunky.iter().enumerate() {
            let (p, t) = if tmavy {
                let p = pozadie.map(|p| zmes(p, TMAVY_POVRCH, 0.7));
                (p, Some(text.map_or(TMAVY_TEXT, text_tmavy)))
            } else {
                (*pozadie, text.or(pozadie.map(kontrastna)))
            };
            v += &format!(".f{i}{{");
            if let Some(p) = p {
                v += &format!("background:{};", css(p));
            }
            if let Some(t) = t {
                v += &format!("color:{};", css(t));
            }
            v += "}";
        }
        for (i, f) in self.rady.iter().enumerate() {
            let f = if tmavy { rad_tmavy(*f) } else { *f };
            v += &format!(".r{i}{{fill:{0}}}.r{i}c{{stroke:{0}}}", css(f));
        }
        v
    }
}

/// Kreslič SVG: súradnice v bodoch obrazovky, farby cez triedy (vzhľad mení CSS).
struct Svg<'a> {
    v: String,
    triedy: &'a Triedy,
    pismo: &'a Pismo,
}

fn n(x: f64) -> String {
    let t = format!("{x:.1}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" { "0".into() } else { t.into() }
}

impl Svg<'_> {
    fn trieda(&self, a: Atrament, ciara: bool) -> String {
        match (a, ciara) {
            (Atrament::Text, _) => "t".into(),
            (Atrament::Text2, _) => "t2".into(),
            (Atrament::Mriezka, _) => "m".into(),
            (Atrament::Os, _) => "o".into(),
            (Atrament::Povrch, false) => "p".into(),
            (Atrament::Povrch, true) => "pc".into(),
            (Atrament::Rad(f), false) => format!("r{}", self.triedy.rad(f)),
            (Atrament::Rad(f), true) => format!("r{}c", self.triedy.rad(f)),
        }
    }
}

impl Kreslic for Svg<'_> {
    fn plocha(&mut self, obrys: &[Kus], farba: Atrament, popis: &str) {
        let mut d = String::new();
        for k in obrys {
            d += &match *k {
                Kus::Presun(x, y) => format!("M{} {}", n(x), n(y)),
                Kus::Usecka(x, y) => format!("L{} {}", n(x), n(y)),
                Kus::Krivka(a, b, c, e, x, y) => {
                    format!("C{} {} {} {} {} {}", n(a), n(b), n(c), n(e), n(x), n(y))
                }
            };
        }
        let trieda = self.trieda(farba, false);
        if popis.is_empty() {
            self.v += &format!("<path class=\"{trieda}\" d=\"{d}Z\"/>");
        } else {
            self.v += &format!("<path class=\"{trieda}\" d=\"{d}Z\"><title>{}</title></path>", xml(popis));
        }
    }

    fn ciara(&mut self, body: &[(f64, f64)], farba: Atrament, hrubka: f64, prerusovana: bool) {
        let b: Vec<String> = body.iter().map(|(x, y)| format!("{},{}", n(*x), n(*y))).collect();
        let trieda = match farba {
            Atrament::Rad(_) | Atrament::Povrch => self.trieda(farba, true),
            a => format!("{}c", self.trieda(a, true)),
        };
        self.v += &format!(
            "<polyline class=\"{trieda}\" fill=\"none\" stroke-width=\"{}\" stroke-linecap=\"round\" \
             stroke-linejoin=\"round\"{} points=\"{}\"/>",
            n(hrubka),
            if prerusovana { " stroke-dasharray=\"5 4\"" } else { "" },
            b.join(" ")
        );
    }

    fn text(&mut self, x: f64, y: f64, t: &str, velkost: f64, farba: Atrament, zarovnanie: Zarovnanie) {
        let kotva = match zarovnanie {
            Zarovnanie::Vlavo => "",
            Zarovnanie::Stred => " text-anchor=\"middle\"",
            Zarovnanie::Vpravo => " text-anchor=\"end\"",
        };
        self.v += &format!(
            "<text class=\"{}\" x=\"{}\" y=\"{}\" font-size=\"{}\"{kotva}>{}</text>",
            self.trieda(farba, false),
            n(x),
            n(y),
            n(velkost),
            xml(t)
        );
    }

    fn sirka(&self, t: &str, velkost: f64) -> f64 {
        // odhad podľa písma STONKA (výška veľkého písmena ≈ 0,7 veľkosti písma prehliadača)
        f64::from(self.pismo.sirka(t, (velkost * 0.7) as f32, (velkost * 0.07) as f32))
    }
}

/// Šírka a výška grafu v SVG (body obrazovky; obrázok sa prispôsobí šírke stránky).
const SIRKA_SVG: f64 = 760.0;
const VYSKA_SVG: f64 = 320.0;

fn tabulka(t: &mut String, triedy: &Triedy, hlavicka: &[String], riadky: &[Vec<Bunka>]) {
    let n = riadky.iter().map(Vec::len).max().unwrap_or(0).max(hlavicka.len());
    if n == 0 {
        *t += "<p class=\"poznamka\">(bez údajov)</p>\n";
        return;
    }
    *t += "<div class=\"tabulka\"><table>\n";
    if !hlavicka.is_empty() {
        *t += "<thead><tr>";
        for s in 0..n {
            *t += &format!("<th>{}</th>", xml(hlavicka.get(s).map_or("", String::as_str)));
        }
        *t += "</tr></thead>\n";
    }
    *t += "<tbody>\n";
    for r in riadky {
        *t += "<tr>";
        for s in 0..n {
            let prazdna = Bunka::default();
            let b = r.get(s).unwrap_or(&prazdna);
            let mut triedy_bunky = Vec::new();
            if let Some(i) = triedy.bunka(b) {
                triedy_bunky.push(format!("f{i}"));
            }
            if b.je_cislo() {
                triedy_bunky.push("c".into());
            }
            if b.tucne {
                triedy_bunky.push("b".into());
            }
            if b.kurziva {
                triedy_bunky.push("i".into());
            }
            let trieda = if triedy_bunky.is_empty() {
                String::new()
            } else {
                format!(" class=\"{}\"", triedy_bunky.join(" "))
            };
            *t += &format!("<td{trieda}>{}</td>", xml(&b.text).replace('\n', "<br>"));
        }
        *t += "</tr>\n";
    }
    *t += "</tbody></table></div>\n";
}

/// Celá stránka HTML.
pub(super) fn html(z: &Zostava) -> String {
    let triedy = Triedy::z_zostavy(z);
    let pismo = Pismo::stonka();
    let hlavicka_tmava = zmes(HLAVICKA, TMAVY_POVRCH, 0.82);
    let mut t = format!(
        "<!DOCTYPE html>\n<html lang=\"sk\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"color-scheme\" content=\"light dark\">\n<meta name=\"generator\" content=\"ORCHIDEA – zberač meraní\">\n\
         <title>{}</title>\n<style>\n\
         :root{{color-scheme:light dark;--povrch:#ffffff;--plocha:#f9f9f9;--text:{};--text2:#666666;--mriezka:#e7e7e7;\
         --os:#c2c2c2;--okraj:rgba(11,11,11,.12);--hlavicka:{};--akcent:{}}}\n{}\n\
         @media (prefers-color-scheme:dark){{:root{{--povrch:#191919;--plocha:#0b0b0b;--text:#efefef;--text2:#9c9c9c;\
         --mriezka:#303030;--os:#474747;--okraj:rgba(255,255,255,.12);--hlavicka:{};--akcent:#6fd08c}}{}}}\n\
         @media print{{:root{{--povrch:#ffffff;--plocha:#ffffff;--text:{};--text2:#666666;--mriezka:#e7e7e7;--os:#c2c2c2;\
         --hlavicka:{};--akcent:{}}}{}section{{break-inside:avoid}}}}\n\
         *{{box-sizing:border-box}}\n\
         body{{margin:0;background:var(--plocha);color:var(--text);font:15px/1.45 system-ui,-apple-system,\"Segoe UI\",sans-serif}}\n\
         main{{max-width:1120px;margin:0 auto;padding:28px 20px 48px}}\n\
         h1{{margin:0 0 4px;font-size:28px;color:var(--akcent)}}\n\
         h2{{margin:0 0 12px;font-size:18px;color:var(--akcent)}}\n\
         .podnadpis,.poznamka{{color:var(--text2)}}\n.podnadpis{{margin:0 0 20px}}\n\
         section{{background:var(--povrch);border:1px solid var(--okraj);border-radius:10px;padding:16px 18px;margin:0 0 16px}}\n\
         .tabulka{{overflow-x:auto}}\n\
         table{{border-collapse:collapse;width:100%;font-size:14px;font-variant-numeric:tabular-nums}}\n\
         th,td{{border:1px solid var(--okraj);padding:5px 8px;text-align:left;vertical-align:top}}\n\
         th{{background:var(--hlavicka);font-weight:600}}\n\
         td.c{{text-align:right;white-space:nowrap}}\n.b{{font-weight:600}}\n.i{{font-style:italic}}\n\
         svg{{display:block;width:100%;height:auto;font-family:inherit}}\n\
         svg .t{{fill:var(--text)}}svg .t2{{fill:var(--text2)}}svg .p{{fill:var(--povrch)}}\
         svg .tc{{stroke:var(--text)}}svg .t2c{{stroke:var(--text2)}}svg .mc{{stroke:var(--mriezka)}}svg .oc{{stroke:var(--os)}}\
         svg .pc{{stroke:var(--povrch)}}\n\
         details{{margin-top:8px}}summary{{cursor:pointer;color:var(--text2)}}\n\
         </style>\n</head>\n<body>\n<main>\n<h1>{}</h1>\n",
        xml(&z.nazov),
        css(TEXT),
        css(HLAVICKA),
        css(AKCENT),
        triedy.css(false),
        css(hlavicka_tmava),
        triedy.css(true),
        css(TEXT),
        css(HLAVICKA),
        css(AKCENT),
        triedy.css(false),
        xml(&z.nazov)
    );
    if !z.podnadpis.is_empty() {
        t += &format!("<p class=\"podnadpis\">{}</p>\n", xml(&z.podnadpis));
    }
    for c in &z.casti {
        match c {
            Cast::Odsek(o) => t += &format!("<section><p>{}</p></section>\n", xml(o).replace('\n', "<br>")),
            Cast::Tabulka { nazov, hlavicka, riadky } => {
                t += &format!("<section>\n<h2>{}</h2>\n", xml(nazov));
                tabulka(&mut t, &triedy, hlavicka, riadky);
                t += "</section>\n";
            }
            Cast::Graf { nazov, .. } => {
                let Some(g) = c.graf() else { continue };
                t += &format!("<section>\n<h2>{}</h2>\n", xml(nazov));
                if graf::os_y(&g).is_none() {
                    t += "<p class=\"poznamka\">(graf bez údajov)</p>\n</section>\n";
                    continue;
                }
                let mut s = Svg { v: String::new(), triedy: &triedy, pismo: &pismo };
                graf::kresli(&mut s, &g, 8.0, 6.0, SIRKA_SVG - 16.0, VYSKA_SVG - 10.0, 1.0);
                t += &format!(
                    "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\" role=\"img\" aria-label=\"{}\">{}</svg>\n",
                    n(SIRKA_SVG),
                    n(VYSKA_SVG),
                    xml(nazov),
                    s.v
                );
                let (h, r) = graf_ako_tabulka(&g);
                t += "<details><summary>Údaje grafu</summary>\n";
                tabulka(&mut t, &triedy, &h, &r);
                t += "</details>\n</section>\n";
            }
        }
    }
    t += "</main>\n</body>\n</html>\n";
    t
}

#[cfg(test)]
mod skusky {
    use super::super::kancelaria::skusky::kontrola_xml;
    use super::super::skusky::vymyslena;
    use super::*;

    /// Párovanie značiek HTML (bez prázdnych prvkov a obsahu `<style>`); vráti počet prvkov.
    fn kontrola_html(t: &str) -> Result<usize, String> {
        const PRAZDNE: [&str; 6] = ["meta", "br", "link", "img", "hr", "input"];
        let mut zasobnik: Vec<String> = Vec::new();
        let mut prvkov = 0;
        let mut i = 0;
        while let Some(j) = t[i..].find('<') {
            let z = i + j;
            let k = z + t[z..].find('>').ok_or("neukončená značka")?;
            let znacka = &t[z + 1..k];
            i = k + 1;
            if znacka.starts_with('!') {
                continue;
            }
            if let Some(meno) = znacka.strip_prefix('/') {
                match zasobnik.pop() {
                    Some(m) if m == meno => {}
                    m => return Err(format!("</{meno}> nezodpovedá {m:?}")),
                }
                continue;
            }
            let meno = znacka.split_whitespace().next().unwrap_or("").trim_end_matches('/').to_string();
            prvkov += 1;
            if meno == "style" {
                let koniec = t[i..].find("</style>").ok_or("neukončený štýl")?;
                i += koniec + "</style>".len();
                continue;
            }
            if !znacka.ends_with('/') && !PRAZDNE.contains(&meno.as_str()) {
                zasobnik.push(meno);
            }
        }
        if zasobnik.is_empty() { Ok(prvkov) } else { Err(format!("neukončené {zasobnik:?}")) }
    }

    #[test]
    fn html_svetly_tmavy_tabulky_a_svg() {
        let t = html(&vymyslena());
        assert!(t.starts_with("<!DOCTYPE html>\n<html lang=\"sk\">"));
        assert!(kontrola_html(&t).unwrap() > 200);
        assert!(t.contains("@media (prefers-color-scheme:dark)"));
        assert!(t.contains("X96 &quot;Max&quot;; Plus") && t.contains("bez správy<br>od 12:40"));
        assert!(t.contains("RPi 3 B+ &lt;plast&gt; &amp; chladič"));
        // každé SVG je samostatne dobre utvorené XML
        let mut svg = 0;
        for (z, _) in t.match_indices("<svg ") {
            let k = z + t[z..].find("</svg>").unwrap() + 6;
            kontrola_xml(&t[z..k]).unwrap();
            svg += 1;
        }
        assert_eq!(svg, 2, "prázdny graf je len poznámka");
        assert!(t.contains("<title>najvyššia · 01 ODROID C4: 57 °C</title>"));
        assert!(t.contains("stroke-dasharray") && t.contains("(graf bez údajov)"));
        // farby buniek: svetlé pozadie s tmavým textom, v tmavom vzhľade tmavší odtieň
        let tr = Triedy::z_zostavy(&vymyslena());
        assert!(tr.css(false).contains(&format!(
            "background:{};color:{}",
            css(super::super::DOBRE),
            css(TEXT)
        )));
        assert!(tr.css(true).contains(&format!("color:{}", css(TMAVY_TEXT))));
        assert_eq!(rad_tmavy(FARBY_RADOV[0]), FARBY_RADOV_TMAVE[0]);
        assert!(kontrola_html("<p><b></p></b>").is_err());
    }
}

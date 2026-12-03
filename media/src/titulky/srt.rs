//! **SubRip (SRT)** – zaužívaný formát bez normy: bloky oddelené prázdnym riadkom, poradové číslo, časy
//! `HH:MM:SS,mmm --> HH:MM:SS,mmm`, riadky textu. Značky ako v bežných prehrávačoch: `<b>`, `<i>`, `<u>`, `<s>`,
//! `<font color="…">` a zarovnanie `{\anN}` prevzaté z ASS (číselnica 1–9). Tolerancia: bodka namiesto čiarky,
//! 1–3 číslice milisekúnd, chýbajúce poradové číslo, súradnice `X1:…` za časmi, medzery v prázdnych riadkoch.
//!
//! Text značky v Matroske (`S_TEXT/UTF8`) má ten istý tvar – [`text_na_riadky`].

use super::ass::PolohaAss;
use super::vtt::pridaj_text;
use super::{Format, FormatTitulkov, Poloha, Titulky, Titulok, Usek, farba_html, odkazy, text_suboru};
use orchidea_jadro::Vysledok;

/// Čas `H:MM:SS,mmm` (aj bodka, 1–3 číslice milisekúnd) v ns.
pub fn cas(t: &str) -> Option<i64> {
    let t = t.trim();
    let (hms, ms) = t.split_once([',', '.']).unwrap_or((t, "0"));
    if ms.is_empty() || ms.len() > 3 || !ms.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let ms: i64 = format!("{ms:0<3}").parse().ok()?;
    let casti: Vec<&str> = hms.split(':').collect();
    let [h, m, s] = casti.as_slice() else { return None };
    let cislo = |x: &str, najviac: i64| -> Option<i64> {
        let x = x.trim();
        if x.is_empty() || x.len() > 9 || !x.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        x.parse().ok().filter(|&v| v <= najviac)
    };
    super::ns_z(cislo(h, i64::MAX)?, cislo(m, 59)?, cislo(s, 59)?, ms)
}

/// Riadok s časmi `od --> do [X1:…]`.
fn casy(r: &str) -> Option<(i64, i64)> {
    let (od, za) = r.split_once("-->")?;
    let po = za.split_ascii_whitespace().next()?;
    Some((cas(od)?, cas(po)?))
}

/// Text značky SRT (aj Matroska `S_TEXT/UTF8`) → riadky úsekov a zarovnanie `{\anN}`, ak je.
pub fn text_na_riadky(t: &str) -> (Vec<Vec<Usek>>, Option<u8>) {
    let mut riadky: Vec<Vec<Usek>> = vec![Vec::new()];
    let mut zasobnik: Vec<(String, Format)> = Vec::new();
    let mut zarovnanie = None;
    let mut zvysok = t;
    while !zvysok.is_empty() {
        let f = zasobnik.last().map(|z| z.1.clone()).unwrap_or_default();
        let Some(i) = zvysok.find(['<', '{']) else {
            pridaj_text(&mut riadky, &odkazy(zvysok), &f);
            break;
        };
        pridaj_text(&mut riadky, &odkazy(&zvysok[..i]), &f);
        let za = &zvysok[i + 1..];
        let je_ass = zvysok[i..].starts_with('{');
        let koniec = if je_ass { '}' } else { '>' };
        // značka: `<b>`, `</i>`, `<font …>` alebo `{\…}` – inak je znak obyčajný text („a < b“)
        let platna = za.find(koniec).filter(|&j| j <= 256).filter(|&j| {
            let z = &za[..j];
            !z.contains(['<', '{', '\n'])
                && if je_ass {
                    z.starts_with('\\')
                } else {
                    z.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/')
                }
        });
        let Some(j) = platna else {
            pridaj_text(&mut riadky, &zvysok[i..i + 1], &f);
            zvysok = za;
            continue;
        };
        let znacka = za[..j].trim();
        zvysok = &za[j + 1..];
        if je_ass {
            // {\an8} a pod.: zarovnanie, ostatné značky ASS sa v SRT ignorujú
            for z in znacka.split('\\') {
                if let Some(n) = z.strip_prefix("an").and_then(|n| n.trim().parse::<u8>().ok())
                    && (1..=9).contains(&n)
                {
                    zarovnanie = Some(n);
                }
            }
            continue;
        }
        let male = znacka.to_ascii_lowercase();
        if let Some(meno) = male.strip_prefix('/') {
            let meno = meno.trim();
            if let Some(k) = zasobnik.iter().rposition(|(m, _)| m == meno) {
                zasobnik.truncate(k);
            }
            continue;
        }
        let meno = male.split_ascii_whitespace().next().unwrap_or_default().to_string();
        let mut nf = f;
        match meno.as_str() {
            "b" => nf.tucne = true,
            "i" => nf.kurziva = true,
            "u" => nf.podciarknute = true,
            "s" => nf.preciarknute = true,
            "font" => {
                if let Some(c) = atribut(znacka, "color").and_then(farba_html) {
                    nf.farba = Some(c);
                }
                if let Some(p) = atribut(znacka, "face") {
                    nf.pismo = Some(p.chars().take(64).collect());
                }
            }
            // neznáma značka sa vynechá (ako v bežných prehrávačoch)
            _ => continue,
        }
        if zasobnik.len() < 32 {
            zasobnik.push((meno, nf));
        }
    }
    while riadky.len() > 1 && riadky.last().is_some_and(Vec::is_empty) {
        riadky.pop();
    }
    (riadky, zarovnanie)
}

/// Hodnota atribútu `meno="…"` (aj bez úvodzoviek) v značke.
fn atribut<'a>(znacka: &'a str, meno: &str) -> Option<&'a str> {
    let male = znacka.to_ascii_lowercase();
    let i = male.find(&format!("{meno}="))? + meno.len() + 1;
    let z = &znacka[i..];
    Some(match z.chars().next()? {
        q @ ('"' | '\'') => z[1..].split(q).next()?,
        _ => z.split_ascii_whitespace().next()?,
    })
}

/// Poloha zo zarovnania `{\anN}`.
pub(crate) fn poloha(zarovnanie: Option<u8>) -> Poloha {
    match zarovnanie {
        Some(n) if n != 2 => Poloha::Ass(PolohaAss { zarovnanie: n, ..PolohaAss::default() }),
        _ => Poloha::Predvolena,
    }
}

/// Rozloží súbor SRT.
pub fn rozober(bajty: &[u8]) -> Vysledok<Titulky> {
    let mut s = Titulky::nove(FormatTitulkov::Srt);
    let text = text_suboru(bajty, &mut s.odchylky)?;
    let mut blok: Vec<&str> = Vec::new();
    let mut riadky = text.split('\n').peekable();
    loop {
        let r = riadky.next();
        if let Some(r) = r
            && !r.trim().is_empty()
        {
            blok.push(r);
            continue;
        }
        if !blok.is_empty() {
            spracuj_blok(&mut s, &blok)?;
            blok.clear();
        }
        if r.is_none() {
            break;
        }
    }
    Ok(s.dokonci())
}

fn spracuj_blok(s: &mut Titulky, blok: &[&str]) -> Vysledok<()> {
    let Some(i) = blok.iter().take(3).position(|r| r.contains("-->")) else {
        s.odchylky.push(format!("SRT: blok bez časov preskočený ({:.40})", blok[0]));
        return Ok(());
    };
    let Some((od, po)) = casy(blok[i]) else {
        s.odchylky.push(format!("SRT: neplatné časy „{:.60}“", blok[i]));
        return Ok(());
    };
    let id = (i > 0).then(|| blok[0].trim().chars().take(32).collect::<String>());
    let (riadky, zarovnanie) = text_na_riadky(&blok[i + 1..].join("\n"));
    s.pridaj(Titulok { od_ns: od, do_ns: po, riadky, poloha: poloha(zarovnanie), id })
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn casy_srt() {
        assert_eq!(cas("00:00:01,500"), Some(1_500_000_000));
        assert_eq!(cas("1:02:03.4"), Some(3_723_400_000_000));
        assert_eq!(cas(" 00:00:05,12 "), Some(5_120_000_000));
        assert_eq!(cas("00:00:05"), Some(5_000_000_000));
        for zle in ["00:61:00,000", "00:00:00,1234", "00:00,000", "a:b:c,d", ""] {
            assert_eq!(cas(zle), None, "{zle}");
        }
        assert_eq!(casy("00:00:01,000 --> 00:00:02,000 X1:10 X2:20"), Some((1_000_000_000, 2_000_000_000)));
    }

    #[test]
    fn znacky_srt() {
        let (r, z) = text_na_riadky(
            "{\\an8}<i>Hore</i> <font color=\"#ff0000\" face='Arial'>červená</font>\n<B>tučné<b>",
        );
        assert_eq!(z, Some(8));
        assert_eq!(r.len(), 2);
        assert!(r[0][0].format.kurziva && r[0][0].text == "Hore");
        assert_eq!(r[0][2].format.farba, Some(0xFF0000FF));
        assert_eq!(r[0][2].format.pismo.as_deref(), Some("Arial"));
        assert!(r[1][0].format.tucne, "veľké písmená v značke");
        let (r, _) = text_na_riadky("a < b a {nie značka} <neznáma>c");
        assert_eq!(r[0].iter().map(|u| u.text.as_str()).collect::<String>(), "a < b a {nie značka} c");
    }

    #[test]
    fn subor_srt() {
        let t = "\u{FEFF}1\r\n00:00:01,000 --> 00:00:03,000\r\nPrvý\r\n<i>riadok</i>\r\n\r\n2\r\n00:00:04,000 --> 00:00:05,000\r\n\
                 {\\an8}Hore\r\n \r\n00:00:06,000 --> 00:00:07,000\r\nbez čísla\r\n\r\n4\r\nzlé\r\n\r\n\r\n";
        let s = rozober(t.as_bytes()).unwrap();
        assert_eq!(s.udalosti.len(), 3);
        assert_eq!(s.udalosti[0].text(), "Prvý\nriadok");
        assert_eq!(s.udalosti[0].id.as_deref(), Some("1"));
        assert!(matches!(&s.udalosti[1].poloha, Poloha::Ass(p) if p.zarovnanie == 8));
        assert_eq!(s.udalosti[2].id, None);
        assert_eq!(s.udalosti[2].od_ns, 6_000_000_000);
        assert_eq!(s.odchylky.len(), 1, "{:?}", s.odchylky);
    }
}

//! **Odkazy URI** – rozklad a rozlíšenie relatívneho odkazu voči základnej adrese podľa **RFC 3986** (časť 5.2,
//! prísny rozbor). Zoznamy staníc (M3U) a zoznamy HLS (RFC 8216 §4.1) obsahujú adresy relatívne k adrese
//! samotného zoznamu – tento modul z nich urobí úplné adresy. Bez siete a bez systému (neutrálne, vrstva 2);
//! sťahovanie robí ORCHIDEA OS (rozhranie R7).

/// Päť častí odkazu podľa RFC 3986 príloha B: schéma, autorita, cesta, otázka, úlomok. `None` = časť chýba
/// (oddeľovač nebol), `Some("")` = časť je prázdna.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Odkaz<'a> {
    pub schema: Option<&'a str>,
    pub autorita: Option<&'a str>,
    pub cesta: &'a str,
    pub otazka: Option<&'a str>,
    pub ulomok: Option<&'a str>,
}

/// Schéma podľa RFC 3986 §3.1: písmeno a potom písmená, číslice, „+“, „-“, „.“.
fn je_schema(s: &str) -> bool {
    let mut z = s.chars();
    z.next().is_some_and(|c| c.is_ascii_alphabetic())
        && z.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// Rozloží odkaz na časti (RFC 3986 príloha B; schéma len pri platnej syntaxi §3.1).
pub fn rozloz(odkaz: &str) -> Odkaz<'_> {
    let mut zvysok = odkaz;
    let mut schema = None;
    if let Some(i) = zvysok.find([':', '/', '?', '#'])
        && zvysok.as_bytes()[i] == b':'
        && je_schema(&zvysok[..i])
    {
        schema = Some(&zvysok[..i]);
        zvysok = &zvysok[i + 1..];
    }
    let mut ulomok = None;
    if let Some(i) = zvysok.find('#') {
        ulomok = Some(&zvysok[i + 1..]);
        zvysok = &zvysok[..i];
    }
    let mut otazka = None;
    if let Some(i) = zvysok.find('?') {
        otazka = Some(&zvysok[i + 1..]);
        zvysok = &zvysok[..i];
    }
    let mut autorita = None;
    if let Some(z) = zvysok.strip_prefix("//") {
        let i = z.find('/').unwrap_or(z.len());
        autorita = Some(&z[..i]);
        zvysok = &z[i..];
    }
    Odkaz { schema, autorita, cesta: zvysok, otazka, ulomok }
}

/// Odstráni bodkové úseky „.“ a „..“ z cesty (RFC 3986 §5.2.4, kroky A–E).
pub fn odstran_bodky(cesta: &str) -> String {
    // vstupná vyrovnávacia pamäť je vždy úsek pôvodnej cesty: každé nahradenie predpony za „/“ v krokoch B a C
    // ponechá „/“, ktorá v ceste už je (posledný znak predpony alebo prvý znak „/.“, „/..“)
    let mut vstup = cesta;
    let mut vystup = String::with_capacity(cesta.len());
    while !vstup.is_empty() {
        if let Some(z) = vstup.strip_prefix("../").or_else(|| vstup.strip_prefix("./")) {
            vstup = z; // A
        } else if vstup.starts_with("/./") {
            vstup = &vstup[2..]; // B
        } else if vstup == "/." {
            vstup = &vstup[..1]; // B
        } else if vstup.starts_with("/../") || vstup == "/.." {
            vstup = if vstup == "/.." { &vstup[..1] } else { &vstup[3..] }; // C
            let k = vystup.rfind('/').unwrap_or(0);
            vystup.truncate(k);
        } else if vstup == "." || vstup == ".." {
            vstup = ""; // D
        } else {
            // E – prvý úsek vrátane úvodnej „/“ po ďalšiu „/“
            let od = usize::from(vstup.starts_with('/'));
            let k = vstup[od..].find('/').map_or(vstup.len(), |i| i + od);
            vystup.push_str(&vstup[..k]);
            vstup = &vstup[k..];
        }
    }
    vystup
}

/// Zloženie častí do odkazu (RFC 3986 §5.3).
fn zloz(
    schema: Option<&str>,
    autorita: Option<&str>,
    cesta: &str,
    otazka: Option<&str>,
    ulomok: Option<&str>,
) -> String {
    let mut v = String::new();
    if let Some(s) = schema {
        v.push_str(s);
        v.push(':');
    }
    if let Some(a) = autorita {
        v.push_str("//");
        v.push_str(a);
    }
    v.push_str(cesta);
    if let Some(o) = otazka {
        v.push('?');
        v.push_str(o);
    }
    if let Some(u) = ulomok {
        v.push('#');
        v.push_str(u);
    }
    v
}

/// Rozlíši odkaz `odkaz` voči základnej adrese `zaklad` (RFC 3986 §5.2.2, prísny rozbor; zlúčenie ciest §5.2.3).
/// Úlomok základnej adresy sa nepoužije (§5.1). Biele znaky na okrajoch odkazu sa odstránia (riadky zoznamov).
pub fn rozlis(zaklad: &str, odkaz: &str) -> String {
    let z = rozloz(zaklad.trim());
    let r = rozloz(odkaz.trim());
    if r.schema.is_some() {
        return zloz(r.schema, r.autorita, &odstran_bodky(r.cesta), r.otazka, r.ulomok);
    }
    if r.autorita.is_some() {
        return zloz(z.schema, r.autorita, &odstran_bodky(r.cesta), r.otazka, r.ulomok);
    }
    let (cesta, otazka) = if r.cesta.is_empty() {
        (z.cesta.to_string(), r.otazka.or(z.otazka))
    } else if r.cesta.starts_with('/') {
        (odstran_bodky(r.cesta), r.otazka)
    } else {
        let zlucena = if z.autorita.is_some() && z.cesta.is_empty() {
            format!("/{}", r.cesta)
        } else {
            match z.cesta.rfind('/') {
                Some(i) => format!("{}{}", &z.cesta[..=i], r.cesta),
                None => r.cesta.to_string(),
            }
        };
        (odstran_bodky(&zlucena), r.otazka)
    };
    zloz(z.schema, z.autorita, &cesta, otazka, r.ulomok)
}

/// Zakóduje text do časti odkazu (RFC 3986 §2.1, §2.3): ponechá len nevyhradené znaky `A–Z a–z 0–9 - . _ ~`,
/// ostatné bajty UTF-8 ako `%XX` (veľké písmená, §2.1). Na mená a heslá v adresách Xtream.
pub fn zakoduj(text: &str) -> String {
    let mut v = String::with_capacity(text.len());
    for &b in text.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            v.push(b as char);
        } else {
            v.push_str(&format!("%{b:02X}"));
        }
    }
    v
}

/// **H413:** koľko úsekov cesty za kľúčovým slovom Xtream `useky[0]` nesie prihlasovacie údaje (`None` = nie je to
/// tvar Xtream). `live|movie|series|timeshift|hls/<meno>/<heslo>/…` → 2, `hlsr/<token>/<meno>/<heslo>/…` → 3; za
/// nimi musí byť ešte aspoň jeden úsek (súbor, číslo), aby bežná adresa `…/live/kanal/index.m3u8` ostala čitateľná.
/// Výnimka: `movie|series|live/<meno>/<heslo>` na konci cesty, keď posledný úsek nemá príponu (nie je to súbor) –
/// heslo by inak ostalo viditeľné.
fn tajne_useky_xtream(useky: &[String]) -> Option<usize> {
    let n = match useky.first()?.as_str() {
        "live" | "movie" | "series" | "timeshift" | "hls" => 2,
        "hlsr" => 3,
        _ => return None,
    };
    if useky.len() > n + 1 {
        return Some(n);
    }
    (useky.len() == n + 1 && !useky[n].is_empty() && !useky[n].contains('.')).then_some(n)
}

/// Adresa na zobrazenie a do záznamu bez prihlasovacích údajov: `používateľ:heslo@` v autorite sa nahradí
/// `…@`, hodnoty `username`, `password`, `pass`, `token` v otázke `…` a úseky cesty Xtream
/// `/live|movie|series|timeshift|hls/<meno>/<heslo>/` a `/hlsr/<token>/<meno>/<heslo>/` tiež `…`
/// ([`tajne_useky_xtream`]; zásada: údaje von len so súhlasom vlastníka).
pub fn bez_hesla(adresa: &str) -> String {
    let o = rozloz(adresa);
    let autorita = o.autorita.map(|a| match a.rfind('@') {
        Some(i) => format!("…@{}", &a[i + 1..]),
        None => a.to_string(),
    });
    let otazka = o.otazka.map(|q| {
        q.split('&')
            .map(|p| match p.split_once('=') {
                Some((k, _))
                    if matches!(
                        k.to_ascii_lowercase().as_str(),
                        "username" | "password" | "pass" | "token"
                    ) =>
                {
                    format!("{k}=…")
                }
                _ => p.to_string(),
            })
            .collect::<Vec<_>>()
            .join("&")
    });
    let mut useky: Vec<String> = o.cesta.split('/').map(str::to_string).collect();
    for i in 0..useky.len() {
        if let Some(n) = tajne_useky_xtream(&useky[i..]) {
            for u in &mut useky[i + 1..=i + n] {
                *u = "…".into();
            }
            break;
        }
    }
    zloz(o.schema, autorita.as_deref(), &useky.join("/"), otazka.as_deref(), o.ulomok)
}

#[cfg(test)]
mod skusky {
    use super::*;

    const ZAKLAD: &str = "http://a/b/c/d;p?q";

    /// RFC 3986 §5.4.1 a §5.4.2 – všetky príklady normy (prísny rozbor).
    #[test]
    fn priklady_rfc3986() {
        let priklady = [
            ("g:h", "g:h"),
            ("g", "http://a/b/c/g"),
            ("./g", "http://a/b/c/g"),
            ("g/", "http://a/b/c/g/"),
            ("/g", "http://a/g"),
            ("//g", "http://g"),
            ("?y", "http://a/b/c/d;p?y"),
            ("g?y", "http://a/b/c/g?y"),
            ("#s", "http://a/b/c/d;p?q#s"),
            ("g#s", "http://a/b/c/g#s"),
            ("g?y#s", "http://a/b/c/g?y#s"),
            (";x", "http://a/b/c/;x"),
            ("g;x", "http://a/b/c/g;x"),
            ("g;x?y#s", "http://a/b/c/g;x?y#s"),
            ("", "http://a/b/c/d;p?q"),
            (".", "http://a/b/c/"),
            ("./", "http://a/b/c/"),
            ("..", "http://a/b/"),
            ("../", "http://a/b/"),
            ("../g", "http://a/b/g"),
            ("../..", "http://a/"),
            ("../../", "http://a/"),
            ("../../g", "http://a/g"),
            ("../../../g", "http://a/g"),
            ("../../../../g", "http://a/g"),
            ("/./g", "http://a/g"),
            ("/../g", "http://a/g"),
            ("g.", "http://a/b/c/g."),
            (".g", "http://a/b/c/.g"),
            ("g..", "http://a/b/c/g.."),
            ("..g", "http://a/b/c/..g"),
            ("./../g", "http://a/b/g"),
            ("./g/.", "http://a/b/c/g/"),
            ("g/./h", "http://a/b/c/g/h"),
            ("g/../h", "http://a/b/c/h"),
            ("g;x=1/./y", "http://a/b/c/g;x=1/y"),
            ("g;x=1/../y", "http://a/b/c/y"),
            ("g?y/./x", "http://a/b/c/g?y/./x"),
            ("g?y/../x", "http://a/b/c/g?y/../x"),
            ("g#s/./x", "http://a/b/c/g#s/./x"),
            ("g#s/../x", "http://a/b/c/g#s/../x"),
            ("http:g", "http:g"),
        ];
        for (r, t) in priklady {
            assert_eq!(rozlis(ZAKLAD, r), t, "odkaz {r:?}");
        }
    }

    /// Kroky z RFC 3986 §5.2.4 a krajné prípady.
    #[test]
    fn bodky() {
        assert_eq!(odstran_bodky("/a/b/c/./../../g"), "/a/g");
        assert_eq!(odstran_bodky("mid/content=5/../6"), "mid/6");
        assert_eq!(odstran_bodky(""), "");
        assert_eq!(odstran_bodky("/"), "/");
        assert_eq!(odstran_bodky("/.."), "/");
        assert_eq!(odstran_bodky("a/.."), "/");
        assert_eq!(odstran_bodky("../../x/./y/../z"), "x/z");
    }

    #[test]
    fn zoznamy_hls_a_iptv() {
        let z = "https://cdn.priklad.sk/kanal/index.m3u8?token=abc";
        assert_eq!(rozlis(z, "720p/seg001.ts"), "https://cdn.priklad.sk/kanal/720p/seg001.ts");
        assert_eq!(rozlis(z, "/ine/seg.ts"), "https://cdn.priklad.sk/ine/seg.ts");
        assert_eq!(rozlis(z, "  seg.ts\r"), "https://cdn.priklad.sk/kanal/seg.ts");
        assert_eq!(rozlis("http://h:8080", "a.ts"), "http://h:8080/a.ts");
        assert_eq!(rozlis(z, "http://iny/x.ts"), "http://iny/x.ts");
    }

    #[test]
    fn kodovanie_a_skrytie_hesla() {
        assert_eq!(zakoduj("ján&heslo/1 2~"), "j%C3%A1n%26heslo%2F1%202~");
        assert_eq!(
            bez_hesla("http://u:p@srv:80/live/meno/heslo/12.ts?username=meno&password=heslo&action=x"),
            "http://…@srv:80/live/…/…/12.ts?username=…&password=…&action=x"
        );
        assert_eq!(bez_hesla("http://srv/zoznam.m3u"), "http://srv/zoznam.m3u");
    }

    /// **H413:** všetky tvary adries Xtream – meno, heslo (a token `hlsr`) nikdy neostanú v texte.
    #[test]
    fn h413_tvary_xtream_bez_hesla() {
        let tvary = [
            ("http://srv/live/meno/heslo/12.ts", "http://srv/live/…/…/12.ts"),
            ("http://srv/live/meno/heslo/12.m3u8", "http://srv/live/…/…/12.m3u8"),
            ("http://srv/movie/meno/heslo/42.mkv", "http://srv/movie/…/…/42.mkv"),
            ("http://srv/series/meno/heslo/301.mp4", "http://srv/series/…/…/301.mp4"),
            ("http://srv/hls/meno/heslo/12/index.m3u8", "http://srv/hls/…/…/12/index.m3u8"),
            ("http://srv/hls/meno/heslo/seg_1.ts", "http://srv/hls/…/…/seg_1.ts"),
            ("http://srv/hlsr/token/meno/heslo/12/1/seg.ts", "http://srv/hlsr/…/…/…/12/1/seg.ts"),
            (
                "http://srv/timeshift/meno/heslo/120/2026-12-24:20-00/12.ts",
                "http://srv/timeshift/…/…/120/2026-12-24:20-00/12.ts",
            ),
            ("http://srv:8080/movie/meno/heslo", "http://srv:8080/movie/…/…"),
            ("http://srv/movie/meno/heslo/", "http://srv/movie/…/…/"),
            ("http://srv/x/movie/meno/heslo/1.mp4?a=1", "http://srv/x/movie/…/…/1.mp4?a=1"),
            (
                "http://srv/get.php?username=meno&password=heslo&type=m3u_plus",
                "http://srv/get.php?username=…&password=…&type=m3u_plus",
            ),
            ("http://srv/hls/s.m3u8?token=tajne&x=1", "http://srv/hls/s.m3u8?token=…&x=1"),
            ("http://srv/a.m3u8?Token=tajne", "http://srv/a.m3u8?Token=…"),
        ];
        for (a, ocak) in tvary {
            let b = bez_hesla(a);
            assert_eq!(b, ocak, "adresa {a}");
            for zakazane in ["meno", "heslo", "token/", "tajne"] {
                assert!(!b.contains(zakazane), "„{zakazane}“ v {b}");
            }
        }
        // bežné adresy (nie Xtream) ostanú čitateľné
        for a in [
            "https://cdn.priklad.sk/live/kanal/index.m3u8",
            "https://cdn.priklad.sk/hls/kanal.m3u8",
            "https://cdn.priklad.sk/movie/trailer.mp4",
            "https://cdn.priklad.sk/live/kanal/1.ts",
        ] {
            assert_eq!(bez_hesla(a), a);
        }
    }
}

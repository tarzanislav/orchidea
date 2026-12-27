//! **H452 – menovka zdroja IPTV na obrazovku TV bez adresy servera** (vlastník 25. 12., 02 X96: v okne IPTV vpravo
//! hore bola presná adresa servera – mýli používateľov a je súkromná). Menovku odvodenú z adresy, keď ju používateľ
//! nezadal (`crate::iptv::zdroj_zo_zadania`), ani menovku v tvare adresy hostiteľ obrazovkám IPTV nepošle; prázdnu
//! hlavička vynechá a správa zdrojov a chyba ukážu všeobecné „Server IPTV“.

/// **H452** (vlastník 25. 12., 02 X96: „v okne IPTV vpravo hore je presná adresa servera“ – mýli a je súkromná):
/// menovka zdroja na obrazovku TV. Menovka odvodená z adresy ([`crate::iptv::menovka_z_adresy`], aj staršie zdroje na karte)
/// alebo v tvare adresy (`://`, `/`, meno servera či IP s bodkou alebo dvojbodkou bez medzery) sa na TV nepošle –
/// prázdna: hlavička IPTV meno zdroja vynechá, správa zdrojov a chyba ukážu všeobecné „Server IPTV“.
pub fn menovka_na_tv(d: &lyra_iptv::ZdrojIptv) -> String {
    let m = d.menovka.trim();
    if m.is_empty() || m == crate::iptv::menovka_z_adresy(&d.zdroj) || vyzera_ako_adresa(m) {
        String::new()
    } else {
        m.to_string()
    }
}

/// Text v tvare adresy servera: schéma alebo cesta, alebo jedno slovo z písmen, číslic, `.` `-` `_` `:` `[` `]`
/// s bodkou alebo dvojbodkou (`iptv.example`, `10.0.0.5:8080`, `[::1]`).
fn vyzera_ako_adresa(m: &str) -> bool {
    if m.contains("://") || m.contains('/') || m.contains('@') {
        return true;
    }
    let znaky =
        m.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '[' | ']'));
    znaky && (m.contains(':') || m.trim_matches('.').contains('.'))
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_tv::iptv::ZadanyZdroj;

    /// **H452:** menovka odvodená z adresy alebo v tvare adresy sa na TV nepošle (prázdna); vlastné meno áno.
    #[test]
    fn h452_menovka_na_tv_bez_adresy() {
        let zdroj = |a: &str, n: &str| {
            let (menovka, zdroj) =
                crate::iptv::zdroj_zo_zadania(&ZadanyZdroj::M3u { adresa: a.into(), nazov: n.into() })
                    .unwrap();
            lyra_iptv::ZdrojIptv { id: "z1".into(), menovka, zdroj }
        };
        assert_eq!(menovka_na_tv(&zdroj("http://iptv.test/zoznam.m3u", "")), "");
        assert_eq!(menovka_na_tv(&zdroj("http://tv.test:8080/get.php?username=a&password=b", "")), "");
        assert_eq!(menovka_na_tv(&zdroj("http://iptv.test/z.m3u", "Doma")), "Doma");
        assert_eq!(menovka_na_tv(&zdroj("http://iptv.test/z.m3u", "Obývačka 2")), "Obývačka 2");
        // používateľ napísal adresu (alebo iný server) ako meno – tiež nie
        for m in ["iny.test", "10.0.0.5:8080", "http://x.test", "[::1]", "a@b"] {
            assert_eq!(menovka_na_tv(&zdroj("http://iptv.test/z.m3u", m)), "", "{m}");
        }
        assert!(!vyzera_ako_adresa("TV Doma"));
        assert!(!vyzera_ako_adresa("Doma."));
    }
}

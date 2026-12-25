//! **H424 – LÝRA – Moje médiá: titulky zo súboru vedľa videa.** Video `Film.mkv` dostane v paneli prehrávača aj
//! titulky zo súborov `Film.srt`, `Film.sk.srt`, `Film.cze.vtt` … v tom istom priečinku (SubRip, WebVTT, ASS/SSA,
//! PGS `.sup`). Prvé z nich sú zapnuté hneď (človek si ich k filmu priložil), ostatné a vložené titulky súboru sa
//! volia v paneli prehrávača ako pri filme zo siete.
//!
//! **Znaková sada:** staršie české a slovenské titulky bývajú vo Windows-1250 – súbor, ktorý nie je platné UTF-8
//! (ani UTF-16 so značkou poradia bajtov), sa z Windows-1250 prevedie, inak by namiesto písmen s diakritikou boli
//! otázniky.
//!
//! Súkromie: mená súborov sa nikam nevypisujú; do úlohy prehrávača ide len jazyk a druh titulkov.

use std::path::{Path, PathBuf};

use orchidea_tv::texty::Jazyk;

/// Najväčší súbor titulkov, ktorý sa prehrávaču pošle (textové titulky filmu majú desiatky až stovky KiB).
pub const NAJVIAC_SUBOR: u64 = 6 << 20;
/// Najviac súborov titulkov k jednému videu.
pub const NAJVIAC_SUBOROV: usize = 8;
/// Prípony súborov titulkov, ktoré prehrávač zo súboru číta.
const PRIPONY: [&str; 5] = ["srt", "vtt", "ass", "ssa", "sup"];

/// Súbor titulkov vedľa videa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitulkyVedla {
    /// identifikátor stopy v úlohe prehrávača (`ext_0`, `ext_1` …)
    pub id: String,
    /// jazyk z mena súboru (`sk`, `cs`, `en` …), ak ho meno má
    pub jazyk: Option<String>,
    /// druh titulkov pre panel prehrávača („SRT“)
    pub druh: String,
    pub cesta: PathBuf,
}

/// Jazyk z časti mena súboru medzi menom videa a príponou (`sk`, `cze`, `slovak` …); neznáma časť = `None`.
fn jazyk_z_mena(cast: &str) -> Option<String> {
    cast.split(['.', '_', '-', ' ']).filter(|c| !c.is_empty()).find_map(|c| {
        let c = c.to_ascii_lowercase();
        Some(
            match c.as_str() {
                "sk" | "slk" | "slo" | "svk" | "slovak" | "slovensky" => "sk",
                "cs" | "cz" | "ces" | "cze" | "czech" | "cesky" => "cs",
                "en" | "eng" | "english" => "en",
                "de" | "deu" | "ger" => "de",
                "hu" | "hun" => "hu",
                "pl" | "pol" => "pl",
                _ => return None,
            }
            .to_string(),
        )
    })
}

/// Poradie jazyka titulkov podľa jazyka prostredia: najprv jazyk prostredia, potom druhý z dvojice čeština a
/// slovenčina, angličtina, titulky bez jazyka v mene a ostatné.
fn poradie_jazyka(jazyk: Option<&str>, j: Jazyk) -> u8 {
    let prve: [&str; 3] = match j {
        Jazyk::Sk => ["sk", "cs", "en"],
        Jazyk::Cs => ["cs", "sk", "en"],
        Jazyk::En => ["en", "cs", "sk"],
    };
    match jazyk {
        // titulky s rovnakým menom ako video sú „tie hlavné“ – pred cudzími jazykmi, za jazykom prostredia
        None => 1,
        Some(x) => match prve.iter().position(|p| *p == x) {
            Some(0) => 0,
            Some(i) => 1 + i as u8,
            None => 4,
        },
    }
}

/// Súbory titulkov vedľa videa `video` (v tom istom priečinku, meno začína menom videa bez prípony), zoradené:
/// prvé sú tie, ktoré sa zapnú. Najviac [`NAJVIAC_SUBOROV`]; priveľké a skryté súbory sa vynechajú.
pub fn najdi(video: &Path, j: Jazyk) -> Vec<TitulkyVedla> {
    let (Some(priecinok), Some(zaklad)) = (video.parent(), video.file_stem().and_then(|z| z.to_str())) else {
        return Vec::new();
    };
    let zaklad_male = zaklad.to_lowercase();
    let mut v: Vec<(u8, String, TitulkyVedla)> = Vec::new();
    for e in std::fs::read_dir(priecinok).into_iter().flatten().flatten() {
        let meno_os = e.file_name();
        let Some(meno) = meno_os.to_str() else { continue };
        let Some((pred, pripona)) = meno.rsplit_once('.') else { continue };
        let pripona = pripona.to_ascii_lowercase();
        if meno.starts_with('.') || !PRIPONY.contains(&pripona.as_str()) {
            continue;
        }
        // „Film.srt“ alebo „Film.<niečo>.srt“ (bez ohľadu na veľkosť písmen mena); za medzerou, pomlčkou či
        // podčiarkovníkom len s jazykom („Film - cz.srt“) – „Film 2.srt“ patrí inému videu
        let pred_male = pred.to_lowercase();
        let Some(zvysok) = pred_male.strip_prefix(&zaklad_male) else { continue };
        let jazyk = jazyk_z_mena(zvysok);
        let patri = zvysok.is_empty()
            || zvysok.starts_with('.')
            || (zvysok.starts_with(['_', '-', ' ']) && jazyk.is_some());
        if !patri || !e.metadata().is_ok_and(|m| m.is_file() && m.len() > 0 && m.len() <= NAJVIAC_SUBOR) {
            continue;
        }
        v.push((
            poradie_jazyka(jazyk.as_deref(), j),
            meno.to_lowercase(),
            TitulkyVedla { id: String::new(), jazyk, druh: pripona.to_ascii_uppercase(), cesta: e.path() },
        ));
    }
    v.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    v.truncate(NAJVIAC_SUBOROV);
    v.into_iter()
        .enumerate()
        .map(|(i, (_, _, mut t))| {
            t.id = format!("ext_{i}");
            t
        })
        .collect()
}

/// Stopy titulkov pre úlohu prehrávača: prvá je vybraná (zapnutá od začiatku).
pub fn stopy(titulky: &[TitulkyVedla]) -> Vec<lyra_prud::StopaUlohy> {
    titulky
        .iter()
        .enumerate()
        .map(|(i, t)| lyra_prud::StopaUlohy {
            id: t.id.clone(),
            jazyk: t.jazyk.clone(),
            nazov: Some(t.druh.clone()),
            vybrana: i == 0,
            ..Default::default()
        })
        .collect()
}

/// Windows-1250 (horná polovica, 0x80–0xFF) → Unicode; nepriradené miesta sú U+FFFD.
const WINDOWS_1250: [char; 128] = [
    '€', '\u{fffd}', '‚', '\u{fffd}', '„', '…', '†', '‡', '\u{fffd}', '‰', 'Š', '‹', 'Ś', 'Ť', 'Ž', 'Ź',
    '\u{fffd}', '‘', '’', '“', '”', '•', '–', '—', '\u{fffd}', '™', 'š', '›', 'ś', 'ť', 'ž', 'ź', '\u{a0}',
    'ˇ', '˘', 'Ł', '¤', 'Ą', '¦', '§', '¨', '©', 'Ş', '«', '¬', '\u{ad}', '®', 'Ż', '°', '±', '˛', 'ł', '´',
    'µ', '¶', '·', '¸', 'ą', 'ş', '»', 'Ľ', '˝', 'ľ', 'ż', 'Ŕ', 'Á', 'Â', 'Ă', 'Ä', 'Ĺ', 'Ć', 'Ç', 'Č', 'É',
    'Ę', 'Ë', 'Ě', 'Í', 'Î', 'Ď', 'Đ', 'Ń', 'Ň', 'Ó', 'Ô', 'Ő', 'Ö', '×', 'Ř', 'Ů', 'Ú', 'Ű', 'Ü', 'Ý', 'Ţ',
    'ß', 'ŕ', 'á', 'â', 'ă', 'ä', 'ĺ', 'ć', 'ç', 'č', 'é', 'ę', 'ë', 'ě', 'í', 'î', 'ď', 'đ', 'ń', 'ň', 'ó',
    'ô', 'ő', 'ö', '÷', 'ř', 'ů', 'ú', 'ű', 'ü', 'ý', 'ţ', '˙',
];

/// Bajty súboru titulkov tak, ako ich prehrávač číta (text v UTF-8): platné UTF-8 a obrazové titulky PGS (súbor
/// `.sup` začína „PG“) bez zmeny, UTF-16 so značkou poradia bajtov a Windows-1250 prevedené na UTF-8.
pub fn do_utf8(bajty: Vec<u8>) -> Vec<u8> {
    if bajty.starts_with(b"PG") || std::str::from_utf8(&bajty).is_ok() {
        return bajty;
    }
    let utf16 = |male: bool| -> Vec<u8> {
        let jednotky = bajty[2..]
            .chunks_exact(2)
            .map(|b| if male { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) });
        char::decode_utf16(jednotky).map(|z| z.unwrap_or('\u{fffd}')).collect::<String>().into_bytes()
    };
    match bajty.get(..2) {
        Some([0xFF, 0xFE]) => utf16(true),
        Some([0xFE, 0xFF]) => utf16(false),
        _ => bajty
            .iter()
            .map(|b| if *b < 0x80 { char::from(*b) } else { WINDOWS_1250[usize::from(*b - 0x80)] })
            .collect::<String>()
            .into_bytes(),
    }
}

/// Súbor titulkov pripravený pre prehrávač; nečitateľný, prázdny alebo priveľký = `None`.
pub fn citaj(t: &TitulkyVedla) -> Option<Vec<u8>> {
    let dlzka = std::fs::metadata(&t.cesta).ok()?.len();
    if dlzka == 0 || dlzka > NAJVIAC_SUBOR {
        return None;
    }
    std::fs::read(&t.cesta).ok().map(do_utf8)
}

/// Titulky, ktoré si prehrávač pýta od hostiteľa, z riadku `S3_ZMENA … titulky=<id> titulky_zdroj=server`
/// (vložené titulky číta prehrávač zo súboru videa sám – `titulky_zdroj=subor`).
pub fn ziadane_z_riadku(r: &str) -> Option<&str> {
    let mut casti = r.strip_prefix("S3_ZMENA ")?.split_ascii_whitespace();
    let mut id = None;
    let mut server = false;
    for c in &mut casti {
        if let Some(x) = c.strip_prefix("titulky=") {
            id = Some(x).filter(|x| *x != "-" && !x.is_empty());
        } else if c == "titulky_zdroj=server" {
            server = true;
        }
    }
    id.filter(|_| server)
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lyra-titulky-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn h424_titulky_vedla_videa() {
        let d = docasny("vedla");
        for (meno, obsah) in [
            ("Rodinný film.mkv", &b"video"[..]),
            ("Rodinný film.srt", b"1\n"),
            ("Rodinný film.sk.srt", b"1\n"),
            ("rodinný film.EN.VTT", b"WEBVTT\n"),
            ("Rodinný film.cze.forced.ass", b"[Script Info]\n"),
            ("Rodinný film 2.srt", b"1\n"),
            ("Rodinný film - EN.srt", b"1\n"),
            ("Rodinný filmový večer.srt", b"1\n"),
            ("Rodinný film.txt", b"poznamky"),
            ("Rodinný film.de.srt", b""),
            (".Rodinný film.srt", b"1\n"),
            ("Iný film.srt", b"1\n"),
        ] {
            std::fs::write(d.join(meno), obsah).unwrap();
        }
        let t = najdi(&d.join("Rodinný film.mkv"), Jazyk::Sk);
        let prehlad: Vec<(&str, Option<&str>, &str)> =
            t.iter().map(|x| (x.id.as_str(), x.jazyk.as_deref(), x.druh.as_str())).collect();
        // „Rodinný film 2.srt“ patrí inému videu; „Rodinný film - EN.srt“ má za pomlčkou jazyk – patrí k videu
        assert_eq!(
            prehlad,
            [
                ("ext_0", Some("sk"), "SRT"),
                ("ext_1", None, "SRT"),
                ("ext_2", Some("cs"), "ASS"),
                ("ext_3", Some("en"), "SRT"),
                ("ext_4", Some("en"), "VTT"),
            ]
        );
        // český jazyk prostredia: najprv české
        let t = najdi(&d.join("Rodinný film.mkv"), Jazyk::Cs);
        assert_eq!(t[0].jazyk.as_deref(), Some("cs"));
        // stopy úlohy: prvá vybraná, id prejde riadkom úlohy
        let s = stopy(&t);
        assert!(s[0].vybrana && s[1..].iter().all(|x| !x.vybrana));
        assert!(s.iter().all(|x| x.id.starts_with("ext_") && x.nazov.is_some()));
        // video bez titulkov a priečinok, ktorý nie je
        assert!(najdi(&d.join("Iné video.mp4"), Jazyk::Sk).is_empty());
        assert!(najdi(&d.join("nie je/film.mkv"), Jazyk::Sk).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn h424_titulkov_najviac_a_velkost() {
        let d = docasny("vela");
        std::fs::write(d.join("f.mkv"), b"v").unwrap();
        for i in 0..NAJVIAC_SUBOROV + 4 {
            std::fs::write(d.join(format!("f.{i:02}.srt")), b"1\n").unwrap();
        }
        let velky = std::fs::File::create(d.join("f.velky.srt")).unwrap();
        velky.set_len(NAJVIAC_SUBOR + 1).unwrap();
        let t = najdi(&d.join("f.mkv"), Jazyk::Sk);
        assert_eq!(t.len(), NAJVIAC_SUBOROV);
        assert!(t.iter().all(|x| !x.cesta.to_string_lossy().contains("velky")));
        assert_eq!(citaj(&t[0]).as_deref(), Some(&b"1\n"[..]));
        let nie =
            TitulkyVedla { id: "ext_9".into(), jazyk: None, druh: "SRT".into(), cesta: d.join("nie.srt") };
        assert_eq!(citaj(&nie), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn h424_titulky_do_utf8() {
        // platné UTF-8 (aj so značkou) a PGS bez zmeny
        let utf8 = "1\n00:00:01,000 --> 00:00:02,000\nŽltý kôň\n".as_bytes().to_vec();
        assert_eq!(do_utf8(utf8.clone()), utf8);
        let s_bom = [&[0xEF, 0xBB, 0xBF][..], &utf8].concat();
        assert_eq!(do_utf8(s_bom.clone()), s_bom);
        let pgs = vec![b'P', b'G', 0xFF, 0x00, 0x80];
        assert_eq!(do_utf8(pgs.clone()), pgs);
        // Windows-1250: „Příliš žluťoučký kůň úpěl ďábelské ódy“ a slovenské ľ, ĺ, ŕ, ô, ä
        let cp: Vec<u8> = vec![
            0x50, 0xF8, 0xED, 0x6C, 0x69, 0x9A, 0x20, 0x9E, 0x6C, 0x75, 0x9D, 0x6F, 0x75, 0xE8, 0x6B, 0xFD,
            0x20, 0x6B, 0xF9, 0xF2, 0x20, 0xBE, 0xE5, 0xE0, 0xF4, 0xE4, 0x20, 0xC8, 0x8A, 0x8E, 0x8D, 0xCF,
            0xD2, 0xBC, 0xC5, 0xC0,
        ];
        assert_eq!(String::from_utf8(do_utf8(cp)).unwrap(), "Příliš žluťoučký kůň ľĺŕôä ČŠŽŤĎŇĽĹŔ");
        // UTF-16 so značkou poradia bajtov (malé aj veľké poradie)
        let text = "Čau, svet";
        let mut le = vec![0xFF, 0xFE];
        let mut be = vec![0xFE, 0xFF];
        for u in text.encode_utf16() {
            le.extend_from_slice(&u.to_le_bytes());
            be.extend_from_slice(&u.to_be_bytes());
        }
        assert_eq!(do_utf8(le), text.as_bytes());
        assert_eq!(do_utf8(be), text.as_bytes());
        // každý bajt Windows-1250 dá znak (žiadny pád, nepriradené = U+FFFD)
        let vsetky: Vec<u8> = (0x80..=0xFFu8).collect();
        assert_eq!(String::from_utf8(do_utf8(vsetky)).unwrap().chars().count(), 128);
        assert_eq!(do_utf8(Vec::new()), Vec::<u8>::new());
    }

    #[test]
    fn h424_ziadane_titulky_z_riadku_prehravaca() {
        let r = "S3_ZMENA poloha_ms=20000 zvuk=- titulky=ext_1 titulky_zdroj=server";
        assert_eq!(ziadane_z_riadku(r), Some("ext_1"));
        // vložené číta prehrávač sám; vypnuté titulky a iné riadky nič
        assert_eq!(ziadane_z_riadku("S3_ZMENA poloha_ms=5 zvuk=1 titulky=emb_f_3 titulky_zdroj=subor"), None);
        assert_eq!(ziadane_z_riadku("S3_ZMENA poloha_ms=5 zvuk=1 titulky=-"), None);
        assert_eq!(ziadane_z_riadku("S3_PRIEBEH udalost=stop poloha_ms=5"), None);
        assert_eq!(ziadane_z_riadku(""), None);
    }
}

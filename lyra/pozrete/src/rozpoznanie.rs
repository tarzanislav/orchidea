//! **Rozpoznanie titulu z mena súboru** (čisté, bez siete) – pre obsah mimo servera S3 (karta, USB, sieťové
//! priečinky): názov, rok, sezóna a diel z bežných tvarov mien:
//!
//! - `Názov (2019).mkv`, `Názov.2019.1080p.x265.mkv` – film s rokom (značky vydania za rokom sa zahodia),
//! - `Názov.S01E02.…`, `Názov - 1x02 - Názov dielu.mkv`, `Názov (2019) S01 E02` – diel seriálu,
//! - bodky a podčiarkovníky ako medzery, skupiny v hranatých a zložených zátvorkách sa vynechajú – no
//!   identifikátory v nich (`{tmdb-603}`, `[imdbid-tt0133093]`, `{tvdb-81189}`) sa prevezmú.
//!
//! **Opatrne:** bez roku, dielu ani identifikátora sa nevráti nič (domáce video `Dovolenka.mp4` sa nesmie
//! nahlásiť ako film); viac rôznych dielov (`S01E02E03`), balík sezóny (`S01` bez dielu), číslovanie bez sezóny
//! (`Názov - 01`), mená z fotoaparátu (`VID_…`) → `None`. Rozpoznaný titul sa potom overí v katalógu služby a
//! hlási sa **len pri jednoznačnej zhode**.

use crate::typy::{Ciel, Identifikatory};

/// Výsledok rozpoznania.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rozpoznany {
    /// názov filmu alebo seriálu (bez roku a značiek vydania)
    pub nazov: String,
    pub rok: Option<u16>,
    pub sezona: Option<u32>,
    pub diel: Option<u32>,
    /// identifikátory zo značiek v mene (`{tmdb-…}`, `[imdbid-…]`) – pri filme alebo seriáli
    pub ids: Identifikatory,
}

impl Rozpoznany {
    /// Je to diel seriálu.
    pub fn je_diel(&self) -> bool {
        self.diel.is_some()
    }

    /// Cieľ pre službu, ak meno nieslo identifikátor (inak treba hľadanie v katalógu).
    pub fn ciel(&self) -> Option<Ciel> {
        if self.ids.prazdne() {
            return None;
        }
        Some(match (self.sezona, self.diel) {
            (Some(sezona), Some(cislo)) => Ciel::Diel { serial: self.ids.clone(), sezona, cislo },
            _ => Ciel::Film(self.ids.clone()),
        })
    }
}

/// Prípony video súborov, ktoré sa odstránia.
const PRIPONY: [&str; 18] = [
    "mkv", "mp4", "m4v", "avi", "mov", "wmv", "webm", "ts", "m2ts", "mts", "mpg", "mpeg", "ogv", "flv",
    "vob", "3gp", "divx", "mk3d",
];

/// Značky vydania (malými písmenami) – od prvej z nich ďalej sa meno zahodí.
const ZNACKY: [&str; 100] = [
    // rozlíšenie
    "360p",
    "480p",
    "540p",
    "576p",
    "720p",
    "1080p",
    "1080i",
    "1440p",
    "2160p",
    "4320p",
    "4k",
    "8k",
    "uhd",
    "fhd",
    // zdroj
    "bluray",
    "blu-ray",
    "bdrip",
    "brrip",
    "bdremux",
    "remux",
    "web",
    "webdl",
    "web-dl",
    "webrip",
    "web-rip",
    "hdtv",
    "hdrip",
    "dvdrip",
    "dvd",
    "dvdscr",
    "dvd5",
    "dvd9",
    "hdcam",
    "camrip",
    "tvrip",
    "satrip",
    "pdtv",
    "bd",
    "bdmv",
    // obraz
    "x264",
    "x265",
    "h264",
    "h265",
    "hevc",
    "avc",
    "xvid",
    "divx",
    "av1",
    "vp9",
    "10bit",
    "8bit",
    "hdr",
    "hdr10",
    "hdr10+",
    "dv",
    "dovi",
    "sdr",
    "hlg",
    // zvuk
    "aac",
    "ac3",
    "eac3",
    "dd",
    "dd5",
    "ddp",
    "ddp5",
    "dts",
    "dts-hd",
    "truehd",
    "atmos",
    "flac",
    "mp3",
    "opus",
    "2ch",
    "6ch",
    "8ch",
    // vydanie a jazyk
    "extended",
    "unrated",
    "remastered",
    "proper",
    "repack",
    "internal",
    "limited",
    "uncut",
    "theatrical",
    "imax",
    "multi",
    "dual",
    "dubbed",
    "subbed",
    "subs",
    "dl",
    "german",
    "french",
    "ita",
    "eng",
    "cz",
    "sk",
    "czech",
    "slovak",
    "cd1",
];

/// Mená, ktoré nie sú názvom titulu (fotoaparát, telefón, nahrávanie obrazovky).
const VSEOBECNE: [&str; 16] = [
    "img", "vid", "video", "dsc", "dscn", "mvi", "pxl", "mov", "gopr", "gopro", "movie", "film", "clip",
    "untitled", "rec", "screen",
];

#[derive(Debug, Clone)]
struct Kus {
    text: String,
    /// v okrúhlych zátvorkách – `(2019)`
    v_zatvorke: bool,
}

/// Identifikátory zo značky v zátvorkách (`tmdb-603`, `tmdbid=603`, `imdbid-tt…`, `tvdb-…`).
fn ids_zo_znacky(obsah: &str, ids: &mut Identifikatory) {
    for cast in obsah.split([' ', ',', ';', '|']) {
        let cast = cast.trim().to_ascii_lowercase();
        let Some((k, v)) = cast.split_once(['-', '=', ':']) else { continue };
        let cislo = || v.parse::<u64>().ok().filter(|&n| n > 0);
        match k {
            "tmdb" | "tmdbid" => ids.tmdb = ids.tmdb.or_else(cislo),
            "tvdb" | "tvdbid" => ids.tvdb = ids.tvdb.or_else(cislo),
            "imdb" | "imdbid"
                if v.len() > 2 && v.starts_with("tt") && v[2..].bytes().all(|b| b.is_ascii_digit()) =>
            {
                ids.imdb = ids.imdb.take().or_else(|| Some(v.to_string()));
            }
            _ => {}
        }
    }
}

/// Rozdelí meno na kúsky; skupiny `[…]` a `{…}` vynechá (identifikátory z nich prevezme).
fn kusy(meno: &str, ids: &mut Identifikatory) -> Vec<Kus> {
    let mut v = Vec::new();
    let mut akt = String::new();
    let mut v_zatvorke = false;
    let znaky: Vec<char> = meno.chars().collect();
    let mut i = 0;
    let uzavri = |akt: &mut String, v: &mut Vec<Kus>, v_zatvorke: bool| {
        let t = akt.trim_matches('-').to_string();
        if !t.is_empty() {
            v.push(Kus { text: t, v_zatvorke });
        }
        akt.clear();
    };
    while i < znaky.len() {
        let z = znaky[i];
        match z {
            '[' | '{' => {
                let koniec = if z == '[' { ']' } else { '}' };
                match znaky[i + 1..].iter().position(|&c| c == koniec) {
                    Some(n) => {
                        uzavri(&mut akt, &mut v, v_zatvorke);
                        let obsah: String = znaky[i + 1..i + 1 + n].iter().collect();
                        ids_zo_znacky(&obsah, ids);
                        i += n + 2;
                        continue;
                    }
                    None => uzavri(&mut akt, &mut v, v_zatvorke),
                }
            }
            '(' => {
                uzavri(&mut akt, &mut v, v_zatvorke);
                v_zatvorke = true;
            }
            ')' => {
                uzavri(&mut akt, &mut v, v_zatvorke);
                v_zatvorke = false;
            }
            ' ' | '.' | '_' | ',' | ';' | '\t' => uzavri(&mut akt, &mut v, v_zatvorke),
            _ => akt.push(z),
        }
        i += 1;
    }
    uzavri(&mut akt, &mut v, v_zatvorke);
    v
}

fn je_rok(t: &str) -> Option<u16> {
    (t.len() == 4 && t.bytes().all(|b| b.is_ascii_digit()))
        .then(|| t.parse::<u16>().ok())?
        .filter(|r| (1900..=2099).contains(r))
}

fn je_znacka(t: &str) -> bool {
    let m = t.to_lowercase();
    if ZNACKY.contains(&m.as_str()) {
        return true;
    }
    // `1080p` a pod. aj neznáme rozlíšenie; prvá časť so spojovníkom (`WEB-DL`, `x265-SKUPINA`)
    let rozlisenie = |s: &str| {
        s.len() >= 4
            && (s.ends_with('p') || s.ends_with('i'))
            && s[..s.len() - 1].bytes().all(|b| b.is_ascii_digit())
    };
    rozlisenie(&m) || m.split_once('-').is_some_and(|(a, _)| ZNACKY.contains(&a) || rozlisenie(a))
}

/// Číslice na začiatku: (číslo, zvyšok).
fn cisla(t: &str, najviac: usize) -> Option<(u32, &str)> {
    let n = t.bytes().take_while(u8::is_ascii_digit).count();
    (1..=najviac).contains(&n).then(|| Some((t[..n].parse().ok()?, &t[n..])))?
}

/// Označenie dielu v kúsku.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Oznacenie {
    Diel(u32, u32),
    /// len sezóna (`S01`) – samostatne balík sezóny, s ďalším kúskom `E02` diel
    Sezona(u32),
    /// len diel (`E02`) – po `S01`
    LenDiel(u32),
    /// viac dielov naraz (`S01E02E03`, `S01E02-E03`) – nejednoznačné
    Viac,
}

fn oznacenie(t: &str) -> Option<Oznacenie> {
    let m = t.to_ascii_lowercase();
    if let Some(z) = m.strip_prefix('s') {
        let (s, z) = cisla(z, 2)?;
        if z.is_empty() {
            return Some(Oznacenie::Sezona(s));
        }
        let (e, z) = cisla(z.strip_prefix('e')?, 3)?;
        return match z {
            "" => Some(Oznacenie::Diel(s, e)),
            z if z.trim_start_matches('-').starts_with('e') => Some(Oznacenie::Viac),
            _ => None,
        };
    }
    if let Some(z) = m.strip_prefix('e')
        && let Some((e, "")) = cisla(z, 3)
    {
        return Some(Oznacenie::LenDiel(e));
    }
    // 1x02
    let (s, z) = cisla(&m, 2)?;
    let z = z.strip_prefix('x')?;
    let n = z.bytes().take_while(u8::is_ascii_digit).count();
    let (e, zvysok) = cisla(z, 3).filter(|_| n >= 2)?;
    match zvysok {
        "" => Some(Oznacenie::Diel(s, e)),
        z if z.starts_with('-') => Some(Oznacenie::Viac),
        _ => None,
    }
}

/// Názov z kúskov: skratky z jednotlivých písmen (`S.H.I.E.L.D`) sa spoja bodkami.
fn nazov(kusy: &[Kus]) -> String {
    let jedno_pismeno = |k: &Kus| k.text.chars().count() == 1 && k.text.chars().all(char::is_alphabetic);
    let mut casti: Vec<String> = Vec::new();
    let mut i = 0;
    while i < kusy.len() {
        let n = kusy[i..].iter().take_while(|k| jedno_pismeno(k)).count();
        if n >= 2 {
            casti.push(kusy[i..i + n].iter().map(|k| format!("{}.", k.text)).collect());
            i += n;
        } else {
            casti.push(kusy[i].text.clone());
            i += 1;
        }
    }
    casti.join(" ")
}

/// Rozpozná titul z mena súboru (aj s cestou); nejednoznačné alebo bez roku, dielu a identifikátora → `None`.
pub fn rozpoznaj(cesta: &str) -> Option<Rozpoznany> {
    let meno = cesta.rsplit(['/', '\\']).next().unwrap_or(cesta);
    let meno = match meno.rsplit_once('.') {
        Some((zaklad, pripona)) if PRIPONY.contains(&pripona.to_ascii_lowercase().as_str()) => zaklad,
        _ => meno,
    };
    let mut ids = Identifikatory::default();
    let kusy = kusy(meno, &mut ids);
    if kusy.is_empty() {
        return None;
    }
    // označenie dielu: S01E02, S01 E02, 1x02 – rôzne alebo viacnásobné → nejednoznačné
    let mut dielov: Vec<(usize, u32, u32)> = Vec::new();
    let mut balik = None;
    let mut i = 0;
    while i < kusy.len() {
        match oznacenie(&kusy[i].text) {
            Some(Oznacenie::Diel(s, e)) => dielov.push((i, s, e)),
            Some(Oznacenie::Viac) => return None,
            Some(Oznacenie::Sezona(s)) => match kusy.get(i + 1).and_then(|k| oznacenie(&k.text)) {
                Some(Oznacenie::LenDiel(e)) => {
                    dielov.push((i, s, e));
                    i += 1;
                }
                _ => balik = balik.or(Some(i)),
            },
            _ => {}
        }
        i += 1;
    }
    if dielov.iter().any(|&(_, s, e)| (s, e) != (dielov[0].1, dielov[0].2)) {
        return None;
    }
    if balik.is_some() && dielov.is_empty() {
        return None;
    }
    let prvy_diel = dielov.first().map(|d| d.0);
    // koniec názvu: prvá značka vydania alebo označenie dielu
    let znacka = kusy.iter().position(|k| je_znacka(&k.text)).unwrap_or(kusy.len());
    let hranica = prvy_diel.map_or(znacka, |d| d.min(znacka));
    // rok: posledný v zátvorke pred hranicou, inak posledný rok pred hranicou (nie prvý kúsok – to je názov)
    let roky: Vec<(usize, u16, bool)> = kusy[..hranica]
        .iter()
        .enumerate()
        .skip(1)
        .filter_map(|(i, k)| je_rok(&k.text).map(|r| (i, r, k.v_zatvorke)))
        .collect();
    let rok = roky.iter().rev().find(|r| r.2).or(roky.last()).copied();
    let koniec_nazvu = rok.map_or(hranica, |r| r.0);
    let nazov = nazov(&kusy[..koniec_nazvu]);
    if !nazov.chars().any(char::is_alphanumeric) {
        return None;
    }
    let prvy = kusy[0].text.to_lowercase();
    if VSEOBECNE.contains(&prvy.as_str()) && koniec_nazvu == 1 {
        return None;
    }
    let (sezona, diel) = dielov.first().map_or((None, None), |d| (Some(d.1), Some(d.2)));
    if rok.is_none() && diel.is_none() && ids.prazdne() {
        return None;
    }
    Some(Rozpoznany { nazov, rok: rok.map(|r| r.1), sezona, diel, ids })
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn r(nazov: &str, rok: Option<u16>, sd: Option<(u32, u32)>) -> Option<Rozpoznany> {
        Some(Rozpoznany {
            nazov: nazov.into(),
            rok,
            sezona: sd.map(|x| x.0),
            diel: sd.map(|x| x.1),
            ids: Identifikatory::default(),
        })
    }

    #[test]
    fn filmy() {
        let pripady = [
            ("Tichy Pramen (2019).mkv", r("Tichy Pramen", Some(2019), None)),
            ("Tichy.Pramen.2019.1080p.x265.mkv", r("Tichy Pramen", Some(2019), None)),
            ("Tichy_Pramen_2019_720p_WEB-DL.mp4", r("Tichy Pramen", Some(2019), None)),
            ("/mnt/usb/Filmy/Zlaty Most (1987) [1080p].avi", r("Zlaty Most", Some(1987), None)),
            ("C:\\Videa\\Lesna.Cesta.2003.DVDRip.XviD-SKUPINA.avi", r("Lesna Cesta", Some(2003), None)),
            ("Cesta 2049 (2017).mkv", r("Cesta 2049", Some(2017), None)),
            ("Cesta.2049.2017.2160p.HDR.mkv", r("Cesta 2049", Some(2017), None)),
            ("1999.Navrat.1968.1080p.mkv", r("1999 Navrat", Some(1968), None)),
            ("Mesto Hviezd 2021 EXTENDED 1080p.mkv", r("Mesto Hviezd", Some(2021), None)),
            ("Pelisky.Navrat.1999.CZ.DVDRip.mkv", r("Pelisky Navrat", Some(1999), None)),
            ("Modrá Hora (2005).m4v", r("Modrá Hora", Some(2005), None)),
            ("Velka.Rieka.2015.Neznama.Znacka.mkv", r("Velka Rieka", Some(2015), None)),
            ("Spider-Pes.2002.mkv", r("Spider-Pes", Some(2002), None)),
            ("[SKUPINA] Hlboke More (2010) [BDRip 1080p].mkv", r("Hlboke More", Some(2010), None)),
            ("Agenti.Z.O.R.A.2012.720p.mkv", r("Agenti Z.O.R.A.", Some(2012), None)),
            ("Ranne Svetlo 2008", r("Ranne Svetlo", Some(2008), None)),
        ];
        for (meno, ocakavane) in pripady {
            assert_eq!(rozpoznaj(meno), ocakavane, "{meno}");
        }
    }

    #[test]
    fn diely() {
        let pripady = [
            ("Tiche.Udolie.S01E02.1080p.WEB.x264.mkv", r("Tiche Udolie", None, Some((1, 2)))),
            ("Tiche Udolie - 1x02 - Navrat domov.mkv", r("Tiche Udolie", None, Some((1, 2)))),
            ("tiche_udolie_s02e10_720p.mp4", r("tiche udolie", None, Some((2, 10)))),
            ("Tiche Udolie (2011) - S03E05 - Zima.mkv", r("Tiche Udolie", Some(2011), Some((3, 5)))),
            ("Tiche.Udolie.2011.S03E05.mkv", r("Tiche Udolie", Some(2011), Some((3, 5)))),
            ("Tiche Udolie S01 E02.mkv", r("Tiche Udolie", None, Some((1, 2)))),
            ("Tiche.Udolie.s1e2.avi", r("Tiche Udolie", None, Some((1, 2)))),
            ("Tiche Udolie 12x105.ts", r("Tiche Udolie", None, Some((12, 105)))),
            ("Tiche.Udolie.S00E01.Specialny.mkv", r("Tiche Udolie", None, Some((0, 1)))),
            ("Tiche.Udolie.S01E02.S01E02.mkv", r("Tiche Udolie", None, Some((1, 2)))),
            ("Seriál/Sezóna 1/Tiché Údolie S01E03.mkv", r("Tiché Údolie", None, Some((1, 3)))),
        ];
        for (meno, ocakavane) in pripady {
            assert_eq!(rozpoznaj(meno), ocakavane, "{meno}");
        }
    }

    #[test]
    fn opatrne_nic() {
        for meno in [
            "Dovolenka.mp4",
            "Tichy Pramen.mkv",
            "2012.mkv",
            "S01E02.mkv",
            "Tiche.Udolie.S01E02E03.mkv",
            "Tiche.Udolie.S01E02-E03.mkv",
            "Tiche.Udolie.1x02-1x03.mkv",
            "Tiche.Udolie.S01E02.S01E05.mkv",
            "Tiche.Udolie.S01.1080p.mkv",
            "[Skupina] Kreslene Dobrodruzstvo - 01 [1080p].mkv",
            "VID_20190101_123456.mp4",
            "IMG_2019.mp4",
            "video 2019.mp4",
            "1920x1080.mkv",
            "Ukazka.1080p.mkv",
            "...mkv",
            "",
            "(2019).mkv",
        ] {
            assert_eq!(rozpoznaj(meno), None, "{meno}");
        }
    }

    #[test]
    fn identifikatory_v_mene() {
        let r = rozpoznaj("Tichy Pramen (2019) {tmdb-603}.mkv").unwrap();
        assert_eq!((r.nazov.as_str(), r.rok, r.ids.tmdb), ("Tichy Pramen", Some(2019), Some(603)));
        assert_eq!(r.ciel(), Some(Ciel::Film(Identifikatory::tmdb(603))));
        let r = rozpoznaj("Tichy Pramen [imdbid-tt0133093].mkv").unwrap();
        assert_eq!(
            (r.rok, r.ids.imdb.as_deref()),
            (None, Some("tt0133093")),
            "identifikátor stačí aj bez roku"
        );
        let r = rozpoznaj("Tiche Udolie {tvdb-81189} S01E02.mkv").unwrap();
        assert_eq!(r.ciel(), Some(Ciel::Diel { serial: Identifikatory::tvdb(81189), sezona: 1, cislo: 2 }));
        assert_eq!(rozpoznaj("Tichy Pramen (2019).mkv").unwrap().ciel(), None, "bez id treba hľadanie");
        assert_eq!(rozpoznaj("Tichy Pramen {tmdb-x}.mkv"), None, "neplatné id sa neprevezme");
    }
}

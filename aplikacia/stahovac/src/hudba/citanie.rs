//! **Čítanie jedného súboru:** značky, trvanie a formát cez `orchidea-media`, čo chýba, z mena súboru a priečinkov.
//! Zvuk sa nedekóduje. Poškodený, prázdny alebo obrovský súbor dá `None`, čítanie knižnice ide ďalej. Do súboru sa
//! nikdy nezapisuje.

use super::index::Udaje;
use super::text::{je_1250, prevod_1250, rovnako};
use orchidea_media::znacky::Znacky;
use orchidea_media::{DruhStopy, Kodek, Kontajner, Limity, SuborovyZdroj};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

/// Väčší súbor nie je skladba.
pub const NAJVIAC_SUBOR: u64 = 4 << 30;
/// Dlhší text sa skráti (značky niekedy nesú celý text piesne).
const NAJVIAC_ZNAKOV: usize = 300;

/// Prípony súborov, ktoré môžu byť hudba. Vorbis, WAV a AIFF `orchidea-media` zatiaľ nečíta: v knižnici sú medzi
/// preskočenými a po zvýšení [`super::index::VERZIA_FORMATOV`] sa skúsia znova.
const PRIPONY: [&str; 14] =
    ["mp3", "flac", "m4a", "m4b", "aac", "opus", "ogg", "oga", "mka", "mp2", "ac3", "wav", "aif", "aiff"];

pub fn je_hudba(meno: &str) -> bool {
    let pripona = meno.rsplit_once('.').map(|p| p.1.to_ascii_lowercase());
    pripona.is_some_and(|p| PRIPONY.contains(&p.as_str()))
}

/// Prehrá to náš prehrávač? Skladba, ktorá by nehrala, v knižnici byť nemá.
fn vieme(k: &Kodek) -> bool {
    use Kodek::{Aac, AacLatm, Ac3, Eac3, Flac, MpegAudio, Opus, Pcm, Vorbis};
    matches!(k, Flac | Opus | MpegAudio { .. } | Aac | AacLatm | Ac3 | Eac3 | Pcm(_) | Vorbis)
}

/// Súbor otvorený len na čítanie; `None` = nie je to súbor, ktorý vieme čítať.
pub fn otvor(c: &Path) -> Option<Box<dyn Kontajner>> {
    let limity = Limity { index: 32 << 20, ..Limity::default() };
    let zdroj = SuborovyZdroj::otvor(c).ok()?;
    // čítačky na poškodených údajoch vracajú chybu; keby predsa spadli, nesmie to zastaviť celú knižnicu
    catch_unwind(AssertUnwindSafe(|| orchidea_media::otvor(zdroj, limity).ok())).ok()?
}

pub fn precitaj(koren: &Path, cesta: &str, velkost: u64) -> Option<Udaje> {
    if velkost == 0 || velkost > NAJVIAC_SUBOR {
        return None;
    }
    let k = otvor(&koren.join(cesta))?;
    let stopy = k.stopy();
    if stopy.iter().any(|s| s.druh == DruhStopy::Video) && !cesta.to_ascii_lowercase().ends_with(".m4b") {
        // mka a m4a s obrazom je film; obal v m4a je značka, nie stopa
        return None;
    }
    let zvuk = stopy.iter().find(|s| s.druh == DruhStopy::Zvuk).filter(|s| vieme(&s.kodek))?;
    let prazdne = Znacky::nove();
    let znacky = k.znacky().unwrap_or(&prazdne);
    let trvanie_ms = k.trvanie_ns().and_then(|n| u32::try_from(n / 1_000_000).ok()).unwrap_or(0);
    let mut u = zo_znaciek(znacky);
    u.trvanie_ms = trvanie_ms;
    u.obal = znacky.obal().is_some();
    let obrazky: u64 = znacky.obaly().iter().map(|o| o.data.len() as u64).sum();
    let tok = match u64::from(trvanie_ms) {
        0..=1000 => 0,
        ms => velkost.saturating_sub(obrazky) * 8 / ms,
    };
    u.kvalita = kvalita(&zvuk.kodek, zvuk.zvuk.as_ref().map(|z| (z.frekvencia, z.bitov)), tok);
    dopln_z_mena(&mut u, cesta);
    Some(u)
}

/// „FLAC 24/96“ pri bezstratovom, inak formát a dátový tok v kb/s. Bežné toky sa zaokrúhlia, lebo do veľkosti
/// súboru sa rátajú aj značky.
fn kvalita(k: &Kodek, zvuk: Option<(u32, Option<u8>)>, tok: u64) -> String {
    let meno = match k {
        Kodek::AacLatm => "AAC".into(),
        Kodek::Pcm(_) => "WAV".into(),
        k => k.meno(),
    };
    if let (Kodek::Flac | Kodek::Pcm(_), Some((frekvencia, bitov))) = (k, zvuk) {
        let khz = if frekvencia % 1000 == 0 || frekvencia == 44_100 {
            (frekvencia / 1000).to_string()
        } else {
            format!("{:.1}", f64::from(frekvencia) / 1000.0)
        };
        return bitov.map_or(format!("{meno} {khz} kHz"), |b| format!("{meno} {b}/{khz}"));
    }
    const BEZNE: [u64; 14] = [32, 48, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448];
    let bezny = BEZNE.iter().find(|b| tok.abs_diff(**b) * 100 <= **b * 4);
    match bezny.copied().unwrap_or(tok) {
        0 => meno,
        t => format!("{meno} {t}"),
    }
}

fn skrat(t: &str) -> String {
    let t: String = t.chars().filter(|c| !c.is_control() || *c == '\t').take(NAJVIAC_ZNAKOV).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Zástupný text programov, ktoré značku nevedeli vyplniť.
fn zastupny(t: &str) -> bool {
    let zastupne = [
        "unknown",
        "unknown artist",
        "unknown album",
        "unknown title",
        "neznamy interpret",
        "neznamy album",
        "neznamy umelec",
        "<unknown>",
        "[unknown]",
        "no artist",
        "no title",
        "untitled album",
    ];
    zastupne.contains(&rovnako(t).as_str())
}

fn rok(t: &str) -> u16 {
    let cislice: Vec<char> = t.chars().skip_while(|c| !c.is_ascii_digit()).take(4).collect();
    let r = cislice.iter().collect::<String>().parse().unwrap_or(0);
    if (1000..=2999).contains(&r) { r } else { 0 }
}

/// Číslo pred lomkou („3/12“, „03“); staré vinylové „A2“ sa berie ako 2. skladba prvej strany.
fn poradie(t: &str) -> u16 {
    let t = t.split('/').next().unwrap_or_default().trim();
    t.trim_start_matches(|c: char| !c.is_ascii_digit())
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .and_then(|c| c.parse().ok())
        .unwrap_or(0)
}

fn zo_znaciek(z: &Znacky) -> Udaje {
    const TEXTY: [&str; 5] = ["TITLE", "ARTIST", "ALBUM", "ALBUMARTIST", "GENRE"];
    // znaková sada sa posudzuje z celého súboru: v jednom názve často nie je dosť písmen
    let surove: Vec<&str> = TEXTY.iter().flat_map(|k| z.hodnoty(k)).collect();
    let stare = je_1250(&surove);
    let hodnota = |k: &str| {
        let oprav = |t: &str| if stare { prevod_1250(t) } else { t.to_string() };
        let v = z.hodnoty(k).map(|t| skrat(&oprav(t)));
        v.filter(|t| !t.is_empty() && !zastupny(t)).collect::<Vec<_>>()
    };
    let prva = |k: &str| hodnota(k).into_iter().next().unwrap_or_default();
    // viac interpretov v samostatných hodnotách patrí k jednej skladbe
    let spolu = |k: &str| {
        let mut v = hodnota(k);
        v.dedup();
        v.join(", ")
    };
    let stotiny =
        |x: Option<f32>, krat: f32| x.filter(|x| x.abs() < 100.0).map(|x| (x * krat).round() as i32);
    let g = z.replaygain().unwrap_or_default();
    Udaje {
        nazov: prva("TITLE"),
        interpret: spolu("ARTIST"),
        album: prva("ALBUM"),
        interpret_albumu: spolu("ALBUMARTIST"),
        zanre: upravene_zanre(&hodnota("GENRE").join(";")),
        rok: rok(&prva("DATE")),
        disk: poradie(&prva("DISCNUMBER")),
        cislo: poradie(&prva("TRACKNUMBER")),
        vyberovka: prva("COMPILATION") == "1",
        zosilnenie: [
            stotiny(g.stopa_db, 100.0),
            stotiny(g.album_db, 100.0),
            stotiny(g.stopa_vrchol, 1000.0),
            stotiny(g.album_vrchol, 1000.0),
        ],
        ..Udaje::default()
    }
}

/// Žánre oddelené `;`, bez opakovania a bez „Other“, ktoré o hudbe nič nehovorí.
fn upravene_zanre(t: &str) -> String {
    let mut v: Vec<&str> = Vec::new();
    for z in t.split([';', ',', '\u{0}']).map(str::trim).filter(|z| !z.is_empty()) {
        let podoba = rovnako(z);
        let nic =
            ["other", "unknown", "misc", "genre", "none", "iny", "ine", "ostatne"].contains(&podoba.as_str());
        if !nic && !podoba.bytes().all(|b| b.is_ascii_digit()) && !v.iter().any(|x| rovnako(x) == podoba) {
            v.push(z);
        }
    }
    v.truncate(5);
    v.join(";")
}

/// Meno súboru bez prípony, rozdelené na číslo skladby a zvyšok: „03 - Dve okná“, „1-03. Dve okná“, „Dve okná“.
fn z_mena(meno: &str) -> (u16, u16, &str) {
    let m = meno.rsplit_once('.').map_or(meno, |p| p.0).trim();
    let cislica = |t: &str| t.bytes().take_while(u8::is_ascii_digit).count();
    let n = cislica(m);
    if !(1..=3).contains(&n) {
        return (0, 0, m);
    }
    let (prve, zvysok) = m.split_at(n);
    let (mut disk, mut cislo, mut zvysok) = (0, prve.parse().unwrap_or(0), zvysok);
    // „99 balónov“: číslo bez oddeľovača a bez nuly na začiatku patrí k názvu
    let mut oddelene = prve.starts_with('0') || zvysok.trim_start().starts_with(['.', '-', '_', ')', '–']);
    if let Some(z) = zvysok.strip_prefix('-')
        && let k @ 1..=2 = cislica(z)
        && n == 1
    {
        (disk, cislo, zvysok, oddelene) = (cislo, z[..k].parse().unwrap_or(0), &z[k..], true);
    }
    let nazov = zvysok.trim_start_matches([' ', '.', '-', '_', ')', '–']);
    if nazov.is_empty() || !oddelene { (0, 0, m) } else { (disk, cislo, nazov) }
}

/// Doplní, čo v značkách nie je: názov, číslo a interpreta z mena súboru („01 - Interpret - Názov“). Album bez
/// značky sa skladá podľa priečinka až v knižnici ([`super::albumy`]).
fn dopln_z_mena(u: &mut Udaje, cesta: &str) {
    if !u.nazov.is_empty() {
        return;
    }
    let meno = cesta.rsplit('/').next().unwrap_or(cesta);
    let (disk, cislo, nazov) = z_mena(meno);
    let nazov = nazov.replace('_', " ");
    if u.cislo == 0 {
        (u.disk, u.cislo) = (disk, cislo);
    }
    u.nazov = skrat(&nazov);
    if u.interpret.is_empty()
        && let Some((kto, co)) = nazov.split_once(" - ")
        && !kto.trim().is_empty()
        && !co.trim().is_empty()
    {
        (u.interpret, u.nazov) = (skrat(kto), skrat(co));
    }
    if u.nazov.is_empty() {
        u.nazov = skrat(meno);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn znacky(v: &[(&str, &str)]) -> Znacky {
        let mut z = Znacky::nove();
        v.iter().for_each(|(k, h)| z.pridaj(k, h));
        z
    }

    #[test]
    fn zo_znaciek_suboru() {
        let u = zo_znaciek(&znacky(&[
            ("TITLE", " Dve  okná "),
            ("ARTIST", "Trio Lampáš"),
            ("ARTIST", "Hana Brezová"),
            ("ALBUM", "Unknown Album"),
            ("DATE", "2023-05-01"),
            ("TRACKNUMBER", "03/12"),
            ("DISCNUMBER", "2/2"),
            ("GENRE", "Jazz; jazz, Blues"),
            ("GENRE", "Other"),
            ("REPLAYGAIN_TRACK_GAIN", "-6.20 dB"),
            ("REPLAYGAIN_TRACK_PEAK", "0.988"),
        ]));
        assert_eq!((u.nazov.as_str(), u.interpret.as_str()), ("Dve okná", "Trio Lampáš, Hana Brezová"));
        assert_eq!((u.album.as_str(), u.zanre.as_str()), ("", "Jazz;Blues"));
        assert_eq!((u.rok, u.cislo, u.disk), (2023, 3, 2));
        assert_eq!(u.zosilnenie, [Some(-620), None, Some(988), None]);
        assert_eq!([rok("0000"), rok("©1999"), rok("rok")], [0, 1999, 0]);
        assert_eq!([poradie("A2"), poradie("7"), poradie("")], [2, 7, 0]);
        let dlhy = "a".repeat(5000);
        assert_eq!(zo_znaciek(&znacky(&[("TITLE", &dlhy)])).nazov.len(), NAJVIAC_ZNAKOV);
    }

    #[test]
    fn meno_suboru_bez_znaciek() {
        let u = |cesta: &str| {
            let mut u = Udaje::default();
            dopln_z_mena(&mut u, cesta);
            (u.disk, u.cislo, u.interpret, u.nazov)
        };
        let v = |d, c, i: &str, n: &str| (d, c, i.to_string(), n.to_string());
        assert_eq!(u("Album/03 - Dve okná.mp3"), v(0, 3, "", "Dve okná"));
        assert_eq!(u("1-07 Hmla.flac"), v(1, 7, "", "Hmla"), "disk a číslo");
        assert_eq!(u("05. Trio Lampáš - Hmla.mp3"), v(0, 5, "Trio Lampáš", "Hmla"));
        assert_eq!(u("99 balónov.mp3"), v(0, 0, "", "99 balónov"));
        assert_eq!(u("Nocna_zmena.mp3"), v(0, 0, "", "Nocna zmena"));
        assert_eq!(u("07.mp3"), v(0, 0, "", "07"));
        assert!(je_hudba("a.FLAC") && je_hudba("b.ogg") && !je_hudba("cover.jpg") && !je_hudba("mp3"));
    }

    #[test]
    fn kvalita_pre_cloveka() {
        let bez = |f, b| kvalita(&Kodek::Flac, Some((f, b)), 900);
        assert_eq!([bez(44_100, Some(16)), bez(96_000, Some(24))], ["FLAC 16/44", "FLAC 24/96"]);
        assert_eq!(bez(88_200, Some(24)), "FLAC 24/88.2");
        let mp3 = |t| kvalita(&Kodek::MpegAudio { vrstva: 3 }, Some((44_100, None)), t);
        assert_eq!([mp3(326), mp3(245), mp3(0)], ["MP3 320", "MP3 245", "MP3"]);
    }
}

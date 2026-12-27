//! **H464 – rozbor začiatku odpovede archívu IPTV** (prvých ≈ 256 KB): MPEG-TS (vlastná čítačka
//! [`orchidea_media::ts::Ts`] – PAT, PMT, deskriptory jazyka ISO 639), HLS ([`orchidea_media::hls`] – varianty,
//! vydania `EXT-X-MEDIA`), Matroska a MP4 ([`orchidea_media::otvor`]). Výsledok je len štruktúra: druh stopy,
//! kodek, kód jazyka, rozlíšenie, toky – nikdy adresa, meno vydania ani názov.
//!
//! Časy: dni od 1. 1. 1970 podľa gregoriánskeho kalendára (vlastný prepočet občianskeho dátumu – deň v cykle
//! 400 rokov = 146 097 dní) a tvar času archívu Xtream `RRRR-MM-DD:HH-MM`.

use orchidea_media::hls::{self, DruhVydania, Hls};
use orchidea_media::ts::Ts;
use orchidea_media::{DruhStopy, FormatKontajnera, Kodek, Kontajner, Limity, PametovyZdroj, Stopa};

/// Druh obsahu odpovede podľa prvých bajtov.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Obsah {
    Ts,
    Hls,
    Mkv,
    Mp4,
    Html,
    Json,
    Ine,
    Prazdne,
}

impl Obsah {
    pub fn slovo(self) -> &'static str {
        match self {
            Obsah::Ts => "ts",
            Obsah::Hls => "hls",
            Obsah::Mkv => "mkv",
            Obsah::Mp4 => "mp4",
            Obsah::Html => "html",
            Obsah::Json => "json",
            Obsah::Ine => "ine",
            Obsah::Prazdne => "prazdne",
        }
    }
}

/// Poloha prvého paketu MPEG-TS (188 B): synchronizačný bajt 0x47 trikrát za sebou v odstupe 188 B.
pub fn zarovnanie_ts(b: &[u8]) -> Option<usize> {
    (0..b.len().min(4096)).find(|&i| (0..3).all(|k| b.get(i + k * 188) == Some(&0x47)))
}

/// Druh obsahu: HLS (`#EXTM3U`), TS, Matroska, MP4, HTML, JSON, iné.
pub fn rozpoznaj(b: &[u8]) -> Obsah {
    let t = b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(b);
    let zac = t.iter().position(|c| !c.is_ascii_whitespace()).map_or(&[][..], |i| &t[i..]);
    if b.is_empty() {
        return Obsah::Prazdne;
    }
    if zac.starts_with(b"#EXTM3U") {
        return Obsah::Hls;
    }
    if zarovnanie_ts(b).is_some() {
        return Obsah::Ts;
    }
    match orchidea_media::rozpoznaj(b) {
        Some(FormatKontajnera::Matroska | FormatKontajnera::WebM) => return Obsah::Mkv,
        Some(FormatKontajnera::Mp4 | FormatKontajnera::QuickTime) => return Obsah::Mp4,
        _ => {}
    }
    match zac.first() {
        Some(b'<') => Obsah::Html,
        Some(b'{' | b'[') => Obsah::Json,
        _ => Obsah::Ine,
    }
}

/// Kód jazyka do denníka: 2–3 písmená ISO 639 malými, inak `-`.
pub fn jazyk(j: Option<&str>) -> String {
    match j.map(str::trim) {
        Some(j) if (2..=3).contains(&j.len()) && j.bytes().all(|c| c.is_ascii_alphabetic()) => {
            j.to_ascii_lowercase()
        }
        _ => "-".into(),
    }
}

/// Slovo kodeku do denníka.
fn kodek(k: &Kodek) -> &'static str {
    match k {
        Kodek::H264 => "h264",
        Kodek::Hevc => "hevc",
        Kodek::Mpeg2Video => "mpeg2",
        Kodek::Av1 => "av1",
        Kodek::MpegAudio { .. } => "mpa",
        Kodek::Aac => "aac",
        Kodek::AacLatm => "aac_latm",
        Kodek::Ac3 => "ac3",
        Kodek::Eac3 => "eac3",
        Kodek::Dts => "dts",
        Kodek::Opus => "opus",
        Kodek::Flac => "flac",
        Kodek::DvbTitulky => "dvb",
        Kodek::TextUtf8 => "text",
        Kodek::Ass => "ass",
        Kodek::Pgs => "pgs",
        Kodek::Neznamy(n) if n == "teletext" => "teletext",
        _ => "ine",
    }
}

fn je_teletext(s: &Stopa) -> bool {
    matches!(&s.kodek, Kodek::Neznamy(n) if n == "teletext")
}

/// Popis stopy: `video:h264:1920x1080`, `zvuk:ac3:slk`, `titulky:dvb:ces`, `teletext:teletext:slk`.
pub fn popis_stopy(s: &Stopa) -> String {
    let k = kodek(&s.kodek);
    match s.druh {
        DruhStopy::Video => match &s.video {
            Some(v) => format!("video:{k}:{}x{}", v.sirka, v.vyska),
            None => format!("video:{k}"),
        },
        DruhStopy::Zvuk => format!("zvuk:{k}:{}", jazyk(s.jazyk.as_deref())),
        DruhStopy::Titulky => format!("titulky:{k}:{}", jazyk(s.jazyk.as_deref())),
        DruhStopy::Ine if je_teletext(s) => format!("teletext:{}", jazyk(s.jazyk.as_deref())),
        DruhStopy::Ine => format!("ine:{k}"),
    }
}

/// Rozbor začiatku MPEG-TS.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RozborTs {
    pub stopy: Vec<String>,
    pub zvukov: usize,
    /// titulky DVB a teletext
    pub titulkov: usize,
    /// paketov s PCR v rozbore
    pub pcr: usize,
    /// PCR nesie PID videa (`None` – bez videa alebo bez PCR)
    pub pcr_na_videu: Option<bool>,
    /// začiatok časovej osi zobrazenia (najmenší PTS prvých paketov, ns – na rozdiel dvoch odpovedí)
    pub zaciatok_ns: Option<i64>,
    /// prvý kľúčový snímok videa za začiatkom (ms) – presnosť orezania na kľúčový snímok
    pub kluc_po_ms: Option<i64>,
}

/// PID paketov s PCR (príznak PCR v adaptačnom poli, ISO/IEC 13818-1 2.4.3.4) – počet a PID prvého.
fn pcr(b: &[u8], od: usize) -> (usize, Option<u16>) {
    let (mut n, mut pid) = (0, None);
    let mut i = od;
    while i + 188 <= b.len() {
        let p = &b[i..i + 188];
        if p[0] == 0x47 && (p[3] >> 4) & 2 != 0 && p[4] > 0 && p[5] & 0x10 != 0 {
            n += 1;
            pid.get_or_insert(u16::from_be_bytes([p[1], p[2]]) & 0x1FFF);
        }
        i += 188;
    }
    (n, pid)
}

/// Rozbor TS vlastnou čítačkou: stopy s jazykmi, PCR, začiatok a prvý kľúčový snímok videa.
pub fn rozober_ts(b: &[u8]) -> Result<RozborTs, String> {
    let od = zarovnanie_ts(b).ok_or("bez_synchronizacie")?;
    let mut t = Ts::otvor(PametovyZdroj::novy(b.to_vec()), Limity::default()).map_err(|_| "psi")?;
    let stopy = t.stopy().to_vec();
    let zaciatok_ns = t.zaciatok_ns();
    let video = stopy.iter().position(|s| s.druh == DruhStopy::Video);
    let mut kluc_po_ms = None;
    if let Some(v) = video {
        for _ in 0..4000 {
            match t.dalsi_paket() {
                Ok(Some(p)) if p.stopa == v && p.klucovy => {
                    let ns = p.pts.and_then(|x| orchidea_media::cas::na_ns(x, stopy[v].zakladna));
                    kluc_po_ms = ns.zip(zaciatok_ns).map(|(k, z)| (k - z) / 1_000_000);
                    break;
                }
                Ok(Some(_)) => {}
                _ => break,
            }
        }
    }
    let (pcr_n, pcr_pid) = pcr(b, od);
    Ok(RozborTs {
        zvukov: stopy.iter().filter(|s| s.druh == DruhStopy::Zvuk).count(),
        titulkov: stopy.iter().filter(|s| s.druh == DruhStopy::Titulky || je_teletext(s)).count(),
        pcr: pcr_n,
        pcr_na_videu: video.zip(pcr_pid).map(|(v, p)| stopy[v].cislo == p as u64),
        stopy: stopy.iter().map(popis_stopy).collect(),
        zaciatok_ns,
        kluc_po_ms,
    })
}

/// Stopy Matroska alebo MP4 zo začiatku súboru (MP4 s `moov` na konci zlyhá – `None`).
pub fn stopy_kontajnera(b: &[u8]) -> Option<Vec<String>> {
    let k = orchidea_media::otvor(PametovyZdroj::novy(b.to_vec()), Limity::default()).ok()?;
    Some(k.stopy().iter().map(popis_stopy).collect())
}

/// Rozbor zoznamu HLS – adresy (len na ďalšiu požiadavku, nikdy do denníka) a čísla.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RozborHls {
    Hlavny {
        variantov: usize,
        /// `1920x1080@5000k` (tok v kb/s)
        varianty: Vec<String>,
        zvuk: Vec<String>,
        titulky: Vec<String>,
        /// zvukové vydania s vlastným zoznamom (samostatné stopy)
        zvuk_samostatne: usize,
        prvy_variant: Option<String>,
    },
    Medialny {
        segmentov: usize,
        ciel_s: u64,
        trvanie_s: u64,
        koniec: bool,
        cas_programu: bool,
        sifrovane: bool,
        fmp4: bool,
        prvy_segment: Option<String>,
    },
}

/// Rozloží zoznam HLS (zhovievavo – služby IPTV píšu zoznamy rôzne).
pub fn rozober_hls(text: &str, adresa: &str) -> Result<RozborHls, String> {
    let h = hls::rozober_zhovievavo(text, adresa).map_err(|_| "hls")?;
    Ok(match h {
        Hls::Hlavny(h) => {
            let bezne: Vec<_> = h.varianty.iter().filter(|v| !v.len_kluce).collect();
            let jazyky = |d: DruhVydania| -> Vec<String> {
                h.vydania.iter().filter(|v| v.druh == d).map(|v| jazyk(v.jazyk.as_deref())).collect()
            };
            RozborHls::Hlavny {
                variantov: bezne.len(),
                varianty: bezne
                    .iter()
                    .map(|v| {
                        let r = v.rozlisenie.map_or("-".into(), |(s, v)| format!("{s}x{v}"));
                        format!("{r}@{}k", v.sirka_pasma / 1000)
                    })
                    .collect(),
                zvuk: jazyky(DruhVydania::Zvuk),
                titulky: jazyky(DruhVydania::Titulky),
                zvuk_samostatne: h
                    .vydania
                    .iter()
                    .filter(|v| v.druh == DruhVydania::Zvuk && v.adresa.is_some())
                    .count(),
                prvy_variant: bezne.iter().max_by_key(|v| v.sirka_pasma).map(|v| v.adresa.clone()),
            }
        }
        Hls::Medialny(m) => RozborHls::Medialny {
            segmentov: m.segmenty.len(),
            ciel_s: m.cielove_trvanie_s,
            trvanie_s: m.trvanie_ns() / 1_000_000_000,
            koniec: m.koniec,
            cas_programu: m.segmenty.iter().any(|s| s.cas_programu.is_some()),
            sifrovane: m.segmenty.iter().any(|s| s.sifrovanie.is_some()),
            fmp4: m.segmenty.iter().any(|s| s.inicializacia.is_some()),
            prvy_segment: m.segmenty.first().map(|s| s.adresa.clone()),
        },
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Časy
// ---------------------------------------------------------------------------------------------------------------

/// Dni od 1. 1. 1970 pre občiansky dátum (gregoriánsky kalendár, rok začína 1. marcom – február na konci).
pub fn dni_z_datumu(r: i64, m: u32, d: u32) -> i64 {
    let r = if m <= 2 { r - 1 } else { r };
    let era = r.div_euclid(400);
    let roku_v_ere = r - era * 400;
    let m = m as i64;
    let den_roka = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let den_ery = roku_v_ere * 365 + roku_v_ere / 4 - roku_v_ere / 100 + den_roka;
    era * 146_097 + den_ery - 719_468
}

/// Občiansky dátum pre dni od 1. 1. 1970 (opak [`dni_z_datumu`]) – po H467 len pre skúšky (čas archívu
/// je v `lyra_iptv::xtream::cas_archivu`).
#[cfg(test)]
pub fn datum_z_dni(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let den_ery = z - era * 146_097;
    let roku_v_ere = (den_ery - den_ery / 1460 + den_ery / 36_524 - den_ery / 146_096) / 365;
    let den_roka = den_ery - (365 * roku_v_ere + roku_v_ere / 4 - roku_v_ere / 100);
    let mp = (5 * den_roka + 2) / 153;
    let d = (den_roka - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (roku_v_ere + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}

/// `RRRR-MM-DD HH:MM[:SS]` ako sekundy od 1970, ak by to bol čas UTC (pásmo servera sa odčíta zvlášť).
pub fn cas_z_textu(t: &str) -> Option<i64> {
    let t = t.trim();
    let (datum, cas) = t.split_once([' ', 'T'])?;
    let mut d = datum.split('-').map(|x| x.parse::<i64>().ok());
    let (r, m, dn) = (d.next()??, d.next()??, d.next()??);
    let mut c = cas.split(':').map(|x| x.parse::<i64>().ok());
    let (h, mi) = (c.next()??, c.next()??);
    let s = c.next().flatten().unwrap_or(0);
    if !(1..=12).contains(&m) || !(1..=31).contains(&dn) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    Some(dni_z_datumu(r, m as u32, dn as u32) * 86_400 + h * 3600 + mi * 60 + s)
}

/// Čas archívu Xtream `RRRR-MM-DD:HH-MM` (miestny čas servera – volajúci pripočíta posun pásma).
pub fn text_archivu(t: i64) -> String {
    lyra_iptv::xtream::cas_archivu(t)
}

/// Rozdiel dvoch začiatkov PTS (ns) s ohľadom na pretečenie 33-bitových hodín 90 kHz.
pub fn rozdiel_pts_ns(a: i64, b: i64) -> i64 {
    let modul = ((1i128 << 33) * 1_000_000_000 / 90_000) as i64;
    let d = (b - a).rem_euclid(modul);
    if d > modul / 2 { d - modul } else { d }
}

// ---------------------------------------------------------------------------------------------------------------
// Súbor vzoriek vlastníka
// ---------------------------------------------------------------------------------------------------------------

/// Vzorka zo súboru vlastníka (`IPTV_VZORKY.TXT`, súkromný súbor na kľúči). Blok oddelený prázdnym riadkom má
/// riadky: meno stanice (doplnok v zátvorke sa vynechá), názov relácie, opis, čas
/// `DD.MM.RRRR HH:MM – DD.MM.RRRR HH:MM` (miestny čas) a odkaz `http(s)://…`. Názov ani opis sa nečítajú; meno
/// stanice slúži len na hľadanie v zozname poskytovateľa – do denníka nikdy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VzorkaSuboru {
    /// meno stanice bez doplnku v zátvorke (prázdne = blok bez mena)
    pub stanica: String,
    /// začiatok a koniec relácie – miestny čas ako sekundy „UTC“ (pásmo sa neodčíta)
    pub relacia: Option<(i64, i64)>,
    pub odkaz: String,
}

/// Riadok je odkaz vzorky: `http(s)://…` bez medzier.
pub fn je_odkaz(t: &str) -> bool {
    (t.starts_with("http://") || t.starts_with("https://")) && !t.contains(char::is_whitespace)
}

/// Meno stanice z 1. riadku bloku – bez doplnku v zátvorke („XYZ (z ABC)“ → „XYZ“).
pub fn meno_stanice(t: &str) -> String {
    t.split('(').next().unwrap_or("").trim().to_string()
}

/// Čas relácie `DD.MM.RRRR HH:MM – DD.MM.RRRR HH:MM` (pomlčka ľubovoľná) – miestny čas ako sekundy „UTC“.
pub fn cas_relacie(t: &str) -> Option<(i64, i64)> {
    if !t.starts_with(|c: char| c.is_ascii_digit()) || !t.contains('.') || !t.contains(':') {
        return None;
    }
    let c: Vec<i64> = t
        .split(|c: char| !c.is_ascii_digit())
        .filter(|x| !x.is_empty())
        .map_while(|x| x.parse().ok())
        .collect();
    let [d1, m1, r1, h1, n1, d2, m2, r2, h2, n2] = c[..] else { return None };
    let cas = |d: i64, m: i64, r: i64, h: i64, n: i64| {
        ((1..=31).contains(&d) && (1..=12).contains(&m) && (1970..=9999).contains(&r) && h < 24 && n < 60)
            .then(|| dni_z_datumu(r, m as u32, d as u32) * 86_400 + h * 3600 + n * 60)
    };
    let (z, k) = (cas(d1, m1, r1, h1, n1)?, cas(d2, m2, r2, h2, n2)?);
    (k > z).then_some((z, k))
}

/// Vzorky zo súboru vlastníka v poradí súboru. Riadok s odkazom uzavrie blok (ďalší odkaz hneď za ním patrí tej
/// istej relácii); riadky pred prvým odkazom bloku sú hlavička. Riadok začínajúci `#` je poznámka, nie stanica.
pub fn vzorky_suboru(t: &str) -> Vec<VzorkaSuboru> {
    let mut v = Vec::new();
    let mut hlavicka: Vec<&str> = Vec::new();
    let mut po_odkaze = false;
    for r in t.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if r.is_empty() {
            hlavicka.clear();
            po_odkaze = false;
        } else if je_odkaz(r) {
            v.push(VzorkaSuboru {
                stanica: hlavicka
                    .first()
                    .filter(|s| !s.starts_with('#'))
                    .map_or_else(String::new, |s| meno_stanice(s)),
                relacia: hlavicka.iter().find_map(|s| cas_relacie(s)),
                odkaz: r.to_string(),
            });
            po_odkaze = true;
        } else {
            if po_odkaze {
                hlavicka.clear();
                po_odkaze = false;
            }
            hlavicka.push(r);
        }
    }
    v
}

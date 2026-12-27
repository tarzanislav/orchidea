//! **HLS – HTTP Live Streaming** podľa **RFC 8216** (Pantos, May, 2017): rozbor hlavného a mediálneho zoznamu
//! (§4), sledovanie živého zoznamu – ktoré segmenty sú nové a kedy zoznam znova načítať (§6.3.3–§6.3.5) – a výber
//! variantu podľa schopností krabičky. Sťahovanie robí ORCHIDEA OS (rozhranie R7); segmenty MPEG-TS idú za
//! sebou do živého zdroja (modul [`crate::zivy`]) a čítačky [`crate::ts`].
//!
//! Prísnosť: čo norma prikazuje odmietnuť („MUST fail“), sa odmietne – viac značiek `EXT-X-VERSION` (§4.3.1.2),
//! značky segmentov spolu so značkami hlavného zoznamu (§4.3.2), mediálny zoznam bez `EXT-X-TARGETDURATION`
//! (§4.3.3.1, „REQUIRED“), `EXT-X-BYTERANGE` bez posunu bez predošlého úseku toho istého zdroja (§4.3.2.2),
//! verzia vyššia ako 7 (§6.3.1), rovnaký atribút dvakrát (§4.2, „SHOULD refuse“). Neznáme značky, atribúty
//! a hodnoty vymenovaní sa ignorujú (§6.3.1).
//!
//! **H408b – zhovievavý rozbor** ([`rozober_zhovievavo`]) pre zoznamy cudzích poskytovateľov (film a diel IPTV,
//! zvukové vydania): zoznam, ktorý bežné prehrávače hrajú, sa pre formálnu chybu neodmietne – verzia nad 7, druhá
//! `EXT-X-VERSION`, chýbajúce `EXT-X-TARGETDURATION` (vezme sa najdlhší `EXTINF`), `EXT-X-MEDIA-SEQUENCE` až po
//! segmente, `EXT-X-BYTERANGE` bez posunu a bez predošlého úseku (od 0), atribút dvakrát (platí prvý). To, čo
//! zoznam robí nečitateľným, ostáva chybou (bez `#EXTM3U`, zlé trvanie, zmes hlavného a mediálneho zoznamu).

use crate::odkaz;
use orchidea_jadro::{Chyba, Vysledok};
use std::collections::VecDeque;

/// Najvyššia verzia protokolu podľa RFC 8216 (§7).
pub const NAJVYSSIA_VERZIA: u32 = 7;
/// Najviac segmentov v jednom mediálnom zozname (VOD 3 h po 2 s = 5 400).
pub const NAJVIAC_SEGMENTOV: usize = 100_000;
/// Najviac variantov a vydaní v hlavnom zozname.
pub const NAJVIAC_VARIANTOV: usize = 1_000;

fn chyba(text: impl Into<String>) -> Chyba {
    Chyba::PoskodeneData(format!("HLS: {}", text.into()))
}

/// Zoznam atribútov `MENO=hodnota,…` (RFC 8216 §4.2). Meno z `[A-Z0-9-]`; rovnaké meno dvakrát → chyba.
/// Tolerancia: medzery okolo mien (časté v praxi) sa odstránia.
fn atributy(s: &str) -> Vysledok<Vec<(&str, &str)>> {
    atributy_z(s, false)
}

/// Ako [`atributy`]; `zhovievavo` = rovnaké meno dvakrát nie je chyba, platí prvá hodnota (H408b).
fn atributy_z(s: &str, zhovievavo: bool) -> Vysledok<Vec<(&str, &str)>> {
    let mut v: Vec<(&str, &str)> = Vec::new();
    let mut zvysok = s.trim();
    while !zvysok.is_empty() {
        let Some(rovna) = zvysok.find('=') else {
            return Err(chyba(format!("atribút bez „=“: {zvysok:.40}")));
        };
        let meno = zvysok[..rovna].trim();
        if meno.is_empty() || !meno.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(chyba(format!("neplatné meno atribútu {meno:.40}")));
        }
        let za = &zvysok[rovna + 1..];
        let (hodnota, dalej) = if let Some(z) = za.strip_prefix('"') {
            let Some(k) = z.find('"') else {
                return Err(chyba(format!("neukončené úvodzovky pri {meno}")));
            };
            let dalej = z[k + 1..].trim_start();
            (&z[..k], dalej)
        } else {
            let k = za.find(',').unwrap_or(za.len());
            (za[..k].trim(), &za[k..])
        };
        if v.iter().any(|(m, _)| *m == meno) {
            if !zhovievavo {
                return Err(chyba(format!("atribút {meno} dvakrát (RFC 8216 §4.2)")));
            }
        } else {
            v.push((meno, hodnota));
        }
        zvysok = match dalej.strip_prefix(',') {
            Some(z) => z.trim_start(),
            None if dalej.trim().is_empty() => "",
            None => return Err(chyba(format!("za hodnotou {meno} chýba čiarka"))),
        };
    }
    Ok(v)
}

fn najdi<'a>(a: &[(&str, &'a str)], meno: &str) -> Option<&'a str> {
    a.iter().find(|(m, _)| *m == meno).map(|(_, h)| *h)
}

/// decimal-integer (§4.2): 1–20 číslic, 0 … 2^64 − 1.
fn cele(s: &str) -> Option<u64> {
    (!s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

/// decimal-floating-point (§4.2) na nanosekundy presne (najviac 9 desatinných miest, zvyšok sa odreže).
fn sekundy_ns(s: &str) -> Option<u64> {
    let (cela, zlomok) = s.split_once('.').unwrap_or((s, ""));
    if cela.is_empty() && zlomok.is_empty() {
        return None;
    }
    if !cela.bytes().all(|b| b.is_ascii_digit()) || !zlomok.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let c: u64 = if cela.is_empty() { 0 } else { cela.parse().ok()? };
    let mut z: u64 = 0;
    for (i, b) in zlomok.bytes().take(9).enumerate() {
        z += u64::from(b - b'0') * 10u64.pow(8 - i as u32);
    }
    c.checked_mul(1_000_000_000)?.checked_add(z)
}

/// signed-decimal-floating-point (§4.2) na nanosekundy.
fn sekundy_ns_so_znamienkom(s: &str) -> Option<i64> {
    match s.strip_prefix('-') {
        Some(z) => sekundy_ns(z).and_then(|v| i64::try_from(v).ok()).map(|v| -v),
        None => sekundy_ns(s).and_then(|v| i64::try_from(v).ok()),
    }
}

/// Úsek zdroja `n[@o]` (§4.3.2.2) – (dĺžka, posun).
fn rozsah(s: &str) -> Option<(u64, Option<u64>)> {
    match s.split_once('@') {
        Some((n, o)) => Some((cele(n)?, Some(cele(o)?))),
        None => Some((cele(s)?, None)),
    }
}

/// Preferovaný začiatok prehrávania (`EXT-X-START`, §4.3.5.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zaciatok {
    /// Kladný = od začiatku zoznamu, záporný = od konca posledného segmentu (ns).
    pub posun_ns: i64,
    /// `PRECISE=YES` – nezobraziť vzorky segmentu pred posunom.
    pub presne: bool,
}

/// Spôsob šifrovania segmentov (`EXT-X-KEY` METHOD, §4.3.2.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sifrovanie {
    /// AES-128 CBC s PKCS7 na celom segmente – dešifrovanie zatiaľ nie je (segment sa prehrať nedá).
    Aes128 { adresa: String, iv: Option<[u8; 16]>, format: String },
    /// SAMPLE-AES – šifrované vzorky v segmente; nepodporované.
    SampleAes { adresa: String, format: String },
}

/// Inicializačná časť segmentov fMP4 (`EXT-X-MAP`, §4.3.2.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inicializacia {
    pub adresa: String,
    pub rozsah: Option<(u64, u64)>,
}

/// Segment mediálneho zoznamu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// Poradové číslo (Media Sequence Number, §4.3.3.2).
    pub cislo: u64,
    /// Číslo nespojitosti (Discontinuity Sequence Number, §4.3.3.3).
    pub cislo_nespojitosti: u64,
    /// Úplná adresa (RFC 3986 voči adrese zoznamu).
    pub adresa: String,
    /// Trvanie z `EXTINF` (ns).
    pub trvanie_ns: u64,
    /// Nepovinný názov z `EXTINF`.
    pub nazov: String,
    /// Úsek zdroja (dĺžka, posun) z `EXT-X-BYTERANGE`.
    pub rozsah: Option<(u64, u64)>,
    /// `EXT-X-DISCONTINUITY` pred segmentom – čítačku a dekodéry treba pred ním vynulovať (§6.3.3).
    pub nespojitost: bool,
    pub sifrovanie: Option<Sifrovanie>,
    pub inicializacia: Option<Inicializacia>,
    /// `EXT-X-PROGRAM-DATE-TIME` v surovom tvare (ISO 8601) – len na zobrazenie.
    pub cas_programu: Option<String>,
}

/// Typ mediálneho zoznamu (`EXT-X-PLAYLIST-TYPE`, §4.3.3.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypZoznamu {
    /// EVENT – segmenty sa len pridávajú na koniec.
    Udalost,
    /// VOD – zoznam sa nemení.
    Vod,
}

/// Mediálny zoznam (§4.3.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MedialnyZoznam {
    pub verzia: u32,
    /// `EXT-X-TARGETDURATION` (s).
    pub cielove_trvanie_s: u64,
    /// `EXT-X-MEDIA-SEQUENCE` – číslo prvého segmentu.
    pub prve_cislo: u64,
    pub prve_cislo_nespojitosti: u64,
    /// `EXT-X-ENDLIST` – zoznam sa už nerozrastie.
    pub koniec: bool,
    pub typ: Option<TypZoznamu>,
    /// `EXT-X-I-FRAMES-ONLY`.
    pub len_kluce: bool,
    pub nezavisle_segmenty: bool,
    pub zaciatok: Option<Zaciatok>,
    pub segmenty: Vec<Segment>,
}

impl MedialnyZoznam {
    /// Súčet trvaní segmentov (§4.1).
    pub fn trvanie_ns(&self) -> u64 {
        self.segmenty.iter().map(|s| s.trvanie_ns).fold(0u64, u64::saturating_add)
    }

    /// Živý zoznam – treba ho znova načítavať (§6.3.4: nie VOD, nie EVENT s ENDLIST; ENDLIST vždy znamená koniec).
    pub fn zivy(&self) -> bool {
        !self.koniec && self.typ != Some(TypZoznamu::Vod)
    }

    /// Index segmentu, ktorým začať (§6.3.3): podľa `EXT-X-START`, inak pri živom zozname posledný segment, ktorý
    /// začína aspoň tri cieľové trvania pred koncom, inak prvý.
    pub fn prvy_segment(&self) -> usize {
        let n = self.segmenty.len();
        if n == 0 {
            return 0;
        }
        let celkom = self.trvanie_ns();
        let index_v_case = |t: u64| {
            let mut od = 0u64;
            for (i, s) in self.segmenty.iter().enumerate() {
                if t < od.saturating_add(s.trvanie_ns) {
                    return i;
                }
                od = od.saturating_add(s.trvanie_ns);
            }
            n - 1
        };
        if let Some(z) = self.zaciatok {
            let t = if z.posun_ns >= 0 {
                (z.posun_ns as u64).min(celkom)
            } else {
                celkom.saturating_sub(z.posun_ns.unsigned_abs())
            };
            return index_v_case(t);
        }
        if !self.zivy() {
            return 0;
        }
        let rezerva = self.cielove_trvanie_s.saturating_mul(3_000_000_000);
        let mut do_konca = 0u64;
        for i in (0..n).rev() {
            do_konca = do_konca.saturating_add(self.segmenty[i].trvanie_ns);
            if do_konca >= rezerva {
                return i;
            }
        }
        0
    }
}

/// Druh alternatívneho vydania (`EXT-X-MEDIA` TYPE, §4.3.4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhVydania {
    Zvuk,
    Video,
    Titulky,
    SkryteTitulky,
}

/// Alternatívne vydanie – zvuk v inom jazyku, iný uhol kamery, titulky (§4.3.4.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vydanie {
    pub druh: DruhVydania,
    pub skupina: String,
    pub meno: String,
    pub jazyk: Option<String>,
    pub predvolene: bool,
    pub automaticky: bool,
    /// Adresa mediálneho zoznamu (bez nej je vydanie súčasťou variantu).
    pub adresa: Option<String>,
    /// `CHANNELS` – počet kanálov zvuku (prvá časť hodnoty).
    pub kanalov: Option<u32>,
    /// **H450:** `FORCED=YES` – vynútené titulky (len `TYPE=SUBTITLES`, §4.3.4.1: preklad cudzej reči a nápisov).
    pub vynutene: bool,
    /// **H450:** `CHARACTERISTICS` (UTI oddelené čiarkou, napr. `public.accessibility.describes-music-and-sound` =
    /// titulky pre nepočujúcich), surová hodnota.
    pub charakteristiky: Option<String>,
}

/// Variant prúdu (`EXT-X-STREAM-INF` alebo `EXT-X-I-FRAME-STREAM-INF`, §4.3.4.2–3).
#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub adresa: String,
    /// Najvyšší tok segmentov (b/s).
    pub sirka_pasma: u64,
    pub priemerna_sirka_pasma: Option<u64>,
    /// Kodeky podľa RFC 6381 (napr. `avc1.640028`, `mp4a.40.2`).
    pub kodeky: Vec<String>,
    pub rozlisenie: Option<(u32, u32)>,
    pub snimkova_frekvencia: Option<f64>,
    pub zvuk: Option<String>,
    pub video: Option<String>,
    pub titulky: Option<String>,
    /// Variant len s kľúčovými snímkami (rýchle prechádzanie) – na bežné prehrávanie nie.
    pub len_kluce: bool,
}

/// Hlavný zoznam (§4.3.4).
#[derive(Debug, Clone, PartialEq)]
pub struct HlavnyZoznam {
    pub verzia: u32,
    pub varianty: Vec<Variant>,
    pub vydania: Vec<Vydanie>,
    pub nezavisle_segmenty: bool,
    pub zaciatok: Option<Zaciatok>,
}

/// Zoznam HLS.
#[derive(Debug, Clone, PartialEq)]
pub enum Hls {
    Hlavny(HlavnyZoznam),
    Medialny(MedialnyZoznam),
}

fn zaciatok(h: &str) -> Vysledok<Option<Zaciatok>> {
    let a = atributy(h)?;
    let Some(t) = najdi(&a, "TIME-OFFSET").and_then(sekundy_ns_so_znamienkom) else {
        return Ok(None); // TIME-OFFSET je povinný – bez neho sa značka ignoruje
    };
    Ok(Some(Zaciatok { posun_ns: t, presne: najdi(&a, "PRECISE").is_some_and(|v| v == "YES") }))
}

fn hex16(s: &str) -> Option<[u8; 16]> {
    let h = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))?;
    if h.is_empty() || h.len() > 32 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let h = format!("{h:0>32}");
    let mut v = [0u8; 16];
    for (i, b) in v.iter_mut().enumerate() {
        *b = u8::from_str_radix(&h[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(v)
}

/// Rozloží zoznam HLS. `adresa_zoznamu` je základ pre relatívne adresy (RFC 8216 §4.1, RFC 3986 §5).
pub fn rozober(text: &str, adresa_zoznamu: &str) -> Vysledok<Hls> {
    rozober_s(text, adresa_zoznamu, false)
}

/// **H408b:** ako [`rozober`], ale zhovievavo k formálnym chybám, s ktorými bežné prehrávače zoznam hrajú (pozri
/// úvod modulu) – pre zoznamy cudzích poskytovateľov, kde odmietnutý zoznam znamená film bez zvuku.
pub fn rozober_zhovievavo(text: &str, adresa_zoznamu: &str) -> Vysledok<Hls> {
    rozober_s(text, adresa_zoznamu, true)
}

fn rozober_s(text: &str, adresa_zoznamu: &str, zhovievavo: bool) -> Vysledok<Hls> {
    if text.len() > crate::m3u::NAJVIAC_BAJTOV {
        return Err(Chyba::Limit(format!("zoznam HLS má {} B", text.len())));
    }
    let uplna = |a: &str| {
        if adresa_zoznamu.is_empty() { a.trim().to_string() } else { odkaz::rozlis(adresa_zoznamu, a) }
    };
    let mut riadky = crate::m3u::riadky(text);
    // §4.3.1.1: EXTM3U musí byť prvý riadok (BOM odstraňuje m3u::dekoduj)
    if riadky.next().map(str::trim_end) != Some("#EXTM3U") {
        return Err(chyba("prvý riadok nie je #EXTM3U (RFC 8216 §4.3.1.1)"));
    }
    let mut verzia: Option<u32> = None;
    let (mut ma_segmentove, mut ma_hlavne) = (false, false);
    let mut nezavisle = false;
    let mut start = None;
    // mediálny zoznam
    let mut ciel: Option<u64> = None;
    let mut prve_cislo: Option<u64> = None;
    let mut prve_nesp: Option<u64> = None;
    let (mut koniec, mut typ, mut len_kluce) = (false, None, false);
    let mut segmenty: Vec<Segment> = Vec::new();
    let mut extinf: Option<(u64, String)> = None;
    let mut byterange: Option<(u64, Option<u64>)> = None;
    let mut nespojitost = false;
    let mut pocet_nesp = 0u64;
    let mut sifrovanie: Option<Sifrovanie> = None;
    let mut inicializacia: Option<Inicializacia> = None;
    let mut cas_programu: Option<String> = None;
    // posledný úsek: (adresa, koniec úseku) – pre EXT-X-BYTERANGE bez posunu
    let mut posledny_usek: Option<(String, u64)> = None;
    // hlavný zoznam
    let mut varianty: Vec<Variant> = Vec::new();
    let mut vydania: Vec<Vydanie> = Vec::new();
    let mut caka_variant: Option<Variant> = None;

    for r in riadky {
        let r = r.trim_end();
        if let Some(z) = r.strip_prefix('#') {
            if !z.starts_with("EXT") {
                continue; // poznámka
            }
            let (znacka, hodnota) = z.split_once(':').unwrap_or((z, ""));
            match znacka {
                "EXT-X-VERSION" => {
                    if verzia.is_some() {
                        if zhovievavo {
                            continue;
                        }
                        return Err(chyba("viac značiek EXT-X-VERSION (RFC 8216 §4.3.1.2)"));
                    }
                    let v = cele(hodnota)
                        .and_then(|v| u32::try_from(v).ok())
                        .ok_or_else(|| chyba("neplatná verzia"))?;
                    if v > NAJVYSSIA_VERZIA && !zhovievavo {
                        return Err(Chyba::Chybajuce(format!(
                            "HLS: verzia {v} – podporovaná najviac {NAJVYSSIA_VERZIA} (RFC 8216 §6.3.1)"
                        )));
                    }
                    verzia = Some(v);
                }
                "EXT-X-INDEPENDENT-SEGMENTS" => nezavisle = true,
                "EXT-X-START" => start = zaciatok(hodnota)?.or(start),
                // značky segmentov (§4.3.2)
                "EXTINF" => {
                    ma_segmentove = true;
                    let (t, nazov) = hodnota.split_once(',').unwrap_or((hodnota, ""));
                    let t = sekundy_ns(t.trim())
                        .ok_or_else(|| chyba(format!("neplatné trvanie EXTINF {t:.20}")))?;
                    extinf = Some((t, nazov.to_string()));
                }
                "EXT-X-BYTERANGE" => {
                    ma_segmentove = true;
                    byterange =
                        Some(rozsah(hodnota.trim()).ok_or_else(|| chyba("neplatné EXT-X-BYTERANGE"))?);
                }
                "EXT-X-DISCONTINUITY" => {
                    ma_segmentove = true;
                    nespojitost = true;
                }
                "EXT-X-KEY" => {
                    ma_segmentove = true;
                    let a = atributy_z(hodnota, zhovievavo)?;
                    let format = najdi(&a, "KEYFORMAT").map_or("identity".to_string(), |v| v.to_string());
                    let adresa = najdi(&a, "URI").map(uplna);
                    match najdi(&a, "METHOD") {
                        Some("NONE") => sifrovanie = None,
                        Some("AES-128") => {
                            let adresa = adresa.ok_or_else(|| chyba("EXT-X-KEY AES-128 bez URI"))?;
                            let iv = match najdi(&a, "IV") {
                                Some(v) => Some(hex16(v).ok_or_else(|| chyba("neplatné IV"))?),
                                None => None,
                            };
                            sifrovanie = Some(Sifrovanie::Aes128 { adresa, iv, format });
                        }
                        Some("SAMPLE-AES") => {
                            let adresa = adresa.ok_or_else(|| chyba("EXT-X-KEY SAMPLE-AES bez URI"))?;
                            sifrovanie = Some(Sifrovanie::SampleAes { adresa, format });
                        }
                        Some(_) => {} // neznáma hodnota vymenovania → značka sa ignoruje (§6.3.1)
                        None => return Err(chyba("EXT-X-KEY bez METHOD")),
                    }
                }
                "EXT-X-MAP" => {
                    ma_segmentove = true;
                    let a = atributy_z(hodnota, zhovievavo)?;
                    let adresa = uplna(najdi(&a, "URI").ok_or_else(|| chyba("EXT-X-MAP bez URI"))?);
                    let rozsah = match najdi(&a, "BYTERANGE") {
                        Some(v) => match rozsah(v) {
                            Some((n, o)) => Some((n, o.unwrap_or(0))),
                            None => return Err(chyba("neplatný BYTERANGE v EXT-X-MAP")),
                        },
                        None => None,
                    };
                    inicializacia = Some(Inicializacia { adresa, rozsah });
                }
                "EXT-X-PROGRAM-DATE-TIME" => {
                    ma_segmentove = true;
                    cas_programu = Some(hodnota.trim().to_string());
                }
                "EXT-X-DATERANGE" => ma_segmentove = true,
                // značky mediálneho zoznamu (§4.3.3)
                "EXT-X-TARGETDURATION" => {
                    ciel = Some(cele(hodnota.trim()).ok_or_else(|| chyba("neplatné EXT-X-TARGETDURATION"))?);
                }
                "EXT-X-MEDIA-SEQUENCE" => {
                    if !segmenty.is_empty() || extinf.is_some() {
                        if zhovievavo {
                            continue;
                        }
                        return Err(chyba("EXT-X-MEDIA-SEQUENCE po prvom segmente (RFC 8216 §4.3.3.2)"));
                    }
                    prve_cislo =
                        Some(cele(hodnota.trim()).ok_or_else(|| chyba("neplatné EXT-X-MEDIA-SEQUENCE"))?);
                }
                "EXT-X-DISCONTINUITY-SEQUENCE" => {
                    prve_nesp = Some(
                        cele(hodnota.trim()).ok_or_else(|| chyba("neplatné EXT-X-DISCONTINUITY-SEQUENCE"))?,
                    );
                }
                "EXT-X-ENDLIST" => koniec = true,
                "EXT-X-PLAYLIST-TYPE" => match hodnota.trim() {
                    "EVENT" => typ = Some(TypZoznamu::Udalost),
                    "VOD" => typ = Some(TypZoznamu::Vod),
                    _ => {}
                },
                "EXT-X-I-FRAMES-ONLY" => len_kluce = true,
                // značky hlavného zoznamu (§4.3.4)
                "EXT-X-MEDIA" => {
                    ma_hlavne = true;
                    let a = atributy_z(hodnota, zhovievavo)?;
                    let druh = match najdi(&a, "TYPE") {
                        Some("AUDIO") => DruhVydania::Zvuk,
                        Some("VIDEO") => DruhVydania::Video,
                        Some("SUBTITLES") => DruhVydania::Titulky,
                        Some("CLOSED-CAPTIONS") => DruhVydania::SkryteTitulky,
                        _ => continue, // neznámy alebo chýbajúci TYPE → ignorovať
                    };
                    let (Some(skupina), Some(meno)) = (najdi(&a, "GROUP-ID"), najdi(&a, "NAME")) else {
                        return Err(chyba("EXT-X-MEDIA bez GROUP-ID alebo NAME"));
                    };
                    if vydania.len() >= NAJVIAC_VARIANTOV {
                        return Err(Chyba::Limit("HLS: priveľa EXT-X-MEDIA".into()));
                    }
                    vydania.push(Vydanie {
                        druh,
                        skupina: skupina.to_string(),
                        meno: meno.to_string(),
                        jazyk: najdi(&a, "LANGUAGE").map(|v| v.to_string()),
                        predvolene: najdi(&a, "DEFAULT").is_some_and(|v| v == "YES"),
                        automaticky: najdi(&a, "AUTOSELECT").is_some_and(|v| v == "YES"),
                        adresa: najdi(&a, "URI").map(uplna),
                        kanalov: najdi(&a, "CHANNELS").and_then(|v| v.split('/').next()?.parse().ok()),
                        vynutene: druh == DruhVydania::Titulky
                            && najdi(&a, "FORCED").is_some_and(|v| v == "YES"),
                        charakteristiky: najdi(&a, "CHARACTERISTICS").map(|v| v.to_string()),
                    });
                }
                "EXT-X-STREAM-INF" | "EXT-X-I-FRAME-STREAM-INF" => {
                    ma_hlavne = true;
                    let iframe = znacka == "EXT-X-I-FRAME-STREAM-INF";
                    let a = atributy_z(hodnota, zhovievavo)?;
                    let sirka = najdi(&a, "BANDWIDTH")
                        .and_then(cele)
                        .ok_or_else(|| chyba(format!("{znacka} bez BANDWIDTH (RFC 8216 §4.3.4.2)")))?;
                    let rozlisenie = najdi(&a, "RESOLUTION").and_then(|v| {
                        let (s, w) = v.split_once('x')?;
                        Some((u32::try_from(cele(s)?).ok()?, u32::try_from(cele(w)?).ok()?))
                    });
                    let variant = Variant {
                        adresa: String::new(),
                        sirka_pasma: sirka,
                        priemerna_sirka_pasma: najdi(&a, "AVERAGE-BANDWIDTH").and_then(cele),
                        kodeky: najdi(&a, "CODECS")
                            .map(|v| {
                                v.split(',').map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect()
                            })
                            .unwrap_or_default(),
                        rozlisenie,
                        snimkova_frekvencia: najdi(&a, "FRAME-RATE")
                            .and_then(|v| v.parse::<f64>().ok())
                            .filter(|f| f.is_finite() && *f > 0.0),
                        zvuk: najdi(&a, "AUDIO").map(|v| v.to_string()),
                        video: najdi(&a, "VIDEO").map(|v| v.to_string()),
                        titulky: najdi(&a, "SUBTITLES").map(|v| v.to_string()),
                        len_kluce: iframe,
                    };
                    if varianty.len() >= NAJVIAC_VARIANTOV {
                        return Err(Chyba::Limit("HLS: priveľa variantov".into()));
                    }
                    if iframe {
                        let adresa =
                            uplna(najdi(&a, "URI").ok_or_else(|| chyba("EXT-X-I-FRAME-STREAM-INF bez URI"))?);
                        varianty.push(Variant { adresa, ..variant });
                    } else {
                        caka_variant = Some(variant);
                    }
                }
                "EXT-X-SESSION-DATA" | "EXT-X-SESSION-KEY" => ma_hlavne = true,
                _ => {} // neznáma značka (§6.3.1)
            }
            if ma_segmentove && ma_hlavne {
                return Err(chyba("značky segmentov aj hlavného zoznamu v jednom zozname (RFC 8216 §4.3.2)"));
            }
            continue;
        }
        // riadok s adresou
        if let Some(mut v) = caka_variant.take() {
            v.adresa = uplna(r);
            varianty.push(v);
            continue;
        }
        let Some((trvanie_ns, nazov)) = extinf.take() else {
            return Err(chyba(format!("adresa bez EXTINF: {:.60}", odkaz::bez_hesla(r))));
        };
        if segmenty.len() >= NAJVIAC_SEGMENTOV {
            return Err(Chyba::Limit(format!("HLS: viac ako {NAJVIAC_SEGMENTOV} segmentov")));
        }
        let adresa = uplna(r);
        let rozsah = match byterange.take() {
            Some((n, Some(o))) => Some((n, o)),
            Some((n, None)) => match &posledny_usek {
                Some((a, k)) if *a == adresa => Some((n, *k)),
                _ if zhovievavo => Some((n, 0)),
                _ => {
                    return Err(chyba("EXT-X-BYTERANGE bez posunu bez predošlého úseku (RFC 8216 §4.3.2.2)"));
                }
            },
            None => None,
        };
        posledny_usek = rozsah.map(|(n, o)| (adresa.clone(), o.saturating_add(n)));
        if nespojitost {
            pocet_nesp += 1;
        }
        let cislo = prve_cislo.unwrap_or(0).saturating_add(segmenty.len() as u64);
        segmenty.push(Segment {
            cislo,
            cislo_nespojitosti: prve_nesp.unwrap_or(0).saturating_add(pocet_nesp),
            adresa,
            trvanie_ns,
            nazov,
            rozsah,
            nespojitost: std::mem::take(&mut nespojitost),
            sifrovanie: sifrovanie.clone(),
            inicializacia: inicializacia.clone(),
            cas_programu: cas_programu.take(),
        });
    }
    let verzia = verzia.unwrap_or(1);
    if ma_hlavne || (!ma_segmentove && ciel.is_none() && !varianty.is_empty()) {
        if caka_variant.is_some() {
            return Err(chyba("EXT-X-STREAM-INF bez adresy (RFC 8216 §4.3.4.2)"));
        }
        return Ok(Hls::Hlavny(HlavnyZoznam {
            verzia,
            varianty,
            vydania,
            nezavisle_segmenty: nezavisle,
            zaciatok: start,
        }));
    }
    let ciel = match ciel {
        Some(c) => c,
        // H408b: bez značky sa vezme najdlhší segment zaokrúhlený nahor (aspoň 1 s)
        None if zhovievavo && !segmenty.is_empty() => {
            segmenty.iter().map(|s| s.trvanie_ns).max().unwrap_or(0).div_ceil(1_000_000_000).max(1)
        }
        None => return Err(chyba("mediálny zoznam bez EXT-X-TARGETDURATION (RFC 8216 §4.3.3.1)")),
    };
    Ok(Hls::Medialny(MedialnyZoznam {
        verzia,
        cielove_trvanie_s: ciel,
        prve_cislo: prve_cislo.unwrap_or(0),
        prve_cislo_nespojitosti: prve_nesp.unwrap_or(0),
        koniec,
        typ,
        len_kluce,
        nezavisle_segmenty: nezavisle,
        zaciatok: start,
        segmenty,
    }))
}

/// Výsledok spracovania znova načítaného mediálneho zoznamu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aktualizacia {
    /// Nové segmenty na stiahnutie, v poradí (§6.3.5).
    pub nove: Vec<Segment>,
    /// Za koľko ns od **začiatku** tohto načítania zoznam načítať znova (§6.3.4); `None` = už netreba.
    pub znova_o_ns: Option<u64>,
    /// Zoznam sa od minulého načítania nezmenil.
    pub nezmeneny: bool,
    /// Segmenty, ktoré zo zoznamu zmizli skôr, ako sme ich stiahli (prehrávanie zaostalo) – medzera v prúde.
    pub preskocenych: u64,
    /// Segmenty s rovnakým číslom, ale inou adresou ako predtým (§6.3.4: „SHOULD halt playback“).
    pub nesulad: u64,
}

/// Sledovanie živého mediálneho zoznamu (RFC 8216 §6.3.3–§6.3.5): pamätá si posledný stiahnutý segment
/// a adresy posledných segmentov podľa čísla.
#[derive(Debug, Clone, Default)]
pub struct SledovanieHls {
    posledne: Option<u64>,
    odtlacok: Option<(u64, usize, String, bool)>,
    adresy: VecDeque<(u64, String)>,
}

impl SledovanieHls {
    pub fn nove() -> SledovanieHls {
        SledovanieHls::default()
    }

    /// Číslo posledného segmentu odovzdaného na stiahnutie.
    pub fn posledny_segment(&self) -> Option<u64> {
        self.posledne
    }

    /// Spracuje práve načítaný zoznam.
    pub fn spracuj(&mut self, z: &MedialnyZoznam) -> Aktualizacia {
        let odtlacok = (
            z.prve_cislo,
            z.segmenty.len(),
            z.segmenty.last().map(|s| s.adresa.clone()).unwrap_or_default(),
            z.koniec,
        );
        let nezmeneny = self.odtlacok.as_ref() == Some(&odtlacok);
        self.odtlacok = Some(odtlacok);
        let mut nesulad = 0;
        for s in &z.segmenty {
            if let Some((_, a)) = self.adresy.iter().find(|(c, _)| *c == s.cislo)
                && *a != s.adresa
            {
                nesulad += 1;
            }
        }
        let mut preskocenych = 0;
        let od = match self.posledne {
            None => z.prvy_segment(),
            Some(p) => {
                let dalsie = p.saturating_add(1);
                if dalsie < z.prve_cislo {
                    preskocenych = z.prve_cislo - dalsie;
                }
                z.segmenty.iter().position(|s| s.cislo >= dalsie).unwrap_or(z.segmenty.len())
            }
        };
        let nove: Vec<Segment> = z.segmenty.get(od..).unwrap_or_default().to_vec();
        if let Some(s) = nove.last() {
            self.posledne = Some(s.cislo);
        }
        for s in &z.segmenty {
            if !self.adresy.iter().any(|(c, _)| *c == s.cislo) {
                self.adresy.push_back((s.cislo, s.adresa.clone()));
            }
        }
        while self.adresy.len() > 2 * z.segmenty.len().max(16) {
            self.adresy.pop_front();
        }
        let ciel_ns = z.cielove_trvanie_s.max(1).saturating_mul(1_000_000_000);
        let znova_o_ns = z.zivy().then_some(if nezmeneny { ciel_ns / 2 } else { ciel_ns });
        Aktualizacia { nove, znova_o_ns, nezmeneny, preskocenych, nesulad }
    }
}

/// Čo krabička vie prehrať – na výber variantu.
#[derive(Debug, Clone, Default)]
pub struct MoznostiPrehravania {
    /// Rozlíšenie obrazovky (šírka, výška) – vyšší variant nemá zmysel (chladnejšie, menej siete).
    pub najvacsie_rozlisenie: Option<(u32, u32)>,
    /// Najvyšší tok siete (b/s), ak je známy.
    pub najvacsia_sirka_pasma: Option<u64>,
    /// Kodeky, ktoré krabička vie (hardvérový dekodér, vlastné dekodéry zvuku, priechod do televízora).
    pub kodeky: Vec<crate::stopa::Kodek>,
}

/// Kodek z identifikátora RFC 6381 (pole `CODECS`); neznámy → `None`.
pub fn kodek_rfc6381(id: &str) -> Option<crate::stopa::Kodek> {
    use crate::stopa::Kodek;
    let (zaklad, zvysok) = id.split_once('.').unwrap_or((id, ""));
    Some(match zaklad {
        "avc1" | "avc3" => Kodek::H264,
        "hvc1" | "hev1" => Kodek::Hevc,
        "av01" => Kodek::Av1,
        "vp09" => Kodek::Vp9,
        "vp08" => Kodek::Vp8,
        "mp4v" if zvysok.starts_with("20") => Kodek::Mpeg4Cast2,
        "mp4v" => Kodek::Mpeg2Video,
        "ac-3" => Kodek::Ac3,
        "ec-3" => Kodek::Eac3,
        "opus" | "Opus" => Kodek::Opus,
        "fLaC" | "flac" => Kodek::Flac,
        "mp4a" => match zvysok {
            // ObjectTypeIndication 0x40 = MPEG-4 audio (AAC …; 40.34 = MP3), 0x69/0x6B = MPEG-2/1 audio
            z if z.starts_with("40.34") => Kodek::MpegAudio { vrstva: 3 },
            z if z.starts_with("40") || z.starts_with("66") || z.starts_with("67") || z.starts_with("68") => {
                Kodek::Aac
            }
            "69" | "6B" | "6b" => Kodek::MpegAudio { vrstva: 3 },
            _ => return None,
        },
        _ => return None,
    })
}

/// Vyberie variant na prehrávanie: len bežné varianty (nie I-snímkové), všetky uvedené kodeky musia byť medzi
/// schopnosťami (bez `CODECS` sa predpokladá, že áno), rozlíšenie a tok v hraniciach; z vyhovujúcich najvyššie
/// rozlíšenie, pri rovnakom najvyšší tok. Ak nevyhovuje nič, najnižší tok (lepšie niečo ako nič).
pub fn vyber_variant(h: &HlavnyZoznam, m: &MoznostiPrehravania) -> Option<usize> {
    let bezne: Vec<usize> = (0..h.varianty.len()).filter(|&i| !h.varianty[i].len_kluce).collect();
    let vie = |v: &Variant| {
        v.kodeky.iter().all(|k| kodek_rfc6381(k).is_some_and(|k| m.kodeky.contains(&k)))
            && m.najvacsie_rozlisenie.is_none_or(|(s, w)| v.rozlisenie.is_none_or(|(a, b)| a <= s && b <= w))
            && m.najvacsia_sirka_pasma.is_none_or(|t| v.sirka_pasma <= t)
    };
    let plocha = |v: &Variant| v.rozlisenie.map_or(0u64, |(a, b)| u64::from(a) * u64::from(b));
    bezne
        .iter()
        .copied()
        .filter(|&i| vie(&h.varianty[i]))
        .max_by_key(|&i| (plocha(&h.varianty[i]), h.varianty[i].sirka_pasma))
        .or_else(|| bezne.iter().copied().min_by_key(|&i| h.varianty[i].sirka_pasma))
}

// ------------------------------------------------------------------ H408: variant pre film bez servera

/// **H408:** najväčší obraz jedného kodeku, ktorý krabička dekóduje (hardvér podľa V4L2, inak vlastný softvérový
/// dekodér – profil krabičky).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HranicaObrazu {
    pub kodek: crate::stopa::Kodek,
    pub sirka: u32,
    pub vyska: u32,
    /// najviac bitov na vzorku (8; 10 pri HEVC Main 10)
    pub bitov: u8,
}

/// **H408 – hranice výberu variantu pre film bez servera** (film a diel IPTV): server plán nedáva, variant vyberá
/// prehrávač sám ([`vyber_variant_filmu`]). Živé stanice ostávajú pri [`vyber_variant`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HraniceFilmu {
    /// dekodéry obrazu krabičky – kodek, najväčšie rozmery a bitová hĺbka
    pub obraz: Vec<HranicaObrazu>,
    /// kodeky zvuku, ktoré krabička prehrá (vlastné dekodéry)
    pub zvuk: Vec<crate::stopa::Kodek>,
    /// strop rozlíšenia podľa voľby používateľa „Kvalita filmov“: Full HD 1920 × 1080 (predvolené) alebo 4K
    /// 3840 × 2160
    pub strop: (u32, u32),
}

/// **H408:** kodek obrazu a bitová hĺbka, ktorú jeho profil žiada, z identifikátora RFC 6381 (pole `CODECS`).
/// - `avc1.PPCCLL` / `avc3.…` (RFC 6381 §3.3: `profile_idc`, príznaky obmedzení a `level_idc` šestnástkovo; staršie
///   zoznamy aj desiatkovo `avc1.66.30`): Baseline 66, Main 77, Extended 88, High 100 = 8 b; High 10 (110) = 10 b;
///   High 4:2:2 (122), High 4:4:4 (244, 44) = [`MIMO_PROFILU`].
/// - `hvc1.[A-C]P.…` / `hev1.…` (ISO/IEC 14496-15 príloha E: `general_profile_space` písmenom a
///   `general_profile_idc` desiatkovo): Main 1 a Main Still Picture 3 = 8 b; Main 10 (2) = 10 b; ostatné (rozšírenia
///   rozsahu 4:2:2, 4:4:4, 12 b …) = [`MIMO_PROFILU`].
///
/// Profil, ktorý sa nedá prečítať, sa berie ako 8 b (bežný prípad). `None` = nie je to H.264 ani HEVC.
pub fn naroky_obrazu(id: &str) -> Option<(crate::stopa::Kodek, u8)> {
    use crate::stopa::Kodek;
    let mut casti = id.trim().split('.');
    let zaklad = casti.next()?;
    let prva = casti.next().unwrap_or("");
    match zaklad {
        "avc1" | "avc3" => {
            let sestnastkovo =
                (prva.len() == 6 && prva.bytes().all(|b| b.is_ascii_hexdigit())).then(|| &prva[..2]);
            let profil = match sestnastkovo {
                Some(p) => u8::from_str_radix(p, 16).ok(),
                None => prva.parse::<u8>().ok(),
            };
            let bitov = match profil {
                Some(110) => 10,
                Some(122 | 244 | 44) => MIMO_PROFILU,
                _ => 8,
            };
            Some((Kodek::H264, bitov))
        }
        "hvc1" | "hev1" => {
            let profil = prva.trim_start_matches(['A', 'B', 'C']).parse::<u8>().ok();
            let bitov = match profil {
                Some(2) => 10,
                Some(1 | 3) | None => 8,
                Some(_) => MIMO_PROFILU,
            };
            Some((Kodek::Hevc, bitov))
        }
        _ => None,
    }
}

/// **H408:** „bitová hĺbka“ profilu, ktorý dekodéry krabičiek nevedia (4:2:2, 4:4:4, 12 bitov) – nad každou hranicou.
pub const MIMO_PROFILU: u8 = u8::MAX;

/// **H408:** prečo [`vyber_variant_filmu`] vybral tento variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DovodVariantu {
    /// najvyšší variant, ktorý krabička dekóduje, v strope rozlíšenia
    VHraniciach,
    /// žiadny variant v hraniciach – najmenší obraz s kodekmi, ktoré krabička vie
    NadHranicou,
    /// kodeky žiadneho variantu krabička nevie – najnižší tok (lepšie niečo ako nič)
    NajnizsiTok,
}

impl DovodVariantu {
    /// Slovo do denníka (`dovod=…`).
    pub fn slovo(self) -> &'static str {
        match self {
            DovodVariantu::VHraniciach => "v_hraniciach",
            DovodVariantu::NadHranicou => "nad_hranicou",
            DovodVariantu::NajnizsiTok => "najnizsi_tok",
        }
    }
}

/// Rozmer zaokrúhlený nahor na násobok 16 – zoznamy uvádzajú aj kódovaný rozmer (1920 × 1088 pri filme 1080p).
fn na_makrobloky(x: u32) -> u32 {
    x.div_ceil(16).saturating_mul(16)
}

/// **H408 – variant pre film bez servera:** z bežných variantov (nie I-snímkových) **najvyšší, ktorý krabička
/// dekóduje** – všetky kodeky z `CODECS` pozná ([`naroky_obrazu`], [`kodek_rfc6381`]) a obraz je v hranici svojho
/// kodeku aj v strope voľby používateľa; pri rovnakom rozlíšení vyšší `BANDWIDTH`. Variant bez `CODECS` sa berie
/// ako prehrateľný (zoznam to nehovorí), variant len so zvukom (všetky kodeky zvukové, bez `RESOLUTION`) sa pre film
/// neberie, kým je iný. Keď v hraniciach nie je nič: najmenší obraz s kodekmi, ktoré krabička vie
/// ([`DovodVariantu::NadHranicou`]), inak najnižší tok ([`DovodVariantu::NajnizsiTok`]).
///
/// Dôvod zmeny (X96 24. 12.: film IPTV hral 1280 × 720, hoci poskytovateľ dáva vyššiu kvalitu): [`vyber_variant`]
/// bez zoznamu kodekov krabičky nepozná žiadny variant s `CODECS` a vráti najnižší tok.
pub fn vyber_variant_filmu(h: &HlavnyZoznam, m: &HraniceFilmu) -> Option<(usize, DovodVariantu)> {
    let bezne: Vec<usize> = (0..h.varianty.len()).filter(|&i| !h.varianty[i].len_kluce).collect();
    let obrazove = |v: &Variant| -> Vec<(crate::stopa::Kodek, u8)> {
        v.kodeky.iter().filter_map(|k| naroky_obrazu(k)).collect()
    };
    // variant má obraz: uvádza rozlíšenie, kodek obrazu, alebo o kodekoch nehovorí nič
    let s_obrazom = |v: &Variant| {
        v.rozlisenie.is_some()
            || v.kodeky.is_empty()
            || v.kodeky
                .iter()
                .any(|k| kodek_rfc6381(k).is_none_or(|k| k.druh() == crate::stopa::DruhStopy::Video))
    };
    let hranica = |k: &crate::stopa::Kodek| m.obraz.iter().find(|x| x.kodek == *k);
    // kodeky variantu krabička vie (obraz s bitovou hĺbkou profilu, zvuk vlastným dekodérom)
    let dekoduje = |v: &Variant| {
        v.kodeky.iter().all(|k| match naroky_obrazu(k) {
            Some((kodek, bitov)) => hranica(&kodek).is_some_and(|x| bitov <= x.bitov),
            None => kodek_rfc6381(k).is_some_and(|k| m.zvuk.contains(&k)),
        })
    };
    // rozmery v strope voľby a v hranici každého kodeku obrazu variantu (bez `CODECS`: v najväčšej hranici)
    let v_rozmeroch = |v: &Variant| {
        let Some((s, w)) = v.rozlisenie else { return true };
        let vojde = |a: u32, b: u32| s <= na_makrobloky(a) && w <= na_makrobloky(b);
        let kodeky = obrazove(v);
        let dekoder = if kodeky.is_empty() {
            m.obraz.is_empty() || m.obraz.iter().any(|x| vojde(x.sirka, x.vyska))
        } else {
            kodeky.iter().all(|(k, _)| hranica(k).is_some_and(|x| vojde(x.sirka, x.vyska)))
        };
        dekoder && vojde(m.strop.0, m.strop.1)
    };
    let plocha = |v: &Variant| v.rozlisenie.map_or(0u64, |(a, b)| u64::from(a) * u64::from(b));
    let v = |i: usize| &h.varianty[i];
    let filmove: Vec<usize> = bezne.iter().copied().filter(|&i| s_obrazom(v(i))).collect();
    if let Some(i) = filmove
        .iter()
        .copied()
        .filter(|&i| dekoduje(v(i)) && v_rozmeroch(v(i)))
        .max_by_key(|&i| (plocha(v(i)), v(i).sirka_pasma, std::cmp::Reverse(i)))
    {
        return Some((i, DovodVariantu::VHraniciach));
    }
    if let Some(i) = filmove
        .iter()
        .copied()
        .filter(|&i| dekoduje(v(i)))
        .min_by_key(|&i| (plocha(v(i)), v(i).sirka_pasma, i))
    {
        return Some((i, DovodVariantu::NadHranicou));
    }
    let zvysok = if filmove.is_empty() { &bezne } else { &filmove };
    zvysok.iter().copied().min_by_key(|&i| (v(i).sirka_pasma, i)).map(|i| (i, DovodVariantu::NajnizsiTok))
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::stopa::Kodek;

    fn medialny(t: &str) -> MedialnyZoznam {
        match rozober(t, "https://cdn.priklad.sk/k/zoznam.m3u8").unwrap() {
            Hls::Medialny(m) => m,
            Hls::Hlavny(_) => panic!("hlavný"),
        }
    }

    fn hlavny(t: &str) -> HlavnyZoznam {
        match rozober(t, "http://example.com/master.m3u8").unwrap() {
            Hls::Hlavny(h) => h,
            Hls::Medialny(_) => panic!("mediálny"),
        }
    }

    /// RFC 8216 §8.1 – jednoduchý mediálny zoznam.
    #[test]
    fn rfc8216_8_1() {
        let m = medialny(
            "#EXTM3U\n#EXT-X-TARGETDURATION:10\n#EXT-X-VERSION:3\n#EXTINF:9.009,\nhttp://media.example.com/first.ts\n\
             #EXTINF:9.009,\nhttp://media.example.com/second.ts\n#EXTINF:3.003,\nhttp://media.example.com/third.ts\n\
             #EXT-X-ENDLIST\n",
        );
        assert_eq!((m.verzia, m.cielove_trvanie_s, m.prve_cislo, m.koniec), (3, 10, 0, true));
        assert_eq!(m.segmenty.len(), 3);
        assert_eq!(m.segmenty[1].adresa, "http://media.example.com/second.ts");
        assert_eq!(m.segmenty[2].cislo, 2);
        assert_eq!(m.trvanie_ns(), 21_021_000_000);
        assert!(!m.zivy());
        assert_eq!(m.prvy_segment(), 0);
    }

    /// RFC 8216 §8.2 – živý zoznam; §6.3.3 – začiatok aspoň 3 cieľové trvania pred koncom.
    #[test]
    fn rfc8216_8_2_zivy() {
        let t = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:8\n#EXT-X-MEDIA-SEQUENCE:2680\n\n#EXTINF:7.975,\n\
                 https://priv.example.com/fileSequence2680.ts\n#EXTINF:7.941,\nhttps://priv.example.com/fileSequence2681.ts\n\
                 #EXTINF:7.975,\nhttps://priv.example.com/fileSequence2682.ts\n";
        let m = medialny(t);
        assert!(m.zivy());
        assert_eq!(m.segmenty.iter().map(|s| s.cislo).collect::<Vec<_>>(), [2680, 2681, 2682]);
        // 3 × 8 s = 24 s; zoznam má 23,891 s → nič nezačína dosť ďaleko od konca → prvý
        assert_eq!(m.prvy_segment(), 0);
        let mut s = SledovanieHls::nove();
        let a = s.spracuj(&m);
        assert_eq!(a.nove.len(), 3);
        assert_eq!(a.znova_o_ns, Some(8_000_000_000));
        // znova to isté → nezmenený, nič nové, polovica cieľového trvania
        let b = s.spracuj(&m);
        assert!(b.nezmeneny && b.nove.is_empty());
        assert_eq!(b.znova_o_ns, Some(4_000_000_000));
        // posunutý zoznam – 2681..2684 → nové 2683, 2684
        let t2 = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:8\n#EXT-X-MEDIA-SEQUENCE:2681\n#EXTINF:7.941,\n\
                  https://priv.example.com/fileSequence2681.ts\n#EXTINF:7.975,\nhttps://priv.example.com/fileSequence2682.ts\n\
                  #EXTINF:8,\nhttps://priv.example.com/fileSequence2683.ts\n#EXTINF:8,\nhttps://priv.example.com/fileSequence2684.ts\n";
        let c = s.spracuj(&medialny(t2));
        assert_eq!(c.nove.iter().map(|s| s.cislo).collect::<Vec<_>>(), [2683, 2684]);
        assert_eq!((c.preskocenych, c.nesulad, c.nezmeneny), (0, 0, false));
        // zaostali sme: zoznam začína až 2690 → preskočené 2685..2689
        let t3 = "#EXTM3U\n#EXT-X-TARGETDURATION:8\n#EXT-X-MEDIA-SEQUENCE:2690\n#EXTINF:8,\nx2690.ts\n";
        let d = s.spracuj(&medialny(t3));
        assert_eq!((d.preskocenych, d.nove.len()), (5, 1));
    }

    #[test]
    fn zaciatok_zivy_tri_ciele_od_konca() {
        let mut t = String::from("#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXT-X-MEDIA-SEQUENCE:100\n");
        for i in 0..10 {
            t.push_str(&format!("#EXTINF:4.0,\ns{i}.ts\n"));
        }
        let m = medialny(&t);
        // posledné tri segmenty = 12 s = 3 × 4 s → začne sa segmentom 7
        assert_eq!(m.prvy_segment(), 7);
        let m2 = medialny(&format!("{t}#EXT-X-START:TIME-OFFSET=-20.5,PRECISE=YES\n"));
        assert_eq!(m2.zaciatok, Some(Zaciatok { posun_ns: -20_500_000_000, presne: true }));
        // 40 s − 20,5 s = 19,5 s → segment 4
        assert_eq!(m2.prvy_segment(), 4);
    }

    /// RFC 8216 §8.3 – šifrované segmenty (AES-128).
    #[test]
    fn rfc8216_8_3_sifrovanie() {
        let m = medialny(
            "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-MEDIA-SEQUENCE:7794\n#EXT-X-TARGETDURATION:15\n\
             #EXT-X-KEY:METHOD=AES-128,URI=\"https://priv.example.com/key.php?r=52\"\n#EXTINF:2.833,\n\
             http://media.example.com/fileSequence52-A.ts\n#EXTINF:15.0,\nhttp://media.example.com/fileSequence52-B.ts\n\
             #EXTINF:13.333,\nhttp://media.example.com/fileSequence52-C.ts\n\
             #EXT-X-KEY:METHOD=AES-128,URI=\"https://priv.example.com/key.php?r=53\"\n#EXTINF:15.0,\n\
             http://media.example.com/fileSequence53-A.ts\n",
        );
        assert_eq!(m.segmenty.len(), 4);
        let k = |i: usize| match &m.segmenty[i].sifrovanie {
            Some(Sifrovanie::Aes128 { adresa, iv: None, format }) if format == "identity" => adresa.clone(),
            x => panic!("{x:?}"),
        };
        assert_eq!(k(2), "https://priv.example.com/key.php?r=52");
        assert_eq!(k(3), "https://priv.example.com/key.php?r=53");
        assert_eq!(m.segmenty[0].trvanie_ns, 2_833_000_000);
    }

    /// RFC 8216 §8.4 a §8.5 – hlavný zoznam, aj s I-snímkovými variantmi.
    #[test]
    fn rfc8216_8_4_a_8_5() {
        let h = hlavny(
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1280000,AVERAGE-BANDWIDTH=1000000\nhttp://example.com/low.m3u8\n\
             #EXT-X-STREAM-INF:BANDWIDTH=2560000,AVERAGE-BANDWIDTH=2000000\nhttp://example.com/mid.m3u8\n\
             #EXT-X-STREAM-INF:BANDWIDTH=7680000,AVERAGE-BANDWIDTH=6000000\nhttp://example.com/hi.m3u8\n\
             #EXT-X-STREAM-INF:BANDWIDTH=65000,CODECS=\"mp4a.40.5\"\nhttp://example.com/audio-only.m3u8\n",
        );
        assert_eq!(h.varianty.len(), 4);
        assert_eq!(h.varianty[2].sirka_pasma, 7_680_000);
        assert_eq!(h.varianty[0].priemerna_sirka_pasma, Some(1_000_000));
        assert_eq!(h.varianty[3].kodeky, ["mp4a.40.5"]);
        let h = hlavny(
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1280000\nlow/audio-video.m3u8\n\
             #EXT-X-I-FRAME-STREAM-INF:BANDWIDTH=86000,URI=\"low/iframe.m3u8\"\n#EXT-X-STREAM-INF:BANDWIDTH=2560000\n\
             mid/audio-video.m3u8\n#EXT-X-I-FRAME-STREAM-INF:BANDWIDTH=150000,URI=\"mid/iframe.m3u8\"\n\
             #EXT-X-STREAM-INF:BANDWIDTH=7680000\nhi/audio-video.m3u8\n\
             #EXT-X-I-FRAME-STREAM-INF:BANDWIDTH=550000,URI=\"hi/iframe.m3u8\"\n\
             #EXT-X-STREAM-INF:BANDWIDTH=65000,CODECS=\"mp4a.40.5\"\naudio-only.m3u8\n",
        );
        assert_eq!(h.varianty.len(), 7);
        assert!(h.varianty[1].len_kluce);
        assert_eq!(h.varianty[1].adresa, "http://example.com/low/iframe.m3u8");
        assert_eq!(h.varianty[2].adresa, "http://example.com/mid/audio-video.m3u8");
        // bez obmedzení: najvyšší tok (rozlíšenie neuvedené), I-snímkové nie, AAC krabička nevie → hi
        let m = MoznostiPrehravania { kodeky: vec![Kodek::H264], ..Default::default() };
        assert_eq!(vyber_variant(&h, &m), Some(4));
        let m = MoznostiPrehravania { najvacsia_sirka_pasma: Some(3_000_000), ..m };
        assert_eq!(vyber_variant(&h, &m), Some(2));
    }

    /// RFC 8216 §8.6 – alternatívny zvuk (CODECS skrátené ako v norme).
    #[test]
    fn rfc8216_8_6_alternativny_zvuk() {
        let h = hlavny(
            "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",NAME=\"English\",DEFAULT=YES,AUTOSELECT=YES,LANGUAGE=\"en\",\
             URI=\"main/english-audio.m3u8\"\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",NAME=\"Deutsch\",DEFAULT=NO,\
             AUTOSELECT=YES,LANGUAGE=\"de\",URI=\"main/german-audio.m3u8\"\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",\
             NAME=\"Commentary\",DEFAULT=NO,AUTOSELECT=NO,LANGUAGE=\"en\",URI=\"commentary/audio-only.m3u8\"\n\
             #EXT-X-STREAM-INF:BANDWIDTH=1280000,CODECS=\"...\",AUDIO=\"aac\"\nlow/video-only.m3u8\n\
             #EXT-X-STREAM-INF:BANDWIDTH=65000,CODECS=\"mp4a.40.5\",AUDIO=\"aac\"\nmain/english-audio.m3u8\n",
        );
        assert_eq!(h.vydania.len(), 3);
        assert_eq!(h.vydania[1].meno, "Deutsch");
        assert_eq!(h.vydania[1].jazyk.as_deref(), Some("de"));
        assert!(h.vydania[0].predvolene && h.vydania[0].automaticky && !h.vydania[2].automaticky);
        assert_eq!(h.vydania[2].adresa.as_deref(), Some("http://example.com/commentary/audio-only.m3u8"));
        assert_eq!(h.varianty[0].zvuk.as_deref(), Some("aac"));
    }

    /// **H450:** titulky (`TYPE=SUBTITLES`) – `FORCED=YES`, `CHARACTERISTICS`, skupina variantu; `FORCED` pri zvuku
    /// sa nepočíta (atribút patrí len titulkom, §4.3.4.1).
    #[test]
    fn h450_titulky_forced() {
        let h = hlavny(
            "#EXTM3U\n#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"t\",NAME=\"Čeština\",LANGUAGE=\"cs\",DEFAULT=NO,\
             AUTOSELECT=YES,URI=\"tit/cs.m3u8\"\n#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"t\",NAME=\"Čeština (vynútené)\",\
             LANGUAGE=\"cs\",FORCED=YES,AUTOSELECT=YES,URI=\"tit/csf.m3u8\"\n#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"t\",\
             NAME=\"English SDH\",LANGUAGE=\"en\",CHARACTERISTICS=\"public.accessibility.describes-music-and-sound\",\
             URI=\"tit/en.vtt\"\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"x\",FORCED=YES,URI=\"a.m3u8\"\n\
             #EXT-X-STREAM-INF:BANDWIDTH=1280000,AUDIO=\"a\",SUBTITLES=\"t\"\nv.m3u8\n",
        );
        assert_eq!(h.vydania.len(), 4);
        assert!(h.vydania.iter().take(3).all(|v| v.druh == DruhVydania::Titulky && v.skupina == "t"));
        assert_eq!(
            (h.vydania[0].vynutene, h.vydania[1].vynutene, h.vydania[2].vynutene),
            (false, true, false)
        );
        assert!(!h.vydania[3].vynutene, "FORCED pri zvuku neplatí");
        assert_eq!(
            h.vydania[2].charakteristiky.as_deref(),
            Some("public.accessibility.describes-music-and-sound")
        );
        assert_eq!(h.vydania[2].adresa.as_deref(), Some("http://example.com/tit/en.vtt"));
        assert_eq!(h.varianty[0].titulky.as_deref(), Some("t"));
    }

    #[test]
    fn vyber_podla_obrazovky_a_kodekov() {
        let h = hlavny(
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=960x540,CODECS=\"avc1.4d401f,mp4a.40.2\"\nsd.m3u8\n\
             #EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1920x1080,CODECS=\"avc1.640028,mp4a.40.2\",FRAME-RATE=50.000\n\
             fhd.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=12000000,RESOLUTION=3840x2160,CODECS=\"hvc1.2.4.L153.B0,ac-3\"\nuhd.m3u8\n",
        );
        assert_eq!(h.varianty[1].snimkova_frekvencia, Some(50.0));
        let full_hd = MoznostiPrehravania {
            najvacsie_rozlisenie: Some((1920, 1080)),
            kodeky: vec![Kodek::H264, Kodek::Hevc, Kodek::Aac, Kodek::Ac3],
            ..Default::default()
        };
        assert_eq!(vyber_variant(&h, &full_hd), Some(1));
        let uhd = MoznostiPrehravania { najvacsie_rozlisenie: Some((3840, 2160)), ..full_hd.clone() };
        assert_eq!(vyber_variant(&h, &uhd), Some(2));
        // bez AAC: žiadny H.264 variant; 4K s AC-3 sa na Full HD nezmestí → najnižší tok
        let bez_aac = MoznostiPrehravania { kodeky: vec![Kodek::H264, Kodek::Hevc, Kodek::Ac3], ..full_hd };
        assert_eq!(vyber_variant(&h, &bez_aac), Some(0));
        assert_eq!(kodek_rfc6381("mp4a.40.34"), Some(Kodek::MpegAudio { vrstva: 3 }));
        assert_eq!(kodek_rfc6381("ec-3"), Some(Kodek::Eac3));
        assert_eq!(kodek_rfc6381("xyz1"), None);
    }

    /// Hlavný zoznam filmu: 480p, 720p, 1080p (H.264) a 2160p (HEVC Main 10), I-snímkový variant a variant len so
    /// zvukom – poradie zámerne pomiešané.
    const FILM: &str = "#EXTM3U\n\
        #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",NAME=\"Cesky\",LANGUAGE=\"cs\",DEFAULT=YES,URI=\"cs.m3u8\"\n\
        #EXT-X-STREAM-INF:BANDWIDTH=2800000,RESOLUTION=1280x720,CODECS=\"avc1.64001f,mp4a.40.2\",AUDIO=\"aac\"\n720.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=1200000,RESOLUTION=854x480,CODECS=\"avc1.4d401e,mp4a.40.2\",AUDIO=\"aac\"\n480.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=18000000,RESOLUTION=3840x2160,CODECS=\"hvc1.2.4.L150.B0,mp4a.40.2\",AUDIO=\"aac\"\n2160.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1920x1080,CODECS=\"avc1.640028,mp4a.40.2\",AUDIO=\"aac\"\n1080a.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=6500000,RESOLUTION=1920x1080,CODECS=\"avc1.640028,mp4a.40.2\",AUDIO=\"aac\"\n1080b.m3u8\n\
        #EXT-X-I-FRAME-STREAM-INF:BANDWIDTH=90000,RESOLUTION=1920x1080,CODECS=\"avc1.640028\",URI=\"i.m3u8\"\n\
        #EXT-X-STREAM-INF:BANDWIDTH=130000,CODECS=\"mp4a.40.2\",AUDIO=\"aac\"\nzvuk.m3u8\n";

    fn hranice(strop: (u32, u32), hevc: Option<(u32, u32, u8)>) -> HraniceFilmu {
        let mut obraz = vec![HranicaObrazu { kodek: Kodek::H264, sirka: 1920, vyska: 1080, bitov: 8 }];
        if let Some((sirka, vyska, bitov)) = hevc {
            obraz.push(HranicaObrazu { kodek: Kodek::Hevc, sirka, vyska, bitov });
        }
        HraniceFilmu { obraz, zvuk: vec![Kodek::Aac, Kodek::Ac3], strop }
    }

    /// **H408 (X96 24. 12.: film IPTV hral 1280 × 720, hoci zoznam má viac):** výber pre film – predvolené Full HD
    /// vyberie 1080p s vyšším tokom zo 480/720/1080/2160; 4K zapnuté vyberie 2160p, ak ho dekodér vie (HEVC do 4K
    /// s Main 10), inak 1080p. Doterajší výber bez zoznamu kodekov (živé stanice) dáva najnižší tok – ostáva.
    #[test]
    fn h408_variant_filmu_fhd_a_4k() {
        let h = hlavny(FILM);
        let adresa = |v: Option<(usize, DovodVariantu)>| {
            let (i, d) = v.unwrap();
            (h.varianty[i].adresa.rsplit('/').next().unwrap().to_string(), d)
        };
        let v = DovodVariantu::VHraniciach;
        // predvolené Full HD: dekodér HEVC 4K je, strop voľby 1080p
        let fhd = hranice((1920, 1080), Some((3840, 2160, 10)));
        assert_eq!(adresa(vyber_variant_filmu(&h, &fhd)), ("1080b.m3u8".into(), v));
        // 4K zapnuté a dekodér ho vie
        let uhd = hranice((3840, 2160), Some((3840, 2160, 10)));
        assert_eq!(adresa(vyber_variant_filmu(&h, &uhd)), ("2160.m3u8".into(), v));
        // 4K zapnuté, dekodér HEVC len do 1080p / len 8 bitov (Main 10 nie) / HEVC vôbec → 1080p
        for hevc in [Some((1920, 1080, 10)), Some((3840, 2160, 8)), None] {
            let m = hranice((3840, 2160), hevc);
            assert_eq!(adresa(vyber_variant_filmu(&h, &m)), ("1080b.m3u8".into(), v), "{hevc:?}");
        }
        // doterajší výber (živé stanice, bez zoznamu kodekov): najnižší tok – variant len so zvukom
        let i = vyber_variant(&h, &MoznostiPrehravania::default()).unwrap();
        assert_eq!(h.varianty[i].adresa, "http://example.com/zvuk.m3u8");
    }

    /// H408: hranice – kódovaný rozmer 1920 × 1088 je 1080p; nič v hraniciach → najmenší obraz so známymi kodekmi;
    /// neznáme kodeky → najnižší tok s obrazom (nie variant len so zvukom); zoznam bez `CODECS` a `RESOLUTION` →
    /// najvyšší tok; profily mimo dekodéra (High 10, 4:2:2) sa neberú.
    #[test]
    fn h408_variant_filmu_hranice_a_zalohy() {
        let fhd = hranice((1920, 1080), None);
        let vyber = |t: &str, m: &HraniceFilmu| {
            let h = hlavny(t);
            let (i, d) = vyber_variant_filmu(&h, m).unwrap();
            (h.varianty[i].adresa.rsplit('/').next().unwrap().to_string(), d.slovo())
        };
        let s = |tok: u32, rozmer: &str, kodeky: &str, meno: &str| {
            format!("#EXT-X-STREAM-INF:BANDWIDTH={tok},RESOLUTION={rozmer},CODECS=\"{kodeky}\"\n{meno}\n")
        };
        let t = format!(
            "#EXTM3U\n{}{}",
            s(3_000_000, "1280x720", "avc1.64001f,mp4a.40.2", "a"),
            s(6_000_000, "1920x1088", "avc1.640028,mp4a.40.2", "b")
        );
        assert_eq!(vyber(&t, &fhd), ("b".into(), "v_hraniciach"));
        // len 4K HEVC a 1440p H.264: nič v hraniciach → najmenší obraz, ktorého kodeky krabička vie
        let t = format!(
            "#EXTM3U\n{}{}",
            s(20_000_000, "3840x2160", "hvc1.1.6.L150.90,mp4a.40.2", "uhd"),
            s(9_000_000, "2560x1440", "avc1.640032,mp4a.40.2", "qhd")
        );
        assert_eq!(vyber(&t, &fhd), ("qhd".into(), "nad_hranicou"));
        // kodeky nevie nikto (Dolby Vision, AC-4): najnižší tok s obrazom, variant len so zvukom nie
        let t = format!(
            "#EXTM3U\n{}{}#EXT-X-STREAM-INF:BANDWIDTH=64000,CODECS=\"mp4a.40.2\"\nzvuk\n",
            s(8_000_000, "1920x1080", "dvh1.05.06,ec-3", "dv"),
            s(4_000_000, "1280x720", "avc1.64001f,ac-4.02.01.03", "ac4")
        );
        assert_eq!(vyber(&t, &fhd), ("ac4".into(), "najnizsi_tok"));
        // zoznam bez CODECS a RESOLUTION: najvyšší tok (ako doteraz)
        let t = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000\nnizky\n#EXT-X-STREAM-INF:BANDWIDTH=4000000\nvysoky\n";
        assert_eq!(vyber(t, &fhd), ("vysoky".into(), "v_hraniciach"));
        // High 10 a High 4:2:2 dekodér 8 b nevie → High 720p; HEVC Main 10 len s dekodérom 10 b
        let t = format!(
            "#EXTM3U\n{}{}{}",
            s(9_000_000, "1920x1080", "avc1.6e0028,mp4a.40.2", "hi10"),
            s(9_500_000, "1920x1080", "avc1.7a0028,mp4a.40.2", "hi422"),
            s(3_000_000, "1280x720", "avc1.64001f,mp4a.40.2", "high")
        );
        assert_eq!(vyber(&t, &fhd), ("high".into(), "v_hraniciach"));
        assert_eq!(naroky_obrazu("avc1.640028"), Some((Kodek::H264, 8)));
        assert_eq!(naroky_obrazu("avc1.66.30"), Some((Kodek::H264, 8)), "starý desiatkový tvar");
        assert_eq!(naroky_obrazu("avc3.6e0029"), Some((Kodek::H264, 10)));
        assert_eq!(naroky_obrazu("avc1.F4001F"), Some((Kodek::H264, MIMO_PROFILU)));
        assert_eq!(naroky_obrazu("hvc1.1.6.L93.B0"), Some((Kodek::Hevc, 8)));
        assert_eq!(naroky_obrazu("hev1.A2.4.H150.B0"), Some((Kodek::Hevc, 10)));
        assert_eq!(naroky_obrazu("hvc1.4.10.L120.B0"), Some((Kodek::Hevc, MIMO_PROFILU)));
        assert_eq!(naroky_obrazu("hvc1"), Some((Kodek::Hevc, 8)));
        assert_eq!(naroky_obrazu("mp4a.40.2"), None);
        // prázdny zoznam variantov
        assert_eq!(vyber_variant_filmu(&hlavny("#EXTM3U\n#EXT-X-SESSION-DATA:DATA-ID=\"x\"\n"), &fhd), None);
    }

    #[test]
    fn rozsahy_mapa_nespojitost_a_chyby() {
        let m = medialny(
            "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:6\n#EXT-X-DISCONTINUITY-SEQUENCE:3\n\
             #EXT-X-MAP:URI=\"init.mp4\",BYTERANGE=\"720@0\"\n#EXT-X-PROGRAM-DATE-TIME:2026-11-30T18:00:00.000+01:00\n\
             #EXTINF:6.006,prvý\n#EXT-X-BYTERANGE:1000@720\nvideo.mp4\n#EXTINF:6.006,\n#EXT-X-BYTERANGE:2000\nvideo.mp4\n\
             #EXT-X-DISCONTINUITY\n#EXT-X-KEY:METHOD=AES-128,URI=\"k\",IV=0x1\n#EXTINF:5,\nreklama.ts\n\
             #EXT-X-KEY:METHOD=NONE\n#EXTINF:5,\nb.ts\n#EXT-X-ENDLIST\n",
        );
        assert_eq!(m.segmenty[0].rozsah, Some((1000, 720)));
        assert_eq!(m.segmenty[1].rozsah, Some((2000, 1720)));
        assert_eq!(m.segmenty[0].nazov, "prvý");
        assert_eq!(m.segmenty[0].cas_programu.as_deref(), Some("2026-11-30T18:00:00.000+01:00"));
        assert_eq!(
            m.segmenty[0].inicializacia,
            Some(Inicializacia {
                adresa: "https://cdn.priklad.sk/k/init.mp4".into(),
                rozsah: Some((720, 0))
            })
        );
        assert_eq!(m.segmenty.iter().map(|s| s.cislo_nespojitosti).collect::<Vec<_>>(), [3, 3, 4, 4]);
        assert!(m.segmenty[2].nespojitost && !m.segmenty[3].nespojitost);
        let mut iv = [0u8; 16];
        iv[15] = 1;
        assert!(
            matches!(&m.segmenty[2].sifrovanie, Some(Sifrovanie::Aes128 { iv: Some(v), .. }) if *v == iv)
        );
        assert_eq!(m.segmenty[3].sifrovanie, None);
        let chyby = [
            "#EXT-X-TARGETDURATION:6\n#EXTINF:5,\na.ts\n", // bez EXTM3U
            "#EXTM3U\n#EXTINF:5,\na.ts\n",                 // bez TARGETDURATION
            "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:6\n", // dve verzie
            "#EXTM3U\n#EXT-X-VERSION:8\n#EXT-X-TARGETDURATION:6\n", // verzia 8
            "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-STREAM-INF:BANDWIDTH=1\nx.m3u8\n#EXTINF:5,\na.ts\n", // zmes
            "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-BYTERANGE:100\n#EXTINF:5,\na.ts\n", // úsek bez posunu
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1,BANDWIDTH=2\nx.m3u8\n",               // atribút dvakrát
            "#EXTM3U\n#EXT-X-STREAM-INF:CODECS=\"avc1\"\nx.m3u8\n",                       // bez BANDWIDTH
            "#EXTM3U\n#EXT-X-TARGETDURATION:6\na.ts\n",                                   // adresa bez EXTINF
            "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:x,\na.ts\n",                       // zlé trvanie
        ];
        for c in chyby {
            assert!(rozober(c, "").is_err(), "{c:?}");
        }
        // H408b: zhovievavý rozbor – formálne chyby, s ktorými bežné prehrávače hrajú, zoznam nezhodia …
        let Hls::Medialny(z) = rozober_zhovievavo(
            "#EXTM3U\n#EXT-X-VERSION:9\n#EXT-X-VERSION:3\n#EXT-X-MAP:URI=\"i.mp4\",URI=\"j.mp4\"\n\
             #EXT-X-BYTERANGE:100\n#EXTINF:5.2,\na.m4s\n#EXT-X-MEDIA-SEQUENCE:7\n#EXTINF:4,\nb.m4s\n#EXT-X-ENDLIST\n",
            "",
        )
        .unwrap() else {
            panic!("mediálny zoznam")
        };
        assert_eq!((z.verzia, z.cielove_trvanie_s, z.prve_cislo, z.segmenty.len()), (9, 6, 0, 2));
        assert_eq!(z.segmenty[0].rozsah, Some((100, 0)));
        assert_eq!(z.segmenty[0].inicializacia.as_ref().map(|i| i.adresa.as_str()), Some("i.mp4"));
        let Hls::Hlavny(h) =
            rozober_zhovievavo("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1,BANDWIDTH=2\nx.m3u8\n", "").unwrap()
        else {
            panic!("hlavný zoznam")
        };
        assert_eq!(h.varianty[0].sirka_pasma, 1);
        // … čo zoznam robí nečitateľným, ostáva chybou
        for i in [0usize, 4, 7, 8, 9] {
            assert!(rozober_zhovievavo(chyby[i], "").is_err(), "{:?}", chyby[i]);
        }
        assert!(rozober_zhovievavo("#EXTM3U\n", "").is_err(), "prázdny zoznam bez značiek");
        // neznáme značky, poznámky, neznáma metóda šifrovania → ignorované
        let m = medialny(
            "#EXTM3U\n# poznámka\n#EXT-X-NOVA-ZNACKA:A=1\n#EXT-X-TARGETDURATION:6\n#EXT-X-KEY:METHOD=BUDUCA,URI=\"k\"\n\
             #EXTINF:6,\na.ts\n",
        );
        assert_eq!((m.segmenty.len(), m.segmenty[0].sifrovanie.clone()), (1, None));
    }

    #[test]
    fn cisla_a_casy() {
        assert_eq!(sekundy_ns("9.009"), Some(9_009_000_000));
        assert_eq!(sekundy_ns("10"), Some(10_000_000_000));
        assert_eq!(sekundy_ns(".5"), Some(500_000_000));
        assert_eq!(sekundy_ns("1.1234567891"), Some(1_123_456_789));
        assert_eq!(sekundy_ns("-1"), None);
        assert_eq!(sekundy_ns(""), None);
        assert_eq!(sekundy_ns("."), None);
        assert_eq!(sekundy_ns("99999999999999999999"), None);
        assert_eq!(cele("18446744073709551615"), Some(u64::MAX));
        assert_eq!(cele("18446744073709551616"), None);
        assert_eq!(
            hex16("0X00ff"),
            Some({
                let mut v = [0u8; 16];
                v[15] = 0xff;
                v
            })
        );
    }
}

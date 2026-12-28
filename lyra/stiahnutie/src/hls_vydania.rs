//! **HLS s viacerými vydaniami** (H479) – hlavný zoznam (RFC 8216 §4.3.4) s variantmi videa a samostatnými
//! zvukovými vydaniami a titulkami (`EXT-X-MEDIA TYPE=AUDIO|SUBTITLES … URI=…`), ako ich dáva archív IPTV (sonda
//! 27. 12.: 4 varianty videa, 3 zvukové vydania – jazyk, `org` = pôvodný zvuk, `qad` = zvukový opis –, titulky).
//!
//! - **Výber variantu:** najvyšší `BANDWIDTH` bez prekročenia stropu toku (voľba `strop_toku_bps`); keď je strop
//!   nižší ako všetky varianty, najnižší. Varianty len s kľúčovými snímkami (`EXT-X-I-FRAME-STREAM-INF`) nie.
//! - **Vydania:** všetky zvukové vydania a všetky titulky skupín, na ktoré variant odkazuje (`AUDIO`, `SUBTITLES`);
//!   rovnaká adresa sa berie raz. Uzavreté titulky (`CLOSED-CAPTIONS`) sú vo videu – nesťahujú sa zvlášť.
//! - **ID stôp** (kľúč výberu [`crate::VyberStop`] a sondy): video [`ID_VIDEA`], zvukové vydania od [`ID_ZVUKU`],
//!   titulky od [`ID_TITULKOV`] v poradí hlavného zoznamu.
//! - **Jazyk:** `LANGUAGE` (RFC 5646, berie sa hlavná podznačka); **„org“** (nie je ISO 639) = pôvodný zvuk →
//!   jazyk neurčený, príznak `FlagOriginal`, meno „Pôvodný zvuk – …“; **„qad“** (ISO 639-2 rozsah na miestne
//!   použitie qaa–qtz) = zvukový opis pre nevidiacich → príznak `FlagVisualImpaired`, meno „… – zvukový opis“,
//!   jazyk prvého zvukového vydania so skutočným jazykom (predvolené má prednosť) – **hypotéza**: opis býva
//!   v jazyku vysielania (dabingu).
//! - `CHARACTERISTICS` (RFC 8216 §4.3.4.1, UTI Apple): `public.accessibility.describes-video` = zvukový opis,
//!   `public.accessibility.transcribes-spoken-dialog` a `public.accessibility.describes-music-and-sound` = titulky
//!   pre nepočujúcich; `FORCED=YES` = vynútené titulky; `DEFAULT=YES` = predvolené.

use crate::jazyky;
use crate::mkv::{DruhMkv, PopisStopy};
use crate::pravidla::{self, StopaNaZapis};
use crate::prebalenie::{self, VolbyPrebalenia};
use crate::sonda::{ChybaSondy, FormatZdroja, SondaStop, StopaZdroja};
use lyra_iptv::TajnaAdresa;
use orchidea_jadro::Chyba;
use orchidea_media::hls::{self, DruhVydania, HlavnyZoznam, Hls, Variant, Vydanie};

/// ID stopy videa (variant).
pub const ID_VIDEA: u64 = 1;
/// ID prvého zvukového vydania (ďalšie +1).
pub const ID_ZVUKU: u64 = 101;
/// ID prvých titulkov (ďalšie +1).
pub const ID_TITULKOV: u64 = 201;

/// UTI zvukového opisu (opis obrazu pre nevidiacich).
pub const UTI_OPIS: &str = "public.accessibility.describes-video";
/// UTI titulkov pre nepočujúcich.
pub const UTI_NEPOCUJUCI: [&str; 2] =
    ["public.accessibility.transcribes-spoken-dialog", "public.accessibility.describes-music-and-sound"];

/// Údaje stopy z hlavného zoznamu (bez adresy) – idú aj do súboru stavu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PopisHls {
    /// jazyk (hlavná podznačka BCP 47 alebo kód ISO 639); `None` = neurčený (aj „org“, „qad“ bez dabingu)
    pub jazyk: Option<String>,
    /// `NAME`
    pub meno: Option<String>,
    pub povodna: bool,
    pub predvolena: bool,
    pub automaticka: bool,
    pub vynutena: bool,
    pub pre_nepocujucich: bool,
    pub pre_nevidiacich: bool,
    pub kanalov: Option<u8>,
}

/// Stopa HLS na stiahnutie (vlastný mediálny zoznam).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopaHls {
    pub id: u64,
    pub druh: DruhMkv,
    /// adresa mediálneho zoznamu (môže niesť token – len ako [`TajnaAdresa`])
    pub adresa: TajnaAdresa,
    pub popis: PopisHls,
}

/// Výber z hlavného zoznamu.
#[derive(Debug, Clone, PartialEq)]
pub struct VyberHls {
    /// zvolený variant (video)
    pub variant: Variant,
    /// video na prvom mieste, potom zvukové vydania a titulky
    pub stopy: Vec<StopaHls>,
}

/// Jazyk vydania → (jazyk, pôvodný, zvukový opis).
pub fn jazyk_vydania(jazyk: Option<&str>) -> (Option<String>, bool, bool) {
    let Some(j) = jazyk.map(str::trim).filter(|j| !j.is_empty()) else { return (None, false, false) };
    let hlavna = j.split(['-', '_']).next().unwrap_or(j).to_ascii_lowercase();
    match hlavna.as_str() {
        "org" => (None, true, false),
        "qad" => (None, false, true),
        // ISO 639-2 miestne kódy qaa–qtz, neurčený, viac jazykov, bez reči
        h if h.len() == 3 && h.as_bytes()[0] == b'q' && (b'a'..=b't').contains(&h.as_bytes()[1]) => {
            (None, false, false)
        }
        h if jazyky::neurceny(Some(h)) || h == "mul" || h == "zxx" => (None, false, false),
        h => (Some(h.to_string()), false, false),
    }
}

fn popis_vydania(v: &Vydanie) -> PopisHls {
    let (jazyk, povodna, opis) = jazyk_vydania(v.jazyk.as_deref());
    let ch = v.charakteristiky.as_deref().unwrap_or("");
    let ma = |uti: &str| ch.split(',').any(|c| c.trim().eq_ignore_ascii_case(uti));
    let titulky = v.druh == DruhVydania::Titulky;
    PopisHls {
        jazyk,
        meno: Some(v.meno.trim().to_string()).filter(|m| !m.is_empty()),
        povodna,
        predvolena: v.predvolene,
        automaticka: v.automaticky,
        vynutena: titulky && v.vynutene,
        pre_nepocujucich: titulky && UTI_NEPOCUJUCI.iter().any(|u| ma(u)),
        pre_nevidiacich: !titulky && (opis || ma(UTI_OPIS)),
        kanalov: v.kanalov.and_then(|k| u8::try_from(k).ok()),
    }
}

/// Variant podľa stropu toku (b/s): najvyšší neprekračujúci strop, inak najnižší.
pub fn vyber_variant(h: &HlavnyZoznam, strop_toku_bps: Option<u64>) -> Option<&Variant> {
    let bezne: Vec<&Variant> = h.varianty.iter().filter(|v| !v.len_kluce).collect();
    let pod = bezne.iter().copied().filter(|v| strop_toku_bps.is_none_or(|s| v.sirka_pasma <= s));
    pod.max_by_key(|v| v.sirka_pasma).or_else(|| bezne.iter().copied().min_by_key(|v| v.sirka_pasma))
}

/// Výber variantu, všetkých zvukových vydaní a titulkov z hlavného zoznamu.
pub fn vyber(h: &HlavnyZoznam, strop_toku_bps: Option<u64>) -> Option<VyberHls> {
    let variant = vyber_variant(h, strop_toku_bps)?.clone();
    let mut stopy = vec![StopaHls {
        id: ID_VIDEA,
        druh: DruhMkv::Video,
        adresa: TajnaAdresa::nova(variant.adresa.clone()),
        popis: PopisHls::default(),
    }];
    let skupina = |druh: DruhVydania, ziadana: Option<&str>| -> Vec<&Vydanie> {
        let s_adresou: Vec<&Vydanie> =
            h.vydania.iter().filter(|v| v.druh == druh && v.adresa.is_some()).collect();
        let ziadana = ziadana.or_else(|| s_adresou.first().map(|v| v.skupina.as_str()));
        let mut v: Vec<&Vydanie> =
            s_adresou.into_iter().filter(|v| Some(v.skupina.as_str()) == ziadana).collect();
        let mut videne = Vec::new();
        v.retain(|x| {
            let a = x.adresa.clone().unwrap_or_default();
            let nove = !videne.contains(&a);
            videne.push(a);
            nove
        });
        v
    };
    let zvuky = if variant.zvuk.is_some() || h.vydania.iter().any(|v| v.druh == DruhVydania::Zvuk) {
        skupina(DruhVydania::Zvuk, variant.zvuk.as_deref())
    } else {
        Vec::new()
    };
    let mut zvukove: Vec<StopaHls> = zvuky
        .iter()
        .enumerate()
        .map(|(i, v)| StopaHls {
            id: ID_ZVUKU + i as u64,
            druh: DruhMkv::Zvuk,
            adresa: TajnaAdresa::nova(v.adresa.clone().unwrap_or_default()),
            popis: popis_vydania(v),
        })
        .collect();
    // qad bez jazyka: jazyk prvého zvuku so skutočným jazykom (predvolený má prednosť)
    let hlavny = zvukove
        .iter()
        .filter(|s| s.popis.jazyk.is_some() && !s.popis.pre_nevidiacich)
        .max_by_key(|s| s.popis.predvolena)
        .and_then(|s| s.popis.jazyk.clone());
    for s in &mut zvukove {
        if s.popis.pre_nevidiacich && s.popis.jazyk.is_none() {
            s.popis.jazyk = hlavny.clone();
        }
    }
    stopy.extend(zvukove);
    let titulky = skupina(DruhVydania::Titulky, variant.titulky.as_deref());
    stopy.extend(titulky.iter().enumerate().map(|(i, v)| StopaHls {
        id: ID_TITULKOV + i as u64,
        druh: DruhMkv::Titulky,
        adresa: TajnaAdresa::nova(v.adresa.clone().unwrap_or_default()),
        popis: popis_vydania(v),
    }));
    Some(VyberHls { variant, stopy })
}

/// Kodek RFC 6381 → `CodecID` Matroska (na sondu; súbor dostane kodek z inicializačného segmentu).
fn codec_id(kodeky: &[String], druh: DruhMkv) -> String {
    for k in kodeky {
        let k = k.to_ascii_lowercase();
        let id = match k.split('.').next().unwrap_or("") {
            "avc1" | "avc3" if druh == DruhMkv::Video => "V_MPEG4/ISO/AVC",
            "hvc1" | "hev1" if druh == DruhMkv::Video => "V_MPEGH/ISO/HEVC",
            "av01" if druh == DruhMkv::Video => "V_AV1",
            "vp09" if druh == DruhMkv::Video => "V_VP9",
            "mp4a" if druh == DruhMkv::Zvuk => "A_AAC",
            "ac-3" if druh == DruhMkv::Zvuk => "A_AC3",
            "ec-3" if druh == DruhMkv::Zvuk => "A_EAC3",
            "opus" if druh == DruhMkv::Zvuk => "A_OPUS",
            "flac" if druh == DruhMkv::Zvuk => "A_FLAC",
            _ => continue,
        };
        return id.into();
    }
    match druh {
        DruhMkv::Video => "V_MPEG4/ISO/AVC".into(),
        DruhMkv::Zvuk => "A_AAC".into(),
        // WebVTT sa prevedie na text titulkov Matroska (S_TEXT/UTF8)
        DruhMkv::Titulky => "S_TEXT/UTF8".into(),
    }
}

/// Stopa HLS pred pravidlami (meno, príznaky a jazyk z hlavného zoznamu).
pub fn stopa_na_zapis(id: u64, poradie: usize, druh: DruhMkv, codec: &str, p: &PopisHls) -> StopaNaZapis {
    let mut d = PopisStopy::novy(druh, codec);
    d.jazyk = p.jazyk.clone().or_else(|| Some("und".into()));
    d.predvolena = p.predvolena;
    d.vynutena = p.vynutena;
    d.pre_nepocujucich = p.pre_nepocujucich;
    d.pre_nevidiacich = p.pre_nevidiacich;
    if p.povodna {
        d.povodna = Some(true);
    }
    if druh == DruhMkv::Zvuk {
        d.kanalov = p.kanalov;
    }
    let mut z = StopaNaZapis::nova(id, poradie, d, &pravidla::kodek_z_codec_id(codec));
    z.meno_zdroja = p.meno.clone();
    z.textove = druh == DruhMkv::Titulky;
    z
}

/// Sonda stôp HLS z hlavného zoznamu – bez sťahovania segmentov: video zvoleného variantu, všetky zvukové
/// vydania a titulky s jazykom, menom a príznakmi (mená a poradie podľa pravidiel H471).
pub fn sonda_hls(text: &str, strop_toku_bps: Option<u64>) -> Result<SondaStop, ChybaSondy> {
    let h = match hls::rozober_zhovievavo(text.trim_start_matches('\u{feff}'), "") {
        Ok(Hls::Hlavny(h)) => h,
        Ok(Hls::Medialny(_)) => {
            return Err(Chyba::Chybajuce(
                "sonda: mediálny zoznam HLS bez vydaní – stopy sa zistia až pri sťahovaní".into(),
            )
            .into());
        }
        Err(e) => return Err(e.into()),
    };
    let v = vyber(&h, strop_toku_bps)
        .ok_or_else(|| Chyba::Chybajuce("sonda: hlavný zoznam HLS bez variantu".into()))?;
    let mut kandidati = Vec::new();
    for (i, s) in v.stopy.iter().enumerate() {
        let codec = codec_id(&v.variant.kodeky, s.druh);
        let mut z = stopa_na_zapis(s.id, i, s.druh, &codec, &s.popis);
        if s.druh == DruhMkv::Video
            && let Some((w, hh)) = v.variant.rozlisenie
        {
            z.popis.sirka = Some(w);
            z.popis.vyska = Some(hh);
        }
        kandidati.push(z);
    }
    let volby = VolbyPrebalenia::default();
    let (stopy, _) = prebalenie::vyber_a_uprav(kandidati, &volby, None);
    let stopy: Vec<StopaZdroja> = stopy.iter().map(crate::sonda::polozka).collect();
    Ok(SondaStop { format: FormatZdroja::Hls, stopy, trvanie_ms: None, kapitol_zdroja: 0 })
}

/// Stopy vydaní pre obrazovku sťahovania (mená podľa pravidiel, kodek a rozlíšenie pri nich zoznam neudáva).
pub(crate) fn stopy_zdroja(stopy: &[StopaHls]) -> Vec<StopaZdroja> {
    let kandidati = stopy
        .iter()
        .enumerate()
        .map(|(i, s)| stopa_na_zapis(s.id, i, s.druh, &codec_id(&[], s.druh), &s.popis));
    let (v, _) = prebalenie::vyber_a_uprav(kandidati.collect(), &VolbyPrebalenia::default(), None);
    v.iter().map(crate::sonda::polozka).collect()
}

/// Text je zoznam HLS (`#EXTM3U` na začiatku, aj s BOM a medzerami).
pub fn je_zoznam_hls(d: &[u8]) -> bool {
    let d = d.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(d);
    let zac = d.iter().position(|b| !b.is_ascii_whitespace()).unwrap_or(d.len());
    d[zac..].starts_with(b"#EXTM3U")
}

#[cfg(test)]
mod skusky {
    use super::*;

    const HLAVNY: &str = "#EXTM3U\n\
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"Česky\",LANGUAGE=\"cs\",DEFAULT=YES,AUTOSELECT=YES,URI=\"a_cs.m3u8\"\n\
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"Original\",LANGUAGE=\"org\",URI=\"a_org.m3u8\"\n\
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"Opis\",LANGUAGE=\"qad\",CHARACTERISTICS=\"public.accessibility.describes-video\",URI=\"a_qad.m3u8\"\n\
#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"t\",NAME=\"Titulky\",LANGUAGE=\"cs\",FORCED=NO,URI=\"t_cs.m3u8\"\n\
#EXT-X-STREAM-INF:BANDWIDTH=1768000,CODECS=\"avc1.64001f,mp4a.40.2\",RESOLUTION=960x540,AUDIO=\"a\",SUBTITLES=\"t\"\n\
v1.m3u8\n\
#EXT-X-STREAM-INF:BANDWIDTH=7653000,CODECS=\"avc1.640028,mp4a.40.2\",RESOLUTION=1920x1080,AUDIO=\"a\",SUBTITLES=\"t\"\n\
v4.m3u8\n";

    #[test]
    fn jazyky_vydani() {
        assert_eq!(jazyk_vydania(Some("cs")), (Some("cs".into()), false, false));
        assert_eq!(jazyk_vydania(Some("sk-SK")), (Some("sk".into()), false, false));
        assert_eq!(jazyk_vydania(Some("org")), (None, true, false));
        assert_eq!(jazyk_vydania(Some("qad")), (None, false, true));
        assert_eq!(jazyk_vydania(Some("qaa")), (None, false, false));
        assert_eq!(jazyk_vydania(None), (None, false, false));
    }

    #[test]
    fn vyber_variantu_a_vydani() {
        let Ok(Hls::Hlavny(h)) = hls::rozober(HLAVNY, "http://127.0.0.1/z/") else { panic!() };
        let v = vyber(&h, None).unwrap();
        assert_eq!(v.variant.sirka_pasma, 7_653_000);
        let ids: Vec<u64> = v.stopy.iter().map(|s| s.id).collect();
        assert_eq!(ids, [1, 101, 102, 103, 201]);
        assert!(v.stopy[2].popis.povodna && v.stopy[2].popis.jazyk.is_none());
        assert!(v.stopy[3].popis.pre_nevidiacich);
        assert_eq!(v.stopy[3].popis.jazyk.as_deref(), Some("cs"), "qad dostane jazyk dabingu");
        assert_eq!(vyber(&h, Some(5_000_000)).unwrap().variant.sirka_pasma, 1_768_000);
        assert_eq!(vyber(&h, Some(1000)).unwrap().variant.sirka_pasma, 1_768_000, "najnižší");
    }

    #[test]
    fn sonda_z_hlavneho_zoznamu() {
        let s = sonda_hls(HLAVNY, None).unwrap();
        assert_eq!(s.format, FormatZdroja::Hls);
        let mena: Vec<&str> = s.stopy.iter().map(|x| x.meno.as_str()).collect();
        assert_eq!(
            mena,
            [
                "H.264 1920×1080",
                "Čeština – AAC",
                "Pôvodný zvuk – AAC",
                "Čeština – AAC – zvukový opis",
                "Čeština (SRT)"
            ]
        );
        assert!(s.stopy.iter().all(|x| x.oznacena));
        assert!(je_zoznam_hls(b"\xEF\xBB\xBF  #EXTM3U\n"));
        assert!(!je_zoznam_hls(b"G@"));
    }
}

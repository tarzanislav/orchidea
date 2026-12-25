//! **Zostavenie zoznamu staníc** (H430, krok R6) z kurátorského zoznamu `KURATOR.TXT`, adresára staníc (Radio
//! Browser – údaje sú voľné dielo) a sondy prúdu. Rovnaký postup ako `nastroje/radia_zoznam.py`, ktorý v CI zostavuje
//! zabudovaný štartovací zoznam; tu ho raz týždenne robí server zberača v domácej sieti (rozhodnutie vlastníka
//! 25. 12. 2026: týždenný zoznam len v domácej sieti, žiadne kliknutia ani hlasy).
//!
//! Sieť tu nie je: adresár a sondu dodá volajúci ([`Adresar`], [`Sonda`]) – zberač vlastným HTTPS, skúšky bez siete.
//!
//! 1. Stanica s adresou z kurátorského zoznamu: sonda; neprejde → hľadanie v adresári (ak ho má).
//! 2. Hľadanie `meno@KRAJINA`: najviac 4 kandidáti (všetky slová mena v názve, MP3/AAC, tok 96–320 kb/s, hlasy),
//!    prvý, ktorý prejde sondou.
//! 3. `top | KRAJINA | počet`: najobľúbenejšie stanice krajiny podľa hlasov – len MP3/AAC, mená latinkou, bez
//!    vylúčených slov, tá istá stanica (iný zápis mena) a tá istá adresa len raz v celom zozname.
//! 4. Výsledok prejde čítaním zoznamu ([`crate::Zoznam::citaj`]) – aj skrytím médií zo sankčného zoznamu EÚ.

use crate::sankcie::bez_diakritiky;
use crate::{Kodek, Skupina, Stanica, Vlajky, Zoznam};

/// Kurátorský zoznam v repozitári (zostavuje ho vlákno D).
pub const KURATOR: &str = include_str!("../KURATOR.TXT");
/// Menej staníc = výsledok sa nepoužije (výpadok siete či adresára) – krabičky ostanú pri doterajšom zozname.
pub const NAJMENEJ_STANIC: usize = 35;
/// Najviac kandidátov z adresára na jednu hľadanú stanicu (každý = jedna sonda).
pub const NAJVIAC_KANDIDATOV: usize = 4;

/// Stanica kurátorského zoznamu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KuratorStanica {
    pub id: String,
    pub meno: String,
    pub krajina: String,
    pub skupiny: Vec<Skupina>,
    pub vlajky: Vlajky,
    /// známa adresa prúdu
    pub adresa: Option<String>,
    /// hľadanie v adresári: (meno, krajina)
    pub hladaj: Option<(String, String)>,
}

/// Riadok `top`: najobľúbenejšie stanice krajiny.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Top {
    pub krajina: String,
    pub pocet: usize,
    pub skupiny: Vec<Skupina>,
    /// slová (bez diakritiky, malými), pre ktoré sa stanica vynechá (už je v kurátorskom zozname)
    pub vylucit: Vec<String>,
}

/// Prečíta kurátorský zoznam; chyba = číslo riadku a dôvod.
pub fn citaj_kurator(text: &str) -> Result<(Vec<KuratorStanica>, Vec<Top>), String> {
    let (mut stanice, mut top) = (Vec::<KuratorStanica>::new(), Vec::new());
    for (i, r) in text.lines().enumerate() {
        let c = i + 1;
        if r.trim().is_empty() || r.starts_with('#') {
            continue;
        }
        let p: Vec<&str> = r.split('|').map(str::trim).collect();
        let skupiny = |t: &str| -> Result<Vec<Skupina>, String> {
            t.split(',')
                .filter(|s| !s.is_empty())
                .map(|s| Skupina::z_kodu(s).ok_or(format!("riadok {c}: neznáma skupina {s}")))
                .collect()
        };
        if p[0] == "top" {
            let [_, krajina, pocet, sk, vyl] = p[..] else {
                return Err(format!("riadok {c}: top má 5 polí"));
            };
            top.push(Top {
                krajina: krajina.to_string(),
                pocet: pocet.parse().map_err(|_| format!("riadok {c}: počet"))?,
                skupiny: skupiny(sk)?,
                vylucit: vyl.split(',').filter(|s| !s.is_empty()).map(text_bez_diakritiky).collect(),
            });
            continue;
        }
        let [id, meno, krajina, sk, vl, adresa, hladaj] = p[..] else {
            return Err(format!("riadok {c}: čakám 7 polí, je {}", p.len()));
        };
        let id_ok =
            !id.is_empty() && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !id_ok || stanice.iter().any(|s| s.id == id) {
            return Err(format!("riadok {c}: zlé alebo opakované id"));
        }
        let mut vlajky = Vlajky::default();
        for v in vl.split(',').filter(|v| !v.is_empty()) {
            vlajky = vlajky.s(Vlajky::z_kodu(v).ok_or(format!("riadok {c}: neznáma vlajka {v}"))?);
        }
        if krajina.len() != 2 {
            return Err(format!("riadok {c}: krajina"));
        }
        if adresa == "-" && hladaj == "-" {
            return Err(format!("riadok {c}: chýba adresa aj hľadanie"));
        }
        stanice.push(KuratorStanica {
            id: id.to_string(),
            meno: meno.to_string(),
            krajina: krajina.to_string(),
            skupiny: skupiny(sk)?,
            vlajky,
            adresa: (adresa != "-").then(|| adresa.to_string()),
            hladaj: (hladaj != "-")
                .then(|| hladaj.rsplit_once('@').map(|(m, k)| (m.to_string(), k.to_string())))
                .flatten(),
        });
    }
    Ok((stanice, top))
}

/// Stanica z adresára (Radio Browser: `stationuuid`, `name`, `url_resolved`, `codec`, `bitrate`, `votes`;
/// do zoznamu len tie s `lastcheckok = 1` – filtruje volajúci).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Kandidat {
    pub uuid: String,
    pub meno: String,
    pub adresa: String,
    /// kodek podľa adresára veľkými písmenami (`MP3`, `AAC`, `AAC+` …)
    pub kodek: String,
    pub tok: u16,
    pub hlasy: u64,
}

/// Adresár staníc (Radio Browser alebo skúšobný).
pub trait Adresar {
    /// Stanice s menom `meno` v krajine `krajina` (poradie podľa hlasov).
    fn hladaj(&mut self, meno: &str, krajina: &str) -> Result<Vec<Kandidat>, String>;
    /// Najobľúbenejšie stanice krajiny podľa hlasov.
    fn top(&mut self, krajina: &str) -> Result<Vec<Kandidat>, String>;
}

/// Sonda prúdu: prvé bajty a hlavičky (najviac ~32 kB alebo 8 s) → formát a tok (kb/s, 0 = neznámy); chyba = dôvod.
pub trait Sonda {
    fn sonduj(&mut self, adresa: &str) -> Result<(Kodek, u16), String>;
}

/// Formát prúdu z hlavičky `Content-Type` a prvých bajtov: `hls`, `opus`, `oggflac`, `vorbis`, `ogg`, `flac`, `aac`
/// (dva rámce ADTS za sebou – ISO/IEC 13818-7, 6.2), `mp3` (synchronizácia rámca MPEG audio – ISO/IEC 11172-3,
/// 2.4.1.3, s typom audio/mpeg alebo značkou ID3); `None` = nerozpoznané.
pub fn rozpoznaj(typ: &str, d: &[u8]) -> Option<&'static str> {
    let typ = typ.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    let bez_medzier = d.iter().position(|b| !b.is_ascii_whitespace()).map_or(&d[d.len()..], |i| &d[i..]);
    if bez_medzier.starts_with(b"#EXTM3U") || typ.contains("mpegurl") {
        return Some("hls");
    }
    if d.starts_with(b"OggS") {
        let hlava = &d[..d.len().min(512)];
        let ma = |v: &[u8]| hlava.windows(v.len()).any(|w| w == v);
        return Some(if ma(b"OpusHead") {
            "opus"
        } else if ma(b"\x7fFLAC") {
            "oggflac"
        } else if ma(b"\x01vorbis") {
            "vorbis"
        } else {
            "ogg"
        });
    }
    if d.starts_with(b"fLaC") {
        return Some("flac");
    }
    let mpeg_typ = matches!(typ.as_str(), "audio/mpeg" | "audio/mp3" | "audio/x-mpeg");
    let koniec = d.len().saturating_sub(7).min(8192);
    for i in 0..koniec {
        if d[i] != 0xFF {
            continue;
        }
        let b1 = d[i + 1];
        if b1 & 0xF6 == 0xF0 {
            let dlzka = ((usize::from(d[i + 3]) & 0x03) << 11)
                | (usize::from(d[i + 4]) << 3)
                | (usize::from(d[i + 5]) >> 5);
            let j = i + dlzka;
            if dlzka > 7 && j + 1 < d.len() && d[j] == 0xFF && d[j + 1] & 0xF6 == 0xF0 {
                return Some("aac");
            }
        } else if b1 & 0xE0 == 0xE0 && b1 & 0x06 != 0 && (mpeg_typ || d.starts_with(b"ID3")) {
            return Some("mp3");
        }
    }
    match typ.as_str() {
        "audio/aac" | "audio/aacp" | "audio/x-aac" => Some("aac"),
        "audio/mpeg" | "audio/mp3" => Some("mp3"),
        _ => None,
    }
}

/// Formát, ktorý prehrávač živého prúdu dnes hrá (Opus a FLAC v Ogg až po kroku R4).
pub fn hratelny(format: &str) -> Option<Kodek> {
    match format {
        "mp3" => Some(Kodek::Mp3),
        "aac" => Some(Kodek::Aac),
        "hls" => Some(Kodek::Hls),
        _ => None,
    }
}

/// Text malými písmenami bez diakritiky (porovnávanie mien).
pub fn text_bez_diakritiky(t: &str) -> String {
    t.chars().flat_map(char::to_lowercase).map(bez_diakritiky).collect()
}

/// Podpis mena: rovnaká stanica pod iným zápisom („Rock Radio“ = „Radio ROCK“, „Impuls Ráááádio“ = „Rádio
/// Impuls“) – slová bez diakritiky, bez slov rádio a fm, tri a viac rovnakých znakov za sebou ako jeden.
pub fn podpis_mena(meno: &str) -> String {
    let t = text_bez_diakritiky(meno);
    let mut zlozene = String::with_capacity(t.len());
    let z: Vec<char> = t.chars().collect();
    let mut i = 0;
    while i < z.len() {
        let mut j = i;
        while j < z.len() && z[j] == z[i] {
            j += 1;
        }
        let n = if j - i >= 3 { 1 } else { j - i };
        zlozene.extend(std::iter::repeat_n(z[i], n));
        i = j;
    }
    let mut slova: Vec<&str> = zlozene
        .split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit()))
        .filter(|s| !s.is_empty() && !matches!(*s, "radio" | "radi" | "fm"))
        .collect();
    slova.sort_unstable();
    slova.dedup();
    slova.join(" ")
}

/// Meno latinkou (štartovací zoznam SK a CZ – iné písmo = vysielanie pre inú krajinu).
pub fn latinkou(meno: &str) -> bool {
    meno.chars().all(|c| !c.is_alphabetic() || c.to_lowercase().all(|m| bez_diakritiky(m).is_ascii()))
}

/// Kandidáti zoradení: všetky slová mena v názve, kodek MP3/AAC, tok 96–320 kb/s, hlasy.
pub fn zorad_kandidatov(mut v: Vec<Kandidat>, meno: &str) -> Vec<Kandidat> {
    let slova: Vec<String> = text_bez_diakritiky(meno).split_whitespace().map(str::to_string).collect();
    v.retain(|k| !k.adresa.is_empty());
    v.sort_by_key(|k| {
        let n = text_bez_diakritiky(&k.meno);
        (
            !slova.iter().all(|w| n.contains(w.as_str())),
            !matches!(k.kodek.as_str(), "MP3" | "AAC" | "AAC+"),
            !(96..=320).contains(&k.tok),
            std::cmp::Reverse(k.hlasy),
        )
    });
    v
}

/// Výsledok zostavenia.
#[derive(Debug, Default)]
pub struct Vysledok {
    pub stanice: Vec<Stanica>,
    /// stanice kurátorského zoznamu, ktoré neprešli: (id, dôvod)
    pub chyby: Vec<(String, String)>,
    /// riadky `top`: (krajina, pridaných, chcených)
    pub top: Vec<(String, usize, usize)>,
}

/// Údaje stanice okrem prúdu: id, meno, krajina, skupiny, vlajky.
type Hlava<'a> = (&'a str, &'a str, &'a str, &'a [Skupina], Vlajky);

fn stanica((id, meno, krajina, skupiny, vlajky): Hlava<'_>, kodek: Kodek, tok: u16, adresa: &str) -> Stanica {
    Stanica {
        id: id.to_string(),
        meno: meno.replace('|', "/"),
        krajina: krajina.to_string(),
        skupiny: skupiny.to_vec(),
        vlajky,
        kodek,
        tok,
        adresa: adresa.to_string(),
    }
}

/// Zostaví zoznam (postup v úvode modulu). Výpadok adresára pri jednej stanici je dôvod v [`Vysledok::chyby`],
/// nie koniec zostavenia.
pub fn zostav(
    kurator: &[KuratorStanica],
    top: &[Top],
    adresar: &mut dyn Adresar,
    sonda: &mut dyn Sonda,
) -> Vysledok {
    let mut v = Vysledok::default();
    let mut adresy: Vec<String> = Vec::new();
    for k in kurator {
        let mut dovod = None;
        if let Some(a) = &k.adresa {
            match sonda.sonduj(a) {
                Ok((kodek, tok)) => {
                    adresy.push(a.clone());
                    v.stanice.push(stanica(
                        (&k.id, &k.meno, &k.krajina, &k.skupiny, k.vlajky),
                        kodek,
                        tok,
                        a,
                    ));
                    continue;
                }
                Err(e) => dovod = Some(e),
            }
        }
        let mut pridana = false;
        if let Some((meno, krajina)) = &k.hladaj {
            match adresar.hladaj(meno, krajina) {
                Ok(najdene) => {
                    let slova: Vec<String> =
                        text_bez_diakritiky(meno).split_whitespace().map(str::to_string).collect();
                    for kand in zorad_kandidatov(najdene, meno).into_iter().take(NAJVIAC_KANDIDATOV) {
                        let n = text_bez_diakritiky(&kand.meno);
                        if !slova.iter().all(|w| n.contains(w.as_str())) {
                            break;
                        }
                        match sonda.sonduj(&kand.adresa) {
                            Ok((kodek, tok)) => {
                                let tok = if tok == 0 { kand.tok } else { tok };
                                adresy.push(kand.adresa.clone());
                                v.stanice.push(stanica(
                                    (&k.id, &k.meno, &k.krajina, &k.skupiny, k.vlajky),
                                    kodek,
                                    tok,
                                    &kand.adresa,
                                ));
                                pridana = true;
                                break;
                            }
                            Err(e) => dovod = Some(e),
                        }
                    }
                }
                Err(e) => dovod = Some(format!("adresár: {e}")),
            }
        }
        if !pridana {
            v.chyby.push((k.id.clone(), dovod.unwrap_or_else(|| "v adresári nenájdená".into())));
        }
    }
    let mut mena: Vec<String> = v.stanice.iter().map(|s| podpis_mena(&s.meno)).collect();
    for t in top {
        let mut n = 0;
        let kandidati = match adresar.top(&t.krajina) {
            Ok(k) => zorad_kandidatov(k, ""),
            Err(e) => {
                v.chyby.push((format!("top {}", t.krajina), format!("adresár: {e}")));
                Vec::new()
            }
        };
        for kand in kandidati {
            if n >= t.pocet {
                break;
            }
            let meno = kand.meno.trim();
            let podpis = podpis_mena(meno);
            let bez = text_bez_diakritiky(meno);
            if t.vylucit.iter().any(|w| bez.contains(w.as_str()))
                || mena.contains(&podpis)
                || !latinkou(meno)
                || !matches!(kand.kodek.as_str(), "MP3" | "AAC" | "AAC+")
                || adresy.contains(&kand.adresa)
            {
                continue;
            }
            let Ok((kodek, tok)) = sonda.sonduj(&kand.adresa) else { continue };
            let id = format!(
                "rb-{}",
                kand.uuid.replace('-', "").chars().take(10).collect::<String>().to_ascii_lowercase()
            );
            if id.len() != 13 || v.stanice.iter().any(|s| s.id == id) {
                continue;
            }
            mena.push(podpis);
            adresy.push(kand.adresa.clone());
            let tok = if tok == 0 { kand.tok } else { tok };
            v.stanice.push(stanica(
                (&id, meno, &t.krajina, &t.skupiny, Vlajky::default()),
                kodek,
                tok,
                &kand.adresa,
            ));
            n += 1;
        }
        v.top.push((t.krajina.clone(), n, t.pocet));
    }
    // skúška čítaním (aj skrytie médií zo sankčného zoznamu): čo by krabička zamietla, do zoznamu nejde
    let text = do_textu(&v.stanice, "");
    let prijate = Zoznam::citaj(&text);
    v.stanice = prijate.stanice().to_vec();
    v
}

/// Text zoznamu staníc (formát `STANICE.TXT`) s hlavičkou: dátum a pôvod.
pub fn do_textu(stanice: &[Stanica], datum: &str) -> String {
    let mut t = format!(
        "# zoznam rádií LÝRY (H430) – {datum}; zostavil server zberača z kurátorského zoznamu a adresára Radio Browser\n\
         # adresy: kurátorský zoznam a Radio Browser (údaje sú voľné dielo), každá overená sondou\n\
         # id|meno|krajina|skupiny|vlajky|kodek|tok|hls|adresa\n"
    );
    for s in stanice {
        t.push_str(&s.riadok());
        t.push('\n');
    }
    t
}

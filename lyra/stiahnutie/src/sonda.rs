//! **Sonda stôp pred stiahnutím** (H471) – z prvých MB súboru alebo prúdu zistí všetky stopy (obraz, zvuk,
//! titulky: kodek, jazyk, kanály, príznaky, meno), aby ich aplikácia ukázala v **Návrhu k stiahnutiu** – všetky
//! zapísateľné predvolene označené; používateľ odznačí, čo nechce ([`crate::VyberStop::Okrem`]).
//!
//! - **MPEG-TS** (VOD `.ts`, archív): PAT, PMT a prvé rámce (sady parametrov, ADTS) ako pri prebalení.
//! - **MKV:** zoznam stôp (`Tracks`) vlastnou čítačkou [`crate::citanie::hlavicka`] – býva v prvých kB.
//! - **HLS** (H479): hlavný zoznam – video, všetky zvukové vydania a titulky ([`crate::hls_vydania::sonda_hls`]).
//! - **MP4:** `moov` čítačkou orchidea-media. Keď je `moov` až za údajmi (`mdat`), sonda vráti
//!   [`ChybaSondy::TrebaUdaje`] s polohou, odkiaľ treba stiahnuť (rozsah HTTP `Range`), a aplikácia zavolá
//!   [`sonda_stop_casti`] so začiatkom aj touto časťou.
//!
//! Mená, poradie a príznaky sú tie isté, aké dostane súbor ([`crate::pravidla`]) – návrh ukazuje výsledok.

use crate::citanie;
use crate::pravidla::{self, StopaNaZapis};
use crate::prebalenie::{self, StavStopy, VolbyPrebalenia};
use crate::subory;
use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::kontajner::FormatKontajnera;
use orchidea_media::zdroj::ZdrojBajtov;
use orchidea_media::{DruhStopy, Limity};

pub use crate::mkv::DruhMkv;

/// Formát zdroja podľa obsahu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatZdroja {
    MpegTs,
    Matroska,
    Mp4,
    /// H479: hlavný zoznam HLS (vydania videa, zvuku a titulkov – [`crate::hls_vydania`])
    Hls,
}

/// Stopa zdroja pre Návrh k stiahnutiu.
#[derive(Debug, Clone, PartialEq)]
pub struct StopaZdroja {
    /// Kľúč výberu: PID (MPEG-TS), `TrackNumber` (MKV), `track_ID` (MP4) – do [`crate::VyberStop`].
    pub id: u64,
    /// Druh stopy; `None` = iný (teletext ako dáta, metaúdaje …).
    pub druh: Option<DruhMkv>,
    /// Čitateľné meno kodeku („H.264“, „AC-3“, „DVB“).
    pub kodek: String,
    /// Jazyk v tvare BCP 47 (`LanguageBCP47` výsledku – „sk“, „en“) a slovenské meno jazyka.
    pub jazyk: Option<String>,
    pub meno_jazyka: String,
    /// Meno, ktoré stopa dostane v súbore („Slovenčina – AC-3 5.1“).
    pub meno: String,
    /// Meno stopy v zdroji (MKV, MP4), ak bolo.
    pub meno_zdroja: Option<String>,
    pub kanalov: Option<u8>,
    pub frekvencia: Option<u32>,
    pub sirka: Option<u32>,
    pub vyska: Option<u32>,
    /// Príznaky, ako budú v súbore (pri výbere všetkých stôp).
    pub predvolena: bool,
    pub vynutena: bool,
    pub pre_nepocujucich: bool,
    pub pre_nevidiacich: bool,
    pub komentar: bool,
    /// Stopa sa dá zapísať; `false` = dôvod v `dovod` (teletext, nepodporený kodek …) – v návrhu neoznačiteľná.
    pub zapisatelna: bool,
    pub dovod: Option<String>,
    /// V návrhu predvolene označená (všetky zapísateľné).
    pub oznacena: bool,
}

/// Výsledok sondy.
#[derive(Debug, Clone, PartialEq)]
pub struct SondaStop {
    pub format: FormatZdroja,
    /// Stopy v poradí, v akom budú v súbore (obraz, zvuk, titulky), za nimi nezapísateľné.
    pub stopy: Vec<StopaZdroja>,
    /// Trvanie, ak ho zdroj udáva (MKV, MP4).
    pub trvanie_ms: Option<i64>,
    /// Počet vlastných kapitol zdroja (MKV) – automatické sa doplnia len pri menej ako dvoch.
    pub kapitol_zdroja: usize,
}

/// Prečo sonda neskončila.
#[derive(Debug, Clone, PartialEq)]
pub enum ChybaSondy {
    /// MP4 má `moov` za údajmi: treba stiahnuť bajty od `od` (po koniec súboru) a zavolať [`sonda_stop_casti`].
    TrebaUdaje { od: u64 },
    /// Iná chyba (neznámy formát, poškodené údaje).
    Chyba(Chyba),
}

impl std::fmt::Display for ChybaSondy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChybaSondy::TrebaUdaje { od } => write!(f, "sonda: treba údaje súboru od bajtu {od}"),
            ChybaSondy::Chyba(c) => write!(f, "sonda: {c}"),
        }
    }
}

impl From<Chyba> for ChybaSondy {
    fn from(c: Chyba) -> Self {
        ChybaSondy::Chyba(c)
    }
}

/// Zdroj z častí súboru (začiatok, prípadne koniec s `moov`); mimo častí sa číta ako za koncom.
#[derive(Debug)]
struct ZdrojCasti {
    casti: Vec<(u64, Vec<u8>)>,
    dlzka: u64,
}

impl ZdrojBajtov for ZdrojCasti {
    fn dlzka(&self) -> u64 {
        self.dlzka
    }

    fn citaj_na(&self, pozicia: u64, ciel: &mut [u8]) -> Vysledok<usize> {
        for (od, d) in &self.casti {
            if pozicia >= *od && pozicia < od + d.len() as u64 {
                let i = (pozicia - od) as usize;
                let n = ciel.len().min(d.len() - i);
                ciel[..n].copy_from_slice(&d[i..i + n]);
                return Ok(n);
            }
        }
        Ok(0)
    }
}

/// Sonda stôp zo začiatku súboru alebo prúdu (odporúčané aspoň 4 MB; MPEG-TS radšej 8 MB pre titulky).
/// `dlzka_suboru` = celá dĺžka (hlavička `Content-Length`), ak je známa – pri MP4 potrebná na `moov` na konci.
pub fn sonda_stop(zaciatok: &[u8], dlzka_suboru: Option<u64>) -> Result<SondaStop, ChybaSondy> {
    sonda_stop_casti(vec![(0, zaciatok.to_vec())], dlzka_suboru)
}

/// Sonda stôp z viacerých častí súboru (poloha, bajty) – prvá musí byť začiatok.
pub fn sonda_stop_casti(
    casti: Vec<(u64, Vec<u8>)>,
    dlzka_suboru: Option<u64>,
) -> Result<SondaStop, ChybaSondy> {
    let zaciatok = casti.iter().find(|c| c.0 == 0).map(|c| c.1.as_slice()).unwrap_or_default();
    let volby = VolbyPrebalenia::default();
    // H479: archív IPTV presmeruje na hlavný zoznam HLS – stopy z neho bez sťahovania segmentov
    if crate::hls_vydania::je_zoznam_hls(zaciatok) {
        return crate::hls_vydania::sonda_hls(&String::from_utf8_lossy(zaciatok), None);
    }
    match orchidea_media::rozpoznaj(&zaciatok[..zaciatok.len().min(1024)]) {
        Some(FormatKontajnera::MpegTs { .. }) => sonda_ts(zaciatok, &volby),
        Some(FormatKontajnera::Matroska | FormatKontajnera::WebM) => sonda_mkv(zaciatok, &volby),
        Some(FormatKontajnera::Mp4 | FormatKontajnera::QuickTime) => sonda_mp4(casti, dlzka_suboru, &volby),
        Some(f) => Err(Chyba::Chybajuce(format!("sonda: formát {} nemá stopy na výber", f.meno())).into()),
        None => Err(Chyba::PoskodeneData("sonda: neznámy formát (nie MPEG-TS, MKV ani MP4)".into()).into()),
    }
}

/// Stopa po pravidlách → položka návrhu.
pub(crate) fn polozka(z: &StopaNaZapis) -> StopaZdroja {
    let p = &z.popis;
    let jazyk = crate::jazyky::kody_matrosky(p.jazyk.as_deref()).1;
    StopaZdroja {
        id: z.id,
        druh: Some(p.druh),
        kodek: z.kodek.clone(),
        jazyk: (jazyk != "und").then_some(jazyk),
        meno_jazyka: pravidla::meno_jazyka(p.jazyk.as_deref()),
        meno: p.meno.clone().unwrap_or_default(),
        meno_zdroja: z.meno_zdroja.clone(),
        kanalov: p.kanalov,
        frekvencia: p.frekvencia.map(|f| f.round() as u32),
        sirka: p.sirka,
        vyska: p.vyska,
        predvolena: p.predvolena,
        vynutena: p.vynutena,
        pre_nepocujucich: p.pre_nepocujucich,
        pre_nevidiacich: p.pre_nevidiacich,
        komentar: p.komentar,
        zapisatelna: true,
        dovod: None,
        oznacena: true,
    }
}

/// Nezapísateľná stopa → položka návrhu (neoznačená, s dôvodom).
fn nezapisatelna(id: u64, druh: DruhStopy, kodek: String, jazyk: Option<&str>, dovod: String) -> StopaZdroja {
    let j = crate::jazyky::kody_matrosky(jazyk).1;
    StopaZdroja {
        id,
        druh: subory::druh_mkv(druh),
        kodek,
        jazyk: (j != "und").then_some(j),
        meno_jazyka: pravidla::meno_jazyka(jazyk),
        meno: String::new(),
        meno_zdroja: None,
        kanalov: None,
        frekvencia: None,
        sirka: None,
        vyska: None,
        predvolena: false,
        vynutena: false,
        pre_nepocujucich: false,
        pre_nevidiacich: false,
        komentar: false,
        zapisatelna: false,
        dovod: Some(dovod),
        oznacena: false,
    }
}

fn sonda_ts(zaciatok: &[u8], volby: &VolbyPrebalenia) -> Result<SondaStop, ChybaSondy> {
    let (kandidati, nezapisatelne) = prebalenie::sonda_ts(zaciatok, volby)?;
    let (stopy, _) = prebalenie::vyber_a_uprav(kandidati, volby, None);
    let mut v: Vec<StopaZdroja> = stopy.iter().map(polozka).collect();
    for z in nezapisatelne {
        if let StavStopy::Preskocena(d) = z.stav {
            v.push(nezapisatelna(z.pid as u64, z.druh, z.kodek, z.jazyk.as_deref(), d));
        }
    }
    Ok(SondaStop { format: FormatZdroja::MpegTs, stopy: v, trvanie_ms: None, kapitol_zdroja: 0 })
}

fn sonda_mkv(zaciatok: &[u8], volby: &VolbyPrebalenia) -> Result<SondaStop, ChybaSondy> {
    let h = citanie::hlavicka(zaciatok)?;
    let trvanie_ms = h.trvanie.map(|t| (t * h.mierka_ns as f64 / 1e6).round() as i64);
    let mut kandidati = Vec::new();
    let mut nezap = Vec::new();
    for (i, s) in h.stopy.iter().enumerate() {
        match subory::stopa_z_mkv(s, i) {
            Ok(z) => kandidati.push(z),
            Err(d) => {
                let druh = match s.typ {
                    1 => DruhStopy::Video,
                    2 => DruhStopy::Zvuk,
                    17 => DruhStopy::Titulky,
                    _ => DruhStopy::Ine,
                };
                nezap.push(nezapisatelna(
                    s.cislo,
                    druh,
                    pravidla::kodek_z_codec_id(&s.kodek),
                    s.jazyk.as_deref(),
                    d,
                ));
            }
        }
    }
    let (stopy, _) = prebalenie::vyber_a_uprav(kandidati, volby, trvanie_ms);
    let mut v: Vec<StopaZdroja> = stopy.iter().map(polozka).collect();
    v.extend(nezap);
    Ok(SondaStop { format: FormatZdroja::Matroska, stopy: v, trvanie_ms, kapitol_zdroja: h.kapitoly.len() })
}

/// Poloha `moov`, ak ho začiatok súboru neobsahuje celý (najvyššie boxy ISO BMFF, §4.2).
fn poloha_moov(zaciatok: &[u8]) -> Option<u64> {
    let mut i = 0u64;
    loop {
        let p = i as usize;
        let h = zaciatok.get(p..p + 8)?;
        let mut n = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        if n == 1 {
            let x = zaciatok.get(p + 8..p + 16)?;
            n = u64::from_be_bytes(x.try_into().ok()?);
        }
        if &h[4..8] == b"moov" {
            return (i + n > zaciatok.len() as u64).then_some(i);
        }
        if n < 8 {
            return None;
        }
        i += n;
        if i >= zaciatok.len() as u64 {
            return Some(i);
        }
    }
}

fn sonda_mp4(
    casti: Vec<(u64, Vec<u8>)>,
    dlzka_suboru: Option<u64>,
    volby: &VolbyPrebalenia,
) -> Result<SondaStop, ChybaSondy> {
    let zaciatok = casti.iter().find(|c| c.0 == 0).map(|c| c.1.clone()).unwrap_or_default();
    let koniec_casti = casti.iter().map(|c| c.0 + c.1.len() as u64).max().unwrap_or(0);
    let dlzka = dlzka_suboru.unwrap_or(koniec_casti).max(koniec_casti);
    if let Some(od) = poloha_moov(&zaciatok)
        && !casti.iter().any(|c| c.0 <= od && c.0 + c.1.len() as u64 > od)
    {
        return Err(ChybaSondy::TrebaUdaje { od });
    }
    let zdroj = std::sync::Arc::new(ZdrojCasti { casti, dlzka });
    let udaje = crate::mp4_udaje::najdi_moov(zdroj.as_ref())
        .map(|m| crate::mp4_udaje::udaje_stop(&m))
        .unwrap_or_default();
    let kont = orchidea_media::otvor(zdroj, Limity::default())?;
    let trvanie_ms = kont.trvanie_ns().map(|n| n / 1_000_000);
    let mut kandidati = Vec::new();
    let mut nezap = Vec::new();
    for (i, s) in kont.stopy().iter().enumerate() {
        match subory::stopa_z_mp4(s, i, udaje.iter().find(|u| u.id == s.cislo)) {
            Ok((_, mut z)) => {
                if z.popis.druh == DruhMkv::Titulky {
                    (z.titulkov, z.bajtov) = subory::pocty_titulkov(kont.as_ref(), i);
                }
                kandidati.push(z);
            }
            Err(d) => nezap.push(nezapisatelna(s.cislo, s.druh, s.kodek.meno(), s.jazyk.as_deref(), d)),
        }
    }
    let (stopy, _) = prebalenie::vyber_a_uprav(kandidati, volby, trvanie_ms);
    let mut v: Vec<StopaZdroja> = stopy.iter().map(polozka).collect();
    v.extend(nezap);
    Ok(SondaStop { format: FormatZdroja::Mp4, stopy: v, trvanie_ms, kapitol_zdroja: 0 })
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn moov_za_udajmi() {
        let mut d = Vec::new();
        d.extend_from_slice(&16u32.to_be_bytes());
        d.extend_from_slice(b"ftypisom\0\0\0\0");
        d.extend_from_slice(&1000u32.to_be_bytes());
        d.extend_from_slice(b"mdat");
        d.resize(200, 0);
        assert_eq!(poloha_moov(&d), Some(1016));
        let mut m = 16u32.to_be_bytes().to_vec();
        m.extend_from_slice(b"ftypisom\0\0\0\0");
        m.extend_from_slice(&8u32.to_be_bytes());
        m.extend_from_slice(b"moov");
        assert_eq!(poloha_moov(&m), None, "celý moov je v začiatku");
        assert!(matches!(sonda_stop(&d, Some(5000)), Err(ChybaSondy::TrebaUdaje { od: 1016 })));
    }
}

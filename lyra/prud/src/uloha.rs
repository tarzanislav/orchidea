//! **Úloha živého prúdu pre proces prehrávača** (I2, `klic --prehraj --prud`): stanica IPTV (MPEG-TS cez HTTP
//! alebo HLS) s hlavičkami stanice. Adresa a hodnoty hlavičiek idú **len štandardným vstupom** (ako pri S3 –
//! nikdy v argumentoch príkazového riadka ani do záznamu). **Ďalšia úloha na tom istom vstupe = prepnutie
//! stanice** v tom istom procese (rozhodnutie A, #23 7409702710).
//!
//! ```text
//! PRUD_ULOHA verzia=1 hls=<0|1>
//! PRUD_NAZOV nazov=<text>                        (nepovinné – meno stanice)
//! PRUD_HLAVICKA meno=<meno> hodnota=<text>       (0 až 16-krát: User-Agent, Referer …)
//! PRUD_JAZYK_ZVUKU jazyk=<cs|sk|en|…>            (nepovinné – H80: zapamätaný jazyk zvuku stanice)
//! PRUD_ADRESA <úplná adresa>
//! PRUD_KONIEC
//! ```
//!
//! **Rozpísané číslo stanice** (návrh F, I4): hostiteľ posiela po každej číslici z ovládača
//! `PRUD_CISLO <číslo> <číslic> <meno>` (meno zakódované ako v odkaze, `-` = stanica s číslom nie je v zozname)
//! a po výbere alebo zrušení `PRUD_CISLO -`; prehrávač číslo nakreslí nad obrazom ([`riadok_cisla`],
//! [`cislo_z_riadku`]). Tento riadok nie je časť úlohy.
//!
//! Texty sú zakódované ako v odkaze (RFC 3986 §2.1, [`orchidea_media::odkaz::zakoduj`]). Riadky, ktoré nepatria
//! úlohe (ovládanie `PAUZA`, `STOP` …), [`CitacUloh`] nechá volajúcemu.

use std::sync::Arc;

use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::kontajner::Kontajner;
use orchidea_siet::tls::Overovac;

use crate::hls::{self, VolbyHls};
use crate::http::KlientHttp;
use crate::s3::{odkoduj_bajty, pole, polia};
use crate::vlakno::{Otvaranie, VolbyVlakna};
use crate::zivy::{VolbyZiveho, ZivyPrud};

/// Najviac hlavičiek stanice a dĺžka hodnoty (B).
const NAJVIAC_HLAVICIEK: usize = 16;
const NAJDLHSIA_HODNOTA: usize = 4096;

/// Úloha prehrávača pre živý prúd.
#[derive(Clone, PartialEq, Eq)]
pub struct UlohaPrudu {
    /// úplná adresa prúdu (môže niesť meno a heslo Xtream) – nikdy do výpisu
    pub adresa: String,
    /// HLS (`.m3u8`), inak prúd bez dĺžky (MPEG-TS, rádio)
    pub hls: bool,
    /// meno stanice na obrazovku
    pub nazov: Option<String>,
    /// hlavičky stanice (hodnoty nikdy do výpisu)
    pub hlavicky: Vec<(String, String)>,
    /// H80: zapamätaný jazyk zvuku stanice (pred poradím cs → sk → en)
    pub jazyk_zvuku: Option<String>,
    /// H83: poradie jazykov zvuku z nastavení Domova (H79; prázdne = predvolené cs → sk → en → pôvodný)
    pub poradie_jazykov: Vec<String>,
}

impl std::fmt::Debug for UlohaPrudu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mena: Vec<&str> = self.hlavicky.iter().map(|(m, _)| m.as_str()).collect();
        write!(f, "UlohaPrudu({}, hlavičky {mena:?})", if self.hls { "HLS" } else { "priamo" })
    }
}

fn platne_meno(m: &str) -> bool {
    !m.is_empty()
        && m.len() <= 64
        && m.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

fn platna_hodnota(h: &str) -> bool {
    h.len() <= NAJDLHSIA_HODNOTA && !h.chars().any(|c| c.is_control() && c != '\t')
}

impl UlohaPrudu {
    /// Úloha s adresou; HLS podľa prípony cesty `.m3u8`.
    pub fn nova(adresa: &str, hlavicky: Vec<(String, String)>) -> UlohaPrudu {
        let cesta = adresa.split(['?', '#']).next().unwrap_or_default().to_ascii_lowercase();
        UlohaPrudu {
            adresa: adresa.trim().to_string(),
            hls: cesta.ends_with(".m3u8"),
            nazov: None,
            hlavicky,
            jazyk_zvuku: None,
            poradie_jazykov: Vec::new(),
        }
    }

    /// Zapíše úlohu (hostiteľ → štandardný vstup prehrávača). Neplatné hlavičky sa vynechajú.
    pub fn zapis(&self, w: &mut dyn std::io::Write) -> std::io::Result<()> {
        use orchidea_media::odkaz::zakoduj;
        writeln!(w, "PRUD_ULOHA verzia=1 hls={}", u8::from(self.hls))?;
        if let Some(n) = &self.nazov {
            writeln!(w, "PRUD_NAZOV nazov={}", zakoduj(n))?;
        }
        for (m, h) in
            self.hlavicky.iter().filter(|(m, h)| platne_meno(m) && platna_hodnota(h)).take(NAJVIAC_HLAVICIEK)
        {
            writeln!(w, "PRUD_HLAVICKA meno={m} hodnota={}", zakoduj(h))?;
        }
        if let Some(j) =
            self.jazyk_zvuku.as_deref().map(crate::volba_zvuku::zakladny_jazyk).filter(|j| !j.is_empty())
        {
            writeln!(w, "PRUD_JAZYK_ZVUKU jazyk={j}")?;
        }
        // H83: poradie jazykov (len písmená a `povodny`, bez opakovania)
        let poradie: Vec<String> = self
            .poradie_jazykov
            .iter()
            .filter(|j| !j.is_empty() && j.len() <= 8 && j.bytes().all(|b| b.is_ascii_alphabetic()))
            .map(|j| j.to_ascii_lowercase())
            .collect();
        if !poradie.is_empty() {
            writeln!(w, "PRUD_PORADIE_JAZYKOV jazyky={}", poradie.join(","))?;
        }
        writeln!(w, "PRUD_ADRESA {}", self.adresa.replace(['\n', '\r'], ""))?;
        writeln!(w, "PRUD_KONIEC")?;
        w.flush()
    }

    /// Prečíta prvú úlohu zo vstupu (iné riadky preskočí).
    pub fn citaj(r: &mut dyn std::io::BufRead) -> Vysledok<UlohaPrudu> {
        use std::io::{BufRead, Read};
        let mut c = CitacUloh::default();
        for _ in 0..256 {
            let mut riadok = String::new();
            let n = (&mut *r)
                .take(16 << 10)
                .read_line(&mut riadok)
                .map_err(|e| Chyba::VstupVystup(format!("úloha prúdu: {e}")))?;
            if n == 0 {
                return Err(Chyba::Chybajuce("úloha prúdu: vstup skončil pred PRUD_KONIEC".into()));
            }
            match c.riadok(riadok.trim_end_matches(['\n', '\r'])) {
                RiadokUlohy::Hotova(u) => return Ok(u),
                RiadokUlohy::Chyba(e) => return Err(Chyba::PoskodeneData(format!("úloha prúdu: {e}"))),
                RiadokUlohy::Cast | RiadokUlohy::Iny => {}
            }
        }
        Err(Chyba::Limit("úloha prúdu: priveľa riadkov".into()))
    }
}

/// Čo bol riadok vstupu.
#[derive(Debug, PartialEq, Eq)]
pub enum RiadokUlohy {
    /// riadok nepatrí úlohe (ovládanie) – spracuje ho volajúci
    Iny,
    /// časť rozpracovanej úlohy
    Cast,
    /// úloha je celá (`PRUD_KONIEC`)
    Hotova(UlohaPrudu),
    /// zlá úloha (bez adresy a hodnôt hlavičiek)
    Chyba(String),
}

/// Skladá úlohy z riadkov vstupu (vlákno príkazov prehrávača): prvá úloha aj ďalšie (prepnutie stanice).
#[derive(Debug, Default)]
pub struct CitacUloh {
    rozpracovana: Option<UlohaPrudu>,
}

impl CitacUloh {
    pub fn riadok(&mut self, r: &str) -> RiadokUlohy {
        let slovo = r.split_ascii_whitespace().next().unwrap_or_default();
        if !slovo.starts_with("PRUD_") {
            return RiadokUlohy::Iny;
        }
        let p = polia(r);
        if slovo == "PRUD_ULOHA" {
            if pole(&p, "verzia") != Some("1") {
                self.rozpracovana = None;
                return RiadokUlohy::Chyba("neznáma verzia".into());
            }
            self.rozpracovana = Some(UlohaPrudu {
                adresa: String::new(),
                hls: pole(&p, "hls") == Some("1"),
                nazov: None,
                hlavicky: Vec::new(),
                jazyk_zvuku: None,
                poradie_jazykov: Vec::new(),
            });
            return RiadokUlohy::Cast;
        }
        let Some(u) = self.rozpracovana.as_mut() else {
            return RiadokUlohy::Chyba(format!("{slovo} bez PRUD_ULOHA"));
        };
        match slovo {
            "PRUD_NAZOV" => {
                let n = pole(&p, "nazov").map(|t| String::from_utf8_lossy(&odkoduj_bajty(t)).into_owned());
                u.nazov = n.map(|t| t.chars().filter(|c| !c.is_control()).take(200).collect());
            }
            "PRUD_HLAVICKA" => {
                let (Some(m), Some(h)) = (pole(&p, "meno"), pole(&p, "hodnota")) else {
                    return RiadokUlohy::Chyba("hlavička bez mena alebo hodnoty".into());
                };
                let h = String::from_utf8_lossy(&odkoduj_bajty(h)).into_owned();
                if !platne_meno(m) || !platna_hodnota(&h) {
                    return RiadokUlohy::Chyba("neplatná hlavička".into());
                }
                if u.hlavicky.len() < NAJVIAC_HLAVICIEK {
                    u.hlavicky.push((m.to_string(), h));
                }
            }
            "PRUD_JAZYK_ZVUKU" => {
                u.jazyk_zvuku =
                    pole(&p, "jazyk").map(crate::volba_zvuku::zakladny_jazyk).filter(|j| !j.is_empty())
            }
            "PRUD_PORADIE_JAZYKOV" => {
                u.poradie_jazykov = crate::volba_zvuku::poradie_z_nastaveni(
                    &pole(&p, "jazyky")
                        .unwrap_or_default()
                        .split(',')
                        .map(str::to_string)
                        .collect::<Vec<_>>(),
                )
            }
            "PRUD_ADRESA" => u.adresa = r.strip_prefix("PRUD_ADRESA").unwrap_or_default().trim().to_string(),
            "PRUD_KONIEC" => {
                let u = self.rozpracovana.take().expect("rozpracovaná úloha");
                if u.adresa.is_empty() {
                    return RiadokUlohy::Chyba("úloha bez PRUD_ADRESA".into());
                }
                return RiadokUlohy::Hotova(u);
            }
            _ => {}
        }
        RiadokUlohy::Cast
    }
}

/// Otvorený prúd: kontajner sa otvára vo vlákne ([`Otvaranie`]); pri prúde bez dĺžky aj jeho ovládanie.
pub struct OtvorenyPrud {
    pub otvaranie: Otvaranie,
    pub zivy: Option<ZivyPrud>,
}

impl std::fmt::Debug for OtvorenyPrud {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "OtvorenyPrud({})", if self.zivy.is_some() { "priamo" } else { "HLS" })
    }
}

impl OtvorenyPrud {
    /// Zastaví sťahovanie (prepnutie stanice – staré spojenie pred novým).
    pub fn zastav(&self) {
        if let Some(z) = &self.zivy {
            z.zastav();
        }
    }
}

/// Otvorí úlohu: HLS cez [`hls::otvor`] (voľby `volby_hls` – H75: živý zoznam bez konca, hlásenie obnovy),
/// inak [`ZivyPrud`] – oboje s hlavičkami stanice, kontajner vo vlákne. H80: s [`VolbyHls::volba_zvuku`] dostane
/// kontajner s viacerými zvukovými stopami (MPEG-TS, viac PID) obal [`crate::volba_zvuku::JedenZvuk`].
pub fn otvor_prud(
    u: &UlohaPrudu,
    overenie: Option<Arc<dyn Overovac + Send + Sync>>,
    vlakno: VolbyVlakna,
    zivy: VolbyZiveho,
    volby_hls: VolbyHls,
) -> Vysledok<OtvorenyPrud> {
    let klient = KlientHttp::novy(overenie).s_hlavickami(u.hlavicky.clone());
    let a = u.adresa.clone();
    let volba = volby_hls.volba_zvuku.clone();
    let obal = move |k: Box<dyn Kontajner>| match &volba {
        Some(v) => crate::volba_zvuku::obal(k, v),
        None => k,
    };
    if u.hls {
        let st: Arc<dyn hls::Stahovac> = Arc::new(klient);
        let otvaranie = Otvaranie::spusti(
            move || Ok(obal(Box::new(hls::otvor(st, &a, volby_hls)?) as Box<dyn Kontajner>)),
            vlakno,
        )?;
        return Ok(OtvorenyPrud { otvaranie, zivy: None });
    }
    let prud = ZivyPrud::spusti(Arc::new(klient), &a, &zivy)?;
    let p = prud.clone();
    let otvaranie = Otvaranie::spusti(move || p.otvor_kontajner(&zivy).map(obal), vlakno)?;
    Ok(OtvorenyPrud { otvaranie, zivy: Some(prud) })
}

/// Rozpísané číslo stanice z riadku `PRUD_CISLO` (hodnota, počet napísaných číslic, meno stanice).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CisloPrudu {
    pub cislo: u32,
    pub cislic: u8,
    /// meno stanice s číslom (`None` = nie je v zozname)
    pub meno: Option<String>,
}

/// Riadok pre prehrávač: `PRUD_CISLO <číslo> <číslic> <meno|->`, pri `None` `PRUD_CISLO -` (skryť).
pub fn riadok_cisla(c: Option<(u32, u8, Option<&str>)>) -> String {
    match c {
        Some((cislo, cislic, meno)) => {
            let meno = meno.map_or_else(|| "-".to_string(), orchidea_media::odkaz::zakoduj);
            format!("PRUD_CISLO {cislo} {cislic} {meno}")
        }
        None => "PRUD_CISLO -".to_string(),
    }
}

/// Riadok `PRUD_CISLO`: `Some(Some(číslo))`, `Some(None)` = skryť, `None` = iný alebo chybný riadok.
pub fn cislo_z_riadku(r: &str) -> Option<Option<CisloPrudu>> {
    let zvysok = r.strip_prefix("PRUD_CISLO")?;
    let mut casti = zvysok.split_whitespace();
    let prve = casti.next()?;
    if prve == "-" {
        return casti.next().is_none().then_some(None);
    }
    let cislo = prve.parse().ok()?;
    let cislic: u8 = casti.next()?.parse().ok()?;
    let meno = match casti.next()? {
        "-" => None,
        t => crate::s3::orez_text(&String::from_utf8_lossy(&crate::s3::odkoduj_bajty(t))),
    };
    if casti.next().is_some() || cislic == 0 || cislic > 9 {
        return None;
    }
    Some(Some(CisloPrudu { cislo, cislic, meno }))
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn uloha_tam_a_spat_a_prepnutie() {
        let mut u = UlohaPrudu::nova(
            "http://iptv.priklad:8080/live/meno/heslo/123.ts",
            vec![
                ("User-Agent".into(), "VLC/3.0 LibVLC/3.0".into()),
                ("Referer".into(), "http://zoznam/?a=1&b=2".into()),
                ("Zlé meno".into(), "x".into()),
            ],
        );
        u.nazov = Some("Jednotka HD".into());
        assert!(!u.hls && UlohaPrudu::nova("https://x/a/index.M3U8?t=1", Vec::new()).hls);
        let mut v = Vec::new();
        u.zapis(&mut v).unwrap();
        let t = String::from_utf8(v.clone()).unwrap();
        assert!(t.contains("PRUD_HLAVICKA meno=User-Agent hodnota=VLC%2F3.0%20LibVLC%2F3.0\n"), "{t}");
        assert!(!t.contains("Zlé"), "neplatné meno hlavičky sa nezapíše");
        // za úlohou ovládanie a druhá úloha (prepnutie stanice)
        v.extend_from_slice(b"PAUZA\n");
        let mut druha = UlohaPrudu::nova("https://x/b.m3u8", Vec::new());
        druha.zapis(&mut v).unwrap();
        let mut c = CitacUloh::default();
        let mut hotove = Vec::new();
        let mut ine = Vec::new();
        for r in String::from_utf8(v).unwrap().lines() {
            match c.riadok(r) {
                RiadokUlohy::Hotova(x) => hotove.push(x),
                RiadokUlohy::Iny => ine.push(r.to_string()),
                RiadokUlohy::Cast => {}
                RiadokUlohy::Chyba(e) => panic!("{e}"),
            }
        }
        u.hlavicky.pop();
        druha.hlavicky.clear();
        assert_eq!(hotove, [u.clone(), druha]);
        assert_eq!(ine, ["PAUZA"]);
        // prvá úloha zo vstupu; výpis bez adresy a hodnôt hlavičiek
        let mut w = Vec::new();
        u.zapis(&mut w).unwrap();
        assert_eq!(UlohaPrudu::citaj(&mut std::io::Cursor::new(w)).unwrap(), u);
        let d = format!("{u:?}");
        assert!(!d.contains("heslo") && !d.contains("VLC") && d.contains("User-Agent"), "{d}");
    }

    #[test]
    fn zle_ulohy() {
        let mut c = CitacUloh::default();
        assert!(matches!(c.riadok("PRUD_ADRESA http://a"), RiadokUlohy::Chyba(_)), "bez PRUD_ULOHA");
        assert!(matches!(c.riadok("PRUD_ULOHA verzia=2"), RiadokUlohy::Chyba(_)));
        assert_eq!(c.riadok("PRUD_ULOHA verzia=1 hls=0"), RiadokUlohy::Cast);
        assert!(
            matches!(c.riadok("PRUD_HLAVICKA meno=X hodnota=a%0Db"), RiadokUlohy::Chyba(_)),
            "CR v hodnote"
        );
        assert_eq!(c.riadok("PRUD_ULOHA verzia=1 hls=0"), RiadokUlohy::Cast);
        assert!(matches!(c.riadok("PRUD_KONIEC"), RiadokUlohy::Chyba(_)), "bez adresy");
        let citaj = |t: &str| UlohaPrudu::citaj(&mut std::io::Cursor::new(t.as_bytes().to_vec()));
        assert!(citaj("PRUD_ULOHA verzia=1\nPRUD_ADRESA http://a\n").is_err(), "bez PRUD_KONIEC");
        assert!(citaj("STOP\nPRUD_ULOHA verzia=1\nPRUD_ADRESA http://a\nPRUD_KONIEC\n").is_ok());
    }

    #[test]
    fn riadok_cisla_tam_a_spat() {
        let r = riadok_cisla(Some((12, 2, Some("Rádio Ľ 1"))));
        assert!(r.starts_with("PRUD_CISLO 12 2 ") && !r[16..].contains(' '), "{r}");
        assert_eq!(
            cislo_z_riadku(&r),
            Some(Some(CisloPrudu { cislo: 12, cislic: 2, meno: Some("Rádio Ľ 1".into()) }))
        );
        assert_eq!(
            cislo_z_riadku("PRUD_CISLO 7 3 -"),
            Some(Some(CisloPrudu { cislo: 7, cislic: 3, meno: None }))
        );
        assert_eq!(cislo_z_riadku(&riadok_cisla(None)), Some(None));
        for zly in [
            "PRUD_CISLO",
            "PRUD_CISLO x 1 -",
            "PRUD_CISLO 1 0 -",
            "PRUD_CISLO 1 2",
            "PRUD_CISLO - x",
            "PRUD_ULOHA",
        ] {
            assert_eq!(cislo_z_riadku(zly), None, "{zly}");
        }
    }
}

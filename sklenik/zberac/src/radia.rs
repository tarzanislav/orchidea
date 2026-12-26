//! **H430 (25. 12. 2026, vlákno D) – týždenný zoznam rádií LÝRY: strana zberača** (krok R6; protokol
//! [`sklenik_korene::radia`], postup zostavenia [`lyra_radia::zostavenie`]). Rozhodnutie vlastníka 25. 12.: zoznam
//! staníc raz týždenne, **len v domácej sieti**, žiadne kliknutia ani hlasy do adresára.
//!
//! - **Krabička → zberač** (`ziadost=radia`, [`odpoved_krabicke`]): zberač, ktorý krabičkám práve odpovedá (server,
//!   alebo PC, keď server nebeží), dá najnovší `MERANIA\_radia\RADIA-RRRR-MM-DD.TXT`; rovnaký odtlačok = prázdna
//!   odpoveď. Bez súboru prázdna odpoveď – krabička ostane pri zabudovanom zozname.
//! - **Zostavenie** ([`spusti`], len server – jediný bod do internetu): raz za [`TYZDEN_DNI`] dní, v pokoji (žiadna
//!   krabička nehrá ani nemeria – [`crate::krajiny::do_pokoja`]) a pri chladnom procesore. Kurátorský zoznam
//!   z repozitára, adresár Radio Browser (najviac 1 otázka za [`TEMPO_ADRESARA`], jedno spojenie naraz, pri 429
//!   koniec kola), sonda každej stanice (najviac [`SONDA_BAJTOV`] alebo [`SONDA_CAS`], vlastné HTTP a TLS – to isté,
//!   čím hrá krabička). Nič sa neposiela okrem otázok GET; výsledok **nový súbor** (nič sa nemaže ani neprepisuje).
//!   Menej ako [`lyra_radia::zostavenie::NAJMENEJ_STANIC`] staníc (výpadok) → súbor nevznikne, ďalší pokus o 6 h.
//! - **Do denníka** len počty (staníc, neprešlých, top) – nie mená staníc ani adresy.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lyra_radia::Kodek;
use lyra_radia::zostavenie::{self as zo, Adresar, Kandidat, Sonda};
use sklenik_korene::krajiny as kk;
use sklenik_korene::radia as kr;
use sklenik_korene::zber::Sprava;

/// Nový zoznam najskôr po toľkých dňoch od posledného.
pub const TYZDEN_DNI: u32 = 7;
/// Najviac 1 otázka do adresára za tento čas.
pub const TEMPO_ADRESARA: Duration = Duration::from_secs(1);
/// Sonda prúdu: najviac toľko bajtov …
pub const SONDA_BAJTOV: usize = 32 << 10;
/// … alebo toľko času.
pub const SONDA_CAS: Duration = Duration::from_secs(8);
/// Po neúspešnom kole (výpadok siete či adresára) ďalší pokus o toľko.
const PO_CHYBE: Duration = Duration::from_secs(6 * 3600);
/// Servery adresára Radio Browser (`all.` = DNS so všetkými, potom jednotlivé).
const ADRESARE: [&str; 5] = [
    "all.api.radio-browser.info",
    "de1.api.radio-browser.info",
    "fi1.api.radio-browser.info",
    "at1.api.radio-browser.info",
    "nl1.api.radio-browser.info",
];
/// Najväčšia odpoveď adresára.
const NAJVIAC_ODPOVED: usize = 2 << 20;

fn priecinok(koren: &Path) -> PathBuf {
    koren.join(kr::PRIECINOK)
}

/// **Odpoveď krabičke** na [`kr::ZIADOST`]: najnovší zoznam (zápis), ak má krabička iný odtlačok; inak prázdna.
/// Druhá hodnota = (odtlačok, popis) odovzdaného zoznamu pre okno zberača (len veľkosť).
pub fn odpoved_krabicke(koren: &Path, sprava: &Sprava) -> (Vec<u8>, Option<(String, String)>) {
    let d = priecinok(koren);
    let Some((meno, _)) = kr::najnovsi(&d) else { return (Vec::new(), None) };
    let mut b = Vec::new();
    let citane =
        std::fs::File::open(d.join(&meno)).and_then(|f| f.take(kr::NAJVIAC as u64 + 1).read_to_end(&mut b));
    let Some(text) = citane.ok().filter(|n| *n <= kr::NAJVIAC).and_then(|_| String::from_utf8(b).ok()) else {
        return (Vec::new(), None);
    };
    let zapis = kr::do_bajtov(&text);
    let o = kr::odtlacok(&zapis);
    if sprava.pole(kr::POLE_ODTLACKU) == Some(o.as_str()) {
        return (Vec::new(), None);
    }
    let popis = format!(
        "{} staníc, {} B",
        text.lines().filter(|r| !r.starts_with('#') && !r.trim().is_empty()).count(),
        text.len()
    );
    (zapis, Some((o, popis)))
}

/// Je čas na nový zoznam? (`dnes` a dátum posledného ako číslo dňa – [`kk::dnes`]).
pub fn je_cas(posledny: Option<u32>, dnes: u32) -> bool {
    posledny.is_none_or(|p| dnes >= p + TYZDEN_DNI)
}

/// Adresár Radio Browser cez vlastné HTTPS zberača.
#[derive(Default)]
pub struct RadioBrowser {
    overenie: Option<orchidea_siet::x509::Overenie>,
    server: usize,
    posledna: Option<Instant>,
    /// adresár odpovedal 429 – do konca kola sa nepýta
    zastaveny: bool,
}

impl RadioBrowser {
    fn ziskaj(&mut self, cesta: &str) -> Result<Vec<Kandidat>, String> {
        if self.zastaveny {
            return Err("adresár žiada spomaliť (429)".into());
        }
        let mut posledna_chyba = String::from("bez servera");
        for pokus in 0..ADRESARE.len() {
            if let Some(t) = self.posledna {
                std::thread::sleep(TEMPO_ADRESARA.saturating_sub(t.elapsed()));
            }
            self.posledna = Some(Instant::now());
            let server = ADRESARE[(self.server + pokus) % ADRESARE.len()];
            let o = self.overenie.get_or_insert_with(crate::stahovanie::overenie);
            let ua = crate::krajiny::user_agent();
            let r = orchidea_siet::http::stiahni_s(
                &format!("https://{server}{cesta}"),
                &[("User-Agent", ua.as_str()), ("Accept", "application/json")],
                &mut crate::stahovanie::preloz,
                crate::stahovanie::nastavenie(o, 2),
            );
            match r {
                Ok(mut odp) if odp.hlavicka.stav == 200 => {
                    let telo =
                        odp.telo.cele(NAJVIAC_ODPOVED).map_err(|e| format!("telo ({:?})", e.kind()))?;
                    self.server = (self.server + pokus) % ADRESARE.len();
                    return kandidati_z_json(&telo);
                }
                Ok(odp) if odp.hlavicka.stav == 429 => {
                    self.zastaveny = true;
                    return Err("adresár žiada spomaliť (429)".into());
                }
                Ok(odp) => posledna_chyba = format!("HTTP {}", odp.hlavicka.stav),
                Err(_) => posledna_chyba = "spojenie s adresárom zlyhalo".into(),
            }
        }
        Err(posledna_chyba)
    }
}

impl Adresar for RadioBrowser {
    fn hladaj(&mut self, meno: &str, krajina: &str) -> Result<Vec<Kandidat>, String> {
        self.ziskaj(&format!(
            "/json/stations/search?name={}&countrycode={}&hidebroken=true&order=votes&reverse=true&limit=30",
            crate::krajiny::do_adresy(meno),
            crate::krajiny::do_adresy(krajina)
        ))
    }

    fn top(&mut self, krajina: &str) -> Result<Vec<Kandidat>, String> {
        self.ziskaj(&format!(
            "/json/stations/search?countrycode={}&hidebroken=true&order=votes&reverse=true&limit=80",
            crate::krajiny::do_adresy(krajina)
        ))
    }
}

/// Stanice z odpovede adresára (pole objektov `/json/stations/…`) – len overené adresárom (`lastcheckok` = 1)
/// a s adresou prúdu.
pub fn kandidati_z_json(telo: &[u8]) -> Result<Vec<Kandidat>, String> {
    let j = orchidea_media::json::rozober(telo).map_err(|_| "odpoveď adresára nie je JSON".to_string())?;
    Ok(j.prvky()
        .into_iter()
        .filter(|s| s.kluc("lastcheckok").and_then(|x| x.cele()) == Some(1))
        .filter_map(|s| {
            let t = |k: &str| s.kluc(k).and_then(|x| x.text()).unwrap_or_default();
            let adresa = t("url_resolved");
            (!adresa.is_empty()).then(|| Kandidat {
                uuid: t("stationuuid"),
                meno: t("name"),
                adresa,
                kodek: t("codec").to_ascii_uppercase(),
                tok: s
                    .kluc("bitrate")
                    .and_then(|x| x.cele())
                    .map_or(0, |b| b.min(u64::from(u16::MAX)) as u16),
                hlasy: s.kluc("votes").and_then(|x| x.cele()).unwrap_or(0),
            })
        })
        .collect())
}

/// Sonda prúdu cez vlastné HTTP a TLS (to isté, čím hrá krabička) – čaká na pokoj krabičiek pred každou stanicou.
#[derive(Default)]
pub struct SondaHttps {
    overenie: Option<orchidea_siet::x509::Overenie>,
}

impl Sonda for SondaHttps {
    fn sonduj(&mut self, adresa: &str) -> Result<(Kodek, u16), String> {
        // chladný systém: krabička začala hrať – sonda počká (najviac 30 min, potom ide ďalej)
        let od = Instant::now();
        while od.elapsed() < Duration::from_secs(1800) {
            let p = crate::krajiny::do_pokoja();
            if p.is_zero() {
                break;
            }
            std::thread::sleep(p.max(Duration::from_secs(5)));
        }
        let o = self.overenie.get_or_insert_with(crate::stahovanie::overenie);
        let ua = crate::krajiny::user_agent();
        let nastavenie = orchidea_siet::http::Nastavenie {
            cakanie: SONDA_CAS,
            necinnost: SONDA_CAS,
            presmerovani: 4,
            overenie: Some(o),
        };
        let mut odp = orchidea_siet::http::stiahni_s(
            adresa,
            &[("User-Agent", ua.as_str()), ("Icy-MetaData", "1")],
            &mut crate::stahovanie::preloz,
            nastavenie,
        )
        .map_err(|e| match e {
            orchidea_siet::http::Chyba::Tls(_) | orchidea_siet::http::Chyba::Zabezpecene(_) => {
                "TLS".to_string()
            }
            orchidea_siet::http::Chyba::Preklad(_) => "preklad mena".to_string(),
            orchidea_siet::http::Chyba::Spojenie(e) => format!("spojenie ({:?})", e.kind()),
            _ => "odpoveď HTTP".to_string(),
        })?;
        if odp.hlavicka.stav != 200 {
            return Err(format!("HTTP {}", odp.hlavicka.stav));
        }
        let typ = odp.hlavicka.pole("content-type").unwrap_or_default().to_string();
        let tok: u16 =
            odp.hlavicka.pole("icy-br").and_then(|t| t.split(',').next()?.trim().parse().ok()).unwrap_or(0);
        let (mut d, mut kus, zaciatok) = (Vec::with_capacity(SONDA_BAJTOV), [0u8; 4096], Instant::now());
        while d.len() < SONDA_BAJTOV && zaciatok.elapsed() < SONDA_CAS {
            match odp.telo.read(&mut kus) {
                Ok(0) | Err(_) => break,
                Ok(n) => d.extend_from_slice(&kus[..n]),
            }
        }
        let f = zo::rozpoznaj(&typ, &d).ok_or_else(|| format!("neznámy formát ({} B)", d.len()))?;
        let k = zo::hratelny(f).ok_or_else(|| format!("formát {f} LÝRA zatiaľ nehrá"))?;
        Ok((k, tok))
    }
}

/// Jedno kolo: zostavenie a zápis nového súboru. Vráti riadok do denníka; `Err` = súbor nevznikol.
pub fn kolo(
    koren: &Path,
    adresar: &mut dyn Adresar,
    sonda: &mut dyn Sonda,
    dnes: u32,
) -> Result<String, String> {
    let (kurator, top) = zo::citaj_kurator(zo::KURATOR)?;
    let v = zo::zostav(&kurator, &top, adresar, sonda);
    let topy: Vec<String> = v.top.iter().map(|(k, n, c)| format!("{k} {n}/{c}")).collect();
    let pocty = format!(
        "staníc {}, z kurátorského zoznamu neprešlo {}, top {}",
        v.stanice.len(),
        v.chyby.iter().filter(|(id, _)| !id.starts_with("top ")).count(),
        topy.join(", ")
    );
    if v.stanice.len() < zo::NAJMENEJ_STANIC {
        return Err(format!("{pocty} – menej ako {}, súbor nevznikol", zo::NAJMENEJ_STANIC));
    }
    let datum = kk::datum(dnes);
    let text = zo::do_textu(&v.stanice, &datum);
    if text.len() > kr::NAJVIAC {
        return Err(format!("{pocty} – zoznam je väčší ako {} B", kr::NAJVIAC));
    }
    let d = priecinok(koren);
    std::fs::create_dir_all(&d).map_err(|e| format!("priečinok ({:?})", e.kind()))?;
    // nič sa neprepisuje: súbor dňa vznikne len raz (`create_new`)
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(d.join(kr::meno_suboru(&datum)))
        .map_err(|e| format!("súbor ({:?})", e.kind()))?;
    use std::io::Write;
    f.write_all(text.as_bytes()).and_then(|_| f.sync_all()).map_err(|e| format!("zápis ({:?})", e.kind()))?;
    Ok(pocty)
}

/// **Vlákno týždenného zoznamu (len server zberača).** Spí, kým nie je čas ([`je_cas`]), pokoj a chladný procesor.
pub fn spusti(koren: PathBuf, hlas: std::sync::Arc<dyn Fn(&str) + Send + Sync>) {
    let _ = std::thread::Builder::new().name("radia".into()).spawn(move || {
        let mut v_teple = false;
        loop {
            let dnes = kk::dnes();
            let posledny = kr::najnovsi(&priecinok(&koren)).and_then(|(_, datum)| kk::den_z_datumu(&datum));
            if !je_cas(posledny, dnes) {
                std::thread::sleep(Duration::from_secs(6 * 3600));
                continue;
            }
            let pokoj = crate::krajiny::do_pokoja();
            if !pokoj.is_zero() {
                std::thread::sleep(pokoj.max(Duration::from_secs(60)));
                continue;
            }
            if crate::krajiny::teplota().is_some_and(|t| t >= crate::krajiny::TEPLO_MC) {
                if !v_teple {
                    v_teple = true;
                    hlas("rádiá: týždenný zoznam čaká – procesor servera je teplý");
                }
                std::thread::sleep(Duration::from_secs(600));
                continue;
            }
            v_teple = false;
            let od = Instant::now();
            let r = kolo(&koren, &mut RadioBrowser::default(), &mut SondaHttps::default(), dnes);
            let trvanie = od.elapsed().as_secs();
            match r {
                Ok(t) => hlas(&format!("rádiá (H430): nový týždenný zoznam – {t} ({trvanie} s)")),
                Err(e) => {
                    hlas(&format!("rádiá (H430): týždenný zoznam sa nepodaril – {e}; ďalší pokus o 6 h"));
                    std::thread::sleep(PO_CHYBE);
                }
            }
        }
    });
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn docasny(meno: &str) -> PathBuf {
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        // vo WebAssembly (WASI) v pracovnom priečinku – temp_dir tam nie je
        let zaklad = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let d = zaklad.join(format!("orchidea-zberac-radia-{meno}-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// Skúšobný adresár a sonda: každá adresa hrá, adresár vráti pre hľadanie jednu stanicu s menom hľadania.
    struct Vsetko {
        sond: usize,
    }

    impl Adresar for Vsetko {
        fn hladaj(&mut self, meno: &str, krajina: &str) -> Result<Vec<Kandidat>, String> {
            Ok(vec![Kandidat {
                uuid: format!("{meno}-{krajina}"),
                meno: meno.into(),
                adresa: format!("https://skuska.example/{}", crate::krajiny::do_adresy(meno)),
                kodek: "MP3".into(),
                tok: 128,
                hlasy: 1,
            }])
        }
        fn top(&mut self, _: &str) -> Result<Vec<Kandidat>, String> {
            Ok(Vec::new())
        }
    }

    impl Sonda for Vsetko {
        fn sonduj(&mut self, _: &str) -> Result<(Kodek, u16), String> {
            self.sond += 1;
            Ok((Kodek::Aac, 128))
        }
    }

    struct Nic;

    impl Adresar for Nic {
        fn hladaj(&mut self, _: &str, _: &str) -> Result<Vec<Kandidat>, String> {
            Err("spojenie".into())
        }
        fn top(&mut self, _: &str) -> Result<Vec<Kandidat>, String> {
            Err("spojenie".into())
        }
    }

    impl Sonda for Nic {
        fn sonduj(&mut self, _: &str) -> Result<(Kodek, u16), String> {
            Err("spojenie".into())
        }
    }

    fn sprava(odtlacok: Option<&str>) -> Sprava {
        let s = Sprava::nova().s("ziadost", kr::ZIADOST);
        match odtlacok {
            Some(o) => s.s(kr::POLE_ODTLACKU, o),
            None => s,
        }
    }

    #[test]
    fn h430_kolo_subor_a_odpoved() {
        let k = docasny("kolo");
        assert_eq!(odpoved_krabicke(&k, &sprava(None)), (Vec::new(), None), "bez zoznamu prázdne");
        let dnes = kk::den_z_datumu("2026-12-27").unwrap();
        let mut v = Vsetko { sond: 0 };
        let mut s = Vsetko { sond: 0 };
        let r = kolo(&k, &mut v, &mut s, dnes).unwrap();
        assert!(r.starts_with("staníc "), "{r}");
        assert!(s.sond >= 40);
        let subor = k.join("_radia").join("RADIA-2026-12-27.TXT");
        let text = std::fs::read_to_string(&subor).unwrap();
        let z = lyra_radia::Zoznam::citaj(&text);
        assert!(z.zamietnute().is_empty() && z.stanice().len() >= zo::NAJMENEJ_STANIC);
        assert!(!r.contains("https://") && !r.contains("Devín"), "do denníka len počty");
        // druhé kolo v ten istý deň súbor neprepíše
        assert!(kolo(&k, &mut Vsetko { sond: 0 }, &mut Vsetko { sond: 0 }, dnes).is_err());
        // odpoveď: celý zápis, potom s tým istým odtlačkom prázdna
        let (d, p) = odpoved_krabicke(&k, &sprava(None));
        assert_eq!(kr::z_bajtov(&d).unwrap(), text);
        let (o, popis) = p.unwrap();
        assert!(popis.contains(" staníc, ") && !popis.contains("http"));
        assert_eq!(odpoved_krabicke(&k, &sprava(Some(&o))), (Vec::new(), None));
        assert_eq!(odpoved_krabicke(&k, &sprava(Some("iny"))).0, d);
        // čas: o týždeň znova
        assert!(!je_cas(Some(dnes), dnes + 6) && je_cas(Some(dnes), dnes + 7) && je_cas(None, dnes));
        let _ = std::fs::remove_dir_all(&k);
    }

    #[test]
    fn h430_vypadok_siete_subor_nevznikne() {
        let k = docasny("vypadok");
        let e = kolo(&k, &mut Nic, &mut Nic, kk::den_z_datumu("2026-12-27").unwrap()).unwrap_err();
        assert!(e.contains("staníc 0") && e.contains("súbor nevznikol"), "{e}");
        assert_eq!(kr::najnovsi(&k.join("_radia")), None);
        let _ = std::fs::remove_dir_all(&k);
    }

    #[test]
    fn h430_kandidati_z_odpovede_adresara() {
        let j = br#"[{"stationuuid":"u-1","name":"Radio A","url_resolved":"https://a.example/s","codec":"mp3","bitrate":128,"votes":5,"lastcheckok":1},
                     {"stationuuid":"u-2","name":"B","url_resolved":"","codec":"AAC","bitrate":64,"votes":9,"lastcheckok":1},
                     {"stationuuid":"u-3","name":"C","url_resolved":"https://c.example/s","codec":"AAC","bitrate":64,"votes":9,"lastcheckok":0}]"#;
        let v = kandidati_z_json(j).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(
            (v[0].meno.as_str(), v[0].kodek.as_str(), v[0].tok, v[0].hlasy),
            ("Radio A", "MP3", 128, 5)
        );
        assert!(kandidati_z_json(b"<html>").is_err());
    }
}

//! **H240 – šetriče s fotkami z voľných zdrojov na serveri zberača a v zdieľanom priečinku** (vlastník 11. 12.
//! 22:35–22:37: „server zberača je len voliteľný domáci pomocník“; 12. 12. 09:09: „stiahni k nám do zdieľaného
//! adresára – všetky, aby náhodou nezanikli … nech tam postupne pribúdajú obrázky … pravidelne aktualizované balíčky
//! v zip“; 09:24: žiadne duplikáty).
//!
//! - **Sťahovanie – len server zberača** (krabička č. 7, [`spusti_stahovanie`]): ten istý kód ako krabička
//!   ([`sklenik_korene::setrice::Stahovanie::krok`], úprava obrázka `orchidea_formaty::zmensenie::jpeg_na_obrazovku`)
//!   do `MERANIA\_setrice\<balík>\` – **všetky** obrázky balíka (poistka 5000), **nič sa nemaže, len pribúda**
//!   (ZOZNAM.TXT len rastie – synchronizácia ho prenesie na PC ako ostatné súbory). V pokoji (žiadne meranie ani
//!   prehrávanie krabičky 10 min – ako krajiny H217), pod 70 °C, **najviac jeden krok za minútu**, pri 429 a 5xx
//!   `Retry-After`; prejdený zdroj znova o 7 dní (nové obrázky).
//! - **Balíky zip** ([`spusti_balicky`], server aj PC): `_setrice\balicky\<balík>.zip` a `vsetky-setrice.zip`
//!   (vlastný zápis – PKWARE APPNOTE, uložené) – **zostaví si ich každý zberač zo svojich obrázkov** (na PC teda
//!   v zdieľanom priečinku vlastníka), nanajvýš raz za 24 h a len keď pribudli obrázky; synchronizácia ich
//!   neprenáša (inak by sa veľké prepisované súbory porovnávali pri každej synchronizácii).
//! - **Denník:** len počty a mená balíkov.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sklenik_korene::setrice as st;

/// Úprava obrázka – tá istá funkcia ako na krabičke (vlastný dekodér a kodér JPEG).
pub fn uprav(d: &[u8], z: st::Zobrazenie) -> Result<Vec<u8>, String> {
    orchidea_formaty::zmensenie::jpeg_na_obrazovku(d, st::SIRKA, st::VYSKA, z == st::Zobrazenie::Vyplnit)
        .map_err(|e| e.to_string())
}

/// Najmenší odstup krokov sťahovania (jeden krok za minútu).
const ODSTUP: Duration = Duration::from_secs(60);
/// Prejdený zdroj sa skúsi znova (nové obrázky v kategóriách) o 7 dní.
const ZNOVA_PO: Duration = Duration::from_secs(7 * 86_400);
/// Balíky zip najskôr raz za 24 h.
const ZIP_NAJSKOR_PO: Duration = Duration::from_secs(86_400);
/// H246: text chyby balíka zip v denníku (po chybe ďalší pokus o 24 h).
const NEZAPISANY: &str = "sa nezapísal";

/// H246: bajty súborov priamo v priečinku (balík `_setrice\<balík>\`).
fn velkost_priamo(d: &Path) -> u64 {
    std::fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.metadata().ok().filter(|m| m.is_file()).map(|m| m.len()))
        .sum()
}

/// Vlastné HTTPS zberača (overenie autorít Mozilla), `User-Agent` podľa pravidiel Wikimedia.
struct Https {
    ua: String,
    overenie: Option<orchidea_siet::x509::Overenie>,
}

impl st::Siet for Https {
    fn ziskaj(&mut self, adresa: &str, najviac: usize) -> Result<Vec<u8>, st::ChybaZdroja> {
        use orchidea_siet::http::Chyba;
        let o = self.overenie.get_or_insert_with(crate::stahovanie::overenie);
        // H252: aj `Accept` (403 rozhrania múzea bez nej)
        let polia = [("User-Agent", self.ua.as_str()), ("Accept", st::ACCEPT)];
        let mut odp = orchidea_siet::http::stiahni_s(
            adresa,
            &polia,
            &mut crate::stahovanie::preloz,
            crate::stahovanie::nastavenie(o, 3),
        )
        .map_err(|e| {
            st::ChybaZdroja::Ina(match e {
                Chyba::Tls(_) | Chyba::Zabezpecene(_) => "šifrované spojenie (TLS) zlyhalo".into(),
                Chyba::Preklad(_) => "preklad mena servera zlyhal".into(),
                Chyba::Spojenie(e) => format!("spojenie ({:?})", e.kind()),
                _ => "odpoveď HTTP sa nedá prečítať".into(),
            })
        })?;
        match odp.hlavicka.stav {
            200 => odp.telo.cele(najviac).map_err(|e| st::ChybaZdroja::Ina(format!("telo ({:?})", e.kind()))),
            429 | 500..=599 => Err(st::ChybaZdroja::Pockaj(st::cakanie_po(odp.hlavicka.pole("retry-after")))),
            // H252: 403 (ochrana pred robotmi, dočasný limit) – neskôr znova, nie chyba balíka
            403 => Err(st::ChybaZdroja::Pockaj(st::CAKANIE_PO_403_S)),
            s => Err(st::ChybaZdroja::Ina(format!("HTTP {s}"))),
        }
    }
}

/// Priečinok balíkov v koreni meraní.
pub fn priecinok(koren: &Path) -> PathBuf {
    koren.join(st::PRIECINOK_ZBERACA)
}

/// **Sťahovanie na serveri zberača** – vlákno: v pokoji a chlade jeden krok za minútu po kruhu cez balíky.
pub fn spusti_stahovanie(koren: PathBuf, hlas: Arc<dyn Fn(&str) + Send + Sync>) {
    let _ = std::thread::Builder::new().name("setrice".into()).spawn(move || {
        let dir = priecinok(&koren);
        let baliky = st::baliky();
        hlas(&format!(
            "šetriče s fotkami (H240): server sťahuje balíky {} do {}\\ (len pribúda)",
            baliky.iter().map(|b| b.meno.as_str()).collect::<Vec<_>>().join(", "),
            st::PRIECINOK_ZBERACA
        ));
        let mut siet =
            Https { ua: st::user_agent("zberac", &crate::aktualizacia::vlastna_verzia()), overenie: None };
        let mut stavy: Vec<(st::Stahovanie, Option<Instant>, u32)> =
            baliky.iter().map(|_| (st::Stahovanie::default(), None, 0)).collect();
        let mut kolo = 0usize;
        let mut v_teple = false;
        loop {
            let pokoj = crate::krajiny::do_pokoja();
            if !pokoj.is_zero() {
                std::thread::sleep(pokoj.max(Duration::from_secs(5)));
                continue;
            }
            if crate::krajiny::teplota().is_some_and(|t| t >= crate::krajiny::TEPLO_MC) {
                if !v_teple {
                    v_teple = true;
                    hlas("šetriče s fotkami: sťahovanie čaká – procesor servera je teplý");
                }
                std::thread::sleep(Duration::from_secs(60));
                continue;
            }
            v_teple = false;
            let teraz = Instant::now();
            let Some(i) = (0..baliky.len())
                .map(|j| (kolo + j) % baliky.len())
                .find(|&j| stavy[j].1.is_none_or(|t| teraz >= t))
            else {
                std::thread::sleep(Duration::from_secs(600));
                continue;
            };
            kolo = i + 1;
            let b = &baliky[i];
            let (s, pokoj_do, chyb) = &mut stavy[i];
            *pokoj_do = None;
            let k = s.krok(&dir, b, &mut siet, &uprav, st::Limity::SERVER);
            let mut cakaj = ODSTUP;
            let riadok = match &k {
                st::Krok::Obrazok { .. } => {
                    *chyb = 0;
                    None
                }
                st::Krok::Otazka { novych, preskocenych } => {
                    *chyb = 0;
                    Some(format!(
                        "šetriče s fotkami: {} – otázka: nových {novych}, preskočených {preskocenych}",
                        b.meno
                    ))
                }
                st::Krok::Plny => {
                    *pokoj_do = Some(teraz + ZNOVA_PO);
                    Some(format!(
                        "šetriče s fotkami: {} – poistka {} obrázkov",
                        b.meno,
                        st::NAJVIAC_POLOZIEK_SERVERA
                    ))
                }
                st::Krok::Vycerpane => {
                    s.znova();
                    *pokoj_do = Some(teraz + ZNOVA_PO);
                    Some(format!(
                        "šetriče s fotkami: {} – zdroj prejdený, obrázkov {} – znova o 7 dní",
                        b.meno,
                        st::pocet_obrazkov(&dir.join(&b.meno))
                    ))
                }
                st::Krok::Pockaj(sek) => {
                    cakaj = Duration::from_secs(*sek).max(ODSTUP);
                    Some(format!("šetriče s fotkami: zdroj je preťažený – čakanie {sek} s"))
                }
                st::Krok::Chyba(e) => {
                    *chyb += 1;
                    if *chyb >= 3 {
                        *pokoj_do = Some(teraz + Duration::from_secs(1800));
                    }
                    Some(format!("šetriče s fotkami: {} – {e}", b.meno))
                }
            };
            if let Some(r) = riadok {
                hlas(&r);
            }
            std::thread::sleep(cakaj);
        }
    });
}

/// Treba zostaviť balík zip `zip` zo zoznamov `zoznamy`: zip nie je, alebo je starší ako 24 h a niektorý zoznam je
/// novší ako on.
pub fn treba_zip(zip: &Path, zoznamy: &[PathBuf], teraz: std::time::SystemTime) -> bool {
    let cas = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let novsi = zoznamy.iter().filter_map(|z| cas(z)).max();
    match (cas(zip), novsi) {
        (_, None) => false,
        (None, Some(_)) => true,
        (Some(z), Some(n)) => n > z && teraz.duration_since(z).unwrap_or_default() >= ZIP_NAJSKOR_PO,
    }
}

/// **Balíky zip** v `dir` (`_setrice`): `balicky/<balík>.zip` (balíky s obrázkami) a `balicky/vsetky-setrice.zip`,
/// keď treba ([`treba_zip`]); zápis do dočasného súboru a premenovanie. Vráti riadky do denníka.
pub fn zostav_balicky(dir: &Path, teraz: std::time::SystemTime) -> Vec<String> {
    let mut riadky = Vec::new();
    let ciel = dir.join(st::PRIECINOK_BALICKOV);
    let mena: Vec<String> =
        st::baliky().into_iter().map(|b| b.meno).filter(|m| st::pocet_obrazkov(&dir.join(m)) > 0).collect();
    if mena.is_empty() {
        return riadky;
    }
    let unix = teraz.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let mut ulohy: Vec<(String, Vec<&str>)> =
        mena.iter().map(|m| (format!("{m}.zip"), vec![m.as_str()])).collect();
    ulohy.push((st::VSETKY_ZIP.to_string(), mena.iter().map(String::as_str).collect()));
    for (meno, baliky) in ulohy {
        let zip = ciel.join(&meno);
        let zoznamy: Vec<PathBuf> = baliky.iter().map(|b| dir.join(b).join(st::ZOZNAM)).collect();
        if !treba_zip(&zip, &zoznamy, teraz) {
            continue;
        }
        // H246: bez ZIP64 najviac 4 GiB – väčší balík sa ani nezačne (inak gigabajty čítania a zápisu nadarmo)
        let bajtov: u64 = baliky.iter().map(|b| velkost_priamo(&dir.join(b))).sum();
        if bajtov >= u64::from(u32::MAX) - (64 << 20) {
            riadky.push(format!("šetriče s fotkami: balík {meno} {NEZAPISANY} (nad 4 GiB – ZIP64 nie)"));
            continue;
        }
        let docasny = ciel.join(format!("{meno}.tmp"));
        let r = std::fs::create_dir_all(&ciel)
            .and_then(|_| std::fs::File::create(&docasny))
            .and_then(|f| st::zapis_zip(dir, &baliky, std::io::BufWriter::new(f), unix))
            .and_then(|x| std::fs::rename(&docasny, &zip).map(|_| x));
        match r {
            Ok((n, bajtov)) => riadky.push(format!(
                "šetriče s fotkami: balík {meno} – obrázkov {n}, {} MB",
                bajtov.div_ceil(1 << 20)
            )),
            Err(e) => {
                let _ = std::fs::remove_file(&docasny);
                riadky.push(format!("šetriče s fotkami: balík {meno} {NEZAPISANY} ({:?})", e.kind()));
            }
        }
    }
    riadky
}

/// **Balíky zip** – vlákno (server aj PC): raz za hodinu skontroluje, či treba zostaviť ([`zostav_balicky`]).
pub fn spusti_balicky(koren: PathBuf, hlas: Arc<dyn Fn(&str) + Send + Sync>) {
    let _ = std::thread::Builder::new().name("setrice-zip".into()).spawn(move || {
        // po štarte počkať – zberač najprv vybaví krabičky a synchronizáciu
        std::thread::sleep(Duration::from_secs(300));
        loop {
            let riadky = zostav_balicky(&priecinok(&koren), std::time::SystemTime::now());
            for r in &riadky {
                hlas(r);
            }
            // H246: po chybe (plný disk, nad 4 GiB) znova až o 24 h – nie každú hodinu gigabajty nadarmo
            let chyba = riadky.iter().any(|r| r.contains(NEZAPISANY));
            std::thread::sleep(if chyba { ZIP_NAJSKOR_PO } else { Duration::from_secs(3600) });
        }
    });
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::time::SystemTime;

    fn priecinok(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("h240z-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    struct Siet(usize);

    const ODPOVED: &str = r#"{"query":{"pages":[{"title":"File:Tatry.jpg","imageinfo":[{
        "thumburl":"https://upload.example/1920px-Tatry.jpg","thumbwidth":1920,"thumbheight":1080,
        "width":4000,"height":2250,"mime":"image/jpeg",
        "extmetadata":{"Artist":{"value":"Peter"},"License":{"value":"cc-by-4.0"}}}]}]}}"#;

    impl st::Siet for Siet {
        fn ziskaj(&mut self, a: &str, _: usize) -> Result<Vec<u8>, st::ChybaZdroja> {
            self.0 += 1;
            if a.starts_with(st::API_COMMONS) {
                return Ok(ODPOVED.as_bytes().to_vec());
            }
            use orchidea_formaty::obraz::{Model, Obraz, Vzorky};
            let o =
                Obraz::novy(1920, 1080, Model::Rgb, false, Vzorky::U8(vec![120; 1920 * 1080 * 3])).unwrap();
            Ok(orchidea_formaty::jpeg::zapis(&o, &Default::default()).unwrap())
        }
    }

    /// **H240 – server zberača:** krok sťahovania tým istým kódom ako krabička do `_setrice\<balík>\`, balíky zip
    /// (`<balík>.zip` a `vsetky-setrice.zip`) len keď treba – druhýkrát v ten istý deň nie; balík zip sa dá
    /// importovať (ZOZNAM.TXT a obrázok); súbory v `balicky\` synchronizácia neprenáša.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h240_server_stahuje_a_zostavi_zip() {
        let koren = priecinok("server");
        let dir = super::priecinok(&koren);
        let b = st::balik("slovensko").unwrap();
        let mut s = st::Stahovanie::default();
        let mut siet = Siet(0);
        assert!(matches!(
            s.krok(&dir, &b, &mut siet, &uprav, st::Limity::SERVER),
            st::Krok::Otazka { novych: 1, .. }
        ));
        assert!(matches!(s.krok(&dir, &b, &mut siet, &uprav, st::Limity::SERVER), st::Krok::Obrazok { .. }));
        let teraz = SystemTime::now();
        let r = zostav_balicky(&dir, teraz);
        assert_eq!(r.len(), 2, "{r:?}");
        assert!(r.iter().all(|x| x.contains("obrázkov 1")), "{r:?}");
        let zip = dir.join("balicky").join("slovensko.zip");
        assert!(zip.is_file() && dir.join("balicky").join(st::VSETKY_ZIP).is_file());
        assert!(zostav_balicky(&dir, teraz).is_empty(), "bez zmeny nič");
        assert!(
            zostav_balicky(&dir, teraz + Duration::from_secs(2 * 86_400)).is_empty(),
            "zoznam sa nezmenil"
        );
        // import balíka zip na krabičku
        let karta = priecinok("server-karta");
        let i = st::importuj(std::fs::File::open(&zip).unwrap(), &karta, st::NAJVIAC_BAJTOV_KARTY).unwrap();
        assert_eq!(i.novych, 1);
        // synchronizácia balíky zip neprenáša, obrázky a zoznam áno
        assert!(crate::synchronizacia::vynechat("_setrice/balicky/slovensko.zip"));
        assert!(!crate::synchronizacia::vynechat("_setrice/slovensko/ZOZNAM.TXT"));
        assert!(crate::synchronizacia::vynechat("_setrice/slovensko/ZOZNAM.TXT.tmp"));
        for d in [koren, karta] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// **H240:** kedy zostaviť zip – chýba (áno), novší zoznam a zip starší ako deň (áno), mladší (nie), bez zoznamu
    /// (nie).
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h240_kedy_zostavit_zip() {
        let d = priecinok("kedy");
        let (zip, zoz) = (d.join("a.zip"), d.join("ZOZNAM.TXT"));
        let teraz = SystemTime::now();
        assert!(!treba_zip(&zip, std::slice::from_ref(&zoz), teraz));
        std::fs::write(&zoz, b"x").unwrap();
        assert!(treba_zip(&zip, std::slice::from_ref(&zoz), teraz));
        std::fs::write(&zip, b"z").unwrap();
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(&zoz, b"xy").unwrap();
        assert!(!treba_zip(&zip, std::slice::from_ref(&zoz), teraz), "zip mladší ako 24 h");
        assert!(treba_zip(&zip, std::slice::from_ref(&zoz), teraz + Duration::from_secs(90_000)));
        let _ = std::fs::remove_dir_all(&d);
    }
}

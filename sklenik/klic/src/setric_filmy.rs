//! **H216 – šetrič „Filmy zo servera médií“** (vlákno A, 11. 12. 2026; vlastník 9. 12., bod 41b: „plagáty/pozadia
//! filmov na celú obrazovku“; návrh H185 §3). Pozadia filmov a seriálov zo servera médií (S3) na celú obrazovku,
//! vpravo dole „Názov (rok)“ – cez tú istú službu ako rodinný album ([`crate::setric_album::SluzbaAlbumu`]: jedno
//! vlákno s nízkou prioritou, vždy len ďalší obrázok, tepelná brána, obrázok sa dekóduje raz – rovno na plátno
//! šetriča).
//!
//! - **Počas šetriča žiadna sieť:** obrázky len z **pamäte plagátov na karte** (`ORCHIDEA/PAMAT/PLAGATY/` –
//!   [`crate::plagaty::Plagaty::z_karty`]), ktoré S3 stiahlo pri prezeraní (detail, banner). Podpísané adresy S3
//!   (`sig`, `exp`) tak nevadia – kľúč pamäte je adresa bez podpisu ([`crate::plagaty::kluc_obrazka`]).
//! - **Katalóg bez siete:** domov S3 a strany knižnice v pamäti procesu (H71, H99 – z karty po štarte, zo servera
//!   pri otvorení) – id, názov, rok a odkaz pozadia; úplnú adresu zloží základ posledného klienta S3
//!   ([`crate::s3::adresa_obrazka_bez_klienta`]). Do zoznamu idú len filmy a seriály, ktorých pozadie **je na karte**
//!   (index karty, bez čítania súborov).
//! - **Na celú obrazovku:** stred orezaný na pomer strán plátna ([`crate::setric_album::ZdrojAlbumu::vyplnit`]).
//! - **Súkromie:** názvy filmov len na TV, nikdy do denníka ani zberaču – v denníku len počty
//!   (`TV šetrič: album – N fotiek …` hovorí služba; tu `TV šetrič: filmy S3 – kandidátov K, na karte N`).
//! - Bez pozadí na karte → služba pošle `Ziadna` → Nočná orchidea (pri striedaní ďalší šetrič).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, mpsc};

use crate::plagaty::Ziadost;
use crate::setric_album::{ZdrojAlbumu, ZoznamFotiek};

/// Najviac kandidátov (domov S3 a strany knižnice – rádovo stovky položiek).
pub const NAJVIAC_KANDIDATOV: usize = 600;
/// Šírka žiadosti pozadia – ako detail S3 (C `s3::detail`: celá šírka 1920 bodov); iná šírka toho istého obrázka na
/// karte sa nájde tiež (H60 – banner, mierka 4K).
pub const SIRKA_POZADIA: usize = 1920;
/// Najviac znakov názvu v popise (dlhší skráti obrazovka výpustkou).
const NAJVIAC_ZNAKOV: usize = 80;

/// Kandidát šetriča – názov, rok a žiadosť služby plagátov (len na hľadanie na karte).
#[derive(Clone)]
pub struct Kandidat {
    pub nazov: String,
    pub rok: Option<u32>,
    pub ziadost: Ziadost,
}

impl std::fmt::Debug for Kandidat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // súkromie: názov ani adresa nikdy do `Debug`
        write!(f, "Kandidat(rok {:?})", self.rok)
    }
}

/// Popis na obrazovku: „Názov (rok)“ (bez roku len názov).
pub fn popis_filmu(nazov: &str, rok: Option<u32>) -> String {
    let n: String =
        nazov.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NAJVIAC_ZNAKOV).collect();
    match rok {
        Some(r) if (1870..=2200).contains(&r) => format!("{n} ({r})"),
        _ => n,
    }
}

/// Kandidáti zo súhrnov položiek S3 (filmy a seriály s pozadím; každé pozadie raz) – `adresa` zloží úplnú adresu
/// z odkazu servera (bez nej – klient S3 ešte nebol – nič).
pub fn kandidati(
    polozky: impl IntoIterator<Item = lyra_s3::typy::SuhrnPolozky>,
    adresa: impl Fn(&str) -> Option<String>,
) -> Vec<Kandidat> {
    use lyra_s3::typy::DruhPolozky;
    let mut videne = std::collections::HashSet::new();
    let mut v = Vec::new();
    for p in polozky {
        if v.len() >= NAJVIAC_KANDIDATOV {
            break;
        }
        if !matches!(p.druh, DruhPolozky::Film | DruhPolozky::Serial) || p.nazov.trim().is_empty() {
            continue;
        }
        let Some(odkaz) = p.obrazky.pozadie.as_deref() else { continue };
        let Some(a) = adresa(odkaz) else { continue };
        if !videne.insert(crate::plagaty::kluc_obrazka(&a)) {
            continue;
        }
        v.push(Kandidat {
            nazov: p.nazov.clone(),
            rok: p.rok,
            ziadost: Ziadost {
                kluc: p.id.clone(),
                adresy: vec![a],
                sirka: SIRKA_POZADIA,
                povolena: None,
                titul: None,
            },
        });
    }
    v
}

/// Meno kandidáta v zozname služby – odtlačok kľúča pamäte (nikdy názov ani adresa; stabilné – poradie bez
/// opakovania prežije ďalší šetrič, kým sa zoznam nezmení).
fn meno(k: &Kandidat) -> PathBuf {
    let h = crate::plagaty::kluc_obrazka(&k.ziadost.adresy[0])
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3));
    PathBuf::from(format!("{h:016x}"))
}

/// Ktoré žiadosti majú obrázok na karte ([`crate::plagaty::Plagaty::na_karte`]).
pub type NaKarte = Box<dyn Fn(&[Ziadost]) -> Vec<bool> + Send>;
/// Bajty obrázka len z karty ([`crate::plagaty::Plagaty::z_karty`]).
pub type CitajZKarty = Box<dyn Fn(&Ziadost) -> Option<Vec<u8>> + Send>;

/// Katalóg (kandidáti v pamäti procesu), index karty a čítanie z karty – na krabičke služba plagátov, v skúškach
/// náhrady.
pub struct ZdrojFilmov {
    pub katalog: Box<dyn Fn() -> Vec<Kandidat> + Send>,
    pub na_karte: NaKarte,
    pub citaj: CitajZKarty,
    pub zaznam: Box<dyn Fn(String) + Send>,
    /// zoznam posledného šetriča (meno → kandidát)
    zoznam: Mutex<Vec<(PathBuf, Kandidat)>>,
}

impl ZdrojFilmov {
    pub fn novy(
        katalog: Box<dyn Fn() -> Vec<Kandidat> + Send>,
        na_karte: NaKarte,
        citaj: CitajZKarty,
        zaznam: Box<dyn Fn(String) + Send>,
    ) -> ZdrojFilmov {
        ZdrojFilmov { katalog, na_karte, citaj, zaznam, zoznam: Mutex::new(Vec::new()) }
    }

    fn kandidat(&self, cesta: &Path) -> Option<Kandidat> {
        let z = self.zoznam.lock().unwrap_or_else(|e| e.into_inner());
        z.iter().find(|(m, _)| m == cesta).map(|(_, k)| k.clone())
    }
}

impl ZdrojAlbumu for ZdrojFilmov {
    fn zoznam(&self) -> io::Result<ZoznamFotiek> {
        let k = (self.katalog)();
        let ziadosti: Vec<Ziadost> = k.iter().map(|x| x.ziadost.clone()).collect();
        let je = (self.na_karte)(&ziadosti);
        let mut v: Vec<(PathBuf, Kandidat)> =
            k.into_iter().zip(je).filter(|(_, je)| *je).map(|(x, _)| (meno(&x), x)).collect();
        // poradie mien (zoznam nezávisí od poradia radov domova)
        v.sort_by(|a, b| a.0.cmp(&b.0));
        (self.zaznam)(format!(
            "TV šetrič: filmy S3 – kandidátov {}, pozadí na karte {}",
            ziadosti.len(),
            v.len()
        ));
        let fotky = v.iter().map(|(m, _)| m.clone()).collect();
        *self.zoznam.lock().unwrap_or_else(|e| e.into_inner()) = v;
        Ok(ZoznamFotiek { fotky, nad_limit: false, chyby: 0 })
    }

    fn citaj(&self, cesta: &Path) -> io::Result<Vec<u8>> {
        let k = self.kandidat(cesta).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        (self.citaj)(&k.ziadost).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }

    fn popis(&self, cesta: &Path) -> Vec<String> {
        self.kandidat(cesta).map(|k| vec![popis_filmu(&k.nazov, k.rok)]).unwrap_or_default()
    }

    fn vyplnit(&self) -> bool {
        true
    }
}

/// Služba šetriča Filmy na krabičke: katalóg z pamäte S3 procesu (`katalog`), obrázky zo služby plagátov (karta);
/// obrázky idú do kanála slučky Domova ako správy albumu. Bez služby plagátov `None` (Nočná orchidea).
pub fn spusti_so_zdrojom<V: Send + 'static>(
    katalog: Box<dyn Fn() -> Vec<Kandidat> + Send>,
    odosli: mpsc::Sender<V>,
    sprava: fn(crate::setric_album::SpravaAlbumu) -> V,
) -> Option<crate::setric_album::SluzbaAlbumu> {
    let Some(pl) = crate::plagaty::sluzba() else {
        println!("TV šetrič: filmy S3 – služba plagátov nebeží – Nočná orchidea");
        return None;
    };
    let zdroj = ZdrojFilmov::novy(
        katalog,
        Box::new(move |z| pl.na_karte(z)),
        Box::new(move |z| pl.z_karty(z)),
        Box::new(|r| println!("{r}")),
    );
    match crate::setric_album::SluzbaAlbumu::spusti(
        Box::new(zdroj),
        crate::plagaty::Teplo::krabicky(),
        Box::new(move |m| {
            let _ = odosli.send(sprava(m));
        }),
        Box::new(|r| println!("{}", r.replacen("TV šetrič: album", "TV šetrič: filmy S3", 1))),
    ) {
        Ok(s) => Some(s),
        Err(e) => {
            println!("TV šetrič: filmy S3 – vlákno sa nespustilo ({e})");
            None
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::setric_album::{PrikazAlbumu, SluzbaAlbumu, SpravaAlbumu};
    use std::sync::Arc;
    use std::time::Duration;

    fn polozka(
        id: &str,
        druh: &str,
        nazov: &str,
        rok: Option<u32>,
        pozadie: Option<&str>,
    ) -> lyra_s3::typy::SuhrnPolozky {
        let mut j = format!(r#"{{"id":"{id}","kind":"{druh}","title":"{nazov}""#);
        if let Some(r) = rok {
            j += &format!(r#","year":{r}"#);
        }
        if let Some(p) = pozadie {
            j += &format!(r#","images":{{"backdrop":"{p}"}}"#);
        }
        j += "}";
        lyra_s3::typy::rozober_suhrn(&orchidea_media::json::rozober(j.as_bytes()).expect("json"))
            .expect("súhrn")
    }

    /// JPEG `w × h` (prechod) – vlastný kodér.
    fn jpeg(w: usize, h: usize) -> Vec<u8> {
        use orchidea_formaty::obraz::{Model, Obraz, Vzorky};
        let mut v = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                v.extend([(x * 255 / w) as u8, (y * 255 / h) as u8, 90]);
            }
        }
        let o = Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(v)).unwrap();
        orchidea_formaty::jpeg::zapis(
            &o,
            &orchidea_formaty::jpeg::NastavenieJpeg { kvalita: 80, ..Default::default() },
        )
        .unwrap()
    }

    /// **H216:** katalóg – len filmy a seriály s pozadím a názvom, každé pozadie raz (podpis adresy sa neráta),
    /// adresa voči základu klienta; bez základu (klient S3 ešte nebol) nič. Popis „Názov (rok)“.
    #[test]
    fn h216_katalog_filmov_a_popis() {
        let p = vec![
            polozka("f1", "movie", "Film  Jeden", Some(2021), Some("/api/v1/images/b1?uid=u&exp=1&sig=AAA")),
            polozka(
                "f1b",
                "movie",
                "Ten istý obrázok",
                Some(2021),
                Some("/api/v1/images/b1?uid=u&exp=2&sig=BBB"),
            ),
            polozka("s1", "series", "Seriál", None, Some("/api/v1/images/b2")),
            polozka("d1", "episode", "Diel", Some(2020), Some("/api/v1/images/b3")),
            polozka("f2", "movie", "Bez pozadia", Some(2019), None),
            polozka("f3", "movie", " ", Some(2019), Some("/api/v1/images/b4")),
        ];
        let zaklad = |o: &str| Some(format!("https://server.example{o}"));
        let k = kandidati(p.clone(), zaklad);
        let mena: Vec<String> = k.iter().map(|x| popis_filmu(&x.nazov, x.rok)).collect();
        assert_eq!(mena, ["Film Jeden (2021)", "Seriál"]);
        assert!(k.iter().all(|x| x.ziadost.sirka == SIRKA_POZADIA && x.ziadost.titul.is_none()));
        assert!(kandidati(p, |_| None).is_empty(), "bez klienta S3 nič");
        assert_eq!(popis_filmu("Názov", Some(99)), "Názov", "nezmyselný rok sa neukáže");
        assert!(!format!("{:?}", k[0]).contains("Jeden"), "súkromie: názov nie do Debug");
    }

    /// **H216 (povinná skúška návrhu H185 §7, krok 2):** šetrič Filmy – **0 otázok na sieť** (obrázky len cez
    /// `z_karty`), zoznam len pozadí na karte, popis „Názov (rok)“, obrázok **na celú plochu** plátna 960 × 540
    /// (pozadie 1280 × 544 – širšie ako 16 : 9 – sa oreže, nie pásy); bez pozadí na karte `Ziadna`; názvy filmov
    /// nikdy do denníka.
    #[test]
    fn h216_filmy_bez_siete_na_celu_plochu() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let k = kandidati(
            vec![
                polozka("f1", "movie", "Film Jeden", Some(2021), Some("/i/b1")),
                polozka("f2", "movie", "Film Dva", Some(2022), Some("/i/b2")),
            ],
            |o| Some(format!("https://server.example{o}")),
        );
        let citani = Arc::new(AtomicUsize::new(0));
        let dennik = Arc::new(Mutex::new(Vec::<String>::new()));
        for (na_karte, cakane) in [(vec![false, true], Some("Film Dva (2022)")), (vec![false, false], None)] {
            let (tx, rx) = mpsc::channel();
            let (c, d1, d2) = (citani.clone(), dennik.clone(), dennik.clone());
            let kk = k.clone();
            let nk = na_karte.clone();
            let zdroj = ZdrojFilmov::novy(
                Box::new(move || kk.clone()),
                Box::new(move |z| {
                    assert_eq!(z.len(), 2);
                    nk.clone()
                }),
                Box::new(move |z| {
                    c.fetch_add(1, Ordering::Relaxed);
                    assert_eq!(z.kluc, "f2", "čítať len to, čo je na karte");
                    Some(jpeg(1280, 544))
                }),
                Box::new(move |r| d1.lock().unwrap().push(r)),
            );
            let s = SluzbaAlbumu::spusti(
                Box::new(zdroj),
                crate::plagaty::Teplo::ziadne(),
                Box::new(move |m| {
                    let _ = tx.send(m);
                }),
                Box::new(move |r| d2.lock().unwrap().push(r)),
            )
            .unwrap();
            s.posli(PrikazAlbumu::Zacni { sirka: 960, vyska: 540, obdobie: None });
            match (rx.recv_timeout(Duration::from_secs(20)), cakane) {
                (Ok(SpravaAlbumu::Fotka(f)), Some(popis)) => {
                    assert_eq!((f.obraz.w, f.obraz.h), (960, 540), "na celú plochu");
                    assert_eq!(f.popis, [popis]);
                }
                (Ok(SpravaAlbumu::Ziadna), None) => {}
                (x, c) => panic!("{:?} / {c:?}", x.map(|m| matches!(m, SpravaAlbumu::Ziadna))),
            }
            s.posli(PrikazAlbumu::Koniec);
        }
        assert!(citani.load(Ordering::Relaxed) >= 1);
        let d = dennik.lock().unwrap();
        assert!(d.iter().any(|r| r.contains("pozadí na karte 1")), "{d:?}");
        assert!(d.iter().all(|r| !r.contains("Film") && !r.contains("server.example")), "{d:?}");
    }
}

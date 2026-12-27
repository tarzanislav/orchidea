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
//!
//! **H225 – pozadia v plnej veľkosti** (skúška vlastníka 11. 12. na 02: „prvý obrázok absolútne strašne nekvalitný
//! … ako keby sa zväčšil z miniminimini obrázka … na 4K si ani neviem predstaviť“). [F, kód] Pozadie na karte je
//! náhľad servera (H147: `?w=` ~1280, najviac 1920 – detail ho viac nepotrebuje) a šetrič ho ukazoval na rovine
//! 960 × 540 RGB565 zväčšenej obvodom obrazu 2×. Teraz:
//! - šetrič Filmy na rovine **v plnom rozlíšení obrazovky, najviac 1920 × 1080** (aj pri 4K – rozhodnutie A, H227;
//!   `setric_rovina::poradie_rovin_plnych`) a menší obrázok
//!   sa na plátno zväčší raz (`setric_album::zvacsi_na`);
//! - **v pokoji** (Domov na obrazovke, bez šetriča a filmu, 2 min bez klávesu, pod stropom strážcu – X96 je
//!   v Domove stále nad cieľom 55 °C) sa po jednom (najviac raz za minútu) stiahne **originál pozadia** kandidátov
//!   ([`dopln_jedno`]) a uloží **bez prekódovania** (žiadna práca procesora navyše) do `ORCHIDEA/PAMAT/POZADIA/`
//!   na 2. oddiele karty – najviac [`NAJVIAC_POZADI`] súborov a [`NAJVIAC_BAJTOV_POZADI`] (najstaršie preč);
//!   šetrič berie originál pred náhľadom. Do denníka len počty a rozmery, nikdy názov ani adresa.
//!
//! **H483 – pozadia pribalené, od zberača a z TMDB, vrecko** (vlastník 27. 12.: „krabička sama nesťahuje obrázky do
//! šetričov … ja pribalím všetko“): originály z Kinovne v pokoji (H225, [`dopln_jedno`]) sú v prevádzke vypnuté;
//! šetrič berie aj pozadia z priečinka [`crate::setric_pozadia_tmdb::PRIECINOK`] (`ZOZNAM.TXT` pribalený na kľúči
//! alebo od zberača, vlastný zber z TMDB len pri `setric_pozadia_sama=ano`) a poradie z **vrecka** – každý obrázok
//! raz, až potom nové zamiešanie, ukazovateľ na karte.
//!
//! **H238 – názov podľa jazyka** (vlastník 11. 12.: „pri CZ aj SK nech je IBA český názov a pri EN jazyku nech je
//! EN názov filmu/seriálu“): kandidát nesie názov servera (`title`) aj pôvodný (`original_title`) a obrazovka vyberie
//! podľa jazyka rozhrania (C [`orchidea_tv::album::NazovFilmu::pre`]: cs, sk – názov servera, bez neho pôvodný; en –
//! pôvodný, bez neho názov servera). [F, kód] Klient S3 jazyk v požiadavke neposiela (žiadne `Accept-Language` ani
//! parameter jazyka – `lyra-s3`); server dáva `title` v jazyku svojich metadát (`GET /setup` → `language`) a vedľa
//! neho `original_title`. Rozloženie (hodiny a dátum vpravo hore, názov vľavo dole) kreslí C `album.rs`.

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
/// **H225:** priečinok originálov pozadí na 2. oddiele karty.
pub const PRIECINOK_POZADI: &str = "ORCHIDEA/PAMAT/POZADIA";
/// **H225:** najviac súborov originálov (vrátane značiek „nejde“).
pub const NAJVIAC_POZADI: usize = 300;
/// **H225:** najviac bajtov originálov na karte (najstaršie sa zmažú).
pub const NAJVIAC_BAJTOV_POZADI: u64 = 512 << 20;
/// **H225:** najväčší originál, ktorý sa stiahne.
pub const NAJVIAC_BAJTOV_ORIGINALU: usize = 16 << 20;

/// Kandidát šetriča – názov, rok a žiadosť služby plagátov (len na hľadanie na karte).
#[derive(Clone)]
pub struct Kandidat {
    pub nazov: String,
    /// **H238:** pôvodný názov (`original_title`) – na obrazovke pri angličtine
    pub povodny_nazov: Option<String>,
    pub rok: Option<u32>,
    pub ziadost: Ziadost,
}

impl std::fmt::Debug for Kandidat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // súkromie: názov ani adresa nikdy do `Debug`
        write!(f, "Kandidat(rok {:?})", self.rok)
    }
}

/// **H238:** názov kandidáta na obrazovku – názov servera a pôvodný (každý najviac [`NAJVIAC_ZNAKOV`] znakov)
/// a rok; jazyk vyberie obrazovka ([`orchidea_tv::album::NazovFilmu::pre`] – „Názov (rok)“).
pub fn nazov_filmu(k: &Kandidat) -> orchidea_tv::album::NazovFilmu {
    let kratky = |t: &str| {
        t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NAJVIAC_ZNAKOV).collect::<String>()
    };
    orchidea_tv::album::NazovFilmu {
        nazov: kratky(&k.nazov),
        povodny: k.povodny_nazov.as_deref().map(kratky).filter(|t| !t.is_empty()),
        rok: k.rok,
        // H466: OK na šetriči otvorí detail tohto titulu
        id: Some(k.ziadost.kluc.clone()).filter(|i| !i.is_empty()),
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
            povodny_nazov: p.povodny_nazov.clone(),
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

/// **H225:** meno súboru originálu pozadia kandidáta (odtlačok – nikdy názov ani adresa).
pub fn meno_originalu(k: &Kandidat) -> String {
    format!("{}.jpg", meno(k).display())
}

/// **H225:** značka „originál nejde použiť“ (nie JPEG, priveľký) – neskúša sa znova.
fn meno_znacky(k: &Kandidat) -> String {
    format!("{}.nie", meno(k).display())
}

/// Meno kandidáta v zozname služby – odtlačok kľúča pamäte (nikdy názov ani adresa; stabilné – poradie bez
/// opakovania prežije ďalší šetrič, kým sa zoznam nezmení).
fn meno(k: &Kandidat) -> PathBuf {
    let h = crate::plagaty::kluc_obrazka(k.ziadost.adresy.first().map_or("", String::as_str))
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3));
    PathBuf::from(format!("{h:016x}"))
}

/// Ktoré žiadosti majú obrázok na karte ([`crate::plagaty::Plagaty::na_karte`]).
pub type NaKarte = Box<dyn Fn(&[Ziadost]) -> Vec<bool> + Send>;
/// Bajty obrázka len z karty ([`crate::plagaty::Plagaty::z_karty`]).
pub type CitajZKarty = Box<dyn Fn(&Ziadost) -> Option<Vec<u8>> + Send>;

/// **H225:** originály pozadí ([`PRIECINOK_POZADI`]) – mená (bez čítania súborov) a bajty jedného; na krabičke
/// 2. oddiel karty len na čítanie a len na čas volania.
pub struct Originaly {
    pub mena: Box<dyn Fn() -> std::collections::HashSet<String> + Send>,
    pub citaj: CitajOriginal,
}

/// H225: bajty originálu podľa mena súboru.
pub type CitajOriginal = Box<dyn Fn(&str) -> Option<Vec<u8>> + Send>;

/// H225: mená originálov v priečinku (neprázdne `.jpg`).
fn mena_v(dir: &Path) -> std::collections::HashSet<String> {
    subory(dir).into_iter().filter(|s| s.1 > 0 && s.0.ends_with(".jpg")).map(|s| s.0).collect()
}

impl Originaly {
    /// Obyčajný priečinok (skúšky).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn v_priecinku(dir: PathBuf) -> Originaly {
        let d2 = dir.clone();
        Originaly {
            mena: Box::new(move || mena_v(&dir)),
            citaj: Box::new(move |m| std::fs::read(d2.join(m)).ok().filter(|d| !d.is_empty())),
        }
    }

    /// Krabička: 2. oddiel karty len na čítanie, pripojený len na čas volania.
    pub fn na_karte() -> Originaly {
        let otvor = || {
            crate::pocasie_domova::karta().and_then(|k| k.0.otvor_na_datovom_citanie(PRIECINOK_POZADI).ok())
        };
        Originaly {
            mena: Box::new(move || otvor().map(|o| mena_v(o.priecinok())).unwrap_or_default()),
            citaj: Box::new(move |m| {
                otvor().and_then(|o| std::fs::read(o.priecinok().join(m)).ok()).filter(|d| !d.is_empty())
            }),
        }
    }
}

/// Katalóg (kandidáti v pamäti procesu), index karty a čítanie z karty – na krabičke služba plagátov, v skúškach
/// náhrady.
pub struct ZdrojFilmov {
    pub katalog: Box<dyn Fn() -> Vec<Kandidat> + Send>,
    pub na_karte: NaKarte,
    pub citaj: CitajZKarty,
    pub zaznam: Box<dyn Fn(String) + Send>,
    /// zoznam posledného šetriča (meno → kandidát; **H483:** meno súboru pozadia z TMDB, inak obrázok Kinovne)
    zoznam: Mutex<Vec<(PathBuf, Kandidat, Option<String>)>>,
    /// **H483:** pozadia z TMDB na karte a uloženie vrecka
    tmdb: Option<crate::setric_pozadia_tmdb::PozadiaPreSetric>,
    /// **H483:** vrecko (poradie bez opakovania), index mena v zozname, obrázkov od uloženia ukazovateľa
    vrecko: Mutex<Option<crate::setric_pozadia_tmdb::Vrecko>>,
    indexy: Mutex<std::collections::HashMap<String, usize>>,
    ukazanych: Mutex<usize>,
    /// **H225:** originály pozadí ([`PRIECINOK_POZADI`])
    originaly: Option<Originaly>,
    /// **H225:** mená originálov pri poslednom zozname
    v_plnej: Mutex<std::collections::HashSet<String>>,
}

impl ZdrojFilmov {
    pub fn novy(
        katalog: Box<dyn Fn() -> Vec<Kandidat> + Send>,
        na_karte: NaKarte,
        citaj: CitajZKarty,
        zaznam: Box<dyn Fn(String) + Send>,
    ) -> ZdrojFilmov {
        ZdrojFilmov {
            katalog,
            na_karte,
            citaj,
            zaznam,
            zoznam: Mutex::new(Vec::new()),
            originaly: None,
            v_plnej: Mutex::new(Default::default()),
            tmdb: None,
            vrecko: Mutex::new(None),
            indexy: Mutex::new(Default::default()),
            ukazanych: Mutex::new(0),
        }
    }

    /// **H483:** s pozadiami z TMDB a vreckom uloženým na karte.
    pub fn s_tmdb(mut self, p: crate::setric_pozadia_tmdb::PozadiaPreSetric) -> ZdrojFilmov {
        self.tmdb = Some(p);
        self
    }

    /// **H483:** vrecko zosúladené so zoznamom – prvý raz z karty; zmenené poradie na kartu.
    fn zosulad_vrecko(&self, v: &[(PathBuf, Kandidat, Option<String>)]) {
        use crate::setric_pozadia_tmdb::{SUBOR_UKAZOVATELA, SUBOR_VRECKA, Vrecko};
        let mena: Vec<String> = v.iter().map(|x| x.0.to_string_lossy().into_owned()).collect();
        *self.indexy.lock().unwrap_or_else(|e| e.into_inner()) =
            mena.iter().enumerate().map(|(i, m)| (m.clone(), i)).collect();
        let mut g = self.vrecko.lock().unwrap_or_else(|e| e.into_inner());
        let semienko = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x5eed, |d| d.as_nanos() as u64);
        let vrecko =
            g.get_or_insert_with(|| match self.tmdb.as_ref().and_then(|t| (t.citaj_subor)(SUBOR_VRECKA)) {
                Some(p) => {
                    let u = self.tmdb.as_ref().and_then(|t| (t.citaj_subor)(SUBOR_UKAZOVATELA));
                    Vrecko::z_textu(&p, u.as_deref(), semienko)
                }
                None => Vrecko::nove(semienko),
            });
        if vrecko.zosulad(&mena)
            && let Some(t) = &self.tmdb
        {
            (t.zapis_subor)(SUBOR_VRECKA, &vrecko.na_text());
            (t.zapis_subor)(SUBOR_UKAZOVATELA, &vrecko.ukazovatel_text());
        }
    }

    /// **H483:** ukazovateľ vrecka na kartu.
    fn uloz_ukazovatel(&self) {
        *self.ukazanych.lock().unwrap_or_else(|e| e.into_inner()) = 0;
        let text =
            self.vrecko.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|v| v.ukazovatel_text());
        if let (Some(t), Some(text)) = (&self.tmdb, text) {
            (t.zapis_subor)(crate::setric_pozadia_tmdb::SUBOR_UKAZOVATELA, &text);
        }
    }

    /// **H225:** s priečinkom originálov pozadí (šetrič ich berie pred náhľadom z pamäte plagátov).
    pub fn s_originalmi(mut self, o: Originaly) -> ZdrojFilmov {
        self.originaly = Some(o);
        self
    }

    /// H225: mená originálov (bez čítania súborov).
    fn mena_originalov(&self) -> std::collections::HashSet<String> {
        self.originaly.as_ref().map(|o| (o.mena)()).unwrap_or_default()
    }

    fn kandidat(&self, cesta: &Path) -> Option<Kandidat> {
        let z = self.zoznam.lock().unwrap_or_else(|e| e.into_inner());
        z.iter().find(|(m, _, _)| m == cesta).map(|(_, k, _)| k.clone())
    }

    /// H483: meno súboru pozadia z TMDB (inak obrázok Kinovne).
    fn subor_tmdb(&self, cesta: &Path) -> Option<String> {
        let z = self.zoznam.lock().unwrap_or_else(|e| e.into_inner());
        z.iter().find(|(m, _, _)| m == cesta).and_then(|(_, _, s)| s.clone())
    }
}

impl ZdrojAlbumu for ZdrojFilmov {
    fn zoznam(&self) -> io::Result<ZoznamFotiek> {
        let k = (self.katalog)();
        let ziadosti: Vec<Ziadost> = k.iter().map(|x| x.ziadost.clone()).collect();
        let je = (self.na_karte)(&ziadosti);
        // H225: originál v plnej veľkosti (aj keď náhľad z pamäte plagátov už na karte nie je)
        let plne = self.mena_originalov();
        let mut v: Vec<(PathBuf, Kandidat, Option<String>)> = k
            .into_iter()
            .zip(je)
            .filter(|(x, je)| *je || plne.contains(&meno_originalu(x)))
            .map(|(x, _)| (meno(&x), x, None))
            .collect();
        let v_plnej = v.iter().filter(|(_, x, _)| plne.contains(&meno_originalu(x))).count();
        // H483: pozadia z TMDB (celý katalóg); titul s nimi bez obrázka Kinovne (býva to isté pozadie, menšie)
        let tmdb = self.tmdb.as_ref().map(|t| (t.zoznam)()).unwrap_or_default();
        let s_tmdb: std::collections::HashSet<&str> = tmdb.iter().map(|(_, t)| t.id.as_str()).collect();
        v.retain(|(_, x, _)| !s_tmdb.contains(x.ziadost.kluc.as_str()));
        let z_kinovne = v.len();
        for (m, t) in &tmdb {
            // meno súboru `tmdb-…` (obrázky Kinovne majú meno 16 šestnástkových číslic)
            v.push((PathBuf::from(m), kandidat_z_titulu(t), Some(m.clone())));
        }
        // poradie mien (zoznam nezávisí od poradia radov domova)
        v.sort_by(|a, b| a.0.cmp(&b.0));
        (self.zaznam)(format!(
            "TV šetrič: filmy S3 – kandidátov {}, pozadí na karte {} (originál {v_plnej}), z TMDB {}",
            ziadosti.len(),
            z_kinovne,
            tmdb.len()
        ));
        *self.v_plnej.lock().unwrap_or_else(|e| e.into_inner()) = plne;
        self.zosulad_vrecko(&v);
        let fotky = v.iter().map(|(m, _, _)| m.clone()).collect();
        *self.zoznam.lock().unwrap_or_else(|e| e.into_inner()) = v;
        Ok(ZoznamFotiek { fotky, nad_limit: false, chyby: 0 })
    }

    fn citaj(&self, cesta: &Path) -> io::Result<Vec<u8>> {
        // H483: pozadie z TMDB
        if let Some(s) = self.subor_tmdb(cesta) {
            return self
                .tmdb
                .as_ref()
                .and_then(|t| (t.citaj)(&s))
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound));
        }
        let k = self.kandidat(cesta).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        // H225: originál pred náhľadom
        let m = meno_originalu(&k);
        if self.v_plnej.lock().unwrap_or_else(|e| e.into_inner()).contains(&m)
            && let Some(d) = self.originaly.as_ref().and_then(|o| (o.citaj)(&m))
        {
            return Ok(d);
        }
        (self.citaj)(&k.ziadost).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }

    /// H238: názov ide ako [`ZdrojAlbumu::film`] (jazyk vyberie obrazovka) – popis nie.
    fn film(&self, cesta: &Path) -> Option<orchidea_tv::album::NazovFilmu> {
        self.kandidat(cesta).map(|k| nazov_filmu(&k))
    }

    fn vyplnit(&self) -> bool {
        true
    }

    /// **H483:** poradie z vrecka – každý obrázok raz, až potom nové zamiešanie (aj cez reštart – karta).
    fn dalsi_index(&self, n: usize) -> Option<usize> {
        let i = {
            let mut g = self.vrecko.lock().unwrap_or_else(|e| e.into_inner());
            let v = g.as_mut()?;
            let indexy = self.indexy.lock().unwrap_or_else(|e| e.into_inner());
            if indexy.len() != n {
                return None;
            }
            (0..=n).find_map(|_| v.dalsie().and_then(|m| indexy.get(&m).copied()))?
        };
        let uloz = {
            let mut u = self.ukazanych.lock().unwrap_or_else(|e| e.into_inner());
            *u += 1;
            *u >= crate::setric_pozadia_tmdb::UKAZOVATEL_PO
        };
        if uloz {
            self.uloz_ukazovatel();
        }
        Some(i)
    }

    /// **H483:** koniec šetriča – ukazovateľ vrecka na kartu.
    fn koniec(&self) {
        if *self.ukazanych.lock().unwrap_or_else(|e| e.into_inner()) > 0 {
            self.uloz_ukazovatel();
        }
    }
}

/// **H483:** kandidát šetriča z titulu katalógu (pozadie z TMDB – žiadosť bez adresy, id titulu pre OK → detail).
fn kandidat_z_titulu(t: &crate::setric_pozadia_tmdb::Titul) -> Kandidat {
    Kandidat {
        nazov: t.nazov.clone(),
        povodny_nazov: t.povodny.clone(),
        rok: t.rok,
        ziadost: Ziadost {
            kluc: t.id.clone(),
            adresy: Vec::new(),
            sirka: SIRKA_POZADIA,
            povolena: None,
            titul: None,
        },
    }
}

/// **H225:** otvorený priečinok originálov (na krabičke pripojený oddiel karty – kým žije).
pub trait Priecinok {
    fn cesta(&self) -> &Path;
}

impl Priecinok for PathBuf {
    fn cesta(&self) -> &Path {
        self
    }
}

impl Priecinok for crate::s3::Otvorene {
    fn cesta(&self) -> &Path {
        self.priecinok()
    }
}

/// **H225:** súbor priečinka originálov – meno, veľkosť, čas zmeny.
fn subory(dir: &Path) -> Vec<(String, u64, std::time::SystemTime)> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| {
                (
                    e.file_name().to_string_lossy().into_owned(),
                    m.len(),
                    m.modified().unwrap_or(std::time::UNIX_EPOCH),
                )
            })
        })
        .collect()
}

/// **H225 – originál pozadia v pokoji:** jeden kandidát (podľa poradia mien), ktorý v `dir` ešte nemá originál ani
/// značku „nejde“ – stiahne sa `stiahni` (adresa servera bez `?w=`) a uloží **bez prekódovania** (JPEG; iné
/// formáty a priveľké = značka, neskúša sa znova); potom limity ([`NAJVIAC_POZADI`], [`NAJVIAC_BAJTOV_POZADI` ] –
/// najstaršie preč, `ZBER_MERANI` ani nič iné mimo `dir` nikdy). `None` = všetko hotové alebo priečinok plný (nič na
/// práci). Riadok do denníka – len počty a rozmery.
///
/// **H483 (vlastník 27. 12.):** v prevádzke vypnuté – krabička pre šetrič zo servera Kinovne nič nesťahuje (pozadia
/// pribalené na kľúči a od zberača – [`crate::setric_pozadia_tmdb`]); funkcia ostáva so skúškou pre prípad, že by sa
/// záloha z Kinovne niekedy vrátila.
#[cfg_attr(not(test), allow(dead_code))]
pub fn dopln_jedno(
    otvor: &mut dyn FnMut() -> Option<Box<dyn Priecinok>>,
    kandidati: &[Kandidat],
    stiahni: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>,
    preskocit: &mut std::collections::HashSet<String>,
) -> Option<Result<String, String>> {
    let mut v: Vec<&Kandidat> = kandidati.iter().collect();
    v.sort_by_key(|k| meno(k));
    // karta len na zoznam – počas sťahovania sa nedrží (plagáty a album ju medzitým majú)
    let s = subory(otvor()?.cesta());
    // H227: plný priečinok = nič na práci (kandidátov až 600, miesta 300 – ďalší by zmazal najstarší a ten by sa
    // sťahoval znova dookola); miesto aj na najväčší originál, takže zápis limity neprekročí
    let bajtov = s.iter().map(|x| x.1).sum::<u64>() + NAJVIAC_BAJTOV_ORIGINALU as u64;
    if s.len() >= NAJVIAC_POZADI || bajtov > NAJVIAC_BAJTOV_POZADI {
        return None;
    }
    let mena: std::collections::HashSet<String> = s.into_iter().map(|s| s.0).collect();
    let chyba = v.iter().filter(|k| {
        let m = meno_originalu(k);
        !mena.contains(&m) && !mena.contains(&meno_znacky(k)) && !preskocit.contains(&m)
    });
    let pocet = chyba.clone().count();
    let k = *chyba.into_iter().next()?;
    let d = match stiahni(&k.ziadost.adresy[0]) {
        Ok(d) => d,
        Err(e) => {
            // v tomto behu sa už neskúša (podpis adresy mohol vypršať – nabudúce príde nová z katalógu S3)
            preskocit.insert(meno_originalu(k));
            return Some(Err(format!(
                "TV šetrič: filmy S3 – originál pozadia nejde ({e}); ostáva {}",
                pocet - 1
            )));
        }
    };
    let popis = (orchidea_formaty::rozpoznaj(&d) == Some(orchidea_formaty::Format::Jpeg))
        .then(|| orchidea_formaty::citaj_popis(&d, &orchidea_formaty::obraz::Limity::default()).ok())
        .flatten()
        .filter(|_| d.len() <= NAJVIAC_BAJTOV_ORIGINALU);
    let Some(o) = otvor() else { return Some(Err("TV šetrič: filmy S3 – karta nejde".into())) };
    let dir = o.cesta();
    let r = match popis {
        Some(p) => {
            let docasny = dir.join(format!("{}.tmp", meno(k).display()));
            if let Err(e) = std::fs::write(&docasny, &d)
                .and_then(|_| std::fs::rename(&docasny, dir.join(meno_originalu(k))))
            {
                let _ = std::fs::remove_file(&docasny);
                return Some(Err(format!(
                    "TV šetrič: filmy S3 – originál pozadia sa nezapísal ({:?})",
                    e.kind()
                )));
            }
            format!(
                "TV šetrič: filmy S3 – originál pozadia {}×{} ({} kB) na karte; ostáva {}",
                p.sirka,
                p.vyska,
                d.len().div_ceil(1024),
                pocet - 1
            )
        }
        None => {
            let _ = std::fs::write(dir.join(meno_znacky(k)), b"");
            format!(
                "TV šetrič: filmy S3 – originál pozadia nie je JPEG do 16 MB – ostáva náhľad; ostáva {}",
                pocet - 1
            )
        }
    };
    // limity: najstaršie (čas zmeny) preč – len súbory tohto priečinka
    let mut s = subory(dir);
    s.sort_by_key(|x| x.2);
    let (mut n, mut b) = (s.len(), s.iter().map(|x| x.1).sum::<u64>());
    let mut zmazane = 0usize;
    for (m, len, _) in &s {
        if n <= NAJVIAC_POZADI && b <= NAJVIAC_BAJTOV_POZADI {
            break;
        }
        if std::fs::remove_file(dir.join(m)).is_ok() {
            n -= 1;
            b = b.saturating_sub(*len);
            zmazane += 1;
        }
    }
    Some(Ok(if zmazane > 0 { format!("{r}; zmazané staršie {zmazane}") } else { r }))
}

/// Služba šetriča Filmy na krabičke: katalóg z pamäte S3 procesu (`katalog`), obrázky zo služby plagátov (karta);
/// obrázky idú do kanála slučky Domova ako správy albumu. Bez služby plagátov `None` (Nočná orchidea).
pub fn spusti_so_zdrojom<V: Send + 'static>(
    katalog: Box<dyn Fn() -> Vec<Kandidat> + Send>,
    nahradny: Box<dyn Fn() -> Vec<crate::setric_pozadia_tmdb::Titul> + Send>,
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
    )
    .s_originalmi(Originaly::na_karte())
    // H483: pozadia z TMDB (celý katalóg) a vrecko na karte
    .s_tmdb(crate::setric_pozadia_tmdb::PozadiaPreSetric::na_karte(nahradny));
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

    /// Čakanie na správu vlákna šetriča v skúškach. Vlákno beží s najnižšou prioritou (nice 19, `sys::nizka_priorita`)
    /// – pri súbežných skúškach na slabom stroji (CI ARM64 1 GB, 4 vlákna skúšok) dostane len zlomok procesora a 20 s
    /// nestačilo (25. 12. 2026). Úspešná skúška nečaká dlhšie – `recv_timeout` sa vráti hneď po správe.
    const CAKANIE_POZADIA: Duration = Duration::from_secs(120);
    use crate::setric_album::{PrikazAlbumu, SluzbaAlbumu, SpravaAlbumu};
    use orchidea_tv::texty::Jazyk;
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
        let mena: Vec<String> = k.iter().map(|x| nazov_filmu(x).pre(Jazyk::Sk)).collect();
        assert_eq!(mena, ["Film Jeden (2021)", "Seriál"]);
        assert!(k.iter().all(|x| x.ziadost.sirka == SIRKA_POZADIA && x.ziadost.titul.is_none()));
        assert!(kandidati(p, |_| None).is_empty(), "bez klienta S3 nič");
        let mut x = k[1].clone();
        x.rok = Some(99);
        assert_eq!(nazov_filmu(&x).pre(Jazyk::Sk), "Seriál", "nezmyselný rok sa neukáže");
        assert!(!format!("{:?}", k[0]).contains("Jeden"), "súkromie: názov nie do Debug");
    }

    /// **H238 (vlastník 11. 12.):** názov na šetriči podľa jazyka rozhrania – cs a sk názov servera (český), en
    /// pôvodný; bez pôvodného aj pri en názov servera, bez názvu servera pôvodný. Rok ostáva, súkromie v `Debug`.
    #[test]
    fn h238_nazov_podla_jazyka() {
        let mut p = polozka("f1", "movie", "Pelíšky", Some(1999), Some("/i/b1"));
        p.povodny_nazov = Some("Cosy Dens".into());
        let mut q = polozka("f2", "movie", "Vánoční příběh", Some(2022), Some("/i/b2"));
        q.povodny_nazov = None;
        let k = kandidati(vec![p, q], |o| Some(format!("https://server.example{o}")));
        let n = nazov_filmu(&k[0]);
        assert_eq!(n.pre(Jazyk::Cs), "Pelíšky (1999)");
        assert_eq!(n.pre(Jazyk::Sk), "Pelíšky (1999)", "pri SK len český názov");
        assert_eq!(n.pre(Jazyk::En), "Cosy Dens (1999)");
        assert_eq!(nazov_filmu(&k[1]).pre(Jazyk::En), "Vánoční příběh (2022)", "bez pôvodného názov servera");
        let mut x = k[0].clone();
        x.nazov = " ".into();
        assert_eq!(nazov_filmu(&x).pre(Jazyk::Cs), "Cosy Dens (1999)", "bez českého pôvodný");
        assert!(!format!("{n:?}").contains("Cosy") && !format!("{n:?}").contains("Pel"), "súkromie");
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
            match (rx.recv_timeout(CAKANIE_POZADIA), cakane) {
                (Ok(SpravaAlbumu::Fotka(f)), Some(popis)) => {
                    assert_eq!((f.obraz.w, f.obraz.h), (960, 540), "na celú plochu");
                    // H238: názov ako film (jazyk vyberie obrazovka), popis nie
                    assert!(f.popis.is_empty());
                    assert_eq!(f.film.as_ref().map(|n| n.pre(Jazyk::Sk)).as_deref(), Some(popis));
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

    fn priecinok(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("h225-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// **H225 – originály pozadí v pokoji:** po jednom (poradie mien), uložené bez prekódovania (tie isté bajty),
    /// nie JPEG = značka (neskúša sa znova), chyba siete = nič na karte (skúsi sa neskôr), všetko hotové = `None`;
    /// v denníku len počty a rozmery (nikdy názov ani adresa). Šetrič potom berie **originál pred náhľadom**
    /// z pamäte plagátov a pozadie, ktoré je len v originále, je tiež kandidát.
    #[test]
    fn h225_originaly_pozadi_v_pokoji() {
        let k = kandidati(
            vec![
                polozka("f1", "movie", "Film Jeden", Some(2021), Some("/i/b1")),
                polozka("f2", "movie", "Film Dva", Some(2022), Some("/i/b2")),
                polozka("f3", "movie", "Film Tri", Some(2023), Some("/i/b3")),
            ],
            |o| Some(format!("https://server.example{o}")),
        );
        let dir = priecinok("originaly");
        let velky = jpeg(1920, 1080);
        let d2 = dir.clone();
        let mut otvor = move || Some(Box::new(d2.clone()) as Box<dyn Priecinok>);
        // sieť nejde – nič na karte, riadok bez adresy
        let mut preskocit = std::collections::HashSet::new();
        let r = dopln_jedno(&mut otvor, &k, &mut |_| Err("HTTP".to_string()), &mut preskocit)
            .unwrap()
            .unwrap_err();
        assert!(r.contains("(HTTP)") && r.contains("ostáva 2") && !r.contains("server.example"), "{r}");
        assert!(subory(&dir).is_empty());
        // chybný sa v tomto behu preskočí – ďalšie idú; po „všetko hotové“ znova všetky
        assert_eq!(preskocit.len(), 1);
        preskocit.clear();
        let mut stiahni = |a: &str| -> Result<Vec<u8>, String> {
            Ok(if a.ends_with("/i/b2") { b"<html>".to_vec() } else { velky.clone() })
        };
        let mut riadky = Vec::new();
        while let Some(r) = dopln_jedno(&mut otvor, &k, &mut stiahni, &mut preskocit) {
            riadky.push(r.unwrap());
            assert!(riadky.len() <= 3, "{riadky:?}");
        }
        assert_eq!(riadky.len(), 3, "po jednom, potom hotovo");
        assert_eq!(
            riadky.iter().filter(|r| r.contains("originál pozadia 1920×1080")).count(),
            2,
            "{riadky:?}"
        );
        assert!(riadky.iter().any(|r| r.contains("nie je JPEG")), "{riadky:?}");
        assert!(riadky.iter().all(|r| !r.contains("Film") && !r.contains("server.example")), "{riadky:?}");
        let mena = mena_v(&dir);
        assert_eq!(mena.len(), 2);
        for x in &k {
            if let Ok(b) = std::fs::read(dir.join(meno_originalu(x))) {
                assert_eq!(b, velky, "bez prekódovania");
            }
        }
        // šetrič: f1 na karte len v originále, f3 aj v náhľade – obe kandidáti, originál pred náhľadom
        let nahlad = jpeg(640, 360);
        let k2 = k.clone();
        let nahlad2 = nahlad.clone();
        let zdroj = ZdrojFilmov::novy(
            Box::new(move || k2.clone()),
            Box::new(|z| z.iter().map(|x| x.kluc != "f1").collect()),
            Box::new(move |_| Some(nahlad2.clone())),
            Box::new(|_| {}),
        )
        .s_originalmi(Originaly::v_priecinku(dir.clone()));
        let z = zdroj.zoznam().unwrap();
        assert_eq!(z.fotky.len(), 3, "f1 (originál), f2 (náhľad), f3 (oboje)");
        let mut originalov = 0;
        for f in &z.fotky {
            let b = zdroj.citaj(f).unwrap();
            if b == velky {
                originalov += 1;
            } else {
                assert_eq!(b, nahlad);
            }
        }
        assert_eq!(originalov, 2, "originál pred náhľadom");
        let _ = std::fs::remove_dir_all(&dir);
        // H227: plný priečinok (300 súborov) – nič na práci, nič sa nesťahuje ani nemaže
        let plny = priecinok("plny");
        for i in 0..NAJVIAC_POZADI {
            std::fs::write(plny.join(format!("{i:016x}.nie")), b"").unwrap();
        }
        let p2 = plny.clone();
        let mut otvor = move || Some(Box::new(p2.clone()) as Box<dyn Priecinok>);
        let mut stiahni = |_: &str| -> Result<Vec<u8>, String> { Err("nesťahuje sa".into()) };
        assert!(dopln_jedno(&mut otvor, &k, &mut stiahni, &mut preskocit).is_none());
        assert_eq!(subory(&plny).len(), NAJVIAC_POZADI);
        let _ = std::fs::remove_dir_all(&plny);
    }

    /// **H225 – meranie (PC) pred a po:** príprava pozadia (dekódovanie + zmenšenie/zväčšenie), kreslenie plátna
    /// šetriča (obrázok, popis, hodiny) a prenos do buffra – pred: plátno 960 × 540 RGB565, po: 1920 × 1080 RGB565
    /// (pre porovnanie XRGB8888). Spúšťa sa ručne (`--ignored --nocapture`).
    #[test]
    #[ignore]
    fn h225_meranie_kreslenia() {
        use orchidea_tv::album::{SetricAlbum, UdalostAlbumu};
        use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
        let v = orchidea_tv::kreslenie::Vzhlad {
            tema: &orchidea_vzhlad::tema::NOC,
            pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
            jazyk: orchidea_tv::texty::Jazyk::Sk,
        };
        let n = orchidea_tv::nastavenia::NastaveniaSetrica {
            druh: orchidea_tv::nastavenia::DruhSetrica::FilmyS3,
            hodiny: true,
            ..Default::default()
        };
        for (zdroj, mierka, w, h, format) in [
            ((1280, 544), 0.5f32, 960usize, 540usize, crate::kms::RGB565),
            ((1280, 544), 1.0, 1920, 1080, crate::kms::RGB565),
            ((1920, 1080), 1.0, 1920, 1080, crate::kms::RGB565),
            ((1920, 1080), 1.0, 1920, 1080, crate::kms::XRGB8888),
        ] {
            let data = jpeg(zdroj.0, zdroj.1);
            let t = std::time::Instant::now();
            let (f, _, _) = crate::setric_album::priprav_obrazok(&data, w, h, None, true).unwrap();
            let priprava = t.elapsed();
            let mut s = SetricAlbum::novy(st, n);
            s.udalost(UdalostAlbumu::Fotka(Box::new(f.clone())));
            let b = if format == crate::kms::RGB565 { 2 } else { 4 };
            let mut pamat = vec![0u8; w * h * b];
            let t = std::time::Instant::now();
            for _ in 0..5 {
                let k = s.kresli(&v, mierka);
                crate::setric_rovina::prenes(
                    &k.p.body,
                    k.p.sirka,
                    k.p.vyska,
                    &mut pamat,
                    w * b,
                    w,
                    h,
                    format,
                );
            }
            println!(
                "H225 zdroj {}x{} plátno {w}x{h} {}: príprava {:.0} ms, kreslenie + prenos {:.1} ms",
                zdroj.0,
                zdroj.1,
                crate::setric_rovina::fourcc(format),
                priprava.as_secs_f64() * 1000.0,
                t.elapsed().as_secs_f64() * 200.0
            );
        }
    }

    /// **H225:** pozadie z náhľadu servera (1280 × 544) na plátne v plnom rozlíšení 1920 × 1080 – zväčšené na celú
    /// plochu (predtým by ostalo menšie); farby jednoliatej plochy sa nezmenia, prechod ostane plynulý.
    #[test]
    fn h225_mensie_pozadie_na_celu_obrazovku() {
        let (f, _, _) =
            crate::setric_album::priprav_obrazok(&jpeg(1280, 544), 1920, 1080, None, true).unwrap();
        assert_eq!((f.obraz.w, f.obraz.h), (1920, 1080));
        let p = orchidea_tv::s3::Plagat { body: vec![0x00_80_40_20; 4 * 3], w: 4, h: 3 };
        let z = crate::setric_album::zvacsi_na(&p, 16, 9);
        assert_eq!((z.w, z.h), (16, 9));
        assert!(z.body.iter().all(|&b| b == 0x00_80_40_20), "jednoliata plocha ostane");
        let p = orchidea_tv::s3::Plagat { body: vec![0, 0xFF_FF_FF], w: 2, h: 1 };
        let z = crate::setric_album::zvacsi_na(&p, 8, 1);
        let r: Vec<u32> = z.body.iter().map(|b| b >> 16).collect();
        assert!(r.windows(2).all(|w| w[0] <= w[1]) && r[0] == 0 && r[7] == 255, "{r:?}");
    }
}

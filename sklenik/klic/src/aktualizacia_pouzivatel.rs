//! **H350 – aktualizácie obrazu u používateľa z podpísaného kanála GitHubu** (`rezim=pouzivatel`, H340).
//!
//! Vlastník 21. 12. 2026 (kľúč pre rodinu kamaráta – X96 Max Plus): „to je podstatné, aby sa vedela updatnúť“.
//! Človek, ktorý krabičku dostane, nič nenastaví ani neprepíše; obraz u používateľa nemá zberač, takže ponuku R264
//! nikdy nedostane. Preto:
//!
//! 1. **Kedy sa pýta:** prvý raz [`PRVA_KONTROLA_PO`] (10 min) po zapnutí klienta, potom raz za [`KAZDYCH`] (24 h);
//!    po chybe siete o [`PO_CHYBE_SIETE`] (1 h). Len **mimo filmu** a **mimo vysokej teploty** ([`smie_stahovat`]);
//!    sťahovanie sa preruší, keď medzitým začne film.
//! 2. **Čo pošle:** len požiadavky HTTPS GET na verejné vydanie `pouzivatel-stabilne` (vlastné HTTPS, autority
//!    Mozilla) – **žiadne údaje, žiadne identifikátory, žiadna telemetria**.
//! 3. **Čo overí** ([`sklenik_korene::kanal`]): podpis ECDSA P-256 stavu `stav-pouzivatel.txt` verejným kľúčom
//!    zostaveným v programe, kanál, druh `klic`, procesor, novšiu verziu (aj čas zostavenia), veľkosť a BLAKE3 každého
//!    súboru. Podpis chýba alebo nesedí, BLAKE3 nesedí → **nič sa neinštaluje**, riadok do denníka. Vydanie zatiaľ
//!    nie je (404 – celé Vianoce) → nič, tichý riadok raz za deň.
//! 4. **Inštalácia** je cesta R264 ([`crate::aktualizacia::priprav_z_kanala`]): zápis na spúšťací disk, reštart
//!    **len keď sa nepozerá** ([`smie_restart`]: televízor v pohotovosti alebo vypnutý obraz, prípadne noc 3–5 h; vždy
//!    bez filmu a bez klávesu 10 min), verzia na skúške, potvrdenie posudkom zdravia + 15 min behu, inak návrat
//!    na poslednú potvrdenú verziu alebo KLÍČ z karty. Zlyhaná verzia sa už nikdy znova nenainštaluje. Jadro,
//!    popis hardvéru ani U-Boot sa touto cestou nemenia.
//!
//! Vypnutie: `aktualizacie_pouzivatel=nie` v SKLENIK.TXT (predvolené zapnuté; Zapisovač ho nemení).

use crate::linux::hlas;
use sklenik_korene::aktualizacia::Stiahnuty;
use sklenik_korene::kanal::{self, Posudok};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Prvá kontrola po zapnutí klienta (štart krabičky – sieť a čas zo siete sú už hore).
pub const PRVA_KONTROLA_PO: Duration = Duration::from_secs(10 * 60);
/// Ďalšie kontroly.
pub const KAZDYCH: Duration = Duration::from_secs(24 * 3600);
/// Po chybe siete (bez internetu, zlý čas, GitHub nedostupný) a chybe zápisu na kartu.
pub const PO_CHYBE_SIETE: Duration = Duration::from_secs(3600);
/// Po prerušení filmom alebo teplom.
const PO_PRERUSENI: Duration = Duration::from_secs(10 * 60);
/// Nad touto teplotou procesora (°C) sa nesťahuje (X96: strážca 60/72 °C – H347).
pub const NAJVIAC_TEPLOTA: f64 = 65.0;
/// Bez klávesu aspoň toľko pred reštartom do novej verzie.
const NECINNOST_PRED_RESTARTOM: Duration = Duration::from_secs(10 * 60);
/// Noc, keď smie prísť reštart aj pri zapnutom obraze (miestny čas, hodiny od – do).
const NOC: std::ops::Range<i64> = 3 * 3600..5 * 3600;
/// Najväčší súbor balíka (ochrana pamäte – celý balík má strop `NAJVIAC_BALIK_B`).
const NAJVIAC_SUBOR_B: usize = 96 << 20;

/// Stav krabičky z hlavnej slučky (posledný krok).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // hlási ho hlavná slučka s Domovom (64-bit)
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stav {
    /// film v Domove, film skúšky alebo hybrid
    pub film: bool,
    /// televízor v pohotovosti (CEC) alebo obraz vypnutý pre nečinnosť
    pub obraz_vypnuty: bool,
    /// od posledného klávesu
    pub necinnost: Duration,
    /// miestny čas v sekundách (len s časom zo siete)
    pub miestne_s: Option<i64>,
    /// teplota procesora °C
    pub teplota: Option<f64>,
}

static STAV: Mutex<Option<Stav>> = Mutex::new(None);

/// Hlavná slučka hlási stav krabičky (každý krok). V obraze u používateľa podľa neho stráži reštart do pripravenej
/// verzie; krabičky vlastníka (so zberačom) sa to netýka.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn stav(s: Stav) {
    if !crate::aktualizacia::bez_zberaca() {
        return;
    }
    *crate::posledna_sanca::zamkni(&STAV) = Some(s);
    crate::aktualizacia::smie_restart_bez_zberaca(smie_restart(&s));
}

fn posledny_stav() -> Option<Stav> {
    *crate::posledna_sanca::zamkni(&STAV)
}

/// Nepozerá sa – smie prísť reštart do pripravenej verzie: nikdy počas filmu, nikdy do 10 min od klávesu; televízor
/// v pohotovosti (vypnutý obraz) alebo noc 3–5 h.
pub fn smie_restart(s: &Stav) -> bool {
    !s.film
        && s.necinnost >= NECINNOST_PRED_RESTARTOM
        && (s.obraz_vypnuty || s.miestne_s.is_some_and(|m| NOC.contains(&m.rem_euclid(86_400))))
}

/// Smie sa práve sťahovať? Hlavná slučka už stav hlásila, nebeží film a procesor nie je horúci.
pub fn smie_stahovat(s: Option<Stav>) -> bool {
    s.is_some_and(|s| !s.film && s.teplota.is_none_or(|t| t < NAJVIAC_TEPLOTA))
}

/// Odkiaľ sa berú súbory vydania – GitHub ([`GitHub`]) alebo skúšobný zdroj v testoch (bez siete).
pub trait Zdroj {
    /// Súbor vydania (meno súboru, najviac bajtov): `Ok(None)` = nie je (404).
    fn ziskaj(&mut self, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String>;
}

/// Výsledok jednej kontroly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vysledok {
    /// Vydanie zatiaľ nie je (404) – nič.
    NieJe,
    /// Nič nové (rovnaká alebo staršia verzia…).
    Nic(String),
    /// Podpis chýba alebo nesedí, stav alebo súbor nesedí – nič sa neinštaluje.
    Odmietnute(String),
    /// Verzia stiahnutá, overená a na karte – reštart, keď sa nepozerá.
    Pripravena(String),
    /// Verzia tu predtým zlyhala – nikdy znova.
    Zlyhala(String),
    /// Chyba siete alebo karty – skúsi sa o hodinu.
    Chyba(String),
    /// Prerušené (film, teplo) – skúsi sa o chvíľu.
    Prerusene,
}

/// Sťahovanie overenej verzie (volá ho cesta R264 až po kontrole, že verzia tu nezlyhala).
pub type Stiahni<'a> = dyn FnMut() -> Result<Stiahnuty, String> + 'a;
/// Príprava verzie na karte: (verzia, sťahovanie) → `Ok(true)` pripravená, `Ok(false)` predtým zlyhala.
pub type Priprav<'a> = dyn FnMut(&str, &mut Stiahni<'_>) -> Result<bool, String> + 'a;

/// Jedna kontrola kanála (čistá logika): stav a podpis zo `zdroj`, posudok, súbory a ich BLAKE3, potom `priprav`
/// (verzia, sťahovanie) – v KLÍČI [`crate::aktualizacia::priprav_z_kanala`]. `odmietnute` – verzie, ktoré tu už
/// zlyhali; `pokracuj` sa pýta pred každým súborom.
#[allow(clippy::too_many_arguments)]
pub fn kolo(
    zdroj: &mut dyn Zdroj,
    kluc: &str,
    arch: &str,
    verzia: &str,
    cas: u64,
    odmietnute: &[String],
    pokracuj: &mut dyn FnMut() -> bool,
    priprav: &mut Priprav<'_>,
) -> Vysledok {
    let stav = match zdroj.ziskaj(kanal::STAV, kanal::NAJVIAC_STAV_B) {
        Ok(Some(s)) => s,
        Ok(None) => return Vysledok::NieJe,
        Err(e) => return Vysledok::Chyba(format!("{}: {e}", kanal::STAV)),
    };
    let podpis = match zdroj.ziskaj(kanal::PODPIS, kanal::NAJVIAC_STAV_B) {
        Ok(p) => p.map(|p| String::from_utf8_lossy(&p).into_owned()),
        Err(e) => return Vysledok::Chyba(format!("{}: {e}", kanal::PODPIS)),
    };
    let b = match kanal::posud(&stav, podpis.as_deref(), kluc, arch, verzia, cas, odmietnute) {
        Posudok::Novsia(b) => b,
        Posudok::Nic(r) => return Vysledok::Nic(r),
        Posudok::Odmietnuty(r) => return Vysledok::Odmietnute(r),
    };
    if !pokracuj() {
        return Vysledok::Prerusene;
    }
    let mut chyba_suboru: Option<Vysledok> = None;
    let r = priprav(&b.verzia, &mut || {
        let mut ziskaj = |m: &str, n: usize| match zdroj.ziskaj(m, n.min(NAJVIAC_SUBOR_B)) {
            Ok(Some(d)) => Ok(d),
            Ok(None) => Err(format!("{m}: vo vydaní chýba (404)")),
            Err(e) => {
                chyba_suboru = Some(Vysledok::Chyba(format!("{m}: {e}")));
                Err(format!("{m}: {e}"))
            }
        };
        kanal::stiahni_subory(&b, &mut ziskaj, &mut *pokracuj)
    });
    match r {
        Ok(true) => Vysledok::Pripravena(b.verzia),
        Ok(false) => Vysledok::Zlyhala(b.verzia),
        Err(_) if chyba_suboru.is_some() => chyba_suboru.unwrap_or(Vysledok::Prerusene),
        Err(e) if e.starts_with("prerušené") => Vysledok::Prerusene,
        // chýbajúci súbor, nesediaci BLAKE3 alebo veľkosť, nepovolený obsah balíka – nič sa nenainštalovalo
        Err(e)
            if e.contains("BLAKE3") || e.contains("404") || e.contains("veľkosť") || e.contains("balík") =>
        {
            Vysledok::Odmietnute(format!("verzia {}: {e}; nič sa neinštaluje", b.verzia))
        }
        Err(e) => Vysledok::Chyba(format!("verzia {}: {e}", b.verzia)),
    }
}

/// GitHub cez vlastné HTTPS KLÍČa (overenie autorít Mozilla s časom systému); len GET, bez polí navyše.
pub struct GitHub;

impl Zdroj for GitHub {
    fn ziskaj(&mut self, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String> {
        use orchidea_siet::http;
        let teraz = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let (overenie, _) = orchidea_siet::x509::Overenie::mozilla(teraz);
        let nastavenie = http::Nastavenie {
            cakanie: Duration::from_secs(15),
            necinnost: Duration::from_secs(30),
            presmerovani: 3,
            overenie: Some(&overenie),
        };
        let mut preloz = |meno: &str| http::preloz_systemom(meno).map_err(http::Chyba::Spojenie);
        let mut odp = http::stiahni_s(&kanal::adresa(subor), &[], &mut preloz, nastavenie)
            .map_err(|e| e.to_string())?;
        match odp.hlavicka.stav {
            200 => odp.telo.cele(najviac).map(Some).map_err(|e| format!("telo: {e}")),
            404 => Ok(None),
            s => Err(format!("GitHub odpovedal {s}")),
        }
    }
}

/// Spustí klienta kanála (vlákno s nízkou prioritou) – KLÍČ v obraze u používateľa s `aktualizacie_pouzivatel` ≠ nie.
pub fn spusti() {
    let r = std::thread::Builder::new().name("kanal-pouzivatel".into()).spawn(|| {
        let _ = crate::sys::nizka_priorita();
        hlas(&format!(
            "aktualizácie (H350): obraz u používateľa – podpísaný kanál {} (GitHub, len GET), prvá kontrola o 10 min, \
             potom raz za 24 h; reštart len keď sa nepozerá",
            kanal::ZNACKA
        ));
        std::thread::sleep(PRVA_KONTROLA_PO);
        let mut dalsia = Instant::now();
        let mut odmietnute: Vec<String> = Vec::new();
        loop {
            while Instant::now() < dalsia || !smie_stahovat(posledny_stav()) {
                std::thread::sleep(Duration::from_secs(60));
            }
            let mut pokracuj = || smie_stahovat(posledny_stav());
            let v = kolo(
                &mut GitHub,
                kanal::VEREJNY_KLUC,
                crate::aktualizacia::arch(),
                crate::aktualizacia::verzia(),
                crate::aktualizacia::cas(),
                &odmietnute,
                &mut pokracuj,
                &mut |v, stiahni| crate::aktualizacia::priprav_z_kanala(v, stiahni),
            );
            let (riadok, po) = match &v {
                Vysledok::NieJe => {
                    (format!("vydanie {} zatiaľ nie je (404) – nič sa nemení", kanal::ZNACKA), KAZDYCH)
                }
                Vysledok::Nic(r) => (format!("nič nové – {r}"), KAZDYCH),
                Vysledok::Odmietnute(r) => (format!("ODMIETNUTÉ – {r}"), KAZDYCH),
                Vysledok::Pripravena(v) => {
                    (format!("verzia {v} pripravená – reštart, keď sa nepozerá (skúška, návrat R264)"), KAZDYCH)
                }
                Vysledok::Zlyhala(v) => {
                    odmietnute.push(v.clone());
                    (format!("verzia {v} tu predtým zlyhala – nenainštaluje sa"), KAZDYCH)
                }
                Vysledok::Chyba(e) => (format!("{e} – znova o 1 h"), PO_CHYBE_SIETE),
                Vysledok::Prerusene => ("prerušené (film alebo teplo) – znova o 10 min".into(), PO_PRERUSENI),
            };
            hlas(&format!("aktualizácie (H350): {riadok}"));
            // H357: výsledok do počítadiel čiernej skrinky (len slovo – nič o obsahu)
            crate::cierna_skrinka::udalost(crate::cierna_skrinka::Udalost::Aktualizacia(match &v {
                Vysledok::NieJe => "nie_je",
                Vysledok::Nic(_) => "nic",
                Vysledok::Odmietnute(_) => "odmietnuta",
                Vysledok::Pripravena(_) => "pripravena",
                Vysledok::Zlyhala(_) => "zlyhala",
                Vysledok::Chyba(_) => "chyba_siete",
                Vysledok::Prerusene => "prerusena",
            }));
            dalsia = Instant::now() + po;
        }
    });
    if let Err(e) = r {
        hlas(&format!("aktualizácie (H350): vlákno kanála sa nespustilo ({e})"));
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use sklenik_korene::aktualizacia::{self as balik, Balik, Subor};
    use std::collections::HashMap;

    /// Skúšobné vydanie v pamäti; počíta požiadavky.
    #[derive(Default)]
    struct Vydanie {
        subory: HashMap<String, Vec<u8>>,
        ziadosti: Vec<String>,
        chyba_siete: bool,
    }

    impl Zdroj for Vydanie {
        fn ziskaj(&mut self, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String> {
            self.ziadosti.push(subor.to_string());
            if self.chyba_siete {
                return Err("spojenie".into());
            }
            Ok(self.subory.get(subor).cloned().filter(|d| d.len() <= najviac))
        }
    }

    fn par() -> ([u8; 32], String) {
        kanal::par_klucov(&[7; 40])
    }

    /// Podpísané vydanie verzie `verzia` s jedným súborom `init`.
    fn vydanie(verzia: &str, cas: u64, init: &[u8], podpisat: bool) -> Vydanie {
        let (t, _) = par();
        let b = Balik {
            druh: "klic".into(),
            arch: "aarch64".into(),
            verzia: verzia.into(),
            cas,
            subory: vec![Subor {
                cesta: "init".into(),
                velkost: init.len() as u64,
                odtlacok: balik::odtlacok(init),
            }],
        };
        let stav = kanal::stav_z_popisu(&b);
        let mut v = Vydanie::default();
        if podpisat {
            v.subory.insert(kanal::PODPIS.into(), kanal::podpis(&t, stav.as_bytes()).unwrap().into_bytes());
        }
        v.subory.insert(kanal::STAV.into(), stav.into_bytes());
        v.subory.insert("klic-aarch64--init".into(), init.to_vec());
        v
    }

    /// Jedno kolo s bežiacou verziou aaa1111 (čas 1000); `pripravene` zachytí, čo by išlo na kartu.
    fn kolo_s(z: &mut Vydanie, pripravene: &mut Vec<(String, Vec<u8>)>, film: bool) -> Vysledok {
        let (_, kluc) = par();
        kolo(z, &kluc, "aarch64", "aaa1111", 1000, &[], &mut || !film, &mut |v, stiahni| {
            let st = stiahni()?;
            pripravene.push((v.to_string(), st.subory[0].clone()));
            Ok(true)
        })
    }

    #[test]
    fn h350_podpis_dobry_zly_chyba() {
        let mut p = Vec::new();
        // dobrý podpis, novšia verzia → stiahne a odovzdá ceste R264
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        assert_eq!(kolo_s(&mut z, &mut p, false), Vysledok::Pripravena("bbb2222".into()));
        assert_eq!(p, [("bbb2222".to_string(), b"NOVY KLIC".to_vec())]);
        // podpis chýba → nič, súbory sa ani nesťahujú
        p.clear();
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", false);
        assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Odmietnute(e) if e.contains("podpis")));
        assert!(p.is_empty() && !z.ziadosti.iter().any(|s| s.starts_with("klic-")));
        // zlý podpis (stav zmenený po podpise) → nič
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        let stav = String::from_utf8(z.subory[kanal::STAV].clone()).unwrap().replace("cas=2000", "cas=2001");
        z.subory.insert(kanal::STAV.into(), stav.into_bytes());
        assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Odmietnute(e) if e.contains("✗")));
        assert!(p.is_empty() && !z.ziadosti.iter().any(|s| s.starts_with("klic-")));
        // podpis cudzím kľúčom (verejný kľúč kanála v programe) → nič
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        let r =
            kolo(&mut z, kanal::VEREJNY_KLUC, "aarch64", "aaa1111", 1000, &[], &mut || true, &mut |_, _| {
                panic!("nič sa nepripravuje")
            });
        assert!(matches!(r, Vysledok::Odmietnute(_)));
    }

    #[test]
    fn h350_404_nic() {
        let mut p = Vec::new();
        let mut z = Vydanie::default();
        assert_eq!(kolo_s(&mut z, &mut p, false), Vysledok::NieJe);
        assert_eq!(z.ziadosti, [kanal::STAV], "len jedna malá požiadavka");
        assert!(p.is_empty());
        // chyba siete → skúsi sa o hodinu, nič sa nemení
        let mut z = vydanie("bbb2222", 2000, b"K", true);
        z.chyba_siete = true;
        assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Chyba(_)));
        assert!(p.is_empty());
    }

    #[test]
    fn h350_starsia_alebo_rovnaka_verzia_nic() {
        let mut p = Vec::new();
        for (v, cas) in [("aaa1111", 2000), ("ccc3333", 1000), ("ccc3333", 999)] {
            let mut z = vydanie(v, cas, b"K", true);
            assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Nic(_)), "{v} {cas}");
            assert!(!z.ziadosti.iter().any(|s| s.starts_with("klic-")), "súbory sa nesťahujú");
        }
        assert!(p.is_empty());
        // verzia, ktorá tu zlyhala
        let mut z = vydanie("bbb2222", 2000, b"K", true);
        let (_, kluc) = par();
        let r = kolo(
            &mut z,
            &kluc,
            "aarch64",
            "aaa1111",
            1000,
            &["bbb2222".into()],
            &mut || true,
            &mut |_, _| panic!("zlyhaná verzia sa nesťahuje"),
        );
        assert!(matches!(r, Vysledok::Nic(_)));
        // cesta R264 povie „predtým zlyhala“ (stav na karte) → Zlyhala
        let mut z = vydanie("bbb2222", 2000, b"K", true);
        let r = kolo(&mut z, &kluc, "aarch64", "aaa1111", 1000, &[], &mut || true, &mut |_, _| Ok(false));
        assert_eq!(r, Vysledok::Zlyhala("bbb2222".into()));
    }

    #[test]
    fn h350_zly_blake3_nic() {
        let mut p = Vec::new();
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        z.subory.insert("klic-aarch64--init".into(), b"NOVY KLIc".to_vec());
        assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Odmietnute(e) if e.contains("BLAKE3")));
        assert!(p.is_empty(), "nič sa nezapísalo");
        // súbor vydania chýba
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        z.subory.remove("klic-aarch64--init");
        assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Odmietnute(e) if e.contains("404")));
        assert!(p.is_empty());
    }

    /// Nikdy počas filmu: nesťahuje sa, sťahovanie sa preruší a reštart nepríde (ani v noci, ani pri vypnutom obraze).
    #[test]
    fn h350_nikdy_pocas_filmu() {
        let mut p = Vec::new();
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        assert_eq!(kolo_s(&mut z, &mut p, true), Vysledok::Prerusene);
        assert!(p.is_empty() && !z.ziadosti.iter().any(|s| s.starts_with("klic-")));
        let pokoj = Stav {
            film: false,
            obraz_vypnuty: true,
            necinnost: Duration::from_secs(3600),
            miestne_s: Some(4 * 3600),
            teplota: Some(50.0),
        };
        assert!(smie_restart(&pokoj) && smie_stahovat(Some(pokoj)));
        let film = Stav { film: true, ..pokoj };
        assert!(!smie_restart(&film), "film – nikdy reštart");
        assert!(!smie_stahovat(Some(film)), "film – nesťahuje sa");
        // kláves pred chvíľou
        assert!(!smie_restart(&Stav { necinnost: Duration::from_secs(60), ..pokoj }));
        // zapnutý obraz cez deň – nie; v noci 3–5 h – áno; o 5:00 už nie
        let den = Stav { obraz_vypnuty: false, miestne_s: Some(20 * 3600), ..pokoj };
        assert!(!smie_restart(&den));
        assert!(smie_restart(&Stav { miestne_s: Some(3 * 3600 + 1), ..den }));
        assert!(!smie_restart(&Stav { miestne_s: Some(5 * 3600), ..den }));
        assert!(!smie_restart(&Stav { miestne_s: None, ..den }), "bez času zo siete len pri vypnutom obraze");
        // horúci procesor – nesťahuje sa; bez hlásenia hlavnej slučky tiež nie
        assert!(!smie_stahovat(Some(Stav { teplota: Some(70.0), ..pokoj })));
        assert!(!smie_stahovat(None));
        // krabička vlastníka (so zberačom): hlásenie stavu nič nemení
        stav(film);
        assert_eq!(posledny_stav(), None);
    }
}

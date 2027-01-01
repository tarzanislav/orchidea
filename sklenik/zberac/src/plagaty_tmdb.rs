//! **H512 – server zberača pozbiera plagáty titulov z TMDB vopred** (vlastník 1. 1. 2027 23:14: „ako môžeme čo
//! najskôr pozbierať všetky postery z Kinovne, možno najlepšie cez TMDB“). Kinovne sa nepýta nikdy.
//!
//! - **Tituly** ako pri pozadiach šetriča ([`crate::pozadia_tmdb::katalog`]): uložená knižnica, číslo TMDB
//!   z označení, najnovšie najprv. Titul bez čísla TMDB sa preskočí (krabička má plagát ako doteraz).
//! - **Dve požiadavky na titul, raz:** podrobnosti s plagátmi a obrázok [`pd::SIRKA_TITULU`]. Jazyk plagátu cs → sk →
//!   en (pravidlo H64); bez takého plagátu nič. Uloží sa do archívu domácnosti ([`crate::plagaty`]) pod menom podľa id
//!   položky ([`pd::meno_titulu`]).
//! - **Šetrne:** jedna požiadavka za [`LIMITY`]`.tempo`, jedno spojenie, ústupy strážcu ([`Strazca`]); len v pokoji,
//!   v chlade a mimo okna domácnosti a meraní internetu (rozvrh H335).
//! - Neúspešný titul sa skúsi znova o [`ZNOVA_PO_DNOCH`] dní – `_plagaty\TMDB-BEZ-PLAGATU.TXT` (deň a id) len pribúda.
//! - Do denníka len počty.

use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use orchidea_media::json::Json;
use sklenik_korene::krajiny::Druh;
use sklenik_korene::plagaty_doma as pd;
use sklenik_korene::pozadia_tmdb as kp;

use crate::pozadia_tmdb::{Hodiny, Skutocne};
use crate::pozadia_zdroje::{self as pz, KlucTmdb, Limity, Smie, Strazca, Titul, Tmdb};

/// Tempo plagátov: TMDB dovolí desiatky požiadaviek za sekundu, server ide jednou.
pub const LIMITY: Limity = Limity { tempo: Duration::from_secs(1), titulov_za_den: 20_000, ..Limity::TMDB };
/// Titul bez vhodného plagátu sa skúsi znova o toľko dní.
const ZNOVA_PO_DNOCH: u32 = 30;
const SUBOR_BEZ: &str = "TMDB-BEZ-PLAGATU.TXT";
/// Zoznam titulov sa obnoví najviac raz za toľko.
const KATALOG_KAZDYCH: Duration = Duration::from_secs(3600);
const SUHRN_KAZDYCH: Duration = Duration::from_secs(3600);

/// Adresa podrobností titulu s plagátmi v troch jazykoch (bez kľúča).
fn adresa_titulu(druh: Druh, tmdb: u64) -> String {
    let d = if druh == Druh::Serial { "tv" } else { "movie" };
    format!("{}{d}/{tmdb}/images?include_image_language=cs,sk,en", pz::API_TMDB)
}

/// Plagát podľa jazyka cs → sk → en; v jazyku pomer 2 : 3, potom hodnotenie, hlasy a šírka (rovnako ako krabička).
fn vyber(j: &Json) -> Option<String> {
    struct P {
        cesta: String,
        jazyk: String,
        kluc: (bool, f64, u64, u64),
    }
    let plagaty: Vec<P> = j
        .kluc("posters")
        .map(Json::prvky)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| {
            let cislo = |k: &str| p.kluc(k).and_then(Json::cele).unwrap_or(0);
            let (w, h) = (cislo("width"), cislo("height"));
            let pomer = h > 0 && (0.64..=0.69).contains(&(w as f64 / h as f64));
            let hodnotenie = p.kluc("vote_average").and_then(Json::desatinne).unwrap_or(0.0);
            Some(P {
                cesta: p.kluc("file_path")?.neprazdny_text().filter(|c| kp::je_cesta_tmdb(c))?,
                jazyk: p.kluc("iso_639_1")?.neprazdny_text()?.to_ascii_lowercase(),
                kluc: (pomer, hodnotenie, cislo("vote_count"), w),
            })
        })
        .collect();
    ["cs", "sk", "en"].into_iter().find_map(|jazyk| {
        plagaty
            .iter()
            .filter(|p| p.jazyk == jazyk)
            .max_by(|a, b| {
                let (x, y) = (&a.kluc, &b.kluc);
                x.0.cmp(&y.0)
                    .then(x.1.total_cmp(&y.1))
                    .then((x.2, x.3).cmp(&(y.2, y.3)))
                    .then(b.cesta.cmp(&a.cesta))
            })
            .map(|p| p.cesta.clone())
    })
}

/// Čo s titulom.
#[derive(Debug, PartialEq, Eq)]
enum Vysledok {
    Plagat(Vec<u8>),
    /// TMDB plagát nemá (alebo nie v našich jazykoch)
    Bez,
    /// sieť, ústup – titul ostáva na rade
    Neskor,
}

fn ziskaj(
    zdroj: &Tmdb,
    druh: Druh,
    tmdb: u64,
    poziadaj: &mut dyn FnMut(&str, &[(&str, &str)], usize) -> Option<pz::OdpovedSiete>,
) -> Vysledok {
    let j = match zdroj.api(&adresa_titulu(druh, tmdb), poziadaj) {
        Ok(Some(j)) => j,
        Ok(None) => return Vysledok::Bez,
        Err(()) => return Vysledok::Neskor,
    };
    let Some(cesta) = vyber(&j) else { return Vysledok::Bez };
    let adresa = format!("{}w{}{cesta}", pz::OBRAZKY_TMDB, pd::SIRKA_TITULU);
    match poziadaj(&adresa, &[("User-Agent", zdroj.ua.as_str())], pd::NAJVIAC_B) {
        Some(o) if o.stav == 200 && pd::platny_obrazok(&pd::meno_titulu(""), &o.telo) => {
            Vysledok::Plagat(o.telo)
        }
        Some(o) if matches!(o.stav, 200 | 404) => Vysledok::Bez,
        _ => Vysledok::Neskor,
    }
}

/// Zber: čo ešte chýba (v poradí) a neúspešné tituly.
#[derive(Default)]
struct Zber {
    rad: VecDeque<(Druh, u64, String)>,
    bez: HashMap<String, u32>,
    ulozene: usize,
    bez_teraz: usize,
}

fn subor_bez(koren: &Path) -> PathBuf {
    koren.join(pd::PRIECINOK).join(SUBOR_BEZ)
}

impl Zber {
    fn nacitaj(koren: &Path) -> Zber {
        let t = std::fs::read_to_string(subor_bez(koren)).unwrap_or_default();
        let bez = t
            .lines()
            .filter_map(|r| r.split_once('|'))
            .filter_map(|(d, id)| Some((id.trim().to_string(), d.parse().ok()?)));
        Zber { bez: bez.collect(), ..Zber::default() }
    }

    /// Tituly, ktorých plagát v archíve chýba.
    fn napln(&mut self, koren: &Path, katalog: &[Titul], dnes: u32, teraz: u64) {
        let chce: Vec<(Druh, u64, String)> = katalog
            .iter()
            .filter(|t| self.bez.get(&t.id_s3).is_none_or(|d| dnes >= d.saturating_add(ZNOVA_PO_DNOCH)))
            .filter_map(|t| Some((t.druh, t.tmdb?, t.id_s3.clone())))
            .collect();
        let chybaju = crate::plagaty::chybajuce(koren, chce.iter().map(|t| pd::meno_titulu(&t.2)), teraz);
        self.rad = chce.into_iter().filter(|t| chybaju.contains(&pd::meno_titulu(&t.2))).collect();
    }

    /// Jeden titul; `Err` = čakať toľko.
    fn krok(
        &mut self,
        koren: &Path,
        zdroj: &Tmdb,
        strazca: &mut Strazca,
        siet: &mut dyn pz::SietPozadi,
        h: &mut dyn Hodiny,
        (dnes, teraz): (u32, u64),
    ) -> Result<(), Duration> {
        let kluc = zdroj.kluc.as_ref().map(KlucTmdb::odtlacok).ok_or(Duration::from_secs(600))?;
        match strazca.smie(h.teraz(), kluc) {
            Smie::KlucOdmietnuty => return Err(Duration::from_secs(3600)),
            Smie::Cakaj(d) if d > strazca.limity.tempo => return Err(d),
            _ => {}
        }
        let (druh, tmdb, id) = self.rad.front().cloned().ok_or(Duration::from_secs(600))?;
        let mut poziadaj = |adresa: &str, polia: &[(&str, &str)], najviac: usize| {
            if !pz::je_adresa_tmdb(adresa) {
                return None;
            }
            loop {
                match strazca.smie(h.teraz(), kluc) {
                    Smie::Ano => break,
                    Smie::Cakaj(d) if d <= strazca.limity.tempo => h.spi(d),
                    _ => return None,
                }
            }
            strazca.odoslane(h.teraz());
            let o = siet.ziadaj(adresa, polia, najviac);
            let (stav, po) = o.as_ref().map_or((None, None), |o| (Some(o.stav), o.retry_after.clone()));
            strazca.odpoved(h.teraz(), stav, po.as_deref(), kluc);
            o.ok()
        };
        match ziskaj(zdroj, druh, tmdb, &mut poziadaj) {
            Vysledok::Neskor => return Err(Duration::from_secs(60)),
            Vysledok::Bez => {
                self.bez_teraz += 1;
                let subor = subor_bez(koren);
                let _ = std::fs::create_dir_all(koren.join(pd::PRIECINOK));
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(subor) {
                    let _ = f.write_all(format!("{dnes}|{id}\r\n").as_bytes());
                }
                self.bez.insert(id, dnes);
            }
            Vysledok::Plagat(d) => match crate::plagaty::uloz(koren, (pd::meno_titulu(&id), d), teraz) {
                Ok(true) => self.ulozene += 1,
                // plný archív alebo disk
                _ => return Err(Duration::from_secs(6 * 3600)),
            },
        }
        self.rad.pop_front();
        Ok(())
    }
}

/// **Vlákno zberu (len server zberača).**
pub fn spusti(
    koren: PathBuf,
    sledovanie: Option<PathBuf>,
    hlas: Arc<dyn Fn(&str) + Send + Sync>,
    brana: Arc<dyn Fn() -> crate::setrice::Brana + Send + Sync>,
) {
    let _ = std::thread::Builder::new().name("plagaty-tmdb".into()).spawn(move || {
        let ua = crate::krajiny::user_agent();
        let mut zber = Zber::nacitaj(&koren);
        let mut strazca = Strazca::novy(LIMITY);
        let mut siet = pz::Https::default();
        let mut katalog_od: Option<Instant> = None;
        let mut suhrn_od = Instant::now();
        hlas("plagáty (H512): server zbiera plagáty titulov z TMDB, raz a pomaly; Kinovne sa nepýta");
        loop {
            let pokoj = crate::krajiny::do_pokoja();
            let br = brana();
            let rozvrh = crate::rozvrh::ROZVRH.rozvrh(&koren, true);
            if !pokoj.is_zero()
                || crate::krajiny::teplota().is_some_and(|t| t >= crate::krajiny::TEPLO_MC)
                || rozvrh.smie_teraz(br.minuta_dna, br.prednost, &br.okna_merani).is_err()
            {
                std::thread::sleep(pokoj.clamp(Duration::from_secs(30), Duration::from_secs(120)));
                continue;
            }
            let (dnes, teraz) = (sklenik_korene::krajiny::dnes(), crate::nasadenie::teraz_s());
            if katalog_od.is_none_or(|t| t.elapsed() >= KATALOG_KAZDYCH) {
                katalog_od = Some(Instant::now());
                zber.napln(&koren, &crate::pozadia_tmdb::katalog(&koren), dnes, teraz);
            }
            let (kluc, _) = crate::krajiny::pre_pozadia(sledovanie.as_deref());
            let zdroj = Tmdb { kluc: kluc.and_then(|k| KlucTmdb::z_textu(k.odhal())), ua: ua.clone() };
            let r = zber.krok(&koren, &zdroj, &mut strazca, &mut siet, &mut Skutocne, (dnes, teraz));
            if suhrn_od.elapsed() >= SUHRN_KAZDYCH && zber.ulozene + zber.bez_teraz > 0 {
                suhrn_od = Instant::now();
                hlas(&format!(
                    "plagáty z TMDB (H512): uložené {}, bez vhodného plagátu {}, ešte chýba {}; odpovede {}",
                    std::mem::take(&mut zber.ulozene),
                    std::mem::take(&mut zber.bez_teraz),
                    zber.rad.len(),
                    strazca.kody()
                ));
            }
            if let Err(d) = r {
                std::thread::sleep(d.clamp(Duration::from_secs(1), Duration::from_secs(600)));
            }
        }
    });
}

#[cfg(test)]
#[cfg(not(target_family = "wasm"))]
mod skusky {
    use super::*;
    use crate::pozadia_zdroje::OdpovedSiete;

    const T: u64 = 1_800_000_000;

    struct Cas(Instant);
    impl Hodiny for Cas {
        fn teraz(&mut self) -> Instant {
            self.0
        }
        fn spi(&mut self, d: Duration) {
            self.0 += d;
        }
    }

    #[derive(Default)]
    struct Siet {
        adresy: Vec<String>,
        odpovede: VecDeque<(u16, Vec<u8>)>,
    }
    impl pz::SietPozadi for Siet {
        fn ziadaj(&mut self, a: &str, _: &[(&str, &str)], _: usize) -> Result<OdpovedSiete, String> {
            self.adresy.push(a.to_string());
            let (stav, telo) = self.odpovede.pop_front().ok_or("sieť")?;
            Ok(OdpovedSiete { stav, retry_after: None, telo })
        }
    }

    fn titul(id: &str, tmdb: Option<u64>) -> Titul {
        Titul {
            kniznica: "k".into(),
            id_s3: id.into(),
            druh: Druh::Film,
            nazov: "Vymyslený film".into(),
            povodny: None,
            rok: Some(2026),
            tmdb,
            imdb: None,
            poradie: 0,
        }
    }

    const PLAGATY: &[u8] = br#"{"posters":[
        {"file_path":"/en.jpg","iso_639_1":"en","width":1000,"height":1500,"vote_average":9.0,"vote_count":50},
        {"file_path":"/bez.jpg","iso_639_1":null,"width":1000,"height":1500,"vote_average":9.9,"vote_count":90},
        {"file_path":"/cs-siroky.jpg","iso_639_1":"cs","width":1500,"height":1000,"vote_average":8.0,"vote_count":9},
        {"file_path":"/cs.jpg","iso_639_1":"cs","width":1000,"height":1500,"vote_average":5.0,"vote_count":2}]}"#;

    #[test]
    fn h512_vyber_podla_jazyka() {
        let j = |t: &[u8]| orchidea_media::json::rozober(t).unwrap();
        assert_eq!(vyber(&j(PLAGATY)).as_deref(), Some("/cs.jpg"), "čeština a pomer 2 : 3");
        assert_eq!(
            vyber(&j(br#"{"posters":[{"file_path":"/a.jpg","iso_639_1":null}]}"#)),
            None,
            "bez textu nikdy"
        );
        assert_eq!(vyber(&j(br#"{"posters":[{"file_path":"/../a.jpg","iso_639_1":"cs"}]}"#)), None);
        assert_eq!(vyber(&j(b"{}")), None);
    }

    #[test]
    fn h512_zber_dve_poziadavky_na_titul_raz() {
        let koren = std::env::temp_dir().join(format!("h512-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&koren);
        std::fs::create_dir_all(&koren).unwrap();
        let zdroj = Tmdb { kluc: KlucTmdb::z_textu("0123456789abcdef0123456789abcdef"), ua: "skuska".into() };
        let katalog = [titul("a", Some(1)), titul("b", None), titul("c", Some(3))];
        let mut z = Zber::nacitaj(&koren);
        z.napln(&koren, &katalog, 100, T);
        assert_eq!(z.rad.len(), 2, "bez čísla TMDB nie");
        let (mut st, mut s, mut h) = (Strazca::novy(LIMITY), Siet::default(), Cas(Instant::now()));
        let od = h.0;
        let jpg = vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];
        s.odpovede = [(200, PLAGATY.to_vec()), (200, jpg.clone()), (404, vec![])].into();
        assert_eq!(z.krok(&koren, &zdroj, &mut st, &mut s, &mut h, (100, T)), Ok(()));
        assert_eq!(z.krok(&koren, &zdroj, &mut st, &mut s, &mut h, (100, T)), Ok(()));
        assert_eq!(s.adresy.len(), 3);
        assert!(s.adresy.iter().all(|a| pz::je_adresa_tmdb(a)));
        assert!(s.adresy[1].ends_with("/w342/cs.jpg") && !s.adresy[1].contains("api_key"));
        assert!(h.0 - od >= Duration::from_secs(2), "1 požiadavka za sekundu");
        assert_eq!((z.ulozene, z.bez_teraz, z.rad.len()), (1, 1, 0));
        // krabička ho dostane podľa id položky
        let d = pd::Ziadost::Daj(vec![pd::meno_titulu("a")]).do_bajtov();
        let o = crate::plagaty::odpoved_krabicke(&koren, &d, true, T).unwrap().0;
        assert_eq!(pd::Odpoved::z_bajtov(&o), Ok(pd::Odpoved::Mam((pd::meno_titulu("a"), jpg))));
        // po reštarte nič na práci; neúspešný titul znova až o 30 dní
        let mut z = Zber::nacitaj(&koren);
        z.napln(&koren, &katalog, 129, T);
        assert!(z.rad.is_empty());
        z.napln(&koren, &katalog, 130, T);
        assert_eq!(z.rad.len(), 1);
        // chyba siete: titul ostáva na rade a čaká sa
        assert!(z.krok(&koren, &zdroj, &mut st, &mut s, &mut h, (130, T)).is_err());
        assert_eq!(z.rad.len(), 1);
        let n = s.adresy.len();
        assert!(z.krok(&koren, &zdroj, &mut st, &mut s, &mut h, (130, T)).is_err());
        assert_eq!(s.adresy.len(), n, "v ústupe sa nepýta");
        let _ = std::fs::remove_dir_all(&koren);
    }
}

//! **Stav titulov spoločný s Večernicou** ([`orchidea_tvprogram::stav_titulov`]): čo je stiahnuté, rozpozerané,
//! pozreté a čo chce človek vidieť. ORCHIDEA píše [`NAS_SUBOR`], Večernica [`JEJ_SUBOR`]; cudzí súbor sa len číta.
//!
//! - ORCHIDEA zapisuje, čo stiahla (film alebo časť seriálu s číslom) a čo človek v jej prehrávači pozeral,
//! - cudzie stavy si pamätá. Keď súbor Večernice zmizne na [`ZMIZOL_PO`] alebo ho začne písať iné zariadenie
//!   (preinštalovanie), prevezme ich do svojho súboru s pôvodným časom,
//! - súbor novšej verzie sa odmietne, platí posledný dobrý stav a človek sa to raz dozvie,
//! - stiahnuté relácie si pamätá aj podľa položky ([`SUBOR_POLOZIEK`]), lebo správy ani relácie bez čísla časti
//!   tituly nie sú, v TV programe ich však vidieť treba.

use crate::pamat::{riadok_textom, riadok_z_textu, vymen};
use crate::rad::{StavUlohy, Uloha};
use lyra_stiahnutie::TitulKniznice;
use lyra_stiahnutie::kniznica::{DruhTitulu as DruhKniznice, bez_znaciek_poskytovatela};
pub use orchidea_tvprogram::stav_titulov::Oznacenie;
use orchidea_tvprogram::stav_titulov::{
    Rozpozerane, Spojene, StavTitulu, StavVPrograme, Subor, Znacka, platne_zariadenie,
};
use orchidea_tvprogram::{ChybaSuboru, Druh, DruhTitulu, Relacia};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

pub const NAS_SUBOR: &str = "stav-titulov-orchidea.json";
pub const JEJ_SUBOR: &str = "stav-titulov-vecernica.json";
const SUBOR_PAMATE: &str = "stav-titulov.json";
const SUBOR_CUDZI: &str = "stav-titulov-vecernica.json";
const SUBOR_POLOZIEK: &str = "stiahnute.txt";
/// Ako dlho musí súbor Večernice chýbať, kým sa jej stavy prevezmú.
const ZMIZOL_PO: Duration = Duration::from_secs(10 * 60);
const NAJVIAC_BAJTOV: u64 = 4 << 20;
/// Relácia z archívu sa pamätá aspoň tak dlho, ako je v programe.
const RELACIA_OSTAVA_S: i64 = 60 * 86_400;

/// Veľkosť a čas zmeny súboru.
type Odtlacok = (u64, SystemTime);

pub(crate) fn odtlacok(c: &Path) -> Option<Odtlacok> {
    let m = std::fs::metadata(c).ok().filter(|m| m.is_file())?;
    Some((m.len(), m.modified().ok()?))
}

/// Stiahnutá položka: kedy a kam. Staršie záznamy súbor nemajú.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Polozka {
    kedy: i64,
    subor: Option<PathBuf>,
}

/// Tituly známe tomuto počítaču.
#[derive(Debug)]
pub struct Tituly {
    nase: Subor,
    cudzie: Option<Subor>,
    /// stavy z iných počítačov (výmena cez web); pamätá si ich výmena
    web: Vec<Subor>,
    precitany: Option<Odtlacok>,
    chyba_od: Option<Instant>,
    /// podľa kľúča stiahnutej položky
    polozky: BTreeMap<String, Polozka>,
    spojene: Spojene,
    /// zmena, ktorá ešte nie je v pamäti programu alebo v spoločnom priečinku
    neulozene: bool,
    nezapisane: bool,
    /// zvýši sa pri každej zmene našich stavov
    verzia: u64,
    spojenie: u64,
}

/// Náhodné označenie tohto programu na tomto počítači.
fn nove_zariadenie() -> String {
    const ZNAKY: &[u8; 36] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let b = orchidea_siet::http::nahoda_jadra(8).unwrap_or_default();
    b.iter().map(|x| char::from(ZNAKY[usize::from(*x) % 36])).collect()
}

/// Titul knižnice ako záznam stavu. Relácia, ktorá nie je film ani časť seriálu s číslom, titul nie je.
fn zaznam(t: &TitulKniznice) -> Option<StavTitulu> {
    let (druh, seria, cast) = match t.druh {
        DruhKniznice::Film => (DruhTitulu::Film, None, None),
        DruhKniznice::Diel { seria, diel } => {
            (DruhTitulu::Serial, (!t.seria_odhad).then_some(seria), Some(diel?))
        }
        DruhKniznice::Relacia => return None,
    };
    let nazov = bez_znaciek_poskytovatela(&t.nazov);
    let predpona = if druh == DruhTitulu::Film { "movie" } else { "tv" };
    (!nazov.is_empty()).then(|| StavTitulu {
        druh: Some(druh),
        tmdb: t.tmdb.map(|i| format!("{predpona}/{i}")),
        povodny: t.povodny.clone().filter(|p| *p != nazov),
        nazov: Some(nazov),
        rok: t.rok.and_then(|r| i32::try_from(r).ok()),
        seria,
        cast,
        ..StavTitulu::default()
    })
}

fn z_relacie(r: &Relacia) -> StavTitulu {
    StavTitulu {
        druh: Some(if r.druh == Druh::Film { DruhTitulu::Film } else { DruhTitulu::Serial }),
        tmdb: r.tmdb.clone(),
        imdb: r.imdb.clone(),
        nazov: Some(r.nazov.clone()),
        povodny: r.povodny.clone(),
        rok: r.rok,
        seria: r.seria,
        cast: r.cast,
        ..StavTitulu::default()
    }
}

/// Stiahnutý titul ako relácia, podľa ktorej sa hľadá jeho stav.
pub fn ako_relacia(t: &TitulKniznice) -> Option<Relacia> {
    let z = zaznam(t)?;
    let druh = if z.druh == Some(DruhTitulu::Film) { Druh::Film } else { Druh::Serial };
    Some(Relacia {
        tmdb: z.tmdb,
        povodny: z.povodny,
        rok: z.rok,
        seria: z.seria,
        cast: z.cast,
        ..Relacia::nova("", "", 0, 0, z.nazov?, druh)
    })
}

impl Tituly {
    pub fn nacitaj(pamat: &Path, teraz: i64) -> Tituly {
        let subor =
            |m: &str| std::fs::read_to_string(pamat.join(m)).ok().and_then(|t| Subor::citaj(&t, teraz).ok());
        let mut polozky = BTreeMap::new();
        for r in std::fs::read_to_string(pamat.join(SUBOR_POLOZIEK)).unwrap_or_default().lines() {
            if let [k, kedy, ostatne @ ..] = riadok_z_textu(r).as_slice()
                && let Ok(kedy) = kedy.parse()
            {
                polozky.insert(k.clone(), Polozka { kedy, subor: ostatne.first().map(PathBuf::from) });
            }
        }
        let mut t = Tituly {
            nase: subor(SUBOR_PAMATE).unwrap_or_else(|| Subor {
                zariadenie: nove_zariadenie(),
                program: Some("orchidea".into()),
                tituly: Vec::new(),
            }),
            cudzie: subor(SUBOR_CUDZI),
            web: Vec::new(),
            precitany: None,
            chyba_od: None,
            polozky,
            spojene: Spojene::default(),
            neulozene: false,
            nezapisane: true,
            verzia: 0,
            spojenie: 0,
        };
        t.spoj();
        t
    }

    /// Označenie tohto programu na tomto počítači (nepovinné pole `zariadenie` v našich súboroch).
    pub fn zariadenie(&self) -> &str {
        &self.nase.zariadenie
    }

    /// To isté označenie používa aj iný počítač (skopírovaný disk).
    pub fn nove_oznacenie(&mut self) {
        self.nase.zariadenie = nove_zariadenie();
        self.zmenene();
    }

    /// Mení sa s každou zmenou spojených stavov.
    pub fn spojenie(&self) -> u64 {
        self.spojenie
    }

    fn spoj(&mut self) {
        self.spojenie += 1;
        let v: Vec<&Subor> = std::iter::once(&self.nase).chain(&self.cudzie).collect();
        self.spojene = Spojene::s_webom(&v, &self.web);
    }

    pub fn verzia(&self) -> u64 {
        self.verzia
    }

    /// Uloží označenie programu aj vtedy, keď ešte nie je čo povedať.
    pub fn zachovaj(&mut self) {
        self.neulozene = true;
    }

    /// Naše tituly rozdelené na záznamy pre web.
    pub fn davky(&self, doterajsie: &[&str]) -> Vec<(String, String)> {
        self.nase.davky(doterajsie)
    }

    /// Stavy z iných počítačov. Čo je z tohto počítača (aj Večernica cez spoločný priečinok), sa z webu neberie.
    pub fn nastav_web(&mut self, mut web: Vec<Subor>) -> bool {
        web.retain(|s| {
            s.zariadenie != self.nase.zariadenie
                && self.cudzie.as_ref().is_none_or(|c| c.zariadenie != s.zariadenie)
        });
        let zmena = web != self.web;
        if zmena {
            self.web = web;
            self.spoj();
        }
        zmena
    }

    /// Synchronizácia sa vypla: pozreté, rozpozerané a chcem z iných počítačov ostanú, stiahnuté nie.
    pub fn zabudni_web(&mut self) -> bool {
        let web = std::mem::take(&mut self.web);
        for s in &web {
            self.nase.prevezmi(s);
        }
        if !web.is_empty() {
            self.zmenene();
        }
        !web.is_empty()
    }

    /// Prevezme stavy záznamu, ktorý už nikto nepíše. Stiahnuté len vtedy, keď ho písal tento program (`nas`, aj
    /// pod predošlým označením).
    pub fn prevezmi_z_webu(&mut self, s: &Subor, nas: bool) {
        let nas = nas || s.zariadenie == self.nase.zariadenie;
        if nas {
            for t in s.tituly.iter().filter(|t| t.stiahnute.is_some_and(|z| z.ano)) {
                self.nase.stiahnute(t, t.stiahnute.map_or(0, |z| z.zmenene));
            }
        }
        let predtym = self.nase.clone();
        self.nase.prevezmi(s);
        if self.nase != predtym || nas {
            self.zmenene();
        }
    }

    /// Zmenilo sa niečo v stavoch: spojiť znova a uložiť.
    fn zmenene(&mut self) {
        (self.neulozene, self.nezapisane) = (true, true);
        self.verzia += 1;
        self.spoj();
    }

    /// Dokončené úlohy radu; `true` = pribudlo niečo nové.
    pub fn dokoncene(&mut self, ulohy: &[Uloha], teraz: i64) -> bool {
        let mut zmena = false;
        for u in ulohy.iter().filter(|u| u.stav == StavUlohy::Hotova) {
            let Some(h) = &u.hotovy else { continue };
            let subor = Some(h.subor.clone());
            if self.polozky.get(u.kluc()).is_some_and(|p| p.subor == subor) {
                continue;
            }
            self.polozky.insert(u.kluc().to_string(), Polozka { kedy: teraz, subor });
            if let Some(z) = zaznam(&h.titul) {
                self.nase.stiahnute(&z, teraz);
            }
            zmena = true;
        }
        if zmena {
            self.polozky.retain(|k, p| !k.starts_with("archiv:") || p.kedy + RELACIA_OSTAVA_S > teraz);
            self.zmenene();
        }
        zmena
    }

    /// Stiahla sa už táto položka (kľúč plánu, napríklad `archiv:42:1798300000`)?
    pub fn stiahnuta(&self, kluc: &str) -> bool {
        self.polozky.contains_key(kluc)
    }

    /// Stiahnutý súbor, ak je stále na svojom mieste.
    pub fn subor(&self, kluc: &str) -> Option<PathBuf> {
        self.polozky.get(kluc)?.subor.clone().filter(|c| c.is_file())
    }

    /// Človek označil titul alebo označenie zrušil. Čas je väčší než pri doterajšom stave, aj z iného programu.
    pub fn oznac(&mut self, r: &Relacia, co: Oznacenie, ano: bool, teraz: i64) {
        let mut doteraz = self.spojene.zmenene(r, co);
        if co == Oznacenie::Pozrete && ano {
            // rozpozerané z počítača, ktorého hodiny idú dopredu, by inak platilo ďalej
            doteraz = doteraz.max(self.spojene.rozpozerane(r).map(|x| x.zmenene));
        }
        let doteraz = doteraz.unwrap_or(0);
        let z = Znacka { ano, zmenene: teraz.max(doteraz + 1) };
        self.nase.oznac(&z_relacie(r), co, z);
        self.zmenene();
    }

    /// Kde sa titul naposledy prestal pozerať; `None` aj vtedy, keď je odvtedy pozretý.
    pub fn rozpozerane(&self, r: &Relacia) -> Option<Rozpozerane> {
        self.stav(r).rozpozerane?;
        self.spojene.rozpozerane(r)
    }

    /// Človek skončil na tomto mieste (podiel 0 až 1 z dĺžky v sekundách).
    pub fn rozpozeraj(&mut self, r: &Relacia, podiel: f64, dlzka_s: u32, teraz: i64) {
        let pozrete = self.spojene.zmenene(r, Oznacenie::Pozrete);
        let doteraz = self.spojene.rozpozerane(r).map(|x| x.zmenene).max(pozrete).unwrap_or(0);
        let x = Rozpozerane { podiel, dlzka: Some(dlzka_s), zmenene: teraz.max(doteraz + 1) };
        self.nase.rozpozeraj(&z_relacie(r), x);
        self.zmenene();
    }

    /// Čo vieme o relácii TV programu.
    pub fn stav(&self, r: &Relacia) -> StavVPrograme {
        self.spojene.stav(r)
    }

    /// Prečíta súbor Večernice, keď sa zmenil. Vráti, či sa niečo zmenilo, a vetu pre človeka.
    pub fn skontroluj(&mut self, priecinok: &Path, teraz: i64) -> (bool, Option<String>) {
        let c = priecinok.join(JEJ_SUBOR);
        let Some(o) = odtlacok(&c) else {
            self.precitany = None;
            return (self.zmizol(priecinok), None);
        };
        self.chyba_od = None;
        if self.precitany == Some(o) || o.0 > NAJVIAC_BAJTOV {
            return (false, None);
        }
        // súbor práve vymieňa iný program: skúsi sa znova pri ďalšej kontrole
        let Ok(t) = std::fs::read_to_string(&c) else { return (false, None) };
        self.precitany = Some(o);
        match Subor::citaj(&t, teraz) {
            Ok(s) if s.zariadenie == self.nase.zariadenie => (false, None),
            Ok(s) => {
                if let Some(predtym) = self.cudzie.take_if(|p| p.zariadenie != s.zariadenie) {
                    self.nase.prevezmi(&predtym);
                }
                if self.cudzie.as_ref() == Some(&s) {
                    return (false, None);
                }
                self.cudzie = Some(s);
                self.zmenene();
                (true, None)
            }
            Err(ChybaSuboru::NovsiaVerzia { .. }) => {
                (false, Some("Večernica zapisuje stav titulov v novšej verzii. Aktualizuj ORCHIDEU.".into()))
            }
            // poškodený súbor nie je prázdny zoznam, platí posledný dobrý
            Err(_) => (false, None),
        }
    }

    fn zmizol(&mut self, priecinok: &Path) -> bool {
        if self.cudzie.is_none() || !priecinok.is_dir() {
            self.chyba_od = None;
            return false;
        }
        if self.chyba_od.get_or_insert_with(Instant::now).elapsed() < ZMIZOL_PO {
            return false;
        }
        self.prevezmi_cudzie();
        true
    }

    fn prevezmi_cudzie(&mut self) {
        self.chyba_od = None;
        if let Some(c) = self.cudzie.take() {
            self.nase.prevezmi(&c);
            self.zmenene();
        }
    }

    /// Uloží zmeny do pamäte programu a náš súbor do spoločného priečinka. Neúspešný zápis sa zopakuje pri ďalšom
    /// volaní; kým nie je čo povedať, súbor nevznikne.
    pub fn uloz(&mut self, pamat: &Path, priecinok: &Path, teraz: i64) -> std::io::Result<()> {
        if self.neulozene {
            let polozky: String = self
                .polozky
                .iter()
                .map(|(k, p)| {
                    let subor = p.subor.as_ref().map(|c| c.display().to_string());
                    let r: Vec<String> = [k.clone(), p.kedy.to_string()].into_iter().chain(subor).collect();
                    riadok_textom(&r) + "\n"
                })
                .collect();
            std::fs::create_dir_all(pamat)?;
            vymen(&pamat.join(SUBOR_PAMATE), &self.nase.zapis(teraz))?;
            vymen(&pamat.join(SUBOR_POLOZIEK), &polozky)?;
            match &self.cudzie {
                Some(c) => vymen(&pamat.join(SUBOR_CUDZI), &c.zapis(teraz))?,
                None => drop(std::fs::remove_file(pamat.join(SUBOR_CUDZI))),
            }
            self.neulozene = false;
        }
        let c = priecinok.join(NAS_SUBOR);
        if !self.nase.tituly.is_empty()
            && platne_zariadenie(&self.nase.zariadenie)
            && (self.nezapisane || !c.exists())
            && priecinok.is_dir()
        {
            vymen(&c, &self.nase.zapis(teraz))?;
            self.nezapisane = false;
        }
        Ok(())
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const T: i64 = 1_798_480_800;

    fn film(nazov: &str, rok: Option<u32>) -> TitulKniznice {
        TitulKniznice { druh: DruhKniznice::Film, nazov: nazov.into(), rok, ..TitulKniznice::default() }
    }

    fn relacia(nazov: &str, rok: i32) -> Relacia {
        let mut r = Relacia::nova("1", "x1", 0, 60, nazov, Druh::Film);
        r.rok = Some(rok);
        r
    }

    #[test]
    fn zaznam_len_pre_film_a_cast_s_cislom() {
        let z = zaznam(&TitulKniznice { tmdb: Some(9), ..film("SK | Lipový med", Some(2012)) }).unwrap();
        assert_eq!((z.nazov.as_deref(), z.tmdb.as_deref()), (Some("Lipový med"), Some("movie/9")));
        let diel = |diel| TitulKniznice {
            druh: DruhKniznice::Diel { seria: 2, diel },
            tmdb: Some(7),
            ..film("Dolina", None)
        };
        let z = zaznam(&diel(Some(5))).unwrap();
        assert_eq!((z.seria, z.cast, z.tmdb.as_deref()), (Some(2), Some(5), Some("tv/7")));
        let z = zaznam(&TitulKniznice { seria_odhad: true, ..diel(Some(5)) }).unwrap();
        assert_eq!((z.seria, z.cast), (None, Some(5)), "neznáma séria sa nehlási ako prvá");
        assert!(zaznam(&diel(None)).is_none(), "bez čísla časti by bol stiahnutý celý seriál");
        assert!(zaznam(&TitulKniznice { druh: DruhKniznice::Relacia, ..film("Správy", None) }).is_none());
    }

    #[test]
    fn vymena_s_vecernicou() {
        let d = std::env::temp_dir().join(format!("orchidea-tituly-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (pamat, vst) = (d.join("pamat"), d.join("vymena"));
        std::fs::create_dir_all(&vst).unwrap();
        let mut t = Tituly::nacitaj(&pamat, T);
        assert!(platne_zariadenie(t.zariadenie()));
        t.uloz(&pamat, &vst, T).unwrap();
        assert!(!vst.join(NAS_SUBOR).exists() && !pamat.join(SUBOR_PAMATE).exists(), "nie je čo zapísať");

        // stiahnutý film: náš súbor vznikne, bez zmeny sa neprepisuje
        t.nase.stiahnute(&zaznam(&film("Lipový med", Some(2012))).unwrap(), T);
        t.zmenene();
        t.uloz(&pamat, &vst, T).unwrap();
        t.uloz(&pamat, &vst, T + 9).unwrap();
        let nas = std::fs::read_to_string(vst.join(NAS_SUBOR)).unwrap();
        assert!(nas.contains(&format!(r#""kedy":{T},"program":"orchidea""#)), "{nas}");
        assert!(t.stav(&relacia("Lipový med", 2012)).stiahnute);

        // Večernica: pozreté a chcem
        let jej = |zariadenie: &str, verzia: u32, ano: bool, cas: i64| {
            let t = format!(
                r#"{{"format":"stav-titulov","verzia":{verzia},"program":"vecernica","zariadenie":"{zariadenie}","tituly":[
                {{"druh":"film","klucTitulu":"lipovy med|2012","nazov":"Lipový med","rok":2012,"pozrete":{{"ano":{ano},"zmenene":{cas}}}}},
                {{"druh":"film","klucTitulu":"strazca majaka|1987","nazov":"Strážca majáka","rok":1987,"chcem":{{"ano":true,"zmenene":5}}}}]}}"#
            );
            std::fs::write(vst.join(JEJ_SUBOR), t).unwrap();
        };
        jej("v1v1v1v1", 1, true, 50);
        assert_eq!(t.skontroluj(&vst, T), (true, None));
        assert_eq!(t.skontroluj(&vst, T), (false, None), "bez zmeny sa nečíta");
        let s = t.stav(&relacia("Lipový med", 2012));
        assert!(s.pozrete && s.stiahnute);
        // novšia verzia: platí posledný dobrý stav, človek sa to dozvie
        jej("v1v1v1v1", 2, false, 60_000);
        assert!(matches!(t.skontroluj(&vst, T), (false, Some(_))));
        assert!(t.stav(&relacia("Lipový med", 2012)).pozrete);
        // preinštalovaná Večernica: stavy starého zariadenia ostanú, novšia zmena platí
        jej("w2w2w2w2", 1, false, 90);
        assert!(t.skontroluj(&vst, T).0);
        assert!(!t.stav(&relacia("Lipový med", 2012)).pozrete);
        assert_eq!(t.nase.tituly.len(), 2, "prevzaté zo starého zariadenia");
        t.uloz(&pamat, &vst, T).unwrap();

        // po novom spustení je všetko späť aj bez súboru; keď zmizne nadobro, stavy ostanú naše
        std::fs::remove_file(vst.join(JEJ_SUBOR)).unwrap();
        let zariadenie = t.zariadenie().to_string();
        let mut t = Tituly::nacitaj(&pamat, T);
        assert_eq!(t.zariadenie(), zariadenie);
        assert!(t.stav(&relacia("Strážca majáka", 1987)).chcem);
        assert!(!t.skontroluj(&vst, T).0, "krátko chýbajúci súbor nič neznamená");
        t.prevezmi_cudzie();
        t.uloz(&pamat, &vst, T).unwrap();
        assert!(!pamat.join(SUBOR_CUDZI).exists());
        let t = Tituly::nacitaj(&pamat, T);
        let s = t.stav(&relacia("Lipový med", 2012));
        assert!(!s.pozrete && s.stiahnute && t.stav(&relacia("Strážca majáka", 1987)).chcem);
        let _ = std::fs::remove_dir_all(&d);
    }
}

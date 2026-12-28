//! **Stav relácií pre Večernicu** (dohoda 28. 12. 2026) – čo sa stalo s reláciami, ktoré Večernica poslala na
//! stiahnutie ([`crate::na_stiahnutie`]). ORCHIDEA ho zapisuje do **toho istého priečinka** ako jediný súbor
//! [`MENO_SUBORU`] (najprv s príponou `.nove`, potom ho premenuje); Večernica ho len číta a pri relácii ukáže.
//!
//! `{"format": "stav-relacii", "verzia": 1, "kedy": …, "relacie": [{"stanica", "idStanice", "od", "do", "nazov",
//! "stav", "podiel", "dovod"}]}` – `stanica` až `nazov` sú presne také, aké prišli; `stav` je `caka` (ešte
//! neskončila), `pripravene` (vo fronte, spustí ju človek), `stahuje` (`podiel` 0 – 1), `hotove` alebo `nejde`
//! (`dovod` = veta pre človeka). Záznam zmizne [`UCHOVA_S`] po skončení relácie.
//!
//! V súbore **nikdy nie sú** cesty, adresy, účty ani mená poskytovateľov.

use crate::pamat::{riadok_textom, riadok_z_textu};
use orchidea_media::json::Json;
use orchidea_tvprogram::oznacene::OznacenaRelacia;
use std::path::Path;

/// Súbor v priečinku výberov.
pub const MENO_SUBORU: &str = "stav-relacii.json";
/// Vlastná pamäť aplikácie (prevzaté relácie a posledný stav).
const SUBOR_PAMATE: &str = "stav-relacii.txt";
/// Najdlhší dôvod, aký Večernica prečíta (znaky).
pub const NAJVIAC_DOVOD: usize = 200;
/// Ako dlho po skončení relácie záznam ostáva.
pub const UCHOVA_S: i64 = 30 * 86_400;

/// Stav prevzatej relácie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StavRelacie {
    /// ešte neskončila
    Caka,
    /// vo fronte Na stiahnutie
    Pripravene,
    /// sťahuje sa (percentá)
    Stahuje(u8),
    Hotove,
    /// nedá sa stiahnuť (veta pre človeka)
    Nejde(String),
}

impl StavRelacie {
    fn id(&self) -> &'static str {
        match self {
            StavRelacie::Caka => "caka",
            StavRelacie::Pripravene => "pripravene",
            StavRelacie::Stahuje(_) => "stahuje",
            StavRelacie::Hotove => "hotove",
            StavRelacie::Nejde(_) => "nejde",
        }
    }
}

/// Relácia tak, ako prišla z Večernice, a jej stav.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prevzata {
    pub stanica: String,
    pub id_stanice: Option<String>,
    pub nazov_stanice: Option<String>,
    pub od: i64,
    pub do_: i64,
    pub nazov: String,
    pub stav: StavRelacie,
    /// dôvod človek videl a skryl
    pub skryta: bool,
}

impl Prevzata {
    pub fn nova(r: &OznacenaRelacia) -> Prevzata {
        Prevzata {
            stanica: r.stanica.clone(),
            id_stanice: r.id_stanice.clone(),
            nazov_stanice: r.nazov_stanice.clone(),
            od: r.od,
            do_: r.do_,
            nazov: r.nazov.clone(),
            stav: StavRelacie::Caka,
            skryta: false,
        }
    }

    /// Kľúč v rámci výberov (Večernica reláciu pozná podľa stanice a začiatku).
    pub fn kluc(&self) -> String {
        format!("{}|{}", self.stanica, self.od)
    }

    fn do_json(&self) -> Json {
        let mut o: Vec<(String, Json)> = vec![("stanica".into(), self.stanica.as_str().into())];
        if let Some(i) = &self.id_stanice {
            o.push(("idStanice".into(), i.as_str().into()));
        }
        o.push(("od".into(), self.od.into()));
        o.push(("do".into(), self.do_.into()));
        o.push(("nazov".into(), self.nazov.as_str().into()));
        o.push(("stav".into(), self.stav.id().into()));
        match &self.stav {
            StavRelacie::Stahuje(p) => {
                o.push(("podiel".into(), Json::Cislo(format!("{:.2}", f64::from((*p).min(100)) / 100.0))));
            }
            StavRelacie::Nejde(d) => {
                o.push(("dovod".into(), d.chars().take(NAJVIAC_DOVOD).collect::<String>().into()));
            }
            _ => {}
        }
        Json::Objekt(o)
    }

    fn do_riadka(&self) -> String {
        let dovod = if let StavRelacie::Nejde(d) = &self.stav { d.clone() } else { String::new() };
        riadok_textom(&[
            self.stanica.clone(),
            self.id_stanice.clone().unwrap_or_default(),
            self.nazov_stanice.clone().unwrap_or_default(),
            self.od.to_string(),
            self.do_.to_string(),
            self.nazov.clone(),
            self.stav.id().into(),
            dovod,
            u8::from(self.skryta).to_string(),
        ])
    }

    fn z_riadka(t: &str) -> Option<Prevzata> {
        let p = riadok_z_textu(t);
        let volitelne = |i: usize| p.get(i).filter(|x| !x.is_empty()).cloned();
        Some(Prevzata {
            stanica: volitelne(0)?,
            id_stanice: volitelne(1),
            nazov_stanice: volitelne(2),
            od: p.get(3)?.parse().ok()?,
            do_: p.get(4)?.parse().ok()?,
            nazov: volitelne(5)?,
            stav: match p.get(6)?.as_str() {
                "pripravene" => StavRelacie::Pripravene,
                "stahuje" => StavRelacie::Stahuje(0),
                "hotove" => StavRelacie::Hotove,
                "nejde" => StavRelacie::Nejde(p.get(7).cloned().unwrap_or_default()),
                _ => StavRelacie::Caka,
            },
            skryta: p.get(8).is_some_and(|x| x == "1"),
        })
    }
}

/// Prevzaté relácie a to, čo je už zapísané (súbor sa prepíše, len keď sa niečo zmenilo).
#[derive(Debug, Default)]
pub struct StavRelacii {
    relacie: Vec<Prevzata>,
    zapisane: Option<String>,
    ulozene: Option<String>,
}

impl StavRelacii {
    pub fn nacitaj(pamat: &Path) -> StavRelacii {
        let t = std::fs::read_to_string(pamat.join(SUBOR_PAMATE)).unwrap_or_default();
        let relacie = t.lines().filter(|r| !r.starts_with('#')).filter_map(Prevzata::z_riadka).collect();
        StavRelacii { relacie, zapisane: None, ulozene: None }
    }

    pub fn relacie(&self) -> &[Prevzata] {
        &self.relacie
    }

    pub fn je_prazdny(&self) -> bool {
        self.relacie.is_empty()
    }

    /// Zapamätá prevzatú reláciu; už známa začína odznova (človek ju poslal ešte raz).
    pub fn pridaj(&mut self, r: &OznacenaRelacia) {
        let n = Prevzata::nova(r);
        self.relacie.retain(|x| x.kluc() != n.kluc());
        self.relacie.push(n);
        self.relacie.sort_by(|a, b| a.od.cmp(&b.od).then_with(|| a.stanica.cmp(&b.stanica)));
    }

    /// Stav známej relácie – podľa trvalého označenia stanice, inak podľa stanice (a začiatku).
    pub fn stav(&self, r: &OznacenaRelacia) -> Option<&StavRelacie> {
        self.relacie
            .iter()
            .find(|x| {
                x.od == r.od
                    && (x.stanica == r.stanica || (x.id_stanice.is_some() && x.id_stanice == r.id_stanice))
            })
            .map(|x| &x.stav)
    }

    /// Známa relácia prišla znova, ale pod iným kľúčom stanice (Večernica zmenila zdroj programu) – stav musí byť
    /// v súbore aj pod ním, lebo Večernica páruje podľa stanice a začiatku.
    pub fn pridaj_pod_inym_klucom(&mut self, r: &OznacenaRelacia) {
        if let Some(stav) = self.stav(r).cloned()
            && !self.relacie.iter().any(|x| x.stanica == r.stanica && x.od == r.od)
        {
            self.pridaj(r);
            if let Some(x) = self.relacie.iter_mut().find(|x| x.stanica == r.stanica && x.od == r.od) {
                x.stav = stav;
            }
        }
    }

    /// Nové stavy (v poradí [`Self::relacie`]); vráti relácie, ktoré sa **práve teraz** ukázali ako nedostupné.
    pub fn nastav(&mut self, stavy: Vec<StavRelacie>) -> Vec<Prevzata> {
        let mut nove = Vec::new();
        for (r, s) in self.relacie.iter_mut().zip(stavy) {
            if r.stav == s {
                continue;
            }
            let bola = matches!(r.stav, StavRelacie::Nejde(_));
            r.stav = s;
            if matches!(r.stav, StavRelacie::Nejde(_)) && !bola {
                r.skryta = false;
                nove.push(r.clone());
            }
        }
        nove
    }

    /// Skryje dôvod nedostupnej relácie v ORCHIDEI (vo výstupe pre Večernicu ostáva).
    pub fn skry(&mut self, kluc: &str) -> bool {
        self.relacie.iter_mut().find(|r| r.kluc() == kluc).is_some_and(|r| {
            r.skryta = true;
            true
        })
    }

    /// Zahodí staré záznamy.
    pub fn vycisti(&mut self, teraz: i64) {
        self.relacie.retain(|r| r.do_ + UCHOVA_S > teraz);
    }

    /// Obsah súboru pre Večernicu.
    pub fn zapis(&self, kedy: i64) -> String {
        Json::Objekt(vec![
            ("format".into(), "stav-relacii".into()),
            ("verzia".into(), 1u64.into()),
            ("kedy".into(), kedy.into()),
            ("relacie".into(), Json::Pole(self.relacie.iter().map(Prevzata::do_json).collect())),
        ])
        .zapis()
    }

    /// Uloží zmeny: vlastnú pamäť aplikácie a súbor pre Večernicu. Bez zmeny sa nezapisuje nič; kým z Večernice
    /// nič neprišlo, súbor nevznikne. Neúspešný zápis sa zopakuje pri ďalšom volaní.
    pub fn uloz(&mut self, pamat: &Path, priecinok: &Path, teraz: i64) -> std::io::Result<()> {
        let mut t = String::from("# ORCHIDEA: relácie prevzaté z Večernice a ich stav\n");
        for r in &self.relacie {
            t.push_str(&r.do_riadka());
            t.push('\n');
        }
        if self.ulozene.as_ref() != Some(&t) && (!self.relacie.is_empty() || self.ulozene.is_some()) {
            std::fs::create_dir_all(pamat)?;
            vymen(&pamat.join(SUBOR_PAMATE), &t)?;
            self.ulozene = Some(t);
        }
        // čas zápisu sám o sebe nie je zmena
        let obsah = self.zapis(0);
        if self.zapisane.as_ref() != Some(&obsah)
            && (!self.relacie.is_empty() || self.zapisane.is_some())
            && priecinok.is_dir()
        {
            vymen(&priecinok.join(MENO_SUBORU), &self.zapis(teraz))?;
            self.zapisane = Some(obsah);
        }
        Ok(())
    }
}

/// Zápis cez súbor `.nove` a premenovanie – čitateľ nikdy neuvidí polovicu.
fn vymen(c: &Path, t: &str) -> std::io::Result<()> {
    let mut nove = c.as_os_str().to_owned();
    nove.push(".nove");
    std::fs::write(&nove, t)?;
    std::fs::rename(&nove, c)
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn relacia(stanica: &str, id: Option<&str>, od: i64, nazov: &str) -> OznacenaRelacia {
        let id = id.map(|i| format!(r#","idStanice":"{i}""#)).unwrap_or_default();
        let t = format!(
            r#"{{"format":"vyber-relacii","verzia":1,"relacie":[{{"stanica":"{stanica}"{id},"od":{od},"do":{},"nazov":"x"}}]}}"#,
            od + 3600
        );
        let mut r = orchidea_tvprogram::Oznacene::citaj(&t).unwrap().0.relacie()[0].clone();
        r.nazov = nazov.into();
        r
    }

    #[test]
    fn subor_ma_dohodnuty_tvar() {
        let mut s = StavRelacii::default();
        s.pridaj(&relacia("a", Some("sk.javor"), 1000, "Doktor Hrach"));
        s.pridaj(&relacia("x9", None, 5000, "Smiech \"do\" tmy"));
        s.nastav(vec![StavRelacie::Stahuje(42), StavRelacie::Nejde("Stanica nemá archív.".into())]);
        assert_eq!(
            s.zapis(77),
            r#"{"format":"stav-relacii","verzia":1,"kedy":77,"relacie":[{"stanica":"a","idStanice":"sk.javor","od":1000,"do":4600,"nazov":"Doktor Hrach","stav":"stahuje","podiel":0.42},{"stanica":"x9","od":5000,"do":8600,"nazov":"Smiech \"do\" tmy","stav":"nejde","dovod":"Stanica nemá archív."}]}"#
        );
    }

    #[test]
    fn zapisuje_len_zmenu_a_prezije_nove_spustenie() {
        let d = std::env::temp_dir().join(format!("orchidea-stav-relacii-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (pamat, vst) = (d.join("pamat"), d.join("Na stiahnutie"));
        std::fs::create_dir_all(&vst).unwrap();
        let c = vst.join(MENO_SUBORU);
        let mut s = StavRelacii::nacitaj(&pamat);
        s.uloz(&pamat, &vst, 1).unwrap();
        assert!(!c.exists(), "bez výberu z Večernice súbor nevznikne");
        s.pridaj(&relacia("a", Some("sk.javor"), 1000, "Prvá\tčasť"));
        s.uloz(&pamat, &vst, 2).unwrap();
        s.uloz(&pamat, &vst, 3).unwrap();
        assert!(std::fs::read_to_string(&c).unwrap().contains(r#""kedy":2,"#), "bez zmeny sa neprepisuje");
        assert!(s.nastav(vec![StavRelacie::Hotove]).is_empty());
        s.uloz(&pamat, &vst, 4).unwrap();
        assert!(std::fs::read_to_string(&c).unwrap().contains(r#""stav":"hotove""#));
        assert_eq!(std::fs::read_dir(&vst).unwrap().count(), 1, "súbor .nove neostáva");
        // nové spustenie si stav pamätá
        let mut s = StavRelacii::nacitaj(&pamat);
        assert_eq!(s.relacie().len(), 1);
        assert_eq!(
            (s.relacie()[0].nazov.as_str(), &s.relacie()[0].stav),
            ("Prvá\tčasť", &StavRelacie::Hotove)
        );
        // 30 dní po skončení záznam zmizne aj zo súboru
        s.vycisti(4600 + UCHOVA_S - 1);
        assert_eq!(s.relacie().len(), 1);
        s.uloz(&pamat, &vst, 5).unwrap();
        s.vycisti(4600 + UCHOVA_S);
        s.uloz(&pamat, &vst, 6).unwrap();
        assert!(std::fs::read_to_string(&c).unwrap().contains(r#""relacie":[]"#));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn nedostupna_sa_ohlasi_raz_a_da_sa_skryt() {
        let mut s = StavRelacii::default();
        s.pridaj(&relacia("a", None, 1000, "Prvá"));
        let nejde = || vec![StavRelacie::Nejde("Stanica nemá archív.".into())];
        assert_eq!(s.nastav(nejde()).len(), 1);
        assert!(s.nastav(nejde()).is_empty(), "druhý raz sa nehlási");
        assert!(s.skry("a|1000") && s.relacie()[0].skryta);
        // tá istá stanica pod iným kľúčom má rovnaký stav, cudzia relácia záznam nedostane
        let mut t = StavRelacii::default();
        t.pridaj(&relacia("101", Some("sk.javor"), 1000, "Prvá"));
        t.nastav(vec![StavRelacie::Hotove]);
        t.pridaj_pod_inym_klucom(&relacia("x7", Some("sk.javor"), 1000, "Prvá"));
        t.pridaj_pod_inym_klucom(&relacia("x7", Some("sk.javor"), 1000, "Prvá"));
        t.pridaj_pod_inym_klucom(&relacia("x8", Some("cz.dolina"), 1000, "Iná"));
        assert_eq!(t.relacie().len(), 2);
        assert!(t.relacie().iter().all(|x| x.stav == StavRelacie::Hotove));
        // dôvod je najviac 200 znakov
        t.nastav(vec![StavRelacie::Nejde("ž".repeat(300)), StavRelacie::Hotove]);
        assert_eq!(t.zapis(1).matches('ž').count(), NAJVIAC_DOVOD);
        // poslaná znova začína odznova
        s.pridaj(&relacia("a", None, 1000, "Prvá"));
        assert_eq!((s.relacie().len(), &s.relacie()[0].stav), (1, &StavRelacie::Caka));
        assert!(!s.relacie()[0].skryta);
    }
}

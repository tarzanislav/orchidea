//! **Moje TV stanice spoločné s Večernicou** (vlastník 28. 12. 2026: keď si ich zostaví vo Večernici, majú sa
//! premietnuť aj v ORCHIDEI). V priečinku výberov ([`crate::na_stiahnutie`]) má každý program jeden vlastný súbor:
//! ORCHIDEA píše [`NAS_SUBOR`], Večernica [`JEJ_SUBOR`]; cudzí súbor sa len číta.
//!
//! `{"format": "moje-stanice", "verzia": 1, "zmenene": …, "stanice": [{"stanica", "idStanice", "nazovStanice"}]}` –
//! poradie v poli je poradie staníc, `zmenene` je čas poslednej zmeny, ktorú urobil **človek** (0 = nikdy).
//!
//! - platí zoznam s väčším `zmenene`; preberá sa celý aj s časom, preto sa programy neprepisujú dookola,
//! - prázdny zoznam prevezme neprázdny len pri rovnakom `zmenene` (zámerne vyprázdnený sa nenaplní starším),
//! - zoznam zostavený pred prvým spojením má `zmenene` 0; keď sa líšia, človek raz povie, ktorý platí ([`Vyber`]),
//! - pole `stanica` platí len v programe, ktorý súbor zapísal – hľadá sa podľa `idStanice`, potom podľa názvu,
//! - poškodený súbor nie je prázdny zoznam, preskočí sa,
//! - stanica, ktorú zoznam IPTV nepozná, sa nezahodí – čaká na svojom mieste a v našom súbore sa vráti bez zmeny,
//! - pred prevzatím sa doterajší zoznam odloží do pamäte aplikácie ([`ZALOHA`]).
//!
//! V súbore nikdy nie sú adresy, účty ani mená poskytovateľov.

use crate::pamat::{riadok_textom, riadok_z_textu};
use orchidea_media::json::Json;
use orchidea_tvprogram::json::{ChybaSuboru, cislo, otvor, text};
use std::path::Path;

pub const NAS_SUBOR: &str = "moje-stanice-orchidea.json";
pub const JEJ_SUBOR: &str = "moje-stanice-vecernica.json";
const FORMAT: &str = "moje-stanice";
const SUBOR_PAMATE: &str = "moje-stanice.txt";
/// Zoznam pred posledným prevzatím z Večernice.
pub const ZALOHA: &str = "moje-stanice-predtym.txt";
/// Najväčší súbor (bajty) a najviac staníc.
const NAJVIAC_BAJTOV: u64 = 1 << 20;
const NAJVIAC_STANIC: usize = 2000;

/// Stanica zoznamu. `id` = číslo stanice služby, `None` = čaká, v zozname IPTV sa zatiaľ nenašla.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moja {
    pub id: Option<u64>,
    pub stanica: String,
    pub id_stanice: Option<String>,
    pub nazov: String,
}

/// Zoznam a čas poslednej zmeny človekom.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Zoznam {
    pub zmenene: i64,
    pub stanice: Vec<Moja>,
}

impl Zoznam {
    pub fn citaj(t: &str) -> Result<Zoznam, ChybaSuboru> {
        let j = otvor(t, FORMAT, 1)?;
        let zle = |t: &str| ChybaSuboru::Json(t.into());
        let Some(Json::Pole(v)) = j.kluc("stanice") else { return Err(zle("chýba zoznam staníc")) };
        let zmenene = cislo(&j, "zmenene")
            .filter(|c| *c >= 0.0 && *c < 1e12 && c.fract() == 0.0)
            .ok_or_else(|| zle("neplatný čas zmeny"))?;
        let stanice: Vec<Moja> = v
            .iter()
            .take(NAJVIAC_STANIC)
            .filter_map(|x| {
                Some(Moja {
                    id: None,
                    stanica: text(x, "stanica")?,
                    id_stanice: text(x, "idStanice"),
                    nazov: text(x, "nazovStanice")?,
                })
            })
            .collect();
        if stanice.is_empty() && !v.is_empty() {
            return Err(zle("ani jedna stanica sa nedá prečítať"));
        }
        Ok(Zoznam { zmenene: zmenene as i64, stanice })
    }

    pub fn zapis(&self) -> String {
        let stanice = self.stanice.iter().map(|s| {
            let mut o: Vec<(String, Json)> = vec![("stanica".into(), s.stanica.as_str().into())];
            if let Some(i) = &s.id_stanice {
                o.push(("idStanice".into(), i.as_str().into()));
            }
            o.push(("nazovStanice".into(), s.nazov.as_str().into()));
            Json::Objekt(o)
        });
        Json::Objekt(vec![
            ("format".into(), FORMAT.into()),
            ("verzia".into(), 1u64.into()),
            ("zmenene".into(), self.zmenene.into()),
            ("stanice".into(), Json::Pole(stanice.collect())),
        ])
        .zapis()
    }

    /// Čísla nájdených staníc v poradí zoznamu.
    pub fn cisla(&self) -> Vec<u64> {
        self.stanice.iter().filter_map(|s| s.id).collect()
    }

    fn do_pamate(&self, spojene: bool) -> String {
        let mut t = format!(
            "# ORCHIDEA: moje TV stanice spoločné s Večernicou\nzmenene\t{}\nspojene\t{}\n",
            self.zmenene,
            u8::from(spojene)
        );
        for s in &self.stanice {
            t.push_str(&riadok_textom(&[
                "stanica".into(),
                s.id.map(|i| i.to_string()).unwrap_or_default(),
                s.stanica.clone(),
                s.id_stanice.clone().unwrap_or_default(),
                s.nazov.clone(),
            ]));
            t.push('\n');
        }
        t
    }

    fn z_pamate(t: &str) -> (Zoznam, bool) {
        let mut z = Zoznam::default();
        let mut spojene = false;
        for r in t.lines() {
            let p = riadok_z_textu(r);
            match (p.first().map(String::as_str), p.get(1)) {
                (Some("zmenene"), Some(x)) => z.zmenene = x.parse().unwrap_or(0),
                (Some("spojene"), Some(x)) => spojene = x == "1",
                (Some("stanica"), Some(id)) if p.len() >= 5 => z.stanice.push(Moja {
                    id: id.parse().ok(),
                    stanica: p[2].clone(),
                    id_stanice: Some(p[3].clone()).filter(|x| !x.is_empty()),
                    nazov: p[4].clone(),
                }),
                _ => {}
            }
        }
        (z, spojene)
    }

    /// Človek zmenil obľúbené stanice v ORCHIDEI: nové poradie, čakajúce ostanú za stanicou, za ktorou boli.
    fn podla(&self, cisla: &[u64], popis: &dyn Fn(u64) -> Moja, teraz: i64) -> Zoznam {
        let mut stanice: Vec<Moja> = cisla
            .iter()
            .map(|&i| self.stanice.iter().find(|s| s.id == Some(i)).cloned().unwrap_or_else(|| popis(i)))
            .collect();
        let mut pred: Option<u64> = None;
        let mut za_nou = 0;
        for s in &self.stanice {
            if s.id.is_some() {
                pred = s.id;
                za_nou = 0;
                continue;
            }
            let kam = pred.and_then(|p| stanice.iter().position(|x| x.id == Some(p))).map_or(0, |i| i + 1);
            stanice.insert((kam + za_nou).min(stanice.len()), s.clone());
            za_nou += 1;
        }
        Zoznam { zmenene: teraz, stanice }
    }
}

/// Odpoveď človeka, keď sa zoznamy pri prvom spojení líšia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vyber {
    Orchidea,
    Vecernica,
    /// stanice z Večernice a za nimi tie, ktoré boli len v ORCHIDEI
    Spolu,
}

/// Spoločný zoznam: náš stav, čo je zapísané a čo sa už z Večernice prečítalo.
#[derive(Debug, Default)]
pub struct MojeStanice {
    zoznam: Zoznam,
    /// zoznamy sa už raz spojili – dovtedy je každý zostavený zvlášť a `zmenene` ostáva 0
    spojene: bool,
    /// zoznam z Večernice, ktorý čaká na odpoveď človeka
    otazka: Option<Zoznam>,
    rozhodnute: Option<Zoznam>,
    zapisane: Option<String>,
    precitane: Option<(u64, std::time::SystemTime)>,
}

/// Čo kontrola zistila.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Zmena {
    /// prevzatý zoznam z Večernice: čísla staníc v poradí a koľko staníc sa nenašlo
    Prevzate { cisla: Vec<u64>, nenajdene: usize },
}

impl MojeStanice {
    /// Z pamäte; prvýkrát prázdny, naplnia ho doterajšie obľúbené.
    pub fn nacitaj(pamat: &Path) -> MojeStanice {
        let (zoznam, spojene) = std::fs::read_to_string(pamat.join(SUBOR_PAMATE))
            .map(|t| Zoznam::z_pamate(&t))
            .unwrap_or_default();
        MojeStanice { zoznam, spojene, ..MojeStanice::default() }
    }

    /// Čaká sa na odpoveď, ktorý zoznam platí? Počet staníc v ORCHIDEI a vo Večernici.
    pub fn otazka(&self) -> Option<(usize, usize)> {
        self.otazka.as_ref().map(|v| (self.zoznam.stanice.len(), v.stanice.len()))
    }

    /// Odpoveď na [`Self::otazka`]; prejaví sa pri najbližšej kontrole.
    pub fn rozhodni(&mut self, v: Vyber, teraz: i64, najdi: &dyn Fn(&Moja) -> Option<u64>) {
        let Some(ich) = self.otazka.take() else { return };
        let zmenene = teraz.max(ich.zmenene.max(self.zoznam.zmenene) + 1);
        let stanice = match v {
            Vyber::Orchidea => self.zoznam.stanice.clone(),
            Vyber::Vecernica => ich.stanice,
            Vyber::Spolu => {
                let mut s = ich.stanice;
                let cisla: Vec<_> = s.iter().filter_map(najdi).collect();
                let nove = |m: &&Moja| match m.id {
                    Some(i) => !cisla.contains(&i),
                    None => !s.iter().any(|x| x.nazov == m.nazov),
                };
                let nove: Vec<Moja> = self.zoznam.stanice.iter().filter(nove).cloned().collect();
                s.extend(nove);
                s
            }
        };
        self.rozhodnute = Some(Zoznam { zmenene, stanice });
    }

    pub fn zoznam(&self) -> &Zoznam {
        &self.zoznam
    }

    /// Jedna kontrola: zmena človeka v ORCHIDEI, novší zoznam z Večernice, zápis nášho súboru. `najdi` nájde
    /// stanicu služby (trvalé označenie, meno), `popis` opíše stanicu s číslom služby.
    pub fn skontroluj(
        &mut self,
        priecinok: &Path,
        pamat: &Path,
        oblubene: &[u64],
        teraz: i64,
        najdi: &dyn Fn(&Moja) -> Option<u64>,
        popis: &dyn Fn(u64) -> Moja,
    ) -> Option<Zmena> {
        let nove = if let Some(z) = self.rozhodnute.take() {
            self.spojene = true;
            Some(z)
        } else {
            if self.zoznam.cisla() != oblubene {
                // čas novej zmeny je vždy väčší, aj keď hodiny niektorého počítača meškajú
                let kedy = if self.spojene { teraz.max(self.zoznam.zmenene + 1) } else { 0 };
                self.zoznam = self.zoznam.podla(oblubene, popis, kedy);
            }
            self.z_vecernice(priecinok, najdi)
        };
        let prevzate = nove.is_some();
        if let Some(z) = nove {
            let _ = std::fs::create_dir_all(pamat);
            let _ = std::fs::write(pamat.join(ZALOHA), self.zoznam.do_pamate(self.spojene));
            self.zoznam = z;
        }
        let najdene = self.dohladaj(najdi);
        if prevzate || najdene {
            let cisla = self.zoznam.cisla();
            let nenajdene = self.zoznam.stanice.len() - cisla.len();
            self.uloz(priecinok, pamat);
            return Some(Zmena::Prevzate { cisla, nenajdene });
        }
        self.uloz(priecinok, pamat);
        None
    }

    /// Čakajúce stanice, ktoré sa medzitým dajú nájsť (prišiel katalóg alebo nový zoznam); každá stanica raz.
    fn dohladaj(&mut self, najdi: &dyn Fn(&Moja) -> Option<u64>) -> bool {
        let mut mame = self.zoznam.cisla();
        let mut zmena = false;
        for s in self.zoznam.stanice.iter_mut().filter(|s| s.id.is_none()) {
            if let Some(i) = najdi(s).filter(|i| !mame.contains(i)) {
                s.id = Some(i);
                mame.push(i);
                zmena = true;
            }
        }
        zmena
    }

    /// Zoznam z Večernice, ktorý má nahradiť náš.
    fn z_vecernice(&mut self, priecinok: &Path, najdi: &dyn Fn(&Moja) -> Option<u64>) -> Option<Zoznam> {
        let c = priecinok.join(JEJ_SUBOR);
        let m = std::fs::metadata(&c).ok().filter(|m| m.len() <= NAJVIAC_BAJTOV)?;
        let znak = (m.len(), m.modified().ok()?);
        if self.precitane == Some(znak) {
            return None;
        }
        let z = Zoznam::citaj(&std::fs::read_to_string(&c).ok()?);
        self.precitane = Some(znak);
        let z = z.ok()?;
        self.otazka = None;
        let rovnake = || {
            z.stanice.len() == self.zoznam.stanice.len()
                && z.stanice
                    .iter()
                    .zip(&self.zoznam.stanice)
                    .all(|(a, b)| a.nazov == b.nazov || (b.id.is_some() && najdi(a) == b.id))
        };
        if !self.spojene && !self.zoznam.stanice.is_empty() && z != Zoznam::default() && !rovnake() {
            self.otazka = Some(z);
            return None;
        }
        self.spojene = true;
        let prazdny = self.zoznam.stanice.is_empty() && z.zmenene == self.zoznam.zmenene;
        (z.zmenene > self.zoznam.zmenene || (prazdny && !z.stanice.is_empty())).then_some(z)
    }

    fn uloz(&mut self, priecinok: &Path, pamat: &Path) {
        let t = self.zoznam.do_pamate(self.spojene);
        if self.zapisane.as_ref() == Some(&t) {
            return;
        }
        let ok = std::fs::create_dir_all(pamat).is_ok()
            && std::fs::write(pamat.join(SUBOR_PAMATE), &t).is_ok()
            && (!priecinok.is_dir() || {
                let nove = priecinok.join(format!("{NAS_SUBOR}.nove"));
                std::fs::write(&nove, self.zoznam.zapis()).is_ok()
                    && std::fs::rename(&nove, priecinok.join(NAS_SUBOR)).is_ok()
            });
        if ok {
            self.zapisane = Some(t);
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::path::PathBuf;

    fn moja(i: u64) -> Moja {
        Moja { id: Some(i), stanica: format!("x{i}"), id_stanice: None, nazov: format!("Stanica {i}") }
    }
    /// Zoznam IPTV: stanice 1 až 9 podľa mena, 7 aj podľa trvalého označenia.
    fn najdi(s: &Moja) -> Option<u64> {
        if s.id_stanice.as_deref() == Some("sk.javor") {
            return Some(7);
        }
        s.nazov.strip_prefix("Stanica ")?.parse().ok().filter(|i| *i < 10)
    }
    struct Dom {
        d: PathBuf,
        m: MojeStanice,
        ob: Vec<u64>,
    }
    impl Dom {
        fn novy(meno: &str, ob: &[u64]) -> Dom {
            let d = std::env::temp_dir().join(format!("orchidea-moje-stanice-{meno}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(d.join("vst")).unwrap();
            Dom { m: MojeStanice::nacitaj(&d.join("pamat")), d, ob: ob.to_vec() }
        }
        fn krok(&mut self, teraz: i64) -> Option<Zmena> {
            let z =
                self.m.skontroluj(&self.d.join("vst"), &self.d.join("pamat"), &self.ob, teraz, &najdi, &moja);
            if let Some(Zmena::Prevzate { cisla, .. }) = &z {
                self.ob.clone_from(cisla);
            }
            z
        }
        fn vecernica(&self, zmenene: i64, stanice: &[(&str, Option<&str>)]) {
            let z = Zoznam {
                zmenene,
                stanice: stanice
                    .iter()
                    .map(|(n, i)| Moja {
                        id: None,
                        stanica: format!("v-{n}"),
                        id_stanice: i.map(Into::into),
                        nazov: (*n).into(),
                    })
                    .collect(),
            };
            std::fs::write(self.d.join("vst").join(JEJ_SUBOR), z.zapis()).unwrap();
        }
        fn nas(&self) -> Zoznam {
            Zoznam::citaj(&std::fs::read_to_string(self.d.join("vst").join(NAS_SUBOR)).unwrap()).unwrap()
        }
    }
    impl Drop for Dom {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.d);
        }
    }

    #[test]
    fn dohodnuty_tvar() {
        let t = r#"{"format":"moje-stanice","verzia":1,"zmenene":5,"stanice":[{"stanica":"a","idStanice":"sk.javor","nazovStanice":"Javor"},{"stanica":"b","nazovStanice":"Dolina"}]}"#;
        assert_eq!(Zoznam::citaj(t).unwrap().zapis(), t);
        assert!(Zoznam::citaj(&t.replace(r#""verzia":1"#, r#""verzia":2"#)).is_err());
        // poškodený súbor nie je prázdny zoznam
        for (a, b) in [
            (r#""zmenene":5,"#, ""),
            (r#""zmenene":5"#, r#""zmenene":-5"#),
            (r#""zmenene":5"#, r#""zmenene":"5""#),
            ("\"stanice\"", "\"ine\""),
            ("nazovStanice", "ine"),
        ] {
            assert!(Zoznam::citaj(&t.replace(a, b)).is_err(), "{b}");
        }
        assert!(Zoznam::citaj(&t.replacen("nazovStanice", "ine", 1)).is_ok_and(|z| z.stanice.len() == 1));
        let prazdny = r#"{"format":"moje-stanice","verzia":1,"zmenene":5,"stanice":[]}"#;
        assert_eq!(Zoznam::citaj(prazdny).unwrap(), Zoznam { zmenene: 5, stanice: vec![] });
    }

    #[test]
    fn pri_prvom_spojeni_rozhodne_clovek() {
        for (vyber, cisla) in
            [(Vyber::Orchidea, vec![3, 1]), (Vyber::Vecernica, vec![2, 1]), (Vyber::Spolu, vec![2, 1, 3])]
        {
            let mut d = Dom::novy(&format!("otazka-{vyber:?}"), &[3]);
            assert_eq!(d.krok(100), None);
            d.ob = vec![3, 1];
            assert_eq!(d.krok(110), None);
            assert_eq!(d.nas().zmenene, 0, "zostavené pred spojením");
            d.vecernica(500, &[("Stanica 2", None), ("Neznáma", None), ("Stanica 1", None)]);
            assert_eq!(d.krok(120), None);
            // kým človek neodpovie, nič sa neprepíše, ani po novom spustení
            d.m = MojeStanice::nacitaj(&d.d.join("pamat"));
            assert_eq!(d.krok(130), None);
            assert_eq!((d.m.otazka(), d.ob.clone()), (Some((2, 3)), vec![3, 1]));
            d.m.rozhodni(vyber, 140, &najdi);
            assert_eq!(d.m.otazka(), None);
            assert!(matches!(d.krok(140), Some(Zmena::Prevzate { .. })));
            assert_eq!((d.ob.clone(), d.nas().zmenene), (cisla, 501), "{vyber:?}: novšie než obe");
            assert_eq!(d.krok(150), None);
            // ďalej už platí posledná zmena, bez otázky
            d.vecernica(600, &[("Stanica 5", None)]);
            assert!(d.krok(610).is_some());
            assert_eq!((d.ob.clone(), d.m.otazka()), (vec![5], None));
        }
    }

    #[test]
    fn rovnake_zoznamy_sa_spoja_bez_otazky() {
        let mut d = Dom::novy("rovnake", &[7, 1]);
        d.krok(100);
        d.vecernica(50, &[("Javor", Some("sk.javor")), ("Stanica 1", None)]);
        d.krok(110);
        assert_eq!((d.m.otazka(), d.ob.clone(), d.nas().zmenene), (None, vec![7, 1], 50));
        // zámerne vyprázdnený zoznam sa nenaplní starším
        d.ob = Vec::new();
        d.krok(20);
        assert_eq!((d.nas().zmenene, d.nas().stanice.len()), (51, 0), "aj keď hodiny idú pozadu");
        d.vecernica(50, &[("Stanica 1", None)]);
        assert_eq!(d.krok(130), None);
        // druhý záznam tej istej stanice čaká
        d.vecernica(200, &[("Stanica 1", None), ("Stanica 01", None)]);
        assert_eq!(d.krok(210), Some(Zmena::Prevzate { cisla: vec![1], nenajdene: 1 }));
        assert_eq!(d.nas().stanice.len(), 2);
    }

    #[test]
    fn prevezme_z_vecernice_poradie_a_neznamu_nezahodi() {
        let mut d = Dom::novy("prevzatie", &[]);
        d.vecernica(40, &[("Stanica 3", None)]);
        assert!(d.krok(100).is_some());
        d.vecernica(
            50,
            &[("Stanica 2", None), ("Neznáma", None), ("Javor", Some("sk.javor")), ("Stanica 1", None)],
        );
        assert_eq!(d.krok(110), Some(Zmena::Prevzate { cisla: vec![2, 7, 1], nenajdene: 1 }));
        assert_eq!(d.krok(120), None, "prevzatie nie je nová zmena");
        let n = d.nas();
        assert_eq!(n.zmenene, 50);
        let mena: Vec<&str> = n.stanice.iter().map(|s| s.nazov.as_str()).collect();
        assert_eq!(mena, ["Stanica 2", "Neznáma", "Javor", "Stanica 1"]);
        assert!(std::fs::read_to_string(d.d.join("pamat").join(ZALOHA)).unwrap().contains("Stanica 3"));
        // po novom spustení sa nič nemení
        d.m = MojeStanice::nacitaj(&d.d.join("pamat"));
        assert_eq!(d.krok(130), None);
        assert_eq!(d.nas(), n);
    }

    #[test]
    fn plati_posledna_zmena_cloveka() {
        let mut d = Dom::novy("posledna", &[]);
        d.vecernica(50, &[("Stanica 1", None), ("Neznáma", None), ("Stanica 2", None)]);
        assert!(d.krok(100).is_some());
        // človek v ORCHIDEI pridal stanicu a presunul druhú dopredu
        d.ob = vec![2, 1, 4];
        assert_eq!(d.krok(200), None);
        let mena: Vec<String> = d.nas().stanice.into_iter().map(|s| s.nazov).collect();
        assert_eq!((d.nas().zmenene, mena.join(",")), (200, "Stanica 2,Stanica 1,Neznáma,Stanica 4".into()));
        // starší súbor Večernice sa nevráti, novší áno; aj prázdny
        d.vecernica(150, &[("Stanica 9", None)]);
        assert_eq!(d.krok(210), None);
        assert_eq!(d.ob, [2, 1, 4]);
        d.vecernica(300, &[]);
        assert_eq!(d.krok(310), Some(Zmena::Prevzate { cisla: vec![], nenajdene: 0 }));
    }

    #[test]
    fn cakajuca_sa_dohlada_neskor() {
        let mut d = Dom::novy("neskor", &[]);
        d.vecernica(50, &[("Stanica 12", None), ("Stanica 3", None)]);
        assert_eq!(d.krok(100), Some(Zmena::Prevzate { cisla: vec![3], nenajdene: 1 }));
        let (vst, pamat) = (d.d.join("vst"), d.d.join("pamat"));
        let vie = |s: &Moja| s.nazov.strip_prefix("Stanica ")?.parse().ok();
        let z = d.m.skontroluj(&vst, &pamat, &[3], 120, &vie, &moja);
        assert_eq!(z, Some(Zmena::Prevzate { cisla: vec![12, 3], nenajdene: 0 }));
        assert_eq!(d.nas().zmenene, 50);
    }
}

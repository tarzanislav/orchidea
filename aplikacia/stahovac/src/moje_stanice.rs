//! **Moje TV stanice spoločné s Večernicou** (vlastník 28. 12. 2026: keď si ich zostaví vo Večernici, majú sa
//! premietnuť aj v ORCHIDEI). V priečinku výberov ([`crate::na_stiahnutie`]) má každý program jeden vlastný súbor:
//! ORCHIDEA píše [`NAS_SUBOR`], Večernica [`JEJ_SUBOR`]; cudzí súbor sa len číta.
//!
//! `{"format": "moje-stanice", "verzia": 1, "zmenene": …, "stanice": [{"stanica", "idStanice", "nazovStanice"}]}` –
//! poradie v poli je poradie staníc, `zmenene` je čas poslednej zmeny, ktorú urobil **človek** (0 = nikdy).
//!
//! - platí zoznam s väčším `zmenene`; preberá sa celý aj s časom, preto sa programy neprepisujú dookola,
//! - prázdny zoznam prevezme neprázdny len pri rovnakom `zmenene` (zámerne vyprázdnený sa nenaplní starším),
//! - zoznamy zostavené pred prvým spojením sa spoja samy (vlastník 28. 12.: nič sa nepýtať): stanice z Večernice
//!   v jej poradí, za nimi tie, ktoré boli len v ORCHIDEI; oba programy tak dôjdu k rovnakému výsledku,
//! - s iným počítačom cez web sa prvý raz spoja vždy ([`Zoznam::pripoj`]), aj keď už čas zmeny majú,
//! - pole `stanica` platí len v programe, ktorý súbor zapísal – hľadá sa podľa `idStanice`, potom podľa názvu,
//! - poškodený súbor nie je prázdny zoznam, preskočí sa,
//! - stanica, ktorú zoznam IPTV nepozná, sa nezahodí – čaká na svojom mieste a v našom súbore sa vráti bez zmeny,
//! - pred prevzatím sa doterajší zoznam odloží do pamäte aplikácie ([`ZALOHA`]).
//!
//! V súbore nikdy nie sú adresy, účty ani mená poskytovateľov.

use crate::pamat::{riadok_textom, riadok_z_textu, vymen};
use orchidea_media::json::Json;
use orchidea_tvprogram::json::{ChybaSuboru, cislo, otvor, text};
use std::collections::HashSet;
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

    fn do_pamate(&self, spojene: Spojene) -> String {
        let mut t = format!(
            "# ORCHIDEA: moje TV stanice spoločné s Večernicou\nzmenene\t{}\nspojene\t{}\n",
            self.zmenene, spojene as u8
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

    fn z_pamate(t: &str) -> (Zoznam, Spojene) {
        let mut z = Zoznam::default();
        let mut spojene = Spojene::Nie;
        for r in t.lines() {
            let p = riadok_z_textu(r);
            match (p.first().map(String::as_str), p.get(1)) {
                (Some("zmenene"), Some(x)) => z.zmenene = x.parse().unwrap_or(0),
                (Some("spojene"), Some(x)) => {
                    spojene = match x.as_str() {
                        "1" => Spojene::Priecinok,
                        "2" => Spojene::Web,
                        _ => Spojene::Nie,
                    }
                }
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

impl Zoznam {
    /// Zoznam pre iný počítač: len stanice s trvalým označením, každá raz, s názvom z verejného katalógu. Názvy ani
    /// čísla od poskytovateľa v ňom nie sú.
    pub fn pre_web(&self, verejny_nazov: &dyn Fn(&str) -> Option<String>) -> Zoznam {
        let mut mame = HashSet::new();
        let stanice = self.stanice.iter().filter_map(|s| {
            let trvale = s.id_stanice.as_deref()?;
            let nazov = verejny_nazov(trvale)?;
            mame.insert(trvale).then(|| Moja {
                id: None,
                stanica: trvale.into(),
                id_stanice: Some(trvale.into()),
                nazov,
            })
        });
        Zoznam { zmenene: self.zmenene, stanice: stanice.collect() }
    }

    /// Záznam pre web; `zariadenie` je tento program na tomto počítači.
    pub fn zapis_pre_web(&self, zariadenie: &str) -> String {
        let t = self.zapis();
        let hlava = format!(r#"{{"program":"orchidea","zariadenie":"{zariadenie}","#);
        t.strip_prefix('{').map_or_else(String::new, |t| hlava + t)
    }

    /// Prvé spojenie cez web (pravidlo Večernice 29. 12. 2026): zoznamy sa spoja **bez ohľadu na čas**, najprv stanice
    /// z webu, za nimi naše navyše. Inak by päť staníc vybraných včera na notebooku nahradilo štyridsať doma a prázdny
    /// zoznam na webe by zmazal plný. Výsledok má čas, s ktorým platí aj na webe, aj v priečinku s Večernicou.
    pub fn pripoj(&self, web: &Zoznam) -> Zoznam {
        let (nase, mut spolu) = (self.trvale(), web.trvale());
        let na_webe = spolu.len();
        for t in &nase {
            if !spolu.contains(t) {
                spolu.push(t.clone());
            }
        }
        let navyse = i64::from(spolu.len() > na_webe);
        let zmenene = 1.max(web.zmenene + navyse).max(self.zmenene + i64::from(spolu != nase));
        let ktora = |t: &String| {
            web.stanice.iter().chain(&self.stanice).find(|s| s.id_stanice.as_ref() == Some(t)).cloned()
        };
        let spolu = Zoznam { zmenene, stanice: spolu.iter().filter_map(ktora).collect() };
        Zoznam { zmenene: -1, ..self.clone() }.z_webu(&spolu).unwrap_or(spolu)
    }

    /// Zosúladenie po spojení: platí väčšie `zmenene`, pri rovnakom rozhodne menšie označenie zariadenia, aby oba
    /// počítače došli k rovnakému výsledku.
    pub fn zosulad_s_webom(&self, web: &Zoznam, web_je_mensi: bool) -> Option<Zoznam> {
        if web.zmenene == self.zmenene && web_je_mensi && self.trvale() != web.trvale() {
            return Zoznam { zmenene: self.zmenene - 1, ..self.clone() }.z_webu(web);
        }
        self.z_webu(web)
    }

    /// Trvalé označenia staníc v poradí zoznamu, každé raz.
    fn trvale(&self) -> Vec<String> {
        let mut mame = HashSet::new();
        let v = self.stanice.iter().filter_map(|s| s.id_stanice.clone());
        v.filter(|t| mame.insert(t.clone())).collect()
    }

    /// Zoznam z iného počítača doplnený o naše stanice, ktoré sa cez web poslať nedajú: bez trvalého označenia a druhá
    /// verzia stanice (HD a SD), ktorá v ňom je. Ostanú za stanicou, za ktorou boli; keď tá zmizla, za najbližšou
    /// predošlou, inak na začiatku. `None` = nie je novší než náš.
    pub fn z_webu(&self, web: &Zoznam) -> Option<Zoznam> {
        if web.zmenene <= self.zmenene {
            return None;
        }
        let nasa = |t: &str| self.stanice.iter().find(|s| s.id_stanice.as_deref() == Some(t));
        let mut mame = HashSet::new();
        let mut stanice: Vec<Moja> = web
            .stanice
            .iter()
            .filter(|s| s.id_stanice.as_ref().is_some_and(|t| mame.insert(t.as_str())))
            .map(|s| s.id_stanice.as_deref().and_then(nasa).unwrap_or(s).clone())
            .collect();
        let mut za = 0;
        let mut prve = HashSet::new();
        for s in &self.stanice {
            let trvale = s.id_stanice.as_deref();
            if let Some(t) = trvale
                && prve.insert(t)
            {
                if let Some(i) = stanice.iter().position(|x| x.id_stanice.as_deref() == Some(t)) {
                    za = i + 1;
                }
            } else if trvale.is_none_or(|t| mame.contains(t)) {
                stanice.insert(za, s.clone());
                za += 1;
            }
        }
        Some(Zoznam { zmenene: web.zmenene, stanice })
    }
}

/// Spojil sa už zoznam s iným programom? Dovtedy je každý zostavený zvlášť a `zmenene` ostáva 0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Spojene {
    #[default]
    Nie,
    /// s Večernicou v spoločnom priečinku
    Priecinok,
    /// aj s iným počítačom cez web: spoločný zoznam už mal aspoň jednu stanicu
    Web,
}

/// Spoločný zoznam: náš stav, čo je zapísané a čo sa už z Večernice prečítalo.
#[derive(Debug, Default)]
pub struct MojeStanice {
    zoznam: Zoznam,
    spojene: Spojene,
    zapisane: Option<String>,
    precitane: Option<(u64, std::time::SystemTime)>,
    /// zoznam z iného počítača, ktorý čaká na prevzatie, a či má menšie označenie zariadenia než my
    web: Option<(Zoznam, bool)>,
    /// čo je teraz na webe od iných: čas zmeny a trvalé označenia
    cudzie: Vec<(i64, Vec<String>)>,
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

    pub fn zoznam(&self) -> &Zoznam {
        &self.zoznam
    }

    /// Smie sa na web poslať prázdny zoznam? Len keď v spoločnom už nejaká stanica bola, inak by to tam vyzeralo, že
    /// sme všetky zrušili.
    pub fn aj_prazdny(&self) -> bool {
        self.spojene == Spojene::Web
    }

    /// Zoznam z iného počítača; zosúladí sa pri najbližšej kontrole.
    pub fn nastav_web(&mut self, web: Zoznam, je_mensi: bool) {
        self.web = Some((web, je_mensi));
    }

    /// Zoznamy, ktoré na webe majú iné zariadenia.
    pub fn nastav_cudzie(&mut self, z: &[Zoznam]) {
        self.cudzie = z.iter().map(|z| (z.zmenene, z.trvale())).collect();
    }

    /// Večernica na tomto počítači už svoj zoznam poslala.
    pub fn s_vecernicou(&self) -> bool {
        self.spojene > Spojene::Nie
    }

    /// Náš zoznam je na webe už od iného zariadenia. Znova sa neposiela: náš katalóg nemusí poznať všetky jeho stanice
    /// a skrátený zoznam s tým istým časom by ich ostatným počítačom zmazal.
    pub fn je_cudzi(&self) -> bool {
        let trvale = self.zoznam.trvale();
        self.cudzie.iter().any(|(kedy, t)| *kedy == self.zoznam.zmenene && *t == trvale)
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
        if self.zoznam.cisla() != oblubene {
            // čas novej zmeny je vždy väčší, aj keď hodiny niektorého počítača meškajú
            let kedy = if self.spojene > Spojene::Nie { teraz.max(self.zoznam.zmenene + 1) } else { 0 };
            self.zoznam = self.zoznam.podla(oblubene, popis, kedy);
        }
        let z_webu = |m: &mut Self| {
            let (web, mensi) = m.web.take()?;
            if m.spojene == Spojene::Web {
                return m.zoznam.zosulad_s_webom(&web, mensi);
            }
            let z = m.zoznam.pripoj(&web);
            if z.trvale().is_empty() {
                // nie je čo spojiť; náš zoznam ani jeho čas sa nemenia
                return None;
            }
            m.spojene = Spojene::Web;
            Some(z).filter(|z| *z != m.zoznam)
        };
        let nove = self.z_vecernice(priecinok, najdi).or_else(|| z_webu(self));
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
        let predtym = self.spojene;
        self.spojene = predtym.max(Spojene::Priecinok);
        if predtym == Spojene::Nie && !z.stanice.is_empty() && !self.zoznam.stanice.is_empty() {
            return self.spoj(z, najdi);
        }
        let prazdny = self.zoznam.stanice.is_empty() && z.zmenene == self.zoznam.zmenene;
        (z.zmenene > self.zoznam.zmenene || (prazdny && !z.stanice.is_empty())).then_some(z)
    }

    /// Prvé spojenie dvoch zoznamov: stanice z Večernice a za nimi tie, ktoré boli len tu. Rovnaké → platí väčší čas.
    fn spoj(&self, mut z: Zoznam, najdi: &dyn Fn(&Moja) -> Option<u64>) -> Option<Zoznam> {
        let cisla: Vec<u64> = z.stanice.iter().filter_map(najdi).collect();
        let nove: Vec<Moja> = self
            .zoznam
            .stanice
            .iter()
            .filter(|m| match m.id {
                Some(i) => !cisla.contains(&i),
                None => !z.stanice.iter().any(|x| x.nazov == m.nazov),
            })
            .cloned()
            .collect();
        if nove.is_empty() {
            z.zmenene = z.zmenene.max(self.zoznam.zmenene);
        } else {
            z.zmenene = z.zmenene.max(self.zoznam.zmenene) + 1;
            z.stanice.extend(nove);
        }
        Some(z)
    }

    fn uloz(&mut self, priecinok: &Path, pamat: &Path) {
        let t = self.zoznam.do_pamate(self.spojene);
        if self.zapisane.as_ref() == Some(&t) {
            return;
        }
        let ok = std::fs::create_dir_all(pamat).is_ok()
            && std::fs::write(pamat.join(SUBOR_PAMATE), &t).is_ok()
            && (!priecinok.is_dir() || vymen(&priecinok.join(NAS_SUBOR), &self.zoznam.zapis()).is_ok());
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
    /// `javor`, `javor+2` (druhá verzia), `=miestna` (bez trvalého označenia).
    fn zoznam(zmenene: i64, t: &str) -> Zoznam {
        let stanice = t.split_whitespace().map(|s| Moja {
            id: None,
            stanica: format!("p{s}"),
            id_stanice: (!s.starts_with('=')).then(|| s.trim_end_matches("+2").to_string()),
            nazov: s.into(),
        });
        Zoznam { zmenene, stanice: stanice.collect() }
    }
    fn mena(z: &Zoznam) -> String {
        z.stanice.iter().map(|s| s.nazov.as_str()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn stanice_cez_web() {
        let nas = zoznam(5, "=dom javor javor+2 =klub breza dolina dolina+2 =obec");
        let web = nas.pre_web(&|t| (t != "breza").then(|| format!("{t} TV")));
        assert_eq!(mena(&web), "javor TV dolina TV", "stanica mimo verejného katalógu sa neposiela");
        assert!(web.stanice.iter().all(|s| s.id_stanice.as_ref() == Some(&s.stanica)));
        assert!(!web.zapis().contains("pjavor"), "kľúče od poskytovateľa nie");
        assert_eq!(nas.z_webu(&zoznam(5, "dolina")), None, "rovnaký čas nič nemení");
        // iné poradie: miestne stanice idú so svojou
        let z = nas.z_webu(&zoznam(6, "dolina lipka javor")).unwrap();
        assert_eq!(mena(&z), "=dom dolina dolina+2 =obec lipka javor javor+2 =klub");
        assert_eq!((z.zmenene, z.stanice[1].stanica.as_str()), (6, "pdolina"));
        // zrušená stanica odíde aj s druhou verziou, miestne za ňou ostanú za predošlou
        assert_eq!(mena(&nas.z_webu(&zoznam(7, "javor")).unwrap()), "=dom javor javor+2 =klub =obec");
        assert_eq!(mena(&nas.z_webu(&zoznam(7, "")).unwrap()), "=dom =klub =obec");
        // tam a späť sa nič nestratí
        let spat = Zoznam { zmenene: 8, ..nas.pre_web(&|t| Some(t.into())) };
        assert_eq!(mena(&nas.z_webu(&spat).unwrap()), mena(&nas));
    }

    /// Počítač v skúškach webu: zoznam, či už bol spojený, a čo od neho leží na webe.
    #[derive(Clone)]
    struct Pc {
        z: Zoznam,
        spojene: bool,
        cital: bool,
        na_webe: Option<Zoznam>,
    }
    impl Pc {
        fn novy(z: Zoznam) -> Pc {
            Pc { z, spojene: false, cital: false, na_webe: None }
        }
        /// „?“ je stanica mimo verejného katalógu, tá sa poslať nedá.
        fn web(&self) -> Zoznam {
            self.z.pre_web(&|t| (!t.starts_with('?')).then(|| t.into()))
        }
        fn zapis(&mut self) {
            // klient pred prvým zápisom vždy číta; prázdny zoznam podľa [`MojeStanice::aj_prazdny`]
            let w = self.web();
            if self.cital && (!w.stanice.is_empty() || self.spojene) {
                self.na_webe = Some(w);
            }
        }
        fn zmen(&mut self, cas: &mut i64, meno: &str) {
            *cas += 10;
            match self.z.stanice.iter().position(|s| s.nazov == meno) {
                Some(i) => drop(self.z.stanice.remove(i)),
                None => self.z.stanice.extend(zoznam(0, meno).stanice),
            }
            // čas 0 má zoznam, ktorý sa ešte s ničím nespojil, ani s Večernicou v priečinku
            if self.spojene || self.z.zmenene > 0 {
                self.z.zmenene = (*cas).max(self.z.zmenene + 1);
            }
        }
    }
    /// Najnovší zoznam ostatných, pri rovnakom čase od menšieho označenia.
    fn citaj(p: &mut [Pc], i: usize) {
        p[i].cital = true;
        let mut w: Option<(Zoznam, usize)> = None;
        for (k, x) in p.iter().enumerate().filter(|(k, _)| *k != i) {
            if let Some(z) = x.na_webe.clone().filter(|z| w.as_ref().is_none_or(|w| z.zmenene > w.0.zmenene))
            {
                w = Some((z, k));
            }
        }
        let Some((w, k)) = w else { return };
        if p[i].spojene {
            if let Some(z) = p[i].z.zosulad_s_webom(&w, k < i) {
                p[i].z = z;
            }
            return;
        }
        let z = p[i].z.pripoj(&w);
        if !z.trvale().is_empty() {
            (p[i].z, p[i].spojene) = (z, true);
        }
    }
    fn ustal(p: &mut [Pc]) {
        for _ in 0..5 {
            for i in 0..p.len() {
                citaj(p, i);
                p[i].zapis();
            }
        }
    }

    #[test]
    fn pripojenie_nezmaze_zoznam() {
        // doma je dlhý zoznam, na notebooku včera vybraté dve; oba už mali čas zmeny
        let mut p =
            [Pc::novy(zoznam(500, "javor =dom dolina breza")), Pc::novy(zoznam(900, "lipka dolina =klub"))];
        ustal(&mut p);
        assert_eq!(mena(&p[0].web()), "javor dolina breza lipka");
        assert_eq!(p[0].web(), p[1].web());
        assert_eq!(mena(&p[0].z), "javor =dom dolina breza lipka");
        assert_eq!(mena(&p[1].z), "javor dolina =klub breza lipka");
        let pred: Vec<_> = p.iter().map(|p| p.z.clone()).collect();
        ustal(&mut p);
        assert_eq!(p.iter().map(|p| p.z.clone()).collect::<Vec<_>>(), pred, "ustálené");
        // potom platí novšia zmena, aj vyprázdnenie
        p[1].zmen(&mut 5000, "breza");
        ustal(&mut p);
        assert_eq!(mena(&p[0].web()), "javor dolina lipka");
        p[0].z = zoznam(9000, "=dom");
        ustal(&mut p);
        assert_eq!((mena(&p[1].web()), mena(&p[1].z)), (String::new(), "=klub".into()));
        // na webe je prázdny zoznam s časom a pripojí sa počítač so stanicami: neprídu o ne ani on, ani ostatní
        let mut p = vec![p[0].clone(), p[1].clone(), Pc::novy(zoznam(0, "javor breza"))];
        ustal(&mut p);
        assert!(p.iter().all(|p| mena(&p.web()) == "javor breza"));
        // rovnaký čas, iný obsah: rozhodne označenie zariadenia
        assert_eq!(mena(&zoznam(9, "dolina").zosulad_s_webom(&zoznam(9, "javor"), true).unwrap()), "javor");
        assert_eq!(zoznam(9, "javor").zosulad_s_webom(&zoznam(9, "dolina"), false), None);
    }

    /// Náhodné poradie zmien, zápisov a čítaní na dvoch a troch počítačoch (nálezy Večernice 29. 12. 2026): vždy sa
    /// zhodnú, pri pripojení sa nestratí nijaká stanica a stanica zrušená po spojení sa nevráti.
    #[test]
    fn nahodne_zmeny_na_pocitacoch() {
        let mut x = 0x9e37_79b9_7f4a_7c15_u64;
        let mut nahoda = |n: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 20) % n
        };
        const MENA: [&str; 7] = ["javor", "dolina", "breza", "lipka", "orech", "?mimo", "=dom"];
        for beh in 0..30_000 {
            let mut cas = 100;
            let kolko = 2 + nahoda(2) as usize;
            let mut p: Vec<Pc> = (0..kolko)
                .map(|_| {
                    let mut v: Vec<&str> = MENA.iter().filter(|_| nahoda(2) == 0).copied().collect();
                    let o = nahoda(v.len().max(1) as u64) as usize;
                    v.rotate_left(o);
                    // polovica programov už mala spoločný zoznam s Večernicou v priečinku, teda aj čas
                    Pc::novy(zoznam(if nahoda(2) == 0 { 0 } else { 1 + nahoda(300) as i64 }, &v.join(" ")))
                })
                .collect();
            let pred: Vec<String> = p.iter().map(|p| mena(&p.web())).collect();
            // počítače sa pripájajú po jednom, dva prvé aj naraz
            let naraz = nahoda(2) == 0;
            if naraz {
                citaj(&mut p, 0);
                citaj(&mut p, 1);
                p[0].zapis();
                p[1].zapis();
            }
            for n in 1..=kolko {
                ustal(&mut p[..n]);
            }
            let spolu = mena(&p[0].web());
            assert!(p.iter().all(|p| mena(&p.web()) == spolu), "beh {beh}");
            let chyba = pred.iter().flat_map(|t| t.split(' ')).find(|s| !spolu.contains(s));
            assert_eq!(chyba, None, "beh {beh}: pri pripojení sa stanica stratila ({pred:?} → {spolu})");
            for _ in 0..nahoda(12) {
                let i = nahoda(kolko as u64) as usize;
                match nahoda(4) {
                    0 => p[i].zapis(),
                    1 => citaj(&mut p, i),
                    _ => p[i].zmen(&mut cas, MENA[nahoda(7) as usize]),
                }
            }
            ustal(&mut p);
            let spolu = mena(&p[0].web());
            assert!(p.iter().all(|p| mena(&p.web()) == spolu), "beh {beh}");
            // človek na jednom počítači stanicu zruší
            if let Some(meno) = spolu.split(' ').next().filter(|m| !m.is_empty()) {
                let i = nahoda(kolko as u64) as usize;
                p[i].zmen(&mut cas, meno);
                ustal(&mut p);
                assert!(p.iter().all(|p| !mena(&p.web()).contains(meno)), "beh {beh}: {meno} sa vrátila");
            }
        }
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
    fn prve_spojenie_spoji_oba_zoznamy_samo() {
        let mut d = Dom::novy("spojenie", &[3]);
        assert_eq!(d.krok(100), None);
        d.ob = vec![3, 1];
        assert_eq!(d.krok(110), None);
        assert_eq!(d.nas().zmenene, 0, "zostavené pred spojením");
        d.vecernica(500, &[("Stanica 2", None), ("Neznáma", None), ("Stanica 1", None)]);
        assert_eq!(d.krok(120), Some(Zmena::Prevzate { cisla: vec![2, 1, 3], nenajdene: 1 }));
        assert_eq!((d.nas().zmenene, d.nas().stanice.len()), (501, 4), "novšie než oba");
        assert_eq!(d.krok(130), None);
        // ďalej už platí posledná zmena, aj po novom spustení
        d.m = MojeStanice::nacitaj(&d.d.join("pamat"));
        d.vecernica(600, &[("Stanica 5", None)]);
        assert!(d.krok(610).is_some());
        assert_eq!(d.ob, [5]);
    }

    #[test]
    fn rovnake_zoznamy_a_vyprazdneny() {
        let mut d = Dom::novy("rovnake", &[7, 1]);
        d.krok(100);
        d.vecernica(50, &[("Javor", Some("sk.javor")), ("Stanica 1", None)]);
        d.krok(110);
        assert_eq!((d.ob.clone(), d.nas().zmenene), (vec![7, 1], 50));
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

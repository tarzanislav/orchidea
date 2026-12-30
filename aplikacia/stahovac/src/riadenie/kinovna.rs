//! **Karta Kinovne pre nové rozhranie:** prehľad, knižnica s hľadaním a filtrami, podrobnosti, zoznamy diváka, plagáty
//! a prehrávanie. Tvar odpovedí je v `pc/rozhranie/src/program/most.ts`.
//!
//! - Knižnica je celá v pamäti ([`crate::kinovna::vyber`]); prezeranie, hľadanie ani filtre na server nesiahajú.
//! - Čo má len server, sa pýta, až keď to človek otvorí. Príkaz naň nečaká: vráti, čo program vie, a `nacitava`; po
//!   načítaní príde udalosť. Po chybe sa server znova pýta, až keď príkaz nesie `znova`.
//! - Odpovede majú tvar filmov z IPTV ([`super::filmy`]), aby stačili tie isté stránky; príkazy (`kn_*`), kľúče
//!   ([`Kluc`]) a zoznamy sú však vlastné. Adresy servera, prúdov a obrázkov sa nikdy nevracajú.

mod tvar;

use super::Riadenie;
use super::most::{adresa_obrazka, obj, volitelny};
use crate::kinovna::film::{self, Popis, Zadanie};
use crate::kinovna::karta::{CERSTVE_S, Co, Karta, Znacka, podnazov};
use crate::kinovna::vyber::{Kniznica, Miesto, Moje, Vyber};
use crate::kinovna::{Kluc, Tvar, UpravaZoznamu, ZiadostObrazka};
use crate::prehravanie::{Dielo, KedyTitulky};
use lyra_s3::{DruhPolozky, DruhZoznamuServera, SuhrnPolozky};
use orchidea_media::json::Json;

/// Najviac položiek v jednej odpovedi a v riadku prehľadu.
const NAJVIAC_NARAZ: usize = 60;
const V_RIADKU: usize = 20;
const PODOBNYCH: usize = 12;
const NAHODNYCH: usize = 20;

type Vysledok = Result<Json, String>;

/// Čo si riadenie o karte pamätá.
#[derive(Debug, Default)]
pub(super) struct KartaKinovny {
    kniznica: Kniznica,
    /// hotový výber pre zoznam titulov s týmto číslom; ďalšie strany z neho len berú
    vyber: Option<(u64, Vyber, Vec<Miesto>)>,
    otvorena: bool,
    /// pozadie podrobností, ktoré ešte nie je na disku
    pozadie: Option<ZiadostObrazka>,
    titul: Option<OtvorenyTitul>,
}

/// Titul, ktorého podrobnosti sú na obrazovke. Stránka sa naň pýta po každej zmene, otvorenie je však len jedno.
#[derive(Debug)]
struct OtvorenyTitul {
    id: String,
    od: i64,
    naposledy: i64,
}

impl KartaKinovny {
    /// Ako stará smie byť odpoveď o tomto titule: keď ho človek otvoril, najviac [`CERSTVE_S`], čo prišlo odvtedy, platí.
    fn otvoreny(&mut self, id: &str, teraz: i64) -> i64 {
        let t = self.titul.take().filter(|t| t.id == id && (0..CERSTVE_S).contains(&(teraz - t.naposledy)));
        let od = t.map_or(teraz, |t| t.od);
        self.titul = Some(OtvorenyTitul { id: id.into(), od, naposledy: teraz });
        teraz - od + CERSTVE_S
    }
}

fn texty(j: &Json, k: &str) -> Vec<String> {
    j.kluc(k).map(Json::prvky).unwrap_or_default().into_iter().filter_map(Json::neprazdny_text).collect()
}

fn citaj_druh(j: &Json) -> Result<Option<usize>, String> {
    match j.kluc("druh").and_then(Json::text).unwrap_or_default().as_str() {
        "" => Ok(None),
        "film" => Ok(Some(0)),
        "serial" => Ok(Some(1)),
        _ => Err("neznámy druh".into()),
    }
}

fn citaj_vyber(j: &Json) -> Result<Vyber, String> {
    let text = |k: &str| j.kluc(k).and_then(Json::text).unwrap_or_default();
    let cislo = |k: &str| j.kluc(k).and_then(Json::cele);
    let rok = |k: &str| cislo(k).and_then(|r| u32::try_from(r).ok());
    if ["zvuk", "titulky"].iter().any(|k| !texty(j, k).is_empty()) {
        return Err("Podľa jazyka zvuku a titulkov sa Kinovna vyberať nedá, v zozname ich neuvádza.".into());
    }
    let mut zanre = texty(j, "zanre");
    zanre.extend(Some(text("kategoria")).filter(|k| !k.is_empty()));
    Ok(Vyber {
        druh: citaj_druh(j)?,
        moje: match text("moje").as_str() {
            "" => Moje::Vsetko,
            "oblubene" => Moje::Oblubene,
            "chcem" => Moje::Chcem,
            "rozpozerane" => Moje::Rozpozerane,
            "pozrete" => Moje::Pozrete,
            _ => return Err("neznámy výber".into()),
        },
        hladat: text("hladat").trim().to_string(),
        radenie: text("radenie"),
        semienko: cislo("semienko").unwrap_or(0),
        zanre,
        kvalita: texty(j, "kvalita"),
        krajiny: texty(j, "krajiny"),
        jazyky: texty(j, "jazyky"),
        od_roku: rok("od_roku"),
        do_roku: rok("do_roku"),
        nevidene: j.kluc("nevidene").and_then(Json::logicka).unwrap_or(false),
    })
}

/// Séria, ktorú má zmysel ukázať prvú, a diel, ktorým sa pokračuje.
fn kde_pokracovat(k: &Karta, serial: &str) -> (Option<String>, Option<String>) {
    let serie = k.deti.get(serial).and_then(|d| d.hodnota.as_deref()).unwrap_or_default();
    let polozka = |id: &String| k.polozky.get(id);
    let zo_serialu = |id: &String| polozka(id).is_some_and(|p| p.serial_id.as_deref() == Some(serial));
    let diely = |seria: &String| k.deti.get(seria).and_then(|d| d.hodnota.clone()).unwrap_or_default();
    let nepozrety = |id: &String| k.udaje(id).is_none_or(|u| !u.pozrete);
    let dostupny = |id: &String| polozka(id).is_some_and(|p| p.dostupne);
    // čo je rozpozerané alebo na rade podľa servera, inak rozpozeraný diel, ktorý program pozná
    let z_prehladu = k.pokracovat().into_iter().chain(k.dalsie()).find(zo_serialu);
    let rozpozerany = |id: &String| k.udaje(id).is_some_and(|u| !u.pozrete && u.priebeh.unwrap_or(0.0) > 0.0);
    let diel = z_prehladu.or_else(|| serie.iter().flat_map(diely).find(rozpozerany));
    let seria_dielu = diel.as_ref().and_then(|d| {
        let cislo = polozka(d)?.cislo_sezony;
        let je = |s: &&String| {
            diely(s).contains(d) || cislo.is_some() && polozka(s).is_some_and(|p| p.cislo_sezony == cislo)
        };
        serie.iter().find(je).cloned()
    });
    let bezna = |s: &&String| polozka(s).is_some_and(|p| p.cislo_sezony != Some(0));
    let nedopozerana = |s: &&String| bezna(s) && k.udaje(s).is_none_or(|u| u.nepozretych != Some(0));
    let seria = seria_dielu
        .or_else(|| serie.iter().find(nedopozerana).cloned())
        .or_else(|| serie.iter().find(bezna).or(serie.first()).cloned());
    let diel = diel.or_else(|| {
        let v: Vec<String> = seria.iter().flat_map(diely).filter(dostupny).collect();
        v.iter().find(|d| nepozrety(d)).or(v.first()).cloned()
    });
    (seria, diel)
}

impl Riadenie {
    pub(super) fn prikaz_kinovny(&mut self, prikaz: &str, j: &Json) -> Vysledok {
        let text = |k: &str| j.kluc(k).and_then(Json::text).unwrap_or_default();
        let ano = |k: &str| j.kluc(k).and_then(Json::logicka);
        let znova = ano("znova").unwrap_or(false);
        match prikaz {
            "kn_stav" => return Ok(self.most_kinovna()),
            "kn_pripoj" | "kinovna_sparuj" => {
                return self.kinovna.sparuj(&text("adresa")).map(|()| Json::Null);
            }
            "kn_zrus" | "kinovna_zrus" => {
                self.kinovna.zrus_parovanie();
                return Ok(Json::Null);
            }
            "kn_odpoj" | "kinovna_odhlas" => {
                self.kinovna.odhlas();
                self.karta_kinovny = KartaKinovny::default();
                return Ok(Json::Null);
            }
            _ => {}
        }
        if !self.kinovna.stav().sparovana {
            return Err("Najprv pripoj Kinovnu.".into());
        }
        if !std::mem::replace(&mut self.karta_kinovny.otvorena, true) {
            self.kinovna.otvorena_karta();
        }
        let kluc = || Kluc::citaj(&text("kluc")).ok_or_else(|| "neznámy titul".to_string());
        match prikaz {
            "kn_kategorie" => Ok(self.kinovna_kategorie(citaj_druh(j)?)),
            "kn_zoznam" => self.kinovna_zoznam(j, znova),
            "kn_nahodne" => self.kinovna_nahodne(j),
            "kn_plagaty" => {
                Ok(self.kinovna_plagaty(&texty(j, "kluce"), &texty(j, "mam"), text("tvar") == "siroky"))
            }
            "kn_detail" => match kluc()? {
                Kluc::Film(id) => self.kinovna_detail(&id, false, znova),
                Kluc::Serial(id) => self.kinovna_detail(&id, true, znova),
                _ => Err("neznámy titul".into()),
            },
            "kn_seria" => match kluc()? {
                Kluc::Seria(serial, id) => self.kinovna_seria(&serial, &id, znova),
                _ => Err("neznáma séria".into()),
            },
            "kn_pozadie" => Ok(self.kinovna_pozadie(kluc()?.id())),
            "kn_oznac" => {
                let co = match text("co").as_str() {
                    "pozrete" => Znacka::Pozrete,
                    "oblubene" => Znacka::Oblubene,
                    "chcem" => Znacka::Chcem,
                    _ => return Err("neznáme označenie".into()),
                };
                self.kinovna.oznac(kluc()?.id(), co, ano("ano").unwrap_or(true));
                Ok(Json::Null)
            }
            "kn_prehlad" => Ok(self.kinovna_prehlad(znova)),
            "kn_zoznamy" => self.kinovna_zoznamy(znova),
            "kn_zoznam_uprav" => {
                let id = || Some(text("id")).filter(|id| !id.is_empty()).ok_or("neznámy zoznam");
                let nazov = || {
                    Some(text("nazov").trim().to_string())
                        .filter(|n| !n.is_empty())
                        .ok_or("Zadaj názov zoznamu.")
                };
                let urob = text("urob");
                self.kinovna.uprav_zoznam(match urob.as_str() {
                    "novy" => UpravaZoznamu::Novy(nazov()?),
                    "premenuj" => UpravaZoznamu::Premenuj(id()?, nazov()?),
                    "zmaz" => UpravaZoznamu::Zmaz(id()?),
                    "pridaj" | "odober" => UpravaZoznamu::Titul(id()?, kluc()?.id().into(), urob == "pridaj"),
                    "poradie" => {
                        let v = texty(j, "kluce");
                        let v = v.iter().filter_map(|k| Some(Kluc::citaj(k)?.id().to_string()));
                        UpravaZoznamu::Poradie(id()?, v.collect())
                    }
                    _ => return Err("neznámy úkon".into()),
                });
                Ok(Json::Null)
            }
            _ => Err("neznámy príkaz".into()),
        }
    }

    pub(super) fn most_kinovna(&self) -> Json {
        let s = self.kinovna.stav();
        let plati = s.kod.as_ref().map(|_| (s.kod_do - crate::system::teraz()).max(0));
        let stav = match (s.sparovana, &s.kod, &s.sprava) {
            (true, ..) => "pripojene",
            (_, Some(_), _) => "caka",
            (_, _, Some(_)) => "chyba",
            _ => "nepripojene",
        };
        let setri = "Program si nevie zapisovať na disk, preto sa servera Kinovny pýta menej. Uvoľni miesto na disku.";
        let sprava = s.sprava.as_deref().or((s.sparovana && self.kinovna.setri()).then_some(setri));
        obj(vec![
            ("stav", stav.into()),
            ("server", volitelny(s.server.as_deref())),
            ("sparovana", s.sparovana.into()),
            ("kod", volitelny(s.kod.as_deref())),
            ("plati_s", plati.map_or(Json::Null, Json::from)),
            ("plati_min", plati.map_or(Json::Null, |s| ((s + 59) / 60).into())),
            ("sprava", volitelny(sprava)),
            ("nacitava", s.nacitava.into()),
            ("filmov", (s.filmov as u64).into()),
            ("serialov", (s.serialov as u64).into()),
            ("poziadavky", self.kinovna.poziadavky()),
        ])
    }

    /// Riadky prehľadu. Novo pridané a Chcem vidieť sú z pamäte, na server sa ide len po rozpozerané.
    fn kinovna_prehlad(&mut self, znova: bool) -> Json {
        self.kinovna.ziadaj(Co::Prehlad, znova);
        self.kinovna.karta(|k| {
            let ids = |v: Vec<String>| {
                Json::Pole(v.iter().filter_map(|id| tvar::polozka(k, id)).take(V_RIADKU).collect())
            };
            let nove =
                |d: usize| Json::Pole(k.tituly[d].iter().take(V_RIADKU).map(|t| tvar::titul(k, t)).collect());
            let chcem = k.tituly.iter().flat_map(|v| v.iter()).filter(|t| k.udaje_titulu(t).na_neskor);
            obj(vec![
                ("nacitava", (k.prehlad.nacitava && k.prehlad.hodnota.is_none()).into()),
                ("chyba", volitelny(k.prehlad.chyba.as_deref())),
                ("pokracovat", ids(k.pokracovat())),
                ("dalsie", ids(k.dalsie())),
                ("filmy", nove(0)),
                ("serialy", nove(1)),
                ("chcem", Json::Pole(chcem.take(V_RIADKU).map(|t| tvar::titul(k, t)).collect())),
            ])
        })
    }

    /// Zoznam diváka na serveri, ktorý treba k obľúbeným a Chcem vidieť, aby platilo aj to, čo sa označilo inde.
    fn obnov_znacky(&self, druh: &DruhZoznamuServera, znova: bool) {
        self.kinovna.ziadaj(Co::Zoznamy, znova);
        let id = self.kinovna.karta(|k| {
            let mut v = k.zoznamy.hodnota.iter().flatten();
            v.find(|z| z.druh == *druh).map(|z| z.id.clone())
        });
        if let Some(id) = id {
            self.kinovna.ziadaj(Co::Obsah(id), false);
        }
    }

    fn kinovna_zoznam(&mut self, j: &Json, znova: bool) -> Vysledok {
        let cele = |k: &str| j.kluc(k).and_then(Json::cele).and_then(|x| usize::try_from(x).ok());
        let od = cele("od").unwrap_or(0);
        let pocet = cele("pocet").unwrap_or(NAJVIAC_NARAZ).min(NAJVIAC_NARAZ);
        if let Some(id) = j.kluc("zoznam").and_then(Json::neprazdny_text) {
            return self.tituly_zoznamu(&id, od, pocet, znova);
        }
        let v = citaj_vyber(j)?;
        match v.moje {
            Moje::Oblubene => self.obnov_znacky(&DruhZoznamuServera::Oblubene, znova),
            Moje::Chcem => self.obnov_znacky(&DruhZoznamuServera::ChcemVidiet, znova),
            Moje::Rozpozerane => drop(self.kinovna.ziadaj(Co::Prehlad, znova)),
            _ => {}
        }
        let nacitava = self.kinovna.stav().nacitava;
        let KartaKinovny { kniznica, vyber, .. } = &mut self.karta_kinovny;
        // označenia sa menia aj bez nového zoznamu titulov, preto sa taký výber skladá vždy znova
        let staly = v.moje == Moje::Vsetko && !v.nevidene;
        Ok(self.kinovna.karta(|k| {
            kniznica.obnov(k);
            let hotovy = vyber.take().filter(|x| staly && x.0 == k.verzia && x.1 == v);
            let z = hotovy.map_or_else(|| kniznica.vyber(k, &v), |x| x.2);
            let filmov = z.iter().filter(|m| m.0 == 0).count();
            let polozky = z.iter().skip(od).take(pocet).map(|m| tvar::titul(k, &k.tituly[m.0][m.1]));
            let mut o = vec![
                ("nacitava", nacitava.into()),
                ("celkom", (z.len() as u64).into()),
                ("filmov", (filmov as u64).into()),
                ("serialov", ((z.len() - filmov) as u64).into()),
                ("polozky", Json::Pole(polozky.collect())),
            ];
            if od == 0 && v.radenie.starts_with("nazov") {
                let p = kniznica.pismena(&z).into_iter();
                let p = p.map(|(p, i)| Json::Pole(vec![p.to_string().into(), (i as u64).into()]));
                o.push(("pismena", Json::Pole(p.collect())));
            }
            *vyber = Some((k.verzia, v, z));
            obj(o)
        }))
    }

    /// Žánre a počty; `moznosti` = z čoho sa dá vo filtroch vyberať, len to, čo v knižnici naozaj je.
    fn kinovna_kategorie(&mut self, druh: Option<usize>) -> Json {
        let nacitava = self.kinovna.stav().nacitava;
        let kniznica = &mut self.karta_kinovny.kniznica;
        self.kinovna.karta(|k| {
            kniznica.obnov(k);
            let pocet =
                |moje| (kniznica.vyber(k, &Vyber { druh, moje, ..Vyber::default() }).len() as u64).into();
            let m = kniznica.moznosti(k, &Vyber { druh, ..Vyber::default() });
            let zaner = |(m, n): &(String, usize)| {
                obj(vec![
                    ("id", m.as_str().into()),
                    ("meno", m.as_str().into()),
                    ("pocet", (*n as u64).into()),
                ])
            };
            obj(vec![
                ("nacitava", nacitava.into()),
                ("vsetky", pocet(Moje::Vsetko)),
                ("kategorie", Json::Pole(m.zanre.iter().map(zaner).collect())),
                ("oblubene", pocet(Moje::Oblubene)),
                ("chcem", pocet(Moje::Chcem)),
                ("rozpozerane", pocet(Moje::Rozpozerane)),
                ("pozrete", pocet(Moje::Pozrete)),
                ("moznosti", tvar::moznosti(&m)),
            ])
        })
    }

    /// Niekoľko náhodných titulov z tých, ktoré vyhovujú filtrom.
    fn kinovna_nahodne(&mut self, j: &Json) -> Vysledok {
        let mut v = citaj_vyber(j)?;
        let pocet = j.kluc("pocet").and_then(Json::cele).and_then(|n| usize::try_from(n).ok());
        if v.semienko == 0 {
            v.semienko = std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), 0);
        }
        v.radenie = "nahodne".into();
        let nacitava = self.kinovna.stav().nacitava;
        let kniznica = &mut self.karta_kinovny.kniznica;
        Ok(self.kinovna.karta(|k| {
            kniznica.obnov(k);
            let z = kniznica.vyber(k, &v);
            let polozky = z.iter().take(pocet.unwrap_or(1).clamp(1, NAHODNYCH));
            obj(vec![
                ("nacitava", nacitava.into()),
                ("celkom", (z.len() as u64).into()),
                ("polozky", Json::Pole(polozky.map(|m| tvar::titul(k, &k.tituly[m.0][m.1])).collect())),
            ])
        }))
    }

    fn tituly_zoznamu(&mut self, id: &str, od: usize, pocet: usize, znova: bool) -> Vysledok {
        self.kinovna.ziadaj(Co::Zoznamy, false);
        self.kinovna.ziadaj(Co::Obsah(id.into()), znova);
        self.kinovna.karta(|k| {
            let o = k.obsah.get(id);
            let Some(v) = o.and_then(|o| o.hodnota.as_ref()) else {
                return match o.and_then(|o| o.chyba.clone()) {
                    Some(e) => Err(e),
                    None => Ok(obj(vec![
                        ("nacitava", true.into()),
                        ("celkom", 0u64.into()),
                        ("polozky", Json::Pole(Vec::new())),
                    ])),
                };
            };
            let polozky = v.iter().skip(od).take(pocet).filter_map(|id| tvar::polozka(k, id));
            Ok(obj(vec![
                ("nacitava", false.into()),
                ("celkom", (v.len() as u64).into()),
                ("polozky", Json::Pole(polozky.collect())),
            ]))
        })
    }

    fn kinovna_detail(&mut self, id: &str, serial: bool, znova: bool) -> Vysledok {
        let cerstve = self.karta_kinovny.otvoreny(id, crate::system::teraz());
        // miesto vo filme nesú jeho podrobnosti, miesta v seriáli diely série, ktorou sa pokračuje
        let co = Co::Podrobnosti(id.into());
        let plati = if serial { co.plati_s() } else { cerstve.min(co.plati_s()) };
        self.kinovna.ziadaj_mladsie(co, plati, znova);
        let mut seria = None;
        if serial {
            self.kinovna.ziadaj(Co::Deti(id.into()), znova);
            // z dielov len séria, ktorou sa pokračuje; ostatné, až keď ich človek otvorí
            seria = self.kinovna.karta(|k| kde_pokracovat(k, id).0);
            if let Some(s) = &seria {
                self.ziadaj_diely(s, cerstve, znova);
            }
        }
        let kniznica = &mut self.karta_kinovny.kniznica;
        self.kinovna.karta(|k| {
            let Some(p) = k.podrobnosti.get(id) else { return Err("titul v Kinovni nie je".into()) };
            let Some(d) = &p.hodnota else {
                let titul = tvar::polozka(k, id).unwrap_or(Json::Null);
                return match &p.chyba {
                    Some(e) => Err(e.clone()),
                    None => Ok(obj(vec![("nacitava", true.into()), ("titul", titul)])),
                };
            };
            kniznica.obnov(k);
            let mut v = tvar::podrobnosti(k, d);
            let podobne = kniznica.podobne(k, id, &d.zanre, PODOBNYCH);
            let podobne = podobne.iter().map(|m| tvar::titul(k, &k.tituly[m.0][m.1])).collect();
            v.push(("podobne", Json::Pole(podobne)));
            if serial {
                let (_, diel) = kde_pokracovat(k, id);
                let cislo = seria.as_ref().and_then(|s| k.polozky.get(s)?.cislo_sezony);
                v.push(("seria", cislo.map_or(Json::Null, Json::from)));
                v.push(("pokracovat", diel.map_or(Json::Null, |d| Kluc::Diel(id.into(), d).zapis().into())));
            }
            v.push(("serie", tvar::serie(k, id)));
            Ok(obj(v))
        })
    }

    fn ziadaj_diely(&self, seria: &str, cerstve: i64, znova: bool) {
        let co = Co::Deti(seria.into());
        let plati = cerstve.min(co.plati_s());
        self.kinovna.ziadaj_mladsie(co, plati, znova);
    }

    /// Séria, ktorú človek otvoril, s dielmi.
    fn kinovna_seria(&mut self, serial: &str, id: &str, znova: bool) -> Vysledok {
        let cerstve = self.karta_kinovny.otvoreny(serial, crate::system::teraz());
        self.ziadaj_diely(id, cerstve, znova);
        self.kinovna.karta(|k| {
            let d = k.deti.get(id);
            let ma = d.is_some_and(|d| d.hodnota.is_some());
            match d.and_then(|d| d.chyba.clone()).filter(|_| !ma) {
                Some(e) => Err(e),
                None => Ok(obj(vec![
                    ("nacitava", (!ma).into()),
                    ("serie", Json::Pole(tvar::seria(k, serial, id).into_iter().collect())),
                ])),
            }
        })
    }

    /// Obrázky toho, čo je vidieť, okrem tých, ktoré stránka už má (`mam`). Nahradia predošlý zoznam, takže čo už
    /// nevidno, sa nesťahuje.
    fn kinovna_plagaty(&mut self, kluce: &[String], mam: &[String], siroky: bool) -> Json {
        let ziadosti = self.kinovna.karta(|k| {
            let v = kluce.iter().take(4 * NAJVIAC_NARAZ).filter(|k| !mam.contains(k));
            let v = v.filter_map(|t| Some((t.clone(), tvar::obrazok(k, Kluc::citaj(t)?.id(), siroky)?)));
            v.collect::<Vec<_>>()
        });
        let hotove = self.kinovna.obrazky(ziadosti);
        if let Some(z) = &self.karta_kinovny.pozadie {
            // otvorené podrobnosti na svoje pozadie ešte čakajú
            let _ = self.kinovna.obrazok(z);
        }
        Json::Objekt(hotove.into_iter().filter_map(|(k, b)| Some((k, adresa_obrazka(&b)?.into()))).collect())
    }

    fn kinovna_pozadie(&mut self, id: &str) -> Json {
        let z = self.kinovna.karta(|k| {
            let d = k.podrobnosti.get(id).and_then(|d| d.hodnota.as_ref()).and_then(|_| k.polozky.get(id));
            let adresa = d.and_then(|p| p.obrazky.pozadie.clone());
            adresa.or_else(|| k.titul(id)?.pozadie.clone())
        });
        let z = z.map(|adresa| ZiadostObrazka { adresa, tvar: Tvar::Pozadie });
        let (obrazok, nacitava) = z.as_ref().map_or((None, false), |z| self.kinovna.obrazok(z));
        self.karta_kinovny.pozadie = z.filter(|_| nacitava);
        let obrazok = obrazok.and_then(|b| adresa_obrazka(&b));
        obj(vec![("nacitava", nacitava.into()), ("obrazok", volitelny(obrazok.as_deref()))])
    }

    fn kinovna_zoznamy(&mut self, znova: bool) -> Vysledok {
        self.kinovna.ziadaj(Co::Zoznamy, znova);
        self.kinovna.karta(|k| match (&k.zoznamy.hodnota, &k.zoznamy.chyba) {
            (None, Some(e)) => Err(e.clone()),
            (v, _) => Ok(obj(vec![
                ("nacitava", v.is_none().into()),
                ("zoznamy", Json::Pole(v.iter().flatten().map(tvar::zoznam).collect())),
            ])),
        })
    }

    /// Titul z Kinovne pre prehrávač; na plán prehrávania sa čaká až mimo riadenia ([`Dielo::priprav`]).
    pub(super) fn kinovna_na_prehratie(&mut self, j: &Json) -> Result<Dielo, String> {
        if !self.kinovna.stav().sparovana {
            return Err("Najprv pripoj Kinovnu.".into());
        }
        let text = |k: &str| j.kluc(k).and_then(Json::neprazdny_text);
        let kluc = text("kluc").and_then(|k| Kluc::citaj(&k)).ok_or("neznámy titul")?;
        let (id, mut serial) = match kluc {
            Kluc::Film(id) => (id, None),
            Kluc::Diel(serial, id) => (id, Some(serial)),
            // ktorý diel je na rade, vie stránka z podrobností
            _ => return Err("Najprv otvor seriál a vyber diel.".into()),
        };
        if serial.as_ref().is_some_and(String::is_empty) {
            // server pri diele neuviedol seriál; možno ho program pozná odinakiaľ
            serial = self.kinovna.karta(|k| k.polozky.get(&id).and_then(|p| p.serial_id.clone())).or(serial);
        }
        let jazyky = self.nastavenia.jazyky.clone();
        let verzia = text("verzia");
        let mut z = Zadanie { id: id.clone(), verzia, zvuk: None, jazyky: jazyky.clone() };
        z.zvuk = j.kluc("zvuk").and_then(Json::cele).and_then(|x| u32::try_from(x).ok());
        let mut p = Popis {
            titulky: self.nastavenia.titulky_kedy,
            jazyky_titulkov: jazyky,
            na_hdr: self.nastavenia.hdr_obrazovka,
            serial,
            ..Popis::default()
        };
        match text("titulky").as_deref() {
            None | Some("auto") => {}
            Some("nikdy") => p.titulky = KedyTitulky::Nikdy,
            Some(jazyk) => {
                p.titulky = KedyTitulky::Vzdy;
                p.jazyky_titulkov.insert(0, jazyk.into());
            }
        }
        self.kinovna.karta(|k| {
            // diel, ku ktorému sa prišlo cez koniec série, program ešte nevidel: zvyšok povie server s plánom
            let serial = || {
                let znamy = k.titul(p.serial.as_deref()?).map(|t| t.nazov.clone());
                Some((znamy.unwrap_or_else(|| "Ďalší diel".into()), None))
            };
            (p.nazov, p.podnazov) = k.nazvy(&id).or_else(serial).unwrap_or_default();
            let podrobnosti = k.podrobnosti.get(&id).and_then(|d| d.hodnota.clone());
            if let Some(d) = podrobnosti.filter(|_| z.zvuk.is_none()) {
                let chcena = z.verzia.as_ref().or(d.preferovana_verzia.as_ref());
                let verzia = d.verzie.iter().find(|v| chcena.is_none_or(|c| *c == v.id));
                z.zvuk = verzia.and_then(|v| film::zvuk_suboru(&v.prudy, &z.jazyky));
            }
            // susedné diely tej istej série; cez jej koniec povie ďalší diel server
            let seria = k.deti.values().filter_map(|d| d.hodnota.as_ref()).find(|v| v.contains(&id));
            let dostupne: Vec<&SuhrnPolozky> = seria
                .into_iter()
                .flatten()
                .filter_map(|d| k.polozky.get(d))
                .filter(|p| p.druh == DruhPolozky::Diel && (p.dostupne || p.id == id))
                .collect();
            if let Some(i) = dostupne.iter().position(|p| p.id == id) {
                let sused = |p: &&SuhrnPolozky| (p.id.clone(), podnazov(p).unwrap_or_default());
                p.predosly = i.checked_sub(1).and_then(|i| dostupne.get(i)).map(sused);
                p.dalsi = dostupne.get(i + 1).map(sused);
            }
        });
        if p.nazov.is_empty() {
            return Err("titul v Kinovni nie je".into());
        }
        Ok(film::dielo(self.kinovna.spojka(), z, p, self.hodiny))
    }
}
